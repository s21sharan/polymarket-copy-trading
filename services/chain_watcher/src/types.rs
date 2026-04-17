//! Message types for the Chain Watcher service.

use chrono::Utc;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Outcome type for position deltas.
/// Matches the portfolio::Outcome enum but uses uppercase string serialization
/// to match the Redis stream schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Outcome {
    Yes,
    No,
    Other,
}

impl From<portfolio::Outcome> for Outcome {
    fn from(o: portfolio::Outcome) -> Self {
        match o {
            portfolio::Outcome::Yes => Outcome::Yes,
            portfolio::Outcome::No => Outcome::No,
            portfolio::Outcome::Other => Outcome::Other,
        }
    }
}

/// A single position delta within a leader delta message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionDeltaItem {
    /// Token ID (Polymarket token identifier).
    pub token_id: String,

    /// Market ID this token belongs to.
    pub market_id: String,

    /// Outcome type (YES/NO/OTHER).
    pub outcome: Outcome,

    /// Amount change (positive = buy, negative = sell).
    /// Serialized as string for precision.
    #[serde(with = "rust_decimal::serde::str")]
    pub amount_delta: Decimal,
}

/// Leader delta message emitted when a leader's position changes.
/// Stream: `leader.delta.v1`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderDeltaV1 {
    /// Schema identifier, always "LeaderDeltaV1".
    pub schema: String,

    /// Leader's unique ID from the database.
    pub leader_id: Uuid,

    /// Leader's proxy wallet address (0x-prefixed checksummed).
    pub leader_proxy_wallet: String,

    /// Block number where the transfer occurred.
    pub block_number: u64,

    /// Transaction hash (0x-prefixed).
    pub tx_hash: String,

    /// Log index within the transaction.
    pub log_index: u64,

    /// Position changes for this event.
    pub deltas: Vec<PositionDeltaItem>,

    /// Observation timestamp in milliseconds since Unix epoch.
    pub observed_at_ms: i64,
}

impl LeaderDeltaV1 {
    /// Create a new LeaderDeltaV1 message.
    pub fn new(
        leader_id: Uuid,
        leader_proxy_wallet: String,
        block_number: u64,
        tx_hash: String,
        log_index: u64,
        deltas: Vec<PositionDeltaItem>,
    ) -> Self {
        Self {
            schema: "LeaderDeltaV1".to_string(),
            leader_id,
            leader_proxy_wallet,
            block_number,
            tx_hash,
            log_index,
            deltas,
            observed_at_ms: Utc::now().timestamp_millis(),
        }
    }

    /// Generate an idempotency key for this delta.
    /// Format: `{tx_hash}:{log_index}`
    pub fn idempotency_key(&self) -> String {
        format!("{}:{}", self.tx_hash, self.log_index)
    }
}

/// Generate an idempotency key from tx_hash and log_index.
pub fn idempotency_key(tx_hash: &str, log_index: u64) -> String {
    format!("{}:{}", tx_hash, log_index)
}

/// Market token info from database or Polymarket API.
#[derive(Debug, Clone)]
pub struct MarketTokenInfo {
    /// Token ID.
    pub token_id: String,

    /// Market ID.
    pub market_id: String,

    /// Outcome type.
    pub outcome: Outcome,

    /// Human-readable market question (e.g. "Will X happen?").
    pub question: Option<String>,

    /// True when this market is matched on Polymarket's NegRisk CTF Exchange.
    /// Affects the EIP-712 verifying contract used when signing orders.
    pub neg_risk: bool,

    /// Maker fee in basis points (e.g. 1000 = 10%). 0 for most markets.
    /// Orders submitted with a fee that differs from this value are rejected
    /// by the CLOB with "invalid fee rate".
    pub maker_fee_base_points: i32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_outcome_serialization() {
        assert_eq!(serde_json::to_string(&Outcome::Yes).unwrap(), "\"YES\"");
        assert_eq!(serde_json::to_string(&Outcome::No).unwrap(), "\"NO\"");
        assert_eq!(serde_json::to_string(&Outcome::Other).unwrap(), "\"OTHER\"");
    }

    #[test]
    fn test_outcome_deserialization() {
        assert_eq!(
            serde_json::from_str::<Outcome>("\"YES\"").unwrap(),
            Outcome::Yes
        );
        assert_eq!(
            serde_json::from_str::<Outcome>("\"NO\"").unwrap(),
            Outcome::No
        );
        assert_eq!(
            serde_json::from_str::<Outcome>("\"OTHER\"").unwrap(),
            Outcome::Other
        );
    }

    #[test]
    fn test_outcome_from_portfolio() {
        assert_eq!(Outcome::from(portfolio::Outcome::Yes), Outcome::Yes);
        assert_eq!(Outcome::from(portfolio::Outcome::No), Outcome::No);
        assert_eq!(Outcome::from(portfolio::Outcome::Other), Outcome::Other);
    }

    #[test]
    fn test_position_delta_item_serialization() {
        let delta = PositionDeltaItem {
            token_id: "12345".to_string(),
            market_id: "market_abc".to_string(),
            outcome: Outcome::Yes,
            amount_delta: Decimal::from_str("10.5").unwrap(),
        };

        let json = serde_json::to_string(&delta).unwrap();
        assert!(json.contains("\"token_id\":\"12345\""));
        assert!(json.contains("\"market_id\":\"market_abc\""));
        assert!(json.contains("\"outcome\":\"YES\""));
        assert!(json.contains("\"amount_delta\":\"10.5\""));
    }

    #[test]
    fn test_position_delta_item_negative() {
        let delta = PositionDeltaItem {
            token_id: "12345".to_string(),
            market_id: "market_abc".to_string(),
            outcome: Outcome::No,
            amount_delta: Decimal::from_str("-5.25").unwrap(),
        };

        let json = serde_json::to_string(&delta).unwrap();
        assert!(json.contains("\"-5.25\""));
    }

    #[test]
    fn test_leader_delta_v1_new() {
        let leader_id = Uuid::new_v4();
        let delta = LeaderDeltaV1::new(
            leader_id,
            "0x1234567890123456789012345678901234567890".to_string(),
            12345678,
            "0xabcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890".to_string(),
            42,
            vec![],
        );

        assert_eq!(delta.schema, "LeaderDeltaV1");
        assert_eq!(delta.leader_id, leader_id);
        assert_eq!(delta.block_number, 12345678);
        assert_eq!(delta.log_index, 42);
        assert!(delta.observed_at_ms > 0);
    }

    #[test]
    fn test_leader_delta_v1_idempotency_key() {
        let delta = LeaderDeltaV1::new(
            Uuid::new_v4(),
            "0x1234".to_string(),
            100,
            "0xabc".to_string(),
            5,
            vec![],
        );

        assert_eq!(delta.idempotency_key(), "0xabc:5");
    }

    #[test]
    fn test_idempotency_key_function() {
        assert_eq!(idempotency_key("0xabc", 5), "0xabc:5");
        assert_eq!(idempotency_key("0x123", 0), "0x123:0");
    }

    #[test]
    fn test_leader_delta_v1_full_serialization() {
        let leader_id = Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap();
        let delta = LeaderDeltaV1 {
            schema: "LeaderDeltaV1".to_string(),
            leader_id,
            leader_proxy_wallet: "0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E".to_string(),
            block_number: 12345678,
            tx_hash: "0xabcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890"
                .to_string(),
            log_index: 42,
            deltas: vec![PositionDeltaItem {
                token_id: "58670511222237437150810312030727137317904629401680594753026701991201571494287".to_string(),
                market_id: "0x1234".to_string(),
                outcome: Outcome::Yes,
                amount_delta: Decimal::from_str("100.5").unwrap(),
            }],
            observed_at_ms: 1730000000000,
        };

        let json = serde_json::to_string_pretty(&delta).unwrap();

        // Verify required fields
        assert!(json.contains("\"schema\": \"LeaderDeltaV1\""));
        assert!(json.contains("\"leader_id\": \"550e8400-e29b-41d4-a716-446655440000\""));
        assert!(json.contains("\"block_number\": 12345678"));
        assert!(json.contains("\"log_index\": 42"));
        assert!(json.contains("\"observed_at_ms\": 1730000000000"));

        // Verify it round-trips
        let parsed: LeaderDeltaV1 = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.schema, delta.schema);
        assert_eq!(parsed.leader_id, delta.leader_id);
        assert_eq!(parsed.block_number, delta.block_number);
        assert_eq!(parsed.deltas.len(), 1);
        assert_eq!(parsed.deltas[0].amount_delta, delta.deltas[0].amount_delta);
    }
}
