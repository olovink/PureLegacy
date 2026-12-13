//! Movement (`teleport`, `apply_move`, `reset_movement_state`, `normalize_angle`) for `Player`.

use protocol::types;

use super::Player;

/// A teleport held back until the destination chunk has been streamed.
///
/// Sending `MovePlayer` before the client has the chunk leaves the player
/// hanging in unloaded terrain, so the packet is queued only afterwards.
#[derive(Clone, Copy, Debug)]
pub struct PendingTeleport {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// Chunk that must be sent before the move packet.
    pub chunk: (i32, i32),
    pub requested_at: std::time::Instant,
}

impl Player {
    pub fn teleport(&mut self, x: f32, y: f32, z: f32, yaw: f32, pitch: f32) {
        self.x = x;
        self.y = y;
        self.z = z;
        self.yaw = Self::normalize_angle(yaw);
        self.head_yaw = self.yaw;
        self.pitch = pitch.clamp(-90.0, 90.0);
    }

    /// Clear transient movement state after a teleport/respawn.
    pub fn reset_movement_state(&mut self) {
        self.on_ground = false;
        self.riding_runtime_id = 0;
        self.input_motion = (0.0, 0.0);
        self.jumping = false;
        self.sneaking = false;
        self.sprinting = false;
        self.gliding = false;
        self.using_item = false;
        self.last_break_tick = None;
        self.fall_distance = 0.0;
    }

    pub fn apply_move(&mut self, pos: (f32, f32, f32), rotation: (f32, f32, f32), on_ground: bool) {
        let max = crate::world::MAX_BLOCK_COORD as f32;
        self.x = pos.0.clamp(-max, max);
        self.y = (pos.1 - types::PLAYER_EYE_HEIGHT).clamp(-max, max);
        self.z = pos.2.clamp(-max, max);
        self.pitch = Self::normalize_angle(rotation.0);
        self.yaw = Self::normalize_angle(rotation.1);
        self.head_yaw = Self::normalize_angle(rotation.2);
        self.on_ground = on_ground;
    }

    pub fn normalize_angle(angle: f32) -> f32 {
        if angle.is_finite() {
            angle.rem_euclid(360.0)
        } else {
            0.0
        }
    }

    /// Apply a `PlayerInputPacket`, server-side. Returns `sneaking_changed`.
    ///
    /// Non-finite motion is ignored; motion is clamped to `[-1,1]`; only
    /// applies when spawned and not dead.
    pub fn apply_player_input(&mut self, i: protocol::packets::PlayerInputInput) -> bool {
        if !i.motion_x.is_finite() || !i.motion_y.is_finite() {
            return false;
        }
        if !self.is_spawned() || self.dead {
            return false;
        }
        let motion_x = i.motion_x.clamp(-1.0, 1.0);
        let motion_y = i.motion_y.clamp(-1.0, 1.0);
        let sneaking_changed = self.sneaking != i.sneaking;
        self.input_motion = (motion_x, motion_y);
        self.jumping = i.jumping;
        self.sneaking = i.sneaking;
        sneaking_changed
    }
}

/// `MovePlayer` teleport mode.
pub const TELEPORT_MOVE_MODE: u8 = 2;
const FALL_DAMAGE_THRESHOLD: f32 = 3.0;
const VERTICAL_MOVEMENT_EPSILON: f32 = 0.001;

/// Result of `Player::apply_move_player`.
#[derive(Clone, Copy, Debug, Default)]
pub struct MoveOutcome {
    pub fall_damage: i32,
    pub metadata_changed: bool,
    pub old_chunk: (i32, i32),
}

impl Player {
    /// Apply a `MovePlayerPacket`, server-authoritative (finite+clamped).
    ///
    /// Returns `MoveOutcome` (`fall_damage`, `metadata_changed`, `old_chunk`).
    /// Broadcasting stays in `packet::handlers`. Dead/unspawned/self-riding/
    /// non-finite are handled; teleport clears fall; survival/adventure fall
    /// damage tracked from authoritative y; creative/spectator reset fall.
    pub fn apply_move_player(
        &mut self,
        i: &protocol::packets::MovePlayerInput,
        world: &crate::world::World,
    ) -> MoveOutcome {
        let mut out = MoveOutcome::default();
        if !i.position.0.is_finite()
            || !i.position.1.is_finite()
            || !i.position.2.is_finite()
            || !i.pitch.is_finite()
            || !i.yaw.is_finite()
            || !i.body_yaw.is_finite()
        {
            return out;
        }
        if !self.is_spawned() || i.entity_runtime_id != self.runtime_id || self.dead {
            return out;
        }

        out.old_chunk = self.chunk_pos();
        let teleport = i.mode == TELEPORT_MOVE_MODE;
        let old_riding = self.riding_runtime_id;
        // A client may not ride itself.
        self.riding_runtime_id = if i.riding_runtime_id == self.runtime_id {
            0
        } else {
            i.riding_runtime_id
        };
        if teleport {
            self.fall_distance = 0.0;
            self.jumping = false;
        }

        let new_feet = i.position.1 - types::PLAYER_EYE_HEIGHT;
        let can_fall = !teleport && (self.is_survival() || self.is_adventure());
        if can_fall {
            if i.on_ground {
                if !self.on_ground && self.fall_distance > FALL_DAMAGE_THRESHOLD {
                    out.fall_damage = super::combat::fall_damage_with_landing(
                        self.fall_distance,
                        super::combat::landing_block_id(
                            world,
                            i.position.0,
                            new_feet,
                            i.position.2,
                        ),
                    );
                }
                self.fall_distance = 0.0;
            } else if new_feet < self.y - VERTICAL_MOVEMENT_EPSILON {
                self.fall_distance += self.y - new_feet;
            } else if new_feet > self.y + VERTICAL_MOVEMENT_EPSILON {
                self.fall_distance = 0.0;
            }
        } else {
            self.fall_distance = 0.0;
        }

        self.apply_move(i.position, (i.pitch, i.yaw, i.body_yaw), i.on_ground);
        out.metadata_changed = self.riding_runtime_id != old_riding;

        // chunk streaming happens in `packet::handlers`. While a teleport is
        // pending the view is deliberately ordered around its destination, so
        // ordinary movement must not pull it back.
        let new_chunk = self.chunk_pos();
        if self.pending_teleport.is_none() && new_chunk != out.old_chunk {
            self.on_chunk_changed(out.old_chunk.0, out.old_chunk.1);
        }
        out
    }
}
