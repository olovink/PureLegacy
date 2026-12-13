use super::*;

impl World {
    pub(super) fn poll_population(&mut self) {
        let _prof = crate::profiler::scope("world.poll_population");
        for result in self.pop_worker.drain_completed(2) {
            let (cx, cz) = (result.ticket.x, result.ticket.z);
            let applied = self.apply_population(&result.ticket, result.changes);
            self.pipeline.complete_population(result.ticket, applied);
            if applied {
                self.prefetch_chunk_data(cx, cz);
            }
        }
    }

    pub(super) fn snapshot_modifications_for_region(&self, cx: i32, cz: i32) -> ModSnapshot {
        let mut chunks = HashMap::with_capacity(9);
        for dz in -1..=1 {
            for dx in -1..=1 {
                let coord = (cx + dx, cz + dz);
                if let Some(bucket) = self.modifications.get(&coord) {
                    chunks.insert(coord, Arc::clone(bucket));
                }
            }
        }
        ModSnapshot { chunks }
    }

    /// Reap storage acknowledgements without blocking the game tick.
    #[cfg(test)]
    pub fn ensure_populated(&mut self, chunk_x: i32, chunk_z: i32) -> bool {
        if !self.world_loaded {
            self.poll_world_load();
        }
        self.poll_chunk_generation();
        self.ensure_populated_after_poll(chunk_x, chunk_z)
    }

    /// Pipeline stage used by the chunk streamer after it has polled all
    /// workers once for this pass. Avoids repeating result application for
    /// every chunk in the same streaming batch.
    pub fn ensure_populated_after_poll(&mut self, chunk_x: i32, chunk_z: i32) -> bool {
        let _prof = crate::profiler::scope("world.ensure_populated");
        if !self.world_loaded {
            return false;
        }
        let chunk_x = clamp_chunk(chunk_x);
        let chunk_z = clamp_chunk(chunk_z);
        if self.pipeline.is_populated(chunk_x, chunk_z) {
            return true;
        }

        // Persisted chunks are authoritative: never run population over them
        // again (that would rewrite identical data and mark them dirty).
        let center = (chunk_x, chunk_z);
        if self.stored_index.contains_key(&center)
            && self.stored_get(center).is_some()
            && self.stored_meta_populated(&center)
        {
            self.pipeline.mark_generated(chunk_x, chunk_z);
            self.pipeline.mark_populated(chunk_x, chunk_z);
            return true;
        }

        // Stage 1: terrain generation. Neighbours must exist before population
        // so features can read and write across all eight borders. Base
        // generation runs on background workers; if any neighbour is not ready,
        // request it and let the caller retry later.
        if self.pipeline.is_populated(chunk_x, chunk_z) {
            return true;
        }
        if self.pipeline.is_population_blocked(chunk_x, chunk_z) {
            return false;
        }
        let mut chunks: [[Option<Arc<GeneratedChunk>>; 3]; 3] =
            std::array::from_fn(|_| std::array::from_fn(|_| None));
        let mut missing_base = false;
        {
            let _prof = crate::profiler::scope("world.ensure.neighbour_lookup");
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let (nx, nz) = (chunk_x + dx, chunk_z + dz);
                    let clamped = (clamp_chunk(nx), clamp_chunk(nz));
                    if clamped != (nx, nz) {
                        continue;
                    }
                    match self.try_ready_generated_chunk(nx, nz) {
                        Some(chunk) => {
                            self.pipeline.mark_generated(clamped.0, clamped.1);
                            chunks[(dz + 1) as usize][(dx + 1) as usize] = Some(chunk);
                        }
                        None => {
                            missing_base = true;
                        }
                    }
                }
            }
        }
        if missing_base {
            return false;
        }

        // Stage 2: reserve the chunk and its 3x3 neighbourhood. Streaming must
        // make forward progress, so bypass the queue-size limit; locks still
        // prevent overlapping 3x3 population passes.
        let reserved = {
            let _prof = crate::profiler::scope("world.ensure.reserve_population");
            self.pipeline.begin_population(chunk_x, chunk_z, true)
        };
        let ticket = match reserved {
            Ok(ticket) => ticket,
            Err(e) => {
                tracing::debug!(chunk_x, chunk_z, ?e, "Chunk population could not start");
                let populated = self.pipeline.is_populated(chunk_x, chunk_z);
                if populated {
                    self.prefetch_chunk_data(chunk_x, chunk_z);
                }
                return populated;
            }
        };

        // Stage 3: populate isolated copies. Feature code cannot observe or
        // mutate live world state, so a failure can never leave half-written
        // structures at a chunk border.
        let seed = self.generator.seed();
        let modifications = {
            let _prof = crate::profiler::scope("world.ensure.snapshot_modifications");
            self.snapshot_modifications_for_region(chunk_x, chunk_z)
        };
        let enqueue_result = {
            let _prof = crate::profiler::scope("world.ensure.enqueue_population");
            self.pop_worker.enqueue(PopJob {
                ticket,
                cx: chunk_x,
                cz: chunk_z,
                seed,
                chunks,
                modifications,
                settings: self.generator.settings().clone(),
                sea_level: self.generator.sea_level(),
                map_features_enabled: true,
                biome_source: Arc::clone(&self.generator),
            })
        };
        if let Err(ticket) = enqueue_result {
            self.pipeline.complete_population(ticket, false);
        }
        false
    }

    /// Commit a population result if every chunk it touched is still at the
    /// generation observed when the pass started.
    pub(super) fn apply_population(
        &mut self,
        ticket: &PopulationTicket,
        changes: PopulationChanges,
    ) -> bool {
        let _prof = crate::profiler::scope("world.apply_population");
        if !self.population_result_is_current(ticket) {
            self.pipeline.record_stale_result();
            return false;
        }

        // The workspace has already resolved the final value of every block it
        // wrote. Comparing against base terrain lets us both add edits and
        // revert edits that a previous neighbour spilled into this area.
        for (&(x, y, z), write) in &changes.writes {
            let base_state = write.base_state.unwrap_or_else(|| self.base_block(x, y, z));
            let state = write.state;
            if base_state == state {
                self.remove_modification((x, y, z));
            } else {
                self.insert_modification((x, y, z), state);
            }
        }
        self.pending_minecart_spawns.extend(changes.minecart_spawns);
        self.pending_container_spawns
            .extend(changes.container_spawns);

        // Population always finalises the centre, even when this pass happened
        // to emit no blocks, because the chunk's persisted state changes.
        let center = (ticket.x, ticket.z);
        let mut changed = changes.touched;
        changed.insert(center);
        for &(cx, cz) in &changed {
            self.pipeline.invalidate(cx, cz);
            self.chunk_cache.remove(&(cx, cz));
            self.bump_chunk_data_ver((cx, cz));
            // Persist only chunks that have runtime modifications or were loaded
            // from storage. Purely generated/populated chunks are deterministic
            // and can be regenerated on restart, avoiding heavy DB writes.
            if self.modifications.contains_key(&(cx, cz)) || self.stored_contains(&(cx, cz)) {
                self.mark_save_dirty(cx, cz);
            }
            if (cx, cz) != center {
                // A spilled write changed a neighbour after it may already have
                // been sent, so it needs a network resend. The centre is
                // serialised immediately by the caller that triggered this pass;
                // marking it dirty would resend identical data on the next tick.
                self.dirty_chunks.insert((cx, cz));
            }
        }
        true
    }

    /// Drain chest minecarts produced by population passes. The entity
    /// manager lives on the server, so the world only queues them.
    pub fn take_pending_minecart_spawns(
        &mut self,
    ) -> Vec<crate::worldgen::block_access::MinecartSpawn> {
        std::mem::take(&mut self.pending_minecart_spawns)
    }

    /// Drain filled containers produced by population passes.
    pub fn take_pending_container_spawns(
        &mut self,
    ) -> Vec<crate::worldgen::block_access::ContainerSpawn> {
        std::mem::take(&mut self.pending_container_spawns)
    }

    pub(super) fn population_result_is_current(&self, ticket: &PopulationTicket) -> bool {
        // Validate the whole neighbourhood the pass could read from, not only
        // the chunks it happened to write. A concurrent edit to any input chunk
        // makes the result stale, exactly like LiteCore dropping a completed
        // async chunk whose expected generation no longer matches.
        ticket
            .observed()
            .all(|((cx, cz), expected)| self.pipeline.is_current(cx, cz, expected))
    }
}
