//! Order Router service library.

pub mod clob_client;
pub mod config;
pub mod db;
pub mod error;
pub mod fee_settlement;
pub mod fill_poller;
pub mod fill_processor;
pub mod mock_fill_simulator;
pub mod order_processor;
pub mod partial_fill_retry;
pub mod redis_ops;
pub mod typed_data_builder;
pub mod types;

pub use error::{Result, OrderRouterError};
pub use types::OrderIntentV1;

