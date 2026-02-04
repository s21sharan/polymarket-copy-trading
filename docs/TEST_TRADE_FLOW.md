# Testing Trade (Copy Trading) Flow

This app **copies a leader’s trades** to your wallet. You don’t place manual orders; once your relationship is active, the backend mirrors the leader’s positions (scaled by your allocation).

## 1. Prerequisites

- **API running** – Frontend needs the API for leaders, relationships, and session keys.
  ```bash
  cargo run -p api
  ```
  Set `NEXT_PUBLIC_API_URL` in `frontend/.env.local` to the API URL (e.g. `http://localhost:30001`).

- **At least one leader in the DB** – The Trade tab loads leaders from the API. If “Discover” or the leader dropdown is empty, add a test leader (see below).

- **Wallet with USDC** – You already deposited; your Safe should have USDC on Polygon.

## 2. Add a test leader (if needed)

If the leader list is empty, insert a leader. Use a real Polymarket proxy address if you want live copy trades later, or a placeholder for UI testing:

```sql
-- Replace with a real leader proxy address from Polymarket if you want real copy trades
INSERT INTO leaders (id, display_name, leader_proxy_addr, source, is_active)
VALUES (
  gen_random_uuid(),
  'Test Leader',
  '0x0000000000000000000000000000000000000001',  -- replace with real proxy
  'onchain',
  true
)
ON CONFLICT (leader_proxy_addr) DO NOTHING;
```

To find a real leader: use Polymarket’s UI or API to get a trader’s proxy (smart contract) address that holds positions on Polygon.

## 3. Frontend: set up copy trading (Trade tab)

The relationship is only created **after** the session key is authorized on-chain. This avoids 502 errors from activating a relationship whose session key was never enabled on the Safe.

1. Open **Dashboard → Trade** → **New relationship**.
2. **Step 1 – Create session key**
   - Set risk limits (max per market, max exposure, max daily loss) and expiry (days).
   - Click **Create session key**.
3. **Step 2 – Authorize on-chain**
   - In the Session key section: if you see “Enable SessionKeyModule on your Safe”, click **Enable module** (one-time), then **Authorize on-chain**.
   - If the module is already enabled: click **Authorize on-chain**.
   - Wait until the session key shows **Authorized**.
4. **Step 3 – Create relationship**
   - Select a **leader** from the dropdown and set **Allocation (USDC)** (e.g. ≤ your wallet balance).
   - Set risk limits and slippage if you want to change defaults.
   - Click **Create relationship** (enabled only after the session key is authorized).
5. Click **Activate** in the Relationship section.

When the relationship is **Active**, the app will use your session key to place orders when the backend sees the leader trade (see step 4).

## 4. (Optional) Run full backend to see copy trades

Copy trades only execute when the backend pipeline is running and the leader trades on Polymarket.

1. **Infrastructure**
   - Redis: `docker-compose up -d redis` (or your Redis URL in env).
   - DB: Supabase/Postgres (you already have this).

2. **Services** (from project root)
   ```bash
   # Terminal 1 – chain watcher (sees leader on-chain trades)
   cargo run -p chain_watcher

   # Terminal 2 – portfolio engine
   cargo run -p portfolio_engine

   # Terminal 3 – execution engine
   cargo run -p execution_engine

   # Terminal 4 – order router (signs and submits to Polymarket)
   cargo run -p order_router

   # Terminal 5 – signer (session key signing)
   cargo run -p signer
   ```
   Each service needs the right env (e.g. `DATABASE_URL`, `REDIS_URL`, CLOB/signer config). See `docker-compose.yml` and service `config.rs` for variables.

3. **Trigger a copy**
   - The leader (the `leader_proxy_addr` you added) must open or change a position on Polymarket (Polygon).
   - Chain watcher emits a delta → portfolio engine computes your target position → execution engine checks risk → order router signs with your session key and submits to the CLOB.
   - You can watch Redis streams or service logs to confirm (see `E2E_TESTING_PLAN.md`).

## 5. Verify in the app

- **Dashboard Home** – “Wallet balance” and “Copy allocation” should reflect your setup.
- **Leader** tab – Pick the leader and check “Leader transactions” (deltas from the API).
- **Order history** – After a copy trade runs, orders/fills may appear when the API exposes them.

## Troubleshooting

| Issue | Check |
|-------|--------|
| No leaders in dropdown | API running? Any rows in `leaders` with `is_active = true`? |
| “Create relationship” disabled | Complete Step 1 (create session key) and Step 2 (authorize on-chain) first. |
| Module not enabled | Use **Enable module** in Session key section (Safe transaction once per Safe). |
| Activate button disabled | Session key must show “Authorized” first. |
| No copy trades happening | Backend services running? Leader proxy correct and leader actually trading? Redis and DB connected? |

For full E2E scenarios and monitoring commands, see **E2E_TESTING_PLAN.md**.
