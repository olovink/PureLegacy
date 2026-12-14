use super::*;
use crate::math::chunk_of;

type ConvertedChunk = (
    (i32, i32),
    (crate::worldgen::generator::GeneratedChunk, bool),
);

pub(super) struct PreparedLoadedWorld {
    legacy_seed: Option<u32>,
    populated: std::collections::HashSet<(i32, i32)>,
    modifications: super::ModIndex,
    block_entities: super::BlockEntityMap,
    entity_records: HashMap<(i32, i32), Vec<u8>, std::hash::BuildHasherDefault<super::FxHasher>>,
    bedrock_chunks: HashMap<(i32, i32), Arc<crate::worldgen::generator::GeneratedChunk>>,
    populated_bedrock_chunks: std::collections::HashSet<(i32, i32)>,
    /// Lazy-loading index (empty in preload mode).
    stored_index: HashMap<
        (i32, i32),
        crate::world_storage::StoredChunkMeta,
        std::hash::BuildHasherDefault<super::FxHasher>,
    >,
    metadata_installed: bool,
    raw_chunk_count: usize,
    valid_chunk_count: usize,
    prepare_time: std::time::Duration,
}

fn prepare_loaded_world(
    generator: Arc<dyn crate::worldgen::generator::ChunkGenerator>,
    loaded: crate::world_storage::LoadedWorldData,
) -> PreparedLoadedWorld {
    let _prof = crate::profiler::scope("world.prepare_loaded_world");
    let started = std::time::Instant::now();
    let raw_chunk_count = loaded.bedrock_chunks.len() + loaded.stored_index.len();
    let mut modifications = super::ModIndex::new();
    for (pos, state) in loaded.modifications {
        let (x, _, z) = pos;
        let chunk = (chunk_of(x), chunk_of(z));
        let bucket = modifications
            .entry(chunk)
            .or_insert_with(|| Arc::new(ModMap::default()));
        Arc::make_mut(bucket).insert(pos, state);
    }

    let block_entities: super::BlockEntityMap = loaded
        .block_entities
        .into_iter()
        .filter_map(|(pos, data)| {
            crate::world_storage::decode_container_items(&data).map(|items| (pos, items))
        })
        .collect();
    let chunks = loaded.bedrock_chunks;
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 8);
    let mut converted: Vec<ConvertedChunk> = Vec::with_capacity(chunks.len());

    if workers <= 1 || chunks.len() < 64 {
        for chunk in chunks {
            if let Some(item) = World::stored_chunk_to_generated(generator.as_ref(), chunk) {
                converted.push(item);
            }
        }
    } else {
        let chunk_size = chunks.len().div_ceil(workers);
        let mut it = chunks.into_iter();
        let mut parts: Vec<Vec<crate::world_storage::RawBedrockChunk>> = Vec::new();
        while let Some(first) = it.next() {
            let mut part = Vec::with_capacity(chunk_size);
            part.push(first);
            for _ in 1..chunk_size {
                let Some(v) = it.next() else {
                    break;
                };
                part.push(v);
            }
            parts.push(part);
        }

        let mut out_parts: Vec<Vec<ConvertedChunk>> = Vec::with_capacity(parts.len());
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(parts.len());
            for part in parts {
                let gen = Arc::clone(&generator);
                handles.push(scope.spawn(move || {
                    let mut local = Vec::with_capacity(part.len());
                    for chunk in part {
                        if let Some(item) = World::stored_chunk_to_generated(gen.as_ref(), chunk) {
                            local.push(item);
                        }
                    }
                    local
                }));
            }
            for handle in handles {
                if let Ok(local) = handle.join() {
                    out_parts.push(local);
                }
            }
        });
        for mut part in out_parts {
            converted.append(&mut part);
        }
    }

    let mut bedrock_chunks = HashMap::with_capacity(converted.len());
    let mut populated_bedrock_chunks = std::collections::HashSet::with_capacity(converted.len());
    for (coord, (generated, populated)) in converted {
        bedrock_chunks.insert(coord, Arc::new(generated));
        if populated {
            populated_bedrock_chunks.insert(coord);
        }
    }
    let valid_chunk_count = bedrock_chunks.len() + loaded.stored_index.len();
    PreparedLoadedWorld {
        legacy_seed: loaded.legacy_seed,
        populated: loaded.populated,
        modifications,
        block_entities,
        entity_records: loaded.entity_records,
        bedrock_chunks,
        populated_bedrock_chunks,
        stored_index: loaded.stored_index,
        metadata_installed: false,
        raw_chunk_count,
        valid_chunk_count,
        prepare_time: started.elapsed(),
    }
}

impl World {
    pub fn is_world_loaded(&self) -> bool {
        self.world_loaded
    }

    pub(super) fn apply_loaded_world(&mut self, mut loaded: PreparedLoadedWorld) -> bool {
        let apply_started = std::time::Instant::now();
        if let Some(legacy_seed) = loaded.legacy_seed.take() {
            if self.generator.seed() as u32 != legacy_seed
                && self.stored_index.is_empty()
                && self.stored_loaded_len() == 0
            {
                tracing::warn!(
                    "Loaded legacy seed {} differs from startup seed {}; keeping startup seed",
                    legacy_seed,
                    self.generator.seed()
                );
            }
        }

        // Move loaded metadata into the live world once; expensive per-chunk
        // installation below is deliberately capped per tick.
        if !loaded.metadata_installed {
            let runtime_mods = std::mem::take(&mut self.modifications);
            self.modifications = std::mem::take(&mut loaded.modifications);
            for (coord, bucket) in runtime_mods {
                match self.modifications.entry(coord) {
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        entry.insert(bucket);
                    }
                    std::collections::hash_map::Entry::Occupied(mut entry) => {
                        Arc::make_mut(entry.get_mut()).extend(bucket.iter().map(|(&k, &v)| (k, v)));
                    }
                }
            }
            loaded.metadata_installed = true;
            for (pos, items) in std::mem::take(&mut loaded.block_entities) {
                self.block_entities.insert(pos, items);
            }
            for (coord, data) in std::mem::take(&mut loaded.entity_records) {
                self.entity_records.insert(coord, data.clone());
                self.pending_entity_loads.push((coord, data));
            }
        }

        // Lazy mode: install the compact index and finish immediately; chunk
        // payloads are read from LevelDB on demand (LRU bounded).
        if !loaded.stored_index.is_empty() {
            for (coord, meta) in loaded.stored_index.drain() {
                self.stored_index.insert(coord, meta);
            }
            for coord in loaded.populated.drain() {
                if !self.stored_index.contains_key(&coord) {
                    self.pipeline.mark_generated(coord.0, coord.1);
                    self.pipeline.mark_populated(coord.0, coord.1);
                }
            }
            self.load_total = loaded.valid_chunk_count;
            self.world_loaded = true;
            tracing::info!(
                "World index load complete: {} chunks indexed ({} total), prepared in {:?}, installed in {:?}",
                self.stored_index.len(),
                self.load_total,
                loaded.prepare_time,
                apply_started.elapsed()
            );
            return true;
        }

        const LOAD_INSTALL_CHUNKS_PER_TICK: usize = 64;
        for _ in 0..LOAD_INSTALL_CHUNKS_PER_TICK {
            let Some(coord) = loaded.bedrock_chunks.keys().next().copied() else {
                break;
            };
            let chunk = loaded
                .bedrock_chunks
                .remove(&coord)
                .expect("key came from map");
            self.pipeline.mark_generated(coord.0, coord.1);
            if loaded.populated_bedrock_chunks.remove(&coord) {
                self.pipeline.mark_populated(coord.0, coord.1);
            } else {
                self.pipeline.clear_populated(coord.0, coord.1);
            }
            self.stored_insert(coord, chunk);
        }
        for _ in 0..LOAD_INSTALL_CHUNKS_PER_TICK {
            let Some(coord) = loaded.populated.iter().next().copied() else {
                break;
            };
            loaded.populated.remove(&coord);
            if !self.stored_contains(&coord) {
                self.pipeline.mark_generated(coord.0, coord.1);
                self.pipeline.mark_populated(coord.0, coord.1);
            }
        }
        let complete = loaded.bedrock_chunks.is_empty() && loaded.populated.is_empty();
        let raw_chunk_count = loaded.raw_chunk_count;
        let valid_chunk_count = loaded.valid_chunk_count;
        let prepare_time = loaded.prepare_time;
        self.load_total = valid_chunk_count;
        if !complete {
            self.load_install = Some(loaded);
            return false;
        }
        self.world_loaded = true;
        tracing::info!(
            "World background load complete: {} raw / {} valid Bedrock chunks prepared in {:?}, installed in {:?}",
            raw_chunk_count,
            valid_chunk_count,
            prepare_time,
            apply_started.elapsed()
        );
        true
    }

    pub fn poll_world_load(&mut self) {
        if let Some(loaded) = self.load_install.take() {
            if self.apply_loaded_world(loaded) {
                return;
            }
        }

        if let Some(rx) = self.load_prepare_rx.take() {
            match rx.try_recv() {
                Ok(loaded) => {
                    self.load_install = Some(loaded);
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.load_prepare_rx = Some(rx);
                    return;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    tracing::error!("World load preparation worker stopped unexpectedly");
                    self.world_loaded = true;
                    return;
                }
            }
        }

        let Some(rx) = self.load_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(loaded) => {
                let generator = Arc::clone(&self.generator);
                let (tx, prepared_rx) = std::sync::mpsc::channel();
                self.load_prepare_rx = Some(prepared_rx);
                std::thread::Builder::new()
                    .name("world-load-prepare".into())
                    .spawn(move || {
                        let _ = tx.send(prepare_loaded_world(generator, loaded));
                    })
                    .expect("spawn world load preparation worker");
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => self.load_rx = Some(rx),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => self.world_loaded = true,
        }
    }

    /// Block until the full world database has been scanned, prepared and
    /// installed, before the server is enabled. Bukkit-style preload: no
    /// first-join terrain-generation stall.
    pub fn wait_for_load(&mut self) {
        let started = std::time::Instant::now();
        tracing::info!("World preload: waiting for world database scan...");
        let mut last_status: Option<(usize, usize)> = None;
        let mut last_report = started;
        while !self.world_loaded {
            self.poll_world_load();
            if !self.world_loaded {
                let status = (
                    self.stored_loaded_len() + self.stored_index.len(),
                    self.load_total,
                );
                if last_status != Some(status)
                    && last_report.elapsed() >= std::time::Duration::from_millis(250)
                {
                    if status.1 > 0 {
                        let pct = (status.0 as f64 / status.1.max(1) as f64 * 100.0).min(100.0);
                        tracing::info!(
                            "World preload: {}/{} chunks installed ({:.0}%)",
                            status.0,
                            status.1,
                            pct
                        );
                    } else {
                        tracing::info!("World preload: preparing chunks...");
                    }
                    last_status = Some(status);
                    last_report = std::time::Instant::now();
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        // Drain any chunk-generation work before enabling the server.
        self.poll_chunk_workers();
        tracing::info!(
            "World preload complete: {} persisted chunks, {} in memory ({} indexed, {} cached) in {:?}",
            self.load_total,
            self.stored_loaded_len() + self.stored_index.len(),
            self.stored_index.len(),
            self.stored_loaded_len(),
            started.elapsed()
        );

        // Rockstar/vanilla-style spawn area preparation before enabling server.
        self.initial_world_chunk_load();
    }

    /// Synchronously prepare the chunks around a block position before moving
    /// a client there (teleport), so it never lands in an unstreamed chunk.
    /// Bounded: `radius` chunks in each direction, at most ~50ms of waiting.
    pub fn prepare_area(&mut self, block_x: i32, block_z: i32, radius: i32) {
        let _prof = crate::profiler::scope("world.prepare_area");
        let cx = chunk_of(block_x);
        let cz = chunk_of(block_z);
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(50);
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let (x, z) = (cx + dx, cz + dz);
                loop {
                    if self.ensure_populated_after_poll(x, z) {
                        break;
                    }
                    self.poll_chunk_workers();
                    self.poll_population();
                    if std::time::Instant::now() >= deadline {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                self.prefetch_chunk_data(x, z);
            }
        }
        self.poll_chunk_workers();
    }

    /// Prepare spawn-area chunks before enabling the server (rockstar-style
    /// `Preparing spawn area`). Vanilla preloads 25x25 chunks around spawn
    /// (-192..=192 blocks, 16-block steps = 625 chunks).
    ///
    /// A window of chunks stays in flight so generation, population and payload
    /// builds overlap. Waiting for one chunk at a time left the pipeline mostly
    /// idle (population is serialised by its 3x3 locks anyway) and dominated
    /// server startup.
    pub fn initial_world_chunk_load(&mut self) {
        const START_REGION_BLOCKS: i32 = 192;
        const TOTAL_CHUNKS: usize = 625;
        /// Chunks requested ahead of the one currently being applied. Raster
        /// order keeps their 3x3 neighbourhoods inside the generated cache.
        const WINDOW: usize = 16;

        let (sx, _sy, sz) = self.spawn_point();
        let spawn_x = sx.floor() as i32;
        let spawn_z = sz.floor() as i32;

        let started = std::time::Instant::now();
        tracing::info!("Preparing start region for level 0");
        tracing::info!("Preparing spawn area 0%");

        let mut coords = Vec::with_capacity(TOTAL_CHUNKS);
        let mut lx = -START_REGION_BLOCKS;
        while lx <= START_REGION_BLOCKS {
            let mut lz = -START_REGION_BLOCKS;
            while lz <= START_REGION_BLOCKS {
                coords.push((chunk_of(spawn_x + lx), chunk_of(spawn_z + lz)));
                lz += CHUNK_SIZE;
            }
            lx += CHUNK_SIZE;
        }

        let mut next = 0usize;
        let mut pending: std::collections::VecDeque<(i32, i32)> = std::collections::VecDeque::new();
        let mut done = 0usize;
        let mut last_report = started;
        let mut idle = 0u32;
        while done < coords.len() {
            // Keep the pipeline fed with requests.
            while pending.len() < WINDOW && next < coords.len() {
                let (cx, cz) = coords[next];
                next += 1;
                if self.ensure_populated_after_poll(cx, cz) {
                    self.prefetch_chunk_data(cx, cz);
                    done += 1;
                } else {
                    pending.push_back((cx, cz));
                }
            }

            // Collect finished ones without waiting on any single chunk.
            let mut progress = false;
            let count = pending.len();
            for _ in 0..count {
                let Some((cx, cz)) = pending.pop_front() else {
                    break;
                };
                if self.ensure_populated_after_poll(cx, cz) {
                    self.prefetch_chunk_data(cx, cz);
                    done += 1;
                    progress = true;
                } else {
                    pending.push_back((cx, cz));
                }
            }

            if progress {
                idle = 0;
            } else {
                self.poll_chunk_workers();
                idle += 1;
                if idle.is_multiple_of(4) {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                } else {
                    std::thread::yield_now();
                }
            }

            if last_report.elapsed() >= std::time::Duration::from_millis(1000) {
                tracing::info!(
                    "Preparing spawn area {}%",
                    (done * 100 / coords.len()).min(100)
                );
                last_report = std::time::Instant::now();
            }
        }

        self.poll_chunk_workers();
        tracing::info!(
            "Preparing spawn area 100% ({} chunks in {:?})",
            done,
            started.elapsed()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_chunks_are_installed_in_bounded_tick_slices() {
        let mut world = World::new(1);
        world.world_loaded = false;
        let chunk = Arc::new(crate::worldgen::generator::GeneratedChunk {
            blocks: vec![(0, 0); 256 * crate::world::WORLD_HEIGHT as usize],
            biomes: vec![0; 256],
            heights: vec![0; 256],
        });
        let chunks = (0..130)
            .map(|x| ((x, 0), Arc::clone(&chunk)))
            .collect::<HashMap<_, _>>();
        let mut prepared = PreparedLoadedWorld {
            legacy_seed: None,
            populated: std::collections::HashSet::new(),
            modifications: super::ModIndex::new(),
            block_entities: super::BlockEntityMap::default(),
            entity_records: HashMap::with_hasher(std::hash::BuildHasherDefault::default()),
            bedrock_chunks: chunks,
            populated_bedrock_chunks: std::collections::HashSet::new(),
            stored_index: HashMap::with_hasher(std::hash::BuildHasherDefault::default()),
            metadata_installed: false,
            raw_chunk_count: 130,
            valid_chunk_count: 130,
            prepare_time: std::time::Duration::ZERO,
        };

        assert!(!world.apply_loaded_world(prepared));
        assert_eq!(world.stored_loaded_len(), 64);
        assert!(!world.world_loaded);

        prepared = world.load_install.take().unwrap();
        assert!(!world.apply_loaded_world(prepared));
        assert_eq!(world.stored_loaded_len(), 128);
        assert!(!world.world_loaded);

        prepared = world.load_install.take().unwrap();
        assert!(world.apply_loaded_world(prepared));
        assert_eq!(world.stored_loaded_len(), 130);
        assert!(world.world_loaded);
    }
}
