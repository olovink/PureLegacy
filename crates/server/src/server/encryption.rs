//! Bedrock encryption handshake/session (protocol 113).
//!
//! Disabled by default. When enabled, the server sends
//! `ServerToClientHandshake`, expects `ClientToServerHandshake`, then encrypts
//! all game packets with AES-256-CFB8 and an 8-byte SHA-256 checksum trailer.

// Handshake helpers stay compiled even while encryption is disabled by default.
#![allow(dead_code)]

use aes::Aes256;
use cfb8::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use p384::ecdh::diffie_hellman;
use p384::ecdsa::signature::Signer;
use p384::ecdsa::{Signature, SigningKey};
use p384::pkcs8::{DecodePublicKey, EncodePublicKey};
use p384::{PublicKey, SecretKey};
use rand::RngCore;
use sha2::{Digest, Sha256};

type Aes256Cfb8Enc = cfb8::Encryptor<Aes256>;
type Aes256Cfb8Dec = cfb8::Decryptor<Aes256>;

pub struct ServerEncryption {
    secret: SecretKey,
    signing: SigningKey,
    /// DER/SPKI public key bytes.
    pub public_key_der: Vec<u8>,
    /// Base64 (standard) DER public key, as used by Bedrock JWT x5u.
    pub public_key_b64: String,
}

#[derive(Clone)]
pub struct PendingHandshake {
    pub salt: Vec<u8>,
    pub client_public_key_der: Vec<u8>,
}

pub struct EncryptionSession {
    encryptor: Aes256Cfb8Enc,
    decryptor: Aes256Cfb8Dec,
    /// Raw shared-secret-derived key bytes used for checksum.
    key: [u8; 32],
    send_counter: u64,
    recv_counter: u64,
    counter_le: bool,
}

impl ServerEncryption {
    pub fn new() -> Self {
        let secret = SecretKey::random(&mut rand::thread_rng());
        let signing = SigningKey::from(&secret);
        let public = secret.public_key();
        let public_key_der = public
            .to_public_key_der()
            .expect("p384 public key DER encoding")
            .as_bytes()
            .to_vec();
        let public_key_b64 = base64_encode(&public_key_der);
        Self {
            secret,
            signing,
            public_key_der,
            public_key_b64,
        }
    }

    /// Builds a ServerToClientHandshake JWT and returns (salt, jwt).
    pub fn make_handshake_jwt(
        &self,
        client_public_key_der_b64: &str,
    ) -> Result<(Vec<u8>, String), String> {
        let mut salt = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut salt);
        let salt_b64 = base64_encode(&salt);

        let header = serde_json::json!({
            "alg": "ES384",
            "x5u": self.public_key_b64,
        });
        let payload = serde_json::json!({
            "salt": salt_b64,
            "identityPublicKey": client_public_key_der_b64,
        });

        let header_b64 = base64url_encode(&serde_json::to_vec(&header).map_err(|e| e.to_string())?);
        let payload_b64 =
            base64url_encode(&serde_json::to_vec(&payload).map_err(|e| e.to_string())?);
        let signing_input = format!("{header_b64}.{payload_b64}");

        let sig: Signature = self
            .signing
            .try_sign(signing_input.as_bytes())
            .map_err(|e| format!("jwt sign: {e}"))?;
        let sig_b64 = base64url_encode(&sig.to_bytes());

        Ok((salt.to_vec(), format!("{signing_input}.{sig_b64}")))
    }

    pub fn begin_handshake(
        &self,
        client_public_key_der: Vec<u8>,
        salt: Vec<u8>,
    ) -> PendingHandshake {
        PendingHandshake {
            salt,
            client_public_key_der,
        }
    }

    pub fn complete_handshake(
        &self,
        pending: PendingHandshake,
    ) -> Result<EncryptionSession, String> {
        let shared_bytes = self.shared_secret_bytes(&pending.client_public_key_der)?;
        // Bedrock key derivation (Pancake/PM 113): key = SHA256(salt || shared_secret)
        let mut hasher = Sha256::new();
        hasher.update(&pending.salt);
        hasher.update(shared_bytes.as_slice());
        let key_bytes = hasher.finalize();
        let mut key = [0u8; 32];
        key.copy_from_slice(&key_bytes);
        Ok(Self::session_from_key(key))
    }

    pub fn complete_handshake_variants(
        &self,
        pending: &PendingHandshake,
    ) -> Result<Vec<(&'static str, EncryptionSession)>, String> {
        let shared = self.shared_secret_bytes(&pending.client_public_key_der)?;
        let mut out = Vec::new();

        let mut make = |name: &'static str, parts: &[&[u8]]| {
            let mut hasher = Sha256::new();
            for part in parts { hasher.update(part); }
            let key_bytes = hasher.finalize();
            let mut key = [0u8; 32];
            key.copy_from_slice(&key_bytes);
            out.push((name, Self::session_from_key(key)));
        };

        // Pancake/PM 113 reference: SHA256(salt || shared_secret)
        make("salt+shared", &[pending.salt.as_slice(), &shared]);
        // Common variants seen across Bedrock forks.
        make("shared+salt", &[&shared, pending.salt.as_slice()]);
        make("shared_only", &[&shared]);
        make("salt+shared32", &[pending.salt.as_slice(), &shared[..32]]);
        make("shared32+salt", &[&shared[..32], pending.salt.as_slice()]);

        Ok(out)
    }

    fn shared_secret_bytes(&self, client_public_key_der: &[u8]) -> Result<[u8; 48], String> {
        let client_public = PublicKey::from_public_key_der(client_public_key_der)
            .map_err(|e| format!("client public key DER: {e}"))?;
        let shared = diffie_hellman(self.secret.to_nonzero_scalar(), client_public.as_affine());
        let bytes = shared.raw_secret_bytes();
        let mut out = [0u8; 48];
        out.copy_from_slice(bytes.as_slice());
        Ok(out)
    }

    fn session_from_key(key: [u8; 32]) -> EncryptionSession {
        let mut iv = [0u8; 16];
        iv.copy_from_slice(&key[..16]);
        let encryptor = Aes256Cfb8Enc::new(&key.into(), &iv.into());
        let decryptor = Aes256Cfb8Dec::new(&key.into(), &iv.into());
        EncryptionSession {
            encryptor,
            decryptor,
            key,
            send_counter: 0,
            recv_counter: 0,
            counter_le: true,
        }
    }
}

impl EncryptionSession {
    /// Encrypts payload and appends checksum trailer.
    pub fn encrypt(&mut self, payload: &[u8]) -> Vec<u8> {
        let mut out = payload.to_vec();
        let checksum = compute_checksum(self.send_counter, &out, &self.key, self.counter_le);
        self.send_counter = self.send_counter.wrapping_add(1);
        out.extend_from_slice(&checksum);
        for byte in out.iter_mut() {
            let mut block = [*byte].into();
            self.encryptor.encrypt_block_mut(&mut block);
            *byte = block[0];
        }
        out
    }

    /// Decrypts payload and verifies/removes checksum trailer.
    pub fn decrypt(&mut self, data: &[u8]) -> Result<Vec<u8>, String> {
        if data.len() < 8 {
            return Err("encrypted payload too short".into());
        }
        let mut out = data.to_vec();
        for byte in out.iter_mut() {
            let mut block = [*byte].into();
            self.decryptor.decrypt_block_mut(&mut block);
            *byte = block[0];
        }
        let payload_len = out.len() - 8;
        let (payload, checksum) = out.split_at(payload_len);
        let expected = compute_checksum(self.recv_counter, payload, &self.key, self.counter_le);
        if checksum != expected {
            // Try alternate counter endianness once (some 113 clients differ).
            let alt = compute_checksum(self.recv_counter, payload, &self.key, !self.counter_le);
            if checksum != alt {
                return Err("invalid encryption checksum".into());
            }
            self.counter_le = !self.counter_le;
        }
        self.recv_counter = self.recv_counter.wrapping_add(1);
        Ok(payload.to_vec())
    }
}

fn compute_checksum(counter: u64, payload: &[u8], key: &[u8; 32], counter_le: bool) -> [u8; 8] {
    let mut hasher = Sha256::new();
    let counter_bytes = if counter_le { counter.to_le_bytes() } else { counter.to_be_bytes() };
    hasher.update(counter_bytes);
    hasher.update(payload);
    hasher.update(key);
    let digest = hasher.finalize();
    let mut out = [0u8; 8];
    out.copy_from_slice(&digest[..8]);
    out
}

fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(ALPHABET[(b0 >> 2) as usize] as char);
        out.push(ALPHABET[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn base64url_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(ALPHABET[(b0 >> 2) as usize] as char);
        out.push(ALPHABET[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(b2 & 0x3f) as usize] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handshake_jwt_has_three_parts() {
        let server = ServerEncryption::new();
        let client = ServerEncryption::new();
        let client_b64 = base64_encode(&client.public_key_der);
        let (_salt, jwt) = server.make_handshake_jwt(&client_b64).unwrap();
        assert_eq!(jwt.split('.').count(), 3);
    }

    #[test]
    fn encrypt_decrypt_roundtrip() {
        let server = ServerEncryption::new();
        let client = ServerEncryption::new();
        let (_salt, _jwt) = server.make_handshake_jwt(&client.public_key_b64).unwrap();
        // Build a session pair manually with same salt/keys.
        let mut salt = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut salt);

        let mut server_session = server
            .complete_handshake(PendingHandshake {
                salt: salt.to_vec(),
                client_public_key_der: client.public_key_der.clone(),
            })
            .unwrap();
        let mut client_session = client
            .complete_handshake(PendingHandshake {
                salt: salt.to_vec(),
                client_public_key_der: server.public_key_der.clone(),
            })
            .unwrap();

        let plain = b"hello bedrock".to_vec();
        let encrypted = server_session.encrypt(&plain);
        assert_ne!(encrypted, plain);
        let decrypted = client_session.decrypt(&encrypted).unwrap();
        assert_eq!(decrypted, plain);
    }
}
