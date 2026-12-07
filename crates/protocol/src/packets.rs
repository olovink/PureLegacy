//! Builders for server-bound packets and parsers for client-bound packets.

use crate::ids;
use crate::reader::{Reader, Result};
use crate::types::{self, Item, Metadata};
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
pub fn start_game(
    entity_unique_id: i64,
    entity_runtime_id: u64,
    gamemode: i32,
    pos: (f32, f32, f32),
    pitch: f32,
    yaw: f32,
    spawn: (i32, i32, i32),
    level_name: &str,
    time: i64,
) -> Vec<u8> {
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
/// `SetTimePacket` (0x0a), protocol-113 layout: `time` (varint).
pub fn set_time(time: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SET_TIME);
    w.varint(time);
    w.into_vec()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetTimeInput {
    pub time: i32,
}

pub fn parse_set_time_full(payload: &[u8]) -> Result<SetTimeInput> {
    let mut r = Reader::new(payload);
    Ok(SetTimeInput { time: r.varint()? })
}
pub fn set_spawn_position(spawn_type: i32, x: i32, y: i32, z: i32, forced: bool) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SET_SPAWN_POSITION);
    w.varint(spawn_type);
    w.block_pos(x, y, z);
    w.bool(forced);
    w.into_vec()
}
/// `SetDifficultyPacket` (0x3c), protocol-113 layout: `difficulty` (unsigned varint).
pub fn set_difficulty(difficulty: u32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SET_DIFFICULTY);
    w.uvarint(difficulty);
    w.into_vec()
}

pub const DIFFICULTY_PEACEFUL: u32 = 0;
pub const DIFFICULTY_EASY: u32 = 1;
pub const DIFFICULTY_NORMAL: u32 = 2;
pub const DIFFICULTY_HARD: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetDifficultyInput {
    pub difficulty: u32,
}

pub fn parse_set_difficulty_full(payload: &[u8]) -> Result<SetDifficultyInput> {
    let mut r = Reader::new(payload);
    Ok(SetDifficultyInput {
        difficulty: r.uvarint()?,
    })
}
/// `AdventureSettingsPacket` (0x37) ability flag bits, protocol 113.
///
/// Wire layout is `unsigned varint flags` + `unsigned varint userPermission`.
/// Bit 4 (`0x10`) is unused in 1.1.5; the layout is otherwise identical to the
/// PocketMine/LiteCore/Submarine reference implementations for protocol 113.
pub const ADVENTURE_FLAG_WORLD_IMMUTABLE: u32 = 1 << 0;
pub const ADVENTURE_FLAG_NO_PVP: u32 = 1 << 1;
pub const ADVENTURE_FLAG_NO_PVM: u32 = 1 << 2;
pub const ADVENTURE_FLAG_NO_MVP: u32 = 1 << 3;
pub const ADVENTURE_FLAG_AUTO_JUMP: u32 = 1 << 5;
pub const ADVENTURE_FLAG_ALLOW_FLIGHT: u32 = 1 << 6;
pub const ADVENTURE_FLAG_NO_CLIP: u32 = 1 << 7;
pub const ADVENTURE_FLAG_WORLD_BUILDER: u32 = 1 << 8;
pub const ADVENTURE_FLAG_IS_FLYING: u32 = 1 << 9;
pub const ADVENTURE_FLAG_MUTED: u32 = 1 << 10;

/// `AdventureSettingsPacket` (0x37) `userPermission` values, protocol 113.
pub const ADVENTURE_PERMISSION_NORMAL: u32 = 0;
pub const ADVENTURE_PERMISSION_OPERATOR: u32 = 1;
pub const ADVENTURE_PERMISSION_HOST: u32 = 2;
pub const ADVENTURE_PERMISSION_AUTOMATION: u32 = 3;
pub const ADVENTURE_PERMISSION_ADMIN: u32 = 4;

/// Build an `AdventureSettingsPacket` (0x37) for protocol 113.
///
/// `flags` is a bitmask of `ADVENTURE_FLAG_*`, `permission` one of
/// `ADVENTURE_PERMISSION_*`. Both are unsigned varints; nothing else is sent.
pub fn adventure_settings(flags: u32, permission: u32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ADVENTURE_SETTINGS);
    w.uvarint(flags);
    w.uvarint(permission);
    w.into_vec()
}

#[derive(Clone, Debug)]
pub struct PlayerListEntry<'a> {
    pub uuid: [u8; 16],
    pub entity_unique_id: i64,
    pub name: &'a str,
    pub skin_id: &'a str,
    pub skin: &'a [u8],
}

// PlayerListPacket (0x3f) type, protocol-113.
pub const PLAYER_LIST_TYPE_ADD: u8 = 0;
pub const PLAYER_LIST_TYPE_REMOVE: u8 = 1;

pub fn player_list_add(entries: &[PlayerListEntry<'_>]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::PLAYER_LIST);
    w.u8(PLAYER_LIST_TYPE_ADD);
    w.uvarint(entries.len() as u32);
    for e in entries {
        w.uuid_wire(&e.uuid);
        w.varlong(e.entity_unique_id);
        w.string(e.name);
        w.string(e.skin_id);
        w.blob(e.skin);
    }
    w.into_vec()
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerListEntryOwned {
    pub uuid: [u8; 16],
    pub entity_unique_id: i64,
    pub name: String,
    pub skin_id: String,
    pub skin: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerListInput {
    Add(Vec<PlayerListEntryOwned>),
    Remove(Vec<[u8; 16]>),
}

pub fn parse_player_list(payload: &[u8]) -> Result<PlayerListInput> {
    let mut r = Reader::new(payload);
    let kind = r.u8()?;
    let count = r.uvarint()? as usize;
    match kind {
        PLAYER_LIST_TYPE_ADD => {
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let uuid = r.uuid_wire()?;
                let entity_unique_id = r.varlong()?;
                let name = r.string()?;
                let skin_id = r.string()?;
                let skin = r.blob()?.to_vec();
                entries.push(PlayerListEntryOwned {
                    uuid,
                    entity_unique_id,
                    name,
                    skin_id,
                    skin,
                });
            }
            Ok(PlayerListInput::Add(entries))
        }
        PLAYER_LIST_TYPE_REMOVE => {
            let mut uuids = Vec::with_capacity(count);
            for _ in 0..count {
                uuids.push(r.uuid_wire()?);
            }
            Ok(PlayerListInput::Remove(uuids))
        }
        _ => Ok(PlayerListInput::Remove(Vec::new())),
    }
}

pub fn player_list_remove(uuids: &[[u8; 16]]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::PLAYER_LIST);
    w.u8(PLAYER_LIST_TYPE_REMOVE);
    w.uvarint(uuids.len() as u32);
    for u in uuids {
        w.uuid_wire(u);
    }
    w.into_vec()
}
pub fn add_player(
    uuid: [u8; 16],
    name: &str,
    entity_unique_id: i64,
    entity_runtime_id: u64,
    pos: (f32, f32, f32),
    pitch: f32,
    yaw: f32,
    item: &Item,
    metadata: &Metadata,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ADD_PLAYER);
    w.uuid_wire(&uuid);
    w.string(name);
    w.varlong(entity_unique_id);
    w.uvarlong(entity_runtime_id);
    w.vec3f(pos.0, pos.1, pos.2);
    w.vec3f(0.0, 0.0, 0.0); // motion
    w.le_f32(pitch);
    w.le_f32(yaw);
    w.le_f32(yaw); // pitch, headYaw, yaw
    item.write(&mut w);
    types::write_metadata(&mut w, metadata);
    // 1.1.5 AddPlayer ends after metadata (LiteCore reference)
    w.into_vec()
}
pub fn move_player(
    entity_runtime_id: u64,
    x: f32,
    y: f32,
    z: f32,
    pitch: f32,
    yaw: f32,
    head_yaw: f32,
    mode: u8,
    on_ground: bool,
    other_eid: u64,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::MOVE_PLAYER);
    w.uvarlong(entity_runtime_id);
    w.vec3f(x, y, z);
    w.le_f32(pitch);
    w.le_f32(yaw);
    w.le_f32(head_yaw);
    w.u8(mode);
    w.bool(on_ground);
    w.uvarlong(other_eid);
    if mode == 2 {
        w.le_i32(0);
        w.le_i32(0);
    }
    w.into_vec()
}
pub fn move_player_with_head_yaw(
    entity_runtime_id: u64,
    pos: (f32, f32, f32),
    pitch: f32,
    yaw: f32,
    head_yaw: f32,
    mode: u8,
    on_ground: bool,
) -> Vec<u8> {
    move_player(
        entity_runtime_id,
        pos.0,
        pos.1,
        pos.2,
        pitch,
        yaw,
        head_yaw,
        mode,
        on_ground,
        0,
    )
}
// TextPacket (0x09) types, protocol-113.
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
pub fn full_chunk_data(chunk_x: i32, chunk_z: i32, data: &[u8]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::FULL_CHUNK_DATA);
    w.varint(chunk_x);
    w.varint(chunk_z);
    w.blob(data);
    w.into_vec()
}
pub fn chunk_radius_updated(radius: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CHUNK_RADIUS_UPDATED);
    w.varint(radius);
    w.into_vec()
}
pub fn set_commands_enabled(enabled: bool) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SET_COMMANDS_ENABLED);
    w.bool(enabled);
    w.into_vec()
}
pub fn set_entity_data(entity_runtime_id: u64, metadata: &Metadata) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SET_ENTITY_DATA);
    w.uvarlong(entity_runtime_id);
    types::write_metadata(&mut w, metadata);
    w.into_vec()
}
pub fn set_health(health: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SET_HEALTH);
    w.varint(health);
    w.into_vec()
}
pub fn set_player_game_type(gamemode: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SET_PLAYER_GAME_TYPE);
    w.varint(gamemode);
    w.into_vec()
}
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerAttribute<'a> {
    pub name: &'a str,
    pub min: f32,
    pub max: f32,
    pub value: f32,
    pub default: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlayerAttributeOwned {
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub value: f32,
    pub default: f32,
}

pub const DEFAULT_PLAYER_ATTRIBUTES: [PlayerAttribute<'static>; 8] = [
    PlayerAttribute {
        name: "minecraft:absorption",
        min: 0.0,
        max: 3.4e38,
        value: 0.0,
        default: 0.0,
    },
    PlayerAttribute {
        name: "minecraft:player.saturation",
        min: 0.0,
        max: 20.0,
        value: 20.0,
        default: 20.0,
    },
    PlayerAttribute {
        name: "minecraft:player.exhaustion",
        min: 0.0,
        max: 5.0,
        value: 0.0,
        default: 0.0,
    },
    PlayerAttribute {
        name: "minecraft:knockback_resistance",
        min: 0.0,
        max: 1.0,
        value: 0.0,
        default: 0.0,
    },
    PlayerAttribute {
        name: "minecraft:player.hunger",
        min: 0.0,
        max: 20.0,
        value: 20.0,
        default: 20.0,
    },
    PlayerAttribute {
        name: "minecraft:player.level",
        min: 0.0,
        max: 24791.0,
        value: 0.0,
        default: 0.0,
    },
    PlayerAttribute {
        name: "minecraft:player.experience",
        min: 0.0,
        max: 1.0,
        value: 0.0,
        default: 0.0,
    },
    PlayerAttribute {
        name: "minecraft:health",
        min: 0.0,
        max: 20.0,
        value: 20.0,
        default: 20.0,
    },
];

/// `UpdateAttributesPacket` (0x1e), protocol-113 layout.
/// Per-entry order: min, max, value, default, name.
pub fn update_attributes_for(entity_runtime_id: u64, attrs: &[PlayerAttribute<'_>]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::UPDATE_ATTRIBUTES);
    w.uvarlong(entity_runtime_id);
    w.uvarint(attrs.len() as u32);
    for a in attrs {
        w.le_f32(a.min);
        w.le_f32(a.max);
        w.le_f32(a.value);
        w.le_f32(a.default);
        w.string(a.name);
    }
    w.into_vec()
}

/// Convenience: default player attributes.
pub fn update_attributes(entity_runtime_id: u64) -> Vec<u8> {
    update_attributes_for(entity_runtime_id, &DEFAULT_PLAYER_ATTRIBUTES)
}

#[derive(Debug, Clone, PartialEq)]
pub struct UpdateAttributesInput {
    pub entity_runtime_id: u64,
    pub entries: Vec<PlayerAttributeOwned>,
}

pub fn parse_update_attributes(payload: &[u8]) -> Result<UpdateAttributesInput> {
    let mut r = Reader::new(payload);
    let entity_runtime_id = r.uvarlong()?;
    let count = r.uvarint()? as usize;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let min = r.le_f32()?;
        let max = r.le_f32()?;
        let value = r.le_f32()?;
        let default = r.le_f32()?;
        let name = r.string()?;
        entries.push(PlayerAttributeOwned {
            name,
            min,
            max,
            value,
            default,
        });
    }
    Ok(UpdateAttributesInput {
        entity_runtime_id,
        entries,
    })
}
pub fn container_set_content(
    window_id: u8,
    entity_id: i64,
    slots: &[Item],
    hotbar: &[i32],
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CONTAINER_SET_CONTENT);
    // LiteCore 1.1.5 ContainerSetContentPacket layout.
    w.uvarint(window_id as u32);
    w.varint(entity_id as i32); // targetEid (putEntityId = putVarInt)
    w.uvarint(slots.len() as u32);
    for s in slots {
        s.write(&mut w);
    }
    if window_id == 0 {
        w.uvarint(hotbar.len() as u32);
        for &h in hotbar {
            w.varint(h);
        }
    } else {
        w.uvarint(0);
    }
    w.into_vec()
}
pub fn container_set_slot(
    window_id: u8,
    slot: i32,
    hotbar_slot: i32,
    item: &Item,
    selected_slot: i32,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CONTAINER_SET_SLOT);
    w.u8(window_id);
    w.varint(slot);
    w.varint(hotbar_slot);
    item.write(&mut w);
    w.varint(selected_slot);
    w.into_vec()
}
pub fn container_open(
    window_id: u8,
    window_type: u8,
    x: i32,
    y: i32,
    z: i32,
    entity_unique_id: i64,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CONTAINER_OPEN);
    w.u8(window_id);
    w.u8(window_type);
    w.block_pos(x, y, z);
    w.varlong(entity_unique_id);
    w.into_vec()
}
pub fn container_close(window_id: u8) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CONTAINER_CLOSE);
    w.u8(window_id);
    w.into_vec()
}
pub fn crafting_data() -> Vec<u8> {
    // The small vanilla starter set is enough for the first progression
    // loop and, unlike an empty recipe table, lets 1.1.x clients open the
    // crafting screen with usable recipes.
    let recipes = [
        CraftingRecipe::Shapeless {
            input: vec![Item::new(17, 0, 1)],
            output: vec![Item::new(5, 0, 4)],
            uuid: *b"pl-log-recipe-01",
        },
        CraftingRecipe::Shapeless {
            input: vec![Item::new(5, 0, 2)],
            output: vec![Item::new(280, 0, 4)],
            uuid: *b"pl-stk-recipe-01",
        },
        CraftingRecipe::Shaped {
            width: 2,
            height: 2,
            input: vec![Item::new(5, 0, 1); 4],
            output: vec![Item::new(58, 0, 1)],
            uuid: *b"purelegacy-wb-01",
        },
    ];
    crafting_data_full(&recipes, true)
}
pub fn remove_entity(entity_unique_id: i64) -> Vec<u8> {
    let mut w = Writer::with_id(ids::REMOVE_ENTITY);
    w.varlong(entity_unique_id);
    w.into_vec()
}
// `UpdateBlock` (0x16) flags, protocol-113 `UpdateBlockPacket.FLAG_*`.
pub const UPDATE_BLOCK_FLAG_NEIGHBORS: u32 = 0b0001;
pub const UPDATE_BLOCK_FLAG_NETWORK: u32 = 0b0010;
pub const UPDATE_BLOCK_FLAG_NOGRAPHIC: u32 = 0b0100;
pub const UPDATE_BLOCK_FLAG_PRIORITY: u32 = 0b1000;
pub const UPDATE_BLOCK_FLAG_ALL: u32 = UPDATE_BLOCK_FLAG_NEIGHBORS | UPDATE_BLOCK_FLAG_NETWORK;
pub const UPDATE_BLOCK_FLAG_ALL_PRIORITY: u32 = UPDATE_BLOCK_FLAG_ALL | UPDATE_BLOCK_FLAG_PRIORITY;

/// `UpdateBlockPacket` (0x16), protocol-113 layout: blockPos, `blockId` uvarint,
/// `mask` uvarint `(flags << 4) | blockData`. `block_data` is masked to 4 bits; no separate layer.
pub fn update_block(x: i32, y: i32, z: i32, block_id: u32, block_data: u8, flags: u32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::UPDATE_BLOCK);
    let mask = ((flags & 0x0f) << 4) | ((block_data as u32) & 0x0f);
    w.block_pos(x, y, z);
    w.uvarint(block_id);
    w.uvarint(mask);
    w.into_vec()
}

/// Parse `UpdateBlock` (0x16), protocol-113 layout. Returns (x, y, z, block_id, block_data, flags).
pub fn parse_update_block(payload: &[u8]) -> Result<(i32, i32, i32, u32, u8, u32)> {
    let mut r = Reader::new(payload);
    let (x, y, z) = r.block_pos()?;
    let block_id = r.uvarint()?;
    let mask = r.uvarint()?;
    Ok((x, y, z, block_id, (mask & 0x0f) as u8, (mask >> 4) & 0x0f))
}
pub fn block_entity_data(x: i32, y: i32, z: i32, named_tag: &[u8]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::BLOCK_ENTITY_DATA);
    w.block_pos(x, y, z);
    w.bytes(named_tag);
    w.into_vec()
}
pub fn animate(action: i32, entity_runtime_id: u64) -> Vec<u8> {
    animate_with_float(action, entity_runtime_id, None)
}
pub fn animate_with_float(action: i32, entity_runtime_id: u64, float: Option<f32>) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ANIMATE);
    w.varint(action);
    w.uvarlong(entity_runtime_id);
    if action & 0x80 != 0 {
        w.le_f32(float.unwrap_or(0.0));
    }
    w.into_vec()
}
pub fn mob_equipment(
    entity_runtime_id: u64,
    item: &Item,
    inventory_slot: u8,
    hotbar_slot: u8,
    window_id: u8,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::MOB_EQUIPMENT);
    w.uvarlong(entity_runtime_id);
    item.write(&mut w);
    w.u8(inventory_slot);
    w.u8(hotbar_slot);
    w.u8(window_id);
    w.into_vec()
}
pub fn mob_armor_equipment(entity_runtime_id: u64, armor: &[Item; 4]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::MOB_ARMOR_EQUIPMENT);
    w.uvarlong(entity_runtime_id);
    for item in armor {
        item.write(&mut w);
    }
    w.into_vec()
}
/// `RespawnPacket` (0x2d) state values.
///
/// Protocol 113 (1.1.5) carries only the position, so these values are not
/// written on the wire. They document the later (protocol 385+) state machine
/// and are kept for callers that mirror it.
pub const RESPAWN_STATE_SEARCHING_FOR_SPAWN: u8 = 0;
pub const RESPAWN_STATE_READY_TO_SPAWN: u8 = 1;
pub const RESPAWN_STATE_CLIENT_READY_TO_SPAWN: u8 = 2;

/// Build a `RespawnPacket` (0x2d) for protocol 113.
///
/// The wire layout is a single `vec3f` (three little-endian `f32`): the
/// position the client should respawn at, normally eye height. The state byte
/// and actor runtime id were added in protocol 385, so position-only is the
/// complete packet for 1.1.5.
pub fn respawn(x: f32, y: f32, z: f32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::RESPAWN);
    w.vec3f(x, y, z);
    w.into_vec()
}
// SetTitle (0x59) type constants, protocol-113 SetTitlePacket.
pub const SET_TITLE_TYPE_CLEAR: i32 = 0;
pub const SET_TITLE_TYPE_RESET: i32 = 1;
pub const SET_TITLE_TYPE_TITLE: i32 = 2;
pub const SET_TITLE_TYPE_SUBTITLE: i32 = 3;
pub const SET_TITLE_TYPE_ACTION_BAR: i32 = 4;
pub const SET_TITLE_TYPE_TIMES: i32 = 5;

pub fn set_title(type_: i32, text: &str, fade_in: i32, stay: i32, fade_out: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SET_TITLE);
    w.varint(type_);
    w.string(text);
    w.varint(fade_in);
    w.varint(stay);
    w.varint(fade_out);
    w.into_vec()
}

pub fn parse_set_title(payload: &[u8]) -> Result<(i32, String, i32, i32, i32)> {
    let mut r = Reader::new(payload);
    let type_ = r.varint()?;
    let text = r.string()?;
    let fade_in = r.varint()?;
    let stay = r.varint()?;
    let fade_out = r.varint()?;
    Ok((type_, text, fade_in, stay, fade_out))
}
pub fn play_sound(name: &str, x: i32, y: i32, z: i32, volume: f32, pitch: f32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::PLAY_SOUND);
    w.string(name);
    w.block_pos(x, y, z);
    w.le_f32(volume);
    w.le_f32(pitch);
    w.into_vec()
}
pub fn stop_sound(name: &str, stop_all: bool) -> Vec<u8> {
    let mut w = Writer::with_id(ids::STOP_SOUND);
    w.string(name);
    w.bool(stop_all);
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
pub fn parse_set_time(payload: &[u8]) -> Result<i32> {
    let mut r = Reader::new(payload);
    r.varint()
}
pub fn parse_set_difficulty(payload: &[u8]) -> Result<u32> {
    let mut r = Reader::new(payload);
    r.uvarint()
}
pub fn parse_set_commands_enabled(payload: &[u8]) -> Result<bool> {
    let mut r = Reader::new(payload);
    r.bool()
}
pub fn parse_set_health(payload: &[u8]) -> Result<i32> {
    let mut r = Reader::new(payload);
    r.varint()
}
pub fn parse_chunk_radius_updated(payload: &[u8]) -> Result<i32> {
    let mut r = Reader::new(payload);
    r.varint()
}
pub fn parse_remove_entity(payload: &[u8]) -> Result<i64> {
    let mut r = Reader::new(payload);
    r.varlong()
}
pub fn parse_set_spawn_position(payload: &[u8]) -> Result<(i32, i32, i32, i32, bool)> {
    let mut r = Reader::new(payload);
    let t = r.varint()?;
    let (x, y, z) = r.block_pos()?;
    let forced = r.bool()?;
    Ok((t, x, y, z, forced))
}
pub fn parse_set_entity_motion(payload: &[u8]) -> Result<(u64, f32, f32, f32)> {
    let mut r = Reader::new(payload);
    let eid = r.uvarlong()?;
    let (x, y, z) = r.vec3f()?;
    Ok((eid, x, y, z))
}
pub fn parse_move_entity(payload: &[u8]) -> Result<(u64, f32, f32, f32, u8, u8, u8, bool, bool)> {
    let mut r = Reader::new(payload);
    let eid = r.uvarlong()?;
    let (x, y, z) = r.vec3f()?;
    let pitch = r.u8()?;
    let head_yaw = r.u8()?;
    let yaw = r.u8()?;
    let on_ground = r.bool()?;
    let teleported = r.bool()?;
    Ok((eid, x, y, z, pitch, head_yaw, yaw, on_ground, teleported))
}
pub fn parse_take_item_entity(payload: &[u8]) -> Result<(u64, u64)> {
    let mut r = Reader::new(payload);
    let target = r.uvarlong()?;
    let eid = r.uvarlong()?;
    Ok((target, eid))
}
pub fn show_credits(entity_runtime_id: u64, status: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SHOW_CREDITS);
    w.uvarlong(entity_runtime_id);
    w.varint(status);
    w.into_vec()
}

pub fn camera(entity_runtime_id: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CAMERA);
    w.varint(entity_runtime_id as i64 as i32);
    w.varint(entity_runtime_id);
    w.into_vec()
} // best-effort

pub fn parse_camera(payload: &[u8]) -> Result<(i32, i32)> {
    let mut r = Reader::new(payload);
    let a = r.varint()?;
    let b = r.varint()?;
    Ok((a, b))
}
pub fn set_entity_motion(entity_runtime_id: u64, x: f32, y: f32, z: f32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SET_ENTITY_MOTION);
    w.uvarlong(entity_runtime_id);
    w.vec3f(x, y, z);
    w.into_vec()
}
pub fn move_entity(
    entity_runtime_id: u64,
    x: f32,
    y: f32,
    z: f32,
    pitch: u8,
    yaw: u8,
    head_yaw: u8,
    on_ground: bool,
    teleported: bool,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::MOVE_ENTITY);
    w.uvarlong(entity_runtime_id);
    w.vec3f(x, y, z);
    w.u8(pitch);
    w.u8(head_yaw);
    w.u8(yaw);
    w.bool(on_ground);
    w.bool(teleported);
    w.into_vec()
}
pub fn add_item_entity(
    entity_unique_id: i64,
    entity_runtime_id: u64,
    item: &Item,
    x: f32,
    y: f32,
    z: f32,
    vx: f32,
    vy: f32,
    vz: f32,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ADD_ITEM_ENTITY);
    w.varlong(entity_unique_id);
    w.uvarlong(entity_runtime_id);
    item.write(&mut w);
    w.vec3f(x, y, z);
    w.vec3f(vx, vy, vz);
    // 1.1.5 AddItemEntity has no metadata tail (LiteCore reference)
    w.into_vec()
}
pub fn take_item_entity(target_runtime_id: u64, item_runtime_id: u64) -> Vec<u8> {
    let mut w = Writer::with_id(ids::TAKE_ITEM_ENTITY);
    w.uvarlong(target_runtime_id);
    w.uvarlong(item_runtime_id);
    w.into_vec()
}
pub fn entity_event(entity_runtime_id: u64, event: u8, data: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ENTITY_EVENT);
    w.uvarlong(entity_runtime_id);
    w.u8(event);
    w.varint(data);
    w.into_vec()
}

pub fn level_event(event_id: i32, x: f32, y: f32, z: f32, data: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::LEVEL_EVENT);
    w.varint(event_id);
    w.vec3f(x, y, z);
    w.varint(data);
    w.into_vec()
}

pub fn parse_level_event(payload: &[u8]) -> Result<(i32, f32, f32, f32, i32)> {
    let mut r = Reader::new(payload);
    let event_id = r.varint()?;
    let (x, y, z) = r.vec3f()?;
    let data = r.varint()?;
    Ok((event_id, x, y, z, data))
}
pub fn level_sound_event(
    sound: u8,
    x: f32,
    y: f32,
    z: f32,
    extra_data: i32,
    pitch: i32,
    unknown_bool: bool,
    disable_relative_volume: bool,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::LEVEL_SOUND_EVENT);
    w.u8(sound);
    w.vec3f(x, y, z);
    w.varint(extra_data);
    w.varint(pitch);
    w.bool(unknown_bool);
    w.bool(disable_relative_volume);
    w.into_vec()
}
pub fn destroy_block_particle(x: f32, y: f32, z: f32, block_id: u8, block_meta: u8) -> Vec<u8> {
    level_event(
        crate::particles::EVENT_PARTICLE_DESTROY,
        x,
        y,
        z,
        block_id as i32 | ((block_meta as i32) << 8),
    )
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
pub fn parse_request_chunk_radius(payload: &[u8]) -> Result<i32> {
    let mut r = Reader::new(payload);
    r.varint()
}

#[derive(Debug, Clone, Copy)]
pub struct EventInput {
    pub player_runtime_id: u64,
    pub event_type: i32,
    pub event_data: i32,
}
pub fn parse_event(payload: &[u8]) -> Result<EventInput> {
    let mut r = Reader::new(payload);
    Ok(EventInput {
        player_runtime_id: r.uvarlong()?,
        event_type: r.varint()?,
        event_data: r.varint()?,
    })
}
/// `AdventureSettingsPacket` (0x37), protocol 113.
///
/// Raw `flags` bitmask (see `ADVENTURE_FLAG_*`) plus `userPermission` (one of
/// `ADVENTURE_PERMISSION_*`); convenience getters expose each named ability.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AdventureSettingsInput {
    pub flags: u32,
    pub permission: u32,
}
impl AdventureSettingsInput {
    pub fn new(flags: u32, permission: u32) -> Self {
        Self { flags, permission }
    }
    /// Construct from a raw `flags` bitmask and `permission`.
    pub fn from_flags(flags: u32, permission: u32) -> Self {
        Self::new(flags, permission)
    }
    pub fn flags(&self) -> u32 {
        self.flags
    }
    pub fn permission(&self) -> u32 {
        self.permission
    }
    /// Re-encode this packet for protocol 113.
    pub fn encode(&self) -> Vec<u8> {
        adventure_settings(self.flags, self.permission)
    }
    fn has_flag(&self, flag: u32) -> bool {
        (self.flags & flag) != 0
    }
    pub fn world_immutable(&self) -> bool {
        self.has_flag(ADVENTURE_FLAG_WORLD_IMMUTABLE)
    }
    pub fn no_pvp(&self) -> bool {
        self.has_flag(ADVENTURE_FLAG_NO_PVP)
    }
    pub fn no_pvm(&self) -> bool {
        self.has_flag(ADVENTURE_FLAG_NO_PVM)
    } // alias/legacy
    pub fn no_mvp(&self) -> bool {
        self.has_flag(ADVENTURE_FLAG_NO_MVP)
    }
    pub fn auto_jump(&self) -> bool {
        self.has_flag(ADVENTURE_FLAG_AUTO_JUMP)
    }
    pub fn allow_flight(&self) -> bool {
        self.has_flag(ADVENTURE_FLAG_ALLOW_FLIGHT)
    }
    pub fn no_clip(&self) -> bool {
        self.has_flag(ADVENTURE_FLAG_NO_CLIP)
    }
    pub fn world_builder(&self) -> bool {
        self.has_flag(ADVENTURE_FLAG_WORLD_BUILDER)
    }
    pub fn flying(&self) -> bool {
        self.has_flag(ADVENTURE_FLAG_IS_FLYING)
    }
    pub fn is_flying(&self) -> bool {
        self.flying()
    }
    pub fn muted(&self) -> bool {
        self.has_flag(ADVENTURE_FLAG_MUTED)
    }
}
/// Parse a protocol-113 `AdventureSettingsPacket` body.
///
/// The body is exactly two unsigned LEB128 varints: `flags` then
/// `userPermission`. No u32-LE fallback; truncated, empty or overflowing
/// inputs are rejected.
pub fn parse_adventure_settings(payload: &[u8]) -> Result<AdventureSettingsInput> {
    let mut r = Reader::new(payload);
    let flags = r.uvarint()?;
    let permission = r.uvarint()?;
    Ok(AdventureSettingsInput { flags, permission })
}
pub fn parse_set_player_game_type(payload: &[u8]) -> Result<i32> {
    let mut r = Reader::new(payload);
    r.varint()
}
#[derive(Debug, Clone, Copy)]
pub struct SpawnExperienceOrbInput {
    pub position: (f32, f32, f32),
    pub amount: i32,
}
pub fn parse_spawn_experience_orb(payload: &[u8]) -> Result<SpawnExperienceOrbInput> {
    let mut r = Reader::new(payload);
    let position = r.vec3f()?;
    Ok(SpawnExperienceOrbInput {
        position,
        amount: r.varint()?,
    })
}
#[derive(Debug, Clone, Copy)]
pub struct ShowCreditsInput {
    pub player_eid: u64,
    pub status: i32,
}
pub fn parse_show_credits(payload: &[u8]) -> Result<ShowCreditsInput> {
    let mut r = Reader::new(payload);
    Ok(ShowCreditsInput {
        player_eid: r.uvarlong()?,
        status: r.varint()?,
    })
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
pub struct MovePlayerInput {
    pub entity_runtime_id: u64,
    pub position: (f32, f32, f32),
    pub pitch: f32,
    pub yaw: f32,
    pub head_yaw: f32,
    pub body_yaw: f32,
    pub mode: u8,
    pub on_ground: bool,
    pub riding_runtime_id: u64,
    pub teleport_int1: i32,
    pub teleport_int2: i32,
}
pub fn parse_move_player(payload: &[u8]) -> Result<MovePlayerInput> {
    let mut r = Reader::new(payload);
    let entity_runtime_id = r.uvarlong()?;
    let position = r.vec3f()?;
    let pitch = r.le_f32()?;
    let yaw = r.le_f32()?;
    let head_yaw = r.le_f32()?;
    let mode = r.u8()?;
    let on_ground = r.bool()?;
    let riding_runtime_id = r.uvarlong().unwrap_or(0);
    let (teleport_int1, teleport_int2) = if mode == 2 {
        (r.le_i32().unwrap_or(0), r.le_i32().unwrap_or(0))
    } else {
        (0, 0)
    };
    Ok(MovePlayerInput {
        entity_runtime_id,
        position,
        pitch,
        yaw,
        head_yaw,
        body_yaw: head_yaw,
        mode,
        on_ground,
        riding_runtime_id,
        teleport_int1,
        teleport_int2,
    })
}

#[derive(Debug, Clone)]
pub struct PlayerActionInput {
    pub entity_runtime_id: u64,
    pub action: i32,
    pub position: (i32, i32, i32),
    pub face: i32,
}
pub fn parse_player_action(payload: &[u8]) -> Result<PlayerActionInput> {
    let mut r = Reader::new(payload);
    let entity_runtime_id = r.uvarlong()?;
    let action = r.varint()?;
    let (x, y, z) = r.block_pos()?;
    let face = r.varint().unwrap_or(0);
    Ok(PlayerActionInput {
        entity_runtime_id,
        action,
        position: (x, y, z),
        face,
    })
}

pub fn parse_remove_block(payload: &[u8]) -> Result<(i32, i32, i32)> {
    let mut r = Reader::new(payload);
    r.block_pos()
}

#[derive(Debug, Clone)]
pub struct UseItemInput {
    pub position: (i32, i32, i32),
    pub block_id: i32,
    pub face: i32,
    pub click: (f32, f32, f32),
    pub player: (f32, f32, f32),
    pub item: Item,
}
pub fn parse_use_item(payload: &[u8]) -> Result<UseItemInput> {
    let mut r = Reader::new(payload);
    let (x, y, z) = r.block_pos()?;
    let block_id = r.varint()?;
    let face = r.varint()?;
    let click = r.vec3f()?;
    let player = r.vec3f()?;
    let _slot = r.varint().ok();
    let item = Item::read(&mut r).unwrap_or(Item::AIR);
    Ok(UseItemInput {
        position: (x, y, z),
        block_id,
        face,
        click,
        player,
        item,
    })
}

#[derive(Debug, Clone)]
pub struct AnimateInput {
    pub action: i32,
    pub entity_runtime_id: u64,
    pub float: Option<f32>,
}
pub fn parse_animate(payload: &[u8]) -> Result<AnimateInput> {
    let mut r = Reader::new(payload);
    let action = r.varint()?;
    let entity_runtime_id = r.uvarlong()?;
    let float = if action & 0x80 != 0 {
        Some(r.le_f32()?)
    } else {
        None
    };
    Ok(AnimateInput {
        action,
        entity_runtime_id,
        float,
    })
}

#[derive(Debug, Clone)]
pub struct ContainerCloseInput {
    pub window_id: u8,
}
pub fn parse_container_close(payload: &[u8]) -> Result<ContainerCloseInput> {
    let mut r = Reader::new(payload);
    Ok(ContainerCloseInput { window_id: r.u8()? })
}

#[derive(Debug, Clone)]
pub struct ContainerSetSlotInput {
    pub window_id: u8,
    pub slot: i32,
    pub hotbar_slot: i32,
    pub item: Item,
    pub selected_slot: i32,
}
pub fn parse_container_set_slot(payload: &[u8]) -> Result<ContainerSetSlotInput> {
    let mut r = Reader::new(payload);
    Ok(ContainerSetSlotInput {
        window_id: r.u8()?,
        slot: r.varint()?,
        hotbar_slot: r.varint()?,
        item: Item::read(&mut r)?,
        selected_slot: r.varint().unwrap_or(0),
    })
}

#[derive(Debug, Clone)]
pub struct InteractInput {
    pub action: u8,
    pub target_runtime_id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
pub fn parse_interact(payload: &[u8]) -> Result<InteractInput> {
    let mut r = Reader::new(payload);
    let action = r.u8()?;
    let target_runtime_id = r.uvarlong()?;
    let (x, y, z) = if action == 3 {
        r.vec3f()?
    } else {
        (0.0, 0.0, 0.0)
    };
    Ok(InteractInput {
        action,
        target_runtime_id,
        x,
        y,
        z,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct RespawnInput {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
/// Decode the `vec3f` body of a protocol-113 `RespawnPacket`.
///
/// 1.1.5 clients normally respawn via `PlayerActionPacket` (`ACTION_RESPAWN`),
/// but some send this packet directly, so the body is accepted as well.
pub fn parse_respawn(payload: &[u8]) -> Result<RespawnInput> {
    let mut r = Reader::new(payload);
    let (x, y, z) = r.vec3f()?;
    Ok(RespawnInput { x, y, z })
}

#[derive(Debug, Clone)]
pub struct DropItemInput {
    pub type_: u8,
    pub item: Item,
}
pub fn parse_drop_item(payload: &[u8]) -> Result<DropItemInput> {
    let mut r = Reader::new(payload);
    let type_ = r.u8()?;
    let item = Item::read(&mut r)?;
    Ok(DropItemInput { type_, item })
}

#[derive(Debug, Clone)]
pub struct EntityEventInput {
    pub entity_runtime_id: u64,
    pub event: u8,
    pub data: i32,
}
pub fn parse_entity_event(payload: &[u8]) -> Result<EntityEventInput> {
    let mut r = Reader::new(payload);
    Ok(EntityEventInput {
        entity_runtime_id: r.uvarlong()?,
        event: r.u8()?,
        data: r.varint().unwrap_or(0),
    })
}

#[derive(Debug, Clone)]
pub struct MobEquipmentInput {
    pub entity_runtime_id: u64,
    pub item: Item,
    pub inventory_slot: u8,
    pub hotbar_slot: u8,
    pub window_id: u8,
}
pub fn parse_mob_equipment(payload: &[u8]) -> Result<MobEquipmentInput> {
    let mut r = Reader::new(payload);
    Ok(MobEquipmentInput {
        entity_runtime_id: r.uvarlong()?,
        item: Item::read(&mut r)?,
        inventory_slot: r.u8()?,
        hotbar_slot: r.u8()?,
        window_id: r.u8()?,
    })
}

#[derive(Debug, Clone)]
pub struct MobArmorEquipmentInput {
    pub entity_runtime_id: u64,
    pub slots: [Item; 4],
}
pub fn parse_mob_armor_equipment(payload: &[u8]) -> Result<MobArmorEquipmentInput> {
    let mut r = Reader::new(payload);
    let entity_runtime_id = r.uvarlong()?;
    Ok(MobArmorEquipmentInput {
        entity_runtime_id,
        slots: [
            Item::read(&mut r)?,
            Item::read(&mut r)?,
            Item::read(&mut r)?,
            Item::read(&mut r)?,
        ],
    })
}

#[derive(Debug, Clone, Default)]
pub struct CommandOriginData {
    pub origin_type: String,
    pub uuid: [u8; 16],
    pub request_id: String,
    pub player_actor_unique_id: i64,
}
#[derive(Debug, Clone, Default)]
pub struct CommandStepInput {
    pub command: String,
    pub overload: String,
    pub uvar1: u32,
    pub current_step: u32,
    pub done: bool,
    pub client_id: u64,
    pub input_json: String,
    pub output_json: String,
    pub origin: CommandOriginData,
}
pub fn parse_command_step_lenient(payload: &[u8]) -> Result<CommandStepInput> {
    let mut r = Reader::new(payload);
    let command = r.string().unwrap_or_default();
    let overload = r.string().unwrap_or_default();
    let uvar1 = r.uvarint().unwrap_or(0);
    let current_step = r.uvarint().unwrap_or(0);
    let done = r.bool().unwrap_or(false);
    let client_id = r.uvarlong().unwrap_or(0);
    let input_json = r.string().unwrap_or_default();
    let output_json = r.string().unwrap_or_default();
    let mut origin = CommandOriginData::default();
    if r.remaining() > 0 {
        origin.origin_type = r.string().unwrap_or_default();
        if r.remaining() >= 16 {
            origin.uuid = r.uuid_wire().unwrap_or([0u8; 16]);
        }
        origin.request_id = r.string().unwrap_or_default();
        origin.player_actor_unique_id = r.varlong().unwrap_or(0);
    }
    Ok(CommandStepInput {
        command,
        overload,
        uvar1,
        current_step,
        done,
        client_id,
        input_json,
        output_json,
        origin,
    })
}

#[derive(Debug, Clone)]
pub struct CommandBlockUpdateInput {
    pub is_block: bool,
    pub position: Option<(i32, i32, i32)>,
    pub mode: Option<u32>,
    pub redstone_mode: Option<bool>,
    pub conditional: Option<bool>,
    pub minecart_runtime_id: Option<u64>,
    pub command: String,
    pub last_output: String,
    pub name: String,
    pub track_output: bool,
}
pub fn parse_command_block_update(payload: &[u8]) -> Result<CommandBlockUpdateInput> {
    let mut r = Reader::new(payload);
    let is_block = r.bool()?;
    let (mut x, mut y, mut z) = (0, 0, 0);
    let mut command_block_mode = 0;
    let mut is_redstone_mode = false;
    let mut is_conditional = false;
    let mut minecart_eid = 0;
    if is_block {
        let p = r.block_pos()?;
        x = p.0;
        y = p.1;
        z = p.2;
        command_block_mode = r.uvarint()?;
        is_redstone_mode = r.bool()?;
        is_conditional = r.bool()?;
    } else {
        minecart_eid = r.uvarlong()?;
    }
    let command = r.string()?;
    let last_output = r.string()?;
    let name = r.string()?;
    let track_output = r.bool().unwrap_or(false);
    Ok(CommandBlockUpdateInput {
        is_block,
        position: Some((x, y, z)),
        mode: Some(command_block_mode),
        redstone_mode: Some(is_redstone_mode),
        conditional: Some(is_conditional),
        minecart_runtime_id: Some(minecart_eid),
        command,
        last_output,
        name,
        track_output,
    })
}

pub const BOSS_EVENT_SHOW: u32 = 0;
pub const BOSS_EVENT_REGISTER_PLAYER: u32 = 1;
pub const BOSS_EVENT_HIDE: u32 = 2;
pub const BOSS_EVENT_UNREGISTER_PLAYER: u32 = 3;
pub const BOSS_EVENT_HEALTH_PERCENT: u32 = 4;
pub const BOSS_EVENT_TITLE: u32 = 5;
pub const BOSS_EVENT_TEXTURE: u32 = 7;

#[derive(Debug, Clone)]
pub struct BossEventInput {
    pub boss_eid: i64,
    pub event_type: u32,
    pub player_eid: Option<i64>,
    pub health_percent: Option<f32>,
    pub title: Option<String>,
    pub unknown_short: Option<u16>,
    pub color: Option<u32>,
    pub overlay: Option<u32>,
}
pub fn parse_boss_event(payload: &[u8]) -> Result<BossEventInput> {
    let mut r = Reader::new(payload);
    let boss_eid = r.varlong()?;
    let event_type = r.uvarint()?;
    let mut out = BossEventInput {
        boss_eid,
        event_type,
        player_eid: None,
        health_percent: None,
        title: None,
        unknown_short: None,
        color: None,
        overlay: None,
    };
    match event_type {
        BOSS_EVENT_REGISTER_PLAYER | BOSS_EVENT_UNREGISTER_PLAYER => {
            out.player_eid = Some(r.varlong()?);
        }
        // Protocol-113 reference uses fall-through: SHOW reads title + health
        // + unknownShort + color + overlay; no trailing playerEid.
        BOSS_EVENT_SHOW => {
            out.title = Some(r.string()?);
            out.health_percent = Some(r.le_f32()?);
            out.unknown_short = Some(r.le_u16()?);
            out.color = Some(r.uvarint()?);
            out.overlay = Some(r.uvarint()?);
        }
        BOSS_EVENT_HEALTH_PERCENT => {
            out.health_percent = Some(r.le_f32()?);
        }
        BOSS_EVENT_TITLE => {
            out.title = Some(r.string()?);
        }
        BOSS_EVENT_TYPE_UNKNOWN_6 => {
            out.unknown_short = Some(r.le_u16()?);
            out.color = Some(r.uvarint()?);
            out.overlay = Some(r.uvarint()?);
        }
        BOSS_EVENT_TEXTURE => {
            out.color = Some(r.uvarint()?);
            out.overlay = Some(r.uvarint()?);
        }
        _ => {}
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct LevelSoundEventInput {
    pub sound: u8,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub extra_data: i32,
    pub pitch: i32,
    pub unknown_bool: bool,
    pub disable_relative_volume: bool,
}
pub fn parse_level_sound_event(payload: &[u8]) -> Result<LevelSoundEventInput> {
    let mut r = Reader::new(payload);
    Ok(LevelSoundEventInput {
        sound: r.u8()?,
        x: r.le_f32()?,
        y: r.le_f32()?,
        z: r.le_f32()?,
        extra_data: r.varint()?,
        pitch: r.varint()?,
        unknown_bool: r.bool()?,
        disable_relative_volume: r.bool()?,
    })
}

#[derive(Debug, Clone, Copy)]
pub struct RiderJumpInput {
    pub unknown: i32,
}
pub fn parse_rider_jump(payload: &[u8]) -> Result<RiderJumpInput> {
    let mut r = Reader::new(payload);
    Ok(RiderJumpInput {
        unknown: r.varint()?,
    })
}

#[derive(Debug, Clone, Copy)]
pub struct BlockPickRequestInput {
    pub position: (i32, i32, i32),
    pub hotbar_slot: u8,
}
pub fn parse_block_pick_request(payload: &[u8]) -> Result<BlockPickRequestInput> {
    let mut r = Reader::new(payload);
    let position = r.block_pos()?;
    let _add_user_data = r.bool().unwrap_or(false);
    let hotbar_slot = r.u8().unwrap_or(0);
    Ok(BlockPickRequestInput {
        position,
        hotbar_slot,
    })
}

#[derive(Debug, Clone, Copy)]
pub struct EntityFallInput {
    pub entity_runtime_id: u64,
    pub fall_distance: f32,
    pub unknown: bool,
}
pub fn parse_entity_fall(payload: &[u8]) -> Result<EntityFallInput> {
    let mut r = Reader::new(payload);
    Ok(EntityFallInput {
        entity_runtime_id: r.uvarlong()?,
        fall_distance: r.le_f32()?,
        unknown: r.bool().unwrap_or(false),
    })
}

#[derive(Debug, Clone, Copy)]
pub struct PlayerInputInput {
    pub motion_x: f32,
    pub motion_y: f32,
    pub jumping: bool,
    pub sneaking: bool,
}
pub fn parse_player_input(payload: &[u8]) -> Result<PlayerInputInput> {
    let mut r = Reader::new(payload);
    Ok(PlayerInputInput {
        motion_x: r.le_f32()?,
        motion_y: r.le_f32()?,
        jumping: r.bool()?,
        sneaking: r.bool()?,
    })
}

/// `PlayerInputPacket` (0x39), protocol-113: `motionX`, `motionY` (lfloat) + `unknownBool1`, `unknownBool2`.
pub fn player_input(motion_x: f32, motion_y: f32, jumping: bool, sneaking: bool) -> Vec<u8> {
    let mut w = Writer::with_id(ids::PLAYER_INPUT);
    w.le_f32(motion_x);
    w.le_f32(motion_y);
    w.bool(jumping);
    w.bool(sneaking);
    w.into_vec()
}

#[derive(Debug, Clone, Copy)]
pub struct MapInfoRequestInput {
    pub map_id: i64,
}
pub fn parse_map_info_request(payload: &[u8]) -> Result<MapInfoRequestInput> {
    let mut r = Reader::new(payload);
    Ok(MapInfoRequestInput {
        map_id: r.varlong()?,
    })
}

pub fn clientbound_map_item_data(map_id: i32, _decorations: &[u8]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CLIENTBOUND_MAP_ITEM_DATA);
    w.varlong(map_id as i64);
    w.uvarint(0); // type flags
    w.u8(0);
    w.varint(0);
    w.varint(0); // dimension, scale
    w.into_vec()
}

#[derive(Debug, Clone, Copy)]
pub struct ItemFrameDropItemInput {
    pub position: (i32, i32, i32),
}
pub fn parse_item_frame_drop_item(payload: &[u8]) -> Result<ItemFrameDropItemInput> {
    let mut r = Reader::new(payload);
    Ok(ItemFrameDropItemInput {
        position: r.block_pos()?,
    })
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

#[derive(Debug, Clone)]
pub struct CraftingEventInput {
    pub window_id: u8,
    pub recipe_type: i32,
    pub recipe_id: i32,
    pub uuid: [u8; 16],
    pub input: Vec<Item>,
    pub output: Vec<Item>,
}
pub fn parse_crafting_event(payload: &[u8]) -> Result<CraftingEventInput> {
    let mut r = Reader::new(payload);
    let window_id = r.u8()?;
    let recipe_type = r.varint()?;
    // MCPE 1.1.5 CraftingEvent id is a UUID (16 bytes)
    let uuid = r.uuid_wire()?;
    let input_count = r.uvarint()? as usize;
    let mut input = Vec::new();
    for _ in 0..input_count.min(128) {
        input.push(Item::read(&mut r)?);
    }
    let output_count = r.uvarint()? as usize;
    let mut output = Vec::new();
    for _ in 0..output_count.min(128) {
        output.push(Item::read(&mut r)?);
    }
    Ok(CraftingEventInput {
        window_id,
        recipe_type,
        recipe_id: 0,
        uuid,
        input,
        output,
    })
}

#[derive(Debug, Clone)]
pub struct PurchaseReceiptInput {
    pub receipts: Vec<String>,
}
pub fn parse_purchase_receipt(payload: &[u8]) -> Result<PurchaseReceiptInput> {
    let mut r = Reader::new(payload);
    let n = r.uvarint()? as usize;
    let mut entries = Vec::new();
    for _ in 0..n.min(32) {
        entries.push(r.string()?);
    }
    Ok(PurchaseReceiptInput { receipts: entries })
}

#[derive(Debug, Clone)]
pub struct InventoryActionInput {
    pub action_id: u32,
    pub item: Item,
    pub enchantment_id: i32,
    pub enchantment_level: i32,
}
pub fn parse_inventory_action(payload: &[u8]) -> Result<InventoryActionInput> {
    let mut r = Reader::new(payload);
    Ok(InventoryActionInput {
        action_id: r.uvarint()?,
        item: Item::read(&mut r)?,
        enchantment_id: r.varint().unwrap_or(0),
        enchantment_level: r.varint().unwrap_or(0),
    })
}

#[derive(Debug, Clone)]
pub struct BlockEntityDataInput {
    pub position: (i32, i32, i32),
    pub named_tag: Vec<u8>,
}
pub fn parse_block_entity_data(payload: &[u8]) -> Result<BlockEntityDataInput> {
    let mut r = Reader::new(payload);
    let position = r.block_pos()?;
    let named_tag = r.take(r.remaining())?.to_vec();
    Ok(BlockEntityDataInput {
        position,
        named_tag,
    })
}

pub fn particle(particle: crate::particles::Particle, x: f32, y: f32, z: f32) -> Vec<u8> {
    level_event(particle.event_id(), x, y, z, particle.data())
}

#[derive(Debug, Clone)]
pub struct CommandParamDef {
    pub name: String,
    pub param_type: String,
    pub optional: bool,
}
#[derive(Debug, Clone)]
pub struct CommandDef {
    pub name: String,
    pub description: String,
    pub aliases: Vec<String>,
    pub permission: String,
    pub params: Vec<CommandParamDef>,
}
pub fn available_commands(commands: &[CommandDef]) -> Vec<u8> {
    // Protocol 113 (Bedrock 1.1.5) encodes AvailableCommands as two strings:
    // a JSON command map and an unknown string (kept empty).
    let mut map = serde_json::Map::new();
    for c in commands {
        let mut params = Vec::with_capacity(c.params.len());
        for p in &c.params {
            params.push(serde_json::json!({
                "name": p.name,
                "type": p.param_type,
                "optional": p.optional,
            }));
        }
        let version = serde_json::json!({
            "aliases": c.aliases,
            "description": c.description,
            "overloads": {
                "default": {
                    "input": {
                        "parameters": params,
                    },
                    "output": {}
                }
            },
            "permission": "any"
        });
        map.insert(
            c.name.clone(),
            serde_json::json!({
                "versions": [version]
            }),
        );
    }

    let json = serde_json::to_string(&serde_json::Value::Object(map)).unwrap_or_else(|_| "{}".to_string());
    let mut w = Writer::with_id(ids::AVAILABLE_COMMANDS);
    w.string(&json);
    w.string("");
    w.into_vec()
}

// ============================================================================
// Additional protocol-113 packet codecs.
//
// Layouts are taken from the pinned references shipped in `examples/`:
// PocketMine-MP 1.6.2 (LiteCore-public fork for Bedrock 1.1.5, protocol 113)
// and Submarine (protocol-113 reference). Entity ids follow this crate's
// convention: unique id = zigzag varlong, runtime id = unsigned varlong.
// ============================================================================

/// One attribute in `AddEntity` (0x0d).
#[derive(Debug, Clone, Copy)]
pub struct Attribute<'a> {
    pub name: &'a str,
    pub min: f32,
    pub value: f32,
    pub max: f32,
}

/// One entity link in `AddEntity` (0x0d) / `SetEntityLink` (0x29).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityLink {
    pub from: i64,
    pub to: i64,
    pub link_type: u8,
}

pub const LINK_TYPE_REMOVE: u8 = 0;
pub const LINK_TYPE_RIDE: u8 = 1;
pub const LINK_TYPE_PASSENGER: u8 = 2;

/// `AddEntityPacket` (0x0d).
pub fn add_entity(
    entity_unique_id: i64,
    entity_runtime_id: u64,
    entity_type: u32,
    pos: (f32, f32, f32),
    motion: (f32, f32, f32),
    pitch: f32,
    yaw: f32,
    attributes: &[Attribute<'_>],
    metadata: &Metadata,
    links: &[EntityLink],
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ADD_ENTITY);
    w.varlong(entity_unique_id);
    w.uvarlong(entity_runtime_id);
    w.uvarint(entity_type);
    w.vec3f(pos.0, pos.1, pos.2);
    w.vec3f(motion.0, motion.1, motion.2);
    w.le_f32(pitch);
    w.le_f32(yaw);
    w.uvarint(attributes.len() as u32);
    for a in attributes {
        w.string(a.name);
        w.le_f32(a.min);
        w.le_f32(a.value);
        w.le_f32(a.max);
    }
    types::write_metadata(&mut w, metadata);
    w.uvarint(links.len() as u32);
    for l in links {
        w.varlong(l.from);
        w.varlong(l.to);
        w.u8(l.link_type);
    }
    w.into_vec()
}

#[derive(Debug, Clone, PartialEq)]
pub struct AddEntityInput {
    pub entity_unique_id: i64,
    pub entity_runtime_id: u64,
    pub entity_type: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub speed_x: f32,
    pub speed_y: f32,
    pub speed_z: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub attributes: Vec<AttributeOwned>,
    pub metadata: crate::Metadata,
    pub links: Vec<EntityLink>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AttributeOwned {
    pub name: String,
    pub min: f32,
    pub value: f32,
    pub max: f32,
}

/// Parse `AddEntityPacket` (0x0d), protocol-113 layout.
pub fn parse_add_entity(payload: &[u8]) -> Result<AddEntityInput> {
    let mut r = Reader::new(payload);
    let entity_unique_id = r.varlong()?;
    let entity_runtime_id = r.uvarlong()?;
    let entity_type = r.uvarint()?;
    let (x, y, z) = r.vec3f()?;
    let (speed_x, speed_y, speed_z) = r.vec3f()?;
    let pitch = r.le_f32()?;
    let yaw = r.le_f32()?;

    let attr_count = r.uvarint()? as usize;
    let mut attributes = Vec::with_capacity(attr_count);
    for _ in 0..attr_count {
        let name = r.string()?;
        let min = r.le_f32()?;
        let value = r.le_f32()?;
        let max = r.le_f32()?;
        attributes.push(AttributeOwned {
            name,
            min,
            value,
            max,
        });
    }

    let metadata = crate::types::read_metadata(&mut r)?;

    let link_count = r.uvarint()? as usize;
    let mut links = Vec::with_capacity(link_count);
    for _ in 0..link_count {
        let from = r.varlong()?;
        let to = r.varlong()?;
        let link_type = r.u8()?;
        links.push(EntityLink {
            from,
            to,
            link_type,
        });
    }

    Ok(AddEntityInput {
        entity_unique_id,
        entity_runtime_id,
        entity_type,
        x,
        y,
        z,
        speed_x,
        speed_y,
        speed_z,
        pitch,
        yaw,
        attributes,
        metadata,
        links,
    })
}

/// `AddHangingEntityPacket` (0x10). Block position uses unsigned Y like the reference `putBlockCoords`.
pub fn add_hanging_entity(
    entity_unique_id: i64,
    entity_runtime_id: u64,
    x: i32,
    y: i32,
    z: i32,
    unknown: i32,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ADD_HANGING_ENTITY);
    w.varlong(entity_unique_id);
    w.uvarlong(entity_runtime_id);
    w.block_pos(x, y, z);
    w.varint(unknown);
    w.into_vec()
}

/// `AddPaintingPacket` (0x17).
pub fn add_painting(
    entity_unique_id: i64,
    entity_runtime_id: u64,
    x: i32,
    y: i32,
    z: i32,
    direction: i32,
    title: &str,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ADD_PAINTING);
    w.varlong(entity_unique_id);
    w.uvarlong(entity_runtime_id);
    w.block_pos(x, y, z);
    w.varint(direction);
    w.string(title);
    w.into_vec()
}

/// `ExplodePacket` (0x18). `radius` on the wire is `varint(radius * 32)`; `records` are signed block offsets.
pub fn explode(x: f32, y: f32, z: f32, radius: f32, records: &[(i32, i32, i32)]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::EXPLODE);
    w.vec3f(x, y, z);
    w.varint((radius * 32.0) as i32);
    w.uvarint(records.len() as u32);
    for &(rx, ry, rz) in records {
        w.signed_block_pos(rx, ry, rz);
    }
    w.into_vec()
}

/// `BlockEventPacket` (0x1b).
pub fn block_event(x: i32, y: i32, z: i32, case1: i32, case2: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::BLOCK_EVENT);
    w.block_pos(x, y, z);
    w.varint(case1);
    w.varint(case2);
    w.into_vec()
}

pub const MOB_EFFECT_ADD: u8 = 1;
pub const MOB_EFFECT_MODIFY: u8 = 2;
pub const MOB_EFFECT_REMOVE: u8 = 3;

/// `MobEffectPacket` (0x1d).
pub fn mob_effect(
    entity_runtime_id: u64,
    event_id: u8,
    effect_id: i32,
    amplifier: i32,
    particles: bool,
    duration: i32,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::MOB_EFFECT);
    w.uvarlong(entity_runtime_id);
    w.u8(event_id);
    w.varint(effect_id);
    w.varint(amplifier);
    w.bool(particles);
    w.varint(duration);
    w.into_vec()
}

/// `HurtArmorPacket` (0x26).
pub fn hurt_armor(health: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::HURT_ARMOR);
    w.varint(health);
    w.into_vec()
}

/// `SetEntityLinkPacket` (0x29).
pub fn set_entity_link(from: i64, to: i64, link_type: u8) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SET_ENTITY_LINK);
    w.varlong(from);
    w.varlong(to);
    w.u8(link_type);
    w.into_vec()
}

pub fn parse_set_entity_link(payload: &[u8]) -> Result<(i64, i64, u8)> {
    let mut r = Reader::new(payload);
    let from = r.varlong()?;
    let to = r.varlong()?;
    let link_type = r.u8()?;
    Ok((from, to, link_type))
}

/// `ContainerSetDataPacket` (0x33).
pub fn container_set_data(window_id: u8, property: i32, value: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CONTAINER_SET_DATA);
    w.u8(window_id);
    w.varint(property);
    w.varint(value);
    w.into_vec()
}

pub fn parse_container_set_data(payload: &[u8]) -> Result<(u8, i32, i32)> {
    let mut r = Reader::new(payload);
    let window_id = r.u8()?;
    let property = r.varint()?;
    let value = r.varint()?;
    Ok((window_id, property, value))
}

pub const DIMENSION_NORMAL: i32 = 0;
pub const DIMENSION_NETHER: i32 = 1;
pub const DIMENSION_END: i32 = 2;

/// `ChangeDimensionPacket` (0x3d).
pub fn change_dimension(dimension: i32, x: f32, y: f32, z: f32, respawn: bool) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CHANGE_DIMENSION);
    w.varint(dimension);
    w.vec3f(x, y, z);
    w.bool(respawn);
    w.into_vec()
}

pub fn parse_change_dimension(payload: &[u8]) -> Result<(i32, f32, f32, f32, bool)> {
    let mut r = Reader::new(payload);
    let dimension = r.varint()?;
    let (x, y, z) = r.vec3f()?;
    let respawn = r.bool()?;
    Ok((dimension, x, y, z, respawn))
}

pub const SIMPLE_EVENT_ENABLE_COMMANDS: u16 = 1;
pub const SIMPLE_EVENT_DISABLE_COMMANDS: u16 = 2;

/// `SimpleEventPacket` (0x40).
pub fn simple_event(event_type: u16) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SIMPLE_EVENT);
    w.le_u16(event_type);
    w.into_vec()
}

pub fn parse_simple_event(payload: &[u8]) -> Result<u16> {
    let mut r = Reader::new(payload);
    r.le_u16()
}

/// `EventPacket` (0x41). Base layout; per-event payloads are appended by `event_data`.
pub fn event(player_runtime_id: u64, event_type: i32, event_data: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::EVENT);
    w.uvarlong(player_runtime_id);
    w.varint(event_type);
    w.varint(event_data);
    w.into_vec()
}

/// `SpawnExperienceOrbPacket` (0x42).
pub fn spawn_experience_orb(x: f32, y: f32, z: f32, amount: i32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SPAWN_EXPERIENCE_ORB);
    w.vec3f(x, y, z);
    w.varint(amount);
    w.into_vec()
}

// ---- ClientboundMapItemData (0x43) --------------------------------------

pub const MAP_FLAG_TEXTURE_UPDATE: u32 = 0x02;
pub const MAP_FLAG_DECORATION_UPDATE: u32 = 0x04;
pub const MAP_FLAG_ENTITY_UPDATE: u32 = 0x08;

/// One map decoration.
#[derive(Debug, Clone)]
pub struct MapDecoration {
    pub rot: i32,
    pub img: i32,
    pub x_offset: i8,
    pub y_offset: i8,
    pub label: String,
    pub color: u32,
}

/// `ClientboundMapItemDataPacket` (0x43), full protocol-113 layout.
pub fn clientbound_map_item_data_full(
    map_id: i32,
    scale: u8,
    eids: &[i32],
    decorations: &[MapDecoration],
    width: i32,
    height: i32,
    x_offset: i32,
    y_offset: i32,
    colors: &[u32],
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CLIENTBOUND_MAP_ITEM_DATA);
    w.varint(map_id);
    let mut type_flags = 0u32;
    if !eids.is_empty() {
        type_flags |= MAP_FLAG_ENTITY_UPDATE;
    }
    if !decorations.is_empty() {
        type_flags |= MAP_FLAG_DECORATION_UPDATE;
    }
    if !colors.is_empty() {
        type_flags |= MAP_FLAG_TEXTURE_UPDATE;
    }
    w.uvarint(type_flags);
    if type_flags & MAP_FLAG_ENTITY_UPDATE != 0 {
        w.uvarint(eids.len() as u32);
        for &eid in eids {
            w.varint(eid);
        }
    }
    if type_flags & (MAP_FLAG_TEXTURE_UPDATE | MAP_FLAG_DECORATION_UPDATE) != 0 {
        w.u8(scale);
    }
    if type_flags & MAP_FLAG_DECORATION_UPDATE != 0 {
        w.uvarint(decorations.len() as u32);
        for d in decorations {
            w.varint((d.rot & 0x0f) | (d.img << 4));
            w.u8(d.x_offset as u8);
            w.u8(d.y_offset as u8);
            w.string(&d.label);
            w.le_u32(d.color); // LE u32 color
        }
    }
    if type_flags & MAP_FLAG_TEXTURE_UPDATE != 0 {
        w.varint(width);
        w.varint(height);
        w.varint(x_offset);
        w.varint(y_offset);
        for &c in colors {
            w.uvarint(c);
        }
    }
    w.into_vec()
}

/// `ReplaceItemInSlotPacket` (0x48).
pub fn replace_item_in_slot(item: &Item) -> Vec<u8> {
    let mut w = Writer::with_id(ids::REPLACE_ITEM_IN_SLOT);
    item.write(&mut w);
    w.into_vec()
}

// ---- GameRulesChanged (0x49) --------------------------------------------

pub const GAME_RULE_BOOL: u32 = 1;
pub const GAME_RULE_INT: u32 = 2;
pub const GAME_RULE_FLOAT: u32 = 3;

/// A single game rule entry.
#[derive(Debug, Clone, PartialEq)]
pub enum GameRule {
    Bool(String, bool),
    Int(String, u32),
    Float(String, f32),
}

/// `GameRulesChangedPacket` (0x49).
pub fn game_rules_changed(rules: &[GameRule]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::GAME_RULES_CHANGED);
    w.uvarint(rules.len() as u32);
    for rule in rules {
        match rule {
            GameRule::Bool(name, v) => {
                w.string(name);
                w.uvarint(GAME_RULE_BOOL);
                w.bool(*v);
            }
            GameRule::Int(name, v) => {
                w.string(name);
                w.uvarint(GAME_RULE_INT);
                w.uvarint(*v);
            }
            GameRule::Float(name, v) => {
                w.string(name);
                w.uvarint(GAME_RULE_FLOAT);
                w.le_f32(*v);
            }
        }
    }
    w.into_vec()
}

/// `AddItemPacket` (0x4b).
pub fn add_item(item: &Item) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ADD_ITEM);
    item.write(&mut w);
    w.into_vec()
}

// ---- BossEvent (0x4c) ----------------------------------------------------

pub const BOSS_EVENT_TYPE_UNKNOWN_6: u32 = 6;

/// `BossEventPacket` (0x4c). Layout follows the reference fall-through exactly:
/// SHOW = title + health + unknownShort + color + overlay; TEXTURE = color + overlay;
/// UNKNOWN_6 = unknownShort + color + overlay.
pub fn boss_event_show(
    eid: i64,
    title: &str,
    health_percent: f32,
    unknown_short: u16,
    color: u32,
    overlay: u32,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::BOSS_EVENT);
    w.varlong(eid);
    w.uvarint(BOSS_EVENT_SHOW);
    w.string(title);
    w.le_f32(health_percent);
    w.le_u16(unknown_short);
    w.uvarint(color);
    w.uvarint(overlay);
    w.into_vec()
}
pub fn boss_event_hide(eid: i64) -> Vec<u8> {
    boss_event_simple(eid, BOSS_EVENT_HIDE)
}
pub fn boss_event_register_player(eid: i64, player_eid: i64) -> Vec<u8> {
    boss_event_player(eid, BOSS_EVENT_REGISTER_PLAYER, player_eid)
}
pub fn boss_event_unregister_player(eid: i64, player_eid: i64) -> Vec<u8> {
    boss_event_player(eid, BOSS_EVENT_UNREGISTER_PLAYER, player_eid)
}
pub fn boss_event_health_percent(eid: i64, health_percent: f32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::BOSS_EVENT);
    w.varlong(eid);
    w.uvarint(BOSS_EVENT_HEALTH_PERCENT);
    w.le_f32(health_percent);
    w.into_vec()
}
pub fn boss_event_title(eid: i64, title: &str) -> Vec<u8> {
    let mut w = Writer::with_id(ids::BOSS_EVENT);
    w.varlong(eid);
    w.uvarint(BOSS_EVENT_TITLE);
    w.string(title);
    w.into_vec()
}
pub fn boss_event_texture(eid: i64, color: u32, overlay: u32) -> Vec<u8> {
    boss_event_unknown(eid, BOSS_EVENT_TEXTURE, None, color, overlay)
}
pub fn boss_event_unknown_6(eid: i64, unknown_short: u16, color: u32, overlay: u32) -> Vec<u8> {
    boss_event_unknown(
        eid,
        BOSS_EVENT_TYPE_UNKNOWN_6,
        Some(unknown_short),
        color,
        overlay,
    )
}

fn boss_event_simple(eid: i64, event_type: u32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::BOSS_EVENT);
    w.varlong(eid);
    w.uvarint(event_type);
    w.into_vec()
}
fn boss_event_player(eid: i64, event_type: u32, player_eid: i64) -> Vec<u8> {
    let mut w = Writer::with_id(ids::BOSS_EVENT);
    w.varlong(eid);
    w.uvarint(event_type);
    w.varlong(player_eid);
    w.into_vec()
}
fn boss_event_unknown(
    eid: i64,
    event_type: u32,
    unknown_short: Option<u16>,
    color: u32,
    overlay: u32,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::BOSS_EVENT);
    w.varlong(eid);
    w.uvarint(event_type);
    if let Some(s) = unknown_short {
        w.le_u16(s);
    }
    w.uvarint(color);
    w.uvarint(overlay);
    w.into_vec()
}

/// `UpdateTradePacket` (0x51). `offers` is raw NBT trade-list payload appended verbatim.
pub fn update_trade(
    window_id: u8,
    window_type: u8,
    varint1: i32,
    varint2: i32,
    is_willing: bool,
    trader_eid: i64,
    player_eid: i64,
    display_name: &str,
    offers: &[u8],
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::UPDATE_TRADE);
    w.u8(window_id);
    w.u8(window_type);
    w.varint(varint1);
    w.varint(varint2);
    w.bool(is_willing);
    w.varlong(trader_eid);
    w.varlong(player_eid);
    w.string(display_name);
    w.bytes(offers);
    w.into_vec()
}

/// `UpdateEquipPacket` (0x52). `namedtag` is raw NBT payload appended verbatim.
pub fn update_equip(
    window_id: u8,
    window_type: u8,
    window_slot_count: i32,
    entity_unique_id: i64,
    namedtag: &[u8],
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::UPDATE_EQUIP);
    w.u8(window_id);
    w.u8(window_type);
    w.varint(window_slot_count);
    w.varlong(entity_unique_id);
    w.bytes(namedtag);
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

/// `AddBehaviorTreePacket` (0x5a).
pub fn add_behavior_tree(behavior_tree_json: &str) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ADD_BEHAVIOR_TREE);
    w.string(behavior_tree_json);
    w.into_vec()
}

/// `ShowStoreOfferPacket` (0x5c), protocol-113 layout: offer id + showAll flag.
pub fn show_store_offer(offer_id: &str, show_all: bool) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SHOW_STORE_OFFER);
    w.string(offer_id);
    w.bool(show_all);
    w.into_vec()
}

/// `ShowStoreOfferPacket` (0x5c), newer layout: offer id + redirect type byte.
pub fn show_store_offer_redirect(offer_id: &str, redirect_type: u8) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SHOW_STORE_OFFER);
    w.string(offer_id);
    w.u8(redirect_type);
    w.into_vec()
}

// ============================================================================
// CraftingData (0x35) — full protocol-113 recipe serialization.
// Reference: PocketMine-MP 1.6.2 `CraftingDataPacket`.
// ============================================================================

pub const CRAFTING_ENTRY_SHAPELESS: i32 = 0;
pub const CRAFTING_ENTRY_SHAPED: i32 = 1;
pub const CRAFTING_ENTRY_FURNACE: i32 = 2;
pub const CRAFTING_ENTRY_FURNACE_DATA: i32 = 3;
pub const CRAFTING_ENTRY_MULTI: i32 = 4;
pub const CRAFTING_ENTRY_SHULKER_BOX: i32 = 5;

/// One `CraftingData` recipe entry.
#[derive(Debug, Clone, PartialEq)]
pub enum CraftingRecipe {
    /// type 0. `output` usually has one result; count is written on the wire.
    Shapeless {
        input: Vec<Item>,
        output: Vec<Item>,
        uuid: [u8; 16],
    },
    /// type 1. `input` length must equal `width * height`.
    Shaped {
        width: i32,
        height: i32,
        input: Vec<Item>,
        output: Vec<Item>,
        uuid: [u8; 16],
    },
    /// type 2. Furnace recipe without input damage.
    Furnace { input_id: i32, output: Item },
    /// type 3. Furnace recipe with input damage.
    FurnaceData {
        input_id: i32,
        input_damage: i32,
        output: Item,
    },
    /// type 4. Multi recipe (UUID only).
    Multi { uuid: [u8; 16] },
    /// type 5. Shulker-box recipe (same body as shapeless).
    ShulkerBox {
        input: Vec<Item>,
        output: Vec<Item>,
        uuid: [u8; 16],
    },
}

/// `CraftingDataPacket` (0x35), full layout: `recipeCount`, entries, `cleanRecipes`.
pub fn crafting_data_full(entries: &[CraftingRecipe], clean_recipes: bool) -> Vec<u8> {
    let mut w = Writer::with_id(ids::CRAFTING_DATA);
    w.uvarint(entries.len() as u32);
    for e in entries {
        match e {
            CraftingRecipe::Shapeless {
                input,
                output,
                uuid,
            } => {
                w.varint(CRAFTING_ENTRY_SHAPELESS);
                write_shapeless_body(&mut w, input, output, uuid);
            }
            CraftingRecipe::Shaped {
                width,
                height,
                input,
                output,
                uuid,
            } => {
                w.varint(CRAFTING_ENTRY_SHAPED);
                w.varint(*width);
                w.varint(*height);
                for item in input {
                    item.write(&mut w);
                }
                write_output(&mut w, output);
                w.uuid_wire(uuid);
            }
            CraftingRecipe::Furnace { input_id, output } => {
                w.varint(CRAFTING_ENTRY_FURNACE);
                w.varint(*input_id);
                output.write(&mut w);
            }
            CraftingRecipe::FurnaceData {
                input_id,
                input_damage,
                output,
            } => {
                w.varint(CRAFTING_ENTRY_FURNACE_DATA);
                w.varint(*input_id);
                w.varint(*input_damage);
                output.write(&mut w);
            }
            CraftingRecipe::Multi { uuid } => {
                w.varint(CRAFTING_ENTRY_MULTI);
                w.uuid_wire(uuid);
            }
            CraftingRecipe::ShulkerBox {
                input,
                output,
                uuid,
            } => {
                w.varint(CRAFTING_ENTRY_SHULKER_BOX);
                write_shapeless_body(&mut w, input, output, uuid);
            }
        }
    }
    w.bool(clean_recipes);
    w.into_vec()
}

fn write_shapeless_body(w: &mut Writer, input: &[Item], output: &[Item], uuid: &[u8; 16]) {
    w.uvarint(input.len() as u32);
    for item in input {
        item.write(w);
    }
    write_output(w, output);
    w.uuid_wire(uuid);
}

fn write_output(w: &mut Writer, output: &[Item]) {
    w.uvarint(output.len() as u32);
    for item in output {
        item.write(w);
    }
}

/// `CraftingDataPacket` (0x35) parser (full layout).
pub fn parse_crafting_data(payload: &[u8]) -> Result<(Vec<CraftingRecipe>, bool)> {
    let mut r = Reader::new(payload);
    let count = r.uvarint()? as usize;
    let mut entries = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let entry_type = r.varint()?;
        match entry_type {
            CRAFTING_ENTRY_SHAPELESS | CRAFTING_ENTRY_SHULKER_BOX => {
                let input = read_item_list(&mut r)?;
                let output = read_item_list(&mut r)?;
                let uuid = r.uuid_wire()?;
                if entry_type == CRAFTING_ENTRY_SHAPELESS {
                    entries.push(CraftingRecipe::Shapeless {
                        input,
                        output,
                        uuid,
                    });
                } else {
                    entries.push(CraftingRecipe::ShulkerBox {
                        input,
                        output,
                        uuid,
                    });
                }
            }
            CRAFTING_ENTRY_SHAPED => {
                let width = r.varint()?;
                let height = r.varint()?;
                let cells = (width.max(0) as usize).saturating_mul(height.max(0) as usize);
                let mut input = Vec::with_capacity(cells.min(4096));
                for _ in 0..cells {
                    input.push(Item::read(&mut r)?);
                }
                let output = read_item_list(&mut r)?;
                let uuid = r.uuid_wire()?;
                entries.push(CraftingRecipe::Shaped {
                    width,
                    height,
                    input,
                    output,
                    uuid,
                });
            }
            CRAFTING_ENTRY_FURNACE => {
                let input_id = r.varint()?;
                let output = Item::read(&mut r)?;
                entries.push(CraftingRecipe::Furnace { input_id, output });
            }
            CRAFTING_ENTRY_FURNACE_DATA => {
                let input_id = r.varint()?;
                let input_damage = r.varint()?;
                let output = Item::read(&mut r)?;
                entries.push(CraftingRecipe::FurnaceData {
                    input_id,
                    input_damage,
                    output,
                });
            }
            CRAFTING_ENTRY_MULTI => {
                let uuid = r.uuid_wire()?;
                entries.push(CraftingRecipe::Multi { uuid });
            }
            _ => {
                return Err(crate::reader::ProtoError::Msg(format!(
                    "unknown crafting recipe type {entry_type}"
                )))
            }
        }
    }
    let clean_recipes = r.bool()?;
    Ok((entries, clean_recipes))
}

fn read_item_list(r: &mut Reader<'_>) -> Result<Vec<Item>> {
    let count = r.uvarint()? as usize;
    let mut items = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        items.push(Item::read(r)?);
    }
    Ok(items)
}

// ============================================================================
// InventoryAction (0x2f, legacy S->C).
// Reference: PocketMine-MP 1.6.2 `InventoryActionPacket`.
// ============================================================================

pub const INVENTORY_ACTION_GIVE_ITEM: u32 = 0;
pub const INVENTORY_ACTION_ENCHANT_ITEM: u32 = 2;

/// `InventoryActionPacket` (0x2f) builder.
pub fn inventory_action(
    action_id: u32,
    item: &Item,
    enchantment_id: i32,
    enchantment_level: i32,
) -> Vec<u8> {
    let mut w = Writer::with_id(ids::INVENTORY_ACTION);
    w.uvarint(action_id);
    item.write(&mut w);
    w.varint(enchantment_id);
    w.varint(enchantment_level);
    w.into_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::Reader;

    fn payload_id(pkt: &[u8], id: u8) -> &[u8] {
        assert_eq!(pkt[0], id, "wrong packet id");
        &pkt[1..]
    }

    #[test]
    fn add_entity_layout() {
        let meta: Metadata = vec![];
        let pkt = add_entity(
            7,
            9,
            32,
            (1.0, 2.0, 3.0),
            (0.0, 0.0, 0.0),
            10.0,
            20.0,
            &[Attribute {
                name: "minecraft:health",
                min: 0.0,
                value: 20.0,
                max: 20.0,
            }],
            &meta,
            &[EntityLink {
                from: 7,
                to: 9,
                link_type: LINK_TYPE_RIDE,
            }],
        );
        let mut r = Reader::new(payload_id(&pkt, ids::ADD_ENTITY));
        assert_eq!(r.varlong().unwrap(), 7);
        assert_eq!(r.uvarlong().unwrap(), 9);
        assert_eq!(r.uvarint().unwrap(), 32);
        assert_eq!(r.vec3f().unwrap(), (1.0, 2.0, 3.0));
        assert_eq!(r.vec3f().unwrap(), (0.0, 0.0, 0.0));
        assert_eq!(r.le_f32().unwrap(), 10.0);
        assert_eq!(r.le_f32().unwrap(), 20.0);
        assert_eq!(r.uvarint().unwrap(), 1); // attribute count
        assert_eq!(r.string().unwrap(), "minecraft:health");
        assert_eq!(r.le_f32().unwrap(), 0.0);
        assert_eq!(r.le_f32().unwrap(), 20.0);
        assert_eq!(r.le_f32().unwrap(), 20.0);
        assert_eq!(r.uvarint().unwrap(), 0); // metadata count
        assert_eq!(r.uvarint().unwrap(), 1); // link count
        assert_eq!(r.varlong().unwrap(), 7);
        assert_eq!(r.varlong().unwrap(), 9);
        assert_eq!(r.u8().unwrap(), LINK_TYPE_RIDE);
        assert!(r.is_empty());
    }

    #[test]
    fn add_hanging_entity_layout() {
        let pkt = add_hanging_entity(1, 2, 3, 4, 5, 6);
        let mut r = Reader::new(payload_id(&pkt, ids::ADD_HANGING_ENTITY));
        assert_eq!(r.varlong().unwrap(), 1);
        assert_eq!(r.uvarlong().unwrap(), 2);
        assert_eq!(r.block_pos().unwrap(), (3, 4, 5));
        assert_eq!(r.varint().unwrap(), 6);
        assert!(r.is_empty());
    }

    #[test]
    fn add_painting_layout() {
        let pkt = add_painting(1, 2, 3, 4, 5, 1, "Kebab");
        let mut r = Reader::new(payload_id(&pkt, ids::ADD_PAINTING));
        assert_eq!(r.varlong().unwrap(), 1);
        assert_eq!(r.uvarlong().unwrap(), 2);
        assert_eq!(r.block_pos().unwrap(), (3, 4, 5));
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.string().unwrap(), "Kebab");
        assert!(r.is_empty());
    }

    #[test]
    fn explode_layout() {
        let pkt = explode(1.0, 2.0, 3.0, 4.0, &[(1, -1, 0)]);
        let mut r = Reader::new(payload_id(&pkt, ids::EXPLODE));
        assert_eq!(r.vec3f().unwrap(), (1.0, 2.0, 3.0));
        assert_eq!(r.varint().unwrap(), 128); // radius * 32
        assert_eq!(r.uvarint().unwrap(), 1);
        assert_eq!(r.signed_block_pos().unwrap(), (1, -1, 0));
        assert!(r.is_empty());
    }

    #[test]
    fn block_event_layout() {
        let pkt = block_event(1, 2, 3, 4, 5);
        let mut r = Reader::new(payload_id(&pkt, ids::BLOCK_EVENT));
        assert_eq!(r.block_pos().unwrap(), (1, 2, 3));
        assert_eq!(r.varint().unwrap(), 4);
        assert_eq!(r.varint().unwrap(), 5);
        assert!(r.is_empty());
    }

    #[test]
    fn mob_effect_layout() {
        let pkt = mob_effect(9, MOB_EFFECT_ADD, 1, 2, true, 100);
        let mut r = Reader::new(payload_id(&pkt, ids::MOB_EFFECT));
        assert_eq!(r.uvarlong().unwrap(), 9);
        assert_eq!(r.u8().unwrap(), MOB_EFFECT_ADD);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 2);
        assert!(r.bool().unwrap());
        assert_eq!(r.varint().unwrap(), 100);
        assert!(r.is_empty());
    }

    #[test]
    fn hurt_armor_and_set_entity_link_layout() {
        let pkt = hurt_armor(3);
        let mut r = Reader::new(payload_id(&pkt, ids::HURT_ARMOR));
        assert_eq!(r.varint().unwrap(), 3);
        assert!(r.is_empty());

        let pkt = set_entity_link(1, 2, LINK_TYPE_PASSENGER);
        let mut r = Reader::new(payload_id(&pkt, ids::SET_ENTITY_LINK));
        assert_eq!(r.varlong().unwrap(), 1);
        assert_eq!(r.varlong().unwrap(), 2);
        assert_eq!(r.u8().unwrap(), LINK_TYPE_PASSENGER);
        assert!(r.is_empty());
    }

    #[test]
    fn container_set_data_layout() {
        let pkt = container_set_data(1, 2, 3);
        let mut r = Reader::new(payload_id(&pkt, ids::CONTAINER_SET_DATA));
        assert_eq!(r.u8().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 2);
        assert_eq!(r.varint().unwrap(), 3);
        assert!(r.is_empty());
    }

    #[test]
    fn change_dimension_layout() {
        let pkt = change_dimension(DIMENSION_NETHER, 1.0, 2.0, 3.0, true);
        let mut r = Reader::new(payload_id(&pkt, ids::CHANGE_DIMENSION));
        assert_eq!(r.varint().unwrap(), DIMENSION_NETHER);
        assert_eq!(r.vec3f().unwrap(), (1.0, 2.0, 3.0));
        assert!(r.bool().unwrap());
        assert!(r.is_empty());
    }

    #[test]
    fn simple_event_and_event_layout() {
        let pkt = simple_event(SIMPLE_EVENT_ENABLE_COMMANDS);
        let mut r = Reader::new(payload_id(&pkt, ids::SIMPLE_EVENT));
        assert_eq!(r.le_u16().unwrap(), SIMPLE_EVENT_ENABLE_COMMANDS);
        assert!(r.is_empty());

        let pkt = event(9, 1, 2);
        let mut r = Reader::new(payload_id(&pkt, ids::EVENT));
        assert_eq!(r.uvarlong().unwrap(), 9);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 2);
        assert!(r.is_empty());
    }

    #[test]
    fn spawn_experience_orb_layout() {
        let pkt = spawn_experience_orb(1.0, 2.0, 3.0, 7);
        let mut r = Reader::new(payload_id(&pkt, ids::SPAWN_EXPERIENCE_ORB));
        assert_eq!(r.vec3f().unwrap(), (1.0, 2.0, 3.0));
        assert_eq!(r.varint().unwrap(), 7);
        assert!(r.is_empty());
    }

    #[test]
    fn clientbound_map_item_data_full_layout() {
        let pkt = clientbound_map_item_data_full(
            5,
            2,
            &[1, 2],
            &[MapDecoration {
                rot: 1,
                img: 2,
                x_offset: 3,
                y_offset: 4,
                label: "x".into(),
                color: 0x11223344,
            }],
            1,
            1,
            0,
            0,
            &[0xAABBCCDD],
        );
        let mut r = Reader::new(payload_id(&pkt, ids::CLIENTBOUND_MAP_ITEM_DATA));
        assert_eq!(r.varint().unwrap(), 5);
        let type_flags = r.uvarint().unwrap();
        assert_eq!(
            type_flags,
            MAP_FLAG_TEXTURE_UPDATE | MAP_FLAG_DECORATION_UPDATE | MAP_FLAG_ENTITY_UPDATE
        );
        assert_eq!(r.uvarint().unwrap(), 2); // eid count
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 2);
        assert_eq!(r.u8().unwrap(), 2); // scale
        assert_eq!(r.uvarint().unwrap(), 1); // decoration count
        assert_eq!(r.varint().unwrap(), 0x21); // rot | img<<4
        assert_eq!(r.u8().unwrap(), 3);
        assert_eq!(r.u8().unwrap(), 4);
        assert_eq!(r.string().unwrap(), "x");
        assert_eq!(r.le_u32().unwrap(), 0x11223344);
        assert_eq!(r.varint().unwrap(), 1); // width
        assert_eq!(r.varint().unwrap(), 1); // height
        assert_eq!(r.varint().unwrap(), 0); // xOffset
        assert_eq!(r.varint().unwrap(), 0); // yOffset
        assert_eq!(r.uvarint().unwrap(), 0xAABBCCDD);
        assert!(r.is_empty());
    }

    #[test]
    fn replace_item_in_slot_and_add_item_layout() {
        let item = Item::new(3, 0, 5);
        let pkt = replace_item_in_slot(&item);
        let mut r = Reader::new(payload_id(&pkt, ids::REPLACE_ITEM_IN_SLOT));
        assert_eq!(Item::read(&mut r).unwrap(), item);
        assert!(r.is_empty());

        let pkt = add_item(&item);
        let mut r = Reader::new(payload_id(&pkt, ids::ADD_ITEM));
        assert_eq!(Item::read(&mut r).unwrap(), item);
        assert!(r.is_empty());
    }

    #[test]
    fn game_rules_changed_layout() {
        let pkt = game_rules_changed(&[
            GameRule::Bool("pvp".into(), true),
            GameRule::Int("randomTickSpeed".into(), 3),
            GameRule::Float("x".into(), 1.5),
        ]);
        let mut r = Reader::new(payload_id(&pkt, ids::GAME_RULES_CHANGED));
        assert_eq!(r.uvarint().unwrap(), 3);
        assert_eq!(r.string().unwrap(), "pvp");
        assert_eq!(r.uvarint().unwrap(), GAME_RULE_BOOL);
        assert!(r.bool().unwrap());
        assert_eq!(r.string().unwrap(), "randomTickSpeed");
        assert_eq!(r.uvarint().unwrap(), GAME_RULE_INT);
        assert_eq!(r.uvarint().unwrap(), 3);
        assert_eq!(r.string().unwrap(), "x");
        assert_eq!(r.uvarint().unwrap(), GAME_RULE_FLOAT);
        assert_eq!(r.le_f32().unwrap(), 1.5);
        assert!(r.is_empty());
    }

    #[test]
    fn boss_event_layouts() {
        let pkt = boss_event_show(1, "Dragon", 0.5, 2, 3, 4);
        let mut r = Reader::new(payload_id(&pkt, ids::BOSS_EVENT));
        assert_eq!(r.varlong().unwrap(), 1);
        assert_eq!(r.uvarint().unwrap(), BOSS_EVENT_SHOW);
        assert_eq!(r.string().unwrap(), "Dragon");
        assert_eq!(r.le_f32().unwrap(), 0.5);
        assert_eq!(r.le_u16().unwrap(), 2);
        assert_eq!(r.uvarint().unwrap(), 3);
        assert_eq!(r.uvarint().unwrap(), 4);
        assert!(r.is_empty());

        let pkt = boss_event_hide(1);
        let mut r = Reader::new(payload_id(&pkt, ids::BOSS_EVENT));
        assert_eq!(r.varlong().unwrap(), 1);
        assert_eq!(r.uvarint().unwrap(), BOSS_EVENT_HIDE);
        assert!(r.is_empty());

        let pkt = boss_event_register_player(1, 2);
        let mut r = Reader::new(payload_id(&pkt, ids::BOSS_EVENT));
        assert_eq!(r.varlong().unwrap(), 1);
        assert_eq!(r.uvarint().unwrap(), BOSS_EVENT_REGISTER_PLAYER);
        assert_eq!(r.varlong().unwrap(), 2);
        assert!(r.is_empty());

        let pkt = boss_event_health_percent(1, 0.25);
        let mut r = Reader::new(payload_id(&pkt, ids::BOSS_EVENT));
        assert_eq!(r.varlong().unwrap(), 1);
        assert_eq!(r.uvarint().unwrap(), BOSS_EVENT_HEALTH_PERCENT);
        assert_eq!(r.le_f32().unwrap(), 0.25);
        assert!(r.is_empty());

        let pkt = boss_event_title(1, "t");
        let mut r = Reader::new(payload_id(&pkt, ids::BOSS_EVENT));
        assert_eq!(r.varlong().unwrap(), 1);
        assert_eq!(r.uvarint().unwrap(), BOSS_EVENT_TITLE);
        assert_eq!(r.string().unwrap(), "t");
        assert!(r.is_empty());

        let pkt = boss_event_texture(1, 3, 4);
        let mut r = Reader::new(payload_id(&pkt, ids::BOSS_EVENT));
        assert_eq!(r.varlong().unwrap(), 1);
        assert_eq!(r.uvarint().unwrap(), BOSS_EVENT_TEXTURE);
        assert_eq!(r.uvarint().unwrap(), 3);
        assert_eq!(r.uvarint().unwrap(), 4);
        assert!(r.is_empty());
    }

    #[test]
    fn boss_event_show_roundtrips_through_parser() {
        // builder output must parse back with no trailing field
        let pkt = boss_event_show(1, "Dragon", 0.5, 2, 3, 4);
        let parsed = parse_boss_event(payload_id(&pkt, ids::BOSS_EVENT)).unwrap();
        assert_eq!(parsed.boss_eid, 1);
        assert_eq!(parsed.event_type, BOSS_EVENT_SHOW);
        assert_eq!(parsed.title.as_deref(), Some("Dragon"));
        assert_eq!(parsed.health_percent, Some(0.5));
        assert_eq!(parsed.unknown_short, Some(2));
        assert_eq!(parsed.color, Some(3));
        assert_eq!(parsed.overlay, Some(4));
        assert_eq!(parsed.player_eid, None);
    }

    #[test]
    fn boss_event_unknown_6_layout() {
        let pkt = boss_event_unknown_6(1, 2, 3, 4);
        let parsed = parse_boss_event(payload_id(&pkt, ids::BOSS_EVENT)).unwrap();
        assert_eq!(parsed.event_type, BOSS_EVENT_TYPE_UNKNOWN_6);
        assert_eq!(parsed.unknown_short, Some(2));
        assert_eq!(parsed.color, Some(3));
        assert_eq!(parsed.overlay, Some(4));
    }

    #[test]
    fn update_trade_layout() {
        let pkt = update_trade(1, 15, 2, 3, true, 4, 5, "Villager", &[0xAA]);
        let mut r = Reader::new(payload_id(&pkt, ids::UPDATE_TRADE));
        assert_eq!(r.u8().unwrap(), 1);
        assert_eq!(r.u8().unwrap(), 15);
        assert_eq!(r.varint().unwrap(), 2);
        assert_eq!(r.varint().unwrap(), 3);
        assert!(r.bool().unwrap());
        assert_eq!(r.varlong().unwrap(), 4);
        assert_eq!(r.varlong().unwrap(), 5);
        assert_eq!(r.string().unwrap(), "Villager");
        assert_eq!(r.take(1).unwrap(), &[0xAA]);
        assert!(r.is_empty());
    }

    #[test]
    fn update_equip_layout() {
        let pkt = update_equip(1, 2, 3, 4, &[0xAA]);
        let mut r = Reader::new(payload_id(&pkt, ids::UPDATE_EQUIP));
        assert_eq!(r.u8().unwrap(), 1);
        assert_eq!(r.u8().unwrap(), 2);
        assert_eq!(r.varint().unwrap(), 3);
        assert_eq!(r.varlong().unwrap(), 4);
        assert_eq!(r.take(1).unwrap(), &[0xAA]);
        assert!(r.is_empty());
    }

    #[test]
    fn resource_pack_data_info_layout() {
        let pkt = resource_pack_data_info("pack", 1024, 2, 4096, "deadbeef");
        let mut r = Reader::new(payload_id(&pkt, ids::RESOURCE_PACK_DATA_INFO));
        assert_eq!(r.string().unwrap(), "pack");
        assert_eq!(r.le_i32().unwrap(), 1024);
        assert_eq!(r.le_i32().unwrap(), 2);
        assert_eq!(r.le_i64().unwrap(), 4096);
        assert_eq!(r.string().unwrap(), "deadbeef");
        assert!(r.is_empty());
    }

    #[test]
    fn resource_pack_chunk_data_uses_le_i32_length() {
        // Protocol 113: data length is a little-endian i32, not uvarint.
        let pkt = resource_pack_chunk_data("pack", 3, 4096, &[0xAA, 0xBB]);
        let mut r = Reader::new(payload_id(&pkt, ids::RESOURCE_PACK_CHUNK_DATA));
        assert_eq!(r.string().unwrap(), "pack");
        assert_eq!(r.le_i32().unwrap(), 3);
        assert_eq!(r.le_i64().unwrap(), 4096);
        assert_eq!(r.le_i32().unwrap(), 2);
        assert_eq!(r.take(2).unwrap(), &[0xAA, 0xBB]);
        assert!(r.is_empty());
    }

    #[test]
    fn add_behavior_tree_layout() {
        let pkt = add_behavior_tree("{}");
        let mut r = Reader::new(payload_id(&pkt, ids::ADD_BEHAVIOR_TREE));
        assert_eq!(r.string().unwrap(), "{}");
        assert!(r.is_empty());
    }

    #[test]
    fn show_store_offer_layouts() {
        let pkt = show_store_offer("offer", true);
        let mut r = Reader::new(payload_id(&pkt, ids::SHOW_STORE_OFFER));
        assert_eq!(r.string().unwrap(), "offer");
        assert!(r.bool().unwrap());
        assert!(r.is_empty());

        let pkt = show_store_offer_redirect("offer", 1);
        let mut r = Reader::new(payload_id(&pkt, ids::SHOW_STORE_OFFER));
        assert_eq!(r.string().unwrap(), "offer");
        assert_eq!(r.u8().unwrap(), 1);
        assert!(r.is_empty());
    }

    #[test]
    fn update_block_layout_matches_protocol_113() {
        // blockPos + blockId uvarint + mask uvarint (flags<<4)|blockData; no layer byte.
        let pkt = update_block(1, 2, 3, 45, 6, UPDATE_BLOCK_FLAG_ALL);
        let mut r = Reader::new(payload_id(&pkt, ids::UPDATE_BLOCK));
        assert_eq!(r.block_pos().unwrap(), (1, 2, 3));
        assert_eq!(r.uvarint().unwrap(), 45); // block id
        let mask = r.uvarint().unwrap();
        assert_eq!(mask & 0x0f, 6); // block data
        assert_eq!(mask >> 4, UPDATE_BLOCK_FLAG_ALL); // flags
        assert!(r.is_empty());
    }

    #[test]
    fn update_block_block_data_is_masked_to_4_bits() {
        let pkt = update_block(0, 0, 0, 1, 0xFF, 0);
        let mut r = Reader::new(payload_id(&pkt, ids::UPDATE_BLOCK));
        let _ = r.block_pos().unwrap();
        let _ = r.uvarint().unwrap();
        assert_eq!(r.uvarint().unwrap() & 0x0f, 0x0f);
    }

    #[test]
    fn update_block_parse_roundtrip() {
        let pkt = update_block(-10, 64, 999, 17, 5, UPDATE_BLOCK_FLAG_ALL_PRIORITY);
        let (x, y, z, id, data, flags) =
            parse_update_block(payload_id(&pkt, ids::UPDATE_BLOCK)).unwrap();
        assert_eq!(
            (x, y, z, id, data, flags),
            (-10, 64, 999, 17, 5, UPDATE_BLOCK_FLAG_ALL_PRIORITY)
        );
    }

    #[test]
    fn set_title_roundtrip() {
        let pkt = set_title(SET_TITLE_TYPE_TITLE, "Hi", 10, 20, 30);
        let (ty, text, fi, st, fo) = parse_set_title(payload_id(&pkt, ids::SET_TITLE)).unwrap();
        assert_eq!(
            (ty, text.as_str(), fi, st, fo),
            (SET_TITLE_TYPE_TITLE, "Hi", 10, 20, 30)
        );
    }

    #[test]
    fn update_attributes_roundtrip_full() {
        let attrs = vec![
            PlayerAttribute {
                name: "minecraft:health",
                min: 0.0,
                max: 20.0,
                value: 15.0,
                default: 20.0,
            },
            PlayerAttribute {
                name: "minecraft:player.hunger",
                min: 0.0,
                max: 20.0,
                value: 18.0,
                default: 20.0,
            },
        ];
        let pkt = update_attributes_for(42, &attrs);
        let parsed = parse_update_attributes(payload_id(&pkt, ids::UPDATE_ATTRIBUTES)).unwrap();
        assert_eq!(parsed.entity_runtime_id, 42);
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[0].name, "minecraft:health");
        assert!((parsed.entries[0].value - 15.0).abs() < 0.001);
        assert!((parsed.entries[0].default - 20.0).abs() < 0.001);
        assert_eq!(parsed.entries[1].name, "minecraft:player.hunger");
        assert!((parsed.entries[1].value - 18.0).abs() < 0.001);
    }

    #[test]
    fn update_attributes_default_roundtrip() {
        let pkt = update_attributes(7);
        let parsed = parse_update_attributes(payload_id(&pkt, ids::UPDATE_ATTRIBUTES)).unwrap();
        assert_eq!(parsed.entity_runtime_id, 7);
        assert_eq!(parsed.entries.len(), DEFAULT_PLAYER_ATTRIBUTES.len());
        assert_eq!(parsed.entries[7].name, "minecraft:health");
        assert!((parsed.entries[7].max - 20.0).abs() < 0.001);
    }

    #[test]
    fn add_entity_roundtrip_full() {
        let attrs = vec![Attribute {
            name: "minecraft:health",
            min: 0.0,
            value: 20.0,
            max: 20.0,
        }];
        let meta: Metadata = vec![
            (types::DATA_FLAGS, types::MetaValue::Long(0)),
            (
                types::DATA_NAMETAG,
                types::MetaValue::String("test".to_string()),
            ),
        ];
        let links = vec![EntityLink {
            from: 10,
            to: 20,
            link_type: LINK_TYPE_RIDE,
        }];
        let pkt = add_entity(
            10,
            20,
            93,
            (1.0, 2.0, 3.0),
            (0.1, 0.2, 0.3),
            5.0,
            6.0,
            &attrs,
            &meta,
            &links,
        );
        let p = parse_add_entity(payload_id(&pkt, ids::ADD_ENTITY)).unwrap();
        assert_eq!(p.entity_unique_id, 10);
        assert_eq!(p.entity_runtime_id, 20);
        assert_eq!(p.entity_type, 93);
        assert!(
            (p.x - 1.0).abs() < 0.001 && (p.y - 2.0).abs() < 0.001 && (p.z - 3.0).abs() < 0.001
        );
        assert!(
            (p.speed_x - 0.1).abs() < 0.001
                && (p.speed_y - 0.2).abs() < 0.001
                && (p.speed_z - 0.3).abs() < 0.001
        );
        assert!((p.pitch - 5.0).abs() < 0.001 && (p.yaw - 6.0).abs() < 0.001);
        assert_eq!(p.attributes.len(), 1);
        assert_eq!(p.attributes[0].name, "minecraft:health");
        assert!((p.attributes[0].min - 0.0).abs() < 0.001);
        assert!((p.attributes[0].value - 20.0).abs() < 0.001);
        assert!((p.attributes[0].max - 20.0).abs() < 0.001);
        assert_eq!(p.metadata.len(), 2);
        assert_eq!(p.links, links);
    }

    #[test]
    fn respawn_wire_layout_is_protocol_113_vec3f() {
        let pkt = respawn(1.5, 64.0, -2.25);
        assert_eq!(pkt[0], ids::RESPAWN);
        // protocol 113: packet id + vec3f only (no state byte/runtime id).
        assert_eq!(pkt.len(), 1 + 3 * std::mem::size_of::<f32>());
        assert_eq!(
            parse_respawn(&pkt[1..]).unwrap(),
            RespawnInput {
                x: 1.5,
                y: 64.0,
                z: -2.25,
            }
        );
        // A truncated body is rejected instead of being read as zeros.
        assert!(parse_respawn(&pkt[1..pkt.len() - 1]).is_err());
    }

    #[test]
    fn adventure_settings_wire_layout_is_protocol_113_varints() {
        let flags = ADVENTURE_FLAG_WORLD_IMMUTABLE
            | ADVENTURE_FLAG_NO_PVP
            | ADVENTURE_FLAG_NO_PVM
            | ADVENTURE_FLAG_NO_MVP
            | ADVENTURE_FLAG_AUTO_JUMP
            | ADVENTURE_FLAG_ALLOW_FLIGHT
            | ADVENTURE_FLAG_NO_CLIP
            | ADVENTURE_FLAG_WORLD_BUILDER
            | ADVENTURE_FLAG_IS_FLYING
            | ADVENTURE_FLAG_MUTED;
        let pkt = adventure_settings(flags, ADVENTURE_PERMISSION_OPERATOR);
        assert_eq!(pkt[0], ids::ADVENTURE_SETTINGS);
        // id + uvarint(flags) + uvarint(permission); flags needs 2 bytes here.
        assert_eq!(pkt.len(), 1 + 2 + 1);
        let parsed = parse_adventure_settings(&pkt[1..]).unwrap();
        assert_eq!(parsed.flags(), flags);
        assert_eq!(parsed.permission(), ADVENTURE_PERMISSION_OPERATOR);
        assert!(parsed.world_immutable());
        assert!(parsed.no_pvp());
        assert!(parsed.no_pvm());
        assert!(parsed.no_mvp());
        assert!(parsed.auto_jump());
        assert!(parsed.allow_flight());
        assert!(parsed.no_clip());
        assert!(parsed.world_builder());
        assert!(parsed.is_flying());
        assert!(parsed.flying());
        assert!(parsed.muted());
    }

    #[test]
    fn adventure_settings_named_constants_match_reference_bitmask() {
        assert_eq!(ADVENTURE_FLAG_WORLD_IMMUTABLE, 1 << 0);
        assert_eq!(ADVENTURE_FLAG_NO_PVP, 1 << 1);
        assert_eq!(ADVENTURE_FLAG_NO_PVM, 1 << 2);
        assert_eq!(ADVENTURE_FLAG_NO_MVP, 1 << 3);
        assert_eq!(ADVENTURE_FLAG_AUTO_JUMP, 1 << 5);
        assert_eq!(ADVENTURE_FLAG_ALLOW_FLIGHT, 1 << 6);
        assert_eq!(ADVENTURE_FLAG_NO_CLIP, 1 << 7);
        assert_eq!(ADVENTURE_FLAG_WORLD_BUILDER, 1 << 8);
        assert_eq!(ADVENTURE_FLAG_IS_FLYING, 1 << 9);
        assert_eq!(ADVENTURE_FLAG_MUTED, 1 << 10);
        assert_eq!(ADVENTURE_PERMISSION_NORMAL, 0);
        assert_eq!(ADVENTURE_PERMISSION_OPERATOR, 1);
        assert_eq!(ADVENTURE_PERMISSION_HOST, 2);
        assert_eq!(ADVENTURE_PERMISSION_AUTOMATION, 3);
        assert_eq!(ADVENTURE_PERMISSION_ADMIN, 4);
    }

    #[test]
    fn adventure_settings_from_flags_encode_roundtrip() {
        let input = AdventureSettingsInput::from_flags(
            ADVENTURE_FLAG_AUTO_JUMP | ADVENTURE_FLAG_ALLOW_FLIGHT | ADVENTURE_FLAG_WORLD_BUILDER,
            ADVENTURE_PERMISSION_NORMAL,
        );
        assert_eq!(
            input,
            AdventureSettingsInput::new(input.flags(), input.permission())
        );
        let pkt = input.encode();
        assert_eq!(pkt, adventure_settings(input.flags(), input.permission()));
        assert_eq!(parse_adventure_settings(&pkt[1..]).unwrap(), input);
    }

    #[test]
    fn adventure_settings_all_permissions_roundtrip() {
        for permission in [
            ADVENTURE_PERMISSION_NORMAL,
            ADVENTURE_PERMISSION_OPERATOR,
            ADVENTURE_PERMISSION_HOST,
            ADVENTURE_PERMISSION_AUTOMATION,
            ADVENTURE_PERMISSION_ADMIN,
        ] {
            let pkt = adventure_settings(0, permission);
            assert_eq!(
                parse_adventure_settings(&pkt[1..]).unwrap().permission(),
                permission
            );
        }
    }

    #[test]
    fn adventure_settings_each_flag_bit_roundtrips_alone() {
        let flags = [
            ADVENTURE_FLAG_WORLD_IMMUTABLE,
            ADVENTURE_FLAG_NO_PVP,
            ADVENTURE_FLAG_NO_PVM,
            ADVENTURE_FLAG_NO_MVP,
            ADVENTURE_FLAG_AUTO_JUMP,
            ADVENTURE_FLAG_ALLOW_FLIGHT,
            ADVENTURE_FLAG_NO_CLIP,
            ADVENTURE_FLAG_WORLD_BUILDER,
            ADVENTURE_FLAG_IS_FLYING,
            ADVENTURE_FLAG_MUTED,
        ];
        for flag in flags {
            let pkt = adventure_settings(flag, ADVENTURE_PERMISSION_NORMAL);
            assert_eq!(parse_adventure_settings(&pkt[1..]).unwrap().flags(), flag);
        }
    }

    #[test]
    fn adventure_settings_rejects_truncated_or_empty_body() {
        assert!(parse_adventure_settings(&[]).is_err()); // empty
        assert!(parse_adventure_settings(&[0x20]).is_err()); // missing permission
        assert!(parse_adventure_settings(&[0x20, 0x01]).is_ok()); // flags + permission
        assert!(parse_adventure_settings(&[0x80]).is_err()); // truncated uvarint
        assert!(parse_adventure_settings(&[0x80, 0x00, 0x00]).is_ok()); // 0x00 0x00 == flag 0 + perm 0
        assert!(parse_adventure_settings(&[0xff, 0xff, 0xff, 0xff, 0x7f]).is_err());
        // overflow
    }

    #[test]
    fn more_simple_packet_parsers_roundtrip() {
        assert_eq!(
            parse_container_close(payload_id(&container_close(5), ids::CONTAINER_CLOSE))
                .unwrap()
                .window_id,
            5
        );
        let a = parse_animate(payload_id(&animate_with_float(2, 9, None), ids::ANIMATE)).unwrap();
        assert_eq!((a.action, a.entity_runtime_id, a.float), (2, 9, None));
        let a = parse_animate(payload_id(
            &animate_with_float(0x80, 9, Some(1.5)),
            ids::ANIMATE,
        ))
        .unwrap();
        assert_eq!((a.action, a.entity_runtime_id), (0x80, 9));
        assert!((a.float.unwrap() - 1.5).abs() < 0.001);
        let r = parse_respawn(payload_id(&respawn(1.0, 2.0, 3.0), ids::RESPAWN)).unwrap();
        assert!(
            (r.x - 1.0).abs() < 0.001 && (r.y - 2.0).abs() < 0.001 && (r.z - 3.0).abs() < 0.001
        );
        let sc = parse_show_credits(payload_id(&show_credits(7, 1), ids::SHOW_CREDITS)).unwrap();
        assert_eq!((sc.player_eid, sc.status), (7, 1));
        assert_eq!(
            parse_camera(payload_id(&camera(42), ids::CAMERA)).unwrap(),
            (42, 42)
        );
        let e = parse_entity_event(payload_id(&entity_event(7, 3, 99), ids::ENTITY_EVENT)).unwrap();
        assert_eq!((e.entity_runtime_id, e.event, e.data), (7, 3, 99));
        let (ev, x, y, z, d) = parse_level_event(payload_id(
            &level_event(2001, 1.0, 2.0, 3.0, 4),
            ids::LEVEL_EVENT,
        ))
        .unwrap();
        assert_eq!((ev, d), (2001, 4));
        assert!((x - 1.0).abs() < 0.001 && (y - 2.0).abs() < 0.001 && (z - 3.0).abs() < 0.001);
        assert_eq!(
            parse_set_entity_link(payload_id(&set_entity_link(1, 2, 3), ids::SET_ENTITY_LINK))
                .unwrap(),
            (1, 2, 3)
        );
        assert_eq!(
            parse_container_set_data(payload_id(
                &container_set_data(2, 0, 50),
                ids::CONTAINER_SET_DATA
            ))
            .unwrap(),
            (2, 0, 50)
        );
        let (dim, x, y, z, respawned) = parse_change_dimension(payload_id(
            &change_dimension(1, 10.0, 64.0, 20.0, true),
            ids::CHANGE_DIMENSION,
        ))
        .unwrap();
        assert_eq!((dim, respawned), (1, true));
        assert!((x - 10.0).abs() < 0.001 && (y - 64.0).abs() < 0.001 && (z - 20.0).abs() < 0.001);
        assert_eq!(
            parse_simple_event(payload_id(&simple_event(7), ids::SIMPLE_EVENT)).unwrap(),
            7
        );
    }

    #[test]
    fn text_packet_roundtrip_all_types() {
        let p = parse_text(payload_id(&text_raw("hello"), ids::TEXT)).unwrap();
        assert_eq!((p.kind, p.message.as_str()), (TEXT_RAW, "hello"));
        let p = parse_text(payload_id(&text_chat("src", "msg"), ids::TEXT)).unwrap();
        assert_eq!(
            (p.kind, p.source.as_str(), p.message.as_str()),
            (TEXT_CHAT, "src", "msg")
        );
        let p = parse_text(payload_id(&text_translation("key", &["a", "b"]), ids::TEXT)).unwrap();
        assert_eq!(p.kind, TEXT_TRANSLATION);
        assert_eq!(p.message, "key");
        assert_eq!(p.parameters, vec!["a".to_string(), "b".to_string()]);
        let p = parse_text(payload_id(&text_popup("src", "pop"), ids::TEXT)).unwrap();
        assert_eq!(
            (p.kind, p.source.as_str(), p.message.as_str()),
            (TEXT_POPUP, "src", "pop")
        );
        let p = parse_text(payload_id(&text_tip("tip"), ids::TEXT)).unwrap();
        assert_eq!((p.kind, p.message.as_str()), (TEXT_TIP, "tip"));
        let p = parse_text(payload_id(&text_system("sys"), ids::TEXT)).unwrap();
        assert_eq!((p.kind, p.message.as_str()), (TEXT_SYSTEM, "sys"));
        let p = parse_text(payload_id(&text_whisper("src", "wh"), ids::TEXT)).unwrap();
        assert_eq!(
            (p.kind, p.source.as_str(), p.message.as_str()),
            (TEXT_WHISPER, "src", "wh")
        );
        let p = parse_text(payload_id(&text_announcement("srv", "ann"), ids::TEXT)).unwrap();
        assert_eq!(
            (p.kind, p.source.as_str(), p.message.as_str()),
            (TEXT_ANNOUNCEMENT, "srv", "ann")
        );
        let p = parse_text(payload_id(&text_full(TEXT_CHAT, "s", "m", &[]), ids::TEXT)).unwrap();
        assert_eq!(
            (p.kind, p.source.as_str(), p.message.as_str()),
            (TEXT_CHAT, "s", "m")
        );
    }

    #[test]
    fn set_time_roundtrip() {
        let pkt = set_time(6000);
        assert_eq!(
            parse_set_time(payload_id(&pkt, ids::SET_TIME)).unwrap(),
            6000
        );
        assert_eq!(
            parse_set_time_full(payload_id(&pkt, ids::SET_TIME)).unwrap(),
            SetTimeInput { time: 6000 }
        );
    }

    #[test]
    fn set_difficulty_roundtrip() {
        let pkt = set_difficulty(DIFFICULTY_HARD);
        assert_eq!(
            parse_set_difficulty(payload_id(&pkt, ids::SET_DIFFICULTY)).unwrap(),
            DIFFICULTY_HARD
        );
        assert_eq!(
            parse_set_difficulty_full(payload_id(&pkt, ids::SET_DIFFICULTY)).unwrap(),
            SetDifficultyInput {
                difficulty: DIFFICULTY_HARD
            }
        );
    }

    #[test]
    fn player_list_and_player_input_roundtrip() {
        let entry = PlayerListEntry {
            uuid: [7u8; 16],
            entity_unique_id: 99,
            name: "Steve",
            skin_id: "",
            skin: &[1, 2, 3],
        };
        let pkt = player_list_add(&[entry]);
        match parse_player_list(payload_id(&pkt, ids::PLAYER_LIST)).unwrap() {
            PlayerListInput::Add(es) => {
                assert_eq!(es.len(), 1);
                assert_eq!(es[0].name, "Steve");
                assert_eq!(es[0].entity_unique_id, 99);
                assert_eq!(es[0].skin, vec![1, 2, 3]);
            }
            _ => panic!("expected add"),
        }
        let pkt = player_list_remove(&[[7u8; 16]]);
        match parse_player_list(payload_id(&pkt, ids::PLAYER_LIST)).unwrap() {
            PlayerListInput::Remove(us) => assert_eq!(us, vec![[7u8; 16]]),
            _ => panic!("expected remove"),
        }
        let pkt = player_input(0.5, -0.5, true, false);
        let p = parse_player_input(payload_id(&pkt, ids::PLAYER_INPUT)).unwrap();
        assert!((p.motion_x - 0.5).abs() < 0.001 && (p.motion_y + 0.5).abs() < 0.001);
        assert!(p.jumping && !p.sneaking);
    }

    #[test]
    fn simple_packet_parsers_roundtrip() {
        assert_eq!(
            parse_play_status(payload_id(&play_status(3), ids::PLAY_STATUS)).unwrap(),
            3
        );
        assert_eq!(
            parse_disconnect(payload_id(&disconnect("bye"), ids::DISCONNECT)).unwrap(),
            (false, "bye".to_string())
        );
        assert_eq!(
            parse_disconnect(payload_id(&disconnect_hidden(), ids::DISCONNECT)).unwrap(),
            (true, String::new())
        );
        assert_eq!(
            parse_set_time(payload_id(&set_time(1234), ids::SET_TIME)).unwrap(),
            1234
        );
        assert_eq!(
            parse_set_difficulty(payload_id(&set_difficulty(2), ids::SET_DIFFICULTY)).unwrap(),
            2
        );
        assert_eq!(
            parse_set_commands_enabled(payload_id(
                &set_commands_enabled(true),
                ids::SET_COMMANDS_ENABLED
            ))
            .unwrap(),
            true
        );
        assert_eq!(
            parse_set_health(payload_id(&set_health(20), ids::SET_HEALTH)).unwrap(),
            20
        );
        assert_eq!(
            parse_chunk_radius_updated(payload_id(
                &chunk_radius_updated(8),
                ids::CHUNK_RADIUS_UPDATED
            ))
            .unwrap(),
            8
        );
        assert_eq!(
            parse_remove_entity(payload_id(&remove_entity(99), ids::REMOVE_ENTITY)).unwrap(),
            99
        );
        assert_eq!(
            parse_set_spawn_position(payload_id(
                &set_spawn_position(1, 10, 64, -5, true),
                ids::SET_SPAWN_POSITION
            ))
            .unwrap(),
            (1, 10, 64, -5, true)
        );
        assert_eq!(
            parse_transfer(payload_id(&transfer("127.0.0.1", 19132), ids::TRANSFER)).unwrap(),
            ("127.0.0.1".to_string(), 19132)
        );
        assert_eq!(
            parse_set_entity_motion(payload_id(
                &set_entity_motion(7, 1.0, 2.0, 3.0),
                ids::SET_ENTITY_MOTION
            ))
            .unwrap(),
            (7, 1.0, 2.0, 3.0)
        );
        assert_eq!(
            parse_take_item_entity(payload_id(&take_item_entity(5, 6), ids::TAKE_ITEM_ENTITY))
                .unwrap(),
            (5, 6)
        );
        // builder args: (eid,x,y,z,pitch,yaw,head_yaw,on_ground,teleported) but wire order is pitch,head_yaw,yaw
        let me = move_entity(9, 1.0, 2.0, 3.0, 10, 20, 30, true, false);
        let (eid, x, y, z, pitch, head_yaw, yaw, on_ground, teleported) =
            parse_move_entity(payload_id(&me, ids::MOVE_ENTITY)).unwrap();
        assert_eq!(
            (eid, pitch, head_yaw, yaw, on_ground, teleported),
            (9, 10, 30, 20, true, false)
        );
        assert!((x - 1.0).abs() < 0.001 && (y - 2.0).abs() < 0.001 && (z - 3.0).abs() < 0.001);
    }

    #[test]
    fn crafting_data_full_roundtrip() {
        let uuid = [7u8; 16];
        let entries = vec![
            CraftingRecipe::Shapeless {
                input: vec![Item::new(3, 0, 1)],
                output: vec![Item::new(4, 0, 1)],
                uuid,
            },
            CraftingRecipe::Shaped {
                width: 1,
                height: 1,
                input: vec![Item::new(3, 0, 1)],
                output: vec![Item::new(4, 0, 4)],
                uuid,
            },
            CraftingRecipe::Furnace {
                input_id: 3,
                output: Item::new(4, 0, 1),
            },
            CraftingRecipe::FurnaceData {
                input_id: 3,
                input_damage: 1,
                output: Item::new(4, 0, 1),
            },
            CraftingRecipe::Multi { uuid },
            CraftingRecipe::ShulkerBox {
                input: vec![Item::new(3, 0, 1)],
                output: vec![Item::new(4, 0, 1)],
                uuid,
            },
        ];
        let pkt = crafting_data_full(&entries, true);
        let payload = payload_id(&pkt, ids::CRAFTING_DATA);
        let (parsed, clean) = parse_crafting_data(payload).unwrap();
        assert_eq!(parsed, entries);
        assert!(clean);
    }

    #[test]
    fn crafting_data_empty_matches_minimal_builder() {
        // The existing minimal builder emits count=0 + cleanRecipes=false.
        let pkt = crafting_data_full(&[], false);
        let payload = payload_id(&pkt, ids::CRAFTING_DATA);
        let (parsed, clean) = parse_crafting_data(payload).unwrap();
        assert!(parsed.is_empty());
        assert!(!clean);
    }

    #[test]
    fn inventory_action_layout() {
        let item = Item::new(3, 0, 5);
        let pkt = inventory_action(INVENTORY_ACTION_GIVE_ITEM, &item, 1, 2);
        let mut r = Reader::new(payload_id(&pkt, ids::INVENTORY_ACTION));
        assert_eq!(r.uvarint().unwrap(), INVENTORY_ACTION_GIVE_ITEM);
        assert_eq!(Item::read(&mut r).unwrap(), item);
        assert_eq!(r.varint().unwrap(), 1);
        assert_eq!(r.varint().unwrap(), 2);
        assert!(r.is_empty());
    }
}
