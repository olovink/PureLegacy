//! Batch packet (id `0xfe`) encoding and decoding.

use std::io::{Read, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

use crate::ids;
use crate::reader::{ProtoError, Reader, Result};

const MAX_BATCH_UNCOMPRESSED: usize = 4 * 1024 * 1024;
const MAX_BATCH_PACKETS: usize = 4096;
const BATCH_THRESHOLD: usize = 256;
pub const DEFAULT_COMPRESSION_LEVEL: u8 = 9;
pub const MAX_COMPRESSION_LEVEL: u8 = 9;
static COMPRESSION_LEVEL: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(DEFAULT_COMPRESSION_LEVEL);

pub fn set_compression_level(level: u8) {
    COMPRESSION_LEVEL.store(
        level.min(MAX_COMPRESSION_LEVEL),
        std::sync::atomic::Ordering::Relaxed,
    );
}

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

    let compression = configured_compression(inner_len);
    let mut encoder = ZlibEncoder::new(Vec::new(), compression);
    encoder.write_all(&inner).expect("zlib write cannot fail");
    let compressed = encoder.finish().expect("zlib finish cannot fail");

    let mut out = Vec::with_capacity(1 + compressed.len());
    out.push(ids::BATCH);
    out.extend_from_slice(&compressed);
    out
}

pub fn encode_fast<P: AsRef<[u8]>>(packets: &[P]) -> Vec<u8> {
    encode(packets)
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
