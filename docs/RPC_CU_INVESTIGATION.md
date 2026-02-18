# RPC Compute Unit (CU) Usage Investigation

If you burned through a large Alchemy monthly quota (e.g. **115M CU in one day** with Docker just running in the background), this doc explains where that usage comes from and how to prevent it.

**TL;DR for “Docker running, not touching it”**: With default settings, the **reconciler** runs catchup every **300 seconds** (5 min); chunks are **2000** blocks and the **chain_watcher** can restart and re-run full catchup each time. Chain watcher now persists cursor per batch so restarts don't re-scan. For even lower usage when idle, use the [Background / leave-Docker-running](#background--leave-docker-running) env vars so idle stacks don’t eat your quota.

## Who uses Polygon RPC?

| Service         | Env var           | Use |
|-----------------|-------------------|-----|
| **chain_watcher** | `POLYGON_WS_URL`  | WebSocket connection + **startup catchup**: `get_block_number` + many `get_logs` (via `get_erc1155_transfers`) in batches of `CATCHUP_BATCH_SIZE` blocks. |
| **reconciler**    | `POLYGON_RPC_URL` | HTTP. **Every `CATCHUP_CHECK_INTERVAL_SECS`** (default **300**): `get_block_number` + for each active leader with a block gap, `scan_block_range` = multiple `get_logs` in chunks of `CATCHUP_BLOCK_RANGE` (default **2000**), up to `MAX_CATCHUP_BLOCKS` (default 10000) per leader. |
| **api**           | `POLYGON_RPC_URL` | Occasional reads (e.g. session key verification). Usually low volume. |

`eth_getLogs` over large block ranges is the most expensive call in Alchemy’s CU model (cost scales with block range and result size). The CTF contract is busy, so each `get_logs` over hundreds or thousands of blocks can be hundreds to thousands of CU.

## Why 115M CU in one day (Docker just running)?

With defaults, both services can burn through quota with **no user action**—just containers running.

### 1. Reconciler: catchup on a timer (reduced in code)

- **Previous defaults**: every 60s, 1000-block chunks → up to 10 `get_logs` per leader per run; 1,440 runs/day could explain 100M+ CU.
- **Current code defaults**: **every 300s** (5 min), **2000-block** chunks → up to **5 `get_logs` per leader per run**; 288 runs/day. So **~5× fewer runs** and **~2× fewer get_logs per run** → ~10× lower reconciler RPC usage by default.

If you override env to 60s and 1000 blocks again, usage returns to the higher level above.

### 2. Chain watcher: restart loop + no cursor progress (before fix)

- Catchup runs on **every startup** from `last_processed_block` to `current_block`. The cursor was only written **after** full catchup (now fixed: we persist after each batch).
- If the process restarts every few minutes (WS disconnect, 429, OOM), each restart re-scans the same blocks.

**One day**: e.g. restart every 2 minutes → 720 restarts. Gap 5000 blocks, batch 200 → 25 `get_logs` per run → **18,000 `get_logs`**. At ~6,000+ CU each → **~108M CU in one day**.

So **chain_watcher in a restart loop** (before per-batch cursor persistence) can also explain 115M in one day.

### 3. Both + same key

- chain_watcher (WS) and reconciler (HTTP) share the same Alchemy key; their usage adds. Running both with aggressive defaults can exceed 115M in 24 hours even without you touching the project.

## Recommendations

### 1. Persist chain_watcher cursor after each catchup batch (code change)

- **Current**: Cursor is updated only after full catchup (or when skipping).
- **Change**: After each batch in `run_catchup`, call `set_catchup_cursor(db_pool, batch_end)`. Then a restart only re-scans from the last persisted batch, not from the start of catchup.
- Effect: Restart loops no longer re-spend CU on the same blocks; catchup cost becomes roughly one full catchup per “real” gap, not per restart.

### 2. Reduce catchup size and frequency (env vars)

Use these to lower RPC usage (tune to your latency vs quota tradeoff):

| Variable | Default (chain_watcher) | Default (reconciler) | Safer for CU |
|----------|---------------------------|----------------------|---------------|
| **CATCHUP_BATCH_SIZE** (chain_watcher) | 200 (compose) / 100 (code) | — | 100 or 50 |
| **CATCHUP_MAX_BLOCKS** (chain_watcher) | 5000 | — | 2000 |
| **CATCHUP_CHECK_INTERVAL_SECS** (reconciler) | — | **300** | 600 for idle |
| **CATCHUP_BLOCK_RANGE** (reconciler) | — | **2000** | 1000 if needed |
| **MAX_CATCHUP_BLOCKS** (reconciler) | — | 10000 | 2000 or 5000 |

#### Background / leave-Docker-running

If you often leave Docker running in the background, set these so idle usage doesn’t burn quota. Add to `.env` or set in docker-compose:

```bash
# chain_watcher: smaller batches, cap total catchup
CATCHUP_BATCH_SIZE=100
CATCHUP_MAX_BLOCKS=2000

# reconciler: even less often when idle (default is 300s / 2000 blocks)
CATCHUP_CHECK_INTERVAL_SECS=600
MAX_CATCHUP_BLOCKS=5000
```

With `CATCHUP_CHECK_INTERVAL_SECS=600`, reconciler does 144 runs/day; default 300s already gives 288 runs/day (vs 1,440 at the old 60s default).

### 3. Stop restart loops

- Fix 429 (e.g. monthly cap, separate key, or upgrade) so chain_watcher stays up and doesn’t reconnect constantly.
- Ensure the process isn’t OOMing or crashing so that catchup often completes and the cursor advances.

### 4. Optional: separate Alchemy keys

- Use one key for chain_watcher (WS) and another for reconciler (HTTP) so you can see usage per service in the dashboard and cap one without affecting the other.

## Summary

- **Main CU consumers**: chain_watcher startup catchup (`get_logs` in batches) and **reconciler** catchup on a timer (`get_logs` per leader with gap).
- **115M in one day** was explained by: (1) **reconciler** at the old 60s default with leaders with gaps, and/or (2) **chain_watcher** in a restart loop. Code now uses **300s + 2000-block** reconciler defaults and chain_watcher persists cursor per batch.
- **Mitigations**: Defaults reduced calls per unit time; for idle stacks use [background-friendly env vars](#background--leave-docker-running); fix 429/restart loops; optionally use separate keys.
