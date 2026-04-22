//! Order intent generator for the Execution Engine service.

use chrono::Utc;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use uuid::Uuid;

use crate::error::{ExecutionEngineError, Result};
use crate::types::{BookCache, OrderIntentV1, OrderSide};

/// Polymarket CLOB tick size for the typical price range (0.01–0.99).
/// Prices must be multiples of this or the CLOB rejects the order with
/// "breaks minimum tick size rule". This is the most common tick; some very
/// low-price markets use 0.001, but those are rare and we round conservatively
/// here (toward a fillable price) rather than querying metadata per-market.
const DEFAULT_TICK_SIZE: Decimal = dec!(0.01);

/// Snap `price` to the CLOB tick grid for the given side.
/// BUY rounds UP (willing to pay slightly more) so we remain marketable.
/// SELL rounds DOWN (willing to accept slightly less) so we remain marketable.
fn round_to_tick(price: Decimal, tick_size: Decimal, side: OrderSide) -> Decimal {
    if tick_size.is_zero() {
        return price;
    }
    let ticks = price / tick_size;
    match side {
        OrderSide::Buy => ticks.ceil() * tick_size,
        OrderSide::Sell => ticks.floor() * tick_size,
    }
}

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
    max_price_deviation_from_mid: f64,
    copy_fee_cents_per_share: Decimal,
) -> Result<OrderIntentV1> {
    // Check book age. Allow up to CLOCK_SKEW_TOLERANCE_MS of "future" timestamp to
    // tolerate small clock drift between clob_ws and execution_engine containers (NTP sync
    // jitter or Docker host clock differences). Without this, valid books are silently
    // rejected whenever the clob_ws container clock is slightly ahead.
    const CLOCK_SKEW_TOLERANCE_MS: i64 = 500;
    let now_ms = Utc::now().timestamp_millis();
    let book_age_ms = now_ms - book.timestamp_ms;

    if book_age_ms < -CLOCK_SKEW_TOLERANCE_MS {
        return Err(ExecutionEngineError::InvalidBookCache(
            format!(
                "Book timestamp is in the future beyond tolerance: {} > {} (skew {}ms > {}ms)",
                book.timestamp_ms, now_ms, -book_age_ms, CLOCK_SKEW_TOLERANCE_MS
            )
        ));
    }

    // Treat small negative ages as zero (clock skew, not actual freshness).
    let effective_age_ms = book_age_ms.max(0);

    if effective_age_ms > book_stale_ms as i64 {
        return Err(ExecutionEngineError::BookStale {
            age_ms: effective_age_ms,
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

    // Get price from book, and also ensure there's actual liquidity at that price.
    // Without a size check we might emit orders that are guaranteed to fail on the CLOB
    // because the book has a stale price quote with zero remaining size.
    let limit_price = match side {
        OrderSide::Buy => {
            let price = book.best_ask_price.ok_or_else(|| {
                ExecutionEngineError::InvalidBookCache(
                    format!("No ask price available for token {}", token_id)
                )
            })?;
            let ask_size = book.best_ask_size.unwrap_or(Decimal::ZERO);
            if ask_size <= Decimal::ZERO {
                return Err(ExecutionEngineError::InvalidBookCache(
                    format!("Ask side has zero liquidity for token {}", token_id)
                ));
            }
            price
        }
        OrderSide::Sell => {
            let price = book.best_bid_price.ok_or_else(|| {
                ExecutionEngineError::InvalidBookCache(
                    format!("No bid price available for token {}", token_id)
                )
            })?;
            let bid_size = book.best_bid_size.unwrap_or(Decimal::ZERO);
            if bid_size <= Decimal::ZERO {
                return Err(ExecutionEngineError::InvalidBookCache(
                    format!("Bid side has zero liquidity for token {}", token_id)
                ));
            }
            price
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

    // Optional fee skew to "bake in" copy fee at execution-price level.
    let limit_price_with_fee = if copy_fee_cents_per_share > Decimal::ZERO {
        match side {
            OrderSide::Buy => limit_price_with_slippage + (copy_fee_cents_per_share / dec!(100)),
            OrderSide::Sell => (limit_price_with_slippage - (copy_fee_cents_per_share / dec!(100))).max(dec!(0.01)),
        }
    } else {
        limit_price_with_slippage
    };

    // Round to the CLOB tick grid. Polymarket rejects orders whose price isn't
    // a multiple of the market tick size (typically 0.01). Round in the side's
    // favor so the order stays marketable after the snap.
    let limit_price_ticked = round_to_tick(limit_price_with_fee, DEFAULT_TICK_SIZE, side);

    // Skip orders whose limit price is far from book mid. These are caused by
    // stale book data or markets that have moved since the leader traded. They
    // would reserve CLOB balance without filling, starving other orders.
    if max_price_deviation_from_mid > 0.0 {
        if let Some(mid) = book.mid_price() {
            if mid > Decimal::ZERO {
                let ratio = limit_price_ticked / mid;
                let deviation = (ratio - Decimal::ONE).abs();
                let threshold = Decimal::from_f64_retain(max_price_deviation_from_mid)
                    .unwrap_or(dec!(0.20));
                if deviation > threshold {
                    return Err(ExecutionEngineError::PriceDeviationTooLarge(
                        format!(
                            "token {}: limit {} vs mid {} ({:.1}% > {:.1}%)",
                            token_id,
                            limit_price_ticked,
                            mid,
                            deviation * dec!(100),
                            threshold * dec!(100),
                        )
                    ));
                }
            }
        }
    }

    // Set expiration (FAK orders expire quickly)
    let expires_at_ms = now_ms + 1500; // 1.5 seconds from now

    Ok(OrderIntentV1::new(
        plan_id,
        relationship_id,
        market_id,
        token_id,
        side,
        size,
        limit_price_ticked,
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
            0.20,
            Decimal::ZERO,
        )
        .unwrap();

        assert_eq!(intent.side, OrderSide::Buy);
        assert_eq!(intent.size, dec!(10));
        // Limit price: ask * (1 + 0.0075) = 0.654875, then ceil to 0.01 tick = 0.66
        assert_eq!(intent.limit_price, dec!(0.66));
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
            0.20,
            Decimal::ZERO,
        )
        .unwrap();

        assert_eq!(intent.side, OrderSide::Sell);
        assert_eq!(intent.size, dec!(10));
        // Limit price: bid * (1 - 0.0075) = 0.5955, then floor to 0.01 tick = 0.59
        assert_eq!(intent.limit_price, dec!(0.59));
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
            0.20,
            Decimal::ZERO,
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
            0.20,
            Decimal::ZERO,
        );

        assert!(result.is_err());
    }

    #[test]
    fn test_round_to_tick_buy_rounds_up() {
        // 0.7052 → 0.71 (must remain marketable for a BUY)
        assert_eq!(round_to_tick(dec!(0.7052), dec!(0.01), OrderSide::Buy), dec!(0.71));
        // Already on tick
        assert_eq!(round_to_tick(dec!(0.70), dec!(0.01), OrderSide::Buy), dec!(0.70));
    }

    #[test]
    fn test_round_to_tick_sell_rounds_down() {
        // 0.7052 → 0.70 (must remain marketable for a SELL)
        assert_eq!(round_to_tick(dec!(0.7052), dec!(0.01), OrderSide::Sell), dec!(0.70));
        // Already on tick
        assert_eq!(round_to_tick(dec!(0.70), dec!(0.01), OrderSide::Sell), dec!(0.70));
    }

    #[test]
    fn test_generate_order_intent_price_is_on_tick_grid() {
        // Regression: execution_engine previously emitted prices like 0.7052493 that
        // CLOB rejected with "breaks minimum tick size rule".
        let now_ms = Utc::now().timestamp_millis();
        let book = make_book(Some(dec!(0.70)), Some(dec!(0.70)), now_ms - 100);

        let intent = generate_order_intent(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "market_123".to_string(),
            "token_456".to_string(),
            dec!(1.42857), // matches the real failing order
            &book,
            75,
            1200,
            0.20,
            Decimal::ZERO,
        )
        .unwrap();

        // Price must be a multiple of 0.01
        let remainder = intent.limit_price % dec!(0.01);
        assert_eq!(remainder, dec!(0), "price {} is not on 0.01 tick", intent.limit_price);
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
            0.20,
            Decimal::ZERO,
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
            0.20,
            Decimal::ZERO,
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
            0.20,
            Decimal::ZERO,
        )
        .unwrap();

        // BUY: limit = 0.65 * (1 + 0.01) = 0.6565, then ceil to 0.01 tick = 0.66
        assert_eq!(intent.limit_price, dec!(0.66));
    }

    #[test]
    fn test_price_deviation_skips_wide_spread() {
        let now_ms = Utc::now().timestamp_millis();
        // Very wide book: bid=0.10, ask=0.50 → mid=0.30
        // BUY limit = 0.50 * 1.0075 → tick 0.51. Deviation = |0.51/0.30 - 1| = 70%
        let book = BookCache {
            best_bid_price: Some(dec!(0.10)),
            best_bid_size: Some(dec!(100)),
            best_ask_price: Some(dec!(0.50)),
            best_ask_size: Some(dec!(100)),
            timestamp_ms: now_ms - 100,
        };
        let result = generate_order_intent(
            Uuid::new_v4(), Uuid::new_v4(),
            "m".into(), "t".into(), dec!(10), &book, 75, 1200, 0.20,
            Decimal::ZERO,
        );
        assert!(matches!(result, Err(ExecutionEngineError::PriceDeviationTooLarge(_))));
    }

    #[test]
    fn test_price_deviation_passes_tight_spread() {
        let now_ms = Utc::now().timestamp_millis();
        // Tight book: bid=0.60, ask=0.65 → mid=0.625. BUY limit ≈ 0.66
        // Deviation = |0.66/0.625 - 1| ≈ 5.6% < 20%
        let book = make_book(Some(dec!(0.60)), Some(dec!(0.65)), now_ms - 100);
        let result = generate_order_intent(
            Uuid::new_v4(), Uuid::new_v4(),
            "m".into(), "t".into(), dec!(10), &book, 75, 1200, 0.20,
            Decimal::ZERO,
        );
        assert!(result.is_ok());
    }

    #[test]
    fn test_price_deviation_disabled_when_zero() {
        let now_ms = Utc::now().timestamp_millis();
        let book = BookCache {
            best_bid_price: Some(dec!(0.10)),
            best_bid_size: Some(dec!(100)),
            best_ask_price: Some(dec!(0.50)),
            best_ask_size: Some(dec!(100)),
            timestamp_ms: now_ms - 100,
        };
        // threshold = 0.0 disables the check
        let result = generate_order_intent(
            Uuid::new_v4(), Uuid::new_v4(),
            "m".into(), "t".into(), dec!(10), &book, 75, 1200, 0.0,
            Decimal::ZERO,
        );
        assert!(result.is_ok());
    }

    #[test]
    fn test_copy_fee_skews_buy_limit_up() {
        let now_ms = Utc::now().timestamp_millis();
        let book = make_book(Some(dec!(0.50)), Some(dec!(0.50)), now_ms - 100);
        let intent = generate_order_intent(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "m".into(),
            "t".into(),
            dec!(10),
            &book,
            0,
            1200,
            0.20,
            dec!(1), // +$0.01/share
        )
        .unwrap();
        assert_eq!(intent.limit_price, dec!(0.51));
    }

    #[test]
    fn test_copy_fee_skews_sell_limit_down() {
        let now_ms = Utc::now().timestamp_millis();
        let book = make_book(Some(dec!(0.50)), Some(dec!(0.50)), now_ms - 100);
        let intent = generate_order_intent(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "m".into(),
            "t".into(),
            dec!(-10),
            &book,
            0,
            1200,
            0.20,
            dec!(1), // -$0.01/share
        )
        .unwrap();
        assert_eq!(intent.limit_price, dec!(0.49));
    }
}

