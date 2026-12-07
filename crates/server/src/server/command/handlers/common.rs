//! Helpers shared by the command modules.

use crate::server::command::CommandOrigin;
use crate::server::Server;

pub(super) fn system_lines(sys: &crate::profiler::SystemMetrics) -> Vec<String> {
    vec![
        "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§6-- system --".to_string(),
        format!(
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7cpu_process=Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}% Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7cpu_system=Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}% Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7threads=Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7uptime=Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}s",
            sys.process_cpu_percent.map(|x| format!("{x:.1}")).unwrap_or_else(|| "n/a".into()),
            sys.system_cpu_percent.map(|x| format!("{x:.1}")).unwrap_or_else(|| "n/a".into()),
            sys.thread_count.map(|t| t.to_string()).unwrap_or_else(|| "n/a".into()),
            sys.process_uptime_secs.map(|s| format!("{s:.0}")).unwrap_or_else(|| "n/a".into()),
        ),
        format!(
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7mem_rss=Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7mem_peak=Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7mem_virt=Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7sys_total=Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7sys_avail=Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}",
            fmt_bytes(sys.memory_rss_bytes),
            fmt_bytes(sys.memory_peak_bytes),
            fmt_bytes(sys.memory_virtual_bytes),
            fmt_bytes(sys.system_memory_total_bytes),
            fmt_bytes(sys.system_memory_available_bytes),
        ),
    ]
}

pub(super) fn fmt_bytes(v: Option<u64>) -> String {
    match v {
        Some(b) => {
            const KB: f64 = 1024.0;
            const MB: f64 = 1024.0 * 1024.0;
            const GB: f64 = 1024.0 * 1024.0 * 1024.0;
            let b = b as f64;
            if b >= GB {
                format!("{:.2}GB", b / GB)
            } else if b >= MB {
                format!("{:.2}MB", b / MB)
            } else if b >= KB {
                format!("{:.1}KB", b / KB)
            } else {
                format!("{b:.0}B")
            }
        }
        None => "n/a".to_string(),
    }
}

pub(in crate::server::command) fn parse_gamemode(s: &str) -> Option<i32> {
    match s.to_ascii_lowercase().as_str() {
        "0" | "s" | "survival" => Some(0),
        "1" | "c" | "creative" => Some(1),
        "2" | "a" | "adventure" => Some(2),
        "3" | "sp" | "spectator" | "view" | "v" => Some(3),
        _ => None,
    }
}

pub(in crate::server::command) fn gamemode_name(mode: i32) -> &'static str {
    match mode {
        0 => "Survival",
        1 => "Creative",
        2 => "Adventure",
        3 => "Spectator",
        _ => "Unknown",
    }
}

/// Natural-language and numeric values accepted by `/time set`.
pub(super) fn parse_time_value(value: &str) -> Option<i32> {
    match value.to_ascii_lowercase().as_str() {
        "day" | "daytime" => Some(1_000),
        "noon" => Some(6_000),
        "sunset" => Some(12_000),
        "night" => Some(13_000),
        "midnight" => Some(18_000),
        "sunrise" => Some(23_000),
        _ => value.parse::<i32>().ok(),
    }
}

/// Render a world tick as the in-game clock (`0` ticks is `06:00`).
pub(super) fn format_world_time(time: i32) -> String {
    let ticks = time.rem_euclid(crate::server::DAY_LENGTH_TICKS);
    let hours = ((ticks / 1_000) + 6) % 24;
    let minutes = (ticks % 1_000) * 60 / 1_000;
    format!("{hours:02}:{minutes:02}")
}

pub(super) fn parse_difficulty(value: &str) -> Option<u32> {
    match value.to_ascii_lowercase().as_str() {
        "0" | "p" | "peaceful" => Some(0),
        "1" | "e" | "easy" => Some(1),
        "2" | "n" | "normal" => Some(2),
        "3" | "h" | "hard" => Some(3),
        _ => None,
    }
}

pub(super) fn difficulty_name(difficulty: u32) -> &'static str {
    match difficulty {
        0 => "Peaceful",
        1 => "Easy",
        2 => "Normal",
        3 => "Hard",
        _ => "Unknown",
    }
}

pub(super) const TITLE_CLEAR: i32 = 0;
pub(super) const TITLE_RESET: i32 = 1;
pub(super) const TITLE_TITLE: i32 = 2;
pub(super) const TITLE_SUBTITLE: i32 = 3;
pub(super) const TITLE_ACTIONBAR: i32 = 4;
pub(super) const TITLE_TIMES: i32 = 5;

pub(super) fn parse_title_action(value: &str) -> Option<i32> {
    match value.to_ascii_lowercase().as_str() {
        "clear" => Some(TITLE_CLEAR),
        "reset" => Some(TITLE_RESET),
        "title" => Some(TITLE_TITLE),
        "subtitle" => Some(TITLE_SUBTITLE),
        "actionbar" | "action_bar" => Some(TITLE_ACTIONBAR),
        "times" => Some(TITLE_TIMES),
        _ => None,
    }
}

pub(super) fn parse_sound_scalar(raw: Option<&str>, default: f32) -> Option<f32> {
    match raw {
        None => Some(default),
        Some(raw) => raw
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 0.0),
    }
}

/// `PlaySoundPacket` uses fixed-point block coordinates (`coord * 8`).
pub(super) fn sound_coord(coord: f32) -> i32 {
    (coord * 8.0).clamp(i32::MIN as f32, i32::MAX as f32) as i32
}

pub(super) fn has_permission(
    server: &Server,
    origin: &CommandOrigin<'_>,
    permission: &str,
) -> bool {
    match origin.player_addr() {
        Some(addr) => server
            .players
            .get(&addr)
            .map(|p| p.has_permission(permission))
            .unwrap_or(false),
        None => true,
    }
}
