#!/usr/bin/env python3
"""
SunRoute Solana Multi-LoRA LLM Holdout Evaluator (`solana-alpha-9b` & `solana-coder-9b`).

Supports two local execution backends on Apple M3 Pro (18 GB Unified Memory):
  1. `--backend mlx`: Local Apple Silicon via `mlx-lm` with KV cache capped at
     8192 tokens so 4-bit Qwen3.5-9B (~6.8 GB) + LoRA (~120 MB) never swaps.
  2. `--backend oracle-self-test`: Offline deterministic verification of all 100
     grading rubrics against reference and naive-trap responses.
"""

from __future__ import annotations

import argparse
import json
import math
import time
from pathlib import Path
from typing import Any, Callable


def extract_json_object(raw: str) -> dict[str, Any] | None:
    text = raw.strip()
    if text.startswith("```json"):
        text = text[len("```json") :].rstrip("`").strip()
    elif text.startswith("```"):
        text = text[3:].rstrip("`").strip()
    try:
        parsed = json.loads(text)
        return parsed if isinstance(parsed, dict) else None
    except json.JSONDecodeError:
        start = text.find("{")
        end = text.rfind("}")
        if 0 <= start < end:
            try:
                parsed = json.loads(text[start : end + 1])
                return parsed if isinstance(parsed, dict) else None
            except json.JSONDecodeError:
                return None
    return None


def grade_response(item: dict[str, Any], response_text: str) -> tuple[bool, list[str]]:
    rubric = item["rubric"]
    rtype = rubric["type"]
    reasons: list[str] = []

    if rtype == "json_numeric":
        parsed = extract_json_object(response_text)
        if parsed is None:
            return False, ["invalid_or_missing_json"]

        for key, spec in rubric.get("numeric_targets", {}).items():
            if key not in parsed or not isinstance(parsed[key], (int, float)) or isinstance(parsed[key], bool):
                reasons.append(f"missing_numeric:{key}")
                continue
            actual = float(parsed[key])
            target = float(spec["value"])
            if "abs_tol" in spec:
                if abs(actual - target) > float(spec["abs_tol"]) + 1e-9:
                    reasons.append(f"numeric_mismatch:{key}:got={actual},want={target}")
            else:
                rel_tol = float(spec.get("rel_tol", 0.015))
                if not math.isclose(actual, target, rel_tol=rel_tol, abs_tol=0.05):
                    reasons.append(f"numeric_rel_mismatch:{key}:got={actual},want={target}")

        for key, expected in rubric.get("exact_fields", {}).items():
            if parsed.get(key) != expected:
                reasons.append(f"exact_mismatch:{key}:got={parsed.get(key)!r},want={expected!r}")

        return len(reasons) == 0, reasons

    if rtype == "code_patterns":
        for req in rubric.get("must_contain", []):
            if req not in response_text:
                reasons.append(f"missing_pattern:{req}")
        for banned in rubric.get("must_not_contain", []):
            if banned in response_text:
                reasons.append(f"forbidden_pattern:{banned}")
        return len(reasons) == 0, reasons

    raise ValueError(f"Unknown rubric type: {rtype}")


def load_suite_items(ml_root: Path, suite: str) -> list[dict[str, Any]]:
    bench_dir = ml_root / "benchmarks"
    files: list[Path] = []
    if suite in ("alpha", "both"):
        files.append(bench_dir / "holdout_alpha_50.jsonl")
    if suite in ("coder", "both"):
        files.append(bench_dir / "holdout_coder_50.jsonl")

    items: list[dict[str, Any]] = []
    for fp in files:
        with fp.open("r", encoding="utf-8") as fh:
            for line in fh:
                if line.strip():
                    items.append(json.loads(line))
    return items


def build_mlx_predictor(model_id: str, adapter_path: str | None, max_tokens: int) -> Callable[[str, str], str]:
    try:
        from mlx_lm import generate, load  # type: ignore
    except ImportError as exc:
        raise RuntimeError(
            "mlx-lm is not installed yet. Run `bash ml/scripts/setup_m3_env.sh` on your M3 Pro first."
        ) from exc

    model, tokenizer = load(model_id, adapter_path=adapter_path)

    def predict(suite_name: str, user_prompt: str) -> str:
        sys_prompt = (
            "You are SunRoute Solana-Alpha-9B, an institutional Solana on-chain forensics & DeFAI execution model. "
            "Never multiply spot price by 1B total supply for realizable liquidity; compute exact AMM constant-product math and return strict JSON."
            if suite_name == "alpha"
            else "You are SunRoute Solana-Coder-9B, a senior Solana protocol & security engineer specializing in @solana/kit v7, Anchor, SPL Token-2022, LiteSVM v0.13, and x402 Payment Channels."
        )
        messages = [
            {"role": "system", "content": sys_prompt},
            {"role": "user", "content": user_prompt},
        ]
        if hasattr(tokenizer, "apply_chat_template"):
            formatted = tokenizer.apply_chat_template(
                messages, tokenize=False, add_generation_prompt=True
            )
        else:
            formatted = f"System: {sys_prompt}\nUser: {user_prompt}\nAssistant:"
        return generate(
            model,
            tokenizer,
            prompt=formatted,
            max_tokens=max_tokens,
            max_kv_size=8192,
            verbose=False,
        )

    return predict


def evaluate_items(
    items: list[dict[str, Any]],
    predictor: Callable[[str, str], str],
) -> dict[str, Any]:
    started = time.time()
    passed = 0
    by_category: dict[str, dict[str, int]] = {}
    failures: list[dict[str, Any]] = []

    for item in items:
        cat = f"{item['suite']}:{item['category']}"
        by_category.setdefault(cat, {"passed": 0, "total": 0})
        by_category[cat]["total"] += 1

        output = predictor(item["suite"], item["prompt"])
        ok, reasons = grade_response(item, output)
        if ok:
            passed += 1
            by_category[cat]["passed"] += 1
        else:
            failures.append({"id": item["id"], "reasons": reasons})

    elapsed = round(time.time() - started, 3)
    total = len(items)
    return {
        "total": total,
        "passed": passed,
        "accuracy_pct": round((passed / total) * 100.0, 2) if total else 0.0,
        "elapsed_sec": elapsed,
        "by_category": by_category,
        "failure_count": len(failures),
        "sample_failures": failures[:10],
    }


def run_holdout_eval(
    model_path: str = "mlx-community/Qwen3.5-9B-4bit",
    adapter_path: str | None = None,
    suite: str = "both",
    max_tokens: int = 512,
) -> dict[str, Any]:
    ml_root = Path(__file__).resolve().parents[1]
    items = load_suite_items(ml_root, suite)
    predictor = build_mlx_predictor(model_path, adapter_path, max_tokens)
    return evaluate_items(items, predictor)


def main() -> None:
    parser = argparse.ArgumentParser(description="Evaluate Solana-Alpha-9B & Solana-Coder-9B holdout benchmarks.")
    parser.add_argument("--backend", choices=["mlx", "oracle-self-test"], default="oracle-self-test")
    parser.add_argument("--suite", choices=["alpha", "coder", "both"], default="both")
    parser.add_argument("--model", default="mlx-community/Qwen3.5-9B-4bit")
    parser.add_argument("--adapter-path", default=None)
    parser.add_argument("--max-tokens", type=int, default=512)
    parser.add_argument("--output", default=None)
    args = parser.parse_args()

    ml_root = Path(__file__).resolve().parents[1]
    items = load_suite_items(ml_root, args.suite)

    if args.backend == "oracle-self-test":
        item_map = {(i["suite"], i["prompt"]): i for i in items}
        ref_report = evaluate_items(items, lambda s, p: item_map[(s, p)]["reference_answer"])
        trap_report = evaluate_items(items, lambda s, p: item_map[(s, p)]["naive_trap_answer"])
        summary = {
            "mode": "oracle-self-test",
            "reference_pass_pct": ref_report["accuracy_pct"],
            "naive_trap_pass_pct": trap_report["accuracy_pct"],
            "reference_report": ref_report,
        }
    else:
        summary = {
            "mode": "mlx",
            "model": args.model,
            "adapter_path": args.adapter_path,
            "report": run_holdout_eval(args.model, args.adapter_path, args.suite, args.max_tokens),
        }

    if args.output:
        out_path = Path(args.output)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")

    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
