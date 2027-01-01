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
the last nonterminal board available for each selected turn. Their replies must
identify that turn and frame, even when the builds agree. A turn whose final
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

from live_decisions import NO_BOARD, answer_error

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


class Replay(NamedTuple):
    run: Path
    turns: list[int]
    frames: dict[int, int] | None


def replays(root: Path, games: int, sample: int | None, *, from_events: bool) -> list[Replay]:
    """Keep the selected frame numbers from the one pass over each archive."""
    found: list[Replay] = []
    selected = 0
    runs = sorted((path for path in root.glob("*") if path.is_dir()),
                  key=lambda path: path.stat().st_mtime, reverse=True)
    for run in runs:
        frames = board_frames(run / "events.jsonl") if from_events else None
        recorded = sorted(frames) if frames is not None else recorded_turns(run)
        if not recorded or recorded[-1] < SHORTEST_GAME:
            continue
        if sample is None:
            found.append(Replay(run, recorded, frames))
        else:
            # Draw the same turns every time. An even step would keep
            # landing on the same day of a lane that asks once every few turns.
            late = [turn for turn in recorded if turn >= FIRST_TURN]
            drawn = random.Random(run.name).sample(late, min(sample, len(late)))
            found.extend(Replay(run, [turn], frames) for turn in sorted(drawn))
        selected += 1
        if selected == games:
            break
    return found


def whole_games(root: Path, games: int, *, from_events: bool = False) -> list[tuple[Path, list[int]]]:
    return [(r.run, r.turns) for r in replays(root, games, None, from_events=from_events)]


def positions(root: Path, games: int, turns: int, *, from_events: bool = False) -> list[tuple[Path, int]]:
    """Up to `turns` independent requests from each of the `games` newest long games."""
    return [(r.run, r.turns[0]) for r in replays(root, games, turns, from_events=from_events)]


class Answer(NamedTuple):
    """What a build says to the turns it was asked for."""

    status: int
    #: One to a turn.
    replies: list[str]
    reasons: str


def usable_replies(request: Replay, answer: Answer) -> tuple[list[str], str]:
    """Count only answers to the requested boards and explain the first gap."""
    if answer.status:
        return [], f"exit {answer.status}"
    valid = []
    first_error = ""
    for turn, reply in zip(request.turns, answer.replies):
        if request.frames is None:
            error = "" if reply.strip() and NO_BOARD not in reply else f"no board on turn {turn}"
        else:
            frame = request.frames[turn]
            try:
                decoded = json.loads(reply)
            except ValueError:
                error = f"invalid JSON on board {turn}.{frame}"
            else:
                error = answer_error(decoded, turn, frame, require_trace=True)
        if error:
            first_error = first_error or error
        else:
            valid.append(reply)
    if len(answer.replies) != len(request.turns):
        first_error = first_error or "wrong reply count"
    return valid, first_error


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
    asked = replays(args.runs, args.games, None if args.whole_games else args.turns, from_events=args.from_events)
    cases = [(request, victory) for request in asked for victory in args.victory or VICTORIES]
    if not cases:
        print(f"no recorded game of {SHORTEST_GAME} turns in {args.runs}")
        return 2

    if args.old.is_file() and args.new.is_file() and filecmp.cmp(args.old, args.new, shallow=False):
        print("The two paths contain identical executable bytes. This tests repeatability only. "
              "For separate worktrees, build with separate cargo --target-dir paths.")

    def both(case):
        request, victory = case
        inputs = request.run, request.turns, victory, genes
        return case, decide(args.old, *inputs), decide(args.new, *inputs)

    different = answered = 0
    incomplete = False
    reached = dict.fromkeys(args.reach, 0)
    with ThreadPoolExecutor(args.jobs) as pool:
        for (request, victory), old, new in pool.map(both, cases):
            run, turns = request.run, request.turns
            if old != new:
                changed = differing_turns(turns, old, new)
                different += len(changed) or 1
                at = f"turn {changed[0]}" if changed else "same replies"
                print(f"DIFFERENT {run.name} {at} for {victory} (exit {old.status}, {new.status})")
                print(first_difference(old, new))
            # A matching pair needs one validation. Different replies already
            # fail the comparison. Count coverage on the old build as before.
            valid, error = usable_replies(request, old)
            if error:
                incomplete = True
                print(f"INCOMPLETE {run.name} for {victory}: expected {len(turns)}, "
                      f"got {len(old.replies)} replies ({len(valid)} usable) from the old build: {error}")
            answered += len(valid)
            for text in reached:
                reached[text] += sum(text in reply for reply in valid)
    unanswered = sum(len(request.turns) for request, _ in cases) - answered
    missing = "no usable reply" if args.from_events else "no reply"
    print(f"{answered} decisions of {len({request.run for request in asked})} recorded games: {different} differ"
          + (f"; {unanswered} more had {missing} from the old build" if unanswered else ""))
    for text, count in reached.items():
        print(f"  {text}: in {count} replies" + ("" if count else ", so its code is not proved"))
    if different:
        return 1
    return 0 if not incomplete and all(reached.values()) else 2


if __name__ == "__main__":
    sys.exit(main())
