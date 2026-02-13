//! Database position source for reading positions from Postgres.

use async_trait::async_trait;
use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use std::str::FromStr;
use uuid::Uuid;

use crate::error::Result;
use crate::types::{CopyRelationship, Outcome, PositionWithMarket};

use super::PositionSource;

/// Database position source for reading positions from Postgres.
pub struct DatabasePositionSource {
    pool: PgPool,
}

impl DatabasePositionSource {
    /// Create a new database position source.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Get all active copy relationships.
    pub async fn get_active_relationships(&self) -> Result<Vec<CopyRelationship>> {
        let rows = sqlx::query(
            r#"
            SELECT
                cr.id,
                cr.follower_user_id,
                cr.follower_wallet_id,
                w.wallet_address as follower_wallet_addr,
                cr.leader_id,
                l.leader_proxy_addr as leader_proxy_wallet_addr,
                cr.allocation_usdc::text as allocation_usdc,
                cr.leader_reference_usdc::text as leader_reference_usdc
            FROM copy_relationships cr
            JOIN wallets w ON w.id = cr.follower_wallet_id
            JOIN leaders l ON l.id = cr.leader_id
            WHERE cr.status = 'ACTIVE'
              AND w.is_mock = false
            "#,
        )
        .fetch_all(&self.pool)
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
                    leader_proxy_wallet_addr: row.get("leader_proxy_wallet_addr"),
                    allocation_usdc: allocation,
                    leader_reference_usdc: reference,
                }
            })
            .collect();

        Ok(relationships)
    }

    /// Get a specific copy relationship by ID.
    pub async fn get_relationship(&self, relationship_id: Uuid) -> Result<Option<CopyRelationship>> {
        let row = sqlx::query(
            r#"
            SELECT
                cr.id,
                cr.follower_user_id,
                cr.follower_wallet_id,
                w.wallet_address as follower_wallet_addr,
                cr.leader_id,
                l.leader_proxy_addr as leader_proxy_wallet_addr,
                cr.allocation_usdc::text as allocation_usdc,
                cr.leader_reference_usdc::text as leader_reference_usdc
            FROM copy_relationships cr
            JOIN wallets w ON w.id = cr.follower_wallet_id
            JOIN leaders l ON l.id = cr.leader_id
            WHERE cr.id = $1
            "#,
        )
        .bind(relationship_id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|r| {
            let allocation_str: String = r.get("allocation_usdc");
            let reference_str: Option<String> = r.get("leader_reference_usdc");

            let allocation = Decimal::from_str(&allocation_str).unwrap_or(Decimal::ZERO);
            let reference = reference_str
                .and_then(|s| Decimal::from_str(&s).ok())
                .unwrap_or(allocation);

            CopyRelationship {
                id: r.get("id"),
                follower_user_id: r.get("follower_user_id"),
                follower_wallet_id: r.get("follower_wallet_id"),
                follower_wallet_addr: r.get("follower_wallet_addr"),
                leader_id: r.get("leader_id"),
                leader_proxy_wallet_addr: r.get("leader_proxy_wallet_addr"),
                allocation_usdc: allocation,
                leader_reference_usdc: reference,
            }
        }))
    }

    /// Get positions for specific tokens.
    pub async fn get_positions_for_tokens(
        &self,
        wallet_addr: &str,
        token_ids: &[String],
    ) -> Result<Vec<PositionWithMarket>> {
        if token_ids.is_empty() {
            return Ok(vec![]);
        }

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
              AND p.token_id = ANY($2)
            "#,
        )
        .bind(wallet_addr.to_lowercase())
        .bind(token_ids)
        .fetch_all(&self.pool)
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

    /// Get the last synced block for a leader.
    pub async fn get_last_synced_block(&self, leader_id: Uuid) -> Result<Option<u64>> {
        let row = sqlx::query(
            r#"
            SELECT MAX(block_number) as last_block
            FROM leader_deltas
            WHERE leader_id = $1
            "#,
        )
        .bind(leader_id)
        .fetch_one(&self.pool)
        .await?;

        let last_block: Option<i64> = row.get("last_block");
        Ok(last_block.map(|b| b as u64))
    }

    /// Get the leader proxy wallet address.
    pub async fn get_leader_wallet_address(&self, leader_id: Uuid) -> Result<Option<String>> {
        let row = sqlx::query(
            r#"
            SELECT leader_proxy_addr
            FROM leaders
            WHERE id = $1
            "#,
        )
        .bind(leader_id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|r| r.get("leader_proxy_addr")))
    }
}

#[async_trait]
impl PositionSource for DatabasePositionSource {
    /// Get all positions for a wallet address.
    async fn get_positions(&self, wallet_addr: &str) -> Result<Vec<PositionWithMarket>> {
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
        .fetch_all(&self.pool)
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

    /// Get the balance for a specific token.
    async fn get_balance(&self, wallet_addr: &str, token_id: &str) -> Result<Decimal> {
        let row = sqlx::query(
            r#"
            SELECT balance::text as balance
            FROM positions
            WHERE owner_wallet_addr = $1
              AND token_id = $2
            "#,
        )
        .bind(wallet_addr.to_lowercase())
        .bind(token_id)
        .fetch_optional(&self.pool)
        .await?;

        match row {
            Some(r) => {
                let balance_str: String = r.get("balance");
                Ok(Decimal::from_str(&balance_str).unwrap_or(Decimal::ZERO))
            }
            None => Ok(Decimal::ZERO),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Note: These tests require a database connection.
    // They are marked as #[ignore] by default.
    // Run with: cargo test --package reconciler -- --ignored

    fn get_direct_database_url() -> String {
        std::env::var("DATABASE_URL_DIRECT")
            .or_else(|_| std::env::var("DATABASE_URL"))
            .expect("DATABASE_URL_DIRECT or DATABASE_URL must be set")
    }

    async fn create_test_pool() -> PgPool {
        dotenv::dotenv().ok();
        let url = get_direct_database_url();
        // Use direct connection without PgBouncer
        let url = if url.contains(":6543") {
            url.replace(":6543", ":5432")
        } else {
            url
        };
        PgPool::connect(&url).await.expect("Failed to connect to database")
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_active_relationships() {
        let pool = create_test_pool().await;
        let source = DatabasePositionSource::new(pool);

        let relationships = source.get_active_relationships().await.unwrap();
        println!("Found {} active relationships", relationships.len());
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_relationship_not_found() {
        let pool = create_test_pool().await;
        let source = DatabasePositionSource::new(pool);

        let relationship = source.get_relationship(Uuid::new_v4()).await.unwrap();
        assert!(relationship.is_none());
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_positions_empty() {
        let pool = create_test_pool().await;
        let source = DatabasePositionSource::new(pool);

        let positions = source.get_positions("0xnonexistent").await.unwrap();
        assert!(positions.is_empty());
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_positions_for_tokens_empty() {
        let pool = create_test_pool().await;
        let source = DatabasePositionSource::new(pool);

        let positions = source
            .get_positions_for_tokens("0xnonexistent", &[])
            .await
            .unwrap();
        assert!(positions.is_empty());
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_balance_not_found() {
        let pool = create_test_pool().await;
        let source = DatabasePositionSource::new(pool);

        let balance = source
            .get_balance("0xnonexistent", "nonexistent_token")
            .await
            .unwrap();
        assert_eq!(balance, Decimal::ZERO);
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_last_synced_block_none() {
        let pool = create_test_pool().await;
        let source = DatabasePositionSource::new(pool);

        let block = source.get_last_synced_block(Uuid::new_v4()).await.unwrap();
        assert!(block.is_none());
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_leader_wallet_address_not_found() {
        let pool = create_test_pool().await;
        let source = DatabasePositionSource::new(pool);

        let addr = source
            .get_leader_wallet_address(Uuid::new_v4())
            .await
            .unwrap();
        assert!(addr.is_none());
    }
}
