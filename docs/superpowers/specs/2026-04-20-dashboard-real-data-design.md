# Dashboard Real Portfolio Data — Design Spec

**Date:** 2026-04-20
**Status:** Approved
**Scope:** Wire real Polymarket position data into the dashboard for the logged-in copy-trade wallet.

---

## Problem

The dashboard currently shows placeholder data. `usePositions` and `useOrders` are stubs returning empty arrays. The PortfolioHero shows USDC balance but no position value or P&L. The backend has no endpoints for `/positions` or `/orders`.

## Key Discovery

The **session key address** (stored as `session_keys.public_key`) holds all Polymarket positions. The order_router uses the session key as both maker and signer (`order_processor.rs:142`). To fetch live positions, we query the Polymarket Data API at `GET /positions?user={session_key_address}`.

The backend already has a working `PolymarketClient::get_positions()` method used by the discover trader profile flow.

## Architecture: Approach A — Proxy Through API

All data flows through the backend API. The frontend never calls Polymarket directly. This keeps the session key address private and follows the existing discover profile pattern.

---

## 1. Backend: New Endpoint

### `GET /portfolio/:relationship_id`

Single endpoint returning everything the dashboard needs.

**Handler:** `get_portfolio` in `services/api/src/handlers.rs`

**Flow:**
1. Look up relationship via `get_relationship(pool, relationship_id)`
2. JOIN `session_keys` to get `public_key` from `session_key_id`
3. Call `PolymarketClient::get_positions(public_key)` — Polymarket Data API
4. Query `orders` table for recent orders (last 50), JOINing `markets` for `market_question`
5. Compute summary aggregates from position data
6. Return combined response

**Response shape:**
```json
{
  "session_key_address": "0x...",
  "positions": [
    {
      "asset": "token_id",
      "condition_id": "0x...",
      "title": "FED rate cut June",
      "outcome": "Yes",
      "outcome_index": 0,
      "size": 3200.0,
      "avg_price": 0.71,
      "cur_price": 0.74,
      "current_value": 2368.0,
      "initial_value": 2272.0,
      "unrealized_pnl": 96.0,
      "realized_pnl": 0.0,
      "total_pnl": 96.0
    }
  ],
  "orders": [
    {
      "id": "uuid",
      "token_id": "...",
      "market_question": "Will the FED cut rates in June?",
      "outcome": "Yes",
      "side": "BUY",
      "size": 3200.0,
      "limit_price": 0.71,
      "status": "FILLED",
      "filled_size": 3200.0,
      "avg_fill_price": 0.71,
      "created_at": "2026-04-20T...",
      "updated_at": "2026-04-20T..."
    }
  ],
  "summary": {
    "total_value": 12450.80,
    "total_unrealized_pnl": 495.68,
    "total_realized_pnl": 1429.00,
    "total_pnl": 1924.68,
    "position_count": 7,
    "allocation_usdc": 10000.00
  }
}
```

**Route registration:** `services/api/src/main.rs` — add `.route("/portfolio/:id", get(handlers::get_portfolio))`

**New types in `types.rs`:**
- `PortfolioResponse { session_key_address, positions, orders, summary }`
- `PortfolioPosition` — maps from `PositionRecord` fields
- `PortfolioOrder` — extends `OrderSummary` with `market_question` and `outcome`
- `PortfolioSummary` — computed aggregates

**Error cases:**
- Relationship not found → 404
- No session key on relationship → return empty positions, orders from DB only
- Polymarket API failure → return error for positions, still return DB orders

---

## 2. Frontend: Data Flow

### Remove `usePositions` and `useOrders` hooks
They become redundant. Delete `frontend/hooks/usePositions.ts` and `frontend/hooks/useOrders.ts`.

### Rewrite `usePortfolio` hook
```typescript
usePortfolio(relationshipId: string | undefined) → {
  portfolio: {
    positions: PortfolioPosition[];
    orders: PortfolioOrder[];
    summary: PortfolioSummary;
    sessionKeyAddress: string;
  } | null;
  isLoading: boolean;
  error: string | undefined;
}
```
- Calls `GET /portfolio/:relationship_id`
- Polls every 30 seconds
- Returns null when no relationshipId

### Update `api.ts`
- Add `getPortfolio(relationshipId): Promise<PortfolioResponse>`
- Remove `getPositions()` and `getOrders()` (unused backend endpoints)
- Add TypeScript interfaces matching the backend response

### Component data flow
```
DashboardOverviewPage
  ├── usePortfolio(relationshipId) → { positions, orders, summary }
  ├── useUsdcBalance(safeAddress) → { balance }
  │
  ├── PortfolioHero
  │     props: summary, usdcBalance
  │     displays: total value, daily change, chart, KPIs
  │
  ├── PositionsList
  │     props: positions (from usePortfolio)
  │     displays: 3-column .tc cards
  │
  ├── OrderHistory
  │     props: orders (from usePortfolio)
  │     displays: table rows
  │
  └── Sidebar
        ├── Risk meter (computed from summary vs allocation)
        └── Leader card (from relationship data)
```

---

## 3. Dashboard Layout — Match Design "Classic" Variant

### Structure change
Current: full-width hero → KPI row → 2/3 positions + 1/3 sidebar
Design: `1.7fr 1fr` top grid (hero + sidebar) → Live Mirrors section → Trade Activity section

### Top row (1.7fr / 1fr grid)

**Left — Portfolio Hero (inside `.app-frame`):**
- Label: `"Portfolio · copying @{leader_name}"` (mono, 11px, #9AA09A)
- Balance: 88px Instrument Serif, `$<span class="hl">{total_value}</span>` with cents in 48px #9AA09A
- Status: `"▲ +${total_pnl} · +{pct}% today"` in lime, with `<LiveDot/>`
- Period pills: top-right corner (1H/1D/1W/1M/6M/1Y/ALL) — visual only for now
- BigChart: seeded from sessionKeyAddress, h=220
- KPI row: 4-column grid inside the hero frame
  - Realized P&L → `summary.total_realized_pnl`
  - Unrealized → `summary.total_unrealized_pnl`
  - Projected → `"--"` (no data source)
  - Net change → `summary.total_pnl`

**Right — Sidebar stack:**
- Portfolio Risk (`.app-frame`): bar width = `(total_value / allocation_usdc) * 100%`, capped at 100%. Labels: LOW / MODERATE / HIGH. Session key status line.
- Leader Card (`.app-frame`): Avatar, leader name/address, mini stats grid (ROI, WIN RATE, SHARPE, COPIERS from leaderboard data if available, else "--"), sparkline, "Adjust copy settings" button.

### Live Mirrors section
- Section header with kicker `"[ POSITIONS · {count} OPEN ]"` and "View all" button
- 3-column grid of `.tc .lift` cards, each showing:
  - Side pill (outcome, lime for YES, gray for NO)
  - Timestamp (relative)
  - Market title (15px, font-weight 500)
  - Sparkline (seeded from asset token_id)
  - Size + entry price (mono, 12px)
  - P&L in large serif (lime for positive, danger for negative)

### Trade Activity section
- Section header with kicker `"[ 24H ACTIVITY FEED ]"`
- `.app-frame` with grid rows: `80px 1.4fr 1fr 1fr 120px`
  - Time (relative), market name, side pill, size @ price, P&L

### Data mapping
| UI Element | Data Source |
|---|---|
| Balance | `summary.total_value + usdcBalance` |
| Today change | `summary.total_pnl` (approximation) |
| Position cards | `positions[]` from Polymarket API |
| Activity rows | `orders[]` from DB |
| Risk bar width | `summary.total_value / summary.allocation_usdc` |
| Leader stats | From relationship status (if leaderboard data unavailable, show "--") |

### Chart
Seeded BigChart (no historical portfolio data available). Seed = `sessionKeyAddress` for per-user determinism. Period pills are visual-only placeholders.

---

## 4. Testing

### Backend
- Unit test: `get_portfolio` handler with mocked DB + mocked Polymarket client
- Test: relationship with no session key returns empty positions
- Test: Polymarket API failure returns error for positions but still includes orders
- Test: summary aggregation math (sum of current_value, PnL fields)

### Frontend
- Verify `usePortfolio` hook polls and updates
- Verify empty state when no relationship
- Verify loading skeleton
- Verify positions render as cards with correct P&L coloring
- Verify orders render in activity table

---

## 5. Files Changed

### Backend (Rust)
- `services/api/src/main.rs` — add route
- `services/api/src/handlers.rs` — add `get_portfolio` handler
- `services/api/src/types.rs` — add response types
- `services/api/src/db.rs` — add query for session key address + orders with market names

### Frontend (TypeScript/React)
- `frontend/lib/api.ts` — add `getPortfolio()`, types, remove old stubs
- `frontend/hooks/usePortfolio.ts` — rewrite to call new endpoint
- `frontend/hooks/usePositions.ts` — delete
- `frontend/hooks/useOrders.ts` — delete
- `frontend/app/dashboard/page.tsx` — redesign layout to match Classic variant
- `frontend/components/PortfolioHero.tsx` — update to use summary data, match design
- `frontend/components/PositionsList.tsx` — rewrite as 3-column .tc cards
- `frontend/components/OrderHistory.tsx` — rewrite as grid table rows

---

## Out of Scope
- Portfolio historical chart data (would need a `portfolio_snapshots` table — future work)
- Per-position price history sparklines (seeded random for now)
- Leader stats in sidebar (uses placeholder if leaderboard data not available for this leader)
- Multiple relationships (dashboard shows first active relationship)
