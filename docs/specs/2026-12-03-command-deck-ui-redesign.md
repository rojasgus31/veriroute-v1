# VeriRoute Command Deck & Live Routing Visualizer — Frontend Redesign Spec

**Date:** 2026-12-03  
**Size:** Focused UI & Gateway UX Upgrade (Approach 1)  
**Surfaces Updated:** Built-in Gateway App (`crates/app-gateway/src/blinks_and_ui.rs` at `127.0.0.1:8080`) + Standalone Next.js 15 App (`apps/web/`)

## 1. Intent & Why
Replace the dense two-box developer utility layout and placeholder Next.js stub pages with a sleek, institutional-grade `x.ai` / `Linear`-caliber web application. Visitors, Solana Foundation RFS grant reviewers, and everyday AI users should grasp VeriRoute's core moat—catching prompt-logging shadow providers and settling compute on Solana—within three seconds, while chatting and testing audits without touching Terminal commands or raw JSON.

## 2. Visual System & Anti-Goals
- **Palette (Zero Violet/Purple):** Deep obsidian ground (`#05070B`), elevated carbon-glass surfaces (`#0B101B` / `#101827`), `1px` precision titanium borders (`#1C283E`), phosphor-emerald primary signal (`#00FFA3`), ice-cyan secondary telemetry (`#38BDF8`), amber key-warning (`#F59E0B`), and crimson breach alert (`#FF3B5C`).
- **Typography & Micro-Motion:** Clean geometric sans (`Inter` / system UI) paired with crisp tabular monospace (`JetBrains Mono` / `SF Mono`) for trust scores, latencies, micro-USD balances, and Ed25519 signatures. Tactile `2px` hover step on interactive cards/buttons, smooth tab transitions, and animated SVG signal pulses (`prefers-reduced-motion` respected).
- **Anti-Goals:** No purple/lavender AI-slop gradients, no raw JSON walls on primary screens, no manual user API key copy-pasting for browser chat, and no non-functional form alerts.

## 3. Approaches Considered
1. **Multi-Tab Command Deck + Live Routing Pulse Visualizer (Selected):** Top glass navigation bar (`Overview`, `Verified Chat`, `Truth Board`, `Credits & List GPU`) with Tab 1 showcasing an interactive live routing topology diagram and Tabs 2–4 isolating each workflow cleanly. Works identically from `cargo run -p app-gateway` (`:8080`) and `apps/web` (`:3000`).
2. **Scroll Marketing Site + Separate `/app` Route:** Multi-screen marketing scroll before reaching the product; rejected because it adds friction before grant reviewers interact with live routing.
3. **Dense Single-Screen Pro Terminal:** Multi-pane trading layout; rejected because high single-screen density recreates user overwhelm.

## 4. Architecture & 4-View Specification

### Persistent Top Command Bar & Modal
- **Left:** Precision geometric brand mark + dynamic `BrandConfig` wordmark (`VeriRoute`) + live cluster pill (`DEVNET`).
- **Center Segmented Nav:** `Overview` | `Verified Chat` | `Truth Board` | `Credits & List GPU`.
- **Right Telemetry & Controls:** Live `$CREDIT` balance + `TGE Points` counter (`GET /v1/credits/balance`), `+ Live AI Keys` modal trigger (`POST /v1/admin/provider-keys`), and `Connect Wallet` button (Phantom / Solflare / Backpack auto-binding).

### View 1: `Overview` (Hero + Live Routing Pulse Visualizer)
- **Editorial Headline & Instant Actions:** Concise statement of verifiable zero-retention AI routing on Solana with two primary CTAs: **Open Verified Chat** and **Trigger Live Leak Simulation**.
- **Interactive SVG Routing Topology (`app-frame`):**
  - Left node: `Encrypted Prompt + Canary Trap`
  - Center hub: `VeriRoute Rust Router (x402 + Trust Engine)`
  - Right parallel lanes: Dynamically rendered from live `/v1/providers/leaderboard` (`VeriRoute Sandbox`, `Google Gemini`, `Groq LPU`, `OpenRouter`, plus any self-listed GPU nodes).
  - Animated phosphor-emerald pulses travel along active verified lanes into a `Solana Ed25519 Attestation` anchor. Any provider with `canary_breached == true` turns its lane crimson (`BANNED — 0/100`), halts pulses on that lane, and visibly reroutes traffic to the highest-trust healthy lane.
- **3 Live Telemetry KPI Strip:** Active Verified Providers, Signed Solana Audit Receipts, and Routing Fee (`3.00%` / `$0.00` Demo Mode).

### View 2: `Verified Chat` (Distraction-Free AI Studio)
- Full-height chat viewport with sleek model-selector pills (`✓ Ready` vs `Needs Key`), streaming/loading pulse state, clean assistant typography, and a compact emerald cryptographic verification badge under every reply (`Provider • Trust Score • Latency • Cost in $CREDIT`) with an optional expandable technical receipt drawer.

### View 3: `Truth Board` (Provider Security & Receipt Gallery)
- Precision provider cards with animated horizontal trust gauges (`0–100`), readiness status, **Test Honesty** (`POST /v1/audits/run`), **Reset Demo Scores**, and a visual gallery of recent signed audits featuring inline rendered previews of the `1200x630` SVG OpenGraph receipt cards (`/v1/receipts/:id/og.svg`) + 1-click **Simulate Privacy Leak**.

### View 4: `Credits & List GPU` (Solana Vault + Permissionless Onboarding)
- **Left (`$CREDIT` & TGE Vault):** Live micro-USD compute balance, accrued `points_ledger` TGE points, developer `vr_...` MCP/Cursor key copy box, and interactive Solana Blink top-up preview (`/api/actions/topup`).
- **Right (`Onboard GPU Provider`):** Working form wired to a new `POST /v1/providers/register` gateway route calling `app_providers::register_external_provider` (enforcing HTTPS + SSRF protection and immediately adding the new GPU node to the Truth Board and Live Routing Visualizer).
