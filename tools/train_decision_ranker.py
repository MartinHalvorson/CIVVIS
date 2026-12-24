#!/usr/bin/env python3
"""Pure-stdlib reproducible trainer for the fog-honest city-site decision ranker.

Reads counterfactual Deity trajectory JSONL files emitted by
``decision_corpus collect`` and fits an L2-regularized, temperature-calibrated
pairwise logistic ranker over the 26 fog-honest city-site features defined in
``src/ai/decision_ranker.rs``.

Guarantees:
- Zero external ML dependencies (Python standard library only).
- Strict disjoint seed train/validation split: either explicit ``--train-data``
  + ``--val-data`` (failing closed on ANY shared seed) or deterministic
  seed-hash splitting (never splitting decisions from the same seed).
- Feature standardization ``(mean, std)`` and L2 hyperparameter + temperature
  calibration are fitted strictly on the training split (via inner seed-grouped
  cross-validation), never peeking at held-out validation seeds.
- Reports held-out BCE, Brier score, exact ROC-AUC, pairwise ranking accuracy,
  top-1 mean payoff / regret, and abstention-gated override lift against BOTH
  the constant baseline (0.50) and the shipped scripted heuristic baseline.
- Fails closed (exits non-zero without writing weights) unless held-out
  validation beats the constant baseline on BCE, Brier, and AUC, and clears
  non-negative pairwise ranking accuracy / gated lift (override only for
  diagnostics via ``--allow-nonimproving``).

Example::

    python3 tools/train_decision_ranker.py \
        --data /tmp/deity-corpus.jsonl \
        --out /tmp/city_site_ranker.json \
        --val-fraction 0.25 --min-probability 0.60
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
import math
from pathlib import Path
import random
import sys
from typing import Iterable, Sequence

SCHEMA = "civvis-city-site-ranker-v1"
CORPUS_SCHEMA = "civvis-city-site-corpus-v1"

FEATURE_NAMES: tuple[str, ...] = (
    "heuristic_score",
    "horizon_payoff",
    "center_food",
    "center_prod",
    "ring1_top3_food",
    "ring1_top3_prod",
    "ring2_top6_yield",
    "fresh_water",
    "is_coastal",
    "on_hills",
    "river_edges",
    "rough_ring1_share",
    "shield_ring1_share",
    "best_campus_adj",
    "best_iz_adj",
    "luxury_resources",
    "strategic_bonus_resources",
    "walk_turns",
    "own_city_dist",
    "foreign_border_pressure",
    "rival_city_proximity",
    "visible_hostile_threat",
    "loyalty_balance",
    "ix_capital_walk",
    "ix_border_exposed",
    "ix_early_growth",
)
FEATURE_COUNT = len(FEATURE_NAMES)
HEURISTIC_INDEX = 0
EPSILON = 1e-12
U64_MASK = (1 << 64) - 1
DEFAULT_L2_GRID = (0.05, 0.2, 0.5, 1.5, 5.0, 15.0)
DEFAULT_MIN_PAYOFF_GAP = 0.005
DEFAULT_MIN_PROBABILITY = 0.60
MIN_VAL_AUC = 0.53
MIN_VAL_COVERAGE = 0.05
MIN_BCE_IMPROVEMENT = 1e-3
MIN_BRIER_IMPROVEMENT = 5e-4


class RankerTrainError(ValueError):
    """Raised on malformed input, seed overlap, or failed validation gate."""


@dataclass(frozen=True)
class Candidate:
    pos: tuple[int, int]
    role: str
    heuristic_score: float
    walk_turns: float
    features: tuple[float, ...]
    payoff: float
    survived: bool
    city_survived: bool


@dataclass(frozen=True)
class Decision:
    profile: str
    seed: int
    turn: int
    settler_uid: int
    own_cities: int
    candidates: tuple[Candidate, ...]


@dataclass(frozen=True)
class PairExample:
    seed: int
    diff: tuple[float, ...]
    label: float  # 1.0 if left > right else 0.0
    weight: float
    heuristic_diff: float


@dataclass(frozen=True)
class RankerModel:
    feature_means: tuple[float, ...]
    feature_stds: tuple[float, ...]
    weights: tuple[float, ...]
    bias: float
    temperature: float
    min_probability: float

    def score(self, features: Sequence[float]) -> float:
        if len(features) != FEATURE_COUNT:
            raise RankerTrainError(
                f"expected {FEATURE_COUNT} features, got {len(features)}"
            )
        total = self.bias
        for value, mean, std, weight in zip(
            features, self.feature_means, self.feature_stds, self.weights
        ):
            total += weight * ((value - mean) / std)
        if not math.isfinite(total):
            raise RankerTrainError("non-finite ranker score")
        return total

    def pairwise_prob(
        self, left: Sequence[float], right: Sequence[float]
    ) -> float:
        margin = (self.score(left) - self.score(right)) / self.temperature
        return stable_sigmoid(margin)


def stable_sigmoid(value: float) -> float:
    if not math.isfinite(value):
        return 0.5
    if value >= 0.0:
        if value > 60.0:
            return 1.0
        return 1.0 / (1.0 + math.exp(-value))
    if value < -60.0:
        return 0.0
    exp_v = math.exp(value)
    return exp_v / (1.0 + exp_v)


def stable_seed_bucket(seed: int) -> float:
    """Deterministic splitmix64 bucket in [0, 1) keyed solely by map seed."""
    value = ((seed & U64_MASK) * 0x9E3779B97F4A7C15) & U64_MASK
    value ^= value >> 29
    value = (value * 0xBF58476D1CE4E5B9) & U64_MASK
    value ^= value >> 32
    return (value % 10000) / 10000.0


def load_corpus(paths: Sequence[str | Path]) -> tuple[Decision, ...]:
    decisions: list[Decision] = []
    for raw_path in paths:
        path = Path(raw_path)
        if not path.is_file():
            raise RankerTrainError(f"corpus file not found: {path}")
        with path.open("r", encoding="utf-8") as handle:
            for line_no, line in enumerate(handle, start=1):
                text = line.strip()
                if not text:
                    continue
                try:
                    row = json.loads(text)
                except json.JSONDecodeError as exc:
                    raise RankerTrainError(
                        f"{path}:{line_no}: invalid JSON: {exc}"
                    ) from exc
                if row.get("schema") != CORPUS_SCHEMA:
                    raise RankerTrainError(
                        f"{path}:{line_no}: unexpected schema {row.get('schema')!r}"
                    )
                names = tuple(row.get("feature_names", ()))
                if names != FEATURE_NAMES:
                    raise RankerTrainError(
                        f"{path}:{line_no}: feature_names mismatch against {SCHEMA}"
                    )
                raw_candidates = row.get("candidates", [])
                if len(raw_candidates) < 2:
                    continue
                parsed_candidates: list[Candidate] = []
                for cand in raw_candidates:
                    feats = tuple(float(v) for v in cand["features"])
                    if len(feats) != FEATURE_COUNT or not all(
                        math.isfinite(v) for v in feats
                    ):
                        raise RankerTrainError(
                            f"{path}:{line_no}: malformed or non-finite feature row"
                        )
                    payoff = float(cand["payoff"])
                    if not math.isfinite(payoff):
                        raise RankerTrainError(
                            f"{path}:{line_no}: non-finite payoff"
                        )
                    pos_raw = cand["pos"]
                    parsed_candidates.append(
                        Candidate(
                            pos=(int(pos_raw[0]), int(pos_raw[1])),
                            role=str(cand.get("role", "")),
                            heuristic_score=float(cand["heuristic_score"]),
                            walk_turns=float(cand["walk_turns"]),
                            features=feats,
                            payoff=payoff,
                            survived=bool(cand.get("survived", True)),
                            city_survived=bool(cand.get("city_survived", False)),
                        )
                    )
                decisions.append(
                    Decision(
                        profile=str(row.get("profile", "unknown")),
                        seed=int(row["seed"]),
                        turn=int(row["turn"]),
                        settler_uid=int(row["settler_uid"]),
                        own_cities=int(row.get("own_cities", 0)),
                        candidates=tuple(parsed_candidates),
                    )
                )
    if not decisions:
        raise RankerTrainError("corpus contains zero multi-candidate decisions")
    return tuple(decisions)


def split_by_seed(
    decisions: Sequence[Decision], val_fraction: float
) -> tuple[tuple[Decision, ...], tuple[Decision, ...]]:
    if not 0.0 < val_fraction < 1.0:
        raise RankerTrainError("val_fraction must be strictly in (0, 1)")
    unique_seeds = sorted({d.seed for d in decisions})
    if len(unique_seeds) < 4:
        raise RankerTrainError(
            f"need at least 4 distinct seeds for disjoint split; found {len(unique_seeds)}"
        )
    val_seeds = {s for s in unique_seeds if stable_seed_bucket(s) < val_fraction}
    train_seeds = set(unique_seeds) - val_seeds
    # Guarantee both sides are non-empty when few seeds happen to hash to one side.
    if not val_seeds or not train_seeds:
        val_count = max(1, min(len(unique_seeds) - 1, round(len(unique_seeds) * val_fraction)))
        ranked = sorted(unique_seeds, key=lambda s: (stable_seed_bucket(s), s))
        val_seeds = set(ranked[:val_count])
        train_seeds = set(ranked[val_count:])
    assert train_seeds.isdisjoint(val_seeds)
    train = tuple(d for d in decisions if d.seed in train_seeds)
    val = tuple(d for d in decisions if d.seed in val_seeds)
    return train, val


def check_disjoint_seeds(
    train: Sequence[Decision], val: Sequence[Decision]
) -> None:
    overlap = {d.seed for d in train} & {d.seed for d in val}
    if overlap:
        sample = sorted(overlap)[:5]
        raise RankerTrainError(
            f"train and validation sets share seeds (leakage forbidden): {sample}"
        )


def compute_standardizer(
    decisions: Sequence[Decision],
) -> tuple[tuple[float, ...], tuple[float, ...]]:
    rows = [cand.features for dec in decisions for cand in dec.candidates]
    if not rows:
        raise RankerTrainError("cannot fit standardizer on empty training split")
    n = float(len(rows))
    means = [sum(row[i] for row in rows) / n for i in range(FEATURE_COUNT)]
    stds: list[float] = []
    for i in range(FEATURE_COUNT):
        m = means[i]
        var = sum((row[i] - m) ** 2 for row in rows) / n
        sd = math.sqrt(var)
        stds.append(sd if sd > 1e-6 else 1.0)
    return tuple(means), tuple(stds)


def make_pairs(
    decisions: Sequence[Decision],
    means: Sequence[float],
    stds: Sequence[float],
    min_payoff_gap: float = DEFAULT_MIN_PAYOFF_GAP,
) -> tuple[PairExample, ...]:
    """Build balanced ordered pairs `(left - right)` for every resolved contrast."""
    pairs: list[PairExample] = []
    for dec in decisions:
        cands = dec.candidates
        n = len(cands)
        for i in range(n):
            for j in range(i + 1, n):
                gap = cands[i].payoff - cands[j].payoff
                if abs(gap) < min_payoff_gap:
                    continue
                z_i = [(cands[i].features[k] - means[k]) / stds[k] for k in range(FEATURE_COUNT)]
                z_j = [(cands[j].features[k] - means[k]) / stds[k] for k in range(FEATURE_COUNT)]
                diff_ij = tuple(a - b for a, b in zip(z_i, z_j))
                diff_ji = tuple(-d for d in diff_ij)
                # Gentle bounded magnitude weight so huge survival/win swings carry
                # slightly more signal than tiny 0.01 payoff jitters.
                weight = min(1.0 + 2.0 * abs(gap), 3.0)
                h_diff = cands[i].heuristic_score - cands[j].heuristic_score
                if gap > 0.0:
                    pairs.append(PairExample(dec.seed, diff_ij, 1.0, weight, h_diff))
                    pairs.append(PairExample(dec.seed, diff_ji, 0.0, weight, -h_diff))
                else:
                    pairs.append(PairExample(dec.seed, diff_ij, 0.0, weight, h_diff))
                    pairs.append(PairExample(dec.seed, diff_ji, 1.0, weight, -h_diff))
    if not pairs:
        raise RankerTrainError(
            "no informative candidate pairs cleared min_payoff_gap; check corpus payoffs"
        )
    return tuple(pairs)


def _logistic_loss_and_grad(
    weights: Sequence[float], pairs: Sequence[PairExample], l2: float
) -> tuple[float, list[float]]:
    total_w = sum(p.weight for p in pairs)
    loss = 0.0
    grad = [0.0] * FEATURE_COUNT
    for pair in pairs:
        logit = sum(w * x for w, x in zip(weights, pair.diff))
        prob = stable_sigmoid(logit)
        # Numerically stable log-loss: log(1 + exp(logit)) - y * logit
        if logit >= 0.0:
            pair_loss = logit + math.log1p(math.exp(-logit)) - pair.label * logit
        else:
            pair_loss = math.log1p(math.exp(logit)) - pair.label * logit
        loss += pair.weight * pair_loss
        err = pair.weight * (prob - pair.label)
        for k, x in enumerate(pair.diff):
            grad[k] += err * x
    inv_w = 1.0 / max(total_w, EPSILON)
    loss *= inv_w
    loss += 0.5 * l2 * sum(w * w for w in weights)
    for k in range(FEATURE_COUNT):
        grad[k] = grad[k] * inv_w + l2 * weights[k]
    return loss, grad


def fit_pairwise_logistic(
    pairs: Sequence[PairExample],
    *,
    l2: float,
    max_iters: int = 250,
    tol: float = 1e-7,
) -> tuple[float, ...]:
    """Deterministic L2-regularized pairwise logistic regression via backtracking GD."""
    if not math.isfinite(l2) or l2 < 0.0:
        raise RankerTrainError("l2 must be finite and non-negative")
    weights = [0.0] * FEATURE_COUNT
    step = 1.0
    loss, grad = _logistic_loss_and_grad(weights, pairs, l2)
    for _ in range(max_iters):
        grad_norm_sq = sum(g * g for g in grad)
        if grad_norm_sq <= tol * tol:
            break
        # Armijo backtracking line search guarantees monotonic convex descent.
        accepted = False
        cur_step = step
        for _bt in range(30):
            trial = [w - cur_step * g for w, g in zip(weights, grad)]
            trial_loss, trial_grad = _logistic_loss_and_grad(trial, pairs, l2)
            if trial_loss <= loss - 1e-4 * cur_step * grad_norm_sq:
                weights = trial
                loss = trial_loss
                grad = trial_grad
                step = min(cur_step * 1.35, 8.0)
                accepted = True
                break
            cur_step *= 0.5
        if not accepted:
            break
    if not all(math.isfinite(w) for w in weights):
        raise RankerTrainError("non-finite weight after optimization")
    return tuple(weights)


def _calibrate_temperature(
    logits: Sequence[float], labels: Sequence[float], weights: Sequence[float]
) -> float:
    """Minimize held-out out-of-fold NLL over temperature T in [0.25, 10.0]."""
    if not logits:
        return 1.0
    total_w = sum(weights)

    def nll(temp: float) -> float:
        total = 0.0
        for logit, y, w in zip(logits, labels, weights):
            z = logit / temp
            if z >= 0.0:
                val = z + math.log1p(math.exp(-z)) - y * z
            else:
                val = math.log1p(math.exp(z)) - y * z
            total += w * val
        return total / max(total_w, EPSILON)

    # Golden-section search on log(T) for guaranteed convex 1D optimum.
    lo, hi = math.log(0.25), math.log(10.0)
    phi = (math.sqrt(5.0) - 1.0) / 2.0
    c = hi - phi * (hi - lo)
    d = lo + phi * (hi - lo)
    fc = nll(math.exp(c))
    fd = nll(math.exp(d))
    for _ in range(40):
        if fc < fd:
            hi = d
            d = c
            fd = fc
            c = hi - phi * (hi - lo)
            fc = nll(math.exp(c))
        else:
            lo = c
            c = d
            fc = fd
            d = lo + phi * (hi - lo)
            fd = nll(math.exp(d))
    best_t = math.exp(0.5 * (lo + hi))
    return max(0.25, min(10.0, best_t))


def select_l2_and_temperature(
    train_decisions: Sequence[Decision],
    means: Sequence[float],
    stds: Sequence[float],
    *,
    l2_grid: Sequence[float],
    min_payoff_gap: float,
    folds: int = 4,
    seed: int = 7,
) -> tuple[float, float, dict[str, float]]:
    """Seed-grouped inner K-fold CV on training split ONLY."""
    train_seeds = sorted({d.seed for d in train_decisions})
    k = min(folds, len(train_seeds))
    if k < 2:
        return float(l2_grid[0]), 1.0, {str(l2_grid[0]): math.log(2.0)}

    rng = random.Random(seed)
    shuffled = list(train_seeds)
    rng.shuffle(shuffled)
    seed_fold = {s: idx % k for idx, s in enumerate(shuffled)}

    fold_pairs_cache: list[tuple[tuple[PairExample, ...], tuple[PairExample, ...]]] = []
    for f in range(k):
        tr_dec = [d for d in train_decisions if seed_fold[d.seed] != f]
        va_dec = [d for d in train_decisions if seed_fold[d.seed] == f]
        try:
            tr_p = make_pairs(tr_dec, means, stds, min_payoff_gap)
            va_p = make_pairs(va_dec, means, stds, min_payoff_gap)
            fold_pairs_cache.append((tr_p, va_p))
        except RankerTrainError:
            continue

    if not fold_pairs_cache:
        return float(l2_grid[0]), 1.0, {str(l2_grid[0]): math.log(2.0)}

    cv_scores: dict[str, float] = {}
    best_l2 = float(l2_grid[0])
    best_loss = float("inf")
    best_oof: tuple[list[float], list[float], list[float]] = ([], [], [])

    for l2 in l2_grid:
        oof_logits: list[float] = []
        oof_labels: list[float] = []
        oof_weights: list[float] = []
        for tr_p, va_p in fold_pairs_cache:
            w = fit_pairwise_logistic(tr_p, l2=l2)
            for pair in va_p:
                oof_logits.append(sum(wi * xi for wi, xi in zip(w, pair.diff)))
                oof_labels.append(pair.label)
                oof_weights.append(pair.weight)
        # Uncalibrated OOF BCE
        total_w = sum(oof_weights)
        bce = 0.0
        for logit, y, wt in zip(oof_logits, oof_labels, oof_weights):
            p = min(max(stable_sigmoid(logit), EPSILON), 1.0 - EPSILON)
            bce += wt * (-y * math.log(p) - (1.0 - y) * math.log(1.0 - p))
        bce /= max(total_w, EPSILON)
        cv_scores[f"{l2:g}"] = bce
        if bce < best_loss:
            best_loss = bce
            best_l2 = float(l2)
            best_oof = (oof_logits, oof_labels, oof_weights)

    temperature = _calibrate_temperature(*best_oof)
    return best_l2, temperature, cv_scores


def exact_roc_auc(scores: Sequence[float], labels: Sequence[float]) -> float:
    """Exact tie-aware ROC-AUC via average ranks (Mann-Whitney U)."""
    n = len(scores)
    if n == 0:
        return 0.5
    n_pos = sum(1 for y in labels if y >= 0.5)
    n_neg = n - n_pos
    if n_pos == 0 or n_neg == 0:
        return 0.5
    indexed = sorted(range(n), key=lambda i: scores[i])
    rank_sum_pos = 0.0
    i = 0
    while i < n:
        j = i + 1
        while j < n and scores[indexed[j]] == scores[indexed[i]]:
            j += 1
        avg_rank = 0.5 * (i + 1 + j)  # 1-based average rank for ties
        for t in range(i, j):
            if labels[indexed[t]] >= 0.5:
                rank_sum_pos += avg_rank
        i = j
    u = rank_sum_pos - n_pos * (n_pos + 1) / 2.0
    return u / (n_pos * n_neg)


def evaluate_pairwise(
    probs: Sequence[float], labels: Sequence[float]
) -> dict[str, float]:
    n = len(labels)
    if n == 0:
        raise RankerTrainError("cannot evaluate empty pair list")
    bce = 0.0
    brier = 0.0
    correct = 0.0
    for p, y in zip(probs, labels):
        clipped = min(max(p, EPSILON), 1.0 - EPSILON)
        bce += -y * math.log(clipped) - (1.0 - y) * math.log(1.0 - clipped)
        brier += (p - y) ** 2
        if p > 0.5:
            correct += 1.0 if y >= 0.5 else 0.0
        elif p < 0.5:
            correct += 1.0 if y < 0.5 else 0.0
        else:
            correct += 0.5
    return {
        "pairs": n,
        "bce": bce / n,
        "brier": brier / n,
        "auc": exact_roc_auc(probs, labels),
        "pairwise_accuracy": correct / n,
    }


def evaluate_decisions(
    model: RankerModel, decisions: Sequence[Decision]
) -> dict[str, object]:
    """Evaluate top-1 ranking and abstention-gated overrides on held-out decisions."""
    if not decisions:
        raise RankerTrainError("no decisions to evaluate")
    total_decisions = len(decisions)
    overrides = 0
    pos_overrides = 0
    tie_overrides = 0
    neg_overrides = 0
    expert_payoff_sum = 0.0
    ranked_payoff_sum = 0.0
    gated_payoff_sum = 0.0
    oracle_payoff_sum = 0.0

    for dec in decisions:
        scores = [model.score(c.features) for c in dec.candidates]
        expert_idx = 0
        best_idx = max(range(len(scores)), key=lambda i: (scores[i], -i))
        best_sib = max(range(1, len(scores)), key=lambda i: (scores[i], -i))
        prob = stable_sigmoid((scores[best_sib] - scores[expert_idx]) / model.temperature)
        override = prob >= model.min_probability
        gated_idx = best_sib if override else expert_idx

        expert_p = dec.candidates[expert_idx].payoff
        ranked_p = dec.candidates[best_idx].payoff
        gated_p = dec.candidates[gated_idx].payoff
        oracle_p = max(c.payoff for c in dec.candidates)

        expert_payoff_sum += expert_p
        ranked_payoff_sum += ranked_p
        gated_payoff_sum += gated_p
        oracle_payoff_sum += oracle_p

        if override:
            overrides += 1
            diff = gated_p - expert_p
            if diff > 1e-6:
                pos_overrides += 1
            elif diff < -1e-6:
                neg_overrides += 1
            else:
                tie_overrides += 1

    return {
        "decisions": total_decisions,
        "unique_seeds": len({d.seed for d in decisions}),
        "overrides": overrides,
        "coverage": overrides / total_decisions,
        "expert_mean_payoff": expert_payoff_sum / total_decisions,
        "ranked_mean_payoff": ranked_payoff_sum / total_decisions,
        "gated_mean_payoff": gated_payoff_sum / total_decisions,
        "oracle_mean_payoff": oracle_payoff_sum / total_decisions,
        "ranked_lift_vs_expert": (ranked_payoff_sum - expert_payoff_sum) / total_decisions,
        "gated_lift_vs_expert": (gated_payoff_sum - expert_payoff_sum) / total_decisions,
        "expert_regret": (oracle_payoff_sum - expert_payoff_sum) / total_decisions,
        "ranked_regret": (oracle_payoff_sum - ranked_payoff_sum) / total_decisions,
        "override_outcomes": {
            "positive": pos_overrides,
            "tied": tie_overrides,
            "negative": neg_overrides,
        },
    }


def heuristic_baseline_metrics(
    train_pairs: Sequence[PairExample], val_pairs: Sequence[PairExample]
) -> dict[str, float]:
    """Fit a 1-parameter calibrated logistic baseline on scripted heuristic score alone."""
    # Optimize scalar slope `a` on training pairs via golden section.
    total_w = sum(p.weight for p in train_pairs)

    def train_nll(slope: float) -> float:
        acc = 0.0
        for p in train_pairs:
            z = slope * (p.heuristic_diff / 100.0)
            if z >= 0.0:
                val = z + math.log1p(math.exp(-z)) - p.label * z
            else:
                val = math.log1p(math.exp(z)) - p.label * z
            acc += p.weight * val
        return acc / max(total_w, EPSILON)

    lo, hi = -5.0, 5.0
    phi = (math.sqrt(5.0) - 1.0) / 2.0
    c = hi - phi * (hi - lo)
    d = lo + phi * (hi - lo)
    fc, fd = train_nll(c), train_nll(d)
    for _ in range(40):
        if fc < fd:
            hi, d, fd = d, c, fc
            c = hi - phi * (hi - lo)
            fc = train_nll(c)
        else:
            lo, c, fc = c, d, fd
            d = lo + phi * (hi - lo)
            fd = train_nll(d)
    slope = 0.5 * (lo + hi)
    val_probs = [stable_sigmoid(slope * (p.heuristic_diff / 100.0)) for p in val_pairs]
    val_labels = [p.label for p in val_pairs]
    metrics = evaluate_pairwise(val_probs, val_labels)
    metrics["calibrated_slope"] = slope
    return metrics


def train_and_evaluate(
    train_decisions: Sequence[Decision],
    val_decisions: Sequence[Decision],
    *,
    l2_grid: Sequence[float] = DEFAULT_L2_GRID,
    min_payoff_gap: float = DEFAULT_MIN_PAYOFF_GAP,
    min_probability: float = DEFAULT_MIN_PROBABILITY,
    seed: int = 7,
) -> tuple[RankerModel, dict[str, object]]:
    check_disjoint_seeds(train_decisions, val_decisions)
    if not 0.5 < min_probability < 1.0 or not math.isfinite(min_probability):
        raise RankerTrainError("min_probability must be finite and strictly in (0.5, 1)")

    means, stds = compute_standardizer(train_decisions)
    train_pairs = make_pairs(train_decisions, means, stds, min_payoff_gap)
    val_pairs = make_pairs(val_decisions, means, stds, min_payoff_gap)

    best_l2, temperature, cv_scores = select_l2_and_temperature(
        train_decisions,
        means,
        stds,
        l2_grid=l2_grid,
        min_payoff_gap=min_payoff_gap,
        seed=seed,
    )
    weights = fit_pairwise_logistic(train_pairs, l2=best_l2)
    model = RankerModel(
        feature_means=means,
        feature_stds=stds,
        weights=weights,
        bias=0.0,
        temperature=temperature,
        min_probability=min_probability,
    )

    train_probs = [
        stable_sigmoid(sum(w * x for w, x in zip(weights, p.diff)) / temperature)
        for p in train_pairs
    ]
    val_probs = [
        stable_sigmoid(sum(w * x for w, x in zip(weights, p.diff)) / temperature)
        for p in val_pairs
    ]
    train_pair_metrics = evaluate_pairwise(train_probs, [p.label for p in train_pairs])
    val_pair_metrics = evaluate_pairwise(val_probs, [p.label for p in val_pairs])
    constant_metrics = evaluate_pairwise([0.5] * len(val_pairs), [p.label for p in val_pairs])
    heuristic_metrics = heuristic_baseline_metrics(train_pairs, val_pairs)
    val_decision_metrics = evaluate_decisions(model, val_decisions)

    beats_constant_bce = (
        val_pair_metrics["bce"] < constant_metrics["bce"] - MIN_BCE_IMPROVEMENT
    )
    beats_constant_brier = (
        val_pair_metrics["brier"] < constant_metrics["brier"] - MIN_BRIER_IMPROVEMENT
    )
    clears_auc = val_pair_metrics["auc"] >= MIN_VAL_AUC
    beats_heuristic_bce = val_pair_metrics["bce"] < heuristic_metrics["bce"] - 1e-4
    has_coverage = float(val_decision_metrics["coverage"]) >= MIN_VAL_COVERAGE
    positive_gated_lift = float(val_decision_metrics["gated_lift_vs_expert"]) > 0.0
    gate_pass = (
        beats_constant_bce
        and beats_constant_brier
        and clears_auc
        and has_coverage
        and positive_gated_lift
    )

    top_weights = sorted(
        zip(FEATURE_NAMES, weights),
        key=lambda item: abs(item[1]),
        reverse=True,
    )[:10]

    report: dict[str, object] = {
        "schema": SCHEMA,
        "feature_count": FEATURE_COUNT,
        "seed": seed,
        "selected_l2": best_l2,
        "temperature": temperature,
        "min_probability": min_probability,
        "min_payoff_gap": min_payoff_gap,
        "cv_oof_bce_by_l2": cv_scores,
        "split": {
            "train_seeds": len({d.seed for d in train_decisions}),
            "val_seeds": len({d.seed for d in val_decisions}),
            "train_decisions": len(train_decisions),
            "val_decisions": len(val_decisions),
            "disjoint_verified": True,
        },
        "train_pairwise": train_pair_metrics,
        "val_pairwise": val_pair_metrics,
        "val_constant_baseline": constant_metrics,
        "val_heuristic_baseline": heuristic_metrics,
        "val_decisions": val_decision_metrics,
        "checks": {
            "beats_constant_bce": beats_constant_bce,
            "beats_constant_brier": beats_constant_brier,
            "clears_auc": clears_auc,
            "beats_heuristic_bce": beats_heuristic_bce,
            "has_coverage": has_coverage,
            "positive_gated_lift": positive_gated_lift,
        },
        "gate_pass": gate_pass,
        "top_standardized_weights": [
            {"feature": name, "weight": round(weight, 6)} for name, weight in top_weights
        ],
    }
    return model, report


def build_artifact(model: RankerModel, report: dict[str, object]) -> dict[str, object]:
    return {
        "schema": SCHEMA,
        "feature_names": list(FEATURE_NAMES),
        "feature_means": list(model.feature_means),
        "feature_stds": list(model.feature_stds),
        "weights": list(model.weights),
        "bias": model.bias,
        "temperature": model.temperature,
        "min_probability": model.min_probability,
        "training": report,
    }


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--data",
        nargs="+",
        help="one or more corpus JSONL files (split deterministically by seed)",
    )
    parser.add_argument(
        "--train-data",
        nargs="+",
        help="explicit training corpus JSONL file(s); requires --val-data",
    )
    parser.add_argument(
        "--val-data",
        nargs="+",
        help="explicit disjoint validation corpus JSONL file(s); requires --train-data",
    )
    parser.add_argument("--out", required=True, help="output city_site_ranker.json path")
    parser.add_argument("--val-fraction", type=float, default=0.25)
    parser.add_argument("--min-payoff-gap", type=float, default=DEFAULT_MIN_PAYOFF_GAP)
    parser.add_argument("--min-probability", type=float, default=DEFAULT_MIN_PROBABILITY)
    parser.add_argument("--seed", type=int, default=7)
    parser.add_argument(
        "--l2-grid",
        default=",".join(f"{x:g}" for x in DEFAULT_L2_GRID),
        help="comma-separated L2 penalties for inner seed-grouped CV",
    )
    parser.add_argument(
        "--allow-nonimproving",
        action="store_true",
        help="emit a diagnostic artifact even when held-out validation fails the gate",
    )
    parser.add_argument("--json", action="store_true", help="print metrics report as JSON")
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        if args.train_data or args.val_data:
            if not (args.train_data and args.val_data):
                raise RankerTrainError("--train-data and --val-data must be supplied together")
            if args.data:
                raise RankerTrainError("do not combine --data with --train-data/--val-data")
            train_decisions = load_corpus(args.train_data)
            val_decisions = load_corpus(args.val_data)
        elif args.data:
            all_decisions = load_corpus(args.data)
            train_decisions, val_decisions = split_by_seed(all_decisions, args.val_fraction)
        else:
            raise RankerTrainError("supply --data or both --train-data and --val-data")

        l2_grid = tuple(float(tok.strip()) for tok in args.l2_grid.split(",") if tok.strip())
        if not l2_grid:
            raise RankerTrainError("--l2-grid must contain at least one value")

        model, report = train_and_evaluate(
            train_decisions,
            val_decisions,
            l2_grid=l2_grid,
            min_payoff_gap=args.min_payoff_gap,
            min_probability=args.min_probability,
            seed=args.seed,
        )
        gate_pass = bool(report["gate_pass"])
        if not gate_pass and not args.allow_nonimproving:
            if args.json:
                print(json.dumps(report, indent=2, sort_keys=True))
            else:
                vp = report["val_pairwise"]
                cp = report["val_constant_baseline"]
                vd = report["val_decisions"]
                print(
                    f"GATE FAIL: val BCE {vp['bce']:.4f} vs const {cp['bce']:.4f}, "
                    f"Brier {vp['brier']:.4f} vs {cp['brier']:.4f}, "
                    f"AUC {vp['auc']:.4f}, gated_lift {vd['gated_lift_vs_expert']:+.5f}",
                    file=sys.stderr,
                )
            raise RankerTrainError(
                "refusing to write ranker artifact: held-out validation failed the "
                "quality gate (use --allow-nonimproving for a diagnostic only)"
            )

        artifact = build_artifact(model, report)
        dest = Path(args.out)
        dest.parent.mkdir(parents=True, exist_ok=True)
        tmp = dest.with_name(dest.name + ".tmp")
        tmp.write_text(json.dumps(artifact, indent=2) + "\n", encoding="utf-8")
        tmp.replace(dest)

        if args.json:
            print(json.dumps(report, indent=2, sort_keys=True))
        else:
            vp = report["val_pairwise"]
            hp = report["val_heuristic_baseline"]
            cp = report["val_constant_baseline"]
            vd = report["val_decisions"]
            sp = report["split"]
            print(
                f"disjoint split: train={sp['train_seeds']} seeds ({sp['train_decisions']} dec) | "
                f"val={sp['val_seeds']} seeds ({sp['val_decisions']} dec)"
            )
            print(
                f"val pairwise: BCE={vp['bce']:.4f} (heur={hp['bce']:.4f}, const={cp['bce']:.4f}) | "
                f"Brier={vp['brier']:.4f} (heur={hp['brier']:.4f}, const={cp['brier']:.4f}) | "
                f"AUC={vp['auc']:.4f} (heur={hp['auc']:.4f}) | "
                f"acc={vp['pairwise_accuracy']:.1%} (heur={hp['pairwise_accuracy']:.1%})"
            )
            print(
                f"val decisions: coverage={vd['coverage']:.1%} ({vd['overrides']}/{vd['decisions']}) | "
                f"ranked_lift={vd['ranked_lift_vs_expert']:+.4f} | "
                f"gated_lift={vd['gated_lift_vs_expert']:+.4f} | "
                f"gate={'PASS' if gate_pass else 'DIAGNOSTIC'}"
            )
            print(f"wrote {dest}")
        return 0
    except RankerTrainError as err:
        print(f"error: {err}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
