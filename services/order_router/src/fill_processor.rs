//! Fill event processing logic for the Order Router.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::PgPool;
use std::sync::Arc;

use crate::db::{
    get_order_by_client_id, insert_fill, is_mock_wallet_by_relationship,
    update_mock_balance, update_order_on_fill, update_position,
};
use crate::error::{Result, OrderRouterError};
use crate::redis_ops::{ack_message, FillEventMessage};
use crate::types::FillEventV1;
use clob::Side;

/// Process a fill event message.
pub async fn process_fill_event(
    db: Arc<PgPool>,
    message: FillEventMessage,
) -> Result<()> {
    let fill = &message.fill;
    let client_order_id = fill.client_order_id;

    tracing::info!(
        client_order_id = %client_order_id,
        exchange_order_id = %fill.exchange_order_id,
        token_id = %fill.token_id,
        filled_size = %fill.filled_size,
        "Processing fill event"
    );

    // 1. Lookup order by client_order_id
    let order = get_order_by_client_id(&db, client_order_id).await?;
    let (order_id, _status, order_size) = order.ok_or_else(|| {
        OrderRouterError::MissingField(format!("Order {} not found", client_order_id))
    })?;

    // 2. Insert fill record
    let fill_time = DateTime::from_timestamp(
        fill.fill_time_ms / 1000,
        ((fill.fill_time_ms % 1000) * 1_000_000) as u32,
    )
    .ok_or_else(|| OrderRouterError::InvalidOrder("Invalid fill_time_ms".to_string()))?;

    insert_fill(
        &db,
        &fill.exchange_order_id,
        client_order_id,
        &fill.token_id,
        fill.side,
        fill.filled_size,
        fill.avg_price,
        fill.fee_paid,
        fill_time,
    )
    .await?;

    // 3. Update order status (FILLED or PARTIALLY_FILLED)
    let is_fully_filled = update_order_on_fill(&db, client_order_id, fill.filled_size).await?;

    // 4. Update follower position
    // Get relationship_id from order (we need to query it)
    let relationship_id: uuid::Uuid = sqlx::query_scalar(
        r#"
        SELECT relationship_id
        FROM orders
        WHERE client_order_id = $1
        "#,
    )
    .bind(client_order_id)
    .fetch_one(&*db)
    .await?;

    // Calculate position delta
    // For BUY: positive delta (add to position)
    // For SELL: negative delta (subtract from position)
    let position_delta = match fill.side {
        Side::Buy => fill.filled_size,
        Side::Sell => -fill.filled_size,
    };

    update_position(&db, relationship_id, &fill.token_id, position_delta).await?;

    // 5. If mock account and mock trading enabled, update mock USDC balance
    let mock_trading_enabled = std::env::var("MOCK_TRADING_ENABLED")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);
    if mock_trading_enabled && is_mock_wallet_by_relationship(&db, relationship_id).await.unwrap_or(false) {
        let usdc_delta = match fill.side {
            Side::Buy => -(fill.filled_size * fill.avg_price + fill.fee_paid),
            Side::Sell => fill.filled_size * fill.avg_price - fill.fee_paid,
        };
        if let Err(e) = update_mock_balance(&db, relationship_id, usdc_delta).await {
            tracing::warn!(
                client_order_id = %client_order_id,
                error = %e,
                "Failed to update mock USDC balance"
            );
        } else {
            tracing::info!(
                client_order_id = %client_order_id,
                usdc_delta = %usdc_delta,
                "Updated mock USDC balance"
            );
        }
    }

    tracing::info!(
        client_order_id = %client_order_id,
        is_fully_filled = is_fully_filled,
        "Fill event processed successfully"
    );

    Ok(())
}

