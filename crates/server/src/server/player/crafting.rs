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
        Self {
            ingredients,
            result,
            window_id: None,
        }
    }
}

/// Authoritative tables generated from the pinned 1.1.5 reference resources
/// (see `vanilla_data.rs`). Matching is order-insensitive on `(id, damage)`
/// with totals; `damage == -1` matches any variant. Output
/// `(id, damage, count)` must match exactly for a `CraftingEvent` to be
/// accepted.
pub use super::vanilla_data::{FURNACE_RECIPES, RECIPES};

fn normalized_input(input: &[Item]) -> Vec<(i32, i16, u32)> {
    let mut supplied: Vec<(i32, i16, u32)> = Vec::new();
    for item in input {
        if item.is_air() {
            continue;
        }
        let count = item.count.max(1) as u32;
        if let Some(entry) = supplied
            .iter_mut()
            .find(|(id, damage, _)| *id == item.id && *damage == item.damage)
        {
            entry.2 += count;
        } else {
            supplied.push((item.id, item.damage, count));
        }
    }
    supplied.sort();
    supplied
}

/// Consume `count` items matching `id`/`damage`; `damage < 0` matches any
/// variant. Returns false when `supplied` does not contain enough items.
fn take_matching(supplied: &mut [(i32, i16, u32)], id: i32, damage: i16, count: u32) -> bool {
    let mut remaining = count;
    for entry in supplied.iter_mut() {
        if remaining == 0 {
            break;
        }
        if entry.0 != id || (damage >= 0 && entry.1 != damage) || entry.2 == 0 {
            continue;
        }
        let take = entry.2.min(remaining);
        entry.2 -= take;
        remaining -= take;
    }
    remaining == 0
}

/// Whether `supplied` contains exactly the ingredient multiset. Exact
/// `(id, damage)` ingredients are matched first, then wildcard `damage == -1`.
pub fn ingredients_match(ingredients: &[(i32, i16, u32)], supplied: &[(i32, i16, u32)]) -> bool {
    let mut supplied = supplied.to_vec();
    for &(id, damage, count) in ingredients.iter().filter(|(_, damage, _)| *damage >= 0) {
        if !take_matching(&mut supplied, id, damage, count) {
            return false;
        }
    }
    for &(id, _, count) in ingredients.iter().filter(|(_, damage, _)| *damage < 0) {
        if !take_matching(&mut supplied, id, -1, count) {
            return false;
        }
    }
    supplied.iter().all(|(_, _, count)| *count == 0)
}

/// Preview result for the current workbench grid, or AIR.
pub fn workbench_result(grid: &[Item]) -> Item {
    let supplied = normalized_input(grid);
    if supplied.is_empty() {
        return Item::AIR;
    }
    for recipe in RECIPES {
        if ingredients_match(recipe.ingredients, &supplied) {
            let (id, damage, count) = recipe.result;
            return Item::new(id, damage, count);
        }
    }
    Item::AIR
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
        ingredients_match(recipe.ingredients, &supplied)
    })
}

/// `Player::apply_crafting`. Returns `(recipe_applied, sync_inventory)`.
pub fn apply_recipe(player: &mut super::Player, recipe: &Recipe) -> bool {
    let ingredients = recipe.ingredients;
    if !ingredients_match(ingredients, &player.item_totals()) {
        return false;
    }
    for &(id, damage, count) in ingredients {
        if damage < 0 {
            player.take_items_any(id, count);
        } else {
            player.take_items(id, damage, count);
        }
    }
    let (out_id, out_damage, out_count) = recipe.result;
    if player.add_item(Item::new(out_id, out_damage, out_count)) {
        true
    } else {
        // atomic rollback
        for &(id, damage, count) in ingredients {
            let _ = player.add_item(Item::new(id, damage.max(0), count as u8));
        }
        false
    }
}

/// Build `CraftingData` (protocol-113 `crafting_data_full`) from the
/// authoritative tables.
///
/// Crafting-table entries are sent as shapeless; furnace recipes as
/// `Furnace`/`FurnaceData`. UUIDs are deterministic per recipe;
/// `clean_recipes = true`.
pub fn crafting_data_packet() -> Vec<u8> {
    use protocol::packets::CraftingRecipe;
    let mut recipes: Vec<CraftingRecipe> = RECIPES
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
    for &(input_id, input_damage, out_id, out_damage, out_count) in FURNACE_RECIPES {
        let output = Item::new(out_id, out_damage, out_count);
        if input_damage < 0 {
            recipes.push(CraftingRecipe::Furnace { input_id, output });
        } else {
            recipes.push(CraftingRecipe::FurnaceData {
                input_id,
                input_damage: input_damage as i32,
                output,
            });
        }
    }
    protocol::packets::crafting_data_full(&recipes, true)
}
