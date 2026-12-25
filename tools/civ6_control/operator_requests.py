"""What the operator asks of a running game, passed on to the control mod.

Three requests, each one a file on the host that outlives the process that
wrote it: retire this game (`operator_retire`), hold it, and play it at a
watch pace (`live_pause`). The loop that watches a game calls these relays on
every pass; each turns the request that stands into its row in the run's
orders channel, and tries again later when the row could not be written.
"""

from __future__ import annotations

import sys
import time
from pathlib import Path
from typing import Any

from . import live_pause, operator_retire, restart_handoff
from .orders import request_retire, set_operator_pace, set_operator_pause

#: How long an unanswered retirement waits before its order is written again.
RETIRE_RETRY_S = 15.0
#: The same for a pause or a pace, which cost one small write each.
HOLD_RETRY_S = 1.0


class RetireRelay:
    """Turns one durable host request into the control mod's native action."""

    def __init__(self, run_dir: Path, tag: str, orders_db: Path, *,
                 speaker: str = "retire", can_restart: bool = True) -> None:
        self.run_dir = run_dir
        self.tag = tag
        self.orders_db = orders_db
        self.speaker = speaker
        self.can_restart = can_restart
        self.asked: tuple | None = None
        self.last_attempt = 0.0

    def pass_on(self, turn: Any) -> dict[str, Any] | None:
        """Write the standing request's order if one is due; the request, or None."""
        request = operator_retire.read_pending_request(self.run_dir, self.tag)
        if request is None:
            return None
        identity = (request.get("tag"), request.get("requested_utc"))
        now = time.monotonic()
        if identity == self.asked and now - self.last_attempt < RETIRE_RETRY_S:
            return request
        self.asked, self.last_attempt = identity, now
        if not isinstance(turn, int) or turn < 0:
            sent = False
            detail = "no in-run turn is available for the native retire request"
        else:
            sent = request_retire(
                self.orders_db, self.tag, turn, str(request.get("reason") or "operator"),
                # Parked only while a restart mode is on; else the old retire.
                restart=(self.can_restart and bool(request.get("restart"))
                         and restart_handoff.restart_mode() != restart_handoff.MODE_OFF),
            )
            detail = ("wrote native retire order; awaiting control-mod acknowledgement"
                      if sent else "could not write the native retire order")
        try:
            operator_retire.record_attempt(self.run_dir, request, detail)
        except OSError as error:
            # The retirement request remains present, so a transient full disk
            # or filesystem failure can be retried without falsely claiming an
            # outcome. Never let reporting itself take a healthy game down.
            print(f"[{self.speaker}] could not record retirement state: {error}",
                  file=sys.stderr, flush=True)
        print(f"[{self.speaker}] {'requested' if sent else 'waiting'}: {detail}", flush=True)
        return request


class HoldRelay:
    """The operator's Pause and watch pace.

    ★ THE PAUSE is the CIVVIS page's Pause button, or `python3 -m
    civ6_control.live_pause pause`. The request is one host file; the mod hears
    it as a `pause` row in this run's orders channel and stops playing on the
    next tick of our turn (or at the next opening, if this turn's end is
    already sent), so Civilization VI itself waits on us.

    ★ THE WATCH PACE rides the same poll: the page's pace on the live mirror
    (`live_pause.requested_pace_ms`) becomes a `pace` row the mod holds each
    turn's opening to. Absent or Lightning is no row and no wait.
    """

    def __init__(self, tag: str, orders_db: Path) -> None:
        self.tag = tag
        self.orders_db = orders_db
        self.pause_sent: bool | None = None
        self.pause_attempt = 0.0
        self.pace_sent: int | None = None
        self.pace_attempt = 0.0

    def pass_on(self, turn: Any) -> bool:
        """Bring the channel in line with the page; whether a pause is asked for."""
        wanted = live_pause.requested()
        now = time.monotonic()
        self._pass_on_pace(now)
        if wanted != self.pause_sent and now - self.pause_attempt >= HOLD_RETRY_S:
            self.pause_attempt = now
            if set_operator_pause(self.orders_db, self.tag,
                                  turn if isinstance(turn, int) and turn >= 0 else None,
                                  wanted):
                if wanted or self.pause_sent is not None:
                    print("[pause] operator " + (
                        "asked for a pause; the seat holds on its next tick of "
                        "our turn" if wanted else "lifted the pause"), flush=True)
                self.pause_sent = wanted
        return wanted

    def _pass_on_pace(self, now: float) -> None:
        pace = live_pause.requested_pace_ms()
        if pace == self.pace_sent or now - self.pace_attempt < HOLD_RETRY_S:
            return
        self.pace_attempt = now
        if set_operator_pace(self.orders_db, self.tag, pace):
            if pace or self.pace_sent is not None:
                print(f"[pace] watch pace {pace} ms per turn" if pace
                      else "[pace] watch pace lifted; the game plays at full speed",
                      flush=True)
            self.pace_sent = pace
