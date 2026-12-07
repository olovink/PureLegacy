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
            origin.reply(
                server,
                format!(
                    "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§6Position: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{:.1} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7/ Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{:.1} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7/ Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{:.1}",
                    p.x, p.y, p.z
                ),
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
        origin.reply(
            server,
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aTeleported to spawn.",
        );
    }
    false
}

pub(in crate::server::command) fn cmd_time(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage =
        "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/time [set <time>|add <ticks>] Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7(day, noon, sunset, night, midnight, sunrise)";
    let action = args.first().copied().map(str::to_ascii_lowercase);
    match action.as_deref() {
        None | Some("query") => {
            origin.reply(
                server,
                format!(
                    "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§6Time: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7({} ticks) Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7Server tick: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}",
                    format_world_time(server.world_time),
                    server.world_time,
                    server.tick
                ),
            );
        }
        Some("set") | Some("add") => {
            if !has_permission(server, origin, "purelegacy.command.time.set") {
                origin.reply(server, "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cNo permission: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7purelegacy.command.time.set");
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
                    "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aTime {} to Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7({} ticks)",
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
    let usage = "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/difficulty <peaceful|easy|normal|hard>";
    let Some(raw) = args.first() else {
        origin.reply(
            server,
            format!(
                "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§6Difficulty: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7({})",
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
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aDifficulty set to Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7({})",
            difficulty_name(value),
            value
        ),
    );
    false
}

pub(in crate::server::command) fn cmd_particle(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage = "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/particle <name> <x> <y> <z> [dx] [dy] [dz] [count] [data]";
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
        origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUnknown particle: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{name}"));
        return false;
    };

    // `PocketMine ParticleCommand`: random signed offset inside Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В±xd/Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В±yd/Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В±zd.
    for _ in 0..count {
        let px = x + (rand::random::<f32>() * 2.0 - 1.0) * xd;
        let py = y + (rand::random::<f32>() * 2.0 - 1.0) * yd;
        let pz = z + (rand::random::<f32>() * 2.0 - 1.0) * zd;
        server.broadcast_particle(particle, px, py, pz);
    }

    origin.reply(
        server,
        format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aEmitted particle Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{name} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aР В Р’В Р Р†Р вЂљРЎС™Р В Р вЂ Р В РІР‚С™Р Р†Р вЂљРЎСљ{count}"),
    );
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
            format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aTeleported to Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{:.1} {:.1} {:.1}", x, y, z),
        );
    } else {
        origin.reply(server, "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/tp <x> <y> <z>");
    }
    false
}

pub(in crate::server::command) fn cmd_seed(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    _args: &[&str],
) -> bool {
    origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§6World seed: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", server.world_seed));
    false
}
