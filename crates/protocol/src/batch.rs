//! Batch packet (id `0xfe`) encoding and decoding.
//!
//! Raw mode: batch payload is `[uvarint length][packet bytes]` records with no
//! zlib compression.

use crate::ids;
use crate::reader::{ProtoError, Reader, Result};

/// Hard cap for batch payload.
const MAX_BATCH_UNCOMPRESSED: usize = 4 * 1024 * 1024;
/// Hard cap for packets inside one batch to avoid unbounded allocation loops.
const MAX_BATCH_PACKETS: usize = 4096;
const INITIAL_PACKET_CAPACITY: usize = 8;
const MAX_UVARINT_BYTES: usize = 5;
const UVARINT_PAYLOAD_BITS: u32 = 7;
const UVARINT_PAYLOAD_MASK: u32 = 0x7f;
const UVARINT_CONTINUATION_BIT: u8 = 0x80;

pub fn encode<P: AsRef<[u8]>>(packets: &[P]) -> Vec<u8> {
    let inner_len = packets.iter().fold(0usize, |total, packet| {
        let len = packet.as_ref().len();
        total
            .saturating_add(len)
            .saturating_add(uvarint_len(len as u32))
    });
    let mut out = Vec::with_capacity(1 + inner_len);
    out.push(ids::BATCH);
    let mut len_buf = [0u8; MAX_UVARINT_BYTES];
    for packet in packets {
        let packet = packet.as_ref();
        let n = write_uvarint(&mut len_buf, packet.len() as u32);
        out.extend_from_slice(&len_buf[..n]);
        out.extend_from_slice(packet);
    }
    out
}

/// Fast encode: same raw format (kept for API compatibility).
pub fn encode_fast<P: AsRef<[u8]>>(packets: &[P]) -> Vec<u8> {
    encode(packets)
}

pub fn decode(data: &[u8]) -> Result<Vec<Vec<u8>>> {
    let body = match data.first() {
        Some(&id) if id == ids::BATCH => &data[1..],
        _ => return Err(ProtoError::Msg("not a batch packet".into())),
    };

    let inner = body;
    if inner.len() > MAX_BATCH_UNCOMPRESSED {
        return Err(ProtoError::Msg("batch payload too large".into()));
    }

    let mut reader = Reader::new(inner);
    let mut packets = Vec::with_capacity(INITIAL_PACKET_CAPACITY);
    while !reader.is_empty() {
        if packets.len() >= MAX_BATCH_PACKETS {
            return Err(ProtoError::Msg("too many packets in batch".into()));
        }
        let len = reader.uvarint()? as usize;
        if len > inner.len() {
            return Err(ProtoError::Msg("batch packet length overflow".into()));
        }
        let packet = reader.take(len)?;
        packets.push(packet.to_vec());
    }
    Ok(packets)
}

/// Decodes every packet that is a batch in `datagrams` and returns their
/// inner packets flattened. Non-batch datagrams are returned as-is.
pub fn flatten(datagrams: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    for datagram in datagrams {
        if datagram.first() == Some(&ids::BATCH) {
            out.extend(decode(&datagram)?);
        } else {
            out.push(datagram);
        }
    }
    Ok(out)
}

fn write_uvarint(buf: &mut [u8; MAX_UVARINT_BYTES], mut v: u32) -> usize {
    let mut i = 0;
    loop {
        let mut byte = (v & UVARINT_PAYLOAD_MASK) as u8;
        v >>= UVARINT_PAYLOAD_BITS;
        if v != 0 {
            byte |= UVARINT_CONTINUATION_BIT;
        }
        buf[i] = byte;
        i += 1;
        if v == 0 {
            break;
        }
    }
    i
}

#[inline]
fn uvarint_len(mut value: u32) -> usize {
    let mut len = 1;
    while value >= 1 << UVARINT_PAYLOAD_BITS {
        value >>= UVARINT_PAYLOAD_BITS;
        len += 1;
    }
    len
}
