const API_BASE_URL = process.env.NEXT_PUBLIC_API_URL || 'http://localhost:3000';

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
    const error = await response.json().catch(() => ({ error: response.statusText }));
    throw new Error(error.error || `API error: ${response.status}`);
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
  return apiRequest<{ magic_session_id: string }>('/magic-sessions', {
    method: 'POST',
    body: JSON.stringify(data),
  });
}

export async function createSessionKey(data: {
  follower_wallet_address: string;
  relationship_id?: string;
  expiry_days?: number;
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

export async function getRelationshipStatus(
  relationshipId: string
): Promise<RelationshipStatus> {
  return apiRequest<RelationshipStatus>(`/copy/${relationshipId}/status`);
}
