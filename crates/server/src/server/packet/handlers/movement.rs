use protocol::packets;
use protocol::types;
use std::net::SocketAddr;

use crate::server::Server;

const TELEPORT_MOVE_MODE: u8 = 2;
const FALL_DAMAGE_THRESHOLD: f32 = 3.0;
const VERTICAL_MOVEMENT_EPSILON: f32 = 0.001;

impl Server {
    pub(crate) fn teleport_player(
        &mut self,
        addr: SocketAddr,
        x: f32,
        y: f32,
        z: f32,
        yaw: f32,
        pitch: f32,
    ) {
        let (pkt, respawn_pkt, spawned) = {
            let Some(p) = self.players.get_mut(&addr) else {
                return;
            };
            let max = crate::world::MAX_BLOCK_COORD as f32;
            let (x, y, z) = if x.is_finite() && y.is_finite() && z.is_finite() {
                (x.clamp(-max, max), y.clamp(-max, max), z.clamp(-max, max))
            } else {
                (p.x, p.y, p.z)
            };
            let old = p.chunk_pos();
            p.teleport(x, y, z, yaw, pitch);
            p.reset_movement_state();
            let crossed = p.chunk_pos() != old;
            if crossed {
                p.on_chunk_changed(old.0, old.1);
            }
            let pkt = packets::move_player_with_head_yaw(
                p.runtime_id,
                (p.x, p.eye_y(), p.z),
                p.pitch,
                p.yaw,
                p.head_yaw,
                TELEPORT_MOVE_MODE,
                false,
            );
            let respawn_pkt = packets::respawn(p.x, p.eye_y(), p.z);
            (pkt, respawn_pkt, p.is_spawned())
        };
        let pkt: std::sync::Arc<[u8]> = pkt.into();
        let respawn_pkt: std::sync::Arc<[u8]> = respawn_pkt.into();
        self.send_mcpe_shared(addr, &[pkt.clone(), respawn_pkt]);
        if spawned {
            self.broadcast_shared(&[pkt], Some(addr));
        }
        // Chunk streaming is handled once by the game tick after this packet.
    }

    /// Respawn at the world spawn point through the same authoritative
    /// teleport path used by `/spawn` and `/tp` (clamping + chunk reorder).
    /// Apply authoritative damage to a player. Survival/adventure only; when
    /// health reaches zero the inventory is dropped and a death event is sent.

    pub(super) fn handle_move_player(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_move_player(body).map_err(|e| e.to_string())?;

        // Reject non-finite client positions/rotations instead of poisoning
        // world state, chunk coordinates, and every player's relayed movement.
        if !i.position.0.is_finite()
            || !i.position.1.is_finite()
            || !i.position.2.is_finite()
            || !i.pitch.is_finite()
            || !i.yaw.is_finite()
            || !i.body_yaw.is_finite()
        {
            return Ok(());
        }

        let (old_cx, old_cz, pkt, fall_damage, metadata) = {
            let Some(p) = self.players.get_mut(&addr) else {
                return Ok(());
            };
            if !p.is_spawned() || i.entity_runtime_id != p.runtime_id {
                return Ok(());
            }
            // Dead players cannot move or relay positions until respawn.
            if p.dead {
                return Ok(());
            }

            let old = p.chunk_pos();
            let teleport = i.mode == TELEPORT_MOVE_MODE;
            let old_riding = p.riding_runtime_id;
            // A client may not ride itself. The riding runtime id is retained
            // for metadata and future vehicle handling.
            p.riding_runtime_id = if i.riding_runtime_id == p.runtime_id {
                0
            } else {
                i.riding_runtime_id
            };
            if teleport {
                // Teleport ACKs never contribute to fall distance.
                p.fall_distance = 0.0;
                p.jumping = false;
            }

            // Track fall distance from authoritative y deltas. Teleports and
            // creative/spectator movement bypass fall damage.
            let new_feet = i.position.1 - types::PLAYER_EYE_HEIGHT;
            let can_fall = i.mode != TELEPORT_MOVE_MODE && (p.gamemode == 0 || p.gamemode == 2);
            let mut fall_damage = 0i32;
            if can_fall {
                if i.on_ground {
                    if !p.on_ground && p.fall_distance > FALL_DAMAGE_THRESHOLD {
                        fall_damage = crate::server::player::fall_damage(p.fall_distance);
                    }
                    p.fall_distance = 0.0;
                } else if new_feet < p.y - VERTICAL_MOVEMENT_EPSILON {
                    p.fall_distance += p.y - new_feet;
                } else if new_feet > p.y + VERTICAL_MOVEMENT_EPSILON {
                    p.fall_distance = 0.0;
                }
            } else {
                p.fall_distance = 0.0;
            }

            // Finite + clamped: a hostile client can't poison world state,
            // chunk coordinates, or downstream `i32` chunk arithmetic.
            p.apply_move(
                i.position.0,
                i.position.1,
                i.position.2,
                i.pitch,
                i.yaw,
                i.body_yaw,
                i.on_ground,
            );

            let pkt = packets::move_player_with_head_yaw(
                p.runtime_id,
                (p.x, p.eye_y(), p.z),
                p.pitch,
                p.yaw,
                p.head_yaw,
                i.mode,
                p.on_ground,
            );
            let metadata = if p.riding_runtime_id != old_riding {
                Some(p.metadata_packet())
            } else {
                None
            };

            (old.0, old.1, pkt, fall_damage, metadata)
        };

        if fall_damage > 0 {
            self.damage_player(addr, fall_damage);
        }

        if i.mode == TELEPORT_MOVE_MODE {
            tracing::debug!(
                %addr,
                cause = i.teleport_int1,
                item = i.teleport_int2,
                "teleport movement acknowledged"
            );
        }

        // Relay movement to every other player. Clients simulate local movement;
        // the server keeps the same position for chunk streaming and commands.
        self.broadcast(&[pkt], Some(addr));
        if let Some(metadata) = metadata {
            self.broadcast(&[metadata], None);
        }

        if let Some(p) = self.players.get_mut(&addr) {
            let (cx, cz) = p.chunk_pos();
            if (cx, cz) != (old_cx, old_cz) {
                p.on_chunk_changed(old_cx, old_cz);
            }
        }

        // Chunk streaming is handled once by the game tick after this packet.
        Ok(())
    }
}
