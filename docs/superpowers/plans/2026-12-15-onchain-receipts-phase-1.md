# On-chain Receipts (Phase 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every non-streaming model reply returns a signed receipt with an honest privacy level, which the user can anchor on Solana devnet with their wallet and anyone can verify.

**Architecture:** A pure receipt module in `app-solana` (schema, commitments, sign, verify), a Memo-transaction builder and RPC anchor parser next to the existing devnet transaction code, a gateway `receipts` module that both chat paths call, two stateless endpoints (`anchor`, `verify`), and a Studio UI that keeps receipts in the browser. The gateway stores no prompt, reply, salt or receipt.

**Tech Stack:** Rust (axum, serde, sha2, ed25519-dalek, existing `app-solana` / `app-gateway`), TypeScript / Next.js Studio, wallet-standard signing already in `apps/web/src/lib/solanaDevnetTopup.ts`.

**Spec:** `docs/superpowers/specs/2026-12-15-onchain-receipts-and-wallet-actions-design.md` (Phase 1 only; Phase 2 gets its own plan after Phase 1 is verified).

## Global Constraints

- Devnet only; a cluster guard rejects anything else.
- Receipt schema id `sunroute.inference_receipt.v1`; signing domain `sunroute:receipt:v1|<digest hex>`; Memo text `sunroute:r1:<digest hex>`.
- No prompt, reply, OpenRouter key or wallet secret appears in a receipt, a log line, or an RPC request. Salts are returned to the requester once and never stored. The gateway stores no receipt.
- Fields a provider doesn't report are `null` and are part of the signed digest. The anchor signature is not part of the digest.
- Receipts are issued only for non-streaming replies; failed or partial replies get none.
- Privacy level is computed by the server and is one of `retention_routing_not_requested`, `retention_routing_requested_route_listed`, `canary_checked`, `unverified`, plus a `facts` object. Canary freshness: passed and not triggered within 24 hours.
- A receipt signed by the default dev key says `authority: "dev"`; the UI must not present it as trustworthy.
- `SOLANA_RPC_URL` stays configurable; every RPC call has a timeout of 10 seconds or less, and endpoints that call RPC use the shared concurrency permit (`marketplace_slots`).
- Chat must keep working with no wallet and with RPC unreachable.
- Web has no JS test runner: UI tasks are verified with `npm run typecheck`, `npm run build`, and a Playwright script against the running preview.

## Review Focus

1. **Anchor by the wrong wallet.** A receipt naming wallet A anchored by wallet B must fail the anchor check even though the memo matches. Pinned in Task 6.
2. **Dev-key receipts.** Verification and the UI must say `dev`. Pinned in Tasks 1 and 6.
3. **Leakage.** The serialized receipt contains neither prompt nor reply text, and chat logs nothing new. Pinned in Task 4.
4. **RPC down.** Chat still returns its reply; verify reports `rpc_unavailable` instead of failing. Pinned in Task 6.
5. **Look-alike zero-retention models.** A model whose paid sibling endpoint is zero-retention but whose free endpoint is not must not get the `route_listed` level. Pinned in Tasks 3 and 4.
6. **Malformed input.** A garbage `wallet`, an oversized receipt body, or a receipt with a wrong schema returns a 4xx, not a panic. Pinned in Tasks 4 and 6.

---

### Task 1: Receipt module

**Files:**
- Create: `crates/app-solana/src/receipt.rs`
- Modify: `crates/app-solana/src/lib.rs` (add `pub mod receipt;` and re-exports), `crates/app-solana/src/signer.rs`
- Test: unit tests in `receipt.rs`, one in `signer.rs`

**Interfaces:**
- Produces, in `app_solana::receipt`:
  - `pub const RECEIPT_SCHEMA: &str = "sunroute.inference_receipt.v1";`
  - `pub enum PrivacyLevel { RetentionRoutingNotRequested, RetentionRoutingRequestedRouteListed, CanaryChecked, Unverified }` (serde `snake_case`)
  - `pub enum ReceiptSource { OpenrouterPersonal, MarketplaceDeclared }`, `pub enum AuthorityKind { Configured, Dev }` (serde `snake_case`)
  - `pub struct ReceiptFacts { pub zdr_requested: bool, pub zero_retention_route_listed: Option<bool>, pub safety_retention: Option<bool>, pub canary_checked_at: Option<i64> }`
  - `pub struct ReceiptPrivacy { pub level: PrivacyLevel, pub facts: ReceiptFacts }`
  - `pub struct ReceiptPayload { schema, receipt_id: String, cluster: String, issued_at: i64, source: ReceiptSource, requested_model: String, reported_model: Option<String>, reported_provider: Option<String>, generation_id: Option<String>, prompt_tokens: Option<u64>, completion_tokens: Option<u64>, latency_ms: u64, privacy: ReceiptPrivacy, wallet: Option<String>, authority: AuthorityKind, prompt_commitment: String, reply_commitment: String }` (`schema: String`)
  - `pub struct SignedReceipt { pub payload: ReceiptPayload, pub payload_sha256_hex: String, pub authority_pubkey: String, pub signature_base58: String, pub anchor_signature: Option<String> }`
  - `pub fn new_salt() -> [u8; 32]`, `pub fn commit(salt: &[u8; 32], text: &str) -> String` (hex of `sha256(salt || text)`)
  - `pub fn receipt_digest_hex(payload: &ReceiptPayload) -> Result<String, SolanaError>`
  - `pub fn sign_receipt(signer: &dyn AuthoritySigner, payload: ReceiptPayload) -> Result<SignedReceipt, SolanaError>`
  - `pub fn verify_receipt(receipt: &SignedReceipt) -> Result<(), SolanaError>`
- Produces, on `AuthoritySigner`: `fn is_dev_key(&self) -> bool { false }` (default); `LocalKeypairSigner` returns true when it fell back to the built-in seed. Add `LocalKeypairSigner::from_optional_seed_hex(seed_hex: Option<&str>) -> Result<Self, SolanaError>` and make `from_env_or_dev_default` call it.

- [ ] **Step 1: Write failing tests** in `receipt.rs`: `receipt_round_trips_and_verifies`; `changing_any_signed_field_fails_verification` (loop mutating `requested_model`, `privacy.level`, `wallet` from `None` to `Some`, `reported_provider` from `None` to `Some`, `latency_ms`, `authority`, `reply_commitment`; each must `Err`); `anchor_signature_is_not_part_of_the_digest` (setting `anchor_signature` still verifies); `commitments_differ_by_salt_and_hide_text` (same text, two salts, different outputs; output does not contain the text); `wrong_schema_is_rejected`. In `signer.rs`: `dev_key_is_reported_only_for_the_fallback_seed` using `from_optional_seed_hex(None)` (dev) and `Some(<64 hex chars>)` (not dev).
- [ ] **Step 2: Run** `cargo test -p app-solana receipt signer` — Expected: FAIL, unresolved module and function names.
- [ ] **Step 3: Implement** the interfaces above in `receipt.rs` and `signer.rs`, following the pattern in `attestation.rs` (canonical `serde_json::to_vec` of the payload, SHA-256, `sign_base58` over `sunroute:receipt:v1|<digest>`). Build `new_salt` from two `uuid::Uuid::new_v4()` values (`uuid` is already a dependency of `app-solana`), so no new dependency.
- [ ] **Step 4: Run** `cargo test -p app-solana` — Expected: all pass.
- [ ] **Step 5: Commit** `git add crates/app-solana && git commit -m "feat: signed inference receipt module"`

### Task 2: Memo anchor transaction and RPC parse

**Files:**
- Modify: `crates/app-solana/src/tx_builder.rs`, `crates/app-solana/src/rpc.rs`, `crates/app-solana/src/lib.rs`
- Test: unit tests in both files

**Interfaces:**
- Consumes: the existing instruction/message compiler used by `build_usdc_topup_wire_tx`; `SolanaRpcVerifier`, `MockSolanaVerifier`, `JsonRpcSolanaVerifier`.
- Produces:
  - `pub const MEMO_PROGRAM_ID: &str = "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr";`
  - `pub fn anchor_memo_text(digest_hex: &str) -> String` → `sunroute:r1:<digest_hex>`
  - `pub struct PreparedMemoTx { pub transaction_base64: String, pub message_base58: String, pub payer_wallet: String, pub memo: String, pub recent_blockhash: String }`
  - `pub fn build_memo_wire_tx(payer_wallet: &str, memo: &str, recent_blockhash: &str) -> Result<PreparedMemoTx, SolanaError>` (payer is fee payer and a signer account of the Memo instruction; memo at most 200 bytes)
  - `pub struct MemoAnchor { pub memo: String, pub signer: String, pub slot: u64, pub succeeded: bool }`
  - `pub fn parse_json_parsed_memo_tx(tx: &serde_json::Value) -> Result<MemoAnchor, SolanaError>`
  - trait method `fn fetch_memo_anchor<'a>(&'a self, tx_signature: &'a str) -> Pin<Box<dyn Future<Output = Result<MemoAnchor, SolanaError>> + Send + 'a>>` with a default returning `SolanaError::TransactionNotFound`; `JsonRpcSolanaVerifier` implements it with `getTransaction` (`jsonParsed`, commitment `confirmed`, `maxSupportedTransactionVersion` 0); `MockSolanaVerifier` gets `with_memo_anchor(self, signature: &str, anchor: MemoAnchor) -> Self`.

- [ ] **Step 1: Write failing tests**: `memo_tx_has_one_signature_the_memo_program_and_the_exact_memo_bytes` (decode the base64 wire tx: first byte 1 signature slot, payer is the first account, program id equals `MEMO_PROGRAM_ID`, instruction data equals the memo bytes); `memo_over_200_bytes_is_rejected`; `memo_text_is_prefixed_with_sunroute_r1`; `parse_memo_tx_reads_memo_signer_slot_and_failure` using a fixture `getTransaction` JSON (one success with `meta.err: null`, one with a non-null `err`, one with no memo instruction → `Err`).
- [ ] **Step 2: Run** `cargo test -p app-solana memo` — Expected: FAIL, names not defined.
- [ ] **Step 3: Implement** the interfaces; the memo instruction has one account (payer, signer, readonly) and data is the memo UTF-8 bytes.
- [ ] **Step 4: Run** `cargo test -p app-solana` — Expected: all pass.
- [ ] **Step 5: Commit** `git add crates/app-solana && git commit -m "feat: memo anchor transaction builder and RPC parser"`

### Task 3: Retention facts in the OpenRouter catalog

**Files:**
- Modify: `crates/app-gateway/src/openrouter.rs`
- Test: unit tests in `openrouter.rs`

**Interfaces:**
- Consumes: `restrict_to_retention_routes`, `fetch_catalog`, `CatalogModel`.
- Produces:
  - `CatalogModel` gains `pub retention_route: &'static str` (`"listed" | "degraded" | "none" | "unknown"`) and `pub safety_retention: Option<bool>`, both serialized.
  - `fn annotate_retention(models: &mut [CatalogModel], zdr_list: Option<&Value>)` sets them for every free model without changing `status`; `None` (list unavailable) sets `"unknown"`.
  - A global 10-minute cache for the zero-retention list shared by Strict and Standard fetches; a failed fetch in Standard mode yields `"unknown"` and does not fail the model list. Strict (`zdr=true`) still fails closed as today and still sets `status` via `restrict_to_retention_routes`.

- [ ] **Step 1: Write failing tests**: `free_models_are_annotated_without_changing_status` (listed healthy, listed degraded, absent, and a model whose only zero-retention row is a paid price → `"none"`); `unavailable_list_marks_models_unknown_not_an_error`; `safety_retention_flag_is_carried_from_the_list`.
- [ ] **Step 2: Run** `cargo test -p app-gateway --lib openrouter` — Expected: FAIL.
- [ ] **Step 3: Implement** the interfaces; reuse the zero-price and per-model-id matching already in `restrict_to_retention_routes` (extract the shared matcher rather than duplicating it).
- [ ] **Step 4: Run** `cargo test --workspace` — Expected: all pass.
- [ ] **Step 5: Commit** `git add crates/app-gateway && git commit -m "feat: expose zero-retention route facts for every free model"`

### Task 4: Gateway receipt issuer and personal chat receipts

**Files:**
- Create: `crates/app-gateway/src/receipts.rs`
- Modify: `crates/app-gateway/src/lib.rs` (`mod receipts;`), `crates/app-gateway/src/openrouter.rs` (`Prompt`, `chat`, `chat_result`)
- Test: unit tests in `receipts.rs` and `openrouter.rs`

**Interfaces:**
- Consumes: Task 1 types, Task 3 catalog fields, `AppState::authority_signer()`, `state.brand().solana_cluster`.
- Produces in `receipts.rs`:
  - `pub(crate) struct ReceiptInput<'a> { pub source: ReceiptSource, pub requested_model: &'a str, pub reported_model: Option<String>, pub reported_provider: Option<String>, pub generation_id: Option<String>, pub prompt_tokens: Option<u64>, pub completion_tokens: Option<u64>, pub latency_ms: u64, pub privacy: ReceiptPrivacy, pub wallet: Option<&'a str>, pub prompt: &'a str, pub reply: &'a str }`
  - `#[derive(Serialize)] pub(crate) struct IssuedReceipt { pub receipt: SignedReceipt, pub prompt_salt_hex: String, pub reply_salt_hex: String }`
  - `pub(crate) fn issue_receipt(state: &AppState, input: ReceiptInput<'_>) -> Result<IssuedReceipt, GatewayError>` (rejects a `wallet` that is not a base58 32-byte key with `InvalidRequest`; sets `authority` from `signer.is_dev_key()`; generates `receipt_id` as `rcpt_<uuid simple>`)
  - `pub(crate) fn openrouter_privacy(zdr_requested: bool, model: Option<&CatalogModel>) -> ReceiptPrivacy`
- `Prompt` gains `#[serde(default)] wallet: Option<String>`; the personal chat response gains `"receipt": IssuedReceipt`.

- [ ] **Step 1: Write failing tests**: `receipt_never_contains_prompt_or_reply_text` (issue with distinctive strings; `serde_json::to_string` of `receipt` contains neither, and contains the commitment of each under the returned salt); `invalid_wallet_is_rejected_before_signing`; `dev_authority_is_labelled` (state built with the default signer → `authority == Dev`); `standard_mode_records_not_requested_even_when_a_route_exists`; `strict_mode_records_route_listed_only_for_a_listed_route`; `look_alike_model_whose_free_endpoint_is_not_zero_retention_is_not_listed` (catalog row with `retention_route: "none"`, zdr requested → level is not `RetentionRoutingRequestedRouteListed`, and strict mode refuses the model elsewhere).
- [ ] **Step 2: Run** `cargo test -p app-gateway --lib receipts openrouter` — Expected: FAIL.
- [ ] **Step 3: Implement** `receipts.rs`; in `chat`, after the reply parses, build the receipt from `chat_result` facts (reuse its `reported*`, token and latency values), pass the request prompt and reply text, and return it beside `text`. Receipts are built from the catalog row already fetched for eligibility, so no extra OpenRouter request is added.
- [ ] **Step 4: Run** `cargo test --workspace` — Expected: all pass.
- [ ] **Step 5: Commit** `git add crates/app-gateway && git commit -m "feat: signed receipts for personal OpenRouter chat"`

### Task 5: Marketplace receipts

**Files:**
- Modify: `crates/app-gateway/src/marketplace.rs`, `crates/app-gateway/tests/proxy_ledger_test.rs`
- Test: `crates/app-gateway/tests/proxy_ledger_test.rs`

**Interfaces:**
- Consumes: `issue_receipt`, `ReceiptInput`, the non-streaming branch of `complete(...)`, table `canary_runs` (`fingerprint_passed`, `canary_triggered`, `created_at`, keyed by `provider_id` and `model_slug`).
- Produces: `fn marketplace_privacy(db: &Database, provider_id: &str, model_slug: &str, now: i64) -> Result<ReceiptPrivacy, GatewayError>` (level `CanaryChecked` with `canary_checked_at` when a passed, untriggered check exists within 24 hours; otherwise `Unverified`). Non-streaming marketplace responses gain a `receipt` field; streaming responses are unchanged. The request must carry an optional `wallet` like Task 4.

- [ ] **Step 1: Write failing tests** in `proxy_ledger_test.rs`: `marketplace_reply_includes_a_verifiable_receipt` (verify with `verify_receipt`); `recent_clean_canary_gives_canary_checked`; `stale_or_triggered_canary_gives_unverified` (check at 25 hours, and a triggered one); `streaming_marketplace_reply_has_no_receipt`.
- [ ] **Step 2: Run** `cargo test -p app-gateway --test proxy_ledger_test marketplace` — Expected: FAIL.
- [ ] **Step 3: Implement** `marketplace_privacy` and wire the receipt into the non-streaming branch only.
- [ ] **Step 4: Run** `cargo test --workspace` — Expected: all pass.
- [ ] **Step 5: Commit** `git add crates/app-gateway && git commit -m "feat: receipts for marketplace replies"`

### Task 6: Anchor and verify endpoints

**Files:**
- Modify: `crates/app-gateway/src/receipts.rs`, `crates/app-gateway/src/proxy.rs` (routes)
- Test: `crates/app-gateway/tests/receipts_test.rs` (new)

**Interfaces:**
- Consumes: Tasks 1 and 2 (`verify_receipt`, `anchor_memo_text`, `build_memo_wire_tx`, `fetch_memo_anchor`), the `SolanaRpcVerifier` held in `AppState`'s private `solana_verifier` field, `marketplace_slots`. Tests inject `MockSolanaVerifier` through the existing `AppState::with_mock_upstream_and_solana` constructor.
- Produces (additional): `pub(crate) fn solana_verifier(&self) -> &dyn SolanaRpcVerifier` on `AppState` in `proxy.rs`, because the field is private to that module.
- Produces:
  - `POST /v1/receipts/anchor` body `{ "receipt": SignedReceipt, "wallet": String }` → `{ "transaction_base64", "message_base58", "memo", "caip2_chain": "solana:devnet", "cluster": "devnet" }`. 400 if the receipt fails `verify_receipt`, or if `receipt.payload.wallet` is set and differs from `wallet`, or if the cluster is not devnet.
  - `POST /v1/receipts/verify` body `{ "receipt": SignedReceipt }` → `{ "checks": { "digest": bool, "signature": bool, "authority": "configured"|"dev", "anchor": { "state": "not_anchored"|"verified"|"memo_mismatch"|"signer_mismatch"|"failed_transaction"|"not_found"|"rpc_unavailable", "signer": Option<String>, "slot": Option<u64>, "unbound": bool } } }`. Request bodies larger than 16 KB are rejected with 413.

- [ ] **Step 1: Write failing tests** using `MockSolanaVerifier`: `valid_receipt_verifies_and_reports_not_anchored`; `tampered_receipt_fails_digest_and_signature`; `anchor_with_matching_memo_and_signer_is_verified`; `anchor_by_a_different_wallet_than_the_receipt_names_is_signer_mismatch` (Review Focus 1); `anchor_with_a_different_digest_is_memo_mismatch`; `receipt_without_wallet_reports_unbound`; `dev_signed_receipt_reports_dev_authority` (Review Focus 2); `rpc_failure_reports_rpc_unavailable_not_an_error` (Review Focus 4); `failed_anchor_transaction_is_reported`; `anchor_endpoint_rejects_wallet_that_differs_from_the_receipt_wallet`; `oversized_body_is_rejected`; `wrong_schema_is_a_4xx` (Review Focus 6).
- [ ] **Step 2: Run** `cargo test -p app-gateway --test receipts_test` — Expected: FAIL.
- [ ] **Step 3: Implement** both handlers; hold a `marketplace_slots` permit while calling RPC; use a 10-second timeout.
- [ ] **Step 4: Run** `cargo test --workspace` — Expected: all pass.
- [ ] **Step 5: Commit** `git add crates/app-gateway && git commit -m "feat: receipt anchor and verify endpoints"`

### Task 7: Standard and Strict privacy modes in the picker

**Files:**
- Modify: `apps/web/src/components/studio/OpenRouterConnection.tsx`

**Interfaces:**
- Consumes: Task 3 fields `retention_route` and `safety_retention` on each model from `/v1/studio/openrouter/models`.
- Produces: the retention checkbox becomes a "Strict privacy" toggle (default off, remembered in `localStorage` under the existing key); a badge on every picker option: `Zero-retention route listed`, `Zero-retention route down`, `No zero-retention route`, or `Privacy route unknown`, plus `may keep prompts for abuse prevention` when `safety_retention` is true. Standard sends no `zdr_requested`; Strict sends `zdr_requested: true` and keeps today's disabled behaviour.

- [ ] **Step 1: Implement** the toggle, copy and badges. Copy must say Standard does not request zero-retention routing and Strict does.
- [ ] **Step 2: Run** `npm run typecheck` in `apps/web` — Expected: no errors.
- [ ] **Step 3: Run** `NEXT_PUBLIC_GATEWAY_URL=http://127.0.0.1:8081 npm run build` — Expected: compiled successfully.
- [ ] **Step 4: Verify in the browser** with a Playwright script routing the models endpoint to a mock catalog: Standard shows all free models with the right badges and no `zdr_requested` in a sent chat; Strict disables models without a listed route and sends `zdr_requested: true`.
- [ ] **Step 5: Commit** `git add apps/web && git commit -m "feat: Standard and Strict privacy modes with route badges"`

### Task 8: Receipts in the Studio

**Files:**
- Create: `apps/web/src/components/studio/receiptStore.ts`, `apps/web/src/components/studio/ReceiptPanel.tsx`
- Modify: `apps/web/src/components/studio/OpenRouterConnection.tsx`, `apps/web/src/components/studio/Marketplace.tsx`, `apps/web/src/lib/solanaDevnetTopup.ts`

**Interfaces:**
- Consumes: the `receipt` objects returned by chat (Tasks 4, 5), `POST /v1/receipts/anchor` and `/verify` (Task 6), the wallet-standard signing code already in `solanaDevnetTopup.ts`.
- Produces:
  - `receiptStore.ts`: `saveReceipt(issued: IssuedReceipt): void`, `listReceipts(): IssuedReceipt[]`, `setAnchorSignature(receiptId: string, signature: string): void`, `exportReceipt(receiptId: string): string` (JSON). Stored in `localStorage`, newest first, capped at 50.
  - `solanaDevnetTopup.ts`: export `signAndSendPreparedTransaction(prep: { transaction_base64: string; message_base58: string; caip2_chain: string }): Promise<string>` by extracting the existing sign-and-send branch, and make `topUpWithDevnetUsdc` call it (behaviour unchanged).
  - `ReceiptPanel.tsx`: shows requested and reported model, privacy level with the matching plain-language limits, authority (`dev` labelled "not production-signed"), Verify, Anchor on devnet (hidden without a connected wallet), Copy receipt JSON, and an Explorer link `https://explorer.solana.com/tx/<sig>?cluster=devnet` once anchored. Verify shows each check separately.
  - Chat sends the connected wallet pubkey as `wallet` when one is connected.

- [ ] **Step 1: Implement** the store and extract `signAndSendPreparedTransaction`; keep `topUpWithDevnetUsdc` using it.
- [ ] **Step 2: Implement** `ReceiptPanel` and mount it under each reply in both chat surfaces, replacing the current "Request details" receipt text.
- [ ] **Step 3: Run** `npm run typecheck` and the production build — Expected: both succeed.
- [ ] **Step 4: Verify in the browser** with a Playwright script and mocked gateway routes: a reply shows the panel; Verify renders every check; Anchor is absent with no wallet and present with a stubbed wallet-standard provider; the anchor signature is stored and the Explorer link appears; receipts survive a reload; a `dev` receipt shows the not-production-signed label.
- [ ] **Step 5: Commit** `git add apps/web && git commit -m "feat: receipt panel with verify and devnet anchoring"`

### Task 8b: Marketplace in Chat, and the Task 8 gaps

Context: the Studio keeps the original three-item sidebar (Chat, Providers, Account) and the original chat window (`chat/ChatView.tsx`, `ChatSurface`). Task 8 left gaps (below) and the marketplace is only a form on a Providers tab.

**Files:**
- Create: `apps/web/src/components/studio/chat/MarketplaceChat.tsx`
- Modify: `apps/web/src/components/studio/Studio.tsx`, `chat/ReceiptPanel.tsx`, `receiptStore.ts`, `Marketplace.tsx`

**Interfaces:**
- Consumes: `ChatSurface` (props in `chat/ChatView.tsx`), `PersonalChat.tsx` as the pattern, `marketplaceApi` (`marketplaceApi.ts`: `models`, `sessions`, `chat/completions`), `ReceiptPanel`, `ReceiptWalletContext`. A marketplace reply is OpenAI-shaped JSON with an added top-level `signed_receipt` (`{receipt, prompt_salt_hex, reply_salt_hex}`), sent only for non-streaming requests; the request body may carry `wallet`.
- Produces:
  - Chat source switch is always visible (not only after OpenRouter is connected) with three sources: `Gateway` (default, the unchanged original chat), `OpenRouter`, `Free marketplace`. Choosing `OpenRouter` while not connected shows the existing "Connect OpenRouter" empty state whose button opens Providers → Add.
  - `MarketplaceChat`: renders in `ChatSurface`; the model picker lists marketplace listings (`id`, `model_slug`, `provider_name`, with the price basis as a badge: "Independently verified free" or "Provider-declared free"); a free session starts on first send (reuse the session storage key `sunroute_marketplace_session`); sends `{model, max_tokens: 1024, messages: [...], wallet?}`; each reply shows `ReceiptPanel` built from `signed_receipt` with details derived from the reply (requested model, latency measured in the browser, tokens from `usage` when present). Copy states a canary cannot prove zero retention.
  - `ReceiptPanel` gaps: "Anchor on devnet" is hidden when no wallet is connected and no `payload.wallet` exists; an `authority: "dev"` receipt shows the label "Development key — not production-signed"; a "Copy receipt JSON" button (clipboard; the JSON contains the receipt and salts); the Explorer link appears once anchored; an anchor made earlier is restored after a reload by reading the stored receipt with the same `receipt_id`.
  - `receiptStore.ts` per Task 8: `saveReceipt`, `listReceipts`, `setAnchorSignature(receiptId, signature)`, `exportReceipt(receiptId)`; newest first, capped at 50, no prompt, reply or salts stored.
  - `Marketplace.tsx` (Providers tab) keeps listings, evidence and "list an endpoint"; its "Try a free model" form is replaced by a button that opens Chat on the marketplace source (new optional prop `onTry`).
- Not in scope: gateway chat receipts, streaming, backend changes.

- [ ] **Step 1: Implement** the store changes and `ReceiptPanel` gaps.
- [ ] **Step 2: Implement** `MarketplaceChat` and the three-source switch in `Studio.tsx`; wire `Marketplace` `onTry`.
- [ ] **Step 3: Run** `npm run typecheck` and the production build in `apps/web` — Expected: both succeed.
- [ ] **Step 4: Verify in the browser** (Playwright, mocked `/v1/marketplace/*` and `/v1/studio/openrouter/*` routes): the switch shows three sources on a fresh profile; Gateway is the default and unchanged; a marketplace reply shows the panel; Anchor is absent without a wallet and present with a stubbed wallet-standard provider; the anchor signature is stored, the Explorer link appears, and both survive a reload; a `dev` receipt shows the label.
- [ ] **Step 5: Commit** `git add apps/web && git commit -m "feat: marketplace as a chat source; complete the receipt panel"`

### Task 9: End-to-end check and docs

**Files:**
- Modify: `README.md`, `scripts/smoke_free_marketplace.sh`

- [ ] **Step 1:** Add the receipt flow to the smoke script (marketplace reply → receipt → `/v1/receipts/verify` returns digest and signature true).
- [ ] **Step 2:** Document the receipt, privacy levels and what they do not prove, the anchor flow, the configured-versus-dev authority key (`SOLANA_AUTHORITY_SEED_HEX`), and `SOLANA_RPC_URL`.
- [ ] **Step 3: Run** `cargo test --workspace`, `bash scripts/smoke_free_marketplace.sh`, `npm run typecheck`, and the production build — Expected: all pass.
- [ ] **Step 4: Verify on devnet by hand** with a funded devnet wallet in a browser: reply → Anchor → Verify shows `verified` and the Explorer link opens the transaction. Record the signature in the PR description. This step needs a human with a wallet and devnet SOL.
- [ ] **Step 5: Commit** `git add README.md scripts && git commit -m "docs: receipts and anchoring"`
