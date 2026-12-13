//! Port of Java 1.12.2 `MapGenScatteredFeature` and
//! `ComponentScatteredFeaturePieces` (desert pyramid, jungle temple, swamp hut,
//! igloo).
//!
//! Placement follows vanilla exactly: scattered features live on a 32-chunk
//! grid (8-chunk separation), seeded through `World.setRandomSeed(..., 14357617)`,
//! and the piece itself is built from the `MapGenBase` RNG sequence of its start
//! chunk. Structure writes are clipped to the 16x16 post-process window vanilla
//! passes to `StructureStart.generateStructure`, so a structure spanning several
//! chunks is stitched together chunk by chunk.
//!
//! The igloo in vanilla is an NBT template (`igloo/igloo_top` ...). This build has
//! no template assets, so [`Igloo`] emits a built-in snow igloo with the same
//! footprint and an optional basement instead.

use super::biome::Biome;
use super::block_access::{is_liquid, GenWorld};
use super::java_random::JavaRandom;
use crate::blocks::ids::*;

const MAX_DISTANCE: i32 = 32;
const MIN_DISTANCE: i32 = 8;
const SCATTERED_SALT: i64 = 14_357_617;

/// Horizontal facing. Java's `EnumFacing.Plane.HORIZONTAL` order is
/// NORTH, EAST, SOUTH, WEST.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    pub(crate) fn horizontal_random(random: &mut JavaRandom) -> Self {
        match random.next_int_bounded(4) {
            0 => Self::North,
            1 => Self::East,
            2 => Self::South,
            _ => Self::West,
        }
    }

    pub(crate) fn is_z_axis(self) -> bool {
        matches!(self, Self::North | Self::South)
    }

    /// `EnumFacing.getFrontOffsetX`.
    pub(crate) fn offset_x(self) -> i32 {
        match self {
            Self::East => 1,
            Self::West => -1,
            _ => 0,
        }
    }

    /// `EnumFacing.getFrontOffsetZ`.
    pub(crate) fn offset_z(self) -> i32 {
        match self {
            Self::South => 1,
            Self::North => -1,
            _ => 0,
        }
    }

    /// `EnumFacing.getHorizontalIndex`: SOUTH=0, WEST=1, NORTH=2, EAST=3.
    pub(crate) fn horizontal_index(self) -> i32 {
        match self {
            Self::South => 0,
            Self::West => 1,
            Self::North => 2,
            Self::East => 3,
        }
    }

    /// `EnumFacing.rotateY` (clockwise seen from above).
    pub(crate) fn rotate_y(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
        }
    }

    /// `Mirror.LEFT_RIGHT`.
    pub(crate) fn mirror_left_right(self) -> Self {
        match self {
            Self::East => Self::West,
            Self::West => Self::East,
            other => other,
        }
    }
}

/// `StructureBoundingBox`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundingBox {
    pub min_x: i32,
    pub min_y: i32,
    pub min_z: i32,
    pub max_x: i32,
    pub max_y: i32,
    pub max_z: i32,
}

impl BoundingBox {
    pub(crate) fn new(
        min_x: i32,
        min_y: i32,
        min_z: i32,
        max_x: i32,
        max_y: i32,
        max_z: i32,
    ) -> Self {
        Self {
            min_x,
            min_y,
            min_z,
            max_x,
            max_y,
            max_z,
        }
    }

    /// 4-argument constructor used for the post-process window: Y covers the
    /// full world column.
    pub(crate) fn post_process(chunk_x: i32, chunk_z: i32, world_height: i32) -> Self {
        let x = chunk_x * 16 + 8;
        let z = chunk_z * 16 + 8;
        Self::new(x, 0, z, x + 15, world_height - 1, z + 15)
    }

    pub(crate) fn intersects(&self, other: &Self) -> bool {
        self.max_x >= other.min_x
            && self.min_x <= other.max_x
            && self.max_z >= other.min_z
            && self.min_z <= other.max_z
            && self.max_y >= other.min_y
            && self.min_y <= other.max_y
    }

    pub(crate) fn intersects_xz(&self, min_x: i32, min_z: i32, max_x: i32, max_z: i32) -> bool {
        self.max_x >= min_x && self.min_x <= max_x && self.max_z >= min_z && self.min_z <= max_z
    }

    pub(crate) fn create_proper(x1: i32, y1: i32, z1: i32, x2: i32, y2: i32, z2: i32) -> Self {
        Self::new(
            x1.min(x2),
            y1.min(y2),
            z1.min(z2),
            x1.max(x2),
            y1.max(y2),
            z1.max(z2),
        )
    }

    pub(crate) fn is_inside(&self, x: i32, y: i32, z: i32) -> bool {
        x >= self.min_x
            && x <= self.max_x
            && z >= self.min_z
            && z <= self.max_z
            && y >= self.min_y
            && y <= self.max_y
    }

    pub(crate) fn offset(&mut self, x: i32, y: i32, z: i32) {
        self.min_x += x;
        self.min_y += y;
        self.min_z += z;
        self.max_x += x;
        self.max_y += y;
        self.max_z += z;
    }

    pub(crate) fn expand_to(&mut self, other: &Self) {
        self.min_x = self.min_x.min(other.min_x);
        self.min_y = self.min_y.min(other.min_y);
        self.min_z = self.min_z.min(other.min_z);
        self.max_x = self.max_x.max(other.max_x);
        self.max_y = self.max_y.max(other.max_y);
        self.max_z = self.max_z.max(other.max_z);
    }
}

/// Shared `StructureComponent` state (`boundingBox`, `coordBaseMode`, sizes).
pub struct PieceBase {
    coord: Option<Facing>,
    bbox: BoundingBox,
    size_x: i32,
    size_z: i32,
    horizontal_pos: i32,
    /// Stable seed for per-position randomized block choices.
    piece_seed: u64,
}

impl PieceBase {
    pub(crate) fn new(
        random: &mut JavaRandom,
        pos: (i32, i32, i32),
        size: (i32, i32, i32),
        piece_seed: u64,
    ) -> Self {
        let (x, y, z) = pos;
        let (size_x, size_y, size_z) = size;
        let coord = Facing::horizontal_random(random);
        let bbox = if coord.is_z_axis() {
            BoundingBox::new(x, y, z, x + size_x - 1, y + size_y - 1, z + size_z - 1)
        } else {
            BoundingBox::new(x, y, z, x + size_z - 1, y + size_y - 1, z + size_x - 1)
        };
        Self {
            coord: Some(coord),
            bbox,
            size_x,
            size_z,
            horizontal_pos: -1,
            piece_seed,
        }
    }

    /// Piece with an explicit bounding box and orientation (mineshaft
    /// components, which do not roll a random rotation).
    pub(crate) fn from_bbox(coord: Option<Facing>, bbox: BoundingBox, piece_seed: u64) -> Self {
        Self {
            coord,
            bbox,
            size_x: bbox.max_x - bbox.min_x + 1,
            size_z: bbox.max_z - bbox.min_z + 1,
            horizontal_pos: -1,
            piece_seed,
        }
    }

    pub(crate) fn piece_seed(&self) -> u64 {
        self.piece_seed
    }

    pub(crate) fn coord(&self) -> Option<Facing> {
        self.coord
    }

    pub(crate) fn offset(&mut self, x: i32, y: i32, z: i32) {
        self.bbox.offset(x, y, z);
    }

    pub(crate) fn bbox(&self) -> &BoundingBox {
        &self.bbox
    }

    pub(crate) fn x_with_offset(&self, x: i32, z: i32) -> i32 {
        match self.coord {
            None => x,
            Some(Facing::North | Facing::South) => self.bbox.min_x + x,
            Some(Facing::West) => self.bbox.max_x - z,
            Some(Facing::East) => self.bbox.min_x + z,
        }
    }

    pub(crate) fn y_with_offset(&self, y: i32) -> i32 {
        // Java `StructureComponent.getYWithOffset`: the Y offset is only
        // applied when the component has an orientation (`coordBaseMode`).
        // Room/Cross mineshaft pieces have none and pass absolute Y values.
        match self.coord {
            None => y,
            Some(_) => y + self.bbox.min_y,
        }
    }

    pub(crate) fn z_with_offset(&self, x: i32, z: i32) -> i32 {
        match self.coord {
            None => z,
            Some(Facing::North) => self.bbox.max_z - z,
            Some(Facing::South) => self.bbox.min_z + z,
            Some(Facing::West | Facing::East) => self.bbox.min_z + x,
        }
    }

    pub(crate) fn world_pos(&self, x: i32, y: i32, z: i32) -> (i32, i32, i32) {
        (
            self.x_with_offset(x, z),
            self.y_with_offset(y),
            self.z_with_offset(x, z),
        )
    }

    /// `StructureComponent.setBlockState`: clip, then apply mirror/rotation.
    pub(crate) fn set_block<W: GenWorld>(
        &self,
        world: &mut W,
        clip: &BoundingBox,
        x: i32,
        y: i32,
        z: i32,
        state: (u8, u8),
    ) {
        let (bx, by, bz) = self.world_pos(x, y, z);
        if clip.is_inside(bx, by, bz) {
            let state = match self.coord {
                Some(mode) => rotate_state(state, mode),
                None => state,
            };
            world.set_block(bx, by, bz, state.0, state.1);
        }
    }

    /// `StructureComponent.getBlockStateFromPos`: air outside the clip.
    pub(crate) fn block_at<W: GenWorld>(
        &self,
        world: &W,
        clip: &BoundingBox,
        x: i32,
        y: i32,
        z: i32,
    ) -> (u8, u8) {
        let (bx, by, bz) = self.world_pos(x, y, z);
        if clip.is_inside(bx, by, bz) {
            world.block(bx, by, bz)
        } else {
            (AIR, 0)
        }
    }

    // Mirrors Java `StructureComponent.fillWithBlocks`; ~650 call sites pass a
    // full block volume, so introducing a parameter struct is a separate
    // mechanical migration rather than a local change.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fill_with_blocks<W: GenWorld>(
        &self,
        world: &mut W,
        clip: &BoundingBox,
        x_min: i32,
        y_min: i32,
        z_min: i32,
        x_max: i32,
        y_max: i32,
        z_max: i32,
        boundary: (u8, u8),
        inside: (u8, u8),
        existing_only: bool,
    ) {
        for y in y_min..=y_max {
            for x in x_min..=x_max {
                for z in z_min..=z_max {
                    if !existing_only || self.block_at(world, clip, x, y, z).0 != AIR {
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
                        self.set_block(world, clip, x, y, z, state);
                    }
                }
            }
        }
    }

    // See `fill_with_blocks`: same Java signature, same call-site volume.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fill_with_air<W: GenWorld>(
        &self,
        world: &mut W,
        clip: &BoundingBox,
        x_min: i32,
        y_min: i32,
        z_min: i32,
        x_max: i32,
        y_max: i32,
        z_max: i32,
    ) {
        self.fill_with_blocks(
            world,
            clip,
            x_min,
            y_min,
            z_min,
            x_max,
            y_max,
            z_max,
            (AIR, 0),
            (AIR, 0),
            false,
        );
    }

    /// `StructureComponent.fillWithRandomizedBlocks`.
    // See `fill_with_blocks`: same Java signature, same call-site volume.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fill_with_randomized<W: GenWorld>(
        &self,
        world: &mut W,
        clip: &BoundingBox,
        x_min: i32,
        y_min: i32,
        z_min: i32,
        x_max: i32,
        y_max: i32,
        z_max: i32,
        always_replace: bool,
        selector: BlockSelector,
    ) {
        for y in y_min..=y_max {
            for x in x_min..=x_max {
                for z in z_min..=z_max {
                    if !always_replace || self.block_at(world, clip, x, y, z).0 != AIR {
                        let roll = hash_float(self.piece_seed, x, y, z);
                        self.set_block(world, clip, x, y, z, selector.select(roll));
                    }
                }
            }
        }
    }

    /// `StructureComponent.replaceAirAndLiquidDownwards`.
    pub(crate) fn replace_air_and_liquid_downwards<W: GenWorld>(
        &self,
        world: &mut W,
        clip: &BoundingBox,
        state: (u8, u8),
        x: i32,
        y: i32,
        z: i32,
    ) {
        let (bx, mut by, bz) = self.world_pos(x, y, z);
        if !clip.is_inside(bx, by, bz) {
            return;
        }
        while by > 1 {
            let current = world.block(bx, by, bz);
            if current.0 != AIR && !is_liquid(current.0) {
                break;
            }
            world.set_block(bx, by, bz, state.0, state.1);
            by -= 1;
        }
    }

    /// `ComponentScatteredFeaturePieces.Feature.offsetToAverageGroundLevel`.
    ///
    /// Vanilla averages only the columns of the piece that fall inside the
    /// triggering chunk and remembers the result for the piece's lifetime. A
    /// stateless population pass has no piece lifetime, so the average is taken
    /// over the start chunk: it is deterministic, always inside the 3x3
    /// workspace, and keeps a structure at one height across chunk borders.
    pub(crate) fn offset_to_average_ground_level<W: GenWorld>(
        &mut self,
        world: &W,
        start_chunk_x: i32,
        start_chunk_z: i32,
        y_offset: i32,
    ) -> bool {
        if self.horizontal_pos >= 0 {
            return true;
        }
        let mut sum = 0i64;
        let mut count = 0i64;
        let average_ground = world.sea_level() + 1;
        for z in start_chunk_z * 16..start_chunk_z * 16 + 16 {
            for x in start_chunk_x * 16..start_chunk_x * 16 + 16 {
                let top = world.precip_height(x, z).max(average_ground);
                sum += top as i64;
                count += 1;
            }
        }
        if count == 0 {
            return false;
        }
        self.horizontal_pos = (sum / count) as i32;
        let dy = self.horizontal_pos - self.bbox.min_y + y_offset;
        self.bbox.offset(0, dy, 0);
        true
    }
}

/// `StructureComponent.BlockSelector`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BlockSelector {
    /// `ComponentScatteredFeaturePieces.JunglePyramid.Stones`.
    JungleStones,
}

impl BlockSelector {
    pub(crate) fn select(self, roll: f32) -> (u8, u8) {
        match self {
            Self::JungleStones => {
                if roll < 0.4 {
                    (COBBLESTONE, 0)
                } else {
                    (MOSSY_COBBLESTONE, 0)
                }
            }
        }
    }
}

/// Deterministic per-position hash, shared by structure block choices and
/// loot seeds.
pub(crate) fn hash_u64(seed: u64, x: i32, y: i32, z: i32) -> u64 {
    let mut h = seed
        ^ (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (z as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    h
}

/// Deterministic per-position value in `[0, 1)`, replacing the sequential
/// `Random` of `fillWithRandomizedBlocks`. A sequential RNG cannot be replayed
/// per chunk with the same results, while a coordinate hash gives every chunk
/// of one structure the same block choices.
pub(crate) fn hash_float(seed: u64, x: i32, y: i32, z: i32) -> f32 {
    ((hash_u64(seed, x, y, z) >> 40) as f32) / ((1u32 << 24) as f32)
}

// -----------------------------------------------------------------------------
// Block state helpers (Java state -> Bedrock legacy id/meta)
// -----------------------------------------------------------------------------

fn sandstone(meta: u8) -> (u8, u8) {
    (SANDSTONE, meta)
}

fn smooth_sandstone() -> (u8, u8) {
    sandstone(2)
}

fn chiseled_sandstone() -> (u8, u8) {
    sandstone(1)
}

/// Bedrock stair metadata: 0=EAST, 1=WEST, 2=SOUTH, 3=NORTH, bit 2 = upside down.
fn stairs(id: u8, facing: Facing, upside_down: bool) -> (u8, u8) {
    let meta = match facing {
        Facing::East => 0,
        Facing::West => 1,
        Facing::South => 2,
        Facing::North => 3,
    };
    (id, meta | if upside_down { 4 } else { 0 })
}

fn stairs_facing(meta: u8) -> Facing {
    match meta & 3 {
        0 => Facing::East,
        1 => Facing::West,
        2 => Facing::South,
        _ => Facing::North,
    }
}

/// Bedrock chest/dispenser metadata: NORTH=5, EAST=3, SOUTH=4, WEST=2.
fn container_meta(facing: Facing) -> u8 {
    match facing {
        Facing::North => 5,
        Facing::East => 3,
        Facing::South => 4,
        Facing::West => 2,
    }
}

fn container_facing(meta: u8) -> Facing {
    match meta {
        5 => Facing::North,
        3 => Facing::East,
        4 => Facing::South,
        _ => Facing::West,
    }
}

fn dispenser(facing: Facing) -> (u8, u8) {
    (DISPENSER, container_meta(facing))
}

fn tripwire_hook(facing: Facing, attached: bool) -> (u8, u8) {
    let base = match facing {
        Facing::East => 0,
        Facing::West => 1,
        Facing::South => 2,
        Facing::North => 3,
    };
    (TRIPWIRE_HOOK, base | if attached { 8 } else { 0 })
}

fn tripwire(attached: bool) -> (u8, u8) {
    (TRIPWIRE, if attached { 8 } else { 0 })
}

fn redstone_wire() -> (u8, u8) {
    (REDSTONE_WIRE, 0)
}

fn lever(_facing: Facing) -> (u8, u8) {
    // Bedrock lever metadata encodes the attachment face; the structure lever
    // is decorative, so keep a valid floor-mounted orientation.
    (LEVER, 0)
}

fn piston(id: u8, facing: Facing) -> (u8, u8) {
    // Bedrock legacy pistons use the Java facing index (0..5).
    let meta = match facing {
        Facing::North => 2,
        Facing::South => 3,
        Facing::West => 4,
        Facing::East => 5,
    };
    (id, meta)
}

fn repeater(facing: Facing) -> (u8, u8) {
    // Decorative: store the facing in the low bits, zero delay.
    let meta = match facing {
        Facing::East => 0,
        Facing::West => 1,
        Facing::South => 2,
        Facing::North => 3,
    };
    (UNPOWERED_REPEATER, meta)
}

fn vine(meta: u8) -> (u8, u8) {
    (VINE, meta)
}

fn stained_hardened_clay(meta: u8) -> (u8, u8) {
    (STAINED_HARDENED_CLAY, meta)
}

fn planks(meta: u8) -> (u8, u8) {
    (PLANKS, meta)
}

fn log(meta: u8) -> (u8, u8) {
    (LOG, meta)
}

/// Apply vanilla `StructureComponent.setBlockState` mirror + rotation to the
/// directional Bedrock states used by scattered features.
fn rotate_state(state: (u8, u8), mode: Facing) -> (u8, u8) {
    let (id, meta) = state;
    if is_stairs(id) {
        let facing = transform_facing(stairs_facing(meta), mode);
        return stairs(id, facing, meta & 4 != 0);
    }
    match id {
        CHEST | DISPENSER => {
            let facing = transform_facing(container_facing(meta), mode);
            (id, container_meta(facing))
        }
        _ => state,
    }
}

/// Every legacy stair id (they share Bedrock's 0..3 + upside-down metadata).
fn is_stairs(id: u8) -> bool {
    matches!(
        id,
        OAK_STAIRS
            | STONE_STAIRS
            | BRICK_STAIRS
            | STONE_BRICK_STAIRS
            | NETHER_BRICK_STAIRS
            | SANDSTONE_STAIRS
            | SPRUCE_STAIRS
            | BIRCH_STAIRS
            | JUNGLE_STAIRS
            | QUARTZ_STAIRS
            | ACACIA_STAIRS
            | DARK_OAK_STAIRS
            | RED_SANDSTONE_STAIRS
            | PURPUR_STAIRS
    )
}

/// Mirror then rotation, matching `StructureComponent.setCoordBaseMode`.
fn transform_facing(facing: Facing, mode: Facing) -> Facing {
    let (mirror, rotate) = match mode {
        Facing::North => (false, false),
        Facing::South => (true, false),
        Facing::West => (true, true),
        Facing::East => (false, true),
    };
    let mut out = if mirror {
        facing.mirror_left_right()
    } else {
        facing
    };
    if rotate {
        out = out.rotate_y();
    }
    out
}

// -----------------------------------------------------------------------------
// Desert pyramid
// -----------------------------------------------------------------------------

struct DesertPyramid {
    base: PieceBase,
    placed_chest: [bool; 4],
}

impl DesertPyramid {
    pub(crate) fn new(random: &mut JavaRandom, x: i32, z: i32, seed: u64) -> Self {
        Self {
            base: PieceBase::new(random, (x, 64, z), (21, 15, 21), seed),
            placed_chest: [false; 4],
        }
    }

    pub(crate) fn generate<W: GenWorld>(
        &mut self,
        world: &mut W,
        start_chunk_x: i32,
        start_chunk_z: i32,
        clip: &BoundingBox,
    ) -> bool {
        if !self
            .base
            .offset_to_average_ground_level(world, start_chunk_x, start_chunk_z, 0)
        {
            return false;
        }
        let b = &self.base;
        let size_x = b.size_x;
        let size_z = b.size_z;

        b.fill_with_blocks(
            world,
            clip,
            0,
            -4,
            0,
            size_x - 1,
            0,
            size_z - 1,
            sandstone(0),
            sandstone(0),
            false,
        );
        for i in 1..=9 {
            b.fill_with_blocks(
                world,
                clip,
                i,
                i,
                i,
                size_x - 1 - i,
                i,
                size_z - 1 - i,
                sandstone(0),
                sandstone(0),
                false,
            );
            b.fill_with_blocks(
                world,
                clip,
                i + 1,
                i,
                i + 1,
                size_x - 2 - i,
                i,
                size_z - 2 - i,
                (AIR, 0),
                (AIR, 0),
                false,
            );
        }
        for x in 0..size_x {
            for z in 0..size_z {
                b.replace_air_and_liquid_downwards(world, clip, sandstone(0), x, -5, z);
            }
        }

        let stair_n = stairs(SANDSTONE_STAIRS, Facing::North, false);
        let stair_s = stairs(SANDSTONE_STAIRS, Facing::South, false);
        let stair_e = stairs(SANDSTONE_STAIRS, Facing::East, false);
        let stair_w = stairs(SANDSTONE_STAIRS, Facing::West, false);
        let orange = !1u8 & 15;
        let blue = !11u8 & 15;

        b.fill_with_blocks(world, clip, 0, 0, 0, 4, 9, 4, sandstone(0), (AIR, 0), false);
        b.fill_with_blocks(
            world,
            clip,
            1,
            10,
            1,
            3,
            10,
            3,
            sandstone(0),
            sandstone(0),
            false,
        );
        b.set_block(world, clip, 2, 10, 0, stair_n);
        b.set_block(world, clip, 2, 10, 4, stair_s);
        b.set_block(world, clip, 0, 10, 2, stair_e);
        b.set_block(world, clip, 4, 10, 2, stair_w);
        b.fill_with_blocks(
            world,
            clip,
            size_x - 5,
            0,
            0,
            size_x - 1,
            9,
            4,
            sandstone(0),
            (AIR, 0),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            size_x - 4,
            10,
            1,
            size_x - 2,
            10,
            3,
            sandstone(0),
            sandstone(0),
            false,
        );
        b.set_block(world, clip, size_x - 3, 10, 0, stair_n);
        b.set_block(world, clip, size_x - 3, 10, 4, stair_s);
        b.set_block(world, clip, size_x - 5, 10, 2, stair_e);
        b.set_block(world, clip, size_x - 1, 10, 2, stair_w);
        b.fill_with_blocks(
            world,
            clip,
            8,
            0,
            0,
            12,
            4,
            4,
            sandstone(0),
            (AIR, 0),
            false,
        );
        b.fill_with_blocks(world, clip, 9, 1, 0, 11, 3, 4, (AIR, 0), (AIR, 0), false);
        b.set_block(world, clip, 9, 1, 1, smooth_sandstone());
        b.set_block(world, clip, 9, 2, 1, smooth_sandstone());
        b.set_block(world, clip, 9, 3, 1, smooth_sandstone());
        b.set_block(world, clip, 10, 3, 1, smooth_sandstone());
        b.set_block(world, clip, 11, 3, 1, smooth_sandstone());
        b.set_block(world, clip, 11, 2, 1, smooth_sandstone());
        b.set_block(world, clip, 11, 1, 1, smooth_sandstone());
        b.fill_with_blocks(world, clip, 4, 1, 1, 8, 3, 3, sandstone(0), (AIR, 0), false);
        b.fill_with_blocks(world, clip, 4, 1, 2, 8, 2, 2, (AIR, 0), (AIR, 0), false);
        b.fill_with_blocks(
            world,
            clip,
            12,
            1,
            1,
            16,
            3,
            3,
            sandstone(0),
            (AIR, 0),
            false,
        );
        b.fill_with_blocks(world, clip, 12, 1, 2, 16, 2, 2, (AIR, 0), (AIR, 0), false);
        b.fill_with_blocks(
            world,
            clip,
            5,
            4,
            5,
            size_x - 6,
            4,
            size_z - 6,
            sandstone(0),
            sandstone(0),
            false,
        );
        b.fill_with_blocks(world, clip, 9, 4, 9, 11, 4, 11, (AIR, 0), (AIR, 0), false);
        b.fill_with_blocks(
            world,
            clip,
            8,
            1,
            8,
            8,
            3,
            8,
            smooth_sandstone(),
            smooth_sandstone(),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            12,
            1,
            8,
            12,
            3,
            8,
            smooth_sandstone(),
            smooth_sandstone(),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            8,
            1,
            12,
            8,
            3,
            12,
            smooth_sandstone(),
            smooth_sandstone(),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            12,
            1,
            12,
            12,
            3,
            12,
            smooth_sandstone(),
            smooth_sandstone(),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            1,
            1,
            5,
            4,
            4,
            11,
            sandstone(0),
            sandstone(0),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            size_x - 5,
            1,
            5,
            size_x - 2,
            4,
            11,
            sandstone(0),
            sandstone(0),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            6,
            7,
            9,
            6,
            7,
            11,
            sandstone(0),
            sandstone(0),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            size_x - 7,
            7,
            9,
            size_x - 7,
            7,
            11,
            sandstone(0),
            sandstone(0),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            5,
            5,
            9,
            5,
            7,
            11,
            smooth_sandstone(),
            smooth_sandstone(),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            size_x - 6,
            5,
            9,
            size_x - 6,
            7,
            11,
            smooth_sandstone(),
            smooth_sandstone(),
            false,
        );
        b.set_block(world, clip, 5, 5, 10, (AIR, 0));
        b.set_block(world, clip, 5, 6, 10, (AIR, 0));
        b.set_block(world, clip, 6, 6, 10, (AIR, 0));
        b.set_block(world, clip, size_x - 6, 5, 10, (AIR, 0));
        b.set_block(world, clip, size_x - 6, 6, 10, (AIR, 0));
        b.set_block(world, clip, size_x - 7, 6, 10, (AIR, 0));
        b.fill_with_blocks(world, clip, 2, 4, 4, 2, 6, 4, (AIR, 0), (AIR, 0), false);
        b.fill_with_blocks(
            world,
            clip,
            size_x - 3,
            4,
            4,
            size_x - 3,
            6,
            4,
            (AIR, 0),
            (AIR, 0),
            false,
        );
        b.set_block(world, clip, 2, 4, 5, stair_n);
        b.set_block(world, clip, 2, 3, 4, stair_n);
        b.set_block(world, clip, size_x - 3, 4, 5, stair_n);
        b.set_block(world, clip, size_x - 3, 3, 4, stair_n);
        b.fill_with_blocks(
            world,
            clip,
            1,
            1,
            3,
            2,
            2,
            3,
            sandstone(0),
            sandstone(0),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            size_x - 3,
            1,
            3,
            size_x - 2,
            2,
            3,
            sandstone(0),
            sandstone(0),
            false,
        );
        b.set_block(world, clip, 1, 1, 2, sandstone(0));
        b.set_block(world, clip, size_x - 2, 1, 2, sandstone(0));
        b.set_block(world, clip, 1, 2, 2, (STONE_SLAB, 1));
        b.set_block(world, clip, size_x - 2, 2, 2, (STONE_SLAB, 1));
        b.set_block(world, clip, 2, 1, 2, stair_w);
        b.set_block(world, clip, size_x - 3, 1, 2, stair_e);
        b.fill_with_blocks(
            world,
            clip,
            4,
            3,
            5,
            4,
            3,
            18,
            sandstone(0),
            sandstone(0),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            size_x - 5,
            3,
            5,
            size_x - 5,
            3,
            17,
            sandstone(0),
            sandstone(0),
            false,
        );
        b.fill_with_blocks(world, clip, 3, 1, 5, 4, 2, 16, (AIR, 0), (AIR, 0), false);
        b.fill_with_blocks(
            world,
            clip,
            size_x - 6,
            1,
            5,
            size_x - 5,
            2,
            16,
            (AIR, 0),
            (AIR, 0),
            false,
        );

        let mut j1 = 5;
        while j1 <= 17 {
            b.set_block(world, clip, 4, 1, j1, smooth_sandstone());
            b.set_block(world, clip, 4, 2, j1, chiseled_sandstone());
            b.set_block(world, clip, size_x - 5, 1, j1, smooth_sandstone());
            b.set_block(world, clip, size_x - 5, 2, j1, chiseled_sandstone());
            j1 += 2;
        }

        b.set_block(world, clip, 10, 0, 7, stained_hardened_clay(orange));
        b.set_block(world, clip, 10, 0, 8, stained_hardened_clay(orange));
        b.set_block(world, clip, 9, 0, 9, stained_hardened_clay(orange));
        b.set_block(world, clip, 11, 0, 9, stained_hardened_clay(orange));
        b.set_block(world, clip, 8, 0, 10, stained_hardened_clay(orange));
        b.set_block(world, clip, 12, 0, 10, stained_hardened_clay(orange));
        b.set_block(world, clip, 7, 0, 10, stained_hardened_clay(orange));
        b.set_block(world, clip, 13, 0, 10, stained_hardened_clay(orange));
        b.set_block(world, clip, 9, 0, 11, stained_hardened_clay(orange));
        b.set_block(world, clip, 11, 0, 11, stained_hardened_clay(orange));
        b.set_block(world, clip, 10, 0, 12, stained_hardened_clay(orange));
        b.set_block(world, clip, 10, 0, 13, stained_hardened_clay(orange));
        b.set_block(world, clip, 10, 0, 10, stained_hardened_clay(blue));

        for x in [0, size_x - 1] {
            b.set_block(world, clip, x, 2, 1, smooth_sandstone());
            b.set_block(world, clip, x, 2, 2, stained_hardened_clay(orange));
            b.set_block(world, clip, x, 2, 3, smooth_sandstone());
            b.set_block(world, clip, x, 3, 1, smooth_sandstone());
            b.set_block(world, clip, x, 3, 2, stained_hardened_clay(orange));
            b.set_block(world, clip, x, 3, 3, smooth_sandstone());
            b.set_block(world, clip, x, 4, 1, stained_hardened_clay(orange));
            b.set_block(world, clip, x, 4, 2, chiseled_sandstone());
            b.set_block(world, clip, x, 4, 3, stained_hardened_clay(orange));
            b.set_block(world, clip, x, 5, 1, smooth_sandstone());
            b.set_block(world, clip, x, 5, 2, stained_hardened_clay(orange));
            b.set_block(world, clip, x, 5, 3, smooth_sandstone());
            b.set_block(world, clip, x, 6, 1, stained_hardened_clay(orange));
            b.set_block(world, clip, x, 6, 2, chiseled_sandstone());
            b.set_block(world, clip, x, 6, 3, stained_hardened_clay(orange));
            b.set_block(world, clip, x, 7, 1, stained_hardened_clay(orange));
            b.set_block(world, clip, x, 7, 2, stained_hardened_clay(orange));
            b.set_block(world, clip, x, 7, 3, stained_hardened_clay(orange));
            b.set_block(world, clip, x, 8, 1, smooth_sandstone());
            b.set_block(world, clip, x, 8, 2, smooth_sandstone());
            b.set_block(world, clip, x, 8, 3, smooth_sandstone());
        }

        let mut k2 = 2;
        while k2 <= size_x - 3 {
            b.set_block(world, clip, k2 - 1, 2, 0, smooth_sandstone());
            b.set_block(world, clip, k2, 2, 0, stained_hardened_clay(orange));
            b.set_block(world, clip, k2 + 1, 2, 0, smooth_sandstone());
            b.set_block(world, clip, k2 - 1, 3, 0, smooth_sandstone());
            b.set_block(world, clip, k2, 3, 0, stained_hardened_clay(orange));
            b.set_block(world, clip, k2 + 1, 3, 0, smooth_sandstone());
            b.set_block(world, clip, k2 - 1, 4, 0, stained_hardened_clay(orange));
            b.set_block(world, clip, k2, 4, 0, chiseled_sandstone());
            b.set_block(world, clip, k2 + 1, 4, 0, stained_hardened_clay(orange));
            b.set_block(world, clip, k2 - 1, 5, 0, smooth_sandstone());
            b.set_block(world, clip, k2, 5, 0, stained_hardened_clay(orange));
            b.set_block(world, clip, k2 + 1, 5, 0, smooth_sandstone());
            b.set_block(world, clip, k2 - 1, 6, 0, stained_hardened_clay(orange));
            b.set_block(world, clip, k2, 6, 0, chiseled_sandstone());
            b.set_block(world, clip, k2 + 1, 6, 0, stained_hardened_clay(orange));
            b.set_block(world, clip, k2 - 1, 7, 0, stained_hardened_clay(orange));
            b.set_block(world, clip, k2, 7, 0, stained_hardened_clay(orange));
            b.set_block(world, clip, k2 + 1, 7, 0, stained_hardened_clay(orange));
            b.set_block(world, clip, k2 - 1, 8, 0, smooth_sandstone());
            b.set_block(world, clip, k2, 8, 0, smooth_sandstone());
            b.set_block(world, clip, k2 + 1, 8, 0, smooth_sandstone());
            k2 += size_x - 3 - 2;
        }

        b.fill_with_blocks(
            world,
            clip,
            8,
            4,
            0,
            12,
            6,
            0,
            smooth_sandstone(),
            smooth_sandstone(),
            false,
        );
        b.set_block(world, clip, 8, 6, 0, (AIR, 0));
        b.set_block(world, clip, 12, 6, 0, (AIR, 0));
        b.set_block(world, clip, 9, 5, 0, stained_hardened_clay(orange));
        b.set_block(world, clip, 10, 5, 0, chiseled_sandstone());
        b.set_block(world, clip, 11, 5, 0, stained_hardened_clay(orange));
        b.fill_with_blocks(
            world,
            clip,
            8,
            -14,
            8,
            12,
            -11,
            12,
            smooth_sandstone(),
            smooth_sandstone(),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            8,
            -10,
            8,
            12,
            -10,
            12,
            chiseled_sandstone(),
            chiseled_sandstone(),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            8,
            -9,
            8,
            12,
            -9,
            12,
            smooth_sandstone(),
            smooth_sandstone(),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            8,
            -8,
            8,
            12,
            -1,
            12,
            sandstone(0),
            sandstone(0),
            false,
        );
        b.fill_with_blocks(
            world,
            clip,
            9,
            -11,
            9,
            11,
            -1,
            11,
            (AIR, 0),
            (AIR, 0),
            false,
        );
        b.set_block(world, clip, 10, -11, 10, (STONE_PRESSURE_PLATE, 0));
        b.fill_with_blocks(
            world,
            clip,
            9,
            -13,
            9,
            11,
            -13,
            11,
            (TNT, 0),
            (AIR, 0),
            false,
        );
        b.set_block(world, clip, 8, -11, 10, (AIR, 0));
        b.set_block(world, clip, 8, -10, 10, (AIR, 0));
        b.set_block(world, clip, 7, -10, 10, chiseled_sandstone());
        b.set_block(world, clip, 7, -11, 10, smooth_sandstone());
        b.set_block(world, clip, 12, -11, 10, (AIR, 0));
        b.set_block(world, clip, 12, -10, 10, (AIR, 0));
        b.set_block(world, clip, 13, -10, 10, chiseled_sandstone());
        b.set_block(world, clip, 13, -11, 10, smooth_sandstone());
        b.set_block(world, clip, 10, -11, 8, (AIR, 0));
        b.set_block(world, clip, 10, -10, 8, (AIR, 0));
        b.set_block(world, clip, 10, -10, 7, chiseled_sandstone());
        b.set_block(world, clip, 10, -11, 7, smooth_sandstone());
        b.set_block(world, clip, 10, -11, 12, (AIR, 0));
        b.set_block(world, clip, 10, -10, 12, (AIR, 0));
        b.set_block(world, clip, 10, -10, 13, chiseled_sandstone());
        b.set_block(world, clip, 10, -11, 13, smooth_sandstone());

        for facing in [Facing::South, Facing::West, Facing::North, Facing::East] {
            let index = facing.horizontal_index() as usize;
            if !self.placed_chest[index] {
                let cx = 10 + facing.offset_x() * 2;
                let cz = 10 + facing.offset_z() * 2;
                self.placed_chest[index] = place_chest(b, world, clip, cx, -11, cz, facing);
            }
        }
        true
    }
}

/// `StructureComponent.generateChest` (loot tables are not persisted by this
/// world format; the chest block is placed with a valid facing).
fn place_chest<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    x: i32,
    y: i32,
    z: i32,
    facing: Facing,
) -> bool {
    let (bx, by, bz) = base.world_pos(x, y, z);
    if clip.is_inside(bx, by, bz) && world.block(bx, by, bz).0 != CHEST {
        let state = rotate_state(
            (CHEST, container_meta(facing)),
            base.coord.unwrap_or(Facing::North),
        );
        world.set_block(bx, by, bz, state.0, state.1);
        true
    } else {
        false
    }
}

// -----------------------------------------------------------------------------
// Swamp hut
// -----------------------------------------------------------------------------

struct SwampHut {
    base: PieceBase,
}

impl SwampHut {
    pub(crate) fn new(random: &mut JavaRandom, x: i32, z: i32, seed: u64) -> Self {
        Self {
            base: PieceBase::new(random, (x, 64, z), (7, 7, 9), seed),
        }
    }

    pub(crate) fn generate<W: GenWorld>(
        &mut self,
        world: &mut W,
        start_chunk_x: i32,
        start_chunk_z: i32,
        clip: &BoundingBox,
    ) -> bool {
        if !self
            .base
            .offset_to_average_ground_level(world, start_chunk_x, start_chunk_z, 0)
        {
            return false;
        }
        let b = &self.base;
        let spruce = planks(1);

        b.fill_with_blocks(world, clip, 1, 1, 1, 5, 1, 7, spruce, spruce, false);
        b.fill_with_blocks(world, clip, 1, 4, 2, 5, 4, 7, spruce, spruce, false);
        b.fill_with_blocks(world, clip, 2, 1, 0, 4, 1, 0, spruce, spruce, false);
        b.fill_with_blocks(world, clip, 2, 2, 2, 3, 3, 2, spruce, spruce, false);
        b.fill_with_blocks(world, clip, 1, 2, 3, 1, 3, 6, spruce, spruce, false);
        b.fill_with_blocks(world, clip, 5, 2, 3, 5, 3, 6, spruce, spruce, false);
        b.fill_with_blocks(world, clip, 2, 2, 7, 4, 3, 7, spruce, spruce, false);
        b.fill_with_blocks(world, clip, 1, 0, 2, 1, 3, 2, log(0), log(0), false);
        b.fill_with_blocks(world, clip, 5, 0, 2, 5, 3, 2, log(0), log(0), false);
        b.fill_with_blocks(world, clip, 1, 0, 7, 1, 3, 7, log(0), log(0), false);
        b.fill_with_blocks(world, clip, 5, 0, 7, 5, 3, 7, log(0), log(0), false);
        b.set_block(world, clip, 2, 3, 2, (FENCE, 0));
        b.set_block(world, clip, 3, 3, 7, (FENCE, 0));
        b.set_block(world, clip, 1, 3, 4, (AIR, 0));
        b.set_block(world, clip, 5, 3, 4, (AIR, 0));
        b.set_block(world, clip, 5, 3, 5, (AIR, 0));
        // Flower pot with a red mushroom; Bedrock's legacy pot metadata has a
        // different contents table, so keep the pot itself valid and empty.
        b.set_block(world, clip, 1, 3, 5, (FLOWER_POT, 0));
        b.set_block(world, clip, 3, 2, 6, (CRAFTING_TABLE, 0));
        b.set_block(world, clip, 4, 2, 6, (CAULDRON, 0));
        b.set_block(world, clip, 1, 2, 1, (FENCE, 0));
        b.set_block(world, clip, 5, 2, 1, (FENCE, 0));

        let stair_n = stairs(SPRUCE_STAIRS, Facing::North, false);
        let stair_e = stairs(SPRUCE_STAIRS, Facing::East, false);
        let stair_w = stairs(SPRUCE_STAIRS, Facing::West, false);
        let stair_s = stairs(SPRUCE_STAIRS, Facing::South, false);
        b.fill_with_blocks(world, clip, 0, 4, 1, 6, 4, 1, stair_n, stair_n, false);
        b.fill_with_blocks(world, clip, 0, 4, 2, 0, 4, 7, stair_e, stair_e, false);
        b.fill_with_blocks(world, clip, 6, 4, 2, 6, 4, 7, stair_w, stair_w, false);
        b.fill_with_blocks(world, clip, 0, 4, 8, 6, 4, 8, stair_s, stair_s, false);

        // Support pillars under the hut.
        for i in (2..=7).step_by(5) {
            for j in (1..=5).step_by(4) {
                b.replace_air_and_liquid_downwards(world, clip, log(0), j, -1, i);
            }
        }
        // The vanilla witch entity is not spawned by world generation.
        true
    }
}

// -----------------------------------------------------------------------------
// Igloo
// -----------------------------------------------------------------------------

/// Built-in igloo. Vanilla places the `igloo/igloo_top`, `_middle` and
/// `_bottom` NBT templates; without template assets this keeps the vanilla
/// footprint (7x5x8), a snow shell, and the 50% underground room.
struct Igloo {
    base: PieceBase,
}

impl Igloo {
    pub(crate) fn new(random: &mut JavaRandom, x: i32, z: i32, seed: u64) -> Self {
        Self {
            base: PieceBase::new(random, (x, 64, z), (7, 5, 8), seed),
        }
    }

    pub(crate) fn generate<W: GenWorld>(
        &mut self,
        world: &mut W,
        start_chunk_x: i32,
        start_chunk_z: i32,
        clip: &BoundingBox,
    ) -> bool {
        if !self
            .base
            .offset_to_average_ground_level(world, start_chunk_x, start_chunk_z, -1)
        {
            return false;
        }
        let b = &self.base;

        // Snow floor and hollow shell.
        for x in 0..7 {
            for z in 0..8 {
                b.set_block(world, clip, x, 0, z, (SNOW, 0));
            }
        }
        for y in 1..=3 {
            for x in 0..7 {
                for z in 0..8 {
                    let edge = x == 0 || x == 6 || z == 0 || z == 7;
                    let corner = (x == 0 || x == 6) && (z == 0 || z == 7);
                    if edge && !corner {
                        let door = z == 0 && (x == 2 || x == 3) && y <= 2;
                        if !door {
                            b.set_block(world, clip, x, y, z, (SNOW, 0));
                        }
                    } else if !edge {
                        b.set_block(world, clip, x, y, z, (AIR, 0));
                    }
                }
            }
        }
        // Roof.
        for x in 0..7 {
            for z in 0..8 {
                let edge = x == 0 || x == 6 || z == 0 || z == 7;
                b.set_block(world, clip, x, 4, z, (SNOW, 0));
                if !edge {
                    b.set_block(world, clip, x, 4, z, (SNOW_LAYER, 0));
                }
            }
        }
        // Interior furnishing (vanilla top template).
        b.set_block(world, clip, 1, 1, 6, (FURNACE, 3));
        b.set_block(world, clip, 2, 1, 6, (CRAFTING_TABLE, 0));
        b.set_block(world, clip, 5, 1, 1, (CARPET, 14));
        b.set_block(world, clip, 5, 1, 2, (CARPET, 14));
        b.set_block(world, clip, 4, 2, 4, (TORCH, 0));

        // 50% chance of the basement, as in `randomIn.nextDouble() < 0.5`.
        let roll = hash_float(b.piece_seed, 7, 1, 8);
        if roll < 0.5 {
            let depth = 4 + (hash_float(b.piece_seed, 3, 5, 1) * 8.0) as i32;
            // Ladder shaft.
            for dy in 1..=depth {
                b.set_block(world, clip, 3, -dy, 5, (AIR, 0));
                b.set_block(world, clip, 2, -dy, 5, (LADDER, 2));
            }
            // Stone-brick room under the shaft.
            let room_top = -depth - 1;
            let room_bottom = -depth - 4;
            for y in room_bottom..=room_top {
                for x in 0..7 {
                    for z in 1..8 {
                        let wall = x == 0
                            || x == 6
                            || z == 1
                            || z == 7
                            || y == room_bottom
                            || y == room_top;
                        if wall {
                            b.set_block(world, clip, x, y, z, (STONEBRICK, 0));
                        } else {
                            b.set_block(world, clip, x, y, z, (AIR, 0));
                        }
                    }
                }
            }
            // Shaft opening into the room.
            for dy in 1..=depth {
                if -dy < room_top {
                    b.set_block(world, clip, 3, -dy, 5, (AIR, 0));
                }
            }
            b.set_block(world, clip, 5, room_top - 1, 5, (CHEST, 4));
            b.set_block(world, clip, 5, room_top - 1, 3, (FURNACE, 2));
            b.set_block(world, clip, 3, room_top - 1, 3, (CARPET, 14));
            b.set_block(world, clip, 4, room_top - 1, 3, (CARPET, 14));
        }
        true
    }
}

struct JunglePyramid {
    base: PieceBase,
    placed_main_chest: bool,
    placed_hidden_chest: bool,
    placed_trap1: bool,
    placed_trap2: bool,
}

impl JunglePyramid {
    pub(crate) fn new(random: &mut JavaRandom, x: i32, z: i32, seed: u64) -> Self {
        Self {
            base: PieceBase::new(random, (x, 64, z), (12, 10, 15), seed),
            placed_main_chest: false,
            placed_hidden_chest: false,
            placed_trap1: false,
            placed_trap2: false,
        }
    }

    pub(crate) fn generate<W: GenWorld>(
        &mut self,
        world: &mut W,
        start_chunk_x: i32,
        start_chunk_z: i32,
        clip: &BoundingBox,
    ) -> bool {
        if !self
            .base
            .offset_to_average_ground_level(world, start_chunk_x, start_chunk_z, 0)
        {
            return false;
        }
        let b = &self.base;
        let size_x = b.size_x;
        let size_z = b.size_z;
        let stones = BlockSelector::JungleStones;

        b.fill_with_randomized(
            world,
            clip,
            0,
            -4,
            0,
            size_x - 1,
            0,
            size_z - 1,
            false,
            stones,
        );
        b.fill_with_randomized(world, clip, 2, 1, 2, 9, 2, 2, false, stones);
        b.fill_with_randomized(world, clip, 2, 1, 12, 9, 2, 12, false, stones);
        b.fill_with_randomized(world, clip, 2, 1, 3, 2, 2, 11, false, stones);
        b.fill_with_randomized(world, clip, 9, 1, 3, 9, 2, 11, false, stones);
        b.fill_with_randomized(world, clip, 1, 3, 1, 10, 6, 1, false, stones);
        b.fill_with_randomized(world, clip, 1, 3, 13, 10, 6, 13, false, stones);
        b.fill_with_randomized(world, clip, 1, 3, 2, 1, 6, 12, false, stones);
        b.fill_with_randomized(world, clip, 10, 3, 2, 10, 6, 12, false, stones);
        b.fill_with_randomized(world, clip, 2, 3, 2, 9, 3, 12, false, stones);
        b.fill_with_randomized(world, clip, 2, 6, 2, 9, 6, 12, false, stones);
        b.fill_with_randomized(world, clip, 3, 7, 3, 8, 7, 11, false, stones);
        b.fill_with_randomized(world, clip, 4, 8, 4, 7, 8, 10, false, stones);
        b.fill_with_air(world, clip, 3, 1, 3, 8, 2, 11);
        b.fill_with_air(world, clip, 4, 3, 6, 7, 3, 9);
        b.fill_with_air(world, clip, 2, 4, 2, 9, 5, 12);
        b.fill_with_air(world, clip, 4, 6, 5, 7, 6, 9);
        b.fill_with_air(world, clip, 5, 7, 6, 6, 7, 8);
        b.fill_with_air(world, clip, 5, 1, 2, 6, 2, 2);
        b.fill_with_air(world, clip, 5, 2, 12, 6, 2, 12);
        b.fill_with_air(world, clip, 5, 5, 1, 6, 5, 1);
        b.fill_with_air(world, clip, 5, 5, 13, 6, 5, 13);
        b.set_block(world, clip, 1, 5, 5, (AIR, 0));
        b.set_block(world, clip, 10, 5, 5, (AIR, 0));
        b.set_block(world, clip, 1, 5, 9, (AIR, 0));
        b.set_block(world, clip, 10, 5, 9, (AIR, 0));

        for i in [0, 14] {
            b.fill_with_randomized(world, clip, 2, 4, i, 2, 5, i, false, stones);
            b.fill_with_randomized(world, clip, 4, 4, i, 4, 5, i, false, stones);
            b.fill_with_randomized(world, clip, 7, 4, i, 7, 5, i, false, stones);
            b.fill_with_randomized(world, clip, 9, 4, i, 9, 5, i, false, stones);
        }
        b.fill_with_randomized(world, clip, 5, 6, 0, 6, 6, 0, false, stones);
        for l in [0, 11] {
            for j in (2..=12).step_by(2) {
                b.fill_with_randomized(world, clip, l, 4, j, l, 5, j, false, stones);
            }
            b.fill_with_randomized(world, clip, l, 6, 5, l, 6, 5, false, stones);
            b.fill_with_randomized(world, clip, l, 6, 9, l, 6, 9, false, stones);
        }
        b.fill_with_randomized(world, clip, 2, 7, 2, 2, 9, 2, false, stones);
        b.fill_with_randomized(world, clip, 9, 7, 2, 9, 9, 2, false, stones);
        b.fill_with_randomized(world, clip, 2, 7, 12, 2, 9, 12, false, stones);
        b.fill_with_randomized(world, clip, 9, 7, 12, 9, 9, 12, false, stones);
        b.fill_with_randomized(world, clip, 4, 9, 4, 4, 9, 4, false, stones);
        b.fill_with_randomized(world, clip, 7, 9, 4, 7, 9, 4, false, stones);
        b.fill_with_randomized(world, clip, 4, 9, 10, 4, 9, 10, false, stones);
        b.fill_with_randomized(world, clip, 7, 9, 10, 7, 9, 10, false, stones);
        b.fill_with_randomized(world, clip, 5, 9, 7, 6, 9, 7, false, stones);

        let stone_stair_e = stairs(STONE_STAIRS, Facing::East, false);
        let stone_stair_w = stairs(STONE_STAIRS, Facing::West, false);
        let stone_stair_s = stairs(STONE_STAIRS, Facing::South, false);
        let stone_stair_n = stairs(STONE_STAIRS, Facing::North, false);
        b.set_block(world, clip, 5, 9, 6, stone_stair_n);
        b.set_block(world, clip, 6, 9, 6, stone_stair_n);
        b.set_block(world, clip, 5, 9, 8, stone_stair_s);
        b.set_block(world, clip, 6, 9, 8, stone_stair_s);
        b.set_block(world, clip, 4, 0, 0, stone_stair_n);
        b.set_block(world, clip, 5, 0, 0, stone_stair_n);
        b.set_block(world, clip, 6, 0, 0, stone_stair_n);
        b.set_block(world, clip, 7, 0, 0, stone_stair_n);
        b.set_block(world, clip, 4, 1, 8, stone_stair_n);
        b.set_block(world, clip, 4, 2, 9, stone_stair_n);
        b.set_block(world, clip, 4, 3, 10, stone_stair_n);
        b.set_block(world, clip, 7, 1, 8, stone_stair_n);
        b.set_block(world, clip, 7, 2, 9, stone_stair_n);
        b.set_block(world, clip, 7, 3, 10, stone_stair_n);
        b.fill_with_randomized(world, clip, 4, 1, 9, 4, 1, 9, false, stones);
        b.fill_with_randomized(world, clip, 7, 1, 9, 7, 1, 9, false, stones);
        b.fill_with_randomized(world, clip, 4, 1, 10, 7, 2, 10, false, stones);
        b.fill_with_randomized(world, clip, 5, 4, 5, 6, 4, 5, false, stones);
        b.set_block(world, clip, 4, 4, 5, stone_stair_e);
        b.set_block(world, clip, 7, 4, 5, stone_stair_w);

        for k in 0..4 {
            b.set_block(world, clip, 5, 0 - k, 6 + k, stone_stair_s);
            b.set_block(world, clip, 6, 0 - k, 6 + k, stone_stair_s);
            b.fill_with_air(world, clip, 5, 0 - k, 7 + k, 6, 0 - k, 9 + k);
        }

        b.fill_with_air(world, clip, 1, -3, 12, 10, -1, 13);
        b.fill_with_air(world, clip, 1, -3, 1, 3, -1, 13);
        b.fill_with_air(world, clip, 1, -3, 1, 9, -1, 5);

        for i1 in (1..=13).step_by(2) {
            b.fill_with_randomized(world, clip, 1, -3, i1, 1, -2, i1, false, stones);
        }
        for j1 in (2..=12).step_by(2) {
            b.fill_with_randomized(world, clip, 1, -1, j1, 3, -1, j1, false, stones);
        }
        b.fill_with_randomized(world, clip, 2, -2, 1, 5, -2, 1, false, stones);
        b.fill_with_randomized(world, clip, 7, -2, 1, 9, -2, 1, false, stones);
        b.fill_with_randomized(world, clip, 6, -3, 1, 6, -3, 1, false, stones);
        b.fill_with_randomized(world, clip, 6, -1, 1, 6, -1, 1, false, stones);

        b.set_block(world, clip, 1, -3, 8, tripwire_hook(Facing::East, true));
        b.set_block(world, clip, 4, -3, 8, tripwire_hook(Facing::West, true));
        b.set_block(world, clip, 2, -3, 8, tripwire(true));
        b.set_block(world, clip, 3, -3, 8, tripwire(true));
        b.set_block(world, clip, 5, -3, 7, redstone_wire());
        b.set_block(world, clip, 5, -3, 6, redstone_wire());
        b.set_block(world, clip, 5, -3, 5, redstone_wire());
        b.set_block(world, clip, 5, -3, 4, redstone_wire());
        b.set_block(world, clip, 5, -3, 3, redstone_wire());
        b.set_block(world, clip, 5, -3, 2, redstone_wire());
        b.set_block(world, clip, 5, -3, 1, redstone_wire());
        b.set_block(world, clip, 4, -3, 1, redstone_wire());
        b.set_block(world, clip, 3, -3, 1, (MOSSY_COBBLESTONE, 0));
        if !self.placed_trap1 {
            self.placed_trap1 = place_dispenser(b, world, clip, 3, -2, 1, Facing::North);
        }
        b.set_block(world, clip, 3, -2, 2, vine(1));
        b.set_block(world, clip, 7, -3, 1, tripwire_hook(Facing::North, true));
        b.set_block(world, clip, 7, -3, 5, tripwire_hook(Facing::South, true));
        b.set_block(world, clip, 7, -3, 2, tripwire(true));
        b.set_block(world, clip, 7, -3, 3, tripwire(true));
        b.set_block(world, clip, 7, -3, 4, tripwire(true));
        b.set_block(world, clip, 8, -3, 6, redstone_wire());
        b.set_block(world, clip, 9, -3, 6, redstone_wire());
        b.set_block(world, clip, 9, -3, 5, redstone_wire());
        b.set_block(world, clip, 9, -3, 4, (MOSSY_COBBLESTONE, 0));
        b.set_block(world, clip, 9, -2, 4, redstone_wire());
        if !self.placed_trap2 {
            self.placed_trap2 = place_dispenser(b, world, clip, 9, -2, 3, Facing::West);
        }
        b.set_block(world, clip, 8, -1, 3, vine(8));
        b.set_block(world, clip, 8, -2, 3, vine(8));
        if !self.placed_main_chest {
            self.placed_main_chest = place_chest(b, world, clip, 8, -3, 3, Facing::North);
        }
        b.set_block(world, clip, 9, -3, 2, (MOSSY_COBBLESTONE, 0));
        b.set_block(world, clip, 8, -3, 1, (MOSSY_COBBLESTONE, 0));
        b.set_block(world, clip, 4, -3, 5, (MOSSY_COBBLESTONE, 0));
        b.set_block(world, clip, 5, -2, 5, (MOSSY_COBBLESTONE, 0));
        b.set_block(world, clip, 5, -1, 5, (MOSSY_COBBLESTONE, 0));
        b.set_block(world, clip, 6, -3, 5, (MOSSY_COBBLESTONE, 0));
        b.set_block(world, clip, 7, -2, 5, (MOSSY_COBBLESTONE, 0));
        b.set_block(world, clip, 7, -1, 5, (MOSSY_COBBLESTONE, 0));
        b.set_block(world, clip, 8, -3, 5, (MOSSY_COBBLESTONE, 0));
        b.fill_with_randomized(world, clip, 9, -1, 1, 9, -1, 5, false, stones);
        b.fill_with_air(world, clip, 8, -3, 8, 10, -1, 10);
        b.set_block(world, clip, 8, -2, 11, (STONEBRICK, 3));
        b.set_block(world, clip, 9, -2, 11, (STONEBRICK, 3));
        b.set_block(world, clip, 10, -2, 11, (STONEBRICK, 3));
        let lever_n = lever(Facing::North);
        b.set_block(world, clip, 8, -2, 12, lever_n);
        b.set_block(world, clip, 9, -2, 12, lever_n);
        b.set_block(world, clip, 10, -2, 12, lever_n);
        b.fill_with_randomized(world, clip, 8, -3, 8, 8, -3, 10, false, stones);
        b.fill_with_randomized(world, clip, 10, -3, 8, 10, -3, 10, false, stones);
        b.set_block(world, clip, 10, -2, 9, (MOSSY_COBBLESTONE, 0));
        b.set_block(world, clip, 8, -2, 9, redstone_wire());
        b.set_block(world, clip, 8, -2, 10, redstone_wire());
        b.set_block(world, clip, 10, -1, 9, redstone_wire());
        b.set_block(world, clip, 9, -2, 8, (STICKY_PISTON, 1)); // facing UP
        b.set_block(world, clip, 10, -2, 8, piston(STICKY_PISTON, Facing::West));
        b.set_block(world, clip, 10, -1, 8, piston(STICKY_PISTON, Facing::West));
        b.set_block(world, clip, 10, -2, 10, repeater(Facing::North));
        if !self.placed_hidden_chest {
            self.placed_hidden_chest = place_chest(b, world, clip, 9, -3, 10, Facing::South);
        }
        true
    }
}

fn place_dispenser<W: GenWorld>(
    base: &PieceBase,
    world: &mut W,
    clip: &BoundingBox,
    x: i32,
    y: i32,
    z: i32,
    facing: Facing,
) -> bool {
    let (bx, by, bz) = base.world_pos(x, y, z);
    if clip.is_inside(bx, by, bz) && world.block(bx, by, bz).0 != DISPENSER {
        let state = rotate_state(dispenser(facing), base.coord.unwrap_or(Facing::North));
        world.set_block(bx, by, bz, state.0, state.1);
        true
    } else {
        false
    }
}

enum ScatteredPiece {
    Desert(DesertPyramid),
    Jungle(JunglePyramid),
    Swamp(SwampHut),
    Igloo(Igloo),
}

impl ScatteredPiece {
    pub(crate) fn bbox(&self) -> &BoundingBox {
        match self {
            Self::Desert(piece) => piece.base.bbox(),
            Self::Jungle(piece) => piece.base.bbox(),
            Self::Swamp(piece) => piece.base.bbox(),
            Self::Igloo(piece) => piece.base.bbox(),
        }
    }

    pub(crate) fn generate<W: GenWorld>(
        &mut self,
        world: &mut W,
        start_chunk_x: i32,
        start_chunk_z: i32,
        clip: &BoundingBox,
    ) -> bool {
        match self {
            Self::Desert(piece) => piece.generate(world, start_chunk_x, start_chunk_z, clip),
            Self::Jungle(piece) => piece.generate(world, start_chunk_x, start_chunk_z, clip),
            Self::Swamp(piece) => piece.generate(world, start_chunk_x, start_chunk_z, clip),
            Self::Igloo(piece) => piece.generate(world, start_chunk_x, start_chunk_z, clip),
        }
    }
}

/// `MapGenBase` RNG for one chunk: `rand.setSeed(seed); j = nextLong();
/// k = nextLong(); rand.setSeed(chunkX * j ^ chunkZ * k ^ seed)`.
pub(crate) fn map_gen_random(seed: i64, chunk_x: i32, chunk_z: i32) -> JavaRandom {
    let mut random = JavaRandom::new(seed);
    let j = random.next_long();
    let k = random.next_long();
    random.set_seed(((chunk_x as i64).wrapping_mul(j)) ^ ((chunk_z as i64).wrapping_mul(k)) ^ seed);
    random
}

fn is_scattered_biome(biome: Biome) -> bool {
    matches!(
        biome.id(),
        2 | 17 | 21 | 22 | 6 | 12 | 30 // desert, desert hills, jungle(s), swamp, ice plains, cold taiga
    )
}

/// Structure start for a chunk, or `None` when the chunk is not a scattered
/// feature start or its biome has no feature.
fn build_start<W: GenWorld>(
    world: &W,
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
) -> Option<Vec<ScatteredPiece>> {
    let mut random = map_gen_random(seed, chunk_x, chunk_z);
    // `MapGenStructure.recursiveGenerate` discards one value before `Start`.
    random.next_int();
    let biome = world.biome(chunk_x * 16 + 8, chunk_z * 16 + 8);
    let x = chunk_x * 16;
    let z = chunk_z * 16;
    // Stable per-structure seed for randomized block choices.
    let piece_seed = (seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (chunk_x as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (chunk_z as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
    let mut pieces = Vec::new();
    match biome.id() {
        2 | 17 => pieces.push(ScatteredPiece::Desert(DesertPyramid::new(
            &mut random,
            x,
            z,
            piece_seed,
        ))),
        21..=23 => pieces.push(ScatteredPiece::Jungle(JunglePyramid::new(
            &mut random,
            x,
            z,
            piece_seed,
        ))),
        6 => pieces.push(ScatteredPiece::Swamp(SwampHut::new(
            &mut random,
            x,
            z,
            piece_seed,
        ))),
        12 | 30 => pieces.push(ScatteredPiece::Igloo(Igloo::new(
            &mut random,
            x,
            z,
            piece_seed,
        ))),
        _ => return None,
    }
    Some(pieces)
}

/// `MapGenScatteredFeature.generateStructure` for one chunk.
///
/// The vanilla structure map is reconstructed from the deterministic 32-chunk
/// region grid instead of being carried between ticks: every region holds at
/// most one start, so scanning the neighbouring regions finds exactly the
/// starts whose bounding boxes can overlap this chunk.
pub fn generate_scattered<W: GenWorld>(
    world: &mut W,
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
) -> bool {
    let clip = BoundingBox::post_process(chunk_x, chunk_z, world.world_height());
    let region_x = chunk_x.div_euclid(MAX_DISTANCE);
    let region_z = chunk_z.div_euclid(MAX_DISTANCE);
    let mut generated = false;

    for dz in -1..=1 {
        for dx in -1..=1 {
            let rx = region_x + dx;
            let rz = region_z + dz;
            let mut random = JavaRandom::new(
                (rx as i64)
                    .wrapping_mul(341_873_128_712)
                    .wrapping_add((rz as i64).wrapping_mul(132_897_987_541))
                    .wrapping_add(seed)
                    .wrapping_add(SCATTERED_SALT),
            );
            let start_x = rx * MAX_DISTANCE + random.next_int_bounded(MAX_DISTANCE - MIN_DISTANCE);
            let start_z = rz * MAX_DISTANCE + random.next_int_bounded(MAX_DISTANCE - MIN_DISTANCE);

            // A piece is at most 21 blocks wide, so anything farther than two
            // chunks cannot overlap the current chunk.
            if (start_x - chunk_x).abs() > 2 || (start_z - chunk_z).abs() > 2 {
                continue;
            }
            let biome = world.biome(start_x * 16 + 8, start_z * 16 + 8);
            if !is_scattered_biome(biome) {
                continue;
            }
            let Some(mut pieces) = build_start(world, seed, start_x, start_z) else {
                continue;
            };
            for piece in &mut pieces {
                if piece.bbox().intersects(&clip) {
                    generated |= piece.generate(world, start_x, start_z, &clip);
                }
            }
        }
    }
    generated
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct MockWorld {
        blocks: HashMap<(i32, i32, i32), (u8, u8)>,
        biome: Biome,
    }

    impl MockWorld {
        fn new(biome: Biome) -> Self {
            Self {
                blocks: HashMap::new(),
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
            self.blocks.get(&(x, y, z)).copied().unwrap_or((AIR, 0))
        }
        fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8, meta: u8) {
            self.blocks.insert((x, y, z), (id, meta));
        }
        fn biome(&self, _x: i32, _z: i32) -> Biome {
            self.biome
        }
    }

    fn generate_all(seed: i64, biome: Biome) -> MockWorld {
        let mut world = MockWorld::new(biome);
        for cx in 0..28 {
            for cz in 0..28 {
                generate_scattered(&mut world, seed, cx, cz);
            }
        }
        world
    }

    fn count(world: &MockWorld, id: u8) -> usize {
        world
            .blocks
            .values()
            .filter(|(block, _)| *block == id)
            .count()
    }

    #[test]
    fn stairs_rotate_with_the_piece_facing() {
        // Java `setCoordBaseMode`: SOUTH mirrors (no rotation), WEST mirrors +
        // rotates 90° clockwise, EAST rotates only.
        for (mode, expected) in [
            (Facing::North, 3u8),
            (Facing::South, 3),
            (Facing::West, 0),
            (Facing::East, 0),
        ] {
            let bbox = BoundingBox::new(0, 0, 0, 4, 4, 4);
            let base = PieceBase::from_bbox(Some(mode), bbox, 0);
            let mut world = MockWorld::new(Biome::PLAINS);
            let clip = BoundingBox::new(-16, 0, -16, 16, 32, 16);
            base.set_block(&mut world, &clip, 1, 1, 1, (OAK_STAIRS, 3));
            let (x, y, z) = base.world_pos(1, 1, 1);
            assert_eq!(
                world.block(x, y, z),
                (OAK_STAIRS, expected),
                "mode {mode:?}"
            );
        }
    }

    #[test]
    pub(crate) fn desert_pyramid_is_deterministic_and_assembled_across_chunks() {
        let first = generate_all(1234, Biome::DESERT);
        let second = generate_all(1234, Biome::DESERT);
        assert_eq!(first.blocks, second.blocks);
        assert!(count(&first, SANDSTONE) > 0, "no sandstone generated");
        assert!(count(&first, CHEST) > 0, "hidden chamber chest missing");
        assert!(count(&first, TNT) > 0, "hidden chamber TNT missing");

        let mut chunks = std::collections::HashSet::new();
        for &(x, y, z) in first
            .blocks
            .iter()
            .filter(|(_, (id, _))| *id == SANDSTONE)
            .map(|(pos, _)| pos)
        {
            let _ = y;
            chunks.insert((x >> 4, z >> 4));
        }
        assert!(
            chunks.len() > 1,
            "pyramid should span several chunks, got {chunks:?}"
        );
    }

    #[test]
    pub(crate) fn swamp_hut_places_vanilla_pieces() {
        let world = generate_all(1234, Biome::SWAMP);
        assert!(count(&world, PLANKS) > 0, "no spruce planks");
        assert!(count(&world, CAULDRON) > 0, "no cauldron");
        assert!(count(&world, CRAFTING_TABLE) > 0, "no crafting table");
    }

    #[test]
    pub(crate) fn jungle_temple_places_vanilla_pieces() {
        let world = generate_all(1234, Biome(21));
        assert!(count(&world, MOSSY_COBBLESTONE) > 0, "no mossy cobblestone");
        assert!(count(&world, DISPENSER) > 0, "no trap dispenser");
        assert!(count(&world, CHEST) > 0, "no chest");
        assert!(count(&world, VINE) > 0, "no vines");
    }

    #[test]
    pub(crate) fn igloo_places_snow_and_basement() {
        let world = generate_all(1234, Biome::ICE_PLAINS);
        assert!(count(&world, SNOW) > 0, "no snow shell");
        assert!(count(&world, LADDER) > 0, "no basement ladder");
        assert!(count(&world, STONEBRICK) > 0, "no basement room");
    }
}
