//! # Portfolio Crate
//!
//! Position types, delta calculations, and proportional scaling for copy trading.
//!
//! This crate provides the core portfolio management types and algorithms used
//! in the Polymarket copy trading system.
//!
//! ## Key Types
//!
//! - [`Position`] - Represents a wallet's token holdings
//! - [`PositionDelta`] - Represents a change in position (buy/sell)
//! - [`Outcome`] - Market outcome type (Yes/No/Other)
//! - [`ScalingInputs`] / [`ScalingResult`] - Proportional scaling algorithm
//!
//! ## Proportional Scaling Algorithm
//!
//! The core algorithm computes target positions for a follower based on a leader's
//! positions and a scale factor:
//!
//! ```text
//! scale = follower_allocation / leader_reference_bankroll
//! target_position[i] = scale * leader_position[i]
//! desired_delta[i] = target_position[i] - current_follower_position[i]
//! ```
//!
//! ## Integration with Contracts
//!
//! This crate integrates with the `contracts` crate to convert ERC-1155 transfer
//! events into position deltas:
//!
//! ```ignore
//! use contracts::parse_transfer_single;
//! use portfolio::{delta_from_transfer_single, Position};
//!
//! // Parse a log into a transfer event
//! let event = parse_transfer_single(&log)?;
//!
//! // Convert to a position delta for a specific wallet
//! if let Some(delta) = delta_from_transfer_single(&event, wallet) {
//!     // Apply delta to position
//!     let new_position = position.apply_delta(delta.amount_delta, block_number);
//! }
//! ```
//!
//! ## Example: Computing Scaling Deltas
//!
//! ```
//! use portfolio::{compute_proportional_scaling, Position, ScalingInputs};
//! use rust_decimal::Decimal;
//! use std::str::FromStr;
//! use alloy::primitives::Address;
//!
//! // Leader has 100 tokens, follower has 1000 USDC vs leader's 10000 USDC (10% scale)
//! let leader_positions = vec![
//!     Position::new(Address::ZERO, "token_a".to_string(), Decimal::from(100)),
//! ];
//!
//! let inputs = ScalingInputs {
//!     follower_allocation_usdc: Decimal::from(1000),
//!     leader_reference_usdc: Decimal::from(10000),
//!     leader_positions,
//!     follower_positions: vec![],
//!     min_trade_size: Decimal::from_str("0.1").unwrap(),
//! };
//!
//! let result = compute_proportional_scaling(inputs).unwrap();
//! assert_eq!(result.scale, Decimal::from_str("0.1").unwrap());
//! // Follower should buy 10 tokens (100 * 0.1)
//! assert_eq!(result.target_deltas[0].amount_delta, Decimal::from(10));
//! ```

mod convert;
mod error;
mod scaling;
mod types;

// Conversion utilities from contracts crate types
pub use convert::{
    delta_from_transfer_single, deltas_from_transfer_batch, position_from_transfer_single,
    u256_to_decimal,
};

// Error types
pub use error::PortfolioError;

// Scaling algorithm
pub use scaling::{compute_proportional_scaling, ScalingInputs, ScalingResult};

// Core types
pub use types::{Outcome, Position, PositionDelta};

// Re-export commonly used types from dependencies
pub use alloy::primitives::{Address, U256};
pub use rust_decimal::Decimal;
