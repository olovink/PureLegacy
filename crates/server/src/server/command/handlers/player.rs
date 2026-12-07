//! Player state, inventory and info commands.

use super::common::*;
use crate::server::command::handlers::resolve_targets;
use crate::server::command::CommandOrigin;
use crate::server::Server;
use protocol::packets;
use protocol::types::Item;
use std::net::SocketAddr;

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
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§6Players Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7({}/{})Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§8: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}",
            names.len(),
            server.config.max_players,
            if names.is_empty() {
                "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7none".to_string()
            } else {
                names.join("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7, Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f")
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
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§6{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7- MCPE Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7(protocol Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7)",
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
        origin.reply(server, "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/kick <player> [reason]");
        return false;
    }
    let reason = if args.len() > 1 {
        args[1..].join(" ")
    } else {
        "Kicked by server".to_string()
    };
    let targets = resolve_targets(server, origin, target);
    if targets.is_empty() {
        origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cPlayer not found: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", target));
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
        format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aKicked Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", kicked.join("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7, Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f"), reason),
    );
    false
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
            (
                None,
                "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cInventory full".to_string(),
            )
        }
    };
    if let Some(pkt) = content_pkt {
        server.send_mcpe_one(addr, pkt);
    }
    origin.reply(server, msg);
    false
}

pub(in crate::server::command) fn cmd_gamemode(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let Some(mode) = args.get(0).and_then(|s| parse_gamemode(s)) else {
        origin.reply(
            server,
            "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/gamemode <mode> [player] Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7(0/s, 1/c, 2/a, 3/sp)",
        );
        return false;
    };
    let targets: Vec<SocketAddr> = if let Some(name) = args.get(1) {
        let t = resolve_targets(server, origin, name);
        if t.is_empty() {
            origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cPlayer not found: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", name));
            return false;
        }
        t
    } else if let Some(addr) = origin.player_addr() {
        vec![addr]
    } else {
        origin.reply(server, "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f/gamemode <mode> <player>");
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
                "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§aSet gamemode of Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§ato Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{} Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7({})",
                names.join("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§7, Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f"),
                gamemode_name(mode),
                mode
            ),
        );
    }
    false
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
                "Р В Р’В Р РЋРІР‚вЂќР В Р Р‹Р Р†Р вЂљРІР‚СњР В Р’В Р Р†Р вЂљР’В¦6Plugins Р В Р’В Р РЋРІР‚вЂќР В Р Р‹Р Р†Р вЂљРІР‚СњР В Р’В Р Р†Р вЂљР’В¦7(0): Р В Р’В Р РЋРІР‚вЂќР В Р Р‹Р Р†Р вЂљРІР‚СњР В Р’В Р Р†Р вЂљР’В¦7none Р В Р’В Р РЋРІР‚вЂќР В Р Р‹Р Р†Р вЂљРІР‚СњР В Р’В Р Р†Р вЂљР’В¦8(dir: {})",
                server.plugins.plugins_dir().display()
            ),
        );
        return false;
    }

    let mut names = Vec::with_capacity(plugins.len());
    for p in plugins {
        let status = if p.enabled() {
            "Р В Р’В Р РЋРІР‚вЂќР В Р Р‹Р Р†Р вЂљРІР‚СњР В Р’В Р Р†Р вЂљР’В¦a"
        } else {
            "Р В Р’В Р РЋРІР‚вЂќР В Р Р‹Р Р†Р вЂљРІР‚СњР В Р’В Р Р†Р вЂљР’В¦c"
        };
        names.push(format!(
            "{}{} Р В Р’В Р РЋРІР‚вЂќР В Р Р‹Р Р†Р вЂљРІР‚СњР В Р’В Р Р†Р вЂљР’В¦7{}",
            status,
            p.name(),
            p.version()
        ));
    }
    origin.reply(
        server,
        format!(
            "Р В Р’В Р РЋРІР‚вЂќР В Р Р‹Р Р†Р вЂљРІР‚СњР В Р’В Р Р†Р вЂљР’В¦6Plugins Р В Р’В Р РЋРІР‚вЂќР В Р Р‹Р Р†Р вЂљРІР‚СњР В Р’В Р Р†Р вЂљР’В¦7({}): Р В Р’В Р РЋРІР‚вЂќР В Р Р‹Р Р†Р вЂљРІР‚СњР В Р’В Р Р†Р вЂљР’В¦f{}",
            plugins.len(),
            names.join("Р В Р’В Р РЋРІР‚вЂќР В Р Р‹Р Р†Р вЂљРІР‚СњР В Р’В Р Р†Р вЂљР’В¦7, Р В Р’В Р РЋРІР‚вЂќР В Р Р‹Р Р†Р вЂљРІР‚СњР В Р’В Р Р†Р вЂљР’В¦f")
        ),
    );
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
            origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cPlayer not found: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", name));
            return false;
        };
        // Only allow killing others if console/op context already passed permission check.
        // Permission is checked at dispatch; this is just the target resolution.
        if let CommandOrigin::Player(sender) = origin {
            if *sender != addr
                && !server
                    .players
                    .get(sender)
                    .is_some_and(|p| p.is_op || p.has_permission("purelegacy.command.kill.others"))
            {
                origin.reply(
                    server,
                    "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cYou can only kill yourself.",
                );
                return false;
            }
        }
        origin.reply(server, format!("Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§eKilled Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§f{}", display));
        addr
    } else {
        match origin {
            CommandOrigin::Player(addr) => *addr,
            CommandOrigin::Console(_) => {
                origin.reply(server, "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cUsage: Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§e/kill <player>");
                return false;
            }
        }
    };

    if !server.damage_player(target_addr, 1_000_000) {
        // If already dead or not damageable, still give feedback.
        let msg = "Р В Р’В Р Р†Р вЂљРІвЂћСћР В РІР‚в„ўР вЂ™Р’В§cTarget cannot be killed right now.";
        origin.reply(server, msg);
    }
    false
}
