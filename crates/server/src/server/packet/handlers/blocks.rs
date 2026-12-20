use protocol::{packets, types::Item};
use std::net::SocketAddr;

use crate::blocks::ids::{DIRT, DOUBLE_FERN, DOUBLE_GRASS, DOUBLE_PLANT, GRASS};
use crate::math::{chunk_of, dist_sq, face_offset, FACE_OFFSETS};
use crate::server::Server;
use crate::world::BLOCK_AIR;

const ACTION_START_BREAK: i32 = 0;
const ACTION_ABORT_BREAK: i32 = 1;
const ACTION_STOP_BREAK: i32 = 2;
const ACTION_RELEASE_ITEM: i32 = 5;
const ACTION_STOP_SLEEPING: i32 = 6;
// Protocol 113 uses action 7 (`ACTION_SPAWN_SAME_DIMENSION` in LiteCore) and
// action 13 (`ACTION_SPAWN_OVERWORLD` / dimension-change request) to respawn.
const ACTION_RESPAWN: i32 = 7;
const ACTION_JUMP: i32 = 8;
const ACTION_START_SPRINT: i32 = 9;
const ACTION_STOP_SPRINT: i32 = 10;
const ACTION_START_SNEAK: i32 = 11;
const ACTION_STOP_SNEAK: i32 = 12;
// Also sent as the respawn/"spawn overworld" action after death in 1.1.5.
const ACTION_DIMENSION_CHANGE: i32 = 13;
const ACTION_START_GLIDE: i32 = 15;
const ACTION_STOP_GLIDE: i32 = 16;
const ACTION_BUILD_DENIED: i32 = 17;
const ACTION_CONTINUE_BREAK: i32 = 18;
/// Window id for the server-opened container (one window per player at a time).
const WORKBENCH_WINDOW_ID: u8 = 1;
const EVENT_BLOCK_START_BREAK: i32 = 3600;
const EVENT_BLOCK_STOP_BREAK: i32 = 3601;
const BREAK_PROGRESS_SCALE: u32 = u16::MAX as u32;
const BLOCK_CENTER_OFFSET: f32 = 0.5;
const ITEM_DROP_VERTICAL_VELOCITY: f32 = 0.15;
// Send authoritative state + re-evaluate neighbours (vanilla UpdateBlock flags).
const MAX_INTERACTION_DISTANCE_SQ: f32 = 8.0 * 8.0;

fn block_within_reach(player: &crate::server::player::Player, x: i32, y: i32, z: i32) -> bool {
    let eye = (player.x, player.eye_y(), player.z);
    let block = (
        x as f32 + BLOCK_CENTER_OFFSET,
        y as f32 + BLOCK_CENTER_OFFSET,
        z as f32 + BLOCK_CENTER_OFFSET,
    );
    dist_sq(eye, block) <= MAX_INTERACTION_DISTANCE_SQ
}

impl Server {
    pub(super) fn handle_player_action(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let i = packets::parse_player_action(body).map_err(|e| e.to_string())?;
        {
            let Some(p) = self.players.get(&addr) else {
                return Ok(());
            };
            if !p.is_spawned() || i.entity_runtime_id != p.runtime_id {
                return Ok(());
            }
            // Only respawn is allowed while dead.
            if p.dead && i.action != ACTION_RESPAWN && i.action != ACTION_DIMENSION_CHANGE {
                return Ok(());
            }
        }

        // Clients can send block actions for positions below/above the world
        // while their crosshair points into empty space. Ignore these normally
        // instead of treating a wrapped unsigned Y as a malformed packet.
        if matches!(
            i.action,
            ACTION_START_BREAK
                | ACTION_ABORT_BREAK
                | ACTION_STOP_BREAK
                | ACTION_BUILD_DENIED
                | ACTION_CONTINUE_BREAK
        ) {
            let (x, y, z) = i.position;
            if !(0..crate::world::WORLD_HEIGHT).contains(&y)
                || !(-crate::world::MAX_BLOCK_COORD..=crate::world::MAX_BLOCK_COORD).contains(&x)
                || !(-crate::world::MAX_BLOCK_COORD..=crate::world::MAX_BLOCK_COORD).contains(&z)
            {
                return Ok(());
            }
        }

        let mut metadata_packet = None;
        match i.action {
            // PlayerActionPacket::ACTION_START_BREAK
            ACTION_START_BREAK => {
                let (x, y, z) = i.position;
                let (held, is_creative, in_reach) = {
                    let Some(p) = self.players.get(&addr) else {
                        return Ok(());
                    };
                    (
                        p.held_item(),
                        p.is_creative(),
                        block_within_reach(p, x, y, z),
                    )
                };
                if in_reach {
                    let target = self.world.get_block(x, y, z);
                    if crate::blocks::is_breakable(target.0) {
                        let break_ticks =
                            crate::blocks::block_info(target.0).break_time_ticks(&held);
                        let progress = if !is_creative && break_ticks > 0 {
                            BREAK_PROGRESS_SCALE / break_ticks
                        } else {
                            0
                        };

                        if let Some(p) = self.players.get_mut(&addr) {
                            p.start_breaking(self.tick, (x, y, z));
                        }
                        if !is_creative && break_ticks > 0 {
                            self.broadcast_particle_event(
                                EVENT_BLOCK_START_BREAK,
                                x as f32,
                                y as f32,
                                z as f32,
                                progress as i32,
                            );
                        }
                    }
                }
            }
            // PlayerActionPacket::ACTION_ABORT_BREAK
            ACTION_ABORT_BREAK => {
                if let Some(p) = self.players.get_mut(&addr) {
                    p.stop_breaking();
                }
                if let Some(p) = self.players.get(&addr) {
                    if block_within_reach(p, i.position.0, i.position.1, i.position.2) {
                        self.broadcast_particle_event(
                            EVENT_BLOCK_STOP_BREAK,
                            i.position.0 as f32,
                            i.position.1 as f32,
                            i.position.2 as f32,
                            0,
                        );
                    }
                }
            }
            // PlayerActionPacket::ACTION_STOP_BREAK: stop progress; RemoveBlock performs breaking.
            ACTION_STOP_BREAK => {
                // STOP_BREAK ends progress reporting; RemoveBlock performs the
                // actual break and consumes `last_break_tick`.
                self.broadcast_particle_event(
                    EVENT_BLOCK_STOP_BREAK,
                    i.position.0 as f32,
                    i.position.1 as f32,
                    i.position.2 as f32,
                    0,
                );
            }
            ACTION_RELEASE_ITEM => {
                if let Some(p) = self.players.get_mut(&addr) {
                    if p.using_item {
                        p.using_item = false;
                        metadata_packet = Some(p.metadata_packet());
                    }
                }
            }
            ACTION_STOP_SLEEPING => {
                if let Some(p) = self.players.get_mut(&addr) {
                    let changed = p.sneaking;
                    p.input_motion = (0.0, 0.0);
                    p.jumping = false;
                    p.sneaking = false;
                    if changed {
                        metadata_packet = Some(p.metadata_packet());
                    }
                }
            }
            // PlayerActionPacket::ACTION_RESPAWN
            ACTION_RESPAWN => {
                self.respawn_player(addr);
            }
            ACTION_JUMP => {
                if let Some(p) = self.players.get_mut(&addr) {
                    p.jumping = true;
                }
            }
            ACTION_START_SPRINT => {
                if let Some(p) = self.players.get_mut(&addr) {
                    if !p.sprinting {
                        p.sprinting = true;
                        metadata_packet = Some(p.metadata_packet());
                    }
                }
            }
            ACTION_STOP_SPRINT => {
                if let Some(p) = self.players.get_mut(&addr) {
                    if p.sprinting {
                        p.sprinting = false;
                        metadata_packet = Some(p.metadata_packet());
                    }
                }
            }
            ACTION_START_SNEAK => {
                if let Some(p) = self.players.get_mut(&addr) {
                    if !p.sneaking {
                        p.sneaking = true;
                        metadata_packet = Some(p.metadata_packet());
                    }
                }
            }
            ACTION_STOP_SNEAK => {
                if let Some(p) = self.players.get_mut(&addr) {
                    if p.sneaking {
                        p.sneaking = false;
                        metadata_packet = Some(p.metadata_packet());
                    }
                }
            }
            // A dead client may ask to respawn through the dimension-change
            // action; otherwise this is a normal dimension change.
            ACTION_DIMENSION_CHANGE => {
                let dead = self.players.get(&addr).map(|p| p.dead).unwrap_or(false);
                if dead {
                    self.respawn_player(addr);
                } else if let Some(p) = self.players.get_mut(&addr) {
                    p.reset_movement_state();
                    metadata_packet = Some(p.metadata_packet());
                }
            }
            ACTION_START_GLIDE => {
                if let Some(p) = self.players.get_mut(&addr) {
                    if !p.gliding {
                        p.gliding = true;
                        metadata_packet = Some(p.metadata_packet());
                    }
                }
            }
            ACTION_STOP_GLIDE => {
                if let Some(p) = self.players.get_mut(&addr) {
                    if p.gliding {
                        p.gliding = false;
                        metadata_packet = Some(p.metadata_packet());
                    }
                }
            }
            // The client refuses a build (usually protected area/gamemode).
            // Cancel local break progress and tell peers to stop the animation.
            ACTION_BUILD_DENIED => {
                if let Some(p) = self.players.get_mut(&addr) {
                    p.stop_breaking();
                }
                self.broadcast_particle_event(
                    EVENT_BLOCK_STOP_BREAK,
                    i.position.0 as f32,
                    i.position.1 as f32,
                    i.position.2 as f32,
                    0,
                );
            }
            // PlayerActionPacket::ACTION_CONTINUE_BREAK
            ACTION_CONTINUE_BREAK => {
                let (x, y, z) = i.position;
                let in_reach = self
                    .players
                    .get(&addr)
                    .map(|p| block_within_reach(p, x, y, z))
                    .unwrap_or(false);
                if in_reach {
                    let target = self.world.get_block(x, y, z);
                    let data = target.0 as i32 | ((target.1 as i32) << 8) | ((i.face & 0xff) << 16);
                    self.broadcast_particle_event(
                        protocol::particles::EVENT_PARTICLE_PUNCH_BLOCK,
                        x as f32,
                        y as f32,
                        z as f32,
                        data,
                    );
                }
            }
            _ => {}
        }
        if let Some(pkt) = metadata_packet {
            self.broadcast(&[pkt], None);
        }
        Ok(())
    }

    fn break_block(&mut self, x: i32, y: i32, z: i32, drop_item: bool, tool: &Item) {
        let old = self.world.get_block(x, y, z);
        if old.0 == BLOCK_AIR || !crate::blocks::is_breakable(old.0) {
            return;
        }
        // Double plants are two blocks: breaking either half removes both.
        let mut plant_partner = None;
        if old.0 == DOUBLE_PLANT {
            let (px, py, pz) = if old.1 & 0x08 != 0 {
                (x, y - 1, z)
            } else {
                (x, y + 1, z)
            };
            if (0..crate::world::WORLD_HEIGHT).contains(&py) {
                let other = self.world.get_block(px, py, pz);
                if other.0 == DOUBLE_PLANT
                    && (other.1 & 0x07) == (old.1 & 0x07)
                    && (other.1 & 0x08) != (old.1 & 0x08)
                {
                    plant_partner = Some((px, py, pz));
                }
            }
        }
        self.close_windows_at_block((x, y, z));
        self.remove_furnace((x, y, z));
        self.world.set_block(x, y, z, BLOCK_AIR, 0);
        if let Some((px, py, pz)) = plant_partner {
            self.world.set_block(px, py, pz, BLOCK_AIR, 0);
        }
        // Containers drop their stored contents when broken.
        if let Some(items) = self.world.remove_block_entity((x, y, z)) {
            for (index, item) in items.into_iter().enumerate() {
                if item.is_air() {
                    continue;
                }
                let phase = index as f32 * 1.7;
                self.spawn_item_entity(
                    item,
                    (
                        x as f32 + BLOCK_CENTER_OFFSET,
                        y as f32 + BLOCK_CENTER_OFFSET,
                        z as f32 + BLOCK_CENTER_OFFSET,
                    ),
                    (
                        phase.sin() * 0.08,
                        ITEM_DROP_VERTICAL_VELOCITY,
                        phase.cos() * 0.08,
                    ),
                );
            }
        }
        if drop_item {
            for item in crate::blocks::drops_with_tool(old.0, old.1, tool) {
                self.spawn_item_entity(
                    item,
                    (
                        x as f32 + BLOCK_CENTER_OFFSET,
                        y as f32 + BLOCK_CENTER_OFFSET,
                        z as f32 + BLOCK_CENTER_OFFSET,
                    ),
                    (0.0, ITEM_DROP_VERTICAL_VELOCITY, 0.0),
                );
            }
        }
        // Break particle (LevelEvent) is a separate packet from UpdateBlock.
        self.broadcast_chunk(
            &[packets::destroy_block_particle(
                // LiteCore's DestroyBlockParticle uses the block's integer
                // position directly; the client derives the particle
                // origin from that block coordinate.
                x as f32, y as f32, z as f32, old.0, old.1,
            )],
            (chunk_of(x), chunk_of(z)),
            None,
        );
        self.broadcast_block_update_with_neighbors(x, y, z);
        if let Some((px, py, pz)) = plant_partner {
            self.broadcast_block_update_with_neighbors(px, py, pz);
        }
    }

    /// Re-send `UpdateBlock` for a changed block plus its 6 neighbours with the
    /// current authoritative state (vanilla `FLAG_ALL`), so clients re-render
    /// and re-evaluate adjacent blocks.
    pub(crate) fn broadcast_block_update_with_neighbors(&mut self, x: i32, y: i32, z: i32) {
        let mut pkts = Vec::with_capacity(FACE_OFFSETS.len() + 1);
        for (dx, dy, dz) in std::iter::once((0, 0, 0)).chain(FACE_OFFSETS) {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            let (id, data) = self.world.get_block(nx, ny, nz);
            pkts.push(packets::update_block(
                nx,
                ny,
                nz,
                id as u32,
                data,
                packets::UPDATE_BLOCK_FLAG_ALL,
            ));
        }
        self.broadcast(&pkts, None);
    }
    pub(super) fn handle_remove_block(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let (x, y, z) = packets::parse_remove_block(body).map_err(|e| e.to_string())?;

        let Some(p) = self.players.get(&addr) else {
            return Ok(());
        };
        if !p.is_spawned() || p.is_spectator() || p.dead {
            return Ok(());
        }
        let held = p.held_item();
        let position = (x, y, z);
        let in_world = (-crate::world::MAX_BLOCK_COORD..=crate::world::MAX_BLOCK_COORD)
            .contains(&x)
            && (0..crate::world::WORLD_HEIGHT).contains(&y)
            && (-crate::world::MAX_BLOCK_COORD..=crate::world::MAX_BLOCK_COORD).contains(&z);
        let in_reach = block_within_reach(p, x, y, z);
        let started_here = p.last_break_position == Some(position);
        let player_info = crate::server::plugin::PlayerInfo {
            name: p.name.clone(),
            display_name: p.name.clone(),
            x: p.x,
            y: p.y,
            z: p.z,
            yaw: p.yaw,
            pitch: p.pitch,
            health: p.health,
            gamemode: p.gamemode,
            ping_ms: 0.0,
        };

        let target = self.world.get_block(x, y, z);
        // Creative is instant-break; some clients don't send a matching START_BREAK
        // before RemoveBlock, so don't require a recorded break start there.
        if !in_world
            || !in_reach
            || (!started_here && !p.is_creative())
            || !crate::blocks::is_breakable(target.0)
        {
            return Ok(());
        }

        // `World::useBreakOn()` break-time check. Creative has `instaBreak`.
        if !p.is_creative() {
            let break_ticks = crate::blocks::block_info(target.0).break_time_ticks(&held);
            if let Some(started) = p.last_break_tick {
                let ready_tick = started.saturating_add(break_ticks.saturating_sub(1) as i64);
                if ready_tick > self.tick {
                    return Ok(());
                }
            } else {
                return Ok(());
            }
        }

        let target_info = crate::blocks::block_info(target.0);
        let survival = self
            .players
            .get(&addr)
            .map(|p| p.is_survival())
            .unwrap_or(false);

        let (allowed, out) = self.plugins.fire_block_break(crate::server::plugin::BlockEventInfo {
            player: player_info,
            x,
            y,
            z,
            block_id: target.0,
            block_meta: target.1,
            face: 0,
        });
        self.apply_plugin_output(out);
        if !allowed {
            self.send_mcpe_one(
                addr,
                packets::update_block(x, y, z, target.0 as u32, target.1, packets::UPDATE_BLOCK_FLAG_ALL),
            );
            return Ok(());
        }

        let changed_tool = if survival {
            self.players
                .get_mut(&addr)
                .and_then(|p| p.apply_tool_durability(target_info))
        } else {
            None
        };

        if let Some(p) = self.players.get_mut(&addr) {
            p.stop_breaking();
        }
        if let Some((slot, item)) = changed_tool {
            let slot = slot as i32;
            self.send_mcpe_one(
                addr,
                protocol::packets::container_set_slot(0, slot, slot, &item, slot),
            );
        }
        self.break_block(x, y, z, survival, &held);
        Ok(())
    }

    /// Open the 3x3 crafting window for a crafting table.
    pub(crate) fn open_workbench_window(&mut self, addr: SocketAddr, pos: (i32, i32, i32)) {
        use crate::server::player::{WindowOwner, WORKBENCH_SLOTS, WORKBENCH_WINDOW_TYPE};
        let slots = vec![Item::AIR; WORKBENCH_SLOTS];
        let player_entity_id = {
            let Some(p) = self.players.get_mut(&addr) else {
                return;
            };
            if !p.is_spawned() || p.dead || p.is_spectator() {
                return;
            }
            if !p.open_container_window(
                WORKBENCH_WINDOW_ID,
                WindowOwner::Block(pos),
                WORKBENCH_WINDOW_TYPE,
                slots.clone(),
            ) {
                return;
            }
            p.entity_id
        };
        self.send_mcpe(
            addr,
            &[
                packets::container_open(
                    WORKBENCH_WINDOW_ID,
                    WORKBENCH_WINDOW_TYPE,
                    pos.0,
                    pos.1,
                    pos.2,
                    -1,
                ),
                packets::container_set_content(WORKBENCH_WINDOW_ID, player_entity_id, &slots, &[]),
            ],
        );
    }

    pub(super) fn handle_use_item(&mut self, addr: SocketAddr, body: &[u8]) -> Result<(), String> {
        let i = packets::parse_use_item(body).map_err(|e| e.to_string())?;
        let (held_hotbar, held_inv_slot, held, runtime_id, creative, px, py, pz, in_reach, player_info) = {
            let Some(p) = self.players.get(&addr) else {
                return Ok(());
            };
            if !p.is_spawned() || p.dead || p.is_spectator() {
                return Ok(());
            }
            if !(-1..=5).contains(&i.face) {
                return Ok(());
            }
            if !i.click.0.is_finite()
                || !i.click.1.is_finite()
                || !i.click.2.is_finite()
                || !i.player.0.is_finite()
                || !i.player.1.is_finite()
                || !i.player.2.is_finite()
            {
                return Ok(());
            }
            // Face clicks are normalised to the clicked block face.
            if ![i.click.0, i.click.1, i.click.2]
                .iter()
                .all(|v| (-0.01..=1.01).contains(v))
            {
                return Ok(());
            }
            let (bx, by, bz) = i.position;
            let dx = i.player.0 - p.x;
            let dy = i.player.1 - p.eye_y();
            let dz = i.player.2 - p.z;
            if dx * dx + dy * dy + dz * dz > MAX_INTERACTION_DISTANCE_SQ {
                return Ok(());
            }
            (
                p.held_slot,
                p.held_inventory_slot(),
                p.held_item(),
                p.runtime_id,
                p.is_creative(),
                p.x,
                p.y,
                p.z,
                block_within_reach(p, bx, by, bz),
                crate::server::plugin::PlayerInfo {
                    name: p.name.clone(),
                    display_name: p.name.clone(),
                    x: p.x,
                    y: p.y,
                    z: p.z,
                    yaw: p.yaw,
                    pitch: p.pitch,
                    health: p.health,
                    gamemode: p.gamemode,
                    ping_ms: 0.0,
                },
            )
        };

        // PMMP ignores `UseItem.slot` and compares the packet stack with the
        // server's held stack. Never apply the client copy; resynchronise the
        // authoritative held item when it is stale.
        let item_matches = i.item.id == held.id
            && i.item.damage == held.damage
            && (held.is_air() || (i.item.count > 0 && i.item.count <= held.count));
        if !item_matches {
            let mut resync = vec![packets::mob_equipment(
                runtime_id,
                &held,
                held_inv_slot.map_or(255, |slot| (slot as u8) + 9),
                held_hotbar,
                0,
            )];
            if let Some(slot) = held_inv_slot {
                resync.push(packets::container_set_slot(
                    0,
                    slot as i32,
                    held_hotbar as i32,
                    &held,
                    held_hotbar as i32,
                ));
            }
            self.send_mcpe(addr, &resync);
            return Ok(());
        }

        let (bx, by, bz) = i.position;
        if !(0..crate::world::WORLD_HEIGHT).contains(&by) || !in_reach {
            return Ok(());
        }
        if i.block_id > 255 {
            return Ok(());
        }
        let clicked = self.world.get_block(bx, by, bz);
        if i.block_id != 0 && clicked.0 != i.block_id as u8 {
            // Client targeted a block that has already changed; ignore the
            // stale placement instead of building at the old face.
            return Ok(());
        }

        // Using a container block opens its window instead of placing.
        if let Some(kind) =
            crate::server::container::ContainerKind::from_block(clicked.0, clicked.1)
        {
            self.open_block_container(addr, (bx, by, bz), kind);
            return Ok(());
        }
        // Using a crafting table opens its 3x3 window instead of placing.
        if crate::blocks::block_name(clicked.0, clicked.1) == "crafting_table" {
            self.open_workbench_window(addr, (bx, by, bz));
            return Ok(());
        }

        // Face -1 means "use the held item" rather than "use on a block".
        if i.face == -1 {
            if held.is_air() {
                return Ok(());
            }
            let pkt = {
                let Some(p) = self.players.get_mut(&addr) else {
                    return Ok(());
                };
                if p.using_item {
                    None
                } else {
                    p.using_item = true;
                    Some(p.metadata_packet())
                }
            };
            if let Some(pkt) = pkt {
                self.broadcast(&[pkt], None);
            }
            return Ok(());
        }

        let (ox, oy, oz) = face_offset(i.face);
        // saturating: a hostile client can't overflow block coordinates.
        let (tx, ty, tz) = (
            bx.saturating_add(ox),
            by.saturating_add(oy),
            bz.saturating_add(oz),
        );
        if !(0..crate::world::WORLD_HEIGHT).contains(&ty) {
            return Ok(());
        }
        // Only actual block items can be placed; tools/other items must not
        // fall back to a default block.
        if held.is_air() || held.id <= 0 || held.id >= 256 {
            return Ok(());
        }
        let bid = held.id as u8;
        let bdata = (held.damage & 0x0f) as u8;
        // `Block::canBePlaced()` and target `Block::canBeReplaced()`.
        if !crate::blocks::can_be_placed(bid) {
            return Ok(());
        }
        let target = self.world.get_block(tx, ty, tz);
        if !crate::blocks::is_replaceable(target.0) {
            return Ok(());
        }

        let block_event = crate::server::plugin::BlockEventInfo {
            player: player_info.clone(),
            x: tx,
            y: ty,
            z: tz,
            block_id: bid,
            block_meta: if bid == DOUBLE_PLANT { bdata & 0x07 } else { bdata },
            face: i.face as i8,
        };
        let (allowed, out) = self.plugins.fire_block_place(block_event);
        self.apply_plugin_output(out);
        if !allowed {
            self.send_mcpe_one(
                addr,
                packets::update_block(tx, ty, tz, target.0 as u32, target.1, packets::UPDATE_BLOCK_FLAG_ALL),
            );
            return Ok(());
        }
        // Like 1.1.5 `DoublePlant::canBeReplaced`: only the lower half of tall
        // grass/fern may be replaced; flowers must be broken first.
        if target.0 == DOUBLE_PLANT && !matches!(target.1, DOUBLE_GRASS | DOUBLE_FERN) {
            return Ok(());
        }
        // A double plant also needs a valid lower support and room for the
        // upper half; otherwise the placement would leave half a plant.
        if bid == DOUBLE_PLANT {
            let below = if ty > 0 {
                self.world.get_block(tx, ty - 1, tz).0
            } else {
                BLOCK_AIR
            };
            if below != GRASS && below != DIRT {
                return Ok(());
            }
            if ty + 1 >= crate::world::WORLD_HEIGHT {
                return Ok(());
            }
            let above = self.world.get_block(tx, ty + 1, tz);
            let above_ok = if above.0 == DOUBLE_PLANT {
                matches!(above.1, DOUBLE_GRASS | DOUBLE_FERN)
            } else {
                crate::blocks::is_replaceable(above.0)
            };
            if !above_ok {
                return Ok(());
            }
            // Replacing the lower half of an existing plant: clear the stale
            // upper half so it cannot stay floating.
            if above.0 == DOUBLE_PLANT && ty + 2 < crate::world::WORLD_HEIGHT {
                let stale = self.world.get_block(tx, ty + 2, tz);
                if stale.0 == DOUBLE_PLANT && stale.1 & 0x08 != 0 && (stale.1 & 0x07) == above.1 {
                    self.world.set_block(tx, ty + 2, tz, BLOCK_AIR, 0);
                    self.broadcast_block_update_with_neighbors(tx, ty + 2, tz);
                }
            }
        }
        if (px - 0.3) < (tx as f32 + 1.0)
            && (px + 0.3) > tx as f32
            && py < (ty as f32 + 1.0)
            && (py + 1.8) > ty as f32
            && (pz - 0.3) < (tz as f32 + 1.0)
            && (pz + 0.3) > tz as f32
        {
            return Ok(());
        }
        if let Some(p) = self.players.get_mut(&addr) {
            p.using_item = false;
        }
        // Double plant items carry their variant in the low bits; every other
        // block keeps its full metadata (wool colours use all four bits).
        let placed_meta = if bid == DOUBLE_PLANT {
            bdata & 0x07
        } else {
            bdata
        };
        self.world.set_block(tx, ty, tz, bid, placed_meta);
        self.broadcast_block_update_with_neighbors(tx, ty, tz);
        if bid == DOUBLE_PLANT {
            self.world
                .set_block(tx, ty + 1, tz, bid, placed_meta | 0x08);
            self.broadcast_block_update_with_neighbors(tx, ty + 1, tz);
        }
        // Survival consumes one block from the authoritative held stack.
        let consumed = if creative {
            None
        } else {
            held_inv_slot.and_then(|slot| {
                let p = self.players.get_mut(&addr)?;
                let stack = p.inventory.get_mut(slot)?;
                if stack.count == 0 {
                    return None;
                }
                stack.count -= 1;
                if stack.count == 0 {
                    *stack = Item::AIR;
                }
                Some((slot, stack.clone()))
            })
        };
        if let Some((slot, item)) = consumed {
            self.send_mcpe_one(
                addr,
                packets::container_set_slot(
                    0,
                    slot as i32,
                    held_hotbar as i32,
                    &item,
                    held_hotbar as i32,
                ),
            );
        }
        Ok(())
    }
}





