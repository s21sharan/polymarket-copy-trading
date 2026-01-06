//! Redis operations for the Chain Watcher service.

use chrono::Utc;
use redis::AsyncCommands;
use rust_decimal::Decimal;

use crate::error::Result;
use crate::types::LeaderDeltaV1;

/// Redis stream name for leader deltas.
pub const LEADER_DELTA_STREAM: &str = "leader.delta.v1";

/// Publish a leader delta to the Redis stream.
/// Returns the stream entry ID.
pub async fn publish_leader_delta(
    conn: &mut redis::aio::MultiplexedConnection,
    delta: &LeaderDeltaV1,
) -> Result<String> {
    let payload = serde_json::to_string(delta)?;

    // XADD leader.delta.v1 * payload <json>
    let stream_id: String = redis::cmd("XADD")
        .arg(LEADER_DELTA_STREAM)
        .arg("*") // Auto-generate ID
        .arg("payload")
        .arg(&payload)
        .query_async(conn)
        .await?;

    tracing::debug!(
        stream = LEADER_DELTA_STREAM,
        stream_id = %stream_id,
        leader_id = %delta.leader_id,
        "Published leader delta"
    );

    Ok(stream_id)
}

/// Position cache key format.
fn position_cache_key(wallet: &str, token_id: &str) -> String {
    format!("position:{}:{}", wallet.to_lowercase(), token_id)
}

/// Update the position cache in Redis.
/// Uses a Lua script for atomic update.
pub async fn update_position_cache(
    conn: &mut redis::aio::MultiplexedConnection,
    wallet: &str,
    token_id: &str,
    delta: Decimal,
    block_number: u64,
) -> Result<()> {
    let key = position_cache_key(wallet, token_id);
    let now = Utc::now().to_rfc3339();

    // Lua script for atomic update
    // 1. Get current balance (default 0)
    // 2. Add delta
    // 3. Clamp to 0 if negative
    // 4. Update balance, last_block, and updated_at
    let script = redis::Script::new(
        r#"
        local current = redis.call('HGET', KEYS[1], 'balance') or '0'
        local new_balance = tonumber(current) + tonumber(ARGV[1])
        if new_balance < 0 then new_balance = 0 end
        redis.call('HSET', KEYS[1], 'balance', tostring(new_balance))
        redis.call('HSET', KEYS[1], 'last_block', ARGV[2])
        redis.call('HSET', KEYS[1], 'updated_at', ARGV[3])
        return tostring(new_balance)
        "#,
    );

    let _new_balance: String = script
        .key(&key)
        .arg(delta.to_string())
        .arg(block_number.to_string())
        .arg(&now)
        .invoke_async(conn)
        .await?;

    tracing::debug!(
        key = %key,
        delta = %delta,
        block = block_number,
        "Updated position cache"
    );

    Ok(())
}

/// Get current position balance from cache.
/// Returns None if not cached.
pub async fn get_position_balance(
    conn: &mut redis::aio::MultiplexedConnection,
    wallet: &str,
    token_id: &str,
) -> Result<Option<Decimal>> {
    let key = position_cache_key(wallet, token_id);

    let balance: Option<String> = conn.hget(&key, "balance").await?;

    Ok(balance.and_then(|s| s.parse().ok()))
}

/// Create Redis stream and consumer group if they don't exist.
pub async fn ensure_stream_exists(
    conn: &mut redis::aio::MultiplexedConnection,
) -> Result<()> {
    // Try to create the stream with MKSTREAM
    // This is idempotent - if stream exists, it's a no-op
    let result: redis::RedisResult<()> = redis::cmd("XGROUP")
        .arg("CREATE")
        .arg(LEADER_DELTA_STREAM)
        .arg("portfolio_engine_cg") // Consumer group for portfolio engine
        .arg("0") // Start from beginning
        .arg("MKSTREAM") // Create stream if it doesn't exist
        .query_async(conn)
        .await;

    // Ignore "BUSYGROUP" error (group already exists)
    match result {
        Ok(_) => {
            tracing::info!(
                stream = LEADER_DELTA_STREAM,
                "Created stream and consumer group"
            );
        }
        Err(e) if e.to_string().contains("BUSYGROUP") => {
            tracing::debug!(
                stream = LEADER_DELTA_STREAM,
                "Stream and consumer group already exist"
            );
        }
        Err(e) => return Err(e.into()),
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn test_position_cache_key() {
        let key = position_cache_key("0xABCD", "token123");
        assert_eq!(key, "position:0xabcd:token123");
    }

    #[test]
    fn test_position_cache_key_lowercase() {
        let key1 = position_cache_key("0xABCD", "token123");
        let key2 = position_cache_key("0xabcd", "token123");
        assert_eq!(key1, key2);
    }

    // Note: Integration tests require Redis connection.
    // Run with: cargo test --package chain_watcher -- --ignored

    #[tokio::test]
    #[ignore]
    async fn test_publish_leader_delta() {
        dotenv::dotenv().ok();
        let redis_url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost".to_string());
        let client = redis::Client::open(redis_url).unwrap();
        let mut conn = client.get_multiplexed_async_connection().await.unwrap();

        let delta = LeaderDeltaV1::new(
            Uuid::new_v4(),
            "0x1234567890123456789012345678901234567890".to_string(),
            12345678,
            "0xabcdef".to_string(),
            0,
            vec![],
        );

        let stream_id = publish_leader_delta(&mut conn, &delta).await.unwrap();
        assert!(!stream_id.is_empty());
        println!("Published to stream with ID: {}", stream_id);
    }

    #[tokio::test]
    #[ignore]
    async fn test_update_position_cache() {
        dotenv::dotenv().ok();
        let redis_url = std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost".to_string());
        let client = redis::Client::open(redis_url).unwrap();
        let mut conn = client.get_multiplexed_async_connection().await.unwrap();

        let wallet = "0xtest_wallet";
        let token_id = "test_token_123";

        // Initial update
        update_position_cache(&mut conn, wallet, token_id, Decimal::from(100), 1000)
            .await
            .unwrap();

        // Check balance
        let balance = get_position_balance(&mut conn, wallet, token_id)
            .await
            .unwrap();
        assert_eq!(balance, Some(Decimal::from(100)));

        // Add more
        update_position_cache(&mut conn, wallet, token_id, Decimal::from(50), 1001)
            .await
            .unwrap();

        let balance = get_position_balance(&mut conn, wallet, token_id)
            .await
            .unwrap();
        assert_eq!(balance, Some(Decimal::from(150)));

        // Subtract
        update_position_cache(&mut conn, wallet, token_id, Decimal::from(-30), 1002)
            .await
            .unwrap();

        let balance = get_position_balance(&mut conn, wallet, token_id)
            .await
            .unwrap();
        assert_eq!(balance, Some(Decimal::from(120)));

        // Clean up
        let key = position_cache_key(wallet, token_id);
        let _: () = conn.del(&key).await.unwrap();
    }
}
