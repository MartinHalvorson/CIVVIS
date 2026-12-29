#!/usr/bin/env python3
"""Recalculate the December 29 paired results from their two portable CSV files.

Only Python 3.10+ and its standard library are needed. Run from any directory.
These checks verify the published game pairs against the aggregate contrasts.
Game settings and effective rule lists require the original simulator rows.
"""
import csv
import gzip
import math
import statistics
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent


def require(value, context):
    if not value:
        raise ValueError(context)


def number_matches(record, field, value):
    saved = float(record[field])
    require(math.isfinite(saved) and abs(saved - value) < 1e-6,
            (record["run"], record["rule"], field, saved, value))


def exact_win_interval(gains, losses, count):
    """Enclose the product q(2p - 1) with two exact binomial intervals."""
    def lower(k, n):
        if k == 0:
            return 0.0
        # Solve P(Binomial(n, value) >= k) = 0.0125 by bisection.
        # Pair counts here are at most 1,000. Use log masses for small tails.
        coeffs = [math.log(math.comb(n, j)) for j in range(k)]
        left, right = 0.0, 1.0
        for _ in range(50):
            value = (left + right) / 2
            a, b = math.log(value), math.log1p(-value)
            cdf = math.fsum(math.exp(logc + j*a + (n-j)*b)
                            for j, logc in enumerate(coeffs))
            if cdf > 0.9875:
                left = value
            else:
                right = value
        return (left + right) / 2

    flips = gains + losses
    q = lower(flips, count), 1 - lower(count-flips, count)
    p = lower(gains, flips), 1 - lower(losses, flips)
    corners = [100 * r * (2*x - 1) for r in q for x in p]
    return min(corners), max(corners)


def verify(meta, rows):
    run = meta["run"], meta["rule"]
    n = len(rows)
    starts = [int(x) for x in meta["start_seeds"].split()]
    stride = int(meta["maps_per_block"])
    source_check = meta["category"] == "code check"
    expected = {start+i for start in starts for i in range(stride)}
    require(len(expected) == n == int(meta["pairs"]), (run, "size"))
    require(expected == {int(row["seed"]) for row in rows}, (run, "seeds"))
    for row in rows:
        seed, game, block = map(int, (row["seed"], row["game"], row["block"]))
        if source_check:
            require(seed-game == starts[0] and block == game % (stride//16),
                    (run, seed, "slice"))
        else:
            require(0 <= block < len(starts) and seed-game == starts[block],
                    (run, seed, "block"))
        if meta["civilization"]:
            require(row["civ"] == meta["civilization"], (run, seed, "civ"))
        if "science" in meta["profile"]:
            require(row["target"] == "science", (run, seed, "target"))
        for arm in ("base", "test"):
            require(row[arm+"_win"] in ("0", "1"), (run, seed, "win"))
        require(row["changed"] in ("0", "1"), (run, seed, "changed"))

    def values(field):
        return [(float(row["base_"+field]), float(row["test_"+field]))
                for row in rows if row["base_"+field] and row["test_"+field]]

    def measure(field, data):
        number_matches(meta, field+"_n", len(data))
        number_matches(meta, field+"_mean", statistics.fmean(data))
        number_matches(meta, field+"_se", statistics.stdev(data)/math.sqrt(len(data)))

    won = values("win")
    gains = sum(a < b for a, b in won)
    losses = sum(a > b for a, b in won)
    number_matches(meta, "gained", gains)
    number_matches(meta, "lost", losses)
    number_matches(meta, "changed_rows", sum(int(row["changed"]) for row in rows))
    number_matches(meta, "base_wins", sum(x for x, y in won))
    number_matches(meta, "test_wins", sum(y for x, y in won))
    number_matches(meta, "delta_pp", 100*(gains - losses)/n)
    number_matches(meta, "se_pp", 100*statistics.stdev(y-x for x, y in won)/math.sqrt(n))
    low, high = exact_win_interval(gains, losses, n)
    number_matches(meta, "lower95_pp", low)
    number_matches(meta, "upper95_pp", high)
    flips = gains + losses
    tail = sum(math.comb(flips, j) for j in range(min(gains, losses)+1)) / 2**flips
    number_matches(meta, "exact_p", min(1, 2*tail))
    for key in ("turn", "cities_lost", "cities_lost_100", "production_100", "science_100"):
        measure(key, [y-x for x, y in values(key)])
    for key in ("cpu_secs", "secs"):
        rate = [100*math.log((y/t1)/(x/t0)) for (x,y), (t0,t1)
                in zip(values(key), values("turn"), strict=True)]
        measure("log_"+key+"_per_turn_pct", rate)


def main():
    with (ROOT/"comparisons.csv").open(newline="") as stream:
        all_rows = list(csv.DictReader(stream))
    contrasts = {(row["run"], row["rule"]): row for row in all_rows}
    require(len(contrasts) == len(all_rows) > 0, "duplicate or empty table")
    keep = {"seed", "block", "game", "target", "civ", "changed"}
    keep.update(arm+"_"+key for arm in ("base", "test") for key in
                ("turn", "win", "cities_lost", "cities_lost_100",
                 "production_100", "science_100", "cpu_secs", "secs"))
    records = defaultdict(list)
    seeds = set()
    with gzip.open(ROOT/"paired-games.csv.gz", "rt", newline="") as stream:
        for row in csv.DictReader(stream):
            seeds.add(int(row["seed"]))
            records[row["run"], row["rule"]].append({k: row[k] for k in keep})
    require(records.keys() == contrasts.keys(), "contrast lists disagree")
    for key, meta in contrasts.items():
        verify(meta, records[key])
    n = sum(map(len, records.values()))
    print(f"Verified {len(contrasts):,} contrasts using {n:,} paired comparisons on {len(seeds):,} distinct seeds.")


if __name__ == "__main__":
    main()
