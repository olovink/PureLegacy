//! Combat / liveness helpers for `Player`.

use super::{Player, MAX_HEALTH};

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
}
