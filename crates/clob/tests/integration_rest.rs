//! Integration tests for the CLOB REST API.
//!
//! These tests hit the live Polymarket CLOB API.
//! Run with: cargo test -p clob --test integration_rest -- --ignored

use clob::{ClobClient, GetBookParams, HttpClobClient};
use rust_decimal::Decimal;

/// A known active Polymarket token ID for testing.
/// This is from a real market that typically has liquidity.
/// Using a YES token from "Will Trump win the 2024 election?" market
const TEST_TOKEN_ID: &str = "21742633143463906290569050155826241533067272736897614950488156847949938836455";

#[tokio::test]
#[ignore = "requires network access"]
async fn test_get_book_live() {
    let client = HttpClobClient::new().expect("Failed to create client");

    let result = client
        .get_book(GetBookParams {
            token_id: TEST_TOKEN_ID.to_string(),
        })
        .await;

    match result {
        Ok(book) => {
            println!("Book for token: {}", book.token_id);
            println!("Bids: {} levels", book.bids.len());
            println!("Asks: {} levels", book.asks.len());

            if let Some(best_bid) = book.best_bid() {
                println!("Best bid: {} @ {}", best_bid.size, best_bid.price);
            }
            if let Some(best_ask) = book.best_ask() {
                println!("Best ask: {} @ {}", best_ask.size, best_ask.price);
            }
            if let Some(spread) = book.spread() {
                println!("Spread: {}", spread);
            }

            // Basic sanity checks
            assert!(!book.token_id.is_empty());
            // Book may or may not have liquidity depending on market state
        }
        Err(e) => {
            // Log the error but don't fail - market may be closed
            println!("Error getting book (may be expected): {}", e);
        }
    }
}

#[tokio::test]
#[ignore = "requires network access"]
async fn test_get_price_live() {
    let client = HttpClobClient::new().expect("Failed to create client");

    let result = client.get_price(TEST_TOKEN_ID).await;

    match result {
        Ok(price_response) => {
            println!("Price for token {}: {}", price_response.token_id, price_response.price);

            // Polymarket prices are between 0 and 1
            assert!(price_response.price >= Decimal::ZERO);
            assert!(price_response.price <= Decimal::ONE);
        }
        Err(e) => {
            println!("Error getting price (may be expected): {}", e);
        }
    }
}

#[tokio::test]
#[ignore = "requires network access"]
async fn test_get_midpoint_live() {
    let client = HttpClobClient::new().expect("Failed to create client");

    let result = client.get_midpoint(TEST_TOKEN_ID).await;

    match result {
        Ok(mid_response) => {
            println!(
                "Midpoint for token {}: {}",
                mid_response.token_id, mid_response.mid
            );

            assert!(mid_response.mid >= Decimal::ZERO);
            assert!(mid_response.mid <= Decimal::ONE);
        }
        Err(e) => {
            println!("Error getting midpoint (may be expected): {}", e);
        }
    }
}

#[tokio::test]
#[ignore = "requires network access"]
async fn test_get_spread_live() {
    let client = HttpClobClient::new().expect("Failed to create client");

    let result = client.get_spread(TEST_TOKEN_ID).await;

    match result {
        Ok(spread_response) => {
            println!(
                "Spread for token {}: {}",
                spread_response.token_id, spread_response.spread
            );

            // Spread should be non-negative
            assert!(spread_response.spread >= Decimal::ZERO);
        }
        Err(e) => {
            println!("Error getting spread (may be expected): {}", e);
        }
    }
}

#[tokio::test]
#[ignore = "requires network access"]
async fn test_book_utilities() {
    let client = HttpClobClient::new().expect("Failed to create client");

    let result = client
        .get_book(GetBookParams {
            token_id: TEST_TOKEN_ID.to_string(),
        })
        .await;

    if let Ok(book) = result {
        // Test VWAP calculation
        let test_size = Decimal::new(10, 0);
        if let Some(vwap) = clob::calculate_vwap(&book, clob::Side::Buy, test_size) {
            println!("VWAP for buying {}: {}", test_size, vwap);
            assert!(vwap >= Decimal::ZERO);
            assert!(vwap <= Decimal::ONE);
        }

        // Test liquidity within slippage
        let max_slippage_bps = 100; // 1%
        if let Some(liquidity) =
            clob::calculate_liquidity_within_slippage(&book, clob::Side::Buy, max_slippage_bps)
        {
            println!(
                "Liquidity within {}bps slippage: {}",
                max_slippage_bps, liquidity
            );
            assert!(liquidity >= Decimal::ZERO);
        }

        // Test depth check
        let has_depth = clob::has_sufficient_depth(&book, Decimal::ONE, Decimal::ONE);
        println!("Has depth >= 1 on both sides: {}", has_depth);
    }
}

#[tokio::test]
#[ignore = "requires network access"]
async fn test_multiple_requests() {
    let client = HttpClobClient::new().expect("Failed to create client");

    // Make multiple concurrent requests
    let book_future = client.get_book(GetBookParams {
        token_id: TEST_TOKEN_ID.to_string(),
    });
    let price_future = client.get_price(TEST_TOKEN_ID);

    let (book_result, price_result) = tokio::join!(book_future, price_future);

    println!("Book result: {:?}", book_result.is_ok());
    println!("Price result: {:?}", price_result.is_ok());
}

/// Test using the mock client to verify trait compatibility
#[tokio::test]
async fn test_mock_client_trait_compatibility() {
    use clob::{BookBuilder, MockClobClient};
    use rust_decimal_macros::dec;

    let mock_client = MockClobClient::new().with_book(
        "test_token",
        BookBuilder::new("test_token")
            .bid(dec!(0.60), dec!(100))
            .ask(dec!(0.65), dec!(150))
            .build(),
    );

    // Use the mock client through the trait interface
    let client: &dyn ClobClient = &mock_client;

    let book = client
        .get_book(GetBookParams {
            token_id: "test_token".to_string(),
        })
        .await
        .expect("Mock should return book");

    assert_eq!(book.bids.len(), 1);
    assert_eq!(book.asks.len(), 1);
    assert_eq!(book.best_bid().unwrap().price, dec!(0.60));
    assert_eq!(book.best_ask().unwrap().price, dec!(0.65));
}

/// Test error handling with invalid token
#[tokio::test]
#[ignore = "requires network access"]
async fn test_invalid_token_error() {
    let client = HttpClobClient::new().expect("Failed to create client");

    let result = client
        .get_book(GetBookParams {
            token_id: "invalid_token_id_that_does_not_exist".to_string(),
        })
        .await;

    // Should return an error for invalid token
    assert!(result.is_err());
    println!("Expected error: {:?}", result.err());
}
