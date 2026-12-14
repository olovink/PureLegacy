use super::{
    encode_chunk, encode_level_dat, find_nbt_long, parse_chunk_payload, read_level_dat_seed,
    write_level_dat, ZlibRawCompressor,
};
use super::{ChunkSnapshot, DATA_2D_SIZE, SUBCHUNK_CLASSIC_VERSION};
use rusty_leveldb::compressor::Compressor;

use super::*;

#[test]
pub(super) fn bedrock_keys_have_expected_layout() {
    let key = key_with_tag(-2, 5, TAG_DATA_2D);
    assert_eq!(key.len(), 9);
    assert_eq!(&key[0..4], &(-2i32).to_le_bytes());
    assert_eq!(&key[4..8], &5i32.to_le_bytes());
    assert_eq!(key[8], TAG_DATA_2D);

    let key = subchunk_key(7, -9, -3);
    assert_eq!(key.len(), 10);
    assert_eq!(&key[0..8], &chunk_index(7, -9));
    assert_eq!(key[8], TAG_SUBCHUNK);
    assert_eq!(key[9], (-3i8) as u8);
}

#[test]
pub(super) fn legacy_key_round_trips() {
    let key = legacy_chunk_key(-123, 456);
    assert_eq!(parse_legacy_chunk_key(&key), Some((-123, 456)));
    assert_eq!(parse_legacy_chunk_key(b"meta:seed"), None);
}

#[test]
pub(super) fn block_entities_roundtrip_through_the_database() {
    use protocol::types::Item;

    let dir = std::env::temp_dir().join(format!(
        "purelegacy-be-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let db_path = dir.join("db");
    std::fs::create_dir_all(&db_path).unwrap();
    let mut db = DB::open(&db_path, Options::default()).unwrap();

    let pos = (12, 64, -7);
    let items = vec![Item::new(5, 1, 3), Item::new(263, 0, 7)];
    let encoded = encode_container_items(&items);
    let entity_chunk = (-3, 9);
    let entities = vec![(
        ENTITY_KIND_MINECART_CHEST,
        1.5f32,
        64.5,
        -3.5,
        vec![Item::new(66, 0, 2)],
    )];
    let encoded_entities = encode_entities(&entities);
    let mut batch = WriteBatch::default();
    batch.put(&block_entity_key(pos), &encoded);
    batch.put(
        &entity_key(entity_chunk.0, entity_chunk.1),
        &encoded_entities,
    );
    // An empty payload means "removed" and must not be loaded.
    batch.put(&block_entity_key((0, 0, 0)), &[]);
    batch.put(&entity_key(0, 0), &[]);
    db.write(batch, false).unwrap();
    db.flush().unwrap();
    drop(db);

    let opened = open_world(&dir, 1).expect("open world");
    let loaded = opened.load_rx.recv().expect("load data");
    assert_eq!(loaded.block_entities.get(&pos), Some(&encoded));
    assert!(!loaded.block_entities.contains_key(&(0, 0, 0)));
    let decoded = decode_container_items(loaded.block_entities.get(&pos).unwrap()).unwrap();
    assert_eq!(decoded, items);

    assert_eq!(
        loaded.entity_records.get(&entity_chunk),
        Some(&encoded_entities)
    );
    assert!(!loaded.entity_records.contains_key(&(0, 0)));
    assert_eq!(
        decode_entities(loaded.entity_records.get(&entity_chunk).unwrap()).unwrap(),
        entities
    );

    drop(opened);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
pub(super) fn legacy_record_round_trips_and_rejects_garbage() {
    let bytes = {
        let mut out = vec![1, 1];
        out.extend_from_slice(&2u32.to_le_bytes());
        for &(y, lx, lz, id, meta) in &[(64i32, 3u8, 4u8, 1u8, 5u8), (70, 15, 0, 9, 2)] {
            out.extend_from_slice(&(y as i16).to_le_bytes());
            out.push(lx);
            out.push(lz);
            out.push(id);
            out.push(meta);
        }
        out
    };
    let record = ChunkRecord::decode(&bytes).expect("record decodes");
    assert!(record.populated);
    assert_eq!(record.modifications.len(), 2);
    assert_eq!(record.modifications[1], (70, 15, 0, 9, 2));

    assert!(ChunkRecord::decode(&[1, 0, 255, 255, 255, 255]).is_none());
    assert!(ChunkRecord::decode(&[2, 0, 0, 0, 0, 0]).is_none());
}

pub(super) fn fake_chunk_payload(count: usize) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.push(count as u8);
    for sub in 0..count {
        payload.push(SUBCHUNK_CLASSIC_VERSION);
        let mut ids = vec![0u8; 4096];
        let mut meta = vec![0u8; 2048];
        ids[0] = 1 + sub as u8;
        meta[0] = 0x0f;
        payload.extend_from_slice(&ids);
        payload.extend_from_slice(&meta);
        payload.extend_from_slice(&vec![0xffu8; 2048]);
        payload.extend_from_slice(&vec![0u8; 2048]);
    }
    payload.extend_from_slice(&[7u8; 512]);
    payload.extend_from_slice(&[9u8; 256]);
    payload.extend_from_slice(&[0, 0]);
    payload
}

#[test]
pub(super) fn chunk_payload_splits_into_subchunks_and_data2d() {
    let payload = fake_chunk_payload(3);
    let parsed = parse_chunk_payload(&payload).expect("payload parses");
    assert_eq!(parsed.subchunks.len(), 3);
    assert_eq!(parsed.subchunks[2][0], SUBCHUNK_CLASSIC_VERSION);
    assert_eq!(parsed.subchunks[2][1], 3);
    assert_eq!(parsed.data_2d.len(), DATA_2D_SIZE);
    assert_eq!(parsed.data_2d[0], 7);
    assert_eq!(parsed.data_2d[512], 9);

    assert!(parse_chunk_payload(&payload[..payload.len() - 1]).is_none());
}

pub(super) fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for entry in std::fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let to = dst.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &to);
        } else {
            std::fs::copy(entry.path(), &to).unwrap();
        }
    }
}

/// Terrain-like network payload so compression numbers are representative.
fn realistic_chunk_payload(count: usize, seed: u8) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.push(count as u8);
    for sub in 0..count {
        payload.push(SUBCHUNK_CLASSIC_VERSION);
        let mut ids = vec![0u8; 4096];
        let mut meta = vec![0u8; 2048];
        let base = sub * 16;
        for y in 0..16usize {
            let world_y = base + y;
            for i in 0..256usize {
                let surface = 60 + i % 6;
                ids[(i << 4) | y] = if world_y < surface {
                    if world_y + 4 > surface {
                        3 // dirt
                    } else {
                        1 // stone
                    }
                } else if world_y < 63 {
                    9 // water
                } else {
                    0
                };
            }
        }
        for k in 0..96 {
            ids[(seed as usize * 977 + sub * 131 + k * 37) % 4096] = 16; // coal-ish
        }
        for (k, m) in meta.iter_mut().enumerate() {
            *m = ((k * 7 + seed as usize) % 16) as u8;
        }
        payload.extend_from_slice(&ids);
        payload.extend_from_slice(&meta);
        payload.extend_from_slice(&vec![0xffu8; 2048]);
        payload.extend_from_slice(&vec![0u8; 2048]);
    }
    payload.extend_from_slice(&[7u8; 512]);
    payload.extend_from_slice(&[9u8; 256]);
    payload.extend_from_slice(&[0, 0]);
    payload
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size(&p);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

fn bench_save_into(label: &str, options: Options, payload: &Arc<[u8]>, chunks: i32) {
    let dir = std::env::temp_dir().join(format!(
        "purelegacy-save-{}-{}-{}",
        label,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let db_path = dir.join("db");
    std::fs::create_dir_all(&db_path).unwrap();
    let mut db = DB::open(&db_path, options).unwrap();

    let mut write_times = Vec::new();
    let started = Instant::now();
    for start in (0..chunks).step_by(MAX_SAVE_BATCH) {
        let mut batch = WriteBatch::default();
        for i in start..(start + MAX_SAVE_BATCH as i32).min(chunks) {
            let snap = ChunkSnapshot {
                cx: i % 50,
                cz: i / 50,
                populated: true,
                generation: 0,
                data: Arc::clone(payload),
                changed_subchunks: None,
            };
            encode_chunk(&mut db, &snap, &mut batch).unwrap();
        }
        let t = Instant::now();
        db.write(batch, false).unwrap();
        write_times.push(t.elapsed());
    }
    db.flush().unwrap();
    let total = started.elapsed();
    drop(db);

    // Reopen with the production options: old uncompressed blocks must still
    // read back (each block records its own compression id).
    let mut db = DB::open(&db_path, storage_options()).unwrap();
    let parsed = parse_chunk_payload(payload).unwrap();
    let stored = db.get(&subchunk_key(0, 0, 0)).expect("subchunk 0 stored");
    assert_eq!(
        stored.as_slice(),
        &parsed.subchunks[0][..DISK_SUBCHUNK_SIZE]
    );
    let size = dir_size(&dir);
    drop(db);

    write_times.sort_unstable();
    let p = |q: f64| write_times[((write_times.len() - 1) as f64 * q) as usize];
    eprintln!(
        "[{label}] {chunks} chunks in {total:?}: db.write p50={:?} p95={:?} max={:?}, db={} kiB",
        p(0.5),
        p(0.95),
        p(1.0),
        size / 1024
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "manual storage write benchmark"]
pub(super) fn bench_chunk_saves() {
    let payload: Arc<[u8]> = Arc::from(realistic_chunk_payload(8, 3));
    // Pre-tuning configuration, kept for comparison.
    let mut compressors = rusty_leveldb::CompressorList::new();
    compressors.set(rusty_leveldb::compressor::NoneCompressor);
    compressors.set(rusty_leveldb::compressor::SnappyCompressor);
    compressors.set(ZlibRawCompressor);
    let baseline = Options {
        create_if_missing: true,
        compressor: 0,
        compressor_list: Rc::new(compressors),
        ..Options::default()
    };
    const CHUNKS: i32 = 2000;
    bench_save_into("baseline", baseline, &payload, CHUNKS);
    bench_save_into("tuned", storage_options(), &payload, CHUNKS);
}

#[test]
#[ignore = "synthetic legacy startup benchmark"]
pub(super) fn bench_legacy_load() {
    let dir = std::env::temp_dir().join(format!(
        "purelegacy-bench-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let db_path = dir.join("db");
    std::fs::create_dir_all(&db_path).unwrap();
    let mut db = DB::open(&db_path, Options::default()).unwrap();

    const CHUNKS: usize = 400;
    const PER_CHUNK: usize = 5_000; // 2,000,000 sparse edits in total.
    let mut batch = WriteBatch::default();
    for i in 0..CHUNKS {
        let cx = (i % 40) as i32;
        let cz = (i / 40) as i32;
        let mut value = vec![1u8, 1];
        value.extend_from_slice(&(PER_CHUNK as u32).to_le_bytes());
        for j in 0..PER_CHUNK {
            // Unique (lx, lz, y) per j within 5000 < 16*16*128.
            let y = ((j / 256) % 128) as i16;
            let lx = (j % 16) as u8;
            let lz = ((j / 16) % 16) as u8;
            value.extend_from_slice(&y.to_le_bytes());
            value.push(lx);
            value.push(lz);
            value.push(1);
            value.push(0);
        }
        batch.put(&legacy_chunk_key(cx, cz), &value);
    }
    db.write(batch, false).unwrap();
    db.flush().unwrap();
    drop(db);

    let started = Instant::now();
    let mut opened = open_world(&dir, 1).expect("open synthetic world");
    let loaded = opened.load_rx.recv().expect("load data");
    let elapsed = started.elapsed();
    eprintln!(
        "loaded {} modifications from {} legacy chunks in {:?}",
        loaded.modifications.len(),
        CHUNKS,
        elapsed
    );
    assert_eq!(loaded.modifications.len(), CHUNKS * PER_CHUNK);
    opened.worker.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "manual check against the local world/db"]
pub(super) fn inspect_local_legacy_world() {
    let src = ["world/db", "../../world/db"]
        .iter()
        .map(Path::new)
        .find(|p| p.is_dir());
    let _ = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .try_init();
    let Some(src) = src else {
        return;
    };
    let started = std::time::Instant::now();
    let dir = std::env::temp_dir().join(format!(
        "purelegacy-legacycheck-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    copy_dir(src, &dir.join("db"));
    eprintln!("copy took {:?}", started.elapsed());
    let opened = open_world(&dir, 1).expect("legacy world opens");
    let seed = opened.seed;
    let loaded = opened.load_rx.recv().expect("load data");
    eprintln!(
        "legacy world: seed={} populated={} modifications={} bedrock_chunks={}",
        seed,
        loaded.populated.len(),
        loaded.modifications.len(),
        loaded.bedrock_chunks.len()
    );
    let mut worker = opened.worker;
    worker.shutdown();
    assert_eq!(read_level_dat_seed(&dir), Some(seed));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
pub(super) fn encoded_chunk_writes_bedrock_records_and_drops_stale_keys() {
    let dir = std::env::temp_dir().join(format!(
        "purelegacy-bedrockkeys-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut db = DB::open(&dir, Options::default()).expect("open temp db");

    // Pretend a previous, taller save left subchunk 7 behind.
    let mut stale = WriteBatch::default();
    stale.put(&subchunk_key(1, -2, 7), &[SUBCHUNK_CLASSIC_VERSION; 16]);
    // And a legacy record that must be migrated away.
    stale.put(&legacy_chunk_key(1, -2), &[1, 1, 0, 0, 0, 0]);
    db.write(stale, false).unwrap();

    let snapshot = ChunkSnapshot {
        cx: 1,
        cz: -2,
        populated: true,
        generation: 9,
        data: Arc::from(fake_chunk_payload(2).into_boxed_slice()),
        changed_subchunks: None,
    };
    let mut batch = WriteBatch::default();
    let bytes = encode_chunk(&mut db, &snapshot, &mut batch).expect("encode chunk");
    assert!(bytes > 0);
    db.write(batch, false).unwrap();

    let mut old_version = None;
    let mut data_2d = None;
    let mut finalized = None;
    let mut subchunks: HashMap<i8, Vec<u8>> = HashMap::new();
    let mut has_legacy = false;

    let mut iter = db.new_iter().unwrap();
    iter.seek_to_first();
    while iter.valid() {
        let mut key = Vec::new();
        let mut value = Vec::new();
        iter.current(&mut key, &mut value);
        if key == legacy_chunk_key(1, -2) {
            has_legacy = true;
        } else if key.len() == 9 && key[0..8] == chunk_index(1, -2) {
            match key[8] {
                TAG_OLD_VERSION => old_version = Some(value.clone()),
                TAG_DATA_2D => data_2d = Some(value.clone()),
                TAG_FINALIZED_STATE => finalized = Some(value.clone()),
                _ => {}
            }
        } else if key.len() == 10 && key[0..8] == chunk_index(1, -2) && key[8] == TAG_SUBCHUNK {
            subchunks.insert(key[9] as i8, value.clone());
        }
        iter.advance();
    }
    drop(iter);

    assert_eq!(old_version.as_deref(), Some(&[BEDROCK_CHUNK_VERSION][..]));
    assert_eq!(finalized.as_deref(), Some(&[FINALIZED_DONE][..]));
    assert_eq!(data_2d.as_ref().map(Vec::len), Some(DATA_2D_SIZE));
    assert_eq!(subchunks.len(), 2, "stale subchunk 7 must be deleted");
    assert_eq!(subchunks[&0].len(), DISK_SUBCHUNK_SIZE);
    assert_eq!(subchunks[&1].len(), DISK_SUBCHUNK_SIZE);
    assert_eq!(subchunks[&0][0], SUBCHUNK_CLASSIC_VERSION);
    assert!(!has_legacy, "legacy record should be migrated away");

    drop(db);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
pub(super) fn level_dat_seed_round_trips_through_nbt() {
    let payload = encode_level_dat(-9_876_543_210, "TestWorld", 1, 6000);
    assert_eq!(payload[0], 10);
    assert_eq!(find_nbt_long(&payload, b"RandomSeed"), Some(-9_876_543_210));
    assert_eq!(find_nbt_long(&payload, b"Missing"), None);

    // Corrupt/truncated NBT must not panic.
    for cut in 0..payload.len().min(40) {
        let _ = find_nbt_long(&payload[..cut], b"RandomSeed");
    }
}

#[test]
pub(super) fn level_dat_header_and_file_round_trip() {
    let dir = std::env::temp_dir().join(format!(
        "purelegacy-leveldat-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    write_level_dat(&dir, 424242, "PureLegacy", 1, 0).unwrap();
    assert_eq!(read_level_dat_seed(&dir), Some(424242));
    assert_eq!(
        std::fs::read_to_string(dir.join("levelname.txt")).unwrap(),
        "PureLegacy"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
pub(super) fn zlib_raw_compressor_round_trips() {
    let compressor = ZlibRawCompressor;
    let data = b"bedrock leveldb raw deflate data".repeat(100);
    let encoded = compressor.encode(data.clone()).unwrap();
    assert_ne!(encoded, data);
    let decoded = compressor.decode(encoded).unwrap();
    assert_eq!(decoded, data);
}

#[test]
pub(super) fn parse_chunk_payload_rejects_garbage() {
    assert!(parse_chunk_payload(&[]).is_none());
    assert!(parse_chunk_payload(&[0]).is_none());
    assert!(parse_chunk_payload(&[1]).is_none()); // claims 1 subchunk but too short
    let mut bad = fake_chunk_payload(2);
    bad.truncate(bad.len() - 10);
    assert!(parse_chunk_payload(&bad).is_none());
    let mut bad_count = fake_chunk_payload(1);
    bad_count[0] = 255;
    assert!(parse_chunk_payload(&bad_count).is_none());
}

#[test]
pub(super) fn encode_chunk_roundtrips_through_parse() {
    let dir = std::env::temp_dir().join(format!(
        "purelegacy-encchunk-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut db = DB::open(&dir, Options::default()).expect("open temp db");

    let payload = fake_chunk_payload(2);
    let mut batch = WriteBatch::default();
    let snap = ChunkSnapshot {
        cx: 1,
        cz: -2,
        populated: true,
        generation: 42,
        data: payload.clone().into(),
        changed_subchunks: None,
    };
    let bytes = encode_chunk(&mut db, &snap, &mut batch).expect("encode");
    assert!(bytes > 0);
    let parsed = parse_chunk_payload(&payload).expect("parse");
    assert_eq!(parsed.subchunks.len(), 2);
}

#[test]
pub(super) fn selective_save_keeps_unchanged_subchunks() {
    let dir = std::env::temp_dir().join(format!(
        "purelegacy-selective-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut db = DB::open(&dir, Options::default()).expect("open temp db");

    let first = fake_chunk_payload(2);
    let mut second = first.clone();
    // Change a byte inside subchunk 1 (ids area).
    second[1 + NET_SUBCHUNK_SIZE + 1] ^= 0x55;

    for (payload, changed) in [(&first, None), (&second, Some(vec![0i8]))] {
        let snap = ChunkSnapshot {
            cx: 3,
            cz: 4,
            populated: true,
            generation: 1,
            data: Arc::from(payload.clone().into_boxed_slice()),
            changed_subchunks: changed,
        };
        let mut batch = WriteBatch::default();
        encode_chunk(&mut db, &snap, &mut batch).expect("encode");
        db.write(batch, false).unwrap();
    }

    let stored0 = db.get(&subchunk_key(3, 4, 0)).expect("subchunk 0 stored");
    let stored1 = db.get(&subchunk_key(3, 4, 1)).expect("subchunk 1 stored");
    let parsed_first = parse_chunk_payload(&first).unwrap();
    let parsed_second = parse_chunk_payload(&second).unwrap();
    // Changed layer is the new one, untouched layer keeps the old bytes.
    assert_eq!(stored0, &parsed_second.subchunks[0][..DISK_SUBCHUNK_SIZE]);
    assert_eq!(stored1, &parsed_first.subchunks[1][..DISK_SUBCHUNK_SIZE]);
}

#[test]
pub(super) fn player_save_roundtrip_and_garbage_rejected() {
    let mut p = super::SavedPlayer {
        name: "Steve".to_string(),
        uuid_wire: [7u8; 16],
        x: 1.5,
        y: 64.0,
        z: -2.25,
        pitch: 10.0,
        yaw: 20.0,
        head_yaw: 30.0,
        gamemode: 1,
        is_op: true,
        held_slot: 3,
        permissions: vec!["admin".into(), "op".into()],
        inventory: (0..36).map(|_| super::SavedItem::air()).collect(),
        hotbar: [-1; 9],
        armor: (0..4).map(|_| super::SavedItem::air()).collect(),
    };
    p.inventory[0] = super::SavedItem {
        id: 1,
        meta: 0,
        count: 64,
    };
    p.hotbar[0] = 0;
    p.armor[1] = super::SavedItem {
        id: 307,
        meta: 0,
        count: 1,
    };
    let encoded = super::encode_saved_player(&p);
    let decoded = super::decode_saved_player(&encoded).expect("decode");
    assert_eq!(decoded.name, "Steve");
    assert_eq!(decoded.uuid_wire, [7u8; 16]);
    assert_eq!(decoded.gamemode, 1);
    assert!(decoded.is_op);
    assert_eq!(decoded.held_slot, 3);
    assert_eq!(decoded.permissions, vec!["admin", "op"]);
    assert_eq!(decoded.inventory[0].id, 1);
    assert_eq!(decoded.inventory[0].count, 64);
    assert_eq!(decoded.hotbar[0], 0);
    assert_eq!(decoded.armor[1].id, 307);
    assert_eq!(decoded.armor[1].count, 1);

    assert!(super::decode_saved_player(&[]).is_none());
    assert!(super::decode_saved_player(&[2u8, 0, 0]).is_none());
    let mut truncated = encoded.clone();
    truncated.truncate(10);
    assert!(super::decode_saved_player(&truncated).is_none());
}

#[test]
pub(super) fn load_db_skips_corrupt_records_without_panic() {
    let dir = std::env::temp_dir().join(format!(
        "purelegacy-corrupt-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let db_path = dir.join("db");
    std::fs::create_dir_all(&db_path).unwrap();

    let mut db = DB::open(&db_path, Options::default()).unwrap();
    let mut wb = WriteBatch::default();

    // Valid bedrock chunk at (1, 2)
    wb.put(
        &key_with_tag(1, 2, TAG_OLD_VERSION),
        &[BEDROCK_CHUNK_VERSION],
    );
    wb.put(&key_with_tag(1, 2, TAG_DATA_2D), &vec![7u8; DATA_2D_SIZE]);
    wb.put(&key_with_tag(1, 2, TAG_FINALIZED_STATE), &[FINALIZED_DONE]);
    let mut sub = vec![0u8; DISK_SUBCHUNK_SIZE];
    sub[0] = SUBCHUNK_CLASSIC_VERSION;
    wb.put(&subchunk_key(1, 2, 0), &sub);

    // Corrupt: invalid seed length (ignored)
    wb.put(LEGACY_SEED_KEY, &[1u8, 2, 3]);
    // Corrupt: truncated subchunk (skipped)
    wb.put(&subchunk_key(9, 9, 0), &[0u8, 1, 2, 3]);
    // Corrupt: unsupported subchunk version (skipped)
    wb.put(&subchunk_key(9, 9, 1), &vec![9u8; DISK_SUBCHUNK_SIZE]);
    // Corrupt: bad Data2D length (skipped)
    wb.put(&key_with_tag(9, 9, TAG_DATA_2D), &[7u8; 10]);
    // Corrupt: legacy key with garbage (skipped)
    wb.put(&legacy_chunk_key(3, 4), &[1u8, 0, 255, 255, 255, 255]);
    // Unknown keys (ignored)
    wb.put(b"garbage-key", b"garbage-value");
    wb.put(&[0u8, 1, 2], b"short");

    db.write(wb, false).unwrap();

    let (tx, rx) = std::sync::mpsc::sync_channel::<super::worker::SaveMsg>(8);
    let (done_tx, _done_rx) = std::sync::mpsc::channel::<Vec<SaveResult>>();
    let metrics = StorageMetrics::default();
    let mut pending = Vec::new();
    let (scan, shutdown_requested) = load_db(&mut db, &rx, &done_tx, &metrics, &mut pending, true);
    drop(tx);
    assert!(!shutdown_requested);

    let valid = scan
        .bedrock_chunks
        .iter()
        .find(|c| c.cx == 1 && c.cz == 2)
        .expect("valid chunk still loads");
    assert!(valid.populated);
    assert!(valid.data_2d.is_some());
    assert_eq!(valid.subchunks.len(), 1);
    // corrupt chunk at (9,9) should not yield usable subchunks; it may be empty or absent
    if let Some(c) = scan.bedrock_chunks.iter().find(|c| c.cx == 9 && c.cz == 9) {
        assert!(c.subchunks.is_empty());
        assert!(c.data_2d.is_none());
    }

    drop(db);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
pub(super) fn flush_and_shutdown_report_success_for_a_healthy_worker() {
    let dir = std::env::temp_dir().join(format!(
        "purelegacy-flush-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut opened = open_world(&dir, 1).expect("open world");
    let _ = opened.load_rx.recv().expect("load data");

    assert!(
        opened.worker.flush(),
        "a healthy LevelDB flush must report success"
    );
    assert!(
        opened.worker.shutdown(),
        "worker shutdown must report success"
    );
    assert!(
        opened.worker.shutdown(),
        "repeated shutdown must stay successful"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
