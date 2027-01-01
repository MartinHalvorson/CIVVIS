#!/usr/bin/env python3
"""Unit tests for the pure-stdlib city-site, early-prod-queue, and war-go-no-go ranker trainer."""

from __future__ import annotations

import json
import math
from pathlib import Path
import random
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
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


def _synthetic_early_prod_corpus(
    path: Path,
    *,
    seeds: range,
    signal: bool = True,
    rollout_repeats: int = 3,
    rng_seed: int = 777,
) -> None:
    """Write a deterministic synthetic turns 1-60 early-prod-queue corpus."""
    rng = random.Random(rng_seed)
    true_w = [0.0] * tdr.EARLY_PROD_FEATURE_COUNT
    if signal:
        true_w[16] = 1.50   # ix_walls_x_threat strongly positive
        true_w[18] = 1.15   # ix_military_x_threat strongly positive
        true_w[21] = 0.90   # ix_settler_x_safe_early positive
        true_w[24] = -1.25  # ix_settler_x_threat strongly negative
        true_w[31] = -0.80  # ix_turns_x_threat negative

    buckets = (
        ("Unit(settler)", "settler", 2),
        ("Unit(archer)", "military", 3),
        ("Building(walls)", "walls", 4),
        ("District(campus)", "district", 5),
        ("Building(monument)", "building", 6),
        ("Unit(builder)", "civilian", 7),
    )

    with path.open("w", encoding="utf-8") as handle:
        for map_seed in seeds:
            for turn in (12, 34, 52):
                threat = rng.uniform(0.0, 2.0)
                peace_safe = max(0.0, 1.0 - 0.5 * threat)
                candidates = []
                for idx, (item_name, bucket_name, b_idx) in enumerate(buckets):
                    feats = [0.0] * tdr.EARLY_PROD_FEATURE_COUNT
                    feats[0] = 1.0 if idx == 0 else 0.0
                    feats[1] = 1.0 / (1.0 + idx)
                    feats[b_idx] = 1.0
                    turns_to_complete = rng.uniform(0.2, 1.3)
                    feats[14] = turns_to_complete
                    feats[15] = turns_to_complete * 0.8
                    if bucket_name == "walls":
                        feats[16] = threat
                        feats[17] = min(1.0, threat * 0.6)
                    elif bucket_name == "military":
                        feats[8] = 1.0
                        feats[18] = threat
                        feats[19] = threat * 0.5
                    elif bucket_name == "settler":
                        feats[21] = peace_safe
                        feats[24] = threat
                    elif bucket_name == "district":
                        feats[9] = 1.0
                        feats[25] = peace_safe
                    elif bucket_name == "building":
                        feats[27] = 0.5
                    elif bucket_name == "civilian":
                        feats[11] = 1.0
                        feats[29] = peace_safe * 0.8
                    feats[31] = turns_to_complete * threat

                    if signal:
                        linear = sum(w * x for w, x in zip(true_w, feats))
                        repeats = [
                            0.55 + 0.25 * linear + rng.gauss(0.0, 0.05)
                            for _ in range(rollout_repeats)
                        ]
                    else:
                        repeats = [
                            rng.uniform(0.0, 1.0) for _ in range(rollout_repeats)
                        ]
                    mean_p = sum(repeats) / len(repeats)
                    var_p = sum((v - mean_p) ** 2 for v in repeats) / len(repeats)
                    candidates.append(
                        {
                            "item": item_name,
                            "bucket": bucket_name,
                            "role": f"expert_{bucket_name}" if idx == 0 else bucket_name,
                            "heuristic_score": 1.0 if idx == 0 else 0.5 / (1.0 + idx),
                            "scripted_rank": idx,
                            "features": feats,
                            "survived": True,
                            "won": False,
                            "cities_lost_delta": 0,
                            "score_ratio": max(0.0, mean_p),
                            "prod_pt": 42.0,
                            "sci_pt": 28.0,
                            "cities_owned": 3,
                            "end_turn": turn + 40,
                            "payoff": mean_p,
                            "payoff_std": math.sqrt(var_p),
                            "payoff_spread": max(repeats) - min(repeats),
                            "repeat_payoffs": repeats,
                        }
                    )
                record = {
                    "schema": tdr.EARLY_PROD_CORPUS_SCHEMA,
                    "profile": "rhai-5-live",
                    "seed": map_seed,
                    "turn": turn,
                    "city_id": 1,
                    "is_capital": True,
                    "own_cities": 2,
                    "scripted_item": "Unit(settler)",
                    "horizon": 40,
                    "rollout_repeats": rollout_repeats,
                    "feature_names": list(tdr.EARLY_PROD_FEATURE_NAMES),
                    "candidates": candidates,
                }
                handle.write(json.dumps(record) + "\n")


class TrainDecisionRankerTests(unittest.TestCase):
    def test_weighted_gradients_match_loss_slopes(self):
        rows = ((0.0, 1.0, -2.0), (1.0, 2.0, 0.0), (4.0, 0.0, 1.0))
        steps = (
            tdr.ListwiseStep(17, rows, (0.5, 0.5, 0.0), 2.0, True),
            tdr.ListwiseStep(17, rows[1:], (1.0, 0.0), 0.5, False),
        )
        pairs = (
            tdr.PairExample(17, rows[1], 1.0, 2.0, 0.0),
            tdr.PairExample(17, rows[2], 0.0, 0.5, 0.0),
        )
        weights = [-0.4, 0.1, 0.7]
        delta = 1e-5
        for objective, data in (
            (tdr._plackett_luce_loss_and_grad, steps),
            (tdr._pairwise_loss_and_grad, pairs),
        ):
            _, gradient = objective(weights, data, 0.1)
            self.assertEqual(len(gradient), len(weights))
            for k, value in enumerate(gradient):
                left, right = weights.copy(), weights.copy()
                left[k] -= delta
                right[k] += delta
                slope = (objective(right, data, 0.1)[0] - objective(left, data, 0.1)[0]) / (2 * delta)
                self.assertAlmostEqual(value, slope, places=8)

    def test_reuse_logits_only_for_the_remaining_candidates(self):
        rows = ((0.5, 2.0), (-1.0, 3.0), (0.0, -1.0), (4.0, 1.0))
        steps = (
            tdr.ListwiseStep(17, rows, (0.5, 0.5, 0.0, 0.0), 2.0, True),
            tdr.ListwiseStep(17, rows[1:], (1.0, 0.0, 0.0), 1.0, False),
            tdr.ListwiseStep(17, rows[2:], (1.0, 0.0), 0.5, False),
        )
        # The last pair can also belong to another decision on the same seed.
        changed = tdr.ListwiseStep(17, (rows[2], rows[0]), (1.0, 0.0), 0.5, False)
        for sequence, dots in ((steps, 4), (steps[:2] + (changed,), 6)):
            for weights in ((0.1, -2.5), (-0.75, 0.25)):
                with patch.object(tdr, "_dot", wraps=tdr._dot) as score:
                    loss, grad = tdr._plackett_luce_loss_and_grad(weights, sequence, 0.0)
                self.assertEqual(score.call_count, dots)
                # Independently scored stages have the same weighted objective.
                single = [tdr._plackett_luce_loss_and_grad(weights, (s,), 0.0)
                          for s in sequence]
                total = sum(s.weight for s in sequence)
                expected_loss = sum(s.weight * loss_i for s, (loss_i, _) in zip(sequence, single))
                self.assertAlmostEqual(loss, expected_loss / total)
                for k, value in enumerate(grad):
                    expected = sum(s.weight * g[k] for s, (_, g) in zip(sequence, single))
                    self.assertAlmostEqual(value, expected / total)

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

    def test_early_prod_queue_recovers_signal_tracks_repeats_and_rejects_noise(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            train_file = root / "prod_train.jsonl"
            val_file = root / "prod_val.jsonl"
            out_a = root / "prod_ranker_a.json"
            out_b = root / "prod_ranker_b.json"
            _synthetic_early_prod_corpus(
                train_file, seeds=range(11000, 11060), signal=True, rollout_repeats=3, rng_seed=21
            )
            _synthetic_early_prod_corpus(
                val_file, seeds=range(12000, 12030), signal=True, rollout_repeats=3, rng_seed=22
            )

            argv_base = [
                "--domain",
                "early-prod-queue",
                "--objective",
                "listwise",
                "--train-data",
                str(train_file),
                "--val-data",
                str(val_file),
                "--min-margin",
                "0.10",
                "--seed",
                "7",
            ]
            self.assertEqual(tdr.main([*argv_base, "--out", str(out_a)]), 0)
            self.assertEqual(tdr.main([*argv_base, "--out", str(out_b)]), 0)
            self.assertEqual(
                out_a.read_text(encoding="utf-8"),
                out_b.read_text(encoding="utf-8"),
                "early-prod-queue listwise training must be bit-for-bit deterministic",
            )

            artifact = json.loads(out_a.read_text(encoding="utf-8"))
            self.assertEqual(artifact["schema"], tdr.EARLY_PROD_SCHEMA_V2)
            self.assertEqual(tuple(artifact["feature_names"]), tdr.EARLY_PROD_FEATURE_NAMES)
            self.assertEqual(len(artifact["weights"]), tdr.EARLY_PROD_FEATURE_COUNT)
            self.assertTrue(artifact["training"]["gate_pass"])
            self.assertEqual(artifact["horizon_turns"], 40, "the corpus's own horizon")
            self.assertEqual(artifact["training"]["corpus_stats"]["train"]["rollout_repeats"], 3)
            self.assertGreater(
                artifact["training"]["corpus_stats"]["train"]["mean_candidate_payoff_std"], 0.0
            )
            w = artifact["weights"]
            self.assertGreater(w[16], 0.3)   # ix_walls_x_threat positive
            self.assertGreater(w[18], 0.2)   # ix_military_x_threat positive
            self.assertLess(w[24], -0.3)     # ix_settler_x_threat negative

            # Pairwise v1 objective is disallowed on early-prod-queue.
            rc_v1 = tdr.main(
                [
                    "--domain",
                    "early-prod-queue",
                    "--objective",
                    "pairwise",
                    "--train-data",
                    str(train_file),
                    "--val-data",
                    str(val_file),
                    "--out",
                    str(root / "bad_v1.json"),
                ]
            )
            self.assertNotEqual(rc_v1, 0)

            # Pure noise early-prod corpus fails closed.
            noise_tr = root / "prod_noise_tr.jsonl"
            noise_va = root / "prod_noise_va.jsonl"
            refused = root / "prod_refused.json"
            _synthetic_early_prod_corpus(
                noise_tr, seeds=range(13000, 13040), signal=False, rollout_repeats=1, rng_seed=31
            )
            _synthetic_early_prod_corpus(
                noise_va, seeds=range(14000, 14020), signal=False, rollout_repeats=1, rng_seed=32
            )
            self.assertNotEqual(
                tdr.main(
                    [
                        "--domain",
                        "early-prod-queue",
                        "--train-data",
                        str(noise_tr),
                        "--val-data",
                        str(noise_va),
                        "--out",
                        str(refused),
                    ]
                ),
                0,
            )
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

    def test_mid_late_production_keeps_the_expert_on_a_tie_or_small_margin(self):
        model = tdr.RankerModel(
            domain="mid-late-prod-queue", schema=tdr.MID_LATE_PROD_SCHEMA_V2,
            feature_names=("value",), feature_means=(0.0,), feature_stds=(1.0,),
            weights=(1.0,), bias=0.0, temperature=1.0, min_margin=0.2,
        )
        for score in (-1.0, 0.0, 0.1):
            self.assertIsNone(model.rank_candidates([[0.0], [score]]).override_index)
        self.assertEqual(model.rank_candidates([[0.0], [1.0]]).override_index, 1)

    def test_mid_late_prod_queue_trains_and_persists_horizon(self):
        rng = random.Random(987)
        true_w = [0.0] * tdr.MID_LATE_PROD_FEATURE_COUNT
        true_w[15] = 1.6  # ix_space_x_late_turn
        true_w[18] = 1.1  # ix_spy_x_rival_space_threat
        true_w[27] = -0.9  # ix_turns_x_urgency

        def write_corpus(path: Path, seeds: range, signal: bool) -> None:
            with path.open("w", encoding="utf-8") as handle:
                for map_seed in seeds:
                    for turn in (85, 130):
                        candidates = []
                        for idx in range(5):
                            feats = [
                                rng.uniform(-1.0, 1.0)
                                for _ in range(tdr.MID_LATE_PROD_FEATURE_COUNT)
                            ]
                            feats[0] = 1.0 if idx == 0 else 0.0
                            feats[1] = 1.0 / (1.0 + idx)
                            if signal:
                                linear = sum(w * x for w, x in zip(true_w, feats))
                                payoff = 0.5 + 0.25 * linear + rng.gauss(0.0, 0.04)
                            else:
                                payoff = rng.uniform(0.0, 1.0)
                            candidates.append(
                                {
                                    "item": f"item_{idx}",
                                    "role": "expert_building:university"
                                    if idx == 0
                                    else f"cand_{idx}",
                                    "heuristic_score": 1.0 if idx == 0 else 0.5 / (1 + idx),
                                    "features": feats,
                                    "survived": True,
                                    "payoff": payoff,
                                }
                            )
                        record = {
                            "schema": tdr.MID_LATE_PROD_CORPUS_SCHEMA,
                            "profile": "deity-6p-science",
                            "seed": map_seed,
                            "turn": turn,
                            "city_id": 10 + (turn % 3),
                            "own_cities": 7,
                            "horizon": 25,
                            "feature_names": list(tdr.MID_LATE_PROD_FEATURE_NAMES),
                            "candidates": candidates,
                        }
                        handle.write(json.dumps(record) + "\n")

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            tr = root / "mid_late_tr.jsonl"
            va = root / "mid_late_va.jsonl"
            out = root / "mid_late_ranker.json"
            write_corpus(tr, range(20000, 20045), signal=True)
            write_corpus(va, range(21000, 21020), signal=True)
            rc = tdr.main(
                [
                    "--domain",
                    "mid-late-prod-queue",
                    "--train-data",
                    str(tr),
                    "--val-data",
                    str(va),
                    "--out",
                    str(out),
                ]
            )
            self.assertEqual(rc, 0)
            artifact = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(artifact["schema"], tdr.MID_LATE_PROD_SCHEMA_V2)
            self.assertEqual(
                artifact["feature_names"], list(tdr.MID_LATE_PROD_FEATURE_NAMES)
            )
            self.assertEqual(artifact["min_margin"], tdr.DEFAULT_MIN_MARGIN)
            self.assertNotIn("min_probability", artifact)
            self.assertEqual(artifact["horizon_turns"], 25)
            self.assertGreater(artifact["weights"][15], 0.3)

    def test_peace_timing_trains_and_validates_disjoint_split(self):
        rng = random.Random(2026)
        true_w = [0.0] * tdr.PEACE_TIMING_FEATURE_COUNT
        true_w[0] = -1.2  # baseline preference for finishing active war unless conditions warrant peace
        true_w[18] = 1.5  # ix_peaceful_lane_x_stall favors peace
        true_w[19] = 1.2  # ix_outgunned_or_multifront favors peace
        true_w[7] = -1.6  # target_damaged_city_prox favors continuing active siege

        def write_corpus(path: Path, seeds: range) -> None:
            with path.open("w", encoding="utf-8") as handle:
                for map_seed in seeds:
                    for turn in (65, 110):
                        cont_feats = [0.0] * tdr.PEACE_TIMING_FEATURE_COUNT
                        cont_feats[1] = 1.0
                        peace_feats = [
                            rng.uniform(-0.8, 0.8)
                            for _ in range(tdr.PEACE_TIMING_FEATURE_COUNT)
                        ]
                        peace_feats[0] = 1.0
                        peace_feats[1] = 0.0
                        peace_feats[7] = rng.uniform(0.0, 1.0)
                        peace_feats[18] = rng.uniform(0.0, 1.5)
                        peace_feats[19] = rng.uniform(0.0, 1.5)
                        cont_payoff = 0.55 + rng.gauss(0.0, 0.04)
                        linear = sum(w * x for w, x in zip(true_w, peace_feats))
                        peace_payoff = 0.55 + 0.28 * linear + rng.gauss(0.0, 0.04)
                        record = {
                            "schema": tdr.PEACE_TIMING_CORPUS_SCHEMA,
                            "profile": "rhai-5-live",
                            "seed": map_seed,
                            "turn": turn,
                            "own_cities": 5,
                            "scripted_target": 1,
                            "horizon": 40,
                            "feature_names": list(tdr.PEACE_TIMING_FEATURE_NAMES),
                            "candidates": [
                                {
                                    "action": "continue_war:1",
                                    "target_pid": 1,
                                    "role": "expert_continue",
                                    "heuristic_score": 1.0,
                                    "features": cont_feats,
                                    "survived": True,
                                    "payoff": cont_payoff,
                                },
                                {
                                    "action": "make_peace:1",
                                    "target_pid": 1,
                                    "role": "peace_offer",
                                    "heuristic_score": 0.0,
                                    "features": peace_feats,
                                    "survived": True,
                                    "payoff": peace_payoff,
                                },
                            ],
                        }
                        handle.write(json.dumps(record) + "\n")

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            tr = root / "peace_tr.jsonl"
            va = root / "peace_va.jsonl"
            out = root / "peace_ranker.json"
            write_corpus(tr, range(30000, 30055))
            write_corpus(va, range(31000, 31025))
            rc = tdr.main(
                [
                    "--domain",
                    "peace-timing",
                    "--train-data",
                    str(tr),
                    "--val-data",
                    str(va),
                    "--out",
                    str(out),
                ]
            )
            self.assertEqual(rc, 0)
            artifact = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(artifact["schema"], tdr.PEACE_TIMING_SCHEMA_V2)
            self.assertEqual(
                artifact["feature_names"], list(tdr.PEACE_TIMING_FEATURE_NAMES)
            )
            self.assertGreater(artifact["weights"][18], 0.25)
            self.assertLess(artifact["weights"][7], -0.20)

    def test_dagger_dedup_round_weights_and_oof_margin_tuning(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            r0 = root / "round0.jsonl"
            r1 = root / "round1.jsonl"
            val = root / "val.jsonl"
            out_tuned = root / "tuned_ranker.json"

            _synthetic_city_corpus(r0, seeds=range(40000, 40030), signal=True, rng_seed=41)
            # Round 1 replays the same seeds: Turn-1 rows are identical pre-override
            # states while Turn-25 rows diverge after a DAgger intervention.
            r0_lines = r0.read_text(encoding="utf-8").splitlines()
            r1_lines: list[str] = []
            for line in r0_lines:
                row = json.loads(line)
                if row["turn"] == 25:
                    row["candidates"][1]["features"][1] += 0.25
                    row["candidates"][1]["payoff"] += 0.08
                r1_lines.append(json.dumps(row))
            r1.write_text("\n".join(r1_lines) + "\n", encoding="utf-8")
            _synthetic_city_corpus(val, seeds=range(41000, 41016), signal=True, rng_seed=42)

            raw_loaded = tdr.load_corpus([r0, r1], domain="city-site")
            dedup_loaded = tdr.load_corpus(
                [r0, r1],
                domain="city-site",
                round_weights=(0.6, 1.0),
                dedup_dagger=True,
            )
            # 30 seeds * 2 turns = 60 per file (120 raw); Turn-1 duplicates (30) collapse -> 90.
            self.assertEqual(len(raw_loaded), 120)
            self.assertEqual(len(dedup_loaded), 90)
            turn1_rows = [d for d in dedup_loaded if d.turn == 1]
            self.assertEqual(len(turn1_rows), 30)
            # Latest round's sample_weight (1.0) wins on identical repeats.
            self.assertTrue(all(d.sample_weight == 1.0 and d.round_index == 1 for d in turn1_rows))
            round0_turn25 = [d for d in dedup_loaded if d.turn == 25 and d.round_index == 0]
            round1_turn25 = [d for d in dedup_loaded if d.turn == 25 and d.round_index == 1]
            self.assertEqual(len(round0_turn25), 30)
            self.assertEqual(len(round1_turn25), 30)
            self.assertTrue(all(abs(d.sample_weight - 0.6) < 1e-12 for d in round0_turn25))

            rc = tdr.main(
                [
                    "--domain",
                    "city-site",
                    "--train-data",
                    str(r0),
                    str(r1),
                    "--val-data",
                    str(val),
                    "--round-weights",
                    "0.6,1.0",
                    "--dedup-dagger",
                    "--tune-margin",
                    "--out",
                    str(out_tuned),
                ]
            )
            self.assertEqual(rc, 0)
            artifact = json.loads(out_tuned.read_text(encoding="utf-8"))
            self.assertTrue(artifact["training"]["gate_pass"])
            self.assertTrue(artifact["training"]["tune_margin"])
            self.assertIn("margin_oof_grid", artifact["training"])
            self.assertIn(artifact["min_margin"], tdr.DEFAULT_MARGIN_GRID)

    def test_diagnostic_round_and_missing_or_stale_evaluation(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            dest = work / "ranker.json"
            report = work / "unseen_eval.json"
            opts = dict(corpus_bin="decision_corpus", work_dir=work, out_path=dest,
                        domain="city-site", profile="rhai-5-live", train_span=(100, 8),
                        val_span=(200, 4), dagger_betas=(1.0,), allow_nonimproving=True,
                        min_coverage=1.0, tune_margin=False, l2_grid=(0.05,))

            def run(cmd, check=False):
                if cmd[1] == "collect":
                    first = int(cmd[cmd.index("--start-seed") + 1])
                    n = int(cmd[cmd.index("--games") + 1])
                    _synthetic_city_corpus(Path(cmd[cmd.index("--out") + 1]), seeds=range(first, first + n))
                # A process can accept an unknown option and write no report.
                return type("Result", (), {"returncode": 0})()

            summary = tdr.run_dagger_rounds(**opts, runner=run)
            self.assertFalse(summary["rounds"][0]["gate_pass"])
            self.assertIsNone(summary["promoted_round"])
            self.assertEqual(summary["diagnostic_round"], 0)
            self.assertIsNone(summary["best_val_gated_lift"])
            json.dumps(summary, allow_nan=False)
            report.write_text('{"start_seed": 300, "games": 2}')
            dest.write_text("previous export")
            with self.assertRaisesRegex(tdr.RankerTrainError, "eval"):
                tdr.run_dagger_rounds(**opts, runner=run, eval_span=(300, 2))
            self.assertEqual(dest.read_text(), "previous export")

            def mismatched(cmd, check=False):
                if cmd[1] == "eval":
                    Path(cmd[cmd.index("--json") + 1]).write_text('{"start_seed": 100, "games": 2}')
                return run(cmd, check=check)

            with self.assertRaisesRegex(tdr.RankerTrainError, "seeds"):
                tdr.run_dagger_rounds(**opts, runner=mismatched, eval_span=(300, 2))
            self.assertEqual(dest.read_text(), "previous export")

    def test_run_dagger_rounds_orchestrates_multi_round_rollouts_and_blocks_seed_leakage(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            work = root / "dagger_work"
            out = root / "best_dagger.json"
            fake_bin = root / "fake_decision_corpus"

            # Seed overlap between train, val, or eval must fail closed before running any command.
            calls: list[list[str]] = []

            def never_called(cmd, check=False):
                calls.append(list(cmd))
                raise AssertionError("runner must not be called when seed spans overlap")

            with self.assertRaises(tdr.RankerTrainError):
                tdr.run_dagger_rounds(
                    corpus_bin=fake_bin,
                    work_dir=work,
                    out_path=out,
                    domain="city-site",
                    profile="rhai-5-live",
                    train_span=(100, 20),
                    val_span=(115, 10),
                    runner=never_called,
                )
            with self.assertRaises(tdr.RankerTrainError):
                tdr.run_dagger_rounds(
                    corpus_bin=fake_bin,
                    work_dir=work,
                    out_path=out,
                    domain="city-site",
                    profile="rhai-5-live",
                    train_span=(100, 20),
                    val_span=(200, 10),
                    eval_span=(205, 10),
                    runner=never_called,
                )
            self.assertEqual(calls, [])

            class FakeResult:
                returncode = 0

            def fake_runner(cmd, check=False):
                argv = list(cmd)
                calls.append(argv)
                sub = argv[1]
                out_idx = argv.index("--json" if sub == "eval" else "--out") + 1
                dest = Path(argv[out_idx])
                if sub == "collect":
                    start = int(argv[argv.index("--start-seed") + 1])
                    games = int(argv[argv.index("--games") + 1])
                    has_ranker = "--city-ranker" in argv
                    _synthetic_city_corpus(
                        dest,
                        seeds=range(start, start + games),
                        signal=True,
                        rng_seed=91 if not has_ranker else 92 + len(calls),
                    )
                    if has_ranker:
                        # Keep Turn 1 identical to test cross-round DAgger deduplication.
                        r0_path = work / "train_round_0.jsonl"
                        t1_by_seed = {
                            row["seed"]: row
                            for row in (
                                json.loads(l)
                                for l in r0_path.read_text(encoding="utf-8").splitlines()
                            )
                            if row["turn"] == 1
                        }
                        merged_lines: list[str] = []
                        for line in dest.read_text(encoding="utf-8").splitlines():
                            row = json.loads(line)
                            if row["turn"] == 1 and row["seed"] in t1_by_seed:
                                merged_lines.append(json.dumps(t1_by_seed[row["seed"]]))
                            else:
                                merged_lines.append(line)
                        dest.write_text("\n".join(merged_lines) + "\n", encoding="utf-8")
                elif sub == "eval":
                    dest.write_text(json.dumps({"games": 12, "start_seed": 52000, "paired_score_lift": 0.04}) + "\n", encoding="utf-8")
                return FakeResult()

            summary = tdr.run_dagger_rounds(
                corpus_bin=fake_bin,
                work_dir=work,
                out_path=out,
                domain="city-site",
                profile="rhai-5-live",
                train_span=(50000, 32),
                val_span=(51000, 16),
                eval_span=(52000, 12),
                dagger_betas=(1.0, 0.5, 0.25),
                round_decay=0.75,
                jobs=6,
                tune_margin=True,
                runner=fake_runner,
            )
            # 1 val collect + 3 DAgger train collects + 1 unseen eval = 5 invocations.
            self.assertEqual(len(calls), 5)
            self.assertNotIn("--city-ranker", calls[0])  # val collect is pure expert
            self.assertNotIn("--city-ranker", calls[1])  # round 0 beta=1.0 is pure expert
            self.assertIn("--city-ranker", calls[2])     # round 1 beta=0.5 attaches round 0 ranker
            self.assertIn("0.5", calls[2])
            self.assertIn("--city-ranker", calls[3])     # round 2 beta=0.25 attaches promoted ranker
            self.assertEqual(calls[4][1], "eval")
            self.assertNotIn("--out", calls[4])
            self.assertEqual(json.loads(Path(summary["unseen_eval_report"]).read_text())["games"], 12)
            self.assertTrue(out.is_file())
            self.assertTrue((work / "dagger_summary.json").is_file())
            self.assertEqual(len(summary["rounds"]), 3)
            # Round 1 deduplicated all 32 identical Turn-1 states.
            self.assertEqual(summary["rounds"][1]["raw_decisions"] - summary["rounds"][1]["deduped_decisions"], 32)
            self.assertIsNotNone(summary["promoted_round"])


if __name__ == "__main__":
    unittest.main()
