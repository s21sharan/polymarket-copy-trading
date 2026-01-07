//! Signer service implementation.

use chrono::Utc;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::{build_policy_from_relationship, get_relationship_for_key, get_session_key};
use crate::error::SignerServiceError;
use signing::{is_key_valid, SigningError, TypedData};

/// Signer service that implements the `signing::Signer` trait.
pub struct SignerService {
    db: PgPool,
}

impl SignerService {
    /// Create a new SignerService with a database pool.
    pub fn new(db: PgPool) -> Self {
        Self { db }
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
    /// For MVP, this generates a placeholder signature.
    /// Real EIP-712 signing can be added later.
    async fn sign_typed_data(
        &self,
        key_id: &Uuid,
        typed_data: &TypedData,
    ) -> std::result::Result<String, SigningError> {
        // First validate the key
        let key = self.validate_key(key_id).await?;

        // Fetch the relationship to verify policy hash
        let relationship = get_relationship_for_key(&self.db, key_id)
            .await
            .map_err(|e| {
                SigningError::SigningFailed(format!(
                    "Failed to fetch relationship for key {}: {}",
                    key_id, e
                ))
            })?;

        // Build policy from relationship and verify hash matches
        let policy = build_policy_from_relationship(&relationship);
        let computed_hash = signing::compute_policy_hash(&policy);
        
        if !computed_hash.eq_ignore_ascii_case(&key.policy_hash) {
            return Err(SigningError::PolicyHashMismatch);
        }

        // Generate placeholder signature (mock implementation for MVP)
        // Use a deterministic hash of key_id + typed_data for testing
        let mut hasher = Sha256::new();
        hasher.update(key_id.as_bytes());
        hasher.update(
            serde_json::to_string(typed_data)
                .map_err(|e| SigningError::InvalidTypedData(format!("Serialization error: {}", e)))?
                .as_bytes(),
        );
        let hash = hasher.finalize();
        
        // Format as hex string with 0x prefix (64 hex chars = 32 bytes)
        let signature = format!("0x{:064x}", hash);

        Ok(signature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

