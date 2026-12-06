//! Combat / liveness helpers for `Player`.

use super::{fall_damage, Player, MAX_HEALTH};

impl Player {
    pub fn is_alive(&self) -> bool {
        !self.dead && self.health > 0
    }

    pub fn can_take_damage(&self) -> bool {
        self.spawned && self.is_alive() && (self.is_survival() || self.is_adventure())
    }

    pub fn reset_combat_state(&mut self) {
        self.health = MAX_HEALTH;
        self.dead = false;
        self.fall_distance = 0.0;
        self.void_damage_ticks = 0;
        self.lava_damage_ticks = 0;
    }

    /// `EntityFallPacket`: use server-tracked `fall_distance`, reset it, and
    /// return `Some(damage)` for survival/adventure. `runtime_id` must match.
    pub fn apply_entity_fall(&mut self, runtime_id: u64, client_fall_distance: f32) -> Option<i32> {
        if !client_fall_distance.is_finite() || client_fall_distance < 0.0 {
            return None;
        }
        if !self.is_spawned() || self.dead || runtime_id != self.runtime_id {
            return None;
        }
        let can_fall = self.is_survival() || self.is_adventure();
        let server_distance = self.fall_distance;
        self.fall_distance = 0.0;
        if can_fall {
            let damage = fall_damage(server_distance);
            if damage > 0 {
                return Some(damage);
            }
        }
        None
    }
}
