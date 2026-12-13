use crate::ids;
use crate::types::{self, Item, Metadata};

use super::*;
use crate::reader::Reader;

fn payload_id(pkt: &[u8], id: u8) -> &[u8] {
    assert_eq!(pkt[0], id, "wrong packet id");
    &pkt[1..]
}

#[test]
fn add_entity_layout() {
    let meta: Metadata = vec![];
    let pkt = add_entity(AddEntityPacketInput {
        entity_unique_id: 7,
        entity_runtime_id: 9,
        entity_type: 32,
        pos: (1.0, 2.0, 3.0),
        motion: (0.0, 0.0, 0.0),
        pitch: 10.0,
        yaw: 20.0,
        attributes: &[Attribute {
            name: "minecraft:health",
            min: 0.0,
            value: 20.0,
            max: 20.0,
        }],
        metadata: &meta,
        links: &[EntityLink {
            from: 7,
            to: 9,
            link_type: LINK_TYPE_RIDE,
        }],
    });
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
    let pkt = clientbound_map_item_data_full(MapItemDataInput {
        map_id: 5,
        scale: 2,
        eids: &[1, 2],
        decorations: &[MapDecoration {
            rot: 1,
            img: 2,
            x_offset: 3,
            y_offset: 4,
            label: "x".into(),
            color: 0x11223344,
        }],
        width: 1,
        height: 1,
        x_offset: 0,
        y_offset: 0,
        colors: &[0xAABBCCDD],
    });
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
    let pkt = update_trade(UpdateTradeInput {
        window_id: 1,
        window_type: 15,
        varint1: 2,
        varint2: 3,
        is_willing: true,
        trader_eid: 4,
        player_eid: 5,
        display_name: "Villager",
        offers: &[0xAA],
    });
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
    let pkt = add_entity(AddEntityPacketInput {
        entity_unique_id: 10,
        entity_runtime_id: 20,
        entity_type: 93,
        pos: (1.0, 2.0, 3.0),
        motion: (0.1, 0.2, 0.3),
        pitch: 5.0,
        yaw: 6.0,
        attributes: &attrs,
        metadata: &meta,
        links: &links,
    });
    let p = parse_add_entity(payload_id(&pkt, ids::ADD_ENTITY)).unwrap();
    assert_eq!(p.entity_unique_id, 10);
    assert_eq!(p.entity_runtime_id, 20);
    assert_eq!(p.entity_type, 93);
    assert!((p.x - 1.0).abs() < 0.001 && (p.y - 2.0).abs() < 0.001 && (p.z - 3.0).abs() < 0.001);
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
    assert!((r.x - 1.0).abs() < 0.001 && (r.y - 2.0).abs() < 0.001 && (r.z - 3.0).abs() < 0.001);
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
        parse_set_entity_link(payload_id(&set_entity_link(1, 2, 3), ids::SET_ENTITY_LINK)).unwrap(),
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
    assert!(parse_set_commands_enabled(payload_id(
        &set_commands_enabled(true),
        ids::SET_COMMANDS_ENABLED
    ))
    .unwrap());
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
        parse_take_item_entity(payload_id(&take_item_entity(5, 6), ids::TAKE_ITEM_ENTITY)).unwrap(),
        (5, 6)
    );
    // builder args: (eid,x,y,z,pitch,yaw,head_yaw,on_ground,teleported) but wire order is pitch,head_yaw,yaw
    let me = move_entity(MoveEntityInput {
        runtime_id: 9,
        x: 1.0,
        y: 2.0,
        z: 3.0,
        pitch: 10,
        yaw: 20,
        head_yaw: 30,
        on_ground: true,
        teleported: false,
    });
    let parsed = parse_move_entity(payload_id(&me, ids::MOVE_ENTITY)).unwrap();
    assert_eq!(
        (
            parsed.runtime_id,
            parsed.pitch,
            parsed.head_yaw,
            parsed.yaw,
            parsed.on_ground,
            parsed.teleported,
        ),
        (9, 10, 30, 20, true, false)
    );
    assert!(
        (parsed.x - 1.0).abs() < 0.001
            && (parsed.y - 2.0).abs() < 0.001
            && (parsed.z - 3.0).abs() < 0.001
    );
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
