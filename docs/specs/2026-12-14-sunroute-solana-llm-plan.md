# SunRoute Native Solana LLMs (`solana-alpha-9b` & `solana-coder-9b`) Implementation Plan

> **For agentic workers:** Implement this plan task-by-task in order, verifying each step before advancing and applying the `verification-before-completion` skill before claiming completion. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fine-tune, benchmark, open-source on Hugging Face, and serve two specialized Solana LLMs (`sunroute/solana-alpha-9b` for on-chain traders & DeFAI agents, and `sunroute/solana-coder-9b` for Solana builders & `Solana Bench`) off a single shared `Qwen3.5-9B` base model with live 5% per-token `model_creator_wallet` USDC royalties on SunRoute.

**Architecture:** Instead of forcing a single 9B fine-tune into a diluted 50/50 split (where terse JSON trader/forensics formatting interferes with multi-file Rust/Anchor code generation) or paying double GPU RAM to host two separate full-weight models, we train **two specialized LoRA adapters (`~120 MB` each) on top of one shared `Qwen3.5-9B` (`9.65B`, Apache 2.0, 262K context) base model**. Production `vLLM --enable-lora` (and local Apple Silicon `mlx-lm` on an 18 GB M3 Pro MacBook Pro) keeps the frozen base weights in memory once and hot-swaps the `alpha` vs. `coder` LoRA adapter per HTTP request in `<1 ms` at zero extra GPU cost.

**Tech Stack:** `Qwen/Qwen3.5-9B` (Apache 2.0), Python 3.12, `unsloth` (4-bit QLoRA on Google Colab T4 16 GB / L4 24 GB), `mlx-lm` (Apple M3 Pro 18 GB local validation & inference), `LiteSVM` + `Solana Bench` (`solana-gym-env`) execution verification, `vLLM` multi-LoRA OpenAI-compatible serving, and SunRoute Rust `app-gateway` (`500 bps` `model_creator_wallet` settlement split).

**Spec:** Implements RFS Pillar #3 of the Solana Foundation Request for Startups (*"An Open Marketplace for AI Inference — Connect usage payments and reputation to model development"*).

## Global Constraints

- **Base Model & License:** `Qwen/Qwen3.5-9B` (`Apache-2.0` commercial-permissive, zero attribution lock-in).
- **Local Hardware Envelope:** Apple M3 Pro with `18 GB` Unified Memory (`4-bit` MLX / GGUF runtime footprint `<= 7.8 GB` RAM so macOS never swaps).
- **Cloud Training Envelope:** `$0` Google Colab T4 (`16 GB` VRAM at `max_seq_length = 4096`) or `~$10` Colab Pro L4 (`24 GB` VRAM at `max_seq_length = 16384`).
- **Zero-Hallucination Dataset Rule:** Zero unverified synthetic code or fake wallet payloads. Every `solana-coder-9b` training sample must compile or execute cleanly against `Solana Kit v7` / `Anchor` / `LiteSVM`, and every `solana-alpha-9b` sample must derive from real Solana mainnet/devnet RPC, Helius, DEX, or StalkChain schemas.
- **Terminology & Brand Palette:** Strictly `Devnet USDC` / `Testnet USDC` (never `"fake USDC"`), single protocol token `$SUNR` + `USDC` settlement (`95%` GPU host / `5%` `model_creator_wallet` royalty on upstream compute + `3%` `$SUNR` protocol fee).

## Review Focus

1. **Task Interference Between Trader JSON & Rust Codegen:** Kept strictly separate in two distinct LoRA adapters (`solana-alpha-9b` vs `solana-coder-9b`) rather than a 50/50 blended SFT run so tool-call brevity never truncates multi-file Anchor code.
2. **Retired Solana SDK Hallucinations (`@solana/web3.js` v1 vs Modern `Solana Kit` / Token-2022 / `x402`):** Add explicit negative-contrast / rejection examples so `solana-coder-9b` never emits deprecated `Connection.getRecentBlockhash` or missing Associated Token Account `CreateIdempotent` instructions.
3. **18 GB M3 Pro Unified Memory Ceiling:** Cap local `mlx-lm` evaluation context to `8192` tokens (`--max-kv-size 8192`) so model weights (`~6.8 GB`) + KV cache (`~1.5 GB`) stay well below macOS's ~13.5 GB wired memory limit.
4. **Sell-Impact vs Naive Marketcap Math in `solana-alpha-9b`:** Train `solana-alpha-9b` to compute real constant-product / concentrated-liquidity price impact and net extractable USDC against pool depth (1B supply Solana token standard) rather than multiplying spot price by total supply.
5. **Canary & Computed Fingerprint Compatibility:** Include zero-retention deterministic math/JSON compliance examples in both adapters so `solana-alpha-9b` and `solana-coder-9b` pass SunRoute's computed honesty probes at `temperature = 0, seed = 42` in `<150 ms`.

## Why 1 Shared Base + 2 Specialized Adapters Wins (vs. 50/50 Single Model)

| Architecture Option | Quality on Traders/DeFAI | Quality on `Solana Bench` Code | GPU Hosting Cost | Marketing & Grant Power |
|---|---|---|---|---|
| **Single 50/50 Mixed 9B Model** | Medium (code verbosity leaks into trader replies) | Medium (chatty trader style hurts strict SDK synthesis) | 1x GPU (`~16–24 GB` VRAM) | Good, single narrative |
| **Two Separate Full-Weight Models** | High | High | **2x GPU cost** (`~32–48 GB` VRAM) | High, double hosting burn |
| **1 `Qwen3.5-9B` Base + 2 Hot-Swapped LoRAs (`Recommended`)** | **High** (100% dedicated adapter weights) | **High** (100% dedicated adapter weights) | **1x GPU (`$0` extra VRAM for 2nd model)** | **Maximum:** Crypto Twitter loves `solana-alpha-9b`; Solana Foundation funds `solana-coder-9b` |

### Task 1: Local Apple Silicon Workspace & Base Baseline on M3 Pro (18 GB)

**Files:**
- Create: `ml/pyproject.toml`
- Create: `ml/scripts/eval_baseline_mlx.py`
- Create: `ml/benchmarks/holdout_alpha_50.jsonl`
- Create: `ml/benchmarks/holdout_coder_50.jsonl`

**Interfaces:**
- Produces: `run_holdout_eval(model_path: str, adapter_path: str | None, suite: Literal["alpha", "coder"]) -> dict[str, float]`

- [ ] **Step 1: Set up isolated Python environment on M3 Pro**
  Configure `mlx-lm`, `datasets`, `huggingface_hub`, and `pydantic` inside `ml/.venv` on macOS arm64.
- [ ] **Step 2: Author 50 held-out test prompts per track (`holdout_alpha_50.jsonl` & `holdout_coder_50.jsonl`)**
  - `alpha`: 50 real Solana on-chain scenarios (LP depth vs. 1B-supply sell impact, insider bundle/cluster wallet forensics, Jupiter quote + `x402` USDC tool-call JSON generation, Token-2022 mint/freeze/transfer-fee authority red flags).
  - `coder`: 50 operational Solana transaction & program tasks aligned with `Solana Bench` (`Basic` SPL/ATA/PDA/Ed25519 tx building + `Swap` Jupiter/Raydium/Meteora CPI & client instructions).
- [ ] **Step 3: Measure untuned `Qwen3.5-9B-4bit` baseline scores locally**
  Run `ml/scripts/eval_baseline_mlx.py` against `mlx-community/Qwen3.5-9B-4bit` and persist `ml/benchmarks/results_base.json`.

### Task 2: Curate & Verify Dataset A — `sunroute/solana-alpha-9b` (Traders & DeFAI Agents)

**Files:**
- Create: `ml/datasets/build_alpha_dataset.py`
- Create: `ml/datasets/schemas_alpha.py`
- Output: `ml/data/solana_alpha_train.jsonl` (`6,000` verified rows), `ml/data/solana_alpha_val.jsonl` (`500` rows)

- [ ] **Step 1: Implement deterministic math & forensic verifiers in `schemas_alpha.py`**
  Enforce exact constant-product (`x * y = k`) sell-impact depreciation math (never naive `price * 1_000_000_000`), Supply/Bundle concentration flags, KOL/smart-money netflow summaries, and valid DeFAI JSON action schemas (`jupiter_swap`, `x402_pay`, `audit_mint_authorities`, `trace_funding_cluster`).
- [ ] **Step 2: Generate and filter `6,500` multi-turn trajectories**
  Validate `100%` of rows against `schemas_alpha.py`.

### Task 3: Curate & Execution-Verify Dataset B — `sunroute/solana-coder-9b` (Builders & `Solana Bench`)

**Files:**
- Create: `ml/datasets/build_coder_dataset.py`
- Create: `ml/datasets/verify_solana_code.py`
- Output: `ml/data/solana_coder_train.jsonl` (`6,000` verified rows), `ml/data/solana_coder_val.jsonl` (`500` rows)

- [ ] **Step 1: Mine & synthesize modern 2026 Solana code trajectories**
  Cover PDA & Associated Token Account off-curve Ed25519 derivation, SPL Token & Token-2022 (`TransferChecked`, `BurnChecked`, transfer hooks), `x402` HTTP `402` challenge-response agents, cumulative Ed25519 Payment Channel vouchers, Solana Actions v2.2 Blinks, and OtterSec/Sec3/Neodyme vulnerability fixes.
- [ ] **Step 2: Compile/typecheck filter every code block**
  Reject any snippet using deprecated APIs or failing `cargo check` / `tsc --noEmit` / `LiteSVM` simulation.

### Task 4: Unsloth QLoRA Fine-Tuning on Google Colab (Both Adapters)

**Files:**
- Create: `ml/colab/train_unsloth_qlora.ipynb`
- Create: `ml/scripts/export_and_quantize.py`

- [ ] **Step 1: Train Adapter 1 (`solana-alpha-9b`) via Unsloth 4-bit QLoRA on Colab**
  Base `unsloth/Qwen3.5-9B-bnb-4bit`, `r = 32`, `lora_alpha = 32`, all attention + MLP projections, `lr = 2e-4`, cosine schedule, `3` epochs, `adamw_8bit`.
- [ ] **Step 2: Train Adapter 2 (`solana-coder-9b`) with identical base & LoRA rank (`r = 32`)**
  Matching rank `r = 32` allows single-process batched multi-LoRA serving.
- [ ] **Step 3: Re-run local M3 Pro holdout benchmark + official `Solana Bench`**
  Compare fine-tuned adapters vs. untuned base `Qwen3.5-9B` on `holdout_50` and `Solana Bench` (`Basic` + `Swap`) for the Solana Foundation Convertible Grant submission.

### Task 5: Live Multi-LoRA Serving & On-Chain `model_creator_wallet` Royalty Registration

**Files:**
- Create: `ml/deploy/vllm_multilora_entrypoint.sh`

- [ ] **Step 1: Launch single-GPU `vLLM` multi-LoRA OpenAI server**
  Serve `Qwen/Qwen3.5-9B` with `--enable-lora --max-lora-rank 32` exposing both `solana-alpha-9b` and `solana-coder-9b`.
- [ ] **Step 2: Register on SunRoute with `model_creator_wallet` royalty attribution**
  Onboard both slugs with GPU host `payout_wallet` (`95%` of compute spend) and SunRoute open-model treasury `model_creator_wallet` (`5%` automatic creator royalty per token), then mint public Ed25519 honesty receipts via `/v1/audits/run`.
