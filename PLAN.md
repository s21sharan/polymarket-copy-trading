# Polymarket Copy Trading - Implementation Plan

## Overview

This document outlines the implementation phases and task assignments for the copy trading system.

## Architecture Data Flow

```
Leader Position Change (on-chain)
    ↓
Chain Watcher (Polygon WS logs → LeaderDeltaV1)
    ↓ Redis Stream: leader.delta.v1
Portfolio Engine (compute target positions → RebalancePlanV1)
    ↓ Redis Stream: portfolio.rebalance_plan.v1
Execution Engine (risk checks → OrderIntentV1)
    ↓ Redis Stream: execution.order_intent.v1
Order Router (sign via Signer → submit to CLOB REST)
    ↓
Polymarket CLOB
    ↓
CLOB WS (fill events → DB)
```

---

## Phase 0: Shared Crates (COMPLETE)

All 6 shared crates are implemented and tested.

| Crate | Description | Status |
|-------|-------------|--------|
| `contracts` | ERC-1155 ABI, event parsing, address types | ✅ Complete |
| `chain` | Polygon RPC client wrapper, block/log fetching | ✅ Complete |
| `portfolio` | Position types, delta calculations, proportional scaling | ✅ Complete |
| `clob` | Polymarket CLOB API client traits, message types | ✅ Complete |
| `risk` | Risk check types, exposure caps, daily loss limits | ✅ Complete |
| `signing` | Session key types, policy validation, EIP-712 signing | ✅ Complete |

---

## Phase 1: Core Pipeline - Part 1 (COMPLETE)

| Service | Owner | Description | Status |
|---------|-------|-------------|--------|
| `chain_watcher` | Sharan | Subscribe to Polygon logs, emit LeaderDeltaV1 | ✅ Complete |
| `portfolio_engine` | Sharan | Consume deltas, compute RebalancePlanV1 | ✅ Complete |

---

## Phase 2: Core Pipeline - Part 2

### Sharan's Tasks (2 services)

| Service | Description | Input | Output | Dependencies |
|---------|-------------|-------|--------|--------------|
| `execution_engine` | Run risk checks, generate order intents | RebalancePlanV1 (Redis) | OrderIntentV1 (Redis) | `risk` crate |
| `order_router` | Sign orders, submit to CLOB | OrderIntentV1 (Redis) | CLOB REST API | `clob`, `signing` crates |

#### execution_engine Details
- Consume from `portfolio.rebalance_plan.v1` stream
- Load relationship and session key from DB
- Run risk checks using `risk` crate:
  - Validate relationship is ACTIVE
  - Check session key validity and expiry
  - Verify per-market exposure < max_per_market_usdc
  - Verify total exposure < max_total_exposure_usdc
  - Verify daily realized PnL > -max_daily_loss_usdc
- Emit `OrderIntentV1` to `execution.order_intent.v1` stream
- Persist risk check results to DB

#### order_router Details
- Consume from `execution.order_intent.v1` stream
- Build CLOB order from intent
- Request signature from `signer` service
- Submit signed order to Polymarket CLOB REST API
- Handle order responses (accepted, rejected, partial fill)
- Emit results to `execution.order_submit_result.v1` stream

---

### Henry's Tasks (4 services)

| Service | Description | Input | Output | Dependencies |
|---------|-------------|-------|--------|--------------|
| `clob_ws` | WebSocket client for CLOB | WS connection | Fill events to DB | `clob` crate |
| `api` | REST API for management | HTTP requests | JSON responses | All crates |
| `reconciler` | Drift correction, recovery | Periodic trigger | Correction plans | `portfolio`, `chain` crates |
| `signer` | Session key signing service | Sign requests (internal) | Signatures | `signing` crate |

#### clob_ws Details
- Connect to Polymarket CLOB WebSocket
- Subscribe to order book updates for tracked markets
- Subscribe to fill events for follower wallets
- Persist fill events to DB
- Emit fill events to `execution.fill_event.v1` stream
- Handle reconnection and backfill on disconnect

#### api Details
- Axum REST API server
- Endpoints:
  - `GET /leaders` - List available leaders with stats
  - `GET /leaders/:id` - Get leader details and positions
  - `POST /relationships` - Create copy relationship
  - `GET /relationships` - List user's relationships
  - `PATCH /relationships/:id` - Update allocation, pause/resume
  - `DELETE /relationships/:id` - Stop copying (soft delete)
  - `GET /positions/:wallet` - Get current positions
  - `GET /orders` - List recent orders
  - `GET /health` - Health check
- Authentication via JWT or API key
- Rate limiting

#### reconciler Details
- Periodic job (every 5 minutes)
- Compare on-chain positions with DB positions
- Detect drift beyond threshold
- Generate correction RebalancePlanV1 with reason=DriftCorrection
- Recover missed logs from chain if gaps detected
- Alert on significant discrepancies

#### signer Details
- gRPC or HTTP service for signing requests
- Load session keys from DB or HSM/KMS
- Validate signing policy before signing
- Sign EIP-712 typed data for CLOB orders
- Audit log all signing operations

---

## Phase 3: Integration & Testing

| Task | Owner | Description |
|------|-------|-------------|
| End-to-end testing | Both | Full pipeline test with testnet |
| Load testing | Both | Verify latency targets (<1.5s p95) |
| Monitoring setup | Both | Prometheus metrics, Grafana dashboards |
| Documentation | Both | API docs, runbooks, architecture diagrams |

---

## Redis Streams Reference

| Stream | Producer | Consumer | Message Type |
|--------|----------|----------|--------------|
| `leader.delta.v1` | chain_watcher | portfolio_engine | LeaderDeltaV1 |
| `portfolio.rebalance_plan.v1` | portfolio_engine | execution_engine | RebalancePlanV1 |
| `execution.order_intent.v1` | execution_engine | order_router | OrderIntentV1 |
| `execution.order_submit_result.v1` | order_router | (logging) | OrderSubmitResultV1 |
| `execution.fill_event.v1` | clob_ws | (logging) | FillEventV1 |
| `system.alert.v1` | all services | alerting | AlertV1 |

---

## Summary

| Owner | Services | Status |
|-------|----------|--------|
| **Sharan** | chain_watcher, portfolio_engine, execution_engine, order_router | 2/4 complete |
| **Henry** | clob_ws, api, reconciler, signer | 0/4 complete |

**Next Steps:**
- Sharan: Start `execution_engine`
- Henry: Start `clob_ws`
