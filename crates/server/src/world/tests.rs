use super::*;

#[test]
fn chunk_worker_budget_is_bounded_and_keeps_each_stage_running() {
    assert_eq!(chunk_worker_counts_for(4), (1, 1, 1));
    assert_eq!(chunk_worker_counts_for(12), (4, 2, 4));
    for available in 1..=64 {
        let (generation, population, chunk_data) = chunk_worker_counts_for(available);
        assert!(generation >= 1 && population >= 1 && chunk_data >= 1);
        assert!(generation + population + chunk_data <= 10);
    }
}

fn ensure_populated_sync(world: &mut super::World, cx: i32, cz: i32) {
    for _ in 0..800 {
        if world.ensure_populated(cx, cz) {
            return;
        }
        world.poll_chunk_generation();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("chunk ({cx}, {cz}) was not populated in time");
}

type BlockChange = ((i32, i32, i32), (u8, u8));

fn crafted_changes(writes: Vec<BlockChange>) -> PopulationChanges {
    let mut out = PopulationChanges {
        writes: Default::default(),
        touched: Default::default(),
        minecart_spawns: Default::default(),
        container_spawns: Default::default(),
    };
    for (k, v) in writes {
        out.touched.insert((k.0 >> 4, k.2 >> 4));
        out.writes.insert(
            k,
            crate::worldgen::chunk_manager::PopulationWrite {
                state: v,
                base_state: None,
            },
        );
    }
    out
}

#[test]
fn populated_chunk_data_is_not_empty() {
    let mut world = World::new(1);
    ensure_populated_sync(&mut world, 0, 0);
    let data = world.chunk_data(0, 0);
    assert!(!data.is_empty());
}

#[test]
fn snapshotting_for_save_never_populates_or_requeues_chunks() {
    let mut world = World::new(1);
    world.mark_save_dirty(0, 0);
    let _ = world.try_snapshot_chunk(0, 0, 1);
    assert!(!world.is_chunk_populated(0, 0));
    world.poll_chunk_generation();
    assert!(!world.is_chunk_populated(0, 0));
}

#[test]
fn nearest_dirty_chunks_prioritizes_player_proximity() {
    let mut world = World::new(1);
    world.mark_save_dirty(0, 0);
    world.mark_save_dirty(10, 10);
    world.mark_save_dirty(-5, 0);

    // Chunk (0, 0) is centred on (8, 8).
    assert_eq!(world.nearest_dirty_chunks(&[(8.0, 8.0)], 1), vec![(0, 0)]);
    let ordered = world.nearest_dirty_chunks(&[(8.0, 8.0)], 3);
    assert_eq!(ordered.len(), 3);
    assert_eq!(ordered[0], (0, 0));
}

#[test]
fn population_result_is_applied_atomically_across_chunk_borders() {
    let mut world = World::new(1);
    for dz in -1..=1 {
        for dx in -1..=1 {
            ensure_populated_sync(&mut world, dx, dz);
        }
    }
    let ticket = world.pipeline.begin_population(0, 0, false).unwrap();
    let changes = crafted_changes(vec![((0, 64, 0), (1, 0)), ((16, 64, 0), (2, 0))]);
    assert!(world.apply_population(&ticket, changes));
    assert_eq!(world.peek_block(0, 64, 0).0, 1);
    assert_eq!(world.peek_block(16, 64, 0).0, 2);
}

#[test]
fn population_can_revert_a_neighbour_spill_without_storing_an_edit() {
    let mut world = World::new(1);
    for dz in -2..=2 {
        for dx in -2..=2 {
            ensure_populated_sync(&mut world, dx, dz);
        }
    }
    let base = world.base_block(0, 64, 0);
    // Manually spill an edit as if a neighbour wrote it
    world.insert_modification((0, 64, 0), (5, 0));
    assert_eq!(world.peek_block(0, 64, 0).0, 5);

    // A population pass on center that writes base should revert the edit
    let t = world.pipeline.begin_population(0, 0, false).unwrap();
    let c = crafted_changes(vec![((0, 64, 0), base)]);
    let applied = world.apply_population(&t, c);
    world.pipeline.complete_population(t, applied);
    assert!(applied);
    assert_eq!(world.peek_block(0, 64, 0), base);
    assert!(world
        .modifications
        .get(&(0, 0))
        .is_none_or(|chunk| !chunk.contains_key(&(0, 64, 0))));
}

#[test]
fn population_modification_snapshot_uses_only_neighbour_chunk_index() {
    let mut world = World::new(1);
    world.insert_modification((1, 64, 1), (5, 0));
    world.insert_modification((16, 70, 0), (1, 0));
    for i in 0..10_000 {
        world.insert_modification((10_000 + i * 16, 64, 10_000), (2, 0));
    }

    let snapshot = world.snapshot_modifications_for_region(0, 0);
    assert_eq!(snapshot.len(), 2);
    assert_eq!(snapshot.get(&(1, 64, 1)), Some(&(5, 0)));
    assert_eq!(snapshot.get(&(16, 70, 0)), Some(&(1, 0)));

    world.insert_modification((1, 64, 1), (8, 0));
    assert_eq!(snapshot.get(&(1, 64, 1)), Some(&(5, 0)));
    assert_eq!(world.peek_block(1, 64, 1), (8, 0));
}

#[test]
fn stale_population_result_is_dropped_and_locks_are_released() {
    let mut world = World::new(1);
    for dz in -2..=2 {
        for dx in -2..=2 {
            ensure_populated_sync(&mut world, dx, dz);
        }
    }
    let ticket = world.pipeline.begin_population(0, 0, false).unwrap();
    // invalidate a chunk in the ticket
    world.pipeline.invalidate(0, 0);
    let changes = crafted_changes(vec![((0, 64, 0), (9, 0))]);
    let applied = world.apply_population(&ticket, changes);
    assert!(!applied);
    world.pipeline.complete_population(ticket, applied);
    // locks should be released so another pass can start
    let t2 = world.pipeline.begin_population(0, 0, false);
    assert!(t2.is_ok());
    if let Ok(t2) = t2 {
        world.pipeline.complete_population(t2, false);
    }
}

#[test]
fn population_runs_once_per_chunk() {
    let mut world = World::new(1);
    ensure_populated_sync(&mut world, 0, 0);
    assert!(world.is_chunk_populated(0, 0));
    // second ensure should be no-op
    assert!(world.ensure_populated(0, 0));
}

#[test]
fn stale_save_generation_does_not_overwrite_newer_dirty_state() {
    let mut world = World::new(1);
    world.mark_save_dirty(0, 0);
    // simulate older generation restore
    world.restore_save_dirty(0, 0, 1);
    // newer generation should remain if present
    let gen = world.save_dirty.get(&(0, 0)).copied().unwrap_or(0);
    assert!(gen >= 1);
}

#[test]
fn stored_bedrock_chunks_load_as_authoritative_base_without_diff_scan() {
    let dir = std::env::temp_dir().join(format!("pl-world-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    {
        let mut world = World::open(&dir, 1);
        world.wait_for_load();
        ensure_populated_sync(&mut world, 0, 0);
        world.set_block(0, 64, 0, 5, 0);
        world.flush_save(&[]);
        world.shutdown_storage();
    }
    {
        let mut world = World::open(&dir, 1);
        world.wait_for_load();
        assert_eq!(world.get_block(0, 64, 0).0, 5);
        world.shutdown_storage();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn block_edits_persist_across_world_reopen() {
    let dir = std::env::temp_dir().join(format!("pl-world2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    {
        let mut world = World::open(&dir, 2);
        world.wait_for_load();
        ensure_populated_sync(&mut world, 0, 0);
        world.set_block(1, 65, 1, 17, 0);
        world.flush_save(&[]);
        world.shutdown_storage();
    }
    {
        let mut world = World::open(&dir, 2);
        world.wait_for_load();
        assert_eq!(world.get_block(1, 65, 1).0, 17);
        world.shutdown_storage();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lazy_loading_keeps_lru_bounded_and_persists_edits() {
    let dir = std::env::temp_dir().join(format!("pl-world-lazy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    {
        let mut world = World::open_named(&dir, 2, "PureLegacy", 1, false, 64);
        world.wait_for_load();
        ensure_populated_sync(&mut world, 0, 0);
        world.set_block(1, 65, 1, 17, 0);
        world.flush_save(&[]);
        world.shutdown_storage();
    }
    {
        let mut world = World::open_named(&dir, 2, "PureLegacy", 1, false, 64);
        world.wait_for_load();
        assert_eq!(world.get_block(1, 65, 1).0, 17);
        // Flush any pending saves so eviction is not blocked by dirty chunks.
        for _ in 0..200 {
            world.flush_save(&[]);
            world.take_dirty_chunks();
            if world.save_dirty.is_empty() && world.save_inflight.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // Touch far more chunks than the cache can hold: the LRU must stay bounded.
        for cx in 0..40 {
            for cz in 0..40 {
                let _ = world.get_block(cx * 16 + 1, 65, cz * 16 + 1);
            }
        }
        let protected = world.save_dirty.len() + world.save_inflight.len();
        assert!(
            world.stored_loaded_len() <= 64 + protected,
            "LRU grew to {} (limit 64, protected {})",
            world.stored_loaded_len(),
            protected
        );
        world.shutdown_storage();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Manual join-cost benchmark; run with
/// `cargo test --release -p purelegacy-server bench_streaming_pipeline -- --ignored --nocapture`
#[test]
#[ignore]
fn bench_streaming_pipeline() {
    use std::time::{Duration, Instant};

    crate::profiler::set_enabled(true);
    crate::profiler::reset();
    let mut world = World::new(12345);
    let radius = 4i32;
    let started = Instant::now();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            loop {
                if world.ensure_populated_after_poll(dx, dz) {
                    break;
                }
                world.poll_chunk_workers();
                std::thread::yield_now();
            }
        }
    }
    let populated = started.elapsed();

    let started = Instant::now();
    loop {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if world.try_cached_chunk_data(dx, dz).is_none() {
                    world.prefetch_chunk_data(dx, dz);
                }
            }
        }
        world.poll_chunk_workers();
        let mut sent = 0;
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if world.try_cached_chunk_data(dx, dz).is_some() {
                    sent += 1;
                }
            }
        }
        if sent == (2 * radius + 1).pow(2) {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let payloads = started.elapsed();
    let chunks = (2 * radius + 1).pow(2);
    println!(
        "pipeline benchmark: {chunks} chunks, populate={populated:?}, payloads={payloads:?}, per_chunk_populate={:?}",
        populated / chunks as u32
    );
    for row in crate::profiler::snapshot_rows().iter().take(20) {
        println!(
            "  prof {}: count={} total={:.1}ms avg={:.3}ms max={:.3}ms",
            row.name, row.count, row.total_ms, row.avg_ms, row.max_ms
        );
    }

    crate::profiler::reset();
    let mut spawn_world = World::new(12345);
    let started = Instant::now();
    spawn_world.initial_world_chunk_load();
    println!("spawn prepare: {:?}", started.elapsed());
    for row in crate::profiler::snapshot_rows().iter().take(12) {
        println!(
            "  prof {}: count={} total={:.1}ms avg={:.3}ms max={:.3}ms",
            row.name, row.count, row.total_ms, row.avg_ms, row.max_ms
        );
    }
    crate::profiler::set_enabled(false);
    crate::profiler::reset();
}

#[test]
fn extreme_coordinates_are_safe() {
    let mut world = World::new(1);
    let _ = world.peek_block(i32::MAX, 64, i32::MIN);
    let _ = world.get_block(i32::MAX, 64, i32::MIN);
    let _ = world.set_block(i32::MAX, 64, i32::MIN, 1, 0);
    let _ = world.chunk_data(MAX_CHUNK_COORD + 100, -MAX_CHUNK_COORD - 100);
}
