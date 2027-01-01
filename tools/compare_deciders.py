#!/usr/bin/env python3
"""Whether two builds of `civvis_orders` decide recorded live games the same way.

    cargo build --profile ci --bin civvis_orders     # before the change, then after it
    python3 tools/compare_deciders.py OLD NEW
    python3 tools/compare_deciders.py OLD NEW --whole-games
    python3 tools/compare_deciders.py OLD NEW --runs ARCHIVE --from-events
    python3 tools/compare_deciders.py OLD NEW --with luxury-swap-asks --reach luxury_swap

For a change to the live decider that should not change play, such as a section
of `decide` moved to a module. Both builds decide the same recorded turns with
the live genes, and each pair of answers is compared byte for byte: the orders,
the note and the reasons (`--explain`). Nothing is written to the runs.

Without `--whole-games` each turn is decided from scratch, by an agent that
remembers nothing. With it, one process answers every turn of a game in turn, as
in a live game, so what the decider carries from turn to turn is compared too:
the queues it asked for, the orders the host refused, a plan begun earlier.

Some archives keep just events.jsonl. With `--from-events`, both builds answer
the last nonterminal board available for each selected turn. A turn whose final
snapshot is terminal is excluded. These are new decisions on recorded positions.
By default only turns with an entry in decisions.jsonl are selected.

Build OLD from the commit right before the change. Built from an older `main`,
it differs by whatever `main` changed since.

A turn that never reaches the changed code says nothing about it. `--reach`
counts the replies that hold a text, a name from the note for example, and it
fails when none does. `--with` turns on a gene the live list leaves off.

Exit status: 0 all requested turns matched, 1 a reply differs, 2 incomplete evidence.
"""

from __future__ import annotations

import argparse
import filecmp
import json
import random
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from itertools import zip_longest
from pathlib import Path
from typing import NamedTuple

from live_decisions import NO_BOARD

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


def board_frames(events: Path) -> dict[int, int]:
    """The last frame of each turn in the complete file, excluding terminal boards."""
    if not events.is_file():
        return {}
    frames = {}
    with events.open("rb") as stream:
        for line in stream:
            if b'"state"' not in line:
                continue
            try:
                event = json.loads(line)
            except ValueError:  # a line cut off when the game stopped
                continue
            if not isinstance(event, dict) or event.get("kind") != "state":
                continue
            turn = event.get("turn")
            if type(turn) is not int or turn < 0:
                continue
            if event.get("terminal_snapshot"):
                frames.pop(turn, None)
            else:
                frames[turn] = event.get("frame") or 0
    return frames


def board_turns(events: Path) -> list[int]:
    """The worker reads the last state of each requested turn, including replans."""
    return sorted(board_frames(events))


def whole_games(root: Path, games: int, *, from_events: bool = False) -> list[tuple[Path, list[int]]]:
    """Index each recording once, including when replaying a whole game."""
    found = []
    runs = sorted((path for path in root.glob("*") if path.is_dir()),
                  key=lambda path: path.stat().st_mtime, reverse=True)
    for run in runs:
        recorded = board_turns(run / "events.jsonl") if from_events else recorded_turns(run)
        if recorded and recorded[-1] >= SHORTEST_GAME:
            found.append((run, recorded))
            if len(found) == games:
                break
    return found


def positions(root: Path, games: int, turns: int, *, from_events: bool = False) -> list[tuple[Path, int]]:
    """Up to `turns` turns from each of the `games` newest long games.

    The turns are drawn at random, the same ones every time: an even step would
    keep landing on the same day of a lane that asks once every few turns.
    """
    found = []
    for run, recorded in whole_games(root, games, from_events=from_events):
        late = [turn for turn in recorded if turn >= FIRST_TURN]
        drawn = random.Random(run.name).sample(late, min(turns, len(late)))
        found += [(run, turn) for turn in sorted(drawn)]
    return found


class Answer(NamedTuple):
    """What a build says to the turns it was asked for."""

    status: int
    #: One to a turn.
    replies: list[str]
    reasons: str


def decide(binary: Path, run: Path, turns: list[int], victory: str, genes: list[str]) -> Answer:
    """Ask `binary` for `turns` of `run`: one from scratch, or several of one process."""
    if len(turns) == 1:
        mode, asked = ["--turn", str(turns[0])], None
    else:
        mode, asked = ["--serve", "--fresh-board"], "".join(f"{turn}\n" for turn in turns)
    command = [str(binary), "--mirror", str(run), *mode, "--victory", victory, "--explain"]
    for gene in genes:
        command += ["--with", gene]
    done = subprocess.run(command, input=asked, text=True, capture_output=True, timeout=600)
    # Beside the reasons stands the list of genes, which may differ between builds.
    reasons = [line for line in done.stderr.splitlines() if line.startswith("[why]")]
    return Answer(done.returncode, done.stdout.splitlines(), "\n".join(reasons))


def differing_turns(turns: list[int], old: Answer, new: Answer) -> list[int]:
    """The turns the builds reply to differently. An answer cut short differs from there on."""
    pairs = zip_longest(turns, old.replies, new.replies)
    return [turn for turn, before, after in pairs if before != after]


def first_difference(old: Answer, new: Answer) -> str:
    """The two answers around the first character that differs."""
    if old.replies == new.replies:
        return around_the_difference(old.reasons, new.reasons)
    return around_the_difference("\n".join(old.replies), "\n".join(new.replies))


def around_the_difference(old: str, new: str) -> str:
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
    parser.add_argument("--from-events", action="store_true",
                        help="select turns from state observations in events.jsonl, ignoring decisions.jsonl")
    parser.add_argument("--whole-games", action="store_true",
                        help="play every turn of each game through one process, as a live game does")
    parser.add_argument("--victory", action="append", help=f"victory target, repeatable (default: {', '.join(VICTORIES)})")
    parser.add_argument("--with", dest="genes", action="append", default=[], metavar="GENE",
                        help="a gene to turn on beside the live list, repeatable")
    parser.add_argument("--reach", action="append", default=[], metavar="TEXT",
                        help="a text some reply must hold, repeatable")
    parser.add_argument("--jobs", type=int, default=4)
    args = parser.parse_args(argv)

    live = [gene for gene in re.split(r"[,\s]+", LIVE_GENES.read_text(encoding="utf-8")) if gene]
    genes = live + [gene for gene in args.genes if gene not in live]
    if args.from_events:
        print("Selecting turns from recorded boards in events.jsonl")
    if args.whole_games:
        asked = whole_games(args.runs, args.games, from_events=args.from_events)
    else:
        sample = positions(args.runs, args.games, args.turns, from_events=args.from_events)
        asked = [(run, [turn]) for run, turn in sample]
    cases = [(run, turns, victory) for run, turns in asked for victory in args.victory or VICTORIES]
    if not cases:
        print(f"no recorded game of {SHORTEST_GAME} turns in {args.runs}")
        return 2

    if args.old.is_file() and args.new.is_file() and filecmp.cmp(args.old, args.new, shallow=False):
        print("The two paths contain identical executable bytes. This tests repeatability only. "
              "For separate worktrees, build with separate cargo --target-dir paths.")

    def both(case):
        return case, decide(args.old, *case, genes), decide(args.new, *case, genes)

    different = answered = 0
    incomplete = False
    reached = dict.fromkeys(args.reach, 0)
    with ThreadPoolExecutor(args.jobs) as pool:
        for (run, turns, victory), old, new in pool.map(both, cases):
            if old != new:
                changed = differing_turns(turns, old, new)
                different += len(changed) or 1
                at = f"turn {changed[0]}" if changed else "same replies"
                print(f"DIFFERENT {run.name} {at} for {victory} (exit {old.status}, {new.status})")
                print(first_difference(old, new))
            # Equal processes can both stop early, lose the board or send extra lines.
            # Count each request separately so a surplus cannot hide another's gap.
            valid = [reply for reply in old.replies[:len(turns)]
                     if old.status == 0 and reply.strip() and NO_BOARD not in reply]
            if len(valid) != len(turns) or len(old.replies) != len(turns):
                incomplete = True
                print(f"INCOMPLETE {run.name} for {victory}: expected {len(turns)}, "
                      f"got {len(old.replies)} replies ({len(valid)} usable, exit {old.status}) from the old build")
            answered += len(valid)
            for text in reached:
                reached[text] += sum(text in reply for reply in valid)
    unanswered = sum(len(turns) for _, turns, _ in cases) - answered
    print(f"{answered} decisions of {len({run for run, _, _ in cases})} recorded games: {different} differ"
          + (f"; {unanswered} more had no reply from the old build" if unanswered else ""))
    for text, count in reached.items():
        print(f"  {text}: in {count} replies" + ("" if count else ", so its code is not proved"))
    if different:
        return 1
    return 0 if not incomplete and all(reached.values()) else 2


if __name__ == "__main__":
    sys.exit(main())
