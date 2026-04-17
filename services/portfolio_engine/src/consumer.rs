//! Main consumer loop for the Portfolio Engine.

use rust_decimal_macros::dec;
use sqlx::PgPool;
use std::sync::Arc;
use tokio::sync::broadcast;

use crate::config::Config;
use crate::db;
use crate::error::Result;
use crate::planner::compute_rebalance_plan;
use crate::redis_ops;

/// Run the main consumer loop.
pub async fn run(
    config: &Config,
    db_pool: Arc<PgPool>,
    redis_conn: &mut redis::aio::MultiplexedConnection,
    mut shutdown_rx: broadcast::Receiver<()>,
) -> Result<()> {
    tracing::info!(
        consumer_name = %config.consumer_name,
        min_trade_size = %config.min_trade_size_usdc,
        "Starting consumer loop"
    );

    loop {
        // Check for shutdown signal first
        if shutdown_rx.try_recv().is_ok() {
            tracing::info!("Shutdown signal received, stopping consumer");
            break;
        }

        // Read messages from the stream
        let messages = match redis_ops::read_leader_deltas(
            redis_conn,
            &config.consumer_name,
            1, // Process one at a time for simplicity
            config.read_block_ms,
        )
        .await
        {
            Ok(msgs) => msgs,
            Err(e) => {
                // Check if it's a transient error (connection issues)
                let is_transient = matches!(
                    e,
                    crate::error::PortfolioEngineError::Redis(_)
                );
                
                if is_transient {
                    tracing::warn!(
                        error = %e,
                        "Transient Redis error, retrying after delay"
                    );
                    // Exponential backoff for transient errors
                    tokio::time::sleep(tokio::time::Duration::from_millis(1000)).await;
                } else {
                    tracing::error!(error = %e, "Failed to read from stream");
                    // Brief pause before retrying
                    tokio::time::sleep(tokio::time::Duration::from_millis(1000)).await;
                }
                continue;
            }
        };

        // Process each message
        for msg in messages {
            tracing::debug!(
                stream_id = %msg.id,
                leader_id = %msg.delta.leader_id,
                tx_hash = %msg.delta.tx_hash,
                log_index = msg.delta.log_index,
                "Processing leader delta"
            );

            // Process the delta
            let process_result = process_delta(config, &db_pool, redis_conn, &msg.delta).await;
            
            match process_result {
                Ok(()) => {
                    // Successfully processed
                }
                Err(e) => {
                    // Check if error is retryable
                    let is_retryable = matches!(
                        e,
                        crate::error::PortfolioEngineError::Database(sqlx::Error::PoolClosed)
                            | crate::error::PortfolioEngineError::Database(sqlx::Error::Io(_))
                            | crate::error::PortfolioEngineError::Redis(_)
                    );

                    if is_retryable {
                        tracing::warn!(
                            error = %e,
                            stream_id = %msg.id,
                            leader_id = %msg.delta.leader_id,
                            "Retryable error processing delta, will retry on next read"
                        );
                        // Don't ACK - let it be retried
                        continue;
                    } else {
                        tracing::error!(
                            error = %e,
                            stream_id = %msg.id,
                            leader_id = %msg.delta.leader_id,
                            "Failed to process delta (non-retryable)"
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
                // If ACK fails, the message will be redelivered, which is acceptable
            }
        }
    }

    Ok(())
}

/// Process a single leader delta.
async fn process_delta(
    config: &Config,
    db_pool: &PgPool,
    redis_conn: &mut redis::aio::MultiplexedConnection,
    delta: &crate::types::LeaderDeltaV1,
) -> Result<()> {
    // Get active relationships for this leader
    let relationships = db::get_active_relationships_for_leader(db_pool, delta.leader_id).await?;

    if relationships.is_empty() {
        tracing::debug!(
            leader_id = %delta.leader_id,
            "No active relationships for leader, skipping"
        );
        return Ok(());
    }

    tracing::info!(
        leader_id = %delta.leader_id,
        leader_wallet = %delta.leader_proxy_wallet,
        relationship_count = relationships.len(),
        "Processing delta for active relationships"
    );

    // Get leader wallet address
    let leader_wallet_addr = db::get_leader_wallet_address(db_pool, delta.leader_id)
        .await?
        .unwrap_or_else(|| delta.leader_proxy_wallet.clone());

    // Get leader positions
    let leader_positions = db::get_positions_for_wallet(db_pool, &leader_wallet_addr).await?;

    tracing::debug!(
        leader_id = %delta.leader_id,
        leader_wallet = %leader_wallet_addr,
        position_count = leader_positions.len(),
        "Loaded leader positions"
    );

    // Process each relationship
    for relationship in &relationships {
        // Check for duplicate (use token_id when available for Data API multi-token tx dedup)
        let source_token_id = delta.deltas.first().map(|d| d.token_id.as_str());
        if db::is_plan_duplicate(
            db_pool,
            &delta.tx_hash,
            delta.log_index,
            source_token_id,
            relationship.id,
        )
        .await?
        {
            tracing::debug!(
                relationship_id = %relationship.id,
                tx_hash = %delta.tx_hash,
                log_index = delta.log_index,
                "Plan already exists for this delta, skipping"
            );
            continue;
        }

        // Get follower positions
        let follower_positions =
            db::get_positions_for_wallet(db_pool, &relationship.follower_wallet_addr).await?;

        tracing::debug!(
            relationship_id = %relationship.id,
            follower_wallet = %relationship.follower_wallet_addr,
            position_count = follower_positions.len(),
            "Loaded follower positions"
        );

        // Compute rebalance plan. Min trade size is in USDC; convert to shares using typical mid.
        let min_trade_size_shares = config.min_trade_size_usdc / dec!(0.5);
        let plan = match compute_rebalance_plan(
            relationship,
            delta,
            &leader_positions,
            &follower_positions,
            min_trade_size_shares,
        ) {
            Ok(Some(plan)) => plan,
            Ok(None) => {
                tracing::debug!(
                    relationship_id = %relationship.id,
                    "No targets after scaling (all below min_trade_size), skipping"
                );
                continue;
            }
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    relationship_id = %relationship.id,
                    "Failed to compute rebalance plan, skipping"
                );
                continue;
            }
        };

        tracing::info!(
            plan_id = %plan.plan_id,
            relationship_id = %plan.relationship_id,
            scale = %plan.scale,
            target_count = plan.targets.len(),
            "Computed rebalance plan"
        );

        // Persist plan to database
        if let Err(e) = db::persist_rebalance_plan(db_pool, &plan).await {
            tracing::error!(
                error = %e,
                plan_id = %plan.plan_id,
                "Failed to persist plan to database"
            );
            continue;
        }

        // Publish to Redis stream. If publish fails, we must NOT leave the plan in the
        // DB — otherwise `is_plan_duplicate` will return true on redelivery and skip,
        // resulting in silent data loss. Roll back the DB insert and propagate the
        // error so the caller does not ACK the delta.
        match redis_ops::publish_rebalance_plan(redis_conn, &plan).await {
            Ok(stream_id) => {
                tracing::info!(
                    plan_id = %plan.plan_id,
                    stream_id = %stream_id,
                    "Published rebalance plan"
                );
            }
            Err(e) => {
                tracing::error!(
                    error = %e,
                    plan_id = %plan.plan_id,
                    "Failed to publish plan; rolling back DB insert and retrying"
                );
                if let Err(del_err) = db::delete_rebalance_plan(db_pool, plan.plan_id).await {
                    tracing::error!(
                        error = %del_err,
                        plan_id = %plan.plan_id,
                        "Failed to roll back plan after publish error; manual cleanup required"
                    );
                }
                return Err(e);
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    // Integration tests would go here
    // They require a full setup with DB and Redis
}
