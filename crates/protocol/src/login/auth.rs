//! Cryptographic verification of the Bedrock login chain (protocol 113).
//!
//! Chain semantics match the 1.1.5-era client:
//!
//! - Every link is an ES384 JWT (ECDSA P-384 / SHA-384).
//! - The first link is signed by the key in its header `x5u`.
//! - Each following link is signed by the `identityPublicKey` of the previous
//!   link (the `x5u` of later links is informational).
//! - The client data JWT is signed by the last link's `identityPublicKey`.
//! - A chain is *authenticated* when one link certifies Mojang's root key as
//!   its `identityPublicKey`: only Microsoft's login service can sign the next
//!   link with that key. A self-signed chain (offline / LAN) verifies fine but
//!   is not authenticated.

use std::time::{SystemTime, UNIX_EPOCH};

use p384::ecdsa::signature::Verifier;
use p384::ecdsa::{Signature, VerifyingKey};
use p384::pkcs8::{DecodePublicKey, EncodePublicKey};
use serde_json::Value;

use crate::reader::{ProtoError, Result};

use super::{parse_raw, LoginData, RawLogin};

/// Mojang's legacy JWT root public key (SPKI DER, base64). This is the key
/// used by the 1.1.5-era authentication service. Mojang rotated it in 2023,
/// but protocol 113 clients only ever used the legacy one.
pub const MOJANG_ROOT_PUBLIC_KEY: &str = "MHYwEAYHKoZIzj0CAQYFK4EEACIDYgAE8ELkixyLcwlZryUQcu1TvPOmI2B7vX83ndnWRUaXm74wFfa5f/lwQNTfrLVHa2PmenpGI6JhIMUJaWZrjmMj90NoKNFSNBuKdm8rYiXsfaz3K36x/1U26HpG0ZxK/V1V";

/// A login packet whose chain and client data signatures were verified.
#[derive(Debug, Clone)]
pub struct VerifiedLogin {
    pub data: LoginData,
    /// True when the verified chain certifies [`MOJANG_ROOT_PUBLIC_KEY`].
    pub authenticated: bool,
    /// Number of verified chain links.
    pub chain_len: usize,
}

/// Hard cap on chain links. Real chains have 1-3 links; the cap bounds the
/// number of P-384 verifications an unauthenticated client can trigger.
const MAX_CHAIN_LINKS: usize = 10;
/// Tolerated clock skew for `nbf`/`iat`/`exp`, in seconds.
const CLOCK_DRIFT_SECONDS: i64 = 60;

/// Verify the chain and client data of a login packet against Mojang's root key.
pub fn verify(payload: &[u8]) -> Result<VerifiedLogin> {
    verify_with_root(payload, MOJANG_ROOT_PUBLIC_KEY)
}

/// Like [`verify`], but treats `root_public_key` (SPKI DER, base64) as the
/// trusted root. Lets tests exercise authentication without Mojang's private key.
pub fn verify_with_root(payload: &[u8], root_public_key: &str) -> Result<VerifiedLogin> {
    let raw = parse_raw(payload)?;
    verify_raw(&raw, root_public_key)
}

fn verify_raw(raw: &RawLogin, root_public_key: &str) -> Result<VerifiedLogin> {
    if raw.chain.is_empty() {
        return Err(ProtoError::Msg("login chain is empty".into()));
    }
    if raw.chain.len() > MAX_CHAIN_LINKS {
        return Err(ProtoError::Msg(format!(
            "login chain has too many links ({})",
            raw.chain.len()
        )));
    }
    let root_der = decode_public_key(root_public_key)?;
    let root_key = VerifyingKey::from_public_key_der(&root_der)
        .map_err(|e| ProtoError::Msg(format!("invalid root public key: {e}")))?;
    let root_der = root_key
        .to_public_key_der()
        .map_err(|e| ProtoError::Msg(format!("invalid root public key: {e}")))?
        .as_bytes()
        .to_vec();

    let mut signer_key: Option<Vec<u8>> = None;
    let mut authenticated = false;
    let mut names: Vec<String> = Vec::new();
    let mut identities: Vec<String> = Vec::new();
    let mut xuids: Vec<String> = Vec::new();

    for token in &raw.chain {
        let header = decode_segment_json(token, 0)?;
        if header.get("alg").and_then(Value::as_str) != Some("ES384") {
            return Err(ProtoError::Msg("unsupported JWT algorithm".into()));
        }
        let key_der = match &signer_key {
            Some(key) => key.clone(),
            None => {
                let x5u = header
                    .get("x5u")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ProtoError::Msg("first chain link has no x5u".into()))?;
                let der = decode_public_key(x5u)?;
                VerifyingKey::from_public_key_der(&der)
                    .map_err(|e| ProtoError::Msg(format!("invalid x5u public key: {e}")))?;
                der
            }
        };
        let claims = verify_signature(token, &key_der)?;
        check_time_claims(&claims, "chain")?;

        let identity = claims
            .get("identityPublicKey")
            .and_then(Value::as_str)
            .ok_or_else(|| ProtoError::Msg("chain link has no identityPublicKey".into()))?;
        let identity_der = decode_public_key(identity)?;
        VerifyingKey::from_public_key_der(&identity_der)
            .map_err(|e| ProtoError::Msg(format!("invalid identityPublicKey: {e}")))?;
        if identity_der == root_der {
            authenticated = true;
        }
        signer_key = Some(identity_der);

        if let Some(extra) = claims.get("extraData") {
            push_non_empty(&mut names, extra.get("displayName"));
            push_non_empty(&mut identities, extra.get("identity"));
            push_non_empty(&mut xuids, extra.get("XUID"));
        }
    }

    ensure_consistent(&names, "displayName")?;
    ensure_consistent(&identities, "identity")?;
    ensure_consistent(&xuids, "XUID")?;

    let client_key = signer_key.ok_or_else(|| ProtoError::Msg("login chain is empty".into()))?;
    let client_claims = verify_signature(&raw.client_data, &client_key)?;
    check_time_claims(&client_claims, "client data")?;

    let data = super::data_from_raw(raw)?;
    Ok(VerifiedLogin {
        data,
        authenticated,
        chain_len: raw.chain.len(),
    })
}

fn push_non_empty(out: &mut Vec<String>, value: Option<&Value>) {
    if let Some(value) = value.and_then(Value::as_str) {
        if !value.is_empty() && !out.iter().any(|existing| existing == value) {
            out.push(value.to_string());
        }
    }
}

fn ensure_consistent(values: &[String], field: &str) -> Result<()> {
    if values.len() > 1 {
        return Err(ProtoError::Msg(format!(
            "conflicting {field} values across login chain links"
        )));
    }
    Ok(())
}

fn check_time_claims(claims: &Value, what: &str) -> Result<()> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    if let Some(exp) = numeric_claim(claims, "exp") {
        if exp < now - CLOCK_DRIFT_SECONDS {
            return Err(ProtoError::Msg(format!("{what} JWT expired")));
        }
    }
    for field in ["nbf", "iat"] {
        if let Some(at) = numeric_claim(claims, field) {
            if at > now + CLOCK_DRIFT_SECONDS {
                return Err(ProtoError::Msg(format!(
                    "{what} JWT is not valid yet ({field})"
                )));
            }
        }
    }
    Ok(())
}

fn numeric_claim(claims: &Value, field: &str) -> Option<i64> {
    let value = claims.get(field)?;
    value.as_i64().or_else(|| value.as_f64().map(|v| v as i64))
}

/// Verify an ES384 JWT and return its decoded payload.
fn verify_signature(token: &str, key_der: &[u8]) -> Result<Value> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty()) {
        return Err(ProtoError::Msg("malformed JWT".into()));
    }
    let signature = base64_decode_strict(parts[2])
        .ok_or_else(|| ProtoError::Msg("invalid JWT signature encoding".into()))?;
    let signature = Signature::from_slice(&signature)
        .map_err(|e| ProtoError::Msg(format!("invalid JWT signature: {e}")))?;
    let key = VerifyingKey::from_public_key_der(key_der)
        .map_err(|e| ProtoError::Msg(format!("invalid JWT public key: {e}")))?;
    let message = format!("{}.{}", parts[0], parts[1]);
    key.verify(message.as_bytes(), &signature)
        .map_err(|_| ProtoError::Msg("invalid JWT signature".into()))?;
    decode_segment_json(token, 1)
}

fn decode_segment_json(token: &str, index: usize) -> Result<Value> {
    let segment = token
        .split('.')
        .nth(index)
        .ok_or_else(|| ProtoError::Msg("malformed JWT".into()))?;
    let bytes = base64_decode_strict(segment)
        .ok_or_else(|| ProtoError::Msg("invalid JWT base64".into()))?;
    serde_json::from_slice(&bytes).map_err(|e| ProtoError::Msg(format!("invalid JWT JSON: {e}")))
}

fn decode_public_key(value: &str) -> Result<Vec<u8>> {
    base64_decode_strict(value).ok_or_else(|| ProtoError::Msg("invalid public key encoding".into()))
}

/// Strict base64 decoder for security-relevant fields: accepts the standard
/// and URL-safe alphabets with optional padding, but rejects unknown
/// characters and non-zero trailing bits instead of silently skipping them.
pub(crate) fn base64_decode_strict(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4 + 3);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    let mut padding = false;
    for byte in input.bytes() {
        if byte == b'=' {
            padding = true;
            continue;
        }
        if padding {
            return None; // data after padding
        }
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32;
        acc = (acc << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits) - 1;
        }
    }
    if acc != 0 {
        return None; // non-zero trailing bits: not canonical base64
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    use p384::ecdsa::signature::Signer;
    use p384::ecdsa::SigningKey;
    use p384::pkcs8::EncodePublicKey;

    fn signing_key(seed: u8) -> SigningKey {
        SigningKey::from_slice(&[seed; 48]).expect("valid scalar")
    }

    fn public_key_b64(key: &SigningKey) -> String {
        let der = key
            .verifying_key()
            .to_public_key_der()
            .expect("encodes SPKI");
        base64_encode(der.as_bytes())
    }

    fn base64_encode(input: &[u8]) -> String {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b = [
                chunk[0],
                chunk.get(1).copied().unwrap_or(0),
                chunk.get(2).copied().unwrap_or(0),
            ];
            let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
            out.push(ALPHABET[(n >> 18) as usize & 63] as char);
            out.push(ALPHABET[(n >> 12) as usize & 63] as char);
            if chunk.len() > 1 {
                out.push(ALPHABET[(n >> 6) as usize & 63] as char);
            }
            if chunk.len() > 2 {
                out.push(ALPHABET[n as usize & 63] as char);
            }
        }
        out
    }

    fn jwt(signing: &SigningKey, header: Value, payload: Value) -> String {
        let header = base64_encode(header.to_string().as_bytes());
        let payload = base64_encode(payload.to_string().as_bytes());
        let message = format!("{header}.{payload}");
        let signature: Signature = signing.sign(message.as_bytes());
        format!("{message}.{}", base64_encode(&signature.to_bytes()))
    }

    fn chain_link(signing: &SigningKey, x5u: Option<&str>, identity: &str, name: &str) -> String {
        let mut header = serde_json::json!({"alg": "ES384"});
        if let Some(x5u) = x5u {
            header["x5u"] = Value::String(x5u.to_string());
        }
        let payload = serde_json::json!({
            "identityPublicKey": identity,
            "extraData": {
                "displayName": name,
                "identity": "123e4567-e89b-12d3-a456-426614174000",
                "XUID": "2535412345678901",
            },
        });
        jwt(signing, header, payload)
    }

    fn client_data(signing: &SigningKey) -> String {
        jwt(
            signing,
            serde_json::json!({"alg": "ES384"}),
            serde_json::json!({
                "ClientRandomId": 42,
                "SkinId": "Standard_Custom",
                "SkinData": "AAEC",
            }),
        )
    }

    fn login_payload(chain: &[String], client: &str) -> Vec<u8> {
        let chain_json = serde_json::json!({
            "chain": chain.iter().map(|c| serde_json::json!({"chain": c})).collect::<Vec<_>>()
        })
        .to_string();
        let mut body = Vec::new();
        body.extend_from_slice(&(chain_json.len() as u32).to_le_bytes());
        body.extend_from_slice(chain_json.as_bytes());
        body.extend_from_slice(&(client.len() as u32).to_le_bytes());
        body.extend_from_slice(client.as_bytes());

        let mut out = Vec::new();
        out.extend_from_slice(&113u32.to_be_bytes());
        out.push(0);
        // The outer login body is a uvarint-prefixed blob.
        let mut len = body.len() as u32;
        while len >= 0x80 {
            out.push((len as u8) | 0x80);
            len >>= 7;
        }
        out.push(len as u8);
        out.extend_from_slice(&body);
        out
    }

    #[test]
    fn real_mojang_root_key_is_a_valid_p384_spki() {
        let der = decode_public_key(MOJANG_ROOT_PUBLIC_KEY).expect("base64");
        assert!(VerifyingKey::from_public_key_der(&der).is_ok());
        assert!(base64_decode_strict("AAAA$").is_none());
        assert!(base64_decode_strict("AA").is_some()); // trailing bits zero
        assert!(base64_decode_strict("AB").is_none()); // non-zero trailing bits
    }

    #[test]
    fn chain_anchored_at_root_is_authenticated() {
        let root = signing_key(1);
        let client = signing_key(2);
        let other = signing_key(3);

        let chain = vec![
            chain_link(
                &other,
                Some(&public_key_b64(&other)),
                &public_key_b64(&root),
                "Steve",
            ),
            chain_link(&root, None, &public_key_b64(&client), "Steve"),
        ];
        let payload = login_payload(&chain, &client_data(&client));
        let verified = verify_with_root(&payload, &public_key_b64(&root)).expect("verifies");
        assert!(verified.authenticated);
        assert_eq!(verified.chain_len, 2);
        assert_eq!(verified.data.username, "Steve");
        assert_eq!(verified.data.skin_id, "Standard_Custom");
        assert_eq!(verified.data.client_random_id, 42);
    }

    #[test]
    fn self_signed_chain_is_not_authenticated() {
        let client = signing_key(4);
        let chain = vec![chain_link(
            &client,
            Some(&public_key_b64(&client)),
            &public_key_b64(&client),
            "Alex",
        )];
        let payload = login_payload(&chain, &client_data(&client));
        let verified =
            verify_with_root(&payload, &public_key_b64(&signing_key(1))).expect("verifies");
        assert!(!verified.authenticated);
        assert_eq!(verified.data.username, "Alex");
    }

    #[test]
    fn tampered_payload_is_rejected() {
        let client = signing_key(5);
        let link = chain_link(
            &client,
            Some(&public_key_b64(&client)),
            &public_key_b64(&client),
            "Steve",
        );
        // Rewrite the payload (name) without re-signing.
        let (header, payload, sig) = {
            let mut it = link.split('.');
            (
                it.next().unwrap().to_string(),
                it.next().unwrap().to_string(),
                it.next().unwrap().to_string(),
            )
        };
        let decoded = base64_decode_strict(&payload).unwrap();
        let text = String::from_utf8(decoded)
            .unwrap()
            .replace("Steve", "Admin");
        let forged = format!("{header}.{}.{sig}", base64_encode(text.as_bytes()));
        let payload = login_payload(&[forged], &client_data(&client));
        assert!(verify_with_root(&payload, &public_key_b64(&client)).is_err());
    }

    #[test]
    fn client_data_must_be_signed_by_last_identity_key() {
        let client = signing_key(6);
        let attacker = signing_key(7);
        let chain = vec![chain_link(
            &client,
            Some(&public_key_b64(&client)),
            &public_key_b64(&client),
            "Steve",
        )];
        let payload = login_payload(&chain, &client_data(&attacker));
        assert!(verify_with_root(&payload, &public_key_b64(&client)).is_err());
    }

    #[test]
    fn expired_or_early_tokens_are_rejected() {
        let client = signing_key(8);
        let header = serde_json::json!({"alg": "ES384", "x5u": public_key_b64(&client)});

        let expired = jwt(
            &client,
            header.clone(),
            serde_json::json!({"identityPublicKey": public_key_b64(&client), "exp": 1}),
        );
        let payload = login_payload(&[expired], &client_data(&client));
        assert!(verify_with_root(&payload, &public_key_b64(&client)).is_err());

        let early = jwt(
            &client,
            header,
            serde_json::json!({"identityPublicKey": public_key_b64(&client), "nbf": 4_000_000_000i64}),
        );
        let payload = login_payload(&[early], &client_data(&client));
        assert!(verify_with_root(&payload, &public_key_b64(&client)).is_err());
    }

    #[test]
    fn disallowed_algorithm_is_rejected() {
        let client = signing_key(9);
        let token = jwt(
            &client,
            serde_json::json!({"alg": "none", "x5u": public_key_b64(&client)}),
            serde_json::json!({"identityPublicKey": public_key_b64(&client)}),
        );
        let payload = login_payload(&[token], &client_data(&client));
        assert!(verify_with_root(&payload, &public_key_b64(&client)).is_err());
    }

    #[test]
    fn conflicting_identity_fields_are_rejected() {
        let root = signing_key(10);
        let client = signing_key(11);
        let other = signing_key(12);
        let chain = vec![
            chain_link(
                &other,
                Some(&public_key_b64(&other)),
                &public_key_b64(&root),
                "Steve",
            ),
            chain_link(&root, None, &public_key_b64(&client), "Admin"),
        ];
        let payload = login_payload(&chain, &client_data(&client));
        assert!(verify_with_root(&payload, &public_key_b64(&root)).is_err());
    }

    #[test]
    fn empty_chain_is_rejected() {
        let client = signing_key(13);
        let payload = login_payload(&[], &client_data(&client));
        assert!(verify_with_root(&payload, &public_key_b64(&client)).is_err());
    }
}
