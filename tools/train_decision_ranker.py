#!/usr/bin/env python3
"""Pure-stdlib reproducible trainer for CIVVIS fog-honest decision rankers.

Supports four fog-honest decision domains emitted by ``decision_corpus collect``:

1. ``city-site`` (26 features, ``src/ai/decision_ranker.rs``):
   - Default ``--objective listwise`` fits an L2-regularized Plackett-Luce
     listwise model with out-of-fold softmax temperature calibration and
     pool-size-stable softmax margin gating
     ``P_softmax(best) - P_softmax(expert) >= min_margin``
     (schema ``civvis-city-site-ranker-v2``).
   - Legacy ``--objective pairwise`` fits an L2-regularized pairwise logistic
     ranker with pairwise ``min_probability`` gating
     (schema ``civvis-city-site-ranker-v1``).
2. ``war-go-no-go`` (24 features, ``src/ai/decision_ranker.rs``):
   - Fits a calibrated listwise Plackett-Luce / softmax-margin scorer over
     ``StayAtPeace`` vs legal ``Declare(target)`` actions
     (schema ``civvis-war-decision-ranker-v2``).
3. ``early-prod-queue`` (32 features, ``src/ai/decision_ranker.rs``):
   - Fits a calibrated listwise Plackett-Luce / softmax-margin scorer over
     turns 1–60 city production candidates across strategic buckets (Settler,
     Military, Walls, District, Building, Civilian)
     (schema ``civvis-early-prod-ranker-v2``).
4. ``mid-late-prod-queue`` uses 28 features to rank production choices
   from turn 61 with the same listwise margin rule
   (schema ``civvis-mid-late-prod-ranker-v2``).

Guarantees:
- Zero external ML dependencies (Python standard library only).
- Strict disjoint seed train/validation split (fails closed on ANY overlap).
- Feature standardization ``(mean, std)``, L2 penalty, and softmax/pairwise
  temperature calibration fitted strictly on training seeds via inner
  seed-grouped 4-fold cross-validation.
- Fail-closed validation gate: refuses to write weights unless held-out
  disjoint validation beats baseline BCE, Brier, AUC, listwise top-1 NLL
  (for listwise v2), coverage, and positive gated payoff lift (diagnostic
  override via ``--allow-nonimproving``).
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, replace
from functools import partial
import json
import math
from operator import mul
from pathlib import Path
import random
import subprocess
import sys
import tempfile
from typing import Sequence

CITY_SITE_SCHEMA_V1 = "civvis-city-site-ranker-v1"
CITY_SITE_SCHEMA_V2 = "civvis-city-site-ranker-v2"
WAR_DECISION_SCHEMA_V2 = "civvis-war-decision-ranker-v2"
PEACE_TIMING_SCHEMA_V2 = "civvis-peace-timing-ranker-v2"
EARLY_PROD_SCHEMA_V2 = "civvis-early-prod-ranker-v2"
MID_LATE_PROD_SCHEMA_V2 = "civvis-mid-late-prod-ranker-v2"

CITY_SITE_CORPUS_SCHEMA = "civvis-city-site-corpus-v1"
WAR_DECISION_CORPUS_SCHEMA = "civvis-war-decision-corpus-v1"
PEACE_TIMING_CORPUS_SCHEMA = "civvis-peace-timing-corpus-v1"
EARLY_PROD_CORPUS_SCHEMA = "civvis-early-prod-corpus-v1"
MID_LATE_PROD_CORPUS_SCHEMA = "civvis-mid-late-prod-corpus-v1"

# Backward-compatible module constants for callers importing v1 defaults.
SCHEMA = CITY_SITE_SCHEMA_V2
CORPUS_SCHEMA = CITY_SITE_CORPUS_SCHEMA

CITY_SITE_FEATURE_NAMES: tuple[str, ...] = (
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
FEATURE_NAMES = CITY_SITE_FEATURE_NAMES
FEATURE_COUNT = len(FEATURE_NAMES)

WAR_FEATURE_NAMES: tuple[str, ...] = (
    "is_war_action",
    "is_scripted_choice",
    "ln_power_ratio",
    "ln_visible_front_ratio",
    "nearest_city_proximity",
    "border_contact_share",
    "staged_force_share",
    "target_known_cities",
    "target_wall_tier",
    "target_city_defense_gap",
    "own_siege_readiness",
    "own_active_major_wars",
    "target_active_major_wars",
    "own_cities_norm",
    "tech_lead",
    "score_ratio_ln",
    "own_economy_strength",
    "target_victory_threat",
    "is_domination_lane",
    "turn_fraction",
    "has_casus_belli",
    "hostile_diplomatic_state",
    "ix_power_x_proximity",
    "ix_power_x_unwalled",
)
WAR_FEATURE_COUNT = len(WAR_FEATURE_NAMES)

EARLY_PROD_FEATURE_NAMES: tuple[str, ...] = (
    "is_scripted_choice",
    "scripted_rank_inv",
    "bucket_settler",
    "bucket_military",
    "bucket_walls",
    "bucket_district",
    "bucket_building",
    "bucket_civilian",
    "is_ranged_military",
    "is_campus_or_holy_site",
    "is_encampment",
    "is_builder",
    "is_scout",
    "is_trader",
    "turns_to_complete",
    "item_cost_norm",
    "ix_walls_x_threat",
    "ix_walls_x_frontier",
    "ix_military_x_threat",
    "ix_military_x_power_gap",
    "ix_military_x_early",
    "ix_settler_x_safe_early",
    "ix_settler_x_pop",
    "ix_settler_x_capital",
    "ix_settler_x_threat",
    "ix_district_x_peace",
    "ix_district_x_infra",
    "ix_building_x_capital",
    "ix_building_x_infra",
    "ix_builder_x_tile_pressure",
    "ix_scout_x_early",
    "ix_turns_x_threat",
)
EARLY_PROD_FEATURE_COUNT = len(EARLY_PROD_FEATURE_NAMES)

MID_LATE_PROD_FEATURE_NAMES: tuple[str, ...] = (
    "is_scripted_choice",
    "scripted_rank_inv",
    "bucket_victory_project",
    "bucket_district",
    "bucket_building",
    "bucket_military",
    "bucket_civilian",
    "bucket_wonder_or_defense",
    "is_space_race_item",
    "is_spy_or_builder_or_trader",
    "is_siege_or_air_military",
    "is_science_or_prod_infra",
    "is_culture_or_trade_infra",
    "turns_to_complete",
    "item_cost_norm",
    "ix_space_x_late_turn",
    "ix_space_x_own_space_stage",
    "ix_space_x_high_prod_city",
    "ix_spy_x_rival_space_threat",
    "ix_builder_x_chop_and_tiles",
    "ix_trader_x_route_slack",
    "ix_military_x_threat",
    "ix_military_x_power_gap",
    "ix_siege_air_x_active_war",
    "ix_sci_prod_infra_x_runway",
    "ix_cult_trade_infra_x_peace",
    "ix_defense_x_local_threat",
    "ix_turns_x_urgency",
)
MID_LATE_PROD_FEATURE_COUNT = len(MID_LATE_PROD_FEATURE_NAMES)

PEACE_TIMING_FEATURE_NAMES: tuple[str, ...] = (
    "is_peace_action",
    "is_scripted_choice",
    "ln_power_ratio",
    "ln_visible_front_ratio",
    "war_duration_norm",
    "net_cities_captured_norm",
    "own_threatened_city_share",
    "target_damaged_city_prox",
    "own_siege_on_front",
    "own_amenity_strain",
    "own_other_major_wars",
    "own_cities_norm",
    "tech_lead",
    "score_ratio_ln",
    "is_peaceful_victory_lane",
    "is_domination_lane",
    "has_incoming_peace_offer",
    "incoming_net_gold_norm",
    "ix_peaceful_lane_x_stall",
    "ix_outgunned_or_multifront",
)
PEACE_TIMING_FEATURE_COUNT = len(PEACE_TIMING_FEATURE_NAMES)

DOMAIN_SPECS: dict[str, dict[str, object]] = {
    "city-site": {
        "corpus_schema": CITY_SITE_CORPUS_SCHEMA,
        "schema_v1": CITY_SITE_SCHEMA_V1,
        "schema_v2": CITY_SITE_SCHEMA_V2,
        "feature_names": CITY_SITE_FEATURE_NAMES,
        "heuristic_scale": 100.0,
    },
    "early-prod-queue": {
        "corpus_schema": EARLY_PROD_CORPUS_SCHEMA,
        "schema_v1": None,
        "schema_v2": EARLY_PROD_SCHEMA_V2,
        "feature_names": EARLY_PROD_FEATURE_NAMES,
        "heuristic_scale": 1.0,
    },
    "mid-late-prod-queue": {
        "corpus_schema": MID_LATE_PROD_CORPUS_SCHEMA,
        "schema_v1": None,
        "schema_v2": MID_LATE_PROD_SCHEMA_V2,
        "feature_names": MID_LATE_PROD_FEATURE_NAMES,
        "heuristic_scale": 1.0,
    },
    "war-go-no-go": {
        "corpus_schema": WAR_DECISION_CORPUS_SCHEMA,
        "schema_v1": None,
        "schema_v2": WAR_DECISION_SCHEMA_V2,
        "feature_names": WAR_FEATURE_NAMES,
        "heuristic_scale": 1.0,
    },
    "peace-timing": {
        "corpus_schema": PEACE_TIMING_CORPUS_SCHEMA,
        "schema_v1": None,
        "schema_v2": PEACE_TIMING_SCHEMA_V2,
        "feature_names": PEACE_TIMING_FEATURE_NAMES,
        "heuristic_scale": 1.0,
    },
}

EPSILON = 1e-12
U64_MASK = (1 << 64) - 1
DEFAULT_L2_GRID = (0.2, 0.5, 1.5, 4.0, 10.0, 25.0)
DEFAULT_MARGIN_GRID = (0.04, 0.06, 0.08, 0.10, 0.13, 0.16, 0.20, 0.25, 0.30)
DEFAULT_MIN_PAYOFF_GAP = 0.03
DEFAULT_MIN_PROBABILITY = 0.58
DEFAULT_MIN_MARGIN = 0.10
MIN_VAL_AUC = 0.53
MIN_VAL_COVERAGE = 0.05
MIN_BCE_IMPROVEMENT = 1e-3
MIN_BRIER_IMPROVEMENT = 5e-4
MIN_TOP1_NLL_IMPROVEMENT = 1e-3


class RankerTrainError(ValueError):
    """Raised on malformed input, seed overlap, or failed validation gate."""


@dataclass(frozen=True)
class Candidate:
    label: str
    role: str
    heuristic_score: float
    features: tuple[float, ...]
    payoff: float
    survived: bool
    payoff_std: float = 0.0
    payoff_spread: float = 0.0
    repeat_payoffs: tuple[float, ...] = ()


@dataclass(frozen=True)
class Decision:
    domain: str
    profile: str
    seed: int
    turn: int
    decision_id: int
    own_cities: int
    candidates: tuple[Candidate, ...]
    rollout_repeats: int = 1
    scripted_target: int | None = None
    horizon: int = 0
    round_index: int = 0
    sample_weight: float = 1.0


@dataclass(frozen=True)
class PairExample:
    seed: int
    diff: tuple[float, ...]
    label: float  # 1.0 if left > right else 0.0
    weight: float
    heuristic_diff: float


@dataclass(frozen=True)
class ListwiseStep:
    seed: int
    z_rows: tuple[tuple[float, ...], ...]
    target_probs: tuple[float, ...]
    weight: float
    is_top1: bool


@dataclass(frozen=True)
class RankOutcome:
    best_index: int
    best_sibling: int | None
    sibling_probability: float
    best_softmax_probability: float
    expert_softmax_probability: float
    softmax_margin: float
    override_index: int | None


@dataclass(frozen=True)
class RankerModel:
    domain: str
    schema: str
    feature_names: tuple[str, ...]
    feature_means: tuple[float, ...]
    feature_stds: tuple[float, ...]
    weights: tuple[float, ...]
    bias: float
    temperature: float
    min_probability: float = 0.0
    min_margin: float = 0.0
    horizon_turns: int = 0

    @property
    def is_listwise(self) -> bool:
        return self.schema == DOMAIN_SPECS[self.domain]["schema_v2"]

    def score(self, features: Sequence[float]) -> float:
        expected = len(self.feature_names)
        if len(features) != expected:
            raise RankerTrainError(
                f"expected {expected} features, got {len(features)}"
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

    def rank_candidates(
        self, candidates_features: Sequence[Sequence[float]], expert_index: int = 0
    ) -> RankOutcome:
        if not candidates_features or not (0 <= expert_index < len(candidates_features)):
            raise RankerTrainError("invalid candidate pool or expert_index")
        scores = [self.score(row) for row in candidates_features]
        best_index = max(range(len(scores)), key=lambda i: (scores[i], -i))
        sib_indices = [i for i in range(len(scores)) if i != expert_index]
        if not sib_indices:
            return RankOutcome(
                best_index=best_index,
                best_sibling=None,
                sibling_probability=0.5,
                best_softmax_probability=0.0,
                expert_softmax_probability=1.0,
                softmax_margin=-1.0,
                override_index=None,
            )
        best_sib = max(sib_indices, key=lambda i: (scores[i], -i))
        sib_prob = stable_sigmoid(
            (scores[best_sib] - scores[expert_index]) / self.temperature
        )
        probs = stable_softmax([s / self.temperature for s in scores])
        best_p = probs[best_sib]
        expert_p = probs[expert_index]
        margin = best_p - expert_p
        if self.is_listwise:
            override = (
                best_sib
                if (best_index != expert_index and margin >= self.min_margin)
                else None
            )
        else:
            override = best_sib if sib_prob >= self.min_probability else None
        return RankOutcome(
            best_index=best_index,
            best_sibling=best_sib,
            sibling_probability=sib_prob,
            best_softmax_probability=best_p,
            expert_softmax_probability=expert_p,
            softmax_margin=margin,
            override_index=override,
        )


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


def stable_softmax(logits: Sequence[float]) -> tuple[float, ...]:
    if not logits:
        raise RankerTrainError("cannot take softmax of empty logits")
    if not all(math.isfinite(x) for x in logits):
        raise RankerTrainError("non-finite logit in softmax")
    max_l = max(logits)
    weights = [0.0 if (x - max_l) < -700.0 else math.exp(x - max_l) for x in logits]
    total = sum(weights)
    if not math.isfinite(total) or total <= 0.0:
        raise RankerTrainError("degenerate softmax normalizer")
    inv = 1.0 / total
    return tuple(w * inv for w in weights)


def stable_seed_bucket(seed: int) -> float:
    """Deterministic splitmix64 bucket in [0, 1) keyed solely by map seed."""
    value = ((seed & U64_MASK) * 0x9E3779B97F4A7C15) & U64_MASK
    value ^= value >> 29
    value = (value * 0xBF58476D1CE4E5B9) & U64_MASK
    value ^= value >> 32
    return (value % 10000) / 10000.0


def load_corpus(
    paths: Sequence[str | Path],
    *,
    domain: str = "city-site",
    round_weights: Sequence[float] | None = None,
    dedup_dagger: bool = False,
) -> tuple[Decision, ...]:
    if domain not in DOMAIN_SPECS:
        raise RankerTrainError(f"unsupported domain {domain!r}")
    if round_weights is not None:
        if len(round_weights) != len(paths):
            raise RankerTrainError(
                f"round_weights count ({len(round_weights)}) must match corpus file count ({len(paths)})"
            )
        for rw in round_weights:
            if not math.isfinite(rw) or rw <= 0.0:
                raise RankerTrainError("every round_weight must be finite and strictly positive")
    spec = DOMAIN_SPECS[domain]
    expected_corpus_schema = str(spec["corpus_schema"])
    expected_features: tuple[str, ...] = spec["feature_names"]  # type: ignore[assignment]
    feat_count = len(expected_features)

    decisions: list[Decision] = []
    for file_idx, raw_path in enumerate(paths):
        sample_w = float(round_weights[file_idx]) if round_weights is not None else 1.0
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
                if row.get("schema") != expected_corpus_schema:
                    raise RankerTrainError(
                        f"{path}:{line_no}: unexpected schema {row.get('schema')!r}; "
                        f"expected {expected_corpus_schema!r}"
                    )
                names = tuple(row.get("feature_names", ()))
                if names != expected_features:
                    raise RankerTrainError(
                        f"{path}:{line_no}: feature_names mismatch for domain {domain!r}"
                    )
                raw_candidates = row.get("candidates", [])
                if len(raw_candidates) < 2:
                    continue
                parsed_candidates: list[Candidate] = []
                for cand in raw_candidates:
                    feats = tuple(float(v) for v in cand["features"])
                    if len(feats) != feat_count or not all(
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
                    if domain == "city-site":
                        pos_raw = cand["pos"]
                        label = f"{int(pos_raw[0])},{int(pos_raw[1])}"
                    elif domain in ("early-prod-queue", "mid-late-prod-queue"):
                        label = str(cand.get("item", ""))
                    else:
                        label = str(cand.get("action", ""))
                    raw_repeats = cand.get("repeat_payoffs", ())
                    repeat_payoffs = tuple(float(v) for v in raw_repeats)
                    if not all(math.isfinite(v) for v in repeat_payoffs):
                        raise RankerTrainError(
                            f"{path}:{line_no}: non-finite repeat_payoffs"
                        )
                    payoff_std = float(cand.get("payoff_std", 0.0))
                    payoff_spread = float(cand.get("payoff_spread", 0.0))
                    if not (math.isfinite(payoff_std) and math.isfinite(payoff_spread)):
                        raise RankerTrainError(
                            f"{path}:{line_no}: non-finite payoff dispersion"
                        )
                    parsed_candidates.append(
                        Candidate(
                            label=label,
                            role=str(cand.get("role", "")),
                            heuristic_score=float(cand.get("heuristic_score", 0.0)),
                            features=feats,
                            payoff=payoff,
                            survived=bool(cand.get("survived", True)),
                            payoff_std=payoff_std,
                            payoff_spread=payoff_spread,
                            repeat_payoffs=repeat_payoffs,
                        )
                    )
                raw_scripted_target = row.get("scripted_target")
                scripted_target = (
                    int(raw_scripted_target) if raw_scripted_target is not None else None
                )
                decision_id = int(
                    row.get("settler_uid", row.get("city_id", row["turn"]))
                )
                decisions.append(
                    Decision(
                        domain=domain,
                        profile=str(row.get("profile", "unknown")),
                        seed=int(row["seed"]),
                        turn=int(row["turn"]),
                        decision_id=decision_id,
                        own_cities=int(row.get("own_cities", 0)),
                        candidates=tuple(parsed_candidates),
                        rollout_repeats=max(1, int(row.get("rollout_repeats", 1))),
                        scripted_target=scripted_target,
                        horizon=int(row.get("horizon", 0)),
                        round_index=file_idx,
                        sample_weight=sample_w,
                    )
                )
    if not decisions:
        raise RankerTrainError("corpus contains zero multi-candidate decisions")
    if dedup_dagger:
        return deduplicate_dagger_decisions(decisions)
    return tuple(decisions)


def deduplicate_dagger_decisions(
    decisions: Sequence[Decision],
) -> tuple[Decision, ...]:
    """Deduplicate identical pre-override board states across aggregated DAgger rounds.

    When multiple DAgger rounds replay the same training seeds (e.g. beta_0=1.0,
    beta_1=0.5, beta_2=0.25), Turn-1 founding or pre-override early turns visit
    the exact same `(seed, turn, decision_id, candidate_features)` state. Keeping
    one copy (preferring higher `rollout_repeats`, then the latest `round_index`
    and its `sample_weight`) prevents pre-override states from being counted R
    times relative to novel post-override DAgger states.
    """
    chosen: dict[tuple[object, ...], tuple[int, Decision]] = {}
    for order_idx, dec in enumerate(decisions):
        state_key = (
            dec.domain,
            dec.profile,
            dec.seed,
            dec.turn,
            dec.decision_id,
            tuple((c.label, c.features) for c in dec.candidates),
        )
        prev = chosen.get(state_key)
        if prev is None:
            chosen[state_key] = (order_idx, dec)
            continue
        first_order, prev_dec = prev
        if (dec.rollout_repeats, dec.round_index) >= (
            prev_dec.rollout_repeats,
            prev_dec.round_index,
        ):
            chosen[state_key] = (first_order, dec)
    ordered = sorted(chosen.values(), key=lambda item: item[0])
    return tuple(dec for _, dec in ordered)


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
    if not val_seeds or not train_seeds:
        val_count = max(
            1, min(len(unique_seeds) - 1, round(len(unique_seeds) * val_fraction))
        )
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
    dim = len(rows[0])
    n = float(len(rows))
    means = [sum(row[i] for row in rows) / n for i in range(dim)]
    stds: list[float] = []
    for i in range(dim):
        m = means[i]
        var = sum((row[i] - m) ** 2 for row in rows) / n
        sd = math.sqrt(var)
        stds.append(sd if sd > 1e-6 else 1.0)
    return tuple(means), tuple(stds)


def _standardize_row(
    row: Sequence[float], means: Sequence[float], stds: Sequence[float]
) -> tuple[float, ...]:
    return tuple((v - m) / s for v, m, s in zip(row, means, stds))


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
        z_rows = [_standardize_row(c.features, means, stds) for c in cands]
        for i in range(n):
            for j in range(i + 1, n):
                gap = cands[i].payoff - cands[j].payoff
                if abs(gap) < min_payoff_gap:
                    continue
                diff_ij = tuple(a - b for a, b in zip(z_rows[i], z_rows[j]))
                diff_ji = tuple(-d for d in diff_ij)
                base_w = min(1.0 + 2.0 * abs(gap), 3.0)
                weight = (
                    base_w
                    if dec.sample_weight == 1.0
                    else dec.sample_weight * base_w
                )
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


def make_listwise_steps(
    decisions: Sequence[Decision],
    means: Sequence[float],
    stds: Sequence[float],
    min_payoff_gap: float = DEFAULT_MIN_PAYOFF_GAP,
) -> tuple[ListwiseStep, ...]:
    """Build tie-aware Plackett-Luce listwise ranking steps over each decision."""
    steps: list[ListwiseStep] = []
    for dec in decisions:
        cands = dec.candidates
        k = len(cands)
        if k < 2:
            continue
        order = sorted(range(k), key=lambda idx: (-cands[idx].payoff, idx))
        best_payoff = cands[order[0]].payoff
        worst_payoff = cands[order[-1]].payoff
        if best_payoff - worst_payoff < min_payoff_gap:
            continue
        z_all = [_standardize_row(c.features, means, stds) for c in cands]
        # Construct Plackett-Luce stages for rank r = 0..k-2 whenever remaining
        # candidates still have a resolved payoff spread.
        for rank in range(k - 1):
            rem = order[rank:]
            top_p = cands[rem[0]].payoff
            bot_p = cands[rem[-1]].payoff
            if top_p - bot_p < min_payoff_gap:
                break
            tied_top = [idx for idx in rem if top_p - cands[idx].payoff <= 1e-9]
            if len(tied_top) == len(rem):
                break
            inv_ties = 1.0 / float(len(tied_top))
            tied_set = set(tied_top)
            target_probs = tuple(inv_ties if idx in tied_set else 0.0 for idx in rem)
            rest_payoffs = [cands[idx].payoff for idx in rem if idx not in tied_set]
            gap = top_p - (sum(rest_payoffs) / len(rest_payoffs))
            rank_decay = 1.0 / (1.0 + float(rank))
            base_w = rank_decay * min(1.0 + 2.0 * max(gap, 0.0), 3.0)
            weight = (
                base_w if dec.sample_weight == 1.0 else dec.sample_weight * base_w
            )
            steps.append(
                ListwiseStep(
                    seed=dec.seed,
                    z_rows=tuple(z_all[idx] for idx in rem),
                    target_probs=target_probs,
                    weight=weight,
                    is_top1=(rank == 0),
                )
            )
    if not steps:
        raise RankerTrainError(
            "no informative listwise decisions cleared min_payoff_gap; check corpus payoffs"
        )
    return tuple(steps)


def _dot(weights: Sequence[float], row: Sequence[float]) -> float:
    # Keep the same products and summation order for reproducible training.
    return sum(map(mul, weights, row))


def _pairwise_loss_and_grad(
    weights: Sequence[float], pairs: Sequence[PairExample], l2: float
) -> tuple[float, list[float]]:
    dim = len(weights)
    # Rows have a fixed width. Reuse the same indices for each gradient update.
    columns = tuple(range(dim))
    total_w = sum(p.weight for p in pairs)
    loss = 0.0
    grad = [0.0] * dim
    for pair in pairs:
        row = pair.diff
        logit = _dot(weights, row)
        prob = stable_sigmoid(logit)
        if logit >= 0.0:
            pair_loss = logit + math.log1p(math.exp(-logit)) - pair.label * logit
        else:
            pair_loss = math.log1p(math.exp(logit)) - pair.label * logit
        loss += pair.weight * pair_loss
        err = pair.weight * (prob - pair.label)
        for k in columns:
            grad[k] += err * row[k]
    inv_w = 1.0 / max(total_w, EPSILON)
    loss = loss * inv_w + 0.5 * l2 * sum(w * w for w in weights)
    for k in range(dim):
        grad[k] = grad[k] * inv_w + l2 * weights[k]
    return loss, grad


def _plackett_luce_loss_and_grad(
    weights: Sequence[float], steps: Sequence[ListwiseStep], l2: float
) -> tuple[float, list[float]]:
    dim = len(weights)
    columns = tuple(range(dim))
    total_w = sum(s.weight for s in steps)
    loss = 0.0
    grad = [0.0] * dim
    previous_rows = ()
    logits = []
    for step in steps:
        # make_listwise_steps removes the winner at each rank. The remaining
        # rows keep their scores for this evaluation, even when the targets
        # change. Check the rows themselves since one seed has many decisions.
        if len(previous_rows) == len(step.z_rows) + 1 and previous_rows[1:] == step.z_rows:
            logits = logits[1:]
        else:
            logits = [_dot(weights, row) for row in step.z_rows]
        previous_rows = step.z_rows
        max_l = max(logits)
        exps = [0.0 if (l - max_l) < -700.0 else math.exp(l - max_l) for l in logits]
        sum_e = max(sum(exps), EPSILON)
        log_z = max_l + math.log(sum_e)
        inv_z = 1.0 / sum_e
        expected_target_logit = sum(map(mul, step.target_probs, logits))
        loss += step.weight * (log_z - expected_target_logit)
        for row, e, q in zip(step.z_rows, exps, step.target_probs):
            diff = step.weight * (e * inv_z - q)
            if diff != 0.0:
                for k in columns:
                    grad[k] += diff * row[k]
    inv_w = 1.0 / max(total_w, EPSILON)
    loss = loss * inv_w + 0.5 * l2 * sum(w * w for w in weights)
    for k in range(dim):
        grad[k] = grad[k] * inv_w + l2 * weights[k]
    return loss, grad


def _armijo_optimize(
    dim: int,
    eval_fn,
    *,
    max_iters: int = 250,
    tol: float = 1e-7,
) -> tuple[float, ...]:
    weights = [0.0] * dim
    step = 1.0
    loss, grad = eval_fn(weights)
    for _ in range(max_iters):
        grad_norm_sq = sum(g * g for g in grad)
        if grad_norm_sq <= tol * tol:
            break
        accepted = False
        cur_step = step
        for _bt in range(30):
            trial = [w - cur_step * g for w, g in zip(weights, grad)]
            trial_loss, trial_grad = eval_fn(trial)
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


def fit_pairwise_logistic(
    pairs: Sequence[PairExample],
    *,
    l2: float,
    max_iters: int = 250,
    tol: float = 1e-7,
) -> tuple[float, ...]:
    if not math.isfinite(l2) or l2 < 0.0:
        raise RankerTrainError("l2 must be finite and non-negative")
    dim = len(pairs[0].diff)
    return _armijo_optimize(
        dim,
        lambda w: _pairwise_loss_and_grad(w, pairs, l2),
        max_iters=max_iters,
        tol=tol,
    )


def fit_plackett_luce(
    steps: Sequence[ListwiseStep],
    *,
    l2: float,
    max_iters: int = 250,
    tol: float = 1e-7,
) -> tuple[float, ...]:
    if not math.isfinite(l2) or l2 < 0.0:
        raise RankerTrainError("l2 must be finite and non-negative")
    dim = len(steps[0].z_rows[0])
    return _armijo_optimize(
        dim,
        lambda w: _plackett_luce_loss_and_grad(w, steps, l2),
        max_iters=max_iters,
        tol=tol,
    )


def _golden_section_min(fn, lo: float, hi: float, iters: int = 40) -> float:
    phi = (math.sqrt(5.0) - 1.0) / 2.0
    c = hi - phi * (hi - lo)
    d = lo + phi * (hi - lo)
    fc, fd = fn(c), fn(d)
    for _ in range(iters):
        if fc < fd:
            hi, d, fd = d, c, fc
            c = hi - phi * (hi - lo)
            fc = fn(c)
        else:
            lo, c, fc = c, d, fd
            d = lo + phi * (hi - lo)
            fd = fn(d)
    return 0.5 * (lo + hi)


def _calibrate_pairwise_temperature(
    logits: Sequence[float], labels: Sequence[float]
) -> float:
    if not logits:
        return 1.0
    n = float(len(logits))

    def nll(log_t: float) -> float:
        temp = math.exp(log_t)
        total = 0.0
        for logit, y in zip(logits, labels):
            z = logit / temp
            if z >= 0.0:
                val = z + math.log1p(math.exp(-z)) - y * z
            else:
                val = math.log1p(math.exp(z)) - y * z
            total += val
        return total / max(n, EPSILON)

    best_t = math.exp(_golden_section_min(nll, math.log(0.5), math.log(10.0)))
    return max(0.5, min(10.0, best_t))


def _calibrate_listwise_temperature(
    top1_logits_and_targets: Sequence[tuple[tuple[float, ...], tuple[float, ...]]]
) -> float:
    """Minimize unweighted out-of-fold listwise top-1 softmax NLL over T in [0.5, 10.0]."""
    if not top1_logits_and_targets:
        return 1.0
    n = float(len(top1_logits_and_targets))

    def nll(log_t: float) -> float:
        temp = math.exp(log_t)
        total = 0.0
        for raw_logits, targets in top1_logits_and_targets:
            probs = stable_softmax([x / temp for x in raw_logits])
            for p, q in zip(probs, targets):
                if q > 0.0:
                    total += -q * math.log(max(p, EPSILON))
        return total / max(n, EPSILON)

    best_t = math.exp(_golden_section_min(nll, math.log(0.5), math.log(10.0)))
    return max(0.5, min(10.0, best_t))


def select_l2_and_temperature_pairwise(
    train_decisions: Sequence[Decision],
    means: Sequence[float],
    stds: Sequence[float],
    *,
    l2_grid: Sequence[float],
    min_payoff_gap: float,
    folds: int = 4,
    seed: int = 7,
) -> tuple[float, float, dict[str, float]]:
    train_seeds = sorted({d.seed for d in train_decisions})
    k = min(folds, len(train_seeds))
    if k < 2:
        return float(l2_grid[0]), 1.0, {f"{l2_grid[0]:g}": math.log(2.0)}

    rng = random.Random(seed)
    shuffled = list(train_seeds)
    rng.shuffle(shuffled)
    seed_fold = {s: idx % k for idx, s in enumerate(shuffled)}

    fold_cache: list[tuple[tuple[PairExample, ...], tuple[PairExample, ...]]] = []
    for f in range(k):
        tr_dec = [d for d in train_decisions if seed_fold[d.seed] != f]
        va_dec = [d for d in train_decisions if seed_fold[d.seed] == f]
        try:
            fold_cache.append(
                (
                    make_pairs(tr_dec, means, stds, min_payoff_gap),
                    make_pairs(va_dec, means, stds, min_payoff_gap),
                )
            )
        except RankerTrainError:
            continue

    if not fold_cache:
        return float(l2_grid[0]), 1.0, {f"{l2_grid[0]:g}": math.log(2.0)}

    cv_scores: dict[str, float] = {}
    best_l2 = float(l2_grid[0])
    best_loss = float("inf")
    best_oof: tuple[list[float], list[float]] = ([], [])

    for l2 in l2_grid:
        oof_logits: list[float] = []
        oof_labels: list[float] = []
        for tr_p, va_p in fold_cache:
            w = fit_pairwise_logistic(tr_p, l2=l2)
            for pair in va_p:
                oof_logits.append(_dot(w, pair.diff))
                oof_labels.append(pair.label)
        bce = 0.0
        for logit, y in zip(oof_logits, oof_labels):
            p = min(max(stable_sigmoid(logit), EPSILON), 1.0 - EPSILON)
            bce += -y * math.log(p) - (1.0 - y) * math.log(1.0 - p)
        bce /= max(float(len(oof_labels)), EPSILON)
        cv_scores[f"{l2:g}"] = bce
        if bce < best_loss:
            best_loss = bce
            best_l2 = float(l2)
            best_oof = (oof_logits, oof_labels)

    temperature = _calibrate_pairwise_temperature(*best_oof)
    return best_l2, temperature, cv_scores


def select_l2_and_temperature_listwise(
    train_decisions: Sequence[Decision],
    means: Sequence[float],
    stds: Sequence[float],
    *,
    l2_grid: Sequence[float],
    min_payoff_gap: float,
    folds: int = 4,
    seed: int = 7,
) -> tuple[float, float, dict[str, float]]:
    """Seed-grouped inner K-fold CV on training split ONLY, minimizing OOF top-1 NLL."""
    train_seeds = sorted({d.seed for d in train_decisions})
    k = min(folds, len(train_seeds))
    if k < 2:
        return float(l2_grid[0]), 1.0, {f"{l2_grid[0]:g}": math.log(2.0)}

    rng = random.Random(seed)
    shuffled = list(train_seeds)
    rng.shuffle(shuffled)
    seed_fold = {s: idx % k for idx, s in enumerate(shuffled)}

    fold_cache: list[tuple[tuple[ListwiseStep, ...], tuple[ListwiseStep, ...]]] = []
    for f in range(k):
        tr_dec = [d for d in train_decisions if seed_fold[d.seed] != f]
        va_dec = [d for d in train_decisions if seed_fold[d.seed] == f]
        try:
            tr_steps = make_listwise_steps(tr_dec, means, stds, min_payoff_gap)
            va_top1 = tuple(
                s
                for s in make_listwise_steps(va_dec, means, stds, min_payoff_gap)
                if s.is_top1
            )
            if va_top1:
                fold_cache.append((tr_steps, va_top1))
        except RankerTrainError:
            continue

    if not fold_cache:
        return float(l2_grid[0]), 1.0, {f"{l2_grid[0]:g}": math.log(2.0)}

    cv_scores: dict[str, float] = {}
    best_l2 = float(l2_grid[0])
    best_loss = float("inf")
    best_oof: list[tuple[tuple[float, ...], tuple[float, ...]]] = []

    for l2 in l2_grid:
        oof_entries: list[tuple[tuple[float, ...], tuple[float, ...]]] = []
        nll_sum = 0.0
        for tr_steps, va_top1 in fold_cache:
            w = fit_plackett_luce(tr_steps, l2=l2)
            for step in va_top1:
                logits = tuple(_dot(w, row) for row in step.z_rows)
                oof_entries.append((logits, step.target_probs))
                probs = stable_softmax(logits)
                for p, q in zip(probs, step.target_probs):
                    if q > 0.0:
                        nll_sum += -q * math.log(max(p, EPSILON))
        mean_nll = nll_sum / max(float(len(oof_entries)), EPSILON)
        cv_scores[f"{l2:g}"] = mean_nll
        if mean_nll < best_loss:
            best_loss = mean_nll
            best_l2 = float(l2)
            best_oof = oof_entries

    temperature = _calibrate_listwise_temperature(best_oof)
    return best_l2, temperature, cv_scores


def select_min_margin_oof(
    train_decisions: Sequence[Decision],
    means: Sequence[float],
    stds: Sequence[float],
    *,
    domain: str,
    schema: str,
    feature_names: tuple[str, ...],
    l2: float,
    temperature: float,
    min_payoff_gap: float,
    min_coverage: float = MIN_VAL_COVERAGE,
    margin_grid: Sequence[float] = DEFAULT_MARGIN_GRID,
    fallback_margin: float = DEFAULT_MIN_MARGIN,
    folds: int = 4,
    seed: int = 7,
) -> tuple[float, dict[str, dict[str, float]]]:
    """Select `min_margin` strictly from training-seed out-of-fold predictions.

    Maximizes OOF `gated_lift_vs_expert` subject to `coverage >= min_coverage`
    and `gated_lift_vs_expert > 0`, never touching held-out validation seeds.
    """
    train_seeds = sorted({d.seed for d in train_decisions})
    k = min(folds, len(train_seeds))
    if k < 2 or not margin_grid:
        return fallback_margin, {}

    rng = random.Random(seed)
    shuffled = list(train_seeds)
    rng.shuffle(shuffled)
    seed_fold = {s: idx % k for idx, s in enumerate(shuffled)}

    # Collect each training decision's OOF (best_index, softmax_margin, expert_payoff, best_payoff).
    oof_decisions: list[tuple[int, float, float, float]] = []
    for f in range(k):
        tr_dec = [d for d in train_decisions if seed_fold[d.seed] != f]
        va_dec = [d for d in train_decisions if seed_fold[d.seed] == f]
        if not va_dec:
            continue
        try:
            tr_steps = make_listwise_steps(tr_dec, means, stds, min_payoff_gap)
        except RankerTrainError:
            continue
        w = fit_plackett_luce(tr_steps, l2=l2)
        probe_model = RankerModel(
            domain=domain,
            schema=schema,
            feature_names=feature_names,
            feature_means=means,
            feature_stds=stds,
            weights=w,
            bias=0.0,
            temperature=temperature,
            min_probability=0.0,
            min_margin=fallback_margin,
        )
        for dec in va_dec:
            out = probe_model.rank_candidates([c.features for c in dec.candidates], 0)
            expert_p = dec.candidates[0].payoff
            sib_idx = out.best_sibling if out.best_sibling is not None else 0
            sib_p = dec.candidates[sib_idx].payoff
            oof_decisions.append((out.best_index, out.softmax_margin, expert_p, sib_p))

    if not oof_decisions:
        return fallback_margin, {}

    n_total = float(len(oof_decisions))
    grid_summary: dict[str, dict[str, float]] = {}
    best_margin = fallback_margin
    best_lift = float("-inf")
    found_feasible = False

    for raw_m in margin_grid:
        margin = float(raw_m)
        if not (0.0 < margin < 1.0 and math.isfinite(margin)):
            continue
        overrides = 0
        lift_sum = 0.0
        pos_hits = 0
        neg_hits = 0
        for best_idx, sm_margin, expert_p, sib_p in oof_decisions:
            if best_idx != 0 and sm_margin >= margin:
                overrides += 1
                diff = sib_p - expert_p
                lift_sum += diff
                if diff > 1e-6:
                    pos_hits += 1
                elif diff < -1e-6:
                    neg_hits += 1
        cov = overrides / n_total
        mean_lift = lift_sum / n_total
        grid_summary[f"{margin:g}"] = {
            "coverage": cov,
            "gated_lift_vs_expert": mean_lift,
            "positive_overrides": float(pos_hits),
            "negative_overrides": float(neg_hits),
        }
        if cov >= min_coverage and mean_lift > 0.0:
            if not found_feasible or mean_lift > best_lift + 1e-12:
                found_feasible = True
                best_lift = mean_lift
                best_margin = margin

    return best_margin, grid_summary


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
        avg_rank = 0.5 * (i + 1 + j)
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


def evaluate_listwise(
    model: RankerModel,
    decisions: Sequence[Decision],
    *,
    min_payoff_gap: float = DEFAULT_MIN_PAYOFF_GAP,
) -> dict[str, float]:
    """Evaluate calibrated full-pool listwise top-1 NLL, Brier, and top-1 accuracy."""
    n = 0
    nll_sum = 0.0
    uniform_nll_sum = 0.0
    brier_sum = 0.0
    uniform_brier_sum = 0.0
    top1_acc = 0.0

    for dec in decisions:
        payoffs = [c.payoff for c in dec.candidates]
        best_p = max(payoffs)
        worst_p = min(payoffs)
        if best_p - worst_p < min_payoff_gap:
            continue
        k = len(payoffs)
        tied = [i for i, p in enumerate(payoffs) if best_p - p <= 1e-9]
        if len(tied) == k:
            continue
        n += 1
        inv_ties = 1.0 / float(len(tied))
        tied_set = set(tied)
        targets = [inv_ties if i in tied_set else 0.0 for i in range(k)]

        scores = [model.score(c.features) for c in dec.candidates]
        probs = stable_softmax([s / model.temperature for s in scores])
        uniform_p = 1.0 / float(k)

        for p, q in zip(probs, targets):
            if q > 0.0:
                nll_sum += -q * math.log(max(p, EPSILON))
                uniform_nll_sum += -q * math.log(uniform_p)
            brier_sum += (p - q) ** 2
            uniform_brier_sum += (uniform_p - q) ** 2

        chosen = max(range(k), key=lambda i: (scores[i], -i))
        if chosen in tied_set:
            top1_acc += 1.0

    if n == 0:
        raise RankerTrainError("no resolved listwise decisions in split")
    return {
        "resolved_decisions": n,
        "top1_nll": nll_sum / n,
        "uniform_top1_nll": uniform_nll_sum / n,
        "top1_brier": brier_sum / n,
        "uniform_top1_brier": uniform_brier_sum / n,
        "top1_accuracy": top1_acc / n,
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
    softmax_margin_sum = 0.0

    for dec in decisions:
        outcome = model.rank_candidates([c.features for c in dec.candidates], 0)
        override = outcome.override_index is not None
        gated_idx = outcome.override_index if outcome.override_index is not None else 0

        expert_p = dec.candidates[0].payoff
        ranked_p = dec.candidates[outcome.best_index].payoff
        gated_p = dec.candidates[gated_idx].payoff
        oracle_p = max(c.payoff for c in dec.candidates)

        expert_payoff_sum += expert_p
        ranked_payoff_sum += ranked_p
        gated_payoff_sum += gated_p
        oracle_payoff_sum += oracle_p
        softmax_margin_sum += max(0.0, outcome.softmax_margin)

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
        "mean_positive_softmax_margin": softmax_margin_sum / total_decisions,
        "expert_mean_payoff": expert_payoff_sum / total_decisions,
        "ranked_mean_payoff": ranked_payoff_sum / total_decisions,
        "gated_mean_payoff": gated_payoff_sum / total_decisions,
        "oracle_mean_payoff": oracle_payoff_sum / total_decisions,
        "ranked_lift_vs_expert": (ranked_payoff_sum - expert_payoff_sum)
        / total_decisions,
        "gated_lift_vs_expert": (gated_payoff_sum - expert_payoff_sum)
        / total_decisions,
        "expert_regret": (oracle_payoff_sum - expert_payoff_sum) / total_decisions,
        "ranked_regret": (oracle_payoff_sum - ranked_payoff_sum) / total_decisions,
        "override_outcomes": {
            "positive": pos_overrides,
            "tied": tie_overrides,
            "negative": neg_overrides,
        },
    }


def heuristic_baseline_metrics(
    train_pairs: Sequence[PairExample],
    val_pairs: Sequence[PairExample],
    *,
    heuristic_scale: float = 100.0,
) -> dict[str, float]:
    """Fit a 1-parameter calibrated logistic baseline on scripted heuristic score alone."""
    total_w = sum(p.weight for p in train_pairs)

    def train_nll(slope: float) -> float:
        acc = 0.0
        for p in train_pairs:
            z = slope * (p.heuristic_diff / heuristic_scale)
            if z >= 0.0:
                val = z + math.log1p(math.exp(-z)) - p.label * z
            else:
                val = math.log1p(math.exp(z)) - p.label * z
            acc += p.weight * val
        return acc / max(total_w, EPSILON)

    slope = _golden_section_min(train_nll, -5.0, 5.0)
    val_probs = [
        stable_sigmoid(slope * (p.heuristic_diff / heuristic_scale)) for p in val_pairs
    ]
    val_labels = [p.label for p in val_pairs]
    metrics = evaluate_pairwise(val_probs, val_labels)
    metrics["calibrated_slope"] = slope
    return metrics


def train_and_evaluate(
    train_decisions: Sequence[Decision],
    val_decisions: Sequence[Decision],
    *,
    domain: str = "city-site",
    objective: str = "listwise",
    l2_grid: Sequence[float] = DEFAULT_L2_GRID,
    min_payoff_gap: float = DEFAULT_MIN_PAYOFF_GAP,
    min_probability: float = DEFAULT_MIN_PROBABILITY,
    min_margin: float = DEFAULT_MIN_MARGIN,
    min_coverage: float = MIN_VAL_COVERAGE,
    tune_margin: bool = False,
    margin_grid: Sequence[float] = DEFAULT_MARGIN_GRID,
    seed: int = 7,
) -> tuple[RankerModel, dict[str, object]]:
    if domain not in DOMAIN_SPECS:
        raise RankerTrainError(f"unsupported domain {domain!r}")
    if objective not in ("listwise", "pairwise"):
        raise RankerTrainError(f"unsupported objective {objective!r}")
    spec = DOMAIN_SPECS[domain]
    feature_names: tuple[str, ...] = spec["feature_names"]  # type: ignore[assignment]
    heuristic_scale = float(spec["heuristic_scale"])  # type: ignore[arg-type]

    if objective == "pairwise":
        if spec["schema_v1"] is None:
            raise RankerTrainError(
                f"domain {domain!r} supports listwise v2 only; use --objective listwise"
            )
        if not 0.5 < min_probability < 1.0 or not math.isfinite(min_probability):
            raise RankerTrainError(
                "min_probability must be finite and strictly in (0.5, 1)"
            )
        schema = str(spec["schema_v1"])
    else:
        if not 0.0 < min_margin < 1.0 or not math.isfinite(min_margin):
            raise RankerTrainError(
                "min_margin must be finite and strictly in (0, 1)"
            )
        schema = str(spec["schema_v2"])

    check_disjoint_seeds(train_decisions, val_decisions)
    means, stds = compute_standardizer(train_decisions)
    train_pairs = make_pairs(train_decisions, means, stds, min_payoff_gap)
    val_pairs = make_pairs(val_decisions, means, stds, min_payoff_gap)

    margin_tuning: dict[str, dict[str, float]] = {}
    if objective == "listwise":
        train_steps = make_listwise_steps(train_decisions, means, stds, min_payoff_gap)
        best_l2, temperature, cv_scores = select_l2_and_temperature_listwise(
            train_decisions,
            means,
            stds,
            l2_grid=l2_grid,
            min_payoff_gap=min_payoff_gap,
            seed=seed,
        )
        effective_margin = min_margin
        if tune_margin:
            effective_margin, margin_tuning = select_min_margin_oof(
                train_decisions,
                means,
                stds,
                domain=domain,
                schema=schema,
                feature_names=feature_names,
                l2=best_l2,
                temperature=temperature,
                min_payoff_gap=min_payoff_gap,
                min_coverage=min_coverage,
                margin_grid=margin_grid,
                fallback_margin=min_margin,
                seed=seed,
            )
        weights = fit_plackett_luce(train_steps, l2=best_l2)
        model = RankerModel(
            domain=domain,
            schema=schema,
            feature_names=feature_names,
            feature_means=means,
            feature_stds=stds,
            weights=weights,
            bias=0.0,
            temperature=temperature,
            min_probability=0.0,
            min_margin=effective_margin,
            horizon_turns=max(d.horizon for d in train_decisions),
        )
    else:
        best_l2, temperature, cv_scores = select_l2_and_temperature_pairwise(
            train_decisions,
            means,
            stds,
            l2_grid=l2_grid,
            min_payoff_gap=min_payoff_gap,
            seed=seed,
        )
        weights = fit_pairwise_logistic(train_pairs, l2=best_l2)
        model = RankerModel(
            domain=domain,
            schema=schema,
            feature_names=feature_names,
            feature_means=means,
            feature_stds=stds,
            weights=weights,
            bias=0.0,
            temperature=temperature,
            min_probability=min_probability,
            min_margin=0.0,
        )

    train_probs = [
        stable_sigmoid(_dot(weights, p.diff) / temperature)
        for p in train_pairs
    ]
    val_probs = [
        stable_sigmoid(_dot(weights, p.diff) / temperature)
        for p in val_pairs
    ]
    train_pair_metrics = evaluate_pairwise(train_probs, [p.label for p in train_pairs])
    val_pair_metrics = evaluate_pairwise(val_probs, [p.label for p in val_pairs])
    constant_metrics = evaluate_pairwise(
        [0.5] * len(val_pairs), [p.label for p in val_pairs]
    )
    heuristic_metrics = heuristic_baseline_metrics(
        train_pairs, val_pairs, heuristic_scale=heuristic_scale
    )
    val_listwise_metrics = evaluate_listwise(
        model, val_decisions, min_payoff_gap=min_payoff_gap
    )
    val_decision_metrics = evaluate_decisions(model, val_decisions)

    beats_constant_bce = (
        val_pair_metrics["bce"] < constant_metrics["bce"] - MIN_BCE_IMPROVEMENT
    )
    beats_constant_brier = (
        val_pair_metrics["brier"] < constant_metrics["brier"] - MIN_BRIER_IMPROVEMENT
    )
    clears_auc = val_pair_metrics["auc"] >= MIN_VAL_AUC
    beats_uniform_top1_nll = (
        val_listwise_metrics["top1_nll"]
        < val_listwise_metrics["uniform_top1_nll"] - MIN_TOP1_NLL_IMPROVEMENT
    )
    beats_heuristic_bce = val_pair_metrics["bce"] < heuristic_metrics["bce"] - 1e-4
    has_coverage = float(val_decision_metrics["coverage"]) >= min_coverage
    positive_gated_lift = float(val_decision_metrics["gated_lift_vs_expert"]) > 0.0

    gate_pass = (
        beats_constant_bce
        and beats_constant_brier
        and clears_auc
        and (beats_uniform_top1_nll if objective == "listwise" else True)
        and has_coverage
        and positive_gated_lift
    )

    top_weights = sorted(
        zip(feature_names, weights),
        key=lambda item: abs(item[1]),
        reverse=True,
    )[:10]

    def _split_stats(split: Sequence[Decision]) -> dict[str, object]:
        cands = [c for d in split for c in d.candidates]
        n_cands = max(len(cands), 1)
        mean_std = sum(c.payoff_std for c in cands) / n_cands
        mean_spread = sum(c.payoff_spread for c in cands) / n_cands
        repeats = sorted({d.rollout_repeats for d in split})
        stats: dict[str, object] = {
            "rollout_repeats": repeats[0] if len(repeats) == 1 else repeats,
            "mean_candidate_payoff_std": mean_std,
            "mean_candidate_payoff_spread": mean_spread,
        }
        if domain == "war-go-no-go":
            stats["scripted_war_decisions"] = sum(
                1 for d in split if d.scripted_target is not None
            )
        return stats

    report: dict[str, object] = {
        "domain": domain,
        "objective": objective,
        "schema": schema,
        "feature_count": len(feature_names),
        "seed": seed,
        "selected_l2": best_l2,
        "temperature": temperature,
        "min_probability": model.min_probability,
        "min_margin": model.min_margin,
        "tune_margin": tune_margin,
        "min_payoff_gap": min_payoff_gap,
        "cv_oof_loss_by_l2": cv_scores,
        "split": {
            "train_seeds": len({d.seed for d in train_decisions}),
            "val_seeds": len({d.seed for d in val_decisions}),
            "train_decisions": len(train_decisions),
            "val_decisions": len(val_decisions),
            "disjoint_verified": True,
        },
        "corpus_stats": {
            "train": _split_stats(train_decisions),
            "val": _split_stats(val_decisions),
        },
        "train_pairwise": train_pair_metrics,
        "val_pairwise": val_pair_metrics,
        "val_listwise": val_listwise_metrics,
        "val_constant_baseline": constant_metrics,
        "val_heuristic_baseline": heuristic_metrics,
        "val_decisions": val_decision_metrics,
        "checks": {
            "beats_constant_bce": beats_constant_bce,
            "beats_constant_brier": beats_constant_brier,
            "clears_auc": clears_auc,
            "beats_uniform_top1_nll": beats_uniform_top1_nll,
            "beats_heuristic_bce": beats_heuristic_bce,
            "has_coverage": has_coverage,
            "positive_gated_lift": positive_gated_lift,
        },
        "gate_pass": gate_pass,
        "top_standardized_weights": [
            {"feature": name, "weight": round(weight, 6)} for name, weight in top_weights
        ],
    }
    if margin_tuning:
        report["margin_oof_grid"] = margin_tuning
    return model, report


def build_artifact(model: RankerModel, report: dict[str, object]) -> dict[str, object]:
    payload: dict[str, object] = {
        "schema": model.schema,
        "feature_names": list(model.feature_names),
        "feature_means": list(model.feature_means),
        "feature_stds": list(model.feature_stds),
        "weights": list(model.weights),
        "bias": model.bias,
        "temperature": model.temperature,
    }
    if model.is_listwise:
        payload["min_margin"] = model.min_margin
    else:
        payload["min_probability"] = model.min_probability
    if model.domain in ("early-prod-queue", "mid-late-prod-queue"):
        # Each payoff is one override and then this much scripted play. The
        # controller makes no second override inside it.
        payload["horizon_turns"] = model.horizon_turns
    payload["training"] = report
    return payload


def _parse_seed_span(spec: str) -> tuple[int, int]:
    """Parse `START:COUNT` into `(start_seed, games)` with strict validation."""
    start_raw, sep, count_raw = spec.partition(":")
    if not sep:
        raise RankerTrainError(
            f"invalid seed span {spec!r}; expected START:COUNT (for example 910000:24)"
        )
    try:
        start = int(start_raw.strip())
        count = int(count_raw.strip())
    except ValueError as exc:
        raise RankerTrainError(f"invalid integer in seed span {spec!r}") from exc
    if start < 0 or count <= 0:
        raise RankerTrainError(f"seed span {spec!r} requires start >= 0 and count > 0")
    return start, count


def _ranker_cli_flag_for_domain(domain: str) -> str:
    if domain == "city-site":
        return "--city-ranker"
    if domain in ("early-prod-queue", "mid-late-prod-queue"):
        return "--prod-ranker"
    if domain == "war-go-no-go":
        return "--war-ranker"
    if domain == "peace-timing":
        return "--peace-ranker"
    raise RankerTrainError(f"unsupported DAgger ranker domain {domain!r}")


def run_dagger_rounds(
    *,
    corpus_bin: str | Path,
    work_dir: str | Path,
    out_path: str | Path,
    domain: str,
    profile: str,
    train_span: tuple[int, int],
    val_span: tuple[int, int],
    eval_span: tuple[int, int] | None = None,
    dagger_betas: Sequence[float] = (1.0, 0.5, 0.25),
    round_decay: float = 0.75,
    jobs: int = 6,
    rollout_repeats: int = 1,
    turns: int | None = None,
    horizon: int | None = None,
    tune_margin: bool = True,
    min_margin: float = DEFAULT_MIN_MARGIN,
    min_coverage: float = MIN_VAL_COVERAGE,
    min_payoff_gap: float = DEFAULT_MIN_PAYOFF_GAP,
    l2_grid: Sequence[float] = DEFAULT_L2_GRID,
    seed: int = 7,
    allow_nonimproving: bool = False,
    runner=None,
) -> dict[str, object]:
    """Execute multi-round DAgger collection, deduplicated aggregation, and screening.

    1. Verifies strict pairwise seed disjointness across `train_span`,
       `val_span`, and optional `eval_span`.
    2. Collects a clean expert validation corpus (`beta=1.0`) once on `val_span`.
    3. Iterates `beta_r` across `dagger_betas`:
       - Collects `round_{r}.jsonl` on `train_span` with the latest accepted
         ranker attached and `--dagger-beta beta_r`.
       - Deduplicates identical pre-override board states across `round_0..round_r`
         and applies geometric recency weights `round_decay ** (r - j)`.
       - Trains and evaluates a listwise v2 ranker on the fixed held-out
         validation corpus, promoting the round's ranker when `gate_pass` holds
         and held-out `gated_lift_vs_expert` improves or matches.
    4. Optionally runs `decision_corpus eval` on disjoint `eval_span` for the
       best promoted ranker.
    """
    # Keep the CLI's JSON stdout separate from the collector's progress.
    if runner is None:
        runner = partial(subprocess.run, stdout=sys.stderr)

    if not dagger_betas:
        raise RankerTrainError("dagger_betas must contain at least one round")
    for beta in dagger_betas:
        if not (0.0 <= beta <= 1.0 and math.isfinite(beta)):
            raise RankerTrainError(f"every DAgger beta must be in [0, 1]; got {beta}")
    if not (0.0 < round_decay <= 1.0 and math.isfinite(round_decay)):
        raise RankerTrainError("round_decay must be in (0, 1]")

    tr_start, tr_count = train_span
    va_start, va_count = val_span
    tr_set = set(range(tr_start, tr_start + tr_count))
    va_set = set(range(va_start, va_start + va_count))
    if len(tr_set) < 4 or len(va_set) < 2:
        raise RankerTrainError("DAgger requires >= 4 training seeds and >= 2 validation seeds")
    if not tr_set.isdisjoint(va_set):
        raise RankerTrainError("train_span and val_span overlap (seed leakage forbidden)")
    if eval_span is not None:
        ev_start, ev_count = eval_span
        ev_set = set(range(ev_start, ev_start + ev_count))
        if not ev_set.isdisjoint(tr_set) or not ev_set.isdisjoint(va_set):
            raise RankerTrainError("eval_span overlaps train_span or val_span")

    bin_path = Path(corpus_bin)
    work = Path(work_dir)
    work.mkdir(parents=True, exist_ok=True)

    def _common_collect_flags(start: int, games: int, out_jsonl: Path) -> list[str]:
        cmd = [
            str(bin_path),
            "collect",
            "--domain",
            domain,
            "--profile",
            profile,
            "--start-seed",
            str(start),
            "--games",
            str(games),
            "--jobs",
            str(jobs),
            "--rollout-repeats",
            str(rollout_repeats),
            "--out",
            str(out_jsonl),
        ]
        if turns is not None:
            cmd.extend(["--turns", str(turns)])
        if horizon is not None:
            cmd.extend(["--horizon", str(horizon)])
        return cmd

    val_jsonl = work / "val_expert.jsonl"
    res_val = runner(_common_collect_flags(va_start, va_count, val_jsonl), check=False)
    if getattr(res_val, "returncode", 1) != 0:
        raise RankerTrainError(f"decision_corpus validation collect failed (rc={res_val.returncode})")
    val_decisions = load_corpus([val_jsonl], domain=domain)

    round_files: list[Path] = []
    round_summaries: list[dict[str, object]] = []
    active_ranker_path: Path | None = None
    best_artifact: dict[str, object] | None = None
    best_round: int | None = None
    diagnostic_round: int | None = None
    best_lift: float | None = None
    ranker_flag = _ranker_cli_flag_for_domain(domain)

    for r_idx, beta in enumerate(dagger_betas):
        round_jsonl = work / f"train_round_{r_idx}.jsonl"
        cmd = _common_collect_flags(tr_start, tr_count, round_jsonl)
        if active_ranker_path is not None and beta < 1.0:
            cmd.extend([ranker_flag, str(active_ranker_path), "--dagger-beta", f"{beta:g}"])
        res_tr = runner(cmd, check=False)
        if getattr(res_tr, "returncode", 1) != 0:
            raise RankerTrainError(
                f"decision_corpus round {r_idx} collect failed (rc={res_tr.returncode})"
            )
        round_files.append(round_jsonl)
        weights_by_round = tuple(
            round_decay ** (r_idx - j) for j in range(len(round_files))
        )
        raw_total = sum(len(load_corpus([p], domain=domain)) for p in round_files)
        agg_train = load_corpus(
            round_files,
            domain=domain,
            round_weights=weights_by_round,
            dedup_dagger=True,
        )
        model, report = train_and_evaluate(
            agg_train,
            val_decisions,
            domain=domain,
            objective="listwise",
            l2_grid=l2_grid,
            min_payoff_gap=min_payoff_gap,
            min_margin=min_margin,
            min_coverage=min_coverage,
            tune_margin=tune_margin,
            seed=seed,
        )
        report["dagger_round"] = {
            "round": r_idx,
            "beta": beta,
            "round_weights": list(weights_by_round),
            "raw_decisions": raw_total,
            "deduped_decisions": len(agg_train),
            "duplicates_removed": raw_total - len(agg_train),
            "parent_ranker": str(active_ranker_path) if active_ranker_path else None,
        }
        round_ranker_path = work / f"ranker_round_{r_idx}.json"
        artifact = build_artifact(model, report)
        gate_ok = bool(report["gate_pass"])
        val_lift = float(report["val_decisions"]["gated_lift_vs_expert"])  # type: ignore[index]
        promoted = False
        if gate_ok or allow_nonimproving:
            round_ranker_path.write_text(
                json.dumps(artifact, indent=2) + "\n", encoding="utf-8"
            )
        if gate_ok and (best_lift is None or val_lift >= best_lift - 1e-12):
            best_lift = val_lift
            diagnostic_round = None
            best_round = r_idx
            best_artifact = artifact
            active_ranker_path = round_ranker_path
            promoted = True
        elif active_ranker_path is None and allow_nonimproving:
            diagnostic_round = r_idx
            best_artifact = artifact
            active_ranker_path = round_ranker_path

        round_summaries.append(
            {
                "round": r_idx,
                "beta": beta,
                "raw_decisions": raw_total,
                "deduped_decisions": len(agg_train),
                "gate_pass": gate_ok,
                "promoted": promoted,
                "min_margin": model.min_margin,
                "val_auc": report["val_pairwise"]["auc"],  # type: ignore[index]
                "val_coverage": report["val_decisions"]["coverage"],  # type: ignore[index]
                "val_gated_lift": val_lift,
            }
        )

    if best_artifact is None or active_ranker_path is None:
        summary_fail = {
            "domain": domain,
            "profile": profile,
            "promoted_round": None,
            "rounds": round_summaries,
        }
        (work / "dagger_summary.json").write_text(
            json.dumps(summary_fail, indent=2) + "\n", encoding="utf-8"
        )
        raise RankerTrainError(
            "no DAgger round cleared the held-out validation quality gate"
        )

    eval_report_path: str | None = None
    if eval_span is not None:
        ev_start, ev_count = eval_span
        ev_out = work / "unseen_eval.json"
        ev_cmd = [
            str(bin_path),
            "eval",
            "--profile",
            profile,
            "--start-seed",
            str(ev_start),
            "--games",
            str(ev_count),
            "--jobs",
            str(jobs),
            ranker_flag,
            str(active_ranker_path),
        ]
        if turns is not None:
            ev_cmd.extend(["--turns", str(turns)])
        # collect writes --out, but eval only writes --json. A zero
        # exit status alone cannot distinguish a missing or stale report.
        with tempfile.TemporaryDirectory(dir=work) as staging:
            fresh = Path(staging) / ev_out.name
            res_ev = runner([*ev_cmd, "--json", str(fresh)], check=False)
            if getattr(res_ev, "returncode", 1) != 0:
                raise RankerTrainError(
                    f"decision_corpus unseen eval failed (rc={res_ev.returncode})"
                )
            try:
                evaluated = json.loads(fresh.read_text(encoding="utf-8"))
            except (OSError, ValueError) as exc:
                raise RankerTrainError(f"missing or invalid unseen eval report: {exc}") from exc
            if (not isinstance(evaluated, dict) or evaluated.get("games") != ev_count
                    or evaluated.get("start_seed") != ev_start):
                raise RankerTrainError("unseen eval report does not match the requested seeds")
            fresh.replace(ev_out)
        eval_report_path = str(ev_out)

    dest = Path(out_path)
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = dest.with_name(dest.name + ".tmp")
    tmp.write_text(json.dumps(best_artifact, indent=2) + "\n", encoding="utf-8")
    tmp.replace(dest)

    summary = {
        "domain": domain,
        "profile": profile,
        "promoted_round": best_round,
        "diagnostic_round": diagnostic_round,
        "best_val_gated_lift": best_lift,
        "out_ranker": str(dest),
        "unseen_eval_report": eval_report_path,
        "rounds": round_summaries,
    }
    (work / "dagger_summary.json").write_text(
        json.dumps(summary, indent=2) + "\n", encoding="utf-8"
    )
    return summary


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--domain",
        choices=tuple(DOMAIN_SPECS.keys()),
        default="city-site",
        help="decision domain to train (default: city-site)",
    )
    parser.add_argument(
        "--objective",
        choices=("listwise", "pairwise"),
        default="listwise",
        help="training objective & gating mode: listwise (v2 softmax margin) or pairwise (v1)",
    )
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
    parser.add_argument("--out", required=True, help="output ranker JSON path")
    parser.add_argument("--val-fraction", type=float, default=0.25)
    parser.add_argument("--min-payoff-gap", type=float, default=DEFAULT_MIN_PAYOFF_GAP)
    parser.add_argument("--min-probability", type=float, default=DEFAULT_MIN_PROBABILITY)
    parser.add_argument("--min-margin", type=float, default=DEFAULT_MIN_MARGIN)
    parser.add_argument("--min-coverage", type=float, default=MIN_VAL_COVERAGE)
    parser.add_argument("--seed", type=int, default=7)
    parser.add_argument(
        "--l2-grid",
        default=",".join(f"{x:g}" for x in DEFAULT_L2_GRID),
        help="comma-separated L2 penalties for inner seed-grouped CV",
    )
    parser.add_argument(
        "--tune-margin",
        action="store_true",
        help="select listwise min_margin via leak-free training-seed OOF lift maximization",
    )
    parser.add_argument(
        "--round-weights",
        help="optional comma-separated per-file weights matching --train-data/--data order",
    )
    parser.add_argument(
        "--dedup-dagger",
        action="store_true",
        help="deduplicate identical pre-override board states across multi-round DAgger files",
    )
    parser.add_argument(
        "--dagger-betas",
        help="run multi-round DAgger collection & training with comma-separated betas (e.g. 1.0,0.5,0.25)",
    )
    parser.add_argument("--corpus-bin", help="path to compiled decision_corpus binary for --dagger-betas")
    parser.add_argument("--work-dir", help="working directory for --dagger-betas corpora and round artifacts")
    parser.add_argument("--profile", default="rhai-5-live", help="Deity profile for --dagger-betas")
    parser.add_argument("--train-seeds", help="START:COUNT training seed span for --dagger-betas")
    parser.add_argument("--val-seeds", help="START:COUNT disjoint validation seed span for --dagger-betas")
    parser.add_argument("--eval-seeds", help="optional START:COUNT disjoint unseen eval seed span")
    parser.add_argument("--round-decay", type=float, default=0.75, help="geometric recency weight across DAgger rounds")
    parser.add_argument("--jobs", type=int, default=6, help="worker threads for decision_corpus in --dagger-betas")
    parser.add_argument("--rollout-repeats", type=int, default=1, help="CRN rollout repeats for --dagger-betas")
    parser.add_argument("--turns", type=int, help="optional game turn cap for --dagger-betas")
    parser.add_argument("--horizon", type=int, help="optional rollout horizon override for --dagger-betas")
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
        l2_grid = tuple(
            float(tok.strip()) for tok in args.l2_grid.split(",") if tok.strip()
        )
        if not l2_grid:
            raise RankerTrainError("--l2-grid must contain at least one value")

        if args.dagger_betas:
            if not (args.corpus_bin and args.work_dir and args.train_seeds and args.val_seeds):
                raise RankerTrainError(
                    "--dagger-betas requires --corpus-bin, --work-dir, --train-seeds, and --val-seeds"
                )
            betas = tuple(
                float(tok.strip()) for tok in args.dagger_betas.split(",") if tok.strip()
            )
            summary = run_dagger_rounds(
                corpus_bin=args.corpus_bin,
                work_dir=args.work_dir,
                out_path=args.out,
                domain=args.domain,
                profile=args.profile,
                train_span=_parse_seed_span(args.train_seeds),
                val_span=_parse_seed_span(args.val_seeds),
                eval_span=_parse_seed_span(args.eval_seeds) if args.eval_seeds else None,
                dagger_betas=betas,
                round_decay=args.round_decay,
                jobs=args.jobs,
                rollout_repeats=args.rollout_repeats,
                turns=args.turns,
                horizon=args.horizon,
                tune_margin=args.tune_margin,
                min_margin=args.min_margin,
                min_coverage=args.min_coverage,
                min_payoff_gap=args.min_payoff_gap,
                l2_grid=l2_grid,
                seed=args.seed,
                allow_nonimproving=args.allow_nonimproving,
            )
            if args.json:
                print(json.dumps(summary, indent=2, sort_keys=True))
            elif summary["promoted_round"] is None:
                print(
                    f"DAgger [{args.domain}/{args.profile}]: diagnostic round {summary['diagnostic_round']} "
                    f"(no round passed) -> {summary['out_ranker']}"
                )
            else:
                print(
                    f"DAgger [{args.domain}/{args.profile}]: promoted round {summary['promoted_round']} "
                    f"(val gated_lift={summary['best_val_gated_lift']:+.4f}) -> {summary['out_ranker']}"
                )
            return 0

        round_weights: tuple[float, ...] | None = None
        if args.round_weights:
            round_weights = tuple(
                float(tok.strip()) for tok in args.round_weights.split(",") if tok.strip()
            )

        if args.train_data or args.val_data:
            if not (args.train_data and args.val_data):
                raise RankerTrainError(
                    "--train-data and --val-data must be supplied together"
                )
            if args.data:
                raise RankerTrainError(
                    "do not combine --data with --train-data/--val-data"
                )
            train_decisions = load_corpus(
                args.train_data,
                domain=args.domain,
                round_weights=round_weights,
                dedup_dagger=args.dedup_dagger,
            )
            val_decisions = load_corpus(args.val_data, domain=args.domain)
        elif args.data:
            all_decisions = load_corpus(
                args.data,
                domain=args.domain,
                round_weights=round_weights,
                dedup_dagger=args.dedup_dagger,
            )
            train_decisions, val_decisions = split_by_seed(
                all_decisions, args.val_fraction
            )
        else:
            raise RankerTrainError(
                "supply --data or both --train-data and --val-data"
            )

        model, report = train_and_evaluate(
            train_decisions,
            val_decisions,
            domain=args.domain,
            objective=args.objective,
            l2_grid=l2_grid,
            min_payoff_gap=args.min_payoff_gap,
            min_probability=args.min_probability,
            min_margin=args.min_margin,
            min_coverage=args.min_coverage,
            tune_margin=args.tune_margin,
            seed=args.seed,
        )
        gate_pass = bool(report["gate_pass"])
        if not gate_pass and not args.allow_nonimproving:
            if args.json:
                print(json.dumps(report, indent=2, sort_keys=True))
            else:
                vp = report["val_pairwise"]
                cp = report["val_constant_baseline"]
                vl = report["val_listwise"]
                vd = report["val_decisions"]
                print(
                    f"GATE FAIL [{args.domain}/{args.objective}]: "
                    f"val BCE {vp['bce']:.4f} vs const {cp['bce']:.4f}, "
                    f"Brier {vp['brier']:.4f} vs {cp['brier']:.4f}, "
                    f"AUC {vp['auc']:.4f}, "
                    f"top1_NLL {vl['top1_nll']:.4f} vs unif {vl['uniform_top1_nll']:.4f}, "
                    f"cov {vd['coverage']:.1%}, gated_lift {vd['gated_lift_vs_expert']:+.5f}",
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
            vl = report["val_listwise"]
            vd = report["val_decisions"]
            sp = report["split"]
            print(
                f"disjoint split [{args.domain}/{args.objective}]: "
                f"train={sp['train_seeds']} seeds ({sp['train_decisions']} dec) | "
                f"val={sp['val_seeds']} seeds ({sp['val_decisions']} dec) | "
                f"l2={report['selected_l2']:g} T={report['temperature']:.3f}"
            )
            print(
                f"val pairwise: BCE={vp['bce']:.4f} (heur={hp['bce']:.4f}, const={cp['bce']:.4f}) | "
                f"Brier={vp['brier']:.4f} (heur={hp['brier']:.4f}, const={cp['brier']:.4f}) | "
                f"AUC={vp['auc']:.4f} (heur={hp['auc']:.4f}) | "
                f"acc={vp['pairwise_accuracy']:.1%} (heur={hp['pairwise_accuracy']:.1%})"
            )
            print(
                f"val listwise: top1_NLL={vl['top1_nll']:.4f} (unif={vl['uniform_top1_nll']:.4f}) | "
                f"top1_Brier={vl['top1_brier']:.4f} (unif={vl['uniform_top1_brier']:.4f}) | "
                f"top1_acc={vl['top1_accuracy']:.1%}"
            )
            print(
                f"val decisions: coverage={vd['coverage']:.1%} ({vd['overrides']}/{vd['decisions']}) | "
                f"ranked_lift={vd['ranked_lift_vs_expert']:+.4f} | "
                f"gated_lift={vd['gated_lift_vs_expert']:+.4f} | "
                f"W/T/L={vd['override_outcomes']['positive']}/{vd['override_outcomes']['tied']}/{vd['override_outcomes']['negative']} | "
                f"gate={'PASS' if gate_pass else 'DIAGNOSTIC'}"
            )
            print(f"wrote {dest}")
        return 0
    except RankerTrainError as err:
        print(f"error: {err}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
