//! `server.properties` loading for PureLegacy (Bedrock 1.1.5 / protocol 113).
//!
//! Simple `key=value` format with `#`/`!` comments. Existing files are never
//! rewritten; a default `server.properties` is created only when missing.
//! CLI flags applied after this file override file values.

use std::fs;
use std::path::{Path, PathBuf};

use super::i18n::Language;

/// Explicit trust mode for login identity.
///
/// `RequireXboxIdentity` requires the JWT chain to verify against Mojang's
/// root key (ES384 chain + client data verification, see
/// `protocol::login::verify`) and the identity/XUID to be well formed
/// (valid UUID + numeric XUID). `Offline` keeps 1.1.5-compatible behaviour:
/// an unverifiable chain is accepted as-is for local play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthTrustMode {
    Offline,
    RequireXboxIdentity,
}

impl AuthTrustMode {
    pub fn requires_xbox_identity(self) -> bool {
        matches!(self, AuthTrustMode::RequireXboxIdentity)
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub name: String,
    pub max_players: u32,
    pub motd: String,
    pub gamemode: i32,
    pub port: u16,
    pub query_enabled: bool,
    pub rcon_enabled: bool,
    pub rcon_port: u16,
    pub rcon_password: String,
    pub log_level: String,
    pub log_console: bool,
    pub log_file: bool,
    pub log_file_path: String,
    pub log_target: bool,
    pub log_threads: bool,
    pub log_thread_ids: bool,
    pub log_color: bool,
    pub log_timestamp: bool,
    /// Legacy alias for online-style Xbox identity requirement.
    /// If true, effective trust is `RequireXboxIdentity`.
    pub xbox_auth: bool,
    /// Explicit trust mode. `xbox_auth=true` OR `auth_mode=RequireXboxIdentity` require strict identity shape.
    pub auth_mode: AuthTrustMode,
    /// Enable Bedrock connection encryption (`ServerToClientHandshake`).
    pub encryption: bool,
    pub whitelist: bool,
    pub profile: bool,
    /// LiteCore's `chunk-sending.per-tick`, bounded to keep tick work finite.
    pub chunk_sending_per_tick: usize,
    /// LiteCore's `chunk-sending.spawn-radius`.
    pub chunk_sending_spawn_radius: i32,
    /// World directory and initial LevelName metadata (`world-name`).
    pub world_name: String,
    /// Seed used only when creating a world without saved seed metadata.
    pub world_seed: Option<i64>,
    /// Optional explicit world directory (`world-directory`).
    pub world_directory: Option<String>,
    /// Keep the whole world in RAM at startup (Bukkit-style preload).
    /// When false, only a compact index is kept and chunks are read on demand.
    pub world_preload: bool,
    /// Max stored chunks kept in RAM when `world_preload` is false (LRU).
    pub world_cached_chunks: usize,

    /// zlib compression level for protocol batch packets (`network.compression-level`),
    /// `0..=9`, default 6 (LiteCore). `0` = stored zlib; small batches below the
    /// 256-byte threshold are always stored. Forwarded to `protocol::batch`.
    pub compression_level: u8,
    /// Directory to load dynamic plugins from.
    pub plugins_dir: String,
    /// UI language for server messages. `None` = follow the OS locale.
    pub language: Option<Language>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            name: "PureLegacy".into(),
            max_players: 20,
            motd: "PureLegacy Server".into(),
            gamemode: 1,
            port: 19132,
            query_enabled: true,
            rcon_enabled: false,
            rcon_port: 19132,
            rcon_password: String::new(),
            log_level: "info".into(),
            log_console: true,
            log_file: true,
            log_file_path: "logs/latest.log".into(),
            log_target: true,
            log_threads: false,
            log_thread_ids: false,
            log_color: true,
            log_timestamp: true,
            xbox_auth: false,
            auth_mode: AuthTrustMode::Offline,
            encryption: false,
            whitelist: false,
            profile: false,
            chunk_sending_per_tick: 32,
            chunk_sending_spawn_radius: 4,
            world_name: "world".into(),
            world_seed: None,
            world_directory: None,
            world_preload: false,
            world_cached_chunks: 1024,
            compression_level: 9,
            plugins_dir: "plugins".into(),
            language: None,
        }
    }
}

pub const DEFAULT_PROPERTIES_FILE: &str = "server.properties";
pub const DEFAULT_PURE_CONFIG_FILE: &str = "pure.yml";
const MIN_CHUNK_STREAM_SETTING: usize = 1;
const MAX_CHUNK_STREAM_SETTING: usize = 64;
const MIN_CHUNK_SPAWN_RADIUS: i32 = 1;
const MAX_CHUNK_SPAWN_RADIUS: i32 = 64;

const DEFAULT_PURE_CONFIG: &str = r#"# PureLegacy settings (pure.yml)
# This file is the canonical home for PureLegacy-specific settings.

chunk-sending:
  per-tick: 32
  spawn-radius: 4

world:
  # true = keep the whole world in RAM at startup (Bukkit-style preload)
  # false = compact index + on-demand chunk loading (low memory)
  preload: false
  max-cached-chunks: 1024

network:
  query: true
  encryption: false
  compression-level: 6

plugins:
  directory: "plugins"

language: auto
"#;

const DEFAULT_PROPERTIES: &str = r#"# PureLegacy MCBE 1.1.5 (protocol 113) server properties
# Format: key=value. Lines starting with # or ! are comments.
server-name=PureLegacy
motd=PureLegacy Server
max-players=20
gamemode=1
server-port=19132
query=true
encryption=false
xbox-auth=false
auth-mode=offline
whitelist=false
rcon=false
rcon-port=19132
rcon-password=
log-level=info
log-console=true
log-file=true
log-file-path=logs/latest.log
log-target=true
log-threads=false
log-thread-ids=false
log-color=true
log-timestamp=true
profile=false
world-name=world
world-seed=
world-directory=
plugins-directory=plugins
language=auto
"#;

pub fn default_properties_path() -> PathBuf {
    PathBuf::from(DEFAULT_PROPERTIES_FILE)
}

fn parse_properties(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            // support `key: value` minimally; otherwise ignore
            if let Some((k, v)) = line.split_once(':') {
                out.push((k.trim().to_string(), v.trim().to_string()));
            }
            continue;
        };
        out.push((key.trim().to_string(), value.trim().to_string()));
    }
    out
}

fn norm_key(key: &str) -> String {
    key.trim().to_ascii_lowercase().replace('_', "-")
}

fn parse_bool(v: &str) -> Option<bool> {
    match v.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "y" | "on" | "enable" | "enabled" => Some(true),
        "false" | "0" | "no" | "n" | "off" | "disable" | "disabled" => Some(false),
        _ => None,
    }
}

fn parse_gamemode(v: &str) -> Option<i32> {
    let s = v.trim().to_ascii_lowercase();
    match s.as_str() {
        "survival" | "s" => Some(0),
        "creative" | "c" => Some(1),
        "adventure" | "a" => Some(2),
        "spectator" | "sp" => Some(3),
        _ => s.parse::<i32>().ok(),
    }
}

fn apply_auth_mode(config: &mut Config, v: &str) {
    match v.trim().to_ascii_lowercase().as_str() {
        "offline" | "off" | "no" | "false" | "0" | "o" => {
            config.auth_mode = AuthTrustMode::Offline;
            config.xbox_auth = false;
        }
        "require-xbox"
        | "require-xbox-identity"
        | "online"
        | "xbox"
        | "strict"
        | "true"
        | "1"
        | "on"
        | "require_xbox" => {
            config.auth_mode = AuthTrustMode::RequireXboxIdentity;
            config.xbox_auth = true;
        }
        _ => {}
    }
}

/// Apply known keys from `server.properties` text onto `config`. Unknown keys ignored. Invalid values ignored.
pub fn apply_server_properties_text(config: &mut Config, text: &str) {
    for (k, v) in parse_properties(text) {
        let key = norm_key(&k);
        let value = v.trim();
        match key.as_str() {
            "world-name" | "level-name" => {
                if !value.is_empty() {
                    config.world_name = value.to_string();
                }
            }
            "world-seed" | "level-seed" => {
                config.world_seed = if value.is_empty() {
                    None
                } else {
                    value.parse::<i64>().ok()
                };
            }
            "world-directory" | "level-directory" => {
                config.world_directory = if value.is_empty() {
                    None
                } else {
                    Some(value.to_string())
                };
            }
            "server-name" | "name" | "motd-name" => config.name = value.to_string(),
            "motd" | "message-of-the-day" => config.motd = value.to_string(),
            "max-players" | "max-player-count" => {
                if let Ok(n) = value.parse::<u32>() {
                    config.max_players = n;
                }
            }
            "gamemode" | "game-mode" | "force-gamemode" => {
                if let Some(n) = parse_gamemode(value) {
                    config.gamemode = n;
                }
            }
            "port" | "server-port" | "server-port-v4" => {
                if let Ok(p) = value.parse::<u16>() {
                    config.port = p;
                }
            }
            "query" | "query-enabled" | "enable-query" => {
                if let Some(b) = parse_bool(value) {
                    config.query_enabled = b;
                }
            }
            "xbox-auth" | "online-mode" | "xbox" => {
                if let Some(b) = parse_bool(value) {
                    config.xbox_auth = b;
                    config.auth_mode = if b {
                        AuthTrustMode::RequireXboxIdentity
                    } else {
                        AuthTrustMode::Offline
                    };
                }
            }
            "auth-mode" | "auth" | "trust-mode" => apply_auth_mode(config, value),
            "whitelist" | "white-list" | "white-list-enabled" | "whitelist-enabled" => {
                if let Some(b) = parse_bool(value) {
                    config.whitelist = b;
                }
            }
            "encryption" | "enable-encryption" => {
                if let Some(b) = parse_bool(value) {
                    config.encryption = b;
                }
            }
            "rcon" | "rcon-enabled" | "enable-rcon" => {
                if let Some(b) = parse_bool(value) {
                    config.rcon_enabled = b;
                }
            }
            "rcon-port" => {
                if let Ok(p) = value.parse::<u16>() {
                    config.rcon_port = p;
                }
            }
            "rcon-password" => config.rcon_password = value.to_string(),
            "log-level" | "logging-level" => config.log_level = value.to_string(),
            "log-console" => {
                if let Some(enabled) = parse_bool(value) {
                    config.log_console = enabled;
                }
            }
            "log-file" => {
                if let Some(enabled) = parse_bool(value) {
                    config.log_file = enabled;
                }
            }
            "log-file-path" => config.log_file_path = value.to_string(),
            "log-target" => {
                if let Some(enabled) = parse_bool(value) {
                    config.log_target = enabled;
                }
            }
            "log-threads" => {
                if let Some(enabled) = parse_bool(value) {
                    config.log_threads = enabled;
                }
            }
            "log-thread-ids" => {
                if let Some(enabled) = parse_bool(value) {
                    config.log_thread_ids = enabled;
                }
            }
            "log-color" => {
                if let Some(enabled) = parse_bool(value) {
                    config.log_color = enabled;
                }
            }
            "log-timestamp" => {
                if let Some(enabled) = parse_bool(value) {
                    config.log_timestamp = enabled;
                }
            }
            "profile" | "profiler" => {
                if let Some(b) = parse_bool(value) {
                    config.profile = b;
                }
            }
            "plugins-directory" | "plugins-dir" | "plugin-directory" | "plugin-dir" => {
                if !value.is_empty() {
                    config.plugins_dir = value.to_string();
                }
            }
            "language" | "lang" => {
                config.language = if value.eq_ignore_ascii_case("auto") {
                    None
                } else {
                    Language::parse(value).or(config.language)
                };
            }
            _ => {}
        }
    }
}

/// Load `path`, creating a default file if missing. Applies onto `config`.
/// Never panics; I/O errors are reported to stderr and ignored.
pub fn load_or_create_into(config: &mut Config, path: &Path) -> bool {
    match fs::read_to_string(path) {
        Ok(text) => {
            apply_server_properties_text(config, &text);
            true
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Err(write_err) = fs::write(path, DEFAULT_PROPERTIES) {
                eprintln!(
                    "warning: could not create default {}: {write_err}",
                    path.display()
                );
                return false;
            }
            // freshly created defaults are already applied via Config::default; parse anyway
            apply_server_properties_text(config, DEFAULT_PROPERTIES);
            true
        }
        Err(e) => {
            eprintln!(
                "warning: could not read {}: {e}; using current config",
                path.display()
            );
            false
        }
    }
}

pub fn load_default_into(config: &mut Config) -> bool {
    let properties_loaded = load_or_create_into(config, &default_properties_path());
    // pure.yml is the canonical home for chunk streaming settings. Load after
    // server.properties so these values have a clear precedence over legacy keys.
    let pure_loaded = load_pure_config_into(config, Path::new(DEFAULT_PURE_CONFIG_FILE));
    properties_loaded || pure_loaded
}

/// Apply supported PureLegacy settings from `pure.yml`.
/// Unknown keys and malformed values are ignored so a typo cannot prevent startup.
pub fn apply_pure_config_text(config: &mut Config, text: &str) {
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim_end();
        if line.trim().is_empty() || line.trim_start().starts_with('-') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let Some((raw_key, raw_value)) = line.trim().split_once(':') else {
            continue;
        };
        let key = raw_key.trim().trim_matches(|c| c == '"' || c == '\'');
        let value = raw_value
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .trim();
        if indent == 0 {
            section = if value.is_empty() {
                key.to_ascii_lowercase()
            } else {
                // top-level scalar key: value
                apply_pure_scalar(config, key, value);
                String::new()
            };
            continue;
        }
        if section.is_empty() || value.is_empty() {
            continue;
        }
        apply_pure_section_key(config, &section, key, value);
    }
}

fn apply_pure_scalar(config: &mut Config, key: &str, value: &str) {
    apply_pure_section_key(config, "", key, value);
}

fn apply_pure_section_key(config: &mut Config, section: &str, key: &str, value: &str) {
    match (section, key) {
        ("chunk-sending", "per-tick") | ("", "chunk-sending.per-tick") => {
            if let Ok(n) = value.parse::<usize>() {
                config.chunk_sending_per_tick =
                    n.clamp(MIN_CHUNK_STREAM_SETTING, MAX_CHUNK_STREAM_SETTING);
            }
        }
        ("chunk-sending", "spawn-radius") | ("", "chunk-sending.spawn-radius") => {
            if let Ok(n) = value.parse::<i32>() {
                config.chunk_sending_spawn_radius =
                    n.clamp(MIN_CHUNK_SPAWN_RADIUS, MAX_CHUNK_SPAWN_RADIUS);
            }
        }
        ("network", "encryption") | ("", "encryption") => {
            if let Some(b) = parse_bool(value) {
                config.encryption = b;
            }
        }
        ("network", "query") | ("", "query") => {
            if let Some(b) = parse_bool(value) {
                config.query_enabled = b;
            }
        }
        ("network", "compression-level")
        | ("network", "compression")
        | ("", "network.compression-level")
        | ("", "compression-level") => {
            if let Ok(n) = value.parse::<u8>() {
                config.compression_level = n.min(9);
            }
        }
        ("network", "rcon") | ("network", "rcon-enabled") => {
            if let Some(b) = parse_bool(value) {
                config.rcon_enabled = b;
            }
        }
        ("network", "rcon-port") => {
            if let Ok(p) = value.parse::<u16>() {
                config.rcon_port = p;
            }
        }
        ("network", "rcon-password") => {
            config.rcon_password = value.to_string();
        }
        ("server", "whitelist") => {
            if let Some(b) = parse_bool(value) {
                config.whitelist = b;
            }
        }
        ("server", "profile") | ("", "profile") => {
            if let Some(b) = parse_bool(value) {
                config.profile = b;
            }
        }
        ("server", "max-players") => {
            if let Ok(n) = value.parse::<u32>() {
                config.max_players = n;
            }
        }
        ("server", "gamemode") => {
            if let Some(n) = parse_gamemode(value) {
                config.gamemode = n;
            }
        }
        ("server", "motd") => {
            config.motd = value.to_string();
        }
        ("server", "server-name") | ("server", "name") => {
            config.name = value.to_string();
        }
        ("server", "port") | ("network", "port") => {
            if let Ok(p) = value.parse::<u16>() {
                config.port = p;
            }
        }
        ("world", "name") | ("world", "world-name") => {
            if !value.is_empty() {
                config.world_name = value.to_string();
            }
        }
        ("world", "seed") | ("world", "world-seed") => {
            config.world_seed = if value.is_empty() {
                None
            } else {
                value.parse::<i64>().ok()
            };
        }
        ("world", "directory") | ("world", "world-directory") => {
            config.world_directory = if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            };
        }
        ("world", "preload") => {
            config.world_preload = matches!(
                value.to_ascii_lowercase().as_str(),
                "true" | "1" | "yes" | "on"
            );
        }
        ("world", "max-cached-chunks") | ("world", "cached-chunks") => {
            if let Ok(n) = value.parse::<usize>() {
                config.world_cached_chunks = n.clamp(16, 1_000_000);
            }
        }
        ("plugins", "directory")
        | ("plugins", "dir")
        | ("plugins", "path")
        | ("", "plugins-directory") => {
            if !value.is_empty() {
                config.plugins_dir = value.to_string();
            }
        }
        ("", "language") | ("", "lang") | ("server", "language") => {
            config.language = if value.eq_ignore_ascii_case("auto") {
                None
            } else {
                Language::parse(value).or(config.language)
            };
        }
        _ => {}
    }
}

/// Load `pure.yml`, creating the default file when missing.
pub fn load_pure_config_into(config: &mut Config, path: &Path) -> bool {
    match fs::read_to_string(path) {
        Ok(text) => {
            apply_pure_config_text(config, &text);
            true
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Err(write_err) = fs::write(path, DEFAULT_PURE_CONFIG) {
                eprintln!(
                    "warning: could not create default {}: {write_err}",
                    path.display()
                );
                return false;
            }
            apply_pure_config_text(config, DEFAULT_PURE_CONFIG);
            true
        }
        Err(e) => {
            eprintln!(
                "warning: could not read {}: {e}; using current config",
                path.display()
            );
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_comments_and_key_values() {
        let text = r#"
# comment
! also comment
server-name=My Server
motd=Hello = World
max-players=42
gamemode=creative
server-port=25565
query=off
xbox-auth=on
whitelist=yes
rcon=true
rcon-port=25575
rcon-password=secret
log-level=debug
profile=1
world-name=AdventureWorld
world-seed=-9876543210
world-directory=data/adventure
unknown-key=ignored
"#;
        let mut c = Config::default();
        apply_server_properties_text(&mut c, text);
        assert_eq!(c.name, "My Server");
        assert_eq!(c.motd, "Hello = World"); // split_once('=') preserves rest
        assert_eq!(c.max_players, 42);
        assert_eq!(c.gamemode, 1);
        assert_eq!(c.port, 25565);
        assert!(!c.query_enabled);
        assert!(c.xbox_auth);
        assert_eq!(c.auth_mode, AuthTrustMode::RequireXboxIdentity);
        assert!(c.whitelist);
        assert!(c.rcon_enabled);
        assert_eq!(c.rcon_port, 25575);
        assert_eq!(c.rcon_password, "secret");
        assert_eq!(c.log_level, "debug");
        assert!(c.profile);
        assert_eq!(c.world_name, "AdventureWorld");
        assert_eq!(c.world_seed, Some(-9_876_543_210));
        assert_eq!(c.world_directory.as_deref(), Some("data/adventure"));
        // chunk-sending defaults are applied unless overridden by pure.yml
        assert_eq!(c.chunk_sending_per_tick, 32);
        assert_eq!(c.chunk_sending_spawn_radius, 4);
    }

    #[test]
    fn parses_logging_controls() {
        let mut config = Config::default();
        apply_server_properties_text(
            &mut config,
            "log-console=false\nlog-file=false\nlog-file-path=var/server.log\nlog-target=false\nlog-threads=true\nlog-thread-ids=true\nlog-color=false\nlog-timestamp=false\n",
        );
        assert!(!config.log_console);
        assert!(!config.log_file);
        assert_eq!(config.log_file_path, "var/server.log");
        assert!(!config.log_target);
        assert!(config.log_threads);
        assert!(config.log_thread_ids);
        assert!(!config.log_color);
        assert!(!config.log_timestamp);
    }

    #[test]
    fn logging_defaults_are_enabled_and_plain_file_is_configured() {
        let config = Config::default();
        assert!(config.log_console);
        assert!(config.log_file);
        assert_eq!(config.log_file_path, "logs/latest.log");
        assert!(config.log_target);
        assert!(!config.log_threads);
        assert!(!config.log_thread_ids);
        assert!(config.log_color);
        assert!(config.log_timestamp);
    }

    #[test]
    fn invalid_values_are_ignored() {
        let mut c = Config::default();
        let before_port = c.port;
        let before_max = c.max_players;
        apply_server_properties_text(
            &mut c,
            "server-port=not-a-number\nmax-players=-1\nxbox-auth=maybe\ngamemode=???\n",
        );
        assert_eq!(c.port, before_port);
        assert_eq!(c.max_players, before_max);
        assert!(!c.xbox_auth);
        assert_eq!(c.chunk_sending_per_tick, 32);
        assert_eq!(c.chunk_sending_spawn_radius, 4);
        apply_server_properties_text(
            &mut c,
            "world-seed=not-a-number\nworld-name=\nworld-directory=\n",
        );
        assert_eq!(c.world_seed, None);
        assert_eq!(c.world_name, "world");
        assert_eq!(c.world_directory, None);
    }

    #[test]
    fn auth_mode_mapping() {
        let mut c = Config::default();
        apply_server_properties_text(&mut c, "auth-mode=require-xbox-identity\n");
        assert_eq!(c.auth_mode, AuthTrustMode::RequireXboxIdentity);
        assert!(c.xbox_auth);
        apply_server_properties_text(&mut c, "auth-mode=offline\n");
        assert_eq!(c.auth_mode, AuthTrustMode::Offline);
        assert!(!c.xbox_auth);
    }

    #[test]
    fn pure_yml_applies_nested_chunk_sending_settings() {
        let mut c = Config::default();
        apply_pure_config_text(
            &mut c,
            "chunk-sending:\n  per-tick: 12 # throughput\n  spawn-radius: 6\nother:\n  per-tick: 1\n",
        );
        assert_eq!(c.chunk_sending_per_tick, 12);
        assert_eq!(c.chunk_sending_spawn_radius, 6);
    }

    #[test]
    fn pure_yml_applies_network_compression_level() {
        let mut c = Config::default();
        assert_eq!(c.compression_level, 9);
        apply_pure_config_text(&mut c, "network:\n  compression-level: 1\n");
        assert_eq!(c.compression_level, 1);
        apply_pure_config_text(&mut c, "network:\n  compression-level: 99\n");
        assert_eq!(c.compression_level, 9); // clamped
        apply_pure_config_text(&mut c, "network:\n  compression-level: 0\n");
        assert_eq!(c.compression_level, 0);
        apply_pure_config_text(&mut c, "network:\n  compression-level: nope\n");
        assert_eq!(c.compression_level, 0); // invalid ignored
        apply_pure_config_text(&mut c, "network:\n  compression-level: 4\n");
        assert_eq!(c.compression_level, 4);
    }

    #[test]
    fn pure_yml_applies_more_sections() {
        let mut c = Config::default();
        apply_pure_config_text(
            &mut c,
            r#"
network:
  query: false

server:
  whitelist: true
  profile: true
  max-players: 10
  gamemode: creative
  motd: "Hello"
  name: "MyName"

world:
  name: "testworld"
  seed: 123
  directory: "custom/world"
"#,
        );
        assert!(!c.query_enabled);
        assert!(c.whitelist);
        assert!(c.profile);
        assert_eq!(c.max_players, 10);
        assert_eq!(c.gamemode, 1);
        // network.compression-level not set here; default 9 retained.
        assert_eq!(c.compression_level, 9);
        assert_eq!(c.motd, "Hello");
        assert_eq!(c.name, "MyName");
        assert_eq!(c.world_name, "testworld");
        assert_eq!(c.world_seed, Some(123));
        assert_eq!(c.world_directory.as_deref(), Some("custom/world"));
    }

    #[test]
    fn parse_is_robust() {
        let _ = parse_properties("\n#c\n!c\nno-equals\nkey=\n=value\nkey: value\nkey=v=v\n");
    }
}
