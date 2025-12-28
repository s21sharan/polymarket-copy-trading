//! # Contracts Crate
//!
//! ERC-1155 contract types and event parsing for Polymarket copy trading.

mod error;
mod events;
mod types;

pub use error::ContractError;
pub use events::{
    TransferBatchEvent, TransferSingleEvent, TRANSFER_BATCH_SIGNATURE, TRANSFER_SINGLE_SIGNATURE,
};
pub use types::{normalize_address, Address, TokenId};

// Re-export commonly used alloy types
pub use alloy::primitives::{Bytes, U256, B256};
