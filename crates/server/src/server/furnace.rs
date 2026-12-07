//! Furnace mechanics: fuel burn, smelting and window progress (protocol 113).
//!
//! Slots live in the world's persisted block-entity store
//! (`[input, fuel, output]`); the volatile burn/cook counters live on the
//! server. A furnace is ticked while it burns or while it can smelt, and the
//! owning window receives `ContainerSetData` property updates (0 = smelting,
//! 1 = fire icon), matching the 1.1.5 reference server.

use protocol::{packets, types::Item};
use std::net::SocketAddr;

use crate::blocks::ids;
use crate::server::player::WindowOwner;
use crate::server::Server;

/// Furnace inventory slot indices (`FurnaceInventory` in the reference).
pub const FURNACE_INPUT_SLOT: usize = 0;
pub const FURNACE_FUEL_SLOT: usize = 1;
pub const FURNACE_OUTPUT_SLOT: usize = 2;
/// Slots in a furnace window.
pub const FURNACE_SLOTS: usize = 3;
/// `InventoryNetworkIds::FURNACE`.
pub const FURNACE_WINDOW_TYPE: u8 = 2;
/// Ticks to smelt one item.
pub const SMELT_TICKS: i16 = 200;
/// Maximum stack in a furnace output slot.
const MAX_STACK: u8 = 64;

/// Volatile furnace counters, persisted only in memory for now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FurnaceState {
    pub burn_time: i16,
    pub max_burn_time: i16,
    pub cook_time: i16,
}

impl FurnaceState {
    /// Fire-icon progress (0..200) shown through `ContainerSetData` property 1.
    pub fn burn_ticks(&self) -> i32 {
        if self.max_burn_time <= 0 || self.burn_time <= 0 {
            return 0;
        }
        ((self.burn_time as f32 / self.max_burn_time as f32) * SMELT_TICKS as f32).ceil() as i32
    }
}

/// Fuel durations from the 1.1.5 reference `Fuel` table.
pub static FUEL_TIMES: &[(i32, i16)] = &[
    (263, 1600),  // coal
    (173, 16000), // coal block
    (17, 300),    // log
    (5, 300),     // planks
    (6, 100),     // sapling
    (271, 200),   // wooden axe
    (270, 200),   // wooden pickaxe
    (268, 200),   // wooden sword
    (269, 200),   // wooden shovel
    (290, 200),   // wooden hoe
    (72, 300),    // wooden pressure plate
    (280, 100),   // stick
    (85, 300),    // fence
    (107, 300),   // fence gate
    (183, 300),   // spruce fence gate
    (184, 300),   // birch fence gate
    (185, 300),   // jungle fence gate
    (186, 300),   // acacia fence gate
    (187, 300),   // dark oak fence gate
    (53, 300),    // wooden stairs
    (134, 300),   // spruce stairs
    (135, 300),   // birch stairs
    (136, 300),   // jungle stairs
    (96, 300),    // trapdoor
    (58, 300),    // crafting table
    (25, 300),    // noteblock
    (47, 300),    // bookshelf
    (54, 300),    // chest
    (146, 300),   // trapped chest
    (151, 300),   // daylight sensor
    (369, 2400),  // blaze rod
];

/// Bucket id and the lava damage value that burns as fuel.
const BUCKET_ID: i32 = 325;
const LAVA_BUCKET_DAMAGE: i16 = 10;
const LAVA_BUCKET_BURN_TICKS: i16 = 20000;

/// Burn duration for a fuel stack, or `None` when it is not fuel.
pub fn fuel_time(item: &Item) -> Option<i16> {
    if item.is_air() || item.count == 0 {
        return None;
    }
    if item.id == BUCKET_ID {
        return (item.damage == LAVA_BUCKET_DAMAGE).then_some(LAVA_BUCKET_BURN_TICKS);
    }
    FUEL_TIMES
        .iter()
        .find(|(id, _)| *id == item.id)
        .map(|(_, ticks)| *ticks)
}

/// Result produced by smelting `input`, from the authoritative recipe table.
pub fn smelt_result(input: &Item) -> Option<Item> {
    if input.is_air() {
        return None;
    }
    use crate::server::player::crafting::FURNACE_RECIPES;
    let exact = FURNACE_RECIPES
        .iter()
        .find(|r| r.0 == input.id && r.1 >= 0 && r.1 == input.damage);
    let wildcard = FURNACE_RECIPES.iter().find(|r| r.0 == input.id && r.1 < 0);
    exact
        .or(wildcard)
        .map(|&(_, _, out_id, out_damage, out_count)| Item::new(out_id, out_damage, out_count))
}

/// Whether `output` can accept `result` without losing items.
fn output_accepts(output: &Item, result: &Item) -> bool {
    if output.is_air() {
        return true;
    }
    output.id == result.id
        && output.damage == result.damage
        && output.nbt == result.nbt
        && output.count.saturating_add(result.count) <= MAX_STACK
}

/// Whether the current slots allow at least one smelt.
pub fn can_smelt(slots: &[Item; FURNACE_SLOTS]) -> bool {
    let Some(result) = smelt_result(&slots[FURNACE_INPUT_SLOT]) else {
        return false;
    };
    output_accepts(&slots[FURNACE_OUTPUT_SLOT], &result)
}

/// Whether the furnace has work to do that justifies keeping it active.
fn wants_tick(state: &FurnaceState, slots: &[Item; FURNACE_SLOTS]) -> bool {
    state.burn_time > 0 || (can_smelt(slots) && fuel_time(&slots[FURNACE_FUEL_SLOT]).is_some())
}

/// Outcome of one furnace tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FurnaceTick {
    /// Slot contents changed and must be written back/synchronised.
    pub slots_changed: bool,
    /// Block should switch to the lit furnace (`true`) or back (`false`).
    pub lit_changed: Option<bool>,
}

/// Advance one furnace tick. Pure function: the caller persists slots and
/// applies the lit block state.
pub fn tick_furnace(state: &mut FurnaceState, slots: &mut [Item; FURNACE_SLOTS]) -> FurnaceTick {
    let mut out = FurnaceTick::default();
    let smelt = if can_smelt(slots) {
        smelt_result(&slots[FURNACE_INPUT_SLOT])
    } else {
        None
    };

    // Start burning when idle and there is something to smelt.
    if state.burn_time <= 0 {
        if let (Some(_), Some(burn)) = (smelt.as_ref(), fuel_time(&slots[FURNACE_FUEL_SLOT])) {
            state.burn_time = burn;
            state.max_burn_time = burn;
            state.cook_time = 0;
            out.lit_changed = Some(true);
            let fuel = &mut slots[FURNACE_FUEL_SLOT];
            if fuel.id == BUCKET_ID && fuel.damage == LAVA_BUCKET_DAMAGE {
                // Lava bucket leaves an empty bucket behind.
                *fuel = Item::new(BUCKET_ID, 0, 1);
            } else {
                fuel.count = fuel.count.saturating_sub(1);
                if fuel.count == 0 {
                    *fuel = Item::AIR;
                }
            }
            out.slots_changed = true;
        }
    }

    if state.burn_time > 0 {
        state.burn_time -= 1;
        if let Some(result) = smelt {
            state.cook_time += 1;
            if state.cook_time >= SMELT_TICKS {
                let output = &mut slots[FURNACE_OUTPUT_SLOT];
                if output.is_air() {
                    *output = result;
                } else {
                    output.count = output.count.saturating_add(result.count);
                }
                let input = &mut slots[FURNACE_INPUT_SLOT];
                input.count = input.count.saturating_sub(1);
                if input.count == 0 {
                    *input = Item::AIR;
                }
                state.cook_time -= SMELT_TICKS;
                out.slots_changed = true;
            }
        } else if state.burn_time <= 0 {
            state.burn_time = 0;
            state.cook_time = 0;
            state.max_burn_time = 0;
            out.lit_changed = Some(false);
        } else {
            state.cook_time = 0;
        }
    } else if state.max_burn_time > 0 {
        state.burn_time = 0;
        state.cook_time = 0;
        state.max_burn_time = 0;
        out.lit_changed = Some(false);
    }

    out
}

impl Server {
    /// Keep a furnace ticking (called when its window opens or changes).
    pub(crate) fn activate_furnace(&mut self, pos: (i32, i32, i32)) {
        self.active_furnaces.insert(pos);
    }

    /// Forget all state for a furnace (block broken or replaced).
    pub(crate) fn remove_furnace(&mut self, pos: (i32, i32, i32)) {
        self.active_furnaces.remove(&pos);
        self.furnaces.remove(&pos);
    }

    /// Tick every active furnace: burn fuel, smelt, sync windows and lit state.
    pub(crate) fn tick_furnaces(&mut self) {
        if self.active_furnaces.is_empty() {
            return;
        }
        let _prof = crate::profiler::scope("server.tick_furnaces");
        let positions: Vec<(i32, i32, i32)> = self.active_furnaces.iter().copied().collect();
        for pos in positions {
            self.tick_furnace_at(pos);
        }
    }

    fn tick_furnace_at(&mut self, pos: (i32, i32, i32)) {
        let (block_id, _meta) = self.world.peek_block(pos.0, pos.1, pos.2);
        if block_id != ids::FURNACE && block_id != ids::LIT_FURNACE {
            self.remove_furnace(pos);
            return;
        }

        let mut slots: [Item; FURNACE_SLOTS] = match self.world.block_entity(pos) {
            Some(items) => {
                let mut slots = [Item::AIR; FURNACE_SLOTS];
                for (dst, src) in slots.iter_mut().zip(items.iter()) {
                    *dst = src.clone();
                }
                slots
            }
            None => [Item::AIR; FURNACE_SLOTS],
        };
        let mut state = self.furnaces.get(&pos).copied().unwrap_or_default();
        let before = slots.clone();
        let out = tick_furnace(&mut state, &mut slots);

        if out.slots_changed {
            self.world.set_block_entity(pos, slots.to_vec());
        }
        if let Some(lit) = out.lit_changed {
            self.set_furnace_lit(pos, lit);
        }
        if state == FurnaceState::default() {
            self.furnaces.remove(&pos);
        } else {
            self.furnaces.insert(pos, state);
        }

        self.sync_furnace_window(pos, &slots, &state, before != slots);

        if !wants_tick(&state, &slots) {
            self.active_furnaces.remove(&pos);
        }
    }

    /// Switch the furnace block between its idle and lit variants.
    fn set_furnace_lit(&mut self, pos: (i32, i32, i32), lit: bool) {
        let (id, meta) = self.world.get_block(pos.0, pos.1, pos.2);
        if id != ids::FURNACE && id != ids::LIT_FURNACE {
            return;
        }
        let target = if lit { ids::LIT_FURNACE } else { ids::FURNACE };
        if id == target {
            return;
        }
        self.world.set_block(pos.0, pos.1, pos.2, target, meta);
        self.broadcast_block_update_with_neighbors(pos.0, pos.1, pos.2);
    }

    /// Push slot/progress changes to every player that has this furnace open.
    fn sync_furnace_window(
        &mut self,
        pos: (i32, i32, i32),
        slots: &[Item; FURNACE_SLOTS],
        state: &FurnaceState,
        slots_changed: bool,
    ) {
        let viewers: Vec<SocketAddr> = self
            .players
            .iter()
            .filter(|(_, p)| {
                p.open_window.as_ref().is_some_and(|w| {
                    w.owner == WindowOwner::Block(pos) && w.window_type == FURNACE_WINDOW_TYPE
                })
            })
            .map(|(addr, _)| *addr)
            .collect();
        if viewers.is_empty() {
            return;
        }
        for addr in viewers {
            let mut progress = Vec::with_capacity(3);
            let content = {
                let Some(p) = self.players.get_mut(&addr) else {
                    continue;
                };
                let Some(window) = p.open_window.as_mut() else {
                    continue;
                };
                progress.push(packets::container_set_data(
                    window.window_id,
                    0,
                    state.cook_time as i32,
                ));
                progress.push(packets::container_set_data(
                    window.window_id,
                    1,
                    state.burn_ticks(),
                ));
                let mut content = None;
                if slots_changed && window.slots.as_slice() != &slots[..] {
                    window.slots = slots.to_vec();
                    content = Some(packets::container_set_content(
                        window.window_id,
                        p.entity_id,
                        &window.slots,
                        &[],
                    ));
                }
                content
            };
            if let Some(content) = content {
                progress.push(content);
            }
            self.send_mcpe(addr, &progress);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots(input: Item, fuel: Item, output: Item) -> [Item; FURNACE_SLOTS] {
        [input, fuel, output]
    }

    #[test]
    fn fuel_table_matches_reference() {
        assert_eq!(fuel_time(&Item::new(263, 0, 1)), Some(1600));
        assert_eq!(fuel_time(&Item::new(17, 2, 1)), Some(300));
        assert_eq!(fuel_time(&Item::new(325, 10, 1)), Some(20000));
        assert_eq!(fuel_time(&Item::new(325, 0, 1)), None);
        assert_eq!(fuel_time(&Item::new(1, 0, 1)), None);
        assert_eq!(fuel_time(&Item::AIR), None);
    }

    #[test]
    fn smelting_consumes_input_and_produces_output() {
        let mut state = FurnaceState::default();
        let mut s = slots(Item::new(15, 0, 2), Item::new(263, 0, 1), Item::AIR);
        // Coal burns for 1600 ticks; one item takes 200.
        let mut produced = 0;
        for _ in 0..400 {
            let out = tick_furnace(&mut state, &mut s);
            if out.slots_changed && s[FURNACE_OUTPUT_SLOT].count > produced {
                produced = s[FURNACE_OUTPUT_SLOT].count;
            }
        }
        assert_eq!(s[FURNACE_INPUT_SLOT], Item::AIR);
        assert_eq!(s[FURNACE_OUTPUT_SLOT], Item::new(265, 0, 2)); // iron ingot
        assert_eq!(state.burn_time, 1600 - 400);
    }

    #[test]
    fn no_fuel_means_no_smelting() {
        let mut state = FurnaceState::default();
        let mut s = slots(Item::new(15, 0, 1), Item::AIR, Item::AIR);
        for _ in 0..300 {
            tick_furnace(&mut state, &mut s);
        }
        assert_eq!(s[FURNACE_INPUT_SLOT], Item::new(15, 0, 1));
        assert_eq!(s[FURNACE_OUTPUT_SLOT], Item::AIR);
        assert_eq!(state, FurnaceState::default());
    }

    #[test]
    fn full_output_stack_stops_smelting() {
        let mut state = FurnaceState::default();
        let mut s = slots(
            Item::new(15, 0, 2),
            Item::new(263, 0, 1),
            Item::new(265, 0, 64),
        );
        for _ in 0..300 {
            tick_furnace(&mut state, &mut s);
        }
        assert_eq!(s[FURNACE_INPUT_SLOT], Item::new(15, 0, 2));
        assert_eq!(s[FURNACE_FUEL_SLOT], Item::new(263, 0, 1));
        assert_eq!(s[FURNACE_OUTPUT_SLOT].count, 64);
    }

    #[test]
    fn lava_bucket_leaves_an_empty_bucket() {
        let mut state = FurnaceState::default();
        let mut s = slots(Item::new(15, 0, 1), Item::new(325, 10, 1), Item::AIR);
        let out = tick_furnace(&mut state, &mut s);
        assert_eq!(out.lit_changed, Some(true));
        assert_eq!(s[FURNACE_FUEL_SLOT], Item::new(325, 0, 1));
        assert_eq!(state.burn_time, LAVA_BUCKET_BURN_TICKS - 1);
    }

    #[test]
    fn burn_icon_is_scaled_to_200() {
        let state = FurnaceState {
            burn_time: 800,
            max_burn_time: 1600,
            cook_time: 0,
        };
        assert_eq!(state.burn_ticks(), 100);
        assert_eq!(FurnaceState::default().burn_ticks(), 0);
    }

    #[test]
    fn furnace_goes_out_when_idle() {
        let mut state = FurnaceState {
            burn_time: 1,
            max_burn_time: 1600,
            cook_time: 0,
        };
        let mut s = slots(Item::AIR, Item::AIR, Item::AIR);
        let out = tick_furnace(&mut state, &mut s);
        assert_eq!(out.lit_changed, Some(false));
        assert_eq!(state.burn_time, 0);
        assert!(!wants_tick(&state, &s));
    }
}
