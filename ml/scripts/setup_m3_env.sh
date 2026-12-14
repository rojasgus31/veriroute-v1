#!/usr/bin/env bash
set -euo pipefail

# Bootstraps the local Apple M3 Pro (18 GB Unified Memory) evaluation & LoRA smoke-test environment.
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ML_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

PYTHON_BIN="/opt/homebrew/bin/python3.12"
if [ ! -x "$PYTHON_BIN" ]; then
  PYTHON_BIN="$(command -v python3)"
fi

echo "==> Using Python interpreter: $PYTHON_BIN ($($PYTHON_BIN --version))"
"$PYTHON_BIN" -m venv "$ML_DIR/.venv"
source "$ML_DIR/.venv/bin/activate"

python -m pip install --upgrade pip
python -m pip install -e "$ML_DIR[apple-silicon,dev]"

echo "==> Generating deterministic 50-prompt Alpha & Coder holdout benchmarks..."
python "$ML_DIR/scripts/build_holdout_benchmarks.py"

echo "==> Running offline deterministic grader self-test..."
python -m unittest discover -s "$ML_DIR/tests" -p "test_*.py" -v

echo ""
echo "==> M3 Pro MLX workspace ready!"
echo "    Run untuned Qwen3.5-9B 4-bit baseline (~6.8 GB RAM, capped at 8192 KV cache):"
echo "    source ml/.venv/bin/activate && python ml/scripts/eval_baseline_mlx.py --backend mlx --model mlx-community/Qwen3.5-9B-4bit --suite both"
