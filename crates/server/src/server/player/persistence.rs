//! Save/load (`to_saved`, `apply_saved`) for `Player`.

use protocol::types::Item;

use super::{normalize_hotbar, Player};

impl Player {
    pub fn to_saved(&self) -> crate::world_storage::SavedPlayer {
        crate::world_storage::SavedPlayer {
            name: self.name.clone(),
            uuid_wire: self.uuid_wire,
            x: self.x,
            y: self.y,
            z: self.z,
            pitch: self.pitch,
            yaw: self.yaw,
            head_yaw: self.head_yaw,
            gamemode: self.gamemode,
            is_op: self.is_op,
            held_slot: self.held_slot,
            permissions: self.permissions.iter().cloned().collect(),
            inventory: self
                .inventory
                .iter()
                .map(|it| crate::world_storage::SavedItem {
                    id: it.id,
                    meta: it.damage,
                    count: it.count,
                })
                .collect(),
            hotbar: self.hotbar,
            armor: self
                .armor
                .iter()
                .map(|it| crate::world_storage::SavedItem {
                    id: it.id,
                    meta: it.damage,
                    count: it.count,
                })
                .collect(),
        }
    }

    pub fn apply_saved(&mut self, s: crate::world_storage::SavedPlayer) {
        let max = crate::world::MAX_BLOCK_COORD as f32;
        self.name = s.name;
        self.uuid_wire = s.uuid_wire;
        self.x = if s.x.is_finite() {
            s.x.clamp(-max, max)
        } else {
            self.x
        };
        self.y = if s.y.is_finite() {
            s.y.clamp(-max, max)
        } else {
            self.y
        };
        self.z = if s.z.is_finite() {
            s.z.clamp(-max, max)
        } else {
            self.z
        };
        self.pitch = if s.pitch.is_finite() {
            s.pitch.clamp(-90.0, 90.0)
        } else {
            0.0
        };
        self.yaw = Player::normalize_angle(s.yaw);
        self.head_yaw = Player::normalize_angle(s.head_yaw);
        self.gamemode = s.gamemode.clamp(0, 3);
        self.is_op = s.is_op;
        self.held_slot = s.held_slot.min(8);
        self.permissions = s.permissions.into_iter().collect();
        for (i, slot) in self.inventory.iter_mut().enumerate() {
            if let Some(it) = s.inventory.get(i) {
                *slot = if it.id <= 0 || it.count == 0 {
                    Item::AIR
                } else {
                    Item::new(it.id, it.meta, it.count)
                };
            } else {
                *slot = Item::AIR;
            }
        }
        self.hotbar = normalize_hotbar(s.hotbar);
        for (i, slot) in self.armor.iter_mut().enumerate() {
            if let Some(it) = s.armor.get(i) {
                *slot = if it.id <= 0 || it.count == 0 {
                    Item::AIR
                } else {
                    Item::new(it.id, it.meta, it.count.clamp(1, 64))
                };
            } else {
                *slot = Item::AIR;
            }
        }
    }
}
