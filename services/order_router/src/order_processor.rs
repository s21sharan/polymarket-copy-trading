//! Order processing logic for the Order Router.

use chrono::{DateTime, Utc};
use clob::ClobClient;
use sqlx::PgPool;
use std::sync::Arc;

use crate::clob_client::submit_order;
use crate::db::{
    create_order, get_follower_wallet_address, get_magic_session_credentials, 
    get_relationship_session_key, update_order_status,
};
use crate::error::{Result, OrderRouterError};
use crate::redis_ops::{ack_message, publish_order_submit_result, OrderIntentMessage};
use crate::typed_data_builder::build_typed_data_for_order;
use crate::types::{OrderIntentV1, OrderSubmitResultV1, OrderStatus, SignedOrderV1};
use clob::{OrderType, Side};
use signer::SignerService;
use signing::TypedData;

/// Process an order intent message for Magic Safe.
/// Returns the OrderSubmitResultV1 to be published.
/// 
/// Note: For Magic Safe, orders are signed using session keys (stored encrypted in DB).
/// This function uses Magic session credentials for CLOB API and session keys for signing.
pub async fn process_order_intent<C: ClobClient>(
    db: Arc<PgPool>,
    signer: Arc<SignerService>, // Used for session key signing
    _clob_client: &C, // Not used - we create per-user client with Magic credentials
    message: OrderIntentMessage,
    _signing_service_url: &str, // Not used anymore - kept for API compatibility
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

    // 2. Get Magic session credentials for this relationship
    // #region agent log
    let log_data = serde_json::json!({
        "sessionId": "debug-session",
        "runId": "run1",
        "hypothesisId": "C",
        "location": "order_router/src/order_processor.rs:process_order_intent",
        "message": "Getting Magic session credentials",
        "data": {
            "relationship_id": intent.relationship_id.to_string(),
            "client_order_id": client_order_id.to_string()
        },
        "timestamp": chrono::Utc::now().timestamp_millis()
    });
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/Users/hmac/Workspace/polymarket-copy-trading/.cursor/debug.log")
        .and_then(|mut f| {
            use std::io::Write;
            writeln!(f, "{}", serde_json::to_string(&log_data).unwrap_or_default())
        });
    // #endregion

    let magic_creds = get_magic_session_credentials(&db, intent.relationship_id).await?;
    
    // #region agent log
    let log_data = serde_json::json!({
        "sessionId": "debug-session",
        "runId": "run1",
        "hypothesisId": "C",
        "location": "order_router/src/order_processor.rs:process_order_intent",
        "message": "Retrieved Magic session credentials",
        "data": {
            "relationship_id": intent.relationship_id.to_string(),
            "has_api_key": !magic_creds.api_key.is_empty(),
            "safe_address": magic_creds.safe_proxy_address.clone()
        },
        "timestamp": chrono::Utc::now().timestamp_millis()
    });
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/Users/hmac/Workspace/polymarket-copy-trading/.cursor/debug.log")
        .and_then(|mut f| {
            use std::io::Write;
            writeln!(f, "{}", serde_json::to_string(&log_data).unwrap_or_default())
        });
    // #endregion

    // 3. Get follower wallet address (use Safe address for Magic Safe)
    let follower_wallet = get_follower_wallet_address(&db, intent.relationship_id).await?;

    // 4. Get session key ID for this relationship
    let session_key_id = get_relationship_session_key(&db, intent.relationship_id).await?;

    // 5. Build typed data
    let typed_data = build_typed_data_for_order(intent, &follower_wallet)?;

    // 6. Sign the order using session key
    use signing::Signer;
    let signature = signer
        .sign_typed_data(&session_key_id, &typed_data)
        .await
        .map_err(|e| {
            tracing::error!(
                relationship_id = %intent.relationship_id,
                client_order_id = %client_order_id,
                session_key_id = %session_key_id,
                error = %e,
                "Failed to sign order with session key"
            );
            OrderRouterError::Signing(e)
        })?;

    tracing::info!(
        relationship_id = %intent.relationship_id,
        client_order_id = %client_order_id,
        session_key_id = %session_key_id,
        "Successfully signed order with session key"
    );

    // 7. Update order status to SIGNED
    update_order_status(&db, client_order_id, "SIGNED", None, None).await?;

    // 8. Create a CLOB client with Magic session credentials
    use clob::HttpClobClient;
    use clob::HttpClientConfig;
    
    let magic_clob_config = HttpClientConfig::default()
        .credentials(
            magic_creds.api_key.clone(),
            magic_creds.api_secret.clone(),
            magic_creds.api_passphrase.clone(),
        );
    
    let magic_clob_client = HttpClobClient::with_config(magic_clob_config)
        .map_err(|e| OrderRouterError::Clob(clob::ClobError::Http(e.to_string())))?;
    
    // #region agent log
    let log_data = serde_json::json!({
        "sessionId": "debug-session",
        "runId": "run1",
        "hypothesisId": "B",
        "location": "order_router/src/order_processor.rs:process_order_intent",
        "message": "Created CLOB client with Magic credentials",
        "data": {
            "relationship_id": intent.relationship_id.to_string(),
            "has_credentials": true
        },
        "timestamp": chrono::Utc::now().timestamp_millis()
    });
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/Users/hmac/Workspace/polymarket-copy-trading/.cursor/debug.log")
        .and_then(|mut f| {
            use std::io::Write;
            writeln!(f, "{}", serde_json::to_string(&log_data).unwrap_or_default())
        });
    // #endregion

    // 9. Create SignedOrderV1
    // Note: For Magic Safe, signing_key_id is the session_key_id
    let signed_order = SignedOrderV1 {
        schema: SignedOrderV1::SCHEMA.to_string(),
        client_order_id,
        follower_proxy_wallet: follower_wallet.clone(),
        typed_data: serde_json::to_value(&typed_data)?,
        signature,
        signing_key_id: session_key_id,
        signed_at_ms: Utc::now().timestamp_millis(),
    };

    // 10. Submit to CLOB REST API using Magic session credentials
    let clob_response = submit_order(&magic_clob_client, &signed_order).await?;

    // 11. Handle response and update order status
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

    // 12. Create OrderSubmitResultV1 to return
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

