pub mod biome;
pub mod block_access;
pub mod chunk_data_worker;
pub mod chunk_manager;
pub mod chunk_worker;
pub mod dimensions;
pub mod features;
pub mod flat;
pub mod generator;
pub mod genlayer;
pub mod java_random;
pub mod mapgen;
pub mod mineshaft;
pub mod noise112;
pub mod ocean_monument;
pub mod pop_worker;
pub mod populate;
pub mod populator;
pub mod primer;
pub mod scattered;
pub mod settings;
pub mod structures;
pub mod village;

pub use settings::ChunkGeneratorSettings;

/// Stop waiting for worker results during shutdown while still draining a
/// bounded result channel. Without the drain, workers can block in `send`
/// while the caller waits forever in `join`.
fn join_workers_draining<T>(
    results: &std::sync::mpsc::Receiver<T>,
    handles: &mut Vec<std::thread::JoinHandle<()>>,
) {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::Duration;

    while handles.iter().any(|handle| !handle.is_finished()) {
        match results.recv_timeout(Duration::from_millis(10)) {
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => std::thread::yield_now(),
        }
        while results.try_recv().is_ok() {}
    }

    for handle in handles.drain(..) {
        let _ = handle.join();
    }
    while results.try_recv().is_ok() {}
}

#[cfg(test)]
mod worker_shutdown_tests {
    use super::join_workers_draining;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn shutdown_drains_full_bounded_result_channel() {
        let (result_tx, result_rx) = mpsc::sync_channel(1);
        result_tx.send(99).unwrap();
        let worker = thread::spawn(move || {
            for value in 0..4 {
                result_tx.send(value).unwrap();
            }
        });
        let (done_tx, done_rx) = mpsc::channel();
        let shutdown = thread::spawn(move || {
            let mut workers = vec![worker];
            join_workers_draining(&result_rx, &mut workers);
            let _ = done_tx.send(());
        });

        done_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("shutdown must drain results before joining workers");
        shutdown.join().unwrap();
    }
}
