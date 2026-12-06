//! Protocol-113 `AdventureSettingsPacket` (`sendSettings`) for `Player`.

use protocol::packets::AdventureSettingsInput;

use super::Player;

impl Player {
    pub fn adventure_permission(&self) -> u32 {
        if self.is_op {
            protocol::packets::ADVENTURE_PERMISSION_OPERATOR
        } else {
            protocol::packets::ADVENTURE_PERMISSION_NORMAL
        }
    }

    pub fn adventure_settings_packet(&self) -> Vec<u8> {
        use protocol::packets;
        let is_creative = self.is_creative();
        let is_spectator = self.is_spectator();
        let mut flags: u32 = 0;
        if is_spectator {
            flags |= packets::ADVENTURE_FLAG_WORLD_IMMUTABLE
                | packets::ADVENTURE_FLAG_NO_PVP
                | packets::ADVENTURE_FLAG_NO_CLIP;
        }
        if self.auto_jump {
            flags |= packets::ADVENTURE_FLAG_AUTO_JUMP;
        }
        if is_creative || is_spectator {
            flags |= packets::ADVENTURE_FLAG_ALLOW_FLIGHT;
        }
        if !self.is_adventure() && !is_spectator {
            flags |= packets::ADVENTURE_FLAG_WORLD_BUILDER;
        }
        if self.flying {
            flags |= packets::ADVENTURE_FLAG_IS_FLYING;
        }
        packets::adventure_settings(flags, self.adventure_permission())
    }

    /// Apply a client `AdventureSettingsPacket`, server-authoritative.
    ///
    /// Permission/flight/noclip are server-authoritative: a client may report
    /// them but cannot grant itself abilities. `autoJump` is a client-side
    /// preference (stored, echoed, not a violation). Returns `resend`: whether
    /// the caller should re-send `adventure_settings_packet()` to correct
    /// desync (permission mismatch, flight change, noclip violation, or
    /// `is_flying` requested without `may_fly`).
    pub fn apply_adventure_settings(&mut self, i: AdventureSettingsInput) -> bool {
        let permission_mismatch = i.permission() != self.adventure_permission();
        let may_fly = self.is_creative() || self.is_spectator();
        let requested_flying = i.is_flying() && may_fly;
        let flying_changed = self.flying != requested_flying;
        self.flying = requested_flying;
        let no_clip_violation = i.no_clip() && !self.is_spectator();
        // autoJump is a client-side preference; remember it, do not resend.
        self.auto_jump = i.auto_jump();
        permission_mismatch
            || flying_changed
            || no_clip_violation
            || (i.is_flying() && !may_fly)
    }
}
