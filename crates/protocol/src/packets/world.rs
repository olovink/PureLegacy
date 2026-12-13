//! World, block, event, command and UI packets.

use crate::ids;
use crate::reader::{Reader, Result};
use crate::writer::Writer;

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

pub fn parse_chunk_radius_updated(payload: &[u8]) -> Result<i32> {
    let mut r = Reader::new(payload);
    r.varint()
}

pub fn parse_set_spawn_position(payload: &[u8]) -> Result<(i32, i32, i32, i32, bool)> {
    let mut r = Reader::new(payload);
    let t = r.varint()?;
    let (x, y, z) = r.block_pos()?;
    let forced = r.bool()?;
    Ok((t, x, y, z, forced))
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

pub fn level_sound_event(input: LevelSoundEventInput) -> Vec<u8> {
    let LevelSoundEventInput {
        sound,
        x,
        y,
        z,
        extra_data,
        pitch,
        unknown_bool,
        disable_relative_volume,
    } = input;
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

    let json =
        serde_json::to_string(&serde_json::Value::Object(map)).unwrap_or_else(|_| "{}".to_string());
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

/// Parameters for [`clientbound_map_item_data_full`].
#[derive(Debug, Clone, Copy)]
pub struct MapItemDataInput<'a> {
    pub map_id: i32,
    pub scale: u8,
    pub eids: &'a [i32],
    pub decorations: &'a [MapDecoration],
    pub width: i32,
    pub height: i32,
    pub x_offset: i32,
    pub y_offset: i32,
    pub colors: &'a [u32],
}

/// `ClientboundMapItemDataPacket` (0x43), full protocol-113 layout.
pub fn clientbound_map_item_data_full(input: MapItemDataInput<'_>) -> Vec<u8> {
    let MapItemDataInput {
        map_id,
        scale,
        eids,
        decorations,
        width,
        height,
        x_offset,
        y_offset,
        colors,
    } = input;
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
// CraftingData (0x35) вЂ” full protocol-113 recipe serialization.
// Reference: PocketMine-MP 1.6.2 `CraftingDataPacket`.
// ============================================================================
