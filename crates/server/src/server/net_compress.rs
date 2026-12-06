//! `net-compress` ordered + sync-drained batch-compression worker.
//!
//! Protocol-113 batch packets are **zlib** (`protocol::batch::encode`;
//! `network.compression-level`, `BATCH_THRESHOLD=256`); **not** zstd. This
//! worker removes that pure-zlib `net.batch_encode_bulk` work off the
//! `server.flush_outboxes` / `server.tick` thread.
//!
//! **Contract `net-compress` ordered + sync drained:**
//! - a single FIFO `net-compress` thread; jobs are processed in submission
//!   order and results are drained in that same order;
//! - `encode` is **sync-drained**: the caller blocks until this ordered job's
//!   `Vec<u8>` is produced (`recv`), then calls `rak.send` itself.
//! - **`rak.send` stays synchronous on the caller** (`RakNet::send(&mut self)`,
//!   not `Sync`); ordered **RakNet reliable-ordered** sequencing and
//!   **`critical` → `bulk`** ordering are preserved exactly as before.
//! - `net-compress` ordered does **not** reorder `rak.send`. No separate
//!   `net-send` thread (`rak.send &mut` + all `RakNet` ops share `&mut rak`).
//!
//! Async shrink-retry `send_bulk_prefix` (`div_ceil(2)` re-encode) is **not**
//! used here; `rak_full`/`!ok` → requeue on tick + `net.frames_requeued` +
//! `requeue`, `net.outbox_dropped`, `rak_full` (caller / `flush_outboxes`).
//! Backpressure is provided by ordered drained `recv` + caller requeue (never
//! unbounded growth beyond what `flush_outboxes` already bounds).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::thread;

use protocol::batch;

struct Job {
    packets: Vec<Arc<[u8]>>,
    resp: Sender<Vec<u8>>,
    seq: u64,
}

/// Ordered `net-compress` worker. Cheap to `clone` (shares the FIFO `Sender`).
pub struct NetCompress {
    tx: Sender<Job>,
    next_seq: Arc<AtomicU64>,
}

impl NetCompress {
    pub fn new() -> Self {
        let (tx, rx) = channel::<Job>();
        thread::Builder::new()
            .name("net-compress".into())
            .spawn(move || {
                // Single consumer + FIFO channel == ordered `net-compress`.
                while let Ok(job) = rx.recv() {
                    let _seq = job.seq;
                    let _prof = crate::profiler::scope("net.batch_encode_bulk");
                    // protocol 113 zlib; `network.compression-level`; not zstd.
                    let encoded = batch::encode(&job.packets);
                    crate::profiler::counter("net.compress_jobs", 1);
                    let _ = job.resp.send(encoded);
                }
            })
            .expect("spawn net-compress thread");
        Self {
            tx,
            next_seq: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Ordered submit + **sync drained**: block until ordered `encoded` ready.
    ///
    /// `packets` order is preserved inside the batch; caller `rak.send`s the
    /// returned ordered `encoded` synchronously. `rak_full`/`!ok` handled by
    /// caller requeue + `net.frames_requeued` (no shrink re-encode retry).
    pub fn encode(&self, packets: &[Arc<[u8]>]) -> Vec<u8> {
        if packets.is_empty() {
            return Vec::new();
        }
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let (resp_tx, resp_rx) = channel::<Vec<u8>>();
        let job = Job {
            packets: packets.to_vec(),
            resp: resp_tx,
            seq,
        };
        if self.tx.send(job).is_err() {
            // `net-compress` gone: safe synchronous fallback (still ordered
            // because caller is sync-drained on this thread).
            return batch::encode(packets);
        }
        match resp_rx.recv() {
            Ok(v) => v,
            Err(_) => batch::encode(packets),
        }
    }
}

impl Default for NetCompress {
    fn default() -> Self {
        Self::new()
    }
}
