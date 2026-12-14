use super::*;

const WORKER_RESULTS_PER_POLL: usize = 256;
const MAX_CHUNK_CACHE_ENTRIES: usize = 128;
const CHUNK_CACHE_TARGET_PERCENT: usize = 75;
const MAX_GENERATED_CACHE_ENTRIES: usize = 256;
use crate::blocks::ids::{METADATA_MASK as BLOCK_METADATA_MASK, WATER};
const CHUNK_HEIGHTMAP_BYTES: usize = 2 * CHUNK_COLUMN_COUNT;
const BIOME_BYTES_OFFSET: usize = CHUNK_HEIGHTMAP_BYTES;
const CHUNK_COLUMN_COUNT: usize = (CHUNK_SIZE as usize) * (CHUNK_SIZE as usize);

impl World {
    pub fn poll_chunk_generation(&mut self) {
        self.poll_world_load();
        let _prof = crate::profiler::scope("world.poll_chunk_generation");
        for (cx, cz, chunk) in self.chunk_worker.drain_completed(WORKER_RESULTS_PER_POLL) {
            let key = (cx, cz);
            self.pending_generation.remove(&key);
            if self.stored_contains(&key) {
                continue;
            }
            let mut cache = self
                .generated_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            // Generated chunks are deterministic; if already present, keep it.
            if cache.len() >= MAX_GENERATED_CACHE_ENTRIES && !cache.contains_key(&key) {
                // Bound memory hard; deterministic chunks can be regenerated.
                cache.clear();
            }
            cache.entry(key).or_insert(chunk);
        }
        self.poll_population();
        self.poll_chunk_data();
    }

    pub(super) fn evict_chunk_cache_if_needed(&mut self) {
        if self.chunk_cache.len() < MAX_CHUNK_CACHE_ENTRIES {
            return;
        }
        self.chunk_cache.retain(|k, _| {
            self.save_dirty.contains_key(k)
                || self.save_inflight.contains_key(k)
                || self.dirty_chunks.contains(k)
        });
        if self.chunk_cache.len() < MAX_CHUNK_CACHE_ENTRIES {
            return;
        }
        // Soft fallback: evict arbitrary non-protected entries, keep 75% capacity.
        let target = MAX_CHUNK_CACHE_ENTRIES * CHUNK_CACHE_TARGET_PERCENT / 100;
        if self.chunk_cache.len() <= target {
            return;
        }
        let mut remove = Vec::with_capacity(self.chunk_cache.len().saturating_sub(target));
        for k in self.chunk_cache.keys() {
            if remove.len() + target >= self.chunk_cache.len() {
                break;
            }
            if self.save_dirty.contains_key(k)
                || self.save_inflight.contains_key(k)
                || self.dirty_chunks.contains(k)
            {
                continue;
            }
            remove.push(*k);
        }
        for k in remove {
            self.chunk_cache.remove(&k);
            if self.chunk_cache.len() <= target {
                break;
            }
        }
        if self.chunk_cache.len() >= MAX_CHUNK_CACHE_ENTRIES {
            self.chunk_cache.clear();
        }
    }

    pub(super) fn poll_chunk_data(&mut self) {
        for (cx, cz, ver, data, changed) in self
            .chunk_data_worker
            .drain_completed(WORKER_RESULTS_PER_POLL)
        {
            let key = (cx, cz);
            if self.chunk_data_ver.get(&key).copied().unwrap_or(0) != ver {
                // Stale serialization result (chunk changed while job in flight).
                // Always clear pending so a later `try_chunk_data` can re-enqueue
                // for the current version instead of getting stuck on `pending`.
                self.pending_chunk_data.remove(&key);
                continue;
            }
            self.pending_chunk_data.remove(&key);
            self.chunk_prev_payload.remove(&key);
            // Light crossed into a neighbour: re-serialize and re-send it.
            for (i, (dx, dz)) in crate::math::NEIGHBORS_8.iter().enumerate() {
                if (changed & (1u16 << crate::math::neighbor_grid_index(i))) == 0 {
                    continue;
                }
                self.invalidate_chunk_light(cx + dx, cz + dz);
            }
            if self.chunk_cache.contains_key(&key) {
                continue;
            }
            self.evict_chunk_cache_if_needed();
            self.chunk_cache.insert(key, data);
            crate::profiler::count("chunks.serialized");
        }
    }

    pub(super) fn bump_chunk_data_ver(&mut self, key: (i32, i32)) {
        let v = self.chunk_data_ver.entry(key).or_insert(0);
        *v = v.wrapping_add(1);
        self.pending_chunk_data.remove(&key);
    }

    pub(super) fn invalidate_chunk_light(&mut self, cx: i32, cz: i32) {
        let key = (clamp_chunk(cx), clamp_chunk(cz));
        self.chunk_cache.remove(&key);
        self.bump_chunk_data_ver(key);
        self.dirty_chunks.insert(key);
    }

    /// Length of the in-memory stored-chunk cache.
    pub(super) fn stored_loaded_len(&self) -> usize {
        let cache = self.stored_cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.map.len()
    }

    /// Is the chunk persisted on disk (loaded or indexed)?
    pub(super) fn stored_contains(&self, key: &(i32, i32)) -> bool {
        {
            let cache = self.stored_cache.lock().unwrap_or_else(|e| e.into_inner());
            if cache.map.contains_key(key) {
                return true;
            }
        }
        self.stored_index.contains_key(key)
    }

    /// Insert a stored chunk into the bounded LRU.
    pub(super) fn stored_insert(&self, key: (i32, i32), chunk: Arc<GeneratedChunk>) {
        let mut cache = self.stored_cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.clock += 1;
        let now = cache.clock;
        cache.map.insert(key, (chunk, now));
        self.evict_stored_cache(&mut cache);
    }

    fn stored_cache_hit(&self, key: (i32, i32)) -> Option<Arc<GeneratedChunk>> {
        let mut cache = self.stored_cache.lock().unwrap_or_else(|e| e.into_inner());
        cache.clock += 1;
        let now = cache.clock;
        match cache.map.get_mut(&key) {
            Some((chunk, used)) => {
                *used = now;
                Some(Arc::clone(chunk))
            }
            None => None,
        }
    }

    /// Get a stored chunk from the LRU. If it is indexed but not loaded yet, a
    /// background read is started and `None` is returned (never blocks the
    /// tick); the next call collects the result.
    pub(super) fn stored_get(&self, key: (i32, i32)) -> Option<Arc<GeneratedChunk>> {
        let key = (clamp_chunk(key.0), clamp_chunk(key.1));
        if let Some(chunk) = self.stored_cache_hit(key) {
            return Some(chunk);
        }
        if !self.stored_index.contains_key(&key) || self.storage.is_none() {
            return None;
        }

        // Collect a finished read, or start one (non-blocking).
        let rx = {
            let mut pending = self
                .pending_stored
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            match pending.remove(&key) {
                Some(rx) => Some(rx),
                None => {
                    let meta = self.stored_index.get(&key)?;
                    let storage = self.storage.as_ref()?;
                    let rx =
                        storage.request_chunk(key.0, key.1, &meta.subchunk_ys, meta.has_data_2d)?;
                    pending.insert(key, rx);
                    // Bound the in-flight map: drop finished reads nobody consumed.
                    if pending.len() > 512 {
                        pending.retain(|_, rx| {
                            matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty))
                        });
                    }
                    None
                }
            }
        };
        let rx = rx?;
        match rx.try_recv() {
            Ok(Some(raw)) => {
                let (_, (generated, _populated)) = {
                    let _conv = crate::profiler::scope("world.stored_load.convert");
                    Self::stored_chunk_to_generated(self.generator.as_ref(), raw)?
                };
                let chunk = Arc::new(generated);
                self.stored_insert(key, Arc::clone(&chunk));
                Some(chunk)
            }
            Ok(None) => None,
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.pending_stored
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(key, rx);
                None
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
        }
    }

    /// Blocking variant for gameplay access that needs the chunk now.
    pub(super) fn stored_get_blocking(&self, key: (i32, i32)) -> Option<Arc<GeneratedChunk>> {
        let _prof = crate::profiler::scope("world.stored_load_blocking");
        let key = (clamp_chunk(key.0), clamp_chunk(key.1));
        if let Some(chunk) = self.stored_get(key) {
            return Some(chunk);
        }
        let meta = self.stored_index.get(&key)?;
        let storage = self.storage.as_ref()?;
        let raw = storage.load_chunk(key.0, key.1, &meta.subchunk_ys, meta.has_data_2d)?;
        let (_, (generated, _populated)) =
            Self::stored_chunk_to_generated(self.generator.as_ref(), raw)?;
        let chunk = Arc::new(generated);
        self.stored_insert(key, Arc::clone(&chunk));
        Some(chunk)
    }

    pub(super) fn stored_meta_populated(&self, key: &(i32, i32)) -> bool {
        self.stored_index
            .get(key)
            .map(|m| m.populated)
            .unwrap_or(false)
    }

    /// Evict least-recently-used stored chunks, never dropping unsaved edits.
    fn evict_stored_cache(&self, cache: &mut super::StoredChunkCache) {
        if self.preload_world {
            return;
        }
        while cache.map.len() > self.stored_cache_limit {
            let mut victim: Option<(i32, i32)> = None;
            let mut oldest = u64::MAX;
            for (k, (_, used)) in cache.map.iter() {
                // Never drop chunks whose edits are not durable yet.
                if self.save_dirty.contains_key(k) || self.save_inflight.contains_key(k) {
                    continue;
                }
                if *used < oldest {
                    oldest = *used;
                    victim = Some(*k);
                }
            }
            match victim {
                Some(k) => {
                    cache.map.remove(&k);
                }
                None => break,
            }
        }
    }

    pub(super) fn try_ready_generated_chunk(
        &mut self,
        chunk_x: i32,
        chunk_z: i32,
    ) -> Option<Arc<GeneratedChunk>> {
        let chunk_x = clamp_chunk(chunk_x);
        let chunk_z = clamp_chunk(chunk_z);
        let key = (chunk_x, chunk_z);
        if let Some(chunk) = self.stored_get(key) {
            // Persisted chunks are authoritative: mark the pipeline so no
            // population/worldgen pass regenerates them from scratch.
            if self.stored_meta_populated(&key) {
                self.pipeline.mark_generated(chunk_x, chunk_z);
                self.pipeline.mark_populated(chunk_x, chunk_z);
            }
            return Some(chunk);
        }
        // Indexed but still loading from LevelDB: never generate over it.
        if self.stored_index.contains_key(&key) {
            return None;
        }
        {
            let cache = self
                .generated_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(chunk) = cache.get(&key) {
                return Some(Arc::clone(chunk));
            }
        }
        if self.pending_generation.insert(key) && !self.chunk_worker.enqueue(chunk_x, chunk_z) {
            self.pending_generation.remove(&key);
        }
        None
    }

    pub(super) fn generated_chunk(&self, chunk_x: i32, chunk_z: i32) -> Arc<GeneratedChunk> {
        // Clamp + poison-tolerant locking: chunk streaming must never panic,
        // and out-of-range coordinates must never overflow `chunk_x * 16`.
        let chunk_x = clamp_chunk(chunk_x);
        let chunk_z = clamp_chunk(chunk_z);
        let key = (chunk_x, chunk_z);
        if let Some(chunk) = self.stored_get_blocking(key) {
            return chunk;
        }
        {
            let cache = self
                .generated_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(chunk) = cache.get(&key) {
                return Arc::clone(chunk);
            }
        }
        let chunk = Arc::new(self.generator.generate_chunk(chunk_x, chunk_z));
        // Generation is deterministic, so evicting is always safe. Bound the
        // cache to keep long exploration sessions from growing without limit.
        let mut cache = self
            .generated_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if cache.len() >= MAX_GENERATED_CACHE_ENTRIES {
            let target = MAX_GENERATED_CACHE_ENTRIES * CHUNK_CACHE_TARGET_PERCENT / 100;
            let mut remove = Vec::with_capacity(cache.len().saturating_sub(target));
            for k in cache.keys() {
                if remove.len() + target >= cache.len() {
                    break;
                }
                // Keep chunks that are currently stored/authoritative references.
                if self.stored_contains(k) {
                    continue;
                }
                remove.push(*k);
            }
            for k in remove {
                cache.remove(&k);
                if cache.len() <= target {
                    break;
                }
            }
            if cache.len() >= MAX_GENERATED_CACHE_ENTRIES {
                cache.clear();
            }
        }
        cache.insert(key, Arc::clone(&chunk));
        chunk
    }

    /// Fast check for the stream hot path: chunk is populated and ready for payload.
    #[inline]
    pub fn is_chunk_populated(&self, chunk_x: i32, chunk_z: i32) -> bool {
        self.pipeline
            .is_populated(clamp_chunk(chunk_x), clamp_chunk(chunk_z))
    }

    /// Drain all background chunk workers (gen/pop/data). Cheap when idle.
    pub fn poll_chunk_workers(&mut self) {
        self.poll_chunk_generation();
    }

    /// Run the staged pipeline for one chunk: generate its 3x3 neighbourhood,
    /// then populate the centre on isolated copies and apply the result.
    ///
    /// This mirrors LiteCore's `Level::populateChunk` + `PopulationTask`:
    /// population is serialised by a bounded queue and 3x3 locks, runs against
    /// a local neighbourhood, and is only committed if the generation counters
    /// captured at the start are still current.
    ///
    /// Returns `true` when the chunk is populated after this call.
    pub fn prefetch_chunk_data(&mut self, chunk_x: i32, chunk_z: i32) {
        let _prof = crate::profiler::scope("world.prefetch_chunk_data");
        let chunk_x = clamp_chunk(chunk_x);
        let chunk_z = clamp_chunk(chunk_z);
        let key = (chunk_x, chunk_z);
        if self.chunk_cache.contains_key(&key) || self.pending_chunk_data.contains(&key) {
            return;
        }
        if !self.pipeline.is_populated(chunk_x, chunk_z) {
            return;
        }
        let chunk = if let Some(c) = self.stored_get(key) {
            c
        } else {
            let cache = self
                .generated_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            match cache.get(&key) {
                Some(c) => Arc::clone(c),
                None => return,
            }
        };
        let (neighbors, complete) = self.neighbor_chunks_for_light(chunk_x, chunk_z);
        if !complete {
            // Neighbour block data is still generating/loading: retry next
            // tick instead of serializing a dark border.
            return;
        }
        let ver = self.chunk_data_ver.get(&key).copied().unwrap_or(0);
        let mods = self.collect_chunk_mods(chunk_x, chunk_z);
        let base = self.chunk_prev_payload.get(&key).cloned();
        self.pending_chunk_data.insert(key);
        if !self
            .chunk_data_worker
            .enqueue(crate::worldgen::chunk_data_worker::ChunkDataJob {
                cx: chunk_x,
                cz: chunk_z,
                ver,
                chunk,
                mods,
                neighbors,
                base,
            })
        {
            self.pending_chunk_data.remove(&key);
        }
    }

    /// Return serialized chunk payload only if it is already cached.
    /// This never enqueues generation/serialization work.
    pub fn try_cached_chunk_data(&self, chunk_x: i32, chunk_z: i32) -> Option<Arc<[u8]>> {
        let chunk_x = clamp_chunk(chunk_x);
        let chunk_z = clamp_chunk(chunk_z);
        self.chunk_cache.get(&(chunk_x, chunk_z)).cloned()
    }

    /// Try to get serialized chunk payload. If not cached, enqueue background
    /// serialization and return None. Caller should retry after polling.
    pub fn try_chunk_data(&mut self, chunk_x: i32, chunk_z: i32) -> Option<Arc<[u8]>> {
        let _prof = crate::profiler::scope("world.try_chunk_data");
        let chunk_x = clamp_chunk(chunk_x);
        let chunk_z = clamp_chunk(chunk_z);
        let key = (chunk_x, chunk_z);

        if let Some(data) = self.chunk_cache.get(&key) {
            crate::profiler::count("chunks.cache_hit");
            return Some(Arc::clone(data));
        }
        crate::profiler::count("chunks.cache_miss");
        if self.pending_chunk_data.contains(&key) {
            return None;
        }
        let chunk = self.try_ready_generated_chunk(chunk_x, chunk_z)?;
        let (neighbors, complete) = self.neighbor_chunks_for_light(chunk_x, chunk_z);
        if !complete {
            return None;
        }
        crate::profiler::count("chunks.requested");
        let ver = self.chunk_data_ver.get(&key).copied().unwrap_or(0);
        let mods = self.collect_chunk_mods(chunk_x, chunk_z);
        let base = self.chunk_prev_payload.get(&key).cloned();
        self.pending_chunk_data.insert(key);
        if !self
            .chunk_data_worker
            .enqueue(crate::worldgen::chunk_data_worker::ChunkDataJob {
                cx: chunk_x,
                cz: chunk_z,
                ver,
                chunk,
                mods,
                neighbors,
                base,
            })
        {
            self.pending_chunk_data.remove(&key);
        }
        None
    }

    pub fn chunk_data(&mut self, chunk_x: i32, chunk_z: i32) -> Arc<[u8]> {
        let _prof = crate::profiler::scope("world.chunk_data");
        crate::profiler::count("chunks.requested");
        // Clamp so arbitrary/untrusted coordinates can't overflow or blow up
        // worldgen; the same key is used consistently for cache + output.
        let chunk_x = clamp_chunk(chunk_x);
        let chunk_z = clamp_chunk(chunk_z);
        // NOTE: deliberately does not populate. Population writes into
        // neighbouring chunks and marks them dirty; doing that here would
        // mutate `save_dirty` while it is being drained (the save path calls
        // this method), causing an endless save/populate cascade. Callers that
        // need features (chunk streaming) call `ensure_populated` first.

        if let Some(data) = self.chunk_cache.get(&(chunk_x, chunk_z)) {
            return Arc::clone(data);
        }

        let chunk = self.generated_chunk(chunk_x, chunk_z);
        let mods = self.collect_chunk_mods(chunk_x, chunk_z);
        // Synchronous path (save/tests): take whatever neighbours are ready.
        let (neighbors, _complete) = self.neighbor_chunks_for_light(chunk_x, chunk_z);
        let base = self.chunk_prev_payload.get(&(chunk_x, chunk_z)).cloned();
        let (data, _changed) =
            crate::worldgen::chunk_data_worker::build_chunk_payload_with_neighbors(
                chunk_x,
                chunk_z,
                &chunk,
                &mods,
                &neighbors,
                base.as_deref(),
            );
        // Bound the rebuildable output cache; generated chunks/modifications
        // are the source of truth, so clearing is always safe.
        self.evict_chunk_cache_if_needed();
        self.chunk_cache
            .insert((chunk_x, chunk_z), Arc::clone(&data));
        data
    }

    /// 3x3 block neighbourhood for exact cross-chunk lighting, indexed
    /// `(dz + 1) * 3 + (dx + 1)`; the center (index 4) is left empty.
    ///
    /// Missing neighbours are requested through the normal generation pipeline
    /// (never generated inline). The returned flag is false while any of them
    /// is still unavailable, so the caller can retry instead of baking a dark
    /// border into the payload.
    fn neighbor_chunks_for_light(
        &mut self,
        cx: i32,
        cz: i32,
    ) -> (
        [Option<crate::worldgen::chunk_data_worker::LightNeighbor>; 9],
        bool,
    ) {
        use crate::worldgen::chunk_data_worker::LightNeighbor;
        let center = (clamp_chunk(cx), clamp_chunk(cz));
        let mut out: [Option<LightNeighbor>; 9] = std::array::from_fn(|_| None);
        let mut complete = true;
        for dz in -1..=1i32 {
            for dx in -1..=1i32 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let key = (clamp_chunk(cx + dx), clamp_chunk(cz + dz));
                if key == center {
                    continue;
                }
                match self.try_ready_generated_chunk(key.0, key.1) {
                    Some(chunk) => {
                        let mods = self.collect_chunk_mods(key.0, key.1);
                        out[((dz + 1) * 3 + (dx + 1)) as usize] =
                            Some(LightNeighbor { chunk, mods });
                    }
                    None => complete = false,
                }
            }
        }
        (out, complete)
    }

    pub(super) fn collect_chunk_mods(&self, chunk_x: i32, chunk_z: i32) -> Vec<(u16, u8, u8)> {
        let Some(chunk) = self.modifications.get(&(chunk_x, chunk_z)) else {
            return Vec::new();
        };
        let base_x = crate::math::chunk_origin(chunk_x);
        let base_z = crate::math::chunk_origin(chunk_z);
        let mut mods = Vec::with_capacity(chunk.len());
        for (&(x, y, z), &(id, meta)) in chunk.iter() {
            if !(0..WORLD_HEIGHT).contains(&y) {
                continue;
            }
            let lx = x - base_x;
            let lz = z - base_z;
            if !(0..16).contains(&lx) || !(0..16).contains(&lz) {
                continue;
            }
            let column = ((lz as u16) * 16 + lx as u16) * WORLD_HEIGHT as u16;
            mods.push((column + y as u16, id, meta & BLOCK_METADATA_MASK));
        }
        mods
    }

    /// Decode a stored Bedrock chunk into an authoritative in-memory base chunk.
    ///
    /// This avoids regenerating deterministic terrain just to diff stored chunks on
    /// startup. Runtime player edits continue to live in `World::modifications` and
    /// overlay this base.
    pub(super) fn stored_chunk_to_generated(
        generator: &dyn crate::worldgen::generator::ChunkGenerator,
        chunk: crate::world_storage::RawBedrockChunk,
    ) -> Option<((i32, i32), (GeneratedChunk, bool))> {
        let coord = (chunk.cx, chunk.cz);
        if chunk.cx.unsigned_abs() > MAX_CHUNK_COORD as u32
            || chunk.cz.unsigned_abs() > MAX_CHUNK_COORD as u32
        {
            tracing::warn!(
                cx = chunk.cx,
                cz = chunk.cz,
                "Skipping out-of-range stored chunk"
            );
            return None;
        }

        let mut biomes = vec![0u8; CHUNK_COLUMN_COUNT];
        if let Some(data_2d) = chunk.data_2d.as_ref() {
            if data_2d.len() >= 768 {
                biomes.copy_from_slice(
                    &data_2d[BIOME_BYTES_OFFSET..BIOME_BYTES_OFFSET + CHUNK_COLUMN_COUNT],
                );
            }
        } else {
            let base_x = crate::math::chunk_origin(chunk.cx);
            let base_z = crate::math::chunk_origin(chunk.cz);
            for lz in 0..16i32 {
                for lx in 0..16i32 {
                    let biome = generator.biome_at(base_x + lx, base_z + lz);
                    biomes[(lz * 16 + lx) as usize] = biome.id();
                }
            }
        }

        let mut blocks = vec![(0u8, 0u8); CHUNK_COLUMN_COUNT * WORLD_HEIGHT as usize];
        let mut heights = vec![0i32; CHUNK_COLUMN_COUNT];

        for sub in chunk.subchunks {
            let sub_y = sub.sub_y as i32;
            if !(0..MAX_SUBCHUNKS as i32).contains(&sub_y) {
                continue;
            }
            if sub.data.len() < 6145 {
                continue;
            }
            let ids = &sub.data[1..4097];
            let meta_arr = &sub.data[4097..6145];
            let base_y = (sub_y * 16) as usize;
            for lz in 0..16usize {
                for lx in 0..16usize {
                    let col_start = (lz * 16 + lx) * WORLD_HEIGHT as usize;
                    for y in 0..16usize {
                        let gy = base_y + y;
                        if gy >= WORLD_HEIGHT as usize {
                            continue;
                        }
                        let index = (lx << 8) | (lz << 4) | y;
                        let id = ids[index];
                        let packed = meta_arr[index >> 1];
                        let meta = if y & 1 == 0 {
                            packed & BLOCK_METADATA_MASK
                        } else {
                            packed >> 4
                        };
                        blocks[col_start + gy] = (id, meta);
                    }
                }
            }
        }

        for lz in 0..16usize {
            for lx in 0..16usize {
                let col_start = (lz * 16 + lx) * WORLD_HEIGHT as usize;
                let mut h = 0i32;
                for y in (0..WORLD_HEIGHT as usize).rev() {
                    let id = blocks[col_start + y].0;
                    if id != BLOCK_AIR && id != WATER {
                        h = y as i32 + 1;
                        break;
                    }
                }
                heights[lz * 16 + lx] = h;
            }
        }

        let generated = GeneratedChunk {
            blocks,
            biomes,
            heights,
        };
        Some((coord, (generated, chunk.populated)))
    }
}
