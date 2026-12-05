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
pub fn client_to_server_handshake() -> Vec<u8> { Writer::with_id(ids::CLIENT_TO_SERVER_HANDSHAKE).into_vec() }
pub fn parse_server_to_client_handshake(payload: &[u8]) -> Result<(String, Vec<u8>)> {
    let mut r = Reader::new(payload); Ok((r.string()?, r.blob()?.to_vec()))
}
pub fn parse_client_to_server_handshake(_payload: &[u8]) -> Result<()> { Ok(()) }

pub fn disconnect(message: &str) -> Vec<u8> {
    let mut w = Writer::with_id(ids::DISCONNECT);
    w.bool(false);
    w.string(message);
    w.into_vec()
}
pub fn resource_packs_info() -> Vec<u8> {
    let mut w = Writer::with_id(ids::RESOURCE_PACKS_INFO);
    w.bool(false); w.le_u16(0); w.le_u16(0);
    w.into_vec()
}
pub fn resource_pack_stack() -> Vec<u8> {
    let mut w = Writer::with_id(ids::RESOURCE_PACK_STACK);
    w.bool(false); w.uvarint(0); w.uvarint(0);
    w.into_vec()
}
pub fn resource_pack_client_response(status: u8, pack_ids: &[String]) -> Vec<u8> {
    let mut w = Writer::with_id(ids::RESOURCE_PACK_CLIENT_RESPONSE);
    w.u8(status); w.le_u16(pack_ids.len() as u16);
    for id in pack_ids { w.string(id); }
    w.into_vec()
}
pub fn start_game(entity_unique_id: i64, entity_runtime_id: u64, gamemode: i32, pos:(f32,f32,f32), pitch:f32, yaw:f32, spawn:(i32,i32,i32), level_name:&str, time:i64) -> Vec<u8> {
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
pub fn set_time(time:i32)->Vec<u8>{ let mut w=Writer::with_id(ids::SET_TIME); w.varint(time); w.into_vec() }
pub fn set_spawn_position(spawn_type:i32,x:i32,y:i32,z:i32,forced:bool)->Vec<u8>{ let mut w=Writer::with_id(ids::SET_SPAWN_POSITION); w.varint(spawn_type); w.block_pos(x,y,z); w.bool(forced); w.into_vec() }
pub fn set_difficulty(difficulty:u32)->Vec<u8>{ let mut w=Writer::with_id(ids::SET_DIFFICULTY); w.uvarint(difficulty); w.into_vec() }
pub fn adventure_settings(flags:u32, permission:u32)->Vec<u8>{ let mut w=Writer::with_id(ids::ADVENTURE_SETTINGS); w.uvarint(flags); w.uvarint(permission); w.into_vec() }

#[derive(Clone,Debug)]
pub struct PlayerListEntry<'a> { pub uuid:[u8;16], pub entity_unique_id:i64, pub name:&'a str, pub skin_id:&'a str, pub skin:&'a [u8] }
pub fn player_list_add(entries:&[PlayerListEntry<'_>])->Vec<u8>{
    let mut w=Writer::with_id(ids::PLAYER_LIST); w.u8(0); w.uvarint(entries.len() as u32);
    for e in entries { w.uuid_wire(&e.uuid); w.varlong(e.entity_unique_id); w.string(e.name); w.string(e.skin_id); w.blob(e.skin); }
    w.into_vec()
}
pub fn player_list_remove(uuids:&[[u8;16]])->Vec<u8>{
    let mut w=Writer::with_id(ids::PLAYER_LIST); w.u8(1); w.uvarint(uuids.len() as u32);
    for u in uuids { w.uuid_wire(u); }
    w.into_vec()
}
pub fn add_player(uuid:[u8;16], name:&str, entity_unique_id:i64, entity_runtime_id:u64, pos:(f32,f32,f32), pitch:f32,yaw:f32, item:&Item, metadata:&Metadata)->Vec<u8>{
    let mut w=Writer::with_id(ids::ADD_PLAYER);
    w.uuid_wire(&uuid); w.string(name);
    w.varlong(entity_unique_id);
    w.uvarlong(entity_runtime_id);
    w.vec3f(pos.0,pos.1,pos.2);
    w.vec3f(0.0,0.0,0.0); // motion
    w.le_f32(pitch); w.le_f32(yaw); w.le_f32(yaw); // pitch, headYaw, yaw
    item.write(&mut w);
    types::write_metadata(&mut w, metadata);
    // 1.1.5 AddPlayer ends after metadata (LiteCore reference)
    w.into_vec()
}
pub fn move_player(entity_runtime_id:u64, x:f32,y:f32,z:f32, pitch:f32,yaw:f32,head_yaw:f32, mode:u8, on_ground:bool, other_eid:u64)->Vec<u8>{
    let mut w=Writer::with_id(ids::MOVE_PLAYER);
    w.uvarlong(entity_runtime_id); w.vec3f(x,y,z);
    w.le_f32(pitch); w.le_f32(yaw); w.le_f32(head_yaw);
    w.u8(mode); w.bool(on_ground); w.uvarlong(other_eid);
    if mode == 2 { w.le_i32(0); w.le_i32(0); }
    w.into_vec()
}
pub fn move_player_with_head_yaw(entity_runtime_id:u64, pos:(f32,f32,f32), pitch:f32,yaw:f32,head_yaw:f32, mode:u8, on_ground:bool)->Vec<u8>{
    move_player(entity_runtime_id,pos.0,pos.1,pos.2,pitch,yaw,head_yaw,mode,on_ground,0)
}
pub fn text_raw(message:&str)->Vec<u8>{ let mut w=Writer::with_id(ids::TEXT); w.u8(0); w.string(message); w.into_vec() }
pub fn text_chat(source:&str,message:&str)->Vec<u8>{ let mut w=Writer::with_id(ids::TEXT); w.u8(1); w.string(source); w.string(message); w.into_vec() }
pub fn text_system(message:&str)->Vec<u8>{ let mut w=Writer::with_id(ids::TEXT); w.u8(5); w.string(message); w.into_vec() }
pub const TEXT_RAW:u8=0; pub const TEXT_CHAT:u8=1; pub const TEXT_TRANSLATION:u8=2; pub const TEXT_POPUP:u8=3; pub const TEXT_TIP:u8=4; pub const TEXT_SYSTEM:u8=5; pub const TEXT_WHISPER:u8=6; pub const TEXT_ANNOUNCEMENT:u8=7;
pub fn text_tip(message:&str)->Vec<u8>{ let mut w=Writer::with_id(ids::TEXT); w.u8(TEXT_TIP); w.string(message); w.into_vec() }
pub fn text_popup(message:&str)->Vec<u8>{ let mut w=Writer::with_id(ids::TEXT); w.u8(TEXT_POPUP); w.string(""); w.string(message); w.into_vec() }
pub fn full_chunk_data(chunk_x:i32, chunk_z:i32, data:&[u8])->Vec<u8>{
    let mut w=Writer::with_id(ids::FULL_CHUNK_DATA); w.varint(chunk_x); w.varint(chunk_z); w.blob(data); w.into_vec()
}
pub fn chunk_radius_updated(radius:i32)->Vec<u8>{ let mut w=Writer::with_id(ids::CHUNK_RADIUS_UPDATED); w.varint(radius); w.into_vec() }
pub fn set_commands_enabled(enabled:bool)->Vec<u8>{ let mut w=Writer::with_id(ids::SET_COMMANDS_ENABLED); w.bool(enabled); w.into_vec() }
pub fn set_entity_data(entity_runtime_id:u64, metadata:&Metadata)->Vec<u8>{ let mut w=Writer::with_id(ids::SET_ENTITY_DATA); w.uvarlong(entity_runtime_id); types::write_metadata(&mut w, metadata); w.into_vec() }
pub fn set_health(health:i32)->Vec<u8>{ let mut w=Writer::with_id(ids::SET_HEALTH); w.varint(health); w.into_vec() }
pub fn set_player_game_type(gamemode:i32)->Vec<u8>{ let mut w=Writer::with_id(ids::SET_PLAYER_GAME_TYPE); w.varint(gamemode); w.into_vec() }
pub fn update_attributes(entity_runtime_id:u64)->Vec<u8>{
    const ATTRS: [(&str,f32,f32,f32,f32);8] = [
        ("minecraft:absorption",0.0,3.4e38,0.0,0.0),
        ("minecraft:player.saturation",0.0,20.0,20.0,20.0),
        ("minecraft:player.exhaustion",0.0,5.0,0.0,0.0),
        ("minecraft:knockback_resistance",0.0,1.0,0.0,0.0),
        ("minecraft:player.hunger",0.0,20.0,20.0,20.0),
        ("minecraft:player.level",0.0,24791.0,0.0,0.0),
        ("minecraft:player.experience",0.0,1.0,0.0,0.0),
        ("minecraft:health",0.0,20.0,20.0,20.0),
    ];
    let mut w=Writer::with_id(ids::UPDATE_ATTRIBUTES);
    w.uvarlong(entity_runtime_id);
    w.uvarint(ATTRS.len() as u32);
    for (name,min,max,def,val) in ATTRS { w.le_f32(min); w.le_f32(max); w.le_f32(val); w.le_f32(def); w.string(name); }
    w.into_vec()
}
pub fn container_set_content(window_id:u8, entity_id:i64, slots:&[Item], hotbar:&[i32])->Vec<u8>{
    let mut w=Writer::with_id(ids::CONTAINER_SET_CONTENT);
    // LiteCore 1.1.5 ContainerSetContentPacket layout.
    w.uvarint(window_id as u32);
    w.varint(entity_id as i32); // targetEid (putEntityId = putVarInt)
    w.uvarint(slots.len() as u32);
    for s in slots { s.write(&mut w); }
    if window_id == 0 {
        w.uvarint(hotbar.len() as u32);
        for &h in hotbar { w.varint(h); }
    } else {
        w.uvarint(0);
    }
    w.into_vec()
}
pub fn container_set_slot(window_id:u8, slot:i32, hotbar_slot:i32, item:&Item, selected_slot:i32)->Vec<u8>{
    let mut w=Writer::with_id(ids::CONTAINER_SET_SLOT);
    w.u8(window_id); w.varint(slot); w.varint(hotbar_slot); item.write(&mut w); w.varint(selected_slot);
    w.into_vec()
}
pub fn container_open(window_id:u8, window_type:u8, x:i32,y:i32,z:i32, entity_unique_id:i64)->Vec<u8>{
    let mut w=Writer::with_id(ids::CONTAINER_OPEN);
    w.u8(window_id); w.u8(window_type); w.block_pos(x,y,z); w.varlong(entity_unique_id);
    w.into_vec()
}
pub fn container_close(window_id:u8)->Vec<u8>{ let mut w=Writer::with_id(ids::CONTAINER_CLOSE); w.u8(window_id); w.into_vec() }
pub fn crafting_data()->Vec<u8>{
    let mut w=Writer::with_id(ids::CRAFTING_DATA);
    w.uvarint(0); // recipe count
    w.bool(false); // cleanRecipes (match LiteCore 1.1.5 default)
    w.into_vec()
}
pub fn remove_entity(entity_unique_id:i64)->Vec<u8>{ let mut w=Writer::with_id(ids::REMOVE_ENTITY); w.varlong(entity_unique_id); w.into_vec() }
pub fn update_block(x:i32,y:i32,z:i32, block_runtime_id:u32, flags_and_layer:u8, flags2:u8)->Vec<u8>{
    // preserve old call shape used in codebase: (x,y,z, block_id_or_runtime,data, flags)
    let mut w=Writer::with_id(ids::UPDATE_BLOCK);
    w.block_pos(x,y,z); w.uvarint(block_runtime_id); w.u8((flags2 & 0x0f) | ((flags_and_layer & 0x0f) << 4));
    w.into_vec()
}
pub fn block_entity_data(x:i32,y:i32,z:i32,named_tag:&[u8])->Vec<u8>{ let mut w=Writer::with_id(ids::BLOCK_ENTITY_DATA); w.block_pos(x,y,z); w.bytes(named_tag); w.into_vec() }
pub fn animate(action:i32, entity_runtime_id:u64)->Vec<u8>{ animate_with_float(action, entity_runtime_id, None) }
pub fn animate_with_float(action:i32, entity_runtime_id:u64, float:Option<f32>)->Vec<u8>{
    let mut w=Writer::with_id(ids::ANIMATE);
    w.varint(action); w.uvarlong(entity_runtime_id);
    if action & 0x80 != 0 { w.le_f32(float.unwrap_or(0.0)); }
    w.into_vec()
}
pub fn mob_equipment(entity_runtime_id:u64, item:&Item, inventory_slot:u8, hotbar_slot:u8, window_id:u8)->Vec<u8>{
    let mut w=Writer::with_id(ids::MOB_EQUIPMENT);
    w.uvarlong(entity_runtime_id); item.write(&mut w); w.u8(inventory_slot); w.u8(hotbar_slot); w.u8(window_id);
    w.into_vec()
}
pub fn mob_armor_equipment(entity_runtime_id:u64, armor:&[Item;4])->Vec<u8>{
    let mut w=Writer::with_id(ids::MOB_ARMOR_EQUIPMENT);
    w.uvarlong(entity_runtime_id);
    for item in armor { item.write(&mut w); }
    w.into_vec()
}
pub fn respawn(x:f32,y:f32,z:f32)->Vec<u8>{ let mut w=Writer::with_id(ids::RESPAWN); w.vec3f(x,y,z); w.into_vec() }
pub fn set_title(type_:i32, text:&str, fade_in:i32, stay:i32, fade_out:i32)->Vec<u8>{
    let mut w=Writer::with_id(ids::SET_TITLE); w.varint(type_); w.string(text); w.varint(fade_in); w.varint(stay); w.varint(fade_out); w.into_vec()
}
pub fn play_sound(name:&str, x:i32, y:i32, z:i32, volume:f32, pitch:f32)->Vec<u8>{
    let mut w=Writer::with_id(ids::PLAY_SOUND); w.string(name); w.block_pos(x,y,z); w.le_f32(volume); w.le_f32(pitch); w.into_vec()
}
pub fn stop_sound(name:&str, stop_all:bool)->Vec<u8>{ let mut w=Writer::with_id(ids::STOP_SOUND); w.string(name); w.bool(stop_all); w.into_vec() }
pub fn transfer(address:&str, port:u16)->Vec<u8>{ let mut w=Writer::with_id(ids::TRANSFER); w.string(address); w.le_u16(port); w.into_vec() }
pub fn show_credits(entity_runtime_id:u64, status:i32)->Vec<u8>{ let mut w=Writer::with_id(ids::SHOW_CREDITS); w.uvarlong(entity_runtime_id); w.varint(status); w.into_vec() }
pub fn camera(entity_runtime_id:i32)->Vec<u8>{ let mut w=Writer::with_id(ids::CAMERA); w.varint(entity_runtime_id as i64 as i32); w.varint(entity_runtime_id); w.into_vec() } // best-effort
pub fn set_entity_motion(entity_runtime_id:u64, x:f32,y:f32,z:f32)->Vec<u8>{ let mut w=Writer::with_id(ids::SET_ENTITY_MOTION); w.uvarlong(entity_runtime_id); w.vec3f(x,y,z); w.into_vec() }
pub fn move_entity(entity_runtime_id:u64, x:f32,y:f32,z:f32, pitch:u8, yaw:u8, head_yaw:u8, on_ground:bool, teleported:bool)->Vec<u8>{
    let mut w=Writer::with_id(ids::MOVE_ENTITY); w.uvarlong(entity_runtime_id);
    w.vec3f(x,y,z);
    w.u8(pitch); w.u8(head_yaw); w.u8(yaw);
    w.bool(on_ground); w.bool(teleported);
    w.into_vec()
}
pub fn add_item_entity(entity_unique_id:i64, entity_runtime_id:u64, item:&Item, x:f32,y:f32,z:f32, vx:f32,vy:f32,vz:f32)->Vec<u8>{
    let mut w=Writer::with_id(ids::ADD_ITEM_ENTITY);
    w.varlong(entity_unique_id); w.uvarlong(entity_runtime_id);
    item.write(&mut w);
    w.vec3f(x,y,z); w.vec3f(vx,vy,vz);
    // 1.1.5 AddItemEntity has no metadata tail (LiteCore reference)
    w.into_vec()
}
pub fn take_item_entity(target_runtime_id:u64, item_runtime_id:u64)->Vec<u8>{ let mut w=Writer::with_id(ids::TAKE_ITEM_ENTITY); w.uvarlong(target_runtime_id); w.uvarlong(item_runtime_id); w.into_vec() }
pub fn entity_event(entity_runtime_id:u64, event:u8, data:i32)->Vec<u8>{ let mut w=Writer::with_id(ids::ENTITY_EVENT); w.uvarlong(entity_runtime_id); w.u8(event); w.varint(data); w.into_vec() }
pub fn level_event(event_id:i32,x:f32,y:f32,z:f32,data:i32)->Vec<u8>{ let mut w=Writer::with_id(ids::LEVEL_EVENT); w.varint(event_id); w.vec3f(x,y,z); w.varint(data); w.into_vec() }
pub fn level_sound_event(sound:u8, x:f32,y:f32,z:f32, extra_data:i32, pitch:i32, unknown_bool:bool, disable_relative_volume:bool)->Vec<u8>{
    let mut w=Writer::with_id(ids::LEVEL_SOUND_EVENT);
    w.u8(sound); w.vec3f(x,y,z); w.varint(extra_data); w.varint(pitch); w.bool(unknown_bool); w.bool(disable_relative_volume); w.into_vec()
}
pub fn destroy_block_particle(x:f32,y:f32,z:f32, block_id:u8, block_meta:u8)->Vec<u8>{
    level_event(crate::particles::EVENT_PARTICLE_DESTROY, x,y,z, block_id as i32 | ((block_meta as i32) << 8))
}

#[derive(Debug,Clone)] pub struct ResourcePackResponse { pub status:u8, pub pack_ids:Vec<String> }
pub fn parse_resource_pack_response(payload:&[u8])->Result<ResourcePackResponse>{
    let mut r=Reader::new(payload); let status=r.u8()?; let count=r.le_u16()? as usize; let mut pack_ids=Vec::with_capacity(count);
    for _ in 0..count { pack_ids.push(r.string()?); } Ok(ResourcePackResponse{status,pack_ids})
}
pub fn parse_request_chunk_radius(payload:&[u8])->Result<i32>{ let mut r=Reader::new(payload); r.varint() }
pub fn parse_simple_event(payload:&[u8])->Result<u16>{ let mut r=Reader::new(payload); r.le_u16() }
#[derive(Debug,Clone,Copy)] pub struct EventInput { pub player_runtime_id:u64, pub event_type:i32, pub event_data:i32 }
pub fn parse_event(payload:&[u8])->Result<EventInput>{ let mut r=Reader::new(payload); Ok(EventInput{player_runtime_id:r.uvarlong()?, event_type:r.varint()?, event_data:r.varint()?}) }
#[derive(Debug,Clone,Copy,Default)] pub struct AdventureSettingsInput { pub flags:u32, pub permission:u32 }
impl AdventureSettingsInput {
    pub fn world_immutable(&self) -> bool { (self.flags & 0x01) != 0 }
    pub fn no_pvp(&self) -> bool { (self.flags & 0x02) != 0 }
    pub fn no_pvm(&self) -> bool { (self.flags & 0x04) != 0 } // alias/legacy
    pub fn no_mvp(&self) -> bool { (self.flags & 0x08) != 0 }
    pub fn auto_jump(&self) -> bool { (self.flags & 0x20) != 0 }
    pub fn allow_flight(&self) -> bool { (self.flags & 0x40) != 0 }
    pub fn no_clip(&self) -> bool { (self.flags & 0x80) != 0 }
    pub fn world_builder(&self) -> bool { (self.flags & 0x100) != 0 }
    pub fn flying(&self) -> bool { (self.flags & 0x200) != 0 }
    pub fn is_flying(&self) -> bool { self.flying() }
    pub fn muted(&self) -> bool { (self.flags & 0x400) != 0 }
}
pub fn parse_adventure_settings(payload:&[u8])->Result<AdventureSettingsInput>{
    // Protocol 113 uses varuints; be tolerant to short payloads.
    // First try varuint on a fresh reader; on fallback, try u32-LE on a fresh reader
    // (don't reuse a partially-consumed reader from a failed uvarint attempt).
    let mut r = Reader::new(payload);
    if let Ok(flags) = r.uvarint() {
        let permission = r.uvarint().unwrap_or(0);
        return Ok(AdventureSettingsInput{flags,permission});
    }
    let mut r = Reader::new(payload);
    let flags = r.le_u32()?;
    let permission = r.le_u32().unwrap_or(0);
    Ok(AdventureSettingsInput{flags,permission})
}
pub fn parse_set_player_game_type(payload:&[u8])->Result<i32>{ let mut r=Reader::new(payload); r.varint() }
#[derive(Debug,Clone,Copy)] pub struct SpawnExperienceOrbInput { pub position:(f32,f32,f32), pub amount:i32 }
pub fn parse_spawn_experience_orb(payload:&[u8])->Result<SpawnExperienceOrbInput>{ let mut r=Reader::new(payload); let position=r.vec3f()?; Ok(SpawnExperienceOrbInput{position,amount:r.varint()?}) }
#[derive(Debug,Clone,Copy)] pub struct ShowCreditsInput { pub player_eid:u64, pub status:i32 }
pub fn parse_show_credits(payload:&[u8])->Result<ShowCreditsInput>{ let mut r=Reader::new(payload); Ok(ShowCreditsInput{player_eid:r.uvarlong()?, status:r.varint()?}) }

#[derive(Debug,Clone)] pub struct TextInput { pub kind:u8, pub source:String, pub message:String, pub parameters:Vec<String> }
pub fn parse_text(payload:&[u8])->Result<TextInput>{
    let mut r=Reader::new(payload); let t=r.u8()?;
    match t {
        TEXT_RAW|TEXT_TIP|TEXT_SYSTEM => Ok(TextInput{kind:t, source:String::new(), message:r.string()?, parameters:Vec::new()}),
        TEXT_CHAT|TEXT_POPUP|TEXT_WHISPER|TEXT_ANNOUNCEMENT => Ok(TextInput{kind:t, source:r.string()?, message:r.string()?, parameters:Vec::new()}),
        TEXT_TRANSLATION => { let message=r.string()?; let n=r.uvarint()? as usize; let mut p=Vec::new(); for _ in 0..n.min(32){ p.push(r.string()?);} Ok(TextInput{kind:t, source:String::new(), message, parameters:p}) }
        _ => Ok(TextInput{kind:t, source:String::new(), message:String::new(), parameters:Vec::new()})
    }
}

#[derive(Debug,Clone)] pub struct MovePlayerInput { pub entity_runtime_id:u64, pub position:(f32,f32,f32), pub pitch:f32,pub yaw:f32,pub head_yaw:f32, pub body_yaw:f32, pub mode:u8, pub on_ground:bool, pub riding_runtime_id:u64, pub teleport_int1:i32, pub teleport_int2:i32 }
pub fn parse_move_player(payload:&[u8])->Result<MovePlayerInput>{
    let mut r=Reader::new(payload);
    let entity_runtime_id=r.uvarlong()?;
    let position=r.vec3f()?;
    let pitch=r.le_f32()?;
    let yaw=r.le_f32()?;
    let head_yaw=r.le_f32()?;
    let mode=r.u8()?;
    let on_ground=r.bool()?;
    let riding_runtime_id=r.uvarlong().unwrap_or(0);
    let (teleport_int1, teleport_int2) = if mode == 2 { (r.le_i32().unwrap_or(0), r.le_i32().unwrap_or(0)) } else { (0,0) };
    Ok(MovePlayerInput{entity_runtime_id,position,pitch,yaw,head_yaw,body_yaw:head_yaw,mode,on_ground,riding_runtime_id,teleport_int1,teleport_int2})
}

#[derive(Debug,Clone)] pub struct PlayerActionInput { pub entity_runtime_id:u64, pub action:i32, pub position:(i32,i32,i32), pub face:i32 }
pub fn parse_player_action(payload:&[u8])->Result<PlayerActionInput>{
    let mut r=Reader::new(payload);
    let entity_runtime_id=r.uvarlong()?; let action=r.varint()?; let (x,y,z)=r.block_pos()?;
    let face=r.varint().unwrap_or(0);
    Ok(PlayerActionInput{entity_runtime_id,action,position:(x,y,z),face})
}

pub fn parse_remove_block(payload:&[u8])->Result<(i32,i32,i32)>{ let mut r=Reader::new(payload); r.block_pos() }

#[derive(Debug,Clone)] pub struct UseItemInput { pub position:(i32,i32,i32), pub block_id:i32, pub face:i32, pub click:(f32,f32,f32), pub player:(f32,f32,f32), pub item:Item }
pub fn parse_use_item(payload:&[u8])->Result<UseItemInput>{
    let mut r=Reader::new(payload);
    let (x,y,z)=r.block_pos()?; let block_id=r.varint()?; let face=r.varint()?;
    let click=r.vec3f()?; let player=r.vec3f()?; let _slot=r.varint().ok();
    let item=Item::read(&mut r).unwrap_or(Item::AIR);
    Ok(UseItemInput{position:(x,y,z),block_id,face,click,player,item})
}

#[derive(Debug,Clone)] pub struct AnimateInput { pub action:i32, pub entity_runtime_id:u64, pub float:Option<f32> }
pub fn parse_animate(payload:&[u8])->Result<AnimateInput>{ let mut r=Reader::new(payload); let action=r.varint()?; let entity_runtime_id=r.uvarlong()?; let float= if action & 0x80 != 0 { Some(r.le_f32()?) } else { None }; Ok(AnimateInput{action,entity_runtime_id,float}) }

#[derive(Debug,Clone)] pub struct ContainerCloseInput { pub window_id:u8 }
pub fn parse_container_close(payload:&[u8])->Result<ContainerCloseInput>{ let mut r=Reader::new(payload); Ok(ContainerCloseInput{window_id:r.u8()?}) }

#[derive(Debug,Clone)] pub struct ContainerSetSlotInput { pub window_id:u8, pub slot:i32, pub hotbar_slot:i32, pub item:Item, pub selected_slot:i32 }
pub fn parse_container_set_slot(payload:&[u8])->Result<ContainerSetSlotInput>{
    let mut r=Reader::new(payload);
    Ok(ContainerSetSlotInput{window_id:r.u8()?, slot:r.varint()?, hotbar_slot:r.varint()?, item:Item::read(&mut r)?, selected_slot:r.varint().unwrap_or(0)})
}

#[derive(Debug,Clone)] pub struct InteractInput { pub action:u8, pub target_runtime_id:u64, pub x:f32, pub y:f32, pub z:f32 }
pub fn parse_interact(payload:&[u8])->Result<InteractInput>{
    let mut r=Reader::new(payload); let action=r.u8()?; let target_runtime_id=r.uvarlong()?;
    let (x,y,z)= if action==3 { r.vec3f()? } else { (0.0,0.0,0.0) };
    Ok(InteractInput{action,target_runtime_id,x,y,z})
}

#[derive(Debug,Clone)] pub struct RespawnInput { pub x:f32,pub y:f32,pub z:f32 }
pub fn parse_respawn(payload:&[u8])->Result<RespawnInput>{ let mut r=Reader::new(payload); let (x,y,z)=r.vec3f()?; Ok(RespawnInput{x,y,z}) }

#[derive(Debug,Clone)] pub struct DropItemInput { pub type_:u8, pub item:Item }
pub fn parse_drop_item(payload:&[u8])->Result<DropItemInput>{ let mut r=Reader::new(payload); let type_=r.u8()?; let item=Item::read(&mut r)?; Ok(DropItemInput{type_,item}) }

#[derive(Debug,Clone)] pub struct EntityEventInput { pub entity_runtime_id:u64, pub event:u8, pub data:i32 }
pub fn parse_entity_event(payload:&[u8])->Result<EntityEventInput>{ let mut r=Reader::new(payload); Ok(EntityEventInput{entity_runtime_id:r.uvarlong()?, event:r.u8()?, data:r.varint().unwrap_or(0)}) }

#[derive(Debug,Clone)] pub struct MobEquipmentInput { pub entity_runtime_id:u64, pub item:Item, pub inventory_slot:u8, pub hotbar_slot:u8, pub window_id:u8 }
pub fn parse_mob_equipment(payload:&[u8])->Result<MobEquipmentInput>{ let mut r=Reader::new(payload); Ok(MobEquipmentInput{entity_runtime_id:r.uvarlong()?, item:Item::read(&mut r)?, inventory_slot:r.u8()?, hotbar_slot:r.u8()?, window_id:r.u8()?}) }

#[derive(Debug,Clone)] pub struct MobArmorEquipmentInput { pub entity_runtime_id:u64, pub slots:[Item;4] }
pub fn parse_mob_armor_equipment(payload:&[u8])->Result<MobArmorEquipmentInput>{ let mut r=Reader::new(payload); let entity_runtime_id=r.uvarlong()?; Ok(MobArmorEquipmentInput{entity_runtime_id, slots:[Item::read(&mut r)?,Item::read(&mut r)?,Item::read(&mut r)?,Item::read(&mut r)?]}) }

#[derive(Debug,Clone,Default)] pub struct CommandOriginData { pub origin_type:String, pub uuid:[u8;16], pub request_id:String, pub player_actor_unique_id:i64 }
#[derive(Debug,Clone,Default)] pub struct CommandStepInput { pub command:String, pub overload:String, pub uvar1:u32, pub current_step:u32, pub done:bool, pub client_id:u64, pub input_json:String, pub output_json:String, pub origin:CommandOriginData }
pub fn parse_command_step_lenient(payload:&[u8])->Result<CommandStepInput>{
    let mut r=Reader::new(payload);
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
        if r.remaining() >= 16 { origin.uuid = r.uuid_wire().unwrap_or([0u8;16]); }
        origin.request_id = r.string().unwrap_or_default();
        origin.player_actor_unique_id = r.varlong().unwrap_or(0);
    }
    Ok(CommandStepInput{command,overload,uvar1,current_step,done,client_id,input_json,output_json,origin})
}

#[derive(Debug,Clone)] pub struct CommandBlockUpdateInput { pub is_block:bool, pub position:Option<(i32,i32,i32)>, pub mode:Option<u32>, pub redstone_mode:Option<bool>, pub conditional:Option<bool>, pub minecart_runtime_id:Option<u64>, pub command:String, pub last_output:String, pub name:String, pub track_output:bool }
pub fn parse_command_block_update(payload:&[u8])->Result<CommandBlockUpdateInput>{
    let mut r=Reader::new(payload);
    let is_block=r.bool()?; let (mut x,mut y,mut z)=(0,0,0); let mut command_block_mode=0; let mut is_redstone_mode=false; let mut is_conditional=false; let mut minecart_eid=0;
    if is_block { let p=r.block_pos()?; x=p.0;y=p.1;z=p.2; command_block_mode=r.uvarint()?; is_redstone_mode=r.bool()?; is_conditional=r.bool()?; } else { minecart_eid=r.uvarlong()?; }
    let command=r.string()?; let last_output=r.string()?; let name=r.string()?; let track_output=r.bool().unwrap_or(false);
    Ok(CommandBlockUpdateInput{is_block,position:Some((x,y,z)),mode:Some(command_block_mode),redstone_mode:Some(is_redstone_mode),conditional:Some(is_conditional),minecart_runtime_id:Some(minecart_eid),command,last_output,name,track_output})
}

pub const BOSS_EVENT_SHOW: u32 = 0;
pub const BOSS_EVENT_REGISTER_PLAYER: u32 = 1;
pub const BOSS_EVENT_HIDE: u32 = 2;
pub const BOSS_EVENT_UNREGISTER_PLAYER: u32 = 3;
pub const BOSS_EVENT_HEALTH_PERCENT: u32 = 4;
pub const BOSS_EVENT_TITLE: u32 = 5;
pub const BOSS_EVENT_TEXTURE: u32 = 7;

#[derive(Debug,Clone)]
pub struct BossEventInput { pub boss_eid:i64, pub event_type:u32, pub player_eid:Option<i64>, pub health_percent:Option<f32>, pub title:Option<String>, pub unknown_short:Option<u16>, pub color:Option<u32>, pub overlay:Option<u32> }
pub fn parse_boss_event(payload:&[u8])->Result<BossEventInput>{
    let mut r=Reader::new(payload);
    let boss_eid=r.varlong()?; let event_type=r.uvarint()?;
    let mut out = BossEventInput{boss_eid,event_type,player_eid:None,health_percent:None,title:None,unknown_short:None,color:None,overlay:None};
    match event_type {
        BOSS_EVENT_REGISTER_PLAYER|BOSS_EVENT_UNREGISTER_PLAYER => { out.player_eid = Some(r.varlong()?); }
        BOSS_EVENT_SHOW => { out.title = Some(r.string()?); out.health_percent = Some(r.le_f32()?); out.unknown_short = Some(r.le_u16()?); out.color = Some(r.uvarint()?); out.overlay = Some(r.uvarint()?); out.player_eid = Some(r.varlong()?); }
        BOSS_EVENT_HEALTH_PERCENT => { out.health_percent = Some(r.le_f32()?); }
        BOSS_EVENT_TITLE => { out.title = Some(r.string()?); }
        BOSS_EVENT_TEXTURE => { out.color = Some(r.uvarint()?); out.overlay = Some(r.uvarint()?); }
        _ => {}
    }
    Ok(out)
}

#[derive(Debug,Clone)]
pub struct LevelSoundEventInput { pub sound:u8, pub x:f32,pub y:f32,pub z:f32, pub extra_data:i32, pub pitch:i32, pub unknown_bool:bool, pub disable_relative_volume:bool }
pub fn parse_level_sound_event(payload:&[u8])->Result<LevelSoundEventInput>{
    let mut r=Reader::new(payload);
    Ok(LevelSoundEventInput{sound:r.u8()?, x:r.le_f32()?, y:r.le_f32()?, z:r.le_f32()?, extra_data:r.varint()?, pitch:r.varint()?, unknown_bool:r.bool()?, disable_relative_volume:r.bool()?})
}

#[derive(Debug,Clone,Copy)] pub struct RiderJumpInput { pub unknown:i32 }
pub fn parse_rider_jump(payload:&[u8])->Result<RiderJumpInput>{ let mut r=Reader::new(payload); Ok(RiderJumpInput{unknown:r.varint()?}) }

#[derive(Debug,Clone,Copy)] pub struct BlockPickRequestInput { pub position:(i32,i32,i32), pub hotbar_slot:u8 }
pub fn parse_block_pick_request(payload:&[u8])->Result<BlockPickRequestInput>{ let mut r=Reader::new(payload); let position=r.block_pos()?; let _add_user_data=r.bool().unwrap_or(false); let hotbar_slot=r.u8().unwrap_or(0); Ok(BlockPickRequestInput{position,hotbar_slot}) }

#[derive(Debug,Clone,Copy)] pub struct EntityFallInput { pub entity_runtime_id:u64, pub fall_distance:f32, pub unknown:bool }
pub fn parse_entity_fall(payload:&[u8])->Result<EntityFallInput>{ let mut r=Reader::new(payload); Ok(EntityFallInput{entity_runtime_id:r.uvarlong()?, fall_distance:r.le_f32()?, unknown:r.bool().unwrap_or(false)}) }

#[derive(Debug,Clone,Copy)] pub struct PlayerInputInput { pub motion_x:f32, pub motion_y:f32, pub jumping:bool, pub sneaking:bool }
pub fn parse_player_input(payload:&[u8])->Result<PlayerInputInput>{ let mut r=Reader::new(payload); Ok(PlayerInputInput{motion_x:r.le_f32()?, motion_y:r.le_f32()?, jumping:r.bool()?, sneaking:r.bool()?}) }

#[derive(Debug,Clone,Copy)] pub struct MapInfoRequestInput { pub map_id:i64 }
pub fn parse_map_info_request(payload:&[u8])->Result<MapInfoRequestInput>{ let mut r=Reader::new(payload); Ok(MapInfoRequestInput{map_id:r.varlong()?}) }

pub fn clientbound_map_item_data(map_id:i32, _decorations:&[u8])->Vec<u8>{
    let mut w=Writer::with_id(ids::CLIENTBOUND_MAP_ITEM_DATA);
    w.varlong(map_id as i64);
    w.uvarint(0); // type flags
    w.u8(0); w.varint(0); w.varint(0); // dimension, scale
    w.into_vec()
}

#[derive(Debug,Clone,Copy)] pub struct ItemFrameDropItemInput { pub position:(i32,i32,i32) }
pub fn parse_item_frame_drop_item(payload:&[u8])->Result<ItemFrameDropItemInput>{ let mut r=Reader::new(payload); Ok(ItemFrameDropItemInput{position:r.block_pos()?}) }

#[derive(Debug,Clone)] pub struct ResourcePackChunkRequestInput { pub pack_id:String, pub chunk_index:i32 }
pub fn parse_resource_pack_chunk_request(payload:&[u8])->Result<ResourcePackChunkRequestInput>{ let mut r=Reader::new(payload); Ok(ResourcePackChunkRequestInput{pack_id:r.string()?, chunk_index:r.le_i32()?}) }
pub fn resource_pack_chunk_data(pack_id:&str, chunk_index:i32, progress:i64, data:&[u8])->Vec<u8>{
    let mut w=Writer::with_id(ids::RESOURCE_PACK_CHUNK_DATA);
    w.string(pack_id); w.le_i32(chunk_index); w.le_i64(progress); w.blob(data); w.into_vec()
}

#[derive(Debug,Clone)] pub struct CraftingEventInput { pub window_id:u8, pub recipe_type:i32, pub recipe_id:i32, pub uuid:[u8;16], pub input:Vec<Item>, pub output:Vec<Item> }
pub fn parse_crafting_event(payload:&[u8])->Result<CraftingEventInput>{
    let mut r=Reader::new(payload);
    let window_id=r.u8()?; let recipe_type=r.varint()?;
    // MCPE 1.1.5 CraftingEvent id is a UUID (16 bytes)
    let uuid=r.uuid_wire()?;
    let input_count=r.uvarint()? as usize; let mut input=Vec::new(); for _ in 0..input_count.min(128){ input.push(Item::read(&mut r)?); }
    let output_count=r.uvarint()? as usize; let mut output=Vec::new(); for _ in 0..output_count.min(128){ output.push(Item::read(&mut r)?); }
    Ok(CraftingEventInput{window_id,recipe_type,recipe_id:0,uuid,input,output})
}

#[derive(Debug,Clone)] pub struct PurchaseReceiptInput { pub receipts:Vec<String> }
pub fn parse_purchase_receipt(payload:&[u8])->Result<PurchaseReceiptInput>{ let mut r=Reader::new(payload); let n=r.uvarint()? as usize; let mut entries=Vec::new(); for _ in 0..n.min(32){ entries.push(r.string()?);} Ok(PurchaseReceiptInput{receipts:entries}) }

#[derive(Debug,Clone)] pub struct InventoryActionInput { pub action_id:u32, pub item:Item, pub enchantment_id:i32, pub enchantment_level:i32 }
pub fn parse_inventory_action(payload:&[u8])->Result<InventoryActionInput>{ let mut r=Reader::new(payload); Ok(InventoryActionInput{action_id:r.uvarint()?, item:Item::read(&mut r)?, enchantment_id:r.varint().unwrap_or(0), enchantment_level:r.varint().unwrap_or(0)}) }

#[derive(Debug,Clone)] pub struct BlockEntityDataInput { pub position:(i32,i32,i32), pub named_tag:Vec<u8> }
pub fn parse_block_entity_data(payload:&[u8])->Result<BlockEntityDataInput>{ let mut r=Reader::new(payload); let position=r.block_pos()?; let named_tag=r.take(r.remaining())?.to_vec(); Ok(BlockEntityDataInput{position,named_tag}) }

pub fn particle(particle: crate::particles::Particle, x:f32,y:f32,z:f32)->Vec<u8>{ level_event(particle.event_id(), x,y,z, particle.data()) }

#[derive(Debug,Clone)]
pub struct CommandParamDef { pub name:String, pub param_type:String, pub optional:bool }
#[derive(Debug,Clone)]
pub struct CommandDef { pub name:String, pub description:String, pub aliases:Vec<String>, pub permission:String, pub params:Vec<CommandParamDef> }
pub fn available_commands(commands:&[CommandDef])->Vec<u8>{
    let mut w=Writer::with_id(ids::AVAILABLE_COMMANDS);
    w.uvarint(commands.len() as u32);
    for c in commands { w.string(&c.name); w.string(&c.description); w.u8(0); w.string(&c.permission); w.varint(-1); w.uvarint(c.aliases.len() as u32); for a in &c.aliases { w.string(a); } w.uvarint(1); w.uvarint(c.params.len() as u32); for p in &c.params { w.string(&p.name); w.le_i32(0); w.bool(p.optional); } }
    w.uvarint(0); // enum values
    w.uvarint(0); // postfixes
    w.uvarint(0); // enum data
    w.into_vec()
}
