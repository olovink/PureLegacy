//! Binary writer matching [`crate::reader`].

use crate::ids;

#[derive(Default)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Creates a writer whose first byte is the packet id.
    pub fn with_id(id: u8) -> Self {
        let mut w = Self::new();
        w.u8(id);
        w
    }

    pub fn into_vec(self) -> Vec<u8> {
        self.buf
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.buf
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn i8(&mut self, v: i8) {
        self.buf.push(v as u8);
    }

    pub fn bool(&mut self, v: bool) {
        self.buf.push(if v { 1 } else { 0 });
    }

    pub fn bytes(&mut self, v: &[u8]) {
        self.buf.extend_from_slice(v);
    }

    pub fn be_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn be_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn be_i32(&mut self, v: i32) {
        self.be_u32(v as u32);
    }

    pub fn be_u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    pub fn le_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn le_i16(&mut self, v: i16) {
        self.le_u16(v as u16);
    }

    pub fn le_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn le_i32(&mut self, v: i32) {
        self.le_u32(v as u32);
    }

    pub fn le_u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn le_i64(&mut self, v: i64) {
        self.le_u64(v as u64);
    }

    pub fn le_f32(&mut self, v: f32) {
        self.le_u32(v.to_bits());
    }

    pub fn le_u24(&mut self, v: u32) {
        self.u8((v & 0xff) as u8);
        self.u8(((v >> 8) & 0xff) as u8);
        self.u8(((v >> 16) & 0xff) as u8);
    }

    pub fn uvarint(&mut self, mut v: u32) {
        loop {
            let mut byte = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                byte |= 0x80;
            }
            self.u8(byte);
            if v == 0 {
                break;
            }
        }
    }

    pub fn uvarlong(&mut self, mut v: u64) {
        loop {
            let mut byte = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                byte |= 0x80;
            }
            self.u8(byte);
            if v == 0 {
                break;
            }
        }
    }

    pub fn varint(&mut self, v: i32) {
        let zz = ((v as u32) << 1) ^ ((v >> 31) as u32);
        self.uvarint(zz);
    }

    pub fn varlong(&mut self, v: i64) {
        let zz = ((v as u64) << 1) ^ ((v >> 63) as u64);
        self.uvarlong(zz);
    }

    pub fn string(&mut self, v: &str) {
        self.blob(v.as_bytes());
    }

    pub fn blob(&mut self, v: &[u8]) {
        self.uvarint(v.len() as u32);
        self.bytes(v);
    }

    pub fn block_pos(&mut self, x: i32, y: i32, z: i32) {
        self.varint(x);
        self.uvarint(y as u32);
        self.varint(z);
    }

    /// Bedrock signed block position: signed X, signed Y, signed Z.
    pub fn signed_block_pos(&mut self, x: i32, y: i32, z: i32) {
        self.varint(x);
        self.varint(y);
        self.varint(z);
    }

    pub fn vec3f(&mut self, x: f32, y: f32, z: f32) {
        self.le_f32(x);
        self.le_f32(y);
        self.le_f32(z);
    }

    pub fn uuid_wire(&mut self, uuid: &[u8; 16]) {
        self.bytes(uuid);
    }
}

/// Convenience: build a packet whose payload is produced by `f`.
pub fn packet<F: FnOnce(&mut Writer)>(id: u8, f: F) -> Vec<u8> {
    let mut w = Writer::with_id(id);
    f(&mut w);
    w.into_vec()
}

/// A packet ready to be placed in a batch.
#[derive(Debug, Clone)]
pub struct Packet {
    pub id: u8,
    pub payload: Vec<u8>,
}

impl Packet {
    pub fn new(id: u8) -> Self {
        Self {
            id,
            payload: Vec::new(),
        }
    }

    pub fn from_payload(id: u8, payload: Vec<u8>) -> Self {
        Self { id, payload }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.payload.len() + 1);
        out.push(self.id);
        out.extend_from_slice(&self.payload);
        out
    }

    pub fn is_batch(&self) -> bool {
        self.id == ids::BATCH
    }
}
