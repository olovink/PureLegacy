//! Ports of Java 1.12.2 `net.minecraft.world.gen.feature.WorldGen*` classes.

use super::block_access::*;
use super::java_random::JavaRandom;
use crate::blocks::ids::*;

const LAKE_WIDTH: usize = 16;
const LAKE_DEPTH: usize = 8;
const LAKE_MASK_LEN: usize = LAKE_WIDTH * LAKE_WIDTH * LAKE_DEPTH;
const LAKE_INTERIOR_XZ_END: usize = LAKE_WIDTH - 1;
const LAKE_INTERIOR_Y_END: usize = LAKE_DEPTH - 1;
const LAKE_WATERLINE: usize = LAKE_DEPTH / 2;

#[inline]
fn floor(value: f64) -> i32 {
    value.floor() as i32
}

pub fn set_dirt_at(world: &mut impl GenWorld, x: i32, y: i32, z: i32) {
    if world.id(x, y, z) != DIRT {
        world.set_block(x, y, z, DIRT, 0);
    }
}

// -----------------------------------------------------------------------------
// WorldGenMinable
// -----------------------------------------------------------------------------

pub fn gen_minable(
    world: &mut (impl GenWorld + ?Sized),
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    ore: (u8, u8),
    count: i32,
) {
    if count <= 0 {
        return;
    }
    let count = count as usize;
    let angle = random.next_float() * std::f32::consts::PI;
    let radius = count as f32 / 8.0;
    let x1 = ((x + 8) as f32 + angle.sin() * radius) as f64;
    let x2 = ((x + 8) as f32 - angle.sin() * radius) as f64;
    let z1 = ((z + 8) as f32 + angle.cos() * radius) as f64;
    let z2 = ((z + 8) as f32 - angle.cos() * radius) as f64;
    let y1 = (y + random.next_int_bounded(3) - 2) as f64;
    let y2 = (y + random.next_int_bounded(3) - 2) as f64;

    for i in 0..count {
        let t = i as f32 / count as f32;
        let cx = x1 + (x2 - x1) * t as f64;
        let cy = y1 + (y2 - y1) * t as f64;
        let cz = z1 + (z2 - z1) * t as f64;
        let spread = random.next_double() * count as f64 / 16.0;
        let size_h = (((std::f32::consts::PI * t).sin() + 1.0) * spread as f32 + 1.0) as f64;
        let half_h = size_h * 0.5;
        let inv_half_h = 1.0 / half_h;
        let x_min = floor(cx - half_h);
        let y_min = floor(cy - half_h);
        let z_min = floor(cz - half_h);
        let x_max = floor(cx + half_h);
        let y_max = floor(cy + half_h);
        let z_max = floor(cz + half_h);

        for bx in x_min..=x_max {
            let dx = (bx as f64 + 0.5 - cx) * inv_half_h;
            let dx2 = dx * dx;
            if dx2 >= 1.0 {
                continue;
            }
            for by in y_min..=y_max {
                let dy = (by as f64 + 0.5 - cy) * inv_half_h;
                let dy2 = dy * dy;
                let dxy2 = dx2 + dy2;
                if dxy2 >= 1.0 {
                    continue;
                }
                for bz in z_min..=z_max {
                    let dz = (bz as f64 + 0.5 - cz) * inv_half_h;
                    if dxy2 + dz * dz >= 1.0 {
                        continue;
                    }
                    if is_stone_replaceable(world.block(bx, by, bz)) {
                        world.set_block(bx, by, bz, ore.0, ore.1);
                    }
                }
            }
        }
    }
}

pub fn is_stone_replaceable(state: (u8, u8)) -> bool {
    state.0 == STONE && state.1 != STONE_POLISHED_GRANITE && state.1 != STONE_POLISHED_DIORITE
}

// -----------------------------------------------------------------------------
// WorldGenLakes
// -----------------------------------------------------------------------------

pub fn gen_lake(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    mut x: i32,
    mut y: i32,
    mut z: i32,
    block: u8,
) -> bool {
    x -= 8;
    z -= 8;
    while y > 5 && world.is_air(x, y, z) {
        y -= 1;
    }
    if y <= 4 {
        return false;
    }
    y -= 4;

    let mut lake = [false; LAKE_MASK_LEN];
    let blobs = random.next_int_bounded(4) + 4;
    for _ in 0..blobs {
        let d0 = random.next_double() * 6.0 + 3.0;
        let d1 = random.next_double() * 4.0 + 2.0;
        let d2 = random.next_double() * 6.0 + 3.0;
        let d3 = random.next_double() * (16.0 - d0 - 2.0) + 1.0 + d0 / 2.0;
        let d4 = random.next_double() * (8.0 - d1 - 4.0) + 2.0 + d1 / 2.0;
        let d5 = random.next_double() * (16.0 - d2 - 2.0) + 1.0 + d2 / 2.0;

        for l in 1..LAKE_INTERIOR_XZ_END {
            for i1 in 1..LAKE_INTERIOR_XZ_END {
                for j1 in 1..LAKE_INTERIOR_Y_END {
                    let d6 = (l as f64 - d3) / (d0 / 2.0);
                    let d7 = (j1 as f64 - d4) / (d1 / 2.0);
                    let d8 = (i1 as f64 - d5) / (d2 / 2.0);
                    if d6 * d6 + d7 * d7 + d8 * d8 < 1.0 {
                        lake[(l * LAKE_WIDTH + i1) * LAKE_DEPTH + j1] = true;
                    }
                }
            }
        }
    }

    fn border(lake: &[bool; LAKE_MASK_LEN], k1: usize, l2: usize, k: usize) -> bool {
        let idx = (k1 * LAKE_WIDTH + l2) * LAKE_DEPTH + k;
        !lake[idx]
            && ((k1 < LAKE_WIDTH - 1 && lake[((k1 + 1) * LAKE_WIDTH + l2) * LAKE_DEPTH + k])
                || (k1 > 0 && lake[((k1 - 1) * LAKE_WIDTH + l2) * LAKE_DEPTH + k])
                || (l2 < LAKE_WIDTH - 1 && lake[(k1 * LAKE_WIDTH + l2 + 1) * LAKE_DEPTH + k])
                || (l2 > 0 && lake[(k1 * LAKE_WIDTH + (l2 - 1)) * LAKE_DEPTH + k])
                || (k < LAKE_DEPTH - 1 && lake[idx + 1])
                || (k > 0 && lake[idx - 1]))
    }

    for k1 in 0..LAKE_WIDTH {
        for l2 in 0..LAKE_WIDTH {
            for k in 0..LAKE_DEPTH {
                if !border(&lake, k1, l2, k) {
                    continue;
                }
                let id = world.id(x + k1 as i32, y + k as i32, z + l2 as i32);
                if k >= LAKE_WATERLINE && is_liquid(id) {
                    return false;
                }
                if k < LAKE_WATERLINE && !is_solid(id) && id != block {
                    return false;
                }
            }
        }
    }

    for l1 in 0..LAKE_WIDTH as i32 {
        for i3 in 0..LAKE_WIDTH as i32 {
            for i4 in 0..LAKE_DEPTH as i32 {
                if lake[((l1 * LAKE_WIDTH as i32 + i3) * LAKE_DEPTH as i32 + i4) as usize] {
                    let bid = if i4 >= LAKE_WATERLINE as i32 {
                        AIR
                    } else {
                        block
                    };
                    world.set_block(x + l1, y + i4, z + i3, bid, 0);
                }
            }
        }
    }

    for i2 in 0..LAKE_WIDTH as i32 {
        for j3 in 0..LAKE_WIDTH as i32 {
            for j4 in LAKE_WATERLINE as i32..LAKE_DEPTH as i32 {
                if !lake[((i2 * LAKE_WIDTH as i32 + j3) * LAKE_DEPTH as i32 + j4) as usize] {
                    continue;
                }
                let bx = x + i2;
                let by = y + j4 - 1;
                let bz = z + j3;
                if world.id(bx, by, bz) == DIRT {
                    let top = world.biome(bx, bz).top_block();
                    let restored = if top == MYCELIUM { MYCELIUM } else { GRASS };
                    world.set_block(bx, by, bz, restored, 0);
                }
            }
        }
    }

    if is_lava(block) {
        for j2 in 0..LAKE_WIDTH as i32 {
            for k3 in 0..LAKE_WIDTH as i32 {
                for k4 in 0..LAKE_DEPTH as i32 {
                    if !border(&lake, j2 as usize, k3 as usize, k4 as usize) {
                        continue;
                    }
                    if (k4 < LAKE_WATERLINE as i32 || random.next_int_bounded(2) != 0)
                        && is_solid(world.id(x + j2, y + k4, z + k3))
                    {
                        world.set_block(x + j2, y + k4, z + k3, STONE, 0);
                    }
                }
            }
        }
    }

    true
}

// -----------------------------------------------------------------------------
// WorldGenDungeons
// -----------------------------------------------------------------------------

pub fn gen_dungeon(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let j = random.next_int_bounded(2) + 2;
    let k = -j - 1;
    let l = j + 1;
    let k1 = random.next_int_bounded(2) + 2;
    let l1 = -k1 - 1;
    let i2 = k1 + 1;
    let mut openings = 0;

    for k2 in k..=l {
        for l2 in -1..=4 {
            for i3 in l1..=i2 {
                let bx = x + k2;
                let by = y + l2;
                let bz = z + i3;
                let solid = is_solid(world.id(bx, by, bz));
                if l2 == -1 && !solid {
                    return false;
                }
                if l2 == 4 && !solid {
                    return false;
                }
                if (k2 == k || k2 == l || i3 == l1 || i3 == i2)
                    && l2 == 0
                    && world.is_air(bx, by, bz)
                    && world.is_air(bx, by + 1, bz)
                {
                    openings += 1;
                }
            }
        }
    }
    if !(1..=5).contains(&openings) {
        return false;
    }

    for k3 in k..=l {
        for i4 in (-1..=3).rev() {
            for k4 in l1..=i2 {
                let bx = x + k3;
                let by = y + i4;
                let bz = z + k4;
                let interior = k3 != k && i4 != -1 && k4 != l1 && k3 != l && i4 != 4 && k4 != i2;
                if interior {
                    if world.id(bx, by, bz) != CHEST {
                        world.set_air(bx, by, bz);
                    }
                } else if by >= 0 && !is_solid(world.id(bx, by - 1, bz)) {
                    world.set_air(bx, by, bz);
                } else if is_solid(world.id(bx, by, bz)) && world.id(bx, by, bz) != CHEST {
                    if i4 == -1 && random.next_int_bounded(4) != 0 {
                        world.set_block(bx, by, bz, MOSSY_COBBLESTONE, 0);
                    } else {
                        world.set_block(bx, by, bz, COBBLESTONE, 0);
                    }
                }
            }
        }
    }

    for _ in 0..2 {
        for _ in 0..3 {
            let cx = x + random.next_int_bounded(j * 2 + 1) - j;
            let cz = z + random.next_int_bounded(k1 * 2 + 1) - k1;
            if !world.is_air(cx, y, cz) {
                continue;
            }
            let mut neighbors = 0;
            if is_solid(world.id(cx + 1, y, cz)) {
                neighbors += 1;
            }
            if is_solid(world.id(cx - 1, y, cz)) {
                neighbors += 1;
            }
            if is_solid(world.id(cx, y, cz + 1)) {
                neighbors += 1;
            }
            if is_solid(world.id(cx, y, cz - 1)) {
                neighbors += 1;
            }
            if neighbors == 1 {
                world.set_block(cx, y, cz, CHEST, 0);
                let _ = random.next_long();
                break;
            }
        }
    }

    world.set_block(x, y, z, MOB_SPAWNER, 0);
    let _ = random.next_int_bounded(4);
    true
}

// -----------------------------------------------------------------------------
// Simple decoration features
// -----------------------------------------------------------------------------

pub fn gen_tall_grass(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    mut x: i32,
    mut y: i32,
    mut z: i32,
    meta: u8,
) {
    let _ = (&mut x, &mut y, &mut z);
    while (world.is_air(x, y, z) || is_leaves(world.id(x, y, z))) && y > 0 {
        y -= 1;
    }
    for _ in 0..128 {
        let bx = x + random.next_int_bounded(8) - random.next_int_bounded(8);
        let by = y + random.next_int_bounded(4) - random.next_int_bounded(4);
        let bz = z + random.next_int_bounded(8) - random.next_int_bounded(8);
        if world.is_air(bx, by, bz) && can_sustain_grass(world.id(bx, by - 1, bz)) {
            world.set_block(bx, by, bz, TALLGRASS, meta);
        }
    }
}

pub fn gen_dead_bush(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    mut x: i32,
    mut y: i32,
    mut z: i32,
) {
    let _ = (&mut x, &mut y, &mut z);
    while (world.is_air(x, y, z) || is_leaves(world.id(x, y, z))) && y > 0 {
        y -= 1;
    }
    for _ in 0..4 {
        let bx = x + random.next_int_bounded(8) - random.next_int_bounded(8);
        let by = y + random.next_int_bounded(4) - random.next_int_bounded(4);
        let bz = z + random.next_int_bounded(8) - random.next_int_bounded(8);
        if world.is_air(bx, by, bz) && can_sustain_dead_bush(world.id(bx, by - 1, bz)) {
            world.set_block(bx, by, bz, DEADBUSH, 0);
        }
    }
}

pub fn gen_flower(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    flower: (u8, u8),
) {
    for _ in 0..64 {
        let bx = x + random.next_int_bounded(8) - random.next_int_bounded(8);
        let by = y + random.next_int_bounded(4) - random.next_int_bounded(4);
        let bz = z + random.next_int_bounded(8) - random.next_int_bounded(8);
        if world.is_air(bx, by, bz) && can_sustain_flower(world.id(bx, by - 1, bz)) {
            world.set_block(bx, by, bz, flower.0, flower.1);
        }
    }
}

pub fn gen_mushroom(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    id: u8,
) {
    for _ in 0..64 {
        let bx = x + random.next_int_bounded(8) - random.next_int_bounded(8);
        let by = y + random.next_int_bounded(4) - random.next_int_bounded(4);
        let bz = z + random.next_int_bounded(8) - random.next_int_bounded(8);
        let below = world.id(bx, by - 1, bz);
        if world.is_air(bx, by, bz) && can_sustain_mushroom(below) {
            world.set_block(bx, by, bz, id, 0);
        }
    }
}

pub fn gen_double_plant(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    meta: u8,
) -> bool {
    let mut placed = false;
    for _ in 0..64 {
        let bx = x + random.next_int_bounded(8) - random.next_int_bounded(8);
        let by = y + random.next_int_bounded(4) - random.next_int_bounded(4);
        let bz = z + random.next_int_bounded(8) - random.next_int_bounded(8);
        if !world.is_air(bx, by, bz) || !world.is_air(bx, by + 1, bz) {
            continue;
        }
        if !can_sustain_flower(world.id(bx, by - 1, bz)) {
            continue;
        }
        world.set_block(bx, by, bz, DOUBLE_PLANT, meta);
        world.set_block(bx, by + 1, bz, DOUBLE_PLANT, meta | 8);
        placed = true;
    }
    placed
}

pub fn gen_clay(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    count: i32,
) {
    if !is_water(world.id(x, y, z)) {
        return;
    }
    let i = random.next_int_bounded(count - 2) + 2;
    for k in (x - i)..=(x + i) {
        for l in (z - i)..=(z + i) {
            let dx = k - x;
            let dz = l - z;
            if dx * dx + dz * dz <= i * i {
                for k1 in (y - 1)..=(y + 1) {
                    let id = world.id(k, k1, l);
                    if id == DIRT || id == CLAY_BLOCK {
                        world.set_block(k, k1, l, CLAY_BLOCK, 0);
                    }
                }
            }
        }
    }
}

pub fn gen_sand(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    block: u8,
    radius: i32,
) {
    if !is_water(world.id(x, y, z)) {
        return;
    }
    let i = random.next_int_bounded(radius - 2) + 2;
    for k in (x - i)..=(x + i) {
        for l in (z - i)..=(z + i) {
            let dx = k - x;
            let dz = l - z;
            if dx * dx + dz * dz <= i * i {
                for k1 in (y - 2)..=(y + 2) {
                    let id = world.id(k, k1, l);
                    if id == DIRT || id == GRASS {
                        world.set_block(k, k1, l, block, 0);
                    }
                }
            }
        }
    }
}

pub fn gen_cactus(world: &mut impl GenWorld, random: &mut JavaRandom, x: i32, y: i32, z: i32) {
    for _ in 0..10 {
        let bx = x + random.next_int_bounded(8) - random.next_int_bounded(8);
        let by = y + random.next_int_bounded(4) - random.next_int_bounded(4);
        let bz = z + random.next_int_bounded(8) - random.next_int_bounded(8);
        if !world.is_air(bx, by, bz) {
            continue;
        }
        let inner = random.next_int_bounded(3);
        let height = 1 + random.next_int_bounded(inner + 1);
        for k in 0..height {
            if can_place_cactus(world, bx, by, bz) {
                world.set_block(bx, by + k, bz, CACTUS, 0);
            }
        }
    }
}

pub fn gen_reed(world: &mut impl GenWorld, random: &mut JavaRandom, x: i32, y: i32, z: i32) {
    for _ in 0..20 {
        let bx = x + random.next_int_bounded(4) - random.next_int_bounded(4);
        let bz = z + random.next_int_bounded(4) - random.next_int_bounded(4);
        if !world.is_air(bx, y, bz) {
            continue;
        }
        if !(is_water(world.id(bx - 1, y - 1, bz))
            || is_water(world.id(bx + 1, y - 1, bz))
            || is_water(world.id(bx, y - 1, bz - 1))
            || is_water(world.id(bx, y - 1, bz + 1)))
        {
            continue;
        }
        let inner = random.next_int_bounded(3);
        let height = 2 + random.next_int_bounded(inner + 1);
        for k in 0..height {
            if can_place_reed(world, bx, y, bz) {
                world.set_block(bx, y + k, bz, REEDS, 0);
            }
        }
    }
}

pub fn gen_waterlily(world: &mut impl GenWorld, random: &mut JavaRandom, x: i32, y: i32, z: i32) {
    for _ in 0..10 {
        let bx = x + random.next_int_bounded(8) - random.next_int_bounded(8);
        let by = y + random.next_int_bounded(4) - random.next_int_bounded(4);
        let bz = z + random.next_int_bounded(8) - random.next_int_bounded(8);
        if world.is_air(bx, by, bz) && can_place_waterlily(world, bx, by, bz) {
            world.set_block(bx, by, bz, WATERLILY, 0);
        }
    }
}

pub fn gen_pumpkin(world: &mut impl GenWorld, random: &mut JavaRandom, x: i32, y: i32, z: i32) {
    for _ in 0..64 {
        let bx = x + random.next_int_bounded(8) - random.next_int_bounded(8);
        let by = y + random.next_int_bounded(4) - random.next_int_bounded(4);
        let bz = z + random.next_int_bounded(8) - random.next_int_bounded(8);
        if world.is_air(bx, by, bz) && world.id(bx, by - 1, bz) == GRASS {
            let facing = random.next_int_bounded(4);
            world.set_block(bx, by, bz, PUMPKIN, facing as u8);
        }
    }
}

pub fn gen_liquids(world: &mut impl GenWorld, x: i32, y: i32, z: i32, id: u8) {
    if world.id(x, y + 1, z) != STONE || world.id(x, y - 1, z) != STONE {
        return;
    }
    let center = world.id(x, y, z);
    if center != AIR && center != STONE {
        return;
    }
    let mut stone_neighbors = 0;
    if world.id(x - 1, y, z) == STONE {
        stone_neighbors += 1;
    }
    if world.id(x + 1, y, z) == STONE {
        stone_neighbors += 1;
    }
    if world.id(x, y, z - 1) == STONE {
        stone_neighbors += 1;
    }
    if world.id(x, y, z + 1) == STONE {
        stone_neighbors += 1;
    }
    let mut air_neighbors = 0;
    if world.is_air(x - 1, y, z) {
        air_neighbors += 1;
    }
    if world.is_air(x + 1, y, z) {
        air_neighbors += 1;
    }
    if world.is_air(x, y, z - 1) {
        air_neighbors += 1;
    }
    if world.is_air(x, y, z + 1) {
        air_neighbors += 1;
    }
    if stone_neighbors == 3 && air_neighbors == 1 {
        world.set_block(x, y, z, id, 0);
    }
}

pub fn gen_desert_well(world: &mut impl GenWorld, x: i32, mut y: i32, z: i32) -> bool {
    while world.is_air(x, y, z) && y > 2 {
        y -= 1;
    }
    if world.id(x, y, z) != SAND || world.meta(x, y, z) != 0 {
        return false;
    }
    for i in -2..=2 {
        for j in -2..=2 {
            if world.is_air(x + i, y - 1, z + j) && world.is_air(x + i, y - 2, z + j) {
                return false;
            }
        }
    }
    for l in -1..=0 {
        for l1 in -2..=2 {
            for k in -2..=2 {
                world.set_block(x + l1, y + l, z + k, SANDSTONE, 0);
            }
        }
    }
    world.set_block(x, y, z, FLOWING_WATER, 0);
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        world.set_block(x + dx, y, z + dz, FLOWING_WATER, 0);
    }
    for i1 in -2..=2 {
        for i2 in -2..=2 {
            if i1 == -2 || i1 == 2 || i2 == -2 || i2 == 2 {
                world.set_block(x + i1, y + 1, z + i2, SANDSTONE, 0);
            }
        }
    }
    world.set_block(x + 2, y + 1, z, STONE_SLAB, 1);
    world.set_block(x - 2, y + 1, z, STONE_SLAB, 1);
    world.set_block(x, y + 1, z + 2, STONE_SLAB, 1);
    world.set_block(x, y + 1, z - 2, STONE_SLAB, 1);
    for j1 in -1..=1 {
        for j2 in -1..=1 {
            if j1 == 0 && j2 == 0 {
                world.set_block(x + j1, y + 4, z + j2, SANDSTONE, 0);
            } else {
                world.set_block(x + j1, y + 4, z + j2, STONE_SLAB, 1);
            }
        }
    }
    for k1 in 1..=3 {
        world.set_block(x - 1, y + k1, z - 1, SANDSTONE, 0);
        world.set_block(x - 1, y + k1, z + 1, SANDSTONE, 0);
        world.set_block(x + 1, y + k1, z - 1, SANDSTONE, 0);
        world.set_block(x + 1, y + k1, z + 1, SANDSTONE, 0);
    }
    true
}

pub fn gen_block_blob(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    mut x: i32,
    mut y: i32,
    mut z: i32,
    block: u8,
    radius: i32,
) -> bool {
    while y > 3 {
        if world.is_air(x, y - 1, z) {
            y -= 1;
            continue;
        }
        let below = world.id(x, y - 1, z);
        if below != GRASS && below != DIRT && below != STONE {
            y -= 1;
            continue;
        }
        break;
    }
    if y <= 3 {
        return false;
    }
    let i1 = radius;
    for _ in 0..3 {
        if i1 < 0 {
            break;
        }
        let j = i1 + random.next_int_bounded(2);
        let k = i1 + random.next_int_bounded(2);
        let l = i1 + random.next_int_bounded(2);
        let f = (j + k + l) as f32 * 0.333 + 0.5;
        for bx in (x - j)..=(x + j) {
            for by in (y - k)..=(y + k) {
                for bz in (z - l)..=(z + l) {
                    let dx = (bx - x) as f32;
                    let dy = (by - y) as f32;
                    let dz = (bz - z) as f32;
                    if dx * dx + dy * dy + dz * dz <= f * f {
                        world.set_block(bx, by, bz, block, 0);
                    }
                }
            }
        }
        x += -(i1 + 1) + random.next_int_bounded(2 + i1 * 2);
        y += 0 - random.next_int_bounded(2);
        z += -(i1 + 1) + random.next_int_bounded(2 + i1 * 2);
    }
    true
}

// -----------------------------------------------------------------------------
// Trees
// -----------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeKind {
    Oak,
    BigOak,
    Birch,
    SuperBirch,
    Spruce,
    Pine,
    MegaPine,
    MegaSpruce,
    Swamp,
    Canopy,
    Acacia,
    DarkOak,
    Jungle,
    JungleBush,
    MegaJungle,
}

pub fn gen_tree(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    kind: TreeKind,
) -> bool {
    match kind {
        TreeKind::BigOak => gen_big_tree(world, random, x, y, z),
        TreeKind::Birch | TreeKind::SuperBirch => {
            gen_birch(world, random, x, y, z, kind == TreeKind::SuperBirch)
        }
        TreeKind::Spruce => gen_taiga2(world, random, x, y, z),
        TreeKind::Pine => gen_taiga1(world, random, x, y, z),
        TreeKind::MegaPine => gen_mega_pine(world, random, x, y, z, true),
        TreeKind::MegaSpruce => gen_mega_pine(world, random, x, y, z, false),
        TreeKind::Swamp => gen_swamp(world, random, x, y, z),
        TreeKind::Canopy => gen_canopy(world, random, x, y, z),
        TreeKind::Acacia => gen_acacia(world, random, x, y, z),
        TreeKind::Jungle => gen_jungle(world, random, x, y, z),
        TreeKind::JungleBush => gen_shrub(world, random, x, y, z, (LOG, 3), (LEAVES, 3)),
        TreeKind::MegaJungle => {
            gen_mega_jungle(world, random, (x, y, z), (10, 20), ((LOG, 3), (LEAVES, 3)))
        }
        TreeKind::DarkOak => gen_dark_oak(world, random, x, y, z),
        TreeKind::Oak => gen_oak(world, random, x, y, z, (LOG, WOOD_OAK), (LEAVES, LEAF_OAK)),
    }
}

fn can_oak_grow(world: &(impl GenWorld + ?Sized), x: i32, y: i32, z: i32, height: i32) -> bool {
    if y < 1 || y + height + 1 > world.world_height() {
        return false;
    }
    for j in y..=(y + 1 + height) {
        let k = if j == y {
            0
        } else if j >= y + 1 + height - 2 {
            2
        } else {
            1
        };
        for l in (x - k)..=(x + k) {
            for i1 in (z - k)..=(z + k) {
                if j < 0 || j >= world.world_height() || !can_grow_into(world.id(l, j, i1)) {
                    return false;
                }
            }
        }
    }
    true
}

fn place_leaves_if_growable(world: &mut impl GenWorld, x: i32, y: i32, z: i32, leaf: (u8, u8)) {
    let id = world.id(x, y, z);
    if id == AIR || is_leaves(id) || id == VINE {
        world.set_block(x, y, z, leaf.0, leaf.1);
    }
}

fn log(id: u8, variant: u8) -> (u8, u8) {
    (id, variant & 0x3)
}

pub fn gen_oak(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    wood: (u8, u8),
    leaf: (u8, u8),
) -> bool {
    let height = random.next_int_bounded(3) + 4;
    if !can_oak_grow(world, x, y, z, height) {
        return false;
    }
    let below = world.id(x, y - 1, z);
    if !(below == GRASS || below == DIRT || below == FARMLAND)
        || y >= world.world_height() - height - 1
    {
        return false;
    }
    set_dirt_at(world, x, y - 1, z);
    let trunk = log(wood.0, wood.1);
    let leaves = (leaf.0, leaf.1);
    for i3 in (y + height - 3)..=(y + height) {
        let i4 = i3 - (y + height);
        let j1 = 1 - i4 / 2;
        for k1 in (x - j1)..=(x + j1) {
            let l1 = k1 - x;
            for i2 in (z - j1)..=(z + j1) {
                let j2 = i2 - z;
                if l1.abs() != j1 || j2.abs() != j1 || (random.next_int_bounded(2) != 0 && i4 != 0)
                {
                    place_leaves_if_growable(world, k1, i3, i2, leaves);
                }
            }
        }
    }
    for j3 in 0..height {
        let id = world.id(x, y + j3, z);
        if id == AIR || is_leaves(id) || id == VINE {
            world.set_block(x, y + j3, z, trunk.0, trunk.1);
        }
    }
    true
}

/// Bedrock/Java legacy vine metadata: the bit names the side the support is on
/// (1 = south, 2 = west, 4 = north, 8 = east), i.e. `BlockVine` properties.
fn vine_meta(support: (i32, i32)) -> u8 {
    match support {
        (0, 1) => 1,  // support to the south
        (-1, 0) => 2, // support to the west
        (0, -1) => 4, // support to the north
        _ => 8,       // support to the east
    }
}

/// Blocks a vine can cling to: full cubes and leaves (a leaf block has a full
/// collision face, which is what `BlockVine.canAttachTo` checks).
fn can_hold_vine(id: u8) -> bool {
    is_full_block(id) || is_leaves(id)
}

/// Place one vine block plus a hanging tail of up to `len` blocks below it.
///
/// Nothing is placed unless the target is air and the block on the `support`
/// side can hold the vine, so vines never float.
fn place_vine_strand(
    world: &mut impl GenWorld,
    x: i32,
    y: i32,
    z: i32,
    support: (i32, i32),
    len: i32,
) {
    if !world.is_air(x, y, z) || !can_hold_vine(world.id(x + support.0, y, z + support.1)) {
        return;
    }
    let meta = vine_meta(support);
    world.set_block(x, y, z, VINE, meta);
    let mut left = len;
    let mut by = y - 1;
    while left > 0 && world.is_air(x, by, z) {
        world.set_block(x, by, z, VINE, meta);
        by -= 1;
        left -= 1;
    }
}

/// Bedrock cocoa metadata: bits 0-1 age, bits 2-3 the side the pod hangs from
/// (0 = south, 1 = west, 2 = north, 3 = east).
fn cocoa_meta(support: (i32, i32), age: u8) -> u8 {
    let dir = match support {
        (0, 1) => 0,
        (-1, 0) => 1,
        (0, -1) => 2,
        _ => 3,
    };
    (dir << 2) | (age & 0x3)
}

/// Random cocoa pod on one free side of a jungle trunk block.
fn grow_cocoa(world: &mut impl GenWorld, random: &mut JavaRandom, x: i32, y: i32, z: i32) {
    if random.next_int_bounded(5) != 0 {
        return;
    }
    let support = [(1, 0), (-1, 0), (0, 1), (0, -1)][random.next_int_bounded(4) as usize];
    let (bx, bz) = (x + support.0, z + support.1);
    if world.is_air(bx, y, bz) {
        let age = random.next_int_bounded(3) as u8;
        world.set_block(bx, y, bz, COCOA, cocoa_meta(support, age));
    }
}

/// Hanging vines on the widest canopy ring, like `WorldGenTrees(vines = true)`.
fn grow_canopy_vines(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    radius: i32,
) {
    // One block outside the canopy ring so the vine hangs from the leaf side.
    let ring = radius + 1;
    for dx in -ring..=ring {
        for dz in -ring..=ring {
            if dx.abs() != ring && dz.abs() != ring {
                continue;
            }
            if random.next_int_bounded(4) != 0 {
                continue;
            }
            // Only faces have a valid vine attachment.
            let support = (-dx.signum(), -dz.signum());
            if support.0 != 0 && support.1 != 0 {
                continue;
            }
            let len = random.next_int_bounded(7);
            place_vine_strand(world, x + dx, y, z + dz, support, len);
        }
    }
}

/// `WorldGenTrees` for jungle wood (`vines = true`): a taller trunk than oak,
/// hanging canopy vines and cocoa pods on the trunk.
pub fn gen_jungle(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let height = 4 + random.next_int_bounded(7);
    if !can_oak_grow(world, x, y, z, height) {
        return false;
    }
    let below = world.id(x, y - 1, z);
    if !(below == GRASS || below == DIRT || below == FARMLAND)
        || y >= world.world_height() - height - 1
    {
        return false;
    }
    set_dirt_at(world, x, y - 1, z);
    let leaves = (LEAVES, 3);
    for i3 in (y + height - 3)..=(y + height) {
        let i4 = i3 - (y + height);
        let j1 = 1 - i4 / 2;
        for k1 in (x - j1)..=(x + j1) {
            let l1 = k1 - x;
            for i2 in (z - j1)..=(z + j1) {
                let j2 = i2 - z;
                if l1.abs() != j1 || j2.abs() != j1 || (random.next_int_bounded(2) != 0 && i4 != 0)
                {
                    place_leaves_if_growable(world, k1, i3, i2, leaves);
                }
            }
        }
    }
    for j3 in 0..height {
        let by = y + j3;
        let id = world.id(x, by, z);
        if id == AIR || is_leaves(id) || id == VINE {
            world.set_block(x, by, z, LOG, 3);
        }
        if j3 >= 2 {
            grow_cocoa(world, random, x, by, z);
        }
    }
    grow_canopy_vines(world, random, x, y + height - 3, z, 2);
    true
}

pub fn gen_birch(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    extra_height: bool,
) -> bool {
    let mut height = random.next_int_bounded(3) + 5;
    if extra_height {
        height += random.next_int_bounded(7);
    }
    if y < 1 || y + height + 1 > world.world_height() || !can_oak_grow(world, x, y, z, height) {
        return false;
    }
    let below = world.id(x, y - 1, z);
    if !(below == GRASS || below == DIRT || below == FARMLAND)
        || y >= world.world_height() - height - 1
    {
        return false;
    }
    set_dirt_at(world, x, y - 1, z);
    let trunk = log(LOG, WOOD_BIRCH);
    let leaves = (LEAVES, LEAF_BIRCH);
    for i2 in (y + height - 3)..=(y + height) {
        let k2 = i2 - (y + height);
        let l2 = 1 - k2 / 2;
        for i3 in (x - l2)..=(x + l2) {
            let j1 = i3 - x;
            for k1 in (z - l2)..=(z + l2) {
                let l1 = k1 - z;
                if l1.abs() != l2 || j1.abs() != l2 || (random.next_int_bounded(2) != 0 && k2 != 0)
                {
                    place_leaves_if_growable(world, i3, i2, k1, leaves);
                }
            }
        }
    }
    for j2 in 0..height {
        let id = world.id(x, y + j2, z);
        if id == AIR || is_leaves(id) || id == VINE {
            world.set_block(x, y + j2, z, trunk.0, trunk.1);
        }
    }
    true
}

fn gen_taiga2(world: &mut impl GenWorld, random: &mut JavaRandom, x: i32, y: i32, z: i32) -> bool {
    let i = random.next_int_bounded(4) + 6;
    let j = 1 + random.next_int_bounded(2);
    let k = i - j;
    let l = 2 + random.next_int_bounded(2);
    if y < 1 || y + i + 1 > world.world_height() {
        return false;
    }
    for yy in y..=(y + 1 + i) {
        let radius = if yy - y < j { 0 } else { l };
        for xx in (x - radius)..=(x + radius) {
            for zz in (z - radius)..=(z + radius) {
                if !can_grow_into(world.id(xx, yy, zz)) && !is_leaves(world.id(xx, yy, zz)) {
                    return false;
                }
            }
        }
    }
    let below = world.id(x, y - 1, z);
    if !(below == GRASS || below == DIRT || below == FARMLAND) || y >= world.world_height() - i - 1
    {
        return false;
    }
    set_dirt_at(world, x, y - 1, z);
    let mut i3 = random.next_int_bounded(2);
    let mut j3 = 1;
    let mut k3 = 0;
    let trunk = log(LOG, WOOD_SPRUCE);
    let leaves = (LEAVES, LEAF_SPRUCE);
    for l3 in 0..=k {
        let j4 = y + i - l3;
        for i2 in (x - i3)..=(x + i3) {
            let j2 = i2 - x;
            for k2 in (z - i3)..=(z + i3) {
                let l2 = k2 - z;
                if (j2.abs() != i3 || l2.abs() != i3 || i3 <= 0) && !is_solid(world.id(i2, j4, k2))
                {
                    world.set_block(i2, j4, k2, leaves.0, leaves.1);
                }
            }
        }
        if i3 >= j3 {
            i3 = k3;
            k3 = 1;
            j3 += 1;
            if j3 > l {
                j3 = l;
            }
        } else {
            i3 += 1;
        }
    }
    let i4 = random.next_int_bounded(3);
    for k4 in 0..(i - i4) {
        let id = world.id(x, y + k4, z);
        if id == AIR || is_leaves(id) {
            world.set_block(x, y + k4, z, trunk.0, trunk.1);
        }
    }
    true
}

fn gen_taiga1(world: &mut impl GenWorld, random: &mut JavaRandom, x: i32, y: i32, z: i32) -> bool {
    let i = random.next_int_bounded(5) + 7;
    let j = i - random.next_int_bounded(2) - 3;
    let k = i - j;
    let l = 1 + random.next_int_bounded(k + 1);
    if y < 1 || y + i + 1 > world.world_height() {
        return false;
    }
    // `WorldGenTaiga1` canGrowInto check.
    for i1 in y..=(y + 1 + i) {
        let j1 = if i1 - y < j { 0 } else { l };
        for k1 in (x - j1)..=(x + j1) {
            for l1 in (z - j1)..=(z + j1) {
                if !can_grow_into(world.id(k1, i1, l1)) {
                    return false;
                }
            }
        }
    }
    let below = world.id(x, y - 1, z);
    if !(below == GRASS || below == DIRT) || y >= world.world_height() - i - 1 {
        return false;
    }
    set_dirt_at(world, x, y - 1, z);
    let trunk = log(LOG, WOOD_SPRUCE);
    let leaves = (LEAVES, LEAF_SPRUCE);
    let mut k2 = 0;
    // `y + i` down to `y + j`: the upper bound is `i`, so a reversed
    // `i..=j` range would be empty and leave a bare trunk.
    for l2 in (y + j..=y + i).rev() {
        for j3 in (x - k2)..=(x + k2) {
            let k3 = j3 - x;
            for i2 in (z - k2)..=(z + k2) {
                let j2 = i2 - z;
                if (k3.abs() != k2 || j2.abs() != k2 || k2 <= 0) && !is_solid(world.id(j3, l2, i2))
                {
                    world.set_block(j3, l2, i2, leaves.0, leaves.1);
                }
            }
        }
        if k2 >= 1 && l2 == y + j + 1 {
            k2 -= 1;
        } else if k2 < l {
            k2 += 1;
        }
    }
    for i3 in 0..(i - 1) {
        let id = world.id(x, y + i3, z);
        if id == AIR || is_leaves(id) {
            world.set_block(x, y + i3, z, trunk.0, trunk.1);
        }
    }
    true
}

fn gen_mega_pine(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    use_base_height: bool,
) -> bool {
    // `WorldGenMegaPineTree` (`WorldGenHugeTrees` baseHeight=13, extraRandomHeight=15).
    let wh = world.world_height();
    let i = random.next_int_bounded(3) + 13 + random.next_int_bounded(15);
    let trunk = log(LOG, WOOD_SPRUCE);
    let leaves = (LEAVES, LEAF_SPRUCE);
    // `isSpaceAt` (k=1 at base, k=2 at `i >= 1 + height - 2`, else k=2; WorldGenHugeTrees uses k=2).
    let mut flag = true;
    if y >= 1 && y + i < wh {
        let mut i0 = 0;
        while i0 <= 1 + i && flag {
            let k = if i0 == 0 { 1 } else { 2 };
            let mut kk = -k;
            while kk <= k && flag {
                let mut ll = -k;
                while ll <= k && flag {
                    let id = world.id(x + kk, y + i0, z + ll);
                    if y + i0 < 0 || y + i0 >= wh || !can_grow_into(id) {
                        flag = false;
                    }
                    ll += 1;
                }
                kk += 1;
            }
            i0 += 1;
        }
    } else {
        flag = false;
    }
    if !flag {
        return false;
    }
    // `ensureDirtsUnderneath`: 2x2 dirt under the trunk.
    let below = world.id(x, y - 1, z);
    if !(below == GRASS || below == DIRT) || y < 2 {
        return false;
    }
    set_dirt_at(world, x, y - 1, z);
    set_dirt_at(world, x + 1, y - 1, z);
    set_dirt_at(world, x, y - 1, z + 1);
    set_dirt_at(world, x + 1, y - 1, z + 1);
    // `createCrown`.
    let top = y + i;
    let crown = random.next_int_bounded(5) + if use_base_height { 13 } else { 3 };
    let mut j = 0;
    let mut k = top - crown;
    while k <= top {
        let l = top - k;
        let i1 = ((l as f32 / crown as f32) * 3.5).floor() as i32;
        let width = i1
            + if l > 0 && i1 == j && (k & 1) == 0 {
                1
            } else {
                0
            };
        grow_leaves_layer_strict(world, x, k, z, width, leaves);
        j = i1;
        k += 1;
    }
    // 2x2 trunk + single column.
    for j in 0..i {
        let id = world.id(x, y + j, z);
        if id == AIR || is_leaves(id) {
            world.set_block(x, y + j, z, trunk.0, trunk.1);
        }
        if j < i - 1 {
            let id = world.id(x + 1, y + j, z);
            if id == AIR || is_leaves(id) {
                world.set_block(x + 1, y + j, z, trunk.0, trunk.1);
            }
            let id = world.id(x + 1, y + j, z + 1);
            if id == AIR || is_leaves(id) {
                world.set_block(x + 1, y + j, z + 1, trunk.0, trunk.1);
            }
            let id = world.id(x, y + j, z + 1);
            if id == AIR || is_leaves(id) {
                world.set_block(x, y + j, z + 1, trunk.0, trunk.1);
            }
        }
    }
    true
}

/// `WorldGenHugeTrees.growLeavesLayerStrict`.
fn grow_leaves_layer_strict(
    world: &mut impl GenWorld,
    cx: i32,
    cy: i32,
    cz: i32,
    width: i32,
    leaves: (u8, u8),
) {
    let i = width * width;
    for j in (-width)..=(width + 1) {
        for k in (-width)..=(width + 1) {
            let l = j - 1;
            let i1 = k - 1;
            if j * j + k * k <= i
                || l * l + i1 * i1 <= i
                || j * j + i1 * i1 <= i
                || l * l + k * k <= i
            {
                let id = world.id(cx + j, cy, cz + k);
                if id == AIR || is_leaves(id) {
                    world.set_block(cx + j, cy, cz + k, leaves.0, leaves.1);
                }
            }
        }
    }
}

fn gen_swamp(world: &mut impl GenWorld, random: &mut JavaRandom, x: i32, y: i32, z: i32) -> bool {
    let height = random.next_int_bounded(4) + 5;
    if y < 1 || y + height + 1 > world.world_height() {
        return false;
    }
    if !can_oak_grow(world, x, y, z, height) {
        return false;
    }
    let below = world.id(x, y - 1, z);
    if !(below == GRASS || below == DIRT) || y >= world.world_height() - height - 1 {
        return false;
    }
    set_dirt_at(world, x, y - 1, z);
    let trunk = log(LOG, WOOD_OAK);
    let leaves = (LEAVES, LEAF_OAK);
    for i3 in (y + height - 3)..=(y + height) {
        let i4 = i3 - (y + height);
        let j1 = 1 - i4 / 2;
        for k1 in (x - j1)..=(x + j1) {
            let l1 = k1 - x;
            for i2 in (z - j1)..=(z + j1) {
                let j2 = i2 - z;
                if l1.abs() != j1 || j2.abs() != j1 || (random.next_int_bounded(2) != 0 && i4 != 0)
                {
                    place_leaves_if_growable(world, k1, i3, i2, leaves);
                }
            }
        }
    }
    for j3 in 0..height {
        let id = world.id(x, y + j3, z);
        if id == AIR || is_leaves(id) || id == VINE {
            world.set_block(x, y + j3, z, trunk.0, trunk.1);
        }
    }
    // `WorldGenSwamp` adds hanging vines.
    for k3 in (y + height - 3)..=(y + height) {
        let j4 = k3 - (y + height);
        let k4 = 2 - j4 / 2;
        for l4 in (x - k4)..=(x + k4) {
            for i5 in (z - k4)..=(z + k4) {
                if is_leaves(world.id(l4, k3, i5)) {
                    if random.next_int_bounded(4) == 0 {
                        place_vine_strand(world, l4 - 1, k3, i5, (1, 0), 4);
                    }
                    if random.next_int_bounded(4) == 0 {
                        place_vine_strand(world, l4 + 1, k3, i5, (-1, 0), 4);
                    }
                    if random.next_int_bounded(4) == 0 {
                        place_vine_strand(world, l4, k3, i5 - 1, (0, 1), 4);
                    }
                    if random.next_int_bounded(4) == 0 {
                        place_vine_strand(world, l4, k3, i5 + 1, (0, -1), 4);
                    }
                }
            }
        }
    }
    true
}

fn gen_canopy(world: &mut impl GenWorld, random: &mut JavaRandom, x: i32, y: i32, z: i32) -> bool {
    // `WorldGenCanopyTree`.
    let i = random.next_int_bounded(3) + random.next_int_bounded(2) + 6;
    let wh = world.world_height();
    if y < 1 || y + i + 1 >= wh {
        return false;
    }
    let below = world.id(x, y - 1, z);
    if !(below == GRASS || below == DIRT) {
        return false;
    }
    // `placeTreeOfHeight`.
    let mut flag = true;
    let mut l = 0;
    while l <= i + 1 && flag {
        let i1 = if l == 0 {
            0
        } else if l >= i - 1 {
            2
        } else {
            1
        };
        for j1 in -i1..=i1 {
            for k1 in -i1..=i1 {
                if !can_grow_into(world.id(x + j1, y + l, z + k1)) {
                    flag = false;
                    break;
                }
            }
            if !flag {
                break;
            }
        }
        l += 1;
    }
    if !flag {
        return false;
    }
    // `setDirtAt` 2x2.
    set_dirt_at(world, x, y - 1, z);
    set_dirt_at(world, x + 1, y - 1, z);
    set_dirt_at(world, x, y - 1, z + 1);
    set_dirt_at(world, x + 1, y - 1, z + 1);
    let trunk = log(LOG2, WOOD_DARK_OAK);
    let leaves = (LEAVES2, LEAF_DARK_OAK);
    let place_leaf = |world: &mut dyn GenWorld, x: i32, y: i32, z: i32| {
        if world.is_air(x, y, z) {
            world.set_block(x, y, z, leaves.0, leaves.1);
        }
    };
    let place_log = |world: &mut dyn GenWorld, x: i32, y: i32, z: i32| {
        if can_grow_into(world.id(x, y, z)) {
            world.set_block(x, y, z, trunk.0, trunk.1);
        }
    };
    // `EnumFacing.Plane.HORIZONTAL` ordering (N, S, W, E).
    const HORIZONTAL: [(i32, i32); 4] = [(0, -1), (0, 1), (-1, 0), (1, 0)];
    let (fox, foz) = HORIZONTAL[random.next_int_bounded(4) as usize];
    let i1 = i - random.next_int_bounded(4);
    let mut j1 = 2 - random.next_int_bounded(3);
    let mut k1 = x;
    let mut l1 = z;
    let i2 = y + i - 1;
    for j2 in 0..i {
        if j2 >= i1 && j1 > 0 {
            k1 += fox;
            l1 += foz;
            j1 -= 1;
        }
        let k2 = y + j2;
        let id = world.id(k1, k2, l1);
        if id == AIR || is_leaves(id) {
            place_log(world, k1, k2, l1);
            place_log(world, k1 + 1, k2, l1);
            place_log(world, k1, k2, l1 + 1);
            place_log(world, k1 + 1, k2, l1 + 1);
        }
    }
    for i3 in -2i32..=0 {
        for l3 in -2i32..=0 {
            let mut k4 = -1;
            place_leaf(world, k1 + i3, i2 + k4, l1 + l3);
            place_leaf(world, 1 + k1 - i3, i2 + k4, l1 + l3);
            place_leaf(world, k1 + i3, i2 + k4, 1 + l1 - l3);
            place_leaf(world, 1 + k1 - i3, i2 + k4, 1 + l1 - l3);
            if (i3 > -2 || l3 > -1) && (i3 != -1 || l3 != -2) {
                k4 = 1;
                place_leaf(world, k1 + i3, i2 + k4, l1 + l3);
                place_leaf(world, 1 + k1 - i3, i2 + k4, l1 + l3);
                place_leaf(world, k1 + i3, i2 + k4, 1 + l1 - l3);
                place_leaf(world, 1 + k1 - i3, i2 + k4, 1 + l1 - l3);
            }
        }
    }
    if random.next_int_bounded(2) == 0 {
        place_leaf(world, k1, i2 + 2, l1);
        place_leaf(world, k1 + 1, i2 + 2, l1);
        place_leaf(world, k1 + 1, i2 + 2, l1 + 1);
        place_leaf(world, k1, i2 + 2, l1 + 1);
    }
    for j3 in -3i32..=4 {
        for i4 in -3i32..=4 {
            if (j3 != -3 || i4 != -3)
                && (j3 != -3 || i4 != 4)
                && (j3 != 4 || i4 != -3)
                && (j3 != 4 || i4 != 4)
                && (j3.abs() < 3 || i4.abs() < 3)
            {
                place_leaf(world, k1 + j3, i2, l1 + i4);
            }
        }
    }
    for k3 in -1i32..=2 {
        for j4 in -1i32..=2 {
            if (!(0..=1).contains(&k3) || !(0..=1).contains(&j4)) && random.next_int_bounded(3) <= 0
            {
                let l4 = random.next_int_bounded(3) + 2;
                for i5 in 0..l4 {
                    place_log(world, x + k3, i2 - i5 - 1, z + j4);
                }
                for j5 in -1i32..=1 {
                    for l2 in -1i32..=1 {
                        place_leaf(world, k1 + k3 + j5, i2, l1 + j4 + l2);
                    }
                }
                for k5 in -2i32..=2 {
                    for l5 in -2i32..=2 {
                        if k5.abs() != 2 || l5.abs() != 2 {
                            place_leaf(world, k1 + k3 + k5, i2 - 1, l1 + j4 + l5);
                        }
                    }
                }
            }
        }
    }
    true
}

fn gen_acacia(world: &mut impl GenWorld, random: &mut JavaRandom, x: i32, y: i32, z: i32) -> bool {
    // `WorldGenSavannaTree`.
    let i = random.next_int_bounded(3) + random.next_int_bounded(3) + 5;
    let wh = world.world_height();
    // `EnumFacing.Plane.HORIZONTAL` ordering (N, S, W, E); `getFrontOffset*`.
    const HORIZONTAL: [(i32, i32); 4] = [(0, -1), (0, 1), (-1, 0), (1, 0)];
    let mut flag = true;
    if y >= 1 && y + i < wh {
        for j in y..=(y + 1 + i) {
            let k = if j == y {
                0
            } else if j >= y + 1 + i - 2 {
                2
            } else {
                1
            };
            if !flag {
                break;
            }
            for l in (x - k)..=(x + k) {
                if !flag {
                    break;
                }
                for i1 in (z - k)..=(z + k) {
                    if j < 0 || j >= wh || !can_grow_into(world.id(l, j, i1)) {
                        flag = false;
                        break;
                    }
                }
            }
        }
    } else {
        flag = false;
    }
    if !flag {
        return false;
    }
    let below = world.id(x, y - 1, z);
    if !(below == GRASS || below == DIRT) || y >= wh - i - 1 {
        return false;
    }
    set_dirt_at(world, x, y - 1, z);
    let trunk = log(LOG2, WOOD_ACACIA);
    let leaves = (LEAVES2, LEAF_ACACIA);
    let facing = random.next_int_bounded(4) as usize;
    let (fox, foz) = HORIZONTAL[facing];
    let k2 = i - random.next_int_bounded(4) - 1;
    let mut l2 = 3 - random.next_int_bounded(3);
    let mut cx = x;
    let mut cz = z;
    let mut k1 = 0;
    for l1 in 0..i {
        let i2 = y + l1;
        if l1 >= k2 && l2 > 0 {
            cx += fox;
            cz += foz;
            l2 -= 1;
        }
        let id = world.id(cx, i2, cz);
        if id == AIR || is_leaves(id) {
            world.set_block(cx, i2, cz, trunk.0, trunk.1);
            k1 = i2;
        }
    }
    // canopy at blockpos2 = (cx, k1, cz)
    let (mut px, mut pz) = (cx, cz);
    for j3 in -3..=3i32 {
        for i4 in -3..=3i32 {
            if j3.abs() != 3 || i4.abs() != 3 {
                place_leaves_if_growable(world, px + j3, k1, pz + i4, leaves);
            }
        }
    }
    let k1 = k1 + 1;
    for k3 in -1..=1i32 {
        for j4 in -1..=1i32 {
            place_leaves_if_growable(world, px + k3, k1, pz + j4, leaves);
        }
    }
    place_leaves_if_growable(world, px + 2, k1, pz, leaves);
    place_leaves_if_growable(world, px - 2, k1, pz, leaves);
    place_leaves_if_growable(world, px, k1, pz + 2, leaves);
    place_leaves_if_growable(world, px, k1, pz - 2, leaves);
    // secondary branch (`enumfacing1 != enumfacing`)
    px = x;
    pz = z;
    let facing1 = random.next_int_bounded(4) as usize;
    if facing1 != facing {
        let (fox1, foz1) = HORIZONTAL[facing1];
        let l3 = k2 - random.next_int_bounded(2) - 1;
        let mut k4 = 1 + random.next_int_bounded(3);
        let mut k1 = 0;
        let mut l4 = l3;
        while l4 < i && k4 > 0 {
            if l4 >= 1 {
                let j2 = y + l4;
                px += fox1;
                pz += foz1;
                let id = world.id(px, j2, pz);
                if id == AIR || is_leaves(id) {
                    world.set_block(px, j2, pz, trunk.0, trunk.1);
                    k1 = j2;
                }
            }
            l4 += 1;
            k4 -= 1;
        }
        if k1 > 0 {
            let (bx, bz) = (px, pz);
            for i5 in -2..=2i32 {
                for k5 in -2..=2i32 {
                    if i5.abs() != 2 || k5.abs() != 2 {
                        place_leaves_if_growable(world, bx + i5, k1, bz + k5, leaves);
                    }
                }
            }
            let k1 = k1 + 1;
            for j5 in -1..=1i32 {
                for l5 in -1..=1i32 {
                    place_leaves_if_growable(world, bx + j5, k1, bz + l5, leaves);
                }
            }
        }
    }
    true
}

fn gen_dark_oak(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let _ = random;
    gen_canopy(world, random, x, y, z)
}

pub fn gen_big_mushroom(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    id: Option<u8>,
) -> bool {
    let block = id.unwrap_or(if random.next_int_bounded(2) == 0 {
        BROWN_MUSHROOM_BLOCK
    } else {
        RED_MUSHROOM_BLOCK
    });
    // `WorldGenBigMushroom`: `i = rand.nextInt(3) + 4; if (rand.nextInt(12) == 0) i *= 2;`
    let mut i = random.next_int_bounded(3) + 4;
    if random.next_int_bounded(12) == 0 {
        i *= 2;
    }
    if y < 1 || y + i + 1 >= world.world_height() {
        return false;
    }
    // `isSpaceAt` scan (k = 3, 0 below `position.y + 3`).
    for yy in y..=(y + 1 + i) {
        let k = if yy <= y + 3 { 0 } else { 3 };
        for xx in (x - k)..=(x + k) {
            for zz in (z - k)..=(z + k) {
                if yy < 0 || yy >= world.world_height() {
                    return false;
                }
                let id = world.id(xx, yy, zz);
                if id != AIR && !is_leaves(id) {
                    return false;
                }
            }
        }
    }
    let below = world.id(x, y - 1, z);
    if below != DIRT && below != GRASS && below != MYCELIUM {
        return false;
    }
    // `BlockHugeMushroom.EnumType` cap facing metadata.
    const NORTH_WEST: u8 = 1;
    const NORTH_EAST: u8 = 3;
    const SOUTH_WEST: u8 = 7;
    const SOUTH_EAST: u8 = 9;
    const CENTER: u8 = 5;
    const ALL_INSIDE: u8 = 0;
    const STEM: u8 = 10;
    let k2 = if block == RED_MUSHROOM_BLOCK {
        y + i - 3
    } else {
        y + i
    };
    for l2 in k2..=(y + i) {
        let mut j3 = 1;
        if l2 < y + i {
            j3 += 1;
        }
        if block == BROWN_MUSHROOM_BLOCK {
            j3 = 3;
        }
        let k3 = x - j3;
        let l3 = x + j3;
        let j1 = z - j3;
        let k1 = z + j3;
        for l1 in k3..=l3 {
            for i2 in j1..=k1 {
                let mut meta = CENTER;
                if l1 == k3 {
                    meta -= 1;
                } else if l1 == l3 {
                    meta += 1;
                }
                if i2 == j1 {
                    meta -= 3;
                } else if i2 == k1 {
                    meta += 3;
                }
                if block == BROWN_MUSHROOM_BLOCK || l2 < y + i {
                    if (l1 == k3 || l1 == l3) && (i2 == j1 || i2 == k1) {
                        continue;
                    }
                    if l1 == x - (j3 - 1) && i2 == j1 {
                        meta = NORTH_WEST;
                    }
                    if l1 == k3 && i2 == z - (j3 - 1) {
                        meta = NORTH_WEST;
                    }
                    if l1 == x + (j3 - 1) && i2 == j1 {
                        meta = NORTH_EAST;
                    }
                    if l1 == l3 && i2 == z - (j3 - 1) {
                        meta = NORTH_EAST;
                    }
                    if l1 == x - (j3 - 1) && i2 == k1 {
                        meta = SOUTH_WEST;
                    }
                    if l1 == k3 && i2 == z + (j3 - 1) {
                        meta = SOUTH_WEST;
                    }
                    if l1 == x + (j3 - 1) && i2 == k1 {
                        meta = SOUTH_EAST;
                    }
                    if l1 == l3 && i2 == z + (j3 - 1) {
                        meta = SOUTH_EAST;
                    }
                }
                if meta == CENTER && l2 < y + i {
                    meta = ALL_INSIDE;
                }
                if (y >= y + i - 1 || meta != ALL_INSIDE) && !is_full_block(world.id(l1, l2, i2)) {
                    world.set_block(l1, l2, i2, block, meta);
                }
            }
        }
    }
    for h in 0..i {
        if !is_full_block(world.id(x, y + h, z)) {
            world.set_block(x, y + h, z, block, STEM);
        }
    }
    true
}

// -----------------------------------------------------------------------------
// WorldGenBigTree simplified faithful branching core
// -----------------------------------------------------------------------------

pub fn gen_big_tree(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let mut rand = JavaRandom::new(random.next_long());
    let mut height_limit = 5 + rand.next_int_bounded(12);
    let below = world.id(x, y - 1, z);
    if below != DIRT && below != GRASS && below != FARMLAND {
        return false;
    }
    let line = check_block_line(world, x, y, z, x, y + height_limit - 1, z);
    if line >= 0 {
        if line < 6 {
            return false;
        }
        height_limit = line;
    }
    let height = ((height_limit as f64 * 0.618) as i32)
        .min(height_limit - 1)
        .max(0);
    let leaf_distance_limit = 5;
    let leaf_density = 1.0f64;
    let scale_width = 1.0f64;
    let branch_slope = 0.381f64;
    let mut foliage: Vec<(i32, i32, i32, i32)> = Vec::new();
    let k = height_limit - leaf_distance_limit;
    foliage.push((x, y + k, z, y + height));
    let mut k = k;
    while k >= 0 {
        let f = big_layer_size(height_limit, k);
        if f >= 0.0 {
            let i = ((1.382 + (leaf_density * height_limit as f64 / 13.0).powi(2)).floor() as i32)
                .max(1);
            for _ in 0..i {
                let d0 = scale_width * f as f64 * (rand.next_float() as f64 + 0.328);
                let d1 = rand.next_float() as f64 * 2.0 * std::f64::consts::PI;
                let d2 = d0 * d1.sin() + 0.5;
                let d3 = d0 * d1.cos() + 0.5;
                let bx = floor(x as f64 + d2);
                let by = y + k - 1;
                let bz = floor(z as f64 + d3);
                if check_block_line(world, bx, by, bz, bx, by + leaf_distance_limit, bz) == -1 {
                    let i1 = x - bx;
                    let j1 = z - bz;
                    let d4 = by as f64 - ((i1 * i1 + j1 * j1) as f64).sqrt() * branch_slope;
                    let k1 = if d4 > (y + height) as f64 {
                        y + height
                    } else {
                        d4 as i32
                    };
                    if check_block_line(world, x, k1, z, bx, by, bz) == -1 {
                        foliage.push((bx, by, bz, k1));
                    }
                }
            }
        }
        k -= 1;
    }
    for (fx, fy, fz, _) in &foliage {
        for i in 0..leaf_distance_limit {
            let size = if i == 0 || i == leaf_distance_limit - 1 {
                2.0
            } else {
                3.0
            };
            cross_section(world, *fx, *fy + i, *fz, size, (LEAVES, LEAF_OAK));
        }
    }
    limb(world, (x, y, z), (x, y + height, z), (LOG, WOOD_OAK));
    for (fx, fy, fz, branch_base) in &foliage {
        if *branch_base - y >= (height_limit as f64 * 0.2) as i32 {
            limb(
                world,
                (x, *branch_base, z),
                (*fx, *fy, *fz),
                (LOG, WOOD_OAK),
            );
        }
    }
    true
}

fn big_layer_size(height_limit: i32, y: i32) -> f32 {
    if (y as f32) < height_limit as f32 * 0.3 {
        return -1.0;
    }
    let f = height_limit as f32 / 2.0;
    let f1 = f - y as f32;
    let mut f2 = (f * f - f1 * f1).sqrt();
    if f1 == 0.0 {
        f2 = f;
    } else if f1.abs() >= f {
        return 0.0;
    }
    f2 * 0.5
}

fn cross_section(world: &mut impl GenWorld, x: i32, y: i32, z: i32, size: f32, block: (u8, u8)) {
    let i = (size + 0.618) as i32;
    for j in -i..=i {
        for k in -i..=i {
            let a = (j.abs() as f32 + 0.5).powi(2) + (k.abs() as f32 + 0.5).powi(2);
            if a <= size * size {
                let id = world.id(x + j, y, z + k);
                if id == AIR || is_leaves(id) {
                    world.set_block(x + j, y, z + k, block.0, block.1);
                }
            }
        }
    }
}

fn limb(world: &mut impl GenWorld, from: (i32, i32, i32), to: (i32, i32, i32), block: (u8, u8)) {
    let (x1, y1, z1) = from;
    let (x2, y2, z2) = to;
    let (id, variant) = block;
    let dx = x2 - x1;
    let dy = y2 - y1;
    let dz = z2 - z1;
    let i = dx.abs().max(dy.abs()).max(dz.abs());
    if i == 0 {
        return;
    }
    let fx = dx as f32 / i as f32;
    let fy = dy as f32 / i as f32;
    let fz = dz as f32 / i as f32;
    for j in 0..=i {
        let bx = floor(x1 as f64 + 0.5 + j as f64 * fx as f64);
        let by = floor(y1 as f64 + 0.5 + j as f64 * fy as f64);
        let bz = floor(z1 as f64 + 0.5 + j as f64 * fz as f64);
        // The 1.1.5 reference server places every tree log with species-only
        // metadata (axis Y). Setting horizontal axis bits on branch logs makes
        // them render crosswise to the branch.
        world.set_block(bx, by, bz, id, variant & 0x3);
    }
}

fn check_block_line(
    world: &(impl GenWorld + ?Sized),
    x1: i32,
    y1: i32,
    z1: i32,
    x2: i32,
    y2: i32,
    z2: i32,
) -> i32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let dz = z2 - z1;
    let i = dx.abs().max(dy.abs()).max(dz.abs());
    if i == 0 {
        return -1;
    }
    let fx = dx as f32 / i as f32;
    let fy = dy as f32 / i as f32;
    let fz = dz as f32 / i as f32;
    for j in 0..=i {
        let bx = floor(x1 as f64 + 0.5 + j as f64 * fx as f64);
        let by = floor(y1 as f64 + 0.5 + j as f64 * fy as f64);
        let bz = floor(z1 as f64 + 0.5 + j as f64 * fz as f64);
        if !can_grow_into(world.id(bx, by, bz)) {
            return j;
        }
    }
    -1
}

// -----------------------------------------------------------------------------
// Remaining `net.minecraft.world.gen.feature.WorldGen*` populators.
// -----------------------------------------------------------------------------

/// `WorldGenMelon`.
pub fn gen_melon(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    for _ in 0..64 {
        let bx = x + random.next_int_bounded(8) - random.next_int_bounded(8);
        let by = y + random.next_int_bounded(4) - random.next_int_bounded(4);
        let bz = z + random.next_int_bounded(8) - random.next_int_bounded(8);
        // `Blocks.MELON_BLOCK.canPlaceBlockAt` + grass check.
        if world.is_air(bx, by, bz) && world.id(bx, by - 1, bz) == GRASS {
            world.set_block(bx, by, bz, MELON_BLOCK, 0);
        }
    }
    true
}

/// `WorldGenShrub`.
pub fn gen_shrub(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    mut x: i32,
    mut y: i32,
    z: i32,
    wood: (u8, u8),
    leaf: (u8, u8),
) -> bool {
    while (world.is_air(x, y, z) || is_leaves(world.id(x, y, z))) && y > 0 {
        y -= 1;
    }
    let below = world.id(x, y, z);
    if below == DIRT || below == GRASS {
        y += 1;
        world.set_block(x, y, z, wood.0, wood.1);
        let mut i = y;
        while i <= y + 2 {
            let j = i - y;
            let k = 2 - j;
            for l in (x - k)..=(x + k) {
                let i1 = l - x;
                for j1 in (z - k)..=(z + k) {
                    let k1 = j1 - z;
                    if i1.abs() != k || k1.abs() != k || random.next_int_bounded(2) != 0 {
                        let id = world.id(l, i, j1);
                        if id == AIR || is_leaves(id) {
                            world.set_block(l, i, j1, leaf.0, leaf.1);
                        }
                    }
                }
            }
            i += 1;
        }
    }
    let _ = &mut x;
    true
}

/// `WorldGenVines`. Vine side facing is preserved (`BlockVine` property meta).
pub fn gen_vines(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    // `EnumFacing.Plane.HORIZONTAL` ordering (N, S, W, E): support offset and
    // the matching vine metadata bit.
    const HORIZONTAL: [((i32, i32, i32), u8); 4] = [
        ((0, 0, -1), 4), // support north
        ((0, 0, 1), 1),  // support south
        ((-1, 0, 0), 2), // support west
        ((1, 0, 0), 8),  // support east
    ];
    let mut x = x;
    let mut y = y;
    let mut z = z;
    let top = world.world_height().min(128);
    while y < top {
        if world.is_air(x, y, z) {
            for ((dx, dy, dz), meta) in HORIZONTAL {
                // `Blocks.VINE.canPlaceBlockOnSide(world, pos, facing)`.
                let (sx, sy, sz) = (x + dx, y + dy, z + dz);
                if can_hold_vine(world.id(sx, sy, sz)) {
                    world.set_block(x, y, z, VINE, meta);
                    break;
                }
            }
        } else {
            x += random.next_int_bounded(4) - random.next_int_bounded(4);
            z += random.next_int_bounded(4) - random.next_int_bounded(4);
        }
        y += 1;
    }
    true
}

/// `WorldGenFire`.
pub fn gen_fire(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    for _ in 0..64 {
        let bx = x + random.next_int_bounded(8) - random.next_int_bounded(8);
        let by = y + random.next_int_bounded(4) - random.next_int_bounded(4);
        let bz = z + random.next_int_bounded(8) - random.next_int_bounded(8);
        if world.is_air(bx, by, bz) && world.id(bx, by - 1, bz) == NETHERRACK {
            world.set_block(bx, by, bz, FIRE, 0);
        }
    }
    true
}

fn glowstone_cluster(world: &mut impl GenWorld, random: &mut JavaRandom, x: i32, y: i32, z: i32) {
    if !world.is_air(x, y, z) {
        return;
    }
    if world.id(x, y + 1, z) != NETHERRACK {
        return;
    }
    world.set_block(x, y, z, GLOWSTONE, 0);
    // `EnumFacing.values()` order: DOWN, UP, NORTH, SOUTH, WEST, EAST.
    const FACES: [(i32, i32, i32); 6] = [
        (0, -1, 0),
        (0, 1, 0),
        (0, 0, -1),
        (0, 0, 1),
        (-1, 0, 0),
        (1, 0, 0),
    ];
    for _ in 0..1500 {
        let bx = x + random.next_int_bounded(8) - random.next_int_bounded(8);
        let by = y - random.next_int_bounded(12);
        let bz = z + random.next_int_bounded(8) - random.next_int_bounded(8);
        if world.is_air(bx, by, bz) {
            let mut j = 0;
            for (dx, dy, dz) in FACES {
                if world.id(bx + dx, by + dy, bz + dz) == GLOWSTONE {
                    j += 1;
                }
                if j > 1 {
                    break;
                }
            }
            if j == 1 {
                world.set_block(bx, by, bz, GLOWSTONE, 0);
            }
        }
    }
}

/// `WorldGenGlowStone1`.
pub fn gen_glowstone1(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    if !world.is_air(x, y, z) || world.id(x, y + 1, z) != NETHERRACK {
        return false;
    }
    glowstone_cluster(world, random, x, y, z);
    true
}

/// `WorldGenGlowStone2`.
pub fn gen_glowstone2(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    if !world.is_air(x, y, z) || world.id(x, y + 1, z) != NETHERRACK {
        return false;
    }
    glowstone_cluster(world, random, x, y, z);
    true
}

/// `WorldGenHellLava`.
pub fn gen_hell_lava(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    inside_rock: bool,
) -> bool {
    if world.id(x, y + 1, z) != NETHERRACK {
        return false;
    }
    let center = world.id(x, y, z);
    if !world.is_air(x, y, z) && center != NETHERRACK {
        return false;
    }
    let mut i = 0;
    if world.id(x - 1, y, z) == NETHERRACK {
        i += 1;
    }
    if world.id(x + 1, y, z) == NETHERRACK {
        i += 1;
    }
    if world.id(x, y, z - 1) == NETHERRACK {
        i += 1;
    }
    if world.id(x, y, z + 1) == NETHERRACK {
        i += 1;
    }
    if world.id(x, y - 1, z) == NETHERRACK {
        i += 1;
    }
    let mut j = 0;
    if world.is_air(x - 1, y, z) {
        j += 1;
    }
    if world.is_air(x + 1, y, z) {
        j += 1;
    }
    if world.is_air(x, y, z - 1) {
        j += 1;
    }
    if world.is_air(x, y, z + 1) {
        j += 1;
    }
    if world.is_air(x, y - 1, z) {
        j += 1;
    }
    if (!inside_rock && i == 4 && j == 1) || i == 5 {
        world.set_block(x, y, z, FLOWING_LAVA, 0);
    }
    let _ = random;
    true
}

/// `WorldGenIceSpike`.
pub fn gen_ice_spike(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    mut x: i32,
    mut y: i32,
    mut z: i32,
) -> bool {
    while world.is_air(x, y, z) && y > 2 {
        y -= 1;
    }
    if world.id(x, y, z) != SNOW {
        return false;
    }
    y += random.next_int_bounded(4);
    let i = random.next_int_bounded(4) + 7;
    let j = i / 4 + random.next_int_bounded(2);
    if j > 1 && random.next_int_bounded(60) == 0 {
        y += 10 + random.next_int_bounded(30);
    }
    let wh = world.world_height();
    for k in 0..i {
        let f = (1.0 - k as f32 / i as f32) * j as f32;
        let l = f.ceil() as i32;
        for i1 in -l..=l {
            let f1 = i1.abs() as f32 - 0.25;
            for j1 in -l..=l {
                let f2 = j1.abs() as f32 - 0.25;
                if (i1 == 0 && j1 == 0 || f1 * f1 + f2 * f2 <= f * f)
                    && (i1 != -l && i1 != l && j1 != -l && j1 != l || random.next_float() <= 0.75)
                {
                    let id = world.id(x + i1, y + k, z + j1);
                    if id == AIR || id == DIRT || id == SNOW || id == ICE {
                        world.set_block(x + i1, y + k, z + j1, PACKED_ICE, 0);
                    }
                    if k != 0 && l > 1 {
                        let id = world.id(x + i1, y - k, z + j1);
                        if id == AIR || id == DIRT || id == SNOW || id == ICE {
                            world.set_block(x + i1, y - k, z + j1, PACKED_ICE, 0);
                        }
                    }
                }
            }
        }
    }
    let k1 = (j - 1).clamp(0, 1);
    for l1 in -k1..=k1 {
        for i2 in -k1..=k1 {
            let mut by = y - 1;
            let mut j2 = 50;
            if l1.abs() == 1 && i2.abs() == 1 {
                j2 = random.next_int_bounded(5);
            }
            while by > 50 && by < wh {
                let id = world.id(x + l1, by, z + i2);
                if !(id == AIR || id == DIRT || id == SNOW || id == ICE || id == PACKED_ICE) {
                    break;
                }
                world.set_block(x + l1, by, z + i2, PACKED_ICE, 0);
                by -= 1;
                j2 -= 1;
                if j2 <= 0 {
                    by -= random.next_int_bounded(5) + 1;
                    j2 = random.next_int_bounded(5);
                }
            }
        }
    }
    let _ = &mut x;
    let _ = &mut z;
    true
}

/// `WorldGenIcePath`.
pub fn gen_ice_path(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    mut x: i32,
    mut y: i32,
    mut z: i32,
    base_width: i32,
) -> bool {
    while world.is_air(x, y, z) && y > 2 {
        y -= 1;
    }
    if world.id(x, y, z) != SNOW {
        return false;
    }
    let i = random.next_int_bounded(base_width - 2) + 2;
    for k in (x - i)..=(x + i) {
        for l in (z - i)..=(z + i) {
            let i1 = k - x;
            let j1 = l - z;
            if i1 * i1 + j1 * j1 <= i * i {
                for k1 in (y - 1)..=(y + 1) {
                    let id = world.id(k, k1, l);
                    if id == DIRT || id == SNOW || id == ICE {
                        world.set_block(k, k1, l, PACKED_ICE, 0);
                    }
                }
            }
        }
    }
    let _ = &mut x;
    let _ = &mut z;
    true
}

/// `WorldGenEndGateway`.
pub fn gen_end_gateway(
    world: &mut impl GenWorld,
    _random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    for dx in -1..=1 {
        for dy in -2..=2 {
            for dz in -1..=1 {
                let bx = x + dx;
                let by = y + dy;
                let bz = z + dz;
                let flag = dx == 0;
                let flag1 = dy == 0;
                let flag2 = dz == 0;
                let flag3 = dy.abs() == 2;
                if flag && flag1 && flag2 {
                    world.set_block(bx, by, bz, END_GATEWAY, 0);
                } else if flag1 {
                    world.set_block(bx, by, bz, AIR, 0);
                } else if (flag3 && flag && flag2) || ((flag || flag2) && !flag3) {
                    world.set_block(bx, by, bz, BEDROCK, 0);
                } else {
                    world.set_block(bx, by, bz, AIR, 0);
                }
            }
        }
    }
    true
}

/// `WorldGenEndIsland`.
pub fn gen_end_island(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let mut f = (random.next_int_bounded(3) + 4) as f32;
    let mut i = 0;
    while f > 0.5 {
        let lo = (-f).floor() as i32;
        let hi = f.ceil() as i32;
        for j in lo..=hi {
            for k in lo..=hi {
                if ((j * j + k * k) as f32) <= (f + 1.0) * (f + 1.0) {
                    world.set_block(x + j, y - i, z + k, END_STONE, 0);
                }
            }
        }
        f -= random.next_int_bounded(2) as f32 + 0.5;
        i += 1;
    }
    true
}

/// `WorldGenEndPodium`.
pub fn gen_end_podium(
    world: &mut impl GenWorld,
    _random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    active_portal: bool,
) -> bool {
    // `BlockTorch.FACING` meta: EAST=1, WEST=2, SOUTH=3, NORTH=4.
    for dx in (x - 4)..=(x + 4) {
        for dy in (y - 1)..=(y + 32) {
            for dz in (z - 4)..=(z + 4) {
                let d0 = (((dx - x) * (dx - x) + (dz - z) * (dz - z)) as f64).sqrt();
                if d0 <= 3.5 {
                    if dy < y {
                        if d0 <= 2.5 {
                            world.set_block(dx, dy, dz, BEDROCK, 0);
                        } else {
                            world.set_block(dx, dy, dz, END_STONE, 0);
                        }
                    } else if dy > y {
                        world.set_block(dx, dy, dz, AIR, 0);
                    } else if d0 > 2.5 {
                        world.set_block(dx, dy, dz, BEDROCK, 0);
                    } else if active_portal {
                        world.set_block(dx, dy, dz, END_PORTAL, 0);
                    } else {
                        world.set_block(dx, dy, dz, AIR, 0);
                    }
                }
            }
        }
    }
    for i in 0..4 {
        world.set_block(x, y + i, z, BEDROCK, 0);
    }
    let by = y + 2;
    // `EnumFacing.Plane.HORIZONTAL` (N,S,W,E); torch points outward.
    // NORTH(0,0,-1)->meta4, SOUTH->3, WEST->2, EAST->1
    let torches = [
        (0, 0, -1, 4u8),
        (0, 0, 1, 3u8),
        (-1, 0, 0, 2u8),
        (1, 0, 0, 1u8),
    ];
    for (dx, _dy, dz, meta) in torches {
        world.set_block(x + dx, by, z + dz, TORCH, meta);
    }
    true
}

/// `WorldGenSpikes` (blocks only; no ender-crystal entity spawn).
pub fn gen_spikes(
    world: &mut impl GenWorld,
    _random: &mut JavaRandom,
    x: i32,
    z: i32,
    radius: i32,
    height: i32,
    guarded: bool,
) -> bool {
    let wh = world.world_height();
    for dx in (x - radius)..=(x + radius) {
        for dy in 0..(height + 10) {
            for dz in (z - radius)..=(z + radius) {
                let dist_sq = ((dx - x) * (dx - x) + (dz - z) * (dz - z)) as i64;
                if dist_sq <= (radius * radius + 1) as i64 && dy < height {
                    world.set_block(dx, dy, dz, OBSIDIAN, 0);
                } else if dy > 65 && dy < wh {
                    world.set_block(dx, dy, dz, AIR, 0);
                }
            }
        }
    }
    if guarded {
        for j in -2i32..=2 {
            for k in -2i32..=2 {
                if j.abs() == 2 || k.abs() == 2 {
                    world.set_block(x + j, height, z + k, IRON_BARS, 0);
                    world.set_block(x + j, height + 1, z + k, IRON_BARS, 0);
                    world.set_block(x + j, height + 2, z + k, IRON_BARS, 0);
                }
                world.set_block(x + j, height + 3, z + k, IRON_BARS, 0);
            }
        }
    }
    world.set_block(x, height, z, BEDROCK, 0);
    true
}

/// `WorldGeneratorBonusChest` (chest + torch; no loot-table wiring).
pub fn gen_bonus_chest(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    mut x: i32,
    mut y: i32,
    mut z: i32,
) -> bool {
    while (world.is_air(x, y, z) || is_leaves(world.id(x, y, z))) && y > 1 {
        y -= 1;
    }
    if y < 1 {
        return false;
    }
    y += 1;
    for _ in 0..4 {
        let bx = x + random.next_int_bounded(4) - random.next_int_bounded(4);
        let by = y + random.next_int_bounded(3) - random.next_int_bounded(3);
        let bz = z + random.next_int_bounded(4) - random.next_int_bounded(4);
        if world.is_air(bx, by, bz) && is_full_block(world.id(bx, by - 1, bz)) {
            world.set_block(bx, by, bz, CHEST, 0);
            world.spawn_container(crate::worldgen::block_access::ContainerSpawn {
                x: bx,
                y: by,
                z: bz,
                loot: crate::worldgen::block_access::StructureLoot::SpawnBonusChest,
                seed: random.next_long(),
            });
            let torches = [(bx + 1, bz), (bx - 1, bz), (bx, bz - 1), (bx, bz + 1)];
            for (tx, tz) in torches {
                if world.is_air(tx, by, tz) && is_full_block(world.id(tx, by - 1, tz)) {
                    // 1.1.5 (Bedrock) uses 0 for a standing torch; Java uses 5.
                    world.set_block(tx, by, tz, TORCH, 0);
                }
            }
            let _ = &mut x;
            let _ = &mut z;
            return true;
        }
    }
    false
}

/// `WorldGenBush` (mushroom bush on sustaining block).
pub fn gen_bush(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    block: u8,
) -> bool {
    for _ in 0..64 {
        let bx = x + random.next_int_bounded(8) - random.next_int_bounded(8);
        let by = y + random.next_int_bounded(4) - random.next_int_bounded(4);
        let bz = z + random.next_int_bounded(8) - random.next_int_bounded(8);
        if world.is_air(bx, by, bz) && can_sustain_mushroom(world.id(bx, by - 1, bz)) {
            world.set_block(bx, by, bz, block, 0);
        }
    }
    true
}

/// `WorldGenFossils`. Vanilla places NBT structure templates
/// (`fossils/fossil_*`, `fossils/fossil_*_coal`) with rotation/integrity. This
/// protocol-113 build has no structure-template engine and no bundled NBT
/// assets, so it emits a built-in minimal fossil spine instead: a short
/// bone-block spine with occasional coal-ore inclusions.
pub fn gen_fossil(
    world: &mut impl GenWorld,
    _random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    // `WorldGenFossils` uses a per-chunk random seeded with 987234911.
    let mut random = JavaRandom::new(987234911);
    let _ = random.next_int_bounded(4); // rotation
    let _ = random.next_int_bounded(8); // template index
    let k1 = y.max(10) - random.next_int_bounded(10) - 15;
    let top = k1 + 4 + random.next_int_bounded(3);
    for dy in k1..=top {
        // 2-wide bone spine
        world.set_block(x, dy, z, BONE_BLOCK, 0);
        if random.next_int_bounded(3) != 0 {
            world.set_block(x + 1, dy, z, BONE_BLOCK, 0);
        }
        // coal variant inclusions
        if random.next_int_bounded(10) == 0 {
            world.set_block(x, dy, z + 1, COAL_ORE, 0);
        }
    }
    let _ = random;
    true
}

/// `WorldGenMegaJungle` (`WorldGenHugeTrees`): huge 2x2 trunk, branches, vines.
pub fn gen_mega_jungle(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    origin: (i32, i32, i32),
    heights: (i32, i32),
    blocks: ((u8, u8), (u8, u8)),
) -> bool {
    let (x, y, z) = origin;
    let (base_height, extra_random_height) = heights;
    let (wood, leaf) = blocks;
    let wh = world.world_height();
    let mut i = random.next_int_bounded(3) + base_height;
    if extra_random_height > 1 {
        i += random.next_int_bounded(extra_random_height);
    }
    // `ensureGrowable`
    let mut flag = true;
    if y >= 1 && y + i < wh {
        let mut i0 = 0;
        while i0 <= 1 + i && flag {
            let k = if i0 == 0 { 1 } else { 2 };
            let mut kk = -k;
            while kk <= k && flag {
                let mut ll = -k;
                while ll <= k && flag {
                    let id = world.id(x + kk, y + i0, z + ll);
                    if y + i0 < 0 || y + i0 >= wh || !can_grow_into(id) {
                        flag = false;
                    }
                    ll += 1;
                }
                kk += 1;
            }
            i0 += 1;
        }
    } else {
        flag = false;
    }
    if !flag {
        return false;
    }
    let below = world.id(x, y - 1, z);
    if !(below == GRASS || below == DIRT) || y < 2 {
        return false;
    }
    set_dirt_at(world, x, y - 1, z);
    set_dirt_at(world, x + 1, y - 1, z);
    set_dirt_at(world, x, y - 1, z + 1);
    set_dirt_at(world, x + 1, y - 1, z + 1);
    // `createCrown`
    grow_leaves_layer_strict(world, x, y + i, z, 3, leaf);
    let mut j = y + i - 2 - random.next_int_bounded(4);
    while j > y + i / 2 {
        let f = random.next_float() * std::f32::consts::TAU;
        let mut k = x + (0.5 + f.cos() * 4.0) as i32;
        let mut l = z + (0.5 + f.sin() * 4.0) as i32;
        for i1 in 0..5 {
            k = x + (1.5 + f.cos() * i1 as f32) as i32;
            l = z + (1.5 + f.sin() * i1 as f32) as i32;
            world.set_block(k, j - 3 + i1 / 2, l, wood.0, wood.1);
        }
        let j2 = 1 + random.next_int_bounded(2);
        let j1 = j;
        let mut k1 = j - j2;
        while k1 <= j1 {
            let l1 = k1 - j1;
            grow_leaves_layer(world, k, k1, l, 1 - l1, leaf);
            k1 += 1;
        }
        j -= 2 + random.next_int_bounded(4);
    }
    // trunk + vines
    for i2 in 0..i {
        let bx = x;
        let by = y + i2;
        let bz = z;
        if can_grow_into(world.id(bx, by, bz)) {
            world.set_block(bx, by, bz, wood.0, wood.1);
            if i2 > 0 {
                place_vine(world, random, bx - 1, by, bz, (1, 0));
                place_vine(world, random, bx, by, bz - 1, (0, 1));
            }
        }
        if i2 < i - 1 {
            let (ex, ez) = (bx + 1, bz);
            if can_grow_into(world.id(ex, by, ez)) {
                world.set_block(ex, by, ez, wood.0, wood.1);
                if i2 > 0 {
                    place_vine(world, random, ex + 1, by, ez, (-1, 0));
                    place_vine(world, random, ex, by, ez - 1, (0, 1));
                }
            }
            let (ex, ez) = (bx + 1, bz + 1);
            if can_grow_into(world.id(ex, by, ez)) {
                world.set_block(ex, by, ez, wood.0, wood.1);
                if i2 > 0 {
                    place_vine(world, random, ex + 1, by, ez, (-1, 0));
                    place_vine(world, random, ex, by, ez + 1, (0, -1));
                }
            }
            let (ex, ez) = (bx, bz + 1);
            if can_grow_into(world.id(ex, by, ez)) {
                world.set_block(ex, by, ez, wood.0, wood.1);
                if i2 > 0 {
                    place_vine(world, random, ex - 1, by, ez, (1, 0));
                    place_vine(world, random, ex, by, ez + 1, (0, -1));
                }
            }
        }
        // Cocoa only lands on free outer faces (inner sides are trunk).
        if i2 >= 2 && i2 + 2 < i {
            grow_cocoa(world, random, bx, by, bz);
        }
    }
    true
}

/// Vanilla-ish vine chance for huge jungle trunks.
fn place_vine(
    world: &mut impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    support: (i32, i32),
) {
    if random.next_int_bounded(3) > 0 {
        place_vine_strand(world, x, y, z, support, 3);
    }
}

/// `WorldGenHugeTrees.growLeavesLayer`.
fn grow_leaves_layer(
    world: &mut impl GenWorld,
    cx: i32,
    cy: i32,
    cz: i32,
    width: i32,
    leaves: (u8, u8),
) {
    let i = width * width;
    for j in (-width)..=width {
        for k in (-width)..=width {
            if j * j + k * k <= i {
                let id = world.id(cx + j, cy, cz + k);
                if id == AIR || is_leaves(id) {
                    world.set_block(cx + j, cy, cz + k, leaves.0, leaves.1);
                }
            }
        }
    }
}

#[cfg(test)]
mod populator_facing_tests {
    use super::super::biome::Biome;
    use super::*;

    #[derive(Default)]
    struct MockWorld {
        blocks: std::collections::HashMap<(i32, i32, i32), (u8, u8)>,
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
            Biome::OCEAN
        }
    }

    #[test]
    fn vines_attach_to_a_support_and_hang_down() {
        // Metadata bit names the support side (Java `BlockVine` properties).
        assert_eq!(vine_meta((0, 1)), 1);
        assert_eq!(vine_meta((-1, 0)), 2);
        assert_eq!(vine_meta((0, -1)), 4);
        assert_eq!(vine_meta((1, 0)), 8);

        let mut w = MockWorld::default();
        for y in 0..=20 {
            for z in -2..=2 {
                w.set_block(1, y, z, STONE, 0);
            }
        }
        place_vine_strand(&mut w, 0, 10, 0, (1, 0), 3);
        assert_eq!(w.block(0, 10, 0), (VINE, 8));
        for y in 7..=9 {
            assert_eq!(w.block(0, y, 0), (VINE, 8), "vine missing at y {y}");
        }
        assert_eq!(w.block(0, 6, 0), (AIR, 0), "vine tail too long");

        // A non-air cell stops the tail.
        w.set_block(0, 8, 0, STONE, 0);
        place_vine_strand(&mut w, 0, 12, 0, (1, 0), 4);
        assert_eq!(w.block(0, 9, 0), (VINE, 8));
        assert_eq!(w.block(0, 8, 0), (STONE, 0));

        // No support: nothing is placed.
        place_vine_strand(&mut w, -5, 10, 0, (1, 0), 3);
        assert_eq!(w.block(-5, 10, 0), (AIR, 0));
    }

    #[test]
    fn jungle_tree_grows_tall_with_vines_and_cocoa() {
        let mut saw_vine = false;
        let mut saw_cocoa = false;
        for seed in 0..40i64 {
            let mut w = MockWorld::default();
            for x in -4..=4 {
                for z in -4..=4 {
                    w.set_block(x, 0, z, GRASS, 0);
                }
            }
            let mut rng = JavaRandom::new(seed);
            assert!(gen_jungle(&mut w, &mut rng, 0, 1, 0));
            let trunk_height = (1..=12).take_while(|&y| w.block(0, y, 0).0 == LOG).count();
            assert!(
                (4..=10).contains(&trunk_height),
                "unexpected trunk height {trunk_height}"
            );
            assert!(
                w.blocks
                    .values()
                    .any(|&(id, meta)| id == LEAVES && meta == 3),
                "jungle tree has no jungle leaves"
            );
            saw_vine |= w.blocks.values().any(|&(id, _)| id == VINE);
            saw_cocoa |= w.blocks.values().any(|&(id, _)| id == COCOA);
        }
        assert!(saw_vine, "no vines generated on jungle trees");
        assert!(saw_cocoa, "no cocoa generated on jungle trees");
    }

    #[test]
    fn bonus_chest_torches_are_standing_bedrock_torches() {
        for seed in 0..20 {
            let mut w = MockWorld::default();
            // Solid floor so the chest/torch support checks succeed.
            for x in -3..=3 {
                for z in -3..=3 {
                    for y in 0..=2 {
                        w.set_block(x, y, z, STONE, 0);
                    }
                }
            }
            let mut rng = JavaRandom::new(seed);
            if gen_bonus_chest(&mut w, &mut rng, 0, 3, 0) {
                for &(id, meta) in w.blocks.values() {
                    if id == TORCH {
                        // Java standing torch is 5; 1.1.5 uses 0.
                        assert!(meta != 5, "Java standing-torch meta leaked");
                        assert!(meta <= 4, "unknown torch meta {meta}");
                    }
                }
                return;
            }
        }
        panic!("bonus chest never placed");
    }

    #[test]
    fn oak_trees_use_oak_wood_and_leaves() {
        for seed in 0..500 {
            let mut w = MockWorld::default();
            w.set_block(0, 0, 0, GRASS, 0);
            let mut rng = JavaRandom::new(seed);
            if gen_tree(&mut w, &mut rng, 0, 1, 0, TreeKind::Oak) {
                for &(id, _) in w.blocks.values() {
                    assert!(
                        id != LOG2 && id != LEAVES2,
                        "seed {seed}: oak tree placed acacia blocks"
                    );
                }
                return;
            }
        }
        panic!("no oak tree placed");
    }

    #[test]
    fn spruce_trees_always_have_leaves() {
        for seed in 0..500 {
            for kind in [
                TreeKind::Spruce,
                TreeKind::Pine,
                TreeKind::MegaSpruce,
                TreeKind::MegaPine,
            ] {
                let mut w = MockWorld::default();
                w.set_block(0, 0, 0, GRASS, 0);
                let mut rng = JavaRandom::new(seed);
                if gen_tree(&mut w, &mut rng, 0, 1, 0, kind) {
                    let leaves = w.blocks.values().filter(|&&(id, _)| id == LEAVES).count();
                    let logs = w.blocks.values().filter(|&&(id, _)| id == LOG).count();
                    assert!(
                        leaves > 0,
                        "seed {seed}: {kind:?} has {logs} logs but no leaves"
                    );
                }
            }
        }
    }

    #[test]
    fn tree_logs_never_carry_axis_bits() {
        let kinds = [
            TreeKind::Oak,
            TreeKind::BigOak,
            TreeKind::Birch,
            TreeKind::Spruce,
            TreeKind::Pine,
            TreeKind::MegaSpruce,
            TreeKind::MegaPine,
            TreeKind::Swamp,
            TreeKind::Canopy,
            TreeKind::Acacia,
            TreeKind::DarkOak,
            TreeKind::Jungle,
        ];
        let mut placed = 0;
        for seed in 0..100 {
            for kind in kinds {
                let mut w = MockWorld::default();
                w.set_block(0, 0, 0, GRASS, 0);
                let mut rng = JavaRandom::new(seed);
                if !gen_tree(&mut w, &mut rng, 0, 1, 0, kind) {
                    continue;
                }
                placed += 1;
                for (&(x, y, z), &(id, meta)) in &w.blocks {
                    if id == LOG || id == LOG2 {
                        assert_eq!(
                            meta & 0x0c,
                            0,
                            "seed {seed}: {kind:?} placed axis bits at ({x}, {y}, {z}) meta {meta}"
                        );
                    }
                }
            }
        }
        assert!(placed > 10, "too few trees placed: {placed}");
    }

    #[test]
    fn big_mushroom_cap_facing_is_per_position() {
        // force brown mushroom + no height doubling by retrying seeds until placed
        for seed in 0..50 {
            let mut w = MockWorld::default();
            w.set_block(0, 0, 0, DIRT, 0);
            let mut rng = JavaRandom::new(seed);
            if gen_big_mushroom(&mut w, &mut rng, 0, 1, 0, Some(BROWN_MUSHROOM_BLOCK)) {
                // stem meta 10, cap meta in {0..9}, never uniformly 5 everywhere
                let mut metas = std::collections::HashSet::new();
                for (&(_, _, _), &(id, meta)) in &w.blocks {
                    if id == BROWN_MUSHROOM_BLOCK {
                        metas.insert(meta);
                    }
                }
                assert!(metas.contains(&10), "stem meta 10 expected: {:?}", metas);
                assert!(metas.len() > 1, "cap facing must vary, got {:?}", metas);
                assert!(
                    metas.contains(&0) || metas.contains(&5),
                    "inside/center expected: {:?}",
                    metas
                );
                return;
            }
        }
        panic!("no big mushroom placed");
    }
}
