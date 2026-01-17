//! Order processing logic for the Order Router.

use chrono::{DateTime, Utc};
use clob::ClobClient;
use sqlx::PgPool;
use std::sync::Arc;

use crate::clob_client::submit_order;
use crate::db::{
    create_order, get_follower_wallet_address, get_magic_session_credentials, 
    get_relationship_magic_session, update_order_status,
};
use crate::error::{Result, OrderRouterError};
use crate::redis_ops::{ack_message, publish_order_submit_result, OrderIntentMessage};
use crate::typed_data_builder::build_typed_data_for_order;
use crate::types::{OrderIntentV1, OrderSubmitResultV1, OrderStatus, SignedOrderV1};
use clob::{OrderType, Side};
use signer::SignerService;
use signing::{Signer, TypedData};

/// Sign EIP-712 typed data using the Magic signing service.
/// Retries up to 3 times on transient errors.
async fn sign_order_via_magic_service(
    typed_data: &TypedData,
    magic_eoa_address: &str,
    signing_service_url: &str,
) -> Result<String> {
    const MAX_RETRIES: u32 = 3;
    const RETRY_DELAY_MS: u64 = 500;

    // #region agent log
    let log_data = serde_json::json!({
        "sessionId": "debug-session",
        "runId": "run1",
        "hypothesisId": "E",
        "location": "order_router/src/order_processor.rs:sign_order_via_magic_service",
        "message": "Calling Magic signing service",
        "data": {
            "magic_eoa": magic_eoa_address,
            "service_url": signing_service_url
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

    let client = reqwest::Client::new();
    
    // Convert TypedData to JSON for the request
    let typed_data_json = serde_json::to_value(typed_data)
        .map_err(|e| OrderRouterError::Json(e))?;

    let request_body = serde_json::json!({
        "typedData": typed_data_json,
        "magicEoaAddress": magic_eoa_address,
    });

    let url = format!("{}/sign", signing_service_url);
    
    // Retry logic for transient errors
    let mut last_error = None;
    for attempt in 0..=MAX_RETRIES {
        if attempt > 0 {
            tracing::warn!(
                attempt = attempt,
                max_retries = MAX_RETRIES,
                "Retrying signing service call"
            );
            tokio::time::sleep(tokio::time::Duration::from_millis(RETRY_DELAY_MS * attempt as u64)).await;
        }

        match client
            .post(&url)
            .json(&request_body)
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
        {
            Ok(response) => {
                // #region agent log
                let log_data = serde_json::json!({
                    "sessionId": "debug-session",
                    "runId": "run1",
                    "hypothesisId": "E",
                    "location": "order_router/src/order_processor.rs:sign_order_via_magic_service",
                    "message": "Received response from signing service",
                    "data": {
                        "status": response.status().as_u16(),
                        "magic_eoa": magic_eoa_address,
                        "attempt": attempt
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

                let status = response.status();
                if !status.is_success() {
                    let error_text = response.text().await.unwrap_or_else(|_| "Unknown error".to_string());
                    
                    // Don't retry on 4xx errors (client errors)
                    if status.is_client_error() {
                        return Err(OrderRouterError::SigningService(format!(
                            "Signing service returned client error {}: {}",
                            status,
                            error_text
                        )));
                    }
                    
                    // Retry on 5xx errors (server errors)
                    if attempt < MAX_RETRIES {
                        last_error = Some(format!("Server error {}: {}", status, error_text));
                        continue;
                    }
                    
                    return Err(OrderRouterError::SigningService(format!(
                        "Signing service returned error {} after {} retries: {}",
                        status,
                        MAX_RETRIES,
                        error_text
                    )));
                }

                let response_json: serde_json::Value = match response.json().await {
                    Ok(json) => json,
                    Err(e) => {
                        if attempt < MAX_RETRIES {
                            last_error = Some(format!("Failed to parse response: {}", e));
                            continue;
                        }
                        return Err(OrderRouterError::Http(format!(
                            "Failed to parse signing service response after {} retries: {}",
                            MAX_RETRIES,
                            e
                        )));
                    }
                };

                let signature = match response_json.get("signature").and_then(|v| v.as_str()) {
                    Some(sig) => sig,
                    None => {
                        if attempt < MAX_RETRIES {
                            last_error = Some("Response missing 'signature' field".to_string());
                            continue;
                        }
                        return Err(OrderRouterError::SigningService(
                            "Signing service response missing 'signature' field after retries".to_string()
                        ));
                    }
                };

                // #region agent log
                let log_data = serde_json::json!({
                    "sessionId": "debug-session",
                    "runId": "run1",
                    "hypothesisId": "E",
                    "location": "order_router/src/order_processor.rs:sign_order_via_magic_service",
                    "message": "Successfully received signature from signing service",
                    "data": {
                        "magic_eoa": magic_eoa_address,
                        "signature_length": signature.len(),
                        "attempt": attempt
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

                return Ok(signature.to_string());
            }
            Err(e) => {
                // Check if it's a timeout or network error (retryable)
                let is_retryable = e.is_timeout() || e.is_connect() || e.is_request();
                
                if is_retryable && attempt < MAX_RETRIES {
                    last_error = Some(format!("Network error: {}", e));
                    continue;
                }
                
                // Non-retryable error or max retries reached
                return Err(OrderRouterError::Http(format!(
                    "Failed to call signing service{}: {}",
                    if attempt > 0 {
                        format!(" after {} retries", attempt)
                    } else {
                        String::new()
                    },
                    e
                )));
            }
        }
    }

    // Should never reach here, but handle it just in case
    Err(OrderRouterError::SigningService(format!(
        "Failed to sign order after {} retries. Last error: {}",
        MAX_RETRIES,
        last_error.unwrap_or_else(|| "Unknown error".to_string())
    )))
}

/// Process an order intent message for Magic Safe.
/// Returns the OrderSubmitResultV1 to be published.
/// 
/// Note: For Magic Safe, orders are signed via the Magic signing service.
/// This function uses Magic session credentials to submit orders.
pub async fn process_order_intent<C: ClobClient>(
    db: Arc<PgPool>,
    _signer: Arc<SignerService>, // Not used for Magic Safe, but kept for API compatibility
    _clob_client: &C, // Not used - we create per-user client with Magic credentials
    message: OrderIntentMessage,
    signing_service_url: &str,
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
    let follower_wallet = magic_creds.safe_proxy_address.clone();

    // 4. Build typed data
    let typed_data = build_typed_data_for_order(intent, &follower_wallet)?;

    // 5. Sign the order using Magic signing service
    let signature = sign_order_via_magic_service(
        &typed_data,
        &magic_creds.magic_eoa_address,
        signing_service_url,
    )
    .await
    .map_err(|e| {
        tracing::error!(
            relationship_id = %intent.relationship_id,
            client_order_id = %client_order_id,
            error = %e,
            "Failed to sign order via Magic service"
        );
        e
    })?;

    // #region agent log
    let log_data = serde_json::json!({
        "sessionId": "debug-session",
        "runId": "run1",
        "hypothesisId": "F",
        "location": "order_router/src/order_processor.rs:process_order_intent",
        "message": "Successfully signed order via Magic service",
        "data": {
            "relationship_id": intent.relationship_id.to_string(),
            "client_order_id": client_order_id.to_string(),
            "signature_length": signature.len()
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

    // 6. Update order status to SIGNED
    update_order_status(&db, client_order_id, "SIGNED", None, None).await?;

    // 6. Create a CLOB client with Magic session credentials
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

    // 7. Create SignedOrderV1
    // Note: For Magic Safe, signing_key_id is the magic_session_id
    let magic_session_id = get_relationship_magic_session(&db, intent.relationship_id).await?;
    
    let signed_order = SignedOrderV1 {
        schema: SignedOrderV1::SCHEMA.to_string(),
        client_order_id,
        follower_proxy_wallet: follower_wallet.clone(),
        typed_data: serde_json::to_value(&typed_data)?,
        signature,
        signing_key_id: magic_session_id,
        signed_at_ms: Utc::now().timestamp_millis(),
    };

    // 8. Submit to CLOB REST API using Magic session credentials
    let clob_response = submit_order(&magic_clob_client, &signed_order).await?;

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

