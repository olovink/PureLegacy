#![no_main]

use libfuzzer_sys::fuzz_target;
use raknet::protocol::parse_frame;

fuzz_target!(|data: &[u8]| {
    let mut pos = 0usize;
    // Bound the loop: a frame with an empty payload may not advance `pos`.
    for _ in 0..64 {
        if pos >= data.len() || parse_frame(data, &mut pos).is_none() {
            break;
        }
    }
});
