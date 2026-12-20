//! Command registry: single source of truth for parsing, execution, permissions, and autocomplete.

use std::net::SocketAddr;

use protocol::packets::{self, CommandDef, CommandParamDef};

use crate::server::player::Player;
use crate::server::Server;

mod handlers;
use handlers::*;

pub enum CommandOrigin<'a> {
    Player(SocketAddr),
    Console(&'a mut String),
}

fn strip_mc_colors(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

impl CommandOrigin<'_> {
    pub fn reply(&mut self, server: &mut Server, msg: impl Into<String>) {
        let msg = msg.into();
        match self {
            CommandOrigin::Player(addr) => {
                server.send_mcpe_one(*addr, packets::text_system(&msg));
            }
            CommandOrigin::Console(out) => {
                if !out.is_empty() {
                    out.push('\n');
                }
                // Keep console output plain; BukkitFormat already styles the log prefix.
                // This avoids broken literal escape sequences on terminals without VT support.
                out.push_str(&strip_mc_colors(&msg));
            }
        }
    }

    /// Reply with a translated message (no arguments).
    pub fn reply_t(&mut self, server: &mut Server, key: &str) {
        let message = server.t(key);
        self.reply(server, message);
    }

    pub fn is_console(&self) -> bool {
        matches!(self, CommandOrigin::Console(_))
    }

    pub fn player_addr(&self) -> Option<SocketAddr> {
        match self {
            CommandOrigin::Player(addr) => Some(*addr),
            CommandOrigin::Console(_) => None,
        }
    }
}

pub struct CommandSpec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub description: &'static str,
    pub permission: &'static str,
    pub params: &'static [ParamSpec],
    pub player_only: bool,
    pub handler: fn(&mut Server, &mut CommandOrigin<'_>, &[&str]) -> bool,
}

pub struct ParamSpec {
    pub name: &'static str,
    pub param_type: &'static str,
    pub optional: bool,
}

const fn p(name: &'static str, param_type: &'static str, optional: bool) -> ParamSpec {
    ParamSpec {
        name,
        param_type,
        optional,
    }
}

static COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        name: "help",
        aliases: &["?"],
        description: "Show commands",
        permission: "purelegacy.command.help",
        params: &[],
        player_only: false,
        handler: cmd_help,
    },
    CommandSpec {
        name: "list",
        aliases: &[],
        description: "List players",
        permission: "purelegacy.command.list",
        params: &[],
        player_only: false,
        handler: cmd_list,
    },
    CommandSpec {
        name: "ver",
        aliases: &["version", "about"],
        description: "Server version",
        permission: "purelegacy.command.ver",
        params: &[],
        player_only: false,
        handler: cmd_ver,
    },
    CommandSpec {
        name: "plugins",
        aliases: &["pl"],
        description: "List loaded plugins",
        permission: "purelegacy.command.plugins",
        params: &[],
        player_only: false,
        handler: cmd_plugins,
    },
    CommandSpec {
        name: "pos",
        aliases: &["position", "coords"],
        description: "Show position",
        permission: "purelegacy.command.pos",
        params: &[],
        player_only: true,
        handler: cmd_pos,
    },
    CommandSpec {
        name: "spawn",
        aliases: &[],
        description: "Teleport to spawn",
        permission: "purelegacy.command.spawn",
        params: &[],
        player_only: true,
        handler: cmd_spawn,
    },
    CommandSpec {
        name: "time",
        aliases: &["tick"],
        description: "Show or change world time",
        permission: "purelegacy.command.time",
        params: &[p("action", "rawtext", true), p("value", "rawtext", true)],
        player_only: false,
        handler: cmd_time,
    },
    CommandSpec {
        name: "difficulty",
        aliases: &["diff"],
        description: "Show or change world difficulty",
        permission: "purelegacy.command.difficulty",
        params: &[p("value", "rawtext", true)],
        player_only: false,
        handler: cmd_difficulty,
    },
    CommandSpec {
        name: "say",
        aliases: &[],
        description: "Broadcast message",
        permission: "purelegacy.command.say",
        params: &[p("message", "rawtext", false)],
        player_only: false,
        handler: cmd_say,
    },
    CommandSpec {
        name: "kick",
        aliases: &[],
        description: "Kick player",
        permission: "purelegacy.command.kick",
        params: &[p("player", "target", false), p("reason", "rawtext", true)],
        player_only: false,
        handler: cmd_kick,
    },
    CommandSpec {
        name: "stop",
        aliases: &["exit", "quit", "end"],
        description: "Stop server",
        permission: "purelegacy.command.stop",
        params: &[],
        player_only: false,
        handler: cmd_stop,
    },
    CommandSpec {
        name: "give",
        aliases: &[],
        description: "Give item",
        permission: "purelegacy.command.give",
        params: &[
            p("id", "int", false),
            p("count", "int", true),
            p("damage", "int", true),
        ],
        player_only: true,
        handler: cmd_give,
    },
    CommandSpec {
        name: "gamemode",
        aliases: &["gm"],
        description: "Set gamemode",
        permission: "purelegacy.command.gamemode",
        params: &[p("mode", "rawtext", false), p("player", "target", true)],
        player_only: false,
        handler: cmd_gamemode,
    },
    CommandSpec {
        name: "tp",
        aliases: &["teleport"],
        description: "Teleport",
        permission: "purelegacy.command.tp",
        params: &[
            p("x", "float", false),
            p("y", "float", false),
            p("z", "float", false),
        ],
        player_only: true,
        handler: cmd_tp,
    },
    CommandSpec {
        name: "op",
        aliases: &[],
        description: "Make operator",
        permission: "purelegacy.command.op",
        params: &[p("player", "target", false)],
        player_only: false,
        handler: cmd_op,
    },
    CommandSpec {
        name: "deop",
        aliases: &[],
        description: "Revoke operator",
        permission: "purelegacy.command.deop",
        params: &[p("player", "target", false)],
        player_only: false,
        handler: cmd_deop,
    },
    CommandSpec {
        name: "ban",
        aliases: &[],
        description: "Ban player",
        permission: "purelegacy.command.ban",
        params: &[p("player", "target", false), p("reason", "rawtext", true)],
        player_only: false,
        handler: cmd_ban,
    },
    CommandSpec {
        name: "pardon",
        aliases: &["unban"],
        description: "Unban player",
        permission: "purelegacy.command.pardon",
        params: &[p("player", "target", false)],
        player_only: false,
        handler: cmd_pardon,
    },
    CommandSpec {
        name: "ban-ip",
        aliases: &["banip"],
        description: "Ban IP",
        permission: "purelegacy.command.ban-ip",
        params: &[p("ip", "rawtext", false), p("reason", "rawtext", true)],
        player_only: false,
        handler: cmd_ban_ip,
    },
    CommandSpec {
        name: "pardon-ip",
        aliases: &["unban-ip", "pardonip", "unbanip"],
        description: "Unban IP",
        permission: "purelegacy.command.pardon-ip",
        params: &[p("ip", "rawtext", false)],
        player_only: false,
        handler: cmd_pardon_ip,
    },
    CommandSpec {
        name: "banlist",
        aliases: &[],
        description: "List bans",
        permission: "purelegacy.command.banlist",
        params: &[p("type", "rawtext", true)],
        player_only: false,
        handler: cmd_banlist,
    },
    CommandSpec {
        name: "whitelist",
        aliases: &["wl"],
        description: "Manage whitelist",
        permission: "purelegacy.command.whitelist",
        params: &[p("action", "rawtext", false), p("player", "target", true)],
        player_only: false,
        handler: cmd_whitelist,
    },
    CommandSpec {
        name: "perm",
        aliases: &["permission", "perms"],
        description: "Manage permissions",
        permission: "purelegacy.command.perm",
        params: &[
            p("player", "target", false),
            p("action", "rawtext", false),
            p("permission", "rawtext", true),
        ],
        player_only: false,
        handler: cmd_perm,
    },
    CommandSpec {
        name: "netstats",
        aliases: &["ns", "net"],
        description: "Network stats",
        permission: "purelegacy.command.netstats",
        params: &[],
        player_only: false,
        handler: cmd_netstats,
    },
    CommandSpec {
        name: "status",
        aliases: &["stat", "tps"],
        description: "Server and network status",
        permission: "purelegacy.command.status",
        params: &[],
        player_only: false,
        handler: cmd_status,
    },
    CommandSpec {
        name: "profiler",
        aliases: &["prof", "profile"],
        description: "Profiler report/control",
        permission: "purelegacy.command.profiler",
        params: &[p("action", "rawtext", true)],
        player_only: false,
        handler: cmd_profiler,
    },
    CommandSpec {
        name: "particle",
        aliases: &["particles"],
        description: "Emit particle",
        permission: "purelegacy.command.particle",
        params: &[
            p("name", "rawtext", false),
            p("x", "float", false),
            p("y", "float", false),
            p("z", "float", false),
            p("dx", "float", true),
            p("dy", "float", true),
            p("dz", "float", true),
            p("count", "int", true),
            p("data", "int", true),
        ],
        player_only: false,
        handler: cmd_particle,
    },
    CommandSpec {
        name: "title",
        aliases: &[],
        description: "Send title/subtitle/actionbar",
        permission: "purelegacy.command.title",
        params: &[
            p("player", "target", false),
            p("action", "rawtext", false),
            p("text", "rawtext", true),
        ],
        player_only: false,
        handler: cmd_title,
    },
    CommandSpec {
        name: "playsound",
        aliases: &[],
        description: "Play a sound at a player",
        permission: "purelegacy.command.playsound",
        params: &[
            p("sound", "rawtext", false),
            p("player", "target", true),
            p("volume", "float", true),
            p("pitch", "float", true),
        ],
        player_only: false,
        handler: cmd_playsound,
    },
    CommandSpec {
        name: "stopsound",
        aliases: &[],
        description: "Stop sounds for a player",
        permission: "purelegacy.command.stopsound",
        params: &[p("player", "target", true), p("sound", "rawtext", true)],
        player_only: false,
        handler: cmd_stopsound,
    },
    CommandSpec {
        name: "transfer",
        aliases: &[],
        description: "Transfer a player to another server",
        permission: "purelegacy.command.transfer",
        params: &[
            p("player", "target", false),
            p("address", "rawtext", false),
            p("port", "int", true),
        ],
        player_only: false,
        handler: cmd_transfer,
    },
    CommandSpec {
        name: "credits",
        aliases: &["endcredits"],
        description: "Show or end credits",
        permission: "purelegacy.command.credits",
        params: &[p("player", "target", false), p("action", "rawtext", true)],
        player_only: false,
        handler: cmd_credits,
    },
    CommandSpec {
        name: "camera",
        aliases: &[],
        description: "Point a player's camera at an entity",
        permission: "purelegacy.command.camera",
        params: &[p("player", "target", false), p("target", "target", false)],
        player_only: false,
        handler: cmd_camera,
    },
    CommandSpec {
        name: "me",
        aliases: &[],
        description: "Chat action message",
        permission: "purelegacy.command.me",
        params: &[p("action", "rawtext", false)],
        player_only: false,
        handler: cmd_me,
    },
    CommandSpec {
        name: "msg",
        aliases: &["tell", "w", "whisper"],
        description: "Send private message",
        permission: "purelegacy.command.msg",
        params: &[p("player", "target", false), p("message", "rawtext", false)],
        player_only: false,
        handler: cmd_msg,
    },
    CommandSpec {
        name: "seed",
        aliases: &[],
        description: "Show world seed",
        permission: "purelegacy.command.seed",
        params: &[],
        player_only: false,
        handler: cmd_seed,
    },
    CommandSpec {
        name: "kill",
        aliases: &["suicide"],
        description: "Kill yourself or a target player",
        permission: "purelegacy.command.kill",
        params: &[p("player", "target", true)],
        player_only: false,
        handler: cmd_kill,
    },
];

pub fn registry() -> &'static [CommandSpec] {
    COMMANDS
}

pub fn find(name: &str) -> Option<&'static CommandSpec> {
    let name = name.to_ascii_lowercase();
    COMMANDS
        .iter()
        .find(|c| c.name == name || c.aliases.iter().any(|a| *a == name))
}

pub fn usage(server: &Server) -> String {
    let language = server.language();
    let mut lines = Vec::new();
    lines.push(server.t("command.help.header"));
    for c in COMMANDS {
        let mut s = format!("§e/{}", c.name);
        if !c.aliases.is_empty() {
            s.push_str(&format!(" §7({})", c.aliases.join(", ")));
        }
        for p in c.params {
            if p.optional {
                s.push_str(&format!(" §7[{}]", p.name));
            } else {
                s.push_str(&format!(" §f<{}>", p.name));
            }
        }
        s.push_str(&format!(
            " §8- §7{}",
            crate::server::i18n::command_description(language, c.name, c.description)
        ));
        lines.push(s);
    }
    for spec in server.plugins.command_specs() {
        lines.push(format!(
            "§e/{} §8- §7{} §8[{}]",
            spec.name, spec.description, spec.plugin_name
        ));
    }
    lines.join("\n")
}
pub fn command_defs() -> Vec<CommandDef> {
    let language = crate::server::i18n::detected_language();
    COMMANDS.iter().map(|c| spec_to_def(c, language)).collect()
}

pub fn command_defs_for(player: &Player) -> Vec<CommandDef> {
    command_defs_for_with_plugins(player, &[])
}

/// Command definitions for a player, including commands registered by plugins.
pub fn command_defs_for_server(server: &Server, player: &Player) -> Vec<CommandDef> {
    let plugin_specs = server.plugins.command_specs();
    command_defs_for_with_plugins(player, &plugin_specs)
}

pub fn command_defs_for_with_plugins(
    player: &Player,
    plugin_specs: &[crate::server::plugin::PluginCommandInfo],
) -> Vec<CommandDef> {
    let language = crate::server::i18n::detected_language();
    let mut defs: Vec<CommandDef> = COMMANDS
        .iter()
        .filter(|c| c.permission == "any" || player.has_permission(c.permission))
        .map(|c| spec_to_def(c, language))
        .collect();
    for spec in plugin_specs {
        if spec.permission == "any" || player.has_permission(&spec.permission) {
            defs.push(CommandDef {
                name: spec.name.clone(),
                description: spec.description.clone(),
                aliases: Vec::new(),
                permission: spec.permission.clone(),
                params: Vec::new(),
            });
        }
    }
    defs
}

fn spec_to_def(c: &CommandSpec, language: crate::server::i18n::Language) -> CommandDef {
    CommandDef {
        name: c.name.to_string(),
        description: crate::server::i18n::command_description(language, c.name, c.description)
            .to_string(),
        aliases: c.aliases.iter().map(|s| s.to_string()).collect(),
        permission: c.permission.to_string(),
        params: c
            .params
            .iter()
            .map(|p| CommandParamDef {
                name: p.name.to_string(),
                param_type: p.param_type.to_string(),
                optional: p.optional,
            })
            .collect(),
    }
}

/// Execute command for a player. Keeps backward-compatible API.
pub fn execute(server: &mut Server, addr: SocketAddr, cmd: ParsedCommand) -> bool {
    dispatch(server, CommandOrigin::Player(addr), &cmd.name, &cmd.args)
}

/// Parse command string (without leading /).
#[derive(Debug, Clone)]
pub struct ParsedCommand {
    pub name: String,
    pub args: Vec<String>,
}

pub fn parse(input: &str) -> ParsedCommand {
    let parts: Vec<&str> = input.split_whitespace().collect();
    let name = parts.first().copied().unwrap_or("").to_ascii_lowercase();
    let args = parts.iter().skip(1).map(|s| s.to_string()).collect();
    ParsedCommand { name, args }
}

pub fn usage_for(spec: &CommandSpec) -> String {
    let mut s = format!("§e/{}", spec.name);
    for p in spec.params {
        if p.optional {
            s.push_str(&format!(" §7[{}: {}]", p.name, p.param_type));
        } else {
            s.push_str(&format!(" §f<{}: {}>", p.name, p.param_type));
        }
    }
    s
}

fn required_param_count(spec: &CommandSpec) -> usize {
    spec.params.iter().filter(|p| !p.optional).count()
}

fn suggest_command(name: &str) -> Option<&'static str> {
    let name_l = name.to_ascii_lowercase();
    let mut best: Option<(&str, usize)> = None;
    for c in COMMANDS {
        let candidates = std::iter::once(c.name).chain(c.aliases.iter().copied());
        for cand in candidates {
            let cand_l = cand.to_ascii_lowercase();
            if cand_l.starts_with(&name_l)
                || name_l.starts_with(&cand_l)
                || cand_l.contains(&name_l)
            {
                let dist = cand_l.len().abs_diff(name_l.len());
                if best.is_none_or(|(_, d)| dist < d) {
                    best = Some((c.name, dist));
                }
            }
        }
    }
    best.map(|(n, _)| n)
}

pub fn dispatch(
    server: &mut Server,
    mut origin: CommandOrigin<'_>,
    name: &str,
    args: &[String],
) -> bool {
    if name.is_empty() {
        origin.reply(
            server,
            "§cEmpty command. Use §e/help§7 to see available commands.",
        );
        return false;
    }

    if let Some(spec) = find(name) {
        if spec.permission != "any" {
            let allowed = match &origin {
                CommandOrigin::Player(addr) => server
                    .players
                    .get(addr)
                    .map(|p| p.has_permission(spec.permission))
                    .unwrap_or(false),
                CommandOrigin::Console(_) => true,
            };
            if !allowed {
                origin.reply(server, format!("§cNo permission: §7{}", spec.permission));
                return false;
            }
        }

        if spec.player_only && origin.is_console() {
            origin.reply(server, "§cThis command can only be used in-game.");
            return false;
        }

        let required = required_param_count(spec);
        if args.len() < required {
            origin.reply(
                server,
                format!("§cUsage: {}\n§7{}", usage_for(spec), spec.description),
            );
            return false;
        }

        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        return (spec.handler)(server, &mut origin, &arg_refs);
    }

    if let Some(plugin_spec) = server.plugins.find_command(name) {
        if plugin_spec.permission != "any" {
            let allowed = match &origin {
                CommandOrigin::Player(addr) => server
                    .players
                    .get(addr)
                    .map(|p| p.has_permission(&plugin_spec.permission))
                    .unwrap_or(false),
                CommandOrigin::Console(_) => true,
            };
            if !allowed {
                origin.reply(
                    server,
                    format!("§cNo permission: §7{}", plugin_spec.permission),
                );
                return false;
            }
        }

        let sender = match &origin {
            CommandOrigin::Player(addr) => {
                server.players.get(addr).map(|p| p.name.clone())
            }
            CommandOrigin::Console(_) => None,
        };
        match server
            .plugins
            .invoke_command(name, sender.as_deref(), args)
        {
            Ok((result, out)) => {
                server.apply_plugin_output(out);
                for msg in result.replies {
                    origin.reply(server, msg);
                }
                return result.stop;
            }
            Err(e) => {
                origin.reply(server, format!("§cPlugin command failed: §7{e}"));
                return false;
            }
        }
    }

    let mut msg = format!("§cUnknown command: §f/{}§7.", name);
    if let Some(suggestion) = suggest_command(name) {
        msg.push_str(&format!(" Did you mean §e/{}§7?", suggestion));
    }
    msg.push_str(" Use §e/help§7.");
    origin.reply(server, msg);
    false
}
pub fn execute_console(server: &mut Server, input: &str) -> (String, bool) {
    let input = input.trim().trim_start_matches('/');
    let parsed = parse(input);
    let mut out = String::new();
    let stop = dispatch(
        server,
        CommandOrigin::Console(&mut out),
        &parsed.name,
        &parsed.args,
    );
    (out, stop)
}

// ---- handlers ----
