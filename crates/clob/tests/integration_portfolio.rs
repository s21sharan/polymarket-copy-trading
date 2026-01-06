//! Integration tests for CLOB and Portfolio crate interoperability.
//!
//! These tests verify that the CLOB crate types work correctly with the portfolio crate.

use alloy::primitives::Address;
use clob::{BookBuilder, MockClobClient, OrderBuilder, Side};
use portfolio::{Position, PositionDelta, Outcome};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

/// Test that CLOB Side can be used with Portfolio PositionDelta
#[test]
fn test_side_with_position_delta() {
    // Create a position delta (from portfolio crate)
    let delta = PositionDelta {
        token_id: "token_123".to_string(),
        market_id: "market_456".to_string(),
        outcome: Outcome::Yes,
        amount_delta: dec!(50), // Buying 50 units
    };

    // Determine CLOB side based on delta
    let side = if delta.amount_delta > Decimal::ZERO {
        Side::Buy
    } else {
        Side::Sell
    };

    assert_eq!(side, Side::Buy);
    assert!(delta.is_buy());
}

/// Test creating order from position delta
#[test]
fn test_order_from_position_delta() {
    let delta = PositionDelta {
        token_id: "token_abc".to_string(),
        market_id: "market_123".to_string(),
        outcome: Outcome::Yes,
        amount_delta: dec!(-20), // Selling 20 units
    };

    let side = if delta.amount_delta > Decimal::ZERO {
        Side::Buy
    } else {
        Side::Sell
    };

    let order = OrderBuilder::new("order_1", &delta.token_id)
        .side(side)
        .price(dec!(0.65))
        .size(delta.amount_delta.abs())
        .build();

    assert_eq!(order.side, Side::Sell);
    assert_eq!(order.size, dec!(20));
    assert_eq!(order.token_id, "token_abc");
    assert!(delta.is_sell());
}

/// Test using book data for position sizing
#[test]
fn test_book_for_position_sizing() {
    // Create a mock book with liquidity
    let book = BookBuilder::new("test_token")
        .bid(dec!(0.60), dec!(500))
        .bid(dec!(0.59), dec!(300))
        .ask(dec!(0.65), dec!(400))
        .ask(dec!(0.66), dec!(200))
        .build();

    // Calculate how much we could buy within liquidity
    let available_ask_liquidity = book.ask_depth();
    assert_eq!(available_ask_liquidity, dec!(600)); // 400 + 200

    // Create a portfolio position
    let current_position = Position::new(
        Address::ZERO,
        "test_token".to_string(),
        dec!(100),
    );

    // Suppose we want to increase to 200 units
    let target_size = dec!(200);
    let required_delta = target_size - current_position.balance;
    assert_eq!(required_delta, dec!(100));

    // Check if liquidity is sufficient
    assert!(required_delta <= available_ask_liquidity);
}

/// Test VWAP calculation for rebalance planning
#[test]
fn test_vwap_for_rebalance() {
    let book = BookBuilder::new("test_token")
        .ask(dec!(0.65), dec!(50))
        .ask(dec!(0.66), dec!(50))
        .ask(dec!(0.67), dec!(100))
        .build();

    // Calculate VWAP for buying 100 units
    let vwap = clob::calculate_vwap(&book, Side::Buy, dec!(100));

    // Should fill 50 @ 0.65 + 50 @ 0.66 = (32.5 + 33) / 100 = 0.655
    assert_eq!(vwap, Some(dec!(0.655)));

    // This VWAP can be used to estimate execution cost for portfolio rebalancing
    let trade_size = dec!(100);
    let estimated_cost = vwap.unwrap() * trade_size;
    assert_eq!(estimated_cost, dec!(65.5));
}

/// Test slippage calculation for risk management
#[test]
fn test_slippage_for_risk() {
    let expected_price = dec!(0.65);
    let actual_price = dec!(0.66);

    let slippage_bps = clob::calculate_slippage_bps(expected_price, actual_price, Side::Buy);

    // Slippage should be positive (paid more than expected)
    assert!(slippage_bps > dec!(0));

    // Check if slippage is acceptable (e.g., max 200 bps = 2%)
    let acceptable = clob::is_slippage_acceptable(expected_price, actual_price, Side::Buy, 200);
    assert!(acceptable); // ~153 bps is within 200 bps tolerance

    let acceptable_strict = clob::is_slippage_acceptable(expected_price, actual_price, Side::Buy, 100);
    assert!(!acceptable_strict); // ~153 bps exceeds 100 bps tolerance
}

/// Test limit price calculation
#[test]
fn test_limit_price_for_order() {
    let midpoint = dec!(0.65);
    let slippage_bps = 100; // 1%

    // For a buy, we're willing to pay up to 1% more
    let buy_limit = clob::calculate_limit_price(midpoint, Side::Buy, slippage_bps);
    assert_eq!(buy_limit, dec!(0.6565));

    // For a sell, we're willing to accept 1% less
    let sell_limit = clob::calculate_limit_price(midpoint, Side::Sell, slippage_bps);
    assert_eq!(sell_limit, dec!(0.6435));
}

/// Test portfolio position delta to order conversion workflow
#[test]
fn test_full_position_to_order_workflow() {
    // 1. Create leader and follower positions
    let leader_pos_a = Position::new(Address::ZERO, "token_a".to_string(), dec!(1000));
    let leader_pos_b = Position::new(Address::ZERO, "token_b".to_string(), dec!(500));

    let follower_pos_a = Position::new(Address::ZERO, "token_a".to_string(), dec!(100));
    let follower_pos_b = Position::new(Address::ZERO, "token_b".to_string(), dec!(75));

    // 2. Calculate scaling factor (follower has 10% of leader)
    let scale = dec!(0.1);

    // 3. Calculate target positions for follower
    let target_a = scale * leader_pos_a.balance;
    let target_b = scale * leader_pos_b.balance;

    assert_eq!(target_a, dec!(100));
    assert_eq!(target_b, dec!(50));

    // 4. Calculate deltas
    let delta_a = target_a - follower_pos_a.balance;
    let delta_b = target_b - follower_pos_b.balance;

    assert_eq!(delta_a, dec!(0)); // No change needed
    assert_eq!(delta_b, dec!(-25)); // Need to sell 25

    // 5. Create order for token_b (sell 25 units)
    if delta_b.abs() > Decimal::ZERO {
        let side = if delta_b > Decimal::ZERO { Side::Buy } else { Side::Sell };
        let order = OrderBuilder::new("order_b", "token_b")
            .side(side)
            .price(dec!(0.70))
            .size(delta_b.abs())
            .build();

        assert_eq!(order.side, Side::Sell);
        assert_eq!(order.size, dec!(25));
    }
}

/// Test mock client usage in portfolio rebalancing scenario
#[tokio::test]
async fn test_mock_client_for_portfolio() {
    use clob::{ClobClient, GetBookParams};

    // Setup mock client with books for our tokens
    let mock_client = MockClobClient::new()
        .with_book(
            "token_a",
            BookBuilder::new("token_a")
                .bid(dec!(0.60), dec!(1000))
                .ask(dec!(0.62), dec!(1000))
                .build(),
        )
        .with_book(
            "token_b",
            BookBuilder::new("token_b")
                .bid(dec!(0.70), dec!(500))
                .ask(dec!(0.72), dec!(500))
                .build(),
        );

    // Get books and verify liquidity
    let book_a = mock_client
        .get_book(GetBookParams { token_id: "token_a".to_string() })
        .await
        .unwrap();

    let book_b = mock_client
        .get_book(GetBookParams { token_id: "token_b".to_string() })
        .await
        .unwrap();

    // Verify liquidity is sufficient for planned trades
    assert!(book_a.ask_depth() >= dec!(100)); // Can buy 100 of token_a
    assert!(book_b.bid_depth() >= dec!(25));   // Can sell 25 of token_b
}

/// Test probability conversions for prediction markets
#[test]
fn test_probability_conversions() {
    // Polymarket prices represent implied probabilities
    let yes_price = dec!(0.65);
    let no_price = dec!(0.35);

    // Convert to percentages
    let yes_prob = clob::price_to_probability(yes_price);
    let no_prob = clob::price_to_probability(no_price);

    assert_eq!(yes_prob, dec!(65));
    assert_eq!(no_prob, dec!(35));

    // They should sum to 100% (minus spread)
    assert_eq!(yes_prob + no_prob, dec!(100));

    // Convert back
    assert_eq!(clob::probability_to_price(yes_prob), yes_price);
}

/// Test rounding for order submission
#[test]
fn test_order_rounding() {
    // Suppose we calculated we need to buy 105.7 units at 0.653
    let raw_size = dec!(105.7);
    let raw_price = dec!(0.653);

    // Round to lot size (minimum 1 unit)
    let rounded_size = clob::round_to_lot(raw_size, dec!(1));
    assert_eq!(rounded_size, dec!(105));

    // Round price to tick size (0.01)
    let rounded_price_buy = clob::round_to_tick(raw_price, dec!(0.01), Side::Buy);
    let rounded_price_sell = clob::round_to_tick(raw_price, dec!(0.01), Side::Sell);

    assert_eq!(rounded_price_buy, dec!(0.66)); // Round up for aggressive buy
    assert_eq!(rounded_price_sell, dec!(0.65)); // Round down for aggressive sell
}

/// Test applying position delta from portfolio crate
#[test]
fn test_apply_position_delta() {
    let pos = Position::new(Address::ZERO, "token_123".to_string(), dec!(100));

    let delta = PositionDelta {
        token_id: "token_123".to_string(),
        market_id: "market_456".to_string(),
        outcome: Outcome::Yes,
        amount_delta: dec!(50),
    };

    // Apply the delta using portfolio crate's method
    let new_pos = pos.apply_position_delta(&delta, Some(12345)).unwrap();

    assert_eq!(new_pos.balance, dec!(150));
    assert_eq!(new_pos.last_block, Some(12345));
}

/// Test position is_empty helper
#[test]
fn test_position_is_empty() {
    let empty_pos = Position::new(Address::ZERO, "token_123".to_string(), dec!(0));
    let filled_pos = Position::new(Address::ZERO, "token_123".to_string(), dec!(100));

    assert!(empty_pos.is_empty());
    assert!(!filled_pos.is_empty());
}
