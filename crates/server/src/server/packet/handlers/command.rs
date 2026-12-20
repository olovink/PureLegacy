use protocol::packets::{
    self, TEXT_ANNOUNCEMENT, TEXT_CHAT, TEXT_RAW, TEXT_TRANSLATION, TEXT_WHISPER,
};
use std::net::SocketAddr;
use tracing::{debug, info};

use crate::server::Server;

impl Server {
    pub(super) fn handle_text(&mut self, addr: SocketAddr, body: &[u8]) -> Result<(), String> {
        let i = packets::parse_text(body).map_err(|e| e.to_string())?;
        let Some(p) = self.players.get(&addr) else {
            return Ok(());
        };
        if !p.is_spawned() || p.dead {
            return Ok(());
        }
        let name = p.name.clone();
        match i.kind {
            TEXT_CHAT | TEXT_RAW | TEXT_WHISPER | TEXT_ANNOUNCEMENT => {
                // The server always uses the authenticated player name as the
                // chat source, never the client-supplied `source` field.
                let msg = i.message.trim().to_string();
                if msg.is_empty() {
                    return Ok(());
                }
                if let Some(command) = msg.strip_prefix('/') {
                    self.handle_command(addr, command);
                    return Ok(());
                }

                let player_info = self.player_info_snapshot(addr);
                let mut allowed = true;
                if let Some(info) = player_info {
                    let (ok, out) = self.plugins.fire_player_chat(info, &msg);
                    allowed = ok;
                    self.apply_plugin_output(out);
                }
                if !allowed {
                    return Ok(());
                }

                self.broadcast(&[packets::text_chat(&name, &msg)], None);
                info!("<{}> {}", name, msg);
            }
            TEXT_TRANSLATION => {
                // Common chat translation, plus a readable fallback for any
                // other translation key. Parameters are used verbatim.
                let text = if i.message == "chat.type.text" && i.parameters.len() >= 2 {
                    format!("<{}> {}", i.parameters[0], i.parameters[1])
                } else if i.parameters.is_empty() {
                    i.message.clone()
                } else {
                    format!("{} {}", i.message, i.parameters.join(" "))
                };
                let text = text.trim().to_string();
                if text.is_empty() {
                    return Ok(());
                }
                self.broadcast(&[packets::text_system(&text)], None);
                info!("[{}] {}", name, text);
            }
            other => {
                // Popup/tip/system text may only be authored by the server.
                debug!(%addr, kind = other, "ignored client-authored text type");
            }
        }
        Ok(())
    }

    pub(super) fn handle_command(&mut self, addr: SocketAddr, cmd: &str) {
        let name = self
            .players
            .get(&addr)
            .map(|p| p.name.as_str())
            .unwrap_or("?");
        tracing::info!("{} issued server command: /{}", name, cmd);
        let parsed = crate::server::command::parse(cmd);
        if crate::server::command::execute(self, addr, parsed) {
            // `/stop` from a player: main breaks its loop on this flag.
            self.stop_requested = true;
        }
    }

    pub(super) fn handle_command_step(
        &mut self,
        addr: SocketAddr,
        body: &[u8],
    ) -> Result<(), String> {
        const MAX_COMMAND_STEP_LENGTH: usize = 4096;
        const MAX_COMMAND_ORIGIN_LENGTH: usize = 256;
        // Lenient parse for command execution: strict on required `CommandStep`
        // fields, tolerant of missing/short `CommandOriginData`. Fixes `id=79`
        // `unexpected end of packet` from clients that don't send full origin.
        let i = packets::parse_command_step_lenient(body).map_err(|e| e.to_string())?;
        let player = self.players.get(&addr);
        if !player.is_some_and(|p| p.is_spawned() && !p.dead) {
            return Ok(());
        }
        if i.command.len() > MAX_COMMAND_STEP_LENGTH
            || i.overload.len() > MAX_COMMAND_ORIGIN_LENGTH
            || i.input_json.len() > MAX_COMMAND_STEP_LENGTH
            || i.output_json.len() > MAX_COMMAND_STEP_LENGTH
            || i.origin.origin_type.len() > MAX_COMMAND_ORIGIN_LENGTH
            || i.origin.request_id.len() > MAX_COMMAND_ORIGIN_LENGTH
        {
            return Ok(());
        }
        debug!(
            %addr,
            overload = %i.overload,
            uvar1 = i.uvar1,
            current_step = i.current_step,
            done = i.done,
            client_id = i.client_id,
            output_len = i.output_json.len(),
            origin_type = %i.origin.origin_type,
            origin_uuid = ?i.origin.uuid,
            origin_request_id = %i.origin.request_id,
            origin_actor_id = i.origin.player_actor_unique_id,
            "command step"
        );
        // Origin data identifies the request but never grants permissions;
        // permissions are checked again for the authenticated player by
        // `command::execute`. We no longer drop `CommandStep` solely because
        // `done` is false or `origin_type` isn't `"player"`, so clients whose
        // protocol-113 packets omit full `CommandOriginData` still execute.
        // Required fields + `is_spawned`/`!dead` + `MAX_*` + JSON validity
        // above still apply.
        if (!i.input_json.is_empty()
            && serde_json::from_str::<serde_json::Value>(&i.input_json).is_err())
            || (!i.output_json.is_empty()
                && serde_json::from_str::<serde_json::Value>(&i.output_json).is_err())
        {
            return Ok(());
        }
        let mut cmd = i.command.trim().trim_start_matches('/').to_string();
        if let Ok(args) = serde_json::from_str::<serde_json::Value>(&i.input_json) {
            let push_arg = |cmd: &mut String, v: &serde_json::Value| {
                let s = match v {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Number(n) => n.to_string(),
                    serde_json::Value::Bool(b) => b.to_string(),
                    serde_json::Value::Object(o) => {
                        // common MCPE arg shapes: {"value":...} or {"selector":...}
                        if let Some(v) = o
                            .get("value")
                            .or_else(|| o.get("selector"))
                            .or_else(|| o.get("name"))
                        {
                            match v {
                                serde_json::Value::String(s) => s.clone(),
                                serde_json::Value::Number(n) => n.to_string(),
                                serde_json::Value::Bool(b) => b.to_string(),
                                other => other.to_string().trim_matches('"').to_string(),
                            }
                        } else {
                            String::new()
                        }
                    }
                    serde_json::Value::Null => String::new(),
                    other => other.to_string(),
                };
                let s = s.trim().to_string();
                if !s.is_empty() {
                    cmd.push(' ');
                    cmd.push_str(&s);
                }
            };
            match &args {
                serde_json::Value::Array(arr) => {
                    for arg in arr {
                        push_arg(&mut cmd, arg);
                    }
                }
                serde_json::Value::Object(o) => {
                    // If it's a single arg object like {"type":"int","value":1}, extract it;
                    // otherwise treat as map of param->value (e.g. {"mode":"1"}).
                    let is_arg_obj = o.contains_key("type")
                        && (o.contains_key("value")
                            || o.contains_key("selector")
                            || o.contains_key("name"));
                    if is_arg_obj {
                        push_arg(&mut cmd, &args);
                    } else {
                        for (_k, v) in o {
                            push_arg(&mut cmd, v);
                        }
                    }
                }
                _ => {}
            }
        }
        if !cmd.is_empty() {
            self.handle_command(addr, &cmd);
        }
        Ok(())
    }
}
