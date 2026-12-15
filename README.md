# SunRoute (`$SUNR`)

Open, verifiable AI inference marketplace, zero-retention canary auditor, and `x402` settlement router built in Rust on Solana.

## Overview

SunRoute provides a unified OpenAI-compatible streaming API, interactive **Shadow API Truth Board**, and single-binary **Model Context Protocol (MCP)** server across independent AI inference providers while continuously auditing provider honesty:

- **Zero-Retention Canary Traps:** Embeds single-use honeypot URLs inside synthetic zero-retention prompts. Any provider or downstream logging pipeline that fetches or scrapes prompt URLs is immediately slashed to `0` trust, banned from routing, and recorded on a signed breach receipt.
- **Deterministic Model Fingerprinting:** Probes endpoints at `temperature = 0, seed = 42` alongside optional hardware TEE attestation inspection to detect silent model downgrades or quantized weight swaps.
- **Solana Settlement (`$SUNR` + `USDC` via `x402`, Payment Channels & `SPL Token-2022`):** Supports machine-to-machine `HTTP 402` (`x-payment-required`) challenges, sub-millisecond Ed25519 Solana Payment Channel cumulative "bar tab" vouchers, replay-protected `USDC` (`1 USDC = $1.00` compute) activation with protocol fee buyback-and-burn of `$SUNR`, and **Solana Actions & Blinks** (`/api/actions/topup`).

See [`docs/specs/2026-12-03-verifiable-inference-marketplace-design.md`](docs/specs/2026-12-03-verifiable-inference-marketplace-design.md) for the complete architecture and security invariants.

## Workspace Layout

```text
crates/
  app-config/     # Single-source brand, Solana cluster, fee bps, and micro-USD configuration
  app-db/         # Embedded SQLite (WAL + FK enforced) 7-table schema and replay-safe signature store
  app-providers/  # SSRF-safe external provider onboarding, seed catalogs, and trust-weighted router
  app-solana/     # SPL Token-2022 CREDIT burn verifier, x402 USDC settlement, Ed25519 channels & attestations
  app-gateway/    # Atomic micro-USD hold/settle ledger, 20s TTL cache, Axum SSE router, OG cards & Blinks
  app-mcp/        # Stdio JSON-RPC 2.0 MCP server for Claude Code, Cursor, Codex, and OpenClaw
apps/
  web/            # Next.js 15 + TypeScript + Solana Wallet Standard Truth Board & OpenGraph receipt routes
scripts/
  smoke_demo.sh   # End-to-end $0 local verification harness
docs/
  specs/          # Architecture and security design specifications
```

## Quickstart (1-Command Local Visual Dashboard + API)

Requires Rust `1.85+` (`edition = "2021"`).

```bash
# 1. Run all 19 workspace unit & integration tests + live MCP stdio smoke check
bash scripts/smoke_demo.sh

# 2. Start the gateway + built-in interactive Shadow API Truth Board on 127.0.0.1:8080
cargo run -p app-gateway
```

Then open `127.0.0.1:8080` in your browser to view the **Shadow API Truth Board**, connect a Solana wallet (or mint a 1-click Devnet Demo API Key), trigger live canary probes, simulate a provider privacy leak, and inspect signed OpenGraph SVG audit receipts (`/v1/receipts/:audit_id/og.svg`) and Solana Blinks (`/api/actions/topup`).

To optionally run the standalone Next.js App Router frontend in `apps/web` (with automatic API/Blink proxying to `:8080`):

```bash
cd apps/web
npm install
npm run dev
```

## Gateway HTTP Endpoints (`crates/app-gateway`)

### Free marketplace

Open `/studio#marketplace` to compare eligible listings, try free inference without a wallet, or manage the listings for a public HTTPS endpoint you operate. The gateway issues a 24-hour buyer session. Provider registration returns a separate management key once; save it if you want to edit models or run checks later. Revoking that key disables all of the provider's listings.

The marketplace accepts **provider-declared free** listings that do not use a gateway-held upstream key. Catalog-verified, key-backed listings remain unavailable until pricing evidence covers the applicable charges. The marketplace has no paid fallback. The original operator chat and credit workflow remain separate.

Public discovery and evidence are at `GET /v1/marketplace/models` and `GET /v1/marketplace/providers/:id/evidence`. A buyer can request a session at `POST /v1/marketplace/sessions`, send an exact listing ID in `model` to `POST /v1/marketplace/chat/completions`, and read or delete their own records under `/v1/marketplace/requests`. Records omit prompts, responses and credentials; access ends with the session and expired metadata is pruned during request activity after 30 days. Observation counts are based on retained marketplace records, not a provider-wide availability guarantee.

The gateway allows 10 sessions per source address per hour and 30 requests per session per UTC hour. Free upstream work shares 10 concurrent slots with a 60-second deadline. By default the session limit uses the direct peer, so a reverse proxy shares that limit across its users. For public use behind a trusted ingress, set `MARKETPLACE_TRUSTED_PROXY_IPS` to the ingress peer IPs and configure that ingress to strip any incoming `X-SunRoute-Client-IP`, then overwrite it with one authenticated client address. Restrict access so only the trusted ingress can reach the gateway from those peer addresses. A trusted peer sending a missing or ambiguous client IP cannot issue a session.

A signed provider check describes its observations, not a guarantee of zero retention or an on-chain event. Contact the deployment operator with the audit ID to dispute a result.

**Connect a provider locally:** Outside demo mode, start the gateway with a
private `SUNROUTE_OPERATOR_TOKEN` (or `ADMIN_API_TOKEN`) in its process
environment; a token is needed only when one is set. In Studio, open
**Providers → Add** (if the gateway has a token set, enter it under Account
first; demo mode with no token needs none), then pick OpenRouter, Groq, Google Gemini or OpenAI, paste the provider's API
key and choose **Find models**. Tick the models to offer and choose **Add**. OpenRouter reports which models
are free, so those are marked and listed first with a **Select all free**
shortcut; Groq, Gemini and OpenAI do not report pricing, so none are marked.
Every added model is listed at price 0, even a paid one; the provider still
bills the key owner for it. The
gateway fills in the endpoint for you; there is no URL, price or wallet to type.
New models start with zero retention unverified until a check passes. The
gateway appends `/chat/completions` to the provider's base URL.
Provider keys entered in the Studio are saved sealed (ChaCha20-Poly1305) in the
gateway database so they survive a restart; the browser never stores them. The
sealing key is a random 32-byte file next to the database
(`<DATABASE_PATH>.key`, created owner-only); keep the two together and do not
share the `.key` file. A preset environment key is loaded on restart.
`UPSTREAM_API_KEY` is no longer shared across providers. Usage is billed by the
provider to the key owner; for OpenAI that is you, by OpenAI.

### Signed receipts and devnet anchoring

The Studio chat has three sources: Gateway, OpenRouter (your own key, Standard or
Strict privacy mode) and Free marketplace. Replies from OpenRouter chat and
**non-streaming** marketplace replies come with a receipt, schema
`sunroute.inference_receipt.v1`. The marketplace reply carries it under
`signed_receipt` as `{receipt, prompt_salt_hex, reply_salt_hex}`.

**What a receipt is.** The gateway signs (Ed25519) a set of claims about one
request: requested model, the model and provider the upstream *reported*, token
counts, latency, the privacy level below, an optional wallet the client named,
and two salted commitments (hashes) of the prompt and the reply. The receipt
stores no prompt or reply text. The two salts are returned once with the reply,
are not stored by the gateway, and are shown once to the user; keep them if you
may later want to prove which prompt/reply a receipt refers to. Without the
salts the commitments cannot be opened.

**What it does not prove.** A receipt proves the gateway signed these claims. It
does **not** prove the prompt was or was not retained, that the provider behaved
as it reported, or that the named wallet is controlled by the requester (the
wallet is a claim the gateway does not check beyond its format). "Listed",
"requested" and "reported" are facts about what a third party said.

**Privacy levels** (`privacy.level`):

- `retention_routing_not_requested` — Standard mode; no zero-retention routing was asked of OpenRouter.
- `retention_routing_requested_route_listed` — Strict mode; zero-retention routing was requested and OpenRouter's list showed a route for this model at request time.
- `canary_checked` — marketplace: this provider and model had a passed SunRoute check in the last 24 hours with no triggered canary. A canary is a tripwire for one kind of leak, not a retention guarantee.
- `unverified` — none of the above applies.

**Endpoints.**

- `POST /v1/receipts/verify` `{receipt}` — stateless. Reports separate checks, not one flag: `digest`, `signature`, `authority` (the gateway's real key kind, `configured` or `dev`, when this gateway signed the receipt; `unknown` when another key did), `issuer` (`pubkey`, `is_this_gateway`) and `anchor` (`state`: `not_anchored`, `verified`, `not_found`, `failed_transaction`, `memo_mismatch`, `signer_mismatch`, `unreadable_transaction`, `rpc_unavailable`). The `anchor` object also carries `signer` (the wallet that signed the anchor transaction), `slot`, and `unbound` (true when the receipt names no wallet, so the anchor signer could not be matched to a named wallet). A valid signature alone only shows the receipt is intact; check `is_this_gateway` to see whether this gateway's key signed it.
- `POST /v1/receipts/anchor` `{receipt, wallet}` — devnet only. Returns an unsigned Solana Memo transaction (`transaction_base64`, `message_base58`, `memo`) that writes `sunroute:r1:<receipt digest>`. Your wallet signs and sends it; the gateway does not. Put the resulting transaction signature in the receipt's `anchor_signature` field (it is not covered by the receipt signature) and verify again. Only receipts that verify and were issued by this gateway's key can be anchored, and a `wallet` different from the one named in the receipt is rejected. The chain records a digest, not the conversation.

**Authority key.** The signing key comes from `SOLANA_AUTHORITY_SEED_HEX` (32 bytes, hex); receipts then say `authority: "configured"`. If it is unset or blank the gateway signs with a built-in development seed whose public key is **publicly known**, and receipts say `authority: "dev"`. Dev receipts are not production-signed: anyone can mint one. Set your own seed for anything beyond local use.

**RPC.** On-chain checks and the anchor blockhash use `SOLANA_RPC_URL`; unset, it defaults to `https://api.devnet.solana.com` on devnet. Only anchoring is enforced to be devnet-only (the anchor endpoint refuses other clusters); receipts record the configured cluster. Cluster is chosen with `SOLANA_CLUSTER`.

**Smoke check.** `bash scripts/smoke_free_marketplace.sh` runs the receipt tests (marketplace reply → receipt → `POST /v1/receipts/verify` through the router, against a mock upstream), then starts a throwaway gateway on `127.0.0.1:${SMOKE_PORT:-8083}` and confirms verify/anchor reject a forged receipt. It does not call a real provider or the chain. Anchoring on real devnet needs a funded wallet and is checked by hand.

### Wallet tools (devnet)

In the personal OpenRouter chat, turn on **Wallet tools** (visible only with a connected devnet wallet) and the model may reply with one JSON action. SunRoute — not the model — validates it: the recipient address must appear in your own message, amounts are exact decimal strings capped at 1 SOL and 100 devnet USDC per action (`WALLET_ACTION_MAX_SOL` / `WALLET_ACTION_MAX_USDC` can only lower those caps), and everything outside the allow-list is refused. Allow-list: `get_balance`, `get_token_balances`, `get_recent_transactions` (max 5), `transfer_sol`, `transfer_spl` (devnet USDC only), `create_token_account`, `request_airdrop` (1 per wallet per hour, 5 per IP per day).

For a transfer, SunRoute builds the transaction itself, simulates it on devnet, and shows you a preview: full recipient, exact amount, you as fee payer, any token-account rent, and the simulated balance change. A failed simulation never offers approval. Your wallet signs only after you click **Approve and sign**; your wallet pays the network fee (and token-account rent when a USDC account has to be created). Summaries are generated from the validated action, never from model text, and chain text (token names, memos) is never shown. Previews expire after 5 minutes; refreshing rebuilds and re-simulates the same validated action. When you sign, the transaction signature can be linked to that reply's receipt (`action_signature`, shown beside the anchor).

What a preview proves: that SunRoute built this exact transaction from an action passing its rules and that devnet simulation accepted it at that moment. It does not prove the model understood you, that the recipient is who you intended (check the full address), or that the transaction will still land after you sign.

- `GET /` — Built-in interactive dark-mode **Shadow API Truth Board** & `x402` playground
- `GET /health` — Cluster, token symbols, fee basis points, and demo-mode health status
- `GET /v1/models` — OpenAI-compatible model catalog (cached 20s TTL, excludes canary-breached providers)
- `GET /v1/providers/leaderboard` — Provider trust scores, verification status, and disclosures (cached 20s TTL)
- `POST /v1/chat/completions` — OpenAI-compatible JSON & `text/event-stream` SSE router with atomic credit holds, 100% `502` refunds, and `HTTP 402` (`x-payment-required`) challenges
- `POST /v1/audits/run` & `GET /v1/audits` — Execute and inspect zero-retention canary + deterministic `seed=42` fingerprint audits signed with Ed25519 Solana Attestations
- `GET /v1/canary/trap/:token` — Single-use zero-retention honeypot trap webhook
- `GET /v1/receipts/:audit_id/og.svg` — Dynamic `1200x630` SVG OpenGraph social audit card (`$0` image infra)
- `GET /actions.json` & `GET|POST /api/actions/topup` — Official Solana Actions v2.2 & Blinks endpoints
- `POST /v1/credits/activate-burn` & `POST /v1/credits/x402-settle` — Replay-protected SPL Token-2022 `CREDIT` burn and `x402` USDC settlement

## Claude Code / Cursor MCP Configuration (`crates/app-mcp`)

Build the release binary with `cargo build --release -p app-mcp` and add it to your MCP client config:

```json
{
  "mcpServers": {
    "sunroute": {
      "command": "/ABSOLUTE/PATH/TO/sunroute/target/release/app-mcp",
      "env": {
        "SOLANA_CLUSTER": "devnet"
      }
    }
  }
}
```

## License

MIT
