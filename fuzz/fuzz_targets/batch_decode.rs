#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Untrusted batch body from a client: compressed or raw.
    let _ = protocol::batch::decode(data);
    // Encoding arbitrary packet slices must not panic either.
    let _ = protocol::batch::encode(&[data]);
});
