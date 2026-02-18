//! Startup catch-up logic for processing missed blocks.
//!
//! We persist the catchup cursor after each batch so that a restart (e.g. 429,
//! crash) does not re-scan the same blocks and burn RPC CU again.

use chain::{RpcClient, RpcClientExt};
use sqlx::PgPool;
use std::sync::Arc;

use crate::config::Config;
use crate::db;
use crate::error::Result;
use crate::leader_cache::LeaderCache;
use crate::polymarket_api::PolymarketClient;
use crate::watcher::process_log;

/// Run catch-up to process missed blocks.
///
/// This is called on startup to ensure we haven't missed any leader transfers
/// while the service was down.
#[allow(clippy::too_many_arguments)]
pub async fn run_catchup<R: RpcClient + RpcClientExt>(
    config: &Config,
    db_pool: Arc<PgPool>,
    redis_conn: &mut redis::aio::MultiplexedConnection,
    rpc_client: &R,
    leader_cache: Arc<LeaderCache>,
    polymarket_client: Arc<PolymarketClient>,
    last_processed_block: u64,
    current_block: u64,
) -> Result<()> {
    // Determine the starting block
    let start_block = if last_processed_block == 0 {
        // First run, start from current - lookback
        current_block.saturating_sub(config.catchup_block_lookback)
    } else {
        // Resume from last processed + 1
        last_processed_block + 1
    };

    if start_block >= current_block {
        tracing::info!(
            start_block = start_block,
            current_block = current_block,
            "No catch-up needed, already up to date"
        );
        return Ok(());
    }

    let total_blocks = current_block - start_block;
    tracing::info!(
        from_block = start_block,
        to_block = current_block,
        total_blocks = total_blocks,
        batch_size = config.catchup_batch_size,
        "Starting catch-up"
    );

    let mut current = start_block;
    let mut total_logs_processed = 0u64;

    while current < current_block {
        let batch_end = (current + config.catchup_batch_size).min(current_block);

        tracing::debug!(
            from_block = current,
            to_block = batch_end,
            "Processing catch-up batch"
        );

        // Fetch ERC-1155 transfers in this block range
        let logs = rpc_client
            .get_erc1155_transfers(config.ctf_contract_address, current, batch_end)
            .await?;

        let batch_log_count = logs.len();

        // Process each log
        for log in logs {
            if let Err(e) = process_log(
                &log,
                &db_pool,
                redis_conn,
                &leader_cache,
                &polymarket_client,
            )
            .await
            {
                tracing::warn!(
                    error = %e,
                    tx_hash = ?log.transaction_hash,
                    "Failed to process catch-up log, continuing"
                );
                // Continue processing other logs - don't fail the whole catch-up
            }
        }

        total_logs_processed += batch_log_count as u64;

        // Persist cursor so a restart resumes from here instead of re-scanning (saves RPC CU).
        if let Err(e) = db::set_catchup_cursor(db_pool.as_ref(), batch_end).await {
            tracing::warn!(
                error = %e,
                batch_end = batch_end,
                "Failed to persist catchup cursor after batch; next run may re-scan"
            );
        }

        tracing::debug!(
            from_block = current,
            to_block = batch_end,
            logs_in_batch = batch_log_count,
            total_logs = total_logs_processed,
            "Completed catch-up batch"
        );

        current = batch_end + 1;
    }

    tracing::info!(
        from_block = start_block,
        to_block = current_block,
        total_logs = total_logs_processed,
        "Catch-up complete"
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_catchup_block_calculation_first_run() {
        let current_block = 10000u64;
        let last_processed = 0u64;
        let lookback = 1000u64;

        let start_block = if last_processed == 0 {
            current_block.saturating_sub(lookback)
        } else {
            last_processed + 1
        };

        assert_eq!(start_block, 9000);
    }

    #[test]
    fn test_catchup_block_calculation_resume() {
        let current_block = 10000u64;
        let last_processed = 9500u64;

        let start_block = if last_processed == 0 {
            current_block.saturating_sub(1000)
        } else {
            last_processed + 1
        };

        assert_eq!(start_block, 9501);
    }

    #[test]
    fn test_catchup_block_calculation_up_to_date() {
        let current_block = 10000u64;
        let last_processed = 10000u64;

        let start_block = last_processed + 1;
        assert!(start_block >= current_block);
    }

    #[test]
    fn test_catchup_batch_calculation() {
        let current = 1000u64;
        let current_block = 1500u64;
        let batch_size = 100u64;

        let batch_end = (current + batch_size).min(current_block);
        assert_eq!(batch_end, 1100);

        let batch_end_near_end = (1450 + batch_size).min(current_block);
        assert_eq!(batch_end_near_end, 1500);
    }
}
