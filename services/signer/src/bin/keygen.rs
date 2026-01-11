//! Session Key Generator for E2E Testing
//!
//! Generates Ethereum keypairs with encrypted private keys for use in copy trading.
//!
//! Usage:
//!   cargo run -p signer --bin keygen
//!
//! Environment:
//!   ENCRYPTION_KEY - 64 hex chars (32 bytes) for AES-256-GCM encryption
//!                    If not set, generates a random key for you

use k256::ecdsa::SigningKey;
use rand::rngs::OsRng;
use sha3::{Digest, Keccak256};
use std::env;

// Import encryption from signer crate
mod encryption_inline {
    use aes_gcm::{
        aead::{Aead, AeadCore, KeyInit, OsRng},
        Aes256Gcm, Nonce,
    };

    pub fn encrypt_private_key(private_key: &[u8], encryption_key: &[u8]) -> Result<String, String> {
        if encryption_key.len() != 32 {
            return Err(format!(
                "Invalid key length: expected 32 bytes, got {}",
                encryption_key.len()
            ));
        }

        let key = aes_gcm::Key::<Aes256Gcm>::from_slice(encryption_key);
        let cipher = Aes256Gcm::new(key);
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);

        let ciphertext = cipher
            .encrypt(&nonce, private_key)
            .map_err(|e| format!("Encryption failed: {}", e))?;

        let mut combined = nonce.to_vec();
        combined.extend_from_slice(&ciphertext);
        Ok(hex::encode(combined))
    }
}

fn main() {
    println!("=== Session Key Generator for E2E Testing ===\n");

    // Get or generate encryption key
    let encryption_key = match env::var("ENCRYPTION_KEY") {
        Ok(key_hex) => {
            let key_bytes = hex::decode(&key_hex).expect("ENCRYPTION_KEY must be valid hex");
            if key_bytes.len() != 32 {
                panic!("ENCRYPTION_KEY must be 64 hex chars (32 bytes)");
            }
            println!("Using ENCRYPTION_KEY from environment\n");
            key_bytes
        }
        Err(_) => {
            let key: [u8; 32] = rand::random();
            println!("Generated ENCRYPTION_KEY (save this!):");
            println!("export ENCRYPTION_KEY={}\n", hex::encode(&key));
            key.to_vec()
        }
    };

    // Generate keys for Follower A
    println!("### Follower A Session Key ###");
    let (addr_a, encrypted_a) = generate_keypair("follower_a", &encryption_key);
    println!();

    // Generate keys for Follower B
    println!("### Follower B Session Key ###");
    let (addr_b, encrypted_b) = generate_keypair("follower_b", &encryption_key);
    println!();

    // Print SQL for copy/paste
    println!("=== SQL Insert Statements ===\n");
    println!("-- Session Key for Follower A");
    println!(
        r#"UPDATE session_keys SET
  public_key = '{}',
  private_key_encrypted = '{}'
WHERE id = 'd1111111-1111-1111-1111-111111111111';"#,
        addr_a, encrypted_a
    );
    println!();
    println!("-- Session Key for Follower B");
    println!(
        r#"UPDATE session_keys SET
  public_key = '{}',
  private_key_encrypted = '{}'
WHERE id = 'd2222222-2222-2222-2222-222222222222';"#,
        addr_b, encrypted_b
    );
    println!();

    println!("=== Add to .env ===");
    println!("ENCRYPTION_KEY={}", hex::encode(&encryption_key));
}

fn generate_keypair(name: &str, encryption_key: &[u8]) -> (String, String) {
    // Generate random signing key
    let signing_key = SigningKey::random(&mut OsRng);

    // Get private key as bytes
    let private_key_bytes = signing_key.to_bytes();
    let private_key_hex = hex::encode(&private_key_bytes);

    // Get public key and derive Ethereum address
    let verifying_key = signing_key.verifying_key();
    let public_key_point = verifying_key.to_encoded_point(false);
    let public_key_bytes = public_key_point.as_bytes();

    // Remove the 0x04 prefix (uncompressed point marker)
    let public_key_no_prefix = &public_key_bytes[1..];

    // Keccak256 hash and take last 20 bytes for Ethereum address
    let hash = Keccak256::digest(public_key_no_prefix);
    let address = format!("0x{}", hex::encode(&hash[12..]));

    // Encrypt the private key
    let encrypted =
        encryption_inline::encrypt_private_key(&private_key_bytes, encryption_key).unwrap();

    println!("Name:              {}", name);
    println!("Address:           {}", address);
    println!("Private Key (raw): 0x{}", private_key_hex);
    println!("Encrypted Key:     {}...", &encrypted[..40]);
    println!("Key Handle:        sk_{}", name);

    (address, encrypted)
}
