use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::{Arc, Mutex};

use crate::worldgen::biome::Biome;
use crate::worldgen::block_access::GenWorld;
use crate::worldgen::chunk_manager::{
    ChunkPipeline, ModificationView, PopulationChanges, PopulationTicket,
};
use crate::worldgen::chunk_worker::ChunkGenWorker;
use crate::worldgen::generator::{ChunkGenerator, GeneratedChunk, WorldGenerator};
use crate::worldgen::pop_worker::{PopJob, PopulationWorker};

mod geometry;
pub use crate::blocks::ids::AIR as BLOCK_AIR;
pub use geometry::{CHUNK_AREA, CHUNK_SIZE, JAVA_GENERATION_HEIGHT, MAX_SUBCHUNKS, WORLD_HEIGHT};
/// Bounded population queue, matching LiteCore's `chunkPopulationQueueSize`.
pub const POPULATION_QUEUE_SIZE: usize = 2;
/// Horizontal clamp for incoming coordinates (vanilla world-border scale).
/// Keeps chunk/block arithmetic well inside `i32`/`usize`, so a malicious or
/// corrupt client can never trigger overflow panics or unbounded work.
pub const MAX_BLOCK_COORD: i32 = 29_999_999;
/// Largest chunk coordinate we will generate (blocks / CHUNK_SIZE + margin).
pub const MAX_CHUNK_COORD: i32 = MAX_BLOCK_COORD / CHUNK_SIZE + 2;

#[inline]
fn clamp_block(v: i32) -> i32 {
    v.clamp(-MAX_BLOCK_COORD, MAX_BLOCK_COORD)
}

#[inline]
fn clamp_chunk(v: i32) -> i32 {
    v.clamp(-MAX_CHUNK_COORD, MAX_CHUNK_COORD)
}

fn chunk_worker_counts() -> (usize, usize, usize) {
    let available = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    chunk_worker_counts_for(available)
}

fn chunk_worker_counts_for(available: usize) -> (usize, usize, usize) {
    // Keep at least one core for the game/network loop and scale background
    // workers with available CPU. Generation/data are usually the heaviest
    // stages during chunk streaming, so they get the extra workers first.
    let budget = available.saturating_sub(1).clamp(1, 10);
    match budget {
        1 => (1, 1, 1),
        2 => (1, 1, 1),
        3 => (1, 1, 1),
        4 => (2, 1, 1),
        5 => (2, 2, 1),
        6 => (2, 2, 2),
        7 => (3, 2, 2),
        8 => (3, 2, 3),
        9 => (4, 2, 3),
        _ => (4, 2, 4),
    }
}

/// Non-cryptographic hasher for in-memory block keys (rustc-hash style).
///
/// The world can hold millions of sparse edits; SipHash (`RandomState`) makes
/// loading them from LevelDB noticeably slower for no security benefit here,
/// since keys are integers we produce ourselves.
#[derive(Default)]
pub struct FxHasher {
    hash: u64,
}

const FX_SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

impl FxHasher {
    #[inline]
    fn add(&mut self, value: u64) {
        self.hash = (self.hash.rotate_left(5) ^ value).wrapping_mul(FX_SEED);
    }
}

impl Hasher for FxHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut buf = [0u8; 8];
            buf[..chunk.len()].copy_from_slice(chunk);
            self.add(u64::from_ne_bytes(buf));
        }
    }

    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.add(value as u64);
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.add(value as u64);
    }

    #[inline]
    fn write_i32(&mut self, value: i32) {
        self.add(value as u32 as u64);
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }
}

/// Sparse `(world_x, y, world_z) -> (id, metadata)` edits.
pub type ModMap = HashMap<(i32, i32, i32), (u8, u8), BuildHasherDefault<FxHasher>>;
type ModChunk = ModMap;
type ModIndex = HashMap<(i32, i32), Arc<ModChunk>>;
/// Container block entities: position -> slots.
pub type BlockEntityMap =
    HashMap<(i32, i32, i32), Vec<protocol::types::Item>, BuildHasherDefault<FxHasher>>;

#[derive(Clone, Default)]
pub(crate) struct ModSnapshot {
    chunks: HashMap<(i32, i32), Arc<ModChunk>>,
}

impl ModificationView for ModSnapshot {
    #[inline]
    fn modification(&self, x: i32, y: i32, z: i32) -> Option<(u8, u8)> {
        self.chunks.get(&(x >> 4, z >> 4))?.get(&(x, y, z)).copied()
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

impl ModSnapshot {
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.chunks.values().map(|chunk| chunk.len()).sum()
    }

    #[cfg(test)]
    pub(super) fn get(&self, pos: &(i32, i32, i32)) -> Option<&(u8, u8)> {
        self.chunks.get(&(pos.0 >> 4, pos.2 >> 4))?.get(pos)
    }
}

impl ModificationView for ModMap {
    #[inline]
    fn modification(&self, x: i32, y: i32, z: i32) -> Option<(u8, u8)> {
        self.get(&(x, y, z)).copied()
    }

    #[inline]
    fn is_empty(&self) -> bool {
        HashMap::is_empty(self)
    }
}

/// Bounded LRU of stored chunks actually held in memory.
pub(super) struct StoredChunkCache {
    map: HashMap<(i32, i32), (Arc<GeneratedChunk>, u64)>,
    clock: u64,
}

pub struct World {
    pub generator: Arc<dyn ChunkGenerator>,
    modifications: ModIndex,
    /// Container block entities (chest, furnace, ...): position -> slots.
    block_entities: BlockEntityMap,
    /// Persisted chunk entity records (chunk -> encoded entities).
    entity_records: HashMap<(i32, i32), Vec<u8>, BuildHasherDefault<FxHasher>>,
    /// Records waiting to be turned into live entities by the server.
    pending_entity_loads: Vec<((i32, i32), Vec<u8>)>,
    /// Compact index of every chunk persisted on disk (lazy mode). Payloads
    /// are read through the storage worker on demand.
    stored_index:
        HashMap<(i32, i32), crate::world_storage::StoredChunkMeta, BuildHasherDefault<FxHasher>>,
    /// Recently used stored chunks (LRU). In preload mode this holds the whole
    /// world and is never evicted.
    stored_cache: Mutex<StoredChunkCache>,
    /// In-flight lazy chunk reads (non-blocking: the tick never waits on disk).
    pending_stored: Mutex<
        HashMap<
            (i32, i32),
            std::sync::mpsc::Receiver<Option<crate::world_storage::RawBedrockChunk>>,
        >,
    >,
    stored_cache_limit: usize,
    preload_world: bool,
    chunk_cache: HashMap<(i32, i32), Arc<[u8]>>,
    generated_cache: Mutex<HashMap<(i32, i32), Arc<GeneratedChunk>>>,
    pending_generation: std::collections::HashSet<(i32, i32)>,
    pending_chunk_data: std::collections::HashSet<(i32, i32)>,
    chunk_data_ver: HashMap<(i32, i32), u64>,
    chunk_worker: ChunkGenWorker,
    chunk_data_worker: crate::worldgen::chunk_data_worker::ChunkDataWorker,
    pop_worker: PopulationWorker,
    /// Staged generation/population state, generation counters, queue and locks.
    pipeline: ChunkPipeline,
    load_rx: Option<std::sync::mpsc::Receiver<crate::world_storage::LoadedWorldData>>,
    load_prepare_rx: Option<std::sync::mpsc::Receiver<load::PreparedLoadedWorld>>,
    load_install: Option<load::PreparedLoadedWorld>,
    world_loaded: bool,
    /// Total chunks in the persisted world being preloaded (for status output).
    load_total: usize,
    /// Chunks whose serialized data changed after being cached/sent.
    /// Populators can write into adjacent chunks; those must be re-sent.
    dirty_chunks: std::collections::HashSet<(i32, i32)>,
    /// Chest minecarts requested by population passes. Drained by the game
    /// thread, which owns the entity manager.
    pending_minecart_spawns: Vec<crate::worldgen::block_access::MinecartSpawn>,
    /// Filled containers requested by population passes.
    pending_container_spawns: Vec<crate::worldgen::block_access::ContainerSpawn>,
    /// Chunks that need to be persisted, with the contents generation.
    save_dirty: HashMap<(i32, i32), u64>,
    /// Chunks currently being written by the storage worker.
    save_inflight: HashMap<(i32, i32), u64>,
    /// Reusable serialized chunk snapshots keyed by save generation.
    /// Avoids rebuilding identical chunk payloads on save retries/flushes.
    save_snapshots: HashMap<(i32, i32), (u64, Arc<[u8]>)>,
    save_seq: u64,
    save_backoff_ticks: u8,
    storage: Option<crate::world_storage::StorageWorker>,
}

mod access;
mod chunks;
mod load;
mod population;
mod save;

impl World {
    pub fn new(seed: i64) -> Self {
        Self::with_generator(Arc::new(WorldGenerator::new(seed)))
    }

    /// Construct a world with a selected vanilla-compatible chunk generator.
    /// Storage loading remains the responsibility of [`World::open`], which
    /// currently selects the default overworld generator from LevelDB metadata.
    pub fn with_generator(generator: Arc<dyn ChunkGenerator>) -> Self {
        let (generation_workers, population_workers, chunk_data_workers) = chunk_worker_counts();
        Self {
            pop_worker: PopulationWorker::new(population_workers),
            chunk_worker: ChunkGenWorker::new(Arc::clone(&generator), generation_workers),
            chunk_data_worker: crate::worldgen::chunk_data_worker::ChunkDataWorker::new(
                chunk_data_workers,
            ),
            generator,
            modifications: ModIndex::new(),
            block_entities: BlockEntityMap::default(),
            entity_records: HashMap::default(),
            pending_entity_loads: Vec::new(),
            stored_index: HashMap::with_hasher(BuildHasherDefault::default()),
            stored_cache: Mutex::new(StoredChunkCache {
                map: HashMap::new(),
                clock: 0,
            }),
            pending_stored: Mutex::new(HashMap::new()),
            stored_cache_limit: usize::MAX,
            preload_world: true,
            chunk_cache: HashMap::new(),
            generated_cache: Mutex::new(HashMap::new()),
            pending_generation: std::collections::HashSet::new(),
            pending_chunk_data: std::collections::HashSet::new(),
            chunk_data_ver: HashMap::new(),
            pipeline: ChunkPipeline::new(POPULATION_QUEUE_SIZE),
            load_rx: None,
            load_prepare_rx: None,
            load_install: None,
            world_loaded: true,
            load_total: 0,
            dirty_chunks: std::collections::HashSet::new(),
            pending_minecart_spawns: Vec::new(),
            pending_container_spawns: Vec::new(),
            save_dirty: HashMap::new(),
            save_inflight: HashMap::new(),
            save_snapshots: HashMap::new(),
            save_seq: 0,
            save_backoff_ticks: 0,
            storage: None,
        }
    }

    #[allow(dead_code)]
    pub fn open(dir: impl AsRef<std::path::Path>, seed_fallback: i64) -> Self {
        Self::open_named(dir, seed_fallback, "PureLegacy", 1, true, usize::MAX)
    }

    /// `preload`: keep the whole world in memory (Bukkit-style). When false,
    /// only a compact index is kept and chunks are read from LevelDB on demand
    /// (LRU of `cached_chunks`).
    pub fn open_named(
        dir: impl AsRef<std::path::Path>,
        seed_fallback: i64,
        world_name: &str,
        gamemode: i32,
        preload: bool,
        cached_chunks: usize,
    ) -> Self {
        let dir = dir.as_ref();
        match crate::world_storage::open_world_named(
            dir,
            seed_fallback,
            world_name,
            gamemode,
            preload,
        ) {
            Ok(opened) => {
                let generator: Arc<dyn ChunkGenerator> = Arc::new(WorldGenerator::new(opened.seed));
                let (generation_workers, population_workers, chunk_data_workers) =
                    chunk_worker_counts();
                Self {
                    pop_worker: PopulationWorker::new(population_workers),
                    chunk_worker: ChunkGenWorker::new(Arc::clone(&generator), generation_workers),
                    chunk_data_worker: crate::worldgen::chunk_data_worker::ChunkDataWorker::new(
                        chunk_data_workers,
                    ),
                    generator,
                    modifications: ModIndex::new(),
                    block_entities: BlockEntityMap::default(),
                    entity_records: HashMap::default(),
                    pending_entity_loads: Vec::new(),
                    stored_index: HashMap::with_hasher(BuildHasherDefault::default()),
                    stored_cache: Mutex::new(StoredChunkCache {
                        map: HashMap::new(),
                        clock: 0,
                    }),
                    pending_stored: Mutex::new(HashMap::new()),
                    stored_cache_limit: if preload {
                        usize::MAX
                    } else {
                        cached_chunks.max(16)
                    },
                    preload_world: preload,
                    chunk_cache: HashMap::new(),
                    generated_cache: Mutex::new(HashMap::new()),
                    pending_generation: std::collections::HashSet::new(),
                    pending_chunk_data: std::collections::HashSet::new(),
                    chunk_data_ver: HashMap::new(),
                    pipeline: ChunkPipeline::new(POPULATION_QUEUE_SIZE),
                    load_rx: Some(opened.load_rx),
                    load_prepare_rx: None,
                    load_install: None,
                    world_loaded: false,
                    load_total: 0,
                    dirty_chunks: std::collections::HashSet::new(),
                    pending_minecart_spawns: Vec::new(),
                    pending_container_spawns: Vec::new(),
                    save_dirty: HashMap::new(),
                    save_inflight: HashMap::new(),
                    save_snapshots: HashMap::new(),
                    save_seq: 0,
                    save_backoff_ticks: 0,
                    storage: Some(opened.worker),
                }
            }
            Err(e) => {
                tracing::warn!(
                    "Failed to open LevelDB at {}: {e}, using in-memory world",
                    dir.display()
                );
                Self::new(seed_fallback)
            }
        }
    }
}

impl GenWorld for World {
    fn sea_level(&self) -> i32 {
        self.generator.sea_level()
    }

    fn world_height(&self) -> i32 {
        WORLD_HEIGHT
    }

    fn block(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        self.get_block_read(x, y, z)
    }

    fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8, meta: u8) {
        self.set_block(x, y, z, id, meta);
    }

    fn biome(&self, x: i32, z: i32) -> Biome {
        self.generated_chunk(x >> 4, z >> 4)
            .biome_at(x & 15, z & 15)
    }
}

#[cfg(test)]
mod tests;
