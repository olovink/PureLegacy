use std::borrow::Cow;
use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::sync::OnceLock;
use std::sync::{Arc, Mutex};
use std::thread;

use super::generator::GeneratedChunk;
use crate::blocks::ids::WATER;
use crate::world::{BLOCK_AIR, CHUNK_SIZE, MAX_SUBCHUNKS, WORLD_HEIGHT};

const WH: usize = WORLD_HEIGHT as usize;
const AREA: usize = 16 * 16;
const CHUNK_DATA_QUEUE_BOUND: usize = 512;

/// Maximum light level. Propagated light can cross at most this many blocks,
/// so exact cross-chunk lighting only needs a padded margin of this width.
const LIGHT_MARGIN: usize = 15;
/// Padded horizontal size: the center chunk plus `LIGHT_MARGIN` on each side.
const PAD: usize = 16 + 2 * LIGHT_MARGIN;
const PAD_VOLUME: usize = PAD * PAD * WH;
const SUBCHUNK_STRIDE: usize = 1 + 4096 + 2048 + 2048 + 2048;

/// Sentinel for padding that belongs to a chunk which is not loaded.
/// It is opaque and non-emissive, so light never leaks in from unknown terrain.
const PAD_VOID: u8 = u8::MAX;

#[inline]
fn pad_index(px: usize, y: usize, pz: usize) -> usize {
    (pz * PAD + px) * WH + y
}

/// Manhattan distance from a padded column to the center chunk. Light loses at
/// least one level per step, so a cell with `level <= distance` can never reach
/// the center chunk and its flood-fill branch can be dropped.
#[inline]
fn distance_to_center(px: usize, pz: usize) -> usize {
    #[inline]
    fn axis(v: usize) -> usize {
        if v < LIGHT_MARGIN {
            LIGHT_MARGIN - v
        } else {
            v.saturating_sub(LIGHT_MARGIN + 15)
        }
    }
    axis(px) + axis(pz)
}

/// Precomputed per-block-id lighting properties.
///
/// `BlockInfo` is large and `block_info()` is called in the inner loops, so the
/// payload builder resolves the whole table once instead of per voxel.
struct LightTable {
    opacity: [u8; 256],
    opaque: [bool; 256],
    emission: [u8; 256],
}

impl LightTable {
    fn new() -> Self {
        let mut t = Self {
            opacity: [0; 256],
            opaque: [false; 256],
            emission: [0; 256],
        };
        for id in 0..=255u8 {
            let info = crate::blocks::block_info(id);
            t.opacity[id as usize] = info.light_filter;
            // Opaque to skylight: blocks that fully stop light or are marked
            // non-transparent by block data. Emissive transparent blocks (e.g.
            // torches) must not block skylight.
            t.opaque[id as usize] =
                id != BLOCK_AIR && (info.light_filter >= 15 || !info.transparent);
            t.emission[id as usize] = info.light_level;
        }
        t
    }

    #[inline]
    fn opacity(&self, id: u8) -> u8 {
        if id == BLOCK_AIR {
            0
        } else {
            self.opacity[id as usize]
        }
    }

    #[inline]
    fn opaque(&self, id: u8) -> bool {
        id == PAD_VOID || self.opaque[id as usize]
    }

    #[inline]
    fn emission(&self, id: u8) -> u8 {
        if id == PAD_VOID {
            0
        } else {
            self.emission[id as usize]
        }
    }
}

/// Light level a cell at `level` gives to a neighbour with `opacity`.
///
/// Vanilla sky light keeps its full strength when it travels straight down
/// through fully transparent blocks, which is why open shafts are lit all the
/// way to the bottom. Every other step decays by at least one.
#[inline]
fn propagated(level: u8, opacity: u8, downward: bool) -> u8 {
    if downward && level == 15 && opacity == 0 {
        15
    } else {
        level.saturating_sub(opacity.max(1))
    }
}

#[inline]
fn relax(
    light: &mut [u8],
    ids: &[u8],
    nidx: usize,
    level: u8,
    downward: bool,
    queue: &mut VecDeque<usize>,
    table: &LightTable,
) {
    let nid = ids[nidx];
    if table.opaque(nid) {
        return;
    }
    let next = propagated(level, table.opacity(nid), downward);
    if next <= light[nidx] {
        return;
    }
    // Only keep branches that can still reach the center chunk.
    let col = nidx / WH;
    if next as usize <= distance_to_center(col % PAD, col / PAD) {
        return;
    }
    light[nidx] = next;
    queue.push_back(nidx);
}

/// Flood fill over the padded volume: seeds are cells whose level is already
/// written into `light`. `is_sky` enables the vanilla no-decay downward rule.
fn flood_light(light: &mut [u8], ids: &[u8], seeds: &[usize], is_sky: bool, table: &LightTable) {
    let mut queue = VecDeque::with_capacity(seeds.len().max(256));
    for &idx in seeds {
        if light[idx] > 1 {
            queue.push_back(idx);
        }
    }
    while let Some(idx) = queue.pop_front() {
        let level = light[idx];
        if level <= 1 {
            continue;
        }
        let y = idx % WH;
        let col = idx / WH;
        let px = col % PAD;
        let pz = col / PAD;
        if y > 0 {
            relax(light, ids, idx - 1, level, is_sky, &mut queue, table);
        }
        if y + 1 < WH {
            relax(light, ids, idx + 1, level, false, &mut queue, table);
        }
        if px > 0 {
            relax(light, ids, idx - WH, level, false, &mut queue, table);
        }
        if px + 1 < PAD {
            relax(light, ids, idx + WH, level, false, &mut queue, table);
        }
        if pz > 0 {
            relax(light, ids, idx - PAD * WH, level, false, &mut queue, table);
        }
        if pz + 1 < PAD {
            relax(light, ids, idx + PAD * WH, level, false, &mut queue, table);
        }
    }
}

/// Could a non-opaque neighbour gain sky light from a cell at `level`?
#[inline]
fn can_gain(
    light: &[u8],
    ids: &[u8],
    nidx: usize,
    level: u8,
    downward: bool,
    table: &LightTable,
) -> bool {
    // Fast reject: propagation never raises a neighbour above our own level,
    // and open-sky cells are all 15, so most checks stop here.
    let current = light[nidx];
    if current >= level {
        return false;
    }
    let nid = ids[nidx];
    if table.opaque(nid) {
        return false;
    }
    propagated(level, table.opacity(nid), downward) > current
}

/// Seed the sky flood fill only from cells at a shadow boundary.
///
/// Every open-sky cell is already at 15 after the direct column pass, so
/// pushing all of them into the BFS would be pure overhead. Only cells that can
/// actually brighten a neighbour need to be queued.
fn sky_seeds(sky: &[u8], ids: &[u8], table: &LightTable, scan_top: usize) -> Vec<usize> {
    let mut seeds = Vec::new();
    for pz in 0..PAD {
        for px in 0..PAD {
            let base = (pz * PAD + px) * WH;
            for y in 0..scan_top.min(WH) {
                let idx = base + y;
                let level = sky[idx];
                if level <= 1 {
                    continue;
                }
                let mut push = false;
                if y > 0 {
                    push = can_gain(sky, ids, idx - 1, level, true, table);
                }
                if !push && y + 1 < WH {
                    push = can_gain(sky, ids, idx + 1, level, false, table);
                }
                if !push && px > 0 {
                    push = can_gain(sky, ids, idx - WH, level, false, table);
                }
                if !push && px + 1 < PAD {
                    push = can_gain(sky, ids, idx + WH, level, false, table);
                }
                if !push && pz > 0 {
                    push = can_gain(sky, ids, idx - PAD * WH, level, false, table);
                }
                if !push && pz + 1 < PAD {
                    push = can_gain(sky, ids, idx + PAD * WH, level, false, table);
                }
                if push && level as usize > distance_to_center(px, pz) {
                    seeds.push(idx);
                }
            }
        }
    }
    seeds
}

/// One neighbour chunk used as lighting input, with its pending block edits.
pub struct LightNeighbor {
    pub chunk: Arc<GeneratedChunk>,
    pub mods: Vec<(u16, u8, u8)>,
}

/// One serialized-chunk build request.
pub struct ChunkDataJob {
    pub cx: i32,
    pub cz: i32,
    pub ver: u64,
    pub chunk: Arc<GeneratedChunk>,
    pub mods: Vec<(u16, u8, u8)>,
    /// 3x3 neighbourhood indexed `(dz + 1) * 3 + (dx + 1)`; index 4 is unused.
    pub neighbors: [Option<LightNeighbor>; 9],
    /// Payload cached for this chunk before the edit, used to detect which
    /// neighbours really need relighting. `None` when nothing was cached.
    pub base: Option<Arc<[u8]>>,
}

/// `(cx, cz, ver, payload, changed-neighbour mask)`.
///
/// The mask uses the same 3x3 indexing as [`ChunkDataJob::neighbors`]; bit 4 is
/// never set.
pub type ChunkDataResult = (i32, i32, u64, Arc<[u8]>, u16);

pub struct ChunkDataWorker {
    tx: Option<SyncSender<ChunkDataJob>>,
    rx: Receiver<ChunkDataResult>,
    handles: Vec<thread::JoinHandle<()>>,
}

impl ChunkDataWorker {
    pub fn new(workers: usize) -> Self {
        let workers = workers.max(1);
        let (job_tx, job_rx) = mpsc::sync_channel::<ChunkDataJob>(CHUNK_DATA_QUEUE_BOUND);
        let (res_tx, res_rx) = mpsc::sync_channel::<ChunkDataResult>(CHUNK_DATA_QUEUE_BOUND);
        let job_rx = Arc::new(Mutex::new(job_rx));
        let mut handles = Vec::with_capacity(workers);
        for idx in 0..workers {
            let job_rx = Arc::clone(&job_rx);
            let res_tx = res_tx.clone();
            let name = format!("purelegacy-chunkdata-{idx}");
            let handle = thread::Builder::new()
                .name(name)
                .spawn(move || worker_loop(job_rx, res_tx))
                .expect("spawn chunk data worker");
            handles.push(handle);
        }
        drop(res_tx);
        Self {
            tx: Some(job_tx),
            rx: res_rx,
            handles,
        }
    }

    pub fn enqueue(&self, job: ChunkDataJob) -> bool {
        let Some(tx) = &self.tx else {
            return false;
        };
        match tx.try_send(job) {
            Ok(()) => true,
            Err(mpsc::TrySendError::Full(_)) | Err(mpsc::TrySendError::Disconnected(_)) => false,
        }
    }

    pub fn drain_completed(&self, limit: usize) -> Vec<ChunkDataResult> {
        let mut out = Vec::with_capacity(limit.min(CHUNK_DATA_QUEUE_BOUND));
        for _ in 0..limit {
            match self.rx.try_recv() {
                Ok(r) => out.push(r),
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
        out
    }

    pub fn shutdown(&mut self) {
        self.tx.take();
        super::join_workers_draining(&self.rx, &mut self.handles);
    }
}

impl Drop for ChunkDataWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn worker_loop(job_rx: Arc<Mutex<Receiver<ChunkDataJob>>>, res_tx: SyncSender<ChunkDataResult>) {
    loop {
        let job = {
            let rx = match job_rx.lock() {
                Ok(rx) => rx,
                Err(_) => return,
            };
            match rx.recv() {
                Ok(j) => j,
                Err(_) => return,
            }
        };
        let ChunkDataJob {
            cx,
            cz,
            ver,
            chunk,
            mods,
            neighbors,
            base,
        } = job;
        let (data, changed) =
            build_chunk_payload_with_neighbors(cx, cz, &chunk, &mods, &neighbors, base.as_deref());
        if res_tx.send((cx, cz, ver, data, changed)).is_err() {
            return;
        }
    }
}

#[allow(dead_code)]
pub fn build_chunk_payload(
    cx: i32,
    cz: i32,
    chunk: &GeneratedChunk,
    mods: &[(u16, u8, u8)],
) -> Arc<[u8]> {
    let neighbors: [Option<LightNeighbor>; 9] = std::array::from_fn(|_| None);
    build_chunk_payload_with_neighbors(cx, cz, chunk, mods, &neighbors, None).0
}

#[inline]
fn payload_subchunks(payload: &[u8]) -> usize {
    payload.first().copied().unwrap_or(0) as usize
}

#[inline]
fn payload_light(
    payload: &[u8],
    subchunks: usize,
    is_block_light: bool,
    lx: usize,
    y: usize,
    lz: usize,
) -> u8 {
    let sub = y / 16;
    if sub >= subchunks {
        return if is_block_light { 0 } else { 15 };
    }
    let local_y = y % 16;
    let index = (lx << 7) | (lz << 3) | (local_y >> 1);
    let offset =
        1 + sub * SUBCHUNK_STRIDE + 1 + 4096 + 2048 + if is_block_light { 2048 } else { 0 };
    let b = payload.get(offset + index).copied().unwrap_or(0);
    if local_y & 1 == 0 {
        b & 0x0f
    } else {
        b >> 4
    }
}

/// Which neighbours had a visible light change in the region that can influence
/// them? Only those need to be re-serialized and re-sent.
///
/// For a neighbour in direction `(gx, gz)`, a cell at Manhattan distance `d`
/// from that neighbour can only affect it when its light exceeds `d`.
fn changed_neighbor_mask(base: &[u8], new: &[u8]) -> u16 {
    let base_sub = payload_subchunks(base);
    let new_sub = payload_subchunks(new);
    let y_max = (base_sub.max(new_sub) * 16).min(WH);
    let mut mask = 0u16;
    for gz in 0..3usize {
        for gx in 0..3usize {
            if gx == 1 && gz == 1 {
                continue;
            }
            let (x0, x1) = match gx {
                0 => (0, 15),
                1 => (0, 16),
                _ => (1, 16),
            };
            let (z0, z1) = match gz {
                0 => (0, 15),
                1 => (0, 16),
                _ => (1, 16),
            };
            'neighbor: for lz in z0..z1 {
                for lx in x0..x1 {
                    let dist = match gx {
                        0 => lx + 1,
                        2 => 16 - lx,
                        _ => 0,
                    } + match gz {
                        0 => lz + 1,
                        2 => 16 - lz,
                        _ => 0,
                    };
                    for y in 0..y_max {
                        let old_sky = payload_light(base, base_sub, false, lx, y, lz);
                        let new_sky = payload_light(new, new_sub, false, lx, y, lz);
                        if old_sky != new_sky && old_sky.max(new_sky) as usize > dist {
                            mask |= 1u16 << (gz * 3 + gx);
                            break 'neighbor;
                        }
                        let old_block = payload_light(base, base_sub, true, lx, y, lz);
                        let new_block = payload_light(new, new_sub, true, lx, y, lz);
                        if old_block != new_block && old_block.max(new_block) as usize > dist {
                            mask |= 1u16 << (gz * 3 + gx);
                            break 'neighbor;
                        }
                    }
                }
            }
        }
    }
    mask
}

/// Column store of one chunk in the 3x3 neighbourhood, with edits applied.
type ColumnSource<'a> = Option<Cow<'a, [(u8, u8)]>>;

/// Apply block edits to a chunk's column store, borrowing it when unchanged.
fn edited_columns<'a>(chunk: &'a GeneratedChunk, mods: &[(u16, u8, u8)]) -> Cow<'a, [(u8, u8)]> {
    if mods.is_empty() {
        return Cow::Borrowed(&chunk.blocks);
    }
    let mut columns = chunk.blocks.clone();
    for &(idx, id, meta) in mods {
        if let Some(slot) = columns.get_mut(idx as usize) {
            *slot = (id, meta & 0x0f);
        }
    }
    Cow::Owned(columns)
}

/// Build the network payload for one chunk.
///
/// Sky and block light are computed over the chunk plus a `LIGHT_MARGIN` ring
/// sampled from the 3x3 neighbourhood, so light crossing chunk borders is
/// exact instead of approximated from edge columns. Only the center chunk is
/// serialized.
///
/// When `base` is the previously cached payload, the returned mask reports
/// which neighbours must be rebuilt because their light can have changed.
pub fn build_chunk_payload_with_neighbors(
    cx: i32,
    cz: i32,
    chunk: &GeneratedChunk,
    mods: &[(u16, u8, u8)],
    neighbors: &[Option<LightNeighbor>; 9],
    base: Option<&[u8]>,
) -> (Arc<[u8]>, u16) {
    let _prof = crate::profiler::scope("world.chunk_data.build");
    let base_x = cx * CHUNK_SIZE;
    let base_z = cz * CHUNK_SIZE;

    let center_columns = edited_columns(chunk, mods);

    let mut max_y = 0i32;
    for col in 0..AREA {
        let column = &center_columns[col * WH..(col + 1) * WH];
        for y in (0..WORLD_HEIGHT).rev() {
            let id = column[y as usize].0;
            // Subchunk coverage must include liquids. The heightmap below
            // intentionally excludes water, but using that same rule here
            // truncates the upper ocean layers from the network payload.
            if id != BLOCK_AIR {
                if y > max_y {
                    max_y = y;
                }
                break;
            }
        }
    }

    static LIGHT_TABLE: OnceLock<LightTable> = OnceLock::new();
    let light_table = LIGHT_TABLE.get_or_init(LightTable::new);

    // Resolve the 3x3 neighbourhood into column stores. Missing chunks stay
    // `None` and their padding is treated as opaque void.
    let mut sources: [ColumnSource<'_>; 9] = std::array::from_fn(|_| None);
    sources[4] = Some(Cow::Borrowed(center_columns.as_ref()));
    for (gi, neighbor) in neighbors.iter().enumerate() {
        if gi == 4 {
            continue;
        }
        if let Some(n) = neighbor {
            sources[gi] = Some(edited_columns(&n.chunk, &n.mods));
        }
    }

    // Padded block id volume (local coordinates run from -LIGHT_MARGIN to
    // 15 + LIGHT_MARGIN relative to the center chunk) fused with the direct
    // sky-light pass, so each column is read only once.
    let mut ids = vec![PAD_VOID; PAD_VOLUME];
    let mut sky = vec![0u8; PAD_VOLUME];
    let mut block = vec![0u8; PAD_VOLUME];
    let mut block_seeds: Vec<usize> = Vec::new();
    // Highest cell whose direct sky level is not 15. Above it every cell (and
    // every neighbour) is fully lit, so no shadow boundary can exist there.
    let mut last_nonfull = 0usize;
    let mut max_block_seed = 0usize;
    for pz in 0..PAD {
        let oz = pz as i32 - LIGHT_MARGIN as i32;
        let gz = oz.div_euclid(16);
        let lz = oz.rem_euclid(16) as usize;
        for px in 0..PAD {
            let ox = px as i32 - LIGHT_MARGIN as i32;
            let gx = ox.div_euclid(16);
            let lx = ox.rem_euclid(16) as usize;
            let gi = ((gz + 1) * 3 + (gx + 1)) as usize;
            // Missing chunks leave their padding as opaque void (sky 0).
            let Some(blocks) = sources[gi].as_deref() else {
                continue;
            };
            let col = lz * 16 + lx;
            let column = &blocks[col * WH..(col + 1) * WH];
            let start = pad_index(px, 0, pz);
            let mut level = 15u8;
            for (y, &(id, _)) in column.iter().enumerate().rev() {
                let idx = start + y;
                ids[idx] = id;
                if id == BLOCK_AIR {
                    // Fast path: air neither attenuates nor emits.
                    sky[idx] = level;
                    continue;
                }
                if light_table.opaque(id) {
                    level = 0;
                } else {
                    level = level.saturating_sub(light_table.opacity(id));
                    sky[idx] = level;
                }
                if level != 15 && y > last_nonfull {
                    last_nonfull = y;
                }
                let emission = light_table.emission(id);
                if emission > 0 {
                    block[idx] = emission;
                    block_seeds.push(idx);
                    if y > max_block_seed {
                        max_block_seed = y;
                    }
                }
            }
        }
    }

    let sky_seed_list = sky_seeds(&sky, &ids, light_table, last_nonfull + 2);

    flood_light(&mut sky, &ids, &sky_seed_list, true, light_table);
    flood_light(&mut block, &ids, &block_seeds, false, light_table);

    // Neighbour terrain can shadow our open air above `max_y` (a tall wall next
    // door) or light it up (a torch). Every subchunk above the cut is implicit
    // "sky 15 / block 0", so extend the cut to cover any cell that differs.
    let mut subchunk_count = (((max_y / 16) + 1) as usize).clamp(1, MAX_SUBCHUNKS);
    if subchunk_count < MAX_SUBCHUNKS {
        // Nothing can differ from the implicit "sky 15 / block 0" above the
        // highest shadow boundary or block-light source plus its 15 reach.
        let scan_top = (max_y
            .max(last_nonfull as i32)
            .max(max_block_seed as i32)
            .saturating_add(15) as usize)
            .min(WH);
        let mut lit_max_y = max_y;
        for lz in 0..16usize {
            for lx in 0..16usize {
                for y in ((max_y + 1) as usize)..scan_top {
                    let vol = pad_index(lx + LIGHT_MARGIN, y, lz + LIGHT_MARGIN);
                    if sky[vol] != 15 || block[vol] != 0 {
                        lit_max_y = y as i32;
                    }
                }
            }
        }
        subchunk_count = (((lit_max_y / 16) + 1) as usize).clamp(1, MAX_SUBCHUNKS);
    }
    let mut out = Vec::with_capacity(1 + subchunk_count * 10241 + 770);
    out.push(subchunk_count as u8);

    for sub in 0..subchunk_count {
        let base_y = (sub as i32) * 16;
        let mut ids_out = [0u8; 4096];
        let mut data = [0u8; 2048];
        let mut sky_out = [0u8; 2048];
        let mut light = [0u8; 2048];
        for lz in 0..16i32 {
            for lx in 0..16i32 {
                let col = (lz * 16 + lx) as usize;
                let column = &center_columns[col * WH..(col + 1) * WH];
                for y in 0..16i32 {
                    let gy = base_y + y;
                    if gy >= WORLD_HEIGHT {
                        continue;
                    }
                    let vol = pad_index(
                        lx as usize + LIGHT_MARGIN,
                        gy as usize,
                        lz as usize + LIGHT_MARGIN,
                    );
                    let data_index = ((lx << 7) | (lz << 3) | (y >> 1)) as usize;
                    let s = sky[vol] & 0x0f;
                    let b = block[vol] & 0x0f;
                    if y & 1 == 0 {
                        sky_out[data_index] |= s;
                        light[data_index] |= b;
                    } else {
                        sky_out[data_index] |= s << 4;
                        light[data_index] |= b << 4;
                    }
                    let (id, meta) = column[gy as usize];
                    if id == BLOCK_AIR {
                        continue;
                    }
                    let index = ((lx << 8) | (lz << 4) | y) as usize;
                    ids_out[index] = id;
                    if y & 1 == 0 {
                        data[data_index] |= meta & 0x0f;
                    } else {
                        data[data_index] |= (meta & 0x0f) << 4;
                    }
                }
            }
        }
        out.push(0x00);
        out.extend_from_slice(&ids_out);
        out.extend_from_slice(&data);
        out.extend_from_slice(&sky_out);
        out.extend_from_slice(&light);
    }

    let mut heightmap = [0u16; 256];
    let height_scan = subchunk_count as i32 * 16;
    for lz in 0..16i32 {
        for lx in 0..16i32 {
            let col = (lz * 16 + lx) as usize;
            let column = &center_columns[col * WH..(col + 1) * WH];
            let mut height = 0u16;
            for y in (0..height_scan).rev() {
                let id = column[y as usize].0;
                if id != BLOCK_AIR && id != WATER {
                    height = (y + 1) as u16;
                    break;
                }
            }
            heightmap[((lz << 4) | lx) as usize] = height;
        }
    }
    for h in heightmap {
        out.extend_from_slice(&h.to_le_bytes());
    }
    out.extend_from_slice(&chunk.biomes);
    out.push(0);
    out.push(0);
    let _ = (base_x, base_z);
    let payload: Arc<[u8]> = out.into();
    let changed = match base {
        Some(base) => changed_neighbor_mask(base, &payload),
        None => 0,
    };
    (payload, changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worldgen::generator::{GeneratedChunk, MAX_GEN_HEIGHT};

    fn chunk_with(blocks: &[(usize, usize, usize, u8)]) -> GeneratedChunk {
        let h = MAX_GEN_HEIGHT as usize;
        let mut data = vec![(0u8, 0u8); 256 * h];
        for &(x, y, z, id) in blocks {
            data[(z * 16 + x) * h + y] = (id, 0);
        }
        GeneratedChunk {
            blocks: data,
            biomes: vec![1u8; 256],
            heights: vec![0i32; 256],
        }
    }

    fn neighbor(chunk: GeneratedChunk) -> Option<LightNeighbor> {
        Some(LightNeighbor {
            chunk: Arc::new(chunk),
            mods: Vec::new(),
        })
    }

    fn nibble(data: &[u8], offset: usize, lx: usize, y: usize, lz: usize) -> u8 {
        let idx = (lx << 7) | (lz << 3) | (y >> 1);
        let byte = data[offset + idx];
        if y & 1 == 0 {
            byte & 0x0f
        } else {
            byte >> 4
        }
    }

    #[test]
    fn payload_contains_sky_and_block_light() {
        // Stone floor at y=63 with a glowstone at y=70.
        let chunk = chunk_with(&[(0, 63, 0, 1), (5, 70, 5, 89)]);
        let payload = build_chunk_payload(0, 0, &chunk, &[]);
        let subchunks = payload[0] as usize;
        assert!(subchunks >= 5, "expected subchunk containing y=70");

        // Subchunk 4 covers y=64..=79.
        let sub = 1 + 4 * 10241;
        assert_eq!(payload[sub], 0);
        let sky = sub + 1 + 4096 + 2048;
        let block = sky + 2048;

        // Open sky above the terrain.
        assert_eq!(nibble(&payload, sky, 0, 15, 0), 15);
        // Opaque glowstone blocks sky light.
        assert_eq!(nibble(&payload, sky, 5, 6, 5), 0);
        // Glowstone emits block light, the air above receives 14.
        assert_eq!(nibble(&payload, block, 5, 6, 5), 15);
        assert_eq!(nibble(&payload, block, 5, 7, 5), 14);
        // Light does not reach the far corner of the chunk.
        assert_eq!(nibble(&payload, block, 15, 15, 15), 0);
    }

    #[test]
    fn sky_light_spreads_under_an_overhang() {
        // Stone roof at y=64 everywhere except one open column at (0, 0).
        let mut blocks = Vec::new();
        for x in 0..16 {
            for z in 0..16 {
                if x == 0 && z == 0 {
                    continue;
                }
                blocks.push((x, 64, z, 1));
            }
        }
        let chunk = chunk_with(&blocks);
        let payload = build_chunk_payload(0, 0, &chunk, &[]);
        assert!(payload[0] as usize >= 5);

        // Air under the roof lives in subchunk 3 (y=48..63).
        let sub = 1 + 3 * 10241;
        let sky = sub + 1 + 4096 + 2048;
        // Right next to the open column the roof shadow is only one step deep.
        assert!(
            nibble(&payload, sky, 1, 15, 0) >= 14,
            "air under the roof next to open sky is black: {}",
            nibble(&payload, sky, 1, 15, 0)
        );
        // Light decays with distance but must not snap to zero.
        let far = nibble(&payload, sky, 6, 15, 0);
        assert!(
            (8..=10).contains(&far),
            "unexpected sky light {far} six blocks under the roof"
        );
    }

    #[test]
    fn block_light_crosses_the_chunk_border() {
        // Glowstone in the +x neighbour, one block in from the shared border.
        let east = chunk_with(&[(1, 10, 8, 89)]);
        let mut neighbors: [Option<LightNeighbor>; 9] = std::array::from_fn(|_| None);
        neighbors[5] = neighbor(east);
        let center = chunk_with(&[]);
        let (payload, _) = build_chunk_payload_with_neighbors(0, 0, &center, &[], &neighbors, None);
        let sub = 1;
        let block = sub + 1 + 4096 + 2048 + 2048;
        // Glowstone (15) -> neighbour edge 14 -> our edge 13.
        assert_eq!(nibble(&payload, block, 15, 10, 8), 13);
        assert_eq!(nibble(&payload, block, 14, 10, 8), 12);
    }

    #[test]
    fn neighbour_light_extends_subchunk_coverage() {
        // Our chunk is empty (max_y = 0), but a glowstone high up in the
        // neighbour lights it, so a second subchunk must be serialized.
        let east = chunk_with(&[(1, 20, 8, 89)]);
        let mut neighbors: [Option<LightNeighbor>; 9] = std::array::from_fn(|_| None);
        neighbors[5] = neighbor(east);
        let center = chunk_with(&[]);
        let (payload, _) = build_chunk_payload_with_neighbors(0, 0, &center, &[], &neighbors, None);
        assert!(payload[0] >= 2, "subchunk with neighbour light is missing");
        let block = 1 + SUBCHUNK_STRIDE + 1 + 4096 + 2048 + 2048;
        assert_eq!(nibble(&payload, block, 15, 4, 8), 13);
    }

    #[test]
    fn sky_light_crosses_the_chunk_border() {
        // Both chunks are roofed at y=64; the neighbour has an opening at its
        // west edge, so sky light must spill into our eastern edge under it.
        let mut center_blocks = Vec::new();
        let mut east_blocks = Vec::new();
        for x in 0..16 {
            for z in 0..16 {
                center_blocks.push((x, 64, z, 1));
                if !(x == 0 && z == 8) {
                    east_blocks.push((x, 64, z, 1));
                }
            }
        }
        let mut neighbors: [Option<LightNeighbor>; 9] = std::array::from_fn(|_| None);
        neighbors[5] = neighbor(chunk_with(&east_blocks));
        let center = chunk_with(&center_blocks);
        let (payload, _) = build_chunk_payload_with_neighbors(0, 0, &center, &[], &neighbors, None);

        let sub = 1 + 3 * 10241;
        let sky = sub + 1 + 4096 + 2048;
        assert_eq!(
            nibble(&payload, sky, 15, 15, 8),
            14,
            "sky light from the neighbour's opening did not cross the border"
        );
    }

    #[test]
    fn changed_neighbor_mask_only_flags_reachable_light() {
        let base_chunk = chunk_with(&[]);
        let base = build_chunk_payload(0, 0, &base_chunk, &[]);
        // A torch at our west edge lights the -x neighbour, not the +x one.
        let edited = chunk_with(&[(0, 10, 8, 50)]);
        let (new, mask) = build_chunk_payload_with_neighbors(
            0,
            0,
            &edited,
            &[],
            &[None, None, None, None, None, None, None, None, None],
            Some(&base),
        );
        let west = 3; // gz=1, gx=0
        let east = 5; // gz=1, gx=2
        assert_ne!(mask & (1u16 << west), 0, "west neighbour should be relit");
        assert_eq!(mask & (1u16 << east), 0, "east neighbour is out of range");
        assert_eq!(payload_subchunks(&new), payload_subchunks(&base));
    }

    #[test]
    fn payload_keeps_ocean_water_through_sea_level() {
        let mut blocks = vec![(0u8, 0u8); 256 * MAX_GEN_HEIGHT as usize];
        let column = 0usize;
        let height = MAX_GEN_HEIGHT as usize;
        blocks[column * height + 30] = (1, 0);
        for y in 31..63 {
            blocks[column * height + y] = (9, 0);
        }
        let chunk = GeneratedChunk {
            blocks,
            biomes: vec![0; 256],
            heights: vec![31; 256],
        };

        let payload = build_chunk_payload(0, 0, &chunk, &[]);
        let subchunk_stride = 1 + 4096 + 2048 + 2048 + 2048;
        let sea_subchunk = 3;
        let sea_local_y = 14; // world y=62, the top water block at sea level 63
        let sea_block_offset = 1 + sea_subchunk * subchunk_stride + 1 + sea_local_y;

        assert_eq!(payload[0], 4, "four subchunks must cover y=0..63");
        assert_eq!(
            payload[sea_block_offset], 9,
            "sea-level water was truncated"
        );

        let heightmap_offset = 1 + payload[0] as usize * subchunk_stride;
        assert_eq!(
            u16::from_le_bytes([payload[heightmap_offset], payload[heightmap_offset + 1]]),
            31,
            "heightmap should remain the solid surface height, excluding water"
        );
    }
}
