//! Movement (`teleport`, `apply_move`, `reset_movement_state`, `normalize_angle`) for `Player`.

use protocol::types;

use super::Player;

impl Player {
    pub fn teleport(&mut self, x: f32, y: f32, z: f32, yaw: f32, pitch: f32) {
        self.x = x;
        self.y = y;
        self.z = z;
        self.yaw = Self::normalize_angle(yaw);
        self.head_yaw = self.yaw;
        self.pitch = pitch.clamp(-90.0, 90.0);
    }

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

    pub fn apply_move(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        pitch: f32,
        yaw: f32,
        head_yaw: f32,
        on_ground: bool,
    ) {
        let max = crate::world::MAX_BLOCK_COORD as f32;
        self.x = x.clamp(-max, max);
        self.y = (y - types::PLAYER_EYE_HEIGHT).clamp(-max, max);
        self.z = z.clamp(-max, max);
        self.pitch = Self::normalize_angle(pitch);
        self.yaw = Self::normalize_angle(yaw);
        self.head_yaw = Self::normalize_angle(head_yaw);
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
