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
    origin.reply(server, usage(server));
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
    let mut lines = vec![server.tf(
        "status.net",
        &[
            &g.sessions,
            &g.packets_in,
            &g.bytes_in,
            &g.packets_out,
            &g.bytes_out,
            &retrans,
            &g.dropped_frames,
            &g.malformed_packets,
        ],
    )];
    for s in &sessions {
        lines.push(server.tf(
            "status.net_session",
            &[
                &s.addr,
                &s.mtu,
                &format!("{:.1}", s.srtt_ms),
                &s.rto_ms,
                &s.recovery,
                &s.queued_frames,
                &s.ordered_queue,
                &s.splits,
                &s.retransmits,
                &s.dropped_frames,
            ],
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
        server.t("status.header"),
        server.tf(
            "status.version",
            &[
                &server.config.name,
                &protocol::ids::MINECRAFT_VERSION_NETWORK,
                &protocol::ids::CURRENT_PROTOCOL,
            ],
        ),
        server.tf(
            "status.uptime",
            &[
                &format!("{h:02}:{m:02}:{s:02}"),
                &server.tick,
                &format!("{tps:.2}"),
                &format!("{mspt:.2}"),
            ],
        ),
        server.tf(
            "status.players",
            &[&online, &server.config.max_players, &total],
        ),
        server.tf(
            "status.outbox",
            &[
                &outbox,
                &format!("{:.1}", outbox_bytes as f64 / 1024.0),
                &server.outbox_dropped,
                &outbox_pressure_max,
                &chunks_queued,
            ],
        ),
        server.tf(
            "status.net_line",
            &[
                &g.sessions,
                &g.packets_in,
                &g.bytes_in,
                &g.packets_out,
                &g.bytes_out,
                &retrans,
                &g.dropped_frames,
                &g.malformed_packets,
            ],
        ),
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
            origin.reply_t(server, "status.profiler_enabled");
        }
        "off" | "disable" => {
            crate::profiler::set_enabled(false);
            origin.reply_t(server, "status.profiler_disabled");
        }
        "reset" | "clear" => {
            crate::profiler::reset();
            origin.reply_t(server, "status.profiler_stats_reset");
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
                origin.reply_t(server, "status.profiler_no_data_is_it");
                return false;
            }

            let mut lines = Vec::new();
            lines.push(server.tf(
                if reset {
                    "profiler.header_report"
                } else {
                    "profiler.header_snapshot"
                },
                &[],
            ));
            for r in rows.iter().take(20) {
                lines.push(server.tf(
                    "profiler.row",
                    &[
                        &r.name,
                        &r.count,
                        &format!("{:.2}", r.total_ms),
                        &format!("{:.3}", r.avg_ms),
                        &format!("{:.3}", r.p50_ms),
                        &format!("{:.3}", r.p95_ms),
                        &format!("{:.3}", r.p99_ms),
                        &format!("{:.3}", r.max_ms),
                    ],
                ));
            }
            if !counters.is_empty() {
                lines.push(server.t("profiler.counters"));
                for (name, total) in counters.iter().take(15) {
                    lines.push(format!("§7{name} §f{total}"));
                }
            }
            if !gauges.is_empty() {
                lines.push(server.t("profiler.gauges"));
                for (name, value) in gauges.iter().take(15) {
                    lines.push(format!("§7{name} §f{value:.3}"));
                }
            }
            lines.extend(system_lines(&sys));
            lines.push(server.t("profiler.file"));
            origin.reply(server, lines.join("\n"));
        }
        _ => {
            origin.reply_t(server, "status.usage_profiler_on_off_report");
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
        origin.reply_t(server, "status.stopping_server");
    }
    true
}
