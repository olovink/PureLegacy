//! Connection encryption for Bedrock 1.1.5 (protocol 113).
//!
//! The server generates an ephemeral P-384 key pair and sends its public key
//! together with a signed server token in `ServerToClientHandshake`. The
//! client answers with `ClientToServerHandshake`; from then on every MCPE
//! batch payload (the compressed body after the `0xfe` id) is encrypted.
//!
//! Key derivation matches the Bedrock protocol:
//!
//! ```text
//! shared  = ECDH-P384(server_private, client_public)   // X coordinate
//! salt    = base64 payload field of the server token
//! key     = HKDF-SHA256(ikm = shared, salt = salt, info = "")
//! iv      = key[0..16]
//! cipher  = AES-256-CFB8(key, iv)   // one stream per direction
//! ```

use aes::Aes256;
use cfb8::{Decryptor, Encryptor};
use cipher::{generic_array::GenericArray, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use hkdf::Hkdf;
use p384::ecdh::diffie_hellman;
use p384::ecdsa::signature::Signer;
use p384::ecdsa::{Signature, SigningKey};
use p384::pkcs8::{DecodePublicKey, EncodePublicKey};
use p384::SecretKey;
use rand_core::{OsRng, RngCore};
use sha2::Sha256;

/// AES-256-CFB8 ciphers for both directions of one connection.
pub struct CipherPair {
    decrypt: Decryptor<Aes256>,
    encrypt: Encryptor<Aes256>,
}

impl CipherPair {
    /// Derive the 256-bit key from the ECDH secret and the token salt.
    pub fn derive(shared_secret: &[u8], salt: &[u8]) -> Option<Self> {
        let hkdf = Hkdf::<Sha256>::new(Some(salt), shared_secret);
        let mut key = [0u8; 32];
        hkdf.expand(&[], &mut key).ok()?;
        let iv = &key[..16];
        Some(Self {
            decrypt: Decryptor::new_from_slices(&key, iv).ok()?,
            encrypt: Encryptor::new_from_slices(&key, iv).ok()?,
        })
    }

    /// Decrypt an inbound payload in place.
    pub fn decrypt(&mut self, data: &mut [u8]) {
        for byte in data.iter_mut() {
            let mut block = GenericArray::from_mut_slice(std::slice::from_mut(byte));
            self.decrypt.decrypt_block_mut(&mut block);
        }
    }

    /// Encrypt an outbound payload in place.
    pub fn encrypt(&mut self, data: &mut [u8]) {
        for byte in data.iter_mut() {
            let mut block = GenericArray::from_mut_slice(std::slice::from_mut(byte));
            self.encrypt.encrypt_block_mut(&mut block);
        }
    }
}

/// Server-side handshake material: ephemeral key pair, public key and token.
pub struct ServerEncryption {
    secret: SecretKey,
    public_key: String,
    token: String,
    salt: [u8; 16],
}

impl ServerEncryption {
    /// Generate a fresh ephemeral key pair, salt and signed server token.
    pub fn generate() -> Self {
        let secret = SecretKey::random(&mut OsRng);
        let der = secret
            .public_key()
            .to_public_key_der()
            .expect("P-384 SPKI always encodes")
            .as_bytes()
            .to_vec();
        let public_key = base64_encode(&der);

        let mut salt = [0u8; 16];
        OsRng.fill_bytes(&mut salt);

        let header = serde_json::json!({"alg": "ES384", "x5u": public_key}).to_string();
        let payload = serde_json::json!({"salt": base64_encode(&salt)}).to_string();
        let signing = SigningKey::from_slice(&secret.to_bytes()).expect("valid P-384 scalar");
        let message = format!(
            "{}.{}",
            base64url(header.as_bytes()),
            base64url(payload.as_bytes())
        );
        let signature: Signature = signing.sign(message.as_bytes());
        let token = format!("{message}.{}", base64url(&signature.to_bytes()));

        Self {
            secret,
            public_key,
            token,
            salt,
        }
    }

    /// Base64 (SPKI DER) public key sent to the client.
    pub fn public_key(&self) -> &str {
        &self.public_key
    }

    /// Signed server token (JWT carrying the HKDF salt).
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Derive the connection ciphers from the client's identity public key.
    pub fn complete(&self, client_public_key: &str) -> Option<CipherPair> {
        let der = crate::login::auth::base64_decode_strict(client_public_key)?;
        let client = p384::PublicKey::from_public_key_der(&der).ok()?;
        let shared = diffie_hellman(self.secret.to_nonzero_scalar(), client.as_affine());
        CipherPair::derive(shared.raw_secret_bytes(), &self.salt)
    }
}

/// Encrypt a batch payload in place, keeping the `0xfe` id in the clear.
pub fn encrypt_batch(cipher: &mut CipherPair, data: &mut [u8]) {
    match data.split_first_mut() {
        Some((id, body)) if *id == crate::ids::BATCH => cipher.encrypt(body),
        _ => cipher.encrypt(data),
    }
}

/// Decrypt a batch payload in place, keeping the `0xfe` id in the clear.
pub fn decrypt_batch(cipher: &mut CipherPair, data: &mut [u8]) {
    match data.split_first_mut() {
        Some((id, body)) if *id == crate::ids::BATCH => cipher.decrypt(body),
        _ => cipher.decrypt(data),
    }
}

const STANDARD_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64_with(input: &[u8], alphabet: &[u8; 64], pad: bool) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(alphabet[(n >> 18) as usize & 63] as char);
        out.push(alphabet[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(alphabet[(n >> 6) as usize & 63] as char);
        } else if pad {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(alphabet[n as usize & 63] as char);
        } else if pad {
            out.push('=');
        }
    }
    out
}

/// Standard base64 with padding (keys and tokens on the wire).
pub fn base64_encode(input: &[u8]) -> String {
    base64_with(input, STANDARD_ALPHABET, true)
}

/// JWT segments: URL-safe alphabet, no padding.
fn base64url(input: &[u8]) -> String {
    base64_with(input, URL_ALPHABET, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecdh_derivation_is_symmetric() {
        let server = SecretKey::random(&mut OsRng);
        let client = SecretKey::random(&mut OsRng);
        let salt = [7u8; 16];

        let server_shared = diffie_hellman(
            server.to_nonzero_scalar(),
            client.public_key().as_affine(),
        );
        let client_shared = diffie_hellman(
            client.to_nonzero_scalar(),
            server.public_key().as_affine(),
        );
        assert_eq!(
            server_shared.raw_secret_bytes(),
            client_shared.raw_secret_bytes()
        );

        let mut server_cipher =
            CipherPair::derive(server_shared.raw_secret_bytes(), &salt).unwrap();
        let mut client_cipher =
            CipherPair::derive(client_shared.raw_secret_bytes(), &salt).unwrap();

        let mut message = b"hello bedrock".to_vec();
        server_cipher.encrypt(&mut message);
        assert_ne!(message, b"hello bedrock");
        client_cipher.decrypt(&mut message);
        assert_eq!(message, b"hello bedrock");
    }

    #[test]
    fn handshake_material_is_valid() {
        let encryption = ServerEncryption::generate();
        let der = crate::login::auth::base64_decode_strict(encryption.public_key())
            .expect("public key is base64");
        assert!(p384::PublicKey::from_public_key_der(&der).is_ok());

        let parts: Vec<&str> = encryption.token().split('.').collect();
        assert_eq!(parts.len(), 3);
        let payload = crate::login::auth::base64_decode_strict(parts[1]).expect("payload");
        let json: serde_json::Value = serde_json::from_slice(&payload).expect("json");
        assert!(json.get("salt").and_then(|v| v.as_str()).is_some());
    }

    #[test]
    fn complete_derives_from_a_client_key() {
        let encryption = ServerEncryption::generate();
        let client = SecretKey::random(&mut OsRng);
        let client_der = client
            .public_key()
            .to_public_key_der()
            .unwrap()
            .as_bytes()
            .to_vec();
        let client_b64 = base64_encode(&client_der);
        assert!(encryption.complete(&client_b64).is_some());
        assert!(encryption.complete("not base64!!").is_none());
    }

    #[test]
    fn batch_helpers_keep_the_id_in_the_clear() {
        let mut cipher = CipherPair::derive(&[1u8; 48], &[2u8; 16]).unwrap();
        let mut data = vec![crate::ids::BATCH, 10, 20, 30, 40];
        encrypt_batch(&mut cipher, &mut data);
        assert_eq!(data[0], crate::ids::BATCH);
        assert_ne!(&data[1..], &[10, 20, 30, 40]);
        decrypt_batch(&mut cipher, &mut data);
        assert_eq!(data, vec![crate::ids::BATCH, 10, 20, 30, 40]);
    }

    #[test]
    fn base64_encodes_known_values() {
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
        assert_eq!(base64url(b"hello"), "aGVsbG8");
        assert_eq!(base64_encode(&[]), "");
    }
}
