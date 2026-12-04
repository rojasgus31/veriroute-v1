# Verifiable AI Inference Marketplace on Solana — Architecture & Design Specification

**Date:** 2026-12-03  
**Working Codename:** VeriRoute (`$VERI` / `$CREDIT` — single-source configurable in `crates/app-config`)  
**Solana RFS Alignment:** *An Open Marketplace for AI Inference* (Jacob Creech, VP Technology, Solana Foundation)

## 1. Problem & Thesis

Unified model routers give developers and autonomous agents one OpenAI-compatible interface across dozens of LLM providers, yet introduce two structural blind spots:

1. **Unverifiable Model Identity & Silent Privacy Regressions:** Callers cannot independently verify whether a downstream provider served the advertised model weights or silently routed to a cheaper quantized variant, nor whether `"zero-data-retention"` flags were honored rather than scraped by downstream logging pipelines.
2. **Per-Call Settlement Friction:** Standard per-request onchain transactions introduce latency and fee overhead incompatible with token-streaming inference loops, pushing existing routers toward opaque custodial balances.

**Thesis:** Combine a low-overhead Rust SSE inference router (`Axum` + `Tokio`) with continuous offchain **Zero-Retention Canary & Deterministic Fingerprint Verification** anchored onchain via **Solana Attestations**, paired with non-custodial **Solana `x402` / Payment Channels** and an **SPL Token-2022 `$CREDIT`** compute-voucher rail (`1 CREDIT = $1.00` inference).

## 2. System Boundaries (Offchain vs. Onchain)

### Offchain Services (Rust Cargo Workspace)
- **OpenAI-Compatible Streaming Gateway (`crates/app-gateway`):** High-concurrency SSE proxy (`/v1/chat/completions`, `/v1/models`) adding sub-millisecond routing overhead, weighted by provider verification score, latency, and price.
- **Atomic Micro-USD Reservation Ledger (`crates/app-db` + `crates/app-gateway`):** Integer micro-USD (`1_000_000 = $1.00`) hold-and-settle accounting backed by SQLite (`WAL` mode + `PRAGMA foreign_keys = ON`) to prevent concurrent streaming overdrafts and guarantee 100% refunds on upstream `502` or zero-token aborts.
- **Verification Engine (`crates/app-gateway`):**
  1. *Zero-Retention Canary Traps:* Single-use honeypot URLs embedded inside synthetic zero-retention prompts; any synchronous or delayed asynchronous callback immediately drops the provider's trust score to `0`, excludes it from routing, and triggers a breach attestation.
  2. *Deterministic Model Fingerprinting:* Fixed-seed (`temperature = 0`, `seed = 42`) structural and token-distribution probes compared against reference baselines, alongside pass-through inspection of hardware TEE attestation headers.
- **MCP Binary (`crates/app-mcp`):** Self-contained stdio Model Context Protocol server exposing verified inference, provider audit lookup, and `$CREDIT` balance inspection to `Claude Code`, `Cursor`, `Codex`, and `OpenClaw`.

### Onchain Primitives (Solana)
- **Metered Agentic Settlement (`crates/app-solana`):** HTTP `402` (`x402`) payment challenges and Solana Payment Channel cumulative vouchers for machine-to-machine per-call or session-batched USDC settlement without unbacked USD float.
- **Compute Credit Token (`SPL Token-2022`):** `$CREDIT` minted 1:1 against verified USDC deposits and redeemed into non-transferable, non-refundable API compute balance via replay-protected onchain `BurnChecked` instructions (`processed_signatures` primary-key guard).
- **Verifiable Audit Receipts:** Timestamped provider verification and canary-breach records signed and published via **Solana Attestations**.
- **Distribution Entry Points:** Shareable **Solana Actions & Blinks** (`/api/actions/topup`) and OpenGraph provider audit cards.

## 3. Security & Operational Invariants

1. **Replay Immunity:** Every redeemed Solana `tx_signature` (`credit_burn`, `x402_payment`, `usdc_topup`) is recorded atomically in `processed_signatures`; duplicate submissions return `409 Conflict` (`DbError::ReplaySignature`).
2. **SSRF Hardening on Permissionless Onboarding:** Self-listed provider URLs are validated against loopback, link-local cloud metadata, and private RFC1918/IPv6 ranges prior to health or canary probing.
3. **Key Isolation:** Authority keys for `$CREDIT` minting and attestation signing are isolated behind a dedicated signer trait compatible with production Solana Keychain backends; user private keys are never accepted or stored.
4. **Explicit Disclosures:** Activated `$CREDIT` represents non-refundable compute usage rather than a redeemable financial instrument, and offchain canary/fingerprint checks are documented transparently as probabilistic and hardware-attested audits rather than L1 consensus execution proofs.
