# VeriRoute Command Deck & Live Routing Visualizer Implementation Plan

> **For agentic workers:** Implement this plan task-by-task in order, verifying each step before advancing and applying the `verification-before-completion` skill before claiming completion. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Upgrade both the built-in Rust gateway web UI (`127.0.0.1:8080`) and Next.js frontend (`apps/web`) into a 4-tab obsidian-and-emerald Command Deck featuring an animated Live Routing Pulse Visualizer, distraction-free Verified Chat studio, inline graphic receipt gallery, TGE points vault, and live SSRF-guarded GPU provider onboarding.

**Architecture:** Extend `crates/app-gateway/src/proxy.rs` with `POST /v1/providers/register` (delegating to `app_providers::register_external_provider` and invalidating router caches) and `points_accrued` in `GET /v1/credits/balance`. Replace the single-page layout in `crates/app-gateway/src/blinks_and_ui.rs` and `apps/web/src/` with the unified 4-tab Command Deck (`Overview`, `Verified Chat`, `Truth Board`, `Credits & List GPU`) adhering strictly to the zero-purple `x.ai` / `Linear` obsidian-glass palette.

**Tech Stack:** Rust (`axum`, `rusqlite`, `serde_json`), Vanilla CSS/SVG/JS in `blinks_and_ui.rs`, and Next.js 15 + React 19 + TypeScript in `apps/web`.

**Spec:** `docs/specs/2026-12-03-command-deck-ui-redesign.md`

## Global Constraints

- Zero violet or purple colors anywhere in CSS tokens, backgrounds, borders, or SVG elements (`#05070B` ground, `#0B101B` glass, `#1C283E` borders, `#00FFA3` phosphor-emerald, `#38BDF8` ice-cyan, `#F59E0B` amber, `#FF3B5C` crimson).
- All brand labels, tickers, cluster names, and disclosures in `blinks_and_ui.rs` must continue reading dynamically from `BrandConfig` (`crates/app-config`).
- `POST /v1/providers/register` must enforce `EndpointPolicy::StrictHttps` SSRF protection and Base58 wallet validation via `app_providers::register_external_provider`.
- Respect `prefers-reduced-motion: reduce` on all animated SVG pulses and hover transitions.

## Review Focus

1. **SSRF attempt via UI GPU onboarding form:** Submitting an RFC1918 private IP or plain HTTP endpoint to `POST /v1/providers/register` must return `400 Bad Request` with a clear SSRF rejection message rather than inserting into SQLite.
2. **Cache staleness after self-serve GPU registration:** Registering a valid external provider via `POST /v1/providers/register` must immediately invalidate `v1_models` and `v1_leaderboard` so the new node appears on the Truth Board and Routing Visualizer without waiting 20 seconds.
3. **Zero-points new wallet query:** `GET /v1/credits/balance` on a brand-new demo key with zero `points_ledger` rows must return `points_accrued: 0` cleanly (`COALESCE(SUM(points), 0)`), never a SQLite `NULL` decode error.
4. **Duplicate provider ID collision:** Submitting an already-registered `provider_id` to `POST /v1/providers/register` must return a clean JSON error without panicking.
5. **Preserved Truth Board & Blinks regression contracts:** Existing endpoints (`/`, `/actions.json`, `/api/actions/topup`, `/v1/receipts/:id/og.svg`) must remain 100% compatible with existing integration tests.

### Task 1: Gateway Provider Onboarding Endpoint, TGE Points Readout & 4-Tab Obsidian Command Deck (`crates/app-gateway`)

**Files:**
- Modify: `crates/app-gateway/src/proxy.rs`
- Modify: `crates/app-gateway/src/blinks_and_ui.rs`
- Test: `crates/app-gateway/tests/blinks_ui_test.rs`

- [ ] **Step 1:** Add failing test in `crates/app-gateway/tests/blinks_ui_test.rs` asserting `POST /v1/providers/register` (SSRF block + valid registration appearing immediately in `/v1/providers/leaderboard`), `points_accrued` in `GET /v1/credits/balance`, and 4-tab Command Deck markers + zero-purple palette in `GET /`.
- [ ] **Step 2:** Run `cargo test -p app-gateway --test blinks_ui_test --offline` and confirm failure.
- [ ] **Step 3:** Implement `register_provider_handler` and `points_accrued` query in `proxy.rs`, and implement the 4-tab Command Deck + Live SVG Routing Pulse Visualizer in `blinks_and_ui.rs`.
- [ ] **Step 4:** Run `cargo test --workspace --offline && cargo check --workspace --all-targets --offline` and confirm 0 warnings / all tests green.

### Task 2: Sync Standalone Next.js 15 App (`apps/web`) & Push Verified Build to `main`

**Files:**
- Modify: `apps/web/src/app/globals.css`
- Modify: `apps/web/src/components/TruthBoardClient.tsx`
- Modify: `apps/web/src/app/dashboard/page.tsx`
- Modify: `apps/web/src/app/providers/new/page.tsx`

- [ ] **Step 1:** Update `apps/web/src/app/globals.css` (zero purple), `TruthBoardClient.tsx` (4-tab Command Deck + Live Routing Pulse SVG + GPU onboarding), and wire `/dashboard` and `/providers/new`.
- [ ] **Step 2:** Run `CARGO_NET_OFFLINE=true bash scripts/smoke_demo.sh` and confirm all workspace tests + MCP stdio smoke session pass.
- [ ] **Step 3:** Commit spec, plan, gateway, and `apps/web` changes and push to `origin/main`.
