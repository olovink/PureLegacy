//! Source RCON (TCP) server.

use std::net::SocketAddr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tracing::{info, warn};

pub struct RconRequest {
    pub command: String,
    pub reply: oneshot::Sender<String>,
}

pub async fn run(bind: SocketAddr, password: String, tx: mpsc::Sender<RconRequest>) {
    let listener = match TcpListener::bind(bind).await {
        Ok(l) => l,
        Err(e) => {
            warn!("RCON bind {bind} failed: {e}");
            return;
        }
    };
    info!("RCON listening on {bind}");
    loop {
        let (stream, addr) = match listener.accept().await {
            Ok(v) => v,
            Err(e) => {
                warn!("RCON accept error: {e}");
                continue;
            }
        };
        let pw = password.clone();
        let tx = tx.clone();
        tokio::spawn(async move {
            if let Err(e) = handle_client(stream, addr, pw, tx).await {
                warn!(%addr, "RCON client error: {e}");
            }
        });
    }
}

async fn handle_client(
    mut stream: TcpStream,
    addr: SocketAddr,
    password: String,
    tx: mpsc::Sender<RconRequest>,
) -> Result<(), String> {
    let mut authed = false;
    loop {
        let Some((size, req_id, ptype, payload)) = read_packet(&mut stream).await? else {
            return Ok(());
        };
        let _ = size;
        match ptype {
            3 => {
                if payload == password {
                    authed = true;
                    info!(%addr, "RCON authenticated");
                    // auth response: type 2, empty payload; also send type 2 with request id? Source RCON spec: send empty response type 2, then auth response type 2 with same id
                    write_packet(&mut stream, req_id, 2, "").await?;
                } else {
                    write_packet(&mut stream, -1, 2, "").await?;
                    return Err("bad rcon password".into());
                }
            }
            2 => {
                if !authed {
                    write_packet(&mut stream, -1, 2, "").await?;
                    return Err("not authenticated".into());
                }
                let cmd = payload.trim().to_string();
                let response = if cmd.is_empty() {
                    String::new()
                } else {
                    let (rtx, rrx) = oneshot::channel();
                    if tx
                        .send(RconRequest {
                            command: cmd,
                            reply: rtx,
                        })
                        .await
                        .is_err()
                    {
                        return Err("server channel closed".into());
                    }
                    rrx.await.unwrap_or_else(|_| "command failed".to_string())
                };
                write_packet(&mut stream, req_id, 0, &response).await?;
            }
            _ => {
                // ignore unknown
            }
        }
    }
}

async fn read_packet(stream: &mut TcpStream) -> Result<Option<(i32, i32, i32, String)>, String> {
    let mut len_buf = [0u8; 4];
    match stream.read_exact(&mut len_buf).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.to_string()),
    }
    let size = i32::from_le_bytes(len_buf);
    if !(4..=4096).contains(&size) {
        return Err("invalid rcon packet size".into());
    }
    let mut buf = vec![0u8; size as usize];
    stream
        .read_exact(&mut buf)
        .await
        .map_err(|e| e.to_string())?;
    if buf.len() < 8 {
        return Err("short rcon packet".into());
    }
    let req_id = i32::from_le_bytes(buf[0..4].try_into().unwrap());
    let ptype = i32::from_le_bytes(buf[4..8].try_into().unwrap());
    let payload_bytes = &buf[8..];
    let payload = String::from_utf8_lossy(payload_bytes)
        .trim_end_matches(['\0', '\r', '\n'])
        .to_string();
    Ok(Some((size, req_id, ptype, payload)))
}

async fn write_packet(
    stream: &mut TcpStream,
    req_id: i32,
    ptype: i32,
    payload: &str,
) -> Result<(), String> {
    let payload_bytes = payload.as_bytes();
    let size = 4 + 4 + payload_bytes.len() + 2; // req_id + type + payload + 2 null
    let mut buf = Vec::with_capacity(4 + size);
    buf.extend_from_slice(&(size as i32).to_le_bytes());
    buf.extend_from_slice(&req_id.to_le_bytes());
    buf.extend_from_slice(&ptype.to_le_bytes());
    buf.extend_from_slice(payload_bytes);
    buf.push(0x00);
    buf.push(0x00);
    stream.write_all(&buf).await.map_err(|e| e.to_string())
}
