//! Fill poller — detects order fills via Polymarket Data API `/trades`.
//!
//! Why this exists: `clob_ws` only subscribes to the public `/ws/market`
//! channel, not the authenticated `/ws/user` channel, so fill events never
//! land on the `execution.fill_event.v1` Redis stream. Without fill events,
//! `fill_processor` can't update `orders.status` / `fills` table, and
//! `partial_fill_retry` (which reads `total_filled = SUM(fills.filled_size)`)
//! believes every FAK order expired unfilled — which previously caused up
//! to `MAX_RETRIES_PER_WINDOW` double-fills per leader trade.
//!
//! Approach: periodically poll `data-api.polymarket.com/trades?user=<addr>`
//! for each session key that has open orders, dedupe on
//! `(transaction_hash, asset)`, and match each new trade to the oldest
//! open order (by token+side) that still has unfilled capacity. This
//! reuses the same Data API that `chain_watcher` already polls for
//! leaders, so it shares infra constraints (max offset 3000, ~2-min window).
//!
//! A proper `/ws/user` integration would be lower-latency (~ms vs ~5s) but
//! requires per-session-key WS connections + auth handshake. Keep this poller
//! as the authoritative fallback even after WS is added, for reconciler-style
//! drift protection.

use redis::aio::MultiplexedConnection;
use redis::AsyncCommands;
use rust_decimal::Decimal;
use serde::Deserialize;
use sqlx::{PgPool, Row};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

use clob::{FillEventV1, Side};
use crate::redis_ops::FILL_EVENT_STREAM;

/// Polymarket Data API base URL.
const DATA_API_URL: &str = "https://data-api.polymarket.com";

/// Poll interval (seconds). Short enough to keep `orders.status` fresh so
/// `partial_fill_retry` doesn't treat matured fills as "unfilled", but long
/// enough to avoid hammering the public Data API.
const POLL_INTERVAL_SECS: u64 = 5;

/// How many trades to fetch per session key per poll. Data API returns newest
/// first; 50 covers the poll window comfortably for any realistic bot.
const TRADES_PER_POLL: u32 = 50;

/// How long we remember seen `(tx_hash, asset)` dedupe keys in Redis. 1 hour
/// is safely longer than the Data API's ~2-min visibility window.
const DEDUPE_TTL_SECS: usize = 3600;

/// Redis set name for dedupe (per session key).
fn dedupe_key(session_key_addr: &str) -> String {
    format!("fill_poller:seen:{}", session_key_addr.to_lowercase())
}

#[derive(Debug, Deserialize)]
struct ApiTrade {
    #[serde(rename = "proxyWallet")]
    proxy_wallet: String,
    side: String,
    asset: String,
    size: f64,
    price: f64,
    timestamp: i64,
    #[serde(rename = "transactionHash")]
    transaction_hash: String,
}

/// One row of an open order we might attribute a fill to.
struct OpenOrder {
    client_order_id: Uuid,
    exchange_order_id: Option<String>,
    token_id: String,
    side: String,
    order_size: Decimal,
    filled_so_far: Decimal,
    signer_address: String,
}

/// Run the fill poller loop. Spawned alongside the order / fill consumers.
pub async fn run(
    db: Arc<PgPool>,
    redis: MultiplexedConnection,
    mut shutdown_rx: tokio::sync::broadcast::Receiver<()>,
) -> anyhow::Result<()> {
    tracing::info!(
        interval_secs = POLL_INTERVAL_SECS,
        "Starting fill poller loop (Data API /trades)"
    );

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;

    loop {
        tokio::select! {
            _ = shutdown_rx.recv() => {
                tracing::info!("Fill poller received shutdown signal");
                break;
            }
            _ = tokio::time::sleep(Duration::from_secs(POLL_INTERVAL_SECS)) => {
                if let Err(e) = poll_once(&db, &mut redis.clone(), &http).await {
                    tracing::warn!(error = %e, "Fill poller cycle failed; will retry next tick");
                }
            }
        }
    }

    Ok(())
}

/// One poll cycle: for each distinct session key with open orders, pull recent
/// trades from the Data API and attribute each new one to an open order.
async fn poll_once(
    db: &PgPool,
    redis: &mut MultiplexedConnection,
    http: &reqwest::Client,
) -> anyhow::Result<()> {
    let session_keys = find_active_session_keys(db).await?;
    if session_keys.is_empty() {
        return Ok(());
    }

    tracing::info!(count = session_keys.len(), "Polling session keys for fills");

    for addr in &session_keys {
        if let Err(e) = poll_session_key(db, redis, http, addr).await {
            // Per-address failures shouldn't break the whole cycle.
            tracing::warn!(
                session_key = %addr,
                error = %e,
                "Fill poll failed for session key; continuing"
            );
        }
    }

    Ok(())
}

/// Session-key addresses that own at least one recent order we might still
/// need to reconcile. We include recently-EXPIRED orders because FAK 1500ms
/// + partial-fill-retry cycle marks orders EXPIRED within ~6s of acceptance
/// even when they actually filled on-chain (fills table gets updated out-of-
/// band by this poller, and by the time the poll runs the status may already
/// have been flipped to EXPIRED). The Redis dedupe set prevents attributing
/// the same trade twice even if we re-poll.
async fn find_active_session_keys(db: &PgPool) -> anyhow::Result<Vec<String>> {
    let rows = sqlx::query(
        r#"
        SELECT DISTINCT sk.public_key
        FROM orders o
        JOIN copy_relationships cr ON cr.id = o.relationship_id
        JOIN session_keys sk ON sk.id = cr.session_key_id
        WHERE (
            o.status IN ('ACCEPTED', 'PARTIALLY_FILLED', 'SUBMITTED', 'SIGNED')
            OR (o.status = 'EXPIRED' AND o.updated_at > NOW() - interval '5 minutes')
        )
        AND o.created_at > NOW() - interval '10 minutes'
        "#,
    )
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| r.get::<String, _>("public_key"))
        .collect())
}

async fn poll_session_key(
    db: &PgPool,
    redis: &mut MultiplexedConnection,
    http: &reqwest::Client,
    session_key_addr: &str,
) -> anyhow::Result<()> {
    let url = format!(
        "{}/trades?user={}&limit={}",
        DATA_API_URL, session_key_addr, TRADES_PER_POLL
    );
    let trades: Vec<ApiTrade> = http.get(&url).send().await?.json().await?;

    if trades.is_empty() {
        return Ok(());
    }

    let seen = load_seen_set(redis, session_key_addr).await;

    for t in trades {
        let dedupe_id = format!("{}:{}", t.transaction_hash.to_lowercase(), t.asset);
        if seen.contains(&dedupe_id) {
            continue;
        }

        match attribute_fill(db, redis, session_key_addr, &t).await {
            Ok(attributed) => {
                if attributed {
                    // Only record as "seen" after we successfully publish the
                    // fill event. If publishing fails we'll retry on next tick.
                    let _ = mark_seen(redis, session_key_addr, &dedupe_id).await;
                }
            }
            Err(e) => {
                tracing::warn!(
                    session_key = %session_key_addr,
                    tx_hash = %t.transaction_hash,
                    asset = %t.asset,
                    error = %e,
                    "Failed to attribute trade to an order; will retry next tick"
                );
            }
        }
    }

    Ok(())
}

async fn load_seen_set(
    redis: &mut MultiplexedConnection,
    session_key_addr: &str,
) -> HashSet<String> {
    let key = dedupe_key(session_key_addr);
    match redis.smembers::<_, Vec<String>>(&key).await {
        Ok(v) => v.into_iter().collect(),
        Err(e) => {
            tracing::warn!(
                error = %e,
                "Failed to read fill-poller dedupe set from Redis; may re-attribute"
            );
            HashSet::new()
        }
    }
}

async fn mark_seen(
    redis: &mut MultiplexedConnection,
    session_key_addr: &str,
    dedupe_id: &str,
) -> redis::RedisResult<()> {
    let key = dedupe_key(session_key_addr);
    let _: () = redis.sadd(&key, dedupe_id).await?;
    // Refresh expiry each write so the set doesn't grow unbounded for
    // long-running session keys.
    let _: () = redis.expire(&key, DEDUPE_TTL_SECS as i64).await?;
    Ok(())
}

/// Find an open order that plausibly matches this trade and, if one exists,
/// insert a fill row, publish a FillEventV1 to Redis, and update order status.
/// Returns Ok(true) if a fill event was published.
async fn attribute_fill(
    db: &PgPool,
    redis: &mut MultiplexedConnection,
    session_key_addr: &str,
    t: &ApiTrade,
) -> anyhow::Result<bool> {
    let side_enum = match t.side.to_uppercase().as_str() {
        "BUY" => Side::Buy,
        "SELL" => Side::Sell,
        other => {
            tracing::warn!(side = other, "Unknown trade side; skipping");
            return Ok(false);
        }
    };
    let side_str = match side_enum {
        Side::Buy => "BUY",
        Side::Sell => "SELL",
    };

    // Find open orders (oldest first) for this session key, token, and side.
    // We attribute newest-trade → oldest-order in FIFO, which matches how
    // CLOB executes in-book orders.
    let orders = fetch_open_orders(db, session_key_addr, &t.asset, side_str).await?;
    if orders.is_empty() {
        tracing::info!(
            session_key = %session_key_addr,
            token_short = %&t.asset[t.asset.len().saturating_sub(8)..],
            side = %side_str,
            tx = %&t.transaction_hash[..18.min(t.transaction_hash.len())],
            "Trade without a matching open order; may be manual or already settled"
        );
        return Ok(false);
    }

    // Convert trade size into Decimal. Data API returns floats which are safe
    // for Polymarket's precision (6 decimals).
    let trade_size = Decimal::try_from(t.size).unwrap_or(Decimal::ZERO);
    let trade_price = Decimal::try_from(t.price).unwrap_or(Decimal::ZERO);
    if trade_size <= Decimal::ZERO {
        return Ok(false);
    }

    // FIFO across open orders. Large trades could straddle multiple orders,
    // but that's unusual; usually a single trade maps to a single order.
    let mut remaining = trade_size;
    let mut attributed_any = false;

    for order in orders {
        if remaining <= Decimal::ZERO {
            break;
        }
        let order_remaining = order.order_size - order.filled_so_far;
        if order_remaining <= Decimal::ZERO {
            continue;
        }
        let fill_size = order_remaining.min(remaining);

        // Insert a fill row + publish FillEventV1. fill_processor updates
        // status and positions downstream.
        let exchange_order_id = order
            .exchange_order_id
            .clone()
            .unwrap_or_else(|| t.transaction_hash.clone());

        let fill = FillEventV1 {
            schema: FillEventV1::SCHEMA.to_string(),
            exchange_order_id: exchange_order_id.clone(),
            client_order_id: order.client_order_id,
            token_id: t.asset.clone(),
            side: side_enum,
            filled_size: fill_size,
            avg_price: trade_price,
            fee_paid: Decimal::ZERO,
            // Data API timestamp is seconds; FillEventV1 uses milliseconds.
            fill_time_ms: t.timestamp.saturating_mul(1000),
        };

        publish_fill(redis, &fill).await?;

        tracing::info!(
            session_key = %session_key_addr,
            client_order_id = %order.client_order_id,
            exchange_order_id = %exchange_order_id,
            token_id = %t.asset,
            side = %side_str,
            size = %fill_size,
            price = %trade_price,
            tx_hash = %t.transaction_hash,
            "Attributed Data-API trade to open order; published FillEventV1"
        );

        remaining -= fill_size;
        attributed_any = true;
    }

    Ok(attributed_any)
}

async fn fetch_open_orders(
    db: &PgPool,
    session_key_addr: &str,
    token_id: &str,
    side: &str,
) -> anyhow::Result<Vec<OpenOrder>> {
    // Oldest-first; include fills summed per order so we know remaining capacity.
    // Include EXPIRED (recent) because partial_fill_retry may have flipped the
    // order to EXPIRED after FAK timeout even though it actually filled on-chain
    // — see find_active_session_keys() for the full reasoning.
    let rows = sqlx::query(
        r#"
        SELECT
            o.client_order_id,
            o.exchange_order_id,
            o.token_id,
            o.side::text AS side,
            o.size AS order_size,
            sk.public_key AS signer_address,
            COALESCE((
                SELECT SUM(f.filled_size) FROM fills f WHERE f.client_order_id = o.client_order_id
            ), 0) AS filled_so_far
        FROM orders o
        JOIN copy_relationships cr ON cr.id = o.relationship_id
        JOIN session_keys sk ON sk.id = cr.session_key_id
        WHERE LOWER(sk.public_key) = LOWER($1)
          AND o.token_id = $2
          AND o.side::text = $3
          AND (
            o.status IN ('ACCEPTED', 'PARTIALLY_FILLED', 'SUBMITTED', 'SIGNED')
            OR (o.status = 'EXPIRED' AND o.updated_at > NOW() - interval '5 minutes')
          )
          AND o.created_at > NOW() - interval '10 minutes'
        ORDER BY o.created_at ASC
        "#,
    )
    .bind(session_key_addr)
    .bind(token_id)
    .bind(side)
    .fetch_all(db)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(OpenOrder {
            client_order_id: r.get("client_order_id"),
            exchange_order_id: r.get("exchange_order_id"),
            token_id: r.get("token_id"),
            side: r.get("side"),
            order_size: r.get("order_size"),
            filled_so_far: r.get("filled_so_far"),
            signer_address: r.get("signer_address"),
        });
    }
    // Silence unused-field warning on side / token_id / signer_address — they
    // are carried for future logging/debug without changing the caller shape.
    let _ = out.iter().map(|o| (&o.side, &o.token_id, &o.signer_address)).count();

    Ok(out)
}

async fn publish_fill(
    redis: &mut MultiplexedConnection,
    fill: &FillEventV1,
) -> anyhow::Result<()> {
    let payload = serde_json::to_string(fill)?;
    let _: String = redis::cmd("XADD")
        .arg(FILL_EVENT_STREAM)
        .arg("*")
        .arg("payload")
        .arg(&payload)
        .query_async(redis)
        .await?;
    Ok(())
}
