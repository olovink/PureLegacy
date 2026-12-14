//! Port of Java 1.12.2 `StructureOceanMonument` and
//! `StructureOceanMonumentPieces`.
//!
//! The monument is one `MonumentBuilding` piece that lays out a 5x5x3 room
//! graph, builds the outer shell and wings, and generates child room pieces.
//! Placement follows the vanilla 32-chunk spacing grid (salt `10387313`).
//! Because protocol 113 has no deep-ocean id, the deep-ocean gate accepts any
//! ocean biome instead of only `DEEP_OCEAN`.

use super::biome::Biome;
use super::block_access::GenWorld;
use super::java_random::JavaRandom;
use super::scattered::{hash_float, BoundingBox, PieceBase};
use crate::blocks::ids::*;
use crate::math::Facing;

const SPACING: i32 = 32;
const SEPARATION: i32 = 5;
const MONUMENT_SALT: i64 = 10_387_313;

// EnumFacing index order is DOWN, UP, NORTH, SOUTH, WEST, EAST.
const DIR_DOWN: usize = 0;
const DIR_UP: usize = 1;
const DIR_NORTH: usize = 2;
const DIR_SOUTH: usize = 3;
const DIR_WEST: usize = 4;
const DIR_EAST: usize = 5;

const ROUGH: (u8, u8) = (PRISMARINE, 0);
// Protocol 113 wire order differs from Java 1.12.2: Bedrock has
// 1 = dark prismarine and 2 = prismarine bricks (Java is the opposite).
const BRICKS: (u8, u8) = (PRISMARINE, 2);
const DARK: (u8, u8) = (PRISMARINE, 1);
const DOT_DECO: (u8, u8) = BRICKS;
const LANTERN: (u8, u8) = (SEA_LANTERN, 0);
const WATER_STATE: (u8, u8) = (WATER, 0);

fn dir_opposite(dir: usize) -> usize {
    match dir {
        DIR_DOWN => DIR_UP,
        DIR_UP => DIR_DOWN,
        DIR_NORTH => DIR_SOUTH,
        DIR_SOUTH => DIR_NORTH,
        DIR_WEST => DIR_EAST,
        _ => DIR_WEST,
    }
}

/// `getRoomIndex(x, y, z)`.
#[inline]
const fn room_index(x: i32, y: i32, z: i32) -> usize {
    (y * 25 + z * 5 + x) as usize
}

const GRIDROOM_SOURCE_INDEX: usize = room_index(2, 0, 0);
const GRIDROOM_TOP_CONNECT_INDEX: usize = room_index(2, 2, 0);
const GRIDROOM_LEFTWING_CONNECT_INDEX: usize = room_index(0, 1, 0);
const GRIDROOM_RIGHTWING_CONNECT_INDEX: usize = room_index(4, 1, 0);

#[derive(Clone)]
struct RoomDefinition {
    index: i32,
    connections: [Option<usize>; 6],
    has_opening: [bool; 6],
    claimed: bool,
    is_source: bool,
    scan_index: i32,
}

impl RoomDefinition {
    fn new(index: i32) -> Self {
        Self {
            index,
            connections: [None; 6],
            has_opening: [false; 6],
            claimed: false,
            is_source: false,
            scan_index: 0,
        }
    }

    fn is_special(&self) -> bool {
        self.index >= 75
    }

    fn update_openings(&mut self) {
        for i in 0..6 {
            self.has_opening[i] = self.connections[i].is_some();
        }
    }

    fn count_openings(&self) -> i32 {
        self.has_opening.iter().filter(|open| **open).count() as i32
    }
}

fn set_connection(rooms: &mut [Option<RoomDefinition>], from: usize, dir: usize, to: usize) {
    rooms[from].as_mut().unwrap().connections[dir] = Some(to);
    rooms[to].as_mut().unwrap().connections[dir_opposite(dir)] = Some(from);
}

fn find_source(rooms: &mut [Option<RoomDefinition>], index: usize, scan: i32) -> bool {
    if rooms[index].as_ref().unwrap().is_source {
        return true;
    }
    rooms[index].as_mut().unwrap().scan_index = scan;
    for i in 0..6 {
        let connection = rooms[index].as_ref().unwrap().connections[i];
        let opening = rooms[index].as_ref().unwrap().has_opening[i];
        if let Some(next) = connection {
            if opening
                && rooms[next].as_ref().unwrap().scan_index != scan
                && find_source(rooms, next, scan)
            {
                return true;
            }
        }
    }
    false
}

/// `StructureOceanMonumentPieces.Piece` tree.
struct MonumentPiece {
    base: PieceBase,
    kind: MonumentKind,
}

enum MonumentKind {
    Building {
        rooms: Vec<RoomDefinition>,
        child_pieces: Vec<MonumentPiece>,
    },
    CoreRoom {
        room: usize,
    },
    DoubleX {
        room: usize,
    },
    DoubleXY {
        room: usize,
    },
    DoubleY {
        room: usize,
    },
    DoubleYZ {
        room: usize,
    },
    DoubleZ {
        room: usize,
    },
    Entry {
        room: usize,
    },
    Penthouse,
    Simple {
        room: usize,
        main_design: i32,
    },
    SimpleTop {
        room: usize,
    },
    Wing {
        main_design: i32,
    },
}

impl MonumentPiece {
    fn bbox(&self) -> &BoundingBox {
        self.base.bbox()
    }
}

fn generate_water_box<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    from: (i32, i32, i32),
    to: (i32, i32, i32),
    existing_only: bool,
) {
    let (x1, y1, z1) = from;
    let (x2, y2, z2) = to;
    for y in y1..=y2 {
        for x in x1..=x2 {
            for z in z1..=z2 {
                if !existing_only || base.block_at(world, clip, x, y, z).0 != AIR {
                    if base.y_with_offset(y) >= world.sea_level() {
                        base.set_block(world, clip, x, y, z, (AIR, 0));
                    } else {
                        base.set_block(world, clip, x, y, z, WATER_STATE);
                    }
                }
            }
        }
    }
}

fn generate_default_floor<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    x: i32,
    z: i32,
    opening_down: bool,
) {
    if opening_down {
        base.fill_with_blocks(world, clip, x, 0, z, x + 2, 0, z + 7, ROUGH, ROUGH, false);
        base.fill_with_blocks(
            world,
            clip,
            x + 5,
            0,
            z,
            x + 7,
            0,
            z + 7,
            ROUGH,
            ROUGH,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            x + 3,
            0,
            z,
            x + 4,
            0,
            z + 2,
            ROUGH,
            ROUGH,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            x + 3,
            0,
            z + 5,
            x + 4,
            0,
            z + 7,
            ROUGH,
            ROUGH,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            x + 3,
            0,
            z + 2,
            x + 4,
            0,
            z + 2,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            x + 3,
            0,
            z + 5,
            x + 4,
            0,
            z + 5,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            x + 2,
            0,
            z + 3,
            x + 2,
            0,
            z + 4,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            x + 5,
            0,
            z + 3,
            x + 5,
            0,
            z + 4,
            BRICKS,
            BRICKS,
            false,
        );
    } else {
        base.fill_with_blocks(world, clip, x, 0, z, x + 7, 0, z + 7, ROUGH, ROUGH, false);
    }
}

fn generate_box_on_fill_only<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    from: (i32, i32, i32),
    to: (i32, i32, i32),
    state: (u8, u8),
) {
    let (x1, y1, z1) = from;
    let (x2, y2, z2) = to;
    for y in y1..=y2 {
        for x in x1..=x2 {
            for z in z1..=z2 {
                if base.block_at(world, clip, x, y, z).0 == WATER {
                    base.set_block(world, clip, x, y, z, state);
                }
            }
        }
    }
}

fn does_chunk_intersect(
    base: &PieceBase,
    clip: &BoundingBox,
    x1: i32,
    z1: i32,
    x2: i32,
    z2: i32,
) -> bool {
    let ax = base.x_with_offset(x1, z1);
    let az = base.z_with_offset(x1, z1);
    let bx = base.x_with_offset(x2, z2);
    let bz = base.z_with_offset(x2, z2);
    clip.intersects_xz(ax.min(bx), az.min(bz), ax.max(bx), az.max(bz))
}

fn has(rooms: &[RoomDefinition], room: usize, dir: usize) -> bool {
    rooms[room].has_opening[dir]
}

fn conn(rooms: &[RoomDefinition], room: usize, dir: usize) -> usize {
    rooms[room].connections[dir].expect("room connection")
}

fn generate_double_x<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    rooms: &[RoomDefinition],
    room: usize,
) -> bool {
    let east = conn(rooms, room, DIR_EAST);
    let this_room = room;

    if rooms[room].index / 25 > 0 {
        generate_default_floor(base, world, clip, 8, 0, has(rooms, east, DIR_DOWN));
        generate_default_floor(base, world, clip, 0, 0, has(rooms, this_room, DIR_DOWN));
    }
    if rooms[this_room].connections[DIR_UP].is_none() {
        generate_box_on_fill_only(base, world, clip, (1, 4, 1), (7, 4, 6), ROUGH);
    }
    if rooms[east].connections[DIR_UP].is_none() {
        generate_box_on_fill_only(base, world, clip, (8, 4, 1), (14, 4, 6), ROUGH);
    }

    base.fill_with_blocks(world, clip, 0, 3, 0, 0, 3, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 15, 3, 0, 15, 3, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 3, 0, 15, 3, 0, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 3, 7, 14, 3, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 0, 2, 0, 0, 2, 7, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 15, 2, 0, 15, 2, 7, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 1, 2, 0, 15, 2, 0, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 1, 2, 7, 14, 2, 7, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 0, 1, 0, 0, 1, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 15, 1, 0, 15, 1, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 1, 0, 15, 1, 0, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 1, 7, 14, 1, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 1, 0, 10, 1, 4, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 6, 2, 0, 9, 2, 3, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 5, 3, 0, 10, 3, 4, BRICKS, BRICKS, false);
    base.set_block(world, clip, 6, 2, 3, LANTERN);
    base.set_block(world, clip, 9, 2, 3, LANTERN);

    if has(rooms, this_room, DIR_SOUTH) {
        generate_water_box(base, world, clip, (3, 1, 0), (4, 2, 0), false);
    }
    if has(rooms, this_room, DIR_NORTH) {
        generate_water_box(base, world, clip, (3, 1, 7), (4, 2, 7), false);
    }
    if has(rooms, this_room, DIR_WEST) {
        generate_water_box(base, world, clip, (0, 1, 3), (0, 2, 4), false);
    }
    if has(rooms, east, DIR_SOUTH) {
        generate_water_box(base, world, clip, (11, 1, 0), (12, 2, 0), false);
    }
    if has(rooms, east, DIR_NORTH) {
        generate_water_box(base, world, clip, (11, 1, 7), (12, 2, 7), false);
    }
    if has(rooms, east, DIR_EAST) {
        generate_water_box(base, world, clip, (15, 1, 3), (15, 2, 4), false);
    }
    true
}

fn generate_double_xy<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    rooms: &[RoomDefinition],
    room: usize,
) -> bool {
    let east = conn(rooms, room, DIR_EAST);
    let this_room = room;
    let this_up = conn(rooms, this_room, DIR_UP);
    let east_up = conn(rooms, east, DIR_UP);

    if rooms[room].index / 25 > 0 {
        generate_default_floor(base, world, clip, 8, 0, has(rooms, east, DIR_DOWN));
        generate_default_floor(base, world, clip, 0, 0, has(rooms, this_room, DIR_DOWN));
    }
    if rooms[this_up].connections[DIR_UP].is_none() {
        generate_box_on_fill_only(base, world, clip, (1, 8, 1), (7, 8, 6), ROUGH);
    }
    if rooms[east_up].connections[DIR_UP].is_none() {
        generate_box_on_fill_only(base, world, clip, (8, 8, 1), (14, 8, 6), ROUGH);
    }

    for i in 1..=7 {
        let state = if i == 2 || i == 6 { ROUGH } else { BRICKS };
        base.fill_with_blocks(world, clip, 0, i, 0, 0, i, 7, state, state, false);
        base.fill_with_blocks(world, clip, 15, i, 0, 15, i, 7, state, state, false);
        base.fill_with_blocks(world, clip, 1, i, 0, 15, i, 0, state, state, false);
        base.fill_with_blocks(world, clip, 1, i, 7, 14, i, 7, state, state, false);
    }

    base.fill_with_blocks(world, clip, 2, 1, 3, 2, 7, 4, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 3, 1, 2, 4, 7, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 3, 1, 5, 4, 7, 5, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 13, 1, 3, 13, 7, 4, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 11, 1, 2, 12, 7, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 11, 1, 5, 12, 7, 5, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 1, 3, 5, 3, 4, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 10, 1, 3, 10, 3, 4, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 7, 2, 10, 7, 5, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 5, 2, 5, 7, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 10, 5, 2, 10, 7, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 5, 5, 5, 7, 5, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 10, 5, 5, 10, 7, 5, BRICKS, BRICKS, false);
    base.set_block(world, clip, 6, 6, 2, BRICKS);
    base.set_block(world, clip, 9, 6, 2, BRICKS);
    base.set_block(world, clip, 6, 6, 5, BRICKS);
    base.set_block(world, clip, 9, 6, 5, BRICKS);
    base.fill_with_blocks(world, clip, 5, 4, 3, 6, 4, 4, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 9, 4, 3, 10, 4, 4, BRICKS, BRICKS, false);
    base.set_block(world, clip, 5, 4, 2, LANTERN);
    base.set_block(world, clip, 5, 4, 5, LANTERN);
    base.set_block(world, clip, 10, 4, 2, LANTERN);
    base.set_block(world, clip, 10, 4, 5, LANTERN);

    if has(rooms, this_room, DIR_SOUTH) {
        generate_water_box(base, world, clip, (3, 1, 0), (4, 2, 0), false);
    }
    if has(rooms, this_room, DIR_NORTH) {
        generate_water_box(base, world, clip, (3, 1, 7), (4, 2, 7), false);
    }
    if has(rooms, this_room, DIR_WEST) {
        generate_water_box(base, world, clip, (0, 1, 3), (0, 2, 4), false);
    }
    if has(rooms, east, DIR_SOUTH) {
        generate_water_box(base, world, clip, (11, 1, 0), (12, 2, 0), false);
    }
    if has(rooms, east, DIR_NORTH) {
        generate_water_box(base, world, clip, (11, 1, 7), (12, 2, 7), false);
    }
    if has(rooms, east, DIR_EAST) {
        generate_water_box(base, world, clip, (15, 1, 3), (15, 2, 4), false);
    }
    if has(rooms, this_up, DIR_SOUTH) {
        generate_water_box(base, world, clip, (3, 5, 0), (4, 6, 0), false);
    }
    if has(rooms, this_up, DIR_NORTH) {
        generate_water_box(base, world, clip, (3, 5, 7), (4, 6, 7), false);
    }
    if has(rooms, this_up, DIR_WEST) {
        generate_water_box(base, world, clip, (0, 5, 3), (0, 6, 4), false);
    }
    if has(rooms, east_up, DIR_SOUTH) {
        generate_water_box(base, world, clip, (11, 5, 0), (12, 6, 0), false);
    }
    if has(rooms, east_up, DIR_NORTH) {
        generate_water_box(base, world, clip, (11, 5, 7), (12, 6, 7), false);
    }
    if has(rooms, east_up, DIR_EAST) {
        generate_water_box(base, world, clip, (15, 5, 3), (15, 6, 4), false);
    }
    true
}

fn generate_double_y<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    rooms: &[RoomDefinition],
    room: usize,
) -> bool {
    if rooms[room].index / 25 > 0 {
        generate_default_floor(base, world, clip, 0, 0, has(rooms, room, DIR_DOWN));
    }
    let up = conn(rooms, room, DIR_UP);
    if rooms[up].connections[DIR_UP].is_none() {
        generate_box_on_fill_only(base, world, clip, (1, 8, 1), (6, 8, 6), ROUGH);
    }

    base.fill_with_blocks(world, clip, 0, 4, 0, 0, 4, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 7, 4, 0, 7, 4, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 4, 0, 6, 4, 0, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 4, 7, 6, 4, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 2, 4, 1, 2, 4, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 4, 2, 1, 4, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 4, 1, 5, 4, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 6, 4, 2, 6, 4, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 2, 4, 5, 2, 4, 6, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 4, 5, 1, 4, 5, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 4, 5, 5, 4, 6, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 6, 4, 5, 6, 4, 5, BRICKS, BRICKS, false);

    let mut room_definition = room;
    for i in [1, 5] {
        let mut j = 0;
        if has(rooms, room_definition, DIR_SOUTH) {
            base.fill_with_blocks(world, clip, 2, i, j, 2, i + 2, j, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 5, i, j, 5, i + 2, j, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 3, i + 2, j, 4, i + 2, j, BRICKS, BRICKS, false);
        } else {
            base.fill_with_blocks(world, clip, 0, i, j, 7, i + 2, j, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 0, i + 1, j, 7, i + 1, j, ROUGH, ROUGH, false);
        }
        j = 7;
        if has(rooms, room_definition, DIR_NORTH) {
            base.fill_with_blocks(world, clip, 2, i, j, 2, i + 2, j, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 5, i, j, 5, i + 2, j, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 3, i + 2, j, 4, i + 2, j, BRICKS, BRICKS, false);
        } else {
            base.fill_with_blocks(world, clip, 0, i, j, 7, i + 2, j, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 0, i + 1, j, 7, i + 1, j, ROUGH, ROUGH, false);
        }
        let mut k = 0;
        if has(rooms, room_definition, DIR_WEST) {
            base.fill_with_blocks(world, clip, k, i, 2, k, i + 2, 2, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, k, i, 5, k, i + 2, 5, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, k, i + 2, 3, k, i + 2, 4, BRICKS, BRICKS, false);
        } else {
            base.fill_with_blocks(world, clip, k, i, 0, k, i + 2, 7, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, k, i + 1, 0, k, i + 1, 7, ROUGH, ROUGH, false);
        }
        k = 7;
        if has(rooms, room_definition, DIR_EAST) {
            base.fill_with_blocks(world, clip, k, i, 2, k, i + 2, 2, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, k, i, 5, k, i + 2, 5, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, k, i + 2, 3, k, i + 2, 4, BRICKS, BRICKS, false);
        } else {
            base.fill_with_blocks(world, clip, k, i, 0, k, i + 2, 7, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, k, i + 1, 0, k, i + 1, 7, ROUGH, ROUGH, false);
        }
        room_definition = up;
    }
    true
}

fn generate_double_z<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    rooms: &[RoomDefinition],
    room: usize,
) -> bool {
    let north = conn(rooms, room, DIR_NORTH);
    let this_room = room;

    if rooms[room].index / 25 > 0 {
        generate_default_floor(base, world, clip, 0, 8, has(rooms, north, DIR_DOWN));
        generate_default_floor(base, world, clip, 0, 0, has(rooms, this_room, DIR_DOWN));
    }
    if rooms[this_room].connections[DIR_UP].is_none() {
        generate_box_on_fill_only(base, world, clip, (1, 4, 1), (6, 4, 7), ROUGH);
    }
    if rooms[north].connections[DIR_UP].is_none() {
        generate_box_on_fill_only(base, world, clip, (1, 4, 8), (6, 4, 14), ROUGH);
    }

    base.fill_with_blocks(world, clip, 0, 3, 0, 0, 3, 15, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 7, 3, 0, 7, 3, 15, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 3, 0, 7, 3, 0, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 3, 15, 6, 3, 15, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 0, 2, 0, 0, 2, 15, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 7, 2, 0, 7, 2, 15, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 1, 2, 0, 7, 2, 0, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 1, 2, 15, 6, 2, 15, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 0, 1, 0, 0, 1, 15, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 7, 1, 0, 7, 1, 15, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 1, 0, 7, 1, 0, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 1, 15, 6, 1, 15, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 1, 1, 1, 1, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 6, 1, 1, 6, 1, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 3, 1, 1, 3, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 6, 3, 1, 6, 3, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 1, 13, 1, 1, 14, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 6, 1, 13, 6, 1, 14, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 3, 13, 1, 3, 14, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 6, 3, 13, 6, 3, 14, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 2, 1, 6, 2, 3, 6, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 1, 6, 5, 3, 6, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 2, 1, 9, 2, 3, 9, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 1, 9, 5, 3, 9, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 3, 2, 6, 4, 2, 6, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 3, 2, 9, 4, 2, 9, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 2, 2, 7, 2, 2, 8, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 2, 7, 5, 2, 8, BRICKS, BRICKS, false);
    base.set_block(world, clip, 2, 2, 5, LANTERN);
    base.set_block(world, clip, 5, 2, 5, LANTERN);
    base.set_block(world, clip, 2, 2, 10, LANTERN);
    base.set_block(world, clip, 5, 2, 10, LANTERN);
    base.set_block(world, clip, 2, 3, 5, BRICKS);
    base.set_block(world, clip, 5, 3, 5, BRICKS);
    base.set_block(world, clip, 2, 3, 10, BRICKS);
    base.set_block(world, clip, 5, 3, 10, BRICKS);

    if has(rooms, this_room, DIR_SOUTH) {
        generate_water_box(base, world, clip, (3, 1, 0), (4, 2, 0), false);
    }
    if has(rooms, this_room, DIR_EAST) {
        generate_water_box(base, world, clip, (7, 1, 3), (7, 2, 4), false);
    }
    if has(rooms, this_room, DIR_WEST) {
        generate_water_box(base, world, clip, (0, 1, 3), (0, 2, 4), false);
    }
    if has(rooms, north, DIR_NORTH) {
        generate_water_box(base, world, clip, (3, 1, 15), (4, 2, 15), false);
    }
    if has(rooms, north, DIR_WEST) {
        generate_water_box(base, world, clip, (0, 1, 11), (0, 2, 12), false);
    }
    if has(rooms, north, DIR_EAST) {
        generate_water_box(base, world, clip, (7, 1, 11), (7, 2, 12), false);
    }
    true
}

fn generate_double_yz<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    rooms: &[RoomDefinition],
    room: usize,
) -> bool {
    let north = conn(rooms, room, DIR_NORTH);
    let this_room = room;
    let north_up = conn(rooms, north, DIR_UP);
    let this_up = conn(rooms, this_room, DIR_UP);

    if rooms[room].index / 25 > 0 {
        generate_default_floor(base, world, clip, 0, 8, has(rooms, north, DIR_DOWN));
        generate_default_floor(base, world, clip, 0, 0, has(rooms, this_room, DIR_DOWN));
    }
    if rooms[this_up].connections[DIR_UP].is_none() {
        generate_box_on_fill_only(base, world, clip, (1, 8, 1), (6, 8, 7), ROUGH);
    }
    if rooms[north_up].connections[DIR_UP].is_none() {
        generate_box_on_fill_only(base, world, clip, (1, 8, 8), (6, 8, 14), ROUGH);
    }

    for i in 1..=7 {
        let state = if i == 2 || i == 6 { ROUGH } else { BRICKS };
        base.fill_with_blocks(world, clip, 0, i, 0, 0, i, 15, state, state, false);
        base.fill_with_blocks(world, clip, 7, i, 0, 7, i, 15, state, state, false);
        base.fill_with_blocks(world, clip, 1, i, 0, 6, i, 0, state, state, false);
        base.fill_with_blocks(world, clip, 1, i, 15, 6, i, 15, state, state, false);
    }
    for j in 1..=7 {
        let state = if j == 2 || j == 6 { LANTERN } else { DARK };
        base.fill_with_blocks(world, clip, 3, j, 7, 4, j, 8, state, state, false);
    }

    if has(rooms, this_room, DIR_SOUTH) {
        generate_water_box(base, world, clip, (3, 1, 0), (4, 2, 0), false);
    }
    if has(rooms, this_room, DIR_EAST) {
        generate_water_box(base, world, clip, (7, 1, 3), (7, 2, 4), false);
    }
    if has(rooms, this_room, DIR_WEST) {
        generate_water_box(base, world, clip, (0, 1, 3), (0, 2, 4), false);
    }
    if has(rooms, north, DIR_NORTH) {
        generate_water_box(base, world, clip, (3, 1, 15), (4, 2, 15), false);
    }
    if has(rooms, north, DIR_WEST) {
        generate_water_box(base, world, clip, (0, 1, 11), (0, 2, 12), false);
    }
    if has(rooms, north, DIR_EAST) {
        generate_water_box(base, world, clip, (7, 1, 11), (7, 2, 12), false);
    }
    if has(rooms, this_up, DIR_SOUTH) {
        generate_water_box(base, world, clip, (3, 5, 0), (4, 6, 0), false);
    }
    if has(rooms, this_up, DIR_EAST) {
        generate_water_box(base, world, clip, (7, 5, 3), (7, 6, 4), false);
        base.fill_with_blocks(world, clip, 5, 4, 2, 6, 4, 5, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 6, 1, 2, 6, 3, 2, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 6, 1, 5, 6, 3, 5, BRICKS, BRICKS, false);
    }
    if has(rooms, this_up, DIR_WEST) {
        generate_water_box(base, world, clip, (0, 5, 3), (0, 6, 4), false);
        base.fill_with_blocks(world, clip, 1, 4, 2, 2, 4, 5, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 1, 1, 2, 1, 3, 2, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 1, 1, 5, 1, 3, 5, BRICKS, BRICKS, false);
    }
    if has(rooms, north_up, DIR_NORTH) {
        generate_water_box(base, world, clip, (3, 5, 15), (4, 6, 15), false);
    }
    if has(rooms, north_up, DIR_WEST) {
        generate_water_box(base, world, clip, (0, 5, 11), (0, 6, 12), false);
        base.fill_with_blocks(world, clip, 1, 4, 10, 2, 4, 13, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 1, 1, 10, 1, 3, 10, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 1, 1, 13, 1, 3, 13, BRICKS, BRICKS, false);
    }
    if has(rooms, north_up, DIR_EAST) {
        generate_water_box(base, world, clip, (7, 5, 11), (7, 6, 12), false);
        base.fill_with_blocks(world, clip, 5, 4, 10, 6, 4, 13, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 6, 1, 10, 6, 3, 10, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 6, 1, 13, 6, 3, 13, BRICKS, BRICKS, false);
    }
    true
}

fn generate_entry<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    rooms: &[RoomDefinition],
    room: usize,
) -> bool {
    base.fill_with_blocks(world, clip, 0, 3, 0, 2, 3, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 3, 0, 7, 3, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 0, 2, 0, 1, 2, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 6, 2, 0, 7, 2, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 0, 1, 0, 0, 1, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 7, 1, 0, 7, 1, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 0, 1, 7, 7, 3, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 1, 0, 2, 3, 0, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 1, 0, 6, 3, 0, BRICKS, BRICKS, false);

    if has(rooms, room, DIR_NORTH) {
        generate_water_box(base, world, clip, (3, 1, 7), (4, 2, 7), false);
    }
    if has(rooms, room, DIR_WEST) {
        generate_water_box(base, world, clip, (0, 1, 3), (1, 2, 4), false);
    }
    if has(rooms, room, DIR_EAST) {
        generate_water_box(base, world, clip, (6, 1, 3), (7, 2, 4), false);
    }
    true
}

fn generate_core_room<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    _rooms: &[RoomDefinition],
    _room: usize,
) -> bool {
    generate_box_on_fill_only(base, world, clip, (1, 8, 0), (14, 8, 14), ROUGH);
    let mut state = BRICKS;
    base.fill_with_blocks(world, clip, 0, 7, 0, 0, 7, 15, state, state, false);
    base.fill_with_blocks(world, clip, 15, 7, 0, 15, 7, 15, state, state, false);
    base.fill_with_blocks(world, clip, 1, 7, 0, 15, 7, 0, state, state, false);
    base.fill_with_blocks(world, clip, 1, 7, 15, 14, 7, 15, state, state, false);

    for k in 1..=6 {
        state = if k == 2 || k == 6 { ROUGH } else { BRICKS };
        for j in [0, 15] {
            base.fill_with_blocks(world, clip, j, k, 0, j, k, 1, state, state, false);
            base.fill_with_blocks(world, clip, j, k, 6, j, k, 9, state, state, false);
            base.fill_with_blocks(world, clip, j, k, 14, j, k, 15, state, state, false);
        }
        base.fill_with_blocks(world, clip, 1, k, 0, 1, k, 0, state, state, false);
        base.fill_with_blocks(world, clip, 6, k, 0, 9, k, 0, state, state, false);
        base.fill_with_blocks(world, clip, 14, k, 0, 14, k, 0, state, state, false);
        base.fill_with_blocks(world, clip, 1, k, 15, 14, k, 15, state, state, false);
    }

    base.fill_with_blocks(world, clip, 6, 3, 6, 9, 6, 9, DARK, DARK, false);
    base.fill_with_blocks(
        world,
        clip,
        7,
        4,
        7,
        8,
        5,
        8,
        (GOLD_BLOCK, 0),
        (GOLD_BLOCK, 0),
        false,
    );
    for l in [3, 6] {
        for i1 in [6, 9] {
            base.set_block(world, clip, i1, l, 6, LANTERN);
            base.set_block(world, clip, i1, l, 9, LANTERN);
        }
    }
    base.fill_with_blocks(world, clip, 5, 1, 6, 5, 2, 6, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 1, 9, 5, 2, 9, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 10, 1, 6, 10, 2, 6, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 10, 1, 9, 10, 2, 9, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 6, 1, 5, 6, 2, 5, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 9, 1, 5, 9, 2, 5, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 6, 1, 10, 6, 2, 10, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 9, 1, 10, 9, 2, 10, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 2, 5, 5, 6, 5, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 2, 10, 5, 6, 10, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 10, 2, 5, 10, 6, 5, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 10, 2, 10, 10, 6, 10, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 7, 1, 5, 7, 6, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 10, 7, 1, 10, 7, 6, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 5, 7, 9, 5, 7, 14, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 10, 7, 9, 10, 7, 14, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 7, 5, 6, 7, 5, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 7, 10, 6, 7, 10, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 9, 7, 5, 14, 7, 5, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 9, 7, 10, 14, 7, 10, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 2, 1, 2, 2, 1, 3, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 3, 1, 2, 3, 1, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 13, 1, 2, 13, 1, 3, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 12, 1, 2, 12, 1, 2, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 2, 1, 12, 2, 1, 13, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 3, 1, 13, 3, 1, 13, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 13, 1, 12, 13, 1, 13, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 12, 1, 13, 12, 1, 13, BRICKS, BRICKS, false);
    true
}

fn generate_simple<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    rooms: &[RoomDefinition],
    room: usize,
    main_design: i32,
) -> bool {
    if rooms[room].index / 25 > 0 {
        generate_default_floor(base, world, clip, 0, 0, has(rooms, room, DIR_DOWN));
    }
    if rooms[room].connections[DIR_UP].is_none() {
        generate_box_on_fill_only(base, world, clip, (1, 4, 1), (6, 4, 6), ROUGH);
    }

    let seed = base.piece_seed();
    let flag = main_design != 0
        && hash_float(seed, 0, 1, 0) < 0.5
        && !has(rooms, room, DIR_DOWN)
        && !has(rooms, room, DIR_UP)
        && rooms[room].count_openings() > 1;

    if main_design == 0 {
        base.fill_with_blocks(world, clip, 0, 1, 0, 2, 1, 2, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 0, 3, 0, 2, 3, 2, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 0, 2, 0, 0, 2, 2, ROUGH, ROUGH, false);
        base.fill_with_blocks(world, clip, 1, 2, 0, 2, 2, 0, ROUGH, ROUGH, false);
        base.set_block(world, clip, 1, 2, 1, LANTERN);
        base.fill_with_blocks(world, clip, 5, 1, 0, 7, 1, 2, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 5, 3, 0, 7, 3, 2, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 7, 2, 0, 7, 2, 2, ROUGH, ROUGH, false);
        base.fill_with_blocks(world, clip, 5, 2, 0, 6, 2, 0, ROUGH, ROUGH, false);
        base.set_block(world, clip, 6, 2, 1, LANTERN);
        base.fill_with_blocks(world, clip, 0, 1, 5, 2, 1, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 0, 3, 5, 2, 3, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 0, 2, 5, 0, 2, 7, ROUGH, ROUGH, false);
        base.fill_with_blocks(world, clip, 1, 2, 7, 2, 2, 7, ROUGH, ROUGH, false);
        base.set_block(world, clip, 1, 2, 6, LANTERN);
        base.fill_with_blocks(world, clip, 5, 1, 5, 7, 1, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 5, 3, 5, 7, 3, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 7, 2, 5, 7, 2, 7, ROUGH, ROUGH, false);
        base.fill_with_blocks(world, clip, 5, 2, 7, 6, 2, 7, ROUGH, ROUGH, false);
        base.set_block(world, clip, 6, 2, 6, LANTERN);

        if has(rooms, room, DIR_SOUTH) {
            base.fill_with_blocks(world, clip, 3, 3, 0, 4, 3, 0, BRICKS, BRICKS, false);
        } else {
            base.fill_with_blocks(world, clip, 3, 3, 0, 4, 3, 1, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 3, 2, 0, 4, 2, 0, ROUGH, ROUGH, false);
            base.fill_with_blocks(world, clip, 3, 1, 0, 4, 1, 1, BRICKS, BRICKS, false);
        }
        if has(rooms, room, DIR_NORTH) {
            base.fill_with_blocks(world, clip, 3, 3, 7, 4, 3, 7, BRICKS, BRICKS, false);
        } else {
            base.fill_with_blocks(world, clip, 3, 3, 6, 4, 3, 7, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 3, 2, 7, 4, 2, 7, ROUGH, ROUGH, false);
            base.fill_with_blocks(world, clip, 3, 1, 6, 4, 1, 7, BRICKS, BRICKS, false);
        }
        if has(rooms, room, DIR_WEST) {
            base.fill_with_blocks(world, clip, 0, 3, 3, 0, 3, 4, BRICKS, BRICKS, false);
        } else {
            base.fill_with_blocks(world, clip, 0, 3, 3, 1, 3, 4, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 0, 2, 3, 0, 2, 4, ROUGH, ROUGH, false);
            base.fill_with_blocks(world, clip, 0, 1, 3, 1, 1, 4, BRICKS, BRICKS, false);
        }
        if has(rooms, room, DIR_EAST) {
            base.fill_with_blocks(world, clip, 7, 3, 3, 7, 3, 4, BRICKS, BRICKS, false);
        } else {
            base.fill_with_blocks(world, clip, 6, 3, 3, 7, 3, 4, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 7, 2, 3, 7, 2, 4, ROUGH, ROUGH, false);
            base.fill_with_blocks(world, clip, 6, 1, 3, 7, 1, 4, BRICKS, BRICKS, false);
        }
    } else if main_design == 1 {
        base.fill_with_blocks(world, clip, 2, 1, 2, 2, 3, 2, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 2, 1, 5, 2, 3, 5, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 5, 1, 5, 5, 3, 5, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 5, 1, 2, 5, 3, 2, BRICKS, BRICKS, false);
        base.set_block(world, clip, 2, 2, 2, LANTERN);
        base.set_block(world, clip, 2, 2, 5, LANTERN);
        base.set_block(world, clip, 5, 2, 5, LANTERN);
        base.set_block(world, clip, 5, 2, 2, LANTERN);
        base.fill_with_blocks(world, clip, 0, 1, 0, 1, 3, 0, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 0, 1, 1, 0, 3, 1, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 0, 1, 7, 1, 3, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 0, 1, 6, 0, 3, 6, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 6, 1, 7, 7, 3, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 7, 1, 6, 7, 3, 6, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 6, 1, 0, 7, 3, 0, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 7, 1, 1, 7, 3, 1, BRICKS, BRICKS, false);
        base.set_block(world, clip, 1, 2, 0, ROUGH);
        base.set_block(world, clip, 0, 2, 1, ROUGH);
        base.set_block(world, clip, 1, 2, 7, ROUGH);
        base.set_block(world, clip, 0, 2, 6, ROUGH);
        base.set_block(world, clip, 6, 2, 7, ROUGH);
        base.set_block(world, clip, 7, 2, 6, ROUGH);
        base.set_block(world, clip, 6, 2, 0, ROUGH);
        base.set_block(world, clip, 7, 2, 1, ROUGH);

        if !has(rooms, room, DIR_SOUTH) {
            base.fill_with_blocks(world, clip, 1, 3, 0, 6, 3, 0, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 1, 2, 0, 6, 2, 0, ROUGH, ROUGH, false);
            base.fill_with_blocks(world, clip, 1, 1, 0, 6, 1, 0, BRICKS, BRICKS, false);
        }
        if !has(rooms, room, DIR_NORTH) {
            base.fill_with_blocks(world, clip, 1, 3, 7, 6, 3, 7, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 1, 2, 7, 6, 2, 7, ROUGH, ROUGH, false);
            base.fill_with_blocks(world, clip, 1, 1, 7, 6, 1, 7, BRICKS, BRICKS, false);
        }
        if !has(rooms, room, DIR_WEST) {
            base.fill_with_blocks(world, clip, 0, 3, 1, 0, 3, 6, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 0, 2, 1, 0, 2, 6, ROUGH, ROUGH, false);
            base.fill_with_blocks(world, clip, 0, 1, 1, 0, 1, 6, BRICKS, BRICKS, false);
        }
        if !has(rooms, room, DIR_EAST) {
            base.fill_with_blocks(world, clip, 7, 3, 1, 7, 3, 6, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, 7, 2, 1, 7, 2, 6, ROUGH, ROUGH, false);
            base.fill_with_blocks(world, clip, 7, 1, 1, 7, 1, 6, BRICKS, BRICKS, false);
        }
    } else {
        base.fill_with_blocks(world, clip, 0, 1, 0, 0, 1, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 7, 1, 0, 7, 1, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 1, 1, 0, 6, 1, 0, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 1, 1, 7, 6, 1, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 0, 2, 0, 0, 2, 7, DARK, DARK, false);
        base.fill_with_blocks(world, clip, 7, 2, 0, 7, 2, 7, DARK, DARK, false);
        base.fill_with_blocks(world, clip, 1, 2, 0, 6, 2, 0, DARK, DARK, false);
        base.fill_with_blocks(world, clip, 1, 2, 7, 6, 2, 7, DARK, DARK, false);
        base.fill_with_blocks(world, clip, 0, 3, 0, 0, 3, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 7, 3, 0, 7, 3, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 1, 3, 0, 6, 3, 0, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 1, 3, 7, 6, 3, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 0, 1, 3, 0, 2, 4, DARK, DARK, false);
        base.fill_with_blocks(world, clip, 7, 1, 3, 7, 2, 4, DARK, DARK, false);
        base.fill_with_blocks(world, clip, 3, 1, 0, 4, 2, 0, DARK, DARK, false);
        base.fill_with_blocks(world, clip, 3, 1, 7, 4, 2, 7, DARK, DARK, false);
        if has(rooms, room, DIR_SOUTH) {
            generate_water_box(base, world, clip, (3, 1, 0), (4, 2, 0), false);
        }
        if has(rooms, room, DIR_NORTH) {
            generate_water_box(base, world, clip, (3, 1, 7), (4, 2, 7), false);
        }
        if has(rooms, room, DIR_WEST) {
            generate_water_box(base, world, clip, (0, 1, 3), (0, 2, 4), false);
        }
        if has(rooms, room, DIR_EAST) {
            generate_water_box(base, world, clip, (7, 1, 3), (7, 2, 4), false);
        }
    }

    if flag {
        base.fill_with_blocks(world, clip, 3, 1, 3, 4, 1, 4, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 3, 2, 3, 4, 2, 4, ROUGH, ROUGH, false);
        base.fill_with_blocks(world, clip, 3, 3, 3, 4, 3, 4, BRICKS, BRICKS, false);
    }
    true
}

fn generate_simple_top<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    rooms: &[RoomDefinition],
    room: usize,
) -> bool {
    if rooms[room].index / 25 > 0 {
        generate_default_floor(base, world, clip, 0, 0, has(rooms, room, DIR_DOWN));
    }
    if rooms[room].connections[DIR_UP].is_none() {
        generate_box_on_fill_only(base, world, clip, (1, 4, 1), (6, 4, 6), ROUGH);
    }

    let seed = base.piece_seed();
    for i in 1..=6 {
        for j in 1..=6 {
            let roll = hash_float(seed, i, 0, j);
            if (roll * 3.0) as i32 != 0 {
                let k = 2 + if (hash_float(seed, i, 1, j) * 4.0) as i32 == 0 {
                    0
                } else {
                    1
                };
                base.fill_with_blocks(
                    world,
                    clip,
                    i,
                    k,
                    j,
                    i,
                    3,
                    j,
                    (SPONGE, 1),
                    (SPONGE, 1),
                    false,
                );
            }
        }
    }

    base.fill_with_blocks(world, clip, 0, 1, 0, 0, 1, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 7, 1, 0, 7, 1, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 1, 0, 6, 1, 0, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 1, 7, 6, 1, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 0, 2, 0, 0, 2, 7, DARK, DARK, false);
    base.fill_with_blocks(world, clip, 7, 2, 0, 7, 2, 7, DARK, DARK, false);
    base.fill_with_blocks(world, clip, 1, 2, 0, 6, 2, 0, DARK, DARK, false);
    base.fill_with_blocks(world, clip, 1, 2, 7, 6, 2, 7, DARK, DARK, false);
    base.fill_with_blocks(world, clip, 0, 3, 0, 0, 3, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 7, 3, 0, 7, 3, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 3, 0, 6, 3, 0, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 3, 7, 6, 3, 7, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 0, 1, 3, 0, 2, 4, DARK, DARK, false);
    base.fill_with_blocks(world, clip, 7, 1, 3, 7, 2, 4, DARK, DARK, false);
    base.fill_with_blocks(world, clip, 3, 1, 0, 4, 2, 0, DARK, DARK, false);
    base.fill_with_blocks(world, clip, 3, 1, 7, 4, 2, 7, DARK, DARK, false);

    if has(rooms, room, DIR_SOUTH) {
        generate_water_box(base, world, clip, (3, 1, 0), (4, 2, 0), false);
    }
    true
}

fn generate_penthouse<W: GenWorld>(base: &PieceBase, world: &mut W, clip: &BoundingBox) -> bool {
    base.fill_with_blocks(world, clip, 2, -1, 2, 11, -1, 11, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 0, -1, 0, 1, -1, 11, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 12, -1, 0, 13, -1, 11, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 2, -1, 0, 11, -1, 1, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 2, -1, 12, 11, -1, 13, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 0, 0, 0, 0, 0, 13, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 13, 0, 0, 13, 0, 13, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 0, 0, 12, 0, 0, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 1, 0, 13, 12, 0, 13, BRICKS, BRICKS, false);
    for i in (2..=11).step_by(3) {
        base.set_block(world, clip, 0, 0, i, LANTERN);
        base.set_block(world, clip, 13, 0, i, LANTERN);
        base.set_block(world, clip, i, 0, 0, LANTERN);
    }
    base.fill_with_blocks(world, clip, 2, 0, 3, 4, 0, 9, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 9, 0, 3, 11, 0, 9, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 4, 0, 9, 9, 0, 11, BRICKS, BRICKS, false);
    base.set_block(world, clip, 5, 0, 8, BRICKS);
    base.set_block(world, clip, 8, 0, 8, BRICKS);
    base.set_block(world, clip, 10, 0, 10, BRICKS);
    base.set_block(world, clip, 3, 0, 10, BRICKS);
    base.fill_with_blocks(world, clip, 3, 0, 3, 3, 0, 7, DARK, DARK, false);
    base.fill_with_blocks(world, clip, 10, 0, 3, 10, 0, 7, DARK, DARK, false);
    base.fill_with_blocks(world, clip, 6, 0, 10, 7, 0, 10, DARK, DARK, false);
    let mut l = 3;
    for _ in 0..2 {
        for k in (2..=8).step_by(3) {
            base.fill_with_blocks(world, clip, l, 0, k, l, 2, k, BRICKS, BRICKS, false);
        }
        l = 10;
    }
    base.fill_with_blocks(world, clip, 5, 0, 10, 5, 2, 10, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 8, 0, 10, 8, 2, 10, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 6, -1, 7, 7, -1, 8, DARK, DARK, false);
    generate_water_box(base, world, clip, (6, -1, 3), (7, -1, 4), false);
    true
}

fn generate_wing_room<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    main_design: i32,
) -> bool {
    if main_design == 0 {
        for i in 0..4 {
            base.fill_with_blocks(
                world,
                clip,
                10 - i,
                3 - i,
                20 - i,
                12 + i,
                3 - i,
                20,
                BRICKS,
                BRICKS,
                false,
            );
        }
        base.fill_with_blocks(world, clip, 7, 0, 6, 15, 0, 16, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 6, 0, 6, 6, 3, 20, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 16, 0, 6, 16, 3, 20, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 7, 1, 7, 7, 1, 20, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 15, 1, 7, 15, 1, 20, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 7, 1, 6, 9, 3, 6, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 13, 1, 6, 15, 3, 6, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 8, 1, 7, 9, 1, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 13, 1, 7, 14, 1, 7, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 9, 0, 5, 13, 0, 5, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 10, 0, 7, 12, 0, 7, DARK, DARK, false);
        base.fill_with_blocks(world, clip, 8, 0, 10, 8, 0, 12, DARK, DARK, false);
        base.fill_with_blocks(world, clip, 14, 0, 10, 14, 0, 12, DARK, DARK, false);
        let mut i1 = 18;
        while i1 >= 7 {
            base.set_block(world, clip, 6, 3, i1, LANTERN);
            base.set_block(world, clip, 16, 3, i1, LANTERN);
            i1 -= 3;
        }
        base.set_block(world, clip, 10, 0, 10, LANTERN);
        base.set_block(world, clip, 12, 0, 10, LANTERN);
        base.set_block(world, clip, 10, 0, 12, LANTERN);
        base.set_block(world, clip, 12, 0, 12, LANTERN);
        base.set_block(world, clip, 8, 3, 6, LANTERN);
        base.set_block(world, clip, 14, 3, 6, LANTERN);
        base.set_block(world, clip, 4, 2, 4, BRICKS);
        base.set_block(world, clip, 4, 1, 4, LANTERN);
        base.set_block(world, clip, 4, 0, 4, BRICKS);
        base.set_block(world, clip, 18, 2, 4, BRICKS);
        base.set_block(world, clip, 18, 1, 4, LANTERN);
        base.set_block(world, clip, 18, 0, 4, BRICKS);
        base.set_block(world, clip, 4, 2, 18, BRICKS);
        base.set_block(world, clip, 4, 1, 18, LANTERN);
        base.set_block(world, clip, 4, 0, 18, BRICKS);
        base.set_block(world, clip, 18, 2, 18, BRICKS);
        base.set_block(world, clip, 18, 1, 18, LANTERN);
        base.set_block(world, clip, 18, 0, 18, BRICKS);
        base.set_block(world, clip, 9, 7, 20, BRICKS);
        base.set_block(world, clip, 13, 7, 20, BRICKS);
        base.fill_with_blocks(world, clip, 6, 0, 21, 7, 4, 21, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 15, 0, 21, 16, 4, 21, BRICKS, BRICKS, false);
    } else if main_design == 1 {
        base.fill_with_blocks(world, clip, 9, 3, 18, 13, 3, 20, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 9, 0, 18, 9, 2, 18, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 13, 0, 18, 13, 2, 18, BRICKS, BRICKS, false);
        let mut j1 = 9;
        for _ in 0..2 {
            base.set_block(world, clip, j1, 6, 20, BRICKS);
            base.set_block(world, clip, j1, 5, 20, LANTERN);
            base.set_block(world, clip, j1, 4, 20, BRICKS);
            j1 = 13;
        }
        base.fill_with_blocks(world, clip, 7, 3, 7, 15, 3, 14, BRICKS, BRICKS, false);
        let mut j1 = 10;
        for _ in 0..2 {
            base.fill_with_blocks(world, clip, j1, 0, 10, j1, 6, 10, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, j1, 0, 12, j1, 6, 12, BRICKS, BRICKS, false);
            base.set_block(world, clip, j1, 0, 10, LANTERN);
            base.set_block(world, clip, j1, 0, 12, LANTERN);
            base.set_block(world, clip, j1, 4, 10, LANTERN);
            base.set_block(world, clip, j1, 4, 12, LANTERN);
            j1 = 12;
        }
        let mut j1 = 8;
        for _ in 0..2 {
            base.fill_with_blocks(world, clip, j1, 0, 7, j1, 2, 7, BRICKS, BRICKS, false);
            base.fill_with_blocks(world, clip, j1, 0, 14, j1, 2, 14, BRICKS, BRICKS, false);
            j1 = 14;
        }
        base.fill_with_blocks(world, clip, 8, 3, 8, 8, 3, 13, DARK, DARK, false);
        base.fill_with_blocks(world, clip, 14, 3, 8, 14, 3, 13, DARK, DARK, false);
    }
    true
}

fn piece_seed_local(bbox: &BoundingBox, structure_seed: u64) -> u64 {
    structure_seed
        ^ (bbox.min_x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (bbox.min_y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (bbox.min_z as u64).wrapping_mul(0x1656_67B1_9E37_79F9)
        ^ (bbox.max_x as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
        ^ (bbox.max_y as u64).wrapping_mul(0xA24B_AED4_963E_E407)
        ^ (bbox.max_z as u64).wrapping_mul(0x9FB2_1C65_1E98_DF25)
}

fn room_piece(
    facing: Facing,
    room: usize,
    rooms: &[RoomDefinition],
    size: (i32, i32, i32),
    kind: MonumentKind,
    structure_seed: u64,
) -> MonumentPiece {
    let (size_x, size_y, size_z) = size;
    let j = rooms[room].index % 5;
    let k = rooms[room].index / 5 % 5;
    let l = rooms[room].index / 25;
    let mut bbox = if !matches!(facing, Facing::North | Facing::South) {
        BoundingBox::new(0, 0, 0, size_z * 8 - 1, size_y * 4 - 1, size_x * 8 - 1)
    } else {
        BoundingBox::new(0, 0, 0, size_x * 8 - 1, size_y * 4 - 1, size_z * 8 - 1)
    };
    match facing {
        Facing::North => bbox.offset(j * 8, l * 4, -(k + size_z) * 8 + 1),
        Facing::South => bbox.offset(j * 8, l * 4, k * 8),
        Facing::West => bbox.offset(-(k + size_z) * 8 + 1, l * 4, j * 8),
        Facing::East => bbox.offset(k * 8, l * 4, j * 8),
    }
    let seed = piece_seed_local(&bbox, structure_seed);
    MonumentPiece {
        base: PieceBase::from_bbox(Some(facing), bbox, seed),
        kind,
    }
}

/// First room helper that fits, matching the vanilla helper order.
#[allow(clippy::type_complexity)]
fn fit_room(
    rooms: &mut [RoomDefinition],
    room: usize,
    rand: &mut JavaRandom,
) -> Option<(MonumentKind, usize, i32, i32, i32)> {
    // XYDoubleRoomFitHelper
    if rooms[room].has_opening[DIR_EAST]
        && !rooms[rooms[room].connections[DIR_EAST].unwrap()].claimed
        && rooms[room].has_opening[DIR_UP]
        && !rooms[rooms[room].connections[DIR_UP].unwrap()].claimed
    {
        let east = rooms[room].connections[DIR_EAST].unwrap();
        let up = rooms[room].connections[DIR_UP].unwrap();
        if rooms[east].has_opening[DIR_UP]
            && !rooms[rooms[east].connections[DIR_UP].unwrap()].claimed
        {
            let east_up = rooms[east].connections[DIR_UP].unwrap();
            rooms[room].claimed = true;
            rooms[east].claimed = true;
            rooms[up].claimed = true;
            rooms[east_up].claimed = true;
            return Some((MonumentKind::DoubleXY { room }, room, 2, 2, 1));
        }
    }
    // YZDoubleRoomFitHelper
    if rooms[room].has_opening[DIR_NORTH]
        && !rooms[rooms[room].connections[DIR_NORTH].unwrap()].claimed
        && rooms[room].has_opening[DIR_UP]
        && !rooms[rooms[room].connections[DIR_UP].unwrap()].claimed
    {
        let north = rooms[room].connections[DIR_NORTH].unwrap();
        let up = rooms[room].connections[DIR_UP].unwrap();
        if rooms[north].has_opening[DIR_UP]
            && !rooms[rooms[north].connections[DIR_UP].unwrap()].claimed
        {
            let north_up = rooms[north].connections[DIR_UP].unwrap();
            rooms[room].claimed = true;
            rooms[north].claimed = true;
            rooms[up].claimed = true;
            rooms[north_up].claimed = true;
            return Some((MonumentKind::DoubleYZ { room }, room, 1, 2, 2));
        }
    }
    // ZDoubleRoomFitHelper
    if rooms[room].has_opening[DIR_NORTH]
        && !rooms[rooms[room].connections[DIR_NORTH].unwrap()].claimed
    {
        let mut target = room;
        if !rooms[room].has_opening[DIR_NORTH]
            || rooms[rooms[room].connections[DIR_NORTH].unwrap()].claimed
        {
            target = rooms[room].connections[DIR_SOUTH].unwrap();
        }
        rooms[target].claimed = true;
        let north = rooms[target].connections[DIR_NORTH].unwrap();
        rooms[north].claimed = true;
        return Some((MonumentKind::DoubleZ { room: target }, target, 1, 1, 2));
    }
    // XDoubleRoomFitHelper
    if rooms[room].has_opening[DIR_EAST]
        && !rooms[rooms[room].connections[DIR_EAST].unwrap()].claimed
    {
        let east = rooms[room].connections[DIR_EAST].unwrap();
        rooms[room].claimed = true;
        rooms[east].claimed = true;
        return Some((MonumentKind::DoubleX { room }, room, 2, 1, 1));
    }
    // YDoubleRoomFitHelper
    if rooms[room].has_opening[DIR_UP] && !rooms[rooms[room].connections[DIR_UP].unwrap()].claimed {
        let up = rooms[room].connections[DIR_UP].unwrap();
        rooms[room].claimed = true;
        rooms[up].claimed = true;
        return Some((MonumentKind::DoubleY { room }, room, 1, 2, 1));
    }
    // FitSimpleRoomTopHelper
    if !rooms[room].has_opening[DIR_WEST]
        && !rooms[room].has_opening[DIR_EAST]
        && !rooms[room].has_opening[DIR_NORTH]
        && !rooms[room].has_opening[DIR_SOUTH]
        && !rooms[room].has_opening[DIR_UP]
    {
        rooms[room].claimed = true;
        return Some((MonumentKind::SimpleTop { room }, room, 1, 1, 1));
    }
    // FitSimpleRoomHelper
    rooms[room].claimed = true;
    let main_design = rand.next_int_bounded(3);
    Some((MonumentKind::Simple { room, main_design }, room, 1, 1, 1))
}

fn dir_offset(dir: usize) -> (i32, i32, i32) {
    match dir {
        DIR_DOWN => (0, -1, 0),
        DIR_UP => (0, 1, 0),
        DIR_NORTH => (0, 0, -1),
        DIR_SOUTH => (0, 0, 1),
        DIR_WEST => (-1, 0, 0),
        _ => (1, 0, 0),
    }
}

#[allow(clippy::type_complexity)]
fn generate_room_graph(rand: &mut JavaRandom) -> (Vec<RoomDefinition>, Vec<usize>, usize, usize) {
    let mut rooms: Vec<Option<RoomDefinition>> = vec![None; 75];
    for i in 0..5 {
        for j in 0..4 {
            let l = room_index(i, 0, j);
            rooms[l] = Some(RoomDefinition::new(l as i32));
        }
    }
    for i2 in 0..5 {
        for l2 in 0..4 {
            let j4 = room_index(i2, 1, l2);
            rooms[j4] = Some(RoomDefinition::new(j4 as i32));
        }
    }
    for j2 in 1..4 {
        for i3 in 0..2 {
            let k4 = room_index(j2, 2, i3);
            rooms[k4] = Some(RoomDefinition::new(k4 as i32));
        }
    }

    let source_room = GRIDROOM_SOURCE_INDEX;
    for k2 in 0..5 {
        for j3 in 0..5 {
            for i4 in 0..3 {
                let l4 = room_index(k2, i4, j3);
                if rooms[l4].is_none() {
                    continue;
                }
                for dir in 0..6 {
                    let (ox, oy, oz) = dir_offset(dir);
                    let i1 = k2 + ox;
                    let j1 = i4 + oy;
                    let k1 = j3 + oz;
                    if !(0..5).contains(&i1) || !(0..5).contains(&k1) || !(0..3).contains(&j1) {
                        continue;
                    }
                    let l1 = room_index(i1, j1, k1);
                    if rooms[l1].is_none() {
                        continue;
                    }
                    if k1 == j3 {
                        set_connection(&mut rooms, l4, dir, l1);
                    } else {
                        set_connection(&mut rooms, l4, dir_opposite(dir), l1);
                    }
                }
            }
        }
    }

    let top = rooms.len();
    rooms.push(Some(RoomDefinition::new(1003)));
    let left = rooms.len();
    rooms.push(Some(RoomDefinition::new(1001)));
    let right = rooms.len();
    rooms.push(Some(RoomDefinition::new(1002)));
    set_connection(&mut rooms, GRIDROOM_TOP_CONNECT_INDEX, DIR_UP, top);
    set_connection(&mut rooms, GRIDROOM_LEFTWING_CONNECT_INDEX, DIR_SOUTH, left);
    set_connection(
        &mut rooms,
        GRIDROOM_RIGHTWING_CONNECT_INDEX,
        DIR_SOUTH,
        right,
    );
    rooms[top].as_mut().unwrap().claimed = true;
    rooms[left].as_mut().unwrap().claimed = true;
    rooms[right].as_mut().unwrap().claimed = true;
    rooms[source_room].as_mut().unwrap().is_source = true;

    let core_room = room_index(rand.next_int_bounded(4), 0, 2);
    rooms[core_room].as_mut().unwrap().claimed = true;
    let east = rooms[core_room].as_ref().unwrap().connections[DIR_EAST].unwrap();
    rooms[east].as_mut().unwrap().claimed = true;
    let north = rooms[core_room].as_ref().unwrap().connections[DIR_NORTH].unwrap();
    rooms[north].as_mut().unwrap().claimed = true;
    let east_north = rooms[east].as_ref().unwrap().connections[DIR_NORTH].unwrap();
    rooms[east_north].as_mut().unwrap().claimed = true;
    let up = rooms[core_room].as_ref().unwrap().connections[DIR_UP].unwrap();
    rooms[up].as_mut().unwrap().claimed = true;
    let east_up = rooms[east].as_ref().unwrap().connections[DIR_UP].unwrap();
    rooms[east_up].as_mut().unwrap().claimed = true;
    let north_up = rooms[north].as_ref().unwrap().connections[DIR_UP].unwrap();
    rooms[north_up].as_mut().unwrap().claimed = true;
    let east_north_up = rooms[east_north].as_ref().unwrap().connections[DIR_UP].unwrap();
    rooms[east_north_up].as_mut().unwrap().claimed = true;

    let mut list: Vec<usize> = Vec::new();
    // Only the 75 wing rooms participate; treasury rooms appended after that
    // are wired separately below.
    for (idx, room) in rooms.iter_mut().enumerate().take(75) {
        if let Some(room) = room {
            room.update_openings();
            list.push(idx);
        }
    }
    rooms[top].as_mut().unwrap().update_openings();

    // Collections.shuffle(list, rand)
    for i in (1..list.len()).rev() {
        let j = rand.next_int_bounded((i + 1) as i32) as usize;
        list.swap(i, j);
    }

    let mut scan = 1;
    for &room in &list {
        let mut good = 0;
        let mut attempts = 0;
        while good < 2 && attempts < 5 {
            attempts += 1;
            let dir = rand.next_int_bounded(6) as usize;
            if !rooms[room].as_ref().unwrap().has_opening[dir] {
                continue;
            }
            let other_dir = dir_opposite(dir);
            let other = rooms[room].as_ref().unwrap().connections[dir].unwrap();
            rooms[room].as_mut().unwrap().has_opening[dir] = false;
            rooms[other].as_mut().unwrap().has_opening[other_dir] = false;

            let first_scan = scan;
            scan += 1;
            let mut ok = find_source(&mut rooms, room, first_scan);
            if ok {
                let second_scan = scan;
                scan += 1;
                ok = find_source(&mut rooms, other, second_scan);
            }
            if ok {
                good += 1;
            } else {
                rooms[room].as_mut().unwrap().has_opening[dir] = true;
                rooms[other].as_mut().unwrap().has_opening[other_dir] = true;
            }
        }
    }

    list.push(top);
    list.push(left);
    list.push(right);
    let rooms: Vec<RoomDefinition> = rooms
        .into_iter()
        .map(|room| room.unwrap_or_else(|| RoomDefinition::new(-1)))
        .collect();
    (rooms, list, source_room, core_room)
}

fn wing_room(
    facing: Facing,
    bbox: BoundingBox,
    main_design: i32,
    structure_seed: u64,
) -> MonumentPiece {
    let seed = piece_seed_local(&bbox, structure_seed);
    MonumentPiece {
        base: PieceBase::from_bbox(Some(facing), bbox, seed),
        kind: MonumentKind::Wing { main_design },
    }
}

fn penthouse(facing: Facing, bbox: BoundingBox, structure_seed: u64) -> MonumentPiece {
    let seed = piece_seed_local(&bbox, structure_seed);
    MonumentPiece {
        base: PieceBase::from_bbox(Some(facing), bbox, seed),
        kind: MonumentKind::Penthouse,
    }
}

fn new_building(
    rand: &mut JavaRandom,
    x: i32,
    z: i32,
    facing: Facing,
    structure_seed: u64,
) -> MonumentPiece {
    let bbox = BoundingBox::new(x, 39, z, x + 57, 61, z + 57);
    let base = PieceBase::from_bbox(Some(facing), bbox, piece_seed_local(&bbox, structure_seed));
    let (mut rooms, list, source_room, core_room) = generate_room_graph(rand);

    rooms[source_room].claimed = true;
    let mut child_pieces = vec![
        room_piece(
            facing,
            source_room,
            &rooms,
            (1, 1, 1),
            MonumentKind::Entry { room: source_room },
            structure_seed,
        ),
        room_piece(
            facing,
            core_room,
            &rooms,
            (2, 2, 2),
            MonumentKind::CoreRoom { room: core_room },
            structure_seed,
        ),
    ];

    for room in list {
        if !rooms[room].claimed && !rooms[room].is_special() {
            if let Some((kind, target, sx, sy, sz)) = fit_room(&mut rooms, room, rand) {
                child_pieces.push(room_piece(
                    facing,
                    target,
                    &rooms,
                    (sx, sy, sz),
                    kind,
                    structure_seed,
                ));
            }
        }
    }

    let j = base.bbox().min_y;
    let k = base.x_with_offset(9, 22);
    let l = base.z_with_offset(9, 22);
    for child in &mut child_pieces {
        child.base.offset(k, j, l);
    }

    let wb1 = BoundingBox::create_proper(
        base.x_with_offset(1, 1),
        base.y_with_offset(1),
        base.z_with_offset(1, 1),
        base.x_with_offset(23, 21),
        base.y_with_offset(8),
        base.z_with_offset(23, 21),
    );
    let wb2 = BoundingBox::create_proper(
        base.x_with_offset(34, 1),
        base.y_with_offset(1),
        base.z_with_offset(34, 1),
        base.x_with_offset(56, 21),
        base.y_with_offset(8),
        base.z_with_offset(56, 21),
    );
    let wb3 = BoundingBox::create_proper(
        base.x_with_offset(22, 22),
        base.y_with_offset(13),
        base.z_with_offset(22, 22),
        base.x_with_offset(35, 35),
        base.y_with_offset(17),
        base.z_with_offset(35, 35),
    );
    let mut i = rand.next_int();
    child_pieces.push(wing_room(facing, wb1, i & 1, structure_seed));
    i = i.wrapping_add(1);
    child_pieces.push(wing_room(facing, wb2, i & 1, structure_seed));
    i = i.wrapping_add(1);
    let _ = i;
    child_pieces.push(penthouse(facing, wb3, structure_seed));

    MonumentPiece {
        base,
        kind: MonumentKind::Building {
            rooms,
            child_pieces,
        },
    }
}

fn generate_building<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    child_pieces: &mut [MonumentPiece],
    rooms: &[RoomDefinition],
) -> bool {
    let i = world.sea_level().max(64) - base.bbox().min_y;
    generate_water_box(base, world, clip, (0, 0, 0), (58, i, 58), false);
    generate_building_wing(base, world, clip, false, 0);
    generate_building_wing(base, world, clip, true, 33);
    generate_entrance_archs(base, world, clip);
    generate_entrance_wall(base, world, clip);
    generate_roof_piece(base, world, clip);
    generate_lower_wall(base, world, clip);
    generate_middle_wall(base, world, clip);
    generate_upper_wall(base, world, clip);

    let mut j = 0;
    while j < 7 {
        let mut k = 0;
        while k < 7 {
            if k == 0 && j == 3 {
                k = 6;
            }
            let l = j * 9;
            let i1 = k * 9;
            for j1 in 0..4 {
                for k1 in 0..4 {
                    base.set_block(world, clip, l + j1, 0, i1 + k1, BRICKS);
                    base.replace_air_and_liquid_downwards(world, clip, BRICKS, l + j1, -1, i1 + k1);
                }
            }
            if j != 0 && j != 6 {
                k += 6;
            } else {
                k += 1;
            }
        }
        j += 1;
    }

    for l1 in 0..5 {
        generate_water_box(
            base,
            world,
            clip,
            (-1 - l1, l1 * 2, -1 - l1),
            (-1 - l1, 23, 58 + l1),
            false,
        );
        generate_water_box(
            base,
            world,
            clip,
            (58 + l1, l1 * 2, -1 - l1),
            (58 + l1, 23, 58 + l1),
            false,
        );
        generate_water_box(
            base,
            world,
            clip,
            (0 - l1, l1 * 2, -1 - l1),
            (57 + l1, 23, -1 - l1),
            false,
        );
        generate_water_box(
            base,
            world,
            clip,
            (0 - l1, l1 * 2, 58 + l1),
            (57 + l1, 23, 58 + l1),
            false,
        );
    }

    for child in child_pieces.iter_mut() {
        if child.bbox().intersects(clip) {
            child.generate(world, clip, rooms);
        }
    }
    true
}

fn generate_building_wing<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    second: bool,
    offset: i32,
) {
    if !does_chunk_intersect(base, clip, offset, 0, offset + 23, 20) {
        return;
    }
    base.fill_with_blocks(
        world,
        clip,
        offset,
        0,
        0,
        offset + 24,
        0,
        20,
        ROUGH,
        ROUGH,
        false,
    );
    generate_water_box(
        base,
        world,
        clip,
        (offset, 1, 0),
        (offset + 24, 10, 20),
        false,
    );
    for j in 0..4 {
        base.fill_with_blocks(
            world,
            clip,
            offset + j,
            j + 1,
            j,
            offset + j,
            j + 1,
            20,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            offset + j + 7,
            j + 5,
            j + 7,
            offset + j + 7,
            j + 5,
            20,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            offset + 17 - j,
            j + 5,
            j + 7,
            offset + 17 - j,
            j + 5,
            20,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            offset + 24 - j,
            j + 1,
            j,
            offset + 24 - j,
            j + 1,
            20,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            offset + j + 1,
            j + 1,
            j,
            offset + 23 - j,
            j + 1,
            j,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            offset + j + 8,
            j + 5,
            j + 7,
            offset + 16 - j,
            j + 5,
            j + 7,
            BRICKS,
            BRICKS,
            false,
        );
    }
    base.fill_with_blocks(
        world,
        clip,
        offset + 4,
        4,
        4,
        offset + 6,
        4,
        20,
        ROUGH,
        ROUGH,
        false,
    );
    base.fill_with_blocks(
        world,
        clip,
        offset + 7,
        4,
        4,
        offset + 17,
        4,
        6,
        ROUGH,
        ROUGH,
        false,
    );
    base.fill_with_blocks(
        world,
        clip,
        offset + 18,
        4,
        4,
        offset + 20,
        4,
        20,
        ROUGH,
        ROUGH,
        false,
    );
    base.fill_with_blocks(
        world,
        clip,
        offset + 11,
        8,
        11,
        offset + 13,
        8,
        20,
        ROUGH,
        ROUGH,
        false,
    );
    base.set_block(world, clip, offset + 12, 9, 12, DOT_DECO);
    base.set_block(world, clip, offset + 12, 9, 15, DOT_DECO);
    base.set_block(world, clip, offset + 12, 9, 18, DOT_DECO);
    let j1 = offset + if second { 19 } else { 5 };
    let k = offset + if second { 5 } else { 19 };
    let mut l = 20;
    while l >= 5 {
        base.set_block(world, clip, j1, 5, l, DOT_DECO);
        l -= 3;
    }
    let mut k1 = 19;
    while k1 >= 7 {
        base.set_block(world, clip, k, 5, k1, DOT_DECO);
        k1 -= 3;
    }
    for l1 in 0..4 {
        let i1 = if second {
            offset + (24 - (17 - l1 * 3))
        } else {
            offset + 17 - l1 * 3
        };
        base.set_block(world, clip, i1, 5, 5, DOT_DECO);
    }
    base.set_block(world, clip, k, 5, 5, DOT_DECO);
    base.fill_with_blocks(
        world,
        clip,
        offset + 11,
        1,
        12,
        offset + 13,
        7,
        12,
        ROUGH,
        ROUGH,
        false,
    );
    base.fill_with_blocks(
        world,
        clip,
        offset + 12,
        1,
        11,
        offset + 12,
        7,
        13,
        ROUGH,
        ROUGH,
        false,
    );
}

fn generate_entrance_archs<W: GenWorld>(base: &PieceBase, world: &mut W, clip: &BoundingBox) {
    if !does_chunk_intersect(base, clip, 22, 5, 35, 17) {
        return;
    }
    generate_water_box(base, world, clip, (25, 0, 0), (32, 8, 20), false);
    for i in 0..4 {
        base.fill_with_blocks(
            world,
            clip,
            24,
            2,
            5 + i * 4,
            24,
            4,
            5 + i * 4,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            22,
            4,
            5 + i * 4,
            23,
            4,
            5 + i * 4,
            BRICKS,
            BRICKS,
            false,
        );
        base.set_block(world, clip, 25, 5, 5 + i * 4, BRICKS);
        base.set_block(world, clip, 26, 6, 5 + i * 4, BRICKS);
        base.set_block(world, clip, 26, 5, 5 + i * 4, LANTERN);
        base.fill_with_blocks(
            world,
            clip,
            33,
            2,
            5 + i * 4,
            33,
            4,
            5 + i * 4,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            34,
            4,
            5 + i * 4,
            35,
            4,
            5 + i * 4,
            BRICKS,
            BRICKS,
            false,
        );
        base.set_block(world, clip, 32, 5, 5 + i * 4, BRICKS);
        base.set_block(world, clip, 31, 6, 5 + i * 4, BRICKS);
        base.set_block(world, clip, 31, 5, 5 + i * 4, LANTERN);
        base.fill_with_blocks(
            world,
            clip,
            27,
            6,
            5 + i * 4,
            30,
            6,
            5 + i * 4,
            ROUGH,
            ROUGH,
            false,
        );
    }
}

fn generate_entrance_wall<W: GenWorld>(base: &PieceBase, world: &mut W, clip: &BoundingBox) {
    if !does_chunk_intersect(base, clip, 15, 20, 42, 21) {
        return;
    }
    base.fill_with_blocks(world, clip, 15, 0, 21, 42, 0, 21, ROUGH, ROUGH, false);
    generate_water_box(base, world, clip, (26, 1, 21), (31, 3, 21), false);
    base.fill_with_blocks(world, clip, 21, 12, 21, 36, 12, 21, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 17, 11, 21, 40, 11, 21, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 16, 10, 21, 41, 10, 21, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 15, 7, 21, 42, 9, 21, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 16, 6, 21, 41, 6, 21, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 17, 5, 21, 40, 5, 21, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 21, 4, 21, 36, 4, 21, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 22, 3, 21, 26, 3, 21, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 31, 3, 21, 35, 3, 21, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 23, 2, 21, 25, 2, 21, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 32, 2, 21, 34, 2, 21, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 28, 4, 20, 29, 4, 21, BRICKS, BRICKS, false);
    base.set_block(world, clip, 27, 3, 21, BRICKS);
    base.set_block(world, clip, 30, 3, 21, BRICKS);
    base.set_block(world, clip, 26, 2, 21, BRICKS);
    base.set_block(world, clip, 31, 2, 21, BRICKS);
    base.set_block(world, clip, 25, 1, 21, BRICKS);
    base.set_block(world, clip, 32, 1, 21, BRICKS);
    for i in 0..7 {
        base.set_block(world, clip, 28 - i, 6 + i, 21, DARK);
        base.set_block(world, clip, 29 + i, 6 + i, 21, DARK);
    }
    for j in 0..4 {
        base.set_block(world, clip, 28 - j, 9 + j, 21, DARK);
        base.set_block(world, clip, 29 + j, 9 + j, 21, DARK);
    }
    base.set_block(world, clip, 28, 12, 21, DARK);
    base.set_block(world, clip, 29, 12, 21, DARK);
    for k in 0..3 {
        base.set_block(world, clip, 22 - k * 2, 8, 21, DARK);
        base.set_block(world, clip, 22 - k * 2, 9, 21, DARK);
        base.set_block(world, clip, 35 + k * 2, 8, 21, DARK);
        base.set_block(world, clip, 35 + k * 2, 9, 21, DARK);
    }
    generate_water_box(base, world, clip, (15, 13, 21), (42, 15, 21), false);
    generate_water_box(base, world, clip, (15, 1, 21), (15, 6, 21), false);
    generate_water_box(base, world, clip, (16, 1, 21), (16, 5, 21), false);
    generate_water_box(base, world, clip, (17, 1, 21), (20, 4, 21), false);
    generate_water_box(base, world, clip, (21, 1, 21), (21, 3, 21), false);
    generate_water_box(base, world, clip, (22, 1, 21), (22, 2, 21), false);
    generate_water_box(base, world, clip, (23, 1, 21), (24, 1, 21), false);
    generate_water_box(base, world, clip, (42, 1, 21), (42, 6, 21), false);
    generate_water_box(base, world, clip, (41, 1, 21), (41, 5, 21), false);
    generate_water_box(base, world, clip, (37, 1, 21), (40, 4, 21), false);
    generate_water_box(base, world, clip, (36, 1, 21), (36, 3, 21), false);
    generate_water_box(base, world, clip, (33, 1, 21), (34, 1, 21), false);
    generate_water_box(base, world, clip, (35, 1, 21), (35, 2, 21), false);
}

fn generate_roof_piece<W: GenWorld>(base: &PieceBase, world: &mut W, clip: &BoundingBox) {
    if !does_chunk_intersect(base, clip, 21, 21, 36, 36) {
        return;
    }
    base.fill_with_blocks(world, clip, 21, 0, 22, 36, 0, 36, ROUGH, ROUGH, false);
    generate_water_box(base, world, clip, (21, 1, 22), (36, 23, 36), false);
    for i in 0..4 {
        base.fill_with_blocks(
            world,
            clip,
            21 + i,
            13 + i,
            21 + i,
            36 - i,
            13 + i,
            21 + i,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            21 + i,
            13 + i,
            36 - i,
            36 - i,
            13 + i,
            36 - i,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            21 + i,
            13 + i,
            22 + i,
            21 + i,
            13 + i,
            35 - i,
            BRICKS,
            BRICKS,
            false,
        );
        base.fill_with_blocks(
            world,
            clip,
            36 - i,
            13 + i,
            22 + i,
            36 - i,
            13 + i,
            35 - i,
            BRICKS,
            BRICKS,
            false,
        );
    }
    base.fill_with_blocks(world, clip, 25, 16, 25, 32, 16, 32, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 25, 17, 25, 25, 19, 25, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 32, 17, 25, 32, 19, 25, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 25, 17, 32, 25, 19, 32, BRICKS, BRICKS, false);
    base.fill_with_blocks(world, clip, 32, 17, 32, 32, 19, 32, BRICKS, BRICKS, false);
    base.set_block(world, clip, 26, 20, 26, BRICKS);
    base.set_block(world, clip, 27, 21, 27, BRICKS);
    base.set_block(world, clip, 27, 20, 27, LANTERN);
    base.set_block(world, clip, 26, 20, 31, BRICKS);
    base.set_block(world, clip, 27, 21, 30, BRICKS);
    base.set_block(world, clip, 27, 20, 30, LANTERN);
    base.set_block(world, clip, 31, 20, 31, BRICKS);
    base.set_block(world, clip, 30, 21, 30, BRICKS);
    base.set_block(world, clip, 30, 20, 30, LANTERN);
    base.set_block(world, clip, 31, 20, 26, BRICKS);
    base.set_block(world, clip, 30, 21, 27, BRICKS);
    base.set_block(world, clip, 30, 20, 27, LANTERN);
    base.fill_with_blocks(world, clip, 28, 21, 27, 29, 21, 27, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 27, 21, 28, 27, 21, 29, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 28, 21, 30, 29, 21, 30, ROUGH, ROUGH, false);
    base.fill_with_blocks(world, clip, 30, 21, 28, 30, 21, 29, ROUGH, ROUGH, false);
}

fn generate_lower_wall<W: GenWorld>(base: &PieceBase, world: &mut W, clip: &BoundingBox) {
    if does_chunk_intersect(base, clip, 0, 21, 6, 58) {
        base.fill_with_blocks(world, clip, 0, 0, 21, 6, 0, 57, ROUGH, ROUGH, false);
        generate_water_box(base, world, clip, (0, 1, 21), (6, 7, 57), false);
        base.fill_with_blocks(world, clip, 4, 4, 21, 6, 4, 53, ROUGH, ROUGH, false);
        for i in 0..4 {
            base.fill_with_blocks(
                world,
                clip,
                i,
                i + 1,
                21,
                i,
                i + 1,
                57 - i,
                BRICKS,
                BRICKS,
                false,
            );
        }
        let mut j = 23;
        while j < 53 {
            base.set_block(world, clip, 5, 5, j, DOT_DECO);
            j += 3;
        }
        base.set_block(world, clip, 5, 5, 52, DOT_DECO);
        for k in 0..4 {
            base.fill_with_blocks(
                world,
                clip,
                k,
                k + 1,
                21,
                k,
                k + 1,
                57 - k,
                BRICKS,
                BRICKS,
                false,
            );
        }
        base.fill_with_blocks(world, clip, 4, 1, 52, 6, 3, 52, ROUGH, ROUGH, false);
        base.fill_with_blocks(world, clip, 5, 1, 51, 5, 3, 53, ROUGH, ROUGH, false);
    }
    if does_chunk_intersect(base, clip, 51, 21, 58, 58) {
        base.fill_with_blocks(world, clip, 51, 0, 21, 57, 0, 57, ROUGH, ROUGH, false);
        generate_water_box(base, world, clip, (51, 1, 21), (57, 7, 57), false);
        base.fill_with_blocks(world, clip, 51, 4, 21, 53, 4, 53, ROUGH, ROUGH, false);
        for l in 0..4 {
            base.fill_with_blocks(
                world,
                clip,
                57 - l,
                l + 1,
                21,
                57 - l,
                l + 1,
                57 - l,
                BRICKS,
                BRICKS,
                false,
            );
        }
        let mut i1 = 23;
        while i1 < 53 {
            base.set_block(world, clip, 52, 5, i1, DOT_DECO);
            i1 += 3;
        }
        base.set_block(world, clip, 52, 5, 52, DOT_DECO);
        base.fill_with_blocks(world, clip, 51, 1, 52, 53, 3, 52, ROUGH, ROUGH, false);
        base.fill_with_blocks(world, clip, 52, 1, 51, 52, 3, 53, ROUGH, ROUGH, false);
    }
    if does_chunk_intersect(base, clip, 0, 51, 57, 57) {
        base.fill_with_blocks(world, clip, 7, 0, 51, 50, 0, 57, ROUGH, ROUGH, false);
        generate_water_box(base, world, clip, (7, 1, 51), (50, 10, 57), false);
        for j1 in 0..4 {
            base.fill_with_blocks(
                world,
                clip,
                j1 + 1,
                j1 + 1,
                57 - j1,
                56 - j1,
                j1 + 1,
                57 - j1,
                BRICKS,
                BRICKS,
                false,
            );
        }
    }
}

fn generate_middle_wall<W: GenWorld>(base: &PieceBase, world: &mut W, clip: &BoundingBox) {
    if does_chunk_intersect(base, clip, 7, 21, 13, 50) {
        base.fill_with_blocks(world, clip, 7, 0, 21, 13, 0, 50, ROUGH, ROUGH, false);
        generate_water_box(base, world, clip, (7, 1, 21), (13, 10, 50), false);
        base.fill_with_blocks(world, clip, 11, 8, 21, 13, 8, 53, ROUGH, ROUGH, false);
        for i in 0..4 {
            base.fill_with_blocks(
                world,
                clip,
                i + 7,
                i + 5,
                21,
                i + 7,
                i + 5,
                54,
                BRICKS,
                BRICKS,
                false,
            );
        }
        let mut j = 21;
        while j <= 45 {
            base.set_block(world, clip, 12, 9, j, DOT_DECO);
            j += 3;
        }
    }
    if does_chunk_intersect(base, clip, 44, 21, 50, 54) {
        base.fill_with_blocks(world, clip, 44, 0, 21, 50, 0, 50, ROUGH, ROUGH, false);
        generate_water_box(base, world, clip, (44, 1, 21), (50, 10, 50), false);
        base.fill_with_blocks(world, clip, 44, 8, 21, 46, 8, 53, ROUGH, ROUGH, false);
        for k in 0..4 {
            base.fill_with_blocks(
                world,
                clip,
                50 - k,
                k + 5,
                21,
                50 - k,
                k + 5,
                54,
                BRICKS,
                BRICKS,
                false,
            );
        }
        let mut l = 21;
        while l <= 45 {
            base.set_block(world, clip, 45, 9, l, DOT_DECO);
            l += 3;
        }
    }
    if does_chunk_intersect(base, clip, 8, 44, 49, 54) {
        base.fill_with_blocks(world, clip, 14, 0, 44, 43, 0, 50, ROUGH, ROUGH, false);
        generate_water_box(base, world, clip, (14, 1, 44), (43, 10, 50), false);
        let mut i1 = 12;
        while i1 <= 45 {
            base.set_block(world, clip, i1, 9, 45, DOT_DECO);
            base.set_block(world, clip, i1, 9, 52, DOT_DECO);
            if matches!(i1, 12 | 18 | 24 | 33 | 39 | 45) {
                base.set_block(world, clip, i1, 9, 47, DOT_DECO);
                base.set_block(world, clip, i1, 9, 50, DOT_DECO);
                base.set_block(world, clip, i1, 10, 45, DOT_DECO);
                base.set_block(world, clip, i1, 10, 46, DOT_DECO);
                base.set_block(world, clip, i1, 10, 51, DOT_DECO);
                base.set_block(world, clip, i1, 10, 52, DOT_DECO);
                base.set_block(world, clip, i1, 11, 47, DOT_DECO);
                base.set_block(world, clip, i1, 11, 50, DOT_DECO);
                base.set_block(world, clip, i1, 12, 48, DOT_DECO);
                base.set_block(world, clip, i1, 12, 49, DOT_DECO);
            }
            i1 += 3;
        }
        for j1 in 0..3 {
            base.fill_with_blocks(
                world,
                clip,
                8 + j1,
                5 + j1,
                54,
                49 - j1,
                5 + j1,
                54,
                ROUGH,
                ROUGH,
                false,
            );
        }
        base.fill_with_blocks(world, clip, 11, 8, 54, 46, 8, 54, BRICKS, BRICKS, false);
        base.fill_with_blocks(world, clip, 14, 8, 44, 43, 8, 53, ROUGH, ROUGH, false);
    }
}

fn generate_upper_wall<W: GenWorld>(base: &PieceBase, world: &mut W, clip: &BoundingBox) {
    if does_chunk_intersect(base, clip, 14, 21, 20, 43) {
        base.fill_with_blocks(world, clip, 14, 0, 21, 20, 0, 43, ROUGH, ROUGH, false);
        generate_water_box(base, world, clip, (14, 1, 22), (20, 14, 43), false);
        base.fill_with_blocks(world, clip, 18, 12, 22, 20, 12, 39, ROUGH, ROUGH, false);
        base.fill_with_blocks(world, clip, 18, 12, 21, 20, 12, 21, BRICKS, BRICKS, false);
        for i in 0..4 {
            base.fill_with_blocks(
                world,
                clip,
                i + 14,
                i + 9,
                21,
                i + 14,
                i + 9,
                43 - i,
                BRICKS,
                BRICKS,
                false,
            );
        }
        let mut j = 23;
        while j <= 39 {
            base.set_block(world, clip, 19, 13, j, DOT_DECO);
            j += 3;
        }
    }
    if does_chunk_intersect(base, clip, 37, 21, 43, 43) {
        base.fill_with_blocks(world, clip, 37, 0, 21, 43, 0, 43, ROUGH, ROUGH, false);
        generate_water_box(base, world, clip, (37, 1, 22), (43, 14, 43), false);
        base.fill_with_blocks(world, clip, 37, 12, 22, 39, 12, 39, ROUGH, ROUGH, false);
        base.fill_with_blocks(world, clip, 37, 12, 21, 39, 12, 21, BRICKS, BRICKS, false);
        for k in 0..4 {
            base.fill_with_blocks(
                world,
                clip,
                43 - k,
                k + 9,
                21,
                43 - k,
                k + 9,
                43 - k,
                BRICKS,
                BRICKS,
                false,
            );
        }
        let mut l = 23;
        while l <= 39 {
            base.set_block(world, clip, 38, 13, l, DOT_DECO);
            l += 3;
        }
    }
    if does_chunk_intersect(base, clip, 15, 37, 42, 43) {
        base.fill_with_blocks(world, clip, 21, 0, 37, 36, 0, 43, ROUGH, ROUGH, false);
        generate_water_box(base, world, clip, (21, 1, 37), (36, 14, 43), false);
        base.fill_with_blocks(world, clip, 21, 12, 37, 36, 12, 39, ROUGH, ROUGH, false);
        for i1 in 0..4 {
            base.fill_with_blocks(
                world,
                clip,
                15 + i1,
                i1 + 9,
                43 - i1,
                42 - i1,
                i1 + 9,
                43 - i1,
                BRICKS,
                BRICKS,
                false,
            );
        }
        let mut j1 = 21;
        while j1 <= 36 {
            base.set_block(world, clip, j1, 13, 38, DOT_DECO);
            j1 += 3;
        }
    }
}

impl MonumentPiece {
    fn generate<W: GenWorld>(
        &mut self,
        world: &mut W,
        clip: &BoundingBox,
        rooms: &[RoomDefinition],
    ) -> bool {
        match &mut self.kind {
            MonumentKind::Building {
                rooms,
                child_pieces,
            } => generate_building(&self.base, world, clip, child_pieces, rooms),
            MonumentKind::CoreRoom { room } => {
                generate_core_room(&self.base, world, clip, rooms, *room)
            }
            MonumentKind::DoubleX { room } => {
                generate_double_x(&self.base, world, clip, rooms, *room)
            }
            MonumentKind::DoubleXY { room } => {
                generate_double_xy(&self.base, world, clip, rooms, *room)
            }
            MonumentKind::DoubleY { room } => {
                generate_double_y(&self.base, world, clip, rooms, *room)
            }
            MonumentKind::DoubleYZ { room } => {
                generate_double_yz(&self.base, world, clip, rooms, *room)
            }
            MonumentKind::DoubleZ { room } => {
                generate_double_z(&self.base, world, clip, rooms, *room)
            }
            MonumentKind::Entry { room } => generate_entry(&self.base, world, clip, rooms, *room),
            MonumentKind::Penthouse => generate_penthouse(&self.base, world, clip),
            MonumentKind::Simple { room, main_design } => {
                generate_simple(&self.base, world, clip, rooms, *room, *main_design)
            }
            MonumentKind::SimpleTop { room } => {
                generate_simple_top(&self.base, world, clip, rooms, *room)
            }
            MonumentKind::Wing { main_design } => {
                generate_wing_room(&self.base, world, clip, *main_design)
            }
        }
    }
}

fn is_water_biome(biome: Biome) -> bool {
    matches!(biome.id(), 0 | 7 | 10 | 11 | 24)
}

fn area_matches<W: GenWorld>(
    world: &W,
    x: i32,
    z: i32,
    radius: i32,
    allowed: impl Fn(Biome) -> bool,
) -> bool {
    // `BiomeProvider.areBiomesViable`: sample the scale-4 generation grid.
    let i = (x - radius) >> 2;
    let j = (z - radius) >> 2;
    let k = (x + radius) >> 2;
    let l = (z + radius) >> 2;
    let width = k - i + 1;
    let height = l - j + 1;
    world
        .biomes_in_area(i << 2, j << 2, width, height)
        .into_iter()
        .all(allowed)
}

/// `StructureOceanMonument.generateStructure` for one chunk.
pub fn generate_ocean_monument<W: GenWorld>(
    world: &mut W,
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
) -> bool {
    let clip = BoundingBox::new(
        chunk_x * 16 + 8,
        1,
        chunk_z * 16 + 8,
        chunk_x * 16 + 23,
        world.world_height() - 1,
        chunk_z * 16 + 23,
    );
    let region_x = chunk_x.div_euclid(SPACING);
    let region_z = chunk_z.div_euclid(SPACING);
    let mut generated = false;

    for dz in -2..=2 {
        for dx in -2..=2 {
            let rx = region_x + dx;
            let rz = region_z + dz;
            let mut random = JavaRandom::new(
                (rx as i64)
                    .wrapping_mul(341_873_128_712)
                    .wrapping_add((rz as i64).wrapping_mul(132_897_987_541))
                    .wrapping_add(seed)
                    .wrapping_add(MONUMENT_SALT),
            );
            let start_x = rx * SPACING
                + (random.next_int_bounded(SPACING - SEPARATION)
                    + random.next_int_bounded(SPACING - SEPARATION))
                    / 2;
            let start_z = rz * SPACING
                + (random.next_int_bounded(SPACING - SEPARATION)
                    + random.next_int_bounded(SPACING - SEPARATION))
                    / 2;

            // A 58-block monument reaches at most four chunks from its start.
            if (start_x - chunk_x).abs() > 4 || (start_z - chunk_z).abs() > 4 {
                continue;
            }
            // `MapGenStructure.WATER_BIOMES` / `SPAWN_BIOMES`: deep ocean at the
            // centre and only water biomes within 29 blocks.
            if !area_matches(world, start_x * 16 + 8, start_z * 16 + 8, 16, |b| {
                b == Biome::DEEP_OCEAN
            }) {
                continue;
            }
            if !area_matches(
                world,
                start_x * 16 + 8,
                start_z * 16 + 8,
                29,
                is_water_biome,
            ) {
                continue;
            }

            let mut rand = JavaRandom::new(seed);
            let i = rand.next_long();
            let j = rand.next_long();
            rand.set_seed(
                (start_x as i64).wrapping_mul(i) ^ (start_z as i64).wrapping_mul(j) ^ seed,
            );
            let facing = Facing::HORIZONTAL[rand.next_int_bounded(4) as usize];
            let mut building = new_building(
                &mut rand,
                start_x * 16 + 8 - 29,
                start_z * 16 + 8 - 29,
                facing,
                seed as u64,
            );
            if building.bbox().intersects(&clip) {
                building.generate(world, &clip, &[]);
                generated = true;
            }
        }
    }
    generated
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    struct MockWorld {
        edits: HashMap<(i32, i32, i32), (u8, u8)>,
        biome: Biome,
    }

    impl MockWorld {
        fn new(biome: Biome) -> Self {
            Self {
                edits: HashMap::new(),
                biome,
            }
        }
    }

    impl GenWorld for MockWorld {
        fn sea_level(&self) -> i32 {
            63
        }
        fn world_height(&self) -> i32 {
            128
        }
        fn block(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
            self.edits.get(&(x, y, z)).copied().unwrap_or((AIR, 0))
        }
        fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8, meta: u8) {
            self.edits.insert((x, y, z), (id, meta));
        }
        fn biome(&self, _x: i32, _z: i32) -> Biome {
            self.biome
        }
    }

    fn start_chunk(seed: i64) -> (i32, i32) {
        let mut random = JavaRandom::new(seed + MONUMENT_SALT);
        (
            (random.next_int_bounded(SPACING - SEPARATION)
                + random.next_int_bounded(SPACING - SEPARATION))
                / 2,
            (random.next_int_bounded(SPACING - SEPARATION)
                + random.next_int_bounded(SPACING - SEPARATION))
                / 2,
        )
    }

    fn generate_area(seed: i64) -> MockWorld {
        let (sx, sz) = start_chunk(seed);
        let mut world = MockWorld::new(Biome::DEEP_OCEAN);
        for cx in sx - 4..=sx + 4 {
            for cz in sz - 4..=sz + 4 {
                generate_ocean_monument(&mut world, seed, cx, cz);
            }
        }
        world
    }

    fn count(world: &MockWorld, id: u8) -> usize {
        world
            .edits
            .values()
            .filter(|(block, _)| *block == id)
            .count()
    }

    #[test]
    fn ocean_monument_generates_vanilla_blocks() {
        let world = generate_area(1234);
        assert!(count(&world, PRISMARINE) > 0, "no prismarine");
        assert!(count(&world, SEA_LANTERN) > 0, "no sea lanterns");
        assert!(count(&world, GOLD_BLOCK) > 0, "no treasure gold");
        assert!(count(&world, WATER) > 0, "no water shell");
        assert!(count(&world, SPONGE) > 0, "no sponge room");

        let mut chunks = HashSet::new();
        for &(x, _, z) in world.edits.keys() {
            chunks.insert((x >> 4, z >> 4));
        }
        assert!(chunks.len() > 4, "monument should span chunks: {chunks:?}");
    }

    #[test]
    fn ocean_monument_is_deterministic() {
        let first = generate_area(1234);
        let second = generate_area(1234);
        assert_eq!(first.edits, second.edits);
    }
}
