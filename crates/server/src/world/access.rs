use super::*;
use crate::worldgen::generator::SEA_LEVEL;

impl World {
    pub(super) fn insert_modification(&mut self, pos: (i32, i32, i32), state: (u8, u8)) {
        let chunk = (pos.0 >> 4, pos.2 >> 4);
        let bucket = self
            .modifications
            .entry(chunk)
            .or_insert_with(|| Arc::new(ModMap::default()));
        if bucket.get(&pos) == Some(&state) {
            return;
        }
        Arc::make_mut(bucket).insert(pos, state);
    }

    pub(super) fn remove_modification(&mut self, pos: (i32, i32, i32)) -> Option<(u8, u8)> {
        let chunk = (pos.0 >> 4, pos.2 >> 4);
        let bucket = self.modifications.get_mut(&chunk)?;
        bucket.get(&pos)?;
        let removed = Arc::make_mut(bucket).remove(&pos)?;
        if bucket.is_empty() {
            self.modifications.remove(&chunk);
        }
        Some(removed)
    }

    pub(super) fn base_block(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        if !(0..WORLD_HEIGHT).contains(&y) {
            return (BLOCK_AIR, 0);
        }
        let x = clamp_block(x);
        let z = clamp_block(z);
        let chunk = self.generated_chunk(x >> 4, z >> 4);
        chunk.column(x & 15, z & 15)[y as usize]
    }

    pub(super) fn get_block_read(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        let x = clamp_block(x);
        let z = clamp_block(z);
        if let Some(block) = self
            .modifications
            .get(&(x >> 4, z >> 4))
            .and_then(|chunk| chunk.get(&(x, y, z)))
        {
            *block
        } else {
            self.base_block(x, y, z)
        }
    }

    pub fn get_block(&mut self, x: i32, y: i32, z: i32) -> (u8, u8) {
        self.poll_world_load();
        self.get_block_read(x, y, z)
    }

    /// Read a block without polling background loading. Used by per-tick
    /// entity physics, which must never stall on the world loader.
    #[inline]
    pub fn peek_block(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        self.get_block_read(x, y, z)
    }

    pub fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8, data: u8) -> (u8, u8) {
        let x = clamp_block(x);
        let z = clamp_block(z);
        if !(0..WORLD_HEIGHT).contains(&y) {
            return (BLOCK_AIR, 0);
        }
        let old = self.get_block(x, y, z);
        let new = (id, data & crate::blocks::ids::METADATA_MASK);
        if old == new {
            return old;
        }
        let ck = (x >> 4, z >> 4);
        if self.base_block(x, y, z) == new {
            self.remove_modification((x, y, z));
        } else {
            self.insert_modification((x, y, z), new);
        }
        // Keep the last payload as the base for a light diff: when the rebuilt
        // payload arrives, only neighbours whose light really changed are
        // re-serialized and re-sent.
        // Payloads are large, so the stash is capped; dropping it only costs a
        // conservative relight, never correctness.
        const MAX_PREV_PAYLOADS: usize = 128;
        match self.chunk_cache.remove(&ck) {
            Some(old_payload) => {
                if self.chunk_prev_payload.len() >= MAX_PREV_PAYLOADS {
                    self.chunk_prev_payload.clear();
                }
                self.chunk_prev_payload.entry(ck).or_insert(old_payload);
            }
            None => {
                // Nothing cached to diff against: conservatively relight the
                // whole neighbourhood (light can cross one chunk border).
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        if dx != 0 || dz != 0 {
                            self.invalidate_chunk_light(ck.0 + dx, ck.1 + dz);
                        }
                    }
                }
            }
        }
        self.bump_chunk_data_ver(ck);
        self.dirty_chunks.insert(ck);
        self.mark_save_dirty(ck.0, ck.1);
        old
    }

    pub fn spawn_point(&self) -> (f32, f32, f32) {
        let mut best: Option<(i32, i32, i32)> = None;
        for radius in 0..64i32 {
            let r = radius;
            for dx in -r..=r {
                for dz in -r..=r {
                    if dx.abs() != r && dz.abs() != r {
                        continue;
                    }
                    let chunk = self.generated_chunk(dx >> 4, dz >> 4);
                    let lx = dx & 15;
                    let lz = dz & 15;
                    let biome = chunk.biome_at(lx, lz);
                    if biome.is_oceanic() || biome == Biome::RIVER || biome == Biome::BEACH {
                        continue;
                    }
                    let top_y = chunk.heights[(lz * 16 + lx) as usize];
                    if top_y > SEA_LEVEL {
                        best = Some((dx, top_y, dz));
                        break;
                    }
                }
                if best.is_some() {
                    break;
                }
            }
            if best.is_some() {
                break;
            }
        }
        let (x, y, z) = best.unwrap_or((0, SEA_LEVEL + 7, 0));
        (x as f32 + 0.5, y as f32, z as f32 + 0.5)
    }
}
