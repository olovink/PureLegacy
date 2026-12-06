//! Per-block metadata and breaking logic for Bedrock 1.1.5 / protocol 113.
//!
//! `classes` contains one concrete type for every legacy id 0..255. Their
//! property constants form the lookup table used by existing gameplay code.
//! Breaking uses PocketMine-MP 1.1.x `Block::getBreakTime()` semantics.

use protocol::types::Item;
use rand::Rng;

// Runtime model split by responsibility. These includes preserve a single
// module namespace so generated block definitions can share the API.
include!("blocks/runtime/constants.rs");
include!("blocks/runtime/class.rs");
include!("blocks/runtime/drops.rs");
include!("blocks/runtime/tooling.rs");
include!("blocks/runtime/info.rs");

// Generated material speed lookup.
mod materials;

pub mod classes;
pub mod ids;

pub use classes::{BLOCK_CLASSES, BLOCK_INFO};

include!("blocks/runtime/queries.rs");

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::types::Item;
    include!("blocks/runtime/tests.rs");
}
