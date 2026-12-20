"""Check a subscriber folder, optional copies of real game databases and native logs."""

from __future__ import annotations

import csv
import hashlib
import itertools
import sqlite3
from contextlib import closing
from pathlib import Path

from . import MOD_ID, files
from .priorities import PRIORITIES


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


def _check_cache(cache: Path, payload: dict) -> dict:
    result = {}
    with closing(_copy(cache / "DebugConfiguration.sqlite")) as db:
        if not db.execute("SELECT 1 FROM Parameters WHERE ParameterId='CivvisLineup'").fetchone():
            db.executescript(payload["CivvisSetup.sql"])
        modes = dict(db.execute("SELECT Value, Name FROM DomainValues WHERE Domain='CivvisLineups'"))
        if set(modes) != {"mixed", "jack", "tourist", "holy", "moonshot", "swing", "siege"}:
            raise ValueError("CIVVIS lineups missing from the configuration database")
        options = dict(db.execute("""
            SELECT ConfigurationId, DefaultValue FROM Parameters
            WHERE ConfigurationGroup = 'Game' AND ConfigurationId LIKE 'CIVVIS_%'
              AND SupportsSinglePlayer AND SupportsHotSeat
              AND NOT (SupportsLANMultiplayer OR SupportsInternetMultiplayer OR SupportsPlayByCloud)
        """))
        if options.get("CIVVIS_LINEUP") != "mixed" or str(options.get("CIVVIS_OPEN_BOOK")) != "0":
            raise ValueError("CIVVIS single-player and Hot Seat defaults do not match this build")
        result["lineups"] = len(modes)
    with closing(_copy(cache / "DebugGameplay.sqlite")) as db:
        if not db.execute("SELECT 1 FROM Strategies WHERE StrategyType GLOB 'CIVVIS_*'").fetchone():
            db.executescript(payload["CivvisPriorities.sql"])
            result["database"] = "replayed in memory"
        else:
            result["database"] = "found in gameplay cache"
        mapping = dict(db.execute("""
            SELECT ThresholdValue, StrategyType FROM StrategyConditions
            WHERE ConditionFunction='Call Lua Function' AND StringValue='CivvisRivalsActive'"""))
        if mapping != {i: f"CIVVIS_{key}" for i, key in enumerate(PRIORITIES, 1)}:
            raise ValueError("CIVVIS condition IDs do not match this build")
        rows = list(db.execute("""
            SELECT StrategyType, ListType, Item FROM Strategy_Priorities
            JOIN AiLists USING(ListType) JOIN AiFavoredItems USING(ListType)
            WHERE StrategyType GLOB 'CIVVIS_*'"""))
        if {r[0] for r in rows} != set(mapping.values()):
            raise ValueError("CIVVIS strategy with no active AI preferences")
        result.update(strategies=len(mapping), lists=len({r[1] for r in rows}), preferences=len(rows))
    return result


def _check_logs(logs: Path) -> dict:
    modding = (logs / "Modding.log").read_text(encoding="utf-8-sig", errors="replace")
    for token in (MOD_ID, "UpdateDatabase - Loading CivvisPriorities.sql",
                  "Applying Component - CivvisRivalsStrategies (UpdateDatabase)",
                  "Applying Component - CivvisRivalsAI (AddGameplayScripts)",
                  "Applying Component - CivvisRivalsReport (AddUserInterfaces)"):
        if token.casefold() not in modding.casefold():
            raise ValueError(f"Modding.log has no {token} in this session")
    lua_log = logs / "Lua.log"
    if lua_log.is_file():
        for line in lua_log.read_text(encoding="utf-8-sig", errors="replace").splitlines():
            if "CIVVIS Rivals could not plan" in line or (
                    "Runtime Error" in line and ("CivvisRivals.lua" in line or "CivvisReport.lua" in line)):
                raise ValueError(f"Rivals error in Lua.log: {line}")
    following = set()
    with (logs / "AI_Victories.csv").open(encoding="utf-8-sig", newline="") as f:
        for row in csv.DictReader(f, skipinitialspace=True):
            name = row["Strategy"].strip()
            if name.startswith("CIVVIS_") and name[7:] in PRIORITIES and row["Status"].strip() == "Following":
                following.add((int(row["Player"]), name))
    if not following:
        raise ValueError("No native AI logged Following a CIVVIS strategy")
    return {"native_following": sorted(following)}


def verify(content: Path, cache: Path | None = None, logs: Path | None = None) -> dict:
    payload = files()
    if {p.name for p in content.iterdir()} != set(payload):
        raise ValueError("unexpected or missing files in the subscription")
    hashes = {}
    for name, text in payload.items():
        path = content / name
        if path.is_symlink() or not path.is_file() or path.read_bytes() != text.encode("utf-8"):
            raise ValueError(f"{name} differs from the Rivals build")
        hashes[name] = hashlib.sha256(text.encode("utf-8")).hexdigest()
    result = {"payload_sha256": hashes}
    if cache:
        result.update(_check_cache(cache, payload))
    if logs:
        result.update(_check_logs(logs))
    return result
