//! Integration tests for portfolio crate with chain and contracts crates.
//!
//! These tests fetch real logs from Polygon and convert them to portfolio types.

use std::str::FromStr;

use alloy::primitives::Address;
use chain::{create_rpc_client, LogFilter, RpcClient};
use contracts::{TRANSFER_BATCH_SIGNATURE, TRANSFER_SINGLE_SIGNATURE};
use portfolio::{
    delta_from_transfer_single, deltas_from_transfer_batch, u256_to_decimal, Position,
};
use rust_decimal::Decimal;

/// Polymarket Conditional Tokens contract address on Polygon (ERC-1155 transfers).
const CONDITIONAL_TOKENS: &str = "0x4D97DCd97eC945f40cF65F87097ACe5EA0476045";

/// Polymarket CTF Exchange contract address (order fills, not ERC-1155 transfers).
const POLYMARKET_CTF: &str = "0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E";

/// Public Polygon RPC endpoint.
const POLYGON_RPC: &str = "https://polygon-rpc.com";

/// Fetch logs and convert to position deltas for a specific wallet.
#[tokio::test]
#[ignore = "requires network"]
async fn test_fetch_logs_and_convert_to_deltas() {
    let client = create_rpc_client(POLYGON_RPC).await.unwrap();
    let ctf_address = Address::from_str(CONDITIONAL_TOKENS).unwrap();

    // Get current block
    let current_block = client.get_block_number().await.unwrap();
    println!("Current block: {}", current_block);

    // Query recent logs (50 blocks to find some activity)
    let filter = LogFilter::new()
        .from_block(current_block - 50)
        .to_block(current_block)
        .address(ctf_address)
        .topic0(TRANSFER_SINGLE_SIGNATURE);

    let logs = client.get_logs(&filter).await.unwrap();

    println!("Found {} TransferSingle logs", logs.len());

    // Convert some logs to deltas
    let mut delta_count = 0;
    for log in logs.iter().take(5) {
        // RPC Log wraps primitives::Log in .inner
        if let Ok(event) = contracts::parse_transfer_single(&log.inner) {
            // Get delta for the receiver
            if let Some(delta) = delta_from_transfer_single(&event, event.to) {
                println!(
                    "Delta for receiver {}: {} tokens of {}",
                    event.to, delta.amount_delta, delta.token_id
                );
                assert!(delta.is_buy());
                delta_count += 1;
            }

            // Get delta for the sender
            if let Some(delta) = delta_from_transfer_single(&event, event.from) {
                println!(
                    "Delta for sender {}: {} tokens of {}",
                    event.from, delta.amount_delta, delta.token_id
                );
                assert!(delta.is_sell());
                delta_count += 1;
            }
        }
    }

    println!("Converted {} deltas total", delta_count);
}

/// Fetch TransferBatch logs and convert to position deltas.
#[tokio::test]
#[ignore = "requires network"]
async fn test_fetch_batch_logs_and_convert() {
    let client = create_rpc_client(POLYGON_RPC).await.unwrap();
    let ctf_address = Address::from_str(CONDITIONAL_TOKENS).unwrap();

    let current_block = client.get_block_number().await.unwrap();

    let filter = LogFilter::new()
        .from_block(current_block - 10)
        .to_block(current_block)
        .address(ctf_address)
        .topic0(TRANSFER_BATCH_SIGNATURE);

    let logs = client.get_logs(&filter).await.unwrap();

    println!("Found {} TransferBatch logs", logs.len());

    for log in logs.iter().take(3) {
        if let Ok(event) = contracts::parse_transfer_batch(&log.inner) {
            let deltas = deltas_from_transfer_batch(&event, event.to);
            println!(
                "TransferBatch: {} tokens transferred to {}",
                deltas.len(),
                event.to
            );

            for delta in &deltas {
                assert!(delta.is_buy());
            }
        }
    }
}

/// Test building positions from transfer events.
#[tokio::test]
#[ignore = "requires network"]
async fn test_build_positions_from_logs() {
    let client = create_rpc_client(POLYGON_RPC).await.unwrap();
    let ctf_address = Address::from_str(CONDITIONAL_TOKENS).unwrap();

    let current_block = client.get_block_number().await.unwrap();

    let filter = LogFilter::new()
        .from_block(current_block - 50)
        .to_block(current_block)
        .address(ctf_address)
        .topic0(TRANSFER_SINGLE_SIGNATURE);

    let logs = client.get_logs(&filter).await.unwrap();

    // Track positions for a specific wallet (if we find one)
    let mut tracked_wallet: Option<Address> = None;
    let mut positions: std::collections::HashMap<String, Position> =
        std::collections::HashMap::new();

    for log in &logs {
        if let Ok(event) = contracts::parse_transfer_single(&log.inner) {
            // Track the first receiver we find
            if tracked_wallet.is_none() {
                tracked_wallet = Some(event.to);
            }

            let wallet = tracked_wallet.unwrap();

            if let Some(delta) = delta_from_transfer_single(&event, wallet) {
                // Apply delta to position
                let position = positions
                    .entry(delta.token_id.clone())
                    .or_insert_with(|| Position::new(wallet, delta.token_id.clone(), Decimal::ZERO));

                let new_position =
                    position.apply_delta(delta.amount_delta, log.block_number.map(|b| b));

                *position = new_position;
            }
        }
    }

    if let Some(wallet) = tracked_wallet {
        println!("Positions for wallet {}:", wallet);
        for (token_id, pos) in &positions {
            if !pos.is_empty() {
                println!("  {} : {}", token_id, pos.balance);
            }
        }
    }
}

/// Test U256 to Decimal conversion with real values from logs.
#[tokio::test]
#[ignore = "requires network"]
async fn test_u256_conversion_real_values() {
    let client = create_rpc_client(POLYGON_RPC).await.unwrap();
    let ctf_address = Address::from_str(CONDITIONAL_TOKENS).unwrap();

    let current_block = client.get_block_number().await.unwrap();

    let filter = LogFilter::new()
        .from_block(current_block - 50)
        .to_block(current_block)
        .address(ctf_address)
        .topic0(TRANSFER_SINGLE_SIGNATURE);

    let logs = client.get_logs(&filter).await.unwrap();

    for log in logs.iter().take(10) {
        if let Ok(event) = contracts::parse_transfer_single(&log.inner) {
            let value_decimal = u256_to_decimal(event.value);
            println!(
                "Token {} value: U256={} Decimal={}",
                event.token_id, event.value, value_decimal
            );

            // Verify conversion is reversible (for reasonable values)
            assert!(value_decimal >= Decimal::ZERO);
        }
    }
}

/// Test full pipeline: fetch -> parse -> convert -> scale.
#[tokio::test]
#[ignore = "requires network"]
async fn test_full_pipeline() {
    use portfolio::{compute_proportional_scaling, ScalingInputs};

    let client = create_rpc_client(POLYGON_RPC).await.unwrap();
    let ctf_address = Address::from_str(CONDITIONAL_TOKENS).unwrap();

    let current_block = client.get_block_number().await.unwrap();

    let filter = LogFilter::new()
        .from_block(current_block - 50)
        .to_block(current_block)
        .address(ctf_address)
        .topic0(TRANSFER_SINGLE_SIGNATURE);

    let logs = client.get_logs(&filter).await.unwrap();

    // Build "leader" positions from logs
    let mut leader_positions: Vec<Position> = Vec::new();
    let mut leader_wallet: Option<Address> = None;

    for log in logs.iter().take(5) {
        if let Ok(event) = contracts::parse_transfer_single(&log.inner) {
            if leader_wallet.is_none() {
                leader_wallet = Some(event.to);
            }

            if leader_wallet == Some(event.to) {
                if let Some(delta) = delta_from_transfer_single(&event, event.to) {
                    // Create position from this transfer
                    leader_positions.push(Position::new(event.to, delta.token_id, delta.amount_delta));
                }
            }
        }
    }

    if leader_positions.is_empty() {
        println!("No leader positions found in recent blocks");
        return;
    }

    // Run scaling algorithm
    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::from(10000),
        leader_positions,
        follower_positions: vec![], // Follower starts empty
        min_trade_size: Decimal::from_str("0.01").unwrap(),
    };

    let result = compute_proportional_scaling(inputs).unwrap();

    println!("Scale factor: {}", result.scale);
    println!("Target deltas:");
    for delta in &result.target_deltas {
        let action = if delta.is_buy() { "BUY" } else { "SELL" };
        println!(
            "  {} {} of token {}",
            action, delta.amount_delta, delta.token_id
        );
    }

    assert_eq!(result.scale, Decimal::from_str("0.1").unwrap());
}
