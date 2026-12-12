#!/usr/bin/env python3
"""Estimate how a screened gene changes a quantity recorded for each seat.

Current tournaments draw a separate genome for every seat. Report the
on-minus-off difference in the metric's own units and cluster its standard
error by game. Target, mask and prerequisite filters use only assignments
made before play. Repeated --requires options must all be satisfied.
A final tech or city count also depends on how long a game lasted.

Old foldover files still use the original matched-seat estimator and scale.
Their on-minus-off difference is twice the +/-1 coefficient.

    python3 tools/gene_quantity_contrast.py RUN.jsonl --metric techs
    python3 tools/gene_quantity_contrast.py RUN.jsonl --metric win --self-test
"""
from __future__ import annotations

import argparse
import json
import math
from collections import defaultdict
from pathlib import Path

if __package__:
    from .gene_report_targets import _mask_key, _target_name
else:
    from gene_report_targets import _mask_key, _target_name

# `win` is a bool on the row; every other axis is already numeric.
BOOL_METRICS = {"win", "alive", "founded_religion", "inquisition"}


def _records(path):
    with Path(path).open(encoding="utf-8") as stream:
        for line in stream:
            if line.strip():
                yield json.loads(line)


def read(paths, *, metric=None):
    """Read repeated worker headers. The CLI keeps only the requested quantity.

    Legacy appended columns are read against each window's own names.
    Independent draws must agree on columns and probabilities. Pooling a
    different prior can make a change in the field look like a gene effect.
    """
    genes, rows = None, []
    independent = profile = None
    for path in paths:
        current = None
        for row in _records(path):
            if row.get("kind") == "header":
                now = row.get("design") == "independent"
                if independent is not None and now != independent:
                    raise SystemExit("cannot pool independent and paired designs")
                independent = now
                current = row["genes"]
                shorter, longer = sorted((genes or [], current), key=len)
                if genes is not None and longer[: len(shorter)] != shorter:
                    raise SystemExit(
                        "refusing to pool rows whose gene lists disagree on "
                        "order: position i would mean two different genes"
                    )
                genes = longer
                if independent:
                    screened = frozenset(row.get("screened", current))
                    if len(set(current)) != len(current) or not screened.issubset(current):
                        raise SystemExit("invalid gene list or screened tags")
                    # Workers can cover different seed windows of the same setup.
                    draw = {k: v for k, v in row.items()
                            if k not in {"start_seed", "build", "batch", "victory_mask_games"}}
                    if profile is not None and draw != profile:
                        raise SystemExit("cannot pool different independent draws or setups")
                    profile = draw
            elif row.get("kind") == "game":
                if current is None:
                    raise SystemExit("a game row before any header")
                if metric is not None:
                    # A full victory trace may occupy tens of kilobytes per seat.
                    keys = ("seed", "arm", "pair", "seat", "genome",
                            "player_target", "victories_off", metric)
                    row = {key: row[key] for key in keys if key in row}
                row["_genes"] = current
                if independent:
                    row["_screened"] = screened
                    row["_families"] = profile.get("families")
                rows.append(row)
    if genes is None:
        raise SystemExit("no header row. Supply a gene_screen --out file")
    return genes, rows


def seat_pairs(rows):
    """Complete (arm 0, arm 1) pairs, keyed by the seed and seat they share."""
    by_key = defaultdict(dict)
    for row in rows:
        by_key[(row["seed"], row["seat"])][row["arm"]] = row
    return [(v[0], v[1]) for v in by_key.values() if 0 in v and 1 in v]


def value(row, metric):
    raw = row[metric]
    return float(raw) if metric not in BOOL_METRICS else (1.0 if raw else 0.0)


def contrast(pairs, genes, metric, gene):
    """(estimate, standard error, z, clusters) for one gene on one axis.

    The estimate is per unit of the +/-1 coding, so the on-minus-off difference
    a screen prints is twice it.

    The sign is read against each row's own header (see `read`), so a window
    written before the gene existed contributes nothing rather than reading
    some other gene's bit.
    """
    per_cluster = defaultdict(list)
    for arm0, arm1 in pairs:
        names = arm0.get("_genes", genes)
        if gene not in names:
            continue
        index = names.index(gene)
        sign = 1.0 if arm0["genome"][index] == "1" else -1.0
        per_cluster[arm0["pair"]].append(
            (value(arm0, metric) - value(arm1, metric)) * sign / 2.0
        )
    means = [sum(v) / len(v) for v in per_cluster.values()]
    n = len(means)
    if n < 2:
        return None
    mean = sum(means) / n
    variance = sum((v - mean) ** 2 for v in means) / (n - 1)
    se = math.sqrt(variance / n)
    return mean, se, (mean / se if se > 0 else 0.0), n


def independent_games(rows, metric, *, target=None, mask=None):
    """Keep the seats of each game together, even across input segments."""
    games = defaultdict(list)
    masks, seen = {}, set()
    for row in rows:
        key = row["seed"], row.get("arm", 0)
        seat = key, row["seat"]
        if seat in seen:
            raise SystemExit(f"duplicate game seat {seat}")
        seen.add(seat)
        try:
            dealt = _mask_key(row)
        except ValueError as error:
            raise SystemExit(f"invalid victory mask in game {key}") from error
        if masks.setdefault(key, dealt) != dealt:
            raise SystemExit(f"inconsistent victory masks for game {key}")
        if mask is not None and mask != dealt:
            continue
        if target is not None and _target_name(row.get("player_target")) != target:
            continue
        genome = row["genome"]
        if len(genome) != len(row["_genes"]) or genome.strip("01"):
            raise SystemExit(f"invalid genome on seat {seat}")
        number = row.get(metric)
        if not isinstance(number, (int, float)) or not math.isfinite(number):
            raise SystemExit(f"missing or nonnumeric {metric!r} on seat {seat}")
        games[key].append((genome, float(number)))
    if not games:
        raise SystemExit("no measured seats match the requested filters")
    return list(games.values())


def independent_contrast(games, column):
    """The screen's unadjusted slope and clustered sandwich error, on minus off."""
    return _fit(games, column, keep_scores=False)[0]


def _fit(games, column, *, keep_scores):
    """Return the contrast and each game's contribution to its clustered error.

    In the two-group regression, a seat contributes its residual divided
    by its own arm's seat count, with a minus sign for the off arm. Sum
    within games before squaring so shared outcomes keep their covariance.
    """
    cells = []
    n_on = n_off = 0
    count = 0
    sum_on = sum_off = 0.0
    binary = True
    for game in games:
        # Keep the game aligned with its other seats in the complementary
        # group. Empty groups contribute zero to the joint sandwich.
        if game:
            count += 1
        on = off = 0
        y_on = y_off = 0.0
        for genome, outcome in game:
            if genome[column] == "1":
                on += 1
                y_on += outcome
            else:
                off += 1
                y_off += outcome
            binary = binary and outcome in (0.0, 1.0)
        n_on += on
        n_off += off
        sum_on += y_on
        sum_off += y_off
        cells.append((on, off, y_on, y_off))
    if not n_on or not n_off:
        return None, None
    a, b = sum_on / n_on, sum_off / n_off
    # gene_screen requires ten spare rows beyond the intercept and slope.
    if n_on + n_off < 12 or count < 2:
        return (a - b, math.inf, n_on, n_off), None
    scores = (
        (y_on - on * a) / n_on - (y_off - off * b) / n_off
        for on, off, y_on, y_off in cells
    )
    if keep_scores:
        scores = list(scores)
    variance = math.fsum(x ** 2 for x in scores) * count / (count - 1)
    if binary and (not sum_on or not sum_off):
        # Match GeneColumn::empty_arm_floor when one arm saw no events.
        floor = (a * (1 - a) / n_on + b * (1 - b) / n_off) * (n_on + n_off) / count
        variance = max(variance, floor)
    # The binary floor is a marginal safeguard. It supplies no joint
    # covariance when a cell has only one outcome.
    if not keep_scores or (binary and (a in (0, 1) or b in (0, 1))):
        scores = None
    return (a - b, math.sqrt(variance), n_on, n_off), scores


def conditional_contrast(games, column, requirements):
    """Compare the gene's on-minus-off differences with and without prerequisites.

    Each requirement is a group of alternative columns. Each game can have
    seats on both sides, so subtract the two contributions within the game
    before squaring. Adding marginal variances would lose their covariance.
    """
    met, missing = [], []
    for game in games:
        if not game:
            continue
        met.append([])
        missing.append([])
        for genome, outcome in game:
            eligible = all(any(genome[c] == "1" for c in group) for group in requirements)
            (met if eligible else missing)[-1].append((genome, outcome))
    yes, met_scores = _fit(met, column, keep_scores=True)
    no, missing_scores = _fit(missing, column, keep_scores=True)
    difference = None
    if yes is not None and no is not None:
        se = math.inf
        if met_scores is not None and missing_scores is not None:
            count = len(met)
            variance = math.fsum((i - j) ** 2 for i, j in zip(met_scores, missing_scores))
            se = math.sqrt(variance * count / (count - 1))
        difference = yes[0] - no[0], se
    return [(sum(map(bool, group)), sum(map(len, group)), fit)
            for group, fit in ((met, yes), (missing, no))], difference


def report_conditional(args, genes, row, wanted, games):
    if len(wanted) != 1 or wanted[0] not in row["_screened"]:
        raise SystemExit("--requires needs one screened treatment in --genes")
    gene = wanted[0]
    families = row["_families"]
    if families is None:
        # Older independent headers omitted the list of version families.
        if __package__:
            from .genes import families_of
        else:
            from genes import families_of
        families = families_of(genes)
    if any(gene in family for family in families):
        raise SystemExit("choose an unversioned treatment to keep other versions out of its off arm")
    indices = {tag: i for i, tag in enumerate(genes)}
    requirements = []
    for option in args.requires:
        tags = [part.strip() for part in option.split(",")]
        for tag in tags:
            if tag not in indices:
                raise SystemExit(f"unknown prerequisite {tag!r}")
            if tag == gene:
                raise SystemExit("a treatment cannot be its own prerequisite")
        requirements.append([indices[tag] for tag in tags])
    groups, difference = conditional_contrast(games, indices[gene], requirements)
    points = args.self_test and args.metric == "win"
    scale = 100 if points else 1
    units = "win percentage points" if points else args.metric
    conditions = " and ".join("(" + " or ".join(genes[i] for i in g) + ")" for g in requirements)
    print(f"{gene} · {units} · on minus off · clustered by game")
    print(f"Prerequisites {conditions}")
    for label, (count, seats, fit) in zip(("Met", "Missing"), groups):
        prefix = f"{label:<8} {count} games · {seats} seats"
        if fit is None:
            print(f"{prefix} · no two-arm comparison")
        else:
            delta, se, on, off = fit
            print(f"{prefix} · {on} on · {off} off · {scale * delta:+.6f} · SE {scale * se:.6f}")
    if difference is not None:
        delta, se = difference
        print(f"Interaction (met minus missing) · {scale * delta:+.6f} · SE {scale * se:.6f}")
        if not math.isfinite(se):
            print("Interaction error unresolved with sparse or constant binary cells")
    return 0


def report_independent(args, genes, rows, wanted):
    games = independent_games(rows, args.metric, target=args.target, mask=args.mask)
    if args.requires:
        return report_conditional(args, genes, rows[0], wanted, games)
    selected = set(wanted) & rows[0]["_screened"]
    results = []
    for column, gene in enumerate(genes):
        if gene not in selected:
            continue
        fit = independent_contrast(games, column)
        if fit is not None:
            delta, se, on, off = fit
            z = delta / se if se > 0 and math.isfinite(se) else 0.0
            results.append((z, gene, delta, se, on, off))
    width = max(32, max(map(len, selected), default=0))
    game_label = "game" if len(games) == 1 else "games"
    print(f"{len(games)} {game_label} · {sum(map(len, games))} measured seats · "
          f"{args.metric} · on minus off · clustered by game")
    head = f"{'gene':<{width}}{'difference':>14}{'se':>12}{'z':>9}{'on':>9}{'off':>9}"
    points = args.self_test and args.metric == "win"
    print(head + ("   win Δpp    se pp" if points else ""))
    for z, gene, delta, se, on, off in sorted(results, key=lambda x: -x[0]):
        line = f"{gene:<{width}} {delta:>13.6f}{se:>12.6f}{z:>9.2f}{on:>9}{off:>9}"
        if points:
            line += f"{100 * delta:>10.3f}{100 * se:>9.3f}"
        print(line)
    if not results:
        print("(no requested screened gene varied in these rows)")
    return 0


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("run", nargs="+", help="gene_screen --out JSONL file(s)")
    ap.add_argument("--metric", default="techs")
    ap.add_argument("--target", type=_target_name,
                    help="assigned player target for an independent screen, e.g. score")
    ap.add_argument("--mask",
                    help="victories disabled in an independent game, e.g. none or diplomatic+religious")
    ap.add_argument("--genes", help="comma-separated; default every screened gene")
    ap.add_argument("--requires", action="append", metavar="TAG[,TAG...]",
                    help="compare one unversioned gene with and without these prerequisites. "
                         "Accept any tag within a group and require every repeated group")
    ap.add_argument(
        "--self-test",
        action="store_true",
        help="for independent win rows show the screen's percentage points too. "
        "For paired runs show twice the signed coefficient",
    )
    args = ap.parse_args(argv)

    genes, rows = read(args.run, metric=args.metric)
    if not rows:
        raise SystemExit("no measured game rows")
    wanted = [tag.strip() for tag in args.genes.split(",")] if args.genes else genes
    if "_screened" in rows[0]:
        return report_independent(args, genes, rows, wanted)
    if args.requires:
        ap.error("--requires needs independent draws")
    if args.target is not None or args.mask is not None:
        ap.error("--target and --mask require independent draws")
    pairs = seat_pairs(rows)
    # A gene held at baseline all run has no sign to read; skip it silently.
    varying = [
        g
        for g in wanted
        if g in genes
        and len(
            {
                r["genome"][r.get("_genes", genes).index(g)]
                for r in rows
                if g in r.get("_genes", genes)
            }
        )
        > 1
    ]
    print(f"{len(pairs)} complete seat-pairs · metric {args.metric}")
    results = []
    for gene in varying:
        got = contrast(pairs, genes, args.metric, gene)
        if got:
            results.append((got[2], gene, *got))
    results.sort(key=lambda row: -row[0])

    head = f"{'gene':<32}{'Δ' + args.metric:>11}{'±se':>9}{'z':>8}"
    if args.self_test:
        head += f"{'on−off':>10}"
    print(head + "   pairs")
    for z, gene, mean, se, _z, n in results:
        flag = "**" if abs(z) >= 2.5 else ("*" if abs(z) >= 2 else "")
        line = f"{gene:<32}{mean:>+11.3f}{se:>9.3f}{z:>+8.2f}"
        if args.self_test:
            line += f"{2 * mean:>+10.3f}"
        print(f"{line} {flag:<2}  {n}")
    if not results:
        print("(no gene varied in these rows)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
