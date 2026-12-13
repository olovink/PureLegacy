//! Loot tables for generated containers.
//!
//! The tables are PureLegacy's own approximation of the vanilla 1.12.2
//! abandoned-mineshaft pool: same item families and rough weights, rolled with
//! the same `java.util.Random` algorithm as vanilla so a seed always produces
//! the same contents.

use protocol::types::Item;

use crate::worldgen::java_random::JavaRandom;

/// `(weight, item id, damage, min count, max count)`.
const MINESHAFT_POOL: &[(u32, i32, i16, u8, u8)] = &[
    (20, 66, 0, 2, 8),  // rail
    (15, 50, 0, 1, 16), // torch
    (15, 297, 0, 1, 3), // bread
    (10, 263, 0, 3, 8), // coal
    (10, 265, 0, 1, 5), // iron ingot
    (6, 421, 0, 1, 1),  // name tag
    (5, 266, 0, 1, 3),  // gold ingot
    (5, 331, 0, 4, 9),  // redstone
    (5, 351, 4, 4, 9),  // lapis lazuli
    (3, 264, 0, 1, 2),  // diamond
    (3, 322, 0, 1, 1),  // golden apple
    (3, 329, 0, 1, 1),  // saddle
    (2, 27, 0, 1, 4),   // powered rail
    (2, 28, 0, 1, 4),   // detector rail
];

/// Roll abandoned-mineshaft chest contents. Vanilla rolls 3..=8 entries.
pub fn mineshaft_loot(seed: i64) -> Vec<Item> {
    let mut rand = JavaRandom::new(seed);
    let rolls = 3 + rand.next_int_bounded(6);
    roll_pool(&mut rand, MINESHAFT_POOL, rolls)
}

/// Roll `rolls` weighted entries from `pool`.
fn roll_pool(rand: &mut JavaRandom, pool: &[(u32, i32, i16, u8, u8)], rolls: i32) -> Vec<Item> {
    let total_weight: u32 = pool.iter().map(|entry| entry.0).sum();
    let mut out = Vec::with_capacity(rolls.max(0) as usize);
    for _ in 0..rolls.max(0) {
        let mut pick = rand.next_int_bounded(total_weight as i32) as u32;
        for &(weight, id, damage, min, max) in pool {
            if pick < weight {
                let count = if min == max {
                    min
                } else {
                    min + rand.next_int_bounded((max - min + 1) as i32) as u8
                };
                out.push(Item::new(id, damage, count));
                break;
            }
            pick -= weight;
        }
    }
    out
}

/// `(weight, item id, damage, min count, max count)`.
const BLACKSMITH_POOL: &[(u32, i32, i16, u8, u8)] = &[
    (3, 264, 0, 1, 3),  // diamond
    (10, 265, 0, 1, 5), // iron ingot
    (5, 266, 0, 1, 3),  // gold ingot
    (15, 297, 0, 1, 3), // bread
    (15, 260, 0, 1, 3), // apple
    (5, 257, 0, 1, 1),  // iron pickaxe
    (5, 267, 0, 1, 1),  // iron sword
    (10, 49, 0, 3, 7),  // obsidian
    (10, 6, 0, 3, 7),   // sapling
    (3, 329, 0, 1, 1),  // saddle
    (3, 322, 0, 1, 1),  // golden apple
];

/// Village blacksmith chest: 3..=5 weighted rolls.
pub fn village_blacksmith_loot(seed: i64) -> Vec<Item> {
    let mut rand = JavaRandom::new(seed);
    let rolls = 3 + rand.next_int_bounded(3);
    roll_pool(&mut rand, BLACKSMITH_POOL, rolls)
}

/// Generic village house chest.
pub fn village_house_loot(seed: i64) -> Vec<Item> {
    let mut rand = JavaRandom::new(seed);
    let rolls = 1 + rand.next_int_bounded(3);
    roll_pool(&mut rand, BLACKSMITH_POOL, rolls)
}

/// Starting bonus chest: basic tools and supplies.
pub fn spawn_bonus_chest_loot(seed: i64) -> Vec<Item> {
    let mut rand = JavaRandom::new(seed);
    let pool: &[(u32, i32, i16, u8, u8)] = &[
        (1, 270, 0, 1, 1), // wooden pickaxe
        (1, 271, 0, 1, 1), // wooden axe
        (1, 274, 0, 1, 1), // stone pickaxe
        (1, 275, 0, 1, 1), // stone axe
        (1, 272, 0, 1, 1), // stone sword
        (5, 280, 0, 1, 3), // sticks
        (5, 5, 0, 1, 4),   // planks
        (2, 297, 0, 1, 2), // bread
        (2, 260, 0, 1, 2), // apple
    ];
    let rolls = 4 + rand.next_int_bounded(4);
    roll_pool(&mut rand, pool, rolls)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mineshaft_loot_is_deterministic_and_bounded() {
        let first = mineshaft_loot(12_345);
        assert_eq!(first, mineshaft_loot(12_345));
        assert!(!first.is_empty());
        assert!(first.len() <= 8);
        for item in &first {
            assert!(item.id > 0, "loot must never be air");
            assert!(item.count > 0, "loot stacks must be non-empty");
        }
        assert_ne!(mineshaft_loot(1), mineshaft_loot(2));
    }

    #[test]
    fn village_loot_tables_are_deterministic_and_bounded() {
        type LootTable = (fn(i64) -> Vec<Item>, usize);
        let tables: [LootTable; 3] = [
            (village_blacksmith_loot, 5),
            (village_house_loot, 3),
            (spawn_bonus_chest_loot, 7),
        ];
        for (table, max) in tables {
            let loot = table(99);
            assert_eq!(loot, table(99));
            assert!(!loot.is_empty());
            assert!(loot.len() <= max, "{} entries", loot.len());
            assert!(loot.iter().all(|item| item.id > 0 && item.count > 0));
        }
    }
}
