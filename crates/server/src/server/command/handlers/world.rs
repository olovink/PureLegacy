//! World, movement and block commands.

use super::common::*;
use crate::server::command::CommandOrigin;
use crate::server::Server;
use protocol::packets;

pub(in crate::server::command) fn cmd_pos(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    if let Some(addr) = origin.player_addr() {
        if let Some(p) = server.players.get(&addr) {
            {
                let message = server.tf(
                    "world.position",
                    &[
                        &format!("{:.1}", p.x),
                        &format!("{:.1}", p.y),
                        &format!("{:.1}", p.z),
                    ],
                );
                origin.reply(server, message)
            };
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
        origin.reply_t(server, "world.teleported_to_spawn");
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
            {
                let message = server.tf(
                    "world.time_ticks_server_tick",
                    &[
                        &format_world_time(server.world_time),
                        &server.world_time,
                        &server.tick,
                    ],
                );
                origin.reply(server, message)
            };
        }
        Some("set") | Some("add") => {
            if !has_permission(server, origin, "purelegacy.command.time.set") {
                origin.reply_t(server, "world.no_permission_purelegacy_command_time");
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
            {
                let message = server.tf(
                    "world.time_to_ticks",
                    &[
                        &if setting { "set" } else { "added" },
                        &format_world_time(time),
                        &time,
                    ],
                );
                origin.reply(server, message)
            };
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
        {
            let message = server.tf(
                "world.difficulty",
                &[&difficulty_name(server.difficulty), &server.difficulty],
            );
            origin.reply(server, message)
        };
        return false;
    };
    let Some(value) = parse_difficulty(raw) else {
        origin.reply(server, usage);
        return false;
    };
    server.difficulty = value;
    server.broadcast(&[packets::set_difficulty(value)], None);
    {
        let message = server.tf(
            "world.difficulty_set_to",
            &[&difficulty_name(value), &value],
        );
        origin.reply(server, message)
    };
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
        {
            let message = server.tf("world.unknown_particle", &[&name]);
            origin.reply(server, message)
        };
        return false;
    };

    // `PocketMine ParticleCommand`: random signed offset inside ±xd/±yd/±zd.
    for _ in 0..count {
        let px = x + (rand::random::<f32>() * 2.0 - 1.0) * xd;
        let py = y + (rand::random::<f32>() * 2.0 - 1.0) * yd;
        let pz = z + (rand::random::<f32>() * 2.0 - 1.0) * zd;
        server.broadcast_particle(particle, px, py, pz);
    }

    {
        let message = server.tf("world.emitted_particle", &[&name, &count]);
        origin.reply(server, message)
    };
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
        {
            let message = server.tf(
                "world.teleported_to",
                &[
                    &format!("{:.1}", x),
                    &format!("{:.1}", y),
                    &format!("{:.1}", z),
                ],
            );
            origin.reply(server, message)
        };
    } else {
        origin.reply_t(server, "world.usage_tp_x_y_z");
    }
    false
}

pub(in crate::server::command) fn cmd_seed(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    {
        let message = server.tf("world.world_seed", &[&server.world_seed]);
        origin.reply(server, message)
    };
    false
}
