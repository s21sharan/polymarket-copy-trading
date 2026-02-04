# syntax=docker/dockerfile:1
# =============================================================================
# Polymarket Copy Trading - Docker build
# =============================================================================
# Multi-stage: build release binaries, then copy into a minimal runtime image.
# Uses BuildKit cache mounts so subsequent builds only recompile changed code.
#
# Build:  docker compose build
# If build fails with exit 101, get full compiler output:
#   docker compose build --progress=plain 2>&1 | tee build.log
#
# If you see "no `Outcome` in the root" or similar for crates (portfolio, risk,
# signing, chain, contracts), the BuildKit cache may be stale. Do a clean build:
#   docker compose build --no-cache
# =============================================================================

# -----------------------------------------------------------------------------
# Stage 1: Build
# -----------------------------------------------------------------------------
FROM rustlang/rust:nightly-bookworm AS builder

RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Copy entire workspace (manifests + source). One copy so layer is consistent.
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY services ./services

# Build all binaries (split so failures show full cargo output). Cache = incremental.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    cargo build --release

# Copy binaries out of cache into image (cache mount is not in the image layer).
RUN --mount=type=cache,target=/app/target \
    mkdir -p /app/bin \
    && cp /app/target/release/api \
          /app/target/release/chain_watcher \
          /app/target/release/portfolio_engine \
          /app/target/release/execution_engine \
          /app/target/release/order_router \
          /app/target/release/signer \
          /app/target/release/clob_ws \
          /app/target/release/reconciler \
          /app/bin/

# -----------------------------------------------------------------------------
# Stage 2: Runtime
# -----------------------------------------------------------------------------
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    curl \
    && rm -rf /var/lib/apt/lists/*

RUN useradd -m -u 1000 -s /bin/bash appuser

WORKDIR /app

COPY --from=builder /app/bin/api /app/
COPY --from=builder /app/bin/chain_watcher /app/
COPY --from=builder /app/bin/portfolio_engine /app/
COPY --from=builder /app/bin/execution_engine /app/
COPY --from=builder /app/bin/order_router /app/
COPY --from=builder /app/bin/signer /app/
COPY --from=builder /app/bin/clob_ws /app/
COPY --from=builder /app/bin/reconciler /app/

RUN chown -R appuser:appuser /app

USER appuser

CMD ["./api"]
