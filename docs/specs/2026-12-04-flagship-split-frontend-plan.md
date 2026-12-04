# VeriRoute V2 Split Flagship Site (`/`) & Full-Screen Studio (`/studio`) Implementation Plan

> **For agentic workers:** Implement this plan task-by-task in order, verifying each step before advancing and applying the `verification-before-completion` skill before claiming completion. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver an `x.ai`-caliber split frontend architecture—a 5-screen `design-taste-frontend` flagship narrative site at `/` (`Verifiable AI inference router on Solana`) and a dedicated full-viewport workspace app at `/studio`—served identically by both `crates/app-gateway` (`127.0.0.1:8080`) and `apps/web` (`localhost:3000`), passing headless Chrome layout/visual QA (`copy-lint.mjs`, `consistency.mjs`, `shoot.mjs`, `gate.mjs`) and all Rust workspace tests.

**Architecture:** Copy `.agents/skills/design-taste-frontend/assets/` (untouched) into `apps/web/public/assets/` and fetch local full-color brand icons via `icons.mjs`. Expose `/assets/*path` safely from `crates/app-gateway` (`proxy.rs` + `blinks_and_ui.rs`), serve the 5-screen `tasteskill 2.5.1` narrative homepage at `GET /` (with `Geist` + `Geist Mono`, lit painted shader panels behind UI fragments, `lanes-agent` comet-pulse topology diagram, and live `/v1/providers/leaderboard` telemetry rows), and serve the distraction-free `100svh` Studio workspace (`Verified Chat`, `Shadow API Truth Board`, `List GPU Node`, `Credits & MCP`) at `GET /studio` across both Rust and Next.js.

**Tech Stack:** Rust (`axum`, `rusqlite`), `tasteskill 2.5.1` (`system.css`, `layout.css`, `fx.js`, `diagrams/diagram.js`, `moments.js`), Next.js 15 App Router (React 19 + TypeScript), Node 22 + Headless Chrome QA scripts.

**Spec:** `docs/specs/2026-12-04-flagship-split-frontend-design.md`

## Global Constraints

- **Never modify `.agents/skills/design-taste-frontend/`**: All kit assets are copied into `apps/web/public/assets/` and served read-only.
- **Zero-trust copy & zero purple (`#9945ff`)**: Hero `h1` is exact `"Verifiable AI inference router on Solana"`. Zero trust-based "keep their word" phrasing, zero AI slop words (`copy-lint.mjs` clean), and zero violet/purple tokens anywhere.
- **One section per screen on `/`**: Hero fills `100svh` (`hero--centred`), every subsequent section and `footer.closing` is strictly `1H` or `2H` (`g2`), and dark UI fragments sit on lit soft shader fields (`sand`, `sky`, `sage`), never dark-on-dark-on-dark boxes.
- **Single-file rebranding preserved**: All brand names, tickers (`$VERI`, `$CREDIT`), cluster names, fees (`300 bps`), and legal disclosures flow dynamically from `BrandConfig` (`crates/app-config`).

## Review Focus

1. **Path traversal on `/assets/*path` in Rust gateway**: Requests like `/assets/../../Cargo.toml` or encoded `..` segments must be rejected with `400 Bad Request` or `404 Not Found` before touching the filesystem. *(Pinned in Task 1)*
2. **Working directory independence for `cargo run -p app-gateway`**: Whether launched from repo root (`veriroute-v1/`) or inside `crates/app-gateway/`, the static asset resolver must locate `apps/web/public/assets/` reliably via `CARGO_MANIFEST_DIR` fallback. *(Pinned in Task 1)*
3. **Viewport overflow or section-bleed on `/` at `1440x900`, `768x1024`, and `390x844`**: Headless Chrome `check.mjs` / `consistency.mjs` must verify zero horizontal scroll (`overflow-x`), clean `100svh`/`200svh` section boundaries, and legible contrast. *(Pinned in Task 2)*
4. **Deep-linking into `/studio` views (`#chat`, `#truth`, `#gpu`, `#credits`)**: Clicking `Truth Board` (`/studio#truth`) or `List a GPU node` (`/studio#gpu`) from `/` must open `/studio` directly on the requested left-rail view. *(Pinned in Task 1 & Task 3)*
5. **Preserving all existing `/v1/*`, OpenGraph SVG, and Solana Blinks contracts**: `GET /actions.json`, `GET|POST /api/actions/topup`, `GET /v1/receipts/:id/og.svg`, `GET /v1/credits/balance` (`points_accrued`), and `POST /v1/providers/register` must remain 100% green. *(Pinned in Task 1)*

## Tasks

### Task 1: Public Kit Assets, Safe `/assets/*path` Gateway Handler, Flagship `GET /` & Full-Viewport `GET /studio` (`crates/app-gateway`)

**Files:**
- Populate: `apps/web/public/assets/` (copied from `.agents/skills/design-taste-frontend/assets/` + `icons.mjs` scan)
- Modify: `crates/app-gateway/src/proxy.rs`
- Modify: `crates/app-gateway/src/blinks_and_ui.rs`
- Modify: `crates/app-gateway/tests/blinks_ui_test.rs`

**Steps:**
- [ ] **Step 1: Write failing integration tests in `crates/app-gateway/tests/blinks_ui_test.rs`** asserting:
  - `GET /` returns `200 OK` HTML containing `"Verifiable AI inference router on Solana"`, `data-type="software"`, `/assets/system.css`, `/studio`, and zero `#9945ff`.
  - `GET /studio` returns `200 OK` HTML containing `"Shadow API Truth Board"`, `"Live Routing Pulse Visualizer"`, `"Credits &amp; List GPU"`, and zero `#9945ff`.
  - `GET /assets/system.css` returns `200 OK` with `text/css`, while `GET /assets/..%2F..%2FCargo.toml` or `/assets/../Cargo.toml` is rejected (`400` or `404`).
- [ ] **Step 2: Run `cargo test -p app-gateway --test blinks_ui_test` and confirm TDD Red failure.**
- [ ] **Step 3: Copy `.agents/skills/design-taste-frontend/assets` into `apps/web/public/assets`, wire `/studio` and path-traversal-safe `/assets/*path` in `proxy.rs` + `blinks_and_ui.rs`, and implement the 5-screen `tasteskill` `/` page + `100svh` `/studio` workspace.**
- [ ] **Step 4: Run `cargo test -p app-gateway --test blinks_ui_test` and confirm TDD Green.**

### Task 2: `design-taste-frontend` Copy Lint & Headless Chrome Visual QA Gate

**Files:**
- Verify: `GET /` and `GET /studio` rendered HTML against `.agents/skills/design-taste-frontend/scripts/`

**Steps:**
- [ ] **Step 1: Run `copy-lint.mjs --kind software` on the rendered `/` HTML and resolve any FAILs or unintended WARNs.**
- [ ] **Step 2: Run `deal.mjs` / `start.mjs` / `moments.mjs` setup if needed and run `check.mjs`, `consistency.mjs`, and `shoot.mjs` in headless Chrome across `1440x900`, `1024x768`, `820x1180`, `768x1024`, and `390x844` (saving screenshots in `.taste-skill/shots/` and visually inspecting them via `view_file`).**
- [ ] **Step 3: Fix any layout, fold, contrast, or edge alignment finding until Chrome visual checks pass cleanly.**

### Task 3: Sync Standalone Next.js 15 (`apps/web`) Routes (`/`, `/studio`, `/dashboard`, `/providers/new`) & Final Smoke Verification

**Files:**
- Modify: `apps/web/src/app/page.tsx`
- Create: `apps/web/src/app/studio/page.tsx`
- Modify: `apps/web/src/components/TruthBoardClient.tsx`
- Modify: `apps/web/src/app/globals.css`
- Modify: `scripts/smoke_demo.sh`

**Steps:**
- [ ] **Step 1: Update `apps/web` so `/` mirrors the 5-screen zero-trust flagship page and `/studio` renders the dedicated `100svh` left-rail Studio (`TruthBoardClient`) with hash deep-link support (`#chat`, `#truth`, `#gpu`, `#credits`).**
- [ ] **Step 2: Run full `CARGO_NET_OFFLINE=true bash scripts/smoke_demo.sh` (`cargo test --workspace` + `cargo check --workspace --all-targets` + live stdio MCP handshake) and verify 100% pass with 0 warnings.**
- [ ] **Step 3: Commit cleanly as `JD <josurz98@gmail.com>`, fetch/rebase `origin/main`, push to `main`, and verify remote SHA.**
