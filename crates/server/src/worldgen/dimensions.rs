//! Vanilla 1.12.2 dimension generators.
//!
//! The overworld implementation remains in [`super::generator`]. These two
//! generators mirror the terrain contract of `ChunkGeneratorHell` and
//! `ChunkGeneratorEnd`, allowing the same asynchronous chunk pipeline to be
//! reused for Nether and End worlds.

// These generators are not wired into world selection yet.
#![allow(dead_code)]

use super::biome::Biome;
use super::generator::{ChunkGenerator, GeneratedChunk};
use super::java_random::JavaRandom;
use super::noise112::{NoiseGeneratorOctaves, NoiseGeneratorSimplex};
use super::settings::ChunkGeneratorSettings;
use crate::blocks::ids::{BEDROCK, END_STONE, GRAVEL, LAVA, NETHERRACK, SOUL_SAND};

#[derive(Clone)]
pub struct HellGenerator {
    seed: i64,
    settings: ChunkGeneratorSettings,
    low: NoiseGeneratorOctaves,
    high: NoiseGeneratorOctaves,
    selector: NoiseGeneratorOctaves,
    slow_gravel_noise: NoiseGeneratorOctaves,
    surface_noise: NoiseGeneratorOctaves,
}

impl HellGenerator {
    pub fn new(seed: i64) -> Self {
        let settings = ChunkGeneratorSettings {
            sea_level: 32,
            ..Default::default()
        };
        let mut random = JavaRandom::new(seed);
        let low = NoiseGeneratorOctaves::new(&mut random, 16);
        let high = NoiseGeneratorOctaves::new(&mut random, 16);
        let selector = NoiseGeneratorOctaves::new(&mut random, 8);
        let slow_gravel_noise = NoiseGeneratorOctaves::new(&mut random, 4);
        let surface_noise = NoiseGeneratorOctaves::new(&mut random, 4);
        let _scale = NoiseGeneratorOctaves::new(&mut random, 10);
        let _depth = NoiseGeneratorOctaves::new(&mut random, 16);
        Self {
            seed,
            settings,
            low,
            high,
            selector,
            slow_gravel_noise,
            surface_noise,
        }
    }

    fn density(&self, chunk_x: i32, chunk_z: i32) -> Vec<f64> {
        const XZ: usize = 5;
        const Y: usize = 17;
        let len = XZ * Y * XZ;
        let (x, z) = (chunk_x * 4, chunk_z * 4);
        let mut low = vec![0.0; len];
        let mut high = vec![0.0; len];
        let mut selector = vec![0.0; len];
        self.low
            .generate(&mut low, x, 0, z, XZ, Y, XZ, 684.412, 2053.236, 684.412);
        self.high
            .generate(&mut high, x, 0, z, XZ, Y, XZ, 684.412, 2053.236, 684.412);
        self.selector
            .generate(&mut selector, x, 0, z, XZ, Y, XZ, 8.55515, 34.2206, 8.55515);
        let mut vertical = [0.0f64; Y];
        for (y, value) in vertical.iter_mut().enumerate() {
            *value = (y as f64 * std::f64::consts::PI * 6.0 / Y as f64).cos() * 2.0;
            let edge = if y > Y / 2 {
                (Y - 1 - y) as f64
            } else {
                y as f64
            };
            if edge < 4.0 {
                let d = 4.0 - edge;
                *value -= d * d * d * 10.0;
            }
        }
        let mut out = vec![0.0; len];
        let mut idx = 0;
        for _ in 0..(XZ * XZ) {
            for (gy, &vertical_value) in vertical.iter().enumerate() {
                let a = low[idx] / 512.0;
                let b = high[idx] / 512.0;
                let blend = (selector[idx] / 10.0 + 1.0) / 2.0;
                let mut d = a + (b - a) * blend - vertical_value;
                if gy > Y - 4 {
                    let fade = (((gy - (Y - 4)) as f32) / 3.0) as f64;
                    d = d * (1.0 - fade) - 10.0 * fade;
                }
                out[idx] = d;
                idx += 1;
            }
        }
        out
    }
}

impl ChunkGenerator for HellGenerator {
    fn seed(&self) -> i64 {
        self.seed
    }
    fn biome_at(&self, _x: i32, _z: i32) -> Biome {
        Biome::HELL
    }
    fn settings(&self) -> &ChunkGeneratorSettings {
        &self.settings
    }
    fn generate_base_chunk(&self, chunk_x: i32, chunk_z: i32) -> GeneratedChunk {
        const LEVELS: usize = 17;
        let density = self.density(chunk_x, chunk_z);
        let mut raw = vec![0u8; 16 * 128 * 16];
        for gx in 0..4 {
            for gz in 0..4 {
                let bases = [
                    (gx * 5 + gz) * LEVELS,
                    (gx * 5 + gz + 1) * LEVELS,
                    ((gx + 1) * 5 + gz) * LEVELS,
                    ((gx + 1) * 5 + gz + 1) * LEVELS,
                ];
                for gy in 0..16 {
                    let mut d = [
                        density[bases[0] + gy],
                        density[bases[1] + gy],
                        density[bases[2] + gy],
                        density[bases[3] + gy],
                    ];
                    let step_y = [0, 1, 2, 3].map(|i| (density[bases[i] + gy + 1] - d[i]) * 0.125);
                    for sy in 0..8 {
                        let mut a = d[0];
                        let mut b = d[1];
                        let step_x_a = (d[2] - d[0]) * 0.25;
                        let step_x_b = (d[3] - d[1]) * 0.25;
                        for sx in 0..4 {
                            let step_z = (b - a) * 0.25;
                            let mut value = a;
                            for sz in 0..4 {
                                let (bx, by, bz) = (gx * 4 + sx, gy * 8 + sy, gz * 4 + sz);
                                raw[(by * 16 + bz) * 16 + bx] =
                                    if by < 32 || value > 0.0 { LAVA } else { 0 };
                                if value > 0.0 {
                                    raw[(by * 16 + bz) * 16 + bx] = NETHERRACK;
                                }
                                value += step_z;
                            }
                            a += step_x_a;
                            b += step_x_b;
                        }
                        for i in 0..4 {
                            d[i] += step_y[i];
                        }
                    }
                }
            }
        }
        // Bedrock ceiling/floor masks and vanilla netherrack surface pass.
        let mut random = JavaRandom::new(
            (chunk_x as i64)
                .wrapping_mul(341_873_128_712)
                .wrapping_add((chunk_z as i64).wrapping_mul(132_897_987_541)),
        );
        let mut slow_sand = vec![0.0; 256];
        let mut gravel = vec![0.0; 256];
        let mut exclusivity = vec![0.0; 256];
        self.slow_gravel_noise.generate(
            &mut slow_sand,
            chunk_x * 16,
            0,
            chunk_z * 16,
            16,
            16,
            1,
            0.03125,
            0.03125,
            1.0,
        );
        self.slow_gravel_noise.generate(
            &mut gravel,
            chunk_x * 16,
            109,
            chunk_z * 16,
            16,
            1,
            16,
            0.03125,
            1.0,
            0.03125,
        );
        self.surface_noise.generate(
            &mut exclusivity,
            chunk_x * 16,
            0,
            chunk_z * 16,
            16,
            16,
            1,
            0.0625,
            0.0625,
            0.0625,
        );
        for z in 0..16i32 {
            for x in 0..16i32 {
                let noise_idx = (x + z * 16) as usize;
                let soul_sand = slow_sand[noise_idx] + random.next_double() * 0.2 > 0.0;
                let gravel_surface = gravel[noise_idx] + random.next_double() * 0.2 > 0.0;
                let surface_depth =
                    (exclusivity[noise_idx] / 3.0 + 3.0 + random.next_double() * 0.25) as i32;
                let mut remaining = -1;
                for y in (0..128i32).rev() {
                    let idx = ((y * 16 + z) * 16 + x) as usize;
                    let bedrock_layer =
                        y < 127 - random.next_int_bounded(5) && y > random.next_int_bounded(5);
                    if bedrock_layer {
                        if raw[idx] == NETHERRACK {
                            if remaining == -1 {
                                let mut top = NETHERRACK;
                                let mut filler = NETHERRACK;
                                if surface_depth <= 0 {
                                    top = 0;
                                } else if (60..=64).contains(&y) && gravel_surface {
                                    top = GRAVEL;
                                }
                                if (60..=64).contains(&y) && soul_sand {
                                    top = SOUL_SAND;
                                    filler = SOUL_SAND;
                                }
                                if y < 64 && top == 0 {
                                    top = LAVA;
                                }
                                remaining = surface_depth;
                                raw[idx] = if y >= 63 { top } else { filler };
                            } else if remaining > 0 {
                                remaining -= 1;
                                if remaining == 0
                                    && raw[idx] == NETHERRACK
                                    && soul_sand
                                    && (60..=64).contains(&y)
                                {
                                    raw[idx] = SOUL_SAND;
                                }
                            }
                        } else {
                            remaining = -1;
                        }
                    } else {
                        raw[idx] = BEDROCK;
                    }
                }
            }
        }
        let wh = crate::world::WORLD_HEIGHT as usize;
        let mut blocks = vec![(0, 0); 256 * wh];
        let mut heights = vec![0; 256];
        for z in 0..16 {
            for x in 0..16 {
                let col = z * 16 + x;
                for y in 0..128 {
                    let id = raw[(y * 16 + z) * 16 + x];
                    blocks[col * wh + y] = (id, 0);
                    if id != 0 && id != LAVA {
                        heights[col] = y as i32 + 1;
                    }
                }
            }
        }
        GeneratedChunk {
            blocks,
            biomes: vec![Biome::HELL.id(); 256],
            heights,
        }
    }
}

pub struct EndGenerator {
    seed: i64,
    settings: ChunkGeneratorSettings,
    low: NoiseGeneratorOctaves,
    high: NoiseGeneratorOctaves,
    selector: NoiseGeneratorOctaves,
    islands: NoiseGeneratorSimplex,
}

/// Selects one of the vanilla 1.12.2 generator families.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeneratorKind {
    Overworld,
    Flat,
    Hell,
    End,
}

impl EndGenerator {
    pub fn new(seed: i64) -> Self {
        let settings = ChunkGeneratorSettings {
            sea_level: 0,
            ..Default::default()
        };
        let mut random = JavaRandom::new(seed);
        let low = NoiseGeneratorOctaves::new(&mut random, 16);
        let high = NoiseGeneratorOctaves::new(&mut random, 16);
        let selector = NoiseGeneratorOctaves::new(&mut random, 8);
        let _scale = NoiseGeneratorOctaves::new(&mut random, 10);
        let _depth = NoiseGeneratorOctaves::new(&mut random, 16);
        let islands = NoiseGeneratorSimplex::new(&mut random);
        Self {
            seed,
            settings,
            low,
            high,
            selector,
            islands,
        }
    }

    fn island_height(&self, x: i32, z: i32, local_x: i32, local_z: i32) -> f32 {
        let fx = (x * 2 + local_x) as f32;
        let fz = (z * 2 + local_z) as f32;
        let mut height = (100.0 - (fx * fx + fz * fz).sqrt() * 8.0).clamp(-100.0, 80.0);
        for ox in -12..=12 {
            for oz in -12..=12 {
                let ix = (x + ox) as i64;
                let iz = (z + oz) as i64;
                if ix * ix + iz * iz <= 4096 || self.islands.get_value(ix as f64, iz as f64) >= -0.9
                {
                    continue;
                }
                let scale = ((ix as f32).abs() * 3439.0 + (iz as f32).abs() * 147.0) % 13.0 + 9.0;
                let dx = (local_x - ox * 2) as f32;
                let dz = (local_z - oz * 2) as f32;
                let island = (100.0 - (dx * dx + dz * dz).sqrt() * scale).clamp(-100.0, 80.0);
                height = height.max(island);
            }
        }
        height
    }

    fn density(&self, chunk_x: i32, chunk_z: i32) -> Vec<f64> {
        const XZ: usize = 3;
        const Y: usize = 33;
        let mut low = vec![0.0; XZ * Y * XZ];
        let mut high = vec![0.0; XZ * Y * XZ];
        let mut selector = vec![0.0; XZ * Y * XZ];
        let (x, z) = (chunk_x * 2, chunk_z * 2);
        self.low
            .generate(&mut low, x, 0, z, XZ, Y, XZ, 1368.824, 684.412, 1368.824);
        self.high
            .generate(&mut high, x, 0, z, XZ, Y, XZ, 1368.824, 684.412, 1368.824);
        self.selector.generate(
            &mut selector,
            x,
            0,
            z,
            XZ,
            Y,
            XZ,
            17.1103,
            4.277575,
            17.1103,
        );
        let mut out = vec![0.0; low.len()];
        let mut index = 0;
        for gx in 0..XZ {
            for gz in 0..XZ {
                let island = self.island_height(chunk_x, chunk_z, gx as i32, gz as i32) as f64;
                for gy in 0..Y {
                    let a = low[index] / 512.0;
                    let b = high[index] / 512.0;
                    let blend = (selector[index] / 10.0 + 1.0) / 2.0;
                    let mut d = a + (b - a) * blend - 8.0 + island;
                    if gy > 14 {
                        let fade = (((gy - 14) as f32) / 64.0).clamp(0.0, 1.0) as f64;
                        d = d * (1.0 - fade) - 3000.0 * fade;
                    }
                    if gy < 8 {
                        let fade = ((8 - gy) as f32 / 7.0) as f64;
                        d = d * (1.0 - fade) - 30.0 * fade;
                    }
                    out[index] = d;
                    index += 1;
                }
            }
        }
        out
    }
}

impl ChunkGenerator for EndGenerator {
    fn seed(&self) -> i64 {
        self.seed
    }
    fn biome_at(&self, _x: i32, _z: i32) -> Biome {
        Biome::END
    }
    fn settings(&self) -> &ChunkGeneratorSettings {
        &self.settings
    }
    fn generate_base_chunk(&self, chunk_x: i32, chunk_z: i32) -> GeneratedChunk {
        const LEVELS: usize = 33;
        let density = self.density(chunk_x, chunk_z);
        let mut raw = vec![0u8; 16 * 128 * 16];
        for gx in 0..2 {
            for gz in 0..2 {
                let bases = [
                    (gx * 3 + gz) * LEVELS,
                    (gx * 3 + gz + 1) * LEVELS,
                    ((gx + 1) * 3 + gz) * LEVELS,
                    ((gx + 1) * 3 + gz + 1) * LEVELS,
                ];
                for gy in 0..32 {
                    let mut d = [
                        density[bases[0] + gy],
                        density[bases[1] + gy],
                        density[bases[2] + gy],
                        density[bases[3] + gy],
                    ];
                    let step_y = [0, 1, 2, 3].map(|i| (density[bases[i] + gy + 1] - d[i]) * 0.25);
                    for sy in 0..4 {
                        let mut a = d[0];
                        let mut b = d[1];
                        let step_x_a = (d[2] - d[0]) * 0.125;
                        let step_x_b = (d[3] - d[1]) * 0.125;
                        for sx in 0..8 {
                            let step_z = (b - a) * 0.125;
                            let mut value = a;
                            for sz in 0..8 {
                                let (bx, by, bz) = (gx * 8 + sx, gy * 4 + sy, gz * 8 + sz);
                                if by < 128 && value > 0.0 {
                                    raw[(by * 16 + bz) * 16 + bx] = END_STONE;
                                }
                                value += step_z;
                            }
                            a += step_x_a;
                            b += step_x_b;
                        }
                        for i in 0..4 {
                            d[i] += step_y[i];
                        }
                    }
                }
            }
        }
        let wh = crate::world::WORLD_HEIGHT as usize;
        let mut blocks = vec![(0, 0); 256 * wh];
        let mut heights = vec![0; 256];
        for z in 0..16 {
            for x in 0..16 {
                let column = z * 16 + x;
                for y in 0..128 {
                    let id = raw[(y * 16 + z) * 16 + x];
                    blocks[column * wh + y] = (id, 0);
                    if id != 0 {
                        heights[column] = y as i32 + 1;
                    }
                }
            }
        }
        GeneratedChunk {
            blocks,
            biomes: vec![Biome::END.id(); 256],
            heights,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::ids::{DIRT, GRASS};
    use crate::worldgen::flat::ChunkGeneratorFlat;

    #[test]
    fn dimensions_are_deterministic_and_use_expected_biomes() {
        let hell = HellGenerator::new(42);
        let end = EndGenerator::new(42);
        assert_eq!(hell.generate_base_chunk(0, 0).biome_at(0, 0), Biome::HELL);
        assert_eq!(end.generate_base_chunk(0, 0).biome_at(0, 0), Biome::END);
        assert_eq!(
            hell.generate_base_chunk(1, 2).blocks,
            hell.generate_base_chunk(1, 2).blocks
        );
        assert_eq!(
            end.generate_base_chunk(1, 2).blocks,
            end.generate_base_chunk(1, 2).blocks
        );
        let nether_chunk = hell.generate_base_chunk(0, 0);
        assert!(nether_chunk.blocks.iter().any(|&(id, _)| id == NETHERRACK));
        assert!(nether_chunk.blocks.iter().any(|&(id, _)| id == BEDROCK));
        assert!(nether_chunk.blocks.iter().any(|&(id, _)| id == LAVA));
        let center = end.generate_base_chunk(0, 0);
        assert!(center.blocks.iter().any(|&(id, _)| id == END_STONE));
        assert!(
            center.heights.iter().copied().max().unwrap_or_default() > 40,
            "center island height {:?}",
            center.heights.iter().copied().max()
        );
    }

    #[test]
    fn flat_default_has_vanilla_layers() {
        let generator = ChunkGeneratorFlat::new(1, false, None);
        let chunk = generator.generate_chunk(0, 0);
        assert_eq!(chunk.column(0, 0)[0].0, BEDROCK);
        assert_eq!(chunk.column(0, 0)[1].0, DIRT);
        assert_eq!(chunk.column(0, 0)[3].0, GRASS);
    }
}
