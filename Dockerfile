# Multi-stage $0 Free-Tier Container Build for SunRoute Rust Gateway (Render / Koyeb / Fly.io)
# The Studio: the Next.js /studio page, prerendered. The gateway serves it from apps/web/.next.
FROM node:22-bookworm-slim AS web
WORKDIR /app/apps/web
COPY apps/web/package.json apps/web/package-lock.json ./
RUN npm ci
COPY apps/web ./
RUN npm run build

FROM rust:bookworm AS builder
WORKDIR /app

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates

RUN cargo build --release -p app-gateway

FROM debian:bookworm-slim AS runtime
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates libsqlite3-0 && rm -rf /var/lib/apt/lists/*
WORKDIR /app

COPY --from=builder /app/target/release/app-gateway /app/app-gateway
COPY apps/web/public/assets /app/apps/web/public/assets
COPY --from=web /app/apps/web/.next /app/apps/web/.next

ENV GATEWAY_HOST=0.0.0.0
ENV PORT=8080
ENV DATABASE_PATH=/tmp/sunroute.db
ENV SOLANA_CLUSTER=devnet
ENV FREE_TIER_DEMO_MODE=true
ENV APP_BRAND_NAME=SunRoute
ENV APP_TOKEN_SYMBOL=SUNR
ENV APP_CREDIT_SYMBOL=USDC
ENV APP_DOMAIN=sunroute.xyz
ENV STUDIO_BUILD_DIR=/app/apps/web/.next

EXPOSE 8080
CMD ["/app/app-gateway"]
