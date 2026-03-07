//! Redis operations for the Portfolio Engine service.


use crate::error::Result;
use crate::types::{LeaderDeltaV1, RebalancePlanV1};

/// Redis stream for leader deltas (consumed).
pub const LEADER_DELTA_STREAM: &str = "leader.delta.v1";

/// Redis stream for rebalance plans (produced).
pub const REBALANCE_PLAN_STREAM: &str = "portfolio.rebalance_plan.v1";

/// Redis stream for clob_ws to subscribe to tokens on demand (books ready for fast execution).
pub const SUBSCRIBE_TOKENS_STREAM: &str = "clob_ws.subscribe_tokens";

/// Consumer group name for this service.
pub const CONSUMER_GROUP: &str = "portfolio_engine_cg";

/// Downstream consumer group for execution engine.
pub const DOWNSTREAM_CONSUMER_GROUP: &str = "execution_engine_cg";

/// Ensure the upstream consumer group exists on the leader delta stream.
/// This is normally created by the chain_watcher, but we ensure it exists
/// for robustness.
pub async fn ensure_upstream_consumer_group(
    conn: &mut redis::aio::MultiplexedConnection,
) -> Result<()> {
    let result: redis::RedisResult<()> = redis::cmd("XGROUP")
        .arg("CREATE")
        .arg(LEADER_DELTA_STREAM)
        .arg(CONSUMER_GROUP)
        .arg("0")
        .arg("MKSTREAM")
        .query_async(conn)
        .await;

    match result {
        Ok(()) => {
            tracing::info!(
                stream = LEADER_DELTA_STREAM,
                group = CONSUMER_GROUP,
                "Created upstream consumer group"
            );
        }
        Err(e) => {
            if e.to_string().contains("BUSYGROUP") {
                tracing::debug!(
                    stream = LEADER_DELTA_STREAM,
                    group = CONSUMER_GROUP,
                    "Upstream consumer group already exists"
                );
            } else {
                return Err(e.into());
            }
        }
    }

    Ok(())
}

/// Ensure the downstream consumer group exists on the rebalance plan stream.
pub async fn ensure_downstream_consumer_group(
    conn: &mut redis::aio::MultiplexedConnection,
) -> Result<()> {
    // Try to create the stream and consumer group
    let result: redis::RedisResult<()> = redis::cmd("XGROUP")
        .arg("CREATE")
        .arg(REBALANCE_PLAN_STREAM)
        .arg(DOWNSTREAM_CONSUMER_GROUP)
        .arg("0")
        .arg("MKSTREAM")
        .query_async(conn)
        .await;

    match result {
        Ok(()) => {
            tracing::info!(
                stream = REBALANCE_PLAN_STREAM,
                group = DOWNSTREAM_CONSUMER_GROUP,
                "Created downstream consumer group"
            );
        }
        Err(e) => {
            // BUSYGROUP means group already exists, which is fine
            if e.to_string().contains("BUSYGROUP") {
                tracing::debug!(
                    stream = REBALANCE_PLAN_STREAM,
                    group = DOWNSTREAM_CONSUMER_GROUP,
                    "Downstream consumer group already exists"
                );
            } else {
                return Err(e.into());
            }
        }
    }

    Ok(())
}

/// Read message from a Redis stream entry.
#[derive(Debug)]
pub struct StreamMessage {
    /// Stream entry ID.
    pub id: String,

    /// Parsed LeaderDeltaV1 message.
    pub delta: LeaderDeltaV1,
}

/// Read leader deltas from the stream using XREADGROUP.
pub async fn read_leader_deltas(
    conn: &mut redis::aio::MultiplexedConnection,
    consumer_name: &str,
    count: usize,
    block_ms: u64,
) -> Result<Vec<StreamMessage>> {
    // XREADGROUP GROUP portfolio_engine_cg consumer_name COUNT count BLOCK block_ms STREAMS leader.delta.v1 >
    let result: redis::RedisResult<Vec<redis::Value>> = redis::cmd("XREADGROUP")
        .arg("GROUP")
        .arg(CONSUMER_GROUP)
        .arg(consumer_name)
        .arg("COUNT")
        .arg(count)
        .arg("BLOCK")
        .arg(block_ms)
        .arg("STREAMS")
        .arg(LEADER_DELTA_STREAM)
        .arg(">")
        .query_async(conn)
        .await;

    let raw_result = match result {
        Ok(r) => r,
        Err(e) => {
            // Handle timeout (nil response)
            if e.kind() == redis::ErrorKind::TypeError {
                return Ok(vec![]);
            }
            return Err(e.into());
        }
    };

    // Parse the XREADGROUP response
    // Format: [[stream_name, [[id, [field, value, ...]], ...]]]
    let mut messages = Vec::new();

    if raw_result.is_empty() {
        return Ok(messages);
    }

    // Extract stream data
    // redis 0.24.0 uses Bulk for arrays and Data for byte strings
    if let Some(redis::Value::Bulk(stream_data)) = raw_result.first() {
        if stream_data.len() >= 2 {
            if let redis::Value::Bulk(entries) = &stream_data[1] {
                for entry in entries {
                    if let redis::Value::Bulk(entry_data) = entry {
                        if entry_data.len() >= 2 {
                            // Get stream ID
                            let id = match &entry_data[0] {
                                redis::Value::Data(b) => {
                                    String::from_utf8_lossy(b).to_string()
                                }
                                _ => continue,
                            };

                            // Get fields (expecting [field, value, ...])
                            if let redis::Value::Bulk(fields) = &entry_data[1] {
                                // Find payload field
                                let mut payload_str: Option<String> = None;
                                let mut i = 0;
                                while i < fields.len() - 1 {
                                    if let redis::Value::Data(key) = &fields[i] {
                                        if key == b"payload" {
                                            if let redis::Value::Data(value) = &fields[i + 1] {
                                                payload_str =
                                                    Some(String::from_utf8_lossy(value).to_string());
                                            }
                                        }
                                    }
                                    i += 2;
                                }

                                if let Some(payload) = payload_str {
                                    match serde_json::from_str::<LeaderDeltaV1>(&payload) {
                                        Ok(delta) => {
                                            messages.push(StreamMessage { id, delta });
                                        }
                                        Err(e) => {
                                            tracing::warn!(
                                                stream_id = %id,
                                                error = %e,
                                                "Failed to parse LeaderDeltaV1, skipping"
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(messages)
}

/// Acknowledge a message in the stream.
pub async fn ack_message(
    conn: &mut redis::aio::MultiplexedConnection,
    stream_id: &str,
) -> Result<()> {
    let _: i64 = redis::cmd("XACK")
        .arg(LEADER_DELTA_STREAM)
        .arg(CONSUMER_GROUP)
        .arg(stream_id)
        .query_async(conn)
        .await?;

    tracing::debug!(stream_id = %stream_id, "Acknowledged message");

    Ok(())
}

/// Publish a rebalance plan to the downstream stream.
/// Pushes token_ids to clob_ws.subscribe_tokens first so clob_ws can subscribe before
/// execution_engine consumes the plan (reduces "book not in cache" skips).
pub async fn publish_rebalance_plan(
    conn: &mut redis::aio::MultiplexedConnection,
    plan: &RebalancePlanV1,
) -> Result<String> {
    // Notify clob_ws to subscribe to these tokens before we publish the plan,
    // so books have time to appear in Redis before execution_engine reads the plan.
    let token_ids: Vec<String> = plan
        .targets
        .iter()
        .map(|t| t.token_id.clone())
        .filter(|id| !id.is_empty())
        .collect();
    if !token_ids.is_empty() {
        let token_payload = serde_json::to_string(&token_ids).unwrap_or_default();
        if let Err(e) = redis::cmd("XADD")
            .arg(SUBSCRIBE_TOKENS_STREAM)
            .arg("*")
            .arg("token_ids")
            .arg(&token_payload)
            .query_async::<_, String>(conn)
            .await
        {
            tracing::warn!(
                error = %e,
                "Failed to push token_ids to subscribe stream (clob_ws on-demand books)"
            );
        }
    }

    // Use to_stream_json to exclude source_tx_hash, source_log_index, source_token_id
    // to comply with JSON schema (additionalProperties: false)
    let payload = plan.to_stream_json()?;

    // XADD portfolio.rebalance_plan.v1 * payload <json>
    let stream_id: String = redis::cmd("XADD")
        .arg(REBALANCE_PLAN_STREAM)
        .arg("*")
        .arg("payload")
        .arg(&payload)
        .query_async(conn)
        .await?;

    tracing::debug!(
        stream = REBALANCE_PLAN_STREAM,
        stream_id = %stream_id,
        plan_id = %plan.plan_id,
        relationship_id = %plan.relationship_id,
        "Published rebalance plan"
    );

    Ok(stream_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stream_constants() {
        assert_eq!(LEADER_DELTA_STREAM, "leader.delta.v1");
        assert_eq!(REBALANCE_PLAN_STREAM, "portfolio.rebalance_plan.v1");
        assert_eq!(SUBSCRIBE_TOKENS_STREAM, "clob_ws.subscribe_tokens");
        assert_eq!(CONSUMER_GROUP, "portfolio_engine_cg");
        assert_eq!(DOWNSTREAM_CONSUMER_GROUP, "execution_engine_cg");
    }

    #[tokio::test]
    #[ignore]
    async fn test_ensure_downstream_consumer_group() {
        // Load .env from project root
        dotenv::dotenv().ok();
        let _ = dotenv::from_path("../../.env");
        let _ = dotenv::from_path("../.env");
        
        let redis_url = std::env::var("REDIS_URL").expect("REDIS_URL must be set");
        let client = redis::Client::open(redis_url).unwrap();
        let mut conn = client.get_multiplexed_async_connection().await.unwrap();

        // Should succeed (creates or already exists)
        ensure_downstream_consumer_group(&mut conn).await.unwrap();
    }

    #[tokio::test]
    #[ignore]
    async fn test_ensure_upstream_consumer_group() {
        // Load .env from project root
        dotenv::dotenv().ok();
        let _ = dotenv::from_path("../../.env");
        let _ = dotenv::from_path("../.env");
        
        let redis_url = std::env::var("REDIS_URL").expect("REDIS_URL must be set");
        let client = redis::Client::open(redis_url).unwrap();
        let mut conn = client.get_multiplexed_async_connection().await.unwrap();

        // Should succeed (creates or already exists)
        ensure_upstream_consumer_group(&mut conn).await.unwrap();
    }

    #[tokio::test]
    #[ignore]
    async fn test_read_leader_deltas_empty() {
        // Load .env from project root
        dotenv::dotenv().ok();
        let _ = dotenv::from_path("../../.env");
        let _ = dotenv::from_path("../.env");
        
        let redis_url = std::env::var("REDIS_URL").expect("REDIS_URL must be set");
        let client = redis::Client::open(redis_url).unwrap();
        let mut conn = client.get_multiplexed_async_connection().await.unwrap();

        // Ensure consumer group exists first
        ensure_upstream_consumer_group(&mut conn).await.unwrap();

        // Read with very short timeout - should return empty
        let messages = read_leader_deltas(&mut conn, "test_consumer", 1, 100)
            .await
            .unwrap();

        // Might be empty or have messages depending on stream state
        println!("Read {} messages", messages.len());
    }

    // ==================== Unit Tests (No Redis Required) ====================

    #[test]
    fn test_stream_message_structure() {
        // Verify StreamMessage can be created
        let delta = crate::types::LeaderDeltaV1 {
            schema: "LeaderDeltaV1".to_string(),
            leader_id: uuid::Uuid::new_v4(),
            leader_proxy_wallet: "0xleader".to_string(),
            block_number: 1000,
            tx_hash: "0xabc".to_string(),
            log_index: 5,
            deltas: vec![],
            observed_at_ms: 1234567890,
        };

        let msg = StreamMessage {
            id: "123-0".to_string(),
            delta,
        };

        assert_eq!(msg.id, "123-0");
        assert_eq!(msg.delta.tx_hash, "0xabc");
    }

    #[test]
    fn test_publish_uses_stream_json() {
        use crate::types::{PlanReason, RebalancePlanV1, TargetPositionItem};
        use rust_decimal_macros::dec;
        use uuid::Uuid;

        let plan = RebalancePlanV1::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            dec!(0.5),
            vec![],
            PlanReason::LeaderDelta,
            Some("0xtest".to_string()), // Should be excluded from stream JSON
            Some(42),
            Some("token_42".to_string()),
        );

        // Verify to_stream_json excludes tracking fields
        let stream_json = plan.to_stream_json().unwrap();
        assert!(!stream_json.contains("source_tx_hash"));
        assert!(!stream_json.contains("source_log_index"));
        assert!(stream_json.contains("RebalancePlanV1"));
    }
}
