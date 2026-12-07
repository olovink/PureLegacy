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
    let total_weight: u32 = MINESHAFT_POOL.iter().map(|entry| entry.0).sum();

    let mut out = Vec::with_capacity(rolls as usize);
    for _ in 0..rolls {
        let mut pick = rand.next_int_bounded(total_weight as i32) as u32;
        for &(weight, id, damage, min, max) in MINESHAFT_POOL {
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
}
