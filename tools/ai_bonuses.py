"""CIVVIS with the bonuses Civ VI hands its own AI, in a Single Player game.

`civ6_play.py --cheat-level N` gives them to our own seat, which Civ VI counts as a
person. `--rival-cheat-level N` raises the computer players past what
their difficulty already gives them, whoever plays them: Civ VI's AI, a mod, or the
CIVVIS engine (`civ6_solo.py`). N is a place on the scale of cheating
(docs/CHEAT_SCALE.md): 1 to 4 are King to Deity, 5 and 6 the two steps past Deity. The
mod's half is `CivvisHotseatHandicap.sql` and `.lua`, which Hot Seat games use too.
`--ai-fix-difficulty` for Workshop or full-engine opponents and `--civvis-difficulty` for
the original controller use the setup numbers (1 Settler through 8 Deity).
The diagnostic record counts from Prince so the first three choices
are -3, -2 and -1. None of these gives the AI a bonus.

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
#: The full setup scale. Keep NAMES indexed by the original zero-based steps.
PICKER_NAMES = ("Lv 1 (Settler)", "Lv 2 (Chieftain)", "Lv 3 (Warlord)", *NAMES)
#: The lower choices still matter when removing the help given to a person.
LOW_DIFFICULTIES = ("DIFFICULTY_SETTLER", "DIFFICULTY_CHIEFTAIN", "DIFFICULTY_WARLORD")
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
    step of yields and combat experience. `None` below Prince, where it helps the person."""
    return DIFFICULTIES.index(difficulty) if difficulty in DIFFICULTIES else None


def seat_level(asked: int | str | None, difficulty: str, mods=(), raised=()) -> int | None:
    """What our seat is given, `None` for nothing. `match` is what the best-off computer
    player has: the difficulty's level or the one it is `raised` to, and a mod's own step
    (RHAI at Deity plays with one step more than Deity's)."""
    if asked != MATCH:
        return asked or None
    steps = max((MOD_STEPS.get(mod, 0) for mod in mods or ()), default=0)
    stock = max(raised, default=stock_level(difficulty))
    if stock is None or stock < 0:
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


def engine_seats(text: str, majors: int) -> list[int]:
    """The explicit computer seats in a civ6_solo game, never the local player."""
    if majors < 2:
        raise ValueError("--solo-seats needs a map with computer opponents or an explicit --players count")
    numbers = [n.strip() for n in text.split(",")]
    if not all(n.isdecimal() and 1 <= int(n) < majors for n in numbers):
        raise ValueError(f"--solo-seats needs computer seats from 1 through {majors - 1}")
    return sorted({int(n) for n in numbers})


def config(args: argparse.Namespace, majors: int) -> dict:
    """The control mod's settings for this game; nothing at all when nobody asked."""
    theirs = rival_levels(getattr(args, "rival_cheat_level", None), args.difficulty, majors)
    legacy = getattr(args, "ai_fix_bonuses", None)
    difficulty = getattr(args, "ai_fix_difficulty", None)
    lineup = getattr(args, "ai_fix_lineup", None)
    solo = getattr(args, "solo_seats", None)
    mods = getattr(args, "rival_mods", None) or []
    item = {}
    # The unattended full engine installs its own copy of the seat scripts.
    # Installing AI fix as well would open each rival's turn twice.
    if solo and OWN_MOD in mods:
        raise ValueError(f"--solo-seats already runs the engine. Omit --rival-mods {OWN_MOD} "
                         "and use --ai-fix-difficulty for the selected seats")
    partial = False
    if solo and difficulty is not None:
        if legacy is not None or not 1 <= difficulty <= 8:
            raise ValueError("use --ai-fix-difficulty 1 to 8 on its own")
        if mods or lineup or theirs:
            raise ValueError("--solo-seats with --ai-fix-difficulty sets the engine seats directly. "
                             "Omit --ai-fix-lineup, --rival-mods and --rival-cheat-level")
        seats = engine_seats(solo, majors)
        theirs = {str(seat): difficulty - 4 for seat in seats}
        item["HandicapExact"] = True
        partial = len(seats) < majors - 1
    elif difficulty is not None or legacy is not None:
        flag = "--ai-fix-difficulty" if difficulty is not None else "--ai-fix-bonuses"
        if OWN_MOD not in mods or theirs:
            raise ValueError(f"{flag} needs --rival-mods {OWN_MOD} and no --rival-cheat-level")
        if majors < 2:
            raise ValueError(f"{flag} needs a computer opponent")
        if difficulty is not None:
            if legacy is not None or not 1 <= difficulty <= 8:
                raise ValueError("use --ai-fix-difficulty 1 to 8 on its own")
            picked = {str(seat): difficulty - 4 for seat in range(1, majors)}
        else:
            # The original flag still checks that the requested level is a raise.
            picked = rival_levels([legacy], args.difficulty, majors)
        # New games use the visible exact keys for 1 to 8. A save records
        # its own key, including the old raises on the same four levels.
        if max(picked.values()) <= 4:
            item["AiFixExactDifficulty"] = True
        if lineup:
            item["AiFixLineup"] = lineup
        if lineup == "split":
            # Single Player has one person followed by computer opponents.
            if majors < 3:
                raise ValueError("--ai-fix-lineup split needs at least two computer opponents")
            picked = {seat: level for seat, level in picked.items() if int(seat) % 2}
            partial = True
        item["AiFixBonuses"] = picked

    # Only the exact package moves the stock opening to the script. Every
    # ordinary computer must get back its own effects, including on Prince.
    base = stock_level(args.difficulty)
    if partial and (item.get("HandicapExact") or item.get("AiFixExactDifficulty")):
        selected = item.get("AiFixBonuses") or theirs
        if base is not None:
            item["AiFixStockBonuses"] = {str(s): base for s in range(1, majors) if str(s) not in selected}

    choice = getattr(args, "cheat_level", None)
    own_difficulty = getattr(args, "civvis_difficulty", None)
    if own_difficulty is not None:
        if choice is not None or not 1 <= own_difficulty <= 8:
            raise ValueError("use --civvis-difficulty 1 to 8 on its own")
        ours = own_difficulty - 4
    else:
        opponents = {**theirs, **item.get("AiFixBonuses", {}), **item.get("AiFixStockBonuses", {})}
        ours = seat_level(choice, args.difficulty, mods, opponents.values())
        if choice == MATCH and ours is None:
            # Matching a lower AI removes the help Civ VI gives a person.
            # A split table can still have e.g. Warlord Firaxis opponents
            # alongside Settler CIVVIS opponents. Neither has a stock grant.
            low = list(opponents.values())
            if (not low or partial) and args.difficulty in LOW_DIFFICULTIES:
                low.append(LOW_DIFFICULTIES.index(args.difficulty) - 3)
            ours = max(low, default=None)
        if choice == MATCH and ours is not None and ours <= 4:
            own_difficulty = ours + 4
    if ours is None and not theirs:
        return item
    return {**item, "HandicapSinglePlayer": True,
            **({"HandicapHumanDifficulty": own_difficulty} if own_difficulty is not None else {}),
            # A loaded save has the bonuses it was started with, and is given no others.
            "HotseatAgentCheatNewGame": not getattr(args, "load_save", None),
            "HotseatAgentCheatLevels": {} if ours is None else {"0": ours},
            **({"HotseatFiraxisCheatLevels": theirs} if theirs else {}),
            # Zero means Prince already paid a step. Below Prince the script
            # must see the actual row before granting the entire package.
            **({"HotseatFiraxisBaseLevel": base} if theirs and base is not None else {})}


def asked(settings: dict) -> dict[int, int]:
    """The level each seat was to be given, by seat, from the mod's settings."""
    levels = dict(settings.get("AiFixBonuses") or {})
    if settings.get("HandicapSinglePlayer"):
        levels.update({**(settings.get("HotseatFiraxisCheatLevels") or {}),
                       **(settings.get("HotseatAgentCheatLevels") or {})})
    return {int(seat): int(level) for seat, level in sorted(levels.items(), key=lambda row: int(row[0]))}


def label(levels: dict[int, int], *, picked: bool = False) -> str:
    """Who plays with what, in the words of a player's name."""
    said = [f"our seat with the AI bonuses of {PICKER_NAMES[levels[0] + 3]}"] if 0 in levels else []
    by_level: dict[int, list[int]] = {}
    for seat, level in levels.items():
        if seat:
            by_level.setdefault(level, []).append(seat)
    action = "set to" if picked else "raised to"
    said += [f"computer player{'s' if len(seats) > 1 else ''} {', '.join(map(str, seats))} {action} {PICKER_NAMES[level + 3]}"
             for level, seats in sorted(by_level.items())]
    return "; ".join(said)


def marker(settings: dict) -> dict | None:
    """What a game with bonuses is, for every record it stays out of; `None` without."""
    levels = asked(settings)
    if not levels:
        return None
    exact = settings.get("HandicapExact") or settings.get("AiFixExactDifficulty", False)
    return {"kind": KIND, "label": label(levels, picked=exact),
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


def _reported_level(level: object) -> str:
    if type(level) in (int, float) and -3 <= level <= TOP and int(level) == level:
        return PICKER_NAMES[int(level) + 3]
    return str(level)


def said(event: dict) -> str:
    """One `seat_bonus` event (what the mod's script did for a seat) as a line."""
    seat, status = event.get("seat"), event.get("status")
    if seat == -1:
        return ("the bonus script is running in the game" if status == "loaded"
                else f"⚠ the bonus script is not running: {event.get('why')}")
    who = "our seat" if seat == 0 else f"computer player {seat}"
    named = _reported_level(event.get("level"))
    if status == "kept":
        return (f"⚠ {who}: kept {_reported_level(event.get('saved'))} from the save, "
                f"requested {_reported_level(event.get('requested'))}")
    if status == "applied":
        past = f", past its own level {event['base']}" if event.get("base") is not None else ""
        return f"{who}: AI bonuses of {named} given ({event.get('attachments')} effects{past})"
    if status == "warriors":
        return f"{who}: {event.get('added')} extra Warriors placed, {event.get('pending')} to come"
    if status == "city_units":
        return (f"{who}: city {event.get('city')} brought {event.get('settlers')} extra Settler, "
                f"{event.get('builders')} extra Builder")
    if status == "city_pending":
        return (f"{who}: city {event.get('city')} is waiting for room "
                f"({event.get('settlers')} Settler, {event.get('builders')} Builder)")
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


def _package(base: int | None) -> str:
    return "the full package" if base is None else f"an increase from Lv {base + 4}"


def _effect_counts(settings: dict, level: int) -> tuple[int, ...]:
    """Seven core effects. Only Standard keeps the two starting boosts."""
    if level < 0:
        return (0,)
    rules = settings.get("RuleSet")
    if not set(settings.get("RivalMods") or ()) - {OWN_MOD}:
        if rules == "RULESET_STANDARD":
            return (9,)
        if rules in ("RULESET_EXPANSION_1", "RULESET_EXPANSION_2"):
            return (7,)
    # Older settings may lack the ruleset. Other mods can change TraitModifiers.
    return (7, 8, 9)


def _city_units(base: int, level: int, city: int) -> tuple[int, int]:
    """Extra Settler, extra Builder due here after the game's own supply."""
    return (int(base // 2 < city <= level // 2),
            int((base + 1) // 2 < city <= (level + 1) // 2))


def readback(events, settings: dict, *, founded: int | None = None) -> dict | None:
    """What was asked for and what the game took, for the summary."""
    levels = asked(settings)
    if not levels:
        return None
    # Stock seats in a split game also report the restored Firaxis start.
    stock = settings.get("AiFixStockBonuses") or {}
    levels.update({int(seat): int(level) for seat, level in stock.items()})
    firaxis = dict(stock)
    given: dict[str, int] = {}
    problems = []
    # Placement retries can clear a shortage on a later turn.
    warriors = {}
    placed = {}
    grants = {}
    waiting = {}
    bases = {}
    # An exact picker replaces the start for every computer, including
    # restored Firaxis seats. An increase keeps the game's own start.
    exact = settings.get("HandicapExact") or settings.get("AiFixExactDifficulty")
    stock_base = None if exact else stock_level(settings.get("Difficulty", ""))
    for event in events:
        if event.get("status") in ("applied", "carried") and event.get("level") is not None:
            seat, level = event["seat"], int(event["level"])
            if str(seat) in given and given[str(seat)] != level:
                problems.append(f"conflicting bonus levels for seat {seat}")
            given[str(seat)] = level
            # On older saves the script only reported a number. When the
            # script names the package, check it even if the levels match.
            if exact and seat and "stock" in event:
                key = str(seat)
                if event["stock"] is not (key in stock):
                    role = "Firaxis" if event["stock"] else "CIVVIS"
                    problems.append(f"seat {seat} received the {role} package in a different lineup")
                if event["stock"]:
                    firaxis[key] = level
                else:
                    firaxis.pop(key, None)
            if event["status"] == "applied":
                if seat in bases:
                    problems.append(f"duplicate effects for seat {seat}")
                # Do not let a wrong base also set the expected unit count.
                # Zero means an increase over Prince. None means the whole package.
                reported = int(event["base"]) if event.get("base") is not None else None
                base = stock_base if seat else None
                if "Difficulty" not in settings:
                    base = reported
                if reported != base:
                    problems.append(f"seat {seat} got {_package(reported)}, expected {_package(base)}")
                bases[seat] = base or 0
                # Earlier logs may only report the saved level.
                count = event.get("attachments")
                allowed = _effect_counts(settings, level)
                if count is not None and count not in allowed:
                    expected = " or ".join(map(str, allowed))
                    problems.append(f"seat {seat} reported {count} effects at Lv {level + 4}, expected {expected}")
        elif event.get("status") == "kept":
            # The saved package still governs units delivered on this turn.
            problems.append(said(event))
            saved = event.get("saved")
            if isinstance(saved, int) and not isinstance(saved, bool) and -3 <= saved <= TOP:
                given[str(event["seat"])] = saved
        elif event.get("status") == "city_pending":
            waiting[event["seat"], event["city"]] = event
        elif event.get("status") == "city_units":
            key = (event["seat"], event["city"])
            waiting.pop(key, None)
            if key in grants:
                problems.append(f"duplicate grant for seat {key[0]}, city {key[1]}")
            grants[key] = (event.get("settlers"), event.get("builders"))
        elif event.get("status") == "warriors":
            seat = event["seat"]
            warriors[seat] = event
            added = int(event["added"])
            if added < 0:
                problems.append(f"negative Warrior count for seat {seat}")
            placed[seat] = placed.get(seat, 0) + added
        elif event.get("status") != "loaded":
            problems.append(said(event))
    problems.extend(said(event) for event in warriors.values() if event.get("pending"))
    problems.extend(said(event) for event in waiting.values())
    # We see our own foundations directly. For an opponent a later grant
    # proves it also founded the preceding cities, even across retries.
    observed = {}
    for seat, city in grants:
        observed[seat] = max(observed.get(seat, 0), city)
    for seat in sorted((set(placed) | set(observed)) - levels.keys()):
        problems.append(f"unexpected bonus units for seat {seat}")
    if founded is not None:
        observed[0] = founded
    # A save can carry both completed grants and unfinished placement.
    # Check new receipts against the same package. Earlier grants and
    # cities already lost may be missing from the current log.
    unit_levels = {seat: given.get(str(seat), level) if seat not in bases else level
                   for seat, level in levels.items()}
    unit_bases = {seat: bases.get(seat, (stock_base or 0) if seat else 0) for seat in levels}
    for seat, base in unit_bases.items():
        fresh = seat in bases
        level = unit_levels[seat]
        expected = max(level - base, 0)
        count = placed.get(seat, 0)
        if count > expected or (fresh and count != expected):
            limit = str(expected) if fresh else f"at most {expected}"
            problems.append(f"seat {seat} got {count} extra Warriors, expected {limit}")
        if not fresh:
            continue
        # Only freshly applied seats owe a history of opening grants.
        for city in range(1, min(observed.get(seat, 0), (level + 1) // 2) + 1):
            if ((seat, city) not in grants and (seat, city) not in waiting
                    and any(_city_units(base, level, city))):
                problems.append(f"no unit report for seat {seat}, city {city}")
    for (seat, city), actual in grants.items():
        if seat not in unit_bases:
            continue
        due = _city_units(unit_bases[seat], unit_levels[seat], city)
        if seat == 0 and seat in bases and founded is not None and city > founded:
            problems.append(f"units reported for our city {city} after only {founded} foundations")
        if not any(due):
            problems.append(f"unexpected unit grant for seat {seat}, city {city}")
        elif actual != due:
            problems.append(f"seat {seat}, city {city} got {actual}, expected {due} (Settlers, Builders)")
    wanted = {str(seat): level for seat, level in levels.items()}
    return {"asked": wanted, "given": given, "took": given == wanted and not problems,
            **({"firaxis": firaxis} if firaxis else {}),
            **({"problems": problems[:12]} if problems else {})}
