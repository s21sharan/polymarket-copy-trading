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

    #[test]
    fn test_compute_policy_hash() {
        let policy = SessionKeyPolicy {
            max_per_market_usdc: dec!(100),
            max_total_exposure_usdc: dec!(1000),
            max_daily_loss_usdc: dec!(50),
            allowed_operations: vec!["trade".to_string()],
            expiry_days: 7,
        };

        let hash = compute_policy_hash(&policy);
        assert!(hash.starts_with("0x"));
        assert_eq!(hash.len(), 66); // 0x + 64 hex chars
    }

    #[test]
    fn test_validate_policy_hash() {
        let policy = SessionKeyPolicy {
            max_per_market_usdc: dec!(100),
            max_total_exposure_usdc: dec!(1000),
            max_daily_loss_usdc: dec!(50),
            allowed_operations: vec!["trade".to_string()],
            expiry_days: 7,
        };

        let hash = compute_policy_hash(&policy);
        assert!(validate_policy_hash(&policy, &hash).unwrap());
        assert!(!validate_policy_hash(&policy, "0xinvalid").unwrap());
    }

    #[test]
    fn test_is_key_valid() {
        let now = Utc::now();
        let key = SessionKey {
            id: Uuid::new_v4(),
            follower_wallet_id: Uuid::new_v4(),
            public_key: "0x1234".to_string(),
            key_handle: "handle".to_string(),
            valid_from: now - Duration::days(1),
            valid_until: now + Duration::days(6),
            revoked_at: None,
            policy_hash: "0xhash".to_string(),
        };

        assert!(is_key_valid(&key, now));

        // Test expired
        let expired_key = SessionKey {
            valid_until: now - Duration::days(1),
            ..key.clone()
        };
        assert!(!is_key_valid(&expired_key, now));

        // Test revoked
        let revoked_key = SessionKey {
            revoked_at: Some(now - Duration::hours(1)),
            ..key.clone()
        };
        assert!(!is_key_valid(&revoked_key, now));
    }
}
