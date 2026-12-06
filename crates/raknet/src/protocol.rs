//! RakNet protocol primitives and frame codec.

use std::net::SocketAddr;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::reliability::{is_reliable, is_seq_or_ord, is_sequenced};

pub const MAGIC: [u8; 16] = [
    0x00, 0xff, 0xff, 0x00, 0xfe, 0xfe, 0xfe, 0xfe, 0xfd, 0xfd, 0xfd, 0xfd, 0x12, 0x34, 0x56, 0x78,
];
pub const RAKNET_PROTOCOL: u8 = 6;

/// Size of the magic handshake marker in bytes.
pub const MAGIC_LEN: usize = MAGIC.len();

// --- Fixed-width wire fields ---

pub const U8_LEN: usize = 1;
pub const U16_LEN: usize = 2;
pub const U24_LEN: usize = 3;
pub const U32_LEN: usize = 4;
pub const U64_LEN: usize = 8;

// --- Datagram layout ---

/// Datagram header: flag byte + 3-byte little-endian sequence number.
pub const DATAGRAM_HEADER_LEN: usize = U8_LEN + U24_LEN;
/// A datagram carrying user data.
pub const DATAGRAM_FLAG_VALID: u8 = 0x80;
/// A datagram carrying ACK records.
pub const DATAGRAM_FLAG_ACK: u8 = 0x40;
/// A datagram carrying NACK records.
pub const DATAGRAM_FLAG_NACK: u8 = 0x20;
/// Complete ACK datagram identifier.
pub const ACK_DATAGRAM_ID: u8 = DATAGRAM_FLAG_VALID | DATAGRAM_FLAG_ACK;
/// Complete NACK datagram identifier.
pub const NACK_DATAGRAM_ID: u8 = DATAGRAM_FLAG_VALID | DATAGRAM_FLAG_NACK;

// --- Frame layout ---

/// Frame header: flags byte + 2-byte big-endian bit length.
pub const FRAME_HEADER_LEN: usize = U8_LEN + U16_LEN;
/// Frame flag marking a split payload.
pub const FRAME_FLAG_SPLIT: u8 = 0x10;
/// Ordered frame trailer: 3-byte order index + 1-byte channel.
pub const ORDER_HEADER_LEN: usize = U24_LEN + U8_LEN;
/// Split frame trailer: count (u32) + id (u16) + index (u32).
pub const SPLIT_HEADER_LEN: usize = U32_LEN + U16_LEN + U32_LEN;
/// Worst-case frame header overhead, used for capacity reservations.
pub const FRAME_MAX_OVERHEAD: usize =
    FRAME_HEADER_LEN + U24_LEN + U24_LEN + ORDER_HEADER_LEN + SPLIT_HEADER_LEN;

/// Bit position of the reliability field in the frame flags byte.
pub const RELIABILITY_SHIFT: u8 = 5;
/// Mask covering the reliability field.
pub const RELIABILITY_MASK: u8 = 0x07;
/// Number of bits in a byte, used for the frame bit-length field.
const BITS_PER_BYTE: usize = 8;

/// Default order channel used for ordered traffic.
pub const DEFAULT_ORDER_CHANNEL: u8 = 0;

// --- Address encoding ---

/// Address family marker used by RakNet (IPv4).
pub const ADDRESS_FAMILY_IPV4: u8 = 4;

// --- Session limits ---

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

/// Largest payload that can be sent after splitting into frames.
pub const MAX_MESSAGE_PAYLOAD: usize = MAX_FRAME_PAYLOAD * MAX_SPLIT_SIZE as usize;

// --- Retransmission timing ---

pub const DEFAULT_RTO_MS: u64 = 300;
pub const MIN_RTO_MS: u64 = 50;
pub const MAX_RTO_MS: u64 = 2000;
/// RTT samples below this threshold are treated as noise.
pub const MIN_RTO_SAMPLE_MS: f64 = 1.0;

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
        write_u24_le(&mut self.buf, v);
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

/// Appends a 3-byte little-endian integer.
#[inline]
pub fn write_u24_le(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes()[..U24_LEN]);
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
    let mut bytes = [0u8; U32_LEN];
    bytes[..U24_LEN].copy_from_slice(&data[pos..pos + U24_LEN]);
    u32::from_le_bytes(bytes)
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
    out.reserve(payload.len() + FRAME_MAX_OVERHEAD);
    let mut flags = reliability << RELIABILITY_SHIFT;
    if split.is_some() {
        flags |= FRAME_FLAG_SPLIT;
    }
    out.push(flags);
    let bit_len = (payload.len() * BITS_PER_BYTE) as u16;
    out.extend_from_slice(&bit_len.to_be_bytes());
    if is_reliable(reliability) {
        write_u24_le(out, message_index.unwrap_or(0));
    }
    if is_sequenced(reliability) {
        write_u24_le(out, sequence_index.unwrap_or(0));
    }
    if is_seq_or_ord(reliability) {
        write_u24_le(out, order_index.unwrap_or(0));
        out.push(DEFAULT_ORDER_CHANNEL);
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
    let mut out = Vec::with_capacity(payload.len() + FRAME_MAX_OVERHEAD);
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
    if data.len() < start + FRAME_HEADER_LEN {
        return None;
    }
    let flags = data[start];
    let reliability = (flags >> RELIABILITY_SHIFT) & RELIABILITY_MASK;
    let has_split = flags & FRAME_FLAG_SPLIT != 0;
    let bit_len = u16::from_be_bytes(
        data[start + U8_LEN..start + FRAME_HEADER_LEN]
            .try_into()
            .ok()?,
    ) as usize;
    let length = bit_len.div_ceil(BITS_PER_BYTE);
    if length > MAX_FRAME_PARSE_PAYLOAD {
        return None;
    }
    let mut p = start + FRAME_HEADER_LEN;

    let message_index = if is_reliable(reliability) {
        if data.len() < p + U24_LEN {
            return None;
        }
        let v = read_u24(data, p);
        p += U24_LEN;
        Some(v)
    } else {
        None
    };
    let sequence_index = if is_sequenced(reliability) {
        if data.len() < p + U24_LEN {
            return None;
        }
        let v = read_u24(data, p);
        p += U24_LEN;
        Some(v)
    } else {
        None
    };
    let (order_index, order_channel) = if is_seq_or_ord(reliability) {
        if data.len() < p + ORDER_HEADER_LEN {
            return None;
        }
        let v = read_u24(data, p);
        let ch = data[p + U24_LEN];
        if (ch as usize) >= MAX_ORDER_CHANNELS {
            return None;
        }
        p += ORDER_HEADER_LEN;
        (Some(v), ch)
    } else {
        (None, DEFAULT_ORDER_CHANNEL)
    };
    let split = if has_split {
        if data.len() < p + SPLIT_HEADER_LEN {
            return None;
        }
        let count = u32::from_be_bytes(data[p..p + U32_LEN].try_into().ok()?);
        let split_id =
            u16::from_be_bytes(data[p + U32_LEN..p + U32_LEN + U16_LEN].try_into().ok()?);
        let index = u32::from_be_bytes(
            data[p + U32_LEN + U16_LEN..p + SPLIT_HEADER_LEN]
                .try_into()
                .ok()?,
        );
        p += SPLIT_HEADER_LEN;
        if count == 0 || count > MAX_SPLIT_SIZE || index >= count {
            return None;
        }
        Some((count, split_id, index))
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
            w.u8(ADDRESS_FAMILY_IPV4);
            w.bytes(&[!o[0], !o[1], !o[2], !o[3]]);
            w.u16_be(v4.port());
        }
        SocketAddr::V6(v6) => {
            w.u8(ADDRESS_FAMILY_IPV4);
            w.bytes(&[0xff; U32_LEN]);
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
