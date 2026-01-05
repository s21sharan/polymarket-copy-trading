# Contracts Crate Implementation Plan

## Overview
ERC-1155 contract types, event parsing, and address utilities for Polymarket copy trading.

## TDD Approach
For each step:
1. **RED**: Write failing test first
2. **GREEN**: Implement minimal code to pass
3. **REFACTOR**: Clean up, run tests again

---

## Step 1: Project Setup & Error Types

### 1.1 Update Cargo.toml dependencies
Add required dependencies: `alloy`, `serde`, `thiserror`

### 1.2 Create error.rs (TDD)

**Test first:**
```rust
#[test]
fn test_error_display() {
    let err = ContractError::InvalidAddress("0xinvalid".to_string());
    assert!(err.to_string().contains("0xinvalid"));
}
```

**Implement:**
- `ContractError::InvalidAddress(String)`
- `ContractError::InvalidLog(String)`
- `ContractError::ParseError(String)`

**Run:** `cargo test`

---

## Step 2: Address Types & Utilities

### 2.1 Create types.rs (TDD)

**Test first:**
```rust
#[test]
fn test_normalize_address_valid() {
    let addr = normalize_address("0x1234567890123456789012345678901234567890").unwrap();
    assert_eq!(format!("{:?}", addr).to_lowercase().contains("1234567890"));
}

#[test]
fn test_normalize_address_lowercase() {
    let addr1 = normalize_address("0xABCDEF1234567890123456789012345678901234").unwrap();
    let addr2 = normalize_address("0xabcdef1234567890123456789012345678901234").unwrap();
    assert_eq!(addr1, addr2);
}

#[test]
fn test_normalize_address_invalid() {
    let result = normalize_address("0xinvalid");
    assert!(result.is_err());
}

#[test]
fn test_normalize_address_no_prefix() {
    let result = normalize_address("1234567890123456789012345678901234567890");
    assert!(result.is_ok()); // Should handle addresses without 0x prefix
}
```

**Implement:**
- `pub type Address = alloy::primitives::Address;`
- `pub type TokenId = String;`
- `pub fn normalize_address(addr: &str) -> Result<Address, ContractError>`

**Run:** `cargo test`

---

## Step 3: ERC-1155 Event Types

### 3.1 Create events.rs (TDD)

**Test first:**
```rust
#[test]
fn test_transfer_event_serialization() {
    let event = TransferSingleEvent {
        operator: Address::ZERO,
        from: Address::ZERO,
        to: Address::ZERO,
        token_id: "12345".to_string(),
        value: U256::from(1000000),
    };

    let json = serde_json::to_string(&event).unwrap();
    let parsed: TransferSingleEvent = serde_json::from_str(&json).unwrap();

    assert_eq!(parsed.token_id, "12345");
}

#[test]
fn test_transfer_event_debug() {
    let event = TransferSingleEvent {
        operator: Address::ZERO,
        from: Address::ZERO,
        to: Address::ZERO,
        token_id: "12345".to_string(),
        value: U256::from(1000000),
    };

    let debug = format!("{:?}", event);
    assert!(debug.contains("12345"));
}
```

**Implement:**
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferSingleEvent {
    pub operator: Address,
    pub from: Address,
    pub to: Address,
    pub token_id: TokenId,
    pub value: U256,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferBatchEvent {
    pub operator: Address,
    pub from: Address,
    pub to: Address,
    pub token_ids: Vec<TokenId>,
    pub values: Vec<U256>,
}
```

**Run:** `cargo test`

---

## Step 4: Event Signature Constants

### 4.1 Add ERC-1155 event signatures (TDD)

**Test first:**
```rust
#[test]
fn test_transfer_single_signature() {
    // keccak256("TransferSingle(address,address,address,uint256,uint256)")
    assert_eq!(
        TRANSFER_SINGLE_SIGNATURE.to_string(),
        "0xc3d58168c5ae7397731d063d5bbf3d657854427343f4c083240f7aacaa2d0f62"
    );
}

#[test]
fn test_transfer_batch_signature() {
    // keccak256("TransferBatch(address,address,address,uint256[],uint256[])")
    assert_eq!(
        TRANSFER_BATCH_SIGNATURE.to_string(),
        "0x4a39dc06d4c0dbc64b70af90fd698a233a518aa5d07e595d983b8c0526c8f7fb"
    );
}
```

**Implement:**
- `pub const TRANSFER_SINGLE_SIGNATURE: B256 = ...`
- `pub const TRANSFER_BATCH_SIGNATURE: B256 = ...`

**Run:** `cargo test`

---

## Step 5: Log Detection

### 5.1 Create parser.rs - detection functions (TDD)

**Test first:**
```rust
#[test]
fn test_is_transfer_single_valid() {
    let log = create_mock_transfer_single_log();
    assert!(is_transfer_single(&log));
    assert!(!is_transfer_batch(&log));
}

#[test]
fn test_is_transfer_batch_valid() {
    let log = create_mock_transfer_batch_log();
    assert!(is_transfer_batch(&log));
    assert!(!is_transfer_single(&log));
}

#[test]
fn test_is_erc1155_transfer() {
    let single_log = create_mock_transfer_single_log();
    let batch_log = create_mock_transfer_batch_log();
    let other_log = create_mock_other_log();

    assert!(is_erc1155_transfer(&single_log));
    assert!(is_erc1155_transfer(&batch_log));
    assert!(!is_erc1155_transfer(&other_log));
}
```

**Implement:**
- `pub fn is_transfer_single(log: &Log) -> bool`
- `pub fn is_transfer_batch(log: &Log) -> bool`
- `pub fn is_erc1155_transfer(log: &Log) -> bool`

**Run:** `cargo test`

---

## Step 6: Event Parsing

### 6.1 Parse TransferSingle events (TDD)

**Test first:**
```rust
#[test]
fn test_parse_transfer_single_success() {
    let log = create_mock_transfer_single_log();
    let event = parse_transfer_single(&log).unwrap();

    assert_eq!(event.token_id, "expected_token_id");
    assert_eq!(event.value, U256::from(1000000));
}

#[test]
fn test_parse_transfer_single_invalid_log() {
    let log = create_mock_other_log();
    let result = parse_transfer_single(&log);

    assert!(result.is_err());
}
```

**Implement:**
- `pub fn parse_transfer_single(log: &Log) -> Result<TransferSingleEvent, ContractError>`

**Run:** `cargo test`

### 6.2 Parse TransferBatch events (TDD)

**Test first:**
```rust
#[test]
fn test_parse_transfer_batch_success() {
    let log = create_mock_transfer_batch_log();
    let event = parse_transfer_batch(&log).unwrap();

    assert_eq!(event.token_ids.len(), 2);
    assert_eq!(event.values.len(), 2);
}
```

**Implement:**
- `pub fn parse_transfer_batch(log: &Log) -> Result<TransferBatchEvent, ContractError>`

**Run:** `cargo test`

### 6.3 Unified parse function (TDD)

**Test first:**
```rust
#[test]
fn test_parse_transfer_event_single() {
    let log = create_mock_transfer_single_log();
    let events = parse_transfer_event(&log).unwrap();

    assert_eq!(events.len(), 1);
}

#[test]
fn test_parse_transfer_event_batch() {
    let log = create_mock_transfer_batch_log();
    let events = parse_transfer_event(&log).unwrap();

    assert_eq!(events.len(), 2); // Batch with 2 tokens
}
```

**Implement:**
- `pub fn parse_transfer_event(log: &Log) -> Result<Vec<TransferSingleEvent>, ContractError>`
- Batch events get flattened into individual TransferSingleEvent items

**Run:** `cargo test`

---

## Step 7: Integration Test with Real Data

### 7.1 Test with real Polygon log data

**Test:**
```rust
#[test]
fn test_parse_real_polymarket_transfer() {
    // Real log data from Polymarket ERC-1155 contract
    // Contract: 0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E (Polymarket CTF)
    let raw_log_data = hex::decode("...real log data...").unwrap();

    let log = Log {
        address: address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E"),
        topics: vec![...],
        data: Bytes::from(raw_log_data),
        ..Default::default()
    };

    let events = parse_transfer_event(&log).unwrap();
    assert!(!events.is_empty());
}
```

---

## Step 8: Re-exports & Documentation

### 8.1 Update lib.rs

```rust
//! # Contracts Crate
//!
//! ERC-1155 contract types and event parsing for Polymarket copy trading.

mod error;
mod events;
mod parser;
mod types;

pub use error::ContractError;
pub use events::{TransferSingleEvent, TransferBatchEvent, TRANSFER_SINGLE_SIGNATURE, TRANSFER_BATCH_SIGNATURE};
pub use parser::{parse_transfer_event, parse_transfer_single, parse_transfer_batch, is_erc1155_transfer};
pub use types::{Address, TokenId, normalize_address};

// Re-export commonly used alloy types
pub use alloy::primitives::{U256, B256, Bytes};
```

### 8.2 Final test - public API

**Test:**
```rust
#[test]
fn test_public_api() {
    // Verify all public items are accessible
    use contracts::{
        Address, TokenId, U256,
        TransferSingleEvent,
        parse_transfer_event, is_erc1155_transfer, normalize_address,
        ContractError,
    };
}
```

**Run:** `cargo test`

---

## File Structure (Final)

```
crates/contracts/
├── Cargo.toml
├── IMPLEMENTATION_PLAN.md
└── src/
    ├── lib.rs          # Re-exports, crate docs
    ├── error.rs        # ContractError enum
    ├── types.rs        # Address, TokenId, normalize_address()
    ├── events.rs       # TransferSingleEvent, TransferBatchEvent, signatures
    └── parser.rs       # parse_*, is_* functions
```

---

## Checklist

- [x] Step 1: Error types
- [x] Step 2: Address types & normalize_address()
- [x] Step 3: Event structs with serde
- [x] Step 4: Event signatures
- [x] Step 5: Log detection (is_* functions)
- [x] Step 6: Event parsing
- [x] Step 7: Integration test with real data
- [x] Step 8: Re-exports & docs

---

## Commands

```bash
# Run all tests
cargo test -p contracts

# Run specific test
cargo test -p contracts test_normalize_address

# Run with output
cargo test -p contracts -- --nocapture

# Check compilation
cargo check -p contracts
```
