use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use mlua::{Function, Lua, MultiValue, RegistryKey, Table, Value};
use tracing::{debug, error, info, warn};

/// Snapshot of an online player exposed to Lua plugins.
#[derive(Clone, Debug)]
pub struct PlayerInfo {
    pub name: String,
    pub display_name: String,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub health: i32,
    pub gamemode: i32,
    pub ping_ms: f64,
}

/// Action requested by a plugin, executed by the server after the plugin tick/event.
#[derive(Clone, Debug)]
pub enum PluginAction {
    SendMessage { player: String, message: String },
    Kick { player: String, reason: String },
    RunCommand { command: String },
}

/// Public metadata for a command registered by a Lua plugin.
#[derive(Clone, Debug)]
pub struct PluginCommandInfo {
    pub name: String,
    pub description: String,
    pub permission: String,
    pub plugin_name: String,
}

/// Result of invoking a Lua plugin command.
#[derive(Default, Debug)]
pub struct PluginCommandResult {
    pub replies: Vec<String>,
    pub stop: bool,
}

struct PluginCommand {
    name: String,
    description: String,
    permission: String,
    key: RegistryKey,
}

pub struct PendingPluginCommand {
    plugin_name: String,
    name: String,
    description: String,
    permission: String,
    key: RegistryKey,
}

pub struct PendingTask {
    pub id: u64,
    pub plugin_name: String,
    pub interval_ticks: Option<u64>,
    pub delay_ticks: u64,
    pub base_tick: u64,
    pub key: RegistryKey,
}

struct ScheduledTask {
    id: u64,
    interval_ticks: Option<u64>,
    next_tick: u64,
    key: RegistryKey,
}

/// State shared between the server and the host functions exposed to Lua.
#[derive(Default)]
pub struct HostState {
    pub online_players: u32,
    pub max_players: u32,
    pub avg_ping_ms: f64,
    pub tps: f64,
    pub mspt: f64,
    pub tick: u64,
    pub next_task_id: u64,
    pub players: Vec<PlayerInfo>,
    pub tips: Vec<String>,
    pub popups: Vec<String>,
    pub chats: Vec<String>,
    pub actions: Vec<PluginAction>,
    pub pending_tasks: Vec<PendingTask>,
    pub cancelled_tasks: Vec<u64>,
    pub pending_commands: Vec<PendingPluginCommand>,
}

impl HostState {
    fn take_messages(&mut self) -> PluginOutput {
        PluginOutput {
            tips: std::mem::take(&mut self.tips),
            popups: std::mem::take(&mut self.popups),
            chats: std::mem::take(&mut self.chats),
            actions: std::mem::take(&mut self.actions),
        }
    }
}

#[derive(Default)]
pub struct PluginOutput {
    pub tips: Vec<String>,
    pub popups: Vec<String>,
    pub chats: Vec<String>,
    pub actions: Vec<PluginAction>,
}

#[derive(Clone, Debug)]
pub struct BlockEventInfo {
    pub player: PlayerInfo,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub block_id: u8,
    pub block_meta: u8,
    pub face: i8,
}

pub struct LoadedPlugin {
    name: String,
    version: String,
    description: String,
    enabled: bool,
    host: Table,
    on_enable: Option<Function>,
    on_tick: Option<Function>,
    on_disable: Option<Function>,
    on_player_join: Option<Function>,
    on_player_quit: Option<Function>,
    on_player_chat: Option<Function>,
    on_player_death: Option<Function>,
    on_player_respawn: Option<Function>,
    on_block_break: Option<Function>,
    on_block_place: Option<Function>,
    tasks: Vec<ScheduledTask>,
    commands: Vec<PluginCommand>,
    // Keep the Lua state alive for as long as any of its handles above exist.
    lua: Lua,
}

impl LoadedPlugin {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }
}

pub struct PluginManager {
    plugins: Vec<LoadedPlugin>,
    plugins_dir: PathBuf,
    host_state: Rc<RefCell<HostState>>,
}

impl PluginManager {
    pub fn new(plugins_dir: impl Into<PathBuf>) -> Self {
        let mut host_state = HostState::default();
        host_state.next_task_id = 1;
        Self {
            plugins: Vec::new(),
            plugins_dir: plugins_dir.into(),
            host_state: Rc::new(RefCell::new(host_state)),
        }
    }

    pub fn plugins_dir(&self) -> &Path {
        &self.plugins_dir
    }

    pub fn plugins(&self) -> &[LoadedPlugin] {
        &self.plugins
    }

    pub fn count(&self) -> usize {
        self.plugins.len()
    }

    pub fn enabled_count(&self) -> usize {
        self.plugins.iter().filter(|p| p.enabled).count()
    }

    /// Metadata for every command registered by enabled plugins.
    pub fn command_specs(&self) -> Vec<PluginCommandInfo> {
        let mut out = Vec::new();
        for plugin in &self.plugins {
            if !plugin.enabled {
                continue;
            }
            for cmd in &plugin.commands {
                out.push(PluginCommandInfo {
                    name: cmd.name.clone(),
                    description: cmd.description.clone(),
                    permission: cmd.permission.clone(),
                    plugin_name: plugin.name.clone(),
                });
            }
        }
        out
    }

    /// Look up an enabled plugin command by name (case-insensitive).
    pub fn find_command(&self, name: &str) -> Option<PluginCommandInfo> {
        let needle = name.trim().trim_start_matches('/');
        for plugin in &self.plugins {
            if !plugin.enabled {
                continue;
            }
            for cmd in &plugin.commands {
                if cmd.name.eq_ignore_ascii_case(needle) {
                    return Some(PluginCommandInfo {
                        name: cmd.name.clone(),
                        description: cmd.description.clone(),
                        permission: cmd.permission.clone(),
                        plugin_name: plugin.name.clone(),
                    });
                }
            }
        }
        None
    }

    /// Publish current server metrics and player snapshots to Lua.
    pub fn set_host_metrics(
        &mut self,
        online_players: u32,
        max_players: u32,
        avg_ping_ms: f64,
        tps: f64,
        mspt: f64,
        tick: u64,
        players: Vec<PlayerInfo>,
    ) {
        let mut state = self.host_state.borrow_mut();
        state.online_players = online_players;
        state.max_players = max_players;
        state.avg_ping_ms = avg_ping_ms;
        state.tps = tps;
        state.mspt = mspt;
        state.tick = tick;
        state.players = players;
    }

    pub fn take_output(&mut self) -> PluginOutput {
        self.host_state.borrow_mut().take_messages()
    }

    /// Load every `.lua` file from the plugins directory and enable it.
    pub fn load_all(&mut self) {
        if let Err(e) = std::fs::create_dir_all(&self.plugins_dir) {
            warn!(
                target: "purelegacy::plugin",
                dir = %self.plugins_dir.display(),
                "Could not create plugins directory: {e}"
            );
            return;
        }

        let mut paths: Vec<PathBuf> = match std::fs::read_dir(&self.plugins_dir) {
            Ok(entries) => entries
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.path())
                .filter(|path| path.extension().is_some_and(|ext| ext == "lua"))
                .collect(),
            Err(e) => {
                warn!(
                    target: "purelegacy::plugin",
                    dir = %self.plugins_dir.display(),
                    "Could not read plugins directory: {e}"
                );
                return;
            }
        };
        paths.sort();

        for path in paths {
            match self.load_plugin(&path) {
                Ok(name) => info!(
                    target: "purelegacy::plugin",
                    plugin = %name,
                    path = %path.display(),
                    "Loaded plugin"
                ),
                Err(e) => warn!(
                    target: "purelegacy::plugin",
                    path = %path.display(),
                    "Failed to load plugin: {e}"
                ),
            }
        }

        self.enable_all();
        self.drain_command_requests();
        info!(
            target: "purelegacy::plugin",
            loaded = self.count(),
            enabled = self.enabled_count(),
            dir = %self.plugins_dir.display(),
            "Plugin loading complete"
        );
    }

    fn load_plugin(&mut self, path: &Path) -> Result<String, String> {
        let source = std::fs::read_to_string(path)
            .map_err(|e| format!("could not read {}: {e}", path.display()))?;
        let lua = Lua::new();
        let chunk_name = path.to_string_lossy();
        let value: Value = lua
            .load(&source)
            .set_name(chunk_name.as_ref())
            .eval()
            .map_err(|e| format!("Lua error: {e}"))?;
        let table = value
            .as_table()
            .ok_or_else(|| "plugin must return a table".to_string())?
            .clone();

        let fallback_name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("unnamed")
            .to_string();
        let name: String = table
            .get::<Option<String>>("name")
            .map_err(|e| format!("invalid plugin name: {e}"))?
            .unwrap_or(fallback_name);
        let version: String = table
            .get::<Option<String>>("version")
            .map_err(|e| format!("invalid plugin version: {e}"))?
            .unwrap_or_else(|| "0.0.0".to_string());
        let description: String = table
            .get::<Option<String>>("description")
            .map_err(|e| format!("invalid plugin description: {e}"))?
            .unwrap_or_default();

        if self.plugins.iter().any(|p| p.name == name) {
            return Err(format!("duplicate plugin name '{name}'"));
        }

        let host = host_table(&lua, self.host_state.clone(), &name)
            .map_err(|e| format!("could not create host API: {e}"))?;
        lua.globals()
            .set("server", &host)
            .map_err(|e| format!("could not expose server API: {e}"))?;
        // Backward-compatible alias.
        lua.globals()
            .set("host", &host)
            .map_err(|e| format!("could not expose host API: {e}"))?;

        let on_load: Option<Function> = table
            .get("on_load")
            .map_err(|e| format!("invalid on_load: {e}"))?;
        let on_enable: Option<Function> = table
            .get("on_enable")
            .map_err(|e| format!("invalid on_enable: {e}"))?;
        let on_tick: Option<Function> = table
            .get("on_tick")
            .map_err(|e| format!("invalid on_tick: {e}"))?;
        let on_disable: Option<Function> = table
            .get("on_disable")
            .map_err(|e| format!("invalid on_disable: {e}"))?;
        let on_player_join: Option<Function> = table
            .get("on_player_join")
            .map_err(|e| format!("invalid on_player_join: {e}"))?;
        let on_player_quit: Option<Function> = table
            .get("on_player_quit")
            .map_err(|e| format!("invalid on_player_quit: {e}"))?;
        let on_player_chat: Option<Function> = table
            .get("on_player_chat")
            .map_err(|e| format!("invalid on_player_chat: {e}"))?;
        let on_player_death: Option<Function> = table
            .get("on_player_death")
            .map_err(|e| format!("invalid on_player_death: {e}"))?;
        let on_player_respawn: Option<Function> = table
            .get("on_player_respawn")
            .map_err(|e| format!("invalid on_player_respawn: {e}"))?;
        let on_block_break: Option<Function> = table
            .get("on_block_break")
            .map_err(|e| format!("invalid on_block_break: {e}"))?;
        let on_block_place: Option<Function> = table
            .get("on_block_place")
            .map_err(|e| format!("invalid on_block_place: {e}"))?;

        if let Some(f) = &on_load {
            call_lifecycle(f, &host).map_err(|e| format!("on_load failed: {e}"))?;
        }

        self.plugins.push(LoadedPlugin {
            name: name.clone(),
            version,
            description,
            enabled: false,
            host,
            on_enable,
            on_tick,
            on_disable,
            on_player_join,
            on_player_quit,
            on_player_chat,
            on_player_death,
            on_player_respawn,
            on_block_break,
            on_block_place,
            tasks: Vec::new(),
            commands: Vec::new(),
            lua,
        });
        Ok(name)
    }

    fn enable_all(&mut self) {
        for plugin in &mut self.plugins {
            match &plugin.on_enable {
                Some(f) => match call_lifecycle(f, &plugin.host) {
                    Ok(()) => {
                        plugin.enabled = true;
                        info!(target: "purelegacy::plugin", plugin = %plugin.name, "Enabled plugin");
                    }
                    Err(e) => warn!(
                        target: "purelegacy::plugin",
                        plugin = %plugin.name,
                        "on_enable failed: {e}; plugin remains disabled"
                    ),
                },
                None => plugin.enabled = true,
            }
        }
    }

    fn drain_task_requests(&mut self) {
        let (pending, cancelled) = {
            let mut st = self.host_state.borrow_mut();
            (
                std::mem::take(&mut st.pending_tasks),
                std::mem::take(&mut st.cancelled_tasks),
            )
        };
        if !cancelled.is_empty() {
            for plugin in &mut self.plugins {
                let mut kept = Vec::new();
                for t in plugin.tasks.drain(..) {
                    if cancelled.contains(&t.id) {
                        let _ = plugin.lua.remove_registry_value(t.key);
                    } else {
                        kept.push(t);
                    }
                }
                plugin.tasks = kept;
            }
        }
        for task in pending {
            let Some(plugin) = self.plugins.iter_mut().find(|p| p.name == task.plugin_name) else {
                continue;
            };
            let next_tick = task.base_tick.saturating_add(task.delay_ticks);
            plugin.tasks.push(ScheduledTask {
                id: task.id,
                interval_ticks: task.interval_ticks,
                next_tick,
                key: task.key,
            });
        }
    }

    fn drain_command_requests(&mut self) {
        let pending = {
            let mut st = self.host_state.borrow_mut();
            std::mem::take(&mut st.pending_commands)
        };
        for req in pending {
            let duplicate = crate::server::command::find(&req.name).is_some()
                || self.plugins.iter().any(|p| {
                    p.commands
                        .iter()
                        .any(|c| c.name.eq_ignore_ascii_case(&req.name))
                });
            if duplicate {
                warn!(
                    target: "purelegacy::plugin",
                    plugin = %req.plugin_name,
                    command = %req.name,
                    "Ignoring duplicate plugin command"
                );
                continue;
            }
            let Some(plugin) = self
                .plugins
                .iter_mut()
                .find(|p| p.name == req.plugin_name)
            else {
                continue;
            };
            if !plugin.enabled {
                continue;
            }
            plugin.commands.push(PluginCommand {
                name: req.name,
                description: req.description,
                permission: req.permission,
                key: req.key,
            });
        }
    }

    /// Invoke a command registered by a Lua plugin.
    pub fn invoke_command(
        &mut self,
        name: &str,
        sender: Option<&str>,
        args: &[String],
    ) -> Result<(PluginCommandResult, PluginOutput), String> {
        self.drain_command_requests();
        let needle = name.trim().trim_start_matches('/');
        let mut found = None;
        for (pi, plugin) in self.plugins.iter().enumerate() {
            if !plugin.enabled {
                continue;
            }
            for (ci, cmd) in plugin.commands.iter().enumerate() {
                if cmd.name.eq_ignore_ascii_case(needle) {
                    found = Some((pi, ci));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let Some((pi, ci)) = found else {
            return Err(format!("plugin command '/{needle}' is not registered"));
        };

        let plugin = &mut self.plugins[pi];
        let cmd = &plugin.commands[ci];
        let replies = Rc::new(RefCell::new(Vec::<String>::new()));
        let ctx = {
            let lua = &plugin.lua;
            let ctx = lua.create_table().map_err(|e| e.to_string())?;
            ctx.set("name", sender.unwrap_or(""))
                .map_err(|e| e.to_string())?;
            ctx.set("display_name", sender.unwrap_or("console"))
                .map_err(|e| e.to_string())?;
            ctx.set("is_console", sender.is_none())
                .map_err(|e| e.to_string())?;
            ctx.set("plugin", plugin.name.as_str())
                .map_err(|e| e.to_string())?;
            let arg_table = lua.create_table().map_err(|e| e.to_string())?;
            for (i, arg) in args.iter().enumerate() {
                arg_table
                    .set(i + 1, arg.as_str())
                    .map_err(|e| e.to_string())?;
            }
            ctx.set("args", arg_table).map_err(|e| e.to_string())?;
            let r = replies.clone();
            ctx.set(
                "reply",
                lua.create_function(move |_, message: String| {
                    r.borrow_mut().push(message);
                    Ok(())
                })
                .map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            ctx
        };

        let handler: Function = plugin
            .lua
            .registry_value(&cmd.key)
            .map_err(|e| e.to_string())?;
        let values: MultiValue = handler
            .call((plugin.host.clone(), ctx))
            .map_err(|e| e.to_string())?;

        let mut stop = false;
        if let Some(value) = values.front() {
            match value {
                Value::Boolean(true) => stop = true,
                Value::String(s) => replies.borrow_mut().push(s.to_string_lossy()),
                _ => {}
            }
        }

        self.drain_command_requests();
        let out = self.take_output();
        let replies = replies.borrow().clone();
        Ok((PluginCommandResult { replies, stop }, out))
    }

    fn run_scheduled_tasks_inner(&mut self) {
        let tick = self.host_state.borrow().tick;
        for plugin in &mut self.plugins {
            if !plugin.enabled {
                continue;
            }
            let mut i = 0;
            while i < plugin.tasks.len() {
                if plugin.tasks[i].next_tick > tick {
                    i += 1;
                    continue;
                }
                let id = plugin.tasks[i].id;
                let interval = plugin.tasks[i].interval_ticks;
                let result = (|| -> Result<(), String> {
                    let f: Function = plugin
                        .lua
                        .registry_value(&plugin.tasks[i].key)
                        .map_err(|e| e.to_string())?;
                    f.call::<()>(plugin.host.clone()).map_err(|e| e.to_string())
                })();
                if let Err(e) = result {
                    warn!(
                        target: "purelegacy::plugin",
                        plugin = %plugin.name,
                        "scheduled task failed: {e}"
                    );
                }

                let Some(pos) = plugin.tasks.iter().position(|t| t.id == id) else {
                    // Task was cancelled by the callback.
                    i = 0;
                    continue;
                };
                if let Some(interval) = interval {
                    plugin.tasks[pos].next_tick = tick.saturating_add(interval.max(1));
                    i = pos + 1;
                } else {
                    let task = plugin.tasks.remove(pos);
                    let _ = plugin.lua.remove_registry_value(task.key);
                    i = pos;
                }
            }
        }
    }

    /// Tick enabled plugins and return queued actions/messages.
    pub fn tick(&mut self) -> PluginOutput {
        self.drain_task_requests();
        self.run_scheduled_tasks_inner();

        for plugin in &mut self.plugins {
            if !plugin.enabled {
                continue;
            }
            let Some(f) = &plugin.on_tick else {
                continue;
            };
            if let Err(e) = call_lifecycle(f, &plugin.host) {
                warn!(
                    target: "purelegacy::plugin",
                    plugin = %plugin.name,
                    "on_tick failed: {e}; plugin disabled"
                );
                plugin.enabled = false;
            }
        }
        self.drain_task_requests();
        self.drain_command_requests();
        self.take_output()
    }

    /// Notify plugins that a player joined.
    pub fn fire_player_join(&mut self, player: PlayerInfo) -> PluginOutput {
        for plugin in &mut self.plugins {
            if !plugin.enabled {
                continue;
            }
            let Some(f) = &plugin.on_player_join else {
                continue;
            };
            if let Err(e) = call_with_player(f, &plugin.host, &plugin.lua, &player) {
                warn!(target: "purelegacy::plugin", plugin = %plugin.name, "on_player_join failed: {e}");
            }
        }
        self.take_output()
    }

    /// Notify plugins that a player quit.
    pub fn fire_player_quit(&mut self, player: PlayerInfo, reason: &str) -> PluginOutput {
        for plugin in &mut self.plugins {
            if !plugin.enabled {
                continue;
            }
            let Some(f) = &plugin.on_player_quit else {
                continue;
            };
            if let Err(e) =
                call_with_player_and_reason(f, &plugin.host, &plugin.lua, &player, reason)
            {
                warn!(target: "purelegacy::plugin", plugin = %plugin.name, "on_player_quit failed: {e}");
            }
        }
        self.take_output()
    }

    /// Notify plugins about chat. Returns false when any plugin cancels the message.
    pub fn fire_player_chat(&mut self, player: PlayerInfo, message: &str) -> (bool, PluginOutput) {
        let mut allowed = true;
        for plugin in &mut self.plugins {
            if !plugin.enabled {
                continue;
            }
            let Some(f) = &plugin.on_player_chat else {
                continue;
            };
            match call_chat_event(f, &plugin.host, &plugin.lua, &player, message) {
                Ok(cancelled) => {
                    if cancelled {
                        allowed = false;
                    }
                }
                Err(e) => {
                    warn!(target: "purelegacy::plugin", plugin = %plugin.name, "on_player_chat failed: {e}");
                }
            }
        }
        (allowed, self.take_output())
    }

    pub fn fire_player_death(&mut self, player: PlayerInfo) -> PluginOutput {
        for plugin in &mut self.plugins {
            if !plugin.enabled {
                continue;
            }
            let Some(f) = &plugin.on_player_death else {
                continue;
            };
            if let Err(e) = call_with_player(f, &plugin.host, &plugin.lua, &player) {
                warn!(target: "purelegacy::plugin", plugin = %plugin.name, "on_player_death failed: {e}");
            }
        }
        self.take_output()
    }

    pub fn fire_player_respawn(&mut self, player: PlayerInfo) -> PluginOutput {
        for plugin in &mut self.plugins {
            if !plugin.enabled {
                continue;
            }
            let Some(f) = &plugin.on_player_respawn else {
                continue;
            };
            if let Err(e) = call_with_player(f, &plugin.host, &plugin.lua, &player) {
                warn!(target: "purelegacy::plugin", plugin = %plugin.name, "on_player_respawn failed: {e}");
            }
        }
        self.take_output()
    }

    /// Notify plugins that a block is being broken. Returns false when cancelled.
    pub fn fire_block_break(&mut self, info: BlockEventInfo) -> (bool, PluginOutput) {
        let mut allowed = true;
        for plugin in &mut self.plugins {
            if !plugin.enabled {
                continue;
            }
            let Some(f) = &plugin.on_block_break else {
                continue;
            };
            match call_block_event(f, &plugin.host, &plugin.lua, &info) {
                Ok(cancelled) => {
                    if cancelled {
                        allowed = false;
                    }
                }
                Err(e) => {
                    warn!(target: "purelegacy::plugin", plugin = %plugin.name, "on_block_break failed: {e}");
                }
            }
        }
        (allowed, self.take_output())
    }

    /// Notify plugins that a block is being placed. Returns false when cancelled.
    pub fn fire_block_place(&mut self, info: BlockEventInfo) -> (bool, PluginOutput) {
        let mut allowed = true;
        for plugin in &mut self.plugins {
            if !plugin.enabled {
                continue;
            }
            let Some(f) = &plugin.on_block_place else {
                continue;
            };
            match call_block_event(f, &plugin.host, &plugin.lua, &info) {
                Ok(cancelled) => {
                    if cancelled {
                        allowed = false;
                    }
                }
                Err(e) => {
                    warn!(target: "purelegacy::plugin", plugin = %plugin.name, "on_block_place failed: {e}");
                }
            }
        }
        (allowed, self.take_output())
    }

    /// Disable and unload all plugins in reverse load order.
    pub fn shutdown(&mut self) {
        for plugin in self.plugins.iter_mut().rev() {
            if !plugin.enabled {
                continue;
            }
            if let Some(f) = &plugin.on_disable {
                if let Err(e) = call_lifecycle(f, &plugin.host) {
                    warn!(
                        target: "purelegacy::plugin",
                        plugin = %plugin.name,
                        "on_disable failed: {e}"
                    );
                }
            }
            for cmd in plugin.commands.drain(..) {
                let _ = plugin.lua.remove_registry_value(cmd.key);
            }
        }
        self.plugins.clear();
    }
}

fn call_lifecycle(f: &Function, host: &Table) -> Result<(), String> {
    let value: Value = f.call(host).map_err(|e| e.to_string())?;
    match value {
        Value::Nil | Value::Boolean(true) => Ok(()),
        Value::Boolean(false) => Err("returned false".to_string()),
        Value::String(s) => Err(s.to_string_lossy()),
        _ => Ok(()),
    }
}

fn player_table(lua: &Lua, player: &PlayerInfo) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    t.set("name", player.name.as_str())?;
    t.set("display_name", player.display_name.as_str())?;
    t.set("x", player.x)?;
    t.set("y", player.y)?;
    t.set("z", player.z)?;
    t.set("yaw", player.yaw)?;
    t.set("pitch", player.pitch)?;
    t.set("health", player.health)?;
    t.set("gamemode", player.gamemode)?;
    t.set("ping", player.ping_ms)?;
    Ok(t)
}

fn call_with_player(
    f: &Function,
    host: &Table,
    lua: &Lua,
    player: &PlayerInfo,
) -> Result<(), String> {
    let p = player_table(lua, player).map_err(|e| e.to_string())?;
    f.call::<()>((host.clone(), p)).map_err(|e| e.to_string())
}

fn call_with_player_and_reason(
    f: &Function,
    host: &Table,
    lua: &Lua,
    player: &PlayerInfo,
    reason: &str,
) -> Result<(), String> {
    let p = player_table(lua, player).map_err(|e| e.to_string())?;
    p.set("reason", reason).map_err(|e| e.to_string())?;
    f.call::<()>((host.clone(), p)).map_err(|e| e.to_string())
}

fn call_chat_event(
    f: &Function,
    host: &Table,
    lua: &Lua,
    player: &PlayerInfo,
    message: &str,
) -> Result<bool, String> {
    let event = lua.create_table().map_err(|e| e.to_string())?;
    event
        .set("name", player.name.as_str())
        .map_err(|e| e.to_string())?;
    event
        .set("display_name", player.display_name.as_str())
        .map_err(|e| e.to_string())?;
    event.set("message", message).map_err(|e| e.to_string())?;
    let values: MultiValue = f.call((host.clone(), event)).map_err(|e| e.to_string())?;
    // Returning false cancels chat. Anything else (nil/true) allows it.
    Ok(matches!(values.front(), Some(Value::Boolean(false))))
}

fn call_block_event(
    f: &Function,
    host: &Table,
    lua: &Lua,
    info: &BlockEventInfo,
) -> Result<bool, String> {
    let event = lua.create_table().map_err(|e| e.to_string())?;
    event
        .set("name", info.player.name.as_str())
        .map_err(|e| e.to_string())?;
    event
        .set("display_name", info.player.display_name.as_str())
        .map_err(|e| e.to_string())?;
    event.set("x", info.x).map_err(|e| e.to_string())?;
    event.set("y", info.y).map_err(|e| e.to_string())?;
    event.set("z", info.z).map_err(|e| e.to_string())?;
    event.set("block_id", info.block_id).map_err(|e| e.to_string())?;
    event
        .set("block_meta", info.block_meta)
        .map_err(|e| e.to_string())?;
    event.set("face", info.face as i32).map_err(|e| e.to_string())?;
    let player = player_table(lua, &info.player).map_err(|e| e.to_string())?;
    event.set("player", player).map_err(|e| e.to_string())?;
    let values: MultiValue = f.call((host.clone(), event)).map_err(|e| e.to_string())?;
    Ok(matches!(values.front(), Some(Value::Boolean(false))))
}

fn host_table(lua: &Lua, state: Rc<RefCell<HostState>>, plugin_name: &str) -> mlua::Result<Table> {
    let server = lua.create_table()?;

    // --- metrics ---
    let s = state.clone();
    server.set(
        "online_players",
        lua.create_function(move |_, ()| Ok(s.borrow().online_players))?,
    )?;
    let s = state.clone();
    server.set(
        "get_online",
        lua.create_function(move |_, ()| Ok(s.borrow().online_players))?,
    )?;
    let s = state.clone();
    server.set(
        "max_players",
        lua.create_function(move |_, ()| Ok(s.borrow().max_players))?,
    )?;
    let s = state.clone();
    server.set(
        "get_max_players",
        lua.create_function(move |_, ()| Ok(s.borrow().max_players))?,
    )?;
    let s = state.clone();
    server.set(
        "avg_ping_ms",
        lua.create_function(move |_, ()| Ok(s.borrow().avg_ping_ms))?,
    )?;
    let s = state.clone();
    server.set("tps", lua.create_function(move |_, ()| Ok(s.borrow().tps))?)?;
    let s = state.clone();
    server.set(
        "get_tps",
        lua.create_function(move |_, ()| Ok(s.borrow().tps))?,
    )?;
    let s = state.clone();
    server.set(
        "mspt",
        lua.create_function(move |_, ()| Ok(s.borrow().mspt))?,
    )?;
    let s = state.clone();
    server.set(
        "get_mspt",
        lua.create_function(move |_, ()| Ok(s.borrow().mspt))?,
    )?;
    let s = state.clone();
    server.set(
        "tick",
        lua.create_function(move |_, ()| Ok(s.borrow().tick))?,
    )?;
    let s = state.clone();
    server.set(
        "get_tick",
        lua.create_function(move |_, ()| Ok(s.borrow().tick))?,
    )?;

    // --- players ---
    let s = state.clone();
    server.set(
        "get_players",
        lua.create_function(move |lua, ()| {
            let players = s.borrow().players.clone();
            let out = lua.create_table()?;
            for (i, p) in players.iter().enumerate() {
                out.set(i + 1, player_table(lua, p)?)?;
            }
            Ok(out)
        })?,
    )?;

    let s = state.clone();
    server.set(
        "get_player",
        lua.create_function(move |lua, name: String| {
            let needle = name.to_ascii_lowercase();
            let players = s.borrow().players.clone();
            for p in &players {
                if p.name.to_ascii_lowercase() == needle {
                    return Ok(Value::Table(player_table(lua, p)?));
                }
            }
            Ok(Value::Nil)
        })?,
    )?;

    // --- messaging ---
    let s = state.clone();
    server.set(
        "broadcast_chat",
        lua.create_function(move |_, message: String| {
            s.borrow_mut().chats.push(message);
            Ok(())
        })?,
    )?;
    let s = state.clone();
    server.set(
        "broadcast_tip",
        lua.create_function(move |_, message: String| {
            s.borrow_mut().tips.push(message);
            Ok(())
        })?,
    )?;
    let s = state.clone();
    server.set(
        "broadcast_popup",
        lua.create_function(move |_, message: String| {
            s.borrow_mut().popups.push(message);
            Ok(())
        })?,
    )?;

    let s = state.clone();
    server.set(
        "send_message",
        lua.create_function(move |_, (player, message): (String, String)| {
            s.borrow_mut()
                .actions
                .push(PluginAction::SendMessage { player, message });
            Ok(())
        })?,
    )?;

    // --- commands ---
    let s = state.clone();
    let pname = plugin_name.to_string();
    server.set(
        "register_command",
        lua.create_function(
            move |lua, (name, description, permission, callback): (String, String, Option<String>, Function)| {
                let name = name.trim().trim_start_matches('/').to_ascii_lowercase();
                if name.is_empty() {
                    return Err(mlua::Error::RuntimeError("command name cannot be empty".to_string()));
                }
                let key = lua.create_registry_value(callback)?;
                s.borrow_mut().pending_commands.push(PendingPluginCommand {
                    plugin_name: pname.clone(),
                    name,
                    description,
                    permission: permission.unwrap_or_else(|| "any".to_string()),
                    key,
                });
                Ok(true)
            },
        )?,
    )?;

    // --- tasks ---
    let s = state.clone();
    let pname = plugin_name.to_string();
    server.set(
        "set_timeout",
        lua.create_function(move |lua, (delay_ticks, callback): (u64, Function)| {
            let key = lua.create_registry_value(callback)?;
            let mut st = s.borrow_mut();
            let id = st.next_task_id.max(1);
            st.next_task_id = id + 1;
            let base_tick = st.tick;
            st.pending_tasks.push(PendingTask {
                id,
                plugin_name: pname.clone(),
                interval_ticks: None,
                delay_ticks,
                base_tick,
                key,
            });
            Ok(id)
        })?,
    )?;

    let s = state.clone();
    let pname = plugin_name.to_string();
    server.set(
        "set_interval",
        lua.create_function(move |lua, (interval_ticks, callback): (u64, Function)| {
            let interval_ticks = interval_ticks.max(1);
            let key = lua.create_registry_value(callback)?;
            let mut st = s.borrow_mut();
            let id = st.next_task_id.max(1);
            st.next_task_id = id + 1;
            let base_tick = st.tick;
            st.pending_tasks.push(PendingTask {
                id,
                plugin_name: pname.clone(),
                interval_ticks: Some(interval_ticks),
                delay_ticks: interval_ticks,
                base_tick,
                key,
            });
            Ok(id)
        })?,
    )?;

    let s = state.clone();
    server.set(
        "cancel_task",
        lua.create_function(move |_, id: u64| {
            s.borrow_mut().cancelled_tasks.push(id);
            Ok(true)
        })?,
    )?;

    // --- actions ---
    let s = state.clone();
    server.set(
        "kick",
        lua.create_function(move |_, (player, reason): (String, Option<String>)| {
            let reason = reason.unwrap_or_else(|| "Kicked by plugin".to_string());
            s.borrow_mut()
                .actions
                .push(PluginAction::Kick { player, reason });
            Ok(())
        })?,
    )?;

    let s = state.clone();
    server.set(
        "run_command",
        lua.create_function(move |_, command: String| {
            s.borrow_mut()
                .actions
                .push(PluginAction::RunCommand { command });
            Ok(())
        })?,
    )?;

    // --- logging ---
    let name = plugin_name.to_string();
    server.set(
        "log",
        lua.create_function(move |_, (level, message): (u32, String)| {
            log_message(&name, level, &message);
            Ok(())
        })?,
    )?;

    let log_table = lua.create_table()?;
    for (fname, level) in [
        ("error", 0u32),
        ("warn", 1u32),
        ("debug", 2u32),
        ("info", 3u32),
    ] {
        let name = plugin_name.to_string();
        log_table.set(
            fname,
            lua.create_function(move |_, message: String| {
                log_message(&name, level, &message);
                Ok(())
            })?,
        )?;
    }
    server.set("logger", log_table)?;

    // Convenience aliases.
    for (fname, level) in [
        ("log_error", 0u32),
        ("log_warn", 1u32),
        ("log_debug", 2u32),
        ("log_info", 3u32),
    ] {
        let name = plugin_name.to_string();
        server.set(
            fname,
            lua.create_function(move |_, message: String| {
                log_message(&name, level, &message);
                Ok(())
            })?,
        )?;
    }

    Ok(server)
}

fn log_message(plugin_name: &str, level: u32, message: &str) {
    match level {
        0 => error!(target: "purelegacy::plugin", plugin = %plugin_name, "{message}"),
        1 => warn!(target: "purelegacy::plugin", plugin = %plugin_name, "{message}"),
        2 => debug!(target: "purelegacy::plugin", plugin = %plugin_name, "{message}"),
        _ => info!(target: "purelegacy::plugin", plugin = %plugin_name, "{message}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_plugin_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("purelegacy-lua-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_player(name: &str) -> PlayerInfo {
        PlayerInfo {
            name: name.to_string(),
            display_name: name.to_string(),
            x: 1.0,
            y: 64.0,
            z: 2.0,
            yaw: 0.0,
            pitch: 0.0,
            health: 20,
            gamemode: 0,
            ping_ms: 12.0,
        }
    }

    #[test]
    fn loads_and_ticks_lua_plugin() {
        let dir = temp_plugin_dir("tick");
        std::fs::write(
            dir.join("hello.lua"),
            r#"
            local plugin = { name = "hello", version = "1.0.0" }
            function plugin.on_tick(server)
                server.broadcast_chat("tick " .. server.tick())
            end
            return plugin
            "#,
        )
        .unwrap();

        let mut manager = PluginManager::new(&dir);
        manager.load_all();
        assert_eq!(manager.count(), 1);
        assert_eq!(manager.enabled_count(), 1);

        manager.set_host_metrics(3, 20, 12.5, 20.0, 1.5, 42, Vec::new());
        let out = manager.tick();
        assert!(out.tips.is_empty());
        assert!(out.popups.is_empty());
        assert_eq!(out.chats, vec!["tick 42".to_string()]);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn failing_tick_disables_plugin() {
        let dir = temp_plugin_dir("failure");
        std::fs::write(
            dir.join("bad.lua"),
            r#"
            local plugin = { name = "bad" }
            function plugin.on_tick()
                error("boom")
            end
            return plugin
            "#,
        )
        .unwrap();

        let mut manager = PluginManager::new(&dir);
        manager.load_all();
        assert_eq!(manager.enabled_count(), 1);

        manager.tick();
        assert_eq!(manager.enabled_count(), 0);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn join_quit_chat_events_and_actions() {
        let dir = temp_plugin_dir("events");
        std::fs::write(
            dir.join("events.lua"),
            r#"
            local plugin = { name = "events", version = "1.0.0" }
            function plugin.on_player_join(server, player)
                server.broadcast_chat("join:" .. player.name)
            end
            function plugin.on_player_quit(server, player)
                server.send_message(player.name, "bye")
            end
            function plugin.on_player_chat(server, event)
                if event.message == "secret" then
                    server.kick(event.name, "nope")
                    return false
                end
            end
            return plugin
            "#,
        )
        .unwrap();

        let mut manager = PluginManager::new(&dir);
        manager.load_all();
        manager.set_host_metrics(1, 20, 0.0, 20.0, 0.1, 1, vec![sample_player("Alex")]);

        let out = manager.fire_player_join(sample_player("Alex"));
        assert_eq!(out.chats, vec!["join:Alex".to_string()]);

        let out = manager.fire_player_quit(sample_player("Alex"), "disconnect");
        assert!(matches!(
            out.actions.as_slice(),
            [PluginAction::SendMessage { player, message }] if player == "Alex" && message == "bye"
        ));

        let (allowed, out) = manager.fire_player_chat(sample_player("Alex"), "hello");
        assert!(allowed);
        assert!(out.actions.is_empty());

        let (allowed, out) = manager.fire_player_chat(sample_player("Alex"), "secret");
        assert!(!allowed);
        assert!(matches!(
            out.actions.as_slice(),
            [PluginAction::Kick { player, reason }] if player == "Alex" && reason == "nope"
        ));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn can_query_players_from_lua() {
        let dir = temp_plugin_dir("players");
        std::fs::write(
            dir.join("players.lua"),
            r#"
            local plugin = { name = "players" }
            function plugin.on_tick(server)
                local list = server.get_players()
                local p = server.get_player("Alex")
                if #list == 1 and p ~= nil then
                    server.broadcast_chat(p.name .. ":" .. tostring(#list))
                end
            end
            return plugin
            "#,
        )
        .unwrap();

        let mut manager = PluginManager::new(&dir);
        manager.load_all();
        manager.set_host_metrics(1, 20, 0.0, 20.0, 0.1, 1, vec![sample_player("Alex")]);
        let out = manager.tick();
        assert_eq!(out.chats, vec!["Alex:1".to_string()]);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn block_events_can_cancel() {
        let dir = temp_plugin_dir("block");
        std::fs::write(
            dir.join("block.lua"),
            r#"
local plugin = { name = "block", version = "1.0.0" }
function plugin.on_block_break(server, event)
  server.broadcast_chat("break:" .. event.block_id .. "@" .. event.x .. "," .. event.y .. "," .. event.z)
  return false
end
function plugin.on_block_place(server, event)
  server.broadcast_chat("place:" .. event.block_id)
  return false
end
return plugin
"#,
        )
        .unwrap();
        let mut manager = PluginManager::new(&dir);
        manager.load_all();
        let (ok, out) = manager.fire_block_break(BlockEventInfo {
            player: sample_player("Alex"),
            x: 1, y: 2, z: 3,
            block_id: 17, block_meta: 0, face: 1,
        });
        assert!(!ok);
        assert_eq!(out.chats, vec!["break:17@1,2,3".to_string()]);
        let (ok2, out2) = manager.fire_block_place(BlockEventInfo {
            player: sample_player("Alex"),
            x: 1, y: 2, z: 3,
            block_id: 4, block_meta: 0, face: 1,
        });
        assert!(!ok2);
        assert_eq!(out2.chats, vec!["place:4".to_string()]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scheduled_tasks_run() {
        let dir = temp_plugin_dir("tasks");
        std::fs::write(
            dir.join("tasks.lua"),
            r#"
            local plugin = { name = "tasks" }
            function plugin.on_enable(server)
                server.set_timeout(2, function(s)
                    s.broadcast_chat("timeout")
                end)
                plugin.interval = server.set_interval(1, function(s)
                    s.broadcast_chat("interval:" .. tostring(s.tick()))
                end)
            end
            function plugin.on_tick(server)
                if server.tick() == 3 and plugin.interval then
                    server.cancel_task(plugin.interval)
                end
            end
            return plugin
            "#,
        )
        .unwrap();

        let mut manager = PluginManager::new(&dir);
        manager.load_all();

        manager.set_host_metrics(0, 20, 0.0, 20.0, 0.0, 1, Vec::new());
        let out = manager.tick();
        assert_eq!(out.chats, vec!["interval:1".to_string()]);

        manager.set_host_metrics(0, 20, 0.0, 20.0, 0.0, 2, Vec::new());
        let mut chats = manager.tick().chats;
        chats.sort();
        assert_eq!(chats, vec!["interval:2".to_string(), "timeout".to_string()]);

        manager.set_host_metrics(0, 20, 0.0, 20.0, 0.0, 3, Vec::new());
        let out = manager.tick();
        assert_eq!(out.chats, vec!["interval:3".to_string()]);

        manager.set_host_metrics(0, 20, 0.0, 20.0, 0.0, 4, Vec::new());
        let out = manager.tick();
        assert!(out.chats.is_empty());

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn plugin_commands_can_reply() {
        let dir = temp_plugin_dir("commands");
        std::fs::write(
            dir.join("commands.lua"),
            r#"
            local plugin = { name = "commands" }
            function plugin.on_enable(server)
                server.register_command("pingpong", "Replies with pong", "any", function(server, ctx)
                    ctx.reply("pong:" .. table.concat(ctx.args, ",") .. ":" .. (ctx.is_console and "console" or ctx.name))
                end)
            end
            return plugin
            "#,
        )
        .unwrap();

        let mut manager = PluginManager::new(&dir);
        manager.load_all();

        let spec = manager.find_command("PINGPONG").unwrap();
        assert_eq!(spec.description, "Replies with pong");
        assert_eq!(spec.permission, "any");

        let (result, out) = manager
            .invoke_command("pingpong", Some("Alex"), &["a".into(), "b".into()])
            .unwrap();
        assert_eq!(result.replies, vec!["pong:a,b:Alex".to_string()]);
        assert!(!result.stop);
        assert!(out.chats.is_empty());

        std::fs::remove_dir_all(&dir).unwrap();
    }
}





