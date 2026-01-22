# =============================================================================
# Dockerfile for Polymarket Copy Trading Services
# Multi-stage build for smaller production images
# =============================================================================

# -----------------------------------------------------------------------------
# Stage 1: Build environment
# -----------------------------------------------------------------------------
FROM rustlang/rust:nightly-bookworm AS builder

# Install build dependencies
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Copy manifests first for better caching
COPY Cargo.toml Cargo.lock ./
COPY crates/contracts/Cargo.toml crates/contracts/
COPY crates/chain/Cargo.toml crates/chain/
COPY crates/clob/Cargo.toml crates/clob/
COPY crates/portfolio/Cargo.toml crates/portfolio/
COPY crates/risk/Cargo.toml crates/risk/
COPY crates/signing/Cargo.toml crates/signing/
COPY services/api/Cargo.toml services/api/
COPY services/chain_watcher/Cargo.toml services/chain_watcher/
COPY services/portfolio_engine/Cargo.toml services/portfolio_engine/
COPY services/execution_engine/Cargo.toml services/execution_engine/
COPY services/order_router/Cargo.toml services/order_router/
COPY services/signer/Cargo.toml services/signer/
COPY services/clob_ws/Cargo.toml services/clob_ws/
COPY services/reconciler/Cargo.toml services/reconciler/

# Create dummy source files to build dependencies
RUN mkdir -p crates/contracts/src && echo "pub fn dummy() {}" > crates/contracts/src/lib.rs
RUN mkdir -p crates/chain/src && echo "pub fn dummy() {}" > crates/chain/src/lib.rs
RUN mkdir -p crates/clob/src && echo "pub fn dummy() {}" > crates/clob/src/lib.rs
RUN mkdir -p crates/portfolio/src && echo "pub fn dummy() {}" > crates/portfolio/src/lib.rs
RUN mkdir -p crates/risk/src && echo "pub fn dummy() {}" > crates/risk/src/lib.rs
RUN mkdir -p crates/signing/src && echo "pub fn dummy() {}" > crates/signing/src/lib.rs
RUN mkdir -p services/api/src && echo "fn main() {}" > services/api/src/main.rs
RUN mkdir -p services/chain_watcher/src && echo "fn main() {}" > services/chain_watcher/src/main.rs
RUN mkdir -p services/portfolio_engine/src && echo "fn main() {}" > services/portfolio_engine/src/main.rs
RUN mkdir -p services/execution_engine/src && echo "fn main() {}" > services/execution_engine/src/main.rs
RUN mkdir -p services/order_router/src && echo "fn main() {}" > services/order_router/src/main.rs
RUN mkdir -p services/signer/src && echo "fn main() {}" > services/signer/src/main.rs
RUN mkdir -p services/clob_ws/src && echo "fn main() {}" > services/clob_ws/src/main.rs
RUN mkdir -p services/reconciler/src && echo "fn main() {}" > services/reconciler/src/main.rs

# Build dependencies only (this layer will be cached)
RUN cargo build --release 2>/dev/null || true

# Remove dummy source files
RUN find crates services -name "*.rs" -delete

# Copy actual source code
COPY crates crates
COPY services services

# Touch source files to ensure rebuild
RUN find crates services -name "*.rs" -exec touch {} \;

# Build all services in release mode
RUN cargo build --release

# -----------------------------------------------------------------------------
# Stage 2: Runtime environment
# -----------------------------------------------------------------------------
FROM debian:bookworm-slim AS runtime

# Install runtime dependencies (including curl for health checks)
RUN apt-get update && apt-get install -y \
    ca-certificates \
    libssl3 \
    curl \
    && rm -rf /var/lib/apt/lists/*

# Create non-root user for security
RUN useradd -m -u 1000 -s /bin/bash appuser

WORKDIR /app

# Copy binaries from builder
COPY --from=builder /app/target/release/api /app/
COPY --from=builder /app/target/release/chain_watcher /app/
COPY --from=builder /app/target/release/portfolio_engine /app/
COPY --from=builder /app/target/release/execution_engine /app/
COPY --from=builder /app/target/release/order_router /app/
COPY --from=builder /app/target/release/signer /app/
COPY --from=builder /app/target/release/clob_ws /app/
COPY --from=builder /app/target/release/reconciler /app/

# Set ownership
RUN chown -R appuser:appuser /app

USER appuser

# Default command (override in docker-compose)
CMD ["./api"]
