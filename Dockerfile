# Penguin - Production Dockerfile
# Optimized release build (~100MB image)
#
# Build:
#   docker build -t rusty-penguin:latest .

FROM rust:latest AS builder

WORKDIR /app

# Install build dependencies
RUN apt-get update && apt-get install -y \
    pkg-config \
    libssl-dev \
    cmake \
    && rm -rf /var/lib/apt/lists/*

# Copy manifests first for better layer caching
COPY Cargo.toml Cargo.lock ./
COPY crates/penguin-core/Cargo.toml crates/penguin-core/
COPY crates/penguin-catalog/Cargo.toml crates/penguin-catalog/
COPY crates/penguin-storage/Cargo.toml crates/penguin-storage/
COPY crates/penguin-query/Cargo.toml crates/penguin-query/
COPY crates/penguin-server/Cargo.toml crates/penguin-server/

# Copy migrations for sqlx compile-time checking
COPY migrations/ migrations/

# Create dummy source files to build dependencies
RUN mkdir -p crates/penguin-core/src && echo "pub fn dummy() {}" > crates/penguin-core/src/lib.rs && \
    mkdir -p crates/penguin-catalog/src && echo "pub fn dummy() {}" > crates/penguin-catalog/src/lib.rs && \
    mkdir -p crates/penguin-storage/src && echo "pub fn dummy() {}" > crates/penguin-storage/src/lib.rs && \
    mkdir -p crates/penguin-query/src && echo "pub fn dummy() {}" > crates/penguin-query/src/lib.rs && \
    mkdir -p crates/penguin-server/src && echo "fn main() {}" > crates/penguin-server/src/main.rs

# Build dependencies (cached unless Cargo.toml changes)
RUN cargo build --release --package penguin-server 2>/dev/null || true

# Copy actual source code
COPY crates/ crates/

# Touch source files to invalidate the dummy builds
RUN touch crates/penguin-core/src/lib.rs && \
    touch crates/penguin-catalog/src/lib.rs && \
    touch crates/penguin-storage/src/lib.rs && \
    touch crates/penguin-query/src/lib.rs && \
    touch crates/penguin-server/src/main.rs

# Build release binary
RUN cargo build --release --package penguin-server

# Runtime stage
FROM debian:trixie-slim

RUN apt-get update && apt-get install -y \
    ca-certificates \
    libssl3 \
    curl \
    && rm -rf /var/lib/apt/lists/*

RUN useradd -r -m -d /home/penguin -s /bin/false penguin

WORKDIR /app

COPY --from=builder /app/target/release/penguin /app/penguin
COPY examples/ /app/examples/

RUN chown -R penguin:penguin /app

USER penguin

EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD curl -f http://localhost:8080/health || exit 1

ENTRYPOINT ["/app/penguin"]
CMD ["--config", "/app/config/config.yaml"]
