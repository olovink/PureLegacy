//! Minimal block-access surface needed by Java `WorldGenerator` feature ports.

use super::biome::Biome;
use super::java_random::JavaRandom;
use super::noise112::NoiseGeneratorPerlin;
use crate::blocks::ids::*;
use crate::math::Facing;

/// Loot table a generated container uses. Rolls happen on the game thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureLoot {
    /// Village blacksmith chest.
    VillageBlacksmith,
    /// Village house chest.
    VillageHouse,
    /// Starting bonus chest.
    SpawnBonusChest,
}

/// A container the generator placed and the game thread must materialize.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerSpawn {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub loot: StructureLoot,
    pub seed: i64,
}

pub trait GenWorld {
    fn sea_level(&self) -> i32;
    fn world_height(&self) -> i32;
    fn block(&self, x: i32, y: i32, z: i32) -> (u8, u8);
    fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8, meta: u8);
    fn biome(&self, x: i32, z: i32) -> Biome;

    /// Queue a chest with generated loot for the game thread. World
    /// generation runs on a worker and cannot touch block entities directly.
    fn spawn_container(&mut self, _spawn: ContainerSpawn) {}

    /// Queue a chest minecart for the game thread. World generation runs on a
    /// worker and cannot touch entities directly; the population result carries
    /// the request and the server spawns it when the chunk is applied.
    fn spawn_minecart_chest(&mut self, _spawn: MinecartSpawn) {}

    /// Horizontal bounds of the terrain this world can answer for, as
    /// `((min_x, min_z), (max_x, max_z))`, or `None` when unbounded.
    ///
    /// Structures sample terrain heights while being built, and the same piece
    /// is built once per chunk window. Sampling must not depend on which window
    /// is being generated, so callers clamp their samples into these bounds.
    fn loaded_bounds(&self) -> Option<((i32, i32), (i32, i32))> {
        None
    }

    /// Batched biome query used by structure placement.
    fn biomes_in_area(&self, x: i32, z: i32, width: i32, height: i32) -> Vec<Biome> {
        let mut out = Vec::with_capacity((width.max(0) * height.max(0)) as usize);
        for dz in 0..height {
            for dx in 0..width {
                out.push(self.biome(x + dx, z + dz));
            }
        }
        out
    }

    #[inline]
    fn id(&self, x: i32, y: i32, z: i32) -> u8 {
        self.block(x, y, z).0
    }

    #[inline]
    fn meta(&self, x: i32, y: i32, z: i32) -> u8 {
        self.block(x, y, z).1
    }

    #[inline]
    fn is_air(&self, x: i32, y: i32, z: i32) -> bool {
        self.id(x, y, z) == AIR
    }

    #[inline]
    fn set_air(&mut self, x: i32, y: i32, z: i32) {
        self.set_block(x, y, z, AIR, 0);
    }

    fn column_height(&self, x: i32, z: i32) -> i32 {
        for y in (0..self.world_height()).rev() {
            if !self.is_air(x, y, z) {
                return y + 1;
            }
        }
        0
    }

    fn precip_height(&self, x: i32, z: i32) -> i32 {
        for y in (0..self.world_height()).rev() {
            let id = self.id(x, y, z);
            if is_solid(id) || is_liquid(id) {
                return y + 1;
            }
        }
        0
    }
}

/// A chest minecart produced by a population pass. Loot is generated on the
/// game thread from `loot_seed`, keeping world generation free of gameplay
/// item tables.
#[derive(Clone, Debug, PartialEq)]
pub struct MinecartSpawn {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub loot_seed: i64,
}

pub fn is_liquid(id: u8) -> bool {
    matches!(id, FLOWING_WATER | WATER | FLOWING_LAVA | LAVA)
}

pub fn is_water(id: u8) -> bool {
    matches!(id, FLOWING_WATER | WATER)
}

pub fn is_lava(id: u8) -> bool {
    matches!(id, FLOWING_LAVA | LAVA)
}

pub fn is_solid(id: u8) -> bool {
    if id == AIR || is_liquid(id) || id == SNOW_LAYER {
        return false;
    }
    !is_replaceable(id)
}

pub fn is_replaceable(id: u8) -> bool {
    matches!(
        id,
        AIR | SAPLING
            | FLOWING_WATER
            | WATER
            | FLOWING_LAVA
            | LAVA
            | WEB
            | TALLGRASS
            | DEADBUSH
            | YELLOW_FLOWER
            | RED_FLOWER
            | BROWN_MUSHROOM
            | RED_MUSHROOM
            | SNOW_LAYER
            | BLOCK_ID_PUMPKIN_STEM
            | BLOCK_ID_MELON_STEM
            | VINE
            | WATERLILY
            | DOUBLE_PLANT
    )
}

pub fn can_grow_into(id: u8) -> bool {
    matches!(
        id,
        AIR | LEAVES | LEAVES2 | GRASS | DIRT | LOG | LOG2 | SAPLING | VINE
    )
}

pub fn is_leaves(id: u8) -> bool {
    id == LEAVES || id == LEAVES2
}

pub fn get_height(world: &impl GenWorld, x: i32, z: i32) -> i32 {
    world.column_height(x, z)
}

pub fn get_height_pos(world: &impl GenWorld, x: i32, z: i32) -> (i32, i32, i32) {
    (x, get_height(world, x, z), z)
}

pub fn get_top_solid_or_liquid(world: &impl GenWorld, x: i32, z: i32) -> i32 {
    for y in (0..world.world_height()).rev() {
        let id = world.id(x, y, z);
        if id != AIR && (is_solid(id) || is_liquid(id)) {
            return y;
        }
    }
    0
}

pub fn get_top_solid_or_liquid_pos(world: &impl GenWorld, x: i32, z: i32) -> (i32, i32, i32) {
    (x, get_top_solid_or_liquid(world, x, z), z)
}

pub fn precipitation_height(world: &impl GenWorld, x: i32, z: i32) -> i32 {
    world.precip_height(x, z)
}

/// `Biome.getFloatTemperature(BlockPos)`. `TEMPERATURE_NOISE` is a shared
/// `NoiseGeneratorPerlin(Random(1234), 1)`.
pub fn get_float_temperature(biome: Biome, x: i32, y: i32, z: i32) -> f32 {
    let base = biome.temperature();
    if y > 64 {
        let f = (temperature_noise().get_value(x as f64 / 8.0, z as f64 / 8.0) * 4.0) as f32;
        base - (f + y as f32 - 64.0) * 0.05 / 30.0
    } else {
        base
    }
}

fn temperature_noise() -> &'static NoiseGeneratorPerlin {
    static TEMPERATURE_NOISE: std::sync::OnceLock<NoiseGeneratorPerlin> =
        std::sync::OnceLock::new();
    TEMPERATURE_NOISE.get_or_init(|| NoiseGeneratorPerlin::new(&mut JavaRandom::new(1234), 1))
}

pub fn is_snow_support(id: u8) -> bool {
    id != AIR && !is_leaves(id) && is_solid(id) && !is_liquid(id)
}

pub fn can_sustain_grass(id: u8) -> bool {
    // BlockBush.canSustainBush: grass, dirt, farmland. Sand is not grass soil.
    matches!(id, GRASS | DIRT | FARMLAND)
}

pub fn can_sustain_flower(id: u8) -> bool {
    // BlockFlower uses BlockBush.canSustainBush; no sand/stone exception.
    matches!(id, GRASS | DIRT | FARMLAND)
}

pub fn can_sustain_dead_bush(id: u8) -> bool {
    // BlockDeadBush.canSustainBush.
    matches!(
        id,
        DIRT | SAND | STAINED_HARDENED_CLAY | BLOCK_ID_HARDENED_CLAY
    )
}

pub fn is_full_block(id: u8) -> bool {
    id != AIR && !is_liquid(id) && !is_replaceable(id) && !is_leaves(id)
}

pub fn can_sustain_mushroom(id: u8) -> bool {
    // BlockMushroom: mycelium always; otherwise full block (not leaves/logs).
    id == MYCELIUM || is_full_block(id)
}

pub fn can_place_waterlily(world: &impl GenWorld, x: i32, y: i32, z: i32) -> bool {
    world.is_air(x, y, z) && is_water(world.id(x, y - 1, z))
}

pub fn can_place_cactus(world: &impl GenWorld, x: i32, y: i32, z: i32) -> bool {
    let below = world.id(x, y - 1, z);
    if below != SAND
        && below != STAINED_HARDENED_CLAY
        && below != BLOCK_ID_HARDENED_CLAY
        && below != CACTUS
    {
        return false;
    }
    for facing in Facing::HORIZONTAL {
        let (dx, dz) = facing.offset();
        if !world.is_air(x + dx, y, z + dz) {
            return false;
        }
    }
    true
}

pub fn can_place_reed(world: &impl GenWorld, x: i32, y: i32, z: i32) -> bool {
    let below = world.id(x, y - 1, z);
    if !matches!(below, GRASS | DIRT | SAND | FARMLAND) {
        return false;
    }
    is_water(world.id(x + 1, y - 1, z))
        || is_water(world.id(x - 1, y - 1, z))
        || is_water(world.id(x, y - 1, z + 1))
        || is_water(world.id(x, y - 1, z - 1))
        || is_water(world.id(x, y, z + 1))
        || is_water(world.id(x, y, z - 1))
}
