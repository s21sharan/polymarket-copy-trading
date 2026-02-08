//! Order processing logic for the Order Router.

use chrono::{DateTime, Utc};
use clob::ClobClient;
use sqlx::PgPool;
use std::sync::Arc;

use crate::clob_client::submit_order;
use crate::db::{
    create_order, get_follower_wallet_address, get_magic_session_credentials_optional,
    get_relationship_session_key, update_order_status, SessionKeyInfo,
};
use crate::error::{Result, OrderRouterError};
use crate::redis_ops::{ack_message, publish_order_submit_result, OrderIntentMessage};
use crate::typed_data_builder::build_typed_data_for_order;
use crate::types::{OrderIntentV1, OrderSubmitResultV1, OrderStatus, SignedOrderV1};
use clob::{OrderType, Side};
use signer::SignerService;
use signing::TypedData;

/// Process an order intent: sign with session key, submit to CLOB.
/// Uses Magic session CLOB credentials when present; otherwise uses the passed-in
/// global CLOB client (POLYMARKET_BUILDER_* env credentials) for session-key-only relationships.
pub async fn process_order_intent<C: ClobClient>(
    db: Arc<PgPool>,
    signer: Arc<SignerService>,
    global_clob_client: &C, // Used for session-key relationships when no Magic session
    message: OrderIntentMessage,
    _signing_service_url: &str,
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

    // 2. Get CLOB credentials: Magic session if present, else we use global client (session-key relationships)
    let magic_creds = get_magic_session_credentials_optional(&db, intent.relationship_id).await?;
    
    tracing::info!(
        relationship_id = %intent.relationship_id,
        has_magic_creds = magic_creds.is_some(),
        "Checked for magic_session credentials"
    );

    // 3. Get follower wallet address (Safe for Magic, else wallet address)
    let follower_wallet = get_follower_wallet_address(&db, intent.relationship_id).await?;

    // 4. Get session key info (ID and public key / address) for this relationship
    let session_key_info = get_relationship_session_key(&db, intent.relationship_id).await?;
    let session_key_id = session_key_info.id;
    let signer_address = &session_key_info.public_key;

    // 5. Build typed data - signer is the session key address (the actual signing key)
    let typed_data = build_typed_data_for_order(intent, &follower_wallet, signer_address)?;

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
                signer_address = %signer_address,
                error = %e,
                "Failed to sign order with session key"
            );
            OrderRouterError::Signing(e)
        })?;

    tracing::info!(
        relationship_id = %intent.relationship_id,
        client_order_id = %client_order_id,
        session_key_id = %session_key_id,
        signer_address = %signer_address,
        "Successfully signed order with session key"
    );

    // 7. Update order status to SIGNED
    update_order_status(&db, client_order_id, "SIGNED", None, None).await?;

    // 8. Build signed order payload
    let signed_order = SignedOrderV1 {
        schema: SignedOrderV1::SCHEMA.to_string(),
        client_order_id,
        follower_proxy_wallet: follower_wallet.clone(),
        typed_data: serde_json::to_value(&typed_data)?,
        signature,
        signing_key_id: session_key_id,
        signed_at_ms: Utc::now().timestamp_millis(),
    };

    // 9. Submit to CLOB: use Magic creds if present, else global client (session-key relationships)
    use clob::{HttpClobClient, HttpClientConfig};

    let clob_response = if let Some(creds) = &magic_creds {
        tracing::info!(
            relationship_id = %intent.relationship_id,
            client_order_id = %client_order_id,
            api_key_prefix = %creds.api_key.chars().take(8).collect::<String>(),
            safe_address = %creds.safe_proxy_address,
            magic_eoa = %creds.magic_eoa_address,
            "Using magic_session credentials for CLOB submission"
        );
        
        // Debug: Show exactly what we're configuring
        tracing::debug!(
            poly_address_header = %creds.magic_eoa_address,
            funder = %creds.safe_proxy_address,
            "Configuring HTTP client with POLY_ADDRESS header"
        );
        
        let config = HttpClientConfig::default()
            .credentials(
                creds.api_key.clone(),
                creds.api_secret.clone(),
                creds.api_passphrase.clone(),
            )
            .funder(creds.safe_proxy_address.clone())
            .signer(creds.magic_eoa_address.clone());
        let client = HttpClobClient::with_config(config)
            .map_err(|e| OrderRouterError::Clob(clob::ClobError::Http(e.to_string())))?;
        // For Magic Safe users, the owner must be the Magic EOA (API key owner), not the Safe
        submit_order(&client, &signed_order, Some(&creds.magic_eoa_address)).await?
    } else {
        tracing::warn!(
            relationship_id = %intent.relationship_id,
            client_order_id = %client_order_id,
            "No magic_session credentials found, using global CLOB client"
        );
        submit_order(global_clob_client, &signed_order, None).await?
    };

    // 10. Handle response and update order status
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

    // 11. Create OrderSubmitResultV1 to return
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

