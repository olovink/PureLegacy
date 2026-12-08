//! Connection encryption for Bedrock 1.1.5 (protocol 113).
//!
//! The server generates an ephemeral P-384 key pair and sends its public key
//! (SPKI DER, base64) together with a 16-byte salt in
//! `ServerToClientHandshake` (protocol 113 sends the raw salt as
//! `serverToken`). The client answers with `ClientToServerHandshake`; from then
//! on every MCPE batch payload (the compressed body after the `0xfe` id) is
//! encrypted.
//!
//! Key derivation for protocol 113 (before the 1.16.220 scheme):
//!
//! ```text
//! shared = ECDH-P384(server_private, client_public)   // X coordinate
//! key    = SHA256(salt || shared)
//! iv     = key[0..16]
//! cipher = AES-256-CFB8(key, iv)   // one stream per direction
//! ```

use aes::Aes256;
use cfb8::{Decryptor, Encryptor};
use cipher::{generic_array::GenericArray, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use p384::ecdh::diffie_hellman;
use p384::pkcs8::{DecodePublicKey, EncodePublicKey};
use p384::SecretKey;
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};

/// AES-256-CFB8 ciphers for both directions of one connection.
pub struct CipherPair {
    decrypt: Decryptor<Aes256>,
    encrypt: Encryptor<Aes256>,
}

impl CipherPair {
    /// Derive the 256-bit key from the ECDH secret and the handshake salt.
    pub fn derive(shared_secret: &[u8], salt: &[u8]) -> Option<Self> {
        let mut hasher = Sha256::new();
        hasher.update(salt);
        hasher.update(shared_secret);
        let key: [u8; 32] = hasher.finalize().into();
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

/// 16-byte handshake salt from the operating system RNG.
pub fn random_salt() -> [u8; 16] {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    salt
}

/// Server-side handshake material: ephemeral key pair and public key.
pub struct ServerEncryption {
    secret: SecretKey,
    public_key: String,
}

impl ServerEncryption {
    /// Generate a fresh ephemeral key pair.
    pub fn generate() -> Self {
        let secret = SecretKey::random(&mut OsRng);
        let der = secret
            .public_key()
            .to_public_key_der()
            .expect("P-384 SPKI always encodes")
            .as_bytes()
            .to_vec();
        let public_key = base64_encode(&der);
        Self { secret, public_key }
    }

    /// Base64 (SPKI DER) public key sent to the client.
    pub fn public_key(&self) -> &str {
        &self.public_key
    }

    /// Derive the connection ciphers from the client's identity public key.
    pub fn complete(&self, client_public_key: &str, salt: &[u8]) -> Option<CipherPair> {
        let der = crate::login::auth::base64_decode_strict(client_public_key)?;
        let client = p384::PublicKey::from_public_key_der(&der).ok()?;
        let shared = diffie_hellman(self.secret.to_nonzero_scalar(), client.as_affine());
        CipherPair::derive(shared.raw_secret_bytes(), salt)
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

/// Standard base64 with padding (keys on the wire).
pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(STANDARD_ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(STANDARD_ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(STANDARD_ALPHABET[(n >> 6) as usize & 63] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(STANDARD_ALPHABET[n as usize & 63] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecdh_derivation_is_symmetric() {
        let server = SecretKey::random(&mut OsRng);
        let client = SecretKey::random(&mut OsRng);
        let salt = [7u8; 16];

        let server_shared =
            diffie_hellman(server.to_nonzero_scalar(), client.public_key().as_affine());
        let client_shared =
            diffie_hellman(client.to_nonzero_scalar(), server.public_key().as_affine());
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
    fn public_key_is_valid_spki() {
        let encryption = ServerEncryption::generate();
        let der = crate::login::auth::base64_decode_strict(encryption.public_key())
            .expect("public key is base64");
        assert!(p384::PublicKey::from_public_key_der(&der).is_ok());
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
        assert!(encryption.complete(&client_b64, &[1u8; 16]).is_some());
        assert!(encryption.complete("not base64!!", &[1u8; 16]).is_none());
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
        assert_eq!(base64_encode(&[]), "");
    }
}
