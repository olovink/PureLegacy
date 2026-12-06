//! Minimal RakNet (protocol 6 / RakLib 0.12.x) for MCBE 1.1.5.

mod ack;
pub mod ids;
pub mod protocol;
pub mod reliability;
pub mod session;
pub mod stats;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ack::{encode_ack_packet, parse_ack_records};
use ids::{
    ID_DISCONNECTION_NOTIFICATION, ID_INCOMPATIBLE_PROTOCOL_VERSION, ID_OPEN_CONNECTION_REPLY_1,
    ID_OPEN_CONNECTION_REPLY_2, ID_OPEN_CONNECTION_REQUEST_1, ID_OPEN_CONNECTION_REQUEST_2,
    ID_UNCONNECTED_PING, ID_UNCONNECTED_PING_OPEN_CONNECTIONS, ID_UNCONNECTED_PONG,
};
use protocol::{
    write_address, write_u24_le, Writer, ACK_DATAGRAM_ID, DATAGRAM_FLAG_ACK, DATAGRAM_FLAG_NACK,
    DATAGRAM_FLAG_VALID, DATAGRAM_HEADER_LEN, MAGIC, MAGIC_LEN, NACK_DATAGRAM_ID, RAKNET_PROTOCOL,
};
pub use reliability::{RELIABILITY_RELIABLE, RELIABILITY_RELIABLE_ORDERED, RELIABILITY_UNRELIABLE};
use session::{Recovery, Session};
pub use stats::{RakGlobalStats, RakSessionStats};

const SESSION_TIMEOUT: Duration = Duration::from_secs(30);
/// How often a connected peer is pinged to keep the session alive.
const CONNECTED_PING_INTERVAL: Duration = Duration::from_secs(5);
/// Maximum number of retransmissions before a packet is abandoned.
const MAX_RESEND_ATTEMPTS: u8 = 8;
/// Maximum datagrams emitted for one session during a single flush.
const MAX_DATAGRAMS_PER_FLUSH: usize = 24;
/// Maximum retransmissions emitted for one session during a single flush.
const MAX_RESENDS_PER_FLUSH: usize = 16;
/// Number of bytes shown in raw datagram debug previews.
const PREVIEW_LEN: usize = 64;
/// Smallest MTU accepted from a peer during the handshake.
const MIN_NETWORK_MTU: usize = 576;
/// Largest MTU accepted from a peer during the handshake.
const MAX_NETWORK_MTU: usize = 1492;
/// Lowest RakNet protocol version accepted during the handshake.
const MIN_SUPPORTED_PROTOCOL: u8 = 6;
/// Highest RakNet protocol version accepted during the handshake.
const MAX_SUPPORTED_PROTOCOL: u8 = 10;

// --- Offline (unconnected) packet layout ---

/// Unconnected ping: id + timestamp + magic.
const UNCONNECTED_PING_MIN_LEN: usize = 33;
const UNCONNECTED_PING_TIME_OFFSET: usize = 1;
const UNCONNECTED_PING_MAGIC_OFFSET: usize = 9;
const UNCONNECTED_PING_MAGIC_END: usize = UNCONNECTED_PING_MAGIC_OFFSET + MAGIC_LEN;

/// Open connection request 1: id + magic + protocol version.
const OPEN_REQUEST_1_MIN_LEN: usize = 18;
const OPEN_REQUEST_1_MAGIC_OFFSET: usize = 1;
const OPEN_REQUEST_1_MAGIC_END: usize = OPEN_REQUEST_1_MAGIC_OFFSET + MAGIC_LEN;
const OPEN_REQUEST_1_PROTOCOL_OFFSET: usize = 17;

/// Open connection request 2: id + magic + address + mtu.
const OPEN_REQUEST_2_MIN_LEN: usize = 34;
const OPEN_REQUEST_2_MAGIC_OFFSET: usize = 1;
const OPEN_REQUEST_2_MAGIC_END: usize = OPEN_REQUEST_2_MAGIC_OFFSET + MAGIC_LEN;
const OPEN_REQUEST_2_MTU_OFFSET: usize = 24;

const UNCONNECTED_PONG_CAPACITY: usize = 64;
const INCOMPATIBLE_PROTOCOL_CAPACITY: usize = 26;
const OPEN_REPLY_1_CAPACITY: usize = 28;
const OPEN_REPLY_2_CAPACITY: usize = 34;

#[derive(Debug)]
pub enum RakEvent {
    Connected(SocketAddr),
    Disconnected(SocketAddr),
    Packet(SocketAddr, Vec<u8>),
}

pub struct RakNet {
    pub server_guid: i64,
    motd: String,
    sessions: HashMap<SocketAddr, Session>,
    out: Vec<(SocketAddr, Arc<[u8]>)>,
    events: Vec<RakEvent>,
    global: RakGlobalStats,
}

impl RakNet {
    pub fn new(server_guid: i64, motd: String) -> Self {
        Self {
            server_guid,
            motd,
            sessions: HashMap::new(),
            out: Vec::new(),
            events: Vec::new(),
            global: RakGlobalStats::default(),
        }
    }

    pub fn set_motd(&mut self, motd: String) {
        self.motd = motd;
    }

    pub fn send(&mut self, addr: &SocketAddr, payload: &[u8], reliability: u8) -> bool {
        if let Some(s) = self.sessions.get_mut(addr) {
            if s.connected {
                let before = s.dropped_frames;
                let ok = s.queue(payload, reliability);
                let dropped = s.dropped_frames.saturating_sub(before);
                self.global.dropped_frames += dropped;
                return ok;
            }
        }
        false
    }

    pub fn remove(&mut self, addr: &SocketAddr) {
        self.sessions.remove(addr);
        self.global.sessions = self.sessions.len();
    }

    pub fn disconnect(&mut self, addr: &SocketAddr) {
        if let Some(s) = self.sessions.get_mut(addr) {
            let before = s.dropped_frames;
            s.queue(
                &[ID_DISCONNECTION_NOTIFICATION],
                RELIABILITY_RELIABLE_ORDERED,
            );
            self.global.dropped_frames += s.dropped_frames.saturating_sub(before);
        }
        self.flush();
        self.sessions.remove(addr);
        self.global.sessions = self.sessions.len();
    }

    pub fn drain_events(&mut self) -> Vec<RakEvent> {
        std::mem::take(&mut self.events)
    }

    pub fn flush_out(&mut self) -> Vec<(SocketAddr, Arc<[u8]>)> {
        self.flush();
        std::mem::take(&mut self.out)
    }

    pub fn global_stats(&self) -> &RakGlobalStats {
        &self.global
    }

    pub fn session_stats(&self) -> Vec<RakSessionStats> {
        self.sessions
            .values()
            .map(|s| RakSessionStats {
                addr: s.addr,
                connected: s.connected,
                mtu: s.mtu,
                rto_ms: s.rto.as_millis() as u64,
                srtt_ms: s.srtt_ms,
                rttvar_ms: s.rttvar_ms,
                recovery: s.recovery.len(),
                queued_frames: s.frames.len(),
                ordered_queue: s.ordered_queue.len(),
                splits: s.splits.len(),
                bytes_in: s.bytes_in,
                bytes_out: s.bytes_out,
                packets_in: s.packets_in,
                packets_out: s.packets_out,
                retransmits: s.retransmits,
                dropped_frames: s.dropped_frames,
            })
            .collect()
    }

    pub fn handle_datagram(&mut self, data: &[u8], addr: SocketAddr) {
        if data.is_empty() {
            self.global.malformed_packets += 1;
            return;
        }
        self.global.packets_in += 1;
        self.global.bytes_in += data.len() as u64;

        if data[0] & DATAGRAM_FLAG_VALID == 0 {
            if !self.sessions.contains_key(&addr) {
                self.global.offline_packets_in += 1;
                self.global.offline_bytes_in += data.len() as u64;
            }
            self.handle_offline(data, addr);
            return;
        }
        let flags = data[0];
        if flags & DATAGRAM_FLAG_ACK != 0 {
            self.handle_ack(data, addr, true);
            return;
        }
        if flags & DATAGRAM_FLAG_NACK != 0 {
            self.handle_ack(data, addr, false);
            return;
        }
        if data.len() < DATAGRAM_HEADER_LEN {
            self.global.malformed_packets += 1;
            return;
        }
        {
            let preview_len = data.len().min(PREVIEW_LEN);
            let mut hex = String::with_capacity(preview_len * 2);
            for b in &data[..preview_len] {
                use std::fmt::Write as _;
                let _ = write!(&mut hex, "{:02x}", b);
            }
            tracing::debug!(
                %addr,
                datagram_len = data.len(),
                flags = data[0],
                seq = read_u24(data, 1),
                preview_len,
                preview_hex = %hex,
                "raknet raw datagram"
            );
        }
        let seq = read_u24(data, 1);
        let Self {
            sessions,
            events,
            global,
            out,
            ..
        } = self;
        let Some(session) = sessions.get_mut(&addr) else {
            return;
        };
        session.last_recv = Instant::now();
        session.bytes_in += data.len() as u64;
        session.packets_in += 1;
        session.on_datagram_seq(seq);
        let before_drops = session.dropped_frames;
        session.handle_datagram_frames(data, events);
        global.dropped_frames += session.dropped_frames.saturating_sub(before_drops);
        drain_ack_datagrams(session, global, out, addr);
    }

    fn handle_ack(&mut self, data: &[u8], addr: SocketAddr, is_ack: bool) {
        let Some(parsed) = parse_ack_records(&data[1..]) else {
            self.global.malformed_packets += 1;
            return;
        };
        let Self {
            sessions,
            out,
            global,
            ..
        } = self;
        let Some(session) = sessions.get_mut(&addr) else {
            return;
        };
        let now = Instant::now();
        for (start, end) in parsed.ranges {
            if end < start {
                continue;
            }
            let mut seq = start;
            loop {
                if is_ack {
                    if let Some(rec) = session.recovery.remove(seq) {
                        if rec.attempts == 0 {
                            let sample = now.saturating_duration_since(rec.sent).as_millis() as f64;
                            session.update_rto(sample.max(protocol::MIN_RTO_SAMPLE_MS));
                        }
                    }
                } else if let Some(rec) = session.recovery.get_mut(seq) {
                    if rec.attempts < MAX_RESEND_ATTEMPTS {
                        rec.attempts += 1;
                        rec.sent = now;
                        let resend = Arc::clone(&rec.data);
                        let len = resend.len() as u64;
                        record_outbound(session, global, len);
                        session.retransmits += 1;
                        out.push((addr, resend));
                    }
                }
                if seq == end {
                    break;
                }
                seq = seq.wrapping_add(1);
            }
        }
    }

    fn push_out(&mut self, addr: SocketAddr, data: impl Into<Arc<[u8]>>) {
        let data: Arc<[u8]> = data.into();
        let len = data.len() as u64;
        self.global.bytes_out += len;
        self.global.packets_out += 1;
        if let Some(s) = self.sessions.get_mut(&addr) {
            s.bytes_out += len;
            s.packets_out += 1;
        } else {
            self.global.offline_packets_out += 1;
            self.global.offline_bytes_out += len;
        }
        self.out.push((addr, data));
    }

    fn handle_offline(&mut self, data: &[u8], addr: SocketAddr) {
        match data[0] {
            ID_UNCONNECTED_PING | ID_UNCONNECTED_PING_OPEN_CONNECTIONS => {
                if data.len() < UNCONNECTED_PING_MIN_LEN
                    || data[UNCONNECTED_PING_MAGIC_OFFSET..UNCONNECTED_PING_MAGIC_END] != MAGIC[..]
                {
                    self.global.malformed_packets += 1;
                    return;
                }
                let time = i64::from_be_bytes(
                    data[UNCONNECTED_PING_TIME_OFFSET..UNCONNECTED_PING_MAGIC_OFFSET]
                        .try_into()
                        .unwrap_or([0; 8]),
                );
                let mut w = Writer::with_capacity(UNCONNECTED_PONG_CAPACITY + self.motd.len());
                w.u8(ID_UNCONNECTED_PONG)
                    .i64_be(time)
                    .i64_be(self.server_guid)
                    .bytes(&MAGIC);
                let b = self.motd.as_bytes();
                let l = b.len().min(u16::MAX as usize);
                w.u16_be(l as u16).bytes(&b[..l]);
                self.push_out(addr, w.into_vec());
            }
            ID_OPEN_CONNECTION_REQUEST_1 => {
                if data.len() < OPEN_REQUEST_1_MIN_LEN
                    || data[OPEN_REQUEST_1_MAGIC_OFFSET..OPEN_REQUEST_1_MAGIC_END] != MAGIC[..]
                {
                    self.global.malformed_packets += 1;
                    return;
                }
                let proto = data[OPEN_REQUEST_1_PROTOCOL_OFFSET];
                if !(MIN_SUPPORTED_PROTOCOL..=MAX_SUPPORTED_PROTOCOL).contains(&proto) {
                    let mut w = Writer::with_capacity(INCOMPATIBLE_PROTOCOL_CAPACITY);
                    w.u8(ID_INCOMPATIBLE_PROTOCOL_VERSION)
                        .u8(RAKNET_PROTOCOL)
                        .bytes(&MAGIC)
                        .i64_be(self.server_guid);
                    self.push_out(addr, w.into_vec());
                    return;
                }
                let mtu = data.len().clamp(MIN_NETWORK_MTU, MAX_NETWORK_MTU) as u16;
                let mut w = Writer::with_capacity(OPEN_REPLY_1_CAPACITY);
                w.u8(ID_OPEN_CONNECTION_REPLY_1)
                    .bytes(&MAGIC)
                    .i64_be(self.server_guid)
                    .u8(0)
                    .u16_be(mtu);
                self.push_out(addr, w.into_vec());
            }
            ID_OPEN_CONNECTION_REQUEST_2 => {
                if data.len() < OPEN_REQUEST_2_MIN_LEN
                    || data[OPEN_REQUEST_2_MAGIC_OFFSET..OPEN_REQUEST_2_MAGIC_END] != MAGIC[..]
                {
                    self.global.malformed_packets += 1;
                    return;
                }
                let mtu = u16::from_be_bytes([
                    data[OPEN_REQUEST_2_MTU_OFFSET],
                    data[OPEN_REQUEST_2_MTU_OFFSET + 1],
                ]) as usize;
                let mtu = mtu.clamp(MIN_NETWORK_MTU, MAX_NETWORK_MTU);
                self.sessions
                    .entry(addr)
                    .and_modify(|s| {
                        s.mtu = mtu;
                        s.last_recv = Instant::now();
                    })
                    .or_insert_with(|| Session::new(addr, mtu));
                self.global.sessions = self.sessions.len();
                let mut w = Writer::with_capacity(OPEN_REPLY_2_CAPACITY);
                w.u8(ID_OPEN_CONNECTION_REPLY_2)
                    .bytes(&MAGIC)
                    .i64_be(self.server_guid);
                write_address(&mut w, addr);
                w.u16_be(mtu as u16).u8(0);
                self.push_out(addr, w.into_vec());
            }
            _ => {}
        }
    }

    fn flush(&mut self) {
        let now = Instant::now();
        let Self {
            sessions,
            out,
            global,
            ..
        } = self;
        for (addr, session) in sessions.iter_mut() {
            drain_ack_datagrams(session, global, out, *addr);
            if !session.frames.is_empty() {
                let mut frames = std::mem::take(&mut session.frames);
                let mut index = 0;
                let mut sent_dgrams = 0usize;
                while index < frames.len() && sent_dgrams < MAX_DATAGRAMS_PER_FLUSH {
                    let seq = session.send_seq;
                    session.send_seq = session.send_seq.wrapping_add(1);
                    let dg = &mut session.dg_scratch;
                    dg.clear();
                    dg.push(DATAGRAM_FLAG_VALID);
                    write_u24_le(dg, seq);
                    while index < frames.len() && dg.len() + frames[index].len() <= session.mtu {
                        dg.extend_from_slice(&frames[index]);
                        index += 1;
                    }
                    let data: Arc<[u8]> = dg.as_slice().into();
                    let len = data.len() as u64;
                    session.recovery.insert(
                        seq,
                        Recovery {
                            data: Arc::clone(&data),
                            sent: now,
                            attempts: 0,
                        },
                    );
                    record_outbound(session, global, len);
                    out.push((*addr, data));
                    sent_dgrams += 1;
                }
                if index < frames.len() {
                    // Put unsent frames back at the front, preserving order.
                    let mut remaining = frames.split_off(index);
                    for buf in frames.drain(..index) {
                        session.recycle_frame_buf(buf);
                    }
                    remaining.append(&mut session.frames);
                    session.frames = remaining;
                } else {
                    for buf in frames {
                        session.recycle_frame_buf(buf);
                    }
                }
            }
            let mut resent = 0usize;
            let mut resent_bytes = 0u64;
            for rec in session.recovery.iter_mut() {
                if resent >= MAX_RESENDS_PER_FLUSH {
                    break;
                }
                if rec.attempts < MAX_RESEND_ATTEMPTS && now.duration_since(rec.sent) > session.rto
                {
                    rec.attempts += 1;
                    rec.sent = now;
                    let resend = Arc::clone(&rec.data);
                    resent_bytes += resend.len() as u64;
                    out.push((*addr, resend));
                    resent += 1;
                }
            }
            session.bytes_out += resent_bytes;
            session.packets_out += resent as u64;
            session.retransmits += resent as u64;
            global.bytes_out += resent_bytes;
            global.packets_out += resent as u64;
            session
                .recovery
                .retain(|r| now.duration_since(r.sent) < SESSION_TIMEOUT);
            while session.recovery.len() > protocol::MAX_RECOVERY {
                if session.recovery.remove_oldest().is_none() {
                    break;
                }
            }
        }
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        let dead: Vec<SocketAddr> = self
            .sessions
            .iter()
            .filter(|(_, s)| now.duration_since(s.last_recv) > SESSION_TIMEOUT)
            .map(|(a, _)| *a)
            .collect();
        for addr in dead {
            self.sessions.remove(&addr);
            self.events.push(RakEvent::Disconnected(addr));
        }
        for s in self.sessions.values_mut() {
            s.splits
                .retain(|(_, sp)| now.duration_since(sp.created) < SESSION_TIMEOUT);
            if s.connected && now.duration_since(s.last_ping) >= CONNECTED_PING_INTERVAL {
                s.send_connected_ping();
            }
        }
        self.global.sessions = self.sessions.len();
        self.flush();
    }
}

#[inline]
fn read_u24(data: &[u8], pos: usize) -> u32 {
    protocol::read_u24(data, pos)
}

/// Flushes any pending ACK/NACK sets for a session into datagrams and updates
/// both session and global counters.
fn drain_ack_datagrams(
    session: &mut Session,
    global: &mut RakGlobalStats,
    out: &mut Vec<(SocketAddr, Arc<[u8]>)>,
    addr: SocketAddr,
) {
    for (packet_id, is_ack) in [(ACK_DATAGRAM_ID, true), (NACK_DATAGRAM_ID, false)] {
        let set = if is_ack {
            &session.acks
        } else {
            &session.nacks
        };
        if set.is_empty() {
            continue;
        }
        let data = encode_ack_packet(packet_id, set);
        let len = data.len() as u64;
        record_outbound(session, global, len);
        out.push((addr, Arc::<[u8]>::from(data)));
        if is_ack {
            session.acks.clear();
        } else {
            session.nacks.clear();
        }
    }
}

/// Accounts for one outbound packet on both the session and global counters.
fn record_outbound(session: &mut Session, global: &mut RakGlobalStats, bytes: u64) {
    session.bytes_out += bytes;
    session.packets_out += 1;
    global.bytes_out += bytes;
    global.packets_out += 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};

    fn xorshift64(state: &mut u64) -> u64 {
        let mut x = *state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *state = x;
        x
    }

    #[test]
    fn handle_datagram_never_panics() {
        let mut rak = RakNet::new(1, "MCPE;PureLegacy;113;1.1.5;0;20;1;world;Survival".into());
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 19132);
        let mut rng = 0xdead_beef_cafe_babeu64;
        for len in 0..=512usize {
            let mut data = vec![0u8; len];
            for b in &mut data {
                *b = xorshift64(&mut rng) as u8;
            }
            rak.handle_datagram(&data, addr);
            let _ = rak.drain_events();
            let _ = rak.flush_out();
        }
        for _ in 0..3000 {
            let len = (xorshift64(&mut rng) % 2048) as usize;
            let mut data = vec![0u8; len];
            for b in &mut data {
                *b = xorshift64(&mut rng) as u8;
            }
            // Vary address to exercise session map
            let port = 10000 + (xorshift64(&mut rng) % 16) as u16;
            let a = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
            rak.handle_datagram(&data, a);
            let _ = rak.drain_events();
            let _ = rak.flush_out();
        }
    }
}
