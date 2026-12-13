//! Entity, player-state, movement, attributes and boss packets.

use crate::ids;
use crate::reader::{Reader, Result};
use crate::types::{self, Item, Metadata};
use crate::writer::Writer;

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

/// Parameters for [`add_player`].
#[derive(Debug, Clone, Copy)]
pub struct AddPlayerInput<'a> {
    pub uuid: [u8; 16],
    pub name: &'a str,
    pub entity_unique_id: i64,
    pub entity_runtime_id: u64,
    pub pos: (f32, f32, f32),
    pub pitch: f32,
    pub yaw: f32,
    pub item: &'a Item,
    pub metadata: &'a Metadata,
}

pub fn add_player(input: AddPlayerInput<'_>) -> Vec<u8> {
    let AddPlayerInput {
        uuid,
        name,
        entity_unique_id,
        entity_runtime_id,
        pos,
        pitch,
        yaw,
        item,
        metadata,
    } = input;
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

pub fn move_player(input: MovePlayerInput) -> Vec<u8> {
    let mut w = Writer::with_id(ids::MOVE_PLAYER);
    w.uvarlong(input.entity_runtime_id);
    w.vec3f(input.position.0, input.position.1, input.position.2);
    w.le_f32(input.pitch);
    w.le_f32(input.yaw);
    w.le_f32(input.head_yaw);
    w.u8(input.mode);
    w.bool(input.on_ground);
    w.uvarlong(input.riding_runtime_id);
    if input.mode == 2 {
        w.le_i32(input.teleport_int1);
        w.le_i32(input.teleport_int2);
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
    move_player(MovePlayerInput {
        entity_runtime_id,
        position: pos,
        pitch,
        yaw,
        head_yaw,
        body_yaw: head_yaw,
        mode,
        on_ground,
        riding_runtime_id: 0,
        teleport_int1: 0,
        teleport_int2: 0,
    })
}
// TextPacket (0x09) types, protocol-113.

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

pub fn remove_entity(entity_unique_id: i64) -> Vec<u8> {
    let mut w = Writer::with_id(ids::REMOVE_ENTITY);
    w.varlong(entity_unique_id);
    w.into_vec()
}
// `UpdateBlock` (0x16) flags, protocol-113 `UpdateBlockPacket.FLAG_*`.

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

pub fn parse_set_health(payload: &[u8]) -> Result<i32> {
    let mut r = Reader::new(payload);
    r.varint()
}

pub fn parse_remove_entity(payload: &[u8]) -> Result<i64> {
    let mut r = Reader::new(payload);
    r.varlong()
}

pub fn parse_set_entity_motion(payload: &[u8]) -> Result<(u64, f32, f32, f32)> {
    let mut r = Reader::new(payload);
    let eid = r.uvarlong()?;
    let (x, y, z) = r.vec3f()?;
    Ok((eid, x, y, z))
}

/// Decoded `MoveEntity` payload.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveEntityInput {
    pub runtime_id: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub pitch: u8,
    pub head_yaw: u8,
    pub yaw: u8,
    pub on_ground: bool,
    pub teleported: bool,
}

pub fn parse_move_entity(payload: &[u8]) -> Result<MoveEntityInput> {
    let mut r = Reader::new(payload);
    let runtime_id = r.uvarlong()?;
    let (x, y, z) = r.vec3f()?;
    let pitch = r.u8()?;
    let head_yaw = r.u8()?;
    let yaw = r.u8()?;
    let on_ground = r.bool()?;
    let teleported = r.bool()?;
    Ok(MoveEntityInput {
        runtime_id,
        x,
        y,
        z,
        pitch,
        head_yaw,
        yaw,
        on_ground,
        teleported,
    })
}

pub fn parse_take_item_entity(payload: &[u8]) -> Result<(u64, u64)> {
    let mut r = Reader::new(payload);
    let target = r.uvarlong()?;
    let eid = r.uvarlong()?;
    Ok((target, eid))
}

pub fn set_entity_motion(entity_runtime_id: u64, x: f32, y: f32, z: f32) -> Vec<u8> {
    let mut w = Writer::with_id(ids::SET_ENTITY_MOTION);
    w.uvarlong(entity_runtime_id);
    w.vec3f(x, y, z);
    w.into_vec()
}

pub fn move_entity(input: MoveEntityInput) -> Vec<u8> {
    let mut w = Writer::with_id(ids::MOVE_ENTITY);
    w.uvarlong(input.runtime_id);
    w.vec3f(input.x, input.y, input.z);
    w.u8(input.pitch);
    w.u8(input.head_yaw);
    w.u8(input.yaw);
    w.bool(input.on_ground);
    w.bool(input.teleported);
    w.into_vec()
}

/// Parameters for [`add_item_entity`].
#[derive(Debug, Clone, Copy)]
pub struct AddItemEntityInput<'a> {
    pub entity_unique_id: i64,
    pub entity_runtime_id: u64,
    pub item: &'a Item,
    pub pos: (f32, f32, f32),
    pub velocity: (f32, f32, f32),
}

pub fn add_item_entity(input: AddItemEntityInput<'_>) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ADD_ITEM_ENTITY);
    w.varlong(input.entity_unique_id);
    w.uvarlong(input.entity_runtime_id);
    input.item.write(&mut w);
    w.vec3f(input.pos.0, input.pos.1, input.pos.2);
    w.vec3f(input.velocity.0, input.velocity.1, input.velocity.2);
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

/// Parameters for [`add_entity`].
#[derive(Debug, Clone, Copy)]
pub struct AddEntityPacketInput<'a> {
    pub entity_unique_id: i64,
    pub entity_runtime_id: u64,
    pub entity_type: u32,
    pub pos: (f32, f32, f32),
    pub motion: (f32, f32, f32),
    pub pitch: f32,
    pub yaw: f32,
    pub attributes: &'a [Attribute<'a>],
    pub metadata: &'a Metadata,
    pub links: &'a [EntityLink],
}

/// `AddEntityPacket` (0x0d).
pub fn add_entity(input: AddEntityPacketInput<'_>) -> Vec<u8> {
    let mut w = Writer::with_id(ids::ADD_ENTITY);
    w.varlong(input.entity_unique_id);
    w.uvarlong(input.entity_runtime_id);
    w.uvarint(input.entity_type);
    w.vec3f(input.pos.0, input.pos.1, input.pos.2);
    w.vec3f(input.motion.0, input.motion.1, input.motion.2);
    w.le_f32(input.pitch);
    w.le_f32(input.yaw);
    w.uvarint(input.attributes.len() as u32);
    for a in input.attributes {
        w.string(a.name);
        w.le_f32(a.min);
        w.le_f32(a.value);
        w.le_f32(a.max);
    }
    types::write_metadata(&mut w, input.metadata);
    w.uvarint(input.links.len() as u32);
    for l in input.links {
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
