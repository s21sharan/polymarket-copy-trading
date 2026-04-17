//! Partial fill retry logic.
//!
//! Periodically scans for expired orders that are ACCEPTED or PARTIALLY_FILLED,
//! computes the unfilled remainder, and publishes a new OrderIntentV1 for the
//! remainder. Works for both mock and real CLOB orders.

use chrono::Utc;
use rust_decimal::Decimal;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

use crate::db::{get_expired_unfilled_orders, count_recent_orders_for_token, update_order_status, UnfilledOrder};
use crate::error::Result;
use crate::redis_ops::ORDER_INTENT_STREAM;
use clob::{OrderIntentV1, OrderType, Side};

/// Maximum number of orders for the same relationship+token in a 10-minute
/// window before we stop retrying. Prevents infinite retry loops.
///
/// **Temporarily 1** (effectively disables retries beyond the original attempt):
/// fill detection is currently broken because `clob_ws` only connects to the
/// public `/ws/market` channel, not the authenticated `/ws/user` channel.
/// Every successfully filled FAK order looks "unfilled" to our DB because
/// `execution.fill_event.v1` stays empty — retrying then DOUBLE-FILLS on CLOB.
/// Raise back to a sensible value (e.g. 5) once `/ws/user` auth is in place.
const MAX_RETRIES_PER_WINDOW: i64 = 1;

/// Time window (minutes) for counting recent orders to cap retries.
const RETRY_WINDOW_MINUTES: i32 = 10;

/// Minimum unfilled size worth retrying (avoid dust orders).
const MIN_RETRY_SIZE: &str = "0.01";

/// FAK expiry duration added to retry intents (milliseconds).
const RETRY_EXPIRY_MS: i64 = 1500;

/// Decision made for a single unfilled order.
#[derive(Debug, Clone, PartialEq)]
pub enum RetryDecision {
    /// Publish a retry intent for the given unfilled size.
    Retry { unfilled: Decimal },
    /// Skip — unfilled amount is dust.
    SkipDust { unfilled: Decimal },
    /// Skip — retry cap reached.
    SkipMaxRetries { recent_count: i64 },
    /// Skip — side string is invalid.
    SkipInvalidSide { side: String },
}

/// Pure decision: should we retry this order?
pub fn evaluate_retry(
    order: &UnfilledOrder,
    recent_count: i64,
) -> RetryDecision {
    let unfilled = order.order_size - order.total_filled;
    let min_size: Decimal = MIN_RETRY_SIZE.parse().unwrap();

    if unfilled < min_size {
        return RetryDecision::SkipDust { unfilled };
    }

    if recent_count >= MAX_RETRIES_PER_WINDOW {
        return RetryDecision::SkipMaxRetries { recent_count };
    }

    match order.side.as_str() {
        "BUY" | "SELL" => RetryDecision::Retry { unfilled },
        _ => RetryDecision::SkipInvalidSide {
            side: order.side.clone(),
        },
    }
}

/// Parse a side string into the `Side` enum.
fn parse_side(s: &str) -> Option<Side> {
    match s {
        "BUY" => Some(Side::Buy),
        "SELL" => Some(Side::Sell),
        _ => None,
    }
}

/// Parse an order type string into the `OrderType` enum.
fn parse_order_type(s: &str) -> OrderType {
    match s {
        "FAK" => OrderType::Fak,
        "FOK" => OrderType::Fok,
        "GTC" => OrderType::Gtc,
        _ => OrderType::Fak,
    }
}

/// Build a retry OrderIntentV1 for the unfilled portion of an expired order.
pub fn build_retry_intent(order: &UnfilledOrder, unfilled: Decimal) -> Option<OrderIntentV1> {
    let side = parse_side(&order.side)?;
    let order_type = parse_order_type(&order.order_type);
    let expires_at_ms = Utc::now().timestamp_millis() + RETRY_EXPIRY_MS;

    Some(OrderIntentV1 {
        schema: "OrderIntentV1".to_string(),
        plan_id: order.plan_id,
        relationship_id: order.relationship_id,
        client_order_id: Uuid::new_v4(),
        market_id: order.market_id.clone(),
        token_id: order.token_id.clone(),
        side,
        size: unfilled,
        order_type,
        limit_price: order.limit_price,
        max_slippage_bps: order.max_slippage_bps as u16,
        expires_at_ms,
    })
}

/// Scan for expired unfilled orders and publish retry intents for the remainder.
///
/// Returns the number of retry intents published.
pub async fn retry_unfilled_orders(
    db: &Arc<PgPool>,
    redis_conn: &mut redis::aio::MultiplexedConnection,
) -> Result<usize> {
    let stale_orders = get_expired_unfilled_orders(db, 20).await?;

    if stale_orders.is_empty() {
        return Ok(0);
    }

    tracing::info!(
        count = stale_orders.len(),
        "Found expired unfilled orders for retry"
    );

    let mut retried = 0;

    for order in &stale_orders {
        let recent_count = count_recent_orders_for_token(
            db,
            order.relationship_id,
            &order.token_id,
            RETRY_WINDOW_MINUTES,
        )
        .await?;

        let decision = evaluate_retry(order, recent_count);

        match decision {
            RetryDecision::SkipDust { unfilled } => {
                tracing::debug!(
                    client_order_id = %order.client_order_id,
                    unfilled = %unfilled,
                    "Unfilled amount below minimum, marking EXPIRED"
                );
                update_order_status(db, order.client_order_id, "EXPIRED", None, None).await?;
            }
            RetryDecision::SkipMaxRetries { recent_count } => {
                tracing::warn!(
                    client_order_id = %order.client_order_id,
                    relationship_id = %order.relationship_id,
                    token_id = %order.token_id,
                    recent_count = recent_count,
                    "Max retries reached for token, marking EXPIRED"
                );
                update_order_status(db, order.client_order_id, "EXPIRED", None, None).await?;
            }
            RetryDecision::SkipInvalidSide { ref side } => {
                tracing::error!(side = %side, "Unknown side, skipping retry");
                update_order_status(db, order.client_order_id, "EXPIRED", None, None).await?;
            }
            RetryDecision::Retry { unfilled } => {
                let retry_intent = match build_retry_intent(order, unfilled) {
                    Some(intent) => intent,
                    None => {
                        update_order_status(db, order.client_order_id, "EXPIRED", None, None)
                            .await?;
                        continue;
                    }
                };

                let new_client_order_id = retry_intent.client_order_id;
                let payload = serde_json::to_string(&retry_intent)?;

                // Mark the original order as EXPIRED BEFORE publishing the retry intent.
                // If we published first, a crash between XADD and status update would
                // leave the original order in PARTIALLY_FILLED, and the next retry cycle
                // would generate a DUPLICATE retry intent for the same unfilled amount.
                // Better to accept potential loss of retry (if XADD fails) than duplicate
                // orders hitting the exchange.
                update_order_status(db, order.client_order_id, "EXPIRED", None, None).await?;

                let stream_id: String = match redis::cmd("XADD")
                    .arg(ORDER_INTENT_STREAM)
                    .arg("*")
                    .arg("payload")
                    .arg(&payload)
                    .query_async(redis_conn)
                    .await
                {
                    Ok(id) => id,
                    Err(e) => {
                        tracing::error!(
                            error = %e,
                            original_order = %order.client_order_id,
                            unfilled_size = %unfilled,
                            "Failed to publish retry intent; original marked EXPIRED, unfilled amount lost"
                        );
                        return Err(crate::error::OrderRouterError::Redis(e));
                    }
                };

                tracing::info!(
                    original_order = %order.client_order_id,
                    retry_order = %new_client_order_id,
                    unfilled_size = %unfilled,
                    total_filled = %order.total_filled,
                    order_size = %order.order_size,
                    stream_id = %stream_id,
                    "Published partial fill retry intent"
                );

                retried += 1;
            }
        }
    }

    Ok(retried)
}

/// Run the partial fill retry loop. Scans every `interval` for expired unfilled
/// orders and re-submits them.
pub async fn run_retry_loop(
    db: Arc<PgPool>,
    redis_url: String,
    interval: tokio::time::Duration,
    mut shutdown_rx: tokio::sync::broadcast::Receiver<()>,
) -> anyhow::Result<()> {
    tracing::info!(
        interval_secs = interval.as_secs(),
        "Starting partial fill retry loop"
    );

    let redis_client = redis::Client::open(redis_url)?;
    let mut redis_conn = redis_client.get_multiplexed_async_connection().await?;

    loop {
        if shutdown_rx.try_recv().is_ok() {
            tracing::info!("Shutdown signal received, stopping partial fill retry loop");
            break;
        }

        tokio::time::sleep(interval).await;

        match retry_unfilled_orders(&db, &mut redis_conn).await {
            Ok(0) => {} // Nothing to retry, quiet
            Ok(n) => {
                tracing::info!(retried = n, "Partial fill retry cycle complete");
            }
            Err(e) => {
                tracing::warn!(error = %e, "Partial fill retry cycle failed");
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    /// Helper to build an UnfilledOrder with sensible defaults.
    fn make_unfilled_order(
        order_size: Decimal,
        total_filled: Decimal,
        side: &str,
        order_type: &str,
    ) -> UnfilledOrder {
        UnfilledOrder {
            client_order_id: Uuid::new_v4(),
            relationship_id: Uuid::new_v4(),
            plan_id: Uuid::new_v4(),
            token_id: "token_abc".to_string(),
            market_id: "market_123".to_string(),
            side: side.to_string(),
            order_size,
            total_filled,
            limit_price: dec!(0.65),
            order_type: order_type.to_string(),
            max_slippage_bps: 75,
        }
    }

    // ---- evaluate_retry tests ----

    #[test]
    fn test_evaluate_retry_normal_partial_fill() {
        // Use 0 (the original order's count hasn't been included yet, or one less
        // than the cap) so this test works regardless of the current cap value.
        let order = make_unfilled_order(dec!(10), dec!(7), "BUY", "FAK");
        let decision = evaluate_retry(&order, MAX_RETRIES_PER_WINDOW - 1);
        assert_eq!(decision, RetryDecision::Retry { unfilled: dec!(3) });
    }

    #[test]
    fn test_evaluate_retry_zero_fills() {
        let order = make_unfilled_order(dec!(5), dec!(0), "SELL", "FAK");
        let decision = evaluate_retry(&order, 0);
        assert_eq!(decision, RetryDecision::Retry { unfilled: dec!(5) });
    }

    #[test]
    fn test_evaluate_retry_dust_skipped() {
        let order = make_unfilled_order(dec!(10), dec!(9.999), "BUY", "FAK");
        let decision = evaluate_retry(&order, 0);
        assert_eq!(
            decision,
            RetryDecision::SkipDust {
                unfilled: dec!(0.001)
            }
        );
    }

    #[test]
    fn test_evaluate_retry_exactly_min_size() {
        // Unfilled == 0.01 should be retried (not less-than)
        let order = make_unfilled_order(dec!(10), dec!(9.99), "BUY", "FAK");
        let decision = evaluate_retry(&order, 0);
        assert_eq!(decision, RetryDecision::Retry { unfilled: dec!(0.01) });
    }

    #[test]
    fn test_evaluate_retry_just_below_min_size() {
        let order = make_unfilled_order(dec!(10), dec!(9.995), "BUY", "FAK");
        let decision = evaluate_retry(&order, 0);
        assert_eq!(
            decision,
            RetryDecision::SkipDust {
                unfilled: dec!(0.005)
            }
        );
    }

    #[test]
    fn test_evaluate_retry_fully_filled_is_dust() {
        let order = make_unfilled_order(dec!(10), dec!(10), "BUY", "FAK");
        let decision = evaluate_retry(&order, 0);
        // unfilled = 0 which is < 0.01
        assert_eq!(
            decision,
            RetryDecision::SkipDust {
                unfilled: dec!(0)
            }
        );
    }

    #[test]
    fn test_evaluate_retry_max_retries_reached() {
        let order = make_unfilled_order(dec!(10), dec!(3), "BUY", "FAK");
        let decision = evaluate_retry(&order, 5);
        assert_eq!(
            decision,
            RetryDecision::SkipMaxRetries { recent_count: 5 }
        );
    }

    #[test]
    fn test_evaluate_retry_max_retries_exceeded() {
        let order = make_unfilled_order(dec!(10), dec!(3), "BUY", "FAK");
        let decision = evaluate_retry(&order, 100);
        assert_eq!(
            decision,
            RetryDecision::SkipMaxRetries { recent_count: 100 }
        );
    }

    #[test]
    fn test_evaluate_retry_just_under_max_retries() {
        // One below the cap should still retry, regardless of the cap value.
        let order = make_unfilled_order(dec!(10), dec!(3), "BUY", "FAK");
        let decision = evaluate_retry(&order, MAX_RETRIES_PER_WINDOW - 1);
        assert_eq!(decision, RetryDecision::Retry { unfilled: dec!(7) });
    }

    #[test]
    fn test_evaluate_retry_invalid_side() {
        let order = make_unfilled_order(dec!(10), dec!(3), "INVALID", "FAK");
        let decision = evaluate_retry(&order, 0);
        assert_eq!(
            decision,
            RetryDecision::SkipInvalidSide {
                side: "INVALID".to_string()
            }
        );
    }

    #[test]
    fn test_evaluate_retry_empty_side() {
        let order = make_unfilled_order(dec!(10), dec!(0), "", "FAK");
        let decision = evaluate_retry(&order, 0);
        assert_eq!(
            decision,
            RetryDecision::SkipInvalidSide {
                side: "".to_string()
            }
        );
    }

    #[test]
    fn test_evaluate_retry_sell_side() {
        let order = make_unfilled_order(dec!(10), dec!(4), "SELL", "FAK");
        let decision = evaluate_retry(&order, 0);
        assert_eq!(decision, RetryDecision::Retry { unfilled: dec!(6) });
    }

    #[test]
    fn test_evaluate_retry_dust_takes_priority_over_max_retries() {
        // Even if retries are maxed, dust check happens first
        let order = make_unfilled_order(dec!(10), dec!(9.999), "BUY", "FAK");
        let decision = evaluate_retry(&order, 100);
        assert_eq!(
            decision,
            RetryDecision::SkipDust {
                unfilled: dec!(0.001)
            }
        );
    }

    // ---- parse_side tests ----

    #[test]
    fn test_parse_side_buy() {
        assert_eq!(parse_side("BUY"), Some(Side::Buy));
    }

    #[test]
    fn test_parse_side_sell() {
        assert_eq!(parse_side("SELL"), Some(Side::Sell));
    }

    #[test]
    fn test_parse_side_invalid() {
        assert_eq!(parse_side("buy"), None);
        assert_eq!(parse_side(""), None);
        assert_eq!(parse_side("HOLD"), None);
    }

    // ---- parse_order_type tests ----

    #[test]
    fn test_parse_order_type_fak() {
        assert!(matches!(parse_order_type("FAK"), OrderType::Fak));
    }

    #[test]
    fn test_parse_order_type_fok() {
        assert!(matches!(parse_order_type("FOK"), OrderType::Fok));
    }

    #[test]
    fn test_parse_order_type_gtc() {
        assert!(matches!(parse_order_type("GTC"), OrderType::Gtc));
    }

    #[test]
    fn test_parse_order_type_unknown_defaults_to_fak() {
        assert!(matches!(parse_order_type("LIMIT"), OrderType::Fak));
        assert!(matches!(parse_order_type(""), OrderType::Fak));
    }

    // ---- build_retry_intent tests ----

    #[test]
    fn test_build_retry_intent_buy_fak() {
        let order = make_unfilled_order(dec!(10), dec!(7), "BUY", "FAK");
        let intent = build_retry_intent(&order, dec!(3)).unwrap();

        assert_eq!(intent.schema, "OrderIntentV1");
        assert_eq!(intent.plan_id, order.plan_id);
        assert_eq!(intent.relationship_id, order.relationship_id);
        assert_eq!(intent.market_id, "market_123");
        assert_eq!(intent.token_id, "token_abc");
        assert_eq!(intent.side, Side::Buy);
        assert_eq!(intent.size, dec!(3));
        assert!(matches!(intent.order_type, OrderType::Fak));
        assert_eq!(intent.limit_price, dec!(0.65));
        assert_eq!(intent.max_slippage_bps, 75);
        // New UUID, not reusing the original
        assert_ne!(intent.client_order_id, order.client_order_id);
        // Expiry should be ~1.5s in the future
        let now_ms = Utc::now().timestamp_millis();
        assert!(intent.expires_at_ms > now_ms);
        assert!(intent.expires_at_ms <= now_ms + RETRY_EXPIRY_MS + 100); // small tolerance
    }

    #[test]
    fn test_build_retry_intent_sell_gtc() {
        let order = make_unfilled_order(dec!(100), dec!(0), "SELL", "GTC");
        let intent = build_retry_intent(&order, dec!(100)).unwrap();

        assert_eq!(intent.side, Side::Sell);
        assert_eq!(intent.size, dec!(100));
        assert!(matches!(intent.order_type, OrderType::Gtc));
    }

    #[test]
    fn test_build_retry_intent_fok() {
        let order = make_unfilled_order(dec!(50), dec!(25), "BUY", "FOK");
        let intent = build_retry_intent(&order, dec!(25)).unwrap();
        assert!(matches!(intent.order_type, OrderType::Fok));
    }

    #[test]
    fn test_build_retry_intent_invalid_side_returns_none() {
        let order = make_unfilled_order(dec!(10), dec!(3), "INVALID", "FAK");
        assert!(build_retry_intent(&order, dec!(7)).is_none());
    }

    #[test]
    fn test_build_retry_intent_preserves_plan_and_relationship() {
        let order = make_unfilled_order(dec!(10), dec!(5), "BUY", "FAK");
        let intent = build_retry_intent(&order, dec!(5)).unwrap();
        assert_eq!(intent.plan_id, order.plan_id);
        assert_eq!(intent.relationship_id, order.relationship_id);
    }

    #[test]
    fn test_build_retry_intent_serializes_to_json() {
        let order = make_unfilled_order(dec!(10), dec!(8), "BUY", "FAK");
        let intent = build_retry_intent(&order, dec!(2)).unwrap();
        let json = serde_json::to_string(&intent).unwrap();
        assert!(json.contains("\"schema\":\"OrderIntentV1\""));
        assert!(json.contains("\"size\":\"2\""));
        assert!(json.contains("\"token_id\":\"token_abc\""));
    }

    #[test]
    fn test_build_retry_intent_unique_client_order_ids() {
        let order = make_unfilled_order(dec!(10), dec!(5), "BUY", "FAK");
        let intent1 = build_retry_intent(&order, dec!(5)).unwrap();
        let intent2 = build_retry_intent(&order, dec!(5)).unwrap();
        assert_ne!(intent1.client_order_id, intent2.client_order_id);
    }

    // ---- constants tests ----

    #[test]
    fn test_min_retry_size_parses() {
        let min: Decimal = MIN_RETRY_SIZE.parse().unwrap();
        assert_eq!(min, Decimal::new(1, 2));
    }

    #[test]
    fn test_constants() {
        assert!(MAX_RETRIES_PER_WINDOW > 0);
        assert!(RETRY_WINDOW_MINUTES > 0);
        assert!(RETRY_EXPIRY_MS > 0);
    }

    // ---- unfilled size calculation edge cases ----

    #[test]
    fn test_unfilled_size_precision() {
        // Verify no precision loss in unfilled calculation
        let order = make_unfilled_order(dec!(1.123456), dec!(0.999999), "BUY", "FAK");
        let decision = evaluate_retry(&order, 0);
        assert_eq!(
            decision,
            RetryDecision::Retry {
                unfilled: dec!(0.123457)
            }
        );
    }

    #[test]
    fn test_unfilled_size_large_order() {
        let order = make_unfilled_order(dec!(100000), dec!(99990), "SELL", "FAK");
        let decision = evaluate_retry(&order, 0);
        assert_eq!(
            decision,
            RetryDecision::Retry {
                unfilled: dec!(10)
            }
        );
    }

    #[test]
    fn test_unfilled_size_small_fractional() {
        let order = make_unfilled_order(dec!(0.05), dec!(0.02), "BUY", "FAK");
        let decision = evaluate_retry(&order, 0);
        assert_eq!(
            decision,
            RetryDecision::Retry {
                unfilled: dec!(0.03)
            }
        );
    }
}
