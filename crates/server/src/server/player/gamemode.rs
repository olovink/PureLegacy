//! Gamemode (`set_gamemode`, `is_*`) for `Player`.

use super::Player;

impl Player {
    pub fn set_gamemode(&mut self, mode: i32) {
        self.gamemode = mode.clamp(0, 3);
        if self.is_spectator() {
            // Spectators are always flying (PocketMine parity).
            self.flying = true;
        } else if !self.is_creative() {
            self.flying = false;
        }
    }

    pub fn is_survival(&self) -> bool {
        self.gamemode == 0
    }

    pub fn is_creative(&self) -> bool {
        self.gamemode == 1
    }

    pub fn is_adventure(&self) -> bool {
        self.gamemode == 2
    }

    pub fn is_spectator(&self) -> bool {
        self.gamemode == 3
    }
}
