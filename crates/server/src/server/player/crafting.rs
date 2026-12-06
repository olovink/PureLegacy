//! `player::crafting`: authoritative crafting for `Player` (protocol 113).
//!
//! Server owns the recipe table; the client-selected result (`CraftingEvent`
//! `output`) is only used to *match* a recipe, never trusted for inventory.
//! Ingredients are validated + removed atomically; result inserted atomically;
//! on no room ingredients are rolled back. `apply_crafting` re-syncs inventory.

use protocol::types::Item;

/// An authoritative crafting recipe.
#[derive(Clone, Debug)]
pub struct Recipe {
    /// `(id, damage, count)` ingredients; order-insensitive; `AIR` ignored.
    pub ingredients: &'static [(i32, i16, u32)],
    /// `(id, damage, count)` result.
    pub result: (i32, i16, u8),
    /// Optional required `window_id` (`0` = inventory/crafting table window).
    pub window_id: Option<u8>,
}

impl Recipe {
    pub const fn new(ingredients: &'static [(i32, i16, u32)], result: (i32, i16, u8)) -> Self {
        Self { ingredients, result, window_id: None }
    }
}

/// `blocks::ids` constants (Bedrock 1.1.5).
const LOG: i32 = 17;
const PLANKS: i32 = 5;
const STICK: i32 = 280;
const CRAFTING_TABLE: i32 = 58;
const COBBLESTONE: i32 = 4;
const STONE: i32 = 1;
const COAL: i32 = 263;
const TORCH: i32 = 50;
const IRON_INGOT: i32 = 265;
const GOLD_INGOT: i32 = 266;
const DIAMOND: i32 = 264;
const IRON_PICKAXE: i32 = 257;
const IRON_AXE: i32 = 258;
const IRON_SHOVEL: i32 = 256;
const IRON_SWORD: i32 = 267;
const WOODEN_PICKAXE: i32 = 270;
const STONE_PICKAXE: i32 = 274;
const STONE_AXE: i32 = 275;
const STONE_SHOVEL: i32 = 273;
const STONE_SWORD: i32 = 272;
const WOODEN_AXE: i32 = 271;
const WOODEN_SHOVEL: i32 = 269;
const WOODEN_SWORD: i32 = 268;
const BUCKET: i32 = 325;
const FURNACE: i32 = 61;
const CHEST: i32 = 54;
const BOWL: i32 = 281;
const MUSHROOM_STEW: i32 = 282;
const RED_MUSHROOM: i32 = 40;
const BROWN_MUSHROOM: i32 = 39;
const IRON_BLOCK: i32 = 42;
const GOLD_BLOCK: i32 = 41;
const DIAMOND_BLOCK: i32 = 57;
const WOODEN_SLAB: i32 = 44;
const DOOR_WOOD: i32 = 324;
const LADDER: i32 = 65;
const WOODEN_PRESSURE_PLATE: i32 = 72;
const WOODEN_BUTTON: i32 = 143;
const WOOL: i32 = 35;
const STRING: i32 = 287;
const LEATHER: i32 = 334;
const SUGARCANE: i32 = 338;
const PAPER: i32 = 339;
const BOOK: i32 = 340;
const SAND: i32 = 12;
const GLASS: i32 = 20;
const SANDSTONE: i32 = 24;
const BRICK: i32 = 336;
const BRICKS: i32 = 45;
const STONE_BRICKS: i32 = 98;

/// Authoritative recipe table (subset of vanilla basics + originals).
/// Matching is order-insensitive on `(id,damage)` with totals; output
/// `(id,damage,count)` must match exactly for a `CraftingEvent` to be accepted.
pub static RECIPES: &[Recipe] = &[
    // original
    Recipe::new(&[(LOG, 0, 1)], (PLANKS, 0, 4)),
    Recipe::new(&[(PLANKS, 0, 2)], (STICK, 0, 4)),
    Recipe::new(&[(PLANKS, 0, 4)], (CRAFTING_TABLE, 0, 1)),
    // tools
    Recipe::new(&[(PLANKS, 0, 3), (STICK, 0, 2)], (WOODEN_PICKAXE, 0, 1)),
    Recipe::new(&[(COBBLESTONE, 0, 3), (STICK, 0, 2)], (STONE_PICKAXE, 0, 1)),
    Recipe::new(&[(IRON_INGOT, 0, 3), (STICK, 0, 2)], (IRON_PICKAXE, 0, 1)),
    Recipe::new(&[(PLANKS, 0, 3), (STICK, 0, 2)], (WOODEN_AXE, 0, 1)),
    Recipe::new(&[(COBBLESTONE, 0, 3), (STICK, 0, 2)], (STONE_AXE, 0, 1)),
    Recipe::new(&[(IRON_INGOT, 0, 3), (STICK, 0, 2)], (IRON_AXE, 0, 1)),
    Recipe::new(&[(PLANKS, 0, 1), (STICK, 0, 2)], (WOODEN_SHOVEL, 0, 1)),
    Recipe::new(&[(COBBLESTONE, 0, 1), (STICK, 0, 2)], (STONE_SHOVEL, 0, 1)),
    Recipe::new(&[(IRON_INGOT, 0, 1), (STICK, 0, 2)], (IRON_SHOVEL, 0, 1)),
    Recipe::new(&[(PLANKS, 0, 2), (STICK, 0, 1)], (WOODEN_SWORD, 0, 1)),
    Recipe::new(&[(COBBLESTONE, 0, 2), (STICK, 0, 1)], (STONE_SWORD, 0, 1)),
    Recipe::new(&[(IRON_INGOT, 0, 2), (STICK, 0, 1)], (IRON_SWORD, 0, 1)),
    // torch
    Recipe::new(&[(COAL, 0, 1), (STICK, 0, 1)], (TORCH, 0, 4)),
    // iron/gold/diamond blocks
    Recipe::new(&[(IRON_INGOT, 0, 9)], (IRON_BLOCK, 0, 1)),
    Recipe::new(&[(IRON_BLOCK, 0, 1)], (IRON_INGOT, 0, 9)),
    Recipe::new(&[(GOLD_INGOT, 0, 9)], (GOLD_BLOCK, 0, 1)),
    Recipe::new(&[(GOLD_BLOCK, 0, 1)], (GOLD_INGOT, 0, 9)),
    Recipe::new(&[(DIAMOND, 0, 9)], (DIAMOND_BLOCK, 0, 1)),
    Recipe::new(&[(DIAMOND_BLOCK, 0, 1)], (DIAMOND, 0, 9)),
    // bucket + furnace + chest
    Recipe::new(&[(IRON_INGOT, 0, 3)], (BUCKET, 0, 1)),
    Recipe::new(&[(COBBLESTONE, 0, 8)], (FURNACE, 0, 1)),
    Recipe::new(&[(PLANKS, 0, 8)], (CHEST, 0, 1)),
    // slabs / doors / misc
    Recipe::new(&[(PLANKS, 0, 3)], (WOODEN_SLAB, 0, 6)),
    Recipe::new(&[(PLANKS, 0, 6)], (DOOR_WOOD, 0, 3)),
    Recipe::new(&[(STICK, 0, 7)], (LADDER, 0, 3)),
    Recipe::new(&[(PLANKS, 0, 1), (PLANKS, 0, 1)], (WOODEN_PRESSURE_PLATE, 0, 1)),
    Recipe::new(&[(PLANKS, 0, 1)], (WOODEN_BUTTON, 0, 1)),
    // wool -> string
    Recipe::new(&[(WOOL, 0, 1)], (STRING, 0, 4)),
    // paper / book
    Recipe::new(&[(SUGARCANE, 0, 3)], (PAPER, 0, 3)),
    Recipe::new(&[(PAPER, 0, 3), (LEATHER, 0, 1)], (BOOK, 0, 1)),
    // glass
    Recipe::new(&[(SAND, 0, 1)], (GLASS, 0, 1)),
    // bricks / sandstone / stone bricks
    Recipe::new(&[(BRICK, 0, 4)], (BRICKS, 0, 1)),
    Recipe::new(&[(SAND, 0, 4)], (SANDSTONE, 0, 1)),
    Recipe::new(&[(STONE, 0, 4)], (STONE_BRICKS, 0, 1)),
    // bowl + mushroom stew
    Recipe::new(&[(PLANKS, 0, 3)], (BOWL, 0, 4)),
    Recipe::new(&[(BOWL, 0, 1), (RED_MUSHROOM, 0, 1), (BROWN_MUSHROOM, 0, 1)], (MUSHROOM_STEW, 0, 1)),
];

fn normalized_input(input: &[Item]) -> Vec<(i32, i16, u32)> {
    let mut supplied: Vec<(i32, i16, u32)> = Vec::new();
    for item in input {
        if item.is_air() {
            continue;
        }
        let count = item.count.max(1) as u32;
        if let Some(entry) = supplied.iter_mut().find(|(id, damage, _)| *id == item.id && *damage == item.damage) {
            entry.2 += count;
        } else {
            supplied.push((item.id, item.damage, count));
        }
    }
    supplied.sort();
    supplied
}

/// Match a `CraftingEvent` against the authoritative table.
///
/// `output` (client-selected) must have exactly one result matching the
/// recipe; `input` totals must match `ingredients` exactly. Returns recipe.
pub fn match_recipe(input: &[Item], output: &[Item], window_id: u8) -> Option<&'static Recipe> {
    let supplied = normalized_input(input);
    let output = output.iter().filter(|o| !o.is_air()).collect::<Vec<_>>();
    RECIPES.iter().find(|recipe| {
        if let Some(w) = recipe.window_id {
            if w != window_id {
                return false;
            }
        }
        let (out_id, out_damage, out_count) = recipe.result;
        if output.len() != 1
            || output[0].id != out_id
            || output[0].damage != out_damage
            || output[0].count != out_count
        {
            return false;
        }
        let mut need = recipe.ingredients.to_vec();
        need.sort();
        need == supplied
    })
}

/// `Player::apply_crafting`. Returns `(recipe_applied, sync_inventory)`.
pub fn apply_recipe(player: &mut super::Player, recipe: &Recipe) -> bool {
    let ingredients = recipe.ingredients;
    let enough = ingredients
        .iter()
        .all(|(id, damage, count)| player.count_items(*id, *damage) >= *count);
    if !enough {
        return false;
    }
    for &(id, damage, count) in ingredients {
        player.take_items(id, damage, count);
    }
    let (out_id, out_damage, out_count) = recipe.result;
    if player.add_item(Item::new(out_id, out_damage, out_count)) {
        true
    } else {
        // atomic rollback
        for &(id, damage, count) in ingredients {
            let _ = player.add_item(Item::new(id, damage, count as u8));
        }
        false
    }
}

/// Build `CraftingData` (protocol-113 `crafting_data_full`) from `RECIPES`.
///
/// Shapeless entries; server-authoritative table also used by `apply_crafting`.
/// UUIDs deterministic per recipe; `clean_recipes=true`.
pub fn crafting_data_packet() -> Vec<u8> {
    use protocol::packets::CraftingRecipe;
    let recipes: Vec<CraftingRecipe> = RECIPES
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let (out_id, out_damage, out_count) = r.result;
            let mut uuid = [0u8; 16];
            uuid[0] = b'P';
            uuid[1] = b'L';
            let n = (i as u32).to_le_bytes();
            uuid[4..8].copy_from_slice(&n);
            CraftingRecipe::Shapeless {
                input: r
                    .ingredients
                    .iter()
                    .map(|(id, damage, count)| Item::new(*id, *damage, *count as u8))
                    .collect(),
                output: vec![Item::new(out_id, out_damage, out_count)],
                uuid,
            }
        })
        .collect();
    protocol::packets::crafting_data_full(&recipes, true)
}
