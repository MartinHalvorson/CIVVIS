"""Verify a completed, fresh Single Player test from the game's own receipts.

    python3 tools/workshop_game.py STAGE/content LOGS/Automation.log --seats 1 2 3 --turns 6

Use the CIVVIS seats only, even in a split game. A renamed local test alongside
Steam uses --trial. The log need not contain the board or any planned moves.
This tests controller and dispatch coverage, not legality or action efficacy.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
from typing import Iterable

START = re.compile(r"open seat=(\d+) turn=(\d+) human=true")
DONE = re.compile(r"close human=false seat=(\d+) turn=(\d+) why=agent presses=(\d+)")
DECIDED = re.compile(r"decided seat=(\d+) turn=(\d+) frame=(\d+) seen=(\d+) applied=(\d+) refused=(\d+)")
IMAGE = re.compile(r'^local image=\{module="([a-f0-9]{64})"\}$', re.M)


def inspect(lines: Iterable[str], module: str, seats: list[int], turns: int, *, trial: bool = False) -> dict:
    if not seats or len(seats) != len(set(seats)) or min(seats) < 1 or turns < 1:
        raise ValueError("name distinct CIVVIS seats and a positive number of turns")
    prefix = "CIVTRY_SOLO " if trial else "CIVVIS_SOLO "
    expected = set(seats)
    ready = active = loaded = False
    current = last = None
    complete: dict[int, set[int]] = {}
    batches = replans = seen = applied = refused = 0
    for line_num, line in enumerate(lines, 1):
        if not line.startswith(prefix):
            continue
        message = line[len(prefix):].strip()

        def require(condition, reason):
            if not condition:
                raise ValueError(f"line {line_num}: {reason}")

        if message == "embedded ready":
            require(not ready, "second game in this log")
            ready = True
        elif message.startswith("module "):
            require(ready and not loaded and message == "module " + module, "wrong or repeated planner image")
            loaded = True
        elif message == "embedded active":
            require(loaded and current and not active, "unexpected activation")
            active = True
        elif message.startswith("embedded "):
            raise ValueError(f"line {line_num}: planner stopped ({message[9:]})")
        elif message.startswith("open "):
            match = START.fullmatch(message)
            require(loaded and not current and match, "missing planner or invalid turn start")
            seat, turn = map(int, match.groups())
            require(seat in expected and seat not in complete.get(turn, ()), "unexpected or repeated seat")
            require(not complete or turn >= max(complete), "turn went backwards")
            current, last = (seat, turn), None
        elif message.startswith("decided "):
            match = DECIDED.fullmatch(message)
            require(active and match, "missing activation or malformed dispatcher receipt")
            seat, turn, frame, count, good, bad = map(int, match.groups())
            require(current == (seat, turn), "another seat or turn received this decision")
            require(frame == 0 if last is None else frame > last, "missing opening or repeated frame")
            last = frame
            batches += 1
            replans += int(frame > 0)
            seen += count
            applied += good
            refused += bad
        elif message.startswith("close "):
            match = DONE.fullmatch(message)
            require(match and last is not None, "no decision or abnormal handoff")
            seat, turn, presses = map(int, match.groups())
            require(current == (seat, turn) and presses > 0, "wrong or unfinished handoff")
            complete.setdefault(turn, set()).add(seat)
            current = last = None

    if current or not active or len(complete) < turns:
        raise ValueError("no active planner, unfinished handoff or too few complete turns")
    if max(complete) - min(complete) + 1 != len(complete) or any(row != expected for row in complete.values()):
        raise ValueError("missing a CIVVIS seat or a whole turn")
    if not seen:
        raise ValueError("no orders reached the dispatcher")
    return dict(module=module, seats=sorted(seats), first=min(complete), last=max(complete),
                turns=len(complete) * len(seats), decisions=batches, replans=replans,
                seen=seen, reported_applied=applied, refused=refused)


def verify(content: Path, log: Path, seats: list[int], turns: int, *, trial: bool = False) -> dict:
    loader = (content / "CivvisPlanner.lua").read_text(encoding="utf-8")
    found = IMAGE.findall(loader)
    if len(found) != 1:
        raise ValueError("expected one generated planner module in the staged item")
    with log.open(encoding="utf-8-sig", errors="replace") as lines:
        return inspect(lines, found[0], seats, turns, trial=trial)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("content", type=Path)
    parser.add_argument("log", type=Path)
    parser.add_argument("--seats", type=int, nargs="+", required=True)
    parser.add_argument("--turns", type=int, default=1, help="minimum complete rounds")
    parser.add_argument("--trial", action="store_true", help="read only renamed local trial seats")
    args = parser.parse_args()
    print(json.dumps(verify(args.content, args.log, args.seats, args.turns, trial=args.trial), indent=2))
