use super::*;

const MAX_DIRTY_CHUNKS_PER_FLUSH: usize = 4;
const SAVE_RETRY_BACKOFF_TICKS: u8 = 10;
const SHUTDOWN_RETRY_ATTEMPTS: u32 = 3;
const MAX_SHUTDOWN_DRAIN_ITERATIONS: u32 = 10_000;

impl World {
    pub(super) fn mark_save_dirty(&mut self, cx: i32, cz: i32) {
        self.save_seq = self.save_seq.wrapping_add(1);
        if self.save_seq == 0 {
            self.save_seq = 1;
        }
        let seq = self.save_seq;
        self.save_dirty.insert((cx, cz), seq);
        // Snapshot for an older generation is now stale. Keep it only if it's
        // still inflight for that exact generation (retry on failure will reuse it).
        if let Some((snap_gen, _)) = self.save_snapshots.get(&(cx, cz)) {
            if *snap_gen != seq && self.save_inflight.get(&(cx, cz)) != Some(snap_gen) {
                self.save_snapshots.remove(&(cx, cz));
            }
        }
    }

    /// Keep a failed generation pending unless a newer edit is already queued.

    pub(super) fn restore_save_dirty(&mut self, cx: i32, cz: i32, generation: u64) {
        match self.save_dirty.get(&(cx, cz)) {
            Some(&current) if current >= generation => {}
            _ => {
                self.save_dirty.insert((cx, cz), generation);
            }
        }
    }

    pub(super) fn try_snapshot_chunk(
        &mut self,
        cx: i32,
        cz: i32,
        generation: u64,
    ) -> Option<crate::world_storage::ChunkSnapshot> {
        let _prof = crate::profiler::scope("world.snapshot_chunk");
        if let Some((snap_gen, snap_data)) = self.save_snapshots.get(&(cx, cz)) {
            if *snap_gen == generation {
                return Some(crate::world_storage::ChunkSnapshot {
                    cx,
                    cz,
                    populated: self.pipeline.is_populated(cx, cz),
                    generation,
                    data: Arc::clone(snap_data),
                });
            }
        }

        if let Some(data) = self.chunk_cache.get(&(cx, cz)).cloned() {
            let dominated_by_inflight =
                self.save_snapshots
                    .get(&(cx, cz))
                    .is_some_and(|(snap_gen, _)| {
                        *snap_gen != generation
                            && self.save_inflight.get(&(cx, cz)) == Some(snap_gen)
                    });
            if !dominated_by_inflight {
                self.save_snapshots
                    .insert((cx, cz), (generation, Arc::clone(&data)));
            }
            return Some(crate::world_storage::ChunkSnapshot {
                cx,
                cz,
                populated: self.pipeline.is_populated(cx, cz),
                generation,
                data,
            });
        }

        // Cache miss: enqueue async build and let flush_save retry later.
        let _ = self.try_chunk_data(cx, cz);
        None
    }

    pub(super) fn snapshot_chunk(
        &mut self,
        cx: i32,
        cz: i32,
        generation: u64,
    ) -> crate::world_storage::ChunkSnapshot {
        if let Some(snap) = self.try_snapshot_chunk(cx, cz, generation) {
            return snap;
        }
        let _prof = crate::profiler::scope("world.snapshot_chunk.sync_fallback");
        let data = self.chunk_data(cx, cz);
        let dominated_by_inflight =
            self.save_snapshots
                .get(&(cx, cz))
                .is_some_and(|(snap_gen, _)| {
                    *snap_gen != generation && self.save_inflight.get(&(cx, cz)) == Some(snap_gen)
                });
        if !dominated_by_inflight {
            self.save_snapshots
                .insert((cx, cz), (generation, Arc::clone(&data)));
        }
        crate::world_storage::ChunkSnapshot {
            cx,
            cz,
            populated: self.pipeline.is_populated(cx, cz),
            generation,
            data,
        }
    }

    /// Drain completed background base-chunk generations into the cache.

    pub fn poll_storage(&mut self) {
        self.poll_chunk_generation();
        let Some(storage) = self.storage.as_ref() else {
            return;
        };
        let results = storage.poll_results();
        for result in results {
            let coord = (result.cx, result.cz);
            if self.save_inflight.get(&coord) == Some(&result.generation) {
                self.save_inflight.remove(&coord);
            }
            if !result.ok {
                self.restore_save_dirty(result.cx, result.cz, result.generation);
            } else {
                // Drop snapshot if no longer needed by dirty/inflight state.
                let dirty_gen = self.save_dirty.get(&coord).copied();
                let inflight_gen = self.save_inflight.get(&coord).copied();
                let needed = dirty_gen.or(inflight_gen);
                match needed {
                    Some(g) => {
                        if let Some((snap_gen, _)) = self.save_snapshots.get(&coord) {
                            if *snap_gen != g {
                                self.save_snapshots.remove(&coord);
                            }
                        }
                    }
                    None => {
                        self.save_snapshots.remove(&coord);
                    }
                }
            }
        }
    }

    /// Queue dirty chunks to the write-behind worker. Disk I/O never blocks the
    /// game tick; if the bounded queue is full the remainder stays dirty.

    pub fn flush_save(&mut self) {
        let _prof = crate::profiler::scope("world.flush_save");
        self.poll_storage();
        if self.storage.is_none() {
            self.save_dirty.clear();
            self.save_snapshots.clear();
            return;
        }
        if self.save_dirty.is_empty() {
            self.save_backoff_ticks = 0;
            return;
        }
        if self.save_backoff_ticks > 0 {
            self.save_backoff_ticks -= 1;
            return;
        }

        // Bound the work done in a single tick. Snapshotting a chunk is a
        // 32k-block lookup; draining thousands at once would spike the tick.
        // Untaken entries stay dirty for the next tick (or shutdown drain).
        let keys: Vec<(i32, i32)> = self
            .save_dirty
            .keys()
            .take(MAX_DIRTY_CHUNKS_PER_FLUSH)
            .copied()
            .collect();
        let dirty: Vec<((i32, i32), u64)> = keys
            .into_iter()
            .filter_map(|key| {
                self.save_dirty
                    .remove(&key)
                    .map(|generation| (key, generation))
            })
            .collect();
        let mut idx = 0usize;
        while idx < dirty.len() {
            let mut batch =
                Vec::with_capacity(crate::world_storage::MAX_SAVE_BATCH.min(dirty.len() - idx));
            while idx < dirty.len() && batch.len() < crate::world_storage::MAX_SAVE_BATCH {
                let ((cx, cz), generation) = dirty[idx];
                idx += 1;
                match self.try_snapshot_chunk(cx, cz, generation) {
                    Some(snap) => batch.push(snap),
                    None => {
                        // Async payload build queued; retry next tick without blocking.
                        self.restore_save_dirty(cx, cz, generation);
                    }
                }
            }

            let keys: Vec<((i32, i32), u64)> = batch
                .iter()
                .map(|snap| ((snap.cx, snap.cz), snap.generation))
                .collect();
            let Some(storage) = self.storage.as_ref() else {
                return;
            };
            match storage.try_save(batch) {
                Ok(()) => {
                    self.save_backoff_ticks = 0;
                    for (coord, generation) in keys {
                        self.save_inflight.insert(coord, generation);
                    }
                }
                Err(unsent) => {
                    self.save_backoff_ticks = SAVE_RETRY_BACKOFF_TICKS;
                    for snap in unsent {
                        self.restore_save_dirty(snap.cx, snap.cz, snap.generation);
                    }
                    for &((cx, cz), generation) in &dirty[idx..] {
                        self.restore_save_dirty(cx, cz, generation);
                    }
                    return;
                }
            }
        }
    }

    pub fn shutdown_storage(&mut self) {
        if self.storage.is_none() {
            self.save_dirty.clear();
            self.save_snapshots.clear();
            return;
        }

        // Drain everything, blocking on the bounded queue so no edit is lost.
        // Snapshotting never populates chunks, so draining cannot enqueue new
        // dirty work and this terminates once all pending chunks are sent.
        // If the disk rejects a batch we get it back through the ack channel
        // and retry a few times before giving up.
        for attempt in 0..SHUTDOWN_RETRY_ATTEMPTS {
            let mut guard = 0u32;
            while !self.save_dirty.is_empty() {
                self.poll_storage();
                guard += 1;
                if guard > MAX_SHUTDOWN_DRAIN_ITERATIONS {
                    tracing::warn!(
                        "Storage shutdown still has {} dirty chunks; flushing anyway",
                        self.save_dirty.len()
                    );
                    break;
                }
                let dirty: Vec<((i32, i32), u64)> = self.save_dirty.drain().collect();
                let mut batch =
                    Vec::with_capacity(crate::world_storage::MAX_SAVE_BATCH.min(dirty.len()));
                for ((cx, cz), generation) in dirty {
                    batch.push(self.snapshot_chunk(cx, cz, generation));
                    if batch.len() >= crate::world_storage::MAX_SAVE_BATCH {
                        self.send_batch_blocking(std::mem::take(&mut batch));
                    }
                }
                if !batch.is_empty() {
                    self.send_batch_blocking(batch);
                }
            }

            if let Some(storage) = self.storage.as_ref() {
                if !storage.flush() {
                    tracing::warn!(
                        "Storage flush failed during shutdown; pending writes may be lost"
                    );
                }
            }
            self.poll_storage();
            if self.save_dirty.is_empty() {
                break;
            }
            tracing::warn!(
                attempt,
                dirty = self.save_dirty.len(),
                "Retrying failed chunk writes during shutdown"
            );
        }
        if !self.save_dirty.is_empty() {
            tracing::error!(
                dirty = self.save_dirty.len(),
                "Could not persist some chunks before shutdown"
            );
        }
        // The retry loop already flushed the worker on its last pass, so all
        // acknowledged writes are durable before the thread is joined.
        self.save_snapshots.clear();
        self.save_inflight.clear();
        if let Some(mut storage) = self.storage.take() {
            storage.shutdown();
        }
    }

    pub(super) fn send_batch_blocking(&mut self, batch: Vec<crate::world_storage::ChunkSnapshot>) {
        let keys: Vec<((i32, i32), u64)> = batch
            .iter()
            .map(|snap| ((snap.cx, snap.cz), snap.generation))
            .collect();
        let Some(storage) = self.storage.as_ref() else {
            return;
        };
        match storage.save_blocking(batch) {
            Ok(()) => {
                for (coord, generation) in keys {
                    self.save_inflight.insert(coord, generation);
                }
            }
            Err(unsent) => {
                for snap in unsent {
                    self.restore_save_dirty(snap.cx, snap.cz, snap.generation);
                }
            }
        }
    }

    /// Storage counters for `/status` or periodic logging.

    pub fn storage_metrics(&self) -> Option<Arc<crate::world_storage::StorageMetrics>> {
        self.storage.as_ref().map(|storage| storage.metrics())
    }

    pub fn save_player(&self, player: &crate::server::player::Player) -> bool {
        let Some(storage) = self.storage.as_ref() else {
            return false;
        };
        let saved = player.to_saved();
        let key = crate::world_storage::player_key(&saved.name);
        let data = crate::world_storage::encode_saved_player(&saved);
        let ok = storage.save_player(key, data);
        if !ok {
            tracing::warn!("Failed to queue player save for {}", saved.name);
        }
        ok
    }

    pub fn load_player(&self, name: &str) -> Option<crate::world_storage::SavedPlayer> {
        let storage = self.storage.as_ref()?;
        let key = crate::world_storage::player_key(name);
        let data = storage.load_player(key)?;
        crate::world_storage::decode_saved_player(&data)
    }

    /// Container slots stored in a block entity.
    pub fn block_entity(&self, pos: (i32, i32, i32)) -> Option<&Vec<protocol::types::Item>> {
        self.block_entities.get(&pos)
    }

    /// Store and persist container slots.
    pub fn set_block_entity(&mut self, pos: (i32, i32, i32), items: Vec<protocol::types::Item>) {
        if let Some(storage) = self.storage.as_ref() {
            let data = crate::world_storage::encode_container_items(&items);
            storage.save_block_entity(pos, data);
        }
        self.block_entities.insert(pos, items);
    }

    /// Remove a container block entity, persisting the deletion.
    pub fn remove_block_entity(
        &mut self,
        pos: (i32, i32, i32),
    ) -> Option<Vec<protocol::types::Item>> {
        let removed = self.block_entities.remove(&pos)?;
        if let Some(storage) = self.storage.as_ref() {
            storage.save_block_entity(pos, Vec::new());
        }
        Some(removed)
    }

    /// Drain chunks dirtied by block changes (population cross-border writes, etc).

    pub fn take_dirty_chunks(&mut self) -> Vec<(i32, i32)> {
        if self.dirty_chunks.is_empty() {
            return Vec::new();
        }
        self.dirty_chunks.drain().collect()
    }
}
