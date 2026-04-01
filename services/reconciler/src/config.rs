//! Configuration for the Reconciler service.

use rust_decimal::Decimal;
use std::env;
use std::str::FromStr;

use crate::error::{ReconcilerError, Result};

/// Service configuration loaded from environment variables.
#[derive(Debug, Clone)]
pub struct Config {
    /// Database connection URL.
    pub database_url: String,

    /// Redis connection URL.
    pub redis_url: String,

    /// Polygon RPC URL (optional, no longer needed with Data API).
    pub polygon_rpc_url: String,

    /// Polymarket Data API URL (free, public, replaces on-chain queries).
    pub data_api_url: Option<String>,

    /// How often to check for drift (in seconds).
    pub drift_check_interval_secs: u64,

    /// How often to check for missed blocks (in seconds).
    pub catchup_check_interval_secs: u64,

    /// Ignore drift below this percentage.
    pub drift_threshold_percent: Decimal,

    /// Minimum absolute drift to correct.
    pub min_drift_size: Decimal,

    /// Maximum positions to check per run.
    pub max_positions_per_run: usize,

    /// Whether to run full resync on startup.
    pub startup_resync_enabled: bool,

    /// Blocks to scan per catchup query.
    pub catchup_block_range: u64,

    /// Maximum blocks to scan in catchup.
    pub max_catchup_blocks: u64,

    /// CTF Exchange contract address.
    pub ctf_exchange_address: String,

    /// How often to run DB retention pruning (seconds). 0 = disabled.
    pub prune_interval_secs: u64,

    /// Keep leader_deltas rows newer than this many days. 0 = do not prune.
    pub leader_deltas_retention_days: u32,

    /// Keep rebalance_plans rows newer than this many days. 0 = do not prune.
    pub rebalance_plans_retention_days: u32,
}

impl Config {
    /// Load configuration from environment variables.
    pub fn from_env() -> Result<Self> {
        // Load .env file if present
        let _ = dotenv::dotenv();
        Self::from_env_inner()
    }

    /// Load configuration from environment variables without loading .env file.
    /// Used for testing where we need precise control over environment.
    #[cfg(test)]
    pub fn from_env_no_dotenv() -> Result<Self> {
        Self::from_env_inner()
    }

    fn from_env_inner() -> Result<Self> {

        let mut database_url = env::var("DATABASE_URL").map_err(|_| {
            ReconcilerError::ConfigError("DATABASE_URL environment variable is required".into())
        })?;
        // Use session pooler (5432) not transaction pooler (6543) for PgBouncer compatibility
        if database_url.contains(":6543") {
            database_url = database_url.replace(":6543", ":5432");
        }

        let redis_url = env::var("REDIS_URL").map_err(|_| {
            ReconcilerError::ConfigError("REDIS_URL environment variable is required".into())
        })?;

        let polygon_rpc_url = env::var("POLYGON_RPC_URL")
            .unwrap_or_else(|_| "https://polygon-rpc.com".to_string());

        let data_api_url = env::var("POLYMARKET_DATA_API_URL").ok();

        let drift_check_interval_secs = env::var("DRIFT_CHECK_INTERVAL_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(300); // 5 minutes default

        let catchup_check_interval_secs = env::var("CATCHUP_CHECK_INTERVAL_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(300); // 5 minutes default (reduces RPC calls; was 60)

        let drift_threshold_percent = env::var("DRIFT_THRESHOLD_PERCENT")
            .ok()
            .and_then(|s| Decimal::from_str(&s).ok())
            .unwrap_or_else(|| Decimal::from_str("1.0").unwrap()); // 1% default

        let min_drift_size = env::var("MIN_DRIFT_SIZE")
            .ok()
            .and_then(|s| Decimal::from_str(&s).ok())
            .unwrap_or_else(|| Decimal::from_str("0.1").unwrap()); // 0.1 tokens default

        let max_positions_per_run = env::var("MAX_POSITIONS_PER_RUN")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(100);

        let startup_resync_enabled = env::var("STARTUP_RESYNC_ENABLED")
            .ok()
            .map(|s| s.to_lowercase() == "true" || s == "1")
            .unwrap_or(true);

        let catchup_block_range = env::var("CATCHUP_BLOCK_RANGE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(2000); // larger chunks = fewer get_logs per gap (was 1000)

        let max_catchup_blocks = env::var("MAX_CATCHUP_BLOCKS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(10000);

        let ctf_exchange_address = env::var("CTF_EXCHANGE_ADDRESS").unwrap_or_else(|_| {
            // Polymarket CTF Exchange on Polygon mainnet
            "0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E".to_string()
        });

        let prune_interval_secs = env::var("PRUNE_INTERVAL_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(86400); // 24h default

        let leader_deltas_retention_days = env::var("LEADER_DELTAS_RETENTION_DAYS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(7); // enough for get_active_tokens + catchup; cursor holds block position

        let rebalance_plans_retention_days = env::var("REBALANCE_PLANS_RETENTION_DAYS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(2); // plans are consumed quickly; only need recent for token subscription

        Ok(Config {
            database_url,
            redis_url,
            polygon_rpc_url,
            data_api_url,
            drift_check_interval_secs,
            catchup_check_interval_secs,
            drift_threshold_percent,
            min_drift_size,
            max_positions_per_run,
            startup_resync_enabled,
            catchup_block_range,
            max_catchup_blocks,
            ctf_exchange_address,
            prune_interval_secs,
            leader_deltas_retention_days,
            rebalance_plans_retention_days,
        })
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            database_url: "postgresql://localhost/copytrading".to_string(),
            redis_url: "redis://localhost:6379".to_string(),
            polygon_rpc_url: "https://polygon-rpc.com".to_string(),
            data_api_url: Some("https://data-api.polymarket.com".to_string()),
            drift_check_interval_secs: 300,
            catchup_check_interval_secs: 300,
            drift_threshold_percent: Decimal::from_str("1.0").unwrap(),
            min_drift_size: Decimal::from_str("0.1").unwrap(),
            max_positions_per_run: 100,
            startup_resync_enabled: true,
            catchup_block_range: 2000,
            max_catchup_blocks: 10000,
            ctf_exchange_address: "0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E".to_string(),
            prune_interval_secs: 86400,
            leader_deltas_retention_days: 7,
            rebalance_plans_retention_days: 2,
        }
    }
}

/// Prune configuration (retention days and interval). Used by the prune module.
#[derive(Debug, Clone)]
pub struct PruneConfig {
    pub prune_interval_secs: u64,
    pub leader_deltas_retention_days: u32,
    pub rebalance_plans_retention_days: u32,
}

impl From<&Config> for PruneConfig {
    fn from(c: &Config) -> Self {
        Self {
            prune_interval_secs: c.prune_interval_secs,
            leader_deltas_retention_days: c.leader_deltas_retention_days,
            rebalance_plans_retention_days: c.rebalance_plans_retention_days,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use std::env;
    use std::sync::Mutex;

    // Serialize env-mutating tests to avoid race conditions with parallel test execution.
    static ENV_MUTEX: Mutex<()> = Mutex::new(());

    // Helper to save and restore env vars
    struct EnvGuard {
        vars: Vec<(String, Option<String>)>,
    }

    impl EnvGuard {
        fn new(var_names: &[&str]) -> Self {
            let vars = var_names
                .iter()
                .map(|name| (name.to_string(), env::var(name).ok()))
                .collect();
            Self { vars }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            for (name, value) in &self.vars {
                // SAFETY: Tests run with --test-threads=1 to avoid concurrent env access
                unsafe {
                    match value {
                        Some(v) => env::set_var(name, v),
                        None => env::remove_var(name),
                    }
                }
            }
        }
    }

    fn set_required_env_vars() {
        // SAFETY: Tests run with --test-threads=1 to avoid concurrent env access
        unsafe {
            env::set_var("DATABASE_URL", "postgres://localhost/test");
            env::set_var("REDIS_URL", "redis://localhost:6379");
        }
    }

    fn clear_optional_env_vars() {
        // SAFETY: Tests run with --test-threads=1 to avoid concurrent env access
        unsafe {
            env::remove_var("DRIFT_CHECK_INTERVAL_SECS");
            env::remove_var("CATCHUP_CHECK_INTERVAL_SECS");
            env::remove_var("DRIFT_THRESHOLD_PERCENT");
            env::remove_var("MIN_DRIFT_SIZE");
            env::remove_var("MAX_POSITIONS_PER_RUN");
            env::remove_var("STARTUP_RESYNC_ENABLED");
            env::remove_var("CATCHUP_BLOCK_RANGE");
            env::remove_var("MAX_CATCHUP_BLOCKS");
            env::remove_var("CTF_EXCHANGE_ADDRESS");
            env::remove_var("PRUNE_INTERVAL_SECS");
            env::remove_var("LEADER_DELTAS_RETENTION_DAYS");
            env::remove_var("REBALANCE_PLANS_RETENTION_DAYS");
        }
    }

    #[test]
    fn test_config_from_env_with_defaults() {
        let _env_mutex = ENV_MUTEX.lock().unwrap();
        let _guard = EnvGuard::new(&[
            "DATABASE_URL",
            "REDIS_URL",
            "POLYGON_RPC_URL",
            "DRIFT_CHECK_INTERVAL_SECS",
            "CATCHUP_CHECK_INTERVAL_SECS",
            "DRIFT_THRESHOLD_PERCENT",
            "MIN_DRIFT_SIZE",
            "MAX_POSITIONS_PER_RUN",
            "STARTUP_RESYNC_ENABLED",
            "CATCHUP_BLOCK_RANGE",
            "MAX_CATCHUP_BLOCKS",
            "CTF_EXCHANGE_ADDRESS",
            "PRUNE_INTERVAL_SECS",
            "LEADER_DELTAS_RETENTION_DAYS",
            "REBALANCE_PLANS_RETENTION_DAYS",
        ]);

        set_required_env_vars();
        clear_optional_env_vars();

        let config = Config::from_env_no_dotenv().unwrap();

        assert_eq!(config.database_url, "postgres://localhost/test");
        assert_eq!(config.redis_url, "redis://localhost:6379");
        assert_eq!(config.polygon_rpc_url, "https://polygon-rpc.com");
        assert_eq!(config.drift_check_interval_secs, 300);
        assert_eq!(config.catchup_check_interval_secs, 300);
        assert_eq!(config.drift_threshold_percent, dec!(1.0));
        assert_eq!(config.min_drift_size, dec!(0.1));
        assert_eq!(config.max_positions_per_run, 100);
        assert!(config.startup_resync_enabled);
        assert_eq!(config.catchup_block_range, 2000);
        assert_eq!(config.max_catchup_blocks, 10000);
        assert_eq!(config.prune_interval_secs, 86400);
        assert_eq!(config.leader_deltas_retention_days, 7);
        assert_eq!(config.rebalance_plans_retention_days, 2);
    }

    #[test]
    fn test_config_from_env_with_custom_values() {
        let _env_mutex = ENV_MUTEX.lock().unwrap();
        let _guard = EnvGuard::new(&[
            "DATABASE_URL",
            "REDIS_URL",
            "POLYGON_RPC_URL",
            "DRIFT_CHECK_INTERVAL_SECS",
            "CATCHUP_CHECK_INTERVAL_SECS",
            "DRIFT_THRESHOLD_PERCENT",
            "MIN_DRIFT_SIZE",
            "MAX_POSITIONS_PER_RUN",
            "STARTUP_RESYNC_ENABLED",
            "CATCHUP_BLOCK_RANGE",
            "MAX_CATCHUP_BLOCKS",
            "CTF_EXCHANGE_ADDRESS",
            "PRUNE_INTERVAL_SECS",
            "LEADER_DELTAS_RETENTION_DAYS",
            "REBALANCE_PLANS_RETENTION_DAYS",
        ]);

        set_required_env_vars();
        // SAFETY: Tests run with --test-threads=1
        unsafe {
            env::set_var("DRIFT_CHECK_INTERVAL_SECS", "600");
            env::set_var("CATCHUP_CHECK_INTERVAL_SECS", "120");
            env::set_var("DRIFT_THRESHOLD_PERCENT", "2.5");
            env::set_var("MIN_DRIFT_SIZE", "0.5");
            env::set_var("MAX_POSITIONS_PER_RUN", "50");
            env::set_var("STARTUP_RESYNC_ENABLED", "false");
            env::set_var("CATCHUP_BLOCK_RANGE", "2000");
            env::set_var("MAX_CATCHUP_BLOCKS", "20000");
            env::set_var("CTF_EXCHANGE_ADDRESS", "0x1234567890123456789012345678901234567890");
        }

        let config = Config::from_env_no_dotenv().unwrap();

        assert_eq!(config.drift_check_interval_secs, 600);
        assert_eq!(config.catchup_check_interval_secs, 120);
        assert_eq!(config.drift_threshold_percent, dec!(2.5));
        assert_eq!(config.min_drift_size, dec!(0.5));
        assert_eq!(config.max_positions_per_run, 50);
        assert!(!config.startup_resync_enabled);
        assert_eq!(config.catchup_block_range, 2000);
        assert_eq!(config.max_catchup_blocks, 20000);
        assert_eq!(
            config.ctf_exchange_address,
            "0x1234567890123456789012345678901234567890"
        );
    }

    #[test]
    fn test_config_missing_database_url() {
        let _env_mutex = ENV_MUTEX.lock().unwrap();
        let _guard = EnvGuard::new(&["DATABASE_URL", "REDIS_URL", "POLYGON_RPC_URL"]);

        // SAFETY: Tests run with --test-threads=1
        unsafe {
            env::remove_var("DATABASE_URL");
            env::set_var("REDIS_URL", "redis://localhost:6379");
            env::set_var("POLYGON_RPC_URL", "https://polygon-rpc.com");
        }

        // Use from_env_no_dotenv to avoid .env file overriding our test setup
        let result = Config::from_env_no_dotenv();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.to_string().contains("DATABASE_URL"));
    }

    #[test]
    fn test_config_missing_redis_url() {
        let _env_mutex = ENV_MUTEX.lock().unwrap();
        let _guard = EnvGuard::new(&["DATABASE_URL", "REDIS_URL", "POLYGON_RPC_URL"]);

        // SAFETY: Tests run with --test-threads=1
        unsafe {
            env::set_var("DATABASE_URL", "postgres://localhost/test");
            env::remove_var("REDIS_URL");
            env::set_var("POLYGON_RPC_URL", "https://polygon-rpc.com");
        }

        // Use from_env_no_dotenv to avoid .env file overriding our test setup
        let result = Config::from_env_no_dotenv();
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.to_string().contains("REDIS_URL"));
    }

    #[test]
    fn test_config_polygon_rpc_url_optional() {
        let _env_mutex = ENV_MUTEX.lock().unwrap();
        let _guard = EnvGuard::new(&["DATABASE_URL", "REDIS_URL", "POLYGON_RPC_URL"]);

        // SAFETY: Tests run with --test-threads=1
        unsafe {
            env::set_var("DATABASE_URL", "postgres://localhost/test");
            env::set_var("REDIS_URL", "redis://localhost:6379");
            env::remove_var("POLYGON_RPC_URL");
        }

        // POLYGON_RPC_URL is no longer required (Data API replaces RPC)
        let config = Config::from_env_no_dotenv().unwrap();
        assert_eq!(config.polygon_rpc_url, "https://polygon-rpc.com");
    }

    #[test]
    fn test_config_invalid_decimal_uses_default() {
        let _env_mutex = ENV_MUTEX.lock().unwrap();
        let _guard = EnvGuard::new(&[
            "DATABASE_URL",
            "REDIS_URL",
            "POLYGON_RPC_URL",
            "DRIFT_THRESHOLD_PERCENT",
        ]);

        set_required_env_vars();
        // SAFETY: Tests run with --test-threads=1
        unsafe {
            env::set_var("DRIFT_THRESHOLD_PERCENT", "not_a_number");
        }

        let config = Config::from_env_no_dotenv().unwrap();
        // Should use default when parsing fails
        assert_eq!(config.drift_threshold_percent, dec!(1.0));
    }

    #[test]
    fn test_config_invalid_u64_uses_default() {
        let _env_mutex = ENV_MUTEX.lock().unwrap();
        let _guard = EnvGuard::new(&[
            "DATABASE_URL",
            "REDIS_URL",
            "POLYGON_RPC_URL",
            "DRIFT_CHECK_INTERVAL_SECS",
        ]);

        set_required_env_vars();
        // SAFETY: Tests run with --test-threads=1
        unsafe {
            env::set_var("DRIFT_CHECK_INTERVAL_SECS", "not_a_number");
        }

        let config = Config::from_env_no_dotenv().unwrap();
        // Should use default when parsing fails
        assert_eq!(config.drift_check_interval_secs, 300);
    }

    #[test]
    fn test_config_startup_resync_variations() {
        let _env_mutex = ENV_MUTEX.lock().unwrap();
        let _guard = EnvGuard::new(&[
            "DATABASE_URL",
            "REDIS_URL",
            "POLYGON_RPC_URL",
            "STARTUP_RESYNC_ENABLED",
        ]);

        set_required_env_vars();

        // SAFETY: Tests run with --test-threads=1
        unsafe {
            // Test "true"
            env::set_var("STARTUP_RESYNC_ENABLED", "true");
        }
        let config = Config::from_env_no_dotenv().unwrap();
        assert!(config.startup_resync_enabled);

        // SAFETY: Tests run with --test-threads=1
        unsafe {
            // Test "TRUE"
            env::set_var("STARTUP_RESYNC_ENABLED", "TRUE");
        }
        let config = Config::from_env_no_dotenv().unwrap();
        assert!(config.startup_resync_enabled);

        // SAFETY: Tests run with --test-threads=1
        unsafe {
            // Test "1"
            env::set_var("STARTUP_RESYNC_ENABLED", "1");
        }
        let config = Config::from_env_no_dotenv().unwrap();
        assert!(config.startup_resync_enabled);

        // SAFETY: Tests run with --test-threads=1
        unsafe {
            // Test "false"
            env::set_var("STARTUP_RESYNC_ENABLED", "false");
        }
        let config = Config::from_env_no_dotenv().unwrap();
        assert!(!config.startup_resync_enabled);

        // SAFETY: Tests run with --test-threads=1
        unsafe {
            // Test "0"
            env::set_var("STARTUP_RESYNC_ENABLED", "0");
        }
        let config = Config::from_env_no_dotenv().unwrap();
        assert!(!config.startup_resync_enabled);

        // SAFETY: Tests run with --test-threads=1
        unsafe {
            // Test random value (should be false)
            env::set_var("STARTUP_RESYNC_ENABLED", "maybe");
        }
        let config = Config::from_env_no_dotenv().unwrap();
        assert!(!config.startup_resync_enabled);
    }

    #[test]
    fn test_config_default() {
        let config = Config::default();

        assert_eq!(config.drift_check_interval_secs, 300);
        assert_eq!(config.catchup_check_interval_secs, 300);
        assert_eq!(config.drift_threshold_percent, dec!(1.0));
        assert_eq!(config.min_drift_size, dec!(0.1));
        assert_eq!(config.max_positions_per_run, 100);
        assert!(config.startup_resync_enabled);
        assert_eq!(config.catchup_block_range, 2000);
        assert_eq!(config.max_catchup_blocks, 10000);
        assert!(!config.ctf_exchange_address.is_empty());
        assert_eq!(config.prune_interval_secs, 86400);
        assert_eq!(config.leader_deltas_retention_days, 7);
        assert_eq!(config.rebalance_plans_retention_days, 2);
    }

    #[test]
    fn test_config_is_clone() {
        let config = Config::default();
        let cloned = config.clone();

        assert_eq!(config.database_url, cloned.database_url);
        assert_eq!(config.drift_threshold_percent, cloned.drift_threshold_percent);
    }

    #[test]
    fn test_config_is_debug() {
        let config = Config::default();
        let debug_str = format!("{:?}", config);

        assert!(debug_str.contains("Config"));
        assert!(debug_str.contains("drift_check_interval_secs"));
    }
}
