//! Login packet decoding.
//!
//! Wire format for protocol 113:
//!
//! ```text
//! u32 BE  protocol (113)
//! u8      game edition (0 = pocket)
//! string  login body (uvarint length + bytes), which itself is:
//!           u32 LE  length of chain JSON
//!           bytes   chain JSON: {"chain": [ {"chain": "<jwt>"}, ... ]}
//!           u32 LE  length of client data JWT
//!           bytes   client data JWT
//! ```
//!
//! Each JWT payload is base64url encoded JSON. [`parse`] only decodes the
//! chain and extracts the player name, identity and skin: 1.1.5 PocketMine-MP
//! did not verify signatures either. [`verify`] adds cryptographic
//! verification of every chain link (ES384) and of the client data token
//! against the last link's identity key; a chain is reported as
//! *authenticated* only when it certifies Mojang's root key. Callers choose
//! whether to require that (`auth-mode=require-xbox`) or to stay offline.

pub mod auth;

pub use auth::verify;

use serde_json::Value;

use crate::reader::{ProtoError, Reader, Result};

#[derive(Debug, Clone, Default)]
pub struct LoginData {
    pub protocol: u32,
    pub edition: u8,
    pub username: String,
    /// Identity UUID as a dashed string, if present in the chain.
    pub identity: Option<String>,
    /// Xbox User ID, if present in the chain.
    pub xuid: Option<String>,
    /// Client session public key (base64 SPKI DER) used for ECDH encryption:
    /// the client data header `x5u`, falling back to the last chain identity.
    pub identity_public_key: Option<String>,
    pub client_random_id: i64,
    pub skin_id: String,
    pub skin: Vec<u8>,
}

/// Undecoded login packet: protocol/edition plus the raw JWT chain links and
/// the client data token. Kept separate from [`LoginData`] so the
/// authentication layer can verify signatures over the original bytes.
#[derive(Debug, Clone, Default)]
pub struct RawLogin {
    pub protocol: u32,
    pub edition: u8,
    pub chain: Vec<String>,
    pub client_data: String,
}

pub fn parse_raw(payload: &[u8]) -> Result<RawLogin> {
    let mut reader = Reader::new(payload);
    let protocol = reader.be_u32()?;
    let edition = reader.u8()?;
    let body = reader.blob()?;

    let mut body_reader = Reader::new(body);
    let chain_len = body_reader.le_u32()? as usize;
    let chain_json = body_reader.take(chain_len)?;
    let client_jwt_len = body_reader.le_u32()? as usize;
    let client_jwt = body_reader.take(client_jwt_len)?;

    let chain: Value = serde_json::from_slice(chain_json)
        .map_err(|e| ProtoError::Msg(format!("invalid chain JSON: {e}")))?;
    let mut links = Vec::new();
    if let Some(entries) = chain.get("chain").and_then(Value::as_array) {
        for entry in entries {
            if let Some(s) = entry.as_str() {
                links.push(s.to_string());
            } else if let Some(s) = entry.get("chain").and_then(Value::as_str) {
                links.push(s.to_string());
            }
        }
    }

    Ok(RawLogin {
        protocol,
        edition,
        chain: links,
        client_data: String::from_utf8_lossy(client_jwt).into_owned(),
    })
}

pub fn parse(payload: &[u8]) -> Result<LoginData> {
    data_from_raw(&parse_raw(payload)?)
}

/// Decode identity/skin fields from an already parsed login packet.
/// Does not verify signatures; see [`verify`].
pub(crate) fn data_from_raw(raw: &RawLogin) -> Result<LoginData> {
    let mut out = LoginData {
        protocol: raw.protocol,
        edition: raw.edition,
        ..Default::default()
    };

    for token in &raw.chain {
        if let Some(header_key) = decode_jwt_header_identity_public_key(token) {
            out.identity_public_key = Some(header_key);
        }
        if let Some(payload) = decode_jwt_payload(token) {
            // The last link's identity key signs the client data, so it is the
            // client's session key (used for ECDH encryption).
            if let Some(key) = payload.get("identityPublicKey").and_then(Value::as_str) {
                if !key.is_empty() {
                    out.identity_public_key = Some(key.to_string());
                }
            }
            apply_identity_payload(&mut out, &payload);
        }
    }
    // The client data header carries the client's own key; prefer it.
    if let Some(key) = decode_jwt_header_identity_public_key(&raw.client_data) {
        out.identity_public_key = Some(key);
    }

    if let Some(client) = decode_jwt_payload(&raw.client_data) {
        apply_client_payload(&mut out, &client);
    }

    if out.username.is_empty() {
        return Err(ProtoError::Msg("login chain has no displayName".into()));
    }

    Ok(out)
}

fn apply_identity_payload(out: &mut LoginData, payload: &Value) {
    if let Some(extra) = payload.get("extraData") {
        if let Some(name) = extra.get("displayName").and_then(Value::as_str) {
            out.username = name.to_string();
        }
        if let Some(identity) = extra.get("identity").and_then(Value::as_str) {
            out.identity = Some(identity.to_string());
        }
        if let Some(xuid) = extra.get("XUID").and_then(Value::as_str) {
            if !xuid.is_empty() {
                out.xuid = Some(xuid.to_string());
            }
        }
    }
    if let Some(name) = payload.get("displayName").and_then(Value::as_str) {
        if out.username.is_empty() {
            out.username = name.to_string();
        }
    }
    if let Some(identity) = payload.get("identity").and_then(Value::as_str) {
        if out.identity.is_none() {
            out.identity = Some(identity.to_string());
        }
    }
}

fn apply_client_payload(out: &mut LoginData, client: &Value) {
    out.client_random_id = client
        .get("ClientRandomId")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    out.skin_id = client
        .get("SkinId")
        .and_then(Value::as_str)
        .unwrap_or("Standard_Custom")
        .to_string();
    if let Some(skin) = client.get("SkinData").and_then(Value::as_str) {
        out.skin = base64_decode(skin);
    }
}

fn decode_jwt_payload(token: &str) -> Option<Value> {
    let mut parts = token.split('.');
    let _header = parts.next()?;
    let payload = parts.next()?;
    let bytes = base64_decode(payload);
    serde_json::from_slice(&bytes).ok()
}

fn decode_jwt_header_identity_public_key(token: &str) -> Option<String> {
    let mut parts = token.split('.');
    let header = parts.next()?;
    let bytes = base64_decode(header);
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    value
        .get("x5u")
        .and_then(Value::as_str)
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
}

/// Structural JWT check: exactly 3 dot-separated segments (header, payload,
/// signature) where header/payload are non-empty base64url JSON objects.
/// Does NOT verify the signature. Conservative: signature segment must exist.
pub fn jwt_is_well_formed(token: &str) -> bool {
    let mut parts = token.split('.');
    let header = match parts.next() {
        Some(s) if !s.is_empty() => s,
        _ => return false,
    };
    let payload = match parts.next() {
        Some(s) if !s.is_empty() => s,
        _ => return false,
    };
    if parts.next().is_none() {
        return false; // signature segment required
    }
    if parts.next().is_some() {
        return false;
    }
    let header_json: Value = match serde_json::from_slice(&base64_decode(header)) {
        Ok(v) => v,
        Err(_) => return false,
    };
    let payload_json: Value = match serde_json::from_slice(&base64_decode(payload)) {
        Ok(v) => v,
        Err(_) => return false,
    };
    header_json.is_object() && payload_json.is_object()
}

/// Strict shape check for online-style Xbox identity.
/// - `identity` must be a valid UUID (16 bytes / 32 hex, dashed or not)
/// - `xuid` must be present and numeric (Bedrock XUIDs are decimal strings)
///
/// This is NOT proof of a verified Mojang/Xbox account.
pub fn xbox_identity_is_well_formed(identity: Option<&str>, xuid: Option<&str>) -> bool {
    let identity = match identity {
        Some(s) if !s.trim().is_empty() => s.trim(),
        _ => return false,
    };
    if uuid_wire_from_str(identity).is_none() {
        return false;
    }
    let xuid = match xuid {
        Some(s) if !s.trim().is_empty() => s.trim(),
        _ => return false,
    };
    !xuid.is_empty() && xuid.bytes().all(|b| b.is_ascii_digit())
}

/// Decodes standard or URL-safe base64 with optional padding.
pub fn base64_decode(input: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4 + 3);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;

    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b'\r' | b'\n' | b' ' | b'\t' => continue,
            _ => continue,
        } as u32;

        acc = (acc << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits) - 1;
        }
    }

    out
}

/// Converts a dashed UUID string into the byte order PocketMine uses on the
/// wire: reversed 4-byte groups, with the first and second halves swapped.
pub fn uuid_wire_from_str(value: &str) -> Option<[u8; 16]> {
    let hex: Vec<u8> = value
        .chars()
        .filter(|c| *c != '-')
        .collect::<String>()
        .into_bytes();
    if hex.len() != 32 {
        return None;
    }

    let mut be = [0u8; 16];
    for (i, slot) in be.iter_mut().enumerate() {
        let hi = hex_value(hex[i * 2])?;
        let lo = hex_value(hex[i * 2 + 1])?;
        *slot = (hi << 4) | lo;
    }

    let mut wire = [0u8; 16];
    wire[0..4].copy_from_slice(&[be[7], be[6], be[5], be[4]]);
    wire[4..8].copy_from_slice(&[be[3], be[2], be[1], be[0]]);
    wire[8..12].copy_from_slice(&[be[15], be[14], be[13], be[12]]);
    wire[12..16].copy_from_slice(&[be[11], be[10], be[9], be[8]]);
    Some(wire)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xorshift64(state: &mut u64) -> u64 {
        let mut x = *state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *state = x;
        x
    }

    #[test]
    fn parse_never_panics_on_random_bytes() {
        let mut rng = 0xdead_beef_cafe_babeu64;
        for len in 0..=512usize {
            let mut buf = vec![0u8; len];
            for b in &mut buf {
                *b = xorshift64(&mut rng) as u8;
            }
            let _ = parse(&buf);
        }
        for _ in 0..2000 {
            let len = (xorshift64(&mut rng) % 4096) as usize;
            let mut buf = vec![0u8; len];
            for b in &mut buf {
                *b = xorshift64(&mut rng) as u8;
            }
            let _ = parse(&buf);
        }
    }

    #[test]
    fn base64_decode_never_panics() {
        let mut rng = 0xfeed_face_1234_5678u64;
        for _ in 0..1000 {
            let len = (xorshift64(&mut rng) % 256) as usize;
            let s: String = (0..len)
                .map(|_| (xorshift64(&mut rng) as u8 % 128) as char)
                .collect();
            let _ = base64_decode(&s);
        }
    }

    #[test]
    fn uuid_wire_from_str_never_panics() {
        let mut rng = 0x1111_2222_3333_4444u64;
        for _ in 0..1000 {
            let len = (xorshift64(&mut rng) % 64) as usize;
            let s: String = (0..len)
                .map(|_| (xorshift64(&mut rng) as u8 % 128) as char)
                .collect();
            let _ = uuid_wire_from_str(&s);
        }
        assert!(uuid_wire_from_str("not-a-uuid").is_none());
    }

    #[test]
    fn xbox_identity_shape_is_strict() {
        let valid_uuid = "123e4567-e89b-12d3-a456-426614174000";
        assert!(xbox_identity_is_well_formed(
            Some(valid_uuid),
            Some("2535412345678901")
        ));
        // missing / empty identity
        assert!(!xbox_identity_is_well_formed(
            None,
            Some("2535412345678901")
        ));
        assert!(!xbox_identity_is_well_formed(
            Some(""),
            Some("2535412345678901")
        ));
        assert!(!xbox_identity_is_well_formed(
            Some("   "),
            Some("2535412345678901")
        ));
        // invalid identity UUID
        assert!(!xbox_identity_is_well_formed(
            Some("not-a-uuid"),
            Some("2535412345678901")
        ));
        assert!(!xbox_identity_is_well_formed(
            Some("123e4567"),
            Some("2535412345678901")
        ));
        // missing / empty / non-numeric xuid
        assert!(!xbox_identity_is_well_formed(Some(valid_uuid), None));
        assert!(!xbox_identity_is_well_formed(Some(valid_uuid), Some("")));
        assert!(!xbox_identity_is_well_formed(Some(valid_uuid), Some("abc")));
        assert!(!xbox_identity_is_well_formed(
            Some(valid_uuid),
            Some("123abc")
        ));
        assert!(!xbox_identity_is_well_formed(Some(valid_uuid), Some("-1")));
        // negative test: presence alone is not enough; but numeric "0" passes shape check
        assert!(xbox_identity_is_well_formed(Some(valid_uuid), Some("0")));
    }

    #[test]
    fn jwt_well_formed_is_structural_not_verified() {
        // "header" + "payload" + sig, base64url JSON objects. header '{"alg":"none"}', payload '{}'
        // base64url("{\"alg\":\"none\"}") = eyJhbGciOiJub25lIn0= ; base64url("{}") = e30=
        let token = "eyJhbGciOiJub25lIn0=.e30=.sig";
        assert!(jwt_is_well_formed(token));
        // no sig segment
        assert!(!jwt_is_well_formed("eyJhbGciOiJub25lIn0=.e30="));
        // extra segments
        assert!(!jwt_is_well_formed("a.b.c.d"));
        // non-json payload
        assert!(!jwt_is_well_formed("a.bm90LWpzb24.c"));
        // empty
        assert!(!jwt_is_well_formed(""));
        assert!(!jwt_is_well_formed(".."));
    }
}
