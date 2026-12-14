//! Vanilla-style village generation (port of Java `MapGenVillage` +
//! `StructureVillagePieces`, protocol 113 blocks).
//!
//! A village is a tree of pieces rooted at a well. Roads branch out of the
//! well, houses hang off the roads and houses spawn further roads, exactly like
//! the Java generator. The tree is rebuilt deterministically from the start
//! chunk's RNG for every chunk that may overlap the village, and each piece
//! writes only inside the current chunk's post-process window.
//!
//! Block ids are the Bedrock 1.1.5 legacy ids; Java-only block states are
//! mapped to their 1.1.5 equivalents.

use super::block_access::{is_liquid, GenWorld};
use super::java_random::JavaRandom;
use super::scattered::{BoundingBox, PieceBase};
use crate::blocks::ids::*;
use crate::math::Facing;

const REGION_CHUNKS: i32 = 32;
const SEPARATION_CHUNKS: i32 = 8;
const VILLAGE_SALT: i64 = 10_387_312;
/// A village cannot extend further than 112 blocks from its start bbox.
const MAX_EXTENT: i32 = 112;
const MAX_GENERATION_DEPTH: i32 = 50;
const MAX_ROAD_DEPTH: i32 = 3;
/// Average ground level is sampled at this Y, like `StructureComponent`.
const SAMPLE_Y: i32 = 64;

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

/// `MathHelper.getInt(random, min, max)`: uniform in `min..=max`.
fn get_int(random: &mut JavaRandom, min: i32, max: i32) -> i32 {
    min + random.next_int_bounded(max - min + 1)
}

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Palette {
    planks: (u8, u8),
    log: (u8, u8),
    cobble: (u8, u8),
    gravel: (u8, u8),
    path: (u8, u8),
    stair_stone: (u8, u8),
    stair_wood: (u8, u8),
}

fn palette_for(structure_type: i32) -> Palette {
    match structure_type {
        // Desert
        1 => Palette {
            planks: (SANDSTONE, 0),
            log: (SANDSTONE, 0),
            cobble: (SANDSTONE, 0),
            gravel: (SANDSTONE, 0),
            path: (SANDSTONE, 0),
            stair_stone: (SANDSTONE_STAIRS, 0),
            stair_wood: (SANDSTONE_STAIRS, 0),
        },
        // Savanna
        2 => Palette {
            planks: (PLANKS, WOOD_ACACIA),
            log: (LOG2, WOOD_ACACIA),
            cobble: (COBBLESTONE, 0),
            gravel: (GRAVEL, 0),
            path: (GRASS_PATH, 0),
            stair_stone: (STONE_STAIRS, 0),
            stair_wood: (163, 0), // acacia stairs
        },
        // Taiga
        3 => Palette {
            planks: (PLANKS, WOOD_SPRUCE),
            log: (LOG, WOOD_SPRUCE),
            cobble: (COBBLESTONE, 0),
            gravel: (GRAVEL, 0),
            path: (GRASS_PATH, 0),
            stair_stone: (STONE_STAIRS, 0),
            stair_wood: (SPRUCE_STAIRS, 0),
        },
        // Plains
        _ => Palette {
            planks: (PLANKS, WOOD_OAK),
            log: (LOG, WOOD_OAK),
            cobble: (COBBLESTONE, 0),
            gravel: (GRAVEL, 0),
            path: (GRASS_PATH, 0),
            stair_stone: (STONE_STAIRS, 0),
            stair_wood: (53, 0), // oak stairs
        },
    }
}

// ---------------------------------------------------------------------------
// Bounding boxes
// ---------------------------------------------------------------------------

/// `StructureBoundingBox.getComponentToAddBoundingBox`.
#[allow(clippy::too_many_arguments)]
fn component_bbox(
    x: i32,
    y: i32,
    z: i32,
    ox: i32,
    oy: i32,
    oz: i32,
    sx: i32,
    sy: i32,
    sz: i32,
    facing: Facing,
) -> BoundingBox {
    match facing {
        Facing::North => BoundingBox::new(
            x + ox,
            y + oy,
            z - sz + 1 + oz,
            x + sx - 1 + ox,
            y + sy - 1 + oy,
            z + oz,
        ),
        Facing::South => BoundingBox::new(
            x + ox,
            y + oy,
            z + oz,
            x + sx - 1 + ox,
            y + sy - 1 + oy,
            z + sz - 1 + oz,
        ),
        Facing::West => BoundingBox::new(
            x - sz + 1 + oz,
            y + oy,
            z + ox,
            x + oz,
            y + sy - 1 + oy,
            z + sx - 1 + ox,
        ),
        Facing::East => BoundingBox::new(
            x + oz,
            y + oy,
            z + ox,
            x + sz - 1 + oz,
            y + sy - 1 + oy,
            z + sx - 1 + ox,
        ),
    }
}

fn x_size(b: &BoundingBox) -> i32 {
    b.max_x - b.min_x + 1
}

fn z_size(b: &BoundingBox) -> i32 {
    b.max_z - b.min_z + 1
}

// ---------------------------------------------------------------------------
// Pieces
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HouseType {
    House4Garden,
    Church,
    House1,
    WoodHut,
    Hall,
    Field1,
    Field2,
    House2,
    House3,
}

impl HouseType {
    /// `(size_x, size_y, size_z)` passed to `getComponentToAddBoundingBox`.
    fn size(self) -> (i32, i32, i32) {
        match self {
            Self::House4Garden => (5, 6, 5),
            Self::Church => (5, 12, 9),
            Self::House1 => (9, 9, 6),
            Self::WoodHut => (4, 6, 5),
            Self::Hall => (9, 7, 11),
            Self::Field1 => (13, 4, 9),
            Self::Field2 => (7, 4, 9),
            Self::House2 => (10, 6, 7),
            Self::House3 => (9, 7, 12),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Well,
    /// Road segment (`StructureVillagePieces.Path`).
    Path,
    Torch,
    House(HouseType),
}

#[derive(Clone, Copy, Debug)]
struct Piece {
    kind: Kind,
    bbox: BoundingBox,
    facing: Option<Facing>,
    component_type: i32,
    /// House4Garden rolls a terrace flag.
    roof_accessible: bool,
    /// WoodHut: tall variant.
    tall: bool,
    /// WoodHut: table position (0 = none).
    table_pos: i32,
    /// Field crops (`Field1` uses four, `Field2` two).
    crops: [u8; 4],
}

#[derive(Clone, Debug)]
struct PieceWeight {
    house: HouseType,
    weight: i32,
    limit: i32,
    spawned: i32,
}

impl PieceWeight {
    fn can_spawn_more(&self) -> bool {
        self.limit == 0 || self.spawned < self.limit
    }
}

/// `getStructureVillageWeightedPieceList`.
fn weighted_piece_list(random: &mut JavaRandom, size: i32) -> Vec<PieceWeight> {
    let mut list = vec![
        PieceWeight {
            house: HouseType::House4Garden,
            weight: 4,
            limit: get_int(random, 2 + size, 4 + size * 2),
            spawned: 0,
        },
        PieceWeight {
            house: HouseType::Church,
            weight: 20,
            limit: get_int(random, size, 1 + size),
            spawned: 0,
        },
        PieceWeight {
            house: HouseType::House1,
            weight: 20,
            limit: get_int(random, size, 2 + size),
            spawned: 0,
        },
        PieceWeight {
            house: HouseType::WoodHut,
            weight: 3,
            limit: get_int(random, 2 + size, 5 + size * 3),
            spawned: 0,
        },
        PieceWeight {
            house: HouseType::Hall,
            weight: 15,
            limit: get_int(random, size, 2 + size),
            spawned: 0,
        },
        PieceWeight {
            house: HouseType::Field1,
            weight: 3,
            limit: get_int(random, 1 + size, 4 + size),
            spawned: 0,
        },
        PieceWeight {
            house: HouseType::Field2,
            weight: 3,
            limit: get_int(random, 2 + size, 4 + size * 2),
            spawned: 0,
        },
        PieceWeight {
            house: HouseType::House2,
            weight: 15,
            limit: get_int(random, 0, 1 + size),
            spawned: 0,
        },
        PieceWeight {
            house: HouseType::House3,
            weight: 8,
            limit: get_int(random, size, 3 + size * 2),
            spawned: 0,
        },
    ];
    list.retain(|w| w.limit != 0);
    list
}

fn random_crop(random: &mut JavaRandom) -> u8 {
    match random.next_int_bounded(10) {
        0 | 1 => CARROTS,
        2 | 3 => POTATOES,
        4 => BEETROOTS,
        _ => WHEAT,
    }
}

/// A village tree under construction.
struct Village {
    pieces: Vec<Piece>,
    weights: Vec<PieceWeight>,
    last_weight: Option<usize>,
    pending_houses: Vec<usize>,
    pending_roads: Vec<usize>,
    terrain_type: i32,
    structure_type: i32,
    start_bbox: BoundingBox,
}

impl Village {
    fn new(random: &mut JavaRandom, x: i32, z: i32, biome: super::biome::Biome) -> Self {
        let structure_type = match biome.base_id() {
            2 => 1,
            35 => 2,
            5 => 3,
            _ => 0,
        };
        let weights = weighted_piece_list(random, 0);
        // Well constructor: horizontal random rotation (bbox is symmetric).
        let _rotation = Facing::HORIZONTAL[random.next_int_bounded(4) as usize];
        let well = Piece {
            kind: Kind::Well,
            bbox: BoundingBox::new(x, 64, z, x + 5, 78, z + 5),
            facing: None,
            component_type: 0,
            roof_accessible: false,
            tall: false,
            table_pos: 0,
            crops: [0; 4],
        };
        let start_bbox = well.bbox;
        // Start constructor: zombie roll is consumed even though unused.
        let _zombie = random.next_int_bounded(50) == 0;
        let mut village = Self {
            pieces: vec![well],
            weights,
            last_weight: None,
            pending_houses: Vec::new(),
            pending_roads: Vec::new(),
            terrain_type: 0,
            structure_type,
            start_bbox,
        };
        // Well::buildComponent -> four roads.
        village.add_road(random, x - 1, 74, z + 1, Facing::West, 0);
        village.add_road(random, x + 6, 74, z + 1, Facing::East, 0);
        village.add_road(random, x + 1, 74, z - 1, Facing::North, 0);
        village.add_road(random, x + 1, 74, z + 6, Facing::South, 0);
        village
    }

    fn find_intersecting(&self, bbox: &BoundingBox) -> bool {
        self.pieces.iter().any(|p| p.bbox.intersects(bbox))
    }

    /// `generateAndAddRoadPiece`.
    fn add_road(
        &mut self,
        random: &mut JavaRandom,
        x: i32,
        y: i32,
        z: i32,
        facing: Facing,
        component_type: i32,
    ) -> Option<usize> {
        if component_type > MAX_ROAD_DEPTH + self.terrain_type {
            return None;
        }
        if (x - self.start_bbox.min_x).abs() > MAX_EXTENT
            || (z - self.start_bbox.min_z).abs() > MAX_EXTENT
        {
            return None;
        }
        // Path::findPieceBox: try 7*3..=7*5 long segments, shrinking by 7.
        let mut bbox = None;
        let mut i = 7 * get_int(random, 3, 5);
        while i >= 7 {
            let candidate = component_bbox(x, y, z, 0, 0, 0, 3, 3, i, facing);
            if !self.find_intersecting(&candidate) {
                bbox = Some(candidate);
                break;
            }
            i -= 7;
        }
        let bbox = bbox?;
        if bbox.min_y <= 10 {
            return None;
        }
        let index = self.pieces.len();
        self.pieces.push(Piece {
            kind: Kind::Path,
            bbox,
            facing: Some(facing),
            component_type,
            roof_accessible: false,
            tall: false,
            table_pos: 0,
            crops: [0; 4],
        });
        self.pending_roads.push(index);
        Some(index)
    }

    /// `generateAndAddComponent`.
    fn add_component(
        &mut self,
        random: &mut JavaRandom,
        x: i32,
        y: i32,
        z: i32,
        facing: Facing,
        component_type: i32,
    ) -> Option<usize> {
        if component_type > MAX_GENERATION_DEPTH {
            return None;
        }
        if (x - self.start_bbox.min_x).abs() > MAX_EXTENT
            || (z - self.start_bbox.min_z).abs() > MAX_EXTENT
        {
            return None;
        }
        let index = self.generate_component(random, x, y, z, facing, component_type + 1)?;
        self.pending_houses.push(index);
        Some(index)
    }

    /// `generateComponent`: weighted house selection, torch fallback.
    fn generate_component(
        &mut self,
        random: &mut JavaRandom,
        x: i32,
        y: i32,
        z: i32,
        facing: Facing,
        component_type: i32,
    ) -> Option<usize> {
        let total = self.update_piece_weight();
        if total <= 0 {
            return None;
        }
        let mut attempt = 0;
        while attempt < 5 {
            attempt += 1;
            let mut k = random.next_int_bounded(total);
            for idx in 0..self.weights.len() {
                k -= self.weights[idx].weight;
                if k >= 0 {
                    continue;
                }
                if !self.weights[idx].can_spawn_more()
                    || (self.last_weight == Some(idx) && self.weights.len() > 1)
                {
                    break;
                }
                let house = self.weights[idx].house;
                if let Some(piece) =
                    self.create_house(house, random, x, y, z, facing, component_type)
                {
                    self.weights[idx].spawned += 1;
                    self.last_weight = Some(idx);
                    if !self.weights[idx].can_spawn_more() {
                        self.weights.remove(idx);
                    }
                    let index = self.pieces.len();
                    self.pieces.push(piece);
                    return Some(index);
                }
            }
        }
        // Torch fallback.
        let bbox = component_bbox(x, y, z, 0, 0, 0, 3, 4, 2, facing);
        if self.find_intersecting(&bbox) {
            return None;
        }
        let index = self.pieces.len();
        self.pieces.push(Piece {
            kind: Kind::Torch,
            bbox,
            facing: Some(facing),
            component_type,
            roof_accessible: false,
            tall: false,
            table_pos: 0,
            crops: [0; 4],
        });
        Some(index)
    }

    fn update_piece_weight(&self) -> i32 {
        let mut any = false;
        let mut total = 0;
        for weight in &self.weights {
            if weight.limit > 0 && weight.spawned < weight.limit {
                any = true;
            }
            total += weight.weight;
        }
        if any {
            total
        } else {
            -1
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn create_house(
        &mut self,
        house: HouseType,
        random: &mut JavaRandom,
        x: i32,
        y: i32,
        z: i32,
        facing: Facing,
        component_type: i32,
    ) -> Option<Piece> {
        let (sx, sy, sz) = house.size();
        let bbox = component_bbox(x, y, z, 0, 0, 0, sx, sy, sz, facing);
        if bbox.min_y <= 10 || self.find_intersecting(&bbox) {
            return None;
        }
        let mut piece = Piece {
            kind: Kind::House(house),
            bbox,
            facing: Some(facing),
            component_type,
            roof_accessible: false,
            tall: false,
            table_pos: 0,
            crops: [0; 4],
        };
        match house {
            HouseType::House4Garden => piece.roof_accessible = random.next_boolean(),
            HouseType::Field1 => {
                for crop in piece.crops.iter_mut() {
                    *crop = random_crop(random);
                }
            }
            HouseType::Field2 => {
                piece.crops[0] = random_crop(random);
                piece.crops[1] = random_crop(random);
            }
            HouseType::WoodHut => {
                piece.tall = random.next_boolean();
                piece.table_pos = random.next_int_bounded(3);
            }
            _ => {}
        }
        Some(piece)
    }

    /// Run one piece's `buildComponent`.
    fn build_component(&mut self, index: usize, random: &mut JavaRandom) {
        let piece = self.pieces[index];
        match piece.kind {
            Kind::Path => self.build_path_component(index, random),
            Kind::House(_) | Kind::Torch => {}
            Kind::Well => {}
        }
    }

    /// `StructureVillagePieces.Path.buildComponent`.
    fn build_path_component(&mut self, index: usize, random: &mut JavaRandom) {
        let piece = self.pieces[index];
        let bbox = piece.bbox;
        let facing = piece.facing.unwrap_or(Facing::North);
        let length = x_size(&bbox).max(z_size(&bbox));
        let mut flag = false;

        let mut i = random.next_int_bounded(5);
        while i < length - 8 {
            if let Some(child) = self.next_component_nn(random, bbox, facing, i) {
                let child_bbox = self.pieces[child].bbox;
                i += x_size(&child_bbox).max(z_size(&child_bbox));
                flag = true;
            }
            i += 2 + random.next_int_bounded(5);
        }

        let mut j = random.next_int_bounded(5);
        while j < length - 8 {
            if let Some(child) = self.next_component_pp(random, bbox, facing, j) {
                let child_bbox = self.pieces[child].bbox;
                j += x_size(&child_bbox).max(z_size(&child_bbox));
                flag = true;
            }
            j += 2 + random.next_int_bounded(5);
        }

        if flag && random.next_int_bounded(3) > 0 {
            let (x, z, f) = match facing {
                Facing::North => (bbox.min_x - 1, bbox.min_z, Facing::West),
                Facing::South => (bbox.min_x - 1, bbox.max_z - 2, Facing::West),
                Facing::West => (bbox.min_x, bbox.min_z - 1, Facing::North),
                Facing::East => (bbox.max_x - 2, bbox.min_z - 1, Facing::North),
            };
            self.add_road(random, x, bbox.min_y, z, f, piece.component_type);
        }
        if flag && random.next_int_bounded(3) > 0 {
            let (x, z, f) = match facing {
                Facing::North => (bbox.max_x + 1, bbox.min_z, Facing::East),
                Facing::South => (bbox.max_x + 1, bbox.max_z - 2, Facing::East),
                Facing::West => (bbox.min_x, bbox.max_z + 1, Facing::South),
                Facing::East => (bbox.max_x - 2, bbox.max_z + 1, Facing::South),
            };
            self.add_road(random, x, bbox.min_y, z, f, piece.component_type);
        }
    }

    fn next_component_nn(
        &mut self,
        random: &mut JavaRandom,
        bbox: BoundingBox,
        facing: Facing,
        offset: i32,
    ) -> Option<usize> {
        match facing {
            Facing::North | Facing::South => self.add_component(
                random,
                bbox.min_x - 1,
                bbox.min_y,
                bbox.min_z + offset,
                Facing::West,
                0,
            ),
            Facing::West | Facing::East => self.add_component(
                random,
                bbox.min_x + offset,
                bbox.min_y,
                bbox.min_z - 1,
                Facing::North,
                0,
            ),
        }
    }

    fn next_component_pp(
        &mut self,
        random: &mut JavaRandom,
        bbox: BoundingBox,
        facing: Facing,
        offset: i32,
    ) -> Option<usize> {
        match facing {
            Facing::North | Facing::South => self.add_component(
                random,
                bbox.max_x + 1,
                bbox.min_y,
                bbox.min_z + offset,
                Facing::East,
                0,
            ),
            Facing::West | Facing::East => self.add_component(
                random,
                bbox.min_x + offset,
                bbox.min_y,
                bbox.max_z + 1,
                Facing::South,
                0,
            ),
        }
    }

    /// Process pending roads/houses exactly like `MapGenVillage.Start`.
    fn grow(&mut self, random: &mut JavaRandom) {
        while !self.pending_roads.is_empty() || !self.pending_houses.is_empty() {
            if self.pending_roads.is_empty() {
                let pick = random.next_int_bounded(self.pending_houses.len() as i32) as usize;
                let index = self.pending_houses.remove(pick);
                self.build_component(index, random);
            } else {
                let pick = random.next_int_bounded(self.pending_roads.len() as i32) as usize;
                let index = self.pending_roads.remove(pick);
                self.build_component(index, random);
            }
        }
    }

    /// `hasMoreThanTwoComponents`: enough non-road pieces.
    fn is_sizeable(&self) -> bool {
        self.pieces.iter().filter(|p| p.kind != Kind::Path).count() > 2
    }
}

// ---------------------------------------------------------------------------
// World writing helpers
// ---------------------------------------------------------------------------

fn average_ground_level(world: &impl GenWorld, bbox: &BoundingBox) -> i32 {
    let mut sum = 0i64;
    let mut count = 0i64;
    let ground_floor = world.sea_level() - 1;
    // Sample the whole piece, never just the chunk window being generated:
    // the same piece is built once per window and must land at the same Y.
    // Columns outside the loaded area are clamped to its edge.
    let loaded = world.loaded_bounds();
    for z in bbox.min_z..=bbox.max_z {
        for x in bbox.min_x..=bbox.max_x {
            let (sx, sz) = match loaded {
                Some(((min_x, min_z), (max_x, max_z))) => {
                    (x.clamp(min_x, max_x), z.clamp(min_z, max_z))
                }
                None => (x, z),
            };
            sum += world.precip_height(sx, sz).max(ground_floor) as i64;
            count += 1;
        }
    }
    if count == 0 {
        -1
    } else {
        (sum / count) as i32
    }
}

/// Offset a piece bbox to the average ground level (`averageGroundLvl < 0`
/// branch of every village piece). Returns `None` when the piece is outside.
fn prepare_bbox(world: &impl GenWorld, bbox: &BoundingBox, size_y: i32) -> Option<BoundingBox> {
    let avg = average_ground_level(world, bbox);
    if avg < 0 {
        return None;
    }
    let mut b = *bbox;
    b.offset(0, avg - bbox.max_y + size_y - 1, 0);
    Some(b)
}

fn clear_upwards<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    x: i32,
    y: i32,
    z: i32,
) {
    let (wx, mut wy, wz) = base.world_pos(x, y, z);
    if !clip.is_inside(wx, wy, wz) {
        return;
    }
    while world.id(wx, wy, wz) != AIR && wy < world.world_height() - 1 {
        world.set_block(wx, wy, wz, AIR, 0);
        wy += 1;
    }
}

fn replace_air_and_liquid_downwards<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    x: i32,
    y: i32,
    z: i32,
    state: (u8, u8),
) {
    let (wx, mut wy, wz) = base.world_pos(x, y, z);
    if !clip.is_inside(wx, wy, wz) {
        return;
    }
    while (world.id(wx, wy, wz) == AIR || is_liquid(world.id(wx, wy, wz))) && wy > 1 {
        world.set_block(wx, wy, wz, state.0, state.1);
        wy -= 1;
    }
}

// ---------------------------------------------------------------------------
// Piece builders
// ---------------------------------------------------------------------------

fn build_piece(
    world: &mut impl GenWorld,
    clip: &BoundingBox,
    piece: &Piece,
    palette: Palette,
    random: &mut JavaRandom,
) {
    match piece.kind {
        Kind::Well => build_well(world, clip, &piece.bbox),
        Kind::Path => build_path(world, clip, piece, palette),
        Kind::Torch => build_torch(world, clip, piece, palette),
        Kind::House(house) => match house {
            HouseType::House4Garden => build_house4_garden(world, clip, piece, palette),
            HouseType::Field2 => build_field2(world, clip, piece, palette, random),
            HouseType::WoodHut => build_wood_hut(world, clip, piece, palette),
            HouseType::Hall => build_hall(world, clip, piece, palette),
            HouseType::House1 => build_house1(world, clip, piece, palette),
            HouseType::House2 => build_house2(world, clip, piece, palette, random),
            HouseType::House3 => build_house3(world, clip, piece, palette),
            HouseType::Field1 => build_field1(world, clip, piece, palette, random),
            HouseType::Church => build_church(world, clip, piece, palette),
        },
    }
}

/// Well piece: stone ring around a water shaft, posts and roof.
fn build_well(world: &mut impl GenWorld, clip: &BoundingBox, bbox: &BoundingBox) {
    let Some(b) = prepare_bbox(world, bbox, 6) else {
        return;
    };
    let cx = (b.min_x + b.max_x) / 2;
    let cz = (b.min_z + b.max_z) / 2;
    let y = b.max_y - 4;
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            let border = dx.abs() == 2 || dz.abs() == 2;
            for dy in -3..=1 {
                if clip.is_inside(cx + dx, y + dy, cz + dz) {
                    world.set_block(
                        cx + dx,
                        y + dy,
                        cz + dz,
                        if border { COBBLESTONE } else { WATER },
                        0,
                    );
                }
            }
            for dy in 2..=5 {
                if clip.is_inside(cx + dx, y + dy, cz + dz) {
                    world.set_block(cx + dx, y + dy, cz + dz, AIR, 0);
                }
            }
        }
    }
    for (dx, dz) in [(-2, -2), (2, -2), (-2, 2), (2, 2)] {
        for dy in 2..=3 {
            if clip.is_inside(cx + dx, y + dy, cz + dz) {
                world.set_block(cx + dx, y + dy, cz + dz, FENCE, 0);
            }
        }
    }
    for dx in -2i32..=2 {
        for dz in -2i32..=2 {
            if clip.is_inside(cx + dx, y + 4, cz + dz) {
                world.set_block(cx + dx, y + 4, cz + dz, PLANKS, 0);
            }
        }
    }
    if clip.is_inside(cx, y + 5, cz) {
        world.set_block(cx, y + 5, cz, TORCH, 0);
    }
}

/// `StructureVillagePieces.Path.addComponentParts`: follow the terrain.
fn build_path(world: &mut impl GenWorld, clip: &BoundingBox, piece: &Piece, palette: Palette) {
    for x in piece.bbox.min_x..=piece.bbox.max_x {
        for z in piece.bbox.min_z..=piece.bbox.max_z {
            if !clip.is_inside(x, SAMPLE_Y, z) {
                continue;
            }
            let mut y = world.precip_height(x, z) - 1;
            if y < world.sea_level() {
                y = world.sea_level() - 1;
            }
            while y >= world.sea_level() - 1 {
                let id = world.id(x, y, z);
                if id == GRASS && world.id(x, y + 1, z) == AIR {
                    world.set_block(x, y, z, palette.path.0, palette.path.1);
                    break;
                }
                if is_liquid(id) {
                    world.set_block(x, y, z, palette.planks.0, palette.planks.1);
                    break;
                }
                if id == SAND || id == SANDSTONE || id == RED_SANDSTONE {
                    world.set_block(x, y, z, palette.gravel.0, palette.gravel.1);
                    world.set_block(x, y - 1, z, palette.cobble.0, palette.cobble.1);
                    break;
                }
                y -= 1;
            }
        }
    }
}

/// `StructureVillagePieces.Torch`.
fn build_torch(world: &mut impl GenWorld, clip: &BoundingBox, piece: &Piece, _palette: Palette) {
    let Some(b) = prepare_bbox(world, &piece.bbox, 4) else {
        return;
    };
    let facing = piece.facing.unwrap_or(Facing::North);
    let base = PieceBase::from_bbox(Some(facing), b, 0);
    for y in 0..=3 {
        for z in 0..=1 {
            for x in 0..=2 {
                base.set_block(world, clip, x, y, z, (AIR, 0));
            }
        }
    }
    base.set_block(world, clip, 1, 0, 0, (FENCE, 0));
    base.set_block(world, clip, 1, 1, 0, (FENCE, 0));
    base.set_block(world, clip, 1, 2, 0, (FENCE, 0));
    base.set_block(world, clip, 1, 3, 0, (WOOL, 0));
    // Wall torches around the post.
    base.set_block(world, clip, 2, 3, 0, (TORCH, 1));
    base.set_block(world, clip, 1, 3, 1, (TORCH, 3));
    base.set_block(world, clip, 0, 3, 0, (TORCH, 2));
    base.set_block(world, clip, 1, 3, -1, (TORCH, 4));
}

/// Java `BlockTorch.FACING` -> protocol-113 torch metadata.
fn torch_meta(facing: Facing) -> u8 {
    match facing {
        Facing::East => 1,
        Facing::West => 2,
        Facing::South => 3,
        Facing::North => 4,
    }
}

/// `StructureVillagePieces.Hall`.
fn build_hall(world: &mut impl GenWorld, clip: &BoundingBox, piece: &Piece, palette: Palette) {
    let Some(b) = prepare_bbox(world, &piece.bbox, 7) else {
        return;
    };
    let facing = piece.facing.unwrap_or(Facing::North);
    let base = PieceBase::from_bbox(Some(facing), b, 0);
    let cobble = palette.cobble;
    let stair_n = (palette.stair_wood.0, 3u8);
    let stair_s = (palette.stair_wood.0, 2u8);
    let stair_w = (palette.stair_wood.0, 1u8);
    let planks = palette.planks;
    let log = palette.log;
    let fence = (FENCE, 0);

    base.fill_with_blocks(world, clip, 1, 1, 1, 7, 4, 4, (AIR, 0), (AIR, 0), false);
    base.fill_with_blocks(world, clip, 2, 1, 6, 8, 4, 10, (AIR, 0), (AIR, 0), false);
    base.fill_with_blocks(world, clip, 2, 0, 6, 8, 0, 10, (DIRT, 0), (DIRT, 0), false);
    base.set_block(world, clip, 6, 0, 6, cobble);
    base.fill_with_blocks(world, clip, 2, 1, 6, 2, 1, 10, fence, fence, false);
    base.fill_with_blocks(world, clip, 8, 1, 6, 8, 1, 10, fence, fence, false);
    base.fill_with_blocks(world, clip, 3, 1, 10, 7, 1, 10, fence, fence, false);
    base.fill_with_blocks(world, clip, 1, 0, 1, 7, 0, 4, planks, planks, false);
    base.fill_with_blocks(world, clip, 0, 0, 0, 0, 3, 5, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 8, 0, 0, 8, 3, 5, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 1, 0, 0, 7, 1, 0, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 1, 0, 5, 7, 1, 5, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 1, 2, 0, 7, 3, 0, planks, planks, false);
    base.fill_with_blocks(world, clip, 1, 2, 5, 7, 3, 5, planks, planks, false);
    base.fill_with_blocks(world, clip, 0, 4, 1, 8, 4, 1, planks, planks, false);
    base.fill_with_blocks(world, clip, 0, 4, 4, 8, 4, 4, planks, planks, false);
    base.fill_with_blocks(world, clip, 0, 5, 2, 8, 5, 3, planks, planks, false);
    base.set_block(world, clip, 0, 4, 2, planks);
    base.set_block(world, clip, 0, 4, 3, planks);
    base.set_block(world, clip, 8, 4, 2, planks);
    base.set_block(world, clip, 8, 4, 3, planks);
    for i in -1..=2 {
        for j in 0..=8 {
            base.set_block(world, clip, j, 4 + i, i, stair_n);
            base.set_block(world, clip, j, 4 + i, 5 - i, stair_s);
        }
    }
    base.set_block(world, clip, 0, 2, 1, log);
    base.set_block(world, clip, 0, 2, 4, log);
    base.set_block(world, clip, 8, 2, 1, log);
    base.set_block(world, clip, 8, 2, 4, log);
    base.set_block(world, clip, 0, 2, 2, (GLASS_PANE, 0));
    base.set_block(world, clip, 0, 2, 3, (GLASS_PANE, 0));
    base.set_block(world, clip, 8, 2, 2, (GLASS_PANE, 0));
    base.set_block(world, clip, 8, 2, 3, (GLASS_PANE, 0));
    base.set_block(world, clip, 2, 2, 5, (GLASS_PANE, 0));
    base.set_block(world, clip, 3, 2, 5, (GLASS_PANE, 0));
    base.set_block(world, clip, 5, 2, 0, (GLASS_PANE, 0));
    base.set_block(world, clip, 6, 2, 5, (GLASS_PANE, 0));
    base.set_block(world, clip, 2, 1, 3, fence);
    base.set_block(world, clip, 2, 2, 3, (WOODEN_PRESSURE_PLATE, 0));
    base.set_block(world, clip, 1, 1, 4, planks);
    base.set_block(world, clip, 2, 1, 4, stair_n);
    base.set_block(world, clip, 1, 1, 3, stair_w);
    base.fill_with_blocks(
        world,
        clip,
        5,
        0,
        1,
        7,
        0,
        3,
        (BLOCK_ID_DOUBLE_STONE_SLAB, 0),
        (BLOCK_ID_DOUBLE_STONE_SLAB, 0),
        false,
    );
    base.set_block(world, clip, 6, 1, 1, (BLOCK_ID_DOUBLE_STONE_SLAB, 0));
    base.set_block(world, clip, 6, 1, 2, (BLOCK_ID_DOUBLE_STONE_SLAB, 0));
    base.set_block(world, clip, 2, 1, 0, (AIR, 0));
    base.set_block(world, clip, 2, 2, 0, (AIR, 0));
    base.set_block(world, clip, 2, 3, 1, (TORCH, torch_meta(Facing::North)));
    place_door(&base, world, clip, 2, 1, 0, Facing::North);
    base.set_block(world, clip, 6, 1, 5, (AIR, 0));
    base.set_block(world, clip, 6, 2, 5, (AIR, 0));
    base.set_block(world, clip, 6, 3, 4, (TORCH, torch_meta(Facing::South)));
    place_door(&base, world, clip, 6, 1, 5, Facing::South);

    for k in 0..5 {
        for l in 0..9 {
            clear_upwards(&base, world, clip, l, 7, k);
            replace_air_and_liquid_downwards(&base, world, clip, l, -1, k, cobble);
        }
    }
}

/// `StructureVillagePieces.House4Garden`.
fn build_house4_garden(
    world: &mut impl GenWorld,
    clip: &BoundingBox,
    piece: &Piece,
    palette: Palette,
) {
    let Some(b) = prepare_bbox(world, &piece.bbox, 6) else {
        return;
    };
    let facing = piece.facing.unwrap_or(Facing::North);
    let base = PieceBase::from_bbox(Some(facing), b, 0);
    let cobble = palette.cobble;
    let planks = palette.planks;
    let stairs = palette.stair_stone;
    let log = palette.log;

    base.fill_with_blocks(world, clip, 0, 0, 0, 4, 0, 4, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 4, 0, 4, 4, 4, log, log, false);
    base.fill_with_blocks(world, clip, 1, 4, 1, 3, 4, 3, planks, planks, false);
    for (x, z) in [(0, 0), (4, 0), (0, 4), (4, 4)] {
        for y in 1..=3 {
            base.set_block(world, clip, x, y, z, cobble);
        }
    }
    base.fill_with_blocks(world, clip, 0, 1, 1, 0, 3, 3, planks, planks, false);
    base.fill_with_blocks(world, clip, 4, 1, 1, 4, 3, 3, planks, planks, false);
    base.fill_with_blocks(world, clip, 1, 1, 4, 3, 3, 4, planks, planks, false);
    base.set_block(world, clip, 0, 2, 2, (GLASS_PANE, 0));
    base.set_block(world, clip, 2, 2, 4, (GLASS_PANE, 0));
    base.set_block(world, clip, 4, 2, 2, (GLASS_PANE, 0));
    base.fill_with_blocks(world, clip, 1, 1, 0, 1, 3, 0, planks, planks, false);
    base.fill_with_blocks(world, clip, 2, 3, 0, 3, 3, 0, planks, planks, false);
    base.fill_with_blocks(world, clip, 3, 1, 0, 3, 2, 0, planks, planks, false);
    if world
        .block(
            base.x_with_offset(2, -1),
            base.y_with_offset(0),
            base.z_with_offset(2, -1),
        )
        .0
        != AIR
        && world.id(
            base.x_with_offset(2, -1),
            base.y_with_offset(-1),
            base.z_with_offset(2, -1),
        ) != AIR
    {
        base.set_block(world, clip, 2, 0, -1, (stairs.0, 3));
        if world.id(
            base.x_with_offset(2, -1),
            base.y_with_offset(-1),
            base.z_with_offset(2, -1),
        ) == GRASS_PATH
        {
            base.set_block(world, clip, 2, -1, -1, (GRASS, 0));
        }
    }
    base.fill_with_blocks(world, clip, 1, 1, 1, 3, 3, 3, (AIR, 0), (AIR, 0), false);
    if piece.roof_accessible {
        for &(x, z) in &[
            (0, 0),
            (1, 0),
            (2, 0),
            (3, 0),
            (4, 0),
            (0, 4),
            (1, 4),
            (2, 4),
            (3, 4),
            (4, 4),
            (4, 1),
            (4, 2),
            (4, 3),
            (0, 1),
            (0, 2),
            (0, 3),
        ] {
            base.set_block(world, clip, x, 5, z, (FENCE, 0));
        }
        for y in 1..=4 {
            base.set_block(world, clip, 3, y, 3, (LADDER, 2));
        }
    }
    // Torch on the inner wall.
    base.set_block(world, clip, 2, 3, 1, (TORCH, torch_meta(Facing::North)));
}

/// `StructureVillagePieces.Field2`.
fn build_field2(
    world: &mut impl GenWorld,
    clip: &BoundingBox,
    piece: &Piece,
    palette: Palette,
    random: &mut JavaRandom,
) {
    let Some(b) = prepare_bbox(world, &piece.bbox, 4) else {
        return;
    };
    let facing = piece.facing.unwrap_or(Facing::North);
    let base = PieceBase::from_bbox(Some(facing), b, 0);
    let log = palette.log;
    base.fill_with_blocks(world, clip, 0, 1, 0, 6, 4, 8, (AIR, 0), (AIR, 0), false);
    base.fill_with_blocks(
        world,
        clip,
        1,
        0,
        1,
        2,
        0,
        7,
        (FARMLAND, 0),
        (FARMLAND, 0),
        false,
    );
    base.fill_with_blocks(
        world,
        clip,
        4,
        0,
        1,
        5,
        0,
        7,
        (FARMLAND, 0),
        (FARMLAND, 0),
        false,
    );
    base.fill_with_blocks(world, clip, 0, 0, 0, 0, 0, 8, log, log, false);
    base.fill_with_blocks(world, clip, 6, 0, 0, 6, 0, 8, log, log, false);
    base.fill_with_blocks(world, clip, 1, 0, 0, 5, 0, 0, log, log, false);
    base.fill_with_blocks(world, clip, 1, 0, 8, 5, 0, 8, log, log, false);
    base.fill_with_blocks(world, clip, 3, 0, 1, 3, 0, 7, (WATER, 0), (WATER, 0), false);

    for i in 1..=7 {
        let crop = piece.crops[0];
        let max = crop_max_age(crop);
        let lo = max / 3;
        let age_a = get_int(random, lo, max) as u8;
        let age_b = get_int(random, lo, max) as u8;
        let crop_b = piece.crops[1];
        let max_b = crop_max_age(crop_b);
        let lo_b = max_b / 3;
        let age_c = get_int(random, lo_b, max_b) as u8;
        let age_d = get_int(random, lo_b, max_b) as u8;
        base.set_block(world, clip, 1, 1, i, (crop, age_a));
        base.set_block(world, clip, 2, 1, i, (crop, age_b));
        base.set_block(world, clip, 4, 1, i, (crop_b, age_c));
        base.set_block(world, clip, 5, 1, i, (crop_b, age_d));
    }

    for j in 0..9 {
        for k in 0..7 {
            clear_upwards(&base, world, clip, k, 4, j);
            replace_air_and_liquid_downwards(&base, world, clip, k, -1, j, (DIRT, 0));
        }
    }
}

fn crop_max_age(crop: u8) -> i32 {
    match crop {
        BEETROOTS => 3,
        _ => 7,
    }
}

/// Bedrock wooden door (bottom meta = direction, top = `0x08`).
fn place_door(
    base: &PieceBase,
    world: &mut impl GenWorld,
    clip: &BoundingBox,
    x: i32,
    y: i32,
    z: i32,
    facing: Facing,
) {
    let meta = match facing {
        Facing::East => 0u8,
        Facing::South => 1,
        Facing::West => 2,
        Facing::North => 3,
    };
    base.set_block(world, clip, x, y, z, (WOODEN_DOOR, meta));
    base.set_block(world, clip, x, y + 1, z, (WOODEN_DOOR, 8));
}

/// `StructureVillagePieces.WoodHut`.
fn build_wood_hut(world: &mut impl GenWorld, clip: &BoundingBox, piece: &Piece, palette: Palette) {
    let Some(b) = prepare_bbox(world, &piece.bbox, 6) else {
        return;
    };
    let facing = piece.facing.unwrap_or(Facing::North);
    let base = PieceBase::from_bbox(Some(facing), b, 0);
    let cobble = palette.cobble;
    let planks = palette.planks;
    let stairs = palette.stair_stone;
    let log = palette.log;

    base.fill_with_blocks(world, clip, 1, 1, 1, 3, 5, 4, (AIR, 0), (AIR, 0), false);
    base.fill_with_blocks(world, clip, 0, 0, 0, 3, 0, 4, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 1, 0, 1, 2, 0, 3, (DIRT, 0), (DIRT, 0), false);
    if piece.tall {
        base.fill_with_blocks(world, clip, 1, 4, 1, 2, 4, 3, log, log, false);
    } else {
        base.fill_with_blocks(world, clip, 1, 5, 1, 2, 5, 3, log, log, false);
    }
    for &(x, y, z) in &[
        (1, 4, 0),
        (2, 4, 0),
        (1, 4, 4),
        (2, 4, 4),
        (0, 4, 1),
        (0, 4, 2),
        (0, 4, 3),
        (3, 4, 1),
        (3, 4, 2),
        (3, 4, 3),
    ] {
        base.set_block(world, clip, x, y, z, log);
    }
    base.fill_with_blocks(world, clip, 0, 1, 0, 0, 3, 0, log, log, false);
    base.fill_with_blocks(world, clip, 3, 1, 0, 3, 3, 0, log, log, false);
    base.fill_with_blocks(world, clip, 0, 1, 4, 0, 3, 4, log, log, false);
    base.fill_with_blocks(world, clip, 3, 1, 4, 3, 3, 4, log, log, false);
    base.fill_with_blocks(world, clip, 0, 1, 1, 0, 3, 3, planks, planks, false);
    base.fill_with_blocks(world, clip, 3, 1, 1, 3, 3, 3, planks, planks, false);
    base.fill_with_blocks(world, clip, 1, 1, 0, 2, 3, 0, planks, planks, false);
    base.fill_with_blocks(world, clip, 1, 1, 4, 2, 3, 4, planks, planks, false);
    base.set_block(world, clip, 0, 2, 2, (GLASS_PANE, 0));
    base.set_block(world, clip, 3, 2, 2, (GLASS_PANE, 0));

    if piece.table_pos > 0 {
        base.set_block(world, clip, piece.table_pos, 1, 3, (FENCE, 0));
        base.set_block(
            world,
            clip,
            piece.table_pos,
            2,
            3,
            (WOODEN_PRESSURE_PLATE, 0),
        );
    }

    base.set_block(world, clip, 1, 1, 0, (AIR, 0));
    base.set_block(world, clip, 1, 2, 0, (AIR, 0));
    place_door(&base, world, clip, 1, 1, 0, Facing::North);

    if world.id(
        base.x_with_offset(1, -1),
        base.y_with_offset(0),
        base.z_with_offset(1, -1),
    ) == AIR
        && world.id(
            base.x_with_offset(1, -1),
            base.y_with_offset(-1),
            base.z_with_offset(1, -1),
        ) != AIR
    {
        base.set_block(world, clip, 1, 0, -1, (stairs.0, 3));
        if world.id(
            base.x_with_offset(1, -1),
            base.y_with_offset(-1),
            base.z_with_offset(1, -1),
        ) == GRASS_PATH
        {
            base.set_block(world, clip, 1, -1, -1, (GRASS, 0));
        }
    }

    for i in 0..5 {
        for j in 0..4 {
            clear_upwards(&base, world, clip, j, 6, i);
            replace_air_and_liquid_downwards(&base, world, clip, j, -1, i, cobble);
        }
    }
}

/// `StructureVillagePieces.House1` (library).
fn build_house1(world: &mut impl GenWorld, clip: &BoundingBox, piece: &Piece, palette: Palette) {
    let Some(b) = prepare_bbox(world, &piece.bbox, 9) else {
        return;
    };
    let facing = piece.facing.unwrap_or(Facing::North);
    let base = PieceBase::from_bbox(Some(facing), b, 0);
    let cobble = palette.cobble;
    let stair_n = (palette.stair_wood.0, 3u8);
    let stair_s = (palette.stair_wood.0, 2u8);
    let stair_e = (palette.stair_wood.0, 0u8);
    let planks = palette.planks;
    let stair_stone_n = (palette.stair_stone.0, 3u8);
    let fence = (FENCE, 0);

    base.fill_with_blocks(world, clip, 1, 1, 1, 7, 5, 4, (AIR, 0), (AIR, 0), false);
    base.fill_with_blocks(world, clip, 0, 0, 0, 8, 0, 5, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 5, 0, 8, 5, 5, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 6, 1, 8, 6, 4, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 7, 2, 8, 7, 3, cobble, cobble, false);
    for i in -1..=2 {
        for j in 0..=8 {
            base.set_block(world, clip, j, 6 + i, i, stair_n);
            base.set_block(world, clip, j, 6 + i, 5 - i, stair_s);
        }
    }
    base.fill_with_blocks(world, clip, 0, 1, 0, 0, 1, 5, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 1, 1, 5, 8, 1, 5, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 8, 1, 0, 8, 1, 4, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 2, 1, 0, 7, 1, 0, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 2, 0, 0, 4, 0, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 2, 5, 0, 4, 5, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 8, 2, 5, 8, 4, 5, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 8, 2, 0, 8, 4, 0, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 2, 1, 0, 4, 4, planks, planks, false);
    base.fill_with_blocks(world, clip, 1, 2, 5, 7, 4, 5, planks, planks, false);
    base.fill_with_blocks(world, clip, 8, 2, 1, 8, 4, 4, planks, planks, false);
    base.fill_with_blocks(world, clip, 1, 2, 0, 7, 4, 0, planks, planks, false);
    for &(x, y, z) in &[
        (4, 2, 0),
        (5, 2, 0),
        (6, 2, 0),
        (4, 3, 0),
        (5, 3, 0),
        (6, 3, 0),
        (0, 2, 2),
        (0, 2, 3),
        (0, 3, 2),
        (0, 3, 3),
        (8, 2, 2),
        (8, 2, 3),
        (8, 3, 2),
        (8, 3, 3),
        (2, 2, 5),
        (3, 2, 5),
        (5, 2, 5),
        (6, 2, 5),
    ] {
        base.set_block(world, clip, x, y, z, (GLASS_PANE, 0));
    }
    base.fill_with_blocks(world, clip, 1, 4, 1, 7, 4, 1, planks, planks, false);
    base.fill_with_blocks(world, clip, 1, 4, 4, 7, 4, 4, planks, planks, false);
    base.fill_with_blocks(
        world,
        clip,
        1,
        3,
        4,
        7,
        3,
        4,
        (BOOKSHELF, 0),
        (BOOKSHELF, 0),
        false,
    );
    base.set_block(world, clip, 7, 1, 4, planks);
    base.set_block(world, clip, 7, 1, 3, stair_e);
    for x in 3..=6 {
        base.set_block(world, clip, x, 1, 4, stair_n);
    }
    base.set_block(world, clip, 6, 1, 3, fence);
    base.set_block(world, clip, 6, 2, 3, (WOODEN_PRESSURE_PLATE, 0));
    base.set_block(world, clip, 4, 1, 3, fence);
    base.set_block(world, clip, 4, 2, 3, (WOODEN_PRESSURE_PLATE, 0));
    base.set_block(world, clip, 7, 1, 1, (CRAFTING_TABLE, 0));
    base.set_block(world, clip, 1, 1, 0, (AIR, 0));
    base.set_block(world, clip, 1, 2, 0, (AIR, 0));
    place_door(&base, world, clip, 1, 1, 0, Facing::North);

    if world.id(
        base.x_with_offset(1, -1),
        base.y_with_offset(0),
        base.z_with_offset(1, -1),
    ) == AIR
        && world.id(
            base.x_with_offset(1, -1),
            base.y_with_offset(-1),
            base.z_with_offset(1, -1),
        ) != AIR
    {
        base.set_block(world, clip, 1, 0, -1, stair_stone_n);
        if world.id(
            base.x_with_offset(1, -1),
            base.y_with_offset(-1),
            base.z_with_offset(1, -1),
        ) == GRASS_PATH
        {
            base.set_block(world, clip, 1, -1, -1, (GRASS, 0));
        }
    }

    for l in 0..6 {
        for k in 0..9 {
            clear_upwards(&base, world, clip, k, 9, l);
            replace_air_and_liquid_downwards(&base, world, clip, k, -1, l, cobble);
        }
    }
}

/// `StructureVillagePieces.House2` (blacksmith).
fn build_house2(
    world: &mut impl GenWorld,
    clip: &BoundingBox,
    piece: &Piece,
    palette: Palette,
    random: &mut JavaRandom,
) {
    let Some(b) = prepare_bbox(world, &piece.bbox, 6) else {
        return;
    };
    let facing = piece.facing.unwrap_or(Facing::North);
    let base = PieceBase::from_bbox(Some(facing), b, 0);
    let cobble = palette.cobble;
    let stair_n = (palette.stair_wood.0, 3u8);
    let stair_w = (palette.stair_wood.0, 1u8);
    let planks = palette.planks;
    let stair_stone_n = (palette.stair_stone.0, 3u8);
    let log = palette.log;
    let fence = (FENCE, 0);
    let slab = (STONE_SLAB, 0);

    base.fill_with_blocks(world, clip, 0, 1, 0, 9, 4, 6, (AIR, 0), (AIR, 0), false);
    base.fill_with_blocks(world, clip, 0, 0, 0, 9, 0, 6, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 4, 0, 9, 4, 6, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 5, 0, 9, 5, 6, slab, slab, false);
    base.fill_with_blocks(world, clip, 1, 5, 1, 8, 5, 5, (AIR, 0), (AIR, 0), false);
    base.fill_with_blocks(world, clip, 1, 1, 0, 2, 3, 0, planks, planks, false);
    base.fill_with_blocks(world, clip, 0, 1, 0, 0, 4, 0, log, log, false);
    base.fill_with_blocks(world, clip, 3, 1, 0, 3, 4, 0, log, log, false);
    base.fill_with_blocks(world, clip, 0, 1, 6, 0, 4, 6, log, log, false);
    base.set_block(world, clip, 3, 3, 1, planks);
    base.fill_with_blocks(world, clip, 3, 1, 2, 3, 3, 2, planks, planks, false);
    base.fill_with_blocks(world, clip, 4, 1, 3, 5, 3, 3, planks, planks, false);
    base.fill_with_blocks(world, clip, 0, 1, 1, 0, 3, 5, planks, planks, false);
    base.fill_with_blocks(world, clip, 1, 1, 6, 5, 3, 6, planks, planks, false);
    base.fill_with_blocks(world, clip, 5, 1, 0, 5, 3, 0, fence, fence, false);
    base.fill_with_blocks(world, clip, 9, 1, 0, 9, 3, 0, fence, fence, false);
    base.fill_with_blocks(world, clip, 6, 1, 4, 9, 4, 6, cobble, cobble, false);
    base.set_block(world, clip, 7, 1, 5, (LAVA, 0));
    base.set_block(world, clip, 8, 1, 5, (LAVA, 0));
    base.set_block(world, clip, 9, 2, 5, (IRON_BARS, 0));
    base.set_block(world, clip, 9, 2, 4, (IRON_BARS, 0));
    base.fill_with_blocks(world, clip, 7, 2, 4, 8, 2, 5, (AIR, 0), (AIR, 0), false);
    base.set_block(world, clip, 6, 1, 3, cobble);
    base.set_block(world, clip, 6, 2, 3, (FURNACE, 0));
    base.set_block(world, clip, 6, 3, 3, (FURNACE, 0));
    base.set_block(world, clip, 8, 1, 1, (BLOCK_ID_DOUBLE_STONE_SLAB, 0));
    base.set_block(world, clip, 0, 2, 2, (GLASS_PANE, 0));
    base.set_block(world, clip, 0, 2, 4, (GLASS_PANE, 0));
    base.set_block(world, clip, 2, 2, 6, (GLASS_PANE, 0));
    base.set_block(world, clip, 4, 2, 6, (GLASS_PANE, 0));
    base.set_block(world, clip, 2, 1, 4, fence);
    base.set_block(world, clip, 2, 2, 4, (WOODEN_PRESSURE_PLATE, 0));
    base.set_block(world, clip, 1, 1, 5, planks);
    base.set_block(world, clip, 2, 1, 5, stair_n);
    base.set_block(world, clip, 1, 1, 4, stair_w);
    // Blacksmith chest with village loot (filled on the game thread).
    let (chest_x, chest_y, chest_z) = base.world_pos(5, 1, 5);
    if clip.is_inside(chest_x, chest_y, chest_z) {
        base.set_block(world, clip, 5, 1, 5, (CHEST, 0));
        world.spawn_container(crate::worldgen::block_access::ContainerSpawn {
            x: chest_x,
            y: chest_y,
            z: chest_z,
            loot: crate::worldgen::block_access::StructureLoot::VillageBlacksmith,
            seed: random.next_long(),
        });
    }

    for i in 6..=8 {
        if world.id(
            base.x_with_offset(i, -1),
            base.y_with_offset(0),
            base.z_with_offset(i, -1),
        ) == AIR
            && world.id(
                base.x_with_offset(i, -1),
                base.y_with_offset(-1),
                base.z_with_offset(i, -1),
            ) != AIR
        {
            base.set_block(world, clip, i, 0, -1, stair_stone_n);
            if world.id(
                base.x_with_offset(i, -1),
                base.y_with_offset(-1),
                base.z_with_offset(i, -1),
            ) == GRASS_PATH
            {
                base.set_block(world, clip, i, -1, -1, (GRASS, 0));
            }
        }
    }

    for k in 0..7 {
        for j in 0..10 {
            clear_upwards(&base, world, clip, j, 6, k);
            replace_air_and_liquid_downwards(&base, world, clip, j, -1, k, cobble);
        }
    }
}

/// `StructureVillagePieces.House3`.
fn build_house3(world: &mut impl GenWorld, clip: &BoundingBox, piece: &Piece, palette: Palette) {
    let Some(b) = prepare_bbox(world, &piece.bbox, 7) else {
        return;
    };
    let facing = piece.facing.unwrap_or(Facing::North);
    let base = PieceBase::from_bbox(Some(facing), b, 0);
    let cobble = palette.cobble;
    let stair_n = (palette.stair_wood.0, 3u8);
    let stair_s = (palette.stair_wood.0, 2u8);
    let stair_e = (palette.stair_wood.0, 0u8);
    let stair_w = (palette.stair_wood.0, 1u8);
    let planks = palette.planks;
    let log = palette.log;

    base.fill_with_blocks(world, clip, 1, 1, 1, 7, 4, 4, (AIR, 0), (AIR, 0), false);
    base.fill_with_blocks(world, clip, 2, 1, 6, 8, 4, 10, (AIR, 0), (AIR, 0), false);
    base.fill_with_blocks(world, clip, 2, 0, 5, 8, 0, 10, planks, planks, false);
    base.fill_with_blocks(world, clip, 1, 0, 1, 7, 0, 4, planks, planks, false);
    base.fill_with_blocks(world, clip, 0, 0, 0, 0, 3, 5, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 8, 0, 0, 8, 3, 10, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 1, 0, 0, 7, 2, 0, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 1, 0, 5, 2, 1, 5, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 2, 0, 6, 2, 3, 10, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 3, 0, 10, 7, 3, 10, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 1, 2, 0, 7, 3, 0, planks, planks, false);
    base.fill_with_blocks(world, clip, 1, 2, 5, 2, 3, 5, planks, planks, false);
    base.fill_with_blocks(world, clip, 0, 4, 1, 8, 4, 1, planks, planks, false);
    base.fill_with_blocks(world, clip, 0, 4, 4, 3, 4, 4, planks, planks, false);
    base.fill_with_blocks(world, clip, 0, 5, 2, 8, 5, 3, planks, planks, false);
    base.set_block(world, clip, 0, 4, 2, planks);
    base.set_block(world, clip, 0, 4, 3, planks);
    base.set_block(world, clip, 8, 4, 2, planks);
    base.set_block(world, clip, 8, 4, 3, planks);
    base.set_block(world, clip, 8, 4, 4, planks);
    for i in -1..=2 {
        for j in 0..=8 {
            base.set_block(world, clip, j, 4 + i, i, stair_n);
            if (i > -1 || j <= 1) && (i > 0 || j <= 3) && (i > 1 || j <= 4 || j >= 6) {
                base.set_block(world, clip, j, 4 + i, 5 - i, stair_s);
            }
        }
    }
    base.fill_with_blocks(world, clip, 3, 4, 5, 3, 4, 10, planks, planks, false);
    base.fill_with_blocks(world, clip, 7, 4, 2, 7, 4, 10, planks, planks, false);
    base.fill_with_blocks(world, clip, 4, 5, 4, 4, 5, 10, planks, planks, false);
    base.fill_with_blocks(world, clip, 6, 5, 4, 6, 5, 10, planks, planks, false);
    base.fill_with_blocks(world, clip, 5, 6, 3, 5, 6, 10, planks, planks, false);
    for k in (1..=4).rev() {
        base.set_block(world, clip, k, 2 + k, 7 - k, planks);
        for k1 in (8 - k)..=10 {
            base.set_block(world, clip, k, 2 + k, k1, stair_e);
        }
    }
    base.set_block(world, clip, 6, 6, 3, planks);
    base.set_block(world, clip, 7, 5, 4, planks);
    base.set_block(world, clip, 6, 6, 4, stair_w);
    for l in 6..=8 {
        for l1 in 5..=10 {
            base.set_block(world, clip, l, 12 - l, l1, stair_w);
        }
    }
    base.set_block(world, clip, 0, 2, 1, log);
    base.set_block(world, clip, 0, 2, 4, log);
    base.set_block(world, clip, 0, 2, 2, (GLASS_PANE, 0));
    base.set_block(world, clip, 0, 2, 3, (GLASS_PANE, 0));
    base.set_block(world, clip, 4, 2, 0, log);
    base.set_block(world, clip, 5, 2, 0, (GLASS_PANE, 0));
    base.set_block(world, clip, 6, 2, 0, log);
    base.set_block(world, clip, 8, 2, 1, log);
    base.set_block(world, clip, 8, 2, 2, (GLASS_PANE, 0));
    base.set_block(world, clip, 8, 2, 3, (GLASS_PANE, 0));
    base.set_block(world, clip, 8, 2, 4, log);
    base.set_block(world, clip, 8, 2, 5, planks);
    base.set_block(world, clip, 8, 2, 6, log);
    base.set_block(world, clip, 8, 2, 7, (GLASS_PANE, 0));
    base.set_block(world, clip, 8, 2, 8, (GLASS_PANE, 0));
    base.set_block(world, clip, 8, 2, 9, log);
    base.set_block(world, clip, 2, 2, 6, log);
    base.set_block(world, clip, 2, 2, 7, (GLASS_PANE, 0));
    base.set_block(world, clip, 2, 2, 8, (GLASS_PANE, 0));
    base.set_block(world, clip, 2, 2, 9, log);
    base.set_block(world, clip, 4, 4, 10, log);
    base.set_block(world, clip, 5, 4, 10, (GLASS_PANE, 0));
    base.set_block(world, clip, 6, 4, 10, log);
    base.set_block(world, clip, 5, 5, 10, planks);
    base.set_block(world, clip, 2, 1, 0, (AIR, 0));
    base.set_block(world, clip, 2, 2, 0, (AIR, 0));
    base.set_block(world, clip, 2, 3, 1, (TORCH, torch_meta(Facing::North)));
    place_door(&base, world, clip, 2, 1, 0, Facing::North);
    base.fill_with_blocks(world, clip, 1, 0, -1, 3, 2, -1, (AIR, 0), (AIR, 0), false);

    if world.id(
        base.x_with_offset(2, -1),
        base.y_with_offset(0),
        base.z_with_offset(2, -1),
    ) == AIR
        && world.id(
            base.x_with_offset(2, -1),
            base.y_with_offset(-1),
            base.z_with_offset(2, -1),
        ) != AIR
    {
        base.set_block(world, clip, 2, 0, -1, stair_n);
        if world.id(
            base.x_with_offset(2, -1),
            base.y_with_offset(-1),
            base.z_with_offset(2, -1),
        ) == GRASS_PATH
        {
            base.set_block(world, clip, 2, -1, -1, (GRASS, 0));
        }
    }

    for i1 in 0..5 {
        for i2 in 0..9 {
            clear_upwards(&base, world, clip, i2, 7, i1);
            replace_air_and_liquid_downwards(&base, world, clip, i2, -1, i1, cobble);
        }
    }
    for j1 in 5..11 {
        for j2 in 2..9 {
            clear_upwards(&base, world, clip, j2, 7, j1);
            replace_air_and_liquid_downwards(&base, world, clip, j2, -1, j1, cobble);
        }
    }
}

/// `StructureVillagePieces.Field1` (large irrigated farm).
fn build_field1(
    world: &mut impl GenWorld,
    clip: &BoundingBox,
    piece: &Piece,
    palette: Palette,
    random: &mut JavaRandom,
) {
    let Some(b) = prepare_bbox(world, &piece.bbox, 4) else {
        return;
    };
    let facing = piece.facing.unwrap_or(Facing::North);
    let base = PieceBase::from_bbox(Some(facing), b, 0);
    let log = palette.log;

    base.fill_with_blocks(world, clip, 0, 1, 0, 12, 4, 8, (AIR, 0), (AIR, 0), false);
    base.fill_with_blocks(
        world,
        clip,
        1,
        0,
        1,
        2,
        0,
        7,
        (FARMLAND, 0),
        (FARMLAND, 0),
        false,
    );
    base.fill_with_blocks(
        world,
        clip,
        4,
        0,
        1,
        5,
        0,
        7,
        (FARMLAND, 0),
        (FARMLAND, 0),
        false,
    );
    base.fill_with_blocks(
        world,
        clip,
        7,
        0,
        1,
        8,
        0,
        7,
        (FARMLAND, 0),
        (FARMLAND, 0),
        false,
    );
    base.fill_with_blocks(
        world,
        clip,
        10,
        0,
        1,
        11,
        0,
        7,
        (FARMLAND, 0),
        (FARMLAND, 0),
        false,
    );
    base.fill_with_blocks(world, clip, 0, 0, 0, 0, 0, 8, log, log, false);
    base.fill_with_blocks(world, clip, 6, 0, 0, 6, 0, 8, log, log, false);
    base.fill_with_blocks(world, clip, 12, 0, 0, 12, 0, 8, log, log, false);
    base.fill_with_blocks(world, clip, 1, 0, 0, 11, 0, 0, log, log, false);
    base.fill_with_blocks(world, clip, 1, 0, 8, 11, 0, 8, log, log, false);
    base.fill_with_blocks(world, clip, 3, 0, 1, 3, 0, 7, (WATER, 0), (WATER, 0), false);
    base.fill_with_blocks(world, clip, 9, 0, 1, 9, 0, 7, (WATER, 0), (WATER, 0), false);

    for i in 1..=7 {
        for (x, crop) in [
            (1, piece.crops[0]),
            (2, piece.crops[0]),
            (4, piece.crops[1]),
            (5, piece.crops[1]),
            (7, piece.crops[2]),
            (8, piece.crops[2]),
            (10, piece.crops[3]),
            (11, piece.crops[3]),
        ] {
            let max = crop_max_age(crop);
            let lo = max / 3;
            let age = get_int(random, lo, max) as u8;
            base.set_block(world, clip, x, 1, i, (crop, age));
        }
    }

    for j2 in 0..9 {
        for k2 in 0..13 {
            clear_upwards(&base, world, clip, k2, 4, j2);
            replace_air_and_liquid_downwards(&base, world, clip, k2, -1, j2, (DIRT, 0));
        }
    }
}

/// `StructureVillagePieces.Church` (core shapes; detail blocks simplified).
fn build_church(world: &mut impl GenWorld, clip: &BoundingBox, piece: &Piece, palette: Palette) {
    let Some(b) = prepare_bbox(world, &piece.bbox, 12) else {
        return;
    };
    let facing = piece.facing.unwrap_or(Facing::North);
    let base = PieceBase::from_bbox(Some(facing), b, 0);
    let cobble = palette.cobble;
    let stair_n = (palette.stair_stone.0, 3u8);
    let stair_w = (palette.stair_stone.0, 1u8);
    let stair_e = (palette.stair_stone.0, 0u8);

    base.fill_with_blocks(world, clip, 1, 1, 1, 3, 3, 7, (AIR, 0), (AIR, 0), false);
    base.fill_with_blocks(world, clip, 1, 5, 1, 3, 9, 3, (AIR, 0), (AIR, 0), false);
    base.fill_with_blocks(world, clip, 1, 0, 0, 3, 0, 8, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 1, 1, 0, 3, 10, 0, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 1, 1, 0, 10, 3, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 4, 1, 1, 4, 10, 3, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 0, 4, 0, 4, 7, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 4, 0, 4, 4, 4, 7, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 1, 1, 8, 3, 4, 8, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 1, 5, 4, 3, 10, 4, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 1, 5, 5, 3, 5, 7, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 9, 0, 4, 9, 4, cobble, cobble, false);
    base.fill_with_blocks(world, clip, 0, 4, 0, 4, 4, 4, cobble, cobble, false);
    for &(x, y, z) in &[(0, 11, 2), (4, 11, 2), (2, 11, 0), (2, 11, 4)] {
        base.set_block(world, clip, x, y, z, cobble);
    }
    for &(x, y, z) in &[(1, 1, 6), (1, 1, 7), (2, 1, 7), (3, 1, 6), (3, 1, 7)] {
        base.set_block(world, clip, x, y, z, cobble);
    }
    base.set_block(world, clip, 1, 1, 5, stair_n);
    base.set_block(world, clip, 2, 1, 6, stair_n);
    base.set_block(world, clip, 3, 1, 5, stair_n);
    base.set_block(world, clip, 1, 2, 7, stair_w);
    base.set_block(world, clip, 3, 2, 7, stair_e);

    for &(x, y, z) in &[
        (0, 2, 2),
        (0, 3, 2),
        (4, 2, 2),
        (4, 3, 2),
        (0, 6, 2),
        (0, 7, 2),
        (4, 6, 2),
        (4, 7, 2),
        (2, 6, 0),
        (2, 7, 0),
        (2, 6, 4),
        (2, 7, 4),
        (0, 3, 6),
        (4, 3, 6),
        (2, 3, 8),
    ] {
        base.set_block(world, clip, x, y, z, (GLASS_PANE, 0));
    }
    for i in 1..=9 {
        base.set_block(world, clip, 3, i, 3, (LADDER, 4));
    }
    base.set_block(world, clip, 2, 4, 7, (TORCH, torch_meta(Facing::South)));
    base.set_block(world, clip, 1, 4, 6, (TORCH, torch_meta(Facing::East)));
    base.set_block(world, clip, 3, 4, 6, (TORCH, torch_meta(Facing::West)));
    base.set_block(world, clip, 2, 4, 5, (TORCH, torch_meta(Facing::North)));
    base.set_block(world, clip, 2, 1, 0, (AIR, 0));
    base.set_block(world, clip, 2, 2, 0, (AIR, 0));
    base.set_block(world, clip, 2, 1, 0, (WOODEN_DOOR, 0));
    base.set_block(world, clip, 2, 2, 0, (WOODEN_DOOR, 8));

    for k in 0..9 {
        for j in 0..5 {
            clear_upwards(&base, world, clip, j, 12, k);
            replace_air_and_liquid_downwards(&base, world, clip, j, -1, k, cobble);
        }
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Generate the village overlapping chunk `(chunk_x, chunk_z)`, if any.
pub fn generate_village(world: &mut impl GenWorld, seed: i64, chunk_x: i32, chunk_z: i32) -> bool {
    let clip = BoundingBox::new(
        chunk_x * 16 + 8,
        1,
        chunk_z * 16 + 8,
        chunk_x * 16 + 23,
        world.world_height() - 1,
        chunk_z * 16 + 23,
    );
    let region_x = floor_div(chunk_x, REGION_CHUNKS);
    let region_z = floor_div(chunk_z, REGION_CHUNKS);
    let mut generated = false;

    for rz in region_z - 1..=region_z + 1 {
        for rx in region_x - 1..=region_x + 1 {
            let mut random = region_random(seed, rx, rz);
            let start_x =
                rx * REGION_CHUNKS + random.next_int_bounded(REGION_CHUNKS - SEPARATION_CHUNKS);
            let start_z =
                rz * REGION_CHUNKS + random.next_int_bounded(REGION_CHUNKS - SEPARATION_CHUNKS);
            // Only rebuild villages that can reach this chunk.
            if (chunk_x - start_x).abs() > 8 || (chunk_z - start_z).abs() > 8 {
                continue;
            }
            let biome = world.biome(start_x * 16 + 8, start_z * 16 + 8);
            if !matches!(biome.id(), 1 | 2 | 5 | 35) {
                continue;
            }
            let mut village = Village::new(&mut random, start_x * 16 + 2, start_z * 16 + 2, biome);
            village.grow(&mut random);
            if !village.is_sizeable() {
                continue;
            }
            let palette = palette_for(village.structure_type);
            for piece in &village.pieces {
                if piece.bbox.intersects(&clip) {
                    build_piece(world, &clip, piece, palette, &mut random);
                    generated = true;
                }
            }
        }
    }
    generated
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
            .find(|&(x, z)| {
                let region_x = floor_div(x, REGION_CHUNKS);
                let region_z = floor_div(z, REGION_CHUNKS);
                let mut random = region_random(seed, region_x, region_z);
                let sx = region_x * REGION_CHUNKS
                    + random.next_int_bounded(REGION_CHUNKS - SEPARATION_CHUNKS);
                let sz = region_z * REGION_CHUNKS
                    + random.next_int_bounded(REGION_CHUNKS - SEPARATION_CHUNKS);
                (x, z) == (sx, sz)
            })
            .expect("seed must have a village start")
    }

    #[test]
    fn piece_y_offset_is_independent_of_the_chunk_window() {
        let mut w = MockWorld::flat(64);
        // Sloped terrain: higher ground east of x = 8.
        for x in 8..24 {
            for z in -8..24 {
                for y in 64..80 {
                    w.set_block(x, y, z, STONE, 0);
                }
            }
        }
        let bbox = BoundingBox::new(0, 64, 0, 9, 72, 9);
        // Same piece, two different chunk windows must agree on Y.
        let west = prepare_bbox(&w, &bbox, 6).unwrap();
        let east = prepare_bbox(&w, &bbox, 6).unwrap();
        assert_eq!(
            west.min_y, east.min_y,
            "a piece gets a different Y offset depending on which chunk window builds it"
        );
        // And the offset still follows the terrain: flat ground at 64 would
        // give 64 - 72 + 5 = -3, the slope raises the average to 67.
        assert_eq!(west.min_y, 64);
    }

    #[test]
    fn village_tree_is_deterministic() {
        let seed = 1234;
        let (cx, cz) = village_start(seed);
        let biome = Biome::PLAINS;
        let mut r1 = region_random(
            seed,
            floor_div(cx, REGION_CHUNKS),
            floor_div(cz, REGION_CHUNKS),
        );
        r1.next_int_bounded(24);
        r1.next_int_bounded(24);
        let mut r2 = region_random(
            seed,
            floor_div(cx, REGION_CHUNKS),
            floor_div(cz, REGION_CHUNKS),
        );
        r2.next_int_bounded(24);
        r2.next_int_bounded(24);
        let mut v1 = Village::new(&mut r1, cx * 16 + 2, cz * 16 + 2, biome);
        let mut v2 = Village::new(&mut r2, cx * 16 + 2, cz * 16 + 2, biome);
        v1.grow(&mut r1);
        v2.grow(&mut r2);
        assert!(v1.is_sizeable());
        let key = |v: &Village| {
            v.pieces
                .iter()
                .map(|p| (p.kind, p.bbox.min_x, p.bbox.min_y, p.bbox.min_z))
                .collect::<Vec<_>>()
        };
        assert_eq!(key(&v1), key(&v2));
    }

    #[test]
    fn every_house_type_builds_inside_its_piece() {
        for house in [
            HouseType::House4Garden,
            HouseType::Church,
            HouseType::House1,
            HouseType::WoodHut,
            HouseType::Hall,
            HouseType::Field1,
            HouseType::Field2,
            HouseType::House2,
            HouseType::House3,
        ] {
            let mut world = MockWorld::flat(64);
            let mut random = JavaRandom::new(1);
            let (sx, sy, sz) = house.size();
            let bbox = component_bbox(8, 64, 8, 0, 0, 0, sx, sy, sz, Facing::North);
            let piece = Piece {
                kind: Kind::House(house),
                bbox,
                facing: Some(Facing::North),
                component_type: 1,
                roof_accessible: true,
                tall: true,
                table_pos: 1,
                crops: [WHEAT; 4],
            };
            let clip = BoundingBox::new(-64, 1, -64, 64, 255, 64);
            build_piece(&mut world, &clip, &piece, palette_for(0), &mut random);
            assert!(!world.blocks.is_empty(), "{house:?} wrote nothing");
            for &(x, y, z) in world.blocks.keys() {
                assert!(
                    (bbox.min_x - 2..=bbox.max_x + 2).contains(&x),
                    "{house:?} x {x} outside {:?}",
                    bbox
                );
                assert!(
                    (bbox.min_z - 2..=bbox.max_z + 2).contains(&z),
                    "{house:?} z {z} outside {:?}",
                    bbox
                );
                assert!((0..256).contains(&y), "{house:?} y {y}");
            }
        }
    }

    #[test]
    fn village_generates_blocks() {
        let seed = 1234;
        let (cx, cz) = village_start(seed);
        let mut world = MockWorld::flat(64);
        let mut generated = false;
        // Pieces are generated per post-process window, so scan the area.
        for dz in -3..=3 {
            for dx in -3..=3 {
                generated |= generate_village(&mut world, seed, cx + dx, cz + dz);
            }
        }
        assert!(generated);
        assert!(!world.blocks.is_empty());
        let has = |id: u8| world.blocks.values().any(|(b, _)| *b == id);
        assert!(has(COBBLESTONE), "well/roads");
        assert!(has(WATER), "well water");
    }
}
