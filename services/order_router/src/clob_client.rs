//! CLOB REST API client wrapper for order submission.

use crate::error::{Result, OrderRouterError};
use crate::types::SignedOrderV1;
use clob::{ClobClient, PostOrderParams, PostOrderResponse};

/// Submit a signed order to the CLOB REST API.
pub async fn submit_order<C: ClobClient>(
    client: &C,
    signed_order: &SignedOrderV1,
) -> Result<PostOrderResponse> {
    // Build order JSON payload
    // The CLOB API expects the order in a specific format
    // For MVP, we'll construct it from SignedOrderV1
    let order_json = serde_json::json!({
        "typedData": signed_order.typed_data,
        "signature": signed_order.signature,
        "maker": signed_order.follower_proxy_wallet,
        "clientOrderId": signed_order.client_order_id.to_string(),
    });

    // Extract order type from typed_data message (or use default)
    let order_type = signed_order
        .typed_data
        .get("message")
        .and_then(|m| m.get("orderType"))
        .and_then(|v| v.as_str())
        .unwrap_or("FAK");

    let params = PostOrderParams {
        order: order_json,
        owner: signed_order.follower_proxy_wallet.clone(),
        order_type: order_type.to_string(),
    };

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

        let result = submit_order(&client, &signed_order).await;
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

        let result = submit_order(&client, &signed_order).await;
        assert!(result.is_ok());
        let response = result.unwrap();
        assert!(!response.success);
        assert!(response.error_msg.is_some());
    }
}

