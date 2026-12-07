#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Exercise every Reader primitive in sequence; errors are expected.
    let mut r = protocol::Reader::new(data);
    let _ = r.u8();
    let _ = r.i8();
    let _ = r.bool();
    let _ = r.be_u16();
    let _ = r.be_i16();
    let _ = r.be_u32();
    let _ = r.be_i32();
    let _ = r.be_u64();
    let _ = r.le_u16();
    let _ = r.le_i16();
    let _ = r.le_u32();
    let _ = r.le_i32();
    let _ = r.le_u64();
    let _ = r.le_i64();
    let _ = r.le_f32();
    let _ = r.le_u24();
    let _ = r.uvarint();
    let _ = r.uvarlong();
    let _ = r.varint();
    let _ = r.varlong();
    let _ = r.string();
    let _ = r.blob();
    let _ = r.block_pos();
    let _ = r.signed_block_pos();
    let _ = r.vec3f();
    let _ = r.uuid_wire();
    let _ = r.finish();
});
