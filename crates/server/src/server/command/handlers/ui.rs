//! Title, sound, camera and transfer commands.

use super::common::*;
use crate::server::command::handlers::resolve_targets;
use crate::server::command::CommandOrigin;
use crate::server::Server;
use protocol::packets;

pub(in crate::server::command) fn cmd_title(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage = "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/title <player> <clear|reset|title|subtitle|actionbar|times> [text]";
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
                    "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/title <player> times <fadeIn> <stay> <fadeOut>",
                );
                return false;
            }
        }
    } else {
        None
    };

    let targets = resolve_targets(server, origin, args[0]);
    if targets.is_empty() {
        origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cPlayer not found: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", args[0]));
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
        origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cPlayer not found: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", args[0]));
    } else {
        origin.reply(
            server,
            format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aUpdated title for Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", names.join("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7, Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f")),
        );
    }
    false
}

pub(in crate::server::command) fn cmd_playsound(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage = "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/playsound <sound> [player] [volume] [pitch]";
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
                        origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cPlayer not found: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{candidate}"));
                        return false;
                    }
                }
            } else {
                origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cPlayer not found: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{candidate}"));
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
        origin.reply(
            server,
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cNo spawned players matched.",
        );
    } else {
        origin.reply(
            server,
            format!(
                "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aPlayed Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§afor Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}",
                sound,
                names.join("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7, Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f")
            ),
        );
    }
    false
}

pub(in crate::server::command) fn cmd_stopsound(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage = "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/stopsound [player] [sound]";
    let (targets, sound_index) = match args.first().copied() {
        Some(candidate) => {
            let resolved = resolve_targets(server, origin, candidate);
            if !resolved.is_empty() {
                (resolved, 1)
            } else if let Some(addr) = origin.player_addr() {
                (vec![addr], 0)
            } else {
                origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cPlayer not found: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{candidate}"));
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
        origin.reply(
            server,
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cNo spawned players matched.",
        );
    } else {
        let what = sound
            .map(|s| format!("sound Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{s}Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§a"))
            .unwrap_or_else(|| "all sounds".to_string());
        origin.reply(
            server,
            format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aStopped {what} for Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", names.join("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7, Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f")),
        );
    }
    false
}

pub(in crate::server::command) fn cmd_transfer(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let usage =
        "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/transfer <player> <address> [port] Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7or Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/transfer <address> [port]";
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
            origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cPlayer not found: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{first}"));
            return false;
        }
    };
    let address = args[address_index].trim();
    if address.is_empty() || address.len() > 255 {
        origin.reply(
            server,
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cInvalid transfer address.",
        );
        return false;
    }
    let port = match args.get(address_index + 1).copied() {
        None => 19132,
        Some(raw) => {
            match raw.parse::<u16>() {
                Ok(port) if port > 0 => port,
                _ => {
                    origin.reply(server, "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cInvalid transfer port (1-65535).");
                    return false;
                }
            }
        }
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
        origin.reply(
            server,
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cNo players matched.",
        );
        return false;
    }
    origin.reply(
        server,
        format!(
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aTransferring Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§ato Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}:{}",
            names.join("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7, Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f"),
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
    let usage = "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/credits <player> [start|end]";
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
        origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cPlayer not found: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{target}"));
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
        origin.reply(
            server,
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cNo spawned players matched.",
        );
    } else {
        origin.reply(
            server,
            format!(
                "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§a{} credits for Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}",
                if status == 0 { "Started" } else { "Ended" },
                names.join("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7, Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f")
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
    let usage = "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/camera <player> <targetPlayer|self>";
    if args.len() < 2 {
        origin.reply(server, usage);
        return false;
    }
    let viewers = resolve_targets(server, origin, args[0]);
    if viewers.is_empty() {
        origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cPlayer not found: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", args[0]));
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
        origin.reply(
            server,
            format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cCamera target not found: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", args[1]),
        );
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
        origin.reply(
            server,
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cNo spawned players matched.",
        );
    } else {
        origin.reply(
            server,
            format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aCamera updated for Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", names.join("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7, Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f")),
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
