//! Configuration for the API service.

use std::env;

use crate::error::{ApiError, Result};

/// Default API port.
pub const DEFAULT_PORT: u16 = 3000;

/// Default API host.
pub const DEFAULT_HOST: &str = "0.0.0.0";

/// Configuration for the API service.
#[derive(Debug, Clone)]
pub struct Config {
    /// Postgres connection string.
    pub database_url: String,

    /// Redis connection string (optional, for test order endpoint).
    pub redis_url: Option<String>,

    /// API server host.
    pub host: String,

    /// API server port.
    pub port: u16,
}

impl Config {
    /// Load configuration from environment variables.
    ///
    /// Required environment variables:
    /// - `DATABASE_URL`: Postgres connection string
    ///
    /// Optional environment variables:
    /// - `API_HOST`: Server host (default: "0.0.0.0")
    /// - `API_PORT`: Server port (default: 3000)
    /// - `REDIS_URL`: Redis connection string (for test order endpoint)
    pub fn from_env() -> Result<Self> {
        let mut database_url = env::var("DATABASE_URL")
            .map_err(|_| ApiError::Config("DATABASE_URL is required".to_string()))?;

        // Replace PgBouncer port (6543) with direct Postgres port (5432)
        // PgBouncer transaction mode doesn't support prepared statements,
        // but sqlx uses prepared statements by default, so we need direct connection
        if database_url.contains(":6543") {
            database_url = database_url.replace(":6543", ":5432");
        }

        let redis_url = env::var("REDIS_URL").ok();

        let host = env::var("API_HOST").unwrap_or_else(|_| DEFAULT_HOST.to_string());

        let port = env::var("API_PORT")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_PORT);

        Ok(Self {
            database_url,
            redis_url,
            host,
            port,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_port() {
        assert_eq!(DEFAULT_PORT, 3000);
    }

    #[test]
    fn test_default_host() {
        assert_eq!(DEFAULT_HOST, "0.0.0.0");
    }
}

