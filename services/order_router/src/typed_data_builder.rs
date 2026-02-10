//! EIP-712 typed data builder for Polymarket order signing.
//!
//! Implements the exact EIP-712 format required by Polymarket's CTF Exchange.
//! Reference: https://github.com/Polymarket/py-clob-client

use crate::error::Result;
use crate::types::OrderIntentV1;
use clob::Side;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use signing::TypedData;

/// Polymarket CTF Exchange contract address on Polygon.
pub const EXCHANGE_ADDRESS: &str = "0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E";

/// Polymarket Neg Risk CTF Exchange contract address on Polygon.
pub const NEG_RISK_EXCHANGE_ADDRESS: &str = "0xC5d563A36AE78145C45a50134d48A1215220f80a";

/// Polymarket operator address (taker for most orders).
pub const OPERATOR_ADDRESS: &str = "0x0000000000000000000000000000000000000000";

/// USDC decimals (6 decimals).
const USDC_DECIMALS: u32 = 6;

/// Conditional token decimals (6 decimals).
const TOKEN_DECIMALS: u32 = 6;

/// Default fee rate in basis points.
const DEFAULT_FEE_RATE_BPS: u64 = 0;

/// EOA signature type (standard Ethereum wallet).
pub const SIGNATURE_TYPE_EOA: u8 = 0;

/// Polymarket proxy wallet signature type (Magic Link legacy).
pub const SIGNATURE_TYPE_POLY_PROXY: u8 = 1;

/// Gnosis Safe proxy wallet signature type.
/// Used for Magic Safe users where the maker is a Safe and the signer is an
/// authorized EOA (session key or Magic EOA).
/// Reference: https://github.com/Polymarket/magic-safe-builder-example/blob/main/hooks/useClobClient.ts
pub const SIGNATURE_TYPE_GNOSIS_SAFE: u8 = 2;

/// Build EIP-712 typed data for a Polymarket order.
///
/// The order format follows Polymarket's CTF Exchange specification:
/// - Domain: "Polymarket CTF Exchange" v1 on Polygon (chainId 137)
/// - Order struct with 12 fields including maker/taker amounts, expiration, etc.
///
/// # Arguments
/// * `intent` - The order intent with all order parameters
/// * `follower_wallet` - The maker address (Safe address for Magic users)
/// * `signer_address` - The address that will sign this order (session key address for Magic users, or same as follower_wallet for EOA)
/// * `signature_type` - The signature type: 0 (EOA), 1 (POLY_PROXY), or 2 (GNOSIS_SAFE).
///   Use `SIGNATURE_TYPE_GNOSIS_SAFE` (2) for Magic Safe users where maker != signer.
///   Use `SIGNATURE_TYPE_EOA` (0) for direct EOA wallets.
pub fn build_typed_data_for_order(
    intent: &OrderIntentV1,
    follower_wallet: &str,
    signer_address: &str,
    signature_type: u8,
) -> Result<TypedData> {
    // Convert side to uint8 (0 = BUY, 1 = SELL)
    let side: u8 = match intent.side {
        Side::Buy => 0,
        Side::Sell => 1,
    };

    // Calculate maker and taker amounts based on side
    // For BUY: maker pays USDC, receives tokens
    // For SELL: maker pays tokens, receives USDC
    let (maker_amount, taker_amount) = calculate_amounts(
        intent.size,
        intent.limit_price,
        &intent.side,
    );

    // Generate random salt for order uniqueness
    let salt = generate_salt();

    // GTC orders require expiration = 0
    let expiration = 0;

    // Build the EIP-712 typed data
    let typed_data = TypedData {
        domain: serde_json::json!({
            "name": "Polymarket CTF Exchange",
            "version": "1",
            "chainId": 137,
            "verifyingContract": EXCHANGE_ADDRESS
        }),
        types: serde_json::json!({
            "EIP712Domain": [
                {"name": "name", "type": "string"},
                {"name": "version", "type": "string"},
                {"name": "chainId", "type": "uint256"},
                {"name": "verifyingContract", "type": "address"}
            ],
            "Order": [
                {"name": "salt", "type": "uint256"},
                {"name": "maker", "type": "address"},
                {"name": "signer", "type": "address"},
                {"name": "taker", "type": "address"},
                {"name": "tokenId", "type": "uint256"},
                {"name": "makerAmount", "type": "uint256"},
                {"name": "takerAmount", "type": "uint256"},
                {"name": "expiration", "type": "uint256"},
                {"name": "nonce", "type": "uint256"},
                {"name": "feeRateBps", "type": "uint256"},
                {"name": "side", "type": "uint8"},
                {"name": "signatureType", "type": "uint8"}
            ]
        }),
        message: serde_json::json!({
            "salt": salt.to_string(),
            "maker": follower_wallet,
            "signer": signer_address,
            "taker": OPERATOR_ADDRESS,
            "tokenId": intent.token_id,
            "makerAmount": maker_amount.to_string(),
            "takerAmount": taker_amount.to_string(),
            "expiration": expiration.to_string(),
            "nonce": "0",
            "feeRateBps": DEFAULT_FEE_RATE_BPS.to_string(),
            "side": side,
            "signatureType": signature_type
        }),
    };

    Ok(typed_data)
}

/// Calculate maker and taker amounts based on order side.
///
/// For BUY orders:
/// - makerAmount = size * price (USDC being spent)
/// - takerAmount = size (tokens being received)
///
/// For SELL orders:
/// - makerAmount = size (tokens being sold)
/// - takerAmount = size * price (USDC being received)
fn calculate_amounts(size: Decimal, price: Decimal, side: &Side) -> (u128, u128) {
    let scale_usdc = Decimal::from(10u64.pow(USDC_DECIMALS));
    let scale_token = Decimal::from(10u64.pow(TOKEN_DECIMALS));

    match side {
        Side::Buy => {
            // Buying tokens: pay USDC, receive tokens
            let usdc_amount = (size * price * scale_usdc).to_u128().unwrap_or(0);
            let token_amount = (size * scale_token).to_u128().unwrap_or(0);
            (usdc_amount, token_amount)
        }
        Side::Sell => {
            // Selling tokens: pay tokens, receive USDC
            let token_amount = (size * scale_token).to_u128().unwrap_or(0);
            let usdc_amount = (size * price * scale_usdc).to_u128().unwrap_or(0);
            (token_amount, usdc_amount)
        }
    }
}

/// Generate a random salt for order uniqueness.
///
/// CRITICAL: The salt must fit within JavaScript's Number.MAX_SAFE_INTEGER (2^53 - 1 = 9007199254740991).
/// The Polymarket CLOB server parses the salt as a JSON number in Node.js. Values above
/// MAX_SAFE_INTEGER lose precision due to IEEE 754 floating-point, causing the server to
/// compute a different EIP-712 hash than what we signed → "invalid signature" error.
///
/// We use timestamp_seconds * 1_000_000 + random, which gives ~1.7e15 — well within 9.0e15.
fn generate_salt() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};

    let timestamp_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;

    // timestamp_secs (~1.7e9) * 1e6 (~1.7e15) is safely below MAX_SAFE_INTEGER (9.0e15).
    let random: u32 = rand::random();
    timestamp_secs * 1_000_000 + (random as i64 % 1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use uuid::Uuid;

    #[test]
    fn test_build_typed_data_for_order_gnosis_safe() {
        let intent = OrderIntentV1 {
            schema: "OrderIntentV1".to_string(),
            client_order_id: Uuid::new_v4(),
            plan_id: Uuid::new_v4(),
            relationship_id: Uuid::new_v4(),
            market_id: "mkt_123".to_string(),
            token_id: "12345".to_string(),
            side: clob::Side::Buy,
            size: dec!(10),
            order_type: clob::OrderType::Fak,
            limit_price: dec!(0.50),
            max_slippage_bps: 75,
            expires_at_ms: 1730000002500,
        };

        let wallet = "0x1234567890123456789012345678901234567890";
        let signer = "0xabcdef1234567890abcdef1234567890abcdef12";
        let typed_data = build_typed_data_for_order(
            &intent, wallet, signer, SIGNATURE_TYPE_GNOSIS_SAFE,
        ).unwrap();

        // Verify domain
        assert_eq!(
            typed_data.domain.get("name").unwrap().as_str().unwrap(),
            "Polymarket CTF Exchange"
        );
        assert_eq!(
            typed_data.domain.get("chainId").unwrap().as_u64().unwrap(),
            137
        );
        assert_eq!(
            typed_data.domain.get("verifyingContract").unwrap().as_str().unwrap(),
            EXCHANGE_ADDRESS
        );

        // Verify Order type exists
        assert!(typed_data.types.get("Order").is_some());
        let order_types = typed_data.types.get("Order").unwrap().as_array().unwrap();
        assert_eq!(order_types.len(), 12);

        // Verify message fields
        assert_eq!(
            typed_data.message.get("maker").unwrap().as_str().unwrap(),
            wallet
        );
        assert_eq!(
            typed_data.message.get("signer").unwrap().as_str().unwrap(),
            signer
        );
        assert_eq!(
            typed_data.message.get("taker").unwrap().as_str().unwrap(),
            OPERATOR_ADDRESS
        );
        assert_eq!(
            typed_data.message.get("side").unwrap().as_u64().unwrap(),
            0 // BUY
        );
        // Verify signatureType is GNOSIS_SAFE (2) for Magic Safe users
        assert_eq!(
            typed_data.message.get("signatureType").unwrap().as_u64().unwrap(),
            2 // GNOSIS_SAFE
        );
    }

    #[test]
    fn test_build_typed_data_eoa_signature_type() {
        let intent = OrderIntentV1 {
            schema: "OrderIntentV1".to_string(),
            client_order_id: Uuid::new_v4(),
            plan_id: Uuid::new_v4(),
            relationship_id: Uuid::new_v4(),
            market_id: "mkt_123".to_string(),
            token_id: "12345".to_string(),
            side: clob::Side::Buy,
            size: dec!(10),
            order_type: clob::OrderType::Fak,
            limit_price: dec!(0.50),
            max_slippage_bps: 75,
            expires_at_ms: 1730000002500,
        };

        let wallet = "0x1234567890123456789012345678901234567890";
        let typed_data = build_typed_data_for_order(
            &intent, wallet, wallet, SIGNATURE_TYPE_EOA,
        ).unwrap();

        // Verify signatureType is EOA (0) for direct wallet users
        assert_eq!(
            typed_data.message.get("signatureType").unwrap().as_u64().unwrap(),
            0 // EOA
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
            token_id: "67890".to_string(),
            side: clob::Side::Sell,
            size: dec!(20),
            order_type: clob::OrderType::Gtc,
            limit_price: dec!(0.75),
            max_slippage_bps: 50,
            expires_at_ms: 1730000003000,
        };

        let wallet = "0xabcdefabcdefabcdefabcdefabcdefabcdefabcd";
        // For this test, use same address for signer (simulating EOA user)
        let typed_data = build_typed_data_for_order(
            &intent, wallet, wallet, SIGNATURE_TYPE_EOA,
        ).unwrap();

        assert_eq!(
            typed_data.message.get("side").unwrap().as_u64().unwrap(),
            1 // SELL
        );
    }

    #[test]
    fn test_calculate_amounts_buy() {
        // Buy 10 tokens at $0.50 each
        let (maker_amount, taker_amount) = calculate_amounts(
            dec!(10),
            dec!(0.50),
            &Side::Buy,
        );

        // makerAmount = 10 * 0.50 * 1e6 = 5,000,000 (USDC)
        assert_eq!(maker_amount, 5_000_000);
        // takerAmount = 10 * 1e6 = 10,000,000 (tokens)
        assert_eq!(taker_amount, 10_000_000);
    }

    #[test]
    fn test_calculate_amounts_sell() {
        // Sell 10 tokens at $0.75 each
        let (maker_amount, taker_amount) = calculate_amounts(
            dec!(10),
            dec!(0.75),
            &Side::Sell,
        );

        // makerAmount = 10 * 1e6 = 10,000,000 (tokens)
        assert_eq!(maker_amount, 10_000_000);
        // takerAmount = 10 * 0.75 * 1e6 = 7,500,000 (USDC)
        assert_eq!(taker_amount, 7_500_000);
    }

    #[test]
    fn test_salt_uniqueness() {
        let salt1 = generate_salt();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let salt2 = generate_salt();
        assert_ne!(salt1, salt2);
    }

    #[test]
    fn test_salt_fits_in_js_safe_integer() {
        // Salt must fit in JavaScript's MAX_SAFE_INTEGER (2^53 - 1) so the CLOB server
        // can parse it without floating-point precision loss.
        const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;
        let salt = generate_salt();
        assert!(salt > 0, "Salt should be positive");
        assert!(salt <= MAX_SAFE_INTEGER, "Salt {} exceeds JS MAX_SAFE_INTEGER {}", salt, MAX_SAFE_INTEGER);
        // Verify it can be parsed back from its string representation
        let salt_str = salt.to_string();
        let parsed: i64 = salt_str.parse().expect("Salt string should parse back to i64");
        assert_eq!(parsed, salt);
    }
}
