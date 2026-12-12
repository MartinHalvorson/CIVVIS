#!/usr/bin/env python3
"""Price one strategy bit on the same map, with all other assignments held fixed.

    python3 tools/gene_replay_pairs.py --original worker.jsonl flips/*.json

Choose the games and one measured seat per game before inspecting outcomes.
Use the original binary and flags. Each flip is a gene_screen --replay-flip
document. The original can be a batch (including concatenated workers), or
a gene_screen --replay-game document. Repeat --original for more inputs.
No rows are written. Timings from separate runs are not paired speed trials.
"""
from __future__ import annotations

import argparse
from collections import Counter
import gzip
import json
import math
from pathlib import Path
import re
import statistics
import sys


def require(condition, message):
    if not condition:
        raise ValueError(message)


def integer(n):
    return type(n) is int and n >= 0


def text_input(path):
    if path.suffix == ".gz":
        return gzip.open(path, "rt", encoding="utf-8")
    return path.open(encoding="utf-8")


def canonical(data):
    return json.dumps(data, sort_keys=True, allow_nan=False, separators=(",", ":"))


def worker(header):
    """Headers must match exactly within each pair. Workers may split the same run."""
    counts = {"batch", "start_seed", "victory_mask_games", "difficulty_games", "rival_games"}
    return canonical({k: v for k, v in header.items() if k not in counts})


def check_replay(doc):
    h, game, seed = doc["header"], doc["game"], doc["seed"]
    start, size, players = h["start_seed"], doc["batch_games"], h["players"]
    b = h["batch"]
    require(h["kind"] == "header" and h["all_seats"] is True and h["design"] == "independent"
            and not h["contested_field"], "expected an independent screen without pinned seats")
    for key in ("binary_sha256", "genes_sha256"):
        require(re.fullmatch("[a-f0-9]{64}", h["build"][key]), f"missing build identity {key}")
    require(all(map(integer, (game, seed, start, size, players))) and players >= 2
            and game < size and start + game == seed, "bad worker index or seed")
    rivals = h.get("rival_chairs", 0)
    require(integer(rivals) and rivals < players and bool(rivals) == bool(h["rivals"]),
            "bad rival count")
    require(b["seed_first"] == start and b["seed_last"] == start + size - 1
            and b["target_games"] == size and b["target_seats"] == size * (players - rivals),
            "inconsistent batch range or seat count")
    genes = h["genes"]
    require(isinstance(genes, list) and genes and all(isinstance(g, str) and g for g in genes)
            and len(set(genes)) == len(genes) == len(h["prior"]), "bad gene columns")


def seats(header, game, rows):
    """Check the result once per game and keep only assignments and paired measures."""
    n, width = header["players"], len(header["genes"])
    rival = {(game + i) % n for i in range(header.get("rival_chairs", 0))}
    seed = header["start_seed"] + game
    result, roster = None, {}
    for r in rows:
        i, bits = r["seat"], r["genome"]
        require(integer(i) and i < n and i not in roster, f"invalid or duplicate seat {i}")
        require(integer(r["game"]) and integer(r["seed"]) and r["game"] == game
                and r["seed"] == seed, "wrong row seed or index")
        require(r["kind"] == ("rival" if i in rival else "game"), "wrong seat type")
        fixed = i in rival and r["rival_mix"] != "random"
        require(isinstance(bits, str) and len(bits) == (0 if fixed else width)
                and not set(bits) - {"0", "1"}, "invalid genome")
        require(r["civ"] and (r["player_target"] or i in rival), "missing civilization or target")
        win, winner, turn = r["win"], r["winner"], r["turn"]
        require(winner is None or (integer(winner) and winner < n), "invalid winner")
        require(win is (i == winner) and integer(turn) and 0 < turn <= header["turns"],
                "inconsistent win or turn")
        share = r["score_share"]
        require(type(share) in (float, int) and 0 <= share <= 1, "invalid score share")
        blocked = r.get("victories_off", [])
        require(isinstance(blocked, list) and all(isinstance(s, str) for s in blocked),
                "invalid victory mask")
        mask = tuple(blocked)
        current = (winner, r["victory"], turn, mask, r["difficulty"])
        require(result is None or current == result, "inconsistent seat results or settings")
        result = current
        assignment = (r["civ"], r["player_target"], mask, r["difficulty"],
                      r.get("rival_mix"), r.get("rival_target"))
        roster[i] = (assignment, bits, (win, share, turn))
    require(len(roster) == n, f"expected {n} distinct seats for seed {seed}")
    return roster


def original_rows(paths, wanted):
    """Select by map seed, even when the file is in completion order."""
    for path in paths:
        header = None
        with text_input(path) as source:
            for line in source:
                r = json.loads(line)
                if r["kind"] == "header":
                    header = r
                elif r["kind"] == "gene_screen_replay" and "flip" not in r:
                    check_replay(r)
                    require(r["seed"] in wanted, "unpaired replay")
                    yield r["header"], r["seed"], r["rows"]
                    header = None
                else:
                    require(header is not None and r["kind"] in ("game", "rival"),
                            "expected original worker rows or an unmodified replay")
                    if r["seed"] in wanted:
                        yield header, r["seed"], [r]


def check_selection(plan, tag, wanted):
    expected = {}
    for seed, seat in plan["seats"]:
        require(integer(seed) and integer(seat) and seed not in expected,
                "expected one seat per seed in the plan")
        expected[seed] = seat
    actual = {seed: change["seat"] for seed, (_, _, change, _) in wanted.items()}
    require(plan["gene"] == tag and actual == expected, "flips do not match the planned gene and seats")


def pairs(originals, flips, plan=None):
    headers, wanted = {}, {}
    config = tag = None
    for path in flips:
        with text_input(path) as f:
            doc = json.load(f)
        require(doc["kind"] == "gene_screen_replay_flip", f"expected flipped replay in {path}")
        check_replay(doc)
        h, seed, game = doc["header"], doc["seed"], doc["game"]
        change = doc["flip"]
        gene, seat = change["tag"], change["seat"]
        require(seed not in wanted, f"more than one flip on seed {seed}")
        require(tag is None or gene == tag, "multiple genes in one comparison")
        require(gene in h["genes"] and all(gene not in family for family in h["families"]),
                "unknown or versioned gene")
        require(integer(seat) and seat < h["players"]
                and (seat - game) % h["players"] >= h.get("rival_chairs", 0),
                "expected a measured seat")
        require(type(change["before"]) is bool and change["after"] is (not change["before"]),
                "expected a single Boolean toggle")
        signature = worker(h)
        require(config is None or config == signature, "different builds or screen settings")
        config, tag = signature, gene
        # Intern repeated worker headers instead of retaining every report and trajectory.
        ref = headers.setdefault(h["start_seed"], h)
        require(h == ref, "conflicting worker headers")
        wanted[seed] = (ref, game, change, seats(h, game, doc["rows"]))
    require(wanted, "no flips")
    if plan is not None:
        check_selection(plan, tag, wanted)

    pending, complete = {}, {}
    for header, seed, rows in original_rows(originals, wanted):
        h, game, change, after = wanted[seed]
        require(seed not in complete, f"duplicate original for seed {seed}")
        if seed not in pending:
            require(canonical(header) == canonical(h), f"worker header mismatch for seed {seed}")
            pending[seed] = (header, [])
        owner, selected = pending[seed]
        require(owner is header, f"original game split across workers for seed {seed}")
        selected.extend(rows)
        if len(selected) < h["players"]:
            continue
        before = seats(h, game, selected)
        del pending[seed]
        seat, col = change["seat"], h["genes"].index(tag)
        for i, (assignment, bits, _) in before.items():
            require(assignment == after[i][0], f"changed assignment on seed {seed}, seat {i}")
            if i == seat:
                require(bits[col] == str(int(change["before"])), f"wrong starting bit on seed {seed}")
                bits = bits[:col] + str(int(change["after"])) + bits[col + 1:]
            require(bits == after[i][1], f"unexpected genome on seed {seed}, seat {i}")
        original, flipped = before[seat][2], after[seat][2]
        off, on = (flipped, original) if change["before"] else (original, flipped)
        _, target, mask, difficulty, _, _ = before[seat][0]
        complete[seed] = (off, on, change["before"], target, "+".join(mask) or "none", difficulty)
    if len(complete) != len(wanted):
        raise ValueError(f"missing or incomplete original for seed {min(wanted.keys() - complete.keys())}")
    return tag, json.loads(config)["build"]["binary_sha256"], [complete[s] for s in sorted(complete)]


def exact(gains, losses):
    """Two-sided exact McNemar test, conditional on discordant pairs."""
    n = gains + losses
    term = tail = 1
    for i in range(1, min(gains, losses) + 1):
        term = term * (n - i + 1) // i
        tail += term
    return min(1.0, (2 * tail) / (1 << n))


def report(tag, binary, comparisons):
    off, on, starts, targets, masks, difficulty = zip(*comparisons)
    n = len(off)
    gains = sum(not a[0] and b[0] for a, b in zip(off, on))
    losses = sum(a[0] and not b[0] for a, b in zip(off, on))

    def delta(column, scale):
        values = [(b[column] - a[column]) * scale for a, b in zip(off, on)]
        return {"mean": statistics.mean(values),
                "paired_se": statistics.stdev(values) / math.sqrt(n) if n > 1 else None}

    return {
        "kind": "gene_replay_comparison", "gene": tag, "binary_sha256": binary,
        "games": n, "original_on": sum(starts), "targets": Counter(targets),
        "victories_off": Counter(masks), "difficulty": Counter(difficulty),
        "wins_off": sum(a[0] for a in off), "wins_on": sum(b[0] for b in on),
        "gained": gains, "lost": losses, "win_change_pp": 100 * (gains - losses) / n,
        "exact_p_two_sided": exact(gains, losses),
        "score_share_change_pp": delta(1, 100), "turn_change": delta(2, 1),
    }


def main(argv=None):
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--original", required=True, action="append", type=Path)
    parser.add_argument("--plan", type=Path, help="check the gene and [seed, seat] list against a JSON plan")
    parser.add_argument("flips", nargs="+", type=Path)
    args = parser.parse_args(argv)
    try:
        plan = None
        if args.plan:
            plan = json.loads(args.plan.read_text(encoding="utf-8"))
            require(isinstance(plan, dict), "expected a plan object")
        summary = report(*pairs(args.original, args.flips, plan))
    except (OSError, EOFError, KeyError, TypeError, ValueError, AttributeError) as e:
        parser.error(str(e))
    print(json.dumps(summary, indent=2, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    main()
