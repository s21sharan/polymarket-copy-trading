# Polymarket Copy Trading MVP (1 Leader → 1 Follower) — Engineering Spec

**Goal:** Always-on “offline” copy trading with **bounded-risk** automation, designed for parallel development.

## Non-negotiable product rules
- **One leader per follower relationship** (MVP).
- **Offline trading ON**: system can trade when user device is offline.
- **Non-custodial (bounded delegation):** servers do **not** hold the user’s master key. Server uses a **permissioned session key** whose power is limited by wallet/account policy + server-side risk rules.
- **Event-driven & idempotent:** no duplicate orders; deterministic recovery.

---

## Architecture overview

```mermaid
flowchart LR
  subgraph UI[Frontend]
    A[Discover Leader]
    B[Copy Setup]
    C[Live Status]
  end

  subgraph API["API Service - Axum"]
    API1[Auth + Users]
    API2[Leader Directory]
    API3[Copy Relationship API]
    API4[Settings + Risk Caps]
  end

  subgraph Core[Core Trading Plane]
    W1["Chain Watcher\nPolygon logs"]
    E1["Portfolio Engine\nTarget positions"]
    R1["Risk Engine\nCaps + guards"]
    X1["Execution Engine\nPrice + order intents"]
    M1["CLOB WS Client\nbook + fills"]
    O1["Order Router\nidempotent submit"]
    K1["Session Key Signer\nHSM/KMS-backed"]
    RC1["Reconciler\ndrift + resync"]
  end

  subgraph Data[Data Layer]
    PG[(Postgres)]
    RD[("Redis\nCache + Streams")]
  end

  subgraph Ext[External]
    RPC[Polygon RPC WS/HTTP]
    CLOB["Polymarket CLOB\nWS + REST"]
  end

  UI --> API
  API --> PG
  API --> RD

  W1 <--> RPC
  W1 --> RD
  W1 --> PG

  M1 <--> CLOB
  M1 --> RD

  RD --> E1
  PG --> E1
  E1 --> R1
  R1 --> X1
  X1 --> O1
  O1 --> K1
  O1 --> CLOB

  RC1 --> PG
  RC1 --> RD
  RC1 --> RPC
  RC1 --> CLOB
```

---

## Module boundaries (parallelizable)

### Services
- `api` (Axum): auth, leader directory, relationship + caps CRUD, pause/resume, status
- `chain_watcher`: Polygon log subscriber → emits `LeaderDeltaV1`
- `portfolio_engine`: consumes deltas → emits `RebalancePlanV1`
- `execution_engine`: consumes plans → emits `OrderIntentV1`
- `order_router`: idempotent signer + submitter; emits `OrderSubmitResultV1`
- `signer`: session-key signing service (HSM/KMS-backed preferred)
- `reconciler`: periodic truth sync + drift correction; emits new plans when needed
- `clob_ws`: market data + fills via websocket; emits `FillEventV1`

### Shared crates
- `contracts`: message contracts + JSON schema
- `portfolio`: position math, scaling rules, drift math
- `risk`: caps/guards
- `clob`: WS + REST clients, retries, auth
- `chain`: event decoding + token/market mapping
- `signing`: typed-data builders + signer trait

---

## Data interfaces (Redis Streams topics)

Topics:
1. `leader.delta.v1`
2. `portfolio.rebalance_plan.v1`
3. `execution.order_intent.v1`
4. `execution.order_submit_result.v1`
5. `execution.fill_event.v1`
6. `system.alert.v1`

### Contract: LeaderDeltaV1
```json
{
  "schema": "LeaderDeltaV1",
  "leader_id": "ldr_123",
  "leader_proxy_wallet": "0x...",
  "block_number": 12345678,
  "tx_hash": "0x...",
  "log_index": 42,
  "deltas": [
    {
      "token_id": "pm_token_987",
      "market_id": "mkt_555",
      "outcome": "YES",
      "amount_delta": "12.5000"
    }
  ],
  "observed_at_ms": 1730000000000
}
```

### Contract: RebalancePlanV1
```json
{
  "schema": "RebalancePlanV1",
  "relationship_id": "rel_abc",
  "leader_id": "ldr_123",
  "follower_id": "fol_999",
  "scale": "0.37",
  "targets": [
    {
      "token_id": "pm_token_987",
      "market_id": "mkt_555",
      "target_position": "4.6250",
      "current_position": "3.1000",
      "desired_delta": "1.5250"
    }
  ],
  "reason": "leader_delta",
  "plan_id": "plan_uuid",
  "created_at_ms": 1730000001000
}
```

### Contract: OrderIntentV1
```json
{
  "schema": "OrderIntentV1",
  "plan_id": "plan_uuid",
  "relationship_id": "rel_abc",
  "client_order_id": "coid_uuid",
  "market_id": "mkt_555",
  "token_id": "pm_token_987",
  "side": "BUY",
  "size": "1.5000",
  "order_type": "FAK",
  "limit_price": "0.62",
  "max_slippage_bps": 75,
  "expires_at_ms": 1730000002500
}
```

### Contract: SignedOrderV1
```json
{
  "schema": "SignedOrderV1",
  "client_order_id": "coid_uuid",
  "follower_proxy_wallet": "0x...",
  "typed_data": { "domain": {}, "types": {}, "message": {} },
  "signature": "0x...",
  "signing_key_id": "sesskey_777",
  "signed_at_ms": 1730000002000
}
```

### Contract: OrderSubmitResultV1
```json
{
  "schema": "OrderSubmitResultV1",
  "client_order_id": "coid_uuid",
  "status": "ACCEPTED",
  "exchange_order_id": "pm_ord_123",
  "submitted_at_ms": 1730000002100,
  "error": null
}
```

### Contract: FillEventV1
```json
{
  "schema": "FillEventV1",
  "exchange_order_id": "pm_ord_123",
  "client_order_id": "coid_uuid",
  "token_id": "pm_token_987",
  "side": "BUY",
  "filled_size": "1.2000",
  "avg_price": "0.621",
  "fee_paid": "0.0031",
  "fill_time_ms": 1730000002400
}
```

---

# Postgres schema (DDL)

> Notes:
> - Uses `uuid` for internal IDs.
> - Uses `numeric` for money/size to avoid float drift.
> - Uses **idempotency constraints** so workers can retry safely.

## Extensions
```sql
CREATE EXTENSION IF NOT EXISTS pgcrypto;
CREATE EXTENSION IF NOT EXISTS citext;
```

## Enums
```sql
DO $$ BEGIN
  CREATE TYPE relationship_status AS ENUM ('ACTIVE','PAUSED','STOPPED');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE order_status AS ENUM
    ('CREATED','SIGNED','SUBMITTED','ACCEPTED','REJECTED','PARTIALLY_FILLED','FILLED','CANCELED','FAILED','EXPIRED');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE plan_reason AS ENUM ('leader_delta','drift_correction','manual_rebalance','startup_resync');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE side_type AS ENUM ('BUY','SELL');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE outcome_type AS ENUM ('YES','NO','OTHER');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;
```

## Users & wallets
```sql
CREATE TABLE IF NOT EXISTS users (
  id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  email             citext UNIQUE,
  created_at        timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS wallets (
  id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id           uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  chain             text NOT NULL DEFAULT 'polygon',
  wallet_address    text NOT NULL,
  wallet_kind       text NOT NULL, -- 'safe_proxy' | 'eoa' | 'erc4337' ...
  created_at        timestamptz NOT NULL DEFAULT now(),
  UNIQUE(chain, wallet_address)
);
CREATE INDEX IF NOT EXISTS wallets_user_id_idx ON wallets(user_id);
```

## Leaders
```sql
CREATE TABLE IF NOT EXISTS leaders (
  id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  display_name        text,
  leader_wallet_id    uuid REFERENCES wallets(id) ON DELETE SET NULL, -- optional
  leader_proxy_addr   text NOT NULL,   -- proxy wallet being mirrored
  source              text NOT NULL DEFAULT 'onchain',
  is_active           boolean NOT NULL DEFAULT true,
  created_at          timestamptz NOT NULL DEFAULT now(),
  UNIQUE(leader_proxy_addr)
);
CREATE INDEX IF NOT EXISTS leaders_active_idx ON leaders(is_active);
```

## Copy relationships (1 leader per follower)
```sql
CREATE TABLE IF NOT EXISTS copy_relationships (
  id                        uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  follower_user_id          uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  follower_wallet_id        uuid NOT NULL REFERENCES wallets(id) ON DELETE CASCADE,
  leader_id                 uuid NOT NULL REFERENCES leaders(id) ON DELETE CASCADE,
  status                    relationship_status NOT NULL DEFAULT 'PAUSED',

  -- Allocation + scaling
  allocation_usdc           numeric(38, 8) NOT NULL, -- follower bankroll allocated to this relationship
  leader_reference_usdc     numeric(38, 8),          -- cached reference for scale computation (optional)
  scale_mode                text NOT NULL DEFAULT 'proportional', -- MVP: proportional only

  -- Risk caps (MVP)
  max_per_market_usdc       numeric(38, 8) NOT NULL,
  max_total_exposure_usdc   numeric(38, 8) NOT NULL,
  max_daily_loss_usdc       numeric(38, 8) NOT NULL,
  max_slippage_bps          int NOT NULL DEFAULT 75,
  min_liquidity_usdc        numeric(38, 8) NOT NULL DEFAULT 500,

  -- Session key linkage
  session_key_id            uuid,          -- references session_keys.id
  session_key_required      boolean NOT NULL DEFAULT true,

  created_at                timestamptz NOT NULL DEFAULT now(),
  updated_at                timestamptz NOT NULL DEFAULT now(),

  UNIQUE(follower_wallet_id, leader_id)
);
CREATE INDEX IF NOT EXISTS copy_relationships_status_idx ON copy_relationships(status);
CREATE INDEX IF NOT EXISTS copy_relationships_leader_idx ON copy_relationships(leader_id);
```

## Session keys (delegated trading)
```sql
CREATE TABLE IF NOT EXISTS session_keys (
  id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  follower_wallet_id  uuid NOT NULL REFERENCES wallets(id) ON DELETE CASCADE,
  public_key          text NOT NULL,
  key_handle          text NOT NULL,        -- reference into KMS/HSM or encrypted blob identifier
  valid_from          timestamptz NOT NULL DEFAULT now(),
  valid_until         timestamptz NOT NULL, -- MUST expire
  revoked_at          timestamptz,
  policy_hash         text NOT NULL,        -- hash of enforced policy/caps allowlist
  created_at          timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS session_keys_wallet_idx ON session_keys(follower_wallet_id);
CREATE INDEX IF NOT EXISTS session_keys_valid_idx ON session_keys(valid_until, revoked_at);
```

## Markets & tokens (minimal cache)
```sql
CREATE TABLE IF NOT EXISTS markets (
  id                 text PRIMARY KEY,      -- "mkt_..."
  question           text,
  is_active          boolean NOT NULL DEFAULT true,
  created_at         timestamptz NOT NULL DEFAULT now(),
  updated_at         timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS market_tokens (
  token_id           text PRIMARY KEY,      -- "pm_token_..."
  market_id          text NOT NULL REFERENCES markets(id) ON DELETE CASCADE,
  outcome            outcome_type NOT NULL DEFAULT 'OTHER',
  decimals           int NOT NULL DEFAULT 6
);
CREATE INDEX IF NOT EXISTS market_tokens_market_idx ON market_tokens(market_id);
```

## Positions snapshots (cached truth)
```sql
CREATE TABLE IF NOT EXISTS positions (
  id                 bigserial PRIMARY KEY,
  owner_wallet_addr  text NOT NULL,
  token_id           text NOT NULL REFERENCES market_tokens(token_id) ON DELETE CASCADE,
  balance            numeric(38, 8) NOT NULL,
  last_block         bigint,
  updated_at         timestamptz NOT NULL DEFAULT now(),
  UNIQUE(owner_wallet_addr, token_id)
);
CREATE INDEX IF NOT EXISTS positions_owner_idx ON positions(owner_wallet_addr);
```

## Leader deltas (idempotent)
```sql
CREATE TABLE IF NOT EXISTS leader_deltas (
  id                bigserial PRIMARY KEY,
  leader_id         uuid NOT NULL REFERENCES leaders(id) ON DELETE CASCADE,
  block_number      bigint NOT NULL,
  tx_hash           text NOT NULL,
  log_index         int NOT NULL,
  payload           jsonb NOT NULL,
  observed_at       timestamptz NOT NULL DEFAULT now(),
  UNIQUE(tx_hash, log_index)
);
CREATE INDEX IF NOT EXISTS leader_deltas_leader_block_idx ON leader_deltas(leader_id, block_number);
```

## Rebalance plans
```sql
CREATE TABLE IF NOT EXISTS rebalance_plans (
  id                 uuid PRIMARY KEY,
  relationship_id    uuid NOT NULL REFERENCES copy_relationships(id) ON DELETE CASCADE,
  reason             plan_reason NOT NULL,
  created_at         timestamptz NOT NULL DEFAULT now(),
  payload            jsonb NOT NULL
);
CREATE INDEX IF NOT EXISTS rebalance_plans_rel_created_idx ON rebalance_plans(relationship_id, created_at DESC);
```

## Orders (idempotency anchor)
```sql
CREATE TABLE IF NOT EXISTS orders (
  id                   uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  client_order_id      uuid NOT NULL, -- from OrderIntent
  relationship_id      uuid NOT NULL REFERENCES copy_relationships(id) ON DELETE CASCADE,
  plan_id              uuid REFERENCES rebalance_plans(id) ON DELETE SET NULL,
  token_id             text NOT NULL REFERENCES market_tokens(token_id) ON DELETE RESTRICT,
  market_id            text NOT NULL REFERENCES markets(id) ON DELETE RESTRICT,
  side                 side_type NOT NULL,
  size                 numeric(38, 8) NOT NULL,
  limit_price          numeric(38, 8) NOT NULL,
  order_type           text NOT NULL DEFAULT 'FAK',
  max_slippage_bps     int NOT NULL,
  expires_at           timestamptz NOT NULL,

  status               order_status NOT NULL DEFAULT 'CREATED',
  exchange_order_id    text,
  last_error           text,

  created_at           timestamptz NOT NULL DEFAULT now(),
  updated_at           timestamptz NOT NULL DEFAULT now(),

  UNIQUE(client_order_id)
);
CREATE INDEX IF NOT EXISTS orders_rel_status_idx ON orders(relationship_id, status);
CREATE INDEX IF NOT EXISTS orders_exchange_idx ON orders(exchange_order_id);
```

## Fills
```sql
CREATE TABLE IF NOT EXISTS fills (
  id                   bigserial PRIMARY KEY,
  exchange_order_id    text NOT NULL,
  client_order_id      uuid,
  token_id             text NOT NULL REFERENCES market_tokens(token_id) ON DELETE RESTRICT,
  side                 side_type NOT NULL,
  filled_size          numeric(38, 8) NOT NULL,
  avg_price            numeric(38, 8) NOT NULL,
  fee_paid             numeric(38, 8) NOT NULL DEFAULT 0,
  fill_time            timestamptz NOT NULL,
  raw_payload          jsonb,
  UNIQUE(exchange_order_id, fill_time, filled_size)
);
CREATE INDEX IF NOT EXISTS fills_client_order_idx ON fills(client_order_id);
CREATE INDEX IF NOT EXISTS fills_token_time_idx ON fills(token_id, fill_time DESC);
```

## Daily risk accounting (MVP)
```sql
CREATE TABLE IF NOT EXISTS daily_risk (
  id                   bigserial PRIMARY KEY,
  relationship_id      uuid NOT NULL REFERENCES copy_relationships(id) ON DELETE CASCADE,
  day                  date NOT NULL,
  realized_pnl_usdc    numeric(38, 8) NOT NULL DEFAULT 0,
  fees_usdc            numeric(38, 8) NOT NULL DEFAULT 0,
  notional_traded_usdc numeric(38, 8) NOT NULL DEFAULT 0,
  updated_at           timestamptz NOT NULL DEFAULT now(),
  UNIQUE(relationship_id, day)
);
CREATE INDEX IF NOT EXISTS daily_risk_day_idx ON daily_risk(day);
```

## Triggers for updated_at (optional)
```sql
CREATE OR REPLACE FUNCTION set_updated_at()
RETURNS TRIGGER AS $$
BEGIN
  NEW.updated_at = now();
  RETURN NEW;
END; $$ LANGUAGE plpgsql;

DO $$ BEGIN
  CREATE TRIGGER copy_relationships_set_updated_at
  BEFORE UPDATE ON copy_relationships
  FOR EACH ROW EXECUTE FUNCTION set_updated_at();
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TRIGGER orders_set_updated_at
  BEFORE UPDATE ON orders
  FOR EACH ROW EXECUTE FUNCTION set_updated_at();
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TRIGGER markets_set_updated_at
  BEFORE UPDATE ON markets
  FOR EACH ROW EXECUTE FUNCTION set_updated_at();
EXCEPTION WHEN duplicate_object THEN NULL; END $$;
```

---

# Sequence diagram (leader action → follower fill)

```mermaid
sequenceDiagram
  autonumber
  participant L as Leader Proxy Wallet
  participant P as Polygon RPC (WS)
  participant CW as Chain Watcher
  participant RDS as Redis Streams
  participant PE as Portfolio Engine
  participant RE as Risk Engine
  participant EE as Execution Engine
  participant OR as Order Router
  participant SG as Signer (Session Key)
  participant CWS as CLOB WS
  participant C as CLOB REST

  L->>P: ERC-1155 TransferSingle/Batch (position change)
  P-->>CW: Log event (near real-time)
  CW->>RDS: Publish LeaderDeltaV1
  CW->>PG: Upsert leader_deltas + positions cache (idempotent)

  RDS-->>PE: Consume LeaderDeltaV1
  PE->>PG: Load follower settings + snapshots
  PE->>RDS: Publish RebalancePlanV1 (plan_id)

  RDS-->>EE: Consume RebalancePlanV1
  EE->>RE: Evaluate caps + guards
  RE-->>EE: Approved deltas or Blocked(reason)
  EE->>RDS: Publish OrderIntentV1 (client_order_id)

  RDS-->>OR: Consume OrderIntentV1
  OR->>PG: Insert orders row (UNIQUE client_order_id)
  OR->>SG: Sign typed-data for order intent
  SG-->>OR: SignedOrderV1
  OR->>C: POST /order (signed payload)
  C-->>OR: order accepted + exchange_order_id
  OR->>PG: Update order status ACCEPTED

  CWS-->>OR: Fill event (user channel)
  OR->>PG: Insert fills + update order status FILLED/PARTIALLY_FILLED
  OR->>RDS: Publish FillEventV1
```

---

## Latency budgets (targets)
These are practical engineering targets to maintain your “fastest” claim.

- **T0: leader tx mined → log delivered to Chain Watcher:** 150–800 ms (WS + provider dependent)
- **CW publish + PE compute:** 10–50 ms typical
- **EE pricing + risk + intent:** 5–30 ms typical
- **Signer round-trip:** 5–30 ms typical (HSM/KMS can add variance)
- **REST submit to CLOB:** 50–250 ms typical
- **Fill:** market dependent (instant to seconds)

**MVP SLO:** 95% of “small delta” rebalances should submit an order within **< 1.5s** of the leader log being observed (not filled; submitted).

---

## Implementation notes (MVP safety)
1. **Idempotency is the spine**
   - `leader_deltas` unique on `{tx_hash, log_index}`
   - `orders` unique on `{client_order_id}`
   - fills unique on `{exchange_order_id, fill_time, filled_size}`

2. **Staleness guard**
   - If book data for market is older than (e.g.) 1200ms → do not trade; emit alert.

3. **Mandatory caps if offline**
   - `max_per_market_usdc`, `max_total_exposure_usdc`, `max_daily_loss_usdc` are required.
   - If missing → relationship cannot be ACTIVE.

4. **Kill switch**
   - API: pause relationship immediately (server stops producing intents)
   - Wallet-level: revoke session key policy (trustless stop; outside MVP UI but must exist)

---

## Minimal “done” criteria per service (MVP)

### Chain Watcher
- Subscribes to logs; emits `LeaderDeltaV1`
- Writes `leader_deltas` + updates `positions` for leader proxy addr
- Reconnect + catch-up block range

### Portfolio Engine
- Consumes deltas; loads follower settings + follower positions
- Emits `RebalancePlanV1` with computed `desired_delta`

### Execution Engine
- Converts desired_delta → `OrderIntentV1`
- Uses best bid/ask cache; enforces slippage bps
- Emits intent and nothing else (keeps boundary clean)

### Order Router
- Idempotent insert/update in `orders`
- Calls signer; submits REST; updates status
- Consumes fills; updates `fills` + final order state

### Signer
- Signs EIP-712 typed data given `session_key_id`
- Enforces local policy hash match + validity window

### Reconciler
- Periodically checks drift; emits drift correction plans

---

## Appendix: quick ER view (conceptual)

```mermaid
erDiagram
  users ||--o{ wallets : has
  leaders ||--o{ copy_relationships : mirrored_by
  wallets ||--o{ copy_relationships : follower_wallet
  wallets ||--o{ session_keys : delegates
  copy_relationships ||--o{ rebalance_plans : creates
  rebalance_plans ||--o{ orders : spawns
  orders ||--o{ fills : results_in
  markets ||--o{ market_tokens : contains
  market_tokens ||--o{ positions : held_as
```
