use std::alloc::{GlobalAlloc, Layout, System};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};

use criterion::{black_box, criterion_group, criterion_main, BatchSize, Criterion};
use raknet::protocol::{encode_frame_into, parse_frame, MAGIC, RAKNET_PROTOCOL};
use raknet::{RakNet, RELIABILITY_RELIABLE_ORDERED};

struct CountingAlloc;
static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(new_size, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

fn reset_alloc() {
    ALLOC_COUNT.store(0, Ordering::Relaxed);
    ALLOC_BYTES.store(0, Ordering::Relaxed);
}

fn alloc_snapshot() -> (usize, usize) {
    (
        ALLOC_COUNT.load(Ordering::Relaxed),
        ALLOC_BYTES.load(Ordering::Relaxed),
    )
}

fn make_frame_payload(id: u8, size: usize) -> Vec<u8> {
    let mut v = vec![0u8; size.max(1)];
    v[0] = id;
    v
}

fn make_connected_datagram(payload: &[u8]) -> Vec<u8> {
    // Build a single reliable ordered frame in a datagram (seq=0)
    let mut frame = Vec::new();
    encode_frame_into(&mut frame, 3, Some(0), None, Some(0), None, payload);
    let mut d = Vec::with_capacity(4 + frame.len());
    d.push(0x80);
    d.extend_from_slice(&0u32.to_le_bytes()[0..3]); // seq 0, u24 LE
    d.extend_from_slice(&frame);
    d
}

fn setup_connected_raknet() -> (RakNet, SocketAddr) {
    let mut rak = RakNet::new(1234, "bench".to_string());
    let addr: SocketAddr = "127.0.0.1:19132".parse().unwrap();

    // OpenConnectionRequest1
    let mut ocr1 = vec![0x05];
    ocr1.extend_from_slice(&MAGIC);
    ocr1.push(RAKNET_PROTOCOL);
    ocr1.extend(std::iter::repeat(0u8).take(400));
    rak.handle_datagram(&ocr1, addr);
    rak.flush_out();

    // OpenConnectionRequest2
    let mut ocr2 = vec![0x07];
    ocr2.extend_from_slice(&MAGIC);
    ocr2.push(4); // IPv4
    ocr2.extend_from_slice(&[127, 0, 0, 1]);
    ocr2.extend_from_slice(&19132u16.to_be_bytes());
    ocr2.extend_from_slice(&1400u16.to_be_bytes());
    ocr2.extend_from_slice(&0i64.to_be_bytes()); // client guid
    rak.handle_datagram(&ocr2, addr);
    rak.flush_out();

    // ConnectionRequest (0x09) in datagram
    let mut cr = vec![0x09];
    cr.extend_from_slice(&1i64.to_be_bytes());
    cr.extend_from_slice(&2i64.to_be_bytes());
    cr.extend_from_slice(&0i64.to_be_bytes());
    let dg = make_connected_datagram(&cr);
    rak.handle_datagram(&dg, addr);
    rak.flush_out();

    // NewIncomingConnection (0x13)
    let mut nic = vec![0x13];
    nic.extend_from_slice(&[0u8; 64]);
    let mut dg2 = Vec::new();
    let mut frame2 = Vec::new();
    encode_frame_into(&mut frame2, 3, Some(1), None, Some(0), None, &nic);
    dg2.push(0x80);
    dg2.extend_from_slice(&1u32.to_le_bytes()[0..3]);
    dg2.extend_from_slice(&frame2);
    rak.handle_datagram(&dg2, addr);
    rak.flush_out();
    rak.drain_events();

    (rak, addr)
}

fn bench_encode_parse(c: &mut Criterion) {
    let mut group = c.benchmark_group("raknet_encode_parse");
    let payload = make_frame_payload(0xfe, 256);

    group.bench_function("encode_frame_into_256b", |b| {
        let mut buf = Vec::with_capacity(512);
        b.iter(|| {
            encode_frame_into(
                &mut buf,
                black_box(3),
                Some(1),
                None,
                Some(0),
                None,
                black_box(&payload),
            );
            black_box(&buf);
        });
    });

    let datagram = make_connected_datagram(&payload);
    group.bench_function("parse_frame_256b", |b| {
        b.iter(|| {
            let mut pos = 4;
            let f = parse_frame(black_box(&datagram), &mut pos).unwrap();
            black_box(f.payload.len());
        });
    });

    // alloc count sample (not criterion-managed, printed once)
    reset_alloc();
    let mut buf = Vec::with_capacity(512);
    for _ in 0..1000 {
        encode_frame_into(&mut buf, 3, Some(1), None, Some(0), None, &payload);
    }
    let (ac, ab) = alloc_snapshot();
    println!("alloc_count encode_frame_into_256b x1000: count={ac} bytes={ab}");

    reset_alloc();
    for _ in 0..1000 {
        let mut pos = 4;
        let _ = parse_frame(&datagram, &mut pos);
    }
    let (ac, ab) = alloc_snapshot();
    println!("alloc_count parse_frame_256b x1000: count={ac} bytes={ab}");

    group.finish();
}

fn bench_queue_flush(c: &mut Criterion) {
    let mut group = c.benchmark_group("raknet_queue_flush");
    let payload = make_frame_payload(0xfe, 256);

    group.bench_function("send_flush_256b", |b| {
        b.iter_batched(
            || setup_connected_raknet(),
            |(mut rak, addr)| {
                rak.send(&addr, black_box(&payload), RELIABILITY_RELIABLE_ORDERED);
                let out = rak.flush_out();
                black_box(out.len());
            },
            BatchSize::SmallInput,
        );
    });

    reset_alloc();
    let (mut rak, addr) = setup_connected_raknet();
    for _ in 0..1000 {
        rak.send(&addr, &payload, RELIABILITY_RELIABLE_ORDERED);
        let _ = rak.flush_out();
    }
    let (ac, ab) = alloc_snapshot();
    println!("alloc_count send_flush_256b x1000: count={ac} bytes={ab}");

    group.finish();
}

criterion_group!(benches, bench_encode_parse, bench_queue_flush);
criterion_main!(benches);
