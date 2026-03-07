//! Position sources for the Reconciler service.
//!
//! This module provides different sources for fetching position data:
//! - `DatabasePositionSource`: Reads expected positions from Postgres
//! - `DataApiPositionSource`: Reads actual positions from the Polymarket Data API (free)
//! - `OnchainPositionSource`: Reads actual positions from Polygon RPC (legacy, costly)
//! - `MockOnchainSource`: Mock source for testing

mod data_api;
mod database;
mod onchain;

pub use data_api::DataApiPositionSource;
pub use database::DatabasePositionSource;
pub use onchain::{MockOnchainSource, OnchainPositionSource};

use async_trait::async_trait;
use rust_decimal::Decimal;

use crate::error::Result;
use crate::types::PositionWithMarket;

/// Trait for fetching positions from a data source.
#[async_trait]
pub trait PositionSource: Send + Sync {
    /// Get all positions for a wallet address.
    async fn get_positions(&self, wallet_addr: &str) -> Result<Vec<PositionWithMarket>>;

    /// Get the balance for a specific token.
    async fn get_balance(&self, wallet_addr: &str, token_id: &str) -> Result<Decimal>;
}
