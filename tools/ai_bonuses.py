"""CIVVIS with the bonuses Civ VI hands its own AI, in a Single Player game.

`civ6_play.py --cheat-level N` gives them to our own seat, which Civ VI counts as a
person and gives nothing. `--rival-cheat-level N` raises the computer players past what
their difficulty already gives them, whoever plays them: Civ VI's AI, a mod, or the
CIVVIS engine (`civ6_solo.py`). N is a place on the scale of cheating
(docs/CHEAT_SCALE.md): 1 to 4 are King to Deity, 5 and 6 the two steps past Deity. The
mod's half is `CivvisHotseatHandicap.sql` and `.lua`, which Hot Seat games use too.

Off unless asked for. A game with either is off the record (`mark`): a win with Deity's
bonuses is no win of ours at Deity.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

#: The policy file's key for our own seat, read by `civ6_civvis_climb.py` once a game.
POLICY_KEY = "CIVVIS_CHEAT_LEVEL"
#: As much as the computer players of this game play with.
MATCH = "match"
TOP = 6
#: Each level as a player's name says it (`strategies::level_name`).
NAMES = ("Lv 4 (Prince)", "Lv 5 (King)", "Lv 6 (Emperor)", "Lv 7 (Immortal)", "Lv 8 (Deity)",
         "Lv 9 (Deity+1)", "Lv 10 (Deity+2)")
#: The difficulties whose AI gets bonuses, from level 0 up.
DIFFICULTIES = ("DIFFICULTY_PRINCE", "DIFFICULTY_KING", "DIFFICULTY_EMPEROR",
                "DIFFICULTY_IMMORTAL", "DIFFICULTY_DEITY")
#: The steps an AI mod adds of its own (`beta/elo_page.py` `MOD_CHEAT_LEVELS`).
MOD_STEPS = {"rhai": 1, "rhai-5": 1}
#: The file that keeps a game out of every record (`civ6_ladder.with_diagnostic`).
MARK = "native-diagnostic.json"
#: How the ranked loop names such a game. Whatever picks ranked games by name (the win
#: videos, the publisher, a leader's record) never sees one; what watches `civvis-*` does.
TAG_PREFIX = "civvis-bonus-"
KIND = "ai_bonuses"
#: Our own Steam mod in every computer seat (`rival_mods.OWN_NAME`).
OWN_MOD = "civvis-ai-fix"


def read_level(text: str) -> int | str:
    """`--cheat-level`: 0 (none) to 6, or `match`."""
    text = str(text).strip().lower()
    if text == MATCH:
        return MATCH
    if text not in [str(level) for level in range(TOP + 1)]:
        raise argparse.ArgumentTypeError(f"use 0 (none) to {TOP}, or {MATCH}")
    return int(text)


def read_levels(text: str) -> list[int]:
    """`--rival-cheat-level`: one level, or one a computer player."""
    levels = [read_level(part) for part in str(text).split(",")]
    if MATCH in levels:
        raise argparse.ArgumentTypeError(f"use levels 0 to {TOP}, e.g. 5 or 5,0,0,6,0")
    return levels


def policy_level(value: str | None) -> int | str:
    """The policy file's level; 0 when it names none or one that does not read."""
    if not (value or "").strip():
        return 0
    try:
        return read_level(value)
    except argparse.ArgumentTypeError as error:
        print(f"[policy] ignoring {POLICY_KEY}={value!r}: {error}", flush=True)
        return 0


def stock_level(difficulty: str) -> int | None:
    """The level Civ VI gives its own AI at `difficulty`: 0 at Prince, where it pays one
    step of yields and nothing else. `None` below Prince, where it helps the person."""
    return DIFFICULTIES.index(difficulty) if difficulty in DIFFICULTIES else None


def seat_level(asked: int | str | None, difficulty: str, mods=(), raised=()) -> int | None:
    """What our seat is given, `None` for nothing. `match` is what the best-off computer
    player has: the difficulty's level or the one it is `raised` to, and a mod's own step
    (RHAI at Deity plays with one step more than Deity's)."""
    if asked != MATCH:
        return asked or None
    steps = max((MOD_STEPS.get(mod, 0) for mod in mods or ()), default=0)
    stock = max(raised, default=stock_level(difficulty))
    if stock is None:
        return steps or None
    return min(TOP, stock + steps)


def rival_levels(asked: list[int] | None, difficulty: str, majors: int) -> dict[str, int]:
    """`--rival-cheat-level`: the level each computer player is raised to, by seat. A
    level at or below its difficulty's own is refused: a rival can only be raised."""
    asked = list(asked or [])
    if not any(asked):
        return {}
    seats = range(1, majors)
    if len(asked) == 1:
        asked *= len(seats)
    if len(asked) != len(seats):
        raise ValueError(f"--rival-cheat-level needs one level or {len(seats)}, in seat order")
    base = stock_level(difficulty) or 0
    low = sorted({level for level in asked if 0 < level <= base})
    if low:
        raise ValueError(f"--rival-cheat-level {low[0]}: a computer player at {difficulty} already "
                         f"has the bonuses of level {base} (use {base + 1} to {TOP}, or 0 to leave it)")
    return {str(seat): level for seat, level in zip(seats, asked) if level}


def config(args: argparse.Namespace, majors: int) -> dict:
    """The control mod's settings for this game; nothing at all when nobody asked."""
    theirs = rival_levels(getattr(args, "rival_cheat_level", None), args.difficulty, majors)
    item = getattr(args, "ai_fix_bonuses", None)
    if item:
        if OWN_MOD not in (getattr(args, "rival_mods", None) or []) or theirs:
            raise ValueError(f"--ai-fix-bonuses is that mod's own setting: it needs --rival-mods {OWN_MOD}, "
                             "and no --rival-cheat-level beside it")
        # Checked as a raise, given by the mod itself (rivals/Bonuses.lua).
        item = {"AiFixBonuses": rival_levels([item], args.difficulty, majors)}
    ours = seat_level(getattr(args, "cheat_level", None), args.difficulty,
                      getattr(args, "rival_mods", None),
                      (theirs or (item or {}).get("AiFixBonuses", {})).values())
    if ours is None and not theirs:
        return item or {}
    return {**(item or {}), "HandicapSinglePlayer": True,
            # A loaded save has the bonuses it was started with, and is given no others.
            "HotseatAgentCheatNewGame": not getattr(args, "load_save", None),
            "HotseatAgentCheatLevels": {} if ours is None else {"0": ours},
            **({"HotseatFiraxisCheatLevels": theirs,
                "HotseatFiraxisBaseLevel": stock_level(args.difficulty) or 0} if theirs else {})}


def asked(settings: dict) -> dict[int, int]:
    """The level each seat was to be given, by seat, from the mod's settings."""
    levels = dict(settings.get("AiFixBonuses") or {})
    if settings.get("HandicapSinglePlayer"):
        levels.update({**(settings.get("HotseatFiraxisCheatLevels") or {}),
                       **(settings.get("HotseatAgentCheatLevels") or {})})
    return {int(seat): int(level) for seat, level in sorted(levels.items(), key=lambda row: int(row[0]))}


def label(levels: dict[int, int]) -> str:
    """Who plays with what, in the words of a player's name."""
    said = [f"our seat with the AI bonuses of {NAMES[levels[0]]}"] if 0 in levels else []
    by_level: dict[int, list[int]] = {}
    for seat, level in levels.items():
        if seat:
            by_level.setdefault(level, []).append(seat)
    said += [f"computer player{'s' if len(seats) > 1 else ''} {', '.join(map(str, seats))} raised to {NAMES[level]}"
             for level, seats in sorted(by_level.items())]
    return "; ".join(said)


def marker(settings: dict) -> dict | None:
    """What a game with bonuses is, for every record it stays out of; `None` without."""
    levels = asked(settings)
    if not levels:
        return None
    return {"kind": KIND, "label": label(levels),
            "cheat_levels": {str(seat): level for seat, level in levels.items()}}


def mark(run_dir: Path, settings: dict) -> dict | None:
    """Keep the game out of the ladder and every page read from it, before it starts. A
    mark that is there already stays (`civ6_solo.off_the_record`)."""
    marked = marker(settings)
    path = Path(run_dir) / MARK
    if marked and not path.exists():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(marked, indent=2, sort_keys=True) + "\n")
    return marked


def said(event: dict) -> str:
    """One `seat_bonus` event (what the mod's script did for a seat) as a line."""
    seat, status = event.get("seat"), event.get("status")
    if seat == -1:
        return ("the bonus script is running in the game" if status == "loaded"
                else f"⚠ the bonus script is not running: {event.get('why')}")
    who = "our seat" if seat == 0 else f"computer player {seat}"
    level = event.get("level")
    named = NAMES[int(level)] if isinstance(level, (int, float)) and 0 <= level <= TOP else level
    if status == "applied":
        past = f", past its own level {event['base']}" if event.get("base") is not None else ""
        return f"{who}: AI bonuses of {named} given ({event.get('attachments')} effects{past})"
    if status == "warriors":
        return f"{who}: {event.get('added')} extra Warriors placed, {event.get('pending')} to come"
    if status == "city_units":
        return (f"{who}: city {event.get('city')} brought {event.get('settlers')} extra Settler, "
                f"{event.get('builders')} extra Builder")
    if status == "carried":
        return f"{who}: AI bonuses of {named}, from the save"
    return f"⚠ {who}: no AI bonuses ({status}): {event.get('why') or event}"


def observe_cities(state: dict, event: dict) -> None:
    """Count our own foundations once across frames, even if we later lose a city."""
    if event.get("cheat_level") is not None:
        seen = state.setdefault("bonus_cities", set())
        for city in event.get("cities") or ():
            if city.get("original_owner") == 0 and city.get("id") is not None:
                seen.add(city["id"])


def readback(events, settings: dict, *, founded: int | None = None) -> dict | None:
    """What was asked for and what the game took, for the summary."""
    levels = asked(settings)
    if not levels:
        return None
    given: dict[str, int] = {}
    problems = []
    # Placement retries can clear a shortage on a later turn.
    warriors = {}
    placed = {}
    grants = {}
    bases = {}
    for event in events:
        if event.get("status") in ("applied", "carried") and event.get("level") is not None:
            given[str(event.get("seat"))] = int(event["level"])
            if event["status"] == "applied":
                bases[event["seat"]] = int(event.get("base") or 0)
        elif event.get("status") == "city_units":
            key = (event["seat"], event["city"])
            if key in grants:
                problems.append(f"duplicate grant for seat {key[0]}, city {key[1]}")
            grants[key] = (event.get("settlers"), event.get("builders"))
        elif event.get("status") == "warriors":
            seat = event["seat"]
            warriors[seat] = event
            placed[seat] = placed.get(seat, 0) + int(event["added"])
        elif event.get("status") != "loaded":
            problems.append(said(event))
    problems.extend(said(event) for event in warriors.values() if event.get("pending"))
    for seat, base in bases.items():
        expected = levels.get(seat, 0) - base
        if placed.get(seat, 0) != expected:
            problems.append(f"seat {seat} got {placed.get(seat, 0)} extra Warriors, expected {expected}")
    # The game gives one of each per foundation until the supply runs out.
    # A raise only supplies the difference. A carried save can start at any
    # city count, so never infer missing grants from the cities it opens with.
    if founded is not None and 0 in bases:
        for city in range(1, min(founded, (levels.get(0, 0) + 1) // 2) + 1):
            if (0, city) not in grants:
                problems.append(f"no unit report for our city {city}")
    for (seat, city), actual in grants.items():
        if seat not in bases:
            continue
        base, level = bases[seat], levels.get(seat, 0)
        settlers = int(base // 2 < city <= level // 2)
        builders = int((base + 1) // 2 < city <= (level + 1) // 2)
        if seat == 0 and founded is not None and city > founded:
            problems.append(f"units reported for our city {city} after only {founded} foundations")
        if actual != (settlers, builders):
            problems.append(f"seat {seat}, city {city} got {actual}, expected {(settlers, builders)} "
                            "(Settlers, Builders)")
    wanted = {str(seat): level for seat, level in levels.items()}
    return {"asked": wanted, "given": given, "took": given == wanted and not problems,
            **({"problems": problems[:12]} if problems else {})}
