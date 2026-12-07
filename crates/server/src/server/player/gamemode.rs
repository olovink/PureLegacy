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

    /// Gamemode as understood by the 1.1.5 client.
    ///
    /// The protocol-113 client has no spectator mode: the reference server
    /// sends creative for spectators and emulates the rest with
    /// `AdventureSettings` (no-clip/flight) plus invisibility.
    pub fn client_friendly_gamemode(&self) -> i32 {
        if self.is_spectator() {
            1
        } else {
            self.gamemode
        }
    }

    /// Client `SetPlayerGameType` request. Only operators may change gamemode.
    /// Returns `(mode, resend)`; `resend` = actual differs from `requested`.
    pub fn request_set_gamemode(&mut self, requested: i32) -> (i32, bool) {
        if self.is_op {
            self.set_gamemode(requested);
        }
        (self.gamemode, self.gamemode != requested)
    }
}
