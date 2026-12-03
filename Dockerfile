# Stage 1: Build static React + TypeScript + Tailwind frontend
FROM node:22-alpine AS frontend-builder
WORKDIR /app/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

# Stage 2: Compile single-binary Rust server with embedded frontend assets
FROM rust:1-bookworm AS backend-builder
WORKDIR /app
COPY --from=frontend-builder /app/frontend/dist /app/frontend/dist
COPY backend/ /app/backend/
WORKDIR /app/backend
RUN cargo build --release --locked || cargo build --release

# Stage 3: Minimal non-root runtime image
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --gid 10001 eggman \
    && useradd --uid 10001 --gid eggman --create-home --shell /usr/sbin/nologin eggman \
    && mkdir -p /data \
    && chown -R eggman:eggman /data

COPY --from=backend-builder /app/backend/target/release/eggman-access-backend /usr/local/bin/eggman-access

ENV BIND_ADDR=0.0.0.0:8080 \
    DATABASE_URL=sqlite:/data/eggman-access.db \
    RUST_LOG=info

EXPOSE 8080
VOLUME ["/data"]
USER eggman
WORKDIR /data

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/api/v1/health || exit 1

ENTRYPOINT ["/usr/local/bin/eggman-access"]
