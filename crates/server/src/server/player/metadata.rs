//! Entity metadata (`metadata`, `metadata_packet`) for `Player`.

use protocol::types::{self, Metadata};

use super::Player;

impl Player {
    pub fn metadata(&self) -> Metadata {
        types::player_metadata(
            &self.name,
            self.sneaking,
            self.sprinting,
            self.gliding,
            self.riding_runtime_id != 0,
            self.using_item,
        )
    }

    pub fn metadata_packet(&self) -> Vec<u8> {
        protocol::packets::set_entity_data(self.runtime_id, &self.metadata())
    }
}
