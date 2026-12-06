//! Binary reader for the Minecraft Bedrock 1.1.5 wire format.
//!
//! Bedrock mixes big-endian fixed integers, little-endian fixed integers and
//! LEB128 variable integers. This reader exposes one method per primitive so
//! the packet code reads like the PocketMine-MP reference implementation.

use std::fmt;

#[derive(Debug, Clone)]
pub enum ProtoError {
    Eof,
    Utf8,
    Msg(String),
}

impl fmt::Display for ProtoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtoError::Eof => write!(f, "unexpected end of packet"),
            ProtoError::Utf8 => write!(f, "invalid UTF-8 string"),
            ProtoError::Msg(m) => write!(f, "{}", m),
        }
    }
}

impl std::error::Error for ProtoError {}

impl From<std::str::Utf8Error> for ProtoError {
    fn from(_: std::str::Utf8Error) -> Self {
        ProtoError::Utf8
    }
}

pub type Result<T> = std::result::Result<T, ProtoError>;

pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    pub fn is_empty(&self) -> bool {
        self.remaining() == 0
    }

    /// Reject bytes which are not part of the packet's declared fields.
    pub fn finish(self) -> Result<()> {
        if self.is_empty() {
            Ok(())
        } else {
            Err(ProtoError::Msg(format!(
                "{} trailing byte(s) in packet",
                self.remaining()
            )))
        }
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.remaining() < n {
            return Err(ProtoError::Eof);
        }
        let slice = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub fn i8(&mut self) -> Result<i8> {
        Ok(self.u8()? as i8)
    }

    pub fn bool(&mut self) -> Result<bool> {
        Ok(self.u8()? != 0)
    }

    pub fn be_u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    pub fn be_i16(&mut self) -> Result<i16> {
        Ok(self.be_u16()? as i16)
    }

    pub fn be_u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn be_i32(&mut self) -> Result<i32> {
        Ok(self.be_u32()? as i32)
    }

    pub fn be_u64(&mut self) -> Result<u64> {
        let b = self.take(8)?;
        Ok(u64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    pub fn le_u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn le_i16(&mut self) -> Result<i16> {
        Ok(self.le_u16()? as i16)
    }

    pub fn le_u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn le_i32(&mut self) -> Result<i32> {
        Ok(self.le_u32()? as i32)
    }

    pub fn le_u64(&mut self) -> Result<u64> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    pub fn le_i64(&mut self) -> Result<i64> {
        Ok(self.le_u64()? as i64)
    }

    pub fn le_f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.le_u32()?))
    }

    /// Little-endian 24-bit unsigned integer (RakNet triad).
    pub fn le_u24(&mut self) -> Result<u32> {
        let b = self.take(3)?;
        Ok((b[0] as u32) | ((b[1] as u32) << 8) | ((b[2] as u32) << 16))
    }

    /// LEB128 unsigned 32-bit integer.
    pub fn uvarint(&mut self) -> Result<u32> {
        let mut result: u32 = 0;
        let mut shift: u32 = 0;
        loop {
            let byte = self.u8()?;
            if shift >= 35 {
                return Err(ProtoError::Msg("uvarint overflow".into()));
            }
            // The fifth byte contributes only four bits to a u32. Reject
            // truncation and a continuation byte that would imply a sixth.
            if shift == 28 && (byte & 0x7f) > 0x0f {
                return Err(ProtoError::Msg("uvarint overflow".into()));
            }
            result |= ((byte & 0x7f) as u32) << shift;
            if byte & 0x80 == 0 {
                break;
            }
            shift += 7;
        }
        Ok(result)
    }

    /// LEB128 unsigned 64-bit integer.
    pub fn uvarlong(&mut self) -> Result<u64> {
        let mut result: u64 = 0;
        let mut shift: u32 = 0;
        loop {
            let byte = self.u8()?;
            if shift >= 70 {
                return Err(ProtoError::Msg("uvarlong overflow".into()));
            }
            // The tenth byte contributes only one bit to a u64. Reject
            // truncation and a continuation byte that would imply an eleventh.
            if shift == 63 && (byte & 0x7f) > 1 {
                return Err(ProtoError::Msg("uvarlong overflow".into()));
            }
            result |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                break;
            }
            shift += 7;
        }
        Ok(result)
    }

    /// Zig-zag encoded 32-bit signed varint.
    pub fn varint(&mut self) -> Result<i32> {
        let v = self.uvarint()?;
        Ok(((v >> 1) as i32) ^ -((v & 1) as i32))
    }

    /// Zig-zag encoded 64-bit signed varlong.
    pub fn varlong(&mut self) -> Result<i64> {
        let v = self.uvarlong()?;
        Ok(((v >> 1) as i64) ^ -((v & 1) as i64))
    }

    /// Length-prefixed UTF-8 string.
    pub fn string(&mut self) -> Result<String> {
        let len = self.uvarint()? as usize;
        let bytes = self.take(len)?;
        Ok(std::str::from_utf8(bytes)?.to_string())
    }

    /// Length-prefixed raw byte blob.
    pub fn blob(&mut self) -> Result<&'a [u8]> {
        let len = self.uvarint()? as usize;
        self.take(len)
    }

    /// Bedrock block position: signed X, unsigned Y, signed Z.
    ///
    /// Some 1.1.5 clients encode sentinel values (e.g. -1) as a two's-complement
    /// u32 varint, so accept the full u32 range and reinterpret as i32.
    pub fn block_pos(&mut self) -> Result<(i32, i32, i32)> {
        let x = self.varint()?;
        let y = self.uvarint()?;
        let z = self.varint()?;
        Ok((x, y as i32, z))
    }

    /// Bedrock signed block position: signed X, signed Y, signed Z.
    pub fn signed_block_pos(&mut self) -> Result<(i32, i32, i32)> {
        Ok((self.varint()?, self.varint()?, self.varint()?))
    }

    pub fn vec3f(&mut self) -> Result<(f32, f32, f32)> {
        let x = self.le_f32()?;
        let y = self.le_f32()?;
        let z = self.le_f32()?;
        Ok((x, y, z))
    }

    /// Reads a 16-byte UUID in the order PocketMine writes it.
    pub fn uuid_wire(&mut self) -> Result<[u8; 16]> {
        let mut out = [0u8; 16];
        out.copy_from_slice(self.take(16)?);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::Reader;

    fn xorshift64(state: &mut u64) -> u64 {
        let mut x = *state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *state = x;
        x
    }

    #[test]
    fn random_reads_never_panic() {
        let mut rng = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..2000 {
            let len = (xorshift64(&mut rng) % 512) as usize;
            let mut buf = vec![0u8; len];
            for b in &mut buf {
                *b = xorshift64(&mut rng) as u8;
            }
            let mut r = Reader::new(&buf);
            let _ = r.u8();
            let mut r = Reader::new(&buf);
            let _ = r.bool();
            let mut r = Reader::new(&buf);
            let _ = r.be_u16();
            let mut r = Reader::new(&buf);
            let _ = r.be_u32();
            let mut r = Reader::new(&buf);
            let _ = r.be_u64();
            let mut r = Reader::new(&buf);
            let _ = r.le_u16();
            let mut r = Reader::new(&buf);
            let _ = r.le_u32();
            let mut r = Reader::new(&buf);
            let _ = r.le_u64();
            let mut r = Reader::new(&buf);
            let _ = r.le_i64();
            let mut r = Reader::new(&buf);
            let _ = r.le_f32();
            let mut r = Reader::new(&buf);
            let _ = r.le_u24();
            let mut r = Reader::new(&buf);
            let _ = r.uvarint();
            let mut r = Reader::new(&buf);
            let _ = r.varint();
            let mut r = Reader::new(&buf);
            let _ = r.uvarlong();
            let mut r = Reader::new(&buf);
            let _ = r.varlong();
            let mut r = Reader::new(&buf);
            let _ = r.string();
            let mut r = Reader::new(&buf);
            let _ = r.blob();
            let mut r = Reader::new(&buf);
            let _ = r.block_pos();
            let mut r = Reader::new(&buf);
            let _ = r.vec3f();
            let mut r = Reader::new(&buf);
            let _ = r.uuid_wire();
        }
    }
}
