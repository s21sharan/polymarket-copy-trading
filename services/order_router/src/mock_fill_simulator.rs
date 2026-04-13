//! Mock fill simulator for mock trading accounts.
//!
//! Instead of signing and submitting orders to the Polymarket CLOB,
//! this module generates realistic streaming partial fills on the
//! `execution.fill_event.v1` Redis stream. The existing fill_processor
//! handles them identically to real fills.

use chrono::Utc;
use rand::Rng;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

use crate::error::{OrderRouterError, Result};
use crate::types::FillEventV1;
use clob::Side;

/// Simulation config loaded from `mock_simulation_config` table.
#[derive(Debug, Clone)]
pub struct SimulationConfig {
    pub base_slippage_bps: i32,
    pub impact_per_1000_usdc_bps: i32,
    pub liquidity_depth_usdc: Decimal,
    pub min_fill_delay_ms: i32,
    pub max_fill_delay_ms: i32,
    pub min_chunks: i32,
    pub max_chunks: i32,
    pub fee_rate_bps: i32,
}

impl Default for SimulationConfig {
    fn default() -> Self {
        Self {
            base_slippage_bps: 10,
            impact_per_1000_usdc_bps: 5,
            liquidity_depth_usdc: Decimal::new(10000, 0),
            min_fill_delay_ms: 200,
            max_fill_delay_ms: 2000,
            min_chunks: 1,
            max_chunks: 5,
            fee_rate_bps: 0,
        }
    }
}

/// Load simulation config from database.
pub async fn load_simulation_config(pool: &PgPool) -> Result<SimulationConfig> {
    let row = sqlx::query(
        r#"
        SELECT
            base_slippage_bps,
            impact_per_1000_usdc_bps,
            liquidity_depth_usdc::text as liquidity_depth_usdc,
            min_fill_delay_ms,
            max_fill_delay_ms,
            min_chunks,
            max_chunks,
            fee_rate_bps
        FROM mock_simulation_config
        WHERE id = 1
        "#,
    )
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        tracing::warn!("No mock_simulation_config row found, using defaults");
        return Ok(SimulationConfig::default());
    };

    use sqlx::Row;
    use std::str::FromStr;

    Ok(SimulationConfig {
        base_slippage_bps: row.get("base_slippage_bps"),
        impact_per_1000_usdc_bps: row.get("impact_per_1000_usdc_bps"),
        liquidity_depth_usdc: Decimal::from_str(
            &row.get::<String, _>("liquidity_depth_usdc"),
        )
        .unwrap_or(Decimal::new(10000, 0)),
        min_fill_delay_ms: row.get("min_fill_delay_ms"),
        max_fill_delay_ms: row.get("max_fill_delay_ms"),
        min_chunks: row.get("min_chunks"),
        max_chunks: row.get("max_chunks"),
        fee_rate_bps: row.get("fee_rate_bps"),
    })
}

/// Split a total size into N random-sized chunks that sum **exactly** to the total.
///
/// Uses integer random weights to avoid f64 precision loss. The last chunk
/// absorbs the exact remainder so chunks always sum to `total` with no
/// rounding drift.
fn split_into_chunks(total: Decimal, n: usize) -> Vec<Decimal> {
    if n <= 1 {
        return vec![total];
    }

    let mut rng = rand::thread_rng();

    // Generate random integer weights — no floats involved.
    let weights: Vec<u32> = (0..n).map(|_| rng.gen_range(1..=1000u32)).collect();
    let weight_sum = Decimal::from(weights.iter().sum::<u32>());

    let min_chunk = Decimal::new(1, 3); // 0.001
    let mut chunks = Vec::with_capacity(n);
    let mut remaining = total;

    for (i, &w) in weights.iter().enumerate() {
        if i == n - 1 {
            // Last chunk gets the exact remainder — guarantees perfect sum.
            chunks.push(remaining);
        } else {
            let proportional = (total * Decimal::from(w) / weight_sum).round_dp(6);
            // Ensure minimum chunk size and leave enough for remaining chunks.
            let max_allowed = remaining - min_chunk * Decimal::from((n - i - 1) as u32);
            let chunk = proportional.max(min_chunk).min(max_allowed);
            chunks.push(chunk);
            remaining -= chunk;
        }
    }

    chunks
}

/// Compute fill price with slippage and market impact.
fn compute_fill_price(
    limit_price: Decimal,
    side: Side,
    cumulative_value: Decimal,
    config: &SimulationConfig,
) -> Decimal {
    let bps_10000 = Decimal::new(10000, 0);

    // Base slippage
    let base_slippage = Decimal::new(config.base_slippage_bps as i64, 0) / bps_10000;

    // Market impact: grows with cumulative order value
    let impact = if config.liquidity_depth_usdc > Decimal::ZERO {
        let ratio = cumulative_value / config.liquidity_depth_usdc;
        ratio * Decimal::new(config.impact_per_1000_usdc_bps as i64, 0) / bps_10000
    } else {
        Decimal::ZERO
    };

    let total_slippage = base_slippage + impact;

    // Add random jitter (up to 20% of the total slippage)
    let jitter_val: f64 = {
        let mut rng = rand::thread_rng();
        rng.gen_range(0.8..1.2)
    };
    let jitter_factor = Decimal::from_f64_retain(jitter_val).unwrap_or(Decimal::ONE);
    let adjusted_slippage = total_slippage * jitter_factor;

    match side {
        // BUY: you pay more (price goes up), but capped at limit
        Side::Buy => {
            let fill_price = limit_price * (Decimal::ONE + adjusted_slippage);
            fill_price.min(limit_price) // For BUY FAK, we fill at or below limit
        }
        // SELL: you receive less (price goes down), but floored at limit
        Side::Sell => {
            let fill_price = limit_price * (Decimal::ONE - adjusted_slippage);
            fill_price.max(limit_price) // For SELL FAK, we fill at or above limit
        }
    }
}

/// Spawn a background task that generates streaming partial fills for a mock order.
///
/// The fills are published to the `execution.fill_event.v1` Redis stream
/// so the existing fill_processor picks them up naturally.
pub fn spawn_mock_fills(
    pool: Arc<PgPool>,
    redis_url: String,
    exchange_order_id: String,
    client_order_id: Uuid,
    token_id: String,
    side: Side,
    total_size: Decimal,
    limit_price: Decimal,
    config: SimulationConfig,
) {
    tokio::spawn(async move {
        if let Err(e) = generate_streaming_fills(
            &pool,
            &redis_url,
            &exchange_order_id,
            client_order_id,
            &token_id,
            side,
            total_size,
            limit_price,
            &config,
        )
        .await
        {
            tracing::error!(
                client_order_id = %client_order_id,
                error = %e,
                "Mock fill simulation failed"
            );
        }
    });
}

/// Core fill simulation logic.
async fn generate_streaming_fills(
    _pool: &PgPool,
    redis_url: &str,
    exchange_order_id: &str,
    client_order_id: Uuid,
    token_id: &str,
    side: Side,
    total_size: Decimal,
    limit_price: Decimal,
    config: &SimulationConfig,
) -> Result<()> {
    // Pre-compute randomised values before any .await so ThreadRng is not held across awaits.
    let (n_chunks, chunks, delay_schedule) = {
        let mut rng = rand::thread_rng();

        // Determine chunk count, scaled by order size
        let order_value = total_size * limit_price;
        let base_chunks = rng.gen_range(config.min_chunks..=config.max_chunks) as usize;
        // Larger orders get proportionally more chunks
        let size_factor = (order_value.to_f64().unwrap_or(1.0) / 1000.0).max(1.0);
        let n_chunks = (base_chunks as f64 * size_factor.sqrt()).ceil() as usize;
        let n_chunks = n_chunks.clamp(config.min_chunks as usize, config.max_chunks as usize * 3);

        let chunks = split_into_chunks(total_size, n_chunks);

        // Pre-generate all delay values
        let delay_schedule: Vec<i32> = (0..chunks.len())
            .map(|_| rng.gen_range(config.min_fill_delay_ms..=config.max_fill_delay_ms))
            .collect();

        (n_chunks, chunks, delay_schedule)
    }; // rng is dropped here

    tracing::info!(
        client_order_id = %client_order_id,
        total_size = %total_size,
        n_chunks = n_chunks,
        "Starting mock fill simulation"
    );

    // Connect to Redis for publishing
    let redis_client = redis::Client::open(redis_url)
        .map_err(|e| OrderRouterError::Redis(e))?;
    let mut redis_conn = redis_client
        .get_multiplexed_async_connection()
        .await
        .map_err(|e| OrderRouterError::Redis(e))?;

    let bps_10000 = Decimal::new(10000, 0);
    let mut cumulative_size = Decimal::ZERO;

    for (i, chunk_size) in chunks.iter().enumerate() {
        // Sleep for a random delay (pre-computed above)
        let delay_ms = delay_schedule[i];
        tokio::time::sleep(tokio::time::Duration::from_millis(delay_ms as u64)).await;

        // Cumulative value for market impact calculation
        cumulative_size += *chunk_size;
        let cumulative_value = cumulative_size * limit_price;

        // Compute fill price with slippage and impact
        let fill_price = compute_fill_price(limit_price, side, cumulative_value, config);

        // Compute fee
        let fee = *chunk_size * fill_price * Decimal::new(config.fee_rate_bps as i64, 0) / bps_10000;

        // Build FillEventV1
        let fill = FillEventV1 {
            schema: "FillEventV1".to_string(),
            exchange_order_id: exchange_order_id.to_string(),
            client_order_id,
            token_id: token_id.to_string(),
            side,
            filled_size: *chunk_size,
            avg_price: fill_price,
            fee_paid: fee,
            fill_time_ms: Utc::now().timestamp_millis(),
        };

        // Publish to Redis stream
        let payload = serde_json::to_string(&fill)
            .map_err(|e| OrderRouterError::InvalidOrder(e.to_string()))?;

        let stream_id: String = redis::cmd("XADD")
            .arg("execution.fill_event.v1")
            .arg("*")
            .arg("payload")
            .arg(&payload)
            .query_async(&mut redis_conn)
            .await
            .map_err(|e| OrderRouterError::Redis(e))?;

        tracing::info!(
            client_order_id = %client_order_id,
            chunk = i + 1,
            total_chunks = chunks.len(),
            chunk_size = %chunk_size,
            fill_price = %fill_price,
            fee = %fee,
            delay_ms = delay_ms,
            stream_id = %stream_id,
            "Published mock fill chunk"
        );
    }

    tracing::info!(
        client_order_id = %client_order_id,
        total_filled = %cumulative_size,
        "Mock fill simulation completed"
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_split_into_chunks_single() {
        let chunks = split_into_chunks(dec!(100), 1);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0], dec!(100));
    }

    #[test]
    fn test_split_into_chunks_multiple_exact_sum() {
        let total = dec!(100);
        let chunks = split_into_chunks(total, 5);
        assert_eq!(chunks.len(), 5);
        let sum: Decimal = chunks.iter().sum();
        assert_eq!(sum, total, "Chunks must sum exactly to total, got {}", sum);
    }

    #[test]
    fn test_split_into_chunks_small_amount_exact() {
        let total = dec!(0.05);
        let chunks = split_into_chunks(total, 3);
        assert_eq!(chunks.len(), 3);
        let sum: Decimal = chunks.iter().sum();
        assert_eq!(sum, total, "Small amount: chunks must sum exactly to total, got {}", sum);
        for c in &chunks {
            assert!(*c > Decimal::ZERO, "All chunks must be positive, got {}", c);
        }
    }

    #[test]
    fn test_split_into_chunks_all_positive() {
        for _ in 0..50 {
            let total = dec!(10);
            let chunks = split_into_chunks(total, 5);
            let sum: Decimal = chunks.iter().sum();
            assert_eq!(sum, total);
            for c in &chunks {
                assert!(*c > Decimal::ZERO, "Chunk must be positive, got {}", c);
            }
        }
    }

    #[test]
    fn test_split_into_chunks_two() {
        let total = dec!(1.5);
        let chunks = split_into_chunks(total, 2);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0] + chunks[1], total);
    }

    #[test]
    fn test_compute_fill_price_buy() {
        let config = SimulationConfig::default();
        let price = compute_fill_price(dec!(0.65), Side::Buy, dec!(100), &config);
        assert!(price <= dec!(0.65));
        assert!(price > Decimal::ZERO);
    }

    #[test]
    fn test_compute_fill_price_sell() {
        let config = SimulationConfig::default();
        let price = compute_fill_price(dec!(0.65), Side::Sell, dec!(100), &config);
        assert!(price >= dec!(0.65));
    }

    #[test]
    fn test_simulation_config_default() {
        let config = SimulationConfig::default();
        assert_eq!(config.base_slippage_bps, 10);
        assert_eq!(config.min_fill_delay_ms, 200);
        assert_eq!(config.max_fill_delay_ms, 2000);
        assert_eq!(config.min_chunks, 1);
        assert_eq!(config.max_chunks, 5);
    }
}
