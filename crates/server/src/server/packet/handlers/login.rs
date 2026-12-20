use protocol::types;
use protocol::{ids, login, packets};
use std::net::SocketAddr;
use tracing::{debug, info, warn};

use crate::server::player::{creative_items, random_uuid_wire, sanitize_name, Player, MAX_RADIUS};
use crate::server::Server;

const MAX_SKIN_ID_LENGTH: usize = 128;
const MAX_SKIN_BYTES: usize = 1024 * 1024;

/// Per-player slice of the chunk streaming budget. Every player gets at least
/// [`MIN_PLAYER_SLICE`] so one slow connection cannot starve the rest, and at
/// most [`MAX_PLAYER_SLICE`] so one player cannot hog the tick.
const MIN_PLAYER_SLICE: std::time::Duration = std::time::Duration::from_micros(100);
const MAX_PLAYER_SLICE: std::time::Duration = std::time::Duration::from_millis(4);

fn chunk_time_slice(total: std::time::Duration, players: usize) -> std::time::Duration {
    (total / players.max(1) as u32).clamp(MIN_PLAYER_SLICE, MAX_PLAYER_SLICE)
}

impl Server {
    pub(super) fn handle_login(&mut self, addr: SocketAddr, body: &[u8]) -> Result<(), String> {
        if self.players.contains_key(&addr) {
            return Ok(());
        }
        let parsed = login::parse(body).map_err(|e| e.to_string())?;
        if parsed.protocol != ids::CURRENT_PROTOCOL {
            warn!(%addr, got=parsed.protocol, expected=ids::CURRENT_PROTOCOL, "protocol mismatch");
            let s = if parsed.protocol < ids::CURRENT_PROTOCOL {
                1
            } else {
                2
            };
            self.send_mcpe_one(addr, packets::play_status(s));
            self.rak.disconnect(&addr);
            return Ok(());
        }
        // Protocol 113 Pocket uses edition 0. Keep parsing the byte, but do
        // not let an unknown edition select a different protocol/auth path.
        if parsed.edition != 0 {
            self.send_mcpe_one(addr, packets::disconnect("Unsupported game edition"));
            self.rak.disconnect(&addr);
            return Ok(());
        }
        if parsed.skin_id.is_empty()
            || parsed.skin_id.len() > MAX_SKIN_ID_LENGTH
            || parsed.skin.len() > MAX_SKIN_BYTES
        {
            self.send_mcpe_one(addr, packets::disconnect("Invalid skin"));
            self.rak.disconnect(&addr);
            return Ok(());
        }

        if let Some(reason) = self.admin.is_ip_banned(addr.ip()) {
            let msg = if reason.is_empty() {
                "Your IP is banned".to_string()
            } else {
                format!("Your IP is banned: {reason}")
            };
            self.send_mcpe_one(addr, packets::disconnect(&msg));
            self.rak.disconnect(&addr);
            return Ok(());
        }

        // In online mode the JWT chain must be cryptographically anchored at
        // Mojang's root key before the name is used for bans/ops/whitelist.
        // Offline mode keeps the 1.1.5-compatible behaviour, but still
        // verifies when the client provides a verifiable chain.
        let require_xbox = self.config.xbox_auth || self.config.auth_mode.requires_xbox_identity();
        let ld = if require_xbox {
            match login::verify(body) {
                Ok(verified) if verified.authenticated => verified.data,
                Ok(_) => {
                    warn!(%addr, "rejected login: chain is not signed by Mojang");
                    self.send_mcpe_one(
                        addr,
                        packets::disconnect("Xbox Live authentication required"),
                    );
                    self.rak.disconnect(&addr);
                    return Ok(());
                }
                Err(e) => {
                    warn!(%addr, error = %e, "rejected login: chain verification failed");
                    self.send_mcpe_one(
                        addr,
                        packets::disconnect("Xbox Live authentication required"),
                    );
                    self.rak.disconnect(&addr);
                    return Ok(());
                }
            }
        } else {
            match login::verify(body) {
                Ok(verified) => {
                    if verified.authenticated {
                        info!(%addr, "login chain verified against Mojang root key");
                    }
                    verified.data
                }
                Err(e) => {
                    debug!(%addr, error = %e, "login chain could not be verified (offline mode)");
                    parsed
                }
            }
        };
        let name = sanitize_name(&ld.username);

        if let Some(reason) = self.admin.is_name_banned(&name) {
            let msg = if reason.is_empty() {
                "You are banned".to_string()
            } else {
                format!("You are banned: {reason}")
            };
            self.send_mcpe_one(addr, packets::disconnect(&msg));
            self.rak.disconnect(&addr);
            return Ok(());
        }
        if require_xbox
            && !login::xbox_identity_is_well_formed(ld.identity.as_deref(), ld.xuid.as_deref())
        {
            self.send_mcpe_one(
                addr,
                packets::disconnect("Xbox Live authentication required"),
            );
            self.rak.disconnect(&addr);
            return Ok(());
        }

        let uuid_wire = ld
            .identity
            .as_deref()
            .and_then(login::uuid_wire_from_str)
            .unwrap_or_else(|| random_uuid_wire(&name));
        let (entity_id, runtime_id) = self.entities.allocate_ids();
        let (sx, sy, sz) = self.world.spawn_point();
        let mut player = Player::new(crate::server::player::PlayerInit {
            name: name.clone(),
            uuid_wire,
            entity_id,
            runtime_id,
            pos: (sx, sy, sz),
            gamemode: self.config.gamemode,
        });
        player.edition = ld.edition;
        player.client_random_id = ld.client_random_id;
        player.skin_id = ld.skin_id.clone();
        player.skin = ld.skin.clone();
        player.identity_public_key = ld.identity_public_key.clone();
        if let Some(saved) = self.world.load_player(&name) {
            player.apply_saved(saved);
            // Keep the persisted name/session identity, reset connection state.
            player.name = name.clone();
            player.begin_session(entity_id, entity_id as u64);
        }
        if self.admin.is_op(&name) || player.is_op {
            player.set_op(true);
            self.admin.add_op(&name);
        }
        if (self.config.whitelist || self.admin.whitelist_enabled())
            && !self.admin.is_whitelisted(&name)
            && !player.is_op
        {
            self.send_mcpe_one(
                addr,
                packets::disconnect("You are not whitelisted on this server"),
            );
            self.rak.disconnect(&addr);
            return Ok(());
        }
        self.players.insert(addr, player);
        info!(
            "{}[/{}] logged in (entity id {}, edition {}, client random id {})",
            name, addr, entity_id, ld.edition, ld.client_random_id
        );

        // Encryption handshake comes before the resource-pack phase and
        // continues once the client acknowledges it.
        if self.start_encryption_handshake(addr) {
            return Ok(());
        }
        self.send_mcpe(
            addr,
            &[packets::play_status(0), packets::resource_packs_info()],
        );
        Ok(())
    }

    pub(super) fn handle_resource_pack_response(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let resp = packets::parse_resource_pack_response(body).map_err(|e| e.to_string())?;
        debug!(
            %addr,
            status = resp.status,
            packs = resp.pack_ids.len(),
            pack_ids = ?resp.pack_ids,
            "resource pack client response"
        );
        // This server advertises no hosted packs. Any requested/advertised id
        // must therefore be rejected instead of accepting an unknown pack.
        if !resp.pack_ids.is_empty() {
            self.send_mcpe_one(addr, packets::disconnect("Unknown resource pack"));
            self.rak.disconnect(&addr);
            return Ok(());
        }
        match resp.status {
            1 => {
                self.send_mcpe_one(addr, packets::disconnect("Resource packs required"));
                self.rak.disconnect(&addr);
            }
            2 | 3 => {
                self.send_mcpe_one(addr, packets::resource_pack_stack());
            }
            4 => {
                self.complete_login(addr)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Send `ServerToClientHandshake` and switch the connection to encrypted
    /// transport. Protocol 113 sends the raw 16-byte salt as `serverToken`.
    /// Returns true when the login flow must wait for `ClientToServerHandshake`.
    fn start_encryption_handshake(&mut self, addr: SocketAddr) -> bool {
        if !self.config.encryption {
            return false;
        }
        let Some(client_key) = self
            .players
            .get(&addr)
            .filter(|p| p.cipher.is_none())
            .and_then(|p| p.identity_public_key.clone())
        else {
            return false;
        };
        let context = protocol::encryption::ServerEncryption::generate();
        let salt = protocol::encryption::random_salt();
        let Some(cipher) = context.complete(&client_key, &salt) else {
            warn!(%addr, "encryption enabled but the client identity key is unusable; continuing unencrypted");
            return false;
        };
        self.send_mcpe_one(
            addr,
            packets::server_to_client_handshake(context.public_key(), &salt),
        );
        // The handshake itself must go out in the clear: flush it before the
        // cipher is switched on for this connection.
        self.flush_outboxes();
        if let Some(p) = self.players.get_mut(&addr) {
            p.cipher = Some(cipher);
            p.awaiting_encryption_ack = true;
        }
        debug!(%addr, "encryption handshake sent");
        true
    }

    pub(crate) fn complete_login(&mut self, addr: SocketAddr) -> Result<(), String> {
        let Some(p) = self.players.get_mut(&addr) else {
            return Ok(());
        };
        if !p.mark_logged_in() {
            return Ok(());
        }
        let (entity_id, runtime_id, gamemode) =
            (p.entity_id, p.runtime_id, p.client_friendly_gamemode());
        let (x, y, z, pitch, yaw) = (p.x, p.y + types::PLAYER_EYE_HEIGHT, p.z, p.pitch, p.yaw);
        let (name, uuid_wire, metadata) = (p.name.clone(), p.uuid_wire, p.metadata());
        let (skin_id, skin) = (p.skin_id.clone(), p.skin.clone());
        let (inventory, hotbar) = (p.inventory.clone(), p.hotbar);
        let armor = p.armor.clone();
        let held_slot = p.held_slot;
        let held_item = p.held_item();
        let held_inventory_slot = p.held_inventory_slot().map_or(-1, |slot| slot as i32);
        let (sx, sy, sz) = self.world.spawn_point();
        let creative = if p.is_spectator() {
            Vec::new()
        } else {
            creative_items()
        };
        let mut pkts = vec![
            packets::start_game(packets::StartGameInput {
                entity_unique_id: entity_id,
                entity_runtime_id: runtime_id,
                gamemode,
                pos: (x, y, z),
                pitch,
                yaw,
                spawn: (sx as i32, sy as i32, sz as i32),
                level_name: &self.config.name,
                time: self.tick,
            }),
            packets::set_time(self.world_time),
            packets::update_attributes(runtime_id),
            packets::set_entity_data(runtime_id, &metadata),
            packets::set_spawn_position(0, sx as i32, sy as i32, sz as i32, false),
            packets::set_health(20),
            p.adventure_settings_packet(),
            packets::set_commands_enabled(true),
            packets::set_difficulty(self.difficulty),
            packets::set_player_game_type(gamemode),
            packets::container_set_content(0, entity_id, &inventory, &hotbar),
            packets::container_set_content(120, entity_id, &armor, &[]),
            packets::container_set_content(121, entity_id, &creative, &[]),
            // Tell the client which hotbar slot/item is in hand after the
            // authoritative contents above. Protocol 113 uses 9-44 for real
            // inventory slots and 255 for "no slot" (PMMP MobEquipmentPacket).
            packets::mob_equipment(
                runtime_id,
                &held_item,
                if held_inventory_slot < 0 {
                    255
                } else {
                    (held_inventory_slot as u8) + 9
                },
                held_slot,
                0,
            ),
            crate::server::player::crafting::crafting_data_packet(),
        ];
        let cmds = match self.players.get(&addr) {
            Some(player) => crate::server::command::command_defs_for_server(self, player),
            None => crate::server::command::command_defs(),
        };
        pkts.push(packets::available_commands(&cmds));
        let mut entries = Vec::new();
        for op in self.players.values() {
            entries.push(packets::PlayerListEntry {
                uuid: op.uuid_wire,
                entity_unique_id: op.entity_id,
                name: &op.name,
                skin_id: &op.skin_id,
                skin: &op.skin,
            });
        }
        pkts.push(packets::player_list_add(&entries));
        self.send_mcpe(addr, &pkts);
        self.broadcast(
            &[packets::player_list_add(&[packets::PlayerListEntry {
                uuid: uuid_wire,
                entity_unique_id: entity_id,
                name: &name,
                skin_id: &skin_id,
                skin: &skin,
            }])],
            Some(addr),
        );
        if let Some(p) = self.players.get_mut(&addr) {
            // Queue around the actual spawn chunk, not hard-coded (0, 0).
            p.reorder_chunks();
        }
        // Kick off generation/prefetch for the player's immediate area so the
        // first stream ticks have work ready (reduces "Generating terrain" time).
        let warm = self.players.get(&addr).map(|p| {
            let (cx, cz) = p.chunk_pos();
            (cx, cz, p.radius.min(self.config.chunk_sending_spawn_radius))
        });
        if let Some((cx, cz, r)) = warm {
            // Don't synchronously generate/populate a large square on the login
            // packet. The normal streaming path will warm the full radius on
            // subsequent ticks; keep only a tiny immediate area blocking join.
            let warm_radius = r.min(1);
            for dz in -warm_radius..=warm_radius {
                for dx in -warm_radius..=warm_radius {
                    self.world.ensure_populated_after_poll(cx + dx, cz + dz);
                    self.world.prefetch_chunk_data(cx + dx, cz + dz);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn spawn_player(&mut self, addr: SocketAddr) {
        let Some(p) = self.players.get_mut(&addr) else {
            return;
        };
        if !p.mark_spawned() {
            return;
        }
        let (
            entity_id,
            runtime_id,
            name,
            uuid_wire,
            x,
            y,
            z,
            pitch,
            yaw,
            gamemode,
            metadata,
            health,
            held_item,
            armor,
        ) = (
            p.entity_id,
            p.runtime_id,
            p.name.clone(),
            p.uuid_wire,
            p.x,
            p.eye_y(),
            p.z,
            p.pitch,
            p.yaw,
            p.client_friendly_gamemode(),
            p.metadata(),
            p.health,
            p.held_item(),
            p.armor.clone(),
        );
        info!("{} joined the game", name);
        self.send_mcpe(
            addr,
            &[
                packets::set_commands_enabled(true),
                packets::set_difficulty(self.difficulty),
                packets::set_player_game_type(gamemode),
                packets::play_status(3),
                packets::set_health(health),
            ],
        );
        let self_add = packets::add_player(packets::AddPlayerInput {
            uuid: uuid_wire,
            name: &name,
            entity_unique_id: entity_id,
            entity_runtime_id: runtime_id,
            pos: (x, y, z),
            pitch,
            yaw,
            item: &held_item,
            metadata: &metadata,
        });
        let mut others = Vec::new();
        let mut other_addrs = Vec::new();
        let self_armor_pkt = packets::mob_armor_equipment(runtime_id, &armor);
        for (oa, op) in self.players.iter() {
            if *oa == addr || !op.is_spawned() {
                continue;
            }
            other_addrs.push(*oa);
            others.push(packets::add_player(packets::AddPlayerInput {
                uuid: op.uuid_wire,
                name: &op.name,
                entity_unique_id: op.entity_id,
                entity_runtime_id: op.runtime_id,
                pos: (op.x, op.eye_y(), op.z),
                pitch: op.pitch,
                yaw: op.yaw,
                item: &op.held_item(),
                metadata: &op.metadata(),
            }));
            others.push(packets::mob_armor_equipment(op.runtime_id, &op.armor));
        }
        for oa in other_addrs {
            self.send_mcpe(oa, &[self_add.clone(), self_armor_pkt.clone()]);
        }
        if !others.is_empty() {
            self.send_mcpe(addr, &others);
        }
        let joined = self.tf("server.player_joined", &[&name]);
        self.broadcast(&[packets::text_system(&joined)], None);

        if let Some(info) = self.player_info_snapshot(addr) {
            let out = self.plugins.fire_player_join(info);
            self.apply_plugin_output(out);
        }

        // Immediately stream nearby dropped items; later updates happen in the
        // per-tick entity sync.
        self.sync_entities(addr);
    }

    pub(super) fn handle_client_to_server_handshake(
        &mut self,
        addr: SocketAddr,
    ) -> Result<(), String> {
        let awaiting = self
            .players
            .get_mut(&addr)
            .map(|p| std::mem::take(&mut p.awaiting_encryption_ack))
            .unwrap_or(false);
        if awaiting {
            debug!(%addr, "encryption handshake acknowledged");
            // The client is now on the encrypted transport; continue login.
            self.send_mcpe(
                addr,
                &[packets::play_status(0), packets::resource_packs_info()],
            );
        }
        Ok(())
    }

    pub(super) fn handle_request_chunk_radius(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        let radius = packets::parse_request_chunk_radius(body)
            .map_err(|e| e.to_string())?
            .clamp(1, MAX_RADIUS);
        if let Some(p) = self.players.get_mut(&addr) {
            p.set_view_radius(radius);
        }
        self.send_mcpe_one(addr, packets::chunk_radius_updated(radius));
        // The tick loop will stream the resized queue; packet handling stays
        // bounded even when a large view radius is requested.
        Ok(())
    }

    pub(crate) fn stream_chunks(&mut self) {
        let _prof = crate::profiler::scope("server.stream_chunks");
        // Backpressure: never queue more than this many chunk packets per
        // player outbox; excess is requeued (never dropped).
        const MAX_BULK_OUTBOX: usize = 192;
        // Fast + safe: always make progress on at least one chunk, but stop
        // starting new (potentially expensive) generation once this budget is
        // spent; the remainder is requeued in order, nothing is lost.
        let has_joining_player = self
            .players
            .values()
            .any(|p| p.is_logged_in() && !p.spawned);
        let chunk_time_budget = if has_joining_player && self.players.len() <= 4 {
            // A login burst may use a bigger slice on a quiet server, but must
            // not eat the tick once several players are connected.
            std::time::Duration::from_millis(35)
        } else {
            std::time::Duration::from_millis(12)
        };
        let stream_started = std::time::Instant::now();
        let chunks_per_tick = self.config.chunk_sending_per_tick;
        let spawn_radius = self.config.chunk_sending_spawn_radius;

        // Poll async workers once per tick to avoid redundant drains in the hot path.
        self.world.poll_chunk_workers();

        // PERF: reuse a scratch buffer across ticks (`mem::take`) instead of
        // allocating + freeing a fresh `Vec` of player addresses every tick.
        // Order and contents are identical to `players.keys().copied().collect()`.
        let mut addrs = std::mem::take(&mut self.scratch_addrs);
        addrs.clear();
        addrs.extend(self.players.keys().copied());

        // Fair share: one slow player must not starve everybody else.
        let active_players = addrs
            .iter()
            .filter(|addr| {
                self.players
                    .get(addr)
                    .is_some_and(|p| p.is_logged_in() && !p.chunk_queue.is_empty())
            })
            .count()
            .max(1);
        let player_budget = chunk_time_slice(chunk_time_budget, active_players);

        for addr in addrs.iter().copied() {
            let player_started = std::time::Instant::now();
            let mut to_send = Vec::new();
            if let Some(p) = self.players.get_mut(&addr) {
                if p.is_logged_in() {
                    to_send = p.next_chunks(chunks_per_tick);
                }
            }
            if to_send.is_empty() {
                // Any destination chunk was queued on an earlier tick, so the
                // held teleport may now be released.
                self.resolve_pending_teleport(addr);
                let should_spawn = self
                    .players
                    .get(&addr)
                    .map(|p| p.can_spawn(spawn_radius))
                    .unwrap_or(false);
                if should_spawn {
                    self.spawn_player(addr);
                }
                continue;
            }

            // Prefetch a small lookahead from the queue. The current `to_send`
            // batch is handled immediately below (and will enqueue on miss there),
            // so prefetching it here would duplicate expensive neighbor/mod work.
            // During join keep this tiny to avoid extra generation pressure.
            let prefetch_limit = if has_joining_player { 2 } else { 8 };
            let mut prefetch = [(0i32, 0i32); 8];
            let mut prefetch_n = 0usize;
            if let Some(p) = self.players.get(&addr) {
                for &ch in p
                    .chunk_queue
                    .iter()
                    .take(prefetch_limit.min(prefetch.len()))
                {
                    prefetch[prefetch_n] = ch;
                    prefetch_n += 1;
                }
            }
            for &(cx, cz) in &prefetch[..prefetch_n] {
                self.world.prefetch_chunk_data(cx, cz);
            }

            let bulk_pending = self
                .players
                .get(&addr)
                .map(|p| p.outbox_chunks.min(MAX_BULK_OUTBOX))
                .unwrap_or(0);
            if bulk_pending >= MAX_BULK_OUTBOX {
                // Outbox is full of chunks: requeue everything, keep order.
                self.requeue_chunks_front(addr, &to_send);
                continue;
            }
            let available_chunk_slots = MAX_BULK_OUTBOX - bulk_pending;

            let mut idx = 0usize;
            let mut sent_bulk = 0usize;
            // Lazily allocate only when we actually need to defer chunks.
            let mut deferred: Vec<(i32, i32)> = Vec::new();
            while idx < to_send.len() {
                // Always make progress on the first chunk, then respect the
                // player's fair slice and the global tick budget.
                if idx > 0
                    && (player_started.elapsed() >= player_budget
                        || stream_started.elapsed() >= chunk_time_budget)
                {
                    deferred.extend_from_slice(&to_send[idx..]);
                    break;
                }
                if sent_bulk >= available_chunk_slots {
                    deferred.extend_from_slice(&to_send[idx..]);
                    break;
                }
                let (cx, cz) = to_send[idx];
                // Fast path: already populated - skip ensure_populated overhead.
                let populated = self.world.is_chunk_populated(cx, cz)
                    || self.world.ensure_populated_after_poll(cx, cz);
                if !populated {
                    deferred.push((cx, cz));
                    idx += 1;
                    continue;
                }
                let Some(data) = self.world.try_chunk_data(cx, cz) else {
                    deferred.push((cx, cz));
                    idx += 1;
                    continue;
                };
                self.send_mcpe_one(addr, packets::full_chunk_data(cx, cz, &data));
                crate::profiler::count("chunks.streamed");
                sent_bulk += 1;
                idx += 1;
            }
            if !deferred.is_empty() {
                self.requeue_chunks_back(addr, &deferred);
            }

            // Fast path for already-cached chunk payloads: when the normal
            // budgeted pass left room, keep sending ready chunks without
            // triggering expensive generation/population work.
            let mut extra_slots = available_chunk_slots.saturating_sub(sent_bulk);
            while extra_slots > 0
                && player_started.elapsed() < player_budget
                && stream_started.elapsed() < chunk_time_budget
            {
                let want = extra_slots.min(32);
                let mut extra = Vec::new();
                if let Some(p) = self.players.get_mut(&addr) {
                    if p.is_logged_in() {
                        extra = p.next_chunks(want);
                    }
                }
                if extra.is_empty() {
                    break;
                }
                let mut extra_deferred: Vec<(i32, i32)> = Vec::new();
                let mut progress = false;
                for (cx, cz) in extra {
                    if extra_slots == 0
                        || player_started.elapsed() >= player_budget
                        || stream_started.elapsed() >= chunk_time_budget
                    {
                        extra_deferred.push((cx, cz));
                        continue;
                    }
                    if !self.world.is_chunk_populated(cx, cz) {
                        extra_deferred.push((cx, cz));
                        continue;
                    }
                    let Some(data) = self.world.try_cached_chunk_data(cx, cz) else {
                        // Warm the async serialization path, but don't block on it.
                        self.world.prefetch_chunk_data(cx, cz);
                        extra_deferred.push((cx, cz));
                        continue;
                    };
                    self.send_mcpe_one(addr, packets::full_chunk_data(cx, cz, &data));
                    crate::profiler::count("chunks.streamed");
                    extra_slots -= 1;
                    progress = true;
                }
                if !extra_deferred.is_empty() {
                    self.requeue_chunks_back(addr, &extra_deferred);
                }
                if !progress {
                    break;
                }
            }

            // Release a held teleport after this tick's chunk packets, so the
            // move packet is ordered behind the destination chunk data.
            self.resolve_pending_teleport(addr);

            let should_spawn = self
                .players
                .get(&addr)
                .map(|p| p.can_spawn(spawn_radius))
                .unwrap_or(false);
            if should_spawn {
                self.spawn_player(addr);
            }
        }

        // LiteCore-style dirty resend: mark chunk as unsent so normal
        // stream_chunks re-sends it through the usual budget/backpressure path.
        let dirty = self.world.take_dirty_chunks();
        if !dirty.is_empty() {
            let has_logged_in = addrs
                .iter()
                .any(|addr| self.players.get(addr).is_some_and(|p| p.is_logged_in()));
            if has_logged_in {
                for &(cx, cz) in &dirty {
                    self.world.prefetch_chunk_data(cx, cz);
                }
                for &addr in &addrs {
                    let Some(p) = self.players.get_mut(&addr) else {
                        continue;
                    };
                    if !p.is_logged_in() {
                        continue;
                    }
                    for &(cx, cz) in &dirty {
                        p.request_chunk_resend(cx, cz);
                    }
                }
            }
        }

        // PERF: return the scratch buffer for reuse next tick.
        self.scratch_addrs = addrs;
    }

    /// Requeue chunks in original order at the front and clear their
    /// `sent_chunks` marks, so a later `stream_chunks` re-sends them.
    /// Nothing is dropped.
    fn requeue_chunks_front(&mut self, addr: SocketAddr, chunks: &[(i32, i32)]) {
        if let Some(p) = self.players.get_mut(&addr) {
            p.requeue_chunks_front(chunks);
        }
    }

    fn requeue_chunks_back(&mut self, addr: SocketAddr, chunks: &[(i32, i32)]) {
        if let Some(p) = self.players.get_mut(&addr) {
            p.requeue_chunks_back(chunks);
        }
    }
}

#[cfg(test)]
mod budget_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn chunk_slice_is_fair_and_bounded() {
        assert_eq!(
            chunk_time_slice(Duration::from_millis(12), 0),
            Duration::from_millis(4)
        );
        assert_eq!(
            chunk_time_slice(Duration::from_millis(12), 1),
            Duration::from_millis(4)
        );
        assert_eq!(
            chunk_time_slice(Duration::from_millis(12), 6),
            Duration::from_millis(2)
        );
        assert_eq!(
            chunk_time_slice(Duration::from_millis(12), 100),
            Duration::from_micros(120)
        );
        assert_eq!(
            chunk_time_slice(Duration::from_millis(12), 1000),
            Duration::from_micros(100)
        );
    }
}
