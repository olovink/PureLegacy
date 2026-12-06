//! Batch packet (id `0xfe`) encoding and decoding.
//!
//! The batch payload is a zlib stream containing repeated
//! `[uvarint length][packet bytes]` records. A batch may also arrive
//! uncompressed from some tools, so the decoder falls back to raw.

use std::io::{Read, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

use crate::ids;
use crate::reader::{ProtoError, Reader, Result};

/// Hard cap for decompressed batch payload. 1.1.5 batches are small (chunks
/// ~80KB, typical packets much smaller); this prevents zlib-bomb DoS.
const MAX_BATCH_UNCOMPRESSED: usize = 4 * 1024 * 1024;
/// Hard cap for packets inside one batch to avoid unbounded allocation loops.
const MAX_BATCH_PACKETS: usize = 4096;
/// LiteCore's `network.batch-threshold` default. Batches below this size are
/// still wrapped in a zlib stream, but with level 0 (stored/uncompressed).
const BATCH_THRESHOLD: usize = 256;
/// zlib compression level applied to batches at/above `BATCH_THRESHOLD`.
/// Matches LiteCore `network.compression-level=6`. `0` = stored (uncompressed
/// zlib), `9` = max. Batches below the threshold always use level 0.
pub const DEFAULT_COMPRESSION_LEVEL: u8 = 6;
pub const MAX_COMPRESSION_LEVEL: u8 = 9;
static COMPRESSION_LEVEL: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(DEFAULT_COMPRESSION_LEVEL);

/// Set the zlib compression level used by [`encode`]. `level` is clamped to
/// `0..=9`; `0` emits a stored (uncompressed) zlib stream. Process-wide.
pub fn set_compression_level(level: u8) {
    COMPRESSION_LEVEL.store(level.min(MAX_COMPRESSION_LEVEL), std::sync::atomic::Ordering::Relaxed);
}

/// Current zlib compression level used by [`encode`].
pub fn compression_level() -> u8 {
    COMPRESSION_LEVEL.load(std::sync::atomic::Ordering::Relaxed)
}

fn configured_compression(inner_len: usize) -> Compression {
    if inner_len >= BATCH_THRESHOLD {
        Compression::new(u32::from(compression_level()))
    } else {
        Compression::none()
    }
}
const INITIAL_PACKET_CAPACITY: usize = 8;
const IO_BUFFER_SIZE: usize = 8 * 1024;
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
    let mut inner = Vec::with_capacity(inner_len);
    let mut len_buf = [0u8; MAX_UVARINT_BYTES];
    for packet in packets {
        let packet = packet.as_ref();
        let n = write_uvarint(&mut len_buf, packet.len() as u32);
        inner.extend_from_slice(&len_buf[..n]);
        inner.extend_from_slice(packet);
    }

    // Match LiteCore's `network.batch-threshold=256`; small batches use zlib
    // level 0 while batches at/above the threshold use `compression_level()`
    // (LiteCore `network.compression-level=6`, settable via pure.yml).
    let compression = configured_compression(inner_len);
    let mut encoder = ZlibEncoder::new(Vec::new(), compression);
    encoder.write_all(&inner).expect("zlib write cannot fail");
    let compressed = encoder.finish().expect("zlib finish cannot fail");

    let mut out = Vec::with_capacity(compressed.len() + 1);
    out.push(ids::BATCH);
    out.extend_from_slice(&compressed);
    out
}

/// Like [`encode`], but always uses zlib `Compression::fast` (level 1) for
/// batches at/above `BATCH_THRESHOLD` instead of level 6.
///
/// **Wire-compatible**: output is still a valid zlib stream; any standard
/// decoder (`decode`, clients) reads it identically. Trades a little output
/// size for markedly less server CPU on large chunk batches. Small batches
/// below the threshold keep `Compression::none`, same as [`encode`].
pub fn encode_fast<P: AsRef<[u8]>>(packets: &[P]) -> Vec<u8> {
    encode_with_compression(packets, Compression::fast())
}

fn encode_with_compression<P: AsRef<[u8]>>(packets: &[P], big_compression: Compression) -> Vec<u8> {
    let inner_len = packets.iter().fold(0usize, |total, packet| {
        let len = packet.as_ref().len();
        total
            .saturating_add(len)
            .saturating_add(uvarint_len(len as u32))
    });
    let mut inner = Vec::with_capacity(inner_len);
    let mut len_buf = [0u8; MAX_UVARINT_BYTES];
    for packet in packets {
        let packet = packet.as_ref();
        let n = write_uvarint(&mut len_buf, packet.len() as u32);
        inner.extend_from_slice(&len_buf[..n]);
        inner.extend_from_slice(packet);
    }

    let compression = if inner_len >= BATCH_THRESHOLD {
        big_compression
    } else {
        Compression::none()
    };
    let mut encoder = ZlibEncoder::new(Vec::new(), compression);
    encoder.write_all(&inner).expect("zlib write cannot fail");
    let compressed = encoder.finish().expect("zlib finish cannot fail");

    let mut out = Vec::with_capacity(compressed.len() + 1);
    out.push(ids::BATCH);
    out.extend_from_slice(&compressed);
    out
}

fn read_bounded<R: Read>(mut r: R, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = [0u8; IO_BUFFER_SIZE];
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if out.len().saturating_add(n) > limit {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "batch payload too large",
            ));
        }
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

pub fn decode(data: &[u8]) -> Result<Vec<Vec<u8>>> {
    let body = match data.first() {
        Some(&id) if id == ids::BATCH => &data[1..],
        _ => return Err(ProtoError::Msg("not a batch packet".into())),
    };

    let inner = match read_bounded(ZlibDecoder::new(body), MAX_BATCH_UNCOMPRESSED) {
        Ok(v) => v,
        Err(_) => {
            // Not zlib or too large: accept a raw batch body only if bounded.
            if body.len() > MAX_BATCH_UNCOMPRESSED {
                return Err(ProtoError::Msg("batch payload too large".into()));
            }
            body.to_vec()
        }
    };

    let mut reader = Reader::new(&inner);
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
    fn decode_never_panics_on_random_bytes() {
        let mut rng = 0x1234_5678_9abc_def0u64;
        for len in 0..=256usize {
            let mut buf = vec![0u8; len];
            for b in &mut buf {
                *b = xorshift64(&mut rng) as u8;
            }
            let _ = decode(&buf);
        }
        for _ in 0..2000 {
            let len = (xorshift64(&mut rng) % 1024) as usize;
            let mut buf = vec![0u8; len];
            for b in &mut buf {
                *b = xorshift64(&mut rng) as u8;
            }
            let _ = decode(&buf);
        }
    }

    #[test]
    fn encode_decode_roundtrip() {
        let packets: Vec<Vec<u8>> = vec![
            vec![0x01],
            vec![0x02, 0x03, 0x04],
            (0u8..=255).collect(),
            vec![],
        ];
        let batch = encode(&packets);
        let decoded = decode(&batch).expect("decode roundtrip");
        assert_eq!(decoded, packets);
    }

    #[test]
    fn large_batch_uses_valid_fast_zlib_stream() {
        let packets = vec![vec![0x5a; 96 * 1024]];
        let batch = encode(&packets);
        assert_eq!(decode(&batch).expect("large batch decode"), packets);
    }

    #[test]
    fn encode_fast_is_wire_compatible_roundtrip() {
        // Mixed content so compression level is exercised.
        let packets = vec![
            vec![0x5a; 96 * 1024],
            (0..512u32).map(|i| i as u8).collect::<Vec<u8>>(),
            vec![1, 2, 3, 4],
        ];
        let batch = encode_fast(&packets);
        assert_eq!(batch[0], ids::BATCH);
        assert_eq!(decode(&batch).expect("encode_fast decode"), packets);
        // Small batch (below threshold) still valid (uncompressed zlib).
        let small = encode_fast(&[vec![1, 2, 3]]);
        assert_eq!(decode(&small).expect("small decode"), vec![vec![1, 2, 3]]);
    }

    #[test]
    fn decode_raw_fallback_accepts_non_zlib_body() {
        let mut inner = Vec::new();
        let mut len_buf = [0u8; 5];
        let pkt = vec![0x2a, 0x01, 0x02];
        let n = write_uvarint(&mut len_buf, pkt.len() as u32);
        inner.extend_from_slice(&len_buf[..n]);
        inner.extend_from_slice(&pkt);
        let mut data = vec![ids::BATCH];
        data.extend_from_slice(&inner);
        let decoded = decode(&data).expect("raw fallback");
        assert_eq!(decoded, vec![pkt]);
    }

    #[test]
    fn decode_rejects_non_batch_id() {
        assert!(decode(&[0x00, 0x01]).is_err());
    }

    #[test]
    fn decode_rejects_oversized_uncompressed_payload() {
        // A zlib stream that expands to more than MAX_BATCH_UNCOMPRESSED.
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        let big = vec![0u8; MAX_BATCH_UNCOMPRESSED + 1];
        encoder.write_all(&big).expect("zlib write");
        let compressed = encoder.finish().expect("zlib finish");
        let mut data = vec![ids::BATCH];
        data.extend_from_slice(&compressed);
        assert!(decode(&data).is_err());
    }

    #[test]
    fn decode_rejects_too_many_packets() {
        let mut inner = Vec::new();
        let mut len_buf = [0u8; 5];
        for _ in 0..=MAX_BATCH_PACKETS {
            let pkt = [0x01u8];
            let n = write_uvarint(&mut len_buf, pkt.len() as u32);
            inner.extend_from_slice(&len_buf[..n]);
            inner.extend_from_slice(&pkt);
        }
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&inner).expect("zlib write");
        let compressed = encoder.finish().expect("zlib finish");
        let mut data = vec![ids::BATCH];
        data.extend_from_slice(&compressed);
        assert!(decode(&data).is_err());
    }
}
