//! # Contracts Crate
//!
//! ERC-1155 contract types and event parsing for Polymarket copy trading.

mod error;
mod events;
mod parser;
mod types;

pub use error::ContractError;
pub use events::{
    TransferBatchEvent, TransferSingleEvent, TRANSFER_BATCH_SIGNATURE, TRANSFER_SINGLE_SIGNATURE,
};
pub use parser::{
    is_erc1155_transfer, is_transfer_batch, is_transfer_single, parse_transfer_batch,
    parse_transfer_event, parse_transfer_single,
};
pub use types::{normalize_address, Address, TokenId};

// Re-export commonly used alloy types
pub use alloy::primitives::{Bytes, Log, B256, U256};
