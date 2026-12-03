# VeriRoute

Open, verifiable AI inference marketplace and `x402` settlement router built in Rust on Solana.

## Overview

VeriRoute provides a unified OpenAI-compatible API and Model Context Protocol (MCP) server across independent AI inference providers while continuously auditing provider honesty:

- **Zero-Retention Canary Traps:** Detects providers or downstream logging pipelines that scrape or fetch private URLs inside zero-data-retention prompts.
- **Deterministic Model Fingerprinting:** Probes endpoints at `temperature = 0, seed = 42` alongside optional hardware TEE attestation headers to detect silent model downgrades or quantization swaps.
- **Solana Settlement (`x402` & `SPL Token-2022`):** Supports machine-to-machine `HTTP 402` (`x402`) / Solana Payment Channel settlement and replay-protected `CREDIT` (`1 CREDIT = $1.00` compute) burn activation, anchoring provider audit receipts via Solana Attestations.

See [`docs/specs/2026-12-03-verifiable-inference-marketplace-design.md`](docs/specs/2026-12-03-verifiable-inference-marketplace-design.md) for the full architecture and security invariants.

## Workspace Layout

```text
crates/
  app-config/     # Centralized brand, Solana cluster, fee bps, and micro-USD configuration
  app-db/         # Embedded SQLite (WAL + FK enforced) schema and replay-safe signature store
docs/
  specs/          # Architecture and security design specifications
```

*(Upcoming crates on the V1 roadmap: `app-providers`, `app-solana`, `app-gateway`, `app-mcp`, and `apps/web`.)*

## Quickstart & Verification

Requires Rust `1.85+` (`edition = "2021"`).

```bash
# Run all workspace unit and integration tests
cargo test --workspace

# Typecheck all targets
cargo check --workspace --all-targets
```

## License

MIT
