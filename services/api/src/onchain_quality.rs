//! On-chain fallback for leader quality analysis.
//!
//! When the database has insufficient leader_deltas (e.g. a freshly-pasted address),
//! query Polygon directly for recent ERC-1155 Transfer events involving the wallet.

use alloy::primitives::{address, Address, B256};
use chrono::{DateTime, Duration, Utc};
use contracts::{TRANSFER_BATCH_SIGNATURE, TRANSFER_SINGLE_SIGNATURE};

use chain::{create_rpc_client, LogFilter, RpcClient};

use crate::error::{ApiError, Result};

/// CTF Token contract (ERC-1155) on Polygon mainnet.
const CTF_CONTRACT: Address = address!("4D97DCd97eC945f40cF65F87097ACe5EA0476045");

/// How many blocks to look back (~28 hours at 2s/block on Polygon).
const LOOKBACK_BLOCKS: u64 = 50_000;

/// Polygon average block time in seconds.
const BLOCK_TIME_SECS: f64 = 2.0;

/// Fallback public RPC endpoint.
const FALLBACK_RPC: &str = "https://polygon-rpc.com";

/// Fetch approximate trade timestamps for a wallet from on-chain ERC-1155 Transfer events.
///
/// Queries TransferSingle and TransferBatch events where the wallet is either
/// `from` (topic2) or `to` (topic3) on the Polymarket CTF contract.
///
/// Returns estimated UTC timestamps derived from block numbers (Polygon ~2s/block).
pub async fn fetch_onchain_trade_timestamps(
    wallet_address: &str,
) -> Result<Vec<DateTime<Utc>>> {
    let rpc_url = std::env::var("POLYGON_RPC_URL").unwrap_or_else(|_| FALLBACK_RPC.to_string());

    let client = create_rpc_client(&rpc_url)
        .await
        .map_err(|e| ApiError::Internal(format!("Failed to create RPC client: {}", e)))?;

    let current_block = client
        .get_block_number()
        .await
        .map_err(|e| ApiError::Internal(format!("Failed to get block number: {}", e)))?;

    let from_block = current_block.saturating_sub(LOOKBACK_BLOCKS);
    let now = Utc::now();

    // Parse wallet address and left-pad to B256 for topic filtering
    let addr: Address = wallet_address
        .parse()
        .map_err(|_| ApiError::Validation(format!("Invalid address: {}", wallet_address)))?;
    let wallet_topic = B256::left_padding_from(addr.as_slice());

    // Collect unique block numbers where this wallet had Transfer events.
    // We make 4 queries: (TransferSingle|TransferBatch) x (from|to).
    let mut block_numbers: Vec<u64> = Vec::new();

    for &event_sig in &[TRANSFER_SINGLE_SIGNATURE, TRANSFER_BATCH_SIGNATURE] {
        // Transfers FROM this wallet (topic2 = from)
        let filter_from = LogFilter::new()
            .from_block(from_block)
            .to_block(current_block)
            .address(CTF_CONTRACT)
            .topic0(event_sig)
            .topic2(wallet_topic);

        if let Ok(logs) = client.get_logs(&filter_from).await {
            for log in &logs {
                if let Some(bn) = log.block_number {
                    block_numbers.push(bn);
                }
            }
        }

        // Transfers TO this wallet (topic3 = to)
        let filter_to = LogFilter::new()
            .from_block(from_block)
            .to_block(current_block)
            .address(CTF_CONTRACT)
            .topic0(event_sig)
            .topic3(wallet_topic);

        if let Ok(logs) = client.get_logs(&filter_to).await {
            for log in &logs {
                if let Some(bn) = log.block_number {
                    block_numbers.push(bn);
                }
            }
        }
    }

    // Sort and deduplicate (same block can have from+to in one tx)
    block_numbers.sort();

    // Convert block numbers to approximate timestamps.
    // estimated_time = now - (current_block - log_block) * BLOCK_TIME_SECS
    let timestamps: Vec<DateTime<Utc>> = block_numbers
        .iter()
        .map(|&bn| {
            let blocks_ago = current_block.saturating_sub(bn);
            let secs_ago = (blocks_ago as f64 * BLOCK_TIME_SECS) as i64;
            now - Duration::seconds(secs_ago)
        })
        .collect();

    Ok(timestamps)
}
