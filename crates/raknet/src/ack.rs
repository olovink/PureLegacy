//! RakNet ACK/NACK record encoding/decoding (RakLib 0.12 format).

use crate::protocol::{read_u24, Writer, U16_LEN, U24_LEN, U8_LEN};

pub const MAX_ACK_RECORDS: usize = 256;
pub const MAX_ACK_SEQS_PER_PACKET: u32 = 4096;

/// Record kind for a single sequence number.
const ACK_RECORD_SINGLE: u8 = 1;
/// Record kind for an inclusive sequence range.
const ACK_RECORD_RANGE: u8 = 0;

/// Payload size of a single-sequence record: u24.
const ACK_RECORD_SINGLE_BODY_LEN: usize = U24_LEN;
/// Payload size of a range record: start u24 + end u24.
const ACK_RECORD_RANGE_BODY_LEN: usize = U24_LEN + U24_LEN;
/// Largest possible record including its kind byte, used for capacity hints.
const ACK_RECORD_MAX_LEN: usize = U8_LEN + ACK_RECORD_RANGE_BODY_LEN;

pub struct AckRanges {
    pub ranges: Vec<(u32, u32)>,
}

/// Compact ACK/NACK set backed by merged ranges.
#[derive(Clone, Default)]
pub struct AckSet {
    ranges: Vec<(u32, u32)>,
    count: usize,
}

impl AckSet {
    pub fn new() -> Self {
        Self {
            ranges: Vec::new(),
            count: 0,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.count
    }

    #[inline]
    pub fn ranges(&self) -> &[(u32, u32)] {
        &self.ranges
    }

    pub fn clear(&mut self) {
        self.ranges.clear();
        self.count = 0;
    }

    pub fn insert(&mut self, seq: u32) -> bool {
        let idx = self.ranges.partition_point(|r| r.1.saturating_add(1) < seq);
        if idx < self.ranges.len() && seq >= self.ranges[idx].0 && seq <= self.ranges[idx].1 {
            return false;
        }

        let adjacent_after_idx =
            idx < self.ranges.len() && self.ranges[idx].1.saturating_add(1) == seq;
        let adjacent_before_idx =
            idx < self.ranges.len() && seq.saturating_add(1) == self.ranges[idx].0;
        let adjacent_before_next =
            idx + 1 < self.ranges.len() && seq.saturating_add(1) == self.ranges[idx + 1].0;

        if adjacent_after_idx && adjacent_before_next {
            self.ranges[idx].1 = self.ranges[idx + 1].1;
            self.ranges.remove(idx + 1);
        } else if adjacent_after_idx {
            self.ranges[idx].1 = seq;
        } else if adjacent_before_idx {
            self.ranges[idx].0 = seq;
        } else {
            self.ranges.insert(idx, (seq, seq));
        }
        self.count += 1;
        true
    }

    pub fn remove(&mut self, seq: u32) -> bool {
        let pos = match self.ranges.binary_search_by(|r| {
            if seq < r.0 {
                std::cmp::Ordering::Greater
            } else if seq > r.1 {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        }) {
            Ok(p) => p,
            Err(_) => return false,
        };
        let (start, end) = self.ranges[pos];
        if start == end {
            self.ranges.remove(pos);
        } else if seq == start {
            self.ranges[pos].0 = start + 1;
        } else if seq == end {
            self.ranges[pos].1 = end - 1;
        } else {
            self.ranges[pos].1 = seq - 1;
            self.ranges.insert(pos + 1, (seq + 1, end));
        }
        self.count -= 1;
        true
    }
}

pub fn write_ack_records(w: &mut Writer, set: &AckSet) {
    let records = set.ranges();
    let count = records.len().min(MAX_ACK_RECORDS);
    w.u16_be(count as u16);
    for &(start, end) in records.iter().take(count) {
        if start == end {
            w.u8(ACK_RECORD_SINGLE).u24_le(start);
        } else {
            w.u8(ACK_RECORD_RANGE).u24_le(start).u24_le(end);
        }
    }
}

/// Encodes a complete ACK/NACK datagram (identifier + record set).
pub fn encode_ack_packet(packet_id: u8, set: &AckSet) -> Vec<u8> {
    let mut w = Writer::with_capacity(U8_LEN + U16_LEN + set.ranges().len() * ACK_RECORD_MAX_LEN);
    w.u8(packet_id);
    write_ack_records(&mut w, set);
    w.into_vec()
}

pub fn parse_ack_records(data: &[u8]) -> Option<AckRanges> {
    if data.len() < U16_LEN {
        return None;
    }
    let count = u16::from_be_bytes(data[..U16_LEN].try_into().ok()?) as usize;
    if count > MAX_ACK_RECORDS {
        return None;
    }
    let mut pos = U16_LEN;
    let mut ranges = Vec::with_capacity(count.min(MAX_ACK_RECORDS));
    let mut total: u32 = 0;
    for _ in 0..count {
        if pos + U8_LEN > data.len() {
            return None;
        }
        let kind = data[pos];
        pos += U8_LEN;
        let (start, end) = if kind == ACK_RECORD_SINGLE {
            if pos + ACK_RECORD_SINGLE_BODY_LEN > data.len() {
                return None;
            }
            let seq = read_u24(data, pos);
            pos += ACK_RECORD_SINGLE_BODY_LEN;
            (seq, seq)
        } else {
            if pos + ACK_RECORD_RANGE_BODY_LEN > data.len() {
                return None;
            }
            let start = read_u24(data, pos);
            let end = read_u24(data, pos + U24_LEN);
            pos += ACK_RECORD_RANGE_BODY_LEN;
            if end < start {
                return None;
            }
            (start, end)
        };
        let span = end.wrapping_sub(start).saturating_add(1);
        total = total.saturating_add(span);
        if total > MAX_ACK_SEQS_PER_PACKET {
            return None;
        }
        ranges.push((start, end));
    }
    Some(AckRanges { ranges })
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
    fn parse_ack_records_never_panics() {
        let mut rng = 0x0bad_f00d_cafe_1234u64;
        for len in 0..=512usize {
            let mut buf = vec![0u8; len];
            for b in &mut buf {
                *b = xorshift64(&mut rng) as u8;
            }
            let _ = parse_ack_records(&buf);
        }
        for _ in 0..3000 {
            let len = (xorshift64(&mut rng) % 2048) as usize;
            let mut buf = vec![0u8; len];
            for b in &mut buf {
                *b = xorshift64(&mut rng) as u8;
            }
            let _ = parse_ack_records(&buf);
        }
    }

    #[test]
    fn ack_set_insert_remove_roundtrip() {
        let mut set = AckSet::new();
        for i in [1u32, 2, 3, 5, 6, 10] {
            assert!(set.insert(i));
        }
        assert!(!set.insert(2));
        assert!(set.remove(2));
        assert!(!set.remove(2));
        assert_eq!(set.len(), 5);
        assert!(set.ranges().iter().all(|(s, e)| s <= e));
        assert_eq!(set.ranges(), &[(1, 1), (3, 3), (5, 6), (10, 10)]);
    }
}
