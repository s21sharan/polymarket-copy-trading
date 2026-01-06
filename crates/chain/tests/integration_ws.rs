//! Integration tests for WebSocket subscriptions.
//! Run with: `cargo test -p chain --test integration_ws -- --ignored --nocapture`

use chain::{create_rpc_client, LogFilter, RpcClient, Address};
use alloy::primitives::address;
use futures::StreamExt;
use std::time::Duration;
use tokio::time::timeout;

/// Polymarket CTF Exchange contract address
const POLYMARKET_CTF: Address = address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E");

/// WebSocket endpoints to test
const WS_ENDPOINTS: &[&str] = &["wss://polygon-bor-rpc.publicnode.com"];

/// Timeout for establishing WebSocket connection
const WS_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// Timeout for receiving a log from subscription
const WS_LOG_TIMEOUT: Duration = Duration::from_secs(60);

#[tokio::test]
#[ignore] // Requires network access + may take time
async fn test_ws_connection() {
    for endpoint in WS_ENDPOINTS {
        println!("Testing WebSocket endpoint: {}", endpoint);

        let result = timeout(WS_CONNECT_TIMEOUT, create_rpc_client(endpoint)).await;

        match result {
            Ok(Ok(client)) => {
                println!("  ✓ Connected successfully");

                // Verify we can make a basic RPC call
                let block_result =
                    timeout(Duration::from_secs(10), client.get_block_number()).await;

                match block_result {
                    Ok(Ok(block)) => println!("  ✓ Block number: {}", block),
                    Ok(Err(e)) => println!("  ✗ RPC call failed: {}", e),
                    Err(_) => println!("  ✗ RPC call timeout"),
                }
            }
            Ok(Err(e)) => println!("  ✗ Connection failed: {}", e),
            Err(_) => println!("  ✗ Connection timeout after {:?}", WS_CONNECT_TIMEOUT),
        }
    }
}

#[tokio::test]
#[ignore] // Requires network access + takes time waiting for logs
async fn test_ws_subscribe_logs_with_timeout() {
    let client = timeout(
        WS_CONNECT_TIMEOUT,
        create_rpc_client("wss://polygon-bor-rpc.publicnode.com"),
    )
    .await
    .expect("connection timeout")
    .expect("failed to create WS client");

    // Subscribe to Polymarket CTF events
    let filter = LogFilter::new().address(POLYMARKET_CTF);

    println!("Subscribing to Polymarket CTF logs...");

    let mut stream = timeout(Duration::from_secs(10), client.subscribe_logs(&filter))
        .await
        .expect("subscribe timeout")
        .expect("failed to subscribe");

    println!(
        "Subscription active. Waiting for logs (timeout: {:?})...",
        WS_LOG_TIMEOUT
    );
    println!("(Polymarket must have activity for logs to appear)");

    // Wait for at least one log or timeout
    let log_result = timeout(WS_LOG_TIMEOUT, stream.next()).await;

    match log_result {
        Ok(Some(Ok(log))) => {
            println!("  ✓ Received log!");
            println!("    Block: {:?}", log.block_number);
            println!("    Tx: {:?}", log.transaction_hash);
            println!("    Topics: {}", log.inner.topics().len());
        }
        Ok(Some(Err(e))) => {
            println!("  ✗ Stream error: {}", e);
        }
        Ok(None) => {
            println!("  ✗ Stream ended unexpectedly");
        }
        Err(_) => {
            println!(
                "  ⚠ No logs received within {:?} (this is OK if Polymarket is quiet)",
                WS_LOG_TIMEOUT
            );
        }
    }
}

#[tokio::test]
#[ignore] // Requires network access
async fn test_ws_subscribe_any_logs() {
    // Subscribe to ANY logs (not filtered) to verify subscription works
    let client = timeout(
        WS_CONNECT_TIMEOUT,
        create_rpc_client("wss://polygon-bor-rpc.publicnode.com"),
    )
    .await
    .expect("connection timeout")
    .expect("failed to create WS client");

    // Empty filter = all logs
    let filter = LogFilter::new();

    println!("Subscribing to all Polygon logs...");

    let mut stream = timeout(Duration::from_secs(10), client.subscribe_logs(&filter))
        .await
        .expect("subscribe timeout")
        .expect("failed to subscribe");

    println!("Waiting for any log (should be fast on Polygon)...");

    // Polygon has high throughput, should get a log quickly
    let log_result = timeout(Duration::from_secs(30), stream.next()).await;

    match log_result {
        Ok(Some(Ok(log))) => {
            println!("  ✓ Received log from block {:?}", log.block_number);
        }
        Ok(Some(Err(e))) => {
            panic!("Stream error: {}", e);
        }
        Ok(None) => {
            panic!("Stream ended unexpectedly");
        }
        Err(_) => {
            panic!("No logs received within 30s - Polygon should have activity");
        }
    }
}

#[tokio::test]
#[ignore] // Requires network access
async fn test_ws_multiple_logs() {
    let client = timeout(
        WS_CONNECT_TIMEOUT,
        create_rpc_client("wss://polygon-bor-rpc.publicnode.com"),
    )
    .await
    .expect("connection timeout")
    .expect("failed to create WS client");

    // Subscribe to all logs
    let filter = LogFilter::new();

    let mut stream = timeout(Duration::from_secs(10), client.subscribe_logs(&filter))
        .await
        .expect("subscribe timeout")
        .expect("failed to subscribe");

    println!("Collecting logs for 10 seconds...");

    let mut count = 0;
    let collection_timeout = Duration::from_secs(10);
    let start = std::time::Instant::now();

    while start.elapsed() < collection_timeout {
        match timeout(Duration::from_secs(2), stream.next()).await {
            Ok(Some(Ok(_))) => {
                count += 1;
                if count % 100 == 0 {
                    println!("  Received {} logs...", count);
                }
            }
            Ok(Some(Err(e))) => {
                println!("  Stream error after {} logs: {}", count, e);
                break;
            }
            Ok(None) => {
                println!("  Stream ended after {} logs", count);
                break;
            }
            Err(_) => {
                // Timeout waiting for next log, continue
            }
        }
    }

    println!("  ✓ Collected {} logs in {:?}", count, start.elapsed());
    assert!(count > 0, "Should receive at least some logs on Polygon");
}
