//! Minecraft Bedrock 1.1.5 (protocol version 113) wire format.
//!
//! Layout reference: PocketMine-MP 1.6.2 (`2c6205e3`), which is the last
//! PocketMine release targeting protocol 113.

pub mod batch;
pub mod encryption;
pub mod ids;
pub mod login;
pub mod packets;
pub mod particles;
pub mod reader;
pub mod types;
pub mod writer;

pub use reader::{ProtoError, Reader, Result};
pub use types::{Item, MetaValue, Metadata};
pub use writer::{Packet, Writer};

/// Batch counterpart of [`packets`], re-exported for convenience.
pub use batch::{decode as decode_batch, encode as encode_batch};

/// Convenience alias for the protocol version this crate implements.
pub const PROTOCOL_VERSION: u32 = ids::CURRENT_PROTOCOL;
