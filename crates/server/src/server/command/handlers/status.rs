//! Server status, profiler and lifecycle commands.

use super::common::*;
use crate::server::command::usage;
use crate::server::command::CommandOrigin;
use crate::server::Server;

pub(in crate::server::command) fn cmd_help(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    origin.reply(server, usage());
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
        "Р В РІР‚в„ўР вЂ™Р’В§6Net: Р В РІР‚в„ўР вЂ™Р’В§f{}Р В РІР‚в„ўР вЂ™Р’В§7 sess, in Р В РІР‚в„ўР вЂ™Р’В§f{}Р В РІР‚в„ўР вЂ™Р’В§7/Р В РІР‚в„ўР вЂ™Р’В§f{}BР В РІР‚в„ўР вЂ™Р’В§7, out Р В РІР‚в„ўР вЂ™Р’В§f{}Р В РІР‚в„ўР вЂ™Р’В§7/Р В РІР‚в„ўР вЂ™Р’В§f{}BР В РІР‚в„ўР вЂ™Р’В§7, retrans Р В РІР‚в„ўР вЂ™Р’В§f{}Р В РІР‚в„ўР вЂ™Р’В§7, dropped Р В РІР‚в„ўР вЂ™Р’В§f{}Р В РІР‚в„ўР вЂ™Р’В§7, malformed Р В РІР‚в„ўР вЂ™Р’В§f{}",
        g.sessions, g.packets_in, g.bytes_in, g.packets_out, g.bytes_out, retrans, g.dropped_frames, g.malformed_packets
    )];
    for s in &sessions {
        lines.push(format!(
            "Р В РІР‚в„ўР вЂ™Р’В§7- Р В РІР‚в„ўР вЂ™Р’В§f{}Р В РІР‚в„ўР вЂ™Р’В§7 mtu Р В РІР‚в„ўР вЂ™Р’В§f{} Р В РІР‚в„ўР вЂ™Р’В§7ping Р В РІР‚в„ўР вЂ™Р’В§f{:.1}ms Р В РІР‚в„ўР вЂ™Р’В§7rto Р В РІР‚в„ўР вЂ™Р’В§f{}ms Р В РІР‚в„ўР вЂ™Р’В§7rec Р В РІР‚в„ўР вЂ™Р’В§f{} Р В РІР‚в„ўР вЂ™Р’В§7q Р В РІР‚в„ўР вЂ™Р’В§f{} Р В РІР‚в„ўР вЂ™Р’В§7ord Р В РІР‚в„ўР вЂ™Р’В§f{} Р В РІР‚в„ўР вЂ™Р’В§7split Р В РІР‚в„ўР вЂ™Р’В§f{} Р В РІР‚в„ўР вЂ™Р’В§7ret Р В РІР‚в„ўР вЂ™Р’В§f{} Р В РІР‚в„ўР вЂ™Р’В§7drop Р В РІР‚в„ўР вЂ™Р’В§f{}",
            s.addr, s.mtu, s.srtt_ms, s.rto_ms, s.recovery, s.queued_frames, s.ordered_queue, s.splits, s.retransmits, s.dropped_frames
        ));
    }
    origin.reply(server, lines.join("\n"));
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
        format!("Р В РІР‚в„ўР вЂ™Р’В§6=== Server Status ==="),
        format!("Р В РІР‚в„ўР вЂ™Р’В§7Version: Р В РІР‚в„ўР вЂ™Р’В§f{} Р В РІР‚в„ўР вЂ™Р’В§7(MCPE {} / proto {})", server.config.name, protocol::ids::MINECRAFT_VERSION_NETWORK, protocol::ids::CURRENT_PROTOCOL),
        format!("Р В РІР‚в„ўР вЂ™Р’В§7Uptime: Р В РІР‚в„ўР вЂ™Р’В§f{:02}:{:02}:{:02} Р В РІР‚в„ўР вЂ™Р’В§7Tick: Р В РІР‚в„ўР вЂ™Р’В§f{} Р В РІР‚в„ўР вЂ™Р’В§7TPS: Р В РІР‚в„ўР вЂ™Р’В§f{:.2} Р В РІР‚в„ўР вЂ™Р’В§7MSPT: Р В РІР‚в„ўР вЂ™Р’В§f{:.2}ms", h, m, s, server.tick, tps, mspt),
        format!("Р В РІР‚в„ўР вЂ™Р’В§7Players: Р В РІР‚в„ўР вЂ™Р’В§f{}/{} Р В РІР‚в„ўР вЂ™Р’В§7(connected: {})", online, server.config.max_players, total),
        format!("Р В РІР‚в„ўР вЂ™Р’В§7Outbox: Р В РІР‚в„ўР вЂ™Р’В§f{} pkts Р В РІР‚в„ўР вЂ™Р’В§7/ Р В РІР‚в„ўР вЂ™Р’В§f{:.1} KiB Р В РІР‚в„ўР вЂ™Р’В§7Dropped: Р В РІР‚в„ўР вЂ™Р’В§f{} Р В РІР‚в„ўР вЂ™Р’В§7Pressure max: Р В РІР‚в„ўР вЂ™Р’В§f{} Р В РІР‚в„ўР вЂ™Р’В§7Chunk queue: Р В РІР‚в„ўР вЂ™Р’В§f{}", outbox, outbox_bytes as f64 / 1024.0, server.outbox_dropped, outbox_pressure_max, chunks_queued),
        format!("Р В РІР‚в„ўР вЂ™Р’В§7Net: Р В РІР‚в„ўР вЂ™Р’В§f{}Р В РІР‚в„ўР вЂ™Р’В§7 sess, in Р В РІР‚в„ўР вЂ™Р’В§f{}Р В РІР‚в„ўР вЂ™Р’В§7/Р В РІР‚в„ўР вЂ™Р’В§f{}BР В РІР‚в„ўР вЂ™Р’В§7, out Р В РІР‚в„ўР вЂ™Р’В§f{}Р В РІР‚в„ўР вЂ™Р’В§7/Р В РІР‚в„ўР вЂ™Р’В§f{}BР В РІР‚в„ўР вЂ™Р’В§7, retrans Р В РІР‚в„ўР вЂ™Р’В§f{}Р В РІР‚в„ўР вЂ™Р’В§7, drop Р В РІР‚в„ўР вЂ™Р’В§f{}Р В РІР‚в„ўР вЂ™Р’В§7, bad Р В РІР‚в„ўР вЂ™Р’В§f{}",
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
            origin.reply(server, "Р В РІР‚в„ўР вЂ™Р’В§aProfiler enabled.");
        }
        "off" | "disable" => {
            crate::profiler::set_enabled(false);
            origin.reply(server, "Р В РІР‚в„ўР вЂ™Р’В§eProfiler disabled.");
        }
        "reset" | "clear" => {
            crate::profiler::reset();
            origin.reply(server, "Р В РІР‚в„ўР вЂ™Р’В§eProfiler stats reset.");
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
                    "Р В РІР‚в„ўР вЂ™Р’В§7Profiler: no data (is it enabled? use /profiler on)",
                );
                return false;
            }

            let mut lines = Vec::new();
            lines.push(format!(
                "Р В РІР‚в„ўР вЂ™Р’В§6=== Profiler {} ===",
                if reset { "report" } else { "snapshot" }
            ));
            for r in rows.iter().take(20) {
                lines.push(format!(
                    "Р В РІР‚в„ўР вЂ™Р’В§7{} Р В РІР‚в„ўР вЂ™Р’В§fcount={} Р В РІР‚в„ўР вЂ™Р’В§7total=Р В РІР‚в„ўР вЂ™Р’В§f{:.2}ms Р В РІР‚в„ўР вЂ™Р’В§7avg=Р В РІР‚в„ўР вЂ™Р’В§f{:.3}ms Р В РІР‚в„ўР вЂ™Р’В§7p50=Р В РІР‚в„ўР вЂ™Р’В§f{:.3}ms Р В РІР‚в„ўР вЂ™Р’В§7p95=Р В РІР‚в„ўР вЂ™Р’В§f{:.3}ms Р В РІР‚в„ўР вЂ™Р’В§7p99=Р В РІР‚в„ўР вЂ™Р’В§f{:.3}ms Р В РІР‚в„ўР вЂ™Р’В§7max=Р В РІР‚в„ўР вЂ™Р’В§f{:.3}ms",
                    r.name, r.count, r.total_ms, r.avg_ms, r.p50_ms, r.p95_ms, r.p99_ms, r.max_ms
                ));
            }
            if !counters.is_empty() {
                lines.push("Р В РІР‚в„ўР вЂ™Р’В§6-- counters --".to_string());
                for (name, total) in counters.iter().take(15) {
                    lines.push(format!(
                        "Р В РІР‚в„ўР вЂ™Р’В§7{name} Р В РІР‚в„ўР вЂ™Р’В§f{total}"
                    ));
                }
            }
            if !gauges.is_empty() {
                lines.push("Р В РІР‚в„ўР вЂ™Р’В§6-- gauges --".to_string());
                for (name, value) in gauges.iter().take(15) {
                    lines.push(format!(
                        "Р В РІР‚в„ўР вЂ™Р’В§7{name} Р В РІР‚в„ўР вЂ™Р’В§f{value:.3}"
                    ));
                }
            }
            lines.extend(system_lines(&sys));
            lines.push("Р В РІР‚в„ўР вЂ™Р’В§7File: logs/profiler-full.txt".to_string());
            origin.reply(server, lines.join("\n"));
        }
        _ => {
            origin.reply(
                server,
                "Р В РІР‚в„ўР вЂ™Р’В§eUsage: /profiler <on|off|report|snapshot|system|reset>",
            );
        }
    }
    let _ = server;
    false
}

pub(in crate::server::command) fn cmd_stop(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    if matches!(origin, CommandOrigin::Player(_)) {
        origin.reply(server, "Р В РІР‚в„ўР вЂ™Р’В§cStopping server...");
    }
    true
}
