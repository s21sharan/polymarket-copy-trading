//! Order processing logic for the Order Router.

use chrono::{DateTime, Utc};
use clob::ClobClient;
use sqlx::PgPool;
use std::sync::Arc;

use crate::clob_client::submit_order;
use crate::db::{
    create_order, get_follower_wallet_address, get_relationship_session_key, update_order_status,
};
use crate::error::{Result, OrderRouterError};
use crate::redis_ops::{ack_message, publish_order_submit_result, OrderIntentMessage};
use crate::typed_data_builder::build_typed_data_for_order;
use crate::types::{OrderIntentV1, OrderSubmitResultV1, OrderStatus, SignedOrderV1};
use clob::{OrderType, Side};
use signer::SignerService;
use signing::Signer;

/// Process an order intent message.
/// Returns the OrderSubmitResultV1 to be published.
pub async fn process_order_intent<C: ClobClient>(
    db: Arc<PgPool>,
    signer: Arc<SignerService>,
    clob_client: &C,
    message: OrderIntentMessage,
) -> Result<OrderSubmitResultV1> {
    let intent = &message.intent;
    let client_order_id = intent.client_order_id;

    tracing::info!(
        client_order_id = %client_order_id,
        relationship_id = %intent.relationship_id,
        token_id = %intent.token_id,
        side = ?intent.side,
        size = %intent.size,
        "Processing order intent"
    );

    // 1. Create order in database (status=CREATED)
    let expires_at = DateTime::from_timestamp(
        intent.expires_at_ms / 1000,
        ((intent.expires_at_ms % 1000) * 1_000_000) as u32,
    )
    .ok_or_else(|| OrderRouterError::InvalidOrder("Invalid expires_at_ms".to_string()))?;

    match create_order(
        &db,
        intent.client_order_id,
        intent.relationship_id,
        intent.plan_id,
        &intent.token_id,
        &intent.market_id,
        intent.side.clone(),
        intent.size,
        intent.limit_price,
        intent.order_type.clone(),
        intent.max_slippage_bps as u32,
        expires_at,
    )
    .await
    {
        Ok(_) => {}
        Err(e) => {
            // If order already exists (duplicate client_order_id), that's ok - idempotency
            let error_str = e.to_string();
            if error_str.contains("unique") || error_str.contains("duplicate") {
                tracing::warn!(
                    client_order_id = %client_order_id,
                    "Order already exists, skipping"
                );
                // Return early with a dummy result (message will be ACKed by caller)
                return Ok(OrderSubmitResultV1 {
                    schema: OrderSubmitResultV1::SCHEMA.to_string(),
                    client_order_id: intent.client_order_id,
                    status: OrderStatus::Rejected,
                    exchange_order_id: None,
                    submitted_at_ms: Utc::now().timestamp_millis(),
                    error: Some("Order already exists".to_string()),
                });
            }
            return Err(e);
        }
    }

    // 2. Get session key ID from relationship
    let session_key_id = get_relationship_session_key(&db, intent.relationship_id)
        .await?
        .ok_or_else(|| {
            OrderRouterError::MissingField(format!(
                "No session key for relationship {}",
                intent.relationship_id
            ))
        })?;

    // 3. Get follower wallet address
    let follower_wallet = get_follower_wallet_address(&db, intent.relationship_id).await?;

    // 4. Build typed data
    let typed_data = build_typed_data_for_order(intent, &follower_wallet)?;

    // 5. Sign the order
    let signature = signer
        .sign_typed_data(&session_key_id, &typed_data)
        .await
        .map_err(|e| OrderRouterError::Signing(e))?;

    // 6. Update order status to SIGNED
    update_order_status(&db, client_order_id, "SIGNED", None, None).await?;

    // 7. Create SignedOrderV1
    let signed_order = SignedOrderV1 {
        schema: SignedOrderV1::SCHEMA.to_string(),
        client_order_id,
        follower_proxy_wallet: follower_wallet.clone(),
        typed_data: serde_json::to_value(&typed_data)?,
        signature,
        signing_key_id: session_key_id,
        signed_at_ms: Utc::now().timestamp_millis(),
    };

    // 8. Submit to CLOB REST API
    let clob_response = submit_order(clob_client, &signed_order).await?;

    // 9. Handle response and update order status
    let (status, exchange_order_id, error_msg) = if clob_response.success {
        (
            OrderStatus::Accepted,
            clob_response.order_id,
            None,
        )
    } else {
        (
            OrderStatus::Rejected,
            None,
            clob_response.error_msg,
        )
    };

    let status_str = match status {
        OrderStatus::Created => "CREATED",
        OrderStatus::Signed => "SIGNED",
        OrderStatus::Submitted => "SUBMITTED",
        OrderStatus::Accepted => "ACCEPTED",
        OrderStatus::Rejected => "REJECTED",
        OrderStatus::Failed => "FAILED",
        OrderStatus::Filled => "FILLED",
        OrderStatus::PartiallyFilled => "PARTIALLY_FILLED",
        OrderStatus::Canceled => "CANCELED",
        OrderStatus::Expired => "EXPIRED",
    };

    update_order_status(
        &db,
        client_order_id,
        status_str,
        exchange_order_id.as_deref(),
        error_msg.as_deref(),
    )
    .await?;

    // 10. Create OrderSubmitResultV1 to return
    let submit_result = OrderSubmitResultV1 {
        schema: OrderSubmitResultV1::SCHEMA.to_string(),
        client_order_id,
        status,
        exchange_order_id,
        submitted_at_ms: Utc::now().timestamp_millis(),
        error: error_msg,
    };

    tracing::info!(
        client_order_id = %client_order_id,
        status = ?status,
        "Order processed successfully"
    );

    Ok(submit_result)
}

