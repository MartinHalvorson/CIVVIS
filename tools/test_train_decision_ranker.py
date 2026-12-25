#!/usr/bin/env python3
"""Unit tests for the pure-stdlib city-site and war-go-no-go decision ranker trainer."""

from __future__ import annotations

import json
import math
from pathlib import Path
import random
import tempfile
import unittest

import train_decision_ranker as tdr


def _synthetic_city_corpus(
    path: Path,
    *,
    seeds: range,
    signal: bool = True,
    rng_seed: int = 123,
) -> None:
    """Write a deterministic synthetic city-site corpus with known causal weights."""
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
                    heuristic = rng.uniform(50.0, 110.0)
                    feats[0] = heuristic / 100.0
                    if signal:
                        linear = sum(w * x for w, x in zip(true_w, feats))
                        payoff = 0.5 + 0.25 * linear + rng.gauss(0.0, 0.05)
                    else:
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
                    "schema": tdr.CITY_SITE_CORPUS_SCHEMA,
                    "profile": "deity-duel-domination",
                    "seed": map_seed,
                    "turn": turn,
                    "settler_uid": 100 + turn,
                    "settler_pos": [0, 0],
                    "own_cities": 0 if turn == 1 else 2,
                    "horizon": 40,
                    "feature_names": list(tdr.CITY_SITE_FEATURE_NAMES),
                    "candidates": candidates,
                }
                handle.write(json.dumps(record) + "\n")


def _synthetic_war_corpus(
    path: Path,
    *,
    seeds: range,
    signal: bool = True,
    rng_seed: int = 321,
) -> None:
    """Write a deterministic synthetic war-go-no-go corpus with known causal weights."""
    rng = random.Random(rng_seed)
    true_w = [0.0] * tdr.WAR_FEATURE_COUNT
    if signal:
        true_w[0] = -0.35  # baseline reluctance against blind war
        true_w[2] = 1.35   # ln_power_ratio strongly positive
        true_w[4] = 0.75   # nearest_city_proximity positive
        true_w[8] = -0.95  # target_wall_tier negative
        true_w[11] = -1.10 # own_active_major_wars negative

    with path.open("w", encoding="utf-8") as handle:
        for map_seed in seeds:
            for turn in (40, 75):
                # Candidate 0 = scripted peace; candidates 1..3 = declare on rival 1..3.
                peace_feats = [0.0] * tdr.WAR_FEATURE_COUNT
                peace_feats[1] = 1.0
                peace_payoff = 0.55 + rng.gauss(0.0, 0.04) if signal else rng.uniform(0.0, 1.0)
                candidates = [
                    {
                        "action": "peace",
                        "target_pid": None,
                        "role": "expert_peace",
                        "heuristic_score": 1.0,
                        "features": peace_feats,
                        "survived": True,
                        "won": False,
                        "cities_captured_delta": 0,
                        "cities_lost_delta": 0,
                        "score_ratio": 0.6,
                        "prod_pt": 55.0,
                        "sci_pt": 40.0,
                        "cities_owned": 4,
                        "end_turn": turn + 40,
                        "payoff": peace_payoff,
                    }
                ]
                for tid in (1, 2, 3):
                    feats = [rng.uniform(-0.8, 0.8) for _ in range(tdr.WAR_FEATURE_COUNT)]
                    feats[0] = 1.0
                    feats[1] = 0.0
                    feats[4] = rng.uniform(0.1, 1.0)
                    feats[8] = rng.choice([0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0])
                    feats[11] = rng.choice([0.0, 1.0 / 3.0, 2.0 / 3.0])
                    if signal:
                        linear = sum(w * x for w, x in zip(true_w, feats))
                        payoff = 0.55 + 0.25 * linear + rng.gauss(0.0, 0.04)
                    else:
                        payoff = rng.uniform(0.0, 1.0)
                    candidates.append(
                        {
                            "action": f"declare:{tid}",
                            "target_pid": tid,
                            "role": "rival_target",
                            "heuristic_score": 0.0,
                            "features": feats,
                            "survived": True,
                            "won": False,
                            "cities_captured_delta": 1 if payoff > 0.7 else 0,
                            "cities_lost_delta": 0,
                            "score_ratio": max(0.0, payoff),
                            "prod_pt": 55.0,
                            "sci_pt": 40.0,
                            "cities_owned": 4,
                            "end_turn": turn + 40,
                            "payoff": payoff,
                        }
                    )
                record = {
                    "schema": tdr.WAR_DECISION_CORPUS_SCHEMA,
                    "profile": "rhai-5-live",
                    "seed": map_seed,
                    "turn": turn,
                    "own_cities": 4,
                    "scripted_target": None,
                    "horizon": 40,
                    "feature_names": list(tdr.WAR_FEATURE_NAMES),
                    "candidates": candidates,
                }
                handle.write(json.dumps(record) + "\n")


class TrainDecisionRankerTests(unittest.TestCase):
    def test_disjoint_seed_split_never_leaks_and_rejects_overlap(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            corpus = root / "corpus.jsonl"
            _synthetic_city_corpus(corpus, seeds=range(100, 130), signal=True)
            decisions = tdr.load_corpus([corpus])
            train, val = tdr.split_by_seed(decisions, 0.25)
            train_seeds = {d.seed for d in train}
            val_seeds = {d.seed for d in val}
            self.assertTrue(train_seeds)
            self.assertTrue(val_seeds)
            self.assertTrue(train_seeds.isdisjoint(val_seeds))
            tdr.check_disjoint_seeds(train, val)

            with self.assertRaises(tdr.RankerTrainError):
                tdr.check_disjoint_seeds(train, train[:1])

    def test_v2_listwise_recovers_signal_beats_baselines_and_is_deterministic(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            train_file = root / "train.jsonl"
            val_file = root / "val.jsonl"
            out_a = root / "ranker_a.json"
            out_b = root / "ranker_b.json"
            _synthetic_city_corpus(train_file, seeds=range(1000, 1060), signal=True, rng_seed=1)
            _synthetic_city_corpus(val_file, seeds=range(2000, 2030), signal=True, rng_seed=2)

            argv_base = [
                "--domain",
                "city-site",
                "--objective",
                "listwise",
                "--train-data",
                str(train_file),
                "--val-data",
                str(val_file),
                "--min-margin",
                "0.12",
                "--seed",
                "7",
            ]
            rc_a = tdr.main([*argv_base, "--out", str(out_a)])
            rc_b = tdr.main([*argv_base, "--out", str(out_b)])
            self.assertEqual(rc_a, 0)
            self.assertEqual(rc_b, 0)
            text_a = out_a.read_text(encoding="utf-8")
            text_b = out_b.read_text(encoding="utf-8")
            self.assertEqual(text_a, text_b, "listwise training must be bit-for-bit deterministic")

            artifact = json.loads(text_a)
            self.assertEqual(artifact["schema"], tdr.CITY_SITE_SCHEMA_V2)
            self.assertEqual(tuple(artifact["feature_names"]), tdr.CITY_SITE_FEATURE_NAMES)
            self.assertEqual(len(artifact["weights"]), tdr.FEATURE_COUNT)
            self.assertAlmostEqual(artifact["min_margin"], 0.12)
            self.assertNotIn("min_probability", artifact)
            self.assertGreater(artifact["temperature"], 0.0)
            self.assertTrue(artifact["training"]["gate_pass"])

            vp = artifact["training"]["val_pairwise"]
            vl = artifact["training"]["val_listwise"]
            vd = artifact["training"]["val_decisions"]
            self.assertLess(vp["bce"], math.log(2.0) - 0.1)
            self.assertLess(vl["top1_nll"], vl["uniform_top1_nll"] - 0.3)
            self.assertGreater(vp["auc"], 0.85)
            self.assertGreater(vd["gated_lift_vs_expert"], 0.05)

            weights = artifact["weights"]
            self.assertGreater(weights[1], 0.5)   # horizon_payoff
            self.assertGreater(weights[9], 0.2)   # on_hills
            self.assertLess(weights[19], -0.4)    # foreign_border_pressure
            self.assertLess(weights[21], -0.3)    # visible_hostile_threat

    def test_v1_pairwise_backward_compatibility(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            train_file = root / "train.jsonl"
            val_file = root / "val.jsonl"
            out_v1 = root / "ranker_v1.json"
            _synthetic_city_corpus(train_file, seeds=range(1100, 1150), signal=True, rng_seed=3)
            _synthetic_city_corpus(val_file, seeds=range(2100, 2125), signal=True, rng_seed=4)

            rc = tdr.main(
                [
                    "--objective",
                    "pairwise",
                    "--train-data",
                    str(train_file),
                    "--val-data",
                    str(val_file),
                    "--min-probability",
                    "0.60",
                    "--out",
                    str(out_v1),
                ]
            )
            self.assertEqual(rc, 0)
            artifact = json.loads(out_v1.read_text(encoding="utf-8"))
            self.assertEqual(artifact["schema"], tdr.CITY_SITE_SCHEMA_V1)
            self.assertAlmostEqual(artifact["min_probability"], 0.60)
            self.assertTrue(artifact["training"]["gate_pass"])

    def test_listwise_softmax_parity_with_rust_reference_and_pool_stability(self):
        # Exact parity reference matching `listwise_v2_schema_and_softmax_margin_match_python_reference`
        # in `src/ai/decision_ranker.rs`.
        weights = [0.0] * tdr.FEATURE_COUNT
        weights[1] = 1.0
        model_v2 = tdr.RankerModel(
            domain="city-site",
            schema=tdr.CITY_SITE_SCHEMA_V2,
            feature_names=tdr.CITY_SITE_FEATURE_NAMES,
            feature_means=(0.0,) * tdr.FEATURE_COUNT,
            feature_stds=(1.0,) * tdr.FEATURE_COUNT,
            weights=tuple(weights),
            bias=0.0,
            temperature=1.2,
            min_margin=0.25,
        )

        def row(v1: float) -> list[float]:
            vals = [0.0] * tdr.FEATURE_COUNT
            vals[1] = v1
            return vals

        out = model_v2.rank_candidates([row(0.0), row(1.2), row(0.4), row(-0.3)], 0)
        self.assertEqual(out.best_index, 1)
        self.assertEqual(out.best_sibling, 1)
        self.assertAlmostEqual(out.best_softmax_probability, 0.46129687885898557, places=12)
        self.assertAlmostEqual(out.expert_softmax_probability, 0.16970163800877414, places=12)
        self.assertAlmostEqual(out.softmax_margin, 0.29159524085021143, places=12)
        self.assertEqual(out.override_index, 1)

        # Pool-size stability across K = 2, 4, 8, 16 under null noise siblings.
        weights_pool = [0.0] * tdr.FEATURE_COUNT
        weights_pool[1] = 0.35
        v1 = tdr.RankerModel(
            domain="city-site",
            schema=tdr.CITY_SITE_SCHEMA_V1,
            feature_names=tdr.CITY_SITE_FEATURE_NAMES,
            feature_means=(0.0,) * tdr.FEATURE_COUNT,
            feature_stds=(1.0,) * tdr.FEATURE_COUNT,
            weights=tuple(weights_pool),
            bias=0.0,
            temperature=1.0,
            min_probability=0.56,
        )
        v2 = tdr.RankerModel(
            domain="city-site",
            schema=tdr.CITY_SITE_SCHEMA_V2,
            feature_names=tdr.CITY_SITE_FEATURE_NAMES,
            feature_means=(0.0,) * tdr.FEATURE_COUNT,
            feature_stds=(1.0,) * tdr.FEATURE_COUNT,
            weights=tuple(weights_pool),
            bias=0.0,
            temperature=1.0,
            min_margin=0.14,
        )
        rng = random.Random(20261224)
        trials = 400
        v1_rates: dict[int, float] = {}
        v2_rates: dict[int, float] = {}
        for k in (2, 4, 8, 16):
            v1_hits = 0
            v2_hits = 0
            for _ in range(trials):
                pool = [row(rng.gauss(0.0, 1.0)) for _ in range(k)]
                if v1.rank_candidates(pool, 0).override_index is not None:
                    v1_hits += 1
                if v2.rank_candidates(pool, 0).override_index is not None:
                    v2_hits += 1
            v1_rates[k] = v1_hits / trials
            v2_rates[k] = v2_hits / trials

        # Pairwise max-sibling inflates strongly from K=4 to K=16; listwise does not.
        self.assertGreater(v1_rates[16], v1_rates[4] + 0.15)
        self.assertLessEqual(v2_rates[16], v2_rates[4] + 0.02)

    def test_war_go_no_go_domain_recovers_signal_and_rejects_noise(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            train_file = root / "war_train.jsonl"
            val_file = root / "war_val.jsonl"
            out_file = root / "war_ranker.json"
            _synthetic_war_corpus(train_file, seeds=range(6000, 6060), signal=True, rng_seed=5)
            _synthetic_war_corpus(val_file, seeds=range(7000, 7030), signal=True, rng_seed=6)

            rc = tdr.main(
                [
                    "--domain",
                    "war-go-no-go",
                    "--objective",
                    "listwise",
                    "--train-data",
                    str(train_file),
                    "--val-data",
                    str(val_file),
                    "--min-margin",
                    "0.10",
                    "--out",
                    str(out_file),
                ]
            )
            self.assertEqual(rc, 0)
            artifact = json.loads(out_file.read_text(encoding="utf-8"))
            self.assertEqual(artifact["schema"], tdr.WAR_DECISION_SCHEMA_V2)
            self.assertEqual(tuple(artifact["feature_names"]), tdr.WAR_FEATURE_NAMES)
            self.assertEqual(len(artifact["weights"]), tdr.WAR_FEATURE_COUNT)
            self.assertTrue(artifact["training"]["gate_pass"])
            w = artifact["weights"]
            self.assertGreater(w[2], 0.4)   # ln_power_ratio positive
            self.assertGreater(w[4], 0.1)   # nearest_city_proximity positive
            self.assertLess(w[8], -0.2)     # target_wall_tier negative
            self.assertLess(w[11], -0.2)    # own_active_major_wars negative

            # Pure noise war corpus fails closed.
            noise_tr = root / "war_noise_tr.jsonl"
            noise_va = root / "war_noise_va.jsonl"
            refused = root / "war_refused.json"
            _synthetic_war_corpus(noise_tr, seeds=range(8000, 8040), signal=False, rng_seed=15)
            _synthetic_war_corpus(noise_va, seeds=range(9000, 9020), signal=False, rng_seed=16)
            rc_noise = tdr.main(
                [
                    "--domain",
                    "war-go-no-go",
                    "--train-data",
                    str(noise_tr),
                    "--val-data",
                    str(noise_va),
                    "--out",
                    str(refused),
                ]
            )
            self.assertNotEqual(rc_noise, 0)
            self.assertFalse(refused.exists())

    def test_refuses_to_emit_on_pure_noise_without_diagnostic_flag(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            train_file = root / "noise_train.jsonl"
            val_file = root / "noise_val.jsonl"
            out_file = root / "refused.json"
            _synthetic_city_corpus(train_file, seeds=range(3000, 3040), signal=False, rng_seed=11)
            _synthetic_city_corpus(val_file, seeds=range(4000, 4020), signal=False, rng_seed=22)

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

    def test_exact_roc_auc_sigmoid_and_softmax_properties(self):
        self.assertAlmostEqual(tdr.exact_roc_auc([0.9, 0.8, 0.2, 0.1], [1, 1, 0, 0]), 1.0)
        self.assertAlmostEqual(tdr.exact_roc_auc([0.1, 0.2, 0.8, 0.9], [1, 1, 0, 0]), 0.0)
        self.assertAlmostEqual(tdr.exact_roc_auc([0.5, 0.5, 0.5, 0.5], [1, 1, 0, 0]), 0.5)
        self.assertAlmostEqual(tdr.stable_sigmoid(0.0), 0.5, places=12)
        self.assertAlmostEqual(tdr.stable_sigmoid(2.0), 0.8807970779778823, places=12)
        self.assertAlmostEqual(tdr.stable_sigmoid(-2.0), 0.11920292202211755, places=12)
        probs = tdr.stable_softmax([1000.0, 1000.0, 999.0])
        self.assertAlmostEqual(sum(probs), 1.0, places=12)
        self.assertAlmostEqual(probs[0], probs[1], places=12)
        self.assertGreater(probs[0], probs[2])

    def test_overlap_cli_exits_nonzero(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            shared = root / "shared.jsonl"
            out_file = root / "out.json"
            _synthetic_city_corpus(shared, seeds=range(5000, 5020), signal=True)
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
