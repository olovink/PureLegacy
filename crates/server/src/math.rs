//! Shared coordinate, direction and geometry math.
//!
//! Block positions are plain `i32` world coordinates and chunks are 16 blocks
//! on a side. The helpers here keep the shift/mask arithmetic (`>> 4`, `& 15`,
//! `<< 4`) and the horizontal-direction tables in one place instead of being
//! re-derived in every module.

// -----------------------------------------------------------------------------
// Block <-> chunk coordinates
// -----------------------------------------------------------------------------

/// Blocks per chunk edge.
pub const CHUNK_SIZE: i32 = 16;
/// `log2(CHUNK_SIZE)`, the shift between block and chunk coordinates.
pub const CHUNK_SHIFT: u32 = 4;
/// Mask for the in-chunk part of a block coordinate.
pub const CHUNK_MASK: i32 = CHUNK_SIZE - 1;

/// Chunk coordinate containing a block coordinate (floor division for
/// negative values, matching `>> 4`).
#[inline]
pub const fn chunk_of(block: i32) -> i32 {
    block >> CHUNK_SHIFT
}

/// In-chunk coordinate of a block coordinate (`0..16`).
#[inline]
pub const fn local_of(block: i32) -> i32 {
    block & CHUNK_MASK
}

/// First block coordinate of a chunk.
#[inline]
pub const fn chunk_origin(chunk: i32) -> i32 {
    chunk << CHUNK_SHIFT
}

/// World block coordinate from a chunk coordinate plus an in-chunk offset.
#[inline]
pub const fn block_in_chunk(chunk: i32, local: i32) -> i32 {
    chunk_origin(chunk) + local
}

/// Index of a column inside a z-major 16x16 chunk column array.
#[inline]
pub const fn column_index(lx: i32, lz: i32) -> usize {
    (lz * CHUNK_SIZE + lx) as usize
}

/// Sub-chunk index for a world `y` coordinate.
#[inline]
pub const fn subchunk_of(y: i32) -> i32 {
    y >> CHUNK_SHIFT
}

// -----------------------------------------------------------------------------
// Scalars and distances
// -----------------------------------------------------------------------------

/// `floor` to an integer, the usual conversion for world positions.
#[inline]
pub fn floor_i32(value: f32) -> i32 {
    value.floor() as i32
}

#[inline]
pub fn floor_i64(value: f64) -> i64 {
    value.floor() as i64
}

/// Squared distance between two points, kept squared to avoid a square root.
#[inline]
pub fn dist_sq(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    let dx = a.0 - b.0;
    let dy = a.1 - b.1;
    let dz = a.2 - b.2;
    dx * dx + dy * dy + dz * dz
}

/// Squared distance between integer block positions.
#[inline]
pub fn dist_sq_i32(a: (i32, i32, i32), b: (i32, i32, i32)) -> i64 {
    let dx = (a.0 - b.0) as i64;
    let dy = (a.1 - b.1) as i64;
    let dz = (a.2 - b.2) as i64;
    dx * dx + dy * dy + dz * dz
}

/// Horizontal `(x, z)` delta from `b` to `a`.
#[inline]
pub fn horiz_delta(a: (f32, f32, f32), b: (f32, f32, f32)) -> (f32, f32) {
    (a.0 - b.0, a.2 - b.2)
}

// -----------------------------------------------------------------------------
// Directions
// -----------------------------------------------------------------------------

/// Horizontal facing. Order matches Java's `EnumFacing.Plane.HORIZONTAL`:
/// NORTH, EAST, SOUTH, WEST.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    /// `EnumFacing.Plane.HORIZONTAL` order.
    pub const HORIZONTAL: [Facing; 4] = [Facing::North, Facing::East, Facing::South, Facing::West];

    /// `EnumFacing.getHorizontal(index)`.
    pub fn from_horizontal_index(index: i32) -> Self {
        Self::HORIZONTAL[(index & 3) as usize]
    }

    /// `EnumFacing.getHorizontalIndex`: SOUTH=0, WEST=1, NORTH=2, EAST=3.
    pub fn horizontal_index(self) -> i32 {
        match self {
            Self::South => 0,
            Self::West => 1,
            Self::North => 2,
            Self::East => 3,
        }
    }

    pub fn is_z_axis(self) -> bool {
        matches!(self, Self::North | Self::South)
    }

    /// `EnumFacing.getFrontOffsetX`.
    pub fn offset_x(self) -> i32 {
        match self {
            Self::East => 1,
            Self::West => -1,
            _ => 0,
        }
    }

    /// `EnumFacing.getFrontOffsetZ`.
    pub fn offset_z(self) -> i32 {
        match self {
            Self::South => 1,
            Self::North => -1,
            _ => 0,
        }
    }

    /// `(offset_x, offset_z)`.
    pub fn offset(self) -> (i32, i32) {
        (self.offset_x(), self.offset_z())
    }

    /// `EnumFacing.rotateY` (clockwise seen from above).
    pub fn rotate_y(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
        }
    }

    /// Counter-clockwise `rotateY`.
    pub fn rotate_y_ccw(self) -> Self {
        match self {
            Self::North => Self::West,
            Self::West => Self::South,
            Self::South => Self::East,
            Self::East => Self::North,
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::South => Self::North,
            Self::East => Self::West,
            Self::West => Self::East,
        }
    }

    /// `Mirror.LEFT_RIGHT`.
    pub fn mirror_left_right(self) -> Self {
        match self {
            Self::East => Self::West,
            Self::West => Self::East,
            other => other,
        }
    }

    /// `Mirror.FRONT_BACK`.
    pub fn mirror_front_back(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::South => Self::North,
            other => other,
        }
    }
}

/// The eight horizontal neighbours in 3x3 grid order (center skipped):
/// NW, N, NE, W, E, SW, S, SE.
pub const NEIGHBORS_8: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// Index in a full 3x3 grid (center = 4) of the `i`-th [`NEIGHBORS_8`] entry.
#[inline]
pub const fn neighbor_grid_index(i: usize) -> usize {
    if i < 4 {
        i
    } else {
        i + 1
    }
}

/// The six block faces in protocol order: down, up, north, south, west, east.
pub const FACE_OFFSETS: [(i32, i32, i32); 6] = [
    (0, -1, 0),
    (0, 1, 0),
    (0, 0, -1),
    (0, 0, 1),
    (-1, 0, 0),
    (1, 0, 0),
];

/// Offset of a protocol block face (`0..=5`), defaulting to "up".
pub fn face_offset(face: i32) -> (i32, i32, i32) {
    FACE_OFFSETS
        .get(face as usize)
        .copied()
        .unwrap_or((0, 1, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_chunk_conversions_round_trip() {
        for block in [-33, -16, -1, 0, 1, 15, 16, 31, 32] {
            assert_eq!(
                block_in_chunk(chunk_of(block), local_of(block)),
                block,
                "round trip failed for {block}"
            );
        }
        assert_eq!(chunk_of(-1), -1);
        assert_eq!(local_of(-1), 15);
    }

    #[test]
    fn facing_offsets_and_rotations_match_java() {
        assert_eq!(Facing::North.offset(), (0, -1));
        assert_eq!(Facing::East.offset(), (1, 0));
        assert_eq!(Facing::South.offset(), (0, 1));
        assert_eq!(Facing::West.offset(), (-1, 0));
        assert_eq!(Facing::North.rotate_y(), Facing::East);
        assert_eq!(Facing::East.rotate_y(), Facing::South);
        assert_eq!(Facing::South.rotate_y(), Facing::West);
        assert_eq!(Facing::West.rotate_y(), Facing::North);
        assert_eq!(Facing::from_horizontal_index(0), Facing::North);
        assert_eq!(Facing::South.horizontal_index(), 0);
        assert_eq!(Facing::North.opposite(), Facing::South);
        assert_eq!(Facing::East.mirror_left_right(), Facing::West);
    }

    #[test]
    fn face_offsets_follow_protocol_order() {
        assert_eq!(face_offset(0), (0, -1, 0));
        assert_eq!(face_offset(1), (0, 1, 0));
        assert_eq!(face_offset(2), (0, 0, -1));
        assert_eq!(face_offset(3), (0, 0, 1));
        assert_eq!(face_offset(4), (-1, 0, 0));
        assert_eq!(face_offset(5), (1, 0, 0));
        assert_eq!(face_offset(99), (0, 1, 0));
    }
}
