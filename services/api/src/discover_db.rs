//! Database operations for the whale trade archive.
//!
//! The API captures whale trades from the Polymarket Data API `/trades`
//! endpoint whenever a client queries `/discover/recent-trades`. Captured
//! rows are stored with the filter threshold that matched them, so we can
//! later reconstruct context or query history beyond the API's ~2-minute
//! rolling window.

use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use std::str::FromStr;

use crate::error::Result;
use crate::polymarket_client::GlobalTradeRecord;
use crate::types::WhaleTradeResponse;

/// A single whale trade row as stored / returned from the DB.
#[derive(Debug, Clone)]
pub struct SavedWhaleTrade {
    pub tx_hash: Option<String>,
    pub trader_address: String,
    pub trader_name: Option<String>,
    pub asset: Option<String>,
    pub condition_id: Option<String>,
    pub side: Option<String>,
    pub size: Option<Decimal>,
    pub price: Option<Decimal>,
    pub usdc_value: Decimal,
    pub outcome: Option<String>,
    pub outcome_index: Option<i32>,
    pub market_question: Option<String>,
    pub market_slug: Option<String>,
    pub market_icon: Option<String>,
    pub event_slug: Option<String>,
    pub trade_timestamp: i64,
    pub min_usdc_filter: Decimal,
    pub source: String,
}

/// Convert a `GlobalTradeRecord` (f64-based, from the API) into a
/// database-insertable row.
fn record_to_saved(
    record: &GlobalTradeRecord,
    min_usdc_filter: Decimal,
    source: &str,
) -> SavedWhaleTrade {
    SavedWhaleTrade {
        tx_hash: record.transaction_hash.clone(),
        trader_address: record.proxy_wallet.clone().unwrap_or_default(),
        trader_name: Some(record.display_name()),
        asset: record.asset.clone(),
        condition_id: record.condition_id.clone(),
        side: record.side.clone(),
        size: record.size.and_then(|v| Decimal::from_str(&v.to_string()).ok()),
        price: record.price.and_then(|v| Decimal::from_str(&v.to_string()).ok()),
        usdc_value: Decimal::from_str(&record.usdc_value().to_string())
            .unwrap_or(Decimal::ZERO),
        outcome: record.outcome.clone(),
        outcome_index: record.outcome_index,
        market_question: record.title.clone(),
        market_slug: record.slug.clone(),
        market_icon: record.icon.clone(),
        event_slug: record.event_slug.clone(),
        trade_timestamp: record.timestamp,
        min_usdc_filter,
        source: source.to_string(),
    }
}

/// Bulk-insert captured whale trades, skipping duplicates
/// (same `tx_hash + trader_address + asset`).
///
/// Returns the number of **newly inserted** rows (existing rows are ignored).
pub async fn save_whale_trades(
    pool: &PgPool,
    records: &[GlobalTradeRecord],
    min_usdc_filter: Decimal,
    source: &str,
) -> Result<u64> {
    if records.is_empty() {
        return Ok(0);
    }

    let mut inserted: u64 = 0;
    for record in records {
        // Skip records with no trader address — can't dedupe meaningfully.
        if record.proxy_wallet.as_deref().unwrap_or("").is_empty() {
            continue;
        }
        let row = record_to_saved(record, min_usdc_filter, source);
        let affected = sqlx::query(
            r#"
            INSERT INTO whale_trades (
                tx_hash, trader_address, trader_name, asset, condition_id,
                side, size, price, usdc_value, outcome, outcome_index,
                market_question, market_slug, market_icon, event_slug,
                trade_timestamp, min_usdc_filter, source
            )
            VALUES (
                $1, $2, $3, $4, $5,
                $6, $7::numeric, $8::numeric, $9::numeric, $10, $11,
                $12, $13, $14, $15,
                $16, $17::numeric, $18
            )
            ON CONFLICT (tx_hash, trader_address, asset) DO NOTHING
            "#,
        )
        .bind(&row.tx_hash)
        .bind(&row.trader_address)
        .bind(&row.trader_name)
        .bind(&row.asset)
        .bind(&row.condition_id)
        .bind(&row.side)
        .bind(row.size.map(|d| d.to_string()))
        .bind(row.price.map(|d| d.to_string()))
        .bind(row.usdc_value.to_string())
        .bind(&row.outcome)
        .bind(row.outcome_index)
        .bind(&row.market_question)
        .bind(&row.market_slug)
        .bind(&row.market_icon)
        .bind(&row.event_slug)
        .bind(row.trade_timestamp)
        .bind(row.min_usdc_filter.to_string())
        .bind(&row.source)
        .execute(pool)
        .await?
        .rows_affected();

        inserted += affected;
    }

    Ok(inserted)
}

/// Query parameters for reading the saved whale trade archive.
#[derive(Debug, Clone, Default)]
pub struct SavedTradesQuery {
    /// Only return trades with `usdc_value >= this`.
    pub min_usdc: Option<Decimal>,
    /// Only return trades newer than this Unix timestamp (seconds).
    pub since_timestamp: Option<i64>,
    /// Filter by trader address (exact match, lowercase).
    pub trader_address: Option<String>,
    /// Max rows to return (default 100, cap 1000).
    pub limit: Option<i64>,
}

/// Read saved whale trades from the archive, newest first.
pub async fn get_saved_whale_trades(
    pool: &PgPool,
    query: &SavedTradesQuery,
) -> Result<Vec<WhaleTradeResponse>> {
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    let min_usdc = query.min_usdc.unwrap_or(Decimal::ZERO);
    let since_ts = query.since_timestamp.unwrap_or(0);

    let rows = sqlx::query(
        r#"
        SELECT
            tx_hash,
            trader_address,
            trader_name,
            side,
            outcome,
            size::text            AS size,
            price::text           AS price,
            usdc_value::text      AS usdc_value,
            market_question,
            market_slug,
            market_icon,
            trade_timestamp
        FROM whale_trades
        WHERE usdc_value >= $1::numeric
          AND trade_timestamp >= $2
          AND ($3::text IS NULL OR lower(trader_address) = lower($3))
        ORDER BY trade_timestamp DESC
        LIMIT $4
        "#,
    )
    .bind(min_usdc.to_string())
    .bind(since_ts)
    .bind(query.trader_address.as_deref())
    .bind(limit)
    .fetch_all(pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let usdc_value_str: String = row.get("usdc_value");
        let price_str: Option<String> = row.get("price");
        let usdc_size = usdc_value_str.parse::<f64>().unwrap_or(0.0);
        let price = price_str
            .as_deref()
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(0.0);
        out.push(WhaleTradeResponse {
            trader_address: row.get::<String, _>("trader_address"),
            trader_name: row
                .get::<Option<String>, _>("trader_name")
                .unwrap_or_default(),
            market_question: row
                .get::<Option<String>, _>("market_question")
                .unwrap_or_else(|| "Unknown Market".to_string()),
            side: row
                .get::<Option<String>, _>("side")
                .unwrap_or_else(|| "UNKNOWN".to_string()),
            outcome: row
                .get::<Option<String>, _>("outcome")
                .unwrap_or_else(|| "Unknown".to_string()),
            usdc_size,
            price,
            timestamp: row.get::<i64, _>("trade_timestamp"),
            tx_hash: row.get("tx_hash"),
            market_slug: row.get("market_slug"),
            market_icon: row.get("market_icon"),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn sample_record(tx: &str, trader: &str, size: f64, price: f64) -> GlobalTradeRecord {
        GlobalTradeRecord {
            proxy_wallet: Some(trader.to_string()),
            side: Some("BUY".to_string()),
            asset: Some("tok1".to_string()),
            condition_id: Some("cond1".to_string()),
            size: Some(size),
            price: Some(price),
            timestamp: 1_700_000_000,
            title: Some("Will X happen?".to_string()),
            slug: Some("will-x".to_string()),
            icon: Some("https://i.png".to_string()),
            event_slug: Some("ev-1".to_string()),
            outcome: Some("Yes".to_string()),
            outcome_index: Some(0),
            name: Some("whale1".to_string()),
            pseudonym: Some("Pseudo".to_string()),
            transaction_hash: Some(tx.to_string()),
        }
    }

    #[test]
    fn test_record_to_saved_uses_computed_usdc() {
        let rec = sample_record("0xtx", "0xtrader", 100.0, 0.50);
        let saved = record_to_saved(&rec, dec!(1000), "test");
        assert_eq!(saved.trader_address, "0xtrader");
        assert_eq!(saved.usdc_value, dec!(50));
        assert_eq!(saved.min_usdc_filter, dec!(1000));
        assert_eq!(saved.source, "test");
        assert_eq!(saved.trader_name.as_deref(), Some("whale1"));
        assert_eq!(saved.tx_hash.as_deref(), Some("0xtx"));
    }

    #[test]
    fn test_record_to_saved_handles_missing_wallet() {
        let mut rec = sample_record("0xtx", "0xtrader", 10.0, 0.30);
        rec.proxy_wallet = None;
        let saved = record_to_saved(&rec, dec!(500), "test");
        assert_eq!(saved.trader_address, ""); // empty → save_whale_trades skips these
    }

    #[test]
    fn test_record_to_saved_handles_missing_size_or_price() {
        let mut rec = sample_record("0xtx", "0xtrader", 0.0, 0.0);
        rec.size = None;
        rec.price = None;
        let saved = record_to_saved(&rec, dec!(10), "test");
        assert!(saved.size.is_none());
        assert!(saved.price.is_none());
        assert_eq!(saved.usdc_value, dec!(0));
    }

    #[test]
    fn test_record_to_saved_preserves_all_market_metadata() {
        let rec = sample_record("0xabc", "0xt", 500.0, 0.80);
        let saved = record_to_saved(&rec, dec!(100), "data_api");
        assert_eq!(saved.market_question.as_deref(), Some("Will X happen?"));
        assert_eq!(saved.market_slug.as_deref(), Some("will-x"));
        assert_eq!(saved.market_icon.as_deref(), Some("https://i.png"));
        assert_eq!(saved.event_slug.as_deref(), Some("ev-1"));
        assert_eq!(saved.outcome.as_deref(), Some("Yes"));
        assert_eq!(saved.outcome_index, Some(0));
        assert_eq!(saved.side.as_deref(), Some("BUY"));
    }

    #[test]
    fn test_record_to_saved_captures_filter_threshold() {
        let rec = sample_record("0xh", "0xt", 10.0, 0.30);
        let s1 = record_to_saved(&rec, dec!(5000), "x");
        let s2 = record_to_saved(&rec, dec!(20000), "x");
        assert_eq!(s1.min_usdc_filter, dec!(5000));
        assert_eq!(s2.min_usdc_filter, dec!(20000));
    }

    #[test]
    fn test_saved_trades_query_defaults() {
        let q = SavedTradesQuery::default();
        assert!(q.min_usdc.is_none());
        assert!(q.since_timestamp.is_none());
        assert!(q.trader_address.is_none());
        assert!(q.limit.is_none());
    }

}
