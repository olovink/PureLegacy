//! Background base-chunk generation workers.
//!
//! Terrain generation is deterministic and CPU-heavy. Workers generate base
//! chunks off the game thread; the main thread polls completed results and
//! inserts them into the world cache before population/serialization.

use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;

use super::generator::{ChunkGenerator, GeneratedChunk};

type GenJob = (i32, i32);
type GenResult = (i32, i32, Arc<GeneratedChunk>);

const GEN_QUEUE_BOUND: usize = 512;

pub struct ChunkGenWorker {
    tx: Option<SyncSender<GenJob>>,
    rx: Receiver<GenResult>,
    handles: Vec<thread::JoinHandle<()>>,
}

impl ChunkGenWorker {
    pub fn new(generator: Arc<dyn ChunkGenerator>, workers: usize) -> Self {
        let workers = workers.max(1);
        let (job_tx, job_rx) = mpsc::sync_channel::<GenJob>(GEN_QUEUE_BOUND);
        let (res_tx, res_rx) = mpsc::sync_channel::<GenResult>(GEN_QUEUE_BOUND);
        let job_rx = Arc::new(Mutex::new(job_rx));

        let mut handles = Vec::with_capacity(workers);
        for idx in 0..workers {
            let job_rx = Arc::clone(&job_rx);
            let res_tx = res_tx.clone();
            let generator = Arc::clone(&generator);
            let name = format!("purelegacy-chunkgen-{idx}");
            let handle = thread::Builder::new()
                .name(name)
                .spawn(move || worker_loop(generator, job_rx, res_tx))
                .expect("spawn chunk generation worker");
            handles.push(handle);
        }
        drop(res_tx);

        Self {
            tx: Some(job_tx),
            rx: res_rx,
            handles,
        }
    }

    pub fn enqueue(&self, cx: i32, cz: i32) -> bool {
        let Some(tx) = &self.tx else {
            return false;
        };
        match tx.try_send((cx, cz)) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => false,
        }
    }

    pub fn drain_completed(&self, limit: usize) -> Vec<GenResult> {
        let mut out = Vec::with_capacity(limit.min(GEN_QUEUE_BOUND));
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

impl Drop for ChunkGenWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn worker_loop(
    generator: Arc<dyn ChunkGenerator>,
    job_rx: Arc<Mutex<Receiver<GenJob>>>,
    res_tx: SyncSender<GenResult>,
) {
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
        let (cx, cz) = job;
        let chunk = {
            let _prof = crate::profiler::scope("worldgen.generate_chunk");
            Arc::new(generator.generate_chunk(cx, cz))
        };
        if res_tx.send((cx, cz, chunk)).is_err() {
            return;
        }
    }
}
