//! Packet ids for Minecraft Bedrock 1.1.5, protocol version 113.
//!
//! Source: PocketMine-MP 1.6.2 `ProtocolInfo` (commit 2c6205e3).

pub const LOGIN: u8 = 0x01;
pub const PLAY_STATUS: u8 = 0x02;
pub const SERVER_TO_CLIENT_HANDSHAKE: u8 = 0x03;
pub const CLIENT_TO_SERVER_HANDSHAKE: u8 = 0x04;
pub const DISCONNECT: u8 = 0x05;
pub const RESOURCE_PACKS_INFO: u8 = 0x06;
pub const RESOURCE_PACK_STACK: u8 = 0x07;
pub const RESOURCE_PACK_CLIENT_RESPONSE: u8 = 0x08;
pub const TEXT: u8 = 0x09;
pub const SET_TIME: u8 = 0x0a;
pub const START_GAME: u8 = 0x0b;
pub const ADD_PLAYER: u8 = 0x0c;
pub const ADD_ENTITY: u8 = 0x0d;
pub const REMOVE_ENTITY: u8 = 0x0e;
pub const ADD_ITEM_ENTITY: u8 = 0x0f;
pub const ADD_HANGING_ENTITY: u8 = 0x10;
pub const TAKE_ITEM_ENTITY: u8 = 0x11;
pub const MOVE_ENTITY: u8 = 0x12;
pub const MOVE_PLAYER: u8 = 0x13;
pub const RIDER_JUMP: u8 = 0x14;
pub const REMOVE_BLOCK: u8 = 0x15;
pub const UPDATE_BLOCK: u8 = 0x16;
pub const ADD_PAINTING: u8 = 0x17;
pub const EXPLODE: u8 = 0x18;
pub const LEVEL_SOUND_EVENT: u8 = 0x19;
pub const LEVEL_EVENT: u8 = 0x1a;
pub const BLOCK_EVENT: u8 = 0x1b;
pub const ENTITY_EVENT: u8 = 0x1c;
pub const MOB_EFFECT: u8 = 0x1d;
pub const UPDATE_ATTRIBUTES: u8 = 0x1e;
pub const MOB_EQUIPMENT: u8 = 0x1f;
pub const MOB_ARMOR_EQUIPMENT: u8 = 0x20;
pub const INTERACT: u8 = 0x21;
pub const BLOCK_PICK_REQUEST: u8 = 0x22;
pub const USE_ITEM: u8 = 0x23;
pub const PLAYER_ACTION: u8 = 0x24;
pub const ENTITY_FALL: u8 = 0x25;
pub const HURT_ARMOR: u8 = 0x26;
pub const SET_ENTITY_DATA: u8 = 0x27;
pub const SET_ENTITY_MOTION: u8 = 0x28;
pub const SET_ENTITY_LINK: u8 = 0x29;
pub const SET_HEALTH: u8 = 0x2a;
pub const SET_SPAWN_POSITION: u8 = 0x2b;
pub const ANIMATE: u8 = 0x2c;
pub const RESPAWN: u8 = 0x2d;
pub const DROP_ITEM: u8 = 0x2e;
pub const INVENTORY_ACTION: u8 = 0x2f;
pub const CONTAINER_OPEN: u8 = 0x30;
pub const CONTAINER_CLOSE: u8 = 0x31;
pub const CONTAINER_SET_SLOT: u8 = 0x32;
pub const CONTAINER_SET_DATA: u8 = 0x33;
pub const CONTAINER_SET_CONTENT: u8 = 0x34;
pub const CRAFTING_DATA: u8 = 0x35;
pub const CRAFTING_EVENT: u8 = 0x36;
pub const ADVENTURE_SETTINGS: u8 = 0x37;
pub const BLOCK_ENTITY_DATA: u8 = 0x38;
pub const PLAYER_INPUT: u8 = 0x39;
pub const FULL_CHUNK_DATA: u8 = 0x3a;
pub const SET_COMMANDS_ENABLED: u8 = 0x3b;
pub const SET_DIFFICULTY: u8 = 0x3c;
pub const CHANGE_DIMENSION: u8 = 0x3d;
pub const SET_PLAYER_GAME_TYPE: u8 = 0x3e;
pub const PLAYER_LIST: u8 = 0x3f;
pub const SIMPLE_EVENT: u8 = 0x40;
pub const EVENT: u8 = 0x41;
pub const SPAWN_EXPERIENCE_ORB: u8 = 0x42;
pub const CLIENTBOUND_MAP_ITEM_DATA: u8 = 0x43;
pub const MAP_INFO_REQUEST: u8 = 0x44;
pub const REQUEST_CHUNK_RADIUS: u8 = 0x45;
pub const CHUNK_RADIUS_UPDATED: u8 = 0x46;
pub const ITEM_FRAME_DROP_ITEM: u8 = 0x47;
pub const REPLACE_ITEM_IN_SLOT: u8 = 0x48;
pub const GAME_RULES_CHANGED: u8 = 0x49;
pub const CAMERA: u8 = 0x4a;
pub const ADD_ITEM: u8 = 0x4b;
pub const BOSS_EVENT: u8 = 0x4c;
pub const SHOW_CREDITS: u8 = 0x4d;
pub const AVAILABLE_COMMANDS: u8 = 0x4e;
pub const COMMAND_STEP: u8 = 0x4f;
pub const COMMAND_BLOCK_UPDATE: u8 = 0x50;
pub const UPDATE_TRADE: u8 = 0x51;
pub const UPDATE_EQUIP: u8 = 0x52;
pub const RESOURCE_PACK_DATA_INFO: u8 = 0x53;
pub const RESOURCE_PACK_CHUNK_DATA: u8 = 0x54;
pub const RESOURCE_PACK_CHUNK_REQUEST: u8 = 0x55;
pub const TRANSFER: u8 = 0x56;
pub const PLAY_SOUND: u8 = 0x57;
pub const STOP_SOUND: u8 = 0x58;
pub const SET_TITLE: u8 = 0x59;
pub const ADD_BEHAVIOR_TREE: u8 = 0x5a;
pub const STRUCTURE_BLOCK_UPDATE: u8 = 0x5b;
pub const SHOW_STORE_OFFER: u8 = 0x5c;
pub const PURCHASE_RECEIPT: u8 = 0x5d;

/// Outer id of a compressed batch packet.
pub const BATCH: u8 = 0xfe;

pub const CURRENT_PROTOCOL: u32 = 113;
pub const MINECRAFT_VERSION: &str = "1.1.5";
pub const MINECRAFT_VERSION_NETWORK: &str = "1.1.5";

/// Whether `id` is a packet defined by protocol 113.
///
/// This covers both directions: inbound, outbound and duplex ids. It is used by
/// the server dispatcher so a valid client packet can never be rejected merely
/// because there is no gameplay handler for it.
pub fn is_known(id: u8) -> bool {
    name(id) != "Unknown"
}

/// Whether `id` is a protocol-113 packet which can only travel server→client.
///
/// Inbound packets must have a dedicated parser and handler; this is not a
/// generic "known packet" fallback. `StructureBlockUpdate` is intentionally not
/// included: its protocol-113 layout is not defined by the reference server.
pub fn is_clientbound_only(id: u8) -> bool {
    matches!(
        id,
        PLAY_STATUS
            | SERVER_TO_CLIENT_HANDSHAKE
            | DISCONNECT
            | RESOURCE_PACKS_INFO
            | RESOURCE_PACK_STACK
            | SET_TIME
            | START_GAME
            | ADD_PLAYER
            | ADD_ENTITY
            | REMOVE_ENTITY
            | ADD_ITEM_ENTITY
            | ADD_HANGING_ENTITY
            | TAKE_ITEM_ENTITY
            | MOVE_ENTITY
            | UPDATE_BLOCK
            | ADD_PAINTING
            | EXPLODE
            | LEVEL_EVENT
            | BLOCK_EVENT
            | MOB_EFFECT
            | UPDATE_ATTRIBUTES
            | HURT_ARMOR
            | SET_ENTITY_DATA
            | SET_ENTITY_MOTION
            | SET_ENTITY_LINK
            | SET_HEALTH
            | SET_SPAWN_POSITION
            | CONTAINER_OPEN
            | CONTAINER_SET_DATA
            | CONTAINER_SET_CONTENT
            | CRAFTING_DATA
            | FULL_CHUNK_DATA
            | SET_COMMANDS_ENABLED
            | SET_DIFFICULTY
            | CHANGE_DIMENSION
            | PLAYER_LIST
            | CLIENTBOUND_MAP_ITEM_DATA
            | CHUNK_RADIUS_UPDATED
            | REPLACE_ITEM_IN_SLOT
            | GAME_RULES_CHANGED
            | CAMERA
            | ADD_ITEM
            | AVAILABLE_COMMANDS
            | UPDATE_TRADE
            | UPDATE_EQUIP
            | RESOURCE_PACK_DATA_INFO
            | RESOURCE_PACK_CHUNK_DATA
            | TRANSFER
            | PLAY_SOUND
            | STOP_SOUND
            | SET_TITLE
            | ADD_BEHAVIOR_TREE
            | SHOW_STORE_OFFER
    )
}

/// Human readable name for logging.
pub fn name(id: u8) -> &'static str {
    match id {
        LOGIN => "Login",
        PLAY_STATUS => "PlayStatus",
        SERVER_TO_CLIENT_HANDSHAKE => "ServerToClientHandshake",
        CLIENT_TO_SERVER_HANDSHAKE => "ClientToServerHandshake",
        DISCONNECT => "Disconnect",
        RESOURCE_PACKS_INFO => "ResourcePacksInfo",
        RESOURCE_PACK_STACK => "ResourcePackStack",
        RESOURCE_PACK_CLIENT_RESPONSE => "ResourcePackClientResponse",
        TEXT => "Text",
        SET_TIME => "SetTime",
        START_GAME => "StartGame",
        ADD_PLAYER => "AddPlayer",
        ADD_ENTITY => "AddEntity",
        REMOVE_ENTITY => "RemoveEntity",
        ADD_ITEM_ENTITY => "AddItemEntity",
        ADD_HANGING_ENTITY => "AddHangingEntity",
        TAKE_ITEM_ENTITY => "TakeItemEntity",
        MOVE_ENTITY => "MoveEntity",
        MOVE_PLAYER => "MovePlayer",
        RIDER_JUMP => "RiderJump",
        REMOVE_BLOCK => "RemoveBlock",
        UPDATE_BLOCK => "UpdateBlock",
        ADD_PAINTING => "AddPainting",
        EXPLODE => "Explode",
        LEVEL_SOUND_EVENT => "LevelSoundEvent",
        LEVEL_EVENT => "LevelEvent",
        BLOCK_EVENT => "BlockEvent",
        ENTITY_EVENT => "EntityEvent",
        MOB_EFFECT => "MobEffect",
        UPDATE_ATTRIBUTES => "UpdateAttributes",
        MOB_EQUIPMENT => "MobEquipment",
        MOB_ARMOR_EQUIPMENT => "MobArmorEquipment",
        INTERACT => "Interact",
        BLOCK_PICK_REQUEST => "BlockPickRequest",
        USE_ITEM => "UseItem",
        PLAYER_ACTION => "PlayerAction",
        ENTITY_FALL => "EntityFall",
        HURT_ARMOR => "HurtArmor",
        SET_ENTITY_DATA => "SetEntityData",
        SET_ENTITY_MOTION => "SetEntityMotion",
        SET_ENTITY_LINK => "SetEntityLink",
        SET_HEALTH => "SetHealth",
        SET_SPAWN_POSITION => "SetSpawnPosition",
        ANIMATE => "Animate",
        RESPAWN => "Respawn",
        DROP_ITEM => "DropItem",
        INVENTORY_ACTION => "InventoryAction",
        CONTAINER_OPEN => "ContainerOpen",
        CONTAINER_CLOSE => "ContainerClose",
        CONTAINER_SET_SLOT => "ContainerSetSlot",
        CONTAINER_SET_DATA => "ContainerSetData",
        CONTAINER_SET_CONTENT => "ContainerSetContent",
        CRAFTING_DATA => "CraftingData",
        CRAFTING_EVENT => "CraftingEvent",
        ADVENTURE_SETTINGS => "AdventureSettings",
        BLOCK_ENTITY_DATA => "BlockEntityData",
        PLAYER_INPUT => "PlayerInput",
        FULL_CHUNK_DATA => "FullChunkData",
        SET_COMMANDS_ENABLED => "SetCommandsEnabled",
        SET_DIFFICULTY => "SetDifficulty",
        CHANGE_DIMENSION => "ChangeDimension",
        SET_PLAYER_GAME_TYPE => "SetPlayerGameType",
        PLAYER_LIST => "PlayerList",
        SIMPLE_EVENT => "SimpleEvent",
        EVENT => "Event",
        SPAWN_EXPERIENCE_ORB => "SpawnExperienceOrb",
        CLIENTBOUND_MAP_ITEM_DATA => "ClientboundMapItemData",
        MAP_INFO_REQUEST => "MapInfoRequest",
        REQUEST_CHUNK_RADIUS => "RequestChunkRadius",
        CHUNK_RADIUS_UPDATED => "ChunkRadiusUpdated",
        ITEM_FRAME_DROP_ITEM => "ItemFrameDropItem",
        REPLACE_ITEM_IN_SLOT => "ReplaceItemInSlot",
        GAME_RULES_CHANGED => "GameRulesChanged",
        CAMERA => "Camera",
        ADD_ITEM => "AddItem",
        BOSS_EVENT => "BossEvent",
        SHOW_CREDITS => "ShowCredits",
        AVAILABLE_COMMANDS => "AvailableCommands",
        COMMAND_STEP => "CommandStep",
        COMMAND_BLOCK_UPDATE => "CommandBlockUpdate",
        UPDATE_TRADE => "UpdateTrade",
        UPDATE_EQUIP => "UpdateEquip",
        RESOURCE_PACK_DATA_INFO => "ResourcePackDataInfo",
        RESOURCE_PACK_CHUNK_DATA => "ResourcePackChunkData",
        RESOURCE_PACK_CHUNK_REQUEST => "ResourcePackChunkRequest",
        TRANSFER => "Transfer",
        PLAY_SOUND => "PlaySound",
        STOP_SOUND => "StopSound",
        SET_TITLE => "SetTitle",
        ADD_BEHAVIOR_TREE => "AddBehaviorTree",
        STRUCTURE_BLOCK_UPDATE => "StructureBlockUpdate",
        SHOW_STORE_OFFER => "ShowStoreOffer",
        PURCHASE_RECEIPT => "PurchaseReceipt",
        BATCH => "Batch",
        _ => "Unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_protocol_113_packet_id_is_known() {
        for id in 0x01..=0x5d {
            assert!(is_known(id), "0x{id:02x} must be known");
        }
        assert!(is_known(BATCH));
        assert!(!is_known(0x00));
        assert!(!is_known(0x5e));
        assert!(!is_known(0xff));
    }
}
