#!/usr/bin/env python3
"""Compare one independently drawn strategy on fresh games, accounting for the starting draw.

    python3 tools/gene_assignment_control.py --train earlier.jsonl --gene TAG later.jsonl

Choose the gene and any subgroup before inspecting the later games. The two
estimates use the same seats. The second subtracts an earlier screen's forecast
of seat strength, made without the tested bit anywhere on the map. Independent
assignment gives this forecast the same expectation in both arms. A bad forecast
can increase uncertainty. Always inspect both estimates and their game-level
errors. This diagnostic does not set the ledger or correct for searching tags.
"""
from __future__ import annotations

import argparse
from collections import defaultdict
import json
import math
from pathlib import Path
from typing import NamedTuple

if __package__:
    from . import gene_replay_pairs as pairs, gene_replay_plan as plan
    from .gene_quantity_contrast import independent_contrast
    from .gene_report_targets import _mask_key, _target_name
else:
    import gene_replay_pairs as pairs
    import gene_replay_plan as plan
    from gene_quantity_contrast import independent_contrast
    from gene_report_targets import _mask_key, _target_name

require = pairs.require


class Seat(NamedTuple):
    civ: str
    target: str
    mask: str
    genome: str
    value: float


def screen(paths, metric, minimum=0):
    """Keep only the selected outcome, assignments and genomes. Check reserved seeds too."""
    windows, games = {}, {}
    profile = None
    for header, rows in plan.workers(paths):
        if rows is None:
            pairs.register(windows, header)
            require(not header["rivals"], "need random genomes in every chair")
            require(header["start_seed"] >= minimum, "evaluation overlaps or precedes training")
            if profile is None:
                profile = pairs.worker(header)
            require(profile == pairs.worker(header), "inconsistent workers within a screen")
            continue
        seed = rows[0]["seed"]
        require(seed not in games, "repeated seed")
        pairs.seats(header, rows[0]["game"], rows)
        require(rows[0]["victory"] not in rows[0].get("victories_off", []), "disabled victory")
        games[seed] = [
            Seat(r["civ"], _target_name(r["player_target"]), _mask_key(r), r["genome"], r[metric])
            for r in sorted(rows, key=lambda r: r["seat"])
        ]
    require(len(games) >= 2, "need at least two complete games")
    end = max(w["batch"]["seed_last"] for w in windows.values()) + 1
    return next(iter(windows.values())), [games[k] for k in sorted(games)], end


def random_columns(header):
    related = {tag for group in header["families"] for tag in group}
    screened = set(header["screened"])
    result = {}
    for i, (tag, p) in enumerate(zip(header["genes"], header["prior"])):
        require(type(p) in (int, float) and 0 <= p <= 1, "invalid prior")
        if tag in screened and tag not in related and 0 < p < 1:
            result[tag] = i
    return result


def smooth(seats, keys, values, prior, weight):
    totals = defaultdict(float)
    counts = defaultdict(int)
    for seat, value in zip(seats, values):
        key = keys(seat)
        totals[key] += value
        counts[key] += 1
    return {k: (v + weight * prior) / (counts[k] + weight) for k, v in totals.items()}


def probabilities(logits):
    high = max(logits)
    weights = [math.exp(v - high) for v in logits]
    total = sum(weights)
    return [w / total for w in weights]


class Forecast:
    """A nuisance model. Its inputs on new games are fixed before play starts."""

    def __init__(self, header, games, gene):
        chairs = header["players"]
        self.base = 1 / chairs
        self.power = chairs / (chairs - 1)
        seats = [seat for game in games for seat in game]
        # Shrink small mask/target and civilization groups toward the field.
        self.lanes = smooth(seats, lambda s: (s.mask, s.target),
                            (s.value for s in seats), self.base, 100)
        self.civs = smooth(seats, lambda s: s.civ,
                           (s.value - self.lanes[s.mask, s.target] for s in seats), 0, 150)
        # Select large historical signals only to predict strength. This
        # threshold and shrinkage are tuning constants, never a test result.
        error = [s.value - v for game in games
                 for s, v in zip(game, probabilities(self.logits(game)))]
        mean = math.fsum(error) / len(error)
        sd = math.sqrt(math.fsum((r - mean) ** 2 for r in error) / len(error))
        self.effects = {}
        for tag, col in random_columns(header).items():
            if tag == gene:
                continue
            n = 0
            total = 0.0
            for seat, r in zip(seats, error):
                if seat.genome[col] == "1":
                    n += 1
                    total += r
            m = len(error) - n
            if n and m:
                effect = (total - n * mean) * (1 / n + 1 / m)
                if abs(effect) > 3.5 * sd * math.sqrt(1 / n + 1 / m):
                    self.effects[tag] = 0.85 * effect

    def logits(self, game):
        return [self.power * math.log(self.lanes.get((s.mask, s.target), self.base) *
                                     max(0.01, self.base + self.civs.get(s.civ, 0)))
                for s in game]

    def predict(self, game, controls):
        # Normalize over all chairs, including opponents outside the subgroup.
        # Centering each bit by its draw probability would add the same
        # constant to every logit and cancels in this normalization.
        return probabilities([
            start + self.power * len(game) * sum(effect for j, effect in controls
                                                if seat.genome[j] == "1")
            for start, seat in zip(self.logits(game), game)
        ])


def estimate(games, column):
    result = independent_contrast(games, column)
    require(result is not None, "need both treatment arms")
    value, se, on, off = result
    require(math.isfinite(se), "too few games or seats to estimate uncertainty")
    return dict(change_pp=100 * value, se_pp=100 * se, on=on, off=off)


def compare(training, evaluation, gene, metric="win", target=None, mask=None, requires=()):
    require(metric in ("win", "score_share"), "expected win or score_share")
    earlier, history, end = screen(training, metric)
    current, games, _ = screen(evaluation, metric, end)
    require(earlier["players"] == current["players"], "different numbers of seats")
    columns = random_columns(current)
    require(gene in columns, "need a screened, independently randomized singleton")
    needs = plan.prerequisites(current, gene, requires)
    model = Forecast(earlier, history, gene)
    chosen = {tag: v for tag, v in model.effects.items() if tag in columns}
    controls = [(columns[tag], v) for tag, v in chosen.items()]
    raw, adjusted = [], []
    for game in games:
        expected = model.predict(game, controls)
        selected = [(s, v) for s, v in zip(game, expected)
                    if (target is None or s.target == _target_name(target))
                    and (mask is None or s.mask == mask)
                    and all(any(s.genome[j] == "1" for j in group) for group in needs)]
        if selected:
            raw.append([(s.genome, s.value) for s, _ in selected])
            adjusted.append([(s.genome, s.value - v) for s, v in selected])
    column = columns[gene]
    observed = estimate(raw, column)
    # A residual can vary even when all the actual outcomes in an arm
    # coincide. Do not give that arm a spurious precision comparison.
    for bit in "01":
        support = {y for game in raw for g, y in game if g[column] == bit}
        require(len(support) >= 2, "need outcome variation in both arms")
    controlled = estimate(adjusted, column)
    require(min(controlled["se_pp"], observed["se_pp"]) > 0, "degenerate game errors")
    return dict(gene=gene, metric=metric, target=target, mask=mask, requires=requires,
                training_binary=earlier["build"]["binary_sha256"], training_games=len(history),
                evaluation_min_seed=end, binary=current["build"]["binary_sha256"],
                evaluation_games=len(games), eligible_games=len(raw), predictors=chosen,
                raw=observed, adjusted=controlled,
                variance_ratio=(observed["se_pp"] / controlled["se_pp"]) ** 2)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--train", type=Path, required=True, action="append",
                        help="Earlier independent screen. Repeat for workers of this screen.")
    parser.add_argument("--gene", required=True)
    parser.add_argument("--metric", choices=["win", "score_share"], default="win")
    parser.add_argument("--target", help="Assigned target")
    parser.add_argument("--mask", help="Victory settings, e.g. diplomatic+religious")
    parser.add_argument("--requires", action="append", default=[], metavar="TAG[,TAG...]")
    parser.add_argument("rows", type=Path, nargs="+")
    a = parser.parse_args(argv)
    try:
        report = compare(a.train, a.rows, a.gene, a.metric, a.target, a.mask, a.requires)
        print(json.dumps(report, indent=2, sort_keys=True, allow_nan=False))
    except (OSError, EOFError, KeyError, IndexError, ValueError, TypeError, OverflowError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
