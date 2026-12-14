//! Java 1.12.2 `ChunkGeneratorOverworld.populate` + `BiomeDecorator`.
//!
//! Population is chunk-wide, uses vanilla `java.util.Random` seeding, writes
//! through `GenWorld` across chunk borders, and runs once per chunk.

use super::biome::Biome;
use super::block_access::*;
use super::features::*;
use super::java_random::JavaRandom;
use super::noise112::NoiseGeneratorPerlin;
use super::settings::ChunkGeneratorSettings;
use crate::blocks::ids::*;

#[derive(Clone, Copy, Debug)]
pub struct DecoratorSettings {
    pub waterlily_per_chunk: i32,
    pub trees_per_chunk: i32,
    pub extra_tree_chance: f32,
    pub flowers_per_chunk: i32,
    pub grass_per_chunk: i32,
    pub dead_bush_per_chunk: i32,
    pub mushrooms_per_chunk: i32,
    pub reeds_per_chunk: i32,
    pub cacti_per_chunk: i32,
    pub sand_per_chunk: i32,
    pub sand_per_chunk2: i32,
    pub clay_per_chunk: i32,
    pub big_mushrooms_per_chunk: i32,
    pub generate_lakes: bool,
}

impl Default for DecoratorSettings {
    fn default() -> Self {
        Self {
            waterlily_per_chunk: 0,
            trees_per_chunk: 0,
            extra_tree_chance: 0.1,
            flowers_per_chunk: 2,
            grass_per_chunk: 1,
            dead_bush_per_chunk: 0,
            mushrooms_per_chunk: 0,
            reeds_per_chunk: 0,
            cacti_per_chunk: 0,
            sand_per_chunk: 1,
            sand_per_chunk2: 3,
            clay_per_chunk: 1,
            big_mushrooms_per_chunk: 0,
            generate_lakes: true,
        }
    }
}

impl DecoratorSettings {
    pub fn for_biome(biome: Biome) -> Self {
        let id = biome.base_id();
        let mut s = Self::default();

        if matches!(id, 2 | 16 | 17 | 25 | 26 | 37 | 38 | 39) {
            s.trees_per_chunk = -999;
        }

        match id {
            21 | 22 => {
                s.trees_per_chunk = 50;
                s.grass_per_chunk = 25;
                s.flowers_per_chunk = 4;
            }
            23 => {
                s.trees_per_chunk = 2;
                s.grass_per_chunk = 25;
                s.flowers_per_chunk = 4;
            }
            2 | 17 => {
                s.trees_per_chunk = -999;
                s.dead_bush_per_chunk = 2;
                s.reeds_per_chunk = 50;
                s.cacti_per_chunk = 10;
            }
            4 | 18 => {
                s.trees_per_chunk = 10;
                s.grass_per_chunk = 2;
            }
            27 | 28 => {
                s.trees_per_chunk = 10;
                s.grass_per_chunk = 2;
            }
            29 => {
                s.trees_per_chunk = -999;
            }
            14 | 15 => {
                s.trees_per_chunk = -100;
                s.flowers_per_chunk = -100;
                s.grass_per_chunk = -100;
                s.mushrooms_per_chunk = 1;
                s.big_mushrooms_per_chunk = 1;
            }
            16 => {
                s.trees_per_chunk = -999;
                s.dead_bush_per_chunk = 0;
                s.reeds_per_chunk = 0;
                s.cacti_per_chunk = 0;
            }
            6 => {
                s.trees_per_chunk = 2;
                s.flowers_per_chunk = 1;
                s.dead_bush_per_chunk = 1;
                s.mushrooms_per_chunk = 8;
                s.reeds_per_chunk = 10;
                s.clay_per_chunk = 1;
                s.waterlily_per_chunk = 4;
                s.sand_per_chunk2 = 0;
                s.sand_per_chunk = 0;
                s.grass_per_chunk = 5;
            }
            5 | 30 | 31 => {
                s.trees_per_chunk = 10;
                s.grass_per_chunk = 1;
                s.mushrooms_per_chunk = 1;
            }
            32 | 33 => {
                s.trees_per_chunk = 10;
                s.grass_per_chunk = 7;
                s.dead_bush_per_chunk = 1;
                s.mushrooms_per_chunk = 3;
            }
            3 | 20 | 34 => {
                s.trees_per_chunk = 3;
            }
            35 => {
                s.trees_per_chunk = 1;
                s.flowers_per_chunk = 4;
                s.grass_per_chunk = 20;
            }
            36 => {
                s.trees_per_chunk = 1;
                s.flowers_per_chunk = 4;
                s.grass_per_chunk = 20;
            }
            37 | 39 => {
                s.trees_per_chunk = -999;
                s.dead_bush_per_chunk = 20;
                s.reeds_per_chunk = 3;
                s.cacti_per_chunk = 5;
                s.flowers_per_chunk = 0;
            }
            38 => {
                s.trees_per_chunk = 5;
                s.dead_bush_per_chunk = 20;
                s.reeds_per_chunk = 3;
                s.cacti_per_chunk = 5;
                s.flowers_per_chunk = 0;
            }
            _ => {}
        }

        if id == 1 {
            s.trees_per_chunk = 0;
            s.extra_tree_chance = 0.05;
            s.flowers_per_chunk = 4;
            s.grass_per_chunk = 10;
        }
        if id == 2 || id == 17 {
            s.trees_per_chunk = -999;
            s.dead_bush_per_chunk = 2;
            s.reeds_per_chunk = 50;
            s.cacti_per_chunk = 10;
        }
        // Flower forest is a forest variant with its own decorator values.
        if biome.id() == 132 {
            s.trees_per_chunk = 6;
            s.flowers_per_chunk = 100;
            s.grass_per_chunk = 1;
        }
        s
    }
}

fn is_desert(biome: Biome) -> bool {
    matches!(biome.id(), 2 | 17)
}
fn is_forest_roofed(biome: Biome) -> bool {
    biome.base_id() == 29
}
fn is_forest_birch(biome: Biome) -> bool {
    matches!(biome.base_id(), 27 | 28)
}
fn is_taiga_mega_spruce(biome: Biome) -> bool {
    matches!(biome.base_id(), 32 | 33)
}
fn is_mesa(biome: Biome) -> bool {
    biome.is_mesa()
}

fn gen_big_tree_chance(biome: Biome, random: &mut JavaRandom) -> TreeKind {
    let id = biome.base_id();
    if is_mesa(biome) {
        return TreeKind::Oak;
    }
    if biome.is_jungle() {
        if random.next_int_bounded(10) == 0 {
            return TreeKind::BigOak;
        } else if random.next_int_bounded(2) == 0 {
            return TreeKind::Jungle;
        } else if biome.id() != 23 && biome.base_id() != 23 && random.next_int_bounded(3) == 0 {
            return TreeKind::MegaJungle;
        } else if random.next_int_bounded(3) == 0 {
            return TreeKind::JungleBush;
        }
        return TreeKind::Jungle;
    }
    if id == 6 {
        return TreeKind::Swamp;
    }
    if id == 35 || id == 36 {
        return TreeKind::Acacia;
    }
    if is_forest_roofed(biome) {
        return if random.next_int_bounded(4) == 0 {
            TreeKind::DarkOak
        } else {
            TreeKind::Canopy
        };
    }
    if is_forest_birch(biome) {
        return TreeKind::Birch;
    }
    if id == 4 || id == 18 {
        if random.next_int_bounded(3) == 0 {
            return TreeKind::BigOak;
        }
        return TreeKind::Oak;
    }
    if id == 32 || id == 33 {
        if random.next_int_bounded(3) == 0 {
            return if !is_taiga_mega_spruce(biome) && random.next_int_bounded(13) != 0 {
                TreeKind::MegaPine
            } else {
                TreeKind::MegaSpruce
            };
        }
        return if random.next_int_bounded(3) == 0 {
            TreeKind::Pine
        } else {
            TreeKind::Spruce
        };
    }
    if id == 5 || id == 30 || id == 31 {
        return if random.next_int_bounded(3) == 0 {
            TreeKind::Pine
        } else {
            TreeKind::Spruce
        };
    }
    if id == 3 || id == 20 || id == 34 {
        if random.next_int_bounded(3) > 0 {
            return TreeKind::Spruce;
        }
        return if random.next_int_bounded(10) == 0 {
            TreeKind::BigOak
        } else {
            TreeKind::Oak
        };
    }
    if random.next_int_bounded(10) == 0 {
        TreeKind::BigOak
    } else {
        TreeKind::Oak
    }
}

fn random_grass(biome: Biome, random: &mut JavaRandom) -> u8 {
    match biome.base_id() {
        5 | 30 | 31 | 32 | 33 => {
            if random.next_int_bounded(5) > 0 {
                TALLGRASS_FERN
            } else {
                TALLGRASS_GRASS
            }
        }
        _ => TALLGRASS_GRASS,
    }
}

fn pick_random_flower(
    biome: Biome,
    random: &mut JavaRandom,
    x: i32,
    z: i32,
    grass_noise: Option<&NoiseGeneratorPerlin>,
) -> (u8, u8) {
    let id = biome.base_id();
    if id == 6 {
        return (POPPY, FLOWER_BLUE_ORCHID);
    }
    if id == 1 {
        let d0 = grass_noise
            .unwrap()
            .get_value(x as f64 / 200.0, z as f64 / 200.0);
        return if d0 < -0.8 {
            match random.next_int_bounded(4) {
                0 => (POPPY, FLOWER_ORANGE_TULIP),
                1 => (POPPY, FLOWER_RED_TULIP),
                2 => (POPPY, FLOWER_PINK_TULIP),
                _ => (POPPY, FLOWER_WHITE_TULIP),
            }
        } else if random.next_int_bounded(3) > 0 {
            match random.next_int_bounded(3) {
                0 => (POPPY, FLOWER_POPPY),
                1 => (POPPY, FLOWER_AZURE_BLUET),
                _ => (POPPY, FLOWER_OXEYE_DAISY),
            }
        } else {
            (DANDELION, 0)
        };
    }
    if random.next_int_bounded(3) > 0 {
        (DANDELION, 0)
    } else {
        (POPPY, FLOWER_POPPY)
    }
}

/// `ChunkGeneratorOverworld.populate`. `settings` is the active
/// [`ChunkGeneratorSettings`]; `map_features_enabled` mirrors
/// `WorldInfo.isMapFeaturesEnabled()` (`mapFeaturesEnabled`).
pub fn populate_chunk(
    world: &mut impl GenWorld,
    chunk_x: i32,
    chunk_z: i32,
    seed: i64,
    map_features_enabled: bool,
    settings: &ChunkGeneratorSettings,
) {
    let i = chunk_x * 16;
    let j = chunk_z * 16;
    let biome = world.biome(i + 16, j + 16);

    // `ChunkGeneratorOverworld.populate` RNG seeding.
    let mut rand = JavaRandom::new(seed);
    let k = rand
        .next_long()
        .wrapping_div(2)
        .wrapping_mul(2)
        .wrapping_add(1);
    let l = rand
        .next_long()
        .wrapping_div(2)
        .wrapping_mul(2)
        .wrapping_add(1);
    rand.set_seed(
        (chunk_x as i64)
            .wrapping_mul(k)
            .wrapping_add(chunk_z as i64)
            .wrapping_mul(l)
            ^ seed,
    );

    // Vanilla generates the ocean monument first, then the other structures.
    if map_features_enabled {
        let _ = super::ocean_monument::generate_ocean_monument(world, seed, chunk_x, chunk_z);
    }

    // Vanilla generates villages before lakes. A generated village suppresses
    // the water-lake roll for this chunk, matching `flag` in
    // `ChunkGeneratorOverworld.populate`.
    let flag = if map_features_enabled && settings.use_villages {
        super::structures::generate_village(world, seed, chunk_x, chunk_z)
    } else {
        false
    };
    if map_features_enabled {
        if settings.use_mine_shafts {
            let _ = super::mineshaft::generate_mineshaft(world, seed, chunk_x, chunk_z);
        }
        if settings.use_temples {
            let _ = super::structures::generate_temple(world, seed, chunk_x, chunk_z);
        }
    }

    {
        let _p = crate::profiler::scope("pop.lakes_dungeons");
        // `useWaterLakes`, `waterLakeChance`; desert biomes skip water lakes.
        if !is_desert(biome)
            && !flag
            && settings.use_water_lakes
            && rand.next_int_bounded(settings.water_lake_chance.max(1)) == 0
        {
            let i1 = rand.next_int_bounded(16) + 8;
            let j1 = rand.next_int_bounded(256);
            let k1 = rand.next_int_bounded(16) + 8;
            gen_lake(world, &mut rand, i + i1, j1, j + k1, WATER);
        }
        // `useLavaLakes`, `lavaLakeChance` (`lavaLakeChance / 10`, `/ 8`).
        // Reference evaluates `nextInt(lavaLakeChance / 10)` before checking
        // `useLavaLakes`, matching vanilla RNG order.
        let lava_lake_chance = settings.lava_lake_chance.max(0);
        if !flag
            && rand.next_int_bounded((lava_lake_chance / 10).max(1)) == 0
            && settings.use_lava_lakes
        {
            let i2 = rand.next_int_bounded(16) + 8;
            let inner = rand.next_int_bounded(248);
            let l2 = rand.next_int_bounded(inner + 8);
            let k3 = rand.next_int_bounded(16) + 8;
            if l2 < world.sea_level() || rand.next_int_bounded((lava_lake_chance / 8).max(1)) == 0 {
                gen_lake(world, &mut rand, i + i2, l2, j + k3, LAVA);
            }
        }

        // `useDungeons`, `dungeonChance`.
        if settings.use_dungeons {
            for _ in 0..settings.dungeon_chance.max(0) {
                let i3 = rand.next_int_bounded(16) + 8;
                let l3 = rand.next_int_bounded(256);
                let l1 = rand.next_int_bounded(16) + 8;
                gen_dungeon(world, &mut rand, i + i3, l3, j + l1);
            }
        }
    }

    {
        let _p = crate::profiler::scope("pop.decorate");
        decorate_biome(world, &mut rand, biome, i, j, settings);
    }

    // Snow + ice pass (`ChunkGeneratorOverworld.populate`).
    let _p = crate::profiler::scope("pop.snow_ice");
    let wh = world.world_height();
    for k2 in 0..16 {
        for j3 in 0..16 {
            let bx = i + 8 + k2;
            let bz = j + 8 + j3;
            // Vanilla `ChunkGeneratorOverworld.populate`:
            // `blockpos1 = getPrecipitationHeight(...)`, `blockpos2 = blockpos1.down()`.
            let precip_y = precipitation_height(world, bx, bz).min(wh);
            let blockpos1_y = precip_y;
            let blockpos2_y = precip_y - 1;
            let biome = world.biome(bx, bz);
            // `World.canBlockFreezeWater(blockpos2)`.
            if get_float_temperature(biome, bx, blockpos2_y, bz) < 0.15
                && is_water(world.id(bx, blockpos2_y, bz))
                && world.meta(bx, blockpos2_y, bz) == 0
            {
                world.set_block(bx, blockpos2_y, bz, ICE, 0);
            }
            // `World.canSnowAt(blockpos1, true)`.
            if get_float_temperature(biome, bx, blockpos1_y, bz) < 0.15
                && world.is_air(bx, blockpos1_y, bz)
                && is_snow_support(world.id(bx, blockpos1_y - 1, bz))
            {
                world.set_block(bx, blockpos1_y, bz, SNOW_LAYER, 0);
            }
        }
    }
}

pub fn decorate_biome(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    biome: Biome,
    i: i32,
    j: i32,
    chunk_settings: &ChunkGeneratorSettings,
) {
    let id = biome.base_id();

    // BiomePlains.decorate (before super.decorate).
    let plains_grass_noise = if id == 1 {
        Some(NoiseGeneratorPerlin::new(&mut JavaRandom::new(1234), 1))
    } else {
        None
    };

    if id == 1 {
        let grass_noise = plains_grass_noise.as_ref().unwrap();
        let d0 = grass_noise.get_value((i + 8) as f64 / 200.0, (j + 8) as f64 / 200.0);
        if d0 >= -0.8 {
            for _ in 0..7 {
                let x = random.next_int_bounded(16) + 8;
                let z = random.next_int_bounded(16) + 8;
                let max = get_height(world, i + x, j + z) + 32;
                if max > 0 {
                    let y = random.next_int_bounded(max);
                    gen_double_plant(world, random, i + x, y, j + z, DOUBLE_GRASS);
                }
            }
        }
        // Sunflower plains adds ten sunflowers on top of the plains pass.
        if biome.id() == 129 {
            for _ in 0..10 {
                let x = random.next_int_bounded(16) + 8;
                let z = random.next_int_bounded(16) + 8;
                let max = get_height(world, i + x, j + z) + 32;
                if max > 0 {
                    let y = random.next_int_bounded(max);
                    gen_double_plant(world, random, i + x, y, j + z, DOUBLE_SUNFLOWER);
                }
            }
        }
    }

    // BiomeSnow.decorate for ice spikes (before super.decorate).
    if biome.id() == 140 {
        for _ in 0..3 {
            let x = random.next_int_bounded(16) + 8;
            let z = random.next_int_bounded(16) + 8;
            let (_, y, _) = get_height_pos(world, i + x, j + z);
            gen_ice_spike(world, random, i + x, y, j + z);
        }
        for _ in 0..2 {
            let x = random.next_int_bounded(16) + 8;
            let z = random.next_int_bounded(16) + 8;
            let (_, y, _) = get_height_pos(world, i + x, j + z);
            gen_ice_path(world, random, i + x, y, j + z, 4);
        }
    }

    // BiomeForest.decorate (before super.decorate).
    if matches!(id, 4 | 18 | 27 | 28 | 29) {
        if is_forest_roofed(biome) {
            for a in 0..4 {
                for b in 0..4 {
                    let x = i + a * 4 + 1 + 8 + random.next_int_bounded(3);
                    let z = j + b * 4 + 1 + 8 + random.next_int_bounded(3);
                    let (_, y, _) = get_height_pos(world, x, z);
                    if random.next_int_bounded(20) == 0 {
                        gen_big_mushroom(world, random, x, y, z, None);
                    } else {
                        let kind = gen_big_tree_chance(biome, random);
                        let _ = gen_tree(world, random, x, y, z, kind);
                    }
                }
            }
        }
        let count = random.next_int_bounded(5) - 3;
        for _ in 0..count.max(0) {
            let plant = match random.next_int_bounded(3) {
                0 => DOUBLE_SYRINGA,
                1 => DOUBLE_ROSE,
                _ => DOUBLE_PAEONIA,
            };
            for _ in 0..5 {
                let x = random.next_int_bounded(16) + 8;
                let z = random.next_int_bounded(16) + 8;
                let max = get_height(world, i + x, j + z) + 32;
                if max <= 0 {
                    continue;
                }
                let y = random.next_int_bounded(max);
                if gen_double_plant(world, random, i + x, y, j + z, plant) {
                    break;
                }
            }
        }
    }

    // BiomeSavanna.decorate (before super.decorate).
    if id == 35 || id == 36 {
        for _ in 0..7 {
            let x = random.next_int_bounded(16) + 8;
            let z = random.next_int_bounded(16) + 8;
            let max = get_height(world, i + x, j + z) + 32;
            if max > 0 {
                let y = random.next_int_bounded(max);
                gen_double_plant(world, random, i + x, y, j + z, DOUBLE_GRASS);
            }
        }
    }

    // Taiga family (taiga, cold taiga, mega taiga and hills) decorates large
    // ferns; without this the fern variant never occurs in the world.
    if matches!(id, 5 | 19 | 30 | 31 | 32 | 33) {
        for _ in 0..5 {
            let x = random.next_int_bounded(16) + 8;
            let z = random.next_int_bounded(16) + 8;
            let max = get_height(world, i + x, j + z) + 32;
            if max > 0 {
                let y = random.next_int_bounded(max);
                gen_double_plant(world, random, i + x, y, j + z, DOUBLE_FERN);
            }
        }
    }

    let mut settings = DecoratorSettings::for_biome(biome);
    if id == 1 {
        // BiomePlains adjusts flowers/grass before super.decorate.
        let grass_noise = plains_grass_noise.as_ref().unwrap();
        let d0 = grass_noise.get_value((i + 8) as f64 / 200.0, (j + 8) as f64 / 200.0);
        if d0 < -0.8 {
            settings.flowers_per_chunk = 15;
            settings.grass_per_chunk = 5;
        } else {
            settings.flowers_per_chunk = 4;
            settings.grass_per_chunk = 10;
        }
    }

    gen_decorations(
        world,
        random,
        biome,
        (i, j),
        settings,
        plains_grass_noise.as_ref(),
        chunk_settings,
    );

    match id {
        2 | 17 => {
            if random.next_int_bounded(1000) == 0 {
                let x = random.next_int_bounded(16) + 8;
                let z = random.next_int_bounded(16) + 8;
                let (_, y, _) = get_height_pos(world, i + x, j + z);
                gen_desert_well(world, i + x, y + 1, j + z);
            }
            // `WorldGenFossils` (desert).
            if random.next_int_bounded(64) == 0 {
                let fx = i + random.next_int_bounded(16);
                let fz = j + random.next_int_bounded(16);
                let (_, fy, _) = get_height_pos(world, fx, fz);
                gen_fossil(world, random, fx, fy, fz);
            }
        }
        3 | 20 | 34 => {
            let count = 3 + random.next_int_bounded(6);
            for _ in 0..count {
                let x = random.next_int_bounded(16);
                let y = random.next_int_bounded(28) + 4;
                let z = random.next_int_bounded(16);
                if world.id(i + x, y, j + z) == STONE {
                    world.set_block(i + x, y, j + z, EMERALD_ORE, 0);
                }
            }
            for _ in 0..7 {
                let x = random.next_int_bounded(16);
                let y = random.next_int_bounded(64);
                let z = random.next_int_bounded(16);
                gen_minable(world, random, i + x, y, j + z, (MONSTER_EGG, 0), 9);
            }
        }
        32 | 33 => {
            let count = random.next_int_bounded(3);
            for _ in 0..count {
                let x = random.next_int_bounded(16) + 8;
                let z = random.next_int_bounded(16) + 8;
                let (_, y, _) = get_height_pos(world, i + x, j + z);
                gen_block_blob(world, random, i + x, y, j + z, COBBLESTONE, 0);
            }
        }
        37..=39 => {
            gen_standard_ore1(world, random, 20, (GOLD_ORE, 0), (32, 80), (i, j), 9);
        }
        6 => {
            // `WorldGenFossils` (swamp).
            if random.next_int_bounded(64) == 0 {
                let fx = i + random.next_int_bounded(16);
                let fz = j + random.next_int_bounded(16);
                let (_, fy, _) = get_height_pos(world, fx, fz);
                gen_fossil(world, random, fx, fy, fz);
            }
        }
        _ => {}
    }

    // BiomeJungle.decorate: one melon and fifty vine attempts.
    if biome.is_jungle() {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let max = (get_height(world, i + x, j + z) * 2).max(1);
        let y = random.next_int_bounded(max);
        gen_melon(world, random, i + x, y, j + z);
        for _ in 0..50 {
            let x = random.next_int_bounded(16) + 8;
            let z = random.next_int_bounded(16) + 8;
            // Start at the surface: `WorldGenVines` climbs upward from here.
            let start = get_height(world, i + x, j + z).clamp(1, world.world_height() - 1);
            gen_vines(world, random, i + x, start, j + z);
        }
    }
}

/// True when a trunk already stands in the 3x3 columns around `(x, y, z)`.
fn tree_trunk_blocked(world: &impl GenWorld, x: i32, y: i32, z: i32) -> bool {
    for dz in -1..=1 {
        for dx in -1..=1 {
            if dx == 0 && dz == 0 {
                continue;
            }
            for dy in -1..=3 {
                let id = world.id(x + dx, y + dy, z + dz);
                if id == LOG || id == LOG2 {
                    return true;
                }
            }
        }
    }
    false
}

fn gen_decorations(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    biome: Biome,
    pos: (i32, i32),
    s: DecoratorSettings,
    grass_noise: Option<&NoiseGeneratorPerlin>,
    chunk_settings: &ChunkGeneratorSettings,
) {
    let (i, j) = pos;
    {
        let _p = crate::profiler::scope("pop.ores");
        generate_ores(world, random, i, j, biome, chunk_settings);
    }
    let _p = crate::profiler::scope("pop.decorations");

    for _ in 0..s.sand_per_chunk2 {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let (x, y, z) = get_top_solid_or_liquid_pos(world, i + x, j + z);
        gen_sand(world, random, x, y, z, SAND, 7);
    }
    for _ in 0..s.clay_per_chunk {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let (x, y, z) = get_top_solid_or_liquid_pos(world, i + x, j + z);
        gen_clay(world, random, x, y, z, 4);
    }
    for _ in 0..s.sand_per_chunk {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let (x, y, z) = get_top_solid_or_liquid_pos(world, i + x, j + z);
        gen_sand(world, random, x, y, z, GRAVEL, 6);
    }

    let mut k1 = s.trees_per_chunk;
    if random.next_float() < s.extra_tree_chance {
        k1 += 1;
    }
    for _ in 0..k1.max(0) {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let (_, y, _) = get_height_pos(world, i + x, j + z);
        let kind = gen_big_tree_chance(biome, random);
        // Adjacent trunks merge into one blob; keep one block of air
        // between neighbouring trees.
        if tree_trunk_blocked(world, i + x, y, j + z) {
            continue;
        }
        let _ = gen_tree(world, random, i + x, y, j + z, kind);
    }

    for _ in 0..s.big_mushrooms_per_chunk.max(0) {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let (_, y, _) = get_height_pos(world, i + x, j + z);
        gen_big_mushroom(world, random, i + x, y, j + z, None);
    }

    for _ in 0..s.flowers_per_chunk.max(0) {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let max = get_height(world, i + x, j + z) + 32;
        if max > 0 {
            let y = random.next_int_bounded(max);
            let flower = pick_random_flower(biome, random, i + x, j + z, grass_noise);
            gen_flower(world, random, i + x, y, j + z, flower);
        }
    }

    for _ in 0..s.grass_per_chunk.max(0) {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let max = get_height(world, i + x, j + z) * 2;
        if max > 0 {
            let y = random.next_int_bounded(max);
            let meta = random_grass(biome, random);
            gen_tall_grass(world, random, i + x, y, j + z, meta);
        }
    }

    for _ in 0..s.dead_bush_per_chunk.max(0) {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let max = get_height(world, i + x, j + z) * 2;
        if max > 0 {
            let y = random.next_int_bounded(max);
            gen_dead_bush(world, random, i + x, y, j + z);
        }
    }

    for _ in 0..s.waterlily_per_chunk.max(0) {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let max = get_height(world, i + x, j + z) * 2;
        if max > 0 {
            let y = random.next_int_bounded(max);
            // WorldGenWaterlily scans down air.
            let mut y = y;
            let mut bx = i + x;
            let mut bz = j + z;
            while y > 0 && world.is_air(bx, y - 1, bz) {
                y -= 1;
            }
            let _ = (&mut bx, &mut bz);
            gen_waterlily(world, random, i + x, y, j + z);
        }
    }

    for _ in 0..s.mushrooms_per_chunk.max(0) {
        if random.next_int_bounded(4) == 0 {
            let x = random.next_int_bounded(16) + 8;
            let z = random.next_int_bounded(16) + 8;
            let (_, y, _) = get_height_pos(world, i + x, j + z);
            gen_mushroom(world, random, i + x, y, j + z, BROWN_MUSHROOM);
        }
        if random.next_int_bounded(8) == 0 {
            let x = random.next_int_bounded(16) + 8;
            let z = random.next_int_bounded(16) + 8;
            let max = get_height(world, i + x, j + z) * 2;
            if max > 0 {
                let y = random.next_int_bounded(max);
                gen_mushroom(world, random, i + x, y, j + z, RED_MUSHROOM);
            }
        }
    }
    if random.next_int_bounded(4) == 0 {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let max = get_height(world, i + x, j + z) * 2;
        if max > 0 {
            let y = random.next_int_bounded(max);
            gen_mushroom(world, random, i + x, y, j + z, BROWN_MUSHROOM);
        }
    }
    if random.next_int_bounded(8) == 0 {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let max = get_height(world, i + x, j + z) * 2;
        if max > 0 {
            let y = random.next_int_bounded(max);
            gen_mushroom(world, random, i + x, y, j + z, RED_MUSHROOM);
        }
    }

    for _ in 0..(s.reeds_per_chunk.max(0) + 10) {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let max = get_height(world, i + x, j + z) * 2;
        if max > 0 {
            let y = random.next_int_bounded(max);
            gen_reed(world, random, i + x, y, j + z);
        }
    }

    if random.next_int_bounded(32) == 0 {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let max = get_height(world, i + x, j + z) * 2;
        if max > 0 {
            let y = random.next_int_bounded(max);
            gen_pumpkin(world, random, i + x, y, j + z);
        }
    }

    for _ in 0..s.cacti_per_chunk.max(0) {
        let x = random.next_int_bounded(16) + 8;
        let z = random.next_int_bounded(16) + 8;
        let max = get_height(world, i + x, j + z) * 2;
        if max > 0 {
            let y = random.next_int_bounded(max);
            gen_cactus(world, random, i + x, y, j + z);
        }
    }

    if s.generate_lakes {
        for _ in 0..50 {
            let x = random.next_int_bounded(16) + 8;
            let z = random.next_int_bounded(16) + 8;
            let max = random.next_int_bounded(248) + 8;
            if max > 0 {
                let y = random.next_int_bounded(max);
                gen_liquids(world, i + x, y, j + z, FLOWING_WATER);
            }
        }
        for _ in 0..20 {
            let x = random.next_int_bounded(16) + 8;
            let z = random.next_int_bounded(16) + 8;
            let inner = random.next_int_bounded(240);
            let middle = random.next_int_bounded(inner + 8);
            let max = random.next_int_bounded(middle + 8);
            gen_liquids(world, i + x, max, j + z, FLOWING_LAVA);
        }
    }
}

/// `BiomeDecorator.generateOres`, driven by [`ChunkGeneratorSettings`].
fn generate_ores(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    i: i32,
    j: i32,
    _biome: Biome,
    s: &ChunkGeneratorSettings,
) {
    // Vanilla order: dirt, gravel, diorite, granite, andesite, coal, iron,
    // gold, redstone, diamond, lapis.
    gen_standard_ore1(
        world,
        random,
        s.dirt_count,
        (DIRT, 0),
        (s.dirt_min_height, s.dirt_max_height),
        (i, j),
        s.dirt_size,
    );
    gen_standard_ore1(
        world,
        random,
        s.gravel_count,
        (GRAVEL, 0),
        (s.gravel_min_height, s.gravel_max_height),
        (i, j),
        s.gravel_size,
    );
    gen_standard_ore1(
        world,
        random,
        s.diorite_count,
        (STONE, STONE_DIORITE),
        (s.diorite_min_height, s.diorite_max_height),
        (i, j),
        s.diorite_size,
    );
    gen_standard_ore1(
        world,
        random,
        s.granite_count,
        (STONE, STONE_GRANITE),
        (s.granite_min_height, s.granite_max_height),
        (i, j),
        s.granite_size,
    );
    gen_standard_ore1(
        world,
        random,
        s.andesite_count,
        (STONE, STONE_ANDESITE),
        (s.andesite_min_height, s.andesite_max_height),
        (i, j),
        s.andesite_size,
    );
    gen_standard_ore1(
        world,
        random,
        s.coal_count,
        (COAL_ORE, 0),
        (s.coal_min_height, s.coal_max_height),
        (i, j),
        s.coal_size,
    );
    gen_standard_ore1(
        world,
        random,
        s.iron_count,
        (IRON_ORE, 0),
        (s.iron_min_height, s.iron_max_height),
        (i, j),
        s.iron_size,
    );
    gen_standard_ore1(
        world,
        random,
        s.gold_count,
        (GOLD_ORE, 0),
        (s.gold_min_height, s.gold_max_height),
        (i, j),
        s.gold_size,
    );
    gen_standard_ore1(
        world,
        random,
        s.redstone_count,
        (REDSTONE_ORE, 0),
        (s.redstone_min_height, s.redstone_max_height),
        (i, j),
        s.redstone_size,
    );
    gen_standard_ore1(
        world,
        random,
        s.diamond_count,
        (DIAMOND_ORE, 0),
        (s.diamond_min_height, s.diamond_max_height),
        (i, j),
        s.diamond_size,
    );
    // Lapis `genStandardOre2`.
    gen_standard_ore2(
        world,
        random,
        (i, j),
        OrePlacement {
            count: s.lapis_count,
            ore: (LAPIS_ORE, 0),
            center_height: s.lapis_center_height,
            spread: s.lapis_spread,
            size: s.lapis_size,
        },
    );
}

/// Ore vein parameters shared by the standard ore placers.
#[derive(Debug, Clone, Copy)]
pub struct OrePlacement {
    pub count: i32,
    pub ore: (u8, u8),
    pub center_height: i32,
    pub spread: i32,
    pub size: i32,
}

/// `BiomeDecorator.genStandardOre2`: `centerHeight` + symmetric `spread`.
pub fn gen_standard_ore2(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    column: (i32, i32),
    placement: OrePlacement,
) {
    let (i, j) = column;
    let OrePlacement {
        count,
        ore,
        center_height,
        spread,
        size,
    } = placement;
    let spread = spread.max(1);
    for _ in 0..count.max(0) {
        let x = random.next_int_bounded(16);
        let y = random.next_int_bounded(spread) + random.next_int_bounded(spread) + center_height
            - spread;
        let z = random.next_int_bounded(16);
        gen_minable(world, random, i + x, y, j + z, ore, size);
    }
}

pub fn gen_standard_ore1(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    count: i32,
    ore: (u8, u8),
    height: (i32, i32),
    column: (i32, i32),
    size: i32,
) {
    let (i, j) = column;
    let mut min = height.0;
    let mut max = height.1;
    if max < min {
        std::mem::swap(&mut min, &mut max);
    } else if max == min {
        if min < 255 {
            max += 1;
        } else {
            min -= 1;
        }
    }
    for _ in 0..count.max(0) {
        let x = random.next_int_bounded(16);
        let y = random.next_int_bounded(max - min) + min;
        let z = random.next_int_bounded(16);
        gen_minable(world, random, i + x, y, j + z, ore, size);
    }
}

#[cfg(test)]
mod snow_tests {
    use super::super::biome::Biome;
    use super::super::settings::ChunkGeneratorSettings;
    use super::*;

    struct MockWorld {
        blocks: std::collections::HashMap<(i32, i32, i32), (u8, u8)>,
        biome: Biome,
    }

    impl GenWorld for MockWorld {
        fn sea_level(&self) -> i32 {
            62
        }
        fn world_height(&self) -> i32 {
            256
        }
        fn block(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
            *self.blocks.get(&(x, y, z)).unwrap_or(&(AIR, 0))
        }
        fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8, meta: u8) {
            self.blocks.insert((x, y, z), (id, meta));
        }
        fn biome(&self, _x: i32, _z: i32) -> Biome {
            self.biome
        }
    }

    #[test]
    fn populated_chunks_only_emit_valid_1_1_5_block_states() {
        use crate::blocks::ids::{GRASS, STONE};
        let mut w = MockWorld {
            blocks: std::collections::HashMap::new(),
            biome: Biome::PLAINS,
        };
        for x in -16..32 {
            for z in -16..32 {
                for y in 0..64 {
                    w.set_block(x, y, z, STONE, 0);
                }
                w.set_block(x, 64, z, GRASS, 0);
            }
        }
        let settings = ChunkGeneratorSettings::default();
        populate_chunk(&mut w, 0, 0, 1234, true, &settings);
        for (&(x, y, z), &(id, meta)) in &w.blocks {
            assert!(
                crate::blocks::is_valid_state(id, meta),
                "invalid block state {id}:{meta} at ({x}, {y}, {z})"
            );
        }
    }

    #[test]
    fn snowy_biome_gets_snow_layers() {
        let mut w = MockWorld {
            blocks: std::collections::HashMap::new(),
            biome: Biome::ICE_PLAINS,
        };
        for x in 0..32 {
            for z in 0..32 {
                for y in 0..63 {
                    w.set_block(x, y, z, STONE, 0);
                }
            }
        }
        let settings = ChunkGeneratorSettings::default();
        populate_chunk(&mut w, 0, 0, 0, false, &settings);
        let snow = w
            .blocks
            .values()
            .filter(|(id, _)| *id == SNOW_LAYER)
            .count();
        assert!(
            snow > 0,
            "no snow layers in snowy biome; blocks={}",
            w.blocks.len()
        );
    }
}
