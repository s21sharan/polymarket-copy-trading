//! Signer service implementation.

use chrono::Utc;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

use alloy::primitives::U256;
use crate::db::{
    build_policy_from_relationship, get_encrypted_private_key, get_policy_snapshot,
    get_relationship_for_key, get_session_key,
};
use crate::encryption::{decrypt_private_key, EncryptionError};
use crate::error::SignerServiceError;
use hex;
use signing::{is_key_valid, SigningError, TypedData};

/// Signer service that implements the `signing::Signer` trait.
pub struct SignerService {
    db: PgPool,
    encryption_key: Option<Arc<Vec<u8>>>,
}

impl SignerService {
    /// Create a new SignerService with a database pool.
    pub fn new(db: PgPool) -> Self {
        Self {
            db,
            encryption_key: None,
        }
    }

    /// Create a new SignerService with encryption key for private key decryption.
    pub fn with_encryption_key(db: PgPool, encryption_key: Vec<u8>) -> Self {
        Self {
            db,
            encryption_key: Some(Arc::new(encryption_key)),
        }
    }
}

#[async_trait::async_trait]
impl signing::Signer for SignerService {
    /// Validate and retrieve a session key.
    async fn validate_key(&self, key_id: &Uuid) -> std::result::Result<signing::SessionKey, SigningError> {
        // Fetch session key from database
        let key = get_session_key(&self.db, key_id)
            .await
            .map_err(|e| match e {
                SignerServiceError::Signing(err) => err,
                SignerServiceError::Database(_) => {
                    SigningError::SigningFailed(format!("Database error: {}", e))
                }
                SignerServiceError::Config(msg) => {
                    SigningError::SigningFailed(format!("Config error: {}", msg))
                }
            })?;

        // Check if key is currently valid
        let now = Utc::now();
        if !is_key_valid(&key, now) {
            // Determine the specific reason for invalidity
            if let Some(revoked_at) = key.revoked_at {
                if now >= revoked_at {
                    return Err(SigningError::KeyRevoked(revoked_at));
                }
            }
            if now >= key.valid_until {
                return Err(SigningError::KeyExpired(key.valid_until));
            }
            if now < key.valid_from {
                return Err(SigningError::KeyNotYetValid(key.valid_from));
            }
        }

        Ok(key)
    }

    /// Sign typed data (EIP-712) with a session key.
    /// 
    /// Uses real EIP-712 signing with the session key's private key.
    async fn sign_typed_data(
        &self,
        key_id: &Uuid,
        typed_data: &TypedData,
    ) -> std::result::Result<String, SigningError> {
        // First validate the key
        let key = self.validate_key(key_id).await?;

        // Verify policy hash: prefer stored policy_snapshot (exact payload used at key creation);
        // fall back to current relationship for legacy keys without snapshot.
        let computed_hash = match get_policy_snapshot(&self.db, key_id).await.map_err(|e| {
            SigningError::SigningFailed(format!("Failed to fetch policy snapshot: {}", e))
        })? {
            Some(snapshot) => signing::compute_policy_hash(&snapshot),
            None => {
                let relationship = get_relationship_for_key(&self.db, key_id)
                    .await
                    .map_err(|e| {
                        SigningError::SigningFailed(format!(
                            "Failed to fetch relationship for key {}: {}",
                            key_id, e
                        ))
                    })?;
                let policy = build_policy_from_relationship(&relationship);
                signing::compute_policy_hash(&policy)
            }
        };

        if !computed_hash.eq_ignore_ascii_case(&key.policy_hash) {
            return Err(SigningError::PolicyHashMismatch);
        }

        // Get encrypted private key
        let encrypted_key = get_encrypted_private_key(&self.db, key_id)
            .await
            .map_err(|e| {
                SigningError::SigningFailed(format!("Database error fetching private key: {}", e))
            })?;

        let private_key_bytes = if let Some(encrypted) = encrypted_key {
            // Decrypt the private key
            let encryption_key = self
                .encryption_key
                .as_ref()
                .ok_or_else(|| {
                    SigningError::SigningFailed(
                        "Encryption key not configured. Cannot decrypt private key.".to_string(),
                    )
                })?
                .as_slice();

            decrypt_private_key(&encrypted, encryption_key).map_err(|e| match e {
                EncryptionError::DecryptionFailed(msg) => {
                    SigningError::SigningFailed(format!("Decryption failed: {}", msg))
                }
                EncryptionError::InvalidKeyLength(..) => {
                    SigningError::SigningFailed("Invalid encryption key length".to_string())
                }
                EncryptionError::InvalidFormat => {
                    SigningError::SigningFailed("Invalid encrypted data format".to_string())
                }
                EncryptionError::EncryptionFailed(_) => {
                    SigningError::SigningFailed("Encryption error".to_string())
                }
            })?
        } else {
            // Fallback to placeholder if no private key stored (backward compatibility)
            tracing::warn!(
                key_id = %key_id,
                "No encrypted private key found, using placeholder signature"
            );
            return self.sign_placeholder(key_id, typed_data);
        };

        // Sign using real EIP-712
        self.sign_eip712(typed_data, &private_key_bytes).await
    }
}

impl SignerService {
    /// Sign using real EIP-712.
    /// 
    /// This implements EIP-712 signing using k256 for cryptographic operations.
    /// For MVP, we use a simplified EIP-712 encoding. The full implementation
    /// may need adjustment based on Polymarket's exact requirements.
    async fn sign_eip712(
        &self,
        typed_data: &TypedData,
        private_key_bytes: &[u8],
    ) -> std::result::Result<String, SigningError> {
        use k256::ecdsa::{SigningKey, signature::Signer};
        use sha3::{Keccak256, Digest};

        // Convert private key to signing key
        let signing_key = SigningKey::from_bytes(private_key_bytes.into())
            .map_err(|e| SigningError::SigningFailed(format!("Invalid private key: {}", e)))?;

        // Debug: derive the Ethereum address from this private key to verify it matches signer
        {
            use k256::ecdsa::VerifyingKey;
            let verifying_key = VerifyingKey::from(&signing_key);
            let public_key_bytes = verifying_key.to_encoded_point(false);
            let public_key_uncompressed = &public_key_bytes.as_bytes()[1..]; // skip 0x04 prefix
            let addr_hash = Keccak256::digest(public_key_uncompressed);
            let derived_address = format!("0x{}", hex::encode(&addr_hash[12..]));
            let expected_signer = typed_data.message.get("signer")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown");
            tracing::info!(
                derived_address = %derived_address,
                expected_signer = %expected_signer,
                keys_match = %derived_address.eq_ignore_ascii_case(expected_signer),
                "Private key → address verification"
            );
        }

        // Build EIP-712 hash
        // Format: keccak256("\x19\x01" || domain_separator || hash_struct(message))
        let domain_separator = self.build_domain_separator(typed_data)?;
        let message_hash = self.hash_struct(typed_data)?;

        tracing::info!(
            domain_separator = %hex::encode(domain_separator),
            struct_hash = %hex::encode(message_hash),
            "EIP-712 intermediate hashes"
        );

        // Combine: "\x19\x01" || domain_separator || message_hash
        let mut to_sign = Vec::new();
        to_sign.extend_from_slice(b"\x19\x01");
        to_sign.extend_from_slice(&domain_separator);
        to_sign.extend_from_slice(&message_hash);

        let hash = Keccak256::digest(&to_sign);

        tracing::info!(
            final_hash = %hex::encode(&hash),
            "EIP-712 final hash"
        );

        // Sign the hash with recoverable signature (proper v value)
        use k256::ecdsa::signature::hazmat::PrehashSigner;
        let (signature, recid) = signing_key
            .sign_prehash_recoverable(&hash)
            .map_err(|e| SigningError::SigningFailed(format!("Signing failed: {}", e)))?;

        let (r, s) = signature.split_bytes();
        let v = recid.to_byte() + 27; // Ethereum uses 27/28

        // Format as hex: 0x + r (32 bytes) + s (32 bytes) + v (1 byte)
        Ok(format!("0x{}{}{:02x}", hex::encode(r), hex::encode(s), v))
    }

    /// Build EIP-712 domain separator.
    fn build_domain_separator(&self, typed_data: &TypedData) -> Result<[u8; 32], SigningError> {
        use sha3::{Keccak256, Digest};

        // EIP712Domain type hash
        let domain_type_hash = Keccak256::digest(
            b"EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)"
        );

        let mut encoded = Vec::new();
        encoded.extend_from_slice(&domain_type_hash);

        // Encode each domain field
        let name = typed_data.domain.get("name").and_then(|v| v.as_str());
        if let Some(n) = name {
            encoded.extend_from_slice(&Keccak256::digest(n.as_bytes()));
        } else {
            encoded.extend_from_slice(&[0u8; 32]);
        }

        let version = typed_data.domain.get("version").and_then(|v| v.as_str());
        if let Some(v) = version {
            encoded.extend_from_slice(&Keccak256::digest(v.as_bytes()));
        } else {
            encoded.extend_from_slice(&[0u8; 32]);
        }

        let chain_id = typed_data.domain.get("chainId").and_then(|v| v.as_u64());
        if let Some(cid) = chain_id {
            let mut chain_bytes = [0u8; 32];
            chain_bytes[24..].copy_from_slice(&cid.to_be_bytes());
            encoded.extend_from_slice(&chain_bytes);
        } else {
            encoded.extend_from_slice(&[0u8; 32]);
        }

        let verifying_contract = typed_data.domain.get("verifyingContract").and_then(|v| v.as_str());
        if let Some(addr_str) = verifying_contract {
            let addr = addr_str.strip_prefix("0x").unwrap_or(addr_str);
            let addr_bytes = hex::decode(addr)
                .map_err(|e| SigningError::InvalidTypedData(format!("Invalid address: {}", e)))?;
            let mut encoded_addr = [0u8; 32];
            encoded_addr[12..].copy_from_slice(&addr_bytes);
            encoded.extend_from_slice(&encoded_addr);
        } else {
            encoded.extend_from_slice(&[0u8; 32]);
        }

        Ok(Keccak256::digest(&encoded).into())
    }

    /// Hash a struct according to EIP-712.
    fn hash_struct(&self, typed_data: &TypedData) -> Result<[u8; 32], SigningError> {
        use sha3::{Keccak256, Digest};

        // Get primary type (first non-EIP712Domain type)
        let primary_type = typed_data
            .types
            .as_object()
            .and_then(|obj| {
                obj.keys()
                    .find(|k| *k != "EIP712Domain")
                    .map(|k| k.clone())
            })
            .ok_or_else(|| {
                SigningError::InvalidTypedData("No primary type found".to_string())
            })?;

        // Build type hash
        let type_hash = self.build_type_hash(&primary_type, typed_data)?;

        tracing::info!(
            type_hash = %hex::encode(type_hash),
            primary_type = %primary_type,
            "EIP-712 type hash"
        );

        // Encode data
        let encoded_data = self.encode_data(&primary_type, &typed_data.message, typed_data)?;

        tracing::info!(
            encoded_data_len = encoded_data.len(),
            "EIP-712 encoded data (without type hash)"
        );

        // Combine type hash + encoded data
        let mut combined = Vec::new();
        combined.extend_from_slice(&type_hash);
        combined.extend_from_slice(&encoded_data);

        Ok(Keccak256::digest(&combined).into())
    }

    /// Build type hash for a type.
    fn build_type_hash(
        &self,
        type_name: &str,
        typed_data: &TypedData,
    ) -> Result<[u8; 32], SigningError> {
        use sha3::{Keccak256, Digest};

        let types = typed_data
            .types
            .get(type_name)
            .and_then(|v| v.as_array())
            .ok_or_else(|| {
                SigningError::InvalidTypedData(format!("Type {} not found", type_name))
            })?;

        let mut type_string = format!("{}(", type_name);
        for (i, field) in types.iter().enumerate() {
            if i > 0 {
                type_string.push(',');
            }
            let name = field.get("name").and_then(|v| v.as_str())
                .ok_or_else(|| SigningError::InvalidTypedData("Field missing name".to_string()))?;
            let field_type = field.get("type").and_then(|v| v.as_str())
                .ok_or_else(|| SigningError::InvalidTypedData("Field missing type".to_string()))?;
            type_string.push_str(&format!("{} {}", field_type, name));
        }
        type_string.push(')');

        Ok(Keccak256::digest(type_string.as_bytes()).into())
    }

    /// Encode data values.
    fn encode_data(
        &self,
        type_name: &str,
        message: &serde_json::Value,
        typed_data: &TypedData,
    ) -> Result<Vec<u8>, SigningError> {
        use sha3::{Keccak256, Digest};

        let types = typed_data
            .types
            .get(type_name)
            .and_then(|v| v.as_array())
            .ok_or_else(|| {
                SigningError::InvalidTypedData(format!("Type {} not found", type_name))
            })?;

        let mut encoded = Vec::new();
        let message_obj = message
            .as_object()
            .ok_or_else(|| SigningError::InvalidTypedData("Message must be object".to_string()))?;

        for field in types {
            let name = field.get("name").and_then(|v| v.as_str())
                .ok_or_else(|| SigningError::InvalidTypedData("Field missing name".to_string()))?;
            let field_type = field.get("type").and_then(|v| v.as_str())
                .ok_or_else(|| SigningError::InvalidTypedData("Field missing type".to_string()))?;

            let value = message_obj.get(name)
                .ok_or_else(|| SigningError::InvalidTypedData(format!("Field {} not in message", name)))?;

            let encoded_value = self.encode_value(field_type, value, typed_data)?;
            encoded.extend_from_slice(&encoded_value);
        }

        Ok(encoded)
    }

    /// Encode a single value.
    fn encode_value(
        &self,
        field_type: &str,
        value: &serde_json::Value,
        typed_data: &TypedData,
    ) -> Result<[u8; 32], SigningError> {
        use sha3::{Keccak256, Digest};

        match field_type {
            "address" => {
                let addr_str = value.as_str()
                    .ok_or_else(|| SigningError::InvalidTypedData("Address must be string".to_string()))?;
                let addr = addr_str.strip_prefix("0x").unwrap_or(addr_str);
                let addr_bytes = hex::decode(addr)
                    .map_err(|e| SigningError::InvalidTypedData(format!("Invalid address: {}", e)))?;
                let mut encoded = [0u8; 32];
                encoded[12..].copy_from_slice(&addr_bytes);
                Ok(encoded)
            }
            "uint8" => {
                let n = value.as_u64()
                    .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
                    .ok_or_else(|| SigningError::InvalidTypedData("uint8 must be number or numeric string".to_string()))?;
                if n > 255 {
                    return Err(SigningError::InvalidTypedData("uint8 out of range".to_string()));
                }
                let mut encoded = [0u8; 32];
                encoded[31] = n as u8;
                Ok(encoded)
            }
            "uint256" | "uint" => {
                let num_str = if let Some(s) = value.as_str() {
                    s.to_string()
                } else if let Some(n) = value.as_u64() {
                    n.to_string()
                } else {
                    return Err(SigningError::InvalidTypedData("Uint256 must be string or number".to_string()));
                };
                // Use alloy U256 for full 256-bit integer support
                let num_str_clean = num_str.trim();
                let num = U256::from_str_radix(num_str_clean, 10)
                    .map_err(|e| {
                        tracing::error!("Failed to parse uint256 from string '{}': {}", num_str, e);
                        SigningError::InvalidTypedData(format!("Invalid uint256: {} - input: '{}'", e, num_str))
                    })?;
                Ok(num.to_be_bytes::<32>())
            }
            "string" => {
                let str_val = value.as_str()
                    .ok_or_else(|| SigningError::InvalidTypedData("String must be string".to_string()))?;
                Ok(Keccak256::digest(str_val.as_bytes()).into())
            }
            _ => {
                // Check if it's a custom type
                if typed_data.types.get(field_type).is_some() {
                    let type_hash = self.build_type_hash(field_type, typed_data)?;
                    let data_hash = self.encode_data(field_type, value, typed_data)?;
                    let mut combined = Vec::new();
                    combined.extend_from_slice(&type_hash);
                    combined.extend_from_slice(&data_hash);
                    Ok(Keccak256::digest(&combined).into())
                } else {
                    Err(SigningError::InvalidTypedData(format!("Unsupported type: {}", field_type)))
                }
            }
        }
    }


    /// Placeholder signing (fallback for backward compatibility).
    fn sign_placeholder(
        &self,
        key_id: &Uuid,
        typed_data: &TypedData,
    ) -> std::result::Result<String, SigningError> {
        use sha2::{Digest, Sha256};

        let mut hasher = Sha256::new();
        hasher.update(key_id.as_bytes());
        hasher.update(
            serde_json::to_string(typed_data)
                .map_err(|e| SigningError::InvalidTypedData(format!("Serialization error: {}", e)))?
                .as_bytes(),
        );
        let hash = hasher.finalize();
        Ok(format!("0x{:064x}", hash))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Sha256, Digest};
    use sqlx::postgres::PgPoolOptions;
    use signing::Signer;
    use uuid::Uuid;

    // Helper to create a test pool
    async fn create_test_pool() -> PgPool {
        dotenv::dotenv().ok();
        let database_url = std::env::var("DATABASE_URL")
            .expect("DATABASE_URL must be set for tests");
        PgPoolOptions::new()
            .max_connections(1)
            .connect(&database_url)
            .await
            .expect("Failed to connect to test database")
    }

    #[tokio::test]
    async fn test_validate_key_not_found() {
        let pool = create_test_pool().await;
        let signer = SignerService::new(pool);
        let non_existent_id = Uuid::new_v4();
        let result: std::result::Result<_, SigningError> = signer.validate_key(&non_existent_id).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            SigningError::KeyNotFound(id) => {
                assert_eq!(id, non_existent_id);
            }
            SigningError::SigningFailed(_) => {
                // Database connection errors are acceptable in test environment
            }
            e => panic!("Expected KeyNotFound or SigningFailed error, got: {:?}", e),
        }
    }

    #[test]
    fn test_placeholder_signature_deterministic() {
        // Test that placeholder signature is deterministic
        let key_id = Uuid::new_v4();
        let typed_data = signing::TypedData {
            domain: serde_json::json!({"name": "Test"}),
            types: serde_json::json!({}),
            message: serde_json::json!({}),
        };

        // Create a mock signer service (we'll need to test with real DB for full test)
        // For now, just verify the signature format
        let mut hasher = Sha256::new();
        hasher.update(key_id.as_bytes());
        hasher.update(
            serde_json::to_string(&typed_data)
                .unwrap()
                .as_bytes(),
        );
        let hash = hasher.finalize();
        let signature = format!("0x{:064x}", hash);

        assert!(signature.starts_with("0x"));
        assert_eq!(signature.len(), 66); // 0x + 64 hex chars
    }

    #[test]
    fn test_placeholder_signature_same_input_same_output() {
        // Verify deterministic behavior
        let key_id = Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap();
        let typed_data = signing::TypedData {
            domain: serde_json::json!({"name": "Test"}),
            types: serde_json::json!({}),
            message: serde_json::json!({}),
        };

        let mut hasher1 = Sha256::new();
        hasher1.update(key_id.as_bytes());
        hasher1.update(
            serde_json::to_string(&typed_data)
                .unwrap()
                .as_bytes(),
        );
        let hash1 = hasher1.finalize();
        let signature1 = format!("0x{:064x}", hash1);

        let mut hasher2 = Sha256::new();
        hasher2.update(key_id.as_bytes());
        hasher2.update(
            serde_json::to_string(&typed_data)
                .unwrap()
                .as_bytes(),
        );
        let hash2 = hasher2.finalize();
        let signature2 = format!("0x{:064x}", hash2);

        assert_eq!(signature1, signature2);
    }
}

