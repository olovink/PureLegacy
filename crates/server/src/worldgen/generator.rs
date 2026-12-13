//! Vanilla 1.12.2 overworld terrain generator, ported directly from
//! `net.minecraft.world.gen.ChunkGeneratorOverworld`.
//!
//! The Java pipeline is preserved exactly: 16-octave limit noises, 8-octave
//! main noise, the 5 x 5 x 33 density grid, biome-weighted height
//! interpolation, surface replacement, caves and ravines. The only translation
//! below the generator is the block-state layer, which uses Bedrock legacy ids
//! and clips the Java primer to the Bedrock-visible world height.
//! Population runs separately, matching `ChunkGeneratorOverworld.populate`.

use super::biome::{
    Biome, BLOCK_AIR, BLOCK_BEDROCK, BLOCK_GRAVEL, BLOCK_ICE, BLOCK_SAND, BLOCK_SANDSTONE,
    BLOCK_STONE, BLOCK_WATER,
};
use super::genlayer::BiomeProvider;
use super::java_random::JavaRandom;
use super::mapgen::{generate_caves, generate_ravines};
use super::noise112::{NoiseGeneratorOctaves, NoiseGeneratorPerlin};
use super::primer::{ChunkPrimer, CHUNK_AREA};
use super::settings::ChunkGeneratorSettings;
// Population is performed by `World` after terrain, caves and ravines, matching
// `ChunkGeneratorOverworld.populate`.

pub const SEA_LEVEL: i32 = 63;
/// Bedrock-visible output height. The Java primer remains 256 blocks tall.
pub const MAX_GEN_HEIGHT: i32 = crate::world::WORLD_HEIGHT;
pub const CHUNK_SIZE: i32 = crate::world::CHUNK_SIZE;

const GRID_NODES: usize = 5;
const DENSITY_SAMPLES_Y: usize = 33;
const NOISE_VOLUME: usize = GRID_NODES * DENSITY_SAMPLES_Y * GRID_NODES;

/// Generated 16 x `MAX_GEN_HEIGHT` x 16 chunk, stored in z-major column order.
#[derive(Clone, Debug)]
pub struct GeneratedChunk {
    /// 256 columns of `MAX_GEN_HEIGHT` blocks: `index = lz * 16 + lx`.
    pub blocks: Vec<(u8, u8)>,
    /// Legacy biome ids, also z-major.
    pub biomes: Vec<u8>,
    /// Highest non-air, non-water block + 1 for every column.
    pub heights: Vec<i32>,
}

/// Common contract for the vanilla 1.12 chunk generators.
///
/// Generation and population are deliberately separate: callers can generate
/// neighbouring base chunks in parallel, then run population with the world's
/// isolated neighbourhood workspace. Implementations must be deterministic for
/// a `(seed, chunk_x, chunk_z)` tuple and must not mutate shared state.
pub trait ChunkGenerator: Send + Sync {
    fn seed(&self) -> i64;
    fn biome_at(&self, x: i32, z: i32) -> Biome;
    fn generate_base_chunk(&self, chunk_x: i32, chunk_z: i32) -> GeneratedChunk;
    fn settings(&self) -> &ChunkGeneratorSettings;
    fn sea_level(&self) -> i32 {
        self.settings().sea_level
    }

    #[inline]
    fn generate_chunk(&self, chunk_x: i32, chunk_z: i32) -> GeneratedChunk {
        self.generate_base_chunk(chunk_x, chunk_z)
    }

    /// Biome lookup for a rectangular area. Structure placement scans large
    /// squares; implementations backed by a `BiomeProvider` override this with
    /// one batched layer call.
    fn biomes_in_area(&self, x: i32, z: i32, width: i32, height: i32) -> Vec<Biome> {
        let mut out = Vec::with_capacity((width.max(0) * height.max(0)) as usize);
        for dz in 0..height {
            for dx in 0..width {
                out.push(self.biome_at(x + dx, z + dz));
            }
        }
        out
    }
}

impl<T: ChunkGenerator + ?Sized> ChunkGenerator for std::sync::Arc<T> {
    fn seed(&self) -> i64 {
        (**self).seed()
    }

    fn biome_at(&self, x: i32, z: i32) -> Biome {
        (**self).biome_at(x, z)
    }

    fn generate_base_chunk(&self, chunk_x: i32, chunk_z: i32) -> GeneratedChunk {
        (**self).generate_base_chunk(chunk_x, chunk_z)
    }

    fn settings(&self) -> &ChunkGeneratorSettings {
        (**self).settings()
    }

    fn biomes_in_area(&self, x: i32, z: i32, width: i32, height: i32) -> Vec<Biome> {
        (**self).biomes_in_area(x, z, width, height)
    }
}

impl GeneratedChunk {
    #[inline]
    pub fn column(&self, lx: i32, lz: i32) -> &[(u8, u8)] {
        let start = (lz * CHUNK_SIZE + lx) as usize * MAX_GEN_HEIGHT as usize;
        &self.blocks[start..start + MAX_GEN_HEIGHT as usize]
    }

    #[inline]
    pub fn biome_at(&self, lx: i32, lz: i32) -> Biome {
        Biome::from_id(self.biomes[(lz * CHUNK_SIZE + lx) as usize])
    }
}

pub struct WorldGenerator {
    pub seed: i64,
    settings: ChunkGeneratorSettings,
    biome_provider: BiomeProvider,
    min_limit_noise: NoiseGeneratorOctaves,
    max_limit_noise: NoiseGeneratorOctaves,
    main_noise: NoiseGeneratorOctaves,
    surface_noise: NoiseGeneratorPerlin,
    _scale_noise: NoiseGeneratorOctaves,
    depth_noise: NoiseGeneratorOctaves,
    _forest_noise: NoiseGeneratorOctaves,
    temperature_noise: NoiseGeneratorPerlin,
    biome_weights: [f32; 25],
}

impl WorldGenerator {
    pub fn new(seed: i64) -> Self {
        Self::with_settings(seed, ChunkGeneratorSettings::default())
    }

    /// `ChunkGeneratorOverworld(world, seed, mapFeaturesEnabled, options)`.
    ///
    /// `settings` mirrors `ChunkGeneratorSettings`; in reference the ocean
    /// block is `LAVA` when `useLavaOceans` is set and `world.setSeaLevel`.
    pub fn with_settings(seed: i64, settings: ChunkGeneratorSettings) -> Self {
        let seed_i64 = seed;
        // Noise generators are constructed in exactly the same order as Java.
        let mut random = JavaRandom::new(seed_i64);
        let min_limit_noise = NoiseGeneratorOctaves::new(&mut random, 16);
        let max_limit_noise = NoiseGeneratorOctaves::new(&mut random, 16);
        let main_noise = NoiseGeneratorOctaves::new(&mut random, 8);
        let surface_noise = NoiseGeneratorPerlin::new(&mut random, 4);
        let scale_noise = NoiseGeneratorOctaves::new(&mut random, 10);
        let depth_noise = NoiseGeneratorOctaves::new(&mut random, 16);
        let forest_noise = NoiseGeneratorOctaves::new(&mut random, 8);
        let temperature_noise = NoiseGeneratorPerlin::new(&mut JavaRandom::new(1234), 1);

        let mut biome_weights = [0.0f32; 25];
        for x in -2..=2i32 {
            for z in -2..=2i32 {
                let weight = 10.0f32 / ((x * x + z * z) as f32 + 0.2f32).sqrt();
                biome_weights[(x + 2 + (z + 2) * 5) as usize] = weight;
            }
        }

        Self {
            seed,
            biome_provider: BiomeProvider::with_settings(seed_i64, &settings),
            settings,
            min_limit_noise,
            max_limit_noise,
            main_noise,
            surface_noise,
            _scale_noise: scale_noise,
            depth_noise,
            _forest_noise: forest_noise,
            temperature_noise,
            biome_weights,
        }
    }

    pub fn biome_at(&self, x: i32, z: i32) -> Biome {
        self.biome_provider.get_biome(x, z)
    }

    /// `ChunkGeneratorOverworld(world, seed, mapFeaturesEnabled, optionsJson)`:
    /// `optionsJson` is parsed by `ChunkGeneratorSettings.Factory.jsonToFactory`.
    #[allow(dead_code)]
    pub fn with_options_json(seed: i64, options_json: &str) -> Self {
        let settings =
            super::settings::ChunkGeneratorSettingsFactory::json_to_factory(options_json).build();
        Self::with_settings(seed, settings)
    }

    /// Full vanilla `ChunkGeneratorSettings` in use.
    pub fn settings(&self) -> &ChunkGeneratorSettings {
        &self.settings
    }

    /// `worldObj.setSeaLevel(settings.seaLevel)`.
    #[allow(dead_code)]
    pub fn sea_level(&self) -> i32 {
        self.settings.sea_level
    }

    /// `ChunkGeneratorOverworld.oceanBlock`.
    pub fn ocean_block(&self) -> u8 {
        if self.settings.use_lava_oceans {
            crate::blocks::ids::LAVA
        } else {
            BLOCK_WATER
        }
    }

    #[inline]
    fn noise_index(gx: usize, gy: usize, gz: usize) -> usize {
        (gx * GRID_NODES + gz) * DENSITY_SAMPLES_Y + gy
    }

    #[inline]
    fn clamped_lerp(a: f64, b: f64, t: f64) -> f64 {
        a + (b - a) * t.clamp(0.0, 1.0)
    }

    /// `ChunkGeneratorOverworld.generateHeightmap()`.
    fn generate_heightmap(
        &self,
        x: i32,
        z: i32,
        biomes: &[Biome],
        height_map: &mut [f64; NOISE_VOLUME],
    ) {
        let s = &self.settings;
        let coordinate_scale = s.coordinate_scale as f64;
        let height_scale = s.height_scale as f64;
        let mut depth_region = [0.0f64; GRID_NODES * GRID_NODES];
        self.depth_noise.generate_2d(
            &mut depth_region,
            x,
            z,
            GRID_NODES,
            GRID_NODES,
            s.depth_noise_scale_x as f64,
            s.depth_noise_scale_z as f64,
        );

        let mut main_region = [0.0f64; NOISE_VOLUME];
        self.main_noise.generate(
            &mut main_region,
            x,
            0,
            z,
            GRID_NODES,
            DENSITY_SAMPLES_Y,
            GRID_NODES,
            (s.coordinate_scale / s.main_noise_scale_x) as f64,
            (s.height_scale / s.main_noise_scale_y) as f64,
            (s.coordinate_scale / s.main_noise_scale_z) as f64,
        );

        let mut min_region = [0.0f64; NOISE_VOLUME];
        let mut max_region = [0.0f64; NOISE_VOLUME];
        self.min_limit_noise.generate_pair(
            &self.max_limit_noise,
            &mut min_region,
            &mut max_region,
            x,
            0,
            z,
            GRID_NODES,
            DENSITY_SAMPLES_Y,
            GRID_NODES,
            coordinate_scale,
            height_scale,
            coordinate_scale,
        );

        for gx in 0..GRID_NODES {
            for gz in 0..GRID_NODES {
                let mut depth_scale_sum = 0.0f32;
                let mut depth_sum = 0.0f32;
                let mut weight_sum = 0.0f32;
                let center_biome = biomes[gx + 2 + (gz + 2) * 10];

                for offset_z in -2..=2i32 {
                    for offset_x in -2..=2i32 {
                        let biome = biomes[(gx as i32 + offset_x + 2) as usize
                            + (gz as i32 + offset_z + 2) as usize * 10];
                        let depth =
                            s.biome_depth_offset + biome.base_height() * s.biome_depth_weight;
                        let scale =
                            s.biome_scale_offset + biome.height_variation() * s.biome_scale_weight;
                        let mut weight = self.biome_weights
                            [(offset_x + 2 + (offset_z + 2) * 5) as usize]
                            / (depth + 2.0f32);
                        if biome.base_height() > center_biome.base_height() {
                            weight /= 2.0f32;
                        }
                        depth_scale_sum += scale * weight;
                        depth_sum += depth * weight;
                        weight_sum += weight;
                    }
                }

                let mut scale = depth_scale_sum / weight_sum;
                let depth = (depth_sum / weight_sum * 4.0f32 - 1.0f32) / 8.0f32;
                scale = scale * 0.9f32 + 0.1f32;

                let mut offset = depth_region[gx * GRID_NODES + gz] / 8000.0;
                if offset < 0.0 {
                    offset *= -0.3;
                }
                offset = offset * 3.0 - 2.0;
                if offset < 0.0 {
                    offset /= 2.0;
                    if offset < -1.0 {
                        offset = -1.0;
                    }
                    offset /= 1.4;
                    offset /= 2.0;
                } else {
                    if offset > 1.0 {
                        offset = 1.0;
                    }
                    offset /= 8.0;
                }

                let mut adjusted_depth = depth as f64 + offset * 0.2;
                adjusted_depth = adjusted_depth * s.base_size as f64 / 8.0;
                let base = s.base_size as f64 + adjusted_depth * 4.0;

                for y in 0..DENSITY_SAMPLES_Y {
                    let mut vertical =
                        (y as f64 - base) * s.stretch_y as f64 * 128.0 / 256.0 / scale as f64;
                    if vertical < 0.0 {
                        vertical *= 4.0;
                    }

                    let index = Self::noise_index(gx, y, gz);
                    let lower = min_region[index] / s.lower_limit_scale as f64;
                    let upper = max_region[index] / s.upper_limit_scale as f64;
                    let blend = (main_region[index] / 10.0 + 1.0) / 2.0;
                    let mut density = Self::clamped_lerp(lower, upper, blend) - vertical;

                    if y > 29 {
                        // Java: (double)((float)(l1 - 29) / 3.0F)
                        let fade = (((y - 29) as f32) / 3.0f32) as f64;
                        density = density * (1.0 - fade) + -10.0 * fade;
                    }

                    height_map[index] = density;
                }
            }
        }
    }

    /// `ChunkGeneratorOverworld.setBlocksInChunk()`.
    fn set_blocks_in_chunk(&self, chunk_x: i32, chunk_z: i32, primer: &mut ChunkPrimer) {
        let mut height_map = [0.0f64; NOISE_VOLUME];
        {
            let _p = crate::profiler::scope("gen.heightmap");
            let biomes = self.biome_provider.get_biomes_for_generation(
                chunk_x * 4 - 2,
                chunk_z * 4 - 2,
                10,
                10,
            );
            self.generate_heightmap(chunk_x * 4, chunk_z * 4, &biomes, &mut height_map);
        }

        let _p = crate::profiler::scope("gen.interp");
        for x_cell in 0..4usize {
            let node_a = x_cell * 5;
            let node_c = (x_cell + 1) * 5;
            for z_cell in 0..4usize {
                let a = (node_a + z_cell) * 33;
                let b = (node_a + z_cell + 1) * 33;
                let c = (node_c + z_cell) * 33;
                let d = (node_c + z_cell + 1) * 33;

                for y_node in 0..32usize {
                    let mut d1 = height_map[a + y_node];
                    let mut d2 = height_map[b + y_node];
                    let mut d3 = height_map[c + y_node];
                    let mut d4 = height_map[d + y_node];
                    let step1 = (height_map[a + y_node + 1] - d1) * 0.125;
                    let step2 = (height_map[b + y_node + 1] - d2) * 0.125;
                    let step3 = (height_map[c + y_node + 1] - d3) * 0.125;
                    let step4 = (height_map[d + y_node + 1] - d4) * 0.125;

                    for y8 in 0..8usize {
                        let mut e1 = d1;
                        let mut e2 = d2;
                        let f1 = (d3 - d1) * 0.25;
                        let f2 = (d4 - d2) * 0.25;

                        for x4 in 0..4usize {
                            let step_x = (e2 - e1) * 0.25;
                            let mut density = e1 - step_x;
                            for z4 in 0..4usize {
                                density += step_x;
                                let lx = (x_cell * 4 + x4) as i32;
                                let ly = (y_node * 8 + y8) as i32;
                                let lz = (z_cell * 4 + z4) as i32;
                                if density > 0.0 {
                                    unsafe { primer.set_unchecked(lx, ly, lz, BLOCK_STONE) };
                                } else if ly < self.settings.sea_level {
                                    unsafe { primer.set_unchecked(lx, ly, lz, self.ocean_block()) };
                                }
                            }
                            e1 += f1;
                            e2 += f2;
                        }

                        d1 += step1;
                        d2 += step2;
                        d3 += step3;
                        d4 += step4;
                    }
                }
            }
        }
    }

    fn temperature_at(&self, biome: Biome, x: i32, y: i32, z: i32) -> f32 {
        if y <= 64 {
            return biome.temperature();
        }
        let noise_x = (x as f32 / 8.0f32) as f64;
        let noise_z = (z as f32 / 8.0f32) as f64;
        let noise = self.temperature_noise.get_value(noise_x, noise_z) * 4.0;
        biome.temperature() - (noise as f32 + y as f32 - 64.0) * 0.05 / 30.0
    }

    /// `Biome.generateBiomeTerrain()` with Bedrock block ids.
    ///
    /// Vanilla passes the world position to `genTerrainBlocks`, but the primer
    /// itself is written at `(z & 15, x & 15)` while temperature is sampled at
    /// the un-swapped world position. `temp_x`/`temp_z` keep that split exact,
    /// and `local_x`/`local_z` are the primer write coordinates.
    fn generate_biome_terrain(
        &self,
        biome: Biome,
        random: &mut JavaRandom,
        primer: &mut ChunkPrimer,
        temp: (i32, i32),
        local: (i32, i32),
        noise_value: f64,
    ) {
        let (temp_x, temp_z) = temp;
        let (local_x, local_z) = local;
        let sea_level = self.settings.sea_level;
        let mut top_block = biome.top_block();
        let mut filler_block = biome.filler_block();
        let mut depth = -1i32;
        let layers = (noise_value / 3.0 + 3.0 + random.next_double() * 0.25) as i32;

        for y in (0..=255).rev() {
            if y <= random.next_int_bounded(5) {
                unsafe { primer.set_unchecked(local_x, y, local_z, BLOCK_BEDROCK) };
                continue;
            }

            let block = unsafe { primer.get_state_unchecked(local_x, y, local_z).0 };
            if block == BLOCK_AIR {
                depth = -1;
            } else if block == BLOCK_STONE {
                if depth == -1 {
                    if layers <= 0 {
                        top_block = BLOCK_AIR;
                        filler_block = BLOCK_STONE;
                    } else if y >= sea_level - 4 && y <= sea_level + 1 {
                        top_block = biome.top_block();
                        filler_block = biome.filler_block();
                    }

                    if y < sea_level && (top_block == BLOCK_AIR) {
                        top_block = if self.temperature_at(biome, temp_x, y, temp_z) < 0.15 {
                            BLOCK_ICE
                        } else {
                            BLOCK_WATER
                        };
                    }

                    depth = layers;

                    if y >= sea_level - 1 {
                        unsafe { primer.set_unchecked(local_x, y, local_z, top_block) };
                    } else if y < sea_level - 7 - layers {
                        top_block = BLOCK_AIR;
                        filler_block = BLOCK_STONE;
                        unsafe { primer.set_unchecked(local_x, y, local_z, BLOCK_GRAVEL) };
                    } else {
                        unsafe { primer.set_unchecked(local_x, y, local_z, filler_block) };
                    }
                } else if depth > 0 {
                    depth -= 1;
                    unsafe { primer.set_unchecked(local_x, y, local_z, filler_block) };

                    if depth == 0 && filler_block == BLOCK_SAND && layers > 1 {
                        depth = random.next_int_bounded(4) + (y - 63).max(0);
                        filler_block = BLOCK_SANDSTONE;
                    }
                }
            }
        }
    }

    /// `ChunkGeneratorOverworld.replaceBiomeBlocks()`.
    fn replace_biome_blocks(
        &self,
        chunk_x: i32,
        chunk_z: i32,
        random: &mut JavaRandom,
        primer: &mut ChunkPrimer,
        biomes: &[Biome],
    ) {
        let mut depth_buffer = [0.0f64; 256];
        // The 8-argument Java overload discards its last argument (`1.0`) and
        // always uses the 9-argument default continuity of `0.5`.
        self.surface_noise.get_region(
            &mut depth_buffer,
            (chunk_x * 16) as f64,
            (chunk_z * 16) as f64,
            16,
            16,
            0.0625,
            0.0625,
            0.5,
        );

        // Java loops `i` (world x) outer and `j` (world z) inner, but indexes
        // the biome/depth buffers as `j + i * 16` and writes the primer at
        // `(j, i)`. Replicate that order exactly so the shared `rand` stream
        // and the world-space temperature sample match vanilla.
        for i in 0..16i32 {
            for j in 0..16i32 {
                let index = (j + i * 16) as usize;
                self.generate_biome_terrain(
                    biomes[index],
                    random,
                    primer,
                    (chunk_x * 16 + i, chunk_z * 16 + j),
                    (j, i),
                    depth_buffer[index],
                );
            }
        }
    }

    /// Generate terrain + surface + caves/ravines without population.
    pub fn generate_base_chunk(&self, chunk_x: i32, chunk_z: i32) -> GeneratedChunk {
        let mut primer = ChunkPrimer::new();
        let mut random = JavaRandom::new(
            (chunk_x as i64) * 341_873_128_712 + (chunk_z as i64) * 132_897_987_541,
        );

        {
            let _p = crate::profiler::scope("gen.set_blocks");
            self.set_blocks_in_chunk(chunk_x, chunk_z, &mut primer);
        }
        let biomes = self
            .biome_provider
            .get_biomes(chunk_x * 16, chunk_z * 16, 16, 16);
        {
            let _p = crate::profiler::scope("gen.replace_biome");
            self.replace_biome_blocks(chunk_x, chunk_z, &mut random, &mut primer, &biomes);
        }

        // `if (this.settings.useCaves) ... if (this.settings.useRavines) ...`
        if self.settings.use_caves {
            let _p = crate::profiler::scope("gen.caves");
            generate_caves(self.seed, chunk_x, chunk_z, &mut primer, &biomes);
        }
        if self.settings.use_ravines {
            let _p = crate::profiler::scope("gen.ravines");
            generate_ravines(self.seed, chunk_x, chunk_z, &mut primer, &biomes);
        }

        let _p = crate::profiler::scope("gen.finalize");
        let mut blocks = vec![(0u8, 0u8); CHUNK_AREA * MAX_GEN_HEIGHT as usize];
        let mut heights = [0i32; 256];
        let mut biome_ids = vec![0u8; 256];
        for (i, b) in biomes.iter().enumerate() {
            biome_ids[i] = b.id();
        }

        for lz in 0..16usize {
            for lx in 0..16usize {
                let index = lz * 16 + lx;
                let base_idx = index * MAX_GEN_HEIGHT as usize;
                let mut height = 0i32;
                for y in 0..MAX_GEN_HEIGHT as usize {
                    let state =
                        unsafe { primer.get_state_unchecked(lx as i32, y as i32, lz as i32) };
                    if state.0 != BLOCK_AIR && state.0 != BLOCK_WATER {
                        height = y as i32 + 1;
                    }
                    blocks[base_idx + y] = state;
                }
                heights[index] = height;
            }
        }

        GeneratedChunk {
            blocks,
            biomes: biome_ids,
            heights: heights.to_vec(),
        }
    }

    #[allow(dead_code)]
    pub fn generate_chunk(&self, chunk_x: i32, chunk_z: i32) -> GeneratedChunk {
        self.generate_base_chunk(chunk_x, chunk_z)
    }
}

impl ChunkGenerator for WorldGenerator {
    #[inline]
    fn seed(&self) -> i64 {
        self.seed
    }

    #[inline]
    fn biome_at(&self, x: i32, z: i32) -> Biome {
        WorldGenerator::biome_at(self, x, z)
    }

    #[inline]
    fn generate_base_chunk(&self, chunk_x: i32, chunk_z: i32) -> GeneratedChunk {
        WorldGenerator::generate_base_chunk(self, chunk_x, chunk_z)
    }

    #[inline]
    fn settings(&self) -> &ChunkGeneratorSettings {
        WorldGenerator::settings(self)
    }

    fn biomes_in_area(&self, x: i32, z: i32, width: i32, height: i32) -> Vec<Biome> {
        self.biome_provider.get_biomes(x, z, width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_heightmap_grid_has_825_samples() {
        assert_eq!(NOISE_VOLUME, 825);
        assert_eq!(WorldGenerator::noise_index(4, 32, 4), 824);
    }

    #[test]
    fn generated_chunks_have_vanilla_terrain_and_biomes() {
        let generator = WorldGenerator::new(99_577_524);
        let mut unique_biomes = std::collections::HashSet::new();
        let mut saw_stone = false;
        let mut saw_water = false;

        for cz in 0..4i32 {
            for cx in 0..4i32 {
                let chunk = generator.generate_chunk(cx, cz);
                unique_biomes.extend(chunk.biomes.iter().copied());
                for (column, biome_id) in chunk.biomes.iter().copied().enumerate() {
                    if Biome::from_id(biome_id).is_oceanic() && chunk.heights[column] < SEA_LEVEL {
                        assert_eq!(
                            chunk.column((column % 16) as i32, (column / 16) as i32)
                                [(SEA_LEVEL - 1) as usize]
                                .0,
                            BLOCK_WATER,
                            "ocean column {column} in chunk ({cx}, {cz}) must reach sea level"
                        );
                    }
                }
                for (block, _) in &chunk.blocks {
                    match *block {
                        BLOCK_STONE => saw_stone = true,
                        BLOCK_WATER => saw_water = true,
                        _ => {}
                    }
                }
                for (id, meta) in &chunk.blocks {
                    assert!(
                        crate::blocks::is_valid_state(*id, *meta),
                        "invalid block state {id}:{meta} in chunk ({cx}, {cz})"
                    );
                }
            }
        }

        assert!(unique_biomes.len() > 1, "only one biome generated");
        assert!(saw_stone, "no stone generated");
        assert!(saw_water, "no water generated");
    }

    /// Manual world-generation benchmark; run with:
    /// `cargo test --release -p purelegacy-server benchmark_worldgen_chunks -- --ignored --nocapture`
    #[test]
    #[ignore = "manual performance benchmark"]
    fn benchmark_worldgen_chunks() {
        use std::time::{Duration, Instant};

        const SEED: i64 = 99_577_524;
        const SIDE: i32 = 5;
        let coordinates: Vec<_> = (-2..SIDE - 2)
            .flat_map(|cz| (-2..SIDE - 2).map(move |cx| (cx, cz)))
            .collect();
        let generator = WorldGenerator::new(SEED);

        // Warm up code and caches before collecting timed samples.
        for &(cx, cz) in coordinates.iter().take(2) {
            std::hint::black_box(generator.generate_chunk(cx, cz));
        }

        let mut samples = Vec::with_capacity(5);
        for _ in 0..5 {
            let start = Instant::now();
            for &(cx, cz) in &coordinates {
                std::hint::black_box(generator.generate_chunk(cx, cz));
            }
            samples.push(start.elapsed());
        }
        samples.sort_unstable();
        let median: Duration = samples[samples.len() / 2];
        let chunks = coordinates.len() as f64;
        println!(
            "worldgen benchmark: seed={SEED}, chunks={}, median_total={:.3} ms, median_per_chunk={:.3} ms",
            coordinates.len(),
            median.as_secs_f64() * 1_000.0,
            median.as_secs_f64() * 1_000.0 / chunks,
        );
    }
}
