//! Session, login, resource-pack and text packets.

use crate::ids;
use crate::reader::{Reader, Result};
use crate::writer::Writer;

pub fn play_status(status: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::PLAY_STATUS);
    w.be_i32(status);
    w.into_vec()
}

pub fn server_to_client_handshake(public_key: &str, server_token: &[u8]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SERVER_TO_CLIENT_HANDSHAKE);
    w.string(public_key);
    w.blob(server_token);
    w.into_vec()
}

pub fn client_to_server_handshake() -> Vec<u8> {
    Writer::with_id(ids::CLIENT_TO_SERVER_HANDSHAKE).into_vec()
}

pub fn parse_server_to_client_handshake(payload: &[u8]) -> Result<(String, Vec<u8>)> {
    let mut r = Reader::new(payload);
    Ok((r.string()?, r.blob()?.to_vec()))
}

pub fn parse_client_to_server_handshake(_payload: &[u8]) -> Result<()> {
    Ok(())
}

pub fn disconnect(message: &str) -> Vec<u8> {
    let mut w = Writer::with_id(ids::DISCONNECT);
    // protocol-113 DisconnectPacket: hideDisconnectionScreen(bool) + message(string, only when not hidden)
    w.bool(false);
    w.string(message);
    w.into_vec()
}

pub fn disconnect_hidden() -> Vec<u8> {
    let mut w = Writer::with_id(ids::DISCONNECT);
    w.bool(true);
    w.into_vec()
}

pub fn resource_packs_info() -> Vec<u8> {
    let mut w = Writer::with_id(ids::RESOURCE_PACKS_INFO);
    w.bool(false);
    w.le_u16(0);
    w.le_u16(0);
    w.into_vec()
}

pub fn resource_pack_stack() -> Vec<u8> {
    let mut w = Writer::with_id(ids::RESOURCE_PACK_STACK);
    w.bool(false);
    w.uvarint(0);
    w.uvarint(0);
    w.into_vec()
}

pub fn resource_pack_client_response(status: u8, pack_ids: &[String]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::RESOURCE_PACK_CLIENT_RESPONSE);
    w.u8(status);
    w.le_u16(pack_ids.len() as u16);
    for id in pack_ids {
        w.string(id);
    }
    w.into_vec()
}

/// Parameters for [`start_game`].
#[derive(Debug, Clone, Copy)]
pub struct StartGameInput<'a> {
    pub entity_unique_id: i64,
    pub entity_runtime_id: u64,
    pub gamemode: i32,
    pub pos: (f32, f32, f32),
    pub pitch: f32,
    pub yaw: f32,
    pub spawn: (i32, i32, i32),
    pub level_name: &'a str,
    pub time: i64,
}

pub fn start_game(input: StartGameInput<'_>) -> Vec<u8> {
    let StartGameInput {
        entity_unique_id,
        entity_runtime_id,
        gamemode,
        pos,
        pitch,
        yaw,
        spawn,
        level_name,
        time,
    } = input;
    let mut w = Writer::with_id(ids::START_GAME);
    // Match MCPE 1.1.5 (protocol 113) StartGamePacket layout (LiteCore reference).
    w.varlong(entity_unique_id); // entityUniqueId
    w.uvarlong(entity_runtime_id); // entityRuntimeId
    w.varint(gamemode); // player gamemode
    w.vec3f(pos.0, pos.1, pos.2);
    w.le_f32(pitch);
    w.le_f32(yaw);
    w.varint(0); // seed (legacy)
    w.varint(0); // dimension
    w.varint(1); // generator (1=infinite)
    w.varint(gamemode); // world gamemode
    w.varint(1); // difficulty (normal)
    w.block_pos(spawn.0, spawn.1, spawn.2);
    w.bool(true); // hasAchievementsDisabled
    w.varint(time as i32); // dayCycleStopTime / time
    w.bool(false); // eduMode
    w.le_f32(0.0); // rainLevel
    w.le_f32(0.0); // lightningLevel
    w.bool(true); // commandsEnabled
    w.bool(false); // isTexturePacksRequired
    w.uvarint(0); // game rules count
    w.string(""); // levelId
    w.string(level_name); // worldName
    w.string(""); // premiumWorldTemplateId
    w.into_vec()
}

pub const TEXT_RAW: u8 = 0;

pub const TEXT_CHAT: u8 = 1;

pub const TEXT_TRANSLATION: u8 = 2;

pub const TEXT_POPUP: u8 = 3;

pub const TEXT_TIP: u8 = 4;

pub const TEXT_SYSTEM: u8 = 5;

pub const TEXT_WHISPER: u8 = 6;

pub const TEXT_ANNOUNCEMENT: u8 = 7; // kept for compatibility; 113 reference defines 0..6

pub fn text_raw(message: &str) -> Vec<u8> {
    let mut w = Writer::with_id(ids::TEXT);
    w.u8(TEXT_RAW);
    w.string(message);
    w.into_vec()
}

pub fn text_chat(source: &str, message: &str) -> Vec<u8> {
    let mut w = Writer::with_id(ids::TEXT);
    w.u8(TEXT_CHAT);
    w.string(source);
    w.string(message);
    w.into_vec()
}

pub fn text_translation(message: &str, parameters: &[&str]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::TEXT);
    w.u8(TEXT_TRANSLATION);
    w.string(message);
    w.uvarint(parameters.len() as u32);
    for p in parameters {
        w.string(p);
    }
    w.into_vec()
}

pub fn text_popup(source: &str, message: &str) -> Vec<u8> {
    let mut w = Writer::with_id(ids::TEXT);
    w.u8(TEXT_POPUP);
    w.string(source);
    w.string(message);
    w.into_vec()
}

pub fn text_tip(message: &str) -> Vec<u8> {
    let mut w = Writer::with_id(ids::TEXT);
    w.u8(TEXT_TIP);
    w.string(message);
    w.into_vec()
}

pub fn text_system(message: &str) -> Vec<u8> {
    let mut w = Writer::with_id(ids::TEXT);
    w.u8(TEXT_SYSTEM);
    w.string(message);
    w.into_vec()
}

pub fn text_whisper(source: &str, message: &str) -> Vec<u8> {
    let mut w = Writer::with_id(ids::TEXT);
    w.u8(TEXT_WHISPER);
    w.string(source);
    w.string(message);
    w.into_vec()
}

pub fn text_announcement(source: &str, message: &str) -> Vec<u8> {
    let mut w = Writer::with_id(ids::TEXT);
    w.u8(TEXT_ANNOUNCEMENT);
    w.string(source);
    w.string(message);
    w.into_vec()
}

/// Generic TextPacket builder (protocol-113 layout).
pub fn text_full(kind: u8, source: &str, message: &str, parameters: &[&str]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::TEXT);
    w.u8(kind);
    match kind {
        TEXT_POPUP | TEXT_CHAT | TEXT_WHISPER | TEXT_ANNOUNCEMENT => {
            w.string(source);
            w.string(message);
        }
        TEXT_RAW | TEXT_TIP | TEXT_SYSTEM => {
            w.string(message);
        }
        TEXT_TRANSLATION => {
            w.string(message);
            w.uvarint(parameters.len() as u32);
            for p in parameters {
                w.string(p);
            }
        }
        _ => {
            w.string(message);
        }
    }
    w.into_vec()
}

pub fn transfer(address: &str, port: u16) -> Vec<u8> {
    let mut w = Writer::with_id(ids::TRANSFER);
    w.string(address);
    w.le_u16(port);
    w.into_vec()
}

pub fn parse_transfer(payload: &[u8]) -> Result<(String, u16)> {
    let mut r = Reader::new(payload);
    let addr = r.string()?;
    let port = r.le_u16()?;
    Ok((addr, port))
}

pub fn parse_play_status(payload: &[u8]) -> Result<i32> {
    let mut r = Reader::new(payload);
    r.be_i32()
}

pub fn parse_disconnect(payload: &[u8]) -> Result<(bool, String)> {
    let mut r = Reader::new(payload);
    let hide = r.bool()?;
    let message = if hide { String::new() } else { r.string()? };
    Ok((hide, message))
}

#[derive(Debug, Clone)]
pub struct ResourcePackResponse {
    pub status: u8,
    pub pack_ids: Vec<String>,
}

pub fn parse_resource_pack_response(payload: &[u8]) -> Result<ResourcePackResponse> {
    let mut r = Reader::new(payload);
    let status = r.u8()?;
    let count = r.le_u16()? as usize;
    let mut pack_ids = Vec::with_capacity(count);
    for _ in 0..count {
        pack_ids.push(r.string()?);
    }
    Ok(ResourcePackResponse { status, pack_ids })
}

#[derive(Debug, Clone)]
pub struct TextInput {
    pub kind: u8,
    pub source: String,
    pub message: String,
    pub parameters: Vec<String>,
}

pub fn parse_text(payload: &[u8]) -> Result<TextInput> {
    let mut r = Reader::new(payload);
    let t = r.u8()?;
    match t {
        TEXT_RAW | TEXT_TIP | TEXT_SYSTEM => Ok(TextInput {
            kind: t,
            source: String::new(),
            message: r.string()?,
            parameters: Vec::new(),
        }),
        TEXT_CHAT | TEXT_POPUP | TEXT_WHISPER | TEXT_ANNOUNCEMENT => Ok(TextInput {
            kind: t,
            source: r.string()?,
            message: r.string()?,
            parameters: Vec::new(),
        }),
        TEXT_TRANSLATION => {
            let message = r.string()?;
            let n = r.uvarint()? as usize;
            let mut parameters = Vec::with_capacity(n);
            for _ in 0..n {
                parameters.push(r.string()?);
            }
            Ok(TextInput {
                kind: t,
                source: String::new(),
                message,
                parameters,
            })
        }
        _ => Ok(TextInput {
            kind: t,
            source: String::new(),
            message: String::new(),
            parameters: Vec::new(),
        }),
    }
}

#[derive(Debug, Clone)]
pub struct ResourcePackChunkRequestInput {
    pub pack_id: String,
    pub chunk_index: i32,
}

pub fn parse_resource_pack_chunk_request(payload: &[u8]) -> Result<ResourcePackChunkRequestInput> {
    let mut r = Reader::new(payload);
    Ok(ResourcePackChunkRequestInput {
        pack_id: r.string()?,
        chunk_index: r.le_i32()?,
    })
}

pub fn resource_pack_chunk_data(
    pack_id: &str,
    chunk_index: i32,
    progress: i64,
    data: &[u8],
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::RESOURCE_PACK_CHUNK_DATA);
    w.string(pack_id);
    w.le_i32(chunk_index);
    w.le_i64(progress);
    // Protocol 113 writes the data length as a little-endian i32, not uvarint.
    w.le_i32(data.len() as i32);
    w.bytes(data);
    w.into_vec()
}

/// `ResourcePackDataInfoPacket` (0x53).
pub fn resource_pack_data_info(
    pack_id: &str,
    max_chunk_size: i32,
    chunk_count: i32,
    compressed_pack_size: i64,
    sha256: &str,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::RESOURCE_PACK_DATA_INFO);
    w.string(pack_id);
    w.le_i32(max_chunk_size);
    w.le_i32(chunk_count);
    w.le_i64(compressed_pack_size);
    w.string(sha256);
    w.into_vec()
}
