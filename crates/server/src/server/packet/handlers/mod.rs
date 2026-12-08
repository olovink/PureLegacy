//! MCPE packet dispatch and handlers (protocol 113 / 1.1.0.55).

use protocol::{batch, ids};
use std::net::SocketAddr;
use tracing::{debug, warn};

use crate::server::Server;

mod blocks;
mod combat;
mod command;
mod interaction;
mod inventory;
mod login;
mod misc;
mod movement;

impl Server {
    pub(crate) fn handle_game_packet(&mut self, addr: SocketAddr, payload: &[u8]) {
        let _prof = crate::profiler::scope("server.handle_game_packet");
        {
            let preview_len = payload.len().min(64);
            let mut hex = String::with_capacity(preview_len * 2);
            for b in &payload[..preview_len] {
                use std::fmt::Write as _;
                let _ = write!(&mut hex, "{:02x}", b);
            }
            tracing::trace!(
                %addr,
                payload_len = payload.len(),
                first_byte = payload.first().copied().unwrap_or(0),
                preview_len,
                preview_hex = %hex,
                "incoming game packet"
            );
        }
        // Decrypt when the connection has switched to encrypted transport.
        let decrypted;
        let payload: &[u8] = match self.players.get_mut(&addr).and_then(|p| p.cipher.as_mut()) {
            Some(cipher) => match protocol::encryption::decrypt_batch(cipher, payload) {
                Ok(plain) => {
                    decrypted = plain;
                    &decrypted
                }
                Err(e) => {
                    warn!(%addr, error = e, "encrypted packet decrypt failed");
                    return;
                }
            },
            None => payload,
        };
        let pkts = if payload.first() == Some(&ids::BATCH) {
            match batch::decode(payload) {
                Ok(p) => p,
                Err(e) => {
                    let preview_len = payload.len().min(64);
                    let mut hex = String::with_capacity(preview_len * 2);
                    for b in &payload[..preview_len] {
                        use std::fmt::Write as _;
                        let _ = write!(&mut hex, "{:02x}", b);
                    }
                    // Fallback diagnostic/compat: some clients may send a raw
                    // uncompressed packet inside 0xFE without length-prefix batch
                    // framing. Try it only after normal batch decode fails.
                    let body = &payload[1..];
                    let fallback_id = body.first().copied();
                    let fallback_name = fallback_id.map(ids::name).unwrap_or("empty");
                    let known_fallback = fallback_id.is_some_and(ids::is_known);
                    warn!(
                        %addr,
                        error=%e,
                        payload_len=payload.len(),
                        first_byte=payload.first().copied().unwrap_or(0),
                        preview_len,
                        preview_hex=%hex,
                        fallback_id=?fallback_id,
                        fallback_name,
                        known_fallback,
                        "bad batch; trying raw single-packet fallback"
                    );
                    if body.is_empty() || !known_fallback {
                        return;
                    }
                    vec![body.to_vec()]
                }
            }
        } else {
            vec![payload.to_vec()]
        };
        for pkt in pkts {
            if pkt.is_empty() {
                continue;
            }
            let id = pkt[0];
            tracing::trace!(%addr, id, name=ids::name(id), len=pkt.len(), "game packet");
            if let Err(e) = self.handle_mcpe(addr, id, &pkt[1..]) {
                let body_len = pkt.len().saturating_sub(1);
                // Parsing behavior is unchanged; this only enriches the log line.
                warn!(%addr, id, name=ids::name(id), len=body_len, error=%e, "handler error");
                if id == ids::COMMAND_STEP {
                    // TEMP diagnostics (debug level, not warn-spam): raw body to
                    // pinpoint the failing field. No hex dependency; ASCII-hex.
                    let body = &pkt[1..];
                    let mut hex = String::with_capacity(body.len() * 2);
                    for b in body {
                        use std::fmt::Write as _;
                        let _ = write!(hex, "{b:02x}");
                    }
                    debug!(%addr, id, body_len, %hex, "command-step raw body");
                }
            }
        }
    }

    pub(crate) fn handle_mcpe(
        &mut self,
        addr: SocketAddr,
        id: u8,
        body: &[u8],
    ) -> Result<(), String> {
        match id {
            ids::LOGIN => self.handle_login(addr, body),
            ids::RESOURCE_PACK_CLIENT_RESPONSE => self.handle_resource_pack_response(addr, body),
            ids::REQUEST_CHUNK_RADIUS => self.handle_request_chunk_radius(addr, body),
            ids::MOVE_PLAYER => self.handle_move_player(addr, body),
            ids::TEXT => self.handle_text(addr, body),
            ids::PLAYER_ACTION => self.handle_player_action(addr, body),
            ids::USE_ITEM => self.handle_use_item(addr, body),
            ids::REMOVE_BLOCK => self.handle_remove_block(addr, body),
            ids::ANIMATE => self.handle_animate(addr, body),
            ids::MOB_EQUIPMENT => self.handle_mob_equipment(addr, body),
            ids::MOB_ARMOR_EQUIPMENT => self.handle_mob_armor_equipment(addr, body),
            ids::INTERACT => self.handle_interact(addr, body),
            ids::CONTAINER_CLOSE => self.handle_container_close(addr, body),
            ids::CONTAINER_SET_SLOT => self.handle_container_set_slot(addr, body),
            ids::ENTITY_EVENT => self.handle_entity_event(addr, body),
            ids::RESPAWN => self.handle_respawn(addr, body),
            ids::COMMAND_STEP => self.handle_command_step(addr, body),
            ids::DROP_ITEM => self.handle_drop_item(addr, body),
            ids::LEVEL_SOUND_EVENT => self.handle_level_sound_event(addr, body),
            // Each client packet below parses its full protocol-113 payload and
            // applies it to server state or answers the client.
            ids::RIDER_JUMP => self.handle_rider_jump(addr, body),
            ids::BLOCK_PICK_REQUEST => self.handle_block_pick_request(addr, body),
            ids::ENTITY_FALL => self.handle_entity_fall(addr, body),
            ids::PLAYER_INPUT => self.handle_player_input(addr, body),
            ids::MAP_INFO_REQUEST => self.handle_map_info_request(addr, body),
            ids::ITEM_FRAME_DROP_ITEM => self.handle_item_frame_drop_item(addr, body),
            ids::RESOURCE_PACK_CHUNK_REQUEST => self.handle_resource_pack_chunk_request(addr, body),
            ids::CRAFTING_EVENT => self.handle_crafting_event(addr, body),
            ids::PURCHASE_RECEIPT => self.handle_purchase_receipt(addr, body),
            ids::INVENTORY_ACTION => self.handle_inventory_action(addr, body),
            ids::COMMAND_BLOCK_UPDATE => self.handle_command_block_update(addr, body),
            ids::SIMPLE_EVENT => self.handle_simple_event(addr, body),
            ids::EVENT => self.handle_event(addr, body),
            ids::ADVENTURE_SETTINGS => self.handle_adventure_settings(addr, body),
            // The handshake packet has no payload. Offline-auth clients normally
            // skip it, but accepting it keeps us compatible with clients that
            // still send one.
            ids::CLIENT_TO_SERVER_HANDSHAKE => {
                if !body.is_empty() {
                    return Err("ClientToServerHandshake must be empty".to_string());
                }
                self.handle_client_to_server_handshake(addr)
            }
            ids::BLOCK_ENTITY_DATA => self.handle_block_entity_data(addr, body),
            // Gamemode requests are applied for operators and otherwise answered
            // with the server's authoritative mode.
            ids::SET_PLAYER_GAME_TYPE => self.handle_set_player_game_type(addr, body),
            ids::SPAWN_EXPERIENCE_ORB => self.handle_spawn_experience_orb(addr, body),
            ids::SHOW_CREDITS => self.handle_show_credits(addr, body),
            ids::BOSS_EVENT => self.handle_boss_event(addr, body),
            // Only explicitly verified serverв†’client packet ids may be accepted
            // without inbound parsing. Every serverbound packet above has a
            // dedicated parser and handler.
            _ if ids::is_clientbound_only(id) => {
                debug!(
                    %addr,
                    id,
                    name = ids::name(id),
                    len = body.len(),
                    "clientbound-only packet accepted on inbound connection"
                );
                Ok(())
            }
            _ => Err(format!("unknown packet id 0x{id:02x}")),
        }
    }
}
