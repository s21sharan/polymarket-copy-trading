//! ClobAuth EIP-712 signing and CLOB API key derivation.
//!
//! Signs ClobAuth messages with a session key's private key and calls
//! Polymarket's POST /auth/api-key to derive CLOB API credentials.

use k256::ecdsa::SigningKey;
use sha3::{Digest, Keccak256};

/// CLOB API credentials returned by Polymarket.
#[derive(Debug, Clone)]
pub struct ClobApiCredentials {
    pub api_key: String,
    pub secret: String,
    pub passphrase: String,
}

/// Sign a ClobAuth EIP-712 message and derive CLOB API credentials
/// from Polymarket's /auth/api-key endpoint.
///
/// # Arguments
/// * `private_key_bytes` - The session key's raw private key (32 bytes)
/// * `session_key_address` - The Ethereum address derived from the session key
/// * `clob_base_url` - Base URL for the CLOB API (e.g., "https://clob.polymarket.com")
pub async fn derive_clob_api_key(
    private_key_bytes: &[u8],
    session_key_address: &str,
    clob_base_url: &str,
) -> Result<ClobApiCredentials, String> {
    let nonce = 0u64;
    let timestamp = chrono::Utc::now().timestamp().to_string();

    // Build the ClobAuth EIP-712 typed data and sign it
    let signature = sign_clob_auth(
        private_key_bytes,
        session_key_address,
        &timestamp,
        nonce,
    )?;

    // Call Polymarket's POST /auth/api-key with L1 headers
    let url = format!("{}/auth/api-key", clob_base_url);

    let client = reqwest::Client::new();
    let response = client
        .post(&url)
        .header("POLY_ADDRESS", session_key_address)
        .header("POLY_SIGNATURE", &signature)
        .header("POLY_TIMESTAMP", &timestamp)
        .header("POLY_NONCE", nonce.to_string())
        .send()
        .await
        .map_err(|e| format!("HTTP request to CLOB failed: {}", e))?;

    let status = response.status().as_u16();
    let body = response
        .text()
        .await
        .map_err(|e| format!("Failed to read CLOB response: {}", e))?;

    if status != 200 {
        return Err(format!(
            "CLOB /auth/api-key returned {}: {}",
            status, body
        ));
    }

    // Parse response: { "apiKey": "...", "secret": "...", "passphrase": "..." }
    let parsed: serde_json::Value = serde_json::from_str(&body)
        .map_err(|e| format!("Failed to parse CLOB response: {} - body: {}", e, body))?;

    let api_key = parsed
        .get("apiKey")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Missing apiKey in CLOB response: {}", body))?
        .to_string();
    let secret = parsed
        .get("secret")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Missing secret in CLOB response: {}", body))?
        .to_string();
    let passphrase = parsed
        .get("passphrase")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Missing passphrase in CLOB response: {}", body))?
        .to_string();

    Ok(ClobApiCredentials {
        api_key,
        secret,
        passphrase,
    })
}

/// Sign a ClobAuth EIP-712 message.
///
/// Domain: { name: "ClobAuthDomain", version: "1", chainId: 137 }
/// ClobAuth: { address, timestamp, nonce, message }
fn sign_clob_auth(
    private_key_bytes: &[u8],
    address: &str,
    timestamp: &str,
    nonce: u64,
) -> Result<String, String> {
    let signing_key = SigningKey::from_bytes(private_key_bytes.into())
        .map_err(|e| format!("Invalid private key: {}", e))?;

    // 1. Build domain separator
    // ClobAuthDomain only has (name, version, chainId) — no verifyingContract
    let domain_type_hash =
        Keccak256::digest(b"EIP712Domain(string name,string version,uint256 chainId)");

    let name_hash = Keccak256::digest(b"ClobAuthDomain");
    let version_hash = Keccak256::digest(b"1");
    let mut chain_id_bytes = [0u8; 32];
    chain_id_bytes[24..].copy_from_slice(&137u64.to_be_bytes()); // Polygon mainnet

    let mut domain_encoded = Vec::new();
    domain_encoded.extend_from_slice(&domain_type_hash);
    domain_encoded.extend_from_slice(&name_hash);
    domain_encoded.extend_from_slice(&version_hash);
    domain_encoded.extend_from_slice(&chain_id_bytes);

    let domain_separator = Keccak256::digest(&domain_encoded);

    // 2. Build struct hash for ClobAuth
    let struct_type_hash = Keccak256::digest(
        b"ClobAuth(address address,string timestamp,uint256 nonce,string message)",
    );

    // Encode address (left-padded to 32 bytes)
    let addr_hex = address.strip_prefix("0x").unwrap_or(address);
    let addr_bytes = hex::decode(addr_hex)
        .map_err(|e| format!("Invalid address hex: {}", e))?;
    let mut addr_encoded = [0u8; 32];
    addr_encoded[12..].copy_from_slice(&addr_bytes);

    // Encode timestamp (as keccak256 of string)
    let timestamp_hash = Keccak256::digest(timestamp.as_bytes());

    // Encode nonce (as uint256)
    let mut nonce_bytes = [0u8; 32];
    nonce_bytes[24..].copy_from_slice(&nonce.to_be_bytes());

    // Encode message (as keccak256 of string)
    let message_hash =
        Keccak256::digest(b"This message attests that I control the given wallet");

    let mut struct_encoded = Vec::new();
    struct_encoded.extend_from_slice(&struct_type_hash);
    struct_encoded.extend_from_slice(&addr_encoded);
    struct_encoded.extend_from_slice(&timestamp_hash);
    struct_encoded.extend_from_slice(&nonce_bytes);
    struct_encoded.extend_from_slice(&message_hash);

    let struct_hash = Keccak256::digest(&struct_encoded);

    // 3. Final EIP-712 hash: keccak256("\x19\x01" || domainSeparator || structHash)
    let mut to_sign = Vec::new();
    to_sign.extend_from_slice(b"\x19\x01");
    to_sign.extend_from_slice(&domain_separator);
    to_sign.extend_from_slice(&struct_hash);

    let digest = Keccak256::digest(&to_sign);

    // 4. Sign with recoverable signature (proper v value)
    use k256::ecdsa::signature::hazmat::PrehashSigner;
    let (signature, recid) = signing_key
        .sign_prehash_recoverable(&digest)
        .map_err(|e| format!("Signing failed: {}", e))?;

    let (r, s) = signature.split_bytes();
    let v = recid.to_byte() + 27; // Ethereum uses 27/28

    Ok(format!("0x{}{}{:02x}", hex::encode(r), hex::encode(s), v))
}
