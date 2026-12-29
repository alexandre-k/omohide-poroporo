# syntax=docker/dockerfile:1
FROM rust:1.88-bookworm AS builder
WORKDIR /app

COPY server/Cargo.toml server/Cargo.lock* ./server/
COPY server/migrations ./server/migrations
COPY server/src ./server/src

WORKDIR /app/server
RUN cargo build --release --locked || cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -m -u 10001 appuser \
    && mkdir -p /data \
    && chown appuser:appuser /data

COPY --from=builder /app/server/target/release/omohide-server /usr/local/bin/omohide-server

USER appuser
ENV BIND_ADDR=0.0.0.0:8080
ENV DATABASE_URL=sqlite:///data/omohide.db?mode=rwc
EXPOSE 8080
CMD ["/usr/local/bin/omohide-server"]
