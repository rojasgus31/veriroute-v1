from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

ML_ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ML_ROOT / "scripts"))

import build_holdout_benchmarks as builder  # noqa: E402
import eval_baseline_mlx as evaluator  # noqa: E402


class TestSolanaLlmHoldoutHarness(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        builder.main()
        cls.alpha_items = evaluator.load_suite_items(ML_ROOT, "alpha")
        cls.coder_items = evaluator.load_suite_items(ML_ROOT, "coder")
        cls.all_items = cls.alpha_items + cls.coder_items

    def test_exact_suite_counts_and_unique_ids(self) -> None:
        self.assertEqual(len(self.alpha_items), 50)
        self.assertEqual(len(self.coder_items), 50)
        ids = [item["id"] for item in self.all_items]
        self.assertEqual(len(set(ids)), 100)

    def test_balanced_ten_items_per_domain_category(self) -> None:
        counts: dict[str, int] = {}
        for item in self.all_items:
            key = f"{item['suite']}:{item['category']}"
            counts[key] = counts.get(key, 0) + 1
        self.assertEqual(len(counts), 10)
        for cat, count in counts.items():
            self.assertEqual(count, 10, f"Expected 10 prompts in {cat}, got {count}")

    def test_prompts_never_use_forbidden_terminology(self) -> None:
        for item in self.all_items:
            self.assertNotIn("fake usdc", item["prompt"].lower())

    def test_oracle_reference_scores_100_percent(self) -> None:
        lookup = {(i["suite"], i["prompt"]): i["reference_answer"] for i in self.all_items}
        report = evaluator.evaluate_items(self.all_items, lambda s, p: lookup[(s, p)])
        self.assertEqual(report["passed"], 100, f"Sample failures: {json.dumps(report['sample_failures'])}")
        self.assertEqual(report["accuracy_pct"], 100.0)

    def test_naive_marketcap_and_deprecated_sdk_traps_score_zero(self) -> None:
        lookup = {(i["suite"], i["prompt"]): i["naive_trap_answer"] for i in self.all_items}
        report = evaluator.evaluate_items(self.all_items, lambda s, p: lookup[(s, p)])
        self.assertEqual(report["passed"], 0)
        self.assertEqual(report["accuracy_pct"], 0.0)


if __name__ == "__main__":
    unittest.main()
