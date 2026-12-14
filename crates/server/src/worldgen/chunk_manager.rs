//! Staged chunk generation/population pipeline.
//!
//! This mirrors the parts of LiteCore/PocketMine that make chunk generation
//! correct across chunk borders:
//!
//! * terrain generation and population are separate stages with explicit
//!   `Generated` / `Populated` lifecycle state (`Level::generateChunkCallback`,
//!   `Chunk::isGenerated` / `Chunk::isPopulated`);
//! * a per-chunk monotonic generation counter lets a result be validated
//!   against the state it was produced from (`getChunkGeneration` /
//!   `isChunkGenerationCurrent`), so stale results are dropped instead of
//!   overwriting newer world data;
//! * population runs on an isolated 3x3 neighbourhood (`PopulationTask` +
//!   `SimpleChunkManager`) and is serialised by a bounded queue plus 3x3 locks
//!   (`chunkPopulationQueue` / `chunkPopulationLock`).
//!
//! The Rust server is single-threaded, so the "async" parts are represented by
//! tickets rather than threads. The invariants are the same: population never
//! observes or mutates live world state, and its result is applied atomically
//! only if every chunk it touched is still at the generation it started from.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::BuildHasherDefault;
use std::sync::Arc;

use crate::math::{chunk_of, chunk_origin, column_index, floor_i32, local_of};
use crate::world::FxHasher;

type FxHashMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;
type FxHashSet<K> = HashSet<K, BuildHasherDefault<FxHasher>>;

use super::biome::Biome;
use super::block_access::{ContainerSpawn, GenWorld, MinecartSpawn};
use super::generator::{GeneratedChunk, MAX_GEN_HEIGHT, SEA_LEVEL};

/// Read-only view of the sparse modification overlay.
///
/// Implemented by the world's `ModMap`, but kept as a trait so the population
/// workspace does not need to know how the live world stores its edits.
pub trait ModificationView {
    fn modification(&self, x: i32, y: i32, z: i32) -> Option<(u8, u8)>;

    #[inline]
    fn is_empty(&self) -> bool {
        false
    }
}

/// Blocks written by one population pass, plus the chunks they belong to.
#[derive(Clone, Copy)]
pub struct PopulationWrite {
    pub state: (u8, u8),
    /// Generated base state captured on first write. Optional only so tests and
    /// hand-crafted changes can exercise the defensive fallback path.
    pub base_state: Option<(u8, u8)>,
}

pub struct PopulationChanges {
    /// Final value for every block the population explicitly wrote. Applying
    /// these against the base terrain also reverts edits that a previous
    /// neighbour population spilled into this area.
    /// Base state is stored beside the final state to avoid a second hash table
    /// lookup for every block when the result reaches the game thread.
    pub writes: FxHashMap<(i32, i32, i32), PopulationWrite>,
    /// Chunks containing at least one write (always inside the 3x3 workspace).
    pub touched: FxHashSet<(i32, i32)>,
    /// Entities (chest minecarts) the pass wants spawned in the live world.
    pub minecart_spawns: Vec<MinecartSpawn>,
    /// Containers (chests with loot) the pass filled.
    pub container_spawns: Vec<ContainerSpawn>,
}

/// Isolated 3x3 chunk workspace used by one population pass.
///
/// Reads fall through local writes -> live sparse edits -> deterministic base
/// terrain, so population sees both its own changes and edits already applied
/// by neighbours. Writes are buffered locally; nothing reaches the live world
/// until [`World`] applies [`PopulationChanges`] atomically.
pub struct PopulationWorkspace<'a, V: ModificationView> {
    center_x: i32,
    center_z: i32,
    /// `chunks[dz + 1][dx + 1]`, the same neighbourhood as LiteCore.
    chunks: [[Option<Arc<GeneratedChunk>>; 3]; 3],
    global: &'a V,
    global_empty: bool,
    writes: FxHashMap<(i32, i32, i32), PopulationWrite>,
    touched: FxHashSet<(i32, i32)>,
    minecart_spawns: Vec<MinecartSpawn>,
    container_spawns: Vec<ContainerSpawn>,
    /// Bitset for 48x48x128 3x3 area: fast negative lookup for writes.
    write_bits: Box<[u8]>,
    /// `worldObj.getSeaLevel()` (`ChunkGeneratorSettings.seaLevel`).
    sea_level: i32,
    /// Fallback biome lookup outside the loaded 3x3 neighbourhood. Vanilla
    /// structure placement queries biomes far outside the chunks it writes.
    biome_source: Option<Arc<dyn super::generator::ChunkGenerator>>,
}

impl<'a, V: ModificationView> PopulationWorkspace<'a, V> {
    pub fn new(
        center_x: i32,
        center_z: i32,
        chunks: [[Option<Arc<GeneratedChunk>>; 3]; 3],
        global: &'a V,
    ) -> Self {
        let global_empty = global.is_empty();
        Self {
            center_x,
            center_z,
            chunks,
            global,
            global_empty,
            writes: FxHashMap::default(),
            touched: FxHashSet::default(),
            minecart_spawns: Vec::new(),
            container_spawns: Vec::new(),
            write_bits: vec![0u8; 48 * 48 * MAX_GEN_HEIGHT as usize / 8].into_boxed_slice(),
            sea_level: SEA_LEVEL,
            biome_source: None,
        }
    }

    /// Set the sea level reported to population (`world.setSeaLevel`).
    pub fn with_sea_level(mut self, sea_level: i32) -> Self {
        self.sea_level = sea_level;
        self
    }

    /// Provide the generator's biome lookup for positions outside the 3x3
    /// neighbourhood (structure placement scans wider areas).
    pub fn with_biome_source(mut self, source: Arc<dyn super::generator::ChunkGenerator>) -> Self {
        self.biome_source = Some(source);
        self
    }

    #[inline(always)]
    fn write_bit_idx(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        let lx = x - (chunk_origin(self.center_x) - 16);
        let lz = z - (chunk_origin(self.center_z) - 16);
        let wh = MAX_GEN_HEIGHT as usize;
        if !(0..48).contains(&lx) || !(0..48).contains(&lz) || !(0..wh as i32).contains(&y) {
            return None;
        }
        Some(((lz as usize * 48 + lx as usize) * wh) + y as usize)
    }

    #[inline(always)]
    fn has_write_bit(&self, x: i32, y: i32, z: i32) -> bool {
        let Some(idx) = self.write_bit_idx(x, y, z) else {
            return false;
        };
        (self.write_bits[idx >> 3] & (1u8 << (idx & 7))) != 0
    }

    #[inline(always)]
    fn set_write_bit(&mut self, x: i32, y: i32, z: i32) {
        if let Some(idx) = self.write_bit_idx(x, y, z) {
            self.write_bits[idx >> 3] |= 1u8 << (idx & 7);
        }
    }

    #[inline]
    fn chunk_at(&self, chunk_x: i32, chunk_z: i32) -> Option<&GeneratedChunk> {
        let dx = chunk_x - self.center_x;
        let dz = chunk_z - self.center_z;
        if !(-1..=1).contains(&dx) || !(-1..=1).contains(&dz) {
            return None;
        }
        self.chunks[(dz + 1) as usize][(dx + 1) as usize].as_deref()
    }

    #[inline]
    fn base_block(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        if !(0..MAX_GEN_HEIGHT).contains(&y) {
            return (0, 0);
        }
        match self.chunk_at(chunk_of(x), chunk_of(z)) {
            Some(chunk) => chunk.column(local_of(x), local_of(z))[y as usize],
            None => (0, 0),
        }
    }

    pub fn into_changes(self) -> PopulationChanges {
        PopulationChanges {
            writes: self.writes,
            touched: self.touched,
            minecart_spawns: self.minecart_spawns,
            container_spawns: self.container_spawns,
        }
    }
}

impl<V: ModificationView> GenWorld for PopulationWorkspace<'_, V> {
    fn sea_level(&self) -> i32 {
        self.sea_level
    }

    fn world_height(&self) -> i32 {
        MAX_GEN_HEIGHT
    }

    fn loaded_bounds(&self) -> Option<((i32, i32), (i32, i32))> {
        let min_x = self.center_x * 16 - 16;
        let min_z = self.center_z * 16 - 16;
        Some(((min_x, min_z), (min_x + 47, min_z + 47)))
    }

    fn block(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        if !self.writes.is_empty() && self.has_write_bit(x, y, z) {
            if let Some(write) = self.writes.get(&(x, y, z)) {
                return write.state;
            }
        }
        if !self.global_empty {
            if let Some(state) = self.global.modification(x, y, z) {
                return state;
            }
        }
        self.base_block(x, y, z)
    }

    fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8, meta: u8) {
        if !(0..MAX_GEN_HEIGHT).contains(&y) {
            return;
        }
        let chunk = (chunk_of(x), chunk_of(z));
        // Like `SimpleChunkManager::setBlockIdAt`, writes outside the loaded
        // neighbourhood are ignored instead of leaking into far chunks.
        if self.chunk_at(chunk.0, chunk.1).is_none() {
            return;
        }
        let new = (id, meta & crate::blocks::ids::METADATA_MASK);
        if self.block(x, y, z) == new {
            return;
        }
        let key = (x, y, z);
        let base_state = self
            .writes
            .get(&key)
            .and_then(|write| write.base_state)
            .unwrap_or_else(|| self.base_block(x, y, z));
        self.set_write_bit(x, y, z);
        self.writes.insert(
            key,
            PopulationWrite {
                state: new,
                base_state: Some(base_state),
            },
        );
        self.touched.insert(chunk);
    }

    fn spawn_minecart_chest(&mut self, spawn: MinecartSpawn) {
        // Only keep spawns inside the workspace the pass is allowed to touch.
        let chunk = (chunk_of(floor_i32(spawn.x)), chunk_of(floor_i32(spawn.z)));
        if self.chunk_at(chunk.0, chunk.1).is_some() {
            self.minecart_spawns.push(spawn);
        }
    }

    fn spawn_container(&mut self, spawn: ContainerSpawn) {
        if self
            .chunk_at(chunk_of(spawn.x), chunk_of(spawn.z))
            .is_some()
        {
            self.container_spawns.push(spawn);
        }
    }

    fn biome(&self, x: i32, z: i32) -> Biome {
        match self.chunk_at(chunk_of(x), chunk_of(z)) {
            Some(chunk) => chunk.biome_at(local_of(x), local_of(z)),
            None => self
                .biome_source
                .as_ref()
                .map(|source| source.biome_at(x, z))
                .unwrap_or(Biome::from_id(0)),
        }
    }

    fn biomes_in_area(&self, x: i32, z: i32, width: i32, height: i32) -> Vec<Biome> {
        match &self.biome_source {
            Some(source) => source.biomes_in_area(x, z, width, height),
            None => {
                let mut out = Vec::with_capacity((width.max(0) * height.max(0)) as usize);
                for dz in 0..height {
                    for dx in 0..width {
                        out.push(self.biome(x + dx, z + dz));
                    }
                }
                out
            }
        }
    }

    fn column_height(&self, x: i32, z: i32) -> i32 {
        let base_h = self
            .chunk_at(chunk_of(x), chunk_of(z))
            .map(|c| c.heights[column_index(local_of(x), local_of(z))])
            .unwrap_or(0);
        let mut h = base_h.max(0);
        let wh = MAX_GEN_HEIGHT;
        while h < wh && !self.is_air(x, h, z) {
            h += 1;
        }
        if h == base_h && h > 0 && self.is_air(x, h - 1, z) {
            for y in (0..h - 1).rev() {
                if !self.is_air(x, y, z) {
                    return y + 1;
                }
            }
            return 0;
        }
        h
    }

    fn precip_height(&self, x: i32, z: i32) -> i32 {
        let base_h = self
            .chunk_at(chunk_of(x), chunk_of(z))
            .map(|c| c.heights[column_index(local_of(x), local_of(z))])
            .unwrap_or(0);
        let mut h = base_h.max(0);
        let wh = MAX_GEN_HEIGHT;
        while h < wh {
            let id = self.id(x, h, z);
            if super::block_access::is_solid(id) || super::block_access::is_liquid(id) {
                h += 1;
            } else {
                break;
            }
        }
        if h == base_h && h > 0 {
            let below = self.id(x, h - 1, z);
            if !super::block_access::is_solid(below) && !super::block_access::is_liquid(below) {
                for y in (0..h - 1).rev() {
                    let id = self.id(x, y, z);
                    if super::block_access::is_solid(id) || super::block_access::is_liquid(id) {
                        return y + 1;
                    }
                }
                return 0;
            }
        }
        h
    }
}

/// Chunk lifecycle state, matching LiteCore's `isGenerated` / `isPopulated`.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkState {
    Generated,
    Populated,
}

/// Why a population request could not start right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeginError {
    /// The same chunk is already queued for population.
    AlreadyQueued,
    /// The bounded population queue is full.
    QueueFull,
    /// A 3x3 neighbour is currently being populated.
    Locked,
}

/// Permission to run one population pass.
///
/// Captures the generation of the centre and all eight neighbours, exactly like
/// `PopulationTask` captures `expectedGeneration` for each chunk when it is
/// constructed. The ticket also owns the queue/lock bookkeeping, so it must be
/// handed back to [`ChunkPipeline::complete_population`] even on failure.
pub struct PopulationTicket {
    pub x: i32,
    pub z: i32,
    expected: FxHashMap<(i32, i32), u64>,
}

impl PopulationTicket {
    /// Every chunk and generation observed by this pass.
    pub fn observed(&self) -> impl Iterator<Item = ((i32, i32), u64)> + '_ {
        self.expected
            .iter()
            .map(|(&(x, z), &generation)| ((x, z), generation))
    }
}

/// Per-chunk lifecycle, generation counters and population queue/locks.
pub struct ChunkPipeline {
    generations: FxHashMap<(i32, i32), u64>,
    generated: FxHashSet<(i32, i32)>,
    populated: FxHashSet<(i32, i32)>,
    queue: VecDeque<(i32, i32)>,
    queued: FxHashSet<(i32, i32)>,
    locks: FxHashSet<(i32, i32)>,
    queue_limit: usize,
    stale_results: u64,
}

impl ChunkPipeline {
    pub fn new(queue_limit: usize) -> Self {
        Self {
            generations: FxHashMap::default(),
            generated: FxHashSet::default(),
            populated: FxHashSet::default(),
            queue: VecDeque::new(),
            queued: FxHashSet::default(),
            locks: FxHashSet::default(),
            queue_limit: queue_limit.max(1),
            stale_results: 0,
        }
    }

    #[cfg(test)]
    pub fn state(&self, x: i32, z: i32) -> Option<ChunkState> {
        if self.populated.contains(&(x, z)) {
            Some(ChunkState::Populated)
        } else if self.generated.contains(&(x, z)) {
            Some(ChunkState::Generated)
        } else {
            None
        }
    }

    pub fn is_populated(&self, x: i32, z: i32) -> bool {
        self.populated.contains(&(x, z))
    }

    /// Record that base terrain for this chunk exists.
    pub fn mark_generated(&mut self, x: i32, z: i32) {
        self.generated.insert((x, z));
    }

    /// Record that this chunk has been fully populated.
    pub fn mark_populated(&mut self, x: i32, z: i32) {
        self.generated.insert((x, z));
        self.populated.insert((x, z));
    }

    /// Mark a chunk as not populated (used when stored state says so).
    pub fn clear_populated(&mut self, x: i32, z: i32) {
        self.populated.remove(&(x, z));
    }

    pub fn generation(&self, x: i32, z: i32) -> u64 {
        self.generations.get(&(x, z)).copied().unwrap_or(0)
    }

    /// Invalidate every result that captured this chunk before this point.
    /// Called whenever the chunk's contents change.
    pub fn invalidate(&mut self, x: i32, z: i32) -> u64 {
        let generation = self.generations.entry((x, z)).or_insert(0);
        *generation = generation.wrapping_add(1);
        *generation
    }

    pub fn is_current(&self, x: i32, z: i32, expected: u64) -> bool {
        self.generation(x, z) == expected
    }

    pub fn record_stale_result(&mut self) {
        self.stale_results = self.stale_results.saturating_add(1);
    }

    #[cfg(test)]
    pub fn stale_results(&self) -> u64 {
        self.stale_results
    }

    #[cfg(test)]
    pub fn queued_len(&self) -> usize {
        self.queue.len()
    }

    pub fn is_population_blocked(&self, x: i32, z: i32) -> bool {
        if self.queued.contains(&(x, z)) {
            return true;
        }
        for dz in -1..=1 {
            for dx in -1..=1 {
                if self.locks.contains(&(x + dx, z + dz)) {
                    return true;
                }
            }
        }
        false
    }

    #[cfg(test)]
    pub fn locked_len(&self) -> usize {
        self.locks.len()
    }

    /// Try to reserve the centre and its 3x3 neighbourhood for population.
    ///
    /// This is `Level::populateChunk`'s guard: refuse when the chunk is already
    /// queued, when the bounded queue is full, or when any chunk in the 3x3
    /// neighbourhood is locked by another population pass. `force` bypasses the
    /// queue-size limit, matching LiteCore's `$force` flag.
    pub fn begin_population(
        &mut self,
        x: i32,
        z: i32,
        force: bool,
    ) -> Result<PopulationTicket, BeginError> {
        if self.queued.contains(&(x, z)) {
            return Err(BeginError::AlreadyQueued);
        }
        if !force && self.queue.len() >= self.queue_limit {
            return Err(BeginError::QueueFull);
        }
        for dz in -1..=1 {
            for dx in -1..=1 {
                if self.locks.contains(&(x + dx, z + dz)) {
                    return Err(BeginError::Locked);
                }
            }
        }

        let mut expected = FxHashMap::with_capacity_and_hasher(9, BuildHasherDefault::default());
        for dz in -1..=1 {
            for dx in -1..=1 {
                let coord = (x + dx, z + dz);
                expected.insert(coord, self.generation(coord.0, coord.1));
                self.locks.insert(coord);
            }
        }
        self.queue.push_back((x, z));
        self.queued.insert((x, z));

        Ok(PopulationTicket { x, z, expected })
    }

    /// Release the queue/lock state for a ticket. Always call this, even when
    /// the population result was dropped as stale, otherwise the chunk could
    /// never be populated again.
    pub fn complete_population(&mut self, ticket: PopulationTicket, success: bool) {
        if self.queued.remove(&(ticket.x, ticket.z)) {
            if let Some(pos) = self.queue.iter().position(|&c| c == (ticket.x, ticket.z)) {
                self.queue.remove(pos);
            }
        }
        for dz in -1..=1 {
            for dx in -1..=1 {
                self.locks.remove(&(ticket.x + dx, ticket.z + dz));
            }
        }
        if success {
            self.mark_populated(ticket.x, ticket.z);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pipeline() -> ChunkPipeline {
        ChunkPipeline::new(2)
    }

    #[test]
    fn lifecycle_transitions_are_explicit() {
        let mut p = pipeline();
        assert_eq!(p.state(0, 0), None);
        p.mark_generated(0, 0);
        assert_eq!(p.state(0, 0), Some(ChunkState::Generated));
        p.mark_populated(0, 0);
        assert_eq!(p.state(0, 0), Some(ChunkState::Populated));
        p.clear_populated(0, 0);
        assert_eq!(p.state(0, 0), Some(ChunkState::Generated));
    }

    #[test]
    fn generation_counters_detect_stale_results() {
        let mut p = pipeline();
        let expected = p.generation(3, 4);
        assert!(p.is_current(3, 4, expected));
        p.invalidate(3, 4);
        assert!(!p.is_current(3, 4, expected));
        assert!(p.stale_results() == 0);
        p.record_stale_result();
        assert_eq!(p.stale_results(), 1);
    }

    #[test]
    fn population_queue_and_3x3_locks_prevent_overlap() {
        let mut p = pipeline();
        let ticket = p.begin_population(0, 0, false).expect("first pass");
        assert_eq!(p.queued_len(), 1);
        assert_eq!(p.locked_len(), 9);

        // Same chunk cannot be queued twice.
        assert_eq!(
            p.begin_population(0, 0, false).err(),
            Some(BeginError::AlreadyQueued)
        );
        // Overlapping neighbourhood is locked.
        assert_eq!(
            p.begin_population(1, 1, false).err(),
            Some(BeginError::Locked)
        );
        // Non-overlapping chunk can queue while the first is in flight.
        let other = p.begin_population(3, 0, false).expect("disjoint pass");
        assert_eq!(p.queued_len(), 2);
        // Queue is now full.
        assert_eq!(
            p.begin_population(6, 0, false).err(),
            Some(BeginError::QueueFull)
        );

        p.complete_population(other, true);
        assert!(p.is_populated(3, 0));
        assert_eq!(p.queued_len(), 1);
        // Its locks are released, so this area is free again.
        assert_eq!(p.locked_len(), 9);

        p.complete_population(ticket, true);
        assert_eq!(p.queued_len(), 0);
        assert_eq!(p.locked_len(), 0);
        assert!(p.is_populated(0, 0));
    }

    #[test]
    fn failed_population_releases_locks_but_does_not_mark_populated() {
        let mut p = pipeline();
        let ticket = p.begin_population(0, 0, false).expect("first pass");
        p.complete_population(ticket, false);
        assert_eq!(p.queued_len(), 0);
        assert_eq!(p.locked_len(), 0);
        assert!(!p.is_populated(0, 0));
        // It can be retried.
        assert!(p.begin_population(0, 0, false).is_ok());
    }

    #[test]
    fn population_result_captures_base_state_for_main_thread_apply() {
        use crate::world::ModMap;
        use crate::worldgen::generator::WorldGenerator;

        let chunk = Arc::new(WorldGenerator::new(7).generate_chunk(0, 0));
        let base_state = chunk.column(0, 0)[64];
        let mut chunks: [[Option<Arc<GeneratedChunk>>; 3]; 3] =
            std::array::from_fn(|_| std::array::from_fn(|_| None));
        chunks[1][1] = Some(chunk);
        let modifications = ModMap::default();
        let mut workspace = PopulationWorkspace::new(0, 0, chunks, &modifications);

        workspace.set_block(0, 64, 0, 255, 0);
        let changes = workspace.into_changes();

        let write = changes.writes.get(&(0, 64, 0)).unwrap();
        assert_eq!(write.base_state, Some(base_state));
        assert_eq!(write.state, (255, 0));
    }
}
