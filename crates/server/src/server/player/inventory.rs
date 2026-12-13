//! Inventory, armor, hotbar, transactions, durability for `Player`.

use protocol::types::Item;

use super::{stack, Player};

const TRANSACTION_GROUP_TIMEOUT_SECS: f64 = 8.0;

/// Transaction slot-key base for the open container window. Player inventory
/// slots are `0..36`, armor `100..104`, so container slots live above that.
pub const CONTAINER_SLOT_BASE: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingInventoryTransaction {
    pub slot: usize,
    pub source_item: Item,
    pub target_item: Item,
}

/// Outcome of feeding one `ContainerSetSlot` into the pending transaction group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InventoryTransactionResult {
    /// Packet described the state the server already has; nothing to send.
    Unchanged,
    /// Group is still open; the client's remaining transactions are expected.
    Pending,
    /// Group executed; caller should confirm the new authoritative contents.
    Applied,
    /// Transaction or an expired group was discarded; resync the client.
    Rejected,
}

/// Creative inventory contents for protocol 113, generated from the pinned
/// 1.1.5 reference resources (see `vanilla_data.rs`).
pub fn creative_items() -> Vec<Item> {
    super::vanilla_data::CREATIVE_ITEMS.to_vec()
}

impl Player {
    /// Inventory slot linked to the held hotbar slot; `None` when the link is
    /// cleared (`-1`), matching PMMP's `getItemInHand()`.
    pub fn held_inventory_slot(&self) -> Option<usize> {
        let held = self.held_slot as usize;
        match self.hotbar.get(held).copied() {
            Some(mapped) if mapped >= 0 && (mapped as usize) < self.inventory.len() => {
                Some(mapped as usize)
            }
            _ => None,
        }
    }

    pub fn held_item(&self) -> Item {
        self.held_inventory_slot()
            .map(|slot| self.inventory[slot].clone())
            .unwrap_or(Item::AIR)
    }

    /// Put `item` into the first empty inventory slot.
    pub fn give_item(&mut self, item: Item) -> Option<usize> {
        let slot = self.inventory.iter().position(|s| s.is_air())?;
        self.inventory[slot] = item;
        Some(slot)
    }

    /// Whether the whole stack fits into existing stacks or empty slots.
    pub fn can_accept_item(&self, item: &Item) -> bool {
        if item.is_air() {
            return false;
        }
        let limit = stack::max_stack(item) as usize;
        let mut space = 0usize;
        for slot in &self.inventory {
            if slot.is_air() {
                space += limit;
            } else if slot.id == item.id && slot.damage == item.damage {
                space += limit.saturating_sub(slot.count as usize);
            }
            if space >= item.count as usize {
                return true;
            }
        }
        false
    }

    /// Atomically add a full stack. Returns `false` (and changes nothing) when
    /// the inventory cannot hold the whole stack.
    pub fn add_item(&mut self, item: Item) -> bool {
        if !self.can_accept_item(&item) {
            return false;
        }
        let limit = stack::max_stack(&item) as usize;
        let mut remaining = item.count as usize;
        for slot in self.inventory.iter_mut() {
            if remaining == 0 {
                break;
            }
            if !slot.is_air() && slot.id == item.id && slot.damage == item.damage {
                let take = limit.saturating_sub(slot.count as usize).min(remaining);
                slot.count += take as u8;
                remaining -= take;
            }
        }
        for slot in self.inventory.iter_mut() {
            if remaining == 0 {
                break;
            }
            if slot.is_air() {
                let take = limit.min(remaining);
                *slot = Item::new(item.id, item.damage, take as u8);
                remaining -= take;
            }
        }
        remaining == 0
    }

    pub fn count_items(&self, id: i32, damage: i16) -> u32 {
        self.inventory
            .iter()
            .filter(|s| !s.is_air() && s.id == id && s.damage == damage)
            .map(|s| s.count as u32)
            .sum()
    }

    /// Remove up to `count` matching items. Returns how many were removed.
    pub fn take_items(&mut self, id: i32, damage: i16, count: u32) -> u32 {
        let mut remaining = count;
        let mut taken = 0u32;
        for slot in self.inventory.iter_mut() {
            if remaining == 0 {
                break;
            }
            if slot.is_air() || slot.id != id || slot.damage != damage {
                continue;
            }
            let take = (slot.count as u32).min(remaining);
            slot.count -= take as u8;
            if slot.count == 0 {
                *slot = Item::AIR;
            }
            remaining -= take;
            taken += take;
        }
        taken
    }

    /// Count items by id across every damage variant.
    pub fn count_items_any(&self, id: i32) -> u32 {
        self.inventory
            .iter()
            .filter(|s| !s.is_air() && s.id == id)
            .map(|s| s.count as u32)
            .sum()
    }

    /// Remove items by id across every damage variant.
    pub fn take_items_any(&mut self, id: i32, count: u32) -> u32 {
        let mut remaining = count;
        let mut taken = 0u32;
        for slot in self.inventory.iter_mut() {
            if remaining == 0 {
                break;
            }
            if slot.is_air() || slot.id != id {
                continue;
            }
            let take = (slot.count as u32).min(remaining);
            slot.count -= take as u8;
            if slot.count == 0 {
                *slot = Item::AIR;
            }
            remaining -= take;
            taken += take;
        }
        taken
    }

    /// All non-air inventory stacks grouped as `(id, damage, count)`.
    pub fn item_totals(&self) -> Vec<(i32, i16, u32)> {
        let mut totals: Vec<(i32, i16, u32)> = Vec::new();
        for item in &self.inventory {
            if item.is_air() {
                continue;
            }
            match totals
                .iter_mut()
                .find(|(id, damage, _)| *id == item.id && *damage == item.damage)
            {
                Some(entry) => entry.2 += item.count as u32,
                None => totals.push((item.id, item.damage, item.count as u32)),
            }
        }
        totals
    }

    pub fn set_held_slot(&mut self, slot: u8) {
        self.held_slot = slot.min(8);
    }

    pub fn set_inventory_slot(&mut self, slot: usize, item: Item) -> bool {
        let Some(dst) = self.inventory.get_mut(slot) else {
            return false;
        };
        *dst = item;
        true
    }

    /// Queue a protocol `ContainerSetSlot` transaction, following PMMP's
    /// `SimpleTransactionGroup`: execute once source stacks still match and no
    /// net-new items would be created (creative players bypass the balance).
    pub fn apply_container_set_slot_transaction(
        &mut self,
        slot: usize,
        target: Item,
    ) -> InventoryTransactionResult {
        let Some(source) = self.inventory.get(slot).cloned() else {
            return InventoryTransactionResult::Rejected;
        };
        // Normalise count-zero stacks to air before comparing/storing.
        let target = if target.is_air() { Item::AIR } else { target };
        if !target.is_air()
            && (target.id <= 0
                || target.count > stack::max_stack(&target)
                || target.damage < 0
                || target.damage == i16::MAX)
        {
            // Invalid target cannot be part of any valid group.
            self.reset_inventory_transaction();
            return InventoryTransactionResult::Rejected;
        }
        if source == target {
            return InventoryTransactionResult::Unchanged;
        }

        let now = std::time::Instant::now();
        let mut expired = false;
        if let Some(started) = self.current_transaction_started {
            if now.duration_since(started).as_secs_f64() > TRANSACTION_GROUP_TIMEOUT_SECS {
                self.current_transaction.clear();
                expired = true;
            }
        }
        if self.current_transaction.is_empty() {
            self.current_transaction_started = Some(now);
        }

        // Latest transaction for a slot wins, as in a transaction group.
        self.current_transaction.retain(|tx| tx.slot != slot);
        self.current_transaction.push(PendingInventoryTransaction {
            slot,
            source_item: source,
            target_item: target,
        });

        if !self.can_execute_inventory_transaction(self.is_creative()) {
            if expired {
                // Do not carry half of an expired group into a fresh one.
                self.current_transaction.clear();
                self.current_transaction_started = None;
                return InventoryTransactionResult::Rejected;
            }
            return InventoryTransactionResult::Pending;
        }

        let transactions = std::mem::take(&mut self.current_transaction);
        self.current_transaction_started = None;
        self.commit_transactions(transactions);
        InventoryTransactionResult::Applied
    }

    /// Drop any half-finished transaction group. Returns `true` if one existed,
    /// so the caller can resynchronise the client's predicted state.
    pub fn reset_inventory_transaction(&mut self) -> bool {
        let had_pending = !self.current_transaction.is_empty();
        self.current_transaction.clear();
        self.current_transaction_started = None;
        had_pending
    }

    /// Feed a `ContainerSetSlot` for the currently open container window
    /// (chest minecart) into the same transaction group as the player
    /// inventory, so taking an item is atomic: the container slot is cleared
    /// only if the matching inventory slot receives it.
    pub fn apply_container_window_slot(
        &mut self,
        window_id: u8,
        slot: usize,
        target: Item,
    ) -> InventoryTransactionResult {
        let Some(window) = self.open_window.as_ref() else {
            return InventoryTransactionResult::Rejected;
        };
        if window.window_id != window_id {
            return InventoryTransactionResult::Rejected;
        }
        let Some(source) = window.slots.get(slot).cloned() else {
            return InventoryTransactionResult::Rejected;
        };
        let target = if target.is_air() { Item::AIR } else { target };
        if !target.is_air()
            && (target.id <= 0
                || target.count > stack::max_stack(&target)
                || target.damage < 0
                || target.damage == i16::MAX)
        {
            self.reset_inventory_transaction();
            return InventoryTransactionResult::Rejected;
        }
        if source == target {
            return InventoryTransactionResult::Unchanged;
        }

        let now = std::time::Instant::now();
        let mut expired = false;
        if let Some(started) = self.current_transaction_started {
            if now.duration_since(started).as_secs_f64() > TRANSACTION_GROUP_TIMEOUT_SECS {
                self.current_transaction.clear();
                expired = true;
            }
        }
        if self.current_transaction.is_empty() {
            self.current_transaction_started = Some(now);
        }

        let key = CONTAINER_SLOT_BASE + slot;
        self.current_transaction.retain(|tx| tx.slot != key);
        self.current_transaction.push(PendingInventoryTransaction {
            slot: key,
            source_item: source,
            target_item: target,
        });

        if !self.can_execute_mixed_transaction(self.is_creative()) {
            if expired {
                self.current_transaction.clear();
                self.current_transaction_started = None;
                return InventoryTransactionResult::Rejected;
            }
            return InventoryTransactionResult::Pending;
        }

        let transactions = std::mem::take(&mut self.current_transaction);
        self.current_transaction_started = None;
        self.commit_transactions(transactions);
        InventoryTransactionResult::Applied
    }

    /// Apply a validated transaction group to every inventory it touched.
    fn commit_transactions(&mut self, transactions: Vec<PendingInventoryTransaction>) {
        for tx in transactions {
            if tx.slot < 36 {
                if let Some(slot) = self.inventory.get_mut(tx.slot) {
                    *slot = tx.target_item;
                }
            } else if (100..104).contains(&tx.slot) {
                self.armor[tx.slot - 100] = tx.target_item;
            } else if tx.slot >= CONTAINER_SLOT_BASE {
                if let Some(window) = self.open_window.as_mut() {
                    if let Some(slot) = window.slots.get_mut(tx.slot - CONTAINER_SLOT_BASE) {
                        *slot = tx.target_item;
                    }
                }
            }
        }
    }

    /// Register an open container window. Only one window can be open at a time.
    pub fn open_container_window(
        &mut self,
        window_id: u8,
        owner: super::WindowOwner,
        window_type: u8,
        slots: Vec<Item>,
    ) -> bool {
        if self.open_window.is_some() {
            return false;
        }
        self.open_window = Some(super::OpenWindow {
            window_id,
            owner,
            window_type,
            slots,
        });
        true
    }

    /// Close `window_id` if it is the open one. Returns the container slots so
    /// the caller can persist them back to the owning entity.
    pub fn close_container_window(&mut self, window_id: u8) -> Option<Vec<Item>> {
        let is_open = self
            .open_window
            .as_ref()
            .is_some_and(|w| w.window_id == window_id);
        if !is_open {
            return None;
        }
        self.reset_inventory_transaction();
        self.open_window.take().map(|w| w.slots)
    }

    /// Apply an armor slot change (window 120, slots 0..3). Uses the same
    /// source/target validation as inventory transactions but against armor.
    pub fn apply_armor_slot_transaction(
        &mut self,
        slot: usize,
        target: Item,
    ) -> InventoryTransactionResult {
        let Some(source) = self.armor.get(slot).cloned() else {
            return InventoryTransactionResult::Rejected;
        };
        let target = if target.is_air() { Item::AIR } else { target };
        if !target.is_air()
            && (target.id <= 0
                || target.count > stack::max_stack(&target)
                || target.damage < 0
                || target.damage == i16::MAX)
        {
            self.reset_inventory_transaction();
            return InventoryTransactionResult::Rejected;
        }
        if source == target {
            return InventoryTransactionResult::Unchanged;
        }

        let now = std::time::Instant::now();
        let mut expired = false;
        if let Some(started) = self.current_transaction_started {
            if now.duration_since(started).as_secs_f64() > TRANSACTION_GROUP_TIMEOUT_SECS {
                self.current_transaction.clear();
                expired = true;
            }
        }
        if self.current_transaction.is_empty() {
            self.current_transaction_started = Some(now);
        }

        // Armor transactions participate in the same group model; use a distinct
        // slot key space above normal inventory slots.
        let key = 100 + slot;
        self.current_transaction.retain(|tx| tx.slot != key);
        self.current_transaction.push(PendingInventoryTransaction {
            slot: key,
            source_item: source,
            target_item: target,
        });

        if !self.can_execute_mixed_transaction(self.is_creative()) {
            if expired {
                self.current_transaction.clear();
                self.current_transaction_started = None;
                return InventoryTransactionResult::Rejected;
            }
            return InventoryTransactionResult::Pending;
        }

        let transactions = std::mem::take(&mut self.current_transaction);
        self.current_transaction_started = None;
        self.commit_transactions(transactions);
        InventoryTransactionResult::Applied
    }

    pub fn set_hotbar_slot(&mut self, hotbar: i32, inventory_slot: i32) {
        if !(0..9).contains(&hotbar) || !(-1..36).contains(&inventory_slot) {
            return;
        }
        let hotbar = hotbar as usize;
        if inventory_slot != -1 {
            if let Some(previous) = self
                .hotbar
                .iter()
                .position(|&mapped| mapped == inventory_slot)
            {
                if previous != hotbar {
                    self.hotbar[previous] = self.hotbar[hotbar];
                }
            }
        }
        self.hotbar[hotbar] = inventory_slot;
    }

    pub fn apply_tool_durability(
        &mut self,
        target: crate::blocks::BlockInfo,
    ) -> Option<(u8, Item)> {
        let slot = self.held_inventory_slot()?;
        let item = self.inventory[slot].clone();
        if item.is_air() {
            return None;
        }

        let tool = crate::blocks::ToolInfo::for_item(&item);
        if !tool.is_tool() {
            return None;
        }
        if item.damage < 0 {
            return None;
        }
        let max_durability = tool.max_durability()?;

        let matching = matches!(
            (target.tool_type, tool.kind),
            (
                crate::blocks::BlockTool::Pickaxe,
                crate::blocks::ToolKind::Pickaxe
            ) | (
                crate::blocks::BlockTool::Shovel,
                crate::blocks::ToolKind::Shovel
            ) | (crate::blocks::BlockTool::Axe, crate::blocks::ToolKind::Axe)
                | (
                    crate::blocks::BlockTool::Sword,
                    crate::blocks::ToolKind::Sword
                )
                | (
                    crate::blocks::BlockTool::Shears,
                    crate::blocks::ToolKind::Shears
                )
        );

        let cost = if matching || tool.kind == crate::blocks::ToolKind::Shears {
            1
        } else if !tool.is_shears && target.break_time(&item) > 0.0 {
            2
        } else {
            0
        };

        if cost == 0 {
            return None;
        }

        let new_damage = item.damage.saturating_add(cost as i16);
        let mut new_item = item;
        if new_damage >= max_durability as i16 {
            new_item = Item::AIR;
        } else {
            new_item.damage = new_damage;
        }

        if let Some(slot_ref) = self.inventory.get_mut(slot) {
            *slot_ref = new_item.clone();
        }
        Some((slot as u8, new_item))
    }
}
