#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    // Full chain verification: strict base64, JSON, ES384 and time claims.
    let _ = protocol::login::verify(data);
});
