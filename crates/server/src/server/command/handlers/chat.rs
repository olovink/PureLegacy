//! Chat and messaging commands.

use crate::server::command::CommandOrigin;
use crate::server::Server;
use protocol::packets;

pub(in crate::server::command) fn cmd_say(
    server: &mut Server,
    _origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let msg = args.join(" ");
    if !msg.is_empty() {
        let message = server.tf("chat.server_prefix", &[&msg]);
        server.broadcast(&[packets::text_system(&message)], None);
    }
    false
}

pub(in crate::server::command) fn cmd_me(
    server: &mut Server,
    origin: &mut CommandOrigin<'_>,
    args: &[&str],
) -> bool {
    let action = args.join(" ").trim().to_string();
    if action.is_empty() {
        origin.reply_t(server, "chat.usage_me_action");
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
        origin.reply_t(server, "chat.usage_msg_player_message");
        return false;
    }
    let target_name = args[0];
    let message = args[1..].join(" ");
    if message.trim().is_empty() {
        origin.reply_t(server, "chat.usage_msg_player_message");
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
        {
            let message = server.tf("chat.player_not_found", &[&target_name]);
            origin.reply(server, message)
        };
        return false;
    };

    let to_target = server.tf("chat.whisper_to_target", &[&sender_name, &message]);
    let to_sender = server.tf("chat.whisper_to_sender", &[&target_display, &message]);

    server.send_mcpe_one(target_addr, packets::text_system(&to_target));
    match origin {
        CommandOrigin::Player(addr) if *addr == target_addr => {}
        CommandOrigin::Player(addr) => {
            server.send_mcpe_one(*addr, packets::text_system(&to_sender))
        }
        CommandOrigin::Console(out) => {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("[You -> {}] {}", target_display, message));
        }
    }
    false
}
