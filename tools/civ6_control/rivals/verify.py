"""Check a subscriber folder, optional copies of real game databases and native logs."""

from __future__ import annotations

import csv
import hashlib
import itertools
import json
import re
import sqlite3
from contextlib import closing
from pathlib import Path

import civ6_env as env
from civ6_control import install

from . import BONUS_LEVELS, EXACT_LEVELS, LEGACY_RAISES, MANIFEST, MOD_ID, release
from .priorities import PRIORITIES

START_ERAS = {
    "ERA_ANCIENT": ("UNIT_WARRIOR",),
    "ERA_CLASSICAL": ("UNIT_SPEARMAN",),
    "ERA_MEDIEVAL": ("UNIT_SPEARMAN",),
    "ERA_RENAISSANCE": ("UNIT_PIKEMAN",),
    "ERA_INDUSTRIAL": ("UNIT_PIKEMAN", "UNIT_PIKE_AND_SHOT"),
    "ERA_MODERN": ("UNIT_RANGER",),
    "ERA_ATOMIC": ("UNIT_INFANTRY", "UNIT_AT_CREW"),
    "ERA_INFORMATION": ("UNIT_INFANTRY", "UNIT_AT_CREW"),
}


def _copy(path: Path) -> sqlite3.Connection:
    db = sqlite3.connect(":memory:")
    with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)) as src:
        src.backup(db)
    db.execute("PRAGMA foreign_keys=ON")
    # The shipped OnTypeInsert trigger calls an engine function missing from
    # SQLite. Use distinct test IDs. This checks the relations, not game hashes.
    ids = itertools.count(1 << 32)
    db.create_function("Make_Hash", 1, lambda _: next(ids))
    return db


def _bonus_definition(db: sqlite3.Connection, key: str) -> tuple:
    """The fixed amount must still go to the original yield, unit or boost."""
    effect = db.execute("""
        SELECT ModifierType, RunOnce, Permanent, SubjectRequirementSetId
        FROM Modifiers WHERE ModifierId=?
    """, (key,)).fetchone()
    arguments = db.execute("""
        SELECT Name, Type, Value, Extra, SecondExtra FROM ModifierArguments
        WHERE ModifierId=? AND Name<>'Amount' ORDER BY Name
    """, (key,)).fetchall()
    return effect, arguments


def _check_bonus_effects(db: sqlite3.Connection, payload: dict) -> dict:
    """Replay the SQL only when the cache has no CIVVIS bonus rows."""
    installed = db.execute("SELECT 1 FROM Modifiers WHERE ModifierId GLOB 'CIVVIS_HANDICAP_*'").fetchone()
    exact = db.execute("SELECT 1 FROM GlobalParameters WHERE Name='CIVVIS_EXACT_OPENING' AND Value='1'").fetchone()
    if not installed:
        if exact:
            raise ValueError("CIVVIS exact opening has no bonus effects")
        db.executescript(payload["CivvisBonuses.sql"])

    # Expansion1_Leaders.xml removes both free boosts in both expansions.
    # The exact opening has already detached the other stock effects from
    # major leaders. Read the ruleset from Expansion1_Districts.xml:5.
    effects = [f"{key}_SCALING" for key in ("SCIENCE", "CULTURE", "FAITH", "GOLD", "PRODUCTION",
                                          "UNIT_XP", "COMBAT")]
    if not db.execute("SELECT 1 FROM Types WHERE Type='DISTRICT_GOVERNMENT'").fetchone():
        effects.extend(("FREE_TECH_BOOSTS", "FREE_CIVIC_BOOSTS"))

    if exact:
        if any(era in START_ERAS for era, in db.execute(
                "SELECT Era FROM MajorStartingUnits WHERE AiOnly=1 AND District='DISTRICT_CITY_CENTER'")):
            raise ValueError("CIVVIS exact opening still gives stock AI starting units")
        starts = dict(db.execute("SELECT Name, Value FROM GlobalParameters WHERE Name GLOB 'CIVVIS_OPENING_*'"))
        for era, units in START_ERAS.items():
            if starts.get("CIVVIS_OPENING_" + era) not in units:
                raise ValueError(f"Missing or incorrect CIVVIS military unit for {era}")
        shared = {key for key, in db.execute(
            "SELECT ModifierId FROM TraitModifiers WHERE TraitType='TRAIT_LEADER_MAJOR_CIV'")}
        if any("HIGH_DIFFICULTY_" + suffix in shared for suffix in effects):
            raise ValueError("CIVVIS exact opening still gives stock AI effects")

    # Derive both a full package and an increase from Firaxis's own scale.
    # Prince is level zero, and already gets one step of yields and XP.
    expected = {}
    for suffix in effects:
        stock = "HIGH_DIFFICULTY_" + suffix
        scale = db.execute("""
            SELECT Type, Value, Extra FROM ModifierArguments WHERE ModifierId=? AND Name='Amount'
              AND Type IN ('LinearScaleFromDefaultHandicap', 'ARGTYPE_IDENTITY')
        """, (stock,)).fetchone()
        if not scale:
            raise ValueError(f"Missing Civ VI bonus scale for {stock}")
        kind, value, extra = scale
        offset = int(value)
        step = int(extra) if kind == "LinearScaleFromDefaultHandicap" else 0
        definition = _bonus_definition(db, stock)
        for level in range(7):
            expected[f"CIVVIS_HANDICAP_{level}_{stock}"] = (offset + (level + 1) * step, definition)
            for start in range(min(level, 5)):
                expected[f"CIVVIS_HANDICAP_RAISE_{start}_TO_{level}_{stock}"] = ((level - start) * step, definition)

    count = len(expected)
    for key, owner, kind, value, extra, second in db.execute("""
        SELECT m.ModifierId, m.OwnerRequirementSetId, a.Type, a.Value, a.Extra, a.SecondExtra
        FROM Modifiers m LEFT JOIN ModifierArguments a ON m.ModifierId=a.ModifierId AND a.Name='Amount'
        WHERE m.ModifierId GLOB 'CIVVIS_HANDICAP_*' ORDER BY m.ModifierId
    """):
        if key not in expected:
            raise ValueError(f"Unexpected CIVVIS bonus effect {key}")
        amount, definition = expected.pop(key)
        if (owner, kind, str(value), extra, second) != (None, "ARGTYPE_IDENTITY", str(amount), None, None):
            raise ValueError(f"Incorrect CIVVIS bonus effect {key}, expected a fixed amount of {amount}")
        if _bonus_definition(db, key) != definition:
            raise ValueError(f"CIVVIS bonus effect {key} changes the stock effect")
    if expected:
        raise ValueError(f"Missing CIVVIS bonus effect {min(expected)}")
    if db.execute("SELECT 1 FROM TraitModifiers WHERE ModifierId GLOB 'CIVVIS_HANDICAP_*'").fetchone():
        raise ValueError("CIVVIS seat bonuses are attached to a shared trait")
    return {"bonus_database": "found in gameplay cache" if installed else "replayed in memory",
            "bonus_effects": count, "bonus_exact_opening": bool(exact)}


def _check_cache(cache: Path, payload: dict, *, bench_setup: dict | None = None) -> dict:
    result = {}
    with closing(_copy(cache / "DebugConfiguration.sqlite")) as db:
        if not db.execute("SELECT 1 FROM Parameters WHERE ParameterId='CivvisLineup'").fetchone():
            if bench_setup:
                raise ValueError("CIVVIS test settings absent from the configuration cache")
            db.executescript(payload["CivvisSetup.sql"])
        modes = dict(db.execute("SELECT Value, Name FROM DomainValues WHERE Domain='CivvisLineups'"))
        expected = {"site": "CIVVIS - civvis.ai lineup",
                    "mixed": "CIVVIS - Mixed AI Strategies", "firaxis": "Firaxis (original AI)",
                    "split": "CIVVIS + Firaxis"}
        if set(modes) != expected.keys() | set(install.AI_FIX_LINEUPS):
            raise ValueError("CIVVIS lineups missing from the configuration database")
        if any(modes[key] != value for key, value in expected.items()) or not db.execute("""
            SELECT 1 FROM Parameters WHERE ParameterId='CivvisLineup' AND Name='Choose AI'
              AND GroupId='BasicGameOptions' AND Domain='CivvisLineups' AND ConfigurationId='CIVVIS_LINEUP'
              AND Visible AND NOT ReadOnly
        """).fetchone():
            raise ValueError("Choose AI is missing from the basic Create Game screen")
        # Like GameSpeeds, the two lineup rows have different defaults.
        # Also verify that no mode receives both rows or the local UI options.
        options = {}
        for key, value, single, hotseat, lan, internet, cloud in db.execute("""
            SELECT ParameterId, DefaultValue, SupportsSinglePlayer, SupportsHotSeat,
                   SupportsLANMultiplayer, SupportsInternetMultiplayer, SupportsPlayByCloud
            FROM Parameters WHERE ConfigurationGroup = 'Game'
              AND ConfigurationId IN ('CIVVIS_LINEUP', 'CIVVIS_SHOW_STRATEGIES', 'CIVVIS_OPEN_BOOK', 'CIVVIS_BONUSES')
        """):
            local = key != "CivvisNetworkLineup"
            network = key in ("CivvisNetworkLineup", "CivvisBonuses")
            if key in options or (single, hotseat, lan, internet, cloud) != (local, local, network, network, network):
                raise ValueError(f"Incorrect game modes for {key}")
            options[key] = value
        defaults = bench_setup or {"lineup": install.AI_FIX_DEFAULT, "bonuses": "difficulty"}
        if options.get("CivvisLineup") != defaults["lineup"] or str(options.get("CivvisOpenBook")) != "0":
            raise ValueError("CIVVIS single-player and Hot Seat defaults do not match this build")
        if str(options.get("CivvisShowStrategies")) != "1" or not db.execute("""
            SELECT 1 FROM Parameters WHERE ParameterId='CivvisShowStrategies' AND Domain='bool'
              AND GroupId='BasicGameOptions' AND Visible AND NOT ReadOnly
        """).fetchone():
            raise ValueError("Show CIVVIS strategies must be checked by default on the basic Create Game screen")
        for param, setting, label, default in (
            ("CivvisQuickTurns", "CIVVIS_QUICK_TURNS", "Faster CIVVIS turns", "0"),
            ("CivvisLiveRules", "CIVVIS_LIVE_RULES", "CIVVIS competition tactics", "1"),
            ("CivvisLastSeen", "CIVVIS_LAST_SEEN", "CIVVIS last sightings", "1"),
            ("CivvisHideHUD", "CIVVIS_HIDE_HUD", "Hide HUD between turns", "0"),
            ("CivvisAnimations", "CIVVIS_ANIMATIONS", "Opponent animations", "normal"),
        ):
            if not db.execute("""
                SELECT 1 FROM Parameters WHERE ParameterId=? AND Domain=?
                  AND ConfigurationId=? AND ConfigurationGroup='Game'
                  AND GroupId='GameOptions' AND Visible AND NOT ReadOnly AND CAST(DefaultValue AS TEXT)=?
                  AND SupportsSinglePlayer AND NOT SupportsHotSeat
                  AND NOT (SupportsLANMultiplayer OR SupportsInternetMultiplayer OR SupportsPlayByCloud)
            """, (param, "CivvisAnimations" if param == "CivvisAnimations" else "bool", setting, default)).fetchone():
                raise ValueError(f"{label} must default to {default} and be available only in Single Player")
        if options.get("CivvisNetworkLineup") != (bench_setup or {}).get("lineup", "firaxis") or not db.execute("""
            SELECT 1 FROM Parameters WHERE ParameterId='CivvisNetworkLineup' AND ConfigurationId='CIVVIS_LINEUP'
              AND GroupId='GameOptions' AND Domain='CivvisLineups' AND Visible AND NOT ReadOnly
        """).fetchone():
            raise ValueError("Choose AI does not match the expected multiplayer setup")
        if options.get("CivvisBonuses") != defaults["bonuses"] or not db.execute("""
            SELECT 1 FROM Parameters WHERE ParameterId='CivvisBonuses' AND ConfigurationId='CIVVIS_BONUSES'
              AND GroupId='GameOptions' AND Domain='CivvisBonusLevels' AND Visible AND NOT ReadOnly
        """).fetchone():
            raise ValueError("CIVVIS bonuses default or Advanced Setup picker does not match this game")
        levels = list(db.execute("""
            SELECT Value, Name FROM DomainValues WHERE Domain='CivvisBonusLevels' ORDER BY SortIndex
        """))
        names = dict(levels)
        if ([key for key, _ in levels] != ["difficulty", *BONUS_LEVELS]
                or names.get("fair4") != "Lv 4 (Prince) - No bonuses"
                or names.get("ai4") != "Prince with Firaxis bonuses"
                or any(not name.startswith(f"Lv {int(key[2:])} (") for key, name in levels[1:]
                       if key not in ("ai4", "fair4"))):
            raise ValueError("CIVVIS bonuses choices are missing or out of order")
        required = {("CIVVIS_LINEUP", "NotEquals", "firaxis"), ("GAME_START_ERA", "NotEquals", "ERA_FUTURE"),
                    ("WORLD_BUILDER", "NotEquals", "1"),
                    ("RULESET", "Exists", "RULESET_STANDARD,RULESET_EXPANSION_1,RULESET_EXPANSION_2")}
        rules = set(db.execute("""
            SELECT ConfigurationId, Operator, CAST(ConfigurationValue AS TEXT) FROM ParameterDependencies
            WHERE ParameterId='CivvisBonuses' AND ConfigurationGroup='Game'
        """))
        if not required <= rules:
            raise ValueError("CIVVIS bonuses missing a setup condition")
        result.update(lineups=len(modes), bonus_levels=sum(name.startswith("Lv ") for _, name in levels))
    with closing(_copy(cache / "DebugGameplay.sqlite")) as db:
        if not db.execute("SELECT 1 FROM StrategyConditions WHERE StringValue='CivvisRivalsActive'").fetchone():
            if bench_setup:
                raise ValueError("CIVVIS test strategies absent from the gameplay cache")
            db.executescript(payload["CivvisPriorities.sql"])
            result["database"] = "replayed in memory"
        else:
            result["database"] = "found in gameplay cache"
        mapping = dict(db.execute("""
            SELECT ThresholdValue, StrategyType FROM StrategyConditions
            WHERE ConditionFunction='Call Lua Function' AND StringValue='CivvisRivalsActive'"""))
        if mapping != {i: f"CIVVIS_{key}" for i, key in enumerate(PRIORITIES, 1)}:
            raise ValueError("CIVVIS condition IDs do not match this build")
        # CivvisSolo.sql also creates CIVVIS_ENGINE_SEAT, with its own
        # condition. Only the standalone playbooks belong to this mapping.
        rows = list(db.execute("""
            SELECT StrategyType, ListType, Item FROM Strategy_Priorities
            JOIN AiLists USING(ListType) JOIN AiFavoredItems USING(ListType)
            WHERE StrategyType IN (SELECT StrategyType FROM StrategyConditions
                                   WHERE StringValue='CivvisRivalsActive')"""))
        if {r[0] for r in rows} != set(mapping.values()):
            raise ValueError("CIVVIS strategy with no active AI preferences")
        result.update(_check_bonus_effects(db, payload))
        result.update(strategies=len(mapping), lists=len({r[1] for r in rows}), preferences=len(rows))
    return result


def _read(path: Path) -> str:
    return path.read_text(encoding="utf-8-sig", errors="replace")


def _native_seats(logs: Path) -> set[int]:
    # The initial "Current Civ/Leader State" can contain unresolved random
    # leaders. Only the final config includes the city-states and free cities.
    marker = "Initializing player from config:"
    core = _read(logs / "GameCore.log")
    if core.count(marker) != 1:
        raise ValueError("Need GameCore.log from one new game. Restart Civ VI and start a single test match.")
    seats = re.findall(r"Player (\d+): .*?Level - ([A-Z_]+),\s*SlotStatus - (\w+)",
                       core.split(marker)[1])
    native = {int(i) for i, level, slot in seats if level == "CIVILIZATION_LEVEL_FULL_CIV" and slot == "AI"}
    if not native:
        raise ValueError("No major computer opponent found in GameCore.log")
    return native


def _resolved_setup(logs: Path) -> tuple[str | None, str | None]:
    """The last resolved game. The early lobby can have different choices."""
    path = logs / "GameCoreAppConfig.log"
    lineup = choice = None
    if path.is_file():
        for line in _read(path).splitlines():
            try:
                record = json.loads(line)
            except ValueError:
                continue
            if isinstance(record, dict) and "PLAYER_1" in record:
                game = record
                if "GAME_ROOT" in record:
                    root = record["GAME_ROOT"]
                    if not isinstance(root, dict) or not isinstance(root.get("value"), dict):
                        continue
                    game = root["value"]
                if "CIVVIS_BONUSES" not in game and "GAME_HANDICAP" not in game:
                    continue
                # Take both values from the same game, including missing values.
                mode, setting = game.get("CIVVIS_LINEUP"), game.get("CIVVIS_BONUSES")
                lineup = mode.get("value") if isinstance(mode, dict) else None
                choice = setting.get("value") if isinstance(setting, dict) else None
    return lineup, choice


def _check_logs(logs: Path, *, modding: str | None = None, expect_ai: str = "civvis") -> dict:
    if modding is None:
        modding = _read(logs / "Modding.log")
    # Earlier games can remain in the same file. Catalog entries do not
    # establish that this match actually applied the components.
    before, _, target = modding.rpartition("Target in-game actions")
    if MOD_ID not in target.lower():
        raise ValueError("AI fix is missing from the target mods in Modding.log")
    applied = target.rsplit("Modding Framework - Applying Components", 1)[-1]
    for token in ("UpdateDatabase - Loading CivvisPriorities.sql",
                  "Applying Component - CivvisRivalsStrategies (UpdateDatabase)",
                  "Applying Component - CivvisRivalsAI (AddGameplayScripts)",
                  "Applying Component - CivvisRivalsReport (AddUserInterfaces)",
                  "Modding Framework - Finished Apply Components"):
        if token.casefold() not in applied.casefold():
            raise ValueError(f"Modding.log has no {token} in this session")
    lineup, choice = _resolved_setup(logs)
    if choice is not None:
        if choice not in ("difficulty", *BONUS_LEVELS, *LEGACY_RAISES):
            raise ValueError(f"Unknown CIVVIS bonus choice {choice!r}")
        for action, expected in (
                ("UpdateDatabase - Loading CivvisBonuses.sql", choice in (*BONUS_LEVELS, *LEGACY_RAISES)),
                ("Applying Component - CivvisBonusesScript (AddGameplayScripts)", choice in (*BONUS_LEVELS, *LEGACY_RAISES)),
                ("UpdateDatabase - Loading CivvisOpening.sql", choice in EXACT_LEVELS),
                ("UpdateDatabase - Loading CivvisBonusesMatch.sql", choice == "difficulty"),
                ("Applying Component - CivvisBonusesScriptMatch (AddGameplayScripts)", choice == "difficulty"),
                ("UpdateDatabase - Loading CivvisOpeningMatch.sql", choice == "difficulty")):
            if (action.casefold() in applied.casefold()) != expected:
                raise ValueError(f"CIVVIS bonuses {choice} disagrees with Modding.log for {action}")
    lua_log = logs / "Lua.log"
    if lua_log.is_file():
        for line in _read(lua_log).splitlines():
            if any(f"{name} could not" in line for name in ("CIVVIS AI fix", "CIVVIS Rivals")) or (
                    "Runtime Error" in line and re.search(r"Civvis(?:Rivals|Report|Bonuses(?:Match)?|Solo\w*)\.lua", line, re.I)):
                raise ValueError(f"AI fix error in Lua.log: {line}")
    native = _native_seats(logs)
    if expect_ai == "split":
        if len(native) < 2:
            raise ValueError("Use at least two computer opponents to check both AIs")
        firaxis = set(sorted(native)[1::2])
    elif expect_ai == "firaxis":
        firaxis = native
    elif expect_ai == "civvis":
        firaxis = set()
    else:
        raise ValueError(f"Unknown AI selection: {expect_ai}")
    ai = logs / "AI_Victories.csv"
    if not ai.is_file():
        raise ValueError("AI_Victories.csv is missing. Enable AI logging and play a turn.")
    # The database and game logs can be appended to after an AI turn. On
    # platforms that expose creation time, use it as the start of the log.
    core_time = (logs / "GameCore.log").stat()
    started = getattr(core_time, "st_birthtime", core_time.st_mtime)
    if ai.stat().st_mtime + 2 < started:
        raise ValueError("AI_Victories.csv predates the new game")
    following, stock = set(), set()
    turn = None
    with ai.open(encoding="utf-8-sig", newline="") as f:
        reader = csv.DictReader(f, skipinitialspace=True)
        if not {"Game Turn", "Player", "Strategy", "Status"} <= set(reader.fieldnames or ()):
            raise ValueError("Missing AI_Victories.csv columns")
        for row in reader:
            if None in row.values() or not row["Game Turn"].strip().isdigit():
                raise ValueError("Incomplete turn in AI_Victories.csv")
            current = int(row["Game Turn"])
            if turn is not None and current < turn:
                raise ValueError("AI_Victories.csv contains a turn reset. Start a fresh test.")
            turn = current
            name = row["Strategy"].strip()
            if row["Status"].strip() != "Following":
                continue
            if name.startswith(("STRATEGY_", "VICTORY_STRATEGY_")):
                stock.add(int(row["Player"]))
            if not name.startswith("CIVVIS_"):
                continue
            if name != "CIVVIS_ENGINE_SEAT" and name[7:] not in PRIORITIES:
                raise ValueError(f"Unknown AI fix strategy {name} in AI_Victories.csv")
            player = int(row["Player"])
            if player not in native:
                raise ValueError(f"Seat {player} followed {name} but is not a major computer opponent")
            if player in firaxis:
                raise ValueError(f"An unexpected CIVVIS strategy ran on Firaxis seat {player}")
            following.add((player, name))
    # An empty or incomplete log is never proof that a computer played as Firaxis.
    if firaxis - stock:
        raise ValueError(f"No original strategy logged for Firaxis seats {sorted(firaxis - stock)}")
    if not following and native - firaxis:
        raise ValueError("No native AI logged Following a CIVVIS strategy")
    missing = native - firaxis - {seat for seat, _ in following}
    if missing:
        raise ValueError(f"No AI fix strategy yet for computer seats {sorted(missing)}. Play another turn.")
    # The leaders' votes load only when every computer opponent is CIVVIS.
    votes = "UpdateDatabase - Loading CivvisVotes.sql".casefold() in applied.casefold()
    if votes and firaxis:
        raise ValueError("CivvisVotes.sql also changed the votes of original Firaxis opponents")
    if not votes and not firaxis:
        raise ValueError("Modding.log has no CivvisVotes.sql in this session")
    result = {"native_seats": sorted(native), "native_following": sorted(following)}
    engine = {seat for seat, name in following if name == "CIVVIS_ENGINE_SEAT"}
    if engine:
        for action in ("UpdateDatabase - Loading CivvisSolo.sql",
                       "Applying Component - CivvisSoloTurns (AddGameplayScripts)",
                       "Applying Component - CivvisSoloSeats (AddUserInterfaces)"):
            if action.casefold() not in applied.casefold():
                raise ValueError(f"Engine strategy logged without {action}")
        # This proves the engine took a seat at least once. Only its own
        # order receipts can show that a particular command went through.
        result["engine_seats"] = sorted(engine)
    if choice is not None:
        result["bonus_choice"] = choice
    # Control's private SQL changes only this game's picker defaults. Never
    # use a catalog entry, an earlier game or a previous rebuild as proof.
    current = before.rsplit("Target in-game actions", 1)[-1]
    _, rebuilt, rebuild = current.rpartition("Rebuilding configuration database.")
    _, setup, after_setup = rebuild.rpartition("ModdingUpdateConfigurationDatabase - Loading CivvisSetup.sql")
    if (rebuilt and setup and "ModdingUpdateConfigurationDatabase - Loading CivvisBenchBonuses.sql" in after_setup
            and "Applying Component - CivvisControlAgentUI (AddUserInterfaces)" in applied):
        if (lineup not in (*install.AI_FIX_LINEUPS, "split")
                or choice not in (*BONUS_LEVELS, *LEGACY_RAISES)
                or (lineup == "split") != (expect_ai == "split") or expect_ai == "firaxis"):
            raise ValueError("Missing or inconsistent CIVVIS test settings in GameCoreAppConfig.log")
        result["bench_setup"] = {"lineup": lineup, "bonuses": choice}
    if firaxis:
        result["firaxis_seats"] = sorted(firaxis)
    return result


def subscription(logs: Path, item: str | None = None, *, expect_ai: str = "civvis") -> dict:
    """Find the copy Civ VI loaded from Steam, then verify its bytes and use.

    A staged copy, a stale download or a copy in the user Mods folder is
    insufficient. No client login, calls to Steam, writes or game launch.
    """
    modding = _read(logs / "Modding.log")
    service = "Subscription Service - Detected "
    session = modding.rsplit(service, 1)
    if len(session) != 2 or not re.match(r"[1-9]\d*\s+subscriptions?\b", session[1], re.I):
        raise ValueError("No Steam subscriptions detected. Subscribe in Steam and relaunch Civ VI.")
    modding = session[1]
    paths = {path.strip().replace("\\", "/") for path in
             re.findall(r"Loading Mod - (.+)", modding, re.I)
             if path.strip().casefold().endswith(MANIFEST.casefold())}
    # On a warm start Civ VI logs "Discovered 0 mods." and skips Loading
    # Mod entirely. The active AI component still gives the script's full
    # path. Require it to agree with any manifest discovered this session.
    target = modding.rpartition("Target in-game actions")[2]
    active = target.rpartition("Modding Framework - Applying Components")[2]
    active = active.partition("Modding Framework - Finished Apply Components")[0]
    for component in active.split("Applying Component - ")[1:]:
        if not component.startswith("CivvisRivalsAI (AddGameplayScripts)"):
            continue
        for script in re.findall(r"GameplayScripts - Registering (.+)", component, re.I):
            folder, sep, name = script.strip().replace("\\", "/").rpartition("/")
            if name.casefold() == "civvisrivals.lua":
                paths.add(folder + sep + MANIFEST)
    if not paths:
        raise ValueError("Civ VI did not load AI fix. Check the subscription and Additional Content.")
    if len(paths) != 1:
        raise ValueError("Multiple copies of AI fix loaded. Test with only the subscribed item.")
    path = paths.pop()
    match = re.search(rf"/steamapps/workshop/content/{env.STEAM_APP_ID}/([1-9]\d*)/{re.escape(MANIFEST)}$",
                      path, re.I)
    if not match or path.startswith("//") or not Path(path).is_absolute() or ".." in Path(path).parts:
        raise ValueError("AI fix did not load from a local Civilization VI Steam Workshop item")
    detected = match.group(1)
    if item is not None and detected != item:
        raise ValueError(f"Loaded Workshop item {detected}, expected {item}")
    if "ModdingUpdateConfigurationDatabase - Loading CivvisSetup.sql" not in modding:
        raise ValueError("Civ VI did not load the AI fix setup options")
    if "Target in-game actions" not in modding or "Modding Framework - Applying Components" not in modding:
        raise ValueError("Start a new match and let Civ VI apply the game components")
    if "Applying Component - CivvisControlAgentUI" in modding:
        raise ValueError("The desktop controller is also active. Test AI fix on its own.")
    content = Path(path).parent
    if content.is_symlink():
        raise ValueError("The subscription directory is a symlink")
    build = verify(content)
    session = _check_logs(logs, modding=modding, expect_ai=expect_ai)
    # Steam replaces files at the same path and the mod ID survives updates.
    # Matching today's bytes and yesterday's decisions cannot verify a launch.
    # Allow for coarse timestamp resolution on the game or library volume.
    latest = max((content / name).stat().st_mtime for name in build["payload_sha256"])
    for name in ("Modding.log", "GameCore.log", "AI_Victories.csv"):
        if (logs / name).stat().st_mtime + 2 < latest:
            raise ValueError(f"{name} predates the Workshop update. Restart Civ VI and test a new match.")
    return {"workshop_item": detected, **build, **session}


def _autoplay_build(logs: Path, modding: str, script: str) -> str | None:
    """Steam can load another copy with the same mod ID and strategy names."""
    current = modding.rpartition("Target in-game actions")[2]
    applied = current.rpartition("Modding Framework - Applying Components")[2]
    log = logs / "Automation.log"
    if "Applying Component - CivvisControlAgentUI" not in applied or not log.is_file():
        return None
    core = (logs / "GameCore.log").stat()
    if log.stat().st_mtime + 2 < getattr(core, "st_birthtime", core.st_mtime):
        return None
    last = None
    with log.open(encoding="utf-8-sig", errors="replace") as lines:
        for line in lines:
            if '"autoplay"' not in line:
                continue
            _, marker, data = line.partition("CIVVISJSON ")
            if not marker:
                continue
            try:
                row = json.loads(data)
            except json.JSONDecodeError:
                continue
            if isinstance(row, dict) and row.get("kind") == "autoplay":
                # The separately named trial mod has its own stamp.
                last = None if row.get("ai_fix_trial") else row.get("ai_fix_build")
    if last is None:
        return None
    expected = script.partition("\n")[0].removeprefix('local build = "').removesuffix('"')
    if last != expected:
        raise ValueError(f"Autoplay ran AI fix {last}, expected {expected}. "
                         "Check which copy registered CivvisRivals.lua in Modding.log.")
    return expected


def verify(content: Path, cache: Path | None = None, logs: Path | None = None, *,
           expect_ai: str = "civvis", play: bool = False, after: Path | None = None,
           same: Path | None = None, workers: int | None = None) -> dict:
    if not logs and expect_ai != "civvis":
        raise ValueError("An AI selection requires a fresh game log")
    payload = release()
    if {p.name for p in content.iterdir()} != set(payload):
        raise ValueError("unexpected or missing files in the subscription")
    hashes = {}
    for name, text in payload.items():
        path = content / name
        if path.is_symlink() or not path.is_file() or path.read_bytes() != text.encode("utf-8"):
            raise ValueError(f"{name} differs from the AI fix build")
        hashes[name] = hashlib.sha256(text.encode("utf-8")).hexdigest()
    result = {"payload_sha256": hashes}
    if logs:
        modding = _read(logs / "Modding.log")
        active = _autoplay_build(logs, modding, payload["CivvisRivals.lua"])
        if active:
            result["autoplay_build"] = active
        result.update(_check_logs(logs, modding=modding, expect_ai=expect_ai))
    if cache:
        result.update(_check_cache(cache, payload, bench_setup=result.get("bench_setup")))
        choice = result.get("bonus_choice")
        if choice in ("difficulty", *BONUS_LEVELS, *LEGACY_RAISES):
            if result["bonus_database"] == "replayed in memory":
                raise ValueError("CIVVIS bonuses selected but absent from the gameplay cache")
            if result["bonus_exact_opening"] != (choice in ("difficulty", *EXACT_LEVELS)):
                raise ValueError(f"CIVVIS bonuses {choice} disagrees with the exact opening in the gameplay cache")
    if play:
        from .play import play as play_build
        result["played"] = play_build(content, before=after, workers=workers)
    if same:
        from .play import same as same_orders
        result["same_orders"] = same_orders(content, same, workers=workers)
    return result
