#!/usr/bin/env python3
"""Private Firaxis 4v4 fixture with the CPL mods and a shared AI baseline.

The AI database is shared. Measure the extra CIVVIS controller on one
team over the same base as the other team. Both use bonus-free RHAI by
default. Use --stock for the game's AI on the same league mods. A control uses the
same seeds and no extra controller. These games stay outside the ladder.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import signal
import sqlite3
import sys
import xml.etree.ElementTree as ET
from contextlib import closing
from pathlib import Path

import civ6_lab as lab
from civ6_control import cpl, cpl_art, cpl_board, cpl_conduct, cpl_draft, cpl_provenance, cpl_records, cpl_remap, cpl_rhai, cpl_victory, install, rival_fair, rival_mods, rivals

TEAMS = tuple(side - 1 for side in cpl_draft.TEAMS)
SEATS = ",".join(str(i) for i, team in enumerate(TEAMS) if team == 1)
RHAI = "rhai-5-fair"
MAPS = {"lakes": "Lakes.lua", "pangaea": "Pangaea.lua", "seven_seas": "Seven_Seas.lua",
        "continents_islands": "Continents_Islands.lua", "primordial": "Primordial.lua",
        "tilted_axis": "Tilted_Axis.lua", "rich_highlands": "rich_highlands_xp2.lua",
        "rich_riverlands": "rich_riverlands.lua", "east_west": "pangaea_ultima.lua"}


# Base/Assets/Gameplay/Data/Leaders.xml:1029-1040. Prince still grants
# modifiers to computer players, including anyone handed to autoplay.
# Changing the Workshop difficulty for just the CIVVIS team is asymmetric.
STOCK = tuple("HIGH_DIFFICULTY_" + suffix for suffix in (
    "SCIENCE_SCALING", "CULTURE_SCALING", "PRODUCTION_SCALING", "GOLD_SCALING", "FAITH_SCALING",
    "COMBAT_SCALING", "UNIT_XP_SCALING", "FREE_TECH_BOOSTS", "FREE_CIVIC_BOOSTS"))
UNASSISTED = f"""
DELETE FROM TraitModifiers WHERE TraitType = 'TRAIT_LEADER_MAJOR_CIV'
AND ModifierId IN ({", ".join(repr(value) for value in STOCK)});
INSERT INTO GlobalParameters (Name, Value) VALUES ('CIVVIS_CPL_UNASSISTED', '1');
""" + cpl_conduct.block_missions(rival_fair.NEVER)


def choose(start, selected=None, path=None, seed=None, history=None):
    """Choose the practice draft before looking at either board."""
    if selected:
        if path or seed is not None or history:
            raise ValueError("a manual map probe does not use a draft")
        return selected, None
    bans = cpl_draft.rotation(json.loads(history.read_text())) if history else None
    if path:
        draft = cpl_draft.validate(json.loads(path.read_text()), expected=bans)
    else:
        draft = cpl_draft.generate(start if seed is None else seed, bans)
    return draft["map"], draft


# Without RHAI there is no copy of its fair overlay to supply the
# empty set that blocks emergency missions. The database check still
# verifies the two opposite requirements and all mission triggers.
EMPTY_SET = f"""
INSERT INTO RequirementSets (RequirementSetId, RequirementSetType)
VALUES ('{rival_fair.NEVER}', 'REQUIREMENTSET_TEST_ALL');
INSERT INTO RequirementSetRequirements (RequirementSetId, RequirementId)
VALUES ('{rival_fair.NEVER}', 'REQUIRES_PLAYER_IS_HUMAN'), ('{rival_fair.NEVER}', 'REQUIRES_PLAYER_IS_AI');
"""


def setup(start: str, selected: str, preset: dict, draft=None, *, stock=False) -> dict:
    game, terrain = preset["Game"], preset["Map"]
    # Apply the event settings after the MPH preset. A private fixture cannot
    # claim to be an official game. There is no interactive draft or cast.
    # BBG 7.5.1 uses the configuration ID in its lobby but reads the parameter ID
    # in the gameplay manifest. Verify the resolved rules in database().
    values = dict(MPH_PRESET=cpl.PRESETS["premier"], MPH_OFFICIAL_GAME=False, PRIVATE_GAME=True,
                  KICK_VOTE=False, CITY_STATE_COUNT=12, NO_TEAMS=False, GAME_ALLIES_SHARE_VISIBILITY=True,
                  GAME_NO_GOODY_HUTS=False, GAME_NO_BARBARIANS=True, GAME_REALISM=int(game["GAME_REALISM"]),
                  NO_DUPLICATE_LEADERS=False, NO_DUPLICATE_CIVILIZATIONS=False,
                  CPL_SMARTTIMER=int(game["CPL_SMARTTIMER"]), CPL_SYNCTURN=False, CPL_NO_PINS=False,
                  VICTORY_TRADITIONAL_DOMINATION=False, NO_TRADING_CITIES=True,
                  NO_TRADING_GOLD=False, NO_TRADING_STRATEGICS=False, NO_TRADING_FAVOR=False,
                  NO_TRADING_CAPTIVES=False, ALLIANCE_MILITARY=True, ALLIANCE_ECONOMIC=True,
                  ALLIANCE_CULTURAL=True, ALLIANCE_RELIGIOUS=True, ALLIANCE_RESEARCH=True, CPL_BAN_FORMAT=0,
                  EXCLUDE_NATURAL_WONDERS=game["EXCLUDE_NATURAL_WONDERS"],
                  BARBS_SETTING=int(game["BARBS_SETTING"]), BBGVictorySpeedSlider=5, VictoryMasterSlider=5,
                  BBCC_SETTING=int(game["BBCC_SETTING"]), BBCC_SETTING_YIELD=int(game["BBCC_SETTING_YIELD"]),
                  SettlersConfig=-1, RH_AI_CONFIG_MP_COMPAT=2, CIVVIS_BONUSES="difficulty")
    values.update({v: True for v in lab.civ6_play.VICTORY_TYPES})
    values.update({mode: False for mode in lab.civ6_play.GAME_MODES})
    maps = dict(start=1, BBMBreakClumps=True, BBMBreakDesert=False, BBMLuxExp1=False,
                BBMMaxFloodplainsSize=8, BBMMinAttempts=5, BBMMinDistance=0, BBSNatural=1,
                BBM_Team_Spawn=int(selected == "east_west"), BBMExtraHills=False, BBMWraparound=0,
                temperature=2, rainfall=2, sea_level=2)
    maps.update({key: int(value) for key, value in terrain.items() if key != "MAP_SIZE"})
    seeds = lab.job(1, f"+{start} -").setup
    if draft is not None:
        if cpl_draft.validate(draft)["map"] != selected:
            raise ValueError("the selected map differs from the draft")
        seeds["DraftLeaders"] = draft["seats"]
    return dict(seeds, PracticeMap=selected, Difficulty="DIFFICULTY_PRINCE", RuleSet="RULESET_EXPANSION_2",
                GameSpeed="GAMESPEED_ONLINE", StartEra="ERA_ANCIENT", MapSize=terrain["MAP_SIZE"],
                MapScript=MAPS[selected], Teams=TEAMS, MajorPlayers=8, Leader=None,
                RivalMods=[] if stock else [RHAI], GameValues=values, MapValues=maps)


def observer(control: Path, settings: dict, *, runner: str | None = None) -> None:
    rules = (EMPTY_SET if settings["RivalMods"] == [] else "") + UNASSISTED
    rules += (cpl_records.IMMEDIATE_GOLD if settings.get("ImmediateGold") else "")
    if settings.get("DomesticAmani"):
        rules += cpl_records.DOMESTIC_AMANI
    shared = settings.get("RhaiBalance")
    if shared != (cpl_rhai.PROFILE if settings["RivalMods"] == [RHAI] else None):
        raise ValueError("unknown Premier RHAI rule profile")
    if shared:
        rules += cpl_rhai.sql()
    install._bench_database(control, "InGameActions", "CivvisCplUnassisted", rival_fair.LOAD_ORDER + 1, rules)
    watch = dict(runner=runner or cpl_provenance.fingerprint(), shared=bool(shared),
                 stock=list(STOCK), game=sorted(settings["GameValues"]), map=sorted(settings["MapValues"]),
                 mods=[r.mod_id for r in cpl.RELEASES] + [rival_mods.REGISTRY[RHAI].mod_id, rivals.TRIAL_ID],
                 count=len(TEAMS), marker=rival_fair.MARK, cities=cpl_remap.cities(settings["PracticeMap"]))
    (control / "CplMatch.xml").write_text("<Context>\n</Context>\n")
    script = Path(__file__).with_name("civ6_control") / "cpl_match.lua"
    review = script.with_name("cpl_remap.lua").read_text()
    review += "\n" + script.with_name("cpl_conduct.lua").read_text()
    review += "\n" + script.with_name("cpl_board.lua").read_text()
    review += "\n" + script.with_name("cpl_worked.lua").read_text()
    (control / "CplMatch.lua").write_text("local config = " + install.lua_value(watch) + "\n" + review + "\n"
                                         + script.read_text())
    path = control / "CivvisControl.modinfo"
    manifest = path.read_text()
    xml = ('<AddUserInterfaces id="CivvisCplLab"><Properties><Context>InGame</Context></Properties>'
           '<File>CplMatch.xml</File></AddUserInterfaces>')
    manifest = manifest.replace("</InGameActions>", xml + "</InGameActions>")
    path.write_text(manifest.replace("</Files>", "<File>CplMatch.xml</File><File>CplMatch.lua</File></Files>"))


def value_text(value) -> str:
    if isinstance(value, list):
        return ",".join(sorted(map(str, value)))
    return str(value).lower() if isinstance(value, bool) else str(value)


def observed(text: str) -> tuple[dict, list, list]:
    """Read only records from our observer. Do not combine two game starts."""
    settings, overlap, errors = {}, [], []
    for line in text.splitlines():
        if line.startswith("CIVVISCPL "):
            key, sep, value = line[10:].partition("=")
            if not sep or key in settings:
                errors.append(f"bad or repeated observation {key}")
            settings[key] = value
        elif line.startswith("CPLACTIVE "):
            fields = line.split()
            if len(fields) == 4 and fields[1].isdigit() and int(fields[1]) > 1:
                active = fields[3].split(",")
                if all(x.isdigit() and int(x) < len(TEAMS) for x in active):
                    overlap.append(len({TEAMS[int(slot)] for slot in active}) > 1)
    return settings, overlap, errors


def validate_settings(request: dict, actual: dict, control: bool) -> list[str]:
    if request.get("RivalMods") not in ([], [RHAI]):
        return ["unknown AI baseline"]
    rhai = request["RivalMods"] == [RHAI]
    expected = {"complete": "yes", "opening_turn": 1, "rhai_fair": int(rhai),
                "unassisted": 1, "stock_modifiers": 0, "territorial": False,
                "seed": request["MapSeed"], "sync_seed": request["GameSeed"],
                "bbm": True, "placement": True,
                "active." + rival_mods.REGISTRY[RHAI].mod_id: rhai, "active." + rivals.TRIAL_ID: not control}
    if request.get("CaptureGrid"):
        expected["grid"] = "v1"
    if "RhaiBalance" in request or "rhai_balance" in actual:
        if not rhai or request.get("RhaiBalance") != cpl_rhai.PROFILE:
            return ["unexpected Premier RHAI balance profile"]
        expected.update(rhai_balance=cpl_rhai.PROFILE, min_war_turns=10, fuel_penalty=20)
    if "DomesticAmani" in request or "amani_city_states" in actual:
        expected["amani_city_states"] = int(not request.get("DomesticAmani"))

    expected.update({"active." + mod.mod_id: True for mod in cpl.RELEASES})
    for section in ("Game", "Map"):
        expected.update({section.lower() + "." + k: v for k, v in request[section + "Values"].items()})
    for slot, team in enumerate(TEAMS):
        expected[f"team.{slot}"] = team
        if "DraftLeaders" in request:
            expected[f"leader.{slot}"] = request["DraftLeaders"][slot]
        expected[f"difficulty.{slot}"] = request["Difficulty"]
        expected[f"cheat.{slot}"] = 0
    errors = [f"{key} = {actual.get(key, 'absent')}, expected {value_text(want)}"
              for key, want in expected.items() if actual.get(key) != value_text(want)]
    errors.extend(cpl_records.board(request, actual))
    for key, lookup in (("phase", "simultaneous"), ("limit", "speed_limit")):
        if not re.fullmatch(r"-?\d+", actual.get(lookup, "")) or actual.get(key) != actual.get(lookup):
            errors.append(f"{key} does not match {lookup}")
    return errors


def check_start(actual: dict) -> list[str]:
    errors = []
    if not re.fullmatch(r"\d+x\d+/\d+", actual.get("board", "")):
        errors.append("missing board fingerprint")
    minors = actual.get("minors", "").split(",")
    if (len(minors) != 12 or len({x.partition("@")[0] for x in minors}) != 12
            or any(not re.fullmatch(r"CIVILIZATION_[\w]+@\d+:\d+", x) for x in minors)):
        errors.append("missing city-state starts")
    seen = set()
    for slot in range(len(TEAMS)):
        if actual.get(f"expansion.{slot}") in (None, "", "missing"):
            errors.append(f"missing expansion check for slot {slot}")
        start = actual.get(f"start.{slot}", "")
        if not re.fullmatch(r"\d+,\d+", start) or start in seen:
            errors.append(f"bad starting position for slot {slot}")
        seen.add(start)
        if not actual.get(f"leader.{slot}", "").startswith("LEADER_"):
            errors.append(f"no leader for slot {slot}")
    if len({actual.get(f"leader.{slot}") for slot in range(len(TEAMS))}) != len(TEAMS):
        errors.append("duplicate opening leader")
    return errors


def check_seats(request: dict, actual: dict, events: list[dict], control: bool, build: str) -> list[str]:
    seats = [row for row in events if row.get("kind") == "seat"]
    plays = [row for row in events if row.get("kind") == "autoplay"]
    if len(seats) != 1 or len(plays) != 1:
        return ["expected one initial seat and one autoplay handover"]
    seat, play = seats[0], plays[0]
    want = dict(players=len(TEAMS), city_states=12, max_turns=250, modes=[],
                victories={x.removeprefix("VICTORY_").lower(): True for x in lab.civ6_play.VICTORY_TYPES},
                difficulty=request["Difficulty"], map=request["MapScript"], ruleset=request["RuleSet"],
                game_seed=request["GameSeed"], map_seed=request["MapSeed"], size=request["MapSize"],
                speed=request["GameSpeed"], start_era=request["StartEra"])
    errors = [f"seat.{key} = {seat.get(key)!r}, expected {value!r}" for key, value in want.items()
              if seat.get(key) != value]
    rivals_here = [rival_mods.REGISTRY[RHAI].mod_id] if request.get("RivalMods") == [RHAI] else []
    if not control:
        rivals_here.append(rivals.TRIAL_ID)
    # A missing readback cannot establish a clean stock control.
    actual_mods = seat.get("rival_mods")
    if not isinstance(actual_mods, list) or sorted(actual_mods) != sorted(rivals_here):
        errors.append("unexpected rival mods")
    if play.get("started") is not True or play.get("observe") != -1:
        errors.append("no hands-off autoplay")
    if control:
        if play.get("ai_fix_trial") or play.get("ai_fix_build") or play.get("ai_fix_seats"):
            errors.append("control has a CIVVIS controller")
    elif any(play.get(k) != v for k, v in dict(ai_fix_trial=True, ai_fix_lineup="mixed",
                                               ai_fix_seats=SEATS, ai_fix_build=build).items()):
        errors.append("wrong CIVVIS build, seats or lineup")
    made = set()
    if not any(row.get("kind") == "turn" and row.get("turn") == 2 for row in events):
        errors.append("no post-handover opening turn")
    for row in events:
        if row.get("kind") != "turn":
            continue
        players = row.get("majors") or []
        if row.get("turn") == 2 and {m.get("player") for m in players} != set(range(len(TEAMS))):
            errors.append("missing opening players")
        for player in players:
            slot = player.get("player")
            if slot not in range(len(TEAMS)):
                errors.append("unexpected major player")
                continue
            if player.get("team") != TEAMS[slot] or player.get("leader") != actual.get(f"leader.{slot}"):
                errors.append(f"wrong team or leader in slot {slot}")
            if player.get("fix") or player.get("fix_job"):
                if control or TEAMS[slot] != 1:
                    errors.append(f"unexpected controller in slot {slot}")
                elif player.get("fix") and player.get("fix_job") and row.get("turn", 999) <= 5:
                    made.add(slot)
    if not control and made != {i for i, team in enumerate(TEAMS) if team}:
        errors.append("missing CIVVIS plans during the opening")
    return sorted(set(errors))


def technical_flags(settings: dict, report: str = "") -> list[str]:
    """Season 6 technical remap grounds that can be measured at spawn."""
    flags = []
    spacing = settings.get("spacing", "")
    if not spacing.isdigit() or int(spacing) < 10:
        flags.append("major starting distance below 10 or unknown")
    for slot in range(len(TEAMS)):
        minor = settings.get(f"minor.{slot}", "")
        if not minor.isdigit() or not 6 < int(minor) < 1000:
            flags.append(f"slot {slot} within six tiles of a city-state or unknown distance")
        if settings.get(f"rings.{slot}") != "true":
            flags.append(f"check map edge in slot {slot}")
        if not cpl_conduct.full_housing(settings, slot, report):
            flags.append(f"check starting housing in slot {slot}")
    for team in (0, 1):
        continents = {settings.get(f"continent.{i}") for i, side in enumerate(TEAMS) if side == team}
        if None in continents or "missing" in continents or len(continents) == 1:
            flags.append(f"check team {team + 1} continent distribution")
    return flags


def audit(directory: Path, request: dict, control: bool, build: str, ending: str, until: int) -> dict:
    def log(name: str) -> str:
        path = directory / name
        return path.read_text(errors="replace") if path.is_file() else ""

    report = log("Automation.log")
    actual, overlap, errors = observed(report)
    events = []
    for line in log("events.jsonl").splitlines():
        try:
            event = json.loads(line)
            if isinstance(event, dict):
                events.append(event)
            else:
                errors.append("unexpected event")
        except ValueError:
            errors.append("incomplete event")
    if not overlap:
        errors.append("no post-handover turn activation samples")
    if not actual:
        errors.append("no game settings observed")
    else:
        errors += validate_settings(request, actual, control)
        errors += check_start(actual)
    errors += check_seats(request, actual, events, control, build)
    if not (db_log := log("Database.log")).strip():
        errors.append("no database log")
    elif re.search(r"\[(?:Gameplay|Configuration)\]\s+ERROR", db_log, re.I):
        errors.append("database error")
    turns = [r.get("turn") for r in events if r.get("kind") == "turn" and isinstance(r.get("turn"), int)]
    last = max(turns, default=0)
    wins = [r for r in events if r.get("kind") == "victory"]
    complete = ending.startswith("won on turn ") and len(wins) == 1
    if complete:
        win = wins[0]
        if win.get("team") not in TEAMS or win.get("victory_type") not in lab.civ6_play.VICTORY_TYPES:
            errors.append("unrecognized victory")
        if not isinstance(win.get("turn"), int) or not 1 <= win["turn"] <= until + 1:
            errors.append("bad victory turn")
    elif wins or until == 250 or not ending.startswith("turn ") or last < max(2, until - 1):
        errors.append(f"game did not reach a verified outcome ({ending})")
    remap = technical_flags(actual, report) if actual else []
    reached = max(last, wins[0]["turn"]) if complete and not errors else last
    remap.extend(cpl_remap.flags(actual, report, request["PracticeMap"], reached))
    result = {"format": "private-premier-practice" if "DraftLeaders" in request else "private-map-probe",
              "rulebook": "CPL Premier League season 6, 2026-10-02",
              "side": "control" if control else "civvis",
              "build": build if not control else None, "requested": request, "observed": actual,
              "ending": ending, "last_turn": last, "errors": sorted(set(errors)),
              "technical_review": remap, "phase_samples": len(overlap),
              "opposing_teams_active_together": any(overlap) if overlap else None,
              "outcome": None}
    if reached >= 11 and not remap and not errors:
        # Fixed policy for both teams, set before launch. No human or MPH vote is inferred.
        decision = dict(roll=str(request["MapSeed"]), kind="vote", turn=10, votes=[False] * len(TEAMS))
        result["practice_vote"] = dict(policy="all_no", decision=decision, state=cpl_remap.replay([decision]))
    if complete and not errors and not remap:
        result["outcome"] = dict(team=win["team"], victory=win["victory_type"], turn=win["turn"])
    return result


def database(path: Path, *, immediate_gold: bool = False, stock: bool = False,
             domestic_amani: bool = False, require_balance: bool = False) -> dict:
    """Read the host's resolved gameplay rules, after every mod's SQL has run."""
    with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
        def column(query: str) -> set:
            return {row[0] for row in db.execute(query)}

        markers = dict(db.execute(
            "SELECT Name,Value FROM GlobalParameters WHERE Name IN (?,?)", (rival_fair.MARK, "CIVVIS_CPL_UNASSISTED")))
        wanted = {"CIVVIS_CPL_UNASSISTED"} if stock else {"CIVVIS_CPL_UNASSISTED", rival_fair.MARK}
        if set(markers) != wanted or any(str(v) != "1" for v in markers.values()):
            raise ValueError("unassisted gameplay markers missing")
        if column("SELECT ModifierId FROM TraitModifiers WHERE TraitType='TRAIT_LEADER_MAJOR_CIV'") & set(STOCK):
            raise ValueError("stock difficulty effects enabled")
        # Mission exclusions and fair RHAI use a set no player can satisfy.
        conditions = set(db.execute("""
            SELECT RequirementType, Inverse FROM Requirements
            JOIN RequirementSetRequirements USING(RequirementId)
            JOIN RequirementSets USING(RequirementSetId)
            WHERE RequirementSetId=? AND RequirementSetType='REQUIREMENTSET_TEST_ALL'
        """, (rival_fair.NEVER,)))
        if conditions != {("REQUIREMENT_PLAYER_IS_HUMAN", 0), ("REQUIREMENT_PLAYER_IS_HUMAN", 1)}:
            raise ValueError("the empty player set is ineffective")
        listed = set(rival_fair.bonuses(rival_mods.REGISTRY[RHAI].base))
        rules = dict(db.execute("SELECT ModifierId,SubjectRequirementSetId FROM Modifiers"))
        active = listed.intersection(rules)
        if stock and active:
            raise ValueError("RHAI effects present in the stock game")
        if not stock and (not active or any(rules[m] != rival_fair.NEVER for m in active)):
            raise ValueError("RHAI difficulty effects enabled or missing")
        starts = column("SELECT COALESCE(MinDifficulty, '') FROM MajorStartingUnits "
                        "WHERE AiOnly=1 AND Era='ERA_ANCIENT'")
        if starts - {"DIFFICULTY_KING", "DIFFICULTY_EMPEROR", "DIFFICULTY_IMMORTAL", "DIFFICULTY_DEITY"}:
            raise ValueError("AI-only opening units on Prince")
        wonders = column("SELECT FeatureType FROM Features WHERE NaturalWonder=1")
        excluded = {"FEATURE_BERMUDA_TRIANGLE", "FEATURE_MATTERHORN", "FEATURE_NAMIB"}
        if not excluded.issubset(wonders) or len(wonders - excluded) != 51:
            raise ValueError("wrong Premier League natural wonder pool")
        cutoff = dict(db.execute("SELECT YieldType,Amount FROM Hill_CutOffYieldValues"))
        if cutoff != {"YIELD_FOOD": 2, "YIELD_PRODUCTION": 2, "YIELD_SCIENCE": 0,
                      "YIELD_CULTURE": 0, "YIELD_FAITH": 0, "YIELD_GOLD": 0}:
            raise ValueError("wrong BBG city yield thresholds")
        extras = column("SELECT ResourceType FROM Resources WHERE ResourceType GLOB 'RESOURCE_P0K_*'"
                        " OR ResourceType='RESOURCE_CVS_POMEGRANATES'")
        # BBG Expanded 2.1, CIVITASResources/Core/p0k_Resources.sql:8-14.
        # Figs are commented out. An unrelated sixth luxury is not a match.
        if extras != {"RESOURCE_CVS_POMEGRANATES", "RESOURCE_P0K_PENGUINS", "RESOURCE_P0K_MAPLE",
                      "RESOURCE_P0K_PAPYRUS", "RESOURCE_P0K_OPAL", "RESOURCE_P0K_PLUMS"}:
            if "LEADER_JULIUS_CAESAR" not in column("SELECT LeaderType FROM CivilizationLeaders"):
                raise ValueError("BBG Expanded resources missing. Its required Julius Caesar DLC is absent "
                                 "from this game, even if the launcher found the files.")
            raise ValueError("wrong BBG Expanded resource definitions")
        shared = {}
        if require_balance or db.execute("SELECT 1 FROM GlobalParameters WHERE Name=?", (cpl_rhai.MARK,)).fetchone():
            if stock:
                raise ValueError("RHAI rules present in a stock match")
            shared["rhai_balance"] = cpl_rhai.check(db)
        return dict(victories=cpl_victory.check(db), **shared,
                    **cpl_records.amani_policy(db, domestic_amani),
                    gold_policy=cpl_records.gold_policy(db, immediate_gold),
                    congress=cpl_conduct.check_missions(db, rival_fair.NEVER),
                    stock_disabled=True, eligible_wonders=len(wonders - excluded), roster=cpl_draft.verify_roster(db),
                    base_ai="stock" if stock else RHAI, rhai_disabled=len(active),
                    rhai_absent=[] if stock else sorted(listed - active),
                    expanded_luxuries=sorted(extras), capital_thresholds=cutoff)


def headless_expansion(mods: Path, *, owl=False) -> dict:
    """Avoid a Mac renderer crash in an offscreen lab. Keep all gameplay actions."""
    info = mods / "BetterBalancedGameExpanded/BBGExpanded.modinfo"
    tree = ET.parse(info)
    counts = {}
    ingame = []
    for tag in ("FrontEndActions", "InGameActions"):
        actions = tree.find(tag)
        if actions is None:
            raise ValueError(f"missing {tag} in BBG Expanded")
        art = actions.findall("UpdateArt")
        counts[tag] = len(art)
        if tag == "InGameActions":
            ingame = art
        for action in art:
            actions.remove(action)
    if counts != {"FrontEndActions": 16, "InGameActions": 20}:
        raise ValueError("unexpected BBG Expanded art manifest")
    if owl:
        cpl_art.register(info.parent, tree, ingame)
        counts["InGameActions"] -= 1
    tree.write(info, encoding="utf-8", xml_declaration=True)
    return counts


class Match(lab.Game):
    def __init__(self, number: int, start: str, selected: str, until: int, control: bool, draft=None, *,
                 immediate_gold=False, stock=False, domestic_amani=False):
        self.draft = draft
        self.control = control
        self.source = cpl.cache()
        # MPH supplies menu XML and matching Lua at priority 9999. Preserve
        # the pair and let the lab append its private launch handler last.
        self.menu_source = self.source / "MultiplayerHelper/ui/mainmenu.lua"
        preset = cpl.preset(self.source / "MultiplayerHelper", "premier")
        self.side = "control" if control else "civvis"
        self.out = lab.LAB / "out" / "cpl" / start / selected / self.side
        super().__init__(number, self.out, None, until, start=start, setup=setup(start, selected, preset, draft, stock=stock))
        self.setup["ImmediateGold"] = immediate_gold
        if not stock:
            self.setup["RhaiBalance"] = cpl_rhai.PROFILE
        if domestic_amani:
            self.setup["DomesticAmani"] = True
        self.setup["CaptureGrid"] = True
        self.label = f"CPL {selected} {self.side}"
        if domestic_amani:
            self.label += " (domestic Amani)"
        self.build = rivals.build_id(rivals.own_ai()) if not control else ""
        self.checked_start = False
        self.limit_s = 900 + 25 * until

    def controller_config(self):
        config = lab.game_config(self.root, None if self.control else "trial", SEATS, self.setup)
        # Otherwise the control script switches to a custom limit at handover.
        config["FiraxisSelfPlayTurns"] = config.pop("MaxTurns")
        return config

    def prepare(self):
        super().prepare()
        if lab.BROKEN_OFF.is_set():
            return
        if lab.set_options(self.root / lab.OPTIONS / "UserOptions.txt", cpl_records.SAVES):
            raise ValueError("the private game lacks autosave options")
        mods = self.root / lab.DOCUMENTS / "Mods"
        self.gameplay = self.root / lab.OPTIONS / "Cache/DebugGameplay.sqlite"
        # No previous game's database can satisfy this run's checks.
        self.gameplay.unlink(missing_ok=True)
        self.receipt = cpl.stage(self.source, mods)
        self.receipt.update(draft=self.draft, practice_vote_policy="all_no")
        self.receipt["host"] = lab.installed_version(lab.env.install_dir() / "Civ6.app")
        owl = cpl_art.OWL in self.setup.get("DraftLeaders", ())
        self.receipt["skipped_expansion_art_actions"] = headless_expansion(mods, owl=owl)
        if self.setup["RivalMods"]:
            rival = rival_mods.REGISTRY[RHAI]
            self.receipt["rhai"] = dict(id=rival.mod_id, digest=rival.digest, release=rival.release)
        rival_mods.sync(mods, self.setup["RivalMods"], trial=not self.control)
        control = mods / "CivvisControl"
        self.receipt["runner"] = cpl_provenance.fingerprint()
        observer(control, self.setup, runner=self.receipt["runner"])

    def _play(self, place):
        # Use the installed game's own offline DLC selection for this same
        # user. Keep it private to this process and out of all result files.
        context = Path.home() / lab.OPTIONS / "UserContext.bin"
        private = self.root / lab.OPTIONS / context.name
        if private.exists() or private.is_symlink():
            raise FileExistsError("use a fresh lab home")
        try:
            if context.is_file():
                fd = os.open(private, os.O_CREAT | os.O_WRONLY | os.O_EXCL, 0o600)
                with os.fdopen(fd, "wb") as target, context.open("rb") as source:
                    shutil.copyfileobj(source, target)
            return super()._play(place)
        finally:
            private.unlink(missing_ok=True)

    def launch_command(self):
        # The shared Workshop contains unrelated mods, including a second
        # CIVVIS controller and Detailed Map Tacks, which CPL disallows.
        subscribed = lab.env.macos_workshop_dir()
        if not subscribed.is_dir():
            return super().launch_command()
        profile = '(version 1)(allow default)(deny file-read* (subpath (param "ITEMS")))'
        return ["/usr/bin/sandbox-exec", "-D", f"ITEMS={subscribed.resolve()}", "-p", profile,
                *super().launch_command()]

    def result(self, turn):
        if winner := super().result(turn):
            return winner
        if not self.checked_start and turn >= 2:
            path = self.logs / "Automation.log"
            if path.is_file():
                text = path.read_text(errors="replace")
                if '"kind":"autoplay_end"' in text:
                    return "early end of autoplay"
                actual, _, errors = observed(text)
                if turn >= 3 and "complete" in actual:
                    self.checked_start = True
                    if actual.get("runner") != self.receipt["runner"]:
                        return "unverified runner"
                    if errors or validate_settings(self.setup, actual, self.control) or check_start(actual):
                        return "rejected settings"
                    if technical_flags(actual, text) or cpl_remap.flags(actual, text, self.setup["PracticeMap"], turn):
                        return "technical remap review"
            if not self.checked_start and turn >= 7:
                return "missing in-game readback"
        return None

    def collect(self):
        super().collect()
        try:
            self.receipt["database"] = database(
                self.gameplay, immediate_gold=self.setup["ImmediateGold"], stock=self.setup["RivalMods"] == [],
                domestic_amani=self.setup.get("DomesticAmani", False),
                require_balance=self.setup["RivalMods"] == [RHAI])
        except (sqlite3.Error, ValueError, OSError) as exc:
            self.receipt["database_error"] = str(exc)
        (self.out / "inputs.json").write_text(json.dumps(self.receipt, sort_keys=True, indent=2))


def compare(first: dict, other: dict) -> list[str]:
    """Equal seeds alone do not prove that BBM and the draft produced the same start."""
    errors = []
    if (first["side"], other["side"]) != ("civvis", "control"):
        errors.append("expected one intervention and one control")
    if any(run["errors"] or run["technical_review"] for run in (first, other)):
        errors.append("one or both games failed validation")
    for game in (first, other):
        database = (game.get("inputs") or {}).get("database", {})
        if database.get("victories", {}).get("profile") != "bbg_default":
            errors.append(f"unverified BBG Default victory rules for {game['side']}")
        shared = game.get("requested", {}).get("RhaiBalance")
        if shared is not None or "rhai_balance" in database or "rhai_balance" in game["observed"]:
            if (shared != cpl_rhai.PROFILE or game["requested"].get("RivalMods") != [RHAI]
                    or database.get("rhai_balance") != cpl_rhai.receipt()
                    or game["observed"].get("rhai_balance") != shared):
                errors.append(f"unverified shared rules for {game['side']}")
        domestic = game.get("requested", {}).get("DomesticAmani", False)
        if (type(domestic) is not bool or database.get("amani_policy") != ("domestic" if domestic else None)
                or (domestic and game["observed"].get("amani_city_states") != "0")):
            errors.append(f"unverified Amani policy for {game['side']}")
    for key in ("requested", "inputs", "opposing_teams_active_together"):
        if first.get(key) != other.get(key) or first.get(key) is None:
            errors.append(f"unverified pair {key}")
    if first.get("requested", {}).get("CaptureGrid"):
        if not first.get("opening") or first["opening"] != other.get("opening"):
            errors.append("unmatched opening grid")
    keys = ["board", "wonders", "minors", "seed", "sync_seed", "phase", "limit"]
    keys += [f"{part}.{i}" for i in range(len(TEAMS)) for part in ("leader", "start", "team", "expansion")]
    for key in keys:
        value = first["observed"].get(key)
        if value in (None, "missing") or value != other["observed"].get(key):
            errors.append(f"unmatched {key}")
    return errors


def run(game: Match) -> dict:
    game.out.mkdir(parents=True, exist_ok=False)
    ending = game.play()
    result = audit(game.out, game.setup, game.control, game.build, ending, game.until)
    result["inputs"] = getattr(game, "receipt", None)
    runner = (result["inputs"] or {}).get("runner")
    if not runner or runner != result["observed"].get("runner") or runner != cpl_provenance.fingerprint():
        result["errors"].append("unverified runner or scripts changed during play")
        result["outcome"] = None
    if not (result["inputs"] or {}).get("database"):
        why = (result["inputs"] or {}).get("database_error")
        result["errors"].append("unverified gameplay database" + (f" ({why})" if why else ""))
        result["outcome"] = None
    try:
        result["opening"] = cpl_board.archive(game.out, result)
        if result["opening"]["format"] != cpl_board.DEPLOYED:
            raise ValueError("no turn-one armies observed")
    except (ValueError, TypeError, KeyError, IndexError, OSError) as exc:
        result["errors"].append(f"unverified opening grid ({exc})")
        result["outcome"] = None
    result["conduct"] = cpl_conduct.summarize(game.out, result)
    saves = game.root / lab.DOCUMENTS / "Saves/Single/auto"
    try:
        result["turn_saves"] = cpl_records.preserve(saves, game.out, result["last_turn"])
        if result["turn_saves"]["missing"]:
            result["conduct"]["incomplete"].append("missing turn saves")
    except (OSError, ValueError) as error:
        result["conduct"]["incomplete"].append(f"failed to archive turn saves ({type(error).__name__})")
    (game.out / "match.json").write_text(json.dumps(result, sort_keys=True, indent=2) + "\n")
    summary = {k: v for k, v in result.items() if k not in ("requested", "observed", "inputs", "conduct")}
    print(json.dumps(dict(summary, conduct_review=bool(cpl_conduct.pending([result]))), indent=2))
    if result["errors"] or result["technical_review"]:
        raise SystemExit(1)
    return result


def paired_report(first, second):
    errors = compare(first, second)
    review = cpl_conduct.pending([first, second])
    outcomes = [first["outcome"], second["outcome"]]
    profile = {"amani_policy": "domestic"} if first.get("requested", {}).get("DomesticAmani") else {}
    return dict(**profile, errors=errors, conduct_review=review,
                outcomes=outcomes if not errors and not review and all(outcomes) else None)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("start", type=str)
    source = ap.add_mutually_exclusive_group()
    source.add_argument("--map", dest="selected", choices=MAPS, help="manual map probe with random leaders")
    source.add_argument("--draft", type=Path, help="checked draft JSON for this fixture or its remap")
    source.add_argument("--draft-seed", help="independent practice draft seed, defaults to the start name")
    ap.add_argument("--history", type=Path, help="completed private rounds for the diversity bans")
    mode = ap.add_mutually_exclusive_group()
    mode.add_argument("--control", action="store_true", help="play only the shared baseline")
    mode.add_argument("--pair", action="store_true", help="play both games and compare their actual starts")
    ap.add_argument("--stock", action="store_true",
                    help="use the stock AI with league mods and no difficulty bonuses instead of RHAI in both games")
    ap.add_argument("--immediate-gold", action="store_true",
                    help="optional simulator-style AI policy allowing lump sums only for both sides")
    ap.add_argument("--until", type=int, default=250)
    ap.add_argument("--domestic-amani", action="store_true",
                    help="separate restricted practice, Amani can only serve at home on both teams")
    ap.add_argument("--home", type=int, default=729)
    args = ap.parse_args()
    if not re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_-]{0,44}", args.start):
        ap.error("invalid start name")
    if not 3 <= args.until <= 250 or args.home < 1:
        ap.error("use a positive home and 3 to 250 turns")
    if sys.platform != "darwin":
        ap.error("the lab uses the macOS build of Civ VI")
    lab.require_notice(Path.home() / lab.OPTIONS)
    if halt := lab.gamelock.operator_halt_description():
        ap.error(halt)
    if args.home in lab.open_games().values():
        ap.error("lab home is busy")
    if not args.stock and (why := rival_mods.problem(RHAI)):
        ap.error(why)
    try:
        selected, draft = choose(args.start, args.selected, args.draft, args.draft_seed, args.history)
    except (ValueError, OSError) as exc:
        ap.error(str(exc))
    def arm(control):
        return Match(args.home, args.start, selected, args.until, control, draft,
                     immediate_gold=args.immediate_gold, stock=args.stock, domestic_amani=args.domestic_amani)

    game = arm(args.control)
    control = arm(True) if args.pair else None
    if game.out.exists() or (control and control.out.exists()):
        ap.error("this result already exists")
    home = lab.claim_home(args.home)
    if not home:
        ap.error("another session owns this home")
    signal.signal(signal.SIGTERM, lab.interrupt)
    signal.signal(signal.SIGINT, lab.interrupt)
    try:
        first = run(game)
        if control:
            second = run(control)
            pair = paired_report(first, second)
            (game.out.parent / "pair.json").write_text(json.dumps(pair, indent=2) + "\n")
            print(json.dumps(pair, indent=2))
            if pair["errors"] or (args.until == 250 and pair["conduct_review"]):
                raise SystemExit(1)
        elif args.until == 250 and cpl_conduct.pending([first]):
            raise SystemExit(1)
    finally:
        lab.leave_seat()
        home.close()


if __name__ == "__main__":
    main()
