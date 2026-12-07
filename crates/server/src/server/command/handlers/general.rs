//! Gameplay, information, and lifecycle command handlers.

use crate::server::command::handlers::resolve_targets;
use crate::server::command::{usage, CommandOrigin};
use crate::server::Server;
use protocol::{packets, types::Item};
use std::net::SocketAddr;

pub(in crate::server::command) fn cmd_help(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    origin.reply(server, usage());
    false
}
pub(in crate::server::command) fn cmd_list(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    let names: Vec<String> = server
        .players
        .values()
        .filter(|p| p.completed_login)
        .map(|p| p.name.clone())
        .collect();
    origin.reply(
        server,
        format!(
            "§6Players §7({}/{})§8: §f{}",
            names.len(),
            server.config.max_players,
            if names.is_empty() {
                "§7none".to_string()
            } else {
                names.join("§7, §f")
            }
        ),
    );
    false
}
pub(in crate::server::command) fn cmd_ver(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    origin.reply(
        server,
        format!(
            "§6{} §7- MCPE §f{} §7(protocol §f{}§7)",
            server.config.name,
            protocol::ids::MINECRAFT_VERSION_NETWORK,
            protocol::ids::CURRENT_PROTOCOL
        ),
    );
    false
}
pub(in crate::server::command) fn cmd_kick(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let target = args.get(0).copied().unwrap_or("");
    if target.is_empty() {
        origin.reply(server, "§cUsage: §f/kick <player> [reason]");
        return false;
    }
    let reason = if args.len() > 1 {
        args[1..].join(" ")
    } else {
        "Kicked by server".to_string()
    };
    let targets = resolve_targets(server, origin, target);
    if targets.is_empty() {
        origin.reply(server, format!("§cPlayer not found: §f{}", target));
        return false;
    }
    let mut kicked = Vec::new();
    for addr in targets {
        let name = server
            .players
            .get(&addr)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| target.to_string());
        server.send_mcpe_one(addr, packets::disconnect(&reason));
        server.flush_outboxes();
        server.rak.disconnect(&addr);
        server.on_disconnect(addr, &format!("kicked: {reason}"));
        kicked.push(name);
    }
    origin.reply(
        server,
        format!("§aKicked §f{}§7: §f{}", kicked.join("§7, §f"), reason),
    );
    false
}
pub(in crate::server::command) fn cmd_pos(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    if let Some(addr) = origin.player_addr() {
        if let Some(p) = server.players.get(&addr) {
            origin.reply(
                server,
                format!("§6Position: §f{:.1} §7/ §f{:.1} §7/ §f{:.1}", p.x, p.y, p.z),
            );
        }
    }
    false
}
pub(in crate::server::command) fn cmd_spawn(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    if let Some(addr) = origin.player_addr() {
        let (sx, sy, sz) = server.world.spawn_point();
        let (yaw, pitch) = server
            .players
            .get(&addr)
            .map(|p| (p.yaw, p.pitch))
            .unwrap_or((0.0, 0.0));
        server.teleport_player(addr, sx, sy, sz, yaw, pitch);
        origin.reply(server, "§aTeleported to spawn.");
    }
    false
}
pub(in crate::server::command) fn cmd_time(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage =
        "§cUsage: §f/time [set <time>|add <ticks>] §7(day, noon, sunset, night, midnight, sunrise)";
    let action = args.first().copied().map(str::to_ascii_lowercase);
    match action.as_deref() {
        None | Some("query") => {
            origin.reply(
                server,
                format!(
                    "§6Time: §f{} §7({} ticks) §7Server tick: §f{}",
                    format_world_time(server.world_time),
                    server.world_time,
                    server.tick
                ),
            );
        }
        Some("set") | Some("add") => {
            if !has_permission(server, origin, "purelegacy.command.time.set") {
                origin.reply(server, "§cNo permission: §7purelegacy.command.time.set");
                return false;
            }
            let Some(value) = args.get(1).and_then(|raw| parse_time_value(raw)) else {
                origin.reply(server, usage);
                return false;
            };
            let setting = action.as_deref() == Some("set");
            let time = if setting {
                value
            } else {
                server.world_time.saturating_add(value)
            }
            .rem_euclid(crate::server::DAY_LENGTH_TICKS);
            server.world_time = time;
            server.broadcast(&[packets::set_time(time)], None);
            origin.reply(
                server,
                format!(
                    "§aTime {} to §f{} §7({} ticks)",
                    if setting { "set" } else { "added" },
                    format_world_time(time),
                    time
                ),
            );
        }
        _ => origin.reply(server, usage),
    }
    false
}
pub(in crate::server::command) fn cmd_difficulty(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage = "§cUsage: §f/difficulty <peaceful|easy|normal|hard>";
    let Some(raw) = args.first() else {
        origin.reply(
            server,
            format!(
                "§6Difficulty: §f{} §7({})",
                difficulty_name(server.difficulty),
                server.difficulty
            ),
        );
        return false;
    };
    let Some(value) = parse_difficulty(raw) else {
        origin.reply(server, usage);
        return false;
    };
    server.difficulty = value;
    server.broadcast(&[packets::set_difficulty(value)], None);
    origin.reply(
        server,
        format!(
            "§aDifficulty set to §f{} §7({})",
            difficulty_name(value),
            value
        ),
    );
    false
}
pub(in crate::server::command) fn cmd_netstats(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    let g = server.rak.global_stats();
    let sessions = server.rak.session_stats();
    let retrans: u64 = sessions.iter().map(|s| s.retransmits).sum();
    let mut lines = vec![format!(
        "§6Net: §f{}§7 sess, in §f{}§7/§f{}B§7, out §f{}§7/§f{}B§7, retrans §f{}§7, dropped §f{}§7, malformed §f{}",
        g.sessions, g.packets_in, g.bytes_in, g.packets_out, g.bytes_out, retrans, g.dropped_frames, g.malformed_packets
    )];
    for s in &sessions {
        lines.push(format!(
            "§7- §f{}§7 mtu §f{} §7ping §f{:.1}ms §7rto §f{}ms §7rec §f{} §7q §f{} §7ord §f{} §7split §f{} §7ret §f{} §7drop §f{}",
            s.addr, s.mtu, s.srtt_ms, s.rto_ms, s.recovery, s.queued_frames, s.ordered_queue, s.splits, s.retransmits, s.dropped_frames
        ));
    }
    origin.reply(server, lines.join("\n"));
    false
}
pub(in crate::server::command) fn cmd_particle(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage = "§cUsage: §f/particle <name> <x> <y> <z> [dx] [dy] [dz] [count] [data]";
    if args.len() < 4 {
        origin.reply(server, usage);
        return false;
    }

    let name = args[0].to_ascii_lowercase();
    let x = args[1].parse::<f32>().ok();
    let y = args[2].parse::<f32>().ok();
    let z = args[3].parse::<f32>().ok();
    let (Some(x), Some(y), Some(z)) = (x, y, z) else {
        origin.reply(server, usage);
        return false;
    };

    let xd = args
        .get(4)
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(0.0);
    let yd = args
        .get(5)
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(0.0);
    let zd = args
        .get(6)
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(0.0);
    let count = args
        .get(7)
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(1)
        .max(1)
        .min(1000);
    let data = args.get(8).and_then(|s| s.parse::<i32>().ok());

    let Some(particle) = protocol::particles::Particle::from_name(&name, data) else {
        origin.reply(server, format!("§cUnknown particle: §f{name}"));
        return false;
    };

    // `PocketMine ParticleCommand`: random signed offset inside ±xd/±yd/±zd.
    for _ in 0..count {
        let px = x + (rand::random::<f32>() * 2.0 - 1.0) * xd;
        let py = y + (rand::random::<f32>() * 2.0 - 1.0) * yd;
        let pz = z + (rand::random::<f32>() * 2.0 - 1.0) * zd;
        server.broadcast_particle(particle, px, py, pz);
    }

    origin.reply(server, format!("§aEmitted particle §f{name} §a×{count}"));
    false
}
pub(in crate::server::command) fn cmd_status(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    let uptime = server.started_at.elapsed();
    let secs = uptime.as_secs();
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    let tps = server.tps();
    let mspt = server.mspt();
    let online = server
        .players
        .values()
        .filter(|p| p.completed_login)
        .count();
    let total = server.players.len();
    let outbox: usize = server.players.values().map(|p| p.outbox.len()).sum();
    let outbox_bytes: usize = server
        .players
        .values()
        .map(|p| p.outbox.iter().map(|pkt| pkt.len()).sum::<usize>())
        .sum();
    let outbox_pressure_max: u8 = server
        .players
        .values()
        .map(|p| p.outbox_pressure)
        .max()
        .unwrap_or(0);
    let chunks_queued: usize = server.players.values().map(|p| p.chunk_queue.len()).sum();
    let g = server.rak.global_stats();
    let sessions = server.rak.session_stats();
    let retrans: u64 = sessions.iter().map(|x| x.retransmits).sum();
    let lines = vec![
        format!("§6=== Server Status ==="),
        format!("§7Version: §f{} §7(MCPE {} / proto {})", server.config.name, protocol::ids::MINECRAFT_VERSION_NETWORK, protocol::ids::CURRENT_PROTOCOL),
        format!("§7Uptime: §f{:02}:{:02}:{:02} §7Tick: §f{} §7TPS: §f{:.2} §7MSPT: §f{:.2}ms", h, m, s, server.tick, tps, mspt),
        format!("§7Players: §f{}/{} §7(connected: {})", online, server.config.max_players, total),
        format!("§7Outbox: §f{} pkts §7/ §f{:.1} KiB §7Dropped: §f{} §7Pressure max: §f{} §7Chunk queue: §f{}", outbox, outbox_bytes as f64 / 1024.0, server.outbox_dropped, outbox_pressure_max, chunks_queued),
        format!("§7Net: §f{}§7 sess, in §f{}§7/§f{}B§7, out §f{}§7/§f{}B§7, retrans §f{}§7, drop §f{}§7, bad §f{}",
            g.sessions, g.packets_in, g.bytes_in, g.packets_out, g.bytes_out, retrans, g.dropped_frames, g.malformed_packets),
    ];
    origin.reply(server, lines.join("\n"));
    false
}
pub(in crate::server::command) fn cmd_profiler(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let action = args.first().copied().unwrap_or("report");
    match action.to_ascii_lowercase().as_str() {
        "on" | "enable" => {
            crate::profiler::set_enabled(true);
            origin.reply(server, "§aProfiler enabled.");
        }
        "off" | "disable" => {
            crate::profiler::set_enabled(false);
            origin.reply(server, "§eProfiler disabled.");
        }
        "reset" | "clear" => {
            crate::profiler::reset();
            origin.reply(server, "§eProfiler stats reset.");
        }
        "snapshot" | "report" | "dump" | "system" => {
            let reset = action.eq_ignore_ascii_case("report");
            let system_only = action.eq_ignore_ascii_case("system");

            // Full report file (scopes + counters + gauges + system) written
            // before any reset drains the data.
            let _ = crate::profiler::write_full_report();

            let rows = crate::profiler::snapshot_rows();
            let counters = crate::profiler::counters_snapshot();
            let gauges = crate::profiler::gauges_snapshot();
            let sys = crate::profiler::system_metrics();
            if reset {
                let _ = crate::profiler::report_and_reset();
            }

            if system_only {
                origin.reply(server, system_lines(&sys).join("\n"));
                return false;
            }

            if rows.is_empty() && counters.is_empty() && gauges.is_empty() {
                origin.reply(
                    server,
                    "§7Profiler: no data (is it enabled? use /profiler on)",
                );
                return false;
            }

            let mut lines = Vec::new();
            lines.push(format!(
                "§6=== Profiler {} ===",
                if reset { "report" } else { "snapshot" }
            ));
            for r in rows.iter().take(20) {
                lines.push(format!(
                    "§7{} §fcount={} §7total=§f{:.2}ms §7avg=§f{:.3}ms §7p50=§f{:.3}ms §7p95=§f{:.3}ms §7p99=§f{:.3}ms §7max=§f{:.3}ms",
                    r.name, r.count, r.total_ms, r.avg_ms, r.p50_ms, r.p95_ms, r.p99_ms, r.max_ms
                ));
            }
            if !counters.is_empty() {
                lines.push("§6-- counters --".to_string());
                for (name, total) in counters.iter().take(15) {
                    lines.push(format!("§7{name} §f{total}"));
                }
            }
            if !gauges.is_empty() {
                lines.push("§6-- gauges --".to_string());
                for (name, value) in gauges.iter().take(15) {
                    lines.push(format!("§7{name} §f{value:.3}"));
                }
            }
            lines.extend(system_lines(&sys));
            lines.push("§7File: logs/profiler-full.txt".to_string());
            origin.reply(server, lines.join("\n"));
        }
        _ => {
            origin.reply(server, "§eUsage: /profiler <on|off|report|snapshot|system|reset>");
        }
    }
    let _ = server;
    false
}

fn system_lines(sys: &crate::profiler::SystemMetrics) -> Vec<String> {
    vec![
        "§6-- system --".to_string(),
        format!(
            "§7cpu_process=§f{}% §7cpu_system=§f{}% §7threads=§f{} §7uptime=§f{}s",
            sys.process_cpu_percent.map(|x| format!("{x:.1}")).unwrap_or_else(|| "n/a".into()),
            sys.system_cpu_percent.map(|x| format!("{x:.1}")).unwrap_or_else(|| "n/a".into()),
            sys.thread_count.map(|t| t.to_string()).unwrap_or_else(|| "n/a".into()),
            sys.process_uptime_secs.map(|s| format!("{s:.0}")).unwrap_or_else(|| "n/a".into()),
        ),
        format!(
            "§7mem_rss=§f{} §7mem_peak=§f{} §7mem_virt=§f{} §7sys_total=§f{} §7sys_avail=§f{}",
            fmt_bytes(sys.memory_rss_bytes),
            fmt_bytes(sys.memory_peak_bytes),
            fmt_bytes(sys.memory_virtual_bytes),
            fmt_bytes(sys.system_memory_total_bytes),
            fmt_bytes(sys.system_memory_available_bytes),
        ),
    ]
}

fn fmt_bytes(v: Option<u64>) -> String {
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
pub(in crate::server::command) fn cmd_say(
    server: &mut Server,
    _origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let msg = args.join(" ");
    if !msg.is_empty() {
        server.broadcast(
            &[packets::text_system(&format!("§d[Server] §f{}", msg))],
            None,
        );
    }
    false
}
pub(in crate::server::command) fn cmd_stop(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    if matches!(origin, CommandOrigin::Player(_)) {
        origin.reply(server, "§cStopping server...");
    }
    true
}
pub(in crate::server::command) fn cmd_give(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let Some(addr) = origin.player_addr() else {
        return false;
    };
    let id: i32 = args.get(0).and_then(|s| s.parse().ok()).unwrap_or(1);
    let count: u8 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1).max(1);
    let damage: i16 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let item = Item::new(id, damage, count);
    let (content_pkt, msg) = {
        let Some(player) = server.players.get_mut(&addr) else {
            return false;
        };
        if player.give_item(item).is_some() {
            let content_pkt = packets::container_set_content(
                0,
                player.entity_id,
                &player.inventory,
                &player.hotbar,
            );
            (Some(content_pkt), format!("Gave {} x{}", id, count))
        } else {
            (None, "§cInventory full".to_string())
        }
    };
    if let Some(pkt) = content_pkt {
        server.send_mcpe_one(addr, pkt);
    }
    origin.reply(server, msg);
    false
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
pub(in crate::server::command) fn cmd_gamemode(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let Some(mode) = args.get(0).and_then(|s| parse_gamemode(s)) else {
        origin.reply(
            server,
            "§cUsage: §f/gamemode <mode> [player] §7(0/s, 1/c, 2/a, 3/sp)",
        );
        return false;
    };
    let targets: Vec<SocketAddr> = if let Some(name) = args.get(1) {
        let t = resolve_targets(server, origin, name);
        if t.is_empty() {
            origin.reply(server, format!("§cPlayer not found: §f{}", name));
            return false;
        }
        t
    } else if let Some(addr) = origin.player_addr() {
        vec![addr]
    } else {
        origin.reply(server, "§cUsage: §f/gamemode <mode> <player>");
        return false;
    };

    let mut names = Vec::new();
    for target_addr in targets {
        let (pkts, runtime_id, metadata, target_name, spectator) = {
            let Some(player) = server.players.get_mut(&target_addr) else {
                continue;
            };
            player.set_gamemode(mode);
            let runtime_id = player.runtime_id;
            let entity_id = player.entity_id;
            let metadata = player.metadata();
            let target_name = player.name.clone();
            let spectator = player.is_spectator();
            let creative = if spectator {
                Vec::new()
            } else {
                crate::server::player::creative_items()
            };
            let pkts = vec![
                packets::set_player_game_type(player.client_friendly_gamemode()),
                player.adventure_settings_packet(),
                packets::set_entity_data(runtime_id, &metadata),
                packets::container_set_content(121, entity_id, &creative, &[]),
            ];
            (pkts, runtime_id, metadata, target_name, spectator)
        };
        server.send_mcpe(target_addr, &pkts);
        if spectator {
            server.sync_spectator_flight(target_addr);
        }
        server.broadcast(
            &[packets::set_entity_data(runtime_id, &metadata)],
            Some(target_addr),
        );
        if origin.player_addr() != Some(target_addr) {
            server.send_mcpe_one(
                target_addr,
                packets::text_system(&format!(
                    "Your gamemode was set to {} ({})",
                    gamemode_name(mode),
                    mode
                )),
            );
        }
        names.push(target_name);
    }
    if !names.is_empty() {
        origin.reply(
            server,
            format!(
                "§aSet gamemode of §f{} §ato §f{} §7({})",
                names.join("§7, §f"),
                gamemode_name(mode),
                mode
            ),
        );
    }
    false
}
pub(in crate::server::command) fn cmd_tp(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let Some(addr) = origin.player_addr() else {
        return false;
    };
    let coords = (
        args.get(0).and_then(|s| s.parse().ok()),
        args.get(1).and_then(|s| s.parse().ok()),
        args.get(2).and_then(|s| s.parse().ok()),
    );
    if let (Some(x), Some(y), Some(z)) = coords {
        let (yaw, pitch) = server
            .players
            .get(&addr)
            .map(|p| (p.yaw, p.pitch))
            .unwrap_or((0.0, 0.0));
        server.teleport_player(addr, x, y, z, yaw, pitch);
        origin.reply(
            server,
            format!("§aTeleported to §f{:.1} {:.1} {:.1}", x, y, z),
        );
    } else {
        origin.reply(server, "§cUsage: §f/tp <x> <y> <z>");
    }
    false
}

const TITLE_CLEAR: i32 = 0;
const TITLE_RESET: i32 = 1;
const TITLE_TITLE: i32 = 2;
const TITLE_SUBTITLE: i32 = 3;
const TITLE_ACTIONBAR: i32 = 4;
const TITLE_TIMES: i32 = 5;

/// Natural-language and numeric values accepted by `/time set`.
fn parse_time_value(value: &str) -> Option<i32> {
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
fn format_world_time(time: i32) -> String {
    let ticks = time.rem_euclid(crate::server::DAY_LENGTH_TICKS);
    let hours = ((ticks / 1_000) + 6) % 24;
    let minutes = (ticks % 1_000) * 60 / 1_000;
    format!("{hours:02}:{minutes:02}")
}

fn parse_difficulty(value: &str) -> Option<u32> {
    match value.to_ascii_lowercase().as_str() {
        "0" | "p" | "peaceful" => Some(0),
        "1" | "e" | "easy" => Some(1),
        "2" | "n" | "normal" => Some(2),
        "3" | "h" | "hard" => Some(3),
        _ => None,
    }
}

fn difficulty_name(difficulty: u32) -> &'static str {
    match difficulty {
        0 => "Peaceful",
        1 => "Easy",
        2 => "Normal",
        3 => "Hard",
        _ => "Unknown",
    }
}

fn parse_title_action(value: &str) -> Option<i32> {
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

fn parse_sound_scalar(raw: Option<&str>, default: f32) -> Option<f32> {
    match raw {
        None => Some(default),
        Some(raw) => raw
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 0.0),
    }
}

/// `PlaySoundPacket` uses fixed-point block coordinates (`coord * 8`).
fn sound_coord(coord: f32) -> i32 {
    (coord * 8.0).clamp(i32::MIN as f32, i32::MAX as f32) as i32
}

fn has_permission(server: &Server, origin: &CommandOrigin<'_>, permission: &str) -> bool {
    match origin.player_addr() {
        Some(addr) => server
            .players
            .get(&addr)
            .map(|p| p.has_permission(permission))
            .unwrap_or(false),
        None => true,
    }
}

pub(in crate::server::command) fn cmd_title(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage = "§cUsage: §f/title <player> <clear|reset|title|subtitle|actionbar|times> [text]";
    if args.len() < 2 {
        origin.reply(server, usage);
        return false;
    }
    let Some(action) = parse_title_action(args[1]) else {
        origin.reply(server, usage);
        return false;
    };
    let text = args[2..].join(" ");
    if matches!(action, TITLE_TITLE | TITLE_SUBTITLE | TITLE_ACTIONBAR) && text.is_empty() {
        origin.reply(server, usage);
        return false;
    }
    let times = if action == TITLE_TIMES {
        let parsed = (
            args.get(2).and_then(|s| s.parse::<i32>().ok()),
            args.get(3).and_then(|s| s.parse::<i32>().ok()),
            args.get(4).and_then(|s| s.parse::<i32>().ok()),
        );
        match parsed {
            (Some(fade_in), Some(stay), Some(fade_out))
                if fade_in >= 0 && stay >= 0 && fade_out >= 0 =>
            {
                Some((fade_in, stay, fade_out))
            }
            _ => {
                origin.reply(
                    server,
                    "§cUsage: §f/title <player> times <fadeIn> <stay> <fadeOut>",
                );
                return false;
            }
        }
    } else {
        None
    };

    let targets = resolve_targets(server, origin, args[0]);
    if targets.is_empty() {
        origin.reply(server, format!("§cPlayer not found: §f{}", args[0]));
        return false;
    }

    let mut names = Vec::new();
    for addr in targets {
        let pkt = {
            let Some(player) = server.players.get_mut(&addr) else {
                continue;
            };
            if let Some((fade_in, stay, fade_out)) = times {
                player.title_fade_in = fade_in;
                player.title_stay = stay;
                player.title_fade_out = fade_out;
            }
            let pkt = packets::set_title(
                action,
                &text,
                player.title_fade_in,
                player.title_stay,
                player.title_fade_out,
            );
            names.push(player.name.clone());
            pkt
        };
        server.send_mcpe_one(addr, pkt);
    }
    if names.is_empty() {
        origin.reply(server, format!("§cPlayer not found: §f{}", args[0]));
    } else {
        origin.reply(
            server,
            format!("§aUpdated title for §f{}", names.join("§7, §f")),
        );
    }
    false
}

pub(in crate::server::command) fn cmd_playsound(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage = "§cUsage: §f/playsound <sound> [player] [volume] [pitch]";
    let Some(sound) = args.first().copied().filter(|s| !s.is_empty()) else {
        origin.reply(server, usage);
        return false;
    };
    let (targets, scalar_index) = match args.get(1).copied() {
        Some(candidate) => {
            let resolved = resolve_targets(server, origin, candidate);
            if !resolved.is_empty() {
                (resolved, 2)
            } else if candidate.parse::<f32>().is_ok() {
                match origin.player_addr() {
                    Some(addr) => (vec![addr], 1),
                    None => {
                        origin.reply(server, format!("§cPlayer not found: §f{candidate}"));
                        return false;
                    }
                }
            } else {
                origin.reply(server, format!("§cPlayer not found: §f{candidate}"));
                return false;
            }
        }
        None => match origin.player_addr() {
            Some(addr) => (vec![addr], 1),
            None => {
                origin.reply(server, usage);
                return false;
            }
        },
    };
    let Some(volume) = parse_sound_scalar(args.get(scalar_index).copied(), 1.0) else {
        origin.reply(server, usage);
        return false;
    };
    let Some(pitch) = parse_sound_scalar(args.get(scalar_index + 1).copied(), 1.0) else {
        origin.reply(server, usage);
        return false;
    };

    let mut names = Vec::new();
    for addr in targets {
        let Some((name, x, y, z, spawned)) = server
            .players
            .get(&addr)
            .map(|p| (p.name.clone(), p.x, p.y, p.z, p.spawned))
        else {
            continue;
        };
        if !spawned {
            continue;
        }
        server.send_mcpe_one(
            addr,
            packets::play_sound(
                sound,
                sound_coord(x),
                sound_coord(y),
                sound_coord(z),
                volume,
                pitch,
            ),
        );
        names.push(name);
    }
    if names.is_empty() {
        origin.reply(server, "§cNo spawned players matched.");
    } else {
        origin.reply(
            server,
            format!("§aPlayed §f{} §afor §f{}", sound, names.join("§7, §f")),
        );
    }
    false
}

pub(in crate::server::command) fn cmd_stopsound(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage = "§cUsage: §f/stopsound [player] [sound]";
    let (targets, sound_index) = match args.first().copied() {
        Some(candidate) => {
            let resolved = resolve_targets(server, origin, candidate);
            if !resolved.is_empty() {
                (resolved, 1)
            } else if let Some(addr) = origin.player_addr() {
                (vec![addr], 0)
            } else {
                origin.reply(server, format!("§cPlayer not found: §f{candidate}"));
                return false;
            }
        }
        None => match origin.player_addr() {
            Some(addr) => (vec![addr], 0),
            None => {
                origin.reply(server, usage);
                return false;
            }
        },
    };
    let sound = args.get(sound_index).copied().filter(|s| !s.is_empty());
    let pkt = packets::stop_sound(sound.unwrap_or(""), sound.is_none());

    let mut names = Vec::new();
    for addr in targets {
        let Some((name, spawned)) = server
            .players
            .get(&addr)
            .map(|p| (p.name.clone(), p.spawned))
        else {
            continue;
        };
        if !spawned {
            continue;
        }
        server.send_mcpe_one(addr, pkt.clone());
        names.push(name);
    }
    if names.is_empty() {
        origin.reply(server, "§cNo spawned players matched.");
    } else {
        let what = sound
            .map(|s| format!("sound §f{s}§a"))
            .unwrap_or_else(|| "all sounds".to_string());
        origin.reply(
            server,
            format!("§aStopped {what} for §f{}", names.join("§7, §f")),
        );
    }
    false
}

pub(in crate::server::command) fn cmd_transfer(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage = "§cUsage: §f/transfer <player> <address> [port] §7or §f/transfer <address> [port]";
    let Some(first) = args.first().copied() else {
        origin.reply(server, usage);
        return false;
    };
    let (targets, address_index) = {
        let resolved = resolve_targets(server, origin, first);
        if !resolved.is_empty() {
            if args.len() < 2 {
                origin.reply(server, usage);
                return false;
            }
            (resolved, 1)
        } else if let Some(addr) = origin.player_addr() {
            (vec![addr], 0)
        } else {
            origin.reply(server, format!("§cPlayer not found: §f{first}"));
            return false;
        }
    };
    let address = args[address_index].trim();
    if address.is_empty() || address.len() > 255 {
        origin.reply(server, "§cInvalid transfer address.");
        return false;
    }
    let port = match args.get(address_index + 1).copied() {
        None => 19132,
        Some(raw) => match raw.parse::<u16>() {
            Ok(port) if port > 0 => port,
            _ => {
                origin.reply(server, "§cInvalid transfer port (1-65535).");
                return false;
            }
        },
    };

    let pkt: std::sync::Arc<[u8]> = packets::transfer(address, port).into();
    let mut names = Vec::new();
    for &addr in &targets {
        let Some(name) = server.players.get(&addr).map(|p| p.name.clone()) else {
            continue;
        };
        server.send_mcpe_shared_one(addr, std::sync::Arc::clone(&pkt));
        names.push(name);
    }
    if names.is_empty() {
        origin.reply(server, "§cNo players matched.");
        return false;
    }
    origin.reply(
        server,
        format!(
            "§aTransferring §f{} §ato §f{}:{}",
            names.join("§7, §f"),
            address,
            port
        ),
    );
    server.flush_outboxes();
    for addr in targets {
        if server.players.contains_key(&addr) {
            server.rak.disconnect(&addr);
            server.on_disconnect(addr, "transferred");
        }
    }
    false
}

pub(in crate::server::command) fn cmd_credits(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage = "§cUsage: §f/credits <player> [start|end]";
    let Some(target) = args.first().copied() else {
        origin.reply(server, usage);
        return false;
    };
    let status = match args.get(1).map(|s| s.to_ascii_lowercase()).as_deref() {
        None | Some("start") => 0,
        Some("end") => 1,
        _ => {
            origin.reply(server, usage);
            return false;
        }
    };
    let targets = resolve_targets(server, origin, target);
    if targets.is_empty() {
        origin.reply(server, format!("§cPlayer not found: §f{target}"));
        return false;
    }
    let mut names = Vec::new();
    for addr in targets {
        let Some((name, runtime_id, spawned)) = server
            .players
            .get(&addr)
            .map(|p| (p.name.clone(), p.runtime_id, p.spawned))
        else {
            continue;
        };
        if !spawned {
            continue;
        }
        server.send_mcpe_one(addr, packets::show_credits(runtime_id, status));
        names.push(name);
    }
    if names.is_empty() {
        origin.reply(server, "§cNo spawned players matched.");
    } else {
        origin.reply(
            server,
            format!(
                "§a{} credits for §f{}",
                if status == 0 { "Started" } else { "Ended" },
                names.join("§7, §f")
            ),
        );
    }
    false
}

pub(in crate::server::command) fn cmd_camera(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage = "§cUsage: §f/camera <player> <targetPlayer|self>";
    if args.len() < 2 {
        origin.reply(server, usage);
        return false;
    }
    let viewers = resolve_targets(server, origin, args[0]);
    if viewers.is_empty() {
        origin.reply(server, format!("§cPlayer not found: §f{}", args[0]));
        return false;
    }
    let target_runtime = if args[1].eq_ignore_ascii_case("self") {
        origin
            .player_addr()
            .and_then(|a| server.players.get(&a).map(|p| p.runtime_id))
    } else {
        let targets = resolve_targets(server, origin, args[1]);
        targets
            .first()
            .and_then(|a| server.players.get(a).map(|p| p.runtime_id))
    };
    let Some(target_runtime) = target_runtime else {
        origin.reply(server, format!("§cCamera target not found: §f{}", args[1]));
        return false;
    };

    let mut names = Vec::new();
    for addr in viewers {
        let Some((name, spawned)) = server
            .players
            .get(&addr)
            .map(|p| (p.name.clone(), p.spawned))
        else {
            continue;
        };
        if !spawned {
            continue;
        }
        // Camera packet uses signed varint runtime id in this protocol build.
        server.send_mcpe_one(addr, packets::camera(target_runtime as i32));
        names.push(name);
    }
    if names.is_empty() {
        origin.reply(server, "§cNo spawned players matched.");
    } else {
        origin.reply(
            server,
            format!("§aCamera updated for §f{}", names.join("§7, §f")),
        );
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_values_accept_names_and_numbers() {
        assert_eq!(parse_time_value("day"), Some(1_000));
        assert_eq!(parse_time_value("DayTime"), Some(1_000));
        assert_eq!(parse_time_value("noon"), Some(6_000));
        assert_eq!(parse_time_value("sunset"), Some(12_000));
        assert_eq!(parse_time_value("night"), Some(13_000));
        assert_eq!(parse_time_value("midnight"), Some(18_000));
        assert_eq!(parse_time_value("sunrise"), Some(23_000));
        assert_eq!(parse_time_value("17000"), Some(17_000));
        assert_eq!(parse_time_value("nope"), None);
    }

    #[test]
    fn world_time_formats_as_in_game_clock() {
        assert_eq!(format_world_time(0), "06:00");
        assert_eq!(format_world_time(6_000), "12:00");
        assert_eq!(format_world_time(12_000), "18:00");
        assert_eq!(format_world_time(18_000), "00:00");
        assert_eq!(format_world_time(23_999), "05:59");
        // Normalises values outside one day.
        assert_eq!(format_world_time(24_000), "06:00");
        assert_eq!(format_world_time(-6_000), "00:00");
    }

    #[test]
    fn difficulty_names_round_trip() {
        for (name, value) in [
            ("peaceful", 0),
            ("easy", 1),
            ("normal", 2),
            ("hard", 3),
            ("0", 0),
            ("3", 3),
        ] {
            assert_eq!(parse_difficulty(name), Some(value));
            assert!(!difficulty_name(value).is_empty());
        }
        assert_eq!(parse_difficulty("4"), None);
        assert_eq!(parse_difficulty("impossible"), None);
    }

    #[test]
    fn title_actions_map_to_protocol_constants() {
        assert_eq!(parse_title_action("clear"), Some(TITLE_CLEAR));
        assert_eq!(parse_title_action("reset"), Some(TITLE_RESET));
        assert_eq!(parse_title_action("title"), Some(TITLE_TITLE));
        assert_eq!(parse_title_action("subtitle"), Some(TITLE_SUBTITLE));
        assert_eq!(parse_title_action("actionbar"), Some(TITLE_ACTIONBAR));
        assert_eq!(parse_title_action("action_bar"), Some(TITLE_ACTIONBAR));
        assert_eq!(parse_title_action("times"), Some(TITLE_TIMES));
        assert_eq!(parse_title_action("unknown"), None);
    }

    #[test]
    fn sound_coordinates_use_eighth_block_units() {
        assert_eq!(sound_coord(1.5), 12);
        assert_eq!(sound_coord(-0.5), -4);
        assert_eq!(sound_coord(0.1), 0);
        assert_eq!(sound_coord(64.0), 512);
    }
}

pub(in crate::server::command) fn cmd_plugins(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    let plugins = server.plugins.plugins();
    if plugins.is_empty() {
        origin.reply(
            server,
            format!(
                "�6Plugins �7(0): �7none �8(dir: {})",
                server.plugins.plugins_dir().display()
            ),
        );
        return false;
    }

    let mut names = Vec::with_capacity(plugins.len());
    for p in plugins {
        let status = if p.enabled() { "�a" } else { "�c" };
        names.push(format!("{}{} �7{}", status, p.name(), p.version()));
    }
    origin.reply(
        server,
        format!(
            "�6Plugins �7({}): �f{}",
            plugins.len(),
            names.join("�7, �f")
        ),
    );
    false
}

pub(in crate::server::command) fn cmd_me(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let action = args.join(" ").trim().to_string();
    if action.is_empty() {
        origin.reply(server, "§cUsage: §e/me <action>");
        return false;
    }
    let name = match origin {
        CommandOrigin::Player(addr) => server
            .players
            .get(addr)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Player".to_string()),
        CommandOrigin::Console(_) => "Server".to_string(),
    };
    server.broadcast(
        &[packets::text_system(&format!("* {} {}", name, action))],
        None,
    );
    false
}

pub(in crate::server::command) fn cmd_msg(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    if args.len() < 2 {
        origin.reply(server, "§cUsage: §e/msg <player> <message>");
        return false;
    }
    let target_name = args[0];
    let message = args[1..].join(" ");
    if message.trim().is_empty() {
        origin.reply(server, "§cUsage: §e/msg <player> <message>");
        return false;
    }

    let sender_name = match origin {
        CommandOrigin::Player(addr) => server
            .players
            .get(addr)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Player".to_string()),
        CommandOrigin::Console(_) => "Server".to_string(),
    };

    let target = server
        .players
        .iter()
        .find(|(_, p)| p.name.eq_ignore_ascii_case(target_name) && p.is_spawned())
        .map(|(addr, p)| (*addr, p.name.clone()));

    let Some((target_addr, target_display)) = target else {
        origin.reply(server, format!("§cPlayer not found: §f{}", target_name));
        return false;
    };

    let to_target = format!("§7[§d{} §7-> §dYou§7] §f{}", sender_name, message);
    let to_sender = format!("§7[§dYou §7-> §d{}§7] §f{}", target_display, message);

    server.send_mcpe_one(target_addr, packets::text_system(&to_target));
    match origin {
        CommandOrigin::Player(addr) if *addr == target_addr => {}
        CommandOrigin::Player(addr) => server.send_mcpe_one(*addr, packets::text_system(&to_sender)),
        CommandOrigin::Console(out) => {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("[You -> {}] {}", target_display, message));
        }
    }
    false
}

pub(in crate::server::command) fn cmd_seed(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    origin.reply(server, format!("§6World seed: §f{}", server.world_seed));
    false
}

pub(in crate::server::command) fn cmd_kill(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let target_addr = if let Some(name) = args.first() {
        let found = server
            .players
            .iter()
            .find(|(_, p)| p.name.eq_ignore_ascii_case(name) && p.is_spawned())
            .map(|(addr, p)| (*addr, p.name.clone()));
        let Some((addr, display)) = found else {
            origin.reply(server, format!("§cPlayer not found: §f{}", name));
            return false;
        };
        // Only allow killing others if console/op context already passed permission check.
        // Permission is checked at dispatch; this is just the target resolution.
        if let CommandOrigin::Player(sender) = origin {
            if *sender != addr && !server.players.get(sender).is_some_and(|p| p.is_op || p.has_permission("purelegacy.command.kill.others")) {
                origin.reply(server, "§cYou can only kill yourself.");
                return false;
            }
        }
        origin.reply(server, format!("§eKilled §f{}", display));
        addr
    } else {
        match origin {
            CommandOrigin::Player(addr) => *addr,
            CommandOrigin::Console(_) => {
                origin.reply(server, "§cUsage: §e/kill <player>");
                return false;
            }
        }
    };

    if !server.damage_player(target_addr, 1_000_000) {
        // If already dead or not damageable, still give feedback.
        let msg = "§cTarget cannot be killed right now.";
        origin.reply(server, msg);
    }
    false
}
