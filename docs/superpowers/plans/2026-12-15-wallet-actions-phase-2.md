# Wallet Actions (Phase 2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In the personal OpenRouter chat, a model can propose one devnet wallet action (read a balance, send SOL or devnet USDC, create a USDC token account, request an airdrop); SunRoute validates it, builds and simulates the transaction itself, shows a preview, and the user's wallet signs only after the user approves.

**Architecture:** A pure intent module extracts and validates exactly one JSON intent from the model's reply against the user's own message. A transaction builder module turns a validated intent into unsigned wire transactions. New read/simulate/airdrop methods on the existing `SolanaRpcVerifier` trait serve previews. The chat handler (`openrouter.rs`) returns a `wallet_action` object next to the reply; a stateless HMAC action token lets a stale preview be rebuilt. The Studio renders a `WalletActionCard` and signs through the existing wallet-standard code.

**Tech Stack:** Rust (axum, rusqlite, sha2/hmac-style construction already in the workspace), hand-built Solana wire transactions in `app-solana/src/tx_builder.rs`, Next.js/TypeScript/shadcn.

**Spec:** `docs/superpowers/specs/2026-12-15-onchain-receipts-and-wallet-actions-design.md` (Phase 2 section). Phase 1 shipped and was verified on real devnet (a receipt anchored with all checks passing).

## Global Constraints

- Devnet only: wallet tools are refused unless `state.brand().solana_cluster.as_str() == "devnet"`; the mint for token actions is always `DEVNET_USDC_MINT` (`4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU`).
- Allow-list (exact action names): read only `get_balance`, `get_token_balances`, `get_recent_transactions` (limit 1..=5); signed `transfer_sol`, `transfer_spl`, `create_token_account`; unsigned `request_airdrop`. Anything else is rejected.
- Intent JSON field names (exact): `{"action": "...", "to": "<base58>", "amount": "<decimal string>", "limit": <1..=5>}`; amounts are decimal **strings** (never floats), SOL max 9 decimal places, USDC max 6, no sign, no exponent, no separators, greater than zero.
- Caps per action: 1 SOL and 100 devnet USDC; env `WALLET_ACTION_MAX_SOL` and `WALLET_ACTION_MAX_USDC` may only lower them (a higher or unparsable value is ignored). Airdrop amount is capped by the same 1 SOL.
- The connected wallet (sent by the client with each request) is the implicit subject: balance owner, fee payer, source, token-account owner. Every other address in an intent must appear verbatim, as a whole token, in the user's own message. The recipient may not equal the connected wallet.
- Nothing is signed without an explicit user approval click. Model output never reaches transaction bytes. A failed simulation or an unreachable RPC never offers approval.
- The gateway keeps no pending-action state. Action token: HMAC-SHA256 over the canonical validated intent, the wallet and an expiry 5 minutes ahead; the key is derived from the authority key by signing the domain string `sunroute:wallet-action-key:v1` (ed25519 signing is deterministic) and hashing the signature with SHA-256.
- Single step only: no loops, nothing from RPC or the chain is ever fed back to the model. Read results are rendered by SunRoute only, and chain-controlled text (token names, memos) is never shown.
- Airdrop limits: 1 request per wallet per hour and 5 per source IP per day, kept as counters of `sha256(domain || subject)` plus a timestamp in SQLite. No message content is stored.
- No prompt, reply, key or salt is stored. Wallet tools are opt-in per message via a request field, not a global setting.
- Work only on port 3000 (web) and 8080 (gateway); never open another port, never start a dev server or scratch gateway, never run `npm run build` while the user's server runs, never pkill. Rust tests use in-process routers and mock RPC only; the web is verified with `npx tsc --noEmit` and, at the end, by the controller in the real browser on :3000.
- Run `rustfmt --edition 2021` only on files you changed.

## Review Focus

- Recipient substitution: the model returns an address that is not in the user's message, or a near-match of one in it (same prefix, whitespace or Unicode look-alike) → rejected, never reaches the wallet.
- Hostile amounts: `1e9`, `0.0000000001` (too many places), `-1`, `+1`, `1,5`, `1_000`, ` 1 `, `0`, `00.5`, a 40-digit number, a JSON number instead of a string → rejected; accepted values convert to exact base units.
- Format games: prose around one JSON object, a fenced ```json block, two objects, an `actions` array, a nested `then`, a JSON object inside a string → deterministic documented outcome (see Task 1), never a surprise action.
- Token abuse: tampered body, wrong wallet, expired token, a token minted when caps were higher than the current caps → refresh refuses; replay inside 5 minutes only re-prepares the same validated intent.
- Failure paths: simulation error (insufficient SOL/USDC), RPC down or rate-limited, faucet refusal, recipient without a USDC account (extra rent shown), sending to yourself, airdrop limit hit → each yields a plain explanation and no approve button.

---

### Task 1: Intent extraction and validation (pure, `app-gateway`)

**Files:**
- Create: `crates/app-gateway/src/wallet_actions/mod.rs`, `crates/app-gateway/src/wallet_actions/intent.rs`
- Modify: `crates/app-gateway/src/lib.rs` (`mod wallet_actions;`)
- Test: unit tests inside `intent.rs`

**Interfaces:**
- Produces:
  - `pub enum Intent { GetBalance, GetTokenBalances, GetRecentTransactions { limit: u8 }, TransferSol { to: String, lamports: u64 }, TransferSpl { to: String, micros: u64 }, CreateTokenAccount, RequestAirdrop { lamports: u64 } }`
  - `pub struct Caps { pub max_lamports: u64, pub max_usdc_micros: u64 }` with `Caps::from_env() -> Caps` (defaults 1_000_000_000 and 100_000_000; env values only lower)
  - `pub enum Extracted { Plain, Intent(String /* the raw JSON object text */), Rejected(RejectReason) }` and `pub fn extract_intent(model_text: &str) -> Extracted`
  - `pub fn validate_intent(raw_json: &str, user_message: &str, wallet: &str, caps: &Caps) -> Result<Intent, RejectReason>`
  - `pub enum RejectReason` (derive `Debug, PartialEq, Eq`) with a `pub fn message(&self) -> &'static str` giving a plain-language reason; variants include `NotAllowListed`, `Malformed`, `AddressNotInUserMessage`, `BadAmount`, `OverCap`, `SelfTransfer`, `AmbiguousMultipleIntents`, `NestedAction`.
  - `pub fn parse_amount(text: &str, decimals: u32) -> Option<u64>` (exact base units; `None` for anything outside the grammar `[0-9]+(\.[0-9]+)?`, more places than `decimals`, zero, or overflow).
- Documented extraction rules (exact): scan the reply for top-level `{...}` objects (brace matching that respects JSON strings; fenced blocks are just text around objects). Zero objects → `Plain`. Exactly one object whose parsed JSON has an `"action"` string → `Intent(raw)`; prose around it is ignored for the decision. Two or more objects with an `"action"` key → `Rejected(AmbiguousMultipleIntents)`. A single object that is not an intent (no `"action"`) → `Plain`. An intent object containing any key other than `action`, `to`, `amount`, `limit`, or a value that is an object or array → `Rejected(NestedAction)`/`Malformed`.

- [ ] **Step 1: Write failing tests** by name: `parse_amount_accepts_exact_decimals`, `parse_amount_rejects_hostile_forms` (every hostile form from Review Focus), `extract_plain_reply`, `extract_single_intent_with_prose_and_fences`, `extract_two_intents_is_rejected`, `extract_ignores_json_inside_strings`, `extract_nested_or_array_is_rejected`, `validate_rejects_recipient_not_in_message`, `validate_rejects_lookalike_recipient` (prefix/whitespace/Unicode homoglyph of a real address), `validate_accepts_recipient_as_whole_token`, `validate_enforces_caps_and_env_lowering`, `validate_rejects_self_transfer`, `validate_rejects_unknown_action_and_bad_limit`, `validate_converts_to_exact_base_units` (`"0.01"` SOL → 10_000_000; `"1.5"` USDC → 1_500_000).
- [ ] **Step 2: Run** `cargo test -p app-gateway --lib wallet_actions` — Expected: FAIL (module missing).
- [ ] **Step 3: Implement** the signatures above. Validate the recipient as a 32-byte base58 pubkey with `app_solana::decode_pubkey_32`; "whole token" means delimited by start/end or a non-base58 character in the user's message.
- [ ] **Step 4: Run** the same command — Expected: all pass.
- [ ] **Step 5: Commit** `git add crates/app-gateway && git commit -m "feat: wallet action intent extraction and validation"`

### Task 2: Transaction builders (`app-solana`)

**Files:**
- Modify: `crates/app-solana/src/tx_builder.rs`, `crates/app-solana/src/lib.rs` (exports)
- Test: `crates/app-solana/tests/wallet_tx_test.rs`

**Interfaces:**
- Consumes: the private `compile_legacy_transaction`, `InstructionSpec`, `AccountMetaSpec`, `decode_pubkey_32`, `derive_associated_token_address`, `SPL_TOKEN_PROGRAM_ID`, `ASSOCIATED_TOKEN_PROGRAM_ID`, `SYSTEM_PROGRAM_ID`.
- Produces (all return `Result<PreparedWalletTx, SolanaError>`):
  - `pub struct PreparedWalletTx { pub transaction_base64: String, pub message_base58: String, pub payer_wallet: String, pub recent_blockhash: String }`
  - `pub fn build_sol_transfer_wire_tx(payer: &str, to: &str, lamports: u64, recent_blockhash: &str)` — System program `Transfer` (instruction index `2` as u32 LE, then `lamports` u64 LE; accounts payer signer+writable, `to` writable).
  - `pub fn build_usdc_transfer_wire_tx(payer: &str, recipient_wallet: &str, mint: &str, micros: u64, recent_blockhash: &str)` — `CreateIdempotent` (data `[1]`) for the recipient's ATA paid by the payer, then `TransferChecked` (data `[12] + micros LE + [6]`) from the payer's ATA to the recipient's ATA.
  - `pub fn build_create_token_account_wire_tx(owner: &str, mint: &str, recent_blockhash: &str)` — a single idempotent ATA creation for the owner, payer = owner.
  - `pub const TOKEN_ACCOUNT_RENT_LAMPORTS: u64 = 2_039_280;`
- Tests decode the produced wire transaction back (compact-u16 header, account keys, instruction program indexes and data) and assert: program ids, account order and flags, data bytes exactly as above, signature placeholder is 64 zero bytes, payer is account 0, zero amount and invalid pubkeys are errors.

- [ ] **Step 1: Write failing tests** `sol_transfer_encodes_system_transfer`, `usdc_transfer_creates_recipient_ata_then_transfers_checked`, `create_token_account_is_single_idempotent_instruction`, `zero_amounts_and_bad_addresses_error`.
- [ ] **Step 2: Run** `cargo test -p app-solana --test wallet_tx_test` — Expected: FAIL.
- [ ] **Step 3: Implement** the three builders by reusing the existing instruction-spec style; keep helper functions private.
- [ ] **Step 4: Run** the test file, then `cargo test --workspace` — Expected: pass.
- [ ] **Step 5: Commit** `git add crates/app-solana && git commit -m "feat: SOL and USDC transfer transaction builders"`

### Task 3: RPC reads, simulation and airdrop (`app-solana`)

**Files:**
- Modify: `crates/app-solana/src/rpc.rs` (trait methods with default impls, `JsonRpcSolanaVerifier` impls, `MockSolanaVerifier` setters), `crates/app-solana/src/lib.rs`
- Test: `crates/app-solana/tests/wallet_rpc_test.rs` (JSON parsing against fixed RPC-shaped JSON; mock behaviour)

**Interfaces:**
- Produces on `SolanaRpcVerifier` (each returns `Pin<Box<dyn Future<Output = Result<T, SolanaError>> + Send + 'a>>`, defaults return `Err(SolanaError::RpcError("not supported".into()))`):
  - `get_balance_lamports(&self, address: &str) -> u64`
  - `get_token_balances(&self, owner: &str) -> Vec<TokenBalance>` where `pub struct TokenBalance { pub mint: String, pub raw_amount: u64, pub decimals: u8 }` (only fields SunRoute needs; uses `getTokenAccountsByOwner` jsonParsed for the SPL Token program; at most 20 entries)
  - `get_recent_signatures(&self, address: &str, limit: u8) -> Vec<SignatureInfo>` where `pub struct SignatureInfo { pub signature: String, pub slot: u64, pub block_time: Option<i64>, pub failed: bool }` (limit clamped to 5)
  - `account_exists(&self, address: &str) -> bool`
  - `simulate_transaction(&self, transaction_base64: &str, watch: &[String]) -> SimulationOutcome` where `pub struct SimulationOutcome { pub ok: bool, pub error: Option<String>, pub logs: Vec<String> /* at most 20, each at most 200 chars */, pub post_accounts: Vec<Option<AccountSnapshot>> }` and `pub struct AccountSnapshot { pub lamports: u64, pub token_raw_amount: Option<u64> }`; call `simulateTransaction` with `sigVerify: false`, `replaceRecentBlockhash: true`, `encoding: "base64"`, `accounts: {encoding: "jsonParsed", addresses: watch}`
  - `request_airdrop(&self, address: &str, lamports: u64) -> String` (signature)
- `MockSolanaVerifier` gains setters used by Task 4 tests: `set_balance(address, lamports)`, `set_token_balances(owner, Vec<TokenBalance>)`, `set_recent_signatures(address, Vec<SignatureInfo>)`, `set_account_exists(address, bool)`, `set_simulation(Result<SimulationOutcome, String>)`, `set_airdrop(Result<String, String>)`.
- Error text from RPC is truncated to 200 characters and never includes request bodies.

- [ ] **Step 1: Write failing tests**: parse a realistic `getBalance`, `getTokenAccountsByOwner`, `getSignaturesForAddress`, `simulateTransaction` (success and `err` set) response body into the structs (extract the parsing into pure functions `parse_*` and test those); cap logs at 20/200; mock setters round-trip; defaults return the "not supported" error.
- [ ] **Step 2: Run** `cargo test -p app-solana --test wallet_rpc_test` — Expected: FAIL.
- [ ] **Step 3: Implement** the pure parsers, the `JsonRpcSolanaVerifier` calls via the existing `rpc_call`, and the mock.
- [ ] **Step 4: Run** the test file, then `cargo test --workspace` — Expected: pass.
- [ ] **Step 5: Commit** `git add crates/app-solana && git commit -m "feat: devnet reads, simulation and airdrop RPC"`

### Task 4: Action preparation, tokens and limits (`app-gateway`)

**Files:**
- Create: `crates/app-gateway/src/wallet_actions/prepare.rs`, `crates/app-gateway/src/wallet_actions/token.rs`, `crates/app-gateway/src/wallet_actions/limits.rs`
- Modify: `crates/app-gateway/src/wallet_actions/mod.rs`, `crates/app-db/src/lib.rs` (migration: `CREATE TABLE IF NOT EXISTS airdrop_requests (subject TEXT NOT NULL, kind TEXT NOT NULL CHECK (kind IN ('wallet','ip')), requested_at INTEGER NOT NULL)` plus an index on `(kind, subject, requested_at)`), `crates/app-gateway/src/proxy.rs` (route + accessors only)
- Test: `crates/app-gateway/tests/wallet_actions_test.rs`

**Interfaces:**
- Consumes: Task 1 (`Intent`, `Caps`, `validate_intent`), Task 2 builders, Task 3 trait methods and mock setters, `AppState::{authority_signer, solana_verifier, brand, db_mutex}`.
- Produces:
  - `limits.rs`: `pub fn check_and_record_airdrop(db: &Database, wallet: &str, ip: Option<&str>, now: i64) -> Result<(), RejectReasonLimit>` — 1 per wallet per rolling 3600 s, 5 per IP per rolling 86400 s; subjects stored as `hex(sha256("sunroute:airdrop:v1|" + kind + "|" + subject))`; records only after the check passes; old rows beyond 2 days are deleted on write.
  - `token.rs`: `pub fn mint_token(signer: &dyn AuthoritySigner, intent: &Intent, wallet: &str, expires_at: i64) -> String` and `pub fn open_token(signer: &dyn AuthoritySigner, token: &str, wallet: &str, now: i64) -> Result<Intent, TokenError>` (`TokenError`: `Malformed`, `BadMac`, `Expired`, `WalletMismatch`); constant-time MAC compare; canonical intent serialization is `serde_json` of a fixed struct.
  - `prepare.rs`: `pub enum WalletAction { Read { title: String, rows: Vec<(String, String)> }, Proposal(Proposal), Blocked { reason: String }, Rejected { reason: String } }` and `pub struct Proposal { pub token: String, pub expires_at: i64, pub summary: String, pub kind: String, pub to: Option<String>, pub amount_display: String, pub fee_payer: String, pub extra_rent_lamports: u64, pub payer_lamports_change: Option<i64>, pub simulation_logs: Vec<String>, pub transaction_base64: String, pub message_base58: String, pub caip2_chain: String /* "solana:devnet" */ }` (serde `Serialize`).
  - `pub async fn run_intent(state: &AppState, intent: Intent, wallet: &str, ip: Option<&str>, now: i64) -> WalletAction`: reads execute through the RPC trait; signed actions fetch a blockhash, build, compute `extra_rent_lamports` (`TOKEN_ACCOUNT_RENT_LAMPORTS` when the recipient's USDC account is missing for `TransferSpl`, or for `CreateTokenAccount` when the owner's is missing; if it already exists, `CreateTokenAccount` returns `Blocked { reason: "You already have a USDC token account" }`), simulate with `watch = [payer, recipient or payer ATA]`, and return `Proposal` only when `simulation.ok`; otherwise `Blocked` with the simulation error shortened to 200 chars. `RequestAirdrop` applies `limits`, then calls the faucet and returns `Read`-style rows with the signature. The summary string is built from the validated intent only (e.g. `Send 0.01 SOL to <full address>`).
  - `pub async fn refresh(state: &AppState, token: &str, wallet: &str, now: i64) -> Result<WalletAction, GatewayError>` and the route `POST /v1/wallet-actions/refresh` body `{token, wallet}` (16 KiB body limit): opens the token, re-validates amounts against the **current** caps (a token whose amount now exceeds the lowered cap returns `Rejected`), re-runs `run_intent`, mints a fresh token.
- Rate limiting: wallet-action RPC work uses its own `tokio::sync::Semaphore` (4 permits, `AppState::wallet_action_slots`), never `marketplace_slots` or `receipt_slots`; every RPC call is under a 10 s timeout.

- [ ] **Step 1: Write failing tests** (mock RPC, in-process router, in-memory DB): `get_balance_is_rendered_by_sunroute`; `transfer_sol_proposal_has_full_address_exact_amount_and_user_as_fee_payer`; `failed_simulation_blocks_approval` (mock returns an error → `Blocked`, no transaction in the response); `rpc_down_blocks_approval`; `transfer_spl_to_missing_account_shows_extra_rent`; `create_token_account_when_it_exists_is_blocked`; `airdrop_limits_per_wallet_and_per_ip` (second request within the hour refused, sixth from one IP refused, counters hold only hashes — assert the table has no address text); `token_roundtrip`, `token_tamper_wrong_wallet_expired_are_refused`; `refresh_rejects_token_above_lowered_cap`; `non_devnet_cluster_is_refused`; `read_results_never_include_chain_text` (a token balance entry only renders mint, symbol-free base units and decimals).
- [ ] **Step 2: Run** `cargo test -p app-gateway --test wallet_actions_test` — Expected: FAIL.
- [ ] **Step 3: Implement** the modules and the route; derive the HMAC key as specified in Global Constraints.
- [ ] **Step 4: Run** the test file, then `cargo test --workspace` — Expected: pass.
- [ ] **Step 5: Commit** `git add crates && git commit -m "feat: wallet action preparation, tokens and airdrop limits"`

### Task 5: Chat integration (`app-gateway`)

**Files:**
- Modify: `crates/app-gateway/src/openrouter.rs` (request struct, system message, response), `crates/app-gateway/src/proxy.rs` (client IP helper reuse only)
- Test: extend `crates/app-gateway/tests/wallet_actions_test.rs` or `crates/app-gateway/tests/receipts_test.rs` (reuse their router helpers)

**Interfaces:**
- Consumes: Task 1 `extract_intent` / `validate_intent`, Task 4 `run_intent`.
- Produces: the chat request body gains optional `wallet_tools: bool` (default false). When true, a valid devnet `wallet` is required (else 400) and the cluster guard applies. The handler prepends one system message (wording below is fixed copy; the builder may adjust punctuation only) and, after the reply, runs `extract_intent` on the model text and `validate_intent` against **this request's `prompt`** and `wallet`; the response gains `"wallet_action"` (the `WalletAction` JSON, omitted when the reply is `Plain`). The reply text is returned unchanged; the signed receipt is issued as today (a receipt never contains the intent or the preview). Models that ignore the format simply produce `Plain`.
- System message (fixed): `You can answer normally. If the user asks for a Solana devnet wallet action, reply with exactly one JSON object and nothing else, using one of these actions: get_balance, get_token_balances, get_recent_transactions (optional "limit" 1-5), transfer_sol and transfer_spl (fields "to" and "amount" as a decimal string), create_token_account, request_airdrop (field "amount" as a decimal string). Only use addresses the user wrote in their message. Never invent addresses or amounts. Example: {"action":"transfer_sol","to":"<address from the user>","amount":"0.01"}. For anything else, answer normally.`
- Without `wallet_tools`, behaviour and responses are byte-for-byte unchanged (a test pins this).

- [ ] **Step 1: Write failing tests** (mock OpenRouter reply via the existing handler test seams — extract the "reply → wallet_action" step into a pure `async fn wallet_action_for_reply(state, reply_text, prompt, wallet, ip, now) -> Option<WalletAction>` and test it; plus a request-level test that `wallet_tools:true` without a wallet is 400): `plain_reply_has_no_wallet_action`; `valid_balance_intent_returns_read`; `recipient_not_in_prompt_is_rejected_not_proposed`; `two_intents_is_rejected`; `prose_around_one_intent_proposes`; `model_text_never_reaches_transaction` (the proposal's summary equals the validated-intent summary even when the model prose says something else); `wallet_tools_off_leaves_response_unchanged`; `wallet_tools_without_wallet_is_400`.
- [ ] **Step 2: Run** the new tests — Expected: FAIL.
- [ ] **Step 3: Implement** the request field, system message injection, `wallet_action_for_reply`, and the response field.
- [ ] **Step 4: Run** `cargo test --workspace` — Expected: pass.
- [ ] **Step 5: Commit** `git add crates && git commit -m "feat: wallet tools in the personal chat"`

### Task 6: Studio wallet tools and action card (`apps/web`)

**Files:**
- Create: `apps/web/src/components/studio/chat/WalletActionCard.tsx`
- Modify: `apps/web/src/components/studio/chat/PersonalChat.tsx`, `apps/web/src/components/studio/openRouterApi.ts` (types), `apps/web/src/components/studio/useStudio.ts` only if the connected wallet/cluster accessors need exposing, `apps/web/src/components/studio/Studio.tsx` (pass wallet and cluster)

**Interfaces:**
- Consumes: Task 5 response `wallet_action` and request fields `wallet_tools`, `wallet`; Task 4 `POST /v1/wallet-actions/refresh {token, wallet}`; `signAndSendPrepared(prepared, wallet)` from `lib/solanaDevnetTopup.ts`; `ChatItem` (add optional `walletAction`).
- Produces:
  - A **Wallet tools** switch in `PersonalChat`'s toolbar, visible only when a wallet is connected and `cluster === "devnet"`, off by default, with one line of copy: "Lets the model propose devnet actions. Nothing is sent without your approval."; when on, each send carries `wallet_tools: true` and `wallet`.
  - `WalletActionCard({ action, wallet, onResult })` rendering by `action.kind`: `read` → a labelled rows table; `rejected`/`blocked` → a plain alert with the reason and no buttons; `proposal` → the full recipient address, exact amount, "Fee payer: you (<short wallet>)", extra rent line when non-zero, simulated fee-payer SOL change, collapsible simulation logs, the summary, a countdown to `expires_at`, and **Approve and sign** / **Cancel** buttons. Approve calls `signAndSendPrepared({transaction_base64, message_base58, caip2_chain}, wallet)`; on a "blockhash not found/expired" style error or an expired countdown it calls the refresh endpoint once with the token and shows the new preview before asking again; on success it shows the signature with an Explorer link (`https://explorer.solana.com/tx/<sig>?cluster=devnet`) and disables the buttons.
  - Wording rules: never present model text as fact about the action; the card title is "Proposed by the model" for proposals; reads say "Read from devnet by SunRoute".
- Not in scope: marketplace chat, gateway chat, receipts changes (Task 7).

- [ ] **Step 1: Implement** the switch, request fields, types, `WalletActionCard`, and rendering under the assistant message.
- [ ] **Step 2: Run** `cd apps/web && npx tsc --noEmit` — Expected: no errors.
- [ ] **Step 3: Verify without a server of your own**: the controller verifies in the real browser on :3000 after deploy (the implementer must not start any server). Provide in the report the exact Playwright-free manual checklist: toggle hidden without wallet/devnet, balance prompt, send prompt with an address, cancel, expired token refresh path.
- [ ] **Step 4: Commit** `git add apps/web && git commit -m "feat: wallet tools switch and action card in Studio chat"`

### Task 7: Receipt links the action, docs and end-to-end check

**Files:**
- Modify: `crates/app-solana/src/receipt.rs` (`SignedReceipt` gains `#[serde(default)] pub action_signature: Option<String>`, not covered by the signature, like `anchor_signature`), `apps/web/src/components/studio/receiptStore.ts` and `chat/ReceiptPanel.tsx` (store and show the action signature and Explorer link; `exportReceipt` includes it), `README.md`, `scripts/smoke_free_marketplace.sh`
- Test: a receipt-schema test in `crates/app-solana/src/receipt.rs` tests: a receipt with and without `action_signature` verifies identically (digest unchanged)

**Interfaces:**
- Consumes: Task 6 (the card calls an `onResult({ signature })` callback; `PersonalChat` stores it on the reply's receipt via `receiptStore.setActionSignature(receiptId, signature)`).
- Produces: README section "Wallet tools (devnet)": the allow-list, caps and `WALLET_ACTION_MAX_SOL` / `WALLET_ACTION_MAX_USDC` (lower only), airdrop limits, that SunRoute builds and simulates every transaction and the model never touches transaction bytes, that the user's wallet pays the network fee and any token-account rent, devnet only, and what the preview can and cannot prove. The smoke script gains an offline check that `POST /v1/wallet-actions/refresh` rejects a malformed token with 400 (no RPC).

- [ ] **Step 1: Write the failing receipt test** `action_signature_does_not_change_the_digest_or_verification`, run it, implement the field and the panel/store changes.
- [ ] **Step 2: Run** `cargo test --workspace`, `cd apps/web && npx tsc --noEmit`, and `bash scripts/smoke_free_marketplace.sh` against the already-running gateway only if the script supports it without opening a port (otherwise skip and say so in the report) — Expected: all pass.
- [ ] **Step 3: Manual devnet check (needs a human with a funded wallet, controller coordinates):** with a free model and Wallet tools on: "What's my devnet balance?"; "Request an airdrop of 0.5 SOL" (second request within the hour is refused); "Send 0.01 SOL to <your second wallet address>" → preview → approve → Explorer shows the transfer; a recipient not in the message is refused; ask a model that ignores the format and confirm a plain reply. Record signatures in the PR description.
- [ ] **Step 4: Commit** `git add README.md scripts crates apps/web && git commit -m "docs: wallet tools; receipts reference action signatures"`
