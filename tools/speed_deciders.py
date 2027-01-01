#!/usr/bin/env python3
"""Count work by two native civvis_orders builds on identical recordings on a Mac.

    python3 tools/live_decisions.py games --out /tmp/games
    python3 tools/speed_deciders.py OLD NEW --games /tmp/games --rounds 2
    python3 tools/speed_deciders.py OLD NEW --games /tmp/games --rounds 2 --complete-file

The default plays each frame as it arrives, through the live check's last turn.
With --all-frames it continues through every playable frame in file order,
including replans and reloads. Terminal exports stay in the log.
With --complete-file the worker sees the entire journal and answers the last
nonterminal board of each eligible turn. That measures historical replay.
All modes use this checkout's live genes for the recorded lane. Only the
worker is counted. A changed reply, verdict or explanation invalidates the reading.
Both workers must identify the requested turn and frame in each decision.
"""

from __future__ import annotations

import argparse
from collections import Counter
import filecmp
import gzip
from pathlib import Path
import shutil
import sys
import tempfile
from typing import NamedTuple

from compare_deciders import board_frames
import live_decisions as live
import speed_ab


class Reading(NamedTuple):
    replies: list[str]
    reasons: list[str]
    counts: dict[str, int]


def measure(binary: Path, log: Path, complete: bool, *, all_frames: bool = False) -> Reading:
    if complete and all_frames:
        raise ValueError("a complete file cannot be replayed incrementally")
    lane = log.name.partition("--")[0]
    with tempfile.TemporaryDirectory() as folder, tempfile.TemporaryFile("w+") as said:
        command = [str(speed_ab.COUNTER), "-l", *live.worker_command(binary, folder, lane), "--explain"]
        path = Path(folder) / "events.jsonl"
        if complete:
            with gzip.open(log, "rb") as source, path.open("wb") as events:
                shutil.copyfileobj(source, events)
            frames = sorted(board_frames(path).items())
            replies, trouble = live.play(command, frames, said, full_replies=True)
        else:
            with gzip.open(log, "rt", encoding="utf-8") as source, path.open("w", encoding="utf-8") as events:
                frames = live.growing_frames(source, events, None if all_frames else live.LAST_TURN,
                                             skip_terminal=all_frames)
                replies, trouble = live.play(command, frames, said, full_replies=True)
        if trouble or not replies:
            raise ValueError(f"{log.name} with {binary}: {trouble or 'no recorded boards'}")
        said.seek(0)
        lines = said.read().splitlines()
    # Read the counter's footer separately from any numbers in explanations.
    counts = speed_ab.read_counts("\n".join(line for line in lines if line.lstrip()[:1].isdigit()))
    if not counts or min(counts.values()) <= 0:
        raise ValueError(f"{log.name} with {binary}: missing Mac instruction or cycle counts")
    return Reading(replies, [line for line in lines if line.startswith("[why]")], counts)


def compare(old: Path, new: Path, logs: list[Path], rounds: int, complete: bool,
            *, all_frames: bool = False) -> None:
    if not logs or rounds < 1:
        raise ValueError("need at least one recording and one round")
    totals = [Counter(), Counter()]
    replies = reasons = 0
    for repeat in range(rounds):
        for i, log in enumerate(logs):
            # Alternate the first worker, including on the same file next round.
            order = (1, 0) if (i + repeat) % 2 else (0, 1)
            pair = {side: measure((old, new)[side], log, complete, all_frames=all_frames) for side in order}
            if pair[0].replies != pair[1].replies:
                raise ValueError(f"{log.name}: replies differ")
            if pair[0].reasons != pair[1].reasons:
                raise ValueError(f"{log.name}: explanations differ")
            for side, reading in pair.items():
                totals[side].update(reading.counts)
            replies += len(pair[0].replies)
            reasons += len(pair[0].reasons)

    mode = f"growing logs through turn {live.LAST_TURN}"
    if all_frames:
        mode = "growing logs, all playable frames"
    elif complete:
        mode = "complete files"
    print(f"{mode} (games={len(logs)}, rounds={rounds}), {replies:,} replies and {reasons:,} reason lines matched")
    for name in ("instructions", "cycles"):
        before, after = (total[name] for total in totals)
        print(f"{name} {before:,} to {after:,} ({after / before - 1:+.2%} pooled)")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("old", type=Path)
    parser.add_argument("new", type=Path)
    parser.add_argument("--games", required=True, type=Path, help="directory made by live_decisions.py games")
    parser.add_argument("--rounds", type=int, default=1)
    workload = parser.add_mutually_exclusive_group()
    workload.add_argument("--all-frames", action="store_true", help="play every nonterminal frame in file order")
    workload.add_argument("--complete-file", action="store_true", help="decide one board per turn on a finished log")
    args = parser.parse_args(argv)
    if sys.platform != "darwin" or not speed_ab.COUNTER.is_file():
        parser.error("worker instruction counts require /usr/bin/time -l on a Mac")
    try:
        if filecmp.cmp(args.old, args.new, shallow=False):
            print("Identical executables. This measures repeatability only.")
        compare(args.old.resolve(), args.new.resolve(), sorted(args.games.glob("*--*.gz")),
                args.rounds, args.complete_file, all_frames=args.all_frames)
    except (OSError, EOFError, ValueError) as error:
        print(f"No measurement: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
