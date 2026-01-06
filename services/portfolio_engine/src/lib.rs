//! Portfolio Engine Service
//!
//! Consumes `LeaderDeltaV1` messages from the `leader.delta.v1` Redis stream,
//! computes proportional scaling for all active followers, and emits
//! `RebalancePlanV1` messages to the `portfolio.rebalance_plan.v1` stream.
//!
//! ## Architecture
//!
//! ```text
//! Redis Stream (leader.delta.v1)
//!     ↓ XREADGROUP
//! Portfolio Engine (this service)
//!     ↓ compute proportional scaling
//!     ↓ for each active follower
//! Redis Stream (portfolio.rebalance_plan.v1)
//!     ↓
//! Execution Engine (downstream consumer)
//! ```
//!
//! ## Features
//!
//! - **Consumer group processing**: Uses XREADGROUP for reliable at-least-once delivery
//! - **Proportional scaling**: Uses the `portfolio` crate's scaling algorithm
//! - **Deduplication**: Checks for existing plans before creating new ones
//! - **Multi-follower support**: Processes all active relationships for each leader
//! - **Graceful shutdown**: Handles SIGTERM/SIGINT signals

pub mod config;
pub mod consumer;
pub mod db;
pub mod error;
pub mod planner;
pub mod redis_ops;
pub mod types;

// Re-export commonly used types
pub use config::Config;
pub use error::{PortfolioEngineError, Result};
pub use types::{LeaderDeltaV1, PlanReason, RebalancePlanV1, TargetPositionItem};
