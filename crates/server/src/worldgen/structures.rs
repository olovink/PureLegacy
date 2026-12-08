//! Deterministic 1.12.2 structure placement primitives.
//!
//! Structures are expressed as block operations so they work with the
//! isolated population workspace and spill safely into neighbouring chunks.
//! The spacing and seed mixing follow the vanilla structure-seed convention.
//!
//! Village generation lives in [`super::village`]; scattered temples in
//! [`super::scattered`].

use super::block_access::GenWorld;

/// Generate a village district around one vanilla-style village start.
pub fn generate_village(
    world: &mut impl GenWorld,
    seed: i64,
    chunk_x: i32,
    chunk_z: i32,
) -> bool {
    super::village::generate_village(world, seed, chunk_x, chunk_z)
}

/// `MapGenScatteredFeature`: desert pyramid / jungle temple / swamp hut /
/// igloo, placed on the vanilla 32-chunk region grid.
pub fn generate_temple(world: &mut impl GenWorld, seed: i64, chunk_x: i32, chunk_z: i32) -> bool {
    super::scattered::generate_scattered(world, seed, chunk_x, chunk_z)
}
