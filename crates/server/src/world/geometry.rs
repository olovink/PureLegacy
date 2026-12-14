//! Shared block and chunk dimensions for the Bedrock world.

pub use crate::math::CHUNK_SIZE;
pub const CHUNK_AREA: usize = (CHUNK_SIZE as usize) * (CHUNK_SIZE as usize);
pub const SUBCHUNK_HEIGHT: i32 = 16;
pub const MAX_SUBCHUNKS: usize = 16;
pub const WORLD_HEIGHT: i32 = MAX_SUBCHUNKS as i32 * SUBCHUNK_HEIGHT;

/// Height used by the Java 1.12 terrain-generation primer before clipping.
pub const JAVA_GENERATION_HEIGHT: i32 = 256;
