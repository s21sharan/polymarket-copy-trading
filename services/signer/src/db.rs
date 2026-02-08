//! Database operations for the Signer service.

// DateTime and Utc not used in this module
use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use std::str::FromStr;
use uuid::Uuid;

use crate::error::{Result, SignerServiceError};
use signing::{SessionKey, SessionKeyPolicy};

/// Copy relationship data needed for policy hash verification.
#[derive(Debug, Clone)]
pub struct CopyRelationship {
    pub id: Uuid,
    pub max_per_market_usdc: Decimal,
    pub max_total_exposure_usdc: Decimal,
    pub max_daily_loss_usdc: Decimal,
    pub allowed_operations: Vec<String>,
    pub expiry_days: u32,
}

/// Get session key from database by ID.
pub async fn get_session_key(pool: &PgPool, key_id: &Uuid) -> Result<SessionKey> {
    let row = sqlx::query(
        r#"
        SELECT
            id,
            follower_wallet_id,
            public_key,
            key_handle,
            valid_from,
            valid_until,
            revoked_at,
            policy_hash
        FROM session_keys
        WHERE id = $1
        "#,
    )
    .bind(key_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| {
        SignerServiceError::Signing(signing::SigningError::KeyNotFound(*key_id))
    })?;

    Ok(SessionKey {
        id: row.get("id"),
        follower_wallet_id: row.get("follower_wallet_id"),
        public_key: row.get("public_key"),
        key_handle: row.get("key_handle"),
        valid_from: row.get("valid_from"),
        valid_until: row.get("valid_until"),
        revoked_at: row.get("revoked_at"),
        policy_hash: row.get("policy_hash"),
    })
}

/// Get the stored policy snapshot for a session key (if any).
/// When present, the signer uses this to verify policy_hash instead of recomputing from the relationship.
pub async fn get_policy_snapshot(
    pool: &PgPool,
    key_id: &Uuid,
) -> Result<Option<SessionKeyPolicy>> {
    let row = sqlx::query(
        r#"
        SELECT policy_snapshot
        FROM session_keys
        WHERE id = $1
        "#,
    )
    .bind(key_id)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };
    let val: Option<serde_json::Value> = row.get("policy_snapshot");
    let Some(v) = val else {
        return Ok(None);
    };
    match serde_json::from_value(v) {
        Ok(policy) => Ok(Some(policy)),
        Err(e) => Err(SignerServiceError::Config(format!(
            "Invalid policy_snapshot for key {}: {}",
            key_id, e
        ))),
    }
}

/// Get encrypted private key for a session key.
pub async fn get_encrypted_private_key(
    pool: &PgPool,
    key_id: &Uuid,
) -> Result<Option<String>> {
    let row = sqlx::query(
        r#"
        SELECT private_key_encrypted
        FROM session_keys
        WHERE id = $1
        "#,
    )
    .bind(key_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.and_then(|r| r.get("private_key_encrypted")))
}

/// Get copy relationship for a session key.
/// This is used to verify that the session key's policy hash matches the relationship's policy.
pub async fn get_relationship_for_key(
    pool: &PgPool,
    key_id: &Uuid,
) -> Result<CopyRelationship> {
    let row = sqlx::query(
        r#"
        SELECT
            cr.id,
            cr.max_per_market_usdc::text as max_per_market_usdc,
            cr.max_total_exposure_usdc::text as max_total_exposure_usdc,
            cr.max_daily_loss_usdc::text as max_daily_loss_usdc
        FROM copy_relationships cr
        WHERE cr.session_key_id = $1
        LIMIT 1
        "#,
    )
    .bind(key_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| {
        SignerServiceError::Config(format!(
            "No relationship found for session key {}",
            key_id
        ))
    })?;

    let max_per_market_str: String = row.get("max_per_market_usdc");
    let max_total_str: String = row.get("max_total_exposure_usdc");
    let max_daily_loss_str: String = row.get("max_daily_loss_usdc");

    // For MVP, we use default values for allowed_operations and expiry_days
    // These should match what's used when creating session keys
    Ok(CopyRelationship {
        id: row.get("id"),
        max_per_market_usdc: Decimal::from_str(&max_per_market_str)
            .map_err(|e| SignerServiceError::Config(format!("Invalid decimal: {}", e)))?,
        max_total_exposure_usdc: Decimal::from_str(&max_total_str)
            .map_err(|e| SignerServiceError::Config(format!("Invalid decimal: {}", e)))?,
        max_daily_loss_usdc: Decimal::from_str(&max_daily_loss_str)
            .map_err(|e| SignerServiceError::Config(format!("Invalid decimal: {}", e)))?,
        allowed_operations: vec!["trade".to_string()], // Default for MVP
        expiry_days: 7, // Default for MVP
    })
}

/// Build a SessionKeyPolicy from a CopyRelationship.
/// This is used to compute the policy hash for verification.
pub fn build_policy_from_relationship(rel: &CopyRelationship) -> SessionKeyPolicy {
    SessionKeyPolicy {
        max_per_market_usdc: rel.max_per_market_usdc,
        max_total_exposure_usdc: rel.max_total_exposure_usdc,
        max_daily_loss_usdc: rel.max_daily_loss_usdc,
        allowed_operations: rel.allowed_operations.clone(),
        expiry_days: rel.expiry_days,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use sqlx::postgres::PgPoolOptions;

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
    async fn test_get_session_key_not_found() {
        let pool = create_test_pool().await;
        let non_existent_id = Uuid::new_v4();
        let result = get_session_key(&pool, &non_existent_id).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            SignerServiceError::Signing(signing::SigningError::KeyNotFound(id)) => {
                assert_eq!(id, non_existent_id);
            }
            SignerServiceError::Database(_) => {
                // Database error is also acceptable (connection issues, etc.)
            }
            e => panic!("Expected KeyNotFound or Database error, got: {:?}", e),
        }
    }

    #[tokio::test]
    async fn test_get_relationship_for_key_not_found() {
        let pool = create_test_pool().await;
        let non_existent_id = Uuid::new_v4();
        let result = get_relationship_for_key(&pool, &non_existent_id).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            SignerServiceError::Config(msg) => {
                assert!(msg.contains("No relationship found"));
            }
            SignerServiceError::Database(_) => {
                // Database error is also acceptable (connection issues, etc.)
            }
            e => panic!("Expected Config or Database error, got: {:?}", e),
        }
    }

    #[test]
    fn test_build_policy_from_relationship() {
        let rel = CopyRelationship {
            id: Uuid::new_v4(),
            max_per_market_usdc: dec!(100),
            max_total_exposure_usdc: dec!(1000),
            max_daily_loss_usdc: dec!(50),
            allowed_operations: vec!["trade".to_string()],
            expiry_days: 7,
        };

        let policy = build_policy_from_relationship(&rel);
        assert_eq!(policy.max_per_market_usdc, dec!(100));
        assert_eq!(policy.max_total_exposure_usdc, dec!(1000));
        assert_eq!(policy.max_daily_loss_usdc, dec!(50));
        assert_eq!(policy.allowed_operations, vec!["trade".to_string()]);
        assert_eq!(policy.expiry_days, 7);
    }
}

