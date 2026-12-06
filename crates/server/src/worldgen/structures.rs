//! Deterministic 1.12.2 structure placement primitives.
//!
//! Full template structures are intentionally expressed as block operations so
//! they work with the existing isolated population workspace and spill safely
//! into neighbouring chunks. The spacing and seed mixing follow the vanilla
//! structure-seed convention.

use super::biome::Biome;
use super::block_access::GenWorld;
use super::java_random::JavaRandom;
use crate::blocks::ids::{
    AIR, BEETROOTS, BOOKSHELF, CARROTS, CHEST, COBBLESTONE, CRAFTING_TABLE, FARMLAND, FENCE,
    FURNACE, GLASS_PANE, GRASS_PATH, LOG, LOG2, PLANKS, SANDSTONE, SANDSTONE_STAIRS, SPRUCE_STAIRS,
    STONE_BRICK_STAIRS, TORCH, WATER, WHEAT, WOODEN_DOOR, WOOD_ACACIA, WOOD_OAK, WOOD_SPRUCE,
};

#[inline]
fn structure_seed(seed: i64, cx: i32, cz: i32, salt: i64) -> JavaRandom {
    JavaRandom::new(
        seed ^ (cx as i64).wrapping_mul(341_873_128_712)
            ^ (cz as i64).wrapping_mul(132_897_987_541)
            ^ salt,
    )
}

#[inline]
fn floor_div(value: i32, divisor: i32) -> i32 {
    let quotient = value / divisor;
    let remainder = value % divisor;
    if remainder < 0 {
        quotient - 1
    } else {
        quotient
    }
}

fn is_village_start(seed: i64, chunk_x: i32, chunk_z: i32) -> bool {
    const REGION: i32 = 32;
    let region_x = floor_div(chunk_x, REGION);
    let region_z = floor_div(chunk_z, REGION);
    // `World.setRandomSeed(regionX, regionZ, 10387312)` from 1.12.2.
    let mut random = JavaRandom::new(
        (region_x as i64)
            .wrapping_mul(341_873_128_712)
            .wrapping_add((region_z as i64).wrapping_mul(132_897_987_541))
            .wrapping_add(seed)
            .wrapping_add(10_387_312),
    );
    // `MapGenVillage` uses spacing 32 and separation 8, hence a 24 chunk
    // candidate window inside every region.
    let start_x = region_x * REGION + random.next_int_bounded(REGION - 8);
    let start_z = region_z * REGION + random.next_int_bounded(REGION - 8);
    chunk_x == start_x && chunk_z == start_z
}

#[derive(Clone, Copy)]
struct VillagePalette {
    wall: u8,
    wall_meta: u8,
    roof: u8,
    roof_meta: u8,
    foundation: u8,
    log: u8,
    log_meta: u8,
    #[allow(dead_code)]
    stair: u8,
}

fn village_palette(biome: Biome) -> VillagePalette {
    match biome.id() {
        2 => VillagePalette {
            wall: SANDSTONE,
            wall_meta: 0,
            roof: SANDSTONE,
            roof_meta: 0,
            foundation: SANDSTONE,
            log: LOG,
            log_meta: WOOD_OAK,
            stair: SANDSTONE_STAIRS,
        },
        5 => VillagePalette {
            wall: PLANKS,
            wall_meta: WOOD_SPRUCE,
            roof: PLANKS,
            roof_meta: WOOD_SPRUCE,
            foundation: COBBLESTONE,
            log: LOG,
            log_meta: WOOD_SPRUCE,
            stair: SPRUCE_STAIRS,
        },
        35 => VillagePalette {
            wall: PLANKS,
            wall_meta: WOOD_ACACIA,
            roof: PLANKS,
            roof_meta: WOOD_ACACIA,
            foundation: LOG2,
            log: LOG2,
            log_meta: WOOD_ACACIA,
            stair: SPRUCE_STAIRS,
        },
        _ => VillagePalette {
            wall: PLANKS,
            wall_meta: WOOD_OAK,
            roof: PLANKS,
            roof_meta: WOOD_OAK,
            foundation: COBBLESTONE,
            log: LOG,
            log_meta: WOOD_OAK,
            stair: STONE_BRICK_STAIRS,
        },
    }
}

#[derive(Clone, Copy)]
enum HouseKind {
    Home,
    Library,
    Butcher,
    Smith,
    Church,
}

fn place_house(
    world: &mut impl GenWorld,
    x: i32,
    z: i32,
    width: i32,
    depth: i32,
    y: i32,
    palette: VillagePalette,
    kind: HouseKind,
) {
    let x0 = x - width / 2;
    let z0 = z - depth / 2;
    let wall_height = if matches!(kind, HouseKind::Church) {
        5
    } else {
        3
    };

    // Level the footprint with a solid foundation and build framed walls.
    for dx in 0..width {
        for dz in 0..depth {
            let bx = x0 + dx;
            let bz = z0 + dz;
            let ground = world.column_height(bx, bz).max(1);
            if ground < y {
                for fy in ground..y {
                    world.set_block(bx, fy, bz, palette.foundation, 0);
                }
            }
            world.set_block(bx, y, bz, palette.foundation, 0);
            let edge_x = dx == 0 || dx == width - 1;
            let edge_z = dz == 0 || dz == depth - 1;
            for dy in 1..=wall_height {
                let wall = edge_x || edge_z;
                let corner = (dx == 0 || dx == width - 1) && (dz == 0 || dz == depth - 1);
                let window =
                    dy == 2 && ((edge_x && dz == depth / 2) || (edge_z && dx == width / 2));
                let (id, meta) = if corner {
                    (palette.log, palette.log_meta)
                } else if window {
                    (GLASS_PANE, 0)
                } else if wall {
                    (palette.wall, palette.wall_meta)
                } else {
                    (AIR, 0)
                };
                world.set_block(bx, y + dy, bz, id, meta);
            }
        }
    }

    // Gabled roof: each successive ridge layer shrinks toward the centre.
    let roof_layers = (width.min(depth) / 2).max(1);
    for layer in 0..=roof_layers {
        let ry = y + wall_height + 1 + layer;
        let min_x = x0 + layer;
        let max_x = x0 + width - 1 - layer;
        let min_z = z0 + layer;
        let max_z = z0 + depth - 1 - layer;
        for rx in min_x..=max_x {
            world.set_block(rx, ry, min_z, palette.roof, palette.roof_meta);
            world.set_block(rx, ry, max_z, palette.roof, palette.roof_meta);
        }
        for rz in min_z..=max_z {
            world.set_block(min_x, ry, rz, palette.roof, palette.roof_meta);
            world.set_block(max_x, ry, rz, palette.roof, palette.roof_meta);
        }
    }

    // Front entrance with upper/lower legacy door halves.
    let door_x = x;
    let door_z = z0;
    world.set_block(door_x, y + 1, door_z, WOODEN_DOOR, 0);
    world.set_block(door_x, y + 2, door_z, WOODEN_DOOR, 8);

    match kind {
        HouseKind::Home => {
            world.set_block(x + 1, y + 1, z, CRAFTING_TABLE, 0);
            world.set_block(x - 1, y + 1, z, TORCH, 0);
        }
        HouseKind::Library => {
            for dx in [-2, 2] {
                for dz in [-1, 0, 1] {
                    world.set_block(x + dx, y + 1, z + dz, BOOKSHELF, 0);
                }
            }
            world.set_block(x, y + 1, z + 1, PLANKS, palette.wall_meta);
        }
        HouseKind::Butcher => {
            world.set_block(x - 1, y + 1, z + 1, FURNACE, 0);
            world.set_block(x + 1, y + 1, z + 1, CHEST, 0);
        }
        HouseKind::Smith => {
            world.set_block(x - 1, y + 1, z + 1, FURNACE, 0);
            world.set_block(x + 1, y + 1, z + 1, FURNACE, 0);
            world.set_block(x, y + 1, z + 1, CRAFTING_TABLE, 0);
        }
        HouseKind::Church => {
            for dy in 1..=wall_height {
                world.set_block(x, y + dy, z, AIR, 0);
            }
            for dx in -1..=1 {
                world.set_block(x + dx, y + wall_height + 2, z, palette.foundation, 0);
            }
            world.set_block(x, y + 1, z - 1, AIR, 0);
            world.set_block(x, y + 2, z - 1, AIR, 0);
        }
    }
}

fn place_well(world: &mut impl GenWorld, x: i32, z: i32, y: i32, palette: VillagePalette) {
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            let border = dx.abs() == 2 || dz.abs() == 2;
            world.set_block(
                x + dx,
                y,
                z + dz,
                if border { palette.foundation } else { WATER },
                0,
            );
        }
    }
    for dx in -1i32..=1 {
        for dz in -1i32..=1 {
            world.set_block(x + dx, y + 1, z + dz, palette.foundation, 0);
        }
    }
    world.set_block(x, y + 1, z, WATER, 0);
    for dx in [-2, 2] {
        for dz in [-2, 2] {
            for dy in 1..=3 {
                world.set_block(x + dx, y + dy, z + dz, FENCE, palette.log_meta);
            }
        }
    }
    world.set_block(x, y + 4, z, TORCH, 0);
}

fn place_farm(
    world: &mut impl GenWorld,
    x: i32,
    z: i32,
    y: i32,
    palette: VillagePalette,
    crop_id: u8,
) {
    // Long irrigated plots use the same mixed crop rows as village farms.
    for dx in -4..=4 {
        for dz in -4..=4 {
            let irrigation = dx == 0;
            let plot = if irrigation { WATER } else { FARMLAND };
            world.set_block(x + dx, y, z + dz, plot, 0);
            if !irrigation {
                world.set_block(x + dx, y + 1, z + dz, crop_id, 0);
            }
        }
    }
    for dx in [-5, 5] {
        for dz in -5..=5 {
            world.set_block(x + dx, y, z + dz, FENCE, palette.log_meta);
        }
    }
    for dz in [-5, 5] {
        for dx in -4..=4 {
            world.set_block(x + dx, y, z + dz, FENCE, palette.log_meta);
        }
    }
    world.set_block(x - 5, y, z, AIR, 0);
}

/// Generate a compact village district around one vanilla-style village start.
/// The start spacing is 32 chunks, while every piece remains inside the 3x3
/// population workspace so writes crossing a chunk border are atomic.
pub fn generate_village(world: &mut impl GenWorld, seed: i64, chunk_x: i32, chunk_z: i32) -> bool {
    let biome = world.biome(chunk_x * 16 + 8, chunk_z * 16 + 8);
    // `MapGenVillage.VILLAGE_SPAWN_BIOMES`: plains, desert, taiga, savanna.
    if !matches!(biome.id(), 1 | 2 | 5 | 35) {
        return false;
    }
    if !is_village_start(seed, chunk_x, chunk_z) {
        return false;
    }
    let mut random = structure_seed(seed, chunk_x, chunk_z, 0);
    let x = chunk_x * 16 + 2 + random.next_int_bounded(12);
    let z = chunk_z * 16 + 2 + random.next_int_bounded(12);
    let y = world.column_height(x, z).max(1);
    let palette = village_palette(biome);
    place_well(world, x, z, y, palette);

    // Road surfaces use the Bedrock 1.1.5 legacy Grass Path block ID.
    for i in -10..=10 {
        world.set_block(x + i, y, z, GRASS_PATH, 0);
        world.set_block(x, y, z + i, GRASS_PATH, 0);
    }
    for (dx, dz, length) in [(-1, -1, 7), (1, -1, 7), (-1, 1, 7), (1, 1, 7)] {
        for i in 1..=length {
            let px = x + dx * i;
            let pz = z + dz * i;
            let py = world.column_height(px, pz).max(1);
            world.set_block(px, py, pz, GRASS_PATH, 0);
        }
    }

    // Six lots, all within the 3x3 chunk population workspace.
    let lots = [
        (-7, -7, 5, 5, HouseKind::Home),
        (7, -7, 5, 5, HouseKind::Library),
        (-7, 7, 5, 5, HouseKind::Butcher),
        (7, 7, 5, 5, HouseKind::Smith),
        (-11, 0, 5, 7, HouseKind::Church),
        (11, 0, 5, 5, HouseKind::Home),
    ];
    for (dx, dz, width, depth, kind) in lots {
        let hx = x + dx;
        let hz = z + dz;
        let hy = world.column_height(hx, hz).max(1);
        place_house(world, hx, hz, width, depth, hy, palette, kind);
    }

    for (dx, dz, crop) in [(-7, 13, WHEAT), (7, 13, CARROTS)] {
        let fx = x + dx;
        let fz = z + dz;
        let fy = world.column_height(fx, fz).max(1);
        place_farm(world, fx, fz, fy, palette, crop);
    }
    // A small communal beetroot patch adds a third crop without exceeding the workspace.
    let fx = x;
    let fz = z + 13;
    let fy = world.column_height(fx, fz).max(1);
    place_farm(world, fx, fz, fy, palette, BEETROOTS);
    true
}

/// Compact mineshaft entrance. The corridor can be extended by future pieces
/// while retaining deterministic placement and population safety today.
pub fn generate_mineshaft(
    world: &mut impl GenWorld,
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
) -> bool {
    if (chunk_x * 31 + chunk_z * 17).rem_euclid(40) != 0 {
        return false;
    }
    let mut random = structure_seed(seed, chunk_x, chunk_z, 0x4d494e4553484146);
    let x = chunk_x * 16 + random.next_int_bounded(16);
    let z = chunk_z * 16 + random.next_int_bounded(16);
    let y = 20 + random.next_int_bounded(24);
    for i in 0..12 {
        world.set_block(x + i, y, z, PLANKS, WOOD_OAK);
    }
    true
}

pub fn generate_temple(world: &mut impl GenWorld, seed: i64, chunk_x: i32, chunk_z: i32) -> bool {
    // Do not emit the old placeholder perimeter: it was only a 9x9 sandstone
    // outline, not a temple, and appeared as an unexplained square in terrain.
    let _ = (world, seed, chunk_x, chunk_z);
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worldgen::biome::Biome;
    use std::collections::HashMap;

    struct MockWorld {
        blocks: HashMap<(i32, i32, i32), (u8, u8)>,
    }

    impl GenWorld for MockWorld {
        fn sea_level(&self) -> i32 {
            63
        }
        fn world_height(&self) -> i32 {
            128
        }
        fn block(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
            self.blocks.get(&(x, y, z)).copied().unwrap_or((AIR, 0))
        }
        fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8, meta: u8) {
            self.blocks.insert((x, y, z), (id, meta));
        }
        fn biome(&self, _x: i32, _z: i32) -> Biome {
            Biome::PLAINS
        }
    }

    #[test]
    fn village_layout_is_deterministic_and_has_core_pieces() {
        let (start_x, start_z) = (-16..16)
            .flat_map(|x| (-16..16).map(move |z| (x, z)))
            .find(|&(x, z)| is_village_start(1234, x, z))
            .expect("seed must have a village candidate");
        let mut first = MockWorld {
            blocks: HashMap::new(),
        };
        let mut second = MockWorld {
            blocks: HashMap::new(),
        };
        assert!(generate_village(&mut first, 1234, start_x, start_z));
        assert!(generate_village(&mut second, 1234, start_x, start_z));
        assert_eq!(first.blocks, second.blocks);
        assert!(first.blocks.values().any(|&(id, _)| id == WATER));
        assert!(first.blocks.values().any(|&(id, _)| id == PLANKS));
        assert!(first.blocks.values().any(|&(id, _)| id == FARMLAND));
    }
}
