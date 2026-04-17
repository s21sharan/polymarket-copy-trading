//! Order processing logic for the Order Router.

use chrono::{DateTime, Utc};
use clob::ClobClient;
use sqlx::PgPool;
use std::sync::Arc;

use crate::clob_client::submit_order;
use crate::db::{
    create_order, get_follower_wallet_address, get_magic_session_credentials_optional,
    get_market_meta_by_token, get_order_by_client_id, get_relationship_session_key,
    is_mock_relationship, update_order_status, SessionKeyInfo,
};
use crate::error::{Result, OrderRouterError};
use crate::mock_fill_simulator;
use crate::redis_ops::OrderIntentMessage;
use crate::typed_data_builder::build_typed_data_for_order;
use crate::types::{OrderIntentV1, OrderSubmitResultV1, OrderStatus, SignedOrderV1};
use signer::SignerService;

/// Process an order intent: sign with session key, submit to CLOB.
/// Uses Magic session CLOB credentials when present; otherwise uses the passed-in
/// global CLOB client (POLYMARKET_BUILDER_* env credentials) for session-key-only relationships.
pub async fn process_order_intent<C: ClobClient>(
    db: Arc<PgPool>,
    signer: Arc<SignerService>,
    global_clob_client: &C, // Used for session-key relationships when no Magic session
    message: OrderIntentMessage,
    _signing_service_url: &str,
    redis_url: &str,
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
            // On duplicate client_order_id we must NOT blindly treat as idempotent success.
            // The order may still be in CREATED state (a prior signing attempt crashed
            // mid-flight), in which case returning REJECTED here permanently abandons it.
            // Query the existing order's status and decide:
            //  - CREATED: fall through to retry signing/submission
            //  - anything else (SIGNED/ACCEPTED/FILLED/REJECTED/EXPIRED): idempotent success
            let error_str = e.to_string();
            if error_str.contains("unique") || error_str.contains("duplicate") {
                match get_order_by_client_id(&db, client_order_id).await? {
                    Some((_id, status, _size)) => {
                        if status == "CREATED" {
                            tracing::warn!(
                                client_order_id = %client_order_id,
                                "Order exists in CREATED state (prior attempt failed); retrying"
                            );
                            // Fall through to signing path below — do not return.
                        } else {
                            tracing::warn!(
                                client_order_id = %client_order_id,
                                status = %status,
                                "Order already exists and was processed; skipping"
                            );
                            return Ok(OrderSubmitResultV1 {
                                schema: OrderSubmitResultV1::SCHEMA.to_string(),
                                client_order_id: intent.client_order_id,
                                status: OrderStatus::Rejected,
                                exchange_order_id: None,
                                submitted_at_ms: Utc::now().timestamp_millis(),
                                error: Some(format!("Order already exists in state: {}", status)),
                            });
                        }
                    }
                    None => {
                        // Conflict detected but no row found — treat as transient and fail.
                        return Err(e);
                    }
                }
            } else {
                return Err(e);
            }
        }
    }

    // 1b. Mock path only when MOCK_TRADING_ENABLED is set (isolated mock stack).
    // Main production stack should run with MOCK_TRADING_ENABLED=false or unset.
    let mock_trading_enabled = std::env::var("MOCK_TRADING_ENABLED")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);

    if mock_trading_enabled {
        let is_mock = is_mock_relationship(&db, intent.relationship_id).await?;
        if is_mock {
            return process_mock_order_intent(db, redis_url, intent).await;
        }
    }

    // 2. Get follower wallet address (Safe for Magic, else wallet address)
    let follower_wallet = get_follower_wallet_address(&db, intent.relationship_id).await?;

    // 3. Get session key info (ID, public key, and CLOB credentials) for this relationship
    let session_key_info = get_relationship_session_key(&db, intent.relationship_id).await?;
    let session_key_id = session_key_info.id;
    let signer_address = &session_key_info.public_key;

    tracing::info!(
        relationship_id = %intent.relationship_id,
        session_key_id = %session_key_id,
        signer_address = %signer_address,
        has_session_key_clob_creds = session_key_info.has_clob_credentials(),
        "Session key info loaded"
    );

    // 4. Build typed data
    // The session key is BOTH the maker and signer (signatureType=0, EOA).
    // Polymarket's CLOB requires: maker == signer for type 0, and
    // order.signer == API_key.associated_address. Since the session key
    // derives its own CLOB API credentials, using it as both maker and signer
    // satisfies both constraints. Funds (USDC) must be on the session key address.
    use crate::typed_data_builder::{MarketOrderParams, SIGNATURE_TYPE_EOA};
    let signature_type = SIGNATURE_TYPE_EOA;

    // Per-market: pick the correct exchange (regular vs NegRisk) and fee. The
    // CLOB validates both — wrong verifying contract → "invalid signature";
    // wrong fee → "invalid fee rate".
    let market_meta = get_market_meta_by_token(&db, &intent.token_id).await?;
    tracing::info!(
        client_order_id = %client_order_id,
        token_id = %intent.token_id,
        neg_risk = market_meta.neg_risk,
        maker_fee_bps = market_meta.maker_fee_base_points,
        "Loaded market metadata for order signing"
    );
    let market_params = MarketOrderParams {
        neg_risk: market_meta.neg_risk,
        fee_rate_bps: market_meta.maker_fee_base_points,
    };
    let typed_data = build_typed_data_for_order(
        intent,
        signer_address,
        signer_address,
        signature_type,
        market_params,
    )?;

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

    // 9. Submit to CLOB
    // Priority: session key's own CLOB creds > magic session creds > global client
    use clob::{HttpClobClient, HttpClientConfig};
    let magic_creds = get_magic_session_credentials_optional(&db, intent.relationship_id).await?;

    let clob_response = if session_key_info.has_clob_credentials() {
        // Preferred: use session key's own CLOB API credentials
        let sk_api_key = session_key_info.clob_api_key.as_ref().unwrap();
        let sk_api_secret = session_key_info.clob_api_secret.as_ref().unwrap();
        let sk_api_passphrase = session_key_info.clob_api_passphrase.as_ref().unwrap();

        tracing::info!(
            relationship_id = %intent.relationship_id,
            client_order_id = %client_order_id,
            api_key_prefix = %sk_api_key.chars().take(8).collect::<String>(),
            signer_address = %signer_address,
            maker = %signer_address,
            safe_address = %follower_wallet,
            "Using session key CLOB credentials for submission"
        );

        let config = HttpClientConfig::default()
            .credentials(
                sk_api_key.clone(),
                sk_api_secret.clone(),
                sk_api_passphrase.clone(),
            )
            .funder(signer_address.clone())
            .signer(signer_address.clone());
        let client = HttpClobClient::with_config(config)
            .map_err(|e| OrderRouterError::Clob(clob::ClobError::Http(e.to_string())))?;
        submit_order(&client, &signed_order, sk_api_key).await?
    } else if let Some(creds) = &magic_creds {
        // Fallback: use magic session credentials (legacy, signer=Magic EOA won't match session key)
        tracing::warn!(
            relationship_id = %intent.relationship_id,
            client_order_id = %client_order_id,
            "No session key CLOB creds, falling back to magic_session credentials"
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
        submit_order(&client, &signed_order, &creds.api_key).await?
    } else {
        tracing::warn!(
            relationship_id = %intent.relationship_id,
            client_order_id = %client_order_id,
            "No session key or magic creds, using global CLOB client"
        );
        let global_api_key = std::env::var("POLYMARKET_BUILDER_API_KEY")
            .unwrap_or_default();
        submit_order(global_clob_client, &signed_order, &global_api_key).await?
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

/// Process a mock order intent: skip signing and CLOB submission,
/// generate a mock exchange_order_id, set status to ACCEPTED, and
/// spawn streaming partial fills in the background.
async fn process_mock_order_intent(
    db: Arc<PgPool>,
    redis_url: &str,
    intent: &OrderIntentV1,
) -> Result<OrderSubmitResultV1> {
    let client_order_id = intent.client_order_id;

    // Generate mock exchange order ID
    let exchange_order_id = format!("mock-{}", uuid::Uuid::new_v4());

    tracing::info!(
        client_order_id = %client_order_id,
        exchange_order_id = %exchange_order_id,
        "Processing MOCK order intent (skipping signing and CLOB)"
    );

    // Update order status to ACCEPTED (skip SIGNED step)
    update_order_status(
        &db,
        client_order_id,
        "ACCEPTED",
        Some(&exchange_order_id),
        None,
    )
    .await?;

    // Load simulation config from database
    let config = mock_fill_simulator::load_simulation_config(&db).await?;

    // Spawn background task for streaming partial fills
    mock_fill_simulator::spawn_mock_fills(
        db,
        redis_url.to_string(),
        exchange_order_id.clone(),
        client_order_id,
        intent.token_id.clone(),
        intent.side,
        intent.size,
        intent.limit_price,
        config,
    );

    // Return successful OrderSubmitResultV1
    Ok(OrderSubmitResultV1 {
        schema: OrderSubmitResultV1::SCHEMA.to_string(),
        client_order_id,
        status: OrderStatus::Accepted,
        exchange_order_id: Some(exchange_order_id),
        submitted_at_ms: Utc::now().timestamp_millis(),
        error: None,
    })
}

