use protocol::{packets, types::Item};
use std::net::SocketAddr;

use crate::server::Server;

const ACTION_SWING_ARM: i32 = 1;
const ACTION_STOP_SLEEP: i32 = 3;
const ACTION_CRITICAL_HIT: i32 = 4;
const ANIMATE_FLOAT_FLAG: i32 = 0x80;

const INTERACT_RIGHT_CLICK: u8 = 1;
const INTERACT_LEFT_CLICK: u8 = 2;
const INTERACT_LEAVE_VEHICLE: u8 = 3;
const INTERACT_MOUSEOVER: u8 = 4;
const INTERACT_OPEN_INVENTORY: u8 = 6;
const MAX_INTERACT_DISTANCE_SQ: f32 = 8.0 * 8.0;

/// Vanilla-ish melee damage for the held item. Armour/enchantments are not
/// modelled yet, so this only applies the base weapon tier.
fn melee_damage(item: &Item) -> i32 {
    const DIAMOND_SWORD: i32 = 276;
    const IRON_SWORD: i32 = 267;
    const STONE_SWORD: i32 = 272;
    const WOODEN_SWORD: i32 = 268;
    const GOLDEN_SWORD: i32 = 283;
    const DIAMOND_AXE: i32 = 279;
    const IRON_AXE: i32 = 258;
    const STONE_AXE: i32 = 275;
    const WOODEN_AXE: i32 = 271;
    const GOLDEN_AXE: i32 = 286;
    match item.id {
        DIAMOND_SWORD => 7,
        IRON_SWORD => 6,
        STONE_SWORD => 5,
        WOODEN_SWORD | GOLDEN_SWORD => 4,
        DIAMOND_AXE => 6,
        IRON_AXE => 5,
        STONE_AXE => 4,
        WOODEN_AXE | GOLDEN_AXE => 3,
        _ => 1,
    }
}

impl Server {
    pub(super) fn handle_animate(&mut self, addr: SocketAddr, body: &[u8]) -> Result<(), String> {
        let i = packets::parse_animate(body).map_err(|e| e.to_string())?;
        let base_action = i.action & !ANIMATE_FLOAT_FLAG;
        if !matches!(
            base_action,
            ACTION_SWING_ARM | ACTION_STOP_SLEEP | ACTION_CRITICAL_HIT
        ) {
            return Ok(());
        }
        if let Some(p) = self.players.get(&addr) {
            if p.is_spawned() && !p.dead && i.entity_runtime_id == p.runtime_id {
                let pkt = packets::animate_with_float(i.action, p.runtime_id, i.float);
                self.broadcast(&[pkt], Some(addr));
            }
        }
        Ok(())
    }

    pub(super) fn handle_level_sound_event(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_level_sound_event(body).map_err(|e| e.to_string())?;
        if let Some(p) = self.players.get(&addr) {
            if p.is_spawned() {
                let pkt = packets::level_sound_event(packets::LevelSoundEventInput {
                    sound: i.sound,
                    x: i.x,
                    y: i.y,
                    z: i.z,
                    extra_data: i.extra_data,
                    pitch: i.pitch,
                    unknown_bool: i.unknown_bool,
                    disable_relative_volume: i.disable_relative_volume,
                });
                self.broadcast(&[pkt], Some(addr));
            }
        }
        Ok(())
    }

    pub(super) fn handle_interact(&mut self, addr: SocketAddr, body: &[u8]) -> Result<(), String> {
        let i = packets::parse_interact(body).map_err(|e| e.to_string())?;
        let (
            source_eye,
            held,
            source_runtime,
            riding_runtime_id,
            target_addr,
            target_is_item,
            target_minecart,
        ) = {
            let Some(p) = self.players.get(&addr) else {
                return Ok(());
            };
            if !p.is_spawned() || p.dead {
                return Ok(());
            }
            let target_addr = self
                .players
                .iter()
                .find(|(other, q)| {
                    **other != addr && q.runtime_id == i.target_runtime_id && q.is_spawned()
                })
                .map(|(other, _)| *other);
            let target_is_item = i.target_runtime_id != 0
                && self
                    .entities
                    .items()
                    .any(|e| e.runtime_id == i.target_runtime_id);
            let target_minecart = self
                .entities
                .minecarts()
                .find(|e| e.runtime_id == i.target_runtime_id)
                .map(|e| (e.unique_id, e.x, e.y, e.z));
            (
                (p.x, p.eye_y(), p.z),
                p.held_item(),
                p.runtime_id,
                p.riding_runtime_id,
                target_addr,
                target_is_item,
                target_minecart,
            )
        };

        match i.action {
            INTERACT_RIGHT_CLICK => {
                // Right-clicking a chest minecart opens its container.
                if let Some((id, mx, my, mz)) = target_minecart {
                    let dx = mx - source_eye.0;
                    let dy = my - source_eye.1;
                    let dz = mz - source_eye.2;
                    if dx * dx + dy * dy + dz * dz > MAX_INTERACT_DISTANCE_SQ {
                        return Ok(());
                    }
                    self.open_minecart_window(addr, id);
                    return Ok(());
                }
                // No other entity interaction/trading system exists yet.
                // Validate that the client is referring to a real entity
                // instead of silently accepting arbitrary runtime ids.
                if i.target_runtime_id != 0 && target_addr.is_none() && !target_is_item {
                    return Ok(());
                }
            }
            INTERACT_MOUSEOVER => {
                if i.target_runtime_id != 0
                    && target_addr.is_none()
                    && !target_is_item
                    && target_minecart.is_none()
                {
                    return Ok(());
                }
            }
            INTERACT_LEFT_CLICK => {
                // Attacking a chest minecart destroys it and drops its loot.
                if let Some((id, mx, my, mz)) = target_minecart {
                    let dx = mx - source_eye.0;
                    let dy = my - source_eye.1;
                    let dz = mz - source_eye.2;
                    if dx * dx + dy * dy + dz * dz > MAX_INTERACT_DISTANCE_SQ {
                        return Ok(());
                    }
                    self.destroy_minecart(id);
                    return Ok(());
                }
                if i.target_runtime_id == 0
                    || i.target_runtime_id == source_runtime
                    || target_is_item
                {
                    return Ok(());
                }
                let Some(target_addr) = target_addr else {
                    return Ok(());
                };
                let target_eye = {
                    let Some(target) = self.players.get(&target_addr) else {
                        return Ok(());
                    };
                    (target.x, target.eye_y(), target.z)
                };
                let dx = target_eye.0 - source_eye.0;
                let dy = target_eye.1 - source_eye.1;
                let dz = target_eye.2 - source_eye.2;
                if dx * dx + dy * dy + dz * dz > MAX_INTERACT_DISTANCE_SQ {
                    return Ok(());
                }
                let damage = melee_damage(&held);
                let did_damage = self.damage_player(
                    target_addr,
                    damage,
                    crate::server::player::DamageCause::Attack,
                );
                if did_damage {
                    // Lightweight knockback: horizontal push away from attacker + small lift.
                    let horiz = (dx * dx + dz * dz).sqrt();
                    let (mx, mz) = if horiz > 0.0001 {
                        let scale = 0.4 / horiz;
                        (dx * scale, dz * scale)
                    } else {
                        (0.0, 0.0)
                    };
                    let motion = (mx.clamp(-4.0, 4.0), 0.4_f32, mz.clamp(-4.0, 4.0));
                    if let Some(target_runtime) =
                        self.players.get(&target_addr).map(|p| p.runtime_id)
                    {
                        let pkt = packets::set_entity_motion(
                            target_runtime,
                            motion.0,
                            motion.1,
                            motion.2,
                        );
                        self.send_mcpe_one(target_addr, pkt.clone());
                        self.broadcast(&[pkt], Some(target_addr));
                    }
                }
            }
            INTERACT_LEAVE_VEHICLE => {
                if i.target_runtime_id != 0 && i.target_runtime_id != riding_runtime_id {
                    return Ok(());
                }
                let metadata = {
                    let Some(p) = self.players.get_mut(&addr) else {
                        return Ok(());
                    };
                    p.riding_runtime_id = 0;
                    p.input_motion = (0.0, 0.0);
                    p.jumping = false;
                    p.metadata_packet()
                };
                self.broadcast(&[metadata], None);
            }
            INTERACT_OPEN_INVENTORY => {
                if i.target_runtime_id != 0 && i.target_runtime_id != source_runtime {
                    return Ok(());
                }
                let Some(p) = self.players.get(&addr) else {
                    return Ok(());
                };
                if p.is_spectator() {
                    return Ok(());
                }
                self.send_mcpe_one(
                    addr,
                    packets::container_open(
                        0,
                        0xff,
                        p.x as i32,
                        p.y as i32,
                        p.z as i32,
                        p.entity_id,
                    ),
                );
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn handle_entity_event(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        const EVENT_USE_ITEM: u8 = 9;
        let i = packets::parse_entity_event(body).map_err(|e| e.to_string())?;
        let (runtime_id, metadata) = {
            let Some(p) = self.players.get(&addr) else {
                return Ok(());
            };
            if !p.is_spawned() || p.dead {
                return Ok(());
            }
            let runtime_id = if i.entity_runtime_id == 0 {
                p.runtime_id
            } else {
                i.entity_runtime_id
            };
            let known_target = runtime_id == p.runtime_id
                || self.players.values().any(|q| q.runtime_id == runtime_id)
                || self.entities.items().any(|e| e.runtime_id == runtime_id);
            if !known_target {
                return Ok(());
            }
            let metadata =
                if runtime_id == p.runtime_id && i.event == EVENT_USE_ITEM && p.using_item {
                    let Some(p) = self.players.get_mut(&addr) else {
                        return Ok(());
                    };
                    p.using_item = false;
                    Some(p.metadata_packet())
                } else {
                    None
                };
            (runtime_id, metadata)
        };
        self.broadcast(
            &[packets::entity_event(runtime_id, i.event, i.data)],
            Some(addr),
        );
        if let Some(metadata) = metadata {
            self.broadcast(&[metadata], None);
        }
        Ok(())
    }
}
