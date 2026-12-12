#!/usr/bin/env python3
"""Compare a gene repair on identical independent, all-seat tournament draws.

Run gene_screen --genes TAG on both builds with the same settings and seeds.
Pass the two complete --out files, in order, to this command. Each seed is
one paired observation, including all its seats. A map with every seat on or
every seat off has no within-map contrast. A changed all-off map is an error.

    python3 tools/gene_revision.py old.jsonl new.jsonl
    python3 tools/gene_revision.py old.jsonl.gz new.jsonl.gz --metric science --at-turn 100
    python3 tools/gene_revision.py old-off.jsonl new-off.jsonl --expect-identical
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import math
import re
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path

if __package__:
    from .gene_report_targets import _mask_key
else:
    from gene_report_targets import _mask_key


def check(condition, message):
    if not condition:
        raise ValueError(message)


@dataclass(frozen=True)
class Seat:
    assignment: tuple
    on: bool
    outcome: bytes
    value: float | None


def measurement(row, metric, turn):
    if turn is not None:
        marks = [m for m in row["trajectory"] if m["turn"] == turn]
        check(len(marks) <= 1, f"duplicate checkpoint at turn {turn}")
        if not marks:
            return None
        row = marks[0]
    value = row[metric]
    check(isinstance(value, (int, float)) and math.isfinite(value),
          f"{metric} must be a finite number or a boolean")
    return float(value) * (100 if metric == "win" else 1)


def read(path, metric, turn, identical):
    """Keep only the assignments, chosen outcome and gameplay fingerprint per seat."""
    games = defaultdict(dict)
    endings = {}
    opener = gzip.open if path.suffix == ".gz" else open
    with opener(path, "rt", encoding="utf-8") as stream:
        records = (json.loads(line) for line in stream if line.strip())
        h = next(records, {})
        check(h.get("kind") == "header" and h["design"] == "independent" and h["all_seats"],
              "expected one independent all-seat screen per file")
        build = h["build"]
        check(build["dirty"] is False and re.fullmatch("[0-9a-f]{40}", build["commit"])
              and all(re.fullmatch("[0-9a-f]{64}", build[k]) for k in ("binary_sha256", "genes_sha256")),
              "need a clean build with source, binary and registry hashes")
        genes, prior = h["genes"], h["prior"]
        check(len(set(genes)) == len(genes) == len(prior), "ambiguous genome columns")
        if h.get("deployment_genome"):
            check(identical and not h["screened"], "use --expect-identical with deployment controls")
            gene = None
        else:
            check(len(h["screened"]) == 1, "use --genes with one tag")
            gene = h["screened"][0]
            check(gene in genes and 0 < prior[genes.index(gene)] < 1, "target gene is fixed")
        check(all(p in (0, 1) for tag, p in zip(genes, prior) if tag != gene),
              "another gene also varies")
        # Compare whole strings even for the fixed columns. Matching a draw
        # across the two files alone would miss a broken background in both.
        off, on = ("".join(bit if tag == gene else str(int(p)) for tag, p in zip(genes, prior))
                   for bit in ("0", "1"))
        n, start, batch = h["players"], h["start_seed"], h["batch"]
        count = batch["target_games"]
        check(n >= 2 and count > 0 and batch["target_seats"] == n * count
              and batch["seed_first"] == start and batch["seed_last"] == start + count - 1,
              "expected a contiguous batch")
        for row in records:
            check(row["kind"] == "game" and "arm" not in row, "unexpected segment or paired design")
            seed, seat, genome = row["seed"], row["seat"], row["genome"]
            check(seed in range(start, start + count) and row["game"] == seed - start
                  and seat in range(n), f"unexpected game or seat at {seed}/{seat}")
            check(seat not in games[seed], f"duplicate seat at {seed}/{seat}")
            check(genome in (on, off), f"wrong background at {seed}/{seat}")
            mask = _mask_key(row)
            winner = row.get("winner")
            check((winner is None or winner in range(n)) and row["win"] == (winner == seat),
                  f"inconsistent winner at {seed}/{seat}")
            result = (winner, row.get("victory"), row["turn"], row["difficulty"], mask)
            check(endings.setdefault(seed, result) == result, f"inconsistent game rows at {seed}")
            assignment = (row["civ"], row["player_target"], row["difficulty"], mask)
            value = None if identical else measurement(row, metric, turn)
            for field in ("cpu_secs", "secs"):
                row.pop(field, None)
            digest = hashlib.sha256(json.dumps(row, sort_keys=True, allow_nan=False).encode()).digest()
            games[seed][seat] = Seat(assignment, gene is not None and genome == on, digest, value)
    check(len(games) == count and all(len(game) == n for game in games.values()),
          "incomplete batch or missing seats")
    return h, gene, games


def estimate(pairs):
    """Fixed map intercepts. Each tuple holds weight and the two within-map contrasts."""
    total = sum(w for w, _, _ in pairs)
    if not total:
        return None
    before = sum(w * a for w, a, _ in pairs) / total
    after = sum(w * b for w, _, b in pairs) / total
    delta = after - before
    # Linearize the ratio of sums once per independent map. Differencing
    # first retains the covariance from reusing each draw in the two builds.
    residual = sum((w * (b - a - delta)) ** 2 for w, a, b in pairs)
    n = len(pairs)
    se = math.sqrt(n / (n - 1) * residual) / total if n > 1 else None
    return dict(before=before, after=after, change=delta, paired_se=se)


def compare(before, after, metric="win", turn=None, identical=False):
    check(metric not in {"cpu_secs", "secs", "turn", "seed", "seat", "winner", "game"},
          "choose a seat outcome")
    check(turn is None or turn > 0, "checkpoint turn must be positive")
    check(turn is None or metric != "win", "a checkpoint needs a trajectory metric such as science")
    old, gene, left = read(before, metric, turn, identical)
    new, _, right = read(after, metric, turn, identical)
    a, b = old.pop("build"), new.pop("build")
    check(old == new and a["genes_sha256"] == b["genes_sha256"],
          "different tournament settings, seed ranges or registries")
    check(a["binary_sha256"] != b["binary_sha256"], "both arms used the same executable")
    pairs, changed, missing, all_off, all_on = [], 0, 0, 0, 0
    for seed in sorted(left):
        x, y = left[seed], right[seed]
        for i, seat in x.items():
            check(seat.assignment == y[i].assignment and seat.on == y[i].on,
                  f"assignment or genome changed at {seed}/{i}")
        different = any(seat.outcome != y[i].outcome for i, seat in x.items())
        changed += different
        count = sum(s.on for s in x.values())
        all_off += count == 0
        all_on += count == len(x)
        check(not different or (count and not identical), f"control diverged at seed {seed}")
        if identical or count in (0, len(x)):
            continue
        if any(s.value is None for game in (x, y) for s in game.values()):
            missing += 1
            continue

        def contrast(game):
            enabled = sum(s.value for s in game.values() if s.on)
            disabled = sum(s.value for s in game.values() if not s.on)
            return enabled / count - disabled / (len(game) - count)

        weight = count * (len(x) - count) / len(x)
        pairs.append((weight, contrast(x), contrast(y)))
    check(identical or turn is None or pairs, "no mixed pairs at this checkpoint")
    return dict(gene=gene, builds=[a, b], first_seed=min(left), last_seed=max(left),
                metric=None if identical else ("win_pp" if metric == "win" else metric),
                turn=turn, games=len(left), changed=changed, all_off=all_off, all_on=all_on,
                missing_checkpoint=missing, informative=len(pairs), contrast=estimate(pairs))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--metric", help="seat outcome, default win (percentage points)")
    parser.add_argument("--at-turn", type=int, help="read the metric from this trajectory checkpoint")
    parser.add_argument("--expect-identical", action="store_true", help="require every gameplay row to match")
    parser.add_argument("--json", action="store_true", help="print machine-readable results")
    args = parser.parse_args(argv)
    if args.expect_identical and (args.metric or args.at_turn is not None):
        parser.error("--expect-identical checks the entire game and takes no measurement options")
    try:
        result = compare(args.before, args.after, args.metric or "win", args.at_turn, args.expect_identical)
    except (OSError, ValueError, TypeError, KeyError, EOFError) as exc:
        parser.error(str(exc))
    if args.json:
        print(json.dumps(result, allow_nan=False))
        return
    label = result["gene"] or "deployment"
    print(label, "·", " → ".join(b["commit"][:10] for b in result["builds"]),
          "· seeds {first_seed}–{last_seed}".format(**result))
    print("{games} paired maps · {changed} changed · {all_off} all off · {all_on} all on".format(**result))
    if args.expect_identical:
        print("All recorded gameplay matched.")
        return
    print("{informative} informative pairs · {missing_checkpoint} missing a checkpoint".format(**result))
    fit = result["contrast"]
    if not fit:
        print("No within-map contrast. No estimate.")
        return
    se = fit["paired_se"]
    name = result["metric"] + (f" at turn {args.at_turn}" if args.at_turn else "")
    print(name, "· on minus off {before:+.4f} → {after:+.4f} · change {change:+.4f}".format(**fit),
          "· paired SE", f"{se:.4f}" if se is not None else "unresolved")
    if not result["changed"]:
        print("No recorded gameplay changed. This sample cannot demonstrate a repair.")


if __name__ == "__main__":
    main()
