//! Async `net-compress` worker: zlib batch compression off the tick thread.
//!
//! Protocol-113 batch packets are zlib streams (`protocol::batch::encode`).
//! Compressing chunk batches at high levels is CPU-heavy, so bulk
//! (`FULL_CHUNK_DATA`) batches are submitted to a single FIFO worker thread
//! and collected asynchronously:
//!
//! - `submit()` never blocks; the caller keeps the packets in flight until a
//!   [`CompressedBatch`] arrives via `try_recv()`.
//! - the worker is FIFO, so results come back in submission order and the
//!   caller can `rak.send` them in that order, preserving per-connection
//!   RakNet reliable-ordered sequencing.
//! - on `rak.send` failure the caller requeues the original packets, so
//!   nothing is lost.
//! - `inflight()` lets the caller bound memory (`MAX_COMPRESS_INFLIGHT`).

use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use protocol::batch;

/// One completed compression job.
pub struct CompressedBatch {
    pub addr: SocketAddr,
    pub packets: Vec<Arc<[u8]>>,
    pub encoded: Vec<u8>,
}

struct Job {
    addr: SocketAddr,
    packets: Vec<Arc<[u8]>>,
}

/// FIFO compression worker. Cheap to use from one owner (the game thread).
pub struct NetCompress {
    tx: Sender<Job>,
    results: Receiver<CompressedBatch>,
    inflight: Arc<AtomicUsize>,
}

impl NetCompress {
    pub fn new() -> Self {
        let (tx, rx) = channel::<Job>();
        let (res_tx, results) = channel::<CompressedBatch>();
        let inflight = Arc::new(AtomicUsize::new(0));
        let worker_inflight = Arc::clone(&inflight);
        thread::Builder::new()
            .name("net-compress".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    let _prof = crate::profiler::scope("net.batch_encode_bulk");
                    let encoded = batch::encode(&job.packets);
                    crate::profiler::counter("net.compress_jobs", 1);
                    worker_inflight.fetch_sub(1, Ordering::Relaxed);
                    if res_tx
                        .send(CompressedBatch {
                            addr: job.addr,
                            packets: job.packets,
                            encoded,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .expect("spawn net-compress thread");
        Self {
            tx,
            results,
            inflight,
        }
    }

    /// Queue a batch for compression. Returns `false` if the worker is gone
    /// and the caller must requeue `packets` itself.
    pub fn submit(&self, addr: SocketAddr, packets: Vec<Arc<[u8]>>) -> bool {
        if packets.is_empty() {
            return true;
        }
        if self.tx.send(Job { addr, packets }).is_err() {
            return false;
        }
        self.inflight.fetch_add(1, Ordering::Relaxed);
        true
    }

    /// Non-blocking drain of one completed batch (FIFO order).
    pub fn try_recv(&self) -> Option<CompressedBatch> {
        self.results.try_recv().ok()
    }

    /// Jobs queued or being compressed right now.
    pub fn inflight(&self) -> usize {
        self.inflight.load(Ordering::Relaxed)
    }
}

impl Default for NetCompress {
    fn default() -> Self {
        Self::new()
    }
}
