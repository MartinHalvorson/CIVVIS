#!/usr/bin/env python3
"""Measure changed deployment choices on a later independent screen.

Compare two saved gene ledgers with the same fresh rows. Each changed
singleton or exclusive family gets one vote. A positive value favors the
new choice. This estimates marginal effects among randomized neighbors.
The joint strength of the two fixed deployments needs a separate trial.
"""
from __future__ import annotations

import argparse
from array import array
import hashlib
import json
import math
from pathlib import Path

if __package__:
    from . import gene_replay_pairs as pairs
    from .gene_replay_plan import workers
else:
    import gene_replay_pairs as pairs
    from gene_replay_plan import workers

require = pairs.require


def end_of_training(source):
    """A deadline can leave holes. Exclude the full reservation even then."""
    profile = source["profile"]
    start, players = profile["start_seed"], profile["players"]
    seats = source["seats"]
    require(all(map(pairs.integer, (start, players, seats))) and players > 0 and seats > 0,
            "invalid ledger window")
    if profile.get("design") != "independent":
        # Historical foldovers have different seat accounting. Even one
        # distinct seed per recorded seat gives a conservative upper bound.
        return start + seats
    batch = source.get("batch", {})
    require(not batch.get("partial") or "target_seats" in batch,
            "missing partial batch reservation")
    reserved = batch.get("target_seats", seats)
    require(profile["all_seats"] is True and pairs.integer(reserved)
            and reserved >= seats and reserved % players == 0,
            "invalid independent batch reservation")
    return start + reserved // players


def ledger(path):
    raw = path.read_bytes()
    data = json.loads(raw)
    require(data["kind"] == "gene_ledger", "expected a gene ledger")
    genes = data["rules"]["deployment_genome"]
    require(isinstance(genes, list) and all(isinstance(g, str) and g for g in genes)
            and len(set(genes)) == len(genes), "invalid deployment genome")
    require(isinstance(data["sources"], list) and isinstance(data["reporting_batches"], list),
            "invalid ledger sources")
    sources = data["sources"] + data["reporting_batches"]
    require(sources, "missing ledger sources")
    return set(genes), max(map(end_of_training, sources)), hashlib.sha256(raw).hexdigest()


class Arm:
    """Per-map totals retain the covariance between seats and between decisions."""

    def __init__(self, tag):
        self.tag = tag
        self.count = array("I")
        self.wins = array("I")
        self.shares = array("d")

    def add(self, results):
        self.count.append(len(results))
        self.wins.append(sum(v[0] for v in results))
        self.shares.append(math.fsum(v[1] for v in results))

    def measure(self, totals, scale):
        n = sum(self.count)
        require(sum(c > 0 for c in self.count) >= 2,
                f"need at least two games in each arm, including {self.tag or 'none'}")
        mean = math.fsum(totals) / n
        return mean * scale, [(s - mean * c) * scale / n for c, s in zip(self.count, totals)]


class Decision:
    def __init__(self, group, columns, prior, old, new):
        self.columns = [(tag, columns[tag]) for tag in group]
        self.arms = []
        none = 1 - math.fsum(prior[i] for _, i in self.columns)
        require(none >= -1e-12, f"impossible family probabilities for {group}")
        for genome in (old, new):
            active = genome.intersection(group)
            require(len(active) <= 1, f"multiple deployed versions of {group}")
            tag = next(iter(active), None)
            p = none if tag is None else prior[columns[tag]]
            require(0 < p < 1, f"unavailable comparison arm in {group}")
            self.arms.append(Arm(tag))

    def record(self, seats):
        before, after = self.arms
        buckets = {before.tag: [], after.tag: []}
        for _, bits, result in seats:
            selected = None
            for tag, i in self.columns:
                if bits[i] == "1":
                    require(selected is None, f"simultaneous versions of {tag}")
                    selected = tag
            # A third version belongs to neither arm.
            if selected in buckets:
                buckets[selected].append(result)
        for arm in self.arms:
            arm.add(buckets[arm.tag])


def choices(header, old, new):
    columns = {tag: i for i, tag in enumerate(header["genes"])}
    missing = (old ^ new) - columns.keys()
    require(not missing, f"changed settings missing from the screen: {sorted(missing)}")
    prior = header["prior"]
    require(all(type(p) in (int, float) and 0 <= p <= 1 for p in prior), "invalid draw prior")
    families = {}
    for family in header["families"]:
        require(isinstance(family, list) and len(family) >= 2, "invalid family")
        for tag in family:
            require(tag in columns and tag not in families, "unknown or repeated family member")
            families[tag] = tuple(family)
    groups = {families.get(tag, (tag,)) for tag in old ^ new}
    require(groups, "the two deployments are identical")
    return [Decision(group, columns, prior, old, new) for group in sorted(groups)]


def estimate(point, influence):
    games = len(influence)
    se = math.sqrt(math.fsum(v * v for v in influence) * games / (games - 1))
    bounds = [point - 1.96 * se, point + 1.96 * se] if se else None
    return dict(change=point, se=se, ci95=bounds)


def summarize(decisions, turns, cpu):
    games = len(turns)
    metrics = {
        "win_pp": (100, lambda arm: arm.wins),
        "share_pp": (100, lambda arm: arm.shares),
        "turns": (1, lambda arm: [n * t for n, t in zip(arm.count, turns)]),
    }
    if len(cpu) == games:
        metrics["cpu_ms_per_turn"] = (
            1000, lambda arm: [n * t for n, t in zip(arm.count, cpu)])
    pooled = {key: [0.0] * games for key in metrics}
    individual = []
    for choice in decisions:
        old, new = choice.arms
        row = dict(family=[tag for tag, _ in choice.columns], before=old.tag, after=new.tag,
                   before_seats=sum(old.count), after_seats=sum(new.count))
        for k, (scale, totals) in metrics.items():
            a, left = old.measure(totals(old), scale)
            b, right = new.measure(totals(new), scale)
            change = [y - x for x, y in zip(left, right)]
            row[k] = dict(before=a, after=b, **estimate(b - a, change))
            for i, amount in enumerate(change):
                pooled[k][i] += amount
        individual.append(row)
    # Average the influences inside each game before squaring. Changes
    # often use exactly the same winning seat, especially in small fields.
    n = len(decisions)
    average = {k: estimate(math.fsum(v[k]["change"] for v in individual) / n,
                           [x / n for x in pooled[k]]) for k in metrics}
    return dict(average=average, decisions=individual)


def compare(before, after, paths):
    old, old_end, old_sha = ledger(before)
    new, new_end, new_sha = ledger(after)
    start = max(old_end, new_end)
    windows, seen = {}, set()
    turns, cpu = array("I"), array("d")
    profile = None
    for header, rows in workers(paths):
        if rows is None:
            require(not header["rivals"], "expected independent draws for all seats")
            require(header["start_seed"] >= start,
                    f"evaluation must start after all training windows, at seed {start} or later")
            pairs.register(windows, header)
            if profile is None:
                profile = pairs.worker(header)
                decisions = choices(header, old, new)
            require(pairs.worker(header) == profile, "different builds, probabilities or settings")
            continue
        seed = rows[0]["seed"]
        require(seed not in seen, f"repeated seed {seed}")
        seats = pairs.seats(header, rows[0]["game"], rows)
        seen.add(seed)
        first = rows[0]
        require(first["victory"] not in first.get("victories_off", []), "disabled victory")
        turns.append(first["turn"])
        seconds = first.get("cpu_secs")
        require(all(r.get("cpu_secs") == seconds for r in rows), "inconsistent CPU time")
        if seconds is not None:
            require(type(seconds) in (int, float) and math.isfinite(seconds) and seconds >= 0,
                    "invalid CPU time")
            if seconds > 0:
                cpu.append(seconds / first["turn"])
        for choice in decisions:
            choice.record(seats.values())
    require(len(seen) >= 2, "need at least two complete evaluation games")
    return dict(before_sha256=old_sha, after_sha256=new_sha, evaluation_min_seed=start,
                binary_sha256=header["build"]["binary_sha256"], games=len(seen),
                seats=header["players"] * len(seen), workers=len(windows),
                first_seed=min(seen), last_seed=max(seen),
                **summarize(decisions, turns, cpu))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--before", required=True, type=Path, help="Earlier gene ledger JSON")
    parser.add_argument("--after", required=True, type=Path, help="Proposed gene ledger JSON")
    parser.add_argument("rows", type=Path, nargs="+", help="Later independent JSONL workers or archive")
    args = parser.parse_args(argv)
    try:
        result = compare(args.before, args.after, args.rows)
        print(json.dumps(result, allow_nan=False, indent=2))
    except (OSError, KeyError, ValueError, TypeError, IndexError, OverflowError) as exc:
        parser.error(f"invalid deployment comparison ({exc})")


if __name__ == "__main__":
    main()
