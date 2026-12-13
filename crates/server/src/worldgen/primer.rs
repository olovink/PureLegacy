//! Java 1.12.2 `ChunkPrimer` equivalent, using Bedrock legacy block ids + metadata.

pub const CHUNK_SIZE: i32 = crate::world::CHUNK_SIZE;
pub const JAVA_HEIGHT: i32 = crate::world::JAVA_GENERATION_HEIGHT;
pub const CHUNK_AREA: usize = crate::world::CHUNK_AREA;
const AREA: usize = CHUNK_AREA;
const VOLUME: usize = AREA * (JAVA_HEIGHT as usize);
use crate::blocks::ids::METADATA_MASK as BLOCK_METADATA_MASK;
const AIR_BLOCK_ID: u8 = 0;

#[inline(always)]
pub fn block_index(x: i32, y: i32, z: i32) -> usize {
    ((y * CHUNK_SIZE + z) * CHUNK_SIZE + x) as usize
}

/// Full-height working buffer used by the terrain, cave and ravine generators.
///
/// It exposes the same `(x, y, z)` coordinate semantics as Java's 16 x 256 x 16
/// `ChunkPrimer`; the backing layout is private to this module.
pub struct ChunkPrimer {
    blocks: Box<[(u8, u8)]>,
}

impl Default for ChunkPrimer {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkPrimer {
    pub fn new() -> Self {
        Self {
            blocks: vec![(AIR_BLOCK_ID, 0u8); VOLUME].into_boxed_slice(),
        }
    }

    #[inline(always)]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        self.get_state(x, y, z).0
    }

    #[inline(always)]
    pub fn get_state(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        if !(0..CHUNK_SIZE).contains(&x)
            || !(0..CHUNK_SIZE).contains(&z)
            || !(0..JAVA_HEIGHT).contains(&y)
        {
            return (0, 0);
        }
        // SAFETY: bounds checked above.
        unsafe { *self.blocks.get_unchecked(block_index(x, y, z)) }
    }

    /// # Safety
    ///
    /// `x`/`z` must be in `0..CHUNK_SIZE` and `y` in `0..JAVA_HEIGHT`.
    #[inline(always)]
    pub unsafe fn get_state_unchecked(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        *self.blocks.get_unchecked(block_index(x, y, z))
    }

    #[inline(always)]
    pub fn set(&mut self, x: i32, y: i32, z: i32, block: u8) {
        self.set_state(x, y, z, block, AIR_BLOCK_ID);
    }

    #[inline(always)]
    pub fn set_state(&mut self, x: i32, y: i32, z: i32, block: u8, meta: u8) {
        if !(0..CHUNK_SIZE).contains(&x)
            || !(0..CHUNK_SIZE).contains(&z)
            || !(0..JAVA_HEIGHT).contains(&y)
        {
            return;
        }
        // SAFETY: bounds checked above.
        unsafe {
            *self.blocks.get_unchecked_mut(block_index(x, y, z)) =
                (block, meta & BLOCK_METADATA_MASK);
        }
    }

    /// # Safety
    ///
    /// `x`/`z` must be in `0..CHUNK_SIZE` and `y` in `0..JAVA_HEIGHT`.
    #[inline(always)]
    pub unsafe fn set_unchecked(&mut self, x: i32, y: i32, z: i32, block: u8) {
        *self.blocks.get_unchecked_mut(block_index(x, y, z)) = (block, 0);
    }
}
