#!/usr/bin/env python3
"""Keep the record of which Civilization VI difficulties the controller has beaten.

A rung is claimed by evidence, not by a run finishing. ``record`` accepts a
run summary written by ``tools/civ6_play.py`` and only counts it as a win when
three things hold together:

- the game reported a victory naming the controller's own team,
- the game that was played is the one the run asked for (the summary's
  ``configured`` flag, which comes from the in-game settings marker rather than
  from the command line), and
- the difficulty in the summary is a rung on the ladder.

The second condition is the one that matters. A run started from the main menu
carries the menu's defaults, so a summary can say "Settler" while the game was
Prince; without the marker the ledger would record a rung that was never
climbed. See ``docs/CIV6_COMPUTER_CONTROL.md``.

The record has two homes, deliberately:

- The **live ledger** sits beside the runs it records (``<runs>/ladder.json``)
  and is written automatically — ``civ6_play.py`` records every summary the
  moment it writes one. Recording must never require touching the repository:
  the play harness runs from a read-only-main management worktree, and the one
  time recording was a by-hand step it simply stopped happening (211 summaries
  accumulated unrecorded between July 31 and August 16, 2026).
- The **published snapshot** (``docs/civ6_ladder.json`` + ``docs/CIV6_LADDER.md``)
  is the copy the repository shows; ``publish`` refreshes it from the live
  ledger and the change lands like any other PR.

``check`` is the alarm in between: it fails when summaries on disk are missing
from the live ledger, when the published snapshot trails the live ledger, or —
with ``--stale-hours`` — when no run has finished recently, which is how a
halted supervisor becomes a visible failure instead of a silent one.

Usage::

    python tools/civ6_ladder.py record ~/civvis-civ6-runs/control/<tag>/summary.json
    python tools/civ6_ladder.py sync            # record every unrecorded summary
    python tools/civ6_ladder.py publish         # refresh the docs snapshot
    python tools/civ6_ladder.py render          # redraw the docs markdown only
    python tools/civ6_ladder.py check --stale-hours 12
    python tools/civ6_ladder.py show
    python tools/civ6_ladder.py publish-run <tag>   # append the run to the `ledger` branch
    python tools/civ6_ladder.py publish-results     # rebuild the branch's results.jsonl

``publish`` and ``render`` are not interchangeable. ``publish`` lands run data
from this machine's live ledger; ``render`` only redraws the committed snapshot
and is what a change to the table's shape wants.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import time
from collections.abc import Iterator
from contextlib import contextmanager
from datetime import datetime, timedelta, timezone
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
LEDGER = REPO / "docs" / "CIV6_LADDER.md"
DATA = REPO / "docs" / "civ6_ladder.json"
RUNS_DEFAULT = Path.home() / "civvis-civ6-runs" / "control"

# ⚠ THE MOD'S OWN ANSWER FOR A SETTING IT COULD NOT RESOLVE, on every axis it
# surveys: `CivvisControlAgent.lua` writes `try(..., "?") or "?"` for the
# difficulty, speed, map, size and ruleset alike. It is the ABSENCE of an
# answer, never an answer that disagrees, and the two must not be folded
# together — `civ6_play.seat_matches_requested` imports this name so the record
# and the harness cannot drift on what the sentinel is.
UNREADABLE = "?"

LADDER = [
    ("DIFFICULTY_SETTLER", "Settler"),
    ("DIFFICULTY_CHIEFTAIN", "Chieftain"),
    ("DIFFICULTY_WARLORD", "Warlord"),
    ("DIFFICULTY_PRINCE", "Prince"),
    ("DIFFICULTY_KING", "King"),
    ("DIFFICULTY_EMPEROR", "Emperor"),
    ("DIFFICULTY_IMMORTAL", "Immortal"),
    ("DIFFICULTY_DEITY", "Deity"),
]
NAMES = dict(LADDER)


def live_ledger_for(runs_dir: Path) -> Path:
    """The live ledger lives beside the runs it records."""
    return runs_dir / "ladder.json"


def load(ledger: Path, snapshot: Path | None = None) -> dict:
    """Load the live ledger, seeding it from the published snapshot.

    A fresh machine (or the first run after this file learned to live with the
    runs) starts from the committed history rather than from nothing, so the
    record stays one continuous timeline across the move.
    """
    snapshot = DATA if snapshot is None else snapshot
    if ledger.is_file():
        return json.loads(ledger.read_text())
    if snapshot.is_file():
        return json.loads(snapshot.read_text())
    return {"attempts": [], "wins": {}}


class LedgerBusy(RuntimeError):
    """Another writer held the ledger for longer than this one would wait."""


@contextmanager
def ledger_lock(ledger: Path, *, timeout: float = 30.0,
                stale_after: float = 120.0):
    """Serialise one ledger's read-modify-write across processes.

    ⚠⚠ THE LEDGER IS A WHOLE-FILE REWRITE, AND THIS HOST FINISHES GAMES IN
    PARALLEL. ``record_summary`` and ``sync`` both load the ledger, fold one
    attempt in, and write the entire document back. Two runs finishing within
    the same few milliseconds therefore read the same state and the second
    write erases the first attempt — no error, no partial file, just an
    attempt that was recorded and then was not.

    That is the best explanation on the evidence for the **41 summaries found
    on disk but missing from the live ledger on 2026-08-17**, spanning
    2026-08-14 to 2026-08-16 while neighbouring runs in the same window
    recorded fine. One of the forty-one was ``civvis-20260816T054344Z`` — the
    project's *first* Settler victory, which is exactly the kind of row that
    must not be able to vanish.

    A lock directory would be tidier, but an ``O_CREAT | O_EXCL`` file is the
    one primitive that behaves the same on macOS, Linux and the fleet's
    Windows desktop without importing a platform module. A lock older than
    ``stale_after`` is broken rather than waited on: a killed run must not
    wedge the record for the next one, and a write takes milliseconds, so an
    old lock is always a corpse.
    """
    lock = ledger.parent / (ledger.name + ".lock")
    lock.parent.mkdir(parents=True, exist_ok=True)
    deadline = time.monotonic() + timeout
    held = False
    while True:
        try:
            handle = os.open(str(lock), os.O_CREAT | os.O_EXCL | os.O_WRONLY)
        except FileExistsError:
            try:
                age = time.time() - lock.stat().st_mtime
            except FileNotFoundError:
                continue  # released between the open and the stat; retry now
            if age > stale_after:
                # Whoever wrote this is gone. Breaking it can itself race, but
                # only with another breaker, and they agree on the outcome.
                try:
                    lock.unlink()
                except FileNotFoundError:
                    pass
                continue
            if time.monotonic() >= deadline:
                raise LedgerBusy(
                    f"{ledger} was locked by another writer for {timeout:g}s; "
                    f"the summary is still on disk and `civ6_ladder.py sync` "
                    f"will record it")
            time.sleep(0.02)
            continue
        else:
            os.write(handle, f"{os.getpid()}\n".encode())
            os.close(handle)
            held = True
            break
    try:
        yield
    finally:
        if held:
            try:
                lock.unlink()
            except FileNotFoundError:
                pass


def _ledger_chunks(state: dict) -> Iterator[str]:
    """The live ledger as JSON, one attempt a line and one row at a time.

    ★ THE LEDGER IS REWRITTEN WHOLE AT THE END OF EVERY GAME, AND INDENTING IT
    WAS MOST OF THAT. ``json.dumps(..., indent=2)`` runs Python's pure-Python
    encoder; without ``indent`` the C encoder does the work. Measured
    2026-11-15 on this seat's ledger (5,571 attempts, 285 MB indented): 3.3 s
    indented against 0.8 s here, inside a ``record_summary`` that holds the
    game boundary for 4.4 s, and the file drops to 190 MB. One attempt a line
    keeps it greppable by tag, which a single 190 MB line would not be.

    Only the layout changes: ``json.loads`` of this text is ``state``
    (``test_civ6_ladder.py`` holds that against the indented form). The
    published snapshot (``publish``) keeps its indent; it is diffed in review.

    The regular save writes each row to the scratch file as it is encoded,
    avoiding a second in-memory copy of the entire ledger on the game boundary.
    """
    attempts = state.get("attempts")
    if not isinstance(attempts, list):
        yield json.dumps(state, sort_keys=True) + "\n"
        return
    rest = json.dumps({key: value for key, value in state.items() if key != "attempts"},
                      sort_keys=True)
    yield '{"attempts": '
    if attempts:
        separator = "[\n"
        for attempt in attempts:
            yield separator + json.dumps(attempt, sort_keys=True)
            separator = ",\n"
        yield "\n]"
    else:
        yield "[]"
    tail = "}" if rest == "{}" else ", " + rest[1:]
    yield tail + "\n"


def ledger_text(state: dict) -> str:
    """Render the same live ledger markup for callers that need one string."""
    return "".join(_ledger_chunks(state))


def save(state: dict, ledger: Path) -> None:
    """Replace the ledger atomically.

    ``write_text`` truncates first, so a process killed mid-write leaves a
    half-written ledger that the next ``load`` cannot parse — and the ledger
    is the only copy of the attempt history that is not re-derivable. Writing
    beside it and renaming means a reader sees either the old document or the
    new one, never a torn one.
    """
    ledger.parent.mkdir(parents=True, exist_ok=True)
    scratch = ledger.parent / f".{ledger.name}.{os.getpid()}.tmp"
    try:
        with scratch.open("w", encoding="utf-8", buffering=1024 * 1024) as handle:
            handle.writelines(_ledger_chunks(state))
        os.replace(str(scratch), str(ledger))
    finally:
        try:
            scratch.unlink()
        except FileNotFoundError:
            pass


def is_win(summary: dict) -> bool:
    outcome = summary.get("outcome") or {}
    return bool(outcome.get("kind") == "victory" and outcome.get("won"))


def is_defeat(summary: dict) -> bool:
    """Whether OUR civilization was eliminated — the ending, not the ceiling.

    ★★★★★ A LEDGER THAT CANNOT TELL DEFEAT FROM A WEDGE CANNOT BE USED TO
    COMPARE ANYTHING. `civ6_play.py` keeps the terminal event for a defeat
    exactly as it does for a victory, and the mod synthesises one when no
    cities remain, but nothing here ever read it: only `won`, `victory` and
    `victory_type` were projected, and a defeat carries none of the three. Our
    own elimination therefore landed as `{"reason": "stopped", "victory": null,
    "won": false}` — byte-identical to a run that hung. Measured on three live
    rows: `civvis-20260815T160346Z` (eliminated at t233, score 272),
    `195951Z` (t102, score 153) and `210845Z` (t226, score 313). All three
    carry `reason: "stopped"` — the same answer 259 of the ledger's 325 rows
    give, including all 30 of its stalls.

    ⚠ `ours` IS LOAD-BEARING. Civilization VI emits a `defeat` every time ANY
    player is eliminated, including a city-state, and 39 of the 111 runs whose
    event streams are still on this machine carry at least one rival's.
    `civ6_play.finished()` already refuses to stop on those — a run was once
    cut sixteen turns short of a score victory because player 7 died — and
    reading the flag off the event here is the same distinction on the
    recording side.
    """
    outcome = summary.get("outcome") or {}
    return bool(outcome.get("kind") == "defeat" and outcome.get("ours"))


def orders_ledger(events_path: Path) -> dict | None:
    """Pair each order-success count with the orders it actually describes.

    The decider's next-turn verdict covers all checked frames of that turn,
    including administrative orders the host's opening poll does not count.
    Compare its `orders_applied` with its own `orders_issued`. Do not compare
    7,547 verified from all replies with the host's 5,749 from opening polls
    (T9 France, civvis-t9-20261201T095013Z). Keep the host's reported count
    and its own denominator as a separate rate. A turn without trustworthy
    verification retains the historical host fallback, including the final
    turn. Verdict rows are full turn tallies, not increments.
    """
    if not events_path.is_file():
        return None

    def count(event, key):
        value = event.get(key)
        return value if type(value) is int and value >= 0 else None

    host: dict[int, tuple[int, int]] = {}
    verdicts: dict[int, tuple[int | None, int]] = {}
    for event in events_of(events_path):
        if not isinstance(event, dict) or event.get("ctx") != "agent":
            continue
        kind = event.get("kind")
        if kind not in {"turn", "turn_verified"}:
            continue
        turn = count(event, "turn")
        if turn is None:
            continue
        if kind == "turn":
            seen = count(event, "orders_seen")
            if seen is None:
                continue
            reported = count(event, "orders_reported")
            if reported is None:
                reported = count(event, "orders_applied")
            prev_seen, prev_reported = host.get(turn, (0, 0))
            host[turn] = (prev_seen + seen, prev_reported + (reported or 0))
        else:
            applied = count(event, "orders_applied")
            issued = count(event, "orders_issued")
            if applied is None or (
                "orders_issued" in event and (issued is None or applied > issued)
            ):
                continue
            if issued is not None or verdicts.get(turn, (None, 0))[0] is None:
                verdicts[turn] = issued, applied

    seen = applied = verified = paired = unverified = 0
    for turn in host.keys() | verdicts.keys():
        turn_seen, reported = host.get(turn, (0, 0))
        issued, confirmed = verdicts.get(turn, (None, None))
        if issued is not None:
            seen += issued
            applied += confirmed
            verified += 1
            paired += 1
        elif turn in host:
            seen += turn_seen
            if confirmed is not None and confirmed <= turn_seen:
                applied += confirmed
                verified += 1
            else:
                applied += reported
                unverified += 1
    if not (verified or unverified):
        return None
    return {
        "orders_seen": seen,
        "orders_reported_seen": sum(turn_seen for turn_seen, _ in host.values()),
        "orders_reported": sum(reported for _, reported in host.values()),
        "orders_applied": applied,
        "orders_verified_turns": verified,
        "orders_verified_issued_turns": paired,
        "orders_unverified_turns": unverified,
    }


def orders_totals(events_path: Path) -> tuple[int, int] | None:
    """Sum (seen, applied) over the run's agent turn events.

    `applied` counts VERIFIED orders where the run carries verdicts; see
    `orders_ledger` for the three-way accounting and the fallback rule.
    """
    ledger = orders_ledger(events_path)
    if ledger is None:
        return None
    return ledger["orders_seen"], ledger["orders_applied"]


def seat_autonomy(events_path: Path) -> dict | None:
    """Who drove unit movement, including historical host-selected routes.

    Current mods never hand an unmentioned unit to the host for route choice:
    they issue an explicit hold and emit ``explored: 0``.  Keep the historical
    `explored` ledger, however, so an older run that did delegate movement does
    not retrospectively look fully CIVVIS-driven.

    ⚠⚠ THE NUMERATOR IS `seen_by`, NOT `by`, AND THE FIRST VERSION OF THIS
    FUNCTION GOT IT WRONG. In `CivvisControlAgent.lua`, `byKind` increments only
    on the applied path; `seenByKind` increments on the applied path AND in
    `countRefusal`. So `by.unit` is the orders the host ACTUALLY APPLIED, while
    `seen_by.unit` is the orders CIVVIS AUTHORED and the host looked at.
    Dividing the applied count by the dispositions answers a question
    `applied_pct` already owns, and moves whenever actuation quality moves — so
    the share stopped measuring authorship the moment any order was refused.
    On the full Settler run of 2026-08-28 the two read 0.5623 and 0.6522.

    `explore_guarded` remains in the output only for historical event records.
    `None` means the run's mod emitted no `orders` event at all, which differs
    from a current run whose bridge held every unmentioned unit.
    """
    if not events_path.is_file():
        return None
    unit_orders = unit_orders_applied = engine_explored = guarded = 0
    saw_orders = False
    for event in events_of(events_path):
        if not isinstance(event, dict) or event.get("kind") != "orders":
            continue
        saw_orders = True
        for field, bucket in (("seen_by", "authored"), ("by", "applied")):
            by_kind = event.get(field)
            if not isinstance(by_kind, dict):
                continue
            count = by_kind.get("unit")
            if isinstance(count, int) and not isinstance(count, bool):
                if bucket == "authored":
                    unit_orders += max(0, count)
                else:
                    unit_orders_applied += max(0, count)
        for name, target in (("explored", "explored"),
                             ("explore_guarded", "guarded")):
            value = event.get(name)
            if isinstance(value, int) and not isinstance(value, bool):
                if target == "explored":
                    engine_explored += max(0, value)
                else:
                    guarded += max(0, value)
    if not saw_orders:
        return None
    decided = unit_orders + engine_explored
    return {
        # Authored by CIVVIS: applied plus refused. This is the numerator.
        "unit_orders": unit_orders,
        # Of those, the ones the host applied. Kept beside it so the two are
        # never confused again, and so a run can be read for both at once.
        "unit_orders_applied": unit_orders_applied,
        "engine_explored": engine_explored,
        "explore_guarded": guarded,
        # The headline: of every unit-turn that got a disposition, how many did
        # CIVVIS author. `None` rather than a fake 100% when nothing moved.
        "civvis_unit_share": (round(unit_orders / decided, 4)
                              if decided else None),
    }


def city_losses(events: list) -> list[dict]:
    """Each city the seat lost, as the host last saw it held: ``{turn, name,
    pop, cause, damage, wall_damage, loyalty, loyalty_rate, at_war}``, one
    entry a `city_lost` event, in the order they fell.

    The row has counted lost cities and never said which, when or how, and the
    run's `events.jsonl` is pruned within days, so no question about a city
    lost last week could be answered. On 291 Lv 8 games of 2026-11-22 to 12-04
    the seat lost a city in 175; with every city held it won 28 of 83 before
    the 11-28 gene cut, after losing one 15 of 131.

    `cause` reads the two signals the mod's `city_lost` note names as the ones
    that separate a storming from a flip. A city cannot be stormed unhit, and a
    flip runs Loyalty down and needs no damage:

    * ``"stormed"``: damage on the city or its walls, and Loyalty not about to
      run out.
    * ``"loyalty"``: no damage, Loyalty falling.
    * ``"contested"``: damaged, and Loyalty would have run out within the turn
      as well.
    * ``"unknown"``: neither signal (a city traded away, or a mod that did not
      record them).
    """
    def number(value):
        return value if isinstance(value, (int, float)) and not isinstance(value, bool) else None

    out = []
    for event in events:
        if not isinstance(event, dict) or event.get("kind") != "city_lost":
            continue
        damage = number(event.get("damage_when_held"))
        wall = number(event.get("wall_damage_when_held"))
        loyalty = number(event.get("loyalty_when_held"))
        rate = number(event.get("loyalty_rate_when_held"))
        hit = (damage or 0) > 0 or (wall or 0) > 0
        falling = rate is not None and rate < 0
        spent = falling and loyalty is not None and loyalty + rate <= 0
        if hit:
            cause = "contested" if spent else "stormed"
        else:
            cause = "loyalty" if falling else "unknown"
        out.append({
            "turn": event.get("turn"),
            "name": event.get("name"),
            "pop": event.get("pop_when_held"),
            "cause": cause,
            "damage": damage,
            "wall_damage": wall,
            "loyalty": loyalty,
            "loyalty_rate": rate,
            "at_war": event.get("at_war_when_held"),
        })
    return out


def combat_totals(events_path: Path) -> dict | None:
    """What the army did, summed from combat, unit losses and observed city
    ownership transitions: ``{kills, losses, kills_per_loss, damage_dealt,
    damage_taken, cities_taken, cities_lost, city_losses,
    military_units_gone}``.

    ⭐ THE LADDER HAS NEVER SAID HOW THE FIGHTING WENT. It has carried
    `applied_pct` since the bridge existed and nothing else about the army,
    so every claim about the live seat's exchange ratio has come from
    reading `HallofFame.sqlite` by hand or from a code comment. The mod has
    emitted these events since the tactical ledger landed; this lifts the
    cheap half — the half that needs only `events.jsonl`, not the run's
    `orders.sqlite` — onto the row.

    `None` when the run's mod predates the ledger and emitted no `combat`
    event, which is a different statement from a run that fought nothing.
    """
    try:
        import civ6_tactics_ledger
    except ImportError:  # pragma: no cover - a caller that imported us by path
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        try:
            import civ6_tactics_ledger
        except ImportError:
            return None

    def city_roster(value):
        if not isinstance(value, list):
            return None
        # Preserve incomplete entries: dropping them would turn a partial
        # roster into an apparently complete one and invent city losses.
        return [
            {key: city.get(key) for key in ("id", "name", "original_owner", "x", "y")}
            if isinstance(city, dict) else city
            for city in value
        ]

    events = []
    local_player = None
    for event in events_of(events_path):
        if not isinstance(event, dict):
            continue
        kind = event.get("kind")
        if kind == "seat" and isinstance(event.get("local_player"), int):
            local_player = event["local_player"]
        if kind in ("combat", "unit_lost", "city_lost", "city_occupation", "found", "order_verified",
                    "order_failed", "host_move", "move_noop", "move_fallback"):
            events.append(event)
        elif kind == "state":
            # The first frame of each turn is the board a death turn began
            # on. Preserve the treasury and visible threats used to
            # classify roster disappearances as well as unit health.
            # City rosters reconcile missing/repeated occupation callbacks;
            # rivals link pre-capture identities, and `found` distinguishes
            # a new settlement on a razed plot from a recapture.
            units = event.get("units")
            rivals = event.get("rivals")
            events.append({
                "kind": "state",
                "turn": event.get("turn"),
                "frame": event.get("frame"),
                "gold": event.get("gold"),
                "hostiles": event.get("hostiles"),
                "cities": city_roster(event.get("cities")),
                "rivals": [
                    {"player": rival.get("player"), "cities": city_roster(rival.get("cities"))}
                    for rival in (rivals if isinstance(rivals, list) else [])
                    if isinstance(rival, dict)
                ],
                "units": [
                    {key: unit.get(key)
                     for key in ("id", "kind", "x", "y", "hp", "combat", "ranged", "formation")}
                    for unit in (units if isinstance(units, list) else [])
                    if isinstance(unit, dict)
                ],
            })
    combat = civ6_tactics_ledger.combat_section(events, local_player)
    if combat is None:
        return None
    # The run's own orders tell a corps donor or an upgraded unit's retired id
    # from a disappearance; without them both read as `no_visible_threat`.
    unit_orders = civ6_tactics_ledger.read_unit_orders(Path(events_path).parent / "orders.sqlite")
    roster = civ6_tactics_ledger.roster_section(events, unit_orders, local_player)
    evacuation = civ6_tactics_ledger.evacuation_section(events, local_player) or {}
    return {
        "kills": combat["kills"],
        "losses": combat["losses"],
        "kills_per_loss": combat["kills_per_loss"],
        "damage_dealt": combat["damage_dealt"],
        "damage_taken": combat["damage_taken"],
        "cities_taken": combat["cities_taken"],
        "cities_lost": combat["cities_lost"],
        # Which, when and how; see `city_losses`. `cities_lost` stays the
        # count: it is reconciled against the city roster, this is the mod's
        # own note of each loss.
        "city_losses": city_losses(events),
        "military_units_gone": roster["military_units_gone"],
        "military_removal_context": roster["context_at_last_sight"],
        # Removals neither a confirmed corps/army donor nor a confirmed
        # upgrade (the host retires an upgraded unit's id): the potential
        # losses. `military_units_gone` alone counted every upgrade.
        "military_units_unattributed": roster["unattributed_removals"],
        # How many of those the seat saw coming; see
        # `civ6_tactics_ledger.SALVAGEABLE_HP`.
        "lost_when_salvageable": roster["lost_when_salvageable"],
        # Whether the evacuation happened; see
        # `civ6_tactics_ledger.evacuation_section`.
        "deaths_wounded_at_turn_start": evacuation.get("deaths_wounded_at_turn_start"),
        "deaths_after_unexecuted_move": evacuation.get("deaths_after_unexecuted_move"),
        "move_noop": evacuation.get("move_noop"),
        "move_fallback": evacuation.get("move_fallback"),
    }


BOOST_MARK_TURNS = (100, 150)


def boost_totals(events_path: Path) -> dict | None:
    """How much of the tree the seat researched with a boost in hand, summed
    from the run's own ``state`` frames: ``{techs_researched, techs_boosted,
    civics_adopted, civics_inspired, techs_boosted_share,
    civics_inspired_share, at_t100, at_t150}``.

    ⭐ THE LADDER NEVER SAID HOW MANY EUREKAS IT EARNED. The host sends
    `boosted_techs` / `boosted_civics` every frame, but only the boosts still
    OUTSTANDING — a node drops off the list the turn it completes — so no
    single frame can say what share of the tree was boosted. This walks
    every frame, keeps the union of everything ever reported boosted, and
    intersects it with the final `techs` / `civics`. Measured this way on
    the 08-30..09-01 live corpus: 13–40% of techs, 5–12% of civics.

    `at_t100` / `at_t150` carry the same four counts at the first frame of
    that turn (`MARK_TURN_WINDOW`), so a screen can read the pace without the
    outcome.

    `None` when no `state` frame carries a `techs` list, which is a run
    whose mod predates state export, not an empire that researched nothing.
    A `-contN` continuation starts mid-game, so its union is partial: read
    it as a segment, never as the whole game's share.
    """
    ever_boosted_techs: set = set()
    ever_boosted_civics: set = set()
    techs: list | None = None
    civics: list = []
    marks: dict = {}
    seen_state = False
    for event in events_of(events_path):
        if not isinstance(event, dict) or event.get("kind") != "state":
            continue
        if not isinstance(event.get("techs"), list):
            continue
        seen_state = True
        techs = [t for t in event["techs"] if isinstance(t, str)]
        civics = [c for c in event.get("civics") or [] if isinstance(c, str)]
        ever_boosted_techs.update(
            t for t in event.get("boosted_techs") or [] if isinstance(t, str))
        ever_boosted_civics.update(
            c for c in event.get("boosted_civics") or [] if isinstance(c, str))
        turn = event.get("turn")
        if isinstance(turn, int):
            for mark in BOOST_MARK_TURNS:
                key = f"t{mark}"
                if mark <= turn <= mark + MARK_TURN_WINDOW and key not in marks:
                    marks[key] = _boost_counts(
                        techs, civics, ever_boosted_techs, ever_boosted_civics)
    if not seen_state or techs is None:
        return None
    totals = _boost_counts(techs, civics, ever_boosted_techs, ever_boosted_civics)
    totals["at_t100"] = marks.get("t100")
    totals["at_t150"] = marks.get("t150")
    return totals


def _boost_counts(techs: list, civics: list, boosted_techs: set,
                  boosted_civics: set) -> dict:
    researched = set(techs)
    adopted = set(civics)
    techs_boosted = len(researched & boosted_techs)
    civics_inspired = len(adopted & boosted_civics)
    return {
        "techs_researched": len(researched),
        "techs_boosted": techs_boosted,
        "civics_adopted": len(adopted),
        "civics_inspired": civics_inspired,
        "techs_boosted_share": (
            round(techs_boosted / len(researched), 4) if researched else None),
        "civics_inspired_share": (
            round(civics_inspired / len(adopted), 4) if adopted else None),
    }


def _rival_tech_count(rival: dict) -> int | None:
    """One rival's completed-tech count from a `state` frame, or None.

    The host exports rivals two ways: `techs_researched` is the World Rankings
    counter (what `victory_races` renders), `techs` the older loop count, and
    either is `-1` when the host could not read the seat that frame. A list
    is a name export and counts by length. Same preference order as
    `civ6_mirror_check`: the authoritative counter first, the loop count only
    when it is missing.
    """
    for key in ("techs_researched", "techs"):
        value = rival.get(key)
        if isinstance(value, list):
            return len(value)
        if isinstance(value, int) and not isinstance(value, bool) and value >= 0:
            return value
    return None


def tech_marks(events_path: Path) -> dict | None:
    """How many techs we and the best rival had completed at t100 and t150:
    ``{100: {"techs": n, "rival_techs": m}, 150: {...}}``, a mark absent when
    the run never reached it and a count None when that frame did not say.

    ⭐ THE RESEARCH GAP, PER GAME. Every deep game the ledger has reviewed
    ended 12–33 techs behind the leader (`docs/CIV6_LADDER.md`, the
    forts-not-science finding), but the row carried only a final score, so
    the gap could be read only by opening each run's `events.jsonl`. Two
    marks are enough to see the pace and where it is lost, and they match
    `boost_totals`' `at_t100` / `at_t150` so the two readings share a frame.

    The reading is the FIRST `state` frame of the mark's turn — the
    opening board of that turn, before the seat acted (docs/LIVE_TACTICS.md
    §8; a later frame of the same turn repeats the board with our own moves
    on it). A frame can be missing on the mark turn itself, so one up to
    `MARK_TURN_WINDOW` later stands for it; a run stopped before the mark
    reads nothing rather than its last board. (To 2026-12-24 any later frame
    did, and a game resumed at t187 read its 49 techs there as its t100: 78
    games, September to early November.) Our count is the length of the
    `techs` list, the rival's the maximum over rivals with a readable count
    (`_rival_tech_count`), so an unreadable seat lowers the field rather than
    turning it into -1.

    `None` when no `state` frame carries a `techs` list — a mod predating the
    state export, not an empire with no research.
    """
    marks: dict = {}
    seen_state = False
    for event in events_of(events_path):
        if not isinstance(event, dict) or event.get("kind") != "state":
            continue
        if not isinstance(event.get("techs"), list):
            continue
        seen_state = True
        turn = event.get("turn")
        if not isinstance(turn, int):
            continue
        for mark in BOOST_MARK_TURNS:
            if mark <= turn <= mark + MARK_TURN_WINDOW and mark not in marks:
                rivals = [_rival_tech_count(r)
                          for r in event.get("rivals") or []
                          if isinstance(r, dict)]
                known = [n for n in rivals if n is not None]
                marks[mark] = {
                    "techs": sum(1 for t in event["techs"]
                                 if isinstance(t, str)),
                    "rival_techs": max(known) if known else None,
                }
        if len(marks) == len(BOOST_MARK_TURNS):
            break
    return marks if seen_state else None


def tech_mark_columns(summary: dict) -> dict:
    """The four flat ledger columns from a summary's `tech_marks`.

    Flat on the row rather than nested so a spreadsheet, `jq` or the markdown
    can read them without knowing the shape; None for every mark a run never
    reached or never recorded. `tech_marks` keys survive JSON as strings, so
    both spellings are accepted.
    """
    marks = summary.get("tech_marks") or {}
    columns = {}
    for mark in BOOST_MARK_TURNS:
        at = marks.get(mark) or marks.get(str(mark)) or {}
        columns[f"techs_at_{mark}"] = at.get("techs")
        columns[f"rival_techs_at_{mark}"] = at.get("rival_techs")
    return columns


def _readable_metric(value) -> int | None:
    """One host metric as a count, or None when the host could not be asked.

    The control mod wraps every accessor in `try(...)` and falls back to `-1`;
    an older mod omits the key entirely and the mirror substitutes NaN. Both
    mean "unknown", and both have to read as unknown rather than as zero --
    a culture bar of zero says nobody can win, which is the opposite of
    "nobody asked". Bools are rejected because `True` is an `int` in Python
    and no host metric is a flag.
    """
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    if value != value or value < 0:  # NaN, or the mod's -1 fallback
        return None
    return int(value)


def _culture_race(ours: dict, rivals: list) -> dict:
    """The culture victory's standings from one `state` frame.

    Civilization VI's culture victory is won when a player's VISITING tourists
    (`GetCulture():GetTouristsTo()`) clear the highest DOMESTIC tourist count
    -- staycationers -- among everyone else. So each contender is measured
    against a bar it does not itself set, exactly as the control mod computes
    it for its congress ballots:

        CivvisControlAgent.lua:18377-18388
            local against = ourDom;
            for _, other in ipairs(candidates) do
              if other.id ~= c.id and (other.domestic or 0) > against then
                against = other.domestic or 0;
              end
            end
            local culture = (against > 0) and (100 * tourists / against) or 0;

    Returned: our own two counters, the leading rival's visiting tourists, and
    both sides' progress as a percentage of the bar each must clear. A value is
    None when the frame could not say -- never zero, which would read as a race
    nobody is running.
    """
    our_tourists = _readable_metric(ours.get("foreign_tourists"))
    our_domestic = _readable_metric(ours.get("domestic_tourists"))
    seats = [
        (_readable_metric(rival.get("foreign_tourists")),
         _readable_metric(rival.get("domestic_tourists")))
        for rival in rivals
        if isinstance(rival, dict)
    ]
    rival_domestics = [domestic for _, domestic in seats if domestic is not None]
    rival_tourists = [tourists for tourists, _ in seats if tourists is not None]

    def progress(tourists: int | None, bar: int | None) -> float | None:
        if tourists is None or bar is None:
            return None
        if bar <= 0:
            # The mod's own fallback: with no staycationers anywhere there is
            # no bar to clear yet, so the race has not started.
            return 0.0
        return round(100 * tourists / bar, 2)

    # The bar a rival must clear excludes only its OWN staycationers, so it is
    # the best of ours and every other rival's.
    rival_percents = []
    for index, (tourists, _) in enumerate(seats):
        if tourists is None:
            continue
        others = [domestic
                  for other, (_, domestic) in enumerate(seats)
                  if other != index and domestic is not None]
        bar = max([value for value in (our_domestic, *others) if value is not None],
                  default=None)
        percent = progress(tourists, bar)
        if percent is not None:
            rival_percents.append(percent)

    return {
        # Ours: the tourists we have drawn, and the bar we set for every rival.
        "tourists": our_tourists,
        "domestic": our_domestic,
        # Theirs: the strongest visiting-tourist count on the board, and the
        # closest any rival stands to the culture victory.
        "rival_tourists": max(rival_tourists) if rival_tourists else None,
        "rival_percent": max(rival_percents) if rival_percents else None,
        # Our own standing in the same race, against the best rival bar.
        "percent": progress(
            our_tourists,
            max(rival_domestics) if rival_domestics else None),
    }


def culture_marks(events_path: Path) -> dict | None:
    """The culture race at t100 and t150, the shape `tech_marks` uses.

    ``{100: {"tourists": n, "domestic": n, "rival_tourists": n,
    "rival_percent": p, "percent": p}, 150: {...}}``; a mark is absent when the
    run never reached it.

    ⭐ WHY THIS ROW EXISTS. The Emperor record's rival victories are majority
    CULTURE and they land EARLY -- t155 at the earliest against t182+ for the
    science rivals -- so the culture clock, not the tech clock, is what ends
    most of these games first. Every number needed to see it coming already
    crossed the bridge (`StateSnapshot::foreign_tourists`,
    `StateRival::domestic_tourists`) and reached the mirror, and not one ladder
    column carried any of it: the gap could be read only by reopening each
    run's `events.jsonl`. Two marks are enough to see the pace, and they share
    a frame with `tech_marks` and `boost_totals` so the three readings describe
    the same board.

    The reading is the FIRST `state` frame of the mark's turn, matching
    `tech_marks`: the opening board of that turn, before the seat acted.

    `None` when no `state` frame carried our own `foreign_tourists` at all --
    a mod predating that export, which is silence rather than an empire no
    tourist ever visited.

    ⚠⚠ IT MEASURES A PARTIAL FIELD, AND IN THE LENIENT DIRECTION. The control
    mod seats `rivals` from `PlayerManager.GetAliveMajorIDs()` filtered by
    `diplomacy:HasMet(otherId)` (`CivvisControlAgent.lua:7097-7099`), so an
    unmet major is absent from the frame entirely. Both halves of the reading
    are affected and both understate the danger: `rival_percent` cannot see a
    leader we have not met, and the bar in its denominator is missing that
    leader's staycationers, which makes the rivals we CAN see look closer than
    they are only if the unmet one held the highest domestic count -- otherwise
    the whole race reads quieter than it is.

    This is the same limitation the abandon rule was found to have on its own
    field, where the median run had met 3 of 5 rivals at t150 and one had met
    just 1. The row already carries `met`, so a reading is auditable against
    the size of the field it saw: a low `rival_culture_at_150` beside a low
    `met` is not evidence of a quiet culture race.

    There is no fix inside this reader -- the numbers for an unmet civ never
    crossed the bridge, by design, because the mirror must not contain
    knowledge the seat has not earned.
    """
    marks: dict = {}
    seen_state = False
    for event in events_of(events_path):
        if not isinstance(event, dict) or event.get("kind") != "state":
            continue
        if "foreign_tourists" not in event:
            continue
        seen_state = True
        turn = event.get("turn")
        if not isinstance(turn, int):
            continue
        for mark in BOOST_MARK_TURNS:
            if mark <= turn <= mark + MARK_TURN_WINDOW and mark not in marks:
                marks[mark] = _culture_race(
                    event, event.get("rivals") or [])
        if len(marks) == len(BOOST_MARK_TURNS):
            break
    return marks if seen_state else None


def culture_mark_columns(summary: dict) -> dict:
    """The four flat ledger columns from a summary's `culture_marks`.

    The leading rival's share of the culture victory and the staycationer bar
    we set against it, per mark: numerator and denominator of the race that
    ends most of these games. Flat for the same reason `tech_mark_columns` is,
    and both key spellings are accepted because JSON keys survive as strings.
    """
    marks = summary.get("culture_marks") or {}
    columns = {}
    for mark in BOOST_MARK_TURNS:
        at = marks.get(mark) or marks.get(str(mark)) or {}
        columns[f"rival_culture_at_{mark}"] = at.get("rival_percent")
        columns[f"domestic_tourists_at_{mark}"] = at.get("domestic")
    return columns


#: The space race's four launches in order, spelled as the control mod exports
#: a completed one in `science_projects` (`CivvisControlAgent.lua`, the
#: `scienceProjects` loop: `PlayerStats:GetNumProjectsAdvanced(index) > 0`,
#: the World Rankings science screen's own test). Base Civilization VI splits
#: the Mars Colony into three parts; Gathering Storm replaces them with one
#: `PROJECT_LAUNCH_MARS_BASE`. A stage is complete when EVERY spelling in its
#: set has crossed, so the three-part Mars counts once and only when whole,
#: and the Gathering Storm base counts on its own.
SPACE_RACE_STAGES: tuple[tuple[str, frozenset[str]], ...] = (
    ("earth_satellite", frozenset({"PROJECT_LAUNCH_EARTH_SATELLITE"})),
    ("moon_landing", frozenset({"PROJECT_LAUNCH_MOON_LANDING"})),
    ("mars_colony", frozenset({"PROJECT_LAUNCH_MARS_BASE"})),
    ("exoplanet_expedition",
     frozenset({"PROJECT_LAUNCH_EXOPLANET_EXPEDITION"})),
)
#: The base-game Mars Colony: all three parts, or the expansion's single base.
MARS_COLONY_PARTS = frozenset({
    "PROJECT_LAUNCH_MARS_REACTOR",
    "PROJECT_LAUNCH_MARS_HABITATION",
    "PROJECT_LAUNCH_MARS_HYDROPONICS",
})
SPACEPORT = "DISTRICT_SPACEPORT"
#: The technology both laser stations need. See `launch_marks`.
OFFWORLD_MISSION = "TECH_OFFWORLD_MISSION"


def _stages_completed(projects: list) -> set[str]:
    """Which of the four launches a `science_projects` list says are done."""
    done = {p for p in projects if isinstance(p, str)}
    stages = set()
    for name, spellings in SPACE_RACE_STAGES:
        if spellings <= done or (name == "mars_colony"
                                 and MARS_COLONY_PARTS <= done):
            stages.add(name)
    return stages


def _has_spaceport(event: dict) -> bool:
    """Whether any of our cities holds a FINISHED Spaceport on this board.

    `cities[].districts[].type` is the plot's district type, which is set the
    turn the district is placed; `complete` is `District:IsComplete()`. An
    older export without `complete` is taken at its word.
    """
    for city in event.get("cities") or []:
        if not isinstance(city, dict):
            continue
        for district in city.get("districts") or []:
            if (isinstance(district, dict)
                    and district.get("type") == SPACEPORT
                    and district.get("complete") is not False):
                return True
    return False


def launch_marks(events_path: Path) -> dict | None:
    """The space race as of the LAST `state` frame: ``{"spaceport_turn": t,
    "launches_completed": n, "last_launch_turn": t, "offworld_turn": t,
    "flight_speed": v, "rival_flight_speed": v}``.

    ⭐ WHY THIS ROW EXISTS. Emperor games that reach t200 build a Spaceport
    and complete one to three of the four launches before a rival wins at
    t213–228, and the row recorded nothing about it: a `rival victory` at
    t226 with 470 score read the same whether the seat was two launches from
    winning or had never laid the district. `science_projects` and every
    city's district list already cross the bridge on every board
    (`CivvisControlAgent.lua`, `scienceProjects`); this reads them and adds
    no export.

    Unlike `tech_marks` and `culture_marks`, which read a fixed turn, the
    race is read to the END of the run -- the question is how far the seat
    got, not where it stood at t150. `spaceport_turn` is the first frame
    whose board carries a finished Spaceport; `launches_completed` the
    number of the four stages done on the last board (Earth Satellite, Moon
    Landing, Mars Colony, Exoplanet Expedition; the base game's three Mars
    parts count as one stage once all three are done); `last_launch_turn`
    the turn the most recent of those stages first appeared. Each turn None
    when it never happened. A stage completes during a turn, so the first
    board that shows it is the NEXT turn's opening frame: the turn recorded
    is when the ledger could first see it.

    `None` when no `state` frame carried a `science_projects` list -- a mod
    predating that export, not an empire that never launched.

    ⭐ THE FLIGHT (2026-12-08). Once launched, the Exoplanet Expedition
    flies one light year a turn, and each laser station adds to that. Both
    stations need Offworld Mission (`Expansion2_Projects.xml`: `PrereqTech`
    `TECH_OFFWORLD_MISSION` on `PROJECT_ORBITAL_LASER` and
    `PROJECT_TERRESTRIAL_LASER`), a future-era technology whose
    prerequisites the game draws at random and hides. The event logs of the
    Deity Science seat's games that launched it (2026-11-16 to 12-08) show
    the difference:
    - in all 14 Science victories the flight reached 2 to 8 a turn;
    - in 22 of 30 games a rival won while ours was in flight, it never
      left 1, while the winner's reached 3 to 11.
    `offworld_turn` is the first board that knows Offworld Mission.
    `flight_speed` is the fastest the board's World Rankings figure
    `science_victory_points_per_turn` (laser stations included) ever read
    for us; `rival_flight_speed` is the fastest any rival's read. Each is
    None when never seen: a run that never launched reads 0, and an export
    predating the figure reads -1, which is not a speed.
    """
    seen_state = False
    spaceport_turn = None
    offworld_turn = None
    speeds: dict[str, float] = {}
    first_seen: dict[str, int] = {}
    completed: set[str] = set()
    for event in events_of(events_path):
        if not isinstance(event, dict) or event.get("kind") != "state":
            continue
        projects = event.get("science_projects")
        if not isinstance(projects, list):
            continue
        seen_state = True
        turn = event.get("turn")
        if not isinstance(turn, int):
            continue
        if spaceport_turn is None and _has_spaceport(event):
            spaceport_turn = turn
        techs = event.get("techs")
        if (offworld_turn is None and isinstance(techs, list)
                and OFFWORLD_MISSION in techs):
            offworld_turn = turn
        _fastest(speeds, "flight_speed",
                 [event.get("science_victory_points_per_turn")])
        _fastest(speeds, "rival_flight_speed", [
            rival.get("science_victory_points_per_turn")
            for rival in event.get("rivals") or []
            if isinstance(rival, dict)])
        # The LAST board decides what counts; the first sighting of each
        # stage dates it. A project cannot un-complete, so the last frame's
        # set is the union of everything seen -- read from the frame anyway
        # so a corrupt earlier line cannot inflate the count.
        completed = _stages_completed(projects)
        for stage in completed:
            first_seen.setdefault(stage, turn)
    if not seen_state:
        return None
    dated = [first_seen[s] for s in completed if s in first_seen]
    return {
        "spaceport_turn": spaceport_turn,
        "launches_completed": len(completed),
        "last_launch_turn": max(dated) if dated else None,
        "offworld_turn": offworld_turn,
        "flight_speed": speeds.get("flight_speed"),
        "rival_flight_speed": speeds.get("rival_flight_speed"),
    }


def _fastest(speeds: dict, key: str, readings: list) -> None:
    """Keep under `key` the highest positive speed among `readings`.

    A flight that has not begun reads 0 and an export predating the figure
    reads -1: neither is a speed, so both leave the key unset.
    """
    for value in readings:
        if (isinstance(value, (int, float)) and not isinstance(value, bool)
                and value > 0 and value > speeds.get(key, 0)):
            speeds[key] = value


LAUNCH_COLUMNS = ("spaceport_turn", "launches_completed", "last_launch_turn")


def launch_mark_columns(summary: dict) -> dict:
    """The three flat ledger columns from a summary's `launch_marks`.

    Already flat in the summary; copied by name so a summary without the
    reading (an older run, or a mod predating the export) yields None for
    every column rather than a missing key, like `tech_mark_columns`.
    """
    marks = summary.get("launch_marks") or {}
    return {column: marks.get(column) for column in LAUNCH_COLUMNS}


#: The Great People whose ability speeds the space race, by class: each carries
#: a space-race modifier (`GreatPeople_Engineers.xml`,
#: `GreatPeople_Scientists.xml`: `GREATPERSON_SPACE_RACE_PRODUCTION_RATE_*`,
#: `GREATPERSON_GRANT_PRODUCTION_IN_CITY_*_SPACE_RACE`). See
#: `space_person_marks`.
SPACE_RACE_PEOPLE = {
    "GREAT_PERSON_INDIVIDUAL_ROBERT_GODDARD": "GREAT_PERSON_CLASS_ENGINEER",
    "GREAT_PERSON_INDIVIDUAL_WERNHER_VON_BRAUN": "GREAT_PERSON_CLASS_ENGINEER",
    "GREAT_PERSON_INDIVIDUAL_SERGEI_KOROLEV": "GREAT_PERSON_CLASS_ENGINEER",
    "GREAT_PERSON_INDIVIDUAL_STEPHANIE_KWOLEK": "GREAT_PERSON_CLASS_SCIENTIST",
    "GREAT_PERSON_INDIVIDUAL_CARL_SAGAN": "GREAT_PERSON_CLASS_SCIENTIST",
}

#: How far our points must fall below what the turn's income would have left
#: them, as a share of the person's cost, for the person's departure to read
#: as our recruitment. A Pass costs a fifth of the cost and keeps the rest.
SPACE_PERSON_RECRUIT_DROP = 0.5

#: How much of a patronage quote our Faith or Gold must fall by, beyond the
#: turn's income, for the departure to read as our patronage.
SPACE_PERSON_PATRON_DROP = 0.8


def _number(value) -> float | None:
    """`value` when it is a real number (not a bool), else None."""
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        return float(value)
    return None


def _person_board(event: dict) -> dict:
    """The Great Person readings of one `state` frame that
    `space_person_marks` compares from turn to turn."""
    offers = event.get("great_person_offers") or {}

    def by_class(field: str) -> dict:
        values = event.get(field)
        return values if isinstance(values, dict) else {}

    return {
        "turn": event.get("turn"),
        "offer": {klass: offer.get("individual") for klass, offer in offers.items()
                  if isinstance(offer, dict)},
        "quote": {klass: offer for klass, offer in offers.items()
                  if isinstance(offer, dict)},
        "points": by_class("great_person_points"),
        # The export leaves out a class whose points are zero (a class just
        # recruited from reads absent), so a missing class on a board that
        # carries the table is 0, and unread only when the table is.
        "points_read": isinstance(event.get("great_person_points"), dict),
        "rate": by_class("great_person_points_per_turn"),
        "cost": by_class("great_person_costs"),
        "faith": _number(event.get("faith")),
        "faith_rate": _number(event.get("faith_per_turn")) or 0.0,
        "gold": _number(event.get("gold")),
        "gold_rate": _number(event.get("gold_per_turn")) or 0.0,
    }


def _held(board: dict, klass: str) -> float | None:
    """Our points for `klass` on `board`: 0 for a class the table leaves
    out, None when the board carries no table."""
    if not board["points_read"]:
        return None
    return _number(board["points"].get(klass, 0))


def _recruited_by_us(before: dict, after: dict, klass: str) -> bool:
    """Whether the person `before` offered in `klass` left the offer by
    `after` because we took them: our points for the class fell at least
    half the cost below what the turns' income would have left them, or our
    Faith or Gold fell by most of the patronage quote the class carried."""
    turns = max(1, after["turn"] - before["turn"])
    held, now = _held(before, klass), _held(after, klass)
    cost = _number(before["cost"].get(klass))
    rate = _number(before["rate"].get(klass)) or 0.0
    if held is not None and now is not None and cost and cost > 0:
        if held + rate * turns - now >= SPACE_PERSON_RECRUIT_DROP * cost:
            return True
    quote = before["quote"].get(klass) or {}
    for currency in ("faith", "gold"):
        price = _number(quote.get("patron_" + currency))
        bank, left = before[currency], after[currency]
        if (quote.get("can_patron_" + currency) is True and price and price > 0
                and bank is not None and left is not None
                and bank + before[currency + "_rate"] * turns - left
                >= SPACE_PERSON_PATRON_DROP * price):
            return True
    return False


def space_person_marks(events_path: Path) -> dict | None:
    """The space race's Great People as of the LAST `state` frame:
    ``{"offered": n, "ours": n, "share": pct, "people": {individual:
    {"class": c, "offered": t, "share": pct, "gone": t, "ours": bool}}}``.

    ⭐ WHY THIS ROW EXISTS (2026-12-09). Robert Goddard, Wernher von Braun,
    Sergei Korolev, Stephanie Kwolek and Carl Sagan speed the space race
    (`SPACE_RACE_PEOPLE`). In the T11/T12 games of 2026-12-05..08 the four
    the Science seat chases were offered 104 times and we took 31, and what
    decided it was the bank we held when one came on offer: at or above the
    cost we took 5 of 5, under a quarter of it 9 of 48. The bank was low
    mostly because we had just spent it on an Atomic or Information era
    person of the same class (26 times the very next offer was a space
    person, and a rival took 15 of those). civvis-t11-20261208T182910Z
    recruited Kenzo Tange at t196, von Braun came on offer at t197 and went
    to a rival, and the space race was lost by one turn. The gene
    `space-person-is-worth-the-wait` passes those people to keep the bank;
    this mark reads, from every game, whether we got them.

    For each space person the class offered: `offered`, the first turn they
    were on offer; `share`, our points for the class on that board as a
    whole percent of the cost (None when either is unread); `gone`, the
    first turn they were no longer on offer, None while still offered at
    the end; `ours`, whether we took them, read from that departure: our
    points fell at least half the cost below what the turns' income would
    have left them (a Pass costs a fifth), or our Faith or Gold fell by most
    of a patronage quote the class carried. `offered` and `ours` at the top
    count the people; `share` there is the median of theirs, None when no
    space person was offered. Only each turn's opening board is read, so a
    turn's frames agree on the bank.

    `None` when no `state` frame carried the Great Person offers -- an
    export predating them.
    """
    seen = False
    people: dict[str, dict] = {}
    before: dict | None = None
    for event in events_of(events_path):
        if not isinstance(event, dict) or event.get("kind") != "state":
            continue
        turn = event.get("turn")
        if (not isinstance(turn, int) or isinstance(turn, bool)
                or not isinstance(event.get("great_person_offers"), dict)):
            continue
        if before is not None and turn <= before["turn"]:
            continue
        seen = True
        board = _person_board(event)
        for individual, klass in SPACE_RACE_PEOPLE.items():
            on = board["offer"].get(klass) == individual
            mark = people.get(individual)
            if on and mark is None:
                held = _held(board, klass)
                cost = _number(board["cost"].get(klass))
                people[individual] = {
                    "class": klass,
                    "offered": turn,
                    "share": (round(100 * held / cost)
                              if held is not None and cost and cost > 0 else None),
                    "gone": None,
                    "ours": False,
                }
            elif (mark is not None and mark["gone"] is None and not on
                    and before is not None):
                mark["gone"] = turn
                mark["ours"] = _recruited_by_us(before, board, klass)
        before = board
    if not seen:
        return None
    shares = sorted(m["share"] for m in people.values() if m["share"] is not None)
    middle = None
    if shares:
        half = len(shares) // 2
        middle = round(shares[half] if len(shares) % 2 else (shares[half - 1] + shares[half]) / 2)
    return {
        "offered": len(people),
        "ours": sum(1 for m in people.values() if m["ours"]),
        "share": middle,
        "people": people,
    }


#: The turns `economy_marks` reads. At Deity the gap opens in the first fifty
#: turns, before `BOOST_MARK_TURNS` first looks: 3 cities and 10 science against
#: the best rival's 5 and 69 at t50 (80 games, 2026-11-08/09).
ECONOMY_MARK_TURNS = (50, 75, 100, 150)

#: The turns `religion_marks` and `conquest_marks` read, besides the last board.
VICTORY_MARK_TURNS = (100, 150)

#: How far past its mark a board may sit and still read as that mark. It covers
#: a frame missing on the mark turn; it is short because a `-contN` segment
#: opens mid-game, and "at or after" would report that segment's first board,
#: at t137 say, as the empire at t50.
MARK_TURN_WINDOW = 2

#: The Campus and the two civilization replacements for it, as
#: `civ6_race_audit.py` counts them.
CAMPUS_DISTRICTS = frozenset(
    {"DISTRICT_CAMPUS", "DISTRICT_SEOWON", "DISTRICT_OBSERVATORY"})

#: Plot types that hold a district entry and are not a built specialty district.
UNCOUNTED_DISTRICTS = frozenset({"DISTRICT_CITY_CENTER", "DISTRICT_WONDER"})

#: The districts that raise a city's housing ceiling past its Granary: the
#: Aqueduct and Rome's Bath (`data/districts.json`, `replaces: aqueduct`).
AQUEDUCT_DISTRICTS = frozenset({"DISTRICT_AQUEDUCT", "DISTRICT_BATH"})

#: The bands `religion_marks` counts landed spreads in: (first turn, last turn).
SPREAD_BANDS = ((1, 50), (51, 100), (101, 150), (151, None))

#: The turns `reach_marks` reads, besides the last board.
REACH_MARK_TURNS = (50, 75, 100, 125, 150)

#: The units whose `spread_charges` are a founded religion's reach.
SPREADER_UNITS = frozenset({"UNIT_MISSIONARY", "UNIT_APOSTLE"})


def _readable_rate(value) -> float | None:
    """One per-turn host figure to a tenth, or None under `_readable_metric`'s
    rule for what the host could not be asked."""
    if _readable_metric(value) is None:
        return None
    return round(float(value), 1)


def _boards_at(events_path: Path, marks: tuple[int, ...], field: str
               ) -> tuple[dict[int, dict], dict | None]:
    """The first board of each mark turn, and the run's last board.

    `field` is the key whose presence says the mod exported this reading: a
    `state` frame without it is not a board for this question. The first frame
    of a turn is the opening board, the rule `tech_marks` follows; a mark no
    frame fell near is simply absent (`MARK_TURN_WINDOW`).
    """
    first: dict[int, dict] = {}
    last = None
    for event in events_of(events_path):
        if (not isinstance(event, dict) or event.get("kind") != "state"
                or field not in event or not isinstance(event.get("turn"), int)):
            continue
        last = event
        for mark in marks:
            if mark <= event["turn"] <= mark + MARK_TURN_WINDOW:
                first.setdefault(mark, event)
    return first, last


def _growth_count(cities: list[dict], field: str, held) -> int | None:
    """How many of our cities `held(value)` is true of, or None when no city
    carries a readable `field` (a board from a mod predating the export)."""
    read = [city[field] for city in cities
            if isinstance(city.get(field), (int, float)) and not isinstance(city.get(field), bool)]
    return sum(1 for value in read if held(value)) if read else None


def _economy_reading(board: dict) -> dict:
    """One mark's economy. Rival figures are the best per field, so they may
    come from different rivals, and cover only the rivals this seat has met.

    ⭐ The growth counts (2026-12-07). At Deity our cities hold as many
    people as the best rival's only in count: at t100 the rival makes 2.5x
    our production a city and holds 1.5x our population a city, 1.4-1.6x net
    of its +80% production handicap. A census of 40 Deity games' boards
    (2026-12-01..07, duels and six-player games alike) found 42% of our
    cities housing-capped at t50 and 52% at t100, and 53% short of Amenities
    at t100; in 24 of them, 68 of the 92 capped cities at t100 already had
    their Granary and 15 an Aqueduct. `housing_capped` counts
    our cities whose growth the host slows for housing
    (`housing_growth_mult` under 1: 0.5 one under the ceiling, 0.25 at it);
    `amenity_short` those with fewer Amenities than they need; `granaries`
    and `aqueducts` those holding the building and a finished Aqueduct or
    Bath.

    ⭐ `faith`, our Faith a turn (2026-12-07). In 97 live religious-lane
    games not invaded by t60 (2026-11-18..12-07), the 40 we won made about
    twice the losses' Faith a turn at every mark: a median 20 against 11 at
    t50, 65 against 34 at t75, 134 against 70 at t100, on 4 against 3, 7
    against 5 and 9 against 7 cities. The losses also banked less (83, 164,
    216 against 112, 221, 349), so the Faith was not going unspent: they
    earned less. Our own only: a rival's Faith is not on the board.

    ⭐ `military` and `rival_military`, the host's military strength (2026-12-08).
    In 45 live Deity games (2026-12-04..08, Science, Religious and Culture
    seats), 49 rivals declared war on us by t150. Their opinion of us did not
    set them apart (a median -8, against -10 for the Unfriendly rivals that
    stayed at peace); their army did: a median 2.6x ours, against 1.8x. An
    Unfriendly or Denouncing rival weaker than us declared within ten turns
    3 times in 162 (2%), one at least as strong 35 in 610 (6%). At t50 our
    army was a median 0.28 of the strongest met rival's, at or above parity
    in 1 game of 41, though `near-rival-deterrence` builds toward parity
    with the near one.

    ⭐ `dvp`, `rival_dvp` and `favor`, the Diplomatic race (2026-12-09): our
    Diplomatic Victory points, the most a met rival holds, and our
    Diplomatic Favor a turn. The Science seat with the Diplomatic victory
    on, live Deity 2026-12-04..08: its 14 Diplomatic wins stood at a median
    14 points to the best rival's 10 at t150 and made 7 Favor a turn; its
    20 losses stood at 10 to 8.5 and made 4, so 13 of them led the race at
    t150 and still lost it to the clock. The Favor came from the same
    Government (2 a turn) and city-states (1-2); the Embassies' Favor was
    the gap (12 of 14 wins held some by t125, a mean 2.0 a turn, against 9
    of 19 losses, 0.8), the first a median t98 in the wins and t112 in the
    losses."""
    cities = [city for city in board.get("cities") or [] if isinstance(city, dict)]
    finished = [district.get("type")
                for city in cities
                for district in city.get("districts") or []
                if isinstance(district, dict)
                and district.get("complete") is not False
                and district.get("type") not in UNCOUNTED_DISTRICTS]
    stats = board.get("public_stats") or {}
    routes = board.get("trade_routes")
    rivals = [rival for rival in board.get("rivals") or [] if isinstance(rival, dict)]
    amenity_read = [city for city in cities
                    if all(isinstance(city.get(key), (int, float)) and not isinstance(city.get(key), bool)
                           for key in ("amenities", "amenities_needed"))]

    def best(read) -> float | None:
        known = [value for value in map(read, rivals) if value is not None]
        return max(known) if known else None

    return {
        "cities": len(cities),
        "population": _readable_metric(stats.get("population")),
        "science": _readable_rate(board.get("science")),
        "production": _readable_rate(stats.get("production")),
        "faith": _readable_rate(board.get("faith_per_turn")),
        "districts": len(finished),
        "campuses": sum(1 for kind in finished if kind in CAMPUS_DISTRICTS),
        "trade_routes": len(routes) if isinstance(routes, list) else None,
        "trade_capacity": _readable_metric(board.get("trade_capacity")),
        "housing_capped": _growth_count(cities, "housing_growth_mult", lambda mult: 0 <= mult < 1),
        "amenity_short": (sum(1 for city in amenity_read if city["amenities"] < city["amenities_needed"])
                          if amenity_read else None),
        "granaries": (sum(1 for city in cities if "BUILDING_GRANARY" in (city.get("buildings") or []))
                      if any(isinstance(city.get("buildings"), list) for city in cities) else None),
        "aqueducts": sum(1 for city in cities if any(
            isinstance(district, dict) and district.get("type") in AQUEDUCT_DISTRICTS
            and district.get("complete") is not False for district in city.get("districts") or [])),
        # `public_stats`, not `rivals[].cities`: that list holds only the
        # cities this seat has seen.
        "rival_cities": best(lambda rival: _readable_metric(
            (rival.get("public_stats") or {}).get("city_count"))),
        "rival_population": best(lambda rival: _readable_metric(
            (rival.get("public_stats") or {}).get("population"))),
        "rival_science": best(lambda rival: _readable_rate(rival.get("science"))),
        "rival_production": best(lambda rival: _readable_rate(
            (rival.get("public_stats") or {}).get("production"))),
        "military": _readable_metric(board.get("military")),
        "rival_military": best(lambda rival: _readable_metric(rival.get("military"))),
        "dvp": _readable_metric(board.get("dvp")),
        "rival_dvp": best(lambda rival: _readable_metric(rival.get("dvp"))),
        "favor": _readable_rate(board.get("favor_per_turn")),
    }


def economy_marks(events_path: Path) -> dict | None:
    """Our empire against the best rival's at t50, t75, t100 and t150.

    ⭐ WHY THIS ROW EXISTS. A 1% win rate cannot grade a change, and every game
    produces these numbers. Inside our own Deity games cities at t75 track
    science at t100 (r = 0.69, 57 games) and that tracks techs at t150
    (r = 0.88, 48 games), so the early marks are the ones a change can move and
    a batch can read. Keys are strings, the shape the row has after JSON.

    `None` when no frame carried `public_stats`, a mod predating that export.
    """
    boards, last = _boards_at(events_path, ECONOMY_MARK_TURNS, "public_stats")
    if last is None:
        return None
    return {str(mark): _economy_reading(board) for mark, board in boards.items()}


def _religion_reading(board: dict) -> dict:
    """One board of the religious race, by the shipped screen's own test.

    `rivals[].religion` is `GetReligionInMajorityOfCities`, what the religion
    tab checks to mark a civilization converted (`WorldRankings.lua:2049`).
    `rivals` is the living majors this seat has met, so `converted` can only be
    read against it: a religious victory needs every major.
    """
    religion = board.get("founded_religion")
    rivals = [rival for rival in board.get("rivals") or [] if isinstance(rival, dict)]
    return {
        "turn": board.get("turn"),
        "rivals": len(rivals),
        "converted": sum(1 for rival in rivals
                         if religion and rival.get("religion") == religion),
        "cities_following": _readable_metric(board.get("cities_following_religion")),
    }


def _spread_band(turn) -> str | None:
    """The `SPREAD_BANDS` label a turn falls in, or None for an unreadable one."""
    if isinstance(turn, bool) or not isinstance(turn, int):
        return None
    for first, last in SPREAD_BANDS:
        if turn >= first and (last is None or turn <= last):
            return f"{first}+" if last is None else f"{first}-{last}"
    return None


def religion_marks(events_path: Path) -> dict | None:
    """How far our religion has got: the founding, each mark, the last board,
    and how many spreads landed when.

    ``{"religion": r, "founded_turn": t, "spreads": {"1-50": n, ...},
    "at": {"100": {...}, "150": {...}}, "last": {...}}``.

    `founded_turn` is None when this segment opened with the religion already
    founded: a `-contN` board at t112 does not date a t18 founding. `spreads`
    counts verified `SPREAD_RELIGION` orders.

    `None` when no frame carried `cities_following_religion`, a mod predating
    that export.
    """
    boards, last = _boards_at(
        events_path, VICTORY_MARK_TURNS, "cities_following_religion")
    if last is None:
        return None
    spreads = {_spread_band(first): 0 for first, _ in SPREAD_BANDS}
    religion = founded_turn = first_turn = None
    for event in events_of(events_path):
        if not isinstance(event, dict):
            continue
        if event.get("kind") == "order_verified":
            if event.get("verb") == "SPREAD_RELIGION":
                band = _spread_band(event.get("turn"))
                if band is not None:
                    spreads[band] += 1
        elif (event.get("kind") == "state" and religion is None
                and isinstance(event.get("turn"), int)):
            if first_turn is None:
                first_turn = event["turn"]
            if event.get("founded_religion"):
                religion = event["founded_religion"]
                founded_turn = event["turn"] if event["turn"] > first_turn else None
    return {
        "religion": religion,
        "founded_turn": founded_turn,
        "spreads": spreads,
        "at": {str(mark): _religion_reading(board) for mark, board in boards.items()},
        "last": _religion_reading(last),
    }


def _reach_reading(board: dict) -> dict:
    """One board of how far the seat can act on the world.

    `rivals` is the living majors this seat has met. `rivals[].cities` is what
    the seat has SEEN of a rival, and `rivals[].public_stats.city_count` is the
    count the shipped rankings show for a met player, so the two together say
    how much of a rival the seat could spread to, strike or trade with.
    `rival_cities_public` is None when any met rival's count could not be
    read: a share is never taken against a partial total.
    `own_cities_following` is how many of our cities hold the religion we
    founded, None before a founding. A unit bought with Faith carries its
    city's majority religion, so at zero the seat can buy no spreader of its
    own religion.
    """
    rivals = [rival for rival in board.get("rivals") or [] if isinstance(rival, dict)]
    public = [_readable_metric((rival.get("public_stats") or {}).get("city_count"))
              for rival in rivals]
    cities = [city for city in board.get("cities") or [] if isinstance(city, dict)]
    religion = board.get("founded_religion")
    spreaders = [unit for unit in board.get("units") or []
                 if isinstance(unit, dict) and unit.get("kind") in SPREADER_UNITS]
    return {
        "turn": board.get("turn"),
        "rivals_met": len(rivals),
        "rival_cities_seen": sum(
            len([city for city in rival.get("cities") or [] if isinstance(city, dict)])
            for rival in rivals),
        "rival_cities_public": sum(public) if all(count is not None for count in public) else None,
        "own_cities": len(cities),
        "own_cities_following": (sum(1 for city in cities if city.get("religion") == religion)
                                 if religion else None),
        "faith": _readable_metric(board.get("faith")),
        "spreaders": len(spreaders),
        "spread_charges": sum(_readable_metric(unit.get("spread_charges")) or 0
                              for unit in spreaders),
    }


def reach_marks(events_path: Path) -> dict | None:
    """How much of the world the seat had found, and whether its own cities
    still held its religion, at each mark and on the last board.

    ``{"at": {"50": {...}, ..., "150": {...}}, "last": {...}}``, each reading
    `_reach_reading`'s.

    ★ A CITY THE SEAT HAS NOT SEEN CANNOT BE CONVERTED, AND THE SUMMARY DID NOT
    SAY HOW MANY IT HAD SEEN. Live Lv 8 Deity, religious lane, 6P Continents
    Online, ten games of 2026-11-23..27 read board by board: the two wins knew
    25 of 43 and 41 of 45 rival cities at turn 125 and had met all five rivals
    by turn 100 and by turn 125; the five losses that still fielded spreaders
    knew 21 of 40, 13 of 37, 7 of 23, 15 of 34 and 6 of 32, each with three
    rivals met at turn 100. Followed unit by unit in four of those games, 18
    to 46 of the 54 to 68 spreaders bought from turn 60 were not seen to spend
    a charge while the log ran, and turns 128 to 130 of one
    (civvis-t8-20261126T072509Z), replayed, have its spreaders charting and
    seeking cities because "nothing we know is left to convert". In two more
    games every city of ours had left the religion we founded by turn 80 and
    by turn 100; neither bought a spreader after turn 100, and their banks
    reached 6,467 and 8,881 Faith. `religion_marks` counted spreads and
    converted majors in all of them and could not tell these apart. Over the
    137 religious games of 2026-11-23..28 that reached turn 150, the seat won
    26 of the 55 with forty or more spreads between turns 101 and 150, and 5
    of the 82 with fewer.

    `None` when no frame carried `rivals`.
    """
    boards, last = _boards_at(events_path, REACH_MARK_TURNS, "rivals")
    if last is None:
        return None
    return {
        "at": {str(mark): _reach_reading(board) for mark, board in boards.items()},
        "last": _reach_reading(last),
    }


#: `raid_marks`: our military as a multiple of a neighbour's at which a turn
#: at peace with it counts as an edge left unused, and how near a neighbour
#: is: the tiles between a city of ours and a city of its that we have seen.
RAID_EDGE = 1.5
RAID_NEIGHBOUR_TILES = 12

#: `raid_marks`: how near one of our soldiers an unescorted Settler or Builder
#: stands to count as in reach, and the last turn they are counted on.
RAID_REACH_TILES = 2
RAID_SOFT_LAST_TURN = 100
RAID_CIVILIANS = frozenset({"UNIT_SETTLER", "UNIT_BUILDER"})

#: The host's diplomatic states under which it lets us declare no war.
RAID_FRIEND_STATES = frozenset({"DIPLO_STATE_DECLARED_FRIEND", "DIPLO_STATE_ALLIED"})


def _tiles_apart(a: dict, b: dict) -> int | None:
    """The tiles between two things a board places by `x` and `y` (the host's
    offset grid, odd rows shifted right), or None when either has no place."""
    try:
        ax, ay, bx, by = int(a["x"]), int(a["y"]), int(b["x"]), int(b["y"])
    except (KeyError, TypeError, ValueError):
        return None
    aq, bq = ax - (ay - (ay & 1)) // 2, bx - (by - (by & 1)) // 2
    dq, dr = aq - bq, ay - by
    return max(abs(dq), abs(dr), abs(dq + dr))


def _soldier(unit) -> bool:
    """Whether a board's unit fights: it has a melee or a ranged strength."""
    return isinstance(unit, dict) and (
        (_readable_metric(unit.get("combat")) or 0) > 0
        or (_readable_metric(unit.get("ranged")) or 0) > 0)


def _nearest(thing: dict, others: list) -> int | None:
    """The tiles from `thing` to the nearest of `others` with a place."""
    apart = [_tiles_apart(thing, other) for other in others if isinstance(other, dict)]
    return min((tiles for tiles in apart if tiles is not None), default=None)


def raid_reading(events) -> dict | None:
    """What the seat did to its neighbours over one run's `events`, and what
    it left alone (see `raid_marks`). `None` when no board carried `rivals`."""
    first = last = None
    seen_turn = None
    declared = pillages = war_turns = edge_turns = 0
    first_declared = None
    soft: set = set()
    for event in events:
        if not isinstance(event, dict):
            continue
        if event.get("kind") == "order_verified":
            verb = event.get("verb")
            if event.get("order_kind") == "war" and isinstance(verb, str) and verb.startswith("DECLARE"):
                declared += 1
                if first_declared is None and isinstance(event.get("turn"), int):
                    first_declared = event["turn"]
            elif event.get("order_kind") == "unit" and verb == "PILLAGE":
                pillages += 1
            continue
        if (event.get("kind") != "state" or "rivals" not in event
                or not isinstance(event.get("turn"), int)):
            continue
        turn = event["turn"]
        first = turn if first is None else first
        last = turn
        if turn == seen_turn:
            continue  # the turn's opening board is the reading
        seen_turn = turn
        rivals = [rival for rival in event.get("rivals") or [] if isinstance(rival, dict)]
        if any(rival.get("at_war") is True for rival in rivals):
            war_turns += 1
            continue
        ours = _readable_metric(event.get("military")) or 0
        cities = [city for city in event.get("cities") or [] if isinstance(city, dict)]
        soldiers = [unit for unit in event.get("units") or []
                    if _soldier(unit) and unit.get("embarked") is not True]
        edge = False
        for rival in rivals:
            theirs = _readable_metric(rival.get("military")) or 0
            known = [city for city in rival.get("cities") or [] if isinstance(city, dict)]
            near = min((tiles for tiles in (_nearest(city, known) for city in cities)
                        if tiles is not None), default=None)
            if (theirs > 0 and ours >= RAID_EDGE * theirs
                    and rival.get("diplomatic_state") not in RAID_FRIEND_STATES
                    and near is not None and near <= RAID_NEIGHBOUR_TILES):
                edge = True
            if turn > RAID_SOFT_LAST_TURN or not soldiers:
                continue
            units = [unit for unit in rival.get("units") or [] if isinstance(unit, dict)]
            guards = [unit for unit in units if _soldier(unit)]
            for unit in units:
                if unit.get("kind") not in RAID_CIVILIANS:
                    continue
                reach, guard, city = _nearest(unit, soldiers), _nearest(unit, guards), _nearest(unit, known)
                if (reach is not None and reach <= RAID_REACH_TILES
                        and (guard is None or guard > 1) and city != 0):
                    soft.add((rival.get("player"), unit.get("id")))
        edge_turns += edge
    if first is None:
        return None
    return {"first": first, "last": last, "declared": declared,
            "first_declared": first_declared, "pillages": pillages,
            "war_turns": war_turns, "edge_turns": edge_turns, "soft": len(soft)}


def raid_marks(events_path: Path) -> dict | None:
    """How aggressive the seat was toward the majors it had met, over one run.

    - `declared` and `first_declared`: the wars the seat itself opened (its
      verified `war` orders), and the turn of the first.
    - `pillages`: its verified Pillage orders.
    - `war_turns`: turns that opened at war with a met major.
    - `edge_turns`: turns that opened at peace with every major while a met
      major that was neither a declared friend nor an ally, with a city we
      had seen within `RAID_NEIGHBOUR_TILES` of one of ours, fielded no more
      than our military over `RAID_EDGE`.
    - `soft`: the unescorted Settlers and Builders of a major, outside its
      cities and with no soldier of its beside them, that stood within
      `RAID_REACH_TILES` of one of our soldiers on a turn that opened at
      peace, through turn `RAID_SOFT_LAST_TURN`. Each unit is counted once.
    - `first` and `last`: the turns the run's boards cover.

    ★ THE SEAT HOLDS AN ARMY EDGE AND DOES NOT SPEND IT (operator,
    2026-12-08: "our civvis strategies should be more aggressive. we should
    work to actively scout out and disrupt our neighbors to slow their
    progress"). Over the 90 six-player T11/T12 games of 2026-12-05..09 read
    board by board: on 5,440 rival-turns, in 78 of the games, we were at
    peace with a met major within twelve tiles at 1.5 times its military or
    more; the seat sent 10 declarations in 8 games and 0.5 pillages a game;
    204 unescorted Settlers and Builders of a major at peace with us stood
    within two tiles of one of our soldiers before turn 100, in 70 games.
    The 78 wars with a major began at a median 0.5 times its military, and
    of the 15 that began at its military or more, 2 lost a city of ours
    within 30 turns, against 39 of the 63 that began under it.

    `None` when no frame carried `rivals`.
    """
    return raid_reading(events_of(events_path))


#: The two halves of the first hundred turns `production_reading` tells apart,
#: each under its first turn.
PRODUCTION_SPANS = ((1, 50), (51, 100))
#: What our Production goes to there. `other` is Traders, Scouts, Spies, the
#: units of a religion, projects, and a city with nothing on record.
PRODUCTION_KINDS = ("district", "building", "settler", "builder", "army", "walls", "other")
WALL_BUILDINGS = frozenset({"BUILDING_WALLS", "BUILDING_CASTLE", "BUILDING_STAR_FORT"})
UNARMED_UNITS = frozenset({
    "UNIT_TRADER", "UNIT_SCOUT", "UNIT_SPY", "UNIT_MISSIONARY", "UNIT_APOSTLE", "UNIT_INQUISITOR", "UNIT_GURU",
    "UNIT_ARCHAEOLOGIST", "UNIT_NATURALIST", "UNIT_ROCK_BAND"})


def _production_kind(item) -> str:
    """Which of `PRODUCTION_KINDS` a city's build is. A wonder is a building."""
    if not isinstance(item, str) or item in UNARMED_UNITS:
        return "other"
    if item in ("UNIT_SETTLER", "UNIT_BUILDER"):
        return item[5:].lower()
    if item in WALL_BUILDINGS:
        return "walls"
    return {"DISTRICT": "district", "BUILDING": "building", "UNIT": "army"}.get(item.split("_")[0], "other")


def production_reading(events) -> dict | None:
    """What our cities' Production went to, as one run's `events` show it (see
    `production_spent`). `None` when no board says what a city is building."""
    opening: dict[int, dict] = {}
    first: dict[tuple, str] = {}
    last: dict[tuple, str] = {}
    for event in events:
        if (not isinstance(event, dict) or event.get("kind") != "state"
                or not isinstance(event.get("turn"), int) or event["turn"] > PRODUCTION_SPANS[-1][1] + 1):
            continue
        opening.setdefault(event["turn"], event)
        for city in event.get("cities") or []:
            if isinstance(city, dict) and isinstance(city.get("producing"), str) and city["producing"]:
                first.setdefault((event["turn"], city.get("id")), city["producing"])
                last[(event["turn"], city.get("id"))] = city["producing"]
    if not last:
        return None
    spans = {}
    for start, end in PRODUCTION_SPANS:
        spent = dict.fromkeys(PRODUCTION_KINDS, 0.0)
        turns = [turn for turn in opening if start <= turn <= end]
        for turn in turns:
            for city in opening[turn].get("cities") or []:
                if not isinstance(city, dict):
                    continue
                made = (city.get("yields") or {}).get("production")
                made = _readable_rate(made if made is not None else city.get("production"))
                at = city.get("id")
                spent[_production_kind(last.get((turn, at)) or first.get((turn + 1, at)))] += made or 0
        if turns:
            spans[str(start)] = {"turns": len(turns), **{kind: round(spent[kind]) for kind in PRODUCTION_KINDS}}
    return spans or None


def production_spent(events_path: Path) -> dict | None:
    """What our cities' Production went to in turns 1 to 50 and 51 to 100: under
    each half's first turn, the `turns` on record and the Production of each
    of `PRODUCTION_KINDS`.

    A city's Production of a turn goes to what it had in hand at the end of
    it: the opening board shows none where an item was finished that turn (one
    city turn in six), and the order that follows fills it. Gold and Faith
    purchases are not Production and are not here.

    ⭐ WHY (2026-12-24). Nothing said what a game's Production bought. Over the
    Deity games of the Science and Religious seats (2026-11-02 to 12-22) our
    Production a turn at turn 100 told a win from a loss as well as our
    districts did and better than our cities or science (a median 118 in the
    wins, 77 in the losses). In turns 51 to 100 the losses put 23% of it into
    soldiers and walls and the wins 14%. Of 336 such games no rival had
    invaded by turn 100, set against those that began the span with like
    Production, the half that put more into them won 11 points less
    (4 to 19)."""
    return production_reading(events_of(events_path))


#: The wonders that pay Diplomatic Victory points (Statue of Liberty 4,
#: Mahabodhi Temple 2, Potala Palace 1), by the live game's name for each and
#: the name `diplo_wonder_marks` files it under.
DIPLO_WONDERS = (
    ("BUILDING_STATUE_LIBERTY", "statue_of_liberty"),
    ("BUILDING_MAHABODHI_TEMPLE", "mahabodhi_temple"),
    ("BUILDING_POTALA_PALACE", "potala_palace"),
)


def _city_offers(city: dict, wonder: str) -> bool:
    """Whether the board lists `wonder` among what `city` can build now."""
    return any(isinstance(item, dict) and item.get("t") == wonder
               for item in city.get("buildable") or [])


def _city_holds(city: dict, wonder: str) -> bool:
    """Whether `city` stands with `wonder` built (`wonders`: `{"type"}` rows)."""
    return any((item.get("type") if isinstance(item, dict) else item) == wonder
               for item in city.get("wonders") or [])


def diplo_wonder_reading(events) -> dict | None:
    """When the wonders that pay Diplomatic Victory points came our way, as
    one run's `events` show them (see `diplo_wonder_marks`). `None` when no
    board lists what our cities can build."""
    first = last = None
    found = {name: {"offered": None, "started": None, "built": None, "withdrawn": None}
             for _, name in DIPLO_WONDERS}
    dvp = rival_dvp = None
    for event in events:
        if (not isinstance(event, dict) or event.get("kind") != "state"
                or not isinstance(event.get("turn"), int)):
            continue
        cities = [city for city in event.get("cities") or [] if isinstance(city, dict)]
        if not any("buildable" in city for city in cities):
            continue
        turn = event["turn"]
        first = turn if first is None else first
        last = turn
        dvp = _readable_metric(event.get("dvp"))
        met = [_readable_metric(rival.get("dvp")) for rival in event.get("rivals") or []
               if isinstance(rival, dict)]
        rival_dvp = max([value for value in met if value is not None], default=None)
        for wonder, name in DIPLO_WONDERS:
            mark = found[name]
            offered = any(_city_offers(city, wonder) for city in cities)
            started = any(city.get("producing") == wonder for city in cities)
            built = any(_city_holds(city, wonder) for city in cities)
            if (offered or started) and mark["offered"] is None:
                mark["offered"] = turn
            if started and mark["started"] is None:
                mark["started"] = turn
            if built and mark["built"] is None:
                mark["built"] = turn
            if offered or started or built:
                # Back on offer: the gap was a board's, not the wonder's.
                mark["withdrawn"] = None
            elif (mark["offered"] is not None and mark["built"] is None
                    and mark["withdrawn"] is None):
                mark["withdrawn"] = turn
    if first is None:
        return None
    return {"first": first, "last": last, "dvp": dvp, "rival_dvp": rival_dvp, **found}


def diplo_wonder_marks(events_path: Path) -> dict | None:
    """The turn each wonder that pays Diplomatic Victory points was first
    ours to build, first in a queue of ours, and first ours, and our and the
    best met rival's Diplomatic Victory points on the run's last board.

    ``{"first": t, "last": t, "dvp": n, "rival_dvp": n, "statue_of_liberty":
    {"offered", "started", "built", "withdrawn"}, "mahabodhi_temple": {...},
    "potala_palace": {...}}``, a turn or None each. `offered` is the first
    board on which a city of ours lists the wonder as buildable (or builds
    it), `started` the first on which one builds it, `built` the first on
    which one holds it, and `withdrawn` the first board after it was offered
    on which no city of ours offers, builds or holds it, the wonder not yet
    ours, through the run's last board (a gap it came back from is not one):
    a rival finished it, or we lost what it needs. A run reloaded from
    a save dates only what it saw itself (`first` to `last`).

    ⭐ THE FOUR POINTS THE NEAR-MISSES LACKED (2026-12-07). Live Deity, six
    players, Diplomatic victory on, 2026-11-16..12-07: the Science lane won 72
    of 260 games, 67 of them Diplomatic, the Religious lane 23 of 93, 10 of
    them Diplomatic. Points move almost only at the World Congress, every
    twenty turns, and the losses end close: of the 37 lost games whose
    summary carries `clock_margin`, 27 ended within four points of twenty
    when a rival's Science (or Culture) victory landed, the next session 1-19
    turns away. Read board by board, the Statue of Liberty (four points)
    was never offered in 11 of those 27, offered and never started in 6,
    started and not finished in 6 (one at 578 of 620 when the game ended),
    and built in 4; the Mahabodhi Temple and the Potala Palace were in none.
    In 4 of 10 Diplomatic wins read the same way the Statue landed on the
    winning turn, started at t126-139; the unfinished ones of the losses
    were started at t145-159. Nothing in a summary said any of this.

    `None` when no board lists what our cities can build, a mod predating
    that export.
    """
    return diplo_wonder_reading(events_of(events_path))


# The base Firaxis Units.xml:754–757 gives these civilian units
# ReligiousStrength. Warrior Monks have military Combat instead.
THEOLOGICAL_COMBATANTS = frozenset({
    "UNIT_APOSTLE", "UNIT_INQUISITOR", "UNIT_MISSIONARY", "UNIT_GURU",
})


def _attacker_on_our_land(event: dict, owner: dict, local_player: int | None) -> int | None:
    """The player whose attack on us a `combat` event is, when it fell on our
    own ground (see `invasion_reading`), or None. `owner` is who owns each
    tile, by its `(x, y)`."""
    attacker = event.get("attacker") if isinstance(event.get("attacker"), dict) else {}
    defender = event.get("defender") if isinstance(event.get("defender"), dict) else {}
    if all(side.get("type") == "unit" and isinstance(side.get("kind"), str)
           and side["kind"] in THEOLOGICAL_COMBATANTS
           for side in (attacker, defender)):
        return None
    who = attacker.get("player")
    if type(who) is not int or local_player is None or who == local_player:
        return None
    on_ours = [owner.get((side.get("x"), side.get("y"))) == local_player
               for side in (attacker, defender)]
    return who if defender.get("type") in ("city", "district") or any(on_ours) else None


def invasion_reading(events) -> dict | None:
    """When another civilization first invaded us (operator 2026-11-24: "a
    chart of the win odds by the turn that a civ is first invaded by another
    civ"): the first turn a major civ's unit fought us on our own ground.
    That is an attack on one of our cities or districts, or on one of our
    units while it or its attacker stood on a tile we own. Theological
    combat between two religious civilians does not count. A barbarian's or
    a city-state's attack is not another civilization's. A fight out past
    our borders is not an invasion, and neither is a unit walking in
    without a fight, which the log does not record.

    `events` is a run's events in order, read once. Majors are the players
    seen in `rivals` during the run, as `conquest_marks` reads them. Who owns
    a tile is what the run's `tiles` events last said of it: the full map
    when the board opens, then every change. Returns `{"turn", "by", "from",
    "through"}`: the turn and the invader's civ, or both None when nobody
    invaded us in the turns the log covers, `from` to `through`. A run
    reloaded from a save covers only its own turns. None without a `seat`
    event naming us or any board."""
    local_player = None
    owner: dict = {}
    majors: dict = {}
    first: dict = {}
    opened = through = None
    for event in events:
        if not isinstance(event, dict):
            continue
        kind, turn = event.get("kind"), event.get("turn")
        if kind == "seat" and type(event.get("local_player")) is int:
            local_player = event["local_player"]
        elif kind == "tiles":
            for plot in event.get("plots") or []:
                if isinstance(plot, dict) and type(plot.get("o")) is int:
                    owner[(plot.get("x"), plot.get("y"))] = plot["o"]
        elif kind == "state" and type(turn) is int:
            opened = turn if opened is None else min(opened, turn)
            through = turn if through is None else max(through, turn)
            for rival in event.get("rivals") or []:
                if isinstance(rival, dict) and type(rival.get("player")) is int:
                    majors.setdefault(rival["player"], rival.get("civ"))
        elif kind == "combat" and event.get("against_us") is True and type(turn) is int:
            who = _attacker_on_our_land(event, owner, local_player)
            if who is not None and who not in first:
                first[who] = turn
    if local_player is None or opened is None:
        return None
    invaders = sorted((turn, player) for player, turn in first.items() if player in majors)
    turn, player = invaders[0] if invaders else (None, None)
    if turn is not None:
        # A log that ends in the middle of a turn has no board for it.
        through = max(through, turn)
    return {
        "turn": turn,
        "by": majors.get(player) if player is not None else None,
        "from": opened,
        "through": through,
    }


def first_invasion(events_path: Path) -> dict | None:
    """The run's first invasion, for its summary (see `invasion_reading`)."""
    return invasion_reading(events_of(events_path))


#: `rival_turns`: the turns each rival we had met is read on, and how many
#: turns on from each its attacks are looked for: one span ends where the next
#: begins, so no attack is told twice.
RIVAL_TURNS = (20, 40, 60, 80, 100)
RIVAL_TURNS_SPAN = 20


def rival_turns_reading(events) -> dict | None:
    """What each rival was to us every twenty turns, and which attacked us
    (see `rival_turns`). `None` without a `seat` event naming us or a board
    that carries `rivals`."""
    local_player = width = first = through = None
    owner: dict = {}
    boards: dict[int, dict] = {}
    attacks: dict[tuple[int, int], int] = {}
    declared: dict[tuple[int, int], int] = {}
    leaders: dict[str, str] = {}

    def span(turn: int) -> int | None:
        """The turn of `RIVAL_TURNS` whose span holds `turn`."""
        return next((mark for mark in RIVAL_TURNS if mark < turn <= mark + RIVAL_TURNS_SPAN), None)

    for event in events:
        if not isinstance(event, dict):
            continue
        kind, turn = event.get("kind"), event.get("turn")
        if kind == "seat" and type(event.get("local_player")) is int:
            local_player = event["local_player"]
        elif kind == "tiles":
            for plot in event.get("plots") or []:
                if isinstance(plot, dict) and type(plot.get("o")) is int:
                    owner[(plot.get("x"), plot.get("y"))] = plot["o"]
        elif kind == "tiles_done" and type(event.get("width")) is int:
            width = event["width"]
        elif type(turn) is not int:
            continue
        elif kind == "state" and "rivals" in event:
            first = turn if first is None else first
            through = turn if through is None else max(through, turn)
            for rival in event["rivals"] or []:
                if isinstance(rival, dict) and type(rival.get("player")) is int and rival.get("leader"):
                    leaders.setdefault(str(rival["player"]), str(rival["leader"]))
            if turn in RIVAL_TURNS:
                boards.setdefault(turn, event)
        elif span(turn) is None:
            continue
        elif kind == "combat" and event.get("against_us") is True:
            who = _attacker_on_our_land(event, owner, local_player)
            if who is not None:
                attacks.setdefault((span(turn), who), turn)
        elif (kind == "order_verified" and event.get("order_kind") == "war"
                and str(event.get("verb")).startswith("DECLARE") and type(event.get("subject")) is int):
            declared.setdefault((span(turn), event["subject"]), turn)
    if local_player is None or first is None:
        return None
    read = []
    for mark, board in sorted(boards.items()):
        ours = _readable_metric(board.get("military"))
        cities = [city for city in board.get("cities") or [] if isinstance(city, dict)]
        for rival in board.get("rivals") or []:
            if not isinstance(rival, dict) or type(rival.get("player")) is not int:
                continue
            who = rival["player"]
            state = str(rival.get("diplomatic_state") or "").removeprefix("DIPLO_STATE_").lower()
            # A map goes round the world: a neighbour across its seam is near.
            theirs = [{**city, "x": city["x"] + across}
                      for city in rival.get("cities") or [] if isinstance(city, dict) and type(city.get("x")) is int
                      for across in ((0, -width, width) if width else (0,))]
            read.append([mark, who, "war" if rival.get("at_war") is True else state or None, ours,
                         _readable_metric(rival.get("military")),
                         min((tiles for tiles in (_nearest(city, theirs) for city in cities) if tiles is not None), default=None),
                         attacks.get((mark, who), 0), declared.get((mark, who), 0)])
    return {"from": first, "through": through, "leaders": leaders, "rivals": read}


def rival_turns(events_path: Path) -> dict | None:
    """What each rival we had met was to us at each of `RIVAL_TURNS`, and
    whether it attacked us in the twenty turns after: `rivals`, a row each of
    the turn, the player, how it stood with us (its `diplomatic_state`, or
    `war`), our military strength and its, the tiles between our nearest city
    and the nearest of its we had seen, the turn it first attacked us on our own
    land in the span (`first_invasion`'s rule) and the turn we declared war on
    it, 0 for neither. A span is only whole when `through`, the last turn on
    record, is past its end. `leaders` is the leader of each player met by
    the record's end, which also names the winner of a game a rival won (the
    `team` of the `outcome`): Canada attacked us in none of 128 such games and
    Hungary in 36% of 111, and Kongo's Nzinga Mbande won 48% of 69.

    ⭐ WHY (2026-12-24). A Deity game first invaded by turn 75 is won a quarter
    as often as one never invaded, and nothing said which rivals attack. Over
    1,958 six-player Deity games a declared friend or an ally attacked within
    twenty turns 0.3% of the time, an unfriendly rival 10% and one that had
    denounced us 26%: the game gives a declared friend no war to declare on us.
    Of the neighbours of one game on one turn that were no friends, those
    weaker than us attacked 4.9% of the time and the rest 16.5%. At turn 40, 8%
    of the neighbours were friends."""
    return rival_turns_reading(events_of(events_path))


def _conquest_reading(board: dict, local_player: int, majors: set) -> dict:
    """What one board shows us holding that someone else founded."""
    taken = [city for city in board.get("cities") or []
             if isinstance(city, dict)
             and type(city.get("original_owner")) is int
             and city["original_owner"] != local_player]
    return {
        "turn": board.get("turn"),
        "capitals": sum(1 for city in taken
                        if city.get("original_capital")
                        and city["original_owner"] in majors),
        "cities": len(taken),
    }


def conquest_marks(events_path: Path) -> dict | None:
    """Rival original capitals we hold, and cities we hold that another player
    founded, at t100, t150 and the last board.

    A domination victory needs every major's original capital, so a city-state's
    capital counts under `cities` and not `capitals`. Majors are the players
    seen in `rivals` during the run, as `civ6_conquest` classifies them.

    `None` without a `seat` event naming us or any board carrying `cities`.
    """
    boards, last = _boards_at(events_path, VICTORY_MARK_TURNS, "cities")
    if last is None:
        return None
    local_player = None
    majors: set = set()
    for event in events_of(events_path):
        if not isinstance(event, dict):
            continue
        if event.get("kind") == "seat" and type(event.get("local_player")) is int:
            local_player = event["local_player"]
        elif event.get("kind") == "state":
            majors.update(rival.get("player") for rival in event.get("rivals") or []
                          if isinstance(rival, dict))
    if local_player is None:
        return None
    return {
        "at": {str(mark): _conquest_reading(board, local_player, majors)
               for mark, board in boards.items()},
        "last": _conquest_reading(last, local_player, majors),
    }


#: How many steps of the capital's build order a run's `build_order` holds,
#: and how far from the capital, in columns and in rows, a unit it has just
#: built can stand: on its tile, or beside it when the tile is taken.
BUILD_ORDER_LIMIT = 10
BUILD_ORDER_REACH = 2

#: The mark on a step of the build order the capital dropped unfinished:
#: `[item, turn, BUILD_DROPPED]` (operator 2026-11-24, of a Scout started
#: on turn 1 and dropped at pop 2 for a Settler: show it, marked).
BUILD_DROPPED = "dropped"

#: How `opening_builds` reads, written beside `build_order` in each run's
#: summary (`build_order_reading`). An opening read another way is read
#: again off its log: 1 (2026-11-23) looked only across a turn's end, so it
#: missed what a chop finished mid-turn and what the turn's processing
#: finished after a turn's first board, counted a pantheon's free unit as
#: built, and left out the items the capital dropped.
BUILD_ORDER_READING = 2


def _producing(city: dict) -> str | None:
    """What a city is producing, by name: the board's own `producing`, or,
    on a board without it, the one entry of what the city can build
    (`buildable`) with the production's cost and progress. None for an idle
    city, and when two entries fit (two items of one cost, neither started)."""
    if not city.get("producing_hash"):
        return None
    named = city.get("producing")
    if isinstance(named, str) and named:
        return named
    cost, progress = city.get("production_cost"), city.get("production_progress")
    fits = [item.get("t") for item in city.get("buildable") or []
            if isinstance(item, dict)
            and item.get("c") == cost and item.get("pr") == progress]
    return fits[0] if len(fits) == 1 and isinstance(fits[0], str) else None


def _progress(city: dict, item: str | None, producing: str | None) -> int | None:
    """The production a city holds toward `item`: its production's when it is
    producing it (`producing`, by name), else what its list of buildables
    keeps for it. None when the item is not on that list (a building that
    now stands) or the board does not say."""
    if item is None:
        return None
    if producing == item:
        held = city.get("production_progress")
        return held if isinstance(held, int) else None
    for entry in city.get("buildable") or []:
        if isinstance(entry, dict) and entry.get("t") == item:
            kept = entry.get("pr")
            return kept if isinstance(kept, int) else None
    return None


def _standing(city: dict) -> set:
    """Everything standing in a city that its production can have put there:
    its buildings, its finished districts and its wonders."""
    standing = {name for name in city.get("buildings") or []
                if isinstance(name, str)}
    standing |= {district.get("type") for district in city.get("districts") or []
                 if isinstance(district, dict) and district.get("complete")}
    standing |= {wonder.get("type") for wonder in city.get("wonders") or []
                 if isinstance(wonder, dict)}
    return standing - {None}


def opening_builds(events, limit: int = BUILD_ORDER_LIMIT) -> list | None:
    """The capital's build order: what it worked on, in order, the first
    `limit` steps. A step is `[item, turn]`, an item the capital's
    production finished, `turn` the turn it stood on the board, or
    `[item, turn, BUILD_DROPPED]`, an item the capital put production into
    and dropped unfinished, `turn` the turn it was dropped. `events` is a
    run's events in order, read only as far as the answer needs.

    ⭐ THE OPENING, PER GAME (operator 2026-11-23: "add a tree for the early
    build order win rates for deity games. meaning, when scout was built
    first, what percentage of those games won?"). An order to produce is not
    a build: the seat changes its mind mid-item. And a finished item alone
    is not the order either (operator 2026-11-24: "capital cant make a
    settler first - needs 2 pop", "holy site cant be first either as we
    dont have the tech"): 176 of 1,348 Deity games started a Scout on turn
    1 and dropped it, at pop 2 for a Settler or a Slinger, or for a Holy
    Site once Astrology was in (civvis-20261104T230237Z,
    civvis-20261120T125019Z). So a step is either: what the capital
    finished, or what it dropped, marked.

    No event says "built". The reading is every two boards in a row, within
    a turn or across its end: the capital was producing an item, and on the
    next board it is idle, or on to another item, or back at the start of
    the same one. Across a turn's end is not enough: a Builder's chop
    finishes an item at once, mid-turn (113 Settlers, civvis-20261104T213449Z
    turn 16), and the turn's processing can land after the turn's first
    board, which then still shows the turn before
    (civvis-20261107T234517Z turn 8, its Slinger at 15 of 17 on board 0 and
    standing on board 1).

    The item was FINISHED when what it made is there -- a building, a
    finished district or a wonder the city did not have, or a unit of ours
    no board has listed before, on the capital or within
    `BUILD_ORDER_REACH` of it -- and the production toward it is gone: the
    city stands idle, or the item has left its list of buildables, or the
    progress the list keeps for it is lower. A pantheon's free unit is not
    a build: Religious Settlements hands over a Settler while the capital's
    own stands at 38 of 40, and the list keeps the 38
    (civvis-20261119T021649Z); Fertility Rites a Builder
    (civvis-20261105T044106Z). An upgraded Slinger is a new Archer standing
    in the city and a great person arrives at it: a unit the city could not
    build (`buildable`) is never a build. When the item the board named is
    not among the new things but the city stands idle, the seat changed item
    after that board and that one finished, so the build is the new thing
    nearest the centre.

    The item was DROPPED when the capital moved on with the production
    toward it kept and more than when it took the item up, and another item
    then gained production or finished. Taken up again before that, it was
    never dropped (a change of mind within one turn). Taken up again later,
    it is a step again when it finishes.

    Bought items are not builds: what is bought is told apart by the
    `order_verified` line of its purchase, which follows the next turn's
    first board, so a step is settled once its turn's orders are verified
    (`turn_verified`). Mid-turn, a finish is sure only when the item was a
    turn from done; across a turn's end, also when the city stands idle or
    started the same item again.

    The capital is the first city the log shows; when it is lost the reading
    ends. Checked against 1,385 Deity games' logs and the run's own verified
    `produce` orders.

    `None` when the log does not open on turn 1 (a game reloaded from a save
    has its opening in an earlier run), `[]` when it does and nothing was
    built or dropped.
    """
    steps: list = []
    capital = None  # the capital's id
    before = None  # (turn, the capital as the board before had it)
    began = 0  # the production the item in production held when taken up
    seen: set = set()  # every unit of ours a board has listed
    width = None  # the map's, for a capital beside the seam
    names: dict = {}  # production hash -> name, as this game has shown them
    queue: list = []  # steps in order, a finish waiting on its turn's purchases
    put = None  # an item set aside, not yet dropped: (item, turn, kept, began)
    bought: list = []  # (turn, item): what the capital bought, as verified
    verified = -1  # the last turn whose orders are all verified
    opened = False

    def settle(upto: int) -> None:
        """Every step in the queue up to the first finish whose turns'
        purchases are not all verified by turn `upto`."""
        while queue:
            step = queue[0]
            if step[0] == "dropped":
                steps.append([step[1], step[2], BUILD_DROPPED])
            else:
                _, first, last, name, made, idle, sure, turn = step
                if last > upto:
                    return
                paid = [item for at, item in bought if first <= at <= last]
                if name in [item for item, _ in made]:
                    if sure or name not in paid:
                        steps.append([name, turn])
                elif idle:
                    left = sorted((m for m in made if m[0] not in paid),
                                  key=lambda m: m[1])
                    if left:
                        steps.append([left[0][0], turn])
            queue.pop(0)

    def drop() -> None:
        """The item set aside is dropped: another gained production."""
        nonlocal put
        if put:
            queue.append(("dropped", put[0], put[1]))
            put = None

    for event in events:
        if not isinstance(event, dict):
            continue
        kind = event.get("kind")
        if kind == "tiles_done":
            if isinstance(event.get("width"), int):
                width = event["width"]
            continue
        if kind == "order_verified":
            if (event.get("order_kind") == "purchase"
                    and event.get("subject") == capital
                    and isinstance(event.get("turn"), int)):
                bought.append((event["turn"], event.get("verb")))
            continue
        if kind == "turn_verified":
            if isinstance(event.get("turn"), int):
                verified = max(verified, event["turn"])
                settle(verified)
                if len(steps) >= limit:
                    break
            continue
        if kind != "state":
            continue
        turn, cities, units = (
            event.get("turn"), event.get("cities"), event.get("units"))
        if (not isinstance(turn, int) or not isinstance(cities, list)
                or not isinstance(units, list)):
            continue
        if not opened:
            opened = True
            if turn != 1:
                return None
        # A log without `turn_verified`: two turns on, a turn's orders are in.
        settle(max(verified, turn - 2))
        if len(steps) >= limit:
            break
        ours = {unit["id"]: (unit.get("kind"), unit.get("x"), unit.get("y"))
                for unit in units if isinstance(unit, dict) and "id" in unit}
        cities = [city for city in cities if isinstance(city, dict)]
        if capital is None and cities:
            capital = next((city for city in cities if city.get("capital")),
                           cities[0]).get("id")
        now = next((city for city in cities if city.get("id") == capital), None)
        if capital is not None and now is None:
            break
        if now is not None:
            name = _producing(now)
            if name:
                names[now.get("producing_hash")] = name
        if now is not None and before is not None and turn >= before[0]:
            was = before[1]
            had, has = was.get("producing_hash"), now.get("producing_hash")
            item = (_producing(was) or names.get(had)) if had else None
            making = (_producing(now) or names.get(has)) if has else None
            spent = was.get("production_progress")
            held = _progress(now, item, making)
            again = (has == had and isinstance(spent, int)
                     and isinstance(held, int) and held < spent)
            if had and (not has or has != had or again):
                can = {entry.get("t") for entry in was.get("buildable") or []
                       if isinstance(entry, dict)}
                made = [(thing, 1) for thing in _standing(now) - _standing(was)]
                x, y = now.get("x"), now.get("y")
                for ident, (unit, ux, uy) in ours.items():
                    if ident in seen or not all(
                            isinstance(v, int) for v in (x, y, ux, uy)):
                        continue
                    across = abs(ux - x)
                    if width:
                        across = min(across, width - across)
                    if across <= BUILD_ORDER_REACH and abs(uy - y) <= BUILD_ORDER_REACH:
                        made.append((unit, 0 if (ux, uy) == (x, y) else 2))
                made = [m for m in made if m[0] in can]
                within = turn == before[0]
                one_turn = was.get("production_turns") == 1
                window = (before[0], before[0] if within else turn - 1)
                gone = (held is None or (isinstance(spent, int) and held < spent)
                        or (held == spent == 0 and one_turn))
                if isinstance(item, str) and item.startswith("PROJECT_"):
                    # A project leaves nothing standing: its progress going is all.
                    done, made = gone, [(item, 0)] if gone else []
                else:
                    done = item in [m[0] for m in made] and (not has or gone)
                if done:
                    drop()
                    queue.append(("finished", *window, item, made, not has,
                                  one_turn if within else
                                  (not has or again or one_turn), turn))
                    began = 0
                else:
                    if isinstance(item, str) and isinstance(held, int) and held > began:
                        put = (item, turn, held, began)
                    others = [m for m in made if m[0] != item]
                    if not has and others:
                        # Changed after the board, and the new item finished.
                        drop()
                        queue.append(("finished", *window, None, others, True,
                                      True, turn))
                    began = 0
            if has and has != had:
                # The capital took up another item, from what it held toward it.
                kept = _progress(was, making, item)
                if put and put[0] == making and kept == put[2]:
                    began, put = put[3], None  # back to it, nothing lost
                else:
                    began = kept if isinstance(kept, int) else 0
            if has and put and making != put[0]:
                gained = now.get("production_progress")
                prior = _progress(was, making, item)
                if isinstance(gained, int) and gained > (prior if isinstance(prior, int) else 0):
                    drop()
        seen.update(ours)
        if now is not None:
            before = (turn, now)
    settle(10 ** 9)
    return steps[:limit]


def build_order(events_path: Path) -> list | None:
    """The capital's build order of one run, for its summary (see
    `opening_builds`): `[[item, turn], ...]`, a dropped item
    `[item, turn, BUILD_DROPPED]`, None when the run's log does not hold the
    opening. The summary carries `build_order_reading` beside it."""
    return opening_builds(events_of(events_path))


def founding_reading(events) -> dict | None:
    """Our cities' founding turns, our pantheon and the religion we founded,
    as one run's `events` show them: `{"cities": [turn, ...], "pantheon":
    belief, "religion": {"turn", "religion", "founder", "follower"}}`.

    ⭐ THE CITIES DOWN AND THE FAITH CHOSEN, PER GAME (operator 2026-11-23:
    "i also want to see a 2nd city down vs win rate graph by lv default lv 8
    and 3rd city down turn win rate"; "a religion founded win rate and a no
    religion win rate ... a win rate for each pantheon belief and a win rate
    for each religion first belief"). Civ Analytics (`beta/civs_page.py`)
    reads it off every run's summary.

    `cities` is the turn of each city we founded, in order, from the
    harness's `found` lines (the capital's, turn 1, first in a game's first
    run); a city taken is not one founded. `pantheon` is the belief of the
    pantheon order the game verified. `religion` is what the game reported
    when our religion was founded (`religion_founded`: the turn, the religion,
    the founder belief and the follower belief chosen with it), or on a log
    from before that line the first verified `religion` order, whose verb
    names the follower belief and then the founder. Each is `None` when the
    run did not see it; `None` for a log with none of the three.
    """
    cities: list = []
    at: set = set()
    pantheon = religion = ordered = None
    us = None
    for event in events:
        if not isinstance(event, dict):
            continue
        kind = event.get("kind")
        if kind == "seat" and type(event.get("local_player")) is int:
            us = event["local_player"]
        elif kind == "found":
            turn, x, y = event.get("turn"), event.get("x"), event.get("y")
            if isinstance(turn, int) and (x, y) not in at:
                at.add((x, y))
                cities.append(turn)
        elif kind == "order_verified":
            verb = event.get("verb")
            if not isinstance(verb, str):
                continue
            if event.get("order_kind") == "pantheon" and pantheon is None:
                pantheon = verb
            elif event.get("order_kind") == "religion" and ordered is None:
                beliefs = verb.split(",")
                ordered = {"turn": event.get("turn"), "religion": None,
                           "founder": beliefs[1] if len(beliefs) > 1 else None,
                           "follower": beliefs[0]}
        elif kind == "religion_founded" and religion is None:
            if us is not None and type(event.get("player")) is int and event["player"] != us:
                continue
            religion = {key: event.get(key) for key in ("turn", "religion", "founder", "follower")}
    religion = religion or ordered
    if not cities and pantheon is None and religion is None:
        return None
    return {"cities": sorted(cities), "pantheon": pantheon, "religion": religion}


def founding_marks(events_path: Path) -> dict | None:
    """One run's cities, pantheon and religion, for its summary (see
    `founding_reading`)."""
    return founding_reading(events_of(events_path))


def policy_tech_reading(events) -> dict | None:
    """The policy cards we had slotted turn by turn, and the turn each tech
    was first ours, as one run's `events` show them: `{"first": turn,
    "last": turn, "techs": {tech: turn}, "policies": {card: [[from, to],
    ...]}, "offers": {card: [[from, to], ...]}}`.

    ⭐ THE POLICY CARDS AND THE TECHS, PER GAME (operator 2026-12-03: "add
    a graph to civ analytics on policy cards (maybe bucketed to every 5-10
    turns) by win rate descending. i want to see what policy cards help win
    rate the most"; "also, add a ranking of the techs in the tree most
    accelerate too. which were more consistently before the others in the
    tree. which were really gotten first?"). Civ Analytics
    (`beta/civs_page.py`) reads it off every run's summary.

    Both come off the `state` boards. `policies` is the cards in our slots:
    a card is in play on every turn one of that turn's boards shows it in
    a slot, so a card swapped out mid-turn counts on that turn too, and a
    card's turns are runs of turns with a board, `[from, to]` inclusive (a
    turn no board was written for does not break a run). `None` on a log
    whose boards never carried the slots. `techs` is each tech we had, at
    the first board that lists it: the opening board of the turn after it
    was researched (a civ's starting tech reads as the run's first turn).
    `first` and `last` are the turns of the run's first and last boards.
    `None` for a log with no board that lists our techs.

    ⭐ `offers` (2026-12-23) is the turns each card was ours to slot, off the
    boards' `available_policies`, in the same runs; `None` when no board said.
    Without it a card was read against every game still being played, and the
    late cards led because only games going well unlock them: of 19 cards
    clearly over par at Deity, one still was against the games that could
    have slotted it.
    """
    techs: dict = {}
    cards: dict = {}
    offers: dict = {}
    carded = offered = False

    def seen(runs_of: dict, names: list, turn: int, before: int | None) -> None:
        for name in names:
            if not isinstance(name, str):
                continue
            runs = runs_of.setdefault(name, [])
            if runs and runs[-1][1] >= turn:
                continue  # already counted this turn (or a reload replaying it)
            if runs and before is not None and runs[-1][1] >= before:
                runs[-1][1] = turn
            else:
                runs.append([turn, turn])

    first = last = None
    for event in events:
        if not isinstance(event, dict) or event.get("kind") != "state":
            continue
        turn = event.get("turn")
        if type(turn) is not int or not isinstance(event.get("techs"), list):
            continue
        before = last
        first = turn if first is None else min(first, turn)
        last = turn if last is None else max(last, turn)
        for tech in event["techs"]:
            if isinstance(tech, str) and tech not in techs:
                techs[tech] = turn
        if isinstance(event.get("policies"), list):
            carded = True
            seen(cards, event["policies"], turn, before)
        if isinstance(event.get("available_policies"), list):
            offered = True
            seen(offers, event["available_policies"], turn, before)
    if first is None:
        return None
    return {
        "first": first,
        "last": last,
        "techs": techs,
        "policies": {card: cards[card] for card in sorted(cards)} if carded else None,
        "offers": {card: offers[card] for card in sorted(offers)} if offered else None,
    }


def policy_tech_marks(events_path: Path) -> dict | None:
    """One run's policy cards and techs, for its summary (see
    `policy_tech_reading`)."""
    return policy_tech_reading(events_of(events_path))


def clock_margin_marks(events_path: Path) -> dict | None:
    """How far each victory lane was from winning when the run ended, and the
    rival's clock: `tools/clock_margin.py`, read over the shared parse."""
    try:
        import clock_margin
    except ImportError:  # pragma: no cover - a caller that imported us by path
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import clock_margin
    return clock_margin.clock_margin(events_of(events_path))


#: The ledger fields `progress_marks` fills, each read by the function it names.
PROGRESS_MARKS = (
    ("economy_marks", economy_marks),
    ("religion_marks", religion_marks),
    ("conquest_marks", conquest_marks),
)

#: What `progress_marks` reads for the run's summary alone. The ladder's row
#: has no column for these: the summary on the ledger branch is where the
#: site reads them (`build_order`: `beta/research_page.py`; `founding_marks`
#: and `first_invasion`: `beta/civs_page.py`). Beside a `build_order` the
#: summary carries `build_order_reading`, the way it was read
#: (`BUILD_ORDER_READING`): the site takes it only when that is the way the
#: reader reads now.
SUMMARY_MARKS = (
    ("build_order", build_order),
    ("founding_marks", founding_marks),
    ("first_invasion", first_invasion),
    # The cards in our slots turn by turn and the turn each tech was ours
    # (`beta/civs_page.py`'s charts of policy cards and techs).
    ("policy_tech_marks", policy_tech_marks),
    # The graded live metric: lane shortfall, turns short and margin
    # (`tools/clock_margin.py`; a reader calls `clock_margin.lane_margin`).
    ("clock_margin", clock_margin_marks),
    # What the seat had found of its rivals, and whether its own cities still
    # held its religion: the two readings a stalled religious lane turns on.
    ("reach_marks", reach_marks),
    # How aggressive the seat was: the wars it opened, its pillages, the
    # turns it held an army edge at peace and the unescorted civilians it
    # let pass (`beta/civs_page.py`'s chart of scouting and raids).
    ("raid_marks", raid_marks),
    # The wonders that pay Diplomatic Victory points: offered, started, built
    # (`beta/civs_page.py`'s chart of the Statue of Liberty).
    ("diplo_wonder_marks", diplo_wonder_marks),
    # What our cities' Production went to in each half of the first hundred
    # turns (`beta/civs_page.py`'s chart of what it buys).
    ("production_spent", production_spent),
    # What each rival was to us every twenty turns, and which attacked us
    # (`beta/rival_attacks.py`).
    ("rival_turns", rival_turns),
)


def _readings(readers, path: Path) -> dict:
    """What each of `readers` finds in `path`.

    Every path that writes a summary comes through here, and a parser surprise
    would otherwise cost the game its ledger row: a reader that fails costs its
    own field only.
    """
    found = {}
    for field, read in readers:
        try:
            reading = read(path)
        except Exception as error:  # noqa: BLE001 - evidence must never cost the row
            print(f"{field} unavailable: {error}", file=sys.stderr, flush=True)
            continue
        if reading:
            found[field] = reading
    return found


def progress_marks(events_path: Path) -> dict:
    """The three progress readings of one run, for its summary and ledger row,
    and with them what the summary alone carries (`SUMMARY_MARKS`).

    A reading that cannot be taken is left out (`_readings`).
    """
    marks = _readings(PROGRESS_MARKS + SUMMARY_MARKS, events_path)
    if "build_order" in marks:
        marks["build_order_reading"] = BUILD_ORDER_READING
    return marks


#: The clocks a deep game is read by, each absent from a run too short or too
#: old to show it, so an old run reads as silence and not as zeros.
GAME_MARKS = (
    # The research gap at t100 and t150: our completed techs against the best
    # rival's.
    ("tech_marks", tech_marks),
    # The leading rival's share of the culture victory and the staycationer bar
    # we set against it. The Emperor record's rival victories are majority
    # culture and land ~30 turns earlier than the science ones.
    ("culture_marks", culture_marks),
    # The first Spaceport turn, launches completed of four, and the turn of the
    # latest one. Emperor games that reach t200 get 1–3 launches in before a
    # rival wins at t213–228.
    ("launch_marks", launch_marks),
    # Whether we got the space race's Great People, and the bank we held when
    # each came on offer.
    ("space_person_marks", space_person_marks),
)


def game_marks(events_path: Path) -> dict:
    """How the game stood on every clock it is graded on, for a run however it ended."""
    return {**_readings(GAME_MARKS, events_path), **progress_marks(events_path)}


def run_facts(run_dir: Path) -> dict:
    """What a run's own logs say of it, by summary field.

    Read from this run's files so that the numbers describe the run being
    recorded, not a tool's later reading of it.
    """
    events, updates = run_dir / "events.jsonl", run_dir / "runtime_updates.jsonl"
    facts = _readings((
        # How much of what CIVVIS said the engine actually did, in all and per
        # order kind with each kind's refusal reasons. `check --min-applied`
        # and `live_actuation.py` floor these.
        ("order_accounting", orders_ledger),
        ("orders", orders_by_kind),
        # Who drove unit movement: old runs with host-selected routes stay
        # distinguishable.
        ("seat_autonomy", seat_autonomy),
        # Our own score doubling means nothing while the best rival holds a
        # four-hundred-point lead at the cap.
        ("standing", final_standing),
        # Deal sessions asked and answered, deals closed, and what the peace
        # offers got.
        ("deals", deal_totals),
        # Kills, losses, damage both ways, and the cities that changed hands.
        ("combat", combat_totals),
        # The Eureka and Inspiration share of what was researched.
        ("boosts", boost_totals),
    ), events)
    facts.update(facts.pop("order_accounting", {}))
    if "standing" in facts:
        facts["rival_best"] = facts.pop("standing")[1]
    facts.update(game_marks(events))
    # Which code decided this run: the brain's start row plus every mid-game
    # handoff. On the ledger, so "was the verification game testing the latest
    # code" is a column, not a log excavation.
    facts.update(_readings((("decider_revisions", decider_revisions),
                            ("decider_binaries", decider_binaries)), updates))
    # And which genome. `why.log` never reaches the ledger branch, so without
    # `genome_treatments` the pulled cache can only say what was ASKED, never
    # what PLAYED -- and a stale binary plays a shorter list. `treatments` is
    # what the ledger left on plus any forced row, `ledger_withheld` what it
    # held off.
    facts.update(_readings((("genome", decider_genome),), run_dir / "why.log"))
    if "genome" in facts:
        genome = facts["genome"]
        facts["genome_treatments"] = {
            key: genome.pop(key, None)
            for key in ("treatments", "production_on", "ledger_withheld", "forced")}
    return facts


def open_events(events_path: Path):
    """Text handle over `events.jsonl`, or its gzipped copy off the ledger branch."""
    if events_path.suffix == ".gz":
        import gzip
        return gzip.open(events_path, "rt")
    return events_path.open()


#: The one parse `events_of` keeps: (file identity, values, no replacement characters).
_EVENTS_PARSED: tuple | None = None


def _event_cache_key(path: Path) -> tuple:
    stat = path.stat()
    return (str(path.resolve()), stat.st_dev, stat.st_ino, stat.st_size, stat.st_mtime_ns, stat.st_ctime_ns)


def _cached_observation_rows(path: Path | None) -> list[dict] | None:
    """Borrow matching already-decoded observations without warming a cold cache."""
    cached = _EVENTS_PARSED
    if path is None or cached is None or not cached[2]:
        return None
    try:
        if cached[0] != _event_cache_key(path):
            return None
    except OSError:
        return None  # let the original streaming reader handle the file
    # The three observation readers used the dict-only streaming view, not
    # the broader set of JSON values in `events_of`.
    return [row for row in cached[1] if isinstance(row, dict)]


def events_of(events_path: Path) -> list:
    """Every JSON value in a run's `events.jsonl` (or its gzipped copy), in
    order, parsed once per file version and shared by every scan below.

    ★ ONE PARSE, NOT ELEVEN. The run summary asks eleven questions of the
    same file -- deals, orders, combat, boosts, the tech/culture/launch marks
    -- and each one decoded every line of it again: 0.25-0.5 s apiece on a
    58 MB late-game log (G64, civvis-20261004T153748Z), 4.4 s between Civ
    exiting and `summary.json` while the next game waits to launch. The
    cache is keyed on the file version, so an appended or replaced log is
    read afresh, and it holds a single file, so a sweep over the whole ledger
    never keeps more than one run in memory (281 MB for that log).

    The values are exactly what each scan's own loop parsed: a line that is
    blank or not JSON is skipped (the game can die mid-write), and a JSON
    value that is not an object is kept, for the scans that check. Decoding
    tolerates a bad byte the way `seat_autonomy` always did, rather than
    letting one torn character abort every other question. The scans only
    read these values; none may mutate them.
    """
    global _EVENTS_PARSED
    key = _event_cache_key(events_path)
    if _EVENTS_PARSED is not None and _EVENTS_PARSED[0] == key:
        return _EVENTS_PARSED[1]
    values = []
    safe_to_share = True
    if events_path.suffix == ".gz":
        import gzip
        handle = gzip.open(events_path, "rt", encoding="utf-8", errors="replace")
    else:
        handle = events_path.open(encoding="utf-8", errors="replace")
    with handle:
        for line in handle:
            # These callers tolerate decoding replacements. The separate
            # streaming readers used by the ledger do not. Never substitute
            # the tolerant parse when it could have changed the input text.
            if safe_to_share and "\ufffd" in line:
                safe_to_share = False
            try:
                values.append(json.loads(line))
            except ValueError:
                continue
    _EVENTS_PARSED = (key, values, safe_to_share)
    return values


#: Where refusals land when the run's mod predates `refused_by` on the
#: `orders` event: the count is on the ledger, the kind is not.
UNATTRIBUTED = "unattributed"

#: Where a postcondition verdict lands when an older control mod omitted the
#: original order kind.  Keep this distinct from ``UNATTRIBUTED`` above: an
#: old ``orders`` event can lack per-kind *refusal* data while still carrying
#: a fully useful per-kind postcondition verdict, and vice versa.
POSTCONDITION_UNATTRIBUTED = "unattributed_postcondition"


def orders_by_kind(events_path: Path) -> dict | None:
    """Actuation per order kind, summed from the run's own `orders` events:
    ``{kind: {"seen": n, "applied": n, "refused": {reason: n}}}``, with a
    ``"*"`` row for the whole run.

    `orders_totals` answers "how much of what CIVVIS said did the engine do";
    this answers WHICH kind is being refused and WHY, so that a refusal
    reason above a few percent of its kind is a row a tool can floor
    (`tools/live_actuation.py check`) instead of an excavation. The mod emits
    `by` (applied per kind) and `refusals` (count per reason) and, since
    this landed, `seen_by` and `refused_by` (reason per kind). Events from an
    older mod carry no per-kind seen count: their kinds read `seen == applied`
    and every refusal sits under `UNATTRIBUTED`, so a rate computed from them
    is a floor for the named kinds, not a measurement.

    `produce_next` is a lease the control channel accepts before the host
    acts; the mod keeps it out of `applied`/`seen` but counts it in `by`, so
    its row here is accepted leases + refusals. Tolerant of a truncated tail.
    `None` when the run wrote no `orders` event.
    """
    if not events_path.is_file():
        return None
    kinds: dict[str, dict] = {}

    def row(kind: str) -> dict:
        return kinds.setdefault(kind, {"seen": 0, "applied": 0, "refused": {}})

    counted = False
    for event in events_of(events_path):
        if event.get("kind") != "orders" or event.get("ctx") != "agent":
            continue
        counted = True
        total = row("*")
        total["seen"] += int(event.get("seen") or 0)
        total["applied"] += int(event.get("applied") or 0)
        by = event.get("by") if isinstance(event.get("by"), dict) else {}
        seen_by = event.get("seen_by")
        refused_by = event.get("refused_by")
        for kind, n in by.items():
            row(str(kind))["applied"] += int(n or 0)
        if isinstance(seen_by, dict):
            for kind, n in seen_by.items():
                row(str(kind))["seen"] += int(n or 0)
        else:
            for kind, n in by.items():
                row(str(kind))["seen"] += int(n or 0)
        refusals = event.get("refusals")
        if isinstance(refusals, dict):
            for reason, n in refusals.items():
                reasons = total["refused"]
                reasons[str(reason)] = reasons.get(str(reason), 0) + int(n or 0)
        if isinstance(refused_by, dict):
            for kind, per_kind in refused_by.items():
                if not isinstance(per_kind, dict):
                    continue
                reasons = row(str(kind))["refused"]
                for reason, n in per_kind.items():
                    reasons[str(reason)] = reasons.get(str(reason), 0) + int(n or 0)
        elif isinstance(refusals, dict):
            orphan = row(UNATTRIBUTED)
            for reason, n in refusals.items():
                orphan["seen"] += int(n or 0)
                orphan["refused"][str(reason)] = (
                    orphan["refused"].get(str(reason), 0) + int(n or 0))
    return kinds if counted else None


def postconditions_by_kind(events_path: Path) -> dict | None:
    """Postcondition outcomes per order kind from a live event stream.

    ``orders_by_kind`` deliberately answers a narrower question: which
    requests the Lua actuator accepted or refused.  An accepted request is not
    proof that Civilization VI changed state.  The decider checks the next
    exported frame and the control mod writes those results as
    ``order_verified`` and ``order_failed`` events, each with ``order_kind``
    and, for failures, a named reason.  This function makes that receiving-side
    evidence reusable by operational tools without pretending that it is a
    host-return-code rate.

    It returns ``{kind: {verified, failed, reasons}}`` with a ``"*"`` total
    row.  A legacy verdict without a usable ``order_kind`` is retained under
    :data:`POSTCONDITION_UNATTRIBUTED`; callers must not manufacture a
    per-kind floor from it.  ``turn_verified`` is intentionally not used here:
    its tally includes unverifiable orders but cannot associate them with a
    kind.  Tolerant of a truncated tail line and gzip-compressed ledger runs.
    """
    if not events_path.is_file():
        return None
    kinds: dict[str, dict] = {}

    def row(kind: str) -> dict:
        return kinds.setdefault(kind, {"verified": 0, "failed": 0, "reasons": {}})

    counted = False
    for event in events_of(events_path):
        if not isinstance(event, dict):
            continue
        event_kind = event.get("kind")
        if event_kind not in ("order_verified", "order_failed"):
            continue
        counted = True
        order_kind = event.get("order_kind")
        if not isinstance(order_kind, str) or not order_kind or order_kind == "*":
            order_kind = POSTCONDITION_UNATTRIBUTED
        rows = [row("*"), row(order_kind)]
        for target in rows:
            if event_kind == "order_verified":
                target["verified"] += 1
                continue
            target["failed"] += 1
            reason = event.get("reason")
            if not isinstance(reason, str) or not reason:
                reason = "unknown"
            target["reasons"][reason] = target["reasons"].get(reason, 0) + 1
    return kinds if counted else None


DEAL_KINDS = ("deal_session", "deal_closed", "deal_declined", "deal_expired",
              "peace_response", "deal_sessions_stood_down")


def deal_totals(events_path: Path) -> dict | None:
    """What the deal lane did this run, summed from its own ledger events.

    Over 42 runs the lane sent 636 asks and 253 peace proposals and no
    answer ever came back — and nothing in the summary said so; the zero
    lived in `events.jsonl` until somebody wrote a throwaway script over it
    (#2415, #2421). Since #2421 every deal is asked inside a `MAKE_DEAL`
    session and every step writes a `deal_session` event; this puts the
    count on the ledger, so "does Civilization VI answer inside the
    session" is a column on the very next run rather than an excavation.
    `None` when the run wrote no deal event at all; tolerant of a truncated
    tail line.
    """
    if not events_path.is_file():
        return None
    totals = {"sessions_opened": 0, "sessions_answered": 0,
              "sessions_unanswered": 0, "stood_down": False,
              "closed": 0, "declined": 0, "expired": 0,
              "peace_accepted": 0, "peace_refused": 0}
    seen = False
    for event in events_of(events_path):
        kind = event.get("kind")
        if kind not in DEAL_KINDS:
            continue
        seen = True
        if kind == "deal_session":
            phase = event.get("phase")
            if phase == "opening":
                totals["sessions_opened"] += 1
            elif phase == "answered":
                totals["sessions_answered"] += 1
            elif phase == "unanswered":
                totals["sessions_unanswered"] += 1
        elif kind == "deal_closed":
            totals["closed"] += 1
        elif kind == "deal_declined":
            totals["declined"] += 1
        elif kind == "deal_expired":
            totals["expired"] += 1
        elif kind == "peace_response":
            if event.get("accepted") is True:
                totals["peace_accepted"] += 1
            else:
                totals["peace_refused"] += 1
        elif kind == "deal_sessions_stood_down":
            totals["stood_down"] = True
    return totals if seen else None


def final_standing(events_path: Path) -> tuple[int, int] | None:
    """(our score, best rival score) from the last agent turn that saw both.

    The outcome event's `score` is the LOCAL seat's score at the victory
    moment — reading it as the winner's margin made a 469-point gap look
    like a two-point near miss (2026-08-16). The mirror's per-turn
    `rival_best` is the honest comparison, so the ledger carries it.
    """
    if not events_path.is_file():
        return None
    last = None
    for event in events_of(events_path):
        if (event.get("kind") == "turn" and event.get("ctx") == "agent"
                and event.get("rival_best") is not None
                and event.get("score") is not None):
            last = (int(event["score"]), int(event["rival_best"]))
    return last


def decider_revisions(updates_path: Path) -> list[str] | None:
    """Ordered, consecutive-deduplicated revisions that decided this run.

    The brain writes a `start` row when it opens and a `handoff` row each time
    it re-execs onto a newer origin/main mid-game, so the file is the run's
    whole code history. None when the file is absent (an older brain, or a
    stock-mode run): absence must stay distinct from an empty history.
    """
    if not updates_path.is_file():
        return None
    revisions: list[str] = []
    with updates_path.open() as handle:
        for line in handle:
            try:
                event = json.loads(line)
            except json.JSONDecodeError:
                continue
            if event.get("kind") != "runtime_update":
                continue
            if event.get("status") not in ("start", "handoff"):
                continue
            revision = event.get("to_revision")
            if revision and (not revisions or revisions[-1] != revision):
                revisions.append(revision)
    return revisions or None


def decider_binaries(updates_path: Path) -> list[dict] | None:
    """Ordered identities of the executable images that decided this run.

    ``decider_revisions`` is not enough when a brain is handed an executable
    from another checkout: the bridge can report its own revision while the
    binary came from a different branch, and two builds of one revision can
    still differ.  The runtime rows carry the executable's source revision and
    SHA-256.  Paths are intentionally omitted because they are machine-local.
    Older rows remain readable and simply carry whichever identity fields they
    recorded.
    """
    if not updates_path.is_file():
        return None
    binaries: list[dict] = []
    with updates_path.open() as handle:
        for line in handle:
            try:
                event = json.loads(line)
            except json.JSONDecodeError:
                continue
            if (event.get("kind") != "runtime_update"
                    or event.get("status") not in ("start", "handoff")):
                continue
            record = {
                "revision": event.get("to_revision"),
            }
            for field in ("source", "binary_revision", "binary_source",
                          "binary_sha256"):
                value = event.get(field)
                if value is not None:
                    record[field] = value
            # A handoff is followed by a fresh start. They describe the same
            # image, so the ledger should show one identity rather than count
            # the re-exec as a second decider.
            identity = tuple(record.get(field) for field in (
                "revision", "binary_revision", "binary_source",
                "binary_sha256",
            ))
            if binaries:
                previous = tuple(binaries[-1].get(field) for field in (
                    "revision", "binary_revision", "binary_source",
                    "binary_sha256",
                ))
                if identity == previous:
                    continue
            binaries.append(record)
    return binaries or None


def decider_genome(why_log: Path) -> dict | None:
    """The genome the decider actually played, from its own first record.

    ★★★★ WHAT WAS ASKED FOR IS NOT WHAT WAS PLAYED. Before the live-selector
    compatibility repair, `civvis_orders --strategy NAME` accepted only the
    league snapshot's internal name (`g56-48`), while the supervisor passed
    its display name (`WildCard9`). The resolver printed "[genome] no strategy
    'WildCard9'", fell back to stock, and thirty-five ladder rows carried
    `strategy=WildCard9` while every one played `AdvancedAi::new`. New deciders
    accept a unique display label but still report the immutable internal name.
    The decider writes that machine-readable `{"kind":"genome", ...}` line at
    the top of `why.log`; this reads it so the ledger says which genome played,
    not merely which selector was typed. None when the run has no `why.log` or
    the record is missing (an older decider): absence stays distinct from
    "stock".
    """
    if not why_log.is_file():
        return None
    try:
        with why_log.open() as handle:
            for _ in range(20):
                line = handle.readline()
                if not line:
                    break
                line = line.strip()
                if not line.startswith("{"):
                    continue
                try:
                    record = json.loads(line)
                except json.JSONDecodeError:
                    continue
                if record.get("kind") != "genome":
                    continue
                return {
                    "strategy": record.get("strategy"),
                    "source": record.get("source"),
                    "lane": record.get("lane"),
                    "civ": record.get("civ"),
                    "strength_bound": record.get("strength_bound"),
                    # The played treatment lists (`civvis_orders.rs`, the
                    # `genome` line): what the ledger left on plus any forced
                    # row, the separate production flags, what the ledger
                    # held off and what `--with` restored. None when the
                    # decider predates a list.
                    "treatments": record.get("treatments"),
                    "production_on": record.get("production_on"),
                    "ledger_withheld": record.get("ledger_withheld"),
                    "forced": record.get("forced"),
                }
    except OSError:
        return None
    return None


def runtime_heartbeat_problem(heartbeat: Path, max_minutes: float,
                              now: datetime | None = None) -> str | None:
    """Why the origin/main watcher is not provably alive, or None.

    The watcher writes its heartbeat every refresh cycle, success or failure.
    A machine that has never run the live loop has no cache directory and is
    nobody's problem; a cache directory with a missing, stale, or erroring
    heartbeat means the verification game may be silently playing old code —
    the exact silence this check exists to make loud.

    A heartbeat that says ``"refresh": "disabled"`` is the one deliberate
    silence: the live loop launched with ``--github-refresh-seconds 0`` and
    stamped it, so no age can accrue meaning — the binary's freshness is the
    supervisor's per-cycle checkout's contract instead. Before the stamp
    existed this check alarmed on the last enabled run's frozen file forever
    (from 2026-08-19), and an alarm that always fires catches nothing.
    """
    if not heartbeat.parent.is_dir():
        return None
    if not heartbeat.is_file():
        return (f"the live-runtime watcher has no heartbeat at {heartbeat} "
                f"(cache exists; the brain's updater is not running)")
    try:
        beat = json.loads(heartbeat.read_text())
    except (OSError, json.JSONDecodeError) as exc:
        return f"unreadable runtime heartbeat {heartbeat}: {exc}"
    if beat.get("refresh") == "disabled":
        error = (beat.get("last_error") or "").strip()
        if error:
            return f"runtime refresh is failing: {error[:200]}"
        return None
    now = now or datetime.now(timezone.utc)
    stamp = beat.get("utc")
    try:
        age = (now - datetime.strptime(stamp, "%Y-%m-%dT%H:%M:%SZ")
               .replace(tzinfo=timezone.utc)).total_seconds() / 60
    except (TypeError, ValueError):
        return f"runtime heartbeat carries no readable utc: {stamp!r}"
    if age > max_minutes:
        return (f"runtime heartbeat is {age:.0f} min old (limit "
                f"{max_minutes:g}) — the game may be playing old code")
    error = (beat.get("last_error") or "").strip()
    if error:
        return f"runtime refresh is failing: {error[:200]}"
    return None


RUNTIME_HEARTBEAT_DEFAULT = (Path.home() / ".cache" / "civvis"
                             / "live-game-runtime" / "heartbeat.json")


def applied_pct(summary: dict) -> float | None:
    """Bridge health as one number: applied orders over issued, in percent.

    `orders_applied` is the verified count on a run that carries verdicts
    (`orders_ledger`), so this is the RECEIVING side's rate; `reported_pct`
    is the host's separate return-code rate over what its poll counted.
    """
    seen = summary.get("orders_seen")
    applied = summary.get("orders_applied") or 0
    if not seen or not 0 <= applied <= seen:
        return None
    return round(100.0 * applied / seen, 1)


def reported_pct(summary: dict) -> float | None:
    """The mod's return-code rate, over its own opening-poll count."""
    seen = summary.get("orders_reported_seen", summary.get("orders_seen"))
    reported = summary.get("orders_reported")
    if not seen or reported is None or not 0 <= reported <= seen:
        return None
    return round(100.0 * reported / seen, 1)


def with_bridge_health(summary: dict, summary_path: Path) -> dict:
    """Read missing or mixed-scope order totals from the raw run journal.

    A summary carrying the separate host denominator was already measured
    with matched scopes. Keep a legacy summary's own numbers when the journal
    has no exact verdict denominators, or is unavailable. Enrich the in-memory
    copy only; do not rewrite raw summaries or historical outcomes.
    """
    if "orders_reported_seen" in summary and summary.get("orders_reported") is not None:
        return summary
    from civ6_race_audit import event_path
    evidence = event_path(Path(summary_path).parent)
    ledger = orders_ledger(evidence) if evidence is not None else None
    if ledger is None:
        return summary
    if ledger["orders_verified_issued_turns"] or not summary.get("orders_seen"):
        return {**summary, **ledger}
    if summary.get("orders_reported") is not None:
        return summary
    return {
        **summary,
        "orders_reported": ledger["orders_reported"],
        "orders_reported_seen": ledger["orders_reported_seen"],
        "orders_unverified_turns": ledger["orders_unverified_turns"],
    }


def with_air_supply(summary: dict, summary_path: Path, *, rows: list[dict] | None = None) -> dict:
    """Fill absent native supply observations without rewriting raw records."""
    from civ6_air_supply import air_supply_totals
    from civ6_race_audit import event_path
    enriched = dict(summary)
    if "air_supply" not in summary:
        evidence = event_path(Path(summary_path).parent)
        if evidence is not None:
            enriched["air_supply"] = air_supply_totals(evidence, rows=rows)
    return enriched


def with_conquest(summary: dict, summary_path: Path, *, rows: list[dict] | None = None) -> dict:
    """Preserve native ownership milestones on live and backfilled rows."""
    from civ6_conquest import conquest_totals, recovered_conquest
    from civ6_race_audit import event_path
    directory = Path(summary_path).parent
    enriched = dict(summary)
    if "conquest" not in summary:
        evidence = event_path(directory)
        if evidence is not None:
            enriched["conquest"] = conquest_totals(evidence, rows=rows)
    if "game_conquest" not in summary:
        recovered = recovered_conquest(directory)
        if recovered is not None:
            enriched["game_conquest"] = recovered
            # Keep ancestry with a published derived result as well as in the
            # local sidecar. Remote readers can retain it after raw-run pruning.
            try:
                enriched["recovery_chain"] = json.loads(
                    (directory / "recovery-chain.json").read_text())
            except (OSError, ValueError):
                pass
    return enriched


def trailing_unmeasured(attempts: list) -> int:
    """How many of the newest attempts carry no bridge-health rate.

    Counted from the end in recorded order rather than filtered, because the
    question is "has the instrument gone dark", not "how many rows lack it" —
    the ledger legitimately holds hundreds of older rows from before the rate
    was recorded at all, and a total would report those forever.
    """
    dark = 0
    for attempt in reversed(attempts):
        # ⚠⚠ A KILLED RUN IS EVIDENCE OF NEITHER. `civ6_play.partial_summary`
        # records a run stopped by a signal — the wedge watchdog's INT or the
        # supervisor's TERM — and such a run never reaches the point where the
        # rate is written. Counting it would let a spell of parked cores raise
        # "the instrument has gone dark" while the instrument is fine, which is
        # the dominant way a run ends; breaking on it would let one hide a real
        # outage. It is skipped, so this still reads the newest runs that
        # actually finished.
        if attempt.get("partial"):
            continue
        if attempt.get("applied_pct") is not None:
            break
        dark += 1
    return dark


def victory_type(summary: dict) -> str | None:
    """The name of the victory this run ended on, from the HOST'S OWN table.

    ⚠⚠ THE LADDER RECORDED AN UNTRANSLATED INTEGER AND SAID SO ON PURPOSE.
    `docs/CIV6_LADDER.md` refuses guessed names for `TeamVictory`'s type index —
    rightly, because a guessed literal is how an unfireable type name hides. But
    the refusal was written when the only alternative to a guess was silence,
    and it has not been true since the agent mod began exporting
    `GameInfo.Victories()` as `seat.victory_types`: the run carries the index
    and the table the index comes from, in the same record.

    This is that join, and it is not a guess in either direction. A run whose
    seat event predates the export, or whose game never emitted a terminal
    event, still answers `None` and still renders as the raw index alone.

    It matters now because the milestones are stated per victory type — a
    Science win and a Culture win are different claims, and a ladder that
    reports `5` can substantiate neither.
    """
    outcome = summary.get("outcome") or {}
    index = outcome.get("victory")
    if index is None:
        return None
    rows = ((summary.get("seat") or {}).get("victory_types")) or []
    for row in rows:
        if isinstance(row, dict) and row.get("index") == index:
            name = row.get("type")
            return str(name) if name else None
    return None


def entry_from(summary: dict) -> dict:
    return {
        # Preserve the observations and full treatment identity after raw run
        # pruning. A continuation's race remains explicitly segment-scoped.
        **{key: summary[key] for key in ("race", "boosts", "game_id", "seat",
                                       "genome_treatments", "max_turns",
                                       "seed_probe", "seed_request", "recovery_chain") if key in summary},
        # How long the run took end to end, by the harness's own clock
        # (`civ6_play.RUN_CLOCK`): absent from every run before the clock.
        **{key: summary[key] for key in ("started_utc", "timing") if summary.get(key)},
        # WHICH OPPONENT: the AI mods the rivals played with (`civ6_play
        # --rival-mods`, Real Strategy for T12). Only on a row that had one, so
        # every stock-AI row stays as it was.
        **({"rival_mods": summary["rival_mods"]} if summary.get("rival_mods") else {}),
        "tag": summary.get("tag"),
        "utc": summary.get("finished_utc") or datetime.now(timezone.utc)
            .strftime("%Y-%m-%dT%H:%M:%SZ"),
        "difficulty": summary.get("difficulty"),
        "configured": bool(summary.get("configured")),
        "won": is_win(summary),
        # ⚠⚠ AND WHETHER WE LOST, which is a different question from not
        # winning. `won` keeps its meaning exactly — a victory event naming our
        # team — and this column carries the other terminal ending, so a stall
        # and an elimination stop being the same row. See `is_defeat`.
        "defeat": is_defeat(summary),
        "victory": (summary.get("outcome") or {}).get("victory"),
        # Kept BESIDE the index, never instead of it. The index is what the
        # event reported and stays the primary key; the name is the host's
        # gloss on it, and rows recorded before the export have none.
        "victory_type": victory_type(summary),
        # And what the run ASKED the agent to play for, which is a different
        # question from what it ended on. Rows recorded before #1871 have none;
        # rows recorded after it can differ from each other, and a ledger that
        # cannot separate the lanes cannot say which one wins.
        "victory_target": summary.get("victory_target"),
        # ⚠⚠ WHICH GAME THIS ROW WAS PLAYED IN, which the record could not say.
        #
        # `civ6_play.py` verifies both of these from inside the running game and
        # refuses a run that does not match — a wrong-modes or wrong-ruleset run
        # is recorded as a refusal rather than a result. None of that reached
        # here: 307 rows carried neither field, so the published record asserted
        # that every row was the same game and held no evidence of it.
        #
        # It matters because a mode PERSISTS: `GameConfiguration.SetToDefaults()`
        # does not clear one, and GAMEMODE_HEROES was found true on a live run
        # that had been playing with twelve hero units while every log said plain
        # Gathering Storm. The ruleset is the same axis one level up — CIVVIS
        # models Gathering Storm and nothing else, and the compiled gameplay
        # cache on the development machine was found to be a Vanilla database.
        #
        # Recorded as what the GAME reported, not what the command line asked
        # for; the two disagreeing is the whole thing worth catching.
        "ruleset": summary.get("ruleset"),
        "modes": summary.get("modes"),
        "turns": summary.get("last_turn"),
        "score": summary.get("last_score"),
        "map_size": summary.get("map_size"),
        "speed": summary.get("speed"),
        "reason": summary.get("reason"),
        # ⚠ `civ6_play.partial_summary` marks a run STOPPED by a signal — the
        # wedge watchdog's INT or the supervisor's TERM. The flag exists so a
        # consumer can tell such a row from one whose game finished, and it has
        # to survive onto the ledger row to do that: `reason` alone is a free
        # string, and the ladder's own rule is that an attempt which did not
        # finish is neither a loss nor a measurement.
        "partial": summary.get("partial"),
        # Historical score-cutoff verdicts remain verbatim so past rows stay
        # auditable. New verification games never create one: score gaps are
        # retained as evidence and played through to an in-game outcome.
        "abandoned": summary.get("abandoned"),
        # ⭐ WHO DROVE THE UNITS. `applied_pct` below says how much of what
        # CIVVIS asked for the engine did; this says how much of the seat
        # CIVVIS asked about at all. See `seat_autonomy`: current mods hold
        # every unmentioned unit, while the field still exposes a historic run
        # whose host selected movement.
        "seat_autonomy": summary.get("seat_autonomy"),
        "civvis_unit_share": (summary.get("seat_autonomy") or {}).get(
            "civvis_unit_share"),
        "applied_pct": applied_pct(summary),
        # The return codes' rate beside the verified one; see `orders_ledger`.
        "reported_pct": reported_pct(summary),
        "revisions": summary.get("decider_revisions"),
        "decider_binaries": summary.get("decider_binaries"),
        # Which genome the decider actually played (see `decider_genome`) and
        # the name the launcher asked for. `genome.strategy == "stock"` beside a
        # `strategy_requested` that names a league entrant is the resolver's
        # silent fallback, and it is on the row so it can be seen.
        "genome": summary.get("genome"),
        "strategy_requested": summary.get("strategy_requested"),
        # Which arm played this row: the live treatments withheld from the
        # decider, or [] for the full shipped bundle. Rows recorded before the
        # launchers could withhold anything carry None — unknown, which is not
        # the same claim as "nothing was withheld".
        "withheld": summary.get("withheld"),
        # And which genes the arm SEATED — a held-off opt-in a `--with` run
        # added. `withheld` has always been on the row and `forced` never was,
        # so the two halves of an arm's identity were kept apart; a row that
        # names neither is the shipped genome.
        "forced": summary.get("forced"),
        "mod_arms": summary.get("mod_arms"),
        # ⭐ HOW THE ARMY FOUGHT. The ladder has carried `applied_pct` since
        # the bridge existed and nothing about the fighting, so the seat's
        # exchange ratio has only ever been readable by opening
        # `HallofFame.sqlite` by hand. See `combat_totals`; `None` on a run
        # whose mod predates the tactical ledger.
        "combat": summary.get("combat"),
        # Ownership observations distinguish major capitals from minor cities.
        "conquest": summary.get("conquest"),
        "game_conquest": summary.get("game_conquest"),
        # Observed airfield, Aluminum and Bomber milestones, including upgrades.
        "air_supply": summary.get("air_supply"),
        # The opening tempo (`civ6_play.OPENING_TEMPO_TURN`). Over the 35
        # completed runs of 2026-08-16/17 these were the strongest correlates
        # the live ladder has produced: cities at t60 r=+0.69 with final lead,
        # second-city founding turn r=-0.49, with total city count EQUAL
        # between the groups. Carried per row so a tempo regression is visible
        # without reconstructing it from events.jsonl.
        "city_two_turn": summary.get("city_two_turn"),
        "cities_at_60": summary.get("cities_at_60"),
        # ⭐ CITY DEVELOPMENT: raw totals over our cities from the last state
        # frame, plus the city count that frame saw. `gene_screen` records the
        # same pair per seat, and both sides count the city centre as a
        # district, so the ledger can divide each by cities and compare.
        # None on a run whose mod predates the export.
        "districts": summary.get("districts"),
        "buildings": summary.get("buildings"),
        "developed_cities": summary.get("developed_cities"),
        "rival_best": summary.get("rival_best"),
        # ⚠ HOW MANY RIVALS THE ROW'S OTHER NUMBERS COULD SEE. The control mod
        # seats `rivals` only from majors this seat has MET
        # (`CivvisControlAgent.lua:7097-7099`), so `rival_best`,
        # `rival_techs_at_*` and `rival_culture_at_*` are all readings of a
        # partial field -- the abandon rule was measured taking the median run's
        # 3 of 5 at t150, with one run seeing 1. The climb has written `met` on
        # the summary since the beginning and no column carried it, so the size
        # of the field a row saw could only be recovered from events.jsonl. A
        # quiet rival number beside a low `met` is not evidence of a quiet race.
        "met": summary.get("met"),
        "lead": (summary["last_score"] - summary["rival_best"]
                 if summary.get("last_score") is not None
                 and summary.get("rival_best") is not None else None),
        # ⭐ THE RESEARCH GAP, PER GAME: `techs_at_100`, `rival_techs_at_100`,
        # `techs_at_150`, `rival_techs_at_150`. The score lead above is the
        # symptom; this is the cause the deep-game reviews kept finding (12–33
        # techs behind the leader), on the row so a screen can read it without
        # reopening events.jsonl. See `tech_marks`; None on a run that never
        # reached the mark or whose mod predates the state export.
        **tech_mark_columns(summary),
        # ⭐ THE CULTURE CLOCK, PER GAME: `rival_culture_at_100`,
        # `domestic_tourists_at_100` and the same pair at 150. The Emperor
        # record's rival victories are majority culture and they arrive ~30
        # turns before the science ones, so this is the clock that usually runs
        # out first. See `culture_marks`.
        **culture_mark_columns(summary),
        # ⭐ THE SPACE RACE, PER GAME: `spaceport_turn`, `launches_completed`,
        # `last_launch_turn`, read to the LAST board rather than a fixed mark.
        # Emperor games that reach t200 lay a Spaceport and complete 1–3 of the
        # four launches before a rival wins at t213–228; this is how far the
        # seat got. See `launch_marks`.
        **launch_mark_columns(summary),
        # ⭐ PROGRESS EVERY GAME PRODUCES: the economy against the best rival at
        # t50-t150, the religious race and what we have conquered. Nested, as
        # `combat` is: flat they would be some forty columns. `None` on a run
        # that predates them. See `progress_marks`.
        **{field: summary.get(field) for field, _ in PROGRESS_MARKS},
    }


def claim_rung(state: dict, entry: dict) -> None:
    """Fold one attempt's rung claim into ``wins``: earliest configured win.

    Extracted so the two paths that can put an attempt into a record --
    ``apply`` (one summary at a time) and ``merge_state`` (a whole ledger at
    once) -- cannot drift on what claims a rung. The rule and its reasoning
    live at the call site in ``apply``; this is only where it is spelled.
    """
    difficulty = entry.get("difficulty")
    if not (entry.get("won") and entry.get("configured")
            and difficulty in NAMES):
        return
    wins = state.setdefault("wins", {})
    recorded = wins.get(difficulty)
    if recorded is None or (entry.get("utc") or "￿") < (
            recorded.get("utc") or "￿"):
        wins[difficulty] = entry


def merge_state(base: dict, incoming: dict) -> tuple[dict, list[dict]]:
    """Union two ladder records by attempt tag. ``base`` is never diminished.

    ⚠⚠⚠ THE RECORD FORKED BECAUSE `publish` WAS A WHOLESALE COPY OF ONE
    MACHINE'S PRIVATE LEDGER, IN A FLEET THAT HAS MORE THAN ONE LIVE SEAT.
    ``load`` seeds a machine with no live ledger from the committed snapshot,
    so a second Civilization VI seat starts as a copy of the record and then
    diverges from it -- and every ``publish`` after that replaced the shared
    document with one seat's copy. Measured on 2026-08-23: the published
    snapshot held 349 attempts and `mbp-m5-max-128`'s live ledger held 331,
    with **255 in common, 94 only in the snapshot and 76 only on this
    machine** -- 76 real games, nine of them Settler victories, that could
    never reach the repository, and that the other seat's next publish would
    not have imported either. The two sets diverge from exactly the 255
    attempts published by #1767, which is the snapshot the second seat was
    seeded from.

    Merging makes publishing monotone: whichever seat lands next, the shared
    record only ever grows, and neither seat's rows can erase the other's.
    Order is the base's, then the incoming rows the base lacked, because a row
    is never rewritten and reordering the committed record would rewrite every
    one of them. Returns the merged state and the rows that were added.
    """
    merged: dict = {
        "attempts": list(base.get("attempts") or []),
        "wins": dict(base.get("wins") or {}),
    }
    table = base.get("victory_types") or incoming.get("victory_types")
    if table:
        merged["victory_types"] = table
    seen = {a.get("tag") for a in merged["attempts"]
            if isinstance(a, dict) and a.get("tag")}
    added: list[dict] = []
    for entry in incoming.get("attempts") or []:
        if not isinstance(entry, dict):
            continue
        tag = entry.get("tag")
        if tag and tag in seen:
            continue
        if tag:
            seen.add(tag)
        merged["attempts"].append(entry)
        added.append(entry)
        claim_rung(merged, entry)
    return merged, added


def load_snapshot(snapshot: Path | None = None) -> dict:
    """The committed record, or an empty one when this clone has none."""
    snapshot = DATA if snapshot is None else snapshot
    if snapshot.is_file():
        try:
            return json.loads(snapshot.read_text())
        except json.JSONDecodeError:
            return {"attempts": [], "wins": {}}
    return {"attempts": [], "wins": {}}


def with_diagnostic(summary: dict, summary_path: Path) -> dict:
    """Retain a prelaunch diagnostic marker, including an unreadable marker.

    A saved-board experiment is evidence about that board, not a fresh-game
    ladder sample. The marker is written before the player starts, so even a
    killed child or a later backfill cannot accidentally claim a rung.
    """
    marker = Path(summary_path).parent / "native-diagnostic.json"
    try:
        diagnostic = json.loads(marker.read_text())
        if not isinstance(diagnostic, dict) or not diagnostic.get("label"):
            raise ValueError("diagnostic marker has no label")
    except FileNotFoundError:
        return summary
    except (OSError, ValueError) as error:
        diagnostic = {"unreadable_marker": str(error)}
    return dict(summary, diagnostic=diagnostic)


def apply(state: dict, summary: dict) -> bool:
    """Fold one summary into the state. False if its tag is already recorded.

    Idempotence is what lets the automatic path and a by-hand ``record`` (or a
    later ``sync``) coexist without double-counting an attempt.
    """
    if "diagnostic" in summary:
        return False
    tag = summary.get("tag")
    if tag and any(a.get("tag") == tag for a in state["attempts"]):
        return False
    entry = entry_from(summary)
    state["attempts"].append(entry)

    difficulty = entry["difficulty"]
    if entry["won"] and entry["configured"] and difficulty in NAMES:
        # The EARLIEST win stands, and "earliest" means by the clock, not by
        # the order attempts happened to reach this function. A later win does
        # not move the timestamp -- the milestone is when the rung was first
        # climbed, not the most recent time it was repeated.
        #
        # ⚠ THIS USED TO READ `if state["wins"].get(difficulty) is None`, WHICH
        # IS INSERTION ORDER WEARING CHRONOLOGY'S NAME. It is the same answer
        # only while every attempt is recorded as it finishes. It is the wrong
        # answer the moment one is recorded late -- and `sync` exists precisely
        # to record attempts late. On 2026-08-17 that was not hypothetical:
        # the ledger held the 23:23:58Z Settler win while the 06:49:58Z win
        # from the same day sat unrecorded on disk, so the backfill that
        # rescued it would have filed the *first* climb of the ladder as an
        # ordinary repeat and left the milestone 16.5 hours late, permanently.
        #
        # `utc` is an ISO-8601 Z stamp, so a string compare is a time compare.
        # A missing stamp sorts last rather than winning by accident.
        claim_rung(state, entry)
        # ⚠⚠ AND SEPARATELY BY VICTORY TYPE, BECAUSE `wins` HAS ONE SLOT PER
        # DIFFICULTY AND THAT SLOT IS ALREADY FULL.
        #
        # A rung is claimed by the first win at a difficulty, which is the right
        # rule for a rung and the wrong one for anything else: the Settler slot
        # holds a Score win from 2026-08-16, so a Settler *Science* win arriving
        # tomorrow is strictly later, loses the comparison above, and is kept
        # only as an ordinary attempt row. The record would show one Settler
        # milestone forever no matter how many distinct victories were won at
        # it.
        #
        # That is not hypothetical bookkeeping. The current objective list is
        # five separate victory types at ONE difficulty, and until this line
        # existed the ladder could represent exactly one of them.
        #
        # The per-type record is NOT materialised beside this one. It is derived
        # from `attempts` in `victory_board`, applying the same earliest-wins
        # rule to a different key — so it needs no migration, it is correct for
        # the 307 attempts already committed the moment this ships, and it
        # cannot drift from the rows it summarises.
    elif entry["won"] and not entry["configured"]:
        print("won, but the game was not the one this run configured; "
              "not claiming the rung", file=sys.stderr)
    # The host's own victory table, kept once so the board below can list every
    # victory Civilization VI offers rather than only the ones already beaten.
    # First writer wins; it is a property of the game, not of the run.
    table = (summary.get("seat") or {}).get("victory_types")
    if table and not state.get("victory_types"):
        state["victory_types"] = table
    return True


def record_summary(summary_path: Path, ledger: Path | None = None) -> bool:
    """Record one summary into the live ledger. This is the automatic path:
    ``civ6_play.py`` calls it as soon as the summary file exists."""
    summary_path = Path(summary_path)
    if ledger is None:
        # <runs>/<tag>/summary.json -> the ledger beside <runs>.
        ledger = live_ledger_for(summary_path.parent.parent)
    summary = with_diagnostic(json.loads(summary_path.read_text()), summary_path)
    if "diagnostic" in summary:
        return False
    summary = with_bridge_health(summary, summary_path)
    from civ6_race_audit import event_path, game_key, race_totals
    evidence = event_path(summary_path.parent)
    rows = _cached_observation_rows(evidence)
    summary = with_conquest(summary, summary_path, rows=rows)
    summary = with_air_supply(summary, summary_path, rows=rows)
    summary = dict(summary)
    summary.setdefault("game_id", game_key(summary))
    if "race" not in summary and evidence is not None:
        summary["race"] = race_totals(evidence, rows=rows)
    # Load INSIDE the lock. Reading first and locking second would reintroduce
    # exactly the lost update the lock exists to prevent.
    with ledger_lock(ledger):
        state = load(ledger)
        changed = apply(state, summary)
        if changed:
            save(state, ledger)
    return changed


# ---------------------------------------------------------------------------
# The ledger branch: every run's summary and events, on an append-only orphan
# branch of the repository, so a machine that never sat beside the runs
# directory can read the live record. `tools/live_ledger.py pull` is the
# reader. Built with plumbing only — a temporary index, `write-tree`,
# `commit-tree`, a plain push — so a finishing game never touches the index
# or working tree of the management worktree it plays from, and never
# force-pushes anything.
LEDGER_BRANCH = "ledger"
# martbot-1's noreply address, never a made-up one: GitHub credits a commit to
# whoever owns its address (#5753 credited a stranger through `d@d`). Kept equal
# to commit_identity.FLEET_IDENTITY by tools/test_commit_identity.py.
LEDGER_IDENTITY = {
    "GIT_AUTHOR_NAME": "martbot-1",
    "GIT_AUTHOR_EMAIL": "285244636+martbot-1@users.noreply.github.com",
    "GIT_COMMITTER_NAME": "martbot-1",
    "GIT_COMMITTER_EMAIL": "285244636+martbot-1@users.noreply.github.com",
}


#: A ledger fetch that has not finished in this many seconds is abandoned.
#: The branch carries every run's events (hundreds of MB), so a healthy fetch
#: takes a while; one that is still going after ten minutes is stuck.
#: 2026-12-11 on mbp-m4-max-128-1: four `fetch +refs/heads/ledger` from
#: `civvis-verify` had stacked up 7 to 48 minutes old, each
#: `git-remote-https` busy-waiting at 100% of a core on a stalled transfer,
#: beside live games. A failed fetch already raises `RuntimeError`, and the
#: next publish writes any run a failed one missed (`LEDGER_CATCH_UP_LIMIT`).
LEDGER_FETCH_TIMEOUT_S = 600.0

#: Abort a ledger fetch whose transfer stays under 1 KB/s for a minute
#: (`http.lowSpeedLimit` / `http.lowSpeedTime`): a stalled connection ends
#: with an error instead of spinning.
LEDGER_FETCH_LOW_SPEED = ("-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=60")

#: ⚠ A HOST THAT HAS NEVER FETCHED THE LEDGER COULD NEVER PUBLISH. The bound
#: above sized a fetch that only adds what is new since the last one. A first
#: fetch is the whole branch: about 34 GB on 2026-12-12 (`gh api repos/...`
#: `size`). On mbp-m4-max-128-1, whose clone held no ledger ref, every
#: `publish-run` from 02:02Z (the bound's merge) to 13:00Z was killed at 600 s
#: after 1.3-5.7 GB, so not one of its runs reached the branch, and each kill
#: left its partial pack behind: 64 `objects/pack/tmp_pack_*`, 190 GB. A fetch
#: into a clone with no tracking ref for the branch gets this bound instead;
#: the low-speed abort still ends a stalled one within a minute.
#:
#: Twelve hours, not four: the same host's first full fetch, run by hand at
#: 13:05Z beside the live games, moved 1.7 MB/s (0.82 GB at 13:12:47, 0.93 GB
#: at 13:13:53), five and a half hours for the branch. The lock below keeps
#: one such download per clone, and the low-speed abort is what ends a dead
#: one, so a long bound costs nothing while the download is still moving.
#:
#: ★★ ...AND THE SERVER ENDS IT AT AN HOUR. That fetch died at 3,625 s,
#: 14:06:18Z, after 8.08 GB: "unexpected disconnect while reading sideband
#: packet", "early EOF". GitHub closes the transfer, so no bound of ours lets a
#: 34 GB first fetch finish on a line under about 9.5 MB/s. Hence
#: [`LEDGER_FIRST_FETCH_FILTER`]: the bound stays for a server that ignores it.
LEDGER_FIRST_FETCH_TIMEOUT_S = 12 * 3600.0

#: ★★ A FIRST FETCH TAKES THE BRANCH WITHOUT ITS BLOBS. The 34 GB is the tip
#: tree itself (13,155 blobs, nearly all `runs/*/events.jsonl.gz`;
#: `gh api .../git/trees/ledger?recursive=1`), so a shallow fetch saves
#: nothing. A publish reads none of them: the tip's trees for `read-tree`,
#: `results.jsonl`, and the summary of any run that has no result line yet
#: (`add_branch_results`). Measured from mbp-m4-max-128-1 at 14:07:57Z: the
#: whole branch with `--filter=blob:none` is 26,479 objects, 3.9 MiB, in 3.5 s.
#: Git (2.25+) then marks the remote a promisor, so any blob a reader asks for
#: is fetched on demand, and objects already in the clone are untouched.
LEDGER_FIRST_FETCH_FILTER = "--filter=blob:none"

#: ★★ ...THROUGH A REMOTE OF ITS OWN. A filtered fetch records the filter as
#: its remote's default (`remote.<name>.partialclonefilter`), and so does every
#: on-demand fetch of a missing blob afterwards: unsetting it after the fetch
#: does not hold (the first `git show` of `results.jsonl` writes it back,
#: git 2.54). On `origin` that would make every later `git fetch origin main`
#: in every worktree of the clone blobless. So the first fetch, and every
#: ledger fetch after it, goes through this remote: the same URL, no fetch
#: refspec of its own, and `skipFetchAll`, so nothing but `ledger_tip` fetches
#: from it. The tracking ref stays `refs/remotes/<remote>/ledger`.
#:
#: ★★ ...IN EVERY CLONE, WHOLE ONES TOO. Until 2026-12-13 a clone whose ledger
#: had come whole kept fetching it whole from `<remote>`. That only works
#: while the branch grows by a run at a time. The logs written before
#: 2026-12-12 each carried one line naming a home directory; the copy that
#: names nobody is the same branch with about 6,500 of its logs rewritten, and
#: a whole fetch of that is the 34 GB again, inside `LEDGER_FETCH_TIMEOUT_S`:
#: such a clone could never read the tip again, so never publish. So a whole
#: clone gets the ledger's own remote on its next fetch, and every fetch
#: through that remote asks for no blobs. What the clone already holds stays;
#: a log it lacks is read on demand, as in a clone that started without them.
LEDGER_PROMISOR_SUFFIX = "-ledger"

#: ★★ ...SO THE TREE IS WRITTEN WITHOUT ASKING FOR EVERY BLOB. `git
#: write-tree` checks that each blob its index names exists, and in a clone
#: whose ledger came blobless that check fetches every missing one, one at a
#: time: the whole 34 GB again, through the back door. Every entry is either
#: the tip's own (the server holds it) or a blob this publish just wrote with
#: `hash-object -w`, so the check proves nothing here; `push` sends only what
#: the tip lacks and reads none of the rest.
LEDGER_WRITE_TREE = ("--missing-ok",)

#: One ledger fetch at a time per clone: a directory in the clone's common git
#: dir holding the fetching process's pid. A first fetch runs for an hour, and
#: a live host finishes a game every 15-30 minutes; without this each game's
#: publish started its own copy of the same download, the stacking the bound
#: above was written for. A publish that finds it held by a live process fails
#: at once (the next publish writes the run, `LEDGER_CATCH_UP_LIMIT`); one
#: held by a dead process is taken over.
LEDGER_FETCH_LOCK = "civvis-ledger-fetch.lock"

#: The files `git index-pack` writes while a fetch is in flight, in
#: `objects/pack`. A killed fetch leaves them; nothing ever reads them again.
TMP_PACK_PREFIXES = ("tmp_pack_", "tmp_idx_", "tmp_rev_")


def _run_bounded(argv: list[str], *, env: dict, stdin: bytes | None,
                 timeout: float | None) -> tuple[int, bytes, bytes]:
    """Run `argv`; past `timeout` seconds, kill its whole process group.

    `subprocess.run(timeout=...)` kills only the direct child, and `git
    fetch` leaves `git-remote-https` and `index-pack` behind as orphans that
    keep the transfer (and a busy-waiting core) alive. Stop the process
    group on POSIX or the fetch's process tree on Windows."""
    import signal
    import subprocess
    process = subprocess.Popen(argv, stdin=subprocess.PIPE if stdin is not None else None,
                               stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                               env=env, start_new_session=timeout is not None and os.name != "nt")
    try:
        out, err = process.communicate(input=stdin, timeout=timeout)
    except subprocess.TimeoutExpired:
        if os.name == "nt":
            if process.poll() is None:
                # The parent must still exist for taskkill to find its children.
                try:
                    subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"],
                                   capture_output=True, timeout=10, check=True,
                                   creationflags=subprocess.CREATE_NO_WINDOW)
                except (OSError, subprocess.SubprocessError) as exc:
                    if process.poll() is None:
                        process.kill()
                        process.wait()
                        raise RuntimeError("ledger fetch timed out and tree cleanup failed") from exc
        else:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        process.communicate()
        raise RuntimeError(
            f"{' '.join(argv[3:]) or argv[0]} did not finish in {timeout:.0f}s; "
            "its process group was killed") from None
    return process.returncode, out, err


def _git(repo: Path, *args: str, env: dict | None = None,
         check: bool = True, stdin: bytes | None = None,
         timeout: float | None = None) -> str:
    import subprocess
    argv = ["git", "-C", str(repo), *args]
    result = subprocess.CompletedProcess(argv, *_run_bounded(
        argv, env={**os.environ, **(env or {})}, stdin=stdin, timeout=timeout))
    if check and result.returncode != 0:
        raise RuntimeError(
            f"git {' '.join(args)} failed ({result.returncode}): "
            f"{result.stderr.decode(errors='replace').strip()}")
    return result.stdout.decode(errors="replace").strip()


def ledger_run_paths(tag: str) -> tuple[str, str]:
    """Where one run sits on the ledger branch."""
    return f"runs/{tag}/summary.json", f"runs/{tag}/events.jsonl.gz"


def ledger_tip(repo: Path, remote: str = "origin",
               branch: str = LEDGER_BRANCH, env: dict | None = None) -> str | None:
    """Fetch the ledger branch into its remote-tracking ref; its tip, or
    `None` when the remote has no such branch yet."""
    tracking = f"refs/remotes/{remote}/{branch}"
    listed = _git(repo, *LEDGER_FETCH_LOW_SPEED, "ls-remote", "--heads", remote, branch,
                  env=env, timeout=LEDGER_FETCH_TIMEOUT_S)
    if not listed:
        return None
    first = _git(repo, "rev-parse", "-q", "--verify", tracking, env=env, check=False) == ""
    timeout = LEDGER_FIRST_FETCH_TIMEOUT_S if first else LEDGER_FETCH_TIMEOUT_S
    pack_dir = _git_dir_path(repo, "--git-path", "objects/pack", env=env)
    with _ledger_fetch_lock(repo, env):
        before = _tmp_packs(pack_dir)
        source = _ledger_fetch_remote(repo, remote, first, env)
        try:
            _git(repo, *LEDGER_FETCH_LOW_SPEED, "fetch", "-q",
                 *((LEDGER_FIRST_FETCH_FILTER,) if source != remote else ()),
                 source, f"+refs/heads/{branch}:{tracking}", env=env, timeout=timeout)
        except RuntimeError:
            _remove_abandoned_tmp_packs(pack_dir, before)
            raise
    return _git(repo, "rev-parse", tracking, env=env)


def _ledger_fetch_remote(repo: Path, remote: str, first: bool,
                         env: dict | None = None) -> str:
    """The remote the ledger is fetched through (`LEDGER_PROMISOR_SUFFIX`):
    the clone's own ledger remote, made here if it has none and `remote` is a
    named remote (on a first fetch or a later one: a clone whose ledger came
    whole gets it too), else `remote` itself."""
    name = f"{remote}{LEDGER_PROMISOR_SUFFIX}"
    if _git(repo, "config", "--get", f"remote.{name}.url", env=env, check=False):
        return name
    url = _git(repo, "config", "--get", f"remote.{remote}.url", env=env, check=False)
    if not url:
        return remote
    _git(repo, "config", f"remote.{name}.url", url, env=env)
    _git(repo, "config", f"remote.{name}.skipFetchAll", "true", env=env)
    return name


def _git_dir_path(repo: Path, *query: str, env: dict | None = None) -> Path:
    """A `git rev-parse` path (`--git-common-dir`, `--git-path X`) made
    absolute: git answers relative to the directory it ran in, `repo`, and
    `--path-format=absolute` needs git 2.31."""
    path = Path(_git(repo, "rev-parse", *query, env=env))
    return path if path.is_absolute() else Path(repo) / path


class _ledger_fetch_lock:
    """`LEDGER_FETCH_LOCK` for the clone `repo` belongs to, for one fetch."""

    def __init__(self, repo: Path, env: dict | None):
        self.path = _git_dir_path(repo, "--git-common-dir", env=env) / LEDGER_FETCH_LOCK

    def _holder(self) -> int | None:
        from civ6_env import pid_alive
        try:
            pid = int((self.path / "pid").read_text().strip())
        except (OSError, ValueError):
            return None
        # On Windows signal zero can interrupt the fetch we are checking.
        return pid if pid_alive(pid) else None

    def __enter__(self):
        for _ in range(2):
            try:
                self.path.mkdir()
            except FileExistsError:
                holder = self._holder()
                if holder is not None and holder != os.getpid():
                    raise RuntimeError(
                        f"another ledger fetch is in flight (pid {holder}, {self.path}); "
                        "the next publish writes this run") from None
                import shutil
                shutil.rmtree(self.path, ignore_errors=True)
                continue
            (self.path / "pid").write_text(f"{os.getpid()}\n")
            return self
        raise RuntimeError(f"could not take the ledger fetch lock {self.path}")

    def __exit__(self, *_exc):
        import shutil
        shutil.rmtree(self.path, ignore_errors=True)
        return False


def _tmp_packs(pack_dir: Path) -> set[str]:
    try:
        return {entry.name for entry in pack_dir.iterdir()
                if entry.name.startswith(TMP_PACK_PREFIXES)}
    except OSError:
        return set()


def _file_is_open(path: Path) -> bool:
    """Whether any process holds `path` open (`lsof`). True when that cannot
    be told, so a file is only ever removed when it is known to be closed."""
    import shutil
    import subprocess
    lsof = shutil.which("lsof") or ("/usr/sbin/lsof" if os.path.exists("/usr/sbin/lsof") else None)
    if lsof is None:
        return True
    try:
        result = subprocess.run([lsof, "-t", "--", str(path)], capture_output=True, timeout=30)
    except (OSError, subprocess.TimeoutExpired):
        return True
    # lsof exits 1 with no output when nothing has the file open.
    return result.returncode == 0 or bool(result.stdout.strip())


def _remove_abandoned_tmp_packs(pack_dir: Path, before: set[str]) -> list[str]:
    """Remove what a failed fetch left in `pack_dir`: the temporary files that
    appeared while it ran and that no process still has open (another git
    command's own transfer keeps its file open, and is left alone)."""
    removed = []
    for name in sorted(_tmp_packs(pack_dir) - before):
        path = pack_dir / name
        if _file_is_open(path):
            continue
        try:
            path.unlink()
        except OSError:
            continue
        removed.append(name)
    return removed


def ledger_has_run(repo: Path, tip: str | None, tag: str,
                   env: dict | None = None) -> bool:
    if tip is None:
        return False
    summary_path, _ = ledger_run_paths(tag)
    return _git(repo, "rev-parse", "-q", "--verify", f"{tip}:{summary_path}",
                env=env, check=False) != ""


def gzip_bytes(data: bytes) -> bytes:
    """Deterministic gzip (no name, mtime 0), so the same run hashes the same."""
    import gzip
    import io
    buffer = io.BytesIO()
    with gzip.GzipFile(fileobj=buffer, mode="wb", mtime=0) as handle:
        handle.write(data)
    return buffer.getvalue()


# ---------------------------------------------------------------------------
# The results file: every recorded run's ending, one JSON line each, at the
# root of the ledger branch. A run's summary is 60 KB and the branch held
# 187 MB of them by 2026-11-19, which is the right record and the wrong thing
# to read to answer "which civ wins". `publish_run` adds a run's line in the
# commit that adds the run, and the line of any run on the branch that has
# none, so the file keeps itself current; `publish-results` rebuilds it from
# everything on record, which is how runs that never reached the branch get
# theirs. `beta/home_rankings.py` reads it for the home page's table of the
# winningest civs.
RESULTS_PATH = "results.jsonl"

#: How a recorded run ended, as a closed set. The first four are a game's
#: result; `unfinished` is a harness or a person stopping it, which the
#: ladder's own rule counts as neither a loss nor a measurement.
OUTCOMES = ("win", "defeat", "rival_victory", "abandoned", "unfinished")


def result_entry(summary: dict) -> dict:
    """The fields of `entry_from` a result line reads, and nothing else.

    `entry_from` projects a run's whole measurement; a result line needs who
    played and how it ended. Reading only that keeps one odd measurement
    column from costing a run its line. `test_civ6_ladder` holds the two
    equal on the fields they share.
    """
    return {
        **{key: summary[key] for key in ("game_id", "seat") if key in summary},
        **{key: summary[key] for key in ("started_utc", "timing") if summary.get(key)},
        **({"rival_mods": summary["rival_mods"]} if summary.get("rival_mods") else {}),
        "tag": summary.get("tag"),
        "utc": summary.get("finished_utc"),
        "difficulty": summary.get("difficulty"),
        "won": is_win(summary),
        "defeat": is_defeat(summary),
        "victory": (summary.get("outcome") or {}).get("victory"),
        "victory_type": victory_type(summary),
        "victory_target": summary.get("victory_target"),
        "reason": summary.get("reason"),
        "turns": summary.get("last_turn"),
        "score": summary.get("last_score"),
        "rival_best": summary.get("rival_best"),
    }


#: The readings of a run's clock a result line carries, as the summary's
#: `timing` names them: the whole run, the launch and setup of the game, and
#: the play. What is left of the whole is the ending (the hold on the final
#: screen, the quit, the summary). The last is no time: how busy the computer
#: was (`civ6_play.run_load`).
RUN_SECONDS = ("seconds", "setup_seconds", "play_seconds", "load")


def run_seconds(timing) -> dict:
    """The seconds a result line says of a run's `timing`: each of
    `RUN_SECONDS` that is a real reading, and nothing for a run that was not
    timed, so the line of every run before the clock stays as it was."""
    if not isinstance(timing, dict):
        return {}
    return {key: timing[key] for key in RUN_SECONDS
            if isinstance(timing.get(key), (int, float))
            and not isinstance(timing[key], bool) and timing[key] >= 0}


def result_row(entry: dict) -> dict:
    """One run's line in the results file, from its ledger entry.

    A run timed by the harness's own clock (`civ6_play.RUN_CLOCK`, every run
    since 2026-11-24) says how long it took end to end, in seconds, and how
    much of that was setup and play (`run_seconds`): the benchmark the CIVVIS
    Performance page charts (`beta/control_times.py`).

    `outcome` is the ending `markdown_for` prints for the same row, as one of
    `OUTCOMES`: a win, our own elimination, a rival's victory, a game the
    harness conceded under a recorded early-stop rule (`abandoned`), or
    `unfinished`. `game` is what a reader counts by: a parked game reloaded
    from its autosave is several runs and one game.
    """
    seat = entry.get("seat") if isinstance(entry.get("seat"), dict) else {}
    tag = entry.get("tag")
    outcome = ("win" if entry.get("won")
               else "defeat" if entry.get("defeat")
               else "rival_victory" if entry.get("victory") is not None
               else "abandoned" if entry.get("reason") == "abandoned"
               else "unfinished")
    return {
        **run_seconds(entry.get("timing")),
        "tag": tag,
        "game": entry.get("game_id") or game_tag(tag),
        "utc": entry.get("utc"),
        "civ": seat.get("civ"),
        "leader": seat.get("leader"),
        "difficulty": entry.get("difficulty"),
        "players": seat.get("players"),
        # A continuation whose summary carries its opening's table
        # (`civ6_play.seat_with_opening_roster`): what the reload counted.
        **({"alive_players": seat["alive_players"]}
           if type(seat.get("alive_players")) is int else {}),
        "map": seat.get("map"),
        "target": entry.get("victory_target"),
        "outcome": outcome,
        "reason": entry.get("reason"),
        "victory": entry.get("victory_type"),
        "turns": entry.get("turns"),
        "score": entry.get("score"),
        "rival_best": entry.get("rival_best"),
    }


def parse_results(text: str) -> dict[str, dict]:
    """The results file by run tag. A line that is not a row raises: a caller
    about to rewrite the file must not do it from half of one."""
    rows: dict[str, dict] = {}
    for line in text.splitlines():
        if line.strip():
            row = json.loads(line)
            rows[row["tag"]] = row
    return rows


T9_CONTINUATION = re.compile(r"(civvis-t9-[0-9]{8}T[0-9]{6}Z)-cont[0-9]+")


def preserve_t9_player_counts(rows: dict[str, dict]) -> None:
    """A resumed 3P game with two surviving majors is not an original duel.

    `players` feeds the benchmark's profile filter. For T9 continuations use
    the initial row's count, or no count if the initial seat is unverified.
    Keep the continuation's own count separately for its native telemetry.
    """
    for tag, row in rows.items():
        match = T9_CONTINUATION.fullmatch(tag)
        if not match:
            continue
        root_tag = match[1]
        root = rows.get(root_tag, {})
        initial_players = root.get("players")
        if (row.get("game") != root_tag or root.get("game") != root_tag
                or type(initial_players) is not int or not 2 <= initial_players <= 4
                or any(not row.get(field) or row.get(field) != root.get(field)
                       for field in ("leader", "map", "difficulty"))):
            initial_players = None
        rows[tag] = {**row, "players": initial_players,
                     "alive_players": row.get("alive_players", row.get("players"))}


def results_text(rows: dict[str, dict]) -> str:
    """The results file for these rows: oldest first, one compact line each,
    so the same rows are always the same bytes."""
    ordered = sorted(rows.values(),
                     key=lambda row: (row.get("utc") or "", row.get("tag") or ""))
    return "".join(json.dumps(row, sort_keys=True, separators=(",", ":")) + "\n"
                   for row in ordered)


def merge_result(rows: dict[str, dict], row: dict) -> None:
    """Fold one line in. A run known from two records keeps what either one
    knows: a later reading fills and corrects, and never erases with `None`
    (the live ledger's oldest entries predate the seat a summary carries)."""
    tag = row.get("tag")
    if not tag:
        return
    known = rows.get(tag, {})
    rows[tag] = {**known, **{key: value for key, value in row.items()
                             if value is not None or key not in known}}


def ledger_results(repo: Path, tip: str | None, env: dict | None = None
                   ) -> dict[str, dict]:
    """The results file as the branch holds it at `tip`; empty before its first."""
    if tip is None or not _git(repo, "rev-parse", "-q", "--verify",
                               f"{tip}:{RESULTS_PATH}", env=env, check=False):
        return {}
    return parse_results(_git(repo, "show", f"{tip}:{RESULTS_PATH}", env=env))


def ledger_summaries(repo: Path, tip: str, env: dict | None = None,
                     skip=frozenset()):
    """The run summaries on the branch at `tip`, as `(tag, summary)`, less
    the tags in `skip`.

    One `cat-file --batch` for all of them, read a blob at a time: 4,639
    summaries are 187 MB, and a `git show` each is 4,639 processes.
    """
    import subprocess
    wanted = []
    # `check=False`: a branch with no `runs/` yet has no summaries, not an error.
    for line in _git(repo, "ls-tree", "-r", f"{tip}:runs", env=env, check=False).splitlines():
        meta, _, path = line.partition("\t")
        parts = path.split("/")
        if len(parts) == 2 and parts[1] == "summary.json" and parts[0] not in skip:
            wanted.append((parts[0], meta.split()[2]))
    if not wanted:
        return
    batch = subprocess.Popen(["git", "-C", str(repo), "cat-file", "--batch"],
                             stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                             env={**os.environ, **(env or {})})
    try:
        for tag, sha in wanted:
            batch.stdin.write(sha.encode() + b"\n")
            batch.stdin.flush()
            header = batch.stdout.readline().split()
            if len(header) != 3 or header[1] != b"blob":
                raise RuntimeError(f"ledger summary of {tag} is not readable: {header}")
            blob = batch.stdout.read(int(header[2]))
            batch.stdout.read(1)
            try:
                summary = json.loads(blob)
            except ValueError:
                continue
            if isinstance(summary, dict):
                yield tag, summary
    finally:
        batch.stdin.close()
        batch.stdout.close()
        batch.wait()


def results_entry(repo: Path, tip: str | None, tag: str, summary: dict,
                  env: dict | None = None, *,
                  opening: tuple[str, dict] | None = None) -> list[tuple[str, bytes]]:
    """The results file with this run's line added, as the tree entry that
    rides in the commit publishing the run. Nothing for a diagnostic, which
    `apply` keeps off the record too.

    The file is held to the branch, not to this one run: any run already on
    the branch with no line (a seat on an older checkout published it, or
    its publish could not write one) gets its line here too, from its
    summary. In step that is one `ls-tree` and nothing read. A bundled
    opening also gets its row before resumed T9 player counts are computed.

    Never the reason a run is not published: whatever goes wrong here is said
    on stderr (`ledger-publish.log`, beside the run) and the run goes out
    without its line, which the next publish or `publish-results` adds.
    """
    if "diagnostic" in summary:
        return []
    try:
        rows = ledger_results(repo, tip, env=env)
        merge_result(rows, result_row(result_entry(_tagged(tag, summary))))
        if opening is not None:
            root, root_summary = opening
            merge_result(rows, result_row(result_entry(_tagged(root, root_summary))))
        if tip:
            add_branch_results(rows, repo, tip, env=env, skip=frozenset(rows))
        preserve_t9_player_counts(rows)
        return [(RESULTS_PATH, results_text(rows).encode())]
    except Exception as exc:  # noqa: BLE001 - the run itself must still publish
        print(f"results line for {tag} not written ({exc!r}); "
              f"`civ6_ladder.py publish-results` adds it", file=sys.stderr)
        return []


def add_branch_results(rows: dict[str, dict], repo: Path, tip: str,
                       env: dict | None = None, skip=frozenset()) -> None:
    """Fold in the line of every run summary on the branch, less `skip`.
    The same rule as `apply`: a saved-board experiment is not a game of the
    record."""
    for tag, summary in ledger_summaries(repo, tip, env=env, skip=skip):
        if "diagnostic" not in summary:
            merge_result(rows, result_row(result_entry(_tagged(tag, summary))))


def _tagged(tag: str, summary: dict) -> dict:
    """A summary under the tag of the directory it was published from, when
    it names none itself."""
    return summary if summary.get("tag") else {**summary, "tag": tag}


def _ledger_commit(repo: Path, tip: str | None, entries: list[tuple[str, bytes]],
                   message: str, scratch: Path, env: dict) -> str:
    """One commit on `tip` adding `entries`, built with plumbing in a
    temporary index under `scratch`. Not pushed."""
    index = scratch / f".ledger-index-{os.getpid()}"
    index_env = {**env, "GIT_INDEX_FILE": str(index)}
    try:
        if tip:
            _git(repo, "read-tree", tip, env=index_env)
        else:
            _git(repo, "read-tree", "--empty", env=index_env)
        for path, blob in entries:
            sha = _git(repo, "hash-object", "-w", "--stdin", env=env, stdin=blob)
            _git(repo, "update-index", "--add", "--cacheinfo",
                 f"100644,{sha},{path}", env=index_env)
        tree = _git(repo, "write-tree", *LEDGER_WRITE_TREE, env=index_env)
    finally:
        try:
            index.unlink()
        except FileNotFoundError:
            pass
    parents = ["-p", tip] if tip else []
    return _git(repo, "commit-tree", tree, *parents, "-m", message, env=env)


def _ledger_identity(repo: Path, env: dict) -> dict:
    """The ledger is written as the fleet account, whatever the clone commits as.

    The branch is public and a commit's name and address are on it for good.
    A configured identity used to be left alone, then (2026-12-11) all but a
    personal mailbox, which 227 of its commits carry. That was not enough: a
    clone moved off its mailbox onto its account's noreply address still
    signs with the account's name, and the 15 newest ledger commits of
    2026-12-12 carry a person's name that way. A finished game is not
    anybody's authorship, so neither the clone's configuration nor the
    environment is asked; only an identity the caller passes is kept.
    """
    del repo
    return {**LEDGER_IDENTITY, **env}


def publish_results(ledger: Path, *, remote: str = "origin",
                    branch: str = LEDGER_BRANCH, repo: Path | None = None,
                    env: dict | None = None, attempts: int = 3) -> str:
    """Rebuild the results file from everything on record and push it.
    Returns "published", or "already" when the branch's file says the same.

    Three records overlap and none holds every run: this machine's live
    ledger (seeded from the committed snapshot), the summaries on the branch
    (another seat's runs reach it and not this ledger), and the lines the
    branch already has. The file is their union; nothing on it is dropped.
    It is the backfill for runs older than the file and the repair for a
    line `publish_run` could not write.
    """
    from tempfile import TemporaryDirectory
    repo = Path(repo or REPO)
    env = _ledger_identity(repo, dict(env or {}))
    recorded = [result_row(entry) for entry in load(ledger).get("attempts", [])
                if isinstance(entry, dict)]
    last_error: Exception | None = None
    for _ in range(max(1, attempts)):
        tip = ledger_tip(repo, remote, branch, env=env)
        rows = ledger_results(repo, tip, env=env)
        before = results_text(rows)
        for row in recorded:
            merge_result(rows, row)
        if tip:
            # Every summary, not only the ones without a line: a summary
            # carries the seat that this ledger's oldest entries predate.
            add_branch_results(rows, repo, tip, env=env)
        preserve_t9_player_counts(rows)
        text = results_text(rows)
        if text == before:
            return "already"
        with TemporaryDirectory() as scratch:
            commit = _ledger_commit(repo, tip, [(RESULTS_PATH, text.encode())],
                                    f"ledger: results ({len(rows)} runs)",
                                    Path(scratch), env)
        try:
            _git(repo, "push", "-q", remote, f"{commit}:refs/heads/{branch}", env=env)
        except RuntimeError as exc:  # the tip moved under us: re-read, rebuild
            last_error = exc
            continue
        _git(repo, "update-ref", f"refs/remotes/{remote}/{branch}", commit, env=env)
        return "published"
    raise RuntimeError(f"results push did not land after {attempts} attempts: "
                       f"{last_error}")


def _native_t9_opening(runs: Path, tag: str, terminal: dict) -> tuple[str, dict] | None:
    """Use a locally attested original board, never the resumed living roster."""
    match = T9_CONTINUATION.fullmatch(tag)
    if not match or "diagnostic" in terminal:
        return None
    root = match[1]
    from civ6_conquest import _chain_tags
    from live_t9_status import TERMINAL, verify, verify_root

    try:
        chain = json.loads((runs / tag / "recovery-chain.json").read_bytes())
        tags = _chain_tags(chain, tag)
        if tags != [root, *(f"{root}-cont{n}" for n in range(1, len(tags)))]:
            return None
        opening = json.loads((runs / root / "summary.json").read_bytes())
    except (OSError, ValueError):
        return None
    if (not isinstance(opening, dict) or opening.get("tag") != root
            or "diagnostic" in opening or opening.get("outcome") is not None):
        return None
    row = result_row(result_entry(_tagged(tag, terminal)))
    if (row.get("outcome") not in TERMINAL or verify(row, terminal)
            or verify_root(row, root, terminal, opening)):
        return None
    return root, opening


#: A home directory wherever a record quotes one: `/Users/<name>`, `/home/<name>`
#: and `C:\\Users\\<name>` (as JSON writes it, and as the game logs it), up to the
#: end of the name. The system's shared directories are nobody's, and a web
#: address that happens to have `/home/` in it is not a directory.
_HOME_DIRECTORY = re.compile(
    rb"(?<![A-Za-z0-9.])"
    rb"(?:/Users/(?!Shared\b|Public\b)|/home/|[A-Za-z]:\\{1,2}Users\\{1,2}(?!Public\b))"
    rb"[^/\\\"'\s:,;]+(?=[/\\\"'\s]|$)"
)


def impersonal(data: bytes) -> bytes:
    """`data` with every home directory written `~`.

    The ledger branch is public, and a run's records quote absolute paths:
    the mod's `orders_channel` event gives the orders database's, a saved-board
    diagnostic gives its manifest's. A home directory is named after a person
    (or after a fleet named after one), and until 2026-12-11 every one of the
    6,534 event logs on the branch carried one. Where the file sat under the
    home directory still says which run and which record; whose directory it
    was says nothing about the game.
    """
    return _HOME_DIRECTORY.sub(b"~", data)


def _archive_entries(run_dir: Path, summary: dict) -> list[tuple[str, bytes]]:
    summary_path, events_path = ledger_run_paths(run_dir.name)
    entries = [(summary_path, impersonal((json.dumps(summary, sort_keys=True) + "\n").encode()))]
    events = run_dir / "events.jsonl"
    if events.is_file():
        entries.append((events_path, gzip_bytes(impersonal(events.read_bytes()))))
    return entries


def publish_run(tag: str, runs_dir: Path | None = None, *,
                remote: str = "origin", branch: str = LEDGER_BRANCH,
                repo: Path | None = None, env: dict | None = None,
                attempts: int = 3) -> str:
    """Append `<runs>/<tag>/summary.json` (+ gzipped `events.jsonl`) to the
    ledger branch, and the run's line to its results file. Returns
    "published", or "already" when the branch has it.

    Append-only by construction: the new commit's parent is the fetched tip
    and the push is a plain fast-forward; a tip that moved between fetch and
    push (another seat publishing) is re-read and the commit rebuilt, never
    forced over. A resumed T9 result can carry its verified local opening
    in the same commit when the earlier independent push did not land.
    """
    runs_dir = Path(runs_dir or RUNS_DEFAULT)
    repo = Path(repo or REPO)
    run_dir = runs_dir / tag
    summary_path = run_dir / "summary.json"
    if not summary_path.is_file():
        raise FileNotFoundError(summary_path)
    env = _ledger_identity(repo, dict(env or {}))
    terminal, opening = None, None
    last_error: Exception | None = None
    for _ in range(max(1, attempts)):
        tip = ledger_tip(repo, remote, branch, env=env)
        if ledger_has_run(repo, tip, tag, env=env):
            return "already"
        index = run_dir / f".ledger-index-{os.getpid()}"
        index_env = {**env, "GIT_INDEX_FILE": str(index)}
        try:
            if tip:
                _git(repo, "read-tree", tip, env=index_env)
            else:
                _git(repo, "read-tree", "--empty", env=index_env)
            if terminal is None:
                terminal = with_diagnostic(json.loads(summary_path.read_bytes()), summary_path)
                if (run_dir / "recovery-chain.json").is_file():
                    # Preserve recovery ancestry and derived scopes without
                    # modifying the runner's own summary or its event log.
                    terminal = with_conquest(terminal, summary_path)
                terminal = with_air_supply(terminal, summary_path)
                opening = _native_t9_opening(runs_dir, tag, terminal)
            entries = _archive_entries(run_dir, terminal)
            bundled = None
            if opening is not None and not ledger_has_run(repo, tip, opening[0], env=env):
                root, root_summary = opening
                try:
                    root_summary = with_air_supply(root_summary, runs_dir / root / "summary.json")
                    entries.extend(_archive_entries(runs_dir / root, root_summary))
                except (OSError, EOFError, ValueError) as exc:
                    print(f"opening archive for {tag} not available ({exc})", file=sys.stderr)
                else:
                    bundled = (root, root_summary)
            entries.extend(results_entry(repo, tip, tag, terminal, env, opening=bundled))
            for path, blob in entries:
                sha = _git(repo, "hash-object", "-w", "--stdin", env=env, stdin=blob)
                _git(repo, "update-index", "--add", "--cacheinfo",
                     f"100644,{sha},{path}", env=index_env)
            tree = _git(repo, "write-tree", *LEDGER_WRITE_TREE, env=index_env)
        finally:
            try:
                index.unlink()
            except FileNotFoundError:
                pass
        parents = ["-p", tip] if tip else []
        commit = _git(repo, "commit-tree", tree, *parents, "-m",
                      f"ledger: {tag}", env=env)
        try:
            _git(repo, "push", "-q", remote, f"{commit}:refs/heads/{branch}", env=env)
        except RuntimeError as exc:  # the tip moved under us: re-read, rebuild
            last_error = exc
            continue
        _git(repo, "update-ref", f"refs/remotes/{remote}/{branch}", commit, env=env)
        return "published"
    raise RuntimeError(f"ledger push did not land after {attempts} attempts: "
                       f"{last_error}")


#: ★ A FAILED PUBLISH IS RETRIED BY THE NEXT ONE. A run reaches the ledger
#: only through the publish `civ6_play.publish_run_in_background` starts when
#: it ends, and nothing retried one that failed: `publish-results` rebuilds
#: the results file, never a run's own files. From 2026-12-11 18:19Z to
#: 2026-12-12 14:16Z every publish on mbp-m4-max-128-1 failed (its first
#: ledger fetch, #7153/#7156/#7164), and 65 finished runs sat on that one host,
#: in no fleet count, until they were written by hand. So once its own run is
#: out, a publish writes up to this many earlier runs of the same runs
#: directory that the branch lacks, oldest first, and a backlog drains over a
#: few games. A run counts only if a publish was started for it (it has a
#: `LEDGER_PUBLISH_LOG`), so nothing that was never meant for the ledger goes.
LEDGER_CATCH_UP_LIMIT = 10

#: Where `civ6_play.publish_run_in_background` logs a run's publish, beside it.
LEDGER_PUBLISH_LOG = "ledger-publish.log"


def _local_ledger_tip(repo: Path, remote: str = "origin",
                      branch: str = LEDGER_BRANCH,
                      env: dict | None = None) -> str | None:
    """The remote-tracking ref already held locally, without hitting the
    network (`None` when this clone has never fetched the ledger branch)."""
    tracking = f"refs/remotes/{remote}/{branch}"
    found = _git(repo, "rev-parse", "-q", "--verify", tracking,
                 env=env, check=False)
    return found or None


def pending_run_dirs(runs_base: Path | None = None) -> list[Path]:
    """Every lane directory under `runs_base` (`~/civvis-civ6-runs`) that holds
    at least one run meant for the ledger (`summary.json` beside
    `LEDGER_PUBLISH_LOG`), discovered rather than listed so `control`, `t13`,
    and any future lane are all drained while `hotseat` (no publish log) is
    left untouched."""
    base = Path(runs_base) if runs_base is not None else Path.home() / "civvis-civ6-runs"
    if not base.is_dir():
        return []
    dirs: list[Path] = []
    for child in sorted(base.iterdir()):
        if not child.is_dir():
            continue
        if any((log.parent / "summary.json").is_file()
               for log in child.glob(f"*/{LEDGER_PUBLISH_LOG}")):
            dirs.append(child)
    return dirs


def pending_runs(runs_dir: Path, repo: Path, tip: str | None,
                 env: dict | None = None) -> list[str]:
    """The runs under `runs_dir` that a publish was started for and the branch
    at `tip` does not have, oldest first (`LEDGER_CATCH_UP_LIMIT`)."""
    runs_dir = Path(runs_dir)
    if not runs_dir.is_dir():
        return []
    candidates = [summary.parent.name for summary in summaries_under(runs_dir)
                  if (summary.parent / LEDGER_PUBLISH_LOG).is_file()]
    if not candidates:
        return []
    on_branch = set()
    if tip:
        # One listing for every tag; nothing is read.
        on_branch = set(_git(repo, "ls-tree", "--name-only", f"{tip}:runs",
                             env=env, check=False).splitlines())
    return [tag for tag in candidates if tag not in on_branch]


def local_pending_runs(runs_dir: Path | None = None, *, remote: str = "origin",
                       branch: str = LEDGER_BRANCH, repo: Path | None = None,
                       env: dict | None = None, fetch: bool = False) -> list[str]:
    """Unpublished runs under `runs_dir`, reading only the local tracking ref
    by default (`fetch=True` refreshes from `remote` first). Because the ledger
    branch is append-only, any tag already present in the local tracking ref is
    guaranteed published."""
    runs_dir = Path(runs_dir or RUNS_DEFAULT)
    repo = Path(repo or REPO)
    if not runs_dir.is_dir():
        return []
    if not any((log.parent / "summary.json").is_file()
               for log in runs_dir.glob(f"*/{LEDGER_PUBLISH_LOG}")):
        return []
    tip = (ledger_tip(repo, remote, branch, env=env) if fetch
           else _local_ledger_tip(repo, remote, branch, env=env))
    return pending_runs(runs_dir, repo, tip, env=env)


def publish_pending(runs_dir: Path | None = None, *, remote: str = "origin",
                    branch: str = LEDGER_BRANCH, repo: Path | None = None,
                    env: dict | None = None,
                    limit: int = LEDGER_CATCH_UP_LIMIT) -> list[tuple[str, str]]:
    """Publish up to `limit` of `pending_runs`, as `(tag, outcome)`, and note
    each outcome in that run's own publish log.

    Fast-paths with zero network traffic when no local run has a publish log or
    every logged run is already present in the local ledger tracking ref. Stops
    at the first failure: what stopped one (no network, another publish holding
    the fetch lock) stops the next, and the next publish starts again from the
    oldest."""
    if limit <= 0:
        return []
    runs_dir = Path(runs_dir or RUNS_DEFAULT)
    repo = Path(repo or REPO)
    local_tip = _local_ledger_tip(repo, remote, branch, env=env)
    if not pending_runs(runs_dir, repo, local_tip, env=env):
        return []
    tip = ledger_tip(repo, remote, branch, env=env)
    done: list[tuple[str, str]] = []
    for tag in pending_runs(runs_dir, repo, tip, env=env)[:max(0, limit)]:
        try:
            outcome = publish_run(tag, runs_dir, remote=remote, branch=branch,
                                  repo=repo, env=env)
        except Exception as exc:  # noqa: BLE001 - noted, and retried next time
            _note_publish(runs_dir / tag, f"catch-up publish failed: {exc!r}")
            done.append((tag, f"failed: {exc}"))
            break
        _note_publish(runs_dir / tag, f"{outcome} (caught up by a later publish)")
        done.append((tag, outcome))
    return done


def publish_all_pending(runs_base: Path | None = None, *,
                        remote: str = "origin", branch: str = LEDGER_BRANCH,
                        repo: Path | None = None, env: dict | None = None,
                        limit: int = LEDGER_CATCH_UP_LIMIT
                        ) -> list[tuple[str, str]]:
    """Drain unpublished runs across every lane under `runs_base`
    (`pending_run_dirs`), bounded by `limit` total runs and stopping at the
    first failure."""
    if limit <= 0:
        return []
    done: list[tuple[str, str]] = []
    for lane_dir in pending_run_dirs(runs_base):
        remaining = limit - len(done)
        if remaining <= 0:
            break
        batch = publish_pending(lane_dir, remote=remote, branch=branch,
                                repo=repo, env=env, limit=remaining)
        done.extend(batch)
        if any(outcome.startswith("failed") for _, outcome in batch):
            break
    return done


def _note_publish(run_dir: Path, line: str) -> None:
    try:
        with open(run_dir / LEDGER_PUBLISH_LOG, "a") as log:
            log.write(f"{datetime.now(timezone.utc):%Y-%m-%dT%H:%M:%SZ} {line}\n")
    except OSError:
        pass


def summaries_under(runs_dir: Path) -> list[Path]:
    """Every run summary, oldest first, so a backfill replays history in order."""
    def stamp(path: Path) -> str:
        try:
            finished = json.loads(path.read_text()).get("finished_utc")
        except (OSError, json.JSONDecodeError):
            finished = None
        # Fall back to mtime for summaries from before finished_utc existed;
        # the ISO stamp and a float sort cannot be compared, so stringify.
        return finished or datetime.fromtimestamp(
            path.stat().st_mtime, tz=timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    found = list(runs_dir.glob("*/summary.json"))
    return sorted(found, key=stamp)


def unpublished_tags(state: dict, snapshot: Path | None = None
                     ) -> list[str] | None:
    """Tags this record holds that the committed snapshot has never carried.

    ``None`` when there is no committed snapshot to compare against: a clone
    without one cannot tell an unpublished backlog from a fresh checkout, and
    guessing would make the alarm below fire on every machine forever.
    """
    snapshot = DATA if snapshot is None else snapshot
    if not snapshot.is_file():
        return None
    published = {a.get("tag") for a in load_snapshot(snapshot).get("attempts")
                 or [] if isinstance(a, dict)}
    return [a.get("tag") for a in state.get("attempts") or []
            if isinstance(a, dict) and a.get("tag") not in published]


def sync(runs_dir: Path, ledger: Path, *, quiet: bool = False,
         snapshot: Path | None = None) -> int:
    """Record every summary on disk the live ledger is missing.

    This is the self-healing half of the record. Recording is best-effort by
    design -- ``civ6_play.py`` swallows a recording failure so a finished game
    is never lost to a bookkeeping error -- which only works if something
    routinely comes back for what was missed. The climb loop calls this before
    every attempt for exactly that reason.

    ★★★★★ AND IT IS THEREFORE THE ONLY PLACE AN UNPUBLISHED BACKLOG CAN BE
    SAID OUT LOUD. Recording a summary into the live ledger was never the last
    step: the ledger sits outside the repository, and a row reaches the record
    only when somebody lands a ``publish``. `check` reports that -- to nobody,
    because nothing runs `check`; it is a command a person types. So 76
    attempts played between 2026-08-16 and 2026-08-19 on `mbp-m5-max-128`,
    every one of them correctly recorded here, were in no published snapshot
    and nothing ever said so. `heal_the_ladder` calls this function before
    every attempt, on the machine that owns the ledger -- the one hook in the
    fleet guaranteed to run between games -- so the backlog is named there,
    every 45 minutes, in the log the supervisor already writes. It stays a
    report: publishing lands a repository change and belongs in a pull request.
    """
    paths = summaries_under(runs_dir)
    recorded = skipped = broken = diagnostics = 0
    with ledger_lock(ledger):
        state = load(ledger)
        seen = {a.get("tag") for a in state["attempts"]}
        for path in paths:
            try:
                summary = with_diagnostic(json.loads(path.read_text()), path)
            except (OSError, json.JSONDecodeError) as exc:
                print(f"unreadable summary {path}: {exc}", file=sys.stderr)
                broken += 1
                continue
            if "diagnostic" in summary:
                diagnostics += 1
                continue
            if summary.get("tag") in seen:
                skipped += 1
                continue
            summary = with_bridge_health(summary, path)
            summary = with_conquest(summary, path)
            summary = with_air_supply(summary, path)
            if apply(state, summary):
                seen.add(summary.get("tag"))
                recorded += 1
            else:
                skipped += 1
        if recorded:
            save(state, ledger)
        held = len(state["attempts"])
    if not quiet or recorded or broken:
        print(f"recorded {recorded} attempt(s), {skipped} already in the ledger"
              + (f", {diagnostics} saved-game diagnostic(s) excluded" if diagnostics else "")
              + (f", {broken} unreadable" if broken else "")
              + f"; ledger holds {held}")
    backlog = unpublished_tags(state, snapshot)
    if backlog:
        print(f"LADDER: {len(backlog)} recorded attempt(s) are in no published "
              f"snapshot, oldest {backlog[0]} — run `civ6_ladder.py publish` "
              f"and land it, or they are on this machine only")
    return 0


def publish(ledger: Path, snapshot: Path | None = None,
            markdown: Path | None = None) -> int:
    """Fold this machine's live ledger INTO the repository's snapshot.

    ⚠⚠⚠ THIS USED TO BE A WHOLESALE OVERWRITE AND THAT IS HOW 76 GAMES WENT
    UNRECORDED. See ``merge_state``: with two live seats in the fleet, the
    shared document is not any one machine's ledger, and writing one over it
    is how the other seat's rows leave the record. Merging cannot drop a
    committed row, so publishing is safe from whichever seat happens to run
    it, and a seat that has never published can still land its history later.
    """
    snapshot = DATA if snapshot is None else snapshot
    markdown = LEDGER if markdown is None else markdown
    live = load(ledger)
    committed = load_snapshot(snapshot)
    state, added = merge_state(committed, live)
    snapshot.write_text(json.dumps(state, indent=2, sort_keys=True) + "\n")
    markdown.write_text(markdown_for(state))
    print(f"published {len(state['attempts'])} attempt(s) to {snapshot} and "
          f"{markdown} ({len(added)} new from {ledger}, "
          f"{len(committed.get('attempts') or [])} already committed)")
    return 0


def render(snapshot: Path | None = None, markdown: Path | None = None) -> int:
    """Rewrite the markdown from the COMMITTED snapshot, importing nothing.

    ⚠⚠ `publish` IS NOT THE TOOL FOR A RENDERING CHANGE, and the difference is
    not obvious from either name. `publish` reads this machine's live ledger,
    which `load` seeds from the snapshot and then tops up with every local run —
    so a contributor who changes how a row is drawn and reaches for `publish` to
    regenerate the file also lands however many attempts their own machine
    happens to be holding. Running it here on a change that touched only
    `markdown_for` would have added eighteen rows from this laptop's own
    fortnight-old experiments to the shared record, dated before the newest row
    already published, with nothing in the diff to say why the count moved.

    Landing run data is `publish`'s job and a deliberate act. Redrawing the
    table is this one, and it cannot import anything: there is no ledger in the
    signature to import from.
    """
    snapshot = DATA if snapshot is None else snapshot
    markdown = LEDGER if markdown is None else markdown
    state = json.loads(snapshot.read_text())
    markdown.write_text(markdown_for(state))
    print(f"rendered {len(state.get('attempts', []))} attempt(s) from {snapshot} "
          f"to {markdown}")
    return 0


def newest_attempt_age_hours(state: dict, now: datetime | None = None
                             ) -> float | None:
    """Hours since the newest recorded attempt, or `None` when there are none.

    The one definition of "when did this project last play a game". `check`
    reports it to a human and `ops/ladder_watchdog.py` acts on it, and those two
    must never be able to disagree about what stale means — a watchdog that
    restarts the supervisor on a different clock than the check that reports it
    is a watchdog nobody can reason about.
    """
    newest = None
    for a in state.get("attempts") or []:
        if a.get("utc") and (newest is None or a["utc"] > newest):
            newest = a["utc"]
    if newest is None:
        return None
    now = now or datetime.now(timezone.utc)
    stamp = datetime.strptime(newest, "%Y-%m-%dT%H:%M:%SZ").replace(
        tzinfo=timezone.utc)
    return (now - stamp).total_seconds() / 3600


def staleness_problem(state: dict, stale_hours: float,
                      now: datetime | None = None) -> str | None:
    """The staleness sentence, or `None` when the loop is producing attempts."""
    age = newest_attempt_age_hours(state, now=now)
    if age is None:
        return "the ledger holds no attempts at all"
    if age > stale_hours:
        return (f"newest recorded attempt is {age:.1f}h old "
                f"(limit {stale_hours:g}h) — is the supervisor running?")
    return None


def opening_tempo_problem(attempts: list[dict], floor: float,
                          window: int = 10) -> str | None:
    """The tempo alarm: has the opening gone slow across the recent window?

    Reads the MEDIAN second-city turn over the newest `window` rows that carry
    one, because a single late founding is ordinary map variance — six of the
    35 runs measured sat past t35 and three of those still finished within 250
    points. A median that slips is the empire, not the map.

    Returns None when too few rows carry the column to say anything, which is
    the honest answer for a ledger recorded before the column existed.
    """
    turns = [a["city_two_turn"] for a in attempts
             if isinstance(a.get("city_two_turn"), int)]
    if len(turns) < window:
        return None
    recent = sorted(turns[-window:])
    middle = len(recent) // 2
    median = (recent[middle] if len(recent) % 2
              else (recent[middle - 1] + recent[middle]) / 2)
    if median <= floor:
        return None
    return (f"opening tempo regressed: median second city at turn {median:g} "
            f"over the last {window} recorded runs (floor {floor:g}) — the "
            f"ladder's strongest correlate with final lead")


def check(runs_dir: Path, ledger: Path, stale_hours: float | None,
          snapshot: Path | None = None, now: datetime | None = None,
          min_applied: float | None = None,
          heartbeat_minutes: float | None = None,
          heartbeat: Path | None = None,
          max_city_two_turn: float | None = None,
          unmeasured_limit: int = 5) -> int:
    """Exit nonzero when the record is behind the truth on disk.

    Three separate failures, reported together, because they have three
    different remedies: unrecorded summaries want ``sync``, a trailing
    snapshot wants ``publish`` (landed as a PR), and a stale newest-summary
    means the supervisor itself has stopped playing.
    """
    snapshot = DATA if snapshot is None else snapshot
    problems = []
    state = load(ledger)
    seen = {a.get("tag") for a in state["attempts"]}
    paths = summaries_under(runs_dir)

    unrecorded = []
    for path in paths:
        try:
            tag = json.loads(path.read_text()).get("tag")
        except (OSError, json.JSONDecodeError):
            continue
        if tag not in seen:
            unrecorded.append(tag)
    if unrecorded:
        problems.append(f"{len(unrecorded)} summary(ies) on disk are not in the "
                        f"live ledger (run `civ6_ladder.py sync`)")

    # ⚠⚠⚠ BY TAG, NEVER BY COUNT. `behind = len(live) - len(published)` was
    # the whole snapshot comparison, and on a fleet with two live seats it is
    # not a comparison at all: on 2026-08-23 this machine held 331 attempts
    # and the snapshot 349, so `behind` was -18 and `check` printed "snapshot
    # in step" -- while 76 of this machine's games were in no published record
    # and 94 published rows were in no ledger here. The alarm that exists to
    # say the record is behind the truth on disk could not see either.
    fork = None
    if snapshot.is_file():
        published = json.loads(snapshot.read_text())
        published_tags = {a.get("tag") for a in published.get("attempts") or []
                          if isinstance(a, dict)}
        unpublished = unpublished_tags(state, snapshot) or []
        if unpublished:
            problems.append(
                f"{len(unpublished)} attempt(s) recorded here are in no "
                f"published snapshot, oldest {unpublished[0]} (run "
                f"`civ6_ladder.py publish` and land it)")
        # The other direction is NOT a failure: another seat playing games
        # this machine has never seen is the normal state of a multi-seat
        # fleet, and `publish` merges rather than replaces, so it is also not
        # a hazard. It is still worth saying out loud, because it is the
        # difference between "this ledger is the record" and "this ledger is
        # one seat's share of it" -- and the rung gate reads the union.
        local = {a.get("tag") for a in state["attempts"]}
        elsewhere = [tag for tag in published_tags if tag not in local]
        if elsewhere:
            fork = (f"{len(elsewhere)} published attempt(s) were recorded by "
                    f"another seat and are not in this machine's live ledger; "
                    f"`publish` merges, so this is a fleet with more than one "
                    f"Civilization VI seat, not a lost record")

    if stale_hours is not None:
        now = now or datetime.now(timezone.utc)
        stale = staleness_problem(state, stale_hours, now=now)
        if stale:
            problems.append(stale)

    if min_applied is not None:
        # The newest attempt that measured itself, not the newest attempt: a
        # run that died before its first turn has no rate and is the
        # staleness check's problem, not this one's.
        measured = [a for a in state["attempts"] if a.get("applied_pct") is not None]
        if measured:
            latest = max(measured, key=lambda a: a.get("utc") or "")
            if latest["applied_pct"] < min_applied:
                problems.append(
                    f"bridge health regressed: {latest['applied_pct']:g}% of "
                    f"orders applied on {latest.get('tag')} (floor "
                    f"{min_applied:g}%) — read the refusal ledger, "
                    f"docs/CIV6_COMPUTER_CONTROL.md")
        # ⚠⚠ A GAP IN MEASUREMENT IS NOT A GAP IN ATTEMPTS, AND NOTHING WAS
        # WATCHING FOR IT. The reasoning above is right for ONE unmeasured run
        # and wrong for a run of them: this floor only ever reads attempts that
        # carry a rate, so an instrument that goes dark makes it silently
        # unfalsifiable, while `--stale-hours` stays quiet because attempts are
        # still arriving. Measured on the live ledger 2026-08-18: attempts 266
        # to 306 — forty-one consecutive games, every one of them played to the
        # 250-turn clock, INCLUDING BOTH SETTLER WINS — recorded no rate at all,
        # and `check` was green throughout. The bridge health of the project's
        # only two external results is therefore unknown.
        dark = trailing_unmeasured(state["attempts"])
        if dark >= unmeasured_limit:
            problems.append(
                f"bridge health is unmeasured on the last {dark} attempt(s) "
                f"(limit {unmeasured_limit}): no `applied_pct` reached the "
                f"ledger, so the {min_applied:g}% floor cannot fire on them. "
                f"An unmeasured bridge is not a healthy one — check that the "
                f"run summaries carry `orders_seen`")

    if max_city_two_turn is not None:
        problem = opening_tempo_problem(state["attempts"], max_city_two_turn)
        if problem:
            problems.append(problem)

    if heartbeat_minutes is not None:
        problem = runtime_heartbeat_problem(
            heartbeat or RUNTIME_HEARTBEAT_DEFAULT, heartbeat_minutes, now=now)
        if problem:
            problems.append(problem)

    for problem in problems:
        print(f"LADDER: {problem}")
    if fork:
        print(f"ladder note: {fork}")
    if not problems:
        print(f"ladder current: {len(state['attempts'])} attempt(s) recorded, "
              f"snapshot in step")
    return 1 if problems else 0


def cell(value) -> str:
    """One table cell: an em dash for absent, the value for everything else.

    ⚠⚠ `value or "—"` IS THE BUG THIS REPLACES, AND IT HID THE ONE NUMBER THE
    LADDER EXISTS TO REPORT. Civilization VI's Score Victory is victory type
    `0`, and `0` is falsy — so the rung table rendered the victory type of a
    score win as `?`, and score at the turn limit is the ONLY victory this
    ladder's 250-turn cap can reach. The first claimed rung in the project's
    history would have published with its victory type unknown.

    Absent and zero are different answers and every cell here must be able to
    tell them apart, so no caller gets to write the short version again.
    """
    return "—" if value is None or value == "" else str(value)


def tech_cell(attempt: dict, mark: int = 150) -> str:
    """`ours/rival` at the mark, either half `—` when unknown; `—` for neither."""
    ours = attempt.get(f"techs_at_{mark}")
    rival = attempt.get(f"rival_techs_at_{mark}")
    if ours is None and rival is None:
        return "—"
    return f"{cell(ours)}/{cell(rival)}"


def launch_cell(attempt: dict) -> str:
    """`n/4` launches with the Spaceport and last-launch turns; `—` when the
    run predates the export (`launches_completed` None)."""
    done = attempt.get("launches_completed")
    if done is None:
        return "—"
    text = f"{done}/{len(SPACE_RACE_STAGES)}"
    if attempt.get("spaceport_turn") is not None:
        text += f" port t{attempt['spaceport_turn']}"
    if attempt.get("last_launch_turn") is not None:
        text += f" last t{attempt['last_launch_turn']}"
    return text


def victory_board(state: dict) -> list[tuple[int, str | None, dict]]:
    """Every victory condition, and the date each was first beaten per rung.

    ★★★★★ THE OBJECTIVE LIST IS FIVE VICTORY TYPES AT ONE DIFFICULTY AND THE
    RECORD HAD ONE SLOT FOR THEM. `wins` is keyed by difficulty alone and holds
    the earliest win there, which is exactly right for claiming a rung and
    cannot represent "Settler, but by Science this time". This is that record.

    Rows come from the host's `GameInfo.Victories()` when a run has exported it,
    so a condition this install offers and nobody has beaten is still a visible
    empty row rather than a silent absence — the difference between a checklist
    and a list of things that happened. Before any run exports the table, the
    rows are the indices that have actually been won, which is the same
    conservative fallback the rest of this file takes.
    """
    beaten: dict[int, dict[str, str]] = {}
    names: dict[int, str] = {}
    for entry in state.get("attempts") or []:
        if not isinstance(entry, dict):
            continue
        index = entry.get("victory")
        difficulty = entry.get("difficulty")
        # The same three conditions the rung claim demands: we won it, the game
        # was the one the run configured, and the difficulty is a rung. A win in
        # a game that drifted off its settings claims nothing here either.
        if index is None or not entry.get("won") or not entry.get("configured"):
            continue
        if difficulty not in NAMES:
            continue
        name = entry.get("victory_type")
        if name and index not in names:
            names[index] = str(name)
        stamp = entry.get("utc")
        held = beaten.setdefault(index, {}).get(difficulty)
        # Earliest wins, by the clock — the same rule and the same reason as the
        # rung claim above: the milestone is when it was first done.
        if held is None or (stamp or "￿") < held:
            beaten[index][difficulty] = stamp
    if not beaten and not state.get("victory_types"):
        return []
    rows: list[tuple[int, str | None, dict]] = []
    seen: set[int] = set()
    for row in state.get("victory_types") or []:
        if not isinstance(row, dict):
            continue
        index = row.get("index")
        if not isinstance(index, int) or index in seen:
            continue
        seen.add(index)
        name = row.get("type") or names.get(index)
        rows.append((index, str(name) if name else None, beaten.get(index, {})))
    # Anything won whose index the exported table does not carry still belongs
    # on the board: the win is the evidence, the table is only the gloss.
    for index in sorted(set(beaten) - seen):
        rows.append((index, names.get(index), beaten[index]))
    return rows


def same_game_note(attempts: list) -> list[str]:
    """One line saying whether every recorded row was the same game.

    ⚠ A LADDER IS A COMPARISON, AND A COMPARISON NEEDS THE ROWS TO BE THE SAME
    GAME. `civ6_play.py` checks the ruleset and the optional modes from inside
    the running game and refuses a run that does not match, but none of that
    reached this record: rows carried neither field, so "these are all Settler
    games" was an assertion with no evidence under it.

    Rows recorded before those fields existed answer `None`, which is reported as
    unverified rather than folded in with the ones that agree — an old row is not
    a row that was checked.

    ⚠ AND `?` BELONGS IN THAT SAME BUCKET, not in the list of rulesets recorded.
    `?` is the mod's answer for a readback that failed (`UNREADABLE`), so a row
    carrying it was never checked either — but because it is a truthy string it
    used to be printed as a ruleset this record had observed, and the published
    prose read "Rulesets recorded: ?, RULESET_EXPANSION_2" over three rows whose
    ruleset nobody knows.
    """
    if not attempts:
        return []
    rulesets = {a.get("ruleset") for a in attempts if isinstance(a, dict)}
    unverified = sum(
        1 for a in attempts if isinstance(a, dict)
        and a.get("ruleset") in (None, UNREADABLE))
    named = sorted(r for r in rulesets if r and r != UNREADABLE)
    moded = sorted({
        mode
        for a in attempts if isinstance(a, dict)
        for mode in (a.get("modes") or [])
    })
    out = ["Every row above is one game's settings as the game itself reported "
           "them, not as the command line asked for them."]
    if named:
        out.append(f"Rulesets recorded: {', '.join(named)}.")
    if unverified:
        out.append(
            f"{unverified} row(s) carry no ruleset readback — the run predates "
            f"it, or the game could not report one — and are unverified rather "
            f"than agreed. Unverified is not a mismatch: those games were "
            f"played and their endings stand.")
    # ⚠ AND THE ROWS WHERE THAT WENT WRONG SAY SO, because a row is never
    # rewritten. Three games were filed as `wrong_ruleset` on an UNREADABLE
    # readback rather than a differing one — `civvis-20260818T032030Z` at 223
    # turns and score 937, `040903Z` at 250/1138, `045332Z` at 250/683 — and
    # without this line the sentence above contradicts the table below, where
    # all three still read `wrong_ruleset` and `configured: NO`.
    misfiled = sum(
        1 for a in attempts if isinstance(a, dict)
        and a.get("reason") == "wrong_ruleset"
        and a.get("ruleset") in (None, UNREADABLE))
    if misfiled:
        out.append(
            f"⚠ {misfiled} of those row(s) were nevertheless recorded as "
            f"`wrong_ruleset` and non-comparable, back when an unreadable "
            f"readback and a differing one were the same answer. They were "
            f"played to the end; rows are never rewritten, so the misfiling "
            f"stands in the record and this line is how it is known.")
    if moded:
        out.append(
            f"⚠ Optional game modes were on in some rows: {', '.join(moded)}. "
            f"A mode adds units and rules CIVVIS does not model, so those rows "
            f"are not measuring the same game as the rest.")
    return ["", " ".join(out), ""]


def victory_census(attempts: list) -> list[tuple[int, str | None, int]]:
    """Which victory conditions have actually ended a game here, most first.

    ★★★★★ THE LADDER HELD THIS ANSWER FOR 307 ATTEMPTS AND NEVER REPORTED IT.
    Each row already carried the terminal event's victory index; nothing ever
    grouped by it, so the one empirical fact the record can offer about lane
    reachability — which conditions complete inside 250 turns at this
    difficulty, as demonstrated by the rivals who complete them — was sitting in
    a column no reader could see. Every objective this controller has been
    pointed at was chosen from argument, not from this table.

    A name is attached only where some run in the record exported the host's own
    `GameInfo.Victories()` for that index. Indices never seen with a name stay
    unnamed rather than being guessed into one.
    """
    counts: dict[int, int] = {}
    names: dict[int, str] = {}
    for attempt in attempts:
        if not isinstance(attempt, dict):
            continue
        index = attempt.get("victory")
        if index is None:
            continue
        counts[index] = counts.get(index, 0) + 1
        name = attempt.get("victory_type")
        if name and index not in names:
            names[index] = str(name)
    # Commonest first; the index breaks ties so the table is deterministic.
    return sorted(((index, names.get(index), count)
                   for index, count in counts.items()),
                  key=lambda row: (-row[2], row[0]))


#: The `reason` buckets the attrition table counts; anything else is `other`.
ATTRITION_REASONS = ("killed", "operator_retired", "abandoned", "stopped",
                     "game exited", "timeout")
ATTRITION_DAYS = 14


def game_tag(tag: str | None) -> str:
    """One GAME's tag, with any `-contN` continuation suffix removed.

    A parked game is reloaded from its autosave under `<tag>-contN` and played
    on, and each segment writes its own ledger row. The segments are one game:
    the arm a live screen dealt belongs to it (`civ6_civvis_climb.screen_stem`
    strips the same suffix for exactly that reason), and so does its ending.
    """
    return re.sub(r"-cont\d+$", "", tag or "")


def _continuation_index(tag: str | None) -> int:
    """Which segment of its game a tag is: 0 for the first, N for `-contN`."""
    found = re.search(r"-cont(\d+)$", tag or "")
    return int(found.group(1)) if found else 0


def games_from_attempts(attempts: list) -> list[list[dict]]:
    """The attempt rows grouped into games, each game's segments in order.

    Games are ordered by their final segment's `utc` so the caller can read
    them chronologically; a group whose rows carry no `utc` sorts first.
    """
    groups: dict[str, list[dict]] = {}
    for attempt in attempts:
        if not isinstance(attempt, dict):
            continue
        groups.setdefault(game_tag(attempt.get("tag")), []).append(attempt)
    games = [sorted(rows, key=lambda row: _continuation_index(row.get("tag")))
             for rows in groups.values()]
    return sorted(games, key=lambda rows: rows[-1].get("utc") or "")


def attrition_census(attempts: list, days: int = ATTRITION_DAYS
                     ) -> list[tuple[str, dict]]:
    """How the harness ended GAMES, per UTC day, over the newest `days` days:
    ``[(day, {reason: count, ..., "other": n, "won": n, "restarts": n}), ...]``
    oldest first.

    ⭐ THE HARNESS DECIDES FAR LESS OF THE RECORD THAN THIS TABLE USED TO SAY,
    AND THE TABLE WAS THE REASON NOBODY KNEW. It counted attempt ROWS, and a
    parked game reloaded from its autosave writes one row per segment: the
    parked segment ends `killed`, then `<tag>-cont1` plays on and ends however
    the game really ended. Measured over the committed ledger's 911 rows:

        killed rows        119
        killed GAMES        31   — 88 of the 119, 74%, were restarts

    So `killed` was the second-largest bucket in a table read as "the harness
    ended most of these games", and per game it is the fifth: 408 `stopped`,
    242 `abandoned`, 66 `game exited`, 39 `operator_retired`, 31 `killed` over
    831 games. A measurement saying the harness ruins the record has to be the
    measurement's fault first.

    Each game is counted once, under its FINAL segment's reason and day —
    the row that says how the game actually ended. The restarts are real
    harness cost and stay visible in their own column rather than being folded
    into an ending they did not produce.

    `won` is carried beside the buckets because a won game also ends
    `stopped`, and a day of stops is either a bad day or a good one.

    The window is anchored on the NEWEST game's day, not the clock: the
    markdown is regenerated by a test that requires byte equality with the
    committed copy, and a wall-clock window would make that test go stale
    overnight with no change to the record.
    """
    games = games_from_attempts(attempts)
    dated = [(rows[-1].get("utc") or "", rows) for rows in games]
    days_seen = sorted({utc[:10] for utc, _ in dated if len(utc) >= 10})
    if not days_seen:
        return []
    newest = datetime.strptime(days_seen[-1], "%Y-%m-%d")
    since = (newest - timedelta(days=days - 1)).strftime("%Y-%m-%d")
    table: dict[str, dict] = {}
    for utc, rows in dated:
        day = utc[:10]
        if len(day) < 10 or day < since:
            continue
        row = table.setdefault(
            day, {reason: 0 for reason in ATTRITION_REASONS}
            | {"other": 0, "won": 0, "restarts": 0})
        ending = rows[-1]
        reason = ending.get("reason")
        row[reason if reason in ATTRITION_REASONS else "other"] += 1
        row["restarts"] += len(rows) - 1
        # A win is the game's, not a segment's: a game resumed and then won
        # counts once, and a segment that ended parked never claims one.
        if any(segment.get("won") for segment in rows):
            row["won"] += 1
    return sorted(table.items())


def markdown_for(state: dict) -> str:
    wins = state["wins"]
    attempts = state["attempts"]
    lines = [
        "# The Civilization VI difficulty ladder",
        "",
        "What the controller in `tools/civ6_control` has actually beaten, and when.",
        "A rung is claimed only by a victory event naming the controller's own team,",
        "in a game whose settings marker proves it was the game the run configured.",
        "`tools/civ6_ladder.py` writes this file; do not edit it by hand — a",
        "test regenerates it from `docs/civ6_ladder.json` and fails if they differ.",
        "",
        "`victory` is Civilization VI's own victory identifier as the",
        "`TeamVictory` event reported it, kept raw on purpose: a guessed name is",
        "how an unfireable type literal hides (see `.github/workflows/tests.yml`).",
        "`type` beside it is not a guess either — it is the row the index names in",
        "the host's own `GameInfo.Victories()`, exported by the agent mod as",
        "`seat.victory_types` and joined by `tools/civ6_ladder.py`. A run recorded",
        "before that export carries the index alone and reads `—` here.",
        "",
        "| rung | difficulty | beaten (UTC) | victory | type | turns | run |",
        "|---|---|---|---|---|---|---|",
    ]
    for index, (key, label) in enumerate(LADDER, start=1):
        win = wins.get(key)
        if win:
            lines.append(f"| {index} | {label} | {cell(win.get('utc'))} | "
                         f"{cell(win.get('victory'))} | {cell(win.get('victory_type'))} | "
                         f"{cell(win.get('turns'))} | `{win.get('tag')}` |")
        else:
            lines.append(f"| {index} | {label} | — | | | | |")
    lines += ["", f"Attempts recorded: {len(attempts)}.", ""]
    lines += same_game_note(attempts)

    board = victory_board(state)
    if board:
        lines += [
            "## Which victories have been won, per difficulty",
            "",
            "A rung is claimed by the FIRST win at a difficulty; this table is the",
            "other question — which of Civilization VI's victory conditions the",
            "controller has beaten, and where. The two differ as soon as a second",
            "victory type is won at a rung already claimed, which the rung table",
            "records as an ordinary repeat.",
            "",
            "Rows are the host's own `GameInfo.Victories()`, so a condition this",
            "install offers and nobody has won still appears, empty.",
            "",
            "| victory | type | " + " | ".join(label for _, label in LADDER) + " |",
            "|---|---|" + "---|" * len(LADDER),
        ]
        for index, name, beaten in board:
            row = " | ".join(cell(beaten.get(key)) for key, _ in LADDER)
            lines.append(f"| {cell(index)} | {cell(name)} | {row} |")
        lines.append("")

    endings = victory_census(attempts)
    if endings:
        lines += [
            "## How these games ended",
            "",
            "Every terminal `TeamVictory` in the record, ours and the rivals'.",
            "A rival completing a victory condition is the strongest evidence",
            "available that the condition is reachable inside this profile's turn",
            "budget — it is a rival, at Settler, on the same map and clock. Lanes",
            "absent from this table have never been completed by anyone here.",
            "",
            "| victory | type | games | of ended |",
            "|---|---|---|---|",
        ]
        total = sum(count for _, _, count in endings)
        for index, name, count in endings:
            share = f"{100.0 * count / total:.0f}%" if total else "—"
            lines.append(f"| {cell(index)} | {cell(name)} | {count} | {share} |")
        lost = sum(1 for a in attempts
                   if isinstance(a, dict) and a.get("defeat"))
        # A defeat IS a terminal ending; it is simply not a `TeamVictory`, so it
        # is absent from the table above and used to be swept into "the rest"
        # alongside the stalls it is nothing like.
        lines += ["",
                  f"{total} of {len(attempts)} attempts reached a terminal "
                  "victory event"
                  + (f", and {lost} more ended in our own elimination"
                     if lost else "")
                  + "; the rest stalled, exited, or were stopped before one.",
                  ""]

    attrition = attrition_census(attempts)
    if attrition:
        lines += [
            f"## How the harness ended games, per day (last {ATTRITION_DAYS} days)",
            "",
            "GAMES by the recorded `reason` of the row that ended them, per UTC",
            "day, over the fourteen days ending on the newest game. `killed` is",
            "the wedge watchdog or the supervisor stopping a parked game;",
            "`operator_retired` a human ending it; `abandoned` the harness's own",
            "early-stop policy; `stopped` the game reaching its end — a win ends",
            "`stopped` too, so `won` is carried beside it. When the first two",
            "columns carry most of a day, the harness decided the record, not",
            "the game.",
            "",
            "⚠ ONE GAME IS ONE ROW HERE, WHICH IT WAS NOT BEFORE. A parked game",
            "reloaded from its autosave writes a ledger row per segment: the",
            "parked segment ends `killed`, then `<tag>-cont1` plays on and ends",
            "however the game really ended. Counting rows put every restart in",
            "the `killed` column — 119 rows against 31 games on the committed",
            "ledger, 74% of them restarts — and made this table read as though",
            "the harness ended most of the record when per game it is the",
            "smallest ending of the five. The restarts are real harness cost, so",
            "they keep their own column instead of being folded into an ending",
            "they did not produce.",
            "",
            "| day | " + " | ".join(ATTRITION_REASONS)
            + " | other | games | restarts | won |",
            "|---|" + "---|" * (len(ATTRITION_REASONS) + 4),
        ]
        for day, counts in attrition:
            total = sum(counts[reason] for reason in ATTRITION_REASONS) + counts["other"]
            lines.append(
                f"| {day} | "
                + " | ".join(str(counts[reason]) for reason in ATTRITION_REASONS)
                + f" | {counts['other']} | {total} | {counts['restarts']}"
                f" | {counts['won']} |")
        lines.append("")

    if attempts:
        lines += [
            "## Every attempt",
            "",
            "`outcome` is what the game did, not what the harness saw last.",
            "`defeat` means this controller was eliminated and the game said so;",
            "`rival victory` means another team completed a victory condition.",
            "Without a recorded victory or elimination, `stopped`, `stalled` and",
            "`timeout` describe how the harness ended the run, not a game outcome;",
            "`abandoned` means the harness stopped under a recorded early-stop",
            "policy: either five turns below a measured expected-win floor, or",
            "five post-turn-100 turns below the configured leader score ratio",
            "while trailing visible science and culture leaders — a loss it chose",
            "not to play out.",
            "A ledger that cannot tell defeat from a wedge cannot be used to",
            "compare anything, and until `defeat` existed here the two were the",
            "same row.",
            "",
            "`techs@150` is our completed-tech count against the best rival's at",
            "the first board of turn 150 (`tech_marks`); `—` when the run never",
            "reached it or predates the state export.",
            "",
            "`launches` is the space race as of the run's LAST board",
            "(`launch_marks`): launches completed out of four (Earth Satellite,",
            "Moon Landing, Mars Colony, Exoplanet Expedition), then the turn the",
            "first finished Spaceport appeared (`port`) and the turn the latest",
            "launch first showed (`last`), each omitted when it never happened;",
            "`—` when the run predates the `science_projects` export. Emperor",
            "games that reach t200 lay a Spaceport and complete one to three",
            "launches before a rival wins at t213–228, and until this column",
            "the row could not tell that seat from one that never left the",
            "ground.",
            "",
            "| run | difficulty | playing for | configured | outcome | turns | score "
            "| techs@150 (ours/rival) | launches | ended |",
            "|---|---|---|---|---|---|---|---|---|---|",
        ]
        # ⚠ THE NEWEST FORTY BY THE CLOCK, NOT THE LAST FORTY APPENDED. The
        # published record interleaves two live seats and is topped up by
        # `sync` backfills, so append order is ARRIVAL order and stopped being
        # chronology the first time an attempt was recorded late. Sorted
        # stably, so rows sharing a stamp keep the order they were recorded in.
        for a in sorted(attempts, key=lambda row: row.get("utc") or "")[-40:]:
            outcome = ("win" if a["won"]
                       else "defeat" if a.get("defeat")
                       else "rival victory" if a.get("victory") is not None
                            and a.get("won") is False
                       else cell(a.get("reason")))
            difficulty = NAMES.get(a.get("difficulty"), a.get("difficulty"))
            lines.append(
                f"| `{a.get('tag')}` | {cell(difficulty)} "
                f"| {cell(a.get('victory_target'))} "
                f"| {'yes' if a['configured'] else 'NO'} | {outcome} "
                f"| {cell(a.get('turns'))} | {cell(a.get('score'))} "
                f"| {tech_cell(a)} "
                f"| {launch_cell(a)} "
                f"| {cell(a.get('utc'))} |")
        lines.append("")
    return "\n".join(lines)


def show(ledger: Path) -> int:
    print(markdown_for(load(ledger)))
    return 0


def next_rung(ledger: Path) -> int:
    """Print the lowest difficulty not yet beaten, for a driver to pick up."""
    state = load(ledger)
    for key, _ in LADDER:
        if key not in state["wins"]:
            print(key)
            return 0
    print("")  # every rung beaten
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--runs", type=Path, default=RUNS_DEFAULT,
                    help="runs directory the live ledger sits beside")
    ap.add_argument("--ledger", type=Path, default=None,
                    help="live ledger path (default: <runs>/ladder.json)")
    sub = ap.add_subparsers(dest="command", required=True)
    rec = sub.add_parser("record")
    rec.add_argument("summary", type=Path)
    sub.add_parser("sync")
    sub.add_parser("publish")
    sub.add_parser(
        "render",
        help="redraw the markdown from the committed snapshot; imports "
             "no runs, unlike `publish`")
    chk = sub.add_parser("check")
    chk.add_argument("--stale-hours", type=float, default=None)
    chk.add_argument("--min-applied", type=float, default=None,
                     help="fail when the newest measured run applied under "
                          "this percentage of its orders")
    wat = sub.add_parser(
        "watch",
        help="only the origin/main watcher probe, for loops that poll it")
    wat.add_argument("--minutes", type=float, default=10.0)
    chk.add_argument("--max-unmeasured", type=int, default=5,
                     help="consecutive newest attempts allowed to record no "
                          "bridge-health rate before that is itself a problem "
                          "(default 5); only read when --min-applied is set, "
                          "because it is that floor this keeps falsifiable")
    chk.add_argument("--max-city-two-turn", type=float, default=None,
                     help="fail when the MEDIAN second-city founding turn over "
                          "the last ten recorded runs exceeds this — the "
                          "ladder's strongest measured correlate with final "
                          "lead (r=-0.49; by t30 median lead -59, after t30 "
                          "-717)")
    chk.add_argument("--heartbeat-minutes", type=float, default=None,
                     help="fail when the origin/main watcher's heartbeat is "
                          "older than this, unreadable, or reporting an "
                          "error (skipped on machines with no runtime cache)")
    sub.add_parser("show")
    sub.add_parser("next")
    pub = sub.add_parser(
        "publish-run",
        help="append one run's summary.json and events.jsonl.gz to the "
             "append-only `ledger` branch; a no-op when it is already there")
    pub.add_argument("tag")
    pub.add_argument("--remote", default="origin")
    pub.add_argument("--branch", default=LEDGER_BRANCH)
    pub.add_argument("--catch-up", type=int, default=LEDGER_CATCH_UP_LIMIT,
                     help="then publish up to this many earlier runs a failed "
                          "publish left off the branch (0: none)")
    pen = sub.add_parser(
        "publish-pending",
        help="publish the runs here a failed publish left off the `ledger` "
             "branch, oldest first")
    pen.add_argument("--remote", default="origin")
    pen.add_argument("--branch", default=LEDGER_BRANCH)
    pen.add_argument("--limit", type=int, default=LEDGER_CATCH_UP_LIMIT)
    pen.add_argument("--all-lanes", action="store_true",
                     help="drain every lane directory under ~/civvis-civ6-runs "
                          "(or --runs-base) that has logged runs")
    pen.add_argument("--runs-base", type=Path, default=None,
                     help="parent directory of run lanes for --all-lanes")
    chk_pen = sub.add_parser(
        "pending",
        help="list runs meant for the `ledger` branch that are not yet on it")
    chk_pen.add_argument("--remote", default="origin")
    chk_pen.add_argument("--branch", default=LEDGER_BRANCH)
    chk_pen.add_argument("--all-lanes", action="store_true",
                         help="list across every lane directory under "
                              "~/civvis-civ6-runs (or --runs-base)")
    chk_pen.add_argument("--runs-base", type=Path, default=None)
    chk_pen.add_argument("--fetch", action="store_true",
                         help="fetch the remote ledger tip before checking")
    res = sub.add_parser(
        "publish-results",
        help="rebuild the `ledger` branch's results.jsonl (one line per "
             "recorded run: civ, level, ending) from the live ledger and the "
             "summaries on the branch; a no-op when it already says the same")
    res.add_argument("--remote", default="origin")
    res.add_argument("--branch", default=LEDGER_BRANCH)
    args = ap.parse_args(argv)
    ledger = args.ledger or live_ledger_for(args.runs)

    if args.command == "record":
        changed = record_summary(args.summary, ledger)
        if not changed:
            print("already recorded")
        return 0
    if args.command == "sync":
        return sync(args.runs, ledger)
    if args.command == "publish":
        return publish(ledger)
    if args.command == "render":
        return render()
    if args.command == "check":
        return check(args.runs, ledger, args.stale_hours,
                     min_applied=args.min_applied,
                     unmeasured_limit=args.max_unmeasured,
                     heartbeat_minutes=args.heartbeat_minutes,
                     max_city_two_turn=args.max_city_two_turn)
    if args.command == "watch":
        problem = runtime_heartbeat_problem(
            RUNTIME_HEARTBEAT_DEFAULT, args.minutes)
        if problem:
            print(f"LADDER: {problem}")
            return 1
        return 0
    if args.command == "next":
        return next_rung(ledger)
    if args.command == "publish-run":
        print(publish_run(args.tag, args.runs, remote=args.remote,
                          branch=args.branch), flush=True)
        if args.catch_up > 0:
            for tag, outcome in publish_pending(args.runs, remote=args.remote,
                                                branch=args.branch, limit=args.catch_up):
                print(f"caught up {tag}: {outcome}", flush=True)
        return 0
    if args.command == "publish-pending":
        if args.all_lanes:
            done = publish_all_pending(args.runs_base, remote=args.remote,
                                       branch=args.branch, limit=args.limit)
        else:
            done = publish_pending(args.runs, remote=args.remote,
                                   branch=args.branch, limit=args.limit)
        for tag, outcome in done:
            print(f"{tag}: {outcome}")
        return 1 if any(outcome.startswith("failed") for _, outcome in done) else 0
    if args.command == "pending":
        if args.all_lanes:
            tags = [tag for lane_dir in pending_run_dirs(args.runs_base)
                    for tag in local_pending_runs(lane_dir, remote=args.remote,
                                                  branch=args.branch,
                                                  fetch=args.fetch)]
        else:
            tags = local_pending_runs(args.runs, remote=args.remote,
                                      branch=args.branch, fetch=args.fetch)
        for tag in tags:
            print(tag)
        return 0
    if args.command == "publish-results":
        print(publish_results(ledger, remote=args.remote, branch=args.branch))
        return 0
    return show(ledger)


if __name__ == "__main__":
    sys.exit(main())
