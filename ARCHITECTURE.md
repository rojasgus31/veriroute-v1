# SunRoute (`$SUNR`) — System Architecture & `$0.00` Free Hosting Guide

**SunRoute** is an open, verifiable AI inference router, zero-retention privacy auditor, and Solana `x402` / `USDC` settlement engine targeting the [Solana Foundation Request for Startups](https://solana.com/request-for-startups) ("An open marketplace for AI inference").

## 1. High-Level System Overview

SunRoute solves two core failures in today's AI API aggregators:
1. **Silent Prompt Logging ("Privacy Leaks"):** Proxy routers and shadow GPU relays frequently log or scrape confidential prompts despite "zero-retention" promises.
2. **Silent Model Downgrades ("Weight Swapping"):** Unverified endpoints can advertise frontier weights while secretly serving cheaper quantized models.

SunRoute sits between any **OpenAI-compatible SDK / MCP coding editor** and independent **GPU / Frontier AI Providers**, enforcing cryptographic audits and atomic per-token Solana settlement before releasing funds.

```text
  [ User Browser / OpenAI SDK / Cursor & Claude Code (app-mcp) ]
                                │
             (1) Web UI: Next.js 15 Pannable Atlas (/) & Studio (/studio)
             (2) API: POST /v1/chat/completions | POST /v1/audits/run
                                ▼
  ┌─────────────────────────────────────────────────────────────────────┐
  │                 SunRoute Rust Gateway (app-gateway)                 │
  │                                                                     │
  │  ┌──────────────────────┐   ┌────────────────────────────────────┐  │
  │  │ Atomic Micro-Ledger  │   │ Verification & Attestation Engine  │  │
  │  │ • 1 USDC = 1,000,000 │   │ • Single-use Canary Honeypot URLs  │  │
  │  │   micro-USD integer  │   │ • Deterministic temp=0, seed=42    │  │
  │  │ • Reserve -> Stream  │   │   JSON checksum probes             │  │
  │  │   -> Settle / Refund │   │ • Ed25519 Solana Audit Receipts    │  │
  │  └──────────┬───────────┘   └─────────────────┬──────────────────┘  │
  │             ▼                                 ▼                     │
  │  ┌──────────────────────┐   ┌────────────────────────────────────┐  │
  │  │ SQLite WAL (app-db)  │   │ Trust-Weighted Router & SSRF Guard │  │
  │  │ • 7 relational tables│   │ • Filters canary_breached == 0     │  │
  │  │ • Replay-safe tx log │   │ • Requires trust_score >= 50       │  │
  │  │ • 20s TTL LRU cache  │   │ • Blocks RFC1918/loopback/HTTP     │  │
  │  └──────────────────────┘   └─────────────────┬──────────────────┘  │
  └───────────────────────────────────────────────┼─────────────────────┘
                   │                              │
     Solana Settlement (app-solana)               │ TLS SSE / JSON
     • x402 HTTP 402 USDC challenges              ▼
     • Ed25519 Payment Channel vouchers    [ Audited Providers ]
     • Token-2022 burnChecked verifier     • SunRoute Sandbox (0-key demo)
     • Solana Actions v2.2 Blinks          • Google Gemini 2.5 Flash
     • $SUNR protocol fee buyback & burn   • Groq LPU / OpenRouter / DePIN GPUs
```

## 2. Monorepo & 6-Crate Rust Workspace Architecture

The repository splits cleanly into a **6-crate pure Rust backend** (`crates/*`) and a **Next.js 15 frontend** (`apps/web`):

| Module | Role & Key Responsibilities |
| :--- | :--- |
| `crates/app-config` | Single-source brand, cluster, and economic configuration (`BrandConfig`: `SunRoute`, `SUNR`, `USDC`, `sunroute.xyz`, `routing_fee_bps = 300`, `devnet` / `mainnet-beta`, integer micro-USD conversion helpers with zero floating-point drift). |
| `crates/app-db` | Embedded SQLite database (`rusqlite` bundled, WAL journal mode, foreign keys enforced). Manages 7 tables: `providers`, `provider_models`, `api_keys`, `credit_reservations`, `processed_signatures`, `canary_runs`, and `points_ledger`. |
| `crates/app-providers` | Permissionless GPU supply registry (`register_external_provider`), strict SSRF & TLS validator (`validate_provider_endpoint` blocking loopback, link-local cloud metadata, and RFC1918 private IPs), `$0` Devnet & Mainnet seed catalogs, and trust-weighted route selection (`select_best_route_from_db`). |
| `crates/app-solana` | Isolated `AuthoritySigner` (Ed25519 signing without exposing raw private key bytes), `x402` HTTP 402 payment challenge builder, on-chain USDC `transferChecked` & SPL Token-2022 `burnChecked` RPC parsers, monotonic off-chain Solana Payment Channel voucher verifier (`sunroute:channel:v1`), and signed audit attestations (`sunroute.provider_audit.v1`). |
| `crates/app-gateway` | Axum HTTP/SSE server binary exposing OpenAI-compatible `POST /v1/chat/completions` (JSON + `text/event-stream`), atomic credit reservations (`StreamSettlementGuard` with 100% automatic refund on upstream `502` or 0-token disconnects), Canary honeypot webhook (`GET /v1/canary/trap/:token`), dynamic `1200x630` SVG receipt cards (`GET /v1/receipts/:id/og.svg`), Solana Actions v2.2 Blinks (`/api/actions/topup`), and 20s TTL response caching. |
| `crates/app-mcp` | Single-binary JSON-RPC 2.0 `stdio` Model Context Protocol server (`sunroute-mcp`) exposing 4 tools (`verified_chat_completion`, `list_verified_providers`, `run_canary_audit`, `check_credit_balance`) for Cursor, Claude Code, Codex, and OpenClaw. |
| `apps/web` | Next.js 15 + React 19 + Tailwind v4 frontend. `/` renders the **3D Curved-Dome Pannable Atlas Map** (`Atlas.tsx` CSS `matrix3d` quad projection, GSAP `MotionPathPlugin` Router diagram, slide-in drawers with interactive `CanaryDemo` and SDK/MCP snippets). `/studio` renders the full-screen Verified Chat, Shadow API Truth Board, Live Routing Pulse Visualizer, Breach Simulator, and GPU Node registration workspace. |

## 3. Core Protocol Flows

### A. Zero-Retention Canary Traps & Deterministic Model Checks (`verification.rs`)
1. **Audit Dispatch (`POST /v1/audits/run`):** Generates a unique single-use honeypot token (`cnry_<uuid>`) mapped to `/v1/canary/trap/<token>` and embeds it inside a confidential zero-retention prompt alongside a deterministic `temperature = 0, seed = 42` JSON math probe (`{"checksum":1742,"prime":97,"arch":"transformer"}`).
2. **Model Authenticity Scoring:** If the returned completion drifts from the deterministic checksum, the provider's `trust_score` is penalized by `-35` points (dropping below the `50/100` routing threshold on repeat failures). Passing increments trust up to `100` and signs an Ed25519 Solana audit receipt.
3. **Asynchronous Privacy Leak Slashing (`GET /v1/canary/trap/:token`):** Compliant zero-retention inference engines never fetch URLs inside user prompts. If an upstream provider's prompt-logging pipeline, link previewer, or scraper fetches the honeypot URL—even hours later—the trap atomically sets `trust_score = 0` and `canary_breached = 1`, invalidates the `v1_models` and `v1_leaderboard` caches, severs all routing to that provider, and re-signs a breach attestation recording the scraper's IP and User-Agent.

### B. Atomic Micro-USD Ledger & `x402` / Payment Channel Settlement (`ledger.rs` & `app-solana`)
1. **Integer Micro-USD Accounting:** Balances and prices use 64-bit integer micro-USD (`1,000,000 micros = $1.00 USDC`), matching 6-decimal Solana USDC precision with zero floating-point rounding error.
2. **Upfront Hold (`BEGIN IMMEDIATE`):** Before calling any paid upstream model, `reserve_credit` locks the estimated maximum token cost plus the `300 bps` (`3%`) protocol routing fee inside an immediate SQLite transaction—preventing concurrent parallel requests from overdrafting a key. If balance is insufficient, the gateway immediately returns `HTTP 402 Payment Required` with a base64 `x-payment-required` Solana `x402` challenge.
3. **Exact Stream Settlement & 100% Failure Refund:** `StreamSettlementGuard` counts SSE tokens in flight (falling back to character-length estimation if an upstream stream omits final usage metadata). On completion, unused held micros refund automatically; if the upstream errors (`502`) or delivers `0` tokens, **100% of the hold refunds**.
4. **Single-Token `$SUNR` + `USDC` Economics:** Developers and AI agents fund usage seamlessly in **`USDC`** (or off-chain cumulative Ed25519 Solana Payment Channel vouchers for sub-millisecond agentic streaming), while **`$SUNR`** captures protocol value via automated routing-fee buyback-and-burn, GPU provider collateral staking (slashed on Canary breaches), and auditor incentives.

## 4. How to Host SunRoute for `$0.00/Month` Right Now (No Credit Card Required)

Because Next.js (`apps/web`) proxies `/v1/*`, `/api/actions/*`, `/actions.json`, and `/assets/*` via `NEXT_PUBLIC_GATEWAY_URL` (`apps/web/next.config.ts`), you can deploy the entire live stack publicly today for **`$0.00/month` with zero credit card** by pairing **Render Free Docker** (Rust backend) with **Vercel Hobby Free** (Next.js Pannable Atlas + Studio frontend).

### Step 1 — Deploy the Rust Gateway (`app-gateway`) Free on Render (`$0`, No Card)
The repo includes a production multi-stage `Dockerfile` and `render.yaml` Blueprint ([Render Free Docker Hosting](https://render.com/hosting/docker) — 750 free instance hours/month, enough to run 1 service all month with managed TLS):

1. Sign in on Render with GitHub (no credit card required).
2. Click **New + -> Blueprint** (or **New + -> Web Service** -> **Build and deploy from a Git repository**) and select [rojasgus31/veriroute-v1](https://github.com/rojasgus31/veriroute-v1).
3. Render automatically detects `render.yaml` / `Dockerfile` (`Runtime: Docker`, `Plan: Free`, `Health Check Path: /health`, `GATEWAY_HOST=0.0.0.0`).
4. Optional: Add `GEMINI_API_KEY` (free from [Google AI Studio](https://aistudio.google.com/app/apikey)) and `GROQ_API_KEY` in Render's **Environment** tab so visitors can test live frontier models alongside the built-in zero-key `SunRoute Devnet Sandbox`.
5. Click **Deploy Web Service**. In ~3 minutes Render gives you a live TLS gateway URL (`<your-service-name>.onrender.com`). Confirm `/health` returns `{"status":"ok","app":"SunRoute","token_symbol":"SUNR","credit_symbol":"USDC",...}`.

*(Note on Free-Tier Cold Starts & Persistence: Render's free container spins down after 15 idle minutes and uses ephemeral `/tmp/sunroute.db` storage, which automatically re-seeds the clean demo catalog on wake. To keep it warm during live investor or grant demos, point a free 5-minute uptime monitor at `/health`.)*

### Step 2 — Deploy the Next.js 15 Atlas & Studio UI (`apps/web`) Free on Vercel (`$0`, No Card)
Vercel's [Hobby Plan](https://vercel.com/docs/plans/hobby) hosts Next.js 15 globally with automatic TLS, dynamic OG cards (`opengraph-image.tsx`), 100 GB bandwidth, and 1M free function invocations per month:

1. Sign in on Vercel with GitHub (no credit card required) and click **Add New... -> Project**.
2. Import [rojasgus31/veriroute-v1](https://github.com/rojasgus31/veriroute-v1).
3. Set **Root Directory** to **`apps/web`**.
4. Expand **Environment Variables** and add:
   - `NEXT_PUBLIC_GATEWAY_URL` = your full Render gateway URL from Step 1 (including the `https` scheme and no trailing slash)
   - `NEXT_PUBLIC_BRAND_NAME` = `SunRoute`
5. Click **Deploy**. In ~60 seconds Vercel publishes your live site (and you can attach `sunroute.xyz` anytime under **Settings -> Domains**). Every future `git push origin main` redeploys both frontend and backend automatically.
