#!/usr/bin/env python3
"""Every settler the live seat lost to a barbarian, detected, attributed, written up.

The operator's standing rule: *every single time a barbarian captures a settler,
deeply analyze what happened and fix it. It is a game-changing mistake.* On
2026-08-28 the live seat lost 24 settlers across ten runs and no ledger column
showed it, because the only witness was a `unit_lost` line that looks exactly
like a settler founding a city. This module is the instrument side of that
rule: it finds each capture, reconstructs the two turns before it from the
event stream and the brain's journal, names the mechanism, and counts it in the
ladder row.

Detection, in order of trust:

1. `unit_captured` — the mod's own `Events.UnitCaptured` handler (modelled on
   `Base/Assets/UI/Popups/UnitCaptured.lua:8`, `OnUnitCaptured(currentUnitOwner,
   unit, owningPlayer, capturingPlayer)`). Exact: it names the captor.
2. `unit_lost` of `UNIT_SETTLER` with no `found` for that unit — the
   heuristic that found all of the 2026-08-28 losses on runs recorded before
   the precise event existed. A settler that founds a city is ALSO removed from
   the map (`docs/ELO_REPINS.md`: "`unit_lost` when a Settler founds a city"),
   which is why the `found` event has to be subtracted. A loss on or after the
   game's terminal event is the empire being dissolved, not a capture.

Each capture reports which method fired, so a dossier from the heuristic is
never mistaken for one from the game's own word.

Usage:

    python3 tools/civ6_settler_captures.py <run-dir> [--json] [--markdown]
        [--ledger <jsonl>]
    python3 tools/civ6_settler_captures.py --all <control-dir> [--match GLOB]

    python3 tools/civ6_settler_captures.py --all ~/.cache/civvis/ledger/runs \
        --match 'civvis-t12-202612*' --fates

`--ledger` appends one JSON line per capture, idempotently (a row already
present for that run and unit is skipped). `--all` prints a per-run census.

A run directory holds `events.jsonl`, or `events.jsonl.gz` as
`tools/live_ledger.py pull` copies it: until 2026-12-26 this tool read only
the first, so a census of the ledger's games read "0 runs".

`--rows FILE...` prints the `--fates` table of simulated games, from the
`settler_fates` column of gene-screen rows, so the two can be laid side by side.

`--fates` says what became of every Settler after the founder, not only the
captured ones ([`settler_fates`]). The 37 six-player Deity games against
RHAI v5 that the ledger held on 2026-12-26 (played 2026-12-20..24) had 210:
157 founded a city, a median 7 turns after they were first on the board (56
of them 10 turns or more); 32 were taken by a rival, a median 24 turns after,
18 of those with the city they stood in; 7 by barbarians; 14 were lost or
never founded. One Settler in four built no city, and those held 1,282 of
the 2,883 turns Settlers spent on the board.
`civ6_civvis_climb.py` imports `detect_captures` for the ladder row's
`settlers_captured` column and `render_markdown` for the per-run dossier file.
"""

from __future__ import annotations

import argparse
import gzip
import json
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

# Recon-class hostiles. A barbarian scout has 10 strength and three moves, and
# the brain treated it as harmless for the whole of 2026-08-28; the class is
# what the classifier names, so a Skirmisher counts the same way.
RECON_TYPES = {
    "UNIT_SCOUT", "UNIT_SKIRMISHER", "UNIT_RANGER", "UNIT_SPEC_OPS",
    "UNIT_BARBARIAN_HORSEMAN", "UNIT_BARBARIAN_HORSE_ARCHER",
}
BARBARIAN_PLAYER = 63
WHY_LINE = re.compile(r"^\[why\] t(?P<turn>\d+) (?P<rest>.*)$")
WHY_KEYWORDS = re.compile(r"settler|guard|raider|escort|flee|capture", re.IGNORECASE)
WHY_CIV6_TARGET = re.compile(r"\[civ6 \((?P<x>-?\d+),(?P<y>-?\d+)\) = axial")
WHY_MARCH = re.compile(r"Settler (?:marching to|HELD short of|takes the nearest legal site at|"
                       r"takes a site the preferred search refused)", re.IGNORECASE)
FLED_WORDS = re.compile(r"flees|fled|out of reach|sidesteps", re.IGNORECASE)
ESCORT_KINDS = (
    "escort_cap_synced", "escort_cap_unresolved", "escort_shadow_injected",
    "settler_barbarian_combat_guard_rescue", "settler_barbarian_combat_guard_hold",
    "settler_barbarian_combat_capture_hold", "settler_guarded_leg_allowed",
)
ORDER_KINDS = ("order_verified", "order_failed")
TERMINAL_KINDS = ("defeat", "victory", "gameover")
MECHANISMS = (
    "site-in-barbarian-nest", "barbarian-scout", "alone-in-fog", "weak-guard",
    "held-beside-raider", "fled-into-reach", "stranded-without-orders",
    "unclassified",
)


# ------------------------------------------------------------------ geometry
def cube(x: int, y: int) -> tuple[int, int, int]:
    """Civ 6 odd-r offset -> cube coordinates."""
    q = x - (y - (y & 1)) // 2
    r = y
    return q, r, -q - r


def hex_distance(a: tuple[int, int], b: tuple[int, int]) -> int:
    q1, r1, s1 = cube(*a)
    q2, r2, s2 = cube(*b)
    return max(abs(q1 - q2), abs(r1 - r2), abs(s1 - s2))


# --------------------------------------------------------------- run reading
@dataclass
class RunData:
    """What one run directory says, read once."""
    name: str
    states: dict[int, dict] = field(default_factory=dict)   # last frame per turn
    last_turn: int = 0
    terminal_turn: int | None = None
    settler_lost: list[dict] = field(default_factory=list)
    founded_units: set = field(default_factory=set)
    found_turns: list[int] = field(default_factory=list)
    captured: list[dict] = field(default_factory=list)      # unit_captured events
    escort: list[dict] = field(default_factory=list)
    orders: list[dict] = field(default_factory=list)
    refusals: list[dict] = field(default_factory=list)
    camp_history: dict[tuple[int, int], list[tuple[int, bool]]] = field(default_factory=dict)
    why: dict[int, list[str]] = field(default_factory=dict)
    has_events: bool = False
    # Every turn a state frame listed each of our Settlers, in order.
    settler_turns: dict = field(default_factory=dict)
    found_turn_of: dict = field(default_factory=dict)
    city_lost_turns: list[int] = field(default_factory=list)

    def state_at(self, turn: int) -> dict | None:
        return self.states.get(turn)

    def camps_at(self, turn: int) -> set[tuple[int, int]]:
        """Camps last observed by this turn, including observed clearings."""
        camps = set()
        for pos, observations in self.camp_history.items():
            known = [(t, index, present) for index, (t, present) in enumerate(observations)
                     if t <= turn]
            if known and max(known)[2]:
                camps.add(pos)
        return camps


def _int(value, default=None):
    try:
        return int(value)
    except (TypeError, ValueError):
        return default


def events_file(run_dir: Path) -> Path | None:
    """The run's event log: `events.jsonl`, or the ledger's `events.jsonl.gz`."""
    for name in ("events.jsonl", "events.jsonl.gz"):
        if (Path(run_dir) / name).is_file():
            return Path(run_dir) / name
    return None


def _event_lines(events: Path) -> list[str]:
    """Every line of the log, or none if it cannot be read to its end."""
    try:
        if events.suffix == ".gz":
            with gzip.open(events, "rt", errors="replace") as handle:
                return handle.read().splitlines()
        return events.read_text(errors="replace").splitlines()
    except (OSError, EOFError):
        return []


def load_run(run_dir: Path) -> RunData:
    run_dir = Path(run_dir)
    data = RunData(name=run_dir.name)
    events = events_file(run_dir)
    if events is None:
        return data
    data.has_events = True
    for line in _event_lines(events):
        try:
            event = json.loads(line)
        except ValueError:
            continue
        if not isinstance(event, dict):
            continue
        kind = event.get("kind")
        turn = _int(event.get("turn"))
        if turn is not None and turn > data.last_turn:
            data.last_turn = turn
        if kind == "state":
            if turn is not None:
                data.states[turn] = event
                for unit in event.get("units") or []:
                    if isinstance(unit, dict) and _unit_kind(unit) == "UNIT_SETTLER":
                        seen = data.settler_turns.setdefault(unit.get("id"), [])
                        if not seen or seen[-1] != turn:
                            seen.append(turn)
        elif kind == "unit_lost":
            if event.get("unit_kind") == "UNIT_SETTLER":
                data.settler_lost.append(event)
        elif kind == "unit_captured":
            data.captured.append(event)
        elif kind == "found":
            if event.get("unit") is not None:
                data.founded_units.add(event.get("unit"))
                if turn is not None:
                    data.found_turn_of.setdefault(event.get("unit"), turn)
            if turn is not None:
                data.found_turns.append(turn)
        elif kind == "city_lost":
            if turn is not None:
                data.city_lost_turns.append(turn)
        elif kind in ESCORT_KINDS:
            data.escort.append(event)
        elif kind in ORDER_KINDS:
            data.orders.append(event)
        elif kind == "move_refused":
            data.refusals.append(event)
        elif kind in TERMINAL_KINDS:
            # ⚠ `defeat` is emitted for EVERY player's elimination: run
            # `civvis-20260829T000643Z` carries `defeat` for player 12 at t164
            # with `ours: false` and plays on to t172. Only our own end
            # dissolves our settlers.
            ours = event.get("ours")
            if kind == "defeat" and ours is not True and (
                    ours is False or event.get("player") != event.get("local_player")):
                continue
            if turn is not None and (data.terminal_turn is None or turn < data.terminal_turn):
                data.terminal_turn = turn
        elif kind in ("tiles", "tiles_delta"):
            plots = event.get("plots")
            for plot in plots if isinstance(plots, list) else []:
                if not isinstance(plot, dict) or turn is None:
                    continue
                x, y = _int(plot.get("x")), _int(plot.get("y"))
                if x is None or y is None:
                    continue
                present = plot.get("im") == "IMPROVEMENT_BARBARIAN_CAMP"
                data.camp_history.setdefault((x, y), []).append((turn, present))
    why = run_dir / "why.log"
    if why.is_file():
        try:
            for raw in why.read_text(errors="replace").splitlines():
                match = WHY_LINE.match(raw)
                if match:
                    data.why.setdefault(int(match.group("turn")), []).append(
                        match.group("rest").strip())
        except OSError:
            pass
    return data


# ------------------------------------------------------------------ analysis
def _unit_kind(unit: dict) -> str:
    return str(unit.get("kind") or unit.get("type") or "?")


def _find_unit(state: dict | None, uid) -> dict | None:
    if not state:
        return None
    for unit in state.get("units") or []:
        if unit.get("id") == uid:
            return unit
    return None


def _hostiles_near(state: dict | None, pos, radius: int) -> list[dict]:
    out = []
    for hostile in (state or {}).get("hostiles") or []:
        if hostile.get("x") is None or hostile.get("y") is None:
            continue
        distance = hex_distance(pos, (hostile["x"], hostile["y"]))
        if distance <= radius:
            out.append({
                "id": hostile.get("id"), "type": hostile.get("type"),
                "player": hostile.get("player"), "combat": hostile.get("combat"),
                "moves": hostile.get("moves"), "hp": hostile.get("hp"),
                "pos": [hostile["x"], hostile["y"]], "distance": distance,
            })
    out.sort(key=lambda h: (h["distance"], -(h["combat"] or 0)))
    return out


def _friendly_military_near(state: dict | None, pos, radius: int, exclude) -> list[dict]:
    out = []
    for unit in (state or {}).get("units") or []:
        if unit.get("id") == exclude or (unit.get("combat") or 0) <= 0:
            continue
        if unit.get("x") is None or unit.get("y") is None:
            continue
        distance = hex_distance(pos, (unit["x"], unit["y"]))
        if distance <= radius:
            out.append({
                "id": unit.get("id"), "type": _unit_kind(unit),
                "combat": unit.get("combat"), "hp": unit.get("hp"),
                "moves": unit.get("moves"), "pos": [unit["x"], unit["y"]],
                "distance": distance,
            })
    out.sort(key=lambda u: (u["distance"], -(u["combat"] or 0)))
    return out


def _is_recon(hostile: dict | None) -> bool:
    if not hostile:
        return False
    kind = str(hostile.get("type") or "")
    return kind in RECON_TYPES or "SCOUT" in kind


def _site_from_why(data: RunData, turns: list[int], near, max_distance: int = 12):
    """The marching target the journal named closest to this settler, if any.

    The journal does not name unit ids, so with two settlers afoot the line is
    matched on distance: the nearest target within `max_distance` of the
    settler's last position wins, and a target further than that is somebody
    else's.
    """
    best = None
    for turn in turns:
        for line in data.why.get(turn, []):
            if not WHY_MARCH.search(line):
                continue
            match = WHY_CIV6_TARGET.search(line)
            if not match:
                continue
            site = (int(match.group("x")), int(match.group("y")))
            distance = hex_distance(near, site)
            if distance <= max_distance and (best is None or distance < best[0]):
                best = (distance, site)
    return best[1] if best else None


def _guard_record(unit: dict, pos, named_by: str, named_turn: int | None = None) -> dict:
    record = {
        "id": unit.get("id"), "type": _unit_kind(unit),
        "combat": unit.get("combat"), "hp": unit.get("hp"),
        "moves": unit.get("moves"), "pos": [unit.get("x"), unit.get("y")],
        "named_by": named_by,
    }
    if named_turn is not None:
        record["named_turn"] = named_turn
    if pos is not None and unit.get("x") is not None and unit.get("y") is not None:
        record["distance"] = hex_distance(pos, (unit["x"], unit["y"]))
    else:
        record["distance"] = None
    return record


def _guard_of(data: RunData, uid, turn: int, pos, state_before: dict | None) -> dict | None:
    """Return the guard actually near the settler, retaining stale assignment metadata.

    The host's escort event is an assignment, not a heartbeat. A later escort can
    replace it, and the assigned unit can be several tiles away or gone by the
    capture frame. Prefer a named escort only when it is still within the normal
    two-tile protection radius; otherwise use a nearby military unit and preserve
    the stale assignment as ``assigned_guard`` for the dossier.
    """
    named = None
    for event in data.escort:
        if event.get("settler") != uid or event.get("guard") is None:
            continue
        event_turn = _int(event.get("turn"), -1)
        if event_turn <= turn and (named is None or event_turn >= named[0]):
            named = (event_turn, event.get("guard"), event.get("kind"))
    states = []
    for state in (data.state_at(turn), state_before):
        if state is not None and state not in states:
            states.append(state)
    if named is not None:
        guard_unit = next((_find_unit(state, named[1]) for state in states
                           if _find_unit(state, named[1]) is not None), None)
        named_record = ({
            "id": named[1], "named_by": named[2], "named_turn": named[0],
            "distance": None,
        } if guard_unit is None else
            _guard_record(guard_unit, pos, named[2], named[0]))
        if named_record.get("distance") is not None and named_record["distance"] <= 2:
            return named_record
    else:
        named_record = None
    if pos is None:
        return named_record
    nearby = []
    for state in states:
        nearby.extend(_friendly_military_near(state, pos, 2, uid))
    nearby.sort(key=lambda unit: (unit["distance"], -(unit.get("combat") or 0)))
    if nearby:
        record = dict(nearby[0])
        record["named_by"] = "proximity"
        if named_record is not None and named_record.get("id") != record.get("id"):
            record["assigned_guard"] = named_record
        return record
    return named_record


def classify(frames: dict, why_before: list[str], guard: dict | None,
             site_hostile_seen: bool, camp_near_site: bool,
             orders: list[dict] | None = None,
             uid: int | None = None) -> tuple[str, list[str]]:
    """Name the mechanism; the first match in the operator's order is the verdict.

    `frames` maps relative turn offset (-2, -1, 0) to a dict with `pos`,
    `moves`, `hostiles` (within 3, sorted by distance) and `friendly`
    (military within 2). Every mechanism that matches is returned too, so a
    capture that is both a scout's work and a weak guard shows both.
    """
    matched: list[str] = []
    now = frames.get(0) or {}
    before = frames.get(-1) or {}
    if site_hostile_seen or camp_near_site:
        matched.append("site-in-barbarian-nest")
    nearest_now = (now.get("hostiles") or [None])[0]
    nearest_before = (before.get("hostiles") or [None])[0]
    for nearest in (nearest_now, nearest_before):
        if nearest and nearest["distance"] <= 2 and _is_recon(nearest):
            matched.append("barbarian-scout")
            break
    if before.get("pos") is not None and not before.get("hostiles") and not before.get("friendly"):
        matched.append("alone-in-fog")
    stacked = [u for u in before.get("friendly") or [] if u["distance"] == 0]
    if stacked:
        threat = nearest_before or nearest_now
        for unit in stacked:
            weak_hp = (unit.get("hp") or 0) < 50
            outgunned = threat is not None and (unit.get("combat") or 0) < (threat.get("combat") or 0)
            if weak_hp or outgunned:
                matched.append("weak-guard")
                break
    if (nearest_before and nearest_before["distance"] <= 1
            and before.get("pos") is not None and now.get("pos") == before.get("pos")
            and (before.get("moves") or 0) > 0):
        matched.append("held-beside-raider")
    if any(FLED_WORDS.search(line) for line in why_before):
        matched.append("fled-into-reach")
    # ⚠⚠⚠ THE SETTLER THAT WAS SIMPLY NEVER TOLD TO MOVE.
    #
    # Every mechanism above describes a settler doing something wrong — walking
    # into a nest, holding beside a raider, fleeing into reach. None of them
    # describes the settler that stood still because nothing asked it to move,
    # so that capture landed as `unclassified` and the operator's rule ("every
    # settler capture gets a forensic and a fix") got no answer at all.
    #
    # Measured 2026-08-29, run civvis-20260829T120711Z, settler 1441803 at
    # t86 — reported `unclassified`, mechanisms matched: none:
    #     t84 (10,36) moves 2 hold   hostiles within 3: none
    #     t85 (10,36) moves 2 hold   UNIT_WARRIOR d=2
    #     t86 (10,36) moves 2 hold   UNIT_WARRIOR d=1  -> captured
    #     Orders (settler and guard): none in the window
    # with `why.log` at t84 still saying "Settler marching to (-4,19)". The
    # escort trail explains the silence: synced at t75, `escort_cap_unresolved`
    # (`guard_has_order`) at t77, and nothing afterwards — nine turns idle.
    #
    # ⚠ It is none of the others by construction: the site was clean (no
    # `site-in-barbarian-nest`), a hostile WAS in view at t-1 (no
    # `alone-in-fog`), that hostile was at d=2 rather than d=1 (no
    # `held-beside-raider`), and nothing was stacked with it (no `weak-guard`).
    #
    # Deliberately narrow: it fires only when the window holds NO order for the
    # settler at all and the settler still had movement to spend. A settler that
    # was ordered and refused is a different fault and keeps its own name.
    if uid is not None and orders is not None:
        told = any(order.get("subject") == uid or order.get("unit") == uid
                   or order.get("settler") == uid for order in orders)
        could_move = any((frame or {}).get("moves") for frame in frames.values())
        if not told and could_move:
            matched.append("stranded-without-orders")
    mechanism = matched[0] if matched else "unclassified"
    return mechanism, matched


def _dossier(data: RunData, uid, turn: int, method: str, extra: dict) -> dict:
    # The settler is in the frame of its `unit_lost` turn (it is taken during the
    # barbarians' move, after ours) — measured on every 2026-08-28 loss. Should a
    # run ever record the loss one turn later, fall back to its last sighting.
    seen_turn = turn
    if _find_unit(data.state_at(turn), uid) is None:
        for candidate in range(turn - 1, max(turn - 4, -1), -1):
            if _find_unit(data.state_at(candidate), uid) is not None:
                seen_turn = candidate
                break
    frames: dict[int, dict] = {}
    last_pos = None
    for offset in (-2, -1, 0):
        t = seen_turn + offset
        state = data.state_at(t)
        me = _find_unit(state, uid)
        frame = {"turn": t, "present": me is not None, "pos": None, "moves": None,
                 "activity": None, "embarked": None, "hostiles": [], "friendly": []}
        if me is not None and me.get("x") is not None:
            pos = (me["x"], me["y"])
            last_pos = pos
            frame.update({
                "pos": [me["x"], me["y"]], "moves": me.get("moves"),
                "activity": me.get("activity"), "embarked": me.get("embarked"),
                "hostiles": _hostiles_near(state, pos, 3),
                "friendly": _friendly_military_near(state, pos, 2, uid),
            })
        elif state is None:
            frame["present"] = None   # no frame for that turn at all
        frames[offset] = frame
    pos = tuple(frames[0]["pos"]) if frames[0]["pos"] else last_pos
    state_before = data.state_at(seen_turn - 1)
    guard = _guard_of(data, uid, seen_turn, pos, state_before)
    guard_id = guard.get("id") if guard else None
    window = list(range(seen_turn - 2, seen_turn + 1))

    site = _site_from_why(data, window, pos) if pos is not None else None
    site_hostile_seen = False
    if site is not None:
        for t in range(seen_turn - 5, seen_turn + 1):
            if _hostiles_near(data.state_at(t), site, 3):
                site_hostile_seen = True
                break
    camp_near_site = site is not None and any(
        hex_distance(site, camp) <= 3 for camp in data.camps_at(seen_turn))

    orders = [
        {k: v for k, v in event.items() if k not in ("run", "ctx")}
        for event in data.orders + data.refusals + data.escort
        if _int(event.get("turn"), -99) in window
        and (event.get("subject") in (uid, guard_id) or event.get("unit") in (uid, guard_id)
             or event.get("settler") == uid or event.get("guard") == guard_id)
    ]
    orders.sort(key=lambda e: (_int(e.get("turn"), 0), str(e.get("kind"))))
    why_lines = [
        f"t{t} {line}" for t in window for line in data.why.get(t, [])
        if WHY_KEYWORDS.search(line)
    ]
    why_before = data.why.get(seen_turn - 1, [])
    mechanism, matched = classify(frames, why_before, guard, site_hostile_seen,
                                  camp_near_site, orders, uid)
    nearest = (frames[0]["hostiles"] or frames[-1]["hostiles"] or [None])[0]
    return {
        "run": data.name, "turn": turn, "seen_turn": seen_turn, "unit": uid,
        "method": method, "pos": list(pos) if pos else None,
        "mechanism": mechanism, "mechanisms": matched,
        "nearest_hostile": nearest, "guard": guard,
        "site": list(site) if site else None,
        "site_hostile_seen": site_hostile_seen, "camp_near_site": camp_near_site,
        "frames": [frames[o] for o in (-2, -1, 0)],
        "orders": orders, "why": why_lines,
        **extra,
    }


def detect_captures(run_dir: Path) -> list[dict]:
    """Every settler capture in the run, precise events first, each with a dossier."""
    data = load_run(Path(run_dir))
    if not data.has_events:
        return []
    captures: list[dict] = []
    precise_units = set()
    for event in data.captured:
        uid = event.get("unit")
        kind = event.get("unit_kind")
        if kind != "UNIT_SETTLER":
            continue
        turn = _int(event.get("turn"), -1)
        precise_units.add(uid)
        captures.append(_dossier(data, uid, turn, "unit_captured", {
            "captor": event.get("captor"),
            "captor_is_barbarian": event.get("captor_is_barbarian"),
        }))
    for event in data.settler_lost:
        uid = event.get("unit")
        if uid in precise_units or uid in data.founded_units:
            continue
        turn = _int(event.get("turn"), -1)
        if data.terminal_turn is not None and turn >= data.terminal_turn:
            continue   # the empire dissolving at the end screen, not a raid
        captures.append(_dossier(data, uid, turn, "unit_lost_without_found", {
            "captor": None, "captor_is_barbarian": None,
        }))
    captures.sort(key=lambda c: (c["turn"], str(c["unit"])))
    return captures


#: What became of a Settler, in the order the table prints them.
FATES = ("founded", "taken by a rival", "taken by barbarians", "lost", "never founded")


def settler_fates(run_dir: Path) -> list[dict]:
    """What became of every Settler of the run after the founder.

    A Settler is on the board from the first turn a state frame lists it
    (`first_seen`) to the turn it founds, is taken or is lost (`end`);
    `turns` is the difference. `fate` is one of [`FATES`]:

    - `founded`: a `found` event names it.
    - `taken by a rival` / `taken by barbarians`: a `unit_captured` event
      names it. `with_city` says one of our cities fell that turn or the
      turn beside it: the Settler stood in a city that was taken.
    - `lost`: a `unit_lost` with neither, before the game's end.
    - `never founded`: still on the board when the log ends, or gone with
      the empire at the end screen.

    The founder, on the board on the first turn the log has, is left out.
    """
    data = load_run(Path(run_dir))
    if not data.has_events or not data.settler_turns:
        return []
    opening = min(turns[0] for turns in data.settler_turns.values())
    captured = {event.get("unit"): event for event in data.captured
                if event.get("unit_kind") == "UNIT_SETTLER"}
    lost = {event.get("unit"): _int(event.get("turn")) for event in data.settler_lost}
    fates = []
    in_order = sorted(data.settler_turns.items(), key=lambda item: (item[1][0], str(item[0])))
    for uid, turns in in_order:
        first = turns[0]
        if first == opening and first <= 1:
            continue
        record = {"run": data.name, "unit": uid, "first_seen": first, "with_city": False}
        if uid in data.found_turn_of:
            fate, end = "founded", data.found_turn_of[uid]
        elif uid in captured:
            end = _int(captured[uid].get("turn"), turns[-1])
            fate = ("taken by barbarians" if captured[uid].get("captor_is_barbarian")
                    else "taken by a rival")
            record["with_city"] = any(abs(end - fell) <= 1 for fell in data.city_lost_turns)
        elif (lost.get(uid) is not None
              and (data.terminal_turn is None or lost[uid] < data.terminal_turn)):
            fate, end = "lost", lost[uid]
        else:
            fate, end = "never founded", max(turns[-1], data.last_turn)
        record.update(fate=fate, end=end, turns=max(end - first, 0))
        fates.append(record)
    return fates


def fates_census(control_dir: Path, match: str = "civvis-*") -> list[dict]:
    """[`settler_fates`] of every run directory under `control_dir`."""
    fates = []
    for run_dir in sorted(Path(control_dir).glob(match)):
        if run_dir.is_dir():
            fates.extend(settler_fates(run_dir))
    return fates


def _quartiles(values: list[int]) -> str:
    ordered = sorted(values)
    if not ordered:
        return "-"
    at = lambda share: ordered[min(int(len(ordered) * share), len(ordered) - 1)]  # noqa: E731
    return f"{at(.25)} / {at(.5)} / {at(.75)} / {at(.9)}"


#: The lists of a simulated row's `settler_fates` column, and the fate each is.
ROW_FATES = (("founded", "founded"), ("taken_by_rivals", "taken by a rival"),
             ("taken_by_barbarians", "taken by barbarians"), ("lost", "lost"),
             ("never_founded", "never founded"))


def row_fates(paths: list[Path]) -> tuple[list[dict], int]:
    """The same records from simulated games, and how many rows gave them.

    A gene-screen row carries `settler_fates`: for each fate, the turns each
    Settler of the seat was on the board (`src/bin/gene_screen/settler_fates.rs`,
    which keeps this tool's definitions). Only the measured seat's rows are
    read (`kind` is `game`; a rival chair's is `rival`), and a row written
    before the column existed is skipped. A record has no unit and no end turn.
    """
    fates, rows = [], 0
    for path in paths:
        path = Path(path)
        opener = gzip.open if path.suffix == ".gz" else open
        with opener(path, "rt", errors="replace") as handle:
            for line in handle:
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                column = row.get("settler_fates") if isinstance(row, dict) else None
                if not isinstance(column, dict) or row.get("kind") != "game":
                    continue
                rows += 1
                run = f"{path.name}:{row.get('seed')}"
                with_city = _int(column.get("taken_with_city"), 0)
                for key, name in ROW_FATES:
                    for turns in column.get(key) or []:
                        went_with_city = key == "taken_by_rivals" and with_city > 0
                        with_city -= went_with_city
                        fates.append({"run": run, "fate": name, "turns": _int(turns, 0),
                                      "with_city": went_with_city})
    return fates, rows


def format_fates(fates: list[dict], runs: int | None = None, of: str = "runs") -> str:
    """The table of [`FATES`]: how many, and the turns each Settler was on the board.

    `runs` is how many games were read, when some of them had no Settler to
    list; left out, it is the number of runs the records name.
    """
    if runs is None:
        runs = len({fate["run"] for fate in fates})
    total = len(fates)
    head = ["what became of it", "Settlers", "share", "turns on the board: p25 / p50 / p75 / p90"]
    lines = ["| " + " | ".join(head) + " |", "|" + "|".join("---" for _ in head) + "|"]
    for name in FATES:
        rows = [fate for fate in fates if fate["fate"] == name]
        if name == "taken by a rival" and rows:
            inside = sum(1 for fate in rows if fate["with_city"])
            name = f"taken by a rival ({inside} with the city it stood in)"
        share = f"{100 * len(rows) / total:.0f}%" if total else "-"
        lines.append(f"| {name} | {len(rows)} | {share} | "
                     f"{_quartiles([fate['turns'] for fate in rows])} |")
    lines.append(f"| **total** | **{total}** | | {runs} {of} |")
    slow = sum(1 for fate in fates if fate["fate"] == "founded" and fate["turns"] >= 10)
    unfounded = sum(1 for fate in fates if fate["fate"] != "founded")
    waited = sum(fate["turns"] for fate in fates)
    wasted = sum(fate["turns"] for fate in fates if fate["fate"] != "founded")
    lines.append("")
    lines.append(f"{unfounded} of {total} Settlers built no city. "
                 f"{slow} of the founders took 10 turns or more. "
                 f"Settler-turns on the board: {waited}, of which {wasted} by Settlers "
                 f"that built no city.")
    longest = sorted((fate for fate in fates
                      if fate["fate"] != "founded" and fate.get("end") is not None),
                     key=lambda fate: -fate["turns"])[:8]
    for fate in longest:
        lines.append(f"- {fate['run']} unit {fate['unit']}: {fate['fate']} at turn "
                     f"{fate['end']} after {fate['turns']} turns")
    return "\n".join(lines)


def census_row(run_dir: Path) -> dict | None:
    data = load_run(Path(run_dir))
    if not data.has_events:
        return None
    captures = detect_captures(run_dir)
    return {
        "run": data.name, "last_turn": data.last_turn,
        "settlers_lost": len(data.settler_lost), "founds": len(data.found_turns),
        "captures": len(captures),
        "precise": sum(1 for c in captures if c["method"] == "unit_captured"),
        "mechanisms": [c["mechanism"] for c in captures],
        "turns": [c["turn"] for c in captures],
    }


def census(control_dir: Path, match: str = "civvis-*") -> list[dict]:
    rows = []
    for run_dir in sorted(Path(control_dir).glob(match)):
        if not run_dir.is_dir():
            continue
        row = census_row(run_dir)
        if row is not None:
            rows.append(row)
    return rows


def format_census(rows: list[dict]) -> str:
    head = ["run", "last_turn", "settlers_lost", "founds", "captures", "mechanisms"]
    lines = ["| " + " | ".join(head) + " |", "|" + "|".join("---" for _ in head) + "|"]
    total = 0
    for row in rows:
        total += row["captures"]
        mechanisms = ", ".join(
            f"t{t}:{m}" for t, m in zip(row["turns"], row["mechanisms"])) or "-"
        lines.append(f"| {row['run']} | {row['last_turn']} | {row['settlers_lost']} | "
                     f"{row['founds']} | {row['captures']} | {mechanisms} |")
    lines.append(f"| **total** | | | | **{total}** | {len(rows)} runs |")
    return "\n".join(lines)


# ----------------------------------------------------------------- rendering
def _fmt_unit(unit: dict | None) -> str:
    if not unit:
        return "none"
    parts = [str(unit.get("type") or "?")]
    if unit.get("combat") is not None:
        parts.append(f"str {unit['combat']}")
    if unit.get("hp") is not None:
        parts.append(f"hp {unit['hp']}")
    if unit.get("moves") is not None:
        parts.append(f"mv {unit['moves']}")
    if unit.get("pos"):
        parts.append(f"at ({unit['pos'][0]},{unit['pos'][1]})")
    if unit.get("distance") is not None:
        parts.append(f"d={unit['distance']}")
    if unit.get("id") is not None:
        parts.append(f"id {unit['id']}")
    if unit.get("named_by"):
        parts.append(f"[{unit['named_by']}]")
    return " ".join(parts)


def render_markdown(run_name: str, captures: list[dict]) -> str:
    out = [f"# Settler captures — {run_name}", ""]
    if not captures:
        out.append("No settler capture detected.")
        return "\n".join(out) + "\n"
    out.append(f"{len(captures)} capture(s). Mechanism is the first match in the "
               f"operator's order; every match is listed.")
    out.append("")
    for capture in captures:
        pos = capture.get("pos")
        where = f"({pos[0]},{pos[1]})" if pos else "unknown"
        out.append(f"## t{capture['turn']} settler {capture['unit']} at {where} — "
                   f"`{capture['mechanism']}`")
        out.append("")
        out.append(f"- detected by: `{capture['method']}`"
                   + (f", captor player {capture['captor']}"
                      f"{' (barbarian)' if capture.get('captor_is_barbarian') else ''}"
                      if capture.get("captor") is not None else ""))
        out.append(f"- mechanisms matched: {', '.join(capture['mechanisms']) or 'none'}")
        out.append(f"- nearest hostile: {_fmt_unit(capture.get('nearest_hostile'))}")
        out.append(f"- guard: {_fmt_unit(capture.get('guard'))}")
        assigned_guard = (capture.get("guard") or {}).get("assigned_guard")
        if assigned_guard:
            out.append(f"- stale assigned escort: {_fmt_unit(assigned_guard)}")
        site = capture.get("site")
        if site:
            out.append(f"- site: ({site[0]},{site[1]}) — hostile seen within 3 in the last "
                       f"5 turns: {capture['site_hostile_seen']}; camp within 3: "
                       f"{capture['camp_near_site']}")
        out.append("")
        out.append("### Settler t-2..t")
        out.append("")
        out.append("| turn | pos | moves | activity | hostiles within 3 | ours within 2 |")
        out.append("|---|---|---|---|---|---|")
        for frame in capture["frames"]:
            if frame["present"] is None:
                out.append(f"| t{frame['turn']} | (no frame) | | | | |")
                continue
            if not frame["present"]:
                out.append(f"| t{frame['turn']} | (not in frame) | | | | |")
                continue
            hostiles = "<br>".join(_fmt_unit(h) for h in frame["hostiles"]) or "none"
            friendly = "<br>".join(_fmt_unit(u) for u in frame["friendly"]) or "none"
            out.append(f"| t{frame['turn']} | ({frame['pos'][0]},{frame['pos'][1]}) | "
                       f"{frame['moves']} | {frame['activity']} | {hostiles} | {friendly} |")
        out.append("")
        out.append("### Orders (settler and guard)")
        out.append("")
        if capture["orders"]:
            for order in capture["orders"]:
                out.append(f"- `{json.dumps(order, sort_keys=True)}`")
        else:
            out.append("- none in the window")
        out.append("")
        out.append("### why.log t-2..t")
        out.append("")
        if capture["why"]:
            for line in capture["why"]:
                out.append(f"- {line}")
        else:
            out.append("- nothing mentioning settler/guard/raider/escort/flee/capture")
        out.append("")
    return "\n".join(out) + "\n"


# -------------------------------------------------------------------- ledger
def ledger_row(capture: dict) -> dict:
    return {
        "run": capture["run"], "turn": capture["turn"], "unit": capture["unit"],
        "pos": capture.get("pos"), "mechanism": capture["mechanism"],
        "mechanisms": capture.get("mechanisms"), "method": capture["method"],
        "captor": capture.get("captor"),
        "captor_is_barbarian": capture.get("captor_is_barbarian"),
        "nearest_hostile": capture.get("nearest_hostile"), "guard": capture.get("guard"),
    }


def append_ledger(path: Path, captures: list[dict]) -> int:
    """Append one row per capture; rows already present for (run, unit) are skipped."""
    path = Path(path)
    present = set()
    if path.is_file():
        for line in path.read_text(errors="replace").splitlines():
            try:
                row = json.loads(line)
            except ValueError:
                continue
            if isinstance(row, dict):
                present.add((row.get("run"), row.get("unit")))
    written = 0
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a") as handle:
        for capture in captures:
            key = (capture["run"], capture["unit"])
            if key in present:
                continue
            handle.write(json.dumps(ledger_row(capture), sort_keys=True) + "\n")
            present.add(key)
            written += 1
    return written


# ----------------------------------------------------------------------- CLI
def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("run_dir", nargs="?",
                        help="a run directory holding events.jsonl or events.jsonl.gz")
    parser.add_argument("--json", action="store_true", help="print the dossiers as JSON")
    parser.add_argument("--markdown", action="store_true", help="print the dossiers as Markdown")
    parser.add_argument("--ledger", type=Path, help="append one JSON line per capture here")
    parser.add_argument("--all", type=Path, metavar="CONTROL_DIR",
                        help="census every run directory under this control directory")
    parser.add_argument("--match", default="civvis-*",
                        help="glob for run directories under --all (default: civvis-*)")
    parser.add_argument("--fates", action="store_true",
                        help="what became of every Settler, not only the captured ones")
    parser.add_argument("--rows", nargs="+", metavar="FILE", type=Path,
                        help="the --fates table of simulated games: gene-screen row files")
    args = parser.parse_args(argv)

    if args.rows:
        fates, rows = row_fates(args.rows)
        print(json.dumps(fates, indent=1, sort_keys=True) if args.json
              else format_fates(fates, runs=rows, of="rows"))
        return 0
    if args.fates:
        if args.all is not None:
            fates = fates_census(args.all, args.match)
        elif args.run_dir:
            fates = settler_fates(Path(args.run_dir))
        else:
            parser.error("a run directory or --all <control-dir> is required")
        print(json.dumps(fates, indent=1, sort_keys=True) if args.json else format_fates(fates))
        return 0
    if args.all is not None:
        rows = census(args.all, args.match)
        if args.json:
            print(json.dumps(rows, indent=1, sort_keys=True))
        else:
            print(format_census(rows))
        return 0
    if not args.run_dir:
        parser.error("a run directory or --all <control-dir> is required")
    run_dir = Path(args.run_dir)
    if events_file(run_dir) is None:
        print(f"no events.jsonl under {run_dir}", file=sys.stderr)
        return 2
    captures = detect_captures(run_dir)
    if args.ledger is not None:
        written = append_ledger(args.ledger, captures)
        print(f"ledger: {written} new row(s) in {args.ledger}", file=sys.stderr)
    if args.json:
        print(json.dumps(captures, indent=1, sort_keys=True))
    elif args.markdown or not args.ledger:
        print(render_markdown(run_dir.name, captures), end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
