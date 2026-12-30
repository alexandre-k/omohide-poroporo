# syntax=docker/dockerfile:1
# The images have their full names, because Podman does not look up short ones everywhere.

# Web UI, called with same-origin /api URLs (VITE_API_BASE_URL unset).
FROM docker.io/oven/bun:1.5.0 AS web
WORKDIR /app
COPY package.json bun.lock ./
RUN bun install --frozen-lockfile
COPY index.html tsconfig.json vite.config.ts ./
COPY public ./public
COPY src ./src
RUN bun run build

FROM docker.io/library/rust:1.100-bookworm AS builder
WORKDIR /app/server
COPY server/Cargo.toml server/Cargo.lock ./
COPY server/migrations ./migrations
COPY server/places ./places
COPY server/src ./src
RUN cargo build --release --locked

FROM docker.io/library/debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -m -u 10001 appuser \
    && mkdir -p /data \
    && chown appuser:appuser /data

COPY --from=builder /app/server/target/release/omohide-server /usr/local/bin/omohide-server
COPY --from=web /app/dist /srv/web

USER appuser
ENV BIND_ADDR=0.0.0.0:8080
ENV DATABASE_URL=sqlite:///data/omohide.db?mode=rwc
# Unset or empty: API only, with the UI hosted elsewhere.
ENV STATIC_DIR=/srv/web
# Shown in the metrics. Down here, because everything after it is built anew each time.
ARG VERSION=unknown
ENV ALBUM_VERSION=$VERSION
EXPOSE 8080
CMD ["/usr/local/bin/omohide-server"]
