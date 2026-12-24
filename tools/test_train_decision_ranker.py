#!/usr/bin/env python3
"""Unit tests for the pure-stdlib city-site decision ranker trainer."""

from __future__ import annotations

import json
import math
from pathlib import Path
import random
import tempfile
import unittest

import train_decision_ranker as tdr


def _synthetic_corpus(
    path: Path,
    *,
    seeds: range,
    signal: bool = True,
    rng_seed: int = 123,
) -> None:
    """Write a deterministic synthetic corpus with known causal weights."""
    rng = random.Random(rng_seed)
    true_w = [0.0] * tdr.FEATURE_COUNT
    if signal:
        true_w[1] = 1.4   # horizon_payoff strongly positive
        true_w[9] = 0.8   # on_hills positive
        true_w[19] = -1.2  # foreign_border_pressure strongly negative
        true_w[21] = -0.9  # visible_hostile_threat negative

    with path.open("w", encoding="utf-8") as handle:
        for map_seed in seeds:
            for turn in (1, 25):
                candidates = []
                for idx in range(4):
                    feats = [rng.uniform(-1.0, 1.0) for _ in range(tdr.FEATURE_COUNT)]
                    # Scripted heuristic score (feature 0) is intentionally noisy.
                    heuristic = rng.uniform(50.0, 110.0)
                    feats[0] = heuristic / 100.0
                    if signal:
                        linear = sum(w * x for w, x in zip(true_w, feats))
                        payoff = 0.5 + 0.25 * linear + rng.gauss(0.0, 0.05)
                    else:
                        # Pure uninformative noise independent of features.
                        payoff = rng.uniform(0.0, 1.0)
                    candidates.append(
                        {
                            "pos": [idx * 2, turn],
                            "role": "expert" if idx == 0 else f"cand_{idx}",
                            "heuristic_score": heuristic,
                            "walk_turns": float(idx),
                            "features": feats,
                            "survived": True,
                            "won": False,
                            "founded": True,
                            "city_survived": True,
                            "score_ratio": max(0.0, payoff),
                            "prod_pt": 40.0,
                            "sci_pt": 25.0,
                            "cities_owned": 3,
                            "end_turn": turn + 40,
                            "payoff": payoff,
                        }
                    )
                record = {
                    "schema": tdr.CORPUS_SCHEMA,
                    "profile": "deity-duel-domination",
                    "seed": map_seed,
                    "turn": turn,
                    "settler_uid": 100 + turn,
                    "settler_pos": [0, 0],
                    "own_cities": 0 if turn == 1 else 2,
                    "horizon": 40,
                    "feature_names": list(tdr.FEATURE_NAMES),
                    "candidates": candidates,
                }
                handle.write(json.dumps(record) + "\n")


class TrainDecisionRankerTests(unittest.TestCase):
    def test_disjoint_seed_split_never_leaks_and_rejects_overlap(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            corpus = root / "corpus.jsonl"
            _synthetic_corpus(corpus, seeds=range(100, 130), signal=True)
            decisions = tdr.load_corpus([corpus])
            train, val = tdr.split_by_seed(decisions, 0.25)
            train_seeds = {d.seed for d in train}
            val_seeds = {d.seed for d in val}
            self.assertTrue(train_seeds)
            self.assertTrue(val_seeds)
            self.assertTrue(train_seeds.isdisjoint(val_seeds))
            tdr.check_disjoint_seeds(train, val)

            # Overlapping explicit split must fail closed.
            with self.assertRaises(tdr.RankerTrainError):
                tdr.check_disjoint_seeds(train, train[:1])

    def test_recovers_signal_beats_baselines_and_is_deterministic(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            train_file = root / "train.jsonl"
            val_file = root / "val.jsonl"
            out_a = root / "ranker_a.json"
            out_b = root / "ranker_b.json"
            _synthetic_corpus(train_file, seeds=range(1000, 1060), signal=True, rng_seed=1)
            _synthetic_corpus(val_file, seeds=range(2000, 2030), signal=True, rng_seed=2)

            rc_a = tdr.main(
                [
                    "--train-data",
                    str(train_file),
                    "--val-data",
                    str(val_file),
                    "--out",
                    str(out_a),
                    "--min-probability",
                    "0.60",
                    "--seed",
                    "7",
                ]
            )
            rc_b = tdr.main(
                [
                    "--train-data",
                    str(train_file),
                    "--val-data",
                    str(val_file),
                    "--out",
                    str(out_b),
                    "--min-probability",
                    "0.60",
                    "--seed",
                    "7",
                ]
            )
            self.assertEqual(rc_a, 0)
            self.assertEqual(rc_b, 0)
            text_a = out_a.read_text(encoding="utf-8")
            text_b = out_b.read_text(encoding="utf-8")
            self.assertEqual(text_a, text_b, "training must be bit-for-bit deterministic")

            artifact = json.loads(text_a)
            self.assertEqual(artifact["schema"], tdr.SCHEMA)
            self.assertEqual(tuple(artifact["feature_names"]), tdr.FEATURE_NAMES)
            self.assertEqual(len(artifact["weights"]), tdr.FEATURE_COUNT)
            self.assertGreater(artifact["temperature"], 0.0)
            self.assertTrue(artifact["training"]["gate_pass"])

            vp = artifact["training"]["val_pairwise"]
            hp = artifact["training"]["val_heuristic_baseline"]
            vd = artifact["training"]["val_decisions"]
            self.assertLess(vp["bce"], math.log(2.0) - 0.1)
            self.assertLess(vp["brier"], 0.20)
            self.assertGreater(vp["auc"], 0.85)
            self.assertGreater(vp["pairwise_accuracy"], hp["pairwise_accuracy"] + 0.20)
            self.assertGreater(vd["gated_lift_vs_expert"], 0.05)

            # Check recovered sign structure on key causal features.
            weights = artifact["weights"]
            self.assertGreater(weights[1], 0.5)   # horizon_payoff
            self.assertGreater(weights[9], 0.2)   # on_hills
            self.assertLess(weights[19], -0.4)    # foreign_border_pressure
            self.assertLess(weights[21], -0.3)    # visible_hostile_threat

    def test_refuses_to_emit_on_pure_noise_without_diagnostic_flag(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            train_file = root / "noise_train.jsonl"
            val_file = root / "noise_val.jsonl"
            out_file = root / "refused.json"
            _synthetic_corpus(train_file, seeds=range(3000, 3040), signal=False, rng_seed=11)
            _synthetic_corpus(val_file, seeds=range(4000, 4020), signal=False, rng_seed=22)

            rc = tdr.main(
                [
                    "--train-data",
                    str(train_file),
                    "--val-data",
                    str(val_file),
                    "--out",
                    str(out_file),
                ]
            )
            self.assertNotEqual(rc, 0)
            self.assertFalse(out_file.exists(), "failed gate must not emit an artifact")

            # Diagnostic opt-in explicitly writes the file with gate_pass == False.
            rc_diag = tdr.main(
                [
                    "--train-data",
                    str(train_file),
                    "--val-data",
                    str(val_file),
                    "--out",
                    str(out_file),
                    "--allow-nonimproving",
                ]
            )
            self.assertEqual(rc_diag, 0)
            self.assertTrue(out_file.exists())
            artifact = json.loads(out_file.read_text(encoding="utf-8"))
            self.assertFalse(artifact["training"]["gate_pass"])

    def test_exact_roc_auc_and_sigmoid_properties(self):
        self.assertAlmostEqual(tdr.exact_roc_auc([0.9, 0.8, 0.2, 0.1], [1, 1, 0, 0]), 1.0)
        self.assertAlmostEqual(tdr.exact_roc_auc([0.1, 0.2, 0.8, 0.9], [1, 1, 0, 0]), 0.0)
        self.assertAlmostEqual(tdr.exact_roc_auc([0.5, 0.5, 0.5, 0.5], [1, 1, 0, 0]), 0.5)
        self.assertAlmostEqual(tdr.stable_sigmoid(0.0), 0.5, places=12)
        self.assertAlmostEqual(tdr.stable_sigmoid(2.0), 0.8807970779778823, places=12)
        self.assertAlmostEqual(tdr.stable_sigmoid(-2.0), 0.11920292202211755, places=12)

    def test_overlap_cli_exits_nonzero(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            shared = root / "shared.jsonl"
            out_file = root / "out.json"
            _synthetic_corpus(shared, seeds=range(5000, 5020), signal=True)
            rc = tdr.main(
                [
                    "--train-data",
                    str(shared),
                    "--val-data",
                    str(shared),
                    "--out",
                    str(out_file),
                ]
            )
            self.assertNotEqual(rc, 0)
            self.assertFalse(out_file.exists())


if __name__ == "__main__":
    unittest.main()
