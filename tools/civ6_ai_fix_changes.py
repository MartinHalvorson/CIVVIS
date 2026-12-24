#!/usr/bin/env python3
"""EXPERIMENT, never merged: five open changes to CIVVIS AI fix, measured in the same games.

One change at a time costs a pair of games per start. Here every computer seat holds a
random half of the changes, and the second game from the same save holds the other half.
So each seat, with the same leader on the same land, is seen with and without each of
them, and every pair says something about all five.

    python3 tools/civ6_ai_fix_changes.py deals --pairs 6    # what to play
    python3 tools/civ6_ai_fix_changes.py report             # read the games on this host

`deals` prints one line a game: the environment that writes the hands into this checkout's
trial build, and the options to add to the usual self-play command. Play both games of a
pair from one save, and the next pair from another. All five computer seats play AI fix.

`report` compares each seat with itself across its pair, on a log scale, less what the two
games differ by as a whole, and fits the changes together. A number is what a change adds
to a seat that holds an average half of the others, against rivals of the same kind. A
change made for one opening is judged on the seats that have it: one in five for conquest,
so those two need the most games. It does not say how much sooner a table that has it everywhere sees a winner: whoever
passes needs one ordinary game against `main` for that.
"""

from __future__ import annotations

import argparse
import math
import os
import sys
from pathlib import Path
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_ai_fix_bench as bench  # noqa: E402
from civ6_ai_fix_screen import inverse  # noqa: E402
from civ6_control import rivals  # noqa: E402

CHANGES = {"s": "#9150 Settlers and Traders", "g": "#9176 second government", "c": "#9202 siege units",
           "w": "#9201 early Writing", "r": "#9207 the conqueror's research"}
#: The openings a change is about. The rest play the same with and without it, so they
#: say nothing about it. The save decides the openings: both games of a pair have the same.
OPENINGS = {"c": ("siege",), "w": ("tourist", "swing"), "r": ("siege",)}
SEATS = bench.COMPUTER_SEATS
MARKS = (50, 75, 100, 125, 150)
METRICS = ("cities", "science", "culture", "techs", "military", "score")


def hands(index: int, seed: int = 0) -> dict[int, str]:
    """What each seat holds in game `index` (from 0). Games 2n and 2n+1 are complements."""
    held = {letter: bench.deal(index, f"{seed}:{letter}") for letter in CHANGES}
    return {seat: "".join(letter for letter in CHANGES if seat in held[letter]) for seat in SEATS}


def written(held: dict[int, str]) -> str:
    return ",".join(f"{seat}={letters}" for seat, letters in held.items())


def stamp(held: dict[int, str]) -> str:
    """The build a game with these hands reports: the hands are part of its scripts."""
    with patch.dict(os.environ, {"CIVVIS_AI_FIX_DEAL": written(held)}):
        script = rivals.files()["CivvisRivals.lua"]
    return script.split('"', 2)[1]


def opening(game: dict, seat: int) -> str:
    """`holy` from the first `holy|moonshot|34|0` the seat kept in its memory."""
    plans = (game["turns"][turn].get(seat, {}).get("fix") for turn in sorted(game["turns"]))
    return next((plan.split("|")[0] for plan in plans if plan), "")


def side(letter: str, game: dict, seat: int) -> float:
    """+1 with the change, -1 without it, 0 for a seat it is not about."""
    if letter in OPENINGS and opening(game, seat) not in OPENINGS[letter]:
        return 0.0
    return 1.0 if letter in game["held"][seat] else -1.0


def pairs(games: list[dict], count: int, seed: int = 0) -> list[tuple[dict, dict]]:
    """Both games of each pair, from the builds they report. A game played twice counts once."""
    seen = {}
    for game in games:
        if not game["problem"]:
            seen.setdefault(game["build"], game)
    found = [tuple(seen.get(stamp(hands(2 * n + half, seed))) for half in (0, 1)) for n in range(count)]
    return [({**one, "held": hands(2 * n, seed)}, {**two, "held": hands(2 * n + 1, seed)})
            for n, (one, two) in enumerate(found) if one and two]


def fit(rows: list[list[tuple[list[float], float]]]) -> dict[str, tuple[float, float]] | None:
    """Least squares over the seats of each pair, less the pair's own mean: (value, 95% reach)."""
    k, flat = len(CHANGES), []
    for pair in rows:
        means = [sum(x[i] for x, _ in pair) / len(pair) for i in range(k)]
        level = sum(y for _, y in pair) / len(pair)
        flat += [([v - m for v, m in zip(x, means)], y - level) for x, y in pair]
    free = len(flat) - len(rows) - k
    if free < 1:
        return None
    inv = inverse([[sum(x[i] * x[j] for x, _ in flat) for j in range(k)] for i in range(k)])
    if inv is None:
        return None
    xy = [sum(x[i] * y for x, y in flat) for i in range(k)]
    beta = [sum(inv[i][j] * xy[j] for j in range(k)) for i in range(k)]
    noise = sum((y - sum(b * v for b, v in zip(beta, x))) ** 2 for x, y in flat) / free
    t = bench.T95[free - 1] if free <= len(bench.T95) else 1.96
    return {letter: (beta[i], t * math.sqrt(noise * inv[i][i])) for i, letter in enumerate(CHANGES)}


def read(both: list[tuple[dict, dict]], turn: int, metric: str) -> tuple[int, dict | None]:
    rows = []
    for one, two in both:
        if turn not in one["turns"] or turn not in two["turns"]:
            continue
        pair = []
        for seat in SEATS:
            a, b = (bench.seat_value(game["turns"][turn], seat, metric) for game in (one, two))
            if a and b:
                # +1 where the first game of the pair had the change, -1 where the second did.
                pair.append(([side(letter, one, seat) for letter in CHANGES], math.log(a / b)))
        if len(pair) > 1:
            rows.append(pair)
    return len(rows), fit(rows)


def report(both: list[tuple[dict, dict]]) -> str:
    lines = [f"{len(both)} pairs of games from one save each"]
    for letter, name in CHANGES.items():
        won = [side(letter, game, game["winner"]) > 0 for pair in both for game in pair
               if game["winner"] in SEATS and side(letter, game, game["winner"])]
        about = f" (openings: {', '.join(OPENINGS[letter])})" if letter in OPENINGS else ""
        lines.append(f"\n{letter}  {name}{about}: holders won {sum(won)} of {len(won)}, even odds {len(won) / 2:.1f}")
        for turn in MARKS:
            for metric in METRICS:
                count, found = read(both, turn, metric)
                if found is None:
                    continue
                value, reach = found[letter]
                star = "  *" if abs(value) > reach else ""
                lines.append(f"    {metric:9} t{turn:<4}{bench.percent(value):+6.0%}   {bench.percent(value - reach):+6.0%} to "
                             f"{bench.percent(value + reach):+.0%}   {count} pairs{star}")
    failed = sorted({why for pair in both for game in pair for why in game.get("failed") or ()})
    return "\n".join(lines + [f"an order failed: {why}" for why in failed])


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="command", required=True)
    for name in ("deals", "report"):
        one = sub.add_parser(name)
        one.add_argument("--pairs", type=int, default=6 if name == "deals" else 24)
        one.add_argument("--seed", type=int, default=0)
    one.add_argument("--runs", type=Path, default=bench.RUNS)
    args = ap.parse_args(argv)
    if args.command == "deals":
        for index in range(2 * args.pairs):
            held = hands(index, args.seed)
            print(f"pair {index // 2 + 1}{'ab'[index % 2]}  build {stamp(held)}  CIVVIS_AI_FIX_DEAL='{written(held)}'"
                  "  --ai-fix-trial --ai-fix-seats 1,2,3,4,5")
        return 0
    games = [bench.read_game(events) for events in sorted(args.runs.glob("*/events.jsonl"))]
    print(report(pairs([game for game in games if game], args.pairs, args.seed)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
