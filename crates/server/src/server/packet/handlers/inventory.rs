use protocol::{packets, types::Item};
use std::net::SocketAddr;

use crate::server::Server;

impl Server {
    pub(super) fn handle_drop_item(&mut self, addr: SocketAddr, body: &[u8]) -> Result<(), String> {
        let i = packets::parse_drop_item(body).map_err(|e| e.to_string())?;
        let Some(p) = self.players.get(&addr) else {
            return Ok(());
        };
        if !p.is_spawned() || p.dead || i.item.is_air() || i.type_ > 1 {
            return Ok(());
        }

        let available = p.count_items(i.item.id, i.item.damage);
        if available == 0 {
            return Ok(());
        }
        let take = (i.item.count.max(1) as u32).min(available);
        let (x, y, z, yaw) = (p.x, p.eye_y() - 0.3, p.z, p.yaw);

        let Some(p) = self.players.get_mut(&addr) else {
            return Ok(());
        };
        let taken = p.take_items(i.item.id, i.item.damage, take);
        if taken == 0 {
            return Ok(());
        }
        let content = packets::container_set_content(0, p.entity_id, &p.inventory, &p.hotbar);

        // Throw the stack slightly in front of the player, like vanilla.
        let rad = yaw.to_radians();
        let (fx, fz) = (-rad.sin(), rad.cos());
        self.spawn_item_entity(
            Item::new(i.item.id, i.item.damage, taken as u8),
            x + fx * 0.3,
            y,
            z + fz * 0.3,
            fx * 0.25,
            0.15,
            fz * 0.25,
        );
        self.send_mcpe_one(addr, content);
        Ok(())
    }

    pub(super) fn handle_container_close(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_container_close(body).map_err(|e| e.to_string())?;
        self.send_mcpe_one(addr, packets::container_close(i.window_id));
        // Persist an open container window back to its entity before closing.
        let window_entity = self.players.get_mut(&addr).and_then(|p| {
            let entity_id = p
                .open_window
                .as_ref()
                .filter(|w| w.window_id == i.window_id)
                .map(|w| w.entity_unique_id);
            let slots = p.close_container_window(i.window_id);
            match (entity_id, slots) {
                (Some(entity_id), Some(slots)) => Some((entity_id, slots)),
                _ => None,
            }
        });
        if let Some((entity_id, slots)) = window_entity {
            self.entities.set_minecart_loot(entity_id, slots);
        }
        // Closing a window aborts any half-finished transaction group. If one
        // was pending, the client's predicted inventory is stale, so resend the
        // authoritative window-0 contents.
        if let Some(p) = self.players.get_mut(&addr) {
            if p.reset_inventory_transaction() {
                let sync = packets::container_set_content(0, p.entity_id, &p.inventory, &p.hotbar);
                self.send_mcpe_one(addr, sync);
            }
        }
        Ok(())
    }

    pub(super) fn handle_container_set_slot(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_container_set_slot(body).map_err(|e| e.to_string())?;
        let Some(p) = self.players.get_mut(&addr) else {
            return Ok(());
        };
        if !p.is_spawned() || p.dead {
            return Ok(());
        }
        // Inventory changes are never trusted from the wire. Window 0 goes
        // through a PMMP-style transaction group; the hotbar link window only
        // rewrites server-side mappings. `selectSlot`/`hotbarSlot` are ignored
        // for window 0, exactly like PMMP.
        let mut resync = false;
        let mut reset_transaction = false;
        let mut armor_applied: Option<(Vec<u8>, Vec<u8>)> = None;
        let mut container_sync: Option<(u8, i64, Vec<Item>)> = None;
        let open_window_id = p.open_window.as_ref().map(|w| w.window_id);
        match i.window_id {
            0 => {
                if !(0..36).contains(&i.slot) {
                    resync = true;
                    reset_transaction = true;
                } else {
                    use crate::server::player::InventoryTransactionResult::*;
                    match p.apply_container_set_slot_transaction(i.slot as usize, i.item) {
                        // Successful apply is silent like PMMP: the server state now
                        // matches the transaction, so resending full contents would
                        // only cause client-side flicker.
                        Unchanged | Pending | Applied => {}
                        Rejected => {
                            resync = true;
                            reset_transaction = true;
                        }
                    }
                }
            }
            // Armor inventory (ContainerIds::ARMOR = 120), slots 0..3.
            120 => {
                if !(0..4).contains(&i.slot) {
                    resync = true;
                    reset_transaction = true;
                } else {
                    use crate::server::player::InventoryTransactionResult::*;
                    match p.apply_armor_slot_transaction(i.slot as usize, i.item) {
                        Unchanged | Pending => {}
                        Applied => {
                            // Armor is authoritative; echo armor contents/equipment.
                            let armor_sync =
                                packets::container_set_content(120, p.entity_id, &p.armor, &[]);
                            let equip = packets::mob_armor_equipment(p.runtime_id, &p.armor);
                            armor_applied = Some((armor_sync, equip));
                        }
                        Rejected => {
                            resync = true;
                            reset_transaction = true;
                        }
                    }
                }
            }
            // ContainerIds::HOTBAR (PMMP 1.6 / protocol 113).
            122 => {
                if !(9..=44).contains(&i.slot) || !(0..9).contains(&i.hotbar_slot) {
                    resync = true;
                } else {
                    p.set_hotbar_slot(i.hotbar_slot, i.slot - 9);
                }
            }
            // Open container window (chest minecart).
            window if Some(window) == open_window_id => {
                let slot_count = p.open_window.as_ref().map_or(0, |w| w.slots.len());
                if !(0..slot_count).contains(&(i.slot as usize)) {
                    resync = true;
                    reset_transaction = true;
                } else {
                    use crate::server::player::InventoryTransactionResult::*;
                    let result =
                        p.apply_container_window_slot(window, i.slot as usize, i.item);
                    if matches!(result, Applied | Rejected) {
                        // The group may have changed both the container and the
                        // player inventory; echo the authoritative state.
                        resync = true;
                        container_sync = p.open_window.as_ref().map(|w| {
                            (w.window_id, w.entity_unique_id, w.slots.clone())
                        });
                    }
                    if result == Rejected {
                        reset_transaction = true;
                    }
                }
            }
            // Creative (121) and unknown windows: do not model as authoritative.
            _ => {
                resync = true;
                reset_transaction = true;
            }
        }
        if reset_transaction {
            p.reset_inventory_transaction();
        }
        let resync_inv = if resync {
            Some(packets::container_set_content(
                0,
                p.entity_id,
                &p.inventory,
                &p.hotbar,
            ))
        } else {
            None
        };
        let resync_armor = if resync && i.window_id == 120 {
            Some((
                packets::container_set_content(120, p.entity_id, &p.armor, &[]),
                packets::mob_armor_equipment(p.runtime_id, &p.armor),
            ))
        } else {
            None
        };
        let _ = p;

        if let Some((window_id, entity_id, slots)) = container_sync {
            self.entities.set_minecart_loot(entity_id, slots.clone());
            self.send_mcpe_one(
                addr,
                packets::container_set_content(window_id, entity_id, &slots, &[]),
            );
        }
        if let Some((armor_sync, equip)) = armor_applied {
            self.send_mcpe_one(addr, armor_sync);
            self.broadcast(&[equip], Some(addr));
        }
        if let Some(sync) = resync_inv {
            self.send_mcpe_one(addr, sync);
        }
        if let Some((armor_sync, equip)) = resync_armor {
            self.send_mcpe(addr, &[armor_sync, equip]);
        }
        Ok(())
    }

    pub(super) fn handle_mob_equipment(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_mob_equipment(body).map_err(|e| e.to_string())?;
        // `MobEquipment` selects a slot; it never authors an item. Match PMMP:
        // inventory slots 9..44 map to server slots 0..35, 255 means cleared,
        // values below 9 are invalid, and mismatches are resynchronised.
        let inventory_slot = if i.inventory_slot == 255 {
            None
        } else if i.inventory_slot < 9 {
            Some(u8::MAX)
        } else {
            Some(i.inventory_slot - 9)
        };
        let invalid_slot = inventory_slot == Some(u8::MAX)
            || inventory_slot.is_some_and(|slot| slot as usize >= 36);
        let (pkt, resync) = {
            let Some(p) = self.players.get_mut(&addr) else {
                return Ok(());
            };
            if !p.is_spawned() || p.dead || i.entity_runtime_id != p.runtime_id {
                return Ok(());
            }
            let valid = !invalid_slot
                && i.hotbar_slot <= 8
                && i.window_id == 0
                && inventory_slot.map_or(true, |slot| p.inventory[slot as usize] == i.item);
            if !valid {
                let sync = packets::container_set_content(0, p.entity_id, &p.inventory, &p.hotbar);
                (None, Some(sync))
            } else {
                p.set_held_slot(i.hotbar_slot);
                let server_slot = inventory_slot.map(i32::from).unwrap_or(-1);
                p.set_hotbar_slot(i.hotbar_slot as i32, server_slot);
                let held_item = inventory_slot
                    .map(|slot| p.inventory[slot as usize].clone())
                    .unwrap_or(protocol::types::Item::AIR);
                (
                    Some(packets::mob_equipment(
                        p.runtime_id,
                        &held_item,
                        inventory_slot.map_or(255, |slot| slot + 9),
                        i.hotbar_slot,
                        i.window_id,
                    )),
                    None,
                )
            }
        };
        if let Some(sync) = resync {
            self.send_mcpe_one(addr, sync);
        } else if let Some(pkt) = pkt {
            self.broadcast(&[pkt], Some(addr));
        }
        Ok(())
    }

    pub(super) fn handle_mob_armor_equipment(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_mob_armor_equipment(body).map_err(|e| e.to_string())?;
        let valid_items = i.slots.iter().all(|item| {
            item.is_air()
                || (item.id > 0 && item.damage >= 0 && item.damage != i16::MAX && item.count > 0)
        });
        let Some(p) = self.players.get(&addr) else {
            return Ok(());
        };
        if !p.is_spawned() || p.dead || i.entity_runtime_id != p.runtime_id || !valid_items {
            return Ok(());
        }
        // Armor is authoritative. If client reports something different, resync
        // server state instead of trusting it.
        if i.slots != p.armor {
            let pkt = packets::mob_armor_equipment(p.runtime_id, &p.armor);
            let armor_sync = packets::container_set_content(120, p.entity_id, &p.armor, &[]);
            self.send_mcpe(addr, &[pkt, armor_sync]);
        }
        Ok(())
    }
}
