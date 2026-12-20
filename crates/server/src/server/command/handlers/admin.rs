//! Administrative command handlers and target resolution.

use crate::server::command::{command_defs_for_with_plugins, CommandOrigin};
use crate::server::Server;
use protocol::packets;
use std::net::SocketAddr;

pub(in crate::server::command) fn cmd_op(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let target = args.first().copied().unwrap_or("");
    if target.is_empty() {
        origin.reply_t(server, "admin.usage_op_player");
        return false;
    }
    let targets = resolve_targets(server, origin, target);
    if targets.is_empty() {
        server.admin.add_op(target);
        {
            let message = server.tf("admin.made_operator_offline", &[&target]);
            origin.reply(server, message)
        };
        return false;
    }
    let mut names = Vec::new();
    let plugin_specs = server.plugins.command_specs();
    for target_addr in targets {
        let (target_name, pkts) = {
            let Some(player) = server.players.get_mut(&target_addr) else {
                continue;
            };
            player.set_op(true);
            let cmds = command_defs_for_with_plugins(player, &plugin_specs);
            (
                player.name.clone(),
                vec![
                    player.adventure_settings_packet(),
                    packets::set_commands_enabled(true),
                    packets::available_commands(&cmds),
                ],
            )
        };
        server.admin.add_op(&target_name);
        server.send_mcpe(target_addr, &pkts);
        let message = server.t("admin.you_are_now_operator");
        server.send_mcpe_one(target_addr, packets::text_system(&message));
        names.push(target_name);
    }
    if !names.is_empty() {
        {
            let message = server.tf("admin.made_operator", &[&names.join("§7, §f")]);
            origin.reply(server, message)
        };
    }
    false
}
pub(in crate::server::command) fn cmd_deop(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let target = args.first().copied().unwrap_or("");
    if target.is_empty() {
        origin.reply_t(server, "admin.usage_deop_player");
        return false;
    }
    let targets = resolve_targets(server, origin, target);
    if targets.is_empty() {
        if server.admin.remove_op(target) {
            {
                let message = server.tf("admin.revoked_operator_from_offline", &[&target]);
                origin.reply(server, message)
            };
        } else {
            {
                let message = server.tf("admin.player_not_found_or_not", &[&target]);
                origin.reply(server, message)
            };
        }
        return false;
    }
    let mut names = Vec::new();
    let plugin_specs = server.plugins.command_specs();
    for target_addr in targets {
        let (target_name, pkts) = {
            let Some(player) = server.players.get_mut(&target_addr) else {
                continue;
            };
            player.set_op(false);
            let cmds = command_defs_for_with_plugins(player, &plugin_specs);
            (
                player.name.clone(),
                vec![
                    player.adventure_settings_packet(),
                    packets::set_commands_enabled(true),
                    packets::available_commands(&cmds),
                ],
            )
        };
        server.admin.remove_op(&target_name);
        server.send_mcpe(target_addr, &pkts);
        let message = server.t("admin.you_are_no_longer_operator");
        server.send_mcpe_one(target_addr, packets::text_system(&message));
        names.push(target_name);
    }
    if !names.is_empty() {
        {
            let message = server.tf("admin.revoked_operator_from", &[&names.join("§7, §f")]);
            origin.reply(server, message)
        };
    }
    false
}
pub(in crate::server::command) fn cmd_ban(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let target = args.first().copied().unwrap_or("").trim();
    if target.is_empty() {
        origin.reply_t(server, "admin.usage_ban_player_reason");
        return false;
    }
    let reason = if args.len() > 1 {
        args[1..].join(" ")
    } else {
        "Banned by operator".to_string()
    };
    let targets = resolve_targets(server, origin, target);
    let mut banned_names = Vec::new();
    if targets.is_empty() {
        server.admin.ban_name(target, &reason);
        banned_names.push(target.to_string());
    } else {
        for addr in targets {
            let name = server
                .players
                .get(&addr)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| target.to_string());
            server.admin.ban_name(&name, &reason);
            server.send_mcpe_one(addr, packets::disconnect(&format!("Banned: {reason}")));
            server.flush_outboxes();
            server.rak.disconnect(&addr);
            server.on_disconnect(addr, &format!("banned: {reason}"));
            banned_names.push(name);
        }
    }
    {
        let message = server.tf("admin.banned", &[&banned_names.join("§7, §f"), &reason]);
        origin.reply(server, message)
    };
    false
}
pub(in crate::server::command) fn cmd_pardon(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let target = args.first().copied().unwrap_or("").trim();
    if target.is_empty() {
        origin.reply_t(server, "admin.usage_pardon_player");
        return false;
    }
    if server.admin.unban_name(target) {
        {
            let message = server.tf("admin.unbanned", &[&target]);
            origin.reply(server, message)
        };
    } else {
        {
            let message = server.tf("admin.player_not_banned", &[&target]);
            origin.reply(server, message)
        };
    }
    false
}
pub(in crate::server::command) fn cmd_ban_ip(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let target = args.first().copied().unwrap_or("").trim();
    if target.is_empty() {
        origin.reply_t(server, "admin.usage_ban_ip_ip_player");
        return false;
    }
    let reason = if args.len() > 1 {
        args[1..].join(" ")
    } else {
        "Banned by operator".to_string()
    };

    let mut ips: Vec<String> = Vec::new();
    if target.parse::<std::net::IpAddr>().is_ok() {
        ips.push(target.to_string());
    } else {
        let targets = resolve_targets(server, origin, target);
        if targets.is_empty() {
            {
                let message = server.tf("admin.player_ip_not_found", &[&target]);
                origin.reply(server, message)
            };
            return false;
        }
        for addr in targets {
            ips.push(addr.ip().to_string());
        }
    }

    let mut banned = Vec::new();
    for ip in ips {
        server.admin.ban_ip(&ip, &reason);
        banned.push(ip.clone());
        // kick online players with this IP
        let addrs: Vec<SocketAddr> = server
            .players
            .iter()
            .filter(|(a, _)| a.ip().to_string() == ip)
            .map(|(a, _)| *a)
            .collect();
        for addr in addrs {
            server.send_mcpe_one(addr, packets::disconnect(&format!("IP banned: {reason}")));
            server.flush_outboxes();
            server.rak.disconnect(&addr);
            server.on_disconnect(addr, &format!("ip banned: {reason}"));
        }
    }
    {
        let message = server.tf("admin.banned_ip", &[&banned.join("§7, §f"), &reason]);
        origin.reply(server, message)
    };
    false
}
pub(in crate::server::command) fn cmd_pardon_ip(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let target = args.first().copied().unwrap_or("").trim();
    if target.is_empty() {
        origin.reply_t(server, "admin.usage_pardon_ip_ip");
        return false;
    }
    if server.admin.unban_ip(target) {
        {
            let message = server.tf("admin.unbanned_ip", &[&target]);
            origin.reply(server, message)
        };
    } else {
        {
            let message = server.tf("admin.ip_not_banned", &[&target]);
            origin.reply(server, message)
        };
    }
    false
}
pub(in crate::server::command) fn cmd_banlist(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let kind = args
        .first()
        .copied()
        .unwrap_or("players")
        .to_ascii_lowercase();
    match kind.as_str() {
        "ips" | "ip" => {
            let ips = server.admin.banned_ips();
            if ips.is_empty() {
                origin.reply_t(server, "admin.no_banned_ips");
            } else {
                let list = ips
                    .into_iter()
                    .map(|(ip, r)| format!("§f{ip} §7({r})"))
                    .collect::<Vec<_>>()
                    .join("§7, ");
                {
                    let message = server.tf("admin.banned_ips", &[&list]);
                    origin.reply(server, message)
                };
            }
        }
        _ => {
            let names = server.admin.banned_names();
            if names.is_empty() {
                origin.reply_t(server, "admin.no_banned_players");
            } else {
                let list = names
                    .into_iter()
                    .map(|(n, r)| format!("§f{n} §7({r})"))
                    .collect::<Vec<_>>()
                    .join("§7, ");
                {
                    let message = server.tf("admin.banned_players", &[&list]);
                    origin.reply(server, message)
                };
            }
        }
    }
    false
}
pub(in crate::server::command) fn cmd_whitelist(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let action = args.first().copied().unwrap_or("").to_ascii_lowercase();
    match action.as_str() {
        "on" | "enable" | "true" => {
            server.config.whitelist = true;
            server.admin.set_whitelist_enabled(true);
            origin.reply_t(server, "admin.whitelist_enabled");
        }
        "off" | "disable" | "false" => {
            server.config.whitelist = false;
            server.admin.set_whitelist_enabled(false);
            origin.reply_t(server, "admin.whitelist_disabled");
        }
        "add" => {
            let name = args.get(1).copied().unwrap_or("").trim();
            if name.is_empty() {
                origin.reply_t(server, "admin.usage_whitelist_add_player");
                return false;
            }
            if server.admin.add_whitelist(name) {
                {
                    let message = server.tf("admin.added_to_whitelist", &[&name]);
                    origin.reply(server, message)
                };
            } else {
                {
                    let message = server.tf("admin.is_already_whitelisted", &[&name]);
                    origin.reply(server, message)
                };
            }
        }
        "remove" | "del" | "delete" => {
            let name = args.get(1).copied().unwrap_or("").trim();
            if name.is_empty() {
                origin.reply_t(server, "admin.usage_whitelist_remove_player");
                return false;
            }
            if server.admin.remove_whitelist(name) {
                {
                    let message = server.tf("admin.removed_from_whitelist", &[&name]);
                    origin.reply(server, message)
                };
            } else {
                {
                    let message = server.tf("admin.is_not_whitelisted", &[&name]);
                    origin.reply(server, message)
                };
            }
        }
        "list" => {
            let list = server.admin.whitelist();
            if list.is_empty() {
                origin.reply_t(server, "admin.whitelist_is_empty");
            } else {
                {
                    let message = server.tf("admin.whitelisted_players", &[&list.join("§7, §f")]);
                    origin.reply(server, message)
                };
            }
        }
        "status" | "" => {
            let on = server.config.whitelist || server.admin.whitelist_enabled();
            let list = server.admin.whitelist();
            {
                let message = server.tf(
                    "admin.whitelist_players",
                    &[&if on { "on" } else { "off" }, &list.len()],
                );
                origin.reply(server, message)
            };
        }
        _ => {
            origin.reply_t(server, "admin.usage_whitelist_on_off_add");
        }
    }
    false
}
pub(in crate::server::command) fn cmd_perm(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let target = args.first().copied().unwrap_or("").trim();
    let action = args.get(1).copied().unwrap_or("list").to_ascii_lowercase();
    if target.is_empty() {
        origin.reply_t(server, "admin.usage_perm_player_add_remove");
        return false;
    }
    let targets = resolve_targets(server, origin, target);
    if targets.is_empty() {
        {
            let message = server.tf("admin.player_not_found", &[&target]);
            origin.reply(server, message)
        };
        return false;
    }
    let plugin_specs = server.plugins.command_specs();
    match action.as_str() {
        "list" => {
            for addr in targets {
                if let Some(p) = server.players.get(&addr) {
                    let mut perms: Vec<String> = p.permissions.iter().cloned().collect();
                    perms.sort();
                    {
                        let message = server.tf(
                            "admin.permissions_for",
                            &[
                                &p.name,
                                &if perms.is_empty() {
                                    "§7none".to_string()
                                } else {
                                    perms.join("§7, §f")
                                },
                            ],
                        );
                        origin.reply(server, message)
                    };
                }
            }
        }
        "add" | "grant" => {
            let perm = args.get(2).copied().unwrap_or("").trim();
            if perm.is_empty() {
                origin.reply_t(server, "admin.usage_perm_player_add_permission");
                return false;
            }
            for addr in targets {
                let (name, pkts) = {
                    let Some(p) = server.players.get_mut(&addr) else {
                        continue;
                    };
                    p.permissions.insert(perm.to_string());
                    let cmds = command_defs_for_with_plugins(p, &plugin_specs);
                    (p.name.clone(), vec![packets::available_commands(&cmds)])
                };
                server.send_mcpe(addr, &pkts);
                {
                    let message = server.tf("admin.added_permission_to", &[&perm, &name]);
                    origin.reply(server, message)
                };
            }
        }
        "remove" | "revoke" | "del" => {
            let perm = args.get(2).copied().unwrap_or("").trim();
            if perm.is_empty() {
                origin.reply_t(server, "admin.usage_perm_player_remove_permission");
                return false;
            }
            for addr in targets {
                let (name, had, pkts) = {
                    let Some(p) = server.players.get_mut(&addr) else {
                        continue;
                    };
                    let had = p.permissions.remove(perm);
                    let cmds = command_defs_for_with_plugins(p, &plugin_specs);
                    (
                        p.name.clone(),
                        had,
                        vec![packets::available_commands(&cmds)],
                    )
                };
                server.send_mcpe(addr, &pkts);
                if had {
                    {
                        let message = server.tf("admin.removed_permission_from", &[&perm, &name]);
                        origin.reply(server, message)
                    };
                } else {
                    {
                        let message = server.tf("admin.does_not_have", &[&name, &perm]);
                        origin.reply(server, message)
                    };
                }
            }
        }
        _ => {
            origin.reply_t(server, "admin.usage_perm_player_add_remove");
        }
    }
    false
}

// ---- helpers ----
pub(in crate::server::command) fn resolve_targets(
    server: &Server,
    origin: &CommandOrigin<'_>,
    target: &str,
) -> Vec<SocketAddr> {
    let t = target.trim();
    let lower = t.to_ascii_lowercase();
    match lower.as_str() {
        "@a" | "allplayers" | "all_players" => server
            .players
            .iter()
            .filter(|(_, p)| p.completed_login)
            .map(|(a, _)| *a)
            .collect(),
        "@s" | "self" => origin.player_addr().into_iter().collect(),
        "@p" | "nearestplayer" | "nearest_player" => {
            if let Some(sender) = origin.player_addr().and_then(|a| server.players.get(&a)) {
                let (sx, sy, sz) = (sender.x, sender.y, sender.z);
                server
                    .players
                    .iter()
                    .filter(|(_, p)| p.completed_login)
                    .min_by(|a, b| {
                        let da = (a.1.x - sx) * (a.1.x - sx)
                            + (a.1.y - sy) * (a.1.y - sy)
                            + (a.1.z - sz) * (a.1.z - sz);
                        let db = (b.1.x - sx) * (b.1.x - sx)
                            + (b.1.y - sy) * (b.1.y - sy)
                            + (b.1.z - sz) * (b.1.z - sz);
                        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|(a, _)| *a)
                    .into_iter()
                    .collect()
            } else {
                server
                    .players
                    .iter()
                    .filter(|(_, p)| p.completed_login)
                    .map(|(a, _)| *a)
                    .next()
                    .into_iter()
                    .collect()
            }
        }
        "@r" | "randomplayer" | "random_player" => {
            let addrs: Vec<SocketAddr> = server
                .players
                .iter()
                .filter(|(_, p)| p.completed_login)
                .map(|(a, _)| *a)
                .collect();
            if addrs.is_empty() {
                vec![]
            } else {
                let idx = rand::random::<usize>() % addrs.len();
                vec![addrs[idx]]
            }
        }
        _ => find_player_addr_by_name(server, t).into_iter().collect(),
    }
}
pub(in crate::server::command) fn find_player_addr_by_name(
    server: &Server,
    name: &str,
) -> Option<SocketAddr> {
    let needle = name.to_ascii_lowercase();
    server
        .players
        .iter()
        .find(|(_, p)| p.name.to_ascii_lowercase() == needle)
        .map(|(a, _)| *a)
}
