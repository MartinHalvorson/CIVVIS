#!/usr/bin/env python3
"""How strong is CIVVIS AI fix, our Steam Workshop mod, in the real game?

The mod steers Civilization VI's own AI. Whether that makes a computer opponent
stronger can only be read in the game, against the same AI without it. This
plays that: one real game, every seat on the game's own AI
(`civ6_play.py --firaxis-self-play`), the mod in some computer seats and not in
the others. Both kinds share the map, the difficulty, the rivals and the clock,
so a game is its own control and no seed has to be repeated (this build ignores
a requested map seed).

    python3 tools/civ6_ai_fix_bench.py run --games 20     # play them, one after another
    python3 tools/civ6_ai_fix_bench.py run --games 4 --plan   # print the commands only
    python3 tools/civ6_ai_fix_bench.py run --trial        # this checkout's build, before it is published
    python3 tools/civ6_ai_fix_bench.py run --trial --rest published   # that build against the published one
    python3 tools/civ6_ai_fix_bench.py report             # read every game on this host

Seat 0 is the human slot the autoplay manager takes. It gets no difficulty
bonus, so it is in neither side. Once the autoplay has it the game no longer
calls it human, and the mod would plan for it too: the seat list keeps it out.
Of the five computer seats a random three play with the mod in one game and the
other two in the next, which cancels anything a slot number does. The next pair
of games plays the next lineup of `--lineups`, so the mod's default ("mixed")
and "strong" are measured side by side and never pooled.

A Mac that subscribes to the item plays the build Steam downloaded. `--trial`
plays this checkout's build instead, under names of its own
(`rivals.trial_files`), so a change is measured before anyone gets it. `--rest
published` puts the published build in the other seats: whether a change helps
is read from one series, not from the difference of two. The two builds never
share a line in the report.

`report` compares the two sides inside each game and treats the GAME as the
unit: seats of one game share a map, so five seats are not five samples. A game
counts only when the mod itself says it planned for every seat it was dealt and
for no other (`fix` in the turn rows). A game that fails that is named and left
out, never filed as either side.

The two sides are compared on a log scale (geometric means). A plain ratio of
means reads the mod ahead when both sides are the same AI: over every split of
the stock rivals in 34 and 97 recorded Deity games it said +5% science at turn
100 and +10% at turn 150, where the log scale says 0.

How many games it takes, from the same recorded games (80% power): about 25 to
see 20% more science at turn 100, 40 for 20% more culture, 70 for seats that
win twice as often. So give one lineup 20 games or more before reading it, and
do not split a short series between two.

A game takes 5 to 10 minutes (310 s for the pilot of 2026-12-22, a science win
at turn 167). That pilot ran the Workshop's version 3, which has no seat list:
the subscribed item switched itself on in every seat, and `report` left the
game out for it. Measure a build only once Steam's copy on the Mac has the list.

It starts nothing while the operator's halt is on (`gamelock.py --halt-status`).
"""

from __future__ import annotations

import argparse
import json
import math
import random
import re
import statistics
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from civ6_control import gamelock  # noqa: E402

RUNS = Path.home() / "civvis-civ6-runs" / "firaxis-selfplay"
COMPUTER_SEATS = (1, 2, 3, 4, 5)
CHECKPOINTS = (50, 100, 150)
#: The turn by which the mod has to have planned for each of its seats.
PLANNED_BY = 5
METRICS = ("score", "cities", "science", "culture", "techs", "civics", "military",
           "gold", "faith", "tourism", "points")
#: Civ VI government tiers (Base + Expansion2 `Governments` table & `Governments.lua`).
GOVERNMENT_TIERS: dict[str, int] = {
    "GOVERNMENT_CHIEFDOM": 0,
    "GOVERNMENT_AUTOCRACY": 1,
    "GOVERNMENT_OLIGARCHY": 1,
    "GOVERNMENT_CLASSICAL_REPUBLIC": 1,
    "GOVERNMENT_MONARCHY": 2,
    "GOVERNMENT_THEOCRACY": 2,
    "GOVERNMENT_MERCHANT_REPUBLIC": 2,
    "GOVERNMENT_FASCISM": 3,
    "GOVERNMENT_COMMUNISM": 3,
    "GOVERNMENT_DEMOCRACY": 3,
    "GOVERNMENT_CORPORATE_LIBERTARIANISM": 4,
    "GOVERNMENT_DIGITAL_DEMOCRACY": 4,
    "GOVERNMENT_SYNTHETIC_TECHNOCRACY": 4,
}
_KV_RE = re.compile(r"([A-Za-z_][A-Za-z0-9_]*)=([^\s,;]+)")
_SEAT_RE = re.compile(r"\b(?:seat|player)\s*[=:]?\s*(\d+)\b", re.I)
_TIER_ARROW_RE = re.compile(r"\b(?:tier\s*)?([0-4])\s*->\s*(?:tier\s*)?([0-4])\b", re.I)
_GOV_TOKEN_RE = re.compile(r"\b(GOVERNMENT_[A-Z0-9_]+)\b")
_GOVERNOR_ACTION_KINDS = ("appoint", "promote", "assign")
#: Two-sided 95% t values by degrees of freedom; 1.96 past the end.
T95 = (12.71, 4.30, 3.18, 2.78, 2.57, 2.45, 2.36, 2.31, 2.26, 2.23, 2.20, 2.18, 2.16, 2.14,
       2.13, 2.12, 2.11, 2.10, 2.09, 2.09, 2.08, 2.07, 2.07, 2.06, 2.06, 2.06, 2.05, 2.05, 2.05)


def deal(index: int, seed: int = 0) -> tuple[int, ...]:
    """The seats that play with the mod in game `index` (from 0).

    Games come in pairs: three seats at random, then the two left over, so
    every seat number is on each side once in every pair.
    """
    three = sorted(random.Random(f"ai-fix:{seed}:{index // 2}").sample(COMPUTER_SEATS, 3))
    return tuple(three) if index % 2 == 0 else tuple(s for s in COMPUTER_SEATS if s not in three)


def lineup(index: int, lineups: list[str]) -> str:
    return lineups[index // 2 % len(lineups)]


def command(seats: tuple[int, ...], mode: str, difficulty: str, extra: list[str],
            trial: bool = False, rest: str = "stock") -> list[str]:
    return [sys.executable, str(HERE / "civ6_play.py"), "--firaxis-self-play",
            "--ai-fix-seats", ",".join(map(str, seats)), "--ai-fix-lineup", mode, "--difficulty", difficulty,
            "--firaxis-self-play-observe", "none",
            *(["--ai-fix-trial", "--ai-fix-rest", rest] if trial else []), *extra]


def rows(events: Path):
    with events.open(encoding="utf-8", errors="replace") as lines:
        for line in lines:
            # A lane's log is large and most of it is not read here.
            if '"autoplay' in line or '"majors"' in line or '"victory"' in line:
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                if isinstance(row, dict):
                    yield row


def read_game(events: Path) -> dict | None:
    """One strength-test game, or None when the run was not one.

    `problem` says why a game does not count; `turns` is {turn: {seat: major}}.
    """
    game: dict = {"tag": events.parent.name, "seats": None, "build": None, "lineup": None, "turns": {},
                  "rest": (), "versus": "stock",
                  "winner": None, "victory": None, "ended": False, "problem": None}
    for row in rows(events):
        kind = row.get("kind")
        if kind == "autoplay":
            named = row.get("ai_fix_seats")
            if not named:
                return None
            game["seats"] = tuple(int(seat) for seat in str(named).split(","))
            game["build"], game["lineup"] = row.get("ai_fix_build"), row.get("ai_fix_lineup") or "unknown"
            if row.get("ai_fix_rest"):
                game["rest"] = tuple(int(seat) for seat in str(row["ai_fix_rest"]).split(","))
                game["versus"] = f"published {row.get('ai_fix_rest_build') or 'unknown'}"
            if row.get("started") is not True:
                game["problem"] = "the autoplay manager did not take the seat"
        elif kind == "turn" and row.get("self_play") is True:
            game["turns"][row["turn"]] = {m["player"]: m for m in row.get("majors") or ()}
        elif kind == "victory" and not game["ended"]:
            game["ended"], game["victory"] = True, row.get("victory_type")
            last = game["turns"][max(game["turns"])] if game["turns"] else {}
            game["winner"] = next((seat for seat, m in last.items() if m.get("team") == row.get("team")), None)
        elif kind == "autoplay_end" and not game["ended"]:
            game["ended"] = True
    if game["seats"] is None:
        return None
    game["problem"] = game["problem"] or fault(game)
    # An order of the mod's that failed: the game still counts, the build needs a look.
    game["failed"] = sorted({m["fix_fault"] for majors in game["turns"].values() for m in majors.values()
                             if m.get("fix_fault")}, key=lambda why: int(why.split(":")[0]))
    lua_log = events.parent / "Lua.log"
    game["gov_readback"] = read_gov_readback(game, lua_log=lua_log if lua_log.is_file() else None)
    return game


def parse_gov_tier(gov: object) -> int | None:
    """Return the integer tier (0..4) of a Civ VI GovernmentType, or None if unknown."""
    if not isinstance(gov, str):
        return None
    if gov in GOVERNMENT_TIERS:
        return GOVERNMENT_TIERS[gov]
    match = re.match(r"^(?:Tier)?([0-4])$", gov, re.I)
    return int(match.group(1)) if match else None


def _empty_governor_counts() -> dict[str, int]:
    return {"total": 0, "appoint": 0, "promote": 0, "assign": 0}


def _record_governor_action(counts: dict[str, int], value: object) -> bool:
    """Parse one `fix_governor` field or log token into `counts`; return True if telemetry was present."""
    if value is None or value is False:
        return False
    if isinstance(value, int):
        if value >= 0:
            counts["total"] += value
            return True
        return False
    if isinstance(value, list):
        seen = False
        for item in value:
            seen = _record_governor_action(counts, item) or seen
        return seen
    if isinstance(value, dict):
        seen = False
        action = value.get("action")
        if isinstance(action, str) and action:
            kind = action.lower()
            counts["total"] += 1
            if kind in _GOVERNOR_ACTION_KINDS:
                counts[kind] += 1
            seen = True
        for kind in _GOVERNOR_ACTION_KINDS:
            n = value.get(kind)
            if isinstance(n, int) and not isinstance(n, bool) and n >= 0:
                counts[kind] += n
                counts["total"] += n
                seen = True
        return seen
    if isinstance(value, str):
        text = value.strip()
        if not text:
            return False
        # Handles "12:appoint:GOVERNOR_THE_EDUCATOR", "appoint:GOVERNOR_THE_EDUCATOR", or plain action name.
        parts = [p for p in text.split(":") if p]
        if parts and parts[0].isdigit():
            parts = parts[1:]
        if not parts:
            return False
        kind = parts[0].lower()
        counts["total"] += 1
        if kind in _GOVERNOR_ACTION_KINDS:
            counts[kind] += 1
        return True
    return False


def parse_gov_lua_log(lines: str | list[str] | tuple[str, ...] | Path | None) -> dict[int, dict]:
    """Parse optional `fix_gov`, `fix_anarchy`, and `fix_governor` lines from a Lua.log.

    Returns `{seat: {"gov_events": [...], "fix_gov_actions": int, "target_tier": int | None,
    "anarchy_seen": bool, "anarchy_events": int, "anarchy_turns": int,
    "fix_anarchy_guards": int, "fix_governor": {"total", "appoint", "promote", "assign"}}}`.
    """
    if lines is None:
        return {}
    if isinstance(lines, Path):
        if not lines.is_file():
            return {}
        raw_lines = lines.read_text(encoding="utf-8", errors="replace").splitlines()
    elif isinstance(lines, str):
        raw_lines = lines.splitlines()
    else:
        raw_lines = list(lines)

    per_seat: dict[int, dict] = {}

    def bucket(seat: int) -> dict:
        return per_seat.setdefault(seat, {
            "gov_events": [],
            "fix_gov_actions": 0,
            "target_tier": None,
            "anarchy_seen": False,
            "anarchy_events": 0,
            "anarchy_turns": 0,
            "fix_anarchy_guards": 0,
            "fix_governor": _empty_governor_counts(),
            "governor_seen": False,
        })

    def update_target(entry: dict, value: int | None) -> None:
        if value is not None and (entry["target_tier"] is None or value > entry["target_tier"]):
            entry["target_tier"] = value

    for line in raw_lines:
        if "fix_gov" not in line and "fix_anarchy" not in line and "fix_governor" not in line:
            continue
        kv = {k.lower(): v.strip("\"',") for k, v in _KV_RE.findall(line)}
        seat_str = kv.get("seat") or kv.get("player")
        if seat_str is None:
            seat_match = _SEAT_RE.search(line)
            seat_str = seat_match.group(1) if seat_match else None
        if seat_str is None or not seat_str.isdigit():
            continue
        entry = bucket(int(seat_str))

        if re.search(r"\bfix_governor\b", line):
            entry["governor_seen"] = True
            action = kv.get("action")
            if action:
                _record_governor_action(entry["fix_governor"], action)
            else:
                after = re.search(r"\bfix_governor\b[:\s]+(\S+)", line)
                token = after.group(1) if after else ""
                if token and "=" not in token:
                    _record_governor_action(entry["fix_governor"], token)
                else:
                    entry["fix_governor"]["total"] += 1

        if re.search(r"\bfix_gov\b", line):
            entry["fix_gov_actions"] += 1
            from_gov = kv.get("from") or kv.get("from_gov")
            to_gov = kv.get("to") or kv.get("to_gov") or kv.get("gov") or kv.get("government")
            gov_tokens = _GOV_TOKEN_RE.findall(line)
            if not from_gov and not to_gov and len(gov_tokens) >= 2:
                from_gov, to_gov = gov_tokens[0], gov_tokens[1]
            elif not to_gov and len(gov_tokens) == 1:
                to_gov = gov_tokens[0]
            from_tier = parse_gov_tier(kv.get("from_tier")) if "from_tier" in kv else parse_gov_tier(from_gov)
            to_tier = parse_gov_tier(kv.get("to_tier") or kv.get("tier"))
            if to_tier is None:
                to_tier = parse_gov_tier(to_gov)
            arrow = _TIER_ARROW_RE.search(line)
            if arrow:
                if from_tier is None:
                    from_tier = int(arrow.group(1))
                if to_tier is None:
                    to_tier = int(arrow.group(2))
            target_tier = parse_gov_tier(kv.get("target_tier") or kv.get("target"))
            if target_tier is None:
                target_tier = to_tier
            update_target(entry, target_tier)
            update_target(entry, to_tier)
            entry["gov_events"].append({
                "from": from_gov,
                "to": to_gov,
                "from_tier": from_tier,
                "to_tier": to_tier,
                "target_tier": target_tier,
            })

        if re.search(r"\bfix_anarchy(?:_guard)?\b", line):
            entry["anarchy_seen"] = True
            lower = line.lower()
            is_guard = (
                "fix_anarchy_guard" in lower
                or kv.get("guard") in ("1", "true", "yes")
                or kv.get("action") in ("guard", "block", "blocked", "skip", "skipped", "prevented")
                or bool(kv.get("blocked"))
                or any(word in lower for word in ("guard", "blocked", "skipped", "prevented"))
            )
            if is_guard:
                entry["fix_anarchy_guards"] += 1
            else:
                raw_turns = kv.get("anarchy_turns") or kv.get("turns")
                raw_flag = kv.get("anarchy") or kv.get("in_anarchy")
                turns_val = int(raw_turns) if raw_turns and raw_turns.isdigit() else None
                if (turns_val is not None and turns_val > 0) or (raw_flag in ("1", "true", "yes")):
                    entry["anarchy_events"] += 1
                    entry["anarchy_turns"] += turns_val if turns_val and turns_val > 0 else 1

    return per_seat


def _aggregate_gov_seats(seats: list[dict]) -> dict:
    """Aggregate per-seat government/anarchy/governor readback metrics."""
    gov_seen = [s for s in seats if s["has_gov_telemetry"]]
    anarchy_seen = [s for s in seats if s["has_anarchy_telemetry"]]
    gov_tiers = [s["max_gov_tier"] for s in seats if s["max_gov_tier"] is not None]
    target_tiers = [s["target_tier"] for s in seats if s["target_tier"] is not None]
    anarchy_events = sum(s["anarchy_events"] for s in seats)
    anarchy_turns = sum(s["anarchy_turns"] for s in seats)
    governors = _empty_governor_counts()
    for s in seats:
        for key in governors:
            governors[key] += s["fix_governor"][key]
    return {
        "seats_with_telemetry": len(seats),
        "gov_seats": len(gov_seen),
        "anarchy_seats": len(anarchy_seen),
        "gov_upgrades": sum(s["gov_upgrades"] for s in seats),
        "gov_swaps": sum(s["gov_swaps"] for s in seats),
        "max_gov_tier": max(gov_tiers) if gov_tiers else None,
        "target_tier": max(target_tiers) if target_tiers else None,
        "anarchy_events": anarchy_events,
        "anarchy_turns": anarchy_turns,
        "anarchy_zero": (anarchy_events == 0 and anarchy_turns == 0) if anarchy_seen else None,
        "fix_gov_actions": sum(s["fix_gov_actions"] for s in seats),
        "fix_anarchy_guards": sum(s["fix_anarchy_guards"] for s in seats),
        "fix_governor": governors,
    }


def read_gov_readback(game: dict, lua_log: str | list[str] | tuple[str, ...] | Path | None = None) -> dict:
    """Parse `fix_gov`, `fix_anarchy`, and `fix_governor` telemetry for one game.

    Reads per-turn `majors` rows from `game["turns"]` (as emitted by `CivvisSelfPlay.trialPolicies`)
    and merges any structured `fix_gov` / `fix_anarchy` / `fix_governor` lines from `lua_log`.
    Legacy games without these fields cleanly report `has_telemetry=False`.
    """
    mod_seats = set(game.get("seats") or ())
    rest_seats = set(game.get("rest") or ())
    turns = game.get("turns") or {}
    log_by_seat = parse_gov_lua_log(lua_log)

    candidate_seats = sorted({
        *(seat for majors in turns.values() for seat in majors),
        *log_by_seat.keys(),
    })

    per_seat: dict[int, dict] = {}
    for seat in candidate_seats:
        log = log_by_seat.get(seat)
        has_gov = bool(log and (log["gov_events"] or log["fix_gov_actions"] > 0))
        has_anarchy = bool(log and log["anarchy_seen"])
        has_governor = bool(log and log["governor_seen"])

        governments: list[str] = []
        tier_progression: list[str] = []
        gov_swaps = 0
        gov_upgrades = 0
        max_tier: int | None = None
        target_tier: int | None = log["target_tier"] if log else None
        prev_gov: str | None = None
        prev_tier: int | None = None
        anarchy_turns = log["anarchy_turns"] if log else 0
        anarchy_events = log["anarchy_events"] if log else 0
        in_anarchy = False
        fix_gov_actions = log["fix_gov_actions"] if log else 0
        fix_anarchy_guards = log["fix_anarchy_guards"] if log else 0
        governor_counts = dict(log["fix_governor"]) if log else _empty_governor_counts()
        last_governor_token: str | None = None

        # Walk turn rows chronologically.
        row_gov_seen = False
        for turn in sorted(turns):
            major = turns[turn].get(seat)
            if not isinstance(major, dict):
                continue
            gov = major.get("fix_gov")
            if isinstance(gov, str) and gov:
                has_gov = True
                row_gov_seen = True
                if gov != "-":
                    tier = parse_gov_tier(gov)
                    if tier is not None and (max_tier is None or tier > max_tier):
                        max_tier = tier
                    if prev_gov is None:
                        governments.append(gov)
                    elif gov != prev_gov:
                        governments.append(gov)
                        gov_swaps += 1
                        if prev_tier is not None and tier is not None:
                            tier_progression.append(f"{prev_tier}->{tier}")
                            if tier > prev_tier:
                                gov_upgrades += 1
                    prev_gov = gov
                    if tier is not None:
                        prev_tier = tier

            anarchy = major.get("fix_anarchy")
            if isinstance(anarchy, bool):
                has_anarchy = True
                if anarchy:
                    anarchy_turns += 1
                    if not in_anarchy:
                        anarchy_events += 1
                        in_anarchy = True
                else:
                    in_anarchy = False

            gov_act = major.get("fix_governor")
            if gov_act is not None:
                # Deduplicate repeated turn-stamped property strings ("12:appoint:...").
                if isinstance(gov_act, str) and gov_act == last_governor_token:
                    has_governor = True
                elif _record_governor_action(governor_counts, gov_act):
                    has_governor = True
                    if isinstance(gov_act, str):
                        last_governor_token = gov_act

        # If `fix_gov` came from Lua.log without turn-row `fix_gov`, apply log transitions.
        if log and log["gov_events"]:
            for ev in log["gov_events"]:
                for tier_val in (ev["from_tier"], ev["to_tier"]):
                    if tier_val is not None and (max_tier is None or tier_val > max_tier):
                        max_tier = tier_val
                if not row_gov_seen:
                    src, dst = ev["from"], ev["to"]
                    if src and (not governments or governments[-1] != src):
                        governments.append(src)
                    if dst and (not governments or governments[-1] != dst):
                        governments.append(dst)
                    if (src and dst and src != dst) or (
                        ev["from_tier"] is not None and ev["to_tier"] is not None
                        and ev["to_tier"] != ev["from_tier"]
                    ):
                        gov_swaps += 1
                        if ev["from_tier"] is not None and ev["to_tier"] is not None:
                            tier_progression.append(f"{ev['from_tier']}->{ev['to_tier']}")
                            if ev["to_tier"] > ev["from_tier"]:
                                gov_upgrades += 1

        if max_tier is not None and (target_tier is None or max_tier > target_tier):
            target_tier = max_tier

        if not (has_gov or has_anarchy or has_governor):
            continue

        side = "mod" if seat in mod_seats else ("rest" if seat in rest_seats else "stock")
        per_seat[seat] = {
            "side": side,
            "has_gov_telemetry": has_gov,
            "has_anarchy_telemetry": has_anarchy,
            "has_governor_telemetry": has_governor,
            "gov_upgrades": gov_upgrades,
            "gov_swaps": gov_swaps,
            "max_gov_tier": max_tier,
            "target_tier": target_tier,
            "governments": governments,
            "tier_progression": tier_progression,
            "anarchy_events": anarchy_events,
            "anarchy_turns": anarchy_turns,
            "anarchy_zero": (anarchy_events == 0 and anarchy_turns == 0) if has_anarchy else None,
            "fix_gov_actions": fix_gov_actions,
            "fix_anarchy_guards": fix_anarchy_guards,
            "fix_governor": governor_counts,
        }

    mod_list = [s for s in per_seat.values() if s["side"] == "mod"]
    other_list = [s for s in per_seat.values() if s["side"] != "mod"]
    return {
        "has_telemetry": bool(per_seat),
        "seats": per_seat,
        "mod": _aggregate_gov_seats(mod_list),
        "other": _aggregate_gov_seats(other_list),
        "total": _aggregate_gov_seats(list(per_seat.values())),
    }


def _aggregate_gov_games(games: list[dict]) -> dict:
    """Aggregate `gov_readback` across a group of counted games for one build."""
    mod_seats: list[dict] = []
    other_seats: list[dict] = []
    with_telemetry = 0
    for game in games:
        rb = game.get("gov_readback")
        if rb is None:
            rb = read_gov_readback(game)
        if rb.get("has_telemetry"):
            with_telemetry += 1
            for seat_data in rb["seats"].values():
                if seat_data["side"] == "mod":
                    mod_seats.append(seat_data)
                else:
                    other_seats.append(seat_data)
    return {
        "games_with_telemetry": with_telemetry,
        "mod": _aggregate_gov_seats(mod_seats),
        "other": _aggregate_gov_seats(other_seats),
        "total": _aggregate_gov_seats(mod_seats + other_seats),
    }


def fault(game: dict) -> str | None:
    if not game["ended"]:
        return "the game has no ending"
    if not game["build"]:
        return "the mod did not say which build it is (a build before the seat list)"
    turns = game["turns"]
    early = [majors for turn, majors in turns.items() if turn <= PLANNED_BY]
    for plan, build, seats in (("fix", "the mod", set(game["seats"])),
                               ("fix_rest", "the published build", set(game["rest"]))):
        for turn, majors in sorted(turns.items()):
            for seat, major in majors.items():
                if major.get(plan) and seat not in seats:
                    return f"seat {seat} played with {build} and was not dealt it (turn {turn})"
        late = sorted(seat for seat in seats if not any((m.get(seat) or {}).get(plan) for m in early))
        if late:
            return f"{build} had no plan for seat {late[0]} by turn {PLANNED_BY}"
    return None


def seat_value(majors: dict, seat: int, metric: str) -> float | None:
    """A seat's reading; one that is out of the game stands at 0."""
    major = majors.get(seat)
    if major is None:
        return 0.0
    value = major.get(metric)
    return float(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else None


def edge(game: dict, turn: int, metric: str) -> float | None:
    """How far the mod seats stand over the other seats at `turn`, in logs.

    The difference of the two sides' mean logarithms: swapping the sides flips
    its sign exactly, so equal sides average zero over a pair of games. A seat
    below a tenth of the table's median (out of the game, or none of it yet)
    counts as that tenth. None when the game was over by then, either side is
    empty, a seat could not be read, or the median seat has none.
    """
    majors = game["turns"].get(turn)
    if majors is None:
        return None
    sides: tuple[list, list] = ([], [])
    for seat in COMPUTER_SEATS:
        value = seat_value(majors, seat, metric)
        if value is None:
            return None
        sides[0 if seat in game["seats"] else 1].append(value)
    if not all(sides):
        return None
    least = statistics.median(sides[0] + sides[1]) / 10
    if least <= 0:
        return None
    mod, stock = (statistics.mean(math.log(max(value, least)) for value in side) for side in sides)
    return mod - stock


def percent(log: float | None) -> float | None:
    """A log difference as the share more (or less) it stands for."""
    return None if log is None else math.exp(log) - 1


def interval(values: list[float]) -> dict:
    """Mean and 95% interval over games; no interval from a single game."""
    n = len(values)
    mean = sum(values) / n
    if n < 2:
        return {"games": n, "mean": mean, "low": None, "high": None}
    spread = math.sqrt(sum((v - mean) ** 2 for v in values) / (n - 1) / n)
    reach = (T95[n - 2] if n - 2 < len(T95) else 1.96) * spread
    return {"games": n, "mean": mean, "low": mean - reach, "high": mean + reach}


def wins(games: list[dict]) -> dict:
    """The mod's wins against what an equal AI in as many seats would take."""
    decided = [g for g in games if g["winner"] in COMPUTER_SEATS]
    share = [len(g["seats"]) / len(COMPUTER_SEATS) for g in decided]
    won = sum(g["winner"] in g["seats"] for g in decided)
    spread = math.sqrt(sum(p * (1 - p) for p in share))
    return {"games": len(decided), "won": won, "expected": sum(share),
            "z": (won - sum(share)) / spread if spread else None}


def comparison_problem(game: dict) -> str | None:
    """A timing run can give every seat to one build. A strength test needs two sides."""
    seats = set(COMPUTER_SEATS)
    mod = set(game["seats"])
    if not mod or mod == seats:
        return "a comparison needs computer seats on both sides"
    if not mod.issubset(seats) or len(mod) != len(game["seats"]):
        return "the mod needs distinct computer seats"
    remaining = seats - mod
    rest = game["rest"]
    if rest and (set(rest) != remaining or len(rest) != len(remaining)):
        return "the published build must play exactly the remaining computer seats"
    return None


def report(games: list[dict]) -> dict:
    good, left_out = [], {}
    for game in games:
        problem = game["problem"] or comparison_problem(game)
        if problem:
            left_out[game["tag"]] = problem
        else:
            good.append(game)
    out: dict = {"counted": len(good), "left_out": left_out, "builds": {}}
    for key in sorted({(g["build"], g["lineup"], g["versus"]) for g in good}):
        group = [g for g in good if (g["build"], g["lineup"], g["versus"]) == key]
        marks: dict = {}
        for name, turn_of in [*((f"turn {t}", lambda g, t=t: t) for t in CHECKPOINTS),
                              ("the end", lambda g: max(g["turns"]))]:
            readings = {}
            for metric in METRICS:
                values = [v for g in group if (v := edge(g, turn_of(g), metric)) is not None]
                if values:
                    read = interval(values)
                    readings[metric] = {**read, **{k: percent(read[k]) for k in ("mean", "low", "high")}}
            marks[name] = readings
        name = " ".join(key[:2]) + ("" if key[2] == "stock" else f" against {key[2]}")
        out["builds"][name] = {"games": len(group), "versus": key[2], "wins": wins(group), "edges": marks,
                               "failed_orders": {g["tag"]: g["failed"] for g in group if g["failed"]},
                               "gov_readback": _aggregate_gov_games(group)}
    return out


def _format_gov_side(label: str, agg: dict) -> str:
    tier = f"T{agg['max_gov_tier']}" if agg["max_gov_tier"] is not None else "n/a"
    if agg["anarchy_zero"] is True:
        anarchy = "0 (verified)"
    elif agg["anarchy_zero"] is False:
        anarchy = f"{agg['anarchy_events']} ({agg['anarchy_turns']}t)"
    else:
        anarchy = "n/a"
    govs = agg["fix_governor"]
    return (f"    {label:6} upgrades={agg['gov_upgrades']} swaps={agg['gov_swaps']} max_tier={tier}"
            f" anarchy_events={anarchy} fix_gov_actions={agg['fix_gov_actions']}"
            f" fix_anarchy_guards={agg['fix_anarchy_guards']}"
            f" fix_governor={govs['total']}"
            f" (appoint={govs['appoint']} promote={govs['promote']} assign={govs['assign']})")


def show(result: dict) -> str:
    lines = [f"CIVVIS AI fix in the real game: {result['counted']} games counted"]
    for tag, why in result["left_out"].items():
        lines.append(f"  left out {tag}: {why}")
    for build, block in result["builds"].items():
        won = block["wins"]
        lines.append(f"\nbuild {build}: {block['games']} games")
        if won["games"]:
            lines.append(f"  wins: {won['won']} of {won['games']} a computer seat won; an equal AI "
                         f"in those seats takes {won['expected']:.1f}"
                         + (f" (z {won['z']:+.1f})" if won["z"] is not None else ""))
        for tag, failed in block["failed_orders"].items():
            lines.append(f"  orders that failed in {tag}: {len(failed)}, first on turn {failed[0]}")
        gov_rb = block.get("gov_readback")
        if gov_rb and gov_rb.get("games_with_telemetry", 0) > 0:
            lines.append(f"  gov/anarchy/governor readback ({gov_rb['games_with_telemetry']} games):")
            if gov_rb["mod"]["seats_with_telemetry"]:
                lines.append(_format_gov_side("mod", gov_rb["mod"]))
            if gov_rb["other"]["seats_with_telemetry"]:
                lines.append(_format_gov_side(block["versus"], gov_rb["other"]))
        for name, readings in block["edges"].items():
            if not readings:
                continue
            lines.append(f"  its seats over the {block['versus']} seats at {name}  (95% interval over games)")
            for metric, r in readings.items():
                span = "one game, no interval" if r["low"] is None else f"{r['low']:+7.0%} to {r['high']:+.0%}"
                mark = "  *" if r["low"] is not None and (r["low"] > 0 or r["high"] < 0) else ""
                lines.append(f"    {metric:9}{r['mean']:+7.0%}   {span}   {r['games']} games{mark}")
    return "\n".join(lines)


def play(args: argparse.Namespace, run=subprocess.call, halted=gamelock.operator_halt_description) -> int:
    failures = 0
    for index in range(args.first, args.first + args.games):
        line = command(deal(index, args.seed), lineup(index, args.lineups.split(",")), args.difficulty, args.extra,
                       args.trial, args.rest)
        if args.plan:
            print(" ".join(line))
            continue
        why = halted()
        if why:
            print(f"not started: {why}", file=sys.stderr)
            return 3
        print(f"[ai-fix] game {index}: seats {line[line.index('--ai-fix-seats') + 1]}, "
              f"lineup {line[line.index('--ai-fix-lineup') + 1]}", flush=True)
        failures = failures + 1 if run(line) else 0
        if failures == 2:
            print("two games in a row did not finish; stopping", file=sys.stderr)
            return 1
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="command", required=True)
    one = sub.add_parser("run", help="play strength-test games one after another")
    one.add_argument("--games", type=int, default=20)
    one.add_argument("--first", type=int, default=0, help="number of the first game (to go on with a series)")
    one.add_argument("--seed", type=int, default=0, help="which random deal of the seats")
    one.add_argument("--difficulty", default="DIFFICULTY_DEITY")
    one.add_argument("--lineups", default="mixed,strong", help="the mod's lineups, one per pair of games")
    one.add_argument("--trial", action="store_true", help="play this checkout's build, not the published one")
    one.add_argument("--rest", choices=("stock", "published"), default="stock",
                     help="with --trial: what the other computer seats play")
    one.add_argument("--plan", action="store_true", help="print the commands and start nothing")
    one.add_argument("extra", nargs="*", help="further civ6_play.py options, after --")
    two = sub.add_parser("report", help="compare the two sides over the games on this host")
    two.add_argument("--runs", type=Path, default=RUNS)
    two.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)
    if args.command == "run" and args.rest == "published" and not args.trial:
        ap.error("--rest published needs --trial")
    if args.command == "run":
        return play(args)
    found = [read_game(events) for events in sorted(args.runs.glob("*/events.jsonl"))]
    result = report([game for game in found if game is not None])
    print(json.dumps(result, indent=1) if args.json else show(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
