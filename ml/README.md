# SunRoute Custom Solana Multi-LoRA LLMs (`solana-alpha-9b` & `solana-coder-9b`)

One shared `Qwen/Qwen3.5-9B` (`Apache-2.0`, `262K` context) frozen base model paired with **two hot-swapped `r=32` LoRA adapters** served simultaneously via `vLLM --enable-lora` (and locally on Apple Silicon M3 Pro `18 GB` via `mlx-lm`):

1. **`sunroute/solana-alpha-9b`** (On-Chain Traders & DeFAI Agents): Constant-product (`x * y = k`) LP sell-impact math vs. naive `1B` marketcap valuation traps, Jito slot-0 insider bundle/cluster forensics, KOL overhang vs. pool liquidity, deterministic Jupiter v6 / `x402` Devnet USDC action JSON, and SPL Token-2022 rug-vector detection.
2. **`sunroute/solana-coder-9b`** (Solana Builders & `Solana Bench`): Modern 2026 `@solana/kit` (v7), Anchor PDA & CPI security, Associated Token Account + Token-2022 `TransferChecked` / `BurnChecked`, in-process `LiteSVM` (`v0.13`) Rust tests, and `x402` / Ed25519 Payment Channel / Solana Actions v2.2 Blinks.

## Phase 1 Quickstart (Apple M3 Pro 18 GB)

```bash
# 1. Bootstrap Python 3.12 MLX virtual environment & run 100-item rubric verification
bash ml/scripts/setup_m3_env.sh

# 2. Evaluate untuned 4-bit Qwen3.5-9B baseline locally (~6.8 GB Unified Memory, KV capped at 8192)
source ml/.venv/bin/activate
python ml/scripts/eval_baseline_mlx.py \
  --backend mlx \
  --model mlx-community/Qwen3.5-9B-4bit \
  --suite both \
  --output ml/benchmarks/results_base_qwen35_9b.json
```
