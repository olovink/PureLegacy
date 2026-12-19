//! Lua plugin loader.
//!
//! Each plugin is a `.lua` file in the plugins directory. The file must return
//! a table with optional `name`/`version` fields and optional lifecycle
//! functions: `on_load(host)`, `on_enable(host)`, `on_tick(host)` and
//! `on_disable(host)`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use mlua::{Function, Lua, Table, Value};
use tracing::{debug, error, info, warn};

/// State shared between the server and the host functions exposed to Lua.
#[derive(Default)]
pub struct HostState {
    online_players: u32,
    max_players: u32,
    avg_ping_ms: f64,
    tps: f64,
    mspt: f64,
    tick: u64,
    tips: Vec<String>,
    popups: Vec<String>,
    chats: Vec<String>,
}

impl HostState {
    fn take_messages(&mut self) -> (Vec<String>, Vec<String>, Vec<String>) {
        (
            std::mem::take(&mut self.tips),
            std::mem::take(&mut self.popups),
            std::mem::take(&mut self.chats),
        )
    }
}

pub struct LoadedPlugin {
    name: String,
    version: String,
    enabled: bool,
    host: Table,
    on_enable: Option<Function>,
    on_tick: Option<Function>,
    on_disable: Option<Function>,
    // Keep the Lua state alive for as long as any of its handles above exist.
    _lua: Lua,
}

impl LoadedPlugin {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn version(&self) -> &str {
        &self.version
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
        Self {
            plugins: Vec::new(),
            plugins_dir: plugins_dir.into(),
            host_state: Rc::new(RefCell::new(HostState::default())),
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

    /// Publish the current server metrics to the host functions.
    pub fn set_host_metrics(
        &mut self,
        online_players: u32,
        max_players: u32,
        avg_ping_ms: f64,
        tps: f64,
        mspt: f64,
        tick: u64,
    ) {
        let mut state = self.host_state.borrow_mut();
        state.online_players = online_players;
        state.max_players = max_players;
        state.avg_ping_ms = avg_ping_ms;
        state.tps = tps;
        state.mspt = mspt;
        state.tick = tick;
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

        if self.plugins.iter().any(|p| p.name == name) {
            return Err(format!("duplicate plugin name '{name}'"));
        }

        let host = host_table(&lua, self.host_state.clone(), &name)
            .map_err(|e| format!("could not create host API: {e}"))?;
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

        if let Some(f) = &on_load {
            call_lifecycle(f, &host).map_err(|e| format!("on_load failed: {e}"))?;
        }

        self.plugins.push(LoadedPlugin {
            name: name.clone(),
            version,
            enabled: false,
            host,
            on_enable,
            on_tick,
            on_disable,
            _lua: lua,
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

    /// Tick enabled plugins and return queued tip/popup/chat messages.
    pub fn tick(&mut self) -> (Vec<String>, Vec<String>, Vec<String>) {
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
        self.host_state.borrow_mut().take_messages()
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

fn host_table(lua: &Lua, state: Rc<RefCell<HostState>>, plugin_name: &str) -> mlua::Result<Table> {
    let host = lua.create_table()?;

    let s = state.clone();
    host.set(
        "online_players",
        lua.create_function(move |_, ()| Ok(s.borrow().online_players))?,
    )?;

    let s = state.clone();
    host.set(
        "max_players",
        lua.create_function(move |_, ()| Ok(s.borrow().max_players))?,
    )?;

    let s = state.clone();
    host.set(
        "avg_ping_ms",
        lua.create_function(move |_, ()| Ok(s.borrow().avg_ping_ms))?,
    )?;

    let s = state.clone();
    host.set("tps", lua.create_function(move |_, ()| Ok(s.borrow().tps))?)?;

    let s = state.clone();
    host.set(
        "mspt",
        lua.create_function(move |_, ()| Ok(s.borrow().mspt))?,
    )?;

    let s = state.clone();
    host.set(
        "tick",
        lua.create_function(move |_, ()| Ok(s.borrow().tick))?,
    )?;

    let name = plugin_name.to_string();
    host.set(
        "log",
        lua.create_function(move |_, (level, message): (u32, String)| {
            match level {
                0 => error!(target: "purelegacy::plugin", plugin = %name, "{message}"),
                1 => warn!(target: "purelegacy::plugin", plugin = %name, "{message}"),
                2 => debug!(target: "purelegacy::plugin", plugin = %name, "{message}"),
                _ => info!(target: "purelegacy::plugin", plugin = %name, "{message}"),
            }
            Ok(())
        })?,
    )?;

    let s = state.clone();
    host.set(
        "broadcast_tip",
        lua.create_function(move |_, message: String| {
            s.borrow_mut().tips.push(message);
            Ok(())
        })?,
    )?;

    let s = state.clone();
    host.set(
        "broadcast_popup",
        lua.create_function(move |_, message: String| {
            s.borrow_mut().popups.push(message);
            Ok(())
        })?,
    )?;

    let s = state;
    host.set(
        "broadcast_chat",
        lua.create_function(move |_, message: String| {
            s.borrow_mut().chats.push(message);
            Ok(())
        })?,
    )?;

    Ok(host)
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

    #[test]
    fn loads_and_ticks_lua_plugin() {
        let dir = temp_plugin_dir("tick");
        std::fs::write(
            dir.join("hello.lua"),
            r#"
            local plugin = { name = "hello", version = "1.0.0" }
            function plugin.on_tick(host)
                host.broadcast_chat("tick " .. host.tick())
            end
            return plugin
            "#,
        )
        .unwrap();

        let mut manager = PluginManager::new(&dir);
        manager.load_all();
        assert_eq!(manager.count(), 1);
        assert_eq!(manager.enabled_count(), 1);

        manager.set_host_metrics(3, 20, 12.5, 20.0, 1.5, 42);
        let (tips, popups, chats) = manager.tick();
        assert!(tips.is_empty());
        assert!(popups.is_empty());
        assert_eq!(chats, vec!["tick 42".to_string()]);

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
}
