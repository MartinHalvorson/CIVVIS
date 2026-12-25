#!/usr/bin/env python3
"""Extract concrete unattended-game recovery signals from CIVVIS state.

The GUI controller emits a ``blocked`` event every time Civ VI refuses to end a
turn. Most such notifications clear on the next controller pass. A repeated
unit notification on the same turn is different: the game is waiting for an
order while the controller keeps reporting that it has already made its
complete pass. No turn can advance from that state.

This dependency-free reader is separate from the shell watchdog so its
interpretation of the live JSONL evidence is unit-tested.
"""

from __future__ import annotations

import argparse
import json
import math
import sys
import time
from collections.abc import Iterable
from datetime import datetime
from pathlib import Path
from typing import Any


UNIT_BLOCKERS = frozenset({
    "ENDTURN_BLOCKING_UNITS",
    "ENDTURN_BLOCKING_UNIT_NEEDS_ORDERS",
    "ENDTURN_BLOCKING_STACKED_UNITS",
})
TERMINAL_KINDS = frozenset({"outcome", "summary", "finished"})
# ⚠⚠ SIGHTINGS ARE NOT TIME. Six sightings once took about two minutes, because
# the mod re-raised a stuck blocker every few seconds. Once the mod answered
# within 0.1 s (2026-10-04), six sightings fit inside one healthy turn. Run
# `civvis-20261004T192700Z` logged seven `blocked ENDTURN_BLOCKING_UNITS` at
# t105 in 0.7 s, the end-turn force cleared them, t106 landed 3 s later, and
# the watchdog still killed the game four seconds after that and reloaded its
# autosave. A wedge is a blocker that is still there a minute after it was
# first seen, so the CLI requires that age as well as the count.
BLOCKER_MIN_AGE_S = 60.0
GAME_TERMINAL_KINDS = TERMINAL_KINDS | frozenset({"victory"})
# Match civ6_play.py --ai-stall-seconds. The mod has already waited 30 s.
AI_STALL_ADVANCE_S = 60.0
# The host's ordinary per-reply budget is 30 seconds. Cap single receipts
# at a minute so a corrupt lease cannot suppress recovery indefinitely.
DEAL_REPLY_DEFAULT_S = 30.0
DEAL_REPLY_MAX_S = 60.0


def _turn(event: dict[str, Any]) -> int | None:
    try:
        return int(event["turn"])
    except (KeyError, TypeError, ValueError):
        return None


def _utc_seconds(event: dict[str, Any]) -> float | None:
    """Return the relay's receipt stamp as epoch seconds, if it has one."""
    stamp = event.get("utc")
    if not isinstance(stamp, str):
        return None
    try:
        return datetime.fromisoformat(stamp.replace("Z", "+00:00")).timestamp()
    except ValueError:
        return None


class _DealReplyWindows:
    """Read the live reasons the controller has not submitted End Turn."""

    def __init__(self) -> None:
        self.windows: dict[tuple[int, int, str], float] = {}
        self.receipts: set[tuple[int, int, str, str | int | None]] = set()

    def observe(self, event: dict[str, Any], turn: int) -> bool:
        """Return true on a fresh bounded lease, never on a repeated notice."""

        kind, phase = event.get("kind"), event.get("phase")
        if kind not in ("deal_active_hold", "deal_session", "deal_turn_hold"):
            return False
        target = event.get("target")
        if type(target) is not int or target < 0:
            return False
        slot = (turn, target, "closed" if kind == "deal_turn_hold" else "active")
        if phase == "released" or (kind == "deal_session"
                                   and phase in ("answered", "unanswered")):
            self.windows.pop(slot, None)
            return False
        if kind == "deal_active_hold" and phase == "holding":
            receipt = (*slot, "opening")
            seconds = event.get("seconds", DEAL_REPLY_DEFAULT_S)
        elif kind == "deal_session" and phase == "asked" and event.get("sent") is True:
            session = event.get("session")
            receipt = (*slot, session if type(session) is int else "asked")
            seconds = event.get("hold", DEAL_REPLY_DEFAULT_S)
        elif kind == "deal_turn_hold" and phase == "held":
            receipt = (*slot, "held")
            seconds = event.get("seconds", DEAL_REPLY_DEFAULT_S)
        else:
            return False
        at = _utc_seconds(event)
        if (at is None or type(seconds) not in (int, float)
                or not 0 < seconds <= DEAL_REPLY_MAX_S or not math.isfinite(seconds)
                or receipt in self.receipts):
            return False
        self.receipts.add(receipt)
        # The active-hold notice can follow the more precise submitted ask.
        self.windows[slot] = max(self.windows.get(slot, at), at + seconds)
        return True

    def holds(self, turn: int, at: float | None) -> bool:
        return any(owner_turn == turn and (at is None or at < until)
                   for (owner_turn, _, _), until in self.windows.items())


def repeating_unit_blocker(
    events: Iterable[dict[str, Any]],
    *,
    now: float | None = None,
    min_age_s: float = 0.0,
) -> tuple[int, str, int] | None:
    """Return the newest unresolved unit-blocker turn and its sightings.

    The count is scoped to one ``(turn, blocker)`` tuple. A normal turn may
    report one or two unit reminders; repeated notifications on that same turn
    prove that the controller's recovery has failed only when it is permitted
    to end the turn. A native deal reply lease restarts the count, and no
    notification while that lease owns End Turn is counted. A later turn or
    terminal event makes an older notification irrelevant.

    With ``now`` and ``min_age_s``, a blocker whose first sighting on its turn
    is younger than ``min_age_s`` is not reported yet. A sighting without a
    ``utc`` stamp cannot be aged and counts as old.
    """

    latest: tuple[int, str] | None = None
    counts: dict[tuple[int, str], int] = {}
    first_seen: dict[tuple[int, str], float | None] = {}
    latest_turn = -1
    terminal_turns: set[int] = set()
    deal = _DealReplyWindows()

    for event in events:
        kind = event.get("kind")
        turn = _turn(event)
        if turn is not None and kind == "turn":
            latest_turn = max(latest_turn, turn)
        if turn is not None and _terminal_game_event(event):
            terminal_turns.add(turn)
        if turn is not None and deal.observe(event, turn):
            # Native T9 t215 emitted 311 "forced" blocker notices while
            # an asked deal then a closed ask's reply window prevented the
            # request. It actually sent End Turn only after both released.
            if latest is not None and latest[0] == turn:
                latest = None
            for blocker in UNIT_BLOCKERS:
                counts.pop((turn, blocker), None)
                first_seen.pop((turn, blocker), None)
        if kind != "blocked" or turn is None:
            continue
        blocker = event.get("blocker")
        if blocker not in UNIT_BLOCKERS:
            continue
        at = _utc_seconds(event)
        if deal.holds(turn, at):
            continue
        key = (turn, str(blocker))
        counts[key] = counts.get(key, 0) + 1
        if key not in first_seen:
            first_seen[key] = at
        latest = key

    if latest is None:
        return None
    turn, blocker = latest
    if latest_turn > turn or any(done_turn >= turn for done_turn in terminal_turns):
        return None
    seen = first_seen.get(latest)
    if now is not None and seen is not None and now - seen < min_age_s:
        return None
    return turn, blocker, counts[latest]


def ai_phase_stall(
    events: Iterable[dict[str, Any]], *, now: float | None = None
) -> tuple[int, float] | None:
    """Return ``(turn, waited)`` for an unresolved ``ai_phase_stall``, or None.

    The mod emits one warning after `AiPhaseStallSeconds` without a rival
    advancing. A second rival can then hang on the same turn. A later
    ``turn``, a terminal event or the agent's receipt for that exact
    warning resolves it. The watchdog can poll the instant the report lands,
    before the harness has given a busy core or a turn handoff time to finish.
    In 61 reports on Dec 6–12, 17 of the 18 that reached a later turn had a
    busy core, no active player, or only our own seat active. Allow these
    reports the harness's window, measured from the first receipt of that warning.
    An idle rival can still be handed over immediately.
    """

    stall: tuple[int, float] | None = None
    last_report: tuple[int, str, int] | None = None
    first_report: float | None = None
    handoff = False
    local_player: int | None = None
    latest_turn = -1
    terminal_turns: set[int] = set()
    for event in events:
        kind = event.get("kind")
        turn = _turn(event)
        if turn is None:
            continue
        if kind == "turn":
            if turn >= latest_turn:
                seat = event.get("local_player")
                local_player = seat if type(seat) is int and seat >= 0 else None
            latest_turn = max(latest_turn, turn)
        elif kind in GAME_TERMINAL_KINDS:
            terminal_turns.add(turn)
        elif kind == "ai_phase_advanced":
            if (last_report and type(event.get("turn")) is int
                    and type(event.get("stall_id")) is int
                    and (turn, event.get("run"), event["stall_id"]) == last_report):
                stall = None
        elif kind == "ai_phase_stall":
            run, serial = event.get("run"), event.get("stall_id")
            if last_report:
                last_turn, last_run, last_id = last_report
                if turn < last_turn or (turn == last_turn and (
                        run != last_run or type(serial) is not int or serial <= last_id)):
                    continue
            last_report = ((turn, run, serial) if run and type(serial) is int and serial > 0 else None)
            if stall is None or stall[0] != turn:
                first_report = _utc_seconds(event)
            active = event.get("active_players")
            handoff = event.get("core_busy") is True or active == [] or (
                latest_turn == turn and local_player is not None
                and isinstance(active, list) and len(active) == 1
                and type(active[0]) is int and active[0] == local_player
            )
            try:
                waited = float(event.get("waited") or 0.0)
            except (TypeError, ValueError):
                waited = 0.0
            stall = (turn, waited)
    if stall is None:
        return None
    turn, _ = stall
    if latest_turn > turn or any(done >= turn for done in terminal_turns):
        return None
    if handoff and first_report is not None:
        age = (time.time() if now is None else now) - first_report
        if 0 <= age < AI_STALL_ADVANCE_S:
            return None
    return stall


def _nonnegative_int(value: Any) -> int | None:
    """Return an integer status field, excluding bools and negative values."""

    if isinstance(value, bool):
        return None
    try:
        number = int(value)
    except (TypeError, ValueError):
        return None
    return number if number >= 0 else None


def _terminal_game_event(event: dict[str, Any]) -> bool:
    """Whether this event ends our current game rather than a rival's seat."""

    kind = event.get("kind")
    return (kind in GAME_TERMINAL_KINDS
            or (kind == "defeat" and bool(event.get("ours"))))


def synchronized_progress_token(
    status: dict[str, Any],
    events: Iterable[dict[str, Any]],
    *,
    max_turn_skew: int = 1,
) -> tuple[int, int, int, int] | None:
    """Return a stable progress token only for the current, live game.

    A native ``/status`` response can belong to a mirror whose follower died
    before a new game began. Restarting the game from that stale page would
    throw away a healthy attempt. Therefore the no-progress watchdog is armed
    only after its mirror turn agrees (within one turn) with a ``turn`` event
    in *this* run's JSONL. The token changes for a new mirror process, turn,
    published frame, or locally recorded turn.

    Non-turn events are deliberately not part of the token. A modal can emit
    the same blocked notice forever while no turn or frame advances; that is
    exactly the frozen state this guard must recover. Terminal events disarm
    it so a result screen is left to the normal harness teardown.
    """

    if max_turn_skew < 0:
        return None
    mirror_turn = _nonnegative_int(status.get("turn"))
    frame_sequence = _nonnegative_int(status.get("frame_sequence"))
    server_instance = _nonnegative_int(status.get("server_instance"))
    if (mirror_turn is None or frame_sequence is None
            or server_instance is None):
        return None

    latest_turn: int | None = None
    for event in events:
        if _terminal_game_event(event):
            return None
        kind = event.get("kind")
        if kind != "turn":
            continue
        turn = _turn(event)
        if turn is not None:
            latest_turn = max(latest_turn, turn) if latest_turn is not None else turn

    # A game has not started merely because a staged mirror reports turn zero.
    # Requiring a local turn also prevents a previous game visible at :8610
    # from being mistaken for the brand-new run that is still in setup.
    if latest_turn is None or latest_turn < 1 or mirror_turn < 1:
        return None
    if abs(mirror_turn - latest_turn) > max_turn_skew:
        return None
    return server_instance, mirror_turn, frame_sequence, latest_turn


def events_from(path: Path) -> Iterable[dict[str, Any]]:
    """Stream a live log; the watchdog probes it several times per poll."""

    try:
        with path.open(encoding="utf-8") as handle:
            for line in handle:
                try:
                    event = json.loads(line)
                except json.JSONDecodeError:
                    continue
                if isinstance(event, dict):
                    yield event
    except OSError:
        return


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Print a watchdog signal from a CIVVIS event log."
    )
    parser.add_argument("events", type=Path, nargs="?",
                        help="event log for the repeating-unit-blocker signal")
    parser.add_argument("--progress", type=Path, metavar="EVENTS",
                        help="read /status JSON from stdin and print a synchronized progress token")
    parser.add_argument("--ai-stall", action="store_true",
                        help="print `turn waited` for an unresolved ai_phase_stall instead")
    parser.add_argument("--blocker-min-age", type=float, default=BLOCKER_MIN_AGE_S,
                        help="seconds a unit blocker must have persisted on its turn")
    parser.add_argument("--max-turn-skew", type=int, default=1,
                        help="largest allowed mirror/local turn difference for --progress")
    args = parser.parse_args()
    if args.progress is not None:
        try:
            status = json.load(sys.stdin)
        except (json.JSONDecodeError, OSError, TypeError, ValueError):
            return 0
        if not isinstance(status, dict):
            return 0
        token = synchronized_progress_token(
            status,
            events_from(args.progress),
            max_turn_skew=args.max_turn_skew,
        )
        if token is not None:
            print(*token)
        return 0
    if args.events is None:
        parser.error("events is required unless --progress is used")
    if args.ai_stall:
        stall = ai_phase_stall(events_from(args.events))
        if stall is not None:
            print(stall[0], f"{stall[1]:g}")
        return 0
    result = repeating_unit_blocker(events_from(args.events), now=time.time(),
                                    min_age_s=args.blocker_min_age)
    if result is not None:
        print(*result)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
