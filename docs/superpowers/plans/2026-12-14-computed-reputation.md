# Computed reputation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Provider trust becomes a score computed from recorded evidence; nothing in the code sets it by hand.

**Architecture:** An append-only `evidence_events` table is the only input. A pure function in `crates/app-gateway/src/reputation.rs` turns events into a score (Wilson lower bound, tier weights, time decay, breach cap). `providers.trust_score` stays as a cache that only `record_evidence` writes, so existing readers (routing, listings, headers) keep working.

**Tech Stack:** Rust, rusqlite, axum; Next.js only for the "Unrated" badge.

**Spec:** `docs/superpowers/specs/2026-12-13-open-inference-marketplace-design.md` (section 3). Later phases (in-band probes, signed registration, Solana anchoring) are separate plans.

## Global Constraints

- Keep Rust; no new crates.
- Scores are integers 0..=100. `PRIOR_SCORE = 50` and the routing floor `MIN_ROUTABLE_TRUST_SCORE = 50` are unchanged, so an unrated provider stays routable.
- `HALF_LIFE_SECS = 14 * 86_400`. `MIN_WEIGHT_FOR_RATING = 5.0`. Wilson `z = 1.64`.
- A breach is permanent: score 0 and `canary_breached = 1` regardless of later evidence.
- `record_evidence` must not open its own transaction (callers already hold one in `verification.rs`).
- No endpoint returns `triggered_ip` or user agents.
- No code path writes `providers.trust_score` except `record_evidence`.

## Review Focus

1. Provider with no evidence: routable, score 50, `unrated = true`, never ranked above a proven provider with a score above 50.
2. Empty or all-zero-weight evidence must not divide by zero.
3. Event timestamps in the future (clock skew) count as age 0.
4. Spamming `/v1/audits/run` must not move a score: at most one audit event per provider per 600 s is recorded.
5. Failures that are old fade; a provider that failed 3 times (below 5 weight) is not dropped from routing yet.

---

### Task 1: Evidence table

**Files:**
- Modify: `crates/app-db/src/lib.rs` (migration in `configure_and_migrate`, new row type and two methods)
- Test: `crates/app-db/tests/schema_test.rs`

**Interfaces:**
- Produces: `pub enum EvidenceKind { ProbePass, ProbeFail, RequestOk, RequestError, Breach }` with `as_str()` and `from_db(&str) -> Option<Self>`.
- Produces: `pub struct EvidenceRow { pub id: String, pub provider_id: String, pub model_slug: String, pub kind: EvidenceKind, pub tier: i64, pub latency_ms: i64, pub evidence_hash: Option<String>, pub created_at: i64 }`.
- Produces: `Database::insert_evidence(&self, &EvidenceRow) -> Result<(), DbError>` and `Database::list_evidence(&self, provider_id: &str) -> Result<Vec<EvidenceRow>, DbError>` (ordered by `created_at`, then rowid).

- [ ] **Step 1:** Write test `evidence_rows_round_trip_in_order` in `schema_test.rs`: insert a provider, insert three events with `created_at` 30, 10, 20, assert `list_evidence` returns them as 10, 20, 30 and `kind` survives.
- [ ] **Step 2:** Run `cargo test -p app-db evidence` and expect a compile failure (type missing).
- [ ] **Step 3:** Add the table `evidence_events (id TEXT PRIMARY KEY, provider_id TEXT NOT NULL REFERENCES providers(id), model_slug TEXT NOT NULL, kind TEXT NOT NULL, tier INTEGER NOT NULL, latency_ms INTEGER NOT NULL, evidence_hash TEXT, created_at INTEGER NOT NULL)` plus an index on `(provider_id, created_at)`, and the type and methods above.
- [ ] **Step 4:** Run `cargo test -p app-db` and expect all pass.
- [ ] **Step 5:** Commit `feat(db): append-only evidence_events table`.

### Task 2: Pure scoring function

**Files:**
- Create: `crates/app-gateway/src/reputation.rs`
- Modify: `crates/app-gateway/src/lib.rs` (`pub mod reputation;`)

**Interfaces:**
- Consumes: `EvidenceRow`, `EvidenceKind` from Task 1.
- Produces: constants `PRIOR_SCORE: i64`, `MIN_WEIGHT_FOR_RATING: f64`, `HALF_LIFE_SECS: i64`.
- Produces: `pub struct Reputation { pub score: i64, pub samples: i64, pub success_rate: Option<f64>, pub p50_latency_ms: Option<i64>, pub unrated: bool }`.
- Produces: `pub fn compute(events: &[EvidenceRow], now: i64) -> Reputation`.

Rules: weight of an event = `max(tier, 1) as f64 * 0.5^(age / HALF_LIFE_SECS)`, age clamped at 0. Success kinds: `ProbePass`, `RequestOk`; failure kinds: `ProbeFail`, `RequestError`. Total weight below `MIN_WEIGHT_FOR_RATING` gives `score = PRIOR_SCORE`, `unrated = true`. Otherwise `score = round(100 * wilson_lower(success_w, total_w, 1.64))`. Any `Breach` gives score 0 and `unrated = false`. `p50_latency_ms` is the median of `RequestOk` latencies, `samples` counts non-breach events.

- [ ] **Step 1:** Write unit tests in the module: `no_events_is_unrated_prior`, `ten_passes_scores_between_70_and_85`, `fifty_passes_beats_ten_passes`, `three_failures_stay_unrated`, `many_failures_drop_below_50`, `old_failures_fade` (failures 90 days old plus 10 recent passes score above 70), `future_timestamps_count_as_now`, `breach_is_permanent` (breach then 100 passes still 0), `heavier_tier_counts_more`.
- [ ] **Step 2:** Run `cargo test -p app-gateway reputation` and expect failure.
- [ ] **Step 3:** Implement `compute` per the rules; use `f64`, guard `total_w <= 0.0`.
- [ ] **Step 4:** Run the same command and expect pass.
- [ ] **Step 5:** Commit `feat(gateway): pure reputation scoring`.

### Task 3: The single writer

**Files:**
- Modify: `crates/app-gateway/src/reputation.rs`
- Test: `crates/app-gateway/tests/reputation_test.rs` (new)

**Interfaces:**
- Consumes: `compute`, `Database::insert_evidence`, `Database::list_evidence`.
- Produces: `pub fn record_evidence(db: &Database, row: EvidenceRow, now: i64) -> Result<Reputation, GatewayError>` (insert, recompute, `UPDATE providers SET trust_score`, and on `Breach` also `canary_breached = 1`; no transaction of its own).
- Produces: `pub fn reputation_of(db: &Database, provider_id: &str, now: i64) -> Result<Reputation, GatewayError>`.

- [ ] **Step 1:** Write `record_evidence_updates_the_cached_score_and_breach_sticks` in `reputation_test.rs`: 10 `RequestOk` events lift `providers.trust_score` above 50; a `Breach` sets it to 0 and `canary_breached` to 1; later passes leave it at 0.
- [ ] **Step 2:** Run it and expect failure.
- [ ] **Step 3:** Implement both functions.
- [ ] **Step 4:** Run `cargo test -p app-gateway` and expect pass.
- [ ] **Step 5:** Commit `feat(gateway): record_evidence is the only trust writer`.

### Task 4: Route all evidence through it

**Files:**
- Modify: `crates/app-gateway/src/verification.rs` (audit and canary handlers), `crates/app-gateway/src/proxy.rs` (chat handler, demo reset), `crates/app-gateway/src/main.rs` (remove demo trust `UPDATE`), `crates/app-providers/src/seed_catalog.rs`, `crates/app-providers/src/registry.rs`
- Test: `crates/app-gateway/tests/verification_test.rs`, `crates/app-providers/tests/registry_test.rs`, `crates/app-gateway/tests/reputation_test.rs`

**Interfaces:**
- Consumes: `record_evidence`, `EvidenceRow`, `EvidenceKind`.

- [ ] **Step 1:** Update tests first. In `verification_test.rs` the missing-key case now expects trust `== 50` unchanged. Add to `reputation_test.rs`: `chat_success_and_upstream_failure_record_request_events` (one OK and one 502 through the router give one `RequestOk` with measured latency and one `RequestError`), `repeat_audits_within_600s_record_one_event`, `canary_trap_records_breach_and_zeroes_score`.
- [ ] **Step 2:** Run `cargo test --workspace` and confirm the new tests fail.
- [ ] **Step 3:** In `verification.rs`: replace the `+1` / `-FINGERPRINT_TRUST_PENALTY` arithmetic and the `UPDATE providers SET trust_score` with `record_evidence` (`ProbePass` / `ProbeFail`, tier 1, hash of the attestation signature) guarded by the 600 s rule; return the recomputed score as `updated_trust_score`. In the canary handler record `Breach`. Remove `FINGERPRINT_TRUST_PENALTY` and its re-export.
- [ ] **Step 4:** In `proxy.rs`: time the upstream call in `chat_completions_handler` and record `RequestOk` (tier 1) at success settlement, `RequestError` on transport failure or non-success status other than 401/403 (those mean our key problem, not provider fault). Make the demo reset delete evidence rows and clear `canary_breached`, then recompute, instead of writing numbers. Delete the trust `UPDATE` loop in `main.rs`.
- [ ] **Step 5:** In `seed_catalog.rs` remove `trust_score` from `SeedProviderSpec` and insert seeded providers at `PRIOR_SCORE`; in `registry.rs` set `INITIAL_EXTERNAL_TRUST_SCORE` to 50. Fix `registry_test.rs` expectations.
- [ ] **Step 6:** Run `cargo test --workspace` and expect all pass. Run `grep -rn "SET trust_score" crates --include=*.rs` and expect exactly one hit, in `reputation.rs`.
- [ ] **Step 7:** Commit `refactor: trust is derived from evidence only`.

### Task 5: Show it

**Files:**
- Modify: `crates/app-gateway/src/proxy.rs` (leaderboard handler), `apps/web/src/components/studio/useStudio.ts` (Provider type), `apps/web/src/components/studio/views.tsx` (`ProviderCard`)
- Test: `crates/app-gateway/tests/reputation_test.rs`

**Interfaces:**
- Produces: each leaderboard provider gains `samples: i64`, `success_rate: Option<f64>`, `p50_latency_ms: Option<i64>`, `unrated: bool`.
- Produces: `GET /v1/providers/:id/evidence` returning the last 50 events (`kind`, `tier`, `latency_ms`, `created_at`, `evidence_hash`) and no network identifiers.

- [ ] **Step 1:** Write `leaderboard_reports_samples_and_unrated` and `evidence_endpoint_hides_network_identifiers` in `reputation_test.rs`.
- [ ] **Step 2:** Run them and expect failure.
- [ ] **Step 3:** Implement the leaderboard fields (compute per provider with `reputation_of`) and the evidence route; the leaderboard cache is invalidated by `record_evidence` callers as it is today.
- [ ] **Step 4:** In `ProviderCard` show an "Unrated" badge when `unrated`, otherwise "Trust N/100 from N checks".
- [ ] **Step 5:** Run `cargo test --workspace` and `cd apps/web && npm exec -- tsc --noEmit --incremental false` (errors under `tests/` pre-exist) and expect pass.
- [ ] **Step 6:** Commit `feat: reputation evidence in leaderboard and Studio`.
