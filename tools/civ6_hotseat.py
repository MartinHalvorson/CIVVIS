#!/usr/bin/env python3
"""Play real Civilization VI against CIVVIS's flagship: a hotseat game.

One command starts Civ VI on this Mac, sets up a Multiplayer -> Hot Seat game
and plays it: **you** play seat 0 ("Player 1", the host row), and CIVVIS's
flagship strategy ``jack`` (the deployment genome, `src/strategies.rs` ROSTER
row ``jack``) plays every other seat, each with its own decision worker. Those
seats are named "CIVVIS jack 1..N" in the game.

    tools/civ6_hotseat.py                      # 4 players, Tiny Pangaea, Online, Prince
    tools/civ6_hotseat.py --leader LEADER_SALADIN --difficulty DIFFICULTY_KING
    tools/civ6_hotseat.py --duel --agents holy --agent-cheat-level 4
    tools/civ6_hotseat.py --duel --name dev --leader LEADER_GILGAMESH   # 1v1, see below
    tools/civ6_hotseat.py --stop               # stop the automation, leave the game up
    tools/civ6_hotseat.py --stop --quit-game   # ...and close Civ VI (it saves every 10 turns)
    tools/civ6_hotseat.py --stop --quit-game --resign   # ...and give the game up (--name: recorded)
    tools/civ6_hotseat.py --resume             # load the newest hotseat save and play on
    tools/civ6_hotseat.py --attach             # pick a running hotseat game back up
    tools/civ6_hotseat.py --status

How a turn goes. Civ VI's hotseat plays the seats in order. It plays like
single player: from the moment you end your turn a cover hides the screen
("CIVVIS is taking its turn") until your next turn begins, and then your
hand-over "Start Turn" is pressed for you, the cover lifts, and you are on your
own map where you left it. Esc on the cover opens the game menu (save, load,
quit). While it is up the jack seats' sounds are silenced and the soundtrack
plays on (`--cover-sound silent` for no sound at all, `all` for everything),
and a bar on it shows about how long is left, from how long your recent waits
took (`--no-cover-timer` for none). On YOUR turn the terminal prints a banner (and macOS shows a
notification): nothing of ours clicks, types, moves the camera or closes a
screen until you end your turn. `--no-cover` shows the jack seats' turns as
they play; `--keep-handover` leaves Civ VI's hand-over screen for you to press.
On a jack seat's turn
the mod exports that seat's board, its worker (`tools/civ6_brain.py` ->
`civvis_orders`, the same chain as the live verification seat) decides, the
orders are issued in-game, and the turn ends. Every line of what happened is in
``~/civvis-civ6-runs/hotseat/<tag>/`` (``hotseat.log``, ``turns.jsonl``, one
directory per jack seat with its ``events.jsonl``/``brain.log``/``why.log``).

Stopping. ``--stop`` (or Ctrl-C in the harness's terminal) stops the decision
workers and the harness and leaves Civ VI and the control mod up: until a
worker is back, a jack seat's turn waits out the mod's order poll and then
plays on the mod's own fallback ladder, so save or ``--attach`` again soon.
``--stop --quit-game`` also closes Civ VI (when this harness started it) and
removes the mod; closing Civ VI yourself ends the harness the same way.

Saves and resuming. Civ VI autosaves, and the mod also saves ``<tag>-T<turn>``
every ``--save-every`` turns (Saves/Hotseat). ``--resume`` starts Civ VI and
loads the newest hotseat save, autosave or quicksave (``--resume PATH`` for a
particular one) through the Hot Seat page's Load Game, then plays on exactly
like a new game: the game the save is of, as the run that played it set it up
(its ``table.json``, or for an older run its ``config.json``): your name and
leader, the agent on each seat, the cover, the turn limit, when it began. A
flag given again wins (``--agents``, ``--name``, the cover's), except that the
table itself is the save's (players, map, speed, difficulty, your leader). A
person's bare ``--resume`` passes over a newer save a test made. ``--attach``
picks up a hotseat game that is still running with the mod (after ``--stop``
or a closed terminal).

A duel, under your name, for your Elo. ``--duel`` is one against one: two
players on a Duel map, the other seat played by the strongest roster agent.
``--agents strongest`` uses the matching measured Elo if available, otherwise
the general fit. A seat's agent is the live decider in that agent's victory lane, named "CIVVIS
<Handle>"). ``--agents holy,tourist`` names the agents seat by seat at any
table. ``--name dev`` puts your name on seat 0 (the hand-over screen and the
score board say it), and when the game ends with a victory or an elimination
it is put on the people's record on the ledger branch
(``tools/people_elo.py record``), which the site's ELO Rankings page rates you
from, among the agents: the moment the game is decided, not when Civ VI is
closed. A game you give up has no ending of the game's own: ``--stop --resign``
(with ``--quit-game`` to close Civ VI too) records it as CIVVIS's, and
``tools/people_elo.py record <run_dir> --winner civvis`` (or ``person``) says
who won one that was simply left. ``--hold-start`` sets the staging room up and leaves START GAME to you
(to pick Teams, which have no text to read).

Both sides, nobody at the Mac. ``--self-play`` seats a CIVVIS agent on every
seat (``--civvis-seats`` = ``--players``): ``--duel --self-play`` is the same
duel with the flagship in your seat and the strongest agent across the table
(``--agents jack,holy``, seat 0 first), played to its ending, the result in
``summary.json``, Civ VI closed after it. It is the rehearsal for the game you
play: the same setup, staging room, hand-over screen and saves. It takes no
``--name``: a game CIVVIS played is never put on the people's record.

Known limits: you are always seat 0 (the host row). Diplomacy between you and a
jack seat works the way hotseat diplomacy does (proposals wait for the other
seat's turn). The setup is driven through Civ VI's menus by screen reading, so
keep hands off the mouse for the minute it takes; the window may be moved
afterwards. Game modes are left as Civ VI shows them (the in-game seat record
says which are on).

Testing: ``--auto-human --turns N`` replaces you with a stub (the mod's own
fallback ladder playing seat 0) and stops after turn N with a per-seat report.
``--auto-human gated`` keeps seat 0 "the person" for the cover and the pressed
hand-over, so a person's game runs with nobody at the Mac; only the stub's own
announcements are closed for it, and its quiet turns ended, as nobody is there.

You set up the game (``--manual-lobby``). Nothing touches the screen: no
launch, click, keystroke, screenshot, OCR or window move, and none of the
modules that could are even loaded, so it needs no Screen Recording or
Accessibility permission, no Pillow, no Swift compiler and no ``cliclick``.

    tools/civ6_hotseat.py --manual-lobby

It installs the mod, prints what to do (start Civ VI -> Multiplayer -> Hot
Seat -> make every player CIVVIS should play Human, the first row is you ->
Start Game), and reads the game you made back from the game itself: every
Human row after yours is a CIVVIS seat (up to five), AI rows are Civ VI's own.
A stalled CIVVIS turn is reported here with what to do, never clicked.
``--stop`` leaves the game alone, and the mod is removed only when Civ VI is
not running. Installed and with no harness running, the mod does nothing: no
screen closed, nothing answered, ordered, re-defaulted or logged (see "The
person-facing install" in docs/CIV6_COMPUTER_CONTROL.md).
"""

from __future__ import annotations

import argparse
import codecs
import hashlib
import json
import math
import os
import random
import re
import shlex
import shutil
import signal
import sqlite3
import stat
import subprocess
import sys
import tempfile
import threading
import time
import io
from contextlib import closing, nullcontext, redirect_stdout
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE / "civ6_control"))
#: `--manual-lobby` is screen-free from the first import on: with this set
#: before `civ6_control` loads, every module that clicks, types, captures,
#: reads the screen or moves a window imports as a stand-in that refuses all
#: use, Pillow is never loaded, and the decision workers inherit the same
#: (`civ6_control/screen_free.py`).
SCREEN_FREE_FLAG = "--manual-lobby"
if SCREEN_FREE_FLAG in sys.argv[1:]:
    os.environ["CIVVIS_SCREEN_FREE"] = "1"
import civ6_env as env  # noqa: E402
import civ6_setup  # noqa: E402
import civ6_play as play  # noqa: E402
import computer_control  # noqa: E402
from hotseat_options import (  # noqa: E402
    AGENT_HANDLES, AGENT_LANES, CHEAT_PRESETS, CHEAT_RUNGS, COVER_SOUND, FAST_ANIMATIONS,
    FAST_ANIMATIONS_MAX, MAP_SIZE_PLAYERS, MAX_QUICK_PLAYERS, SPEED_TURNS, STRONGEST,
    TOP_CHEAT_LEVEL, WATCH_BUDGET, WATCH_LONG_TURN, WATCH_MIN_PACE, WATCH_PACE, build_parser,
    typed_options)
from hotseat_rating_profiles import ratings_for_setup  # noqa: E402
import lane_force  # noqa: E402
from civ6_control import gamelock, launcher, operator_presence, popup_clear, watch  # noqa: E402
from civ6_control import install as modinstall  # noqa: E402
from civ6_control import cpl, player_mods, rival_mods  # noqa: E402
from civ6_control import screen_free  # noqa: E402
from civ6_control import workshop  # noqa: E402
from civ6_control.orders import mod_path, reset_orders_db  # noqa: E402

RUN_ROOT = Path(os.environ.get("CIVVIS_HOTSEAT_RUNS", "")
                or Path.home() / "civvis-civ6-runs" / "hotseat")
#: The running harness, for `--stop`, `--status` and `--attach`.
CURRENT = RUN_ROOT / "current.json"
HUMAN_SEAT = 0
#: The flagship. `civvis_orders` plays the deployment genome when it is given no
#: `--strategy` (it refuses the flag outright: the league is retired, #2357), and
#: the deployment genome IS `jack` (`strategies.rs`: chassis Deployment, no genes).
STRATEGY = "jack"
#: Binaries tried in order when `--orders-bin` is not given: the verification
#: lane's current build of main, then its newest frozen snapshot, then this
#: checkout's release build. The chosen file is copied into the run directory so
#: a rebuild elsewhere cannot change the program mid-game.
VERIFICATION_BIN = (Path.home() / "civvis-verification-clean-runtime" / "target"
                    / "release" / "civvis_orders")
SNAPSHOTS = Path.home() / "civvis-civ6-runs" / "decider-snapshots"
CHECKOUT_BIN = HERE.parent / "target" / "release" / "civvis_orders"
#: Frozen by `tools/package_hotseat.py`, this file runs from a bundle that
#: ships its own decider; it is tried before everything above. Windows needs
#: the `.exe`: CreateProcess appends it to a name without one, so a frozen copy
#: named `civvis_orders` would not start.
FROZEN = bool(getattr(sys, "frozen", False))
ORDERS_NAME = "civvis_orders.exe" if os.name == "nt" else "civvis_orders"
BUNDLED_BIN = Path(getattr(sys, "_MEIPASS", HERE)) / ORDERS_NAME if FROZEN else None
#: How the bundle's one program is asked to be a decision worker
#: (`tools/civvis_hotseat_app.py`). The script's own name on purpose: the
#: stale-worker check and `gamelock` recognise a worker by it.
WORKER_COMMAND = "civ6_brain.py"


def utc() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


class Log:
    """Print and keep: the terminal is the operator's view, the file the record."""

    def __init__(self, path: Path | None = None):
        self.handle = path.open("a", buffering=1) if path else None

    def __call__(self, message: str) -> None:
        line = f"[{datetime.now():%H:%M:%S}] {message}"
        print(line, flush=True)
        if self.handle is not None:
            self.handle.write(line + "\n")


# --------------------------------------------------------------- the settings

#: The options files a hotseat launch may touch: only the front end's. A person
#: plays this game, so how it plays and looks is theirs -- historic-moment
#: animations, the autosave cadence and the shadow passes the verification seat
#: cuts all stay as they set them (before 2026-11-19 a hotseat run applied the
#: verification lane's whole table and left autosave at every fourth turn and
#: historic moments off afterwards). The intro video and the two one-time
#: front-end acknowledgements remain, because the setup reads the main menu
#: and those dialogs cover it.
PERSON_OPTIONS = {"AppOptions.txt": dict(civ6_setup.VERIFICATION_OPTIONS["AppOptions.txt"])}


def apply_person_options(log: Log) -> dict:
    """The front-end options a launch needs, applied while Civ VI is closed."""
    if env.game_pids():
        return {}
    try:
        applied = civ6_setup.apply_verification(env.user_dir(), PERSON_OPTIONS)
    except Exception as error:  # noqa: BLE001 - a cosmetic cut must never cost a launch
        log(f"could not apply the front-end options: {error}")
        return {}
    for name, changes in applied.items():
        for key, (old, new) in changes.items():
            if old is not None:
                log(f"options: {name} {key} {old} -> {new}")
    return applied


def civvis_slots_of(args) -> list[int] | None:
    """Explicit 0-indexed player numbers CIVVIS plays (`--civvis-slots`), in
    `--agents` order, or None for the default `0..N-1`."""
    slots = getattr(args, "civvis_slots", None)
    if slots is None:
        return None
    if isinstance(slots, str):
        parts = [part.strip() for part in slots.split(",") if part.strip()]
        return [int(part) for part in parts] if parts else None
    return [int(seat) for seat in slots] if slots else None


def jack_seats(players: int, civvis_seats: int | None = None, firaxis: int = 0,
               civvis_slots: list[int] | None = None) -> list[int]:
    """The seats CIVVIS plays. Unattended (`--civvis-seats N`, operator
    2026-11-21: "2 civvis agents and 4 deity ais"): seats 0..N-1 (or
    `--civvis-slots` in `--agents` order), no person at the Mac, and the rest
    of the table Firaxis AI. A person's table: every seat but theirs, except
    the last `firaxis` (`--firaxis-seats`, operator 2026-11-30: "me, 2 civvis
    strategies and 1 firaxis deity ai")."""
    if civvis_seats:
        if civvis_slots is not None:
            return list(civvis_slots)
        return list(range(civvis_seats))
    return [seat for seat in range(players - (firaxis or 0)) if seat != HUMAN_SEAT]


def seat_cheat_levels(args: argparse.Namespace, seats: list[int]) -> dict[str, int]:
    levels = getattr(args, "agent_cheat_level", None) or [0]
    if len(levels) == 1:
        levels = levels * len(seats)
    if len(levels) != len(seats):
        raise ValueError(f"--agent-cheat-level needs one level or {len(seats)} "
                         "levels in CIVVIS seat order (not human or Firaxis seats)")
    return {str(seat): level for seat, level in zip(seats, levels) if level > 0}


def cheat_ladder() -> dict:
    """Every level's rung by its key: the game's ladder and the two steps past
    Deity, the data the simulator plays by."""
    data = HERE.parent / "data"
    return {**json.loads((data / "difficulties.json").read_text()),
            **json.loads((data / "cheat_scale.json").read_text())}


def stock_cheat_level(difficulty: str) -> int:
    """The level Civ VI already gives its own AI at `difficulty`: the steps
    above Prince, 0 at Prince and below, 4 at Deity."""
    if difficulty not in play.LADDER:
        return 0
    return max(0, play.LADDER.index(difficulty) - play.LADDER.index("DIFFICULTY_PRINCE"))


def firaxis_rows(args: argparse.Namespace) -> list[int]:
    """The seats Civ VI's own AI plays: an unattended table's seats outside its
    CIVVIS seats (`--civvis-seats` / `--civvis-slots`), or a person's table's
    last `--firaxis-seats`."""
    civvis = getattr(args, "civvis_seats", None)
    if civvis:
        ours = set(jack_seats(args.players, civvis, 0, civvis_slots_of(args)))
        return [seat for seat in range(args.players) if seat not in ours]
    return list(range(args.players - firaxis_of(args), args.players))


def rival_difficulty(args: argparse.Namespace) -> str:
    """The Difficulty of the rows Civ VI's own AI plays: `--rival-difficulty`,
    or every row's (`--difficulty`)."""
    return getattr(args, "rival_difficulty", None) or getattr(args, "difficulty", None) or ""


def row_difficulties(args: argparse.Namespace) -> list[str]:
    """Each row's Difficulty, top to bottom: hotseat difficulty is per player."""
    rivals = set(firaxis_rows(args)) if getattr(args, "rival_difficulty", None) else set()
    return [rival_difficulty(args) if seat in rivals else args.difficulty
            for seat in range(args.players)]


def difficulty_words(args: argparse.Namespace) -> str:
    """The table's difficulty as a log line says it."""
    rows = row_difficulties(args)
    if len(set(rows)) == 1:
        return rows[0]
    return f"{args.difficulty} (Civ VI's own AI at {rival_difficulty(args)})"


def firaxis_cheat_levels(args: argparse.Namespace, rows: list[int] | None = None) -> dict[str, int]:
    """`--firaxis-cheat-level`: the level each Firaxis AI row is raised to, by
    seat. A row already plays at its Difficulty's own level (Deity is 4), so a
    level is only ever above that: 5 makes a Deity AI a Lv 9 AI."""
    levels = getattr(args, "firaxis_cheat_level", None) or [0]
    if not any(levels):
        return {}
    rows = firaxis_rows(args) if rows is None else rows
    if not rows:
        raise ValueError("--firaxis-cheat-level needs a row Civ VI's own AI plays "
                         "(--civvis-seats below --players, or --firaxis-seats)")
    if len(levels) == 1:
        levels = levels * len(rows)
    if len(levels) != len(rows):
        raise ValueError(f"--firaxis-cheat-level needs one level or {len(rows)} "
                         "levels in Firaxis row order")
    base = stock_cheat_level(rival_difficulty(args))
    low = sorted({level for level in levels if 0 < level <= base})
    if low:
        raise ValueError(f"--firaxis-cheat-level {low[0]}: Civ VI's own AI at {rival_difficulty(args)} "
                         f"already plays at level {base}; a Firaxis row can only be raised "
                         f"(use {base + 1}–{TOP_CHEAT_LEVEL}, or 0 to leave it)")
    return {str(seat): level for seat, level in zip(rows, levels) if level > 0}


def recorded_firaxis_cheat_levels(args: argparse.Namespace) -> dict[str, int]:
    """`firaxis_cheat_levels` for a table's record: a setting that no longer
    reads (a resumed table from an older run) must not cost the game its
    ending."""
    try:
        return firaxis_cheat_levels(args)
    except (ValueError, AttributeError, TypeError):
        return {}


def cheat_summary(level: int) -> str:
    """What `--agent-cheat-level` `level` gives a seat, read from the ladder the
    bonus SQL is tested against (data/difficulties.json and data/cheat_scale.json,
    HandicapSQLTest in tools/test_civ6_hotseat_handicap.py). A bundle without
    those files names the level only."""
    name = CHEAT_PRESETS[level] if 0 <= level < len(CHEAT_PRESETS) else f"level {level}"
    try:
        rung = cheat_ladder()[CHEAT_RUNGS[level]]
        pct, units = rung["ai_yield_pct"], rung["ai_bonus_units"]
        return (f"{name}: +{pct['science']}% Science, Culture and Faith, "
                f"+{pct['production']}% Production and Gold, +{rung['ai_xp_pct']}% unit XP, "
                f"{rung['ai_combat_strength']:+d} Combat Strength; {units.get('warrior', 0)} extra "
                f"Warriors, {units.get('builder', 0)} Builders and {units.get('settler', 0)} "
                "Settlers with its first cities")
    except (OSError, ValueError, KeyError, TypeError, IndexError):
        return name


def agent_seats(players: int, auto_human: bool, civvis_seats: int | None = None,
                firaxis: int = 0, civvis_slots: list[int] | None = None) -> list[int]:
    """Every seat with an agent context: the jack seats, and the test stub."""
    if civvis_seats:
        return jack_seats(players, civvis_seats, civvis_slots=civvis_slots)
    return jack_seats(players, firaxis=firaxis) + ([HUMAN_SEAT] if auto_human else [])


def firaxis_of(args) -> int:
    """`--firaxis-seats`: how many of a person's table's seats, the last ones,
    are Civ VI's own AI (0 on an unattended table, which says it by
    `--civvis-seats`)."""
    if getattr(args, "civvis_seats", None):
        return 0
    return int(getattr(args, "firaxis_seats", 0) or 0)


def human_slots(args) -> int | None:
    """How many staging-room rows are Human (`wanted_slots`): the unattended
    table's CIVVIS seats, the person's with theirs, or every row (`None`)."""
    civvis = getattr(args, "civvis_seats", None)
    if civvis:
        return civvis
    firaxis = firaxis_of(args)
    return int(args.players) - firaxis if firaxis else None


def wanted_human_slots(args) -> list[int] | int | None:
    """Staging-room rows that should be Human: explicit `--civvis-slots` when
    given on an unattended table, else the count from `human_slots`."""
    if getattr(args, "civvis_seats", None):
        slots = civvis_slots_of(args)
        if slots is not None:
            return sorted(slots)
    return human_slots(args)


#: A CIVVIS seat's order queue is given up after this many controller ticks
#: of one frame (`OrderQueueMaxTicks`: its remaining follow-ups refused as
#: `queue_stalled`, and the turn ends as it always does). The ladder's floor is
#: civ6_play's `--order-queue-max-ticks` 240, sized for nobody waiting; at the
#: 0.23-0.27 s a tick ran in tonight's games that is about a minute, and a
#: person sat that minute behind the cover: `confirm-deals-1210Z` seat 1 turn
#: 14, 64.4 s (`orders_queue` `waited: 241`, `why: stalled`). Every other one
#: of the 2,247 queues in the 51 hot seat games of 2026-11-27/28 settled within
#: the 30-tick per-order grace (`OrderQueueGraceTicks`, which bounds each single
#: wait): median 4 ticks, p99 15, nine at exactly 30. 45 is that grace plus one
#: p99 queue (15) for a follow-up issued after a leg that used all of it:
#: about 10-12 s at most, per frame.
HOTSEAT_ORDER_QUEUE_MAX_TICKS = 45
#: How long a CIVVIS seat waits for its decider's answer, in the mod's polls
#: (one every `OrdersPollTicks` 2 controller ticks: about 0.5 s; a self-play
#: turn's 10 polls took 5-6 s). civ6_play's are the ladder's: a replan frame's
#: answer 300 polls (`CombatFramePolls`, ~150 s, then the frame is given up and
#: the turn ends), the opening board's 600 before the newest earlier answer is
#: used (`OrdersWaitPolls`, ~300 s) and 1800 before the mod's own fallback plays
#: (`OrdersFallbackPolls`, ~15 min). In the hot seat games of 2026-11-27/28
#: every one of 3,546 boards was answered within 10 polls (median 1, p99 2), so
#: these spend their length only on a decider that is not answering: restarting
#: (the launcher's first retries come 1-8 s after it exits) or given up after
#: its 20 restarts, when the log tells the person "that seat plays the mod's
#: stand-in ladder" and, at 1800, it never did: the seat watch's 180 s
#: (`SeatLongTurnSeconds`) ended each of its turns with nothing played. Four
#: times the longest answer for a frame and for the earlier answer (~20 s), twice
#: that for the fallback (~40 s).
HOTSEAT_ANSWER_POLLS = {"CombatFramePolls": 40, "OrdersWaitPolls": 40, "OrdersFallbackPolls": 80}
#: In the bundle (`tools/package_hotseat.py`, "data" in its datas) the file is
#: under the unpacked program, not beside a checkout's `tools/`.
PUBLISHED_ELO = ((Path(getattr(sys, "_MEIPASS", HERE)) if FROZEN else HERE.parent)
                 / "data" / "strategy_elo.json")
#: A person's name as the game and the people's record take it (`--name`).
PERSON_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9 _.-]{0,23}")


def strongest_agent(published: Path = PUBLISHED_ELO) -> str:
    """The highest general Elo, or jack when there is no fit to read."""
    try:
        ratings = json.loads(published.read_text(encoding="utf-8"))["ratings"]
    except (OSError, ValueError, KeyError, TypeError):
        return STRATEGY
    return strongest_rated_agent(ratings) or STRATEGY


def strongest_rated_agent(ratings: dict) -> str | None:
    """Rank only agents the native decider can actually seat."""
    rated = {}
    if isinstance(ratings, dict):
        for agent in AGENT_LANES:
            try:
                elo = float(ratings[agent]["elo"])
            except (KeyError, TypeError, ValueError):
                continue
            if math.isfinite(elo):
                rated[agent] = elo
    return max(rated, key=rated.get) if rated else None


def strongest_for_game(args: argparse.Namespace) -> str:
    """Use the simulator's matching fit for a fresh, known native setup."""
    # The rating writer uses MapSize::for_players, Prince and no teams.
    # A manually configured or modified staging room is not that readback.
    players = getattr(args, "players", None)
    size = {2: "MAPSIZE_DUEL", 4: "MAPSIZE_TINY", 6: "MAPSIZE_SMALL"}.get(players)
    scripted = (
        size is not None and getattr(args, "map_size", None) == size
        and getattr(args, "difficulty", None) == "DIFFICULTY_PRINCE"
        and not any(getattr(args, flag, None) for flag in
                    ("manual_lobby", "hold_start", "attach", "resume", "play_flags",
                     "firaxis_seats", "auto_human"))
        and getattr(args, "civvis_seats", None) in (None, players)
    )
    if scripted:
        disabled = set(args.victories_off)
        names = {"VICTORY_TECHNOLOGY": "science", "VICTORY_CONQUEST": "domination"}
        profile = ratings_for_setup(
            PUBLISHED_ELO.parent,
            players=players,
            map_id=args.map.removesuffix(".lua").lower(),
            speed=args.speed.removeprefix("GAMESPEED_").lower(),
            turns=args.max_turns,
            victories={names.get(v, victory_switch_key(v)) for v in play.VICTORY_TYPES
                       if v not in disabled},
        )
        if agent := strongest_rated_agent(profile):
            return agent
    return strongest_agent()


def checkout_revision(checkout: Path = HERE.parent) -> str | None:
    """The revision this checkout is at: the harness's, and the decider's when
    it is this checkout's own build."""
    if FROZEN:
        bundle_info = Path(getattr(sys, "_MEIPASS", HERE)) / "bundle.json"
        try:
            rev = json.loads(bundle_info.read_text(encoding="utf-8")).get("revision")
            return str(rev)[:8] if rev else None
        except (OSError, ValueError):
            return None
    try:
        shown = subprocess.run(["git", "-C", str(checkout), "rev-parse", "--short=8", "HEAD"],
                               capture_output=True, text=True, check=False, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return None
    return shown.stdout.strip() or None if shown.returncode == 0 else None


def record_person_game(run_dir: Path, log, resigned: bool = False) -> None:
    """A named person's finished game goes on the people's record
    (`tools/people_elo.py record`), which the ELO Rankings page rates them
    from. In its own process: a push that fails must not take the harness's
    cleanup with it, and what it printed is in the log either way. `resigned`:
    the person gave the game up (`--stop --resign`), so it is CIVVIS's."""
    command = [sys.executable, str(HERE / "people_elo.py"), "record", str(run_dir)]
    if resigned:
        command += ["--winner", "civvis", "--victory", "resignation"]
    try:
        done = subprocess.run(command, capture_output=True, text=True, check=False, timeout=300)
    except (OSError, subprocess.SubprocessError) as error:
        log(f"the game was NOT put on the people's record: {error}")
        return
    for line in (done.stdout + done.stderr).strip().splitlines():
        log(f"[people] {line}")
    if done.returncode != 0:
        log(f"the game was NOT put on the people's record (exit {done.returncode}); "
            f"`{' '.join(['tools/people_elo.py', *command[2:]])}` tries again")


def record_hotseat_testing_game(run_dir: Path, log) -> None:
    """A finished unattended hotseat table goes on the automated hotseat
    testing record (`tools/hotseat_testing_ledger.py record`), which the
    website counts as Firaxis Hotseat Testing. In its own process so a
    failed push never blocks cleanup."""
    command = [sys.executable, str(HERE / "hotseat_testing_ledger.py"), "record", str(run_dir)]
    try:
        done = subprocess.run(command, capture_output=True, text=True, check=False, timeout=300)
    except (OSError, subprocess.SubprocessError) as error:
        log(f"the game was NOT put on the hotseat testing record: {error}")
        return
    for line in (done.stdout + done.stderr).strip().splitlines():
        log(f"[hotseat-testing] {line}")
    if done.returncode != 0:
        log(f"the game was NOT put on the hotseat testing record (exit {done.returncode}); "
            f"`{' '.join(['tools/hotseat_testing_ledger.py', *command[2:]])}` tries again")


def read_people_flags(args: argparse.Namespace) -> str | None:
    """`--name` checked and `--agents` read into roster agents, for a launched
    table and a `--manual-lobby` one alike; what is wrong, if anything. Before
    2026-11-28 `--manual-lobby` skipped both: its `--agents holy` named the
    seats `h`, `o`, `l`, `y` and its seats were recorded under no name check."""
    if args.name is not None and not PERSON_NAME.fullmatch(args.name):
        return ("--name: 1 to 24 letters, digits, spaces, . _ or -, starting with a "
                "letter or digit")
    if args.agents and isinstance(args.agents, str):
        agents = [a.strip().lower() for a in args.agents.split(",") if a.strip()]
        if STRONGEST in agents:
            strongest = strongest_for_game(args)
            agents = [strongest if a == STRONGEST else a for a in agents]
        bad = [a for a in agents if a not in AGENT_LANES]
        if bad:
            return f"--agents: {', '.join(bad)} not one of {', '.join(AGENT_LANES)}"
        args.agents = agents
    return None


def read_front_seats(args: argparse.Namespace) -> str | None:
    """`--front-seats` and `--quick-*` checked; what is wrong, if anything."""
    if getattr(args, "quick_game", False) and not getattr(args, "front_lobby", False):
        return "--quick-game is the front lobby pressing its two buttons: give --front-lobby too"
    quick_overrides = [flag for flag, attr in (
        ("--quick-leader", "quick_leader"),
        ("--quick-difficulty", "quick_difficulty"),
        ("--quick-speed", "quick_speed"),
        ("--quick-map", "quick_map"),
        ("--quick-map-size", "quick_map_size"),
        ("--quick-players", "quick_players"),
        ("--quick-seat-difficulties", "quick_seat_difficulties"),
    ) if getattr(args, attr, None) is not None]
    if quick_overrides and not getattr(args, "quick_game", False):
        return f"{', '.join(quick_overrides)} sets the quick game's table: give --quick-game too"
    leader = getattr(args, "quick_leader", None)
    if leader is not None:
        raw = str(leader).strip()
        if raw.lower() == play.RANDOM_LEADER or raw == "":
            args.quick_leader = None
        else:
            upper = raw.upper()
            if not re.fullmatch(r"LEADER_[A-Z0-9_]+", upper):
                return f"--quick-leader: {leader!r} must be 'random' or a LEADER_* type"
            args.quick_leader = upper
    map_script = getattr(args, "quick_map", None)
    if map_script is not None:
        raw = str(map_script).strip()
        if not re.fullmatch(r"[A-Za-z0-9_./-]+\.(?:lua|Civ6Map)", raw) or ".." in raw:
            return f"--quick-map: {map_script!r} must be a Civ VI map script filename"
        args.quick_map = raw
    quick_players = getattr(args, "quick_players", None)
    if quick_players is not None:
        if isinstance(quick_players, bool) or not isinstance(quick_players, int) or not (
                2 <= quick_players <= MAX_QUICK_PLAYERS):
            return f"--quick-players: must be an integer from 2 to {MAX_QUICK_PLAYERS}"
    seat_diffs_raw = getattr(args, "quick_seat_difficulties", None)
    if seat_diffs_raw is not None:
        parsed_diffs, err = parse_quick_seat_difficulties(seat_diffs_raw)
        if err is not None:
            return err
        args.quick_seat_difficulties = parsed_diffs
    given = getattr(args, "front_seats", None)
    if given is None or isinstance(given, list):
        return None
    if not getattr(args, "front_lobby", False):
        return "--front-seats chooses the rows --front-lobby seats: give --front-lobby too"
    try:
        seats = sorted({int(seat) for seat in str(given).replace(" ", "").split(",") if seat})
    except ValueError:
        seats = []
    if not seats or any(seat not in MANUAL_SEATS for seat in seats):
        return (f"--front-seats: seat numbers from {MANUAL_SEATS[0]} to {MANUAL_SEATS[-1]}, "
                "comma separated, at least one")
    args.front_seats = seats
    return None


def person_name(args: argparse.Namespace) -> str | None:
    """The person at seat 0, when the table has one and `--name` named them."""
    if getattr(args, "civvis_seats", None) or getattr(args, "auto_human", None):
        return None
    return getattr(args, "name", None) or None


def seat_agents(args: argparse.Namespace, seats: list[int]) -> dict[int, str]:
    """Seat -> roster agent: `--agents` in seat order, else jack everywhere."""
    agents = list(getattr(args, "agents", None) or [])
    return {seat: (agents[i] if i < len(agents) else "jack") for i, seat in enumerate(seats)}


def seat_lanes(args: argparse.Namespace, seats: list[int]) -> dict[int, str]:
    """Seat -> victory lane its decider plays: the agent's own when `--agents`
    names one, else `--victory`."""
    if not getattr(args, "agents", None):
        return {seat: args.victory for seat in seats}
    return {seat: AGENT_LANES[agent] for seat, agent in seat_agents(args, seats).items()}


def seat_name(index: int, agent: str | None = None) -> str:
    if agent:
        return f"CIVVIS {AGENT_HANDLES.get(agent, agent)}"
    return f"CIVVIS jack {index}"


def victory_switch_key(victory: str) -> str:
    """`VICTORY_DIPLOMATIC` -> `diplomatic`, the key of the seat event's
    `victories` table (CivvisControlAgent.lua, `Game.IsVictoryEnabled`)."""
    return victory.removeprefix("VICTORY_").lower()


def default_max_turns(speed: str) -> int:
    return SPEED_TURNS.get(speed, 500)


def orders_db_path_error(path: Path | str, *, windows: bool | None = None) -> str | None:
    """Return an explicit warning/error when `path` cannot survive the mod's
    SQLite `ATTACH DATABASE '...'` path handling, or None when it is safe.

    Spaces (e.g. `C:\\Temp\\civvis runs`) are safe because the mod quotes the
    path in single quotes and converts Windows backslashes to forward slashes.
    Apostrophes (`'`) are stripped by `sqlSafe` in `CivvisControlAgent.lua` and
    must be rejected with clear `CIVVIS_HOTSEAT_RUNS` guidance.
    """
    on_win = (os.name == "nt") if windows is None else windows
    raw = str(path)
    normalized = mod_path(path, windows=on_win)
    example = r"C:\Temp\civvis-runs" if on_win else "~/civvis-runs"
    if "'" in raw:
        return (f"{raw} contains an apostrophe ('), which Civ VI's SQLite ATTACH "
                f"strips from the path: set CIVVIS_HOTSEAT_RUNS to a path without "
                f"apostrophes (for example {example})")
    if "\\" in normalized:
        return (f"{raw} contains a backslash (\\), which Civ VI's SQLite ATTACH "
                f"strips from the path: set CIVVIS_HOTSEAT_RUNS to a plain path "
                f"(for example {example})")
    return None


def shipped_mod_genes(args: argparse.Namespace, settings: argparse.Namespace) -> list[str]:
    """Switch on, in `settings`, the mod keys of the genes the live seats'
    decider ships in its deployment genome; return those genes.

    A mod-key gene (`civ6_play.MOD_KEY_GENES`: the agent reads it, the decider
    does not) acts only through its key. The keys were read from the `--with`
    list alone, and a gene the deployment genome ships is never on that list
    (`civvis_orders` refuses it), so the decider played it and the mod did
    not. The ladder asks the decider since 2026-12-12
    (`civ6_play.apply_shipped_mod_genes`); the hotseat table did not. Hotseat
    rhai5-match-20261217T100113Z (three CIVVIS seats against three RHAI v5.2
    rivals, Prince): its decider ships `culture-and-religion-race-the-congress`,
    and the mod ran with `LaneCongressRacer` false. HolyRoller, the Religious
    seat, skipped the World Games, the Climate Accords and every Aid Request
    as `not_this_lane`, banked 584 Favor by turn 220, and stood on 19 of 20
    Diplomatic Victory points when the Ottomans won on Technology at turn 236.

    Asked of the frozen decider `live_genome` armed (`args.decider_binary`),
    in a live genome only: `--genome stock` arms no live key, and a table with
    no decider asks nothing."""
    binary = getattr(args, "decider_binary", None)
    if getattr(args, "genome", None) != "live" or binary is None:
        return []
    settings.civvis_bin = str(binary)
    return play.apply_shipped_mod_genes(settings)


def hotseat_config(args: argparse.Namespace, run_dir: Path, orders_db: Path) -> dict:
    """The mod's settings: the live seat's own, re-pointed at a hotseat game.

    Built from `civ6_play`'s parser defaults so every jack seat plays with the
    exact controller settings the verification seat uses; only what hotseat
    changes is overridden below.
    """
    flags = ["--tag", args.tag, "--difficulty", args.difficulty,
             "--map", args.map, "--map-size", args.map_size, "--speed", args.speed,
             "--max-turns", str(args.max_turns), "--civvis-decides",
             "--civvis-victory", args.victory, "--orders-db", mod_path(orders_db)]
    if args.leader:
        flags += ["--leader", args.leader]
    # `--play-flags`: civ6_play switches every jack seat plays with (Tournament 6
    # passes the policy arms with a measured gain, e.g. --dv-join-winner).
    flags += shlex.split(getattr(args, "play_flags", None) or "")
    # The live ladder's decider genes (`live_genome`): through `--civvis-with`,
    # as the ladder hands them to civ6_play, so the mod keys some of them
    # switch on (`CultureAllies`, `ScienceCongressRacer`, ...) follow them
    # exactly as they do there (`civ6_play.build_config`).
    every = list(getattr(args, "treatments", None) or [])
    for tag in every:
        flags += ["--civvis-with", tag]
    # A lane's genes (`lane_genome`) too: the mod's keys are one set for the
    # game, and a gene's key acts only for the seats whose decider plays it.
    lanes = getattr(args, "lane_treatments", None) or {}
    for tag in dict.fromkeys(tag for tags in lanes.values() for tag in tags if tag not in every):
        flags += ["--civvis-with", tag]
    settings = play.build_parser().parse_args(flags)
    # ...and the mod keys of the genes the decider's deployment genome ships,
    # which no `--civvis-with` names (`shipped_mod_genes`).
    shipped_mod_genes(args, settings)
    if getattr(args, "genome", None) == "live":
        # ...and the mod arms the ladder's tree lists (`deploy/live-mod-arms.txt`,
        # `civ6_play.apply_tree_mod_arms`: the release of a stalled move, the
        # 20 ms orders peek). A debug timescale it lists is set aside below
        # with the ladder's other timescales: the game is a person's.
        with redirect_stdout(io.StringIO()):
            play.apply_tree_mod_arms(settings, MOD_ARMS_FILE)
    if not args.leader:
        settings.leader = None
    # `--victories-off`: civ6_play takes this list from the host policy
    # (`CIVVIS_VICTORIES_OFF`), which a hotseat table does not read; the table
    # names its own, and `Monitor` reads the started game's switches back.
    settings.victories_off = list(getattr(args, "victories_off", None) or [])
    # `--rival-mods`: the AI mods the Firaxis AI seats play with, as civ6_play
    # takes them (`build_config` writes `RivalMods`, and the installer puts a
    # copy of each beside the mod with `EnabledByDefault`). A mod is in the
    # whole game, so it is every Firaxis AI seat's; the CIVVIS seats play by
    # their own deciders whatever the database says.
    settings.rival_mods = list(getattr(args, "rival_mods", None) or [])
    config = play.build_config(settings)
    if getattr(args, "league", None):
        config["League"] = args.league
    civvis_seats = getattr(args, "civvis_seats", None)
    slots = civvis_slots_of(args) if civvis_seats else None
    seats = jack_seats(args.players, civvis_seats, firaxis_of(args), slots)
    # A person plays seat 0 (or `--auto-human gated` stands in for them): their
    # game plays like single player unless they ask otherwise.
    person = not civvis_seats and args.auto_human != "stub"
    config.update({
        "Hotseat": True,
        "HotseatSeats": sorted(seats),
        **({"HotseatCivvisSlots": list(seats)} if slots is not None else {}),
        # `--auto-human gated` keeps seat 0 the operator's in every gate, with
        # the stub playing it once its hand-over is pressed: the operator path,
        # testable without a person. Unattended, no seat is a person's.
        "HotseatHumanSeats": ([] if civvis_seats or args.auto_human == "stub" else [HUMAN_SEAT]),
        "HotseatStubSeats": [HUMAN_SEAT] if args.auto_human and not civvis_seats else [],
        "HotseatNames": {str(seat): seat_name(i, getattr(args, "agents", None) and agent)
                         for i, (seat, agent) in enumerate(seat_agents(args, seats).items(), 1)},
        "HotseatSeatAgents": ({str(k): v for k, v in seat_agents(args, seats).items()}
                              if getattr(args, "agents", None) else {}),
        # Each seat's own lane, for its context in the mod (`hotseat_seat_config`):
        # the lane its decision worker is started with (`seat_lanes`).
        "HotseatSeatLanes": ({str(k): v for k, v in seat_lanes(args, seats).items()}
                             if getattr(args, "agents", None) else {}),
        # `--name`: the hand-over screen names the person's seat with it.
        "HotseatPersonName": person_name(args) or "",
        "HotseatPlayers": args.players,
        "HotseatSaveEvery": args.save_every,
        "HotseatSaveName": args.tag,
        # `--series N --game M`: which game this is, in Civ VI's top bar
        # (`install.series_title`).
        **({"HotseatSeriesGame": [args.series, args.game]} if getattr(args, "series", None) else {}),
        # The cover over every turn that is not the person's
        # (CivvisHotseatCover.lua), and their hand-over pressed for them
        # (CivvisControlAutoClose.lua, `CivvisHotseatScreen.autoStart`).
        "HotseatCover": person and not getattr(args, "no_cover", False),
        "HotseatAutoStart": person and not getattr(args, "keep_handover", False),
        # Diagnostic: CIVVIS-turn screens keep their shipped queueing under the
        # cover (CivvisControlAutoClose.lua, `CivvisCoverQueue`).
        "HotseatCoverQueue": person and not getattr(args, "no_cover_queue", False),
        # What is heard through the cover (`--cover-sound`): `music` silences a
        # jack seat's units, fights, chimes and voices and lets the soundtrack
        # play on, `silent` turns everything down, `all` leaves the sound alone.
        # And the wait bar with its time left (`--no-cover-timer`). Both are the
        # cover's own: without it there is nothing to quiet or to wait behind.
        "HotseatCoverSound": (getattr(args, "cover_sound", None) or COVER_SOUND
                              if person and not getattr(args, "no_cover", False) else "all"),
        "HotseatCoverTimer": (person and not getattr(args, "no_cover", False)
                              and not getattr(args, "no_cover_timer", False)),
        # `--fast-turns` (off unless asked; tests only so far): a covered
        # hand-over is pressed on its first frame and landed orders are peeked
        # every 20 ms (CivvisControlAutoClose.lua `firstPause`, the Heartbeat's
        # peek, the agent's `CivvisQueue.peekSeconds`).
        "HotseatFastTurns": bool(getattr(args, "fast_turns", False)),
        # A stalled order queue holds a CIVVIS seat's turn for 45 ticks, not
        # the ladder's 240 (`HOTSEAT_ORDER_QUEUE_MAX_TICKS`).
        "OrderQueueMaxTicks": HOTSEAT_ORDER_QUEUE_MAX_TICKS,
        # A decider that does not answer holds a seat ~20 s, then its earlier
        # answer or the mod's fallback plays (`HOTSEAT_ANSWER_POLLS`).
        **HOTSEAT_ANSWER_POLLS,
        # The see-through wait (on by default; `--no-see-through` for the dark
        # cover): the cover is drawn see-through, the person keeps their own
        # map and fog and can move it while the other seats play
        # (CivvisHotseatCover.lua, "see-through"). Owner 2026-12-03: "default
        # for playing against civvis should be me being able to see my map
        # during the opps turns". The cover's own: without it there is nothing
        # to see through. `see_through` is None unless a flag names it.
        "HotseatSeeThrough": bool(person and not getattr(args, "no_cover", False)
                                  and getattr(args, "see_through", None) is not False),
        # The operator's seat's difficulty, and every jack seat's: hotseat
        # difficulty is per player (the staging room's Difficulty column).
        "PlayerDifficulty": args.difficulty,
        # The rows Civ VI's own AI plays, where theirs differs (`--rival-difficulty`).
        "HotseatRivalDifficulty": getattr(args, "rival_difficulty", None),
        "Leader": args.leader,
        "HumanPlayers": human_slots(args) or args.players,
        # Nothing that changes how the game runs for the person at it: no debug
        # timescale, no VSync A/B, no camera (the map view stands down itself).
        "DebugTimeScale": None,
        "DebugTimeScaleAB": None,
        "VSyncABTurns": None,
    })
    cheat_levels = seat_cheat_levels(args, seats)
    if cheat_levels:
        config["HotseatAgentCheatLevels"] = cheat_levels
        config["HotseatAgentCheatNewGame"] = not getattr(args, "resume_save", None)
    # `--firaxis-cheat-level`: the rows Civ VI's own AI plays, raised past the
    # level their Difficulty already gives them (the script reads that from
    # the game; ours is its fallback).
    raised = firaxis_cheat_levels(args)
    if raised:
        config["HotseatFiraxisCheatLevels"] = raised
        config["HotseatFiraxisBaseLevel"] = stock_cheat_level(rival_difficulty(args))
        config["HotseatAgentCheatNewGame"] = not getattr(args, "resume_save", None)
    # `--fast-animations` (off unless asked; tests only so far): the CIVVIS
    # seats' turns under the cover at the console's `timescale N`, every
    # person's turn at 1 (CivvisControlAgent.lua `CivvisClock.fastApply` and
    # its resets; the cover and the HUD guard it). Only over a person's covered
    # seat, and set only when asked, so every other install is as it was.
    fast = getattr(args, "fast_animations", None)
    if fast and config["HotseatCover"]:
        config.update({
            "HotseatFastAnimations": float(fast),
            # `--fast-animations-rollover`: through the game's own processing
            # after the last CIVVIS seat too, until the person's turn begins.
            "HotseatFastRollover": bool(getattr(args, "fast_animations_rollover", False)),
        })
    # `--watch` (off unless asked): every CIVVIS seat's turn is played one
    # action at a time and shown from that seat's own view, each action named
    # (CivvisWatch.lua; `CivvisPace` in CivvisControlAgent.lua). So nothing
    # hides it or hurries it: no cover, no wait bar, no faster animations, no
    # see-through, and the person's own hand-over still pressed for them.
    # Read by the installer (`install.hotseat_watch_wanted`) and every seat's agent.
    pace = getattr(args, "watch", None)
    if pace:
        config.update({
            "HotseatWatch": True,
            "HotseatWatchPace": float(pace),
            "HotseatWatchBudget": WATCH_BUDGET,
            "HotseatWatchMinPace": WATCH_MIN_PACE,
            "HotseatWatchRound": not getattr(args, "no_watch_round", False),
            # One CIVVIS window on screen, the list of the turn so far.
            "HotseatWatchOneWindow": not getattr(args, "watch_all_panels", False),
            "HotseatCover": False,
            "HotseatCoverTimer": False,
            "HotseatCoverSound": "all",
            "HotseatSeeThrough": False,
            "SeatLongTurnSeconds": WATCH_LONG_TURN,
        })
        config.pop("HotseatFastAnimations", None)
        config.pop("HotseatFastRollover", None)
    if getattr(args, "free_for_all", False):
        # Keep the controller list for turn routing. No CIVVIS civilization is
        # protected in the host or marked as a fellow seat on the board.
        config.update({
            "HotseatFreeForAll": True,
            "HotseatSeatsNeverWar": False,
            "HotseatFellowSeats": False,
            "HotseatSpiesSpareSeats": False,
            "HotseatSparesSeatFaith": False,
            "HotseatBuysSeatFaith": False,
        })
    # `--person-board` (off unless asked): the person's own board, for a mirror
    # of the game as their seat sees it (CivvisPersonBoard.lua). Read by the
    # installer (`install.hotseat_person_board_wanted`) and by that script.
    if getattr(args, "person_board", False) and config["HotseatHumanSeats"]:
        config["HotseatPersonBoard"] = True
    if args.auto_human:
        config["HotseatNames"][str(HUMAN_SEAT)] = "Test stub"
        # `--stand-in-deal` / `--stand-in-deal-hold`: the check games' deals
        # from and to the stand-in (CivvisControlAgent.lua
        # `CivvisTrade.standInDeals`, `standInHolds`). Test tables only.
        deals = stand_in_deals(str(getattr(args, "stand_in_deal", None) or "").split())
        if deals:
            config["StandInDeals"] = deals
        hold = getattr(args, "stand_in_deal_hold", None)
        if hold:
            config["StandInDealHoldSeconds"] = float(hold)
        if getattr(args, "stand_in_deal_answer", None):
            config["StandInDealAnswer"] = args.stand_in_deal_answer
        if getattr(args, "stand_in_deal_activate", False):
            config["StandInDealActivate"] = True
    return config


#: One `--stand-in-deal` deal, TURN:SEAT:VERB: the `deal` order grammar's verb
#: (`PROPOSE;give=GOLD=40;get=`); SEAT `*` is any CIVVIS seat. The flag takes
#: several, space-separated, in one argument (an `append` flag would not survive
#: `typed_options`, which `--resume` reads the command line with).
STAND_IN_DEAL = re.compile(r"^(\d+):(\d+|\*):((?:PROPOSE|WITHDRAW)(?:;(?:give|get)=[A-Z0-9_=@#,]*)*)$")


def stand_in_deals(specs: list[str]) -> list[dict]:
    """`--stand-in-deal` specs as the mod's `StandInDeals` rows
    (`{turn, to, verb}`), in the order given. A spec that does not read raises
    ValueError naming it."""
    rows = []
    for spec in specs:
        match = STAND_IN_DEAL.match(spec.strip())
        if not match:
            raise ValueError(f"--stand-in-deal {spec!r}: expected TURN:SEAT:VERB, e.g. "
                             "8:3:PROPOSE;give=GOLD=40;get=")
        # `*`: the lowest CIVVIS seat the stand-in may ask then (-1 to the mod).
        rows.append({"turn": int(match[1]), "to": -1 if match[2] == "*" else int(match[2]),
                     "verb": match[3]})
    return rows


def fast_animations_note(args: argparse.Namespace, config: dict) -> str | None:
    """What the log says about `--fast-animations`, when it was asked for."""
    if getattr(args, "fast_animations", None) is None:
        return None
    if not config.get("HotseatFastAnimations"):
        return ("--fast-animations needs the cover over your own seat (not with --no-cover, "
                "--auto-human stub or an unattended table): off for this game")
    rollover = (", and through the game's own turn processing after them"
                if config.get("HotseatFastRollover") else "")
    return (f"fast animations: the CIVVIS seats' turns under the cover run at timescale "
            f"{config['HotseatFastAnimations']:g}{rollover}; your own turn at 1 (tests only so far)")


def see_through_note(args: argparse.Namespace, config: dict) -> str | None:
    """What the log says about the see-through wait: that it is on (the
    default in a person's covered game), or that a `--see-through` asked for
    by name cannot be. Nothing when it is off by default or by
    `--no-see-through`."""
    if not config.get("HotseatSeeThrough"):
        if getattr(args, "see_through", None) is not True:
            return None
        return ("--see-through needs the cover over your own seat (not with --no-cover, "
                "--auto-human stub or an unattended table): off for this game")
    return ("see-through wait: while the CIVVIS seats play you keep your own map and fog "
            "(wheel, drag and arrow keys move it); their screens and the game's panels are "
            "hidden until your turn")


def keep_display_awake(args: argparse.Namespace, log) -> bool:
    """`--watch`: the CIVVIS turns are watched hands-off, so the display must
    not sleep under them (macOS `caffeinate -d -i`, held until this harness
    exits). Anything else, and any other system, is left as it was."""
    if getattr(args, "watch", None) is None or sys.platform != "darwin":
        return False
    tool = shutil.which("caffeinate")
    if tool is None:
        return False
    try:
        subprocess.Popen([tool, "-d", "-i", "-w", str(os.getpid())], stdin=subprocess.DEVNULL,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    except OSError as error:
        log(f"--watch: could not keep the display awake ({error}); it sleeps on the Mac's own setting")
        return False
    log("--watch: the display is kept awake while this table runs (caffeinate -d -i)")
    return True


def person_board_note(args: argparse.Namespace, config: dict, run_dir: Path | None = None) -> str | None:
    """What the log says about `--person-board`, when it was asked for."""
    if not getattr(args, "person_board", False):
        return None
    if not modinstall.hotseat_person_board_wanted(config):
        return ("--person-board needs a game you play at a table this harness sets up (not "
                "--self-play, a test stub or --manual-lobby): off for this game")
    where = ", ".join(str((run_dir or Path()) / modinstall.hotseat_person_tag(config.get("RunTag"), seat))
                      for seat in config["HotseatHumanSeats"])
    return ("person board: your own seat's board is written for a mirror (the map you have "
            f"revealed, your cities and units, what is in your sight): {where}")


def person_board_bridges(config: dict, run_dir: Path) -> list:
    """One relay per person's own board (`--person-board`): its records go to
    `<run>/<tag>-own<seat>/events.jsonl`, where a mirror reads them."""
    if not modinstall.hotseat_person_board_wanted(config):
        return []
    tags = [modinstall.hotseat_person_tag(config.get("RunTag"), seat)
            for seat in config["HotseatHumanSeats"]]
    return [watch.EventLogBridge(Path(run_dir) / tag, tag=tag) for tag in tags]


def watch_note(args: argparse.Namespace, config: dict) -> str | None:
    """What the log says about `--watch`, when it was asked for."""
    if not getattr(args, "watch", None):
        return None
    if config.get("RequireHarness"):
        return ("--watch needs a table this harness sets up (not --manual-lobby, whose "
                "install a person keeps): off for this game")
    dropped = [flag for flag, on in (("--fast-animations", getattr(args, "fast_animations", None)),
                                      ("--see-through", getattr(args, "see_through", None) is True))
               if on]
    extra = f" ({', '.join(dropped)} set aside: they hurry or hide those turns)" if dropped else ""
    return (f"watch: every CIVVIS seat's turn is played one action at a time, about "
            f"{config['HotseatWatchPace']:g} s each (a seat's turn kept near "
            f"{config['HotseatWatchBudget']:g} s), from that seat's own view, the camera on "
            f"each action and every action named"
            + (" in one CIVVIS window" if config.get("HotseatWatchOneWindow") else
               "; policy changes show what was swapped"
               + ("; each round ends with every seat's turn side by side"
                  if config.get("HotseatWatchRound") else "")) + extra)


# --------------------------------------------------------------- the decider

def resolve_orders_bin(requested: str | None) -> Path | None:
    if requested:
        path = Path(requested).expanduser()
        return path if path.is_file() else None
    candidates = ([BUNDLED_BIN] if BUNDLED_BIN else []) + [VERIFICATION_BIN]
    if SNAPSHOTS.is_dir():
        candidates += sorted(SNAPSHOTS.glob("*/civvis_orders"),
                             key=lambda p: p.stat().st_mtime, reverse=True)
    candidates.append(CHECKOUT_BIN)
    for path in candidates:
        if path.is_file() and os.access(path, os.X_OK):
            return path
    return None


def engine_blocked(binary: Path, run=None) -> str | None:
    """Why this computer does not run the decider, for a person; None when it does.

    macOS and Windows can refuse a downloaded program, or kill it as it starts. The
    harness went on without one: every CIVVIS seat then waited for an answer on every
    turn and played on the mod's few own rules, and nothing said so. Started with no
    arguments the decider prints its usage and exits (4 ms). A slow start is no
    refusal, and neither is an exit code of its own.

    ⚠ The window shows the last line, and reads "permission denied" and its like as
    Civ VI's folder being locked (`civvis_play_app.failure_kind`): not in these words.
    """
    extra = {"creationflags": subprocess.CREATE_NO_WINDOW} if os.name == "nt" else {}
    try:
        code = (run or subprocess.run)([str(binary)], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                       stderr=subprocess.DEVNULL, timeout=WARM_TIMEOUT_S, **extra).returncode
    except subprocess.TimeoutExpired:
        return None
    except OSError as error:
        why = f"error {getattr(error, 'winerror', None) or error.errno}"
    else:
        # Killed by a signal, or a Windows status like 0xC0000022.
        if 0 <= code < 0xC0000000:
            return None
        why = f"stopped at once, signal {-code}" if code < 0 else f"stopped at once, 0x{code:08X}"
    if sys.platform == "darwin":
        ask = ("Open System Settings, Privacy & Security, and allow CIVVIS there if it is listed. "
               "If not, download CIVVIS again.")
    elif os.name == "nt":
        ask = ("Open Windows Security, Virus & threat protection, Protection history, and allow "
               f"{binary.name} there if it is listed. If not, download CIVVIS again.")
    else:
        ask = f"Try it by hand: {binary}"
    return f"This computer did not run {binary.name}, the program that decides CIVVIS's moves ({why}). {ask}"


#: Seconds a warm-up launch (`warm_binary`) may take before it is given up.
WARM_TIMEOUT_S = 120.0


def warm_binary(binary: Path) -> threading.Thread | None:
    """Start a just-copied decider once with nothing to do, off this thread.

    ★ A NEW COPY'S FIRST START IS SLOW ON WINDOWS. The system scans a file it
    has not run before, and the frozen copy is new in every run: its first
    decision took 25.2, 4.0 and 13.0 s where the bundled original took 0.75 s
    (x86-64 decider under emulation on a Snapdragon X laptop with a busy disk,
    2026-12-05). The workers start their deciders at the first board, so that
    wait was the person's, on the first CIVVIS seat's first turn. Started here
    with no arguments the decider prints its usage and exits, while Civ VI is
    still loading, and the first real decision then took 1.23, 0.90 and 0.88 s.

    ⚠ The start itself waits for the scan: `CreateProcess` returned after 14.6
    and 5.7 s for two new copies. On the harness's own thread that would only
    move the wait to its start, before it tells the person to start the game,
    so a thread of its own makes the launch: `freeze_binary` then returned
    after its copy (0.34 and 0.98 s), the warm-up ended behind it (14.6 and
    6.7 s), and the first real decision took 1.28 and 1.34 s. Windows only:
    it is what was measured, and macOS runs as before.
    """
    if os.name != "nt":
        return None

    def launch() -> None:
        try:
            subprocess.run([str(binary)], stdin=subprocess.DEVNULL,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                           creationflags=subprocess.CREATE_NO_WINDOW, timeout=WARM_TIMEOUT_S)
        except (OSError, subprocess.SubprocessError):
            pass  # only a head start: the worker's own start still works

    thread = threading.Thread(target=launch, name="decider-warm-up", daemon=True)
    thread.start()
    return thread


def freeze_binary(source: Path, run_dir: Path) -> Path:
    target = run_dir / ORDERS_NAME
    linked = False
    if target.resolve() != source.resolve():
        # In a frozen bundle `BUNDLED_BIN` is immutable: hard-linking avoids
        # copying ~34 MB and triggering a fresh OS/antivirus scan on every run.
        # If hard-linking fails (e.g., cross-volume / App Translocation), use
        # the immutable bundled binary directly rather than copying 34 MB.
        if FROZEN and BUNDLED_BIN is not None and source.resolve() == BUNDLED_BIN.resolve():
            try:
                if target.exists() or target.is_symlink():
                    target.unlink()
                os.link(source, target)
                linked = True
            except OSError:
                linked = False
        if not linked:
            shutil.copy2(source, target)
            warm_binary(target)
    provenance = {"source": str(source), "frozen": str(target), "linked": linked, "utc": utc()}
    snapshot = source.with_name(source.name + ".provenance.json")
    if snapshot.is_file():
        try:
            provenance["snapshot"] = json.loads(snapshot.read_text())
        except ValueError:
            pass
    # Beside the copy under the copy's name, where `civ6_brain.binary_provenance` looks.
    (run_dir / f"{ORDERS_NAME}.provenance.json").write_text(json.dumps(provenance, indent=2))
    return target


# ----------------------------------------------------------- the live genome
#
# The live ladder does not play the bare deployment genome: its supervisor
# arms the decider with `deploy/live-force-on.txt` (`--with`, each tag) and the
# mod with `deploy/live-mod-arms.txt`. Before 2026-11-28 a hotseat seat got
# neither. In the live six-player game every seat's brain.log said
# `forced=none` and every why.log the same stock genes on all five seats; 182
# of the list's 285 tags were off, `recon-replacement` among them (no seat ever
# built a Scout and by turn 16 none had seen a rival city), and a stalled move
# held seat 3 for 7.9 s of the person's wait on turn 15 that the ladder's
# `stalled-operation-release` answers at once. `--genome stock` plays the bare
# genome, as before, for comparison.

#: The live list, in the order the ladder's supervisor resolves it
#: (`tools/ops/civvis-game-supervisor.sh`, `resolve_forced_arm`): the
#: `CIVVIS_WITH` environment, else the file `CIVVIS_WITH_FILE` names (an empty
#: one is the stock genome), else this host's `~/.civvis-live-force-on` while
#: it is not empty, else the checkout's own `deploy/live-force-on.txt`.
#: Where both live lists are: the checkout's `deploy/`, or in the frozen bundle
#: its own copy (`tools/package_hotseat.py` ships them under `_internal/deploy/`
#: from the revision its decider is built from), as `BUNDLED_BIN` is its own
#: decider. Before 2026-11-28 a bundle shipped neither: its log said "no live
#: list in this install", and its seats played the bare genome with no mod arms.
DEPLOY_DIR = (Path(getattr(sys, "_MEIPASS", HERE)) / "deploy" if FROZEN
              else HERE.parent / "deploy")
LIVE_FORCE_FILE = DEPLOY_DIR / "live-force-on.txt"
#: Genes armed for a person's hotseat game on top of the ladder's list
#: (`hotseat_treatments`): read only here, never by the ladder.
HOTSEAT_FORCE_FILE = DEPLOY_DIR / "hotseat-force-on.txt"
#: Live genes no seat of a large free-for-all plays (`withheld_treatments`), and
#: the genes only its seats play (`large_table_treatments`).
LARGE_TABLE_OFF_FILE = DEPLOY_DIR / "large-table-force-off.txt"
LARGE_TABLE_FORCE_FILE = DEPLOY_DIR / "large-table-force-on.txt"
#: The fewest players of the table `LARGE_TABLE_OFF_FILE` was measured at: ten,
#: on a Large map. Six-player tables, the ladder's, keep the whole list.
LARGE_TABLE_PLAYERS = 8
#: The lane gene lists (`tools/lane_force.py`): a seat whose agent's lane has a
#: file here (`science.txt` for `moonshot`) plays its genes on top of the rest.
LANE_FORCE_DIR = DEPLOY_DIR / "lane-force-on"
LOCAL_FORCE_FILE = Path.home() / ".civvis-live-force-on"
#: What a package of the planner arms, as `args.environ` of `live_genome`: the checkout's
#: own lists, which `src/bin/civvis_orders/embedded.rs` compiles in, whatever this host
#: arms or turns off for its own games.
PACKAGED_LISTS = {"CIVVIS_WITH_FILE": str(LIVE_FORCE_FILE), lane_force.SWITCH: "1"}
#: The ladder's mod arms (`civ6_play.TREE_MOD_ARMS_FILE`, the same file from a checkout).
MOD_ARMS_FILE = DEPLOY_DIR / "live-mod-arms.txt" if FROZEN else play.TREE_MOD_ARMS_FILE
#: In the run directory: what the seats were armed with, for `--attach`.
GENOME_RECORD = "genome.json"
#: Beside the run directories (`RUN_ROOT`): verified probe cache keyed by the
#: decider's fingerprint and gene lists, so repeat plays of the same bundle skip
#: spawning `civvis_orders` synchronously before launching Civilization VI.
GENOME_PROBE_CACHE = ".genome-probe-cache.json"


def force_tags(text: str) -> list[str]:
    """The tags of a force-on line: comma-separated, each once, in order."""
    tags: list[str] = []
    for tag in text.replace("\n", ",").split(","):
        tag = tag.strip()
        if tag and tag not in tags:
            tags.append(tag)
    return tags


def live_treatments(environ=None, repo_file: Path | None = None,
                    local_file: Path | None = None) -> tuple[list[str], str]:
    """The genes the live ladder would arm on this host, and where they came from."""
    environ = os.environ if environ is None else environ
    repo_file = LIVE_FORCE_FILE if repo_file is None else repo_file
    local_file = LOCAL_FORCE_FILE if local_file is None else local_file

    def read(path: Path) -> str | None:
        try:
            return path.read_text(encoding="utf-8")
        except OSError:
            return None

    if environ.get("CIVVIS_WITH"):
        return force_tags(environ["CIVVIS_WITH"]), "the CIVVIS_WITH environment"
    if environ.get("CIVVIS_WITH_FILE"):
        named = environ["CIVVIS_WITH_FILE"]
        return force_tags(read(Path(named)) or ""), f"CIVVIS_WITH_FILE ({named})"
    local = read(local_file)
    if local and local.strip():
        return force_tags(local), f"this host's override {local_file}"
    repo = read(repo_file)
    if repo is not None:
        return force_tags(repo), "deploy/live-force-on.txt"
    return [], "no live list in this install"


def hotseat_treatments(path: Path | None = None) -> list[str]:
    """The hotseat-only genes (`deploy/hotseat-force-on.txt`): one tag a line,
    `#` to the end of a line a note. The gameplay lanes' genes for a person's
    game (findings 2026-11-28): before this the only way to arm one for a
    hotseat seat was `CIVVIS_WITH`, which replaces the ladder's whole list."""
    try:
        text = (HOTSEAT_FORCE_FILE if path is None else path).read_text(encoding="utf-8")
    except OSError:
        return []
    return force_tags("\n".join(line.split("#", 1)[0] for line in text.splitlines()))


def large_table(args: argparse.Namespace) -> bool:
    """A free-for-all of `LARGE_TABLE_PLAYERS` or more. The ladder's list is
    tuned on six-player games."""
    return bool(getattr(args, "free_for_all", False)) and (args.players or 0) >= LARGE_TABLE_PLAYERS


def withheld_treatments(args: argparse.Namespace, path: Path | None = None) -> list[str]:
    """The live genes the seats of this game leave off: those of
    `deploy/large-table-force-off.txt` at a large table, else none."""
    return hotseat_treatments(LARGE_TABLE_OFF_FILE if path is None else path) if large_table(args) else []


def large_table_treatments(args: argparse.Namespace, path: Path | None = None) -> list[str]:
    """The genes the seats of this game play on top of the rest: those of
    `deploy/large-table-force-on.txt` at a large table, else none."""
    return hotseat_treatments(LARGE_TABLE_FORCE_FILE if path is None else path) if large_table(args) else []


def genome_forced(stderr: str) -> list[str] | None:
    """The genes a decider says it plays beyond its deployment genome: the
    `forced` list of the `genome` line it writes to stderr as it starts."""
    for line in stderr.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            said = json.loads(line)
        except ValueError:
            continue
        if isinstance(said, dict) and said.get("kind") == "genome":
            forced = said.get("forced")
            return [str(tag) for tag in forced] if isinstance(forced, list) else None
    return None


#: The tag `civvis_orders` names when it refuses a `--with` (`unknown --with
#: treatment "x"`, `--with treatment "x" is not a ledger-held ...`): one per
#: refusal, the first it met.
REFUSED_TAG = re.compile(r'--with treatment "([^"]+)"')
#: The most refusals one list is allowed before the stock genome plays.
MOST_REFUSED = 40


def armed_treatments(binary: Path, wanted: list[str], scratch: Path, run=None) -> dict:
    """Arm `wanted` on this decider, keeping what it takes.

    `civvis_orders` checks every `--with` before it plays and exits 2 on a
    name it does not know or cannot force, naming what it can: a worker
    started with such a list would die at once, and its seat play on the
    mod's stand-in ladder for the whole game. So the binary is asked first,
    with an empty board (it answers in about 10 ms): a list it refuses loses
    the tag it names, and is asked again. (Its refusal also lists what it can
    force, but that list leaves out the tags its deployment genome already
    plays, which it accepts and skips: 103 of the 285 live tags against the
    live game's decider.) Returns the tags
    to pass (`with`), the decider's own word for what that plays beyond its
    deployment genome (`forced`), the tags it could not take (`dropped`), and
    a note when the answer is not a plain yes."""
    run = run or subprocess.run
    tags, dropped = list(wanted), []
    probe = scratch / "genome-check"
    for _ in range(MOST_REFUSED):
        if not tags:
            return {"with": [], "forced": [], "dropped": dropped, "note": ""}
        probe.mkdir(parents=True, exist_ok=True)
        command = [str(binary), "--mirror", str(probe)]
        for tag in tags:
            command += ["--with", tag]
        try:
            # Never the harness's own stdin: the empty board is all it is given.
            extra = {"creationflags": getattr(subprocess, "CREATE_NO_WINDOW", 0)} if os.name == "nt" else {}
            done = run(command, capture_output=True, text=True, timeout=60, check=False,
                       stdin=subprocess.DEVNULL, **extra)
        except (OSError, subprocess.SubprocessError) as error:
            return {"with": [], "forced": [], "dropped": dropped + tags,
                    "note": f"the decider could not be asked ({error}); its stock genome plays"}
        finally:
            shutil.rmtree(probe, ignore_errors=True)
        said = done.stderr or ""
        if done.returncode == 0:
            forced = genome_forced(said)
            return {"with": tags, "forced": tags if forced is None else forced,
                    "dropped": dropped, "note": ""}
        if "already ship in the deployment genome" in said:
            return {"with": [], "forced": [], "dropped": dropped,
                    "note": "every listed gene already ships in this decider's deployment genome"}
        named = REFUSED_TAG.search(said)
        if not named or named[1] not in tags:
            break
        dropped.append(named[1])
        tags = [tag for tag in tags if tag != named[1]]
    return {"with": [], "forced": [], "dropped": dropped + tags,
            "note": "the decider refused the list ("
                    + (said.strip().splitlines() or ["no reason given"])[0][:200]
                    + "); its stock genome plays"}


#: The tag `civvis_orders` names when it cannot turn a gene off.
UNWITHHELD_TAG = re.compile(r'--without treatment "([^"]+)"')


def withheld_from_decider(binary: Path, treatments: list[str], tags: list[str], scratch: Path,
                          run=None) -> list[str]:
    """The `tags` this decider plays by itself and can leave off: its `--without`
    list. Leaving a tag off the `--with` list is not enough for a gene its own
    genome holds. The decider refuses `--without` for a gene that is off already,
    and each such tag is dropped. Any other refusal withholds nothing, so no seat
    is started with a list its decider would die on."""
    run = run or subprocess.run
    keep, probe = list(tags), scratch / "genome-check"
    for _ in range(len(tags)):
        probe.mkdir(parents=True, exist_ok=True)
        command = [str(binary), "--mirror", str(probe)]
        for flag, names in (("--with", treatments), ("--without", keep)):
            for tag in names:
                command += [flag, tag]
        try:
            extra = {"creationflags": getattr(subprocess, "CREATE_NO_WINDOW", 0)} if os.name == "nt" else {}
            done = run(command, capture_output=True, text=True, timeout=60, check=False,
                       stdin=subprocess.DEVNULL, **extra)
        except (OSError, subprocess.SubprocessError):
            return []
        finally:
            shutil.rmtree(probe, ignore_errors=True)
        if done.returncode == 0:
            return keep
        named = UNWITHHELD_TAG.search(done.stderr or "")
        if not named or named[1] not in keep:
            return []
        keep.remove(named[1])
    return []


def _binary_fingerprint(binary: Path) -> dict | None:
    """Fast fingerprint for caching verified `live_genome` probes: source path,
    size, mtime_ns, and head/tail sample of the binary (under 0.1 ms)."""
    try:
        st = binary.stat()
        with binary.open("rb") as handle:
            head = handle.read(4096)
            tail = b""
            if st.st_size > 4096:
                handle.seek(max(0, st.st_size - 4096))
                tail = handle.read(4096)
    except OSError:
        return None
    source = str(binary.resolve())
    prov = binary.with_name(binary.name + ".provenance.json")
    if prov.is_file():
        try:
            recorded = json.loads(prov.read_text(encoding="utf-8")).get("source")
            if isinstance(recorded, str) and recorded:
                source = recorded
        except (OSError, ValueError):
            pass
    sample = hashlib.sha256(head + b"\0" + tail).hexdigest()
    return {"source": source, "size": st.st_size, "mtime_ns": st.st_mtime_ns, "sample": sample}


def _genome_probe_key(binary: Path, wanted: list[str], without: list[str] = (), *,
                      lane_directory: Path | None = None,
                      environ=None, policy_path: Path | None = None) -> str | None:
    fingerprint = _binary_fingerprint(binary)
    if fingerprint is None:
        return None
    files = lane_force.lane_files(LANE_FORCE_DIR if lane_directory is None else lane_directory)
    off = lane_force.switched_off(environ, play.read_policy_value(lane_force.SWITCH, policy_path))
    lanes = [(lane, lane_force.read(lane, path.parent)) for lane, path in sorted(files.items())]
    payload = {
        "v": 1,
        "binary": fingerprint,
        "wanted": list(wanted),
        "without": list(without),
        "lane_off": off,
        "lanes": lanes,
    }
    return hashlib.sha256(json.dumps(payload, sort_keys=True).encode("utf-8")).hexdigest()


def _read_genome_cache(cache_path: Path, key: str) -> dict | None:
    try:
        data = json.loads(cache_path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(data, dict):
        return None
    entry = data.get(key)
    if not isinstance(entry, dict):
        return None
    if not (isinstance(entry.get("with"), list) and isinstance(entry.get("forced"), list)
            and isinstance(entry.get("lane_forced"), dict)):
        return None
    return entry


def _write_genome_cache(cache_path: Path, key: str, entry: dict) -> None:
    try:
        data = json.loads(cache_path.read_text(encoding="utf-8"))
        if not isinstance(data, dict):
            data = {}
    except (OSError, ValueError):
        data = {}
    data[key] = entry
    # Keep only the most recent few bundle/list keys.
    if len(data) > 8:
        for stale in list(data)[:-8]:
            del data[stale]
    try:
        cache_path.parent.mkdir(parents=True, exist_ok=True)
        cache_path.write_text(json.dumps(data, indent=2, sort_keys=True), encoding="utf-8")
    except OSError:
        pass


def live_genome(args: argparse.Namespace, binary: Path, run_dir: Path, log, *, roster: tuple[str, ...] = ()) -> dict:
    """What the CIVVIS seats are armed with, decided once per run, said in the
    log and kept in the run directory (`GENOME_RECORD`); `args.treatments` is
    then the `--with` list for every seat's worker and the mod's keys."""
    cached: dict | None = None
    # A check of the packaged planner names its lists here (`PACKAGED_LISTS`).
    environ = getattr(args, "environ", None)
    cache_path = run_dir.parent / GENOME_PROBE_CACHE
    cache_key: str | None = None
    if getattr(args, "genome", "live") == "stock":
        record = {"genome": "stock", "source": "--genome stock", "listed": 0, "hotseat": [],
                  "with": [], "without": [], "forced": [], "dropped": [], "note": ""}
    else:
        wanted, source = live_treatments(environ)
        if roster:
            wanted = list(dict.fromkeys([*wanted, *roster]))
            source += " + Single Player roster"
        # The hotseat-only genes, after the ladder's, each once.
        extra = [tag for tag in hotseat_treatments() if tag not in wanted]
        if extra:
            wanted = wanted + extra
            source = f"{source} + deploy/hotseat-force-on.txt ({len(extra)})"
        table = [tag for tag in large_table_treatments(args) if tag not in wanted]
        if table:
            wanted = wanted + table
            source = f"{source} + deploy/large-table-force-on.txt ({len(table)})"
        without = withheld_treatments(args)
        withheld = [tag for tag in without if tag in wanted]
        if withheld:
            wanted = [tag for tag in wanted if tag not in withheld]
            extra = [tag for tag in extra if tag not in withheld]
            source = f"{source} - deploy/large-table-force-off.txt ({len(withheld)})"
        cache_key = _genome_probe_key(binary, wanted, without, environ=environ)
        if cache_key is not None:
            cached = _read_genome_cache(cache_path, cache_key)
        if cached is not None:
            record = {"genome": "live", "source": source, "listed": len(wanted), "hotseat": extra,
                      "with": list(cached["with"]), "forced": list(cached["forced"]),
                      "without": list(cached.get("without") or []),
                      "dropped": list(cached.get("dropped") or []),
                      "note": str(cached.get("note") or "")}
        else:
            record = {"genome": "live", "source": source, "listed": len(wanted), "hotseat": extra,
                      **armed_treatments(binary, wanted, run_dir)}
            record["without"] = (withheld_from_decider(binary, record["with"], without, run_dir)
                                 if without and not record["note"] else [])
    if record["genome"] == "stock":
        log("decider genome: stock (--genome stock): the deployment genome with no live genes "
            "and no live mod arms")
    elif not record["listed"]:
        log(f"decider genome: no live genes ({source}): the deployment genome, with the live "
            "mod arms this install lists")
    else:
        hit = " (cached)" if cached is not None else ""
        log(f"decider genome: the live ladder's, from {source}: {len(record['with'])} of "
            f"{record['listed']} listed genes armed, {len(record['forced'])} of them beyond this "
            f"decider's deployment genome{hit}; and the live mod arms"
            + (f"; {len(record['without'])} of its own genes off" if record["without"] else ""))
    if record["dropped"]:
        log(f"⚠ this decider cannot play {len(record['dropped'])} listed gene(s), so they are off: "
            + ", ".join(record["dropped"][:12]) + (" ..." if len(record["dropped"]) > 12 else ""))
    if record["note"]:
        log(f"⚠ {record['note']}")
    # On top of every seat's list, the genes of the seat's own lane (a
    # `moonshot` seat's `science.txt`); the stock genome plays none.
    if record["genome"] == "stock":
        record["lane_forced"] = {}
    elif cached is not None:
        record["lane_forced"] = {str(k): list(v) for k, v in cached["lane_forced"].items()}
        for line in cached.get("lane_logs") or []:
            log(line)
    else:
        lane_logs: list[str] = []

        def record_lane_log(line: str) -> None:
            lane_logs.append(line)
            log(line)

        record["lane_forced"] = lane_genome(binary, record["with"], record_lane_log, environ=environ)
        if cache_key is not None and not record["note"]:
            _write_genome_cache(cache_path, cache_key, {
                "with": record["with"],
                "without": record["without"],
                "forced": record["forced"],
                "dropped": record["dropped"],
                "note": record["note"],
                "lane_forced": record["lane_forced"],
                "lane_logs": lane_logs,
            })
    args.treatments = record["with"]
    args.withheld = record["without"]
    args.lane_treatments = record["lane_forced"]
    args.genome_record = {key: record[key] for key in GENOME_RECORD_KEYS}
    # The decider these seats play, for `hotseat_config` to ask which mod-key
    # genes its deployment genome ships (`shipped_mod_genes`).
    args.decider_binary = binary
    (run_dir / GENOME_RECORD).write_text(json.dumps(record, indent=2))
    return record


#: What a game's record keeps of `GENOME_RECORD` (`args.genome_record`).
GENOME_RECORD_KEYS = ("genome", "source", "listed", "hotseat", "forced", "without", "dropped", "note",
                      "lane_forced")


def lane_genome(binary: Path, armed: list[str], log, directory: Path | None = None,
                environ=None, policy_path: Path | None = None, run=None) -> dict[str, list[str]]:
    """Lane -> the genes a seat playing that lane adds on top of `armed`, the
    list every seat plays: each file of `deploy/lane-force-on/`
    (`tools/lane_force.py`, `LANE_FORCE_DIR`) read once a run, asked of the
    decider (a tag it refuses is dropped, never the seat), and said in the
    log. `CIVVIS_LANE_FORCE=0` on this computer turns every file off."""
    files = lane_force.lane_files(LANE_FORCE_DIR if directory is None else directory)
    off = lane_force.switched_off(environ, play.read_policy_value(lane_force.SWITCH, policy_path))
    lanes: dict[str, list[str]] = {}
    for lane, path in files.items():
        listed = lane_force.read(lane, path.parent)
        if not listed:
            continue
        if off:
            log(f"[lane-force] {lane} lane: the {len(listed)} genes of {path} are NOT armed ({off})")
            continue
        added, notes = lane_force.additions(listed, armed)
        if added:
            added, refused = lane_force.armed(binary, armed, [], added, run)
            notes += refused
        already = sum(1 for tag in listed if tag in armed)
        for line in lane_force.describe(lane, path, len(listed), added, notes, already):
            log(line)
        lanes[lane] = added
    return lanes


def seat_treatments(treatments: list[str], lane_treatments: dict | None, lane: str) -> list[str]:
    """One seat's `--with` list: every seat's, then its own lane's genes."""
    return list(treatments) + [tag for tag in (lane_treatments or {}).get(lane, [])
                               if tag not in treatments]


def seat_withheld(withheld: list[str], lane_treatments: dict | None, lane: str) -> list[str]:
    """One seat's `--without` list: every seat's, but for its own lane's genes."""
    return [tag for tag in withheld if tag not in (lane_treatments or {}).get(lane, [])]


def kept_genome(args: argparse.Namespace, run_dir: Path) -> None:
    """`--attach`: the workers it restarts play what the run's first workers
    did. A run from before `GENOME_RECORD` played the stock genome."""
    try:
        record = json.loads((run_dir / GENOME_RECORD).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        record = {"genome": "stock", "source": "a run from before live genes", "listed": 0,
                  "with": [], "forced": [], "dropped": [], "note": ""}
    args.genome = record.get("genome") or "stock"
    args.treatments = list(record.get("with") or [])
    args.withheld = list(record.get("without") or [])
    # A run from before lane files played none.
    args.lane_treatments = {str(lane): list(tags) for lane, tags
                            in (record.get("lane_forced") or {}).items()}
    args.genome_record = {key: record.get(key) for key in GENOME_RECORD_KEYS}


def brain_command(seat_dir: Path, orders_db: Path, binary: Path, victory: str,
                  treatments: list[str] | None = None, poll_s: float | None = None,
                  *, wake_stdin: bool = False, prewarm: bool = False,
                  explain: bool = True, workshop_agent: str | None = None,
                  table: str | None = None, withheld: list[str] | None = None) -> list[str]:
    """One jack seat's decision worker: the live seat's brain, pinned binary,
    with the live genes it is armed with (`--with`, as the ladder's
    `civ6_play.civvis_brain_command` passes them).

    Frozen, `sys.executable` is the bundle's program and there is no script to
    hand it, so it is asked to be the worker by name (`WORKER_COMMAND`).
    """
    worker = WORKER_COMMAND if FROZEN else str(HERE / "civ6_brain.py")
    plan = ["--industry-first"] if victory == "production" else ["--victory", victory]
    if workshop_agent is not None:
        if treatments:
            raise ValueError("a named Workshop planner already has its genome")
        plan = ["--workshop-agent", workshop_agent]
    if table:
        plan += ["--table", table]
    command = [sys.executable, worker,
               "--run-dir", str(seat_dir), "--orders-db", str(orders_db),
               "--mode", "civvis", "--bin", str(binary),
               *plan,
               # One program for the whole game, and its heartbeat kept out of the
               # live lane's cache (`write_disabled_heartbeat`).
               "--github-refresh-seconds", "0",
               "--github-cache", str(seat_dir.parent / "runtime-cache"),
               "--seconds", str(14 * 24 * 3600)]
    for tag in treatments or []:
        command += ["--with", tag]
    for tag in withheld or []:
        command += ["--without", tag]
    # `--fast-turns`: the worker reads its journal every `FAST_POLL_S`.
    if poll_s:
        command += ["--poll-seconds", f"{poll_s:g}"]
    if wake_stdin:
        command.extend(["--wake-stdin", "--exit-on-stdin-eof"])
    if prewarm:
        command.append("--prewarm")
    if not explain:
        command.append("--no-explain")
    return command


def stop_stale_worker(seat_dir: Path, *, grace_s: float = 5.0) -> int | None:
    """Stop the seat's previous decision worker if it is still running.

    Workers run in their own sessions so a terminal's Ctrl-C cannot take one
    down mid-decision, which also means a harness that dies hard (killed, or a
    laptop that slept through a crash) leaves them running. A later `--attach`
    then started a second worker on the same seat directory, and two deciders
    read one board and both answered it. The pid recorded at start is checked
    against its command line before anything is signalled, so a pid the system
    has since reused is never touched. Returns the pid stopped, if any.
    """
    try:
        pid = int((seat_dir / "brain.pid").read_text().strip())
    except (OSError, ValueError):
        return None
    command = env.process_command(pid)
    if "civ6_brain.py" not in command or str(seat_dir) not in command:
        return None
    if os.name == "nt":
        # No SIGTERM to wait out: `os.kill` here is TerminateProcess, and
        # `os.kill(pid, 0)` would be a console Ctrl-C, not a probe.
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass
        deadline = time.monotonic() + grace_s
        while time.monotonic() < deadline and env.pid_alive(pid):
            time.sleep(0.2)
        return pid
    try:
        os.kill(pid, signal.SIGTERM)
        deadline = time.monotonic() + grace_s
        while time.monotonic() < deadline:
            os.kill(pid, 0)
            time.sleep(0.2)
        os.kill(pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    return pid


def worker_session() -> dict:
    """A worker outside the terminal's Ctrl-C: its own session on POSIX, its
    own process group (with no console flash) on Windows."""
    if os.name == "nt":
        flags = subprocess.CREATE_NEW_PROCESS_GROUP | getattr(subprocess, "CREATE_NO_WINDOW", 0)
        return {"creationflags": flags}
    return {"start_new_session": True}


#: A worker that keeps dying is restarted this many times, the wait before each
#: doubling from 1 s up to this cap, and then left down (and said so).
WORKER_RESTARTS = 20
WORKER_BACKOFF_MAX_S = 60.0


def last_words(seat_dir: Path) -> str:
    """The last line of a seat's brain.log, for the line that says it died."""
    try:
        with (seat_dir / "brain.log").open("rb") as handle:
            handle.seek(0, os.SEEK_END)
            handle.seek(max(0, handle.tell() - 2048))
            tail = handle.read().decode("utf-8", "replace").strip().splitlines()
    except OSError:
        return ""
    return f"; its last words: {tail[-1][:160]}" if tail else ""


class Brains:
    """One `civ6_brain.py` per jack seat, restarted if one dies."""

    def __init__(self, run_dir: Path, tag: str, seats: list[int], orders_db: Path,
                 binary: Path, victory: str, log: Log, treatments: list[str] | None = None,
                 poll_s: float | None = None, *, wake_stdin: bool = False,
                 prewarm: bool = False, explain: bool = True):
        self.run_dir, self.tag, self.seats = run_dir, tag, seats
        self.orders_db, self.binary, self.victory, self.log = orders_db, binary, victory, log
        self.treatments = list(treatments or [])
        #: The decider's own genes these seats leave off (`withheld_from_decider`).
        self.withheld: list[str] = []
        # Lane -> the genes a seat playing that lane adds (`lane_genome`).
        self.lane_treatments: dict[str, list[str]] = {}
        self.workshop_agents: dict[int, str] = {}
        # Seat -> who else of ours plays, for a Single Player game's rivals.
        self.tables: dict[int, str] = {}
        self.poll_s = poll_s
        self.wake_stdin = wake_stdin
        self.prewarm = prewarm
        self.explain = explain
        self.procs: dict[int, subprocess.Popen] = {}
        self.restarts: dict[int, int] = {seat: 0 for seat in seats}
        self.retry_at: dict[int, float] = {}
        self.given_up: set[int] = set()
        self.retired: set[int] = set()

    def seat_dir(self, seat: int) -> Path:
        return self.run_dir / modinstall.hotseat_seat_tag(self.tag, seat)

    def lane(self, seat: int) -> str:
        """The victory lane the seat's decider plays."""
        return self.victory[seat] if isinstance(self.victory, dict) else self.victory

    def start(self, seat: int) -> None:
        seat_dir = self.seat_dir(seat)
        seat_dir.mkdir(parents=True, exist_ok=True)
        (seat_dir / "events.jsonl").touch(exist_ok=True)
        stopped = stop_stale_worker(seat_dir)
        if stopped:
            self.log(f"seat {seat}: stopped a decision worker left running (pid {stopped})")
        out = (seat_dir / "brain.log").open("a", buffering=1)
        stdin_pipe = subprocess.PIPE if self.wake_stdin else subprocess.DEVNULL
        self.procs[seat] = subprocess.Popen(
            brain_command(seat_dir, self.orders_db, self.binary, self.lane(seat),
                          seat_treatments(self.treatments, self.lane_treatments, self.lane(seat)),
                          self.poll_s, wake_stdin=self.wake_stdin, prewarm=self.prewarm,
                          explain=self.explain, workshop_agent=self.workshop_agents.get(seat),
                          table=self.tables.get(seat),
                          withheld=seat_withheld(self.withheld, self.lane_treatments, self.lane(seat))),
            cwd=str(HERE.parent), stdin=stdin_pipe, stdout=out,
            stderr=subprocess.STDOUT, text=True, **worker_session())
        out.close()
        if self.wake_stdin:
            # Wake a restarted worker even if no fresh board is on the way.
            self.wake(seat)
        (seat_dir / "brain.pid").write_text(f"{self.procs[seat].pid}\n")

    def wake(self, seat: int) -> None:
        """Immediately wake `seat`'s worker when a new board is relayed."""
        proc = self.procs.get(seat)
        if proc is None or proc.poll() is not None or proc.stdin is None:
            return
        try:
            proc.stdin.write("\n")
            proc.stdin.flush()
        except OSError:
            pass

    def start_all(self) -> None:
        # Create the shared database, WAL and all, before workers connect:
        # concurrent `PRAGMA journal_mode=WAL` calls can fail "database is locked"
        # when the DB does not exist yet. Once initialized with busy_timeout,
        # all seat workers can start immediately without a 0.3 s * N sleep.
        import civ6_brain
        civ6_brain.connect(self.orders_db).close()
        for seat in self.seats:
            if seat in self.retired:
                continue
            self.start(seat)
        self.log(f"decision workers up for seats {self.seats} "
                 f"(strategy {self.workshop_agents or STRATEGY}, victory {self.victory}, bin {self.binary}, "
                 f"{len(self.treatments)} live genes"
                 + "".join(f"; seat {seat} adds {len(self.lane_treatments[self.lane(seat)])} "
                           f"{self.lane(seat)}-lane genes" for seat in self.seats
                           if seat not in self.retired and self.lane_treatments.get(self.lane(seat)))
                 + ")")

    def retire(self, seat: int) -> None:
        """Stop a seat's worker for good: the game has no such CIVVIS seat."""
        self.retired.add(seat)
        proc = self.procs.pop(seat, None)
        if proc is not None and proc.poll() is None:
            proc.terminate()

    def keep_alive(self, clock=None) -> None:
        """Restart a worker that exited, a little later each time (a worker
        that dies at once, on a bad flag or a locked database, used to spend
        its 20 restarts in ten seconds), and say so when one is given up: its
        seat then plays the mod's stand-in ladder, and the person should know
        why their opponent went quiet. It used to stop restarting silently."""
        now = (clock or time.monotonic)()
        for seat, proc in list(self.procs.items()):
            if proc.poll() is None or seat in self.given_up:
                continue
            if self.restarts[seat] >= WORKER_RESTARTS:
                self.given_up.add(seat)
                self.log(f"⚠ seat {seat}'s decision worker died {WORKER_RESTARTS} times and is left "
                         f"down: from here that seat plays the mod's stand-in ladder, not CIVVIS. "
                         f"Why it died is at the end of {self.seat_dir(seat) / 'brain.log'}; "
                         "`civ6-hotseat.sh --stop`, then `civ6-hotseat.sh --attach`, starts it afresh.")
                continue
            due = self.retry_at.setdefault(seat, now + min(WORKER_BACKOFF_MAX_S,
                                                           2.0 ** self.restarts[seat]))
            if now < due:
                continue
            self.retry_at.pop(seat, None)
            self.restarts[seat] += 1
            self.log(f"seat {seat}'s decision worker exited ({proc.returncode}); restarting "
                     f"({self.restarts[seat]} of {WORKER_RESTARTS}){last_words(self.seat_dir(seat))}")
            self.start(seat)

    def stop(self) -> None:
        for proc in self.procs.values():
            if proc.poll() is None:
                proc.terminate()
        for proc in self.procs.values():
            try:
                proc.wait(timeout=15)
            except subprocess.TimeoutExpired:
                proc.kill()


# ------------------------------------------------------------ the menu setup

def _norm(text: str) -> str:
    return re.sub(r"[^a-z0-9 ]", "", str(text).lower()).strip()


#: The game window as `read_screen` last got it from the host, for a read the
#: host does not answer.
LAST_WINDOW: dict = {"bounds": None}


#: Whether the setup screens are read a quarter at a time. The reader drops small
#: text from a whole laptop screen: "Hot Seat" stood in the open menu for eight
#: looks and was never seen, and was in every reading by quarters (2026-12-29).
READ_QUARTERS = {"on": False}


def quarters(bounds: tuple) -> list[tuple[tuple, tuple]]:
    """The window in four: each quarter, and the larger area to read for it, so
    that a line on the edge between two is whole in both."""
    x, y, w, h = bounds
    out = []
    for top in (0, 1):
        for left in (0, 1):
            own = (x + left * w / 2, y + top * h / 2, w / 2, h / 2)
            x0, y0 = max(x, int(own[0] - 0.06 * w)), max(y, int(own[1] - 0.06 * h))
            x1 = min(x + w, int(own[0] + own[2] + 0.06 * w))
            y1 = min(y + h, int(own[1] + own[3] + 0.06 * h))
            out.append((own, (x0, y0, x1 - x0, y1 - y0)))
    return out


def read_screen(run_dir: Path, name: str,
                fallback: tuple | None = None) -> tuple[tuple | None, list[dict]]:
    """The game window and every text line in it, in screen points. `fallback`
    is the window as last read, for a step that already knows it: on a loaded
    host the geometry query (System Events) can go unanswered while the frame
    itself can still be captured and read. With neither, the window this
    process last read stands in (`LAST_WINDOW`)."""
    bounds = play.game_window()
    if bounds is not None:
        LAST_WINDOW["bounds"] = bounds
    # Live 2026-11-27, twice in one evening on a loaded Mac: System Events
    # "did not answer in 10s", then "Can't get process Civ6_Exe_Child". The
    # window had not moved; the frame could be captured and read all along.
    bounds = bounds or fallback or LAST_WINDOW["bounds"]
    if bounds is None:
        return None, []
    shot = run_dir / "setup" / f"{name}.png"
    shot.parent.mkdir(exist_ok=True)
    if not play.screenshot(shot) and not shot.is_file():
        return bounds, []
    screen = play.desktop_size()
    if screen is None:
        return bounds, []
    rows = []
    for own, area in quarters(bounds) if READ_QUARTERS["on"] else [(bounds, bounds)]:
        for observation in play.recognize_once(shot, area):
            point = play._observation_point(observation)
            if point is None:
                continue
            x, y = int(point[0] * screen[0]), int(point[1] * screen[1])
            if not (own[0] <= x <= own[0] + own[2] and own[1] <= y <= own[1] + own[3]):
                continue  # another quarter's line, or another window's
            norm = _norm(observation.get("text", ""))
            if any(r["norm"] == norm and abs(r["x"] - x) <= 8 and abs(r["y"] - y) <= 5 for r in rows):
                continue  # on the edge itself, read by both
            rows.append({"text": str(observation.get("text", "")), "x": x, "y": y, "norm": norm})
    return bounds, rows


#: Labels shorter than this match exactly only: "OK" against "OR", or "King"
#: against "Kong", is a different word, not a misread. Vision misreads a letter
#: now and then, and more often at smaller text: on a 1710x1107 MacBook Air
#: screen "Confirm Settings" came back "Confirm Settinas" and setup stalled on
#: the very page it was looking for (2026-11-19).
NEAR_MATCH_MIN_LEN = 5


def edit_distance(a: str, b: str) -> int:
    """Levenshtein distance: letters inserted, dropped or changed."""
    previous = list(range(len(b) + 1))
    for i, left in enumerate(a, 1):
        current = [i]
        for j, right in enumerate(b, 1):
            current.append(min(previous[j] + 1, current[j - 1] + 1,
                               previous[j - 1] + (left != right)))
        previous = current
    return previous[-1]


def near(text: str, want: str) -> bool:
    """Whether normalised `text` is `want` give or take an OCR misread: one
    letter in a short label, two in one of nine letters or more."""
    if text == want:
        return True
    if len(want) < NEAR_MATCH_MIN_LEN:
        return False
    allowed = 1 if len(want) < 9 else 2
    return abs(len(text) - len(want)) <= allowed and edit_distance(text, want) <= allowed


def find(rows: list[dict], label: str, *, exact: bool = True) -> list[dict]:
    """The lines reading `label`. An exact reading wins; failing one, a line
    `label` would be but for a misread letter or two (`near`)."""
    want = _norm(label)
    if exact:
        return ([r for r in rows if r["norm"] == want]
                or [r for r in rows if near(r["norm"], want)])
    return [r for r in rows if want in r["norm"]]


def value_beside(rows: list[dict], label: str, tolerance: int = 7) -> str | None:
    """A setup row's value: the text right of its label on the same line."""
    for head in find(rows, label):
        beside = [r for r in rows if abs(r["y"] - head["y"]) <= tolerance
                  and r["x"] > head["x"] + 20]
        if beside:
            return min(beside, key=lambda r: r["x"])["text"]
    return None


def wait_for_hands_off(log: Log, quiet_s: float = 3.0, limit_s: float = 300.0) -> None:
    """Wait until nobody has touched the Mac for `quiet_s`: setup clicks would
    land in whatever the person is doing."""
    told = False
    deadline = time.monotonic() + limit_s
    while time.monotonic() < deadline and operator_presence.operator_active(quiet_s):
        if not told:
            log("hands off the mouse and keyboard for a moment: setting the game up")
            told = True
        time.sleep(1.0)


def click(log: Log, point: tuple[int, int]) -> None:
    wait_for_hands_off(log)
    play.click_at(int(point[0]), int(point[1]))


def fit_on_screen(get_window=None, get_desktop=None, place=None) -> tuple | None:
    """Lift the game window until its bottom edge is on the screen.

    Civ VI in windowed mode keeps its window exactly as tall as the display
    and will not shrink it, so parked below the menu bar its bottom 33 points
    -- the setup page's Load Game / Confirm Settings row -- are off-screen:
    on a 1710x1107 MacBook Air setup read every option and never found the
    button (2026-11-19, after the operator had switched Civ VI to windowed
    in the previous game). Moved to y=0 the whole frame shows, and the game
    covers the menu bar the way its full-screen mode does. Returns the frame
    asked for, or None when nothing needed to move.
    """
    get_window = get_window or play.game_window
    get_desktop = get_desktop or play.desktop_size
    place = place or (lambda frame: play.macos_window.place_game(
        play.GAME_PROCESS, frame=frame, get_desktop_size=get_desktop,
        get_game_window=get_window))
    bounds, screen = get_window(), get_desktop()
    if bounds is None or screen is None:
        return None
    x, y, width, height = bounds
    if y + height <= screen[1]:
        return None
    frame = (x, max(0, screen[1] - height), width, height)
    place(frame)
    return frame


#: The title bar of a windowed Civ VI on a Mac, in points: what
#: `recording/match_recorder.swift` leaves off the film.
TITLE_BAR = 28


def fit_to_picture(frame: tuple, options: Path | None = None) -> tuple:
    """`frame`, no taller than the picture Civ VI draws at the frame's width.

    A window a little taller than the picture shows it stretched to the bottom
    edge. The film is the 16:9 middle of the window, so it lost the game's top
    line, with the yields and the turn, and as much at the bottom (Series 6
    Game 1, 2026-12-30: a 3456 x 1944 picture in the saved 864 x 542 frame;
    at 864 x 514 the film shows all of it).
    """
    try:
        options = env.app_options_path() if options is None else options
        wide, high = (int(env.read_option(options, key) or 0)
                      for key in ("RenderWidth", "RenderHeight"))
    except (OSError, ValueError):
        return frame
    if wide <= 0 or high <= 0:
        return frame
    x, y, width, height = frame
    return (x, y, width, min(height, TITLE_BAR + round(width * high / wide)))


def park_upper_left(log: Log, get_window=None, get_desktop=None, place=None,
                    settle_s: float = 60.0, poll_s: float = 1.0,
                    clock=time.monotonic, sleep=time.sleep, *, in_play=None) -> tuple | None:
    """Setup is over: the game goes to the operator's saved upper-left frame.

    Setup runs on the computed left half at full height: its readers are
    calibrated to that frame (see `civ6_play.GAME_CONFIGURED`) and the setup
    page's bottom row has to show (`fit_on_screen`). Nothing moved the game
    back afterwards, so every table, and every relaunch after a freeze, left
    Civ VI on the whole left side of the screen (operator 2026-11-21: "the
    firaxis civ window keeps getting repositioned to the full left side of
    the screen. should be only upper left"). The game is still loading here
    and may resize its window when the map opens, so the frame is held for
    `settle_s` or until a watched turn begins. After that the recorder may
    move the window. Without a saved frame for this screen nothing moves. Returns
    the frame (`fit_to_picture`), or None.
    """
    get_window = get_window or play.game_window
    get_desktop = get_desktop or play.desktop_size
    frame = play.window_layout.frame_for("upper-left", get_desktop() or None)
    if frame is None:
        return None
    frame = fit_to_picture(frame)
    place = place or (lambda target: play.macos_window.place_game(
        play.GAME_PROCESS, frame=target, get_desktop_size=get_desktop,
        get_game_window=get_window))
    play.GAME_CONFIGURED = True
    deadline = clock() + settle_s
    moves = 0
    while True:
        bounds = get_window()
        if in_play is not None and in_play():
            break
        # A point or two of rounding is the window already in place.
        if bounds is not None and max(abs(a - b) for a, b in zip(bounds, frame)) > 4:
            place(frame)
            moves += 1
        if clock() >= deadline:
            break
        sleep(poll_s)
    if moves:
        log(f"[setup] setup over: the game window went to the saved upper-left frame {frame}")
    return frame


def open_hotseat_setup(run_dir: Path, log: Log, attempts: int = 12) -> tuple | None:
    """Main menu -> Multiplayer -> Hot Seat, to the MULTIPLAYER GAME SETUP page."""
    for attempt in range(1, attempts + 1):
        wait_for_hands_off(log)
        play.ensure_game_frontmost()
        moved = fit_on_screen()
        if moved:
            log(f"[setup] the game window ran off the bottom of the screen; moved it to {moved}")
        time.sleep(1.0)
        bounds, rows = read_screen(run_dir, f"menu-{attempt}")
        if bounds is None:
            time.sleep(5.0)
            continue
        if find(rows, "Confirm Settings"):
            return bounds
        if find(rows, "Connection Issue", exact=False):
            play.dismiss_connection_issue(run_dir / "setup" / f"menu-{attempt}.png", bounds)
            time.sleep(2.0)
            continue
        hot = find(rows, "Hot Seat")
        if hot:
            click(log, (hot[0]["x"], hot[0]["y"]))
            time.sleep(4.0)
            continue
        multi = find(rows, "Multiplayer")
        if multi:
            click(log, (multi[0]["x"], multi[0]["y"]))
            time.sleep(2.0)
            continue
        time.sleep(5.0)
    return None


def check_host_settings(rows: list[dict], args: argparse.Namespace) -> list[str]:
    """Read the setup page back; return what is not as asked."""
    wanted = {
        "Game Speed": play._setup_option_label(args.speed),
        "Map": play._setup_option_label(args.map),
        "Map Size": play._setup_option_label(args.map_size),
    }
    problems = []
    for label, value in wanted.items():
        shown = value_beside(rows, label)
        if shown is None or (_norm(value) not in _norm(shown)
                             and not near(_norm(shown), _norm(value))):
            problems.append(f"{label} shows {shown!r}, wanted {value!r}")
    return problems


SLOT_WORDS = {"host", "computer", "player", "human", "closed", "open"}


def slot_rows(rows: list[dict], bounds: tuple) -> list[dict]:
    """The staging room's seat-type labels, top to bottom.

    Each row reads two lines in the Players column: its name ("Player 2",
    "Random Leader") and under it the seat type ("Host", "Computer", or "Player"
    for a hotseat human). Only the second line is a bare seat word.
    """
    x, _, w, _ = bounds
    header = find(rows, "Players")
    top = header[0]["y"] if header else 0
    add = find(rows, "ADD PLAYER")
    bottom = add[0]["y"] if add else 10 ** 6
    out = []
    for row in rows:
        word = slot_word(row["norm"].split()[-1] if row["norm"] else "")
        if (word and len(row["norm"].split()) <= 2
                and x + 0.12 * w <= row["x"] <= x + 0.36 * w and top < row["y"] < bottom):
            out.append(dict(row, slot=word))
    return sorted(out, key=lambda r: r["y"])


def slot_word(word: str) -> str | None:
    """The seat type a word reads as, give or take an OCR misread (`near`).

    Live 2026-11-27, the first 6-player table (Small map): the fifth row's
    "Computer" came back "Comouter" on every reading. The row was not counted,
    five seats read as too few, ADD PLAYER was pressed, and the seventh, open
    row that made was never closed: setup gave up after 29 tries. A seat word
    one letter off is still that seat.
    """
    if word in SLOT_WORDS:
        return word
    # A word that ends in a digit is a seat's name read as one word, not its
    # type. Live 2026-12-05 (st-fix-20261206a and b, the fast screen reader
    # after accurate Vision timed out on a loaded host): the host's name line
    # "Player 1" came back "Player1" on every reading, one letter off "Player".
    # It counted as a fifth seat of four, so the last seat was closed; then as
    # a fourth of three with the host's own line taken for an unread one, and
    # the room never matched: 41 tries, twice, "could not seat the players".
    if word[-1:].isdigit():
        return None
    return next((known for known in sorted(SLOT_WORDS) if near(word, known)), None)


#: An open seat's list is under its name line, this share of the window's
#: height below it: a seated row reads its type on that line and is clicked
#: there, an open one reads only "Open", a line higher. Live 2026-11-27
#: (hotseat-20261128T031456Z, a 1107-point window): "Open" at y 495, a click at
#: 513 opened the list ("Closed" at 559, "Human" at 582); a click at 495 never did.
OPEN_LIST_DROP = 0.0163


def choose_from_dropdown(run_dir: Path, log: Log, row: dict, option: str,
                         bounds: tuple, step: int) -> bool:
    _, _, _, h = bounds
    drop = int(OPEN_LIST_DROP * h) if row.get("slot") == "open" else 0
    click(log, (row["x"] + 30, row["y"] + drop))
    time.sleep(1.2)
    _, rows = read_screen(run_dir, f"slot-{step}-open")
    picks = [r for r in find(rows, option)
             if row["y"] < r["y"] <= row["y"] + 0.15 * h and abs(r["x"] - row["x"]) < 120]
    if not picks:
        log(f"[setup] the seat list did not offer {option!r}; closing it")
        play.macos_input.press_key("escape")
        time.sleep(0.8)
        play.park_setup_pointer(bounds)
        return False
    pick = min(picks, key=lambda r: r["y"])
    click(log, (pick["x"], pick["y"]))
    time.sleep(1.2)
    # Off the row before the room is read again: the pointer left on a seat's
    # list raises its tooltip ("AI Player"), which read as one more seat.
    play.park_setup_pointer(bounds)
    return True


def wanted_slots(players: int, humans: int | list[int] | None = None) -> list[str]:
    """The staging room's seat column as asked: when `humans` is a seat list,
    those 0-indexed rows are Human (row 0 reads "Host") and every other row is
    Firaxis AI ("Computer"); when `humans` is a count (or None for all), rows
    0..humans-1 are Human and the rest Computer."""
    if isinstance(humans, (list, tuple, set)):
        human_set = {int(seat) for seat in humans}
        return [("host" if i == 0 else "player") if i in human_set else "computer"
                for i in range(players)]
    humans = players if humans is None else humans
    return ["host"] + ["player"] * (humans - 1) + ["computer"] * (players - humans)


def slots_match(kinds: list[str], want: list[str]) -> bool:
    if len(kinds) != len(want):
        return False
    row0_ok = (kinds[0] in ("host", "player")) if want[0] in ("host", "player") else (kinds[0] == want[0])
    return row0_ok and kinds[1:] == want[1:]


#: The staging room's seat column as `seat_the_players` last read it: what a
#: person finishing the setup by hand is told to change (`seat_fixes`).
LAST_ROOM: dict = {"kinds": None}


def with_unread_host(rows: list[dict], seats: list[dict]) -> list[dict]:
    """The seat rows with a stand-in first row when the host's seat line went
    unread.

    Live 2026-12-03 (watch-person-20261203T1745Z): accurate Vision timed out,
    and fast Vision never read the small "Host" beside its crown, on any
    reading. The room (Host, Computer, Player, Player) read as Computer,
    Player, Player: three seats, the right count, every row after the first as
    wanted, so no row was left to change and setup died (`StopIteration`).
    The host's row is always the first under the Players header, so a first
    seat line two row pitches below the header, not one, is a row short at
    the top. The pitch is measured between seated rows only: an Open row reads
    on its name line, a line higher. Fewer than two seated rows have no pitch
    to measure: left as read.
    """
    header = find(rows, "Players")
    seated = [seat for seat in seats if seat["slot"] != "open"]
    if not header or len(seated) < 2:
        return seats
    pitch = min(b["y"] - a["y"] for a, b in zip(seated, seated[1:]))
    if pitch <= 0 or seats[0]["y"] - header[0]["y"] <= 1.5 * pitch:
        return seats
    host = dict(seats[0], text="(host, unread)", slot="host", y=seats[0]["y"] - pitch, unread=True)
    return [host] + seats


def seat_the_players(run_dir: Path, bounds: tuple, players: int, log: Log,
                     humans: int | list[int] | None = None, steps: int = 29, first: int = 1) -> bool:
    """Make the requested rows hotseat humans, the rest up to `players` Firaxis
    AI, and close every row after them (every seat human by default).

    When row 0 must become Computer (`StagingRoom.lua:1420-1463, 1650-1657,
    2070-2090`), Civ VI requires at least one Human row to remain at all times
    (`g_hotseatNumHumanPlayers >= 1`), so desired Human rows in 1..players-1
    are set before row 0 is switched from Host to Computer."""
    want = wanted_slots(players, humans)
    short = 0
    said_unread = False
    for step in range(first, first + steps):
        # A staging room behind another window reads as that window.
        play.ensure_game_frontmost()
        _, rows = read_screen(run_dir, f"staging-{step}")
        seats = with_unread_host(rows, slot_rows(rows, bounds))
        kinds = [s["slot"] for s in seats]
        if not seats:
            time.sleep(2.0)
            continue
        if seats[0].get("unread") and not said_unread:
            said_unread = True
            log("[setup] the host's seat line went unread (Host beside its crown); "
                "its row is counted from where the rows under it stand")
        LAST_ROOM["kinds"] = kinds
        if slots_match(kinds, want):
            human_count = sum(1 for slot in want if slot in ("host", "player"))
            log(f"[setup] staging room: {human_count} hotseat seats and "
                f"{want.count('computer')} Firaxis AI, verified")
            return True
        if len(seats) > players:
            short = 0
            choose_from_dropdown(run_dir, log, seats[-1], "Closed", bounds, step)
            continue
        if len(seats) < players:
            # One reading is not a count. A row the screen reader dropped for a
            # frame made five seats of six, and the seat added for it was one
            # too many (2026-11-27): a seat is added on the second short reading.
            short += 1
            if short < 2:
                time.sleep(1.5)
                continue
            short = 0
            add = find(rows, "ADD PLAYER")
            if not add:
                log("[setup] fewer seats than wanted and no ADD PLAYER button")
                return False
            click(log, (add[0]["x"], add[0]["y"]))
            time.sleep(1.5)
            continue
        short = 0
        # Set desired Human rows in 1..players-1 first so row 0 can safely be
        # switched to Computer if requested without emptying Human rows.
        index = next((i for i in range(1, len(want)) if want[i] == "player" and kinds[i] != "player"), None)
        if index is None:
            index = next((i for i in range(1, len(want)) if kinds[i] != want[i]), None)
        if index is None:
            if want[0] == "computer" and kinds[0] != "computer":
                index = 0
            else:
                # Every row after the first is as wanted and the first is no host:
                # a misread top row, not a seat to change. Read the room again.
                time.sleep(1.5)
                continue
        if want[index] in ("host", "player"):
            choose_from_dropdown(run_dir, log, seats[index], "Human", bounds, step)
        else:
            # The list offers AI, never "Computer": that word is what a row
            # already set to AI reads, so asking for it clicks the next one down.
            choose_from_dropdown(run_dir, log, seats[index], "AI", bounds, step)
    log("[setup] could not seat the players; the staging room is left as it is")
    return False


#: A seat type as the staging room's Players column shows it.
SLOT_SHOWN = {"host": "Host", "player": "Player", "computer": "Computer", "open": "Open",
              "closed": "Closed", "human": "Player"}


def seat_fixes(kinds: list[str] | None, want: list[str]) -> list[str]:
    """What to click in the staging room to turn the seat column `kinds` (as
    read) into `want`, one step a line, rows numbered as the room shows them.
    A row's type is its list under its name: Human makes a hotseat seat (it
    then reads "Player"), Computer one of Civ VI's own AI, Closed removes it."""
    choose = {"host": "Human", "player": "Human", "computer": "Computer"}
    if not kinds:
        contiguous = want[0] == "host" and want == (
            ["host"] + ["player"] * want.count("player") + ["computer"] * want.count("computer"))
        if contiguous:
            humans = want.count("player") + 1
            fixes = [f"rows 2-{humans}: open each row's list and choose Human"] if humans > 1 else []
            if want.count("computer"):
                fixes.append(f"rows {humans + 1}-{len(want)}: choose Computer")
            return fixes + [f"any row after row {len(want)}: choose Closed"]
        human_rows = [i + 1 for i, slot in enumerate(want) if slot in ("host", "player")]
        comp_rows = [i + 1 for i, slot in enumerate(want) if slot == "computer"]
        fixes = []
        if human_rows:
            fixes.append("rows " + ", ".join(map(str, human_rows)) + ": open each row's list and choose Human")
        if comp_rows:
            fixes.append("rows " + ", ".join(map(str, comp_rows)) + ": choose Computer")
        return fixes + [f"any row after row {len(want)}: choose Closed"]
    fixes = []
    for i, kind in enumerate(kinds):
        if i >= len(want):
            fixes.append(f"row {i + 1} ({SLOT_SHOWN.get(kind, kind)}): open its list and choose Closed")
        elif i == 0:
            if want[0] == "computer" and kind != "computer":
                fixes.append(f"row 1 ({SLOT_SHOWN.get(kind, kind)}): open its list and choose Computer")
        elif kind != want[i]:
            fixes.append(f"row {i + 1} ({SLOT_SHOWN.get(kind, kind)}): open its list and choose "
                         f"{choose[want[i]]}")
    for i in range(len(kinds), len(want)):
        fixes.append(f"ADD PLAYER, then row {i + 1}: choose {choose[want[i]]}")
    return fixes


def setup_help(failed: dict, args: argparse.Namespace) -> list[str]:
    """What the person does to finish a setup that stopped at `failed["step"]`,
    each line one thing to do in Civ VI, ending with START GAME."""
    want = wanted_slots(args.players, wanted_human_slots(args))
    rows = row_difficulties(args)
    labels = [play._setup_option_label(row) for row in rows]
    said = (f"every row's Difficulty: {labels[0]}" if len(set(rows)) == 1 else
            "Difficulty, row by row: " + ", ".join(labels))
    room = seat_fixes(failed.get("kinds"), want)
    steps = {
        "menu": [f"main menu -> Multiplayer -> Hot Seat; set Map {play._setup_option_label(args.map)}, "
                 f"Map Size {play._setup_option_label(args.map_size)}, Game Speed "
                 f"{play._setup_option_label(args.speed)}; Confirm Settings", *seat_fixes(None, want), said],
        "settings": [*(f"on the setup page: {problem}" for problem in failed.get("problems") or []),
                     "Confirm Settings", *seat_fixes(None, want), said],
        "seats": [*room, said],
        "difficulty": [f"{said} (its list, right of the leader)"],
        "start": [],
        "load": ["on the Hot Seat setup page: Load Game -> " + RESUME_STEM + " -> Load Game"],
    }.get(failed.get("step"), [*seat_fixes(None, want), said])
    return [*steps, "START GAME (the orb at the bottom)"]


DIFFICULTY_LABELS = {_norm(play._setup_option_label(d)) for d in play.LADDER}


def difficulty_cells(rows: list[dict], bounds: tuple) -> list[dict]:
    """Each seat's Difficulty cell, top to bottom, paired with its seat row."""
    x, _, w, _ = bounds
    cells = [r for r in rows if r["norm"] in DIFFICULTY_LABELS
             and x + 0.52 * w <= r["x"] <= x + 0.72 * w]
    out = []
    for seat in slot_rows(rows, bounds):
        near = [c for c in cells if abs(c["y"] - seat["y"]) <= 14]
        if near:
            out.append(min(near, key=lambda c: abs(c["y"] - seat["y"])))
    return out


def dropdown_picks(listed: list[dict], cells: list[dict], cell: dict, want: str,
                   height: int) -> list[dict]:
    """The open list's `want` entries: near the clicked cell, and not another
    seat's own cell showing the same word (measured: King on the row above
    read as the list's King, and the click landed there). A cell that showed
    another word is under the list, and what is read there is the list's: its
    Prince covers the cell two rows down."""
    def is_cell(row: dict) -> bool:
        return any(c["norm"] == row["norm"] and abs(row["x"] - c["x"]) <= 6
                   and abs(row["y"] - c["y"]) <= 4 for c in cells)
    return [r for r in find(listed, want) if abs(r["x"] - cell["x"]) < 90
            and 4 < abs(r["y"] - cell["y"]) <= 0.2 * height and not is_cell(r)]


def wrong_difficulties(rows: list[dict], bounds: tuple, wants: list[str],
                       cells: list[dict]) -> list[tuple[dict, str]] | None:
    """The cells that do not show their own row's word, each with the word it
    should show. None when that cannot be told yet: no cell was read, or the
    rows differ and not every one was read (an unread row would hand each
    later cell its neighbour's word)."""
    if len(set(wants)) > 1 and not len(cells) == len(slot_rows(rows, bounds)) == len(wants):
        return None
    return [(c, want) for c, want in zip(cells, wants) if c["norm"] != want] if cells else None


def set_difficulties(run_dir: Path, bounds: tuple, difficulties: list[str], log: Log) -> bool:
    """Set every seat's Difficulty (hotseat difficulty is per player; the setup
    page has no game row for it) and read the column back. `difficulties` is
    each row's, top to bottom (`row_difficulties`)."""
    labels = [play._setup_option_label(difficulty) for difficulty in difficulties]
    wants = [_norm(label) for label in labels]
    _, _, _, h = bounds
    missed = 0
    # A mixed table opens a list for every row that differs, so it gets more tries.
    for step in range(1, 16 + 2 * (len(set(wants)) > 1) * len(wants)):
        _, rows = read_screen(run_dir, f"difficulty-{step}")
        cells = difficulty_cells(rows, bounds)
        wrong = wrong_difficulties(rows, bounds, wants, cells)
        if wrong == []:
            log("[setup] every seat at " + labels[0] + ", verified" if len(set(wants)) == 1 else
                "[setup] each seat at its own Difficulty, verified: " + ", ".join(labels))
            return True
        if wrong is None:
            time.sleep(1.5)
            continue
        # A list whose entry lay over a cell showing the same word gave no pick:
        # another row first, which changes what that cell shows.
        cell, want = wrong[missed % len(wrong)]
        click(log, (cell["x"] + 20, cell["y"]))
        time.sleep(1.2)
        _, listed = read_screen(run_dir, f"difficulty-{step}-open")
        picks = dropdown_picks(listed, cells, cell, want, h)
        if not picks:
            log(f"[setup] the difficulty list did not offer {want!r}; closing it")
            missed += 1
            play.macos_input.press_key("escape")
            time.sleep(0.8)
            continue
        pick = min(picks, key=lambda r: abs(r["y"] - cell["y"]))
        click(log, (pick["x"], pick["y"]))
        time.sleep(1.2)
    log("[setup] could not set the rows' Difficulty to " + ", ".join(labels))
    return False


#: How long a press of START GAME on a loaded save is given before the room is
#: read again. A save keeps the staging room up while it loads: on 2026-12-29 ten
#: presses 6 s apart never started one, and one press left alone did
#: (Series 5 game 8, from turn 40).
SAVE_START_WAIT = 40.0
SAVE_START_ATTEMPTS = 6


def start_game(run_dir: Path, bounds: tuple, log: Log, attempts: int = 10,
               wait: float = 6.0) -> bool:
    """Press START GAME (the orb above its label) and see the staging room go.

    Gone is something read, never something not read. Live 2026-11-27
    (duel-dev-20261127T0643Z, load average 40): System Events did not answer
    the window query, the read came back with no text at all, the empty read
    was taken for a staging room that had gone, and the harness sat on "game
    starting" with START GAME never pressed. So the room has gone only when a
    screen that could be read shows neither label after a press; an unreadable
    one is read again, and the game is brought to the front before each read
    (a staging room behind a Terminal reads as that Terminal).
    """
    _, _, _, h = bounds
    pressed = 0
    for attempt in range(1, attempts + 1):
        wait_for_hands_off(log)
        play.ensure_game_frontmost()
        _, rows = read_screen(run_dir, f"start-{attempt}", bounds)
        if not rows:
            log(f"[setup] the screen could not be read (START GAME, attempt {attempt}); "
                "reading it again")
            time.sleep(3.0)
            continue
        label = find(rows, "START GAME")
        if not label:
            if pressed and not find(rows, "STAGING ROOM"):
                return True
            time.sleep(2.0)
            continue
        x, y = label[0]["x"], label[0]["y"]
        click(log, (x, y) if pressed % 2 else (x, y - int(0.02 * h)))
        pressed += 1
        time.sleep(wait)
    _, rows = read_screen(run_dir, "start-final", bounds)
    return bool(rows and pressed) and not find(rows, "STAGING ROOM") \
        and not find(rows, "START GAME")


#: A started game's first event is due well inside this many seconds; with
#: none, the staging room is looked at again (`press_start_again`).
START_CHECK_SECONDS = 60.0
#: With no game yet this long after the setup (or after the person was handed
#: it), the screen is looked at and what to do is said (`not_started_advice`).
NOT_STARTED_S = 300.0
NOT_STARTED_HANDED_S = 120.0


def hand_over_setup(args: argparse.Namespace, failed: dict, log: Log, tell=None) -> list[str]:
    """The setup stopped short: tell the person, in the terminal, the log and a
    notification, exactly what is left to click, step by step, from where it
    stopped. Before 2026-11-28 this said "make Players 2-N 'Human'" whatever
    the room held: the six-player room that night held a Computer row and an
    extra Open row, and the person had no idea what to do (10.5 minutes from
    launch to turn 1, finished by hand from another session)."""
    steps = setup_help(failed, args)
    listed = "\n".join(f"  {i}. {step}" for i, step in enumerate(steps, 1))
    print(f"\a\nThe setup could not finish by itself. In Civ VI, please:\n{listed}\n"
          "CIVVIS takes its seats the moment the game starts; this window says so.\n", flush=True)
    log("setup handed to the person: " + "; ".join(steps))
    if not getattr(args, "no_notify", False):
        (tell or notify)("CIVVIS: please finish the setup in Civ VI", "; ".join(steps)[:220])
    return steps


def not_started_advice(run_dir: Path, args: argparse.Namespace, waited_s: float) -> str:
    """No game yet: what the screen shows, and what to do about it. Read only
    (nothing clicked or brought forward), and not while someone is at the
    keyboard. Replaces "no hand-over event five minutes after START GAME; is
    the game up?", which nobody could act on."""
    waited = f"{waited_s / 60:.0f} min"
    if operator_presence.operator_active(5.0):
        return f"the game has not started after {waited}; the screen was not read (the Mac is in use)"
    bounds, rows = read_screen(run_dir, "not-started")
    want = wanted_slots(args.players, wanted_human_slots(args))
    if bounds is None:
        return (f"the game has not started after {waited} and Civ VI's window was not found: is it "
                "still running? `civ6-hotseat.sh --stop --quit-game` and the same command again "
                "starts over")
    if find(rows, "STAGING ROOM") or find(rows, "START GAME"):
        kinds = [seat["slot"] for seat in slot_rows(rows, bounds)]
        fixes = seat_fixes(kinds, want) if kinds else []
        if kinds and not fixes:
            return f"the staging room reads right ({len(kinds)} seats): press START GAME"
        return ("the staging room is still up: " + "; ".join(fixes or setup_help({"step": "seats"}, args)[:-1])
                + "; then START GAME")
    if find(rows, "Confirm Settings"):
        return ("Civ VI is on the Hot Seat setup page: " + "; ".join(setup_help({"step": "settings"}, args)))
    if find(rows, "Multiplayer") or find(rows, "Single Player"):
        free = host_strain().get("memory_free_gb")
        return ("Civ VI is at its main menu: the game did not start, or it closed back to the menu"
                + (f" (memory free now: {free:.1f} GB; Civ VI needs about {CIV_MEMORY_GB - 1:.0f})"
                   if free is not None else "")
                + ". Start over: `civ6-hotseat.sh --stop --quit-game`, then the same command again")
    if find(rows, "Loading", exact=False) or find(rows, "Please Wait", exact=False):
        return f"Civ VI is still loading the game after {waited}"
    return (f"the game has not started after {waited}, and the screen shows neither the staging "
            "room, the setup page nor the main menu: bring Civ VI to the front and look at it")


def press_start_again(run_dir: Path, log: Log, waited_s: float) -> bool:
    """The backstop behind `start_game`: no event from the game a minute after
    START GAME, so look, and press it if the staging room is still up (a press
    that only brought the window forward, a read that was wrong). Whether it
    pressed."""
    if operator_presence.operator_active(3.0):
        return False
    play.ensure_game_frontmost()
    bounds, rows = read_screen(run_dir, "start-again")
    label = find(rows, "START GAME")
    if bounds is None or not label:
        return False
    log(f"[setup] the staging room is still up {waited_s:.0f}s after START GAME; pressing it again")
    click(log, (label[0]["x"], label[0]["y"] - int(0.02 * bounds[3])))
    return True


#: Where Civ VI keeps hotseat saves (`auto/` holds its autosaves). A save to
#: resume is copied here under one constant name and dated as the newest save
#: (`stage_save`), so the Load Game list, sorted by Last Modified, shows it at
#: the top, where the screen reader finds it without scrolling or filters.
HOTSEAT_SAVES = env.saves_dir() / "Hotseat"
RESUME_STEM = "civvis-hotseat-resume"


def hotseat_saves(directory: Path = HOTSEAT_SAVES) -> list[Path]:
    """Every hotseat save, newest first: the mod's own (`<tag>-T<turn>`),
    Civ VI's autosaves, and the person's quicksave (Saves/Hotseat/quick/,
    which a person who presses Quick Save before quitting means to go on from:
    the live 6-player game of 2026-11-28 made one at 21:44)."""
    saves = []
    for pattern in ("*.Civ6Save", "auto/*.Civ6Save", "quick/*.Civ6Save"):
        for path in directory.glob(pattern):
            try:
                if path.is_file() and path.stem != RESUME_STEM:
                    saves.append((path.stat().st_mtime, path))
            except OSError:
                continue
    return [path for _, path in sorted(saves, key=lambda pair: pair[0], reverse=True)]


def newest_save(directory: Path = HOTSEAT_SAVES) -> Path | None:
    saves = hotseat_saves(directory)
    return saves[0] if saves else None


#: In each run directory: the game as that run plays it, every setting below
#: (`table_settings`). A later `--resume` of one of its saves reads it back.
TABLE = "table.json"
#: What a saved game is: the table, how it was set up, the person's leader.
#: No flag changes a saved game, so these always come from the run that made
#: the save (a differing flag is said and not used). The wrapper that starts a
#: person's games passes `--players 2 --map-size MAPSIZE_DUEL` before every
#: command, `--resume` too, so a flag here is not always a person's choice.
SAVE_OWN = ("players", "map", "map_size", "speed", "difficulty", "rival_difficulty", "leader",
            "victories_off", "agent_cheat_level", "firaxis_cheat_level", "rival_mods",
            "free_for_all", "civvis_slots", "league")
#: What the first run chose for the game: brought back unless asked again.
CHOICES = ("name", "agents", "civvis_seats", "firaxis_seats", "auto_human", "victory", "max_turns",
           "save_every", "no_cover", "keep_handover", "cover_sound", "no_cover_timer",
           "no_cover_queue", "play_flags", "person_board", "series", "game")
#: How far back a `--resume` looks for the run that made a save.
RUNS_LOOKED_AT = 60
#: A save is read this far for the names its seats carry (they stand in the
#: first ~170 KB of a 6-player save).
SAVE_HEAD_BYTES = 1 << 20
#: A CIVVIS seat's name as a save holds it (`seat_name`); the mod's own name,
#: "CIVVIS Control", is in every save too and is not a seat.
SAVED_SEAT_NAME = re.compile(rb"CIVVIS (?:jack \d+|[A-Z][A-Za-z]+)")
# A resumed game can still carry the name it had when it was created.
SAVED_AGENT_IDS = {f"CIVVIS {handle}": agent for agent, handle in AGENT_HANDLES.items()}
SAVED_AGENT_IDS["CIVVIS HolyRoller"] = "holy"
SAVED_AGENT_IDS["CIVVIS TouristTrap"] = "tourist"
SAVED_AGENT_IDS["CIVVIS MoonshotMaven"] = "moonshot"


def firaxis_levels_from_config(config: dict, players: int, civvis_seats: int | None) -> list[int] | None:
    """`--firaxis-cheat-level` as the installed config holds it: one level per
    Firaxis row in row order, or None when no row was raised."""
    raised = config.get("HotseatFiraxisCheatLevels") or {}
    if not raised:
        return None
    if civvis_seats:
        ours = {int(seat) for seat in config.get("HotseatSeats") or range(civvis_seats)}
        rows = [seat for seat in range(players) if seat not in ours]
    else:
        first = len(config.get("HotseatSeats") or []) + 1
        rows = list(range(first, players))
    return [raised.get(str(seat), 0) for seat in rows]


def settings_from_config(config: dict) -> dict:
    """The game's settings from the mod's installed config (`config.json`), for
    a run from before `table.json`. Only what the config holds is returned."""
    players, civvis_seats = attached_table(config)
    agents = config.get("HotseatSeatAgents") or {}
    raw_slots = config.get("HotseatCivvisSlots")
    slots = ([int(s) for s in raw_slots] if isinstance(raw_slots, list) and raw_slots
             else ([int(s) for s in config.get("HotseatSeats") or []] if civvis_seats else None))
    ordered_agent_seats = (
        [str(s) for s in slots if str(s) in agents] if slots is not None
        else sorted(agents, key=int)
    )
    cheat_seats = slots if slots is not None else list(config.get("HotseatSeats", []))
    settings = {
        "tag": config.get("RunTag"),
        "players": players, "civvis_seats": civvis_seats,
        "civvis_slots": slots,
        "auto_human": (None if not config.get("HotseatStubSeats")
                       else "gated" if config.get("HotseatHumanSeats") else "stub"),
        "map": config.get("MapScript"), "map_size": config.get("MapSize"),
        "speed": config.get("GameSpeed"),
        "difficulty": config.get("PlayerDifficulty") or config.get("Difficulty"),
        "rival_difficulty": config.get("HotseatRivalDifficulty"),
        # A quick game's "row" levels are its rows' Difficulty, which the save
        # carries: nothing to ask for again.
        "agent_cheat_level": [level if isinstance(level, int) else 0 for level in (
            (config.get("HotseatAgentCheatLevels") or {}).get(str(seat), 0)
            for seat in cheat_seats)],
        "firaxis_cheat_level": firaxis_levels_from_config(config, players, civvis_seats),
        "leader": config.get("Leader") or None,
        "victories_off": list(config.get("VictoriesOff") or []),
        "rival_mods": list(config.get("RivalMods") or []),
        "free_for_all": bool(config.get("HotseatFreeForAll")),
        "league": config.get("League"),
        "name": config.get("HotseatPersonName") or None,
        "agents": [agents[seat] for seat in ordered_agent_seats] or None,
        "victory": config.get("VictoryLane"),
        "max_turns": config.get("MaxTurns"),
        "save_every": config.get("HotseatSaveEvery"),
        **dict(zip(("series", "game"), config.get("HotseatSeriesGame") or ())),
        "no_cover": not config.get("HotseatCover"),
        "keep_handover": not config.get("HotseatAutoStart"),
        "cover_sound": config.get("HotseatCoverSound"),
        "no_cover_timer": not config.get("HotseatCoverTimer"),
        "no_cover_queue": not config.get("HotseatCoverQueue"),
        "started": config.get("HotseatStarted") or None,
        "names": dict(config.get("HotseatNames") or {}),
    }
    # A value the config did not carry is not a setting; `None` is one only
    # where it means something (a random leader, no name, jack everywhere).
    meaningful = {"leader", "name", "agents", "civvis_seats", "auto_human", "started"}
    return {key: value for key, value in settings.items()
            if value is not None or key in meaningful}


def table_settings(args: argparse.Namespace, began: dict, resumed: dict | None = None) -> dict:
    """What `TABLE` keeps: every setting a resumed game takes back, the seats'
    names in the game (how a save is told to be this run's), and when the
    game began."""
    settings = {key: getattr(args, key, None) for key in SAVE_OWN + CHOICES}
    civvis_seats = getattr(args, "civvis_seats", None)
    seats = jack_seats(args.players, civvis_seats, firaxis_of(args), civvis_slots_of(args))
    if civvis_seats:
        settings["civvis_slots"] = list(seats)
    settings.update({
        "tag": args.tag, "started": began.get("started"),
        "names": {str(seat): seat_name(i, getattr(args, "agents", None) and agent)
                  for i, (seat, agent) in enumerate(seat_agents(args, seats).items(), 1)},
    })
    if args.auto_human:
        settings["names"][str(HUMAN_SEAT)] = "Test stub"
    if resumed:
        settings["resumed_from"] = resumed.get("from")
    return settings


def run_settings(run_dir: Path) -> dict | None:
    """A run's game: its `table.json`, or for an older run what its
    `config.json` says. None when the run directory holds neither."""
    try:
        table = json.loads((run_dir / TABLE).read_text(encoding="utf-8"))
        if isinstance(table, dict):
            return table
    except (OSError, ValueError):
        pass
    try:
        config = json.loads((run_dir / "config.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(config, dict) or not config.get("Hotseat"):
        return None
    return settings_from_config(config)


def save_head(save: Path) -> bytes:
    try:
        with save.open("rb") as handle:
            return handle.read(SAVE_HEAD_BYTES)
    except OSError:
        return b""


def save_seat_names(head: bytes) -> list[str]:
    """The CIVVIS seats' names a save holds, in the order they stand there
    (not seat order: the save keeps them in a table of its own)."""
    seen: list[str] = []
    for found in SAVED_SEAT_NAME.findall(head):
        name = found.decode("ascii", "replace")
        if name != "CIVVIS Control" and name not in seen:
            seen.append(name)
    return seen


def save_is_of(head: bytes, settings: dict) -> bool:
    """Whether a save is this run's game: every name the run gave a seat, the
    person's included, is in it. A run that names no seat cannot be told."""
    names = [str(name) for name in (settings.get("names") or {}).values() if name]
    person = settings.get("name")
    if person and str(person).encode("utf-8") not in head:
        return False
    for name in names:
        if name.encode("utf-8") in head:
            continue
        agent = SAVED_AGENT_IDS.get(name)
        if not agent or not any(key == agent and label.encode("utf-8") in head
                                for label, key in SAVED_AGENT_IDS.items()):
            return False
    return bool(names or person)


#: A save the mod made: `<tag>-T<turn>` (`HotseatSaveName`, `HotseatSaveEvery`).
MOD_SAVE = re.compile(r"^(?P<tag>.+)-T\d{3,}$")
#: How long after its start a run that left no summary.json (killed, or still
#: playing) is still taken to be the game a nameless autosave was written in.
NAMELESS_SAVE_RUN_SECONDS = 12 * 3600


def save_run(save: Path, root: Path | None = None) -> Path | None:
    """The run that played the game a save is of.

    A save the mod made carries its run's tag. An autosave or a quicksave
    carries none, so it is the newest run that had started when the save was
    written and whose seat names the save holds: one game runs on a Mac at a
    time (`gamelock`), and a run whose game never got going names seats no
    save of it holds."""
    root = RUN_ROOT if root is None else root
    tagged = MOD_SAVE.match(save.stem)
    if tagged and run_settings(root / tagged["tag"]) is not None:
        return root / tagged["tag"]
    try:
        written = save.stat().st_mtime
    except OSError:
        return None
    runs = []
    for config in root.glob("*/config.json"):
        try:
            began = config.stat().st_mtime
        except OSError:
            continue
        if began <= written + 5:
            runs.append((began, config.parent))
    head = save_head(save)
    newest_first = sorted(runs, key=lambda pair: pair[0], reverse=True)[:RUNS_LOOKED_AT]
    for _, run_dir in newest_first:
        settings = run_settings(run_dir)
        if settings is not None and save_is_of(head, settings):
            return run_dir
    if save_seat_names(head):
        return None
    # A game's first autosave is written before the seats' names are in it
    # (2026-11-28: the `diag-lose` check game's turn-1 AutoSave_0001 held none,
    # its AutoSave_0002 on did), so no run's names can claim it, and a person's
    # bare `--resume` took a test's turn 1 for their own game. One game runs on
    # this Mac at a time: a save with no names is the game of the run that was
    # playing when it was written, the newest to have started, unless that run
    # had already ended (its summary.json is older than the save).
    for began, run_dir in newest_first:
        if run_settings(run_dir) is None:
            continue
        try:
            ended = (run_dir / "summary.json").stat().st_mtime
        except OSError:
            ended = None
        if ended is not None and ended + 5 < written:
            return None
        if ended is None and written - began > NAMELESS_SAVE_RUN_SECONDS:
            return None
        return run_dir
    return None


def persons_game(settings: dict | None) -> bool:
    """A run a person played (not a test stub's, not an unattended table)."""
    return bool(settings) and not settings.get("civvis_seats") and not settings.get("auto_human")


#: Civ VI's own autosave name; its number is the game turn.
AUTOSAVE = re.compile(r"^AutoSave_(?P<turn>\d+)$")


def keep_last_autosave(run_dir: Path, tag: str, directory: Path | None = None) -> Path | None:
    """Copy a person's game's newest autosave to `<tag>-T<turn>` beside the
    mod's own saves, and return the copy (None when there is nothing to keep).

    Civ VI moves a game's autosaves into `auto/prev/` when the next game starts
    and drops them when the one after starts. Check games run on this Mac
    between a person's games, so the owner's duel of 2026-11-28 (quit on turn
    31) had lost its turn-31 autosave two check games later, and a bare
    `--resume` could only go back to the mod's turn-30 save. The copy carries
    the run's tag, so `save_run` and `--resume` know it as this game."""
    directory = HOTSEAT_SAVES if directory is None else directory
    # Only a run of this Mac's run root, so a test's run in a temporary
    # directory never copies the player's real autosaves.
    if run_dir.parent != RUN_ROOT or not persons_game(run_settings(run_dir)):
        return None
    try:
        began = (run_dir / "config.json").stat().st_mtime
    except OSError:
        return None
    newest = None
    for path in (directory / "auto").glob("AutoSave_*.Civ6Save"):
        named = AUTOSAVE.match(path.stem)
        try:
            written = path.stat().st_mtime
        except OSError:
            continue
        if named and written >= began and (newest is None or written > newest[0]):
            newest = (written, int(named["turn"]), path)
    if newest is None:
        return None
    _, turn, path = newest
    if save_run(path, run_dir.parent) != run_dir:
        return None
    kept = directory / f"{tag}-T{turn:03d}.Civ6Save"
    if kept.exists():
        return None
    shutil.copy2(path, kept)
    return kept


def keep_persons_autosave(run_dir: Path, tag: str, log) -> None:
    try:
        kept = keep_last_autosave(run_dir, tag)
    except Exception as error:  # noqa: BLE001 - the run's ending must finish
        log(f"could not keep the game's last autosave: {error}")
        return
    if kept is not None:
        log(f"kept the game's last autosave as {kept.name}: Civ VI drops a game's autosaves "
            f"two games later, and a bare --resume goes on from it")


def resume_save(requested: str, person: bool, directory: Path | None = None,
                root: Path | None = None) -> tuple[Path | None, list[Path]]:
    """The save `--resume` loads, and the newer saves passed over for it.

    `--resume PATH` is that save. A bare `--resume` is the newest, except that
    a person's command passes over a save a test or an unattended table made
    (other sessions on this Mac rehearse hotseat games between a person's):
    it goes on from that person's newest game instead."""
    if requested != "latest":
        return Path(requested).expanduser(), []
    saves = hotseat_saves(HOTSEAT_SAVES if directory is None else directory)
    if not person:
        return (saves[0] if saves else None), []
    passed = []
    for save in saves[:RUNS_LOOKED_AT]:
        run_dir = save_run(save, root)
        settings = run_settings(run_dir) if run_dir else None
        if settings is None or persons_game(settings):
            return save, passed
        passed.append(save)
    return (saves[0] if saves else None), []


def flag(key: str) -> str:
    return "--" + key.replace("_", "-")


def shown(key: str, value) -> str:
    if isinstance(value, list):
        return ",".join(str(v) for v in value) or "none"
    return str(value)


def restore_resumed(args: argparse.Namespace, typed: set[str], save: Path,
                    root: Path | None = None) -> tuple[list[str], bool]:
    """Give `args` the game the save is of, from the run that played it.

    The save's own settings (`SAVE_OWN`) always; the first run's choices
    (`CHOICES`) wherever the command did not ask again (`typed`). Returns what
    to say, and whether the resume can go ahead."""
    run_dir = save_run(save, root)
    settings = run_settings(run_dir) if run_dir is not None else None
    if settings is None:
        return gone_record(args, typed, save, root)
    said = []
    unused = []
    for key in SAVE_OWN:
        if key not in settings and key not in ("agent_cheat_level", "firaxis_cheat_level"):
            continue
        value = settings.get(key)
        current = getattr(args, key, None)
        if key in typed and normalised(key, current) != value:
            unused.append(f"{flag(key)} {shown(key, current)} "
                          f"(the game has {shown(key, value)})")
        setattr(args, key, raw(key, value))
    asked = []
    for key in CHOICES:
        if key not in settings:
            continue
        if key in typed:
            if normalised(key, getattr(args, key)) != settings[key]:
                asked.append(flag(key))
            continue
        setattr(args, key, raw(key, settings[key]))
    # The save's table is the table: `--duel`'s two seats and Duel map are not
    # this game's unless they already were.
    if getattr(args, "duel", False) and (args.players, args.map_size) != (2, "MAPSIZE_DUEL"):
        unused.append(f"--duel (the game has {args.players} players on {args.map_size})")
    args.duel = False
    args.resumed = {"from": run_dir.name, "started": settings.get("started"), "save": str(save)}
    seats = jack_seats(int(args.players), args.civvis_seats, firaxis_of(args), civvis_slots_of(args))
    agents = normalised("agents", args.agents) or []
    table = ", ".join(f"seat {seat} {agents[i] if i < len(agents) else STRATEGY}"
                      for i, seat in enumerate(seats))
    if args.civvis_seats or args.auto_human:
        who = "nobody's seat (" + ("a test stub" if args.auto_human else "CIVVIS on every seat") + ")"
    elif args.name:
        who = f"{args.name} as {args.leader or 'a random leader'}, recorded for the people's Elo"
    else:
        who = (f"you as {args.leader or 'a random leader'}; no name, so not recorded for the "
               "people's Elo")
    said.append(f"resuming {save.name}, the game of {run_dir.name}"
                + (f" (begun {settings['started']})" if settings.get("started") else "")
                + f". Restored: {args.players} players on {args.map} {args.map_size}, "
                  f"{args.speed}, {difficulty_words(args)}; {who}; {table}"
                + (f"; as asked now: {', '.join(asked)}" if asked else ""))
    if unused:
        said.append("not used, the save decides them: " + "; ".join(unused))
    return said, True


def normalised(key: str, value):
    """A flag's value as `table.json` keeps it (`--agents`, `--victories-off`
    and `--rival-mods` are comma lists on the command line)."""
    if key == "agents" and isinstance(value, str):
        return [part.strip().lower() for part in value.split(",") if part.strip()] or None
    if key == "victories_off" and isinstance(value, str):
        return [part.strip().upper() for part in value.split(",") if part.strip()]
    if key == "rival_mods" and isinstance(value, str):
        return sorted({part.strip() for part in value.split(",") if part.strip()})
    if key == "civvis_slots" and isinstance(value, str):
        try:
            return [int(part.strip()) for part in value.split(",") if part.strip()] or None
        except ValueError:
            return value
    if key == "leader" and isinstance(value, str) and value.lower() == play.RANDOM_LEADER:
        return None
    return value


def raw(key: str, value):
    """A kept value as the command line gives it, for `main` to read on."""
    if key in ("agents", "victories_off", "rival_mods") and isinstance(value, list):
        return ",".join(value) or (None if key == "agents" else "")
    if key == "civvis_slots" and isinstance(value, list):
        return ",".join(str(v) for v in value) or None
    return value


def gone_record(args: argparse.Namespace, typed: set[str], save: Path,
                root: Path | None) -> tuple[list[str], bool]:
    """A save no run on this Mac recorded (its run directory was removed, or
    the save came from elsewhere): played as the command says, when the
    command's table fits the save; otherwise stopped, saying what to type."""
    if any((getattr(args, "agent_cheat_level", None) or [])
           + (getattr(args, "firaxis_cheat_level", None) or [])):
        return ["AI bonus levels are fixed when a game starts. This save has no local "
                "CIVVIS table record to restore them from."], False
    args.resumed = {"from": None, "started": None, "save": str(save)}
    names = save_seat_names(save_head(save))
    players = 2 if args.duel else args.players
    seats = len(jack_seats(players, players if args.self_play else args.civvis_seats,
                           firaxis_of(args)))
    where = RUN_ROOT if root is None else root
    if names and len(names) != seats:
        guess = [SAVED_AGENT_IDS.get(name, STRATEGY) for name in names]
        return [f"⚠ no run in {where} recorded the game in {save.name}, so who plays which "
                f"seat is not known, and the save has {len(names)} CIVVIS seats "
                f"({', '.join(names)}) where this command plays {seats}. Resume it with its "
                "table spelled out, seat 1 first, in the order you set it up, e.g.:\n"
                f"    civ6-hotseat.sh --resume {shlex.quote(str(save))} --players {len(names) + 1} "
                f"--agents {','.join(guess)} --name YOU"], False
    agents = getattr(args, "agents", None) or (STRONGEST if args.duel else STRATEGY)
    return [f"⚠ no run in {where} recorded the game in {save.name}: it is played as this "
            f"command says ({players} players, agents {shown('agents', agents)}"
            + (f", name {args.name}" if args.name else
               "; no --name, so it is not recorded for the people's Elo") + ")"], True


def stage_save(save: Path, directory: Path = HOTSEAT_SAVES) -> Path:
    """The save to resume, copied under `RESUME_STEM` as the newest save here.

    Civ VI's Load Game list is sorted by Last Modified, and `load_saved_game`
    reads only the rows on screen. Until 2026-11-28 the copy kept the save's
    own time (`shutil.copy2`): `--resume .../hotseat-20261128T045523Z-T030`
    (trade-live-2b) staged a copy dated 23:38 the night before, 23 newer saves
    filled the visible list above it, and the save never loaded. So the copy
    is dated now, or just after the newest save if one is dated later still."""
    directory.mkdir(parents=True, exist_ok=True)
    staged = directory / f"{RESUME_STEM}.Civ6Save"
    if save.resolve() != staged.resolve():
        shutil.copyfile(save, staged)
    newest = 0.0
    for other in hotseat_saves(directory):
        try:
            newest = max(newest, other.stat().st_mtime)
        except OSError:
            continue
    stamp = max(time.time(), newest + 1.0)
    os.utime(staged, (stamp, stamp))
    return staged


def clear_crash_alert(log: Log) -> None:
    """Press Ignore on macOS's "Civilization VI quit unexpectedly".

    The alert of the game that crashed stays above the next one. In the filmed
    game `rhai5-ffa-20261229T191612Z` (turn 90) it covered the names in the
    Load Game list, the staged save was never found, and Civ VI could not be
    quit by its own menu either. Only alerts that tell of a crash are touched,
    and never by Reopen or Report. Never raises: the setup goes on without it."""
    try:
        for alert in computer_control.dismiss_modals(crashes_only=True):
            log(f"[setup] a crash alert was over the game: {alert.get('action')}")
    except Exception as error:  # noqa: BLE001 — best effort, see above
        log(f"[setup] crash alerts could not be looked for: {error}")


def load_saved_game(run_dir: Path, bounds: tuple, log: Log) -> bool:
    """From the Hot Seat setup page: Load Game -> the staged save -> Load Game."""
    _, rows = read_screen(run_dir, "load-open")
    button = find(rows, "Load Game")
    if not button:
        log("[setup] the setup page shows no Load Game button")
        return False
    click(log, (button[0]["x"], button[0]["y"]))
    time.sleep(3.0)
    for attempt in range(1, 6):
        shot = run_dir / "setup" / f"load-{attempt}.png"
        _, rows = read_screen(run_dir, f"load-{attempt}")
        row = find(rows, RESUME_STEM, exact=False)
        if not row:
            clear_crash_alert(log)
            time.sleep(2.0)
            continue
        click(log, (row[0]["x"], row[0]["y"]))
        time.sleep(1.5)
        play.screenshot(shot)
        actions = play._observed_label_points(shot, "Load Game", bounds,
                                              strip=play.LOAD_GAME_ACTION_STRIP)
        low = [p for p in actions if p[1] >= bounds[1] + 0.75 * bounds[3]]
        if not low:
            time.sleep(1.5)
            continue
        click(log, max(low, key=lambda p: p[1]))
        time.sleep(5.0)
        _, rows = read_screen(run_dir, f"load-{attempt}-after")
        if find(rows, "START GAME") or find(rows, "STAGING ROOM"):
            return True
    log("[setup] the staged save never loaded into the staging room")
    return False


#: A second pass at the seats after the first gave up: the room is read anew at
#: every step, so a pass that ran out of tries on one row can still finish.
SEAT_RETRY_STEPS = 12


def set_up_game(run_dir: Path, args: argparse.Namespace, log: Log) -> bool:
    """Set the game up through Civ VI's menus. When a step cannot be finished,
    `args.setup_failed` says which (`step`) and, for the seats, how the room
    last read (`kinds`), for the person to finish it from (`setup_help`)."""
    args.setup_failed = None
    LAST_ROOM["kinds"] = None

    def failed(step: str, **more) -> bool:
        args.setup_failed = {"step": step, **more}
        return False

    bounds = open_hotseat_setup(run_dir, log)
    if bounds is None:
        log("[setup] never reached the Hot Seat setup page")
        return failed("menu")
    if args.resume_save is not None:
        if not load_saved_game(run_dir, bounds, log):
            return failed("load")
        _, rows = read_screen(run_dir, "resume-staging")
        kinds = [s["slot"] for s in slot_rows(rows, bounds)]
        log(f"[setup] the save's seats: {kinds}")
        if len(kinds) != args.players or any(k not in ("host", "player") for k in kinds):
            log(f"[setup] ⚠ the save does not read as {args.players} hotseat humans; "
                "the CIVVIS seats are the seats after yours")
        if not start_game(run_dir, bounds, log, attempts=SAVE_START_ATTEMPTS, wait=SAVE_START_WAIT):
            log("[setup] START GAME did not start the saved game")
            return failed("start")
        log("[setup] saved game starting")
        return True
    _, rows = read_screen(run_dir, "host-settings")
    problems = check_host_settings(rows, args)
    if problems:
        log("[setup] the setup page is not what was asked: " + "; ".join(problems))
        return failed("settings", problems=problems)
    log("[setup] setup page verified: " + ", ".join(
        f"{label} {value_beside(rows, label)}" for label in ("Game Speed", "Map", "Map Size")))
    confirm = find(rows, "Confirm Settings")
    click(log, (confirm[0]["x"], confirm[0]["y"]))
    time.sleep(4.0)
    humans = wanted_human_slots(args)
    if not seat_the_players(run_dir, bounds, args.players, log, humans=humans):
        # Once more, shorter, from where the room now is (each step reads it
        # again), with the pointer off the rows: tonight's room sat on one row
        # whose list did not open for 20 tries (hotseat-20261128T031456Z).
        log("[setup] seating the players once more")
        play.park_setup_pointer(bounds)
        if not seat_the_players(run_dir, bounds, args.players, log, humans=humans,
                                steps=SEAT_RETRY_STEPS, first=30):
            return failed("seats", kinds=LAST_ROOM["kinds"])
    if not set_difficulties(run_dir, bounds, row_difficulties(args), log):
        return failed("difficulty")
    if getattr(args, "hold_start", False):
        log("[setup] staging room ready; HOLDING for the person: set Teams, then START GAME")
        print("\a\nStaging room is set. Set the Team column, then press START GAME.\n",
              flush=True)
        return True
    if not start_game(run_dir, bounds, log):
        log("[setup] START GAME did not start the game")
        return failed("start")
    log("[setup] game starting")
    return True


# ------------------------------------------------------------- the turn loop

class Journal:
    """New complete lines of one events.jsonl (skips idle open and 100 KB `state` parses)."""

    def __init__(self, path: Path, *, skip_state: bool = True):
        self.path, self.offset, self.partial = path, 0, ""
        self._decoder = codecs.getincrementaldecoder("utf-8")("replace")
        self.skip_state = skip_state

    def read(self) -> list[dict]:
        try:
            size = self.path.stat().st_size
        except OSError:
            return []
        if size < self.offset:
            self.offset, self.partial = 0, ""
            self._decoder.reset()
        if size == self.offset:
            return []
        try:
            with self.path.open("rb") as handle:
                handle.seek(self.offset)
                raw = handle.read()
                self.offset += len(raw)
        except OSError:
            return []
        chunk = self._decoder.decode(raw, final=False)
        lines = (self.partial + chunk).split("\n")
        self.partial = lines.pop()
        out = []
        for raw_line in lines:
            line = raw_line.rstrip("\r")
            if self.skip_state and ('"kind":"state"' in line or '"kind": "state"' in line
                                    or '"kind":"tiles"' in line or '"kind": "tiles"' in line):
                continue
            try:
                event = json.loads(line)
            except ValueError:
                continue
            if isinstance(event, dict):
                out.append(event)
        return out


#: The hotseat loops' upkeep pass (the harness beat, the event monitor, the
#: workers kept alive, the stall and liveness checks), and how often the
#: game's log is relayed to the decision workers in between (`relay_for`).
PASS_S = 0.5
RELAY_S = 0.02
#: `--fast-turns`: the relay's and each worker's read every 10 ms instead of 20
#: and 25. A board waits half a read on average at each, about 10 ms in all a
#: board, a dozen boards a round at turn 30 (hotseat-20261128T045523Z: one
#: opening and 1.4 extra frames per seat-turn, five seats). Each read is one
#: stat-and-read of a log's new bytes.
FAST_RELAY_S = 0.01
FAST_POLL_S = 0.01


def relay_seconds(args: argparse.Namespace) -> float:
    """How often this table's log is relayed to its workers."""
    return FAST_RELAY_S if getattr(args, "fast_turns", False) else RELAY_S


def poll_seconds(args: argparse.Namespace) -> float | None:
    """How often each worker reads its journal; None: the worker's own 25 ms."""
    return FAST_POLL_S if getattr(args, "fast_turns", False) else None


def relay_for(bridges: list, seconds: float = PASS_S, read_s: float = RELAY_S,
              clock=None, sleep=None) -> None:
    """Relay the game's log to the workers every `read_s` for `seconds`
    (`watch.relay_for`, #6003).

    A decider reads its board from its seat's events.jsonl (`civvis_orders
    --mirror`), which only these bridges write. Relayed once per half-second
    pass, every board waited for the next pass: in the live six-player game
    (hotseat-20261128T031456Z, turns 1-15, the seats' brain.log stamps) one
    frame's answer to the next was 523 ms median (45 of 47 within 471-579 ms,
    one pass), and one seat's last answer to the next seat's first 1057 ms
    median (two passes), where the decider answers in 10 ms. The ladder relays
    every 50 ms between its passes for the same reason (`civ6_play.py`,
    `read_s`). Only the relay runs this often; everything else keeps the pass.
    The clock and the sleep are read when called, not when `watch` was
    imported, so a caller (and a test) that replaces `time`'s gets its own."""
    watch.relay_for(bridges, seconds, read_s, clock=clock or time.monotonic,
                    sleep=sleep or time.sleep)


#: `quit_civ`'s clock: the whole attempt, the seconds a question that is up
#: is always given to be answered, how many unanswered looks before the menu
#: quit is asked again, and the launcher's own stop behind it all.
QUIT_SECONDS = 150.0
QUIT_ANSWER_SECONDS = 30.0
#: ...and the most that giving can add: the clock has an end whatever is read.
QUIT_OVERTIME_SECONDS = 60.0
QUIT_ASK_AGAIN = 3
QUIT_STOP_SECONDS = 90.0


def mirrored_yes(rows: list[dict], sure: list[dict]) -> list[dict]:
    """Where the quit question's YES stands when the screen reader did not
    return it: its NO, mirrored about the question's heading (the topmost
    ARE YOU SURE row). Nothing without both a heading and a NO beneath it."""
    if not sure:
        return []
    heading = min(sure, key=lambda row: row["y"])
    below = [row for row in find(rows, "NO") if row["y"] > heading["y"]]
    if not below:
        return []
    no = min(below, key=lambda row: row["y"])
    return [{"text": "YES", "x": 2 * heading["x"] - no["x"], "y": no["y"], "norm": _norm("YES")}]


def quit_civ(run_dir: Path, log: Log, timeout_s: float = QUIT_SECONDS) -> bool:
    """Close Civ VI from its own menu and answer its question.

    In a hotseat game the menu quit opens the in-game pause menu with an inline
    ARE YOU SURE? / YES (InGameTopOptionsMenu); nothing answers it on the
    operator's turn, because every CIVVIS context stands down then. This is the
    operator's own request, so the harness answers it, then falls back to the
    launcher's ordinary stop.

    The clock is a loaded host's. Live 2026-11-27 (selfplay-duel-20261127T0654Z,
    load average 40, the Victory screen up): a look took ten seconds, not two,
    the menu came up only on the second asking, and ARE YOU SURE? appeared on
    the sixth look as the sixty seconds ran out; the launcher's stop then sent
    a TERM that cannot cross that question, and Civ VI stayed up on a finished
    game. So the quit is asked again every few unanswered looks, a question
    that is up is always given the time to be answered, and the stop behind it
    waits longer.

    The YES is pressed where it stands when it cannot be read. Live the same
    night (duel-dev-smoke-20261127T0845Z, the person's turn, a full-screen
    window): the screen reader returned ARE YOU SURE?, the sentence under it
    and "No", and never the white-on-red YES, in nine looks out of nine. With
    no YES to press the pause menu's EXIT TO DESKTOP behind the question was
    pressed again each look, each press renewing the clock, and the harness
    never came back. YES and NO stand either side of the heading
    (InGameTopOptionsMenu's inline question), so an unread YES is NO mirrored
    about it (pressed by hand there: Civ VI closed at once). And the time a
    question is given is bounded: the clock runs out `QUIT_OVERTIME_SECONDS`
    past its length at the latest.
    """
    if not env.game_pids():
        return True
    env.request_macos_quit()
    deadline = time.monotonic() + timeout_s
    limit = deadline + QUIT_OVERTIME_SECONDS

    def given_time() -> float:
        return min(limit, max(deadline, time.monotonic() + QUIT_ANSWER_SECONDS))

    step = unanswered = 0
    while time.monotonic() < deadline:
        time.sleep(2.0)
        if not env.game_pids():
            return True
        step += 1
        _, rows = read_screen(run_dir, f"quit-{step}")
        # In a game: the pause menu's inline ARE YOU SURE? / YES.
        sure = find(rows, "ARE YOU SURE", exact=False)
        yes = find(rows, "YES") or mirrored_yes(rows, sure)
        if yes and sure:
            play.click_at(yes[0]["x"], yes[0]["y"])
            deadline = given_time()
            continue
        # On a setup screen: the EXIT TO DESKTOP / OK / Cancel modal, whose OK
        # the live lane finds as Cancel mirrored about the heading.
        if find(rows, "EXIT TO DESKTOP") and not find(rows, "RETURN TO GAME"):
            ok = find(rows, "OK")
            if ok:
                play.click_at(ok[0]["x"], ok[0]["y"])
            else:
                play.confirm_exit_dialog(run_dir / "setup")
            deadline = given_time()
            continue
        # The pause menu without its question yet.
        exit_row = find(rows, "EXIT TO DESKTOP")
        if exit_row and find(rows, "RETURN TO GAME"):
            play.click_at(exit_row[0]["x"], exit_row[0]["y"])
            deadline = given_time()
            continue
        unanswered += 1
        if unanswered % QUIT_ASK_AGAIN == 0:
            log(f"[quit] Civ VI has shown no quit menu in {unanswered} looks; asking again")
            env.request_macos_quit()
    if env.game_pids():
        launcher.stop(timeout_s=QUIT_STOP_SECONDS)
    return not env.game_pids()


def notify(title: str, message: str) -> None:
    """A macOS notification: on screen, touching no window."""
    if sys.platform != "darwin":
        return
    script = (f"display notification {json.dumps(message)} "
              f"with title {json.dumps(title)} sound name \"Glass\"")
    try:
        subprocess.run(["osascript", "-e", script], capture_output=True, timeout=10)
    except (OSError, subprocess.SubprocessError):
        pass


#: An end-turn blocker as the HUD's seat watch names it, in words.
BLOCKER_WORDS = {
    "ENDTURN_BLOCKING_UNITS": "a unit waiting for orders",
    "ENDTURN_BLOCKING_UNIT_PROMOTION": "a unit promotion",
    "ENDTURN_BLOCKING_PRODUCTION": "a city's production",
    "ENDTURN_BLOCKING_RESEARCH": "the research choice",
    "ENDTURN_BLOCKING_CIVIC": "the civic choice",
    "ENDTURN_BLOCKING_POLICY_SLOT": "a policy slot",
    "ENDTURN_BLOCKING_FILL_CIVIC_SLOT": "a policy slot",
    "ENDTURN_BLOCKING_GOVERNOR_APPOINTMENT": "a governor appointment",
    "ENDTURN_BLOCKING_PANTHEON": "the pantheon choice",
    "ENDTURN_BLOCKING_GIVE_INFLUENCE_TOKEN": "an envoy to send",
    "ENDTURN_BLOCKING_STACKED_UNITS": "units stacked on one tile",
}


def blocker_words(blocker) -> str:
    if blocker in (None, "", "NO_ENDTURN_BLOCKING"):
        return "nothing the game names (no end-turn blocker)"
    return BLOCKER_WORDS.get(str(blocker), str(blocker))


def seat_stuck_line(monitor: "Monitor", event: dict) -> str:
    """The HUD's `seat_stuck` (CivvisControlHeartbeat.lua `CivvisSeatWatch`): a
    watched seat's turn that has stood past its limit with its controller
    beating or not, in words a person can act on."""
    why = event.get("why")
    what = {"stub_turn": "past the 30 s a test stub's turn may take",
            "long_turn": "longer than any CIVVIS turn takes (180 s)"}.get(why, str(why))
    player = event.get("player")
    name = monitor.name(player) if isinstance(player, int) else f"seat {player}"
    waits = [f"the game waits on {blocker_words(event.get('blocker'))}"]
    if event.get("ready"):
        waits.append(f"first unit still waiting for orders {event['ready']}")
    if event.get("locks"):
        waits.append(f"{event['locks']} event lock(s) held by a screen")
    if event.get("sent"):
        waits.append("its end of turn already sent")
    if event.get("processing"):
        waits.append("the game still processing messages")
    if event.get("controller_ran") is False:
        then = ("No CIVVIS controller has run on this seat, so the HUD leaves the turn alone: "
                "it waits for a person to play it (Start Turn, then NEXT TURN)")
    else:
        then = ("The HUD ends it (every 20 s, up to six times a turn); if it still stands, "
                "look at the game for a screen waiting on a click and close it")
    return (f"⚠ turn {event.get('turn')}: {name}'s turn has stood {event.get('age')} s, {what}, "
            f"its controller quiet {event.get('quiet')} s; " + ", ".join(waits) + f". {then}")


def seat_between_line(monitor: "Monitor", event: dict) -> str:
    """The HUD's `seat_between`: a watched seat that is the local player with its
    turn not active, and the next seat not begun, for a minute or more."""
    player = event.get("player")
    name = monitor.name(player) if isinstance(player, int) else f"seat {player}"
    state = [f"its end of turn {'sent' if event.get('sent') else 'NOT sent'}",
             f"game core busy {event.get('busy')}", f"processing messages {event.get('processing')}",
             f"{event.get('locks') or 0} event lock(s) held by a screen"]
    return (f"⚠ turn {event.get('turn')}: {name} has been between turns {event.get('between')} s and "
            f"the next seat has not begun (" + ", ".join(state) + "). Nothing in the game can end a "
            "turn that is not active: if Civ VI shows a screen, close it; if this is said again a "
            "minute from now, save from the game menu (Esc), quit, and resume the save (--resume).")


def stand_in_stuck_line(monitor: "Monitor", event: dict) -> str:
    """The test stub's own `stand_in_stuck` (CivvisControlAgent.lua
    `CivvisSeat.standInStep`): what holds its turn, one line a record."""
    refusing = []
    for unit in event.get("refusing") or []:
        if not isinstance(unit, dict):
            continue
        detail = [str(unit.get("activity") or "?"), f"moves {unit.get('moves')}/{unit.get('max')}"]
        if unit.get("why"):
            detail.append(str(unit["why"]))
        refusing.append(f"{unit.get('kind')} {unit.get('id')} ({', '.join(detail)})")
    held = [f"{lock.get('ctx') or '?'}" + (f" (turn {lock['turn']})" if lock.get("turn") is not None else "")
            for lock in event.get("held_locks") or [] if isinstance(lock, dict)]
    parts = [f"the game waits on {blocker_words(event.get('blocker'))}",
             f"answered {event.get('answered')}"]
    if refusing:
        parts.append("refusing every hold: " + "; ".join(refusing))
    if event.get("visible"):
        parts.append("screens up: " + ", ".join(str(v) for v in event["visible"]))
    if held:
        parts.append("event locks held by: " + ", ".join(held))
    parts.append(f"end of turn forced {event.get('forced')} time(s), sent {event.get('sent')}")
    if event.get("game_paused"):
        parts.append("the game still paused")
    return (f"⚠ turn {event.get('turn')}: the test stub's turn stands after {event.get('seconds')} s "
            f"(the stand-in's step {event.get('step')}): " + ", ".join(parts))


def ended_at(event: dict) -> dict:
    """When the game said it ended, from the event's own clock (`t`, the
    mod's seconds): the same answer however often the record is read back, so
    a game's line on the people's record is written once. Nothing for an event
    with no clock."""
    try:
        at = datetime.fromtimestamp(int(event["t"]), timezone.utc)
    except (KeyError, TypeError, ValueError, OverflowError, OSError):
        return {}
    return {"at": at.strftime("%Y-%m-%dT%H:%M:%SZ")}


class Monitor:
    """Who is playing, from the mod's own events, and how long each seat took."""

    def __init__(self, run_dir: Path, tag: str, seats: list[int], args: argparse.Namespace,
                 log: Log):
        self.run_dir, self.tag, self.seats, self.args, self.log = run_dir, tag, seats, args, log
        self.names = {seat: seat_name(i, getattr(args, "agents", None) and agent)
                      for i, (seat, agent) in enumerate(seat_agents(args, seats).items(), 1)}
        self.unattended = bool(getattr(args, "civvis_seats", None))
        watched = (list(seats) if self.unattended
                   else list(seats) + ([HUMAN_SEAT] if args.auto_human and HUMAN_SEAT not in seats else []))
        # The game's ending, for an unattended table: each CIVVIS seat's own
        # `seat` event (civ, leader, team, the host's victory table), the
        # victory event, and which of our seats were eliminated.
        self.seat_info: dict[int, dict] = {}
        self.defeated: set[int] = set()
        self.result: dict | None = None
        # `--victories-off`, read back: what the game's own switches say, and
        # the first asked-off victory a seat found still on (or unreadable).
        self.victories_off = list(getattr(args, "victories_off", None) or [])
        self.victories: dict | None = None
        self.setup_fault: str | None = None
        #: Each player's Difficulty, read from the running game (`player_difficulties`).
        self.difficulties: list[str] | None = None
        # The rival AI mods the game says are active (`read_back_rival_mods`),
        # by registry name; None until a seat has said.
        self.rival_mods_active: list[str] | None = None
        if args.auto_human:
            self.names[HUMAN_SEAT] = "Test stub"
        self.base = Journal(run_dir / "events.jsonl")
        self.seat_journals = {seat: Journal(run_dir / modinstall.hotseat_seat_tag(tag, seat)
                                            / "events.jsonl") for seat in watched}
        self.active: int | None = None
        self.active_human = False
        self.active_since = time.monotonic()
        self.last_event = time.monotonic()
        self.last_progress = time.monotonic()
        self.turn = -1
        self.started = False
        self.stats: dict[int, dict] = {seat: {"turns": 0, "orders_applied": 0, "found": 0,
                                              "last": {}, "errors": 0} for seat in watched}
        self.timings = (run_dir / "turns.jsonl").open("a", buffering=1)
        self.notified_turn = -1
        self.rescued_at: float | None = None
        self.quiet = False
        self.seat_stalls = 0
        # `--manual-lobby`: the game the person set up, as the HUD read it
        # back (`hotseat_lobby`, CivvisControlHeartbeat.lua), oldest first.
        self.lobbies: list[dict] = []
        # `--manual-lobby`: when the last stall note was said (None: never).
        self.stall_noted_at: float | None = None
        # The cover over the jack seats' turns (CivvisHotseatCover.lua), as its
        # own `hotseat_cover` events last said, and since when.
        self.cover_up = False
        self.cover_since = time.monotonic()
        self.cover_yields = 0
        # Which seats began a turn as Hot Seat humans, by game turn: a CIVVIS
        # seat that never does is Civ VI's AI (or closed), whatever the setup
        # meant (`note_turn`).
        self.round_seats: dict[int, set[int]] = {}
        self.seats_checked = False
        self.unseated: list[int] = []
        self.foreign_said: set[int] = set()
        # `--agent-cheat-level`: the seats the bonus script said anything about
        # (`hotseat_handicap`; -1 = the whole table), checked on the first
        # whole round (`check_handicap`).
        self.handicap_heard: set[int] = set()
        #: The quick game's rows whose AI bonuses follow their Difficulty
        #: (`QUICK_AI_BONUSES`, "row"), as installed: no flag names them, so
        #: `check_handicap` is told them by the manual run.
        self.row_bonus_seats: list[int] = []
        # `--firaxis-cheat-level`: the rows Civ VI's own AI plays that were
        # asked a level, so their word is said as theirs.
        try:
            self.firaxis_rows = [int(seat) for seat in firaxis_cheat_levels(args)]
        except (ValueError, AttributeError, TypeError):
            self.firaxis_rows = []

    def catch_up(self) -> None:
        """Read the record so far without replaying it (`--attach`): learn whose
        turn it is, then say so once."""
        self.quiet = True
        try:
            self.poll()
        finally:
            self.quiet = False
        if self.active is None:
            self.log(f"attached at turn {self.turn}; waiting for the next seat")
        elif self.active_human:
            self.notified_turn = -1
            self.your_turn(self.turn)
        else:
            self.log(f"attached: turn {self.turn}, {self.name(self.active)} is playing")

    def name(self, player: int) -> str:
        if player == HUMAN_SEAT and not self.unattended:
            if self.args.auto_human:
                return "test stub (seat 0)"
            person = person_name(self.args)
            return f"{person} (you, seat 0)" if person else "you (Player 1)"
        return f"{self.names.get(player, f'seat {player}')} (seat {player})"

    #: Diagnostic-only event kinds that should not reset the stall clock.
    _DIAGNOSTIC_KINDS = frozenset({
        "seat_quiet", "seat_stuck", "seat_between", "frame_rate",
        "controller_wake", "stand_in_stuck", "cover_flush",
        # The AI reports a stall about 30 s after the local turn ends.
        # A second activation for Congress can still be waiting on NEXT TURN.
        "ai_phase_stall", "ai_phase_stall_flush",
    })

    def note_progress(self) -> None:
        now = time.monotonic()
        self.last_event = now
        self.last_progress = now

    def feed_base(self, event: dict) -> None:
        now = time.monotonic()
        self.last_event = now
        if event.get("kind") not in self._DIAGNOSTIC_KINDS:
            self.last_progress = now
        self.on_base(event)

    def feed_seat(self, seat: int, event: dict) -> None:
        now = time.monotonic()
        self.last_event = now
        if event.get("kind") not in self._DIAGNOSTIC_KINDS:
            self.last_progress = now
        self.on_seat(seat, event)

    def reset_for_lobby(self) -> None:
        """Reset per-game runtime state when the player reloads a save or starts
        a new Hot Seat game without quitting Civ VI."""
        now = time.monotonic()
        self.active = None
        self.active_human = False
        self.active_since = now
        self.last_event = now
        self.last_progress = now
        self.turn = -1
        self.started = False
        self.notified_turn = -1
        self.seat_info.clear()
        self.defeated.clear()
        self.result = None
        self.victories = None
        self.setup_fault = None
        self.seat_stalls = 0
        self.stall_noted_at = None
        self.cover_up = False
        self.cover_since = now
        self.cover_yields = 0
        self.round_seats.clear()
        self.seats_checked = False
        self.unseated.clear()
        self.foreign_said.clear()
        self.handicap_heard.clear()
        for seat in self.stats:
            self.stats[seat] = {"turns": 0, "orders_applied": 0, "found": 0,
                                "last": {}, "errors": 0}

    def poll(self) -> None:
        for event in self.base.read():
            self.feed_base(event)
        for seat, journal in self.seat_journals.items():
            for event in journal.read():
                self.feed_seat(seat, event)

    def say(self, message: str) -> None:
        if not self.quiet:
            self.log(message)

    def our_teams(self) -> dict:
        """Team -> our seat. A free-for-all puts each player on its own team,
        so a seat whose event names no team is taken as its own."""
        return {int(info.get("team", seat)) if info.get("team") is not None else seat: seat
                for seat, info in ((seat, self.seat_info.get(seat, {})) for seat in self.seats)}

    def victory_result(self, event: dict) -> dict | None:
        """A `victory` record as the table's result. The table's own record
        (CivvisControlHeartbeat.lua, `CivvisEnding`) names the winning team's
        players (`members`), and the result is ours when one of them is one of
        our seats, the person's when theirs is; a seat's own record names a
        team only, taken as its seat's (`our_teams`)."""
        team = event.get("team")
        players = None
        try:
            if isinstance(event.get("members"), list) and event["members"]:
                players = sorted({int(player) for player in event["members"]})
            if team is not None:
                team = int(team)
        except (TypeError, ValueError):
            return None
        if players is not None:
            won = [seat for seat in self.seats if seat in players]
            ours, winner_seat = bool(won), (won[0] if won else None)
        else:
            teams = self.our_teams()
            ours = team is not None and team in teams
            winner_seat = teams.get(team) if ours else None
        result = {"kind": "victory", "team": team, "victory": event.get("victory"),
                  "turn": event.get("turn"), "ours": ours, "winner_seat": winner_seat}
        if players is not None:
            result["members"] = players
            if not self.unattended:
                result["person"] = HUMAN_SEAT in players
        if event.get("victory_type"):
            # The victory by name (`victory` is the host's own index).
            result["victory_type"] = event["victory_type"]
        result.update(ended_at(event))
        return result

    def on_ending(self, seat: int | None, event: dict) -> None:
        """A victory ends the game for every seat; an elimination is one seat's.
        The first ending stands: a game played on after "one more turn" keeps
        the victory it had. Each ending can arrive twice (the table writes it,
        and so does the seat context that was local, if any)."""
        kind = event.get("kind")
        if kind == "victory":
            won = self.victory_result(event)
            if won is None:
                return
            if self.result is None:
                self.result = won
                who = (self.name(won["winner_seat"]) if won["ours"]
                       else self.name(HUMAN_SEAT) if won.get("person") else f"team {won['team']}")
                self.log(f"game over at turn {event.get('turn')}: {who} won "
                         f"({'ours' if won['ours'] else 'a rival'}), victory "
                         f"{won.get('victory_type') or event.get('victory')}")
            elif (self.result.get("kind") == "victory" and "members" not in self.result
                  and "members" in won and self.result.get("team") == won["team"]):
                # The same victory, the table's word after a seat's: its
                # players say who won.
                self.result.update({key: won[key] for key in ("ours", "winner_seat", "members",
                                                              "person") if key in won})
        elif kind == "defeat":
            self.on_defeat(seat, event)

    def time_defeat(self, event: dict) -> bool:
        """Whether a `defeat` is the turn limit's with the Score victory off
        (`DEFEAT_TIME`, every seat's at once: Victories.xml:31 `Global="true"`,
        its requirements the Score victory disabled and the max turn reached),
        an ending nobody won. The table's record names the type; a seat's own
        names only the host's index, and is that defeat when it falls on the
        turn limit of a game whose Score victory is off."""
        if event.get("defeat_type"):
            return event["defeat_type"] == "DEFEAT_TIME"
        score_off = "VICTORY_SCORE" in self.victories_off or (
            isinstance(self.victories, dict) and self.victories.get("score") is False)
        try:
            return bool(score_off and int(event.get("turn")) >= int(self.args.max_turns))
        except (AttributeError, TypeError, ValueError):
            return False

    def on_defeat(self, seat: int | None, event: dict) -> None:
        """One player's elimination: a seat's own (its context's record,
        `ours`), or any watched seat's as the table writes it
        (CivvisControlHeartbeat.lua `CivvisEnding`: `player`, `defeat_type`,
        `by`). A seat's record of another player is left to the table's.
        Every CIVVIS seat gone with the game still on is the person's game
        (`defeat`); the person gone while CIVVIS seats play on is theirs lost
        (`eliminated`), to the seat that took their last city where the table
        says (`by`); the turn limit with no Score victory is nobody's (`time`)."""
        try:
            if seat is not None:
                if not event.get("ours"):
                    return
                player = seat
            else:
                player = int(event["player"])
        except (KeyError, TypeError, ValueError):
            return
        turn = event.get("turn")
        if self.time_defeat(event):
            if self.result is None:
                self.result = {"kind": "time", "turn": turn, "ours": False, **ended_at(event)}
                self.log(f"game over at turn {turn}: the turn limit with the Score victory off; "
                         "nobody won")
            return
        if player in self.seats:
            if player not in self.defeated:
                self.defeated.add(player)
                self.log(f"{self.name(player)} was eliminated at turn {turn}")
            if self.result is None and self.defeated >= set(self.seats):
                self.result = {"kind": "defeat", "turn": turn, "ours": False, **ended_at(event)}
                self.log("every CIVVIS seat is eliminated")
        elif player == HUMAN_SEAT and not self.unattended and self.result is None:
            try:
                taker = int(event["by"]) if event.get("by") is not None else None
            except (TypeError, ValueError):
                taker = None
            ours = taker in self.seats
            self.result = {"kind": "eliminated", "player": HUMAN_SEAT, "turn": turn, "ours": ours,
                           "winner_seat": taker if ours else None, "by": taker,
                           "defeat_type": event.get("defeat_type"), **ended_at(event)}
            self.log(f"{self.name(HUMAN_SEAT)} eliminated at turn {turn}"
                     + (f"; the last city fell to {self.name(taker)}" if taker is not None else "")
                     + "; the CIVVIS seats play on")

    def on_base(self, event: dict) -> None:
        kind = event.get("kind")
        if kind in ("victory", "defeat"):
            self.on_ending(None, event)
            return
        if kind == "hotseat_lobby":
            self.lobbies.append(event)
        elif kind == "hotseat_armed":
            self.started = True
            self.say("the hand-over screen is under CIVVIS control")
        elif kind == "hotseat_person":
            self.say(f"seat {event.get('seat')} is named {event.get('shown')!r} in the game"
                     + ("" if event.get("applied") else " (the name was NOT taken)"))
        elif kind == "hotseat_turn":
            self.started = True
            player, turn = int(event.get("player", -1)), int(event.get("turn", -1))
            now = time.monotonic()
            if event.get("phase") == "begin":
                self.note_turn(player, turn)
                self.active, self.turn, self.active_since = player, turn, now
                self.active_human = bool(event.get("human"))
                if self.active_human:
                    if not self.quiet:
                        self.your_turn(turn)
                else:
                    self.say(f"turn {turn}: {self.name(player)} is playing")
            elif event.get("phase") == "end":
                took = now - self.active_since if self.active == player else None
                row = {"utc": utc(), "turn": turn, "player": player,
                       "human": bool(event.get("human")),
                       "seconds": round(took, 1) if took is not None else None}
                if not self.quiet:
                    self.timings.write(json.dumps(row) + "\n")
                took_text = f" in {took:.1f} s" if took is not None else ""
                if event.get("human"):
                    self.say(f"turn {turn}: you ended your turn{took_text}; the CIVVIS seats play now")
                else:
                    self.say(f"turn {turn}: {self.name(player)} ended its turn{took_text}")
                if self.active == player:
                    self.active = None
        elif kind == "hotseat_saved":
            self.say(f"saved the game as {event.get('name')!r} (Load Game -> Hot Seat)")
        elif kind == "hotseat_handicap":
            self.on_handicap(event)
        elif kind == "hotseat_start_turn" and event.get("pressed") is False:
            seat = event.get("player")
            self.say(f"⚠ could not press Start Turn for seat {seat}: "
                     + ("press it on your hand-over screen" if seat == HUMAN_SEAT and not self.unattended
                        else f"its hand-over screen is waiting; press Start Turn there for "
                             f"{self.name(seat) if isinstance(seat, int) else 'it'}"))
        # The HUD's seat watch (CivvisControlHeartbeat.lua, `CivvisSeatWatch`): a
        # CIVVIS seat whose turn is active while its controller does not move.
        elif kind == "seat_quiet":
            self.seat_stalls += 1
            self.say(f"⚠ turn {event.get('turn')}: seat {event.get('player')} quiet for "
                     f"{event.get('quiet')} s on its own turn (paused {event.get('paused')}, "
                     f"turn complete sent {event.get('sent')}, blocker {event.get('blocker')}, "
                     f"hand-over hidden {event.get('handover_hidden')}, controller ran "
                     f"{event.get('controller_ran')})")
        elif kind == "seat_quiet_end_turn":
            self.say(f"turn {event.get('turn')}: the HUD ended seat {event.get('player')}'s quiet "
                     f"turn (asked {event.get('asked')}, request {event.get('forces')})")
        # The watch's turn-age rule (#6007): a turn that stands though its
        # controller beats, and a seat stuck between turns.
        elif kind == "seat_stuck":
            self.seat_stalls += 1
            self.say(seat_stuck_line(self, event))
        elif kind == "seat_stuck_end_turn":
            how = ("unreadied its end of turn, which the game had dropped, so it is sent again"
                   if event.get("how") == "unready" else "asked the end of turn by force")
            self.say(f"turn {event.get('turn')}: the HUD {how} for seat {event.get('player')}'s "
                     f"stuck turn (asked {event.get('asked')}, request {event.get('forces')})")
        elif kind == "seat_between":
            self.seat_stalls += 1
            self.say(seat_between_line(self, event))
        elif kind == "hotseat_pause_released":
            self.say(f"⚠ turn {event.get('turn')}: seat {event.get('player')}'s hand-over pause stood "
                     f"{event.get('waited')} s with no Start Turn on screen; released "
                     f"(still paused {event.get('still_paused')})")
        elif kind == "hotseat_cover":
            up = bool(event.get("up"))
            if up != self.cover_up:
                self.cover_up, self.cover_since = up, time.monotonic()
            if str(event.get("reason", "")).startswith("yield"):
                self.cover_yields += 1
                self.say(f"⚠ turn {event.get('turn')}: the cover stood aside for seat "
                         f"{event.get('player')} ({event.get('reason')}: quiet "
                         f"{event.get('quiet')} s, between turns {event.get('between')} s); "
                         "the game is on screen until that turn ends")

    def on_handicap(self, event: dict) -> None:
        """One `hotseat_handicap` entry: what the AI bonus script
        (CivvisHotseatHandicap.lua, relayed by CivvisControlAutoClose.lua) did
        for a seat, said the way the person needs it."""
        try:
            player = int(event.get("player", -1))
        except (TypeError, ValueError):
            player = -1
        if event.get("status") == "loaded":
            # The script's word that it loaded and hooked the turn: no seat's
            # answer, so no seat counts as heard.
            self.log("the AI bonus script is running in the game (CivvisHotseatHandicap.lua)")
            return
        self.handicap_heard.add(player)
        who = (f"Civ VI's AI ({_rows([player])})" if player in self.firaxis_rows
               else self.name(player) if player >= 0 else "every CIVVIS seat")
        status, why = event.get("status"), event.get("why") or "no reason given"
        level, base = event.get("level"), event.get("base")
        if status == "applied" and isinstance(level, int) and isinstance(base, int):
            # A Firaxis row: only the steps over its own Difficulty's level were
            # attached, so the game's bonuses and ours together make the level.
            self.say(f"{who}: AI bonuses raised from level {base} "
                     f"({CHEAT_PRESETS[base] if 0 <= base < len(CHEAT_PRESETS) else base}) to "
                     f"level {level} ({event.get('attachments')} effects over the game's own), "
                     f"{cheat_summary(level)}")
        elif status == "applied":
            self.say(f"{who}: AI bonuses on ({event.get('attachments')} effects), "
                     f"{cheat_summary(int(level))}" if isinstance(level, int) else
                     f"{who}: AI bonuses on")
        elif status == "carried":
            self.say(f"{who}: AI bonuses at {cheat_summary(int(level))}, carried by the save"
                     if isinstance(level, int) else f"{who}: AI bonuses carried by the save")
        elif status == "warriors":
            added, pending = event.get("added") or 0, event.get("pending") or 0
            parts = ([f"{added} extra Warrior{'s' if added != 1 else ''} placed"] if added else []) + (
                [f"{pending} more once it has a capital"] if pending else [])
            if parts:
                self.say(f"{who}: " + "; ".join(parts))
        elif status == "city_units":
            self.log(f"{who}: city {event.get('city')} brought {event.get('settlers')} extra Settler, "
                     f"{event.get('builders')} extra Builder")
        elif status == "city_pending":
            self.log(f"{who}: city {event.get('city')} is waiting for room "
                     f"({event.get('settlers')} Settler, {event.get('builders')} Builder)")
        elif status == "none":
            # A quick game's row (`QUICK_AI_BONUSES`) at Prince or below, where
            # Civ VI gives its own AI no bonus either, or a game the player set
            # up by hand.
            difficulty = event.get("difficulty")
            self.say(f"{who}: no AI bonuses at {play._setup_option_label(str(difficulty))}, as "
                     "Civ VI's own AI has none there" if difficulty else
                     f"{who}: no AI bonuses ({why})")
        elif status == "kept":
            self.log(f"⚠ {who}: the save already gives it AI bonuses at level {event.get('saved')}; "
                     f"level {event.get('requested')} is not given (levels are fixed when a game starts)")
        else:
            self.log(f"⚠ {who}: AI bonuses NOT on: {why}")

    def check_handicap(self, turn: int) -> None:
        """Every seat given AI bonuses (`--agent-cheat-level`,
        `--firaxis-cheat-level`, or the quick game's rows) has said what became
        of them by the end of the first whole round. The bonus script reports
        each seat on its first turn; silence means the gameplay script never
        ran (or its word never reached the record), so the person must not be
        told the bonuses are on. Live 2026-12-08 (hotseat-20261208T111728Z):
        the quick game's five rows said nothing for eight turns and this said
        nothing either, as it read the flags only."""
        try:
            asked = {int(seat) for seat in {**seat_cheat_levels(self.args, self.seats),
                                             **firaxis_cheat_levels(self.args, self.firaxis_rows)}}
        except ValueError:
            asked = set()
        asked |= set(self.row_bonus_seats)
        if not asked or -1 in self.handicap_heard:
            return
        quiet = sorted(seat for seat in asked
                       if seat not in self.handicap_heard and seat not in self.defeated)
        if quiet:
            self.log(f"⚠ {_rows(quiet)}: AI bonuses were asked for (--agent-cheat-level, "
                     "--firaxis-cheat-level, or the quick game's rows) but the "
                     f"game said nothing about them by the end of turn {turn}, so they may not be "
                     "on. The CIVVIS mod's gameplay script (CivvisHotseatHandicap.lua) reports "
                     "every bonus seat on its first turn.")

    def note_turn(self, player: int, turn: int) -> None:
        """A seat's turn began on the hand-over screen, so it is a Hot Seat
        human in this game: Civ VI's own AI seats never get one.

        The game's own word on which seats CIVVIS really plays, whoever set the
        room up: on 2026-11-28 the harness gave up seating a six-player room,
        the person finished it by hand, and the workers had been started for
        five seats before anything said which of them were seated. Checked on
        the first whole round (from seat 0's turn to its next): a CIVVIS seat
        that took no turn in it is not ours to play, and its worker goes
        (`take_unseated`); a Human seat that is not CIVVIS's is said at once,
        as its turns wait for a person."""
        if player < 0 or turn < 0:
            return
        ours = set(self.seats)
        if (player not in ours and (self.unattended or player != HUMAN_SEAT)
                and player not in self.foreign_said):
            self.foreign_said.add(player)
            self.log(f"⚠ row {player + 1} is a Human seat in this game that CIVVIS does not play: "
                     "each of its turns waits on its hand-over screen for a person to press Start "
                     "Turn and play it. To leave it to Civ VI's AI instead, quit to the main menu and "
                     "set the game up again with that row set to Computer.")
        self.round_seats.setdefault(turn, set()).add(player)
        whole = self.round_seats.get(turn - 1)
        first_seat = min(self.seats) if (self.unattended and self.seats) else HUMAN_SEAT
        if player != first_seat or self.seats_checked or not whole or first_seat not in whole:
            return
        self.seats_checked = True
        self.check_handicap(turn - 1)
        missing = [seat for seat in self.seats if seat not in whole]
        self.unseated += missing
        # `--front-seats`: the rows the player gave to Civ VI's own AI take no
        # turn here, as asked.
        chosen = front_seats(self.args)
        given = [seat for seat in missing if chosen is not None and seat not in chosen]
        if given:
            one = len(given) == 1
            self.say(f"{_rows(given)}: Civ VI's own AI, as chosen, so "
                     f"{'its decision worker is' if one else 'their decision workers are'} stopped")
        missing = [seat for seat in missing if seat not in given]
        if not missing:
            played = [seat for seat in self.seats if seat not in given]
            if played:
                self.say(f"seats verified: every CIVVIS seat ({_rows(played)}) took turn "
                         f"{turn - 1} as a Hot Seat human")
            return
        # A seat this run saw eliminated takes no turn either: no fault of the setup.
        gone = [seat for seat in missing if seat in self.defeated]
        if gone:
            self.say(f"{_rows(gone)}: eliminated, so {'its decision worker is' if len(gone) == 1 else 'their decision workers are'} stopped")
        missing = [seat for seat in missing if seat not in self.defeated]
        if not missing:
            return
        one = len(missing) == 1
        if turn - 1 > 1:
            # A game picked up part-way (`--resume`, `--attach`): a seat eliminated
            # before this run began has no turn and no record of its end here.
            self.log(f"⚠ {_rows(missing)} took no turn {turn - 1} on the hand-over screen: "
                     f"eliminated earlier in this game, or not a Hot Seat human (Civ VI's own AI "
                     f"plays {'it' if one else 'them'}, or the row is closed). CIVVIS does not play "
                     f"{'it' if one else 'them'}, and {'its decision worker is' if one else 'their decision workers are'} "
                     "stopped. If a CIVVIS seat should still be playing, quit to the main menu and "
                     "load the game again with the row set to Human.")
            return
        self.log(f"⚠ {_rows(missing)} {'is' if one else 'are'} not a Hot Seat human in this game "
                 f"(no turn {turn - 1} on the hand-over screen): Civ VI's own AI plays "
                 f"{'it' if one else 'them'}, or the row is closed, so CIVVIS does not, and "
                 f"{'its decision worker is' if one else 'their decision workers are'} stopped. "
                 "For CIVVIS to play it, quit to the main menu and set the game up again with the "
                 "row set to Human.")

    def take_unseated(self) -> list[int]:
        """The CIVVIS seats found not to be Hot Seat humans, each once."""
        taken, self.unseated = self.unseated, []
        return taken

    def your_turn(self, turn: int) -> None:
        if turn == self.notified_turn:
            return
        self.notified_turn = turn
        bar = "=" * 64
        if getattr(self.args, "keep_handover", False):
            line = "Press \"Start Turn\" in Civ VI."
        else:
            line = "Your map is on the screen."
        print(f"\a\n{bar}\n  YOUR TURN — turn {turn}.  {line}\n"
              f"  Nothing of CIVVIS's touches the screen until you end it.\n{bar}\n",
              flush=True)
        self.log(f"turn {turn}: your turn")
        if not self.args.no_notify:
            notify("Civ VI — your turn", f"Turn {turn}: the CIVVIS seats are done. Your move.")

    def on_seat(self, seat: int, event: dict) -> None:
        kind = event.get("kind")
        stats = self.stats[seat]
        if kind in ("victory", "defeat"):
            self.on_ending(seat, event)
            return
        if kind == "seat":
            self.seat_info[seat] = {k: event.get(k) for k in
                                    ("civ", "leader", "team", "player", "difficulty", "map",
                                     "size", "speed", "victory_types", "players")}
            self.read_back_victories(seat, event)
            self.read_back_rival_mods(seat, event)
            self.read_back_difficulties(seat, event)
            self.read_back_league(seat, event)
            if getattr(self.args, "free_for_all", False):
                teams = event.get("free_for_all_teams")
                self.seat_info[seat].update(free_for_all=event.get("free_for_all"), teams=teams)
                if (event.get("free_for_all") is not True or not isinstance(teams, list)
                        or len(teams) != self.args.players
                        or not all(type(t) is int and t >= 0 for t in teams)
                        or len(set(teams)) != len(teams)):
                    if self.setup_fault is None:
                        self.setup_fault = "free-for-all requires independent CIVVIS seats and distinct game teams"
                        self.log(f"⚠ {self.name(seat)}: {self.setup_fault}")
                else:
                    self.say(f"{self.name(seat)}: free-for-all verified, native teams {teams}")
        if kind == "hotseat_seat":
            self.say(f"seat {seat} is {event.get('shown')!r} "
                     f"(asked {event.get('name')!r}, applied {event.get('applied')})")
        elif kind == "seat":
            self.say(f"{self.name(seat)} plays {event.get('leader')} / {event.get('civ')} "
                     f"at {event.get('difficulty')}, {event.get('speed')}, "
                     f"{event.get('map')} {event.get('size')}, modes {event.get('modes')}")
        elif kind == "turn":
            stats["turns"] += 1
            stats["orders_applied"] += int(event.get("orders_applied") or 0)
            stats["last"] = {k: event.get(k) for k in
                             ("turn", "cities", "units", "army", "score", "met",
                              "orders_source", "orders_applied", "gold")}
            # `orders_applied` is the turn's first frame; the orders of its
            # later frames are counted from the `orders` rows below.
            self.say(f"turn {event.get('turn')}: {self.name(seat)} — "
                     f"{event.get('orders_applied') or 0} opening orders applied "
                     f"({event.get('orders_source')}), cities {event.get('cities')}, "
                     f"units {event.get('units')}, score {event.get('score')}")
        elif kind == "orders":
            stats["orders_all"] = stats.get("orders_all", 0) + int(event.get("applied") or 0)
        elif kind == "end_turn_wait":
            # A turn its own controller had to end by force (`forced` requests).
            if int(event.get("forced") or 0) > 0:
                stats["forced_turns"] = stats.get("forced_turns", 0) + 1
        elif kind == "stand_in_stuck":
            # The test stub's stand-in stepped in (its first step, then every
            # 30 s while the turn stands): counted once a turn.
            stepped = stats.setdefault("stand_in_turns", [])
            if event.get("turn") not in stepped:
                stepped.append(event.get("turn"))
            self.say(stand_in_stuck_line(self, event))
        elif kind == "found":
            stats["found"] += 1
        elif kind == "error":
            stats["errors"] += 1
            if stats["errors"] <= 5:
                self.say(f"⚠ {self.name(seat)} mod error: {str(event)[:200]}")

    def read_back_victories(self, seat: int, event: dict) -> None:
        """A victory asked off is off only when the game says so: the seat's
        `seat` event carries `Game.IsVictoryEnabled` per type (the shipped
        WorldRankings.lua check). Anything but a plain `false` is a fault."""
        switches = event.get("victories")
        if isinstance(switches, dict):
            self.victories = switches
        if not self.victories_off:
            return
        wrong = [victory for victory in self.victories_off
                 if not isinstance(switches, dict)
                 or switches.get(victory_switch_key(victory)) is not False]
        if wrong:
            if self.setup_fault is None:
                self.setup_fault = ("victory switch not applied: " + ", ".join(wrong)
                                    + f" asked off, the game reads {switches!r}")
                self.log(f"⚠ {self.name(seat)}: {self.setup_fault}")
        else:
            self.say(f"{self.name(seat)}: victories off, read back from the game: "
                     + ", ".join(self.victories_off))

    def read_back_difficulties(self, seat: int, event: dict) -> None:
        """Each player's Difficulty as the running game holds it. A table whose
        rows differ (`--rival-difficulty`) stops when one is not what was asked."""
        read = event.get("player_difficulties")
        if not isinstance(read, list) or not read:
            read = None
        else:
            self.difficulties = [str(row) for row in read]
        if not getattr(self.args, "rival_difficulty", None):
            return
        want = row_difficulties(self.args)
        if read != want and self.setup_fault is None:
            self.setup_fault = (f"the game's difficulties are {', '.join(map(str, read or ['unread']))}; "
                                f"asked for {', '.join(want)}")
            self.log(f"⚠ {self.name(seat)}: {self.setup_fault}")

    def read_back_league(self, seat: int, event: dict) -> None:
        """A `--league` table is one only when the running game says so: Better
        Balanced Game on, and each lobby switch the mod reports as the preset
        has it. Anything else, an unread switch too, stops the table."""
        if not getattr(self.args, "league", None):
            return
        off = [name for name in cpl.LEAGUE_SIGNS if event.get(name) is not True]
        disasters = int(cpl.SERIES_OWN["Game"]["GAME_REALISM"])
        if event.get("disasters") != disasters:
            off.append(f"disaster intensity {disasters}")
        if off:
            if self.setup_fault is None:
                self.setup_fault = "not the league's table, the game does not have: " + ", ".join(off)
                self.log(f"⚠ {self.name(seat)}: {self.setup_fault}")
        else:
            self.say(f"{self.name(seat)}: the league's rules are on, read back from the game")

    def read_back_rival_mods(self, seat: int, event: dict) -> None:
        """The rival AI mods asked for are the ones the game has on only when
        the game says so: the seat's `seat` event lists every known rival mod
        that `Modding.IsModActive` answers for (`rival_mods`, civ6_play's
        `rival_mods_drift`). A table against another opponent than the one
        asked for is a fault, both ways: Real Strategy missing from a game
        filed under it, or left on in a stock game. A seat that reports
        nothing (an older mod) is unverified, not wrong."""
        reported = event.get("rival_mods")
        if not isinstance(reported, list):
            return
        self.rival_mods_active = rival_mods.names_for_ids(reported, self.args.rival_mods)
        drift = play.rival_mods_drift(event, self.args)
        if drift:
            if self.setup_fault is None:
                self.setup_fault = "; ".join(drift)
                self.log(f"⚠ {self.name(seat)}: {self.setup_fault}")
        elif self.rival_mods_active:
            self.say(f"{self.name(seat)}: rival AI mods on, read back from the game: "
                     + ", ".join(self.rival_mods_active))

    def stalled(self, seconds: float) -> bool:
        return (self.active is not None and not self.active_human
                and time.monotonic() - self.last_progress > seconds)

    #: The longest a cover is believed up with a seat stalled under it. The
    #: mod's cover stands aside after 90 s of a quiet seat (and says so, flush
    #: line and all); past this the screen rescue looks anyway.
    COVER_TRUST_S = 600.0

    def covered(self) -> bool:
        """The cover is up: a screenshot shows it, not the game."""
        return self.cover_up and time.monotonic() - self.cover_since < self.COVER_TRUST_S

    def close(self) -> None:
        self.timings.close()


def rescue_popup(monitor: Monitor, log: Log) -> None:
    """Our seat has gone quiet: try the visual popup rescue, but only on our turn,
    with Civ VI already in front and nobody at the keyboard."""
    now = time.monotonic()
    if monitor.rescued_at is not None and now - monitor.rescued_at < 60:
        return
    monitor.rescued_at = now
    monitor.poll()
    if monitor.active is None or monitor.active_human:
        return
    if monitor.covered():
        # Under the cover the screen shows the cover. The HUD's seat watch ends
        # a quiet turn by itself, and the cover stands aside for a seat that
        # stays quiet; the rescue reads the screen once it does.
        log(f"{monitor.name(monitor.active)} has been quiet for a while under the cover; "
            "the mod's seat watch has it, and the cover stands aside if it stays quiet")
        return
    try:
        front = popup_clear.frontmost()
    except (OSError, subprocess.SubprocessError):
        front = ""
    if not front.startswith("Civ6"):
        log(f"{monitor.name(monitor.active)} has been quiet for a while; Civ VI is not in "
            "front, so nothing is clicked (bring it forward if a screen is waiting)")
        return
    if operator_presence.operator_active():
        return
    _, rows = read_screen(monitor.run_dir, "rescue")
    if find(rows, "Start Turn"):
        log("a hand-over screen is up; the mod owns it, nothing is clicked")
        return
    handled, reason = play.dismiss_visually_confirmed_popup(
        diagnostic_path=monitor.run_dir / "setup" / "rescue-popup.png")
    log(f"stalled seat {monitor.active}: popup rescue — {reason}")
    if not handled:
        end_stalled_turn(monitor, log, rows)


def end_stalled_turn(monitor: Monitor, log: Log, rows: list[dict]) -> bool:
    """A CIVVIS seat that sits on its own turn with no popup up: press NEXT TURN.

    Measured on the first unattended table (civvis-t6-20261121T131243Z, 2026-11-21):
    a World Congress session on seat 1's turn 61 was voted by both CIVVIS seats and
    the seat's ENDTURN_BLOCKING_WORLD_CONGRESS_SESSION force-dismissed, and then the
    turn never ended: the map showed NEXT TURN, nothing to dismiss, the AI phase
    stalled for 11 minutes. Pressing NEXT TURN played on at once. Only a CIVVIS
    seat's turn (never a person's), with the caller's guards (Civ VI in front,
    nobody at the keyboard) already passed."""
    if monitor.active is None or monitor.active_human or monitor.active not in monitor.seats:
        return False
    hits = find(rows, "NEXT TURN")
    if not hits:
        return False
    click(log, (hits[0]["x"], hits[0]["y"]))
    log(f"stalled seat {monitor.active}: nothing to dismiss and NEXT TURN on the map; pressed it")
    return True


def smoke_report(monitor: Monitor, log: Log) -> dict:
    report = {"utc": utc(), "turn": monitor.turn, "seats": {}}
    for seat, stats in monitor.stats.items():
        report["seats"][str(seat)] = dict(stats, name=monitor.names.get(seat))
        last = stats["last"]
        log(f"report: {monitor.names.get(seat)}: {stats['turns']} turns played, "
            f"{stats.get('orders_all') or stats['orders_applied']} orders applied, "
            f"{stats['found']} cities founded, "
            f"now {last.get('cities')} cities / {last.get('units')} units, "
            f"score {last.get('score')}, source {last.get('orders_source')}"
            + (f", {stats['forced_turns']} turns ended by force" if stats.get("forced_turns") else "")
            + (f", the stand-in stepped in on {len(stats.get('stand_in_turns') or [])} turns"
               + (f" ({', '.join(str(t) for t in stats['stand_in_turns'][:12])})"
                  if stats.get("stand_in_turns") else "")
               if seat == HUMAN_SEAT and monitor.args.auto_human else ""))
    return report


# ------------------------------------------------------------ the lifecycle

def table_record(monitor: Monitor, args: argparse.Namespace, seats: list[int],
                 began: dict) -> dict:
    """What a table's summary says of its game: the ending and the setup, for
    an unattended table and for a person's (theirs is what rates them,
    `tools/people_elo.py record`), with the person, their leader and when the
    game began on theirs. A test stub's game has no ending to keep."""
    if args.auto_human and not monitor.unattended:
        return {}
    record = {
        "result": monitor.result, "seats": {str(k): v for k, v in monitor.seat_info.items()},
        "eliminated": sorted(monitor.defeated), "turn": monitor.turn,
        "difficulty": args.difficulty, "rival_difficulty": getattr(args, "rival_difficulty", None),
        "difficulties": monitor.difficulties, "players": args.players, "map": args.map,
        "map_size": args.map_size, "speed": args.speed, "max_turns": args.max_turns,
        "civvis_seats": seats, "victory_target": args.victory,
        "seat_agents": seat_agents(args, seats) if getattr(args, "agents", None) else None,
        "seat_cheat_levels": seat_cheat_levels(args, seats),
        # The Firaxis AI rows raised past their own Difficulty's bonuses
        # (`--firaxis-cheat-level`): seat -> level, 5 a Lv 9 AI, 6 a Lv 10 AI.
        "firaxis_cheat_levels": recorded_firaxis_cheat_levels(args),
        "victories_off": monitor.victories_off, "victories": monitor.victories,
        # The Firaxis AI seats' AI mods: asked for, and what the game said.
        "rival_mods": sorted(getattr(args, "rival_mods", None) or []),
        "rival_mods_active": monitor.rival_mods_active,
        "free_for_all": bool(getattr(args, "free_for_all", False)),
        **({"league": args.league} if getattr(args, "league", None) else {}),
        "setup_fault": monitor.setup_fault,
        "seat_stalls": monitor.seat_stalls,
        # What the CIVVIS seats played: the live ladder's genes or the stock
        # genome (`live_genome`), so a rated game says what it was against.
        "genome": getattr(args, "genome_record", None)}
    record.update(began)
    if not monitor.unattended:
        record.update({"person": person_name(args), "person_seat": HUMAN_SEAT,
                       "leader": args.leader})
    return record


#: What Civ VI was seen to hold with a late duel loaded (6.87 GB, 2026-11-27)
#: and a little to breathe: with less memory than this to spare, macOS closes
#: it. And the load average, per core, past which a look at the screen takes
#: ten seconds and System Events stops answering (measured the same night).
CIV_MEMORY_GB = 8.0
LOAD_PER_CORE = 2.0


def host_strain(run=subprocess.run) -> dict:
    """What this Mac has to spare as a game starts: memory free (macOS's own
    `memory_pressure` figure, as a share and in GB), swap in use, the load
    averages and the cores. A reading the host does not give is `None`."""
    strain: dict = {"memory_free": None, "memory_free_gb": None, "swap_used_mb": None,
                    "swap_total_mb": None, "load": play.host_load(), "cores": os.cpu_count()}

    def said(*command: str) -> str:
        try:
            return run(list(command), capture_output=True, text=True, check=False, timeout=20).stdout
        except (OSError, subprocess.SubprocessError):
            return ""

    free = re.search(r"free percentage:\s*(\d+)%", said("memory_pressure"))
    total = re.search(r"\d+", said("sysctl", "-n", "hw.memsize"))
    if free:
        strain["memory_free"] = int(free[1]) / 100
        if total:
            strain["memory_free_gb"] = round(strain["memory_free"] * int(total[0]) / 2 ** 30, 1)
    swap = said("sysctl", "-n", "vm.swapusage")
    for key, label in (("swap_total_mb", "total"), ("swap_used_mb", "used")):
        found = re.search(rf"{label} = ([\d.]+)M", swap)
        if found:
            strain[key] = round(float(found[1]))
    return strain


def strain_warnings(strain: dict) -> list[str]:
    """What to say before a game starts on a Mac with too little to spare.

    Live 2026-11-27, one evening, a dozen sessions compiling beside the game:
    macOS ran out of application memory with Civ VI at 6.87 GB and offered to
    force-quit it (the game fell back to its main menu from the staging
    room), and at a load average of 40 the window query went unanswered and
    START GAME was taken as pressed. Neither looked like what it was."""
    warnings = []
    free = strain.get("memory_free_gb")
    if free is not None and free < CIV_MEMORY_GB:
        warnings.append(f"only {free:.1f} GB of memory is free ({strain['memory_free']:.0%}); Civ VI "
                        f"takes about {CIV_MEMORY_GB - 1:.0f} GB and macOS closes it when there "
                        "is none: quit other apps, or stop the builds, first")
    load, cores = strain.get("load"), strain.get("cores")
    if load and cores and load[0] > LOAD_PER_CORE * cores:
        warnings.append(f"the load average is {load[0]:.0f} on {cores} cores; the setup's "
                        "screen reads and clicks will be slow and may need a second try")
    return warnings


def strain_line(strain: dict) -> str:
    free, load = strain.get("memory_free_gb"), strain.get("load")
    return ("host: "
            + (f"{free:.1f} GB memory free ({strain['memory_free']:.0%})" if free is not None
               else "memory unread")
            + (f", swap {strain['swap_used_mb']} of {strain['swap_total_mb']} MB"
               if strain.get("swap_used_mb") is not None and strain.get("swap_total_mb") else "")
            + (f", load {load[0]:.0f} on {strain.get('cores')} cores" if load else ""))


#: In the run directory: the Civ VI process this run launched.
LAUNCHED = "launched.json"


def note_launched(run_dir: Path, pid: int) -> None:
    (run_dir / LAUNCHED).write_text(json.dumps({"pid": int(pid), "utc": utc()}))


def launched_here(run_dir: Path, running: list[int] | None = None) -> bool:
    """Whether the Civ VI now running is the one this run launched: a harness
    that comes up by `--attach` (the supervisor's, after the first one died)
    closes it at the game's ending or on `--stop --quit-game` as the first
    would have. A Civ VI the person opened and loaded a save into is not ours
    to close, and a run with no record of a launch never closes one.

    Live 2026-11-27 (selfplay-duel-20261127T0654Z): the harness was killed at
    turn 31 and re-attached in four seconds, the game ended at turn 111, and
    the re-attached harness, which had launched nothing itself, left Civ VI on
    the Victory screen for the supervisor to re-attach to every 25 seconds."""
    try:
        pid = int(json.loads((run_dir / LAUNCHED).read_text())["pid"])
    except (OSError, ValueError, KeyError, TypeError):
        return False
    return pid in (env.game_pids() if running is None else running)


def write_current(payload: dict) -> None:
    RUN_ROOT.mkdir(parents=True, exist_ok=True)
    CURRENT.write_text(json.dumps(payload, indent=2))


def read_current() -> dict | None:
    try:
        return json.loads(CURRENT.read_text())
    except (OSError, ValueError):
        return None


#: The bundle's program as a harness: its own name, not one of its workers.
_APP_HARNESS = re.compile(r'(?:^|[\\/"\s])civvis-hotseat(?:\.exe)?(?:"|\s|$)')


def is_harness_command(command: str) -> bool:
    """Whether a command line is this harness: the script, or the bundle's
    program (`tools/package_hotseat.py`, or `tools/civvis_hotseat_app.py` run
    from a checkout) when it is not a decision worker."""
    if "civ6_hotseat.py" in command:
        return True
    if WORKER_COMMAND in command:
        return False
    return bool(_APP_HARNESS.search(command)) or "civvis_hotseat_app.py" in command


def harness_alive(pid: int) -> bool:
    # A gone pid is answered without its command line: on Windows reading one
    # starts PowerShell (`env.windows_command_lines`: 0.6-0.8 s of CPU and 1-2 s
    # on a Snapdragon X laptop, 2026-12-05), and a current.json left by a
    # harness that was killed named a pid that no longer exists.
    return env.pid_alive(pid) and is_harness_command(env.process_command(pid))


#: How long `--stop` waits for the harness to finish: its workers, the
#: record, and with `--quit-game` the whole of `quit_civ` (which can take
#: minutes on a loaded host) on top.
STOP_WAIT_S = 120.0


def stop_wait(quit_game: bool) -> float:
    return STOP_WAIT_S + (QUIT_SECONDS + QUIT_OVERTIME_SECONDS + QUIT_STOP_SECONDS if quit_game else 0.0)


#: Lines of a stopping harness's log that the person who ran `--stop` needs to
#: see: what became of the record, and of Civ VI.
STOP_NEWS = ("[people]", "people's record", "closing Civ VI", "did not close", "resignation")


def stopped_news(log_path: Path, offset: int) -> list[str]:
    try:
        with log_path.open("r", errors="replace") as handle:
            handle.seek(offset)
            text = handle.read()
    except OSError:
        return []
    return [line for line in text.splitlines() if any(news in line for news in STOP_NEWS)]


def installed_game_config() -> dict:
    """The control mod's installed config, or {} where there is none to read:
    no mod installed, or no Civilization VI found at all (`civ6_env.install_dir`
    exits then). `--status` and `--stop --resign` answer on a computer with no
    Civ VI where they expect one: the bundle's own check runs them on a bare
    runner, and a player's game can sit where no search looks. From #6015 to
    2026-11-28 both exited 1 there with "Civilization VI install not found"
    (`hotseat-bundle` runs 46110252483 and 46111136386, which then uploaded no
    bundle)."""
    try:
        return modinstall.installed_config() or {}
    except SystemExit:
        return {}


def resign_unattended(current: dict | None, say=print) -> int:
    """`--stop --resign` with no harness running: the game's record is put
    on the people's record from the run's own summary, which every harness
    writes as it stops (`--stop`, Ctrl-C, Civ VI closed). Before 2026-11-28
    this printed "no hotseat harness is running" and the resignation was lost."""
    run_dir = Path(current["run_dir"]) if current and current.get("run_dir") else None
    if run_dir is None:
        installed = installed_game_config()
        if installed.get("Hotseat") and installed.get("RunTag"):
            run_dir = RUN_ROOT / installed["RunTag"]
    if run_dir is None:
        say("no hotseat game to resign: no harness is running and no hotseat game is installed. "
            "To record a game you gave up: tools/people_elo.py record <run_dir> --winner civvis")
        return 2
    try:
        summary = json.loads((run_dir / "summary.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        say(f"{run_dir.name} has no summary yet (its harness did not finish). Attach to the game "
            "and stop it again (`--attach`, then `--stop --resign`), or record it by hand: "
            f"tools/people_elo.py record {run_dir} --winner civvis --victory resignation")
        return 2
    if not summary.get("person"):
        say(f"{run_dir.name} was played under no --name, so there is no people's record to put the "
            "resignation on")
        return 0
    say(f"no harness is running; putting {run_dir.name} on the people's record as "
        + ("its ending says" if summary.get("result") else "given up (CIVVIS's)"))
    record_person_game(run_dir, say, resigned=not summary.get("result"))
    return 0


def stop_command(args: argparse.Namespace) -> int:
    current = read_current()
    if not current or not harness_alive(current.get("pid", -1)):
        if args.resign:
            return resign_unattended(current)
        print("no hotseat harness is running")
        if args.quit_game and env.game_pids():
            print("Civ VI is still up; it was not started by a running harness, so it is "
                  "left alone (quit it from its menu)")
        return 0
    run_dir = Path(current["run_dir"])
    if args.quit_game and current.get("manual_lobby"):
        print(f"{SCREEN_FREE_FLAG}: Civ VI and the game are yours, so they stay up "
              "(quit Civ VI from its own menu)")
    try:
        offset = (run_dir / "hotseat.log").stat().st_size
    except OSError:
        offset = 0
    (run_dir / "stop.json").write_text(json.dumps({"quit_game": bool(args.quit_game),
                                                   "resign": bool(args.resign),
                                                   "utc": utc()}))
    # Windows has no SIGTERM to send (`os.kill` is TerminateProcess, which
    # skips the teardown below); the harness polls for stop.json instead.
    if os.name != "nt":
        os.kill(int(current["pid"]), signal.SIGTERM)
    if args.quit_game:
        print("stopping, and closing Civ VI from its menu (a minute or two)", flush=True)
    deadline = time.monotonic() + stop_wait(bool(args.quit_game))
    while time.monotonic() < deadline and harness_alive(current["pid"]):
        time.sleep(1.0)
    for line in stopped_news(run_dir / "hotseat.log", offset):
        print(line)
    if harness_alive(current["pid"]):
        print(f"the harness (pid {current['pid']}) is still shutting down; its log: "
              f"{run_dir / 'hotseat.log'}")
        return 1
    print(f"stopped hotseat {current.get('tag')}; log: {run_dir / 'hotseat.log'}")
    return 0


def describe_table(run_dir: Path) -> str | None:
    """The game a run plays, in one line, from its own record."""
    settings = run_settings(run_dir)
    if not settings:
        return None
    seats = jack_seats(int(settings.get("players") or 0), settings.get("civvis_seats"),
                       int(settings.get("firaxis_seats") or 0), settings.get("civvis_slots"))
    agents = settings.get("agents") or []
    table = ", ".join(f"seat {seat} {agents[i] if i < len(agents) else STRATEGY}"
                      for i, seat in enumerate(seats))
    who = ("nobody's seat (" + ("a test stub" if settings.get("auto_human") else "CIVVIS on every seat") + ")"
           if settings.get("civvis_seats") or settings.get("auto_human")
           else f"{settings.get('name') or 'you'} (seat 0, {settings.get('leader') or 'random leader'})")
    return (f"{settings.get('players')} players on {settings.get('map')} {settings.get('map_size')}: "
            f"{who}; {table}")


def last_lobby(run_dir: Path) -> dict | None:
    """A `--manual-lobby` run's game, as the HUD read it back (`hotseat_lobby`)."""
    found = None
    for event in Journal(run_dir / "events.jsonl").read():
        if event.get("kind") == "hotseat_lobby":
            found = event
    return found


def status_command() -> int:
    """What runs, said for a person: the record as JSON (scripts read it),
    then the game in a line, and what to do when the harness and Civ VI
    disagree. A `--manual-lobby` run says the game the person set up."""
    current = read_current()
    civ = bool(env.game_pids())
    if not current:
        # Only a running game makes an installed one worth naming.
        installed = installed_game_config() if civ else {}
        if installed.get("Hotseat") and installed.get("RunTag"):
            print(f"no harness is running, but Civ VI is up with the hotseat game "
                  f"{installed['RunTag']} installed: CIVVIS's seats are not being played. "
                  + ("Run the same `--manual-lobby` command again to pick it up."
                     if installed.get("RequireHarness") else
                     "`civ6-hotseat.sh --attach` picks it up."))
            return 0
        print("no hotseat game on record")
        return 0
    alive = harness_alive(current.get("pid", -1))
    print(json.dumps(dict(current, harness_running=alive, civ_running=civ), indent=2))
    run_dir = Path(current["run_dir"])
    if current.get("manual_lobby"):
        lobby = last_lobby(run_dir)
        if lobby is None:
            print("a --manual-lobby run: waiting for the Hot Seat game you set up to start")
        else:
            civvis, _ = lobby_seats(lobby)
            print("a --manual-lobby run: " + describe_lobby(lobby, civvis,
                                                           person=current.get("name"),
                                                           agents=current.get("agents")))
    else:
        table = describe_table(run_dir)
        if table:
            print(f"the game: {table}")
    if not alive and civ:
        print(f"the harness (pid {current.get('pid')}) is gone and Civ VI is up: CIVVIS's seats "
              "are not being played. `civ6-hotseat.sh --attach` picks the game up.")
    elif alive and not civ:
        print("Civ VI is not running; the harness ends by itself once it sees that")
    turns = run_dir / "turns.jsonl"
    if turns.is_file():
        for line in turns.read_text().splitlines()[-8:]:
            print(line)
    return 0


class Stop(Exception):
    """The run is stopped: why, as the log says it, and the summary's `reason`
    where that has words of its own."""

    def __init__(self, why: str, reason: str | None = None):
        super().__init__(why)
        self.reason = reason


#: summary.json's `reason` for a table stopped because its game was not set up
#: as asked. Not a game: a runner replays it from a fresh start, never a save.
SETUP_FAULT_REASON = "setup fault"


# ------------------------------------------------------------ the manual lobby
#
# `--manual-lobby`: the person sets the Hot Seat game up and starts it; this
# installs the mod, reads the log and writes orders, and nothing else. It runs
# screen-free (`civ6_control/screen_free.py`), and every message is written for
# somebody who has never seen this project.

#: The seats a person-facing install can play: every Human row after the
#: first, up to five. All five get an agent context whatever the lobby holds
#: (a copy of the ~1 MB agent each), so the person never declares a player
#: count up front. A count would have to match the lobby, and a different count
#: means a different file list, which Civ VI notices only on its next launch
#: (`Mods.sqlite` is an mtime index). A context whose seat is not a Human row
#: never acts: the hotseat local player is always a Human row, and each context
#: acts only on its own seat (`CivvisSeat.gate`).
MANUAL_SEATS = [1, 2, 3, 4, 5]
#: The harness rewrites its beat this often; the mod treats it as live while it
#: is at most HARNESS_FRESH_S old (`CivvisHarness.live`, SQLite's clock).
HARNESS_BEAT_S = 2.0
HARNESS_FRESH_S = 20
#: The mod's freshness read, as its three scripts send it (`CivvisHarness.read`;
#: `tools/test_civ6_hotseat_manual_lobby.py` holds the Lua to this text).
HARNESS_AGE_SQL = ("SELECT CAST(strftime('%s','now') AS INTEGER) - beat AS age"
                   " FROM civvis.harness WHERE run = '{run}'")
#: A CIVVIS turn this quiet gets a note in the terminal, at most this often.
MANUAL_STALL_NOTE_S = 300.0
#: The game loaded CIVVIS but no lobby record came this long after.
LOBBY_LATE_S = 90.0

START_CIV = "Start Civilization VI."
RESTART_CIV = ("Civ VI is already running, and it looks for mods only when it starts: "
               "quit it completely (Civ VI menu -> Quit) and start it again.")
MANUAL_STEPS = """\
CIVVIS is installed. Now set up the game in Civilization VI yourself:
  1. {start}
  2. Main menu -> Multiplayer -> Hot Seat.
  3. Choose the map, speed and anything else you like, then Confirm Settings.
  4. In the staging room the first row is you. Add a player for each seat
     CIVVIS should play and set it to Human (up to {most}); AI rows are
     Civ VI's own AI.
  5. Start Game.
CIVVIS plays its seats from the first turn. Keep this window open while you
play: Ctrl-C here (or `tools/civ6_hotseat.py --stop`) stops CIVVIS and leaves
Civ VI and your game alone.
"""
#: The same with `--front-lobby` installed (`modinstall.front_menu`): the game
#: opens on the Hot Seat setup page and CIVVIS's rows are already seated.
FRONT_STEPS = """\
CIVVIS is installed. Now set up the game in Civilization VI:
  1. {start}
  2. Civ VI opens on its Hot Seat setup page by itself. Choose the map, speed
     and anything else you like, then Confirm Settings.
  3. In the staging room the rows named CIVVIS are your opponents (up to
     {most}); switch a row to AI for Civ VI's own AI there. Start Game.
If Civ VI stays on its main menu, go to Multiplayer -> Hot Seat yourself, and
set each row CIVVIS should play to Human.
CIVVIS plays its seats from the first turn. Keep this window open while you
play: Ctrl-C here (or `tools/civ6_hotseat.py --stop`) stops CIVVIS and leaves
Civ VI and your game alone.
"""
#: ★ THE QUICK GAME IS OUR SINGLE-PLAYER GAME. Operator 2026-12-07 (/loop):
#: "make the civvis playtesting experience as close as possible for the player
#: to our single player settings". The ladder's own games are 6 players on a
#: Small Continents map at Online speed, Lv 8 Deity, every game mode off and
#: every victory on (T11's conductor, ~/civvis-score-tools/bench/run_t11.py:
#: `MAPS[None]` = Continents.lua + MAPSIZE_SMALL, Lv 8 eight games in ten;
#: `civ6_play.GAME_MODES` all off; the live seat's `CIVVIS_SPEED`). Civ VI's own
#: Hot Seat defaults differ in four: the map (SetupParameters.xml gives a
#: multiplayer game Pangaea.lua and single player Continents.lua, its two `Map`
#: rows), the start position (its two `StartPosition` rows, :31-32: single
#: player 2 Standard, Hot Seat 1 Balanced; the ladder never sets it, so every
#: ladder game is Standard), every row's Difficulty (`PlayerDifficulty`,
#: Prince), and the game modes, which persist from the last game set up on the
#: install (see `civ6_play.GAME_MODES`). Every other setting has one default
#: for both (2026-12-08, every SetupParameters row with a `SupportsSinglePlayer`
#: or `SupportsHotSeat` of 0, the expansions' and DLCs' included). A quick game
#: sets this table on the setup page before it confirms and puts every row at
#: its Difficulty (mod/CivvisFrontLobby.lua `Table`; at Settler, Chieftain, or
#: Warlord, CIVVIS Human rows are clamped to Prince so Civ VI's
#: `PLAYER_IS_LOW_DIFFICULTY_HUMAN` modifiers never grant CIVVIS combat or XP
#: bonuses). CIVVIS seats play fairly with no AI cheats or difficulty bonuses
#: by default (`docs/CIV6_HOTSEAT_HANDICAP.md`; explicit `--agent-cheat-level`
#: still opts in). `--quick-game` names it; a game the player sets up by hand
#: is theirs.
QUICK_TABLE = {"Map": "Continents.lua", "MapSize": "MAPSIZE_SMALL", "StartPosition": 2,
               "GameSpeed": "GAMESPEED_ONLINE", "Difficulty": "DIFFICULTY_DEITY",
               "ModesOff": True}
#: Difficulties below Prince where Civ VI gives Human slots combat and XP
#: bonuses (`Base/Assets/Gameplay/Data/Leaders.xml:1468-1481, 5950-5955`).
LOW_HUMAN_BONUS_DIFFICULTIES = frozenset({
    "DIFFICULTY_SETTLER", "DIFFICULTY_CHIEFTAIN", "DIFFICULTY_WARLORD",
})
#: The game modes a quick game switches off: every one the ladder clears.
QUICK_MODES = tuple(play.GAME_MODES)
#: Row-level AI bonus sentinel (`modinstall.ROW_LEVEL`), retained for explicit
#: handicap tooling and tests; quick games do not attach AI cheats by default.
QUICK_AI_BONUSES = modinstall.ROW_LEVEL


def parse_quick_seat_difficulties(raw) -> tuple[dict[str, str] | None, str | None]:
    """Parse `--quick-seat-difficulties` (`SEAT=DIFFICULTY_*,...`, 0-indexed seats)."""
    if isinstance(raw, dict):
        items = list(raw.items())
    else:
        text = str(raw).strip()
        if not text:
            return None, "--quick-seat-difficulties: expected SEAT=DIFFICULTY_*, comma separated"
        items = []
        for entry in text.split(","):
            part = entry.strip()
            if not part:
                continue
            sep = "=" if "=" in part else ":" if ":" in part else ""
            if not sep:
                return None, f"--quick-seat-difficulties: {part!r} must be SEAT=DIFFICULTY_*"
            k, v = part.split(sep, 1)
            items.append((k.strip(), v.strip()))
    if not items:
        return None, "--quick-seat-difficulties: expected at least one SEAT=DIFFICULTY_* entry"
    parsed: dict[str, str] = {}
    valid = set(play.LADDER)
    for k, v in items:
        try:
            seat = int(k)
        except (TypeError, ValueError):
            return None, f"--quick-seat-difficulties: seat {k!r} must be 0..{MAX_QUICK_PLAYERS - 1}"
        if isinstance(k, bool) or not (0 <= seat < MAX_QUICK_PLAYERS):
            return None, f"--quick-seat-difficulties: seat {seat} must be 0..{MAX_QUICK_PLAYERS - 1}"
        diff = str(v).strip().upper()
        if diff not in valid:
            return None, f"--quick-seat-difficulties: {v!r} is not one of {', '.join(play.LADDER)}"
        parsed[str(seat)] = diff
    return parsed, None


def quick_table_for(args: argparse.Namespace) -> dict:
    """The quick game's table: `QUICK_TABLE` with any `--quick-*` overrides."""
    table = dict(QUICK_TABLE)
    if getattr(args, "quick_map", None):
        table["Map"] = args.quick_map
    if getattr(args, "quick_map_size", None):
        table["MapSize"] = args.quick_map_size
    if getattr(args, "quick_speed", None):
        table["GameSpeed"] = args.quick_speed
    if getattr(args, "quick_difficulty", None):
        table["Difficulty"] = args.quick_difficulty
    if getattr(args, "quick_players", None):
        table["Players"] = int(args.quick_players)
    seat_diffs = getattr(args, "quick_seat_difficulties", None)
    if seat_diffs:
        if isinstance(seat_diffs, str):
            parsed, err = parse_quick_seat_difficulties(seat_diffs)
            if err is None and parsed:
                seat_diffs = parsed
        if isinstance(seat_diffs, dict) and seat_diffs:
            table["SeatDifficulties"] = {str(k): str(v) for k, v in seat_diffs.items()}
    leader = getattr(args, "quick_leader", None)
    if leader and str(leader).lower() != play.RANDOM_LEADER:
        table["Leader"] = str(leader)
    return table


def quick_table_words(table: dict) -> str:
    """A quick-game table as one readable phrase (`QUICK_TABLE_WORDS` for `QUICK_TABLE`)."""
    size = table.get("MapSize") or QUICK_TABLE["MapSize"]
    players = table.get("Players") or MAP_SIZE_PLAYERS.get(size, 6)
    size_word = size.removeprefix("MAPSIZE_").title()
    map_raw = Path(str(table.get("Map") or QUICK_TABLE["Map"])).stem
    map_word = {
        "Continents_Islands": "Continents and Islands",
        "InlandSea": "Inland Sea",
        "Archipelago_XP2": "Archipelago",
    }.get(map_raw, map_raw.replace("_XP2", "").replace("_", " "))
    map_desc = (map_word if map_word.lower().startswith(size_word.lower() + " ")
                else f"{size_word} {map_word}")
    speed = (table.get("GameSpeed") or QUICK_TABLE["GameSpeed"]).removeprefix("GAMESPEED_").title()
    base_diff = table.get("Difficulty") or QUICK_TABLE["Difficulty"]
    diff = base_diff.removeprefix("DIFFICULTY_").title()
    seat_diffs = table.get("SeatDifficulties") or {}
    if any(v != base_diff for v in seat_diffs.values()):
        diff_phrase = f"mixed difficulties (base {diff})"
    else:
        diff_phrase = f"{diff} difficulty"
    words = (f"{players} players on a {map_desc} map at {speed} speed, "
             f"{diff_phrase}, no game modes")
    if table.get("Leader"):
        words += f", leader {table['Leader']}"
    return words
#: The same with `--quick-game` installed (`modinstall.front_scripts`): the game
#: also sets CIVVIS's single-player table, confirms it and starts.
QUICK_STEPS = """\
CIVVIS is installed. Now:
  1. {start}
  2. Nothing else. Civ VI opens its Hot Seat setup page, sets it to
     CIVVIS's single-player game ({table}), confirms it, seats the rows named CIVVIS
     (up to {most}, playing fairly with no AI cheats or difficulty bonuses)
     and starts the game by itself.
If it stops on the setup page or in the staging room, press Confirm Settings
or Start Game yourself: whatever CIVVIS could not press is left to you.
CIVVIS plays its seats from the first turn. Keep this window open while you
play: Ctrl-C here (or `tools/civ6_hotseat.py --stop`) stops CIVVIS and leaves
Civ VI and your game alone.
"""


def requested_player_mods(args: argparse.Namespace) -> list[str]:
    """The player companion mods requested for `--manual-lobby`
    (`--standard-mods`, `--bbs`, `--player-mods`), validated and in order."""
    names: list[str] = []
    if getattr(args, "standard_mods", False):
        names.extend(player_mods.STANDARD_UI_NAMES)
    if getattr(args, "bbs", False):
        names.append(player_mods.BBS_NAME)
    raw = getattr(args, "player_mods", None)
    if raw:
        names.extend(player_mods.parse_names(raw))
    return player_mods.parse_names(names)


def manual_lobby_config(args: argparse.Namespace, run_dir: Path, orders_db: Path) -> dict:
    """The person-facing install: every seat in MANUAL_SEATS, gated on this
    harness (`RequireHarness`), and nothing that sets anything on their game.

    The controller settings are the hotseat table's own (`hotseat_config`);
    only what the lobby decides is taken out: no turn limit imposed in game,
    no Create Game defaults (the installer drops the FrontEnd block), no
    leader, no difficulty, no victories switched off.
    """
    table = argparse.Namespace(**vars(args))
    table.players = len(MANUAL_SEATS) + 1
    table.civvis_seats = None
    table.leader = None
    table.victories_off = []
    # `--watch` is a harness table's (`watch_note` says it is off here): the
    # person's install keeps its cover and the seat watch's 180 s.
    table.watch = None
    # Only to satisfy the controller's parser; `MaxTurns` is dropped below.
    table.max_turns = table.max_turns or default_max_turns(table.speed)
    config = hotseat_config(table, run_dir, orders_db)
    config.update({
        "RequireHarness": True,
        "HarnessRun": args.tag,
        "HarnessFreshSeconds": HARNESS_FRESH_S,
        "MaxTurns": None, "Difficulty": None, "PlayerDifficulty": None, "GameSpeed": None,
        "MapScript": None, "MapSize": None, "Leader": None, "HumanPlayers": None,
        "VictoriesOff": [],
    })
    if getattr(args, "front_lobby", False):
        # The installer decides whether this install can carry it
        # (`modinstall.front_menu`); the stamp is what makes a later launch of
        # a mod left behind the shipped menu again (CivvisFrontLobby.lua).
        config.update({"FrontLobby": True, "FrontLobbyAt": int(time.time())})
        seats = front_seats(args)
        if seats is not None:
            config["FrontLobbySeats"] = seats
        if getattr(args, "quick_game", False):
            # Whether the install can carry it is the installer's to say
            # (`modinstall.front_scripts`: all three scripts, or the plain
            # front lobby).
            config["FrontLobbyQuick"] = True
            # Our single-player table (`QUICK_TABLE`), with any `--quick-*`
            # overrides from the initial screen. CIVVIS seats play fairly with
            # no AI cheats by default (only an explicit `--agent-cheat-level`,
            # already populated by `hotseat_config` above, attaches bonuses).
            table_cfg = quick_table_for(args)
            config["FrontLobbyTable"] = {**table_cfg, "Modes": list(QUICK_MODES)}
            # Duel (2) and Tiny (4) tables have fewer rows than `MANUAL_SEATS`
            # unless `--quick-players` overrides the player count; ask the staging
            # room to seat only the rows that exist on this table so Start Game is
            # not declined for absent seats.
            table_players = (table_cfg.get("Players")
                             or MAP_SIZE_PLAYERS.get(table_cfg["MapSize"], len(MANUAL_SEATS) + 1))
            requested = seats or list(MANUAL_SEATS)
            fitted = [seat for seat in requested if seat < table_players]
            if fitted and fitted != requested:
                config["FrontLobbySeats"] = fitted
            if config.get("HotseatAgentCheatLevels"):
                active_seats = {str(seat) for seat in (fitted or requested)}
                kept = {k: v for k, v in config["HotseatAgentCheatLevels"].items()
                        if k in active_seats}
                if kept:
                    config["HotseatAgentCheatLevels"] = kept
                else:
                    config.pop("HotseatAgentCheatLevels", None)
                    config.pop("HotseatAgentCheatNewGame", None)
    wanted_mods = requested_player_mods(args)
    if wanted_mods:
        config["PlayerMods"] = wanted_mods
    return config


def front_seats(args: argparse.Namespace) -> list[int] | None:
    """`--front-seats`: the rows the front lobby makes CIVVIS's, None for every
    row the game filled with its AI (`MANUAL_SEATS`). The CIVVIS window's
    seat picker passes it when the player gave some rows to Civ VI's own AI."""
    given = getattr(args, "front_seats", None)
    if not given:
        return None
    if isinstance(given, list):
        return given
    seats = sorted({int(seat) for seat in str(given).replace(" ", "").split(",") if seat})
    return seats


class HarnessBeat:
    """This harness's pulse in the orders database.

    The person-facing mod plays and writes only while this row is fresh
    (`CivvisHarness`). Stopping deletes it and a crash lets it go stale, so
    either way the game is the person's again within seconds.
    """

    SCHEMA = ("CREATE TABLE IF NOT EXISTS harness "
              "(run TEXT PRIMARY KEY, beat INTEGER NOT NULL, pid INTEGER)")

    def __init__(self, path: Path, run: str, every_s: float = HARNESS_BEAT_S,
                 clock=time.monotonic):
        self.path, self.run, self.every_s, self.clock = Path(path), run, every_s, clock
        self.last: float | None = None
        self._conn: sqlite3.Connection | None = None
        self._schema_ready = False

    def _connect(self) -> sqlite3.Connection:
        if self._conn is None:
            conn = sqlite3.connect(str(self.path), timeout=2.0)
            conn.execute("PRAGMA journal_mode=WAL")
            conn.execute("PRAGMA synchronous=NORMAL")
            conn.execute("PRAGMA busy_timeout=5000")
            self._conn = conn
            self._schema_ready = False
        if not self._schema_ready:
            with self._conn:
                self._conn.execute(self.SCHEMA)
            self._schema_ready = True
        return self._conn

    def close(self) -> None:
        if self._conn is not None:
            try:
                self._conn.close()
            except sqlite3.Error:
                pass
            self._conn = None
            self._schema_ready = False

    def beat(self) -> bool:
        now = self.clock()
        if self.last is not None and now - self.last < self.every_s:
            return True
        try:
            db = self._connect()
            with db:
                db.execute("INSERT OR REPLACE INTO harness (run, beat, pid) VALUES (?, ?, ?)",
                           (self.run, int(time.time()), os.getpid()))
            self.last = now
            return True
        except sqlite3.Error:
            self.close()
            return False

    def age(self) -> int | None:
        """The beat's age in seconds, read exactly as the mod reads it."""
        try:
            with closing(sqlite3.connect(":memory:")) as db:
                db.execute("ATTACH DATABASE ? AS civvis", (str(self.path),))
                rows = db.execute(HARNESS_AGE_SQL.format(
                    run=self.run.replace("'", "").replace("\\", ""))).fetchall()
        except sqlite3.Error:
            return None
        return int(rows[0][0]) if rows and rows[0][0] is not None else None

    def clear(self) -> None:
        try:
            db = self._connect()
            with db:
                db.execute("DELETE FROM harness WHERE run = ?", (self.run,))
        except sqlite3.Error:
            pass
        finally:
            self.close()


class ModdingLog:
    """What Civ VI itself says about each game it sets up (`Logs/Modding.log`).

    Independent of the mod, so it can say what the mod cannot: that a game
    started without CIVVIS in it, or as something other than Hot Seat. A game
    is a block opened by `Stage: Configure Content`, carrying `Game Mode:`
    (`HOTSEAT`, `Single-Player`), `Map Script:`, `Human Players:` and `AI
    Players:`, then one `Applying Component - <id> (<action>)` line per mod
    action applied (`CivvisControlAgentUI` is ours), and closed by the next
    `Stage:` line (`Initializing a new game`).

    A block with no closing line is given up after `settle_s` seconds in which
    the log said nothing more, not `settle_s` after it opened: on a Windows
    laptop with 4 GB (2026-12-16) our component was applied 34.6 s into the
    block, after a steady stream of other lines (the longest pause 6.5 s), and
    a clock started at the opening line told the player to quit a game CIVVIS
    was in.
    """

    LINE = re.compile(r"^\[[\d.]+\]\s?(.*)$")
    FIELDS = (("Game Mode:", "mode", str), ("Map Script:", "map", str),
              ("Human Players:", "humans", int), ("AI Players:", "ais", int))
    OURS = "Applying Component - CivvisControlAgentUI"

    def __init__(self, path: Path | None = None, clock=time.monotonic, settle_s: float = 30.0):
        self.path = Path(path) if path else env.logs_dir() / "Modding.log"
        self.clock, self.settle_s = clock, settle_s
        self.offset, self.inode = self._stat()
        # Until the game writes something here (`watch.LogFollower`).
        self.follower = None if path else watch.LogFollower(self.path)
        self.opened_wall = time.time()
        self.partial = ""
        self._decoder = codecs.getincrementaldecoder("utf-8")("replace")
        self.block: dict | None = None

    def _stat(self) -> tuple[int, int | None]:
        try:
            stat = self.path.stat()
        except OSError:
            return 0, None
        return stat.st_size, stat.st_ino

    def poll(self) -> list[dict]:
        """The games set up since the last poll, each once."""
        moved = self.follower.moved() if self.follower is not None else None
        if moved is not None:
            self.path, self.partial = moved, ""
            self._decoder.reset()
            self.offset, self.inode = self._stat()
            try:
                if self.path.stat().st_mtime >= self.opened_wall:
                    self.offset = 0  # this start's log, all of it news
            except OSError:
                pass
        size, inode = self._stat()
        if inode != self.inode or size < self.offset:
            # Civ VI starts a fresh log each launch.
            self.offset, self.inode, self.partial = 0, inode, ""
            self._decoder.reset()
        chunk = ""
        if size > self.offset:
            try:
                with self.path.open("rb") as handle:
                    handle.seek(self.offset)
                    raw = handle.read()
                    self.offset += len(raw)
                chunk = self._decoder.decode(raw, final=False)
            except OSError:
                chunk = ""
        if chunk:
            self.follower = None
        lines = (self.partial + chunk).split("\n")
        self.partial = lines.pop()
        if chunk and self.block is not None:
            self.block["at"] = self.clock()  # still being written
        done = []
        for raw_line in lines:
            raw = raw_line.rstrip("\r")
            match = self.LINE.match(raw.strip())
            text = (match.group(1) if match else raw).strip()
            if text == "Stage: Configure Content":
                if self.block is not None:
                    done.append(self.block)
                self.block = {"mode": None, "map": None, "humans": None, "ais": None,
                              "civvis": False, "stage": None, "at": self.clock()}
            elif self.block is None:
                continue
            elif text.startswith("Stage:"):
                self.block["stage"] = text[len("Stage:"):].strip()
                done.append(self.block)
                self.block = None
            elif text.startswith(self.OURS):
                self.block["civvis"] = True
            else:
                for prefix, key, cast in self.FIELDS:
                    if text.startswith(prefix) and self.block[key] is None:
                        try:
                            self.block[key] = cast(text[len(prefix):].strip())
                        except ValueError:
                            pass
        if self.block is not None and self.clock() - self.block["at"] > self.settle_s:
            done.append(self.block)
            self.block = None
        return done


def modding_verdict(block: dict) -> str | None:
    """What a person needs to hear about a game Civ VI set up, if anything."""
    mode = str(block.get("mode") or "")
    if mode and mode.upper() != "HOTSEAT":
        return (f"Civ VI started a {mode} game; CIVVIS plays only Hot Seat games "
                "(main menu -> Multiplayer -> Hot Seat). This window keeps waiting.")
    if mode and not block.get("civvis"):
        return ("⚠ Civ VI started this Hot Seat game without the CIVVIS mod, because it was "
                "already running when the mod was installed: quit Civ VI completely, start it "
                "again, and set the game up again. This window keeps waiting.")
    return None


def _rows(seats: list[int]) -> str:
    """Seats as the staging room numbers them: row N is seat N-1."""
    named = [f"row {seat + 1}" for seat in seats]
    return named[0] if len(named) == 1 else ", ".join(named[:-1]) + " and " + named[-1]


def lobby_seats(lobby: dict, installed: list[int] = MANUAL_SEATS) -> tuple[list[int], list[str]]:
    """The CIVVIS seats in the game the person set up, and what is wrong with it.

    Every Human row after the first is a CIVVIS seat; AI rows are Civ VI's own.
    Each problem is one sentence saying what to do about it.
    """
    players = [p for p in lobby.get("players") or [] if isinstance(p, dict)]
    humans = sorted(int(p["id"]) for p in players
                    if p.get("slot") == "human" and isinstance(p.get("id"), (int, float)))
    problems = []
    if HUMAN_SEAT not in humans:
        problems.append("The first row is not Human, but it is yours: quit to the main menu, "
                        "set it to Human, and start the game again.")
    civvis = [seat for seat in humans if seat in installed]
    beyond = [seat for seat in humans if seat != HUMAN_SEAT and seat not in installed]
    if beyond:
        one = len(beyond) == 1
        problems.append(
            f"{_rows(beyond)} {'is' if one else 'are'} Human, but CIVVIS plays at most "
            f"{len(installed)} seats (rows 2-{max(installed) + 1}), so {'its' if one else 'their'} "
            f"turns will wait for a person: set {'it' if one else 'them'} to AI and start "
            "the game again.")
    if not civvis:
        problems.append("Only your row is Human, so CIVVIS has no seat to play: quit to the "
                        "main menu, set the Hot Seat game up again with at least one more "
                        "player set to Human, and start it. This window keeps waiting.")
    return civvis, problems


def describe_lobby(lobby: dict, civvis: list[int], stub: bool = False,
                   person: str | None = None, agents: dict | None = None) -> str:
    """The game as Civ VI reports it, in one line: the person by `--name`
    and each CIVVIS seat by its agent where the run names them."""
    agents = {int(seat): agent for seat, agent in (agents or {}).items()}
    players = sorted((p for p in lobby.get("players") or [] if isinstance(p, dict)),
                     key=lambda p: p.get("id", 99))
    seats = []
    for player in players:
        seat = int(player.get("id", -1))
        if seat == HUMAN_SEAT:
            who = "test stub" if stub else f"{person} (you)" if person else "you"
        elif seat in civvis:
            who = seat_name(seat, agents.get(seat))
        elif player.get("slot") == "human":
            who = "a person"
        else:
            who = "Civ VI AI"
        detail = ", ".join(str(v) for v in (player.get("slot"), player.get("difficulty"),
                                             player.get("leader")) if v)
        seats.append(f"row {seat + 1} {who} ({detail})")
    limit = lobby.get("max_turns")
    return (f"the game: {'Hot Seat' if lobby.get('hotseat') else 'NOT Hot Seat'}, "
            f"{len(players)} players on {lobby.get('map')} {lobby.get('size')} at "
            f"{lobby.get('speed')}, turn limit {limit if limit not in (None, -1) else '?'}; "
            + "; ".join(seats))


def quick_table_read_back(lobby: dict, table: dict | None = None) -> list[str]:
    """What of `table` (default `QUICK_TABLE`) the started game does not hold,
    from its own record (`hotseat_lobby`): the map, size, start position, speed,
    every row's Difficulty, and row 1's Leader when requested. [] when the game
    matches. The game modes are not in the record; the setup page's own line
    says what it switched off (`CIVVIS_FRONT_LOBBY table ...` in Automation.log)."""
    want = table or QUICK_TABLE
    differs = []
    script = str(lobby.get("map") or "")
    if not script.endswith(want["Map"]):
        differs.append(f"map {script or '?'} (ours {want['Map']})")
    for key, field in (("MapSize", "size"), ("StartPosition", "start"), ("GameSpeed", "speed")):
        if lobby.get(field) != want[key]:
            differs.append(f"{field} {lobby.get(field) or '?'} (ours {want[key]})")
    players = [p for p in lobby.get("players") or [] if isinstance(p, dict)]
    wanted_players = want.get("Players")
    if wanted_players is not None and len(players) != wanted_players:
        differs.append(f"players {len(players)} (ours {wanted_players})")
    seat_diffs = want.get("SeatDifficulties") or {}
    off = []
    for p in players:
        pid = int(p.get("id", -1))
        expected = seat_diffs.get(str(pid)) or seat_diffs.get(pid) or want["Difficulty"]
        if expected in LOW_HUMAN_BONUS_DIFFICULTIES and pid != HUMAN_SEAT and p.get("slot") == "human":
            expected = "DIFFICULTY_PRINCE"
        if p.get("difficulty") != expected:
            off.append((pid + 1, expected))
    off.sort()
    if off:
        if seat_diffs:
            details = ", ".join(f"row {row} expected {exp}" for row, exp in off)
            differs.append(f"difficulty mismatch ({details})")
        else:
            rows = [row for row, _exp in off]
            differs.append(f"row{'s' if len(rows) > 1 else ''} {', '.join(map(str, rows))} not at "
                           f"{want['Difficulty']}")
    wanted_leader = want.get("Leader")
    if wanted_leader:
        person = next((p for p in players if p.get("id") == HUMAN_SEAT), {})
        if person.get("leader") != wanted_leader:
            differs.append(f"leader {person.get('leader') or '?'} (ours {wanted_leader})")
    return differs


def manual_stall_note(monitor: Monitor, log: Log, now: float) -> bool:
    """A CIVVIS turn gone quiet, said in the terminal; nothing is clicked."""
    # Never noted is not "noted at 0": `time.monotonic()` counts from boot, so
    # a machine up less than MANUAL_STALL_NOTE_S would never say anything.
    if monitor.stall_noted_at is not None and now - monitor.stall_noted_at < MANUAL_STALL_NOTE_S:
        return False
    monitor.stall_noted_at = now
    log(f"⚠ {monitor.name(monitor.active)} has made no move for "
        f"{int(now - monitor.last_event)} s on its turn. Nothing here clicks in --manual-lobby "
        "mode: if Civ VI shows a screen waiting for a click, close it (its own button, or Esc); "
        "if the map shows NEXT TURN, press it. CIVVIS carries on once the turn moves.")
    return True


def manual_seat_agents(args: argparse.Namespace, civvis: list[int]) -> dict[int, str]:
    """Each CIVVIS seat's roster agent at a `--manual-lobby` table, as its install
    names it: `--agents` in the order of every seat the install can play
    (`MANUAL_SEATS`, `manual_lobby_config`), so row 3 is the third agent whether
    or not row 2 is seated. Empty without `--agents` (jack on every seat)."""
    if not getattr(args, "agents", None):
        return {}
    named = seat_agents(args, MANUAL_SEATS)
    return {seat: named[seat] for seat in civvis if seat in named}


def manual_table_record(monitor: Monitor, args: argparse.Namespace, civvis: list[int],
                        lobby: dict, began: dict) -> dict:
    """A `--manual-lobby` game's ending and setup, as `table_record` says a
    launched one's, from the game the person set up (`hotseat_lobby`, the HUD's
    read-back) and not the command line, whose game settings are not used:
    the players in the game, its map, size, speed and turn limit, and the
    person's difficulty and leader (row 1, seat 0). Before 2026-11-28 this run
    wrote no ending at all, so a named person's game never reached the
    people's record."""
    players = sorted((p for p in lobby.get("players") or [] if isinstance(p, dict)),
                     key=lambda p: p.get("id", 99))
    person = next((p for p in players if p.get("id") == HUMAN_SEAT), {})
    limit = lobby.get("max_turns")
    table = argparse.Namespace(**vars(args))
    table.players = len(players) or None
    table.map, table.map_size, table.speed = lobby.get("map"), lobby.get("size"), lobby.get("speed")
    table.max_turns = limit if isinstance(limit, int) and limit > 0 else None
    table.difficulty, table.leader = person.get("difficulty"), person.get("leader")
    agents = manual_seat_agents(args, civvis)
    table.agents = [agents[seat] for seat in civvis] if agents else None
    return table_record(monitor, table, civvis, began)


def publish_to_workshop(config: dict, copy: Path, log: Log) -> Path:
    """Hand a person-facing run's settings to the Workshop copy of the mod
    (`civ6_control/workshop.py`): nothing is installed, so neither macOS's App
    Management permission nor `Civ6.app`'s seal is touched. What that build
    does not carry is switched off here, with a line saying so. A DLC install
    left by an earlier run would replace the same screens: it is removed."""
    config.pop("FrontLobbyQuick", None)
    config.pop("FrontLobbyTable", None)
    if any(level == QUICK_AI_BONUSES for level in (config.get("HotseatAgentCheatLevels") or {}).values()):
        # The quick game's AI bonuses ride on its table; the Workshop copy
        # carries neither (no CivvisHotseatHandicap.lua).
        config.pop("HotseatAgentCheatLevels", None)
        config.pop("HotseatAgentCheatNewGame", None)
    for key, what in (("HotseatSeeThrough", "see-through wait (your own map during the other "
                                            "seats' turns); the cover is dark for this game"),
                      ("FrontLobby", "front lobby (--front-lobby): set the game up in Civ VI by "
                                     "hand")):
        if config.get(key):
            config[key] = False
            log(f"the Workshop copy of the mod has no {what}")
    config.pop("FrontLobbyAt", None)
    if config.pop("PlayerMods", None):
        log("the Workshop copy of the mod does not manage companion UI/BBS mods")
    workshop.publish(config)
    if modinstall.mod_present():
        try:
            modinstall.uninstall()
            log("removed an older CIVVIS install from the game's DLC folder: the Workshop copy "
                "plays in its place")
        except Exception as error:  # noqa: BLE001 - it is quiet without its own run's beat
            log(f"an older CIVVIS install is still in the game's DLC folder ({error}); it does "
                "nothing without its own run, but remove it when you can: "
                "python3 tools/civ6_control/install.py --uninstall")
    return copy


def _move_journal(source: Path, destination: Path) -> None:
    """Allow a Windows reader a moment to release a sharing or byte-range lock."""
    for pause in (0.025, 0.075, 0.2):
        try:
            source.replace(destination)
            return
        except OSError as error:
            if getattr(error, "winerror", None) not in (32, 33):
                raise
            time.sleep(pause)
    source.replace(destination)


def _archive_seat_journal(events: Path, archive: Path, fresh: bool | None) -> None:
    """Keep only the new game's suffix. The relay and workers have closed the file."""
    try:
        info = events.stat()
    except FileNotFoundError:
        return
    size = info.st_size
    if not size or not stat.S_ISREG(info.st_mode):
        return
    cut = size
    if fresh is not False:
        # A new Single Player seat can have its fresh marker at byte zero.
        # Hot Seat has no explicit list, so a lone initial marker is old.
        with events.open("rb") as source:
            for line in source:
                if b'"loaded"' not in line:
                    continue
                try:
                    event = json.loads(line)
                except ValueError:
                    continue
                if isinstance(event, dict) and event.get("kind") == "loaded":
                    cut = source.tell() - len(line)
        if not cut:
            if fresh:
                return
            cut = size

    # A late-game journal can be hundreds of MB. Stage only the new
    # records, usually just a load marker. Close both handles before
    # renaming on Windows and retain the complete original until then.
    with tempfile.TemporaryDirectory(dir=events.parent) as folder:
        staged = Path(folder) / events.name
        with staged.open("wb") as out:
            if cut < size:
                with events.open("rb") as source:
                    source.seek(cut)
                    shutil.copyfileobj(source, out)
        _move_journal(events, archive)
        try:
            _move_journal(staged, events)
        except OSError:
            _move_journal(archive, events)
            raise
        if cut < size:
            with archive.open("r+b") as old:
                old.truncate(cut)


def _reset_session_storage(orders_db: Path, run_dir: Path, tag: str,
                           seats: list[int], generation: int, *, fresh_loads: set[int] | None = None) -> None:
    """Clear prior-game orders/ready rows in-place (preserving the orders.sqlite
    inode Civ VI has ATTACHed) and archive old seat journal rows before the
    latest `loaded` record so a reloaded save or 2nd game starts cleanly.

    Single Player supplies the seats whose agents loaded for this particular
    game. Stop its companion if the reset fails, before starting any worker
    with an earlier game's answers. Hot Seat retains its best-effort reset."""
    try:
        with closing(sqlite3.connect(str(orders_db), timeout=5.0)) as db, db:
            db.execute("PRAGMA synchronous=NORMAL")
            db.execute("DELETE FROM ready")
            db.execute("DELETE FROM orders WHERE frame < 990")
    except sqlite3.Error:
        if fresh_loads is not None:
            raise
    for seat in seats:
        seat_dir = run_dir / modinstall.hotseat_seat_tag(tag, seat)
        events_path = seat_dir / "events.jsonl"
        try:
            _archive_seat_journal(events_path, seat_dir / f"events.session-{generation}.jsonl",
                                  None if fresh_loads is None else seat in fresh_loads)
        except OSError:
            if fresh_loads is not None:
                raise


class NotPlayed(Exception):
    """The run ends before its game: the program's exit status, and the
    summary's `reason` where it has one of its own."""

    def __init__(self, status: int, reason: str | None = None):
        super().__init__(reason or status)
        self.status, self.reason = status, reason


def new_tag() -> str:
    return "hotseat-" + datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")


def open_log(run_dir: Path) -> Log:
    """The run's folder, ready for this harness, and its log."""
    run_dir.mkdir(parents=True, exist_ok=True)
    # A stop request is for the harness it was sent to, not a later --attach.
    (run_dir / "stop.json").unlink(missing_ok=True)
    return Log(run_dir / "hotseat.log")


def hold_civ(tag: str, log: Log) -> bool:
    """Take the lock on Civ VI for this run, or say who has it."""
    if gamelock.acquire(tag, require_verification_intent=False, honour_operator_halt=False):
        return True
    log(f"another run holds Civ VI: {gamelock.foreign_run(tag) or gamelock.describe()}")
    return False


class HotseatRun:
    """One run of the harness, from its lock on Civ VI to its last log line.

    `ScriptedTable` (a game this harness sets up, resumes or drives) and
    `ManualLobby` (a game the person sets up) say what is their own: `set_up`,
    `one_pass`, `table`, `let_go`. This is what both do, and nothing here may
    touch the screen: the manual lobby runs without the modules that could."""

    #: How to get an engine when there is none.
    BUILD = "cargo build --release --locked --bin civvis_orders"

    def __init__(self, args: argparse.Namespace, run_dir: Path, orders_db: Path, log: Log):
        self.args, self.run_dir, self.orders_db, self.log = args, run_dir, orders_db, log
        #: The seats CIVVIS plays.
        self.seats: list[int] = []
        #: When the game began and the revision that plays it, for the record.
        self.began: dict = {}
        self.binary: Path | None = None
        self.brains: Brains | None = None
        self.monitor: Monitor | None = None
        self.bridges: list = []
        self.stop_reason = "finished"
        #: The person's decided game is on the record.
        self.recorded = False
        #: The signal that asked this run to stop, once one has.
        self.asked_to_stop: str | None = None

    # ------------------------------------------------ what each kind does itself
    def about(self) -> dict:
        """What `--status` can read of this run beside its tag and folder."""
        raise NotImplementedError

    def kind(self) -> dict:
        """What the summary says of this kind of run, a game or none."""
        return {}

    def set_up(self) -> None:
        """Everything before the first pass, or `NotPlayed`."""
        raise NotImplementedError

    def one_pass(self) -> str | None:
        """One look at the game; why the run is over, once it is."""
        raise NotImplementedError

    def linger(self) -> None:
        """After the last pass of a run that was not stopped."""

    def table(self) -> dict:
        """The ending and the setup, for the summary and the records."""
        raise NotImplementedError

    def let_go(self, request: dict) -> None:
        """Leave Civ VI and the mod as this kind of run should."""
        raise NotImplementedError

    # -------------------------------------------------------------- the run
    def run(self) -> int:
        def on_term(signum, _frame):  # noqa: ANN001
            # Kept as well as raised: raised inside code that catches every error
            # (`civ6_env`'s list of processes, the relay's callbacks) it is gone.
            self.asked_to_stop = f"signal {signum}"
            raise Stop(self.asked_to_stop)

        signal.signal(signal.SIGTERM, on_term)
        signal.signal(signal.SIGINT, on_term)
        self.say_running(**self.about())
        try:
            self.set_up()
            while (over := self.one_pass()) is None:
                relay_for(self.bridges, read_s=relay_seconds(self.args))
            self.stop_reason = over
            self.linger()
        except NotPlayed as given_up:
            self.stop_reason = given_up.reason or self.stop_reason
            return given_up.status
        except Stop as stop:
            self.stop_reason = stop.reason or f"stopped ({stop})"
            self.log(f"stopping: {stop}")
        finally:
            self.close()
        return 0

    def say_running(self, **more) -> None:
        """The running harness, for `--stop`, `--status` and `--attach`."""
        write_current({"pid": os.getpid(), "tag": self.args.tag, "run_dir": str(self.run_dir),
                       "started": utc(), **more})

    # ------------------------------------------------------ setting the run up
    def find_engine(self) -> Path:
        binary = resolve_orders_bin(self.args.orders_bin)
        if binary is None:
            self.log(f"no civvis_orders binary found; pass --orders-bin or build one ({self.BUILD})")
            raise NotPlayed(4)
        return binary

    def freeze_engine(self, binary: Path) -> Path:
        """This run's own copy of an engine that runs on this computer."""
        if (blocked := engine_blocked(binary)) is not None:
            self.log(blocked)
            raise NotPlayed(4)
        return freeze_binary(binary, self.run_dir)

    def arm_brains(self, lanes) -> None:
        """A decision worker for each of `self.seats`, armed and not started."""
        args = self.args
        self.brains = Brains(self.run_dir, args.tag, self.seats, self.orders_db, self.binary, lanes,
                             self.log, treatments=args.treatments)
        self.brains.withheld = list(getattr(args, "withheld", None) or [])
        self.brains.lane_treatments = dict(getattr(args, "lane_treatments", None) or {})
        self.brains.poll_s = poll_seconds(args)

    def say_notes(self, *notes: str | None) -> None:
        for note in notes:
            if note:
                self.log(note)

    # ------------------------------------------------------ what a pass is made of
    def pump(self) -> None:
        for bridge in self.bridges:
            bridge.pump()

    def look_for_stop(self) -> None:
        """A stop whose signal was caught on its way here, and Windows' own:
        `--stop` sends no SIGTERM there."""
        if self.asked_to_stop is not None:
            raise Stop(self.asked_to_stop)
        if os.name == "nt" and (self.run_dir / "stop.json").is_file():
            raise Stop("stop requested")

    def keep_workers(self) -> None:
        for seat in self.monitor.take_unseated():
            self.brains.retire(seat)
        self.brains.keep_alive()

    def last_turn_played(self) -> str | None:
        """`--turns N`: why the run is over once turn N is."""
        turns = self.args.turns
        if turns is None or self.monitor.turn <= turns or self.monitor.active is None:
            return None
        self.log(f"turn {turns} is complete")
        return f"reached turn {turns}"

    # --------------------------------------------------------------- the ending
    def write_summary(self, summary: dict) -> None:
        (self.run_dir / "summary.json").write_text(json.dumps(summary, indent=2))

    def write_decided_game(self) -> None:
        """The person's game is decided: its summary now, not when they get
        round to closing Civ VI (the Victory screen offers "one more turn")."""
        self.recorded = True
        self.write_summary({"tag": self.args.tag, "utc": utc(), "reason": "game over",
                            **self.kind(), **self.table()})

    def close(self) -> None:
        """The run's ending, whatever ended it."""
        signal.signal(signal.SIGINT, signal.SIG_IGN)
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        if self.brains is not None:
            self.brains.stop()
        self.last_relay()
        summary = {"tag": self.args.tag, "utc": utc(), "reason": self.stop_reason, **self.kind()}
        if self.monitor is not None:
            self.last_look()
            summary["report"] = smoke_report(self.monitor, self.log)
            summary.update(self.table())
            self.monitor.close()
        request = self.stop_request()
        # The record first: closing Civ VI can take minutes on a loaded host,
        # and the supervisor reads the summary to know a game is over.
        self.write_summary(summary)
        self.put_on_record(summary, request)
        keep_persons_autosave(self.run_dir, self.args.tag, self.log)
        self.let_go(request)
        gamelock.release()
        current = read_current()
        if current and current.get("pid") == os.getpid():
            CURRENT.unlink(missing_ok=True)
        self.log(f"done ({self.stop_reason}); record in {self.run_dir}")

    def last_relay(self) -> None:
        for bridge in self.bridges:
            try:
                bridge.pump()
            except OSError:
                pass

    def last_look(self) -> None:
        """The monitor, before its report is taken."""

    def stop_request(self) -> dict:
        """What `--stop` asked for beside the stop (`--quit-game`, `--resign`)."""
        try:
            return json.loads((self.run_dir / "stop.json").read_text())
        except (OSError, ValueError):
            return {}

    def put_on_record(self, summary: dict, request: dict) -> None:
        """A named person's game that was decided, or that they gave up."""
        if summary.get("person") and (summary.get("result") or request.get("resign")):
            record_person_game(self.run_dir, self.log, resigned=not summary.get("result"))
        elif request.get("resign"):
            self.log(self.nothing_to_resign())

    def nothing_to_resign(self) -> str:
        return ("the game was played under no --name, so the resignation is not put on the "
                "people's record")


class ManualLobby(HotseatRun):
    """`--manual-lobby`: the person sets the Hot Seat game up and starts it;
    this reads it back from the game and plays its CIVVIS seats."""

    def __init__(self, args: argparse.Namespace, run_dir: Path, orders_db: Path, log: Log):
        super().__init__(args, run_dir, orders_db, log)
        self.stub = bool(args.auto_human)
        self.beat = HarnessBeat(orders_db, args.tag)
        # `started` is the HUD's clock as it reads the game back.
        self.began = {"started": None, "revision": checkout_revision()}
        #: The game the person set up, as the HUD read it back.
        self.lobby: dict | None = None
        #: How many games this run has moved on to since its first.
        self.session = 0
        self.mod_installed = False
        #: The Workshop copy reads this run's settings (`publish_to_workshop`).
        self.published = False
        self.demux: watch.HotseatLogDemux | None = None
        self.record_thread: threading.Thread | None = None
        #: When Civ VI loaded the mod for a game not read back yet, and
        #: whether that it is late has been said.
        self.loaded_at: float | None = None
        self.late_said = False

    def about(self) -> dict:
        return {"manual_lobby": True, "name": person_name(self.args),
                "agents": {str(seat): agent for seat, agent
                           in manual_seat_agents(self.args, MANUAL_SEATS).items()}}

    def kind(self) -> dict:
        return {"manual_lobby": True, "civvis_seats": self.seats, "lobby": self.lobby}

    def playing(self) -> bool:
        """The person's game was read back, and CIVVIS has a seat in it."""
        return self.lobby is not None and bool(self.seats)

    def table(self) -> dict:
        if not self.playing():
            return {}
        return manual_table_record(self.monitor, self.args, self.seats, self.lobby, self.began)

    # -------------------------------------------------------------- setting up
    def set_up(self) -> None:
        args, log = self.args, self.log
        self.binary = self.freeze_engine(self.find_engine())
        live_genome(args, self.binary, self.run_dir, log)
        self.civ_at_install = set(env.game_pids())
        config = manual_lobby_config(args, self.run_dir, self.orders_db)
        self.say_notes(fast_animations_note(args, config), see_through_note(args, config),
                       watch_note(args, config))
        self.start_beat()
        target = self.install(config)
        #: Civ VI looks for mods only when it starts.
        self.restart_wanted = self.civ_up = bool(self.civ_at_install)
        self.say_what_to_do(config, target)
        self.monitor = Monitor(self.run_dir, args.tag, MANUAL_SEATS, args, log)
        self.follow_the_log()
        seated = modinstall.without_unseated_row_bonuses(config)
        self.monitor.row_bonus_seats = sorted(
            int(seat) for seat, level in (seated.get("HotseatAgentCheatLevels") or {}).items()
            if level == modinstall.ROW_LEVEL)
        self.modding = ModdingLog()
        # Whether Civ VI runs, without a `ps` every pass (#6005): the relay
        # reads nothing while one runs. A new or a closed game is still
        # confirmed by a real listing (`watch.GameLiveness`).
        self.liveness = watch.GameLiveness(clock=time.monotonic)

    def start_beat(self) -> None:
        """The orders database, and this harness's beat readable in it: the
        mod plays only while the beat is fresh."""
        reset_orders_db(self.orders_db)
        import civ6_brain  # noqa: PLC0415 - screen-free here: the guard is engaged
        civ6_brain.connect(self.orders_db).close()
        self.beat.beat()
        age = self.beat.age()
        if age is None or not -5 <= age <= HARNESS_FRESH_S:
            self.log(f"the orders database at {self.orders_db} does not read back this harness's beat "
                     f"(age {age}); the game could not tell that CIVVIS is running")
            raise NotPlayed(4, "beat unreadable")

    def install(self, config: dict) -> Path:
        """The mod handed this run's settings: the Workshop's copy where the
        game has one, else this harness's own."""
        log = self.log
        copy = workshop.copy_in_use()
        if copy is not None:
            target = publish_to_workshop(config, copy, log)
            self.published = True
        else:
            self.fetch_player_mods(config)
            target = modinstall.install(config)
            self.mod_installed = True
            # A Workshop copy gone since an earlier run: leave it no run to name.
            try:
                workshop.withdraw()
            except Exception as error:  # noqa: BLE001 - quiet anyway without this run's beat
                log(f"could not clear an earlier run's Workshop settings: {error}")
        (self.run_dir / "config.json").write_text(json.dumps(config, indent=2, sort_keys=True))
        if self.published:
            log(f"handed this run's settings to the CIVVIS Workshop mod at {target}, for a Hot "
                f"Seat game you set up; CIVVIS seats play with {self.binary}")
        else:
            log(f"installed the CIVVIS mod for a Hot Seat game you set up, at {target}; "
                f"CIVVIS seats play with {self.binary}")
        log(f"screen-free: {len(screen_free.SCREEN_MODULES)} screen modules are refusing "
            f"stand-ins, {len(screen_free.loaded_for_real())} loaded for real, Pillow absent")
        return target

    def fetch_player_mods(self, config: dict) -> None:
        """`config["PlayerMods"]` as far as each mod can be had."""
        wanted = list(config.get("PlayerMods") or [])
        if not wanted:
            return
        log = self.log
        summary = player_mods.status_summary(wanted)
        if summary["missing"]:
            log(f"player mods: fetching {summary['missing']} of {summary['total']} "
                "requested mod(s) through Steam (no subscription)...")
        ready, errors = player_mods.ensure_fetched(wanted, lock=nullcontext)
        config["PlayerMods"] = ready
        if ready:
            titles = ", ".join(player_mods.REGISTRY[name].short_title for name in ready)
            log(f"player mods: {len(ready)}/{len(wanted)} ready ({titles})")
        for name, error in errors.items():
            log(f"⚠ player mod {player_mods.REGISTRY[name].title} unavailable "
                f"(continuing without it): {error}")

    def say_what_to_do(self, config: dict, target: Path) -> None:
        """The steps left to the person, by what the install could automate."""
        log = self.log
        front = (target / modinstall.FRONT_MENU).is_file()
        quick = front and all((target / name).is_file() for name in modinstall.FRONT_FILES)
        if config.get("FrontLobby"):
            log("front lobby: Civ VI will open on its Hot Seat setup page with CIVVIS's rows "
                "seated" if front else
                "front lobby: not installed (this Civ VI's main menu script was not found or "
                "is not the one CIVVIS knows); the game is set up by hand")
        #: The quick game's table, to be read back from the game itself.
        self.quick_table = config.get("FrontLobbyTable") if quick else None
        self.table_words = quick_table_words(config.get("FrontLobbyTable") or QUICK_TABLE)
        if config.get("FrontLobbyQuick"):
            log(f"quick game: Civ VI will set {self.table_words}, "
                "confirm it and start the game by itself" if quick else
                "quick game: not installed (this Civ VI's setup or staging room script was not "
                "found or is not the one CIVVIS knows); Confirm Settings and Start Game are "
                "yours")
        steps = QUICK_STEPS if quick else FRONT_STEPS if front else MANUAL_STEPS
        print("\n" + steps.format(start=RESTART_CIV if self.restart_wanted else START_CIV,
                                  most=len(MANUAL_SEATS), table=self.table_words), flush=True)

    def follow_the_log(self) -> None:
        """One reader of the game's log for the table and every seat's board."""
        tag = self.args.tag
        agents = MANUAL_SEATS + ([HUMAN_SEAT] if self.stub else [])
        self.seat_by_tag = {modinstall.hotseat_seat_tag(tag, seat): seat for seat in agents}
        self.demux = watch.HotseatLogDemux(
            {tag: self.run_dir,
             **{seat_tag: self.run_dir / seat_tag for seat_tag in self.seat_by_tag}},
            on_wake=self.on_wake, on_event=self.on_event,
            on_move=lambda before, now: self.log(
                f"Civ VI writes its log in {now.parent}, not in {before.parent}: reading it there"))
        self.bridges = [self.demux]

    def on_wake(self, tag: str) -> None:
        self.monitor.note_progress()
        seat = self.seat_by_tag.get(tag)
        if seat is not None and self.brains is not None:
            self.brains.wake(seat)

    def on_event(self, tag: str, event: dict) -> None:
        if tag == self.args.tag:
            self.monitor.feed_base(event)
            self.pace_the_reader()
        else:
            seat = self.seat_by_tag.get(tag)
            if seat is not None and seat in self.monitor.seat_journals:
                self.monitor.feed_seat(seat, event)

    def pace_the_reader(self) -> None:
        """The log is read less often while the person plays their own turn."""
        self.demux.idle_read_s = 0.10 if self.monitor.active_human else None

    # ---------------------------------------------------------------- playing
    def one_pass(self) -> str | None:
        monitor = self.monitor
        self.beat.beat()
        self.look_for_stop()
        self.pump()
        now = time.monotonic()
        self.read_modding_log(now)
        while monitor.lobbies:
            self.enter_lobby(monitor.lobbies.pop(0))
        self.say_if_late(now)
        if self.brains is not None:
            self.keep_workers()
        if (monitor.result is not None and not self.recorded and self.playing()
                and person_name(self.args)):
            self.write_decided_game()
            # In the background, so a slow push never blocks the beat if the
            # player clicks "One More Turn".
            self.record_thread = threading.Thread(
                target=record_person_game, args=(self.run_dir, self.log),
                name="record-person-game", daemon=True)
            self.record_thread.start()
        if (over := self.civ_closed() or self.last_turn_played()) is not None:
            return over
        if self.brains is not None and monitor.stalled(self.args.stall_seconds):
            manual_stall_note(monitor, self.log, now)
        self.pace_the_reader()
        return None

    def read_modding_log(self, now: float) -> None:
        """What Civ VI's own log says of the games it set up."""
        for block in self.modding.poll():
            self.log(f"Civ VI set up a game: {block.get('mode')}, {block.get('humans')} human and "
                     f"{block.get('ais')} AI players on {block.get('map')}, CIVVIS mod "
                     f"{'loaded' if block.get('civvis') else 'NOT loaded'}")
            verdict = modding_verdict(block)
            if verdict:
                self.log(verdict)
            elif block.get("civvis") and self.lobby is None:
                self.loaded_at, self.late_said = now, False

    def say_if_late(self, now: float) -> None:
        if (self.loaded_at is None or self.late_said or self.lobby is not None
                or now - self.loaded_at <= LOBBY_LATE_S):
            return
        self.late_said = True
        self.log(f"⚠ Civ VI loaded the CIVVIS mod {int(now - self.loaded_at)} s ago and it has not "
                 f"answered. It reads this harness through {self.orders_db}; if that file is gone "
                 "or unreadable, CIVVIS cannot see that it should play. Quit to the main menu, "
                 f"restart `tools/civ6_hotseat.py {SCREEN_FREE_FLAG}`, and start the game again.")

    def enter_lobby(self, event: dict) -> None:
        """A game the HUD read back: the first, or another after it."""
        args, log = self.args, self.log
        if self.brains is not None:
            self.leave_game(event)
        self.lobby, self.loaded_at = event, None
        self.began["started"] = ended_at(event).get("at") or utc()
        if isinstance(event.get("max_turns"), int) and event["max_turns"] > 0:
            # The game's own limit, for a turn-limit ending (`time_defeat`).
            args.max_turns = event["max_turns"]
        self.seats, problems = lobby_seats(event)
        agents = manual_seat_agents(args, self.seats)
        log(describe_lobby(event, self.seats, self.stub, person_name(args), agents))
        if self.quick_table:
            self.check_quick_table(event)
        for problem in problems:
            log(("⚠ " if self.seats else "") + problem)
        if self.seats:
            self.take_seats(agents)

    def leave_game(self, event: dict) -> None:
        """The game this run was playing is gone: another one has loaded."""
        if not event.get("hotseat"):
            self.log("Civ VI started another game (not Hot Seat) while CIVVIS was "
                     "playing this one, so CIVVIS stops here. To play a Hot Seat game "
                     f"with CIVVIS, run `tools/civ6_hotseat.py {SCREEN_FREE_FLAG}` again.")
            raise Stop("another game", reason="another game")
        self.session += 1
        self.log(f"Civ VI reloaded or started another Hot Seat game (turn "
                 f"{event.get('turn', '?')}): resetting CIVVIS workers and continuing.")
        self.brains.stop()
        self.brains = None
        self.demux.close()
        seats = self.seats + ([HUMAN_SEAT] if self.stub and HUMAN_SEAT not in self.seats else [])
        _reset_session_storage(self.orders_db, self.run_dir, self.args.tag, seats, self.session)
        self.monitor.reset_for_lobby()
        self.recorded = False

    def check_quick_table(self, event: dict) -> None:
        """The quick game's table, read back from the game itself."""
        differs = quick_table_read_back(event, self.quick_table)
        self.log(f"quick game: table verified as the game reports it "
                 f"({self.table_words})" if not differs else
                 "⚠ quick game: the game differs from the requested table in "
                 + "; ".join(differs) + " (set up by hand, or the setup page took "
                 "only part of it: Automation.log's CIVVIS_FRONT_LOBBY lines say which)")

    def take_seats(self, agents: dict[int, str]) -> None:
        self.monitor.seats = self.seats
        # Each seat plays its own agent's lane, as its install names it.
        self.arm_brains({seat: AGENT_LANES[agent] for seat, agent in agents.items()}
                        if agents else self.args.victory)
        self.brains.wake_stdin = True
        self.brains.prewarm = True
        self.brains.explain = bool(os.environ.get("CIVVIS_HOTSEAT_EXPLAIN"))
        self.brains.start_all()
        self.log(f"CIVVIS plays {_rows(self.seats)}"
                 + (" and the test stub row 1" if self.stub else "")
                 + ". Ctrl-C here, or `tools/civ6_hotseat.py --stop`, stops CIVVIS and "
                   "leaves the game as it is.")

    def civ_closed(self) -> str | None:
        """Civ VI coming up and going away; over once it closes on a game."""
        pids = set(self.liveness.known) if self.liveness.alive() else set()
        if pids and not self.civ_up:
            self.civ_up = True
            if self.restart_wanted and pids.isdisjoint(self.civ_at_install):
                self.restart_wanted = False
                self.log("Civ VI started again with the CIVVIS mod: set up the Hot Seat game now.")
        elif not pids and self.civ_up:
            self.civ_up = False
            self.loaded_at = None
            if self.brains is not None:
                self.log("Civ VI has closed")
                return "Civ VI closed"
            self.log("Civ VI has closed; start it again when you are ready. This window keeps "
                     "waiting.")
        return None

    # ---------------------------------------------------------------- the ending
    def last_relay(self) -> None:
        # The game is the person's again from here: the mod stands down within
        # seconds (`CivvisHarness.live`).
        self.beat.clear()
        super().last_relay()
        if self.demux is not None:
            self.demux.close()
        if self.record_thread is not None:
            self.record_thread.join(timeout=30.0)

    def last_look(self) -> None:
        # The seats this game had, not every seat the install could play.
        monitor = self.monitor
        monitor.stats = {seat: stats for seat, stats in monitor.stats.items()
                         if seat in self.seats or (self.stub and seat == HUMAN_SEAT)}

    def nothing_to_resign(self) -> str:
        return (super().nothing_to_resign() if self.playing() else
                "no Hot Seat game with a CIVVIS seat had started, so there is nothing to resign")

    def let_go(self, request: dict) -> None:
        log = self.log
        if self.mod_installed and env.game_pids():
            log("Civ VI is still running, so the CIVVIS mod stays installed; it does nothing "
                "without this harness. To remove it after you quit Civ VI: "
                "python3 tools/civ6_control/install.py --uninstall")
        elif self.mod_installed:
            try:
                if modinstall.uninstall():
                    log("removed the CIVVIS mod")
            except Exception as error:  # noqa: BLE001 - cleanup must finish
                log(f"could not remove the CIVVIS mod: {error}")
        if self.published:
            # Quiet already without the beat; this makes it quiet with no run to name.
            try:
                workshop.withdraw()
            except Exception as error:  # noqa: BLE001 - cleanup must finish
                log(f"could not clear the Workshop mod's settings: {error}")


def run_manual(args: argparse.Namespace) -> int:
    """`--manual-lobby`: install, say what to do, read the person's game back,
    and play its CIVVIS seats until Civ VI closes or the harness is stopped.

    A named person's game (`--name`) ends as a launched one does: the ending
    and the table are in `summary.json` (`manual_table_record`), it goes on the
    people's record the moment the game is decided, and `--stop --resign`
    gives it to CIVVIS."""
    if not screen_free.engaged() or screen_free.loaded_for_real():
        print(f"{SCREEN_FREE_FLAG} runs screen-free from its first import: spell the flag out "
              f"in full ({SCREEN_FREE_FLAG})", file=sys.stderr)
        return 2
    args.tag = args.tag or new_tag()
    run_dir = RUN_ROOT / args.tag
    orders_db = run_dir / "orders.sqlite"
    # The path as the mod is handed it (`mod_path`): forward slashes on Windows.
    if path_error := orders_db_path_error(orders_db):
        print(path_error, file=sys.stderr)
        return 2
    log = open_log(run_dir)
    if not hold_civ(args.tag, log):
        return 6
    return ManualLobby(args, run_dir, orders_db, log).run()


class Refused(Exception):
    """A command the harness does not take: what to tell the person, and the
    program's exit status."""

    def __init__(self, why: str, status: int = 2):
        super().__init__(why)
        self.status = status


def refuse_if(why: str | None) -> None:
    if why:
        raise Refused(why)


def refuse_a_second_harness() -> None:
    current = read_current()
    if current and harness_alive(current.get("pid", -1)):
        raise Refused(f"a hotseat harness is already running (pid {current['pid']}, "
                      f"{current.get('tag')}); `--stop` it first", status=6)


def refuse_options_without_their_partner(args: argparse.Namespace) -> None:
    """The options that only mean something beside another one."""
    if (args.resign or args.quit_game) and not args.stop:
        # Alone they are no command at all, and the rest of `main` would start
        # a new game (the wrapper adds its duel defaults to anything else).
        given = " and ".join(flag for flag, on in (("--resign", args.resign),
                                                   ("--quit-game", args.quit_game)) if on)
        raise Refused(f"{given} go{'es' if ' and ' not in given else ''} with --stop: "
                      f"`--stop {given}`")
    if args.fast_animations is not None and not 1 < args.fast_animations <= FAST_ANIMATIONS_MAX:
        raise Refused(f"--fast-animations takes a scale above 1 and at most {FAST_ANIMATIONS_MAX:g} "
                      f"(default {FAST_ANIMATIONS:g})")
    if args.fast_animations_rollover and args.fast_animations is None:
        raise Refused("--fast-animations-rollover goes with --fast-animations")
    if (args.stand_in_deal or args.stand_in_deal_hold or args.stand_in_deal_answer
            or args.stand_in_deal_activate) and not args.auto_human:
        raise Refused("--stand-in-deal, --stand-in-deal-answer, --stand-in-deal-activate and "
                      "--stand-in-deal-hold are for test tables: they go with --auto-human")
    if (args.series is None) != (args.game is None):
        raise Refused("--series and --game go together: Series 6 Game 2 is --series 6 --game 2")
    if args.series is not None and min(args.series, args.game) < 1:
        raise Refused("--series and --game count from 1")
    try:
        stand_in_deals(args.stand_in_deal.split())
    except ValueError as error:
        raise Refused(str(error)) from error


def ready_manual_lobby(args: argparse.Namespace, argv: list[str] | None) -> None:
    """A `--manual-lobby` command checked and completed for `run_manual`, or
    `Refused`. A program whose screen modules are loaded starts again here."""
    if args.rival_difficulty is not None:
        raise Refused("--rival-difficulty requires a scripted hotseat launch (omit --manual-lobby)")
    if args.agent_cheat_level is not None or args.firaxis_cheat_level is not None:
        raise Refused("--agent-cheat-level and --firaxis-cheat-level require a scripted hotseat "
                      "launch (omit --manual-lobby)")
    clash = [flag for flag, given in (("--attach", args.attach),
                                      ("--resume", args.resume is not None),
                                      ("--civvis-seats", args.civvis_seats is not None),
                                      ("--civvis-slots", getattr(args, "civvis_slots", None) is not None),
                                      ("--randomize-seats", bool(getattr(args, "randomize_seats", False))),
                                      ("--firaxis-seats", bool(args.firaxis_seats)),
                                      ("--victories-off", bool(args.victories_off)),
                                      ("--rival-mods", bool(args.rival_mods)))
             if given]
    if clash:
        raise Refused(f"{SCREEN_FREE_FLAG} leaves the game to you, so {', '.join(clash)} has "
                      "nothing to do: load a save or switch victories off in Civ VI's own setup")
    refuse_if(read_people_flags(args) or read_front_seats(args))
    try:
        requested_player_mods(args)
    except ValueError as error:
        raise Refused(str(error)) from error
    if not screen_free.engaged():
        if argv is not None:
            raise Refused(f"{SCREEN_FREE_FLAG} must run screen-free from its first import "
                          "(CIVVIS_SCREEN_FREE=1 before civ6_control loads)")
        start_again_screen_free()
    refuse_a_second_harness()


def start_again_screen_free() -> None:
    """Replace this program with itself, screen-free.

    The flag was abbreviated on the command line (`--manual`), so the
    module-level switch missed it: start again rather than run with the screen
    modules loaded (nothing of theirs has been called). Frozen
    (`tools/package_hotseat.py`) the program is the harness: it takes no
    script path."""
    script = [] if FROZEN else [str(Path(__file__).resolve())]
    os.execve(sys.executable, [sys.executable, *script, *sys.argv[1:]],
              dict(os.environ, CIVVIS_SCREEN_FREE="1"))


def ready_scripted_table(args: argparse.Namespace, parser: argparse.ArgumentParser,
                         argv: list[str] | None) -> None:
    """A command for a table this harness sets up, resumes or drives, checked
    and completed for `run`, or `Refused`."""
    if args.standard_mods or args.bbs or args.player_mods:
        raise Refused("--standard-mods, --bbs and --player-mods go with --manual-lobby")
    choose_resumed_save(args, parser, argv)
    if args.leader and args.leader.lower() == play.RANDOM_LEADER:
        args.leader = None
    if args.max_turns is None:
        args.max_turns = default_max_turns(args.speed)
    args.victories_off = victory_types(args.victories_off)
    if args.duel:
        args.players, args.map_size = 2, "MAPSIZE_DUEL"
        # The strongest agent in the seat across the table: seat 1, with the
        # flagship in the person's seat when nobody is at the Mac.
        args.agents = args.agents or (f"{STRATEGY},{STRONGEST}" if args.self_play or args.civvis_seats
                                      else STRONGEST)
    refuse_if(read_people_flags(args))
    seat_the_table(args)
    refuse_if(read_rival_mods(args))
    refuse_if(league_problem(args))
    check_cheat_levels(args)
    refuse_a_second_harness()


def choose_resumed_save(args: argparse.Namespace, parser: argparse.ArgumentParser,
                        argv: list[str] | None) -> None:
    """`--resume`: the save's game, as the run that played it set it up (a
    resumed run is a fresh harness: before 2026-11-28 a bare `--resume` of the
    person's six-player game would have played it as a duel of jack seats,
    under no name, recorded nowhere)."""
    args.resume_save, args.resumed, args.resume_notes = None, None, []
    if args.resume is None:
        return
    person = not (args.auto_human or args.self_play or args.civvis_seats)
    save, passed = resume_save(args.resume, person)
    if save is None or not save.is_file():
        raise Refused(f"no hotseat save to resume ({args.resume}); saves live in {HOTSEAT_SAVES}")
    args.resume_notes += [f"passed over {newer.name}, a test's or an unattended table's "
                          f"save (`--resume {shlex.quote(str(newer))}` loads it)"
                          for newer in passed]
    notes, go = restore_resumed(args, typed_options(parser, argv), save)
    if not go:
        raise Refused("\n".join(notes))
    args.resume_notes += notes
    args.resume_save = save


def victory_types(text: str) -> list[str]:
    """`--victories-off` as the game's own victory types, in the game's order."""
    named = {part.strip().upper() for part in text.split(",") if part.strip()}
    unknown = sorted(named - set(play.VICTORY_TYPES))
    if unknown:
        raise Refused(f"--victories-off: {', '.join(unknown)} is not one of "
                      f"{', '.join(play.VICTORY_TYPES)}")
    return [victory for victory in play.VICTORY_TYPES if victory in named]


def seat_the_table(args: argparse.Namespace) -> None:
    """Which seats are CIVVIS's and which Civ VI's own AI's
    (`--self-play`, `--civvis-seats`, `--firaxis-seats`)."""
    if args.self_play:
        if args.civvis_seats not in (None, args.players):
            raise Refused(f"--self-play seats CIVVIS on every one of the {args.players} seats; "
                          f"--civvis-seats {args.civvis_seats} leaves some to Firaxis AI: ask for one")
        args.civvis_seats = args.players
    if args.civvis_seats is not None and not 1 <= args.civvis_seats <= args.players:
        raise Refused(f"--civvis-seats is 1..{args.players} of --players {args.players} "
                      f"(every seat: --self-play)")
    if args.firaxis_seats:
        if args.civvis_seats:
            raise Refused("--firaxis-seats is a person's table's; an unattended one gives the seats "
                          "after its CIVVIS seats to Firaxis AI already (--civvis-seats)")
        if not 1 <= args.firaxis_seats <= args.players - 2:
            raise Refused(f"--firaxis-seats is 1..{args.players - 2} of --players {args.players}: "
                          "yours and at least one CIVVIS seat stay")
    if args.civvis_seats and args.name:
        raise Refused("--name is a person's, and an unattended table has nobody at it: a game "
                      "CIVVIS played must not stand on the people's record")
    raw_slots = getattr(args, "civvis_slots", None)
    randomize = bool(getattr(args, "randomize_seats", False))
    if args.attach and (raw_slots is not None or randomize):
        raise Refused("seat positions are fixed when a game starts; omit --civvis-slots and "
                      "--randomize-seats on --attach")
    if raw_slots is not None and randomize and not getattr(args, "resume_save", None):
        raise Refused("choose either --civvis-slots or --randomize-seats, not both")
    if (raw_slots is not None or randomize) and not args.civvis_seats:
        raise Refused("--civvis-slots and --randomize-seats require an unattended table "
                      "(--civvis-seats or --self-play)")
    if raw_slots is not None:
        if isinstance(raw_slots, str):
            parts = [part.strip() for part in raw_slots.split(",") if part.strip()]
            try:
                parsed = [int(part) for part in parts]
            except ValueError as error:
                raise Refused(
                    f"--civvis-slots: {raw_slots!r} must be comma-separated seat numbers "
                    f"from 0 to {args.players - 1}"
                ) from error
        else:
            parsed = [int(seat) for seat in raw_slots]
        if (len(parsed) != args.civvis_seats or len(set(parsed)) != len(parsed)
                or any(not (0 <= seat < args.players) for seat in parsed)):
            raise Refused(
                f"--civvis-slots needs {args.civvis_seats} distinct seat numbers in "
                f"0..{args.players - 1}, got {raw_slots!r}"
            )
        args.civvis_slots = parsed
    elif randomize:
        # Multiplayer Helper leaves the host's row alone: its list never opens,
        # so in a league table the host is always one of ours (live 2026-12-29).
        host = [0] if getattr(args, "league", None) else []
        draw = random.SystemRandom()
        slots = host + draw.sample(range(len(host), args.players), args.civvis_seats - len(host))
        draw.shuffle(slots)
        args.civvis_slots = slots
    if getattr(args, "league", None) and args.civvis_seats and 0 not in (args.civvis_slots or [0]):
        raise Refused("--league: Multiplayer Helper keeps the host's row a person's, so "
                      "--civvis-slots needs seat 0")


def check_cheat_levels(args: argparse.Namespace) -> None:
    if args.attach and args.rival_difficulty is not None:
        raise Refused("each row's Difficulty is fixed when a game starts; omit --rival-difficulty "
                      "on --attach")
    if args.rival_difficulty is not None and not firaxis_rows(args):
        raise Refused("--rival-difficulty needs a row Civ VI's own AI plays (--civvis-seats below "
                      "--players, or --firaxis-seats)")
    if args.attach and (args.agent_cheat_level is not None
                        or args.firaxis_cheat_level is not None):
        raise Refused("AI bonus levels are fixed when a game starts; omit --agent-cheat-level and "
                      "--firaxis-cheat-level on --attach")
    try:
        seat_cheat_levels(args, jack_seats(args.players, args.civvis_seats, firaxis_of(args),
                                           civvis_slots_of(args)))
        firaxis_cheat_levels(args)
    except ValueError as error:
        raise Refused(str(error)) from error


def main(argv: list[str] | None = None) -> int:
    parser = build_parser(__doc__, SCREEN_FREE_FLAG)
    args = parser.parse_args(argv)
    try:
        refuse_options_without_their_partner(args)
        if args.stop:
            return stop_command(args)
        if args.status:
            return status_command()
        if args.manual_lobby:
            ready_manual_lobby(args, argv)
        else:
            ready_scripted_table(args, parser, argv)
    except Refused as refused:
        print(refused, file=sys.stderr)
        return refused.status
    return run_manual(args) if args.manual_lobby else run(args)


def read_rival_mods(args: argparse.Namespace) -> str | None:
    """`--rival-mods` as registry names on `args.rival_mods`, or why not.

    Only an unattended table takes one: the installer refuses a rival mod in a
    game a person plays (`install.person_facing`), and a mod is on for every
    Firaxis AI seat of the game. Each named mod must be fetched and match its
    pin on this host (`rival_mods.problem`), as civ6_play checks it, so a
    table never starts against an opponent it cannot install. A resumed or
    attached table already holds its own (`SAVE_OWN`, the installed config)."""
    raw = getattr(args, "rival_mods", None)
    try:
        args.rival_mods = rival_mods.parse_names(raw)
    except ValueError as error:
        return f"--rival-mods: {error}"
    if not args.rival_mods:
        return None
    if not getattr(args, "civvis_seats", None):
        return ("--rival-mods is for an unattended table (--civvis-seats or --self-play): "
                "a person's game plays Firaxis' own AI")
    if getattr(args, "civvis_seats", None) == args.players:
        return "--rival-mods needs a Firaxis AI seat to play it: --civvis-seats below --players"
    for name in args.rival_mods:
        why = rival_mods.problem(name)
        if why:
            return why
    return None


def league_problem(args: argparse.Namespace) -> str | None:
    """Why `--league` cannot be played here, or None."""
    if not getattr(args, "league", None):
        return None
    if not getattr(args, "civvis_seats", None):
        return "--league is for an unattended table (--civvis-seats or --self-play)"
    return cpl.problem()


def attached_table(config: dict) -> tuple[int, int | None]:
    """The table an installed hotseat game is, for `--attach`: its seats in
    all, and how many of them are CIVVIS's when nobody is at it (`None` for a
    person's table or a test stub's, which are their CIVVIS seats and seat 0).
    An unattended table has neither a person's seat nor a stub's, and its
    CIVVIS seats start at seat 0; `HotseatPlayers` says how many seats there
    are, Firaxis AI included (an install from before it was written is read
    as its CIVVIS seats alone)."""
    ours = len(config.get("HotseatSeats") or [])
    unattended = not (config.get("HotseatHumanSeats") or config.get("HotseatStubSeats"))
    players = int(config.get("HotseatPlayers") or (ours if unattended else ours + 1))
    return players, (ours if unattended else None)


class ScriptedTable(HotseatRun):
    """A game this harness launches and sets up, resumes from a save, or
    (`--attach`, with `installed` the running game's own config) drives."""

    BUILD = "heavy.sh 4 cargo build --release --locked --bin civvis_orders"

    def __init__(self, args: argparse.Namespace, run_dir: Path, orders_db: Path, log: Log,
                 installed: dict | None):
        super().__init__(args, run_dir, orders_db, log)
        self.config = installed
        self.attached = bool(args.attach)
        #: Civ VI is this run's to close.
        self.launched = self.attached and launched_here(run_dir)
        self.nobody_there = bool(args.auto_human or getattr(args, "civvis_seats", None))
        self.seats = jack_seats(args.players, getattr(args, "civvis_seats", None), firaxis_of(args),
                                civvis_slots_of(args))
        # When the game began and at which revision: a re-attached harness keeps
        # the first one's answer (the installed config carries both).
        # A resumed game began when the run that started it did.
        self.resumed = getattr(args, "resumed", None) or {}
        installed = installed or {}
        self.began = {"started": (installed.get("HotseatStarted") or self.resumed.get("started")
                                  or utc()),
                      "revision": (installed.get("HotseatRevision") if self.attached
                                   else checkout_revision())}
        #: Whether START GAME is this harness's to press (and so to press again).
        self.ours_to_start = not self.attached and not getattr(args, "hold_start", False)
        #: A setup the person finishes: what was left.
        self.handed: dict | None = None
        self.workers_up = False

    def about(self) -> dict:
        return {"players": self.args.players, "attach": self.attached}

    def table(self) -> dict:
        return table_record(self.monitor, self.args, self.seats, self.began)

    # -------------------------------------------------------------- setting up
    def set_up(self) -> None:
        args = self.args
        binary = self.find_engine()
        if not self.attached:
            binary = self.freeze_engine(binary)
        elif (self.run_dir / ORDERS_NAME).is_file():
            binary = self.run_dir / ORDERS_NAME
        self.binary = binary
        self.log(f"jack seats {self.seats} play with {binary}")
        if self.attached:
            kept_genome(args, self.run_dir)
        else:
            live_genome(args, binary, self.run_dir, self.log)
            self.config = self.install()
            self.launch()
        self.open_bridges()
        if not self.attached:
            self.set_up_table()
        # The workers wait for a game the person starts, rather than run for
        # seats nobody has seated yet.
        self.arm_brains(seat_lanes(args, self.seats))
        self.workers_up = self.handed is None
        if self.workers_up:
            self.brains.start_all()
        self.monitor = Monitor(self.run_dir, args.tag, self.seats, args, self.log)
        if self.attached:
            self.pump()
            self.monitor.catch_up()
        self.log("running. `tools/civ6_hotseat.py --stop` (or Ctrl-C) stops the automation; "
                 "the game itself stays up.")
        self.began_waiting = self.last_advice = self.checked_start = time.monotonic()
        # Whether Civ VI still runs, without a `ps` every pass: the relay reads
        # nothing while one runs (~28 ms, and seconds on a loaded host). An
        # exit is still confirmed by a real listing (`watch.GameLiveness`).
        self.liveness = watch.GameLiveness()

    def install(self) -> dict:
        """The mod for this table, and its settings beside the run."""
        args, run_dir, log = self.args, self.run_dir, self.log
        self.say_notes(*(getattr(args, "resume_notes", None) or []))
        installing = args
        if args.resume_save is not None:
            # The save names every seat's leader; a pinned one is "Invalid
            # Option" in its staging room (measured: one row, NO HUMAN
            # PLAYERS). The person's stays on the record.
            installing = argparse.Namespace(**vars(args))
            installing.leader = None
        config = hotseat_config(installing, run_dir, self.orders_db)
        config.update({"HotseatStarted": self.began["started"],
                       "HotseatRevision": self.began["revision"] or ""})
        reset_orders_db(self.orders_db)
        target = modinstall.install(config)
        (run_dir / "config.json").write_text(json.dumps(config, indent=2, sort_keys=True))
        (run_dir / TABLE).write_text(json.dumps(
            table_settings(args, self.began, self.resumed or None), indent=2, sort_keys=True))
        log(f"installed the control mod for hotseat at {target}")
        if config.get("HotseatAgentCheatLevels"):
            log(f"CIVVIS AI bonus levels, by seat: {config['HotseatAgentCheatLevels']}")
        if config.get("HotseatFiraxisCheatLevels"):
            log(f"Firaxis AI rows raised to level, by seat: {config['HotseatFiraxisCheatLevels']} "
                f"(over level {config.get('HotseatFiraxisBaseLevel')}, {rival_difficulty(args)}'s own)")
        self.say_notes(fast_animations_note(args, config), see_through_note(args, config),
                       watch_note(args, config), person_board_note(args, config, run_dir))
        if config.get("HotseatWatch") is True:
            keep_display_awake(args, log)
        if args.resume_save is not None:
            staged = stage_save(args.resume_save)
            log(f"resuming {args.resume_save} (staged as {staged.name})")
        log(f"game: {args.players} players on {args.map} {args.map_size}, "
            f"{args.speed}, {difficulty_words(args)}, turn limit {args.max_turns}; "
            f"you: {args.leader or 'random leader'}; save every {args.save_every} turns")
        return config

    def launch(self) -> None:
        """Civ VI started, at its main menu and in its place on the screen."""
        log = self.log
        # What the Mac has to spare, said before the game is started on it.
        self.began["host"] = host_strain()
        log(strain_line(self.began["host"]))
        for warning in strain_warnings(self.began["host"]):
            log(f"⚠ {warning}")
        apply_person_options(log)
        launcher.clear_run_logs()
        process = launcher.launch(stdout=self.run_dir / "stdout.log")
        self.launched = True
        note_launched(self.run_dir, process.pid)
        log(f"Civ VI starting (pid {process.pid})")
        self.say_running(players=self.args.players, launched_civ=True)
        if not launcher.wait_for_launched_main_menu(process, 420):
            log("⚠ Civ VI did not reach its main menu in 7 minutes. Look at it: an update, a "
                "Steam or 2K dialog, or a crash report can stand in the way. Close what is in "
                "the way, then `civ6-hotseat.sh --stop --quit-game` and the same command again.")
            raise NotPlayed(3)
        # The verification seat's half-screen window leaves room for its
        # viewer; a person playing wants the whole screen. The stub test
        # keeps the seat's layout.
        # The league mods put forty more options on the setup page: at half a
        # laptop's screen its text is too small to read (live 2026-12-29).
        READ_QUARTERS["on"] = bool(getattr(self.args, "league", None))
        if self.nobody_there and not getattr(self.args, "league", None):
            play.place_game(play.GAME_SIDE, play.GAME_FRACTION, play.GAME_VFRACTION)
        else:
            play.place_game("left", 1.0, 1.0)
            fit_on_screen()

    def open_bridges(self) -> None:
        """A relay for the table's own log, one for each seat's and, with
        `--person-board`, one for the person's board."""
        args = self.args
        self.bridges = [watch.EventLogBridge(self.run_dir, tag=args.tag)]
        for seat in agent_seats(args.players, args.auto_human,
                                getattr(args, "civvis_seats", None), firaxis_of(args),
                                civvis_slots_of(args)):
            tag = modinstall.hotseat_seat_tag(args.tag, seat)
            self.bridges.append(watch.EventLogBridge(self.run_dir / tag, tag=tag))
        self.bridges += person_board_bridges(self.config, self.run_dir)

    def set_up_table(self) -> None:
        """The staging room filled and the game started, or handed over: a
        person at the Mac has a few clicks left, and everything after them is
        the same game."""
        args, log = self.args, self.log
        clear_crash_alert(log)
        if set_up_game(self.run_dir, args, log):
            if self.nobody_there:
                # In the background: the brains start while the map loads.
                def in_play() -> bool:
                    # The monitor is installed after setup. Its first actual
                    # turn releases the window to the film's display.
                    return self.monitor is not None and self.monitor.turn >= 0

                threading.Thread(target=park_upper_left, args=(log,), name="upper-left",
                                 kwargs={"in_play": in_play} if getattr(args, "watch", None) is not None else {},
                                 daemon=True).start()
            return
        self.ours_to_start = False
        if self.nobody_there:
            log("setup failed; the game window is left as it is for a look")
            raise NotPlayed(5, "setup failed")
        self.handed = getattr(args, "setup_failed", None) or {"step": None}
        hand_over_setup(args, self.handed, log)

    # ---------------------------------------------------------------- playing
    def one_pass(self) -> str | None:
        monitor = self.monitor
        self.pump()
        monitor.poll()
        if not self.workers_up and monitor.started:
            self.workers_up = True
            self.log("the game has started: CIVVIS takes its seats")
            self.brains.start_all()
        self.keep_workers()
        self.look_for_stop()
        if (over := self.over()) is not None:
            return over
        if (monitor.result is not None and not self.recorded and not monitor.unattended
                and person_name(self.args)):
            self.write_decided_game()
            record_person_game(self.run_dir, self.log)
        if not monitor.started:
            self.wait_for_start()
        if monitor.stalled(self.args.stall_seconds):
            rescue_popup(monitor, self.log)
        return None

    def over(self) -> str | None:
        """Why this table is over, if it is."""
        if not self.liveness.alive():
            self.log("Civ VI has closed")
            return "Civ VI closed"
        if (reached := self.last_turn_played()) is not None:
            return reached
        if not self.monitor.unattended:
            return None
        if self.monitor.setup_fault:
            self.log(f"stopping the table: {self.monitor.setup_fault}")
            return SETUP_FAULT_REASON
        return "game over" if self.monitor.result is not None else None

    def linger(self) -> None:
        """The end screen stays up a little, as civ6_play holds it, so a
        recording of the table ends on Civ VI's own verdict."""
        if self.stop_reason != "game over":
            return
        for _ in range(24):
            self.pump()
            self.monitor.poll()
            time.sleep(0.5)

    def wait_for_start(self) -> None:
        """A game that has not said it began: START GAME pressed again when it
        is ours to press, and the person told what to do."""
        now = time.monotonic
        if self.ours_to_start and now() - self.checked_start > START_CHECK_SECONDS:
            self.checked_start = now()
            press_start_again(self.run_dir, self.log, self.checked_start - self.began_waiting)
        if now() - self.last_advice > (NOT_STARTED_HANDED_S if self.handed else NOT_STARTED_S):
            self.last_advice = now()
            self.log("⚠ " + not_started_advice(self.run_dir, self.args,
                                               self.last_advice - self.began_waiting))

    # ---------------------------------------------------------------- the ending
    def last_look(self) -> None:
        self.monitor.poll()

    def put_on_record(self, summary: dict, request: dict) -> None:
        super().put_on_record(summary, request)
        if (self.monitor is not None and self.monitor.unattended and summary.get("result")
                and not summary.get("person") and not summary.get("setup_fault")
                and not self.args.auto_human and not request.get("resign")):
            record_hotseat_testing_game(self.run_dir, self.log)

    def let_go(self, request: dict) -> None:
        args = self.args
        # An unattended table always closes Civ VI: the next table starts clean.
        quit_game = self.launched and (bool(request.get("quit_game"))
                                       or (args.auto_human and args.turns is not None)
                                       or bool(getattr(args, "civvis_seats", None)))
        if quit_game and env.game_pids():
            self.log("closing Civ VI")
            if not quit_civ(self.run_dir, self.log):
                self.log("Civ VI did not close; quit it from its menu")
        if not env.game_pids():
            try:
                modinstall.uninstall()
            except Exception as error:  # noqa: BLE001 - cleanup must finish
                self.log(f"could not remove the control mod: {error}")


def follow_installed_game(args: argparse.Namespace, config: dict) -> None:
    """`--attach`: the table the installed game is, over whatever the command
    line said of it."""
    args.tag = config["RunTag"]
    args.players, args.civvis_seats = attached_table(config)
    ours = config.get("HotseatSeats") or []
    stub, person = config.get("HotseatStubSeats"), config.get("HotseatHumanSeats")
    # A person's table with Civ VI's own AI on its last seats (`--firaxis-seats`):
    # the seats beyond the person's and CIVVIS's.
    args.firaxis_seats = (0 if args.civvis_seats else
                          max(0, args.players - len(ours) - (1 if person or stub else 0)))
    args.auto_human = None if not stub else "gated" if person else "stub"
    args.victory = config.get("VictoryLane") or args.victory
    args.name = config.get("HotseatPersonName") or args.name
    # A resumed game's install names no leader (the save has them all),
    # so the person's comes from the run's own record of its table.
    kept = run_settings(RUN_ROOT / args.tag) or {}
    args.leader = kept.get("leader") or config.get("Leader") or None
    settings = settings_from_config(config)
    args.civvis_slots = kept.get("civvis_slots") or settings.get("civvis_slots")
    seat_agent_map = config.get("HotseatSeatAgents") or {}
    if args.civvis_slots and seat_agent_map:
        args.agents = [seat_agent_map[str(s)] for s in args.civvis_slots if str(s) in seat_agent_map] or None
    else:
        args.agents = [seat_agent_map[k] for k in sorted(seat_agent_map, key=int)] or None
    args.victories_off = list(config.get("VictoriesOff") or [])
    args.rival_mods = list(config.get("RivalMods") or [])
    args.free_for_all = bool(config.get("HotseatFreeForAll"))
    args.league = config.get("League")
    args.agent_cheat_level = settings["agent_cheat_level"]
    args.firaxis_cheat_level = settings.get("firaxis_cheat_level")
    args.rival_difficulty = settings.get("rival_difficulty")
    # The installed game's own: an install from before these keys had neither.
    args.no_cover = not config.get("HotseatCover")
    args.keep_handover = not config.get("HotseatAutoStart")
    args.cover_sound = config.get("HotseatCoverSound") or "all"
    args.no_cover_timer = not config.get("HotseatCoverTimer")
    args.fast_turns = config.get("HotseatFastTurns") is True
    args.fast_animations = config.get("HotseatFastAnimations") or None
    args.fast_animations_rollover = config.get("HotseatFastRollover") is True
    args.see_through = config.get("HotseatSeeThrough") is True
    args.watch = (config.get("HotseatWatchPace") or WATCH_PACE
                  if config.get("HotseatWatch") is True else None)
    args.no_watch_round = config.get("HotseatWatchRound") is False
    args.watch_all_panels = args.watch is not None and config.get("HotseatWatchOneWindow") is not True
    args.person_board = config.get("HotseatPersonBoard") is True
    args.series, args.game = config.get("HotseatSeriesGame") or (None, None)


def run(args: argparse.Namespace) -> int:
    installed = None
    if args.attach:
        installed = modinstall.installed_config()
        if not installed or not installed.get("Hotseat"):
            print("no hotseat install to attach to (start a new game without --attach)",
                  file=sys.stderr)
            return 2
        if not env.game_pids():
            print("Civ VI is not running: start it and load the hotseat save "
                  "(Multiplayer -> Hot Seat -> Load Game) first", file=sys.stderr)
            return 2
        follow_installed_game(args, installed)
    elif env.game_pids():
        print("Civ VI is already running. Quit it first (this starts a fresh game), "
              "or pass --attach to drive a hotseat game you loaded.", file=sys.stderr)
        return 2
    args.tag = args.tag or new_tag()
    run_dir = RUN_ROOT / args.tag
    log = open_log(run_dir)
    orders_db = Path(installed["OrdersDb"]) if installed else run_dir / "orders.sqlite"
    if path_error := orders_db_path_error(orders_db):
        log(path_error)
        return 2
    if not hold_civ(args.tag, log):
        return 6
    if halt := gamelock.operator_halt_description():
        log(f"note: the unattended lanes stay halted ({halt}); this game is yours")
    return ScriptedTable(args, run_dir, orders_db, log, installed).run()


if __name__ == "__main__":
    raise SystemExit(main())
