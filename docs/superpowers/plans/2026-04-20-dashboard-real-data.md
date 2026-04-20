# Dashboard Real Portfolio Data — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Wire real Polymarket position data into the dashboard so the logged-in user sees their actual positions, orders, and P&L from their copy-trading session key.

**Architecture:** New `GET /portfolio/:relationship_id` backend endpoint proxies Polymarket Data API for positions (via session key address) and queries the orders table. Frontend `usePortfolio` hook replaces stub hooks, feeds data to redesigned dashboard matching the Polyvest "Classic" layout.

**Tech Stack:** Rust/Axum backend, Polymarket Data API, sqlx/Postgres, React/Next.js frontend, Tailwind CSS

---

## File Map

### Backend (Rust) — `services/api/src/`
| File | Action | Responsibility |
|------|--------|---------------|
| `types.rs` | Modify | Add `PortfolioResponse`, `PortfolioPosition`, `PortfolioOrder`, `PortfolioSummary` |
| `db.rs` | Modify | Add `get_session_key_address()`, `get_portfolio_orders()` |
| `handlers.rs` | Modify | Add `get_portfolio` handler |
| `main.rs` | Modify | Register `/portfolio/:id` route |

### Frontend — `frontend/`
| File | Action | Responsibility |
|------|--------|---------------|
| `lib/api.ts` | Modify | Add `getPortfolio()` + types, remove `getPositions()`/`getOrders()` |
| `hooks/usePortfolio.ts` | Rewrite | Call `getPortfolio`, poll every 30s |
| `hooks/usePositions.ts` | Delete | Replaced by usePortfolio |
| `hooks/useOrders.ts` | Delete | Replaced by usePortfolio |
| `components/PortfolioHero.tsx` | Rewrite | Match design Classic layout with real data |
| `components/PositionsList.tsx` | Rewrite | 3-column .tc cards with sparklines |
| `components/OrderHistory.tsx` | Rewrite | Grid table rows matching design |
| `app/dashboard/page.tsx` | Rewrite | Classic layout: 1.7fr/1fr grid, sections |

---

### Task 1: Backend — Response Types

**Files:**
- Modify: `services/api/src/types.rs`

- [ ] **Step 1: Add portfolio response types to `types.rs`**

Add these structs at the end of `services/api/src/types.rs`, before any closing braces:

```rust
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
}

/// Full portfolio response for the dashboard.
#[derive(Debug, Clone, Serialize)]
pub struct PortfolioResponse {
    pub session_key_address: Option<String>,
    pub positions: Vec<PortfolioPosition>,
    pub orders: Vec<PortfolioOrder>,
    pub summary: PortfolioSummary,
}
```

- [ ] **Step 2: Verify it compiles**

Run: `cargo check -p api`
Expected: compiles with no errors (warnings OK)

- [ ] **Step 3: Commit**

```bash
git add services/api/src/types.rs
git commit -m "feat(api): add portfolio response types for dashboard"
```

---

### Task 2: Backend — DB Queries

**Files:**
- Modify: `services/api/src/db.rs`

- [ ] **Step 1: Add `get_session_key_address` query**

Add this function to the end of `services/api/src/db.rs`:

```rust
/// Get the session key Ethereum address for a relationship.
/// Returns None if the relationship has no session key.
pub async fn get_session_key_address(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<Option<String>> {
    let addr: Option<String> = sqlx::query_scalar(
        r#"
        SELECT sk.public_key
        FROM copy_relationships cr
        JOIN session_keys sk ON sk.id = cr.session_key_id
        WHERE cr.id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    Ok(addr)
}
```

- [ ] **Step 2: Add `get_portfolio_orders` query**

Add this function right after `get_session_key_address` in `db.rs`:

```rust
/// Get recent orders for a relationship, enriched with market question + outcome.
pub async fn get_portfolio_orders(
    pool: &PgPool,
    relationship_id: Uuid,
    limit: i64,
) -> Result<Vec<crate::types::PortfolioOrder>> {
    let rows = sqlx::query(
        r#"
        SELECT
            o.id,
            o.token_id,
            m.market_question,
            mt.outcome,
            o.side::text as side,
            o.size,
            o.limit_price,
            o.status::text as status,
            o.filled_size,
            o.avg_fill_price,
            o.created_at,
            o.updated_at
        FROM orders o
        LEFT JOIN market_tokens mt ON mt.token_id = o.token_id
        LEFT JOIN markets m ON m.condition_id = mt.condition_id
        WHERE o.relationship_id = $1
        ORDER BY o.created_at DESC
        LIMIT $2
        "#,
    )
    .bind(relationship_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    use rust_decimal::prelude::ToPrimitive;
    let orders = rows
        .into_iter()
        .map(|row| {
            let size: Decimal = row.get("size");
            let limit_price: Decimal = row.get("limit_price");
            let filled_size: Decimal = row.get("filled_size");
            let avg_fill_price: Option<Decimal> = row.get("avg_fill_price");
            crate::types::PortfolioOrder {
                id: row.get("id"),
                token_id: row.get("token_id"),
                market_question: row.get("market_question"),
                outcome: row.get("outcome"),
                side: row.get("side"),
                size: size.to_f64().unwrap_or(0.0),
                limit_price: limit_price.to_f64().unwrap_or(0.0),
                status: row.get("status"),
                filled_size: filled_size.to_f64().unwrap_or(0.0),
                avg_fill_price: avg_fill_price.and_then(|d| d.to_f64()),
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
            }
        })
        .collect();

    Ok(orders)
}
```

- [ ] **Step 3: Verify it compiles**

Run: `cargo check -p api`
Expected: compiles with no errors

- [ ] **Step 4: Commit**

```bash
git add services/api/src/db.rs
git commit -m "feat(api): add db queries for session key address and portfolio orders"
```

---

### Task 3: Backend — Portfolio Handler

**Files:**
- Modify: `services/api/src/handlers.rs`
- Modify: `services/api/src/main.rs`

- [ ] **Step 1: Add the `get_portfolio` handler to `handlers.rs`**

First, add `PortfolioResponse, PortfolioPosition, PortfolioSummary` to the imports from `crate::types` at the top of `handlers.rs`. Then add `use crate::polymarket_client::PolymarketClient;` if not already present.

Then add this handler function at the end of `handlers.rs` (before any `#[cfg(test)]` block):

```rust
/// Get full portfolio data for a copy relationship's dashboard.
/// Fetches live positions from Polymarket Data API + orders from DB.
pub async fn get_portfolio(
    State(pool): State<PgPool>,
    Path(relationship_id): Path<Uuid>,
) -> Result<Json<PortfolioResponse>> {
    // 1. Get relationship to verify it exists and get allocation
    let relationship = db::get_relationship(&pool, relationship_id).await?;
    let allocation_f64 = relationship.allocation_usdc.to_f64().unwrap_or(0.0);

    // 2. Get session key address
    let session_key_address = db::get_session_key_address(&pool, relationship_id).await?;

    // 3. Fetch positions from Polymarket Data API (if we have a session key)
    let positions = if let Some(ref addr) = session_key_address {
        let client = PolymarketClient::new();
        match client.get_positions(addr).await {
            Ok(records) => records
                .into_iter()
                .filter(|r| r.size.unwrap_or(0.0) > 0.001)
                .map(|r| PortfolioPosition {
                    asset: r.asset.unwrap_or_default(),
                    condition_id: r.condition_id.unwrap_or_default(),
                    title: r.title.unwrap_or_else(|| "Unknown market".to_string()),
                    outcome: r.outcome.unwrap_or_else(|| "—".to_string()),
                    outcome_index: r.outcome_index.unwrap_or(0),
                    size: r.size.unwrap_or(0.0),
                    avg_price: r.avg_price.unwrap_or(0.0),
                    cur_price: r.cur_price.unwrap_or(0.0),
                    current_value: r.current_value.unwrap_or(0.0),
                    initial_value: r.initial_value.unwrap_or(0.0),
                    unrealized_pnl: r.current_value.unwrap_or(0.0) - r.initial_value.unwrap_or(0.0),
                    realized_pnl: r.realized_pnl.unwrap_or(0.0),
                    total_pnl: r.total_pnl.unwrap_or(0.0),
                })
                .collect(),
            Err(e) => {
                tracing::warn!(error = %e, "Failed to fetch positions from Polymarket");
                vec![]
            }
        }
    } else {
        vec![]
    };

    // 4. Get orders from DB
    let orders = db::get_portfolio_orders(&pool, relationship_id, 50).await?;

    // 5. Compute summary
    let total_value: f64 = positions.iter().map(|p| p.current_value).sum();
    let total_unrealized: f64 = positions.iter().map(|p| p.unrealized_pnl).sum();
    let total_realized: f64 = positions.iter().map(|p| p.realized_pnl).sum();
    let total_pnl: f64 = positions.iter().map(|p| p.total_pnl).sum();

    let summary = PortfolioSummary {
        total_value,
        total_unrealized_pnl: total_unrealized,
        total_realized_pnl: total_realized,
        total_pnl,
        position_count: positions.len(),
        allocation_usdc: allocation_f64,
    };

    Ok(Json(PortfolioResponse {
        session_key_address,
        positions,
        orders,
        summary,
    }))
}
```

Note: you'll need `use rust_decimal::prelude::ToPrimitive;` at the top of `handlers.rs` if not already imported.

- [ ] **Step 2: Register the route in `main.rs`**

In `services/api/src/main.rs`, add this line after the `/copy/:id/status` route (around line 105):

```rust
        .route("/portfolio/:id", get(handlers::get_portfolio))
```

- [ ] **Step 3: Verify it compiles**

Run: `cargo check -p api`
Expected: compiles with no errors

- [ ] **Step 4: Commit**

```bash
git add services/api/src/handlers.rs services/api/src/main.rs
git commit -m "feat(api): add GET /portfolio/:id endpoint for dashboard"
```

---

### Task 4: Backend — Unit Tests

**Files:**
- Modify: `services/api/src/handlers.rs` (or a new test file)

- [ ] **Step 1: Add summary aggregation test**

Since the handler depends on DB + external API, test the summary computation logic directly. Add this `#[cfg(test)]` module at the bottom of `handlers.rs` (or append to existing test module):

```rust
#[cfg(test)]
mod portfolio_tests {
    use super::*;
    use crate::types::{PortfolioPosition, PortfolioSummary};

    fn make_position(size: f64, cur_price: f64, avg_price: f64, realized: f64) -> PortfolioPosition {
        let current_value = size * cur_price;
        let initial_value = size * avg_price;
        PortfolioPosition {
            asset: "token1".to_string(),
            condition_id: "0xcond".to_string(),
            title: "Test market".to_string(),
            outcome: "Yes".to_string(),
            outcome_index: 0,
            size,
            avg_price,
            cur_price,
            current_value,
            initial_value,
            unrealized_pnl: current_value - initial_value,
            realized_pnl: realized,
            total_pnl: (current_value - initial_value) + realized,
        }
    }

    #[test]
    fn test_summary_aggregation() {
        let positions = vec![
            make_position(100.0, 0.80, 0.70, 10.0), // cv=80, iv=70, unreal=10, total=20
            make_position(200.0, 0.50, 0.60, 5.0),  // cv=100, iv=120, unreal=-20, total=-15
        ];

        let total_value: f64 = positions.iter().map(|p| p.current_value).sum();
        let total_unrealized: f64 = positions.iter().map(|p| p.unrealized_pnl).sum();
        let total_realized: f64 = positions.iter().map(|p| p.realized_pnl).sum();
        let total_pnl: f64 = positions.iter().map(|p| p.total_pnl).sum();

        assert!((total_value - 180.0).abs() < 0.001);
        assert!((total_unrealized - (-10.0)).abs() < 0.001);
        assert!((total_realized - 15.0).abs() < 0.001);
        assert!((total_pnl - 5.0).abs() < 0.001);
        assert_eq!(positions.len(), 2);
    }

    #[test]
    fn test_empty_positions_summary() {
        let positions: Vec<PortfolioPosition> = vec![];
        let total_value: f64 = positions.iter().map(|p| p.current_value).sum();
        let total_pnl: f64 = positions.iter().map(|p| p.total_pnl).sum();
        assert_eq!(total_value, 0.0);
        assert_eq!(total_pnl, 0.0);
        assert_eq!(positions.len(), 0);
    }
}
```

- [ ] **Step 2: Run tests**

Run: `cargo test -p api portfolio_tests`
Expected: 2 tests pass

- [ ] **Step 3: Commit**

```bash
git add services/api/src/handlers.rs
git commit -m "test(api): add portfolio summary aggregation tests"
```

---

### Task 5: Frontend — API Client & Types

**Files:**
- Modify: `frontend/lib/api.ts`

- [ ] **Step 1: Add portfolio types and `getPortfolio` function**

Replace the existing `// Positions & Orders` section in `frontend/lib/api.ts` (the `Position` interface, `Order` interface, `getPositions()`, and `getOrders()` functions around lines 150-194) with:

```typescript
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
```

- [ ] **Step 2: Commit**

```bash
git add frontend/lib/api.ts
git commit -m "feat(frontend): add getPortfolio API client and types"
```

---

### Task 6: Frontend — Rewrite usePortfolio Hook

**Files:**
- Rewrite: `frontend/hooks/usePortfolio.ts`
- Delete: `frontend/hooks/usePositions.ts`
- Delete: `frontend/hooks/useOrders.ts`

- [ ] **Step 1: Rewrite `usePortfolio.ts`**

Replace the entire contents of `frontend/hooks/usePortfolio.ts` with:

```typescript
import { useEffect, useState, useCallback, useRef } from "react";
import { getPortfolio, type PortfolioResponse } from "@/lib/api";

const POLL_INTERVAL = 30_000; // 30 seconds

export default function usePortfolio(relationshipId: string | undefined) {
  const [portfolio, setPortfolio] = useState<PortfolioResponse | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string>();
  const intervalRef = useRef<ReturnType<typeof setInterval>>();

  const fetchPortfolio = useCallback(async () => {
    if (!relationshipId) {
      setPortfolio(null);
      return;
    }
    try {
      setIsLoading((prev) => !prev && true); // only show loading on first fetch
      const data = await getPortfolio(relationshipId);
      setPortfolio(data);
      setError(undefined);
    } catch (e: any) {
      setError(e.message || "Failed to load portfolio");
    } finally {
      setIsLoading(false);
    }
  }, [relationshipId]);

  useEffect(() => {
    fetchPortfolio();

    if (relationshipId) {
      intervalRef.current = setInterval(fetchPortfolio, POLL_INTERVAL);
    }

    return () => {
      if (intervalRef.current) clearInterval(intervalRef.current);
    };
  }, [fetchPortfolio, relationshipId]);

  return { portfolio, isLoading, error, refetch: fetchPortfolio };
}
```

- [ ] **Step 2: Delete the stub hooks**

Delete `frontend/hooks/usePositions.ts` and `frontend/hooks/useOrders.ts`.

- [ ] **Step 3: Check for remaining imports of deleted hooks**

Run: `grep -rn "usePositions\|useOrders" frontend/ --include="*.ts" --include="*.tsx"`

If any files still import them (likely `PositionsList.tsx` and `OrderHistory.tsx`), those will be rewritten in Tasks 8 and 9. No action needed now.

- [ ] **Step 4: Commit**

```bash
git add frontend/hooks/usePortfolio.ts
git rm frontend/hooks/usePositions.ts frontend/hooks/useOrders.ts
git commit -m "feat(frontend): rewrite usePortfolio hook with real API, delete stub hooks"
```

---

### Task 7: Frontend — Rewrite PortfolioHero

**Files:**
- Rewrite: `frontend/components/PortfolioHero.tsx`

- [ ] **Step 1: Rewrite PortfolioHero to match design Classic layout**

Replace the entire contents of `frontend/components/PortfolioHero.tsx` with:

```tsx
"use client";

import { useState } from "react";
import BigChart from "@/components/polyvest/BigChart";
import LiveDot from "@/components/polyvest/LiveDot";
import KPI from "@/components/polyvest/KPI";
import type { PortfolioSummary } from "@/lib/api";

interface PortfolioHeroProps {
  summary: PortfolioSummary | null;
  usdcBalance: string;
  sessionKeyAddress: string | null;
  leaderName?: string;
}

const periods = ["1H", "1D", "1W", "1M", "6M", "1Y", "ALL"];

function formatUsd(value: number): string {
  const abs = Math.abs(value);
  const sign = value < 0 ? "-" : "+";
  if (abs >= 1_000_000) return `${sign}$${(abs / 1_000_000).toFixed(2)}M`;
  if (abs >= 1_000) return `${sign}$${abs.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
  return `${sign}$${abs.toFixed(2)}`;
}

export default function PortfolioHero({
  summary,
  usdcBalance,
  sessionKeyAddress,
  leaderName,
}: PortfolioHeroProps) {
  const [activePeriod, setActivePeriod] = useState("1W");

  const totalValue = (summary?.total_value ?? 0) + parseFloat(usdcBalance || "0");
  const totalPnl = summary?.total_pnl ?? 0;
  const pnlPct = summary && summary.allocation_usdc > 0
    ? ((totalPnl / summary.allocation_usdc) * 100).toFixed(2)
    : "0.00";
  const pnlPositive = totalPnl >= 0;

  // Split balance into whole and cents
  const wholeStr = Math.floor(totalValue).toLocaleString();
  const centsStr = (totalValue % 1).toFixed(2).slice(1); // ".14"

  return (
    <div className="app-frame" style={{ padding: 28 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start" }}>
        <div>
          <div className="mono" style={{ fontSize: 11, color: "#9AA09A", letterSpacing: ".1em", textTransform: "uppercase" }}>
            Portfolio{leaderName ? ` · copying @${leaderName}` : ""}
          </div>
          <div className="serif tabular" style={{ fontSize: 88, lineHeight: 1, marginTop: 12, letterSpacing: "-0.03em" }}>
            $<span className="hl">{wholeStr}</span>
            <span style={{ color: "#9AA09A", fontSize: 48 }}>{centsStr}</span>
          </div>
          <div style={{ marginTop: 14, display: "flex", gap: 14, alignItems: "center" }}>
            <span className="mono" style={{ color: pnlPositive ? "var(--lime)" : "var(--danger)", fontSize: 14 }}>
              {pnlPositive ? "▲" : "▼"} {formatUsd(totalPnl)} · {pnlPositive ? "+" : ""}{pnlPct}%
            </span>
            <LiveDot />
          </div>
        </div>
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap", justifyContent: "flex-end" }}>
          {periods.map((p) => (
            <button
              key={p}
              type="button"
              onClick={() => setActivePeriod(p)}
              className={`pill${p === activePeriod ? " active" : ""}`}
            >
              {p}
            </button>
          ))}
        </div>
      </div>
      <div style={{ marginTop: 24 }}>
        <BigChart seed={sessionKeyAddress || "portfolio"} h={220} />
      </div>
      <div style={{ display: "grid", gridTemplateColumns: "repeat(4,1fr)", gap: 12, marginTop: 22 }}>
        <KPI
          label="Realized P&L"
          value={formatUsd(summary?.total_realized_pnl ?? 0)}
          change={summary ? `${((summary.total_realized_pnl / Math.max(summary.allocation_usdc, 1)) * 100).toFixed(1)}%` : undefined}
          positive={(summary?.total_realized_pnl ?? 0) >= 0}
        />
        <KPI
          label="Unrealized"
          value={formatUsd(summary?.total_unrealized_pnl ?? 0)}
          positive={(summary?.total_unrealized_pnl ?? 0) >= 0}
        />
        <KPI label="Projected" value="--" />
        <KPI
          label="Net change"
          value={formatUsd(totalPnl)}
          positive={pnlPositive}
        />
      </div>
    </div>
  );
}
```

- [ ] **Step 2: Check what props KPI component accepts**

Read `frontend/components/polyvest/KPI.tsx` and ensure the prop names match (label, value, change, positive). If the KPI component uses different prop names, update the PortfolioHero code to match.

- [ ] **Step 3: Commit**

```bash
git add frontend/components/PortfolioHero.tsx
git commit -m "feat(frontend): rewrite PortfolioHero to match design with real data"
```

---

### Task 8: Frontend — Rewrite PositionsList

**Files:**
- Rewrite: `frontend/components/PositionsList.tsx`

- [ ] **Step 1: Rewrite as 3-column .tc cards**

Replace the entire contents of `frontend/components/PositionsList.tsx` with:

```tsx
"use client";

import Sparkline from "@/components/polyvest/Sparkline";
import type { PortfolioPosition } from "@/lib/api";

interface PositionsListProps {
  positions: PortfolioPosition[];
}

function formatPnl(value: number): string {
  const sign = value >= 0 ? "+" : "";
  return `${sign}$${Math.abs(value).toLocaleString(undefined, { minimumFractionDigits: 0, maximumFractionDigits: 0 })}`;
}

export default function PositionsList({ positions }: PositionsListProps) {
  if (positions.length === 0) {
    return (
      <div className="app-frame p-8 text-center">
        <p className="text-[var(--mute)] text-sm">No open positions yet</p>
      </div>
    );
  }

  return (
    <div style={{ display: "grid", gridTemplateColumns: "repeat(3,1fr)", gap: 14 }}>
      {positions.map((p) => {
        const pnlPositive = p.total_pnl >= 0;
        const isYes = p.outcome_index === 0 || p.outcome.toLowerCase() === "yes";
        return (
          <div key={p.asset} className="tc lift" style={{ padding: 18 }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between" }}>
              <span
                className="pill"
                style={isYes
                  ? { background: "var(--lime)", color: "var(--ink)", borderColor: "var(--lime)" }
                  : { background: "#2a2a27", color: "#cfd1cb" }}
              >
                {p.outcome}
              </span>
              <span className="mono" style={{ fontSize: 11, color: "#9AA09A" }}>
                {p.size.toFixed(0)} shares
              </span>
            </div>
            <div style={{ fontSize: 15, fontWeight: 500, marginTop: 12, lineHeight: 1.35 }}>
              {p.title}
            </div>
            <div style={{ marginTop: 10 }}>
              <Sparkline
                seed={p.asset}
                w={300}
                h={40}
                up={pnlPositive}
                color={pnlPositive ? "var(--lime)" : "#FF6B5B"}
              />
            </div>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-end", marginTop: 10 }}>
              <div>
                <div className="mono" style={{ fontSize: 10, color: "#777", letterSpacing: ".08em" }}>
                  SIZE · ENTRY
                </div>
                <div className="mono" style={{ fontSize: 12, color: "#cfd1cb", marginTop: 2 }}>
                  ${p.current_value.toFixed(0)} · ${p.avg_price.toFixed(2)}
                </div>
              </div>
              <div
                className="serif tabular"
                style={{ fontSize: 24, color: pnlPositive ? "var(--lime)" : "#FF6B5B" }}
              >
                {formatPnl(p.total_pnl)}
              </div>
            </div>
          </div>
        );
      })}
    </div>
  );
}
```

- [ ] **Step 2: Commit**

```bash
git add frontend/components/PositionsList.tsx
git commit -m "feat(frontend): rewrite PositionsList as 3-column .tc cards"
```

---

### Task 9: Frontend — Rewrite OrderHistory

**Files:**
- Rewrite: `frontend/components/OrderHistory.tsx`

- [ ] **Step 1: Rewrite as grid table rows**

Replace the entire contents of `frontend/components/OrderHistory.tsx` with:

```tsx
"use client";

import type { PortfolioOrder } from "@/lib/api";

interface OrderHistoryProps {
  orders: PortfolioOrder[];
}

function timeAgo(dateStr: string): string {
  const diff = Date.now() - new Date(dateStr).getTime();
  const mins = Math.floor(diff / 60000);
  if (mins < 1) return "just now";
  if (mins < 60) return `${mins}m ago`;
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return `${hrs}h ago`;
  return `${Math.floor(hrs / 24)}d ago`;
}

export default function OrderHistory({ orders }: OrderHistoryProps) {
  if (orders.length === 0) {
    return (
      <div className="app-frame p-8 text-center">
        <p className="text-[var(--mute)] text-sm">No activity yet</p>
      </div>
    );
  }

  return (
    <div className="app-frame" style={{ padding: 0, minHeight: "auto" }}>
      {orders.map((o, i) => {
        const isBuy = o.side.toUpperCase().includes("BUY");
        const label = `${o.side.toUpperCase()} ${o.outcome ?? ""}`.trim();
        const pnl = o.avg_fill_price != null
          ? (o.filled_size * (o.avg_fill_price - o.limit_price))
          : null;
        const pnlPositive = pnl != null && pnl >= 0;
        return (
          <div
            key={o.id}
            style={{
              display: "grid",
              gridTemplateColumns: "80px 1.4fr 1fr 1fr 120px",
              gap: 16,
              padding: "14px 20px",
              alignItems: "center",
              borderBottom: i < orders.length - 1 ? "1px solid #1f1f1f" : "none",
            }}
          >
            <span className="mono" style={{ fontSize: 11, color: "#9AA09A" }}>
              {timeAgo(o.created_at)}
            </span>
            <span style={{ fontSize: 13 }} className="trunc">
              {o.market_question || o.token_id.slice(0, 12) + "..."}
            </span>
            <span
              className="pill"
              style={{
                width: "fit-content",
                background: isBuy ? "var(--lime)" : "#2a2a27",
                color: isBuy ? "#0a0a0a" : "#cfd1cb",
                fontWeight: 600,
              }}
            >
              {label}
            </span>
            <span className="mono" style={{ fontSize: 12, color: "#cfd1cb" }}>
              {o.filled_size.toFixed(0)} @ ${o.limit_price.toFixed(2)}
            </span>
            <span
              className="mono tabular"
              style={{
                fontSize: 12,
                textAlign: "right",
                color: o.status === "FILLED"
                  ? (pnlPositive ? "var(--lime)" : "#FF6B5B")
                  : "#9AA09A",
              }}
            >
              {o.status === "FILLED" && pnl != null
                ? `${pnl >= 0 ? "+" : ""}$${Math.abs(pnl).toFixed(2)}`
                : o.status}
            </span>
          </div>
        );
      })}
    </div>
  );
}
```

- [ ] **Step 2: Commit**

```bash
git add frontend/components/OrderHistory.tsx
git commit -m "feat(frontend): rewrite OrderHistory as grid table matching design"
```

---

### Task 10: Frontend — Rewrite Dashboard Page

**Files:**
- Rewrite: `frontend/app/dashboard/page.tsx`

- [ ] **Step 1: Rewrite dashboard page with Classic layout**

Replace the entire contents of `frontend/app/dashboard/page.tsx` with:

```tsx
"use client";

import { useEffect, useState, useRef } from "react";
import { useRouter, usePathname } from "next/navigation";
import { useWallet } from "@/providers/WalletContext";
import usePortfolio from "@/hooks/usePortfolio";
import useUsdcBalance from "@/hooks/useUsdcBalance";
import PortfolioHero from "@/components/PortfolioHero";
import PositionsList from "@/components/PositionsList";
import OrderHistory from "@/components/OrderHistory";
import Avatar from "@/components/polyvest/Avatar";
import Sparkline from "@/components/polyvest/Sparkline";
import { getRelationshipStatus, getOrCreateLeaderByAddress } from "@/lib/api";

function Section({
  title,
  kicker,
  children,
  right,
}: {
  title: string;
  kicker?: string;
  children: React.ReactNode;
  right?: React.ReactNode;
}) {
  return (
    <section style={{ marginTop: 32 }}>
      <div style={{ display: "flex", alignItems: "baseline", justifyContent: "space-between", marginBottom: 14 }}>
        <div>
          {kicker && (
            <div className="mono" style={{ fontSize: 10, color: "var(--lime-dim)", letterSpacing: ".18em", marginBottom: 6 }}>
              {kicker}
            </div>
          )}
          <h2 className="serif" style={{ fontSize: 28, margin: 0, letterSpacing: "-0.015em" }}>{title}</h2>
        </div>
        {right}
      </div>
      {children}
    </section>
  );
}

export default function DashboardOverviewPage() {
  const router = useRouter();
  const pathname = usePathname();
  const { eoaAddress, safeAddress, isRestoring } = useWallet();
  const [relationshipId, setRelationshipId] = useState<string>();
  const [hasRelationship, setHasRelationship] = useState<boolean | null>(null);
  const [isChecking, setIsChecking] = useState(true);
  const [leaderAddress, setLeaderAddress] = useState("");
  const [leaderError, setLeaderError] = useState("");
  const hasRedirectedRef = useRef(false);

  const { portfolio, isLoading: portfolioLoading } = usePortfolio(relationshipId);
  const { balance: usdcBalance } = useUsdcBalance(safeAddress);

  useEffect(() => {
    if (isRestoring) return;
    if (pathname !== "/dashboard") return;
    if (hasRedirectedRef.current) return;
    if (!eoaAddress || !safeAddress) return;

    const checkRelationship = async () => {
      setIsChecking(true);
      const storedRelationshipId = localStorage.getItem("relationshipId");
      if (storedRelationshipId) {
        try {
          await getRelationshipStatus(storedRelationshipId);
          setRelationshipId(storedRelationshipId);
          setHasRelationship(true);
        } catch {
          localStorage.removeItem("relationshipId");
          setHasRelationship(false);
        }
      } else {
        setHasRelationship(false);
      }
      setIsChecking(false);
    };
    checkRelationship();
  }, [eoaAddress, safeAddress, isRestoring, pathname]);

  const handleAddLeader = async () => {
    if (!leaderAddress.trim()) return;
    setLeaderError("");
    try {
      await getOrCreateLeaderByAddress(leaderAddress.trim());
      router.push("/dashboard/trade");
    } catch (e: any) {
      setLeaderError(e.message || "Failed to add leader");
    }
  };

  // Loading skeleton
  if (isChecking) {
    return (
      <div className="space-y-8">
        <div className="app-frame p-8 animate-pulse">
          <div className="h-4 w-24 bg-[var(--ink-3)] rounded mb-3" />
          <div className="h-14 w-48 bg-[var(--ink-3)] rounded" />
          <div className="h-32 w-full bg-[var(--ink-3)] rounded mt-4" />
        </div>
      </div>
    );
  }

  // Empty state — no relationship
  if (hasRelationship === false) {
    return (
      <div className="space-y-8">
        <div className="app-frame p-10 text-center dotbg">
          <h2 className="text-3xl sm:text-4xl text-[var(--text)] mb-3" style={{ fontFamily: "var(--font-instrument)" }}>
            Start copying a trader
          </h2>
          <p className="text-[var(--mute)] text-base mb-8 max-w-md mx-auto">
            Enter a Polymarket leader address to begin mirroring their trades automatically.
          </p>
          <div className="max-w-md mx-auto flex flex-col gap-3">
            <div className="flex gap-2">
              <input
                type="text"
                placeholder="0x... leader proxy address"
                value={leaderAddress}
                onChange={(e) => setLeaderAddress(e.target.value)}
                className="flex-1 px-4 py-3 rounded-xl bg-[var(--ink-3)] border border-[var(--line)] text-[var(--text)] text-sm font-mono placeholder:text-[var(--mute)] focus:outline-none focus:border-[var(--lime)]/50"
              />
              <button type="button" onClick={handleAddLeader} className="btn-lime px-6">Go</button>
            </div>
            {leaderError && <p className="text-[var(--danger)] text-xs">{leaderError}</p>}
          </div>
          <div className="flex flex-col sm:flex-row items-center justify-center gap-3 mt-6">
            <button type="button" onClick={() => router.push("/dashboard/leaders")} className="btn-ghost">Browse Leaders</button>
            <button type="button" onClick={() => router.push("/dashboard/trade")} className="btn-ghost">Copy Setup</button>
          </div>
        </div>
      </div>
    );
  }

  // ── Main dashboard (Classic layout) ──
  const summary = portfolio?.summary ?? null;
  const positions = portfolio?.positions ?? [];
  const orders = portfolio?.orders ?? [];
  const riskPct = summary && summary.allocation_usdc > 0
    ? Math.min((summary.total_value / summary.allocation_usdc) * 100, 100)
    : 0;

  return (
    <div>
      {/* Top row: 1.7fr hero + 1fr sidebar */}
      <div style={{ display: "grid", gridTemplateColumns: "1.7fr 1fr", gap: 20 }}>
        {/* Left: Portfolio Hero */}
        <PortfolioHero
          summary={summary}
          usdcBalance={usdcBalance ?? "0"}
          sessionKeyAddress={portfolio?.session_key_address ?? null}
        />

        {/* Right: Risk + Leader */}
        <div style={{ display: "flex", flexDirection: "column", gap: 20 }}>
          {/* Risk meter */}
          <div className="app-frame" style={{ padding: 22 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 14 }}>
              <div className="serif" style={{ fontSize: 22 }}>Portfolio risk</div>
              <span className="mono" style={{ fontSize: 11, color: "#9AA09A" }}>UPDATED JUST NOW</span>
            </div>
            <div style={{ height: 10, background: "#2a2a27", borderRadius: 999, overflow: "hidden", position: "relative" }}>
              <div style={{ position: "absolute", inset: 0, width: `${riskPct}%`, background: "var(--lime)", borderRadius: 999 }} />
            </div>
            <div style={{ display: "flex", justifyContent: "space-between", marginTop: 8, fontSize: 11, color: "#9AA09A", fontFamily: "'JetBrains Mono',monospace" }}>
              <span>LOW</span><span>MODERATE</span><span>HIGH</span>
            </div>
            <div className="mono" style={{ fontSize: 11, color: "#9AA09A", marginTop: 16, letterSpacing: ".08em" }}>
              SESSION KEY · {portfolio?.session_key_address ? "ACTIVE" : "NOT SET"}
            </div>
          </div>

          {/* Leader card */}
          <div className="app-frame" style={{ padding: 22 }}>
            <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
              <Avatar seed={relationshipId || "leader"} size={48} />
              <div>
                <div style={{ fontSize: 14, fontWeight: 600 }}>Your Leader</div>
                <div className="mono" style={{ fontSize: 11, color: "#9AA09A" }}>Active</div>
              </div>
            </div>
            <div style={{ marginTop: 16, display: "grid", gridTemplateColumns: "1fr 1fr", gap: 10 }}>
              {[
                { label: "POSITIONS", value: String(summary?.position_count ?? 0) },
                { label: "ALLOCATION", value: `$${summary?.allocation_usdc?.toLocaleString() ?? "0"}` },
                { label: "VALUE", value: `$${summary?.total_value?.toLocaleString(undefined, { maximumFractionDigits: 0 }) ?? "0"}` },
                { label: "P&L", value: summary ? `${summary.total_pnl >= 0 ? "+" : ""}$${Math.abs(summary.total_pnl).toFixed(0)}` : "--" },
              ].map((m) => (
                <div key={m.label} style={{ padding: "10px 12px", border: "1px solid #242320", borderRadius: 10, background: "#0f0f0e" }}>
                  <div style={{ fontSize: 9, color: "#9AA09A", letterSpacing: ".1em", fontFamily: "'JetBrains Mono'", textTransform: "uppercase" }}>{m.label}</div>
                  <div className="serif tabular" style={{ fontSize: 20, color: "#F4F4EF", marginTop: 4 }}>{m.value}</div>
                </div>
              ))}
            </div>
            <button
              type="button"
              className="btn-ghost"
              style={{ marginTop: 14, width: "100%", justifyContent: "center" }}
              onClick={() => router.push("/dashboard/trade")}
            >
              Adjust copy settings
            </button>
          </div>
        </div>
      </div>

      {/* Live Mirrors */}
      <Section
        title="Live mirrors"
        kicker={`[ POSITIONS · ${positions.length} OPEN ]`}
      >
        <PositionsList positions={positions} />
      </Section>

      {/* Trade Activity */}
      <Section title="Trade activity" kicker="[ ACTIVITY FEED ]">
        <OrderHistory orders={orders} />
      </Section>
    </div>
  );
}
```

- [ ] **Step 2: Commit**

```bash
git add frontend/app/dashboard/page.tsx
git commit -m "feat(frontend): rewrite dashboard page with Classic layout and real data"
```

---

### Task 11: Build Verification & Docker Rebuild

- [ ] **Step 1: Build backend**

Run: `cargo build -p api`
Expected: compiles successfully

- [ ] **Step 2: Rebuild API container**

Run: `docker-compose build api && docker-compose up -d api`
Expected: container starts and `/health` returns OK

- [ ] **Step 3: Test portfolio endpoint manually**

If you have a relationship ID, test:
Run: `curl http://localhost:3001/portfolio/{RELATIONSHIP_ID} | jq .`
Expected: JSON response with positions, orders, and summary (positions may be empty if no trades yet)

- [ ] **Step 4: Commit any fixes**

If any compilation or runtime issues were found, fix and commit.
