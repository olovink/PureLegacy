//! Bedrock-native LevelDB world storage with a write-behind worker.
//!
//! On-disk layout follows the legacy Bedrock format used by 1.1.5 (chunk
//! version 4): 16x16x16 subchunks under tag `0x2f`, heightmap+2D biomes under
//! `0x2d`, the legacy chunk version under `0x76` and the finalisation state
//! under `0x36`. The database also stays readable for worlds created by the
//! previous custom (`meta:seed` / `c<cx><cz>`) format; those records are
//! migrated to Bedrock keys as chunks are re-saved.
//!
//! Writes happen on a dedicated thread and are acknowledged back to the game
//! thread. Dirty chunk versions are only cleared when the matching generation
//! has been persisted, so a full queue or a failing disk never loses edits.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::world::FxHasher;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TryRecvError, TrySendError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use rusty_leveldb::compressor::{self, CompressorId};
use rusty_leveldb::{CompressorList, LdbIterator, Options, WriteBatch, DB};
use tracing::{info, warn};

use crate::world::{ModMap, MAX_SUBCHUNKS};

const CHUNK_INDEX_KEY_SIZE: usize = 2 * std::mem::size_of::<i32>();
const CHUNK_KEY_TAG_SIZE: usize = 1;
const SUBCHUNK_KEY_Y_SIZE: usize = 1;
const SUBCHUNK_HEIGHT: usize = 16;
use crate::blocks::ids::METADATA_MASK as BLOCK_METADATA_MASK;

// Bedrock chunk record tags (see Minecraft Wiki / PocketMine ChunkDataKey).
pub(super) const TAG_DATA_2D: u8 = 0x2d;
pub(super) const TAG_SUBCHUNK: u8 = 0x2f;
pub(super) const TAG_FINALIZED_STATE: u8 = 0x36;
pub(super) const TAG_NEW_VERSION: u8 = 0x2c;
pub(super) const TAG_OLD_VERSION: u8 = 0x76;

/// Prefix of persisted container block-entity records: `be:` + three i32 LE.
pub const BLOCK_ENTITY_KEY_PREFIX: &[u8] = b"be:";
const BLOCK_ENTITY_KEY_SIZE: usize = BLOCK_ENTITY_KEY_PREFIX.len() + 12;

/// Prefix of persisted chunk entity records: `ent:` + two i32 LE.
pub const ENTITY_KEY_PREFIX: &[u8] = b"ent:";
const ENTITY_KEY_SIZE: usize = ENTITY_KEY_PREFIX.len() + 8;

/// LevelDB key for a chunk's entity record.
pub fn entity_key(cx: i32, cz: i32) -> Vec<u8> {
    let mut key = Vec::with_capacity(ENTITY_KEY_SIZE);
    key.extend_from_slice(ENTITY_KEY_PREFIX);
    key.extend_from_slice(&cx.to_le_bytes());
    key.extend_from_slice(&cz.to_le_bytes());
    key
}

fn parse_entity_key(key: &[u8]) -> Option<(i32, i32)> {
    if key.len() != ENTITY_KEY_SIZE || !key.starts_with(ENTITY_KEY_PREFIX) {
        return None;
    }
    let body = &key[ENTITY_KEY_PREFIX.len()..];
    Some((
        i32::from_le_bytes(body[0..4].try_into().ok()?),
        i32::from_le_bytes(body[4..8].try_into().ok()?),
    ))
}

/// LevelDB key for a container block entity.
pub fn block_entity_key(pos: (i32, i32, i32)) -> Vec<u8> {
    let mut key = Vec::with_capacity(BLOCK_ENTITY_KEY_SIZE);
    key.extend_from_slice(BLOCK_ENTITY_KEY_PREFIX);
    key.extend_from_slice(&pos.0.to_le_bytes());
    key.extend_from_slice(&pos.1.to_le_bytes());
    key.extend_from_slice(&pos.2.to_le_bytes());
    key
}

fn parse_block_entity_key(key: &[u8]) -> Option<(i32, i32, i32)> {
    if key.len() != BLOCK_ENTITY_KEY_SIZE || !key.starts_with(BLOCK_ENTITY_KEY_PREFIX) {
        return None;
    }
    let body = &key[BLOCK_ENTITY_KEY_PREFIX.len()..];
    Some((
        i32::from_le_bytes(body[0..4].try_into().ok()?),
        i32::from_le_bytes(body[4..8].try_into().ok()?),
        i32::from_le_bytes(body[8..12].try_into().ok()?),
    ))
}

/// Bedrock chunk version for 1.1.0+ legacy (non-paletted) subchunks.
pub(super) const BEDROCK_CHUNK_VERSION: u8 = 4;
/// Legacy subchunk version written by 1.1.x.
pub(super) const SUBCHUNK_CLASSIC_VERSION: u8 = 0;
pub(super) const FINALIZED_NEEDS_POPULATION: u8 = 1;
pub(super) const FINALIZED_DONE: u8 = 2;

/// Levels 0..2: 4096 ids + 2048 metadata + 2048 sky light + 2048 block light.
const SUBCHUNK_BLOCK_COUNT: usize = (crate::world::CHUNK_SIZE as usize).pow(2) * SUBCHUNK_HEIGHT;
const NIBBLE_ARRAY_BYTES: usize = SUBCHUNK_BLOCK_COUNT / 2;
const SUBCHUNK_VERSION_BYTES: usize = 1;
pub(super) const NET_SUBCHUNK_SIZE: usize =
    SUBCHUNK_VERSION_BYTES + SUBCHUNK_BLOCK_COUNT + NIBBLE_ARRAY_BYTES * 3;
/// Disk value for chunk version 4: ids + metadata only (light is regenerated).
pub(super) const DISK_SUBCHUNK_SIZE: usize =
    SUBCHUNK_VERSION_BYTES + SUBCHUNK_BLOCK_COUNT + NIBBLE_ARRAY_BYTES;
const CHUNK_COLUMN_COUNT: usize = (crate::world::CHUNK_SIZE as usize).pow(2);
const HEIGHTMAP_BYTES: usize = CHUNK_COLUMN_COUNT * std::mem::size_of::<u16>();
const BIOME_MAP_BYTES: usize = CHUNK_COLUMN_COUNT;
pub(super) const DATA_2D_SIZE: usize = HEIGHTMAP_BYTES + BIOME_MAP_BYTES;
pub(super) const NET_TRAILER_SIZE: usize = 2;

pub const MAX_SAVE_BATCH: usize = 32;
pub(super) const SAVE_QUEUE_BATCHES: usize = 16;

// Legacy custom format (kept for read + migration only).
pub(super) const LEGACY_SEED_KEY: &[u8] = b"meta:seed";
pub(super) const LEGACY_CHUNK_PREFIX: u8 = b'c';

pub(super) fn chunk_index(cx: i32, cz: i32) -> [u8; CHUNK_INDEX_KEY_SIZE] {
    let mut key = [0u8; CHUNK_INDEX_KEY_SIZE];
    key[0..4].copy_from_slice(&cx.to_le_bytes());
    key[4..8].copy_from_slice(&cz.to_le_bytes());
    key
}

pub(super) fn key_with_tag(
    cx: i32,
    cz: i32,
    tag: u8,
) -> [u8; CHUNK_INDEX_KEY_SIZE + CHUNK_KEY_TAG_SIZE] {
    let mut key = [0u8; CHUNK_INDEX_KEY_SIZE + CHUNK_KEY_TAG_SIZE];
    key[..CHUNK_INDEX_KEY_SIZE].copy_from_slice(&chunk_index(cx, cz));
    key[CHUNK_INDEX_KEY_SIZE] = tag;
    key
}

pub(super) fn subchunk_key(
    cx: i32,
    cz: i32,
    sub_y: i8,
) -> [u8; CHUNK_INDEX_KEY_SIZE + CHUNK_KEY_TAG_SIZE + SUBCHUNK_KEY_Y_SIZE] {
    let mut key = [0u8; CHUNK_INDEX_KEY_SIZE + CHUNK_KEY_TAG_SIZE + SUBCHUNK_KEY_Y_SIZE];
    key[..CHUNK_INDEX_KEY_SIZE].copy_from_slice(&chunk_index(cx, cz));
    key[CHUNK_INDEX_KEY_SIZE] = TAG_SUBCHUNK;
    key[CHUNK_INDEX_KEY_SIZE + CHUNK_KEY_TAG_SIZE] = sub_y as u8;
    key
}

pub(super) fn legacy_chunk_key(cx: i32, cz: i32) -> [u8; 9] {
    let mut key = [0u8; 9];
    key[0] = LEGACY_CHUNK_PREFIX;
    key[1..5].copy_from_slice(&cx.to_be_bytes());
    key[5..9].copy_from_slice(&cz.to_be_bytes());
    key
}

pub(super) fn parse_legacy_chunk_key(key: &[u8]) -> Option<(i32, i32)> {
    if key.len() != 9 || key[0] != LEGACY_CHUNK_PREFIX {
        return None;
    }
    let cx = i32::from_be_bytes(key[1..5].try_into().ok()?);
    let cz = i32::from_be_bytes(key[5..9].try_into().ok()?);
    Some((cx, cz))
}

/// Legacy custom chunk record used by older PureLegacy builds.
#[derive(Clone, Default)]
pub(super) struct ChunkRecord {
    #[cfg(test)]
    populated: bool,
    /// (y, lx, lz, id, meta)
    #[cfg(test)]
    modifications: Vec<(i32, u8, u8, u8, u8)>,
}

pub(super) fn legacy_entry(bytes: &[u8], off: usize) -> Option<(i32, u8, u8, u8, u8)> {
    let end = off.checked_add(6)?;
    let entry = bytes.get(off..end)?;
    let y = i16::from_le_bytes(entry[0..2].try_into().ok()?) as i32;
    Some((
        y,
        entry[2] & BLOCK_METADATA_MASK,
        entry[3] & BLOCK_METADATA_MASK,
        entry[4],
        entry[5] & BLOCK_METADATA_MASK,
    ))
}

impl ChunkRecord {
    /// Parse the header and return `(populated, entry_count)`.
    fn header(bytes: &[u8]) -> Option<(bool, usize)> {
        if bytes.len() < 6 || bytes[0] != 1 {
            return None;
        }
        let count = u32::from_le_bytes(bytes[2..6].try_into().ok()?) as usize;
        // Guard against misinterpreting arbitrary Bedrock values as a legacy
        // record: every entry is exactly six bytes
        // (y:i16, lx:u8, lz:u8, id:u8, meta:u8).
        if count > (bytes.len() - 6) / 6 {
            return None;
        }
        Some((bytes[1] != 0, count))
    }

    #[cfg(test)]
    fn decode(bytes: &[u8]) -> Option<Self> {
        let (populated, count) = Self::header(bytes)?;
        let mut modifications = Vec::with_capacity(count);
        let mut off = 6usize;
        for _ in 0..count {
            let entry = legacy_entry(bytes, off)?;
            modifications.push(entry);
            off += 6;
        }
        Some(Self {
            populated,
            modifications,
        })
    }
}

/// Snapshot of one chunk queued for persistence.
pub struct ChunkSnapshot {
    pub cx: i32,
    pub cz: i32,
    pub populated: bool,
    /// Monotonic version of this chunk's contents.
    pub generation: u64,
    /// Serialized network chunk payload (same layout as `World::chunk_data`).
    pub data: Arc<[u8]>,
    /// Subchunk Y layers touched by this change set. `None` writes every layer
    /// (new chunk, shutdown, hand-crafted snapshots).
    pub changed_subchunks: Option<Vec<i8>>,
}

#[derive(Clone, Copy, Debug)]
pub struct SaveResult {
    pub cx: i32,
    pub cz: i32,
    pub generation: u64,
    pub ok: bool,
}

#[derive(Default)]
pub struct StorageMetrics {
    pub queued: AtomicU64,
    pub batches: AtomicU64,
    pub written: AtomicU64,
    pub failed: AtomicU64,
    pub queue_full: AtomicU64,
    pub bytes: AtomicU64,
    pub last_batch_us: AtomicU64,
    /// `DB::flush` calls that returned an error.
    pub flush_failed: AtomicU64,
    /// Player/block-entity/entity-record writes rejected by LevelDB.
    pub direct_write_failed: AtomicU64,
}

impl StorageMetrics {
    pub fn queued(&self) -> u64 {
        self.queued.load(Ordering::Relaxed)
    }
    pub fn batches(&self) -> u64 {
        self.batches.load(Ordering::Relaxed)
    }
    pub fn written(&self) -> u64 {
        self.written.load(Ordering::Relaxed)
    }
    pub fn failed(&self) -> u64 {
        self.failed.load(Ordering::Relaxed)
    }
    pub fn queue_full(&self) -> u64 {
        self.queue_full.load(Ordering::Relaxed)
    }
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }
    pub fn last_batch_ms(&self) -> f64 {
        self.last_batch_us.load(Ordering::Relaxed) as f64 / 1000.0
    }
    pub fn flush_failed(&self) -> u64 {
        self.flush_failed.load(Ordering::Relaxed)
    }
    pub fn direct_write_failed(&self) -> u64 {
        self.direct_write_failed.load(Ordering::Relaxed)
    }
}

mod block_entity;
mod chunk;
mod level_dat;
pub(crate) use level_dat::read_level_dat_time;
mod player;
mod worker;

#[allow(unused_imports)]
pub use block_entity::{
    decode_container_items, decode_entities, encode_container_items, encode_entities,
    ENTITY_KIND_MINECART_CHEST,
};
#[allow(unused_imports)]
pub use chunk::{RawBedrockChunk, RawSubChunk};
pub use player::{decode_saved_player, encode_saved_player, player_key, SavedItem, SavedPlayer};
pub use worker::StorageWorker;

pub struct LoadedWorldData {
    pub legacy_seed: Option<u32>,
    pub populated: HashSet<(i32, i32)>,
    pub modifications: ModMap,
    pub bedrock_chunks: Vec<RawBedrockChunk>,
    /// Persisted container block entities: position -> encoded slots.
    pub block_entities: HashMap<(i32, i32, i32), Vec<u8>, BuildHasherDefault<FxHasher>>,
    /// Persisted chunk entity records: chunk -> encoded entities.
    pub entity_records: HashMap<(i32, i32), Vec<u8>, BuildHasherDefault<FxHasher>>,
    /// Compact per-chunk index for lazy chunk loading (see `StoredChunkMeta`).
    pub stored_index: HashMap<(i32, i32), StoredChunkMeta, BuildHasherDefault<FxHasher>>,
}

/// Compact per-chunk metadata kept in memory when the world is lazily loaded:
/// which subchunk layers exist in the database, whether a 2D record is stored,
/// and whether the chunk is populated. Payload bytes stay on disk until the
/// chunk is actually needed.
#[derive(Clone, Debug, Default)]
pub struct StoredChunkMeta {
    pub populated: bool,
    /// Subchunk Y layers present in the database.
    pub subchunk_ys: Vec<i8>,
    pub has_data_2d: bool,
}

pub struct OpenedWorld {
    pub seed: i64,
    pub worker: StorageWorker,
    pub load_rx: Receiver<LoadedWorldData>,
}

/// LevelDB options for the chunk store.
///
/// Chunk values are large and highly repetitive (4096-byte block id arrays that
/// are mostly stone/air), so Snappy compression cuts the bytes written and
/// compacted several times over; old uncompressed blocks stay readable because
/// every block records its own compression id and all ids are registered here.
///
/// `rusty-leveldb` runs compaction synchronously inside `DB::write`, so the
/// memtable/file sizes are deliberately large: fewer L0 files means fewer (and
/// amortised) compaction stalls on the storage thread.
pub(super) fn storage_options() -> Options {
    let mut compressors = CompressorList::new();
    compressors.set(compressor::NoneCompressor);
    compressors.set(compressor::SnappyCompressor);
    compressors.set(level_dat::ZlibRawCompressor);
    Options {
        create_if_missing: true,
        compressor: compressor::SnappyCompressor::ID,
        compressor_list: Rc::new(compressors),
        write_buffer_size: 32 * 1024 * 1024,
        max_file_size: 32 * 1024 * 1024,
        block_size: 16 * 1024,
        block_cache_capacity_bytes: 128 * 1024 * 1024,
        max_open_files: 2048,
        ..Options::default()
    }
}

/// Open the database and start background scan + write-behind worker.
/// Returns quickly; world data arrives via `OpenedWorld::load_rx`.
#[allow(dead_code)]
pub fn open_world(dir: impl AsRef<Path>, seed_fallback: i64) -> Result<OpenedWorld, String> {
    open_world_named(dir, seed_fallback, "PureLegacy", 1, true)
}

/// Open a world using configured metadata for a newly-created `level.dat`.
/// Existing worlds keep their stored seed and metadata.
pub fn open_world_named(
    dir: impl AsRef<Path>,
    seed_fallback: i64,
    world_name: &str,
    gamemode: i32,
    preload: bool,
) -> Result<OpenedWorld, String> {
    let dir = dir.as_ref();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let db_path = dir.join("db");
    std::fs::create_dir_all(&db_path).map_err(|e| e.to_string())?;

    let options = storage_options();

    let db_started = Instant::now();
    let db = DB::open(&db_path, options).map_err(|e| format!("{e:?}"))?;
    let db_open = db_started.elapsed();

    let level_seed = level_dat::read_level_dat_seed(dir);
    let seed = level_seed.unwrap_or(seed_fallback);
    if level_seed.is_none() {
        if let Err(e) = write_level_dat(dir, seed, world_name, gamemode, 0) {
            warn!("Failed to write level.dat: {e}");
        }
    }

    let (load_tx, load_rx) = mpsc::channel::<LoadedWorldData>();
    let worker = StorageWorker::spawn(db, load_tx, preload);
    info!(
        "LevelDB world opening at {} (seed={}, db_open={:?}, background_scan=true)",
        dir.display(),
        seed,
        db_open,
    );

    Ok(OpenedWorld {
        seed,
        worker,
        load_rx,
    })
}

pub(super) struct ScanResult {
    pub legacy_seed: Option<u32>,
    pub populated: HashSet<(i32, i32)>,
    pub modifications: ModMap,
    pub bedrock_chunks: Vec<RawBedrockChunk>,
    pub stored_index: HashMap<(i32, i32), StoredChunkMeta, BuildHasherDefault<FxHasher>>,
    pub block_entities: HashMap<(i32, i32, i32), Vec<u8>, BuildHasherDefault<FxHasher>>,
    /// Persisted chunk entity records: chunk -> encoded entities.
    pub entity_records: HashMap<(i32, i32), Vec<u8>, BuildHasherDefault<FxHasher>>,
}

pub(in crate::world_storage) fn load_db(
    db: &mut DB,
    rx: &Receiver<worker::SaveMsg>,
    done_tx: &Sender<Vec<SaveResult>>,
    metrics: &StorageMetrics,
    pending: &mut Vec<ChunkSnapshot>,
    keep_chunks: bool,
) -> (ScanResult, bool) {
    let mut legacy_seed = None;
    let mut populated = HashSet::new();
    let mut modifications = ModMap::default();
    let mut bedrock: HashMap<(i32, i32), RawBedrockChunk, BuildHasherDefault<FxHasher>> =
        HashMap::with_hasher(BuildHasherDefault::default());
    let mut stored_index: HashMap<(i32, i32), StoredChunkMeta, BuildHasherDefault<FxHasher>> =
        HashMap::with_hasher(BuildHasherDefault::default());
    let mut finalised: HashMap<(i32, i32), bool, BuildHasherDefault<FxHasher>> =
        HashMap::with_hasher(BuildHasherDefault::default());
    let mut block_entities: HashMap<(i32, i32, i32), Vec<u8>, BuildHasherDefault<FxHasher>> =
        HashMap::with_hasher(BuildHasherDefault::default());
    let mut entity_records: HashMap<(i32, i32), Vec<u8>, BuildHasherDefault<FxHasher>> =
        HashMap::with_hasher(BuildHasherDefault::default());
    // Collect raw subchunk payloads during scan; decode after scan (deferred/lazy).
    // Pre-sized: a loaded world has ~16 subchunks per chunk; avoids repeated
    // growth copies of large entries while scanning hundreds of thousands of keys.
    let mut raw_subs: Vec<((i32, i32), i8, Vec<u8>)> = Vec::with_capacity(16 * 1024);

    let mut iter = match db.new_iter() {
        Ok(iter) => iter,
        Err(e) => {
            warn!("Failed to create LevelDB iterator: {e:?}");
            return (
                ScanResult {
                    legacy_seed,
                    populated,
                    modifications,
                    bedrock_chunks: Vec::new(),
                    stored_index,
                    block_entities,
                    entity_records,
                },
                false,
            );
        }
    };

    let mut key = Vec::new();
    let mut value = Vec::new();
    let mut scanned: u64 = 0;
    let mut last_report = Instant::now();
    iter.seek_to_first();
    while iter.valid() {
        if scanned.is_multiple_of(64) && worker::pump_during_scan(db, rx, done_tx, metrics, pending)
        {
            return (
                ScanResult {
                    legacy_seed,
                    populated,
                    modifications,
                    bedrock_chunks: Vec::new(),
                    stored_index,
                    block_entities,
                    entity_records,
                },
                true,
            );
        }
        scanned += 1;
        if last_report.elapsed() >= Duration::from_secs(2) {
            info!(
                "World preload: scanning database... {} keys, {} chunks found",
                scanned,
                bedrock.len() + stored_index.len()
            );
            last_report = Instant::now();
        }
        key.clear();
        value.clear();
        iter.current(&mut key, &mut value);

        if key.starts_with(BLOCK_ENTITY_KEY_PREFIX) {
            if let Some(pos) = parse_block_entity_key(&key) {
                if !value.is_empty() {
                    block_entities.insert(pos, value.clone());
                }
            }
            iter.advance();
            continue;
        }

        if key.starts_with(ENTITY_KEY_PREFIX) {
            if let Some(coord) = parse_entity_key(&key) {
                if !value.is_empty() {
                    entity_records.insert(coord, value.clone());
                }
            }
            iter.advance();
            continue;
        }

        if key == LEGACY_SEED_KEY && value.len() == 4 {
            legacy_seed = Some(u32::from_le_bytes(value[..4].try_into().unwrap()));
        }

        if let Some((cx, cz)) = parse_legacy_chunk_key(&key) {
            // Insert directly into the global map: building a temporary Vec per
            // chunk doubled both allocations and time on worlds with millions
            // of sparse edits.
            if let Some((chunk_populated, count)) = ChunkRecord::header(&value) {
                if chunk_populated {
                    populated.insert((cx, cz));
                }
                let base_x = cx * 16;
                let base_z = cz * 16;
                let mut off = 6usize;
                let mut ok = true;
                for _ in 0..count {
                    let Some((y, lx, lz, id, meta)) = legacy_entry(&value, off) else {
                        ok = false;
                        break;
                    };
                    modifications.insert((base_x + lx as i32, y, base_z + lz as i32), (id, meta));
                    off += 6;
                }
                debug_assert!(ok, "header validated every legacy entry");
                if ok {
                    iter.advance();
                    continue;
                }
            }
            // A key that looks like a legacy chunk but fails to decode must not
            // fall through to the Bedrock parser, where its big-endian bytes
            // would be misread as a bogus coordinate.
            warn!(
                cx,
                cz,
                len = value.len(),
                "Corrupt legacy chunk record, skipping"
            );
            iter.advance();
            continue;
        }

        if key.len() >= 9 {
            let cx = i32::from_le_bytes(key[0..4].try_into().unwrap());
            let cz = i32::from_le_bytes(key[4..8].try_into().unwrap());
            let tag = key[CHUNK_INDEX_KEY_SIZE];
            let coord = (cx, cz);
            match tag {
                TAG_OLD_VERSION | TAG_NEW_VERSION if key.len() == 9 => {
                    if keep_chunks {
                        bedrock.entry(coord).or_insert_with(|| RawBedrockChunk {
                            cx,
                            cz,
                            populated: true,
                            subchunks: Vec::new(),
                            data_2d: None,
                        });
                    } else {
                        stored_index.entry(coord).or_default();
                    }
                }
                TAG_FINALIZED_STATE if key.len() == 9 => {
                    let done = value.first().copied() == Some(FINALIZED_DONE);
                    finalised.insert(coord, done);
                }
                TAG_DATA_2D if key.len() == 9 => {
                    if value.len() == DATA_2D_SIZE {
                        if keep_chunks {
                            bedrock
                                .entry(coord)
                                .or_insert_with(|| RawBedrockChunk {
                                    cx,
                                    cz,
                                    populated: true,
                                    subchunks: Vec::new(),
                                    data_2d: None,
                                })
                                .data_2d = Some(std::mem::take(&mut value));
                        } else {
                            stored_index.entry(coord).or_default().has_data_2d = true;
                        }
                    }
                }
                TAG_SUBCHUNK
                    if key.len()
                        == CHUNK_INDEX_KEY_SIZE + CHUNK_KEY_TAG_SIZE + SUBCHUNK_KEY_Y_SIZE =>
                {
                    let sub_y = key[CHUNK_INDEX_KEY_SIZE + CHUNK_KEY_TAG_SIZE] as i8;
                    if keep_chunks {
                        // Don't decode during scan; collect coordinates + raw payload.
                        raw_subs.push((coord, sub_y, std::mem::take(&mut value)));
                    } else {
                        stored_index
                            .entry(coord)
                            .or_default()
                            .subchunk_ys
                            .push(sub_y);
                    }
                }
                _ => {}
            }
        }

        iter.advance();
    }

    // Decode collected subchunks after scan (deferred; not inside the key loop).
    for ((cx, cz), sub_y, data) in raw_subs {
        if let Some(sub) = decode_subchunk(data, sub_y) {
            bedrock
                .entry((cx, cz))
                .or_insert_with(|| RawBedrockChunk {
                    cx,
                    cz,
                    populated: true,
                    subchunks: Vec::new(),
                    data_2d: None,
                })
                .subchunks
                .push(sub);
        }
    }

    for (coord, chunk) in bedrock.iter_mut() {
        chunk.populated = finalised.get(coord).copied().unwrap_or(true);
        // Highest subchunk first keeps diffing/IO predictable.
        chunk.subchunks.sort_by_key(|s| s.sub_y);
    }

    for (coord, meta) in stored_index.iter_mut() {
        meta.populated = finalised.get(coord).copied().unwrap_or(true);
        meta.subchunk_ys.sort_unstable();
    }

    let mut chunks: Vec<RawBedrockChunk> = bedrock.into_values().collect();
    chunks.sort_by_key(|c| (c.cx, c.cz));
    (
        ScanResult {
            legacy_seed,
            populated,
            modifications,
            bedrock_chunks: chunks,
            stored_index,
            block_entities,
            entity_records,
        },
        false,
    )
}

#[cfg(test)]
pub(in crate::world_storage) use chunk::parse_chunk_payload;
pub(in crate::world_storage) use chunk::{decode_subchunk, encode_chunk};
pub(crate) use level_dat::write_level_dat;
#[cfg(test)]
pub(in crate::world_storage) use level_dat::{
    encode_level_dat, find_nbt_long, read_level_dat_seed, ZlibRawCompressor,
};

#[cfg(test)]
mod tests;
