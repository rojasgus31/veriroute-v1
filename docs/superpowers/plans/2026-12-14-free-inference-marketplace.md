# Free Inference Marketplace Implementation Plan

> **For implementers:** Work task-by-task using the existing project conventions. Do not execute this plan until it has been reviewed and the working tree has been reconciled with its owner.

**Goal:** Let buyers discover and use free inference and let providers manage free listings, with transparent evidence and no wallet requirement for free use.

**Architecture:** Extend the existing gateway, SQLite registry and Studio rather than introduce a second marketplace. Keep provider-declared free endpoints separate from catalog-verified, key-backed pass-through models; enforce eligibility on the server immediately before every upstream request. Add bounded anonymous buyer sessions, authenticated provider management, and owner-scoped request records.

**Tech stack:** Existing Rust gateway and SQLite database; existing TypeScript Studio.

**Spec:** `docs/superpowers/specs/2026-12-14-free-inference-marketplace-design.md`

## Global constraints

- Free inference only; no paid funding, payouts, Solana anchoring or new claims of on-chain settlement.
- A provider-declared free route must not use any SolRoute-held upstream key, including environment and fallback keys. It is not independently verified.
- A key-backed pass-through route requires fresh independently verified zero pricing; unknown, stale, unsupported or nonzero pricing fails closed.
- A provider declaration describes the provider's offer, not a guarantee about its upstream costs or behavior.
- Do not expose the cofounder's model until its details, licensing and availability are confirmed.
- Preserve existing staged and unstaged changes. Do not commit, reset or overwrite them as part of plan execution without explicit consent.
- Canary tests are limited evidence, not proof of zero retention; configured readiness does not mean real-time upstream availability.

## Scope and sequence

These tasks are interdependent vertical slices, not a paid marketplace plan. Complete the catalog and routing safety gate before enabling anonymous access. Existing user-facing paid or demo routes must remain gated until the free-only policy covers them too. Before Task 1, examine the current diff: the repository has extensive concurrent changes, so line numbers and previous implementation observations may no longer apply. Establish a baseline by running the existing tests and record failures without altering user work.

## Review focus

1. A paid, stale, missing or partially priced model must never reach a key-backed upstream: Task 2 tests every case and checks the mock received zero requests.
2. A declared-free route that acquires an environment or runtime key after registration must be rejected at request time: Task 3 tests both key sources.
3. Anonymous users must not create unlimited sessions or route unlimited traffic: Task 4 tests issuance and request limits, expiration and restarts.
4. A provider cannot edit another provider's model, change a verified model's upstream ID or send gateway requests to private addresses: Task 5 tests authorization and SSRF at registration and at request time.
5. Request history must not disclose another user's records or any prompt, response or secret: Task 6 tests owner isolation and retention.

## Task 1: Baseline and inventory

**Files:** Read `crates/app-db/src/lib.rs`, `crates/app-providers/src/registry.rs`, `crates/app-gateway/src/proxy.rs`, `crates/app-gateway/src/blinks_and_ui.rs`, `crates/app-gateway/src/verification.rs`, `apps/web/src/components/studio/`, and relevant tests. Do not change them in this task.

- [ ] Run `cargo test --workspace` and the existing web test command from `apps/web/package.json`; record the results and any pre-existing failures.
- [ ] Trace all chat routes, streaming and non-streaming branches, model lookups, credential fallback paths, and session issuance. Note where routing chooses a provider and where an upstream HTTP call begins.
- [ ] Inspect the current database migration style and provider evidence representation. Map the actual files and test entry points before implementing the tasks below; preserve concurrent changes.

## Task 2: Free-price eligibility and catalog refresh

**Files:** Modify `crates/app-db/src/lib.rs`, `crates/app-providers/src/registry.rs`; add gateway catalog handling under `crates/app-gateway/src/`; add tests under `crates/app-providers/tests/` and `crates/app-gateway/tests/`.

**Contract:** Persist each listing's `price_basis` (`verified_free` or `provider_declared_free`), verification source, verification timestamp and enabled state. Existing listings migrate to disabled/unverified; never infer verification from an existing zero price. The first supported verified source is OpenRouter's model catalog; other keyed sources remain unavailable until implemented.

- [ ] Write failing tests for fresh zero input **and** output pricing, nonzero pricing, missing or malformed prices, missing model IDs, expired data, catalog failure, and a changed upstream model ID. Assert nonzero, incomplete or stale data never yields `verified_free`.
- [ ] Implement source parsing and persistence. Treat verification as valid for at most 15 minutes; require the catalog's relevant input and output token prices to be zero and reject any known nonzero additional charges. Missing or unrecognized charge information must not be treated as proof of zero cost. Retain the last snapshot for display only after it expires.
- [ ] Implement bounded catalog fetching with timeouts, no redirects to untrusted destinations, and a configurable test endpoint restricted to tests. Refresh before expiration; if refresh fails, show the last verification time and disable the affected route once expired.
- [ ] Run the focused catalog tests and `cargo test -p app-providers`; confirm all pass.

## Task 3: Enforce free-only routing

**Files:** Modify `crates/app-gateway/src/proxy.rs` and route selection in `crates/app-providers/src/registry.rs`; test in `crates/app-gateway/tests/proxy_ledger_test.rs`.

- [ ] Write mock-upstream integration tests for both response modes. Assert that paid, unknown, expired, disabled and changed-ID verified listings produce no upstream call. Assert a declared-free route with any resolved operator, environment or fallback key produces no upstream call. Assert eligible routes succeed and a 429 is reported as an upstream rate limit.
- [ ] Add a shared eligibility check after the final provider and credentials are resolved and before any HTTP request. Bind verification to the exact provider endpoint and upstream model ID. Recheck after any fallback or route change; never fall back from a free listing to a paid model.
- [ ] Ensure model listing and provider-selection APIs expose only eligible free routes as selectable and label the price basis. Previously cached results cannot bypass the request-time gate.
- [ ] Run the focused integration tests and `cargo test -p app-gateway`.

## Task 4: Wallet-free buyer sessions and abuse limits

**Files:** Modify session handling in `crates/app-gateway/src/blinks_and_ui.rs` and `crates/app-gateway/src/proxy.rs`, database schema in `crates/app-db/src/lib.rs`, and `apps/web/src/components/studio/useStudio.ts`; add gateway tests.

- [ ] Write tests for anonymous session creation without wallet or operator token; store only a hash of the bearer secret. Verify expiration, revoked/invalid token rejection, and that this token cannot access operator or provider-management operations.
- [ ] Implement anonymous sessions with 24-hour expiry, 10 issued sessions per source per hour, and 30 requests per session per hour. Persist the counters so a process restart cannot reset the limit; return HTTP 429 on exhaustion. Use the direct peer address, not untrusted forwarding headers. Document that deployment behind a proxy needs trusted proxy configuration before enabling this endpoint.
- [ ] Add a global maximum of 10 concurrent free upstream requests and a 60-second upstream timeout; release permits on success, error, cancellation and streaming disconnect.
- [ ] Update Studio to obtain an anonymous session without a wallet. Preserve the existing operator flow for administrative operations and do not expose its token to ordinary users.
- [ ] Run gateway session and routing tests and verify limits persist across a simulated restart.

## Task 5: Secure provider and listing management

**Files:** Modify `crates/app-providers/src/registry.rs`, `crates/app-db/src/lib.rs`, gateway provider routes and `apps/web/src/components/studio/views.tsx`; add registry and gateway tests.

- [ ] Write tests showing that an unclaimed provider cannot be edited, an owner can add, edit and disable multiple listings, another owner cannot, and changes to an endpoint or upstream ID invalidate verified pricing. Test private, loopback, redirect and DNS-rebinding destinations at both validation and connection time.
- [ ] Issue a random provider-management bearer secret once at registration, store only its hash, and require it for every modification. Do not reuse buyer or operator credentials. Provide explicit secret rotation and revocation; do not show the secret again after issuance.
- [ ] Permit free provider registration without a payout wallet. Identify listings as independent or third-party pass-through. Permit provider-declared listings only when no gateway-held key resolves; verified pass-through listings use Task 2's catalog evidence.
- [ ] Implement add, update and disable actions for individual models, with duplicate detection and invalidation of cached discovery data. Never expose provider credentials in API responses or logs.
- [ ] Run registry and provider authorization tests. Review endpoint connection behavior against the existing SSRF guard before enabling external registration.

## Task 6: Request records and provider evidence

**Files:** Modify `crates/app-db/src/lib.rs`, `crates/app-gateway/src/proxy.rs` and the existing verification/evidence handlers; add focused gateway tests.

- [ ] Write tests for successful and failed requests, including upstream 429 and disconnect. Assert records include requester identity, model, selected provider, time, outcome, available latency and actual recorded charge; assert they contain no prompt, response, authorization header or upstream key.
- [ ] Persist metadata with a 30-day retention limit. Expose history only to the originating buyer session, delete expired records during normal operation, and support explicit owner deletion. Do not label metadata signed or on-chain.
- [ ] Expose existing audit results and evidence with timestamps, check type and limitations. If an evidence source or sample count is unavailable in the current working tree, return unknown rather than synthesizing data.
- [ ] Add tests proving a different session cannot read or delete the record, expired records are unavailable, and public provider evidence excludes sensitive data. Run the focused gateway tests.

## Task 7: Marketplace and evidence UI

**Files:** Modify `apps/web/src/components/studio/Studio.tsx`, `apps/web/src/components/studio/views.tsx`, `apps/web/src/components/studio/useStudio.ts`, and existing chat components; add UI tests using the project's existing test setup.

- [ ] Write UI tests for multiple providers and models, verified versus declared labels, stale/unavailable prices, missing evidence, and the distinction between configured readiness and actual availability.
- [ ] Add a buyer-facing comparison view with model, provider, free-price basis, evidence and observed reliability. Show sample count and measurement window only when supplied; otherwise show unknown. Permit selection of an eligible listing without silently changing its provider.
- [ ] Add provider listing management and a detail view with checks, limitations and audit receipt links. Explain that canary tests do not prove non-retention and offer a way to report or dispute an outcome without promising automatic resolution.
- [ ] Display owner-scoped request history and accurate request metadata. Preserve existing chat behavior, mobile layouts, keyboard navigation and focus states.
- [ ] Run the web tests, lint and build commands defined by `apps/web/package.json`. Exercise desktop and mobile flows against the test gateway.

## Task 8: End-to-end release gate

**Files:** Extend `scripts/smoke_demo.sh` or add a dedicated free-marketplace smoke test without modifying live user data; update `README.md`.

- [ ] Run an isolated test gateway with two mock providers offering the same model: one declared-free keyless endpoint and one verified-free keyed endpoint with a mock catalog. Browse, compare, create a wallet-free session, route both requests, inspect evidence and retrieve owner-only request records.
- [ ] Change the mock catalog price to nonzero and expire its snapshot. Verify that the keyed route is blocked and no upstream call is made; verify declared-free routes are blocked if a gateway key is configured.
- [ ] Verify provider authorization, rate limits, disabled listings, stale data, failures and cleanup. Run `cargo test --workspace` and the web project's test, lint and build commands; report any pre-existing failures separately.
- [ ] Document free-only behavior, limitations, deployment proxy requirements and operational controls. Do not advertise the cofounder's model or paid payouts as available.
- [ ] Only after these acceptance checks pass, draft the separate paid-marketplace spec, including real funding, wallet ownership, payouts, reconciliation and security/legal review. Do not implement payments under this plan.
