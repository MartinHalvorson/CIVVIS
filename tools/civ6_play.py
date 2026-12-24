#!/usr/bin/env python3
"""Play a whole game of Civilization VI under program control, and record it.

One command configures a game to an exact specification, starts the game with
no window clicking, lets ``tools/civ6_control``'s mod take a seat and play it,
and writes down what happened. That is the unit the difficulty ladder is built
from: the milestone "beaten on Settler" is one of these runs ending in a
victory event, with the log that proves it kept.

Usage::

    python tools/civ6_play.py --difficulty DIFFICULTY_SETTLER --tag settler-1
    python tools/civ6_play.py --difficulty DIFFICULTY_PRINCE --max-turns 200
    python tools/civ6_play.py --status
"""

from __future__ import annotations

import argparse
import atexit
import signal
import statistics
import hashlib
import json
import math
import os
import re
import subprocess
import shutil
import sys
import tempfile
import threading
import functools
import time
import unicodedata
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parent / "civ6_control"))
import civ6_env as env  # noqa: E402
import window_layout  # noqa: E402
from civ6_control import install as modinstall  # noqa: E402
from civ6_control import rival_mods  # noqa: E402
from civ6_control.rivals import levers  # noqa: E402
from civ6_control import intro_probe_artifacts  # noqa: E402
from civ6_control import operator_presence  # noqa: E402
from civ6_control import (capture_budget, gamelock, host_health, launcher,
                          macos_capture, macos_input, macos_ocr, macos_window,
                          operator_retire, popup_clear, restart_handoff, vision,
                          watch)  # noqa: E402
from civ6_control import live_pause, mirror_sync  # noqa: E402
from civ6_control.orders import (orders_db_path, request_restart,  # noqa: E402
                                 request_retire, reset_orders_db,
                                 set_operator_pace,
                                 set_operator_pause)
from civ6_control import create_game_stall  # noqa: E402
# The mod's sentinel for a readback it could not resolve, imported rather than
# repeated: this harness and the ledger have to agree on what "unreadable"
# looks like, and a second copy of that fact is a second place for it to rot.
from civ6_ladder import UNREADABLE, with_diagnostic  # noqa: E402
from civ6_control import game_speed  # noqa: E402
import lane_force  # noqa: E402
import live_screen  # noqa: E402

RUN_ROOT = Path.home() / "civvis-civ6-runs" / "control"

# ★★ FIRAXIS SELF-PLAY (`--firaxis-self-play`): one real game in which the
# game's own AI plays every seat, timed by this harness. Operator 2026-11-24,
# for the speed timeline: how long one Civilization VI game takes when Firaxis's
# AI plays every seat, beside how long ours take.
#
# The game is the lane's, set up the way every lane game is (one human slot,
# ours, on the Create Game screen). The control mod then hands that slot to the
# engine's autoplay manager on its first turn and issues no order
# (`CivvisSelfPlay` in `civ6_control/mod/CivvisControlAgent.lua`). So nothing a
# seat of ours needs is started (no decider, no board export, no order
# channel), and nothing a result of ours publishes is written: no ladder row,
# no ledger publish, and no win is ever claimed, so no victory film is held.
#
# ★ IT IS COUNTED, THOUGH (operator 2026-12-20: "Firaxis self-play should
# represent the previous potential speed/ability of self-play games within
# firaxis. say like 6 firaxis ais competing in a hotseat game or whatever").
# A finished one puts one line on the automated testing record
# (`hotseat_testing_ledger.py record`, `record_self_play_in_background`): a
# table with no CIVVIS seat, and how long it took. The website's Firaxis
# self-play row counts those lines. No rating reads that file.
#
# ★ ITS RUNS LIVE BESIDE `control/`, NOT IN IT. Everything that reads the
# lane's games finds them by listing `control/`: the ledger's sync
# (`civ6_ladder.py`, `*/summary.json`), the mirror's follower, the desktop
# popup clearer's "is a game being played" and the clip keeper. A self-play
# game in there would be filed, followed and clicked on as one of ours. The
# wedge watchdog and the supervisor's "played turns" count read `civvis-*`
# only, which the tag's own prefix already keeps it out of.
FIRAXIS_SELF_PLAY_PREFIX = "firaxis-selfplay-"
FIRAXIS_SELF_PLAY_ROOT = RUN_ROOT.parent / "firaxis-selfplay"
#: What `civ6_civvis_climb.play_command` passes for every lane game and this
#: harness's own defaults differ from: how long the mod's closers leave a popup
#: up, and where the window goes. A self-play game takes the lane's values, so
#: the engine and the renderer are asked for the same things in both games
#: (`tools/test_civ6_firaxis_self_play.py` holds the two equal).
FIRAXIS_SELF_PLAY_LANE_FLAGS = {
    "announcement_seconds": 0.05,
    "era_announcement_seconds": 0.05,
    "dialogue_seconds": 0.25,
    "window_side": "left",
    "window_frac": 0.5,
    "window_vfrac": 0.5,
    "lock_wait": 30.0,
    "report_every": 10,
}


def firaxis_self_play(args) -> bool:
    return bool(getattr(args, "firaxis_self_play", False))


def run_root(args) -> Path:
    """Where this run's folder goes: `control/` for a game of ours."""
    return FIRAXIS_SELF_PLAY_ROOT if firaxis_self_play(args) else RUN_ROOT


def apply_firaxis_self_play(args) -> str | None:
    """Turn the parsed options into a Firaxis self-play run, or say why not.

    Called by `main` straight after parsing, and only under the flag. Returns
    the refusal, or `None` when `args` now describes the run.
    """
    if getattr(args, "load_save", None) or getattr(args, "attach_running", False):
        return ("--firaxis-self-play starts its own fresh game; it cannot load "
                "a save or attach to a running game")
    if args.tag is None:
        args.tag = FIRAXIS_SELF_PLAY_PREFIX + datetime.now(timezone.utc).strftime(
            "%Y%m%dT%H%M%SZ")
    elif not args.tag.startswith(FIRAXIS_SELF_PLAY_PREFIX):
        # A lane tag would put the run in the lane's own logs and counts.
        return (f"--firaxis-self-play needs a tag that starts with "
                f"{FIRAXIS_SELF_PLAY_PREFIX!r} (got {args.tag!r}); leave --tag "
                "out to have one made")
    seats = getattr(args, "ai_fix_seats", None)
    if seats is not None:
        numbers = [part.strip() for part in str(seats).split(",")]
        # Seat 0 is the one handed to the autoplay manager: it plays without
        # the difficulty bonus the computer seats get, so it is on neither side.
        if not all(part.isdigit() and int(part) > 0 for part in numbers):
            return (f"--ai-fix-seats takes computer seats from 1 up, such as 1,3,5 "
                    f"(got {seats!r})")
        args.ai_fix_seats = ",".join(str(seat) for seat in sorted({int(part) for part in numbers}))
    if getattr(args, "ai_fix_rest", None) == "published" and rival_mods.own_subscribed() is None:
        return ("--ai-fix-rest published needs the copy Steam keeps of CIVVIS AI fix, "
                "and this computer has none")
    if getattr(args, "ai_fix_levers", None) is not None:
        try:
            args.ai_fix_levers = levers.exposed(levers.parse(args.ai_fix_levers))
        except ValueError as wrong:
            return f"--ai-fix-levers: {wrong}"
    # No seat is ours: no decider, and no board for one.
    args.civvis_decides = False
    args.export_state = False
    args.action_transitions = False
    args.isolated_action_probes = False
    # The game's own clock, as the lane sets it: the speed's turn limit, where
    # a game nobody has won ends on Score.
    limit = game_speed.turn_limit(args.speed)
    if limit is None:
        return f"--speed {args.speed!r} is not a Civilization VI game speed"
    args.max_turns = limit
    # A stalled self-play game ends as stalled. The rescue is a click into the
    # game's window, made for a leader screen that waits on OUR answer.
    args.stall_rescues = 0
    for name, value in FIRAXIS_SELF_PLAY_LANE_FLAGS.items():
        setattr(args, name, value)
    return None


def _event_seconds(text) -> float | None:
    """An event's receipt stamp (`record`'s `utc`) as seconds, or `None`."""
    if not isinstance(text, str):
        return None
    for shape in ("%Y-%m-%dT%H:%M:%S.%fZ", "%Y-%m-%dT%H:%M:%SZ"):
        try:
            return datetime.strptime(text, shape).replace(tzinfo=timezone.utc).timestamp()
        except ValueError:
            continue
    return None


def firaxis_self_play_unseat(event: dict) -> None:
    """Read a self-play game's ending as nobody's, in place.

    The mod's victory and defeat rows are the ones every game writes: `won`
    compares the winner with the local player's team and `ours` the defeated
    player with the local player. Under autoplay the local player should be
    nobody (-1), which makes both false already. Should the engine name the
    seat it observes instead, that seat's win would hold the victory film as
    ours and its elimination would end the run with the game still going. The
    row on disk keeps what the mod wrote; what the mod said goes beside it.
    """
    kind = event.get("kind")
    if kind == "victory" and "won" in event:
        event["won_by_local_player"] = event["won"]
        event["won"] = False
    elif kind == "defeat" and "ours" in event:
        event["local_player_defeated"] = event["ours"]
        event["ours"] = False


def firaxis_self_play_note(reading: dict, event: dict) -> None:
    """Keep what a self-play run's summary is built from, row by row.

    `reading` is the run's own dict; `event` has been through `record`, so it
    carries the moment it reached this process as `utc`, beside the mod's own
    `t`: the second it was written, by the game's wall clock
    (`Automation.GetTime`, whole Unix seconds). The first `turn` row is the
    hand-over (the mod writes it as the autoplay manager takes the seat), and
    the game is over at the first of: a `victory`, or an `autoplay_end` that
    no victory came before.
    """
    kind = event.get("kind")
    if event.get("ctx") != "agent":
        return
    if kind == "autoplay":
        reading["autoplay"] = {key: event.get(key) for key in (
            "started", "turn", "turns", "seat", "observe", "manager", "error", "scale",
            "ai_fix_seats", "ai_fix_build", "ai_fix_trial", "ai_fix_rest",
            "ai_fix_rest_build", "ai_fix_lineup", "ai_fix_levers", "ai_fix_levers_build") if key in event or not key.startswith("ai_fix")}
        reading["autoplay"]["utc"] = event.get("utc")
        if wanted := reading.get("requested_lineup"):
            handover = reading["autoplay"]
            handover["requested_lineup"] = wanted
            seen = event.get("ai_fix_lineup")
            if wanted != seen:
                handover["lineup_error"] = f"Choose AI requested {wanted}, game reported {seen!r}"
        if event.get("majors"):
            reading["majors"] = event["majors"]
    elif kind == "autoplay_start":
        reading["engine_confirmed"] = True
    elif kind == "turn" and event.get("self_play") is True:
        turn = event.get("turn")
        if isinstance(turn, int) and "outcome" not in reading:
            if "first_turn" not in reading:
                reading["first_turn"], reading["first_turn_utc"] = turn, event.get("utc")
                reading["first_turn_t"] = event.get("t")
            reading["last_turn"], reading["last_turn_utc"] = turn, event.get("utc")
            reading["last_turn_t"] = event.get("t")
            if event.get("majors"):
                reading["majors"] = event["majors"]
    elif kind == "victory" and "outcome" not in reading:
        reading["outcome"] = {
            "kind": "victory", "utc": event.get("utc"), "t": event.get("t"),
            "turn": event.get("turn"),
            "team": event.get("team"), "victory": event.get("victory"),
            "victory_type": event.get("victory_type"),
        }
        if event.get("majors"):
            reading["majors"] = event["majors"]
    elif kind == "autoplay_end":
        reading["autoplay_end"] = {
            "utc": event.get("utc"), "turn": event.get("turn"),
            "after_victory": bool(event.get("after_victory")),
        }
        if "outcome" not in reading and not event.get("after_victory"):
            reading["outcome"] = {"kind": "autoplay_end", "utc": event.get("utc"),
                                  "t": event.get("t"), "turn": event.get("turn")}


def firaxis_self_play_over(event: dict) -> bool:
    """Whether this row ends a self-play run.

    A victory does, and so does the autoplay manager handing the seat back
    with nobody having won. A hand-over that did not happen ends it at once:
    the seat is nobody's then, and the game would sit on turn 1 until the
    stall clock ran out.
    """
    kind = event.get("kind")
    if event.get("ctx") != "agent":
        return False
    if kind == "victory":
        return True
    if kind == "autoplay":
        return event.get("started") is not True
    if kind == "autoplay_end":
        return not event.get("after_victory")
    return False


def firaxis_self_play_summary(reading: dict, *, load_start, load_end,
                              run_seconds: float | None) -> dict:
    """The self-play block of a run's summary.

    `play_seconds` runs from the first `turn` row (the hand-over, on turn 1)
    to the row that ended the game. It is read off the mod's own clock, whole
    seconds written as each row was, because the harness can still be busy
    with the setup's screenshots when the first turns go by and receives those
    rows late. `play_seconds_by_receipt` is the same span by the moments the
    two rows reached this process, to the millisecond, for comparison; it is
    the one given when a row carries no clock of the mod's.
    `seconds_to_last_turn` is the first turn row to the last one, which is
    what a run that ended with no outcome row still has. `run_seconds` is the
    whole run by the run clock (`RUN_CLOCK`): `play` entered to this summary.
    `load_start` and `load_end` are the machine's load averages as the run
    began and ended.
    """
    outcome = reading.get("outcome") or {}
    began = _event_seconds(reading.get("first_turn_utc"))
    ended = _event_seconds(outcome.get("utc"))
    by_receipt = (round(ended - began, 1)
                  if began is not None and ended is not None else None)
    def clocked(start, finish) -> float | None:
        if all(isinstance(value, (int, float)) and not isinstance(value, bool)
               for value in (start, finish)) and finish >= start:
            return round(float(finish - start), 1)
        return None

    wrote = reading.get("first_turn_t")
    play = clocked(wrote, outcome.get("t"))
    if play is None:
        play = by_receipt
    # How far the turn rows reach, for a run that ended without an outcome
    # row: a game that was stopped, or one whose victory never arrived.
    reached = clocked(wrote, reading.get("last_turn_t"))
    if reached is None:
        last = _event_seconds(reading.get("last_turn_utc"))
        reached = round(last - began, 1) if began is not None and last is not None else None
    final_turn = outcome.get("turn")
    if not isinstance(final_turn, int) or isinstance(final_turn, bool) or final_turn < 1:
        final_turn = reading.get("last_turn")
    per_turn = (round(play / final_turn, 2)
                if play is not None and isinstance(final_turn, int) and final_turn > 0
                else None)
    majors = reading.get("majors") or []
    winner = None
    if outcome.get("kind") == "victory":
        winner = [{key: major.get(key) for key in ("player", "civ", "leader", "score")}
                  for major in majors
                  if isinstance(major, dict) and major.get("team") == outcome.get("team")]
    autoplay = reading.get("autoplay") or {}
    return {
        # Whether the autoplay manager took the seat, by the mod's own call
        # returning and by the engine's `AutoPlayStart`.
        "autoplay_started": autoplay.get("started") is True,
        "autoplay_engine_confirmed": bool(reading.get("engine_confirmed")),
        "autoplay": autoplay or None,
        "autoplay_end": reading.get("autoplay_end"),
        # How the game ended: `victory`, `autoplay_end`, or None for a run
        # that was stopped (the summary's own `reason` says how).
        "outcome": outcome.get("kind"),
        "victory_type": outcome.get("victory_type"),
        "winner_team": outcome.get("team") if outcome.get("kind") == "victory" else None,
        "winner": winner,
        "first_turn": reading.get("first_turn"),
        "first_turn_utc": reading.get("first_turn_utc"),
        "outcome_utc": outcome.get("utc"),
        "final_turn": final_turn,
        "last_turn": reading.get("last_turn"),
        "last_turn_utc": reading.get("last_turn_utc"),
        "seconds_to_last_turn": reached,
        "play_seconds": play,
        "play_seconds_by_receipt": by_receipt,
        "seconds_per_turn": per_turn,
        "run_seconds": run_seconds,
        "load_start": load_start,
        "load_end": load_end,
        "majors": majors or None,
    }

#: How long a finished run keeps its screenshots. Its `events.jsonl`, `why.log`
#: and `brain.log` are kept forever — they are what every census reads.
#:
#: ⚠⚠ THERE WAS NO RETENTION AT ALL, and on 2026-08-28 `~/civvis-civ6-runs`
#: held 179 GB across 852 runs. 97 % of a run is PNG: the setup polls
#: photograph the whole Retina desktop at ~10 MB a frame, and one run that
#: struggled through its leader intro left 360 of them — 2 GB for a single
#: game. Nothing read those images after the day they were taken, and nothing
#: deleted them either, so an "indefinite games" instruction was also an
#: instruction to fill the disk. Set `CIVVIS_RUN_SHOT_DAYS=0` to keep every
#: screenshot forever.
RUN_SHOT_RETENTION_DAYS = 7


def prune_old_run_screenshots(root: Path = RUN_ROOT, *, days: int | None = None,
                              now: float | None = None) -> tuple[int, int]:
    """Drop screenshots from runs older than `days`; return (runs, bytes).

    Deliberately narrow. It removes `*.png` and nothing else, only from
    directories whose own mtime is past the window, and it never touches the
    run being written — that one is younger than any window. A failure to
    delete one file is not a reason to fail a game, so every error is skipped.
    """
    if days is None:
        try:
            days = int(os.environ.get("CIVVIS_RUN_SHOT_DAYS",
                                      RUN_SHOT_RETENTION_DAYS))
        except ValueError:
            days = RUN_SHOT_RETENTION_DAYS
    if days <= 0 or not root.is_dir():
        return (0, 0)
    cutoff = (time.time() if now is None else now) - days * 86400
    runs = freed = 0
    try:
        entries = sorted(root.iterdir())
    except OSError:
        return (0, 0)
    for entry in entries:
        try:
            if not entry.is_dir() or entry.stat().st_mtime >= cutoff:
                continue
            pruned = 0
            for shot in entry.glob("*.png"):
                try:
                    size = shot.stat().st_size
                    shot.unlink()
                except OSError:
                    continue
                pruned += 1
                freed += size
            if pruned:
                runs += 1
        except OSError:
            continue
    return (runs, freed)
REPO_ROOT = Path(__file__).resolve().parent.parent
GAME_PROCESS = popup_clear.GAME_PROCESS
#: Which screens may spend a native capture on the desktop rescue right now.
#: One per process: the schedule it keeps is about this host's capture service,
#: which every screen shares. See `civ6_control/capture_budget.py` for the
#: measurement that made it necessary.
DESKTOP_RESCUE_BUDGET = capture_budget.CaptureBudget()


class DesktopRescueQueue:
    """Run desktop rescues on one worker so the event relay never waits on them.

    ★★★ THE RESCUE RAN INSIDE `record`, AND `record` IS THE RELAY. A desktop
    rescue focuses the game, captures the screen and reads it, and on this
    host a capture can take 12 s to fail (systemstatusd). Every `autoclose_
    desktop` therefore stopped events reaching `events.jsonl` -- and so boards
    reaching the decider -- for as long as the rescue took: median 1.5 s,
    p90 11.8 s, 143 s over game G65 (civvis-20261004T160213Z, 39 asks), while
    the rescue itself mostly reported "popup capture unavailable" or "no safe
    visible dialogue (map)" because the Lua ladder had already closed the
    screen. Turns with a rescue ran 2.2-3.7 s (median) over their neighbours.

    One worker keeps rescues serial, as they always were, and keeps the
    capture budget single-threaded. A screen with a rescue already queued or
    running is not queued again: the AutoClose shim re-asks every few
    attempts while its screen is still up. `drain` lets a caller that is
    about to drive the desktop itself (stall recovery, quitting the game)
    wait for the worker first.
    """

    def __init__(self) -> None:
        self._pool = ThreadPoolExecutor(max_workers=1,
                                        thread_name_prefix="desktop-rescue")
        self._lock = threading.Lock()
        self._pending: set = set()

    def submit(self, screen, rescue) -> bool:
        """Queue ``rescue()`` for ``screen``; False when one is already pending."""
        with self._lock:
            if screen in self._pending:
                return False
            self._pending.add(screen)

        def run() -> None:
            try:
                rescue()
            except Exception as error:  # noqa: BLE001 - a rescue must not kill the worker
                print(f"[desktop-rescue] {screen}: {error}", file=sys.stderr, flush=True)
            finally:
                with self._lock:
                    self._pending.discard(screen)

        self._pool.submit(run)
        return True

    def drain(self, timeout_s: float) -> bool:
        """Wait until every queued rescue has run; False if ``timeout_s`` ran out."""
        try:
            self._pool.submit(lambda: None).result(timeout=timeout_s)
        except Exception:  # noqa: BLE001 - TimeoutError, or a pool already shut down
            return False
        return True

    def close(self, timeout_s: float) -> None:
        """Let a running rescue finish (bounded) and accept no more."""
        self.drain(timeout_s)
        self._pool.shutdown(wait=False)
# ★★★★★ THE LADDER'S OBJECTIVE, AND THE ONE PLACE IT IS STATED. Three
# launchers forward `--victory` down one chain and each of them used to declare
# its own default; `civ6_civvis_climb.py` and `civ6_brain.py` now import this
# name for the same reason they already import `VICTORY_LANES` — a second copy
# of a fact is a second place for it to go stale, and these had already drifted
# from the two `tools/ops/` supervisors, which passed `civvis` and nothing at
# all. Two production loops were running two different experiments into one
# ledger.
#
# ⚠ SCIENCE WAS THE DEFAULT AND IS THE ONE LANE THAT NEVER LANDS. The bar for
# moving it was set where the old value was written — "Science stays the default
# until a lane is measured to beat it" — and 2026-08-17 measured it, twice, at
# the profile the ladder actually plays (6 players, 250 turns, Online):
#
#   * completion (`victory_eval`, 96 games, two disjoint streams, docs/EVAL.md):
#     diplomatic 14/16, culture 12/16, religious 8/16, domination 2/16,
#     science **0/16**;
#   * strength (`ai_eval <lane> advanced_target_science --deployment-comparison`,
#     docs/EVAL.md): all four named lanes beat the science-targeted incumbent,
#     diplomatic by +669 CONFIRMED (97.9%, 23-0-1).
#
# Diplomacy is the choice among the lanes that land, and it is chosen on the
# HOST's own census rather than on that +669: `docs/CIV6_LADDER.md` ranks 199
# real terminal events 6-diplomatic (41) > 3-culture (24) > 4-religious (5).
# The +669 measures science's floor, not Diplomacy's ceiling — diplomatic vs
# religious, the fair fight between two lanes that both finish, is 47.9%,
# p=1.0000, INCONCLUSIVE. So this moves the aim off a lane that cannot finish;
# it does not claim the new one is strong.
#
# ⚠ Rows either side of this change are NOT comparable, and `code_rev` is what
# separates them. Set `CIVVIS_VICTORY` to run any other lane, including the
# untargeted `civvis` the batch loop used to hard-code.
#
# 2026-08-30: SCIENCE AGAIN, on the operator's standing instruction — improve
# the science-victory strategies until a live King game is won by science —
# which sits above the measured-default rule the same way the leader pin below
# does. The 08-17 numbers stay above because they were true of that binary;
# rerun 2026-08-31 on main `1473eba2` at the same profile and seeds, after
# #2435 `science-victory-drive` rewrote the launch machinery they measured:
# targeted profile still 0/16, deployment profile **1/16** (seed 21000005,
# t233, 77/77 techs, 336 science/turn, distance 50/50) — the first science
# completion ever recorded inside the ladder's clock. The failures split into
# "tree unfinished" (47-65/77 techs) and "launched too late" (projects done,
# 0-33 light-years at t250), which is the improvement queue, not a reason to
# keep aiming at a lane the operator has not asked for.
DEFAULT_CIVVIS_VICTORY = "science"
# Keep a deterministic default, while honoring the operator's selected leader.
ROMAN_LEADER = "LEADER_TRAJAN"
# `--leader random` keeps Civ VI's own "Random Leader" row, the picker's value
# on every new game: no row is chosen, no leader is asserted against the seat,
# and the seat event reports whichever leader the game rolled. Operator
# 2026-10-31: "starting with the next game, lets go with a random leader".
RANDOM_LEADER = "random"
# The turn the opening is scored at. Sixty is where the measured split is
# sharpest and is still early enough that a treatment has somewhere to act.
OPENING_TEMPO_TURN = 60


def resolve_live_leader(requested: str | None) -> str:
    """Keep an explicit leader; omitted selections use the deterministic default."""
    return requested or ROMAN_LEADER

# ★★★ FULL-GAME VERIFICATION POLICY. A score gap is evidence to preserve, not
# a loss certificate. Every verification game is played through its in-game
# outcome so late recoveries, rival victory paths, and the causes of losses
# remain available to the next iteration of the agent.
#
# `below_leader_score_reading` remains below as a precise, retrospective
# predicate for auditing older runs and asking what the former score rule would
# have discarded. It must never end a live game. The legacy command-line flag
# is still accepted so stale launchers keep working, but
# `leader_score_stop_allowed` is the live policy boundary and deliberately
# refuses it in every lane.
#
# "The leader" is the best-scoring rival the seat has met — `rival_best` in
# the mod's turn record (`rivalBest` in CivvisControlAgent.lua walks the alive
# majors the seat's diplomacy has met). A rival still unmet at turn 51 is
# invisible to the retrospective reading, which errs toward playing on.
LEADER_SCORE_MIN_TURN = 51
DEFAULT_LEADER_SCORE_RATIO = 0.0


def leader_score_stop_allowed(*, civvis_decides: bool,
                              victory_target: str | None) -> bool:
    """Automatic score retirement is disabled for every live verification run.

    Keep this narrow policy seam, rather than relying only on a zero default:
    old hosts can still forward a former positive ratio, and that must not cut
    a game short.  An operator's explicit native ``retire`` remains separate.
    """
    del civvis_decides, victory_target
    return False


def _nonnegative_metric(value: object) -> float | int | None:
    """A finite, readable game metric, or None for a bridge sentinel."""
    if (isinstance(value, (int, float)) and not isinstance(value, bool)
            and math.isfinite(value) and value >= 0):
        return value
    return None


def _retire_was_answered(run_tag: str) -> bool:
    """Did the control mod actually issue Civilization VI's Retire?

    Read straight from `Automation.log` rather than `events.jsonl`: the abandon
    tears the game down immediately afterwards, so the watcher is gone before
    the mod's answer would ever be copied across.  Best effort — a log we
    cannot read means "unknown", reported as not acknowledged, and never blocks
    the stop.
    """
    try:
        log = env.logs_dir() / "Automation.log"
        needle = f'"kind":"retired","run":"{run_tag}"'
        with log.open("r", encoding="utf-8", errors="ignore") as handle:
            # Only the tail can matter: this run's retire is the last thing in
            # it, and the file grows to tens of megabytes across a session.
            handle.seek(0, 2)
            handle.seek(max(0, handle.tell() - 262_144))
            return needle in handle.read()
    except (OSError, ValueError):
        return False


def _record_attached_operator_retirement(run_dir: Path, tag: str,
                                         event: dict) -> bool:
    """Durably acknowledge a native retirement observed by attach mode.

    The full player carries the pending request in its event state, but the
    capture-free attach loop intentionally has no visual event dispatcher.
    Its relay still receives the exact ``retired`` acknowledgement from the
    control mod.  Bind that acknowledgement back to the one matching pending
    request before the loop exits, so an operator-requested restart is not
    left looking unfinished.

    ``True`` means the native event belongs to a pending operator request even
    if reporting the sidecar itself fails.  The event is still the authoritative
    in-game outcome in that case.
    """
    if event.get("kind") != "retired" or event.get("run") != tag:
        return False
    request = operator_retire.read_pending_request(run_dir, tag)
    if request is None:
        return False
    detail = "the control mod acknowledged Civilization VI ACTION_RETIRE"
    try:
        operator_retire.record_retired(run_dir, request, detail)
    except OSError as error:
        print(f"[attach] could not record native retirement acknowledgement: {error}",
              file=sys.stderr, flush=True)
    return True


def partial_summary(tag: str, config: dict, state: dict) -> dict:
    """The record a run leaves when it is stopped before it can finish one.

    Same core fields as the full summary so a later `civ6_ladder.py sync`
    produces a sensible row, plus `partial` so a consumer can tell a run that
    was STOPPED from one that finished. `reason` is `killed` rather than
    `wedged`: this process cannot tell the wedge watchdog's INT from the
    supervisor's teardown TERM, and the watchdog's own log says which.
    """
    seat = state.get("seat")
    native_t9_seat = (tag.startswith("civvis-t9-") and isinstance(seat, dict)
                      and (seat.get("kind"), seat.get("ctx"), seat.get("run")) == ("seat", "agent", tag))
    return {
        "tag": tag,
        "finished_utc": utc_stamp(),
        "difficulty": config["Difficulty"],
        "map_size": config["MapSize"],
        "speed": config["GameSpeed"],
        "max_turns": config["MaxTurns"],
        "reason": "killed",
        "partial": True,
        # How long the run had been going when it was stopped; see `RUN_CLOCK`.
        "started_utc": RUN_CLOCK["started_utc"],
        "timing": run_timing(),
        "last_turn": state.get("turn"),
        "last_score": state.get("score"),
        "cities_at_60": state.get("cities_at_60"),
        "districts": state.get("districts"),
        "buildings": state.get("buildings"),
        "developed_cities": state.get("developed_cities"),
        "outcome": state.get("outcome"),
        "abandoned": state.get("abandoned"),
        **({"seat": seat} if native_t9_seat else {}),
    }


def is_terminal_result(event: dict) -> bool:
    """A rival elimination is a game event, not this seat's result."""
    return (event.get("kind") == "victory"
            or (event.get("kind") == "defeat" and bool(event.get("ours"))))


def record_development(state: dict, event: dict) -> None:
    """Total districts and buildings over our cities, from a `state` frame.

    The frame lists only this seat's cities (`original_owner` is us on every
    one), each with a `districts` list and a `buildings` list. Both counts are
    RAW totals and both include what `gene_screen`'s columns include — the
    city centre is a district on each side — so the two are comparable without
    translating a single Firaxis type name. `developed_cities` is the divisor
    the frame itself saw, so a run that lost a city is not divided by the
    count it ended with.

    ⚠ Specialty districts are deliberately not counted here. Telling which
    Firaxis type is a specialty needs a name map (`DISTRICT_THEATER` is
    `theater_square`), and a wrong map would produce a confident wrong number.
    The raw pair answers the question being asked.

    Overwrites on every frame, so the value is the last one the run saw.
    """
    cities = event.get("cities")
    if not isinstance(cities, list) or not cities:
        return
    districts = 0
    buildings = 0
    for city in cities:
        if not isinstance(city, dict):
            return
        districts += len(city.get("districts") or [])
        buildings += len(city.get("buildings") or [])
    state["districts"] = districts
    state["buildings"] = buildings
    state["developed_cities"] = len(cities)


def below_leader_score_reading(
    _state: dict, event: dict, score_ratio_ceiling: float
) -> dict | None:
    """Return a retrospective post-turn-50 under-the-leader reading.

    This function powers historical/counterfactual analysis only.  The live
    harness gates it through :func:`leader_score_stop_allowed`, which is false
    for every verification lane.  A positive ceiling can therefore identify
    where the former rule *would* have fired without changing a live game.
    """
    if (not isinstance(score_ratio_ceiling, (int, float))
            or isinstance(score_ratio_ceiling, bool)
            or not 0 < score_ratio_ceiling <= 1):
        return None
    if event.get("kind") != "turn" or event.get("ctx") != "agent":
        return None
    turn = event.get("turn")
    if (not isinstance(turn, int) or isinstance(turn, bool)
            or turn < LEADER_SCORE_MIN_TURN):
        return None
    score = _nonnegative_metric(event.get("score"))
    rival_best = _nonnegative_metric(event.get("rival_best"))
    if score is None or rival_best is None or rival_best <= 0:
        return None
    score_ratio = score / rival_best
    if score_ratio >= score_ratio_ceiling:
        return None
    return {
        "rule": "below_leader_score",
        "turn": turn,
        "score": score,
        "rival_best": rival_best,
        "score_ratio": round(score_ratio, 4),
        "score_ratio_ceiling": score_ratio_ceiling,
        "min_turn": LEADER_SCORE_MIN_TURN,
    }

# ★ OPERATOR 2026-10-08: "if not top 2 by prod by turn 150 can restart game".
#
# Unlike the retired score rule above, this one may end a live game, and only
# when the host's policy file asks for it: CIVVIS_RESTART_BELOW_PRODUCTION_RANK
# in ~/.civvis-verification-policy (0 or absent = off), read once at game
# start so the long-lived supervisor's environment does not matter. The input
# is the mod's `major_production` map on the agent's `turn` record -- every
# alive major's summed city Production a turn, met or not, keyed by player id
# -- and `local_player`. The reading is taken ONCE, at the first readable turn
# record at or after turn 150: rank = 1 + the majors producing strictly more
# than we do (a tie does not push us down), and a rank past the limit retires
# the game so the supervisor starts the next one. A record without the map is
# not evidence: it is noted once and the next turn is read instead.
PRODUCTION_RANK_TURN = 150
PRODUCTION_RANK_POLICY_KEY = "CIVVIS_RESTART_BELOW_PRODUCTION_RANK"


def verification_policy_path() -> Path:
    """The host's verification policy, as the supervisor and launcher read it."""
    override = os.environ.get("CIVVIS_VERIFICATION_POLICY")
    return Path(override) if override else Path.home() / ".civvis-verification-policy"


def read_policy_value(key: str, path: Path | None = None) -> str | None:
    """`key`'s value in the plain KEY=VALUE policy file, or None.

    Parsed as data, exactly like `read_difficulty_policy` in
    tools/ops/civvis-game-supervisor.sh: everything after `#` is a comment,
    whitespace is dropped, the last assignment wins, and the file is never
    sourced. A missing or unreadable file reads as unset.
    """
    path = verification_policy_path() if path is None else path
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None
    value = None
    for raw in text.splitlines():
        line = "".join(raw.split("#", 1)[0].split())
        if "=" not in line:
            continue
        name, _, found = line.partition("=")
        if name == key:
            value = found
    return value


def production_rank_policy(path: Path | None = None) -> int:
    """The policy's production-rank limit; 0 (off) when unset or invalid."""
    value = read_policy_value(PRODUCTION_RANK_POLICY_KEY, path)
    if value is None or value == "":
        return 0
    try:
        limit = int(value)
    except ValueError:
        print(f"[policy] ignoring {PRODUCTION_RANK_POLICY_KEY}={value!r}: "
              "not a whole number", flush=True)
        return 0
    return limit if limit > 0 else 0


def production_rank_reading(event: dict, max_rank: int) -> dict | None:
    """The turn-150 production standing, or None when this record is no reading.

    Returns a dict with `rule: "production_rank"` for every READABLE turn
    record at or after :data:`PRODUCTION_RANK_TURN` (`fires` says whether the
    rank is past `max_rank`); `{"unreadable": True, ...}` for a qualifying
    record without the data; None for anything else, including a limit of 0.
    """
    if (not isinstance(max_rank, int) or isinstance(max_rank, bool)
            or max_rank <= 0):
        return None
    if event.get("kind") != "turn" or event.get("ctx") != "agent":
        return None
    turn = event.get("turn")
    if (not isinstance(turn, int) or isinstance(turn, bool)
            or turn < PRODUCTION_RANK_TURN):
        return None
    production = event.get("major_production")
    us = event.get("local_player")
    readings: dict[str, float | int] = {}
    if isinstance(production, dict):
        for player, value in production.items():
            metric = _nonnegative_metric(value)
            if metric is not None:
                readings[str(player)] = metric
    ours = None
    if isinstance(us, int) and not isinstance(us, bool):
        ours = readings.get(str(us))
    if ours is None:
        return {"rule": "production_rank", "turn": turn, "unreadable": True}
    others = {player: value for player, value in readings.items()
              if player != str(us)}
    rank = 1 + sum(1 for value in others.values() if value > ours)
    return {
        "rule": "production_rank",
        "turn": turn,
        "rank": rank,
        "max_rank": max_rank,
        "ours": ours,
        "others": dict(sorted(others.items())),
        "majors": len(others) + 1,
        "fires": rank > max_rank,
    }

# ★ OPERATOR 2026-10-26: "lets auto restart if our prod is < 1/3 of the
# leader".
#
# A second Production rule beside the rank one above, on the same turn-record
# `major_production` map and the same retire path, turned on by
# CIVVIS_RESTART_BELOW_LEADER_PRODUCTION in ~/.civvis-verification-policy (a
# share of the leader such as `1/3` or `0.3333`; 0, absent, or anything not
# strictly between 0 and 1 = off). The leader is the alive major, met or not,
# producing the most besides us. Unlike the rank rule it is read EVERY turn
# from :data:`PRODUCTION_SHARE_TURN`, and it fires only after
# :data:`PRODUCTION_SHARE_TURNS` consecutive turns below the line, so a single
# record taken while a city changes hands does not end a game. Replayed over
# the 120 retained live games of 2026-10-22..26: from turn 50 with three turns
# running it retires 53 of 60 Immortal games (median turn 52) and 38 of 60
# Emperor games, and none of the best ones -- the Emperor domination win
# civvis-20261025T145013Z and the Immortal near misses 213230Z (7 capitals),
# 231506Z (10 cities taken) and 20261026T014409Z (3 of 4 capitals) never stood
# three turns under a third of the leader from turn 50 on. Before turn 50 the
# line is noise: at turn 30 it would have retired 95% of Immortal games,
# 231506Z among them (one turn under, at 41).
#
# Operator 2026-10-26, later: "lets change the autorestart to 4x prod of the
# leader, not 3x" and "applied only after turn 80 too" -- the first turn is
# CIVVIS_RESTART_BELOW_LEADER_PRODUCTION_FROM_TURN in the same policy file
# (unset or invalid = :data:`PRODUCTION_SHARE_TURN`).
PRODUCTION_SHARE_TURN = 50
PRODUCTION_SHARE_TURNS = 3
PRODUCTION_SHARE_POLICY_KEY = "CIVVIS_RESTART_BELOW_LEADER_PRODUCTION"
PRODUCTION_SHARE_FROM_POLICY_KEY = "CIVVIS_RESTART_BELOW_LEADER_PRODUCTION_FROM_TURN"

# ★ Operator 2026-11-03: "we can scale the retire rule based on game speed." The
# rule's turns, the policy's _FROM_TURN included, were all set while the lane
# played Online. Standard charges twice as much for everything, so the same
# point of a game comes at twice the turn: Online's turn 120 is Standard's 240.
# `online_turns` moves an Online count to the game's speed by Civilization VI's
# cost ratio (`GameSpeed::cost_percent` in src/setup.rs). Online is unchanged,
# and so is a speed this table does not know.
SPEED_COST_PERCENT = {
    "GAMESPEED_ONLINE": 50,
    "GAMESPEED_QUICK": 67,
    "GAMESPEED_STANDARD": 100,
    "GAMESPEED_EPIC": 150,
    "GAMESPEED_MARATHON": 300,
}


def online_turns(turns: int, speed: str | None) -> int:
    """`turns` counted at Online speed, moved to the same point of a game at `speed`."""
    percent = SPEED_COST_PERCENT.get(speed or "", SPEED_COST_PERCENT["GAMESPEED_ONLINE"])
    return max(1, round(turns * percent / SPEED_COST_PERCENT["GAMESPEED_ONLINE"]))


def parse_production_share(value: str | None) -> float:
    """A share of the leader's Production from `1/3`, `0.3333` or `.25`; 0 = off."""
    if value is None or value == "":
        return 0.0
    try:
        if "/" in value:
            top, _, bottom = value.partition("/")
            share = float(top) / float(bottom)
        else:
            share = float(value)
    except (ValueError, ZeroDivisionError):
        print(f"[policy] ignoring {PRODUCTION_SHARE_POLICY_KEY}={value!r}: "
              "not a share such as 1/3 or 0.3333", flush=True)
        return 0.0
    if not 0.0 < share < 1.0:
        if share != 0.0:
            print(f"[policy] ignoring {PRODUCTION_SHARE_POLICY_KEY}={value!r}: "
                  "a share must lie strictly between 0 and 1", flush=True)
        return 0.0
    return share


def production_share_policy(path: Path | None = None) -> float:
    """The policy's leader-Production share; 0 (off) when unset or invalid."""
    return parse_production_share(read_policy_value(PRODUCTION_SHARE_POLICY_KEY, path))


def parse_production_share_from_turn(value: str | None) -> int:
    """The first turn the share rule reads, from `80`; default :data:`PRODUCTION_SHARE_TURN`."""
    if value is None or value == "":
        return PRODUCTION_SHARE_TURN
    try:
        turn = int(value)
    except ValueError:
        turn = 0
    if turn < 1:
        print(f"[policy] ignoring {PRODUCTION_SHARE_FROM_POLICY_KEY}={value!r}: "
              f"not a turn number; the rule reads from turn {PRODUCTION_SHARE_TURN}",
              flush=True)
        return PRODUCTION_SHARE_TURN
    return turn


def production_share_from_turn_policy(path: Path | None = None) -> int:
    """The policy's first turn for the share rule; :data:`PRODUCTION_SHARE_TURN` when unset."""
    return parse_production_share_from_turn(
        read_policy_value(PRODUCTION_SHARE_FROM_POLICY_KEY, path))


def production_share_reading(event: dict, share: float,
                             from_turn: int = PRODUCTION_SHARE_TURN) -> dict | None:
    """Our Production as a share of the leader's, or None when this is no reading.

    Returns a dict with `rule: "production_share"` for every READABLE agent
    turn record at or after `from_turn` (`below` says whether
    our share is under `share`); `{"unreadable": True, ...}` for a qualifying
    record without our standing or any rival's; None for anything else,
    including a share of 0. The run of turns below is the caller's: see the
    live loop in `_play`.
    """
    if (not isinstance(share, (int, float)) or isinstance(share, bool)
            or not 0.0 < share < 1.0):
        return None
    if event.get("kind") != "turn" or event.get("ctx") != "agent":
        return None
    turn = event.get("turn")
    if (not isinstance(turn, int) or isinstance(turn, bool)
            or turn < from_turn):
        return None
    production = event.get("major_production")
    us = event.get("local_player")
    readings: dict[str, float | int] = {}
    if isinstance(production, dict):
        for player, value in production.items():
            metric = _nonnegative_metric(value)
            if metric is not None:
                readings[str(player)] = metric
    ours = None
    if isinstance(us, int) and not isinstance(us, bool):
        ours = readings.get(str(us))
    others = {player: value for player, value in readings.items()
              if player != str(us)}
    if ours is None or not others:
        return {"rule": "production_share", "turn": turn, "unreadable": True}
    leader = max(sorted(others), key=lambda player: others[player])
    best = others[leader]
    ratio = ours / best if best > 0 else 1.0
    return {
        "rule": "production_share",
        "turn": turn,
        "ours": ours,
        "leader": leader,
        "leader_production": best,
        "share": round(ratio, 4),
        "line": round(share, 4),
        "below": ratio < share,
    }


def production_share_run(state: dict, reading: dict) -> int:
    """Count `reading` into the run of consecutive game turns below the line.

    One count per game turn however many records the turn carries; a turn at
    or above the line ends the run. Returns the run's length after `reading`.
    """
    if reading["turn"] == state.get("production_share_turn"):
        return state.get("production_share_run", 0)
    state["production_share_turn"] = reading["turn"]
    run = state.get("production_share_run", 0) + 1 if reading["below"] else 0
    state["production_share_run"] = run
    return run


# ★ OPERATOR 2026-11-04: "if we lose our capital or one of our first 3 cities
# we should just restart the game".
#
# A third retire rule beside the two Production rules above, on the same
# retire path, turned on by CIVVIS_RESTART_ON_EARLY_CITY_LOST in
# ~/.civvis-verification-policy: the number of our first-founded cities it
# guards (3 = the capital and the next two we found; 0, absent, or not a
# whole number = off). It reads the `cities` list of every agent `state`
# record. A city joins the guard when it first appears in that list founded by
# us (`original_owner` is the owner of our original capital), in founding
# order (city id), until the guard holds the count. A guarded city that is
# missing from a later record -- captured, flipped by Loyalty, or razed -- is
# a loss, and the game is retired once the loss has held across two game
# turns, so one record taken while the export is partial does not end a game.
# No turn floor and no race-lead spare: the operator asked to "just restart".
EARLY_CITY_POLICY_KEY = "CIVVIS_RESTART_ON_EARLY_CITY_LOST"


def parse_early_city_count(value: str | None) -> int:
    """How many of our first-founded cities the rule guards, from `3`; 0 = off."""
    if value is None or value == "":
        return 0
    try:
        count = int(value)
    except ValueError:
        count = -1
    if count < 0:
        print(f"[policy] ignoring {EARLY_CITY_POLICY_KEY}={value!r}: "
              "not a count of cities such as 3", flush=True)
        return 0
    return count


def early_city_count_policy(path: Path | None = None) -> int:
    """The policy's early-city guard size; 0 (off) when unset or invalid."""
    return parse_early_city_count(read_policy_value(EARLY_CITY_POLICY_KEY, path))


def _city_id(city: object) -> int | None:
    if not isinstance(city, dict):
        return None
    ident = city.get("id")
    if isinstance(ident, bool) or not isinstance(ident, int):
        return None
    return ident


def _capital_founder(cities) -> int | None:
    """Our player id: the founder of the city that is our capital and an original one.

    An agent `state` record lists only our cities and names no player, so this
    is how the record says who we are. None until such a city is in the list.
    """
    for city in cities:
        if (isinstance(city, dict) and city.get("original_capital")
                and city.get("capital")):
            owner = city.get("original_owner")
            if isinstance(owner, bool) or not isinstance(owner, int):
                return None
            return owner
    return None


def early_city_reading(state: dict, event: dict, count: int) -> dict | None:
    """Fold one record into the early-city guard; a verdict once a loss holds.

    `state` carries the guard between records (`early_cities`, the founder in
    `early_city_owner`, a pending loss in `early_city_loss`). Returns None for
    anything that is not a readable agent `state` record or calls nothing,
    else `{"rule": "early_city_lost", "fires": True, ...}`.
    """
    if (not isinstance(count, int) or isinstance(count, bool) or count <= 0
            or event.get("kind") != "state" or event.get("ctx") != "agent"):
        return None
    turn = event.get("turn")
    cities = event.get("cities")
    if (not isinstance(turn, int) or isinstance(turn, bool)
            or not isinstance(cities, list) or not cities):
        return None
    held = {ident: city for city in cities
            if (ident := _city_id(city)) is not None}
    if not held:
        return None
    owner = state.get("early_city_owner")
    if owner is None:
        owner = _capital_founder(held.values())
        if owner is None:
            return None
        state["early_city_owner"] = owner
    guard = state.setdefault("early_cities", [])
    guarded = {entry["id"] for entry in guard}
    if len(guard) < count:
        for ident in sorted(held):
            if len(guard) >= count:
                break
            city = held[ident]
            if ident in guarded or city.get("original_owner") != owner:
                continue
            guard.append({"id": ident, "name": city.get("name"), "turn": turn,
                          "capital": bool(city.get("original_capital"))})
            guarded.add(ident)
    lost = [entry for entry in guard if entry["id"] not in held]
    if not lost:
        state.pop("early_city_loss", None)
        return None
    pending = state.get("early_city_loss")
    if not pending:
        state["early_city_loss"] = {"turn": turn,
                                    "ids": [entry["id"] for entry in lost]}
        return None
    if turn <= pending["turn"]:
        return None
    return {
        "rule": "early_city_lost",
        "turn": turn,
        "lost_turn": pending["turn"],
        "lost": [dict(entry) for entry in lost],
        "guarded": count,
        "held": len(held),
        "fires": True,
    }


# ★ A GAME THAT HAS LOST HALF ITS CITIES IS PLAYED OUT SLOWLY AND LOST. Lane
# rule of 2026-11-15, under the operator's goal of that day (more games is
# more tests): live civvis-20261115T075925Z lost five of six cities to a
# joint war on turns 112-123 and was still being played, one city left, at
# turn 129 of 250.
#
# The rule: once our city count has fallen by at least N from the most we
# have held this run AND stands at or below half of that peak, on records of
# `CITY_COLLAPSE_TURNS` game turns running, the game is retired. N is
# CIVVIS_RESTART_ON_CITY_COLLAPSE in ~/.civvis-verification-policy (3 = three
# cities lost; 0, absent, or not a whole number = off, the default). It reads
# the `cities` list of every agent `state` record, as the early-city rule
# does; every city we hold counts, captured ones included, and a record with
# an empty or unreadable list says nothing either way.
#
# Checked before it was built (per-turn city counts from the ledger branch):
# - 45 of the ladder's 62 wins have a city series (the other 17 predate the
#   branch). At N=3 the rule ends none of them: no winner ever stood below
#   75% of its peak, 13 ever lost a city, one lost two, none lost three.
#   Dropping N to 2, the share to two thirds or the run to two turns still
#   ends none.
# - 464 run segments of 2026-11-10..13 and 11-15 (one win among them): 80
#   lost three or more cities from their peak, the rule fires on 52 (11%),
#   at turn 129 in the median, and saves 1,022 turns (median 16, up to 96 a
#   game) and 85 minutes, 2.1% of those games' time in turns. After it fired
#   no game came back to within one city of its peak; four of the 52 ended
#   with more cities than they had when it fired.
CITY_COLLAPSE_POLICY_KEY = "CIVVIS_RESTART_ON_CITY_COLLAPSE"
CITY_COLLAPSE_SHARE = 0.5
CITY_COLLAPSE_TURNS = 3


def parse_city_collapse(value: str | None) -> int:
    """How many cities below its peak a game must be, from `3`; 0 = off."""
    if value is None or value == "":
        return 0
    try:
        lost = int(value)
    except ValueError:
        lost = -1
    if lost < 0:
        print(f"[policy] ignoring {CITY_COLLAPSE_POLICY_KEY}={value!r}: "
              "not a count of cities such as 3", flush=True)
        return 0
    return lost


def city_collapse_policy(path: Path | None = None) -> int:
    """The policy's city-collapse size; 0 (off) when unset or invalid."""
    return parse_city_collapse(read_policy_value(CITY_COLLAPSE_POLICY_KEY, path))


def city_collapse_reading(state: dict, event: dict, lost: int) -> dict | None:
    """Fold one record into the city-collapse watch; a verdict once it holds.

    `state` carries the most cities held (`city_peak`) and the turn the
    collapse was first read (`city_collapse_since`) between records. Returns
    None for anything that is not a readable agent `state` record or calls
    nothing, else `{"rule": "city_collapse", "fires": True, ...}`.
    """
    if (not isinstance(lost, int) or isinstance(lost, bool) or lost <= 0
            or event.get("kind") != "state" or event.get("ctx") != "agent"):
        return None
    turn = event.get("turn")
    cities = event.get("cities")
    if (not isinstance(turn, int) or isinstance(turn, bool)
            or not isinstance(cities, list)):
        return None
    held = len({ident for city in cities if (ident := _city_id(city)) is not None})
    if held == 0:
        return None
    peak = max(state.get("city_peak") or 0, held)
    state["city_peak"] = peak
    if peak - held < lost or held > CITY_COLLAPSE_SHARE * peak:
        state.pop("city_collapse_since", None)
        return None
    since = state.setdefault("city_collapse_since", turn)
    if turn - since + 1 < CITY_COLLAPSE_TURNS:
        return None
    return {
        "rule": "city_collapse",
        "turn": turn,
        "since": since,
        "peak": peak,
        "held": held,
        "lost": peak - held,
        "line": lost,
        "fires": True,
    }


# ★ OPERATOR 2026-11-09: "if we are targeting a religious victory, we should
# also restart if we lose our own religion as a religious victory will not
# happen then."
#
# Our religion is lost when no city anywhere follows it. The host's count covers
# foreign cities too (`cities_following_religion`, GetNumCitiesFollowingReligion),
# and with no following city we cannot buy another Missionary or Apostle of it.
# It only counts as lost after we have seen a follower, so the founding turn
# cannot trip it, and only after three game turns running, so one city flipping
# back and forth cannot. Applies to a seat whose target is the religious victory.
# On with CIVVIS_RESTART_ON_RELIGION_LOST=1 in the verification policy.
#
# ★ 2026-11-18: A RELIGION WITH SPREADERS IN THE FIELD IS NOT LOST YET. Russia
# civvis-20261118T092027Z was retired at turn 62, three turns after a rival's
# Missionaries took its three cities by a tie or one follower each (Tver 3
# against 3), with two Missionaries of its own faith holding four charges one
# and two tiles from Tver. The same game had read zero at turn 58 and had Tver
# back at 59. The rule is about a religion that cannot come back, and the one
# way back from zero is a charge already on the board: Faith is not one, because
# a city sells only its own majority's units. Before the rule existed, two games
# stayed at zero for 41 and 116 turns with 580 to 2,596 Faith banked and never
# had a follower again (civvis-20261109T073552Z, whose last two spreaders were
# gone within 25 turns, and 142418Z, which had none). Of the 18 games the rule
# has retired, the last board of five survives: three had no spreader left and
# two had spreaders (201821Z four units, 092027Z two with four charges).
#
# So the three-turn retire holds off while a Missionary or an Apostle of our
# religion still carries a spread charge, up to
# CIVVIS_RELIGION_LOST_WAIT_TURNS game turns at zero in all. The key's default
# is the same three turns, which is the rule as it was: a host that does not set
# it changes nothing. A game with no charge left still retires at three turns,
# and one whose last charge goes during the wait retires on that reading.
RELIGION_LOST_POLICY_KEY = "CIVVIS_RESTART_ON_RELIGION_LOST"
RELIGION_LOST_TURNS = 3
RELIGION_LOST_WAIT_POLICY_KEY = "CIVVIS_RELIGION_LOST_WAIT_TURNS"
RELIGION_SPREADER_KINDS = ("UNIT_MISSIONARY", "UNIT_APOSTLE")


def religion_lost_policy(path: Path | None = None) -> bool:
    """Whether the policy turns the lost-religion restart on."""
    return read_policy_value(RELIGION_LOST_POLICY_KEY, path) == "1"


def parse_religion_lost_wait(value: str | None) -> int:
    """Game turns at zero the retire may wait for a spreader, from `12`.

    Never under `RELIGION_LOST_TURNS`, which is also what unset or invalid reads.
    """
    if value is None or value == "":
        return RELIGION_LOST_TURNS
    try:
        turns = int(value)
    except ValueError:
        turns = -1
    if turns < RELIGION_LOST_TURNS:
        print(f"[policy] ignoring {RELIGION_LOST_WAIT_POLICY_KEY}={value!r}: not a "
              f"count of turns of {RELIGION_LOST_TURNS} or more such as 12", flush=True)
        return RELIGION_LOST_TURNS
    return turns


def religion_lost_wait_policy(path: Path | None = None) -> int:
    """The policy's wait for a spreader; `RELIGION_LOST_TURNS` when unset or invalid."""
    return parse_religion_lost_wait(read_policy_value(RELIGION_LOST_WAIT_POLICY_KEY, path))


def religion_spread_charges(event: dict, religion: str) -> int:
    """Spread charges our Missionaries and Apostles of `religion` hold in this record.

    A unit bought in a city another faith has taken carries that faith and is
    not counted. A unit whose record names no religion (an export older than
    the field) is counted: the wait errs toward not retiring.
    """
    units = event.get("units")
    if not isinstance(units, list):
        return 0
    charges = 0
    for unit in units:
        if not isinstance(unit, dict) or unit.get("kind") not in RELIGION_SPREADER_KINDS:
            continue
        if unit.get("religion") not in (None, "", religion):
            continue
        held = unit.get("spread_charges")
        if isinstance(held, int) and not isinstance(held, bool) and held > 0:
            charges += held
    return charges


def religion_lost_reading(state: dict, event: dict,
                          wait_turns: int = RELIGION_LOST_TURNS) -> dict | None:
    """Fold one record into the religion watch; a verdict once the loss holds.

    `wait_turns` is how long at zero the retire waits while a spreader of ours
    still holds a charge. The record that starts such a wait returns one
    non-firing note (`fires` False, `waiting` True) so the caller can say so.
    """
    if event.get("kind") != "state" or event.get("ctx") != "agent":
        return None
    turn = event.get("turn")
    religion = event.get("founded_religion")
    followers = event.get("cities_following_religion")
    if (not isinstance(turn, int) or isinstance(turn, bool) or not religion
            or not isinstance(followers, int) or isinstance(followers, bool)):
        return None
    if followers > 0:
        state["religion_followed"] = True
        state.pop("religion_lost_since", None)
        state.pop("religion_lost_waiting", None)
        return None
    if not state.get("religion_followed"):
        return None
    since = state.setdefault("religion_lost_since", turn)
    held = turn - since + 1
    if held < RELIGION_LOST_TURNS:
        return None
    charges = religion_spread_charges(event, religion)
    reading = {
        "rule": "religion_lost",
        "turn": turn,
        "lost_turn": since,
        "religion": religion,
        "spread_charges": charges,
        "fires": True,
    }
    if charges > 0 and held < wait_turns:
        if state.get("religion_lost_waiting"):
            return None
        state["religion_lost_waiting"] = True
        return {**reading, "fires": False, "waiting": True,
                "wait_until": since + wait_turns - 1}
    return reading


# ★ OPERATOR 2026-11-09: "if we are targeting a religious victory and don't
# found a religion, we should restart too". Same switch as the lost religion.
#
# We can no longer found one once the host reports the Prophet class exhausted
# and no Prophet of ours is pending. The class can read exhausted while a
# Prophet we already earned walks to its Holy Site (founded two turns later in
# civvis-20261109T022744Z), which is what `prophet_pending` covers; a record
# without that field says nothing. Held for the same three turns running.
PROPHET_CLASS = "GREAT_PERSON_CLASS_PROPHET"


def religion_never_founded_reading(state: dict, event: dict) -> dict | None:
    """Fold one record into the founding watch; a verdict once founding is closed."""
    if event.get("kind") != "state" or event.get("ctx") != "agent":
        return None
    turn = event.get("turn")
    exhausted = event.get("great_person_exhausted")
    # `founded_religion` is absent until we found one; `founded_religions`, the
    # whole world's list, is what shows the record carries religion data at all.
    if (not isinstance(turn, int) or isinstance(turn, bool)
            or not isinstance(event.get("founded_religions"), list)
            or not isinstance(exhausted, list)):
        return None
    if (event.get("founded_religion") or event.get("prophet_pending") is not False
            or PROPHET_CLASS not in exhausted):
        state.pop("no_religion_since", None)
        return None
    since = state.setdefault("no_religion_since", turn)
    if turn - since + 1 < RELIGION_LOST_TURNS:
        return None
    return {
        "rule": "religion_never_founded",
        "turn": turn,
        "lost_turn": since,
        "fires": True,
    }


# ★ OPERATOR 2026-11-09: "we should restart if we ever have 8 or more less
# cities than someone".
#
# Each agent `state` record carries our `public_stats.city_count` and each met
# rival's, which is that rival's whole empire, seen or not. A civilization we
# have not met is not in `rivals`, so it cannot trigger this. "Ever" is why one
# reading fires: no turn floor, no run of turns, no race-lead spare. A failed
# read is -1 and says nothing. On with CIVVIS_RESTART_CITY_DEFICIT=8 in the
# verification policy; 0 or absent is off.
#
# Replayed on the 74 games retained on 2026-11-09: it fires in 38, at a median
# of turn 138. None of the 74 was a win, so the replay cannot say what the rule
# would have done to a winning game.
CITY_DEFICIT_POLICY_KEY = "CIVVIS_RESTART_CITY_DEFICIT"


def parse_city_deficit(value: str | None) -> int:
    """How many cities behind a rival retires the game, from `8`; 0 = off."""
    if value is None or value == "":
        return 0
    try:
        deficit = int(value)
    except ValueError:
        deficit = -1
    if deficit < 0:
        print(f"[policy] ignoring {CITY_DEFICIT_POLICY_KEY}={value!r}: "
              "not a count of cities such as 8", flush=True)
        return 0
    return deficit


def city_deficit_policy(path: Path | None = None) -> int:
    """The policy's city deficit; 0 (off) when unset or invalid."""
    return parse_city_deficit(read_policy_value(CITY_DEFICIT_POLICY_KEY, path))


def _city_count(record: object) -> float | int | None:
    """The `public_stats.city_count` of a state record or rival; None when unread."""
    stats = record.get("public_stats") if isinstance(record, dict) else None
    return _nonnegative_metric(stats.get("city_count")) if isinstance(stats, dict) else None


def city_deficit_reading(event: dict, deficit: int) -> dict | None:
    """The verdict when this agent `state` record has a met rival `deficit` cities ahead."""
    if deficit <= 0 or event.get("kind") != "state" or event.get("ctx") != "agent":
        return None
    turn = event.get("turn")
    ours = _city_count(event)
    rivals = event.get("rivals")
    if (not isinstance(turn, int) or isinstance(turn, bool) or ours is None
            or not isinstance(rivals, list)):
        return None
    readable = [rival for rival in rivals if _city_count(rival) is not None]
    if not readable:
        return None
    leader = max(readable, key=_city_count)
    most = _city_count(leader)
    if most - ours < deficit:
        return None
    return {
        "rule": "city_deficit",
        "turn": turn,
        "ours": ours,
        "leader": leader.get("civ"),
        "leader_cities": most,
        "deficit": most - ours,
        "fires": True,
    }


# ★ OPERATOR 2026-11-10: "restart when we know we are not going to win; play
# games out until then", on the Domination-only Deity seat.
#
# A Domination win takes every rival major's ORIGINAL capital, and a rival's
# Science victory lands around Online turn 175-195. A game that holds none of
# those capitals by Online turn ~100 has not started the conquest it must finish
# by then, yet it played on to about turn 185. The agent `state` record lists
# only our cities; one with `original_capital` (`IsOriginalCapital`) founded by
# another player (`original_owner`, `GetOriginalOwner`) is a capital we took. We
# are the founder of our own capital (`_capital_founder`, as in
# `early_city_reading`), and a founder seen in `minors` is a city-state, whose
# capital does not count toward Domination (as in `civ6_ladder.conquest_marks`).
# From the policy's turn -- an Online turn, scaled to the game's speed by
# `online_turns` -- three readable game turns running with none held retire the
# game. A record without the city fields is not evidence either way, and holding
# a rival capital again clears the count. Applies to a seat whose target is the
# domination victory. On with CIVVIS_RESTART_DOMINATION_NO_CAPITAL_FROM_TURN=100
# in the verification policy; 0 or absent is off.
#
# ⚠ The turn is the operator's Deity call, not a law of the game. In the ledger
# on 2026-11-10, 8 of the 9 Conquest wins (King and Emperor, Online, won at
# t181-t255) took their first rival capital after turn 100 (t104-t177; the
# other at t87). The 11 Deity Domination-lane games that reached turn 100 held
# none by then and won none.
#
# ★ A game that is level on techs is not retired. Live Deity Gran Colombia
# civvis-20261112T002140Z (four players, Pangaea, Online) was retired at turn
# 152 holding 51 techs against the best rival's 54, 11 cities against 9, 6 and
# 5, and 0.9 times the power of the rival it was fighting: the strongest seat
# of some fifty games that day. CIVVIS_RESTART_DOMINATION_NO_CAPITAL_LEVEL_TECHS
# is the share of the best rival's tech count at which the game plays on (0.85
# spares that game; the usual retired game stood at 0.55); 0 or absent keeps
# the rule unconditional. A record without the tech counts is not level.
DOMINATION_NO_CAPITAL_POLICY_KEY = "CIVVIS_RESTART_DOMINATION_NO_CAPITAL_FROM_TURN"
DOMINATION_NO_CAPITAL_LEVEL_KEY = "CIVVIS_RESTART_DOMINATION_NO_CAPITAL_LEVEL_TECHS"
DOMINATION_NO_CAPITAL_TURNS = 3


def parse_domination_no_capital_from_turn(value: str | None) -> int:
    """The Online turn the no-capital rule reads from, from `100`; 0 = off."""
    if value is None or value == "":
        return 0
    try:
        turn = int(value)
    except ValueError:
        turn = -1
    if turn < 0:
        print(f"[policy] ignoring {DOMINATION_NO_CAPITAL_POLICY_KEY}={value!r}: "
              "not a turn number such as 100", flush=True)
        return 0
    return turn


def parse_domination_no_capital_level(value: str | None) -> float:
    """The tech share that spares a level game, from `0.85`; 0 = no exemption."""
    if value is None or value == "":
        return 0.0
    try:
        share = float(value)
    except ValueError:
        share = -1.0
    if not 0.0 <= share <= 2.0:
        print(f"[policy] ignoring {DOMINATION_NO_CAPITAL_LEVEL_KEY}={value!r}: "
              "not a share such as 0.85", flush=True)
        return 0.0
    return share


def domination_no_capital_level_policy(path: Path | None = None) -> float:
    """The policy's level-game tech share for the no-capital rule; 0 when unset."""
    return parse_domination_no_capital_level(
        read_policy_value(DOMINATION_NO_CAPITAL_LEVEL_KEY, path))


def tech_standing(event: dict) -> tuple[int, int] | None:
    """Our tech count and the best met rival's in one `state` record; None if unreadable.

    `rivals` lists the majors we have met, so with none met, or none whose
    `techs` count reads above 0, there is no standing to speak of.
    """
    ours = event.get("techs")
    rivals = event.get("rivals")
    if not isinstance(ours, list) or not isinstance(rivals, list):
        return None
    counts = [rival.get("techs") for rival in rivals if isinstance(rival, dict)]
    counts = [count for count in counts
              if isinstance(count, int) and not isinstance(count, bool) and count > 0]
    if not counts:
        return None
    return len(ours), max(counts)


def domination_tech_share(event: dict) -> float | None:
    """Our tech count over the best rival's in one `state` record; None if unreadable."""
    standing = tech_standing(event)
    return None if standing is None else standing[0] / standing[1]


def domination_no_capital_policy(path: Path | None = None) -> int:
    """The policy's first Online turn for the no-capital rule; 0 (off) when unset."""
    return parse_domination_no_capital_from_turn(
        read_policy_value(DOMINATION_NO_CAPITAL_POLICY_KEY, path))


def domination_no_capital_turn(args: argparse.Namespace) -> int:
    """The turn at this game's speed the no-capital rule reads from; 0 = off.

    Off unless the seat targets the domination victory. The resolved policy
    value is an Online turn, scaled here when `_play` starts, not where `play`
    stores it, so a second `_play` on the same args cannot scale it twice.
    """
    from_turn = getattr(args, "restart_domination_no_capital_from_turn", None) or 0
    if (not isinstance(from_turn, int) or isinstance(from_turn, bool) or from_turn <= 0
            or getattr(args, "civvis_victory", None) != "domination"):
        return 0
    return online_turns(from_turn, getattr(args, "speed", None))


def domination_no_capital_reading(state: dict, event: dict,
                                  from_turn: int, level_techs: float = 0.0) -> dict | None:
    """Fold one record into the no-capital watch; a verdict once the run holds.

    `level_techs` above 0 spares a game whose tech count is at least that share
    of the best rival's (`domination_tech_share`): the run of turns is cleared.

    `from_turn` is already at the game's speed (see `online_turns`); 0 is off.
    `state` carries our player (`domination_owner`), the city-states seen
    (`domination_minors`) and the run of game turns with no rival capital held
    (`domination_no_capital`). Returns None for anything that is not a readable
    agent `state` record or calls nothing, else
    `{"rule": "domination_no_capital", "fires": True, ...}`.
    """
    if (not isinstance(from_turn, int) or isinstance(from_turn, bool) or from_turn <= 0
            or event.get("kind") != "state" or event.get("ctx") != "agent"):
        return None
    turn = event.get("turn")
    cities = event.get("cities")
    if (not isinstance(turn, int) or isinstance(turn, bool)
            or not isinstance(cities, list) or not cities):
        return None
    minors = state.setdefault("domination_minors", [])
    for minor in event.get("minors") or []:
        player = minor.get("player") if isinstance(minor, dict) else None
        if isinstance(player, int) and not isinstance(player, bool) and player not in minors:
            minors.append(player)
    founders = []
    for city in cities:
        if not isinstance(city, dict) or not isinstance(city.get("original_capital"), bool):
            return None
        if city["original_capital"]:
            founder = city.get("original_owner")
            if isinstance(founder, bool) or not isinstance(founder, int):
                return None
            founders.append(founder)
    owner = state.get("domination_owner")
    if owner is None:
        owner = _capital_founder(cities)
        if owner is not None:
            state["domination_owner"] = owner
    if owner is None and founders:
        return None  # our own capital cannot be told from one we took
    held = [founder for founder in founders if founder != owner and founder not in minors]
    if held:
        state.pop("domination_no_capital", None)
        return None
    if turn < from_turn:
        return None
    if isinstance(level_techs, (int, float)) and not isinstance(level_techs, bool) \
            and level_techs > 0:
        share = domination_tech_share(event)
        if share is not None and share >= level_techs:
            state.pop("domination_no_capital", None)
            return None
    run = state.get("domination_no_capital")
    if run is None:
        run = state["domination_no_capital"] = {"since": turn, "last": turn, "turns": 1}
    elif turn > run["last"]:
        run["last"] = turn
        run["turns"] += 1
    if run["turns"] < DOMINATION_NO_CAPITAL_TURNS:
        return None
    return {
        "rule": "domination_no_capital",
        "turn": turn,
        "since": run["since"],
        "from_turn": from_turn,
        "turns": run["turns"],
        "cities": len(cities),
        "fires": True,
    }


# ★ A SCIENCE-LANE GAME THIS FAR BEHIND ON TECHS IS OUT OF REACH. Lane rule of
# 2026-11-17, under the operator's rule of 2026-11-10 ("restart when we know
# we are not going to win; play games out until then"), for the seat whose
# target is the science victory.
#
# The reading is `tech_standing`, the one the Domination rule's level-game
# exemption already takes from every agent `state` record: the length of our
# `techs` list over the highest `techs` count among `rivals`, the majors we
# have met. From the policy's turn -- an Online turn, default
# :data:`SCIENCE_BEHIND_FROM_TURN`, scaled to the game's speed by
# `online_turns` -- :data:`SCIENCE_BEHIND_TURNS` readable game turns running
# with that share under the policy's line retire the game. A record at or
# above the line clears the count. One with no met rival, no rival count above
# 0 or no `techs` list is not evidence either way, so a seat that has met
# nobody is never retired by this rule.
#
# The line is CIVVIS_RESTART_SCIENCE_BEHIND_TECHS in
# ~/.civvis-verification-policy (a share strictly between 0 and 1 such as
# 0.70; 0, absent or anything else = off, the default), and the first turn is
# CIVVIS_RESTART_SCIENCE_BEHIND_FROM_TURN (unset or invalid =
# :data:`SCIENCE_BEHIND_FROM_TURN`). Both are read from the file at game
# start, like every retire key here; no launcher forwards them.
SCIENCE_BEHIND_POLICY_KEY = "CIVVIS_RESTART_SCIENCE_BEHIND_TECHS"
SCIENCE_BEHIND_FROM_POLICY_KEY = "CIVVIS_RESTART_SCIENCE_BEHIND_FROM_TURN"
#: Diplomatic Victory points at or above which the rule waits (0, unset or not
#: a whole number = never). A Science seat racing the Congress
#: (`science-seat-races-the-congress`) has a second road, and the rule read
#: only techs. Live Deity 2026-11-18 (session -7f's read of 83 games): the eight
#: seats it retired held 5-12 points at turn 150, three of them 10-12; the six
#: Diplomatic winners held 7-12, and every Science seat that reached turn 150
#: on 11-12 points and was not retired won Diplomatic (Russia t172, Rome t154,
#: Korea t174, Arabia t196). Seats on 10+ at turn 150, any lane: 5 wins, 10
#: losses, 4 retired, against about 1 in 7 overall.
SCIENCE_BEHIND_SPARE_DVP_POLICY_KEY = "CIVVIS_RESTART_SCIENCE_BEHIND_SPARE_DVP"
SCIENCE_BEHIND_FROM_TURN = 150
SCIENCE_BEHIND_TURNS = 3
#: The start-of-game line's few words of evidence; the counts and where they
#: were read are in `science_out_of_reach_reading`.
SCIENCE_BEHIND_EVIDENCE = ("on 2026-11-17 all 16 wins by Science victory in the ledger "
                           "had held 82% or more from turn 150")


def parse_science_behind_share(value: str | None) -> float:
    """The tech share under which a Science-lane game is retired, from `0.70`; 0 = off."""
    if value is None or value == "":
        return 0.0
    try:
        share = float(value)
    except ValueError:
        share = -1.0
    if share == 0.0:
        return 0.0
    if not 0.0 < share < 1.0:  # also what `nan` reads as
        print(f"[policy] ignoring {SCIENCE_BEHIND_POLICY_KEY}={value!r}: "
              "not a share strictly between 0 and 1 such as 0.70", flush=True)
        return 0.0
    return share


def science_behind_policy(path: Path | None = None) -> float:
    """The policy's Science-lane tech share; 0 (off) when unset or invalid."""
    return parse_science_behind_share(read_policy_value(SCIENCE_BEHIND_POLICY_KEY, path))


def parse_science_behind_from_turn(value: str | None) -> int:
    """The Online turn the Science-lane rule reads from; default 150."""
    if value is None or value == "":
        return SCIENCE_BEHIND_FROM_TURN
    try:
        turn = int(value)
    except ValueError:
        turn = 0
    if turn < 1:
        print(f"[policy] ignoring {SCIENCE_BEHIND_FROM_POLICY_KEY}={value!r}: "
              f"not a turn number; the rule reads from turn {SCIENCE_BEHIND_FROM_TURN}",
              flush=True)
        return SCIENCE_BEHIND_FROM_TURN
    return turn


def science_behind_from_turn_policy(path: Path | None = None) -> int:
    """The policy's first Online turn for the Science-lane rule; 150 when unset."""
    return parse_science_behind_from_turn(
        read_policy_value(SCIENCE_BEHIND_FROM_POLICY_KEY, path))


def parse_science_behind_spare_dvp(value: str | None) -> int:
    """Diplomatic points from which the Science-lane rule waits; 0 = never."""
    if value is None or value == "":
        return 0
    try:
        points = int(value)
    except ValueError:
        points = -1
    if points < 0:
        print(f"[policy] ignoring {SCIENCE_BEHIND_SPARE_DVP_POLICY_KEY}={value!r}: "
              "not a count of Diplomatic Victory points such as 10", flush=True)
        return 0
    return points


def science_behind_spare_dvp_policy(path: Path | None = None) -> int:
    """The policy's Diplomatic-point spare for the Science-lane rule; 0 when unset."""
    return parse_science_behind_spare_dvp(
        read_policy_value(SCIENCE_BEHIND_SPARE_DVP_POLICY_KEY, path))


def science_out_of_reach_line(args: argparse.Namespace) -> tuple[float, int]:
    """The rule's share and its first turn at this game's speed; `(0.0, 0)` = off.

    Off unless the seat targets the science victory and the policy names a
    share. The resolved first turn is an Online turn, scaled here when `_play`
    starts, not where `play` stores it, so a second `_play` on the same args
    cannot scale it twice.
    """
    share = getattr(args, "restart_science_behind_techs", None) or 0.0
    from_turn = getattr(args, "restart_science_behind_from_turn", None)
    if from_turn is None:
        from_turn = SCIENCE_BEHIND_FROM_TURN
    if (not isinstance(share, float) or not 0.0 < share < 1.0
            or not isinstance(from_turn, int) or isinstance(from_turn, bool) or from_turn <= 0
            or getattr(args, "civvis_victory", None) != "science"):
        return 0.0, 0
    return share, online_turns(from_turn, getattr(args, "speed", None))


def science_out_of_reach_notice(share: float, from_turn: int, speed: str | None) -> str:
    """The start-of-game `[policy]` line for a Science seat; `from_turn` is the Online turn."""
    return (f"[policy] a science game holding under {share * 100:g}% of the best met "
            f"rival's techs for {SCIENCE_BEHIND_TURNS} turns running from turn "
            f"{online_turns(from_turn, speed)} is retired (lane rule 2026-11-17: "
            f"{SCIENCE_BEHIND_EVIDENCE}; from turn {from_turn} at Online, scaled to {speed})")


def science_out_of_reach_reading(state: dict, event: dict,
                                 share: float, from_turn: int,
                                 spare_dvp: int = 0) -> dict | None:
    """Fold one record into the Science-lane tech watch; a verdict once the run holds.

    `share` is the policy's line (0 is off) and `from_turn` is already at the
    game's speed (see `science_out_of_reach_line`). `state` carries the run of
    game turns under the line (`science_out_of_reach`). Returns None for
    anything that is not a readable agent `state` record or calls nothing, else
    `{"rule": "science_out_of_reach", "fires": True, ...}` with the turn, our
    tech count, the best met rival's and the share.

    Where a line of 0.70 comes from. Read on 2026-11-17 from the 4,958 rows of
    ~/civvis-civ6-runs/civvis_ladder.jsonl (`tech_marks`: the first `state`
    frame at or after turn 150), then replayed through this function over each
    game's events on the ledger branch. Every game counted is Online speed.
    - All 16 wins by Science victory (9 King, 2 Emperor, 2 Immortal, 3 Deity;
      15 on six-player maps, one on a four-player map) held 0.82 or more at
      turn 150, and none opened a later turn under 0.82 before it won. The
      three Deity wins read 0.84, 0.84 and 0.95 at turn 150. The eight wins of
      any kind on the Science lane that have a reading held 0.83 or more.
      Replayed, the rule ends none of these games at any line up to 0.82.
    - Of 257 Deity and Immortal Science-lane losses, 175 reached turn 150
      with a reading: median 0.69, 91 (52%) under 0.70, 39 (22%) under 0.60.
      Replayed at 0.70 over the 174 with events, the rule ends 97 (56%), 84
      of them at turn 152, and saves 2,860 turns: 30 a retired game in the
      median, up to 64, 9% of all the turns those 174 games played.
    Sixteen wins are few, so 0.70 sits 0.12 under the lowest of them rather
    than at it.

    `spare_dvp` (policy `CIVVIS_RESTART_SCIENCE_BEHIND_SPARE_DVP`, 0 = never):
    a record whose `dvp` is at or above it clears the run and calls nothing,
    so a seat still on its Congress road plays it out; see
    :data:`SCIENCE_BEHIND_SPARE_DVP_POLICY_KEY`.
    """
    if (not isinstance(share, float) or not 0.0 < share < 1.0
            or not isinstance(from_turn, int) or isinstance(from_turn, bool) or from_turn <= 0
            or event.get("kind") != "state" or event.get("ctx") != "agent"):
        return None
    turn = event.get("turn")
    if not isinstance(turn, int) or isinstance(turn, bool) or turn < from_turn:
        return None
    standing = tech_standing(event)
    if standing is None:
        return None
    ours, best = standing
    dvp = event.get("dvp")
    on_the_congress_road = (isinstance(spare_dvp, int) and not isinstance(spare_dvp, bool)
                            and spare_dvp > 0 and isinstance(dvp, int)
                            and not isinstance(dvp, bool) and dvp >= spare_dvp)
    if ours / best >= share or on_the_congress_road:
        state.pop("science_out_of_reach", None)
        return None
    run = state.get("science_out_of_reach")
    if run is None:
        run = state["science_out_of_reach"] = {"since": turn, "last": turn, "turns": 1}
    elif turn > run["last"]:
        run["last"] = turn
        run["turns"] += 1
    if run["turns"] < SCIENCE_BEHIND_TURNS:
        return None
    return {
        "rule": "science_out_of_reach",
        "turn": turn,
        "since": run["since"],
        "from_turn": from_turn,
        "turns": run["turns"],
        "techs": ours,
        "rival_techs": best,
        "share": round(ours / best, 4),
        "line": share,
        "fires": True,
    }


# ★ A seat that leads a victory race is not retired on Production. Live 10-31
# (6p Continents, Diplomatic lane): civvis-20261031T015208Z-cont2 was retired
# at turn 187 on 19 Diplomatic Victory points against the best rival's 11
# (share 0.239), civvis-20261031T024232Z at turn 178 on 18 against 11 (share
# 0.228), each one Congress from the win. The share rule exists to end games
# we cannot win, and once a race is ours raw Production no longer says that.
# The lead is re-read from every `state` record, so a lead that lapses lets
# the running count retire the game on its next turn below the line.
RACE_LEAD_DVP = 10


def _race_points(record: object, key: str) -> float | None:
    if not isinstance(record, dict):
        return None
    return _nonnegative_metric(record.get(key))


def victory_race_lead(event: dict) -> dict | None:
    """The victory race this agent `state` record shows us leading, or None.

    Diplomatic: our Diplomatic Victory points are at least
    :data:`RACE_LEAD_DVP` and no met rival's are higher. Science: we hold at
    least half the science victory points we need and no met rival holds
    more. A record without our points, or without a readable rival, leads
    nothing, so an unreadable record never spares a game.
    """
    if event.get("kind") != "state" or event.get("ctx") != "agent":
        return None
    rivals = event.get("rivals")
    if not isinstance(rivals, list) or not rivals:
        return None
    turn = event.get("turn")
    for race, key, floor in (
        ("diplomatic", "dvp", RACE_LEAD_DVP),
        ("science", "science_victory_points",
         (_race_points(event, "science_victory_points_needed") or 0) / 2),
    ):
        ours = _race_points(event, key)
        theirs = [points for points in (_race_points(rival, key) for rival in rivals)
                  if points is not None]
        if ours is None or not theirs or floor <= 0 or ours < floor:
            continue
        best = max(theirs)
        if ours >= best:
            return {"race": race, "turn": turn, "ours": ours, "best_rival": best}
    return None


DEFAULT_CIVVIS_STRATEGY = ""

# Every objective `civvis_orders --victory` accepts, in the spelling its enum
# prints back. `civvis` lets the agent choose; the other six are
# `VictoryTarget`'s own variants.
#
# ⚠ THREE OF THESE WERE UNREACHABLE FROM THE LIVE SEAT UNTIL 2026-08-17, and the
# omission was not cosmetic: `advanced.rs` gates the machinery of a lane on being
# TARGETED at it. A targeted agent that is not aiming at Culture prices every
# great-work building at -10_000; one not aiming at Religion prices the
# Missionary at -10_000; one not aiming at Diplomacy abstains from every World
# Congress ballot that is not an emergency. So the launcher's four-value list did
# not merely hide three options — it made three victory conditions impossible to
# play for, whatever else was configured.
VICTORY_LANES = ["civvis", "science", "culture", "religious", "diplomatic",
                 "domination", "score"]

# The ladder, weakest first. These are the game's own handicap type names; the
# ladder is climbed in this order and each rung is only claimed by a win.
# Civilization VI's optional game modes, from the `ConfigurationId`s its
# content packs register. They are all OFF unless a run asks for one.
#
# ⚠ These PERSIST. `GameConfiguration.SetToDefaults()` does not clear them, so a
# mode enabled once -- by a person hosting a game, or by GAMEMODE_RANDOM
# choosing some -- stays on for every run afterwards. That is not hypothetical:
# GAMEMODE_HEROES was found true on a live run, which had been playing with
# twelve hero units and the Heroes & Legends rules while every log said plain
# Gathering Storm. Nothing in this harness set them and nothing reported them,
# so there was no reading that could have been wrong -- the axis did not exist.
#
# CIVVIS's ruleset is Gathering Storm and nothing else; `src/elo.rs` writes the
# same thing into its setup contract as `modes=none`. A mode adds units,
# districts and rules CIVVIS has no model for, so a run with one on is not
# measuring the game CIVVIS is being compared against.
GAME_MODES = [
    "GAMEMODE_APOCALYPSE",
    "GAMEMODE_BARBARIAN_CLANS",
    "GAMEMODE_DRAMATICAGES",
    "GAMEMODE_HEROES",
    "GAMEMODE_MONOPOLIES",
    # Not a mode but a chooser: left on it enables the others for you, so a
    # harness that cleared the other eight and not this one would still be
    # playing a game nobody picked.
    "GAMEMODE_RANDOM",
    "GAMEMODE_SECRETSOCIETIES",
    "GAMEMODE_TOWERDEFENSE",
    "GAMEMODE_TREE_RANDOMIZER",
]

LADDER = [
    "DIFFICULTY_SETTLER",
    "DIFFICULTY_CHIEFTAIN",
    "DIFFICULTY_WARLORD",
    "DIFFICULTY_PRINCE",
    "DIFFICULTY_KING",
    "DIFFICULTY_EMPEROR",
    "DIFFICULTY_IMMORTAL",
    "DIFFICULTY_DEITY",
]


# ★ RECORD-ONLY SETUP TIMING. A game boundary spends ~21 s between Civ VI's
# main menu being ready and the Create Game screen (G100: "Set Default Enabled
# Mods" 21:42:27, create-attempt1.png 21:42:48), and file times cannot say
# which of it is a settle, an OCR pass, a missed poll or a slow capture. While
# the clock runs (launch -> "in a configured game"), every capture, click,
# focus and screen read prints `[setup-time] <step> +<offset>s took <s>`; the
# gaps between lines are the settles and poll sleeps. Play log only; nothing
# here changes what setup does.
SETUP_CLOCK: dict = {"t0": None}


def setup_clock_start() -> None:
    SETUP_CLOCK["t0"] = time.monotonic()
    print(f"[setup-time] start {utc_stamp()} +0.00s", flush=True)


def setup_mark(step: str, *, stop: bool = False) -> None:
    t0 = SETUP_CLOCK["t0"]
    if t0 is None:
        return
    print(f"[setup-time] {step} +{time.monotonic() - t0:.2f}s", flush=True)
    if stop:
        SETUP_CLOCK["t0"] = None


def _setup_timed(name: str, fn):
    """``fn``, printing its offset and duration while the setup clock runs."""
    @functools.wraps(fn)
    def timed(*args, **kwargs):
        t0 = SETUP_CLOCK["t0"]
        if t0 is None:
            return fn(*args, **kwargs)
        start = time.monotonic()
        try:
            return fn(*args, **kwargs)
        finally:
            print(f"[setup-time] {name} +{start - t0:.2f}s "
                  f"took {time.monotonic() - start:.2f}s", flush=True)
    return timed


def utc_stamp() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


# ★ THE RUN CLOCK: how long a game takes with CIVVIS at the controls, end to
# end (operator 2026-11-24: "we should be benchmarking our civvis computer
# control games time end to end and that number show flow through to a
# performance chart"). One monotonic clock for the whole run, started as
# `play` is entered, before Civilization VI is launched, and read as the
# summary is written. Two marks split it into the three parts a run has:
# `configured` (the game is hosted and set up; play begins) and `ended` (the
# watch loop is over; what is left is the hold on the final screen, the quit
# and the summary). The summary carries the readings as `timing` and the
# moment the clock started as `started_utc`; `civ6_ladder.result_row` puts
# them on the run's line of `results.jsonl`, which the CIVVIS Performance
# page charts (`beta/control_times.py`, `docs/CONTROL_GAME_TIME.md`).
#
# Until this clock a run's time could only be read off two stamps, the one in
# its tag and `finished_utc`, which is wrong for a game reloaded from its
# autosave: a continuation's tag carries the first run's stamp.
#
# A reading must never cost a run its summary: `run_timing` returns `None`
# for anything it cannot work out, and a mark that was never reached is
# simply absent.
RUN_CLOCK: dict = {"t0": None, "started_utc": None, "marks": {}, "loads": []}


def run_clock_start() -> None:
    RUN_CLOCK.update(t0=time.monotonic(), started_utc=utc_stamp(), marks={}, loads=[])


def run_clock_mark(step: str) -> None:
    """Note the first time `step` is reached; a second call changes nothing."""
    if RUN_CLOCK["t0"] is not None:
        RUN_CLOCK["marks"].setdefault(step, time.monotonic())


def run_load() -> float | None:
    """How busy the computer was while the run played: the median of the one
    minute load averages noted (`host_load_row`), over its processors, so 1.0
    is a computer with as much to do as it can. `None` when none was noted.

    On 2026-12-16 twelve Deity games shared their computer with other work, at
    2.7 to 5.8, and took 28 to 61 minutes. The day's other five took 9 to 14.
    `beta/control_times.py` keeps such games out of the speed it reads.
    """
    loads, cores = RUN_CLOCK.get("loads"), os.cpu_count()
    if not loads or not cores:
        return None
    return round(statistics.median(loads) / cores, 2)


def run_timing(now: float | None = None) -> dict | None:
    """The run's time so far as the summary records it, in seconds to a
    tenth, or `None` when the clock never started.

    `seconds` is the whole run. `setup_seconds` is the start to the game
    being configured, `play_seconds` from there to the end of the watch loop
    and `end_seconds` the rest; a part whose mark was never reached is left
    out (a run stopped during setup has `seconds` alone), so the parts that
    are there never add up to more than the whole. `load` is `run_load`, for a
    run that noted one.
    """
    try:
        t0 = RUN_CLOCK["t0"]
        if t0 is None:
            return None
        now = time.monotonic() if now is None else now
        marks = RUN_CLOCK["marks"]
        timing = {"seconds": round(max(0.0, now - t0), 1)}
        configured, ended = marks.get("configured"), marks.get("ended")
        if configured is not None:
            timing["setup_seconds"] = round(max(0.0, configured - t0), 1)
            if ended is not None and ended >= configured:
                timing["play_seconds"] = round(ended - configured, 1)
                timing["end_seconds"] = round(max(0.0, now - ended), 1)
        load = run_load()
        if load is not None:
            timing["load"] = load
        return timing
    except Exception:  # noqa: BLE001 - a reading is never why a summary is lost
        return None


#: How often the control mod polls SQLite for CIVVIS's answer, in agent ticks —
#: each tick is `TickEvery` (16) game-core publish batches. Thirty ticks was
#: measured at 3.8 s between the board going out and the first poll on the live
#: Emperor lane (run civvis-20260901T195234Z, receipt-stamped events), paid on the
#: opening board and again on every replan frame, while the brain answered 50 ms
#: after the board reached it. Four ticks polled ~7.5× as often and cut early
#: turns about fourfold.
#:
#: ★★★★★ AND THE REMAINDER IS STILL A FIFTH OF EVERY GAME. Measured 2026-09-02
#: over every `state` → its `orders` on the live Emperor lane, which is the mod's
#: poll interval plus the brain's 50 ms:
#:
#:     civvis-20260902T095330Z  534 waits  median 0.94s  12.27 min  17.9 % of the run
#:     civvis-20260902T040909Z  480 waits  median 0.98s  12.91 min  23.0 %
#:     civvis-20260902T181200Z  335 waits  median 0.63s   6.01 min  18.2 %
#:
#: A board arrives at a uniformly random point inside the interval, so the mean
#: wait is half of it and halving the interval halves the wait: 3-6.5 min back
#: per game. Two ticks is still 32 publish batches apart — thirty-two times the
#: every-publish query that deadlocked run 20260730T110209Z, and the floor
#: `test_the_mod_never_polls_on_every_tick` has always allowed.
#:
#: ⚠ Do not go to 1. That IS the every-publish query, and it deadlocked a run.
ORDERS_POLL_TICKS = 2
#: The three poll budgets, scaled by the same 30/2 so every wall-clock allowance
#: is exactly what it was (`test_poll_budgets_keep_their_wall_clock` pins the
#: products at 1200, 3600 and 600 ticks; change one of these four and that test
#: fails until the other three follow).
ORDERS_WAIT_POLLS = 600
ORDERS_FALLBACK_POLLS = 1800
COMBAT_FRAME_POLLS = 300


def startup_event_proves_game_started(event: dict) -> bool:
    """Return whether an event proves the in-game agent has loaded.

    Auto-close contexts are installed before the map is playable and emit
    ``autoclose_armed`` during the setup/intro screens.  They prove only that
    the mod package was discovered, not that the requested game is ready for
    the agent.  The agent lifecycle events are the first reliable boundary.
    """
    return (
        event.get("ctx") == "agent"
        and event.get("kind") in {"loaded", "seat", "turn"}
    )


def board_event_proves_intro_is_gone(event: dict) -> bool:
    """Return whether the live board, not merely the agent, is available.

    The agent UI context loads behind Civilization VI's leader introduction, so
    its ``loaded`` event must *not* make the launcher skip a verified Begin
    Game click.  A turn or an exported state, on the other hand, requires the
    playable board and lets us stop repeatedly OCRing an intro that is already
    gone.  This keeps the modal safety gate while avoiding a full startup
    budget of redundant screenshots after a direct host transition.
    """
    return (
        event.get("ctx") == "agent"
        and event.get("kind") in {"state", "turn"}
    )


def wait_for_agent_start(tail, on_event, seconds: float,
                         still_loading=None) -> bool:
    """Wait for the in-game agent, staying patient while the game LOADS.

    ⚠⚠⚠ THE FIXED DEADLINE KILLED FOUR CONSECUTIVE STARTS ON 2026-08-10.
    #1481 made this gate require `agent` lifecycle telemetry rather than any
    event at all, which is right -- an `autoclose_armed` from a setup screen is
    not a live game. But the gate kept a FIXED budget, and on this machine map
    generation after Begin Game can take longer than the 120 s default. Runs
    civvis-20260810T171138Z, ...T171753Z, ...T172435Z and ...T173214Z each ended
    with exactly 22 `autoclose_armed` events and ZERO `agent` events; the caller
    then ran `return_to_main_menu`, which pressed ESC on a game that was still
    loading and walked into "are you sure you wish to quit". The revision
    immediately before #1481 played a 232-turn game on the same machine and
    settings, because its gate accepted the first autoclose event and waited.

    #1505 answered that with "any event extends the budget", which is right for
    a mod that keeps talking -- and cannot reach the case it was written for. A
    game GENERATING A MAP emits NOTHING: its in-game context has not loaded, so
    there is no one to talk. The only events available to extend the budget are
    the setup-screen batch already buffered when the gate opens, and those all
    arrive on the first poll at t=0, where `now + seconds` is the deadline the
    gate already had. So the extension is a no-op on a dead click and
    unreachable on a live load, and the gate still expires at exactly `seconds`
    -- which is why runs civvis-20260810T194817Z and ...T195339Z died the same
    way AFTER #1505 landed, with the same 22 `autoclose_armed` and zero `agent`.

    So stop inferring "is it coming up?" from a stream that is silent exactly
    when the answer matters, and ASK THE SCREEN. ``still_loading`` is consulted
    only when the quiet budget expires, and answers one question: is the game
    somewhere other than the main menu? If it is, the click worked and the
    machine is merely slow -- extend. If the main menu is back, the click did
    nothing and no amount of waiting will change that -- give up NOW and let the
    caller retry, instead of spending the budget staring at a menu.

    That makes the wait scale with the host rather than with a constant: on a
    loaded machine map generation takes longer in wall-clock and the gate waits
    longer, with no threshold to calibrate and nothing to re-tune when the fleet
    changes. Silence still ends the wait when the screen cannot vouch for the
    game, the process dying still ends it immediately, and a hard bound of six
    times the budget still stops an endlessly chattering game from hanging the
    harness.
    """
    start = time.monotonic()
    quiet_deadline = start + seconds
    hard_deadline = start + max(seconds, 0.0) * 6.0
    while time.monotonic() < hard_deadline:
        progressed = False
        started = False
        for event in tail.poll():
            on_event(event)
            progressed = True
            if startup_event_proves_game_started(event):
                # Drain the batch before returning.  The first poll can contain
                # loaded, seat, and turn-1 state together; returning immediately
                # after loaded would advance the tail past the latter two and
                # leave the decision worker waiting on a state that was emitted.
                started = True
        if started:
            return True
        if not env.game_pids():
            return False
        if progressed:
            quiet_deadline = time.monotonic() + seconds
        elif time.monotonic() >= quiet_deadline:
            # Budget spent in silence. One look at the screen decides whether
            # that silence is a loading map or a click that missed.
            if still_loading is None or not still_loading():
                return False
            quiet_deadline = time.monotonic() + seconds
        time.sleep(2.0)
    return False


def hold_macos_awake() -> bool:
    """Keep an active live run awake even when the console is locked.

    The assertion is tied to this process, so macOS releases it automatically
    on normal exit, interruption, or a crash. It prevents idle display/system
    sleep; a MacBook's hardware lid-close sleep still pauses execution unless
    macOS is already in a supported clamshell configuration, and the run then
    resumes from its persisted files after wake.
    """
    if sys.platform != "darwin":
        return False
    try:
        subprocess.Popen(
            ["/usr/bin/caffeinate", "-dims", "-w", str(os.getpid())],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            close_fds=True,
        )
    except OSError as exc:
        print(f"[session] could not hold macOS awake: {exc}", file=sys.stderr)
        return False
    return True


def state_export_enabled(args: argparse.Namespace) -> bool:
    """Whether this run must publish an authoritative board each turn."""
    # A CIVVIS decision worker cannot make an informed decision without a state
    # event.  Keeping this derived here, where the baked mod config is made,
    # makes `--civvis-decides` self-contained instead of relying on callers to
    # remember a second, otherwise optional diagnostic flag.
    return bool(args.export_state or args.civvis_decides or getattr(args, "action_transitions", False)
                or getattr(args, "isolated_action_probes", False))


def supervised_brain_command(args: argparse.Namespace, run_dir: Path,
                             orders_db: Path, binary: Path) -> list[str]:
    """The decision worker's full command line — one builder, echoed whole by
    the launch banner.

    `--civvis-refresh-seconds` forwards as the brain's
    `--github-refresh-seconds`: the brain re-execs itself onto every
    origin/main advance at a turn boundary, so without this route a "pinned"
    batch still measures a moving program (run `civvis-20260817T160515Z`
    carried four decider revisions while its ledger row named one).
    """
    command = [
        sys.executable,
        str(REPO_ROOT / "tools" / "civ6_brain.py"),
        "--run-dir", str(run_dir),
        "--orders-db", str(orders_db),
        "--mode", "civvis",
        "--bin", str(binary),
        "--victory", args.civvis_victory,
        "--strategy", args.civvis_strategy,
        "--seconds", str(max(21600.0, args.timeout + 3600.0)),
    ]
    if args.civvis_war_from_plan:
        command.append("--war-from-plan")
    if args.civvis_refresh_seconds is not None:
        command += ["--github-refresh-seconds", str(args.civvis_refresh_seconds)]
    for treatment in args.civvis_with:
        command += ["--with", treatment]
    for treatment in args.civvis_without:
        command += ["--without", treatment]
    if getattr(args, "civvis_capture_inputs", False):
        command.append("--capture-inputs")
    return command


#: The operator's switch for the in-game VSync A/B (`CivvisControlHeartbeat.lua`):
#: a file holding a positive block length in turns. Read per game, like
#: `civ6_civvis_climb.TURN_CAP_FILE`, so a lane can run one A/B game without a
#: flag threaded through the supervisor; absent means no A/B.
VSYNC_AB_FILE = Path(
    os.environ.get("CIVVIS_VSYNC_AB_FILE", "")
    or Path.home() / ".civvis-vsync-ab"
)


def vsync_ab_turns(path: Path | None = None) -> int | None:
    """The A/B block length from ``VSYNC_AB_FILE``, else None (no A/B)."""
    path = VSYNC_AB_FILE if path is None else path
    try:
        raw = path.read_text(encoding="utf-8", errors="replace").strip()
    except OSError:
        return None
    try:
        turns = int(raw)
    except ValueError:
        print(f"[vsync-ab] {path} names {raw!r}, not a positive integer; no A/B",
              flush=True)
        return None
    if turns <= 0:
        return None
    print(f"[vsync-ab] alternating VSync every {turns} turns ({path})", flush=True)
    return turns


# Attribute, mod config key, and actual seat readback for optional timing studies.
ORDER_QUEUE_TIMINGS = (
    ("order_queue_idle_probe_ticks", "OrderQueueIdleProbeTicks", "order_queue_idle_probe_ticks"),
    ("order_queue_noop_probe_ticks", "OrderQueueNoopProbeTicks", "order_queue_noop_probe_ticks"),
    ("order_queue_grace_ticks", "OrderQueueGraceTicks", "order_queue_grace_ticks"),
)


def positive_queue_ticks(value: str) -> int:
    try:
        ticks = int(value)
    except (TypeError, ValueError) as exc:
        raise argparse.ArgumentTypeError("queue timing must be a positive integer") from exc
    if ticks <= 0:
        raise argparse.ArgumentTypeError("queue timing must be a positive integer")
    return ticks


def order_queue_timing_config(args: argparse.Namespace) -> dict:
    """Omit absent overrides so existing mod defaults and old callers survive."""
    result = {}
    for attribute, key, _ in ORDER_QUEUE_TIMINGS:
        value = getattr(args, attribute, None)
        if value is None:
            continue
        if type(value) is not int or value <= 0:
            raise ValueError(f"{attribute} must be a positive integer")
        result[key] = value
    if result and getattr(args, "order_queue", True) is False:
        raise ValueError("order queue timing overrides require the order queue")
    return result


def order_queue_timing_drift(event: dict, args: argparse.Namespace) -> list[str]:
    """Explicit experiments need numeric receiver readback, including on old mods."""
    drift = []
    requested = order_queue_timing_config(args)
    if requested and event.get("order_queue") is not True:
        drift.append("order queue not enabled in receiver readback")
    for _, key, field in ORDER_QUEUE_TIMINGS:
        if key not in requested:
            continue
        value = event.get(field)
        if (isinstance(value, bool) or not isinstance(value, (int, float))
                or value != requested[key]):
            drift.append(f"{field} {value!r} != requested {requested[key]}")
    return drift


def deal_session_quarantine(text: str) -> str:
    """`PLAYER:TURN` for `--deal-session-quarantine`, normalised.

    A hung rival turn follows a deal session with that rival, and a reload
    replays the same board into the same session (see `hung_rival_quarantine`
    in civ6_civvis_climb.py). The value is baked into the mod's config as
    text, so a malformed one is refused here rather than read as no hold.
    """
    player, sep, turn = str(text).strip().partition(":")
    if not sep or not player.isdigit() or not turn.isdigit():
        raise argparse.ArgumentTypeError(
            f"expected PLAYER:TURN with two non-negative integers, got {text!r}")
    return f"{int(player)}:{int(turn)}"


#: Victory types the host policy switches off at setup, comma-separated
#: (operator 2026-11-19 ~00:53Z: "tilt harder towards science and culture
#: wins please. we can turn off diplo in the games"). The Create Game screen
#: is driven by the configuration database (CivvisControlConfig.xml: the
#: FrontEnd Lua hook never runs on this install), and the shipped
#: `VictoryUpdates` query enables exactly the `Victories` rows with
#: `EnabledByDefault = 1` when the ruleset is chosen, so `install.py` renders
#: one `EnabledByDefault = 0` update per named type. Unset or empty = every
#: victory as shipped. The seat then reads the actual switches from Civ VI.
VICTORIES_OFF_POLICY_KEY = "CIVVIS_VICTORIES_OFF"
VICTORY_TYPES = ("VICTORY_TECHNOLOGY", "VICTORY_CULTURE", "VICTORY_RELIGIOUS",
                 "VICTORY_DIPLOMATIC", "VICTORY_CONQUEST", "VICTORY_SCORE")


def parse_victories_off(value: str | None) -> list[str]:
    """The victory types a policy value switches off, in the shipped order."""
    if not value:
        return []
    named = {part.strip().upper() for part in value.split(",") if part.strip()}
    unknown = sorted(named - set(VICTORY_TYPES))
    if unknown:
        print(f"[policy] ignoring {VICTORIES_OFF_POLICY_KEY} entries {unknown}: "
              f"not one of {', '.join(VICTORY_TYPES)}", flush=True)
    return [victory for victory in VICTORY_TYPES if victory in named]


def victories_off_policy(path: Path | None = None) -> list[str]:
    """The policy's victory types to switch off; [] when unset."""
    return parse_victories_off(read_policy_value(VICTORIES_OFF_POLICY_KEY, path))


def requested_victories_off(args: argparse.Namespace, path: Path | None = None) -> list[str]:
    """This game's victory types to switch off: `--victories-off` when the climb
    passed it (even empty: every victory on), else the policy file.

    ⚠ A RELOAD IS THE SAME GAME, NOT THE NEXT ONE. The climb reads the policy
    when an attempt launches and passes that one list to the attempt and to
    every `-contN` reload of it (`civ6_civvis_climb.play_command`). Before, the
    reload read the policy itself, and a tournament conductor deals the NEXT
    game's switches as soon as a game launches. So the reload asked for the
    next game's switches, read the save's own, and refused its own game with
    `wrong_game_victories` at turn -1: 5 of 8 T11 reloads 12-05..06 (e.g.
    civvis-t11-20261205T132753Z, Diplomatic off, reloaded asking four types
    off) and both T12 freezes (civvis-t12-20261206T055855Z, all on, reloaded
    asking Diplomatic off).
    """
    passed = getattr(args, "victories_off", None)
    if passed is None:
        return victories_off_policy(path)
    if isinstance(passed, str):
        return parse_victories_off(passed)
    return [victory for victory in VICTORY_TYPES if victory in set(passed)]


def victory_switch_drift(event: dict, args: argparse.Namespace) -> list[str]:
    """Reject an unverifiable custom victory policy as well as a wrong one.

    The agent reports `Game.IsVictoryEnabled` (as used by Firaxis's
    WorldRankings.lua). Gathering Storm ships all six switches on, so a
    custom list there also promises that the remaining switches stay on.
    Other rulesets need not offer all six. With no custom list, keep the
    default lane compatible with older mods and saved games.
    """
    disabled = set(getattr(args, "victories_off", None) or [])
    if not disabled:
        return []
    switches = event.get("victories")
    if not isinstance(switches, dict):
        return ["victories not reported"]
    drift = []
    for victory in VICTORY_TYPES:
        if victory not in disabled and args.ruleset != "RULESET_EXPANSION_2":
            continue
        want = victory not in disabled
        have = switches.get(victory.removeprefix("VICTORY_").lower())
        if have is not want:
            drift.append(f"{victory}: asked {want}, read {have!r}")
    return drift


def record_victory_switches(event: dict, args: argparse.Namespace) -> list[str]:
    drift = victory_switch_drift(event, args)
    if drift:
        print("[agent] victory switch drift: " + "; ".join(drift),
              file=sys.stderr, flush=True)
    elif getattr(args, "victories_off", None):
        print("[agent] victory switches verified in game: "
              + ", ".join(f"{name}={value}" for name, value
                          in sorted(event["victories"].items())),
              flush=True)
    return drift


def build_config(args: argparse.Namespace) -> dict:
    dialogue_seconds = getattr(args, "dialogue_seconds", 0.25)
    if dialogue_seconds is None:
        dialogue_seconds = 0.25
    # A direct `SendWorkingDeal` has no session for the rival to evaluate.
    # That makes the trade lane less capable, but unattended verification must
    # favour a continuously playable game: this host has reproduced a Civ VI
    # core wedge immediately after an unanswered MAKE_DEAL session closes.
    # Keep sessions as an explicit opt-in while the direct path remains the
    # safe default for both manual and CIVVIS-driven games.  `None` is the
    # parser's intentional "choose the safe default" value. True enables all
    # sessions; "peace" reserves them for peace proposals so unanswered sales
    # cannot use up the run's session budget before a capital handoff.
    deal_sessions = getattr(args, "deal_sessions", None)
    if deal_sessions is None:
        deal_sessions = False
    config = {
        "RunTag": args.tag,
        "AutoStart": True,
        "Play": True,
        # The Create Game screen configures the game now, so the agent must
        # not host another one: reconfiguring from inside a running game loses
        # the mod or the turn limit, and sometimes takes the process down.
        "Rehost": False,
        "Survey": args.survey,
        # The enum dump is a one-off: it costs ten very long log lines and the
        # answer does not change between runs on the same install.
        "SurveyEnums": args.survey_enums,
        "RuleSet": args.ruleset,
        "MapScript": args.map,
        "MapSize": args.map_size,
        # `--players`: majors on the map, us included (None = the size's own
        # default). install.py renders it as the size's DefaultPlayers.
        "MajorPlayers": getattr(args, "players", None),
        # `--rival-mods`: the AI mods the rivals play with (rival_mods.py).
        # install.py puts a copy of each beside this mod, switched on by
        # default, and takes every other copy away; the seat reports which of
        # ALL the known ones are active (`RivalModIds`), so a stock-AI game
        # with one left on is caught as surely as a modded game without it.
        "RivalMods": list(getattr(args, "rival_mods", None) or []),
        **({"SoloSeats": sorted({int(seat) for seat in args.solo_seats.split(",")}),
            "SoloSettings": (json.loads(args.solo_settings.read_text())
                             if getattr(args, "solo_settings", None) else {})}
           if getattr(args, "solo_seats", None) else {}),
        "RivalModIds": rival_mods.known_ids(),
        # Our own Workshop mod, CIVVIS AI fix: which seats play with it. None
        # in a game of ours, whatever this host's Steam account subscribes to,
        # unless the game asks for it (`--rival-mods civvis-ai-fix`): then every
        # computer seat does, and our seat 0 is CIVVIS as in any other game.
        # `--rival-mods civvis-ai-fix-trial` puts this checkout's build there.
        "AiFixId": rival_mods.OWN_MOD_ID,
        **own_mod_config(args),
        "Difficulty": args.difficulty,
        "GameSpeed": args.speed,
        # The seed rows are a diagnostic probe only. They are omitted from normal
        # runs because this build demonstrably ignores them at world generation.
        "MapSeed": args.seed if args.seed_probe else None,
        "GameSeed": args.seed if args.seed_probe else None,
        "MaxTurns": args.max_turns,
        "HumanPlayers": 1,
        # Explicit, every run, so a mode can never be inherited from whatever
        # was last configured on this installation. See GAME_MODES.
        "GameModes": {mode: mode in set(args.game_mode) for mode in GAME_MODES},
        # `CIVVIS_VICTORIES_OFF`: victory types off at setup (rendered by install.py).
        "VictoriesOff": list(getattr(args, "victories_off", None) or []),
        "CityTarget": args.city_target,
        # Domination on a Duel map is the only victory reachable inside a
        # hundred-odd turns — an unassisted science win lands past turn 900 —
        # so the war knobs are exposed rather than left at their Lua defaults.
        "WarFromTurn": args.war_from_turn,
        "WarArmy": args.war_army,
        "MilitaryPerCity": args.military_per_city,
        # The World Congress ballots that carry a real penalty (Trade Policy,
        # Border Control, Migration Treaty) are aimed at the civilization
        # closest to a victory instead of buffing ourselves. `Bar` is how far
        # along that rival must be, in percent of a victory, before the free
        # vote is worth more as a denial than as our own bonus.
        "CounterResolutions": args.counter_resolutions,
        "CounterResolutionBar": args.counter_resolution_bar,
        # The fallback ladder's army row weighs the strongest MET major in
        # peacetime (below half its strength, grow by two, still under
        # ArmyCap). `losingWar` arms only after a declaration, and the wars
        # that end runs are declared on us.
        "PeaceDeterrence": args.peace_deterrence,
        # On a CIVVIS seat the ladder's ram entry and ranged floor now require
        # an actual war (`warPressure`'s at-war read); `warTarget` alone is
        # "who we would fight" and exists from the first met major, which kept
        # a permanent peacetime war footing that displaced every development
        # rung (run civvis-20260818T212725Z: 41 ranged orders at peace, zero
        # alive). This flag restores the old always-on footing as the control.
        "PeacetimeWarFloors": args.peacetime_war_floors,
        "ExploreUntilTurn": args.explore_until_turn,
        # Domination on a four-civ map needs ALL THREE enemy original capitals.
        # A score victory at the turn limit needs only to be ahead, and warring
        # actively costs cities — one run went 4 cities to 3 while besieging.
        # So peace is a real strategy here, not a concession, and it is one flag.
        "MakeWar": args.make_war,
        # ★ The largest measured headroom in the project and the one lane that
        # is switched off. An oracle granted suzerainty wins 56.7% against
        # 22.7%; headless the same agent places 18.1 envoys and holds 0.71
        # suzerainties per seat against a live median of 1 and 0 over 36 runs.
        # Live turn 231 of civvis-20260803T191900Z: 56 envoys held, 0
        # suzerainties, and all four met city-states flying a rival's flag.
        "EnvoyEnabled": args.envoys,
        "EnvoyPlace": args.envoy_place,
        "EnvoyLevy": args.envoy_levy,
        "EnvoyConsider": args.envoy_consider,
        # How many units are aimed at the city plot each turn. Each MOVE_TO onto
        # an enemy city is an attack that bounces back unless it captures, so
        # this is attacks per turn — and a city heals between turns, so too few
        # attackers means a siege that never resolves.
        "AssaultWidth": args.assault_width,
        "SettlersInFlight": args.settlers_in_flight,
        # How much a rival being STRONGER than us costs in the war-target score,
        # expressed in tiles of walking per unit of score ratio. `findWarTarget` used
        # to weigh only proximity, so it declared on the runaway leader: the deepest
        # run held a war from turn 88 to 198 against a civ that grew 1 -> 10 visible
        # cities, eliminated another civ mid-war, and finished 1066 to our 203.
        "StrengthWeight": args.strength_weight,
        # Ceiling on the army target. Without one it is nCities * MilitaryPerCity —
        # 25 at five cities, never reached — and every development entry below the army
        # block in the ladder is dead code. A 203-turn game built 7 monuments, 7
        # granaries and ZERO districts, and scored 203 against 1088.
        "ArmyCap": args.army_cap,
        # How many battering rams to keep alive. They are the BREACH — walls halve melee
        # damage and the city heals between turns — and they die: the deepest run built 8
        # and issued 26 positioning orders with `siege = 0` alive through a 77-turn war.
        # A support unit has no combat strength and the city bombards it, so this buys
        # concurrency rather than survival, and it needs to be tunable to find out how
        # much concurrency is enough.
        "SiegeUnits": args.siege_units,
        # One turn in N where development outranks the army outright. A ladder POSITION
        # was not enough: combat losses hold the army below its cap for the whole war, so
        # anything below the army block never gets built. 3 gives the economy a third of
        # the decisions while the army keeps the rest.
        "DevelopEvery": args.develop_every,
        # Refuse to DECLARE on a rival more than this many times our score. The strength
        # term only biases selection, which does nothing when `met` is 1 — measured: the
        # sole met rival at 2.17x our score, declared anyway, and the empire went from 3
        # cities to 1 city and 1 unit by turn 150.
        "MaxTargetRatio": args.max_target_ratio,
        # ★ Maximum tiles from our NEAREST existing city that a new city may be
        # founded. Loyalty support comes from our own nearby population, so beyond
        # this the city cannot be held at any price: run 071729Z founded (42,17)
        # THIRTEEN tiles out and it opened at -23 loyalty a turn and was gone in
        # four. A governor is only +8, so this is the lever, not governors.
        "MaxEmpireDistance": args.max_empire_distance,
        # Two defenders a city is enough at Settler. Beyond that, production
        # spent on units that stand still is production not spent on the
        # districts and buildings that score is actually made of.
        "GarrisonPerCity": args.garrison_per_city,
        # Mirror the board into the log once a turn so CIVVIS can be the engine
        # that decides. Off by default: it is the largest emit in the mod.
        "ExportState": state_export_enabled(args),
        "ActionTransitions": getattr(args, "action_transitions", False),
        "IsolatedActionProbes": getattr(args, "isolated_action_probes", False),
        # Ask every candidate inbound API what it holds, once a turn, and emit the
        # answer. Paired with `probe_channel.py`, which writes a changing nonce into
        # each sink from outside: the channel is whichever field reports the nonce
        # back. Diagnostic only, and off by default.
        "ProbeChannels": args.probe_channels,
        # ⚠⚠ WITHOUT THIS LINE THE PROBE COULD NEVER BE TURNED ON. #1098 added
        # `probeCitizenSlots` to the mod behind `cfg.ProbeCitizens`, and nothing
        # ever put that key in the config -- so `cfg.ProbeCitizens` was nil in
        # every game and the whole function was unreachable. That is the same
        # class as a ladder entry the engine has no type for: shipped, invisible,
        # and silently never running.
        #
        # It answers the one question blocking the last untouched science lane.
        # Only 8 of 50 live campus cities carry a specialist on the Campus, and
        # 45% of all specialists sit on Commercial Hubs, because CIVVIS has never
        # issued a citizen order. The probe asks `CityManager.CanStartCommand`
        # with four candidate `PARAM_MANAGE_CITIZEN` values and emits the verdict
        # WITHOUT acting, so one game settles whether the lane is actuable.
        "ProbeCitizens": args.probe_citizens,
        # ⭐ The probe answered yes, so this is the lane it opened. A citizen is
        # moved into a Campus specialist slot only where a Library already
        # stands, at most one per city, `CanStartCommand` first and the outcome
        # emitted either way. See `fillCampusSpecialists`.
        "CampusSpecialist": args.campus_specialist,
        # A SQLite file THIS process owns, offered to the mod's `DB.Query` via
        # ATTACH. If that works it is the live inbound channel the architecture
        # needs, and it is safer than the game's own `DebugGameplay.sqlite`, which
        # the game rebuilds and holds locks on.
        "OrdersDb": args.orders_db,
        # ★ CIVVIS decides; this mod actuates. With this on, the turn publishes the
        # board and then WAITS for orders on the SQLite channel instead of running
        # the hand-written heuristics. `OrdersWaitPolls` (40) then
        # `OrdersFallbackPolls` (120) are the floor: past them the built-ins run
        # and the turn is recorded `fallback`, so a brain that is slow or answers
        # badly costs decision quality rather than progress.
        #
        # ⚠ This said `OrdersWaitTicks`, which is a key nothing reads — the only
        # other mention in the tree was the mod comment describing this one.
        # ⚠⚠ And the floor has never fired in any recorded run; it also CANNOT
        # fire once the game's Game Core thread parks, because the polls it
        # counts are driven by that thread. See the mod for the measurement.
        "CivvisDecides": args.civvis_decides,
        # The victory lane CIVVIS is assigned (`--civvis-victory`), so the
        # agent's World Congress ballot can race for its own Diplomatic Victory
        # instead of only denying a rival's (`CivvisDiploRacer`). Absent when
        # the built-ins decide.
        "VictoryLane": args.civvis_victory if args.civvis_decides else None,
        # The opted-in land-material desk already reserves upgrade cash and
        # supplies a maximum price. If EQUALIZE leaves no payment, let the
        # host evaluate one explicit cash offer within that existing budget.
        "StrategicCashCeilingBid": bool(
            args.civvis_decides and args.civvis_victory == "domination"
            and mod_gene_on(args, "land-army-asks-the-host-price")),
        # `culture-seat-allies` (src/ai/advanced/culture_seat_allies.rs): a
        # Culture seat's alliance orders reach the host. The live binary keeps
        # them only while the tag is armed; the agent's `CivvisAllianceStep`
        # takes them only with this on.
        "CultureAllies": mod_gene_on(args, "culture-seat-allies"),
        # `science-seat-allies`: the same for a Science seat.
        "ScienceAllies": mod_gene_on(args, "science-seat-allies"),
        # `friendship-asks-the-neutral`
        # (src/ai/advanced/friendship_asks_the_neutral.rs): the agent opens a
        # friendship session toward a Neutral rival too, on its own clock. The
        # planner proposes that ask only while the tag is armed.
        "FriendshipAsksNeutral": mod_gene_on(args, "friendship-asks-the-neutral"),
        # `science-seat-races-the-congress`: a Science seat's Diplomatic Victory
        # ballot runs the racer (`CivvisCongressRacer`, CivvisControlAgent.lua).
        "ScienceCongressRacer": mod_gene_on(args, "science-seat-races-the-congress"),
        # `culture-and-religion-race-the-congress`: the same racer for a
        # Culture or Religious seat (`CivvisCongressRacer`).
        "LaneCongressRacer": mod_gene_on(args, "culture-and-religion-race-the-congress"),
        # `military-alliance-shield` (src/ai/advanced/military_alliance_shield.rs):
        # its Military Alliance ask reaches the host on every lane. The live
        # binary keeps only that desk's own ask while the tag is armed.
        "MilitaryAllies": (mod_gene_on(args, "military-alliance-shield")
                           or mod_gene_on(args, "military-alliance-shield-2")),
        # `military-alliance-shield-2`: version two's other alliance kinds too.
        "ShieldAllies": mod_gene_on(args, "military-alliance-shield-2"),
        # Hand a builder to Civ 6's own automation when CIVVIS's improvement is
        # refused outright. A policy, counted as IMPROVE_AUTOMATED.
        "AutomateStuckBuilders": args.automate_stuck_builders,
        # How close a visible enemy must be before the emergency wall override
        # takes a city's queue away from CIVVIS. Damage still overrides at any
        # distance; this bounds only the "an enemy is around" half, which was
        # unbounded and fired on enemies up to fourteen tiles away.
        "EmergencyWallRadius": args.emergency_wall_radius,
        # Walk earned Great People to a legal activation plot and press Activate.
        # An actuation formality (CIVVIS banks the effect at recruit and its
        # mirror drops the walking unit); counted separately as gp_* fields.
        "GreatPeopleUse": args.great_people,
        # ⚠ Polling, not spinning. A `DB.Query` per tick pinned the game at 139% CPU
        # and starved the log flush that carries the board out, deadlocking the loop
        # on turn 2 of run civvis-20260730T110209Z. These are all counted in POLLS.
        # ⚠⚠ BOTH DEFAULT OFF: answering ENDTURN_BLOCKING_GOVERNOR_APPOINTMENT
        # segfaults the Game Core. Three runs, three maps, byte-identical faulting
        # frames at null+0x18 on the Game Core thread. Separate flags so whichever
        # mutation faults can be identified without re-running both — turning both
        # on at once is what made the envoy crash un-attributable.
        "GovernorAppoint": args.governor_appoint,
        "GovernorAssign": args.governor_assign,
        "OrdersPollTicks": args.orders_poll_ticks,
        "VSyncABTurns": vsync_ab_turns(),
        "OrdersWaitPolls": args.orders_wait_polls,
        "OrdersFallbackPolls": args.orders_fallback_polls,
        "OrdersMaxStale": args.orders_max_stale,
        # ★★★★★ ONE ORDER PER UNIT PER TURN WAS THE PRICE OF ASYNCHRONOUS
        # ACTUATION, and it is what turned every planned move-then-strike into a
        # move (7 melee attacks in 188 turns of war). With the queue on, the mod
        # keeps a unit's later orders and issues each once the earlier one has
        # settled; the brain sends the whole sequence only when the mod's `seat`
        # event says it can (`order_queue`), so an old mod keeps the old rule.
        # `OrderQueueMaxTicks` is the floor: past it the rest is refused as
        # `queue_stalled` and the turn ends. Every unit not named by CIVVIS is
        # explicitly held by the mod; the host never chooses its route.
        "OrderQueue": args.order_queue,
        "OrderQueueMaxTicks": args.order_queue_max_ticks,
        **order_queue_timing_config(args),
        # The ledger's per-strike host preview (`CombatManager.SimulateAttackInto`)
        # is one host call per strike; this switch exists so a run can be played
        # without it if the call ever proves unsafe, and so the ledger can say
        # whether it ran.
        "StrikePreview": args.strike_preview,
        # See `CivvisBoard.moveNoop` in the mod: a MOVE_TO the host accepts and
        # never walks is named and answered with a legal neighbour step in the
        # same pass. Off, the queue drops the watch in silence.
        "MoveFallback": args.move_fallback,
        # See the stalled-operation probe in the mod's queue: an opening MOVE_TO
        # the host accepted and left ACTIVE without a step (unit on its origin,
        # movement intact) is answered at the probe tick instead of the 30-tick
        # grace. The same no-op path, 22 ticks sooner. Off until the probe's
        # record shows such legs never step late.
        "StalledOperationRelease": getattr(args, "stalled_operation_release", False),
        # The engine console's debug timescale, applied by the agent through
        # AutoProfiler.RunCommand and reverted if the UI clock drifts (every
        # mod timer runs on it). Combat visualization, which the game core
        # waits on, was ~10 min of a 262-turn game (G93). Off unless set.
        "DebugTimeScale": getattr(args, "debug_timescale", None),
        # An in-game A/B of two timescales ("3,4"), alternating every
        # DebugTimeScaleABTurns turns (10); takes precedence over DebugTimeScale.
        "DebugTimeScaleAB": getattr(args, "debug_timescale_ab", None),
        "DebugTimeScaleABTurns": getattr(args, "debug_timescale_ab_turns", None) or 10,
        # The agent's orders peek interval (CivvisQueue.ordersLanded, the
        # Heartbeat's peek pulse); nil keeps the mod's 0.05 s. The peek returns
        # before any query while no board is out (`awaiting.done`), so the AI
        # phase never sees it.
        "OrdersPeekSeconds": 0.02 if getattr(args, "poll_20ms", False) else None,
        # ★★★★★ THE BOARD PLANNED MOVEMENT THE UNIT DID NOT HAVE. A MOVE_TO whose
        # host path outran the turn was queued, and the host walked the unit
        # along it at the start of the next turn before the brain could act. Now
        # every MOVE_TO is sent as this turn's leg of the host's own path, and
        # combat units that enter the turn with a queued path anyway are
        # cancelled at turn start; the seat then advertises `moves_at_turn_start`
        # and the mirror trusts the export's movement. See docs/LIVE_TACTICS.md.
        "CapMovesToReach": args.cap_moves_to_reach,
        # Keep an unambiguously co-located combat escort on the setter's actual
        # host leg, including when the planner omitted the guard's matching row.
        # The mod proves the host can make that move before it adds it; this is
        # bridge reconciliation, not a change to the Rust escort heuristic.
        "SettlerEscortCapSync": args.settler_escort_cap_sync,
        "CancelQueuedPaths": args.cancel_queued_paths,
        # ★★★★ THE PLAN IS COMPUTED ONCE, BEFORE THE HOST HAS ROLLED A DIE. With
        # `CombatFrames` ≥ 1 the mod re-exports the board once the opening
        # orders and their queue have settled on a turn that issued a strike, and
        # the brain re-plans the SAME turn on it (`frame` on the state event; a
        # unit that struck shows `attacks_remaining` 0). Default OFF until a live
        # run has been read: it is a second round trip per contact turn, with its
        # own short poll budget and no fallback. See docs/LIVE_TACTICS.md §8.
        "CombatFrames": args.combat_frames,
        "CombatFramePolls": args.combat_frame_polls,
        # ★★★★ AND THE BOARD WAS COMPUTED ONCE, BEFORE ANY UNIT HAD LOOKED. A
        # replan frame (`ReplanFrames` ≥ 1, default 2) opens after the
        # opening orders settle whenever the seat revealed ground since the
        # board went out and a unit still has movement to spend on it (or a
        # strike went out): the revealed plots cross as a `tiles` delta, the
        # board is exported again, and CIVVIS re-plans the same turn.
        # `TileDelta` sends newly revealed plots every turn and frame instead of every
        # `TileExportEvery` turns. See docs/LIVE_TACTICS.md §11.
        "ReplanFrames": args.replan_frames,
        "TileDelta": args.tile_delta,
        # How often the map crosses. 25 turns is fine for an after-the-fact mirror
        # and far too slow for a decision loop: newly explored ground is exactly
        # what changes where the army and the next city should go.
        "TileExportEvery": args.tile_export_every,
        "AnnouncementSeconds": args.announcement_seconds,
        "EraAnnouncementSeconds": args.era_announcement_seconds,
        # A diplomacy screen is a blocker. Keep its in-game timer explicit and
        # bounded so old launchers cannot silently restore a multi-second close.
        "DialogueSeconds": min(2.0, max(0.0, float(dialogue_seconds))),
        "DealSessions": (deal_sessions if deal_sessions in ("peace", "trade")
                         else bool(deal_sessions)),
        # Rivals a reload must not open a deal session with, and the last turn
        # of each hold: "5:164,1:150". Empty outside a continuation. See
        # `deal_session_quarantine` and `CivvisTrade.quarantinedUntil`.
        "DealSessionQuarantine": ",".join(
            getattr(args, "deal_session_quarantine", None) or []),
        # The shorter hold on PEACE asks to those rivals: a rival named here
        # is asked for peace again after its own last turn, while every other
        # ask keeps the hold above. Empty: a peace ask keeps that hold too.
        # See `hold_hung_rival` in civ6_civvis_climb.py and
        # `CivvisTrade.peaceQuarantinedUntil`.
        "DealSessionPeaceQuarantine": ",".join(
            getattr(args, "deal_session_peace_quarantine", None) or []),
        # A peace or alliance question put on the next tick instead of inside
        # the statement that opened its session (`CivvisTrade.askDeferred`):
        # the lost counters behind every hung rival turn after a refused
        # proposal were queued during that statement. Off unless set.
        "DealAskOnTick": bool(getattr(args, "deal_ask_on_tick", False)),
        # When a refused peace or alliance ask's counter hold runs out with the
        # refusal left on the deal screen (no refusal dialogue), decline it with
        # REJECTED and let the game close the session (`CivvisTrade.onHoldExpired`)
        # instead of a bare close: every hung rival turn after such a refusal
        # followed the bare close. Off unless set.
        "DealCounterRefuse": bool(getattr(args, "deal_counter_refuse", False)),
        # A luxury ask the rival answers REJECTED with its own price on our side
        # is proposed back once, as a Great Work or Open Borders quote is
        # (`CivvisTrade.luxuryQuote`): 140 such answers inside our ceiling were
        # walked away from in 58 Lv 8 games on 2026-11-19. Off unless set.
        "LuxuryQuoteProposals": bool(getattr(args, "luxury_quote_proposals", False)),
        # An ask we sent whose session closed unanswered is withdrawn (REJECTED,
        # open session closed, working deal cleared) when its turn hold releases,
        # before the turn ends (`CivvisTrade.withdraw`): all three such asks on
        # 2026-11-20 04:00-08:20Z hung that rival's turn. Off unless set.
        "UnansweredProposalWithdraw": bool(getattr(args, "unanswered_proposal_withdraw", False)),
        # The Diplomatic Victory ballot reads who takes the +2 from each rival's
        # Favor spent this session (GetFavorEnteringCongress - GetFavor, always
        # recorded as `wc_ballot_context.dv_prediction`); armed, a bank that
        # cannot outvote that rival casts the free vote A on it instead of a
        # token B or a losing claim (`CivvisDvJoinWinner`). Off unless set.
        "DvJoinWinner": bool(getattr(args, "dv_join_winner", False)),
        # A racer's Migration Treaty, World Ideology and Mercenary Companies
        # vote with the block predicted to carry them: the free vote with the
        # top self-voter when our claim is smaller than its block (each
        # rival's Favor spent this session), the spend-weighted government,
        # the last winning yield (`CivvisWcJoinPlurality`; the reading is
        # always recorded as `wc_ballot_context.wc_prediction`). Off unless set.
        "WcJoinPlurality": bool(getattr(args, "wc_join_plurality", False)),
        # Every regular resolution: where the review already shows the rivals'
        # cast votes, our vote moves onto the option and target they carry with
        # it (same outcome, fewest of our votes), for the point a matching vote
        # earns (`CivvisWcJoinCast`; the reading is always recorded as
        # `wc_ballot_context.wc_cast_join`). Off unless set.
        "WcJoinCast": bool(getattr(args, "wc_join_cast", False)),
        # The Diplomatic Victory resolution joins the same way (its +/-2 left
        # where it goes; `CivvisWcJoinCast` with `dv`). Off unless set.
        "DvJoinCast": bool(getattr(args, "dv_join_cast", False)),
        # A regular resolution our own target ties for the most votes buys the
        # one vote that carries it (`CivvisWcJoinCast`, `carry`). Off unless set.
        "WcCarryTie": bool(getattr(args, "wc_carry_tie", False)),
        # A regular resolution our vote would miss buys the fewest votes that
        # carry a target the ballot offers (`CivvisWcJoinCast`, `offer`).
        "WcCarryOffered": bool(getattr(args, "wc_carry_offered", False)),
        # A Science, Culture or Religious seat votes itself into every scored
        # competition while the Diplomatic victory is on, and any other seat
        # into the Aid Requests (`CivvisCongressJoin`).
        "WcJoinCompetitions": bool(getattr(args, "wc_join_competitions", False)),
        # The Diplomatic Victory resolution claims A on us with the fewest
        # votes the rivals' cast votes leave winning, when the bank pays it
        # (`CivvisWcJoinCast`, `claim`). Off unless set.
        "DvClaimCast": bool(getattr(args, "dv_claim_cast", False)),
        # In a two-major game, Military Advisory takes 5 from the rival's own
        # class, or gives 5 to ours (`CivvisWcJoinCast`, `edge`). Off unless set.
        "WcMilitaryEdge": bool(getattr(args, "wc_military_edge", False)),
        # ⚠ The victory/defeat screen is the only one that states the OUTCOME, and
        # it had no clock of its own — so it took the general announcement one,
        # which the climb sets to 0.05s so popups never sit on the map the operator
        # is comparing against CIVVIS. The result a whole run exists to produce was
        # on screen for a twentieth of a second.
        "EndGameSeconds": args.end_game_seconds,
        "StartDelayFrames": args.start_delay_frames,
        "TickFrames": args.tick_frames,
    }
    # The Create Game automation selects this from the rendered, DLC-dependent
    # list. The installed config also carries it so the requested setup remains
    # explicit in the run artefacts and any usable FrontEnd context.
    if args.leader:
        config["Leader"] = args.leader
    # A Firaxis self-play run: the mod hands our seat to the game's autoplay
    # and plays nothing (`CivvisSelfPlay`). The keys are absent from every
    # other run's configuration, not false in it.
    if firaxis_self_play(args):
        config["FiraxisSelfPlay"] = True
        config["FiraxisSelfPlayObserve"] = getattr(args, "firaxis_self_play_observe", "seat")
        # A strength test of our own Workshop mod: which seats play with it,
        # and the lineup, set as the player's own setup screen sets it.
        if getattr(args, "ai_fix_seats", None):
            config["AiFixSeats"] = args.ai_fix_seats
            if getattr(args, "ai_fix_trial", False):
                config["AiFixTrial"] = True
                if getattr(args, "ai_fix_rest", None) == "published":
                    dealt = {int(seat) for seat in args.ai_fix_seats.split(",")}
                    config["AiFixRest"] = ",".join(
                        str(seat) for seat in range(1, getattr(args, "players", None) or 6)
                        if seat not in dealt)
            if getattr(args, "ai_fix_lineup", None):
                config["GameValues"] = {**(config.get("GameValues") or {}),
                                        "CIVVIS_LINEUP": args.ai_fix_lineup}
        # A lever screen: the mod sits out and each seat holds its own levers.
        if getattr(args, "ai_fix_levers", None):
            config["AiFixLevers"] = args.ai_fix_levers
        config["Play"] = False
    return config


# Main-menu items as fractions of the *game window*, not the screen. The menu
# is laid out relative to the render target, so fractions survive a resize
# where pixels do not; measuring against the window rather than the desktop is
# what makes them survive the window being moved as well.
#
# One caveat that cost a misclick: the menu re-centres when a submenu opens, so
# these only hold when starting from a menu with no submenu showing. Clicking
# "Single Player" at its no-submenu position while a submenu is already open
# lands on "Benchmark".
MENU = {
    "single_player": (0.474, 0.455),
}

# Where the Single Player submenu sits horizontally. Its *rows* are read off
# the screen by civ6_control.vision rather than assumed: which entries it has
# depends on whether there is a save and a game to resume, so the same measured
# fraction is right in one run and a row off in the next.
SUBMENU_X = 0.528

# How many times to try the click sequence before giving up. Most failures are
# simply "the menu is not up yet" -- the logos play for minutes after the game
# core writes its mod scan -- so this is generous.
BOOTSTRAP_ATTEMPTS = 16
# How long one attempt keeps looking for a menu that has not drawn yet, and how
# often. ★ This used to be a flat `time.sleep(20.0)` after ONE failed look, and
# every game on the ladder paid it: the first attempt of every run fires while
# the logos still cover the menu ("top menu not readable (0 rows)" against a
# black window on civvis-20260819T102855Z), slept twenty seconds, then paid the
# focus/click/settle preamble again. A look is one capture and one recognizer
# pass, ~1.5 s; looking every three seconds proceeds the moment the menu is up
# and spends the same budget when it is not.
SCREEN_POLL_BUDGET_S = 20.0
# 1.5 s, not 3: a New game waits on this poll for the logos to give way to the
# menu, and every look costs ~1.5 s on top of it (operator 2026-10-13: a new
# game "should be fast").
SCREEN_POLL_S = 1.5
# ★ The FIRST top-menu attempt of every game starts while Civ VI's boot logos
# still cover the menu, and 20 s was a hair short of them. Measured over 24
# games of 2026-11-03 (`[setup-time]` in civvis-climb-logs/*-play.log): the
# poll began at +12-14 s after launch, the menu became readable at +31-41 s,
# and in 18 of 24 games attempt 1's budget ran out at +30-34 s -- seconds
# before the menu drew -- so attempt 2 re-paid the focus/click/settle
# preamble and read it ~6.3 s later (configured at 66-79 s vs 63-67 s when
# attempt 1 caught it). 40 s covers every boot seen. Later attempts keep the
# shorter budget: by then a menu that is still unreadable is more likely a
# covering dialog, which the branch after the poll recovers from.
FIRST_MENU_POLL_BUDGET_S = 40.0
# ★ And once the boot is nearly done, that first poll looks about every
# second. A look is a capture and a recognizer pass (0.8-1.4 s) and the poll
# then slept `SCREEN_POLL_S`, so the menu was read every 2.4 s and found 1.2 s
# late on average. Over 86 games of 2026-11-13 and 11-15 the label was read
# at +25.5 s in the median (p10 23.3, p90 26.4) and the poll began at +11 to
# +13 s; from `FIRST_MENU_QUICK_AFTER_S` into the poll (about +20 s after
# launch) the sleep between looks is `FIRST_MENU_QUICK_POLL_S`. The reading
# itself is unchanged (`_settled_main_menu_point`: a fading row is not a
# click), and so is every other poll.
FIRST_MENU_QUICK_AFTER_S = 8.0
FIRST_MENU_QUICK_POLL_S = 0.3


def _poll_screen(read, budget_s: float = SCREEN_POLL_BUDGET_S,
                 poll_s: float = SCREEN_POLL_S,
                 quick_after_s: float | None = None,
                 quick_poll_s: float | None = None):
    """Call ``read`` until it returns something other than None or the budget is spent.

    With ``quick_after_s`` and ``quick_poll_s`` the wait between looks drops to
    ``quick_poll_s`` once the poll has run ``quick_after_s`` (never above
    ``poll_s``); without both it is ``poll_s`` throughout, as before.
    """
    started = time.monotonic()
    deadline = started + budget_s
    quick = (quick_after_s is not None and quick_poll_s is not None
             and 0 <= quick_poll_s < poll_s)
    result = read()
    while result is None and time.monotonic() < deadline:
        if quick and time.monotonic() - started >= quick_after_s:
            time.sleep(quick_poll_s)
        else:
            time.sleep(poll_s)
        result = read()
    return result
# How many extra startup budgets the whole bootstrap may spend on a screen that
# shows no main menu, i.e. a map that is genuinely still generating. Five at the
# 120 s default is ten minutes of patience for the slowest observed load, shared
# across every attempt rather than granted to each one.
LOADING_PATIENCE = 5

# The Create Game screen. Unlike the main menu this layout is fixed: the same
# controls in the same order every time, so these are measured once and hold.
# It is also the only route that sets difficulty *before* the game exists.
# Configuring afterwards was tried and does not work -- every menu path calls
# GameConfiguration.SetToDefaults() on entry, and reconfiguring from inside a
# running game and hosting again either loses the mod, loses the turn limit, or
# takes the application down.
START_GAME = (0.500, 0.978)
# The post-host leader introduction is a separate, verified screen.  Its
# button is stable in the half-height game window used by the live harness,
# but it must only be aimed at after the requested leader is read back from
# the screenshot; otherwise this becomes the same blind click the setup gate
# was written to prevent.
LEADER_INTRO_BEGIN = (0.394, 0.801)
# Measured in the required half-height window. 0.144 lands above the rendered
# button there, so a failed setup stayed open and the next main-menu click hit
# Choose Map Type instead.
BACK = (0.730, 0.174)
SETUP_X = 0.500
# The Start Game button sits at the very bottom of the Create Game panel,
# around 0.99 of window height — BELOW the general menu crop band (0.22..0.72),
# so the enlarged-crop recovery pass never covered it. Its label is also too
# small for a full-desktop read to hold: on 2026-08-13 Vision returned it on
# one attempt in the morning and then missed it on ~50 consecutive attempts
# all afternoon, on screenshots a human cannot tell apart, and every game
# refused to launch. The same screenshots read "Start Game" at confidence 1
# once this strip is cropped and enlarged. Left/top/right/bottom, as fractions
# of the game window.
START_GAME_STRIP = (0.25, 0.86, 0.80, 1.0)
# The saved-game action button occupies the same bottom edge, but only the
# left-hand button is Load Game (Delete sits beside it).  The live t181
# recovery on 2026-08-24 proved the failure mode: the full-screen pass and the
# general 0.22..0.72 menu crop both missed a plainly rendered Load Game label,
# so the harness closed a recoverable leading game.  Restrict the enlarged
# pass to the lower-left controls; the label still has to be read before any
# click is licensed.
LOAD_GAME_ACTION_STRIP = (0.25, 0.86, 0.55, 1.0)

# The civilization control is one fixed Firaxis setup row above difficulty.
# Expressing that relationship keeps it aligned when a different window height
# changes the normalized coordinate (measured at 0.277 on 1474x949 and 0.294 on
# the taller full-screen setup).
LEADER_PICKER_OFFSET = 0.056
# ⚠ RETUNED 2026-08-03 when scrolling started working at all — see
# `macos_input.scroll`, which was emitting line-unit events Civilization VI
# ignores. These are wheel NOTCHES now, and they are measured, not guessed:
#
#   20 notches up      returns the list to `Random Leader` from anywhere in it
#    2 notches down    advances ~10 rows against ~10 visible: page by page
#    3 notches down    advances ~11 against 10 visible: it SKIPS rows
#
# At 2 the sweep saw 73 distinct rows in 6 steps — the whole installed roster —
# and found Trajan. `STEPS` stays generous because overshooting the bottom costs
# one wasted screenshot and undershooting costs the run.
LEADER_SCROLL_STEPS = 40
LEADER_SCROLL_RESET = 20
LEADER_SCROLL_AMOUNT = -2
# Where the picker found the requested leader last game, kept beside the run
# directories so every game on a seat shares it. The roster resets to Random
# Leader on every new game, so the picker is walked every time; walking the
# wheel to the remembered step without photographing each stop saves one
# capture and one recognizer pass per step (~1.5 s each; Trajan sat at step 4
# on civvis-20260819T102855Z). A miss inside the window below resets the
# wheel and walks the whole roster exactly as before, so a roster that grew
# costs three looks, not a lost game.
LEADER_HINT_FILE = "leader-picker-hint.json"
LEADER_HINT_WINDOW = 3
# ScreenCaptureKit can yield an empty frame while macOS's recording-status
# service is busy, even though the same setup panel is still present.  A
# readable dropdown is a precondition for every click below, so treat a missed
# picker frame as an unreadable poll rather than as proof that the click failed.
# Four bounded looks give a recording host time to recover without turning a
# transient capture miss into a whole failed game launch.
LEADER_PICKER_OPEN_ATTEMPTS = 4
# ★ A LEADER THAT CANNOT BE VERIFIED ENDS THE LAUNCH AFTER TWO SETUP ROUNDS.
# civvis-20261118T055028Z asked for LEADER_ELEANOR_FRANCE. The field showed her
# from the first frame and the read-back could not name her (see
# `_leader_field_labels`), so every setup round failed the same way: thirteen
# rounds in 5.5 minutes, no game, until the lane was restarted by hand. The
# rounds were identical; the first failed at +38 s of that launch and the
# second at +58 s. A seat that draws its leader per game draws again after a
# launch that reached no board, so the second failed round ends this one:
# `bootstrap_game` records the fault on `args.setup_fault`, the summary's
# `reason` is `LEADER_UNVERIFIED_REASON`, and the process exits
# `EXIT_LEADER_UNVERIFIED` (5 stays "could not start a game from the main
# menu" for every other cause). Only the leader is bounded here: any other
# setup row that will not verify goes round the same back-out loop and still
# has all of `BOOTSTRAP_ATTEMPTS`.
LEADER_UNVERIFIED_ROUNDS = 2
LEADER_UNVERIFIED_REASON = "leader_unverified"
EXIT_LEADER_UNVERIFIED = 7
# Vision can return one rendered line in pieces. A label is rebuilt from at
# most this many neighbours, no further apart than this many line heights:
# the Create Game description panel starts 57 pt right of the leader field's
# text (8.5 line heights on the 864x542 frame), so it can never join a label.
LEADER_LABEL_MAX_PIECES = 3
LEADER_LABEL_MAX_GAP_LINES = 3.0

# Each dropdown's closed box, as a fraction of window height.
DROPDOWN = {
    # The Create Game panel reflows in the required 756x480 quadrant. These
    # are the observed value-row centers in that window; the old tall-window
    # ratios landed 5-10 pixels above each closed control.
    "difficulty": 0.3520,
    "speed": 0.4040,
    "map_type": 0.4600,
    "map_size": 0.5150,
}
# An open dropdown lists its options directly below the box: the first option
# sits a fixed distance under it and the rest step evenly. Measured on the
# difficulty, speed and map-size lists, which all agree.
OPTION_FIRST = 0.02174
OPTION_STEP = 0.018637

# Option order within each list, as the game presents it.
OPTIONS = {
    "difficulty": ["DIFFICULTY_SETTLER", "DIFFICULTY_CHIEFTAIN", "DIFFICULTY_WARLORD",
                   "DIFFICULTY_PRINCE", "DIFFICULTY_KING", "DIFFICULTY_EMPEROR",
                   "DIFFICULTY_IMMORTAL", "DIFFICULTY_DEITY"],
    "speed": ["GAMESPEED_ONLINE", "GAMESPEED_QUICK", "GAMESPEED_STANDARD",
              "GAMESPEED_EPIC", "GAMESPEED_MARATHON"],
    "map_size": ["MAPSIZE_DUEL", "MAPSIZE_TINY", "MAPSIZE_SMALL",
                 "MAPSIZE_STANDARD", "MAPSIZE_LARGE", "MAPSIZE_HUGE"],
    # ⚠ THIS IS A MEMBERSHIP SET, NOT A CLICK ORDER. Nothing indexes it.
    #
    # Setting the map through config does NOT work: `CivvisControlSetup.lua` never
    # runs because the FrontEnd context does not load on this install, so
    # `MapScript` is ignored and a game plays whatever the panel says. That matters
    # more than it sounds: on Continents a seat can start ALONE. Run
    # settler-20260730T045551Z reached turn 118 with `met = 0` after 415 explore
    # orders, and first contact came at turn 130 — far too late for domination,
    # which needs three capitals.
    #
    # This list once carried a guessed row order, because the dropdown was clicked
    # by index: the scripted maps from the shipped `Maps` table sorted by SortIndex
    # (Continents 10, Fractal 20, InlandSea 25, Island_Plates 30, Lakes 35,
    # Pangaea 40, ...), assuming fixed-size static maps are filtered out at Tiny.
    # Clicking a guessed index broke setup outright and was reverted. `set_dropdown`
    # no longer needs one: `_observed_label_point` finds the option by its rendered
    # TEXT and `_setup_current_value` reads the choice back off the closed box, so
    # these entries are only the values a row may legally hold and the count of
    # rows an open list covers (`option_strip`). Reordering them changes nothing;
    # removing one makes that map unselectable and unreadable.
    #
    # The `seat` event reports the script the game ACTUALLY generated, so a miss is
    # caught on the first run rather than silently played for hours — which is
    # exactly how "we have been asking for Pangaea and playing Continents"
    # survived this long.
    "map_type": ["Continents.lua", "Fractal.lua", "InlandSea.lua",
                 "Island_Plates.lua", "Lakes.lua", "Pangaea.lua",
                 "Seven_Seas.lua", "Shuffle.lua", "Small_Continents.lua",
                 "Terra.lua"],
}

# A rendered dropdown can still be finishing the previous selection's UI
# transition.  On a loaded host, the next row then accepts hover (and shows its
# tooltip) while dropping the first click.  Re-observe before retrying: if that
# click took late, the requested option is now visible and can be selected;
# otherwise the same OCR-proved current row is safe to click again.  These are
# retry delays, not guessed option positions.
DROPDOWN_RETRY_DELAYS = (0.0, 2.0, 4.0)


HOST_PROBE_TIMEOUT_S = macos_window.HOST_PROBE_TIMEOUT_S


def game_window() -> tuple[int, int, int, int] | None:
    """Compatibility boundary for the process-specific macOS probe."""
    return macos_window.game_window(GAME_PROCESS)


#: Window probes in a row (about 22 s apart) that must find the game on screen
#: and invisible to System Events before setup names the host fault and stops.
#: A healthy setup has waited for its window at most three times (the game
#: opening on another Space). Each of those waits had System Events answering,
#: so none of them counts here.
UNSEEN_WINDOW_STRIKES = 3


#: The stdout of the game this process launched, set at the launch. The host
#: fault's second signature is read from it (`view_bridge_fault`). None for a
#: game someone else started.
GAME_STDOUT_LOG: Path | None = None

#: `com.apple.view-bridge ... Connection interrupted` lines in the game's own
#: stdout from which the host fault is named. The faulted game writes one about
#: every ten seconds from its first second; a healthy one writes none (0 lines
#: in 122 played runs of 2026-11-12/13, against 40 and 21 in the two launches
#: of the 11-13 episode that never drew a window).
VIEW_BRIDGE_FAULT_LINES = 3


def view_bridge_fault(log: Path | None = None) -> str | None:
    """The host fault as the game's own log shows it, or None.

    The 11-04 detector needs System Events' probe to FAIL. On 2026-11-09 and
    again on 11-13 System Events answered, with no window, for as long as the
    fault lasted, so nothing struck: 11-13 spent two launches of seven minutes
    each with no event written and no marker. What every episode has had
    (09-27, 10-16, 10-27, 11-04, 11-09, 11-13) is this line in Civ VI's stdout
    from the first second.
    """
    log = GAME_STDOUT_LOG if log is None else log
    if log is None:
        return None
    try:
        with open(log, errors="replace") as handle:
            lines = sum(1 for line in handle
                        if "com.apple.view-bridge" in line and "Connection interrupted" in line)
    except OSError:
        return None
    if lines < VIEW_BRIDGE_FAULT_LINES:
        return None
    return (f"Civ VI's own log has {lines} 'com.apple.view-bridge: Connection interrupted' "
            "errors since it launched (a healthy game logs none) and System Events "
            "counts no game window")


def unseen_game_window() -> str | None:
    """Evidence that the game is on screen but System Events cannot see it.

    Call it right after `game_window` returned None. A FAILED System Events
    probe with the window on screen counts. An answer with no window in it is
    the ordinary "not drawn yet" or "on another Space" and is not evidence by
    itself; it is when the game's own log shows the fault
    (`view_bridge_fault`). See `host_health`.
    """
    error = macos_window.window_probe_error()
    if error is None:
        return view_bridge_fault()
    windows = macos_window.cg_windows(env.game_pids())
    if not windows:
        return None
    x, y, width, height = max(windows, key=lambda bounds: bounds[2] * bounds[3])
    return (f"Civ VI's {width}x{height} window is on screen at ({x}, {y}) but System "
            f"Events cannot see the game: {error}")


def note_unseen_game_window(strikes: int, tag: str | None) -> int:
    """Count a None from `game_window`. Returns the new strike count.

    At `UNSEEN_WINDOW_STRIKES` the host fault is recorded and `-1` is returned:
    the setup must stop, because no number of further probes will see the game.
    """
    evidence = unseen_game_window()
    if evidence is None:
        return 0
    strikes += 1
    print(f"[host] {evidence} ({strikes}/{UNSEEN_WINDOW_STRIKES})", flush=True)
    if strikes < UNSEEN_WINDOW_STRIKES:
        return strikes
    recorded = host_health.record(evidence, tag=tag)
    print(f"[host] THIS HOST NEEDS AN OPERATOR: {recorded['remedy']}. The lane holds "
          f"until then ({host_health.MARKER})", file=sys.stderr, flush=True)
    return -1


def screen_locked() -> bool:
    return macos_window.screen_locked()


def wait_for_unlocked_session(poll_s: float = 2.0) -> None:
    return macos_window.wait_for_unlocked_session(
        is_locked=screen_locked, poll_s=poll_s)


# Which half of the screen the game gets. Set from --window-side/--window-frac
# in main; module-level so the focus helpers do not need threading through every
# call site.
GAME_SIDE = "left"
GAME_FRACTION = 0.5
GAME_VFRACTION = 1.0
#: Set once the seat holds a configured game. Until then the game keeps the
#: computed setup quadrant: the setup screen's readers (the game-mode boxes,
#: the Create Game panel) are calibrated to it, and two setups at the
#: operator's 902x611 frame could not verify the game modes off (2026-10-14).
GAME_CONFIGURED = False


def desktop_size() -> tuple[int, int] | None:
    """Return the macOS host display measurement for launcher callers."""
    return macos_window.desktop_size()


def place_game(side: str = "left", fraction: float = 0.5,
               vfraction: float = 1.0) -> None:
    """Park the process-specific game window without duplicating host logic.

    Once the game is configured (`GAME_CONFIGURED`), the standard upper-left
    placement (side "left", a partial height) uses the operator's saved
    upper-left frame when one exists for this screen (operator 2026-10-14: the
    current window sizes are the defaults); see `window_layout`. Setup and any
    other request keep the fraction arithmetic.
    """
    frame = None
    if GAME_CONFIGURED and side == "left" and vfraction < 1.0:
        size = desktop_size()
        frame = window_layout.frame_for("upper-left", size) if size else None
    return macos_window.place_game(
        GAME_PROCESS,
        side,
        fraction,
        vfraction,
        get_desktop_size=desktop_size,
        get_game_window=game_window,
        frame=frame,
    )


def focus_game(side: str = "left", fraction: float = 0.5) -> None:
    del side, fraction  # kept for call-site compatibility
    return macos_window.focus_game(GAME_PROCESS)


#: Logged on transitions only, so a person working beside the game does not
#: fill the play log with one line per poll.
_SHARED_DESKTOP_STATE: dict = {"deferring": False, "front_other_at": None}
#: How long focus upkeep takes "another app is in front" as still true
#: before it asks again (see `maintain_game_focus`).
FOCUS_FRONT_SECONDS = 5.0


def shared_desktop_in_use(front_max_age: float = 0.0) -> bool:
    """Optional GUI recovery must leave other apps in front while a person is here.

    Two ways the desktop counts as shared, and the harness keeps its hands off
    in either:

    * **someone is using the Mac** -- `operator_presence.operator_active()`
      reads macOS's own idle clock (minus the harness's synthetic events) and
      says so for `DEFAULT_THRESHOLD_SECONDS` after their last keystroke or
      pointer move. This is the default and needs nothing from the operator:
      they sit down, the game stops raising itself and clicking; they walk
      away, upkeep resumes on its own.
    * **`~/.civvis-shared-desktop` exists** -- the standing manual override,
      for a host where the game must never take the front even unattended.

    In shared mode a Civ VI that is already frontmost is still fair game: the
    person put it there. Anything else in front is theirs.

    ``front_max_age`` lets a caller that asks on a timer reuse the last
    "another app is in front" answer for that many seconds. Only that answer
    is ever reused, never "Civ VI is in front": a stale reading can then only
    keep the harness's hands off a little longer, not raise the game over
    someone. The marker and the idle clock are read every time, so removing
    the marker, or the person leaving, still takes effect at once.
    """
    active = operator_presence.operator_active()
    marker = (Path.home() / ".civvis-shared-desktop").exists()
    if active != _SHARED_DESKTOP_STATE["deferring"]:
        _SHARED_DESKTOP_STATE["deferring"] = active
        print("[desktop] a person is using the Mac; leaving the front alone"
              if active else
              "[desktop] the Mac has been idle; resuming game upkeep", flush=True)
    if not (active or marker):
        _SHARED_DESKTOP_STATE["front_other_at"] = None
        return False
    now = time.monotonic()
    seen = _SHARED_DESKTOP_STATE.get("front_other_at")
    if front_max_age > 0 and seen is not None and 0 <= now - seen < front_max_age:
        return True
    try:
        other = not popup_clear.frontmost().startswith("Civ6")
    except (OSError, subprocess.SubprocessError):
        # An unreadable foreground is not permission to take the keyboard.
        other = True
    _SHARED_DESKTOP_STATE["front_other_at"] = now if other else None
    return other


def maintain_game_focus(interval: float, last_focus: float, *,
                        place: bool = False) -> float:
    """Periodic upkeep only; explicit setup/recovery can still use the GUI.

    Upkeep defers automatically while a person is using the Mac -- see
    `shared_desktop_in_use` -- and resumes once the machine has been idle.
    ~/.civvis-shared-desktop is the standing manual override on top of that.
    Background progress also depends on Civ VI's own ThrottleWhileInactive
    setting; this switch cannot change engine behavior.

    ★ A DEFERRED UPKEEP ASKS AGAIN ON THE NEXT PASS, AND THE ASK IS A PROCESS.
    Deferring returns the old stamp, so while another app stays in front the
    question "which app is in front?" was put on every 0.25 s pass of the
    watch, each time as a 0.25 s `osascript`. Measured 2026-11-15 on a live
    game with the mirror page in front (`civvis-20261115T124823Z`): 2.20
    launches a second from this line, half of the 4.4 on the host, and for
    each one the harness relayed no board to the decider (the receipt stamps
    of `events.jsonl` carry the 0.45 s rhythm). So the answer "another app
    is in front" stands for `FOCUS_FRONT_SECONDS`; upkeep that could resume
    resumes at most that much later.
    """
    now = time.monotonic()
    if interval <= 0 or now - last_focus < interval:
        return last_focus
    if shared_desktop_in_use(front_max_age=FOCUS_FRONT_SECONDS) or screen_locked():
        return last_focus
    focus_game()
    if place:
        place_game(GAME_SIDE, GAME_FRACTION, GAME_VFRACTION)
    return now


def ensure_game_frontmost(timeout_s: float = 1.5) -> bool:
    """Raise Civilization VI and see it in front before a click aimed at it.

    ★ A click on a background window only activates it. Live 2026-10-13
    (civvis-20261013T220550Z, a New game while the operator typed in a
    Terminal): setup focused the game once per attempt, then spent 5-20 s
    reading the screen, and by the click Terminal was in front again; five
    attempts' Single Player and Create Game clicks did nothing, 4 m 20 s to
    turn 1 against a ~50 s norm. So every click checks first, here.
    """
    def in_front() -> bool:
        try:
            return popup_clear.frontmost().startswith("Civ6")
        except (OSError, subprocess.SubprocessError):
            return False
    if in_front():
        return True
    focus_game()
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        time.sleep(0.1)
        if in_front():
            # ★ RAISED IS NOT YET CLICKABLE: Aspyr's window drops the first
            # click after it is brought forward. Live 22:36Z 10-13
            # (civvis-20261013T223558Z, the operator typing again): every
            # setup click needed a raise, and Create Game clicked straight
            # after it left the main menu up — four attempts, 179 s. That
            # click goes to the title bar, which is inert on every screen.
            bounds = game_window()
            if bounds is not None:
                x, y, w, _ = bounds
                macos_window.click_at(int(x + w / 2), int(y + 10))
                time.sleep(0.3)
            return True
    print("[focus] Civilization VI is not in front; this click may only "
          "activate it", flush=True)
    return False


def click_at(px: int, py: int) -> None:
    ensure_game_frontmost()
    return macos_window.click_at(px, py)


def place_window_as_it_appears(game_process, stop: threading.Event,
                               timeout_s: float = 30.0,
                               poll_s: float = 0.15) -> threading.Thread:
    """Put the game in its corner the moment its window exists.

    Operator 2026-10-13: "have the new game load immediately in the upper
    left too, rather than full screen for a bit". Aspyr opens a window the
    size of the render — the whole screen — about 2.5 s after launch, and the
    one placement used to come at `menu_reached`, 4-6 s in, so a full-screen
    "Loading, please wait..." covered the CIVVIS page for seconds. This
    watches from the launch and places the window as soon as it is there,
    and again if the game resizes it, until `stop` is set at the main menu
    (whose own placement stays the final word). A game that exits ends it.
    """
    def watch() -> None:
        deadline = time.monotonic() + timeout_s
        placed = 0
        while not stop.is_set() and time.monotonic() < deadline:
            if game_process is not None and game_process.poll() is not None:
                return
            if game_window() is not None:
                place_game(GAME_SIDE, GAME_FRACTION, GAME_VFRACTION)
                if placed == 0:
                    setup_mark("window_placed")
                placed += 1
            stop.wait(poll_s)
    thread = threading.Thread(target=watch, name="place-window", daemon=True)
    thread.start()
    return thread


def park_setup_pointer(bounds: tuple[int, int, int, int]) -> None:
    return macos_window.park_setup_pointer(bounds)


def click_menu(item: str, bounds: tuple[int, int, int, int]) -> None:
    x, y, w, h = bounds
    fx, fy = MENU[item]
    # Exactly once. A second click on the same entry closes the submenu the
    # first one opened, which reads as "the click did nothing" and then sends
    # the follow-up click, aimed at the submenu, into whatever main-menu row
    # sits at that height. That cost four failed bootstrap attempts.
    click_at(int(x + w * fx), int(y + h * fy))


SHOT_BACKOFF_SECONDS = macos_window.SHOT_BACKOFF_SECONDS
CAPTURE_ACCESS_POLL_SECONDS = macos_window.CAPTURE_ACCESS_POLL_SECONDS
SETUP_SCREENSHOT_ATTEMPTS = macos_window.SETUP_SCREENSHOT_ATTEMPTS


def wait_for_safe_screen_capture(poll_s: float = CAPTURE_ACCESS_POLL_SECONDS) -> None:
    return macos_window.wait_for_safe_screen_capture(poll_s)


def screenshot(path: Path, *, attempts: int | None = None) -> bool:
    return macos_window.screenshot(
        path, attempts=attempts, get_desktop_size=desktop_size)


def option_strip(bounds: tuple[int, int, int, int], name: str) -> tuple[int, int, int, int]:
    """The screen rectangle an open list covers, in physical pixels.

    Physical, not logical: `screencapture` works in device pixels and this Mac is
    2x, so a rectangle in points addresses a quarter of the intended area.
    """
    x, y, w, h = bounds
    box = DROPDOWN[name]
    # ⚠ Narrow, and only as tall as THIS list. A strip the full width of the window
    # is 90% background: the list is about a tenth of it across, so an open list
    # moved only ~5% of the rectangle and read as closed. Measured against a real
    # open map-size list before this was tightened.
    rows = len(OPTIONS[name])
    top = y + h * (box + OPTION_FIRST * 0.5)
    bottom = y + h * (box + OPTION_FIRST + (rows - 1) * OPTION_STEP)
    left = x + w * (SETUP_X - 0.08)
    right = x + w * (SETUP_X + 0.08)
    return (int(left * 2), int(top * 2), int(right * 2), int(bottom * 2))


def _setup_option_label(value: str) -> str:
    """Return the English value Firaxis renders in a setup dropdown."""
    label = value.removesuffix(".lua")
    for prefix in ("DIFFICULTY_", "GAMESPEED_", "MAPSIZE_"):
        label = label.removeprefix(prefix)
    return label.replace("_", " ").title()


# The heading Civilization VI renders directly above each setup dropdown.  These
# are what a row is identified BY; see `_setup_current_value`.
SETUP_HEADINGS = {
    "difficulty": "Choose Game Difficulty",
    "speed": "Choose Game Speed",
    "map_type": "Choose Map Type",
    "map_size": "Choose Map Size",
}

# Top-to-bottom order of the rows in the Create Game panel.  Used to place a heading
# an open dropdown is covering; see `_setup_rows`.
SETUP_ROW_ORDER = ["difficulty", "speed", "map_type", "map_size"]

# Fallback only, for a panel whose headings did not survive OCR.  ⚠ These bands
# OVERLAP each other and cannot separate the rows on their own -- that is the whole
# reason they are no longer the primary mechanism.
SETUP_BANDS = {
    "difficulty": (0.20, 0.38),
    "speed": (0.24, 0.44),
    "map_type": (0.28, 0.50),
    "map_size": (0.34, 0.56),
}

# The values occupy the narrow central setup column.  Rejects an identical word from
# the news artwork or another desktop window.
SETUP_COLUMN = (0.38, 0.62)


def _setup_rows(observations: list[dict], bounds: tuple[int, int, int, int],
                screen: tuple[int, int]) -> dict[str, int]:
    """Screen y of each setup heading that is legible in this shot."""
    screen_w, screen_h = screen
    x, y, w, h = bounds
    rows: dict[str, int] = {}
    for observation in observations:
        text = str(observation.get("text", ""))
        for name, heading in SETUP_HEADINGS.items():
            if name in rows or not _menu_label_matches(text, heading):
                continue
            point = _observation_point(observation)
            if point is None:
                continue
            px, py = int(point[0] * screen_w), int(point[1] * screen_h)
            if x <= px <= x + w and y <= py <= y + h:
                rows[name] = py
    return _with_covered_headings(rows)


def _with_covered_headings(rows: dict[str, int]) -> dict[str, int]:
    """Place the headings an open dropdown is sitting on top of.

    An open list covers the rows beneath it, so a shot taken while one is down reads
    only the headings above it -- on a live map-size list, `Choose Map Type` and
    `Choose Map Size` both vanished and only difficulty and speed came back.  Without
    this the reader would fall through to the overlapping bands, which is exactly the
    mechanism that read the speed row as the map size in the first place.

    The panel is a fixed, evenly spaced column, so a covered heading is not a guess:
    fit a line through the ones that ARE legible against their row index and read off
    the missing one.  Measured on `civvis-20260802T131519Z`, difficulty=205 and
    speed=234 give a pitch of 29, predicting map_size (two rows below speed) at 292 --
    which is where it actually is when nothing covers it.

    Needs two legible headings to establish a pitch; with fewer, the caller keeps its
    band fallback rather than inventing a scale from one point.
    """
    known = [(SETUP_ROW_ORDER.index(name), py)
             for name, py in rows.items() if name in SETUP_ROW_ORDER]
    if len(known) < 2 or len(known) == len(SETUP_ROW_ORDER):
        return rows
    known.sort()
    first, last = known[0], known[-1]
    span = last[0] - first[0]
    if span <= 0:
        return rows
    pitch = (last[1] - first[1]) / span
    if pitch <= 0:
        # Rows must descend down the screen.  Anything else means these are not the
        # panel's headings, and extrapolating from them would be worse than nothing.
        return rows
    filled = dict(rows)
    for index, name in enumerate(SETUP_ROW_ORDER):
        if name not in filled:
            filled[name] = int(round(first[1] + (index - first[0]) * pitch))
    return filled


# ★ ONE RECOGNIZER PASS PER SCREENSHOT. Each setup reader ran the native OCR on
# the shot it was handed, and `configure_and_start` hands the SAME shot to every
# row it reads before anything is clicked, so the second and later reads of a
# shot must cost nothing. A pass is ~0.8 s on this host (measured 2026-08-24,
# 2880x1864 capture, 107 observations) and the setup screen was paying six of
# them on rows it had already read. Keyed on the file's identity AND its stamp:
# `dropdown-speed-closed.png` is reused across attempts, and a fresh capture
# under the same name must be read afresh.
_OCR_CACHE: dict[tuple, list[dict]] = {}
_OCR_CACHE_LIMIT = 64


def _shot_key(path: Path, *extra: object) -> tuple | None:
    try:
        stat = path.stat()
    except OSError:
        return None
    return (str(path), stat.st_mtime_ns, stat.st_size, *extra)


def _ocr_cached(key: tuple | None) -> list[dict] | None:
    if key is None:
        return None
    hit = _OCR_CACHE.get(key)
    return None if hit is None else [dict(observation) for observation in hit]


def _ocr_remember(key: tuple | None, observations: list[dict]) -> None:
    if key is None:
        return
    if len(_OCR_CACHE) >= _OCR_CACHE_LIMIT:
        _OCR_CACHE.clear()
    _OCR_CACHE[key] = [dict(observation) for observation in observations]


#: Points of desktop kept around the game window when only the window is read.
WINDOW_OCR_MARGIN = 8


def _recognize_window(path: Path, bounds: tuple[int, int, int, int]) -> list[dict]:
    """Read only the game window of a desktop capture, in full-capture coordinates.

    ★ HALF THE TIME, AND THE TEXT IS THE SAME TEXT. A setup capture is the whole
    3456x2234 desktop -- the CIVVIS page, terminals, the menu bar -- and Vision
    reads all ~140 lines of it (1.12 s a read on 24 captures of 2026-10-04's
    starts) for callers that keep only what lies inside ``bounds``. The window
    alone reads in 0.55 s, and reads it better: "Exit to Desktop" for "Fyit to
    Deckton", "CHOOSE GAME SPEED" for "CHOOSE (TAME SPARI". Boxes are mapped
    back to the full capture, so every caller's coordinates are unchanged.
    Anything unreadable falls back to the full capture.
    """
    try:
        from PIL import Image

        screen = desktop_size()
        image = Image.open(path)
        width, height = image.size
        if screen is None or width <= 0 or height <= 0:
            return macos_ocr.recognize(path)
        sx, sy = width / screen[0], height / screen[1]
        x, y, w, h = bounds
        m = WINDOW_OCR_MARGIN
        x0, y0 = max(0, int((x - m) * sx)), max(0, int((y - m) * sy))
        x1, y1 = min(width, int((x + w + m) * sx)), min(height, int((y + h + m) * sy))
        if x1 - x0 < 64 or y1 - y0 < 64:
            return macos_ocr.recognize(path)
        handle, crop_name = tempfile.mkstemp(suffix=".png", prefix="civvis-window-ocr-")
        os.close(handle)
        crop = Path(crop_name)
        try:
            image.crop((x0, y0, x1, y1)).save(crop)
            observations = macos_ocr.recognize(crop)
        finally:
            crop.unlink(missing_ok=True)
    except (ImportError, OSError, ValueError):
        # No Pillow (CI), or an unreadable image: read the whole capture.
        return macos_ocr.recognize(path)
    cw, ch = x1 - x0, y1 - y0
    mapped = []
    for observation in observations:
        try:
            item = dict(observation)
            item["x"] = (float(observation["x"]) * cw + x0) / width
            item["y"] = (float(observation["y"]) * ch + y0) / height
            item["width"] = float(observation["width"]) * cw / width
            item["height"] = float(observation["height"]) * ch / height
        except (KeyError, TypeError, ValueError):
            continue
        mapped.append(item)
    return mapped


def recognize_once(path: Path,
                   bounds: tuple[int, int, int, int] | None = None) -> list[dict]:
    """`macos_ocr.recognize`, paid once per distinct capture.

    With ``bounds`` (the game window, in points) only the window is read; see
    `_recognize_window`. The two reads are cached apart.

    A zero-dimensioned native OCR frame is an ordinary unreadable poll, not a
    reason to end setup: every caller already treats no observations as a
    retryable read failure.  Cache that empty read for this exact capture so
    several setup fields cannot each spend another native OCR pass on the same
    broken frame.  A missing file is still not cached, so its I/O error
    surfaces exactly as it did; the copy returned is the caller's to extend.
    """
    key = _shot_key(path) if bounds is None else _shot_key(path, "window", tuple(bounds))
    hit = _ocr_cached(key)
    if hit is not None:
        return hit
    try:
        observations = (macos_ocr.recognize(path) if bounds is None
                        else _recognize_window(path, bounds))
    except macos_ocr.OCRUnavailable as error:
        print(f"[ocr] capture {path.name} is unreadable ({error}); treating this read as empty",
              flush=True)
        observations = []
    _ocr_remember(key, observations)
    return [dict(observation) for observation in observations]


def _setup_current_value(path: Path, bounds: tuple[int, int, int, int],
                         name: str) -> tuple[str, tuple[int, int]] | None:
    """Read a closed setup dropdown's value and exact screen position.

    ★★★★★ THE ROW IS IDENTIFIED BY ITS HEADING, NOT BY WHERE IT SITS.

    This used to pick the first option-shaped word inside a fixed vertical band, and
    the bands OVERLAP -- `map_size` spanned 0.34-0.56 while `speed` spanned
    0.24-0.44.  That is only survivable while no value is legal for two rows, and
    "Standard" is legal for both.  Measured on a live Create Game screen
    (`civvis-20260802T131519Z`, game window 864x528 logical points), three matches
    fell inside the map-size band at once:

        Standard    ry=0.377   <- the GAME SPEED row, and the one that won
        Continents  ry=0.432   <- the MAP TYPE row, skipped: not a map size
        Small       ry=0.487   <- the actual MAP SIZE row, never reached

    So `map_size` read `MAPSIZE_STANDARD` off a screen that plainly said Small.
    `set_dropdown` then clicked the speed row to "fix" it, never read Small back, and
    gave up with "refusing to start an unverified game" -- on a game that was already
    configured exactly as asked.  Every attempt in every batch on 2026-08-02 died
    this way: 0 games from 4 ledger rows, while the ledger's own screenshots show a
    correct panel.  ⚠ The instrument was wrong; the game was right.  A wider band or
    a nudged constant would have moved the collision, not removed it.

    Firaxis renders a heading directly above each dropdown, so a row can be named
    instead of located: find "Choose Map Size", then take the option between it and
    whichever heading comes next.  That survives the panel reflowing, the window
    being resized, and two rows sharing a value -- none of which a constant can.
    """
    screen = desktop_size()
    if screen is None:
        return None
    screen_w, screen_h = screen
    x, y, w, h = bounds
    allowed = {
        _normalized_label(_setup_option_label(option)): option
        for option in OPTIONS[name]
    }
    observations = recognize_once(path, bounds)
    observations.extend(_menu_crop_ocr(path, bounds))

    left, right = SETUP_COLUMN
    candidates: list[tuple[int, str, tuple[int, int]]] = []
    for observation in observations:
        option = allowed.get(_observed_menu_label(str(observation.get("text", ""))))
        if option is None:
            continue
        point = _observation_point(observation)
        if point is None:
            continue
        px, py = int(point[0] * screen_w), int(point[1] * screen_h)
        if not left <= (px - x) / w <= right:
            continue
        candidates.append((py, option, (px, py)))
    if not candidates:
        return None
    candidates.sort()

    rows = _setup_rows(observations, bounds, screen)
    heading_y = rows.get(name)
    if heading_y is not None:
        # The row owns the strip between its own heading and the next one down.
        below = [row_y for row_y in rows.values() if row_y > heading_y]
        limit = min(below) if below else None
        for py, option, point in candidates:
            if py <= heading_y:
                continue
            if limit is not None and py >= limit:
                break
            return option, point
        # The heading was legible and nothing sits under it. Say nothing rather than
        # fall through to the bands: the caller retries and then refuses, which is
        # the correct outcome, and a band guess here is exactly the wrong answer that
        # cost every game above.
        return None

    # No heading survived OCR. Fall back to the historical band, which is better than
    # nothing on a panel this reader cannot otherwise locate at all.
    top, bottom = SETUP_BANDS[name]
    for py, option, point in candidates:
        if top <= (py - y) / h <= bottom:
            return option, point
    return None


def set_dropdown(bounds: tuple[int, int, int, int], name: str, value: str,
                 run_dir: Path | None = None, panel: Path | None = None,
                 panel_out: dict | None = None) -> bool:
    """Select and read back one visible Create Game dropdown value.

    The setup panel reflowed in a live 756x480 window: the rendered Prince box
    was at y=167 while the old measured ratio clicked y=202.  A pixel-difference
    test correctly said the list had not opened, but retrying the same stale
    coordinate could never recover.  Read the current value, click that exact
    rendered row, then read and click the requested option from the opened list.
    No option position is assumed, and success requires a final OCR readback.

    ``panel`` is a capture of this same closed panel that another row has
    already read; the first read comes from it instead of a fresh capture, and
    `recognize_once` makes the second read of a file free, so a row that is
    already right costs neither a capture nor a recognizer pass. ``panel_out``
    receives the latest closed-panel capture this call proved on (``"shot"``)
    for the next row to start from.

    ★ The readback is taken TWICE before a selection is called failed. The
    list closes with a short animation, and on the ladder the speed row's
    first readback missed on most games ("selection did not read back
    (attempt 1)", run civvis-20260819T102855Z) and then succeeded on the
    retry -- which re-opened the list, re-clicked the option and paid the
    whole cycle again; on civvis-20260818T083043Z both attempts missed and
    the game was lost. A second look a second later costs one capture and
    one pass, and does not click anything.
    """
    if value not in OPTIONS[name]:
        return False
    shots = run_dir if run_dir is not None else Path(tempfile.gettempdir())
    after = shots / f"dropdown-{name}-open.png"
    verified = shots / f"dropdown-{name}-selected.png"
    again = shots / f"dropdown-{name}-selected-again.png"

    def proved_on(shot: Path) -> None:
        if panel_out is not None:
            panel_out["shot"] = shot

    for attempt, retry_delay in enumerate(DROPDOWN_RETRY_DELAYS, 1):
        if attempt == 1 and panel is not None and panel.is_file():
            before = panel
        else:
            if retry_delay:
                time.sleep(retry_delay)
            before = shots / f"dropdown-{name}-closed.png"
            screenshot(before)
        # A delayed input event can open the list after the prior attempt's
        # immediate capture.  Looking for the rendered target before clicking
        # again prevents a second click from closing that valid, late-opened
        # list; the target remains the only coordinate we will select.
        target = (
            _observed_label_point(before, _setup_option_label(value), bounds)
            if attempt > 1 else None
        )
        if target is None:
            current = _setup_current_value(before, bounds, name)
            if current is None:
                print(f"[setup] {name}: current value was not readable (attempt {attempt})",
                      flush=True)
                continue
            current_value, current_point = current
            if current_value == value:
                proved_on(before)
                print(f"[setup] {name}: already verified {_setup_option_label(value)}",
                      flush=True)
                return True

            # OCR and screen capture do not preserve the key application.  If
            # another window became frontmost, the first click on Civ VI only
            # activates it and the dropdown stays closed; the post-click frame
            # then looks exactly like a missed coordinate.  Raise the game at
            # the same boundary used for the final Start Game click.  The
            # click helper's existing move/settle delay gives the raise time to
            # take effect without changing the measured setup geometry.
            focus_game(GAME_SIDE, GAME_FRACTION)
            click_at(*current_point)
            park_setup_pointer(bounds)
            time.sleep(1.2)
            screenshot(after)
            target = _observed_label_point(after, _setup_option_label(value), bounds)
        if target is None:
            print(f"[setup] {name}: requested option was not visible (attempt {attempt})",
                  flush=True)
            continue

        # The option click is a separate input event and needs the same
        # foreground guarantee as the click that opened the list.
        focus_game(GAME_SIDE, GAME_FRACTION)
        click_at(*target)
        park_setup_pointer(bounds)
        time.sleep(1.2)
        # A retry can find the requested text in the selected field itself.
        # Clicking it opens the list, whose header still reads the requested
        # value. In the native 20260921T073539Z run this verified King while
        # its open list covered the map controls. Dismiss on inert artwork
        # before taking the capture we hand to the next setup field.
        x, y, w, h = bounds
        click_at(int(x + w * 0.15), int(y + h * 0.85))
        time.sleep(0.3)
        screenshot(verified)
        selected = _setup_current_value(verified, bounds, name)
        if selected is not None and selected[0] == value:
            proved_on(verified)
            print(f"[setup] {name}: selected and verified {_setup_option_label(value)}",
                  flush=True)
            return True
        time.sleep(1.0)
        screenshot(again)
        selected = _setup_current_value(again, bounds, name)
        if selected is not None and selected[0] == value:
            proved_on(again)
            print(f"[setup] {name}: selected and verified {_setup_option_label(value)} "
                  "on the second look", flush=True)
            return True
        print(f"[setup] {name}: selection did not read back (attempt {attempt})",
              flush=True)

    print(f"[setup] {name}: refusing to click an unverified coordinate", flush=True)
    return False


def _normalized_label(value: str) -> str:
    ascii_value = unicodedata.normalize("NFKD", value).encode("ascii", "ignore").decode()
    return "".join(character for character in ascii_value.casefold() if character.isalnum())


#: A Roman numeral closing a leader's name, as Vision returns it.
_ROMAN_TAIL = re.compile(r"[ivxl1]{1,4}$")


def _leader_label_key(value: str) -> str:
    """`_normalized_label`, with a closing Roman numeral read as written.

    ★ "LUDWIG Il" IS LUDWIG II. The alternate CPU setup reader (#6345) returns
    the numeral's capital I as a lowercase l: live 2026-12-04 the Create Game
    field read "Ludwig Il" (civvis-t7-20261204T044042Z) and "JayavarmanVll"
    (civvis-t7-20261204T115731Z). The exact key missed every time, the field
    was "not readable", and each such launch ended `leader_unverified` after two
    setup rounds, so Germany (Ludwig II), the Khmer (Jayavarman VII) and Egypt
    (Ramses II, civvis-t7-20261204T113945Z) never sat down in the benchmark.
    Folding l and 1 to i in a short trailing run of numeral letters, on the
    observed text and on every label alike, keeps the match exact otherwise.
    """
    key = _normalized_label(value)
    match = _ROMAN_TAIL.search(key)
    if match and match.start() > 0:
        key = key[:match.start()] + match.group().replace("l", "i").replace("1", "i")
    return key


def _observed_menu_label(value: str) -> str:
    label = _normalized_label(value)
    # Native 20261013T095333Z: both window and enlarged-crop Vision passes
    # read the rendered Deity value as "Delty", with confidence 1. Accept
    # this observed i/l confusion in read-back and option selection alike.
    return "deity" if label == "delty" else label


def _menu_label_matches(observed: str, wanted: str) -> bool:
    """Tolerate a small OCR edit distance in a long menu label.

    In the required 756-point-wide game quadrant Vision has returned both
    ``Single Plaver`` (one substitution) and ``Single Plave`` (a substitution
    plus a missing final glyph) for ``Single Player``.  Menu labels remain
    constrained to the game window, so two edits in a ten-character label are
    conservative enough to recover the visible row without a coordinate guess.
    """
    observed = _observed_menu_label(observed)
    wanted = _normalized_label(wanted)
    if observed == wanted:
        return True
    if len(wanted) < 10 or abs(len(observed) - len(wanted)) > 2:
        return False
    previous = list(range(len(wanted) + 1))
    for row, left in enumerate(observed, 1):
        current = [row]
        for column, right in enumerate(wanted, 1):
            current.append(min(
                current[-1] + 1,
                previous[column] + 1,
                previous[column - 1] + (left != right),
            ))
        previous = current
    return previous[-1] <= 2


# The label the Create Game picker shows for every leader Civilization VI ships,
# by Firaxis type. It cannot be derived from the type: the picker lists the
# frontend `Players` rows by `LeaderName` (`SetupParameters.xml`, query
# "Players"), and a persona pack REPLACES the base leader's row, so with the
# packs installed LEADER_T_ROOSEVELT reads "Teddy Roosevelt (Bull Moose)",
# LEADER_QIN "Qin (Mandate of Heaven)" and LEADER_HARDRADA "Harald Hardrada
# (Konge)"; the plain names this table used to carry for them are on no row.
# `tools/civ6_leader_labels.py` reads the rows and their en_US text from the
# install into `data/civ6_leader_picker_labels.json`, which says where each
# label came from, and `test_civ6_play_leader_picker.py` pins this table to
# that snapshot. A wrong label never finds its row or reads back, so the launch
# ends without playing a turn (`LEADER_UNVERIFIED_ROUNDS`).
LEADER_PICKER_LABELS = {
    "LEADER_ABRAHAM_LINCOLN": "Abraham Lincoln",
    "LEADER_ALEXANDER": "Alexander",
    "LEADER_AMANITORE": "Amanitore",
    "LEADER_AMBIORIX": "Ambiorix",
    "LEADER_BARBAROSSA": "Frederick Barbarossa",
    "LEADER_BASIL": "Basil II",
    "LEADER_CATHERINE_DE_MEDICI": "Catherine de Medici (Black Queen)",
    "LEADER_CATHERINE_DE_MEDICI_ALT": "Catherine de Medici (Magnificence)",
    "LEADER_CHANDRAGUPTA": "Chandragupta",
    "LEADER_CLEOPATRA": "Cleopatra (Egyptian)",
    "LEADER_CLEOPATRA_ALT": "Cleopatra (Ptolemaic)",
    "LEADER_CYRUS": "Cyrus",
    "LEADER_DIDO": "Dido",
    "LEADER_ELEANOR_ENGLAND": "Eleanor of Aquitaine (England)",
    "LEADER_ELEANOR_FRANCE": "Eleanor of Aquitaine (France)",
    "LEADER_ELIZABETH": "Elizabeth I",
    "LEADER_GANDHI": "Gandhi",
    "LEADER_GENGHIS_KHAN": "Genghis Khan",
    "LEADER_GILGAMESH": "Gilgamesh",
    "LEADER_GITARJA": "Gitarja",
    "LEADER_GORGO": "Gorgo",
    "LEADER_HAMMURABI": "Hammurabi",
    "LEADER_HARALD_ALT": "Harald Hardrada (Varangian)",
    "LEADER_HARDRADA": "Harald Hardrada (Konge)",
    "LEADER_HOJO": "Hojo Tokimune",
    "LEADER_JADWIGA": "Jadwiga",
    "LEADER_JAYAVARMAN": "Jayavarman VII",
    "LEADER_JOAO_III": "João III",
    "LEADER_JOHN_CURTIN": "John Curtin",
    "LEADER_JULIUS_CAESAR": "Julius Caesar",
    "LEADER_KRISTINA": "Kristina",
    "LEADER_KUBLAI_KHAN_CHINA": "Kublai Khan (China)",
    "LEADER_KUBLAI_KHAN_MONGOLIA": "Kublai Khan (Mongolia)",
    "LEADER_KUPE": "Kupe",
    "LEADER_LADY_SIX_SKY": "Lady Six Sky",
    "LEADER_LADY_TRIEU": "Bà Triệu",
    "LEADER_LAURIER": "Wilfrid Laurier",
    "LEADER_LAUTARO": "Lautaro",
    "LEADER_LUDWIG": "Ludwig II",
    "LEADER_MANSA_MUSA": "Mansa Musa",
    "LEADER_MATTHIAS_CORVINUS": "Matthias Corvinus",
    "LEADER_MENELIK": "Menelik II",
    "LEADER_MONTEZUMA": "Montezuma",
    "LEADER_MVEMBA": "Mvemba a Nzinga",
    "LEADER_NADER_SHAH": "Nader Shah",
    "LEADER_NZINGA_MBANDE": "Nzinga Mbande",
    "LEADER_PACHACUTI": "Pachacuti",
    "LEADER_PEDRO": "Pedro II",
    "LEADER_PERICLES": "Pericles",
    "LEADER_PETER_GREAT": "Peter",
    "LEADER_PHILIP_II": "Philip II",
    "LEADER_POUNDMAKER": "Poundmaker",
    "LEADER_QIN": "Qin (Mandate of Heaven)",
    "LEADER_QIN_ALT": "Qin (Unifier)",
    "LEADER_RAMSES": "Ramses II",
    "LEADER_ROBERT_THE_BRUCE": "Robert the Bruce",
    "LEADER_SALADIN": "Saladin (Vizier)",
    "LEADER_SALADIN_ALT": "Saladin (Sultan)",
    "LEADER_SEJONG": "Sejong",
    "LEADER_SEONDEOK": "Seondeok",
    "LEADER_SHAKA": "Shaka",
    "LEADER_SIMON_BOLIVAR": "Simón Bolívar",
    "LEADER_SULEIMAN": "Suleiman (Kanuni)",
    "LEADER_SULEIMAN_ALT": "Suleiman (Muhteşem)",
    "LEADER_SUNDIATA_KEITA": "Sundiata Keita",
    "LEADER_TAMAR": "Tamar",
    "LEADER_THEODORA": "Theodora",
    "LEADER_TOKUGAWA": "Tokugawa",
    "LEADER_TOMYRIS": "Tomyris",
    "LEADER_TRAJAN": "Trajan",
    "LEADER_T_ROOSEVELT": "Teddy Roosevelt (Bull Moose)",
    "LEADER_T_ROOSEVELT_ROUGHRIDER": "Teddy Roosevelt (Rough Rider)",
    "LEADER_VICTORIA": "Victoria (Age of Empire)",
    "LEADER_VICTORIA_ALT": "Victoria (Age of Steam)",
    "LEADER_WILHELMINA": "Wilhelmina",
    "LEADER_WU_ZETIAN": "Wu Zetian",
    "LEADER_YONGLE": "Yongle",
}


def leader_display_name(leader: str) -> str:
    """Resolve a Firaxis leader type to the label CIVVIS expects on the picker."""
    # The picker shows each leader's shipped English LOC_LEADER_*_NAME, which
    # the Firaxis type does not spell out for these rows.
    if leader in LEADER_PICKER_LABELS:
        return LEADER_PICKER_LABELS[leader]
    requested = _normalized_label(leader.removeprefix("LEADER_"))
    try:
        roster = json.loads((REPO_ROOT / "data" / "civs.json").read_text())
    except (OSError, json.JSONDecodeError):
        roster = {}
    for civilization in roster.values() if isinstance(roster, dict) else ():
        name = civilization.get("leader") if isinstance(civilization, dict) else None
        if isinstance(name, str) and _normalized_label(name) == requested:
            return name
    return leader.removeprefix("LEADER_").replace("_", " ").title()


def _leader_field_labels(*expected: str) -> dict[str, str]:
    """Every label the Choose Civilization field can show, by normalized text.

    ★ THE FIELD COULD ONLY BE READ WHEN IT HELD A NAME FROM CIVVIS'S OWN ROSTER.
    This was "Random Leader" plus the `leader` strings of `data/civs.json`, the
    simulator's 105 civilizations, where France is led by "Catherine de
    Medici". The control mod's one-row whitelist puts the requested leader in
    the field before anything is clicked, so launch civvis-20261118T055028Z
    opened Create Game on "Eleanor of Aquitaine (France)". Vision read that as
    ONE observation, confidence 1.0, centred at rx 0.515 / ry 0.310 of the
    864x542 window (span 0.466-0.563) in the window pass and in the 4x crop
    alike: whole, and inside every band. It matched no known label, so the
    reader answered "not readable" for a field it had read perfectly, thirteen
    rounds running. Kristina, Gilgamesh, Ambiorix, Wilfrid Laurier and Mvemba
    a Nzinga verified the same day only because the two rosters happen to
    spell those five alike; civvis-20261118T062541Z then looped on the eight
    letters of "Theodora", whose Byzantium the simulator gives to Basil II.

    So the field knows every label the game ships (`LEADER_PICKER_LABELS`) and
    the one this launch asked for. The simulator's names stay: an install
    without the persona packs still shows "Cleopatra" and "Victoria".
    """
    labels = {"randomleader": "Random Leader"}
    try:
        roster = json.loads((REPO_ROOT / "data" / "civs.json").read_text())
    except (OSError, json.JSONDecodeError):
        roster = {}
    for civilization in roster.values() if isinstance(roster, dict) else ():
        label = civilization.get("leader") if isinstance(civilization, dict) else None
        if isinstance(label, str):
            labels[_normalized_label(label)] = label
    for label in (*LEADER_PICKER_LABELS.values(), *expected):
        if label and _normalized_label(label):
            labels[_normalized_label(label)] = label
    return labels


def _joined_label_observations(observations: list[dict], wanted,
                               screen: tuple[int, int]) -> list[dict]:
    """Whole labels that Vision returned as neighbouring pieces of one line.

    The saved Eleanor frame returned her label whole, but the same frame
    returned the title line "SID MEIER'S" as "SID" and "MEIER'", and nothing
    promises better for the 34 characters of "Catherine de Medici
    (Magnificence)". Each run of same-line neighbours whose texts spell a
    ``wanted`` (normalized) label becomes one observation over their union
    box, so a caller's band check then judges the whole label's centre.

    Nothing is loosened by it. The joined text must EQUAL a wanted label; every
    piece must lie on the first piece's line, start where the previous one
    ended (`LEADER_LABEL_MAX_GAP_LINES`) and extend a prefix of that label; and
    at most `LEADER_LABEL_MAX_PIECES` are joined. Picker rows are separate
    lines, so two leaders' rows can never be read as one.
    """
    wanted = set(wanted)
    screen_w, screen_h = screen
    pieces = []
    for observation in observations:
        text = _normalized_label(str(observation.get("text", "")))
        try:
            left = float(observation["x"]) * screen_w
            top = float(observation["y"]) * screen_h
            right = left + float(observation["width"]) * screen_w
            bottom = top + float(observation["height"]) * screen_h
        except (KeyError, TypeError, ValueError):
            continue
        if text and bottom > top and any(text != label and text in label for label in wanted):
            pieces.append((left, top, right, bottom, text, str(observation.get("text", ""))))
    pieces.sort()
    joined = []
    for index, (left, top, right, bottom, text, raw) in enumerate(pieces):
        used = 1
        for n_left, n_top, n_right, n_bottom, n_text, n_raw in pieces[index + 1:]:
            if used == LEADER_LABEL_MAX_PIECES:
                break
            line = min(bottom - top, n_bottom - n_top)
            same_line = min(bottom, n_bottom) - max(top, n_top) >= 0.5 * line
            adjacent = -0.5 * line <= n_left - right <= LEADER_LABEL_MAX_GAP_LINES * line
            if not (same_line and adjacent
                    and any(label.startswith(text + n_text) for label in wanted)):
                continue
            text, raw, used = text + n_text, f"{raw} {n_raw}", used + 1
            top, right, bottom = min(top, n_top), max(right, n_right), max(bottom, n_bottom)
            if text in wanted:
                joined.append({
                    "text": raw, "pieces": used,
                    "x": left / screen_w, "y": top / screen_h,
                    "width": (right - left) / screen_w, "height": (bottom - top) / screen_h,
                })
                break
    return joined


# Two saved native setup frames (civvis-t7-20261204T044042Z and 044253Z)
# both showed Ludwig II selected. Vision's leader-column crop transcribed
# the two strokes as "Ludwig11" or "Ludwig Il", depending on the CPU reader.
# Six native T9 closed-field captures show Simón Bolívar, but the CPU reader
# transcribes the lowercase i as an l in the column crop. Five more original
# Deity T9 setup captures show that same substitution on the labels below.
# Keep only these witnessed spellings, not a general fuzzy match for personas.
_LEADER_OCR_ALIASES = {
    "ambiorix": frozenset({"ambiorlx"}),
    "gilgamesh": frozenset({"gllgamesh"}),
    "ludwigii": frozenset({"ludwig11", "ludwigil"}),
    "matthiascorvinus": frozenset({"matthiascorvlnus"}),
    "simonbolivar": frozenset({"slmonbolivar"}),
    "suleimankanuni": frozenset({"sulelmankanuni"}),
    "tomyris": frozenset({"tomyrls"}),
}


#: `_clipped_leader_label`: the fewest letters a cut-off name must still show,
#: and the most the field may have cut. With 20 letters left, no two shipped
#: labels share a stretch.
CLIPPED_LABEL_MIN = 20
CLIPPED_LABEL_MISSING = 2


def _clipped_leader_label(text: str, labels: dict[str, str]) -> str | None:
    """The one label whose ends the Choose Civilization field cut off.

    ★ THE FIELD IS NARROWER THAN ITS LONGEST NAME. "Catherine de Medici
    (Magnificence)" is centred in it and loses a letter behind the portrait and
    the closing bracket at the right edge: the pixels say "atherine de Medici
    (Magnificence". Vision guessed the C back in some passes and not in others,
    so the same leader seated one launch and ended the next two
    `leader_unverified` (civvis-t11-20261222T210826Z, "latherine de Medici
    (Magnificence" in one pass; civvis-t11-20261222T211018Z, "atherine ..." in
    every pass). The name counts when it is one unbroken stretch of exactly one
    label, long (`CLIPPED_LABEL_MIN`) and short of it by no more than
    `CLIPPED_LABEL_MISSING` letters; one stray letter in front is the cut edge
    of the clipped one.
    """
    key = _normalized_label(text)
    for shown in (key, key[1:]):
        if len(shown) < CLIPPED_LABEL_MIN:
            return None
        found = {label for whole, label in labels.items()
                 if shown in whole and len(whole) - len(shown) <= CLIPPED_LABEL_MISSING}
        if len(found) == 1:
            return found.pop()
    return None


def _setup_current_leader(path: Path, bounds: tuple[int, int, int, int],
                          expected: str | None = None
                          ) -> tuple[str, tuple[int, int]] | None:
    """Read the current civilization-picker value and its screen position.

    ``expected`` is the label this launch asked for; see `_leader_field_labels`.
    """
    screen = desktop_size()
    if screen is None:
        return None
    labels = _leader_field_labels(expected or "")

    screen_w, screen_h = screen
    x, y, w, h = bounds
    observations = recognize_once(path, bounds)
    observations.extend(_menu_crop_ocr(path, bounds))
    observations.extend(_joined_label_observations(observations, labels, screen))
    headings: dict[str, int] = {}
    for observation in observations:
        point = _observation_point(observation)
        if point is None:
            continue
        px, py = int(point[0] * screen_w), int(point[1] * screen_h)
        if not (x <= px <= x + w and y <= py <= y + h):
            continue
        text = str(observation.get("text", ""))
        if _menu_label_matches(text, "Choose Civilization"):
            headings["civilization"] = py
        elif _menu_label_matches(text, SETUP_HEADINGS["difficulty"]):
            headings["difficulty"] = py

    folded = {_leader_label_key(value): value for value in labels.values()}
    for observation in observations:
        text = str(observation.get("text", ""))
        label = (labels.get(_normalized_label(text)) or folded.get(_leader_label_key(text))
                 or _clipped_leader_label(text, labels))
        if label is None:
            continue
        point = _observation_point(observation)
        if point is None:
            continue
        px, py = int(point[0] * screen_w), int(point[1] * screen_h)
        rx, ry = (px - x) / w, (py - y) / h
        civilization_heading = headings.get("civilization")
        difficulty_heading = headings.get("difficulty")
        in_civilization_row = (
            civilization_heading is not None
            and difficulty_heading is not None
            and civilization_heading < py < difficulty_heading
        )
        # A full-height window vertically centres the Create Game panel lower
        # than the half-height layout.  Its rendered leader row was at 0.361
        # of the window in the 2026-08-16 launch, just below the historical
        # fallback band.  When both surrounding headings are visible, their
        # interval names this exact row without relaxing the safety guard.
        if 0.38 <= rx <= 0.62 and (
                in_civilization_row or 0.12 <= ry <= 0.34):
            return label, (px, py)
    if expected:
        # In archived Genghis launches the full window and general crop both
        # read "Genghls Khan", but the existing narrow column reads the exact
        # label. Retry only a missed value and still require the selected row.
        witness = _leader_observation(observations, expected, bounds, selected=True)
        if witness is None:
            witness = _leader_observation(
                _leader_ocr(path, bounds, top=0.15, bottom=0.80),
                expected, bounds, selected=True,
            )
        if witness is None and _normalized_label(expected) in _LEADER_OCR_ALIASES:
            # Fast Vision read Ambiorix only when the crop excluded the rest
            # of the setup controls. Keep the broader roster capture intact.
            witness = _leader_observation(
                _menu_crop_ocr(path, bounds, strip=(0.40, 0.20, 0.62, 0.36),
                               tag="leader-selected-field"),
                expected, bounds, selected=True,
            )
        point = _observation_point(witness) if witness is not None else None
        if point is not None:
            return expected, (int(point[0] * screen_w), int(point[1] * screen_h))
    return None


def _observation_point(observation: dict) -> tuple[float, float] | None:
    try:
        return (
            float(observation["x"]) + float(observation["width"]) / 2.0,
            float(observation["y"]) + float(observation["height"]) / 2.0,
        )
    except (KeyError, TypeError, ValueError):
        return None


def _menu_crop_ocr(path: Path, bounds: tuple[int, int, int, int],
                   strip: tuple[float, float, float, float] = (0.18, 0.22, 0.82, 0.72),
                   tag: str = "menu") -> list[dict]:
    """Read the small main-menu columns from an enlarged crop.

    At 756x480 Vision can read the main row inconsistently and omit every
    Single Player submenu row from a full desktop capture.  The pixels are
    present: cropping the two menu columns and enlarging them is the same
    recovery already required by the DLC-dependent leader picker below.
    Returned boxes are mapped back to full-desktop normalized coordinates.

    ``strip`` is the window region to crop (left/top/right/bottom fractions);
    the default is the band the main-menu columns occupy. ``tag`` keeps each
    caller's debug crop distinguishable on disk.
    """
    key = _shot_key(path, "crop", bounds, strip)
    hit = _ocr_cached(key)
    if hit is not None:
        return hit
    try:
        from PIL import Image

        screen = desktop_size()
        if screen is None:
            return []
        image = Image.open(path)
        screen_w, screen_h = screen
        x, y, w, h = bounds
        scale_x, scale_y = image.width / screen_w, image.height / screen_h
        left_f, top_f, right_f, bottom_f = strip
        rect = (
            max(0, int((x + w * left_f) * scale_x)),
            max(0, int((y + h * top_f) * scale_y)),
            min(image.width, int((x + w * right_f) * scale_x)),
            min(image.height, int((y + h * bottom_f) * scale_y)),
        )
        if rect[2] <= rect[0] or rect[3] <= rect[1]:
            return []
        crop = image.crop(rect)
        crop = crop.resize((crop.width * 4, crop.height * 4))
        crop_path = path.with_name(f"{path.stem}-{tag}-crop.png")
        crop.save(crop_path)
        observations = _menu_ocr_observations(crop_path)
    except (ImportError, OSError, ValueError):
        # No Pillow (CI) reads nothing, as `_recognize_window` falls back.
        return []

    left, crop_top, right, crop_bottom = rect
    crop_w, crop_h = right - left, crop_bottom - crop_top
    mapped = []
    for observation in observations:
        item = dict(observation)
        try:
            item["x"] = (left + float(observation["x"]) * crop_w) / image.width
            item["y"] = (crop_top + float(observation["y"]) * crop_h) / image.height
            item["width"] = float(observation["width"]) * crop_w / image.width
            item["height"] = float(observation["height"]) * crop_h / image.height
        except (KeyError, TypeError, ValueError):
            continue
        mapped.append(item)
    _ocr_remember(key, mapped)
    return mapped


def _leader_observation(observations: list[dict], label: str,
                        bounds: tuple[int, int, int, int],
                        *, selected: bool = False) -> dict | None:
    screen = desktop_size()
    if screen is None:
        return None
    screen_w, screen_h = screen
    x, y, w, h = bounds
    wanted = _normalized_label(label)
    accepted = {wanted} | _LEADER_OCR_ALIASES.get(wanted, frozenset())
    # A label Vision returned in pieces is judged whole, by its joined box.
    joined = _joined_label_observations(observations, accepted, screen)
    for observation in (*observations, *joined):
        if _normalized_label(str(observation.get("text", ""))) not in accepted:
            continue
        point = _observation_point(observation)
        if point is None:
            continue
        px, py = point[0] * screen_w, point[1] * screen_h
        rx, ry = (px - x) / w, (py - y) / h
        # The selected leader row shifts a few points lower on the half-height
        # recording layout (Trajan measured at ry=0.312 on 2026-08-31).  Keep
        # the band narrow enough to identify the field, but include that
        # verified layout instead of rejecting a correctly selected Rome.
        # A long label needs no wider band: the text is left-aligned after the
        # two icons, so "Eleanor of Aquitaine (France)", 29 characters, spans
        # rx 0.466-0.563 and centres at 0.515 (civvis-20261118T055028Z), and
        # the 34 characters of the longest shipped label centre near 0.52.
        if 0.40 <= rx <= 0.62 and (
            0.23 <= ry <= 0.34 if selected else 0.30 <= ry <= 0.76
        ):
            return observation
    return None


def _leader_ocr(path: Path, bounds: tuple[int, int, int, int],
                *, top: float = 0.30, bottom: float = 0.76) -> list[dict]:
    """Recognize the narrow leader column at readable scale.

    Vision skipped Jadwiga in the full 3024x1964 desktop capture even though
    it read the adjacent Hojo and Jayavarman rows. A 4x crop of the same pixels
    reads it consistently. Map the normalized crop observations back into full
    desktop coordinates so the existing click validation remains unchanged.
    """
    # The tooling CI runner intentionally has no Pillow installation. A
    # screenshot that never landed is already an unreadable poll, so return
    # before the optional import; otherwise the missing file is reported as a
    # dependency failure instead of taking the whole retry loop down.
    if not path.exists():
        return []
    try:
        from PIL import Image

        screen = desktop_size()
        if screen is None:
            raise ValueError("desktop size unavailable")
        image = Image.open(path)
        screen_w, screen_h = screen
        x, y, w, h = bounds
        scale_x, scale_y = image.width / screen_w, image.height / screen_h
        rect = (
            int((x + w * 0.40) * scale_x),
            int((y + h * top) * scale_y),
            int((x + w * 0.62) * scale_x),
            int((y + h * bottom) * scale_y),
        )
        crop = image.crop(rect)
        crop = crop.resize((crop.width * 4, crop.height * 4))
        crop_path = path.with_name(path.stem + "-leader-crop.png")
        crop.save(crop_path)
        observations = macos_ocr.recognize(crop_path)
    except (ImportError, OSError, ValueError):
        return macos_ocr.recognize(path)

    left, crop_top, right, crop_bottom = rect
    crop_w, crop_h = right - left, crop_bottom - crop_top
    mapped = []
    for observation in observations:
        item = dict(observation)
        try:
            item["x"] = (left + float(observation["x"]) * crop_w) / image.width
            item["y"] = (crop_top + float(observation["y"]) * crop_h) / image.height
            item["width"] = float(observation["width"]) * crop_w / image.width
            item["height"] = float(observation["height"]) * crop_h / image.height
        except (KeyError, TypeError, ValueError):
            continue
        mapped.append(item)
    return mapped


def _leader_picker_open(path: Path, bounds: tuple[int, int, int, int]) -> bool:
    """Require two independent roster rows, not the closed field's name."""
    screen = desktop_size()
    if screen is None:
        return False
    x, y, w, h = bounds
    screen_w, screen_h = screen
    labels = _leader_field_labels()
    observations = _leader_ocr(path, bounds, top=0.15, bottom=0.80)
    joined = _joined_label_observations(observations, labels, screen)
    rows: list[tuple[str, float, float]] = []
    for observation in (*observations, *joined):
        label = _normalized_label(str(observation.get("text", "")))
        point = _observation_point(observation)
        if label not in labels or point is None:
            continue
        rx, ry = (point[0] * screen_w - x) / w, (point[1] * screen_h - y) / h
        if not (0.40 <= rx <= 0.62 and 0.15 <= ry <= 0.80):
            continue
        top = float(observation["y"])
        bottom = top + float(observation["height"])
        if bottom <= top:
            continue
        if any(other != label and (other_bottom <= top or bottom <= other_top)
               for other, other_top, other_bottom in rows):
            return True
        rows.append((label, top, bottom))
    return False


def _leader_intro_visible(path: Path, bounds: tuple[int, int, int, int],
                          leader: str | None) -> bool:
    """Prove that the requested leader introduction is on screen.

    Civ VI pauses at a leader card after the Create Game click.  The control
    mod is already loaded there, so its auto-close records are not proof that
    the map is ready.  OCR of the requested leader alone is insufficient: the
    Create Game page also displays that leader.  Require the intro's rendered
    ``BEGIN GAME`` control in its lower card band before using the fixed click.
    """
    screen = desktop_size()
    if screen is None:
        return False
    screen_w, screen_h = screen
    x, y, w, h = bounds

    def label_in_band(observations, label, min_x, max_x, min_y, max_y):
        for observation in observations:
            if _normalized_label(str(observation.get("text", ""))) != label:
                continue
            point = _observation_point(observation)
            if point is None:
                continue
            rx, ry = (point[0] * screen_w - x) / w, (point[1] * screen_h - y) / h
            if min_x <= rx <= max_x and min_y <= ry <= max_y:
                return True
        return False

    try:
        # In a direct transition nearly every poll sees loading art, not a
        # card. Do not OCR the full desktop and the leader-name crop when the
        # positive, position-checked button proof is missing.
        if not label_in_band(_leader_intro_button_ocr(path, bounds),
                             "begingame", 0.30, 0.70, 0.65, 0.90):
            return False
        if not leader:
            # RANDOM_LEADER has no requested name. Begin Game is sufficient.
            return True
        wanted = _normalized_label(leader_display_name(leader))
        return (
            label_in_band(macos_ocr.recognize(path), wanted, 0.20, 0.80, 0.05, 0.45)
            or label_in_band(_leader_ocr(path, bounds, top=0.08, bottom=0.45),
                             wanted, 0.20, 0.80, 0.05, 0.45)
        )
    except (OSError, ValueError, macos_ocr.OCRUnavailable):
        # An unreadable poll is not a reason to end the attempt.
        return False


def _leader_intro_button_ocr(path: Path,
                             bounds: tuple[int, int, int, int]) -> list[dict]:
    """Read the small Begin Game button from an enlarged lower-card crop.

    Full-desktop Vision sees the leader card text but often drops this small
    button.  The Create Game page's similarly placed ``Start Game`` control is
    intentionally not accepted: the exact label is the page discriminator.
    """
    try:
        from PIL import Image

        screen = desktop_size()
        if screen is None:
            raise ValueError("desktop size unavailable")
        image = Image.open(path)
        screen_w, screen_h = screen
        x, y, w, h = bounds
        scale_x, scale_y = image.width / screen_w, image.height / screen_h
        rect = (
            int((x + w * 0.30) * scale_x),
            int((y + h * 0.68) * scale_y),
            int((x + w * 0.70) * scale_x),
            int((y + h * 0.88) * scale_y),
        )
        crop = image.crop(rect)
        crop = crop.resize((crop.width * 8, crop.height * 8))
        crop_path = intro_probe_artifacts.button_crop(path)
        crop.save(crop_path)
        observations = macos_ocr.recognize(crop_path)
    except (ImportError, OSError, ValueError):
        # Without a crop there is no position-checked button proof.
        return []

    left, crop_top, right, crop_bottom = rect
    crop_w, crop_h = right - left, crop_bottom - crop_top
    mapped = []
    for observation in observations:
        item = dict(observation)
        try:
            item["x"] = (left + float(observation["x"]) * crop_w) / image.width
            item["y"] = (crop_top + float(observation["y"]) * crop_h) / image.height
            item["width"] = float(observation["width"]) * crop_w / image.width
            item["height"] = float(observation["height"]) * crop_h / image.height
        except (KeyError, TypeError, ValueError):
            continue
        mapped.append(item)
    return mapped


def advance_leader_intro(bounds: tuple[int, int, int, int],
                         leader: str | None, run_dir: Path, attempt: int,
                         *, retries: int = 4, poll_s: float = 1.0,
                         board_ready=None, relay_s: float | None = None,
                         defer_s: float = 0.0, alive=None,
                         recover_create_game=None) -> bool:
    """Click the leader card's Begin Game control after visual confirmation.

    ``board_ready`` decides only after the screen has failed the exact intro
    proof.  It therefore cannot bypass a rendered leader card just because the
    in-game agent loaded behind it, but it can end the remaining probe budget
    when a direct host transition has already opened the board.

    ★ THE FIRST BOARD WAITED FOR THE CAPTURE. ``board_ready`` drains the log
    and relays what it holds, but it ran only between probes, and a probe is a
    screenshot: with the host refusing captures (systemstatusd) each one spent
    ~7 s on two failed attempts while the game sat on turn 1 with its board
    already exported. The first `state` reached the brain a median ~10 s after
    the mod wrote it (0.6-17 s over the last twelve games of 2026-10-04), and
    in 92 play logs of October the card was clicked 0 times. With ``relay_s``
    the log is drained on that cadence by a helper thread for the whole probe,
    so the brain starts at once; the decision to stop probing still waits for
    the screen to fail the intro proof.
    """
    x, y, w, h = bounds
    artifacts = intro_probe_artifacts.IntroProbeArtifacts(run_dir, attempt)
    lock = threading.Lock()
    seen = [False]
    stop = threading.Event()

    def ready_now() -> bool:
        with lock:
            if board_ready():
                seen[0] = True
            return seen[0]

    def exited_during_load() -> bool:
        if alive is None or alive():
            return False
        print("[setup] Civilization VI exited during the load; "
              "stopping the leader-intro probe", flush=True)
        return True

    pump = None
    if board_ready is not None and relay_s:
        def relay() -> None:
            while not stop.is_set():
                try:
                    ready_now()
                except Exception:  # noqa: BLE001 -- the probe's own check reports it
                    pass
                stop.wait(relay_s)

        pump = threading.Thread(target=relay, name="intro-relay", daemon=True)
        pump.start()
    try:
        # ★ DEFERRED (`--leader-intro-defer`, off unless armed): the agent
        # dismisses the load screen itself -- the card was clicked 0 times in
        # 92 October play logs -- while these captures run INSIDE Civ VI's
        # load (G102: one took 22.6 s, and that load took 28 s against
        # G100's 21 s). So for `defer_s` only drain the log; a live board in
        # that window proves the intro is gone, exactly as below. Without one
        # the probe runs as before: the safety net for an agent that never
        # loaded.
        if defer_s > 0 and board_ready is not None:
            deadline = time.monotonic() + defer_s
            while time.monotonic() < deadline:
                # No board will arrive after an early exit. Keep the same
                # liveness check as the visual probe while captures are deferred.
                if exited_during_load():
                    return False
                if ready_now():
                    print("[setup] live board arrived while the leader-intro probe "
                          "was deferred; no capture during the load", flush=True)
                    return False
                time.sleep(max(0.0, min(poll_s, deadline - time.monotonic())))
            print(f"[setup] no live board within {defer_s:.0f}s; probing the "
                  "leader intro", flush=True)
        for retry in range(retries):
            # ★ A GAME THAT DIED IN ITS LOAD WAS PROBED FOR FOUR MINUTES. Live
            # 2026-11-05 003645Z: Civ VI segfaulted 2 s after Start and this
            # loop took 120 screenshots of the desktop (~4.3 min) before the
            # relaunch. Nothing on the screen can answer once the process is
            # gone, so stop and let the caller's startup failure path run.
            if exited_during_load():
                return False
            with artifacts.probe(retry) as shot:
                screenshot(shot)
                intro_visible = _leader_intro_visible(shot, bounds, leader)
            if intro_visible:
                click_at(int(x + w * LEADER_INTRO_BEGIN[0]),
                         int(y + h * LEADER_INTRO_BEGIN[1]))
                print(f"[setup] verified {leader_display_name(leader or '')} intro; "
                      "clicked Begin Game", flush=True)
                return True
            if board_ready is not None and ready_now():
                print("[setup] live board arrived before a leader intro was visible; "
                      "stopping redundant intro probes", flush=True)
                return False
            if (recover_create_game is not None and board_ready is not None
                    and recover_create_game(shot, ready_now)):
                return False
            time.sleep(poll_s)
        return False
    finally:
        if pump is not None:
            stop.set()
            pump.join(timeout=2.0)
        artifacts.close()


def read_leader_hint(hint_dir: Path | None, leader: str | None) -> int:
    """The scroll step the picker found ``leader`` at last game, or 0."""
    if hint_dir is None or leader is None:
        return 0
    try:
        data = json.loads((hint_dir / LEADER_HINT_FILE).read_text())
        step = int(data[leader])
    except (OSError, ValueError, TypeError, KeyError, json.JSONDecodeError):
        return 0
    return step if 0 < step < LEADER_SCROLL_STEPS else 0


def write_leader_hint(hint_dir: Path | None, leader: str | None, step: int) -> None:
    if hint_dir is None or leader is None:
        return
    path = hint_dir / LEADER_HINT_FILE
    try:
        data = json.loads(path.read_text())
        if not isinstance(data, dict):
            data = {}
    except (OSError, ValueError, json.JSONDecodeError):
        data = {}
    data[leader] = step
    try:
        hint_dir.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(data, indent=2, sort_keys=True) + "\n")
    except OSError as error:
        print(f"[setup] leader: could not remember the picker step: {error}", flush=True)


#: ★★★★★ THE MAP ROW IS NOT A DROPDOWN, AND THAT IS WHY THIS KEEPS FAILING.
#:
#: Difficulty, speed and map size drop a short list under their closed box.
#: Clicking the map row instead opens a FULL-PANEL BROWSER titled `SELECT MAP`:
#: three filter tabs (`Official Maps` / `World Builder Maps` / `All Maps`), a
#: two-column scrolling grid of globe tiles with the map name captioned beneath
#: each, a `Map Info` pane, a `BACK` control, and a `Select Map` button at the
#: foot that commits the choice.
#:
#: So `set_dropdown` could never work here. It clicked the row, looked for the
#: requested name in what it assumed was an open list, and found nothing —
#: because the browser opens on the alphabetical head of the roster (4-Leaf
#: Clover, 6-Armed Snowflake, Archipelago, Continents, …) and `Pangaea` is
#: several screens below the fold. Measured live 2026-09-10 on run
#: civvis-20260910T175742Z: three attempts, `requested option was not visible`
#: each time, then `refusing to click an unverified coordinate` — the refusal
#: doing its job, and no game starting. It is also, almost certainly, why the
#: first attempt at map selection "broke setup outright" and was reverted: a
#: guessed dropdown row index lands on this panel's tabs or tiles.
#:
#: The browser is the same shape as the DLC leader picker, so it gets the same
#: treatment: open it, walk it with the wheel, match the caption by TEXT, click
#: it, commit, and read the choice back off the Create Game row afterwards.
#:
#: The tile grid, as window fractions, for the enlarged OCR crop. Vision reads
#: a caption inconsistently in the 864x542-point game quadrant and reliably at
#: 4x — the same recovery `_leader_ocr` already needs.
MAP_PICKER_STRIP = (0.26, 0.28, 0.62, 0.94)
MAP_PICKER_OPEN_ATTEMPTS = 4
#: ⚠⚠ ONE WHEEL TICK IS ROUGHLY THREE ROWS IN THIS PANEL, NOT ONE.
#:
#: This was -3, copied from the leader picker's step, and it stepped clean over
#: the map it was looking for. Measured live on run civvis-20260910T182338Z: the
#: rewind landed on the top of the roster (frame 00: 4-Leaf Clover, 6-Armed
#: Snowflake, Archipelago, Continents, Continents and Islands, Earth, Earth
#: Huge, East Asia, Europe, Fractal) and ONE -3 step landed on the very bottom
#: (frame 01: Seven Seas, Shuffle, Small Continents, Splintered Fractal, Terra,
#: True Start Location …). Every later frame was identical -- the list was
#: already at its end -- so twenty-three more frames were photographed of a page
#: that could not move, and `Pangaea` was never on any of them: it lives exactly
#: in the gap between Fractal and Seven Seas that the single step jumped.
#:
#: One tick moves about three of the five rows a frame shows, so consecutive
#: frames still overlap and no caption can hide between two of them.
MAP_PICKER_SCROLL_STEPS = 24
MAP_PICKER_SCROLL_RESET = 20
MAP_PICKER_SCROLL_AMOUNT = -1


def _labels_in_strip(path: Path, bounds: tuple[int, int, int, int], label: str,
                     strip: tuple[float, float, float, float],
                     tag: str) -> list[tuple[int, int]]:
    """Screen points of ``label`` inside one enlarged crop of the game window.

    Small controls are unreadable at 1x and reliable at 4x, and which crop a
    control needs depends on where it sits: the tile captions and the commit
    button are in different bands of the same panel.
    """
    screen = desktop_size()
    if screen is None:
        return []
    screen_w, screen_h = screen
    x, y, w, h = bounds
    found: list[tuple[int, int]] = []
    for observation in _menu_crop_ocr(path, bounds, strip, tag):
        if not _menu_label_matches(str(observation.get("text", "")), label):
            continue
        point = _observation_point(observation)
        if point is None:
            continue
        px, py = int(point[0] * screen_w), int(point[1] * screen_h)
        if x <= px <= x + w and y <= py <= y + h:
            found.append((px, py))
    return found


def _map_picker_labels(path: Path, bounds: tuple[int, int, int, int],
                       label: str) -> list[tuple[int, int]]:
    """Screen points where ``label`` is captioned in the SELECT MAP browser.

    Both OCR passes are run and their results merged, rather than the crop
    being a fallback only when the full-desktop pass finds nothing: the grid
    spans more of the window than the general menu strip covers, and the pass
    that reads the top rows is not always the pass that reads the bottom ones.
    """
    screen = desktop_size()
    if screen is None:
        return []
    screen_w, screen_h = screen
    x, y, w, h = bounds
    observations = list(_menu_ocr_observations(path, bounds))
    observations.extend(_menu_crop_ocr(path, bounds, MAP_PICKER_STRIP, "map-picker"))
    found: list[tuple[int, int]] = []
    for observation in observations:
        if not _menu_label_matches(str(observation.get("text", "")), label):
            continue
        point = _observation_point(observation)
        if point is None:
            continue
        px, py = int(point[0] * screen_w), int(point[1] * screen_h)
        if x <= px <= x + w and y <= py <= y + h:
            found.append((px, py))
    return found


def _map_picker_tile_point(path: Path, bounds: tuple[int, int, int, int],
                           label: str) -> tuple[int, int] | None:
    """Where ``label`` is captioned under a TILE, ignoring the Map Info pane.

    ⚠⚠ THE SELECTED MAP'S NAME IS ON SCREEN TWICE. The grid captions it under
    its globe, and the `Map Info` pane on the right captions it again above the
    description. Measured on the live frame from run civvis-20260910T175742Z,
    `Continents` came back as BOTH (585, 223) -- the info pane -- and
    (432, 292) -- the tile -- with the info pane FIRST. Clicking the first match
    clicks a label in a read-only pane, which selects nothing and leaves the
    browser open until the walk gives up.

    The grid occupies the panel's left column, so a tile match is one inside
    `MAP_PICKER_STRIP`; the info pane sits to its right and is excluded by it.
    """
    x, y, w, h = bounds
    left, top, right, bottom = MAP_PICKER_STRIP
    for px, py in _map_picker_labels(path, bounds, label):
        if left <= (px - x) / w <= right and top <= (py - y) / h <= bottom:
            return (px, py)
    return None


def _map_picker_page_labels(path: Path, bounds: tuple[int, int, int, int]
                            ) -> frozenset[str]:
    """The tile captions this frame of the grid is showing.

    Used only to notice that the wheel has stopped moving the list. Compared as
    a SET, so the OCR passes returning the same captions in a different order --
    or one pass reading a caption the other missed -- does not read as motion.
    """
    x, y, w, h = bounds
    left, top, right, bottom = MAP_PICKER_STRIP
    screen = desktop_size()
    if screen is None:
        return frozenset()
    screen_w, screen_h = screen
    showing = set()
    for observation in _menu_crop_ocr(path, bounds, MAP_PICKER_STRIP, "map-picker"):
        text = str(observation.get("text", "")).strip()
        point = _observation_point(observation)
        if not text or point is None:
            continue
        px, py = int(point[0] * screen_w), int(point[1] * screen_h)
        if left <= (px - x) / w <= right and top <= (py - y) / h <= bottom:
            showing.add(_normalized_label(text))
    showing.discard("")
    return frozenset(showing)


#: The panel's foot, where the commit button lives, as window fractions.
#: ⚠ It is BELOW `MAP_PICKER_STRIP`: the button sits at about 0.98 of the window
#: height and the grid crop stops at 0.94, so the grid pass cannot reach it.
MAP_PICKER_COMMIT_STRIP = (0.28, 0.84, 0.72, 1.0)
#: A `Select Map` match above this much of the window is the panel's HEADING.
MAP_PICKER_COMMIT_MIN_Y = 0.80


def _map_picker_commit_point(path: Path, bounds: tuple[int, int, int, int]
                             ) -> tuple[int, int] | None:
    """The `Select Map` button at the panel's foot, or None if it is not legible.

    ⚠⚠ THE HEADING AND THE BUTTON CARRY THE SAME WORDS, AND "LOWEST WINS" WAS
    NOT ENOUGH. `SELECT MAP` titles the panel and `Select Map` commits it, and
    `_normalized_label` casefolds both to one string. Taking the lowest match is
    right only while BOTH are legible. On run civvis-20260910T184530Z only the
    heading was read — the button is small and sits BELOW the grid crop, so only
    the 1x full-desktop pass can reach it, and that pass missed it — and the
    lowest of one match is the heading. The click landed on the title, the
    browser never closed, and the readback then mistook a tile caption for the
    Create Game row: `Pangaea was committed but the row still reads Lakes.lua`.

    So position decides, not order: the button is in the panel's foot, the
    heading is at its top, and a match outside the foot is not the button. Not
    finding it is a refusal — never a click somewhere else.
    """
    x, y, w, h = bounds
    points = list(_map_picker_labels(path, bounds, "Select Map"))
    points.extend(_labels_in_strip(path, bounds, "Select Map",
                                   MAP_PICKER_COMMIT_STRIP, "map-commit"))
    foot = [point for point in points if (point[1] - y) / h >= MAP_PICKER_COMMIT_MIN_Y]
    return max(foot, key=lambda point: point[1]) if foot else None


def _map_picker_open(path: Path, bounds: tuple[int, int, int, int]) -> bool:
    """Whether the SELECT MAP browser is the thing currently on screen.

    Two independent signals, because either alone is ambiguous: the heading and
    the commit button render identical text, so a single `Select Map` match
    cannot separate a live panel from one stray label; and `All Maps` is a
    filter tab that exists only on this panel.
    """
    return (len(_map_picker_labels(path, bounds, "Select Map")) >= 2
            or bool(_map_picker_labels(path, bounds, "All Maps")))


# The Create Game panel's GAME MODES row: eight icons, each with a checkbox at
# its lower right, laid out relative to the "Game Modes" label. Offsets are in
# capture pixels as calibrated on a game window 1728 capture pixels wide. They
# are where the search starts: `game_mode_boxes.locate_row` finds the row at
# whatever scale the game is actually shown. A ticked box's
# interior is the gold tick (mean luminance ~79 on the 2026-10-03 capture); an
# empty one is the panel's dark blue (~25).
#
# ★★★★★ NOTHING DROVE THIS ROW, AND THE MODES PERSIST. The mod's setter clears
# every mode only when the FrontEnd setup context hosts the game, and on this
# install it never does -- the Create Game panel launches whatever it carries.
# Live run civvis-20261003T035351Z started with Heroes & Legends ticked: Himiko
# on the map, `"modes": ["GAMEMODE_HEROES"]` in the seat event.
GAME_MODE_BOX_OFFSETS = [(-108, 55), (-49, 55), (10, 55), (69, 55), (128, 55),
                         (-108, 114), (-49, 114), (10, 114)]
GAME_MODE_REF_WINDOW_PX = 1728.0
GAME_MODE_TICKED_LUMA = 50.0


def _game_mode_boxes(path: Path, bounds: tuple[int, int, int, int]
                     ) -> list[tuple[int, int, bool]] | None:
    """Every Game Modes checkbox as (screen x, screen y, ticked), or None
    when the row's label cannot be read."""
    screen = desktop_size()
    if screen is None:
        return None
    label = _observed_label_point(path, "Game Modes", bounds)
    if label is None:
        return None
    try:
        from PIL import Image
        from civ6_control.game_mode_boxes import locate_row
        image = Image.open(path).convert("RGB")
    except Exception:
        return None
    scale = image.size[0] / screen[0]
    k = (bounds[2] * scale) / GAME_MODE_REF_WINDOW_PX
    # `k` is where to look first, not where the row is: the interface does not
    # grow with the window (see `locate_row`), so the row is found, not assumed.
    found = locate_row(image, (label[0] * scale, label[1] * scale),
                       GAME_MODE_BOX_OFFSETS, k)
    if found is None:
        print(f"[setup] game modes: label read at {label}, but its eight "
              f"checkboxes were not all found below it", flush=True)
        return None
    boxes = []
    for cx, cy, width in found:
        radius = max(1, min(int(round(3 * k)), width // 4))
        values = [
            sum(image.getpixel((x, y))) / 3.0
            for x in range(int(round(cx - radius)), int(round(cx + radius)) + 1)
            for y in range(int(round(cy - radius)), int(round(cy + radius)) + 1)
            if 0 <= x < image.size[0] and 0 <= y < image.size[1]
        ]
        if not values:
            return None
        ticked = sum(values) / len(values) > GAME_MODE_TICKED_LUMA
        boxes.append((int(round(cx / scale)), int(round(cy / scale)), ticked))
    return boxes


def clear_game_modes(bounds: tuple[int, int, int, int], run_dir: Path,
                     requested: list[str]) -> bool:
    """Untick every Game Modes box on the Create Game panel; True once all
    read empty. A run that asks for a mode is left to its own setter."""
    if requested:
        return True
    for attempt in range(4):
        shot = run_dir / f"game-modes-{attempt}.png"
        if not screenshot(shot) and not shot.is_file():
            continue
        boxes = _game_mode_boxes(shot, bounds)
        if boxes is None:
            print(f"[setup] game modes: row not read (capture {attempt})", flush=True)
            continue
        ticked = [i for i, (_, _, on) in enumerate(boxes) if on]
        if not ticked:
            print("[setup] game modes: all off, verified", flush=True)
            return True
        print(f"[setup] game modes: unticking box(es) {ticked}", flush=True)
        focus_game(GAME_SIDE, GAME_FRACTION)
        for index in ticked:
            click_at(boxes[index][0], boxes[index][1])
            time.sleep(0.6)
        time.sleep(0.8)
    print("[setup] game modes could NOT be verified off", flush=True)
    return False


def select_requested_map(bounds: tuple[int, int, int, int], map_script: str,
                         run_dir: Path, panel: Path | None = None,
                         panel_out: dict | None = None) -> bool:
    """Choose ``map_script`` in the SELECT MAP browser and read the choice back.

    The fast path matters as much as the slow one: a run that already wants the
    map the row shows returns without opening anything, so every host that
    plays the default Continents is untouched by this and never sees the
    browser at all.
    """
    label = _setup_option_label(map_script)
    x, y, w, h = bounds
    closed_shot = run_dir / "map-picker-closed.png"
    open_shot = run_dir / "map-picker-open.png"

    for attempt in range(1, MAP_PICKER_OPEN_ATTEMPTS + 1):
        if attempt == 1 and panel is not None and panel.is_file():
            closed = panel
        else:
            closed = closed_shot
            if not screenshot(closed):
                print(f"[setup] map picker frame was unreadable (attempt {attempt}); "
                      "retrying without guessing", flush=True)
                continue
        # A click that took effect late leaves the browser open while this
        # attempt's own capture still showed the closed row. Reusing it is
        # safer than clicking again, which would land inside the open panel.
        if attempt > 1 and _map_picker_open(closed, bounds):
            print(f"[setup] map browser opened after an unreadable frame "
                  f"(attempt {attempt})", flush=True)
            break
        current = _setup_current_value(closed, bounds, "map_type")
        if current is None:
            print(f"[setup] map_type: current value was not readable "
                  f"(attempt {attempt})", flush=True)
            continue
        current_value, current_point = current
        if current_value == map_script:
            if panel_out is not None:
                panel_out["shot"] = closed
            print(f"[setup] map_type: already verified {label}", flush=True)
            return True
        focus_game(GAME_SIDE, GAME_FRACTION)
        click_at(*current_point)
        time.sleep(1.5)
        if not screenshot(open_shot):
            print(f"[setup] map picker frame was unreadable after its click "
                  f"(attempt {attempt}); retrying without guessing", flush=True)
            continue
        if _map_picker_open(open_shot, bounds):
            break
        print(f"[setup] map browser did not open (attempt {attempt})", flush=True)
    else:
        print("[setup] map_type: the SELECT MAP browser never opened", flush=True)
        return False

    def wheel(amount: int, settle: float) -> None:
        macos_input.move(int(x + w * 0.43), int(y + h * 0.60))
        macos_input.scroll(amount)
        time.sleep(settle)

    # Firaxis retains the grid's scroll position between openings, so a retry
    # can begin below Pangaea and never reach it going down.
    wheel(MAP_PICKER_SCROLL_RESET, 1.0)

    # A grid that has stopped moving has nothing left to show. Without this the
    # walk photographed the same bottom-of-list page twenty-three times before
    # reporting a map it had genuinely never seen, which reads like a flaky OCR
    # rather than a wheel that overshot.
    settled = None
    for step in range(MAP_PICKER_SCROLL_STEPS):
        shot = run_dir / f"map-picker-{step:02d}.png"
        screenshot(shot)
        tile = _map_picker_tile_point(shot, bounds, label)
        if tile is None:
            showing = _map_picker_page_labels(shot, bounds)
            if showing and showing == settled:
                refusal = (f"[setup] map_type: the browser stopped scrolling at "
                           f"step {step} and {label} is not on it")
                break
            settled = showing
            wheel(MAP_PICKER_SCROLL_AMOUNT, 0.8)
            continue
        focus_game(GAME_SIDE, GAME_FRACTION)
        click_at(*tile)
        time.sleep(1.0)
        chosen = run_dir / "map-picker-chosen.png"
        commit = _map_picker_commit_point(chosen, bounds) if screenshot(chosen) else None
        if commit is None:
            refusal = (f"[setup] map_type: {label} was clicked but the Select Map "
                       "button was not readable")
            break
        focus_game(GAME_SIDE, GAME_FRACTION)
        click_at(*commit)
        park_setup_pointer(bounds)
        time.sleep(1.5)
        # The Create Game row is the only witness that counts: the panel can
        # highlight a tile and still commit nothing.
        #
        # ⚠⚠ AND THE ROW CANNOT BE READ WHILE THE BROWSER IS STILL UP. With the
        # panel open there is no `Choose Map Type` heading on screen, so
        # `_setup_current_value` falls through to its overlapping band fallback
        # and returns the first map-shaped word it finds — a TILE CAPTION. On
        # run civvis-20260910T184530Z that reported the row as `Lakes.lua` while
        # the browser was still open and nothing had been committed at all.
        for settle in (0.0, 1.5):
            if settle:
                time.sleep(settle)
            verified = run_dir / "map-picker-selected.png"
            selected = None
            browser_open = None
            if not screenshot(verified):
                continue
            browser_open = _map_picker_open(verified, bounds)
            if browser_open:
                continue
            selected = _setup_current_value(verified, bounds, "map_type")
            if selected is not None and selected[0] == map_script:
                if panel_out is not None:
                    panel_out["shot"] = verified
                print(f"[setup] map_type: selected and verified {label} "
                      f"at wheel step {step}", flush=True)
                return True
        if browser_open:
            refusal = (f"[setup] map_type: {label} was clicked but the SELECT MAP "
                       "browser is still open, so nothing was committed")
        else:
            refusal = (f"[setup] map_type: {label} was committed but the row still "
                       f"reads {selected[0] if selected else 'nothing readable'}")
        break
    else:
        refusal = (f"[setup] map_type: {label} was not found in the "
                   f"{MAP_PICKER_SCROLL_STEPS} wheel steps of the SELECT MAP browser")

    # Leave the panel rather than abandoning the game on top of it: the next
    # attempt needs a Create Game screen to photograph, not a browser nobody
    # closed. Only if we are still in it -- a commit that took but did not
    # register has already returned us, and `Back` there is a different control.
    parting = run_dir / "map-picker-parting.png"
    if screenshot(parting):
        if _map_picker_open(parting, bounds):
            back = _map_picker_labels(parting, bounds, "Back")
            if back:
                focus_game(GAME_SIDE, GAME_FRACTION)
                click_at(*back[0])
            else:
                press_escape(1)
        else:
            # The recovery capture can be the first readable frame after a
            # successful commit. Keep that proof instead of restarting setup.
            selected = _setup_current_value(parting, bounds, "map_type")
            if selected is not None and selected[0] == map_script:
                if panel_out is not None:
                    panel_out["shot"] = parting
                print(f"[setup] map_type: verified {label} on the recovery frame",
                      flush=True)
                return True
    print(refusal, flush=True)
    return False


def select_requested_leader(bounds: tuple[int, int, int, int], leader: str | None,
                            run_dir: Path, panel: Path | None = None,
                            panel_out: dict | None = None,
                            hint_dir: Path | None = None) -> bool:
    """Select and visually verify a leader from Firaxis's DLC-dependent list.

    ``panel`` and ``panel_out`` are `set_dropdown`'s: the first read of the
    closed picker comes from a capture another row already proved on.
    ``hint_dir`` holds `LEADER_HINT_FILE`; without one the whole roster is
    walked from the top, as it always was.
    """
    if leader is None:
        return True
    label = leader_display_name(leader)
    x, y, w, h = bounds
    closed_shot = run_dir / "leader-picker-closed.png"
    open_shot = run_dir / "leader-picker-open.png"

    for attempt in range(1, LEADER_PICKER_OPEN_ATTEMPTS + 1):
        if attempt == 1 and panel is not None and panel.is_file():
            closed = panel
        else:
            closed = closed_shot
            if not screenshot(closed):
                print(f"[setup] leader picker frame was unreadable (attempt {attempt}); "
                      "retrying without guessing", flush=True)
                continue
        # If the preceding click took a little longer than its screenshot,
        # reusing a newly readable open list is safer than clicking the field
        # again and potentially toggling it closed.
        if attempt > 1 and _leader_picker_open(closed, bounds):
            print(f"[setup] leader list opened after an unreadable frame "
                  f"(attempt {attempt})", flush=True)
            break
        current = _setup_current_leader(closed, bounds, label)
        if current is None:
            print(f"[setup] leader value was not readable (attempt {attempt})",
                  flush=True)
            continue
        current_label, current_point = current
        if _normalized_label(current_label) == _normalized_label(label):
            if panel_out is not None:
                panel_out["shot"] = closed
            print(f"[setup] leader: already verified {label} ({leader})", flush=True)
            return True
        click_at(*current_point)
        time.sleep(1.2)
        if not screenshot(open_shot):
            print(f"[setup] leader picker frame was unreadable after its click "
                  f"(attempt {attempt}); retrying without guessing", flush=True)
            continue
        if _leader_picker_open(open_shot, bounds):
            break
        print(f"[setup] leader list did not open (attempt {attempt})", flush=True)
    else:
        return False

    def reset_wheel() -> None:
        # Firaxis retains the list's scroll position between openings. Reset
        # to A first; otherwise a retry can begin at Victoria and never
        # encounter Jadwiga. Thirteen -30 wheel ticks only reached Harald on
        # this install, so retain that overlapping step but cover the entire
        # installed roster.
        macos_input.move(int(x + w * SETUP_X), int(y + h * 0.55))
        macos_input.scroll(LEADER_SCROLL_RESET)
        time.sleep(1.0)

    def step_wheel() -> None:
        macos_input.move(int(x + w * SETUP_X), int(y + h * 0.55))
        macos_input.scroll(LEADER_SCROLL_AMOUNT)
        time.sleep(0.8)

    def scan(first: int, last: int) -> bool | None:
        """Photograph steps ``first``..``last-1``; None when the leader is not there."""
        for scroll_step in range(first, last):
            shot = run_dir / f"leader-picker-{scroll_step:02d}.png"
            screenshot(shot)
            observations = _leader_ocr(shot, bounds)
            match = _leader_observation(observations, label, bounds)
            if match is not None:
                point = _observation_point(match)
                screen = desktop_size()
                if point is None or screen is None:
                    return False
                # Use the stable centre of the picker column and only OCR's row.
                click_at(int(x + w * SETUP_X), int(point[1] * screen[1]))
                time.sleep(1.2)
                selected_shot = run_dir / "leader-selected.png"
                screenshot(selected_shot)
                selected = _leader_ocr(selected_shot, bounds, top=0.20, bottom=0.36)
                if _leader_observation(selected, label, bounds, selected=True) is not None:
                    write_leader_hint(hint_dir, leader, scroll_step)
                    if panel_out is not None:
                        panel_out["shot"] = selected_shot
                    print(f"[setup] leader: selected and verified {label} ({leader})",
                          flush=True)
                    return True
                print(f"[setup] leader click did not select {label}", flush=True)
                return False
            step_wheel()
        return None

    reset_wheel()
    hinted = read_leader_hint(hint_dir, leader)
    if hinted:
        for _ in range(hinted):
            step_wheel()
        print(f"[setup] leader: wheel walked to step {hinted}, where the last game "
              f"found {label}", flush=True)
        result = scan(hinted, min(hinted + LEADER_HINT_WINDOW, LEADER_SCROLL_STEPS))
        if result is not None:
            return result
        print(f"[setup] leader: {label} is not at step {hinted} any more; walking the "
              "whole roster", flush=True)
        reset_wheel()
    result = scan(0, LEADER_SCROLL_STEPS)
    if result is not None:
        return result

    press_escape(1)
    print(f"[setup] requested leader {label} ({leader}) was not in the picker", flush=True)
    return False


#: Civilization VI's own confirmation when its Quit menu is used from inside a
#: game or the Create Game screen.
EXIT_DIALOG_HEADING = "Exit To Desktop"
EXIT_DIALOG_CANCEL = "Cancel"


def confirm_exit_dialog(run_dir: Path | None = None) -> bool:
    """Click OK on the EXIT TO DESKTOP confirmation, if it is on screen.

    ★★★★★ THE POLITE QUIT ASKS A QUESTION AND NOTHING WAS ANSWERING IT.
    `civ6_env.request_macos_quit()` clicks *Quit Civilization VI* in the game's
    menu; from inside a game or the Create Game screen that raises this modal
    rather than exiting. The SIGTERM that follows cannot get through a modal and
    `quit_game` rightly will not escalate to SIGKILL, so the process sits there
    and the supervisor reports `LANE STALLED ... it needs an operator`. It
    needed one twice on 2026-09-10, and both times the fix was a single click.

    ⚠⚠ OK CANNOT BE FOUND BY OCR. `_menu_label_matches` demands an exact match
    for a label under ten characters and `OK` is two, so it never matches --
    which is also why the heading and Cancel are read instead. The dialog is
    symmetric: the heading sits on the centre line and OK and Cancel straddle
    it, so OK is Cancel mirrored about the heading.

    Measured twice on 2026-09-10 against live frames: heading x=433 with Cancel
    (480, 334) gives (386, 334); heading x=431 with the same Cancel gives
    (382, 334). Both exited the game at once. `(385 + 480) / 2 = 432.5` lands on
    the heading, which is what says the mirror is the rule rather than a lucky
    constant.

    ⚠ The full-desktop OCR pass reads the heading but NOT the buttons -- they
    are too small at 1x. `_observed_label_points` falls through to the enlarged
    crop, which is the pass that finds `Cancel`; a reimplementation that only
    called `recognize` returned nothing and clicked nothing.
    """
    bounds = game_window()
    if bounds is None:
        return False
    shots = run_dir if run_dir is not None else Path(tempfile.gettempdir())
    shot = shots / "exit-dialog.png"
    if not screenshot(shot):
        return False
    heading = _observed_label_points(shot, EXIT_DIALOG_HEADING, bounds)
    cancel = _observed_label_points(shot, EXIT_DIALOG_CANCEL, bounds)
    if not heading or not cancel:
        return False
    x, y, w, h = bounds
    confirm = (2 * heading[0][0] - cancel[0][0], cancel[0][1])
    if not (x <= confirm[0] <= x + w and y <= confirm[1] <= y + h):
        # A mirror that lands outside the game window is not this dialog.
        return False
    focus_game(GAME_SIDE, GAME_FRACTION)
    click_at(*confirm)
    print(f"[setup] answered the EXIT TO DESKTOP confirmation at {confirm}",
          flush=True)
    return True


#: Distinct main-menu rows (`MAIN_MENU_LABELS`), Single Player among them, a
#: capture must show inside the game window to read as the main menu. A real
#: menu shows about eight; one row on its own is a coincidence. Single Player
#: is required because two of the others are headings elsewhere too: the Load
#: Game page reads "Game Options" and "Additional Content" above a save's
#: settings and its DLC list (civvis-20261115T110627Z-cont1, startup-wait2-1).
MAIN_MENU_MIN_ROWS = 2


def _main_menu_rows(path: Path, bounds: tuple[int, int, int, int]) -> set[str]:
    """The main menu's own rows read inside the game window of a capture.

    Both window passes are read, the window itself and the enlarged menu crop,
    and an observation counts only where its centre lies inside ``bounds``:
    the window pass falls back to the whole desktop when it cannot crop, so
    the position, not the pass, is what keeps the rest of the desktop out.
    """
    screen = desktop_size()
    if screen is None:
        return set()
    screen_w, screen_h = screen
    x, y, w, h = bounds
    rows: set[str] = set()
    for observation in (_menu_ocr_observations(path, bounds)
                        + _menu_crop_ocr(path, bounds)):
        point = _observation_point(observation)
        if point is None:
            continue
        px, py = point[0] * screen_w, point[1] * screen_h
        if not (x <= px <= x + w and y <= py <= y + h):
            continue
        text = str(observation.get("text", ""))
        rows.update(label for label in MAIN_MENU_LABELS
                    if _menu_label_matches(text, label))
    return rows


def _main_menu_visible(path: Path, bounds: tuple[int, int, int, int] | None) -> bool:
    """Whether a desktop capture shows Firaxis's main menu in the game window.

    ⚠⚠ "SINGLE PLAYER" IS NOT ONLY ON THE MAIN MENU. This read used to be one
    "Single Player" anywhere in the whole desktop capture, and the desktop also
    holds the CIVVIS mirror, whose turn box reads "POV: Single Player" all game,
    and the terminals, which print whatever their agents are reading. Live
    Immortal civvis-20261115T225114Z stalled at turn 60 of 160 with seven
    cities; its stalled-1.png shows the game on its map, and the one
    "Single Player" Vision read in it sits at x=0.557 of the desktop -- the
    mirror's turn box, right of the 864-point game window. The stall read it
    as the main menu and ended a healthy game the rescue was there to keep.
    The other callers saw the same thing: re-read over 173 captures of 40
    runs of 2026-11-15, the old read called 23 of 35 Create Game pages, 27 of
    39 setup pages and two Firaxis logo screens the main menu.

    So the menu is read only inside ``bounds``, the game window, and only when
    Single Player and `MAIN_MENU_MIN_ROWS` of its rows in all are there. On
    the same captures that calls none of those the menu, and still reads 35 of
    39 first menu captures (the other four: two logos, two menus still fading
    in with only Single Player drawn) and all 37 Single Player submenus. No
    window, no menu: without the bounds nothing tells the menu from the mirror.
    """
    if bounds is None:
        return False
    rows = _main_menu_rows(path, bounds)
    return "single player" in rows and len(rows) >= MAIN_MENU_MIN_ROWS


def stall_screen_is_main_menu(shot: Path,
                              bounds: tuple[int, int, int, int] | None) -> bool:
    """Whether a stall's photograph shows Firaxis's main menu.

    A stalled run whose screen is the main menu has lost its game session, so
    no dialogue rescue can bring the turn back. Live King
    civvis-20261003T161112Z loaded turn 1 at 16:13:47Z, then sat on the main
    menu while the agent awaited it for ten minutes, until the climb's frozen
    clock would have killed it at fifteen. Ending the attempt on the first
    photograph hands it straight to the climb, which restarts a game frozen
    before turn 20 and reloads the newest autosave of a later one.

    ``bounds`` is the game window at the stall; see `_main_menu_visible` for
    why the menu is read only there. Without it the stall is rescued as any
    other: a wrong "menu" ends a live game, a wrong "not menu" costs only the
    bounded rescue.
    """
    return _main_menu_visible(shot, bounds)


#: The main menu's own rows. The enlarged menu crop reads them on every real
#: menu capture, with or without the promo banner beside them.
MAIN_MENU_LABELS = ("single player", "multiplayer", "game options",
                    "additional content", "tutorial", "benchmark",
                    "world builder", "exit to desktop")


def _intro_screen_visible(path: Path, bounds: tuple[int, int, int, int]) -> bool:
    """Whether a screenshot shows text but none of the main menu's own rows.

    ★★ THE FIRST MENU READ OF ALMOST EVERY GAME WAS AN INTRO SCREEN. The
    launcher's log-backed "main menu reached" fires while Civ VI is still on
    its logos or its copyright splash. With the Single Player label unreadable
    the row fallback took their lines for menu rows -- the splash's legal
    text as nine (`menu read at 0.450 (pitch 0.051, 9 rows)`, 10 of the 14
    game starts of 2026-10-04, G64/G65), the Firaxis Games logo's swirl as
    six (`menu read at 0.406 (pitch 0.104, 6 rows)`, G67) -- clicked "Single
    Player" on it, opened nothing, and spent the submenu poll's twenty
    seconds before attempt two found the real menu.

    The enlarged menu crop -- inside the game window by construction, so a
    terminal elsewhere on the desktop cannot stall a real menu, and already
    paid for by the label search that just missed (`_menu_crop_ocr` is cached
    per capture) -- reads "FIRAXIS | GAMES" on the logo and the legal text on
    the splash, and at least one menu row on every real menu. So text with
    no menu row in it is an intro screen to wait out. A crop that read
    nothing at all is unreadable, not an intro, and keeps the row fallback a
    host without vision depends on.
    """
    texts = [str(observation.get("text", "")).lower()
             for observation in _menu_crop_ocr(path, bounds)]
    if not texts:
        return False
    return not any(label in text for text in texts for label in MAIN_MENU_LABELS)


def _menu_ocr_observations(path: Path,
                           bounds: tuple[int, int, int, int] | None = None) -> list[dict]:
    """Return menu OCR observations, treating an unreadable capture as empty.

    Vision occasionally receives a PNG that ``screencapture`` created while the
    window was resizing, but whose image dimensions are zero.  That is a
    transient screen-read failure: menu callers already poll when a label is
    absent, so ending the whole game attempt instead of returning no labels
    discards a healthy launch before turn one.
    """
    try:
        return recognize_once(path, bounds)
    except macos_ocr.OCRUnavailable as error:
        print(f"[ocr] menu capture {path.name} is unreadable ({error}); "
              "treating this poll as empty", flush=True)
        return []


def _observed_label_point(path: Path, label: str,
                          bounds: tuple[int, int, int, int],
                          strip: tuple[float, float, float, float] | None = None,
                          ) -> tuple[int, int] | None:
    """Read a visible menu label center inside the game window."""
    points = _observed_label_points(path, label, bounds, strip=strip)
    return points[0] if points else None


def _observed_label_points(path: Path, label: str,
                           bounds: tuple[int, int, int, int],
                           strip: tuple[float, float, float, float] | None = None,
                           ) -> list[tuple[int, int]]:
    """Read every matching visible label center inside the game window.

    ``strip`` names one more window region (left/top/right/bottom fractions) to
    crop and enlarge when both standard passes miss — for labels that live
    outside the general menu band, like the Start Game button at the panel's
    bottom edge.
    """
    screen = desktop_size()
    if screen is None:
        return []
    screen_w, screen_h = screen
    x, y, w, h = bounds
    def collect(observations: list[dict]) -> list[tuple[int, int]]:
        found = []
        for observation in observations:
            if not _menu_label_matches(str(observation.get("text", "")), label):
                continue
            point = _observation_point(observation)
            if point is None:
                continue
            px, py = int(point[0] * screen_w), int(point[1] * screen_h)
            if x <= px <= x + w and y <= py <= y + h:
                found.append((px, py))
        return found

    points = collect(_menu_ocr_observations(path, bounds))
    if not points:
        points = collect(_menu_crop_ocr(path, bounds))
    if strip is not None:
        # ⚠⚠⚠ THE STRIP RAN ONLY WHEN THE EARLIER PASSES FOUND *NOTHING*, WHICH
        # IS NEVER ON THE SCREEN IT WAS WRITTEN FOR.
        #
        # `LOAD_GAME_ACTION_STRIP` exists because the full-screen pass and the
        # general menu crop both miss the small Load Game BUTTON on the bottom
        # edge. But the same screen carries a large LOAD GAME HEADING, which
        # every pass reads easily — so `points` came back non-empty, the strip
        # pass was skipped, and the caller then rejected the screen with "only
        # the Load Game heading is visible". The repair could not run on the
        # only screen that needed it.
        #
        # Live, 2026-08-30: the first autosave reload the watchdog handoff ever
        # produced (`civvis-20260830T112732Z-cont1`) died exactly there.
        # `load-selected-attempt2.png` shows `civvis-resume` SELECTED, the
        # preview reading TURN 75 Renaissance Era, and the blue Load Game button
        # plainly rendered at the bottom of the panel.
        #
        # So run the strip whenever nothing has been found INSIDE it — the band
        # it covers is exactly the band the earlier passes are unreliable in.
        # When the button was already read, this costs nothing; the extra OCR is
        # spent only on the screens that were failing.
        strip_top = bounds[1] + int(bounds[3] * strip[1])
        if not any(point[1] >= strip_top for point in points):
            for point in collect(
                    _menu_crop_ocr(path, bounds, strip=strip, tag="strip")):
                if point not in points:
                    points.append(point)
    return points


def dismiss_connection_issue(path: Path, bounds: tuple[int, int, int, int]) -> bool:
    """Acknowledge the observed 2K connection notice before reading a menu."""
    titles = _observed_label_points(path, "Connection Issue", bounds)
    if len(titles) != 1:
        return False
    bodies = _observed_label_points(
        path, "A connection to Civilization VI could not be established.", bounds)
    buttons = _observed_label_points(path, "OK", bounds)
    if len(bodies) != 1 or len(buttons) != 1:
        return False
    title, body, button = titles[0], bodies[0], buttons[0]
    x, y, w, h = bounds
    if not (x + w * .25 <= title[0] <= x + w * .75
            and y + h * .2 <= title[1] <= y + h * .8
            and title[1] < body[1] < button[1] <= title[1] + h * .3
            and abs(button[0] - title[0]) <= w * .15):
        return False
    click_at(*button)
    print("[startup] acknowledged the visible 2K connection issue", flush=True)
    return True


def _main_menu_point(path: Path, bounds: tuple[int, int, int, int]) -> tuple[int, int] | None:
    """Read the Single Player row center instead of assuming a window-height ratio."""
    return _observed_label_point(path, "Single Player", bounds)


def _settled_main_menu_point(path: Path, bounds: tuple[int, int, int, int]
                             ) -> tuple[int, int] | None:
    """Single Player as the bootstrap may click it: drawn, not still fading in.

    ★ A ROW STILL FADING IN READS AS A LABEL AND TAKES NO CLICK. Civ VI fades
    the top menu in over the background art. In civvis-20261104T063240Z the
    enlarged-crop pass read the half-drawn row as ``Ingle Playe`` (two edits
    from "Single Player", so `_menu_label_matches` accepted it) at x=404, the
    full-window pass read no menu row at all, and the settled row sits at 408.
    The click landed before the menu took input, and the submenu poll spent
    its twenty seconds on nothing (configured at 93.8 s).

    Re-reading all 102 label clicks with a surviving frame (2026-11-03..04):
    every one of the 99 that opened the submenu was read EXACTLY by the
    full-window pass; the only crop-only, inexact read was this miss. So the
    full pass keeps its edit tolerance (the "Single Plaver" misreads it was
    written for), the crop pass licenses a click only on an exact read, and a
    crop-only near miss waits one poll for the row to finish drawing. Both
    passes are cached per capture, so this costs no OCR.
    """
    point = _main_menu_point(path, bounds)
    if point is None:
        return None
    if any(_menu_label_matches(str(observation.get("text", "")), "Single Player")
           for observation in _menu_ocr_observations(path, bounds)):
        return point
    wanted = _normalized_label("Single Player")
    if any(_observed_menu_label(str(observation.get("text", ""))) == wanted
           for observation in _menu_crop_ocr(path, bounds)):
        return point
    print("[setup] Single Player is only partly drawn; waiting for the menu "
          "to finish fading in", flush=True)
    return None


def _create_game_stall_controls(
    path: Path, bounds: tuple[int, int, int, int],
) -> create_game_stall.Controls | None:
    """Read the exact heading and action in separate bands of the same frame."""
    desktop = desktop_size()
    if desktop is None:
        return None

    def exact_points(observations, label, band):
        points = set()
        for observation in observations:
            if _normalized_label(str(observation.get("text", ""))) != label:
                continue
            raw = _observation_point(observation)
            if raw is not None:
                at = (int(raw[0] * desktop[0]), int(raw[1] * desktop[1]))
                if create_game_stall.in_band(at, bounds, band):
                    points.add(at)
        return points

    try:
        # The OCR fallback can write an enlarged crop. This extra probe must
        # not leave additional crops in the run's intro screenshot archive.
        with tempfile.TemporaryDirectory(prefix="civvis-create-game-proof-") as scratch:
            copied = Path(scratch) / path.name
            shutil.copyfile(path, copied)
            observations = _menu_ocr_observations(copied, bounds)
            headings = exact_points(observations, "creategame", create_game_stall.CREATE_GAME_HEADING)
            if not headings:
                headings = exact_points(_menu_crop_ocr(copied, bounds), "creategame",
                                        create_game_stall.CREATE_GAME_HEADING)
            if len(headings) != 1:
                return None
            buttons = exact_points(observations, "startgame", START_GAME_STRIP)
            if not buttons:
                buttons = exact_points(_menu_crop_ocr(copied, bounds, strip=START_GAME_STRIP,
                                                      tag="stranded-start"), "startgame", START_GAME_STRIP)
            return (next(iter(headings)), next(iter(buttons))) if len(buttons) == 1 else None
    except (OSError, ValueError, macos_ocr.OCRUnavailable):
        return None


def return_to_main_menu(bounds: tuple[int, int, int, int], run_dir: Path,
                        attempt: int, *, allow_initial_back=None) -> bool | None:
    """Back out of setup dialogs and prove the main menu is visible.

    A setup failure may leave the leader list, map picker, or Create Game page
    open. Retrying the main-menu coordinates from any of those screens changes
    an unrelated setting. Only a screenshot showing the main menu inside the
    game window licenses another bootstrap attempt.

    Early recovery uses a fresh first frame. If its guard rejects that frame,
    return None without a click and let the ordinary startup wait continue.
    """
    x, y, w, h = bounds
    for depth in range(4):
        shot = run_dir / f"recover-attempt{attempt}-{depth}.png"
        captured = screenshot(shot)
        if depth == 0 and allow_initial_back is not None and not captured:
            return None
        if _main_menu_visible(shot, bounds):
            return True
        if depth == 0 and allow_initial_back is not None and not allow_initial_back(shot):
            return None
        click_at(int(x + w * BACK[0]), int(y + h * BACK[1]))
        time.sleep(1.5)
    shot = run_dir / f"recover-attempt{attempt}-final.png"
    screenshot(shot)
    return _main_menu_visible(shot, bounds)


def _recover_stalled_create_game(
    path: Path, bounds: tuple[int, int, int, int], run_dir: Path, attempt: int,
    watcher: create_game_stall.CreateGameStall, board_ready,
) -> bool | None:
    """Retry only when a fresh frame still agrees immediately before Back."""
    now = time.monotonic()
    if not watcher.due(now) or not watcher.observe(now, _create_game_stall_controls(path, bounds)):
        return None
    if board_ready() or not env.game_pids():
        watcher.reset()
        return None

    def allow_initial_back(fresh: Path) -> bool:
        matched = watcher.agrees(_create_game_stall_controls(fresh, bounds))
        return matched and not board_ready() and bool(env.game_pids())

    recovered = return_to_main_menu(bounds, run_dir, attempt, allow_initial_back=allow_initial_back)
    watcher.reset()
    if recovered is not None:
        print(f"attempt {attempt}: confirmed a stuck Create Game page during "
              "intro polling; checked the usual route back to the main menu",
              file=sys.stderr, flush=True)
    return recovered


def _loading_probe(run_dir: Path, attempt: int, patience: dict, grant: float,
                   bounds: tuple[int, int, int, int] | None = None):
    """Answer "is the game still somewhere other than the main menu?".

    The startup gate needs to tell a slow map generation from a click that did
    nothing, and those look identical in the log -- both are silent. They do not
    look identical on the SCREEN: a launched game is on a loading or in-game
    view, and a missed click leaves Single Player sitting right where it was.

    The same `_main_menu_visible` read that licenses a retry answers it, so this
    adds no new way to be wrong: a false "menu" costs one early give-up that the
    caller was about to make anyway, and a false "not menu" costs one more
    budget. Each call keeps its screenshot, numbered by the wait it belongs to,
    so a run that dies here can be looked at afterwards.

    ⚠⚠ A MISSED CLICK HAS A SECOND RESTING PLACE, and the sentence above missed
    it. Setup does not return to Single Player when `Start Game` fails to take
    -- it stays on the CREATE GAME page, which is neither the main menu nor a
    game, so the menu read above says "not menu" and the caller waits out its
    whole budget on a screen that will never change on its own.

    Observed 2026-08-31 on run `civvis-20260831T025125Z`, the FIRST science-lane
    attempt after the goal was set. Every value was selected and verified --

        [setup] difficulty: selected and verified King
        [setup] leader:     selected and verified Trajan (LEADER_TRAJAN)

    -- and then 480s of "silent, but the main menu is gone" while two desktop
    captures eight minutes apart both show Create Game with `Start Game` still
    sitting there unpressed, and 60 leader-intro frames looking for a modal that
    cannot open. The attempt cost ~15 minutes and 207 screenshots to produce
    nothing.

    So the page is proved the same way the launch click was licensed: by reading
    `Start Game` where it lives. `bounds` is optional only so an old call site
    keeps working; without it neither read runs (the menu is read only inside
    the game window), and the wait is bounded by ``patience`` alone.

    ``patience`` is spent from ONE pool shared by every attempt, because the
    per-wait hard bound alone does not bound the bootstrap: 16 attempts each
    allowed six budgets is over three hours of a screen that is neither a menu
    nor a game. A shared pool keeps the worst case to a single extra bound no
    matter how the attempts divide it, and a game that really is generating a
    map only ever needs it once.
    """
    looks = {"n": 0}

    def still_loading() -> bool:
        looks["n"] += 1
        shot = run_dir / f"startup-wait{attempt}-{looks['n']}.png"
        screenshot(shot)
        if _main_menu_visible(shot, bounds):
            print(f"attempt {attempt}: the main menu is back after "
                  f"{looks['n']} silent wait(s) -- the launch did not take",
                  file=sys.stderr)
            return False
        if bounds is not None and _observed_label_point(
                shot, "Start Game", bounds, strip=START_GAME_STRIP) is not None:
            # Still on Create Game: the launch click did not take. Waiting
            # cannot fix this -- the page does not advance by itself.
            print(f"attempt {attempt}: still on the Create Game page after "
                  f"{looks['n']} silent wait(s) -- Start Game did not take",
                  file=sys.stderr)
            return False
        if patience["left"] < grant:
            print(f"attempt {attempt}: the main menu is gone but nothing has "
                  f"loaded in {patience['spent']:.0f}s of waiting -- this is "
                  "not a map still generating", file=sys.stderr)
            return False
        patience["left"] -= grant
        patience["spent"] += grant
        print(f"attempt {attempt}: silent, but the main menu is gone -- the "
              f"game is still coming up (wait {looks['n']}, "
              f"{patience['left']:.0f}s of patience left)")
        return True

    return still_loading


def configure_and_start(bounds: tuple[int, int, int, int], args: argparse.Namespace,
                        run_dir: Path, fault: dict | None = None) -> bool:
    """Set this run's game up on the Create Game screen and start it.

    ``fault``, when given, is told that the leader was the row that would not
    verify (``fault["step"] = "leader"``): `bootstrap_game` bounds that one
    failure apart from the rest (`LEADER_UNVERIFIED_ROUNDS`).

    The agent's first report from inside the game remains the check on the VALUES
    -- it names the difficulty, map size and speed the game actually has, so a
    misclick shows up as a run that says so rather than a Deity result quietly
    recorded as Settler.

    ⚠ But that readback was never sufficient on its own, and this used to say it
    was. It can only report what the setting IS; it cannot undo what a stray click
    changed on the way. On a Small map the option click landed on the Dramatic Ages
    toggle -- see `set_dropdown`, which now verifies the list opened and declines to
    click at all rather than click blind.
    """
    # Each row starts from the capture the previous row proved on, and the OCR
    # of one capture is paid once, so a row that is already right costs neither
    # a capture nor a recognizer pass. The first row takes its own capture.
    panel: dict = {"shot": None}
    # ★★★★★ THE MAP IS SET HERE, AND IT IS SET THE SAME WAY AS EVERY OTHER ROW.
    #
    # `MapScript` in the baked config is ignored -- the FrontEnd context that would
    # read it never loads on this install -- so a game plays whatever the Create Game
    # panel says, and for a long time that was Continents for every run whatever was
    # asked for. On Continents a seat can start ALONE: one run reached turn 118 with
    # `met = 0` and first contact at turn 130, which is far too late for domination,
    # a lane that needs three capitals.
    #
    # An earlier attempt at this WAS reverted, and correctly: it clicked a guessed
    # row index, four consecutive attempts logged "no game started", and no `seat`
    # event ever arrived. The revert asked for two things before it came back --
    # "OCR on the dropdown rows, or reading the selected value back off the screen
    # before committing to Start Game". Both are done now: the option is located by
    # its rendered label and the Create Game row is re-read afterwards, and an
    # unverified coordinate is refused rather than clicked.
    #
    # ⚠ But the map row is NOT a dropdown, which is the part the revert did not know
    # and the reason a guessed index broke setup outright: it opens the `SELECT MAP`
    # browser. `select_requested_map` drives that panel.
    #
    # The map is also the axis with the strongest check on the far side: the mod
    # reports `MapConfiguration.GetScript()` in the `seat` event and
    # `seat_matches_requested` compares it to `--map`, so a game that generated a
    # different script is `configured = False` and is refused from inside the
    # running game on the first attempt.
    #
    # Map type is chosen BEFORE map size: the size list is the one the chosen script
    # offers, so ordering it this way verifies the size against the final map.
    #
    # ⚠ AND IT IS NOT SET THE SAME WAY. Three of these four rows are dropdowns; the
    # map row opens the full `SELECT MAP` browser instead, which is why it needs
    # `select_requested_map` and why `set_dropdown` could never do it. That
    # function's header records what the panel actually is.
    def set_row(name: str, value: str) -> bool:
        if name == "map_type":
            return select_requested_map(bounds, value, run_dir,
                                        panel=panel["shot"], panel_out=panel)
        return set_dropdown(bounds, name, value, run_dir, panel=panel["shot"],
                            panel_out=panel)

    for name, value in (("difficulty", args.difficulty),
                        ("map_type", args.map),
                        ("map_size", args.map_size),
                        ("speed", args.speed)):
        if not set_row(name, value):
            print(f"[setup] {name} was NOT set; refusing to start an unverified game",
                  flush=True)
            return False
    if not select_requested_leader(bounds, args.leader, run_dir, panel=panel["shot"],
                                   panel_out=panel, hint_dir=run_dir.parent):
        print("[setup] requested leader was NOT selected; refusing to start", flush=True)
        if fault is not None:
            fault["step"] = "leader"
        return False
    if not clear_game_modes(bounds, run_dir, list(getattr(args, "game_mode", []) or [])):
        print("[setup] a game mode is still on; refusing to start", flush=True)
        return False
    setup_shot = run_dir / "setup.png"
    captured = screenshot(setup_shot)
    start_point = None
    if captured or setup_shot.is_file():
        start_point = _observed_label_point(setup_shot, "Start Game", bounds,
                                            strip=START_GAME_STRIP)
    # `panel["shot"]` is the last full desktop frame whose setup values and leader
    # were already read back successfully.  A ScreenCaptureKit miss can remove the
    # final frame even though the Create Game page has not changed; reopening or
    # guessing the button at that point loses a valid launch.  Reuse that proven
    # same-page frame as a read-only fallback.  It is still OCR that licenses the
    # click, and the frame is copied under the canonical name for post-run audit.
    if start_point is None:
        fallback = panel.get("shot")
        if isinstance(fallback, Path) and fallback.is_file() and fallback != setup_shot:
            start_point = _observed_label_point(fallback, "Start Game", bounds,
                                                strip=START_GAME_STRIP)
            if start_point is not None:
                try:
                    shutil.copyfile(fallback, setup_shot)
                except OSError:
                    pass
                print(f"[setup] final frame was unreadable; reusing the last verified "
                      f"setup frame ({fallback.name})", flush=True)
    if start_point is None:
        print("[setup] Start Game was NOT visible; refusing to launch",
              file=sys.stderr)
        return False
    # OCR and the preceding setup clicks can leave another desktop window
    # frontmost. Make the target application key immediately before sending
    # the launch event; otherwise a correct screen coordinate can be consumed
    # by the browser beside the game.
    focus_game(GAME_SIDE, GAME_FRACTION)
    click_at(*start_point)
    return True


def note_leader_unverified(leader: str | None, rounds: int, attempt: int) -> dict:
    """Say that the requested leader ended the launch, and return the fault.

    The fault is what `_play` exits `EXIT_LEADER_UNVERIFIED` on and writes into
    the summary; see `LEADER_UNVERIFIED_ROUNDS` for why a further round is not
    played.
    """
    label = leader_display_name(leader) if leader else None
    print(f"attempt {attempt}: requested leader {label} ({leader}) could not be verified "
          f"on the Create Game screen in {rounds} setup rounds; ending this launch "
          f"({LEADER_UNVERIFIED_REASON}) instead of repeating the same read",
          file=sys.stderr, flush=True)
    return {"reason": LEADER_UNVERIFIED_REASON, "leader": leader, "label": label,
            "rounds": rounds}


def leader_unverified_fault(args: argparse.Namespace) -> dict | None:
    """The fault `bootstrap_game` recorded when the leader ended the launch."""
    fault = getattr(args, "setup_fault", None)
    if isinstance(fault, dict) and fault.get("reason") == LEADER_UNVERIFIED_REASON:
        return fault
    return None


def leader_unverified_summary(tag: str, config: dict, state: dict, fault: dict) -> dict:
    """The record of a launch that ended on an unverifiable leader.

    A `partial_summary` in every field the ledger reads (no turn was played,
    and `partial` keeps it out of the finished-game tallies exactly as a
    stopped launch is), but with its own `reason` instead of `killed`, and the
    leader and label that could not be read.
    """
    summary = partial_summary(tag, config, state)
    summary.update(reason=LEADER_UNVERIFIED_REASON, leader_asked=fault.get("leader"),
                   leader_label=fault.get("label"), setup_rounds=fault.get("rounds"))
    return summary


def bootstrap_game(tail: watch.LogTail, on_event, run_dir: Path,
                   args: argparse.Namespace, verify_s: float = 120.0) -> bool:
    """Start *a* game from the main menu, so the agent has a context to work in.

    This is the one place a click is still needed. A mod's FrontEnd context
    does not load on this build, so nothing of ours runs at the main menu and
    the game cannot be configured before it starts. The agent handles the rest:
    the game started here carries no settings marker, so it reconfigures and
    hosts again, and the second game is the one that gets played.

    Clicking is verified rather than assumed. The menu re-lays-out when a
    submenu opens and the window can be a different size than last run, so a
    click that misses is normal; what is not acceptable is a run that proceeds
    to wait an hour for a game that was never started. The agent writing
    anything at all is the proof that a game exists.
    """
    def started(seconds: float, still_loading=None) -> bool:
        return wait_for_agent_start(tail, on_event, seconds,
                                    still_loading=still_loading)

    board_seen = {"value": False}

    def board_is_ready() -> bool:
        """Drain a full log batch and retain the first playable-board proof.

        ``LogTail.poll`` can return loaded, seat, and state together.  Draining
        it here is intentional: returning immediately at ``loaded`` would lose
        the state consumed while the intro probe is yielding, leaving the brain
        waiting on a board the launcher had already seen.
        """
        ready = False
        for event in tail.poll():
            on_event(event)
            if board_event_proves_intro_is_gone(event):
                ready = True
        board_seen["value"] = board_seen["value"] or ready
        return board_seen["value"]

    # One pool of extra waiting for the whole bootstrap, spent only against a
    # screen that shows no main menu. See `_loading_probe`.
    patience = {"left": verify_s * LOADING_PATIENCE, "spent": 0.0}

    # The mod scan lands in Modding.log minutes before the menu can be clicked
    # -- the 2K and Firaxis logos play over the top of it -- so "main menu
    # reached" is not the same as "main menu ready". Rather than guess a settle
    # time, each attempt clicks Single Player and looks for the submenu it
    # should have opened. No submenu means the menu was not up yet, which is a
    # reason to wait, not a reason to give up: an earlier run bailed with "no
    # game window found" while the game was still showing the 2K logo.
    # Consecutive attempts that saw neither a menu nor a submenu. Three in a
    # row means "stuck on a full screen" (the Additional Content screen shows
    # ≤1 row to BOTH readers — indistinguishable from a menu that has not
    # loaded yet), not "still booting"; the BACK click is empty artwork on a
    # genuinely unready menu, so a false strike costs nothing.
    blind_strikes = 0
    unseen_strikes = 0
    # Setup rounds that failed on the leader alone; see `LEADER_UNVERIFIED_ROUNDS`.
    leader_strikes = 0
    for attempt in range(1, BOOTSTRAP_ATTEMPTS + 1):
        focus_game(GAME_SIDE, GAME_FRACTION)
        time.sleep(2.0)
        bounds = game_window()
        if bounds is None:
            unseen_strikes = note_unseen_game_window(unseen_strikes, args.tag)
            if unseen_strikes < 0:
                return False
            print("no game window yet, waiting", file=sys.stderr)
            time.sleep(20.0)
            continue
        unseen_strikes = 0
        x, y, w, h = bounds
        # Make the window key with a click on empty artwork, well clear of the
        # menu: the first click on a background window is consumed activating
        # it, and spending that click on a menu entry loses the entry.
        click_at(int(x + w * 0.15), int(y + h * 0.85))
        time.sleep(1.5)

        # ★ Read the TOP-LEVEL menu off the screen before aiming. The 2026-08
        # "Civ VII" promo banner shifted the whole column ~0.11 of the window
        # DOWN, so the fixed fraction clicked empty artwork ABOVE the menu —
        # sixteen attempts of nothing, a whole batch dead on arrival. The
        # first row is "Single Player" on this build (Continue lives inside
        # the submenu as "Resume"). The fixed fraction stays as the fallback
        # when the read fails, so a vision-less host behaves exactly as before.
        menushot = run_dir / f"menu-attempt{attempt}.png"

        def read_top_menu():
            # `_poll_screen` is the retry loop for this reader.  A full native
            # retry schedule here can consume the whole screen budget before
            # the outer loop gets a second frame, turning a transient capture
            # miss into minutes of setup latency.
            screenshot(menushot, attempts=SETUP_SCREENSHOT_ATTEMPTS)
            point = _settled_main_menu_point(menushot, bounds)
            if point is None and dismiss_connection_issue(menushot, bounds):
                time.sleep(.5)
                return None  # The polling reader takes a fresh menu frame.
            # An intro screen's lines read as menu rows; wait it out on the
            # poll rather than click it (`_intro_screen_visible`).
            if point is None and _intro_screen_visible(menushot, bounds):
                return None
            rows = vision.menu_rows(menushot, bounds) if vision.available() else []
            return (point, rows) if point is not None or len(rows) >= 4 else None

        top = _poll_screen(read_top_menu, budget_s=FIRST_MENU_POLL_BUDGET_S
                           if attempt == 1 else SCREEN_POLL_BUDGET_S,
                           quick_after_s=FIRST_MENU_QUICK_AFTER_S if attempt == 1 else None,
                           quick_poll_s=FIRST_MENU_QUICK_POLL_S if attempt == 1 else None)
        menu_point, toprows = top if top is not None else (None, [])
        sp_y = MENU["single_player"][1]
        pitch = 0.029
        if menu_point is not None:
            sp_y = (menu_point[1] - y) / h
            if len(toprows) >= 2:
                pitch = toprows[1] - toprows[0]
            print(f"attempt {attempt}: Single Player label read at {menu_point}",
                  file=sys.stderr)
        elif len(toprows) >= 4:
            sp_y = toprows[0]
            pitch = toprows[1] - toprows[0]
            menu_point = (int(x + w * MENU["single_player"][0]),
                          int(y + h * sp_y))
            print(f"attempt {attempt}: menu read at {sp_y:.3f} "
                  f"(pitch {pitch:.3f}, {len(toprows)} rows)", file=sys.stderr)
        else:
            print(f"attempt {attempt}: top menu not readable "
                  f"({len(toprows)} rows) -- refusing a blind menu click",
                  file=sys.stderr)
            # ⚠ THE RECOVERY CLICK WAS ITSELF AN UNVERIFIED COORDINATE, which
            # is the one thing this file refuses to do anywhere else -- the
            # branch two lines up says so. `(0.723, 0.177)` is where BACK sits
            # on the setup pages, guessed and clicked blind after three wasted
            # attempts.
            #
            # There is usually nothing to guess. Measured on 2026-08-28,
            # attempts 12-14 of run civvis-20260828T144631Z: the top menu was
            # unreadable because a **SELECT MAP** modal was covering it, and
            # that modal renders "Back" in the same corner, legibly. The
            # screenshots were fine -- 3456x2234, 256 distinct luma values --
            # so this was never an OCR failure, and the harness spent three
            # full-Retina Vision passes (the OCR helper peaked at 379 % CPU)
            # discovering nothing before clicking where it would have anyway.
            #
            # So look for the label first and click what is actually rendered.
            # The guessed ratio stays as the last resort for a screen where
            # even Back cannot be read, which is the case the three-strike
            # counter was really written for.
            back_point = _observed_label_point(menushot, "Back", bounds)
            if back_point is not None:
                print(f"attempt {attempt}: a dialog is covering the menu; "
                      f"clicking the Back it renders at {back_point}",
                      file=sys.stderr)
                click_at(*back_point)
                blind_strikes = 0
                time.sleep(3.0)
                continue
            blind_strikes += 1
            if blind_strikes >= 3:
                print("three blind attempts -- assuming a stuck full screen "
                      "and clicking BACK", file=sys.stderr)
                click_at(int(x + w * 0.723), int(y + h * 0.177))
                blind_strikes = 0
                time.sleep(3.0)
            # Otherwise the poll above has already spent this attempt's budget
            # looking; go straight to the next attempt's focus and click.
            continue
        # ★ A RETRY OFTEN FINDS THE SUBMENU STILL OPEN. Backing out of a
        # failed setup leaves Single Player's submenu up, which shifts the
        # column ~50 pt left, so the label read off that frame is not where it
        # rests — and clicking it closes the submenu: "no submenu" and 25 s
        # lost, twice in each of civvis-20261013T220550Z and ...223558Z. A
        # submenu already showing Create Game is what the click was for.
        already_open = (attempt > 1 and
                        _observed_label_point(menushot, "Create Game", bounds) is not None)
        if already_open:
            print(f"attempt {attempt}: the Single Player submenu is already open",
                  file=sys.stderr)
        else:
            click_at(*menu_point)
            time.sleep(2.5)
        # Read the submenu rather than assume its shape. Which entries it has
        # depends on whether there is a save and a game to resume, so where
        # "Create Game" lands moves between runs. The crop follows the read
        # menu position for the same reason the aim does.
        submenu = run_dir / f"submenu-attempt{attempt}.png"

        def read_submenu():
            screenshot(submenu, attempts=SETUP_SCREENSHOT_ATTEMPTS)
            found = _observed_label_point(submenu, "Create Game", bounds)
            seen = (vision.submenu_rows(submenu, bounds, near=sp_y, pitch=pitch)
                    if vision.available() else [])
            return (found, seen) if found is not None or len(seen) >= 3 else None

        sub = _poll_screen(read_submenu)
        target, rows = sub if sub is not None else (None, [])
        if target is None and len(rows) < 3:
            blind_strikes = blind_strikes + 1 if len(toprows) < 4 else 0
            print(f"attempt {attempt}: no submenu ({len(rows)} rows) -- "
                  f"the menu is not ready yet (blind strike {blind_strikes})",
                  file=sys.stderr)
            if not env.game_pids():
                print("the game exited while starting", file=sys.stderr)
                return False
            if blind_strikes >= 3:
                print("three blind attempts -- assuming a stuck full screen "
                      "and clicking BACK", file=sys.stderr)
                click_at(int(x + w * 0.723), int(y + h * 0.177))
                blind_strikes = 0
                time.sleep(3.0)
            # The poll above already spent this attempt's budget looking.
            continue
        blind_strikes = 0
        if len(rows) > 6:
            # A full-screen LIST -- the Additional Content screen a mis-aimed
            # click can walk into -- not a menu submenu. Its exit is the BACK
            # button at the top right; Escape does nothing there (measured
            # 2026-08-01 on the live screen). The same click is empty artwork
            # on the plain menu, so a false positive is a no-op.
            print(f"attempt {attempt}: {len(rows)} rows is a list screen, not "
                  "a submenu -- clicking BACK", file=sys.stderr)
            click_at(int(x + w * 0.723), int(y + h * 0.177))
            time.sleep(2.0)
            continue
        if target is None and len(rows) >= 3:
            target = (int(x + w * SUBMENU_X), int(y + h * rows[-3]))
        if target is None:
            print(f"attempt {attempt}: Create Game is not visible yet",
                  file=sys.stderr)
            if not env.game_pids():
                print("the game exited while starting", file=sys.stderr)
                return False
            time.sleep(20.0)
            continue
        print(f"create game point: {target} (read from the visible label)")
        click_at(*target)
        time.sleep(2.5)
        screenshot(run_dir / f"create-attempt{attempt}.png")
        fault: dict = {}
        if not configure_and_start(bounds, args, run_dir, fault):
            if fault.get("step") == "leader":
                leader_strikes += 1
                if leader_strikes >= LEADER_UNVERIFIED_ROUNDS:
                    args.setup_fault = note_leader_unverified(
                        getattr(args, "leader", None), leader_strikes, attempt)
                    return False
            print(f"attempt {attempt}: setup could not be verified; backing out",
                  file=sys.stderr)
            if not return_to_main_menu(bounds, run_dir, attempt):
                print("setup recovery could not verify the main menu; refusing "
                      "unsafe coordinate retries", file=sys.stderr)
                return False
            continue
        # Hosting a game opens a leader introduction before the map.  It is a
        # real modal gate on this install, so waiting for agent telemetry here
        # would leave a valid setup stranded behind its Begin Game button.
        # Failure to recognize it remains safe: the lifecycle gate below still
        # refuses to accept auto-close-only startup.
        # The first screenshot can still be the Create Game page while Firaxis
        # opens the post-host modal. Keep proving the exact page for the whole
        # startup window rather than allowing a transient false negative to
        # strand the run behind Begin Game.
        # Probed every second rather than every two, over the same window: the
        # board's arrival ends the probe, and a slower poll was seconds of
        # every new game spent after the game was already there.
        intro_retries = max(8, min(120, int(verify_s)))
        stall_watch = create_game_stall.CreateGameStall(time.monotonic())
        recovered_early = None

        def recover_during_intro(shot: Path, confirmed_board) -> bool:
            nonlocal recovered_early
            recovered_early = _recover_stalled_create_game(
                shot, bounds, run_dir, attempt, stall_watch, confirmed_board)
            return recovered_early is not None or board_seen["value"]

        advance_leader_intro(bounds, args.leader, run_dir, attempt,
                             retries=intro_retries, poll_s=1.0,
                             board_ready=board_is_ready, relay_s=0.05,
                             defer_s=float(getattr(args, "leader_intro_defer", 0.0) or 0.0),
                             recover_create_game=recover_during_intro,
                             alive=lambda: bool(env.game_pids()))
        if board_seen["value"]:
            # A direct host transition can open the board without ever drawing
            # the leader card.  Its state has already been relayed above, so do
            # not spend the entire normal startup budget waiting for a second
            # event that may not arrive until the brain has that state.
            return True
        if not env.game_pids():
            print("the game exited while loading", file=sys.stderr)
            return False
        if recovered_early is not None:
            if recovered_early:
                continue
            print("start recovery could not verify the main menu; refusing "
                  "unsafe coordinate retries", file=sys.stderr)
            return False
        if started(verify_s, still_loading=_loading_probe(run_dir, attempt,
                                                          patience, verify_s,
                                                          bounds)):
            return True
        if not env.game_pids():
            print("the game exited while starting", file=sys.stderr)
            return False
        # Back out of whatever that opened and try again.
        if not return_to_main_menu(bounds, run_dir, attempt):
            print("start recovery could not verify the main menu; refusing "
                  "unsafe coordinate retries", file=sys.stderr)
            return False
        print(f"attempt {attempt}: no game started after Create Game",
              file=sys.stderr)
    return False


#: New game by restart (`civ6_control.restart_handoff`). The parked agent
#: polls on the HUD's one-second pulse, so an unanswered ask is a parked game
#: that is no longer listening. The load bound covers map generation on a busy
#: host (a Tiny Pangaea took ~13 s from Begin Game); missing it costs only the
#: old path, never the run.
RESTART_ANSWER_S = 20.0
RESTART_LOAD_S = 150.0
#: The agent dismisses the load screen itself; the leader-card probe is the
#: safety net, so give the agent this long before the first capture.
RESTART_INTRO_DEFER_S = 45.0


def _append_event(path: Path, event: dict) -> None:
    """Keep the parked run's last records (its answer to the ask) in its run."""
    try:
        with path.open("a") as handle:
            handle.write(json.dumps(dict(event, utc=utc_stamp()), sort_keys=True) + "\n")
    except OSError:
        pass


def restart_in_place(tail: watch.LogTail, on_event, run_dir: Path,
                     args: argparse.Namespace, handoff: dict, *,
                     answer_s: float = RESTART_ANSWER_S,
                     load_s: float = RESTART_LOAD_S,
                     verify_s: float = 120.0) -> bool:
    """Start this run's game inside the Civilization VI the last run parked.

    The parked agent answers a `restart` row in ITS run's channel with a fresh
    game (`CivvisBoard.restartPoll`). The fresh game's contexts read the mod
    from disk -- this run's, installed over the parked one -- so the first
    record carrying this run's tag is the proof that this run's mod is the one
    playing. The parked run's own agent loading again instead means the game
    kept the old scripts; then, or on any other miss, this returns False and
    the caller stops Civilization VI and launches it afresh as before.

    Settings are the parked game's, which `restart_handoff.claim` already
    matched against this run's; the `seat` check in `_play` still reads them
    back. The seeds are compared here: a restart that drew the same map is
    reported, not refused.
    """
    from_tag = str(handoff["from_tag"])
    mode = restart_handoff.restart_mode()
    parked_events = RUN_ROOT / from_tag / "events.jsonl"
    record = {"from_tag": from_tag, "mode": mode, "asked_utc": utc_stamp()}

    def note(**fields) -> None:
        record.update(fields)
        try:
            (run_dir / "restart.json").write_text(
                json.dumps(record, indent=2, sort_keys=True) + "\n")
        except OSError:
            pass

    # Both runs' records are read until this run's first one arrives.
    tail.run = None
    if not request_restart(Path(handoff["orders_db"]), from_tag, mode):
        print(f"[restart] could not write the restart order into {from_tag}'s "
              "channel", file=sys.stderr, flush=True)
        note(result="unwritable")
        return False
    setup_mark("restart_asked")
    print(f"[restart] asked {from_tag}'s parked game for a fresh game (mode {mode})",
          flush=True)
    # No setup clicks to make, so the game comes forward only as upkeep does:
    # never over someone using the Mac (the New game press itself, usually).
    maintain_game_focus(1.0, 0.0)
    start = time.monotonic()
    answered: dict | None = None
    seat: dict = {}
    ours = False
    failure = None

    def relay(event: dict) -> None:
        if event.get("kind") == "seat" and event.get("ctx") == "agent":
            seat.update(event)
        on_event(event)

    while not ours and failure is None:
        for event in tail.poll():
            run = event.get("run")
            if run == args.tag:
                ours = True
                relay(event)
                continue
            if run != from_tag:
                continue
            _append_event(parked_events, event)
            kind = event.get("kind")
            if kind == "restart_issued":
                answered = event
                print(f"[restart] the parked game answered after "
                      f"{time.monotonic() - start:.1f}s: map seed "
                      f"{event.get('map_seed_before')} -> {event.get('map_seed')}",
                      flush=True)
            elif kind == "restart_called" and not event.get("called"):
                failure = "the parked game could not call the restart"
            elif kind == "restart_called" and mode == restart_handoff.MODE_MENU:
                # ★ MODE 6: the parked game is leaving for the main menu. From
                # here this run starts its game exactly as a launched one does,
                # through the Create Game menus, minus the boot. A new game
                # that loads the previous run's scripts never writes this run's
                # tag, so the bootstrap fails and the caller relaunches.
                left = round(time.monotonic() - start, 1)
                print(f"[restart] the parked game left for the main menu after "
                      f"{left:.1f}s; starting this run's game from the menus",
                      flush=True)
                note(result="menu", left_s=left)
                tail.run = args.tag
                setup_mark("restart_menu")
                return bootstrap_game(tail, on_event, run_dir, args, verify_s=verify_s)
            elif (kind == "loaded" and event.get("ctx") == "agent"
                    and answered is not None):
                failure = ("the restarted game loaded the previous run's scripts, "
                           "not this run's")
        if ours or failure is not None:
            break
        waited = time.monotonic() - start
        if answered is None and waited > answer_s:
            failure = f"the parked game did not answer within {answer_s:.0f}s"
        elif waited > load_s:
            failure = f"the restarted game did not load this run's mod within {load_s:.0f}s"
        elif not env.game_pids():
            failure = "Civilization VI exited during the restart"
        else:
            time.sleep(0.25)
    if failure is not None:
        print(f"[restart] {failure}", file=sys.stderr, flush=True)
        note(result="failed", why=failure, waited_s=round(time.monotonic() - start, 1))
        return False
    loaded_s = round(time.monotonic() - start, 1)
    tail.run = args.tag
    setup_mark("restart_loaded")
    print(f"[restart] the restarted game loaded this run's mod {loaded_s:.1f}s "
          "after the ask", flush=True)
    note(result="loaded", loaded_s=loaded_s,
         map_seed_before=(answered or {}).get("map_seed_before"),
         map_seed_asked=(answered or {}).get("map_seed"))

    board_seen = {"value": False}

    def board_is_ready() -> bool:
        for event in tail.poll():
            relay(event)
            if board_event_proves_intro_is_gone(event):
                board_seen["value"] = True
        return board_seen["value"]

    bounds = game_window()
    if bounds is not None:
        defer = max(float(getattr(args, "leader_intro_defer", 0.0) or 0.0),
                    RESTART_INTRO_DEFER_S)
        advance_leader_intro(bounds, args.leader, run_dir, 1,
                             retries=max(8, min(120, int(verify_s))), poll_s=1.0,
                             board_ready=board_is_ready, relay_s=0.05, defer_s=defer,
                             alive=lambda: bool(env.game_pids()))
    started = board_seen["value"] or wait_for_agent_start(
        tail, relay, verify_s, still_loading=lambda: bool(env.game_pids()))
    if seat:
        same_map = (answered is not None and seat.get("map_seed") is not None
                    and seat.get("map_seed") == answered.get("map_seed_before"))
        note(map_seed=seat.get("map_seed"), game_seed=seat.get("game_seed"),
             same_map=same_map)
        if same_map:
            print("[restart] the restarted game kept the previous map seed "
                  f"{seat.get('map_seed')}", file=sys.stderr, flush=True)
    note(result="started" if started else "no_board",
         started_s=round(time.monotonic() - start, 1))
    return started


# Firaxis's rolling autosaves on this build: `AutoSave_NNNN.Civ6Save`, one per
# turn, the newest ten kept, older ones rotated into `prev/`. The Load Game
# screen lists them only while its "Autosaves" filter is ticked.
#: Where macOS files a crash of the game, and what its reports are called.
CRASH_REPORT_DIR = Path.home() / "Library" / "Logs" / "DiagnosticReports"
CRASH_REPORT_GLOB = "Civ6_Exe_Child-*.ips"
#: How long the report of a process that just died is waited for.
CRASH_REPORT_WAIT_S = 6.0
#: How often a game notes the host's load averages in its own event stream,
#: and how recently the game itself must have written there for the note to
#: be added (see `host_load_row`).
HOST_LOAD_EVERY_S = 30.0
HOST_LOAD_BESIDE_S = 1.0
#: Frames every abort passes through: they say that it died, not where.
CRASH_NOISE_FRAMES = frozenset({
    "__pthread_kill", "pthread_kill", "abort", "__abort_message",
    "demangling_terminate_handler()", "_objc_terminate()",
    "std::__terminate(void (*)())",
})
#: Rows that say the mod touched a screen, a popup or a diplomacy session:
#: the candidates for "the last thing we did to the UI" before a crash.
CRASH_UI_ROW_KINDS = frozenset({
    "event_lock", "autoclose", "autoclose_behind_deal", "autoclose_hold",
    "autoclose_desktop", "deal_session", "rock_band_concert", "timescale",
    "diplomacy_choice", "first_meet_choice",
})
#: What a trail row keeps besides its kind, context and age.
CRASH_TRAIL_FIELDS = ("turn", "frame", "screen", "holder", "op", "phase", "why",
                      "reason", "verb", "blocker", "forced")


def host_load() -> list[float] | None:
    """The host's 1, 5 and 15 minute load averages, or None where unknown."""
    try:
        return [round(value, 2) for value in os.getloadavg()]
    except (AttributeError, OSError):
        return None


def game_nice(pid: int | None = None) -> int | None:
    """The nice level Civilization VI runs at, or None where unknown.

    The game sets its own: when its window is deactivated `Civ6_Exe_Child`
    calls `setpriority` with 6, and the 0 it asks for on the way back is
    refused to an ordinary process, so one loss of focus lasts the game.

    ⚠ This is not why a game crawls on a busy host. Its workers wait in
    `sched_yield`, which macOS runs at priority 0 at any nice level: run
    `civvis-t12-20261223T180020Z` was in front at nice 0 and still sat on the
    loading screen at a host load of 100. Read `load` beside it first.
    """
    try:
        if pid is None:
            pid = next(iter(env.game_pids()), None)
        return None if pid is None else os.getpriority(os.PRIO_PROCESS, pid)
    except (AttributeError, OSError):
        return None


def host_load_row(events_path: Path, since_last_s: float, wall: float | None = None,
                  every_s: float = HOST_LOAD_EVERY_S,
                  beside_s: float = HOST_LOAD_BESIDE_S) -> dict | None:
    """The `host_load` row due now, or None.

    ★ ONLY BESIDE A ROW OF THE GAME'S. `civvis-agent-wedge-watchdog.sh` reads
    the mtime of `events.jsonl` as the game's own voice ("a parked game is
    silent, a slow one is not"). A row written here on a timer would keep a
    parked game looking alive for ever, so the load is noted only when the
    game wrote a row within the last ``beside_s``: a silent game gets none,
    and its file's age is extended by at most that second.
    """
    if since_last_s < every_s:
        return None
    try:
        quiet = (time.time() if wall is None else wall) - events_path.stat().st_mtime
    except OSError:
        return None
    if quiet > beside_s:
        return None
    load = host_load()
    if load is None:
        return None
    return {"kind": "host_load", "ctx": "harness", "load": load}


def newest_crash_report(since: float, folder: Path | None = None) -> Path | None:
    """The game's newest crash report written at or after ``since`` (epoch s)."""
    newest, stamp = None, since
    try:
        paths = list((folder or CRASH_REPORT_DIR).glob(CRASH_REPORT_GLOB))
    except OSError:
        return None
    for path in paths:
        try:
            written = path.stat().st_mtime
        except OSError:
            continue
        if written >= stamp:
            newest, stamp = path, written
    return newest


def _crash_clock(text) -> datetime | None:
    """A report's `2026-11-15 06:28:24.6174 -0600` as an aware time."""
    for layout in ("%Y-%m-%d %H:%M:%S.%f %z", "%Y-%m-%d %H:%M:%S %z"):
        try:
            return datetime.strptime(str(text), layout)
        except ValueError:
            continue
    return None


def read_crash_report(path: Path) -> dict:
    """What a macOS crash report says died: signal, thread and first frames.

    A `.ips` file is two JSON documents, a one-line header and the report.
    `signature` is coarse on purpose (signal, thread, first frame that is not
    the abort itself, unsymbolized frames by image only) so the same fault
    counts as one across games: the two aborts of 2026-11-15 (11:18Z, 12:28Z)
    both read `SIGABRT TBB __cxa_pure_virtual`, the six of 11-08..11-13
    `SIGSEGV WinMain GameCore_XP2.dll`. `frames` keeps the offsets.
    """
    _head, _, body = path.read_text(errors="replace").partition("\n")
    report = json.loads(body)
    images = report.get("usedImages") or []
    crashed = next((thread for thread in report.get("threads") or []
                    if isinstance(thread, dict) and thread.get("triggered")), {})
    frames, first = [], None
    for frame in crashed.get("frames") or []:
        symbol = frame.get("symbol")
        if symbol in CRASH_NOISE_FRAMES:
            continue
        index = frame.get("imageIndex")
        image = (str(images[index].get("name") or "?")
                 if isinstance(index, int) and 0 <= index < len(images) else "?")
        if image.startswith("libsystem_"):
            continue
        if first is None:
            first = symbol or image
        offset = frame.get("imageOffset")
        frames.append(symbol or (f"{image}+0x{offset:x}" if isinstance(offset, int)
                                 else image))
        if len(frames) >= 4:
            break
    exception = report.get("exception") or {}
    thread = str(crashed.get("name") or crashed.get("queue") or "?")
    thread = thread.split(" (WinID", 1)[0]
    signal_name = str(exception.get("signal") or exception.get("type") or "?")
    captured, launched = (_crash_clock(report.get("captureTime")),
                          _crash_clock(report.get("procLaunch")))
    return {
        "report": path.name,
        "signal": signal_name,
        "exception": exception.get("type"),
        "thread": thread,
        "frames": frames,
        "signature": " ".join(part for part in (signal_name, thread, first) if part),
        "captured": (captured.astimezone(timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z"
                     if captured else None),
        "alive_s": (round((captured - launched).total_seconds(), 1)
                    if captured and launched else None),
    }


def _event_clock(text) -> datetime | None:
    try:
        return datetime.strptime(str(text), "%Y-%m-%dT%H:%M:%S.%fZ").replace(tzinfo=timezone.utc)
    except ValueError:
        return None


def crash_trail(events_path: Path, died: datetime | None, keep: int = 12,
                tail_bytes: int = 4 * 1024 * 1024) -> dict:
    """What the event stream held when the game died: the turn, whose phase it
    was, the last rows with their age, and the last row that touched the UI.

    Read from the file, not kept in memory: the rows are already there with
    their receipt stamps, and a crash is rare. Ages are milliseconds before
    ``died`` (the report's capture time), or before the last row without one.
    The phase is "rival" when the last `end_turn_wait` had no blocker left and
    no `orders` row followed it, else "ours". `trail_s` is how far back the
    reading reaches, so a missing `last_ui_row` means "none in that long".
    """
    try:
        with events_path.open("rb") as journal:
            journal.seek(0, os.SEEK_END)
            size = journal.tell()
            journal.seek(max(0, size - tail_bytes))
            lines = journal.read().decode("utf-8", errors="replace").split("\n")
    except OSError:
        return {}
    rows = []
    for line in lines[1:] if size > tail_bytes else lines:
        if not line.startswith("{"):
            continue
        try:
            row = json.loads(line)
        except ValueError:
            continue
        stamp = _event_clock(row.get("utc")) if isinstance(row, dict) else None
        if stamp is not None:
            rows.append((stamp, row))
    if not rows:
        return {}
    end = died or rows[-1][0]

    def age(stamp: datetime) -> int:
        return int(round((end - stamp).total_seconds() * 1000))

    def brief(stamp: datetime, row: dict) -> dict:
        out = {"age_ms": age(stamp), "kind": row.get("kind")}
        if row.get("ctx") not in (None, "agent"):
            out["ctx"] = row.get("ctx")
        for field in CRASH_TRAIL_FIELDS:
            value = row.get(field)
            if isinstance(value, (str, int, float, bool)):
                out[field] = value
        return out

    turn, phase, last_ui, trail = None, "ours", None, []
    for stamp, row in rows:
        kind = row.get("kind")
        if kind == "host_load":
            continue
        if isinstance(row.get("turn"), int):
            turn = row["turn"]
        if kind == "end_turn_wait":
            phase = "ours" if row.get("blockers") else "rival"
        elif kind in ("orders", "turn"):
            phase = "ours"
        if kind in CRASH_UI_ROW_KINDS or row.get("ctx") == "autoclose":
            last_ui = brief(stamp, row)
        if trail and trail[-1]["kind"] == kind and trail[-1].get("ctx") == (
                row.get("ctx") if row.get("ctx") not in (None, "agent") else None):
            # A run of the same row is one entry: its newest, and how many.
            count = trail[-1].get("n", 1) + 1
            trail[-1] = brief(stamp, row)
            trail[-1]["n"] = count
        else:
            trail.append(brief(stamp, row))
    return {
        "turn": turn,
        "phase": phase,
        "trail_s": round(age(rows[0][0]) / 1000.0, 1),
        "last_row_age_ms": age(rows[-1][0]),
        "last_ui_row": last_ui,
        "last_rows": trail[-keep:],
    }


def native_crash_row(events_path: Path, since: float, wait_s: float = CRASH_REPORT_WAIT_S,
                     folder: Path | None = None, sleep=time.sleep,
                     clock=time.monotonic) -> dict | None:
    """The `native_crash` row for a game that exited under the harness, or
    None when macOS wrote no report for it since ``since``.

    ★ A CRASH SHOULD DESCRIBE ITSELF. 2026-11-15: the game aborted twice in
    30 games with a signature never seen in the 648 before (a TBB worker
    running a frame job that was already destroyed), and both times the run
    said only "game exited". Telling the two apart from the older fault, and
    seeing that the second had no popup closed for 11 s and no deal session
    open, took reading the reports and the event tails by hand. This row
    carries that reading: which fault, on which turn and in whose phase, what
    the mod last did and how long before, and how loaded the host was.
    """
    deadline = clock() + max(0.0, wait_s)
    while True:
        path = newest_crash_report(since, folder)
        if path is not None or clock() >= deadline:
            break
        sleep(0.5)
    if path is None:
        return None
    try:
        row = read_crash_report(path)
    except (OSError, ValueError, TypeError, AttributeError) as error:
        row = {"report": path.name, "signature": None,
               "unreadable": f"{type(error).__name__}: {error}"[:160]}
    died = _event_clock(row.get("captured")) if row.get("captured") else None
    row.update(crash_trail(events_path, died))
    row.update({"kind": "native_crash", "ctx": "harness", "load": host_load()})
    return row


AUTOSAVE_DIR = (Path.home() / "Library" / "Application Support"
                / "Sid Meier's Civilization VI" / "Sid Meier's Civilization VI"
                / "Saves" / "Single" / "auto")


def recent_autosaves(directory: Path = AUTOSAVE_DIR,
                     newer_than: float | None = None) -> list[Path]:
    """Autosaves newest first, optionally limited to the current attempt.

    ⚠ By modification time, not by number: the numbering wraps and the newest
    file after a rotation can carry a lower number than an older one.  Keeping
    the ordered list lets a second freeze recovery step back one turn instead
    of deterministically loading the same hanging save again.
    """
    try:
        candidates = [path for path in directory.glob("AutoSave_*.Civ6Save")
                      if path.is_file()]
    except OSError:
        return []
    if newer_than is not None:
        candidates = [path for path in candidates
                      if path.stat().st_mtime >= newer_than]
    return sorted(candidates, key=lambda path: path.stat().st_mtime, reverse=True)


def latest_autosave(directory: Path = AUTOSAVE_DIR,
                    newer_than: float | None = None) -> Path | None:
    """The most recently written autosave, or None."""
    candidates = recent_autosaves(directory, newer_than)
    return candidates[0] if candidates else None


# The staged-resume stem. One fixed name: at most one staged file ever exists,
# the Load Game row label is a constant the reader has already proven on, and
# nothing accumulates in the save folder across resumes.
RESUME_STAGED_STEM = "civvis-resume"


def stage_resume_save(load_save: Path,
                      single_dir: Path | None = None) -> Path:
    """An autosave copied where the Load Game list shows it unfiltered.

    ★★★★ THE AUTOSAVES FILTER IS A GAMBLE THE RESUME KEPT LOSING. Firaxis's
    Load Game list opens on the manual saves in ``Saves/Single`` and shows the
    ``Single/auto`` rotation only while its "Autosaves" checkbox is ticked —
    and that checkbox is a tiny top-right label the screen reader misses at
    the operator layout's scale. Both freeze-resumes of 2026-08-19 died
    exactly there ("Load Game is not visible yet", then ``AutoSave_0062`` "is
    not visible; refusing to select a row", 0 turns each) — the second one
    costing a live t139 game at 75 % of the leader and climbing. The manual
    recovery of 2026-08-16 already proved the alternative: a save COPIED into
    ``Saves/Single`` (``resume-autosave-0189.Civ6Save``) sits in the default
    list with no filter to tick.

    So stage the save instead of driving the filter: copy it beside the
    manual saves under the constant stem ``civvis-resume`` and select that
    row. A save already in the manual directory is returned untouched. An
    archived diagnostic input outside that directory is staged too. A copy
    that fails for an autosave falls back to its filter. An external archive
    must stage and pass a byte checksum; its filename alone is not proof that
    the matching manual row is the selected input.
    """
    destination_dir = single_dir if single_dir is not None else AUTOSAVE_DIR.parent
    external = True
    try:
        if load_save.parent.resolve() == destination_dir.resolve():
            return load_save
        external = load_save.parent.resolve() != (destination_dir / "auto").resolve()
    except OSError:
        raise OSError(f"could not resolve saved-game input: {load_save}")
    staged = destination_dir / f"{RESUME_STAGED_STEM}{load_save.suffix}"
    def digest(path):
        result = hashlib.sha256()
        with path.open("rb") as stream:
            for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                result.update(chunk)
        return result.hexdigest()

    try:
        expected = digest(load_save) if external else None
        shutil.copy2(load_save, staged)
        if external and digest(staged) != expected:
            raise OSError(f"staged save checksum differs from {load_save}")
    except OSError as error:
        if external:
            raise
        print(f"could not stage {load_save.name} as {staged.name}: {error}; "
              "falling back to the Autosaves filter", file=sys.stderr)
        return load_save
    if external:
        print(f"verified staged save sha256={expected}", flush=True)
    print(f"staged {load_save.name} as {staged.name} in the manual save list")
    return staged


#: How many times a resume presses the Load Game button, and how long each
#: press gets to take the panel away, before the attempt is given up.
LOAD_PRESS_TRIES = 3
LOAD_PRESS_SETTLE_S = 4.0


def _load_panel_reading(path: Path, bounds: tuple[int, int, int, int],
                        save_label: str) -> str | None:
    """What still shows of the Load Game panel in a screenshot, or None when
    none of it does (a loading screen, or the game itself).

    Three readings, because the button alone is not enough: under the pointer
    its label fades (civvis-20261115T110627Z-cont1, `load-confirmation-
    attempt2.png`), while the red Delete button beside it and the selected
    save's row stay plain.
    """
    x, y, w, h = bounds
    low = y + int(h * 0.75)
    if any(point[1] >= low for point in _observed_label_points(
            path, "Load Game", bounds, strip=LOAD_GAME_ACTION_STRIP)):
        return "its Load Game button reads"
    if any(point[1] >= low for point in _observed_label_points(
            path, "Delete", bounds, strip=LOAD_GAME_ACTION_STRIP)):
        return "its Delete button reads, the Load Game button does not (disabled or under the pointer)"
    if _observed_label_point(path, save_label, bounds) is not None:
        return "the save's row reads, neither action button does"
    return None


def press_load_game(press, look, started, tries: int = LOAD_PRESS_TRIES,
                    settle_s: float = LOAD_PRESS_SETTLE_S) -> str:
    """Press the Load Game button until the load is seen to have started.

    ★ THE PRESS IS NOT THE LOAD. Live civvis-20261115T110627Z-cont1 (the
    reload after a native crash): the row was selected, the button was
    pressed at +52.3 s, and nothing happened. The window dropped the click;
    ten seconds later the panel was exactly as before, with the pointer
    resting on the button. The harness then read "the main menu is gone" as
    "the game is still coming up" and spent four 90 s waits on a screen that
    was never going to change, until the lane was restarted by hand nine
    minutes in. The resume thirty minutes earlier (`104756Z-cont1`) made the
    same presses and loaded.

    ``press(n)`` clicks the button for the n-th time. ``started(seconds)``
    waits that long for the agent's first record. ``look(n)`` then reads the
    screen and returns "panel" while the Load Game panel is still up, and
    anything else once it is gone or a confirmation has been answered.
    Returns "started", "loading" (the panel went: the ordinary waits take
    over), or "stuck" (the panel survived every press).
    """
    for attempt in range(1, max(1, tries) + 1):
        press(attempt)
        if started(settle_s):
            return "started"
        if look(attempt) != "panel":
            return "loading"
    return "stuck"


def bootstrap_saved_game(tail: watch.LogTail, on_event, run_dir: Path,
                         args: argparse.Namespace, verify_s: float = 120.0) -> bool:
    """Load a named save after proving each rendered menu target.

    A save replay is the shortest reliable regression test for behavior that
    appeared late in a real game. An external archive is staged into Firaxis's
    Single Player save directory; the path supplies the exact rendered filename
    to select, so this never guesses which row happens to be first.
    """
    def started(seconds: float, still_loading=None) -> bool:
        return wait_for_agent_start(tail, on_event, seconds,
                                    still_loading=still_loading)

    patience = {"left": verify_s * LOADING_PATIENCE, "spent": 0.0}
    # See `stage_resume_save`: an autosave is copied into the manual list so
    # no filter stands between the reader and its row.
    try:
        save_path = stage_resume_save(Path(args.load_save))
    except OSError as error:
        print(f"saved-game input could not be staged: {error}", file=sys.stderr)
        return False
    save_label = save_path.stem
    unseen_strikes = 0
    for attempt in range(1, BOOTSTRAP_ATTEMPTS + 1):
        focus_game(GAME_SIDE, GAME_FRACTION)
        time.sleep(2.0)
        bounds = game_window()
        if bounds is None:
            unseen_strikes = note_unseen_game_window(unseen_strikes, args.tag)
            if unseen_strikes < 0:
                return False
            time.sleep(20.0)
            continue
        unseen_strikes = 0
        x, y, w, h = bounds
        click_at(int(x + w * 0.15), int(y + h * 0.85))
        time.sleep(1.5)

        menu = run_dir / f"load-menu-attempt{attempt}.png"
        screenshot(menu)
        target = _observed_label_point(menu, "Load Game", bounds)
        menu_point = _main_menu_point(menu, bounds)
        if target is None and menu_point is None and dismiss_connection_issue(menu, bounds):
            time.sleep(.5)
            screenshot(menu)
            target = _observed_label_point(menu, "Load Game", bounds)
            menu_point = _main_menu_point(menu, bounds)
        if target is None and menu_point is not None:
            click_at(*menu_point)
            time.sleep(2.5)
            submenu = run_dir / f"load-submenu-attempt{attempt}.png"
            screenshot(submenu)
            target = _observed_label_point(submenu, "Load Game", bounds)
        if target is None:
            print(f"attempt {attempt}: Load Game is not visible yet", file=sys.stderr)
            if not env.game_pids():
                return False
            time.sleep(20.0)
            continue

        click_at(*target)
        time.sleep(3.0)
        panel = run_dir / f"load-panel-attempt{attempt}.png"
        screenshot(panel)
        save_target = _observed_label_point(panel, save_label, bounds)
        # ⚠ AUTOSAVES ARE HIDDEN UNTIL THEIR FILTER IS TICKED. The Load Game
        # list opens with the "Autosaves" checkbox off, showing only manual and
        # quick saves — measured on `civvis-20260815T230003Z-cont`, whose
        # `load-panel-attempt3.png` shows the filter unticked, "(Quick Save)"
        # alone in the list, and the resume that was meant to reload
        # AutoSave_0098 refusing "not visible" three times. Tick the filter by
        # its own read label, once, and look again; a filter that cannot be
        # read leaves the existing refusal in force.
        if save_target is None and _normalized_label(save_label).startswith("autosave"):
            toggle = _observed_label_point(panel, "Autosaves", bounds)
            if toggle is not None:
                click_at(*toggle)
                time.sleep(1.5)
                panel = run_dir / f"load-panel-autosaves-attempt{attempt}.png"
                screenshot(panel)
                save_target = _observed_label_point(panel, save_label, bounds)
                print(f"ticked the Autosaves filter; {save_label!r} "
                      f"{'found' if save_target else 'still not visible'}", flush=True)
        if save_target is None:
            print(f"saved game {save_label!r} is not visible; refusing to select a row",
                  file=sys.stderr)
            return False
        click_at(*save_target)
        time.sleep(1.5)

        selected = run_dir / f"load-selected-attempt{attempt}.png"
        screenshot(selected)
        # The screen contains a LOAD GAME heading and a lower action button.
        # The button is the lowest matching label; selecting the first match
        # would click the inert heading and wait forever.
        action_points = _observed_label_points(
            selected, "Load Game", bounds, strip=LOAD_GAME_ACTION_STRIP,
        )
        if not action_points:
            print("the saved-game action button is not visible", file=sys.stderr)
            return False
        action = max(action_points, key=lambda point: point[1])
        if action[1] < y + int(h * 0.75):
            print("only the Load Game heading is visible; refusing to click it",
                  file=sys.stderr)
            return False
        print(f"loading saved game {save_label} from observed row {save_target}")
        panel_reads = {"what": None}

        def press(count: int) -> None:
            if count > 1:
                print(f"[load] the Load Game panel is still up {LOAD_PRESS_SETTLE_S:.0f}s "
                      f"after press {count - 1} ({panel_reads['what']}); pressing "
                      "its button again", flush=True)
            click_at(*action)

        def look(count: int) -> str:
            shot = run_dir / f"load-pressed-attempt{attempt}-{count}.png"
            screenshot(shot)
            # A save from an older revision of the mod asks first; answer a
            # visibly read YES and let the ordinary waits take over.
            yes = _observed_label_point(shot, "Yes", bounds)
            if yes is not None:
                click_at(*yes)
                return "confirmed"
            panel_reads["what"] = _load_panel_reading(shot, bounds, save_label)
            return "panel" if panel_reads["what"] else "gone"

        pressed = press_load_game(press, look, started)
        if pressed == "started":
            return True
        if pressed == "stuck":
            # Fail in seconds, not after the loading patience: the next
            # attempt, or the climb, can do something about a save that will
            # not start; a wait cannot.
            print(f"attempt {attempt}: the Load Game panel is still up after "
                  f"{LOAD_PRESS_TRIES} presses of its button ({panel_reads['what']}); "
                  f"{save_label} did not start loading, so this resume ends here "
                  f"(last look: load-pressed-attempt{attempt}-{LOAD_PRESS_TRIES}.png)",
                  file=sys.stderr, flush=True)
            return False

        # A save made with an older revision of the same mod can produce a
        # compatibility confirmation. Give a normal load a head start, then
        # acknowledge only a visibly read YES button. This first wait stays
        # deliberately blind to the screen: a confirmation dialog also hides the
        # main menu, so a loading probe here would extend the budget instead of
        # letting the run get on with answering the dialog.
        if started(min(10.0, verify_s)):
            return True
        confirmation = run_dir / f"load-confirmation-attempt{attempt}.png"
        screenshot(confirmation)
        yes = _observed_label_point(confirmation, "Yes", bounds)
        if yes is not None:
            click_at(*yes)
        if started(verify_s, still_loading=_loading_probe(run_dir, attempt,
                                                          patience, verify_s,
                                                          bounds)):
            return True
        if not env.game_pids():
            return False
        print(f"attempt {attempt}: saved game emitted no agent state", file=sys.stderr)
    return False


def dismiss_leader_dialogue(clicks: int = 6) -> bool:
    """Leave leader decisions to the mod's statement-aware dialogue handler."""
    # A coordinate sweep can select an invitation that reveals our capital.
    # The visual fallback also refuses leader choices without statement data.
    handled, reason = dismiss_visually_confirmed_popup()
    print(f"[dialogue] {reason}")
    return handled


def dismiss_visually_confirmed_popup(*, diagnostic_path: Path | None = None) -> tuple[bool, str]:
    """Click one safe target only when the current pixels prove a modal exists."""
    rect = game_window()
    if rect is None:
        return False, "game window unavailable"
    focus_game(GAME_SIDE, GAME_FRACTION)
    time.sleep(0.25)
    try:
        window, scale = popup_clear.capture(rect)
        if diagnostic_path is not None:
            try:
                window.save(diagnostic_path)
            except OSError as error:
                print(f"[popup] could not save diagnostic frame: {error}", file=sys.stderr)
        surface, targets, _dark = popup_clear.classify(window)
    except (macos_capture.CaptureUnavailable, OSError, subprocess.SubprocessError):
        # A pre-authorized ScreenCaptureKit request can still yield no image while
        # macOS's status service is busy.  This visual rescue is optional: leave
        # the modal for the next verified poll instead of letting one unreadable
        # frame end the entire game controller.
        return False, "popup capture unavailable"
    if surface not in ("leader", "notice", "deal"):
        return False, f"no safe visible dialogue ({surface})"
    target = popup_clear.click_target(surface, targets, window.size[0])
    if target is None:
        return False, f"visible {surface} has no confirmed button"
    popup_clear.held_click(target, rect, scale)
    return True, f"confirmed {surface} button"


def press_escape(times: int = 2) -> bool:
    """Dismiss the load screen, for when the mod's own dismissal does not land.

    The agent raises the two dismissals the shipped screen offers from Lua and
    they do work; this stays as the fallback because a run stuck here writes no
    log line at all and looks exactly like a slow map. It is deliberately not
    on the normal path: Escape during play opens the pause menu.
    """
    focus_game(GAME_SIDE, GAME_FRACTION)
    time.sleep(1.0)
    ok = True
    for _ in range(times):
        result = macos_input.press_key("escape")
        ok = ok and result.returncode == 0
        time.sleep(0.8)
    return ok


#: How long the abandon path waits for the control mod to answer its retire
#: row before stopping the game regardless. The mod polls on game-core
#: events, which fire many times per frame while the game is live.
ABANDON_RETIRE_WAIT_S = 12.0
#: How often the abandon path re-reads Automation.log for that answer.
ABANDON_RETIRE_POLL_S = 0.25

OPERATOR_RETIRE_RETRY_S = 15.0
OPERATOR_RETIRE_SETTLE_S = 0.8


def _await_retire_answer(run_tag: str, wait_s: float = ABANDON_RETIRE_WAIT_S,
                         poll_s: float = ABANDON_RETIRE_POLL_S,
                         settle_s: float = OPERATOR_RETIRE_SETTLE_S,
                         clock=time.monotonic, sleep=time.sleep) -> bool:
    """Wait for the mod's ``retired`` line, at most ``wait_s``; True if it came.

    ★ THE BOUND WAS SPENT IN FULL ON EVERY ABANDON. This used to be a flat
    ``time.sleep(ABANDON_RETIRE_WAIT_S)`` followed by one read, so a weak game
    the retire rule had called sat twelve seconds after the mod had already
    answered. The answer is prompt: the operator path, which hears the same
    ``retired`` event through the watcher, had it within the same mod second
    as the order (civvis-20261104T061527Z: order written 06:16:57Z, mod ``t``
    06:16:57, relayed 06:16:58.774Z). The abandon path stops the watcher, so
    it reads ``Automation.log`` itself, every ``poll_s``.

    The mod emits ``retired`` right after ``UI.RequestAction(ACTION_RETIRE)``
    returns and that request reaches the game core asynchronously, so an
    answered retire keeps the operator path's ``OPERATOR_RETIRE_SETTLE_S``
    frame window before the teardown closes the game. An unanswered one still
    stops at the bound, as before.
    """
    deadline = clock() + wait_s
    answered = _retire_was_answered(run_tag)
    while not answered and clock() < deadline:
        sleep(poll_s)
        answered = _retire_was_answered(run_tag)
    if answered and settle_s > 0:
        sleep(settle_s)
    return answered


def dismiss_world_congress_between_turns() -> bool:
    """Click the shipped close control on the between-turns Congress screen."""
    focus_game(GAME_SIDE, GAME_FRACTION)
    bounds = game_window()
    if bounds is None:
        return False
    wx, wy, ww, wh = bounds
    # Measured against the stock Gathering Storm context: its close button is
    # inset six points from the right and seven percent of the window height
    # below the title-bar origin. This is window-relative so the mandated
    # upper-right layout and a different Retina scale do not change the target.
    click_at(wx + ww - 6, wy + int(wh * 0.07))
    return True


def apply_verification_options() -> dict[str, dict[str, tuple]]:
    """Apply verification startup options right before launching a game.

    The intro video (the black window every first bootstrap attempt used to
    fire into, then sleep twenty seconds), the historic-moment animation and
    two shadow passes are cosmetic. The profile also records Civ VI's own
    one-time known-device and driver-warning acknowledgements so those native
    dialogs cannot cover the fixed front-end controls. This runs in the one
    place the game is known to be closed -- the harness is about to launch it
    -- because the game rewrites its options files on launch and on exit, and
    a change written while it runs is lost. Never blocks a launch: a game
    already running is left alone (its files are not ours to edit at that
    moment), and any other failure is reported and skipped.
    """
    if env.game_pids():
        print("[options] the game is already running; leaving its options alone",
              flush=True)
        return {}
    try:
        import civ6_setup
        applied = civ6_setup.apply_verification(env.user_dir())
    except Exception as error:  # noqa: BLE001 - a cosmetic cut must never cost a launch
        print(f"[options] could not apply verification options: {error}", flush=True)
        return {}
    for name, changes in applied.items():
        for key, (old, new) in changes.items():
            if old is None:
                print(f"[options] {name}: {key} not defined by this version; skipped",
                      flush=True)
            else:
                print(f"[options] {name}: {key} {old} -> {new}", flush=True)
    if not applied:
        print("[options] verification options already in place", flush=True)
    return applied


def _uninstall_owned_mod(tag: str, preinstalled_mod: bool = False) -> None:
    """Remove this run's control mod only while its tag still owns the install.

    A waiting successor can acquire the game lock as soon as ``play`` returns.
    The process-wide atexit handler runs later, so it must never remove a
    successor's installation.
    """
    if preinstalled_mod:
        print("leaving the preinstalled control mod for its authorized owner")
        return
    if restart_handoff.parked_for(tag):
        # The parked game is the next run's; it installs over this mod.
        return
    try:
        installed = modinstall.installed_config()
        if installed is None or installed.get("RunTag") != tag:
            return
        if modinstall.uninstall():
            print("uninstalled the control mod; Civ6.app is vanilla again")
    except Exception as error:  # noqa: BLE001 - an exit path must not raise
        print(f"control mod uninstall failed (remove by hand): {error}")


def play(args: argparse.Namespace) -> int:
    # The benchmark's clock: everything from here to the summary is the run.
    run_clock_start()
    legacy_score_ratio = getattr(args, "restart_below_leader_ratio", 0.0)
    if legacy_score_ratio not in (0, 0.0):
        print("[policy] ignoring --restart-below-leader-ratio="
              f"{legacy_score_ratio}: verification games always play to an "
              "in-game outcome", flush=True)
    # Operator 2026-10-08: see `production_rank_reading`. The flag wins over
    # the host policy file; neither set is off.
    production_rank_limit = getattr(args, "restart_below_production_rank", None)
    if production_rank_limit is None:
        production_rank_limit = production_rank_policy()
    # `_play` reads the resolved limit from `args`: its turn-record predicate
    # is a closure there, not in this frame (a NameError at the first turn
    # record killed live G362, civvis-20261008T073740Z, at turn 8).
    args.restart_below_production_rank = production_rank_limit
    if production_rank_limit > 0:
        print(f"[policy] a game not top {production_rank_limit} by Production at "
              f"turn {PRODUCTION_RANK_TURN} is retired (operator 2026-10-08)",
              flush=True)
    # Operator 2026-10-26: see `production_share_reading`. Resolved the same
    # way and for the same reason: `_play`'s closure reads it from `args`.
    production_share = getattr(args, "restart_below_leader_production", None)
    production_share = (production_share_policy() if production_share is None
                        else parse_production_share(str(production_share)))
    args.restart_below_leader_production = production_share
    production_share_from = getattr(args, "restart_below_leader_production_from_turn", None)
    production_share_from = (production_share_from_turn_policy()
                             if production_share_from is None
                             else parse_production_share_from_turn(str(production_share_from)))
    args.restart_below_leader_production_from_turn = production_share_from
    # Operator 2026-11-04: see `early_city_reading`. Same resolution as the
    # Production rules: the flag wins over the host policy file.
    early_city_count = getattr(args, "restart_on_early_city_lost", None)
    early_city_count = (early_city_count_policy() if early_city_count is None
                        else parse_early_city_count(str(early_city_count)))
    args.restart_on_early_city_lost = early_city_count
    if early_city_count > 0:
        print(f"[policy] a game that loses its capital or one of the first "
              f"{early_city_count} cities it founded is retired "
              "(operator 2026-11-04)", flush=True)
    # Lane rule 2026-11-15: see `city_collapse_reading`. Off unless the flag
    # or the host policy file names a count.
    city_collapse = getattr(args, "restart_on_city_collapse", None)
    city_collapse = (city_collapse_policy() if city_collapse is None
                     else parse_city_collapse(str(city_collapse)))
    args.restart_on_city_collapse = city_collapse
    if city_collapse > 0:
        print(f"[policy] a game that has lost {city_collapse} or more cities from "
              f"its peak and holds {CITY_COLLAPSE_SHARE:.0%} of that peak or fewer, "
              f"for {CITY_COLLAPSE_TURNS} turns running, is retired "
              "(lane rule 2026-11-15)", flush=True)
    # Operator 2026-11-09: see `city_deficit_reading`.
    city_deficit = getattr(args, "restart_on_city_deficit", None)
    city_deficit = (city_deficit_policy() if city_deficit is None
                    else parse_city_deficit(str(city_deficit)))
    args.restart_on_city_deficit = city_deficit
    if city_deficit > 0:
        print(f"[policy] a game {city_deficit} or more cities behind any rival we "
              "have met is retired (operator 2026-11-09)", flush=True)
    # Operator 2026-11-09: see `religion_lost_reading`.
    religion_lost = getattr(args, "restart_on_religion_lost", None)
    religion_lost = religion_lost_policy() if religion_lost is None else bool(religion_lost)
    args.restart_on_religion_lost = religion_lost
    religion_wait = getattr(args, "religion_lost_wait_turns", None)
    religion_wait = (religion_lost_wait_policy() if religion_wait is None
                     else parse_religion_lost_wait(str(religion_wait)))
    args.religion_lost_wait_turns = religion_wait
    if religion_lost and getattr(args, "civvis_victory", None) == "religious":
        print(f"[policy] a religious-victory game that cannot found a religion, or "
              f"whose religion has no followers, for {RELIGION_LOST_TURNS} turns "
              "running is retired (operator 2026-11-09)", flush=True)
        if religion_wait > RELIGION_LOST_TURNS:
            print(f"[policy] a lost religion with a Missionary or an Apostle of ours "
                  f"still holding a charge is given up to {religion_wait} turns at "
                  "zero before that retire (2026-11-18)", flush=True)
    # Operator 2026-11-10: see `domination_no_capital_reading`.
    no_capital_from = getattr(args, "restart_domination_no_capital_from_turn", None)
    no_capital_from = (domination_no_capital_policy() if no_capital_from is None
                       else parse_domination_no_capital_from_turn(str(no_capital_from)))
    args.restart_domination_no_capital_from_turn = no_capital_from
    no_capital_level = domination_no_capital_level_policy()
    args.restart_domination_no_capital_level_techs = no_capital_level
    if no_capital_from > 0 and getattr(args, "civvis_victory", None) == "domination":
        speed = getattr(args, "speed", None)
        print(f"[policy] a domination game holding no rival original capital for "
              f"{DOMINATION_NO_CAPITAL_TURNS} turns running from turn "
              f"{online_turns(no_capital_from, speed)} is retired (operator 2026-11-10; "
              f"from turn {no_capital_from} at Online, scaled to {speed})", flush=True)
        if no_capital_level > 0:
            print(f"[policy] ... unless it holds {no_capital_level:.0%} of the best "
                  "rival's techs or more: a level game plays on", flush=True)
    # Lane rule 2026-11-17: see `science_out_of_reach_reading`. Off unless the
    # host policy file names a share; `_play` reads both from `args`.
    passed_victories = getattr(args, "victories_off", None) is not None
    args.victories_off = requested_victories_off(args)
    if args.victories_off:
        print(f"[policy] victory types requested off: {', '.join(args.victories_off)}"
              + (" (as the climb read them when this attempt launched)"
                 if passed_victories else ""),
              flush=True)
    science_behind = science_behind_policy()
    science_behind_from = science_behind_from_turn_policy()
    args.restart_science_behind_techs = science_behind
    args.restart_science_behind_from_turn = science_behind_from
    args.restart_science_behind_spare_dvp = science_behind_spare_dvp_policy()
    if science_behind > 0 and getattr(args, "civvis_victory", None) == "science":
        print(science_out_of_reach_notice(science_behind, science_behind_from,
                                          getattr(args, "speed", None)), flush=True)
        if args.restart_science_behind_spare_dvp > 0:
            print(f"[policy] ... unless it holds {args.restart_science_behind_spare_dvp} "
                  "Diplomatic Victory points or more: its Congress road plays out", flush=True)
    if production_share > 0:
        speed = getattr(args, "speed", None)
        print(f"[policy] a game whose Production stays under {production_share:.0%} "
              f"of the leader's for {online_turns(PRODUCTION_SHARE_TURNS, speed)} turns "
              f"from turn {online_turns(production_share_from, speed)} is retired "
              f"(operator 2026-10-26; {PRODUCTION_SHARE_TURNS} from turn "
              f"{production_share_from} at Online, scaled to {speed})", flush=True)
    # A saved game can be alive and waiting for its SQLite decision worker even
    # when the interactive capture path is temporarily unavailable (for example
    # while the operator is recording).  Attaching that worker must never run
    # the ordinary launcher's startup/teardown lifecycle: both ends would stop
    # the healthy, already-loaded game.
    if getattr(args, "attach_running", False):
        hold_macos_awake()
        if not gamelock.acquire(args.tag, wait_s=args.lock_wait,
                                require_verification_intent=True):
            halt = gamelock.operator_halt_description()
            if halt is not None:
                print(f"game attach blocked: {halt}", file=sys.stderr)
                return 6
            foreign = gamelock.foreign_run(args.tag)
            print(f"another run holds the game: {foreign or gamelock.describe()}",
                  file=sys.stderr)
            return 6
        try:
            return _attach_running_game(args)
        finally:
            # The attached process owns the controller lock, not the Civ VI
            # process.  Releasing it permits the normal supervisor to take the
            # next completed game, while preserving a live save on any attach
            # failure for a safe retry.
            gamelock.release()
    # One run at a time against this installation. Two harnesses share one mod
    # directory, one log and one process; the second one's install lands in the
    # middle of the first one's game and neither notices.
    if not vision.available():
        print(
            "Pillow is required for verified Civ VI menu navigation; install it with "
            "python3 -m pip install --user Pillow",
            file=sys.stderr,
        )
        return 2
    # A launch we cannot make must not take the lock, install a controller
    # or enter the cleanup that quits a game. Attaching uses the path above.
    blocker = launcher.launch_blocker()
    if blocker:
        reason = gamelock.operator_halt_description() or blocker
        print(f"game start blocked: {reason}", file=sys.stderr)
        return 6
    hold_macos_awake()
    wait_for_unlocked_session()
    if not gamelock.acquire(args.tag, wait_s=args.lock_wait,
                            require_verification_intent=True):
        halt = gamelock.operator_halt_description()
        if halt is not None:
            print(f"game start blocked: {halt}", file=sys.stderr)
            return 6
        foreign = gamelock.foreign_run(args.tag)
        print(f"another run holds the game: {foreign or gamelock.describe()}",
              file=sys.stderr)
        return 6
    try:
        return _play(args)
    finally:
        # The installation is exclusively ours while this lock is held. An
        # interrupt or unexpected exception must not leave the game advancing
        # after its event stream and mirror have stopped. Uninstall before
        # releasing the lock, or our atexit handler can race the next run's
        # installation.
        try:
            # A game parked for a restart in place is the next run's to start.
            if not restart_handoff.parked_for(args.tag):
                launcher.stop()
        finally:
            try:
                _uninstall_owned_mod(
                    args.tag,
                    os.environ.get("CIVVIS_PREINSTALLED_CONTROL_MOD") == "1",
                )
            finally:
                gamelock.release()


def _attach_running_game(args: argparse.Namespace) -> int:
    """Attach the log relay and CIVVIS brain to an already-loaded save.

    This is intentionally smaller than :func:`_play`: the launcher, visual
    bootstrap, and capture-driven popup routines all belong to a *new* game and
    are unsafe to invoke against an operator's live save.  The game-side mod
    already owns the turn loop; it only needs the append-only event relay and
    the SQLite decision worker restored.
    """
    if not args.civvis_decides:
        print("--attach-running requires --civvis-decides", file=sys.stderr)
        return 2

    run_dir = RUN_ROOT / args.tag
    run_dir.mkdir(parents=True, exist_ok=True)
    orders_db = orders_db_path(run_dir, args.orders_db)
    args.orders_db = str(orders_db)
    config = build_config(args)
    installed = modinstall.installed_config()
    target = modinstall.install_dir()
    if (not target.is_dir() or installed is None
            or installed.get("RunTag") != config["RunTag"]
            or installed.get("DealSessions") != config["DealSessions"]
            or installed.get("OrdersDb") != config["OrdersDb"]):
        print("the installed control mod does not match the live saved game",
              file=sys.stderr)
        return 3
    # Attaching cannot change this board. Verify the policy recorded by the
    # mod that started it, not a host policy edited for the next game.
    args.victories_off = config["VictoriesOff"] = installed.get("VictoriesOff") or []
    args.rival_mods = config["RivalMods"] = installed.get("RivalMods") or []
    config.pop("AiFixTrial", None)
    config.update(own_mod_config(args))

    binary = Path(args.civvis_bin).expanduser() if args.civvis_bin else (
        REPO_ROOT / "target" / "release" / "civvis_orders"
    )
    if not binary.is_file():
        print(f"CIVVIS decision binary does not exist: {binary}", file=sys.stderr)
        return 4

    # EventLogBridge begins at Automation.log's start on purpose.  It recovers
    # the current state's one missing board after a player process exits, while
    # its multiset accounting keeps an already-recorded run lossless.
    bridge = watch.EventLogBridge(run_dir, tag=args.tag)
    events_path = run_dir / "events.jsonl"
    try:
        event_offset = events_path.stat().st_size
    except OSError:
        event_offset = 0

    # A caller that knows this is an AutoSave reload gives its opening turn.
    # Do not let a newer historical journal row impersonate the live board.
    state = {
        "turn": (args.attach_replay_turn
                 if args.attach_replay_turn is not None else -1),
        "score": -1,
        "outcome": None,
        "seat": None,
        "configured": False,
        "modes": None,
        "mode_mismatch": False,
        "ruleset": None,
        "founds": [],
        "cities_at_60": None,
        # ⭐ CITY DEVELOPMENT, from the last `state` frame that listed cities.
        # The empire's Emperor failure is conversion rather than width — it
        # holds 0.83 of the leader's cities and turns each into 0.30 of their
        # science — and `gene_screen` records these per seat since 2026-09-10.
        # The live row carried nothing comparable, so the ledger could not ask
        # whether the simulator builds the way the live seat does.
        "districts": None,
        "buildings": None,
        "developed_cities": None,
        "operator_retire_event": None,
        "operator_retired": None,
    }
    terminal = False
    pending_identity = None
    last_retire_attempt = 0.0

    def observe(event: dict) -> None:
        nonlocal terminal
        if event.get("run") != args.tag:
            return
        kind = event.get("kind")
        if kind in ("state", "turn"):
            try:
                turn = int(event.get("turn", -1))
            except (TypeError, ValueError):
                turn = -1
            if turn >= 0:
                state["turn"] = max(state["turn"], turn)
        if kind == "state":
            record_development(state, event)
        if kind == "seat":
            state["seat"] = event
            configured, modes_match, ruleset_match = seat_matches_requested(event, args)
            state["configured"] = configured
            state["victory_switch_drift"] = record_victory_switches(event, args)
            timing_drift = order_queue_timing_drift(event, args)
            if timing_drift:
                print("[agent] queue timing override unverified: " + "; ".join(timing_drift),
                      file=sys.stderr, flush=True)
            state["modes"] = event.get("modes")
            state["mode_mismatch"] = not modes_match
            state["ruleset"] = event.get("ruleset")
            state["ruleset_match"] = ruleset_match
        elif kind == "found":
            turn = event.get("turn")
            if isinstance(turn, int):
                state["founds"].append(turn)
        elif kind == "turn":
            state["score"] = event.get("score", state["score"])
            if event.get("turn") == OPENING_TEMPO_TURN:
                state["cities_at_60"] = event.get("cities")
            rival_ai_reading(state.setdefault("rival_ai", {}), event)
        if is_terminal_result(event):
            state["outcome"] = event
            terminal = True
        elif kind in ("retired",):
            if _record_attached_operator_retirement(run_dir, args.tag, event):
                print("[attach] the control mod acknowledged Civilization VI "
                      "ACTION_RETIRE; recording operator_retired", flush=True)
                state["operator_retire_event"] = event
                state["operator_retired"] = event
            state["outcome"] = event
            terminal = True

    def process_new_events() -> None:
        nonlocal event_offset
        try:
            with events_path.open("r", errors="replace") as journal:
                journal.seek(event_offset)
                fresh = journal.readlines()
                event_offset = journal.tell()
        except OSError:
            return
        for raw in fresh:
            try:
                observe(json.loads(raw))
            except ValueError:
                continue

    if args.attach_replay_turn is None:
        # Without an explicit AutoSave turn, the complete existing journal is
        # the best available reading of the live seat.
        try:
            with events_path.open("r", errors="replace") as journal:
                for raw in journal:
                    try:
                        observe(json.loads(raw))
                    except ValueError:
                        continue
        except OSError:
            pass
    bridge.pump()
    process_new_events()
    if terminal:
        reason = ("operator_retired" if state.get("operator_retired")
                  else "completed")
        write_attached_summary(args, config, state, run_dir, reason)
        print(f"[attach] game already completed with "
              f"{state['outcome'].get('kind')} at turn {state['turn']}", flush=True)
        return 0

    brain_log = (run_dir / "brain.log").open("a", buffering=1)
    brain = None
    first_brain = True

    def start_brain() -> subprocess.Popen:
        nonlocal first_brain
        command = supervised_brain_command(args, run_dir, orders_db, binary)
        # Civ VI autosaves at an opening turn.  Its previous incarnation may
        # already have a terminal journal row, so deliberately reopen only the
        # live save's turn once; subsequent worker restarts use SQLite's normal
        # ready checkpoint.
        if first_brain and args.attach_replay_turn is not None:
            command += ["--replay-turn", str(args.attach_replay_turn)]
        first_brain = False
        proc = subprocess.Popen(
            command,
            cwd=REPO_ROOT,
            stdout=brain_log,
            stderr=subprocess.STDOUT,
            text=True,
        )
        print(f"[attach] CIVVIS decision worker pid={proc.pid} "
              f"replay_turn={args.attach_replay_turn}", flush=True)
        return proc

    def stop_brain() -> None:
        nonlocal brain
        if brain is not None and brain.poll() is None:
            brain.terminate()
            try:
                brain.wait(timeout=15)
            except subprocess.TimeoutExpired:
                brain.kill()
                brain.wait(timeout=5)
        brain = None

    def process_operator_retirement() -> None:
        nonlocal pending_identity, last_retire_attempt
        request = operator_retire.read_pending_request(run_dir, args.tag)
        if request is None:
            return
        identity = (request.get("tag"), request.get("requested_utc"))
        now = time.monotonic()
        if (identity == pending_identity
                and now - last_retire_attempt < OPERATOR_RETIRE_RETRY_S):
            return
        pending_identity = identity
        last_retire_attempt = now
        if state["turn"] < 0:
            detail = "no current game turn is available for the native retire request"
            sent = False
        else:
            sent = request_retire(
                orders_db, args.tag, state["turn"],
                str(request.get("reason") or "operator"),
            )
            detail = ("wrote native retire order; awaiting control-mod acknowledgement"
                      if sent else "could not write the native retire order")
        try:
            operator_retire.record_attempt(run_dir, request, detail)
        except OSError as error:
            print(f"[attach] could not record retirement state: {error}",
                  file=sys.stderr, flush=True)
        print(f"[attach] {'requested' if sent else 'waiting'}: {detail}",
              flush=True)

    # A brain's normal deadline is a maintenance boundary, not an in-game
    # outcome.  Restart it while the game is still alive so a long validation
    # session never loses its decision channel merely because a timer elapsed.
    brain = start_brain()
    last_heartbeat = 0.0
    last_focus = 0.0
    core_missing_since: float | None = None
    stop_mirror_sync = None
    try:
        # The prior supervisor can leave a mirror ack in this same live DB.
        stop_mirror_sync = mirror_sync.start_relay(args.tag, orders_db,
                                                   lambda: state.get("turn"))
        while not terminal:
            copied = bridge.pump()
            if copied:
                process_new_events()
            process_operator_retirement()
            if brain.poll() is not None:
                code = brain.returncode
                print(f"[attach] decision worker exited ({code}); restarting "
                      "against the live game", flush=True)
                time.sleep(2.0)
                brain = start_brain()
            now = time.monotonic()
            last_focus = maintain_game_focus(args.focus_every, last_focus)
            if env.game_pids():
                core_missing_since = None
            elif core_missing_since is None:
                core_missing_since = now
                print("[attach] Civ VI process is absent; waiting briefly for "
                      "the final game event", flush=True)
            elif now - core_missing_since >= 30.0:
                print("[attach] Civ VI exited without a final game event", flush=True)
                return 5
            if now - last_heartbeat >= 60.0:
                last_heartbeat = now
                print(f"[attach] live turn={state['turn']} relayed={copied}",
                      flush=True)
            time.sleep(0.1)
    finally:
        if stop_mirror_sync is not None:
            stop_mirror_sync()
        stop_brain()
        brain_log.close()

    reason = ("operator_retired" if state.get("operator_retired")
              else "completed")
    write_attached_summary(args, config, state, run_dir, reason)
    print(f"[attach] game completed with {state['outcome'].get('kind')} "
          f"at turn {state['turn']}", flush=True)
    return 0


#: (default majors, default city-states) per map size, as the shipped Create
#: Game sets them when the size is chosen: `Base/Assets/Configuration/Data/
#: MapSizes.xml` (`DefaultPlayers`, `DefaultCityStates`), applied by
#: `MapSize_ValueChanged` (`Base/Assets/UI/FrontEnd/GameSetupLogic.lua`).
#: Nothing here asks for any other count, so the seat must report these.
MAP_SIZE_DEFAULTS = {
    "MAPSIZE_DUEL": (2, 3),
    "MAPSIZE_TINY": (4, 6),
    "MAPSIZE_SMALL": (6, 9),
    "MAPSIZE_STANDARD": (8, 12),
    "MAPSIZE_LARGE": (10, 15),
    "MAPSIZE_HUGE": (12, 18),
}
#: The most majors each size admits (`MapSizes.xml` `MaxPlayers`). `--players`
#: may ask for any count from 2 up to this; Create Game spawns the size's
#: `DefaultPlayers` (`MapSize_ValueChanged`), which `install.py` renders to the
#: requested count. Operator 2026-12-03: "start playing 3 civ battles on duel
#: maps" — three majors on a Duel map, which the shipped data allows (2..4).
MAP_SIZE_MAX_PLAYERS = {
    "MAPSIZE_DUEL": 4,
    "MAPSIZE_TINY": 6,
    "MAPSIZE_SMALL": 10,
    "MAPSIZE_STANDARD": 14,
    "MAPSIZE_LARGE": 16,
    "MAPSIZE_HUGE": 20,
}


def requested_players(args: argparse.Namespace) -> int | None:
    """The majors this run asked for: `--players`, else the size's default."""
    players = getattr(args, "players", None)
    if players:
        return int(players)
    expected = MAP_SIZE_DEFAULTS.get(str(getattr(args, "map_size", "")))
    return expected[0] if expected else None


def own_mod_seats(args: argparse.Namespace) -> str:
    """The computer seats that play CIVVIS AI fix in a game of ours ("1,2,3,4,5"),
    or "": every one of them when the game asks for it as its opponent."""
    if not {rival_mods.OWN_NAME, rival_mods.TRIAL_NAME} & set(getattr(args, "rival_mods", None) or []):
        return ""
    players = requested_players(args)
    if players is None:
        raise ValueError(f"no player count for {getattr(args, 'map_size', None)!r}")
    return ",".join(str(seat) for seat in range(1, players))


def own_mod_config(args: argparse.Namespace) -> dict:
    """What the control mod is told about CIVVIS AI fix in a game of ours. The
    key of a trial build is absent from every other game's, not false in it."""
    trial = rival_mods.TRIAL_NAME in (getattr(args, "rival_mods", None) or [])
    return {"AiFixSeats": own_mod_seats(args), **({"AiFixTrial": True} if trial else {})}


def setup_drift(event: dict, args: argparse.Namespace) -> list[str]:
    """How the game's majors and city-states differ from the size's defaults.

    ★★★ A SIZE CAN READ BACK RIGHT WHILE THE GAME AROUND IT IS WRONG. The map
    script and size can be made static Create Game defaults
    (`CivvisControlConfig.xml`), which skips the picker but no longer goes
    through the UI handler that resets the player and city-state counts for
    the chosen size; a Tiny map left holding Small's counts would read
    `MAPSIZE_TINY` everywhere and be a different game. Each count is checked
    only when the seat reported an integer: an older mod that reports nothing
    is unverified, not wrong, the same rule `ruleset_match` follows.

    ★★★ A RELOADED GAME HAS HAD TURNS TO LOSE PLAYERS. The seat counts the
    majors and city-states alive now, and a `--load-save` continuation joins
    the game mid-way. Live Deity Gran Colombia civvis-20261112T092252Z (Tiny
    Pangaea, four majors) stalled in a rival's turn at t116 holding 12 cities
    and twice the best rival's production; one rival had been eliminated by
    then, so the reload of AutoSave_0112 reported `players 3`, read as drift,
    and the continuation was filed `wrong_game_configuration` and thrown
    away. Fewer than the size's defaults is the game's own history on a
    reload; more than the defaults cannot come from play, and a fresh game
    must still match exactly.
    """
    expected = MAP_SIZE_DEFAULTS.get(str(event.get("size") or args.map_size))
    if expected is None:
        return []
    reloaded = bool(getattr(args, "load_save", None))
    drift = []
    # `--players` replaces the size's default majors (install.py renders it as
    # the size's DefaultPlayers); city-states stay the size's own.
    majors = int(getattr(args, "players", None) or expected[0])
    for field, want in (("players", majors), ("city_states", expected[1])):
        have = event.get(field)
        if isinstance(have, int) and not isinstance(have, bool) and have != want:
            if reloaded and 0 < have < want:
                continue
            drift.append(f"{field} {have} != {want}")
    return drift


#: Real Strategy re-chooses a major's strategy once it has held it
#: RST_STRATEGY_NUM_TURNS_MUST_BE_ACTIVE (5) speed-scaled turns, on every turn
#: after that, so on any speed up to Marathon (x3) a working script refreshes
#: every major well inside this many turns. Older than this, it has stopped.
RIVAL_AI_STALE_TURNS = 30


def rival_ai_reading(record: dict, event: dict) -> None:
    """Fold a `turn` record's `rival_ai` (CivvisRivalAi) into `record`.

    Operator 2026-12-06: "please get real strategy working correctly so we can
    playtest this." Per major: every change of chosen strategy as
    `[turn, strategy]`, and the turn of its last refresh.
    """
    reading, turn = event.get("rival_ai"), event.get("turn")
    if not isinstance(reading, dict) or not isinstance(turn, int) or isinstance(turn, bool):
        return
    players = record.setdefault("players", {})
    for player, row in reading.items():
        if not isinstance(row, dict):
            continue
        mine = players.setdefault(str(player), {"strategies": []})
        strategy = row.get("strategy")
        if isinstance(strategy, str) and (not mine["strategies"]
                                          or mine["strategies"][-1][1] != strategy):
            mine["strategies"].append([turn, strategy])
        refreshed = row.get("refreshed")
        if isinstance(refreshed, int) and not isinstance(refreshed, bool):
            mine["refreshed"] = refreshed
        fault = row.get("fault")
        if isinstance(fault, str) and fault not in mine.setdefault("faults", []):
            mine["faults"].append(fault)
    record["readings"] = record.get("readings", 0) + 1
    record["turn"] = turn
    if isinstance(event.get("local_player"), int):
        record["seat"] = event["local_player"]


def rival_ai_summary(record: dict | None) -> dict | None:
    """The run summary's `rival_ai`: None in a game that never reported one.

    `thinking` is False when a rival major (our own seat aside) has no chosen
    strategy or one older than RIVAL_AI_STALE_TURNS at the last reading:
    the mod loaded but its script is not choosing.
    """
    if not record or not record.get("readings"):
        return None
    turn, seat = record.get("turn"), record.get("seat")
    players = record.get("players") or {}
    stale = []
    for player, row in sorted(players.items()):
        if seat is not None and player == str(seat):
            continue
        refreshed = row.get("refreshed")
        chosen = [s for _, s in row.get("strategies") or [] if s != "NONE"]
        if (not chosen or not isinstance(refreshed, int) or refreshed < 0
                or turn - refreshed > RIVAL_AI_STALE_TURNS):
            stale.append(player)
    return {"readings": record["readings"], "turn": turn, "seat": seat,
            "players": players, "stale": stale, "thinking": not stale}


def ai_fix_builds(args: argparse.Namespace) -> list[str]:
    """The builds of CIVVIS AI fix that play in this game, as the seat names them."""
    if getattr(args, "ai_fix_levers", None):
        return [rival_mods.TRIAL_NAME]
    if not getattr(args, "ai_fix_seats", None):
        return []
    if not getattr(args, "ai_fix_trial", False):
        return [rival_mods.OWN_NAME]
    published = getattr(args, "ai_fix_rest", None) == "published"
    return [rival_mods.TRIAL_NAME, *([rival_mods.OWN_NAME] if published else [])]


def rival_mods_drift(event: dict, args: argparse.Namespace) -> list[str]:
    """How the rival AI mods the game says are active differ from `--rival-mods`.

    The seat reports which of the known rival AI mods (`rival_mods.REGISTRY`)
    are active, by id (`Modding.IsModActive`, the shipped
    `Base/Assets/UI/Civ6Common.lua:765` check). A game against a different
    opponent is a different measurement in both directions: Real Strategy
    missing from a game filed under it, or left on in a stock-AI game. An
    older mod that reports nothing is unverified, not wrong, the rule
    `setup_drift` follows.

    CIVVIS AI fix, our own Workshop mod, is the exception one way: a Steam
    subscription turns it on in every game of the account, and stopping the
    lane over it would stop it on every Mac at once. Such a game is played and
    filed under what it was played against (`rival_mods_active`, and
    `live_status.py`'s opponent table reads the same answer).
    """
    reported = event.get("rival_mods")
    if not isinstance(reported, list):
        return []
    have = rival_mods.names_for_ids(reported)
    want = sorted([*(getattr(args, "rival_mods", None) or []),
                   *ai_fix_builds(args)])
    if rival_mods.OWN_NAME not in want:
        have = [name for name in have if name != rival_mods.OWN_NAME]
    if have != want:
        return [f"rival AI mods {have or 'none'} != requested {want or 'none'}"]
    return []


#: `<tag>-contN`: a run that reloaded one of the saves of the game `<tag>`.
CONTINUATION_TAG = re.compile(r"(?P<opening>.+?)-cont[0-9]+")
#: What a continuation's seat shares with its opening's when both are one game.
SAME_GAME_KEYS = ("map_seed", "game_seed", "leader", "map", "size", "difficulty")


def opening_seat(tag: str, runs: Path | None = None) -> dict | None:
    """The seat the opening run of a continuation's game recorded: the first
    `seat` event of `<runs>/<opening>/events.jsonl`. None for a tag that is no
    continuation, and when that run or its seat is not on this host."""
    match = CONTINUATION_TAG.fullmatch(tag or "")
    if not match:
        return None
    opening = match["opening"]
    try:
        with open((RUN_ROOT if runs is None else runs) / opening / "events.jsonl",
                  encoding="utf-8", errors="replace") as handle:
            for line in handle:
                if '"seat"' not in line:
                    continue
                try:
                    event = json.loads(line)
                except ValueError:
                    continue
                if (isinstance(event, dict) and event.get("kind") == "seat"
                        and event.get("run") == opening):
                    return event
    except OSError:
        return None
    return None


def seat_with_opening_roster(seat: dict | None, tag: str, runs: Path | None = None) -> dict | None:
    """A continuation's seat as its summary records it: `players` is the
    table the game opened with, and `alive_players` what the reload counted.

    The seat counts the majors alive when the game loads (`setup_drift`'s
    note), so a save reloaded after an elimination says one player fewer than
    the table had. The readings that file a game by its table
    (`research_page.rate_table`, ELO Rankings' columns) take `players` as the
    table: live Emperor civvis-t11-20261211T040021Z, a six-player Continents
    game with the Diplomatic and Religious victories off, was killed twice
    and its last run reloaded AutoSave with five majors alive. Its summary
    said `players 5`, no table held it, and SwingVote's cell in that column,
    which the game was dealt to fill, stayed empty. Four finished games in
    the 30 days before went the same way.

    The opening's count is taken only when its seat is the same game by
    `SAME_GAME_KEYS` (both seeds, leader, map, size and difficulty, every one
    reported) and counted more players than the reload did. Anything else
    leaves the seat as the game reported it.
    """
    if not isinstance(seat, dict) or type(seat.get("players")) is not int:
        return seat
    opening = opening_seat(tag, runs)
    if not isinstance(opening, dict) or type(opening.get("players")) is not int:
        return seat
    if any(opening.get(key) is None or opening.get(key) != seat.get(key) for key in SAME_GAME_KEYS):
        return seat
    if opening["players"] <= seat["players"]:
        return seat
    return {**seat, "players": opening["players"], "alive_players": seat["players"]}


def seat_matches_requested(
    event: dict, args: argparse.Namespace
) -> tuple[bool, bool, bool | None]:
    """Return (full_config_match, modes_match, ruleset_match) from the game's own
    seat report.

    ⚠⚠ `ruleset_match` IS THREE-WAY AND THE THIRD STATE IS THE POINT. `True` is
    the game reporting the ruleset that was asked for, `False` is it reporting a
    different one, and `None` is it not managing to report at all. Only `False`
    is a refusal. Collapsing `None` into `False` — treating "we could not read
    it" as "it was wrong" — cost three complete games on 2026-08-18:
    `civvis-20260818T032030Z` (223 turns, score 937, ended on a rival's
    VICTORY_CULTURE), `040903Z` (250 turns, score 1138, lead -24) and `045332Z`
    (250 turns, score 683). Their seat events reported EVERY other axis
    correctly — difficulty, size, speed, map script, leader, modes — and only
    the ruleset string came back `?`, because the mod's guarded `GameInfo`
    lookup raised on a value that was already a type name (see `typeName` in
    `CivvisControlAgent.lua`). All three were filed as `wrong_ruleset` and
    thrown away.

    ★★★★★ THE RULESET WAS THE ONE SETTING THIS HARNESS SET AND NEVER READ BACK.
    Difficulty, size, speed, map, leader and modes are all verified from inside
    the game — because `setup: "(absent)"` on this build means a requested
    setting can silently fail to apply, which is the entire reason this check
    exists. `--ruleset` was passed to the mod and taken on trust.

    That is the same shape as the game-modes defect one flag up: GAMEMODE_HEROES
    ran on a live game while every log said plain Gathering Storm, because
    nothing reported it. CIVVIS models Gathering Storm and nothing else, so a
    Vanilla or Rise & Fall game is not a weaker measurement of the same thing —
    it is a different game, with different technologies, costs and units. The
    compiled gameplay cache on this development machine was found to be a
    Vanilla database, so a session running the wrong ruleset is not a
    hypothetical failure here.
    """
    modes = event.get("modes")
    modes_match = modes is not None and sorted(modes) == sorted(args.game_mode)
    reported_ruleset = event.get("ruleset")
    # An older mod build reports nothing and "?" is the mod's own answer for a
    # value it could not resolve. Neither is agreement -- a missing `modes` list
    # is not an empty one -- but neither is disagreement either, so both answer
    # `None`. Evidence of a wrong game requires the game to have said so.
    ruleset_match = (
        None if reported_ruleset is None or reported_ruleset == UNREADABLE
        else reported_ruleset == args.ruleset
    )
    return (
        event.get("difficulty") == args.difficulty
        and event.get("size") == args.map_size
        and event.get("speed") == args.speed
        and event.get("map") == args.map
        and not setup_drift(event, args)
        and not rival_mods_drift(event, args)
        and not victory_switch_drift(event, args)
        and not order_queue_timing_drift(event, args)
        and (args.leader is None or event.get("leader") == args.leader)
        and modes_match
        and (not getattr(args, "action_transitions", False) or event.get("action_transitions") is True)
        and (not getattr(args, "isolated_action_probes", False) or event.get("isolated_action_probes") is True)
        # `is not False`, not truthiness: an unreadable ruleset leaves the rest
        # of the seat report standing. `configured` gates BOTH the ladder's
        # comparability column and `finished()`, which stops a run at the seat
        # event, so folding `None` in here does not merely mislabel a row -- it
        # refuses to play the game at all.
        and ruleset_match is not False,
        modes_match,
        ruleset_match,
    )


#: How long a game without a retained win movie keeps its final screen.
#: Losses and unrecorded T9 benchmark wins only need a brief look at the
#: result rather than holding up the next game for a cinematic.
LOSS_SCREEN_HOLD_S = 3.0
VICTORY_MOVIE_FALLBACK_S = 45.0
VICTORY_MOVIE_TIMEOUT_S = 180.0
VICTORY_RESULT_HOLD_S = 3.0


def should_finish_t9_win_movie(tag: str, seat: dict | None, configured: bool) -> bool:
    """Keep a full movie unless the keeper explicitly excludes this native seat."""
    if not (tag.startswith("civvis-t9-") and configured and seat
            and seat.get("ctx") == "agent" and seat.get("run") == tag
            and seat.get("difficulty") in (
                "DIFFICULTY_PRINCE", "DIFFICULTY_KING",
                "DIFFICULTY_EMPEROR", "DIFFICULTY_IMMORTAL")):
        return True
    # These are the clip keeper's two path overrides. Do not assume all local
    # automation writes to the default clips location.
    runs = Path(os.environ.get("CIVVIS_CLIPS_RUNS", Path.home() / "civvis-civ6-runs"))
    clips = Path(os.environ.get("CIVVIS_CLIPS_DIR", runs / "clips"))
    try:
        (clips / "deity-only").stat()
    except OSError:
        return True
    # Recording may have started before the preference changed or before
    # the keeper knew the difficulty. Cut the hold only if staging is absent,
    # not if we were unable to read it.
    try:
        (clips / "staging" / tag).stat()
    except FileNotFoundError:
        return False
    except OSError:
        pass
    return True


def end_game_hold_seconds(outcome: dict, requested: float, *, finish_win_movie: bool = True) -> float:
    """The final-screen hold for a winning movie or a short result view."""
    if finish_win_movie and isinstance(outcome, dict) and outcome.get("won") is True:
        return max(requested, VICTORY_MOVIE_FALLBACK_S)
    return min(requested, LOSS_SCREEN_HOLD_S)


def hold_native_victory(tail, outcome: dict, requested: float, record) -> None:
    """Drain the UI log until the native movie finishes, then show its result.

    A missing movie callback gets a bounded fallback and an explicit incomplete
    receipt. Publishers must not mistake that fallback for a completed movie.
    """
    started = time.monotonic()
    finished_at = None
    movie_started = False
    while True:
        now = time.monotonic()
        for event in tail.poll():
            record(event)
            if event.get("kind") == "victory_movie_started":
                movie_started = True
            elif event.get("kind") == "victory_movie_finished":
                movie_started = True
                finished_at = now
        if finished_at is not None and now >= max(started + requested,
                                                  finished_at + VICTORY_RESULT_HOLD_S):
            record(dict(kind="victory_presentation_complete", complete=True,
                        turn=outcome.get("turn"), seconds=now - started))
            return
        fallback = end_game_hold_seconds(outcome, requested)
        if (not movie_started and now - started >= fallback) or now - started >= max(VICTORY_MOVIE_TIMEOUT_S, requested):
            record(dict(kind="victory_presentation_complete", complete=False,
                        turn=outcome.get("turn"), seconds=now - started,
                        reason="movie_completion_not_observed"))
            return
        time.sleep(0.1)


def summary_reason(state: dict, reason: str) -> str:
    """How the run ended: a refusal outranks the loop's own reason.

    A run that never played the game being measured is a refusal, not a result,
    and must not be filed beside games that were played and lost. Wrong modes
    and a wrong ruleset are both that; so is a seat that disagrees with the
    request on any other axis.

    ⚠ NOTHING ELSE MAY TAKE THE COLUMN. `reason` is the only field saying how a
    game ENDED, so a refusal written over it destroys the ending. That is what
    an unreadable ruleset used to do: `civvis-20260818T032030Z` ended on a
    rival's culture victory at turn 223 and the ledger recorded `wrong_ruleset`.

    The three-way `ruleset_match` is carried into the state and collapsed HERE,
    rather than being flattened into a boolean at the seat event, so the one
    place that turns "the game disagreed" into a refusal is a place a test can
    call. `is False` and not truthiness: `None` is the readback failing.
    """
    # An operator retirement is a deliberate, in-game ending.  The control mod
    # emits `retired` only after it has issued Civilization VI's own
    # ACTION_RETIRE, so preserve that event even if a diagnostic readback was
    # incomplete in the same poll; otherwise the ledger loses the operator's
    # actual reason.
    if state.get("operator_retire_event"):
        return "operator_retired"
    if state.get("ruleset_match") is False:
        return "wrong_ruleset"
    if state.get("mode_mismatch"):
        return "wrong_game_modes"
    if state.get("victory_switch_drift"):
        return "wrong_game_victories"
    if state.get("seat") and not state.get("configured"):
        return "wrong_game_configuration"
    # The harness's own decision to stop is an ending too, and it must be
    # legible as one: an abandoned game filed as `stopped` is a wedge in the
    # ledger's eyes. Only the loop's own stop is overwritten — a game that
    # exited or stalled in the same poll keeps that reason.
    if state.get("abandoned") and reason == "stopped":
        return "abandoned"
    return reason


def attached_summary(args: argparse.Namespace, config: dict, state: dict,
                     run_dir: Path, reason: str) -> dict:
    """Build the durable summary for a capture-free attach completion.

    Attach mode deliberately skips the visual bootstrap, but it still owns a
    complete Civ VI run.  Keeping its summary shape close to the normal player
    summary lets the ladder use the same outcome/configuration gates.
    """
    outcome = state.get("outcome") or None
    summary = {
        "tag": args.tag,
        "finished_utc": utc_stamp(),
        "difficulty": config["Difficulty"],
        "map_size": config["MapSize"],
        "speed": config["GameSpeed"],
        "seed_probe": getattr(args, "seed_probe", False),
        "seed_request": config.get("MapSeed"),
        "max_turns": config["MaxTurns"],
        "reason": summary_reason(state, reason),
        "configured": bool(state.get("configured")),
        "modes": state.get("modes"),
        "modes_requested": sorted(getattr(args, "game_mode", []) or []),
        "ruleset": state.get("ruleset"),
        "ruleset_requested": args.ruleset,
        "last_turn": state.get("turn"),
        "last_score": state.get("score"),
        "seat": seat_with_opening_roster(state.get("seat"), args.tag),
        "victories_off": config.get("VictoriesOff") or [],
        # The rivals' AI mods asked for, and the ones the game said were active.
        "rival_mods": config.get("RivalMods") or [],
        "rival_mods_active": state.get("rival_mods"),
        # What the rival AI mod chose for each major (`rival_ai_summary`).
        "rival_ai": rival_ai_summary(state.get("rival_ai")),
        "outcome": outcome,
        "operator_retire": (state.get("operator_retired")
                             or state.get("operator_retire_event")),
        "victory_target": (args.civvis_victory
                            if getattr(args, "civvis_decides", False)
                            else None),
        "withheld": (sorted(getattr(args, "civvis_without", []) or [])
                      if getattr(args, "civvis_decides", False) else None),
        "forced": (sorted(run_forced(args))
                    if getattr(args, "civvis_decides", False) else None),
        # The assigned lane's genes `apply_lane_force` added beside `forced`.
        "lane_forced": (sorted(getattr(args, "civvis_lane_with", []) or [])
                         if getattr(args, "civvis_decides", False) else None),
        **screen_record(args),
        "mod_arms": {
            "PeaceDeterrence": getattr(args, "peace_deterrence", None),
            "PeacetimeWarFloors": getattr(args, "peacetime_war_floors", None),
            "CounterResolutions": getattr(args, "counter_resolutions", None),
            "EnvoyPlace": getattr(args, "envoy_place", None),
            "EnvoyLevy": getattr(args, "envoy_levy", None),
            "EnvoyConsider": getattr(args, "envoy_consider", None),
            "ProbeCitizens": getattr(args, "probe_citizens", None),
            "CampusSpecialist": getattr(args, "campus_specialist", None),
            "OrderQueue": getattr(args, "order_queue", None),
            "CapMovesToReach": getattr(args, "cap_moves_to_reach", None),
            "SettlerEscortCapSync": getattr(args, "settler_escort_cap_sync", None),
            "CancelQueuedPaths": getattr(args, "cancel_queued_paths", None),
            "CombatFrames": getattr(args, "combat_frames", None),
            "StrikePreview": getattr(args, "strike_preview", None),
            "MoveFallback": args.move_fallback,
            "StalledOperationRelease": getattr(args, "stalled_operation_release", False),
            "DebugTimeScale": getattr(args, "debug_timescale", None),
            "DebugTimeScaleAB": getattr(args, "debug_timescale_ab", None),
            "OrdersPeekSeconds": 0.02 if getattr(args, "poll_20ms", False) else None,
            "ReplanFrames": getattr(args, "replan_frames", None),
            "ActionTransitions": getattr(args, "action_transitions", False),
            "IsolatedActionProbes": getattr(args, "isolated_action_probes", False),
            "TileDelta": getattr(args, "tile_delta", None),
            "LuxuryQuoteProposals": getattr(args, "luxury_quote_proposals", False),
            "UnansweredProposalWithdraw": getattr(args, "unanswered_proposal_withdraw", False),
            # The two deal switches the live policy turns on beside it
            # (`deploy/live-policy.txt`): without them here a ledger summary
            # cannot say which runs declined a refusal left on the deal screen
            # or asked on the next tick, so neither can be measured.
            "DealAskOnTick": getattr(args, "deal_ask_on_tick", False),
            "DealCounterRefuse": getattr(args, "deal_counter_refuse", False),
            "DvJoinWinner": getattr(args, "dv_join_winner", False),
            "WcJoinPlurality": getattr(args, "wc_join_plurality", False),
            "WcJoinCast": getattr(args, "wc_join_cast", False),
            "DvJoinCast": getattr(args, "dv_join_cast", False),
            "WcCarryTie": getattr(args, "wc_carry_tie", False),
            "WcCarryOffered": getattr(args, "wc_carry_offered", False),
            "WcJoinCompetitions": getattr(args, "wc_join_competitions", False),
            "DvClaimCast": getattr(args, "dv_claim_cast", False),
            "WcMilitaryEdge": getattr(args, "wc_military_edge", False),
            **{key: getattr(args, attr, None) for attr, key, _ in ORDER_QUEUE_TIMINGS},
        },
        "city_two_turn": (sorted(state.get("founds") or [])[1]
                          if len(state.get("founds") or []) >= 2 else None),
        "cities_at_60": state.get("cities_at_60"),
        "districts": state.get("districts"),
        "buildings": state.get("buildings"),
        "developed_cities": state.get("developed_cities"),
    }
    try:
        import civ6_ladder
        order_accounting = civ6_ladder.orders_ledger(run_dir / "events.jsonl")
        if order_accounting is not None:
            summary.update(order_accounting)
        by_kind = civ6_ladder.orders_by_kind(run_dir / "events.jsonl")
        if by_kind:
            summary["orders"] = by_kind
        autonomy = civ6_ladder.seat_autonomy(run_dir / "events.jsonl")
        if autonomy:
            summary["seat_autonomy"] = autonomy
        standing = civ6_ladder.final_standing(run_dir / "events.jsonl")
        if standing:
            summary["rival_best"] = standing[1]
        deals = civ6_ladder.deal_totals(run_dir / "events.jsonl")
        if deals:
            summary["deals"] = deals
        combat = civ6_ladder.combat_totals(run_dir / "events.jsonl")
        if combat:
            summary["combat"] = combat
        boosts = civ6_ladder.boost_totals(run_dir / "events.jsonl")
        if boosts:
            summary["boosts"] = boosts
        marks = civ6_ladder.tech_marks(run_dir / "events.jsonl")
        if marks:
            summary["tech_marks"] = marks
        # And the culture clock beside it: the leading rival's share of the
        # culture victory and the staycationer bar we set against it, from the
        # same frame. The Emperor record's rival victories are majority culture
        # and land ~30 turns earlier than the science ones. Absent when the run
        # never reached t100 or predates the tourism export.
        culture = civ6_ladder.culture_marks(run_dir / "events.jsonl")
        if culture:
            summary["culture_marks"] = culture
        # And the space race to the run's last board: first Spaceport turn,
        # launches completed of four, and the turn of the latest one. Emperor
        # games that reach t200 get 1–3 launches in before a rival wins at
        # t213–228, and the row could not say so. Absent when the mod predates
        # the `science_projects` export.
        launches = civ6_ladder.launch_marks(run_dir / "events.jsonl")
        if launches:
            summary["launch_marks"] = launches
        # Whether we got the space race's Great People, and the bank we held
        # when each came on offer. Absent when the export predates the offers.
        space_people = civ6_ladder.space_person_marks(run_dir / "events.jsonl")
        if space_people:
            summary["space_person_marks"] = space_people
        # And what a change can be graded on when wins are too rare to: the
        # economy against the best rival, the religious race, and conquest.
        summary.update(civ6_ladder.progress_marks(run_dir / "events.jsonl"))
        revisions = civ6_ladder.decider_revisions(run_dir / "runtime_updates.jsonl")
        if revisions:
            summary["decider_revisions"] = revisions
        binaries = civ6_ladder.decider_binaries(run_dir / "runtime_updates.jsonl")
        if binaries:
            summary["decider_binaries"] = binaries
        genome = civ6_ladder.decider_genome(run_dir / "why.log")
        if genome is not None:
            summary["genome_treatments"] = {
                key: genome.pop(key, None)
                for key in ("treatments", "production_on", "ledger_withheld", "forced")
            }
            summary["genome"] = genome
            summary["strategy_requested"] = (
                getattr(args, "civvis_strategy", "") or None)
    except Exception as exc:  # noqa: BLE001 - reporting must not lose the run
        print(f"[attach] bridge-health totals unavailable: {exc}",
              file=sys.stderr, flush=True)
    return summary


def write_attached_summary(args: argparse.Namespace, config: dict, state: dict,
                           run_dir: Path, reason: str) -> None:
    """Write and index one completed capture-free attach run."""
    path = run_dir / "summary.json"
    summary = attached_summary(args, config, state, run_dir, reason)
    summary = with_diagnostic(summary, path)
    path.write_text(json.dumps(summary, indent=2, sort_keys=True))
    try:
        import civ6_ladder
        civ6_ladder.record_summary(path)
    except Exception as exc:  # noqa: BLE001 - the summary remains recoverable
        print(f"[attach] ladder record failed (summary is on disk): {exc}",
              file=sys.stderr, flush=True)
    try:
        import civ6_ladder
        civ6_ladder.publish_run(run_dir.name, run_dir.parent)
    except Exception as exc:  # noqa: BLE001 - publish can be retried later
        print(f"[attach] ledger publish failed (summary is on disk): {exc}",
              file=sys.stderr, flush=True)
    print(f"[attach] wrote summary.json for {args.tag}", flush=True)


def _play(args: argparse.Namespace) -> int:
    production_rank_limit = getattr(args, "restart_below_production_rank", None) or 0
    production_share = getattr(args, "restart_below_leader_production", None) or 0.0
    production_share_from = (getattr(args, "restart_below_leader_production_from_turn", None)
                             or PRODUCTION_SHARE_TURN)
    # The policy's turns are Online turns; see `online_turns`. Scaled here, not
    # where `play` stores them, so a second `_play` on the same args cannot
    # scale them twice.
    production_share_from = online_turns(production_share_from, getattr(args, "speed", None))
    production_share_turns = online_turns(PRODUCTION_SHARE_TURNS, getattr(args, "speed", None))
    early_city_count = getattr(args, "restart_on_early_city_lost", None) or 0
    city_collapse = getattr(args, "restart_on_city_collapse", None) or 0
    city_deficit = getattr(args, "restart_on_city_deficit", None) or 0
    religion_lost_rule = (bool(getattr(args, "restart_on_religion_lost", None))
                          and getattr(args, "civvis_victory", None) == "religious")
    religion_lost_wait = getattr(args, "religion_lost_wait_turns", None)
    if (not isinstance(religion_lost_wait, int) or isinstance(religion_lost_wait, bool)
            or religion_lost_wait < RELIGION_LOST_TURNS):
        religion_lost_wait = RELIGION_LOST_TURNS
    no_capital_from = domination_no_capital_turn(args)
    science_behind, science_behind_from = science_out_of_reach_line(args)
    # A Firaxis self-play run (`FIRAXIS_SELF_PLAY_PREFIX`): its own folder, and
    # what its summary is built from. `None` for every game of ours.
    self_play = {"load_start": host_load()} if firaxis_self_play(args) else None
    if self_play is not None and getattr(args, "ai_fix_lineup", None):
        self_play["requested_lineup"] = args.ai_fix_lineup
    run_dir = run_root(args) / args.tag
    run_dir.mkdir(parents=True, exist_ok=True)
    # Bound the corpus before adding to it. See `prune_old_run_screenshots`.
    pruned_runs, freed_bytes = prune_old_run_screenshots()
    if pruned_runs:
        print(f"[runs] pruned screenshots from {pruned_runs} run(s) older than "
              f"{RUN_SHOT_RETENTION_DAYS}d, freeing "
              f"{freed_bytes / 1_073_741_824:.1f} GB; every events.jsonl kept",
              flush=True)
    if args.load_save and not Path(args.load_save).is_file():
        print(f"saved game does not exist: {args.load_save}", file=sys.stderr)
        return 8
    using_default_orders_db = not args.orders_db
    orders_db = orders_db_path(run_dir, args.orders_db)
    args.orders_db = str(orders_db)
    config = build_config(args)
    events_path = run_dir / "events.jsonl"
    events = events_path.open("a")
    # A GUI launch agent can drive an already installed game but lacks the
    # per-app privacy grant that permits writes inside Civ6.app.  Recovery may
    # therefore preinstall this exact control configuration from the authorized
    # interactive controller, then ask the persistent player to consume it.
    # This narrow escape hatch is deliberately explicit and validates the
    # identity and inbound channel that make a stale control mod dangerous.
    preinstalled_mod = os.environ.get("CIVVIS_PREINSTALLED_CONTROL_MOD") == "1"

    # ★ NEW GAME BY RESTART: the run before this one may have left Civilization
    # VI up with its game parked for us (`civ6_control.restart_handoff`). Taken
    # or not, the handoff is gone after this; a refusal says why and the game
    # is stopped and launched afresh exactly as before.
    handoff = None
    if not preinstalled_mod and not args.load_save:
        handoff, refused = restart_handoff.claim(config, env.game_pids())
        if handoff is not None:
            print(f"[restart] {handoff['from_tag']} parked Civilization VI for this "
                  "run; restarting it in place instead of relaunching", flush=True)
        elif refused:
            print(f"[restart] not restarting in place: {refused}", flush=True)
        if handoff is not None and self_play is not None:
            # A parked game is restarted by the agent that parked it, which
            # plays. A self-play game starts in a fresh Civilization VI.
            print("[restart] a Firaxis self-play run launches afresh", flush=True)
            handoff = None

    if handoff is None and not launcher.stop():
        print("could not stop the previous Civilization VI process", file=sys.stderr)
        return 3
    if using_default_orders_db:
        # The game is stopped above, so this removes only a prior incarnation of
        # this tag.  Never reset an explicitly shared path behind an operator's
        # back: an attached SQLite handle would keep reading the old inode.
        reset_orders_db(orders_db)
    if preinstalled_mod:
        target = modinstall.install_dir()
        installed = modinstall.installed_config()
        if (not target.is_dir() or installed is None
                or installed.get("RunTag") != config["RunTag"]
                or installed.get("DealSessions") != config["DealSessions"]
                or installed.get("OrdersDb") != config["OrdersDb"]):
            print("preinstalled control mod does not match this recovery run",
                  file=sys.stderr)
            return 3
        print(f"using preinstalled {target}")
    else:
        target = modinstall.install(config, drop_index=handoff is None)
        print(f"installed {target}")
    print(f"  difficulty {config['Difficulty']}  map {config['MapSize']}"
          f"  speed {config['GameSpeed']}  max turns {config['MaxTurns']}")

    brain = None
    brain_log = None
    if args.civvis_decides:
        binary = Path(args.civvis_bin).expanduser() if args.civvis_bin else (
            REPO_ROOT / "target" / "release" / "civvis_orders"
        )
        if not binary.is_file():
            print(f"CIVVIS decision binary does not exist: {binary}", file=sys.stderr)
            return 4
        brain_log = (run_dir / "brain.log").open("a", buffering=1)
        command = supervised_brain_command(args, run_dir, orders_db, binary)
        brain = subprocess.Popen(
            command,
            cwd=REPO_ROOT,
            stdout=brain_log,
            stderr=subprocess.STDOUT,
            text=True,
        )
        # ⚠ Print the WHOLE configuration, not a chosen subset. `--war-from-plan`
        # was carried by a second, undeclared brain for as long as it existed, and a
        # banner naming only strategy and victory could not have shown that.
        refresh = ("brain-default" if args.civvis_refresh_seconds is None
                   else args.civvis_refresh_seconds)
        print(f"CIVVIS decision worker pid={brain.pid} strategy={args.civvis_strategy} "
              f"victory={args.civvis_victory} "
              f"war_from_plan={args.civvis_war_from_plan} "
              f"refresh_seconds={refresh} "
              f"deal_sessions={config['DealSessions']} "
              f"forced={args.civvis_with or 'none'} "
              f"withheld={args.civvis_without or 'none'} bin={binary}")

    def stop_brain() -> None:
        nonlocal brain, brain_log
        if brain is not None and brain.poll() is None:
            brain.terminate()
            try:
                brain.wait(timeout=15)
            except subprocess.TimeoutExpired:
                brain.kill()
                brain.wait(timeout=5)
        if brain_log is not None:
            brain_log.close()
            brain_log = None

    # Covers KeyboardInterrupt and unexpected exceptions between the explicit
    # cleanup sites below. Calling it again after a normal run is harmless.
    atexit.register(stop_brain)

    # The control mod is a per-run installation, not a standing feature of the
    # player's Civ6.app. Left behind, it loads into MANUAL games: measured
    # 2026-08-31, a hand-started game opened on turn 2 under the leftover
    # agent, and restarting under the broken bundle seal crashed the game.
    # Kept as a fallback for direct _play callers or an early exception, but
    # ownership is checked so it cannot remove a successor's installation.
    atexit.register(_uninstall_owned_mod, config["RunTag"], preinstalled_mod)

    # ⚠ atexit does NOT run on SIGTERM. CPython's default SIGTERM disposition
    # terminates the process outright, so `stop_brain` above never fires and the
    # brain outlives the harness — and an orphaned brain is not harmless. The
    # climb's `busy()` counts any live `civ6_brain.py` as a running game, so the
    # NEXT attempt dies on "something already holds the game; refusing to stop an
    # unowned run" while the lock file is empty and Civilization VI is down.
    # Measured 2026-08-19: a brain from run civvis-20260819T162342Z was still
    # alive 29 minutes after its game had gone, and every launch in that window
    # failed that way until it was killed by hand.
    #
    # TERM is the ordinary way this process is stopped — the supervisor's own
    # teardown sends it ("requesting clean stop"), so this is the common path,
    # not an edge case. Raising SystemExit hands control back to the normal
    # shutdown, which runs the atexit handler above; 143 is the conventional
    # 128+SIGTERM status.
    def _terminate(signum, _frame):  # noqa: ANN001 - signal handler signature
        raise SystemExit(128 + signum)

    signal.signal(signal.SIGTERM, _terminate)

    # The game this run launched, until it hosts one. A setup that fails stops
    # this child even past a refused quit (`launcher.stop_owned_failed_startup`).
    owned_launch: dict = {"process": None}

    def launch_to_menu() -> bool:
        """Launch Civilization VI and bring it to a placed main menu."""
        if not args.keep_game_options:
            apply_verification_options()
        launcher.clear_run_logs()
        # No game holds the Hall of Fame here; a big one slows the boot ~10 s
        # and the quit ~5 s (`launcher.rotate_hall_of_fame`).
        archived = launcher.rotate_hall_of_fame()
        if archived is not None:
            print(f"[hall-of-fame] archived to {archived}; Civ VI starts a fresh one",
                  flush=True)
        # Measured before the launch, so placing the window as it appears pays no
        # AppKit compile (~1.5 s) while it shows full screen.
        desktop_size()
        # The detector's second signature is read from this log; see
        # `view_bridge_fault`.
        global GAME_STDOUT_LOG
        GAME_STDOUT_LOG = run_dir / "stdout.log"
        setup_clock_start()
        game_process = launcher.launch(stdout=GAME_STDOUT_LOG)
        owned_launch["process"] = game_process
        setup_mark("launched")
        placing = threading.Event()
        placer = place_window_as_it_appears(game_process, placing)
        reached_menu = launcher.wait_for_launched_main_menu(game_process,
                                                            args.startup_timeout)
        placing.set()
        placer.join(timeout=HOST_PROBE_TIMEOUT_S + 1.0)
        if not reached_menu:
            return False
        # Direct launch and the log-backed menu wait do not need a screen frame.
        # Defer the real capture gate until Civ VI is alive and frontmost: that
        # gives stale-stream recovery a verified game target and avoids waiting on
        # an old Cmd-Shift-5 helper before the new run has even started.
        focus_game(GAME_SIDE, GAME_FRACTION)
        wait_for_safe_screen_capture()
        # Establish the requested operator layout before taking any measurements.
        # Menu rows and setup controls are now read from this final geometry.
        place_game(GAME_SIDE, GAME_FRACTION, GAME_VFRACTION)
        setup_mark("menu_reached")
        print("main menu reached; the setup context should host the game now")
        return True

    if handoff is None and not launch_to_menu():
        stop_brain()
        print("the game did not reach the main menu", file=sys.stderr)
        return 3

    # The rivals' seat copies of a `--solo-seats` game write to the same log.
    tail = watch.LogTail(needle=watch.run_needle(args.tag) if getattr(args, "solo_seats", None) else None)
    if handoff is not None:
        # The parked game keeps writing the same Automation.log: start after
        # everything the previous run left in it.
        tail.skip_to_end()
        setup_clock_start()
    state = {
        "hosted": False, "seat": None, "turn": -1, "score": -1,
        "outcome": None, "last_progress": time.monotonic(), "configured": False,
        "modes": None, "mode_mismatch": False,
        # Three-way: True agreed, False disagreed, None never read back.
        "ruleset": None, "ruleset_match": None,
        # The host-side `civvis-games retire` request and the control mod's
        # acknowledgement are distinct: writing the out-of-band order is not a
        # result until the game emits `retired` after ACTION_RETIRE.
        "operator_retire_request": None,
        "operator_retire_event": None,
        "operator_retired": None,
        # ★★★ THE OPENING TEMPO, which is the strongest correlate the live
        # ladder has ever shown. Measured over the 35 completed runs of
        # 2026-08-16/17: cities held at turn 60 correlates r=+0.69 with final
        # lead (<=4 cities -> median lead -479, >=5 -> +46), and the founding
        # turn of the SECOND city correlates r=-0.49 (by t30 -> median -59,
        # after t30 -> -717). Both groups founded the same total number of
        # cities, so this is TEMPO, not ambition — the same law `settler_commit`
        # (+30 Elo for finishing a settler) and `city_target_floor` (-41 Elo
        # for wanting more) already taught from the engine side.
        #
        # Recorded here rather than reconstructed later: every reading above
        # came from a throwaway script over events.jsonl, which means nothing
        # watched it between runs and no treatment could ever be judged on it.
        "founds": [], "cities_at_60": None,
    }
    if self_play is not None:
        # Where `record` finds it: the relay reads the run's state and nothing
        # else of this function's.
        state["firaxis_self_play"] = self_play

    # ⚠⚠⚠ A KILLED RUN LEFT NO RECORD AT ALL, AND THAT IS MOST OF THEM.
    #
    # `summary.json` is written near the end of `main`. A run stopped by a
    # signal never reaches it, so it leaves an events file and nothing else —
    # and the ledger, every "how our games end" tally, and every win rate are
    # computed over the survivors only.
    #
    # Measured 2026-08-30 over the 08-29/30 runs: **53 of 64 runs had no
    # summary**, 17% coverage. The missing 83% are precisely the interesting
    # ones — the parked cores the wedge watchdog kills, which are the dominant
    # way a run dies. So the record was systematically blind to the failure it
    # most needed to show, and biased toward games that ended cleanly.
    #
    # The watchdog signals `civ6_play` with INT and the supervisor's teardown
    # sends TERM, and `_terminate` turns TERM into SystemExit, so both unwind
    # through `atexit`. This writes what the run had reached, once, and only if
    # nothing better exists. `partial` marks it so a consumer can tell a run
    # that was stopped from one that finished; the wedge watchdog's log says
    # which hand stopped it.
    def _partial_summary_if_stopped() -> None:
        path = run_dir / "summary.json"
        if path.exists():
            return
        partial = with_diagnostic(partial_summary(args.tag, config, state), path)
        if self_play is not None:
            # A stopped self-play run still says how far it got, and when.
            try:
                partial["firaxis_self_play"] = firaxis_self_play_summary(
                    self_play, load_start=self_play["load_start"], load_end=host_load(),
                    run_seconds=(partial.get("timing") or {}).get("seconds"))
            except Exception:  # noqa: BLE001 - best-effort evidence at exit
                pass
        # ⭐ A KILLED RUN STILL MEASURED ITS RESEARCH. `killed` and
        # `operator_retired` end most Emperor games (61% in September), so a
        # tech-gap column written only by the finished path would miss the
        # majority of the record. The marks come from events.jsonl, which is
        # on disk before this runs; anything that goes wrong reading it is
        # swallowed, because this is a shutdown hook.
        try:
            import civ6_ladder
            marks = civ6_ladder.tech_marks(run_dir / "events.jsonl")
            if marks:
                partial["tech_marks"] = marks
            culture = civ6_ladder.culture_marks(run_dir / "events.jsonl")
            if culture:
                partial["culture_marks"] = culture
            launches = civ6_ladder.launch_marks(run_dir / "events.jsonl")
            if launches:
                partial["launch_marks"] = launches
            space_people = civ6_ladder.space_person_marks(run_dir / "events.jsonl")
            if space_people:
                partial["space_person_marks"] = space_people
            partial.update(civ6_ladder.progress_marks(run_dir / "events.jsonl"))
        except Exception:  # noqa: BLE001 - best-effort evidence at exit
            pass
        try:
            path.write_text(json.dumps(partial, indent=2, sort_keys=True))
        except OSError:
            pass  # evidence is best effort; it must never fail a shutdown

    atexit.register(_partial_summary_if_stopped)

    desktop_rescues = DesktopRescueQueue()

    def desktop_rescue(kind: str, event: dict, turn: int) -> None:
        """One desktop rescue, on `desktop_rescues`' worker (see that class)."""
        # These shim requests can outlive their dialogue. On the live
        # 20260909T150620Z run, t24 raised Civ VI over Chrome only to find
        # an ordinary card. Defer optional requests before capture/budget
        # work while the shared desktop is in use. The independent,
        # confirmed-stall recovery below can still recover a blocked game.
        # ★ The operator's Pause: a held game's screens are the operator's —
        # they are looking around it — so nothing clicks or presses Escape.
        # The mod's closer stands down too; this catches a request queued
        # just before the hold.
        if state.get("operator_held"):
            print(f"[{kind}] the operator holds the game; leaving "
                  f"{event.get('screen')} to them", flush=True)
            return
        if shared_desktop_in_use():
            print(f"[{kind}] shared desktop in use; deferring optional "
                  f"recovery for {event.get('screen')}")
            return
        # Every desktop request is pixel-classified before any click. A
        # DiplomacyActionView context can remain technically visible while
        # the ordinary map is in front; treating its counter alone as proof
        # caused a live t68 fallback to sweep clicks across an uncovered map.
        #
        # `autoclose_stuck` means twenty close attempts failed. Photograph the
        # exact variant before clicking: dialogue geometry has changed several
        # times, and without the frame a miss cannot be repaired honestly.
        #
        # A leader conversation needs a dialogue option CHOSEN; everything
        # else on this list just needs dismissing. Escape was tried for the
        # conversation case and does nothing at all on it — verified by hand
        # against a live stuck screen — so the two get different treatment.
        screen = event.get("screen")
        reason = (
            "requested desktop help after"
            if kind == "autoclose_desktop" else "gave up after"
        )
        # Capture availability is cheap to check. The visual rescue saves
        # and classifies the same game-window frame: a separate diagnostic
        # capture used to double the timeout cost on a degraded host.
        #
        # The budget still spends one real attempt per screen per minute so
        # a genuinely stuck leader screen is rescued (see the module for why
        # that path may never be removed); the asks in between cost 0.02 s.
        #
        # ⚠ ONLY THE PIXEL PATH IS RATIONED. `WorldCongressBetweenTurns`
        # is dismissed by clicking its shipped close control at a computed
        # rectangle and the rest by Escape; neither reads a frame, so
        # neither may be delayed by a capture the host cannot take. Holding
        # a blocking Congress screen for a minute over an unrelated capture
        # service would be a new outage, not a saving.
        needs_pixels = screen in ("DiplomacyActionView", "LeaderView",
                                  "DiplomacyDealView")
        try:
            capture_state = popup_clear.capture_pause_reason()
        except Exception as error:  # noqa: BLE001 - see below
            # ⚠ THIS RUNS INSIDE `record`, WHICH DRIVES THE WHOLE GAME. An
            # exception here would end the run over a question that is only
            # an optimisation. `capture_pause_reason` catches
            # `CaptureUnavailable`, but `_native_binary()` beneath it can
            # still raise `TimeoutExpired` if the Swift helper has to be
            # recompiled. Unknown means "try it and find out", which is
            # exactly the old behaviour.
            capture_state = None
            print(f"[{kind}] could not read capture availability ({error}); "
                  "treating it as available", file=sys.stderr)
        allowed, budget_note = DESKTOP_RESCUE_BUDGET.spend(screen, capture_state)
        if needs_pixels and not allowed:
            # The event is already in events.jsonl -- `record` writes it
            # before this chain runs -- so returning here loses no history,
            # only the capture.
            print(f"[{kind}] {screen} {reason} {event.get('attempts')} "
                  f"attempts; {budget_note}")
            return
        shot = run_dir / f"autoclose-stuck-turn-{turn}.png"
        attempt_started = time.monotonic()
        if allowed and not needs_pixels:
            screenshot(shot)
        print(f"[{kind}] {screen} {reason} "
              f"{event.get('attempts')} attempts; "
              + (f"diagnostic path {shot} ({budget_note})" if allowed
                 else f"not photographed ({budget_note})"))
        # ⚠⚠ ESCAPE WITH NOTHING TO CLOSE OPENS THE PAUSE MENU, AND THAT KILLS THE
        # RUN. Photographed at the moment of a stall (run civvis-20260730T181327Z,
        # turn 69, three healthy cities at loyalty 100): Civilization VI showing
        # RETURN TO GAME / SAVE / OPTIONS / RETIRE / EXIT TO DESKTOP. A paused game
        # advances no turns, so the harness then recorded its own keystroke as
        # "stalled".
        #
        # The screens that had "given up" were TradeRouteChooser and
        # TechCivicCompletedPopup, and the run had already reached turn 69 WITH them
        # stuck — they were never blocking anything. The blind Escape was more
        # dangerous than the screen it was aimed at.
        #
        # So the key is pressed only for screens known to hold the game. Everything
        # else is reported and left alone, which is the honest response to "the shim
        # gave up on a screen that is not stopping us".
        BLOCKING = ("DiplomacyActionView", "LeaderView", "DiplomacyDealView",
                    "WorldCongressBetweenTurns", "GreatWorkShowcase",
                    "ChooseArtifact")
        if screen in ("DiplomacyActionView", "LeaderView", "DiplomacyDealView"):
            ok, how = dismiss_visually_confirmed_popup(diagnostic_path=shot)
            # ★ THE PREFLIGHT IS A PREDICTION; THIS IS THE ANSWER.
            # `capture_pause_reason()` says "systemstatusd is spinning"
            # whenever that daemon is busy, and measured on this host the
            # spin can be true while captures return in 0.07 s. Rationing a
            # rescue that costs 70 ms saves nothing and delays the only
            # thing that can dismiss a stuck leader screen, so an attempt
            # that came back cheap -- or one whose click landed -- clears
            # the schedule.
            DESKTOP_RESCUE_BUDGET.record_attempt(
                screen, time.monotonic() - attempt_started, dismissed=ok)
        elif screen == "WorldCongressBetweenTurns":
            ok = dismiss_world_congress_between_turns()
            how = "World Congress close control"
        elif screen in BLOCKING:
            ok = press_escape()
            how = "escape"
        else:
            ok = True
            how = "left alone (not a blocking screen)"
        safe_skip = not ok and how.startswith("no safe visible dialogue")
        result = "sent" if ok else "skipped safely" if safe_skip else "FAILED"
        print(f"[{kind}] {how} {result} for {screen}",
              file=sys.stderr if not ok and not safe_skip else sys.stdout)

    hung_rivals = watch.HungRivalSessions()

    def record(event: dict) -> None:
        # ★ RECEIPT TIME — the run's only wall-clock. `Automation.log` carries no
        # clock, so events.jsonl could say an opening board waited 20 polls but
        # never whether the 90 s between two screens went to the game, the log
        # tail or the brain. Stamped once, the moment the line reaches this
        # process; `civ6_brain` measures its answer against it (`brain.log`) and
        # `tools/live_turn_clock.py` reads the per-turn profile from it.
        event.setdefault("utc", datetime.now(timezone.utc)
                         .strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z")
        events.write(json.dumps(event, sort_keys=True) + "\n")
        events.flush()
        kind = event.get("kind")
        if state.get("firaxis_self_play") is not None:
            # After the row is on disk as the mod wrote it.
            firaxis_self_play_unseat(event)
            firaxis_self_play_note(state["firaxis_self_play"], event)
        # Deal sessions closed with the rival's reply still owed: the rival
        # turn that hangs behind one is not waited out (`ai_stall_window`).
        hung_rivals.note(event)
        # The mod's own word that the game stopped (or carries on), relayed to
        # the page beside it; see `civ6_control.live_pause`.
        if kind in ("operator_paused", "operator_pause_held"):
            state["operator_held"] = True
            try:
                live_pause.write_state(args.tag, True, event.get("turn"))
            except OSError as error:
                print(f"[pause] could not report the hold: {error}", flush=True)
            if kind == "operator_paused":
                print(f"[pause] the game is held at turn {event.get('turn')}",
                      flush=True)
        elif kind == "operator_resumed":
            state["operator_held"] = False
            live_pause.release_state(args.tag)
            print(f"[pause] the game resumed at turn {event.get('turn')} after "
                  f"{event.get('held_s')}s", flush=True)
        if kind == "state" and event.get("ctx") == "agent":
            # Re-read every turn: see `victory_race_lead`.
            state["race_lead"] = victory_race_lead(event)
        if kind == "host":
            state["hosted"] = bool(event.get("started"))
            print(f"[setup] host started={event.get('started')}")
        elif kind == "rehost":
            state["hosted"] = True
            print(f"[agent] rehosting: difficulty={event.get('difficulty')} "
                  f"size={event.get('size')} speed={event.get('speed')} "
                  f"max_turns={event.get('max_turns')} humans={event.get('humans')} "
                  f"configured={event.get('configured')} {event.get('error') or ''}")
        elif kind == "turn_limit":
            print(f"[agent] turn limit asked={event.get('asked')} "
                  f"config={event.get('config')} game={event.get('game')}")
        elif kind == "war":
            print(f"[agent] war declared on player {event.get('target')} at "
                  f"({event.get('x')},{event.get('y')}) "
                  f"capital={event.get('capital')} army={event.get('army')}")
        elif kind == "actions" and event.get("missing"):
            print(f"[agent] unavailable actions: {event['missing']}")
        elif kind == "seat":
            state["seat"] = event
            # "Configured" means the game that is being played is the game this
            # run asked for -- read back from inside it, not from the command
            # line. Without this a misclick on the setup screen records a
            # Prince result under a Settler heading.
            # An older mod does not report `modes` at all, and a missing
            # field is not the same answer as an empty list: it means nobody
            # looked. Treat it as unknown rather than as clean, or this gate
            # passes for exactly the runs it was added to catch.
            configured, modes_match, ruleset_match = seat_matches_requested(event, args)
            modes = event.get("modes")
            state["modes"] = modes
            state["mode_mismatch"] = not modes_match
            state["ruleset"] = event.get("ruleset")
            # Carried whole, not flattened: `None` means the mod could not read
            # the ruleset back, which is not evidence that it differed, and it
            # is `summary_reason` that decides what counts as a refusal.
            state["ruleset_match"] = ruleset_match
            state["configured"] = configured
            state["victory_switch_drift"] = record_victory_switches(event, args)
            timing_drift = order_queue_timing_drift(event, args)
            if timing_drift:
                print("[agent] queue timing override unverified: " + "; ".join(timing_drift),
                      file=sys.stderr, flush=True)
            if not state["configured"]:
                print("[agent] the game does not match what was asked for",
                      file=sys.stderr)
            drift = setup_drift(event, args)
            if drift:
                print(f"[agent] setup drift: {'; '.join(drift)} for "
                      f"{event.get('size')} -- refusing to play a different game",
                      file=sys.stderr)
            reported_rivals = event.get("rival_mods")
            state["rival_mods"] = (rival_mods.names_for_ids(reported_rivals)
                                   if isinstance(reported_rivals, list) else None)
            rival_drift = rival_mods_drift(event, args)
            if (rival_mods.OWN_NAME in (state["rival_mods"] or [])
                    and rival_mods.OWN_NAME not in (getattr(args, "rival_mods", None) or [])
                    and not getattr(args, "ai_fix_seats", None)):
                print("[agent] the rivals also play with CIVVIS AI fix, which this "
                      "Steam account subscribes to: the game is filed against it, "
                      "not the AI that was asked for. Unsubscribe, or let Steam "
                      "update the item to a build that sits out.", file=sys.stderr, flush=True)
            if rival_drift:
                print(f"[agent] {'; '.join(rival_drift)} -- refusing to play "
                      f"against a different opponent", file=sys.stderr)
            if ruleset_match is False:
                print(f"[agent] ruleset is {event.get('ruleset')}, "
                      f"asked for {args.ruleset} -- CIVVIS models Gathering Storm "
                      f"and nothing else, so this is a different game", file=sys.stderr)
            elif ruleset_match is None:
                print(f"[agent] ruleset did not read back "
                      f"({event.get('ruleset') or 'UNREPORTED'}); asked for "
                      f"{args.ruleset}. UNVERIFIED, not wrong -- the run "
                      f"continues and the ledger records it as unverified",
                      file=sys.stderr)
            if not modes_match:
                print(f"[agent] game modes are {modes if modes is not None else 'UNREPORTED'}, "
                      f"asked for {args.game_mode or '[]'} -- this is not the "
                      f"ruleset CIVVIS is compared against", file=sys.stderr)
            print(f"[agent] seat {event.get('local_player')} {event.get('civ')} "
                  f"difficulty={event.get('difficulty')} size={event.get('size')} "
                  f"speed={event.get('speed')} max_turns={event.get('max_turns')} "
                  f"players={event.get('players')} modes={modes} "
                  f"setup={event.get('setup')}")
        elif kind == "found":
            turn = event.get("turn")
            if isinstance(turn, int):
                state["founds"].append(turn)
        elif kind == "turn":
            state["turn"] = event.get("turn", -1)
            state["score"] = event.get("score", -1)
            state["last_progress"] = time.monotonic()
            rival_ai_reading(state.setdefault("rival_ai", {}), event)
            # Sampled at the turn itself, not derived from the founding list:
            # a city can be LOST before turn 60 and the count is what the
            # empire actually held.
            if state["turn"] == OPENING_TEMPO_TURN and event.get("cities") is not None:
                state["cities_at_60"] = event.get("cities")
            if state["turn"] % args.report_every == 0:
                actions = event.get("actions") or {}
                summary = " ".join(f"{k}={v}" for k, v in sorted(actions.items()))
                print(f"[turn {state['turn']:>4}] score={event.get('score')} "
                      f"cities={event.get('cities')} units={event.get('units')} "
                      f"blocker={event.get('blocker')} "
                      f"ticks={event.get('ticks_taken')}/{event.get('ticks_seen')} "
                      f"| {summary}")
                if isinstance(event.get("rival_ai"), dict):
                    print(f"[turn {state['turn']:>4}] rival AI: " + " ".join(
                        f"{player}={(row or {}).get('strategy')}@{(row or {}).get('refreshed')}"
                        for player, row in sorted(event["rival_ai"].items())))
        elif kind == "blocked":
            print(f"[turn {event.get('turn')}] blocked on {event.get('blocker')} "
                  f"({event.get('attempts')} attempts)")
        elif kind in ("autoclose_desktop", "autoclose_stuck"):
            # Queued, never run here: this function is the event relay, and a
            # rescue can spend 12 s on a capture the host cannot take
            # (`DesktopRescueQueue`).
            screen = event.get("screen")
            turn = state["turn"]
            if not desktop_rescues.submit(
                    screen, lambda: desktop_rescue(kind, event, turn)):
                print(f"[{kind}] {screen}: a desktop rescue is already queued; "
                      "not queueing another")
        elif kind == "retired":
            request = state.get("operator_retire_request")
            if request is None:
                # A policy-triggered abandon also uses the native action.  It
                # remains `abandoned` rather than impersonating an operator
                # request, but the event is still useful in the run log.
                print(f"[retired] {json.dumps(event, sort_keys=True)}")
            else:
                state["operator_retire_event"] = dict(event)
                detail = ("the control mod acknowledged Civilization VI "
                          "ACTION_RETIRE")
                if event.get("why") == "restart" and event.get("parked"):
                    # New game by restart: the game is parked, not retired, and
                    # the next run starts a fresh one inside it.
                    state["restart_parked"] = dict(event)
                    detail = ("the control mod parked the game for the next run "
                              "to restart in place")
                try:
                    state["operator_retired"] = operator_retire.record_retired(
                        run_dir, request, detail)
                except OSError as error:
                    # The native action is still an honest ending even if the
                    # audit sidecar cannot be flushed; the run summary carries
                    # the mod event and the logger reports the recovery need.
                    print(f"[retire] could not record native acknowledgement: {error}",
                          file=sys.stderr, flush=True)
                print(f"[retire] {detail}; recording operator_retired", flush=True)
        elif kind == "retire_failed" and state.get("operator_retire_request"):
            print(f"[retire] game could not issue ACTION_RETIRE: "
                  f"{event.get('why') or 'unknown reason'}", file=sys.stderr, flush=True)
        elif kind in ("victory", "defeat", "error"):
            print(f"[{kind}] {json.dumps(event, sort_keys=True)}")
            if is_terminal_result(event):
                state["outcome"] = event

    def abandon_with_retire(verdict: dict) -> bool:
        """Retire the game the verdict has called, and say whether the mod did.

        Shared by every rule that may end a live game (today the operator's
        turn-150 production rank and leader Production share; the legacy
        score branch below is gated off in every lane).
        """
        state["abandoned"] = verdict
        # ⚠⚠ RETIRE RATHER THAN JUST STOP, so the loss is a RESULT.
        #
        # Stopping alone leaves the game unfinished: Civilization VI files
        # no defeat, `tools/civ6_ladder.py` records nothing, and an attempt
        # we abandoned on the operator's own rule is indistinguishable from
        # one that crashed. The mod answers this row with the shipped
        # `UI.RequestAction(ActionTypes.ACTION_RETIRE)`.
        #
        # Best effort by design: a database we cannot write is not a reason
        # to keep playing a game the rule has already called, so the return
        # below is unconditional and the game stops either way.
        asked = request_retire(orders_db_path(run_dir, args.orders_db),
                               args.tag, verdict["turn"], verdict["rule"])
        state["retire_requested"] = bool(asked)
        print(f"[abandon] retire {'requested' if asked else 'could not be written'}"
              " — the game is filed as a loss rather than left unfinished",
              flush=True)
        if asked:
            # ⚠⚠ THE ROW IS NOT THE RETIRE. Writing it and returning ends
            # the watch loop, which tears the game down — so the mod never
            # reaches its next tick, never sees the row, and the game dies
            # exactly as unfinished as before. Measured in run
            # civvis-20260829T194002Z: the row was on disk
            # (`154|99000|retire|below_leader_score|990`) and no `retired`
            # event ever followed it.
            #
            # The mod polls on `GameCoreEventPublishComplete`, which fires
            # many times per frame while the game is live, so this is a
            # short wait in practice; the bound is only here so a game that
            # has ALREADY parked cannot hold the loop open. A parked core
            # cannot answer a retire at all — nothing is listening — and
            # the outside watchdog is the only remedy for that case.
            #
            # ⚠⚠ AND READ THE ANSWER, or a success is indistinguishable
            # from a failure.
            #
            # The teardown below stops the watcher, so anything the mod
            # emits during the wait never reaches `events.jsonl`. That made
            # a WORKING retire look broken for four abandons: run
            # civvis-20260830T083406Z has no `retired` event in its
            # events.jsonl, while the raw Automation.log for the same run
            # holds `"kind":"retired","why":"requested"`, our own
            # `"kind":"defeat","ours":true`, and the `EndGameMenu` opening.
            #
            # So ask the log directly — polled, so the wait ends when the
            # answer lands (`_await_retire_answer`) — and put the answer in
            # the run record where the next person will look.
            state["retire_confirmed"] = _await_retire_answer(args.tag)
            print("[abandon] retire "
                  + ("acknowledged by the mod"
                     if state["retire_confirmed"]
                     else "NOT acknowledged; the game was still stopped"),
                  flush=True)
        return True

    def finished(event: dict) -> bool:
        """A game victory or OUR defeat ends the run.

        ⚠ This used to stop on any `defeat` event, and a Civilization VI game
        emits one every time ANY player is eliminated — including a rival or a
        city-state. Run settler-20260730T013057Z was stopped at turn 234 of 250
        with a score of 185 because player 7 died: sixteen turns short of the
        turn limit, which is where a score victory is awarded. The mod already
        gets this right — it sets `finished` only when the defeated player is the
        local one — and the harness was throwing that distinction away.

        `victory` names the game's final winner; `defeat` also fires whenever
        another player is eliminated, so only `ours` makes it terminal.
        """
        kind = event.get("kind")
        if self_play is not None:
            # No seat is ours, so none of the rules below has a board to read:
            # the run ends when the game does, or on a game that is not the
            # one asked for.
            return (firaxis_self_play_over(event)
                    or bool((self_play.get("autoplay") or {}).get("lineup_error"))
                    or (kind == "seat" and not state["configured"]))
        if is_terminal_result(event):
            return True
        if kind == "retired" and state.get("operator_retire_event"):
            # This is the exact control-mod acknowledgement for the durable
            # host request, not an inferred game exit or a generic stop.
            return True
        # Score gaps are retained in the turn record for post-game learning,
        # but never end a live verification game.  The guarded legacy branch
        # remains so the exact former predicate can be audited against old
        # runs; `leader_score_stop_allowed` is false for every live lane.
        # ★ OPERATOR 2026-10-08: "if not top 2 by prod by turn 150 can
        # restart game" -- read once, at the first readable turn record at or
        # after turn 150. See `production_rank_reading`.
        if production_rank_limit > 0 and "production_rank" not in state:
            reading = production_rank_reading(event, production_rank_limit)
            if reading is not None and reading.get("unreadable"):
                if not state.get("production_rank_unreadable"):
                    state["production_rank_unreadable"] = reading["turn"]
                    print(f"[policy] turn {reading['turn']}: the turn record has no "
                          "production standing; reading the next one", flush=True)
            elif reading is not None:
                state["production_rank"] = reading
                print(f"[policy] turn {reading['turn']}: our Production "
                      f"{reading['ours']} ranks {reading['rank']} of "
                      f"{reading['majors']} majors (others {reading['others']}); "
                      f"the restart line is top {production_rank_limit}", flush=True)
                if reading["fires"]:
                    print(f"[abandon] turn {reading['turn']}: not top "
                          f"{production_rank_limit} by Production (rank "
                          f"{reading['rank']} of {reading['majors']}) — retiring so "
                          "the next game starts (operator 2026-10-08)", flush=True)
                    return abandon_with_retire(reading)
        # ★ OPERATOR 2026-10-26: "lets auto restart if our prod is < 1/3 of
        # the leader" -- every turn from turn 50 (or the policy's
        # _FROM_TURN), retired after three turns running below the line, both
        # counted at Online and scaled to the game's speed. See
        # `production_share_reading` and `online_turns`.
        if production_share > 0:
            reading = production_share_reading(event, production_share,
                                               production_share_from)
            if reading is not None and reading.get("unreadable"):
                if not state.get("production_share_unreadable"):
                    state["production_share_unreadable"] = reading["turn"]
                    print(f"[policy] turn {reading['turn']}: the turn record has no "
                          "production standing; reading the next one", flush=True)
            elif reading is not None:
                run = production_share_run(state, reading)
                lead = state.get("race_lead")
                if run >= production_share_turns and lead:
                    # See `victory_race_lead`: the count runs on, so the
                    # game retires on the first turn below once it lapses.
                    spared = state.setdefault("race_lead_spared", {
                        "first_turn": reading["turn"], "turns": 0})
                    if spared.get("last_turn") != reading["turn"]:
                        spared.update(last_turn=reading["turn"],
                                      turns=spared["turns"] + 1, **lead,
                                      share=reading["share"])
                        print(f"[policy] turn {reading['turn']}: our Production is "
                              f"{reading['share']:.0%} of the leader's, under "
                              f"{reading['line']:.0%} for {run} turns, but we lead the "
                              f"{lead['race']} race ({lead['ours']:g} against the best "
                              f"rival's {lead['best_rival']:g}) — not retiring",
                              flush=True)
                elif run >= production_share_turns:
                    reading["turns_below"] = run
                    print(f"[abandon] turn {reading['turn']}: our Production "
                          f"{reading['ours']} is {reading['share']:.0%} of the leader's "
                          f"{reading['leader_production']} (player {reading['leader']}), "
                          f"under {reading['line']:.0%} for {run} turns running — "
                          "retiring so the next game starts (operator 2026-10-26)",
                          flush=True)
                    return abandon_with_retire(reading)
        # ★ OPERATOR 2026-11-04: "if we lose our capital or one of our first
        # 3 cities we should just restart the game". See `early_city_reading`.
        if early_city_count > 0:
            reading = early_city_reading(state, event, early_city_count)
            if reading is not None and reading.get("fires"):
                names = ", ".join(str(entry.get("name") or entry["id"])
                                  for entry in reading["lost"])
                print(f"[abandon] turn {reading['turn']}: lost {names} (one of our "
                      f"first {early_city_count} cities, held lost since turn "
                      f"{reading['lost_turn']}) — retiring so the next game starts "
                      "(operator 2026-11-04)", flush=True)
                return abandon_with_retire(reading)
        # Lane rule 2026-11-15: half the cities gone and staying gone. See
        # `city_collapse_reading`.
        if city_collapse > 0:
            reading = city_collapse_reading(state, event, city_collapse)
            if reading is not None and reading.get("fires"):
                print(f"[abandon] turn {reading['turn']}: {reading['held']} cities "
                      f"held of a peak of {reading['peak']} ({reading['lost']} lost, "
                      f"at or below half since turn {reading['since']}) — retiring "
                      "so the next game starts (lane rule 2026-11-15)", flush=True)
                return abandon_with_retire(reading)
        # ★ OPERATOR 2026-11-09: a religious win cannot happen without our
        # religion. See `religion_lost_reading`.
        if religion_lost_rule:
            reading = religion_lost_reading(state, event, religion_lost_wait)
            if reading is not None and reading.get("waiting"):
                print(f"[hold] turn {reading['turn']}: no city has followed "
                      f"{reading['religion']} since turn {reading['lost_turn']}, but "
                      f"{reading['spread_charges']} spread charge(s) of it are still "
                      f"on the board — the retire waits until turn "
                      f"{reading['wait_until']} (2026-11-18)", flush=True)
            if reading is not None and reading.get("fires"):
                print(f"[abandon] turn {reading['turn']}: no city has followed "
                      f"{reading['religion']} since turn {reading['lost_turn']} — "
                      "retiring so the next game starts (operator 2026-11-09)",
                      flush=True)
                return abandon_with_retire(reading)
            # Arabia's Last Prophet arrives after the class closes.
            if not str(args.leader or "").startswith("LEADER_SALADIN"):
                reading = religion_never_founded_reading(state, event)
                if reading is not None and reading.get("fires"):
                    print(f"[abandon] turn {reading['turn']}: no religion founded and "
                          f"no Great Prophet left since turn {reading['lost_turn']} — "
                          "retiring so the next game starts (operator 2026-11-09)",
                          flush=True)
                    return abandon_with_retire(reading)
        # ★ OPERATOR 2026-11-09: see `city_deficit_reading`.
        if city_deficit > 0:
            reading = city_deficit_reading(event, city_deficit)
            if reading is not None:
                print(f"[abandon] turn {reading['turn']}: {reading['ours']} cities against "
                      f"{reading['leader_cities']} for {reading['leader']}, "
                      f"{reading['deficit']} behind — retiring so the next game starts "
                      "(operator 2026-11-09)", flush=True)
                return abandon_with_retire(reading)
        # ★ OPERATOR 2026-11-10: a Domination game with no rival original
        # capital by the policy's turn. See `domination_no_capital_reading`.
        if no_capital_from > 0:
            reading = domination_no_capital_reading(
                state, event, no_capital_from,
                getattr(args, "restart_domination_no_capital_level_techs", 0.0) or 0.0)
            if reading is not None and reading.get("fires"):
                print(f"[abandon] turn {reading['turn']}: no rival original capital held "
                      f"since turn {reading['since']} ({reading['turns']} turns running "
                      f"from turn {reading['from_turn']}) — retiring so the next game "
                      "starts (operator 2026-11-10)", flush=True)
                return abandon_with_retire(reading)
        # Lane rule 2026-11-17: a Science-lane game far behind the best met
        # rival's techs. See `science_out_of_reach_reading`.
        if science_behind > 0:
            reading = science_out_of_reach_reading(
                state, event, science_behind, science_behind_from,
                getattr(args, "restart_science_behind_spare_dvp", 0) or 0)
            if reading is not None and reading.get("fires"):
                print(f"[abandon] turn {reading['turn']}: {reading['techs']} techs "
                      f"against the best met rival's {reading['rival_techs']} "
                      f"({reading['share']:.0%}, under {reading['line'] * 100:g}% since "
                      f"turn {reading['since']}) — retiring so the next game starts "
                      "(lane rule 2026-11-17)", flush=True)
                return abandon_with_retire(reading)
        verdict = below_leader_score_reading(
            state, event, args.restart_below_leader_ratio
        ) if leader_score_stop_allowed(
            civvis_decides=args.civvis_decides,
            victory_target=args.civvis_victory,
        ) else None
        if verdict is not None:
            print(f"[abandon] turn {verdict['turn']}: score {verdict['score']} "
                  f"is {verdict['score_ratio']:.1%} of the leader's "
                  f"{verdict['rival_best']}, under the "
                  f"{verdict['score_ratio_ceiling']:.0%} line "
                  "— stopping the game rather than playing it out", flush=True)
            return abandon_with_retire(verdict)
        # A game with an optional mode on is not the game CIVVIS is compared
        # against, and 250 turns of it is 250 turns of nothing. Stop at the
        # seat event rather than at the end.
        #
        # ⚠ This is the only thing standing between a wrong game and a full
        # run, because the setter cannot be relied on: the setup context that
        # would apply it does not host on this installation -- `configured` is
        # absent on all twenty recent runs -- so the modes are whatever the
        # Create Game screen carries, and nothing drives its Advanced Setup
        # tab. Detection is the guarantee here; setting is best effort.
        if kind == "seat" and not state["configured"]:
            return True
        return False

    # ★ STARTED BEFORE THE SETUP, not with the follow loop. The control mod
    # plays the opening on its own while this process is still probing for
    # leader intros ("live board arrived before a leader intro was visible";
    # civvis-20261102T145704Z was configured at +73.8 s, with turn 3 already
    # played), so a beat started with `watch.follow` arrived with the game two
    # turns past the page, gave up on it, and the CIVVIS page went from turn 1
    # to turn 4. Operator 11-02: "2, 3, 4 should all be present. no turns
    # skipped." The setup feeds `record` too, so `state` is live from here;
    # a channel the brain has not created yet is retried on the beat.
    stop_mirror_sync = mirror_sync.start_relay(args.tag, orders_db,
                                               lambda: state.get("turn"))

    if args.load_save:
        bootstrapped = bootstrap_saved_game(tail, record, run_dir, args,
                                            verify_s=args.load_wait)
    elif handoff is not None:
        bootstrapped = restart_in_place(tail, record, run_dir, args, handoff)
        # A relaunch shows the same Create Game field: a leader the restarted
        # game could not verify is not asked of a fresh one (`LEADER_UNVERIFIED_ROUNDS`).
        if not bootstrapped and leader_unverified_fault(args) is None:
            # Whatever the restart left behind is stopped; the reinstall drops
            # the mod index the launch's scan needs (see `modinstall.install`).
            print("[restart] falling back to stopping Civilization VI and "
                  "launching it afresh", flush=True)
            if not launcher.stop():
                stop_mirror_sync()
                stop_brain()
                print("could not stop the game the restart left", file=sys.stderr)
                return 3
            modinstall.install(config)
            if not launch_to_menu():
                stop_mirror_sync()
                stop_brain()
                print("the game did not reach the main menu", file=sys.stderr)
                return 3
            bootstrapped = bootstrap_game(tail, record, run_dir, args)
    else:
        bootstrapped = bootstrap_game(tail, record, run_dir, args)
    if not bootstrapped:
        stop_mirror_sync()
        stop_brain()
        print("could not load the saved game" if args.load_save else
              "could not start a game from the main menu", file=sys.stderr)
        # ★ A CHILD THAT HOSTED NO GAME MUST NOT OUTLIVE ITS RUN. When System
        # Events cannot see the game, the menu quit cannot reach it and the
        # game ignored SIGTERM, so the old path left it up holding the seat for
        # hours (`host_health`). It has no game and no save of ours, so the
        # launch-time failure policy applies: graceful first, then kill.
        if owned_launch["process"] is not None:
            launcher.stop_owned_failed_startup(owned_launch["process"])
        leader_fault = leader_unverified_fault(args)
        if leader_fault is not None:
            # Written here so the exit hook's `killed` does not take the
            # column: this launch was ended on purpose, for a stated cause.
            path = run_dir / "summary.json"
            summary = with_diagnostic(
                leader_unverified_summary(args.tag, config, state, leader_fault), path)
            try:
                path.write_text(json.dumps(summary, indent=2, sort_keys=True))
            except OSError as error:
                print(f"could not write the {LEADER_UNVERIFIED_REASON} summary: {error}",
                      file=sys.stderr)
            print(f"{LEADER_UNVERIFIED_REASON}: {leader_fault.get('label')} "
                  f"({leader_fault.get('leader')}) was not verified on the Create Game "
                  f"screen in {leader_fault.get('rounds')} rounds; no game was started "
                  f"(exit {EXIT_LEADER_UNVERIFIED})", file=sys.stderr)
            return EXIT_LEADER_UNVERIFIED
        return 5
    setup_mark("configured", stop=True)
    run_clock_mark("configured")
    if host_health.clear():
        print("[host] a game configured; cleared the recorded host fault", flush=True)
    # ★★★★★ THE SEAT EVENT USUALLY ARRIVES DURING BOOTSTRAP, so `finished` never
    # sees it and the refusal above never fired: live run
    # civvis-20261003T035351Z logged "game modes are ['GAMEMODE_HEROES'], asked
    # for []" and then "in a configured game" and played 75 turns of Heroes &
    # Legends. A seat that disagrees with the request is refused here too.
    refused_at_seat = state.get("seat") is not None and not state.get("configured")
    if refused_at_seat:
        print("the game does not match what was asked for; refusing to play it",
              flush=True)
    else:
        print("in a configured game; the agent holds the seat from here")
        # Setup is over: the operator's saved frame applies from here on.
        global GAME_CONFIGURED
        GAME_CONFIGURED = True
        if window_layout.frame_for("upper-left", desktop_size() or None):
            place_game(GAME_SIDE, GAME_FRACTION, GAME_VFRACTION)
    # A Firaxis self-play hand-over that failed while the game was still being
    # set up reached `record` and not `finished`, like the seat above: nobody
    # holds the seat, so there is no game to watch.
    if (self_play is not None and not refused_at_seat
            and (self_play.get("autoplay") or {}).get("started") is False):
        print("the autoplay manager did not take the seat; ending the run "
              f"({(self_play.get('autoplay') or {}).get('error')})", flush=True)
        refused_at_seat = True
    if self_play is not None and (self_play.get("autoplay") or {}).get("lineup_error"):
        refused_at_seat = True

    # Unattended upkeep is optional on a shared desktop. Keep processing
    # retirement and game events even when periodic GUI upkeep is disabled.
    last_focus = [0.0]
    session_was_locked = [False]
    retire_flow = {
        "request": None,
        "last_attempt": 0.0,
    }

    def console_locked() -> bool:
        locked = screen_locked()
        if locked and not session_was_locked[0]:
            print("[session] macOS locked; GUI upkeep paused while the live "
                  "event/decision loop continues", flush=True)
        elif not locked and session_was_locked[0]:
            print("[session] macOS unlocked; refocusing Firaxis and continuing",
                  flush=True)
            last_focus[0] = 0.0
        session_was_locked[0] = locked
        return locked

    def process_operator_retirement() -> None:
        """Turn one durable host request into the control mod's native action."""
        request = operator_retire.read_pending_request(run_dir, args.tag)
        if request is None:
            return
        state["operator_retire_request"] = request
        identity = (request.get("tag"), request.get("requested_utc"))
        if retire_flow["request"] != identity:
            retire_flow.update({
                "request": identity,
                "last_attempt": 0.0,
            })
        now = time.monotonic()
        if now - float(retire_flow["last_attempt"]) < OPERATOR_RETIRE_RETRY_S:
            return
        retire_flow["last_attempt"] = now
        turn = state.get("turn")
        if not isinstance(turn, int) or turn < 0:
            sent = False
            detail = "no in-run turn is available for the native retire request"
        else:
            sent = request_retire(
                orders_db_path(run_dir, args.orders_db), args.tag, turn,
                str(request.get("reason") or "operator"),
                # Parked only while a restart mode is on; else the old retire.
                restart=(bool(request.get("restart"))
                         and restart_handoff.restart_mode() != restart_handoff.MODE_OFF),
            )
            detail = ("wrote native retire order; awaiting control-mod acknowledgement"
                      if sent else "could not write the native retire order")
        try:
            operator_retire.record_attempt(run_dir, request, detail)
        except OSError as error:
            # The retirement request remains present, so a transient full disk
            # or filesystem failure can be retried without falsely claiming an
            # outcome. Never let reporting itself take a healthy game down.
            print(f"[retire] could not record retirement state: {error}",
                  file=sys.stderr, flush=True)
        print(f"[retire] {'requested' if sent else 'waiting'}: {detail}", flush=True)

    # The host's load, about every `HOST_LOAD_EVERY_S` while the game is
    # talking, in the game's own stream: a game that crashes or hangs can
    # then be set against the games that did not (see `native_crash_row`).
    load_noted = [0.0]
    watch_began_wall = time.time()

    def note_host_load() -> None:
        now = time.monotonic()
        row = host_load_row(events_path, now - load_noted[0])
        if row is not None:
            load_noted[0] = now
            RUN_CLOCK["loads"].append(row["load"][0])
            nice = game_nice()
            if nice is not None:
                row["game_nice"] = nice
            record(row)

    def keep_foreground() -> None:
        process_operator_retirement()
        note_host_load()
        last_focus[0] = maintain_game_focus(
            args.focus_every, last_focus[0], place=True,
        )

    # ★ THE OPERATOR'S PAUSE — the CIVVIS page's Pause button, or
    # `python3 -m civ6_control.live_pause pause`. The request is one host file;
    # the mod hears it as a `pause` row in this run's orders channel and stops
    # playing on the next tick of our turn (or at the next opening, if this
    # turn's end is already sent), so Civilization VI itself waits on us. Once the mod SAYS it holds (`operator_paused`, relayed by
    # `record`), `watch.follow` refunds every clock exactly as it does for a
    # locked screen: a held game is not a wedged one.
    #
    # ⚠ Held, not merely requested. `each_poll` — the focus keeper — does not
    # run while paused, and the press that asked for the pause just put Chrome
    # in front. Standing the keeper down at the request would leave the rest of
    # the current turn crawling in a throttled background app; standing it
    # down while the request is still up after a resume would do the same to
    # the mod that has to notice the resume. So the keeper is off exactly while
    # the game is held AND still meant to be.
    #
    # `each_poll` also carries the retire request, so it is honoured from here
    # while held: the mod polls for a retire before it checks the hold, and a
    # paused game can still be retired.
    pause_flow = {"synced": None, "attempt_at": 0.0}
    # ★ THE WATCH PACE rides the same poll: the page's pace on the live mirror
    # (`live_pause.requested_pace_ms`) becomes a `pace` row the mod holds each
    # turn's opening to. Absent or Lightning is no row and no wait.
    pace_flow = {"synced": None, "attempt_at": 0.0}

    def sync_operator_pace(now: float) -> None:
        pace = live_pause.requested_pace_ms()
        if pace == pace_flow["synced"] or now - pace_flow["attempt_at"] < 1.0:
            return
        pace_flow["attempt_at"] = now
        if set_operator_pace(orders_db_path(run_dir, args.orders_db), args.tag, pace):
            if pace or pace_flow["synced"] is not None:
                print(f"[pace] watch pace {pace} ms per turn" if pace
                      else "[pace] watch pace lifted; the game plays at full speed",
                      flush=True)
            pace_flow["synced"] = pace

    def operator_pause_requested() -> bool:
        wanted = live_pause.requested()
        now = time.monotonic()
        sync_operator_pace(now)
        if wanted != pause_flow["synced"] and now - pause_flow["attempt_at"] >= 1.0:
            pause_flow["attempt_at"] = now
            turn = state.get("turn")
            if set_operator_pause(orders_db_path(run_dir, args.orders_db), args.tag,
                                  turn if isinstance(turn, int) and turn >= 0 else None,
                                  wanted):
                if wanted or pause_flow["synced"] is not None:
                    print("[pause] operator " + (
                        "asked for a pause; the seat holds on its next tick of "
                        "our turn" if wanted else "lifted the pause"), flush=True)
                pause_flow["synced"] = wanted
        return wanted

    def held_or_locked() -> bool:
        held = operator_pause_requested() and bool(state.get("operator_held"))
        if held:
            process_operator_retirement()
        return console_locked() or held

    # ⚠ THE POLL INTERVAL IS THE OUTBOUND LEG OF THE DECISION LOOP. With CIVVIS
    # deciding, the mod holds its turn open until orders arrive, and orders cannot
    # be computed until the board reaches `events.jsonl` through this tail. At the
    # 2 s default the round trip lost the race against the mod's tick budget on 6
    # of 10 turns of run `smoke-20260730T105241Z` — the brain had written every one
    # of them in 0.00 s. Polling is cheap; a stalled decision loop is not.
    poll_s = 0.25 if args.civvis_decides else 2.0
    # The board itself is relayed every 50 ms in between (`watch.follow`'s
    # `read_s`): the upkeep above runs `ps` and `ioreg` and the focus keeper,
    # which stretched each 0.25 s pass to 0.32 s of board-to-brain latency.
    # `poll-20ms` (arm): 20 ms here and for the agent's orders peek. G104
    # (2026-10-05, 699 frames) waited a median 0.095 s between the brain's
    # orders being ready and the agent applying them -- pure polling, these two
    # 50 ms waits -- 1.75 min of a 15.9 min game.
    read_s = (0.02 if getattr(args, "poll_20ms", False) else 0.05) if args.civvis_decides else None
    if self_play is not None:
        # No decider waits on this relay, but the run's receipt stamps are
        # read the way a lane game's are, so it relays at the lane's pace.
        poll_s, read_s = 0.25, 0.05
    # ⚠ A STALLED RUN IS DEAD, AND WAITING TEN MINUTES FOR IT COSTS A WHOLE ATTEMPT.
    # Run civvis-20260730T140023Z wedged at turn 87 and burned the full 600 s before the
    # ladder could start the next game. The mod emits at least one event per turn and a
    # turn takes a few seconds, so silence for a couple of minutes already means wedged.
    # Shorter is only wrong if the machine is so loaded that turns take minutes — see
    # the contention note — so it is a flag, not a constant.
    # ⚠ THE WALL CLOCK ONLY EVER KILLS A HEALTHY RUN. `stall_s` and `frozen_s`
    # between them catch every way a run dies -- silence, and a turn that stops
    # moving while events keep arriving -- so anything still alive at `--timeout`
    # is alive and merely SLOW. Three such runs died in the day to 2026-08-11 at
    # turns 209, 197 and 189 of 250, on a host at load 53, and each wrote its
    # partial score into the ladder as if it were a result. `finish_turn` lets
    # the budget ask "can this still get there?" instead of "is the clock up?".
    ceiling_s = (args.timeout_ceiling if args.timeout_ceiling is not None
                 else args.timeout * 1.5)
    if refused_at_seat:
        stop_mirror_sync()
    reason = "stopped" if refused_at_seat else watch.follow(
        tail, args.timeout, record, stop_when=finished,
        each_poll=keep_foreground, poll_s=poll_s,
        read_s=read_s,
        stall_s=args.stall_seconds,
        frozen_s=args.frozen_seconds,
        pause_when=held_or_locked,
        finish_turn=args.max_turns, ceiling_s=ceiling_s,
        ai_stall_s=args.ai_stall_seconds or None,
        ai_stall_window=hung_rivals.window)
    # ★★★ PHOTOGRAPH A STALL BEFORE KILLING IT. Stalls are now the dominant way runs
    # end — t87, t95, t106, t184 — and the event stream goes silent by definition, so
    # it cannot say what is on screen. One screen (`DiplomacyDealView`) was already
    # found and fixed this way; the rest are invisible without a picture. Every large
    # bug in this project was found in the event stream or in a screenshot.
    # ★★★★★ A STALL IS RECOVERABLE, AND GIVING UP ON THE FIRST ONE THROWS RUNS AWAY.
    #
    # `autoclose_stuck` fires ONCE per screen: the shim calls ClearUpdate and never
    # retries. So the harness's dialogue-click rescue runs once too — and it WORKS,
    # measured on run civvis-20260730T185710Z, where turns 112 and 113 followed
    # immediately after "dialogue clicks sent". When the same leader screen returns
    # later, nothing dismisses it, nobody reports it, and the run dies at turn 120 with
    # three healthy cities.
    #
    # So on a stall: photograph it, try the rescue that already works, and keep
    # watching. Bounded, because a rescue that never rescues must not loop forever.
    # ⚠⚠ THE BUDGET IS CONSECUTIVE FAILURES, NOT RESCUES EVER. This counter used to
    # run for the life of the game, so a rescue that WORKED at turn 60 still spent
    # one of three, and an unrelated leader screen ninety turns later found the budget
    # already gone. Both long runs of 2026-07-31 died that way with the game perfectly
    # healthy: `civvis-20260731T040858Z` at t199 and `civvis-20260731T055749Z` at t179,
    # each after three rescues spread across the whole game. stalled-3.png of the
    # second is Hammurabi asking about barbarians with a single Goodbye button — a
    # screen the column sweep covers and would have cleared, on the fourth try it was
    # not allowed to make.
    #
    # `--stall-rescues` reads "times to try dismissing a blocking screen before giving
    # up", and that is what it now means: give up on a screen the sweep cannot clear,
    # not on a game that has been rescued before.
    consecutive = 0
    rescues = 0
    while reason.startswith("stalled") and consecutive < args.stall_rescues:
        consecutive += 1
        rescues += 1
        shot = run_dir / f"stalled-{rescues}.png"
        screenshot(shot)
        print(f"stalled — photographed to {shot}; rescue attempt {consecutive} "
              f"of {args.stall_rescues} on this screen ({rescues} this run)",
              flush=True)
        if stall_screen_is_main_menu(shot, game_window()):
            print("stalled at Civilization VI's main menu: the game session is "
                  "gone and no dialogue rescue can recover it; ending the "
                  "attempt so the climb restarts or reloads it", flush=True)
            reason = "stalled: main menu"
            break
        # A rival's turn hung in the game core has no screen to dismiss, and
        # the sweep's clicks would land on a live map. See `ai_stall_s` in
        # `watch.follow`.
        if reason.startswith(watch.AI_PHASE_STALL_REASON):
            print("a rival's turn is hung in the game core: there is no "
                  "screen to dismiss, so the attempt ends here and the climb "
                  "reloads an autosave", flush=True)
            # The climb reads an exit this soon after the last turn as a
            # finished game unless the run says otherwise in writing.
            try:
                watch.write_stall_handoff(run_dir, args.tag, state.get("turn"), reason)
            except OSError as error:
                print(f"could not write the reload handoff ({error}); the climb "
                      "has only its stale-turn clock", file=sys.stderr, flush=True)
            break
        # A queued desktop rescue may be driving the same screen right now.
        desktop_rescues.drain(30.0)
        dismiss_leader_dialogue()
        reason = watch.follow(tail, args.timeout, record, stop_when=finished,
                              each_poll=keep_foreground, poll_s=poll_s,
                              read_s=read_s,
                              stall_s=args.stall_seconds,
                              frozen_s=args.frozen_seconds,
                              pause_when=held_or_locked,
                              finish_turn=args.max_turns, ceiling_s=ceiling_s,
                              ai_stall_s=args.ai_stall_seconds or None,
                              ai_stall_window=hung_rivals.window)
        if not reason.startswith("stalled"):
            print(f"recovered from stall after {consecutive} attempt(s)", flush=True)
            consecutive = 0
    stop_mirror_sync()
    if reason == "game exited":
        crash = native_crash_row(events_path, watch_began_wall)
        if crash is None:
            print(f"[crash] the game exited and macOS filed no crash report for it "
                  f"within {CRASH_REPORT_WAIT_S:.0f}s", flush=True)
        else:
            record(crash)
            ui = crash.get("last_ui_row") or {}
            print(f"[crash] {crash.get('signature') or 'unreadable report'} "
                  f"({crash.get('report')}) at turn {crash.get('turn')} in "
                  f"{crash.get('phase')} phase; last row {crash.get('last_row_age_ms')} ms "
                  f"before, last UI row {ui.get('kind')} {ui.get('screen') or ''} "
                  f"{ui.get('age_ms')} ms before; load {crash.get('load')}", flush=True)
    # Whatever ended the run, it no longer holds a game.
    live_pause.release_state(args.tag)

    # A terminal run must not leave a live game advancing beside a frozen event
    # stream. That produced a turn-259 Firaxis window next to a turn-191 CIVVIS
    # board, while the old agreement checker compared only the two stale files
    # and reported success. Stop the process before publishing the summary so a
    # completed run has one unambiguous last frame.
    # The harness owns shutdown after victory. Keep draining the UI log after
    # the ordinary watch loop ends so EndGameMenu's natural movie-finished
    # callback can arrive. The popup closer leaves this screen alone, and the
    # native result remains visible briefly after the complete cinematic.
    # `[end-time] <step> +<s>`: the boundary from the loop ending to the ladder
    # row, step by step (the hold, the rescue queue, the quit, the decider, the
    # summary). Play log only.
    end_t0 = time.monotonic()
    run_clock_mark("ended")

    def end_mark(step: str) -> None:
        print(f"[end-time] {step} +{time.monotonic() - end_t0:.2f}s", flush=True)

    won = bool(state["outcome"] and state["outcome"].get("won") is True)
    finish_win_movie = won and should_finish_t9_win_movie(args.tag, state["seat"], state["configured"])
    if state["outcome"] and (args.end_game_seconds > 0 or finish_win_movie):
        hold = end_game_hold_seconds(
            state["outcome"], args.end_game_seconds, finish_win_movie=finish_win_movie)
        if finish_win_movie:
            print(f"holding the final screen through native playback (fallback {hold:.0f}s)", flush=True)
            hold_native_victory(tail, state["outcome"], args.end_game_seconds, record)
        else:
            print(f"holding the final screen briefly ({hold:.0f}s)", flush=True)
            time.sleep(hold)
    elif state.get("operator_retire_event") and not state.get("restart_parked"):
        # ``UI.RequestAction`` crosses from the control mod into the game core
        # asynchronously.  Leave it a small frame window to commit the native
        # retirement before ordinary harness cleanup closes Civilization VI.
        print(f"holding the native retire action for {OPERATOR_RETIRE_SETTLE_S:.1f}s",
              flush=True)
        time.sleep(OPERATOR_RETIRE_SETTLE_S)
    if won and not finish_win_movie:
        # This is not a completed cinematic, so do not leave a publisher
        # completion receipt for a movie that we deliberately did not wait for.
        record(dict(kind="victory_presentation_skipped", reason="deity_only_recording",
                    turn=state["outcome"].get("turn"), difficulty=state["seat"]["difficulty"]))
    end_mark("held")
    # After the hold: `hold_native_victory` records the movie's callbacks and the
    # `victory_presentation_complete` receipt the publisher requires. Closed
    # before it, the first win to reach that code (civvis-20261110T065910Z)
    # raised `I/O operation on closed file` and lost both.
    events.close()
    # No rescue may click into a game that is being quit (`DesktopRescueQueue`).
    desktop_rescues.close(30.0)
    game_stopped = False
    if state.get("restart_parked") and env.game_pids():
        # ★ NEW GAME BY RESTART: leave the parked game up for the next run
        # (`civ6_control.restart_handoff`). From here this run's harness, its
        # mod uninstall and the climb's teardown all leave the game alone.
        try:
            restart_handoff.write(args.tag, orders_db, config, env.game_pids())
            game_stopped = True
            print("[restart] left Civilization VI up with the game parked for the "
                  "next run to restart in place", flush=True)
            # ★ The supervisor counts a game as played only by a `[turn N]`
            # line in this log (`^\[turn [0-9]+\]`; the padded turn reports do
            # not match it), and a game it thinks started nothing gets Civ VI
            # stopped before the next launch. Live 2026-10-15 042843Z: parked
            # at t19 with no blocker line, called "PLAYED NO TURNS", and the
            # parked game was quit 13 s before the next run came to take it.
            print(f"[turn {max(1, int(state.get('turn') or 1))}] parked for the "
                  "next run's restart in place", flush=True)
        except OSError as error:
            print(f"[restart] could not hand the parked game on ({error}); "
                  "stopping it", file=sys.stderr, flush=True)
    if not game_stopped:
        game_stopped = launcher.stop()
    end_mark("game_stopped")
    stop_brain()
    end_mark("brain_stopped")
    if not game_stopped:
        print("could not stop Civilization VI after the run", file=sys.stderr)

    outcome = state["outcome"] or {}
    summary = {
        "tag": args.tag,
        "finished_utc": utc_stamp(),
        # ★ THE BENCHMARK: how long this run took end to end, by the harness's
        # own clock, and its three parts (setup, play, the ending). The
        # CIVVIS Performance page charts it game by game; see `RUN_CLOCK`.
        "started_utc": RUN_CLOCK["started_utc"],
        "timing": run_timing(),
        "difficulty": config["Difficulty"],
        "map_size": config["MapSize"],
        "speed": config["GameSpeed"],
        # A normal real-Civ6 run has no seed value: the control setup has no
        # working world-generation channel. Keep a probe request distinct from
        # a game-world seed so downstream reports cannot mistake it for one.
        "seed_probe": args.seed_probe,
        "seed_request": config["MapSeed"],
        "max_turns": config["MaxTurns"],
        # A run stopped because the game had the wrong modes never played; it
        # is a refusal, not a result. Recording it as `stopped` would file it
        # beside games that were played and lost.
        # A run on the wrong ruleset is a refusal, not a result, exactly as a
        # run with the wrong modes is: it never played the game being measured.
        # An UNREADABLE ruleset is neither -- see `summary_reason`.
        "reason": summary_reason(state, reason),
        "victories_off": config["VictoriesOff"],
        # The rivals' AI mods (`--rival-mods`); [] is Firaxis' own AI.
        "rival_mods": config.get("RivalMods") or [],
        # Historical rows can carry a former score-cutoff verdict. New
        # verification runs never set this: a score gap is telemetry, not an
        # automatic retirement reason.
        "abandoned": state.get("abandoned"),
        # Turns the Production-share rule would have retired a seat that led
        # a victory race; see `victory_race_lead`.
        "race_lead_spared": state.get("race_lead_spared"),
        # Preserve these historical diagnostics for old rows. New automatic
        # score retirements are disabled; operator-requested native retirement
        # is recorded separately as `operator_retire` below.
        "retire_requested": state.get("retire_requested"),
        "retire_confirmed": state.get("retire_confirmed"),
        # Whether the game actually played was the one this run asked for.
        # A summary that reports the requested difficulty without this is a
        # claim about the command line, not about the game.
        "configured": state["configured"],
        # Which game this actually was. A run whose modes are not `[]` was not
        # playing the ruleset any CIVVIS comparison assumes, and the summary is
        # the artefact those comparisons are read from.
        "modes": state["modes"],
        "modes_requested": sorted(args.game_mode),
        # Which rules this game was actually played under, read back from inside
        # it rather than echoed from the command line.
        "ruleset": state["ruleset"],
        "ruleset_requested": args.ruleset,
        "last_turn": state["turn"],
        "last_score": state["score"],
        "seat": seat_with_opening_roster(state["seat"], args.tag),
        # The rival AI mods the game itself said were active (`rival_mods_drift`
        # read them off the seat); None when the seat did not report them.
        "rival_mods_active": state.get("rival_mods"),
        # Whether that mod was choosing strategies, read from inside the game
        # (`rival_ai_summary`); None in a game whose turns never reported one.
        "rival_ai": rival_ai_summary(state.get("rival_ai")),
        "outcome": outcome or None,
        "game_stopped": game_stopped,
        # This is a native in-game acknowledgement, not an inferred loss:
        # ``operator-retire.json`` is written after the control mod reports
        # that it issued Civilization VI's own ACTION_RETIRE request. Preserve
        # the event in the summary too if flushing that sidecar ever fails.
        "operator_retire": (state.get("operator_retired")
                            or state.get("operator_retire_event")),
        # ★★★★★ WHICH VICTORY THIS RUN WAS PLAYING FOR.
        #
        # The summary is the artefact the ladder is built from, and until now it
        # recorded every setting of the game — difficulty, size, speed, modes,
        # max turns — and not the one setting that says what the AGENT was
        # trying to do. `civ6_civvis_climb.py` stamps `victory_target` on its own
        # JSONL row, but that is a different file from this one and the published
        # ladder is built from this one, so `docs/civ6_ladder.json` has 307 rows
        # and no lane on any of them.
        #
        # That was survivable while the launchers offered one workable lane. It
        # is not survivable now: #1871 made all six of `VictoryTarget`'s variants
        # selectable, so rows from here on can differ in objective, and a record
        # that cannot separate them cannot answer the only question anyone asks
        # of it — which lane wins. Every comment in this tree about rows being
        # "NOT comparable" across a configuration change is describing exactly
        # this failure, and this is the column that ends it.
        #
        # ⚠ This is what was ASKED FOR, not what the agent did. `civvis` means
        # no target was pinned and the agent chose; it is not a seventh victory
        # condition. The victory a game actually ended on is `outcome.victory`.
        "victory_target": args.civvis_victory if args.civvis_decides else None,
        # ★★★ WHICH ARM THIS ROW IS. A control arm that does not say so in the
        # record is a control arm nobody can trust afterwards, and until the
        # flag above existed no live row could say it at all — so two pinned
        # batches would have been unattributable even once they were run.
        # Empty list means the full shipped bundle played.
        "withheld": sorted(args.civvis_without) if args.civvis_decides else None,
        # `--civvis-with` is deliberately narrower than a general opt-in: it
        # can restore only a live treatment the ledger otherwise withholds.
        # Keep the exact named arm with the summary even if no binary event was
        # retained, so a force-on run never resembles deployment afterwards.
        "forced": sorted(run_forced(args)) if args.civvis_decides else None,
        # ★★ AND THE WORDS ITS LANE ADDED. A seat whose assigned lane has a
        # file in `deploy/lane-force-on/` plays those genes on top of
        # `forced` (`apply_lane_force`); they are kept apart here so `forced`
        # still says what the host asked for, as it did before lanes had
        # files. The words that reached the decider are the two lists together.
        "lane_forced": (sorted(getattr(args, "civvis_lane_with", []) or [])
                        if args.civvis_decides else None),
        # ★★★ THE DEALT ARM OF A LIVE SCREEN. `withheld`/`forced` above say
        # what words reached the decider; they cannot say that an unarmed run
        # was the default arm of a screened gene rather than an ordinary
        # deployment row. `screen_arms` names every gene and the arm the tag
        # dealt it (`civ6_civvis_climb.screen_arm`), so the ledger can split a
        # screen's games without a rota to consult.
        **screen_record(args),
        # And the MOD side of the same question. The fallback ladder decides a
        # real share of production, so an arm is only fully described when both
        # halves are recorded. Add a switch here when it becomes A/B-able —
        # `config` itself is not embedded because most of it is the game setup,
        # which the summary already records field by field.
        "mod_arms": {
            "PeaceDeterrence": args.peace_deterrence,
            "PeacetimeWarFloors": args.peacetime_war_floors,
            "CounterResolutions": args.counter_resolutions,
            "EnvoyPlace": args.envoy_place,
            "EnvoyLevy": args.envoy_levy,
            "EnvoyConsider": args.envoy_consider,
            "ProbeCitizens": args.probe_citizens,
            "CampusSpecialist": args.campus_specialist,
            # The live-tactics program's mod-side switches (docs/LIVE_TACTICS.md
            # §9). Each is an A/B axis: a row that does not say which were on
            # cannot be compared with one that does.
            "OrderQueue": args.order_queue,
            "CapMovesToReach": args.cap_moves_to_reach,
            "SettlerEscortCapSync": args.settler_escort_cap_sync,
            "CancelQueuedPaths": args.cancel_queued_paths,
            "CombatFrames": args.combat_frames,
            "StrikePreview": args.strike_preview,
            "MoveFallback": args.move_fallback,
            "StalledOperationRelease": getattr(args, "stalled_operation_release", False),
            "DebugTimeScale": getattr(args, "debug_timescale", None),
            "DebugTimeScaleAB": getattr(args, "debug_timescale_ab", None),
            "OrdersPeekSeconds": 0.02 if getattr(args, "poll_20ms", False) else None,
            "ReplanFrames": args.replan_frames,
            "ActionTransitions": getattr(args, "action_transitions", False),
            "IsolatedActionProbes": getattr(args, "isolated_action_probes", False),
            "TileDelta": args.tile_delta,
            "LuxuryQuoteProposals": getattr(args, "luxury_quote_proposals", False),
            "UnansweredProposalWithdraw": getattr(args, "unanswered_proposal_withdraw", False),
            # The two deal switches the live policy turns on beside it
            # (`deploy/live-policy.txt`): without them here a ledger summary
            # cannot say which runs declined a refusal left on the deal screen
            # or asked on the next tick, so neither can be measured.
            "DealAskOnTick": getattr(args, "deal_ask_on_tick", False),
            "DealCounterRefuse": getattr(args, "deal_counter_refuse", False),
            "DvJoinWinner": getattr(args, "dv_join_winner", False),
            "WcJoinPlurality": getattr(args, "wc_join_plurality", False),
            "WcJoinCast": getattr(args, "wc_join_cast", False),
            "DvJoinCast": getattr(args, "dv_join_cast", False),
            "WcCarryTie": getattr(args, "wc_carry_tie", False),
            "WcCarryOffered": getattr(args, "wc_carry_offered", False),
            "WcJoinCompetitions": getattr(args, "wc_join_competitions", False),
            "DvClaimCast": getattr(args, "dv_claim_cast", False),
            "WcMilitaryEdge": getattr(args, "wc_military_edge", False),
            **{key: getattr(args, attr, None) for attr, key, _ in ORDER_QUEUE_TIMINGS},
        },
        # See `state["founds"]`: the opening tempo, recorded per run so the
        # ladder's strongest correlate is watched instead of reconstructed.
        # `None` on a run that never reached the turn or never founded twice.
        "city_two_turn": (sorted(state["founds"])[1]
                          if len(state["founds"]) >= 2 else None),
        "cities_at_60": state["cities_at_60"],
    }
    # Bridge health rides in the summary: how much of what CIVVIS said the
    # engine actually did. Summed from this run's own turn events so the
    # number describes the run being recorded, not a tool's later reading of
    # it; `civ6_ladder.py check --min-applied` floors it on the ledger.
    try:
        import civ6_ladder
        order_accounting = civ6_ladder.orders_ledger(run_dir / "events.jsonl")
        if order_accounting is not None:
            summary.update(order_accounting)
        # And the same per order kind, with each kind's refusal reasons, so
        # "which kind is refused and why" is a column `live_actuation.py`
        # can floor instead of an excavation over events.jsonl.
        by_kind = civ6_ladder.orders_by_kind(run_dir / "events.jsonl")
        if by_kind:
            summary["orders"] = by_kind
        # Who drove unit movement. Current mods hold unmentioned units and
        # emit `explored: 0`; `seat_autonomy` retains the historical field so
        # old runs with host-selected routes remain distinguishable.
        autonomy = civ6_ladder.seat_autonomy(run_dir / "events.jsonl")
        if autonomy:
            summary["seat_autonomy"] = autonomy
        # The score gap to the best rival is the climb's primary progress
        # metric: our own score doubling means nothing while rival_best
        # holds a four-hundred-point lead at the cap.
        standing = civ6_ladder.final_standing(run_dir / "events.jsonl")
        if standing:
            summary["rival_best"] = standing[1]
        # The deal lane, on the ledger: sessions asked and answered, deals
        # closed, and what the peace offers got. Absent when the run wrote
        # no deal event, so an old mod reads as silence rather than zeros.
        deals = civ6_ladder.deal_totals(run_dir / "events.jsonl")
        if deals:
            summary["deals"] = deals
        # How the army fought: kills, losses, damage both ways, and the
        # cities that changed hands. Absent when the run's mod predates the
        # tactical ledger, so an old run reads as silence rather than a
        # seat that never fought.
        combat = civ6_ladder.combat_totals(run_dir / "events.jsonl")
        if combat:
            summary["combat"] = combat
        # How much of the tree was researched with a boost in hand: the
        # Eureka and Inspiration share, from the state frames. Absent when
        # the run exported no state, so an old run reads as silence.
        boosts = civ6_ladder.boost_totals(run_dir / "events.jsonl")
        if boosts:
            summary["boosts"] = boosts
        # The research gap at t100 and t150: our completed techs against the
        # best rival's, from the first state frame of each mark. The deep-game
        # reviews kept finding 12–33 techs behind the leader and the row could
        # not show it. Absent when the run never reached t100 or exported no
        # state, so an old run reads as silence.
        marks = civ6_ladder.tech_marks(run_dir / "events.jsonl")
        if marks:
            summary["tech_marks"] = marks
        # And the culture clock beside it: the leading rival's share of the
        # culture victory and the staycationer bar we set against it, from the
        # same frame. The Emperor record's rival victories are majority culture
        # and land ~30 turns earlier than the science ones. Absent when the run
        # never reached t100 or predates the tourism export.
        culture = civ6_ladder.culture_marks(run_dir / "events.jsonl")
        if culture:
            summary["culture_marks"] = culture
        # And the space race to the run's last board: first Spaceport turn,
        # launches completed of four, and the turn of the latest one. Emperor
        # games that reach t200 get 1–3 launches in before a rival wins at
        # t213–228, and the row could not say so. Absent when the mod predates
        # the `science_projects` export.
        launches = civ6_ladder.launch_marks(run_dir / "events.jsonl")
        if launches:
            summary["launch_marks"] = launches
        # Whether we got the space race's Great People, and the bank we held
        # when each came on offer. Absent when the export predates the offers.
        space_people = civ6_ladder.space_person_marks(run_dir / "events.jsonl")
        if space_people:
            summary["space_person_marks"] = space_people
        # And what a change can be graded on when wins are too rare to: the
        # economy against the best rival, the religious race, and conquest.
        summary.update(civ6_ladder.progress_marks(run_dir / "events.jsonl"))
        # Which code actually decided this run: the brain's start row plus
        # every mid-game origin/main handoff. On the ledger, so "was the
        # verification game testing the latest code" is a column, not a log
        # excavation.
        revisions = civ6_ladder.decider_revisions(
            run_dir / "runtime_updates.jsonl")
        if revisions:
            summary["decider_revisions"] = revisions
        binaries = civ6_ladder.decider_binaries(
            run_dir / "runtime_updates.jsonl")
        if binaries:
            summary["decider_binaries"] = binaries
        # And which GENOME decided it. `--civvis-strategy` is forwarded to
        # `civvis_orders --strategy` by name. New deciders accept an unambiguous
        # league display label as well as the immutable internal name, but old
        # ones treated the supervisor's `WildCard9` label as unknown and fell
        # back to stock. Both halves go on the record so asked and played can
        # be compared on the ledger instead of in a log excavation.
        genome = civ6_ladder.decider_genome(run_dir / "why.log")
        if genome is not None:
            # The played genome: `treatments` is what the ledger left on plus
            # any forced row, `ledger_withheld` what it held off. `why.log`
            # never reaches the ledger branch, so without this the pulled
            # cache can only say what was ASKED (`withheld`/`forced`), never
            # what PLAYED — and a stale binary plays a shorter list.
            summary["genome_treatments"] = {
                key: genome.pop(key, None)
                for key in ("treatments", "production_on", "ledger_withheld", "forced")
            }
            summary["genome"] = genome
            requested = (args.civvis_strategy or "").strip()
            summary["strategy_requested"] = requested or None
            if (requested and requested.lower() not in ("", "auto", "stock", "none")
                    and genome.get("strategy") == "stock"):
                print(f"⚠ --civvis-strategy {requested!r} did not resolve in the "
                      f"decider's league snapshot; this run played the STOCK "
                      f"genome ({genome.get('source')}). The ledger row records "
                      f"both.", file=sys.stderr)
    except Exception as exc:  # noqa: BLE001 — health must not fail the run
        print(f"bridge-health totals unavailable: {exc}", file=sys.stderr)
    if self_play is not None:
        # The whole run is the run clock's reading (`RUN_CLOCK`, `timing`
        # above): launch to this summary, as for a game of ours.
        summary["firaxis_self_play"] = firaxis_self_play_summary(
            self_play, load_start=self_play["load_start"], load_end=host_load(),
            run_seconds=(summary.get("timing") or {}).get("seconds"))
    summary = with_diagnostic(summary, run_dir / "summary.json")
    (run_dir / "summary.json").write_text(json.dumps(summary, indent=2, sort_keys=True))
    end_mark("summary_written")
    print(json.dumps(summary, indent=2, sort_keys=True))
    if self_play is not None:
        # Not a result of ours: no ladder row and no ledger publish. The run's
        # folder is the whole record.
        reading = summary["firaxis_self_play"]
        if error := (reading.get("autoplay") or {}).get("lineup_error"):
            print(error, file=sys.stderr, flush=True)
            return 1
        print(f"[self-play] {reading['outcome'] or 'no outcome'} at turn "
              f"{reading['final_turn']}: {reading['play_seconds']} s from the first "
              f"turn, {reading['run_seconds']} s the whole run; "
              f"{run_dir / 'summary.json'}", flush=True)
        # A game some seats played with our own mod is not Firaxis's AI against
        # itself, which is all that record counts.
        if (reading["outcome"] and not getattr(args, "ai_fix_seats", None)
                and not getattr(args, "ai_fix_levers", None)):
            record_self_play_in_background(run_dir)
        return 0 if reading["outcome"] else 1

    # The ladder records itself. This used to be a by-hand step, and the
    # by-hand step simply stopped happening: 211 summaries piled up
    # unrecorded between July 31 and August 16, 2026 while the committed
    # ladder said the last attempt was July 30. The ledger written here is
    # the live one beside the runs directory — never the repository copy, so
    # a finishing game cannot dirty the management worktree it plays from.
    # A recording failure must not fail the run: the summary on disk is the
    # evidence, and `civ6_ladder.py sync` recovers it later.
    try:
        import civ6_ladder
        civ6_ladder.record_summary(run_dir / "summary.json")
    except Exception as exc:  # noqa: BLE001 — deliberately broad, see above
        print(f"ladder record failed (summary is on disk; "
              f"`civ6_ladder.py sync` will recover it): {exc}", file=sys.stderr)
    # And the ledger publishes itself: the summary plus the gzipped events
    # go onto the append-only `ledger` branch, so a machine that never sits
    # beside this runs directory can read the live record
    # (`tools/live_ledger.py pull`). Same rule as recording: a failure here
    # is a line on stderr, never a failed run; `civ6_ladder.py publish-run
    # <tag>` recovers it, and the publish is idempotent.
    # ★ IN THE BACKGROUND (`publish_run_in_background`): nothing on this
    # machine waits for the ledger branch, and the publish held every game
    # boundary for its fetch, gzip and push.
    publish_run_in_background(run_dir)

    if outcome.get("kind") == "victory" and outcome.get("team") == outcome.get("local_team"):
        return 0
    return 1


def record_self_play_in_background(run_dir: Path) -> subprocess.Popen | None:
    """Count a finished Firaxis self-play game, without holding the boundary.

    One line on the automated testing record, which the website's Firaxis
    self-play row counts (`hotseat_testing_ledger.py record <run_dir>`; the
    line is `hotseat_testing_ledger.firaxis_self_play_row`'s). It is not a
    result of ours and nothing rates a player from that file. Detached as the
    lane's own publish below is and for its reasons: its own session, no pipe
    to this process, a log beside the run. The record is one small file put
    through the GitHub API, and it is idempotent: a failure is recovered by
    running the same command again.
    """
    log = run_dir / "testing-record.log"
    command = [sys.executable,
               str(Path(__file__).resolve().with_name("hotseat_testing_ledger.py")),
               "record", str(run_dir)]
    try:
        with open(log, "ab") as out:
            return subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=out,
                                    stderr=subprocess.STDOUT, start_new_session=True,
                                    close_fds=True)
    except OSError as exc:
        print(f"[self-play] the game could not be put on the testing record (its "
              f"summary is on disk; `hotseat_testing_ledger.py record {run_dir}` "
              f"will recover it): {exc}", file=sys.stderr)
        return None


def publish_run_in_background(run_dir: Path) -> subprocess.Popen | None:
    """Publish a finished run to the ledger branch without holding the boundary.

    `civ6_ladder.publish_run` fetches the ledger tip, gzips `events.jsonl` and
    pushes a commit. A 222-turn game's events are 90 MB: 3.9 s of gzip alone,
    then a ~9 MB push, on top of a ~1.2 s fetch, all of it between the game's
    end and the next game's start, which nothing here waits for (the keeper and
    the climb read the LOCAL ladder `record_summary` just wrote). So it runs as
    a detached `civ6_ladder.py publish-run <tag>`, in its own session so the
    lane's process-group signals never reach it, with no pipe to this process
    (a caller reading our stdout must not wait for it), logging beside the
    run. The publish is idempotent and append-only, and a failure is recovered
    exactly as before: `civ6_ladder.py publish-run <tag>`.
    """
    log = run_dir / "ledger-publish.log"
    command = [sys.executable, str(Path(__file__).resolve().with_name("civ6_ladder.py")),
               "--runs", str(run_dir.parent), "publish-run", run_dir.name]
    try:
        with open(log, "ab") as out:
            return subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=out,
                                    stderr=subprocess.STDOUT, start_new_session=True,
                                    close_fds=True)
    except OSError as exc:
        print(f"ledger publish could not start (summary is on disk; "
              f"`civ6_ladder.py publish-run {run_dir.name}` will recover it): "
              f"{exc}", file=sys.stderr)
        return None


def status() -> int:
    print(f"user dir : {env.user_dir()}")
    print(f"install  : {modinstall.install_dir()}"
          f"  ({'present' if modinstall.install_dir().is_dir() else 'absent'})")
    cfg = modinstall.installed_config()
    if cfg:
        for key in sorted(cfg):
            print(f"  {key:<20} {cfg[key]!r}")
    print(f"running  : {env.game_pids() or 'no'}")
    log = env.logs_dir() / "Automation.log"
    if log.is_file():
        hits = sum(1 for line in log.read_text(errors="replace").splitlines()
                   if "CIVVISJSON" in line)
        print(f"log      : {log} ({hits} CIVVISJSON lines)")
    return 0


# Mod switches the PLAYED TREE arms, beside the supervisor's
# `deploy/live-force-on.txt` (decider genes). The climb forwards a fixed
# flag list to this script, so a default-off switch had no way to reach the
# live lane except a supervisor edit. A pin carries this file instead:
# comma- or whitespace-separated names, `#` comments. Only names listed in
# TREE_MOD_ARMS take effect; anything else is reported and ignored, so a typo
# cannot stop a game. An arm can only switch ON what its flag switches on.
TREE_MOD_ARMS_FILE = REPO_ROOT / "deploy" / "live-mod-arms.txt"
TREE_MOD_ARMS = {
    # #3939: answer a probe-marked stalled MOVE_TO operation at the probe tick.
    "stalled-operation-release": "stalled_operation_release",
    # Relay reads and the agent's orders peek every 20 ms instead of 50 ms.
    "poll-20ms": "poll_20ms",
    # The engine's debug timescale (`--debug-timescale N`): an arm can carry a
    # value. G96 ran turns 1-139 at 2 in 8.71 min against 11.59 at 1 on the
    # same genes; 3 and 4 are the next trials. The agent reverts any of them
    # whose real-seconds clock disagrees (`CivvisQueue.checkTimescaleClock`).
    # Arms apply in file order, so of two timescale lines the LAST one wins.
    "debug-timescale-2": ("debug_timescale", 2.0),
    "debug-timescale-3": ("debug_timescale", 3.0),
    "debug-timescale-4": ("debug_timescale", 4.0),
    # Hold the leader-intro probe's captures for 45 s while the game loads
    # (`advance_leader_intro`'s defer_s); probe only if no board arrives.
    "leader-intro-defer": ("leader_intro_defer", 45.0),
    # In-game A/Bs of two timescales in 10-turn blocks (one game, same board).
    "debug-timescale-ab-2-3": ("debug_timescale_ab", "2,3"),
    "debug-timescale-ab-3-4": ("debug_timescale_ab", "3,4"),
}


def read_tree_mod_arms(path: Path = TREE_MOD_ARMS_FILE) -> list[str]:
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return []
    names: list[str] = []
    for line in text.splitlines():
        line = line.split("#", 1)[0]
        names.extend(line.replace(",", " ").split())
    return names


def apply_tree_mod_arms(args, path: Path = TREE_MOD_ARMS_FILE) -> list[str]:
    """Switch on each known arm the played tree lists; return the names applied."""
    applied: list[str] = []
    for name in read_tree_mod_arms(path):
        entry = TREE_MOD_ARMS.get(name)
        dest, value = entry if isinstance(entry, tuple) else (entry, True)
        if dest is None:
            print(f"[mod-arms] {path.name}: unknown arm {name!r} ignored "
                  f"(known: {', '.join(sorted(TREE_MOD_ARMS))})", file=sys.stderr)
            continue
        setattr(args, dest, value)
        applied.append(name)
    if applied:
        print(f"[mod-arms] {path.name} arms: {', '.join(applied)}", flush=True)
    return applied


# Decider genes the PLAYED TREE arms for one assigned lane, beside the
# supervisor's force-on list: `deploy/lane-force-on/<lane>.txt`, read by
# `tools/lane_force.py` (format, precedence, the host switch). Every ladder
# game reaches the decider through this script, so this is the one place a
# ladder seat's lane genes are added.
LANE_FORCE_DIR = REPO_ROOT / "deploy" / "lane-force-on"


def apply_lane_force(args, directory: Path | None = None, environ=None,
                     policy_path: Path | None = None, run=None) -> list[str]:
    """Add the assigned lane's genes to `args.civvis_with`, after the run's
    own, and return the tags added (also `args.civvis_lane_with`).

    Everything downstream reads `civvis_with` -- the decision worker's
    `--with` words (`supervised_brain_command`), the mod keys a gene switches
    on (`build_config`), the launch banner -- so a lane gene plays exactly as
    a host-listed one does. The summary keeps the two apart (`run_forced`).
    Nothing is added unless CIVVIS decides; a tag is never added past the
    run's `--without` or screen gene, nor when the decider refuses it."""
    args.civvis_lane_with = []
    if not getattr(args, "civvis_decides", False):
        return []
    lane = args.civvis_victory
    directory = LANE_FORCE_DIR if directory is None else directory
    path = lane_force.lane_file(lane, directory)
    listed = lane_force.read(lane, directory)
    if not listed:
        return []
    off = lane_force.switched_off(environ, read_policy_value(lane_force.SWITCH, policy_path))
    if off:
        print(f"[lane-force] {lane} lane: the {len(listed)} genes of {path} are NOT armed ({off})",
              flush=True)
        return []
    own = list(getattr(args, "civvis_with", None) or [])
    withheld = list(getattr(args, "civvis_without", None) or [])
    added, notes = lane_force.additions(listed, own, withheld, getattr(args, "screen_gene", None))
    if added:
        binary = (Path(args.civvis_bin).expanduser() if getattr(args, "civvis_bin", None)
                  else REPO_ROOT / "target" / "release" / "civvis_orders")
        if binary.is_file():
            added, refused = lane_force.armed(binary, own, withheld, added, run)
            notes += refused
        else:
            notes.append(f"no decider at {binary} to ask; no lane gene added")
            added = []
    already = sum(1 for tag in listed if tag in own)
    for line in lane_force.describe(lane, path, len(listed), added, notes, already):
        print(line, flush=True)
    args.civvis_with = own + added
    args.civvis_lane_with = added
    return added


#: The genes `build_config` turns into mod keys: the agent reads them, the
#: decider does not, so a simulator screen cannot measure them and the key is
#: the only place they act. Keep in step with `build_config`.
MOD_KEY_GENES = (
    "land-army-asks-the-host-price",
    "culture-seat-allies",
    "science-seat-allies",
    "friendship-asks-the-neutral",
    "science-seat-races-the-congress",
    "culture-and-religion-race-the-congress",
    "military-alliance-shield",
    "military-alliance-shield-2",
)


def apply_shipped_mod_genes(args, run=None) -> list[str]:
    """Record, as `args.civvis_shipped_with`, the mod-key genes the decider's
    deployment genome already plays, and return them.

    `build_config` read each mod key from the run's `--with` list alone. The
    decider refuses a `--with` list of genes its deployment genome already
    ships, and a lane file never adds one (`lane_force.armed`), so a mod-key
    gene the ledger ships was on in the decider and off in the agent:
    `culture-and-religion-race-the-congress` is in the deployment genome, and
    every live Religious and Culture seat of 2026-12-11/12 (19 and 4 games)
    cast its Congress ballots with `congress_racer` false while banking 200 to
    500 Favor. Asked of the decider itself (`lane_force.shipped`), so a pinned
    `--civvis-bin` answers for its own genome. A tag the run forces, withholds
    or screens is not asked: the run's own word stands."""
    args.civvis_shipped_with = []
    if not getattr(args, "civvis_decides", False):
        return []
    own = set(getattr(args, "civvis_with", None) or [])
    withheld = set(getattr(args, "civvis_without", None) or [])
    screened = live_screen.split(getattr(args, "screen_gene", None))
    ask = [tag for tag in MOD_KEY_GENES if tag not in own and tag not in withheld and tag not in screened]
    if not ask:
        return []
    binary = (Path(args.civvis_bin).expanduser() if getattr(args, "civvis_bin", None)
              else REPO_ROOT / "target" / "release" / "civvis_orders")
    if not binary.is_file():
        return []
    found, notes = lane_force.shipped(binary, ask, run)
    for note in notes:
        print(f"[mod-genes] ⚠ {note}", flush=True)
    if found:
        print(f"[mod-genes] the deployment genome plays {', '.join(found)}; "
              "their mod keys are on", flush=True)
    args.civvis_shipped_with = found
    return found


def mod_gene_on(args, tag: str) -> bool:
    """Whether the agent plays the mod-key gene `tag`: only when CIVVIS
    decides, never past the run's `--without`, and when the run forces it or
    the decider's deployment genome ships it (`apply_shipped_mod_genes`)."""
    if not getattr(args, "civvis_decides", False):
        return False
    if tag in (getattr(args, "civvis_without", None) or []):
        return False
    return (tag in (getattr(args, "civvis_with", None) or [])
            or tag in (getattr(args, "civvis_shipped_with", None) or []))


def screen_record(args) -> dict:
    """What the summary says of the live screen: `screen_arms`, every rule this
    game was dealt with its arm; `screen_idle`, each rule in the slot that was
    dealt to no game and why; and the first rule alone in `screen_gene` and
    `screen_arm`, the fields a one-rule screen has always written."""
    record = {"screen_gene": None, "screen_arm": None, "screen_arms": None, "screen_idle": None}
    if not getattr(args, "civvis_decides", False):
        return record
    arms = live_screen.arms_of(getattr(args, "screen_gene", None), getattr(args, "screen_arm", None))
    if arms:
        first = next(iter(arms))
        record.update(screen_gene=first, screen_arm=arms[first], screen_arms=arms)
    idle = dict(word.split("=", 1) for word in getattr(args, "screen_idle", None) or [])
    if idle:
        record["screen_idle"] = idle
    return record


def run_forced(args) -> list[str]:
    """The run's own `--civvis-with` list: `civvis_with` without the lane
    genes `apply_lane_force` added to it."""
    lane = set(getattr(args, "civvis_lane_with", None) or [])
    return [tag for tag in getattr(args, "civvis_with", None) or [] if tag not in lane]


def main(argv: list[str] | None = None) -> int:
    raw_argv = sys.argv[1:] if argv is None else argv
    # `--war-from-plan` is still available on the lower-level replay tools, where
    # comparing the bridge override with CIVVIS's actual decision is useful.  It is
    # deliberately not a live-game option.  The override turns a plan's preferred
    # rival into an immediate declaration even when the planner declined war: live
    # run `live-loop-rome-20260802-0800` forced that declaration under a Religion
    # plan on turn 37, spent the remaining 213 turns in Recovery asking for peace,
    # and finished 400-1081.  A production launcher must not be able to bypass the
    # decider whose behavior it claims to measure.
    if "--civvis-war-from-plan" in raw_argv:
        print(
            "--civvis-war-from-plan is replay-only: it bypasses CIVVIS's war "
            "decision and cannot be used for a live game",
            file=sys.stderr,
        )
        return 2
    ap = build_parser()
    args = ap.parse_args(raw_argv)
    apply_tree_mod_arms(args)
    try:
        live_screen.arms_of(args.screen_gene, args.screen_arm)
    except ValueError as exc:
        ap.error(str(exc))
    if getattr(args, "ai_fix_seats", None) and not firaxis_self_play(args):
        ap.error("--ai-fix-seats is for a --firaxis-self-play game")
    if getattr(args, "ai_fix_lineup", None) and not getattr(args, "ai_fix_seats", None):
        ap.error("--ai-fix-lineup needs --ai-fix-seats")
    if getattr(args, "ai_fix_trial", False) and not getattr(args, "ai_fix_seats", None):
        ap.error("--ai-fix-trial needs --ai-fix-seats")
    if getattr(args, "ai_fix_rest", None) == "published" and not getattr(args, "ai_fix_trial", False):
        ap.error("--ai-fix-rest published needs --ai-fix-trial")
    if getattr(args, "ai_fix_levers", None) is not None and (
            not firaxis_self_play(args) or getattr(args, "ai_fix_seats", None)):
        ap.error("--ai-fix-levers is for a --firaxis-self-play game without --ai-fix-seats")
    if firaxis_self_play(args) and not args.status:
        refusal = apply_firaxis_self_play(args)
        if refusal is not None:
            print(refusal, file=sys.stderr)
            return 2
    try:
        order_queue_timing_config(args)
    except ValueError as exc:
        ap.error(str(exc))
    try:
        args.rival_mods = rival_mods.parse_opponents(args.rival_mods)
    except ValueError as exc:
        ap.error(str(exc))
    for name in args.rival_mods:
        why = rival_mods.problem(name)
        if why and not args.status:
            ap.error(why)
    if args.players is not None and not 2 <= args.players <= MAP_SIZE_MAX_PLAYERS.get(args.map_size, 0):
        ap.error(f"--players {args.players} is outside 2..{MAP_SIZE_MAX_PLAYERS.get(args.map_size, '?')} "
                 f"for {args.map_size} (MapSizes.xml MaxPlayers)")
    global GAME_SIDE, GAME_FRACTION, GAME_VFRACTION
    GAME_SIDE, GAME_FRACTION = args.window_side, args.window_frac
    GAME_VFRACTION = args.window_vfrac

    if args.status:
        return status()
    apply_lane_force(args)
    apply_shipped_mod_genes(args)
    args.leader = resolve_live_leader(args.leader)
    if args.leader.lower() == RANDOM_LEADER:
        args.leader = None  # Civ VI's Random Leader row stays selected; see RANDOM_LEADER
    if args.tag is None:
        args.tag = (args.difficulty.replace("DIFFICULTY_", "").lower()
                    + "-" + datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ"))
    return play(args)


def build_parser() -> argparse.ArgumentParser:
    """Every `civ6_play` option, so another launcher can start from the same
    defaults (`tools/civ6_hotseat.py` builds its mod settings from them)."""
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--tag", default=None, help="run tag; names the run directory")
    ap.add_argument("--difficulty", default="DIFFICULTY_SETTLER", choices=LADDER)
    ap.add_argument("--ruleset", default="RULESET_EXPANSION_2")
    ap.add_argument("--game-mode", action="append", default=[], choices=GAME_MODES,
                    help="enable an optional game mode (repeatable; default none). "
                         "CIVVIS models none of them, so a run with one on is not "
                         "measuring the game CIVVIS is compared against.")
    # Constrained to the scripted maps the panel can be driven to. A value
    # outside this set has no rendered label to click and no legal read-back, so
    # `set_dropdown` would refuse it -- after a game launch. Refuse it here, at
    # the command line, where the cost is a message instead of an attempt.
    ap.add_argument("--map", default="Continents.lua", choices=OPTIONS["map_type"])
    # ★★★★ THE MAP SIZE IS THE PLAYER COUNT, so this is the lobby, not a detail.
    #
    # Civilization VI derives majors and city-states from the size — Duel 2, Tiny 4,
    # Small 6, Standard 8 — and the competitive lobby CIVVIS aims at pins "Firaxis
    # default map size and city-states for the player count" (docs/COMPETITIVE.md,
    # from cpl.gg/rules/in-game-rules). So a size IS a player count, and Duel was
    # measuring a two-player game against rules written for six.
    #
    # Small is the six-player default. The `seat` event reads the size and the
    # player count back from inside the running game and `configured` is false
    # unless they match what was asked, so this is checked rather than assumed.
    ap.add_argument("--map-size", default="MAPSIZE_SMALL")
    # Operator 2026-12-03: "start playing 3 civ battles on duel maps". The size
    # still sets the map and city-states; this sets the majors (us included).
    ap.add_argument("--players", type=int, default=None,
                    help="major civilizations in the game, us included (default: the map "
                         "size's own, Duel 2 ... Huge 12); from 2 to the size's MaxPlayers")
    # Operator 2026-12-06: "we should test our top strategies against the
    # existing mods too. real strategy or whatever else is best."
    ap.add_argument("--solo-seats", default=None, metavar="1,2,3",
                    help="computer rivals' seats the CIVVIS engine plays in this Single Player "
                         "game (tools/civ6_solo.py runs their engines)")
    ap.add_argument("--solo-settings", type=Path, default=None, metavar="JSON",
                    help="the mod settings those seats run with (tools/civ6_solo.py writes it)")
    ap.add_argument("--rival-mods", default=None,
                    help="comma-separated AI mods the rival civilizations play with "
                         f"({', '.join(sorted(rival_mods.REGISTRY))}; default none = "
                         "Firaxis' own AI); fetched first with civ6_control/rival_mods.py. "
                         f"{rival_mods.OWN_NAME} = our own Workshop mod in every computer seat; "
                         f"{rival_mods.TRIAL_NAME} = this checkout's build of it")
    ap.add_argument("--victories-off", default=None, metavar="VICTORY_A,VICTORY_B",
                    help="victory types this game switches off (empty: every one on); "
                         "default: the policy file's CIVVIS_VICTORIES_OFF. The climb "
                         "passes the list it read at launch, so a -contN reload asks "
                         "for its own game's switches (requested_victories_off)")
    ap.add_argument("--speed", default="GAMESPEED_ONLINE")
    ap.add_argument("--seed", type=int, default=424242,
                    help="candidate map/game seed, written only with --seed-probe")
    ap.add_argument("--seed-probe", action="store_true", default=False,
                    help="write requested map/game seeds for civ6_seed_check; does not "
                         "make the real-Civ6 world reproducible")
    ap.add_argument("--max-turns", type=int, default=150)
    ap.add_argument("--restart-below-leader-ratio", type=float,
                    default=DEFAULT_LEADER_SCORE_RATIO,
                    help="deprecated compatibility option; automatic score-based "
                        "retirement is disabled and every verification game plays "
                        "to an in-game outcome (the supplied value is ignored)")
    ap.add_argument("--restart-below-production-rank", type=int, default=None,
                    help="retire a game that is not in the top N majors by "
                         "Production at turn 150 (0 = off); unset reads "
                         "CIVVIS_RESTART_BELOW_PRODUCTION_RANK from the host's "
                         "verification policy file (operator 2026-10-08)")
    ap.add_argument("--restart-below-leader-production", default=None,
                    help="retire a game whose Production stays under this share "
                         "of the leading major's (1/3 or 0.3333; 0 = off) for "
                         f"{PRODUCTION_SHARE_TURNS} turns running from turn "
                         f"{PRODUCTION_SHARE_TURN}; unset reads "
                         f"{PRODUCTION_SHARE_POLICY_KEY} from the host's "
                         "verification policy file (operator 2026-10-26)")
    ap.add_argument("--restart-below-leader-production-from-turn", type=int, default=None,
                    help="the first turn --restart-below-leader-production reads "
                         f"(default {PRODUCTION_SHARE_TURN}); unset reads "
                         f"{PRODUCTION_SHARE_FROM_POLICY_KEY} from the host's "
                         "verification policy file (operator 2026-10-26). Both "
                         "turn counts are Online turns, scaled to --speed")
    ap.add_argument("--restart-on-early-city-lost", type=int, default=None,
                    help="retire a game that loses its capital or one of the "
                         "first N cities it founded (0 = off); unset reads "
                         f"{EARLY_CITY_POLICY_KEY} from the host's verification "
                         "policy file (operator 2026-11-04)")
    ap.add_argument("--restart-on-city-collapse", type=int, default=None,
                    help="retire a game that has lost N or more cities from its "
                         "peak and holds half that peak or fewer, three turns "
                         "running (0 = off); unset reads "
                         f"{CITY_COLLAPSE_POLICY_KEY} from the host's verification "
                         "policy file, where absent is off (lane rule 2026-11-15)")
    ap.add_argument("--restart-on-city-deficit", type=int, default=None,
                    help="retire a game N or more cities behind any rival it has "
                         "met (0 = off); unset reads "
                         f"{CITY_DEFICIT_POLICY_KEY} from the host's verification "
                         "policy file (operator 2026-11-09)")
    ap.add_argument("--restart-on-religion-lost", type=int, default=None,
                    help="retire a religious-victory game once it cannot found a "
                         "religion or no city follows the one it founded "
                         "(1 = on, 0 = off); unset reads "
                         f"{RELIGION_LOST_POLICY_KEY} from the host's verification "
                         "policy file (operator 2026-11-09)")
    ap.add_argument("--religion-lost-wait-turns", type=int, default=None,
                    help="game turns at zero followers the lost-religion retire "
                         "waits while a Missionary or an Apostle of ours still holds "
                         f"a charge (never under {RELIGION_LOST_TURNS}, which is also "
                         f"the default); unset reads {RELIGION_LOST_WAIT_POLICY_KEY} "
                         "from the host's verification policy file (2026-11-18)")
    ap.add_argument("--restart-domination-no-capital-from-turn", type=int, default=None,
                    help="retire a domination-victory game that holds no rival "
                         f"original capital for {DOMINATION_NO_CAPITAL_TURNS} turns "
                         "running from this Online turn, scaled to --speed (0 = off); "
                         f"unset reads {DOMINATION_NO_CAPITAL_POLICY_KEY} from the "
                         "host's verification policy file (operator 2026-11-10)")
    ap.add_argument("--city-target", type=int, default=6)
    ap.add_argument("--leader", default=ROMAN_LEADER,
                    help="Civ VI leader identifier (default: Trajan)")
    # The game must stay frontmost to get frames, which makes it unwatchable if
    # it also owns the whole screen. Half is enough for the agent and leaves the
    # other half for a terminal.
    ap.add_argument("--window-side", choices=["left", "right", "bottomright", "none"],
                    default="left")
    ap.add_argument("--window-frac", type=float, default=0.5)
    # Taking a walled capital needs a real army, not a garrison. Four units is
    # the Lua default and is thin for a capture even at Settler.
    ap.add_argument("--war-from-turn", type=int, default=25)
    ap.add_argument("--war-army", type=int, default=4)
    ap.add_argument("--military-per-city", type=float, default=1.5)
    ap.add_argument("--counter-resolutions", action="store_true", default=True,
                    help="aim the penalty-carrying World Congress resolutions "
                         "at the civilization closest to a victory instead of "
                         "buffing ourselves")
    ap.add_argument("--no-counter-resolutions", dest="counter_resolutions",
                    action="store_false",
                    help="withhold counter-resolution targeting (the A/B arm)")
    ap.add_argument("--counter-resolution-bar", type=float, default=60.0,
                    help="how far along a rival must be, in percent of a "
                         "victory, before a penalty ballot names it")
    ap.add_argument("--peace-deterrence", action="store_true", default=True,
                    help="the fallback ladder's army row weighs the strongest met "
                         "major in peacetime; below half its strength the army "
                         "grows two units at a time, still under ArmyCap")
    ap.add_argument("--no-peace-deterrence", dest="peace_deterrence",
                    action="store_false",
                    help="withhold the peacetime deterrence lift (the A/B arm)")
    ap.add_argument("--peacetime-war-floors", action="store_true", default=False,
                    help="restore the fallback ladder's pre-2073 behaviour on a "
                         "CIVVIS seat: the battering-ram entry and the ranged "
                         "floor fire whenever a war TARGET exists, war or no "
                         "war (the A/B control arm; legacy no-decider runs "
                         "keep this behaviour regardless)")
    ap.add_argument("--explore-until-turn", type=int, default=12)
    ap.add_argument("--make-war", dest="make_war", action="store_true", default=True)
    ap.add_argument("--no-war", dest="make_war", action="store_false")
    # The envoy lane. OFF by default because `chooseEnvoy` is blamed for three
    # game-core SIGSEGVs (3-for-3 against 0-for-2 across repeated requested-seed
    # runs) and the fix for the handle defect behind them is a hypothesis, not a
    # verified result.
    # Until an isolation batch clears it, the known-stable skip stands.
    #
    # It is exposed here because the Lua comment asks for exactly this
    # experiment -- "a CONFIG change, not a code change: place-only, then
    # consider-only, across independent random-world samples" -- and there was
    # no way to run it without
    # hand-editing the mod. `EnvoyPlace`/`EnvoyLevy`/`EnvoyConsider` switch the
    # three mutations independently, so one variable moves at a time.
    ap.add_argument("--envoys", dest="envoys", action="store_true", default=False)
    ap.add_argument("--no-envoys", dest="envoys", action="store_false")
    ap.add_argument("--envoy-place", dest="envoy_place", action="store_true", default=True)
    ap.add_argument("--no-envoy-place", dest="envoy_place", action="store_false")
    ap.add_argument("--envoy-levy", dest="envoy_levy", action="store_true", default=True)
    ap.add_argument("--no-envoy-levy", dest="envoy_levy", action="store_false")
    ap.add_argument(
        "--envoy-consider", dest="envoy_consider", action="store_true", default=True
    )
    ap.add_argument("--no-envoy-consider", dest="envoy_consider", action="store_false")
    ap.add_argument("--assault-width", type=int, default=2)
    ap.add_argument("--settlers-in-flight", type=int, default=1)
    ap.add_argument("--strength-weight", type=int, default=20)
    ap.add_argument("--army-cap", type=int, default=18)
    ap.add_argument("--siege-units", type=int, default=4)
    ap.add_argument("--develop-every", type=int, default=3)
    ap.add_argument("--max-target-ratio", type=float, default=1.3)
    ap.add_argument("--max-empire-distance", type=int, default=6)
    ap.add_argument("--garrison-per-city", type=int, default=2)
    ap.add_argument("--export-state", action="store_true", default=False)
    ap.add_argument("--action-transitions", action="store_true", default=False,
                    help="capture before/after request-boundary observations for action replay; requires state exports")
    ap.add_argument("--isolated-action-probes", action="store_true", default=False,
                    help="DIAGNOSTIC ONLY: hold normal orders for one observed movement probe per turn during turns 1-10")
    ap.add_argument("--probe-channels", action="store_true", default=False,
                    help="ask every candidate inbound API what it holds, once a turn")
    ap.add_argument("--campus-specialist", action="store_true", default=False,
                    help="move one citizen into a Campus specialist slot in cities that "
                         "already hold a Library (at most one per city per firing)")
    ap.add_argument("--probe-citizens", action="store_true", default=False,
                    help="ask whether this UI context may assign a citizen to a district "
                         "(read-only; emits civvis_citizen_probe and issues no command)")
    ap.add_argument("--orders-db", default=None,
                    help="SQLite file offered to the mod via ATTACH as the inbound channel; "
                         "defaults to <run-dir>/orders.sqlite")
    ap.add_argument("--tile-export-every", type=int, default=25,
                    help="turns between map exports (turn 1 always exports)")
    # Kept as a harmless compatibility spelling for existing launcher scripts.
    # The behavior it selected is now unconditional: the bridge holds every
    # unmentioned unit and never delegates a route to the host.
    ap.add_argument("--no-explore-unassigned", action="store_true",
                    help="deprecated; unmentioned units are always held")
    ap.add_argument("--no-great-people", dest="great_people",
                    action="store_false", default=True,
                    help="leave earned Great People standing instead of "
                         "walking them to a legal plot and activating them")
    ap.add_argument("--no-automate-stuck-builders", dest="automate_stuck_builders",
                    action="store_false", default=True,
                    help="leave a builder idle when CIVVIS's improvement is refused")
    ap.add_argument("--emergency-wall-radius", type=int, default=3,
                    help="how close a VISIBLE enemy must be, in tiles, before the "
                         "emergency wall override takes a city's queue away from "
                         "CIVVIS. A city already taking damage overrides at any "
                         "distance. This half of the gate used to be unbounded: "
                         "160 overrides on 2026-08-11 ran at a median enemy "
                         "distance of 6 and up to 14, 94%% of them with zero "
                         "damage. Pass a large value to restore that behaviour "
                         "and withhold the fix.")
    ap.add_argument("--stall-rescues", type=int, default=3,
                    help="times to try dismissing a blocking screen before giving up")
    # ⚠ A FALSE STALL IS NOT FREE. The rescue SWEEPS CLICKS across the game window,
    # which is safe only because a stall means a leader screen is up; on a live map a
    # click selects a unit and the next one orders it to move. Overnight on 2026-07-31
    # a contended machine took ~100 s a turn for long stretches, which puts 240 s at
    # under three quiet turns. 420 s is four, and the cost of the longer window is a
    # few extra minutes on a genuinely wedged run against the cost of the shorter one
    # being clicks landing on a live game.
    ap.add_argument("--stall-seconds", type=float, default=420.0,
                    help="give up on a run that has emitted nothing for this long")
    # ⚠ A DIFFERENT DEATH FROM `--stall-seconds`, and now the common one. That flag
    # watches for SILENCE; this one watches for a turn that stops advancing while
    # events keep arriving. Run civvis-20260802T033552Z wedged on the World Congress
    # at turn 209 with `events.jsonl` still growing every poll, so the silence
    # watchdog could never fire and the attempt sat until a human looked at it.
    #
    # 480s rather than the 420s of its sibling: a real turn can legitimately take a
    # while late in a large game (rival AI turns, a long animation), and this one
    # kills a run that is still emitting, so it must be the more patient of the two.
    # A rival's turn the mod itself reported hung (`ai_phase_stall`, 30 s into
    # a "PLEASE WAIT" with the turn number unchanged) gets this many more
    # seconds to reach the next turn, not the 420 of `--stall-seconds` plus a
    # dialogue rescue: there is no screen to dismiss. It was 240, the climb's
    # `EXIT_WHILE_STALE_S`, because an earlier exit was filed as a finished
    # game; the exit now leaves `watch.write_stall_handoff`'s marker, which
    # the climb reads as frozen whatever the clock says. 60: of the 40 reports
    # in 483 live runs (2026-11-10 to 11-13) the four that were not hangs
    # reached their next turn 0.7 to 29.9 s after the report and the 36 hangs
    # never did; the longest of 63,600 healthy rival phases was 59.9 s end to
    # end. A report that names the rival of a dead deal session waits
    # `watch.AI_STALL_DEAD_SESSION_S` instead. 0 turns the fast path off.
    ap.add_argument("--ai-stall-seconds", type=float, default=60.0,
                    help="after the game reports a hung rival turn, give up on "
                         "the attempt once the turn has stood still this much "
                         "longer (0 = wait for --stall-seconds as before)")
    ap.add_argument("--frozen-seconds", type=float, default=480.0,
                    help="give up on a run whose TURN has not advanced for this "
                         "long, even though it is still emitting events")
    ap.add_argument("--civvis-decides", action="store_true", default=False,
                    help="CIVVIS makes every decision; the mod only actuates")
    ap.add_argument("--civvis-bin", default=None,
                    help="civvis_orders binary; defaults to target/release/civvis_orders")
    ap.add_argument("--civvis-victory", default=DEFAULT_CIVVIS_VICTORY,
                    choices=VICTORY_LANES,
                    help="victory objective passed to the supervised CIVVIS worker; "
                         f"defaults to {DEFAULT_CIVVIS_VICTORY}")
    ap.add_argument("--civvis-strategy", default=DEFAULT_CIVVIS_STRATEGY,
                    help="rated CIVVIS strategy name; empty keeps stock AdvancedAi. "
                         "auto is an uncalibrated opt-in")
    # ⚠ This flag existed on `civ6_brain.py` and had no route here, so the only way
    # to turn it on was to start a SECOND brain beside this one — which is exactly
    # what `civ6_civvis_climb.py` did, and the two then raced over one orders.sqlite.
    # A decider option with no path through its own launcher grows a second launcher.
    ap.add_argument("--civvis-war-from-plan", action="store_true", default=False,
                    help="declare on CIVVIS's plan target, since a board rebuilt "
                         "each turn can never mature a casus belli")
    # Same lesson one flag up: `civ6_brain.py` has taken `--github-refresh-seconds`
    # all along, and with no route through this launcher a pinned batch was never
    # pinned — the brain re-execs itself onto every origin/main advance mid-game.
    # ⚠⚠ THE CONTROL ARM HAD NO ROUTE TO A LIVE GAME, and that is why no live
    # treatment has ever been priced. `civvis_orders --without <treatment>` has
    # existed since the withholding registry landed and stamps `withheld=[...]`
    # into its own run log, but no launcher between here and the ladder could
    # ask for it: all 69 registered live treatments were unwithholdable in a
    # real game. Same four-link shape `--probe-citizens` records one flag up —
    # a decider option with no path through its own launcher.
    ap.add_argument("--civvis-without", action="append", default=[],
                    metavar="TREATMENT",
                    help="withhold one live treatment from the decision worker, "
                         "repeatable — the control arm of a live A/B")
    ap.add_argument("--civvis-capture-inputs", action="store_true", default=False,
                    help="opt in to exact event-read capture in the decision worker; "
                         "archives are unique per process under the run directory, "
                         "with returned status recorded separately from execution")
    ap.add_argument("--civvis-with", action="append", default=[],
                    metavar="TREATMENT",
                    help="restore one ledger-held live treatment for a labeled "
                         "verification arm, repeatable; the decision worker "
                         "validates the name and keeps deployment unchanged by default")
    ap.add_argument("--screen-gene", default=None, metavar="TAG",
                    help="the genes a live screen deals this run an arm of, "
                         "separated by commas; recorded with --screen-arm so the "
                         "ledger can split the screen's games (docs/LIVE_SCREEN.md)")
    ap.add_argument("--screen-arm", default=None, metavar="on|off",
                    help="the dealt arm of each --screen-gene, in the same order: "
                         "`on` or `off`, as realised by the --civvis-with/"
                         "--civvis-without word the climb passed beside it, or by "
                         "no word when the arm is the gene's live default")
    ap.add_argument("--screen-idle", action="append", default=[], metavar="TAG=REASON",
                    help="a gene in this host's screen slot that no game is dealt, "
                         "and why; recorded so the ledger shows an idle slot")
    ap.add_argument("--civvis-refresh-seconds", type=float, default=None,
                    help="forwarded to the decision worker as "
                         "--github-refresh-seconds; 0 freezes the decider on its "
                         "launch revision for the whole run. Default leaves the "
                         "brain's own live-upgrade cadence alone")
    ap.add_argument("--governor-appoint", action="store_true", default=False,
                    help="spend governor titles (KNOWN to segfault the Game Core)")
    ap.add_argument("--governor-assign", action="store_true", default=False,
                    help="post governors to cities (untested since the crash)")
    ap.add_argument("--orders-poll-ticks", type=int, default=ORDERS_POLL_TICKS,
                    help="game ticks between SQL polls for orders")
    ap.add_argument("--orders-wait-polls", type=int, default=ORDERS_WAIT_POLLS,
                    help="polls to wait for THIS turn before accepting a stale answer")
    ap.add_argument("--orders-fallback-polls", type=int, default=ORDERS_FALLBACK_POLLS,
                    help="polls before giving up on CIVVIS and running the built-ins")
    ap.add_argument("--orders-max-stale", type=int, default=4,
                    help="how many turns behind a reusable CIVVIS answer may be")
    ap.add_argument("--no-order-queue", dest="order_queue",
                    action="store_false", default=True,
                    help="apply one order per unit per turn (the pre-queue rule): "
                         "a unit's later orders wait for the next frame")
    ap.add_argument("--order-queue-max-ticks", type=int, default=240,
                    help="ticks the turn is held for queued unit orders before the "
                         "rest are refused as queue_stalled")
    for attribute, _, _ in ORDER_QUEUE_TIMINGS:
        ap.add_argument("--" + attribute.replace("_", "-"), type=positive_queue_ticks,
                        default=None, metavar="TICKS",
                        help="override this mod queue threshold; omitted preserves its "
                             "existing default; requires queue enabled and matching seat readback")
    ap.add_argument("--no-strike-preview", dest="strike_preview",
                    action="store_false", default=True,
                    help="do not ask the host for its combat preview before a strike "
                         "(the ledger's `strike` events then carry no prediction)")
    ap.add_argument("--no-move-fallback", dest="move_fallback",
                    action="store_false", default=True,
                    help="do not answer a MOVE_TO the host accepts and never walks: "
                         "the mod then drops the watch in silence as it always did, "
                         "instead of naming the no-op (`move_noop`) and sending the "
                         "nearest legal neighbour step (`move_fallback`)")
    ap.add_argument("--stalled-operation-release", dest="stalled_operation_release",
                    action="store_true", default=False,
                    help="answer an opening MOVE_TO the host accepted but left active "
                         "without a step (`stall_probe`) at the probe tick instead of "
                         "waiting out the 30-tick grace: the same `move_noop` answer, "
                         "about 3 s sooner per stalled leg")
    ap.add_argument("--poll-20ms", dest="poll_20ms", action="store_true",
                    help="relay the log and peek for landed orders every 20 ms "
                         "instead of 50 ms (arm `poll-20ms`)")
    ap.add_argument("--debug-timescale-ab", dest="debug_timescale_ab", default=None,
                    help="an in-game A/B of two timescales, e.g. '3,4': the agent "
                         "alternates them every --debug-timescale-ab-turns turns and "
                         "tags each turn with its scale (end_turn_wait.scale)")
    ap.add_argument("--debug-timescale-ab-turns", dest="debug_timescale_ab_turns",
                    type=int, default=None, help="block length of the timescale A/B (10)")
    ap.add_argument("--leader-intro-defer", dest="leader_intro_defer", type=float,
                    default=0.0,
                    help="seconds to wait for a live board before the leader-intro "
                         "probe takes any capture (0 = probe at once, as before)")
    ap.add_argument("--debug-timescale", dest="debug_timescale", type=float, default=None,
                    help="run the engine console's `timescale N` at game start (via "
                         "AutoProfiler.RunCommand) to shorten the combat visualization "
                         "the game core waits on; the agent reverts it if the UI clock "
                         "drifts, and at game end")
    ap.add_argument("--no-cap-moves-to-reach", dest="cap_moves_to_reach",
                    action="store_false", default=True,
                    help="send a MOVE_TO's whole destination even when the host's path "
                         "outruns the turn (the pre-board rule: the host queues the rest "
                         "and walks it before the next frame)")
    ap.add_argument("--settler-escort-cap-sync", dest="settler_escort_cap_sync",
                    action="store_true", default=True,
                    help="keep an unambiguously co-located combat escort on a "
                         "settler's actual host leg (the safe default)")
    ap.add_argument("--no-settler-escort-cap-sync", dest="settler_escort_cap_sync",
                    action="store_false",
                    help="disable host-side repair of an omitted co-located settler "
                         "escort move")
    ap.add_argument("--no-cancel-queued-paths", dest="cancel_queued_paths",
                    action="store_false", default=True,
                    help="leave combat units' queued host paths in place at turn start")
    ap.add_argument("--combat-frames", type=int, default=0,
                    help="mid-turn combat frames per turn: after the opening orders "
                         "settle on a turn that issued a strike, re-export the board "
                         "and let CIVVIS re-plan the same turn (0 = off)")
    ap.add_argument("--combat-frame-polls", type=int, default=COMBAT_FRAME_POLLS,
                    help="polls to wait for a combat frame's answer before the frame "
                         "is abandoned by name and the turn ends")
    ap.add_argument("--replan-frames", type=int, default=2,
                    help="mid-turn replan frames per turn: after the opening orders "
                         "settle, if the seat revealed ground since the board went "
                         "out and a unit can still move (or a strike went out), "
                         "re-export the board and let CIVVIS re-plan the same turn "
                         "(0 = off; each frame waits --combat-frame-polls)")
    ap.add_argument("--no-tile-delta", dest="tile_delta",
                    action="store_false", default=True,
                    help="send newly revealed plots only with the periodic sweep "
                         "(--tile-export-every) instead of every turn and frame")
    ap.add_argument("--window-vfrac", type=float, default=1.0,
                    help="share of screen height for the game window; 0.5 puts "
                         "it in a quadrant so CIVVIS can own the other half")
    ap.add_argument("--announcement-seconds", type=float, default=1.0)
    ap.add_argument("--era-announcement-seconds", type=float, default=0.5)
    ap.add_argument("--dialogue-seconds", type=float, default=0.25,
                    help="maximum in-game diplomacy close delay (capped at 2s)")
    ap.add_argument("--deal-sessions", dest="deal_sessions", action="store_true",
                    default=None,
                    help="use interactive diplomacy sessions for all deals")
    ap.add_argument("--peace-deal-sessions", dest="deal_sessions",
                    action="store_const", const="peace",
                    help="use interactive sessions only for peace proposals")
    ap.add_argument("--trade-deal-sessions", dest="deal_sessions",
                    action="store_const", const="trade",
                    help="use interactive sessions for trades only; peace is sent directly")
    ap.add_argument("--no-deal-sessions", dest="deal_sessions", action="store_false",
                    help="keep direct diplomacy sends even for a Civvis-driven game")
    ap.add_argument("--deal-session-quarantine", dest="deal_session_quarantine",
                    action="append", type=deal_session_quarantine, default=None,
                    metavar="PLAYER:TURN",
                    help="open no deal session with this rival through this game "
                         "turn (repeatable); the climb passes it when it reloads "
                         "a game whose rival turn hung")
    ap.add_argument("--deal-session-peace-quarantine", dest="deal_session_peace_quarantine",
                    action="append", type=deal_session_quarantine, default=None,
                    metavar="PLAYER:TURN",
                    help="send no peace ask to this rival through this game turn "
                         "(repeatable), in place of --deal-session-quarantine for "
                         "peace asks only")
    ap.add_argument("--deal-ask-on-tick", dest="deal_ask_on_tick", action="store_true",
                    help="put a peace or alliance question on the next tick, not "
                         "inside the statement that opened its session (opt-in)")
    ap.add_argument("--deal-counter-refuse", dest="deal_counter_refuse", action="store_true",
                    help="decline a refused peace or alliance ask left on the deal "
                         "screen with REJECTED when its counter hold runs out (opt-in)")
    ap.add_argument("--luxury-quote-proposals", dest="luxury_quote_proposals",
                    action="store_true",
                    help="take the rival's own price for a luxury it refused at "
                         "ours, when that is inside our ceiling (opt-in)")
    ap.add_argument("--unanswered-proposal-withdraw", dest="unanswered_proposal_withdraw",
                    action="store_true",
                    help="withdraw an ask whose session closed unanswered before the "
                         "turn ends, when its turn hold releases (opt-in)")
    ap.add_argument("--dv-join-winner", dest="dv_join_winner", action="store_true",
                    help="on the Diplomatic Victory resolution, vote A on the rival "
                         "predicted to take the +2 when our bank cannot outvote it (opt-in)")
    ap.add_argument("--wc-join-plurality", dest="wc_join_plurality", action="store_true",
                    help="on the Migration Treaty, World Ideology and Mercenary Companies "
                         "resolutions, vote with the block predicted to carry them (opt-in)")
    ap.add_argument("--wc-carry-tie", dest="wc_carry_tie", action="store_true",
                    help="a regular resolution our own target ties for the most votes buys "
                         "the one vote that carries it (opt-in)")
    ap.add_argument("--wc-carry-offered", dest="wc_carry_offered", action="store_true",
                    help="a regular resolution our vote would miss buys the fewest votes that "
                         "carry a target the ballot offers (opt-in)")
    ap.add_argument("--wc-join-competitions", dest="wc_join_competitions", action="store_true",
                    help="a Science, Culture or Religious seat votes itself into every scored "
                         "competition while the Diplomatic victory is on, and any other seat "
                         "into the Aid Requests (opt-in)")
    ap.add_argument("--wc-military-edge", dest="wc_military_edge", action="store_true",
                    help="in a two-major game, Military Advisory votes B on the rival's own "
                         "class (or A on ours) with the votes that carry it (opt-in)")
    ap.add_argument("--dv-claim-cast", dest="dv_claim_cast", action="store_true",
                    help="the Diplomatic Victory resolution claims option A on us with the "
                         "fewest votes the rivals' cast votes leave winning, when the bank "
                         "pays it (opt-in)")
    ap.add_argument("--dv-join-cast", dest="dv_join_cast", action="store_true",
                    help="the Diplomatic Victory resolution moves our vote onto the option "
                         "and target the rivals' cast votes already carry (opt-in)")
    ap.add_argument("--wc-join-cast", dest="wc_join_cast", action="store_true",
                    help="on every regular resolution, move our vote onto the option and "
                         "target the rivals' cast votes already carry (opt-in)")
    # Eligible wins finish the native movie regardless of this minimum.
    ap.add_argument("--end-game-seconds", type=float, default=10.0,
                    help="minimum end-of-game presentation time; wins normally finish "
                         "their movie, with a short hold for T9 wins excluded by Deity-only recording")
    ap.add_argument("--survey", action="store_true", default=True)
    ap.add_argument("--no-survey", dest="survey", action="store_false")
    ap.add_argument("--survey-enums", action="store_true",
                    help="dump every action enum this build defines (one-off)")
    ap.add_argument("--start-delay-frames", type=int, default=240)
    ap.add_argument("--tick-frames", type=int, default=12)
    ap.add_argument("--startup-timeout", type=float, default=420.0)
    ap.add_argument("--keep-game-options", action="store_true",
                    help="do not apply verification startup cuts and front-end "
                         "acknowledgements before launching (see "
                         "civ6_setup.VERIFICATION_OPTIONS)")
    ap.add_argument("--host-timeout", type=float, default=300.0)
    ap.add_argument("--load-wait", type=float, default=90.0)
    ap.add_argument("--load-save", default=None,
                    help="load this visible single-player save instead of creating a game")
    ap.add_argument("--attach-running", action="store_true", default=False,
                    help="attach the log relay and decision worker to an already "
                         "loaded saved game without launching, stopping, or using "
                         "screen capture")
    ap.add_argument("--attach-replay-turn", type=int, default=None,
                    help="opening turn of a loaded AutoSave to serve again once; "
                         "used only with --attach-running")
    ap.add_argument("--timeout", type=float, default=7200.0)
    ap.add_argument("--timeout-ceiling", type=float, default=None,
                    help="hard wall-clock bound, in seconds. Between --timeout "
                         "and this, a run that is still advancing and can "
                         "still REACH --max-turns at the rate it has managed "
                         "keeps going; one that cannot is stopped at --timeout "
                         "exactly as before. Defaults to 1.5x --timeout. Pass "
                         "the same value as --timeout to disable extensions.")
    ap.add_argument("--report-every", type=int, default=5)
    ap.add_argument("--lock-wait", type=float, default=0.0,
                    help="seconds to wait for another run to finish")
    ap.add_argument("--focus-every", type=float, default=15.0,
                    help="seconds between raising the game window (0 disables); "
                         "~/.civvis-shared-desktop also disables periodic raising "
                         "and placement live; setup/recovery may still use the GUI")
    ap.add_argument("--firaxis-self-play", dest="firaxis_self_play",
                    action="store_true", default=False,
                    help="one game with every seat played by the game's own AI, "
                         "timed: the lane's setup, our seat handed to the autoplay "
                         "manager on its first turn, no decider, no ladder row and "
                         "no ledger publish. The run's folder is under "
                         "~/civvis-civ6-runs/firaxis-selfplay/ and its tag starts "
                         f"with {FIRAXIS_SELF_PLAY_PREFIX!r}. The lane starts one "
                         "from ~/.civvis-firaxis-self-play-once "
                         "(tools/civ6_civvis_climb.py)")
    ap.add_argument("--ai-fix-seats", dest="ai_fix_seats", default=None, metavar="1,3,5",
                    help="with --firaxis-self-play: the computer seats that play "
                         "with CIVVIS AI fix, our Workshop mod, against the stock "
                         "AI in the others (tools/civ6_ai_fix_bench.py deals them)")
    ap.add_argument("--ai-fix-lineup", dest="ai_fix_lineup", default=None,
                    choices=modinstall.AI_FIX_LINEUPS,
                    help="with --ai-fix-seats: the mod's lineup (its setup option); "
                         "without this the game's default")
    ap.add_argument("--ai-fix-trial", dest="ai_fix_trial", action="store_true",
                    help="with --ai-fix-seats: those seats play this checkout's "
                         "build of the mod, before it is published")
    ap.add_argument("--ai-fix-levers", dest="ai_fix_levers", default=None, metavar="1=ac,2=,3=b",
                    help="with --firaxis-self-play: levers of the game's own AI each "
                         "computer seat holds (tools/civ6_ai_fix_screen.py deals them)")
    ap.add_argument("--ai-fix-rest", dest="ai_fix_rest", default=None,
                    choices=("stock", "published"),
                    help="with --ai-fix-trial: what the other computer seats play, "
                         "the stock AI (the default) or the build Steam keeps here")
    ap.add_argument("--firaxis-self-play-observe", dest="firaxis_self_play_observe",
                    choices=("seat", "none"), default="seat",
                    help="what a self-play game draws: our seat's view, as a lane "
                         "game does (seat), or nobody's, the cheapest (none)")
    ap.add_argument("--status", action="store_true")
    return ap


# The setup clock's instrumented steps (see SETUP_CLOCK): rebound in place,
# so every caller in this module times them, and inert while the clock is off.
for _setup_step in ("screenshot", "click_at", "focus_game", "_main_menu_point",
                    "_observed_label_point", "_intro_screen_visible",
                    "_setup_current_value", "_leader_intro_visible",
                    "dismiss_connection_issue", "wait_for_safe_screen_capture",
                    "place_game"):
    globals()[_setup_step] = _setup_timed(_setup_step, globals()[_setup_step])
for _setup_step in ("menu_rows", "submenu_rows"):
    if hasattr(vision, _setup_step):
        setattr(vision, _setup_step,
                _setup_timed("vision." + _setup_step, getattr(vision, _setup_step)))
del _setup_step


if __name__ == "__main__":
    sys.exit(main())
