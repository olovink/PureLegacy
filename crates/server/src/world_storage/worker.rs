use super::*;

pub(super) enum SaveMsg {
    Batch(Vec<ChunkSnapshot>),
    SavePlayer {
        key: Vec<u8>,
        data: Vec<u8>,
    },
    LoadPlayer {
        key: Vec<u8>,
        resp: Sender<Option<Vec<u8>>>,
    },
    /// Lazy chunk load: read one chunk's records from the database.
    LoadChunk {
        cx: i32,
        cz: i32,
        subchunk_ys: Vec<i8>,
        has_data_2d: bool,
        resp: Sender<Option<RawBedrockChunk>>,
    },
    /// Request a durable flush; the worker replies with the actual result.
    Flush(Sender<bool>),
    Shutdown,
}

pub(super) fn take_batch(msg: SaveMsg) -> Vec<ChunkSnapshot> {
    match msg {
        SaveMsg::Batch(batch) => batch,
        SaveMsg::SavePlayer { .. }
        | SaveMsg::LoadPlayer { .. }
        | SaveMsg::LoadChunk { .. }
        | SaveMsg::Flush(_)
        | SaveMsg::Shutdown => Vec::new(),
    }
}

/// Read one chunk's persisted records (subchunks + 2D data) from the database.
pub(super) fn handle_chunk_load(
    db: &mut DB,
    cx: i32,
    cz: i32,
    subchunk_ys: &[i8],
    has_data_2d: bool,
    resp: Sender<Option<RawBedrockChunk>>,
) {
    let mut chunk = RawBedrockChunk {
        cx,
        cz,
        populated: true,
        subchunks: Vec::new(),
        data_2d: None,
    };
    for &y in subchunk_ys {
        if let Some(data) = db.get(&subchunk_key(cx, cz, y)) {
            if let Some(sub) = decode_subchunk(data, y) {
                chunk.subchunks.push(sub);
            }
        }
    }
    if has_data_2d {
        if let Some(data) = db.get(&key_with_tag(cx, cz, TAG_DATA_2D)) {
            if data.len() == DATA_2D_SIZE {
                chunk.data_2d = Some(data);
            }
        }
    }
    chunk.subchunks.sort_by_key(|s| s.sub_y);
    let _ = resp.send(Some(chunk));
}

/// Service control messages while the initial DB scan is running.
/// Returns true if shutdown was requested.
pub(super) fn pump_during_scan(
    db: &mut DB,
    rx: &Receiver<SaveMsg>,
    done_tx: &Sender<Vec<SaveResult>>,
    metrics: &StorageMetrics,
    pending: &mut Vec<ChunkSnapshot>,
) -> bool {
    loop {
        match rx.try_recv() {
            Ok(SaveMsg::Batch(batch)) => pending.extend(batch),
            Ok(SaveMsg::SavePlayer { key, data }) => {
                handle_player_save(db, key, data, metrics);
            }
            Ok(SaveMsg::LoadPlayer { key, resp }) => {
                let _ = resp.send(handle_player_load(db, key));
            }
            Ok(SaveMsg::LoadChunk {
                cx,
                cz,
                subchunk_ys,
                has_data_2d,
                resp,
            }) => handle_chunk_load(db, cx, cz, &subchunk_ys, has_data_2d, resp),
            Ok(SaveMsg::Flush(done)) => {
                // Nothing to flush from scan itself; pending batches (if any) can wait.
                flush_pending(db, pending, done_tx, metrics);
                let ok = flush_db(db, metrics, "during scan");
                let _ = done.send(ok);
            }
            Ok(SaveMsg::Shutdown) => return true,
            Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => return false,
        }
    }
}

/// Write-behind LevelDB worker. The game tick only enqueues snapshots.
pub struct StorageWorker {
    tx: SyncSender<SaveMsg>,
    done_rx: Receiver<Vec<SaveResult>>,
    metrics: Arc<StorageMetrics>,
    handle: Option<thread::JoinHandle<()>>,
    closed: bool,
}

impl StorageWorker {
    pub(super) fn spawn(mut db: DB, load_tx: Sender<LoadedWorldData>, preload: bool) -> Self {
        let (tx, rx) = mpsc::sync_channel::<SaveMsg>(SAVE_QUEUE_BATCHES);
        let (done_tx, done_rx) = mpsc::channel::<Vec<SaveResult>>();
        let metrics = Arc::new(StorageMetrics::default());
        let thread_metrics = Arc::clone(&metrics);

        let handle = thread::Builder::new()
            .name("world-storage".into())
            // Full-world startup scan can use deep storage decode stacks on large worlds.
            .stack_size(16 * 1024 * 1024)
            .spawn(move || {
                let load_started = Instant::now();
                let mut pending: Vec<ChunkSnapshot> = Vec::new();
                let (scan, shutdown_requested) = {
                    let _prof = crate::profiler::scope("world_storage.load_db");
                    load_db(&mut db, &rx, &done_tx, &thread_metrics, &mut pending, preload)
                };
                let scan_ms = load_started.elapsed().as_secs_f64() * 1000.0;
                crate::profiler::counter("world_storage.bedrock_chunks_scanned", scan.bedrock_chunks.len() as u64);
                crate::profiler::counter("world_storage.modifications_scanned", scan.modifications.len() as u64);
                crate::profiler::gauge("world_storage.last_load_db_ms", scan_ms);
                crate::profiler::gauge("world_storage.last_scan_chunks", scan.bedrock_chunks.len() as f64);
                info!(
                    "World DB scan: legacy_seed={:?} populated={} modifications={} bedrock_chunks={} in {:?}{}",
                    scan.legacy_seed,
                    scan.populated.len(),
                    scan.modifications.len(),
                    scan.bedrock_chunks.len(),
                    load_started.elapsed(),
                    if shutdown_requested { " (interrupted by shutdown)" } else { "" }
                );
                if !shutdown_requested {
                    let _ = load_tx.send(LoadedWorldData {
                        legacy_seed: scan.legacy_seed,
                        populated: scan.populated,
                        modifications: scan.modifications,
                        bedrock_chunks: scan.bedrock_chunks,
                        stored_index: scan.stored_index,
                        block_entities: scan.block_entities,
                        entity_records: scan.entity_records,
                    });
                    worker_loop(&mut db, rx, done_tx, &thread_metrics, pending);
                } else {
                    // Shutdown requested during scan: persist any queued writes then exit.
                    flush_pending(&mut db, &mut pending, &done_tx, &thread_metrics);
                }
                flush_db(&mut db, &thread_metrics, "after worker stop");
                info!("World storage worker stopped");
            })
            .expect("spawn world-storage thread");

        Self {
            tx,
            done_rx,
            metrics,
            handle: Some(handle),
            closed: false,
        }
    }

    pub fn metrics(&self) -> Arc<StorageMetrics> {
        Arc::clone(&self.metrics)
    }

    /// Queue a batch without blocking. On failure the batch is returned so the
    /// caller can keep the chunks dirty and retry next tick.
    pub fn try_save(&self, batch: Vec<ChunkSnapshot>) -> Result<(), Vec<ChunkSnapshot>> {
        if batch.is_empty() {
            return Ok(());
        }
        let count = batch.len() as u64;
        match self.tx.try_send(SaveMsg::Batch(batch)) {
            Ok(()) => {
                self.metrics.queued.fetch_add(count, Ordering::Relaxed);
                Ok(())
            }
            Err(TrySendError::Full(msg)) => {
                self.metrics.queue_full.fetch_add(1, Ordering::Relaxed);
                Err(take_batch(msg))
            }
            Err(TrySendError::Disconnected(msg)) => {
                warn!("World storage worker disconnected; keeping chunks dirty");
                Err(take_batch(msg))
            }
        }
    }

    /// Queue a batch, blocking until the worker has room (shutdown path only).
    pub fn save_blocking(&self, batch: Vec<ChunkSnapshot>) -> Result<(), Vec<ChunkSnapshot>> {
        if batch.is_empty() {
            return Ok(());
        }
        let count = batch.len() as u64;
        match self.tx.send(SaveMsg::Batch(batch)) {
            Ok(()) => {
                self.metrics.queued.fetch_add(count, Ordering::Relaxed);
                Ok(())
            }
            Err(e) => Err(take_batch(e.0)),
        }
    }

    pub fn poll_results(&self) -> Vec<SaveResult> {
        let mut out = Vec::new();
        while let Ok(mut batch) = self.done_rx.try_recv() {
            out.append(&mut batch);
        }
        out
    }

    pub fn flush(&self) -> bool {
        let (done_tx, done_rx) = mpsc::channel();
        if self.tx.send(SaveMsg::Flush(done_tx)).is_err() {
            warn!("Storage flush request could not be queued");
            return false;
        }
        match done_rx.recv_timeout(Duration::from_secs(10)) {
            Ok(ok) => ok,
            Err(e) => {
                warn!("Storage flush did not complete: {e}");
                false
            }
        }
    }

    /// Persist a container block entity. An empty payload removes it on the
    /// next world load (the scan skips empty values).
    pub fn save_block_entity(&self, pos: (i32, i32, i32), data: Vec<u8>) -> bool {
        let key = crate::world_storage::block_entity_key(pos);
        if self.tx.send(SaveMsg::SavePlayer { key, data }).is_err() {
            warn!("Storage worker unavailable, block entity not saved");
            return false;
        }
        true
    }

    /// Persist one chunk's entity record. An empty payload removes it.
    pub fn save_entity_record(&self, cx: i32, cz: i32, data: Vec<u8>) -> bool {
        let key = crate::world_storage::entity_key(cx, cz);
        if self.tx.send(SaveMsg::SavePlayer { key, data }).is_err() {
            warn!("Storage worker unavailable, entity record not saved");
            return false;
        }
        true
    }

    /// Queue a player record write.
    ///
    /// `true` means the write was queued, not that it is durable; actual
    /// LevelDB failures are logged and counted in
    /// [`StorageMetrics::direct_write_failed`].
    pub fn save_player(&self, key: Vec<u8>, data: Vec<u8>) -> bool {
        let key_len = key.len();
        if self.tx.send(SaveMsg::SavePlayer { key, data }).is_err() {
            warn!("Player save could not be queued (key len {})", key_len);
            return false;
        }
        true
    }

    pub fn load_player(&self, key: Vec<u8>) -> Option<Vec<u8>> {
        let (resp_tx, resp_rx) = mpsc::channel();
        if self
            .tx
            .send(SaveMsg::LoadPlayer { key, resp: resp_tx })
            .is_err()
        {
            return None;
        }
        resp_rx.recv_timeout(Duration::from_secs(5)).ok().flatten()
    }

    /// Queue a lazy chunk read without blocking; the caller polls the returned
    /// receiver. This keeps LevelDB I/O off the game tick.
    pub fn request_chunk(
        &self,
        cx: i32,
        cz: i32,
        subchunk_ys: &[i8],
        has_data_2d: bool,
    ) -> Option<Receiver<Option<RawBedrockChunk>>> {
        let (resp_tx, resp_rx) = mpsc::channel();
        if self
            .tx
            .send(SaveMsg::LoadChunk {
                cx,
                cz,
                subchunk_ys: subchunk_ys.to_vec(),
                has_data_2d,
                resp: resp_tx,
            })
            .is_err()
        {
            return None;
        }
        Some(resp_rx)
    }

    /// Read one chunk's persisted records on the storage thread (blocking
    /// fallback for gameplay access paths that need a value synchronously).
    pub fn load_chunk(
        &self,
        cx: i32,
        cz: i32,
        subchunk_ys: &[i8],
        has_data_2d: bool,
    ) -> Option<RawBedrockChunk> {
        let resp_rx = self.request_chunk(cx, cz, subchunk_ys, has_data_2d)?;
        resp_rx.recv_timeout(Duration::from_secs(2)).ok().flatten()
    }

    /// Stop the worker and wait for it to finish. Returns `false` if the
    /// shutdown message could not be queued or the worker thread panicked, in
    /// which case recent writes may not be durable.
    pub fn shutdown(&mut self) -> bool {
        if self.closed {
            return true;
        }
        self.closed = true;
        let queued = match self.tx.send(SaveMsg::Shutdown) {
            Ok(()) => true,
            Err(e) => {
                warn!("Storage shutdown could not be queued: {e}");
                false
            }
        };
        let joined = match self.handle.take() {
            Some(handle) => match handle.join() {
                Ok(()) => true,
                Err(_) => {
                    warn!("World storage worker thread panicked during shutdown");
                    false
                }
            },
            None => true,
        };
        queued && joined
    }
}

impl Drop for StorageWorker {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

/// Flush LevelDB and account for failures instead of only logging them.
pub(super) fn flush_db(db: &mut DB, metrics: &StorageMetrics, context: &str) -> bool {
    match db.flush() {
        Ok(()) => true,
        Err(e) => {
            metrics.flush_failed.fetch_add(1, Ordering::Relaxed);
            warn!("LevelDB flush failed {context}: {e:?}");
            false
        }
    }
}

pub(super) fn handle_player_save(
    db: &mut DB,
    key: Vec<u8>,
    data: Vec<u8>,
    metrics: &StorageMetrics,
) -> bool {
    let mut wb = WriteBatch::default();
    wb.put(&key, &data);
    match db.write(wb, false) {
        Ok(()) => true,
        Err(e) => {
            metrics.direct_write_failed.fetch_add(1, Ordering::Relaxed);
            warn!("Player save failed for key len {}: {e:?}", key.len());
            false
        }
    }
}

pub(super) fn handle_player_load(db: &mut DB, key: Vec<u8>) -> Option<Vec<u8>> {
    db.get(&key)
}

pub(super) fn worker_loop(
    db: &mut DB,
    rx: Receiver<SaveMsg>,
    done_tx: Sender<Vec<SaveResult>>,
    metrics: &StorageMetrics,
    mut pending: Vec<ChunkSnapshot>,
) {
    loop {
        let msg = match rx.recv() {
            Ok(msg) => msg,
            Err(_) => {
                flush_pending(db, &mut pending, &done_tx, metrics);
                return;
            }
        };

        match msg {
            SaveMsg::Shutdown => {
                flush_pending(db, &mut pending, &done_tx, metrics);
                flush_db(db, metrics, "during shutdown");
                return;
            }
            SaveMsg::Flush(done) => {
                flush_pending(db, &mut pending, &done_tx, metrics);
                let ok = flush_db(db, metrics, "on flush request");
                let _ = done.send(ok);
            }
            SaveMsg::SavePlayer { key, data } => {
                handle_player_save(db, key, data, metrics);
            }
            SaveMsg::LoadPlayer { key, resp } => {
                let _ = resp.send(handle_player_load(db, key));
            }
            SaveMsg::LoadChunk {
                cx,
                cz,
                subchunk_ys,
                has_data_2d,
                resp,
            } => handle_chunk_load(db, cx, cz, &subchunk_ys, has_data_2d, resp),
            SaveMsg::Batch(batch) => {
                pending.extend(batch);
                // Coalesce whatever is already queued, up to one write batch.
                loop {
                    if pending.len() >= MAX_SAVE_BATCH {
                        flush_pending(db, &mut pending, &done_tx, metrics);
                    }
                    match rx.try_recv() {
                        Ok(SaveMsg::Batch(batch)) => pending.extend(batch),
                        Ok(SaveMsg::SavePlayer { key, data }) => {
                            handle_player_save(db, key, data, metrics);
                        }
                        Ok(SaveMsg::LoadPlayer { key, resp }) => {
                            let _ = resp.send(handle_player_load(db, key));
                        }
                        Ok(SaveMsg::LoadChunk {
                            cx,
                            cz,
                            subchunk_ys,
                            has_data_2d,
                            resp,
                        }) => handle_chunk_load(db, cx, cz, &subchunk_ys, has_data_2d, resp),
                        Ok(SaveMsg::Flush(done)) => {
                            flush_pending(db, &mut pending, &done_tx, metrics);
                            let ok = flush_db(db, metrics, "on flush request");
                            let _ = done.send(ok);
                        }
                        Ok(SaveMsg::Shutdown) => {
                            flush_pending(db, &mut pending, &done_tx, metrics);
                            flush_db(db, metrics, "during shutdown");
                            return;
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            flush_pending(db, &mut pending, &done_tx, metrics);
                            return;
                        }
                    }
                }
                flush_pending(db, &mut pending, &done_tx, metrics);
            }
        }
    }
}

pub(super) fn flush_pending(
    db: &mut DB,
    pending: &mut Vec<ChunkSnapshot>,
    done_tx: &Sender<Vec<SaveResult>>,
    metrics: &StorageMetrics,
) {
    if pending.is_empty() {
        return;
    }
    let chunks = std::mem::take(pending);
    let started = Instant::now();
    let mut batch = WriteBatch::default();
    let mut results = Vec::with_capacity(chunks.len());
    let mut bytes = 0u64;

    let _prof_encode = crate::profiler::scope("storage.encode_chunk_batch");
    for snap in &chunks {
        match encode_chunk(db, snap, &mut batch) {
            Ok(n) => {
                bytes += n;
                results.push(SaveResult {
                    cx: snap.cx,
                    cz: snap.cz,
                    generation: snap.generation,
                    ok: true,
                });
            }
            Err(e) => {
                warn!(cx = snap.cx, cz = snap.cz, error = %e, "Chunk encode failed");
                results.push(SaveResult {
                    cx: snap.cx,
                    cz: snap.cz,
                    generation: snap.generation,
                    ok: false,
                });
            }
        }
    }

    drop(_prof_encode);
    let write_ok = {
        let _prof = crate::profiler::scope("storage.db_write");
        match db.write(batch, false) {
            Ok(()) => true,
            Err(e) => {
                warn!("LevelDB batch write failed: {e:?}");
                false
            }
        }
    };
    if !write_ok {
        for result in &mut results {
            result.ok = false;
        }
    }

    let written = results.iter().filter(|r| r.ok).count() as u64;
    let failed = results.len() as u64 - written;
    metrics.batches.fetch_add(1, Ordering::Relaxed);
    metrics.written.fetch_add(written, Ordering::Relaxed);
    metrics.failed.fetch_add(failed, Ordering::Relaxed);
    metrics.bytes.fetch_add(bytes, Ordering::Relaxed);
    metrics
        .last_batch_us
        .store(started.elapsed().as_micros() as u64, Ordering::Relaxed);

    let _ = done_tx.send(results);
}
