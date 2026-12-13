//! Background population workers.
//!
//! Population is CPU-heavy but deterministic given the 3x3 base chunks and
//! the modification snapshot. Workers run population on isolated workspaces;
//! the main thread validates generation counters and applies results atomically.

use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::world::ModSnapshot;

use super::chunk_manager::{PopulationChanges, PopulationTicket, PopulationWorkspace};
use super::generator::GeneratedChunk;
use super::populate;
use super::settings::ChunkGeneratorSettings;

pub struct PopJob {
    pub ticket: PopulationTicket,
    pub cx: i32,
    pub cz: i32,
    pub seed: i64,
    pub chunks: [[Option<Arc<GeneratedChunk>>; 3]; 3],
    pub(crate) modifications: ModSnapshot,
    /// Active vanilla `ChunkGeneratorSettings`.
    pub settings: ChunkGeneratorSettings,
    /// `worldObj.getSeaLevel()`.
    pub sea_level: i32,
    /// `WorldInfo.isMapFeaturesEnabled()`.
    pub map_features_enabled: bool,
    /// Generator biome lookup for structure placement outside the 3x3 area.
    pub biome_source: std::sync::Arc<dyn super::generator::ChunkGenerator>,
}

pub struct PopResult {
    pub ticket: PopulationTicket,
    pub changes: PopulationChanges,
}

const POP_QUEUE_BOUND: usize = 128;

pub struct PopulationWorker {
    tx: Option<SyncSender<PopJob>>,
    rx: Receiver<PopResult>,
    handles: Vec<thread::JoinHandle<()>>,
}

impl PopulationWorker {
    pub fn new(workers: usize) -> Self {
        let workers = workers.max(1);
        let (job_tx, job_rx) = mpsc::sync_channel::<PopJob>(POP_QUEUE_BOUND);
        let (res_tx, res_rx) = mpsc::sync_channel::<PopResult>(POP_QUEUE_BOUND);
        let job_rx = Arc::new(Mutex::new(job_rx));
        let mut handles = Vec::with_capacity(workers);
        for idx in 0..workers {
            let job_rx = Arc::clone(&job_rx);
            let res_tx = res_tx.clone();
            let name = format!("purelegacy-pop-{idx}");
            let handle = thread::Builder::new()
                .name(name)
                .spawn(move || worker_loop(job_rx, res_tx))
                .expect("spawn population worker");
            handles.push(handle);
        }
        drop(res_tx);
        Self {
            tx: Some(job_tx),
            rx: res_rx,
            handles,
        }
    }

    /// Queue one population job. On failure only the ticket is returned: the
    /// job payload is dropped and the caller must release the pipeline locks.
    pub fn enqueue(&self, job: PopJob) -> Result<(), PopulationTicket> {
        let Some(tx) = &self.tx else {
            return Err(job.ticket);
        };
        match tx.try_send(job) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(job)) | Err(TrySendError::Disconnected(job)) => Err(job.ticket),
        }
    }

    pub fn drain_completed(&self, limit: usize) -> Vec<PopResult> {
        let mut out = Vec::with_capacity(limit.min(POP_QUEUE_BOUND));
        for _ in 0..limit {
            match self.rx.try_recv() {
                Ok(result) => out.push(result),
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

impl Drop for PopulationWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn worker_loop(job_rx: Arc<Mutex<Receiver<PopJob>>>, res_tx: SyncSender<PopResult>) {
    loop {
        let job = {
            let rx = match job_rx.lock() {
                Ok(rx) => rx,
                Err(_) => return,
            };
            match rx.recv() {
                Ok(job) => job,
                Err(_) => return,
            }
        };
        let changes = {
            let _prof = crate::profiler::scope("world.populate_chunk");
            let mut workspace =
                PopulationWorkspace::new(job.cx, job.cz, job.chunks, &job.modifications)
                    .with_sea_level(job.sea_level)
                    .with_biome_source(job.biome_source);
            populate::populate_chunk(
                &mut workspace,
                job.cx,
                job.cz,
                job.seed,
                job.map_features_enabled,
                &job.settings,
            );
            workspace.into_changes()
        };
        if res_tx
            .send(PopResult {
                ticket: job.ticket,
                changes,
            })
            .is_err()
        {
            return;
        }
    }
}
