#![no_main]

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use libfuzzer_sys::fuzz_target;
use raknet::RakNet;

fuzz_target!(|data: &[u8]| {
    let mut rak = RakNet::new(
        0x1122_3344_5566_7788,
        "MCPE;fuzz;113;1.1.5;0;20;1;world;Survival".into(),
    );
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 19132);

    // Offline handshake / connected datagram path.
    rak.handle_datagram(data, addr);
    let _ = rak.drain_events();
    let _ = rak.flush_out();

    // Same bytes wrapped as a valid RakNet datagram header.
    let mut framed = vec![0x84u8, 0, 0, 0];
    framed.extend_from_slice(data);
    rak.handle_datagram(&framed, addr);
    rak.tick();
    let _ = rak.drain_events();
    let _ = rak.flush_out();
});
