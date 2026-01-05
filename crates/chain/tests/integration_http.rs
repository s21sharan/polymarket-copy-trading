//! Integration tests for HTTP RPC endpoints.
//! Run with: `cargo test -p chain --test integration_http -- --ignored --nocapture`

use chain::{create_rpc_client, LogFilter, RpcClient, RpcClientExt, Address};
use alloy::primitives::address;
use std::time::Duration;
use tokio::time::timeout;

/// Polymarket CTF Exchange contract address
const POLYMARKET_CTF: Address = address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E");

/// Test timeout for RPC calls
const RPC_TIMEOUT: Duration = Duration::from_secs(30);

/// Public HTTP RPC endpoints to test
const HTTP_ENDPOINTS: &[&str] = &[
    "https://polygon-rpc.com",
    "https://rpc.ankr.com/polygon",
    "https://polygon.llamarpc.com",
    "https://polygon.drpc.org",
    "https://polygon-bor-rpc.publicnode.com",
];

#[tokio::test]
#[ignore] // Requires network access
async fn test_get_block_number_all_endpoints() {
    for endpoint in HTTP_ENDPOINTS {
        println!("Testing endpoint: {}", endpoint);

        let result = timeout(RPC_TIMEOUT, async {
            let client = create_rpc_client(endpoint).await?;
            client.get_block_number().await
        })
        .await;

        match result {
            Ok(Ok(block)) => {
                println!("  ✓ Block number: {}", block);
                assert!(
                    block > 50_000_000,
                    "Block number should be > 50M on Polygon mainnet"
                );
            }
            Ok(Err(e)) => {
                println!("  ✗ RPC error: {}", e);
                // Don't fail - some public endpoints may be temporarily unavailable
            }
            Err(_) => {
                println!("  ✗ Timeout after {:?}", RPC_TIMEOUT);
            }
        }
    }
}

#[tokio::test]
#[ignore] // Requires network access
async fn test_get_block_number_polygon_rpc() {
    let client = timeout(RPC_TIMEOUT, create_rpc_client("https://polygon-rpc.com"))
        .await
        .expect("connection timeout")
        .expect("failed to create client");

    let block = timeout(RPC_TIMEOUT, client.get_block_number())
        .await
        .expect("request timeout")
        .expect("failed to get block number");

    println!("Current Polygon block: {}", block);
    assert!(block > 50_000_000, "Block should be > 50M");
}

#[tokio::test]
#[ignore] // Requires network access
async fn test_get_logs_polymarket_ctf() {
    let client = timeout(RPC_TIMEOUT, create_rpc_client("https://polygon-rpc.com"))
        .await
        .expect("connection timeout")
        .expect("failed to create client");

    let current_block = timeout(RPC_TIMEOUT, client.get_block_number())
        .await
        .expect("request timeout")
        .expect("failed to get block");

    // Query last 10 blocks for Polymarket CTF events (public RPC has block range limits)
    let filter = LogFilter::new()
        .from_block(current_block - 10)
        .to_block(current_block)
        .address(POLYMARKET_CTF);

    let logs = timeout(RPC_TIMEOUT, client.get_logs(&filter))
        .await
        .expect("request timeout")
        .expect("failed to get logs");

    println!("Found {} logs in last 100 blocks", logs.len());
    // Polymarket is active, should have some logs (but don't require it)
}

#[tokio::test]
#[ignore] // Requires network access
async fn test_get_erc1155_transfers_polymarket() {
    use contracts::{is_erc1155_transfer, parse_transfer_event};

    let client = timeout(RPC_TIMEOUT, create_rpc_client("https://polygon-rpc.com"))
        .await
        .expect("connection timeout")
        .expect("failed to create client");

    let current_block = timeout(RPC_TIMEOUT, client.get_block_number())
        .await
        .expect("request timeout")
        .expect("failed to get block");

    // Get ERC-1155 transfers from Polymarket CTF (small range due to public RPC limits)
    let logs = timeout(
        RPC_TIMEOUT,
        client.get_erc1155_transfers(POLYMARKET_CTF, current_block - 10, current_block),
    )
    .await
    .expect("request timeout")
    .expect("failed to get logs");

    println!(
        "Found {} ERC-1155 transfer logs in last 10 blocks",
        logs.len()
    );

    // Parse any logs we found
    for log in logs.iter().take(5) {
        assert!(is_erc1155_transfer(&log.inner), "Should be ERC-1155 transfer");

        let events = parse_transfer_event(&log.inner).expect("failed to parse");
        println!("  Parsed {} transfer event(s)", events.len());

        for event in &events {
            println!("    Token: {}, Value: {}", event.token_id, event.value);
        }
    }
}

#[tokio::test]
#[ignore] // Requires network access
async fn test_large_block_range_query() {
    let client = timeout(RPC_TIMEOUT, create_rpc_client("https://polygon-rpc.com"))
        .await
        .expect("connection timeout")
        .expect("failed to create client");

    let current_block = timeout(RPC_TIMEOUT, client.get_block_number())
        .await
        .expect("request timeout")
        .expect("failed to get block");

    // Query a large range (may hit rate limits)
    let filter = LogFilter::new()
        .from_block(current_block - 10000)
        .to_block(current_block)
        .address(POLYMARKET_CTF);

    let result = timeout(Duration::from_secs(60), client.get_logs(&filter)).await;

    match result {
        Ok(Ok(logs)) => println!("Large query returned {} logs", logs.len()),
        Ok(Err(e)) => println!("Large query failed (expected for public RPC): {}", e),
        Err(_) => println!("Large query timed out (expected)"),
    }
}
