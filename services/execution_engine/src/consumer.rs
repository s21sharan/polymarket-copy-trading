//! Main consumer loop for the Execution Engine.
//! Books come from clob_ws (on-demand subscription when portfolio_engine publishes a plan).
//! Resolution comes from CLOB WS market_resolved (Redis resolved_token_ids).

use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;
use tokio::time::sleep;

use crate::config::Config;
use crate::db::{compute_exposure_from_rows, get_follower_position_rows, get_risk_limits};
use crate::error::{ExecutionEngineError, Result};
use crate::order_intent_generator::generate_order_intent;
use crate::redis_ops;
use crate::risk_checker::{check_risk_for_target, PrecomputedExposure};
use portfolio::Outcome;
use std::collections::HashMap;
use rust_decimal::Decimal;
use uuid::Uuid;

/// Target position item from RebalancePlanV1 (parsed from JSON).
#[derive(Debug, Clone, serde::Deserialize)]
#[allow(dead_code)]
struct TargetPositionItem {
    token_id: String,
    market_id: String,
    outcome: String, // "YES", "NO", "OTHER"
    #[serde(with = "rust_decimal::serde::str")]
    target_position: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    current_position: Decimal,
    #[serde(with = "rust_decimal::serde::str")]
    desired_delta: Decimal,
}

/// RebalancePlanV1 message (parsed from JSON).
#[derive(Debug, Clone, serde::Deserialize)]
#[allow(dead_code)]
struct RebalancePlanV1 {
    schema: String,
    plan_id: String,
    relationship_id: String,
    leader_id: String,
    follower_id: String,
    #[serde(with = "rust_decimal::serde::str")]
    scale: Decimal,
    targets: Vec<TargetPositionItem>,
    reason: String,
    created_at_ms: i64,
}

/// Run the main consumer loop.
/// Books are provided by clob_ws (subscribed on demand when plan is published).
pub async fn run(
    config: &Config,
    db_pool: Arc<PgPool>,
    redis_conn: &mut redis::aio::MultiplexedConnection,
    mut shutdown_rx: broadcast::Receiver<()>,
) -> Result<()> {
    tracing::info!(
        consumer_name = %config.consumer_name,
        max_slippage_bps = config.max_slippage_bps,
        book_stale_ms = config.book_stale_ms,
        "Starting consumer loop"
    );

    loop {
        // Check for shutdown signal first
        if shutdown_rx.try_recv().is_ok() {
            tracing::info!("Shutdown signal received, stopping consumer");
            break;
        }

        // Read messages from the stream
        let messages = match redis_ops::read_rebalance_plans(
            redis_conn,
            &config.consumer_name,
            1, // Process one at a time for simplicity
            config.read_block_ms,
        )
        .await
        {
            Ok(msgs) => msgs,
            Err(e) => {
                // Check if it's a transient error
                let is_transient = matches!(
                    e,
                    crate::error::ExecutionEngineError::Redis(_)
                );
                
                if is_transient {
                    tracing::warn!(
                        error = %e,
                        "Transient Redis error, retrying after delay"
                    );
                    tokio::time::sleep(tokio::time::Duration::from_millis(1000)).await;
                } else {
                    tracing::error!(error = %e, "Failed to read from stream");
                    tokio::time::sleep(tokio::time::Duration::from_millis(1000)).await;
                }
                continue;
            }
        };

        // Process each message
        for msg in messages {
            tracing::debug!(
                stream_id = %msg.id,
                "Processing rebalance plan"
            );

            // Process the plan
            let process_result = process_plan(
                config,
                db_pool.as_ref(),
                redis_conn,
                &msg.plan,
            ).await;
            
            match process_result {
                Ok(()) => {
                    // Successfully processed
                }
                Err(e) => {
                    // Check if error is retryable
                    let is_retryable = matches!(
                        e,
                        crate::error::ExecutionEngineError::Database(sqlx::Error::PoolClosed)
                            | crate::error::ExecutionEngineError::Database(sqlx::Error::Io(_))
                            | crate::error::ExecutionEngineError::Redis(_)
                            | crate::error::ExecutionEngineError::PlanUnprocessed { .. }
                    );

                    if is_retryable {
                        tracing::warn!(
                            error = %e,
                            stream_id = %msg.id,
                            "Retryable error processing plan, will retry on next read"
                        );
                        // Don't ACK - let it be retried
                        continue;
                    } else {
                        tracing::error!(
                            error = %e,
                            stream_id = %msg.id,
                            "Failed to process plan (non-retryable)"
                        );
                        // ACK even on non-retryable errors to avoid infinite retries
                    }
                }
            }

            // ACK the message after successful processing or non-retryable errors
            if let Err(e) = redis_ops::ack_message(redis_conn, &msg.id).await {
                tracing::error!(
                    error = %e,
                    stream_id = %msg.id,
                    "Failed to ACK message"
                );
            }
        }
    }

    Ok(())
}

/// Process a single rebalance plan.
async fn process_plan(
    config: &Config,
    db_pool: &PgPool,
    redis_conn: &mut redis::aio::MultiplexedConnection,
    plan_json: &serde_json::Value,
) -> Result<()> {
    // Parse the plan
    let plan: RebalancePlanV1 = serde_json::from_value(plan_json.clone())
        .map_err(|e| crate::error::ExecutionEngineError::Json(e))?;

    let plan_id = Uuid::parse_str(&plan.plan_id)
        .map_err(|e| crate::error::ExecutionEngineError::InvalidBookCache(
            format!("Invalid plan_id: {}", e)
        ))?;

    let relationship_id = Uuid::parse_str(&plan.relationship_id)
        .map_err(|e| crate::error::ExecutionEngineError::InvalidBookCache(
            format!("Invalid relationship_id: {}", e)
        ))?;

    tracing::debug!(
        plan_id = %plan_id,
        relationship_id = %relationship_id,
        target_count = plan.targets.len(),
        "Processing rebalance plan"
    );

    let mut with_book = 0usize;
    let mut risk_rejected = 0usize;
    let mut intents_published = 0usize;
    let mut resolved_skipped = 0usize;
    let mut liquidity_skipped = 0usize;
    let mut price_deviation_skipped = 0usize;

    // Fetch risk limits once per plan (for min_liquidity skip and risk checker).
    let risk_limits = get_risk_limits(db_pool, relationship_id).await?;

    // Precompute token prices and current exposure once per plan (for accurate risk exposure).
    let position_rows = get_follower_position_rows(db_pool, relationship_id).await?;
    let mut token_prices: HashMap<String, Decimal> = HashMap::new();
    for row in &position_rows {
        let price = match redis_ops::get_book_cache(redis_conn, &row.token_id).await? {
            Some(book) => book.mid_price().unwrap_or(Decimal::ZERO),
            None => Decimal::ZERO,
        };
        token_prices.insert(row.token_id.clone(), price);
    }
    let (current_exposure_per_market, current_total_exposure) =
        compute_exposure_from_rows(&position_rows, &token_prices);
    let precomputed = PrecomputedExposure {
        token_prices: &token_prices,
        current_exposure_per_market: &current_exposure_per_market,
        current_total_exposure,
    };

    // Request book subscription before we look for books (order of ops: we push → clob_ws subscribes → we poll).
    // So books have a chance to appear by the time we hit get_book_cache below.
    let token_ids: Vec<String> = plan
        .targets
        .iter()
        .map(|t| t.token_id.clone())
        .filter(|id| !id.is_empty())
        .collect();
    if let Err(e) = redis_ops::push_subscribe_tokens(redis_conn, &token_ids).await {
        tracing::warn!(error = %e, "Failed to push subscribe_tokens for plan");
    }

    // Wait for book data only when at least one target token is missing from the cache.
    // Polls every 500 ms up to book_initial_wait_ms total so previously-seen tokens
    // (books already cached) incur zero added latency, while brand-new token
    // subscriptions get enough time for Polymarket WS to deliver the first snapshot.
    if config.book_initial_wait_ms > 0 && !token_ids.is_empty() {
        let poll_ms = 500u64;
        let mut elapsed_ms = 0u64;
        loop {
            let mut any_missing = false;
            for id in &token_ids {
                if redis_ops::get_book_cache(redis_conn, id).await?.is_none() {
                    any_missing = true;
                    break;
                }
            }
            if !any_missing || elapsed_ms >= config.book_initial_wait_ms {
                break;
            }
            let wait = poll_ms.min(config.book_initial_wait_ms - elapsed_ms);
            tracing::debug!(
                elapsed_ms,
                wait_ms = config.book_initial_wait_ms,
                "Waiting for book data for new token subscription"
            );
            sleep(Duration::from_millis(wait)).await;
            elapsed_ms += wait;
        }
    }

    // Sort targets ascending by estimated USDC cost (smallest first). This is a
    // greedy knapsack heuristic: if the follower's CLOB balance can only cover N
    // of M orders, emitting cheap orders first maximizes how many fit before the
    // balance is exhausted. Without this, a large backlog position (e.g. $6.47
    // WTI) gets submitted first and blocks smaller current-trade orders.
    let mut sorted_indices: Vec<(usize, Decimal)> = Vec::with_capacity(plan.targets.len());
    for (idx, target) in plan.targets.iter().enumerate() {
        let est_cost = match redis_ops::get_book_cache(redis_conn, &target.token_id).await? {
            Some(book) => {
                let price = book.mid_price().unwrap_or(Decimal::ONE);
                target.desired_delta.abs() * price
            }
            None => Decimal::from(999_999), // no book → sort last
        };
        sorted_indices.push((idx, est_cost));
    }
    sorted_indices.sort_by(|a, b| a.1.cmp(&b.1));

    // Process each target in cost-ascending order.
    for &(target_idx, _) in &sorted_indices {
        let target = &plan.targets[target_idx];
        // Skip resolved markets (from CLOB WS market_resolved message)
        if redis_ops::is_token_resolved(redis_conn, &target.token_id).await? {
            resolved_skipped += 1;
            tracing::debug!(
                token_id = %target.token_id,
                market_id = %target.market_id,
                "Market resolved (WS), skipping target"
            );
            continue;
        }

        // We pushed subscribe_tokens above; retry briefly so clob_ws can subscribe and receive first book.
        const BOOK_WAIT_MS: [u64; 4] = [0, 50, 150, 300];
        let mut book = None;
        for wait_ms in BOOK_WAIT_MS {
            if wait_ms > 0 {
                sleep(Duration::from_millis(wait_ms)).await;
            }
            book = redis_ops::get_book_cache(redis_conn, &target.token_id).await?;
            if book.is_some() {
                break;
            }
        }
        let book = match book {
            Some(b) => b,
            None => {
                tracing::debug!(
                    token_id = %target.token_id,
                    "Book not in cache after retries, skipping target"
                );
                continue;
            }
        };
        with_book += 1;

        // Skip targets for markets that are likely resolved/closed (very low liquidity from
        // minimal CLOB data). Avoids "Insufficient market liquidity" rejections for dead markets.
        if book.is_likely_resolved() {
            resolved_skipped += 1;
            let liquidity = book.liquidity_usdc().unwrap_or(Decimal::ZERO);
            tracing::debug!(
                token_id = %target.token_id,
                market_id = %target.market_id,
                liquidity_usdc = %liquidity,
                "Market likely resolved or closed, skipping target"
            );
            continue;
        }

        // Skip when book liquidity is below relationship's min_liquidity (do not count as risk reject).
        if book.liquidity_usdc().unwrap_or(Decimal::ZERO) < risk_limits.min_liquidity_usdc {
            liquidity_skipped += 1;
            let liquidity = book.liquidity_usdc().unwrap_or(Decimal::ZERO);
            tracing::debug!(
                token_id = %target.token_id,
                market_id = %target.market_id,
                liquidity_usdc = %liquidity,
                min_liquidity_usdc = %risk_limits.min_liquidity_usdc,
                "Insufficient liquidity for trading, skipping target"
            );
            continue;
        }

        // Convert outcome string to Outcome enum
        let outcome = match target.outcome.as_str() {
            "YES" => Outcome::Yes,
            "NO" => Outcome::No,
            "OTHER" | _ => Outcome::Other,
        };

        // Run risk check (with precomputed exposure so all positions are valued correctly)
        let risk_result = check_risk_for_target(
            db_pool,
            redis_conn,
            relationship_id,
            &target.token_id,
            &target.market_id,
            outcome,
            target.desired_delta,
            &book,
            Some(&precomputed),
        ).await?;

        match risk_result {
            risk::RiskCheckResult::Approved => {
                let intent = match generate_order_intent(
                    plan_id,
                    relationship_id,
                    target.market_id.clone(),
                    target.token_id.clone(),
                    target.desired_delta,
                    &book,
                    config.max_slippage_bps,
                    config.book_stale_ms,
                    config.max_price_deviation_from_mid,
                    config.copy_fee_cents_per_share,
                ) {
                    Ok(i) => i,
                    Err(ExecutionEngineError::PriceDeviationTooLarge(detail)) => {
                        price_deviation_skipped += 1;
                        tracing::info!(
                            token_id = %target.token_id,
                            detail = %detail,
                            "Limit price too far from mid, skipping target"
                        );
                        continue;
                    }
                    Err(ExecutionEngineError::BookStale { age_ms, threshold_ms }) => {
                        tracing::debug!(
                            token_id = %target.token_id,
                            age_ms = age_ms,
                            threshold_ms = threshold_ms,
                            "Book stale, requesting refresh from clob_ws and skipping target"
                        );
                        // Explicitly request clob_ws to refresh this token's book subscription.
                        // Without this, low-volume markets may never push a new WS update and
                        // the book would stay stale indefinitely.
                        if let Err(e) = redis_ops::push_subscribe_tokens(
                            redis_conn,
                            &[target.token_id.clone()],
                        )
                        .await
                        {
                            tracing::warn!(
                                error = %e,
                                token_id = %target.token_id,
                                "Failed to request book refresh"
                            );
                        }
                        continue;
                    }
                    Err(e) => {
                        tracing::warn!(
                            error = %e,
                            token_id = %target.token_id,
                            "Failed to generate order intent, skipping"
                        );
                        continue;
                    }
                };

                // Publish order intent
                match redis_ops::publish_order_intent(redis_conn, &intent).await {
                    Ok(stream_id) => {
                        intents_published += 1;
                        tracing::info!(
                            client_order_id = %intent.client_order_id,
                            plan_id = %plan_id,
                            token_id = %target.token_id,
                            side = ?intent.side,
                            size = %intent.size,
                            stream_id = %stream_id,
                            "Published order intent"
                        );
                    }
                    Err(e) => {
                        tracing::error!(
                            error = %e,
                            client_order_id = %intent.client_order_id,
                            "Failed to publish order intent"
                        );
                    }
                }
            }
            risk::RiskCheckResult::Rejected { reason } => {
                risk_rejected += 1;
                tracing::warn!(
                    plan_id = %plan_id,
                    relationship_id = %relationship_id,
                    token_id = %target.token_id,
                    reason = %reason,
                    "Risk check rejected, skipping target"
                );
                // Optionally emit to system.alert.v1 stream here
            }
        }
    }

    let missing_book = plan.targets.len().saturating_sub(with_book);
    tracing::info!(
        plan_id = %plan_id,
        targets_with_book = with_book,
        missing_book = missing_book,
        resolved_skipped = resolved_skipped,
        liquidity_skipped = liquidity_skipped,
        price_deviation_skipped = price_deviation_skipped,
        risk_rejected = risk_rejected,
        intents_published = intents_published,
        "Plan processed"
    );

    // If we published zero intents AND there were targets with missing books, treat as
    // retryable so the plan is re-delivered once clob_ws populates the book cache.
    // If all zero-intent cases were legitimate (resolved/low-liquidity/risk-rejected),
    // return Ok so the plan is ACKed and not reprocessed.
    if intents_published == 0 && missing_book > 0 {
        return Err(ExecutionEngineError::PlanUnprocessed {
            targets_total: plan.targets.len(),
            missing_book,
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_target_position_item_deserialization() {
        let json = r#"
        {
            "token_id": "token_123",
            "market_id": "market_456",
            "outcome": "YES",
            "target_position": "10.5",
            "current_position": "5.0",
            "desired_delta": "5.5"
        }
        "#;

        let target: TargetPositionItem = serde_json::from_str(json).unwrap();
        assert_eq!(target.token_id, "token_123");
        assert_eq!(target.market_id, "market_456");
        assert_eq!(target.outcome, "YES");
        assert_eq!(target.desired_delta, Decimal::from_str("5.5").unwrap());
    }

    #[test]
    fn test_rebalance_plan_v1_deserialization() {
        let json = r#"
        {
            "schema": "RebalancePlanV1",
            "plan_id": "550e8400-e29b-41d4-a716-446655440000",
            "relationship_id": "550e8400-e29b-41d4-a716-446655440001",
            "leader_id": "550e8400-e29b-41d4-a716-446655440002",
            "follower_id": "550e8400-e29b-41d4-a716-446655440003",
            "scale": "0.5",
            "targets": [
                {
                    "token_id": "token_123",
                    "market_id": "market_456",
                    "outcome": "YES",
                    "target_position": "10.5",
                    "current_position": "5.0",
                    "desired_delta": "5.5"
                }
            ],
            "reason": "leader_delta",
            "created_at_ms": 1234567890
        }
        "#;

        let plan: RebalancePlanV1 = serde_json::from_str(json).unwrap();
        assert_eq!(plan.schema, "RebalancePlanV1");
        assert_eq!(plan.targets.len(), 1);
        assert_eq!(plan.targets[0].token_id, "token_123");
    }
}

