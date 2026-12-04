# VeriRoute

Open, verifiable AI inference marketplace and `x402` settlement router built in Rust on Solana.

## Overview

VeriRoute provides a unified OpenAI-compatible API and Model Context Protocol (MCP) server across independent AI inference providers while continuously auditing provider honesty:

- **Zero-Retention Canary Traps:** Detects providers or downstream logging pipelines that scrape or fetch private URLs inside zero-data-retention prompts.
- **Deterministic Model Fingerprinting:** Probes endpoints at `temperature = 0, seed = 42` alongside optional hardware TEE attestation headers to detect silent model downgrades or quantization swaps.
- **Solana Settlement (`x402` & `SPL Token-2022`):** Supports machine-to-machine `HTTP 402` (`x402`) challenges, offchain Ed25519 Solana Payment Channel cumulative vouchers, and replay-protected `CREDIT` (`1 CREDIT = $1.00` compute) `BurnChecked` activation, anchoring provider audit receipts via Solana Attestations.

See [`docs/specs/2026-12-03-verifiable-inference-marketplace-design.md`](docs/specs/2026-12-03-verifiable-inference-marketplace-design.md) for the full architecture and security invariants.

## Workspace Layout

```text
crates/
  app-config/     # Centralized brand, Solana cluster, fee bps, and micro-USD configuration
  app-db/         # Embedded SQLite (WAL + FK enforced) schema and replay-safe signature store
  app-providers/  # SSRF-safe external provider onboarding, seed catalogs, and trust-weighted router
  app-solana/     # SPL Token-2022 CREDIT burn verifier, x402 USDC settlement, and Ed25519 payment channels
  app-gateway/    # Atomic micro-USD hold/settle ledger, 20s TTL cache, and Axum OpenAI JSON + SSE router
docs/
  specs/          # Architecture and security design specifications
```

*(Next on the V1 roadmap: Task 5 canary & fingerprint attestation engine, Task 6 `apps/web` Shadow API Truth Board + Solana Blinks, and Task 7 `crates/app-mcp` stdio binary.)*

## Gateway HTTP Endpoints (`crates/app-gateway`)

- `GET /health` — Cluster, token symbols, fee basis points, and demo-mode health status
- `GET /v1/models` — OpenAI-compatible model catalog (cached 20s TTL, excludes canary-breached providers)
- `GET /v1/providers/leaderboard` — Provider trust scores, verification status, and disclosures (cached 20s TTL)
- `POST /v1/chat/completions` — OpenAI-compatible JSON & `text/event-stream` SSE router with atomic credit holds, 100% `502` refunds, and `HTTP 402` (`x-payment-required`) challenges
- `POST /v1/credits/activate-burn` — Replay-protected SPL Token-2022 `CREDIT` burn activation (`409 Conflict` on duplicate tx signatures)
- `POST /v1/credits/x402-settle` — Replay-protected `x402` treasury USDC settlement

## Quickstart & Verification

Requires Rust `1.85+` (`edition = "2021"`).

```bash
# Run all 16 workspace unit and integration tests
cargo test --workspace

# Typecheck all library, binary, and test targets
cargo check --workspace --all-targets

# Start the local OpenAI-compatible gateway on 127.0.0.1:8080
cargo run -p app-gateway
```

## License

MIT
