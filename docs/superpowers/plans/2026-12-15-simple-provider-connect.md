# Simple Provider Connect Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Adding a provider in the Studio becomes: pick a provider, paste an API key, tick the available models. No base URL, model-ID mapping, price or wallet fields.

**Architecture:** A fixed server-side preset list (id, name, base URL) in `app-providers`. Two gateway endpoints: `discover` (key → the provider's model list, key not stored) and `connect` (key + chosen model ids → add rows to the existing seeded provider or register a new one, then save the key through the existing encrypted vault). The browser never sends a URL. The Studio Add tab gets a three-step component replacing the old seven-field form.

**Tech Stack:** Rust (axum, rusqlite, reqwest via the existing `UpstreamTransport`), Next.js/TypeScript/shadcn.

**Spec:** `docs/superpowers/specs/2026-12-15-simple-provider-connect-design.md`

## Global Constraints

- The browser sends only `{provider, api_key}` (discover) and `{provider, api_key, models}` (connect). Any `endpoint_url` field is rejected/ignored; the base URL comes from the preset.
- Presets (exact): `openrouter` → provider id `seed_openrouter_free`, `https://openrouter.ai/api/v1`; `groq` → `seed_groq_free`, `https://api.groq.com/openai/v1`; `gemini` → `seed_gemini_free`, `https://generativelanguage.googleapis.com/v1beta/openai`; `openai` → new provider id `preset_openai`, `https://api.openai.com/v1`, name `OpenAI`.
- A key is saved only after the provider accepted it; it is never logged, echoed in a response, or put in an error message.
- Mutating/key-spending endpoints call `state.require_operator(&headers)` like the existing provider-key handlers.
- Model slug = the provider's own model id (unique per provider); row id is `{provider_id}:{slug}`; price defaults to `0`; `supports_zero_retention` is `false` for newly added models (SunRoute has not verified it).
- Already-present models are skipped, never duplicated or overwritten.
- Stale seeded models: on a successful `connect` for a seeded preset, seeded `provider_models` rows whose `upstream_model_id` is NOT in the provider's fetched list are deleted, unless a `marketplace_listings` row references them. Reason: the seeded OpenRouter ids (`deepseek/deepseek-r1:free`, `meta-llama/llama-3.3-70b-instruct:free`, `qwen/qwen-2.5-coder-32b-instruct:free`) no longer exist on OpenRouter, so "Run check" on that provider returns 404. Pruning happens only after the key was accepted and only for the provider being connected.
- Payout wallet is never typed: the connected wallet if the request carries a valid one, else the gateway authority pubkey.
- Do not change the Marketplace tab's "list an endpoint you operate" form or `/v1/providers/register`.
- Rust: run `rustfmt --edition 2021` only on files you changed. Web: no `npm run build` while the user's server on :3000 runs; verify with `npx tsc --noEmit` and your own `npm run dev -- --port 3002`. Never pkill; never touch ports 3000/8080.

## Review Focus

- Provider returns 401/403 or an HTML error page: `discover` returns a clear "key rejected", and `connect` stores nothing.
- Provider returns thousands of models or a huge body: response size is capped and the list is truncated with a flag.
- `connect` with an empty `models` list, an id not in the provider's list, or duplicates in the request: 400 / skipped, nothing partially written.
- Connecting a seeded preset twice, or when the OpenRouter seeded row has a user-added key already: idempotent, no duplicate models.
- A check against a model the provider no longer lists (HTTP 404) must say the provider does not recognise the model, never "missing or invalid API key"; 401/403 says the key was rejected.
- A provider name in an error or a model id containing odd characters (`/`, `:`, unicode, very long) renders safely and keeps a valid slug.

---

### Task 1: Preset list and add-models helper (`app-providers`)

**Files:**
- Create: `crates/app-providers/src/presets.rs`
- Modify: `crates/app-providers/src/lib.rs` (export), tests in `crates/app-providers/tests/presets_test.rs`

**Interfaces:**
- Produces:
  - `pub struct ProviderPreset { pub key: &'static str, pub name: &'static str, pub provider_id: &'static str, pub endpoint_url: &'static str, pub seeded: bool }`
  - `pub fn provider_presets() -> &'static [ProviderPreset]` (order: openrouter, groq, gemini, openai) and `pub fn preset(key: &str) -> Option<&'static ProviderPreset>`
  - `pub fn add_models_to_provider(db: &Database, provider_id: &str, models: &[ModelListingInput]) -> Result<usize, ProviderError>` — inserts `provider_models` rows (id `{provider_id}:{model_slug}`, `avg_latency_ms` 250, `is_free_demo` = price 0), skipping existing ids, all in one transaction; returns the number inserted; errors if the provider row does not exist or a slug is empty/over 200 chars.
  - `pub fn prune_missing_models(db: &Database, provider_id: &str, keep_upstream_ids: &[String]) -> Result<usize, ProviderError>` — only for providers with `is_seeded = 1`; deletes that provider's `provider_models` rows whose `upstream_model_id` is not in `keep_upstream_ids` and that no `marketplace_listings.model_id` references; returns the count; never deletes if `keep_upstream_ids` is empty.

- [ ] **Step 1: Write failing tests** in `presets_test.rs`: `presets_have_the_exact_urls_and_ids` (the four constraint rows verbatim); `unknown_preset_is_none`; `add_models_inserts_new_and_skips_existing` (seed DB via `seed_database`, add 2 models to `seed_groq_free` where one already exists → returns 1); `add_models_to_missing_provider_errors`; `prune_removes_only_unlisted_unreferenced_seeded_rows` (keep list contains one seeded id → the other seeded rows go, a row referenced by `marketplace_listings` stays, a non-seeded provider is untouched, an empty keep list deletes nothing); `add_models_rejects_empty_and_overlong_slug_and_writes_nothing` (mixed valid+invalid list → error and zero rows added).
- [ ] **Step 2: Run** `cargo test -p app-providers --test presets_test` — Expected: compile failure / FAIL.
- [ ] **Step 3: Implement** `presets.rs` and the helper (one `unchecked_transaction`, validate everything before inserting).
- [ ] **Step 4: Run** the same test — Expected: all pass; then `cargo test --workspace` green.
- [ ] **Step 5: Commit** `git add crates/app-providers && git commit -m "feat: provider presets and add-models helper"`

### Task 2: `discover` and `connect` endpoints (`app-gateway`)

**Files:**
- Create: `crates/app-gateway/src/provider_connect.rs`
- Modify: `crates/app-gateway/src/lib.rs` (mod), `crates/app-gateway/src/proxy.rs` (routes only), tests in `crates/app-gateway/tests/provider_connect_test.rs`

**Interfaces:**
- Consumes: Task 1 (`preset`, `add_models_to_provider`, `provider_presets`), `AppState::{require_operator, set_provider_key, authority_signer}`, `register_external_provider`, the existing `UpstreamTransport` (`AppState::with_mock_upstream_and_solana` mocks it in tests).
- Produces:
  - `POST /v1/providers/discover` body `{provider: String, api_key: String}` → `200 {"provider": "openrouter", "models": [{"id": String, "name": String, "free": Option<bool>}], "truncated": bool}`. `free` is `Some(true/false)` only where the provider reports pricing (OpenRouter: both `pricing.prompt` and `pricing.completion` equal `"0"`), else `None`. Free models sort first. At most 500 models returned (`truncated` true beyond that). Response body read is capped at 2 MiB. 401/403 from the provider → `400 {"error":{"message":"The provider rejected this API key"}}`. For `openrouter` additionally validate the key with `GET {base}/key` (the models list is public there).
  - `POST /v1/providers/connect` body `{provider: String, api_key: String, models: [String], wallet?: String}` → `200 {"provider_id": String, "added": usize, "skipped": usize, "removed": usize}`. Re-validates the key through the same fetch, requires every requested id to be in the provider's returned list (else 400, nothing written), adds rows (seeded presets: `add_models_to_provider` on the seeded id; `openai`: `register_external_provider` with id `preset_openai` on first connect, `add_models_to_provider` afterwards), then for seeded presets `prune_missing_models(db, provider_id, <all fetched upstream ids>)`, then `set_provider_key(provider_id, api_key)`, then invalidates the `v1_models` and `v1_leaderboard` caches. Unknown `provider` → 400. `models` empty or >50 → 400.
  - Pure `fn parse_models(preset_key: &str, body: &Value) -> Vec<DiscoveredModel>` (public in-crate, unit-tested): OpenAI-style `{data:[{id}]}`; Gemini's OpenAI-compat list may return ids prefixed `models/` — strip that prefix.

- [ ] **Step 1: Write failing tests**: `parse_models` for OpenRouter (free detection from pricing, free first), Groq/OpenAI shape, Gemini `models/` prefix stripped, garbage body → empty; HTTP-level tests through the router with a mock upstream: discover happy path; discover with provider 401 → 400 and the key absent from the body; connect adds models and `resolve_operator_key` returns the key afterwards; connect with an id not in the list → 400 and `resolve_operator_key` is None and no rows added; connect twice → second reports `skipped` and no duplicate rows; unknown provider → 400; empty models → 400; `endpoint_url` in the body is ignored (assert the mock saw the preset URL).
(Add to the tests: connecting `openrouter` with the seeded stale ids not in the mocked list removes them and `removed` counts them.)
- [ ] **Step 2: Run** `cargo test -p app-gateway --test provider_connect_test` — Expected: FAIL (routes missing).
- [ ] **Step 3: Implement** `provider_connect.rs` and register both routes in `proxy.rs` (`DefaultBodyLimit` 16 KiB on both). Fetch via the existing upstream transport (read how `dispatch_upstream`/`openrouter_json` build requests) so tests can mock it.
- [ ] **Step 4: Run** the test file, then `cargo test --workspace` — Expected: all pass.
- [ ] **Step 5: Commit** `git add crates && git commit -m "feat: discover and connect provider endpoints"`

### Task 3: Studio Add flow and docs (`apps/web`, `README.md`)

**Files:**
- Create: `apps/web/src/components/studio/providers/ProviderConnect.tsx`
- Modify: `apps/web/src/components/studio/providers/ProvidersView.tsx` (replace `AddProviderForm` usage and delete the old form), `apps/web/src/components/studio/useStudio.ts` only if `registerProvider` becomes unused (remove it then), `README.md`

**Interfaces:**
- Consumes: Task 2 endpoints (operator token header exactly as the existing provider-key calls in `useStudio.ts` send it), `Studio` (`s.wallet`, `s.refresh` or the existing refresh function, `s.setNotice`), `ProvidersView`'s `onRegistered`/`onKey` flow.
- Produces: `ProviderConnect({ s, onDone })` component with three steps: (1) provider choice from a fixed list of cards (OpenRouter, Groq, Google Gemini, OpenAI — names/ids match the preset keys `openrouter|groq|gemini|openai`), (2) password-type API key field + "Find models" button, (3) checklist of models (free badge where `free === true`, a search box when >15 models, "Select all free" shortcut, a count on the Add button "Add 2 models") + "Add" button. On success: notice "Added N models", refresh providers/models, call `onDone`. Error text comes from the API `error.message`. The key field is cleared after a successful connect and on provider change; never written to storage by the web app.
- Not in scope: custom base URL, price, wallet fields, the Marketplace tab.

- [ ] **Step 1: Implement** `ProviderConnect.tsx` and swap it into the Add tab under the existing OpenRouter-personal connection card (keep that card; it is the browser-side personal key). Remove the old `AddProviderForm` and dead code.
- [ ] **Step 2: Run** `cd apps/web && npx tsc --noEmit` — Expected: no errors.
- [ ] **Step 3: Verify in the browser** (Playwright against your own `npm run dev -- --port 3002`, mocking `/v1/providers/discover`, `/v1/providers/connect` and the studio snapshot routes): fresh Add tab shows 4 provider cards and no URL/price/wallet fields; Find models is disabled without a key; a mocked discover renders the checklist with free badges and the free-first order; Add sends exactly `{provider, api_key, models}` (assert the request body has no `endpoint_url`); a mocked 400 "The provider rejected this API key" shows as an alert and nothing is added; the key input is empty after success.
- [ ] **Step 4:** Document the new flow in `README.md` (where providers are added, the preset list, that keys are saved encrypted, that new models start with zero-retention unverified, OpenAI usage is billed to the key owner by OpenAI).
- [ ] **Step 5: Commit** `git add apps/web README.md && git commit -m "feat: key-and-models provider connect in the Studio"`

### Task 4: Honest "Run check" errors (`app-gateway`)

**Files:**
- Modify: `crates/app-gateway/src/verification.rs:402-410` (the non-success branch), tests in `crates/app-gateway/tests/` (new `check_errors_test.rs`, or the existing verification tests if one exists)

**Interfaces:**
- Produces: a pure `fn upstream_failure_message(provider_name: &str, status: u16) -> String` used by the legacy route's non-success branch: `401|403` → `"{provider_name} rejected the API key (HTTP {status}). Click '+ Provider keys' to paste a valid key."`; `404` → `"{provider_name} does not recognise this model (HTTP 404). The model may have been retired; add current models from Providers → Add."`; `429` → `"{provider_name} is rate-limiting this check (HTTP 429). Try again shortly."`; anything else → `"{provider_name} returned HTTP {status}."`. The marketplace branch is unchanged. The provider's response body is never included.

- [ ] **Step 1: Write failing tests** for each of the four message classes with exact strings above, and that a 404 message does not contain "API key".
- [ ] **Step 2: Run** them — Expected: FAIL (function missing).
- [ ] **Step 3: Implement** the function and use it in `verification.rs`.
- [ ] **Step 4: Run** the tests and `cargo test --workspace` — Expected: pass.
- [ ] **Step 5: Commit** `git add crates && git commit -m "fix: run-check errors say what actually failed"`
