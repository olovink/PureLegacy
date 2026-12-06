//! Protocol-113 `AdventureSettingsPacket` (`sendSettings`) for `Player`.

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
}
