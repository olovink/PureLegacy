//! Armor points, damage absorption and durability (protocol 113).
//!
//! Values come from the pinned 1.1.5 reference server (`Armor` subclasses:
//! `getArmorValue()` / `getMaxDurability()`), not from later Java editions.
//! Armor slots are ordered `[helmet, chestplate, leggings, boots]`.

use protocol::types::Item;

use super::Player;

/// Armor properties of a wearable item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArmorInfo {
    /// Defense points contributed while worn.
    pub points: i32,
    /// Durability before the piece breaks.
    pub durability: i16,
}

/// Armor metadata for an item id, or `None` if it is not wearable.
pub fn armor_info(item: &Item) -> Option<ArmorInfo> {
    if item.is_air() || item.count == 0 {
        return None;
    }
    // (armor value, max durability) per id, from the 1.1.5 reference.
    let (points, durability) = match item.id {
        298 => (1, 56),  // leather cap
        299 => (3, 81),  // leather tunic
        300 => (2, 76),  // leather pants
        301 => (1, 66),  // leather boots
        302 => (1, 166), // chain helmet
        303 => (5, 241), // chain chestplate
        304 => (4, 226), // chain leggings
        305 => (1, 196), // chain boots
        306 => (2, 166), // iron helmet
        307 => (6, 241), // iron chestplate
        308 => (5, 226), // iron leggings
        309 => (2, 196), // iron boots
        310 => (3, 364), // diamond helmet
        311 => (8, 529), // diamond chestplate
        312 => (6, 496), // diamond leggings
        313 => (3, 430), // diamond boots
        314 => (1, 78),  // gold helmet
        315 => (5, 113), // gold chestplate
        316 => (3, 106), // gold leggings
        317 => (1, 92),  // gold boots
        _ => return None,
    };
    Some(ArmorInfo { points, durability })
}

/// Apply armor points to incoming damage.
///
/// The reference formula is `damage * (1 - 0.04 * points)` (4% per point,
/// capped at 80%). Health is stored in whole points, so the result is rounded
/// and never drops below one for a positive hit.
pub fn reduce_damage(amount: i32, points: i32) -> i32 {
    if amount <= 0 {
        return 0;
    }
    if points <= 0 {
        return amount;
    }
    let rate = (1.0 - 0.04 * points.min(20) as f32).max(0.0);
    ((amount as f32 * rate).round() as i32).max(1)
}

impl Player {
    /// Total defense points of the currently worn armor.
    pub fn armor_points(&self) -> i32 {
        self.armor
            .iter()
            .filter_map(armor_info)
            .map(|info| info.points)
            .sum()
    }

    /// Wear down every worn armor piece by `cost`; broken pieces become air.
    /// Returns the indices of the armor slots that changed.
    pub fn damage_armor(&mut self, cost: i16) -> Vec<usize> {
        let mut changed = Vec::new();
        for (index, item) in self.armor.iter_mut().enumerate() {
            let Some(info) = armor_info(item) else {
                continue;
            };
            if item.damage < 0 {
                // Negative damage marks unbreakable stacks.
                continue;
            }
            item.damage = item.damage.saturating_add(cost);
            if item.damage >= info.durability {
                *item = Item::AIR;
            }
            changed.push(index);
        }
        changed
    }

    /// Lowest remaining durability across worn armor, for `HurtArmor`.
    pub fn armor_min_durability(&self) -> Option<i16> {
        self.armor
            .iter()
            .filter_map(|item| {
                let info = armor_info(item)?;
                Some((info.durability - item.damage.max(0)).max(0))
            })
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::player::{Player, PlayerInit};

    fn player() -> Player {
        Player::new(PlayerInit {
            name: "Tester".into(),
            uuid_wire: [0; 16],
            entity_id: 1,
            runtime_id: 1,
            pos: (0.0, 64.0, 0.0),
            gamemode: 0,
        })
    }

    #[test]
    fn reference_armor_values_and_durability() {
        assert_eq!(
            armor_info(&Item::new(310, 0, 1)),
            Some(ArmorInfo {
                points: 3,
                durability: 364
            })
        );
        assert_eq!(
            armor_info(&Item::new(311, 0, 1)),
            Some(ArmorInfo {
                points: 8,
                durability: 529
            })
        );
        assert_eq!(armor_info(&Item::new(1, 0, 1)), None);
        assert_eq!(armor_info(&Item::AIR), None);
    }

    #[test]
    fn full_diamond_armor_caps_at_twenty_points() {
        let mut p = player();
        p.armor = [
            Item::new(310, 0, 1),
            Item::new(311, 0, 1),
            Item::new(312, 0, 1),
            Item::new(313, 0, 1),
        ];
        assert_eq!(p.armor_points(), 20);
        // 80% reduction, rounded to whole health points.
        assert_eq!(reduce_damage(20, 20), 4);
        assert_eq!(reduce_damage(4, 20), 1);
        // Armor never makes a positive hit free.
        assert_eq!(reduce_damage(1, 20), 1);
    }

    #[test]
    fn no_armor_means_no_reduction() {
        assert_eq!(reduce_damage(7, 0), 7);
        assert_eq!(reduce_damage(0, 20), 0);
    }

    #[test]
    fn armor_wears_and_breaks() {
        let mut p = player();
        p.armor = [
            Item::new(298, 0, 1), // 56 durability
            Item::new(311, 0, 1),
            Item::AIR,
            Item::AIR,
        ];
        assert_eq!(p.damage_armor(1), vec![0, 1]);
        assert_eq!(p.armor[0].damage, 1);
        assert_eq!(p.armor[1].damage, 1);
        p.armor[0].damage = 55;
        assert_eq!(p.damage_armor(1), vec![0, 1]);
        assert_eq!(p.armor[0], Item::AIR);
        assert_eq!(p.armor[1].damage, 2);
    }

    #[test]
    fn unbreakable_negative_damage_armor_is_left_alone() {
        let mut p = player();
        p.armor[0] = Item::new(306, -1, 1);
        assert!(p.damage_armor(1).is_empty());
        assert_eq!(p.armor[0], Item::new(306, -1, 1));
    }
}
