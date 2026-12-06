//! Server `Config` + login trust mode (`Config` previously lived in `player`).
//!
//! `pure.yml` / `server.properties` are applied onto `Config` by
//! `server::config_file`; `AuthTrustMode` governs protocol-113 identity shape.

/// Explicit trust mode for login identity.
///
/// NOTE: this does NOT perform cryptographic Mojang/Xbox chain verification.
/// `RequireXboxIdentity` enforces strict *shape* of `identity`/`XUID`
/// (valid UUID + numeric XUID) in addition to presence, for protocol-113
/// online-style mode. Offline/1.1.5 compatibility remains default.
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
    /// zlib compression level for protocol batch packets (`network.compression-level`),
    /// `0..=9`, default 6 (LiteCore). `0` = stored zlib; small batches below the
    /// 256-byte threshold are always stored. Forwarded to `protocol::batch`.
    pub compression_level: u8,
    /// Directory to load dynamic plugins from.
    pub plugins_dir: String,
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
            whitelist: false,
            profile: false,
            chunk_sending_per_tick: 32,
            chunk_sending_spawn_radius: 4,
            world_name: "world".into(),
            world_seed: None,
            world_directory: None,
            compression_level: protocol::batch::DEFAULT_COMPRESSION_LEVEL,
            plugins_dir: "plugins".into(),
        }
    }
}
