//! PureLegacy server library.
//!
//! The `purelegacy` binary is a thin entry point (argument parsing, startup and
//! the async event loop). Everything else lives here so it can be tested from
//! `tests/` and reused by tools.

pub mod blocks;
pub mod cli;
pub mod logging;
pub mod math;
pub mod profiler;
pub mod server;
pub mod world;
pub mod world_storage;
pub mod worldgen;
