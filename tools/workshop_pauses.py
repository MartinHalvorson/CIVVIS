"""Summarize Single Player planner interruptions in a local Automation.log.

    python3 tools/workshop_pauses.py Automation.log

Use the original log, including any parts after a timeout. Print only
recognized timings, counters and locations. A dispatch tells us that the
agent replied. It cannot confirm the moves or certify the release.
"""
from __future__ import annotations

import argparse
from collections import defaultdict
import json
from pathlib import Path
import re
from typing import Iterable

import workshop_game as game


OPEN = re.compile(r"open seat=(\d+) turn=(\d+) human=(true|false)")
CLOSE = re.compile(r"close human=(false|true) seat=(\d+) turn=(\d+) why=(agent|planner) presses=\d+(?: quiet)?")
NOTICE = re.compile(r"embedded (time limit|missed turn|invalid decision|late decision|board limit|"
                    r"turn changed while deciding|unexpected board|unavailable|wrong seat|"
                    r"update error|missing seat|missing plan)(?: seat=(\d+) turn=(\d+) again=(\d+))?")


def seat_report() -> dict:
    return dict(openings=0, dispatches=0, last_dispatch=None, unmarked=[], unfinished=[],
                closed_without_reply=[], still_marked=[], measured=0, slowest=None)


class Session:
    """Never give a timed-out seat credit for a dispatch by another seat or a later load."""

    def __init__(self, line: int):
        self.start = line
        self.turn = None
        self.current = None
        self.frame = None
        self.count = 0
        self.notices = []
        self.awaiting = defaultdict(list)
        self.seats = defaultdict(seat_report)
        self.measured = set()
        self.unreadable = 0

    def interrupt(self):
        if self.current:
            seat, turn = self.current
            self.seats[seat]["unfinished"].append(turn)
            self.current = None

    def finish(self):
        self.interrupt()
        return dict(line=self.start, seats=dict(self.seats), notices=self.notices, unreadable=self.unreadable)

    def start_turn(self, match: re.Match):
        self.interrupt()
        seat, self.turn = map(int, match.groups()[:2])
        self.current = seat, self.turn
        self.frame, self.count = None, 0
        self.seats[seat]["openings"] += 1
        if match[3] == "false":
            self.seats[seat]["unmarked"].append(self.turn)

    def receive(self, message: str, line: int):
        if match := game.DECIDED.fullmatch(message):
            seat, turn, frame, seen, applied, refused = map(int, match.groups()[:6])
            ordered = frame == 0 if self.frame is None else frame > self.frame
            if self.current != (seat, turn) or not ordered or applied + refused > seen:
                self.unreadable += 1
                return
            self.frame = frame
            self.count += 1
            self.seats[seat]["dispatches"] += 1
            self.seats[seat]["last_dispatch"] = turn
            if frame == 0:
                for notice in self.awaiting.pop(seat, []):
                    if turn > notice["turn"]:
                        notice["next_dispatch"] = turn
                    else:
                        self.awaiting[seat].append(notice)
        elif match := CLOSE.fullmatch(message):
            seat, turn = int(match[2]), int(match[3])
            if self.current != (seat, turn):
                self.unreadable += 1
                return
            if match[1] == "true":
                self.seats[seat]["still_marked"].append(turn)
            if not self.count:
                self.seats[seat]["closed_without_reply"].append(turn)
            self.current = None
        elif match := NOTICE.fullmatch(message):
            reason = match[1]
            retry = None
            if match[2] is not None:
                seat, turn, retry = map(int, match.groups()[1:])
                scope = "seat"
            elif reason == "missed turn":
                # This message can precede the opening of the affected seat.
                seat = turn = None
                scope = "unspecified"
            else:
                seat, turn = self.current or (None, None)
                scope = "planner"
            notice = dict(reason=reason, line=line, seat=seat, turn=turn, scope=scope,
                          dispatches=self.count if self.current == (seat, turn) else None,
                          retry=retry, next_dispatch=None)
            self.notices.append(notice)
            if seat is not None:
                self.awaiting[seat].append(notice)
        elif match := game.TIME.fullmatch(message):
            seat, turn, looks = map(int, match.groups()[:3])
            if (seat, turn) in self.measured:
                self.unreadable += 1
                return
            self.measured.add((seat, turn))
            row = self.seats[seat]
            row["measured"] += 1
            seconds = float(match[5])
            if not row["slowest"] or seconds > row["slowest"]["thinking_s"]:
                row["slowest"] = dict(turn=turn, looks=looks, thinking_s=seconds,
                                      frames=int(match[9]), work=int(match[10]))
        elif message not in ("embedded active", "embedded ready"):
            self.unreadable += 1


def inspect(lines: Iterable[str], *, trial=False) -> dict:
    prefix = "CIVTRY_SOLO " if trial else "CIVVIS_SOLO "
    sessions = []
    session = None
    for number, line in enumerate(lines, 1):
        if not line.startswith(prefix):
            continue
        message = line[len(prefix):].strip()
        if not message.startswith(("embedded ", "open ", "close ", "decided ", "time ")):
            continue
        # Bound numeric fields before int/float conversion. Do not copy log
        # fragments to the report, even when the reporter does not recognize them.
        if session is None:
            session = Session(number)
        if len(message) > 512 or re.search(r"\d{16}", message):
            session.unreadable += 1
            continue
        opening = OPEN.fullmatch(message)
        rewound = opening and session.turn is not None and int(opening[2]) < session.turn
        if rewound or (message == "embedded ready" and session.start != number):
            sessions.append(session.finish())
            session = Session(number)
        if opening:
            session.start_turn(opening)
        else:
            session.receive(message, number)
    if session:
        sessions.append(session.finish())
    if not any(part["seats"] or part["notices"] for part in sessions):
        raise ValueError("no recognized Single Player turns or interruption notices")
    return dict(sessions=sessions)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path, help="the local Automation.log from a Single Player game")
    parser.add_argument("--trial", action="store_true", help="read only renamed local trial seats")
    args = parser.parse_args()
    with args.log.open(encoding="utf-8-sig", errors="replace") as lines:
        print(json.dumps(inspect(lines, trial=args.trial), indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
