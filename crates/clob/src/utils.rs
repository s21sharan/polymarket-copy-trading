//! Utility functions for CLOB operations.

use rust_decimal::Decimal;

use crate::types::{BookLevel, BookSnapshot, Side};

/// Calculate the slippage in basis points.
///
/// # Arguments
/// * `expected_price` - The expected execution price
/// * `actual_price` - The actual execution price
/// * `side` - The order side
///
/// # Returns
/// Slippage in basis points (positive means worse execution)
pub fn calculate_slippage_bps(
    expected_price: Decimal,
    actual_price: Decimal,
    side: Side,
) -> Decimal {
    if expected_price.is_zero() {
        return Decimal::ZERO;
    }

    let diff = match side {
        // For buys, slippage is positive if actual > expected
        Side::Buy => actual_price - expected_price,
        // For sells, slippage is positive if actual < expected
        Side::Sell => expected_price - actual_price,
    };

    // Convert to basis points (multiply by 10000)
    (diff / expected_price) * Decimal::from(10000)
}

/// Check if the slippage is within acceptable limits.
///
/// # Arguments
/// * `expected_price` - The expected execution price
/// * `actual_price` - The actual execution price
/// * `side` - The order side
/// * `max_slippage_bps` - Maximum acceptable slippage in basis points
///
/// # Returns
/// True if slippage is acceptable, false otherwise
pub fn is_slippage_acceptable(
    expected_price: Decimal,
    actual_price: Decimal,
    side: Side,
    max_slippage_bps: u16,
) -> bool {
    let slippage = calculate_slippage_bps(expected_price, actual_price, side);
    slippage <= Decimal::from(max_slippage_bps)
}

/// Calculate limit price with slippage tolerance.
///
/// # Arguments
/// * `reference_price` - The reference price
/// * `side` - The order side
/// * `slippage_bps` - Slippage tolerance in basis points
///
/// # Returns
/// Limit price adjusted for slippage
pub fn calculate_limit_price(reference_price: Decimal, side: Side, slippage_bps: u16) -> Decimal {
    let slippage_factor = Decimal::from(slippage_bps) / Decimal::from(10000);

    match side {
        // For buys, add slippage (willing to pay more)
        Side::Buy => reference_price * (Decimal::ONE + slippage_factor),
        // For sells, subtract slippage (willing to accept less)
        Side::Sell => reference_price * (Decimal::ONE - slippage_factor),
    }
}

/// Calculate the expected fill price for a market order using VWAP.
///
/// # Arguments
/// * `book` - The order book snapshot
/// * `side` - The order side
/// * `size` - The order size
///
/// # Returns
/// The expected fill price based on volume-weighted average price,
/// or None if there's insufficient liquidity
pub fn calculate_vwap(book: &BookSnapshot, side: Side, size: Decimal) -> Option<Decimal> {
    let levels = match side {
        // Buy orders consume asks
        Side::Buy => &book.asks,
        // Sell orders consume bids
        Side::Sell => &book.bids,
    };

    if levels.is_empty() || size.is_zero() {
        return None;
    }

    let mut remaining_size = size;
    let mut total_value = Decimal::ZERO;

    for level in levels {
        if remaining_size.is_zero() {
            break;
        }

        let fill_size = remaining_size.min(level.size);
        total_value += fill_size * level.price;
        remaining_size -= fill_size;
    }

    // Check if we could fill the entire order
    if remaining_size > Decimal::ZERO {
        return None; // Insufficient liquidity
    }

    Some(total_value / size)
}

/// Calculate the available liquidity within a price range.
///
/// # Arguments
/// * `book` - The order book snapshot
/// * `side` - The order side
/// * `max_slippage_bps` - Maximum slippage in basis points from best price
///
/// # Returns
/// Total size available within the price range, or None if no liquidity
pub fn calculate_liquidity_within_slippage(
    book: &BookSnapshot,
    side: Side,
    max_slippage_bps: u16,
) -> Option<Decimal> {
    let (levels, best_price) = match side {
        Side::Buy => {
            let best = book.best_ask().map(|l| l.price)?;
            (&book.asks, best)
        }
        Side::Sell => {
            let best = book.best_bid().map(|l| l.price)?;
            (&book.bids, best)
        }
    };

    if best_price.is_zero() {
        return Some(Decimal::ZERO);
    }

    let slippage_factor = Decimal::from(max_slippage_bps) / Decimal::from(10000);
    let max_price = match side {
        Side::Buy => best_price * (Decimal::ONE + slippage_factor),
        Side::Sell => best_price * (Decimal::ONE - slippage_factor),
    };

    let mut total_size = Decimal::ZERO;
    for level in levels {
        let price_acceptable = match side {
            Side::Buy => level.price <= max_price,
            Side::Sell => level.price >= max_price,
        };

        if price_acceptable {
            total_size += level.size;
        } else {
            break; // Book levels are sorted, so we can stop here
        }
    }

    Some(total_size)
}

/// Round a price to the tick size.
///
/// # Arguments
/// * `price` - The price to round
/// * `tick_size` - The minimum price increment
/// * `side` - The order side (determines rounding direction)
///
/// # Returns
/// Price rounded to the tick size
pub fn round_to_tick(price: Decimal, tick_size: Decimal, side: Side) -> Decimal {
    if tick_size.is_zero() {
        return price;
    }

    let ticks = price / tick_size;

    match side {
        // For buys, round up (more aggressive)
        Side::Buy => ticks.ceil() * tick_size,
        // For sells, round down (more aggressive)
        Side::Sell => ticks.floor() * tick_size,
    }
}

/// Round a size to the lot size.
///
/// # Arguments
/// * `size` - The size to round
/// * `lot_size` - The minimum size increment
///
/// # Returns
/// Size rounded down to the lot size
pub fn round_to_lot(size: Decimal, lot_size: Decimal) -> Decimal {
    if lot_size.is_zero() {
        return size;
    }

    (size / lot_size).floor() * lot_size
}

/// Calculate the notional value of an order.
///
/// # Arguments
/// * `price` - The order price
/// * `size` - The order size
///
/// # Returns
/// The notional value (price * size)
pub fn calculate_notional(price: Decimal, size: Decimal) -> Decimal {
    price * size
}

/// Calculate the implied probability from a price (0-1 range).
///
/// # Arguments
/// * `price` - The price (expected to be between 0 and 1)
///
/// # Returns
/// The implied probability as a percentage (0-100)
pub fn price_to_probability(price: Decimal) -> Decimal {
    price * Decimal::from(100)
}

/// Convert a probability percentage to a price.
///
/// # Arguments
/// * `probability` - The probability percentage (0-100)
///
/// # Returns
/// The price (0-1 range)
pub fn probability_to_price(probability: Decimal) -> Decimal {
    probability / Decimal::from(100)
}

/// Check if a book has sufficient depth.
///
/// # Arguments
/// * `book` - The order book snapshot
/// * `min_bid_depth` - Minimum bid depth required
/// * `min_ask_depth` - Minimum ask depth required
///
/// # Returns
/// True if the book has sufficient depth on both sides
pub fn has_sufficient_depth(
    book: &BookSnapshot,
    min_bid_depth: Decimal,
    min_ask_depth: Decimal,
) -> bool {
    book.bid_depth() >= min_bid_depth && book.ask_depth() >= min_ask_depth
}

/// Find the price level at which a given size would be filled.
///
/// # Arguments
/// * `levels` - The book levels (bids or asks)
/// * `size` - The size to fill
///
/// # Returns
/// The worst price needed to fill the order, or None if insufficient liquidity
pub fn find_fill_price(levels: &[BookLevel], size: Decimal) -> Option<Decimal> {
    let mut remaining = size;

    for level in levels {
        if remaining <= level.size {
            return Some(level.price);
        }
        remaining -= level.size;
    }

    None // Insufficient liquidity
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    // ==================== Slippage Tests ====================

    #[test]
    fn test_calculate_slippage_bps_buy_no_slippage() {
        let slippage = calculate_slippage_bps(dec!(0.65), dec!(0.65), Side::Buy);
        assert_eq!(slippage, dec!(0));
    }

    #[test]
    fn test_calculate_slippage_bps_buy_positive() {
        // Bought at 0.66 when expected 0.65 (1.538% worse)
        let slippage = calculate_slippage_bps(dec!(0.65), dec!(0.66), Side::Buy);
        // (0.66 - 0.65) / 0.65 * 10000 ≈ 153.85
        assert!(slippage > dec!(153));
        assert!(slippage < dec!(154));
    }

    #[test]
    fn test_calculate_slippage_bps_sell_positive() {
        // Sold at 0.64 when expected 0.65 (1.538% worse)
        let slippage = calculate_slippage_bps(dec!(0.65), dec!(0.64), Side::Sell);
        // (0.65 - 0.64) / 0.65 * 10000 ≈ 153.85
        assert!(slippage > dec!(153));
        assert!(slippage < dec!(154));
    }

    #[test]
    fn test_calculate_slippage_bps_zero_price() {
        let slippage = calculate_slippage_bps(dec!(0), dec!(0.65), Side::Buy);
        assert_eq!(slippage, dec!(0));
    }

    #[test]
    fn test_is_slippage_acceptable() {
        // 100 bps slippage acceptable
        assert!(is_slippage_acceptable(dec!(0.65), dec!(0.65), Side::Buy, 100));
        assert!(is_slippage_acceptable(
            dec!(0.65),
            dec!(0.6565),
            Side::Buy,
            100
        ));
        // Over 100 bps not acceptable
        assert!(!is_slippage_acceptable(
            dec!(0.65),
            dec!(0.66),
            Side::Buy,
            100
        ));
    }

    // ==================== Limit Price Tests ====================

    #[test]
    fn test_calculate_limit_price_buy() {
        let limit = calculate_limit_price(dec!(0.65), Side::Buy, 100); // 1%
        // 0.65 * 1.01 = 0.6565
        assert_eq!(limit, dec!(0.6565));
    }

    #[test]
    fn test_calculate_limit_price_sell() {
        let limit = calculate_limit_price(dec!(0.65), Side::Sell, 100); // 1%
        // 0.65 * 0.99 = 0.6435
        assert_eq!(limit, dec!(0.6435));
    }

    #[test]
    fn test_calculate_limit_price_zero_slippage() {
        let limit = calculate_limit_price(dec!(0.65), Side::Buy, 0);
        assert_eq!(limit, dec!(0.65));
    }

    // ==================== VWAP Tests ====================

    #[test]
    fn test_calculate_vwap_single_level() {
        let book = BookSnapshot {
            token_id: "test".to_string(),
            bids: vec![BookLevel::new(dec!(0.60), dec!(100))],
            asks: vec![BookLevel::new(dec!(0.65), dec!(100))],
            timestamp_ms: 0,
        };

        let vwap = calculate_vwap(&book, Side::Buy, dec!(50));
        assert_eq!(vwap, Some(dec!(0.65)));
    }

    #[test]
    fn test_calculate_vwap_multiple_levels() {
        let book = BookSnapshot {
            token_id: "test".to_string(),
            bids: vec![],
            asks: vec![
                BookLevel::new(dec!(0.65), dec!(50)),
                BookLevel::new(dec!(0.66), dec!(50)),
            ],
            timestamp_ms: 0,
        };

        let vwap = calculate_vwap(&book, Side::Buy, dec!(100));
        // (50 * 0.65 + 50 * 0.66) / 100 = 0.655
        assert_eq!(vwap, Some(dec!(0.655)));
    }

    #[test]
    fn test_calculate_vwap_insufficient_liquidity() {
        let book = BookSnapshot {
            token_id: "test".to_string(),
            bids: vec![],
            asks: vec![BookLevel::new(dec!(0.65), dec!(50))],
            timestamp_ms: 0,
        };

        let vwap = calculate_vwap(&book, Side::Buy, dec!(100));
        assert_eq!(vwap, None);
    }

    #[test]
    fn test_calculate_vwap_empty_book() {
        let book = BookSnapshot::default();
        let vwap = calculate_vwap(&book, Side::Buy, dec!(100));
        assert_eq!(vwap, None);
    }

    // ==================== Liquidity Tests ====================

    #[test]
    fn test_calculate_liquidity_within_slippage() {
        let book = BookSnapshot {
            token_id: "test".to_string(),
            bids: vec![],
            asks: vec![
                BookLevel::new(dec!(0.65), dec!(100)),
                BookLevel::new(dec!(0.66), dec!(50)), // ~1.5% from best
                BookLevel::new(dec!(0.70), dec!(50)), // ~7.7% from best
            ],
            timestamp_ms: 0,
        };

        // 200 bps = 2% slippage
        let liquidity = calculate_liquidity_within_slippage(&book, Side::Buy, 200);
        // Should include first two levels (0.65 and 0.66)
        assert_eq!(liquidity, Some(dec!(150)));
    }

    #[test]
    fn test_calculate_liquidity_empty_book() {
        let book = BookSnapshot::default();
        let liquidity = calculate_liquidity_within_slippage(&book, Side::Buy, 200);
        assert_eq!(liquidity, None);
    }

    // ==================== Rounding Tests ====================

    #[test]
    fn test_round_to_tick_buy() {
        let price = round_to_tick(dec!(0.653), dec!(0.01), Side::Buy);
        assert_eq!(price, dec!(0.66)); // Rounded up
    }

    #[test]
    fn test_round_to_tick_sell() {
        let price = round_to_tick(dec!(0.653), dec!(0.01), Side::Sell);
        assert_eq!(price, dec!(0.65)); // Rounded down
    }

    #[test]
    fn test_round_to_tick_zero() {
        let price = round_to_tick(dec!(0.653), dec!(0), Side::Buy);
        assert_eq!(price, dec!(0.653)); // No rounding
    }

    #[test]
    fn test_round_to_lot() {
        let size = round_to_lot(dec!(105.7), dec!(10));
        assert_eq!(size, dec!(100)); // Rounded down to nearest 10
    }

    #[test]
    fn test_round_to_lot_zero() {
        let size = round_to_lot(dec!(105.7), dec!(0));
        assert_eq!(size, dec!(105.7));
    }

    // ==================== Notional Tests ====================

    #[test]
    fn test_calculate_notional() {
        let notional = calculate_notional(dec!(0.65), dec!(100));
        assert_eq!(notional, dec!(65));
    }

    // ==================== Probability Tests ====================

    #[test]
    fn test_price_to_probability() {
        assert_eq!(price_to_probability(dec!(0.65)), dec!(65));
        assert_eq!(price_to_probability(dec!(0)), dec!(0));
        assert_eq!(price_to_probability(dec!(1)), dec!(100));
    }

    #[test]
    fn test_probability_to_price() {
        assert_eq!(probability_to_price(dec!(65)), dec!(0.65));
        assert_eq!(probability_to_price(dec!(0)), dec!(0));
        assert_eq!(probability_to_price(dec!(100)), dec!(1));
    }

    #[test]
    fn test_probability_roundtrip() {
        let price = dec!(0.65);
        let prob = price_to_probability(price);
        let back = probability_to_price(prob);
        assert_eq!(price, back);
    }

    // ==================== Depth Tests ====================

    #[test]
    fn test_has_sufficient_depth() {
        let book = BookSnapshot {
            token_id: "test".to_string(),
            bids: vec![BookLevel::new(dec!(0.60), dec!(100))],
            asks: vec![BookLevel::new(dec!(0.65), dec!(150))],
            timestamp_ms: 0,
        };

        assert!(has_sufficient_depth(&book, dec!(50), dec!(50)));
        assert!(has_sufficient_depth(&book, dec!(100), dec!(150)));
        assert!(!has_sufficient_depth(&book, dec!(200), dec!(50)));
        assert!(!has_sufficient_depth(&book, dec!(50), dec!(200)));
    }

    // ==================== Fill Price Tests ====================

    #[test]
    fn test_find_fill_price_single_level() {
        let levels = vec![BookLevel::new(dec!(0.65), dec!(100))];
        let price = find_fill_price(&levels, dec!(50));
        assert_eq!(price, Some(dec!(0.65)));
    }

    #[test]
    fn test_find_fill_price_multiple_levels() {
        let levels = vec![
            BookLevel::new(dec!(0.65), dec!(50)),
            BookLevel::new(dec!(0.66), dec!(50)),
            BookLevel::new(dec!(0.67), dec!(50)),
        ];

        assert_eq!(find_fill_price(&levels, dec!(30)), Some(dec!(0.65)));
        assert_eq!(find_fill_price(&levels, dec!(50)), Some(dec!(0.65)));
        assert_eq!(find_fill_price(&levels, dec!(75)), Some(dec!(0.66)));
        assert_eq!(find_fill_price(&levels, dec!(100)), Some(dec!(0.66)));
        assert_eq!(find_fill_price(&levels, dec!(150)), Some(dec!(0.67)));
    }

    #[test]
    fn test_find_fill_price_insufficient_liquidity() {
        let levels = vec![BookLevel::new(dec!(0.65), dec!(50))];
        let price = find_fill_price(&levels, dec!(100));
        assert_eq!(price, None);
    }

    #[test]
    fn test_find_fill_price_empty_levels() {
        let levels: Vec<BookLevel> = vec![];
        let price = find_fill_price(&levels, dec!(50));
        assert_eq!(price, None);
    }
}
