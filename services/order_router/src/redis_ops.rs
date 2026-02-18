//! Redis operations for the Order Router service.

use crate::error::Result;
use crate::types::{FillEventV1, OrderIntentV1, OrderSubmitResultV1};

/// Redis stream for order intents (consumed).
pub const ORDER_INTENT_STREAM: &str = "execution.order_intent.v1";

/// Redis stream for fill events (consumed).
pub const FILL_EVENT_STREAM: &str = "execution.fill_event.v1";

/// Redis stream for order submit results (produced).
pub const ORDER_SUBMIT_RESULT_STREAM: &str = "execution.order_submit_result.v1";

/// Consumer group name for this service.
pub const CONSUMER_GROUP: &str = "order_router_cg";

/// Stream message wrapper for order intents.
#[derive(Debug, Clone)]
pub struct OrderIntentMessage {
    /// Stream entry ID.
    pub id: String,

    /// Parsed OrderIntentV1 message.
    pub intent: OrderIntentV1,
}

/// Stream message wrapper for fill events.
#[derive(Debug, Clone)]
pub struct FillEventMessage {
    /// Stream entry ID.
    pub id: String,

    /// Parsed FillEventV1 message.
    pub fill: FillEventV1,
}

/// Ensure consumer groups exist for both streams.
pub async fn ensure_consumer_groups(
    conn: &mut redis::aio::MultiplexedConnection,
) -> Result<()> {
    // Create consumer group for order intents
    let result1: redis::RedisResult<()> = redis::cmd("XGROUP")
        .arg("CREATE")
        .arg(ORDER_INTENT_STREAM)
        .arg(CONSUMER_GROUP)
        .arg("0")
        .arg("MKSTREAM")
        .query_async(conn)
        .await;

    match result1 {
        Ok(()) => {
            tracing::info!(
                stream = ORDER_INTENT_STREAM,
                group = CONSUMER_GROUP,
                "Created consumer group"
            );
        }
        Err(e) => {
            if e.to_string().contains("BUSYGROUP") {
                tracing::debug!(
                    stream = ORDER_INTENT_STREAM,
                    group = CONSUMER_GROUP,
                    "Consumer group already exists"
                );
            } else {
                return Err(e.into());
            }
        }
    }

    // Create consumer group for fill events
    let result2: redis::RedisResult<()> = redis::cmd("XGROUP")
        .arg("CREATE")
        .arg(FILL_EVENT_STREAM)
        .arg(CONSUMER_GROUP)
        .arg("0")
        .arg("MKSTREAM")
        .query_async(conn)
        .await;

    match result2 {
        Ok(()) => {
            tracing::info!(
                stream = FILL_EVENT_STREAM,
                group = CONSUMER_GROUP,
                "Created consumer group"
            );
        }
        Err(e) => {
            if e.to_string().contains("BUSYGROUP") {
                tracing::debug!(
                    stream = FILL_EVENT_STREAM,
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

/// Parse XREADGROUP response for OrderIntentV1 messages.
fn parse_order_intent_messages(raw_result: Vec<redis::Value>) -> Result<Vec<OrderIntentMessage>> {
    let mut messages = Vec::new();

    if raw_result.is_empty() {
        return Ok(messages);
    }

    // Parse the XREADGROUP response: [[stream_name, [[id, [field, value, ...]], ...]]]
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
                                    match serde_json::from_str::<OrderIntentV1>(&payload) {
                                        Ok(intent) => {
                                            messages.push(OrderIntentMessage { id, intent });
                                        }
                                        Err(e) => {
                                            tracing::warn!(
                                                stream_id = %id,
                                                error = %e,
                                                "Failed to parse OrderIntentV1, skipping"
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

/// Read order intents from the stream using XREADGROUP.
/// First tries to read pending messages (using "0"), then new messages (using ">").
pub async fn read_order_intents(
    conn: &mut redis::aio::MultiplexedConnection,
    consumer_name: &str,
    count: usize,
    block_ms: u64,
) -> Result<Vec<OrderIntentMessage>> {
    // First, try to read pending messages (messages that were read but not ACKed)
    let pending_result: redis::RedisResult<Vec<redis::Value>> = redis::cmd("XREADGROUP")
        .arg("GROUP")
        .arg(CONSUMER_GROUP)
        .arg(consumer_name)
        .arg("COUNT")
        .arg(count)
        .arg("STREAMS")
        .arg(ORDER_INTENT_STREAM)
        .arg("0")
        .query_async(conn)
        .await;

    // Parse pending messages if any
    if let Ok(raw_result) = pending_result {
        let pending_messages = parse_order_intent_messages(raw_result)?;
        if !pending_messages.is_empty() {
            tracing::debug!(
                count = pending_messages.len(),
                "Reading pending order intents"
            );
            return Ok(pending_messages);
        }
    }

    // No pending messages, read new messages
    let result: redis::RedisResult<Vec<redis::Value>> = redis::cmd("XREADGROUP")
        .arg("GROUP")
        .arg(CONSUMER_GROUP)
        .arg(consumer_name)
        .arg("COUNT")
        .arg(count)
        .arg("BLOCK")
        .arg(block_ms)
        .arg("STREAMS")
        .arg(ORDER_INTENT_STREAM)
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

    parse_order_intent_messages(raw_result)
}

/// Parse XREADGROUP response for FillEventV1 messages.
fn parse_fill_event_messages(raw_result: Vec<redis::Value>) -> Result<Vec<FillEventMessage>> {
    let mut messages = Vec::new();

    if raw_result.is_empty() {
        return Ok(messages);
    }

    // Parse the XREADGROUP response: [[stream_name, [[id, [field, value, ...]], ...]]]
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
                                    match serde_json::from_str::<FillEventV1>(&payload) {
                                        Ok(fill) => {
                                            messages.push(FillEventMessage { id, fill });
                                        }
                                        Err(e) => {
                                            tracing::warn!(
                                                stream_id = %id,
                                                error = %e,
                                                "Failed to parse FillEventV1, skipping"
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

/// Read fill events from the stream using XREADGROUP.
/// First tries to read pending messages (using "0"), then new messages (using ">").
pub async fn read_fill_events(
    conn: &mut redis::aio::MultiplexedConnection,
    consumer_name: &str,
    count: usize,
    block_ms: u64,
) -> Result<Vec<FillEventMessage>> {
    // First, try to read pending messages (messages that were read but not ACKed)
    let pending_result: redis::RedisResult<Vec<redis::Value>> = redis::cmd("XREADGROUP")
        .arg("GROUP")
        .arg(CONSUMER_GROUP)
        .arg(consumer_name)
        .arg("COUNT")
        .arg(count)
        .arg("STREAMS")
        .arg(FILL_EVENT_STREAM)
        .arg("0")
        .query_async(conn)
        .await;

    // Parse pending messages if any
    if let Ok(raw_result) = pending_result {
        let pending_messages = parse_fill_event_messages(raw_result)?;
        if !pending_messages.is_empty() {
            tracing::debug!(
                count = pending_messages.len(),
                "Reading pending fill events"
            );
            return Ok(pending_messages);
        }
    }

    // No pending messages, read new messages
    let result: redis::RedisResult<Vec<redis::Value>> = redis::cmd("XREADGROUP")
        .arg("GROUP")
        .arg(CONSUMER_GROUP)
        .arg(consumer_name)
        .arg("COUNT")
        .arg(count)
        .arg("BLOCK")
        .arg(block_ms)
        .arg("STREAMS")
        .arg(FILL_EVENT_STREAM)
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

    parse_fill_event_messages(raw_result)
}

/// Publish order submit result to stream.
pub async fn publish_order_submit_result(
    conn: &mut redis::aio::MultiplexedConnection,
    result: &OrderSubmitResultV1,
) -> Result<String> {
    let payload = serde_json::to_string(result)?;

    let stream_id: String = redis::cmd("XADD")
        .arg(ORDER_SUBMIT_RESULT_STREAM)
        .arg("*")
        .arg("payload")
        .arg(&payload)
        .query_async(conn)
        .await?;

    tracing::debug!(
        stream = ORDER_SUBMIT_RESULT_STREAM,
        stream_id = %stream_id,
        client_order_id = %result.client_order_id,
        status = ?result.status,
        "Published order submit result"
    );

    Ok(stream_id)
}

/// Acknowledge a message in a stream.
pub async fn ack_message(
    conn: &mut redis::aio::MultiplexedConnection,
    stream: &str,
    message_id: &str,
) -> Result<()> {
    let _: i64 = redis::cmd("XACK")
        .arg(stream)
        .arg(CONSUMER_GROUP)
        .arg(message_id)
        .query_async(conn)
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stream_constants() {
        assert_eq!(ORDER_INTENT_STREAM, "execution.order_intent.v1");
        assert_eq!(FILL_EVENT_STREAM, "execution.fill_event.v1");
        assert_eq!(ORDER_SUBMIT_RESULT_STREAM, "execution.order_submit_result.v1");
        assert_eq!(CONSUMER_GROUP, "order_router_cg");
    }
}
