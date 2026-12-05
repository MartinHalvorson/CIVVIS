"""Require stable positive screen evidence before retrying a launch.

Native T7 20261204T105503Z spent 397 seconds after the first Start click
waiting on an unchanged Create Game page. The Start button is also visible
briefly after a click that *does* work. Only a later, repeated, matching
heading and button read can nominate an earlier verified recovery.
"""

from __future__ import annotations

Point = tuple[int, int]
Controls = tuple[Point, Point]
Window = tuple[int, int, int, int]
Band = tuple[float, float, float, float]

CREATE_GAME_HEADING = (0.20, 0.07, 0.80, 0.25)
MINIMUM_AGE = 60.0
PROBE_INTERVAL = 6.0
MAX_PAIR_GAP = 14.0
POINT_DRIFT = 4


def in_band(point: Point, window: Window, band: Band) -> bool:
    x, y, w, h = window
    left, top, right, bottom = band
    return (x + w * left <= point[0] <= x + w * right
            and y + h * top <= point[1] <= y + h * bottom)


def same_controls(first: Controls, second: Controls) -> bool:
    return all(abs(a - b) <= POINT_DRIFT
               for p, q in zip(first, second) for a, b in zip(p, q))


class CreateGameStall:
    """Pace reads and compare two captured points from a single launch attempt."""

    def __init__(self, started_at: float):
        self.started_at = started_at
        self._last_probe: float | None = None
        self._first: tuple[float, Controls] | None = None
        self._confirmed: Controls | None = None

    def due(self, now: float) -> bool:
        return (now - self.started_at >= MINIMUM_AGE
                and (self._last_probe is None or now - self._last_probe >= PROBE_INTERVAL))

    def observe(self, now: float, controls: Controls | None) -> bool:
        if not self.due(now):
            return False
        self._last_probe = now
        if controls is None:
            self.reset()
            return False
        if self._first is not None:
            first_time, first = self._first
            if PROBE_INTERVAL <= now - first_time <= MAX_PAIR_GAP and same_controls(first, controls):
                self._confirmed = controls
                return True
        self._first = (now, controls)
        self._confirmed = None
        return False

    def agrees(self, fresh: Controls | None) -> bool:
        """A new frame must keep the same controls immediately before Back."""
        return (self._confirmed is not None and fresh is not None
                and same_controls(self._confirmed, fresh))

    def reset(self) -> None:
        self._first = None
        self._confirmed = None
