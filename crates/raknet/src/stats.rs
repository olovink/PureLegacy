//! RakNet statistics.

use std::net::SocketAddr;

#[derive(Debug, Clone, Default)]
pub struct RakGlobalStats {
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub packets_in: u64,
    pub packets_out: u64,
    pub offline_packets_in: u64,
    pub offline_packets_out: u64,
    pub offline_bytes_in: u64,
    pub offline_bytes_out: u64,
    pub dropped_frames: u64,
    pub malformed_packets: u64,
    pub sessions: usize,
}

#[derive(Debug, Clone)]
pub struct RakSessionStats {
    pub addr: SocketAddr,
    pub connected: bool,
    pub mtu: usize,
    pub rto_ms: u64,
    pub srtt_ms: f64,
    pub rttvar_ms: f64,
    pub recovery: usize,
    pub queued_frames: usize,
    pub ordered_queue: usize,
    pub splits: usize,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub packets_in: u64,
    pub packets_out: u64,
    pub retransmits: u64,
    pub dropped_frames: u64,
}
