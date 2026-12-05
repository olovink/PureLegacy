//! RakNet protocol primitives and frame codec.

use std::net::SocketAddr;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::reliability::{is_reliable, is_seq_or_ord, is_sequenced};

pub const MAGIC: [u8; 16] = [
    0x00, 0xff, 0xff, 0x00, 0xfe, 0xfe, 0xfe, 0xfe, 0xfd, 0xfd, 0xfd, 0xfd, 0x12, 0x34, 0x56, 0x78,
];
pub const RAKNET_PROTOCOL: u8 = 6;

pub const MAX_SPLIT_SIZE: u32 = 128;
pub const MAX_SPLIT_COUNT: usize = 4;
pub const MAX_ORDERED_QUEUE: usize = 1024;
pub const MAX_RECOVERY: usize = 2048;
pub const MAX_QUEUED_FRAMES: usize = 2048;
pub const MAX_FRAME_PAYLOAD: usize = 1400;
pub const MAX_FRAME_PARSE_PAYLOAD: usize = 16 * 1024;
pub const MAX_ACK_SET: usize = 4096;
pub const MAX_RELIABLE_SEEN: usize = 32768;
pub const MAX_SEEN_SEQS: usize = 4096;
pub const MAX_ORDER_CHANNELS: usize = 32;

pub const DEFAULT_RTO_MS: u64 = 300;
pub const MIN_RTO_MS: u64 = 50;
pub const MAX_RTO_MS: u64 = 2000;

#[derive(Default, Clone)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            buf: Vec::with_capacity(cap),
        }
    }
    pub fn len(&self) -> usize {
        self.buf.len()
    }
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.buf.push(v);
        self
    }
    pub fn bytes(&mut self, v: &[u8]) -> &mut Self {
        self.buf.extend_from_slice(v);
        self
    }
    pub fn u16_be(&mut self, v: u16) -> &mut Self {
        self.buf.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn u24_le(&mut self, v: u32) -> &mut Self {
        self.buf.push(v as u8);
        self.buf.push((v >> 8) as u8);
        self.buf.push((v >> 16) as u8);
        self
    }
    pub fn u32_be(&mut self, v: u32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn i64_be(&mut self, v: i64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }
}

#[inline]
pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[inline]
pub fn read_u24(data: &[u8], pos: usize) -> u32 {
    (data[pos] as u32) | ((data[pos + 1] as u32) << 8) | ((data[pos + 2] as u32) << 16)
}

pub struct Frame {
    pub reliability: u8,
    pub message_index: Option<u32>,
    pub sequence_index: Option<u32>,
    pub order_index: Option<u32>,
    pub order_channel: u8,
    pub split: Option<(u32, u16, u32)>,
    pub payload: Vec<u8>,
}

pub fn encode_frame_into(
    out: &mut Vec<u8>,
    reliability: u8,
    message_index: Option<u32>,
    sequence_index: Option<u32>,
    order_index: Option<u32>,
    split: Option<(u32, u16, u32)>,
    payload: &[u8],
) {
    out.clear();
    out.reserve(payload.len() + 24);
    let mut flags = reliability << 5;
    if split.is_some() {
        flags |= 0x10;
    }
    out.push(flags);
    out.extend_from_slice(&((payload.len() * 8) as u16).to_be_bytes());
    if is_reliable(reliability) {
        let v = message_index.unwrap_or(0);
        out.push(v as u8);
        out.push((v >> 8) as u8);
        out.push((v >> 16) as u8);
    }
    if is_sequenced(reliability) {
        let v = sequence_index.unwrap_or(0);
        out.push(v as u8);
        out.push((v >> 8) as u8);
        out.push((v >> 16) as u8);
    }
    if is_seq_or_ord(reliability) {
        let v = order_index.unwrap_or(0);
        out.push(v as u8);
        out.push((v >> 8) as u8);
        out.push((v >> 16) as u8);
        out.push(0);
    }
    if let Some((count, id, index)) = split {
        out.extend_from_slice(&count.to_be_bytes());
        out.extend_from_slice(&id.to_be_bytes());
        out.extend_from_slice(&index.to_be_bytes());
    }
    out.extend_from_slice(payload);
}

pub fn encode_frame(
    reliability: u8,
    message_index: Option<u32>,
    sequence_index: Option<u32>,
    order_index: Option<u32>,
    split: Option<(u32, u16, u32)>,
    payload: &[u8],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 24);
    encode_frame_into(
        &mut out,
        reliability,
        message_index,
        sequence_index,
        order_index,
        split,
        payload,
    );
    out
}

pub fn parse_frame(data: &[u8], pos: &mut usize) -> Option<Frame> {
    let start = *pos;
    if data.len() < start + 3 {
        return None;
    }
    let flags = data[start];
    let reliability = (flags >> 5) & 0x07;
    let has_split = flags & 0x10 != 0;
    let bit_len = u16::from_be_bytes([data[start + 1], data[start + 2]]) as usize;
    let length = bit_len.div_ceil(8);
    if length > MAX_FRAME_PARSE_PAYLOAD {
        return None;
    }
    let mut p = start + 3;

    let message_index = if is_reliable(reliability) {
        if data.len() < p + 3 {
            return None;
        }
        let v = read_u24(data, p);
        p += 3;
        Some(v)
    } else {
        None
    };
    let sequence_index = if is_sequenced(reliability) {
        if data.len() < p + 3 {
            return None;
        }
        let v = read_u24(data, p);
        p += 3;
        Some(v)
    } else {
        None
    };
    let (order_index, order_channel) = if is_seq_or_ord(reliability) {
        if data.len() < p + 4 {
            return None;
        }
        let v = read_u24(data, p);
        let ch = data[p + 3];
        if (ch as usize) >= MAX_ORDER_CHANNELS {
            return None;
        }
        p += 4;
        (Some(v), ch)
    } else {
        (None, 0)
    };
    let split = if has_split {
        if data.len() < p + 10 {
            return None;
        }
        let count = u32::from_be_bytes([data[p], data[p + 1], data[p + 2], data[p + 3]]);
        let id = u16::from_be_bytes([data[p + 4], data[p + 5]]);
        let index = u32::from_be_bytes([data[p + 6], data[p + 7], data[p + 8], data[p + 9]]);
        p += 10;
        if count == 0 || count > MAX_SPLIT_SIZE || index >= count {
            return None;
        }
        Some((count, id, index))
    } else {
        None
    };
    if data.len() < p + length {
        return None;
    }
    let payload = data[p..p + length].to_vec();
    p += length;
    *pos = p;
    Some(Frame {
        reliability,
        message_index,
        sequence_index,
        order_index,
        order_channel,
        split,
        payload,
    })
}

pub fn write_address(w: &mut Writer, addr: SocketAddr) {
    match addr {
        SocketAddr::V4(v4) => {
            let o = v4.ip().octets();
            w.u8(4);
            w.bytes(&[!o[0], !o[1], !o[2], !o[3]]);
            w.u16_be(v4.port());
        }
        SocketAddr::V6(v6) => {
            w.u8(4);
            w.bytes(&[!0, !0, !0, !0]);
            w.u16_be(v6.port());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xorshift64(state: &mut u64) -> u64 {
        let mut x = *state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *state = x;
        x
    }

    #[test]
    fn parse_frame_never_panics() {
        let mut rng = 0xa5a5_5a5a_1234_5678u64;
        for len in 0..=512usize {
            let mut buf = vec![0u8; len];
            for b in &mut buf {
                *b = xorshift64(&mut rng) as u8;
            }
            let mut pos = 0usize;
            let _ = parse_frame(&buf, &mut pos);
        }
        for _ in 0..3000 {
            let len = (xorshift64(&mut rng) % 2048) as usize;
            let mut buf = vec![0u8; len];
            for b in &mut buf {
                *b = xorshift64(&mut rng) as u8;
            }
            let mut pos = 0usize;
            while pos < buf.len() {
                let before = pos;
                let _ = parse_frame(&buf, &mut pos);
                if pos == before {
                    break;
                }
            }
        }
    }

    #[test]
    fn frame_roundtrip() {
        let payload = vec![1u8, 2, 3, 4, 5];
        let encoded = encode_frame(3, Some(7), None, Some(9), None, &payload);
        let mut pos = 0;
        let frame = parse_frame(&encoded, &mut pos).expect("roundtrip");
        assert_eq!(frame.reliability, 3);
        assert_eq!(frame.message_index, Some(7));
        assert_eq!(frame.order_index, Some(9));
        assert_eq!(frame.payload, payload);
        assert_eq!(pos, encoded.len());
    }
}
