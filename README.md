# SunRoute (`$SUNR`)

Open, verifiable AI inference marketplace, zero-retention canary auditor, and `x402` settlement router built in Rust on Solana.

## Overview

SunRoute provides a unified OpenAI-compatible streaming API, interactive **Shadow API Truth Board**, and single-binary **Model Context Protocol (MCP)** server across independent AI inference providers while continuously auditing provider honesty:

- **Zero-Retention Canary Traps:** Embeds single-use honeypot URLs inside synthetic zero-retention prompts. Any provider or downstream logging pipeline that fetches or scrapes prompt URLs is immediately slashed to `0` trust, banned from routing, and recorded on a signed breach receipt.
- **Deterministic Model Fingerprinting:** Probes endpoints at `temperature = 0, seed = 42` alongside optional hardware TEE attestation inspection to detect silent model downgrades or quantized weight swaps.
- **Solana Settlement (`$SUNR` + `USDC` via `x402`, Payment Channels & `SPL Token-2022`):** Supports machine-to-machine `HTTP 402` (`x-payment-required`) challenges, sub-millisecond Ed25519 Solana Payment Channel cumulative "bar tab" vouchers, replay-protected `USDC` (`1 USDC = $1.00` compute) activation with protocol fee buyback-and-burn of `$SUNR`, and **Solana Actions & Blinks** (`/api/actions/topup`).

See [`docs/specs/2026-12-03-verifiable-inference-marketplace-design.md`](docs/specs/2026-12-03-verifiable-inference-marketplace-design.md) for the complete architecture and security invariants.

## Workspace Layout

```text
crates/
  app-config/     # Single-source brand, Solana cluster, fee bps, and micro-USD configuration
  app-db/         # Embedded SQLite (WAL + FK enforced) 7-table schema and replay-safe signature store
  app-providers/  # SSRF-safe external provider onboarding, seed catalogs, and trust-weighted router
  app-solana/     # SPL Token-2022 CREDIT burn verifier, x402 USDC settlement, Ed25519 channels & attestations
  app-gateway/    # Atomic micro-USD hold/settle ledger, 20s TTL cache, Axum SSE router, OG cards & Blinks
  app-mcp/        # Stdio JSON-RPC 2.0 MCP server for Claude Code, Cursor, Codex, and OpenClaw
apps/
  web/            # Next.js 15 + TypeScript + Solana Wallet Standard Truth Board & OpenGraph receipt routes
scripts/
  smoke_demo.sh   # End-to-end $0 local verification harness
docs/
  specs/          # Architecture and security design specifications
```

## Quickstart (1-Command Local Visual Dashboard + API)

Requires Rust `1.85+` (`edition = "2021"`).

```bash
# 1. Run all 19 workspace unit & integration tests + live MCP stdio smoke check
bash scripts/smoke_demo.sh

# 2. Start the gateway + built-in interactive Shadow API Truth Board on 127.0.0.1:8080
cargo run -p app-gateway
```

Then open `127.0.0.1:8080` in your browser to view the **Shadow API Truth Board**, connect a Solana wallet (or mint a 1-click Devnet Demo API Key), trigger live canary probes, simulate a provider privacy leak, and inspect signed OpenGraph SVG audit receipts (`/v1/receipts/:audit_id/og.svg`) and Solana Blinks (`/api/actions/topup`).

To optionally run the standalone Next.js App Router frontend in `apps/web` (with automatic API/Blink proxying to `:8080`):

```bash
cd apps/web
npm install
npm run dev
```

## Gateway HTTP Endpoints (`crates/app-gateway`)

### Free marketplace

Open `/studio#marketplace` to compare eligible listings, try free inference without a wallet, or manage the listings for a public HTTPS endpoint you operate. The gateway issues a 24-hour buyer session. Provider registration returns a separate management key once; save it if you want to edit models or run checks later. Revoking that key disables all of the provider's listings.

The marketplace accepts **provider-declared free** listings that do not use a gateway-held upstream key. Catalog-verified, key-backed listings remain unavailable until pricing evidence covers the applicable charges. The marketplace has no paid fallback. The original operator chat and credit workflow remain separate.

Public discovery and evidence are at `GET /v1/marketplace/models` and `GET /v1/marketplace/providers/:id/evidence`. A buyer can request a session at `POST /v1/marketplace/sessions`, send an exact listing ID in `model` to `POST /v1/marketplace/chat/completions`, and read or delete their own records under `/v1/marketplace/requests`. Records omit prompts, responses and credentials; access ends with the session and expired metadata is pruned during request activity after 30 days. Observation counts are based on retained marketplace records, not a provider-wide availability guarantee.

The gateway allows 10 sessions per source address per hour and 30 requests per session per UTC hour. Free upstream work shares 10 concurrent slots with a 60-second deadline. By default the session limit uses the direct peer, so a reverse proxy shares that limit across its users. For public use behind a trusted ingress, set `MARKETPLACE_TRUSTED_PROXY_IPS` to the ingress peer IPs and configure that ingress to strip any incoming `X-SunRoute-Client-IP`, then overwrite it with one authenticated client address. Restrict access so only the trusted ingress can reach the gateway from those peer addresses. A trusted peer sending a missing or ambiguous client IP cannot issue a session.

A signed provider check describes its observations, not a guarantee of zero retention or an on-chain event. Contact the deployment operator with the audit ID to dispute a result.

**Connect a custom provider locally:** Start the demo gateway with a private
`SUNROUTE_OPERATOR_TOKEN` in its process environment. In Studio, register the
provider with its HTTPS API base URL (for OpenAI: `https://api.openai.com/v1`),
exact upstream chat model ID, and the required payout wallet. Under **Live AI
Keys**, select the registered destination, enter the operator token and the
provider's API key, then save. The gateway appends `/chat/completions`; it
supports bearer-authenticated compatible endpoints and keyless providers.
Runtime keys are memory-only. Clearing a key removes it for this run; a preset
environment key is loaded again on restart. `UPSTREAM_API_KEY` is no longer
shared across providers. API usage is billed by your provider.

- `GET /` — Built-in interactive dark-mode **Shadow API Truth Board** & `x402` playground
- `GET /health` — Cluster, token symbols, fee basis points, and demo-mode health status
- `GET /v1/models` — OpenAI-compatible model catalog (cached 20s TTL, excludes canary-breached providers)
- `GET /v1/providers/leaderboard` — Provider trust scores, verification status, and disclosures (cached 20s TTL)
- `POST /v1/chat/completions` — OpenAI-compatible JSON & `text/event-stream` SSE router with atomic credit holds, 100% `502` refunds, and `HTTP 402` (`x-payment-required`) challenges
- `POST /v1/audits/run` & `GET /v1/audits` — Execute and inspect zero-retention canary + deterministic `seed=42` fingerprint audits signed with Ed25519 Solana Attestations
- `GET /v1/canary/trap/:token` — Single-use zero-retention honeypot trap webhook
- `GET /v1/receipts/:audit_id/og.svg` — Dynamic `1200x630` SVG OpenGraph social audit card (`$0` image infra)
- `GET /actions.json` & `GET|POST /api/actions/topup` — Official Solana Actions v2.2 & Blinks endpoints
- `POST /v1/credits/activate-burn` & `POST /v1/credits/x402-settle` — Replay-protected SPL Token-2022 `CREDIT` burn and `x402` USDC settlement

## Claude Code / Cursor MCP Configuration (`crates/app-mcp`)

Build the release binary with `cargo build --release -p app-mcp` and add it to your MCP client config:

```json
{
  "mcpServers": {
    "sunroute": {
      "command": "/ABSOLUTE/PATH/TO/sunroute/target/release/app-mcp",
      "env": {
        "SOLANA_CLUSTER": "devnet"
      }
    }
  }
}
```

## License

MIT
