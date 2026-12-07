#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Login wrapper + uncompressed JWT payloads (no signature checks).
    let _ = protocol::login::parse_raw(data);
    let _ = protocol::login::parse(data);
});
