use purelegacy_server::cli;
use purelegacy_server::logging;
use purelegacy_server::profiler;
use purelegacy_server::server;
use purelegacy_server::server::query::QueryHandler;
use purelegacy_server::server::rcon;
use purelegacy_server::server::Server;

use raknet::RakNet;
use rand::Rng;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::time::interval;
use tracing::{error, info, warn};

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    #[cfg(windows)]
    logging::enable_ansi();
    let config = cli::parse_args();
    if config.profile {
        profiler::set_enabled(true);
    }
    protocol::batch::set_compression_level(config.compression_level);

    // Create console editor+printer before logging init so tracing can own the printer.
    let console = server::console::create();
    let (console_editor, console_printer) = match console {
        Some((rl, p)) => (Some(rl), Some(p)),
        None => (None, None),
    };
    let mut logger = logging::init_logging(&config, console_printer);
    if logger.file_enabled() {
        tracing::info!("File logging enabled: {}", config.log_file_path);
    }

    let bind: SocketAddr = match format!("0.0.0.0:{}", config.port).parse() {
        Ok(addr) => addr,
        Err(e) => {
            error!("invalid bind address for port {}: {e}", config.port);
            logger.flush();
            logger.shutdown();
            std::process::exit(1);
        }
    };
    let socket = match UdpSocket::bind(bind).await {
        Ok(s) => Arc::new(s),
        Err(e) => {
            error!("bind {bind}: {e}");
            logger.flush();
            logger.shutdown();
            std::process::exit(1);
        }
    };
    let guid: i64 = rand::thread_rng().gen();
    let mut server = Server::new(config.clone(), RakNet::new(guid, String::new()));
    server.rak.set_motd(server.motd());
    let mut query = if config.query_enabled {
        Some(QueryHandler::new(server.query_info()))
    } else {
        None
    };
    let (rcon_tx, mut rcon_rx) = mpsc::channel::<rcon::RconRequest>(32);
    if config.rcon_enabled {
        if config.rcon_password.is_empty() {
            warn!("RCON enabled but password is empty; RCON not started");
        } else {
            match format!("0.0.0.0:{}", config.rcon_port).parse::<SocketAddr>() {
                Ok(rcon_bind) => {
                    let pw = config.rcon_password.clone();
                    let tx = rcon_tx.clone();
                    tokio::spawn(async move { rcon::run(rcon_bind, pw, tx).await });
                }
                Err(e) => {
                    warn!(
                        "invalid RCON bind address for port {}: {e}",
                        config.rcon_port
                    );
                }
            }
        }
    }
    drop(rcon_tx);
    let (console_tx, mut console_rx) = mpsc::channel::<String>(32);
    if let Some(rl) = console_editor {
        server::console::spawn_readloop(rl, console_tx);
    } else {
        info!("Interactive TTY unavailable; using line-based console input");
        server::console::spawn_stdin_readloop(console_tx);
    }
    // Preload the whole world before enabling the server (Bukkit-style):
    // wait for LevelDB scan + prepared chunks to be fully installed first.
    server.world.wait_for_load();
    server.tick();
    info!("PureLegacy listening on {bind} (protocol 113, MCPE 1.1.0.55)");
    let mut buf = vec![0u8; 2048];
    let mut ticker = interval(Duration::from_millis(50));
    loop {
        tokio::select! {
            recv = socket.recv_from(&mut buf) => {
                if let Ok((len, addr)) = recv {
                    if len >= 2 && buf[0] == 0xFE && buf[1] == 0xFD {
                        if let Some(q) = query.as_mut() {
                            if let Some(reply) = q.handle(&buf[..len], addr, server.query_info()) {
                                let _ = socket.send_to(&reply, addr).await;
                            }
                        }
                        continue;
                    }
                    server.handle_datagram(&buf[..len], addr);
                    for ev in server.rak_drain_events() { server.handle_rak_event(ev); }
                    for (to,data) in server.rak_flush_out() { let _ = socket.send_to(&data,to).await; }
                    if server.stop_requested() { break; }
                }
            }
            Some(line) = console_rx.recv() => {
                tracing::info!(target: "purelegacy::commands", command = %line, "Console command");
                let (resp, stop) = server::command::execute_console(&mut server, &line);
                logger.console_message(&resp);
                if stop { break; }
                for (to,data) in server.rak_flush_out() { let _ = socket.send_to(&data,to).await; }
            }
            Some(req) = rcon_rx.recv() => {
                tracing::info!(target: "purelegacy::commands", command = %req.command, "RCON command");
                let (resp, stop) = server::command::execute_console(&mut server, &req.command);
                let reply = if stop && resp.is_empty() { "Stopping server...".to_string() } else { logging::strip_ansi(&resp) };
                let _ = req.reply.send(reply);
                if stop { break; }
                for (to,data) in server.rak_flush_out() { let _ = socket.send_to(&data,to).await; }
            }
            _ = ticker.tick() => {
                server.rak_tick();
                for ev in server.rak_drain_events() { server.handle_rak_event(ev); }
                server.tick();
                for (to,data) in server.rak_flush_out() { let _ = socket.send_to(&data,to).await; }
                if server.stop_requested() { break; }
            }
            _ = tokio::signal::ctrl_c() => { break; }
        }
    }
    logger.console_message("Stopping server...");
    server.shutdown("Server closed");
    for (to, data) in server.rak_flush_out() {
        let _ = socket.send_to(&data, to).await;
    }
    logger.console_message("Server stopped.");
    logger.shutdown();
}
