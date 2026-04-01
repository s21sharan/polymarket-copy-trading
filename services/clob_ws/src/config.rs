//! Configuration for CLOB WS service.

use clob::WsConfig;
use std::env;

/// Service configuration loaded from environment variables.
#[derive(Debug, Clone)]
pub struct Config {
    /// WebSocket configuration.
    pub ws_config: WsConfig,
    /// Redis connection URL.
    pub redis_url: String,
    /// Database connection URL.
    pub database_url: String,
}

impl Config {
    /// Load configuration from environment variables.
    pub fn from_env() -> Result<Self, String> {
        let ws_url = env::var("CLOB_WS_URL")
            .unwrap_or_else(|_| "wss://ws-subscriptions-clob.polymarket.com/ws/market".to_string());
        
        let ping_interval = env::var("PING_INTERVAL_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(30);
        
        let reconnect_delay = env::var("RECONNECT_DELAY_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(5);

        let ws_config = WsConfig::with_url(ws_url)
            .ping_interval(ping_interval)
            .reconnect_delay(reconnect_delay);

        let redis_url = env::var("REDIS_URL")
            .map_err(|_| "REDIS_URL environment variable is required")?;

        let mut database_url = env::var("DATABASE_URL")
            .map_err(|_| "DATABASE_URL environment variable is required")?;
        if database_url.contains(":6543") {
            database_url = database_url.replace(":6543", ":5432");
        }

        Ok(Config {
            ws_config,
            redis_url,
            database_url,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::sync::Mutex;

    // Serialize env-mutating tests to avoid race conditions with parallel test execution.
    static ENV_MUTEX: Mutex<()> = Mutex::new(());

    // ==================== Configuration Loading Tests ====================

    #[test]
    fn test_config_from_env_with_defaults() {
        let _guard = ENV_MUTEX.lock().unwrap();
        // Save original values
        let original_ws_url = env::var("CLOB_WS_URL").ok();
        let original_ping = env::var("PING_INTERVAL_SECS").ok();
        let original_delay = env::var("RECONNECT_DELAY_SECS").ok();
        let original_redis = env::var("REDIS_URL").ok();
        let original_db = env::var("DATABASE_URL").ok();

        // Set required vars
        unsafe {
            env::set_var("REDIS_URL", "redis://127.0.0.1:6379");
            env::set_var("DATABASE_URL", "postgresql://localhost/test");

            // Remove optional vars to test defaults
            env::remove_var("CLOB_WS_URL");
            env::remove_var("PING_INTERVAL_SECS");
            env::remove_var("RECONNECT_DELAY_SECS");
        }

        let config = Config::from_env();
        assert!(config.is_ok());
        let config = config.unwrap();
        
        // Check defaults
        assert!(config.ws_config.url.contains("polymarket.com"));
        assert_eq!(config.ws_config.ping_interval_secs, 30);
        assert_eq!(config.ws_config.reconnect_delay_secs, 5);
        assert_eq!(config.redis_url, "redis://127.0.0.1:6379");
        assert_eq!(config.database_url, "postgresql://localhost/test");

        // Restore original values
        unsafe {
            if let Some(val) = original_ws_url {
                env::set_var("CLOB_WS_URL", val);
            }
            if let Some(val) = original_ping {
                env::set_var("PING_INTERVAL_SECS", val);
            }
            if let Some(val) = original_delay {
                env::set_var("RECONNECT_DELAY_SECS", val);
            }
            if let Some(val) = original_redis {
                env::set_var("REDIS_URL", val);
            }
            if let Some(val) = original_db {
                env::set_var("DATABASE_URL", val);
            }
        }
    }

    #[test]
    fn test_config_from_env_with_custom_values() {
        let _guard = ENV_MUTEX.lock().unwrap();
        // Save original values
        let original_ws_url = env::var("CLOB_WS_URL").ok();
        let original_ping = env::var("PING_INTERVAL_SECS").ok();
        let original_delay = env::var("RECONNECT_DELAY_SECS").ok();
        let original_redis = env::var("REDIS_URL").ok();
        let original_db = env::var("DATABASE_URL").ok();

        // Set custom values
        unsafe {
            env::set_var("CLOB_WS_URL", "wss://test.example.com/ws");
            env::set_var("PING_INTERVAL_SECS", "60");
            env::set_var("RECONNECT_DELAY_SECS", "10");
            env::set_var("REDIS_URL", "redis://test:6379");
            env::set_var("DATABASE_URL", "postgresql://test:5432/db");
        }

        let config = Config::from_env();
        assert!(config.is_ok());
        let config = config.unwrap();
        
        assert_eq!(config.ws_config.url, "wss://test.example.com/ws");
        assert_eq!(config.ws_config.ping_interval_secs, 60);
        assert_eq!(config.ws_config.reconnect_delay_secs, 10);
        assert_eq!(config.redis_url, "redis://test:6379");
        assert_eq!(config.database_url, "postgresql://test:5432/db");

        // Restore original values
        unsafe {
            if let Some(val) = original_ws_url {
                env::set_var("CLOB_WS_URL", val);
            } else {
                env::remove_var("CLOB_WS_URL");
            }
            if let Some(val) = original_ping {
                env::set_var("PING_INTERVAL_SECS", val);
            } else {
                env::remove_var("PING_INTERVAL_SECS");
            }
            if let Some(val) = original_delay {
                env::set_var("RECONNECT_DELAY_SECS", val);
            } else {
                env::remove_var("RECONNECT_DELAY_SECS");
            }
            if let Some(val) = original_redis {
                env::set_var("REDIS_URL", val);
            }
            if let Some(val) = original_db {
                env::set_var("DATABASE_URL", val);
            }
        }
    }

    #[test]
    fn test_config_from_env_missing_required() {
        let _guard = ENV_MUTEX.lock().unwrap();
        // Save original values
        let original_redis = env::var("REDIS_URL").ok();
        let original_db = env::var("DATABASE_URL").ok();

        // Remove required vars
        unsafe {
            env::remove_var("REDIS_URL");
            env::remove_var("DATABASE_URL");
        }

        let config_result = Config::from_env();
        assert!(config_result.is_err());
        let err_msg = config_result.unwrap_err();
        assert!(err_msg.contains("REDIS_URL") || err_msg.contains("DATABASE_URL"));

        // Restore original values
        unsafe {
            if let Some(val) = original_redis {
                env::set_var("REDIS_URL", val);
            }
            if let Some(val) = original_db {
                env::set_var("DATABASE_URL", val);
            }
        }
    }

    #[test]
    fn test_config_from_env_invalid_numbers() {
        let _guard = ENV_MUTEX.lock().unwrap();
        // Save original values
        let original_ping = env::var("PING_INTERVAL_SECS").ok();
        let original_redis = env::var("REDIS_URL").ok();
        let original_db = env::var("DATABASE_URL").ok();

        // Set invalid number
        unsafe {
            env::set_var("PING_INTERVAL_SECS", "not_a_number");
            env::set_var("REDIS_URL", "redis://127.0.0.1:6379");
            env::set_var("DATABASE_URL", "postgresql://localhost/test");
        }

        let config = Config::from_env();
        assert!(config.is_ok()); // Invalid numbers fall back to defaults
        let config = config.unwrap();
        assert_eq!(config.ws_config.ping_interval_secs, 30); // Default

        // Restore original values
        unsafe {
            if let Some(val) = original_ping {
                env::set_var("PING_INTERVAL_SECS", val);
            } else {
                env::remove_var("PING_INTERVAL_SECS");
            }
            if let Some(val) = original_redis {
                env::set_var("REDIS_URL", val);
            }
            if let Some(val) = original_db {
                env::set_var("DATABASE_URL", val);
            }
        }
    }
}

