//! Redis operations for the Execution Engine service.

use crate::error::Result;
use crate::types::BookCache;
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::str::FromStr;

/// Redis stream for rebalance plans (consumed).
pub const REBALANCE_PLAN_STREAM: &str = "portfolio.rebalance_plan.v1";

/// Redis stream for order intents (produced).
pub const ORDER_INTENT_STREAM: &str = "execution.order_intent.v1";

/// Stream to notify clob_ws to subscribe to token IDs (so books are in cache before we read them).
pub const SUBSCRIBE_TOKENS_STREAM: &str = "clob_ws.subscribe_tokens";

/// Redis set of token IDs in resolved markets (written by clob_ws from WS market_resolved).
pub const RESOLVED_TOKEN_IDS_KEY: &str = "resolved_token_ids";

/// Consumer group name for this service.
pub const CONSUMER_GROUP: &str = "execution_engine_cg";

/// RebalancePlanV1 message from stream (we'll use the type from portfolio_engine crate).
/// For now, we'll deserialize it directly from JSON.
pub type RebalancePlanV1 = serde_json::Value;

/// Stream message wrapper.
#[derive(Debug)]
pub struct StreamMessage {
    /// Stream entry ID.
    pub id: String,

    /// Parsed RebalancePlanV1 message.
    pub plan: RebalancePlanV1,
}

/// Ensure the consumer group exists on the rebalance plan stream.
pub async fn ensure_consumer_group(
    conn: &mut redis::aio::MultiplexedConnection,
) -> Result<()> {
    let result: redis::RedisResult<()> = redis::cmd("XGROUP")
        .arg("CREATE")
        .arg(REBALANCE_PLAN_STREAM)
        .arg(CONSUMER_GROUP)
        .arg("0")
        .arg("MKSTREAM")
        .query_async(conn)
        .await;

    match result {
        Ok(()) => {
            tracing::info!(
                stream = REBALANCE_PLAN_STREAM,
                group = CONSUMER_GROUP,
                "Created consumer group"
            );
        }
        Err(e) => {
            if e.to_string().contains("BUSYGROUP") {
                tracing::debug!(
                    stream = REBALANCE_PLAN_STREAM,
                    group = CONSUMER_GROUP,
                    "Consumer group already exists"
                );
            } else {
                return Err(e.into());
            }
        }
    }

    Ok(())
}

/// Returns true if the token belongs to a resolved market (from CLOB WS market_resolved).
pub async fn is_token_resolved(
    conn: &mut redis::aio::MultiplexedConnection,
    token_id: &str,
) -> Result<bool> {
    let b: bool = redis::cmd("SISMEMBER")
        .arg(RESOLVED_TOKEN_IDS_KEY)
        .arg(token_id)
        .query_async(conn)
        .await?;
    Ok(b)
}

/// Push token IDs to clob_ws.subscribe_tokens so clob_ws subscribes before we look for books.
/// Call this when we receive a plan so order of ops is: we request subscription → then we poll for books.
pub async fn push_subscribe_tokens(
    conn: &mut redis::aio::MultiplexedConnection,
    token_ids: &[String],
) -> Result<()> {
    if token_ids.is_empty() {
        return Ok(());
    }
    let payload = serde_json::to_string(token_ids).unwrap_or_default();
    let _: Option<String> = redis::cmd("XADD")
        .arg(SUBSCRIBE_TOKENS_STREAM)
        .arg("*")
        .arg("token_ids")
        .arg(&payload)
        .query_async(conn)
        .await?;
    Ok(())
}

/// Read rebalance plans from the stream using XREADGROUP.
pub async fn read_rebalance_plans(
    conn: &mut redis::aio::MultiplexedConnection,
    consumer_name: &str,
    count: usize,
    block_ms: u64,
) -> Result<Vec<StreamMessage>> {
    let result: redis::RedisResult<Vec<redis::Value>> = redis::cmd("XREADGROUP")
        .arg("GROUP")
        .arg(CONSUMER_GROUP)
        .arg(consumer_name)
        .arg("COUNT")
        .arg(count)
        .arg("BLOCK")
        .arg(block_ms)
        .arg("STREAMS")
        .arg(REBALANCE_PLAN_STREAM)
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
    let mut messages = Vec::new();

    if raw_result.is_empty() {
        return Ok(messages);
    }

    // Extract stream data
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
                                    match serde_json::from_str::<serde_json::Value>(&payload) {
                                        Ok(plan) => {
                                            messages.push(StreamMessage { id, plan });
                                        }
                                        Err(e) => {
                                            tracing::warn!(
                                                stream_id = %id,
                                                error = %e,
                                                "Failed to parse RebalancePlanV1, skipping"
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

/// Write book cache to Redis so clob_ws and future reads see it.
pub async fn set_book_cache(
    conn: &mut redis::aio::MultiplexedConnection,
    token_id: &str,
    book: &BookCache,
) -> Result<()> {
    use redis::AsyncCommands;
    let cache_key = format!("book:{}", token_id);
    let _: () = conn
        .hset(
            &cache_key,
            "best_bid_price",
            book.best_bid_price.as_ref().map(ToString::to_string).unwrap_or_default(),
        )
        .await?;
    let _: () = conn
        .hset(
            &cache_key,
            "best_bid_size",
            book.best_bid_size.as_ref().map(ToString::to_string).unwrap_or_default(),
        )
        .await?;
    let _: () = conn
        .hset(
            &cache_key,
            "best_ask_price",
            book.best_ask_price.as_ref().map(ToString::to_string).unwrap_or_default(),
        )
        .await?;
    let _: () = conn
        .hset(
            &cache_key,
            "best_ask_size",
            book.best_ask_size.as_ref().map(ToString::to_string).unwrap_or_default(),
        )
        .await?;
    let _: () = conn
        .hset(&cache_key, "timestamp_ms", book.timestamp_ms.to_string())
        .await?;
    Ok(())
}

/// Convert CLOB BookSnapshot to our BookCache (best bid/ask only).
/// Uses best_bid/best_ask from snapshot; if not sorted, takes best by price.
pub fn book_snapshot_to_cache(snapshot: clob::BookSnapshot) -> BookCache {
    let best_bid = snapshot
        .bids
        .iter()
        .max_by(|a, b| a.price.cmp(&b.price));
    let best_ask = snapshot
        .asks
        .iter()
        .min_by(|a, b| a.price.cmp(&b.price));
    BookCache {
        best_bid_price: best_bid.map(|l| l.price),
        best_bid_size: best_bid.map(|l| l.size),
        best_ask_price: best_ask.map(|l| l.price),
        best_ask_size: best_ask.map(|l| l.size),
        timestamp_ms: snapshot.timestamp_ms,
    }
}

/// Get book cache from Redis for a token.
/// Uses trimmed token_id so the key matches clob_ws writes (asset_id from WS may differ in whitespace).
pub async fn get_book_cache(
    conn: &mut redis::aio::MultiplexedConnection,
    token_id: &str,
) -> Result<Option<BookCache>> {
    let token_id = token_id.trim();
    let cache_key = format!("book:{}", token_id);

    let result: redis::RedisResult<HashMap<String, String>> = redis::cmd("HGETALL")
        .arg(&cache_key)
        .query_async(conn)
        .await;

    let hash = match result {
        Ok(h) => h,
        Err(e) => {
            tracing::warn!(
                token_id = %token_id,
                error = %e,
                "Failed to get book cache from Redis"
            );
            return Ok(None);
        }
    };

    if hash.is_empty() {
        return Ok(None);
    }

    // Parse fields
    let best_bid_price = hash
        .get("best_bid_price")
        .and_then(|s| Decimal::from_str(s).ok());
    let best_bid_size = hash
        .get("best_bid_size")
        .and_then(|s| Decimal::from_str(s).ok());
    let best_ask_price = hash
        .get("best_ask_price")
        .and_then(|s| Decimal::from_str(s).ok());
    let best_ask_size = hash
        .get("best_ask_size")
        .and_then(|s| Decimal::from_str(s).ok());
    let timestamp_ms = hash
        .get("timestamp_ms")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);

    Ok(Some(BookCache {
        best_bid_price,
        best_bid_size,
        best_ask_price,
        best_ask_size,
        timestamp_ms,
    }))
}

/// Publish an order intent to the downstream stream.
pub async fn publish_order_intent(
    conn: &mut redis::aio::MultiplexedConnection,
    intent: &crate::types::OrderIntentV1,
) -> Result<String> {
    let payload = serde_json::to_string(intent)?;

    // XADD execution.order_intent.v1 * payload <json>
    let stream_id: String = redis::cmd("XADD")
        .arg(ORDER_INTENT_STREAM)
        .arg("*")
        .arg("payload")
        .arg(&payload)
        .query_async(conn)
        .await?;

    tracing::debug!(
        stream = ORDER_INTENT_STREAM,
        stream_id = %stream_id,
        client_order_id = %intent.client_order_id,
        "Published order intent"
    );

    Ok(stream_id)
}

/// Acknowledge a message in the stream.
pub async fn ack_message(
    conn: &mut redis::aio::MultiplexedConnection,
    stream_id: &str,
) -> Result<()> {
    let _: i64 = redis::cmd("XACK")
        .arg(REBALANCE_PLAN_STREAM)
        .arg(CONSUMER_GROUP)
        .arg(stream_id)
        .query_async(conn)
        .await?;

    tracing::debug!(stream_id = %stream_id, "Acknowledged message");

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stream_constants() {
        assert_eq!(REBALANCE_PLAN_STREAM, "portfolio.rebalance_plan.v1");
        assert_eq!(ORDER_INTENT_STREAM, "execution.order_intent.v1");
        assert_eq!(CONSUMER_GROUP, "execution_engine_cg");
    }

    #[test]
    fn test_book_cache_key_format() {
        let token_id = "pm_token_123";
        let expected_key = format!("book:{}", token_id);
        assert_eq!(expected_key, "book:pm_token_123");
    }
}

