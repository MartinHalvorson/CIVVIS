#!/usr/bin/env python3
"""Which levers of Civilization VI's own AI make it stronger, in the real game?

CIVVIS AI fix steers the game's AI through its priority lists. Twenty games of
the published build (`civ6_ai_fix_bench.py`) read no gain, and testing one new
idea at a time costs 20 games or more each. This tests all of
`rivals/levers.py` at once: in every game each computer seat holds a random
half of the levers from its first turn to its last, so every game tells
something about every lever.

    python3 tools/civ6_ai_fix_screen.py run --games 24   # play them, one after another
    python3 tools/civ6_ai_fix_screen.py run --games 2 --plan   # print the commands only
    python3 tools/civ6_ai_fix_screen.py report           # read every game on this host

A lever goes to a random three of the five computer seats in one game and to
the other two in the next (`civ6_ai_fix_bench.deal`, a deal of its own for each
lever). CIVVIS AI fix sits out: this asks what the game's own AI does with one
more push, not how the mod's planner chooses between them.

`report` fits every lever together, on a log scale, inside each game: a seat
is compared only with the other seats of its own game. A lever's number is what
holding it adds to a seat that holds an average half of the others. One reading
in twenty lies outside its 95% interval by chance alone and there are thirteen
levers, so a lever that stands out here is a candidate for a test of its own,
not a result.

How many games it takes, from 150 random deals over 18 recorded Deity games:
20 games see (80% power) a lever that is worth 14% more cities at turn 75, 18%
at turn 100, or 19% more science at turn 100. With 12 games those are 22%, 29%
and 30%.

A game counts only when the game itself says that it asked for each lever the
seat was dealt and for no other. It starts nothing while the operator's halt is
on (`gamelock.py --halt-status`).
"""

from __future__ import annotations

import argparse
import json
import math
import re
import statistics
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_ai_fix_bench as bench  # noqa: E402
from civ6_control import gamelock  # noqa: E402
from civ6_control.rivals import levers  # noqa: E402

SEATS = bench.COMPUTER_SEATS
MARKS = (50, 75, 100, 125, 150)
#: `path` is how many of the technologies on the way to Mars the seat has.
METRICS = ("cities", "science", "culture", "score", "path")
#: The turn by which the game has to have asked for each lever a seat was dealt.
ASKED_BY = 5


def deal(index: int, seed: int = 0) -> dict[int, str]:
    """The levers each computer seat holds in game `index` (from 0)."""
    held = {letter: bench.deal(index, f"{seed}:{letter}") for letter in levers.LETTERS}
    return {seat: "".join(letter for letter in levers.LETTERS if seat in held[letter]) for seat in SEATS}


def command(held: dict[int, str], difficulty: str, extra: list[str]) -> list[str]:
    return [sys.executable, str(HERE / "civ6_play.py"), "--firaxis-self-play",
            "--ai-fix-levers", ",".join(f"{seat}={letters}" for seat, letters in held.items()),
            "--difficulty", difficulty, "--firaxis-self-play-observe", "none", *extra]


def read_game(events: Path) -> dict | None:
    """One screen game, or None when the run was not one. `problem` says why it does not count."""
    game: dict = {"tag": events.parent.name, "held": None, "build": None, "turns": {},
                  "winner": None, "ended": False, "problem": None}
    for row in bench.rows(events):
        kind = row.get("kind")
        if kind == "autoplay":
            if not row.get("ai_fix_levers"):
                return None
            # A saved game may hold a lever that is gone since.
            game["held"] = levers.parse(row["ai_fix_levers"].strip(";").replace(";", ","),
                                        levers.LETTERS + "".join(levers.EARLIER.values()))
            game["build"] = row.get("ai_fix_levers_build")
            if row.get("started") is not True:
                game["problem"] = "the autoplay manager did not take the seat"
        elif kind == "turn" and row.get("self_play") is True:
            game["turns"][row["turn"]] = {m["player"]: m for m in row.get("majors") or ()}
        elif kind == "victory" and not game["ended"]:
            game["ended"] = True
            last = game["turns"][max(game["turns"])] if game["turns"] else {}
            game["winner"] = next((seat for seat, m in last.items() if m.get("team") == row.get("team")), None)
        elif kind == "autoplay_end":
            game["ended"] = True
    if game["held"] is None:
        return None
    game["problem"] = game["problem"] or fault(game)
    return game


def fault(game: dict) -> str | None:
    if not game["ended"]:
        return "the game has no ending"
    if not game["build"]:
        return "the levers were not loaded"
    if set(game["held"]) != set(SEATS):
        return "not every computer seat was dealt"
    for turn, majors in sorted(game["turns"].items()):
        for seat, major in majors.items():
            asked, dealt = major.get("levers") or "", game["held"].get(seat, "")
            if set(asked) - set(dealt):
                return f"seat {seat} held {asked!r} and was dealt {dealt!r} (turn {turn})"
            if turn == ASKED_BY and asked != dealt:
                return f"seat {seat} was dealt {dealt!r} and the game had asked for {asked!r} by turn {turn}"
    return None


def readings(game: dict, turn: int, metric: str) -> dict[int, float] | None:
    """Every computer seat's log reading at `turn`, floored as the strength test floors it."""
    majors = game["turns"].get(turn)
    if majors is None:
        return None
    values = {seat: bench.seat_value(majors, seat, metric) for seat in SEATS}
    if any(value is None for value in values.values()):
        return None
    least = statistics.median(values.values()) / 10
    return None if least <= 0 else {seat: math.log(max(value, least)) for seat, value in values.items()}


def inverse(matrix: list[list[float]]) -> list[list[float]] | None:
    """Gauss-Jordan with row pivoting; None when a lever cannot be told from the others."""
    n = len(matrix)
    work = [row[:] + [float(i == j) for j in range(n)] for i, row in enumerate(matrix)]
    for col in range(n):
        pivot = max(range(col, n), key=lambda r: abs(work[r][col]))
        if abs(work[pivot][col]) < 1e-9:
            return None
        work[col], work[pivot] = work[pivot], work[col]
        work[col] = [v / work[col][col] for v in work[col]]
        for r in range(n):
            if r != col and (factor := work[r][col]):
                work[r] = [a - factor * b for a, b in zip(work[r], work[col])]
    return [row[n:] for row in work]


def fit(samples: list[tuple[dict[int, str], dict[int, float]]]) -> dict[str, dict] | None:
    """Least squares over every lever somebody held, each game with a level of its own.

    `samples` holds one (levers dealt, reading by seat) a game. None when there
    are too few games to tell the levers apart.
    """
    letters = [letter for letter in levers.LETTERS
               if any(letter in letters for held, _ in samples for letters in held.values())]
    rows: list[tuple[list[float], float]] = []
    for held, value in samples:
        level = statistics.mean(value.values())
        share = [sum(letter in held[seat] for seat in SEATS) / len(SEATS) for letter in letters]
        rows += [([(letter in held[seat]) - s for letter, s in zip(letters, share)], value[seat] - level)
                 for seat in SEATS]
    k = len(letters)
    free = len(rows) - len(samples) - k
    if free < 1:
        return None
    inv = inverse([[sum(x[i] * x[j] for x, _ in rows) for j in range(k)] for i in range(k)])
    if inv is None:
        return None
    xy = [sum(x[i] * y for x, y in rows) for i in range(k)]
    beta = [sum(inv[i][j] * xy[j] for j in range(k)) for i in range(k)]
    noise = sum((y - sum(b * v for b, v in zip(beta, x))) ** 2 for x, y in rows) / free
    t = bench.T95[free - 1] if free <= len(bench.T95) else 1.96
    return {letter: {"mean": beta[i], "reach": t * math.sqrt(noise * inv[i][i])}
            for i, letter in enumerate(letters)}


def wins(games: list[dict], letter: str) -> dict:
    """Games a holder of the lever won, against its share of the seats."""
    decided = [g for g in games if g["winner"] in SEATS and any(letter in held for held in g["held"].values())]
    share = [sum(letter in g["held"][seat] for seat in SEATS) / len(SEATS) for g in decided]
    spread = math.sqrt(sum(p * (1 - p) for p in share))
    won = sum(letter in g["held"][g["winner"]] for g in decided)
    return {"games": len(decided), "won": won, "expected": sum(share),
            "z": (won - sum(share)) / spread if spread else None}


def last_civic_orders(game: dict, seat: int) -> tuple[int, int, int] | None:
    """Keep the final counters. An earlier error or reset makes the total unreliable."""
    last = None
    for turn in sorted(game["turns"]):
        raw = game["turns"][turn].get(seat, {}).get("civic_orders")
        if raw is None:
            continue
        match = re.fullmatch(r"set ([0-9]+) kept ([0-9]+) lost ([0-9]+)", raw) if isinstance(raw, str) else None
        if not match:
            raise ValueError("invalid civic counters")
        issued, kept, lost = map(int, match.groups())
        if last and (issued < last[0] or kept < last[1] or lost < last[2]):
            raise ValueError("civic counters went backwards")
        last = issued, kept, lost
    return last


def civic_orders(games: list[dict]) -> dict[str, int]:
    """Read lever n's cumulative counters once per seat, including eliminated seats.

    Each order can be checked on several turns. A check counts as kept when
    the civic is still in progress or has been completed. Missing readings,
    errors and counter resets are diagnostics only, never a filter on wins.
    """
    totals = dict(seats=0, recorded=0, changed=0, missing=0, invalid=0, set=0, kept=0, lost=0)
    for game in games:
        for seat, letters in game["held"].items():
            if "n" not in letters:
                continue
            totals["seats"] += 1
            try:
                last = last_civic_orders(game, seat)
            except ValueError:
                totals["invalid"] += 1
                continue
            if last is None:
                totals["missing"] += 1
                continue
            totals["recorded"] += 1
            totals["changed"] += int(last[0] > 0)
            for key, value in zip(("set", "kept", "lost"), last):
                totals[key] += value
    return totals


def report(games: list[dict], build: str | None = None) -> dict:
    """Every lever of one build. Other builds had other doses: they are named, not pooled."""
    idle = {} if build else levers.EARLIER
    build = build or levers.stamp()
    games = [{**g, "held": {seat: "".join(c for c in letters if c not in idle.get(g["build"], ""))
                            for seat, letters in g["held"].items()}} for g in games]
    good = [g for g in games if not g["problem"] and g["build"] in {build, *idle}]
    marks = {}
    for turn in MARKS:
        for metric in METRICS:
            samples = [(g["held"], value) for g in good if (value := readings(g, turn, metric)) is not None]
            if (read := fit(samples)) is not None:
                marks[f"{metric} t{turn}"] = {"games": len(samples), "levers": read}
    return {"build": build, "counted": len(good), "civic_orders": civic_orders(good),
            "left_out": {g["tag"]: g["problem"] or f"another build, {g['build']}" for g in games if g not in good},
            "wins": {letter: wins(good, letter) for letter in levers.LETTERS}, "marks": marks}


def show(result: dict) -> str:
    lines = [f"levers of the game's own AI, build {result['build']}: {result['counted']} games counted"]
    lines += [f"  left out {tag}: {why}" for tag, why in result["left_out"].items()]
    for letter, (name, _) in levers.LEVERS.items():
        won = result["wins"][letter]
        lines.append(f"\n{letter}  {name}: holders won {won['won']} of {won['games']}, "
                     f"even odds {won['expected']:.1f}" + ("" if won["z"] is None else f" (z {won['z']:+.1f})"))
        if letter == "n" and (orders := result.get("civic_orders")) and orders["seats"]:
            lines.append(f"    Civic orders recorded for {orders['recorded']} of {orders['seats']} seats "
                         f"({orders['missing']} missing, {orders['invalid']} invalid)")
            if orders["recorded"]:
                lines.append(f"    {orders['set']} orders issued by {orders['changed']} seats. "
                             f"Later checks found {orders['kept']} kept or completed and {orders['lost']} lost.")
        for mark, block in result["marks"].items():
            read = block["levers"].get(letter)
            if read is None:
                continue
            low, high = read["mean"] - read["reach"], read["mean"] + read["reach"]
            star = "  *" if low > 0 or high < 0 else ""
            lines.append(f"    {mark:13}{bench.percent(read['mean']):+6.0%}   {bench.percent(low):+6.0%} to "
                         f"{bench.percent(high):+.0%}   {block['games']} games{star}")
    if not result["marks"]:
        lines.append("\ntoo few games to tell the levers apart yet")
    return "\n".join(lines)


def play(args: argparse.Namespace, run=subprocess.call, halted=gamelock.operator_halt_description) -> int:
    failures = 0
    for index in range(args.first, args.first + args.games):
        line = command(deal(index, args.seed), args.difficulty, args.extra)
        if args.plan:
            print(" ".join(line))
            continue
        why = halted()
        if why:
            print(f"not started: {why}", file=sys.stderr)
            return 3
        print(f"[ai-fix-screen] game {index}: {line[line.index('--ai-fix-levers') + 1]}", flush=True)
        failures = failures + 1 if run(line) else 0
        if failures == 2:
            print("two games in a row did not finish; stopping", file=sys.stderr)
            return 1
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="command", required=True)
    one = sub.add_parser("run", help="play screen games one after another")
    one.add_argument("--games", type=int, default=24)
    one.add_argument("--first", type=int, default=0, help="number of the first game (to go on with a series)")
    one.add_argument("--seed", type=int, default=0, help="which random deal of the levers")
    one.add_argument("--difficulty", default="DIFFICULTY_DEITY")
    one.add_argument("--plan", action="store_true", help="print the commands and start nothing")
    one.add_argument("extra", nargs="*", help="further civ6_play.py options, after --")
    two = sub.add_parser("report", help="what each lever is worth over the games on this host")
    two.add_argument("--runs", type=Path, default=bench.RUNS)
    two.add_argument("--build", help="another build of the levers than this checkout's")
    two.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)
    if args.command == "run":
        return play(args)
    found = [read_game(events) for events in sorted(args.runs.glob("*/events.jsonl"))]
    result = report([game for game in found if game is not None], args.build)
    print(json.dumps(result, indent=1) if args.json else show(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
