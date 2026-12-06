//! Inbound packets that need a small server-side action or validation.
//!
//! Every protocol-113 client packet is parsed completely in `protocol::packets`
//! before it reaches this module. The handlers below either apply the decoded
//! data to server state, answer the client where protocol 113 expects a reply,
//! or reject data that the client is not allowed to author.

use protocol::{packets, types::Item};
use std::net::SocketAddr;
use tracing::debug;

use crate::server::{CommandBlockState, Server};
use crate::world::{BLOCK_AIR, MAX_BLOCK_COORD, WORLD_HEIGHT};

// Send authoritative state + re-evaluate neighbours (vanilla UpdateBlock flags).
const UPDATE_BLOCK_FLAGS: u32 = packets::UPDATE_BLOCK_FLAG_ALL;
const BLOCK_CENTER_OFFSET: f32 = 0.5;
const MAX_BLOCK_ENTITY_BYTES: usize = 8 * 1024;
const MAX_BLOCK_ENTITY_DISTANCE_SQ: f32 = 100.0 * 100.0;
const MAX_COMMAND_LENGTH: usize = 4096;
const MAX_COMMAND_OUTPUT_LENGTH: usize = 4096;
const MAX_COMMAND_NAME_LENGTH: usize = 64;
const MAX_RESOURCE_PACK_ID_LENGTH: usize = 128;
const MAX_RESOURCE_PACK_CHUNK_INDEX: i32 = 4096;
const MAX_PURCHASE_RECEIPT_LENGTH: usize = 4096;
const RESOURCE_PACK_CHUNK_SIZE: i64 = 1_048_576;
const COMMAND_BLOCK_MODE_IMPULSE: u32 = 0;
const COMMAND_BLOCK_MODE_CHAIN: u32 = 1;
const COMMAND_BLOCK_MODE_REPEATING: u32 = 2;

fn block_in_world(pos: (i32, i32, i32)) -> bool {
    let (x, y, z) = pos;
    (0..WORLD_HEIGHT).contains(&y)
        && (-MAX_BLOCK_COORD..=MAX_BLOCK_COORD).contains(&x)
        && (-MAX_BLOCK_COORD..=MAX_BLOCK_COORD).contains(&z)
}

impl Server {
    /// `SetPlayerGameType`.
    ///
    /// Operators may change their own gamemode from the client. For everybody
    /// else (or for an out-of-range value) the server re-sends its authoritative
    /// mode and adventure settings, matching PocketMine's desync correction.
    pub(super) fn handle_set_player_game_type(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let requested = packets::parse_set_player_game_type(body).map_err(|e| e.to_string())?;
        let (mode, settings, resend) = {
            let Some(player) = self.players.get_mut(&addr) else {
                return Ok(());
            };
            if player.is_op {
                player.set_gamemode(requested);
            }
            (
                player.gamemode,
                player.adventure_settings_packet(),
                player.gamemode != requested,
            )
        };

        if resend {
            self.send_mcpe(addr, &[packets::set_player_game_type(mode), settings]);
        }
        Ok(())
    }

    /// `RiderJump`: the client's jump strength for the mount it is riding.
    pub(super) fn handle_rider_jump(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_rider_jump(body).map_err(|e| e.to_string())?;
        if i.unknown < 0 || i.unknown > 100 {
            return Ok(());
        }
        let Some(player) = self.players.get_mut(&addr) else {
            return Ok(());
        };
        if !player.is_spawned() || player.dead || player.riding_runtime_id == 0 {
            return Ok(());
        }
        // Vehicle physics are not simulated yet, but the input is retained so
        // future mount handling has the client's jump request.
        player.jumping = true;
        Ok(())
    }

    /// `BlockPickRequest`: creative clients ask the server to copy the targeted
    /// block (including block-entity data) into a hotbar slot.
    pub(super) fn handle_block_pick_request(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_block_pick_request(body).map_err(|e| e.to_string())?;
        if i.hotbar_slot > 8 || !block_in_world(i.position) {
            return Ok(());
        }
        let Some(player) = self.players.get(&addr) else {
            return Ok(());
        };
        if !player.is_spawned() || player.dead || !player.is_creative() {
            return Ok(());
        }
        let (x, y, z) = i.position;
        let (block_id, block_data) = self.world.get_block(x, y, z);
        if block_id == BLOCK_AIR {
            return Ok(());
        }
        let item = Item::new(block_id as i32, block_data as i16, 1);
        let slot = i.hotbar_slot as usize;
        let Some(player) = self.players.get_mut(&addr) else {
            return Ok(());
        };
        player.set_inventory_slot(slot, item.clone());
        player.set_held_slot(i.hotbar_slot);
        player.set_hotbar_slot(i.hotbar_slot as i32, slot as i32);
        let pkt =
            packets::container_set_slot(0, slot as i32, i.hotbar_slot as i32, &item, slot as i32);
        self.send_mcpe_one(addr, pkt);
        Ok(())
    }

    /// `EntityFall`: landing notification. The server-tracked fall distance is
    /// authoritative; this packet is used as a landing trigger and then cleared.
    pub(super) fn handle_entity_fall(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_entity_fall(body).map_err(|e| e.to_string())?;
        if !i.fall_distance.is_finite() || i.fall_distance < 0.0 {
            return Ok(());
        }
        debug!(
            %addr,
            client_distance = i.fall_distance,
            unknown = i.unknown,
            "entity fall"
        );
        let (server_distance, can_fall) = {
            let Some(player) = self.players.get(&addr) else {
                return Ok(());
            };
            if !player.is_spawned() || player.dead || i.entity_runtime_id != player.runtime_id {
                return Ok(());
            }
            (
                player.fall_distance,
                player.is_survival() || player.gamemode == 2,
            )
        };
        if let Some(player) = self.players.get_mut(&addr) {
            player.fall_distance = 0.0;
        }
        if can_fall {
            let damage = crate::server::player::fall_damage(server_distance);
            if damage > 0 {
                self.damage_player(addr, damage);
            }
        }
        Ok(())
    }

    /// `PlayerInput`: vehicle/minecart motion plus jumping and sneaking state.
    pub(super) fn handle_player_input(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_player_input(body).map_err(|e| e.to_string())?;
        if !i.motion_x.is_finite() || !i.motion_y.is_finite() {
            return Ok(());
        }
        let motion_x = i.motion_x.clamp(-1.0, 1.0);
        let motion_y = i.motion_y.clamp(-1.0, 1.0);
        let metadata_packet = {
            let Some(player) = self.players.get_mut(&addr) else {
                return Ok(());
            };
            if !player.is_spawned() || player.dead {
                return Ok(());
            }
            let sneaking_changed = player.sneaking != i.sneaking;
            player.input_motion = (motion_x, motion_y);
            player.jumping = i.jumping;
            player.sneaking = i.sneaking;
            if sneaking_changed {
                Some(packets::set_entity_data(
                    player.runtime_id,
                    &player.metadata(),
                ))
            } else {
                None
            }
        };
        if let Some(pkt) = metadata_packet {
            self.broadcast(&[pkt], None);
        }
        Ok(())
    }

    /// `MapInfoRequest`: protocol 113 expects a `ClientboundMapItemData` reply.
    /// No map storage exists yet, so answer with an empty map frame.
    pub(super) fn handle_map_info_request(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_map_info_request(body).map_err(|e| e.to_string())?;
        if !(0..=i32::MAX as i64).contains(&i.map_id) {
            return Ok(());
        }
        let Some(player) = self.players.get(&addr) else {
            return Ok(());
        };
        if !player.is_spawned() || player.dead {
            return Ok(());
        }
        let pkt = packets::clientbound_map_item_data(i.map_id as i32, &[]);
        self.send_mcpe_one(addr, pkt);
        Ok(())
    }

    /// `ItemFrameDropItem`: remove the frame's stored contents/block.
    pub(super) fn handle_item_frame_drop_item(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_item_frame_drop_item(body).map_err(|e| e.to_string())?;
        if !block_in_world(i.position) {
            return Ok(());
        }
        let Some(player) = self.players.get(&addr) else {
            return Ok(());
        };
        if !player.is_spawned() || player.dead || player.is_spectator() {
            return Ok(());
        }
        let (x, y, z) = i.position;
        let (block_id, block_data) = self.world.get_block(x, y, z);
        if crate::blocks::block_name(block_id, block_data) != "item_frame" {
            return Ok(());
        }
        self.block_entities.remove(&i.position);
        self.world.set_block(x, y, z, BLOCK_AIR, 0);
        self.broadcast_chunk(
            &[packets::update_block(
                x,
                y,
                z,
                BLOCK_AIR as u32,
                0,
                UPDATE_BLOCK_FLAGS,
            )],
            (x >> 4, z >> 4),
            None,
        );
        Ok(())
    }

    /// `ResourcePackChunkRequest`: answer with the requested chunk if we host
    /// packs. No packs are advertised, so an empty chunk is returned to let a
    /// waiting client finish instead of hanging.
    pub(super) fn handle_resource_pack_chunk_request(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_resource_pack_chunk_request(body).map_err(|e| e.to_string())?;
        if i.pack_id.len() > MAX_RESOURCE_PACK_ID_LENGTH
            || !(0..=MAX_RESOURCE_PACK_CHUNK_INDEX).contains(&i.chunk_index)
        {
            return Ok(());
        }
        let progress = RESOURCE_PACK_CHUNK_SIZE.saturating_mul(i.chunk_index as i64);
        let pkt = packets::resource_pack_chunk_data(&i.pack_id, i.chunk_index, progress, &[]);
        self.send_mcpe_one(addr, pkt);
        Ok(())
    }

    /// `CraftingEvent`: protocol 113 sends the full input/output grid. There is
    /// no authoritative recipe table yet, so validate that the client actually
    /// owns the ingredients and then resynchronise the inventory. Never trust
    /// the client-selected result item (that would allow item duplication).
    pub(super) fn handle_crafting_event(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_crafting_event(body).map_err(|e| e.to_string())?;
        let (sync, crafted) = {
            let Some(player) = self.players.get_mut(&addr) else {
                return Ok(());
            };
            if !player.is_spawned() || player.dead || i.window_id != 0 {
                return Ok(());
            }
            let recipe = Self::match_crafting_recipe(&i.input, &i.output);
            let crafted = recipe.is_some_and(|(ingredients, result)| {
                let enough = ingredients
                    .iter()
                    .all(|(id, damage, count)| player.count_items(*id, *damage) >= *count);
                if !enough {
                    return false;
                }
                for &(id, damage, count) in &ingredients {
                    player.take_items(id, damage, count);
                }
                if player.add_item(result.clone()) {
                    true
                } else {
                    // The ingredient removal and result insertion form one
                    // atomic operation from the client's point of view.
                    for &(id, damage, count) in &ingredients {
                        let _ = player.add_item(Item::new(id, damage, count as u8));
                    }
                    false
                }
            });
            (
                packets::container_set_content(
                    0,
                    player.entity_id,
                    &player.inventory,
                    &player.hotbar,
                ),
                crafted,
            )
        };
        debug!(
            %addr,
            window = i.window_id,
            recipe_type = i.recipe_type,
            recipe_id = ?i.recipe_id,
            inputs = i.input.len(),
            outputs = i.output.len(),
            crafted,
            "crafting event"
        );
        self.send_mcpe_one(addr, sync);
        Ok(())
    }

    fn match_crafting_recipe(
        input: &[Item],
        output: &[Item],
    ) -> Option<(Vec<(i32, i16, u32)>, Item)> {
        let candidates: &[(i32, i16, u32, i32, i16, u8)] = &[
            (17, 0, 1, 5, 0, 4),
            (5, 0, 2, 280, 0, 4),
            (5, 0, 4, 58, 0, 1),
        ];
        let mut supplied = Vec::new();
        for item in input {
            if item.is_air() {
                continue;
            }
            let entry = supplied
                .iter_mut()
                .find(|(id, damage, _)| *id == item.id && *damage == item.damage);
            if let Some((_, _, count)) = entry {
                *count += item.count.max(1) as u32;
            } else {
                supplied.push((item.id, item.damage, item.count.max(1) as u32));
            }
        }
        for &(id, damage, needed, out_id, out_damage, out_count) in candidates {
            if supplied != vec![(id, damage, needed)] {
                continue;
            }
            if output.len() != 1
                || output[0].id != out_id
                || output[0].damage != out_damage
                || output[0].count != out_count
            {
                continue;
            }
            return Some((
                vec![(id, damage, needed)],
                Item::new(out_id, out_damage, out_count),
            ));
        }
        None
    }

    /// `PurchaseReceipt`: store purchases are not implemented. Validate and log
    /// instead of silently discarding the decoded receipts.
    pub(super) fn handle_purchase_receipt(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_purchase_receipt(body).map_err(|e| e.to_string())?;
        let Some(player) = self.players.get(&addr) else {
            return Ok(());
        };
        if !player.is_spawned() {
            return Ok(());
        }
        // Store purchases are not implemented. Validate every receipt
        // individually rather than trusting a count-only summary; no entitlement
        // is created from client-authored data.
        let mut seen = std::collections::HashSet::new();
        for receipt in &i.receipts {
            if receipt.is_empty()
                || receipt.len() > MAX_PURCHASE_RECEIPT_LENGTH
                || !seen.insert(receipt)
            {
                debug!(%addr, receipt_len = receipt.len(), "rejected invalid purchase receipt");
                return Ok(());
            }
        }
        debug!(%addr, receipts = i.receipts.len(), "purchase receipt received");
        Ok(())
    }

    /// `InventoryAction`: `ACTION_GIVE_ITEM` and `ACTION_ENCHANT_ITEM` are both
    /// client-authored item changes. Validate the item and resynchronise so the
    /// server inventory stays authoritative (enchantments are not modelled yet).
    pub(super) fn handle_inventory_action(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_inventory_action(body).map_err(|e| e.to_string())?;
        let sync = {
            let Some(player) = self.players.get(&addr) else {
                return Ok(());
            };
            if !player.is_spawned() || player.dead {
                return Ok(());
            }
            let valid_action = matches!(i.action_id, 0 | 2);
            let valid_item =
                i.item.is_air() || (i.item.id > 0 && i.item.damage >= 0 && i.item.count <= 64);
            let valid_enchantment =
                (0..=255).contains(&i.enchantment_id) && (0..=255).contains(&i.enchantment_level);
            debug!(
                %addr,
                action = i.action_id,
                item = i.item.id,
                damage = i.item.damage,
                count = i.item.count,
                enchantment = i.enchantment_id,
                level = i.enchantment_level,
                valid_action,
                valid_item,
                valid_enchantment,
                "rejected client-authored inventory action"
            );
            packets::container_set_content(0, player.entity_id, &player.inventory, &player.hotbar)
        };
        self.send_mcpe_one(addr, sync);
        Ok(())
    }

    /// `CommandBlockUpdate`: operators may edit command blocks. The state is
    /// retained per block position and the block type is applied to the world.
    pub(super) fn handle_command_block_update(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_command_block_update(body).map_err(|e| e.to_string())?;
        if i.command.len() > MAX_COMMAND_LENGTH
            || i.last_output.len() > MAX_COMMAND_OUTPUT_LENGTH
            || i.name.len() > MAX_COMMAND_NAME_LENGTH
            || i.mode
                .is_some_and(|mode| mode > COMMAND_BLOCK_MODE_REPEATING)
        {
            return Ok(());
        }
        let Some(player) = self.players.get(&addr) else {
            return Ok(());
        };
        if !player.is_spawned()
            || player.dead
            || !(player.is_op
                || player.has_permission("commandblock")
                || player.has_permission("purelegacy.commandblock"))
        {
            return Ok(());
        }

        if !i.is_block {
            debug!(
                %addr,
                minecart = i.minecart_runtime_id.unwrap_or(0),
                "command block minecart edit received (no minecart entities)"
            );
            return Ok(());
        }

        let Some(position) = i.position else {
            return Ok(());
        };
        if !block_in_world(position) {
            return Ok(());
        }
        let state = CommandBlockState {
            is_block: true,
            position: Some(position),
            mode: i.mode,
            redstone_mode: i.redstone_mode,
            conditional: i.conditional,
            minecart_runtime_id: None,
            command: i.command,
            last_output: i.last_output,
            name: i.name,
            track_output: i.track_output,
        };
        let block_id = match i.mode.unwrap_or(COMMAND_BLOCK_MODE_IMPULSE) {
            COMMAND_BLOCK_MODE_CHAIN => crate::blocks::ids::CHAIN_COMMAND_BLOCK,
            COMMAND_BLOCK_MODE_REPEATING => crate::blocks::ids::REPEATING_COMMAND_BLOCK,
            _ => crate::blocks::ids::COMMAND_BLOCK,
        };
        let (x, y, z) = position;
        self.world.set_block(x, y, z, block_id, 0);
        self.command_blocks.insert(position, state);
        self.broadcast_chunk(
            &[packets::update_block(
                x,
                y,
                z,
                block_id as u32,
                0,
                UPDATE_BLOCK_FLAGS,
            )],
            (x >> 4, z >> 4),
            None,
        );
        Ok(())
    }

    /// `SimpleEvent`: a single unsigned short event id. It has no defined
    /// gameplay effect in protocol 113; keep the value for diagnostics.
    pub(super) fn handle_simple_event(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let event = packets::parse_simple_event(body).map_err(|e| e.to_string())?;
        debug!(%addr, event, "simple event");
        Ok(())
    }

    /// `Event`: protocol-113 client event data. Events are diagnostic here;
    /// validate runtime identity/type and never trust event-driven state changes.
    pub(super) fn handle_event(&mut self, addr: SocketAddr, body: &[u8]) -> Result<(), String> {
        const MAX_EVENT_TYPE: u8 = 9;
        let i = packets::parse_event(body).map_err(|e| e.to_string())?;
        let Some(player) = self.players.get(&addr) else {
            return Ok(());
        };
        if !player.is_spawned()
            || player.dead
            || i.player_runtime_id != player.runtime_id
            || i.event_type > MAX_EVENT_TYPE as i32
        {
            return Ok(());
        }
        debug!(
            %addr,
            event_data = i.event_data,
            event_type = i.event_type,
            "event"
        );
        Ok(())
    }

    /// `AdventureSettings`: the server owns abilities. Flight is only honoured
    /// for creative/spectator, noclip only for spectators, and any mismatch is
    /// corrected with the authoritative settings packet. `autoJump` is a pure
    /// client preference (PocketMine parity): it is stored, echoed back, and
    /// never treated as a violation. Permission/flight/noclip stay
    /// server-authoritative.
    pub(super) fn handle_adventure_settings(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_adventure_settings(body).map_err(|e| e.to_string())?;
        debug!(
            %addr,
            world_immutable = i.world_immutable(),
            no_pvp = i.no_pvp(),
            no_pvm = i.no_pvm(),
            no_mvp = i.no_mvp(),
            auto_jump = i.auto_jump(),
            allow_flight = i.allow_flight(),
            no_clip = i.no_clip(),
            world_builder = i.world_builder(),
            flying = i.is_flying(),
            muted = i.muted(),
            permission = i.permission(),
            "adventure settings"
        );
        let (settings, resend) = {
            let Some(player) = self.players.get_mut(&addr) else {
                return Ok(());
            };
            if !player.is_spawned() {
                return Ok(());
            }
            // Permission and restrictive flags are server-authoritative. A
            // client may report them, but cannot grant itself abilities.
            let permission_mismatch = i.permission() != player.adventure_permission();
            let may_fly = player.is_creative() || player.is_spectator();
            let requested_flying = i.is_flying() && may_fly;
            let flying_changed = player.flying != requested_flying;
            player.flying = requested_flying;
            let no_clip_violation = i.no_clip() && !player.is_spectator();
            // autoJump is a client-side preference; remember it, do not resend.
            player.auto_jump = i.auto_jump();
            let resend = permission_mismatch
                || flying_changed
                || no_clip_violation
                || (i.is_flying() && !may_fly);
            (player.adventure_settings_packet(), resend)
        };
        if resend {
            self.send_mcpe_one(addr, settings);
        }
        Ok(())
    }

    /// `BlockEntityData`: bounded, distance-checked NBT from signs/command
    /// blocks. The latest tag is stored per position and relayed to peers.
    pub(super) fn handle_block_entity_data(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_block_entity_data(body).map_err(|e| e.to_string())?;
        if !block_in_world(i.position) || i.named_tag.len() > MAX_BLOCK_ENTITY_BYTES {
            return Ok(());
        }
        let (x, y, z) = i.position;
        let (px, py, pz) = {
            let Some(player) = self.players.get(&addr) else {
                return Ok(());
            };
            if !player.is_spawned() || player.dead {
                return Ok(());
            }
            (player.x, player.y, player.z)
        };
        let dx = px - (x as f32 + BLOCK_CENTER_OFFSET);
        let dy = py - (y as f32 + BLOCK_CENTER_OFFSET);
        let dz = pz - (z as f32 + BLOCK_CENTER_OFFSET);
        if dx * dx + dy * dy + dz * dz > MAX_BLOCK_ENTITY_DISTANCE_SQ {
            return Ok(());
        }
        let pkt = packets::block_entity_data(x, y, z, &i.named_tag);
        self.block_entities.insert(i.position, i.named_tag);
        self.broadcast_chunk(&[pkt], (x >> 4, z >> 4), Some(addr));
        Ok(())
    }

    /// `SpawnExperienceOrb`: clients may not create experience orbs. Validate
    /// the values and reject; the server will spawn orbs from real gameplay.
    pub(super) fn handle_spawn_experience_orb(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_spawn_experience_orb(body).map_err(|e| e.to_string())?;
        let Some(player) = self.players.get(&addr) else {
            return Ok(());
        };
        if !player.is_spawned() || player.dead {
            return Ok(());
        }
        let (x, y, z) = i.position;
        if !x.is_finite() || !y.is_finite() || !z.is_finite() || !(0..=1000).contains(&i.amount) {
            return Ok(());
        }
        debug!(%addr, amount = i.amount, "rejected client-authored experience orb");
        Ok(())
    }

    /// `ShowCredits`: remember the client's credits state. Starting credits is
    /// allowed; ending them is only meaningful once the client reports it.
    pub(super) fn handle_show_credits(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_show_credits(body).map_err(|e| e.to_string())?;
        let Some(player) = self.players.get_mut(&addr) else {
            return Ok(());
        };
        if !player.is_spawned() || i.player_eid != player.runtime_id || !(0..=1).contains(&i.status)
        {
            return Ok(());
        }
        player.credits_status = i.status;
        debug!(%addr, status = i.status, "credits status");
        Ok(())
    }

    /// `BossEvent`: validate the variant data. No boss entities are managed, so
    /// events are only accepted when they refer to the sender itself.
    pub(super) fn handle_boss_event(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_boss_event(body).map_err(|e| e.to_string())?;
        let Some(player) = self.players.get(&addr) else {
            return Ok(());
        };
        if !player.is_spawned()
            || player.dead
            || i.boss_eid == 0
            || i.event_type > packets::BOSS_EVENT_TEXTURE
        {
            return Ok(());
        }
        if matches!(
            i.event_type,
            packets::BOSS_EVENT_REGISTER_PLAYER | packets::BOSS_EVENT_UNREGISTER_PLAYER
        ) && i.player_eid != Some(player.runtime_id as i64)
        {
            return Ok(());
        }
        if let Some(health) = i.health_percent {
            if !health.is_finite() || !(0.0..=1.0).contains(&health) {
                return Ok(());
            }
        }
        debug!(
            %addr,
            boss = i.boss_eid,
            event = i.event_type,
            player = i.player_eid,
            title = i.title.as_deref().unwrap_or(""),
            health = i.health_percent,
            unknown_short = i.unknown_short,
            color = i.color,
            overlay = i.overlay,
            "boss event"
        );
        Ok(())
    }
}
