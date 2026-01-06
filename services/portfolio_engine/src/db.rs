//! Database operations for the Portfolio Engine service.

use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use std::str::FromStr;
use uuid::Uuid;

use crate::error::Result;
use crate::types::{CopyRelationship, Outcome, PositionWithMarket, RebalancePlanV1};

/// Get all active copy relationships for a leader.
pub async fn get_active_relationships_for_leader(
    pool: &PgPool,
    leader_id: Uuid,
) -> Result<Vec<CopyRelationship>> {
    let rows = sqlx::query(
        r#"
        SELECT
            cr.id,
            cr.follower_user_id,
            cr.follower_wallet_id,
            w.wallet_address as follower_wallet_addr,
            cr.leader_id,
            cr.allocation_usdc::text as allocation_usdc,
            cr.leader_reference_usdc::text as leader_reference_usdc
        FROM copy_relationships cr
        JOIN wallets w ON w.id = cr.follower_wallet_id
        WHERE cr.leader_id = $1
          AND cr.status = 'ACTIVE'
        "#,
    )
    .bind(leader_id)
    .fetch_all(pool)
    .await?;

    let relationships = rows
        .iter()
        .map(|row| {
            let allocation_str: String = row.get("allocation_usdc");
            let reference_str: Option<String> = row.get("leader_reference_usdc");

            let allocation = Decimal::from_str(&allocation_str).unwrap_or(Decimal::ZERO);
            let reference = reference_str
                .and_then(|s| Decimal::from_str(&s).ok())
                .unwrap_or(allocation);

            CopyRelationship {
                id: row.get("id"),
                follower_user_id: row.get("follower_user_id"),
                follower_wallet_id: row.get("follower_wallet_id"),
                follower_wallet_addr: row.get("follower_wallet_addr"),
                leader_id: row.get("leader_id"),
                allocation_usdc: allocation,
                leader_reference_usdc: reference,
            }
        })
        .collect();

    Ok(relationships)
}

/// Get positions for a wallet with market info.
pub async fn get_positions_for_wallet(
    pool: &PgPool,
    wallet_addr: &str,
) -> Result<Vec<PositionWithMarket>> {
    let rows = sqlx::query(
        r#"
        SELECT
            p.owner_wallet_addr,
            p.token_id,
            p.balance::text as balance,
            p.last_block,
            mt.market_id,
            mt.outcome::text as outcome
        FROM positions p
        JOIN market_tokens mt ON mt.token_id = p.token_id
        WHERE p.owner_wallet_addr = $1
          AND p.balance > 0
        "#,
    )
    .bind(wallet_addr.to_lowercase())
    .fetch_all(pool)
    .await?;

    let positions = rows
        .iter()
        .map(|row| {
            let outcome_str: String = row.get("outcome");
            let outcome = match outcome_str.as_str() {
                "YES" => Outcome::Yes,
                "NO" => Outcome::No,
                _ => Outcome::Other,
            };

            let balance_str: String = row.get("balance");
            let balance = Decimal::from_str(&balance_str).unwrap_or(Decimal::ZERO);

            PositionWithMarket {
                owner_wallet_addr: row.get("owner_wallet_addr"),
                token_id: row.get("token_id"),
                balance,
                last_block: row.get("last_block"),
                market_id: row.get("market_id"),
                outcome,
            }
        })
        .collect();

    Ok(positions)
}

/// Get leader wallet address from leaders table.
pub async fn get_leader_wallet_address(pool: &PgPool, leader_id: Uuid) -> Result<Option<String>> {
    let row = sqlx::query(
        r#"
        SELECT leader_proxy_addr
        FROM leaders
        WHERE id = $1
        "#,
    )
    .bind(leader_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| r.get("leader_proxy_addr")))
}

/// Check if a plan already exists for this delta and relationship.
pub async fn is_plan_duplicate(
    pool: &PgPool,
    tx_hash: &str,
    log_index: u64,
    relationship_id: Uuid,
) -> Result<bool> {
    let row = sqlx::query(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM rebalance_plans rp
            WHERE rp.relationship_id = $1
              AND rp.payload->>'source_tx_hash' = $2
              AND (rp.payload->>'source_log_index')::bigint = $3
        ) as exists
        "#,
    )
    .bind(relationship_id)
    .bind(tx_hash)
    .bind(log_index as i64)
    .fetch_one(pool)
    .await?;

    let exists: bool = row.get("exists");
    Ok(exists)
}

/// Persist a rebalance plan to the database.
pub async fn persist_rebalance_plan(pool: &PgPool, plan: &RebalancePlanV1) -> Result<()> {
    let payload = serde_json::to_value(plan)?;
    let reason_str = plan.reason.to_string();

    sqlx::query(
        r#"
        INSERT INTO rebalance_plans (id, relationship_id, reason, payload, created_at)
        VALUES ($1, $2, $3::plan_reason, $4, NOW())
        "#,
    )
    .bind(plan.plan_id)
    .bind(plan.relationship_id)
    .bind(&reason_str)
    .bind(&payload)
    .execute(pool)
    .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Note: These tests require a database connection.
    // They are marked as #[ignore] by default.
    // Run with: cargo test --package portfolio_engine -- --ignored

    fn get_direct_database_url() -> String {
        std::env::var("DATABASE_URL_DIRECT")
            .or_else(|_| std::env::var("DATABASE_URL"))
            .expect("DATABASE_URL_DIRECT or DATABASE_URL must be set")
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_active_relationships_for_leader() {
        dotenv::dotenv().ok();
        let pool = PgPool::connect(&get_direct_database_url()).await.unwrap();

        // Use a random UUID that likely doesn't exist
        let leader_id = Uuid::new_v4();
        let relationships = get_active_relationships_for_leader(&pool, leader_id)
            .await
            .unwrap();

        // Should return empty for non-existent leader
        assert!(relationships.is_empty());
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_positions_for_wallet() {
        dotenv::dotenv().ok();
        let pool = PgPool::connect(&get_direct_database_url()).await.unwrap();

        let positions = get_positions_for_wallet(&pool, "0xnonexistent")
            .await
            .unwrap();

        assert!(positions.is_empty());
    }

    #[tokio::test]
    #[ignore]
    async fn test_is_plan_duplicate_not_found() {
        dotenv::dotenv().ok();
        let pool = PgPool::connect(&get_direct_database_url()).await.unwrap();

        let exists = is_plan_duplicate(&pool, "0xnonexistent", 999, Uuid::new_v4())
            .await
            .unwrap();

        assert!(!exists);
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_leader_wallet_address() {
        dotenv::dotenv().ok();
        let pool = PgPool::connect(&get_direct_database_url()).await.unwrap();

        let addr = get_leader_wallet_address(&pool, Uuid::new_v4())
            .await
            .unwrap();

        assert!(addr.is_none());
    }
}
