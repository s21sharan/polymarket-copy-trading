//! Redis state for resolved markets (from CLOB WS market_resolved messages).
//! Execution engine checks this to skip trading resolved tokens.

use redis::aio::MultiplexedConnection;
use tracing::debug;

/// Redis set of token IDs that belong to resolved markets (no longer tradeable).
pub const RESOLVED_TOKEN_IDS_KEY: &str = "resolved_token_ids";

/// Mark token IDs as resolved (market closed). Call when receiving market_resolved from WS.
pub async fn mark_resolved_tokens(
    conn: &mut MultiplexedConnection,
    token_ids: &[String],
) -> Result<(), redis::RedisError> {
    if token_ids.is_empty() {
        return Ok(());
    }
    let mut cmd = redis::cmd("SADD");
    cmd.arg(RESOLVED_TOKEN_IDS_KEY);
    for id in token_ids {
        cmd.arg(id);
    }
    let _: i32 = cmd.query_async(conn).await?;
    debug!(
        count = token_ids.len(),
        "Marked tokens as resolved (market_resolved from WS)"
    );
    Ok(())
}
