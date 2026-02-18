# Bad Leader Detection – Plan

## Goal

Detect “bad leaders”: high-frequency / bot-like trading accounts that are hard to copy or risky. When a user selects a leader and tries to create a copy relationship, show a **warning** (and optional confirmation) if the leader’s past trades look like very frequent, automated activity.

---

## 1. Data we have

- **`leader_deltas`** table: one row per leader position change (trade), with `leader_id`, `block_number`, `tx_hash`, `log_index`, `payload` (JSON), **`observed_at`** (timestamptz).
- **API**: `GET /leaders/:id/deltas` returns the last 100 deltas for a leader (ordered by `observed_at DESC`).

We can use **`observed_at`** (and optionally `block_number`) to compute:
- Number of trades in last 1h / 24h
- Time between consecutive trades (intervals)
- “Bursts”: many trades in a short window (e.g. ≥5 in 1 minute)

---

## 2. Detection criteria (bot-like / high frequency)

Define thresholds (tunable via config or constants):

| Signal | Threshold (example) | Meaning |
|--------|---------------------|--------|
| **Trades per hour** | > 20 in last hour | Very high frequency |
| **Trades per 24h** | > 100 in last 24h | Sustained high frequency |
| **Median interval** | < 2 minutes between trades | Trades very close together |
| **Bursts** | ≥ 5 trades in any 1-minute window | Bot-like bursts |

**Leader is “high frequency” (show warning) if any of:**
- `trades_last_hour > 20`, or
- `trades_last_24h > 100`, or  
- `median_interval_seconds < 120`, or
- `burst_count_1m >= 2` (e.g. at least 2 windows with ≥5 trades in 1 minute)

If we have **few deltas** (e.g. < 10), we **do not** flag (not enough data).

---

## 3. Backend: Leader quality endpoint

### 3.1 New endpoint

- **`GET /leaders/:id/quality`**  
  - Returns a **leader quality / risk summary** so the frontend can show a warning before creating a relationship.

**Response shape (example):**

```json
{
  "leader_id": "uuid",
  "has_sufficient_data": true,
  "high_frequency": true,
  "warning_message": "This leader has very frequent trading activity (45 trades in the last hour). Copying may be difficult and execution may lag.",
  "stats": {
    "deltas_analyzed": 150,
    "trades_last_hour": 45,
    "trades_last_24h": 120,
    "median_interval_seconds": 85,
    "burst_count_1m": 3
  }
}
```

- If leader has no deltas or very few (e.g. < 10): `has_sufficient_data: false`, `high_frequency: false`, no warning.
- If we have enough deltas, run the rules above and set `high_frequency` and `warning_message` accordingly.

### 3.2 Implementation steps (API service)

1. **Types** (`services/api/src/types.rs`)
   - Add `LeaderQualityResponse` with: `leader_id`, `has_sufficient_data`, `high_frequency`, `warning_message`, `stats` (struct with the counts and intervals).

2. **DB** (`services/api/src/db.rs`)
   - Add `get_leader_deltas_for_quality(pool, leader_id, limit)` (e.g. last 500 deltas, or last 7 days) returning rows with `observed_at` (and optionally `block_number`). Reuse existing table; no new migration.

3. **Quality logic** (new module or in `db.rs`)
   - Function `compute_leader_quality(deltas: &[LeaderDeltaRow]) -> LeaderQualityResponse`:
     - Sort by `observed_at` ascending.
     - If len < 10, return `has_sufficient_data: false`, `high_frequency: false`.
     - Compute:
       - `trades_last_hour`: count of deltas with `observed_at >= now - 1h`
       - `trades_last_24h`: count with `observed_at >= now - 24h`
       - Intervals between consecutive `observed_at`, then median (and optionally p95).
       - Sliding 1-minute windows: count how many windows have ≥5 deltas → `burst_count_1m`.
     - Apply thresholds and set `high_frequency` and `warning_message`.

4. **Handler** (`services/api/src/handlers.rs`)
   - `get_leader_quality(Path(leader_id): Path<Uuid>, State(pool): State<PgPool>) -> Result<Json<LeaderQualityResponse>>`
   - Call `get_leader_deltas_for_quality`, then `compute_leader_quality`, return JSON.

5. **Route** (`services/api/src/main.rs`)
   - `GET /leaders/:id/quality` → `handlers::get_leader_quality`.

---

## 4. Frontend: Warning when adding a leader

### 4.1 API client

- **`frontend/lib/api.ts`**
  - Add type `LeaderQuality` (or `LeaderQualityResponse`) matching the backend response.
  - Add `getLeaderQuality(leaderId: string): Promise<LeaderQuality>` calling `GET /leaders/:id/quality`.

### 4.2 When to fetch quality

- **Option A – On leader selection**  
  When user selects a leader from the dropdown (or after “paste address” resolves to a leader), call `getLeaderQuality(selectedLeaderId)` and store result (e.g. in state). Show a small “High frequency” badge next to the leader if `high_frequency` is true.
- **Option B – On “Create relationship” click**  
  When user clicks “Create relationship”, first call `getLeaderQuality(selectedLeaderId)`. If `high_frequency`, show a confirmation modal with `warning_message` and buttons “Copy anyway” / “Cancel”. If user confirms “Copy anyway”, proceed with `createRelationship(...)`.

Recommended: **Option B** (check on create click) is simpler and ensures we always have fresh data when it matters. Option A can be added later for a nicer UX (badge before they click).

### 4.3 Where to integrate

1. **RelationshipSetup** (`frontend/components/RelationshipSetup.tsx`)
   - In `handleCreateRelationship`:
     - (Optional) If you want to avoid extra call when quality already loaded, you can cache by `selectedLeaderId`.
     - Call `getLeaderQuality(selectedLeaderId)`.
     - If `quality.high_frequency` and `quality.warning_message`:
       - Show modal: title “High-frequency leader”, message `quality.warning_message`, “Copy anyway” / “Cancel”.
       - On “Copy anyway”, proceed with existing `createRelationship(...)`.
     - If not high frequency (or no sufficient data), call `createRelationship(...)` directly.

2. **Onboarding (step 4)**  
   In `OnboardingWizard` / `useOnboarding` `handleStep4`, before creating the relationship (and session key, etc.), call `getLeaderQuality(state.selectedLeaderId)`. If `high_frequency`, show a similar warning modal; on confirm, continue with the rest of step 4.

### 4.4 UI copy (example)

- **Modal title**: “High-frequency trading detected”
- **Body**: Use `warning_message` from API, e.g.  
  “This leader has very frequent trading activity. Copying may be difficult and your orders may lag. Do you want to copy this leader anyway?”
- **Buttons**: “Cancel” (close modal), “Copy anyway” (proceed with create relationship).

---

## 5. Optional: Block instead of warn

- For a **block** (hard block): in the API, in `create_relationship` handler, before inserting the row, call the same quality logic (or `GET /leaders/:id/quality` internally). If `high_frequency` and a new config flag e.g. `BLOCK_HIGH_FREQUENCY_LEADERS=true`, return `403` or `400` with a message like “This leader is not available for copy trading due to high-frequency activity.”
- Start with **warning + confirm**; add block later if you want stricter policy.

---

## 6. Summary checklist

- [ ] **Backend**: Add `LeaderQualityResponse` and `get_leader_deltas_for_quality`, implement `compute_leader_quality` with thresholds (trades/hour, trades/24h, median interval, burst count).
- [ ] **Backend**: Add `GET /leaders/:id/quality` handler and route.
- [ ] **Frontend**: Add `getLeaderQuality(leaderId)` and type.
- [ ] **Frontend**: In RelationshipSetup, on “Create relationship” click, fetch quality; if `high_frequency`, show confirmation modal; on “Copy anyway”, call `createRelationship`.
- [ ] **Frontend**: In onboarding step 4, same pattern before creating relationship.
- [ ] (Optional) Tune thresholds and add env-based config (e.g. `LEADER_QUALITY_TRADES_PER_HOUR_MAX=20`).
- [ ] (Optional) Later: block high-frequency leaders via API when `BLOCK_HIGH_FREQUENCY_LEADERS=true`.

This gives you a clear path: backend quality endpoint from existing `leader_deltas` data, and a warning (with optional confirmation) when the user tries to add a high-frequency leader.
