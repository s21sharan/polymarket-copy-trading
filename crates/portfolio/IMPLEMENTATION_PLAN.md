# Portfolio Crate Implementation Plan

## Overview
Position types, delta calculations, and proportional scaling for the copy trading system.

## TDD Approach
For each step:
1. **RED**: Write failing test first
2. **GREEN**: Implement minimal code to pass
3. **REFACTOR**: Clean up, run tests again

---

## Step 1: Project Setup & Error Types

### 1.1 Update Cargo.toml dependencies
Add required dependencies: `serde`, `thiserror`, `rust_decimal`, `alloy`, `uuid`

### 1.2 Create error.rs (TDD)

**Test first:**
```rust
#[test]
fn test_error_display_invalid_position() {
    let err = PortfolioError::InvalidPosition("negative balance".to_string());
    assert!(err.to_string().contains("negative balance"));
}

#[test]
fn test_error_display_scaling() {
    let err = PortfolioError::ScalingError("division by zero".to_string());
    assert!(err.to_string().contains("division by zero"));
}

#[test]
fn test_error_is_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<PortfolioError>();
}
```

**Implement:**
```rust
#[derive(Debug, thiserror::Error)]
pub enum PortfolioError {
    #[error("invalid position: {0}")]
    InvalidPosition(String),

    #[error("scaling error: {0}")]
    ScalingError(String),

    #[error("invalid delta: {0}")]
    InvalidDelta(String),

    #[error("calculation overflow: {0}")]
    Overflow(String),
}
```

**Run:** `cargo test -p portfolio`

---

## Step 2: Outcome Enum

### 2.1 Create types.rs with Outcome enum (TDD)

**Test first:**
```rust
#[test]
fn test_outcome_serialization() {
    let yes = Outcome::Yes;
    let json = serde_json::to_string(&yes).unwrap();
    assert_eq!(json, "\"Yes\"");

    let parsed: Outcome = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, Outcome::Yes);
}

#[test]
fn test_outcome_all_variants() {
    let outcomes = vec![Outcome::Yes, Outcome::No, Outcome::Other];
    for outcome in outcomes {
        let json = serde_json::to_string(&outcome).unwrap();
        let parsed: Outcome = serde_json::from_str(&json).unwrap();
        assert_eq!(outcome, parsed);
    }
}

#[test]
fn test_outcome_debug() {
    let outcome = Outcome::Yes;
    let debug = format!("{:?}", outcome);
    assert!(debug.contains("Yes"));
}

#[test]
fn test_outcome_clone_copy() {
    let outcome = Outcome::Yes;
    let cloned = outcome.clone();
    let copied = outcome;
    assert_eq!(outcome, cloned);
    assert_eq!(outcome, copied);
}
```

**Implement:**
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Yes,
    No,
    Other,
}
```

**Run:** `cargo test -p portfolio`

---

## Step 3: Position Type

### 3.1 Create Position struct (TDD)

**Test first:**
```rust
#[test]
fn test_position_creation() {
    let pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_123".to_string(),
        balance: Decimal::from(100),
        last_block: Some(12345678),
    };

    assert_eq!(pos.token_id, "token_123");
    assert_eq!(pos.balance, Decimal::from(100));
}

#[test]
fn test_position_serialization() {
    let pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_123".to_string(),
        balance: Decimal::from_str("100.5").unwrap(),
        last_block: Some(12345678),
    };

    let json = serde_json::to_string(&pos).unwrap();
    let parsed: Position = serde_json::from_str(&json).unwrap();

    assert_eq!(pos.token_id, parsed.token_id);
    assert_eq!(pos.balance, parsed.balance);
}

#[test]
fn test_position_zero_balance() {
    let pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_123".to_string(),
        balance: Decimal::ZERO,
        last_block: None,
    };

    assert!(pos.balance.is_zero());
    assert!(pos.last_block.is_none());
}

#[test]
fn test_position_clone() {
    let pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_123".to_string(),
        balance: Decimal::from(50),
        last_block: Some(100),
    };

    let cloned = pos.clone();
    assert_eq!(pos.token_id, cloned.token_id);
    assert_eq!(pos.balance, cloned.balance);
}
```

**Implement:**
```rust
use alloy::primitives::Address;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub owner_wallet: Address,
    pub token_id: String,
    pub balance: Decimal,
    pub last_block: Option<u64>,
}
```

**Run:** `cargo test -p portfolio`

---

## Step 4: PositionDelta Type

### 4.1 Create PositionDelta struct (TDD)

**Test first:**
```rust
#[test]
fn test_position_delta_positive() {
    let delta = PositionDelta {
        token_id: "token_123".to_string(),
        market_id: "market_456".to_string(),
        outcome: Outcome::Yes,
        amount_delta: Decimal::from_str("10.5").unwrap(),
    };

    assert!(delta.amount_delta.is_sign_positive());
    assert_eq!(delta.outcome, Outcome::Yes);
}

#[test]
fn test_position_delta_negative() {
    let delta = PositionDelta {
        token_id: "token_123".to_string(),
        market_id: "market_456".to_string(),
        outcome: Outcome::No,
        amount_delta: Decimal::from_str("-5.0").unwrap(),
    };

    assert!(delta.amount_delta.is_sign_negative());
}

#[test]
fn test_position_delta_serialization() {
    let delta = PositionDelta {
        token_id: "token_123".to_string(),
        market_id: "market_456".to_string(),
        outcome: Outcome::Yes,
        amount_delta: Decimal::from_str("10.5").unwrap(),
    };

    let json = serde_json::to_string(&delta).unwrap();
    assert!(json.contains("token_123"));
    assert!(json.contains("market_456"));
    assert!(json.contains("Yes"));

    let parsed: PositionDelta = serde_json::from_str(&json).unwrap();
    assert_eq!(delta.token_id, parsed.token_id);
    assert_eq!(delta.amount_delta, parsed.amount_delta);
}

#[test]
fn test_position_delta_is_buy_sell() {
    let buy_delta = PositionDelta {
        token_id: "t1".to_string(),
        market_id: "m1".to_string(),
        outcome: Outcome::Yes,
        amount_delta: Decimal::from(10),
    };

    let sell_delta = PositionDelta {
        token_id: "t1".to_string(),
        market_id: "m1".to_string(),
        outcome: Outcome::Yes,
        amount_delta: Decimal::from(-10),
    };

    assert!(buy_delta.is_buy());
    assert!(!buy_delta.is_sell());
    assert!(sell_delta.is_sell());
    assert!(!sell_delta.is_buy());
}
```

**Implement:**
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionDelta {
    pub token_id: String,
    pub market_id: String,
    pub outcome: Outcome,
    pub amount_delta: Decimal,
}

impl PositionDelta {
    /// Returns true if this delta represents a buy (positive amount)
    pub fn is_buy(&self) -> bool {
        self.amount_delta.is_sign_positive() && !self.amount_delta.is_zero()
    }

    /// Returns true if this delta represents a sell (negative amount)
    pub fn is_sell(&self) -> bool {
        self.amount_delta.is_sign_negative()
    }
}
```

**Run:** `cargo test -p portfolio`

---

## Step 5: Scaling Types

### 5.1 Create ScalingInputs and ScalingResult (TDD)

**Test first:**
```rust
#[test]
fn test_scaling_inputs_creation() {
    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::from(10000),
        leader_positions: vec![],
        follower_positions: vec![],
        min_trade_size: Decimal::from_str("0.1").unwrap(),
    };

    assert_eq!(inputs.follower_allocation_usdc, Decimal::from(1000));
    assert!(inputs.leader_positions.is_empty());
}

#[test]
fn test_scaling_result_creation() {
    let result = ScalingResult {
        scale: Decimal::from_str("0.1").unwrap(),
        target_deltas: vec![],
    };

    assert_eq!(result.scale, Decimal::from_str("0.1").unwrap());
    assert!(result.target_deltas.is_empty());
}

#[test]
fn test_scaling_inputs_with_positions() {
    let leader_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(100),
        last_block: Some(100),
    };

    let follower_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(10),
        last_block: Some(100),
    };

    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::from(10000),
        leader_positions: vec![leader_pos],
        follower_positions: vec![follower_pos],
        min_trade_size: Decimal::from_str("0.1").unwrap(),
    };

    assert_eq!(inputs.leader_positions.len(), 1);
    assert_eq!(inputs.follower_positions.len(), 1);
}
```

**Implement:**
```rust
#[derive(Debug, Clone)]
pub struct ScalingInputs {
    pub follower_allocation_usdc: Decimal,
    pub leader_reference_usdc: Decimal,
    pub leader_positions: Vec<Position>,
    pub follower_positions: Vec<Position>,
    pub min_trade_size: Decimal,
}

#[derive(Debug, Clone)]
pub struct ScalingResult {
    pub scale: Decimal,
    pub target_deltas: Vec<PositionDelta>,
}
```

**Run:** `cargo test -p portfolio`

---

## Step 6: Proportional Scaling Algorithm

### 6.1 Implement compute_proportional_scaling (TDD)

**Test first - Basic scaling:**
```rust
#[test]
fn test_scaling_basic_10_percent() {
    // Leader has 10000 USDC, follower has 1000 USDC = 10% scale
    // Leader has 100 tokens, follower should target 10 tokens
    let leader_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(100),
        last_block: Some(100),
    };

    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::from(10000),
        leader_positions: vec![leader_pos],
        follower_positions: vec![],  // Follower has no position
        min_trade_size: Decimal::from_str("0.1").unwrap(),
    };

    let result = compute_proportional_scaling(inputs).unwrap();

    assert_eq!(result.scale, Decimal::from_str("0.1").unwrap());
    assert_eq!(result.target_deltas.len(), 1);
    assert_eq!(result.target_deltas[0].amount_delta, Decimal::from(10));
}

#[test]
fn test_scaling_follower_has_partial_position() {
    // Leader: 100 tokens, Follower: 5 tokens, Scale: 10%
    // Target: 10 tokens, Delta: +5
    let leader_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(100),
        last_block: Some(100),
    };

    let follower_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(5),
        last_block: Some(100),
    };

    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::from(10000),
        leader_positions: vec![leader_pos],
        follower_positions: vec![follower_pos],
        min_trade_size: Decimal::from_str("0.1").unwrap(),
    };

    let result = compute_proportional_scaling(inputs).unwrap();

    assert_eq!(result.target_deltas.len(), 1);
    assert_eq!(result.target_deltas[0].amount_delta, Decimal::from(5));
}

#[test]
fn test_scaling_follower_over_target() {
    // Leader: 100 tokens, Follower: 15 tokens, Scale: 10%
    // Target: 10 tokens, Delta: -5 (sell)
    let leader_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(100),
        last_block: Some(100),
    };

    let follower_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(15),
        last_block: Some(100),
    };

    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::from(10000),
        leader_positions: vec![leader_pos],
        follower_positions: vec![follower_pos],
        min_trade_size: Decimal::from_str("0.1").unwrap(),
    };

    let result = compute_proportional_scaling(inputs).unwrap();

    assert_eq!(result.target_deltas.len(), 1);
    assert_eq!(result.target_deltas[0].amount_delta, Decimal::from(-5));
    assert!(result.target_deltas[0].is_sell());
}
```

**Test - Edge cases:**
```rust
#[test]
fn test_scaling_zero_leader_reference() {
    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::ZERO,
        leader_positions: vec![],
        follower_positions: vec![],
        min_trade_size: Decimal::from_str("0.1").unwrap(),
    };

    let result = compute_proportional_scaling(inputs);
    assert!(result.is_err());
}

#[test]
fn test_scaling_below_min_trade_size_ignored() {
    // Delta would be 0.05, but min_trade_size is 0.1
    let leader_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from_str("0.5").unwrap(),
        last_block: Some(100),
    };

    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::from(10000),
        leader_positions: vec![leader_pos],
        follower_positions: vec![],
        min_trade_size: Decimal::from_str("0.1").unwrap(),
    };

    let result = compute_proportional_scaling(inputs).unwrap();

    // Delta of 0.05 < min_trade_size of 0.1, should be ignored
    assert!(result.target_deltas.is_empty());
}

#[test]
fn test_scaling_cannot_sell_more_than_owned() {
    // Leader sold all, but follower can only sell what they have
    let follower_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(5),
        last_block: Some(100),
    };

    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::from(10000),
        leader_positions: vec![],  // Leader has no position (sold all)
        follower_positions: vec![follower_pos],
        min_trade_size: Decimal::from_str("0.1").unwrap(),
    };

    let result = compute_proportional_scaling(inputs).unwrap();

    // Follower should sell all 5, not more
    assert_eq!(result.target_deltas.len(), 1);
    assert_eq!(result.target_deltas[0].amount_delta, Decimal::from(-5));
}

#[test]
fn test_scaling_multiple_positions() {
    let leader_positions = vec![
        Position {
            owner_wallet: Address::ZERO,
            token_id: "token_1".to_string(),
            balance: Decimal::from(100),
            last_block: Some(100),
        },
        Position {
            owner_wallet: Address::ZERO,
            token_id: "token_2".to_string(),
            balance: Decimal::from(200),
            last_block: Some(100),
        },
    ];

    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::from(10000),
        leader_positions,
        follower_positions: vec![],
        min_trade_size: Decimal::from_str("0.1").unwrap(),
    };

    let result = compute_proportional_scaling(inputs).unwrap();

    assert_eq!(result.target_deltas.len(), 2);

    let delta_1 = result.target_deltas.iter().find(|d| d.token_id == "token_1").unwrap();
    let delta_2 = result.target_deltas.iter().find(|d| d.token_id == "token_2").unwrap();

    assert_eq!(delta_1.amount_delta, Decimal::from(10));  // 100 * 0.1
    assert_eq!(delta_2.amount_delta, Decimal::from(20));  // 200 * 0.1
}

#[test]
fn test_scaling_no_change_needed() {
    // Follower already at target
    let leader_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(100),
        last_block: Some(100),
    };

    let follower_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(10),  // Exactly at target (100 * 0.1)
        last_block: Some(100),
    };

    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::from(10000),
        leader_positions: vec![leader_pos],
        follower_positions: vec![follower_pos],
        min_trade_size: Decimal::from_str("0.1").unwrap(),
    };

    let result = compute_proportional_scaling(inputs).unwrap();

    // No delta needed
    assert!(result.target_deltas.is_empty());
}
```

**Implement:**
```rust
/// Compute proportional scaling for follower positions.
///
/// Algorithm:
/// 1. scale = follower_allocation / leader_reference (with epsilon guard)
/// 2. For each leader position:
///    - target = scale * leader_balance
///    - current = follower_balance for same token (or 0)
///    - delta = target - current
/// 3. Clamp: never sell more than follower owns
/// 4. Filter: ignore deltas below min_trade_size
pub fn compute_proportional_scaling(inputs: ScalingInputs) -> Result<ScalingResult, PortfolioError> {
    // Guard against division by zero
    if inputs.leader_reference_usdc.is_zero() {
        return Err(PortfolioError::ScalingError(
            "leader reference USDC cannot be zero".to_string()
        ));
    }

    // Compute scale factor
    let scale = inputs.follower_allocation_usdc / inputs.leader_reference_usdc;

    // Build a map of follower positions for quick lookup
    let follower_map: HashMap<String, Decimal> = inputs
        .follower_positions
        .iter()
        .map(|p| (p.token_id.clone(), p.balance))
        .collect();

    // Track all tokens (both leader and follower)
    let mut all_tokens: HashSet<String> = inputs
        .leader_positions
        .iter()
        .map(|p| p.token_id.clone())
        .collect();

    all_tokens.extend(inputs.follower_positions.iter().map(|p| p.token_id.clone()));

    // Build leader position map
    let leader_map: HashMap<String, &Position> = inputs
        .leader_positions
        .iter()
        .map(|p| (p.token_id.clone(), p))
        .collect();

    let mut target_deltas = Vec::new();

    for token_id in all_tokens {
        let leader_balance = leader_map
            .get(&token_id)
            .map(|p| p.balance)
            .unwrap_or(Decimal::ZERO);

        let follower_balance = follower_map
            .get(&token_id)
            .copied()
            .unwrap_or(Decimal::ZERO);

        // Compute target position
        let target_position = scale * leader_balance;

        // Compute desired delta
        let mut desired_delta = target_position - follower_balance;

        // Clamp: cannot sell more than follower owns
        if desired_delta < -follower_balance {
            desired_delta = -follower_balance;
        }

        // Filter: ignore if below min trade size
        if desired_delta.abs() < inputs.min_trade_size {
            continue;
        }

        // Get outcome from leader position (default to Other)
        let outcome = leader_map
            .get(&token_id)
            .map(|_| Outcome::Other)  // TODO: Get from market_tokens table
            .unwrap_or(Outcome::Other);

        // Get market_id from leader position (TODO: lookup from DB)
        let market_id = format!("market_{}", token_id);

        target_deltas.push(PositionDelta {
            token_id,
            market_id,
            outcome,
            amount_delta: desired_delta,
        });
    }

    Ok(ScalingResult {
        scale,
        target_deltas,
    })
}
```

**Run:** `cargo test -p portfolio`

---

## Step 7: Position Helpers

### 7.1 Add helper functions (TDD)

**Test first:**
```rust
#[test]
fn test_position_from_transfer_event() {
    use contracts::{TransferSingleEvent, Address as ContractAddress};

    let event = TransferSingleEvent {
        operator: ContractAddress::ZERO,
        from: ContractAddress::ZERO,
        to: ContractAddress::ZERO,
        token_id: "12345".to_string(),
        value: U256::from(1000000),
    };

    let pos = Position::from_transfer_event(&event, 100);

    assert_eq!(pos.token_id, "12345");
    assert_eq!(pos.balance, Decimal::from(1000000));
    assert_eq!(pos.last_block, Some(100));
}

#[test]
fn test_apply_delta_to_position() {
    let mut pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(100),
        last_block: Some(100),
    };

    let delta = PositionDelta {
        token_id: "token_1".to_string(),
        market_id: "market_1".to_string(),
        outcome: Outcome::Yes,
        amount_delta: Decimal::from(-30),
    };

    pos.apply_delta(&delta, 101).unwrap();

    assert_eq!(pos.balance, Decimal::from(70));
    assert_eq!(pos.last_block, Some(101));
}

#[test]
fn test_apply_delta_cannot_go_negative() {
    let mut pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(50),
        last_block: Some(100),
    };

    let delta = PositionDelta {
        token_id: "token_1".to_string(),
        market_id: "market_1".to_string(),
        outcome: Outcome::Yes,
        amount_delta: Decimal::from(-100),  // More than we have
    };

    let result = pos.apply_delta(&delta, 101);
    assert!(result.is_err());
}

#[test]
fn test_position_is_empty() {
    let zero_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::ZERO,
        last_block: None,
    };

    let non_zero_pos = Position {
        owner_wallet: Address::ZERO,
        token_id: "token_1".to_string(),
        balance: Decimal::from(1),
        last_block: None,
    };

    assert!(zero_pos.is_empty());
    assert!(!non_zero_pos.is_empty());
}
```

**Implement:**
```rust
impl Position {
    /// Check if position has zero balance
    pub fn is_empty(&self) -> bool {
        self.balance.is_zero()
    }

    /// Apply a delta to this position
    pub fn apply_delta(&mut self, delta: &PositionDelta, block: u64) -> Result<(), PortfolioError> {
        if delta.token_id != self.token_id {
            return Err(PortfolioError::InvalidDelta(
                format!("token_id mismatch: {} vs {}", delta.token_id, self.token_id)
            ));
        }

        let new_balance = self.balance + delta.amount_delta;

        if new_balance.is_sign_negative() {
            return Err(PortfolioError::InvalidDelta(
                format!("cannot reduce balance below zero: {} + {} = {}",
                    self.balance, delta.amount_delta, new_balance)
            ));
        }

        self.balance = new_balance;
        self.last_block = Some(block);
        Ok(())
    }
}
```

**Run:** `cargo test -p portfolio`

---

## Step 8: Integration with contracts crate

### 8.1 Create positions from ERC-1155 transfer events (TDD)

**Test first:**
```rust
#[test]
fn test_create_position_from_transfer_single() {
    use contracts::{TransferSingleEvent, TRANSFER_SINGLE_SIGNATURE};
    use alloy::primitives::U256;

    let event = TransferSingleEvent {
        operator: Address::ZERO,
        from: Address::ZERO,
        to: Address::ZERO,
        token_id: "123456789".to_string(),
        value: U256::from(5000000u64),  // 5 tokens with 6 decimals
    };

    let position = Position::from_transfer_single(&event, Address::ZERO, 12345678);

    assert_eq!(position.token_id, "123456789");
    assert_eq!(position.balance, Decimal::from(5000000u64));
    assert_eq!(position.last_block, Some(12345678));
}

#[test]
fn test_compute_delta_from_transfer_single() {
    use contracts::TransferSingleEvent;
    use alloy::primitives::U256;

    let event = TransferSingleEvent {
        operator: Address::ZERO,
        from: address!("1111111111111111111111111111111111111111"),
        to: address!("2222222222222222222222222222222222222222"),
        token_id: "123456789".to_string(),
        value: U256::from(1000000u64),
    };

    // For the 'from' address, delta is negative (they sent tokens)
    let delta_from = PositionDelta::from_transfer_single(&event, event.from);
    assert!(delta_from.amount_delta.is_sign_negative());
    assert_eq!(delta_from.amount_delta, Decimal::from(-1000000i64));

    // For the 'to' address, delta is positive (they received tokens)
    let delta_to = PositionDelta::from_transfer_single(&event, event.to);
    assert!(delta_to.amount_delta.is_sign_positive());
    assert_eq!(delta_to.amount_delta, Decimal::from(1000000u64));
}
```

**Implement:**
```rust
use contracts::TransferSingleEvent;

impl Position {
    /// Create a position from a TransferSingle event
    pub fn from_transfer_single(event: &TransferSingleEvent, owner: Address, block: u64) -> Self {
        Self {
            owner_wallet: owner,
            token_id: event.token_id.clone(),
            balance: Decimal::from_u128(event.value.to::<u128>()).unwrap_or(Decimal::ZERO),
            last_block: Some(block),
        }
    }
}

impl PositionDelta {
    /// Create a delta from a TransferSingle event for a specific wallet
    pub fn from_transfer_single(event: &TransferSingleEvent, wallet: Address) -> Self {
        let value = Decimal::from_u128(event.value.to::<u128>()).unwrap_or(Decimal::ZERO);

        let amount_delta = if wallet == event.to {
            value  // Receiving tokens
        } else if wallet == event.from {
            -value  // Sending tokens
        } else {
            Decimal::ZERO  // Not involved
        };

        Self {
            token_id: event.token_id.clone(),
            market_id: String::new(),  // TODO: Lookup from DB
            outcome: Outcome::Other,   // TODO: Lookup from DB
            amount_delta,
        }
    }
}
```

**Run:** `cargo test -p portfolio`

---

## Step 9: Integration Tests with chain crate

### 9.1 Fetch real positions from Polygon (TDD)

Create `tests/integration_chain.rs`:

```rust
//! Integration tests with chain crate and real Polygon RPC.
//! Run with: `cargo test -p portfolio --test integration_chain -- --ignored --nocapture`

use portfolio::{Position, PositionDelta, Outcome, ScalingInputs, compute_proportional_scaling};
use chain::{create_rpc_client, LogFilter, RpcClient, RpcClientExt};
use contracts::{parse_transfer_event, is_erc1155_transfer, TRANSFER_SINGLE_SIGNATURE};
use alloy::primitives::{address, Address};
use rust_decimal::Decimal;
use std::time::Duration;
use tokio::time::timeout;

/// Polymarket CTF Exchange contract
const POLYMARKET_CTF: Address = address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E");

/// Test timeout
const RPC_TIMEOUT: Duration = Duration::from_secs(30);

#[tokio::test]
#[ignore] // Requires network
async fn test_fetch_and_compute_positions() {
    let client = timeout(RPC_TIMEOUT, create_rpc_client("https://polygon-rpc.com"))
        .await
        .expect("connection timeout")
        .expect("failed to create client");

    let current_block = timeout(RPC_TIMEOUT, client.get_block_number())
        .await
        .expect("timeout")
        .expect("failed to get block");

    // Get recent ERC-1155 transfers
    let logs = timeout(
        RPC_TIMEOUT,
        client.get_erc1155_transfers(POLYMARKET_CTF, current_block - 10, current_block),
    )
    .await
    .expect("timeout")
    .expect("failed to get logs");

    println!("Found {} transfer logs", logs.len());

    // Parse transfers and create positions
    let mut positions: Vec<Position> = Vec::new();

    for log in logs.iter().take(5) {
        if is_erc1155_transfer(&log.inner) {
            let events = parse_transfer_event(&log.inner).expect("failed to parse");

            for event in events {
                println!("Transfer: {} tokens of {}", event.value, event.token_id);

                let pos = Position::from_transfer_single(
                    &event,
                    event.to,
                    log.block_number.unwrap_or(0),
                );
                positions.push(pos);
            }
        }
    }

    println!("Created {} positions", positions.len());
}

#[tokio::test]
#[ignore] // Requires network
async fn test_scaling_with_real_positions() {
    let client = timeout(RPC_TIMEOUT, create_rpc_client("https://polygon-rpc.com"))
        .await
        .expect("connection timeout")
        .expect("failed to create client");

    let current_block = timeout(RPC_TIMEOUT, client.get_block_number())
        .await
        .expect("timeout")
        .expect("failed to get block");

    // Get recent ERC-1155 transfers
    let logs = timeout(
        RPC_TIMEOUT,
        client.get_erc1155_transfers(POLYMARKET_CTF, current_block - 10, current_block),
    )
    .await
    .expect("timeout")
    .expect("failed to get logs");

    if logs.is_empty() {
        println!("No logs found, skipping test");
        return;
    }

    // Parse first transfer and create a "leader" position
    let events = parse_transfer_event(&logs[0].inner).expect("failed to parse");
    if events.is_empty() {
        println!("No events parsed, skipping test");
        return;
    }

    let leader_pos = Position::from_transfer_single(
        &events[0],
        events[0].to,
        logs[0].block_number.unwrap_or(0),
    );

    println!("Leader position: {} of token {}", leader_pos.balance, leader_pos.token_id);

    // Compute scaling with 10% allocation
    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::from(10000),
        leader_positions: vec![leader_pos.clone()],
        follower_positions: vec![],
        min_trade_size: Decimal::from(1),
    };

    let result = compute_proportional_scaling(inputs).expect("scaling failed");

    println!("Scale factor: {}", result.scale);
    for delta in &result.target_deltas {
        println!("  Delta: {} {} tokens",
            if delta.is_buy() { "BUY" } else { "SELL" },
            delta.amount_delta.abs()
        );
    }

    // Verify scale is 10%
    assert_eq!(result.scale, Decimal::from_str("0.1").unwrap());
}
```

**Run:** `cargo test -p portfolio --test integration_chain -- --ignored --nocapture`

---

## Step 10: Re-exports & Documentation

### 10.1 Update lib.rs

```rust
//! # Portfolio Crate
//!
//! Position types, delta calculations, and proportional scaling for copy trading.
//!
//! ## Example
//!
//! ```rust
//! use portfolio::{Position, ScalingInputs, compute_proportional_scaling, Outcome};
//! use rust_decimal::Decimal;
//! use alloy::primitives::Address;
//!
//! // Create leader positions
//! let leader_pos = Position {
//!     owner_wallet: Address::ZERO,
//!     token_id: "token_123".to_string(),
//!     balance: Decimal::from(100),
//!     last_block: Some(12345678),
//! };
//!
//! // Compute follower targets at 10% scale
//! let inputs = ScalingInputs {
//!     follower_allocation_usdc: Decimal::from(1000),
//!     leader_reference_usdc: Decimal::from(10000),
//!     leader_positions: vec![leader_pos],
//!     follower_positions: vec![],
//!     min_trade_size: Decimal::from_str("0.1").unwrap(),
//! };
//!
//! let result = compute_proportional_scaling(inputs).unwrap();
//! println!("Scale: {}", result.scale);  // 0.1
//! ```

mod error;
mod scaling;
mod types;

pub use error::PortfolioError;
pub use scaling::{compute_proportional_scaling, ScalingInputs, ScalingResult};
pub use types::{Outcome, Position, PositionDelta};

// Re-export commonly used types
pub use alloy::primitives::Address;
pub use rust_decimal::Decimal;
```

### 10.2 Final test - public API

```rust
#[test]
fn test_public_api_accessible() {
    use portfolio::{
        PortfolioError, Position, PositionDelta, Outcome,
        ScalingInputs, ScalingResult, compute_proportional_scaling,
        Address, Decimal,
    };

    // Verify types can be created
    let _ = Outcome::Yes;
    let _ = Position {
        owner_wallet: Address::ZERO,
        token_id: "test".to_string(),
        balance: Decimal::ZERO,
        last_block: None,
    };
}
```

**Run:** `cargo test -p portfolio`

---

## File Structure (Final)

```
crates/portfolio/
├── Cargo.toml
├── IMPLEMENTATION_PLAN.md
├── src/
│   ├── lib.rs          # Re-exports, crate docs
│   ├── error.rs        # PortfolioError enum
│   ├── types.rs        # Outcome, Position, PositionDelta
│   └── scaling.rs      # ScalingInputs, ScalingResult, compute_proportional_scaling
└── tests/
    └── integration_chain.rs  # Integration tests with chain crate
```

---

## Checklist

- [x] Step 1: Error types (`PortfolioError`)
- [x] Step 2: Outcome enum
- [x] Step 3: Position type
- [x] Step 4: PositionDelta type
- [x] Step 5: Scaling types (ScalingInputs, ScalingResult)
- [x] Step 6: Proportional scaling algorithm
- [x] Step 7: Position helpers (is_empty, apply_delta)
- [x] Step 8: Integration with contracts crate
- [x] Step 9: Integration tests with chain crate
- [x] Step 10: Re-exports & documentation

---

## Dependencies

```toml
[package]
name = "portfolio"
version.workspace = true
edition.workspace = true

[dependencies]
serde = { workspace = true }
serde_json = { workspace = true }
thiserror = { workspace = true }
rust_decimal = { workspace = true }
alloy = { workspace = true }

# Internal dependencies
contracts = { path = "../contracts" }

[dev-dependencies]
tokio = { workspace = true }
chain = { path = "../chain" }
```

---

## Commands

```bash
# Run unit tests only (fast, no network)
cargo test -p portfolio

# Run specific test
cargo test -p portfolio test_scaling_basic

# Run with output
cargo test -p portfolio -- --nocapture

# Run ALL tests including integration tests (requires network)
cargo test -p portfolio -- --include-ignored --nocapture

# Run only integration tests
cargo test -p portfolio --test integration_chain -- --ignored --nocapture

# Check compilation
cargo check -p portfolio

# Run clippy
cargo clippy -p portfolio
```

---

## Notes

- **Decimal precision**: Use `rust_decimal` for all financial calculations (never f64)
- **Token IDs**: Stored as strings since Polymarket uses large numbers
- **Market lookup**: Token → Market mapping will come from DB (not in this crate)
- **Outcome lookup**: Outcome for a token will come from `market_tokens` table
- **Integration with chain**: Position creation from on-chain events
- **Scaling algorithm**: Follows PLAN.md section 8.1 exactly
