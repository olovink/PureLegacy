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
const VOLUME: usize = AREA * WH;
const CHUNK_DATA_QUEUE_BOUND: usize = 512;

#[inline]
fn volume_index(lx: usize, y: usize, lz: usize) -> usize {
    (lz * 16 + lx) * WH + y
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
        self.opaque[id as usize]
    }
}

#[inline]
fn relax_neighbor(
    nidx: usize,
    nid: u8,
    level: u8,
    light: &mut [u8],
    queue: &mut VecDeque<usize>,
    table: &LightTable,
) {
    if table.opaque(nid) {
        return;
    }
    let decay = table.opacity(nid).max(1);
    let next = level.saturating_sub(decay);
    if next > light[nidx] {
        light[nidx] = next;
        queue.push_back(nidx);
    }
}

/// Simple per-chunk flood fill: seeds are `(volume index, level)` pairs.
/// Light spreads through transparent blocks and decays with their opacity.
fn flood_light(light: &mut [u8], columns: &[(u8, u8)], seeds: &[(usize, u8)], table: &LightTable) {
    let mut queue = VecDeque::with_capacity(seeds.len().max(256));
    for &(idx, level) in seeds {
        let level = level.min(15);
        // Direct column light is already written into `light` before flooding,
        // so `level == light[idx]` must still seed the queue: otherwise the
        // flood fill never runs for sky light and everything below an overhang
        // (caves, under trees) stays black.
        if level > 1 && level >= light[idx] {
            light[idx] = level;
            queue.push_back(idx);
        }
    }
    while let Some(idx) = queue.pop_front() {
        let level = light[idx];
        if level <= 1 {
            continue;
        }
        let col = idx / WH;
        let y = idx % WH;
        let lx = col % 16;
        let lz = col / 16;
        if lx > 0 {
            relax_neighbor(
                volume_index(lx - 1, y, lz),
                columns[(lz * 16 + lx - 1) * WH + y].0,
                level,
                light,
                &mut queue,
                table,
            );
        }
        if lx < 15 {
            relax_neighbor(
                volume_index(lx + 1, y, lz),
                columns[(lz * 16 + lx + 1) * WH + y].0,
                level,
                light,
                &mut queue,
                table,
            );
        }
        if lz > 0 {
            relax_neighbor(
                volume_index(lx, y, lz - 1),
                columns[((lz - 1) * 16 + lx) * WH + y].0,
                level,
                light,
                &mut queue,
                table,
            );
        }
        if lz < 15 {
            relax_neighbor(
                volume_index(lx, y, lz + 1),
                columns[((lz + 1) * 16 + lx) * WH + y].0,
                level,
                light,
                &mut queue,
                table,
            );
        }
        if y > 0 {
            relax_neighbor(
                volume_index(lx, y - 1, lz),
                columns[col * WH + y - 1].0,
                level,
                light,
                &mut queue,
                table,
            );
        }
        if y + 1 < WH {
            relax_neighbor(
                volume_index(lx, y + 1, lz),
                columns[col * WH + y + 1].0,
                level,
                light,
                &mut queue,
                table,
            );
        }
    }
}

/// One serialized-chunk build request.
pub struct ChunkDataJob {
    pub cx: i32,
    pub cz: i32,
    pub ver: u64,
    pub chunk: Arc<GeneratedChunk>,
    pub mods: Vec<(u16, u8, u8)>,
    pub neighbors: [Option<Arc<GeneratedChunk>>; 4],
    pub neighbor_payloads: [Option<Arc<[u8]>>; 4],
}
pub type ChunkDataResult = (i32, i32, u64, Arc<[u8]>);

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
            neighbor_payloads,
        } = job;
        let nrefs: [Option<&GeneratedChunk>; 4] = [
            neighbors[0].as_deref(),
            neighbors[1].as_deref(),
            neighbors[2].as_deref(),
            neighbors[3].as_deref(),
        ];
        let nprefs: [Option<&[u8]>; 4] = [
            neighbor_payloads[0].as_deref(),
            neighbor_payloads[1].as_deref(),
            neighbor_payloads[2].as_deref(),
            neighbor_payloads[3].as_deref(),
        ];
        let data = build_chunk_payload_with_neighbors(cx, cz, &chunk, &mods, nrefs, nprefs);
        if res_tx.send((cx, cz, ver, data)).is_err() {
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
    build_chunk_payload_with_neighbors(
        cx,
        cz,
        chunk,
        mods,
        [None, None, None, None],
        [None, None, None, None],
    )
}

fn payload_nibble(
    payload: &[u8],
    subchunk_count: usize,
    is_block_light: bool,
    lx: usize,
    y: usize,
    lz: usize,
) -> u8 {
    let sub = y / 16;
    if sub >= subchunk_count {
        return if is_block_light { 0 } else { 15 };
    }
    let local_y = y % 16;
    let subchunk_stride = 1 + 4096 + 2048 + 2048 + 2048;
    let sub_base = 1 + sub * subchunk_stride;
    let sky = sub_base + 1 + 4096 + 2048;
    let block = sky + 2048;
    let offset = if is_block_light { block } else { sky };
    let idx = (lx << 7) | (lz << 3) | (local_y >> 1);
    let b = payload.get(offset + idx).copied().unwrap_or(0);
    if local_y & 1 == 0 {
        b & 0x0f
    } else {
        b >> 4
    }
}

pub fn build_chunk_payload_with_neighbors(
    cx: i32,
    cz: i32,
    chunk: &GeneratedChunk,
    mods: &[(u16, u8, u8)],
    neighbors: [Option<&GeneratedChunk>; 4], // -x, +x, -z, +z
    neighbor_payloads: [Option<&[u8]>; 4],
) -> Arc<[u8]> {
    let _prof = crate::profiler::scope("world.chunk_data.build");
    let base_x = cx * CHUNK_SIZE;
    let base_z = cz * CHUNK_SIZE;

    // Most chunks have no post-generation block edits. Borrow their AoS block
    // storage directly and allocate a modified copy only for edited chunks.
    let mut columns: Cow<'_, [(u8, u8)]> = if mods.is_empty() {
        Cow::Borrowed(&chunk.blocks)
    } else {
        Cow::Owned(chunk.blocks.clone())
    };
    if !mods.is_empty() {
        let columns = columns.to_mut();
        for &(idx, id, meta) in mods {
            let i = idx as usize;
            if i < columns.len() {
                columns[i] = (id, meta & 0x0f);
            }
        }
    }

    let mut max_y = 0i32;
    for col in 0..AREA {
        let column = &columns[col * WH..(col + 1) * WH];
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

    // Basic lighting pass: direct sky light decays through transparent
    // blocks, then a flood fill spreads it sideways/under overhangs. Block
    // light is seeded by emissive blocks (lava, glowstone, torches, ...).
    let mut sky_volume = [0u8; VOLUME];
    let mut block_volume = [0u8; VOLUME];
    let mut sky_seeds: Vec<(usize, u8)> = Vec::with_capacity(VOLUME / 8);
    let mut block_seeds: Vec<(usize, u8)> = Vec::new();
    static LIGHT_TABLE: OnceLock<LightTable> = OnceLock::new();
    let light_table = LIGHT_TABLE.get_or_init(LightTable::new);

    for lz in 0..16usize {
        for lx in 0..16usize {
            let col = lz * 16 + lx;
            let column = &columns[col * WH..(col + 1) * WH];
            let mut level = 15u8;
            for y in (0..WH).rev() {
                let id = column[y].0;
                let idx = volume_index(lx, y, lz);
                if light_table.opaque(id) {
                    level = 0;
                } else {
                    level = level.saturating_sub(light_table.opacity(id));
                    sky_volume[idx] = level;
                    if level > 1 {
                        sky_seeds.push((idx, level));
                    }
                }
                if id != BLOCK_AIR {
                    let emission = light_table.emission[id as usize];
                    if emission > 0 {
                        block_seeds.push((idx, emission));
                    }
                }
            }
        }
    }
    // Border seeding from neighbors: prefer real propagated light from a
    // neighbor payload (if already built), otherwise approximate from the
    // neighbor's edge column. This softens chunk-border shadows.
    let mut cross_sky: Vec<(usize, u8)> = Vec::new();
    let mut cross_block: Vec<(usize, u8)> = Vec::new();
    let mut push_cross = |idx: usize, sky: u8, block: u8| {
        if sky > 1 {
            cross_sky.push((idx, sky));
        }
        if block > 0 {
            cross_block.push((idx, block));
        }
    };
    let neighbor_edges: [(usize, i32, i32); 4] = [(0, -1, 0), (1, 1, 0), (2, 0, -1), (3, 0, 1)];
    for (ni, _dx, _dz) in neighbor_edges {
        let np = neighbor_payloads[ni];
        let nsub = np.and_then(|p| p.first().copied()).unwrap_or(0) as usize;
        let has_payload = np.is_some() && nsub > 0;
        let Some(nchunk) = neighbors[ni] else {
            continue;
        };
        match ni {
            0 => {
                // neighbor -x, its lx=15 touches our lx=0
                for lz in 0..16usize {
                    let ncol = &nchunk.blocks[(lz * 16 + 15) * WH..(lz * 16 + 15 + 1) * WH];
                    let mut level = 15u8;
                    for y in (0..WH).rev() {
                        let id = ncol[y].0;
                        if light_table.opaque(id) {
                            level = 0;
                        } else {
                            level = level.saturating_sub(light_table.opacity(id));
                        }
                        let emission = if id != BLOCK_AIR {
                            light_table.emission[id as usize]
                        } else {
                            0
                        };
                        let (sky_in, blk_in) = if has_payload {
                            let p = np.unwrap();
                            (
                                payload_nibble(p, nsub, false, 15, y, lz).saturating_sub(1),
                                payload_nibble(p, nsub, true, 15, y, lz).saturating_sub(1),
                            )
                        } else {
                            (
                                if level > 0 {
                                    level.saturating_sub(1)
                                } else {
                                    0
                                },
                                emission.saturating_sub(1),
                            )
                        };
                        push_cross(volume_index(0, y, lz), sky_in, blk_in);
                    }
                }
            }
            1 => {
                // neighbor +x, its lx=0 touches our lx=15
                for lz in 0..16usize {
                    let col = lz * 16;
                    let ncol = &nchunk.blocks[col * WH..(col + 1) * WH];
                    let mut level = 15u8;
                    for y in (0..WH).rev() {
                        let id = ncol[y].0;
                        if light_table.opaque(id) {
                            level = 0;
                        } else {
                            level = level.saturating_sub(light_table.opacity(id));
                        }
                        let emission = if id != BLOCK_AIR {
                            light_table.emission[id as usize]
                        } else {
                            0
                        };
                        let (sky_in, blk_in) = if has_payload {
                            let p = np.unwrap();
                            (
                                payload_nibble(p, nsub, false, 0, y, lz).saturating_sub(1),
                                payload_nibble(p, nsub, true, 0, y, lz).saturating_sub(1),
                            )
                        } else {
                            (
                                if level > 0 {
                                    level.saturating_sub(1)
                                } else {
                                    0
                                },
                                emission.saturating_sub(1),
                            )
                        };
                        push_cross(volume_index(15, y, lz), sky_in, blk_in);
                    }
                }
            }
            2 => {
                // neighbor -z, its lz=15 touches our lz=0
                for lx in 0..16usize {
                    let ncol = &nchunk.blocks[(15 * 16 + lx) * WH..(15 * 16 + lx + 1) * WH];
                    let mut level = 15u8;
                    for y in (0..WH).rev() {
                        let id = ncol[y].0;
                        if light_table.opaque(id) {
                            level = 0;
                        } else {
                            level = level.saturating_sub(light_table.opacity(id));
                        }
                        let emission = if id != BLOCK_AIR {
                            light_table.emission[id as usize]
                        } else {
                            0
                        };
                        let (sky_in, blk_in) = if has_payload {
                            let p = np.unwrap();
                            (
                                payload_nibble(p, nsub, false, lx, y, 15).saturating_sub(1),
                                payload_nibble(p, nsub, true, lx, y, 15).saturating_sub(1),
                            )
                        } else {
                            (
                                if level > 0 {
                                    level.saturating_sub(1)
                                } else {
                                    0
                                },
                                emission.saturating_sub(1),
                            )
                        };
                        push_cross(volume_index(lx, y, 0), sky_in, blk_in);
                    }
                }
            }
            3 => {
                // neighbor +z, its lz=0 touches our lz=15
                for lx in 0..16usize {
                    // Neighbour column at lz = 0.
                    let ncol = &nchunk.blocks[lx * WH..(lx + 1) * WH];
                    let mut level = 15u8;
                    for y in (0..WH).rev() {
                        let id = ncol[y].0;
                        if light_table.opaque(id) {
                            level = 0;
                        } else {
                            level = level.saturating_sub(light_table.opacity(id));
                        }
                        let emission = if id != BLOCK_AIR {
                            light_table.emission[id as usize]
                        } else {
                            0
                        };
                        let (sky_in, blk_in) = if has_payload {
                            let p = np.unwrap();
                            (
                                payload_nibble(p, nsub, false, lx, y, 0).saturating_sub(1),
                                payload_nibble(p, nsub, true, lx, y, 0).saturating_sub(1),
                            )
                        } else {
                            (
                                if level > 0 {
                                    level.saturating_sub(1)
                                } else {
                                    0
                                },
                                emission.saturating_sub(1),
                            )
                        };
                        push_cross(volume_index(lx, y, 15), sky_in, blk_in);
                    }
                }
            }
            _ => {}
        }
    }

    flood_light(&mut sky_volume, columns.as_ref(), &sky_seeds, light_table);
    if !cross_sky.is_empty() {
        flood_light(&mut sky_volume, columns.as_ref(), &cross_sky, light_table);
    }
    flood_light(
        &mut block_volume,
        columns.as_ref(),
        &block_seeds,
        light_table,
    );
    if !cross_block.is_empty() {
        flood_light(
            &mut block_volume,
            columns.as_ref(),
            &cross_block,
            light_table,
        );
    }

    let subchunk_count = (((max_y / 16) + 1) as usize).clamp(1, MAX_SUBCHUNKS);
    let mut out = Vec::with_capacity(1 + subchunk_count * 10241 + 770);
    out.push(subchunk_count as u8);

    for sub in 0..subchunk_count {
        let base_y = (sub as i32) * 16;
        let mut ids = [0u8; 4096];
        let mut data = [0u8; 2048];
        let mut sky = [0u8; 2048];
        let mut light = [0u8; 2048];
        for lz in 0..16i32 {
            for lx in 0..16i32 {
                let col = (lz * 16 + lx) as usize;
                let column = &columns[col * WH..(col + 1) * WH];
                for y in 0..16i32 {
                    let gy = base_y + y;
                    if gy >= WORLD_HEIGHT {
                        continue;
                    }
                    let vol = volume_index(lx as usize, gy as usize, lz as usize);
                    let data_index = ((lx << 7) | (lz << 3) | (y >> 1)) as usize;
                    let s = sky_volume[vol] & 0x0f;
                    let b = block_volume[vol] & 0x0f;
                    if y & 1 == 0 {
                        sky[data_index] |= s;
                        light[data_index] |= b;
                    } else {
                        sky[data_index] |= s << 4;
                        light[data_index] |= b << 4;
                    }
                    let (id, meta) = column[gy as usize];
                    if id == BLOCK_AIR {
                        continue;
                    }
                    let index = ((lx << 8) | (lz << 4) | y) as usize;
                    ids[index] = id;
                    if y & 1 == 0 {
                        data[data_index] |= meta & 0x0f;
                    } else {
                        data[data_index] |= (meta & 0x0f) << 4;
                    }
                }
            }
        }
        out.push(0x00);
        out.extend_from_slice(&ids);
        out.extend_from_slice(&data);
        out.extend_from_slice(&sky);
        out.extend_from_slice(&light);
    }

    let mut heightmap = [0u16; 256];
    let height_scan = subchunk_count as i32 * 16;
    for lz in 0..16i32 {
        for lx in 0..16i32 {
            let col = (lz * 16 + lx) as usize;
            let column = &columns[col * WH..(col + 1) * WH];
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
    out.into()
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
