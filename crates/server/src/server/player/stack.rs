//! Per-item stack limits for protocol 113 (Bedrock 1.1.5).
//!
//! The reference server gets these from per-item classes; the default is 64
//! and only items that differ are listed here. Values are item ids (not block
//! metadata), so all damage variants of a listed id share the limit, except
//! buckets which are handled by damage.

use protocol::types::Item;

/// Default maximum stack size.
pub const DEFAULT_MAX_STACK: u8 = 64;

/// `(item id, max stack)` for items whose 1.1.5 limit differs from 64.
pub static SPECIAL_MAX_STACK: &[(i32, u8)] = &[
    (256, 1),  // iron shovel
    (257, 1),  // iron pickaxe
    (258, 1),  // iron axe
    (259, 1),  // flint and steel
    (261, 1),  // bow
    (267, 1),  // iron sword
    (268, 1),  // wooden sword
    (269, 1),  // wooden shovel
    (270, 1),  // wooden pickaxe
    (271, 1),  // wooden axe
    (272, 1),  // stone sword
    (273, 1),  // stone shovel
    (274, 1),  // stone pickaxe
    (275, 1),  // stone axe
    (276, 1),  // diamond sword
    (277, 1),  // diamond shovel
    (278, 1),  // diamond pickaxe
    (279, 1),  // diamond axe
    (282, 1),  // mushroom stew
    (283, 1),  // gold sword
    (284, 1),  // gold shovel
    (285, 1),  // gold pickaxe
    (286, 1),  // gold axe
    (290, 1),  // wooden hoe
    (291, 1),  // stone hoe
    (292, 1),  // iron hoe
    (293, 1),  // diamond hoe
    (294, 1),  // gold hoe
    (298, 1),  // leather cap
    (299, 1),  // leather tunic
    (300, 1),  // leather pants
    (301, 1),  // leather boots
    (302, 1),  // chain helmet
    (303, 1),  // chain chestplate
    (304, 1),  // chain leggings
    (305, 1),  // chain boots
    (306, 1),  // iron helmet
    (307, 1),  // iron chestplate
    (308, 1),  // iron leggings
    (309, 1),  // iron boots
    (310, 1),  // diamond helmet
    (311, 1),  // diamond chestplate
    (312, 1),  // diamond leggings
    (313, 1),  // diamond boots
    (314, 1),  // gold helmet
    (315, 1),  // gold chestplate
    (316, 1),  // gold leggings
    (317, 1),  // gold boots
    (323, 16), // sign
    (328, 1),  // minecart
    (332, 16), // snowball
    (346, 1),  // fishing rod
    (354, 1),  // cake
    (355, 1),  // bed
    (358, 1),  // filled map
    (359, 1),  // shears
    (368, 16), // ender pearl
    (373, 1),  // potion
    (380, 1),  // cauldron
    (395, 1),  // empty map
    (407, 1),  // minecart with TNT
    (413, 1),  // rabbit stew
    (438, 1),  // splash potion
    (444, 1),  // elytra
    (450, 1),  // totem
    (459, 1),  // beetroot soup
    (498, 1),  // camera
];

/// Maximum stack size for `item` (damage-aware for buckets).
pub fn max_stack(item: &Item) -> u8 {
    if item.is_air() {
        return 0;
    }
    // Empty buckets stack to 16; filled ones (water, lava, milk) do not.
    if item.id == 325 {
        return if item.damage == 0 { 16 } else { 1 };
    }
    SPECIAL_MAX_STACK
        .iter()
        .find(|(id, _)| *id == item.id)
        .map(|(_, max)| *max)
        .unwrap_or(DEFAULT_MAX_STACK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_limit_is_64() {
        assert_eq!(max_stack(&Item::new(1, 0, 1)), 64);
        assert_eq!(max_stack(&Item::new(264, 0, 1)), 64);
        assert_eq!(max_stack(&Item::AIR), 0);
    }

    #[test]
    fn tools_armor_and_containers_do_not_stack() {
        assert_eq!(max_stack(&Item::new(310, 0, 1)), 1);
        assert_eq!(max_stack(&Item::new(276, 0, 1)), 1);
        assert_eq!(max_stack(&Item::new(373, 0, 1)), 1);
        assert_eq!(max_stack(&Item::new(355, 0, 1)), 1);
    }

    #[test]
    fn projectile_like_items_stack_to_16() {
        assert_eq!(max_stack(&Item::new(332, 0, 1)), 16);
        assert_eq!(max_stack(&Item::new(368, 0, 1)), 16);
        assert_eq!(max_stack(&Item::new(323, 0, 1)), 16);
    }

    #[test]
    fn buckets_depend_on_damage() {
        assert_eq!(max_stack(&Item::new(325, 0, 1)), 16);
        assert_eq!(max_stack(&Item::new(325, 8, 1)), 1); // water
        assert_eq!(max_stack(&Item::new(325, 10, 1)), 1); // lava
    }
}
