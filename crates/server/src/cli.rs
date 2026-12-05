//! Command-line parsing and configuration precedence.

use crate::server::{self, Config};

pub(super) fn parse_args() -> Config {
    let mut config = Config::default();
    // Load server.properties first; CLI flags below override file values.
    server::config_file::load_default_into(&mut config);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" | "-p" => {
                if let Some(v) = args.next() {
                    if let Ok(p) = v.parse() {
                        config.port = p;
                    }
                }
            }
            "--name" => {
                if let Some(v) = args.next() {
                    config.name = v;
                }
            }
            "--motd" => {
                if let Some(v) = args.next() {
                    config.motd = v;
                }
            }
            "--max-players" => {
                if let Some(v) = args.next() {
                    if let Ok(n) = v.parse() {
                        config.max_players = n;
                    }
                }
            }
            "--gamemode" | "-g" => {
                if let Some(v) = args.next() {
                    if let Ok(n) = v.parse() {
                        config.gamemode = n;
                    }
                }
            }
            "--query" => config.query_enabled = true,
            "--no-query" => config.query_enabled = false,
            "--xbox-auth" | "--online-mode" => {
                config.xbox_auth = true;
                config.auth_mode = server::AuthTrustMode::RequireXboxIdentity;
            }
            "--no-xbox-auth" | "--offline-mode" => {
                config.xbox_auth = false;
                config.auth_mode = server::AuthTrustMode::Offline;
            }
            "--whitelist" | "--whitelist-on" => config.whitelist = true,
            "--no-whitelist" | "--whitelist-off" => config.whitelist = false,
            "--rcon" => config.rcon_enabled = true,
            "--rcon-port" => {
                if let Some(v) = args.next() {
                    if let Ok(p) = v.parse() {
                        config.rcon_port = p;
                    }
                }
            }
            "--rcon-password" => {
                if let Some(v) = args.next() {
                    config.rcon_password = v;
                }
            }
            "--log-level" => {
                if let Some(v) = args.next() {
                    config.log_level = v;
                }
            }
            "--log-console" => config.log_console = true,
            "--no-log-console" => config.log_console = false,
            "--log-file" => config.log_file = true,
            "--no-log-file" => config.log_file = false,
            "--log-file-path" => {
                if let Some(v) = args.next() {
                    config.log_file_path = v;
                }
            }
            "--log-color" => config.log_color = true,
            "--no-log-color" => config.log_color = false,
            "--log-target" => config.log_target = true,
            "--no-log-target" => config.log_target = false,
            "--log-threads" => config.log_threads = true,
            "--no-log-threads" => config.log_threads = false,
            "--log-thread-ids" => config.log_thread_ids = true,
            "--no-log-thread-ids" => config.log_thread_ids = false,
            "--no-log-timestamp" => config.log_timestamp = false,
            "--profile" => {
                config.profile = true;
            }
            "--help" | "-h" => {
                println!(
                    "PureLegacy MCBE 1.1.5 (protocol 113)\n  Config: server.properties is loaded first; CLI flags override it.\n  -p, --port <port>\n  --name <name>\n  --motd <motd>\n  --max-players <n>\n  -g, --gamemode <n>\n  --query / --no-query\n  --xbox-auth / --no-xbox-auth\n  --whitelist / --no-whitelist\n  --rcon --rcon-port <port> --rcon-password <pass>\n  --log-level <info|debug|trace|warn|error>\n  --log-console / --no-log-console\n  --log-file / --no-log-file --log-file-path <path>\n  --log-color / --no-log-color\n  --log-target / --no-log-target\n  --log-threads --log-thread-ids --no-log-timestamp\n  --profile"
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }
    config
}
