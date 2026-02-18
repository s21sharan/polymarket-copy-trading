# Alchemy 429 (Too Many Requests) on Paid Plan

If you see `HTTP error: 429 Too Many Requests` or `Monthly capacity limit exceeded` from **chain_watcher** or **reconciler** even though you're on a paid Alchemy plan (e.g. 10k CU/s), check the following.

## 1. Monthly capacity vs compute units per second

Alchemy plans typically have **both**:

- **Compute units per second (CU/s)** – e.g. 10k CU/s burst.
- **Monthly compute unit cap** – total CU allowed per billing period.

If your **monthly** usage has hit the cap, you get 429 even when you're under the per-second limit. The reconciler error message says exactly: *"Monthly capacity limit exceeded. Visit https://dashboard.alchemy.com/settings/billing ..."*.

**What to do:**

1. Open [Alchemy Dashboard](https://dashboard.alchemy.com) → your app → **Usage** or **Billing**.
2. Confirm you're looking at the **Polygon** app (not only Ethereum).
3. Check **Usage this month** vs **Monthly capacity**. If usage is at or over the cap, that explains 429.
4. Either wait for the next billing reset or upgrade / adjust your plan.

## 2. Confirm which URL the containers use

Containers read from `.env` (or env vars you pass to `docker compose`). Make sure the key in use is the one on your paid plan:

```bash
docker compose -f docker-compose.mock.yml exec chain_watcher env | grep POLYGON
```

- **chain_watcher** uses `POLYGON_WS_URL` for the WebSocket connection (the 429 happens on that initial connection).
- **reconciler** uses `POLYGON_RPC_URL` for HTTP RPC (e.g. block number, logs).

If you have multiple Alchemy apps, ensure both vars point to the same Polygon app/key that has the paid plan and sufficient monthly capacity.

## 3. Restart loop and connection limits

On 429, chain_watcher exits and Docker restarts it. That can cause many connection attempts in a short time. Alchemy may also limit **concurrent WebSocket connections** per key; repeated restarts can make it look like you have many connections.

- Fixing the underlying limit (e.g. monthly cap) stops the 429s and the restart loop.
- Optionally, use a **separate Alchemy key** for the mock stack so you can see its usage in isolation and avoid sharing the cap with other tools.

## 4. Summary

| Symptom | Likely cause |
|--------|---------------|
| 429 on "Connecting to Polygon RPC" (chain_watcher) | Monthly capacity exceeded, or connection/rate limit on that key. |
| "Monthly capacity limit exceeded" (reconciler) | Monthly CU cap for that app/key is used up. |
| 10k CU/s but still 429 | Monthly cap is separate from CU/s; check Usage vs Monthly capacity in the dashboard. |

**Next step:** In Alchemy, check **Usage** and **Monthly capacity** for the Polygon app whose key is in `POLYGON_WS_URL` / `POLYGON_RPC_URL`.
