//! Port of the vanilla 1.12.2 `GenLayer` biome chain.
//!
//! The Java implementation keeps mutable per-layer seeds. Here every layer is
//! stateless and recomputes its seed from the world seed and its parents, which
//! is equivalent because all seeds are derived deterministically.

use std::sync::Arc;

use super::biome::{can_biomes_be_neighbors, Biome};

const MULTIPLIER: i64 = 6_364_136_223_846_793_005;
const ADDEND: i64 = 1_442_695_040_888_963_407;
const WORLD_SEED_MIX_ROUNDS: usize = 3;
const RANDOM_VALUE_SHIFT: u32 = 24;
const LAYER_SEED_BASE_ZOOM: i64 = 1000;
const LAYER_SEED_FUZZY_ZOOM: i64 = 2000;
const LAYER_SEED_ZOOM_1: i64 = 2001;
const LAYER_SEED_ZOOM_2: i64 = 2002;
const LAYER_SEED_ZOOM_3: i64 = 2003;
const LAYER_SEED_ADD_ISLAND: i64 = 50;
const LAYER_SEED_RIVER_INIT: i64 = 100;
const LAYER_SEED_BIOME: i64 = 200;
const LAYER_SEED_RARE_BIOME: i64 = 1001;
const LAYER_SEED_VORONOI: i64 = 10;

#[inline]
fn mix_step(state: i64, addend: i64) -> i64 {
    state
        .wrapping_mul(state.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND))
        .wrapping_add(addend)
}

fn derived_seed(base_seed: i64, input: i64) -> i64 {
    let mut state = input;
    for _ in 0..WORLD_SEED_MIX_ROUNDS {
        state = mix_step(state, base_seed);
    }
    state
}

fn initial_base_seed(seed: i64) -> i64 {
    derived_seed(seed, seed)
}

struct LayerRandom {
    state: i64,
    world_seed: i64,
}

impl LayerRandom {
    fn new(layer: &LayerImpl, world_seed: i64, chunk_x: i64, chunk_z: i64) -> Self {
        let world_seed = layer.world_seed(world_seed);
        let mut state = world_seed;
        state = mix_step(state, chunk_x);
        state = mix_step(state, chunk_z);
        state = mix_step(state, chunk_x);
        state = mix_step(state, chunk_z);
        Self { state, world_seed }
    }

    fn next_int(&mut self, bound: i32) -> i32 {
        debug_assert!(bound > 0);
        let mut value = (self.state >> RANDOM_VALUE_SHIFT) % bound as i64;
        if value < 0 {
            value += bound as i64;
        }
        self.state = mix_step(self.state, self.world_seed);
        value as i32
    }

    fn next_double_unit(&mut self, bound: i32) -> f64 {
        self.next_int(bound) as f64 / bound as f64
    }
}

trait Layer: Send + Sync {
    fn get_ints(&self, x: i32, z: i32, width: i32, height: i32, world_seed: i64) -> Vec<i32>;
}

#[derive(Clone, Copy)]
enum EdgeMode {
    CoolWarm,
    HeatIce,
    Special,
}

enum Kind {
    Island,
    FuzzyZoom,
    Zoom,
    AddIsland,
    RemoveTooMuchOcean,
    AddSnow,
    Edge(EdgeMode),
    AddMushroomIsland,
    DeepOcean,
    /// `GenLayerBiome`: `fixedBiome >= 0` forces this biome id.
    Biome {
        fixed_biome: i32,
    },
    BiomeEdge,
    Hills,
    RareBiome,
    RiverInit,
    River,
    Smooth,
    RiverMix,
    VoronoiZoom,
    Shore,
}

struct LayerImpl {
    base_seed: i64,
    parents: Vec<Arc<dyn Layer>>,
    kind: Kind,
}

impl LayerImpl {
    fn make(seed: i64, kind: Kind, parents: Vec<Arc<dyn Layer>>) -> Arc<dyn Layer> {
        Arc::new(Self {
            base_seed: initial_base_seed(seed),
            parents,
            kind,
        })
    }

    fn world_seed(&self, world_seed: i64) -> i64 {
        derived_seed(self.base_seed, world_seed)
    }

    fn parent(&self, index: usize) -> &dyn Layer {
        self.parents[index].as_ref()
    }

    fn rng(&self, world_seed: i64, x: i32, z: i32) -> LayerRandom {
        LayerRandom::new(self, world_seed, x as i64, z as i64)
    }

    fn padded_parent(&self, x: i32, z: i32, width: i32, height: i32, world_seed: i64) -> Vec<i32> {
        self.parent(0)
            .get_ints(x - 1, z - 1, width + 2, height + 2, world_seed)
    }
}

#[inline]
fn at(values: &[i32], width: i32, x: i32, z: i32) -> i32 {
    values[(z * width + x) as usize]
}

#[inline]
fn pad(values: &[i32], width: i32, x: i32, z: i32) -> i32 {
    at(values, width + 2, x + 1, z + 1)
}

fn select_random(random: &mut LayerRandom, values: &[i32]) -> i32 {
    values[random.next_int(values.len() as i32) as usize]
}

// Mirrors vanilla `LayerUtil.selectModeOrRandom`: the repeated `a` branches
// are distinct tie-breaking cases and must not be merged.
#[allow(clippy::if_same_then_else)]
fn select_mode_or_random(random: &mut LayerRandom, a: i32, b: i32, c: i32, d: i32) -> i32 {
    if b == c && c == d {
        b
    } else if a == b && a == c {
        a
    } else if a == b && a == d {
        a
    } else if a == c && a == d {
        a
    } else if a == b && c != d {
        a
    } else if a == c && b != d {
        a
    } else if a == d && b != c {
        a
    } else if b == c && a != d {
        b
    } else if b == d && a != c {
        b
    } else if c == d && a != b {
        c
    } else {
        select_random(random, &[a, b, c, d])
    }
}

fn is_oceanic(id: i32) -> bool {
    Biome::from_raw_id(id).is_oceanic()
}

fn biomes_equal_or_mesa_plateau(a: i32, b: i32) -> bool {
    Biome::from_raw_id(a).biomes_equal_or_mesa_plateau(Biome::from_raw_id(b))
}

impl Layer for LayerImpl {
    fn get_ints(&self, x: i32, z: i32, width: i32, height: i32, world_seed: i64) -> Vec<i32> {
        let mut output = vec![0i32; (width * height) as usize];

        match self.kind {
            Kind::Island => {
                for dz in 0..height {
                    for dx in 0..width {
                        let mut random = self.rng(world_seed, x + dx, z + dz);
                        output[(dz * width + dx) as usize] =
                            if random.next_int(10) == 0 { 1 } else { 0 };
                    }
                }
                if x > -width && x <= 0 && z > -height && z <= 0 {
                    output[(-x + -z * width) as usize] = 1;
                }
            }

            Kind::Zoom | Kind::FuzzyZoom => {
                let parent_x = x >> 1;
                let parent_z = z >> 1;
                let parent_w = (width >> 1) + 2;
                let parent_h = (height >> 1) + 2;
                let parent = self
                    .parent(0)
                    .get_ints(parent_x, parent_z, parent_w, parent_h, world_seed);
                let zoom_w = (parent_w - 1) << 1;
                let zoom_h = (parent_h - 1) << 1;
                let mut zoomed = vec![0i32; (zoom_w * zoom_h) as usize];

                for k1 in 0..parent_h - 1 {
                    let row = (k1 << 1) * zoom_w;
                    let mut top_left = at(&parent, parent_w, 0, k1);
                    let mut bottom_left = at(&parent, parent_w, 0, k1 + 1);

                    for i2 in 0..parent_w - 1 {
                        let mut random =
                            self.rng(world_seed, (i2 + parent_x) << 1, (k1 + parent_z) << 1);
                        let top_right = at(&parent, parent_w, i2 + 1, k1);
                        let bottom_right = at(&parent, parent_w, i2 + 1, k1 + 1);

                        let index = (row + (i2 << 1)) as usize;
                        zoomed[index] = top_left;
                        zoomed[index + zoom_w as usize] =
                            select_random(&mut random, &[top_left, bottom_left]);
                        zoomed[index + 1] = select_random(&mut random, &[top_left, top_right]);
                        zoomed[index + zoom_w as usize + 1] =
                            if matches!(self.kind, Kind::FuzzyZoom) {
                                select_random(
                                    &mut random,
                                    &[top_left, top_right, bottom_left, bottom_right],
                                )
                            } else {
                                select_mode_or_random(
                                    &mut random,
                                    top_left,
                                    bottom_left,
                                    top_right,
                                    bottom_right,
                                )
                            };

                        top_left = top_right;
                        bottom_left = bottom_right;
                    }
                }

                for dz in 0..height {
                    let src = ((dz + (z & 1)) * zoom_w + (x & 1)) as usize;
                    output[(dz * width) as usize..((dz + 1) * width) as usize]
                        .copy_from_slice(&zoomed[src..src + width as usize]);
                }
            }

            Kind::AddIsland => {
                let parent = self.padded_parent(x, z, width, height, world_seed);
                let pw = width + 2;
                for dz in 0..height {
                    for dx in 0..width {
                        let top_left = at(&parent, pw, dx, dz);
                        let top_right = at(&parent, pw, dx + 2, dz);
                        let bottom_left = at(&parent, pw, dx, dz + 2);
                        let bottom_right = at(&parent, pw, dx + 2, dz + 2);
                        let center = at(&parent, pw, dx + 1, dz + 1);
                        let mut random = self.rng(world_seed, x + dx, z + dz);

                        let value = if center != 0
                            || (top_left == 0
                                && top_right == 0
                                && bottom_left == 0
                                && bottom_right == 0)
                        {
                            if center > 0
                                && (top_left == 0
                                    || top_right == 0
                                    || bottom_left == 0
                                    || bottom_right == 0)
                            {
                                if random.next_int(5) == 0 {
                                    if center == 4 {
                                        4
                                    } else {
                                        0
                                    }
                                } else {
                                    center
                                }
                            } else {
                                center
                            }
                        } else {
                            let mut candidates = 1;
                            let mut chosen = 1;
                            if top_left != 0 {
                                let roll = random.next_int(candidates);
                                candidates += 1;
                                if roll == 0 {
                                    chosen = top_left;
                                }
                            }
                            if top_right != 0 {
                                let roll = random.next_int(candidates);
                                candidates += 1;
                                if roll == 0 {
                                    chosen = top_right;
                                }
                            }
                            if bottom_left != 0 {
                                let roll = random.next_int(candidates);
                                candidates += 1;
                                if roll == 0 {
                                    chosen = bottom_left;
                                }
                            }
                            if bottom_right != 0 {
                                let roll = random.next_int(candidates);
                                let _ = candidates;
                                if roll == 0 {
                                    chosen = bottom_right;
                                }
                            }
                            if random.next_int(3) == 0 {
                                chosen
                            } else if chosen == 4 {
                                4
                            } else {
                                0
                            }
                        };
                        output[(dz * width + dx) as usize] = value;
                    }
                }
            }

            Kind::RemoveTooMuchOcean => {
                let parent = self.padded_parent(x, z, width, height, world_seed);
                let pw = width + 2;
                for dz in 0..height {
                    for dx in 0..width {
                        let center = pad(&parent, width, dx, dz);
                        let mut random = self.rng(world_seed, x + dx, z + dz);
                        let mut value = center;
                        if center == 0
                            && pad(&parent, width, dx, dz - 1) == 0
                            && pad(&parent, width, dx + 1, dz) == 0
                            && pad(&parent, width, dx - 1, dz) == 0
                            && pad(&parent, width, dx, dz + 1) == 0
                            && random.next_int(2) == 0
                        {
                            value = 1;
                        }
                        output[(dz * width + dx) as usize] = value;
                        let _ = pw;
                    }
                }
            }

            Kind::AddSnow => {
                let parent = self.padded_parent(x, z, width, height, world_seed);
                for dz in 0..height {
                    for dx in 0..width {
                        let center = pad(&parent, width, dx, dz);
                        let mut random = self.rng(world_seed, x + dx, z + dz);
                        output[(dz * width + dx) as usize] = if center == 0 {
                            0
                        } else {
                            match random.next_int(6) {
                                0 => 4,
                                1 => 3,
                                _ => 1,
                            }
                        };
                    }
                }
            }

            Kind::Edge(mode) => match mode {
                EdgeMode::Special => {
                    let parent = self.parent(0).get_ints(x, z, width, height, world_seed);
                    for dz in 0..height {
                        for dx in 0..width {
                            let mut random = self.rng(world_seed, x + dx, z + dz);
                            let mut value = at(&parent, width, dx, dz);
                            if value != 0 && random.next_int(13) == 0 {
                                let extra = ((1 + random.next_int(15)) << 8) & 3840;
                                value |= extra;
                            }
                            output[(dz * width + dx) as usize] = value;
                        }
                    }
                }
                EdgeMode::CoolWarm | EdgeMode::HeatIce => {
                    let parent = self.padded_parent(x, z, width, height, world_seed);
                    for dz in 0..height {
                        for dx in 0..width {
                            let _random = self.rng(world_seed, x + dx, z + dz);
                            let mut value = pad(&parent, width, dx, dz);
                            let n = pad(&parent, width, dx, dz - 1);
                            let e = pad(&parent, width, dx + 1, dz);
                            let w = pad(&parent, width, dx - 1, dz);
                            let s = pad(&parent, width, dx, dz + 1);
                            match mode {
                                EdgeMode::CoolWarm => {
                                    if value == 1
                                        && (n == 3
                                            || e == 3
                                            || w == 3
                                            || s == 3
                                            || n == 4
                                            || e == 4
                                            || w == 4
                                            || s == 4)
                                    {
                                        value = 2;
                                    }
                                }
                                EdgeMode::HeatIce => {
                                    if value == 4
                                        && (n == 2
                                            || e == 2
                                            || w == 2
                                            || s == 2
                                            || n == 1
                                            || e == 1
                                            || w == 1
                                            || s == 1)
                                    {
                                        value = 3;
                                    }
                                }
                                EdgeMode::Special => unreachable!(),
                            }
                            output[(dz * width + dx) as usize] = value;
                        }
                    }
                }
            },

            Kind::AddMushroomIsland => {
                let parent = self.padded_parent(x, z, width, height, world_seed);
                for dz in 0..height {
                    for dx in 0..width {
                        let center = pad(&parent, width, dx, dz);
                        let mut random = self.rng(world_seed, x + dx, z + dz);
                        let value = if center == 0
                            && pad(&parent, width, dx - 1, dz - 1) == 0
                            && pad(&parent, width, dx + 1, dz - 1) == 0
                            && pad(&parent, width, dx - 1, dz + 1) == 0
                            && pad(&parent, width, dx + 1, dz + 1) == 0
                            && random.next_int(100) == 0
                        {
                            Biome::MUSHROOM_ISLAND.id() as i32
                        } else {
                            center
                        };
                        output[(dz * width + dx) as usize] = value;
                    }
                }
            }

            Kind::DeepOcean => {
                let parent = self.padded_parent(x, z, width, height, world_seed);
                for dz in 0..height {
                    for dx in 0..width {
                        let center = pad(&parent, width, dx, dz);
                        let neighbors = [
                            pad(&parent, width, dx, dz - 1),
                            pad(&parent, width, dx + 1, dz),
                            pad(&parent, width, dx - 1, dz),
                            pad(&parent, width, dx, dz + 1),
                        ];
                        let zeros = neighbors.iter().filter(|v| **v == 0).count();
                        output[(dz * width + dx) as usize] = if center == 0 && zeros > 3 {
                            Biome::OCEAN.id() as i32
                        } else {
                            center
                        };
                    }
                }
            }

            Kind::Biome { fixed_biome } => {
                let parent = self.parent(0).get_ints(x, z, width, height, world_seed);
                let warm = [
                    Biome::DESERT.id(),
                    Biome::DESERT.id(),
                    Biome::DESERT.id(),
                    Biome::SAVANNA.id(),
                    Biome::SAVANNA.id(),
                    Biome::PLAINS.id(),
                ];
                let medium = [
                    Biome::FOREST.id(),
                    Biome::ROOFED_FOREST.id(),
                    Biome::MOUNTAINS.id(),
                    Biome::PLAINS.id(),
                    Biome::BIRCH_FOREST.id(),
                    Biome::SWAMP.id(),
                ];
                let cold = [
                    Biome::FOREST.id(),
                    Biome::MOUNTAINS.id(),
                    Biome::TAIGA.id(),
                    Biome::PLAINS.id(),
                ];
                let ice = [
                    Biome::ICE_PLAINS.id(),
                    Biome::ICE_PLAINS.id(),
                    Biome::ICE_PLAINS.id(),
                    Biome::COLD_TAIGA.id(),
                ];

                for dz in 0..height {
                    for dx in 0..width {
                        let mut random = self.rng(world_seed, x + dx, z + dz);
                        let raw = at(&parent, width, dx, dz);
                        let special = (raw & 3840) >> 8;
                        let kind = raw & !3840;
                        let biome = if fixed_biome >= 0 {
                            // `if (settings.fixedBiome >= 0) output = fixedBiome`.
                            fixed_biome
                        } else if is_oceanic(kind) || kind == Biome::MUSHROOM_ISLAND.id() as i32 {
                            kind
                        } else {
                            match kind {
                                1 => {
                                    if special > 0 {
                                        if random.next_int(3) == 0 {
                                            Biome::MESA_PLATEAU.id() as i32
                                        } else {
                                            Biome::MESA_PLATEAU_F.id() as i32
                                        }
                                    } else {
                                        warm[random.next_int(warm.len() as i32) as usize] as i32
                                    }
                                }
                                2 => {
                                    if special > 0 {
                                        Biome::JUNGLE.id() as i32
                                    } else {
                                        medium[random.next_int(medium.len() as i32) as usize] as i32
                                    }
                                }
                                3 => {
                                    if special > 0 {
                                        Biome::MEGA_TAIGA.id() as i32
                                    } else {
                                        cold[random.next_int(cold.len() as i32) as usize] as i32
                                    }
                                }
                                4 => ice[random.next_int(ice.len() as i32) as usize] as i32,
                                _ => Biome::MUSHROOM_ISLAND.id() as i32,
                            }
                        };
                        output[(dz * width + dx) as usize] = biome;
                    }
                }
            }

            Kind::BiomeEdge => {
                let parent = self.padded_parent(x, z, width, height, world_seed);
                for dz in 0..height {
                    for dx in 0..width {
                        let _random = self.rng(world_seed, x + dx, z + dz);
                        let center = pad(&parent, width, dx, dz);
                        let n = pad(&parent, width, dx, dz - 1);
                        let e = pad(&parent, width, dx + 1, dz);
                        let w = pad(&parent, width, dx - 1, dz);
                        let s = pad(&parent, width, dx, dz + 1);
                        let index = (dz * width + dx) as usize;

                        let handled = replace_biome_edge_if_necessary(
                            &parent,
                            &mut output,
                            width,
                            (dx, dz),
                            (
                                center,
                                Biome::MOUNTAINS.id() as i32,
                                Biome::SMALL_MOUNTAINS.id() as i32,
                            ),
                        ) || replace_biome_edge(
                            &parent,
                            &mut output,
                            width,
                            (dx, dz),
                            (
                                center,
                                Biome::MESA_PLATEAU_F.id() as i32,
                                Biome::MESA.id() as i32,
                            ),
                        ) || replace_biome_edge(
                            &parent,
                            &mut output,
                            width,
                            (dx, dz),
                            (
                                center,
                                Biome::MESA_PLATEAU.id() as i32,
                                Biome::MESA.id() as i32,
                            ),
                        ) || replace_biome_edge(
                            &parent,
                            &mut output,
                            width,
                            (dx, dz),
                            (
                                center,
                                Biome::MEGA_TAIGA.id() as i32,
                                Biome::TAIGA.id() as i32,
                            ),
                        );

                        if handled {
                            continue;
                        }

                        if center == Biome::DESERT.id() as i32 {
                            output[index] = if n == Biome::ICE_PLAINS.id() as i32
                                || e == Biome::ICE_PLAINS.id() as i32
                                || w == Biome::ICE_PLAINS.id() as i32
                                || s == Biome::ICE_PLAINS.id() as i32
                            {
                                Biome::EXTREME_HILLS_PLUS.id() as i32
                            } else {
                                center
                            };
                        } else if center == Biome::SWAMP.id() as i32 {
                            let cold_near = [n, e, w, s].iter().any(|v| {
                                *v == Biome::DESERT.id() as i32
                                    || *v == Biome::COLD_TAIGA.id() as i32
                                    || *v == Biome::ICE_PLAINS.id() as i32
                            });
                            if cold_near {
                                output[index] = Biome::PLAINS.id() as i32;
                            } else if [n, e, w, s].iter().any(|v| *v == Biome::JUNGLE.id() as i32) {
                                output[index] = Biome::JUNGLE_EDGE.id() as i32;
                            } else {
                                output[index] = center;
                            }
                        } else {
                            output[index] = center;
                        }
                    }
                }
            }

            Kind::Hills => {
                let parent =
                    self.parent(0)
                        .get_ints(x - 1, z - 1, width + 2, height + 2, world_seed);
                let river =
                    self.parent(1)
                        .get_ints(x - 1, z - 1, width + 2, height + 2, world_seed);
                let pw = width + 2;
                for dz in 0..height {
                    for dx in 0..width {
                        let mut random = self.rng(world_seed, x + dx, z + dz);
                        let center = at(&parent, pw, dx + 1, dz + 1);
                        let river_value = at(&river, pw, dx + 1, dz + 1);
                        let flag = (river_value - 2) % 29 == 0;
                        let biome = Biome::from_raw_id(center);
                        let flag1 = biome.is_mutation();
                        let index = (dz * width + dx) as usize;

                        if center != 0 && river_value >= 2 && (river_value - 2) % 29 == 1 && !flag1
                        {
                            output[index] =
                                biome.mutation().map(|m| m.id() as i32).unwrap_or(center);
                        } else if random.next_int(3) != 0 && !flag {
                            output[index] = center;
                        } else {
                            let hills_biome = match biome {
                                b if b == Biome::DESERT => Biome::DESERT_HILLS,
                                b if b == Biome::FOREST => Biome::FOREST_HILLS,
                                b if b == Biome::BIRCH_FOREST => Biome::BIRCH_FOREST_HILLS,
                                b if b == Biome::ROOFED_FOREST => Biome::PLAINS,
                                b if b == Biome::TAIGA => Biome::TAIGA_HILLS,
                                b if b == Biome::MEGA_TAIGA => Biome::MEGA_TAIGA_HILLS,
                                b if b == Biome::COLD_TAIGA => Biome::COLD_TAIGA_HILLS,
                                b if b == Biome::PLAINS => {
                                    if random.next_int(3) == 0 {
                                        Biome::FOREST_HILLS
                                    } else {
                                        Biome::FOREST
                                    }
                                }
                                b if b == Biome::ICE_PLAINS => Biome::ICE_MOUNTAINS,
                                b if b == Biome::JUNGLE => Biome::JUNGLE_HILLS,
                                b if b == Biome::OCEAN => Biome::DEEP_OCEAN,
                                b if b == Biome::MOUNTAINS => Biome::EXTREME_HILLS_PLUS,
                                b if b == Biome::SAVANNA => Biome::SAVANNA_PLATEAU,
                                _b if biomes_equal_or_mesa_plateau(
                                    center,
                                    Biome::MESA_PLATEAU_F.id() as i32,
                                ) =>
                                {
                                    Biome::MESA
                                }
                                b if b == Biome::DEEP_OCEAN && random.next_int(3) == 0 => {
                                    if random.next_int(2) == 0 {
                                        Biome::PLAINS
                                    } else {
                                        Biome::FOREST
                                    }
                                }
                                _ => biome,
                            };

                            let mut hill_id = hills_biome.id() as i32;
                            if flag && hill_id != center {
                                hill_id = hills_biome
                                    .mutation()
                                    .map(|m| m.id() as i32)
                                    .unwrap_or(center);
                            }
                            if hill_id == center {
                                output[index] = center;
                            } else {
                                let neighbors = [
                                    at(&parent, pw, dx + 1, dz),
                                    at(&parent, pw, dx + 2, dz + 1),
                                    at(&parent, pw, dx, dz + 1),
                                    at(&parent, pw, dx + 1, dz + 2),
                                ];
                                let same = neighbors
                                    .iter()
                                    .filter(|v| biomes_equal_or_mesa_plateau(**v, center))
                                    .count();
                                output[index] = if same >= 3 { hill_id } else { center };
                            }
                        }
                    }
                }
            }

            Kind::RareBiome => {
                let parent = self.padded_parent(x, z, width, height, world_seed);
                for dz in 0..height {
                    for dx in 0..width {
                        let mut random = self.rng(world_seed, x + dx, z + dz);
                        let center = pad(&parent, width, dx, dz);
                        output[(dz * width + dx) as usize] = if random.next_int(57) == 0 {
                            if center == Biome::PLAINS.id() as i32 {
                                Biome::SUNFLOWER_PLAINS.id() as i32
                            } else {
                                let mutated = center + 128;
                                if crate::worldgen::biome::is_known_biome(mutated) {
                                    mutated
                                } else {
                                    center
                                }
                            }
                        } else {
                            center
                        };
                    }
                }
            }

            Kind::RiverInit => {
                let parent = self.parent(0).get_ints(x, z, width, height, world_seed);
                for dz in 0..height {
                    for dx in 0..width {
                        let mut random = self.rng(world_seed, x + dx, z + dz);
                        let index = (dz * width + dx) as usize;
                        output[index] = if parent[index] > 0 {
                            random.next_int(299_999) + 2
                        } else {
                            0
                        };
                    }
                }
            }

            Kind::River => {
                let parent = self.padded_parent(x, z, width, height, world_seed);
                for dz in 0..height {
                    for dx in 0..width {
                        let w = river_filter(pad(&parent, width, dx - 1, dz));
                        let e = river_filter(pad(&parent, width, dx + 1, dz));
                        let n = river_filter(pad(&parent, width, dx, dz - 1));
                        let s = river_filter(pad(&parent, width, dx, dz + 1));
                        let center = river_filter(pad(&parent, width, dx, dz));
                        output[(dz * width + dx) as usize] =
                            if center == w && center == n && center == e && center == s {
                                -1
                            } else {
                                Biome::RIVER.id() as i32
                            };
                    }
                }
            }

            Kind::Smooth => {
                let parent = self.padded_parent(x, z, width, height, world_seed);
                for dz in 0..height {
                    for dx in 0..width {
                        let w = pad(&parent, width, dx - 1, dz);
                        let e = pad(&parent, width, dx + 1, dz);
                        let n = pad(&parent, width, dx, dz - 1);
                        let s = pad(&parent, width, dx, dz + 1);
                        let mut center = pad(&parent, width, dx, dz);
                        if w == e && n == s {
                            let mut random = self.rng(world_seed, x + dx, z + dz);
                            center = if random.next_int(2) == 0 { w } else { n };
                        } else {
                            if w == e {
                                center = w;
                            }
                            if n == s {
                                center = n;
                            }
                        }
                        output[(dz * width + dx) as usize] = center;
                    }
                }
            }

            Kind::RiverMix => {
                let biomes = self.parent(0).get_ints(x, z, width, height, world_seed);
                let rivers = self.parent(1).get_ints(x, z, width, height, world_seed);
                for i in 0..(width * height) as usize {
                    let biome = biomes[i];
                    let river = rivers[i];
                    output[i] = if biome != Biome::OCEAN.id() as i32
                        && biome != Biome::DEEP_OCEAN.id() as i32
                    {
                        if river == Biome::RIVER.id() as i32 {
                            if biome == Biome::ICE_PLAINS.id() as i32 {
                                Biome::FROZEN_RIVER.id() as i32
                            } else if biome != Biome::MUSHROOM_ISLAND.id() as i32
                                && biome != Biome::MUSHROOM_ISLAND_SHORE.id() as i32
                            {
                                river & 255
                            } else {
                                Biome::MUSHROOM_ISLAND_SHORE.id() as i32
                            }
                        } else {
                            biome
                        }
                    } else {
                        biome
                    };
                }
            }

            Kind::VoronoiZoom => {
                let ax = x - 2;
                let az = z - 2;
                let parent_x = ax >> 2;
                let parent_z = az >> 2;
                let parent_w = (width >> 2) + 2;
                let parent_h = (height >> 2) + 2;
                let parent = self
                    .parent(0)
                    .get_ints(parent_x, parent_z, parent_w, parent_h, world_seed);
                let grid_w = (parent_w - 1) << 2;
                let grid_h = (parent_h - 1) << 2;
                let mut grid = vec![0i32; (grid_w * grid_h) as usize];

                for k1 in 0..parent_h - 1 {
                    let mut top_left = at(&parent, parent_w, 0, k1) & 255;
                    let mut bottom_left = at(&parent, parent_w, 0, k1 + 1) & 255;

                    for l1 in 0..parent_w - 1 {
                        let px = (l1 + parent_x) << 2;
                        let pz = (k1 + parent_z) << 2;

                        let mut r = self.rng(world_seed, px, pz);
                        let d1 = (r.next_double_unit(1024) - 0.5) * 3.6;
                        let d2 = (r.next_double_unit(1024) - 0.5) * 3.6;

                        let mut r = self.rng(world_seed, (l1 + parent_x + 1) << 2, pz);
                        let d3 = (r.next_double_unit(1024) - 0.5) * 3.6 + 4.0;
                        let d4 = (r.next_double_unit(1024) - 0.5) * 3.6;

                        let mut r = self.rng(world_seed, px, (k1 + parent_z + 1) << 2);
                        let d5 = (r.next_double_unit(1024) - 0.5) * 3.6;
                        let d6 = (r.next_double_unit(1024) - 0.5) * 3.6 + 4.0;

                        let mut r = self.rng(
                            world_seed,
                            (l1 + parent_x + 1) << 2,
                            (k1 + parent_z + 1) << 2,
                        );
                        let d7 = (r.next_double_unit(1024) - 0.5) * 3.6 + 4.0;
                        let d8 = (r.next_double_unit(1024) - 0.5) * 3.6 + 4.0;

                        let top_right = at(&parent, parent_w, l1 + 1, k1) & 255;
                        let bottom_right = at(&parent, parent_w, l1 + 1, k1 + 1) & 255;

                        for i3 in 0..4 {
                            let row = ((k1 << 2) + i3) * grid_w + (l1 << 2);
                            for k3 in 0..4 {
                                let d9 = (i3 as f64 - d2) * (i3 as f64 - d2)
                                    + (k3 as f64 - d1) * (k3 as f64 - d1);
                                let d10 = (i3 as f64 - d4) * (i3 as f64 - d4)
                                    + (k3 as f64 - d3) * (k3 as f64 - d3);
                                let d11 = (i3 as f64 - d6) * (i3 as f64 - d6)
                                    + (k3 as f64 - d5) * (k3 as f64 - d5);
                                let d12 = (i3 as f64 - d8) * (i3 as f64 - d8)
                                    + (k3 as f64 - d7) * (k3 as f64 - d7);

                                grid[(row + k3) as usize] = if d9 < d10 && d9 < d11 && d9 < d12 {
                                    top_left
                                } else if d10 < d9 && d10 < d11 && d10 < d12 {
                                    top_right
                                } else if d11 < d9 && d11 < d10 && d11 < d12 {
                                    bottom_left
                                } else {
                                    bottom_right
                                };
                            }
                        }

                        top_left = top_right;
                        bottom_left = bottom_right;
                    }
                }

                for dz in 0..height {
                    let src = ((dz + (az & 3)) * grid_w + (ax & 3)) as usize;
                    output[(dz * width) as usize..((dz + 1) * width) as usize]
                        .copy_from_slice(&grid[src..src + width as usize]);
                }
            }

            Kind::Shore => {
                let parent = self.padded_parent(x, z, width, height, world_seed);
                for dz in 0..height {
                    for dx in 0..width {
                        let _random = self.rng(world_seed, x + dx, z + dz);
                        let center = pad(&parent, width, dx, dz);
                        let biome = Biome::from_raw_id(center);
                        let n = pad(&parent, width, dx, dz - 1);
                        let e = pad(&parent, width, dx + 1, dz);
                        let w = pad(&parent, width, dx - 1, dz);
                        let s = pad(&parent, width, dx, dz + 1);
                        let index = (dz * width + dx) as usize;

                        if center == Biome::MUSHROOM_ISLAND.id() as i32 {
                            output[index] =
                                if [n, e, w, s].iter().any(|v| *v == Biome::OCEAN.id() as i32) {
                                    Biome::MUSHROOM_ISLAND_SHORE.id() as i32
                                } else {
                                    center
                                };
                        } else if biome.is_jungle() {
                            let neighbors = [n, e, w, s];
                            if neighbors
                                .iter()
                                .all(|v| Biome::from_raw_id(*v).is_jungle_compatible())
                            {
                                output[index] = if neighbors.iter().any(|v| is_oceanic(*v)) {
                                    Biome::BEACH.id() as i32
                                } else {
                                    center
                                };
                            } else {
                                output[index] = Biome::JUNGLE_EDGE.id() as i32;
                            }
                        } else if center != Biome::MOUNTAINS.id() as i32
                            && center != Biome::EXTREME_HILLS_PLUS.id() as i32
                            && center != Biome::SMALL_MOUNTAINS.id() as i32
                        {
                            if biome.is_snowy() {
                                replace_if_neighbor_ocean(
                                    &parent,
                                    &mut output,
                                    width,
                                    dx,
                                    dz,
                                    center,
                                    Biome::COLD_BEACH.id() as i32,
                                );
                            } else if center != Biome::MESA.id() as i32
                                && center != Biome::MESA_PLATEAU_F.id() as i32
                            {
                                if center == Biome::OCEAN.id() as i32
                                    || center == Biome::DEEP_OCEAN.id() as i32
                                    || center == Biome::RIVER.id() as i32
                                    || center == Biome::SWAMP.id() as i32
                                {
                                    output[index] = center;
                                } else if [n, e, w, s].iter().any(|v| is_oceanic(*v)) {
                                    output[index] = Biome::BEACH.id() as i32;
                                } else {
                                    output[index] = center;
                                }
                            } else if [n, e, w, s].iter().any(|v| is_oceanic(*v))
                                || [n, e, w, s]
                                    .iter()
                                    .all(|v| Biome::from_raw_id(*v).is_mesa())
                            {
                                output[index] = center;
                            } else {
                                output[index] = Biome::DESERT.id() as i32;
                            }
                        } else {
                            replace_if_neighbor_ocean(
                                &parent,
                                &mut output,
                                width,
                                dx,
                                dz,
                                center,
                                Biome::STONE_BEACH.id() as i32,
                            );
                        }
                    }
                }
            }
        }

        output
    }
}

fn replace_biome_edge_if_necessary(
    parent: &[i32],
    output: &mut [i32],
    width: i32,
    pos: (i32, i32),
    biomes: (i32, i32, i32),
) -> bool {
    let (dx, dz) = pos;
    let (center, target, replacement) = biomes;
    if !biomes_equal_or_mesa_plateau(center, target) {
        return false;
    }
    let neighbors = [
        pad(parent, width, dx, dz - 1),
        pad(parent, width, dx + 1, dz),
        pad(parent, width, dx - 1, dz),
        pad(parent, width, dx, dz + 1),
    ];
    let target_biome = Biome::from_raw_id(target);
    let ok = neighbors
        .iter()
        .all(|v| can_biomes_be_neighbors(Biome::from_raw_id(*v), target_biome));
    output[(dz * width + dx) as usize] = if ok { center } else { replacement };
    true
}

fn replace_biome_edge(
    parent: &[i32],
    output: &mut [i32],
    width: i32,
    pos: (i32, i32),
    biomes: (i32, i32, i32),
) -> bool {
    let (dx, dz) = pos;
    let (center, target, replacement) = biomes;
    if center != target {
        return false;
    }
    let neighbors = [
        pad(parent, width, dx, dz - 1),
        pad(parent, width, dx + 1, dz),
        pad(parent, width, dx - 1, dz),
        pad(parent, width, dx, dz + 1),
    ];
    let ok = neighbors
        .iter()
        .all(|v| biomes_equal_or_mesa_plateau(*v, target));
    output[(dz * width + dx) as usize] = if ok { center } else { replacement };
    true
}

fn replace_if_neighbor_ocean(
    parent: &[i32],
    output: &mut [i32],
    width: i32,
    dx: i32,
    dz: i32,
    center: i32,
    replacement: i32,
) {
    let index = (dz * width + dx) as usize;
    if is_oceanic(center) {
        output[index] = center;
        return;
    }
    let neighbors = [
        pad(parent, width, dx, dz - 1),
        pad(parent, width, dx + 1, dz),
        pad(parent, width, dx - 1, dz),
        pad(parent, width, dx, dz + 1),
    ];
    output[index] = if neighbors.iter().any(|v| is_oceanic(*v)) {
        replacement
    } else {
        center
    };
}

#[inline]
fn river_filter(value: i32) -> i32 {
    if value >= 2 {
        2 + (value & 1)
    } else {
        value
    }
}

fn magnify(seed: i64, layer: Arc<dyn Layer>, times: i32) -> Arc<dyn Layer> {
    let mut current = layer;
    for i in 0..times {
        current = LayerImpl::make(seed + i as i64, Kind::Zoom, vec![current]);
    }
    current
}

fn initialize_all_biome_generators(
    _seed: i64,
    biome_size: i32,
    river_size: i32,
    fixed_biome: i32,
) -> (Arc<dyn Layer>, Arc<dyn Layer>) {
    let island = LayerImpl::make(1, Kind::Island, vec![]);
    let fuzzy = LayerImpl::make(LAYER_SEED_FUZZY_ZOOM, Kind::FuzzyZoom, vec![island]);
    let add_island = LayerImpl::make(1, Kind::AddIsland, vec![fuzzy]);
    let zoom = LayerImpl::make(LAYER_SEED_ZOOM_1, Kind::Zoom, vec![add_island]);
    let add_island1 = LayerImpl::make(2, Kind::AddIsland, vec![zoom]);
    let add_island1 = LayerImpl::make(LAYER_SEED_ADD_ISLAND, Kind::AddIsland, vec![add_island1]);
    let add_island1 = LayerImpl::make(70, Kind::AddIsland, vec![add_island1]);
    let remove_ocean = LayerImpl::make(2, Kind::RemoveTooMuchOcean, vec![add_island1]);
    let add_snow = LayerImpl::make(2, Kind::AddSnow, vec![remove_ocean]);
    let add_island2 = LayerImpl::make(3, Kind::AddIsland, vec![add_snow]);
    let edge = LayerImpl::make(2, Kind::Edge(EdgeMode::CoolWarm), vec![add_island2]);
    let edge = LayerImpl::make(2, Kind::Edge(EdgeMode::HeatIce), vec![edge]);
    let edge = LayerImpl::make(3, Kind::Edge(EdgeMode::Special), vec![edge]);
    let zoom1 = LayerImpl::make(LAYER_SEED_ZOOM_2, Kind::Zoom, vec![edge]);
    let zoom1 = LayerImpl::make(LAYER_SEED_ZOOM_3, Kind::Zoom, vec![zoom1]);
    let add_island3 = LayerImpl::make(4, Kind::AddIsland, vec![zoom1]);
    let mushroom = LayerImpl::make(5, Kind::AddMushroomIsland, vec![add_island3]);
    let deep_ocean = LayerImpl::make(4, Kind::DeepOcean, vec![mushroom]);

    let land = magnify(LAYER_SEED_BASE_ZOOM, deep_ocean, 0);
    let magnified_land = magnify(LAYER_SEED_BASE_ZOOM, land.clone(), 0);
    let river_init = LayerImpl::make(LAYER_SEED_RIVER_INIT, Kind::RiverInit, vec![magnified_land]);
    let biome = LayerImpl::make(LAYER_SEED_BIOME, Kind::Biome { fixed_biome }, vec![land]);
    let biome_zoom = magnify(LAYER_SEED_BASE_ZOOM, biome, 2);
    let biome_edge = LayerImpl::make(LAYER_SEED_BASE_ZOOM, Kind::BiomeEdge, vec![biome_zoom]);
    let river_zoom = magnify(LAYER_SEED_BASE_ZOOM, river_init.clone(), 2);
    let hills = LayerImpl::make(
        LAYER_SEED_BASE_ZOOM,
        Kind::Hills,
        vec![biome_edge, river_zoom],
    );
    let mut river_zoom = magnify(LAYER_SEED_BASE_ZOOM, river_init, 2);
    river_zoom = magnify(LAYER_SEED_BASE_ZOOM, river_zoom, river_size);
    let river = LayerImpl::make(1, Kind::River, vec![river_zoom]);
    let smooth_river = LayerImpl::make(LAYER_SEED_BASE_ZOOM, Kind::Smooth, vec![river]);
    let mut hills = LayerImpl::make(LAYER_SEED_RARE_BIOME, Kind::RareBiome, vec![hills]);

    for k in 0..biome_size {
        hills = LayerImpl::make(LAYER_SEED_BASE_ZOOM + k as i64, Kind::Zoom, vec![hills]);
        if k == 0 {
            hills = LayerImpl::make(3, Kind::AddIsland, vec![hills]);
        }
        if k == 1 || biome_size == 1 {
            hills = LayerImpl::make(LAYER_SEED_BASE_ZOOM, Kind::Shore, vec![hills]);
        }
    }

    let smooth_biomes = LayerImpl::make(LAYER_SEED_BASE_ZOOM, Kind::Smooth, vec![hills]);
    let river_mix = LayerImpl::make(
        LAYER_SEED_RIVER_INIT,
        Kind::RiverMix,
        vec![smooth_biomes, smooth_river],
    );
    let voronoi = LayerImpl::make(
        LAYER_SEED_VORONOI,
        Kind::VoronoiZoom,
        vec![river_mix.clone()],
    );
    (river_mix, voronoi)
}

/// Biome lookup for terrain generation and chunk biome arrays.
pub struct BiomeProvider {
    world_seed: i64,
    gen_biomes: Arc<dyn Layer>,
    index_layer: Arc<dyn Layer>,
}

impl BiomeProvider {
    /// `GenLayer.initializeAllBiomeGenerators(seed, worldType, null)` defaults.
    #[allow(dead_code)]
    pub fn new(seed: i64) -> Self {
        Self::with_settings(seed, &crate::worldgen::ChunkGeneratorSettings::default())
    }

    /// `GenLayer.initializeAllBiomeGenerators(seed, worldType, settings)`:
    /// `biomeSize`, `riverSize`, and `fixedBiome`.
    pub fn with_settings(seed: i64, settings: &crate::worldgen::ChunkGeneratorSettings) -> Self {
        let (gen_biomes, index_layer) = initialize_all_biome_generators(
            seed,
            settings.biome_size.max(0),
            settings.river_size.max(0),
            settings.fixed_biome,
        );
        Self {
            world_seed: seed,
            gen_biomes,
            index_layer,
        }
    }

    pub fn get_biomes_for_generation(&self, x: i32, z: i32, width: i32, height: i32) -> Vec<Biome> {
        self.gen_biomes
            .get_ints(x, z, width, height, self.world_seed)
            .into_iter()
            .map(Biome::from_raw_id)
            .collect()
    }

    pub fn get_biomes(&self, x: i32, z: i32, width: i32, height: i32) -> Vec<Biome> {
        self.index_layer
            .get_ints(x, z, width, height, self.world_seed)
            .into_iter()
            .map(Biome::from_raw_id)
            .collect()
    }

    pub fn get_biome(&self, x: i32, z: i32) -> Biome {
        let ids = self.index_layer.get_ints(x, z, 1, 1, self.world_seed);
        Biome::from_raw_id(ids[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biome_chain_produces_varied_biomes() {
        let provider = BiomeProvider::new(99_577_524);
        let biomes = provider.get_biomes(0, 0, 64, 64);
        let mut unique = std::collections::HashSet::new();
        for biome in biomes {
            unique.insert(biome.id());
        }
        assert!(unique.len() > 1, "biome chain produced a single biome");
        assert!(
            unique.contains(&Biome::OCEAN.id()),
            "no ocean generated: {:?}",
            unique
        );
    }

    #[test]
    fn full_biome_registry_is_reachable() {
        let provider = BiomeProvider::new(99_577_524);
        let biomes = provider.get_biomes_for_generation(-512, -512, 1024, 1024);
        let mut unique = std::collections::HashSet::new();
        for biome in biomes {
            unique.insert(biome.id());
        }
        assert!(
            unique.iter().any(|id| matches!(id, 21..=23)),
            "no jungle generated: {:?}",
            unique
        );
        assert!(
            unique.contains(&24),
            "no deep ocean generated: {:?}",
            unique
        );
        assert!(
            unique.iter().any(|id| *id >= 129),
            "no mutated biome generated: {:?}",
            unique
        );
    }
}
