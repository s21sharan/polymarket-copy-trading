//! Order intent generator for the Execution Engine service.

use chrono::Utc;
use rust_decimal::Decimal;
use uuid::Uuid;

use crate::error::{ExecutionEngineError, Result};
use crate::types::{BookCache, OrderIntentV1, OrderSide, OrderType};

/// Generate an order intent from a rebalance plan target.
///
/// # Arguments
///
/// * `plan_id` - The rebalance plan ID
/// * `relationship_id` - The copy relationship ID
/// * `market_id` - The market ID
/// * `token_id` - The token ID
/// * `desired_delta` - The desired position delta (positive = buy, negative = sell)
/// * `book` - The book cache for this token
/// * `max_slippage_bps` - Maximum slippage in basis points
/// * `book_stale_ms` - Maximum age of book cache in milliseconds
///
/// # Returns
///
/// An `OrderIntentV1` if the book is valid and not stale, otherwise an error.
pub fn generate_order_intent(
    plan_id: Uuid,
    relationship_id: Uuid,
    market_id: String,
    token_id: String,
    desired_delta: Decimal,
    book: &BookCache,
    max_slippage_bps: u32,
    book_stale_ms: u64,
) -> Result<OrderIntentV1> {
    // Check book age
    let now_ms = Utc::now().timestamp_millis();
    let book_age_ms = now_ms - book.timestamp_ms;

    if book_age_ms < 0 {
        return Err(ExecutionEngineError::InvalidBookCache(
            format!("Book timestamp is in the future: {} > {}", book.timestamp_ms, now_ms)
        ));
    }

    if book_age_ms > book_stale_ms as i64 {
        return Err(ExecutionEngineError::BookStale {
            age_ms: book_age_ms,
            threshold_ms: book_stale_ms,
        });
    }

    // Determine side and size
    let (side, size) = if desired_delta > Decimal::ZERO {
        (OrderSide::Buy, desired_delta)
    } else if desired_delta < Decimal::ZERO {
        (OrderSide::Sell, desired_delta.abs())
    } else {
        return Err(ExecutionEngineError::InvalidBookCache(
            "Desired delta is zero, no order needed".to_string()
        ));
    };

    // Get price from book
    let limit_price = match side {
        OrderSide::Buy => {
            book.best_ask_price.ok_or_else(|| {
                ExecutionEngineError::InvalidBookCache(
                    format!("No ask price available for token {}", token_id)
                )
            })?
        }
        OrderSide::Sell => {
            book.best_bid_price.ok_or_else(|| {
                ExecutionEngineError::InvalidBookCache(
                    format!("No bid price available for token {}", token_id)
                )
            })?
        }
    };

    // Apply slippage
    let slippage_multiplier = Decimal::from(max_slippage_bps) / Decimal::from(10000);
    let limit_price_with_slippage = match side {
        OrderSide::Buy => {
            // BUY: limit = best_ask * (1 + slippage_bps / 10000)
            limit_price * (Decimal::ONE + slippage_multiplier)
        }
        OrderSide::Sell => {
            // SELL: limit = best_bid * (1 - slippage_bps / 10000)
            limit_price * (Decimal::ONE - slippage_multiplier)
        }
    };

    // Set expiration (FAK orders expire quickly)
    let expires_at_ms = now_ms + 1500; // 1.5 seconds from now

    Ok(OrderIntentV1::new(
        plan_id,
        relationship_id,
        market_id,
        token_id,
        side,
        size,
        limit_price_with_slippage,
        max_slippage_bps,
        expires_at_ms,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn make_book(bid: Option<Decimal>, ask: Option<Decimal>, timestamp_ms: i64) -> BookCache {
        BookCache {
            best_bid_price: bid,
            best_bid_size: Some(dec!(100)),
            best_ask_price: ask,
            best_ask_size: Some(dec!(100)),
            timestamp_ms,
        }
    }

    #[test]
    fn test_generate_order_intent_buy() {
        let now_ms = Utc::now().timestamp_millis();
        let book = make_book(Some(dec!(0.60)), Some(dec!(0.65)), now_ms - 100);

        let intent = generate_order_intent(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "market_123".to_string(),
            "token_456".to_string(),
            dec!(10), // Buy 10 tokens
            &book,
            75, // 0.75% slippage
            1200,
        )
        .unwrap();

        assert_eq!(intent.side, OrderSide::Buy);
        assert_eq!(intent.size, dec!(10));
        // Limit price should be ask * (1 + 0.0075) = 0.65 * 1.0075 = 0.654875
        assert_eq!(intent.limit_price, dec!(0.65) * (dec!(1) + dec!(75) / dec!(10000)));
    }

    #[test]
    fn test_generate_order_intent_sell() {
        let now_ms = Utc::now().timestamp_millis();
        let book = make_book(Some(dec!(0.60)), Some(dec!(0.65)), now_ms - 100);

        let intent = generate_order_intent(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "market_123".to_string(),
            "token_456".to_string(),
            dec!(-10), // Sell 10 tokens
            &book,
            75,
            1200,
        )
        .unwrap();

        assert_eq!(intent.side, OrderSide::Sell);
        assert_eq!(intent.size, dec!(10));
        // Limit price should be bid * (1 - 0.0075) = 0.60 * 0.9925 = 0.5955
        assert_eq!(intent.limit_price, dec!(0.60) * (dec!(1) - dec!(75) / dec!(10000)));
    }

    #[test]
    fn test_generate_order_intent_book_stale() {
        let now_ms = Utc::now().timestamp_millis();
        let book = make_book(Some(dec!(0.60)), Some(dec!(0.65)), now_ms - 2000); // 2 seconds old

        let result = generate_order_intent(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "market_123".to_string(),
            "token_456".to_string(),
            dec!(10),
            &book,
            75,
            1200, // Stale threshold is 1.2 seconds
        );

        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            ExecutionEngineError::BookStale { .. }
        ));
    }

    #[test]
    fn test_generate_order_intent_missing_price() {
        let now_ms = Utc::now().timestamp_millis();
        let book = make_book(Some(dec!(0.60)), None, now_ms - 100); // No ask price

        let result = generate_order_intent(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "market_123".to_string(),
            "token_456".to_string(),
            dec!(10), // Buy requires ask price
            &book,
            75,
            1200,
        );

        assert!(result.is_err());
    }

    #[test]
    fn test_generate_order_intent_zero_delta() {
        let now_ms = Utc::now().timestamp_millis();
        let book = make_book(Some(dec!(0.60)), Some(dec!(0.65)), now_ms - 100);

        let result = generate_order_intent(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "market_123".to_string(),
            "token_456".to_string(),
            dec!(0), // Zero delta
            &book,
            75,
            1200,
        );

        assert!(result.is_err());
    }

    #[test]
    fn test_generate_order_intent_future_timestamp() {
        let now_ms = Utc::now().timestamp_millis();
        let book = make_book(Some(dec!(0.60)), Some(dec!(0.65)), now_ms + 1000); // Future timestamp

        let result = generate_order_intent(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "market_123".to_string(),
            "token_456".to_string(),
            dec!(10),
            &book,
            75,
            1200,
        );

        assert!(result.is_err());
    }

    #[test]
    fn test_generate_order_intent_slippage_calculation() {
        let now_ms = Utc::now().timestamp_millis();
        let book = make_book(Some(dec!(0.60)), Some(dec!(0.65)), now_ms - 100);

        let intent = generate_order_intent(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "market_123".to_string(),
            "token_456".to_string(),
            dec!(10),
            &book,
            100, // 1% slippage
            1200,
        )
        .unwrap();

        // BUY: limit = 0.65 * (1 + 0.01) = 0.6565
        let expected = dec!(0.65) * (dec!(1) + dec!(100) / dec!(10000));
        assert_eq!(intent.limit_price, expected);
    }
}

