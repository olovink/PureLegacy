use protocol::packets;
use std::net::SocketAddr;

use crate::math::chunk_of;
use crate::server::player::movement::PendingTeleport;
use crate::server::Server;

const TELEPORT_MOVE_MODE: u8 = 2;

/// Upper bound on how long a teleport waits for its destination chunk. After
/// this the move is sent anyway; chunk streaming keeps running in background.
const PENDING_TELEPORT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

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
        let Some(player) = self.players.get(&addr) else {
            return;
        };
        let max = crate::world::MAX_BLOCK_COORD as f32;
        let (x, y, z) = if x.is_finite() && y.is_finite() && z.is_finite() {
            (x.clamp(-max, max), y.clamp(-max, max), z.clamp(-max, max))
        } else {
            (player.x, player.y, player.z)
        };
        let bx = x as i32;
        let bz = z as i32;
        let destination = (chunk_of(bx), chunk_of(bz));

        // Prepare the destination chunks before moving the client, otherwise it
        // can end up stuck inside an unstreamed chunk after /tp.
        self.world.prepare_area(bx, bz, 1);

        let Some(p) = self.players.get_mut(&addr) else {
            return;
        };
        if !p.sent_chunks.contains(&destination) {
            // The client has no terrain at the destination yet. Order its
            // view around the target and hold the move packet until the
            // streamer has actually queued the destination chunk: `MovePlayer`
            // must never overtake chunk data.
            p.pending_teleport = Some(PendingTeleport {
                x,
                y,
                z,
                yaw,
                pitch,
                chunk: destination,
                requested_at: std::time::Instant::now(),
            });
            p.reorder_chunks_at(destination.0, destination.1);
            return;
        }
        let old = p.chunk_pos();
        p.teleport(x, y, z, yaw, pitch);
        p.reset_movement_state();
        if p.chunk_pos() != old {
            p.on_chunk_changed(old.0, old.1);
        }
        let pkt: std::sync::Arc<[u8]> = packets::move_player_with_head_yaw(
            p.runtime_id,
            (p.x, p.eye_y(), p.z),
            p.pitch,
            p.yaw,
            p.head_yaw,
            TELEPORT_MOVE_MODE,
            false,
        )
        .into();
        let respawn_pkt: std::sync::Arc<[u8]> = packets::respawn(p.x, p.eye_y(), p.z).into();
        let spawned = p.is_spawned();
        p.outbox_extend(&[pkt.clone(), respawn_pkt]);
        if spawned {
            self.broadcast_shared(&[pkt], Some(addr));
        }
        // Chunk streaming is handled once by the game tick after this packet.
    }

    /// Finish a held-back teleport once the destination chunk is queued for
    /// the client (or the wait timed out). Called from `stream_chunks`.
    pub(crate) fn resolve_pending_teleport(&mut self, addr: SocketAddr) {
        let (pkt, spawned) = {
            let Some(p) = self.players.get_mut(&addr) else {
                return;
            };
            let Some(tp) = p.pending_teleport else {
                return;
            };
            if !p.sent_chunks.contains(&tp.chunk)
                && tp.requested_at.elapsed() < PENDING_TELEPORT_TIMEOUT
            {
                return;
            }
            p.pending_teleport = None;
            let old = p.chunk_pos();
            p.teleport(tp.x, tp.y, tp.z, tp.yaw, tp.pitch);
            p.reset_movement_state();
            if p.chunk_pos() != old {
                p.on_chunk_changed(old.0, old.1);
            }
            let pkt: std::sync::Arc<[u8]> = packets::move_player_with_head_yaw(
                p.runtime_id,
                (p.x, p.eye_y(), p.z),
                p.pitch,
                p.yaw,
                p.head_yaw,
                TELEPORT_MOVE_MODE,
                false,
            )
            .into();
            let respawn_pkt: std::sync::Arc<[u8]> = packets::respawn(p.x, p.eye_y(), p.z).into();
            // The destination chunk packet is already in the outbox, so the
            // move packet is delivered after it.
            p.outbox_extend(&[pkt.clone(), respawn_pkt]);
            (pkt, p.is_spawned())
        };
        if spawned {
            self.broadcast_shared(&[pkt], Some(addr));
        }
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
