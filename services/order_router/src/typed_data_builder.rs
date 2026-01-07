//! EIP-712 typed data builder for order signing.

use crate::error::{Result, OrderRouterError};
use crate::types::OrderIntentV1;
use clob::Side;
use signing::TypedData;

/// Build EIP-712 typed data for an order.
/// 
/// For MVP, this uses a placeholder structure. The actual EIP-712 format
/// will be determined based on Polymarket's requirements.
pub fn build_typed_data_for_order(
    intent: &OrderIntentV1,
    follower_wallet: &str,
) -> Result<TypedData> {
    let side_str = match intent.side {
        Side::Buy => "BUY",
        Side::Sell => "SELL",
    };

    // Placeholder EIP-712 structure for MVP
    let typed_data = TypedData {
        domain: serde_json::json!({
            "name": "Polymarket",
            "version": "1",
            "chainId": 137,  // Polygon
            "verifyingContract": "0x0000000000000000000000000000000000000000"  // Placeholder
        }),
        types: serde_json::json!({
            "EIP712Domain": [
                {"name": "name", "type": "string"},
                {"name": "version", "type": "string"},
                {"name": "chainId", "type": "uint256"},
                {"name": "verifyingContract", "type": "address"}
            ],
            "Order": [
                {"name": "maker", "type": "address"},
                {"name": "tokenId", "type": "string"},
                {"name": "side", "type": "string"},
                {"name": "size", "type": "string"},
                {"name": "price", "type": "string"},
                {"name": "expiresAt", "type": "uint256"}
            ]
        }),
        message: serde_json::json!({
            "maker": follower_wallet,
            "tokenId": intent.token_id,
            "side": side_str,
            "size": intent.size.to_string(),
            "price": intent.limit_price.to_string(),
            "expiresAt": intent.expires_at_ms.to_string()
        }),
    };

    Ok(typed_data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use uuid::Uuid;

    #[test]
    fn test_build_typed_data_for_order() {
        let intent = OrderIntentV1 {
            schema: "OrderIntentV1".to_string(),
            client_order_id: Uuid::new_v4(),
            plan_id: Uuid::new_v4(),
            relationship_id: Uuid::new_v4(),
            market_id: "mkt_123".to_string(),
            token_id: "token_456".to_string(),
            side: clob::Side::Buy,
            size: dec!(1.5),
            order_type: clob::OrderType::Fak,
            limit_price: dec!(0.62),
            max_slippage_bps: 75,
            expires_at_ms: 1730000002500,
        };

        let wallet = "0x1234567890123456789012345678901234567890";
        let typed_data = build_typed_data_for_order(&intent, wallet).unwrap();

        // Verify structure
        assert!(typed_data.domain.get("name").is_some());
        assert!(typed_data.domain.get("chainId").is_some());
        assert!(typed_data.types.get("Order").is_some());
        assert_eq!(
            typed_data.message.get("maker").unwrap().as_str().unwrap(),
            wallet
        );
        assert_eq!(
            typed_data.message.get("tokenId").unwrap().as_str().unwrap(),
            "token_456"
        );
    }

    #[test]
    fn test_build_typed_data_sell_order() {
        let intent = OrderIntentV1 {
            schema: "OrderIntentV1".to_string(),
            client_order_id: Uuid::new_v4(),
            plan_id: Uuid::new_v4(),
            relationship_id: Uuid::new_v4(),
            market_id: "mkt_123".to_string(),
            token_id: "token_456".to_string(),
            side: clob::Side::Sell,
            size: dec!(2.0),
            order_type: clob::OrderType::Gtc,
            limit_price: dec!(0.75),
            max_slippage_bps: 50,
            expires_at_ms: 1730000003000,
        };

        let wallet = "0xabcdefabcdefabcdefabcdefabcdefabcdefabcd";
        let typed_data = build_typed_data_for_order(&intent, wallet).unwrap();

        assert_eq!(
            typed_data.message.get("side").unwrap().as_str().unwrap(),
            "SELL"
        );
        assert_eq!(
            typed_data.message.get("size").unwrap().as_str().unwrap(),
            "2"
        );
    }
}

