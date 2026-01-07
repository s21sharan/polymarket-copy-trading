//! Execution Engine Service
//!
//! Consumes `RebalancePlanV1` messages from the `portfolio.rebalance_plan.v1` Redis stream,
//! performs risk checks, and emits `OrderIntentV1` messages to the `execution.order_intent.v1` stream.

pub mod config;
pub mod consumer;
pub mod db;
pub mod error;
pub mod order_intent_generator;
pub mod redis_ops;
pub mod risk_checker;
pub mod types;

// Re-export commonly used types
pub use config::Config;
pub use error::{ExecutionEngineError, Result};

