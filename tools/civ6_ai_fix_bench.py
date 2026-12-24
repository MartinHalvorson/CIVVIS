#!/usr/bin/env python3
"""How strong is CIVVIS AI fix, our Steam Workshop mod, in the real game?

The mod steers Civilization VI's own AI. Whether that makes a computer opponent
stronger can only be read in the game, against the same AI without it. This
plays that: one real game, every seat on the game's own AI
(`civ6_play.py --firaxis-self-play`), the mod in some computer seats and not in
the others. Both kinds share the map, the difficulty, the rivals and the clock,
so a game is its own control and no seed has to be repeated (this build ignores
a requested map seed).

    python3 tools/civ6_ai_fix_bench.py run --games 20     # play them, one after another
    python3 tools/civ6_ai_fix_bench.py run --games 4 --plan   # print the commands only
    python3 tools/civ6_ai_fix_bench.py run --trial        # this checkout's build, before it is published
    python3 tools/civ6_ai_fix_bench.py run --trial --rest published   # that build against the published one
    python3 tools/civ6_ai_fix_bench.py report             # read every game on this host

Seat 0 is the human slot the autoplay manager takes. It gets no difficulty
bonus, so it is in neither side. Once the autoplay has it the game no longer
calls it human, and the mod would plan for it too: the seat list keeps it out.
Of the five computer seats a random three play with the mod in one game and the
other two in the next, which cancels anything a slot number does. The next pair
of games plays the next lineup of `--lineups`, so the mod's default ("mixed")
and "strong" are measured side by side and never pooled.

A Mac that subscribes to the item plays the build Steam downloaded. `--trial`
plays this checkout's build instead, under names of its own
(`rivals.trial_files`), so a change is measured before anyone gets it. `--rest
published` puts the published build in the other seats: whether a change helps
is read from one series, not from the difference of two. The two builds never
share a line in the report.

`report` compares the two sides inside each game and treats the GAME as the
unit: seats of one game share a map, so five seats are not five samples. A game
counts only when the mod itself says it planned for every seat it was dealt and
for no other (`fix` in the turn rows). A game that fails that is named and left
out, never filed as either side.

The two sides are compared on a log scale (geometric means). A plain ratio of
means reads the mod ahead when both sides are the same AI: over every split of
the stock rivals in 34 and 97 recorded Deity games it said +5% science at turn
100 and +10% at turn 150, where the log scale says 0.

How many games it takes, from the same recorded games (80% power): about 25 to
see 20% more science at turn 100, 40 for 20% more culture, 70 for seats that
win twice as often. So give one lineup 20 games or more before reading it, and
do not split a short series between two.

A game takes 5 to 10 minutes (310 s for the pilot of 2026-12-22, a science win
at turn 167). That pilot ran the Workshop's version 3, which has no seat list:
the subscribed item switched itself on in every seat, and `report` left the
game out for it. Measure a build only once Steam's copy on the Mac has the list.

It starts nothing while the operator's halt is on (`gamelock.py --halt-status`).
"""

from __future__ import annotations

import argparse
import json
import math
import random
import statistics
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from civ6_control import gamelock  # noqa: E402

RUNS = Path.home() / "civvis-civ6-runs" / "firaxis-selfplay"
COMPUTER_SEATS = (1, 2, 3, 4, 5)
CHECKPOINTS = (50, 100, 150)
#: The turn by which the mod has to have planned for each of its seats.
PLANNED_BY = 5
METRICS = ("score", "cities", "science", "culture", "techs", "civics", "military",
           "gold", "faith", "tourism", "points")
#: Two-sided 95% t values by degrees of freedom; 1.96 past the end.
T95 = (12.71, 4.30, 3.18, 2.78, 2.57, 2.45, 2.36, 2.31, 2.26, 2.23, 2.20, 2.18, 2.16, 2.14,
       2.13, 2.12, 2.11, 2.10, 2.09, 2.09, 2.08, 2.07, 2.07, 2.06, 2.06, 2.06, 2.05, 2.05, 2.05)


def deal(index: int, seed: int = 0) -> tuple[int, ...]:
    """The seats that play with the mod in game `index` (from 0).

    Games come in pairs: three seats at random, then the two left over, so
    every seat number is on each side once in every pair.
    """
    three = sorted(random.Random(f"ai-fix:{seed}:{index // 2}").sample(COMPUTER_SEATS, 3))
    return tuple(three) if index % 2 == 0 else tuple(s for s in COMPUTER_SEATS if s not in three)


def lineup(index: int, lineups: list[str]) -> str:
    return lineups[index // 2 % len(lineups)]


def command(seats: tuple[int, ...], mode: str, difficulty: str, extra: list[str],
            trial: bool = False, rest: str = "stock") -> list[str]:
    return [sys.executable, str(HERE / "civ6_play.py"), "--firaxis-self-play",
            "--ai-fix-seats", ",".join(map(str, seats)), "--ai-fix-lineup", mode, "--difficulty", difficulty,
            "--firaxis-self-play-observe", "none",
            *(["--ai-fix-trial", "--ai-fix-rest", rest] if trial else []), *extra]


def rows(events: Path):
    with events.open(encoding="utf-8", errors="replace") as lines:
        for line in lines:
            # A lane's log is large and most of it is not read here.
            if '"autoplay' in line or '"majors"' in line or '"victory"' in line:
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                if isinstance(row, dict):
                    yield row


def read_game(events: Path) -> dict | None:
    """One strength-test game, or None when the run was not one.

    `problem` says why a game does not count; `turns` is {turn: {seat: major}}.
    """
    game: dict = {"tag": events.parent.name, "seats": None, "build": None, "lineup": None, "turns": {},
                  "rest": (), "versus": "stock",
                  "winner": None, "victory": None, "ended": False, "problem": None}
    for row in rows(events):
        kind = row.get("kind")
        if kind == "autoplay":
            named = row.get("ai_fix_seats")
            if not named:
                return None
            game["seats"] = tuple(int(seat) for seat in str(named).split(","))
            game["build"], game["lineup"] = row.get("ai_fix_build"), row.get("ai_fix_lineup") or "unknown"
            if row.get("ai_fix_rest"):
                game["rest"] = tuple(int(seat) for seat in str(row["ai_fix_rest"]).split(","))
                game["versus"] = f"published {row.get('ai_fix_rest_build') or 'unknown'}"
            if row.get("started") is not True:
                game["problem"] = "the autoplay manager did not take the seat"
        elif kind == "turn" and row.get("self_play") is True:
            game["turns"][row["turn"]] = {m["player"]: m for m in row.get("majors") or ()}
        elif kind == "victory" and not game["ended"]:
            game["ended"], game["victory"] = True, row.get("victory_type")
            last = game["turns"][max(game["turns"])] if game["turns"] else {}
            game["winner"] = next((seat for seat, m in last.items() if m.get("team") == row.get("team")), None)
        elif kind == "autoplay_end" and not game["ended"]:
            game["ended"] = True
    if game["seats"] is None:
        return None
    game["problem"] = game["problem"] or fault(game)
    # An order of the mod's that failed: the game still counts, the build needs a look.
    game["failed"] = sorted({m["fix_fault"] for majors in game["turns"].values() for m in majors.values()
                             if m.get("fix_fault")}, key=lambda why: int(why.split(":")[0]))
    return game


def fault(game: dict) -> str | None:
    if not game["ended"]:
        return "the game has no ending"
    if not game["build"]:
        return "the mod did not say which build it is (a build before the seat list)"
    turns = game["turns"]
    early = [majors for turn, majors in turns.items() if turn <= PLANNED_BY]
    for plan, build, seats in (("fix", "the mod", set(game["seats"])),
                               ("fix_rest", "the published build", set(game["rest"]))):
        for turn, majors in sorted(turns.items()):
            for seat, major in majors.items():
                if major.get(plan) and seat not in seats:
                    return f"seat {seat} played with {build} and was not dealt it (turn {turn})"
        late = sorted(seat for seat in seats if not any((m.get(seat) or {}).get(plan) for m in early))
        if late:
            return f"{build} had no plan for seat {late[0]} by turn {PLANNED_BY}"
    return None


def seat_value(majors: dict, seat: int, metric: str) -> float | None:
    """A seat's reading; one that is out of the game stands at 0."""
    major = majors.get(seat)
    if major is None:
        return 0.0
    value = major.get(metric)
    return float(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else None


def edge(game: dict, turn: int, metric: str) -> float | None:
    """How far the mod seats stand over the other seats at `turn`, in logs.

    The difference of the two sides' mean logarithms: swapping the sides flips
    its sign exactly, so equal sides average zero over a pair of games. A seat
    below a tenth of the table's median (out of the game, or none of it yet)
    counts as that tenth. None when the game was over by then, either side is
    empty, a seat could not be read, or the median seat has none.
    """
    majors = game["turns"].get(turn)
    if majors is None:
        return None
    sides: tuple[list, list] = ([], [])
    for seat in COMPUTER_SEATS:
        value = seat_value(majors, seat, metric)
        if value is None:
            return None
        sides[0 if seat in game["seats"] else 1].append(value)
    if not all(sides):
        return None
    least = statistics.median(sides[0] + sides[1]) / 10
    if least <= 0:
        return None
    mod, stock = (statistics.mean(math.log(max(value, least)) for value in side) for side in sides)
    return mod - stock


def percent(log: float | None) -> float | None:
    """A log difference as the share more (or less) it stands for."""
    return None if log is None else math.exp(log) - 1


def interval(values: list[float]) -> dict:
    """Mean and 95% interval over games; no interval from a single game."""
    n = len(values)
    mean = sum(values) / n
    if n < 2:
        return {"games": n, "mean": mean, "low": None, "high": None}
    spread = math.sqrt(sum((v - mean) ** 2 for v in values) / (n - 1) / n)
    reach = (T95[n - 2] if n - 2 < len(T95) else 1.96) * spread
    return {"games": n, "mean": mean, "low": mean - reach, "high": mean + reach}


def wins(games: list[dict]) -> dict:
    """The mod's wins against what an equal AI in as many seats would take."""
    decided = [g for g in games if g["winner"] in COMPUTER_SEATS]
    share = [len(g["seats"]) / len(COMPUTER_SEATS) for g in decided]
    won = sum(g["winner"] in g["seats"] for g in decided)
    spread = math.sqrt(sum(p * (1 - p) for p in share))
    return {"games": len(decided), "won": won, "expected": sum(share),
            "z": (won - sum(share)) / spread if spread else None}


def comparison_problem(game: dict) -> str | None:
    """A timing run can give every seat to one build. A strength test needs two sides."""
    seats = set(COMPUTER_SEATS)
    mod = set(game["seats"])
    if not mod or mod == seats:
        return "a comparison needs computer seats on both sides"
    if not mod.issubset(seats) or len(mod) != len(game["seats"]):
        return "the mod needs distinct computer seats"
    remaining = seats - mod
    rest = game["rest"]
    if rest and (set(rest) != remaining or len(rest) != len(remaining)):
        return "the published build must play exactly the remaining computer seats"
    return None


def report(games: list[dict]) -> dict:
    good, left_out = [], {}
    for game in games:
        problem = game["problem"] or comparison_problem(game)
        if problem:
            left_out[game["tag"]] = problem
        else:
            good.append(game)
    out: dict = {"counted": len(good), "left_out": left_out, "builds": {}}
    for key in sorted({(g["build"], g["lineup"], g["versus"]) for g in good}):
        group = [g for g in good if (g["build"], g["lineup"], g["versus"]) == key]
        marks: dict = {}
        for name, turn_of in [*((f"turn {t}", lambda g, t=t: t) for t in CHECKPOINTS),
                              ("the end", lambda g: max(g["turns"]))]:
            readings = {}
            for metric in METRICS:
                values = [v for g in group if (v := edge(g, turn_of(g), metric)) is not None]
                if values:
                    read = interval(values)
                    readings[metric] = {**read, **{k: percent(read[k]) for k in ("mean", "low", "high")}}
            marks[name] = readings
        name = " ".join(key[:2]) + ("" if key[2] == "stock" else f" against {key[2]}")
        out["builds"][name] = {"games": len(group), "versus": key[2], "wins": wins(group), "edges": marks,
                               "failed_orders": {g["tag"]: g["failed"] for g in group if g["failed"]}}
    return out


def show(result: dict) -> str:
    lines = [f"CIVVIS AI fix in the real game: {result['counted']} games counted"]
    for tag, why in result["left_out"].items():
        lines.append(f"  left out {tag}: {why}")
    for build, block in result["builds"].items():
        won = block["wins"]
        lines.append(f"\nbuild {build}: {block['games']} games")
        if won["games"]:
            lines.append(f"  wins: {won['won']} of {won['games']} a computer seat won; an equal AI "
                         f"in those seats takes {won['expected']:.1f}"
                         + (f" (z {won['z']:+.1f})" if won["z"] is not None else ""))
        for tag, failed in block["failed_orders"].items():
            lines.append(f"  orders that failed in {tag}: {len(failed)}, first on turn {failed[0]}")
        for name, readings in block["edges"].items():
            if not readings:
                continue
            lines.append(f"  its seats over the {block['versus']} seats at {name}  (95% interval over games)")
            for metric, r in readings.items():
                span = "one game, no interval" if r["low"] is None else f"{r['low']:+7.0%} to {r['high']:+.0%}"
                mark = "  *" if r["low"] is not None and (r["low"] > 0 or r["high"] < 0) else ""
                lines.append(f"    {metric:9}{r['mean']:+7.0%}   {span}   {r['games']} games{mark}")
    return "\n".join(lines)


def play(args: argparse.Namespace, run=subprocess.call, halted=gamelock.operator_halt_description) -> int:
    failures = 0
    for index in range(args.first, args.first + args.games):
        line = command(deal(index, args.seed), lineup(index, args.lineups.split(",")), args.difficulty, args.extra,
                       args.trial, args.rest)
        if args.plan:
            print(" ".join(line))
            continue
        why = halted()
        if why:
            print(f"not started: {why}", file=sys.stderr)
            return 3
        print(f"[ai-fix] game {index}: seats {line[line.index('--ai-fix-seats') + 1]}, "
              f"lineup {line[line.index('--ai-fix-lineup') + 1]}", flush=True)
        failures = failures + 1 if run(line) else 0
        if failures == 2:
            print("two games in a row did not finish; stopping", file=sys.stderr)
            return 1
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="command", required=True)
    one = sub.add_parser("run", help="play strength-test games one after another")
    one.add_argument("--games", type=int, default=20)
    one.add_argument("--first", type=int, default=0, help="number of the first game (to go on with a series)")
    one.add_argument("--seed", type=int, default=0, help="which random deal of the seats")
    one.add_argument("--difficulty", default="DIFFICULTY_DEITY")
    one.add_argument("--lineups", default="mixed,strong", help="the mod's lineups, one per pair of games")
    one.add_argument("--trial", action="store_true", help="play this checkout's build, not the published one")
    one.add_argument("--rest", choices=("stock", "published"), default="stock",
                     help="with --trial: what the other computer seats play")
    one.add_argument("--plan", action="store_true", help="print the commands and start nothing")
    one.add_argument("extra", nargs="*", help="further civ6_play.py options, after --")
    two = sub.add_parser("report", help="compare the two sides over the games on this host")
    two.add_argument("--runs", type=Path, default=RUNS)
    two.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)
    if args.command == "run" and args.rest == "published" and not args.trial:
        ap.error("--rest published needs --trial")
    if args.command == "run":
        return play(args)
    found = [read_game(events) for events in sorted(args.runs.glob("*/events.jsonl"))]
    result = report([game for game in found if game is not None])
    print(json.dumps(result, indent=1) if args.json else show(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
