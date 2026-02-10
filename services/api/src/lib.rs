//! API service library.

pub mod clob_auth;
pub mod config;
pub mod db;
pub mod error;
pub mod handlers;
pub mod onchain_tx;
pub mod onchain_verification;
pub mod types;

pub use config::Config;
pub use error::{ApiError, Result};

