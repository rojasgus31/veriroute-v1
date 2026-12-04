# VeriRoute V2 Frontend Overhaul — Split Flagship Site (`/`) & Full-Screen Studio (`/studio`)

**Date:** 2026-12-04  
**Status:** Draft — Awaiting Partner Approval  
**Kit Foundation:** `.agents/skills/design-taste-frontend` (`tasteskill 2.5.1`, `site-kind: software`, `page-type: software`)

## 1. Intent & Why

VeriRoute's Rust backend, Solana `Token-2022` `$CREDIT` + `x402` settlement engine, Ed25519 canary/fingerprint verification, and stdio MCP server are complete (`21/21` workspace tests passing). However, our current frontend crams marketing narrative, live chat, provider auditing, and GPU registration into a single dense multi-tab admin panel using inline styles and default system fonts.

Furthermore, VeriRoute's core thesis is **cryptographic verification over provider promises** ("don't trust an AI provider's zero-retention policy—verify every route mathematically"). Both the visual architecture and every line of copy must reflect zero-trust engineering precision at the caliber of `x.ai` and `figma.com`.

## 2. Goals, Non-Goals & Anti-Goals

### Goals
- **Split Surface Architecture (Approach 2)**:
  1. **`/` (Flagship Company & Protocol Site)**: A strict 5-screen `design-taste-frontend` narrative experience (`100svh` / `200svh` viewport pacing, `1280px` equal-edge grid, `Geist` + `Geist Mono` typography, lit painted shader panels behind dark UI fragments, `lanes-agent` comet-pulse diagram with real full-color brand icons, and `copy-lint` verified zero-trust copy).
  2. **`/studio` (Dedicated Full-Viewport Workspace App)**: A distraction-free `100svh` application (`grok.com` / `Linear` workspace layout) with a slim left navigation rail (`Chat`, `Truth Board`, `List GPU`, `Vault & MCP`), full-height zero-retention AI streaming chat, live canary breach simulator, inline `1200x630` SVG OpenGraph receipt cards, and SSRF-validated GPU node onboarding.
- **Dual-Runtime Parity**: Serve `/` (`index`), `/studio`, and `/assets/*` identically from both the Rust `app-gateway` binary (`127.0.0.1:8080`) and the standalone Next.js 15 app (`apps/web` on port `3000`).
- **Automated Visual & Copy Gate**: Run `copy-lint.mjs`, `consistency.mjs`, `shoot.mjs`, and `gate.mjs` from `.agents/skills/design-taste-frontend/scripts/` across desktop (`1440x900`), tablet (`820x1180`, `768x1024`), and mobile (`390x844`) viewports before shipping.

### Non-Goals
- Changing any SQLite schema, Solana `Token-2022` / `x402` settlement math, MCP JSON-RPC protocol, or `/v1/*` REST API contracts.
- Editing or modifying any file inside `.agents/skills/design-taste-frontend/` (strictly forbidden by `SKILL.md` Rule 6).

### Anti-Goals (What Would Make This a Failure)
- **Trust-based / promise-based copy**: Never write headlines that rely on a provider's "word", "honesty promise", or virtue words (`honest`, `seamless`, `cutting-edge`, `next-generation`). Every claim names the mechanism (canary honeypot URLs, deterministic `seed=42` weight probes, atomic micro-USD holds, Ed25519 signatures).
- **Four-layer dark-on-dark box fatigue**: Never stack dark UI inside dark bordered panels inside dark cards on a dark background. On `/`, dark UI fragments sit over lit soft shader fields (`painterly-landscape`, `silk-folds`, `grain-gradient` in warm sand, sky, and sage palettes).
- **Any violet or lavender (`#9945ff`, OKLCH hue 270–330°)** anywhere in tokens, shaders, gradients, or borders.

## 3. Approaches Considered

| Approach | Description | Trade-Offs | Decision |
| :--- | :--- | :--- | :--- |
| **Approach 1: Unified Single-Page Flagship + Embedded Console** | Embed the full live chat console, breach simulator, Truth Board, and GPU onboarding form directly inside a 5-screen homepage. | Zero extra clicks to chat, **but** forces dense form/state controls onto the narrative homepage and muddies the `60–80 words/screen` `tasteskill` budget. | Rejected |
| **Approach 2: Split Narrative Landing (`/`) + Dedicated App (`/studio`)** | `/` is a pure, fast, high-craft `design-taste-frontend` company & protocol showcase; clicking **Open Studio** opens `/studio` as a dedicated 100%-viewport application. | Keeps `/` visually breathable and compliant with `tasteskill` layout/word-budget gates while giving `/studio` full viewport height for real AI chat and provider ops. | **Selected by JD** |

## 4. Detailed Architecture & Screen Map

### 4.1 Typography, Palette & Kit Deal (Builder's Calls — Adjustable)
- **Type Pairing (`library/type.json` -> `geist`)**: `Geist` (`400`, `500`, `600`, `-0.035em` display tracking) + `Geist Mono` (`400`, `500` tabular numerals for latencies, trust scores, and `$CREDIT` micro-USD amounts).
- **Dark Tech Palette (Zero-Purple)**:
  - Ground `--p-bg`: `#0B0C0E` (soot obsidian)
  - Surface `--p-surface`: `#141619` (one clean step off ground)
  - Primary Ink `--p-ink`: `#F2F4F3` (`>14:1` contrast)
  - Muted `--p-muted`: `#8E959E` (`>5.2:1` contrast)
  - Primary Signal Accent `--p-accent` / `--p-action`: `#00E599` (crisp phosphor emerald; `#071710` action ink at `>10:1` contrast)
  - Lit Card Grounds (`data-ground="sand"` + per-card `sand`, `sky`, `sage` static baked WebGL fields so UI fragments pop like `x.ai`).
- **Buttons & Radius**: `data-radius="soft"` (`8/12/20px`), `data-buttons="pill"`, `data-motion` active (`2px` card lift, tactile button step/press, `prefers-reduced-motion` respected).

### 4.2 Surface A: `/` — Flagship Narrative Site (5 Strict Viewport Screens)

1. **Fixed Top Header (`header.nav`, `72px`)**:
   - Left: Geometric ring/prism mark + `VeriRoute` in `Geist` `20px`.
   - Center/Links: `Proof`, `Routing`, `Providers`, `Developers` (clean `#id` anchors on `/`).
   - Right: Secondary plain link `Truth Board` (`/studio#truth`) + one filled pill primary CTA `Open Studio` (`/studio`).

2. **Screen 1 — Hero (`section.hero.hero--centred`, `100svh`, `data-enter`)**:
   - **Pill**: `Solana Devnet Live` · `Zero-trust inference protocol`
   - **Zero-Trust `h1` (`72px`, max 2 lines — Partner Choice)**:
     - *Default Proposal*: **`Verifiable AI inference router on Solana`**
   - **Sub-line (`p.hero__lead`, 24 words)**: *"Every route plants single-use canary traps and deterministic weight probes—slashing prompt-logging GPUs to 0/100 and settling verified tokens in micro-USD."*
   - **Actions**: `Open Studio` (`/studio`, primary pill) + `See how verification works` (`#proof`, secondary pill).
   - **Hero Stage (`.hero__window` with `data-fx="painterly-landscape"`)**: Lit horizon shader holding a dark `d-win--dark` product frame stepping cleanly through a real request (`Prompt + Canary Trap Dispatched` -> `Gemini 2.5 Flash Fingerprint Verified (42 ms)` -> `Ed25519 Solana Receipt Signed • $0.0004 CREDIT`).

3. **Screen 2 — Mechanism & Lit-Panel `2x2` Proof Grid (`section#proof.section.g2`, `200svh`)**:
   - **Heading (`h2`, `48px`)**: `Verify the compute. Never trust the endpoint.` `<span class="muted">Four cryptographic checks on every provider.</span>`
   - **4 Open `x.ai` Feature Tiles (`.card--row.card--open.span-6`)**:
     1. *Catches prompt scrapers red-handed*: `chat` / `notify` UI fragment on a warm `sand` `grain-gradient` panel showing a single-use `/v1/canary/trap` hit instantly dropping a snooping node from `96/100` to `0/100 QUARANTINED`.
     2. *Detects silent model downgrades*: `diff-review` fragment on a `sky` `silk-folds` panel comparing expected `seed=42` deterministic token checksums against a quantized shadow model.
     3. *Settles per token on Solana*: `stat` fragment on a `sage` `grain-gradient` panel showing atomic `Token-2022` `$CREDIT` micro-USD holds, `100%` automatic 502 error refunds, and `x402` USDC challenges.
     4. *Drops into Cursor and Claude Code*: `terminal-run` fragment showing `cargo run -p app-mcp` exposing verified routing tools over stdio with real full-color tool icons (`Solana`, `Google Gemini`, `Meta`, `Anthropic`).

4. **Screen 3 — Live Topology Diagram Band (`section#routing.section`, `100svh`)**:
   - **Heading (`h2`)**: `One OpenAI endpoint across audited GPU lanes.` `<span class="muted">Breached nodes sever automatically in under 50 milliseconds.</span>`
   - **Visual**: Full-width `assets/diagrams/diagram.js` (`lanes-agent` layout) with `3.2s` glowing emerald comet pulses running from `Client + Canary` -> `VeriRoute x402` -> parallel `Google Gemini`, `Groq OSS-120B`, and `DePIN H200` lanes (with local full-color SVG icons fetched via `icons.mjs`) -> `Solana Ed25519 Attestation`.

5. **Screen 4 — Live Provider Snapshot & Economics (`section#providers.section`, `100svh`)**:
   - **6/6 Split**: Left column explains permissionless HTTPS GPU supply (`3%` protocol routing fee, strict RFC1918/loopback SSRF shield, `85/100` probationary entry) with CTA `List a GPU node` (`/studio#gpu`); right column renders clean `.rows` hydrated live from `GET /v1/providers/leaderboard` showing real-time trust scores and status.

6. **Screen 5 — Closing Wordmark & Protocol Footer (`footer.closing.footer--dark`, `100svh`)**:
   - `close--word` row with `h2` *"Route your first verified prompt"*, primary `Open Studio` button (`/studio`), full-width `VeriRoute` display wordmark, Solana Blink `/api/actions/topup` link, and explicit non-transferable `$CREDIT` + offchain canary disclosures.

### 4.3 Surface B: `/studio` — Dedicated Full-Viewport Workspace App (`100svh` App Shell)

Designed like `grok.com` and `Linear`—zero marketing clutter, 100% focused utility sharing the exact `Geist` + `Geist Mono` font system and `#0B0C0E` / `#00E599` tokens:
- **Slim Left Rail (`240px` desktop, collapsible sheet on `<768px`)**:
  - Back to `/` (`VeriRoute` logo)
  - 4 clean workspace views:
    1. **Verified Chat** (default): Full-height distraction-free conversation stream, horizontal model pills with real brand icons + `Ready` / `Connect Free Key` status, starter prompt chips, streaming indicator, and a crisp 1-line cryptographic receipt footer under each AI reply (with optional `Inspect Raw Headers` drawer).
    2. **Shadow API Truth Board**: Live provider telemetry list, 1-click **Test Honesty** (`POST /v1/audits/run`), **Live Routing Pulse Visualizer** with 1-click **Simulate Live Privacy Breach** (`GET /v1/canary/trap/:token`), **Restore Demo Nodes**, and inline `1200x630` signed SVG OpenGraph receipt gallery.
    3. **List GPU Node**: Clean 6-field form wired to `POST /v1/providers/register` with visible `<label for>` labels, SSRF validation feedback, and instant Truth Board refresh.
    4. **Credits & MCP Key**: Live `$CREDIT` + `TGE Points` vault (`GET /v1/credits/balance`), 1-click Solana Phantom/Solflare connect, Solana Blink `/api/actions/topup` spec link, `+ Live AI Keys` hot-loader (`POST /v1/admin/provider-keys`), and 1-click `vr_demo_...` bearer key copy for `app-mcp`.

## 5. Static Asset & Test Strategy (Builder's Calls)

1. **Kit Asset Serving Without Touching `.agents/skills/`**:
   - Copy `.agents/skills/design-taste-frontend/assets/` to `apps/web/public/assets/` and run `icons.mjs` to populate `apps/web/public/assets/icons/` with local full-color SVGs (`google-gemini`, `solana`, `meta`, `anthropic`, `github`).
   - Add a safe read-only `/assets/*path` static file handler in `crates/app-gateway` reading from `apps/web/public/assets/` (with path-traversal sanitization and accurate `Content-Type` headers) so `cargo run -p app-gateway` on `127.0.0.1:8080` renders every font, stylesheet, WebGL shader, diagram, and icon identically to Next.js!
2. **Integration Tests (`crates/app-gateway/tests/blinks_ui_test.rs`)**:
   - Verify `GET /` serves the `design-taste-frontend` narrative homepage (`200 OK`, zero `#9945ff`, links `/assets/system.css` and `/studio`).
   - Verify `GET /studio` serves the dedicated full-viewport Studio (`Shadow API Truth Board`, `Live Routing Pulse Visualizer`, `Credits &amp; List GPU`, zero `#9945ff`).
   - Keep all `POST /v1/providers/register`, `GET /v1/credits/balance` (`points_accrued`), OpenGraph SVG, and Solana Actions v2.2 Blink assertions green.
