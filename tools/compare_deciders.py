#!/usr/bin/env python3
"""Whether two builds of `civvis_orders` decide recorded live games the same way.

    cargo build --profile ci --bin civvis_orders     # before the change, then after it
    python3 tools/compare_deciders.py OLD NEW
    python3 tools/compare_deciders.py OLD NEW --with luxury-swap-asks --reach luxury_swap

For a change to the live decider that should not change play, such as a section
of `decide` moved to a module. Both builds decide the same recorded turns from
scratch with the live genes, and each pair of replies is compared byte for
byte: the orders, the note and the thoughts. Nothing is written to the runs.

Build OLD from the commit right before the change. Built from an older `main`,
it differs by whatever `main` changed since.

A turn that never reaches the changed code says nothing about it. `--reach`
counts the replies that hold a text, a name from the note for example, and it
fails when none does. `--with` turns on a gene the live list leaves off.

Exit status: 0 the same, 1 a reply differs, 2 nothing was proved.
"""

from __future__ import annotations

import argparse
import json
import random
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
LIVE_GENES = REPO / "deploy" / "live-force-on.txt"
RUNS = Path.home() / "civvis-civ6-runs" / "control"
#: The first turns have little to decide, and a short game few turns to give.
FIRST_TURN = 20
SHORTEST_GAME = 60
#: Both, because a lane may be open to one victory target only.
VICTORIES = ("science", "domination")


def recorded_turns(run: Path) -> list[int]:
    """The turns `run` holds a decision for, or none when it cannot be replayed."""
    decisions = run / "decisions.jsonl"
    if not decisions.is_file() or not (run / "events.jsonl").is_file():
        return []
    turns = set()
    for line in decisions.read_text(encoding="utf-8", errors="replace").splitlines():
        try:
            turns.add(int(json.loads(line)["decision"]["turn"]))
        except (ValueError, TypeError, KeyError):  # a line cut off when the game stopped
            continue
    return sorted(turns)


def positions(root: Path, games: int, turns: int) -> list[tuple[Path, int]]:
    """Up to `turns` turns from each of the `games` newest long games.

    The turns are drawn at random, the same ones every time: an even step would
    keep landing on the same day of a lane that asks once every few turns.
    """
    found = []
    runs = sorted((path for path in root.glob("*") if path.is_dir()),
                  key=lambda path: path.stat().st_mtime, reverse=True)
    for run in runs:
        recorded = recorded_turns(run)
        if not recorded or recorded[-1] < SHORTEST_GAME:
            continue
        late = [turn for turn in recorded if turn >= FIRST_TURN]
        drawn = random.Random(run.name).sample(late, min(turns, len(late)))
        found += [(run, turn) for turn in sorted(drawn)]
        games -= 1
        if games == 0:
            break
    return found


def decide(binary: Path, run: Path, turn: int, victory: str, genes: list[str]) -> tuple[int, str]:
    """What `binary` answers to one recorded turn: its exit status and its reply."""
    command = [str(binary), "--mirror", str(run), "--turn", str(turn), "--victory", victory]
    for gene in genes:
        command += ["--with", gene]
    done = subprocess.run(command, text=True, capture_output=True, timeout=600)
    return done.returncode, done.stdout


def first_difference(old: str, new: str) -> str:
    """The two replies around the first character that differs."""
    at = next((i for i, (a, b) in enumerate(zip(old, new)) if a != b), min(len(old), len(new)))
    start = max(0, at - 60)
    return f"    old …{old[start:at + 120]!r}\n    new …{new[start:at + 120]!r}"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("old", type=Path, help="civvis_orders built before the change")
    parser.add_argument("new", type=Path, help="civvis_orders built after it")
    parser.add_argument("--runs", type=Path, default=RUNS, help="folder of recorded games (default: %(default)s)")
    parser.add_argument("--games", type=int, default=6, help="how many games (default: %(default)s)")
    parser.add_argument("--turns", type=int, default=14, help="turns of each game (default: %(default)s)")
    parser.add_argument("--victory", action="append", help=f"victory target, repeatable (default: {', '.join(VICTORIES)})")
    parser.add_argument("--with", dest="genes", action="append", default=[], metavar="GENE",
                        help="a gene to turn on beside the live list, repeatable")
    parser.add_argument("--reach", action="append", default=[], metavar="TEXT",
                        help="a text some reply must hold, repeatable")
    parser.add_argument("--jobs", type=int, default=4)
    args = parser.parse_args(argv)

    live = [gene for gene in re.split(r"[,\s]+", LIVE_GENES.read_text(encoding="utf-8")) if gene]
    genes = live + [gene for gene in args.genes if gene not in live]
    cases = [(run, turn, victory) for run, turn in positions(args.runs, args.games, args.turns)
             for victory in args.victory or VICTORIES]
    if not cases:
        print(f"no recorded game of {SHORTEST_GAME} turns in {args.runs}")
        return 2

    def both(case):
        return case, decide(args.old, *case, genes), decide(args.new, *case, genes)

    different = unanswered = 0
    reached = dict.fromkeys(args.reach, 0)
    with ThreadPoolExecutor(args.jobs) as pool:
        for (run, turn, victory), old, new in pool.map(both, cases):
            if old != new:
                different += 1
                print(f"DIFFERENT {run.name} turn {turn} for {victory} (exit {old[0]}, {new[0]})")
                print(first_difference(old[1], new[1]))
            elif old[0] != 0 or not old[1].strip():
                unanswered += 1
            for text in reached:
                reached[text] += text in old[1]
    answered = len(cases) - unanswered
    print(f"{answered} decisions of {len({run for run, _, _ in cases})} recorded games: {different} differ"
          + (f"; {unanswered} more had no reply from either build" if unanswered else ""))
    for text, count in reached.items():
        print(f"  {text}: in {count} replies" + ("" if count else ", so its code is not proved"))
    if different:
        return 1
    return 0 if answered and all(reached.values()) else 2


if __name__ == "__main__":
    sys.exit(main())
