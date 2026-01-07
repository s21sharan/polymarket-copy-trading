//! Encryption utilities for private key storage.

use aes_gcm::{
    aead::{Aead, AeadCore, KeyInit, OsRng},
    Aes256Gcm, Nonce,
};
use hex;
use thiserror::Error;

/// Encryption key length (32 bytes for AES-256).
const KEY_LENGTH: usize = 32;

/// Error types for encryption operations.
#[derive(Debug, Error)]
pub enum EncryptionError {
    #[error("Encryption failed: {0}")]
    EncryptionFailed(String),
    #[error("Decryption failed: {0}")]
    DecryptionFailed(String),
    #[error("Invalid key length: expected {0} bytes, got {1}")]
    InvalidKeyLength(usize, usize),
    #[error("Invalid encrypted data format")]
    InvalidFormat,
}

/// Encrypt a private key using AES-256-GCM.
///
/// Returns a hex-encoded string containing: nonce (12 bytes) + ciphertext
pub fn encrypt_private_key(
    private_key: &[u8],
    encryption_key: &[u8],
) -> Result<String, EncryptionError> {
    if encryption_key.len() != KEY_LENGTH {
        return Err(EncryptionError::InvalidKeyLength(
            KEY_LENGTH,
            encryption_key.len(),
        ));
    }

    let key = aes_gcm::Key::<Aes256Gcm>::from_slice(encryption_key);
    let cipher = Aes256Gcm::new(key);
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);

    let ciphertext = cipher
        .encrypt(&nonce, private_key)
        .map_err(|e| EncryptionError::EncryptionFailed(e.to_string()))?;

    // Combine nonce + ciphertext and encode as hex
    let mut combined = nonce.to_vec();
    combined.extend_from_slice(&ciphertext);
    Ok(hex::encode(combined))
}

/// Decrypt a private key using AES-256-GCM.
///
/// Expects a hex-encoded string containing: nonce (12 bytes) + ciphertext
pub fn decrypt_private_key(
    encrypted: &str,
    encryption_key: &[u8],
) -> Result<Vec<u8>, EncryptionError> {
    if encryption_key.len() != KEY_LENGTH {
        return Err(EncryptionError::InvalidKeyLength(
            KEY_LENGTH,
            encryption_key.len(),
        ));
    }

    let combined = hex::decode(encrypted)
        .map_err(|e| EncryptionError::DecryptionFailed(format!("Invalid hex: {}", e)))?;

    if combined.len() < 12 {
        return Err(EncryptionError::InvalidFormat);
    }

    let (nonce_bytes, ciphertext) = combined.split_at(12);
    let nonce = Nonce::from_slice(nonce_bytes);
    let key = aes_gcm::Key::<Aes256Gcm>::from_slice(encryption_key);
    let cipher = Aes256Gcm::new(key);

    let plaintext = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|e| EncryptionError::DecryptionFailed(e.to_string()))?;

    Ok(plaintext)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encrypt_decrypt_roundtrip() {
        let private_key = b"test private key data 32 bytes!!";
        let encryption_key = b"01234567890123456789012345678901"; // 32 bytes

        let encrypted = encrypt_private_key(private_key, encryption_key).unwrap();
        let decrypted = decrypt_private_key(&encrypted, encryption_key).unwrap();

        assert_eq!(private_key, decrypted.as_slice());
    }

    #[test]
    fn test_encrypt_decrypt_different_keys() {
        let private_key = b"test private key data 32 bytes!!";
        let encryption_key1 = b"01234567890123456789012345678901";
        let encryption_key2 = b"98765432109876543210987654321098";

        let encrypted = encrypt_private_key(private_key, encryption_key1).unwrap();
        let result = decrypt_private_key(&encrypted, encryption_key2);

        assert!(result.is_err());
    }

    #[test]
    fn test_invalid_key_length() {
        let private_key = b"test";
        let short_key = b"short"; // Too short

        let result = encrypt_private_key(private_key, short_key);
        assert!(result.is_err());
        match result.unwrap_err() {
            EncryptionError::InvalidKeyLength(32, 5) => {}
            e => panic!("Expected InvalidKeyLength(32, 5), got: {:?}", e),
        }
    }
}

