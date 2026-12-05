use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicU32, Ordering};

static NAME: &[u8] = b"StatusTip\0";
static VERSION: &[u8] = b"1.0.0\0";
static DESC: &[u8] = b"Shows ping and server load as a hotbar tip (scoreboard-style)\0";

static TICK_COUNTER: AtomicU32 = AtomicU32::new(0);

const UPDATE_EVERY_TICKS: u32 = 20;
// Horizontal offset (spaces) to move the board to the right side.
const RIGHT_OFFSET_SPACES: usize = 58;
// Vertical offset: empty lines above the board (pushes it down, leaving space from top).
// Keep this moderate so the board stays close to the hotbar (offset from bottom is small).
const TOP_LINES: usize = 7;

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
}

#[repr(C)]
pub struct PluginInfo {
    pub api_version: u32,
    pub name: *const c_char,
    pub version: *const c_char,
    pub description: *const c_char,
}

#[repr(C)]
pub struct PluginApi {
    pub info: PluginInfo,
    pub on_load: Option<unsafe extern "C" fn(host: *const HostApi, ctx: *mut c_void) -> i32>,
    pub on_enable: Option<unsafe extern "C" fn(host: *const HostApi, ctx: *mut c_void) -> i32>,
    pub on_disable: Option<unsafe extern "C" fn(host: *const HostApi, ctx: *mut c_void)>,
    pub on_tick: Option<unsafe extern "C" fn(host: *const HostApi, ctx: *mut c_void)>,
}

// The plugin descriptor contains raw pointers to static string literals and
// function pointers. It is immutable after initialization.
unsafe impl Sync for PluginInfo {}
unsafe impl Sync for PluginApi {}

fn cstr(s: String) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_else(|_| CString::new("plugin").unwrap())
}

unsafe fn log_info(host: &HostApi, msg: &str) {
    let c = cstr(msg.to_string());
    (host.log)(3, c.as_ptr());
}

fn format_message(online: u32, max: u32, ping: f64, tps: f64, mspt: f64) -> String {
    let pad = " ".repeat(RIGHT_OFFSET_SPACES);
    let top = "\n".repeat(TOP_LINES);

    let load_percent = ((mspt / 50.0) * 100.0).clamp(0.0, 999.0);
    let ping_color = if ping <= 60.0 {
        "§a"
    } else if ping <= 150.0 {
        "§e"
    } else {
        "§c"
    };
    let tps_color = if tps >= 18.0 {
        "§a"
    } else if tps >= 15.0 {
        "§e"
    } else {
        "§c"
    };
    let load_color = if load_percent <= 60.0 {
        "§a"
    } else if load_percent <= 85.0 {
        "§e"
    } else {
        "§c"
    };

    // Tipboard-style block. Keep lines short and padded to the right.
    format!(
        "{top}\
{pad}§r§l§b*  PureLegacy  *§r\n\
{pad}§8----------------------§r\n\
{pad}§r§7 Онлайн:   §f{online}§8/§f{max}§r\n\
{pad}§r§7 Пинг:     {ping_color}{ping:.0} ms§r\n\
{pad}§r§7 TPS:      {tps_color}{tps:.1}§r\n\
{pad}§r§7 Нагрузка: {load_color}{load_percent:.0}% §8(§f{mspt:.1}ms§8)§r\n\
{pad}§8----------------------§r"
    )
}

unsafe extern "C" fn on_load(host: *const HostApi, _ctx: *mut c_void) -> i32 {
    if host.is_null() {
        return 1;
    }
    log_info(&*host, "[StatusTip] loaded");
    0
}

unsafe extern "C" fn on_enable(host: *const HostApi, _ctx: *mut c_void) -> i32 {
    if host.is_null() {
        return 1;
    }
    log_info(&*host, "[StatusTip] enabled (tip updates every 1s)");
    0
}

unsafe extern "C" fn on_disable(host: *const HostApi, _ctx: *mut c_void) {
    if host.is_null() {
        return;
    }
    log_info(&*host, "[StatusTip] disabled");
}

unsafe extern "C" fn on_tick(host: *const HostApi, ctx: *mut c_void) {
    if host.is_null() || ctx.is_null() {
        return;
    }
    let n = TICK_COUNTER.fetch_add(1, Ordering::Relaxed) + 1;
    if n % UPDATE_EVERY_TICKS != 0 {
        return;
    }

    let host = &*host;
    let online = (host.get_online_players)(ctx);
    let max = (host.get_max_players)(ctx);
    let tps = (host.get_tps)(ctx);
    let mspt = (host.get_mspt)(ctx);
    let ping = (host.get_avg_ping_ms)(ctx);

    let msg = format_message(online, max, ping, tps, mspt);
    let c = cstr(msg);
    (host.broadcast_tip)(ctx, c.as_ptr());
}

static PLUGIN: PluginApi = PluginApi {
    info: PluginInfo {
        api_version: 1,
        name: NAME.as_ptr() as *const c_char,
        version: VERSION.as_ptr() as *const c_char,
        description: DESC.as_ptr() as *const c_char,
    },
    on_load: Some(on_load),
    on_enable: Some(on_enable),
    on_disable: Some(on_disable),
    on_tick: Some(on_tick),
};

#[no_mangle]
pub extern "C" fn purelegacy_plugin() -> *const PluginApi {
    &PLUGIN as *const PluginApi
}

