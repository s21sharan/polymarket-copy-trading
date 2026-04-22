//! Request and response types for the API.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Query parameter for checking wallet existence.
#[derive(Debug, Clone, Deserialize)]
pub struct CheckWalletExistsQuery {
    /// Wallet address to check (0x...).
    pub wallet_address: String,
}

/// Request to get or create a leader by proxy address (e.g. paste from user).
#[derive(Debug, Clone, Deserialize)]
pub struct GetOrCreateLeaderByAddressRequest {
    /// Leader proxy / wallet address (0x...).
    pub leader_proxy_addr: String,
}

/// Request to create a copy relationship.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateRelationshipRequest {
    /// Follower wallet address (0x...).
    pub follower_wallet: String,

    /// Leader ID to copy.
    pub leader_id: Uuid,

    /// Allocation in USDC.
    pub allocation_usdc: Decimal,

    /// Optional leader reference USDC for scaling.
    pub leader_reference_usdc: Option<Decimal>,

    /// Risk limits.
    pub max_per_market_usdc: Decimal,
    pub max_total_exposure_usdc: Decimal,
    pub max_daily_loss_usdc: Decimal,

    /// Optional risk settings.
    pub max_slippage_bps: Option<i32>,
    pub min_liquidity_usdc: Option<Decimal>,

    /// Optional user email for user creation.
    pub user_email: Option<String>,

    /// Optional auth strategy ("magic_safe" or "session_key").
    pub auth_strategy: Option<String>,

    /// Session key ID when creating after on-chain authorization (required for session_key/magic_safe flow).
    pub session_key_id: Option<Uuid>,
}

/// Response after creating a relationship.
#[derive(Debug, Clone, Serialize)]
pub struct CreateRelationshipResponse {
    pub relationship_id: Uuid,
    pub status: String,
}

/// Query for listing relationships by follower wallet.
#[derive(Debug, Clone, Deserialize)]
pub struct ListRelationshipsQuery {
    pub follower_wallet: String,
}

/// Query for delete relationship (ownership verification).
#[derive(Debug, Clone, Deserialize)]
pub struct DeleteRelationshipQuery {
    pub follower_wallet: String,
}

/// Relationship list item with leader info.
#[derive(Debug, Clone, Serialize)]
pub struct RelationshipListItem {
    pub id: Uuid,
    pub leader_id: Uuid,
    pub leader_display_name: Option<String>,
    pub leader_proxy_addr: String,
    pub status: String,
    pub allocation_usdc: Decimal,
    pub max_per_market_usdc: Decimal,
    pub max_total_exposure_usdc: Decimal,
    pub max_daily_loss_usdc: Decimal,
    pub max_slippage_bps: i32,
    pub session_key_id: Option<Uuid>,
    /// Session key Ethereum address (when session_key_id is set). Used for "Fund session key" UI.
    pub session_key_address: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Request to update a relationship (editable fields).
#[derive(Debug, Clone, Deserialize)]
pub struct UpdateRelationshipRequest {
    pub allocation_usdc: Option<Decimal>,
    pub max_per_market_usdc: Option<Decimal>,
    pub max_total_exposure_usdc: Option<Decimal>,
    pub max_daily_loss_usdc: Option<Decimal>,
    pub max_slippage_bps: Option<i32>,
    /// Set a new session key for this relationship (e.g. after creating and authorizing a new key).
    pub session_key_id: Option<Uuid>,
}

/// Request to create a session key.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateSessionKeyRequest {
    /// Follower wallet address (0x...).
    pub follower_wallet_address: String,

    /// Optional relationship ID to link the key to (when creating key after relationship).
    pub relationship_id: Option<Uuid>,

    /// Optional expiry days (default: 7).
    pub expiry_days: Option<u32>,

    /// Risk limits when creating key without a relationship (required when relationship_id is None).
    pub max_per_market_usdc: Option<Decimal>,
    pub max_total_exposure_usdc: Option<Decimal>,
    pub max_daily_loss_usdc: Option<Decimal>,
}

/// Request to create a Magic Safe session.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateMagicSessionRequest {
    /// Follower wallet address (0x...).
    pub follower_wallet_address: String,

    /// Magic EOA address (0x...).
    pub magic_eoa_address: String,

    /// Safe proxy address (0x...).
    pub safe_proxy_address: String,

    /// User API credentials for CLOB access.
    pub clob_api_key: String,
    pub clob_api_secret: String,
    pub clob_api_passphrase: String,

    /// Optional relationship ID to link the session to.
    pub relationship_id: Option<Uuid>,
}

/// Response after creating a Magic Safe session.
#[derive(Debug, Clone, Serialize)]
pub struct CreateMagicSessionResponse {
    pub magic_session_id: Uuid,
}

/// Response after creating a session key.
#[derive(Debug, Clone, Serialize)]
pub struct CreateSessionKeyResponse {
    pub session_key_id: Uuid,
    pub public_key: String,
    pub key_handle: String,
    pub policy: SessionKeyPolicyResponse,
    /// The SHA-256 hash of the canonical policy JSON (computed by the backend).
    /// The frontend MUST use this hash when writing the session key policy on-chain,
    /// rather than computing its own hash, to avoid serialization mismatches.
    pub policy_hash: String,
    pub valid_until: DateTime<Utc>,
}

/// Session key policy response.
#[derive(Debug, Clone, Serialize)]
pub struct SessionKeyPolicyResponse {
    pub max_per_market_usdc: Decimal,
    pub max_total_exposure_usdc: Decimal,
    pub max_daily_loss_usdc: Decimal,
    pub allowed_operations: Vec<String>,
    pub expiry_days: u32,
}

/// Request to activate a relationship.
#[derive(Debug, Clone, Deserialize)]
pub struct ActivateRelationshipRequest {
    /// Optional proof/enablement data from wallet (for future use).
    pub proof: Option<String>,

    /// Skip on-chain verification (for testing only, default: false).
    #[serde(default)]
    pub skip_verification: bool,
}

/// Leader information response.
#[derive(Debug, Clone, Serialize)]
pub struct LeaderResponse {
    pub id: Uuid,
    pub display_name: Option<String>,
    pub leader_proxy_addr: String,
    pub is_active: bool,
}

/// Relationship status response.
#[derive(Debug, Clone, Serialize)]
pub struct RelationshipStatusResponse {
    pub relationship: RelationshipDetail,
    pub recent_plans: Vec<PlanSummary>,
    pub recent_orders: Vec<OrderSummary>,
    pub fee_summary: FeeSummary,
}

#[derive(Debug, Clone, Serialize)]
pub struct FeeSummary {
    pub accrued_usdc: f64,
    pub collected_usdc: f64,
    pub unsettled_usdc: f64,
}

/// Detailed relationship information.
#[derive(Debug, Clone, Serialize)]
pub struct RelationshipDetail {
    pub id: Uuid,
    pub follower_user_id: Uuid,
    pub follower_wallet_id: Uuid,
    pub leader_id: Uuid,
    pub status: String,
    pub allocation_usdc: Decimal,
    pub leader_reference_usdc: Option<Decimal>,
    pub scale_mode: String,
    pub max_per_market_usdc: Decimal,
    pub max_total_exposure_usdc: Decimal,
    pub max_daily_loss_usdc: Decimal,
    pub max_slippage_bps: i32,
    pub min_liquidity_usdc: Decimal,
    pub session_key_id: Option<Uuid>,
    pub session_key_required: bool,
    pub magic_session_id: Option<Uuid>,
    pub auth_strategy: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Plan summary for status response.
#[derive(Debug, Clone, Serialize)]
pub struct PlanSummary {
    pub id: Uuid,
    pub reason: String,
    pub created_at: DateTime<Utc>,
}

/// Order summary for status response.
#[derive(Debug, Clone, Serialize)]
pub struct OrderSummary {
    pub id: Uuid,
    pub client_order_id: Uuid,
    pub token_id: String,
    pub market_id: String,
    pub side: String,
    pub size: Decimal,
    pub limit_price: Decimal,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Leader delta (position change) response.
#[derive(Debug, Clone, Serialize)]
pub struct LeaderDeltaResponse {
    pub id: i64,
    pub leader_id: Uuid,
    pub block_number: i64,
    pub tx_hash: String,
    pub log_index: i32,
    pub payload: serde_json::Value,
    pub observed_at: DateTime<Utc>,
}

/// Request to place a test order (bypasses leader flow).
#[derive(Debug, Clone, Deserialize)]
pub struct TestOrderRequest {
    /// Copy relationship ID to use for the order.
    pub relationship_id: Uuid,

    /// Market ID (condition ID from Polymarket).
    pub market_id: String,

    /// Token ID (specific outcome token).
    pub token_id: String,

    /// Order side: "BUY" or "SELL".
    pub side: String,

    /// Order size in tokens.
    pub size: Decimal,

    /// Limit price (0.0 to 1.0).
    pub limit_price: Decimal,

    /// Optional max slippage in basis points (default: 75).
    pub max_slippage_bps: Option<u32>,
}

/// Response after submitting a test order.
#[derive(Debug, Clone, Serialize)]
pub struct TestOrderResponse {
    /// Client order ID (use this to track the order).
    pub client_order_id: Uuid,

    /// Plan ID (synthetic, for tracking).
    pub plan_id: Uuid,

    /// Redis stream ID where the order was published.
    pub stream_id: String,

    /// Message indicating the order was published.
    pub message: String,
}

/// Leader quality / high-frequency detection response.
#[derive(Debug, Clone, Serialize)]
pub struct LeaderQualityResponse {
    pub leader_id: Uuid,
    pub has_sufficient_data: bool,
    pub high_frequency: bool,
    pub max_trades_per_hour: usize,
    pub trades_in_24h: usize,
    pub median_interval_secs: Option<f64>,
    pub burst_window_count: usize,
    pub data_points: usize,
    pub exceeded_thresholds: Vec<String>,
}

/// Request to approve CTF exchanges to spend USDC on behalf of a session key.
#[derive(Debug, Clone, Deserialize)]
pub struct ApproveSessionKeyRequest {
    /// Session key ID.
    pub session_key_id: Uuid,
}

/// Response after approving CTF exchanges.
#[derive(Debug, Clone, Serialize)]
pub struct ApproveSessionKeyResponse {
    /// Session key Ethereum address.
    pub session_key_address: String,
    /// Transaction hashes for the approve calls.
    pub tx_hashes: Vec<String>,
    pub message: String,
}

// ── Discover / Whale Trade Types ──────────────────────────────────────

/// Query params for the whale trades endpoint.
#[derive(Debug, Clone, Deserialize)]
pub struct DiscoverTradesQuery {
    /// Minimum trade size in USDC (default: 15000).
    pub min_usdc: Option<f64>,
    /// Maximum number of trades to return (default: 50).
    pub limit: Option<u32>,
}

/// A single whale trade for the discover feed.
#[derive(Debug, Clone, Serialize)]
pub struct WhaleTradeResponse {
    pub trader_address: String,
    pub trader_name: String,
    pub market_question: String,
    pub side: String,
    pub outcome: String,
    pub usdc_size: f64,
    pub price: f64,
    pub timestamp: i64,
    pub tx_hash: Option<String>,
    pub market_slug: Option<String>,
    pub market_icon: Option<String>,
}

/// Full trader profile with stats and positions.
#[derive(Debug, Clone, Serialize)]
pub struct TraderProfileResponse {
    pub address: String,
    pub total_trades: u64,
    pub total_volume_usdc: f64,
    pub realized_pnl: f64,
    pub total_pnl: f64,
    pub win_rate: f64,
    pub avg_trade_size_usdc: f64,
    pub largest_trade_usdc: f64,
    pub active_positions: u64,
    pub positions: Vec<TraderPositionResponse>,
    pub recent_trades: Vec<WhaleTradeResponse>,
}

/// A single position in a trader's profile.
#[derive(Debug, Clone, Serialize)]
pub struct TraderPositionResponse {
    pub market_question: String,
    pub outcome: String,
    pub size: f64,
    pub avg_price: f64,
    pub cur_price: f64,
    pub pnl: f64,
    pub current_value: f64,
}

/// Request to withdraw USDC from session key back to Safe.
#[derive(Debug, Clone, Deserialize)]
pub struct WithdrawSessionKeyRequest {
    /// Session key ID.
    pub session_key_id: Uuid,
    /// Destination address (Safe wallet).
    pub destination: String,
    /// Amount to withdraw in USDC (6 decimals). If omitted, withdraws entire balance.
    pub amount: Option<String>,
}

/// Response after withdrawing USDC from session key.
#[derive(Debug, Clone, Serialize)]
pub struct WithdrawSessionKeyResponse {
    pub tx_hash: String,
    pub amount: String,
    pub message: String,
}

// ── Portfolio endpoint types ──────────────────────────────────────────

/// A single position from Polymarket, enriched for the dashboard.
#[derive(Debug, Clone, Serialize)]
pub struct PortfolioPosition {
    pub asset: String,
    pub condition_id: String,
    pub title: String,
    pub outcome: String,
    pub outcome_index: i32,
    pub size: f64,
    pub avg_price: f64,
    pub cur_price: f64,
    pub current_value: f64,
    pub initial_value: f64,
    pub unrealized_pnl: f64,
    pub realized_pnl: f64,
    pub total_pnl: f64,
}

/// An order with market context for the dashboard activity feed.
#[derive(Debug, Clone, Serialize)]
pub struct PortfolioOrder {
    pub id: Uuid,
    pub token_id: String,
    pub market_question: Option<String>,
    pub outcome: Option<String>,
    pub side: String,
    pub size: f64,
    pub limit_price: f64,
    pub status: String,
    pub filled_size: f64,
    pub avg_fill_price: Option<f64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Aggregated portfolio summary.
#[derive(Debug, Clone, Serialize)]
pub struct PortfolioSummary {
    pub total_value: f64,
    pub total_unrealized_pnl: f64,
    pub total_realized_pnl: f64,
    pub total_pnl: f64,
    pub position_count: usize,
    pub allocation_usdc: f64,
    pub accrued_fees_usdc: f64,
    pub collected_fees_usdc: f64,
    pub unsettled_fees_usdc: f64,
}

/// Full portfolio response for the dashboard.
#[derive(Debug, Clone, Serialize)]
pub struct PortfolioResponse {
    pub session_key_address: Option<String>,
    pub positions: Vec<PortfolioPosition>,
    pub orders: Vec<PortfolioOrder>,
    pub summary: PortfolioSummary,
}

/// A single point on the portfolio equity curve.
#[derive(Debug, Clone, Serialize)]
pub struct PortfolioHistoryPoint {
    pub timestamp: DateTime<Utc>,
    pub value: f64,
    pub pnl: f64,
}

/// Query parameters for portfolio history.
#[derive(Debug, Clone, Deserialize)]
pub struct PortfolioHistoryQuery {
    /// Time period: 1H, 1D, 1W, 1M, 6M, 1Y, ALL
    pub period: Option<String>,
}

/// Portfolio history response.
#[derive(Debug, Clone, Serialize)]
pub struct PortfolioHistoryResponse {
    pub points: Vec<PortfolioHistoryPoint>,
    pub allocation_usdc: f64,
    pub period: String,
}
