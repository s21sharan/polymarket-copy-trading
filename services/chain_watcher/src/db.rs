//! Database operations for the Chain Watcher service.

use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::error::Result;
use crate::types::{LeaderDeltaV1, MarketTokenInfo, Outcome};

/// A leader record from the database.
#[derive(Debug, Clone)]
pub struct LeaderRecord {
    pub id: Uuid,
    pub leader_proxy_addr: String,
}

/// Load all active leaders from the database.
pub async fn load_active_leaders(pool: &PgPool) -> Result<Vec<LeaderRecord>> {
    let rows = sqlx::query(
        r#"
        SELECT id, leader_proxy_addr
        FROM leaders
        WHERE is_active = true
        "#,
    )
    .fetch_all(pool)
    .await?;

    let leaders = rows
        .iter()
        .map(|row| LeaderRecord {
            id: row.get("id"),
            leader_proxy_addr: row.get("leader_proxy_addr"),
        })
        .collect();

    Ok(leaders)
}

/// Get the last processed block number: max of leader_deltas and chain_watcher_cursor.
/// The cursor is advanced when catch-up is skipped (e.g. RPC has pruned history).
pub async fn get_last_processed_block(pool: &PgPool) -> Result<u64> {
    let row = sqlx::query(
        r#"
        SELECT GREATEST(
          COALESCE((SELECT MAX(block_number) FROM leader_deltas), 0),
          COALESCE((SELECT block_number FROM chain_watcher_cursor WHERE id = 1), 0)
        ) as last_block
        "#,
    )
    .fetch_one(pool)
    .await?;

    let last_block: i64 = row.get("last_block");
    Ok(last_block as u64)
}

/// Advance the catch-up cursor so we don't retry blocks the RPC can't serve (e.g. pruned history).
pub async fn set_catchup_cursor(pool: &PgPool, block_number: u64) -> Result<()> {
    sqlx::query(
        r#"
        UPDATE chain_watcher_cursor SET block_number = $1, updated_at = now() WHERE id = 1
        "#,
    )
    .bind(block_number as i64)
    .execute(pool)
    .await?;
    Ok(())
}

/// Check if a delta has already been processed (for deduplication by tx_hash + log_index).
pub async fn is_already_processed(pool: &PgPool, tx_hash: &str, log_index: u64) -> Result<bool> {
    let row = sqlx::query(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM leader_deltas
            WHERE tx_hash = $1 AND log_index = $2
        ) as exists
        "#,
    )
    .bind(tx_hash)
    .bind(log_index as i32)
    .fetch_one(pool)
    .await?;

    let exists: bool = row.get("exists");
    Ok(exists)
}

/// Check if a delta has already been processed using tx_hash + token_id dedup key.
/// Used by the Data API poller where log_index is not available.
pub async fn is_already_processed_by_dedup_key(
    pool: &PgPool,
    tx_hash: &str,
    token_id: &str,
) -> Result<bool> {
    let row = sqlx::query(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM leader_deltas
            WHERE tx_hash = $1
              AND token_id = $2
        ) as exists
        "#,
    )
    .bind(tx_hash)
    .bind(token_id)
    .fetch_one(pool)
    .await?;

    let exists: bool = row.get("exists");
    Ok(exists)
}

/// Get the poll cursor (last seen timestamp) for a leader.
pub async fn get_poll_cursor(pool: &PgPool, leader_id: Uuid) -> Result<Option<i64>> {
    let row: Option<(i64,)> = sqlx::query_as(
        r#"
        SELECT last_seen_timestamp FROM leader_poll_cursors
        WHERE leader_id = $1
        "#,
    )
    .bind(leader_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|(ts,)| ts))
}

/// Set the poll cursor for a leader (upsert).
pub async fn set_poll_cursor(pool: &PgPool, leader_id: Uuid, timestamp: i64) -> Result<()> {
    sqlx::query(
        r#"
        INSERT INTO leader_poll_cursors (leader_id, last_seen_timestamp, updated_at)
        VALUES ($1, $2, now())
        ON CONFLICT (leader_id) DO UPDATE SET
            last_seen_timestamp = GREATEST(leader_poll_cursors.last_seen_timestamp, $2),
            updated_at = now()
        "#,
    )
    .bind(leader_id)
    .bind(timestamp)
    .execute(pool)
    .await?;

    Ok(())
}

/// Persist a leader delta to the database.
/// Uses ON CONFLICT DO NOTHING for idempotency.
/// Returns true if inserted, false if already exists.
///
/// For Data API deltas: uses (tx_hash, token_id) for dedup (token_id from first delta).
/// For legacy chain deltas: uses (tx_hash, log_index) when token_id is None.
pub async fn persist_leader_delta(pool: &PgPool, delta: &LeaderDeltaV1) -> Result<bool> {
    let payload = serde_json::to_value(delta)?;

    let token_id = delta.deltas.first().map(|d| d.token_id.as_str());

    let result = if let Some(tid) = token_id {
        sqlx::query(
            r#"
            INSERT INTO leader_deltas (leader_id, block_number, tx_hash, log_index, token_id, payload)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (tx_hash, token_id) WHERE token_id IS NOT NULL DO NOTHING
            "#,
        )
        .bind(delta.leader_id)
        .bind(delta.block_number as i64)
        .bind(&delta.tx_hash)
        .bind(delta.log_index as i32)
        .bind(tid)
        .bind(&payload)
        .execute(pool)
        .await?
    } else {
        sqlx::query(
            r#"
            INSERT INTO leader_deltas (leader_id, block_number, tx_hash, log_index, payload)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (tx_hash, log_index) WHERE token_id IS NULL DO NOTHING
            "#,
        )
        .bind(delta.leader_id)
        .bind(delta.block_number as i64)
        .bind(&delta.tx_hash)
        .bind(delta.log_index as i32)
        .bind(&payload)
        .execute(pool)
        .await?
    };

    Ok(result.rows_affected() > 0)
}

/// Delete a persisted leader delta by dedup key. Used to roll back after Redis publish
/// failure so that on the next poll cycle we retry cleanly rather than skip via dedup.
pub async fn delete_leader_delta(
    pool: &PgPool,
    tx_hash: &str,
    token_id: Option<&str>,
) -> Result<()> {
    if let Some(tid) = token_id {
        sqlx::query("DELETE FROM leader_deltas WHERE tx_hash = $1 AND token_id = $2")
            .bind(tx_hash)
            .bind(tid)
            .execute(pool)
            .await?;
    } else {
        sqlx::query("DELETE FROM leader_deltas WHERE tx_hash = $1 AND token_id IS NULL")
            .bind(tx_hash)
            .execute(pool)
            .await?;
    }
    Ok(())
}

/// Lookup market token info from the database.
/// Returns None if the token doesn't exist.
pub async fn lookup_market_token(pool: &PgPool, token_id: &str) -> Result<Option<MarketTokenInfo>> {
    let row = sqlx::query(
        r#"
        SELECT mt.token_id, mt.market_id, mt.outcome::text as outcome,
               m.question, m.neg_risk, m.maker_fee_base_points
        FROM market_tokens mt
        LEFT JOIN markets m ON m.id = mt.market_id
        WHERE mt.token_id = $1
        "#,
    )
    .bind(token_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| {
        let outcome_str: String = r.get("outcome");
        let outcome = match outcome_str.as_str() {
            "YES" => Outcome::Yes,
            "NO" => Outcome::No,
            _ => Outcome::Other,
        };
        MarketTokenInfo {
            token_id: r.get("token_id"),
            market_id: r.get("market_id"),
            outcome,
            question: r.get("question"),
            neg_risk: r.try_get("neg_risk").unwrap_or(false),
            maker_fee_base_points: r.try_get("maker_fee_base_points").unwrap_or(0),
        }
    }))
}

/// Insert a market if it doesn't exist, or backfill the question if it was
/// previously inserted without one.
pub async fn insert_market_if_not_exists(
    pool: &PgPool,
    market_id: &str,
    question: Option<&str>,
) -> Result<()> {
    upsert_market_metadata(pool, market_id, question, false, 0).await
}

/// Upsert market metadata: question, neg_risk flag, and maker fee.
///
/// - Question is preserved if already present (COALESCE).
/// - neg_risk and maker_fee_base_points are always updated — they can change
///   (rare, but Polymarket has flipped fee on some markets) and must be current
///   for order_router to build valid EIP-712 signatures and fee fields.
pub async fn upsert_market_metadata(
    pool: &PgPool,
    market_id: &str,
    question: Option<&str>,
    neg_risk: bool,
    maker_fee_base_points: i32,
) -> Result<()> {
    sqlx::query(
        r#"
        INSERT INTO markets (id, question, neg_risk, maker_fee_base_points)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (id) DO UPDATE
          SET question = COALESCE(markets.question, EXCLUDED.question),
              neg_risk = EXCLUDED.neg_risk,
              maker_fee_base_points = EXCLUDED.maker_fee_base_points
        "#,
    )
    .bind(market_id)
    .bind(question)
    .bind(neg_risk)
    .bind(maker_fee_base_points)
    .execute(pool)
    .await?;

    Ok(())
}

/// Insert a market token if it doesn't exist.
/// Uses ON CONFLICT DO NOTHING for idempotency.
pub async fn insert_market_token_if_not_exists(
    pool: &PgPool,
    token_id: &str,
    market_id: &str,
    outcome: Outcome,
) -> Result<()> {
    let outcome_str = match outcome {
        Outcome::Yes => "YES",
        Outcome::No => "NO",
        Outcome::Other => "OTHER",
    };

    // Polymarket outcome tokens use 6 decimals (USDC standard). Explicitly set so
    // execution_engine exposure (balance_raw / 10^decimals * price) is in USDC.
    sqlx::query(
        r#"
        INSERT INTO market_tokens (token_id, market_id, outcome, decimals)
        VALUES ($1, $2, $3::outcome_type, 6)
        ON CONFLICT (token_id) DO UPDATE SET decimals = 6
        "#,
    )
    .bind(token_id)
    .bind(market_id)
    .bind(outcome_str)
    .execute(pool)
    .await?;

    Ok(())
}

/// Upsert a position in the database.
/// Note: The token_id must exist in market_tokens due to foreign key constraint.
pub async fn upsert_position(
    pool: &PgPool,
    wallet_addr: &str,
    token_id: &str,
    delta: Decimal,
    block_number: u64,
) -> Result<()> {
    // Convert Decimal to string for NUMERIC column
    let delta_str = delta.to_string();

    // Use raw query with CAST to handle Decimal -> NUMERIC conversion
    sqlx::query(
        r#"
        INSERT INTO positions (owner_wallet_addr, token_id, balance, last_block)
        VALUES ($1, $2, GREATEST(CAST($3 AS NUMERIC(38, 8)), 0), $4)
        ON CONFLICT (owner_wallet_addr, token_id)
        DO UPDATE SET
            balance = GREATEST(positions.balance + CAST($3 AS NUMERIC(38, 8)), 0),
            last_block = GREATEST(positions.last_block, EXCLUDED.last_block)
        "#,
    )
    .bind(wallet_addr.to_lowercase())
    .bind(token_id)
    .bind(&delta_str)
    .bind(block_number as i64)
    .execute(pool)
    .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Note: These tests require a database connection.
    // They are marked as #[ignore] by default.
    // Run with: cargo test --package chain_watcher -- --ignored
    // Uses DATABASE_URL_DIRECT (port 5432) to avoid PgBouncer prepared statement issues.

    fn get_direct_database_url() -> String {
        std::env::var("DATABASE_URL_DIRECT")
            .or_else(|_| std::env::var("DATABASE_URL"))
            .expect("DATABASE_URL_DIRECT or DATABASE_URL must be set")
    }

    #[tokio::test]
    #[ignore]
    async fn test_load_active_leaders() {
        dotenv::dotenv().ok();
        let pool = PgPool::connect(&get_direct_database_url()).await.unwrap();

        let leaders = load_active_leaders(&pool).await.unwrap();
        println!("Found {} active leaders", leaders.len());
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_last_processed_block() {
        dotenv::dotenv().ok();
        let pool = PgPool::connect(&get_direct_database_url()).await.unwrap();

        let block = get_last_processed_block(&pool).await.unwrap();
        println!("Last processed block: {}", block);
    }

    #[tokio::test]
    #[ignore]
    async fn test_is_already_processed_not_found() {
        dotenv::dotenv().ok();
        let pool = PgPool::connect(&get_direct_database_url()).await.unwrap();

        let exists = is_already_processed(&pool, "0xnonexistent", 999)
            .await
            .unwrap();
        assert!(!exists);
    }

    #[tokio::test]
    #[ignore]
    async fn test_lookup_market_token_not_found() {
        dotenv::dotenv().ok();
        let pool = PgPool::connect(&get_direct_database_url()).await.unwrap();

        let token = lookup_market_token(&pool, "nonexistent_token")
            .await
            .unwrap();
        assert!(token.is_none());
    }
}
