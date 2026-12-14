//! Port of Java 1.12.2 `MapGenMineshaft` and `StructureMineshaftPieces`.
//!
//! A mineshaft start room recursively spawns corridors, crossings and stairs.
//! Every piece writes only inside the chunk post-process window it is generated
//! for, so the tree is rebuilt deterministically from the start chunk's
//! `MapGenBase` RNG for each chunk that may overlap it. No structure state has
//! to survive between ticks or population passes.

use super::block_access::{is_full_block, is_liquid, GenWorld, MinecartSpawn};
use super::java_random::JavaRandom;
use super::scattered::{hash_float, hash_u64, map_gen_random, BoundingBox, PieceBase};
use crate::blocks::ids::*;
use crate::math::Facing;

const CHANCE: f64 = 0.004;
/// Vanilla caps recursion depth and corridor drift; ten chunks covers a tree.
const SEARCH_RADIUS: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MineshaftType {
    Normal,
    Mesa,
}

impl MineshaftType {
    fn planks(self) -> (u8, u8) {
        match self {
            Self::Normal => (PLANKS, 0),
            Self::Mesa => (PLANKS, 5), // dark oak
        }
    }

    fn fence(self) -> (u8, u8) {
        match self {
            Self::Normal => (FENCE, 0),
            Self::Mesa => (DARK_OAK_FENCE, 0),
        }
    }
}

/// A component while its tree is built. The bounding box is registered before
/// the piece constructs its children, exactly like Java's component list.
enum Slot {
    Pending(BoundingBox),
    Done(MineshaftPiece),
}

impl Slot {
    fn bbox(&self) -> &BoundingBox {
        match self {
            Self::Pending(bbox) => bbox,
            Self::Done(piece) => piece.base.bbox(),
        }
    }
}

enum MineshaftKind {
    Room {
        entrances: Vec<BoundingBox>,
    },
    Corridor {
        has_rails: bool,
        has_spiders: bool,
        spawner_placed: bool,
        section_count: i32,
    },
    Cross {
        corridor_direction: Facing,
        is_multiple_floors: bool,
    },
    Stairs,
}

struct MineshaftPiece {
    base: PieceBase,
    kind: MineshaftKind,
    mine_type: MineshaftType,
    component_type: i32,
}

fn empty_bbox() -> BoundingBox {
    BoundingBox::new(i32::MAX, i32::MAX, i32::MAX, i32::MIN, i32::MIN, i32::MIN)
}

fn find_intersecting(pieces: &[Slot], bbox: &BoundingBox) -> Option<usize> {
    pieces.iter().position(|slot| slot.bbox().intersects(bbox))
}

impl MineshaftPiece {
    fn bbox(&self) -> &BoundingBox {
        self.base.bbox()
    }

    fn offset(&mut self, x: i32, y: i32, z: i32) {
        self.base.offset(x, y, z);
        if let MineshaftKind::Room { entrances } = &mut self.kind {
            for entrance in entrances {
                entrance.offset(x, y, z);
            }
        }
    }
}

fn piece_seed(bbox: &BoundingBox, structure_seed: u64) -> u64 {
    structure_seed
        ^ (bbox.min_x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (bbox.min_y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (bbox.min_z as u64).wrapping_mul(0x1656_67B1_9E37_79F9)
        ^ (bbox.max_x as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93)
        ^ (bbox.max_y as u64).wrapping_mul(0xA24B_AED4_963E_E407)
        ^ (bbox.max_z as u64).wrapping_mul(0x9FB2_1C65_1E98_DF25)
}

fn new_room(
    component_type: i32,
    rand: &mut JavaRandom,
    x: i32,
    z: i32,
    mine_type: MineshaftType,
    structure_seed: u64,
) -> MineshaftPiece {
    let bbox = BoundingBox::new(
        x,
        50,
        z,
        x + 7 + rand.next_int_bounded(6),
        54 + rand.next_int_bounded(6),
        z + 7 + rand.next_int_bounded(6),
    );
    let seed = piece_seed(&bbox, structure_seed);
    MineshaftPiece {
        base: PieceBase::from_bbox(None, bbox, seed),
        kind: MineshaftKind::Room {
            entrances: Vec::new(),
        },
        mine_type,
        component_type,
    }
}

fn new_corridor(
    component_type: i32,
    rand: &mut JavaRandom,
    bbox: BoundingBox,
    facing: Facing,
    mine_type: MineshaftType,
    structure_seed: u64,
) -> MineshaftPiece {
    let has_rails = rand.next_int_bounded(3) == 0;
    let has_spiders = !has_rails && rand.next_int_bounded(23) == 0;
    let section_count = if facing.is_z_axis() {
        (bbox.max_z - bbox.min_z + 1) / 5
    } else {
        (bbox.max_x - bbox.min_x + 1) / 5
    };
    let seed = piece_seed(&bbox, structure_seed);
    MineshaftPiece {
        base: PieceBase::from_bbox(Some(facing), bbox, seed),
        kind: MineshaftKind::Corridor {
            has_rails,
            has_spiders,
            spawner_placed: false,
            section_count,
        },
        mine_type,
        component_type,
    }
}

fn new_cross(
    component_type: i32,
    _rand: &mut JavaRandom,
    bbox: BoundingBox,
    facing: Facing,
    mine_type: MineshaftType,
    structure_seed: u64,
) -> MineshaftPiece {
    let seed = piece_seed(&bbox, structure_seed);
    MineshaftPiece {
        base: PieceBase::from_bbox(None, bbox, seed),
        kind: MineshaftKind::Cross {
            corridor_direction: facing,
            is_multiple_floors: bbox.max_y - bbox.min_y + 1 > 3,
        },
        mine_type,
        component_type,
    }
}

fn new_stairs(
    component_type: i32,
    _rand: &mut JavaRandom,
    bbox: BoundingBox,
    facing: Facing,
    mine_type: MineshaftType,
    structure_seed: u64,
) -> MineshaftPiece {
    let seed = piece_seed(&bbox, structure_seed);
    MineshaftPiece {
        base: PieceBase::from_bbox(Some(facing), bbox, seed),
        kind: MineshaftKind::Stairs,
        mine_type,
        component_type,
    }
}

fn find_corridor_size(
    pieces: &[Slot],
    rand: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    facing: Facing,
) -> Option<BoundingBox> {
    let mut bbox = BoundingBox::new(x, y, z, x, y + 2, z);
    let mut i = rand.next_int_bounded(3) + 2;
    while i > 0 {
        let j = i * 5;
        match facing {
            Facing::North => {
                bbox.max_x = x + 2;
                bbox.min_z = z - (j - 1);
            }
            Facing::South => {
                bbox.max_x = x + 2;
                bbox.max_z = z + (j - 1);
            }
            Facing::West => {
                bbox.min_x = x - (j - 1);
                bbox.max_z = z + 2;
            }
            Facing::East => {
                bbox.max_x = x + (j - 1);
                bbox.max_z = z + 2;
            }
        }
        if find_intersecting(pieces, &bbox).is_none() {
            break;
        }
        i -= 1;
    }
    if i > 0 {
        Some(bbox)
    } else {
        None
    }
}

fn find_crossing(
    pieces: &[Slot],
    rand: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    facing: Facing,
) -> Option<BoundingBox> {
    let mut bbox = BoundingBox::new(x, y, z, x, y + 2, z);
    if rand.next_int_bounded(4) == 0 {
        bbox.max_y += 4;
    }
    match facing {
        Facing::North => {
            bbox.min_x = x - 1;
            bbox.max_x = x + 3;
            bbox.min_z = z - 4;
        }
        Facing::South => {
            bbox.min_x = x - 1;
            bbox.max_x = x + 3;
            bbox.max_z = z + 4;
        }
        Facing::West => {
            bbox.min_x = x - 4;
            bbox.min_z = z - 1;
            bbox.max_z = z + 3;
        }
        Facing::East => {
            bbox.max_x = x + 4;
            bbox.min_z = z - 1;
            bbox.max_z = z + 3;
        }
    }
    if find_intersecting(pieces, &bbox).is_some() {
        None
    } else {
        Some(bbox)
    }
}

fn find_stairs(
    pieces: &[Slot],
    _rand: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    facing: Facing,
) -> Option<BoundingBox> {
    let mut bbox = BoundingBox::new(x, y - 5, z, x, y + 2, z);
    match facing {
        Facing::North => {
            bbox.max_x = x + 2;
            bbox.min_z = z - 8;
        }
        Facing::South => {
            bbox.max_x = x + 2;
            bbox.max_z = z + 8;
        }
        Facing::West => {
            bbox.min_x = x - 8;
            bbox.max_z = z + 2;
        }
        Facing::East => {
            bbox.max_x = x + 8;
            bbox.max_z = z + 2;
        }
    }
    if find_intersecting(pieces, &bbox).is_some() {
        None
    } else {
        Some(bbox)
    }
}

#[allow(clippy::too_many_arguments)]
fn create_piece(
    pieces: &[Slot],
    rand: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    facing: Facing,
    component_type: i32,
    mine_type: MineshaftType,
    structure_seed: u64,
) -> Option<MineshaftPiece> {
    let i = rand.next_int_bounded(100);
    if i >= 80 {
        let bbox = find_crossing(pieces, rand, x, y, z, facing)?;
        Some(new_cross(
            component_type,
            rand,
            bbox,
            facing,
            mine_type,
            structure_seed,
        ))
    } else if i >= 70 {
        let bbox = find_stairs(pieces, rand, x, y, z, facing)?;
        Some(new_stairs(
            component_type,
            rand,
            bbox,
            facing,
            mine_type,
            structure_seed,
        ))
    } else {
        let bbox = find_corridor_size(pieces, rand, x, y, z, facing)?;
        Some(new_corridor(
            component_type,
            rand,
            bbox,
            facing,
            mine_type,
            structure_seed,
        ))
    }
}

#[allow(clippy::too_many_arguments)]
fn build_next(
    component_in: usize,
    pieces: &mut Vec<Slot>,
    rand: &mut JavaRandom,
    x: i32,
    y: i32,
    z: i32,
    facing: Facing,
    depth: i32,
    mine_type: MineshaftType,
    structure_seed: u64,
) -> Option<usize> {
    if depth > 8 {
        return None;
    }
    let origin = *pieces[component_in].bbox();
    if (x - origin.min_x).abs() > 80 || (z - origin.min_z).abs() > 80 {
        return None;
    }
    let mut piece = create_piece(
        pieces,
        rand,
        x,
        y,
        z,
        facing,
        depth + 1,
        mine_type,
        structure_seed,
    )?;
    let index = pieces.len();
    pieces.push(Slot::Pending(*piece.bbox()));
    piece.build_component(index, pieces, rand, structure_seed);
    pieces[index] = Slot::Done(piece);
    Some(index)
}

impl MineshaftPiece {
    fn build_component(
        &mut self,
        index: usize,
        pieces: &mut Vec<Slot>,
        rand: &mut JavaRandom,
        structure_seed: u64,
    ) {
        let component_type = self.component_type;
        let mine_type = self.mine_type;
        let bbox = *self.base.bbox();

        match &mut self.kind {
            MineshaftKind::Room { entrances } => {
                let j = {
                    let ysize = bbox.max_y - bbox.min_y + 1;
                    let j = ysize - 3 - 1;
                    if j <= 0 {
                        1
                    } else {
                        j
                    }
                };
                let xsize = bbox.max_x - bbox.min_x + 1;
                let zsize = bbox.max_z - bbox.min_z + 1;

                let mut k = 0;
                while k < xsize {
                    k += rand.next_int_bounded(xsize);
                    if k + 3 > xsize {
                        break;
                    }
                    let dy = rand.next_int_bounded(j);
                    if let Some(child) = build_next(
                        index,
                        pieces,
                        rand,
                        bbox.min_x + k,
                        bbox.min_y + dy + 1,
                        bbox.min_z - 1,
                        Facing::North,
                        component_type,
                        mine_type,
                        structure_seed,
                    ) {
                        let cb = *pieces[child].bbox();
                        entrances.push(BoundingBox::new(
                            cb.min_x,
                            cb.min_y,
                            bbox.min_z,
                            cb.max_x,
                            cb.max_y,
                            bbox.min_z + 1,
                        ));
                    }
                    k += 4;
                }

                let mut k = 0;
                while k < xsize {
                    k += rand.next_int_bounded(xsize);
                    if k + 3 > xsize {
                        break;
                    }
                    let dy = rand.next_int_bounded(j);
                    if let Some(child) = build_next(
                        index,
                        pieces,
                        rand,
                        bbox.min_x + k,
                        bbox.min_y + dy + 1,
                        bbox.max_z + 1,
                        Facing::South,
                        component_type,
                        mine_type,
                        structure_seed,
                    ) {
                        let cb = *pieces[child].bbox();
                        entrances.push(BoundingBox::new(
                            cb.min_x,
                            cb.min_y,
                            bbox.max_z - 1,
                            cb.max_x,
                            cb.max_y,
                            bbox.max_z,
                        ));
                    }
                    k += 4;
                }

                let mut k = 0;
                while k < zsize {
                    k += rand.next_int_bounded(zsize);
                    if k + 3 > zsize {
                        break;
                    }
                    let dy = rand.next_int_bounded(j);
                    if let Some(child) = build_next(
                        index,
                        pieces,
                        rand,
                        bbox.min_x - 1,
                        bbox.min_y + dy + 1,
                        bbox.min_z + k,
                        Facing::West,
                        component_type,
                        mine_type,
                        structure_seed,
                    ) {
                        let cb = *pieces[child].bbox();
                        entrances.push(BoundingBox::new(
                            bbox.min_x,
                            cb.min_y,
                            cb.min_z,
                            bbox.min_x + 1,
                            cb.max_y,
                            cb.max_z,
                        ));
                    }
                    k += 4;
                }

                let mut k = 0;
                while k < zsize {
                    k += rand.next_int_bounded(zsize);
                    if k + 3 > zsize {
                        break;
                    }
                    let dy = rand.next_int_bounded(j);
                    if let Some(child) = build_next(
                        index,
                        pieces,
                        rand,
                        bbox.max_x + 1,
                        bbox.min_y + dy + 1,
                        bbox.min_z + k,
                        Facing::East,
                        component_type,
                        mine_type,
                        structure_seed,
                    ) {
                        let cb = *pieces[child].bbox();
                        entrances.push(BoundingBox::new(
                            bbox.max_x - 1,
                            cb.min_y,
                            cb.min_z,
                            bbox.max_x,
                            cb.max_y,
                            cb.max_z,
                        ));
                    }
                    k += 4;
                }
            }

            MineshaftKind::Corridor { .. } => {
                let i = component_type;
                let j = rand.next_int_bounded(4);
                let dy = rand.next_int_bounded(3);
                let facing = self.base.coord().unwrap_or(Facing::North);
                match facing {
                    Facing::North => {
                        if j <= 1 {
                            build_next(
                                index,
                                pieces,
                                rand,
                                bbox.min_x,
                                bbox.min_y - 1 + dy,
                                bbox.min_z - 1,
                                Facing::North,
                                i,
                                mine_type,
                                structure_seed,
                            );
                        } else if j == 2 {
                            build_next(
                                index,
                                pieces,
                                rand,
                                bbox.min_x - 1,
                                bbox.min_y - 1 + dy,
                                bbox.min_z,
                                Facing::West,
                                i,
                                mine_type,
                                structure_seed,
                            );
                        } else {
                            build_next(
                                index,
                                pieces,
                                rand,
                                bbox.max_x + 1,
                                bbox.min_y - 1 + dy,
                                bbox.min_z,
                                Facing::East,
                                i,
                                mine_type,
                                structure_seed,
                            );
                        }
                    }
                    Facing::South => {
                        if j <= 1 {
                            build_next(
                                index,
                                pieces,
                                rand,
                                bbox.min_x,
                                bbox.min_y - 1 + dy,
                                bbox.max_z + 1,
                                Facing::South,
                                i,
                                mine_type,
                                structure_seed,
                            );
                        } else if j == 2 {
                            build_next(
                                index,
                                pieces,
                                rand,
                                bbox.min_x - 1,
                                bbox.min_y - 1 + dy,
                                bbox.max_z - 3,
                                Facing::West,
                                i,
                                mine_type,
                                structure_seed,
                            );
                        } else {
                            build_next(
                                index,
                                pieces,
                                rand,
                                bbox.max_x + 1,
                                bbox.min_y - 1 + dy,
                                bbox.max_z - 3,
                                Facing::East,
                                i,
                                mine_type,
                                structure_seed,
                            );
                        }
                    }
                    Facing::West => {
                        if j <= 1 {
                            build_next(
                                index,
                                pieces,
                                rand,
                                bbox.min_x - 1,
                                bbox.min_y - 1 + dy,
                                bbox.min_z,
                                Facing::West,
                                i,
                                mine_type,
                                structure_seed,
                            );
                        } else if j == 2 {
                            build_next(
                                index,
                                pieces,
                                rand,
                                bbox.min_x,
                                bbox.min_y - 1 + dy,
                                bbox.min_z - 1,
                                Facing::North,
                                i,
                                mine_type,
                                structure_seed,
                            );
                        } else {
                            build_next(
                                index,
                                pieces,
                                rand,
                                bbox.min_x,
                                bbox.min_y - 1 + dy,
                                bbox.max_z + 1,
                                Facing::South,
                                i,
                                mine_type,
                                structure_seed,
                            );
                        }
                    }
                    Facing::East => {
                        if j <= 1 {
                            build_next(
                                index,
                                pieces,
                                rand,
                                bbox.max_x + 1,
                                bbox.min_y - 1 + dy,
                                bbox.min_z,
                                Facing::East,
                                i,
                                mine_type,
                                structure_seed,
                            );
                        } else if j == 2 {
                            build_next(
                                index,
                                pieces,
                                rand,
                                bbox.max_x - 3,
                                bbox.min_y - 1 + dy,
                                bbox.min_z - 1,
                                Facing::North,
                                i,
                                mine_type,
                                structure_seed,
                            );
                        } else {
                            build_next(
                                index,
                                pieces,
                                rand,
                                bbox.max_x - 3,
                                bbox.min_y - 1 + dy,
                                bbox.max_z + 1,
                                Facing::South,
                                i,
                                mine_type,
                                structure_seed,
                            );
                        }
                    }
                }

                if i < 8 {
                    if !facing.is_z_axis() {
                        let mut i1 = bbox.min_x + 3;
                        while i1 + 3 <= bbox.max_x {
                            let j1 = rand.next_int_bounded(5);
                            if j1 == 0 {
                                build_next(
                                    index,
                                    pieces,
                                    rand,
                                    i1,
                                    bbox.min_y,
                                    bbox.min_z - 1,
                                    Facing::North,
                                    i + 1,
                                    mine_type,
                                    structure_seed,
                                );
                            } else if j1 == 1 {
                                build_next(
                                    index,
                                    pieces,
                                    rand,
                                    i1,
                                    bbox.min_y,
                                    bbox.max_z + 1,
                                    Facing::South,
                                    i + 1,
                                    mine_type,
                                    structure_seed,
                                );
                            }
                            i1 += 5;
                        }
                    } else {
                        let mut k = bbox.min_z + 3;
                        while k + 3 <= bbox.max_z {
                            let l = rand.next_int_bounded(5);
                            if l == 0 {
                                build_next(
                                    index,
                                    pieces,
                                    rand,
                                    bbox.min_x - 1,
                                    bbox.min_y,
                                    k,
                                    Facing::West,
                                    i + 1,
                                    mine_type,
                                    structure_seed,
                                );
                            } else if l == 1 {
                                build_next(
                                    index,
                                    pieces,
                                    rand,
                                    bbox.max_x + 1,
                                    bbox.min_y,
                                    k,
                                    Facing::East,
                                    i + 1,
                                    mine_type,
                                    structure_seed,
                                );
                            }
                            k += 5;
                        }
                    }
                }
            }

            MineshaftKind::Cross {
                corridor_direction,
                is_multiple_floors,
            } => {
                let i = component_type;
                match corridor_direction {
                    Facing::North => {
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x + 1,
                            bbox.min_y,
                            bbox.min_z - 1,
                            Facing::North,
                            i,
                            mine_type,
                            structure_seed,
                        );
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x - 1,
                            bbox.min_y,
                            bbox.min_z + 1,
                            Facing::West,
                            i,
                            mine_type,
                            structure_seed,
                        );
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.max_x + 1,
                            bbox.min_y,
                            bbox.min_z + 1,
                            Facing::East,
                            i,
                            mine_type,
                            structure_seed,
                        );
                    }
                    Facing::South => {
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x + 1,
                            bbox.min_y,
                            bbox.max_z + 1,
                            Facing::South,
                            i,
                            mine_type,
                            structure_seed,
                        );
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x - 1,
                            bbox.min_y,
                            bbox.min_z + 1,
                            Facing::West,
                            i,
                            mine_type,
                            structure_seed,
                        );
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.max_x + 1,
                            bbox.min_y,
                            bbox.min_z + 1,
                            Facing::East,
                            i,
                            mine_type,
                            structure_seed,
                        );
                    }
                    Facing::West => {
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x + 1,
                            bbox.min_y,
                            bbox.min_z - 1,
                            Facing::North,
                            i,
                            mine_type,
                            structure_seed,
                        );
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x + 1,
                            bbox.min_y,
                            bbox.max_z + 1,
                            Facing::South,
                            i,
                            mine_type,
                            structure_seed,
                        );
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x - 1,
                            bbox.min_y,
                            bbox.min_z + 1,
                            Facing::West,
                            i,
                            mine_type,
                            structure_seed,
                        );
                    }
                    Facing::East => {
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x + 1,
                            bbox.min_y,
                            bbox.min_z - 1,
                            Facing::North,
                            i,
                            mine_type,
                            structure_seed,
                        );
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x + 1,
                            bbox.min_y,
                            bbox.max_z + 1,
                            Facing::South,
                            i,
                            mine_type,
                            structure_seed,
                        );
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.max_x + 1,
                            bbox.min_y,
                            bbox.min_z + 1,
                            Facing::East,
                            i,
                            mine_type,
                            structure_seed,
                        );
                    }
                }
                if *is_multiple_floors {
                    if rand.next_boolean() {
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x + 1,
                            bbox.min_y + 4,
                            bbox.min_z - 1,
                            Facing::North,
                            i,
                            mine_type,
                            structure_seed,
                        );
                    }
                    if rand.next_boolean() {
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x - 1,
                            bbox.min_y + 4,
                            bbox.min_z + 1,
                            Facing::West,
                            i,
                            mine_type,
                            structure_seed,
                        );
                    }
                    if rand.next_boolean() {
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.max_x + 1,
                            bbox.min_y + 4,
                            bbox.min_z + 1,
                            Facing::East,
                            i,
                            mine_type,
                            structure_seed,
                        );
                    }
                    if rand.next_boolean() {
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x + 1,
                            bbox.min_y + 4,
                            bbox.max_z + 1,
                            Facing::South,
                            i,
                            mine_type,
                            structure_seed,
                        );
                    }
                }
            }

            MineshaftKind::Stairs => {
                let i = component_type;
                let facing = self.base.coord().unwrap_or(Facing::North);
                match facing {
                    Facing::North => {
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x,
                            bbox.min_y,
                            bbox.min_z - 1,
                            Facing::North,
                            i,
                            mine_type,
                            structure_seed,
                        );
                    }
                    Facing::South => {
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x,
                            bbox.min_y,
                            bbox.max_z + 1,
                            Facing::South,
                            i,
                            mine_type,
                            structure_seed,
                        );
                    }
                    Facing::West => {
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.min_x - 1,
                            bbox.min_y,
                            bbox.min_z,
                            Facing::West,
                            i,
                            mine_type,
                            structure_seed,
                        );
                    }
                    Facing::East => {
                        build_next(
                            index,
                            pieces,
                            rand,
                            bbox.max_x + 1,
                            bbox.min_y,
                            bbox.min_z,
                            Facing::East,
                            i,
                            mine_type,
                            structure_seed,
                        );
                    }
                }
            }
        }
    }
}

fn build_start(
    world: &impl GenWorld,
    rand: &mut JavaRandom,
    chunk_x: i32,
    chunk_z: i32,
    mine_type: MineshaftType,
    structure_seed: u64,
) -> Vec<MineshaftPiece> {
    let mut room = new_room(
        0,
        rand,
        chunk_x * 16 + 2,
        chunk_z * 16 + 2,
        mine_type,
        structure_seed,
    );
    let mut pieces = vec![Slot::Pending(*room.bbox())];
    room.build_component(0, &mut pieces, rand, structure_seed);
    pieces[0] = Slot::Done(room);

    let mut bbox = empty_bbox();
    for slot in &pieces {
        bbox.expand_to(slot.bbox());
    }

    if mine_type == MineshaftType::Mesa {
        let i = -5;
        let j = world.sea_level() - bbox.max_y + (bbox.max_y - bbox.min_y + 1) / 2 - i;
        for slot in &mut pieces {
            if let Slot::Done(piece) = slot {
                piece.offset(0, j, 0);
            }
        }
    } else {
        let i = world.sea_level() - 10;
        let mut j = (bbox.max_y - bbox.min_y + 1) + 1;
        if j < i {
            j += rand.next_int_bounded(i - j);
        }
        let k = j - bbox.max_y;
        for slot in &mut pieces {
            if let Slot::Done(piece) = slot {
                piece.offset(0, k, 0);
            }
        }
    }

    pieces
        .into_iter()
        .filter_map(|slot| match slot {
            Slot::Done(piece) => Some(piece),
            Slot::Pending(_) => None,
        })
        .collect()
}

/// `MapGenMineshaft.generateStructure` restricted to one chunk.
pub fn generate_mineshaft<W: GenWorld>(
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
    let structure_seed = seed as u64;
    let mut generated = false;
    for dz in -SEARCH_RADIUS..=SEARCH_RADIUS {
        for dx in -SEARCH_RADIUS..=SEARCH_RADIUS {
            let sx = chunk_x + dx;
            let sz = chunk_z + dz;
            let mut rand = map_gen_random(seed, sx, sz);
            rand.next_int();
            if !(rand.next_double() < CHANCE && rand.next_int_bounded(80) < sx.abs().max(sz.abs()))
            {
                continue;
            }
            let biome = world.biome(sx * 16 + 8, sz * 16 + 8);
            let mine_type = if biome.is_mesa() {
                MineshaftType::Mesa
            } else {
                MineshaftType::Normal
            };
            let mut pieces = build_start(world, &mut rand, sx, sz, mine_type, structure_seed);
            for piece in &mut pieces {
                if piece.bbox().intersects(&clip) {
                    piece.generate(world, &clip);
                }
            }
            generated = true;
        }
    }
    generated
}

fn sky_light<W: GenWorld>(world: &W, x: i32, y: i32, z: i32) -> i32 {
    // No light engine during world generation: a block under solid terrain is
    // dark, anything at or above the surface column is exposed to the sky.
    if world.column_height(x, z) > y + 1 {
        0
    } else {
        15
    }
}

fn is_liquid_in_bbox<W: GenWorld>(base: &PieceBase, world: &W, clip: &BoundingBox) -> bool {
    let bb = base.bbox();
    let i = (bb.min_x - 1).max(clip.min_x);
    let j = (bb.min_y - 1).max(clip.min_y);
    let k = (bb.min_z - 1).max(clip.min_z);
    let l = (bb.max_x + 1).min(clip.max_x);
    let i1 = (bb.max_y + 1).min(clip.max_y);
    let j1 = (bb.max_z + 1).min(clip.max_z);

    for x in i..=l {
        for z in k..=j1 {
            if is_liquid(world.id(x, j, z)) || is_liquid(world.id(x, i1, z)) {
                return true;
            }
        }
    }
    for x in i..=l {
        for y in j..=i1 {
            if is_liquid(world.id(x, y, k)) || is_liquid(world.id(x, y, j1)) {
                return true;
            }
        }
    }
    for z in k..=j1 {
        for y in j..=i1 {
            if is_liquid(world.id(i, y, z)) || is_liquid(world.id(l, y, z)) {
                return true;
            }
        }
    }
    false
}

fn randomly_place<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    chance: f32,
    pos: (i32, i32, i32),
    state: (u8, u8),
) {
    let (x, y, z) = pos;
    if hash_float(base.piece_seed(), x, y, z) < chance {
        base.set_block(world, clip, x, y, z, state);
    }
}

#[allow(clippy::too_many_arguments)]
fn randomly_fill<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    chance: f32,
    x_min: i32,
    y_min: i32,
    z_min: i32,
    x_max: i32,
    y_max: i32,
    z_max: i32,
    boundary: (u8, u8),
    inside: (u8, u8),
    existing_only: bool,
    light_limit: i32,
) {
    for y in y_min..=y_max {
        for x in x_min..=x_max {
            for z in z_min..=z_max {
                if hash_float(base.piece_seed(), x, y, z) <= chance
                    && (!existing_only || base.block_at(world, clip, x, y, z).0 != AIR)
                    && (light_limit <= 0
                        || sky_light(
                            world,
                            base.x_with_offset(x, z),
                            base.y_with_offset(y),
                            base.z_with_offset(x, z),
                        ) < light_limit)
                {
                    let state = if y != y_min
                        && y != y_max
                        && x != x_min
                        && x != x_max
                        && z != z_min
                        && z != z_max
                    {
                        inside
                    } else {
                        boundary
                    };
                    base.set_block(world, clip, x, y, z, state);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn randomly_rare_fill<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    x_min: i32,
    y_min: i32,
    z_min: i32,
    x_max: i32,
    y_max: i32,
    z_max: i32,
    state: (u8, u8),
    exclude_air: bool,
) {
    let fx = (x_max - x_min + 1) as f32;
    let fy = (y_max - y_min + 1) as f32;
    let fz = (z_max - z_min + 1) as f32;
    let cx = x_min as f32 + fx / 2.0;
    let cz = z_min as f32 + fz / 2.0;

    for y in y_min..=y_max {
        let ny = (y - y_min) as f32 / fy;
        for x in x_min..=x_max {
            let nx = (x as f32 - cx) / (fx * 0.5);
            for z in z_min..=z_max {
                let nz = (z as f32 - cz) / (fz * 0.5);
                if (!exclude_air || base.block_at(world, clip, x, y, z).0 != AIR)
                    && nx * nx + ny * ny + nz * nz <= 1.05
                {
                    base.set_block(world, clip, x, y, z, state);
                }
            }
        }
    }
}

impl MineshaftPiece {
    fn generate<W: GenWorld>(&mut self, world: &mut W, clip: &BoundingBox) -> bool {
        let mine_type = self.mine_type;
        let (ok, placed_spawner) = match &self.kind {
            MineshaftKind::Room { entrances } => (
                Self::generate_room(&self.base, world, clip, entrances),
                false,
            ),
            MineshaftKind::Corridor {
                has_rails,
                has_spiders,
                section_count,
                ..
            } => Self::generate_corridor(
                &self.base,
                world,
                clip,
                mine_type,
                *has_rails,
                *has_spiders,
                *section_count,
            ),
            MineshaftKind::Cross {
                is_multiple_floors, ..
            } => (
                Self::generate_cross(&self.base, world, clip, *is_multiple_floors),
                false,
            ),
            MineshaftKind::Stairs => (Self::generate_stairs(&self.base, world, clip), false),
        };
        if placed_spawner {
            if let MineshaftKind::Corridor { spawner_placed, .. } = &mut self.kind {
                *spawner_placed = true;
            }
        }
        ok
    }

    fn generate_room<W: GenWorld>(
        base: &PieceBase,
        world: &mut W,
        clip: &BoundingBox,
        entrances: &[BoundingBox],
    ) -> bool {
        if is_liquid_in_bbox(base, world, clip) {
            return false;
        }
        let b = *base.bbox();
        base.fill_with_blocks(
            world,
            clip,
            b.min_x,
            b.min_y,
            b.min_z,
            b.max_x,
            b.min_y,
            b.max_z,
            (DIRT, 0),
            (AIR, 0),
            true,
        );
        base.fill_with_air(
            world,
            clip,
            b.min_x,
            b.min_y + 1,
            b.min_z,
            b.max_x,
            (b.min_y + 3).min(b.max_y),
            b.max_z,
        );
        for entrance in entrances {
            base.fill_with_air(
                world,
                clip,
                entrance.min_x,
                entrance.max_y - 2,
                entrance.min_z,
                entrance.max_x,
                entrance.max_y,
                entrance.max_z,
            );
        }
        randomly_rare_fill(
            base,
            world,
            clip,
            b.min_x,
            b.min_y + 4,
            b.min_z,
            b.max_x,
            b.max_y,
            b.max_z,
            (AIR, 0),
            false,
        );
        true
    }

    fn generate_cross<W: GenWorld>(
        base: &PieceBase,
        world: &mut W,
        clip: &BoundingBox,
        is_multiple_floors: bool,
    ) -> bool {
        if is_liquid_in_bbox(base, world, clip) {
            return false;
        }
        let b = *base.bbox();
        let planks = (PLANKS, 0);
        if is_multiple_floors {
            base.fill_with_air(
                world,
                clip,
                b.min_x + 1,
                b.min_y,
                b.min_z,
                b.max_x - 1,
                b.min_y + 2,
                b.max_z,
            );
            base.fill_with_air(
                world,
                clip,
                b.min_x,
                b.min_y,
                b.min_z + 1,
                b.max_x,
                b.min_y + 2,
                b.max_z - 1,
            );
            base.fill_with_air(
                world,
                clip,
                b.min_x + 1,
                b.max_y - 2,
                b.min_z,
                b.max_x - 1,
                b.max_y,
                b.max_z,
            );
            base.fill_with_air(
                world,
                clip,
                b.min_x,
                b.max_y - 2,
                b.min_z + 1,
                b.max_x,
                b.max_y,
                b.max_z - 1,
            );
            base.fill_with_air(
                world,
                clip,
                b.min_x + 1,
                b.min_y + 3,
                b.min_z + 1,
                b.max_x - 1,
                b.min_y + 3,
                b.max_z - 1,
            );
        } else {
            base.fill_with_air(
                world,
                clip,
                b.min_x + 1,
                b.min_y,
                b.min_z,
                b.max_x - 1,
                b.max_y,
                b.max_z,
            );
            base.fill_with_air(
                world,
                clip,
                b.min_x,
                b.min_y,
                b.min_z + 1,
                b.max_x,
                b.max_y,
                b.max_z - 1,
            );
        }
        cross_post(
            base,
            world,
            clip,
            (b.min_x + 1, b.min_y, b.min_z + 1),
            b.max_y,
            planks,
        );
        cross_post(
            base,
            world,
            clip,
            (b.min_x + 1, b.min_y, b.max_z - 1),
            b.max_y,
            planks,
        );
        cross_post(
            base,
            world,
            clip,
            (b.max_x - 1, b.min_y, b.min_z + 1),
            b.max_y,
            planks,
        );
        cross_post(
            base,
            world,
            clip,
            (b.max_x - 1, b.min_y, b.max_z - 1),
            b.max_y,
            planks,
        );

        for x in b.min_x..=b.max_x {
            for z in b.min_z..=b.max_z {
                if base.block_at(world, clip, x, b.min_y - 1, z).0 == AIR
                    && sky_light(world, x, b.min_y - 1, z) < 8
                {
                    base.set_block(world, clip, x, b.min_y - 1, z, planks);
                }
            }
        }
        true
    }

    fn generate_stairs<W: GenWorld>(base: &PieceBase, world: &mut W, clip: &BoundingBox) -> bool {
        if is_liquid_in_bbox(base, world, clip) {
            return false;
        }
        base.fill_with_air(world, clip, 0, 5, 0, 2, 7, 1);
        base.fill_with_air(world, clip, 0, 0, 7, 2, 2, 8);
        for i in 0..5 {
            let dy = if i < 4 { 1 } else { 0 };
            base.fill_with_air(world, clip, 0, 5 - i - dy, 2 + i, 2, 7 - i, 2 + i);
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_corridor<W: GenWorld>(
        base: &PieceBase,
        world: &mut W,
        clip: &BoundingBox,
        mine_type: MineshaftType,
        has_rails: bool,
        has_spiders: bool,
        section_count: i32,
    ) -> (bool, bool) {
        if is_liquid_in_bbox(base, world, clip) {
            return (false, false);
        }
        let planks = mine_type.planks();
        let i1 = section_count * 5 - 1;
        base.fill_with_blocks(world, clip, 0, 0, 0, 2, 1, i1, (AIR, 0), (AIR, 0), false);
        randomly_fill(
            base,
            world,
            clip,
            0.8,
            0,
            2,
            0,
            2,
            2,
            i1,
            (AIR, 0),
            (AIR, 0),
            false,
            0,
        );
        if has_spiders {
            randomly_fill(
                base,
                world,
                clip,
                0.6,
                0,
                0,
                0,
                2,
                1,
                i1,
                (WEB, 0),
                (AIR, 0),
                false,
                8,
            );
        }

        let mut spawner_placed = false;
        for j1 in 0..section_count {
            let k1 = 2 + j1 * 5;
            place_support(base, world, clip, mine_type, (0, 0), k1, (2, 2));
            place_web(base, world, clip, 0.1, 0, 2, k1 - 1);
            place_web(base, world, clip, 0.1, 2, 2, k1 - 1);
            place_web(base, world, clip, 0.1, 0, 2, k1 + 1);
            place_web(base, world, clip, 0.1, 2, 2, k1 + 1);
            place_web(base, world, clip, 0.05, 0, 2, k1 - 2);
            place_web(base, world, clip, 0.05, 2, 2, k1 - 2);
            place_web(base, world, clip, 0.05, 0, 2, k1 + 2);
            place_web(base, world, clip, 0.05, 2, 2, k1 + 2);

            if hash_float(base.piece_seed(), 41, 0, k1) < 0.01 {
                generate_chest(base, world, clip, 2, 0, k1 - 1);
            }
            if hash_float(base.piece_seed(), 42, 0, k1) < 0.01 {
                generate_chest(base, world, clip, 0, 0, k1 + 1);
            }

            if has_spiders && !spawner_placed && spawner_at_section(base.piece_seed(), k1) {
                let i2 = k1 - 1 + (hash_float(base.piece_seed(), 43, 0, k1) * 3.0) as i32;
                let (x, y, z) = base.world_pos(1, 0, i2);
                if clip.is_inside(x, y, z) && sky_light(world, x, y, z) < 8 {
                    spawner_placed = true;
                    base.set_block(world, clip, 1, 0, i2, (MOB_SPAWNER, 0));
                }
            }
        }

        for l2 in 0..=2 {
            for i3 in 0..=i1 {
                if base.block_at(world, clip, l2, -1, i3).0 == AIR
                    && sky_light(
                        world,
                        base.x_with_offset(l2, i3),
                        base.y_with_offset(-1),
                        base.z_with_offset(l2, i3),
                    ) < 8
                {
                    base.set_block(world, clip, l2, -1, i3, planks);
                }
            }
        }

        if has_rails {
            for j3 in 0..=i1 {
                let below = base.block_at(world, clip, 1, -1, j3);
                if below.0 != AIR && is_full_block(below.0) {
                    let (x, y, z) = base.world_pos(1, 0, j3);
                    let chance = if sky_light(world, x, y, z) > 8 {
                        0.9
                    } else {
                        0.7
                    };
                    if hash_float(base.piece_seed(), 51, 0, j3) < chance {
                        let shape = if hash_float(base.piece_seed(), 52, 0, j3) < 0.5 {
                            0
                        } else {
                            1
                        };
                        base.set_block(world, clip, 1, 0, j3, (RAIL, shape));
                    }
                }
            }
        }
        (true, spawner_placed)
    }
}

fn spawner_at_section(seed: u64, section: i32) -> bool {
    hash_float(seed, 61, 0, section) < 0.05
}

fn cross_post<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    pos: (i32, i32, i32),
    max_y: i32,
    planks: (u8, u8),
) {
    let (x, y, z) = pos;
    if base.block_at(world, clip, x, max_y + 1, z).0 != AIR {
        base.fill_with_blocks(world, clip, x, y, z, x, max_y, z, planks, (AIR, 0), false);
    }
}

fn place_web<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    chance: f32,
    x: i32,
    y: i32,
    z: i32,
) {
    let (wx, wy, wz) = base.world_pos(x, y, z);
    if sky_light(world, wx, wy, wz) < 8 {
        randomly_place(base, world, clip, chance, (x, y, z), (WEB, 0));
    }
}

fn place_support<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    mine_type: MineshaftType,
    from: (i32, i32),
    z: i32,
    to: (i32, i32),
) {
    let (x1, y1) = from;
    let (x2, y2) = to;
    if !support_roof_clear(base, world, clip, x1, x2, y2, z) {
        return;
    }
    let planks = mine_type.planks();
    let fence = mine_type.fence();
    base.fill_with_blocks(
        world,
        clip,
        x1,
        y1,
        z,
        x1,
        y2 - 1,
        z,
        fence,
        (AIR, 0),
        false,
    );
    base.fill_with_blocks(
        world,
        clip,
        x2,
        y1,
        z,
        x2,
        y2 - 1,
        z,
        fence,
        (AIR, 0),
        false,
    );
    if hash_float(base.piece_seed(), 71, y2, z) < 0.25 {
        base.fill_with_blocks(world, clip, x1, y2, z, x1, y2, z, planks, (AIR, 0), false);
        base.fill_with_blocks(world, clip, x2, y2, z, x2, y2, z, planks, (AIR, 0), false);
    } else {
        base.fill_with_blocks(world, clip, x1, y2, z, x2, y2, z, planks, (AIR, 0), false);
        randomly_place(base, world, clip, 0.05, (x1 + 1, y2, z - 1), (TORCH, 4));
        randomly_place(base, world, clip, 0.05, (x1 + 1, y2, z + 1), (TORCH, 3));
    }
}

fn support_roof_clear<W: GenWorld>(
    base: &PieceBase,
    world: &W,
    clip: &BoundingBox,
    x_min: i32,
    x_max: i32,
    y: i32,
    z: i32,
) -> bool {
    for x in x_min..=x_max {
        if base.block_at(world, clip, x, y + 1, z).0 == AIR {
            return false;
        }
    }
    true
}

fn generate_chest<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    x: i32,
    y: i32,
    z: i32,
) -> bool {
    let (bx, by, bz) = base.world_pos(x, y, z);
    if clip.is_inside(bx, by, bz)
        && world.block(bx, by, bz).0 == AIR
        && world.block(bx, by - 1, bz).0 != AIR
    {
        // Vanilla `StructureMineshaftPieces.Corridor.generateChest` places a
        // rail and spawns a chest minecart on it instead of a chest block.
        let shape = if hash_float(base.piece_seed(), 81, y, z) < 0.5 {
            0
        } else {
            1
        };
        base.set_block(world, clip, x, y, z, (RAIL, shape));
        world.spawn_minecart_chest(MinecartSpawn {
            x: bx as f32 + 0.5,
            y: by as f32 + 0.5,
            z: bz as f32 + 0.5,
            loot_seed: hash_u64(base.piece_seed(), 82, y, z) as i64,
        });
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worldgen::biome::Biome;
    use std::collections::{HashMap, HashSet};

    struct MockWorld {
        edits: HashMap<(i32, i32, i32), (u8, u8)>,
        biome: Biome,
        spawns: Vec<MinecartSpawn>,
    }

    impl MockWorld {
        fn new(biome: Biome) -> Self {
            Self {
                edits: HashMap::new(),
                biome,
                spawns: Vec::new(),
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
            self.edits.get(&(x, y, z)).copied().unwrap_or({
                if y < 60 {
                    (STONE, 0)
                } else {
                    (AIR, 0)
                }
            })
        }
        fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8, meta: u8) {
            self.edits.insert((x, y, z), (id, meta));
        }
        fn spawn_minecart_chest(&mut self, spawn: MinecartSpawn) {
            self.spawns.push(spawn);
        }
        fn biome(&self, _x: i32, _z: i32) -> Biome {
            self.biome
        }
    }

    fn find_start(seed: i64) -> (i32, i32) {
        for cx in 0..64 {
            for cz in 0..64 {
                let mut rand = map_gen_random(seed, cx, cz);
                rand.next_int();
                if rand.next_double() < CHANCE && rand.next_int_bounded(80) < cx.abs().max(cz.abs())
                {
                    return (cx, cz);
                }
            }
        }
        panic!("seed must have a mineshaft start");
    }

    fn build_pieces(seed: i64, cx: i32, cz: i32) -> Vec<MineshaftPiece> {
        let world = MockWorld::new(Biome::PLAINS);
        let mut rand = map_gen_random(seed, cx, cz);
        rand.next_int();
        let _ = rand.next_double();
        let _ = rand.next_int_bounded(80);
        build_start(
            &world,
            &mut rand,
            cx,
            cz,
            MineshaftType::Normal,
            seed as u64,
        )
    }

    fn generate_area(pieces: &mut [MineshaftPiece]) -> MockWorld {
        let mut world = MockWorld::new(Biome::PLAINS);
        let mut union = empty_bbox();
        for piece in pieces.iter() {
            union.expand_to(piece.bbox());
        }
        for cz in (union.min_z >> 4) - 1..=(union.max_z >> 4) + 1 {
            for cx in (union.min_x >> 4) - 1..=(union.max_x >> 4) + 1 {
                let clip =
                    BoundingBox::new(cx * 16 + 8, 1, cz * 16 + 8, cx * 16 + 23, 127, cz * 16 + 23);
                for piece in pieces.iter_mut() {
                    if piece.bbox().intersects(&clip) {
                        piece.generate(&mut world, &clip);
                    }
                }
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
    fn mineshaft_piece_tree_is_deterministic() {
        let seed = 1234i64;
        let (cx, cz) = find_start(seed);
        let first = build_pieces(seed, cx, cz);
        let second = build_pieces(seed, cx, cz);
        assert!(first.len() > 1, "start room must branch");
        assert_eq!(first.len(), second.len());
        for (a, b) in first.iter().zip(second.iter()) {
            assert_eq!(a.bbox(), b.bbox());
        }
    }

    #[test]
    fn mineshaft_generates_vanilla_blocks_across_chunks() {
        let seed = 1234i64;
        let (cx, cz) = find_start(seed);
        let mut pieces = build_pieces(seed, cx, cz);
        let mut union = empty_bbox();
        for piece in &pieces {
            union.expand_to(piece.bbox());
        }
        let world = generate_area(&mut pieces);
        assert!(count(&world, PLANKS) > 0, "no plank supports");
        assert!(count(&world, FENCE) > 0, "no fence supports");

        // Regression: Room/Cross have no orientation, so their absolute Y must
        // not be offset a second time by the piece's minY.
        for &(x, y, z) in world.edits.keys() {
            assert!(
                y >= union.min_y - 1 && y <= union.max_y + 1,
                "edit ({x}, {y}, {z}) outside mineshaft Y range {}..={}",
                union.min_y - 1,
                union.max_y + 1
            );
        }

        let mut chunks = HashSet::new();
        for &(x, _, z) in world.edits.keys() {
            chunks.insert((x >> 4, z >> 4));
        }
        assert!(chunks.len() > 1, "mineshaft should span chunks: {chunks:?}");
    }

    #[test]
    fn chest_spawns_rail_and_chest_minecart() {
        let mut world = MockWorld::new(Biome::PLAINS);
        let bbox = BoundingBox::new(0, 50, 0, 4, 55, 4);
        let base = PieceBase::from_bbox(Some(Facing::South), bbox, 42);
        let clip = BoundingBox::new(-8, 0, -8, 8, 127, 8);
        assert!(generate_chest(&base, &mut world, &clip, 0, 10, 0));

        // Rail is placed where the old code wrote a chest block.
        assert_eq!(world.edits.get(&(0, 60, 0)).map(|s| s.0), Some(RAIL));
        // And the chest minecart is queued at the block centre.
        assert_eq!(world.spawns.len(), 1);
        let spawn = &world.spawns[0];
        assert_eq!((spawn.x, spawn.y, spawn.z), (0.5, 60.5, 0.5));
        assert_ne!(spawn.loot_seed, 0);
    }

    #[test]
    fn piece_y_offset_only_applies_with_orientation() {
        let bbox = BoundingBox::new(0, 50, 0, 2, 55, 2);
        // Java `getYWithOffset`: no offset when coordBaseMode is null.
        let no_coord = PieceBase::from_bbox(None, bbox, 0);
        assert_eq!(no_coord.y_with_offset(7), 7);
        // With an orientation the piece-local Y is relative to the bbox.
        let oriented = PieceBase::from_bbox(Some(Facing::North), bbox, 0);
        assert_eq!(oriented.y_with_offset(7), 57);
    }

    #[test]
    fn generate_mineshaft_entry_point_finds_the_start() {
        let seed = 1234i64;
        let (cx, cz) = find_start(seed);
        let mut world = MockWorld::new(Biome::PLAINS);
        assert!(generate_mineshaft(&mut world, seed, cx, cz));
        assert!(count(&world, PLANKS) > 0);
    }
}
