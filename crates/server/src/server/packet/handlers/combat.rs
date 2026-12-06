use protocol::{packets, types::{Item, PLAYER_EYE_HEIGHT}};
use std::net::SocketAddr;

use crate::server::player::{MAX_HEALTH, VOID_DAMAGE_Y};
use crate::server::Server;

const LAVA_BLOCK_ID: u8 = 10;
const FLOWING_LAVA_BLOCK_ID: u8 = 11;
const ENVIRONMENTAL_DAMAGE_INTERVAL_TICKS: u32 = 10;
const ENVIRONMENTAL_DAMAGE_AMOUNT: i32 = 4;
const DAMAGE_ANIMATION_EVENT: u8 = 2;
const DEATH_ANIMATION_EVENT: u8 = 3;
const RESPAWN_EVENT: u8 = 18;
const DEATH_DROP_SPREAD_STEPS: usize = 5;
const DEATH_DROP_SPREAD_STEP: f32 = 0.05;
const DEATH_DROP_SPREAD_CENTER: f32 = 0.1;
const DEATH_DROP_HORIZONTAL_VELOCITY_FACTOR: f32 = 0.4;
const DEATH_DROP_VERTICAL_VELOCITY: f32 = 0.15;

impl Server {
    pub(crate) fn damage_player(&mut self, addr: SocketAddr, amount: i32) -> bool {
        if amount <= 0 {
            return false;
        }
        let alive = self
            .players
            .get(&addr)
            .map(|p| p.can_take_damage())
            .unwrap_or(false);
        if !alive {
            return false;
        }

        let (health, died, runtime_id, x, y, z, drops, content) = {
            let Some(p) = self.players.get_mut(&addr) else {
                return false;
            };
            let health = (p.health - amount).max(0);
            p.health = health;
            let died = health == 0;
            if died {
                p.dead = true;
                p.last_break_tick = None;
                p.fall_distance = 0.0;
                p.void_damage_ticks = 0;
                p.lava_damage_ticks = 0;
            }
            let mut drops = Vec::new();
            let content = if died {
                for slot in p.inventory.iter_mut() {
                    if !slot.is_air() {
                        drops.push(slot.clone());
                        *slot = Item::AIR;
                    }
                }
                Some(packets::container_set_content(
                    0,
                    p.entity_id,
                    &p.inventory,
                    &p.hotbar,
                ))
            } else {
                None
            };
            (
                health,
                died,
                p.runtime_id,
                p.x,
                p.eye_y(),
                p.z,
                drops,
                content,
            )
        };

        if died {
            let event = packets::entity_event(runtime_id, DEATH_ANIMATION_EVENT, 0);
            self.send_mcpe(addr, &[packets::set_health(0), event.clone()]);
            self.broadcast(&[event], Some(addr));
        } else {
            self.send_mcpe(
                addr,
                &[
                    packets::set_health(health),
                    packets::entity_event(runtime_id, DAMAGE_ANIMATION_EVENT, 0),
                ],
            );
        }
        if let Some(content) = content {
            self.send_mcpe_one(addr, content);
        }
        if died {
            // Spread drops a little so they do not all merge into one pile.
            for (i, item) in drops.into_iter().enumerate() {
                let offset = (i % DEATH_DROP_SPREAD_STEPS) as f32 * DEATH_DROP_SPREAD_STEP
                    - DEATH_DROP_SPREAD_CENTER;
                self.spawn_item_entity(
                    item,
                    x + offset,
                    y,
                    z + offset,
                    offset * DEATH_DROP_HORIZONTAL_VELOCITY_FACTOR,
                    DEATH_DROP_VERTICAL_VELOCITY,
                    offset * DEATH_DROP_HORIZONTAL_VELOCITY_FACTOR,
                );
            }
            // Protocol 113 has no respawn-state field: sending Respawn with the
            // spawn position puts the client into the death/"searching for
            // spawn" state. The actual respawn is then driven by the client's
            // PlayerActionPacket (ACTION_RESPAWN / same-dimension spawn).
            let (sx, sy, sz) = self.world.spawn_point();
            let respawn = packets::respawn(sx, sy + PLAYER_EYE_HEIGHT, sz);
            self.send_mcpe_one(addr, respawn);
        }
        true
    }

    /// Environmental damage: void and lava, checked at 20 Hz with a 0.5 s
    /// cadence per source (4 damage = 2 hearts every 10 ticks).

    pub(crate) fn tick_player_damage(&mut self) {
        let _prof = crate::profiler::scope("server.tick_player_damage");
        let world = &self.world;
        let checks: Vec<(SocketAddr, bool, bool)> = self
            .players
            .iter()
            .filter(|(_, p)| p.can_take_damage())
            .map(|(addr, p)| {
                let id = world
                    .peek_block(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32)
                    .0;
                (
                    *addr,
                    p.y < VOID_DAMAGE_Y,
                    id == LAVA_BLOCK_ID || id == FLOWING_LAVA_BLOCK_ID,
                )
            })
            .collect();

        let mut hits: Vec<(SocketAddr, i32)> = Vec::new();
        for (addr, void, lava) in checks {
            let Some(p) = self.players.get_mut(&addr) else {
                continue;
            };
            if void {
                p.void_damage_ticks += 1;
                if p.void_damage_ticks >= ENVIRONMENTAL_DAMAGE_INTERVAL_TICKS {
                    p.void_damage_ticks = 0;
                    hits.push((addr, ENVIRONMENTAL_DAMAGE_AMOUNT));
                }
            } else {
                p.void_damage_ticks = 0;
            }
            if lava {
                p.lava_damage_ticks += 1;
                if p.lava_damage_ticks >= ENVIRONMENTAL_DAMAGE_INTERVAL_TICKS {
                    p.lava_damage_ticks = 0;
                    hits.push((addr, ENVIRONMENTAL_DAMAGE_AMOUNT));
                }
            } else {
                p.lava_damage_ticks = 0;
            }
        }
        for (addr, amount) in hits {
            self.damage_player(addr, amount);
        }
    }

    pub(crate) fn respawn_player(&mut self, addr: SocketAddr) {
        // Client respawn is only meaningful after a server-confirmed death;
        // otherwise it could be used as a free teleport-to-spawn.
        let dead = self.players.get(&addr).map(|p| p.dead).unwrap_or(false);
        if !dead {
            return;
        }
        let (sx, sy, sz) = self.world.spawn_point();
        let (yaw, pitch) = self
            .players
            .get(&addr)
            .map(|p| (p.yaw, p.pitch))
            .unwrap_or((0.0, 0.0));
        self.teleport_player(addr, sx, sy, sz, yaw, pitch);
        let Some((runtime_id, had_pending_transaction)) = self.players.get_mut(&addr).map(|p| {
            p.reset_combat_state();
            (p.runtime_id, p.reset_inventory_transaction())
        }) else {
            return;
        };
        // RESPAWN event restores the client death screen/state; SetHealth
        // updates the HUD in the same batch.
        self.send_mcpe(
            addr,
            &[
                packets::set_health(MAX_HEALTH),
                packets::entity_event(runtime_id, RESPAWN_EVENT, 0),
            ],
        );
        if had_pending_transaction {
            if let Some(p) = self.players.get(&addr) {
                let sync = packets::container_set_content(0, p.entity_id, &p.inventory, &p.hotbar);
                self.send_mcpe_one(addr, sync);
            }
        }
    }

    pub(super) fn handle_respawn(&mut self, addr: SocketAddr, body: &[u8]) -> Result<(), String> {
        let i = packets::parse_respawn(body).map_err(|e| e.to_string())?;
        // The server chooses the actual respawn point; client coordinates are
        // only accepted as a sanity check before the authoritative teleport.
        if !i.x.is_finite() || !i.y.is_finite() || !i.z.is_finite() {
            return Ok(());
        }
        self.respawn_player(addr);
        Ok(())
    }
}
