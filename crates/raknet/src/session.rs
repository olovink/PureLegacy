//! Per-peer RakNet session state.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Multiplier used by the 64-bit integer hash.
const HASH_MULTIPLIER: u64 = 0x517c_c1b7_2722_0a95;
/// Rotation applied to the hash state before mixing in new bits.
const HASH_ROTATION: u32 = 5;

#[derive(Default)]
pub(crate) struct IntHasher(u64);

impl IntHasher {
    #[inline]
    fn mix(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(HASH_ROTATION) ^ value).wrapping_mul(HASH_MULTIPLIER);
    }
}

impl Hasher for IntHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.mix(b as u64);
        }
    }
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.mix(i as u64);
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.mix(i as u64);
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.mix(i);
    }
}

pub(crate) type IntMap<K, V> = HashMap<K, V, BuildHasherDefault<IntHasher>>;

use crate::ack::AckSet;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::ids::{
    GAME_BATCH_PACKET_ID, ID_CONNECTED_PING, ID_CONNECTED_PONG, ID_CONNECTION_REQUEST,
    ID_CONNECTION_REQUEST_ACCEPTED, ID_DISCONNECTION_NOTIFICATION, ID_NEW_INCOMING_CONNECTION,
    MIN_GAME_PACKET_ID,
};
use crate::protocol::{
    encode_frame_into, now_ms, parse_frame, write_address, Frame, Writer, ADDRESS_FAMILY_IPV4,
    DATAGRAM_HEADER_LEN, DEFAULT_ORDER_CHANNEL, DEFAULT_RTO_MS, MAX_ACK_SET, MAX_FRAME_PAYLOAD,
    MAX_MESSAGE_PAYLOAD, MAX_ORDERED_QUEUE, MAX_ORDER_CHANNELS, MAX_QUEUED_FRAMES, MAX_RECOVERY,
    MAX_RELIABLE_SEEN, MAX_RTO_MS, MAX_SEEN_SEQS, MAX_SPLIT_COUNT, MAX_SPLIT_SIZE, MIN_RTO_MS,
};

const MAX_FRAME_POOL: usize = 64;
const MIN_SESSION_MTU: usize = 400;
const MAX_SESSION_MTU: usize = 1492;
const INITIAL_DATAGRAM_BUFFER_CAPACITY: usize = MAX_SESSION_MTU;
const INITIAL_FRAME_BUFFER_CAPACITY: usize = 128;
const SESSION_SEQUENCE_GAP_LIMIT: u32 = 1024;
const RTO_SMOOTHING_ALPHA: f64 = 0.125;
const RTO_SMOOTHING_BETA: f64 = 0.25;
const RTT_VARIANCE_MULTIPLIER: f64 = 4.0;
const BITS_PER_WINDOW_WORD: usize = u64::BITS as usize;

/// Per-datagram overhead reserved when splitting a payload into frames.
const FRAME_MTU_OVERHEAD: usize = 60;
/// Smallest frame payload allowed regardless of the negotiated MTU.
const MIN_FRAME_PAYLOAD: usize = 64;
/// Initial RTT variance is half of the first sample.
const INITIAL_RTT_VARIANCE_RATIO: f64 = 0.5;
/// RTT samples above this value are treated as implausible and ignored.
const MAX_RTT_SAMPLE_MS: f64 = 60_000.0;
/// Number of payload bytes shown in debug previews.
const PAYLOAD_PREVIEW_LEN: usize = 32;
/// Capacity hint for a connection-accepted reply.
const CONNECTION_REQUEST_ACCEPTED_CAPACITY: usize = 200;
/// Length of an encoded i64 timestamp used by ping/pong payloads.
const TIMESTAMP_LEN: usize = 8;
/// Minimum length of a connection request payload.
const CONNECTION_REQUEST_MIN_LEN: usize = 17;
/// Offset of the ping timestamp inside a connection request.
const CONNECTION_REQUEST_PING_TIME_OFFSET: usize = 9;
/// Length of a connected-ping packet.
const CONNECTED_PING_LEN: usize = 9;
/// Offset of the timestamp inside a connected-ping packet.
const CONNECTED_PING_TIME_OFFSET: usize = 1;
/// Length of a connected-pong packet.
const CONNECTED_PONG_LEN: usize = 17;
/// Offset of the echoed ping timestamp inside a connected-pong packet.
const CONNECTED_PONG_PING_TIME_OFFSET: usize = 1;
/// Number of system addresses advertised in a connection-accepted reply.
const SYSTEM_ADDRESS_COUNT: usize = 20;
/// Index of the local system address in the address table.
const SYSTEM_INDEX: usize = 0;
/// Length of an encoded IPv4 address.
const IPV4_LEN: usize = 4;
const LOCALHOST_IPV4: [u8; IPV4_LEN] = [127, 0, 0, 1];
const UNSPECIFIED_IPV4: [u8; IPV4_LEN] = [0, 0, 0, 0];

use crate::reliability::{is_ordered, is_reliable, is_sequenced, RELIABILITY_UNRELIABLE};
use crate::RakEvent;

pub(crate) struct SplitAssembly {
    pub count: u32,
    pub parts: Vec<Option<Vec<u8>>>,
    pub created: Instant,
}

pub(crate) struct Recovery {
    pub data: Arc<[u8]>,
    pub sent: Instant,
    pub attempts: u8,
}

pub(crate) struct RecoveryRing {
    slots: Vec<Option<Recovery>>,
    base: u32,
    count: usize,
}

impl RecoveryRing {
    pub fn with_capacity(cap: usize) -> Self {
        let cap = cap.max(1);
        let mut slots = Vec::with_capacity(cap);
        slots.resize_with(cap, || None);
        Self {
            slots,
            base: 0,
            count: 0,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.count
    }

    #[inline]
    fn cap(&self) -> u32 {
        self.slots.len() as u32
    }

    #[inline]
    fn slot_idx(&self, seq: u32) -> usize {
        (seq % self.cap()) as usize
    }

    fn in_window(&self, seq: u32) -> bool {
        seq.wrapping_sub(self.base) < self.cap()
    }

    pub fn insert(&mut self, seq: u32, rec: Recovery) {
        if self.count == 0 {
            self.base = seq;
        } else {
            let delta = seq.wrapping_sub(self.base);
            if delta >= self.cap() {
                // Too far ahead; advance base to make room
                let new_base = seq.wrapping_sub(self.cap() - 1);
                self.advance_base(new_base);
            } else if self.base.wrapping_sub(seq) <= self.cap() {
                // Too old, ignore
                return;
            }
        }
        let idx = self.slot_idx(seq);
        if self.slots[idx].is_none() {
            self.count += 1;
        }
        self.slots[idx] = Some(rec);
    }

    pub fn remove(&mut self, seq: u32) -> Option<Recovery> {
        if self.count == 0 || !self.in_window(seq) {
            return None;
        }
        let idx = self.slot_idx(seq);
        let rec = self.slots[idx].take();
        if rec.is_some() {
            self.count -= 1;
            if seq == self.base {
                self.advance_base_to_next();
            }
        }
        rec
    }

    pub fn get_mut(&mut self, seq: u32) -> Option<&mut Recovery> {
        if !self.in_window(seq) {
            return None;
        }
        let idx = self.slot_idx(seq);
        self.slots[idx].as_mut()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Recovery> {
        let remaining = self.count;
        self.slots
            .iter_mut()
            .filter_map(|s| s.as_mut())
            .take(remaining)
    }

    pub fn retain<F: FnMut(&Recovery) -> bool>(&mut self, mut f: F) {
        let mut remaining = self.count;
        for slot in self.slots.iter_mut() {
            if remaining == 0 {
                break;
            }
            let drop_it = match slot.as_ref() {
                Some(r) => {
                    remaining -= 1;
                    !f(r)
                }
                None => false,
            };
            if drop_it {
                *slot = None;
                self.count -= 1;
            }
        }
        self.advance_base_to_next();
    }

    pub fn remove_oldest(&mut self) -> Option<Recovery> {
        if self.count == 0 {
            return None;
        }
        let cap = self.cap();
        for _ in 0..cap {
            let idx = self.slot_idx(self.base);
            if let Some(rec) = self.slots[idx].take() {
                self.count -= 1;
                self.base = self.base.wrapping_add(1);
                self.advance_base_to_next();
                return Some(rec);
            }
            self.base = self.base.wrapping_add(1);
        }
        None
    }

    fn advance_base(&mut self, new_base: u32) {
        if self.count == 0 {
            self.base = new_base;
            return;
        }
        let shift = new_base.wrapping_sub(self.base);
        if shift >= self.cap() {
            for s in self.slots.iter_mut() {
                *s = None;
            }
            self.count = 0;
            self.base = new_base;
            return;
        }
        let mut s = self.base;
        while s != new_base {
            let idx = self.slot_idx(s);
            if self.slots[idx].take().is_some() {
                self.count -= 1;
            }
            s = s.wrapping_add(1);
        }
        self.base = new_base;
        self.advance_base_to_next();
    }

    fn advance_base_to_next(&mut self) {
        if self.count == 0 {
            return;
        }
        let cap = self.cap();
        for _ in 0..cap {
            let idx = self.slot_idx(self.base);
            if self.slots[idx].is_some() {
                return;
            }
            self.base = self.base.wrapping_add(1);
        }
    }
}

#[derive(Clone)]
pub(crate) struct SeqWindow {
    bits: Vec<u64>,
    size: u32,
    base: u32,
}

impl SeqWindow {
    pub fn new(size: u32) -> Self {
        let words = (size as usize).div_ceil(BITS_PER_WINDOW_WORD);
        Self {
            bits: vec![0; words],
            size,
            base: 0,
        }
    }

    #[inline]
    fn mask_idx(&self, seq: u32) -> (usize, u64) {
        let idx = (seq % self.size) as usize;
        (
            idx / BITS_PER_WINDOW_WORD,
            1u64 << (idx % BITS_PER_WINDOW_WORD),
        )
    }

    pub fn set_base(&mut self, base: u32) {
        self.base = base;
    }

    pub fn contains(&self, seq: u32) -> bool {
        if seq.wrapping_sub(self.base) >= self.size {
            return false;
        }
        let (w, m) = self.mask_idx(seq);
        (self.bits[w] & m) != 0
    }

    /// Inserts seq. Returns true if newly inserted, false if already seen or too old.
    pub fn insert(&mut self, seq: u32) -> bool {
        let delta = seq.wrapping_sub(self.base);
        if delta >= self.size {
            // If seq is behind the window, ignore it.
            if self.base.wrapping_sub(seq) <= self.size {
                return false;
            }
            // Advance window forward so seq fits at the high end.
            let new_base = seq.wrapping_sub(self.size - 1);
            self.advance_to(new_base);
        }
        let (w, m) = self.mask_idx(seq);
        if (self.bits[w] & m) != 0 {
            return false;
        }
        self.bits[w] |= m;
        true
    }

    fn advance_to(&mut self, new_base: u32) {
        let shift = new_base.wrapping_sub(self.base);
        if shift >= self.size {
            self.bits.fill(0);
            self.base = new_base;
            return;
        }
        // Clear slots for [base, new_base)
        let mut s = self.base;
        while s != new_base {
            let (w, m) = self.mask_idx(s);
            self.bits[w] &= !m;
            s = s.wrapping_add(1);
        }
        self.base = new_base;
    }

    pub fn retain_from(&mut self, low: u32) {
        let delta = low.wrapping_sub(self.base);
        if delta == 0 || delta >= self.size {
            return;
        }
        self.advance_to(low);
    }
}

pub(crate) struct Session {
    pub addr: SocketAddr,
    pub mtu: usize,
    pub connected: bool,
    pub last_recv: Instant,
    pub last_ping: Instant,
    pub recv_highest: Option<u32>,
    pub seen_seqs: SeqWindow,
    pub acks: AckSet,
    pub nacks: AckSet,
    pub reliable_seen: SeqWindow,
    pub ordered_recv: [u32; MAX_ORDER_CHANNELS],
    pub ordered_queue: IntMap<(u8, u32), Vec<u8>>,
    pub sequenced_recv: [u32; MAX_ORDER_CHANNELS],
    pub splits: Vec<(u16, SplitAssembly)>,
    pub send_seq: u32,
    pub send_message: u32,
    pub send_order: [u32; MAX_ORDER_CHANNELS],
    pub split_id: u16,
    pub frames: Vec<Vec<u8>>,
    pub frame_pool: Vec<Vec<u8>>,
    pub dg_scratch: Vec<u8>,
    pub recovery: RecoveryRing,
    pub srtt_ms: f64,
    pub rttvar_ms: f64,
    pub rto: Duration,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub packets_in: u64,
    pub packets_out: u64,
    pub retransmits: u64,
    pub dropped_frames: u64,
}

impl Session {
    pub fn new(addr: SocketAddr, mtu: usize) -> Self {
        Self {
            addr,
            mtu: mtu.clamp(MIN_SESSION_MTU, MAX_SESSION_MTU),
            connected: false,
            last_recv: Instant::now(),
            last_ping: Instant::now(),
            recv_highest: None,
            seen_seqs: SeqWindow::new(MAX_SEEN_SEQS as u32),
            acks: AckSet::new(),
            nacks: AckSet::new(),
            reliable_seen: SeqWindow::new(MAX_RELIABLE_SEEN as u32),
            ordered_recv: [0; MAX_ORDER_CHANNELS],
            ordered_queue: IntMap::default(),
            sequenced_recv: [0; MAX_ORDER_CHANNELS],
            splits: Vec::new(),
            send_seq: 0,
            send_message: 0,
            send_order: [0; MAX_ORDER_CHANNELS],
            split_id: 0,
            frames: Vec::new(),
            frame_pool: Vec::new(),
            dg_scratch: Vec::with_capacity(INITIAL_DATAGRAM_BUFFER_CAPACITY),
            recovery: RecoveryRing::with_capacity(MAX_RECOVERY),
            srtt_ms: DEFAULT_RTO_MS as f64,
            rttvar_ms: 0.0,
            rto: Duration::from_millis(DEFAULT_RTO_MS),
            bytes_in: 0,
            bytes_out: 0,
            packets_in: 0,
            packets_out: 0,
            retransmits: 0,
            dropped_frames: 0,
        }
    }

    pub fn update_rto(&mut self, sample_ms: f64) {
        if self.srtt_ms == 0.0 {
            self.srtt_ms = sample_ms;
            self.rttvar_ms = sample_ms * INITIAL_RTT_VARIANCE_RATIO;
        } else {
            self.rttvar_ms = (1.0 - RTO_SMOOTHING_BETA) * self.rttvar_ms
                + RTO_SMOOTHING_BETA * (self.srtt_ms - sample_ms).abs();
            self.srtt_ms =
                (1.0 - RTO_SMOOTHING_ALPHA) * self.srtt_ms + RTO_SMOOTHING_ALPHA * sample_ms;
        }
        let rto_ms = (self.srtt_ms + (RTT_VARIANCE_MULTIPLIER * self.rttvar_ms))
            .clamp(MIN_RTO_MS as f64, MAX_RTO_MS as f64);
        self.rto = Duration::from_millis(rto_ms as u64);
    }

    pub fn on_datagram_seq(&mut self, seq: u32) {
        if self.acks.len() < MAX_ACK_SET {
            self.acks.insert(seq);
        }
        if !self.seen_seqs.insert(seq) {
            return;
        }
        self.nacks.remove(seq);
        match self.recv_highest {
            None => {
                self.recv_highest = Some(seq);
                self.seen_seqs
                    .set_base(seq.saturating_sub(MAX_SEEN_SEQS as u32 / 2));
            }
            Some(h) if seq > h => {
                if seq > h + 1 && seq - h < SESSION_SEQUENCE_GAP_LIMIT {
                    for m in (h + 1)..seq {
                        if !self.seen_seqs.contains(m) && self.nacks.len() < MAX_ACK_SET {
                            self.nacks.insert(m);
                        }
                    }
                }
                self.recv_highest = Some(seq);
                let low = seq.saturating_sub((MAX_SEEN_SEQS / 2) as u32);
                self.seen_seqs.retain_from(low);
            }
            _ => {}
        }
    }

    #[inline]
    pub(crate) fn take_frame_buf(&mut self) -> Vec<u8> {
        self.frame_pool
            .pop()
            .unwrap_or_else(|| Vec::with_capacity(INITIAL_FRAME_BUFFER_CAPACITY))
    }

    #[inline]
    pub(crate) fn recycle_frame_buf(&mut self, mut buf: Vec<u8>) {
        if self.frame_pool.len() < MAX_FRAME_POOL {
            buf.clear();
            self.frame_pool.push(buf);
        }
    }

    fn push_frame(&mut self, frame: Vec<u8>) {
        if self.frames.len() >= MAX_QUEUED_FRAMES {
            self.dropped_frames += 1;
            self.recycle_frame_buf(frame);
            return;
        }
        self.frames.push(frame);
    }

    /// Queue a payload for sending. Returns `false` if it could not be queued
    /// (too large, or not enough frame capacity) — caller must retry later.
    /// Never partially queues a split message.
    pub fn queue(&mut self, payload: &[u8], reliability: u8) -> bool {
        if payload.len() > MAX_MESSAGE_PAYLOAD {
            self.dropped_frames += 1;
            return false;
        }
        let max = self
            .mtu
            .saturating_sub(FRAME_MTU_OVERHEAD)
            .clamp(MIN_FRAME_PAYLOAD, MAX_FRAME_PAYLOAD);
        let frame_count = if payload.len() > max {
            payload.len().div_ceil(max)
        } else {
            1
        };
        if frame_count as u32 > MAX_SPLIT_SIZE {
            self.dropped_frames += 1;
            return false;
        }
        // Do not queue if we can't fit the whole message; dropping mid-split
        // corrupts delivery and silently loses data.
        if self.frames.len() + frame_count > MAX_QUEUED_FRAMES {
            return false;
        }

        let order_index = if is_ordered(reliability) {
            let i = self.send_order[DEFAULT_ORDER_CHANNEL as usize];
            self.send_order[DEFAULT_ORDER_CHANNEL as usize] = i.wrapping_add(1);
            Some(i)
        } else {
            None
        };
        if payload.len() > max {
            let split_id = self.split_id;
            self.split_id = self.split_id.wrapping_add(1);
            let count = frame_count as u32;
            for (index, chunk) in payload.chunks(max).enumerate() {
                let mi = if is_reliable(reliability) {
                    let m = self.send_message;
                    self.send_message = self.send_message.wrapping_add(1);
                    Some(m)
                } else {
                    None
                };
                let mut buf = self.take_frame_buf();
                encode_frame_into(
                    &mut buf,
                    reliability,
                    mi,
                    None,
                    order_index,
                    Some((count, split_id, index as u32)),
                    chunk,
                );
                self.push_frame(buf);
            }
        } else {
            let mi = if is_reliable(reliability) {
                let m = self.send_message;
                self.send_message = self.send_message.wrapping_add(1);
                Some(m)
            } else {
                None
            };
            let mut buf = self.take_frame_buf();
            encode_frame_into(&mut buf, reliability, mi, None, order_index, None, payload);
            self.push_frame(buf);
        }
        true
    }

    pub fn handle_frame(&mut self, frame: Frame, events: &mut Vec<RakEvent>) {
        if is_reliable(frame.reliability) {
            if let Some(mi) = frame.message_index {
                if !self.reliable_seen.insert(mi) {
                    return;
                }
                let low = mi.saturating_sub((MAX_RELIABLE_SEEN / 2) as u32);
                self.reliable_seen.retain_from(low);
            }
        }

        let payload = if let Some((count, id, index)) = frame.split {
            if count == 0 || count > MAX_SPLIT_SIZE || index >= count {
                return;
            }
            let pos = self.splits.iter().position(|(sid, _)| *sid == id);
            let pos = match pos {
                Some(p) => p,
                None => {
                    if self.splits.len() >= MAX_SPLIT_COUNT {
                        return;
                    }
                    self.splits.push((
                        id,
                        SplitAssembly {
                            count,
                            parts: vec![None; count as usize],
                            created: Instant::now(),
                        },
                    ));
                    self.splits.len() - 1
                }
            };
            let a = &mut self.splits[pos].1;
            if a.count != count {
                return;
            }
            let idx = index as usize;
            if idx >= a.parts.len() {
                return;
            }
            a.parts[idx] = Some(frame.payload);
            if a.parts.iter().any(|p| p.is_none()) {
                return;
            }
            let mut buf = Vec::new();
            for p in a.parts.iter() {
                match p {
                    Some(part) => buf.extend_from_slice(part),
                    None => return,
                }
            }
            self.splits.swap_remove(pos);
            buf
        } else {
            frame.payload
        };

        if payload.len() > MAX_MESSAGE_PAYLOAD {
            return;
        }

        if payload.first() == Some(&GAME_BATCH_PACKET_ID) {
            let preview_len = payload.len().min(PAYLOAD_PREVIEW_LEN);
            let mut hex = String::with_capacity(preview_len * 2);
            for b in &payload[..preview_len] {
                use std::fmt::Write as _;
                let _ = write!(&mut hex, "{:02x}", b);
            }
            tracing::debug!(
                addr = %self.addr,
                payload_len = payload.len(),
                reliability = frame.reliability,
                message_index = ?frame.message_index,
                sequence_index = ?frame.sequence_index,
                order_index = ?frame.order_index,
                order_channel = frame.order_channel,
                split = ?frame.split,
                preview_hex = %hex,
                "raknet delivering game batch"
            );
        }

        if is_ordered(frame.reliability) {
            let ch = frame.order_channel as usize;
            if ch >= MAX_ORDER_CHANNELS {
                return;
            }
            let order = frame.order_index.unwrap_or(0);
            let expected = self.ordered_recv[ch];
            if order == expected {
                self.deliver(&payload, events);
                self.ordered_recv[ch] = order.wrapping_add(1);
                loop {
                    let next = self.ordered_recv[ch];
                    if let Some(q) = self.ordered_queue.remove(&(ch as u8, next)) {
                        self.deliver(&q, events);
                        self.ordered_recv[ch] = next.wrapping_add(1);
                    } else {
                        break;
                    }
                }
            } else if order > expected && self.ordered_queue.len() < MAX_ORDERED_QUEUE {
                self.ordered_queue.insert((ch as u8, order), payload);
            }
        } else if is_sequenced(frame.reliability) {
            let ch = frame.order_channel as usize;
            if ch >= MAX_ORDER_CHANNELS {
                return;
            }
            let seq = frame.sequence_index.unwrap_or(0);
            if seq < self.sequenced_recv[ch] {
                return;
            }
            self.sequenced_recv[ch] = seq.wrapping_add(1);
            self.deliver(&payload, events);
        } else {
            self.deliver(&payload, events);
        }
    }

    pub fn deliver(&mut self, payload: &[u8], events: &mut Vec<RakEvent>) {
        if payload.is_empty() {
            return;
        }
        let id = payload[0];
        if !self.connected {
            match id {
                ID_CONNECTION_REQUEST => self.handle_connection_request(payload),
                ID_NEW_INCOMING_CONNECTION => {
                    self.connected = true;
                    self.send_connected_ping();
                    events.push(RakEvent::Connected(self.addr));
                }
                ID_DISCONNECTION_NOTIFICATION => events.push(RakEvent::Disconnected(self.addr)),
                ID_CONNECTED_PING => self.handle_connected_ping(payload),
                _ => {}
            }
            return;
        }
        match id {
            ID_CONNECTED_PING => self.handle_connected_ping(payload),
            ID_CONNECTED_PONG => self.handle_connected_pong(payload),
            ID_DISCONNECTION_NOTIFICATION => events.push(RakEvent::Disconnected(self.addr)),
            _ if id >= MIN_GAME_PACKET_ID => {
                events.push(RakEvent::Packet(self.addr, payload.to_vec()))
            }
            _ => {}
        }
    }

    fn handle_connection_request(&mut self, payload: &[u8]) {
        if payload.len() < CONNECTION_REQUEST_MIN_LEN {
            return;
        }
        let ping_time = i64::from_be_bytes(
            payload[CONNECTION_REQUEST_PING_TIME_OFFSET
                ..CONNECTION_REQUEST_PING_TIME_OFFSET + TIMESTAMP_LEN]
                .try_into()
                .unwrap_or([0; 8]),
        );
        let mut w = Writer::with_capacity(CONNECTION_REQUEST_ACCEPTED_CAPACITY);
        w.u8(ID_CONNECTION_REQUEST_ACCEPTED);
        write_address(&mut w, self.addr);
        w.u16_be(0);
        for i in 0..SYSTEM_ADDRESS_COUNT {
            let ip = if i == SYSTEM_INDEX {
                LOCALHOST_IPV4
            } else {
                UNSPECIFIED_IPV4
            };
            w.u8(ADDRESS_FAMILY_IPV4).bytes(&ip).u16_be(0);
        }
        w.i64_be(ping_time).i64_be(now_ms());
        self.queue(&w.into_vec(), RELIABILITY_UNRELIABLE);
    }

    pub(crate) fn send_connected_ping(&mut self) {
        let mut w = Writer::with_capacity(CONNECTED_PING_LEN);
        w.u8(ID_CONNECTED_PING).i64_be(now_ms());
        self.queue(&w.into_vec(), RELIABILITY_UNRELIABLE);
        self.last_ping = Instant::now();
    }

    fn handle_connected_ping(&mut self, payload: &[u8]) {
        if payload.len() < CONNECTED_PING_LEN {
            return;
        }
        let ping = i64::from_be_bytes(
            payload[CONNECTED_PING_TIME_OFFSET..CONNECTED_PING_TIME_OFFSET + TIMESTAMP_LEN]
                .try_into()
                .unwrap_or([0; 8]),
        );
        let mut w = Writer::with_capacity(CONNECTED_PONG_LEN);
        w.u8(ID_CONNECTED_PONG).i64_be(ping).i64_be(now_ms());
        self.queue(&w.into_vec(), RELIABILITY_UNRELIABLE);
    }

    fn handle_connected_pong(&mut self, payload: &[u8]) {
        if payload.len() < CONNECTED_PONG_LEN {
            return;
        }
        let ping_time = i64::from_be_bytes(
            payload
                [CONNECTED_PONG_PING_TIME_OFFSET..CONNECTED_PONG_PING_TIME_OFFSET + TIMESTAMP_LEN]
                .try_into()
                .unwrap_or([0; 8]),
        );
        let now = now_ms();
        let rtt = (now - ping_time).max(0) as f64;
        if rtt > 0.0 && rtt < MAX_RTT_SAMPLE_MS {
            self.update_rto(rtt);
        }
    }

    pub fn handle_datagram_frames(&mut self, data: &[u8], events: &mut Vec<RakEvent>) {
        let mut pos = DATAGRAM_HEADER_LEN;
        while pos < data.len() {
            match parse_frame(data, &mut pos) {
                Some(f) => self.handle_frame(f, events),
                None => break,
            }
        }
    }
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
    fn handle_datagram_frames_never_panics() {
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 19132);
        let mut rng = 0x1234_5678_9abc_def0u64;
        for len in 0..=512usize {
            let mut s = Session::new(addr, 1400);
            let mut data = vec![0u8; len];
            for b in &mut data {
                *b = xorshift64(&mut rng) as u8;
            }
            let mut events = Vec::new();
            s.handle_datagram_frames(&data, &mut events);
        }
        for _ in 0..2000 {
            let mut s = Session::new(addr, 1400);
            let len = (xorshift64(&mut rng) % 4096) as usize;
            let mut data = vec![0u8; len];
            for b in &mut data {
                *b = xorshift64(&mut rng) as u8;
            }
            let mut events = Vec::new();
            s.handle_datagram_frames(&data, &mut events);
            // Exercise queue/flush paths on the same session.
            let payload_len = (xorshift64(&mut rng) % 256) as usize;
            let mut payload = vec![0u8; payload_len];
            for b in &mut payload {
                *b = xorshift64(&mut rng) as u8;
            }
            let rel = (xorshift64(&mut rng) % 8) as u8;
            let _ = s.queue(&payload, rel);
        }
    }

    #[test]
    fn handle_frame_never_panics() {
        let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 19132);
        let mut rng = 0xfedc_ba98_7654_3210u64;
        for _ in 0..3000 {
            let mut s = Session::new(addr, 1400);
            let len = (xorshift64(&mut rng) % 1024) as usize;
            let mut payload = vec![0u8; len];
            for b in &mut payload {
                *b = xorshift64(&mut rng) as u8;
            }
            let frame = Frame {
                reliability: (xorshift64(&mut rng) % 8) as u8,
                message_index: Some(xorshift64(&mut rng) as u32),
                sequence_index: Some(xorshift64(&mut rng) as u32),
                order_index: Some(xorshift64(&mut rng) as u32),
                order_channel: (xorshift64(&mut rng) % 32) as u8,
                split: if xorshift64(&mut rng) & 1 == 0 {
                    Some((
                        xorshift64(&mut rng) as u32,
                        (xorshift64(&mut rng) % 512) as u16,
                        xorshift64(&mut rng) as u32,
                    ))
                } else {
                    None
                },
                payload,
            };
            let mut events = Vec::new();
            s.handle_frame(frame, &mut events);
        }
    }
}
