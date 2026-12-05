//! UT3 Query protocol (GameSpy4) handler for Bedrock server list.

use rand::RngCore;
use sha2::{Digest, Sha512};
use std::net::SocketAddr;
use std::time::{Duration, Instant};

const HANDSHAKE: u8 = 0x09;
const STATISTICS: u8 = 0x00;

pub struct QueryInfo {
    pub hostname: String,
    pub gametype: String,
    pub map: String,
    pub num_players: usize,
    pub max_players: usize,
    pub hostport: u16,
    pub hostip: String,
    pub version: String,
    pub server_engine: String,
    pub whitelist: String,
    pub plugins: String,
    pub players: Vec<String>,
}

pub struct QueryHandler {
    token: [u8; 16],
    last_token: [u8; 16],
    long_data: Vec<u8>,
    short_data: Vec<u8>,
    expires: Instant,
}

impl QueryHandler {
    pub fn new(info: QueryInfo) -> Self {
        let mut token = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut token);
        let mut h = Self {
            token,
            last_token: token,
            long_data: Vec::new(),
            short_data: Vec::new(),
            expires: Instant::now(),
        };
        h.regenerate(info);
        h
    }

    pub fn regenerate(&mut self, info: QueryInfo) {
        self.long_data = build_long(&info);
        self.short_data = build_short(&info);
        self.expires = Instant::now() + Duration::from_secs(30);
    }

    fn rotate_token(&mut self) {
        self.last_token = self.token;
        rand::thread_rng().fill_bytes(&mut self.token);
    }

    pub fn handle(&mut self, data: &[u8], addr: SocketAddr, info: QueryInfo) -> Option<Vec<u8>> {
        if data.len() < 7 || data[0] != 0xFE || data[1] != 0xFD {
            return None;
        }
        let packet_type = data[2];
        let session_id = i32::from_be_bytes(data[3..7].try_into().ok()?);
        let payload = &data[7..];

        match packet_type {
            HANDSHAKE => {
                let token_str = token_string(&self.token, &addr.ip().to_string());
                let mut reply = Vec::with_capacity(5 + token_str.len() + 1);
                reply.push(HANDSHAKE);
                reply.extend_from_slice(&session_id.to_be_bytes());
                reply.extend_from_slice(token_str.as_bytes());
                reply.push(0x00);
                // rotate occasionally? PMMP rotates on restart/regenerate; keep simple
                Some(reply)
            }
            STATISTICS => {
                if payload.len() < 4 {
                    return None;
                }
                let token = i32::from_be_bytes(payload[0..4].try_into().ok()?);
                let ok = token == token_i32(&self.token, &addr.ip().to_string())
                    || token == token_i32(&self.last_token, &addr.ip().to_string());
                if !ok {
                    return None;
                }
                if Instant::now() >= self.expires {
                    self.rotate_token();
                    self.regenerate(info);
                } else {
                    // refresh dynamic data (player count etc.) cheaply
                    self.long_data = build_long(&info);
                    self.short_data = build_short(&info);
                }
                let mut reply = Vec::new();
                reply.push(STATISTICS);
                reply.extend_from_slice(&session_id.to_be_bytes());
                if payload.len() == 8 {
                    reply.extend_from_slice(&self.long_data);
                } else {
                    reply.extend_from_slice(&self.short_data);
                }
                Some(reply)
            }
            _ => None,
        }
    }
}

fn token_i32(token: &[u8; 16], salt: &str) -> i32 {
    let mut hasher = Sha512::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(token);
    let digest = hasher.finalize();
    let slice: [u8; 4] = digest[7..11].try_into().unwrap();
    i32::from_be_bytes(slice)
}

fn token_string(token: &[u8; 16], salt: &str) -> String {
    token_i32(token, salt).to_string()
}

fn build_short(info: &QueryInfo) -> Vec<u8> {
    let mut out = Vec::new();
    push_cstr(&mut out, &info.hostname);
    push_cstr(&mut out, &info.gametype);
    push_cstr(&mut out, &info.map);
    push_cstr(&mut out, &info.num_players.to_string());
    push_cstr(&mut out, &info.max_players.to_string());
    out.extend_from_slice(&info.hostport.to_le_bytes());
    push_cstr(&mut out, &info.hostip);
    out
}

fn build_long(info: &QueryInfo) -> Vec<u8> {
    let mut out = Vec::new();
    let kv: Vec<(&str, String)> = vec![
        ("hostname", info.hostname.clone()),
        ("gametype", info.gametype.clone()),
        ("game_id", "MINECRAFTPE".to_string()),
        ("version", info.version.clone()),
        ("server_engine", info.server_engine.clone()),
        ("plugins", info.plugins.clone()),
        ("map", info.map.clone()),
        ("numplayers", info.num_players.to_string()),
        ("maxplayers", info.max_players.to_string()),
        ("whitelist", info.whitelist.clone()),
        ("hostip", info.hostip.clone()),
        ("hostport", info.hostport.to_string()),
    ];
    push_cstr(&mut out, "splitnum");
    out.push(0x80);
    out.push(0x00);
    for (k, v) in kv {
        push_cstr(&mut out, k);
        push_cstr(&mut out, &v);
    }
    out.extend_from_slice(b"\x00\x01player_\x00\x00");
    for p in &info.players {
        push_cstr(&mut out, p);
    }
    out.push(0x00);
    out
}

fn push_cstr(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.as_bytes());
    out.push(0x00);
}
