//! CLOB REST API client wrapper for order submission.

use crate::error::{Result, OrderRouterError};
use crate::types::SignedOrderV1;
use clob::{ClobClient, PostOrderParams, PostOrderResponse};

/// Submit a signed order to the CLOB REST API.
/// 
/// `owner_override` - If provided, use this address as the order owner instead of
/// the follower_proxy_wallet. This is needed for Magic Safe users where the API
/// credentials are owned by the EOA (Magic address) but the maker is the Safe.
pub async fn submit_order<C: ClobClient>(
    client: &C,
    signed_order: &SignedOrderV1,
    owner_override: Option<&str>,
) -> Result<PostOrderResponse> {
    // Extract the message fields from typed_data
    // Polymarket expects the order fields flattened, not nested in typedData
    let message = signed_order
        .typed_data
        .get("message")
        .ok_or_else(|| OrderRouterError::InvalidOrder("Missing message in typed_data".to_string()))?;

    // Extract required fields from the message
    let salt = message.get("salt")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);
    
    let maker = message.get("maker")
        .and_then(|v| v.as_str())
        .unwrap_or(&signed_order.follower_proxy_wallet);
    
    let signer = message.get("signer")
        .and_then(|v| v.as_str())
        .unwrap_or(&signed_order.follower_proxy_wallet);
    
    let taker = message.get("taker")
        .and_then(|v| v.as_str())
        .unwrap_or("0x0000000000000000000000000000000000000000");
    
    let token_id = message.get("tokenId")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    
    let maker_amount = message.get("makerAmount")
        .and_then(|v| v.as_str())
        .unwrap_or("0");
    
    let taker_amount = message.get("takerAmount")
        .and_then(|v| v.as_str())
        .unwrap_or("0");
    
    let expiration = message.get("expiration")
        .and_then(|v| v.as_str())
        .unwrap_or("0");
    
    let nonce = message.get("nonce")
        .and_then(|v| v.as_str())
        .unwrap_or("0");
    
    let fee_rate_bps = message.get("feeRateBps")
        .and_then(|v| v.as_str())
        .unwrap_or("0");
    
    // Side: 0 = BUY, 1 = SELL
    let side_num = message.get("side")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let side = if side_num == 0 { "BUY" } else { "SELL" };
    
    let signature_type = message.get("signatureType")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as i32;

    // Build order JSON in Polymarket's expected format
    // Reference: https://github.com/Polymarket/clob-client/blob/main/src/utilities.ts
    let order_json = serde_json::json!({
        "salt": salt,
        "maker": maker,
        "signer": signer,
        "taker": taker,
        "tokenId": token_id,
        "makerAmount": maker_amount,
        "takerAmount": taker_amount,
        "side": side,
        "expiration": expiration,
        "nonce": nonce,
        "feeRateBps": fee_rate_bps,
        "signatureType": signature_type,
        "signature": signed_order.signature,
    });

    // The owner must be the API key owner. For Magic Safe users, this is the EOA (magic_eoa_address),
    // not the Safe (follower_proxy_wallet). The maker in the order is still the Safe.
    // Convert to lowercase for consistency - Polymarket accepts lowercase addresses
    let owner = owner_override
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| signed_order.follower_proxy_wallet.to_lowercase());

    tracing::info!(
        owner = %owner,
        maker = %maker,
        signer = %signer,
        owner_override = ?owner_override,
        "Submitting order to CLOB"
    );

    let params = PostOrderParams {
        order: order_json.clone(),
        owner: owner.clone(),
        order_type: "GTC".to_string(), // Use GTC as default, FAK is deprecated
    };

    // Full request body for debugging
    let full_request = serde_json::json!({
        "order": order_json,
        "owner": owner,
        "orderType": "GTC"
    });

    tracing::debug!(
        order_json = %serde_json::to_string_pretty(&order_json).unwrap_or_default(),
        "Order JSON payload"
    );
    
    tracing::info!(
        full_request = %serde_json::to_string(&full_request).unwrap_or_default(),
        "Full CLOB POST /order request body"
    );

    client
        .post_order(params)
        .await
        .map_err(|e| OrderRouterError::Clob(e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::SignedOrderV1;
    use async_trait::async_trait;
    use clob::{ClobClient, ClobError, PostOrderParams, PostOrderResponse};
    use uuid::Uuid;

    // Mock CLOB client for testing
    struct MockClobClient {
        should_succeed: bool,
    }

    #[async_trait]
    impl ClobClient for MockClobClient {
        async fn get_book(
            &self,
            _params: clob::GetBookParams,
        ) -> std::result::Result<clob::BookSnapshot, ClobError> {
            unimplemented!()
        }

        async fn get_price(&self, _token_id: &str) -> std::result::Result<clob::PriceResponse, ClobError> {
            unimplemented!()
        }

        async fn get_midpoint(
            &self,
            _token_id: &str,
        ) -> std::result::Result<clob::MidpointResponse, ClobError> {
            unimplemented!()
        }

        async fn get_spread(
            &self,
            _token_id: &str,
        ) -> std::result::Result<clob::SpreadResponse, ClobError> {
            unimplemented!()
        }

        async fn post_order(&self, _params: PostOrderParams) -> std::result::Result<PostOrderResponse, ClobError> {
            if self.should_succeed {
                Ok(PostOrderResponse {
                    success: true,
                    error_msg: None,
                    order_id: Some("pm_ord_123".to_string()),
                    tx_hash: None,
                })
            } else {
                Ok(PostOrderResponse {
                    success: false,
                    error_msg: Some("Order rejected".to_string()),
                    order_id: None,
                    tx_hash: None,
                })
            }
        }

        async fn cancel_order(
            &self,
            _params: clob::CancelOrderParams,
        ) -> std::result::Result<clob::CancelOrderResponse, ClobError> {
            unimplemented!()
        }

        async fn get_orders(
            &self,
            _params: clob::GetOrdersParams,
        ) -> std::result::Result<Vec<clob::OrderInfo>, ClobError> {
            unimplemented!()
        }

        async fn get_trades(
            &self,
            _params: clob::GetTradesParams,
        ) -> std::result::Result<Vec<clob::TradeRecord>, ClobError> {
            unimplemented!()
        }
    }

    #[tokio::test]
    async fn test_submit_order_success() {
        let client = MockClobClient { should_succeed: true };
        let signed_order = SignedOrderV1 {
            schema: "SignedOrderV1".to_string(),
            client_order_id: Uuid::new_v4(),
            follower_proxy_wallet: "0x1234567890123456789012345678901234567890".to_string(),
            typed_data: serde_json::json!({
                "domain": {},
                "types": {},
                "message": {}
            }),
            signature: "0xabcdef".to_string(),
            signing_key_id: Uuid::new_v4(),
            signed_at_ms: 1730000002000,
        };

        let result = submit_order(&client, &signed_order, None).await;
        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(response.success);
        assert_eq!(response.order_id, Some("pm_ord_123".to_string()));
    }

    #[tokio::test]
    async fn test_submit_order_rejected() {
        let client = MockClobClient { should_succeed: false };
        let signed_order = SignedOrderV1 {
            schema: "SignedOrderV1".to_string(),
            client_order_id: Uuid::new_v4(),
            follower_proxy_wallet: "0x1234567890123456789012345678901234567890".to_string(),
            typed_data: serde_json::json!({
                "domain": {},
                "types": {},
                "message": {}
            }),
            signature: "0xabcdef".to_string(),
            signing_key_id: Uuid::new_v4(),
            signed_at_ms: 1730000002000,
        };

        let result = submit_order(&client, &signed_order, None).await;
        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(!response.success);
        assert!(response.error_msg.is_some());
    }
}

