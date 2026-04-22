const API_BASE_URL = process.env.NEXT_PUBLIC_API_URL || 'http://localhost:30001';

/** Base URL for admin/mock endpoints. Set NEXT_PUBLIC_MOCK_API_URL when using the mock stack (e.g. http://localhost:3002). */
const MOCK_API_BASE_URL = process.env.NEXT_PUBLIC_MOCK_API_URL || API_BASE_URL;

export interface SessionKeyPolicy {
  max_per_market_usdc: number;
  max_total_exposure_usdc: number;
  max_daily_loss_usdc: number;
  allowed_operations: string[];
  expiry_days: number;
}

export interface CreateSessionKeyResponse {
  session_key_id: string;
  public_key: string;
  key_handle: string;
  policy: SessionKeyPolicy;
  /** SHA-256 hash of the canonical policy JSON, computed by the backend.
   *  Use this directly when writing the session key policy on-chain. */
  policy_hash: string;
  valid_until: string;
}

export interface Leader {
  id: string;
  display_name: string | null;
  leader_proxy_addr: string;
  is_active: boolean;
}

export interface RelationshipStatus {
  relationship: {
    id: string;
    status: string;
    allocation_usdc: string;
    max_per_market_usdc: string;
    max_total_exposure_usdc: string;
    max_daily_loss_usdc: string;
  };
}

async function apiRequest<T>(
  endpoint: string,
  options: RequestInit = {}
): Promise<T> {
  const response = await fetch(`${API_BASE_URL}${endpoint}`, {
    ...options,
    headers: {
      'Content-Type': 'application/json',
      ...options.headers,
    },
  });

  if (!response.ok) {
    // Try to get error details from response
    let error: any;
    let rawText = "";
    try {
      rawText = await response.text();
      // Check if it's an HTML error page (like Next.js 404) - means API service isn't running
      if (rawText.includes('<!DOCTYPE html>') || rawText.includes('<html') || (response.status === 404 && rawText.includes('404'))) {
        throw new Error(
          `API service is not running on ${API_BASE_URL}.\n\n` +
          `Please start the API service:\n` +
          `  cd /Users/sharans/Desktop/projects/copytrading-rust/polymarket-copy-trading\n` +
          `  API_PORT=30001 cargo run -p api\n\n` +
          `Or check if it's running on a different port and update NEXT_PUBLIC_API_URL in frontend/.env.local`
        );
      }
      // Try to parse as JSON
      if (rawText.trim().startsWith('{') || rawText.trim().startsWith('[')) {
        error = JSON.parse(rawText);
      } else {
        // Plain text error response
        error = { error: rawText || response.statusText };
      }
      // Log the full response for debugging (include message so it's visible when object is collapsed)
      const msg = error?.error ?? error?.message ?? (rawText || response.statusText);
      console.error(
        `API Error (${response.status}) from ${API_BASE_URL}${endpoint}:`,
        msg,
        { status: response.status, statusText: response.statusText, error, rawResponse: rawText.substring(0, 500) }
      );
    } catch (e) {
      // If we already threw a helpful error about API not running, re-throw it
      if (e instanceof Error && e.message.includes('API service is not running')) {
        throw e;
      }
      error = { error: rawText || response.statusText };
      console.error(`API Error (${response.status}): Failed to parse error response:`, e, "Raw text:", rawText.substring(0, 200));
    }
    let errorMessage =
      (typeof error?.error === "string" ? error.error : null) ||
      (typeof error?.message === "string" ? error.message : null) ||
      (typeof rawText === "string" && rawText.trim() ? rawText : null) ||
      response.statusText ||
      `API error: ${response.status}`;
    // If body was empty JSON "{}" or otherwise unhelpful, show a clear message for 5xx
    if (
      response.status >= 500 &&
      (!errorMessage || errorMessage === "{}" || errorMessage === "Internal Server Error")
    ) {
      errorMessage = `Server error (${response.status}). Check API service logs (cargo run -p api).`;
    }
    throw new Error(errorMessage);
  }

  return response.json();
}

/** Same as apiRequest but uses MOCK_API_BASE_URL (for admin/mock stack). */
async function mockApiRequest<T>(
  endpoint: string,
  options: RequestInit = {}
): Promise<T> {
  const response = await fetch(`${MOCK_API_BASE_URL}${endpoint}`, {
    ...options,
    headers: {
      'Content-Type': 'application/json',
      ...options.headers,
    },
  });

  if (!response.ok) {
    let error: any;
    let rawText = '';
    try {
      rawText = await response.text();
      if (rawText.includes('<!DOCTYPE html>') || rawText.includes('<html') || (response.status === 404 && rawText.includes('404'))) {
        throw new Error(
          `Mock API is not running on ${MOCK_API_BASE_URL}. Set NEXT_PUBLIC_MOCK_API_URL=http://localhost:3002 when using the mock stack.`
        );
      }
      if (rawText.trim().startsWith('{') || rawText.trim().startsWith('[')) {
        error = JSON.parse(rawText);
      } else {
        error = { error: rawText || response.statusText };
      }
    } catch (e) {
      if (e instanceof Error && e.message.includes('Mock API is not running')) throw e;
      error = { error: rawText || response.statusText };
    }
    const errorMessage = error?.error ?? error?.message ?? rawText ?? response.statusText;
    throw new Error(errorMessage || `API error: ${response.status}`);
  }

  return response.json();
}

export async function createMagicSession(data: {
  follower_wallet_address: string;
  magic_eoa_address: string;
  safe_proxy_address: string;
  clob_api_key: string;
  clob_api_secret: string;
  clob_api_passphrase: string;
  relationship_id?: string;
}): Promise<{ magic_session_id: string }> {
  // Validate required fields
  if (!data.clob_api_key || !data.clob_api_secret || !data.clob_api_passphrase) {
    throw new Error("CLOB API credentials are required. Please ensure your wallet is connected and API credentials are generated.");
  }
  
  // Log the request data (without sensitive info) for debugging
  console.log('Creating magic session with:', {
    follower_wallet_address: data.follower_wallet_address,
    magic_eoa_address: data.magic_eoa_address,
    safe_proxy_address: data.safe_proxy_address,
    has_creds: !!(data.clob_api_key && data.clob_api_secret && data.clob_api_passphrase),
    key_length: data.clob_api_key?.length || 0,
    secret_length: data.clob_api_secret?.length || 0,
    passphrase_length: data.clob_api_passphrase?.length || 0,
  });
  
  return apiRequest<{ magic_session_id: string }>('/magic-sessions', {
    method: 'POST',
    body: JSON.stringify(data),
  });
}

export async function createSessionKey(data: {
  follower_wallet_address: string;
  relationship_id?: string;
  expiry_days?: number;
  /** Required when creating key before a relationship (no relationship_id). */
  max_per_market_usdc?: number;
  max_total_exposure_usdc?: number;
  max_daily_loss_usdc?: number;
}): Promise<CreateSessionKeyResponse> {
  return apiRequest<CreateSessionKeyResponse>('/session-keys', {
    method: 'POST',
    body: JSON.stringify(data),
  });
}

export async function createRelationship(data: {
  follower_wallet: string;
  leader_id: string;
  allocation_usdc: number;
  max_per_market_usdc: number;
  max_total_exposure_usdc: number;
  max_daily_loss_usdc: number;
  max_slippage_bps?: number;
  min_liquidity_usdc?: number;
  user_email?: string;
  /** Required: session key ID (must be authorized on-chain first). */
  session_key_id: string;
}): Promise<{ relationship_id: string; status: string }> {
  return apiRequest<{ relationship_id: string; status: string }>('/copy', {
    method: 'POST',
    body: JSON.stringify(data),
  });
}

export async function activateRelationship(
  relationshipId: string,
  skipVerification: boolean = false
): Promise<void> {
  return apiRequest<void>(`/copy/${relationshipId}/activate`, {
    method: 'POST',
    body: JSON.stringify({ skip_verification: skipVerification }),
  });
}

export async function getLeaders(): Promise<Leader[]> {
  return apiRequest<Leader[]>('/leaders');
}

/** Get or create a leader by wallet/proxy address. Use when user pastes an address. */
export async function getOrCreateLeaderByAddress(leaderProxyAddr: string): Promise<Leader> {
  return apiRequest<Leader>('/leaders/by-address', {
    method: 'POST',
    body: JSON.stringify({ leader_proxy_addr: leaderProxyAddr.trim() }),
  });
}

export async function getRelationshipStatus(
  relationshipId: string
): Promise<RelationshipStatus> {
  return apiRequest<RelationshipStatus>(`/copy/${relationshipId}/status`);
}

export interface RelationshipListItem {
  id: string;
  leader_id: string;
  leader_display_name: string | null;
  leader_proxy_addr: string;
  status: string;
  allocation_usdc: string;
  max_per_market_usdc: string;
  max_total_exposure_usdc: string;
  max_daily_loss_usdc: string;
  max_slippage_bps: number;
  session_key_id: string | null;
  /** Session key Ethereum address when session_key_id is set (for Fund UI). */
  session_key_address: string | null;
  created_at: string;
  updated_at: string;
}

export async function getRelationships(followerWallet: string): Promise<RelationshipListItem[]> {
  const params = new URLSearchParams({ follower_wallet: followerWallet });
  return apiRequest<RelationshipListItem[]>(`/copy?${params.toString()}`);
}

export async function pauseRelationship(relationshipId: string): Promise<void> {
  return apiRequest<void>(`/copy/${relationshipId}/pause`, { method: 'POST' });
}

export async function deleteRelationship(
  relationshipId: string,
  followerWallet: string
): Promise<void> {
  const params = new URLSearchParams({ follower_wallet: followerWallet });
  return apiRequest<void>(`/copy/${relationshipId}?${params.toString()}`, {
    method: 'DELETE',
  });
}

export interface UpdateRelationshipRequest {
  allocation_usdc?: number;
  max_per_market_usdc?: number;
  max_total_exposure_usdc?: number;
  max_daily_loss_usdc?: number;
  max_slippage_bps?: number;
  /** Set a new session key for this relationship (e.g. after creating and authorizing a new key). */
  session_key_id?: string;
}

export async function updateRelationship(
  relationshipId: string,
  data: UpdateRelationshipRequest
): Promise<RelationshipStatus['relationship']> {
  return apiRequest<RelationshipStatus['relationship']>(`/copy/${relationshipId}`, {
    method: 'PATCH',
    body: JSON.stringify(data),
  });
}

export interface PositionDeltaItem {
  token_id: string;
  market_id: string;
  outcome: string;
  amount_delta: string;
}

export interface LeaderDeltaPayload {
  leader_id: string;
  leader_proxy_wallet: string;
  block_number: number;
  tx_hash: string;
  log_index: number;
  deltas: PositionDeltaItem[];
  observed_at_ms: number;
}

export interface LeaderDelta {
  id: number;
  leader_id: string;
  block_number: number;
  tx_hash: string;
  log_index: number;
  payload: LeaderDeltaPayload;
  observed_at: string;
}

export async function getLeaderDeltas(leaderId: string): Promise<LeaderDelta[]> {
  return apiRequest<LeaderDelta[]>(`/leaders/${leaderId}/deltas`);
}

/** Leader quality / high-frequency trading detection report. */
export interface LeaderQualityReport {
  leader_id: string;
  has_sufficient_data: boolean;
  high_frequency: boolean;
  max_trades_per_hour: number;
  trades_in_24h: number;
  median_interval_secs: number | null;
  burst_window_count: number;
  data_points: number;
  exceeded_thresholds: string[];
}

/** Get leader quality report (high-frequency trading detection). */
export async function getLeaderQuality(leaderId: string): Promise<LeaderQualityReport> {
  return apiRequest<LeaderQualityReport>(`/leaders/${leaderId}/quality`);
}

/** Check if a wallet exists (for determining if user is new or existing). */
export async function checkWalletExists(walletAddress: string): Promise<{ exists: boolean }> {
  const params = new URLSearchParams({ wallet_address: walletAddress });
  return apiRequest<{ exists: boolean }>(`/wallets/exists?${params.toString()}`);
}

/** Repair a session key's policy snapshot from its linked relationship. Fixes "Policy hash mismatch" for existing keys. */
export async function repairSessionKeyPolicy(sessionKeyId: string): Promise<{ session_key_id: string; message: string }> {
  return apiRequest<{ session_key_id: string; message: string }>(
    `/session-keys/${sessionKeyId}/repair-policy`,
    { method: 'POST' }
  );
}

/** Withdraw USDC.e from a session key back to a destination (e.g. Safe). Omit amount to withdraw full balance. */
export async function withdrawSessionKeyFunds(data: {
  session_key_id: string;
  destination: string;
  amount?: string;
}): Promise<{ tx_hash: string; amount: string; message: string }> {
  return apiRequest<{ tx_hash: string; amount: string; message: string }>(
    '/session-keys/withdraw',
    {
      method: 'POST',
      body: JSON.stringify({
        session_key_id: data.session_key_id,
        destination: data.destination,
        ...(data.amount != null && { amount: data.amount }),
      }),
    }
  );
}

// ============================================================================
// Discover / Whale Trade API
// ============================================================================

export interface WhaleTrade {
  trader_address: string;
  trader_name: string;
  market_question: string;
  side: string;
  outcome: string;
  usdc_size: number;
  price: number;
  timestamp: number;
  tx_hash: string | null;
  market_slug: string | null;
  market_icon: string | null;
}

export interface TraderPosition {
  market_question: string;
  outcome: string;
  size: number;
  avg_price: number;
  cur_price: number;
  pnl: number;
  current_value: number;
}

export interface TraderProfile {
  address: string;
  total_trades: number;
  total_volume_usdc: number;
  realized_pnl: number;
  total_pnl: number;
  win_rate: number;
  avg_trade_size_usdc: number;
  largest_trade_usdc: number;
  active_positions: number;
  positions: TraderPosition[];
  recent_trades: WhaleTrade[];
}

/** Fetch recent whale trades filtered by minimum USDC size. */
export async function getRecentWhaleTrades(params?: {
  min_usdc?: number;
  limit?: number;
}): Promise<WhaleTrade[]> {
  const searchParams = new URLSearchParams();
  if (params?.min_usdc != null) searchParams.set('min_usdc', String(params.min_usdc));
  if (params?.limit != null) searchParams.set('limit', String(params.limit));
  const qs = searchParams.toString();
  return apiRequest<WhaleTrade[]>(`/discover/recent-trades${qs ? `?${qs}` : ''}`);
}

/** Fetch a trader's full profile with stats and positions. */
export async function getTraderProfile(address: string): Promise<TraderProfile> {
  return apiRequest<TraderProfile>(`/discover/trader/${address}/profile`);
}

// ============================================================================
// Admin Mock Trading API
// ============================================================================

export interface MockAccountSummary {
  wallet_id: string;
  user_id: string;
  wallet_address: string;
  display_name: string | null;
  usdc_balance: string;
  initial_balance: string;
  position_count: number;
  relationship_count: number;
  created_at: string;
}

export interface MockPosition {
  token_id: string;
  market_id: string | null;
  market_question: string | null;
  outcome: string | null;
  balance: string;
}

export interface MockRelationship {
  id: string;
  leader_id: string;
  leader_display_name: string | null;
  leader_proxy_addr: string;
  status: string;
  allocation_usdc: string;
  session_key_id: string | null;
}

export interface MockAccountDetail {
  wallet_id: string;
  user_id: string;
  wallet_address: string;
  display_name: string | null;
  usdc_balance: string;
  initial_balance: string;
  created_at: string;
  positions: MockPosition[];
  relationships: MockRelationship[];
}

export interface MockFillInfo {
  exchange_order_id: string;
  token_id: string;
  side: string;
  filled_size: string;
  avg_price: string;
  fee_paid: string;
  fill_time: string;
}

export interface MockPerformance {
  wallet_id: string;
  usdc_balance: string;
  initial_balance: string;
  pnl: string;
  total_orders: number;
  filled_orders: number;
  total_fills: number;
  recent_fills: MockFillInfo[];
}

export interface SimulationConfig {
  base_slippage_bps: number;
  impact_per_1000_usdc_bps: number;
  liquidity_depth_usdc: string;
  min_fill_delay_ms: number;
  max_fill_delay_ms: number;
  min_chunks: number;
  max_chunks: number;
  fee_rate_bps: number;
}

/** Create a mock trading account. (Uses mock API when NEXT_PUBLIC_MOCK_API_URL is set.) */
export async function createMockAccount(data: {
  display_name?: string;
  initial_usdc: number;
}): Promise<MockAccountSummary> {
  return mockApiRequest<MockAccountSummary>('/admin/mock-accounts', {
    method: 'POST',
    body: JSON.stringify(data),
  });
}

/** List all mock trading accounts. */
export async function listMockAccounts(): Promise<MockAccountSummary[]> {
  return mockApiRequest<MockAccountSummary[]>('/admin/mock-accounts');
}

/** Get detailed info for a mock account. */
export async function getMockAccount(walletId: string): Promise<MockAccountDetail> {
  return mockApiRequest<MockAccountDetail>(`/admin/mock-accounts/${walletId}`);
}

/** Set mock USDC balance. */
export async function updateMockBalance(walletId: string, usdcBalance: number): Promise<{ wallet_id: string; usdc_balance: string }> {
  return mockApiRequest<{ wallet_id: string; usdc_balance: string }>(
    `/admin/mock-accounts/${walletId}/balance`,
    {
      method: 'PATCH',
      body: JSON.stringify({ usdc_balance: usdcBalance }),
    }
  );
}

/** Delete a mock account. */
export async function deleteMockAccount(walletId: string): Promise<{ deleted: boolean }> {
  return mockApiRequest<{ deleted: boolean }>(`/admin/mock-accounts/${walletId}`, {
    method: 'DELETE',
  });
}

/** Create a session key for a mock account. */
export async function createMockSessionKey(walletId: string, params?: {
  max_per_market_usdc?: number;
  max_total_exposure_usdc?: number;
  max_daily_loss_usdc?: number;
  expiry_days?: number;
}): Promise<{ session_key_id: string; public_key: string; policy_hash: string }> {
  return mockApiRequest(`/admin/mock-accounts/${walletId}/session-key`, {
    method: 'POST',
    body: JSON.stringify(params || {}),
  });
}

/** Create a copy relationship for a mock account (auto-activates). */
export async function createMockRelationship(walletId: string, data: {
  leader_id: string;
  allocation_usdc: number;
  leader_reference_usdc?: number;
  max_per_market_usdc?: number;
  max_total_exposure_usdc?: number;
  max_daily_loss_usdc?: number;
}): Promise<{ relationship_id: string; status: string }> {
  return mockApiRequest(`/admin/mock-accounts/${walletId}/relationship`, {
    method: 'POST',
    body: JSON.stringify(data),
  });
}

/** Delete a copy relationship via the mock API (use on admin/mock pages so request goes to 3002). */
export async function deleteRelationshipViaMockApi(
  relationshipId: string,
  followerWallet: string
): Promise<void> {
  const params = new URLSearchParams({ follower_wallet: followerWallet });
  return mockApiRequest<void>(`/copy/${relationshipId}?${params.toString()}`, {
    method: 'DELETE',
  });
}

/** Get mock simulation config. */
export async function getMockConfig(): Promise<SimulationConfig> {
  return mockApiRequest<SimulationConfig>('/admin/mock-config');
}

/** Update mock simulation config. */
export async function updateMockConfig(config: SimulationConfig): Promise<SimulationConfig> {
  return mockApiRequest<SimulationConfig>('/admin/mock-config', {
    method: 'PUT',
    body: JSON.stringify(config),
  });
}

/** Get mock account performance data. */
export async function getMockPerformance(walletId: string): Promise<MockPerformance> {
  return mockApiRequest<MockPerformance>(`/admin/mock-accounts/${walletId}/performance`);
}

/** Get leaders from the mock API (use on admin/mock page when mock stack is running). */
export async function getLeadersFromMockApi(): Promise<Leader[]> {
  return mockApiRequest<Leader[]>('/leaders');
}

/** Get all leaders via admin endpoint (includes inactive). Use for mock admin dropdown so list is populated from DB. */
export async function getAdminLeaders(): Promise<Leader[]> {
  return mockApiRequest<Leader[]>('/admin/leaders');
}

// ============================================================================
// Leaderboard API
// ============================================================================

export interface LeaderboardTrader {
  id: string;
  proxy_wallet: string;
  username: string | null;
  profile_image: string | null;
  x_username: string | null;
  leaderboard_rank: number | null;
  category: string;
  primary_category: string;
  total_pnl: number;
  total_volume: number;
  roi: number | null;
  roi_percent: number | null;
  win_rate: number | null;
  sharpe_ratio: number | null;
  sortino_ratio: number | null;
  max_drawdown: number | null;
  profit_factor: number | null;
  copy_score: number | null;
  trade_count: number | null;
  avg_trade_size: number | null;
  tier: string | null;
  red_flags: string[];
  recommendation: string | null;
  track_record_days: number | null;
  copiers_count: number;
  last_trade_at: string | null;
  is_active: boolean;
}

export interface LeaderboardResponse {
  traders: LeaderboardTrader[];
  total: number;
  categories: string[];
}

export type LeaderboardSortBy = 'pnl' | 'roi' | 'win_rate' | 'sharpe' | 'copy_score' | 'copiers' | 'trade_count';

/** Fetch leaderboard with optional category, sort, and pagination filters. */
export async function getLeaderboard(params?: {
  category?: string;
  sort_by?: LeaderboardSortBy;
  limit?: number;
  offset?: number;
  min_pnl?: number;
}): Promise<LeaderboardResponse> {
  const searchParams = new URLSearchParams();
  if (params?.category) searchParams.set('category', params.category);
  if (params?.sort_by) searchParams.set('sort_by', params.sort_by);
  if (params?.limit) searchParams.set('limit', params.limit.toString());
  if (params?.offset) searchParams.set('offset', params.offset.toString());
  if (params?.min_pnl) searchParams.set('min_pnl', params.min_pnl.toString());
  const qs = searchParams.toString();
  return apiRequest<LeaderboardResponse>(`/leaderboard${qs ? `?${qs}` : ''}`);
}

/** Trigger a background leaderboard sync (fetch + enrich from PolyVision). */
export async function syncLeaderboard(): Promise<{ status: string; message: string }> {
  return apiRequest('/leaderboard/sync', { method: 'POST' });
}

// ============================================================================
// Portfolio (dashboard endpoint)
// ============================================================================

export interface PortfolioPosition {
  asset: string;
  condition_id: string;
  title: string;
  outcome: string;
  outcome_index: number;
  size: number;
  avg_price: number;
  cur_price: number;
  current_value: number;
  initial_value: number;
  unrealized_pnl: number;
  realized_pnl: number;
  total_pnl: number;
}

export interface PortfolioOrder {
  id: string;
  token_id: string;
  market_question: string | null;
  outcome: string | null;
  side: string;
  size: number;
  limit_price: number;
  status: string;
  filled_size: number;
  avg_fill_price: number | null;
  created_at: string;
  updated_at: string;
}

export interface PortfolioSummary {
  total_value: number;
  total_unrealized_pnl: number;
  total_realized_pnl: number;
  total_pnl: number;
  position_count: number;
  allocation_usdc: number;
}

export interface PortfolioResponse {
  session_key_address: string | null;
  positions: PortfolioPosition[];
  orders: PortfolioOrder[];
  summary: PortfolioSummary;
}

export async function getPortfolio(
  relationshipId: string
): Promise<PortfolioResponse> {
  return apiRequest<PortfolioResponse>(`/portfolio/${relationshipId}`);
}

export interface PortfolioHistoryPoint {
  timestamp: string;
  value: number;
  pnl: number;
}

export interface PortfolioHistoryResponse {
  points: PortfolioHistoryPoint[];
  allocation_usdc: number;
  period: string;
}

export async function getPortfolioHistory(
  relationshipId: string,
  period: string = "1W"
): Promise<PortfolioHistoryResponse> {
  return apiRequest<PortfolioHistoryResponse>(
    `/portfolio/${relationshipId}/history?period=${period}`
  );
}
