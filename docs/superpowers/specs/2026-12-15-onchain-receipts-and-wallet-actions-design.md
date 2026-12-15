# On-chain receipts and model-operated devnet actions

Status: draft for review. Two phases, built in order, each with its own plan. Phase 1 must ship and be verified before Phase 2 starts.

## Intent

The connected Solana wallet currently does nothing for the models. The personal OpenRouter chat and the free marketplace never touch the chain, so a wallet in the UI is decoration. This design gives the chain two real jobs:

1. **Receipts (Phase 1).** Every model reply produces a signed, tamper-evident receipt that states what SunRoute asked for and what OpenRouter or the provider reported, including the privacy level. The user can anchor a receipt on devnet with their wallet, and anyone can verify it.
2. **Wallet actions (Phase 2).** In chat, a model can propose a devnet operation (check a balance, send devnet SOL or USDC). SunRoute validates it, builds the transaction itself, simulates it, shows the result, and the user's wallet signs only after the user approves.

It also answers "why can't I use the other free models with a privacy check": every model shows an honest privacy level, so users can use any free model and see exactly what is and isn't guaranteed.

## Goals

- Each reply carries a receipt whose claims are accurate, named for what they are (asked, listed, reported), and verifiable without trusting the UI.
- A user with a devnet wallet can anchor a receipt in one click and check it on Solana Explorer.
- A user can ask a model to do a devnet operation in plain language and approve it with their wallet, with every safety check enforced by SunRoute, not by the model.
- Everything works with the free models, with no paid inference and no payments.

## Non-goals

- Mainnet. Devnet only; a cluster guard blocks anything else.
- Paying for inference in USDC, the creator royalty split, and payment channels. These belong to the deferred paid-marketplace spec.
- Running inference or verifying a model on chain. A chain cannot do that.
- Storing prompts or replies anywhere, on chain or off. Personal chat remains stateless on the gateway.
- Swaps, DeFi protocols, multi-step agent loops, custom on-chain programs, and Solana Attestation Service integration. Later work.
- Proving that a provider did not retain a prompt. No receipt can.

## Anti-goals

- A receipt that reads as a guarantee. "Verified" appears only where SunRoute verified something itself.
- A model that can spend funds or pick a recipient by itself.
- A connected wallet that is required for ordinary chat. Chat works without a wallet; the wallet unlocks anchoring and actions.

## Constraints

- Reuse what exists: `app-solana` attestation signing (`AuditAttestationPayload`, canonical SHA-256 digest, `AuthoritySigner`), the hand-built wire transaction code in `tx_builder.rs`, the JSON-RPC verifier, and the browser wallet-standard signing in `apps/web/src/lib/solanaDevnetTopup.ts`.
- The gateway never holds a user's wallet key or OpenRouter key beyond a single request. Personal chat stores nothing.
- The default dev authority key (a fixed seed in `main` when no key is configured) is public knowledge. Receipts signed with it must say `"authority":"dev"` and the UI must not call them trustworthy. Production needs a configured authority key.
- Default public devnet RPC is rate limited. `SOLANA_RPC_URL` stays configurable and all RPC calls are bounded by timeouts and caps.

## Approaches considered

**Anchoring a receipt**
1. *Memo transaction signed by the user's wallet (chosen).* The digest goes in a Memo instruction. The wallet signs and pays the devnet fee, so the receipt is bound to the wallet and the wallet has a purpose. No new on-chain program. Cost: the user must have devnet SOL and click.
2. Memo transaction paid by a SunRoute authority wallet. Frictionless but gives the wallet no role and needs a funded server key.
3. Solana Attestation Service. Better long term, but needs a deployed credential and schema. Deferred.
4. Custom Anchor program. Rejected as heavy for this need.

**Model-proposed operations**
1. *Strict intent allow-list, transaction built and simulated by SunRoute (chosen).* The model outputs a small JSON intent; the server validates and builds.
2. The model writes raw instructions or a transaction. Rejected: unsafe and unverifiable.
3. Let the model call wallet APIs from the browser. Rejected: bypasses server-side validation.

## Phase 1: Receipts and privacy levels

### Receipt

Schema id `sunroute.inference_receipt.v1`. Fields: `receipt_id`, `cluster`, `issued_at`, `source` (`openrouter_personal` or `marketplace_declared`), `requested_model`, `reported_model`, `reported_provider`, `generation_id`, `prompt_tokens`, `completion_tokens`, `latency_ms`, `privacy` (see below), `wallet` (the connected wallet the client reported at request time, or `null`; recorded as a claim, not proven by the gateway), `authority` (`configured` or `dev`), and two salted commitments, `prompt_commitment` and `reply_commitment`, each `sha256(salt || text)`. The 32-byte salts are returned only to the requesting browser. No prompt, reply, key or personal data is in the receipt.

Fields that a provider doesn't report (`reported_provider`, `generation_id`, token counts) are serialized as `null` and are part of the signed digest. Receipts are issued only for non-streaming replies, which is how the Studio calls both paths today; a streaming marketplace request gets its existing request record and no receipt, and a failed or partial reply gets none. The salts are returned in the same response as the receipt and never stored.

The gateway signs the canonical SHA-256 digest of the receipt with its authority key, using the existing signing pattern with a new domain string. Personal chat returns the signed receipt in the response and stores nothing; the browser keeps it. Marketplace requests get the same receipt in addition to the existing request record.

### Privacy levels

Computed by the server from facts it observed, never chosen by the client, and recorded in the receipt as `privacy.level` plus the supporting facts:

- `retention_routing_not_requested`: the request did not set `provider.zdr`.
- `retention_routing_requested_route_listed`: `provider.zdr` was set and, at request time, OpenRouter's zero-retention endpoint list included a zero-priced endpoint for this exact model that was reported healthy. The receipt also records whether that endpoint is flagged for safety retention.
- `canary_checked` (marketplace providers only): a clean SunRoute canary and fingerprint check exists for this provider and model within the last 24 hours. Evidence, not proof.

`privacy.level` is one value with a `facts` object beside it. OpenRouter-sourced replies use only the two `retention_routing_*` levels. Marketplace replies use `canary_checked` or, when no clean check is recent, `unverified`. The canary source already exists: `canary_runs` stores `fingerprint_passed`, `canary_triggered` and `created_at` per provider and model; "clean and recent" means passed, not triggered, within 24 hours.

The receipt text states what each level does not guarantee. A model's level is also shown in the model picker, so users can pick any free model and see what it offers. The current "disable models when retention routing is on" behaviour becomes a Strict mode toggle. Strict sends `provider.zdr` and permits only models with a listed zero-retention route, as today. Standard is the default for new users, shows every free model with a badge saying whether it has a zero-retention route, and does not send `provider.zdr`, so its receipts record `retention_routing_not_requested`. The badge is therefore predictive in the picker and the receipt records what actually happened. (Decision pending: see the review notes below.)

### Anchoring

An "Anchor on devnet" action on a receipt asks the gateway for an unsigned Memo transaction (payer = the connected wallet) containing `sunroute:r1:<digest hex>`. The wallet signs and sends it; the receipt then stores the transaction signature. When the receipt names a `wallet`, verification requires the anchor transaction's fee-paying signer to equal it, otherwise the anchor check fails; a receipt with `wallet: null` can be anchored by any signer, which verification shows as "unbound". Anchoring is optional per receipt. With no wallet the receipt still works and verifies off chain.

### Verification

`POST /v1/receipts/verify` (stateless) takes a receipt, recomputes the digest, verifies the authority signature, and, if a transaction signature is present, fetches the transaction from RPC and checks that the memo equals the digest, the transaction succeeded, and reports the signer and slot. It returns each check separately (digest, signature, authority type, anchor), never a single "verified" flag. The Studio shows these results and a Solana Explorer link for the anchor.

### Phase 1 acceptance

1. A personal-chat reply and a marketplace reply each return a receipt that verifies, and tampering with any field fails verification.
2. A receipt records the correct privacy level in each of the three cases, with a test for each, including a model whose paid sibling endpoint is zero-retention but whose free endpoint is not.
3. A receipt signed with the dev authority key is labelled `dev` in the receipt and the UI.
4. Anchoring with a devnet wallet produces a transaction whose memo equals the digest, and verification reports the anchor; a receipt anchored with a different digest fails.
5. No prompt, reply, OpenRouter key, or wallet secret appears in a receipt, a log line, or an RPC request.
6. Chat works with no wallet connected and with RPC unreachable (anchoring reports a clear error; the reply is unaffected).

## Phase 2: Model-operated devnet actions

### Flow

A "Wallet tools" toggle in chat (visible only with a connected wallet on devnet). The system prompt tells the model to answer normally, or emit exactly one JSON intent. The gateway extracts and strictly parses the intent, validates it, and for a signed action builds a transaction, simulates it on devnet, and returns a preview. The model never sees RPC results, so a malicious memo or token name cannot steer it. The user approves in the UI, the wallet signs and sends via wallet-standard, and the UI shows the confirmation and explorer link. An action can then be anchored in a receipt that references its transaction signature.

### Allow-list (v1)

Read only, executed by the gateway and rendered by SunRoute: `get_balance`, `get_token_balances`, `get_recent_transactions` (at most 5). Signed after approval: `transfer_sol`, `transfer_spl` (devnet USDC mint only), `create_token_account`. Also `request_airdrop` (requires a connected wallet like the rest of Wallet tools): no signature needed, the gateway calls the devnet faucet. Limits: 1 request per wallet per hour and 5 per source address per day, kept as counters (wallet or address hash and timestamp, no message content) in the existing SQLite store, so this needs a small migration and does not make chat stateful.

### Safety invariants (enforced server-side)

1. Devnet only; the cluster guard rejects any other configuration.
2. The connected wallet, sent by the client with each request, is the implicit subject: the balance owner, fee payer, source and token-account owner. Every other address in an intent must appear verbatim in the user's own message, so the model cannot substitute a recipient. The mint for token actions is always the devnet USDC constant. The gateway can't prove the browser controls the wallet; it doesn't need to, because signing happens in the wallet and the preview shows the address.
3. Amount caps: 1 SOL per action and 100 devnet USDC per action, configurable only downward by env.
4. Nothing is signed without an explicit user approval click; the preview shows the full recipient address, the exact amount, the fee payer (the user), the simulated balance changes and logs, and a plain-language summary generated from the validated intent, never from model text.
5. The transaction is built by SunRoute from the validated intent; model output never reaches the transaction bytes. A simulation error blocks approval.
6. The blockhash expires. The gateway keeps no pending-action state: with the preview it returns an action token, an HMAC-SHA256 (key derived from the authority key with a domain-separation string) over the validated intent, the wallet and a 5-minute expiry. An approval after blockhash expiry sends the token back, the gateway verifies it, rebuilds, re-simulates and returns a fresh preview. The token proves the intent already passed invariant 2, so the original message is not needed again.
   Transfers to a recipient without a token account create it in the same transaction (idempotent create, paid by the user); the preview shows the extra rent.
7. Single step only: no loops, no feeding action results back to the model.

### Phase 2 acceptance

1. "What's my devnet balance?" returns the wallet's balance rendered by SunRoute.
2. "Send 0.01 SOL to <address>" produces a preview with a successful simulation, and the wallet signs only after approval; the transfer lands on devnet and the UI links it.
3. An intent whose recipient is not in the user's message, an amount over the cap, a non-devnet cluster, a non-allow-listed action, or malformed JSON never reaches the wallet; each has a test.
4. A model reply with prose around the JSON, two JSON objects, or a nested action is handled deterministically (documented, tested), and a failed simulation never offers approval.
5. Works with at least two free models; models that cannot follow the format fail safe with a plain reply.

## Review notes

A fresh reviewer read this document cold. Its questions were settled as above, and these are my calls rather than the product owner's: the receipt includes a nullable `wallet` and anchors bind to it; receipts are non-streaming only; privacy level is one value plus facts; airdrop limits and where they live; the implicit connected wallet and fixed mint; the stateless HMAC action token; same-transaction token-account creation; Standard as the default mode. The one open product decision is whether Standard should send `provider.zdr` for models that have a listed zero-retention route. That would give those models a real privacy check by default but would route them to a single shared endpoint and bring the rate limits back.

## What's left to the builder

Memo instruction encoding, System and SPL instruction builders in `tx_builder.rs` (extending the existing hand-built style or adopting a maintained crate if simpler), the exact system-prompt wording, the intent JSON field names, canonical receipt serialization details, local storage format for receipts in the browser, and the Explorer link format.
