//! # Contracts Crate
//!
//! ERC-1155 contract types and event parsing for Polymarket copy trading.

mod error;
mod types;

pub use error::ContractError;
pub use types::{normalize_address, Address, TokenId};
