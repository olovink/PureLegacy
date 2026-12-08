//! Procedural village generation for protocol 113.
//!
//! Inspired by Java `MapGenVillage` / `StructureVillagePieces`: a well at the
//! centre, a cross of roads and buildings placed along them. Pieces are
//! planned with bounding boxes (nothing overlaps) and every write stays inside
//! the 3x3 population workspace.

use super::block_access::{is_liquid, GenWorld};
use super::java_random::JavaRandom;
use crate::blocks::ids::*;

const REGION_CHUNKS: i32 = 32;
const SEPARATION_CHUNKS: i32 = 8;
const VILLAGE_SALT: i64 = 10_387_312;
/// Margin kept from the edge of the 3x3 population workspace.
const WORKSPACE_MARGIN: i32 = 2;
const MAX_BUILDINGS: usize = 9;
/// Highest terrain spread a building may sit on.
const MAX_BUILDING_SLOPE: i32 = 4;
/// Highest terrain spread a road may cross.
const MAX_ROAD_SLOPE: i32 = 6;
/// Head room cleared above a building floor.
const MAX_CLEARANCE: i32 = 12;

fn floor_div(value: i32, divisor: i32) -> i32 {
    let q = value / divisor;
    if (value % divisor != 0) && ((value < 0) != (divisor < 0)) {
        q - 1
    } else {
        q
    }
}

fn region_random(seed: i64, region_x: i32, region_z: i32) -> JavaRandom {
    JavaRandom::new(
        (region_x as i64)
            .wrapping_mul(341_873_128_712)
            .wrapping_add((region_z as i64).wrapping_mul(132_897_987_541))
            .wrapping_add(seed)
            .wrapping_add(VILLAGE_SALT),
    )
}

/// RNG positioned after the start-coordinate draws when this chunk is the
/// village start chunk.
fn start_random(seed: i64, chunk_x: i32, chunk_z: i32) -> Option<JavaRandom> {
    let region_x = floor_div(chunk_x, REGION_CHUNKS);
    let region_z = floor_div(chunk_z, REGION_CHUNKS);
    let mut random = region_random(seed, region_x, region_z);
    let start_x =
        region_x * REGION_CHUNKS + random.next_int_bounded(REGION_CHUNKS - SEPARATION_CHUNKS);
    let start_z =
        region_z * REGION_CHUNKS + random.next_int_bounded(REGION_CHUNKS - SEPARATION_CHUNKS);
    ((chunk_x, chunk_z) == (start_x, start_z)).then_some(random)
}

#[derive(Clone, Copy)]
struct Palette {
    wall: (u8, u8),
    roof: (u8, u8),
    foundation: (u8, u8),
    log: (u8, u8),
    floor: (u8, u8),
    path: (u8, u8),
}

fn palette_for(biome: super::biome::Biome) -> Palette {
    match biome.base_id() {
        2 => Palette {
            wall: (SANDSTONE, 0),
            roof: (SANDSTONE, 0),
            foundation: (SANDSTONE, 0),
            log: (LOG, WOOD_OAK),
            floor: (SANDSTONE, 0),
            path: (SANDSTONE, 0),
        },
        5 => Palette {
            wall: (PLANKS, WOOD_SPRUCE),
            roof: (PLANKS, WOOD_SPRUCE),
            foundation: (COBBLESTONE, 0),
            log: (LOG, WOOD_SPRUCE),
            floor: (PLANKS, WOOD_SPRUCE),
            path: (GRASS_PATH, 0),
        },
        35 => Palette {
            wall: (PLANKS, WOOD_ACACIA),
            roof: (PLANKS, WOOD_ACACIA),
            foundation: (LOG2, WOOD_ACACIA),
            log: (LOG2, WOOD_ACACIA),
            floor: (PLANKS, WOOD_ACACIA),
            path: (GRASS_PATH, 0),
        },
        _ => Palette {
            wall: (PLANKS, WOOD_OAK),
            roof: (PLANKS, WOOD_OAK),
            foundation: (COBBLESTONE, 0),
            log: (LOG, WOOD_OAK),
            floor: (PLANKS, WOOD_OAK),
            path: (GRASS_PATH, 0),
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Well,
    Road,
    Lamp,
    Home,
    Library,
    Butcher,
    Smith,
    Church,
    Tower,
    Pen,
    Farm(u8),
}

impl Kind {
    /// `(width, depth)` of the footprint, door wall included.
    fn size(self) -> (i32, i32) {
        match self {
            Self::Well => (5, 5),
            Self::Road | Self::Lamp => (1, 1),
            Self::Home | Self::Butcher => (5, 5),
            Self::Library => (7, 6),
            Self::Smith => (6, 6),
            Self::Church => (6, 9),
            Self::Tower => (4, 4),
            Self::Pen => (6, 5),
            Self::Farm(_) => (7, 5),
        }
    }
}

/// Door facing: 0 north (-z), 1 east (+x), 2 south (+z), 3 west (-x).
#[derive(Clone, Copy, Debug)]
struct Piece {
    kind: Kind,
    min_x: i32,
    min_z: i32,
    width: i32,
    depth: i32,
    /// Floor level for buildings; unused for roads.
    y: i32,
    facing: u8,
    door_x: i32,
    door_z: i32,
}

impl Piece {
    fn max_x(&self) -> i32 {
        self.min_x + self.width - 1
    }

    fn max_z(&self) -> i32 {
        self.min_z + self.depth - 1
    }

    fn intersects(&self, other: &Piece) -> bool {
        self.min_x <= other.max_x()
            && self.max_x() >= other.min_x
            && self.min_z <= other.max_z()
            && self.max_z() >= other.min_z
    }
}

#[derive(Clone, Copy)]
struct Bounds {
    min_x: i32,
    max_x: i32,
    min_z: i32,
    max_z: i32,
}

impl Bounds {
    fn contains(&self, piece: &Piece) -> bool {
        piece.min_x >= self.min_x
            && piece.max_x() <= self.max_x
            && piece.min_z >= self.min_z
            && piece.max_z() <= self.max_z
    }
}

fn ground(world: &impl GenWorld, x: i32, z: i32) -> i32 {
    world.column_height(x, z).clamp(1, world.world_height() - 1)
}

/// Ground height range of an area, `None` when it is too steep or wet.
fn buildable_area(
    world: &impl GenWorld,
    min_x: i32,
    min_z: i32,
    width: i32,
    depth: i32,
    max_slope: i32,
) -> Option<(i32, i32)> {
    let mut lo = i32::MAX;
    let mut hi = i32::MIN;
    for x in min_x..min_x + width {
        for z in min_z..min_z + depth {
            let g = ground(world, x, z);
            // Reject water/lava surfaces (the block below the first air).
            if is_liquid(world.id(x, g - 1, z)) || is_liquid(world.id(x, g - 2, z)) {
                return None;
            }
            lo = lo.min(g);
            hi = hi.max(g);
        }
    }
    (hi - lo <= max_slope).then_some((lo, hi))
}

fn try_add(pieces: &mut Vec<Piece>, piece: Piece, bounds: &Bounds) -> bool {
    if !bounds.contains(&piece) {
        return false;
    }
    if pieces.iter().any(|p| p.intersects(&piece)) {
        return false;
    }
    pieces.push(piece);
    true
}

/// A road rectangle from the well edge outwards.
fn road_piece(start_x: i32, start_z: i32, dir: (i32, i32), length: i32) -> Piece {
    let (dx, dz) = dir;
    let min_x = if dx == 0 {
        start_x - 1
    } else {
        start_x.min(start_x + dx * length)
    };
    let min_z = if dz == 0 {
        start_z - 1
    } else {
        start_z.min(start_z + dz * length)
    };
    let width = if dx == 0 { 3 } else { length + 1 };
    let depth = if dz == 0 { 3 } else { length + 1 };
    Piece {
        kind: Kind::Road,
        min_x,
        min_z,
        width,
        depth,
        y: 0,
        facing: 0,
        door_x: 0,
        door_z: 0,
    }
}

/// Footprint for a building whose door is at `(door_x, door_z)` and faces
/// `facing` (towards the road).
fn building_piece(kind: Kind, door_x: i32, door_z: i32, facing: u8, y: i32) -> Piece {
    let (width, depth) = kind.size();
    let (min_x, min_z) = match facing {
        // Door faces north: body extends south of the door.
        0 => (door_x - width / 2, door_z),
        // Door faces east: body extends west.
        1 => (door_x - width + 1, door_z - depth / 2),
        // Door faces south: body extends north.
        2 => (door_x - width / 2, door_z - depth + 1),
        // Door faces west: body extends east.
        _ => (door_x, door_z - depth / 2),
    };
    Piece {
        kind,
        min_x,
        min_z,
        width,
        depth,
        y,
        facing,
        door_x,
        door_z,
    }
}

fn random_kind(random: &mut JavaRandom) -> Kind {
    match random.next_int_bounded(12) {
        0 | 1 => Kind::Farm(if random.next_boolean() {
            WHEAT
        } else {
            CARROTS
        }),
        2 => Kind::Library,
        3 => Kind::Butcher,
        4 => Kind::Smith,
        5 => Kind::Church,
        6 => Kind::Tower,
        7 => Kind::Pen,
        _ => Kind::Home,
    }
}

fn plan(
    world: &impl GenWorld,
    random: &mut JavaRandom,
    x: i32,
    z: i32,
    bounds: Bounds,
) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let well_y = ground(world, x, z);
    // A well on a cliff or in water would look broken; skip the village.
    if buildable_area(world, x - 2, z - 2, 5, 5, 4).is_none() {
        return Vec::new();
    }
    pieces.push(Piece {
        kind: Kind::Well,
        min_x: x - 2,
        min_z: z - 2,
        width: 5,
        depth: 5,
        y: well_y,
        facing: 0,
        door_x: x,
        door_z: z,
    });

    let mut buildings = 0usize;
    for dir in [(0i32, -1i32), (1, 0), (0, 1), (-1, 0)] {
        let (dx, dz) = dir;
        let length = 5 + random.next_int_bounded(8);
        let road = road_piece(x + dx * 3, z + dz * 3, dir, length);
        if buildable_area(
            world,
            road.min_x,
            road.min_z,
            road.width,
            road.depth,
            MAX_ROAD_SLOPE,
        )
        .is_none()
        {
            continue;
        }
        if !try_add(&mut pieces, road, &bounds) {
            continue;
        }

        // Buildings along the road, on one or both sides.
        let slots = length.max(1);
        let mut d = 2;
        while d < slots && buildings < MAX_BUILDINGS {
            let first = if random.next_boolean() { 1 } else { -1 };
            for side in [first, -first] {
                if buildings >= MAX_BUILDINGS {
                    break;
                }
                if side == -first && random.next_int_bounded(2) == 0 {
                    continue;
                }
                let (door_x, door_z, facing) = if dx == 0 {
                    (x + side * 2, z + dz * (3 + d), if side > 0 { 3 } else { 1 })
                } else {
                    (x + dx * (3 + d), z + side * 2, if side > 0 { 0 } else { 2 })
                };
                let kind = random_kind(random);
                let Some((lo, hi)) = buildable_area_after(world, kind, door_x, door_z, facing)
                else {
                    continue;
                };
                let y = ((lo + hi) / 2).clamp(lo, hi);
                let piece = building_piece(kind, door_x, door_z, facing, y);
                if try_add(&mut pieces, piece, &bounds) {
                    buildings += 1;
                }
            }
            d += 3 + random.next_int_bounded(3);
        }

        // A building closing the far end of the arm.
        if buildings < MAX_BUILDINGS && random.next_int_bounded(3) != 0 {
            let (door_x, door_z) = (x + dx * (3 + length + 1), z + dz * (3 + length + 1));
            let facing = match dir {
                (0, -1) => 2,
                (1, 0) => 3,
                (0, 1) => 0,
                _ => 1,
            };
            let kind = random_kind(random);
            if let Some((lo, hi)) = buildable_area_after(world, kind, door_x, door_z, facing) {
                let y = ((lo + hi) / 2).clamp(lo, hi);
                if try_add(
                    &mut pieces,
                    building_piece(kind, door_x, door_z, facing, y),
                    &bounds,
                ) {
                    buildings += 1;
                }
            }
        }
    }

    // Side branches make the layout less cross-like.
    for dir in [(0i32, -1i32), (1, 0), (0, 1), (-1, 0)] {
        if random.next_int_bounded(2) == 0 {
            continue;
        }
        let (dx, dz) = dir;
        let along = 2 + random.next_int_bounded(6);
        let branch_len = 3 + random.next_int_bounded(4);
        let side = if random.next_boolean() { 1 } else { -1 };
        let (bx, bz) = (
            x + dx * (3 + along) + if dx == 0 { side * 2 } else { 0 },
            z + dz * (3 + along) + if dz == 0 { side * 2 } else { 0 },
        );
        let (bdx, bdz) = if dx == 0 { (side, 0) } else { (0, side) };
        let branch = road_piece(bx, bz, (bdx, bdz), branch_len);
        if buildable_area(
            world,
            branch.min_x,
            branch.min_z,
            branch.width,
            branch.depth,
            MAX_ROAD_SLOPE,
        )
        .is_none()
        {
            continue;
        }
        try_add(&mut pieces, branch, &bounds);
    }

    // A few lamp posts along the main cross.
    for (dx, dz) in [(1i32, 1i32), (-1, 1), (1, -1), (-1, -1)] {
        if random.next_int_bounded(3) != 0 {
            continue;
        }
        let lx = x + dx * (4 + random.next_int_bounded(5));
        let lz = z + dz * (4 + random.next_int_bounded(5));
        let lamp = Piece {
            kind: Kind::Lamp,
            min_x: lx,
            min_z: lz,
            width: 1,
            depth: 1,
            y: ground(world, lx, lz),
            facing: 0,
            door_x: lx,
            door_z: lz,
        };
        try_add(&mut pieces, lamp, &bounds);
    }

    pieces
}

fn buildable_area_after(
    world: &impl GenWorld,
    kind: Kind,
    door_x: i32,
    door_z: i32,
    facing: u8,
) -> Option<(i32, i32)> {
    let (width, depth) = kind.size();
    let piece = building_piece(kind, door_x, door_z, facing, 0);
    debug_assert_eq!((piece.width, piece.depth), (width, depth));
    buildable_area(
        world,
        piece.min_x,
        piece.min_z,
        width,
        depth,
        MAX_BUILDING_SLOPE,
    )
}

/// Generate the village whose start chunk is `(chunk_x, chunk_z)`.
pub fn generate_village(world: &mut impl GenWorld, seed: i64, chunk_x: i32, chunk_z: i32) -> bool {
    let biome = world.biome(chunk_x * 16 + 8, chunk_z * 16 + 8);
    // `MapGenVillage.VILLAGE_SPAWN_BIOMES`: plains, desert, taiga, savanna.
    if !matches!(biome.id(), 1 | 2 | 5 | 35) {
        return false;
    }
    let Some(mut random) = start_random(seed, chunk_x, chunk_z) else {
        return false;
    };
    let palette = palette_for(biome);
    let x = chunk_x * 16 + 2 + random.next_int_bounded(12);
    let z = chunk_z * 16 + 2 + random.next_int_bounded(12);
    let bounds = Bounds {
        min_x: chunk_x * 16 - 16 + WORKSPACE_MARGIN,
        max_x: chunk_x * 16 + 31 - WORKSPACE_MARGIN,
        min_z: chunk_z * 16 - 16 + WORKSPACE_MARGIN,
        max_z: chunk_z * 16 + 31 - WORKSPACE_MARGIN,
    };

    let pieces = plan(world, &mut random, x, z, bounds);
    if pieces.is_empty() {
        return false;
    }
    for piece in &pieces {
        build(world, piece, palette, &mut random);
    }
    true
}

fn build(world: &mut impl GenWorld, piece: &Piece, palette: Palette, random: &mut JavaRandom) {
    match piece.kind {
        Kind::Well => build_well(world, piece, palette),
        Kind::Road => build_road(world, piece, palette),
        Kind::Lamp => build_lamp(world, piece),
        Kind::Farm(crop) => build_farm(world, piece, palette, crop),
        Kind::Pen => build_pen(world, piece, palette),
        _ => build_house(world, piece, palette, random),
    }
}

fn clear_column(world: &mut impl GenWorld, x: i32, z: i32, from: i32, to: i32) {
    for y in from..=to {
        world.set_block(x, y, z, AIR, 0);
    }
}

fn build_road(world: &mut impl GenWorld, piece: &Piece, palette: Palette) {
    let along_x = piece.width > piece.depth;
    for x in piece.min_x..=piece.max_x() {
        for z in piece.min_z..=piece.max_z() {
            let g = ground(world, x, z);
            // Ramp towards higher neighbours so the road stays walkable.
            let (n1, n2) = if along_x {
                (ground(world, x - 1, z), ground(world, x + 1, z))
            } else {
                (ground(world, x, z - 1), ground(world, x, z + 1))
            };
            let top = g.max(n1).max(n2).min(g + 2);
            for y in g..=top {
                world.set_block(x, y, z, palette.path.0, palette.path.1);
            }
            world.set_block(x, g - 1, z, DIRT, 0);
            clear_column(world, x, z, top + 1, top + 4);
        }
    }
}

fn build_well(world: &mut impl GenWorld, piece: &Piece, palette: Palette) {
    let (x, z, y) = (piece.door_x, piece.door_z, piece.y);
    // Stone ring around a water shaft that extends into the ground, like the
    // vanilla Well piece (walls one block thick, water inside).
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            let border = dx.abs() == 2 || dz.abs() == 2;
            for dy in -3..=1 {
                world.set_block(
                    x + dx,
                    y + dy,
                    z + dz,
                    if border { palette.foundation.0 } else { WATER },
                    0,
                );
            }
            clear_column(world, x + dx, z + dz, y + 2, y + 5);
        }
    }
    // Corner posts carry the roof.
    for (dx, dz) in [(-2, -2), (2, -2), (-2, 2), (2, 2)] {
        for dy in 2..=3 {
            world.set_block(x + dx, y + dy, z + dz, FENCE, palette.log.1);
        }
    }
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            world.set_block(x + dx, y + 4, z + dz, palette.roof.0, palette.roof.1);
        }
    }
    world.set_block(x, y + 5, z, TORCH, 0);
}

fn build_lamp(world: &mut impl GenWorld, piece: &Piece) {
    let (x, z, y) = (piece.min_x, piece.min_z, piece.y);
    clear_column(world, x, z, y + 1, y + 3);
    world.set_block(x, y, z, COBBLESTONE, 0);
    world.set_block(x, y + 1, z, FENCE, 0);
    world.set_block(x, y + 2, z, FENCE, 0);
    world.set_block(x, y + 3, z, TORCH, 0);
}

/// Fenced animal pen with a water trough and hay.
fn build_pen(world: &mut impl GenWorld, piece: &Piece, palette: Palette) {
    let y = piece.y;
    for x in piece.min_x..=piece.max_x() {
        for z in piece.min_z..=piece.max_z() {
            clear_column(world, x, z, y + 1, y + 4);
            world.set_block(x, y, z, palette.foundation.0, 0);
            let edge_x = x == piece.min_x || x == piece.max_x();
            let edge_z = z == piece.min_z || z == piece.max_z();
            if edge_x || edge_z {
                if (x, z) == (piece.door_x, piece.door_z) {
                    world.set_block(x, y + 1, z, FENCE_GATE, piece.facing);
                } else {
                    world.set_block(x, y + 1, z, FENCE, palette.log.1);
                }
                continue;
            }
            if x == piece.min_x + 1 && z == piece.min_z + 1 {
                world.set_block(x, y, z, WATER, 0);
            } else if x == piece.max_x() - 1 && z == piece.max_z() - 1 {
                world.set_block(x, y + 1, z, HAY_BLOCK, 0);
            }
        }
    }
}

fn build_farm(world: &mut impl GenWorld, piece: &Piece, palette: Palette, crop: u8) {
    let y = piece.y;
    for x in piece.min_x..=piece.max_x() {
        for z in piece.min_z..=piece.max_z() {
            clear_column(world, x, z, y + 1, y + 4);
            world.set_block(x, y, z, palette.foundation.0, 0);
            let edge_x = x == piece.min_x || x == piece.max_x();
            let edge_z = z == piece.min_z || z == piece.max_z();
            if edge_x || edge_z {
                world.set_block(x, y + 1, z, LOG, palette.log.1);
                continue;
            }
            let middle = z == piece.min_z + piece.depth / 2;
            if middle {
                world.set_block(x, y, z, WATER, 0);
            } else {
                world.set_block(x, y, z, FARMLAND, 0);
                world.set_block(x, y + 1, z, crop, 7);
            }
        }
    }
}

fn build_house(
    world: &mut impl GenWorld,
    piece: &Piece,
    palette: Palette,
    random: &mut JavaRandom,
) {
    let (x0, z0) = (piece.min_x, piece.min_z);
    let (x1, z1) = (piece.max_x(), piece.max_z());
    let y = piece.y;
    let wall_height = match piece.kind {
        Kind::Church => 6,
        Kind::Tower => 8,
        _ => 3,
    };

    // Foundation down to the terrain and clearance above.
    for x in x0..=x1 {
        for z in z0..=z1 {
            let g = ground(world, x, z);
            if g < y {
                for fy in g..y {
                    world.set_block(x, fy, z, palette.foundation.0, palette.foundation.1);
                }
            }
            clear_column(world, x, z, y + 1, y + wall_height + MAX_CLEARANCE / 2);
            world.set_block(x, y, z, palette.floor.0, palette.floor.1);
        }
    }

    // Framed walls with windows.
    for x in x0..=x1 {
        for z in z0..=z1 {
            let edge_x = x == x0 || x == x1;
            let edge_z = z == z0 || z == z1;
            if !edge_x && !edge_z {
                continue;
            }
            let corner = edge_x && edge_z;
            for dy in 1..=wall_height {
                let window = dy == 2
                    && !corner
                    && (((edge_z) && (x - x0) % 2 == 0) || ((edge_x) && (z - z0) % 2 == 0));
                let state = if corner {
                    palette.log
                } else if window {
                    (GLASS_PANE, 0)
                } else {
                    palette.wall
                };
                world.set_block(x, y + dy, z, state.0, state.1);
            }
        }
    }

    // Gabled roof along the longer axis.
    let along_x = piece.width >= piece.depth;
    let across = if along_x { piece.depth } else { piece.width };
    let layers = (across / 2).max(1);
    for layer in 0..=layers {
        let ry = y + wall_height + 1 + layer;
        if along_x {
            let za = z0 + layer;
            let zb = z1 - layer;
            if za > zb {
                break;
            }
            for x in x0..=x1 {
                world.set_block(x, ry, za, palette.roof.0, palette.roof.1);
                world.set_block(x, ry, zb, palette.roof.0, palette.roof.1);
            }
        } else {
            let xa = x0 + layer;
            let xb = x1 - layer;
            if xa > xb {
                break;
            }
            for z in z0..=z1 {
                world.set_block(xa, ry, z, palette.roof.0, palette.roof.1);
                world.set_block(xb, ry, z, palette.roof.0, palette.roof.1);
            }
        }
    }

    // Door on the road-facing wall.
    let (door_x, door_z) = (piece.door_x, piece.door_z);
    let door_meta = piece.facing;
    world.set_block(door_x, y + 1, door_z, WOODEN_DOOR, door_meta);
    // The upper half carries the hinge/top flag only (Bedrock wire format).
    world.set_block(door_x, y + 2, door_z, WOODEN_DOOR, 8);
    // Threshold outside the door.
    let (ox, oz) = match piece.facing {
        0 => (0, -1),
        1 => (1, 0),
        2 => (0, 1),
        _ => (-1, 0),
    };
    let outside = ground(world, door_x + ox, door_z + oz);
    world.set_block(door_x + ox, outside, door_z + oz, GRASS_PATH, 0);

    // Furnish.
    let cx = (x0 + x1) / 2;
    let cz = (z0 + z1) / 2;
    match piece.kind {
        Kind::Home => {
            world.set_block(x0 + 1, y + 1, z1 - 1, BED, 0);
            world.set_block(x0 + 2, y + 1, z1 - 1, BED, 8);
            world.set_block(x1 - 1, y + 1, z1 - 1, CRAFTING_TABLE, 0);
            world.set_block(x0 + 1, y + 1, z0 + 1, TORCH, 0);
        }
        Kind::Library => {
            for x in x0 + 1..x1 {
                for z in z0 + 1..z1 {
                    if (x - x0) % 2 == 1 && (z - z0) % 2 == 1 {
                        world.set_block(x, y + 1, z, BOOKSHELF, 0);
                    }
                }
            }
            world.set_block(cx, y + 1, cz, PLANKS, palette.wall.1);
            world.set_block(cx, y + 1, cz + 1, TORCH, 0);
        }
        Kind::Butcher => {
            world.set_block(x0 + 1, y + 1, z0 + 1, FURNACE, 0);
            world.set_block(x1 - 1, y + 1, z1 - 1, CHEST, 0);
            world.set_block(cx, y + 1, cz, FENCE, 0);
        }
        Kind::Smith => {
            world.set_block(x0 + 1, y + 1, z0 + 1, FURNACE, 0);
            world.set_block(x1 - 1, y + 1, z0 + 1, FURNACE, 0);
            world.set_block(cx, y + 1, cz, CHEST, 0);
            world.set_block(x0 + 1, y + 1, z1 - 1, LAVA, 0);
        }
        Kind::Church => {
            // Central aisle and a small bell tower at the far end.
            for z in z0 + 1..z1 {
                world.set_block(cx, y + 1, z, AIR, 0);
            }
            world.set_block(cx, y + wall_height + 1, cz, TORCH, 0);
            world.set_block(x0 + 1, y + 1, z1 - 1, TORCH, 0);
            world.set_block(x1 - 1, y + 1, z1 - 1, TORCH, 0);
        }
        _ => {
            world.set_block(x0 + 1, y + 1, z0 + 1, TORCH, 0);
            let _ = random;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worldgen::biome::Biome;
    use std::collections::HashMap;

    struct MockWorld {
        blocks: HashMap<(i32, i32, i32), (u8, u8)>,
        surface: i32,
    }

    impl MockWorld {
        fn flat(surface: i32) -> Self {
            Self {
                blocks: HashMap::new(),
                surface,
            }
        }
    }

    impl GenWorld for MockWorld {
        fn sea_level(&self) -> i32 {
            63
        }
        fn world_height(&self) -> i32 {
            256
        }
        fn block(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
            self.blocks.get(&(x, y, z)).copied().unwrap_or({
                if y < self.surface {
                    (STONE, 0)
                } else {
                    (AIR, 0)
                }
            })
        }
        fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8, meta: u8) {
            self.blocks.insert((x, y, z), (id, meta));
        }
        fn biome(&self, _x: i32, _z: i32) -> Biome {
            Biome::PLAINS
        }
    }

    fn village_start(seed: i64) -> (i32, i32) {
        (-64..64)
            .flat_map(|x| (-64..64).map(move |z| (x, z)))
            .find(|&(x, z)| start_random(seed, x, z).is_some())
            .expect("seed must have a village start")
    }

    #[test]
    fn random_kind_includes_special_buildings() {
        let mut random = JavaRandom::new(7);
        let (mut tower, mut pen) = (false, false);
        for _ in 0..500 {
            match random_kind(&mut random) {
                Kind::Tower => tower = true,
                Kind::Pen => pen = true,
                _ => {}
            }
        }
        assert!(tower && pen, "tower={tower} pen={pen}");
    }

    #[test]
    fn village_generation_is_deterministic() {
        let seed = 1234;
        let (cx, cz) = village_start(seed);
        let mut first = MockWorld::flat(64);
        let mut second = MockWorld::flat(64);
        assert!(generate_village(&mut first, seed, cx, cz));
        assert!(generate_village(&mut second, seed, cx, cz));
        assert_eq!(first.blocks, second.blocks);
        assert!(!first.blocks.is_empty());
    }

    #[test]
    fn village_contains_expected_structures() {
        let seed = 1234;
        let (cx, cz) = village_start(seed);
        let mut world = MockWorld::flat(64);
        assert!(generate_village(&mut world, seed, cx, cz));
        let has = |id: u8| world.blocks.values().any(|(b, _)| *b == id);
        assert!(has(WATER), "well water");
        assert!(has(GRASS_PATH), "roads");
        assert!(has(PLANKS), "house walls/roofs");
        assert!(has(WOODEN_DOOR), "house doors");
        assert!(has(FARMLAND), "farms");
    }

    #[test]
    fn planned_pieces_do_not_overlap_and_stay_in_bounds() {
        let seed = 99;
        let (cx, cz) = village_start(seed);
        let world = MockWorld::flat(64);
        let mut random = start_random(seed, cx, cz).unwrap();
        let x = cx * 16 + 2 + random.next_int_bounded(12);
        let z = cz * 16 + 2 + random.next_int_bounded(12);
        let bounds = Bounds {
            min_x: cx * 16 - 16 + WORKSPACE_MARGIN,
            max_x: cx * 16 + 31 - WORKSPACE_MARGIN,
            min_z: cz * 16 - 16 + WORKSPACE_MARGIN,
            max_z: cz * 16 + 31 - WORKSPACE_MARGIN,
        };
        let pieces = plan(&world, &mut random, x, z, bounds);
        assert!(pieces.len() > 4);
        for (i, a) in pieces.iter().enumerate() {
            assert!(bounds.contains(a), "piece {i} outside bounds: {a:?}");
            for b in &pieces[i + 1..] {
                assert!(!a.intersects(b), "pieces overlap: {a:?} vs {b:?}");
            }
        }
    }

    #[test]
    fn village_requires_a_candidate_biome_and_start() {
        let mut world = MockWorld::flat(64);
        // Not a start chunk.
        assert!(!generate_village(&mut world, 1234, 0, 0));
    }
}
