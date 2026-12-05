//! Minimal RakNet (protocol 6 / RakLib 0.12.x) for MCBE 1.1.5.

mod ack;
pub mod protocol;
pub mod reliability;
pub mod session;
pub mod stats;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ack::{parse_ack_records, write_ack_records};
use protocol::{write_address, Writer, MAGIC, RAKNET_PROTOCOL};
pub use reliability::{RELIABILITY_RELIABLE, RELIABILITY_RELIABLE_ORDERED, RELIABILITY_UNRELIABLE};
use session::{Recovery, Session};
pub use stats::{RakGlobalStats, RakSessionStats};

const SESSION_TIMEOUT: Duration = Duration::from_secs(30);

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
            s.queue(&[0x15], RELIABILITY_RELIABLE_ORDERED);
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

        if data[0] & 0x80 == 0 {
            if !self.sessions.contains_key(&addr) {
                self.global.offline_packets_in += 1;
                self.global.offline_bytes_in += data.len() as u64;
            }
            self.handle_offline(data, addr);
            return;
        }
        let flags = data[0];
        if flags & 0x40 != 0 {
            self.handle_ack(data, addr, true);
            return;
        }
        if flags & 0x20 != 0 {
            self.handle_ack(data, addr, false);
            return;
        }
        if data.len() < 4 {
            self.global.malformed_packets += 1;
            return;
        }
        {
            let preview_len = data.len().min(64);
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
        if !session.acks.is_empty() {
            let mut w = Writer::with_capacity(16 + session.acks.len() * 4);
            w.u8(0xc0);
            write_ack_records(&mut w, &session.acks);
            let d = w.into_vec();
            session.bytes_out += d.len() as u64;
            session.packets_out += 1;
            global.bytes_out += d.len() as u64;
            global.packets_out += 1;
            out.push((addr, Arc::<[u8]>::from(d)));
            session.acks.clear();
        }
        if !session.nacks.is_empty() {
            let mut w = Writer::with_capacity(16 + session.nacks.len() * 4);
            w.u8(0xa0);
            write_ack_records(&mut w, &session.nacks);
            let d = w.into_vec();
            session.bytes_out += d.len() as u64;
            session.packets_out += 1;
            global.bytes_out += d.len() as u64;
            global.packets_out += 1;
            out.push((addr, Arc::<[u8]>::from(d)));
            session.nacks.clear();
        }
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
                            session.update_rto(sample.max(1.0));
                        }
                    }
                } else if let Some(rec) = session.recovery.get_mut(seq) {
                    if rec.attempts < 8 {
                        rec.attempts += 1;
                        rec.sent = now;
                        let resend = Arc::clone(&rec.data);
                        let len = resend.len() as u64;
                        session.bytes_out += len;
                        session.packets_out += 1;
                        session.retransmits += 1;
                        global.bytes_out += len;
                        global.packets_out += 1;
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
            0x01 | 0x02 => {
                if data.len() < 33 || data[9..25] != MAGIC[..] {
                    self.global.malformed_packets += 1;
                    return;
                }
                let time = i64::from_be_bytes(data[1..9].try_into().unwrap_or([0; 8]));
                let mut w = Writer::with_capacity(64 + self.motd.len());
                w.u8(0x1c)
                    .i64_be(time)
                    .i64_be(self.server_guid)
                    .bytes(&MAGIC);
                let b = self.motd.as_bytes();
                let l = b.len().min(u16::MAX as usize);
                w.u16_be(l as u16).bytes(&b[..l]);
                self.push_out(addr, w.into_vec());
            }
            0x05 => {
                if data.len() < 18 || data[1..17] != MAGIC[..] {
                    self.global.malformed_packets += 1;
                    return;
                }
                let proto = data[17];
                if !(6..=10).contains(&proto) {
                    let mut w = Writer::with_capacity(26);
                    w.u8(0x19)
                        .u8(RAKNET_PROTOCOL)
                        .bytes(&MAGIC)
                        .i64_be(self.server_guid);
                    self.push_out(addr, w.into_vec());
                    return;
                }
                let mtu = data.len().clamp(576, 1492) as u16;
                let mut w = Writer::with_capacity(28);
                w.u8(0x06)
                    .bytes(&MAGIC)
                    .i64_be(self.server_guid)
                    .u8(0)
                    .u16_be(mtu);
                self.push_out(addr, w.into_vec());
            }
            0x07 => {
                if data.len() < 34 || data[1..17] != MAGIC[..] {
                    self.global.malformed_packets += 1;
                    return;
                }
                let mtu = u16::from_be_bytes([data[24], data[25]]) as usize;
                let mtu = mtu.clamp(576, 1492);
                self.sessions
                    .entry(addr)
                    .and_modify(|s| {
                        s.mtu = mtu;
                        s.last_recv = Instant::now();
                    })
                    .or_insert_with(|| Session::new(addr, mtu));
                self.global.sessions = self.sessions.len();
                let mut w = Writer::with_capacity(34);
                w.u8(0x08).bytes(&MAGIC).i64_be(self.server_guid);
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
            if !session.acks.is_empty() {
                let mut w = Writer::with_capacity(16 + session.acks.len() * 4);
                w.u8(0xc0);
                write_ack_records(&mut w, &session.acks);
                let d = w.into_vec();
                session.bytes_out += d.len() as u64;
                session.packets_out += 1;
                global.bytes_out += d.len() as u64;
                global.packets_out += 1;
                out.push((*addr, Arc::<[u8]>::from(d)));
                session.acks.clear();
            }
            if !session.nacks.is_empty() {
                let mut w = Writer::with_capacity(16 + session.nacks.len() * 4);
                w.u8(0xa0);
                write_ack_records(&mut w, &session.nacks);
                let d = w.into_vec();
                session.bytes_out += d.len() as u64;
                session.packets_out += 1;
                global.bytes_out += d.len() as u64;
                global.packets_out += 1;
                out.push((*addr, Arc::<[u8]>::from(d)));
                session.nacks.clear();
            }
            if !session.frames.is_empty() {
                const MAX_DGRAMS_PER_FLUSH: usize = 24;
                let mut frames = std::mem::take(&mut session.frames);
                let mut index = 0;
                let mut sent_dgrams = 0usize;
                while index < frames.len() && sent_dgrams < MAX_DGRAMS_PER_FLUSH {
                    let seq = session.send_seq;
                    session.send_seq = session.send_seq.wrapping_add(1);
                    let dg = &mut session.dg_scratch;
                    dg.clear();
                    dg.push(0x80);
                    dg.push(seq as u8);
                    dg.push((seq >> 8) as u8);
                    dg.push((seq >> 16) as u8);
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
                    session.bytes_out += len;
                    session.packets_out += 1;
                    global.bytes_out += len;
                    global.packets_out += 1;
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
            const MAX_RESENDS_PER_FLUSH: usize = 16;
            for rec in session.recovery.iter_mut() {
                if resent >= MAX_RESENDS_PER_FLUSH {
                    break;
                }
                if rec.attempts < 8 && now.duration_since(rec.sent) > session.rto {
                    rec.attempts += 1;
                    rec.sent = now;
                    let resend = Arc::clone(&rec.data);
                    let len = resend.len() as u64;
                    session.bytes_out += len;
                    session.packets_out += 1;
                    session.retransmits += 1;
                    global.bytes_out += len;
                    global.packets_out += 1;
                    out.push((*addr, resend));
                    resent += 1;
                }
            }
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
            if s.connected && now.duration_since(s.last_ping) >= Duration::from_secs(5) {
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
