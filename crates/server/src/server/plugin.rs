// Plugin ABI surface is consumed dynamically by loaded plugins.
#![allow(dead_code)]

use std::ffi::{c_char, c_void, CStr, CString};
use std::path::{Path, PathBuf};

use tracing::{error, info, warn};

/// Current host plugin ABI version.
pub const PLUGIN_API_VERSION: u32 = 1;

#[repr(u32)]
#[derive(Clone, Copy, Debug)]
pub enum PluginLogLevel {
    Error = 1,
    Warn = 2,
    Info = 3,
    Debug = 4,
}

unsafe extern "C" fn host_log(level: u32, msg: *const c_char) {
    if msg.is_null() {
        return;
    }
    let text = unsafe { CStr::from_ptr(msg) }
        .to_string_lossy()
        .into_owned();
    match level {
        x if x == PluginLogLevel::Error as u32 => error!(target: "purelegacy::plugin", "{text}"),
        x if x == PluginLogLevel::Warn as u32 => warn!(target: "purelegacy::plugin", "{text}"),
        x if x == PluginLogLevel::Debug as u32 => {
            tracing::debug!(target: "purelegacy::plugin", "{text}")
        }
        _ => info!(target: "purelegacy::plugin", "{text}"),
    }
}

unsafe extern "C" fn host_get_online_players(ctx: *mut c_void) -> u32 {
    let Some(state) = (unsafe { HostState::from_ctx(ctx) }) else {
        return 0;
    };
    state.online_players
}

unsafe extern "C" fn host_get_max_players(ctx: *mut c_void) -> u32 {
    let Some(state) = (unsafe { HostState::from_ctx(ctx) }) else {
        return 0;
    };
    state.max_players
}

unsafe extern "C" fn host_get_tps(ctx: *mut c_void) -> f64 {
    let Some(state) = (unsafe { HostState::from_ctx(ctx) }) else {
        return 0.0;
    };
    state.tps
}

unsafe extern "C" fn host_get_mspt(ctx: *mut c_void) -> f64 {
    let Some(state) = (unsafe { HostState::from_ctx(ctx) }) else {
        return 0.0;
    };
    state.mspt
}

unsafe extern "C" fn host_get_avg_ping_ms(ctx: *mut c_void) -> f64 {
    let Some(state) = (unsafe { HostState::from_ctx(ctx) }) else {
        return 0.0;
    };
    state.avg_ping_ms
}

unsafe extern "C" fn host_broadcast_tip(ctx: *mut c_void, msg: *const c_char) {
    if msg.is_null() {
        return;
    }
    let Some(state) = (unsafe { HostState::from_ctx_mut(ctx) }) else {
        return;
    };
    let text = unsafe { CStr::from_ptr(msg) }
        .to_string_lossy()
        .into_owned();
    state.tip_queue.push(text);
}

unsafe extern "C" fn host_broadcast_popup(ctx: *mut c_void, msg: *const c_char) {
    if msg.is_null() {
        return;
    }
    let Some(state) = (unsafe { HostState::from_ctx_mut(ctx) }) else {
        return;
    };
    let text = unsafe { CStr::from_ptr(msg) }
        .to_string_lossy()
        .into_owned();
    state.popup_queue.push(text);
}

unsafe extern "C" fn host_broadcast_chat(ctx: *mut c_void, msg: *const c_char) {
    if msg.is_null() {
        return;
    }
    let Some(state) = (unsafe { HostState::from_ctx_mut(ctx) }) else {
        return;
    };
    let text = unsafe { CStr::from_ptr(msg) }
        .to_string_lossy()
        .into_owned();
    state.chat_queue.push(text);
}

static HOST_API: HostApi = HostApi {
    api_version: PLUGIN_API_VERSION,
    log: host_log,
    get_online_players: host_get_online_players,
    get_max_players: host_get_max_players,
    get_tps: host_get_tps,
    get_mspt: host_get_mspt,
    get_avg_ping_ms: host_get_avg_ping_ms,
    broadcast_tip: host_broadcast_tip,
    broadcast_popup: host_broadcast_popup,
    broadcast_chat: host_broadcast_chat,
};

/// Host API passed to plugins. Function pointers are C ABI.
#[repr(C)]
pub struct HostApi {
    pub api_version: u32,
    pub log: unsafe extern "C" fn(level: u32, msg: *const c_char),
    pub get_online_players: unsafe extern "C" fn(ctx: *mut c_void) -> u32,
    pub get_max_players: unsafe extern "C" fn(ctx: *mut c_void) -> u32,
    pub get_tps: unsafe extern "C" fn(ctx: *mut c_void) -> f64,
    pub get_mspt: unsafe extern "C" fn(ctx: *mut c_void) -> f64,
    pub get_avg_ping_ms: unsafe extern "C" fn(ctx: *mut c_void) -> f64,
    pub broadcast_tip: unsafe extern "C" fn(ctx: *mut c_void, msg: *const c_char),
    pub broadcast_popup: unsafe extern "C" fn(ctx: *mut c_void, msg: *const c_char),
    // ABI v1 extension (appended for backward compat; old plugins don't read past this).
    pub broadcast_chat: unsafe extern "C" fn(ctx: *mut c_void, msg: *const c_char),
}

/// Plugin metadata returned by the plugin.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PluginInfo {
    pub api_version: u32,
    pub name: *const c_char,
    pub version: *const c_char,
    /// Optional human-readable description. May be null.
    pub description: *const c_char,
}

/// Plugin descriptor exported by a dynamic library.
///
/// The pointer returned by `purelegacy_plugin()` must remain valid until the
/// library is unloaded (i.e. after `on_disable` returns).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PluginApi {
    pub info: PluginInfo,
    /// Called after the library is loaded. Return 0 for success.
    pub on_load: Option<unsafe extern "C" fn(host: *const HostApi, ctx: *mut c_void) -> i32>,
    /// Called after all plugins are loaded. Return 0 for success.
    pub on_enable: Option<unsafe extern "C" fn(host: *const HostApi, ctx: *mut c_void) -> i32>,
    /// Called during server shutdown / plugin unload.
    pub on_disable: Option<unsafe extern "C" fn(host: *const HostApi, ctx: *mut c_void)>,
    /// Called every server tick (20 TPS target). Optional.
    pub on_tick: Option<unsafe extern "C" fn(host: *const HostApi, ctx: *mut c_void)>,
}

/// Mutable state exposed to plugin host callbacks.
#[derive(Default)]
pub struct HostState {
    pub online_players: u32,
    pub max_players: u32,
    pub avg_ping_ms: f64,
    pub tps: f64,
    pub mspt: f64,
    pub tick: u64,
    pub tip_queue: Vec<String>,
    pub popup_queue: Vec<String>,
    pub chat_queue: Vec<String>,
}

impl HostState {
    unsafe fn from_ctx<'a>(ctx: *mut c_void) -> Option<&'a Self> {
        if ctx.is_null() {
            return None;
        }
        Some(&*(ctx as *const HostState))
    }

    unsafe fn from_ctx_mut<'a>(ctx: *mut c_void) -> Option<&'a mut Self> {
        if ctx.is_null() {
            return None;
        }
        Some(&mut *(ctx as *mut HostState))
    }

    pub fn drain_tips(&mut self) -> Vec<String> {
        std::mem::take(&mut self.tip_queue)
    }

    pub fn drain_popups(&mut self) -> Vec<String> {
        std::mem::take(&mut self.popup_queue)
    }

    pub fn drain_chat(&mut self) -> Vec<String> {
        std::mem::take(&mut self.chat_queue)
    }
}

pub struct LoadedPlugin {
    pub name: String,
    pub version: String,
    pub description: String,
    pub path: PathBuf,
    api: PluginApi,
    enabled: bool,
    // Library must be dropped last.
    _lib: libloading::Library,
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
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    fn call_load(&mut self, ctx: *mut c_void) -> bool {
        let Some(on_load) = self.api.on_load else {
            return true;
        };
        let result = unsafe { on_load(&HOST_API as *const HostApi, ctx) };
        if result == 0 {
            true
        } else {
            error!(
                target: "purelegacy::plugin",
                plugin = %self.name,
                code = result,
                "Plugin on_load failed"
            );
            false
        }
    }

    fn call_enable(&mut self, ctx: *mut c_void) -> bool {
        if self.enabled {
            return true;
        }
        let Some(on_enable) = self.api.on_enable else {
            self.enabled = true;
            return true;
        };
        let result = unsafe { on_enable(&HOST_API as *const HostApi, ctx) };
        if result == 0 {
            self.enabled = true;
            true
        } else {
            error!(
                target: "purelegacy::plugin",
                plugin = %self.name,
                code = result,
                "Plugin on_enable failed"
            );
            false
        }
    }

    fn call_disable(&mut self, ctx: *mut c_void) {
        if !self.enabled {
            return;
        }
        if let Some(on_disable) = self.api.on_disable {
            unsafe { on_disable(&HOST_API as *const HostApi, ctx) };
        }
        self.enabled = false;
    }

    fn call_tick(&mut self, ctx: *mut c_void) {
        if !self.enabled {
            return;
        }
        let Some(on_tick) = self.api.on_tick else {
            return;
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
            on_tick(&HOST_API as *const HostApi, ctx)
        }));
        if result.is_err() {
            self.enabled = false;
            error!(
                target: "purelegacy::plugin",
                plugin = %self.name,
                "Plugin panicked during on_tick; plugin disabled"
            );
        }
    }
}

impl Drop for LoadedPlugin {
    fn drop(&mut self) {
        if self.enabled {
            if let Some(on_disable) = self.api.on_disable {
                // No host context during drop; pass null.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
                    on_disable(&HOST_API as *const HostApi, std::ptr::null_mut())
                }));
                if result.is_err() {
                    error!(
                        target: "purelegacy::plugin",
                        plugin = %self.name,
                        "Plugin panicked during on_disable"
                    );
                }
            }
            self.enabled = false;
        }
    }
}

pub struct PluginManager {
    plugins: Vec<LoadedPlugin>,
    plugins_dir: PathBuf,
    host_state: Box<HostState>,
}

impl Default for PluginManager {
    fn default() -> Self {
        Self::new("plugins")
    }
}

impl PluginManager {
    pub fn new(plugins_dir: impl Into<PathBuf>) -> Self {
        Self {
            plugins: Vec::new(),
            plugins_dir: plugins_dir.into(),
            host_state: Box::new(HostState::default()),
        }
    }

    pub fn plugins_dir(&self) -> &Path {
        &self.plugins_dir
    }

    pub fn plugins(&self) -> &[LoadedPlugin] {
        &self.plugins
    }

    pub fn loaded_count(&self) -> usize {
        self.plugins.len()
    }

    pub fn enabled_count(&self) -> usize {
        self.plugins.iter().filter(|p| p.enabled).count()
    }

    pub fn query_plugins_string(&self) -> String {
        if self.plugins.is_empty() {
            return "PureLegacy".to_string();
        }
        let names = self
            .plugins
            .iter()
            .map(|p| format!("{} {}", p.name, p.version))
            .collect::<Vec<_>>()
            .join("; ");
        format!("PureLegacy; {names}")
    }

    fn host_ctx(&mut self) -> *mut c_void {
        (&mut *self.host_state) as *mut HostState as *mut c_void
    }

    pub fn host_state_mut(&mut self) -> &mut HostState {
        &mut self.host_state
    }

    /// Load and enable all plugins from the plugins directory.
    pub fn load_all(&mut self) {
        if let Err(e) = std::fs::create_dir_all(&self.plugins_dir) {
            warn!(
                target: "purelegacy::plugin",
                dir = %self.plugins_dir.display(),
                "Could not create plugins directory: {e}"
            );
            return;
        }

        let mut entries = match std::fs::read_dir(&self.plugins_dir) {
            Ok(e) => e.filter_map(|e| e.ok()).collect::<Vec<_>>(),
            Err(e) => {
                warn!(
                    target: "purelegacy::plugin",
                    dir = %self.plugins_dir.display(),
                    "Could not read plugins directory: {e}"
                );
                return;
            }
        };
        entries.sort_by_key(|e| e.path());

        for entry in entries {
            let path = entry.path();
            if !is_plugin_library(&path) {
                continue;
            }
            match self.load_plugin(&path) {
                Ok(name) => {
                    info!(target: "purelegacy::plugin", plugin = %name, path = %path.display(), "Loaded plugin");
                }
                Err(e) => {
                    error!(
                        target: "purelegacy::plugin",
                        path = %path.display(),
                        "Failed to load plugin: {e}"
                    );
                }
            }
        }

        let ctx = self.host_ctx();
        let mut i = 0;
        while i < self.plugins.len() {
            let name = self.plugins[i].name.clone();
            let ok = self.plugins[i].call_enable(ctx);
            if ok {
                info!(target: "purelegacy::plugin", plugin = %name, "Enabled plugin");
            } else {
                warn!(target: "purelegacy::plugin", plugin = %name, "Plugin remained disabled due to on_enable failure");
            }
            i += 1;
        }

        info!(
            target: "purelegacy::plugin",
            loaded = self.loaded_count(),
            enabled = self.enabled_count(),
            dir = %self.plugins_dir.display(),
            "Plugin loading complete"
        );
    }

    fn load_plugin(&mut self, path: &Path) -> Result<String, String> {
        unsafe {
            let lib =
                libloading::Library::new(path).map_err(|e| format!("library load error: {e}"))?;

            let entry: libloading::Symbol<unsafe extern "C" fn() -> *const PluginApi> = lib
                .get(b"purelegacy_plugin\0")
                .map_err(|e| format!("missing purelegacy_plugin symbol: {e}"))?;

            let api_ptr = entry();
            if api_ptr.is_null() {
                return Err("purelegacy_plugin() returned null".to_string());
            }
            let api = *api_ptr;
            let info = api.info;

            if info.api_version != PLUGIN_API_VERSION {
                return Err(format!(
                    "unsupported plugin ABI version {} (host supports {})",
                    info.api_version, PLUGIN_API_VERSION
                ));
            }

            let name = cstr_required(info.name, "name")?;
            let version = cstr_required(info.version, "version")?;
            let description = cstr_optional(info.description);

            if name.trim().is_empty() {
                return Err("plugin name is empty".to_string());
            }

            if self
                .plugins
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&name))
            {
                return Err(format!("duplicate plugin name '{name}'"));
            }

            let mut loaded = LoadedPlugin {
                name: name.clone(),
                version,
                description,
                path: path.to_path_buf(),
                api,
                enabled: false,
                _lib: lib,
            };

            let ctx = self.host_ctx();
            if !loaded.call_load(ctx) {
                return Err("on_load returned failure".to_string());
            }

            self.plugins.push(loaded);
            Ok(name)
        }
    }

    /// Tick all enabled plugins and return queued messages.
    pub fn tick(&mut self) -> (Vec<String>, Vec<String>, Vec<String>) {
        let ctx = self.host_ctx();
        for plugin in self.plugins.iter_mut() {
            plugin.call_tick(ctx);
        }
        (
            self.host_state.drain_tips(),
            self.host_state.drain_popups(),
            self.host_state.drain_chat(),
        )
    }

    /// Disable and unload all plugins in reverse load order.
    pub fn shutdown(&mut self) {
        let ctx = self.host_ctx();
        for plugin in self.plugins.iter_mut().rev() {
            let name = plugin.name.clone();
            let was_enabled = plugin.enabled;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                plugin.call_disable(ctx);
            }));
            match result {
                Ok(()) => {
                    if was_enabled {
                        info!(target: "purelegacy::plugin", plugin = %name, "Disabled plugin");
                    }
                }
                Err(_) => {
                    error!(target: "purelegacy::plugin", plugin = %name, "Plugin panicked during disable");
                }
            }
        }
        while let Some(plugin) = self.plugins.pop() {
            let name = plugin.name.clone();
            let path = plugin.path.clone();
            drop(plugin);
            info!(target: "purelegacy::plugin", plugin = %name, path = %path.display(), "Unloaded plugin");
        }
    }
}

impl Drop for PluginManager {
    fn drop(&mut self) {
        if !self.plugins.is_empty() {
            self.shutdown();
        }
    }
}

fn is_plugin_library(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
        return false;
    };
    matches!(ext.to_ascii_lowercase().as_str(), "dll" | "so" | "dylib")
}

unsafe fn cstr_required(ptr: *const c_char, field: &str) -> Result<String, String> {
    if ptr.is_null() {
        return Err(format!("plugin {field} is null"));
    }
    Ok(CStr::from_ptr(ptr).to_string_lossy().into_owned())
}

unsafe fn cstr_optional(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    CStr::from_ptr(ptr).to_string_lossy().into_owned()
}

/// Helper for plugin authors: leak a C string for static plugin metadata.
pub fn leak_c_string(s: impl Into<String>) -> *const c_char {
    let c = CString::new(s.into().replace('\0', "")).unwrap_or_else(|_| CString::new("").unwrap());
    c.into_raw() as *const c_char
}
