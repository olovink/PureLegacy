use rusty_leveldb::compressor::{Compressor, CompressorId};
use std::path::{Path, PathBuf};

const NBT_HEADER_SIZE: usize = 8;
const INITIAL_LEVEL_DAT_CAPACITY: usize = 256;
const NBT_TAG_END: u8 = 0;
const NBT_TAG_BYTE: u8 = 1;
const NBT_TAG_SHORT: u8 = 2;
const NBT_TAG_INT: u8 = 3;
const NBT_TAG_LONG: u8 = 4;
const NBT_TAG_FLOAT: u8 = 5;
const NBT_TAG_DOUBLE: u8 = 6;
const NBT_TAG_BYTE_ARRAY: u8 = 7;
const NBT_TAG_STRING: u8 = 8;
const NBT_TAG_LIST: u8 = 9;
const NBT_TAG_COMPOUND: u8 = 10;
const NBT_TAG_INT_ARRAY: u8 = 11;
const NBT_TAG_LONG_ARRAY: u8 = 12;
const LEVEL_STORAGE_VERSION: i32 = 3;
const BEDROCK_NETWORK_VERSION: i32 = 113;
const DEFAULT_WORLD_GENERATOR: i32 = 1;
const BEDROCK_PLATFORM_ID: i32 = 2;
const DEFAULT_SPAWN_Y: i32 = 64;

pub(in crate::world_storage) struct ZlibRawCompressor;

impl CompressorId for ZlibRawCompressor {
    const ID: u8 = 2;
}

impl Compressor for ZlibRawCompressor {
    fn encode(&self, block: Vec<u8>) -> rusty_leveldb::Result<Vec<u8>> {
        use flate2::write::DeflateEncoder;
        use flate2::Compression;
        use std::io::Write;

        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&block)?;
        Ok(encoder.finish()?)
    }

    fn decode(&self, block: Vec<u8>) -> rusty_leveldb::Result<Vec<u8>> {
        use flate2::read::DeflateDecoder;
        use std::io::Read;

        let mut decoder = DeflateDecoder::new(block.as_slice());
        let mut out = Vec::new();
        decoder.read_to_end(&mut out)?;
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// level.dat (little-endian NBT with the 8-byte Bedrock header)
// ---------------------------------------------------------------------------

pub(super) fn level_dat_path(dir: &Path) -> PathBuf {
    dir.join("level.dat")
}

pub(super) fn nbt_name(out: &mut Vec<u8>, name: &str) {
    out.extend_from_slice(&(name.len() as u16).to_le_bytes());
    out.extend_from_slice(name.as_bytes());
}

pub(super) fn nbt_string_value(out: &mut Vec<u8>, value: &str) {
    out.extend_from_slice(&(value.len() as u16).to_le_bytes());
    out.extend_from_slice(value.as_bytes());
}

pub(super) fn nbt_int(out: &mut Vec<u8>, name: &str, value: i32) {
    out.push(NBT_TAG_INT);
    nbt_name(out, name);
    out.extend_from_slice(&value.to_le_bytes());
}

pub(super) fn nbt_long(out: &mut Vec<u8>, name: &str, value: i64) {
    out.push(NBT_TAG_LONG);
    nbt_name(out, name);
    out.extend_from_slice(&value.to_le_bytes());
}

pub(super) fn nbt_string(out: &mut Vec<u8>, name: &str, value: &str) {
    out.push(NBT_TAG_STRING);
    nbt_name(out, name);
    nbt_string_value(out, value);
}

pub(in crate::world_storage) fn encode_level_dat(
    seed: i64,
    name: &str,
    gamemode: i32,
    time: i64,
) -> Vec<u8> {
    let now = chrono::Utc::now().timestamp();
    let mut out = Vec::with_capacity(INITIAL_LEVEL_DAT_CAPACITY);
    out.push(NBT_TAG_COMPOUND);
    nbt_name(&mut out, "");

    nbt_string(&mut out, "LevelName", name);
    nbt_long(&mut out, "RandomSeed", seed);
    nbt_int(&mut out, "StorageVersion", LEVEL_STORAGE_VERSION);
    nbt_int(&mut out, "NetworkVersion", BEDROCK_NETWORK_VERSION);
    nbt_int(&mut out, "GameType", gamemode);
    nbt_int(&mut out, "Generator", DEFAULT_WORLD_GENERATOR);
    nbt_int(&mut out, "Platform", BEDROCK_PLATFORM_ID);
    nbt_int(&mut out, "spawnMobs", 1);
    nbt_long(&mut out, "Time", time);
    nbt_long(&mut out, "LastPlayed", now);
    nbt_long(&mut out, "SizeOnDisk", 0);
    nbt_int(&mut out, "SpawnX", 0);
    nbt_int(&mut out, "SpawnY", DEFAULT_SPAWN_Y);
    nbt_int(&mut out, "SpawnZ", 0);

    out.push(NBT_TAG_END);
    out
}

pub(crate) fn write_level_dat(
    dir: &Path,
    seed: i64,
    name: &str,
    gamemode: i32,
    time: i64,
) -> Result<(), String> {
    let payload = encode_level_dat(seed, name, gamemode, time);
    let mut file = Vec::with_capacity(NBT_HEADER_SIZE + payload.len());
    file.extend_from_slice(&3i32.to_le_bytes());
    file.extend_from_slice(&(payload.len() as i32).to_le_bytes());
    file.extend_from_slice(&payload);
    std::fs::write(level_dat_path(dir), file).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("levelname.txt"), name.as_bytes()).map_err(|e| e.to_string())?;
    Ok(())
}

pub(in crate::world_storage) fn read_level_dat_seed(dir: &Path) -> Option<i64> {
    let bytes = std::fs::read(level_dat_path(dir)).ok()?;
    if bytes.len() < 8 {
        return None;
    }
    let payload_len = i32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    let end = (8 + payload_len).min(bytes.len());
    let seed = find_nbt_long(&bytes[8..end], b"RandomSeed")?;
    Some(seed)
}

pub(crate) fn read_level_dat_time(dir: &Path) -> i32 {
    let Some(bytes) = std::fs::read(level_dat_path(dir)).ok() else {
        return 0;
    };
    if bytes.len() < 8 {
        return 0;
    }
    let payload_len = i32::from_le_bytes(bytes[4..8].try_into().unwrap_or([0; 4])) as usize;
    let end = (8 + payload_len).min(bytes.len());
    let time = find_nbt_long(&bytes[8..end], b"Time").unwrap_or(0);
    (time.rem_euclid(24_000)) as i32
}

pub(super) struct NbtReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> NbtReader<'a> {
    pub(super) fn u8(&mut self) -> Option<u8> {
        let v = *self.bytes.get(self.pos)?;
        self.pos += 1;
        Some(v)
    }

    pub(super) fn u16(&mut self) -> Option<u16> {
        let end = self.pos.checked_add(2)?;
        let v = u16::from_le_bytes(self.bytes.get(self.pos..end)?.try_into().ok()?);
        self.pos = end;
        Some(v)
    }

    pub(super) fn i32(&mut self) -> Option<i32> {
        let end = self.pos.checked_add(4)?;
        let v = i32::from_le_bytes(self.bytes.get(self.pos..end)?.try_into().ok()?);
        self.pos = end;
        Some(v)
    }

    pub(super) fn i64(&mut self) -> Option<i64> {
        let end = self.pos.checked_add(8)?;
        let v = i64::from_le_bytes(self.bytes.get(self.pos..end)?.try_into().ok()?);
        self.pos = end;
        Some(v)
    }

    pub(super) fn string_bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.u16()? as usize;
        let end = self.pos.checked_add(len)?;
        let v = self.bytes.get(self.pos..end)?;
        self.pos = end;
        Some(v)
    }

    pub(super) fn skip_payload(&mut self, tag: u8) -> Option<()> {
        match tag {
            NBT_TAG_BYTE => self.pos = self.pos.checked_add(1)?,
            NBT_TAG_SHORT => self.pos = self.pos.checked_add(2)?,
            NBT_TAG_INT | NBT_TAG_FLOAT => self.pos = self.pos.checked_add(4)?,
            NBT_TAG_LONG | NBT_TAG_DOUBLE => self.pos = self.pos.checked_add(8)?,
            NBT_TAG_BYTE_ARRAY => {
                let len = self.i32()?;
                if len < 0 {
                    return None;
                }
                self.pos = self.pos.checked_add(len as usize)?;
            }
            NBT_TAG_STRING => {
                self.string_bytes()?;
            }
            NBT_TAG_LIST => {
                let elem = self.u8()?;
                let len = self.i32()?;
                if len < 0 {
                    return None;
                }
                for _ in 0..len {
                    self.skip_payload(elem)?;
                }
            }
            NBT_TAG_COMPOUND => loop {
                let tag = self.u8()?;
                if tag == NBT_TAG_END {
                    break;
                }
                self.string_bytes()?;
                self.skip_payload(tag)?;
            },
            NBT_TAG_INT_ARRAY => {
                let len = self.i32()?;
                if len < 0 {
                    return None;
                }
                self.pos = self.pos.checked_add(len as usize * 4)?;
            }
            NBT_TAG_LONG_ARRAY => {
                let len = self.i32()?;
                if len < 0 {
                    return None;
                }
                self.pos = self.pos.checked_add(len as usize * 8)?;
            }
            _ => return None,
        }
        if self.pos > self.bytes.len() {
            return None;
        }
        Some(())
    }
}

pub(in crate::world_storage) fn find_nbt_long(bytes: &[u8], wanted: &[u8]) -> Option<i64> {
    let mut reader = NbtReader { bytes, pos: 0 };
    if reader.u8()? != NBT_TAG_COMPOUND {
        return None;
    }
    reader.string_bytes()?;
    loop {
        let tag = reader.u8()?;
        if tag == NBT_TAG_END {
            return None;
        }
        let name = reader.string_bytes()?;
        if name == wanted && tag == NBT_TAG_LONG {
            return reader.i64();
        }
        reader.skip_payload(tag)?;
    }
}
