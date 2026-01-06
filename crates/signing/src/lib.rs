use async_trait::async_trait;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;

/// Session key - represents an authorized session key for a follower
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionKey {
    pub id: Uuid,
    pub follower_wallet_id: Uuid,
    pub public_key: String,
    pub key_handle: String,
    pub valid_from: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub policy_hash: String,
}

/// Session key policy - defines what a session key is allowed to do
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionKeyPolicy {
    pub max_per_market_usdc: Decimal,
    pub max_total_exposure_usdc: Decimal,
    pub max_daily_loss_usdc: Decimal,
    pub allowed_operations: Vec<String>,
    pub expiry_days: u32,
}

/// Typed data for EIP-712 signing
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedData {
    pub domain: serde_json::Value,
    pub types: serde_json::Value,
    pub message: serde_json::Value,
}

/// Signature type - hex-encoded signature
pub type Signature = String;

/// Signing errors
#[derive(Debug, Error)]
pub enum SigningError {
    #[error("Key not found: {0}")]
    KeyNotFound(Uuid),
    #[error("Key expired: valid until {0}")]
    KeyExpired(DateTime<Utc>),
    #[error("Key revoked at {0}")]
    KeyRevoked(DateTime<Utc>),
    #[error("Key not yet valid: valid from {0}")]
    KeyNotYetValid(DateTime<Utc>),
    #[error("Policy hash mismatch")]
    PolicyHashMismatch,
    #[error("Signing failed: {0}")]
    SigningFailed(String),
    #[error("Invalid typed data: {0}")]
    InvalidTypedData(String),
}

/// Compute policy hash from a session key policy
/// 
/// Uses SHA-256 hash of the serialized policy JSON.
pub fn compute_policy_hash(policy: &SessionKeyPolicy) -> String {
    let json = serde_json::to_string(policy).expect("Policy should be serializable");
    let mut hasher = Sha256::new();
    hasher.update(json.as_bytes());
    format!("0x{:x}", hasher.finalize())
}

/// Validate that a policy hash matches the computed hash of a policy
pub fn validate_policy_hash(policy: &SessionKeyPolicy, hash: &str) -> Result<bool, SigningError> {
    let computed = compute_policy_hash(policy);
    Ok(computed.eq_ignore_ascii_case(hash))
}

/// Signer trait - abstracts over different signing implementations
#[async_trait]
pub trait Signer: Send + Sync {
    /// Sign typed data (EIP-712) with a session key
    async fn sign_typed_data(
        &self,
        key_id: &Uuid,
        typed_data: &TypedData,
    ) -> Result<Signature, SigningError>;

    /// Validate and retrieve a session key
    async fn validate_key(&self, key_id: &Uuid) -> Result<SessionKey, SigningError>;
}

/// Check if a session key is currently valid
pub fn is_key_valid(key: &SessionKey, now: DateTime<Utc>) -> bool {
    // Check if revoked
    if let Some(revoked_at) = key.revoked_at
        && now >= revoked_at
    {
        return false;
    }

    // Check if expired
    if now >= key.valid_until {
        return false;
    }

    // Check if not yet valid
    if now < key.valid_from {
        return false;
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use rust_decimal_macros::dec;

    // Helper to create a default policy
    fn default_policy() -> SessionKeyPolicy {
        SessionKeyPolicy {
            max_per_market_usdc: dec!(100),
            max_total_exposure_usdc: dec!(1000),
            max_daily_loss_usdc: dec!(50),
            allowed_operations: vec!["trade".to_string()],
            expiry_days: 7,
        }
    }

    // Helper to create a default valid key
    fn default_key(now: DateTime<Utc>) -> SessionKey {
        SessionKey {
            id: Uuid::new_v4(),
            follower_wallet_id: Uuid::new_v4(),
            public_key: "0x1234567890abcdef".to_string(),
            key_handle: "handle_123".to_string(),
            valid_from: now - Duration::days(1),
            valid_until: now + Duration::days(6),
            revoked_at: None,
            policy_hash: "0xhash".to_string(),
        }
    }

    // ==================== Policy Hash Tests ====================

    #[test]
    fn test_compute_policy_hash() {
        let policy = default_policy();
        let hash = compute_policy_hash(&policy);
        assert!(hash.starts_with("0x"));
        assert_eq!(hash.len(), 66); // 0x + 64 hex chars
    }

    #[test]
    fn test_compute_policy_hash_deterministic() {
        let policy = default_policy();
        let hash1 = compute_policy_hash(&policy);
        let hash2 = compute_policy_hash(&policy);
        assert_eq!(hash1, hash2);
    }

    #[test]
    fn test_compute_policy_hash_different_policies() {
        let policy1 = default_policy();
        let policy2 = SessionKeyPolicy {
            max_per_market_usdc: dec!(200), // Different value
            ..default_policy()
        };
        let hash1 = compute_policy_hash(&policy1);
        let hash2 = compute_policy_hash(&policy2);
        assert_ne!(hash1, hash2);
    }

    #[test]
    fn test_compute_policy_hash_different_exposure() {
        let policy1 = default_policy();
        let policy2 = SessionKeyPolicy {
            max_total_exposure_usdc: dec!(2000),
            ..default_policy()
        };
        assert_ne!(compute_policy_hash(&policy1), compute_policy_hash(&policy2));
    }

    #[test]
    fn test_compute_policy_hash_different_loss_limit() {
        let policy1 = default_policy();
        let policy2 = SessionKeyPolicy {
            max_daily_loss_usdc: dec!(100),
            ..default_policy()
        };
        assert_ne!(compute_policy_hash(&policy1), compute_policy_hash(&policy2));
    }

    #[test]
    fn test_compute_policy_hash_different_operations() {
        let policy1 = default_policy();
        let policy2 = SessionKeyPolicy {
            allowed_operations: vec!["trade".to_string(), "withdraw".to_string()],
            ..default_policy()
        };
        assert_ne!(compute_policy_hash(&policy1), compute_policy_hash(&policy2));
    }

    #[test]
    fn test_compute_policy_hash_different_expiry() {
        let policy1 = default_policy();
        let policy2 = SessionKeyPolicy {
            expiry_days: 14,
            ..default_policy()
        };
        assert_ne!(compute_policy_hash(&policy1), compute_policy_hash(&policy2));
    }

    #[test]
    fn test_compute_policy_hash_empty_operations() {
        let policy = SessionKeyPolicy {
            allowed_operations: vec![],
            ..default_policy()
        };
        let hash = compute_policy_hash(&policy);
        assert!(hash.starts_with("0x"));
        assert_eq!(hash.len(), 66);
    }

    #[test]
    fn test_compute_policy_hash_zero_values() {
        let policy = SessionKeyPolicy {
            max_per_market_usdc: dec!(0),
            max_total_exposure_usdc: dec!(0),
            max_daily_loss_usdc: dec!(0),
            allowed_operations: vec![],
            expiry_days: 0,
        };
        let hash = compute_policy_hash(&policy);
        assert!(hash.starts_with("0x"));
        assert_eq!(hash.len(), 66);
    }

    #[test]
    fn test_validate_policy_hash() {
        let policy = default_policy();
        let hash = compute_policy_hash(&policy);
        assert!(validate_policy_hash(&policy, &hash).unwrap());
        assert!(!validate_policy_hash(&policy, "0xinvalid").unwrap());
    }

    #[test]
    fn test_validate_policy_hash_case_insensitive() {
        let policy = default_policy();
        let hash = compute_policy_hash(&policy);
        let upper_hash = hash.to_uppercase();
        let lower_hash = hash.to_lowercase();

        assert!(validate_policy_hash(&policy, &upper_hash).unwrap());
        assert!(validate_policy_hash(&policy, &lower_hash).unwrap());
    }

    #[test]
    fn test_validate_policy_hash_wrong_policy() {
        let policy1 = default_policy();
        let policy2 = SessionKeyPolicy {
            max_per_market_usdc: dec!(200),
            ..default_policy()
        };
        let hash1 = compute_policy_hash(&policy1);
        assert!(!validate_policy_hash(&policy2, &hash1).unwrap());
    }

    // ==================== Key Validity Tests ====================

    #[test]
    fn test_is_key_valid() {
        let now = Utc::now();
        let key = default_key(now);
        assert!(is_key_valid(&key, now));
    }

    #[test]
    fn test_is_key_valid_expired() {
        let now = Utc::now();
        let expired_key = SessionKey {
            valid_until: now - Duration::days(1),
            ..default_key(now)
        };
        assert!(!is_key_valid(&expired_key, now));
    }

    #[test]
    fn test_is_key_valid_expired_just_now() {
        let now = Utc::now();
        let expired_key = SessionKey {
            valid_until: now, // Exactly now - should be expired
            ..default_key(now)
        };
        assert!(!is_key_valid(&expired_key, now));
    }

    #[test]
    fn test_is_key_valid_expires_in_one_second() {
        let now = Utc::now();
        let key = SessionKey {
            valid_until: now + Duration::seconds(1),
            ..default_key(now)
        };
        assert!(is_key_valid(&key, now));
    }

    #[test]
    fn test_is_key_valid_revoked() {
        let now = Utc::now();
        let revoked_key = SessionKey {
            revoked_at: Some(now - Duration::hours(1)),
            ..default_key(now)
        };
        assert!(!is_key_valid(&revoked_key, now));
    }

    #[test]
    fn test_is_key_valid_revoked_exactly_now() {
        let now = Utc::now();
        let revoked_key = SessionKey {
            revoked_at: Some(now), // Revoked exactly now
            ..default_key(now)
        };
        assert!(!is_key_valid(&revoked_key, now));
    }

    #[test]
    fn test_is_key_valid_revoked_in_future() {
        // Key is scheduled to be revoked in the future - should still be valid
        let now = Utc::now();
        let key = SessionKey {
            revoked_at: Some(now + Duration::hours(1)),
            ..default_key(now)
        };
        assert!(is_key_valid(&key, now));
    }

    #[test]
    fn test_is_key_valid_not_yet_valid() {
        let now = Utc::now();
        let future_key = SessionKey {
            valid_from: now + Duration::days(1),
            valid_until: now + Duration::days(8),
            ..default_key(now)
        };
        assert!(!is_key_valid(&future_key, now));
    }

    #[test]
    fn test_is_key_valid_starts_exactly_now() {
        let now = Utc::now();
        let key = SessionKey {
            valid_from: now, // Starts exactly now - should be valid
            valid_until: now + Duration::days(7),
            ..default_key(now)
        };
        assert!(is_key_valid(&key, now));
    }

    #[test]
    fn test_is_key_valid_starts_in_one_second() {
        let now = Utc::now();
        let key = SessionKey {
            valid_from: now + Duration::seconds(1),
            valid_until: now + Duration::days(7),
            ..default_key(now)
        };
        assert!(!is_key_valid(&key, now));
    }

    #[test]
    fn test_is_key_valid_zero_duration() {
        // Key with valid_from == valid_until (instant expiry)
        let now = Utc::now();
        let key = SessionKey {
            valid_from: now - Duration::seconds(1),
            valid_until: now - Duration::seconds(1),
            ..default_key(now)
        };
        assert!(!is_key_valid(&key, now));
    }

    #[test]
    fn test_is_key_valid_long_duration() {
        let now = Utc::now();
        let key = SessionKey {
            valid_from: now - Duration::days(365),
            valid_until: now + Duration::days(365),
            ..default_key(now)
        };
        assert!(is_key_valid(&key, now));
    }

    // ==================== Serialization Tests ====================

    #[test]
    fn test_session_key_serialization() {
        let now = Utc::now();
        let key = default_key(now);
        let json = serde_json::to_string(&key).unwrap();
        let deserialized: SessionKey = serde_json::from_str(&json).unwrap();

        assert_eq!(key.id, deserialized.id);
        assert_eq!(key.follower_wallet_id, deserialized.follower_wallet_id);
        assert_eq!(key.public_key, deserialized.public_key);
        assert_eq!(key.key_handle, deserialized.key_handle);
        assert_eq!(key.policy_hash, deserialized.policy_hash);
    }

    #[test]
    fn test_session_key_policy_serialization() {
        let policy = default_policy();
        let json = serde_json::to_string(&policy).unwrap();
        let deserialized: SessionKeyPolicy = serde_json::from_str(&json).unwrap();

        assert_eq!(policy.max_per_market_usdc, deserialized.max_per_market_usdc);
        assert_eq!(policy.max_total_exposure_usdc, deserialized.max_total_exposure_usdc);
        assert_eq!(policy.max_daily_loss_usdc, deserialized.max_daily_loss_usdc);
        assert_eq!(policy.allowed_operations, deserialized.allowed_operations);
        assert_eq!(policy.expiry_days, deserialized.expiry_days);
    }

    #[test]
    fn test_typed_data_serialization() {
        let typed_data = TypedData {
            domain: serde_json::json!({
                "name": "Polymarket",
                "version": "1",
                "chainId": 137
            }),
            types: serde_json::json!({
                "Order": [
                    {"name": "maker", "type": "address"},
                    {"name": "amount", "type": "uint256"}
                ]
            }),
            message: serde_json::json!({
                "maker": "0x1234567890123456789012345678901234567890",
                "amount": "1000000"
            }),
        };

        let json = serde_json::to_string(&typed_data).unwrap();
        let deserialized: TypedData = serde_json::from_str(&json).unwrap();

        assert_eq!(typed_data.domain, deserialized.domain);
        assert_eq!(typed_data.types, deserialized.types);
        assert_eq!(typed_data.message, deserialized.message);
    }

    #[test]
    fn test_session_key_with_revoked_at_serialization() {
        let now = Utc::now();
        let key = SessionKey {
            revoked_at: Some(now),
            ..default_key(now)
        };

        let json = serde_json::to_string(&key).unwrap();
        let deserialized: SessionKey = serde_json::from_str(&json).unwrap();

        assert!(deserialized.revoked_at.is_some());
    }

    #[test]
    fn test_session_key_without_revoked_at_serialization() {
        let now = Utc::now();
        let key = SessionKey {
            revoked_at: None,
            ..default_key(now)
        };

        let json = serde_json::to_string(&key).unwrap();
        let deserialized: SessionKey = serde_json::from_str(&json).unwrap();

        assert!(deserialized.revoked_at.is_none());
    }

    // ==================== Error Display Tests ====================

    #[test]
    fn test_signing_error_key_not_found() {
        let id = Uuid::new_v4();
        let error = SigningError::KeyNotFound(id);
        let msg = error.to_string();
        assert!(msg.contains("Key not found"));
        assert!(msg.contains(&id.to_string()));
    }

    #[test]
    fn test_signing_error_key_expired() {
        let now = Utc::now();
        let error = SigningError::KeyExpired(now);
        let msg = error.to_string();
        assert!(msg.contains("Key expired"));
    }

    #[test]
    fn test_signing_error_key_revoked() {
        let now = Utc::now();
        let error = SigningError::KeyRevoked(now);
        let msg = error.to_string();
        assert!(msg.contains("Key revoked"));
    }

    #[test]
    fn test_signing_error_key_not_yet_valid() {
        let now = Utc::now();
        let error = SigningError::KeyNotYetValid(now);
        let msg = error.to_string();
        assert!(msg.contains("Key not yet valid"));
    }

    #[test]
    fn test_signing_error_policy_hash_mismatch() {
        let error = SigningError::PolicyHashMismatch;
        let msg = error.to_string();
        assert!(msg.contains("Policy hash mismatch"));
    }

    #[test]
    fn test_signing_error_signing_failed() {
        let error = SigningError::SigningFailed("connection timeout".to_string());
        let msg = error.to_string();
        assert!(msg.contains("Signing failed"));
        assert!(msg.contains("connection timeout"));
    }

    #[test]
    fn test_signing_error_invalid_typed_data() {
        let error = SigningError::InvalidTypedData("missing domain".to_string());
        let msg = error.to_string();
        assert!(msg.contains("Invalid typed data"));
        assert!(msg.contains("missing domain"));
    }

    // ==================== Policy Edge Cases ====================

    #[test]
    fn test_policy_with_large_values() {
        let policy = SessionKeyPolicy {
            max_per_market_usdc: dec!(1000000000), // 1 billion
            max_total_exposure_usdc: dec!(10000000000), // 10 billion
            max_daily_loss_usdc: dec!(100000000), // 100 million
            allowed_operations: vec!["trade".to_string()],
            expiry_days: 365,
        };

        let hash = compute_policy_hash(&policy);
        assert!(hash.starts_with("0x"));
        assert_eq!(hash.len(), 66);

        // Should round-trip correctly
        let json = serde_json::to_string(&policy).unwrap();
        let deserialized: SessionKeyPolicy = serde_json::from_str(&json).unwrap();
        assert_eq!(policy.max_per_market_usdc, deserialized.max_per_market_usdc);
    }

    #[test]
    fn test_policy_with_decimal_precision() {
        let policy = SessionKeyPolicy {
            max_per_market_usdc: dec!(100.12345678),
            max_total_exposure_usdc: dec!(1000.87654321),
            max_daily_loss_usdc: dec!(50.00000001),
            allowed_operations: vec!["trade".to_string()],
            expiry_days: 7,
        };

        let hash = compute_policy_hash(&policy);
        assert!(hash.starts_with("0x"));

        // Should preserve precision
        let json = serde_json::to_string(&policy).unwrap();
        let deserialized: SessionKeyPolicy = serde_json::from_str(&json).unwrap();
        assert_eq!(policy.max_per_market_usdc, deserialized.max_per_market_usdc);
    }

    #[test]
    fn test_policy_operations_order_matters() {
        let policy1 = SessionKeyPolicy {
            allowed_operations: vec!["trade".to_string(), "withdraw".to_string()],
            ..default_policy()
        };
        let policy2 = SessionKeyPolicy {
            allowed_operations: vec!["withdraw".to_string(), "trade".to_string()],
            ..default_policy()
        };

        // Different order should produce different hashes
        assert_ne!(compute_policy_hash(&policy1), compute_policy_hash(&policy2));
    }

    #[test]
    fn test_policy_with_many_operations() {
        let policy = SessionKeyPolicy {
            allowed_operations: vec![
                "trade".to_string(),
                "withdraw".to_string(),
                "deposit".to_string(),
                "cancel".to_string(),
                "modify".to_string(),
            ],
            ..default_policy()
        };

        let hash = compute_policy_hash(&policy);
        assert!(hash.starts_with("0x"));
        assert_eq!(hash.len(), 66);
    }

    // ==================== Clone and Debug Tests ====================

    #[test]
    fn test_session_key_clone() {
        let now = Utc::now();
        let key = default_key(now);
        let cloned = key.clone();

        assert_eq!(key.id, cloned.id);
        assert_eq!(key.public_key, cloned.public_key);
    }

    #[test]
    fn test_session_key_policy_clone() {
        let policy = default_policy();
        let cloned = policy.clone();

        assert_eq!(policy.max_per_market_usdc, cloned.max_per_market_usdc);
        assert_eq!(policy.allowed_operations, cloned.allowed_operations);
    }

    #[test]
    fn test_typed_data_clone() {
        let typed_data = TypedData {
            domain: serde_json::json!({"name": "Test"}),
            types: serde_json::json!({}),
            message: serde_json::json!({}),
        };
        let cloned = typed_data.clone();

        assert_eq!(typed_data.domain, cloned.domain);
    }

    #[test]
    fn test_session_key_debug() {
        let now = Utc::now();
        let key = default_key(now);
        let debug_str = format!("{:?}", key);

        assert!(debug_str.contains("SessionKey"));
        assert!(debug_str.contains("public_key"));
    }

    #[test]
    fn test_session_key_policy_debug() {
        let policy = default_policy();
        let debug_str = format!("{:?}", policy);

        assert!(debug_str.contains("SessionKeyPolicy"));
        assert!(debug_str.contains("max_per_market_usdc"));
    }

    #[test]
    fn test_signing_error_debug() {
        let error = SigningError::PolicyHashMismatch;
        let debug_str = format!("{:?}", error);

        assert!(debug_str.contains("PolicyHashMismatch"));
    }
}
