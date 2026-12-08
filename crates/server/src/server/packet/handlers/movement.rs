use protocol::packets;
use std::net::SocketAddr;

use crate::server::Server;

const TELEPORT_MOVE_MODE: u8 = 2;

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
        // Prepare the destination chunks before moving the client, otherwise it
        // can end up stuck inside an unstreamed chunk after /tp.
        if x.is_finite() && z.is_finite() {
            let bx = x.clamp(
                -crate::world::MAX_BLOCK_COORD as f32,
                crate::world::MAX_BLOCK_COORD as f32,
            ) as i32;
            let bz = z.clamp(
                -crate::world::MAX_BLOCK_COORD as f32,
                crate::world::MAX_BLOCK_COORD as f32,
            ) as i32;
            self.world.prepare_area(bx, bz, 1);
        }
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

    /// 1.1.5 parity for entering spectator.
    ///
    /// The 1.1.5 client turns flight controls off while it believes the player
    /// is on the ground, and it has no spectator mode of its own (the server
    /// sends creative). The reference server syncs `onGround` with a teleport
    /// packet; destination chunks are prepared first so the client is never
    /// moved into an unstreamed chunk.
    pub(crate) fn sync_spectator_flight(&mut self, addr: SocketAddr) {
        let (runtime_id, x, y, z, yaw, pitch) = {
            let Some(p) = self.players.get_mut(&addr) else {
                return;
            };
            if !p.is_spawned() {
                return;
            }
            p.on_ground = false;
            (p.runtime_id, p.x, p.eye_y() + 0.1, p.z, p.yaw, p.pitch)
        };
        self.world.prepare_area(x as i32, z as i32, 1);
        let pkt: std::sync::Arc<[u8]> = packets::move_player_with_head_yaw(
            runtime_id,
            (x, y, z),
            pitch,
            yaw,
            yaw,
            TELEPORT_MOVE_MODE,
            false,
        )
        .into();
        self.send_mcpe_shared(addr, &[pkt]);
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

        let (_old_cx, _old_cz, pkt, fall_damage, metadata, mode) = {
            let Some(p) = self.players.get_mut(&addr) else {
                return Ok(());
            };
            let mode = i.mode;
            // Server-authoritative movement + fall accounting in `Player`.
            let outcome = p.apply_move_player(&i, &self.world);
            let pkt = packets::move_player_with_head_yaw(
                p.runtime_id,
                (p.x, p.eye_y(), p.z),
                p.pitch,
                p.yaw,
                p.head_yaw,
                mode,
                p.on_ground,
            );
            let metadata = if outcome.metadata_changed {
                Some(p.metadata_packet())
            } else {
                None
            };
            (
                outcome.old_chunk.0,
                outcome.old_chunk.1,
                pkt,
                outcome.fall_damage,
                metadata,
                mode,
            )
        };

        if fall_damage > 0 {
            self.damage_player(addr, fall_damage, crate::server::player::DamageCause::Fall);
        }

        if mode == crate::server::player::movement::TELEPORT_MOVE_MODE {
            tracing::debug!(
                %addr,
                cause = i.teleport_int1,
                item = i.teleport_int2,
                "teleport movement acknowledged"
            );
        }

        // Relay movement only to players whose client has the mover's chunk:
        // far players drop the packet anyway and the fan-out is O(players).
        let chunk = self
            .players
            .get(&addr)
            .map(|p| p.chunk_pos())
            .unwrap_or((0, 0));
        self.broadcast_chunk(&[pkt], chunk, Some(addr));
        if let Some(metadata) = metadata {
            self.broadcast_chunk(&[metadata], chunk, None);
        }

        // Chunk streaming is handled once by the game tick after this packet.
        Ok(())
    }
}
