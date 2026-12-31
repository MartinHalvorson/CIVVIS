"""Play a built AI fix through whole games outside Civilization VI.

`workshop.py verify OUT --play` loads the rules of each ruleset from the installed
game's own files, adds OUT the way its manifest says, and runs the scripts of OUT
turn by turn against `play.lua`, a strict stand-in for the game. It finds what a
suite with a made-up rulebook cannot: a name one ruleset does not have, an order
the rules refuse, a script error in a rare situation, a strategy that a saved game
loses. The pace is invented, so it says nothing about strength, and it does not
replace a game.

It needs the game installed and the `lupa` package (it bundles Lua 5.1).
"""

from __future__ import annotations

import json
import os
import random
import re
import sqlite3
import xml.etree.ElementTree as ET
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from contextlib import closing
from functools import lru_cache
from itertools import zip_longest
from pathlib import Path

from civ6_control import install

from . import build_id

RULESETS = {"RULESET_STANDARD": "Base", "RULESET_EXPANSION_1": "Expansion1", "RULESET_EXPANSION_2": "Expansion2"}
PLAYERS = {"RULESET_STANDARD": "Players:StandardPlayers", "RULESET_EXPANSION_1": "Players:Expansion1_Players",
           "RULESET_EXPANSION_2": "Players:Expansion2_Players"}
LINEUPS = (*install.AI_FIX_LINEUPS, "split")
SPEEDS = ("GAMESPEED_ONLINE", "GAMESPEED_QUICK", "GAMESPEED_STANDARD", "GAMESPEED_EPIC", "GAMESPEED_MARATHON")
VICTORIES = ("VICTORY_TECHNOLOGY", "VICTORY_CULTURE", "VICTORY_CONQUEST", "VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC")
# The game modes a player can add, and the first ruleset that offers each.
MODES = {"GAMEMODE_HEROES": 0, "GAMEMODE_SECRETSOCIETIES": 0, "GAMEMODE_MONOPOLIES": 0, "GAMEMODE_BARBARIAN_CLANS": 0,
         "GAMEMODE_TOWERDEFENSE": 0, "GAMEMODE_TREE_RANDOMIZER": 0, "GAMEMODE_DRAMATICAGES": 1, "GAMEMODE_APOCALYPSE": 2}
# Two leaders every ruleset has.
PLAIN = [("LEADER_TRAJAN", "CIVILIZATION_ROME"), ("LEADER_CLEOPATRA", "CIVILIZATION_EGYPT")]
# Where Civ VI has each function (civ6_ai_fix_names.py). The stand-in leaves out what the ruleset's own engine
# lacks: it once offered Gathering Storm's functions everywhere, so nothing showed that no rival chose a card without it.
NAMES = json.loads((Path(__file__).parents[2] / "civ6_ai_fix_names.json").read_text(encoding="utf-8"))
ENGINES = {"RULESET_STANDARD": "b", "RULESET_EXPANSION_1": "r", "RULESET_EXPANSION_2": "g"}
# What the scripts and the stand-in read. One that a ruleset lacks stays nil, as in the game.
TABLES = """Technologies TechnologyPrereqs Civics CivicPrereqs Governments Government_SlotCounts GovernmentSlots
    Policies ObsoletePolicies Buildings BuildingReplaces BuildingPrereqs MutuallyExclusiveBuildings
    Building_GreatWorks GreatWork_ValidSubTypes
    Building_YieldChanges Districts DistrictReplaces Projects ProjectPrereqs Units Improvements
    Improvement_ValidTerrains Improvement_ValidFeatures Terrains Features Yields Religions Victories Modifiers
    GameSpeeds Maps Map_GreatPersonClasses LeaderTraits CivilizationTraits ExcludedGreatPersonClasses
    GreatPersonIndividuals GreatPersonClasses Eras Resources GlobalParameters Leaders Notifications
    Improvement_ValidResources Improvement_ValidBuildUnits Happinesses Routes District_Adjacencies Adjacency_YieldChanges
    DiplomaticStates Boosts Beliefs UnitReplaces Buildings_XP2""".split()
# What a rival decides under every ruleset, and what must have happened in some game: without one of these the check
# proves nothing. "taken" is a city the rival's own AI took back after an order, "notice" something the person was told.
DECISIONS = ("research", "civic", "government", "card", "build", "focus")
ORDERS = (*DECISIONS, "war", "launch", "reload", "quiet", "taken", "notice", "walk", "improve", "found", "deal", "pantheon", "site")


def _find(path: Path) -> Path | None:
    """The file a manifest names. Some shipped names differ in case."""
    if path.exists():
        return path
    here = Path(path.anchor)
    for part in path.parts[1:]:
        if not (here / part).exists():
            part = next((c.name for c in here.iterdir() if c.name.lower() == part.lower()), None) if here.is_dir() else None
            if part is None:
                return None
        here /= part
    return here


class Rules:
    """One ruleset's gameplay database, loaded in the game's own order."""

    def __init__(self) -> None:
        self.db = sqlite3.connect(":memory:", isolation_level=None)
        self.db.row_factory = sqlite3.Row
        # SQLite keeps its callback alive. A bound method would keep this
        # Rules object and all its rows alive after eviction from _rules.
        hashes: dict[str, int] = {}

        def make_hash(name: str) -> int:
            # The game's hash function is not in SQLite. Unique numbers do the same work.
            return hashes.setdefault(name, (1 << 32) + len(hashes))

        self.hash = make_hash
        self.db.create_function("Make_Hash", 1, make_hash)
        self._columns: dict[str, dict[str, str]] = {}
        # Per database, never per script. Each game gets its own Lua objects.
        self.game_info: dict[str, list[tuple[str | None, dict]] | None] = {}

    def columns(self, table: str) -> dict[str, str]:
        if table not in self._columns:
            self._columns[table] = {r[1].lower(): (r[2] or "").upper()
                                    for r in self.db.execute(f'PRAGMA table_info("{table}")')}
        return self._columns[table]

    def _values(self, table: str, row: ET.Element) -> dict[str, str | int]:
        values = dict(row.attrib) | {c.tag: (c.text or "").strip() for c in row}
        for key, value in values.items():
            kind = self.columns(table).get(key.lower(), "")
            if ("BOOL" in kind or kind.startswith("INT")) and value.lower() in ("true", "false"):
                values[key] = int(value.lower() == "true")
        return values

    def _xml(self, path: Path) -> None:
        foreign_keys = None
        for table in ET.parse(path).getroot():
            if table.tag == "Table" or not self.columns(table.tag):
                self._columns.pop(table.tag, None)
                continue
            for row in table:
                name, where = table.tag, lambda keys: " AND ".join(f'"{k}"=?' for k in keys)
                if row.tag in ("Row", "Replace", "InsertOrIgnore"):
                    values = self._values(name, row)
                    verb = {"Row": "INSERT", "Replace": "INSERT OR REPLACE"}.get(row.tag, "INSERT OR IGNORE")
                    query = (f'{verb} INTO "{name}" ({",".join(f"{chr(34)}{k}{chr(34)}" for k in values)}) '
                             f'VALUES ({",".join("?" * len(values))})')
                    given = list(values.values())
                elif row.tag == "Update":
                    new = self._values(name, row.find("Set"))
                    old = self._values(name, row.find("Where")) if row.find("Where") is not None else {}
                    query = f'UPDATE "{name}" SET {",".join(f"{chr(34)}{k}{chr(34)}=?" for k in new)}'
                    query += f" WHERE {where(old)}" if old else ""
                    given = [*new.values(), *old.values()]
                elif row.tag == "Delete":
                    old = self._values(name, row)
                    query, given = f'DELETE FROM "{name}"' + (f" WHERE {where(old)}" if old else ""), list(old.values())
                else:
                    continue
                try:
                    # Only deletes cascade. Repeating this PRAGMA on each
                    # insert makes SQLite prepare the same statement again.
                    cascade = row.tag == "Delete"
                    if cascade != foreign_keys:
                        self.db.execute(f"PRAGMA foreign_keys={'ON' if cascade else 'OFF'}")
                        foreign_keys = cascade
                    self.db.execute(query, given)
                except sqlite3.Error:
                    # The game logs a bad row and goes on. Reassert the mode
                    # in case the error also rolled back a transaction.
                    foreign_keys = None
        if foreign_keys is not False:
            self.db.execute("PRAGMA foreign_keys=OFF")

    def load(self, path: Path, strict: bool = False) -> None:
        self.game_info.clear()
        found = _find(path)
        if found is None:
            if strict:
                raise ValueError(f"{path.name} is in the manifest but not in the build")
            return
        if found.suffix.lower() == ".sql":
            try:
                self.db.executescript(found.read_text(encoding="utf-8-sig", errors="replace"))
            except sqlite3.Error as error:
                if strict:
                    raise ValueError(f"{path.name} does not load: {error}") from error
            self._columns.clear()
        elif found.suffix.lower() == ".xml":
            self._xml(found)

    def dangling(self) -> set[tuple]:
        return {tuple(row) for row in self.db.execute("PRAGMA foreign_key_check")}


def _met(criteria: ET.Element, ruleset: str, modes: tuple[str, ...] = ()) -> bool:
    tests = []
    for test in criteria:
        text = (test.text or "").strip()
        wanted = [part.strip() for part in text.split(",")]
        if test.tag == "GameCoreInUse":
            tests.append(text == RULESETS[ruleset])
        elif test.tag == "RuleSetInUse":
            tests.append(ruleset in wanted)
        elif test.tag == "LeaderPlayable":
            tests.append(any("::" not in part or part.split("::")[0] == PLAYERS[ruleset] for part in wanted))
        elif test.tag == "ConfigurationValueMatches":
            chosen = {"CIVVIS_LINEUP": install.AI_FIX_DEFAULT, **dict.fromkeys(modes, "1")}
            tests.append(chosen.get(test.findtext("ConfigurationId")) == test.findtext("Value"))
        else:
            tests.append(test.tag == "ModInUse")
    met = not tests or (any if criteria.get("any") in ("1", "true") else all)(tests)
    return met != (criteria.get("inverse") in ("1", "true"))


def _database_files(manifest: Path, ruleset: str, modes: tuple[str, ...] = ()) -> list[tuple[int, list[Path]]]:
    root = ET.parse(manifest).getroot()
    criteria = {c.get("id"): c for c in root.iter("Criteria") if c.get("id")}
    found = []
    for action in root.findall("./InGameActions/UpdateDatabase"):
        names = [action.get("criteria"), *((c.text or "").strip() for c in action.findall("Criteria"))]
        if all(_met(criteria[name], ruleset, modes) for name in names if name in criteria):
            paths = sorted(action.findall("File"), key=lambda f: -int(f.get("Priority") or f.get("priority") or 0))
            found.append((int(action.findtext("Properties/LoadOrder") or 0),
                          [manifest.parent / f.text.strip() for f in paths]))
    return found


def rules(assets: Path, ruleset: str, content: Path | None, dlc: bool = True, modes: tuple[str, ...] = ()) -> Rules:
    """`ruleset` and `modes` with the build in `content`, and with every civilization pack or none.
    Without a build they are the game's own."""
    result = Rules()
    base = assets / "Base/Assets/Gameplay/Data"
    for path in [*sorted((base / "Schema").iterdir()), *sorted(base.glob("*.xml"))]:
        result.load(path)
    actions = []
    for manifest in sorted((assets / "DLC").glob("*/*.modinfo")):
        pack = manifest.parent.name
        expansion = {"Expansion1": 1, "Expansion2": 2}.get(pack)
        # Scenarios have rules of their own. A sideloaded copy of ours would count twice.
        if re.search("scenario|civvis", pack, re.I) or not (dlc or expansion):
            continue
        if expansion and expansion > list(RULESETS).index(ruleset):
            continue
        actions += [(order, expansion or 3, pack, files)
                    for order, files in _database_files(manifest, ruleset, modes)]
    for _, _, _, files in sorted(actions, key=lambda a: a[:3]):
        for path in files:
            result.load(path)
    if content is None:
        return result
    before = result.dangling()
    for _, files in sorted(_database_files(next(content.glob("*.modinfo")), ruleset, modes), key=lambda a: a[0]):
        for path in files:
            result.load(path, strict=True)
    if added := result.dangling() - before:
        raise ValueError(f"{' '.join((ruleset, *modes))}: rows of this build name something that is not there: {sorted(added, key=str)[:3]}")
    return result


@lru_cache(maxsize=2)
def _rules(*key) -> Rules:
    return rules(*key)


def _rows(source: Rules, name: str) -> list[tuple[str | None, dict]] | None:
    """Read the scalar values once in the order that assigns indices and hashes."""
    info = list(source.db.execute(f'PRAGMA table_info("{name}")'))
    if not info:
        return None
    key = next((column[1] for column in info if column[5] == 1), None)
    flags = {column[1] for column in info if "BOOL" in (column[2] or "").upper()}
    records = []
    # Looking up every cell by name scans the row for each column.
    cursor = source.db.execute(f'SELECT * FROM "{name}" ORDER BY rowid')
    columns = [column[0] for column in cursor.description]
    primary = columns.index(key) if key else None
    for index, found in enumerate(cursor):
        values = {k: (v not in (0, "0", "false") if k in flags else v)
                  for k, v in zip(columns, found) if v is not None}
        kind = found[primary] if primary is not None and isinstance(found[primary], str) else None
        values["Index"] = index
        if kind:
            values["Hash"] = source.hash(kind)
        records.append((kind, values))
    return records


def _table(lua, source: Rules, name: str):
    """Build a fresh GameInfo table, including the shared aliases within this game."""
    if name not in source.game_info:
        source.game_info[name] = _rows(source, name)
    records = source.game_info[name]
    if records is None:
        return None
    rows, names, hashes = lua.table(), lua.table(), lua.table()
    for index, (kind, values) in enumerate(records):
        row = lua.table_from(values)
        rows[index] = row
        if kind:
            hashes[values["Hash"]] = row
            if names[kind] is None:
                names[kind] = row
    return lua.table_from({"rows": rows, "names": names, "hashes": hashes})


def _scripts(content: Path) -> dict[str, str]:
    report = (content / "CivvisReport.lua").read_text(encoding="utf-8")
    return {"CivvisRivals": (content / "CivvisRivals.lua").read_text(encoding="utf-8"),
            # The rest of the report draws its window.
            "CivvisReport": report[:report.index("\nlocal books = {")]}


def _openings(source: Rules, content: Path, ruleset: str) -> int:
    """Play every exact opening and a reload on a copy of this mode's database."""
    from lupa.lua51 import LuaRuntime

    from . import EXACT_LEVELS, verify

    with closing(sqlite3.connect(":memory:")) as db:
        source.db.backup(db)
        db.create_function("Make_Hash", 1, source.hash)
        payload = {name: (content / name).read_text(encoding="utf-8")
                   for name in ("CivvisBonuses.sql", "CivvisOpening.sql")}
        for sql in payload.values():
            db.executescript(sql)
        if not verify._check_bonus_effects(db, payload)["bonus_exact_opening"]:
            raise ValueError("the exact opening did not load")
        mods = {name: True for name, in db.execute("""
            SELECT ModifierId FROM Modifiers
            WHERE ModifierId GLOB 'CIVVIS_HANDICAP_*' OR ModifierId GLOB 'HIGH_DIFFICULTY_*'""")}
        params = {name: {"Value": value} for name, value in db.execute(
            "SELECT Name, Value FROM GlobalParameters WHERE Name GLOB 'CIVVIS_OPENING_*'")}
    lua = LuaRuntime()
    lua.execute("print = function() end")
    fixture = Path(__file__).parents[1] / "mod/workshop_bonuses_test.lua"
    return lua.execute(fixture.read_text(encoding="utf-8"), lua.table_from({
        "script": (content / "CivvisBonuses.lua").read_text(encoding="utf-8"),
        "mods": mods, "params": params, "effects": 9 if ruleset == "RULESET_STANDARD" else 7,
        "eras": list(verify.START_ERAS), "levels": list(EXACT_LEVELS),
    }, recursive=True))


def _game(job: dict) -> tuple[dict, dict]:
    from lupa.lua51 import LuaError, LuaRuntime

    content, source = job["content"], _rules(
        job["assets"], job["ruleset"], job["content"], job["dlc"], job["modes"])
    lua = LuaRuntime()
    tables = lua.table()
    for name in TABLES:
        if (table := _table(lua, source, name)) is not None:
            tables[name] = table
    seats = []
    for leader, civ in job["seats"]:
        traits = [r[0] for r in source.db.execute("""
            SELECT TraitType FROM LeaderTraits WHERE LeaderType=?
            UNION SELECT TraitType FROM CivilizationTraits WHERE CivilizationType=?""", (leader, civ))]
        seats.append(lua.table_from({"leader": leader, "civ": civ, "traits": lua.table_from({t: True for t in traits})}))
    conditions = [r[0] for r in source.db.execute(
        "SELECT ThresholdValue FROM StrategyConditions WHERE StringValue='CivvisRivalsActive'")]
    options = {**{k: job[k] for k in ("ruleset", "lineup", "table", "speed", "seed", "turns", "blind", "reload")},
               "record": job.get("record"), "peerCheck": job.get("peer_check"), "peer": job.get("peer"),
               "off": lua.table_from({name: True for name in job["off"]}),
               "lacks": lua.table_from({name: True for name, where in NAMES.items()
                                        if not {"a", ENGINES[job["ruleset"]]} & set(where)}),
               "modes": lua.table_from(dict.fromkeys(job["modes"], 1)), "seats": lua.table_from(seats),
               "conditions": lua.table_from(conditions),
               "scripts": lua.table_from(_scripts(content)),
               "before": lua.table_from(_scripts(job["before"])) if job["before"] else None}
    try:
        stand_in = lua.eval("function(text) return assert(loadstring(text, '=play.lua')) end")(
            Path(__file__).with_name("play.lua").read_text(encoding="utf-8"))
        counts, problems, orders = stand_in(tables, lua.table_from(options))
        counts = dict(counts)
        if job.get("check_openings"):
            counts["openings"] = _openings(source, content, job["ruleset"])
        return job, {"counts": counts, "problems": list(problems.values()), "orders": list(orders.values())}
    except (LuaError, ValueError, sqlite3.Error) as error:
        return job, {"counts": {}, "problems": [f"0 the game stopped: {str(error).splitlines()[0]}"], "orders": []}


def _rehearse(job: dict) -> tuple[dict, dict]:
    """Replay network priorities in a fresh Lua VM with a different viewer and traversal order.

    Keep only one set of counts. This can catch reliance on a local UI, a local
    player or the order of pairs(). It does not exercise any network transport.
    """
    if job.get("table") != "network":
        return _game(job)
    common = dict(job, peer_check=True, record=True)
    _, host = _game(common)
    orders = host.pop("orders")
    if host["problems"]:
        return job, host
    _, peer = _game(dict(common, peer=True, blind=not job["blind"], check_openings=False))
    if peer["problems"]:
        host["problems"].extend(peer["problems"])
    elif not orders:
        host["problems"].append("0 no network trace to compare")
    else:
        for index, (a, b) in enumerate(zip_longest(orders, peer["orders"]), 1):
            if a != b:
                turn = (a or b).split()[1]
                host["problems"].append(f"{turn} network peers differ at event {index}")
                break
        else:
            host["counts"]["network_replays"] = 1
            host["counts"]["network_events"] = len(orders)
    return job, host


def _save_lineups(assets: Path, build: Path) -> set[str]:
    """Which choices the older build could have written to a save."""
    schema = assets / "Base/Assets/Configuration/Data/Schema/SetupParameters.sql"
    try:
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript(schema.read_text(encoding="utf-8-sig"))
            db.executescript((build / "CivvisSetup.sql").read_text(encoding="utf-8-sig"))
            choices = {row[0] for row in db.execute("""
                SELECT Value FROM DomainValues JOIN Parameters USING(Domain)
                WHERE ConfigurationId='CIVVIS_LINEUP'""")}
    except (OSError, sqlite3.Error) as exc:
        raise ValueError(f"cannot load the older AI fix setup: {exc}") from exc
    if not choices:
        raise ValueError("the older AI fix setup has no CIVVIS_LINEUP choices")
    return choices


def games(assets: Path, content: Path, extra: int = 60, before: Path | None = None) -> list[dict]:
    """Every civilization of every ruleset, two a game, `extra` games without the packs,
    and every specialty in each game mode and in all of them at once. Half are saved and
    loaded again on the way. With `before` those start on its scripts if its picker had that
    lineup. The others play this build from turn one. Every seventh is a Hot Seat game.
    Network hosts can now opt in. A game with no saved network lineup and a
    game with the original AI selected still have to be left alone."""
    previous = _save_lineups(assets, before) if before else set()
    pick, jobs = random.Random(6), []
    for ruleset in RULESETS:
        civs = [tuple(r) for r in _rules(assets, ruleset, content, True).db.execute("""
            SELECT min(LeaderType), CivilizationType FROM CivilizationLeaders JOIN Civilizations USING(CivilizationType)
            WHERE StartingCivilizationLevelType='CIVILIZATION_LEVEL_FULL_CIV' GROUP BY 2 ORDER BY 2""")]
        packs = [(lineup, [civ, civs[(i + 1 + j) % len(civs)]], True)
                 for j, lineup in enumerate(LINEUPS) for i, civ in enumerate(civs) if (i + j) % 2 == 0]
        packs += [(LINEUPS[i % len(LINEUPS)], PLAIN, False) for i in range(extra // len(RULESETS))]
        packs = [(*pack, ()) for pack in packs]
        offered = tuple(mode for mode, first in MODES.items() if first <= list(RULESETS).index(ruleset))
        packs += [(lineup, pick.sample(civs, 2), True, modes)
                  for modes in (*((mode,) for mode in offered), offered) for lineup in LINEUPS]
        for lineup, seats, dlc, modes in packs:
            jobs.append({"assets": assets, "content": content, "ruleset": ruleset, "dlc": dlc, "modes": modes, "lineup": lineup,
                         "seats": seats, "seed": len(jobs) + 1, "turns": 120, "speed": pick.choice(SPEEDS),
                         "off": pick.sample(VICTORIES, pick.choice((0, 0, 0, 1, 2, 5))),
                         # The interface may be missing: the game script then observes by itself.
                         "blind": pick.random() < 0.15,
                         "reload": len(jobs) % 2 * pick.randint(2, 119)})
            jobs[-1]["table"] = "hotseat" if len(jobs) % 7 == 0 else "single"
    for ruleset in RULESETS:
        for lineup in (*LINEUPS, "firaxis"):
            jobs.append({**jobs[0], "ruleset": ruleset, "dlc": False, "lineup": lineup, "table": "network",
                         "seats": PLAIN, "seed": len(jobs) + 1, "off": [], "blind": len(jobs) % 2 == 0, "reload": 60})
    for ruleset in RULESETS:
        for lineup, table in [("firaxis", "single"), ("firaxis", "hotseat"), *((lineup, "online") for lineup in LINEUPS)]:
            reload = len(jobs) % 2 * 60
            jobs.append({**jobs[0], "ruleset": ruleset, "dlc": False, "lineup": lineup, "table": table, "seats": PLAIN,
                         "seed": len(jobs) + 1, "off": [], "blind": False, "reload": reload})
    for job in jobs:
        job["before"] = before if job["table"] != "network" and job["reload"] and job["lineup"] in previous else None
    return jobs


def _label(job: dict) -> str:
    return (f"{' '.join((job['ruleset'], *job['modes']))}, {job['lineup']}, {job['seats'][0][1]}, "
            f"seed {job['seed']}")


def _difference(job: dict) -> tuple[dict, int, str | None]:
    """The orders of a game, and where the build in `job["other"]` first plays it differently."""
    ours, theirs = (_game({**job, "content": build, "record": True})[1] for build in (job["content"], job["other"]))
    # A game that stops gives no orders, and two such games would look alike.
    if faults := ours["problems"] or theirs["problems"]:
        return job, 0, f"a fault: {faults[0]}"
    pairs = zip_longest(ours["orders"], theirs["orders"], fillvalue="nothing more")
    first = next((f"{mine!r}, not {other!r}" for mine, other in pairs if mine != other), None)
    return job, len(ours["orders"]), first


def _workers(limit: int | None) -> int:
    if limit is None:
        return max(1, (os.cpu_count() or 2) // 2)
    if limit < 1:
        raise ValueError("Workshop replay workers must be positive")
    return limit


def same(content: Path, other: Path, assets: Path | None = None, *, workers: int | None = None) -> dict:
    """Raise ValueError at the first order the two builds do not both give, in any game.

    For an edit that should change nothing. It sees what the scripts do and not the
    database files, so it names those that differ."""
    import civ6_env as env

    assets, content, other = assets or env.assets_dir(), content.resolve(), other.resolve()
    jobs = [{**job, "other": other} for job in games(assets, content)]
    with ProcessPoolExecutor(_workers(workers)) as pool:
        played = list(pool.map(_difference, jobs, chunksize=8))
    if found := [(job, first) for job, _, first in played if first]:
        job, first = found[0]
        raise ValueError(f"{len(found)} of {len(jobs)} games are not the same. The first ({_label(job)}): {first}")
    if not (orders := sum(count for _, count, _ in played)):
        raise ValueError("no game gave an order, so this comparison proves nothing")
    names = {path.name for build in (content, other) for path in build.iterdir() if path.suffix != ".lua"}
    return {"games": len(jobs), "orders": orders, "not_compared": sorted(
        name for name in names if len({(build / name).read_bytes() if (build / name).is_file() else None
                                       for build in (content, other)}) > 1)}


def play(content: Path, assets: Path | None = None, before: Path | None = None, *, workers: int | None = None) -> dict:
    """Raise ValueError with the first faults, or say what was played."""
    import civ6_env as env

    assets, content = assets or env.assets_dir(), content.resolve()
    jobs, counts, problems, first = games(assets, content, before=before), {name: Counter() for name in RULESETS}, Counter(), {}
    # One set of openings per distinct rules database. Do not modify the
    # shared database used for playing, or the default would get bonuses.
    checked = set()
    for job in jobs:
        key = job["ruleset"], job.get("dlc"), job["modes"]
        job["check_openings"] = key not in checked
        checked.add(key)
    with ProcessPoolExecutor(_workers(workers)) as pool:
        for job, result in pool.map(_rehearse, jobs, chunksize=8):
            counts[job["ruleset"]].update(result["counts"])
            for problem in result["problems"]:
                turn, _, what = problem.partition(" ")
                problems[what] += 1
                first.setdefault(what, f"{_label(job)}, turn {turn}")
    if problems:
        raise ValueError("\n".join([f"{sum(problems.values())} faults in {len(jobs)} games outside the game:"]
                                   + [f"  {n}x {what} (first: {first[what]})" for what, n in problems.most_common(8)]))
    total = sum(counts.values(), Counter())
    idle = [order for order in ORDERS if not total[order]]
    idle += [f"{order} ({name})" for order in DECISIONS if total[order] for name in RULESETS if not counts[name][order]]
    if idle:
        raise ValueError(f"no game gave these orders, so this check proves nothing: {', '.join(idle)}")
    report = {"games": len(jobs), "orders": {order: total[order] for order in ORDERS}}
    if total["openings"]:
        report.update(bonus_databases=len(checked), bonus_openings=total["openings"])
    if any(job.get("table") == "network" and job["lineup"] != "firaxis" for job in jobs):
        if not total["network"]:
            raise ValueError("no network rival followed a CIVVIS strategy")
        report["network_strategy_turns"] = total["network"]
        report["network_replays"] = total["network_replays"]
        report["network_events"] = total["network_events"]
    if before:
        if not total["restored"]:
            raise ValueError("no rival read a strategy from the older build")
        report.update(older_build=build_id({path.name: path.read_bytes().decode() for path in before.iterdir()}),
                      older_saves=sum(job["before"] is not None for job in jobs),
                      restored_strategies=total["restored"])
    return report
