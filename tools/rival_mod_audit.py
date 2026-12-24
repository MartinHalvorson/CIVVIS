#!/usr/bin/env python3
"""What an AI mod hands only its AI players, read off the game's own database.

The mod's files are applied, at the mod's default settings, to a copy of a
gameplay database the game wrote, as the game applies them: its actions in
`LoadOrder`, each under its criteria. Then every `Modifiers` row the mod added or
changed is followed to what it asks of the player. A row that asks for "not a
person" is the AI's alone. `docs/CHEAT_SCALE.md` counts a mod's stars from this
list, and `civ6_control/rival_fair.json` holds it for the two RHAI releases (v5 at
the setting above, the one our copy fixes).

    python3 tools/rival_mod_audit.py rhai-5             what RHAI v5 gives its AI
    python3 tools/rival_mod_audit.py rhai-5-fair        ... and our copy: nothing
    python3 tools/rival_mod_audit.py rhai-5 --ids       the row names, as JSON
    python3 tools/rival_mod_audit.py rhai-5 --ids --set RH_AI_CONFIG_MP_COMPAT=2
                                                        ... at another of its settings

It answers 1 when it finds a bonus, so a built copy can be checked by a script.
`--db` names the database, by default the one the last launched game left
(`DebugGameplay.sqlite`). It must be a game's without the mod: a mod's
`UpdateDatabase` files are in it otherwise. Scripts are not read: what a mod's Lua
does for the AI has to be read by a person.

Three kinds of AI-only row are not bonuses and are left out of the list:

- diplomacy (how much one AI likes another);
- what only narrows the AI's choices (a unit it may not build, ground it may not
  improve) or feeds a yield nobody collects (`RH_YIELD_LAST_RESORT`);
- a row nobody can meet, written to steer the AI: before Medieval with a civic of
  the Future era.
"""

from __future__ import annotations

import argparse
import collections
import json
import re
import shutil
import sqlite3
import sys
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import civ6_env  # noqa: E402
from civ6_control import rival_mods  # noqa: E402

SPEEDS = ("ONLINE", "QUICK", "STANDARD", "EPIC", "MARATHON")
#: The mods' own setup options at their defaults, by configuration ID.
DEFAULTS = {
    "RH_AI_SETTINGS": "1", "RH_AI_CONFIG_STARTING_UNITS": "0", "RH_AI_CONFIG_EARLY_AGG": "0",
    "RH_AI_CONFIG_MP_COMPAT": "0", "RH_AI_CONFIG_LATE_STRATEGICS": "1",
    "RH_AI_CONFIG_SIEGE_MOVE_SHOOT": "1", "RH_AI_CONFIG_CITY_ASSAULT": "0",
}
NOT_A_PERSON = "NOT PLAYER_IS_HUMAN"
_BOOL = {"true": "1", "false": "0"}


def _value(text: str | None) -> str:
    text = (text or "").strip()
    return _BOOL.get(text.lower(), text)


def _fields(row, skip=()) -> dict[str, str]:
    """A row's columns, written as attributes, as child elements, or both."""
    if row is None:
        return {}
    return {**{key: _value(value) for key, value in row.attrib.items()},
            **{child.tag: _value(child.text) for child in row if child.tag not in skip}}


class Modinfo:
    """A mod's database actions, for one setup of the game."""

    def __init__(self, path: Path, config: dict[str, str]):
        self.root, self.config = path.parent, config
        self.tree = ET.parse(path).getroot()
        self.criteria = {c.get("id"): c for c in self.tree.iter("Criteria") if c.get("id")}

    def _met(self, test) -> bool:
        text = (test.text or "").strip()
        if test.tag == "GameCoreInUse":
            return text == "Expansion2"
        if test.tag == "RuleSetInUse":
            return "RULESET_EXPANSION_2" in text
        if test.tag == "ModInUse":
            return False
        if test.tag in ("LeaderPlayable", "AlwaysMet"):
            return True         # every leader's files, so none is missed
        if test.tag == "ConfigurationValueMatches":
            return self.config.get(_value(test.findtext("ConfigurationId"))) == _value(test.findtext("Value"))
        raise ValueError(f"unknown criterion {test.tag}")

    def _holds(self, name: str) -> bool:
        block = self.criteria[name]
        tests = [self._met(test) for test in block]
        return (any(tests) if block.get("any") in ("1", "true") else all(tests)) if tests else True

    def files(self) -> list[Path]:
        """The database files, in the order the game applies them."""
        actions = []
        for order, action in enumerate(self.tree.find("InGameActions")):
            if action.tag != "UpdateDatabase":
                continue
            names = [action.get("criteria")] if action.get("criteria") else []
            names += [c.text.strip() for c in action.findall("Criteria")]
            if all(self._holds(name) for name in names):
                load = int(action.findtext("Properties/LoadOrder") or 0)
                actions.append((load, order, [f.text.strip().replace("\\", "/") for f in action.iter("File")]))
        have = {p.relative_to(self.root).as_posix().lower(): p for p in self.root.rglob("*") if p.is_file()}
        return [have[name.lower()] for _, _, names in sorted(actions) for name in names]


def _statements(sql: str):
    held = ""
    for part in re.split("(;)", sql):
        held += part
        if part == ";" and sqlite3.complete_statement(held):
            yield held
            held = ""
    if held.strip():
        yield held + ";"


def _apply_xml(db: sqlite3.Connection, text: str) -> None:
    # Two of RHAI v3's files are not well formed (`</Tag/>`, `/-->`). Whether
    # the game reads them is not known, so what they would add is counted.
    text = re.sub(r"<!--.*?-->", "", text, flags=re.S).strip()
    text = re.sub(r"(</\w+)/>", r"\1>", text).replace("/-->", "/>")
    for table in ET.fromstring(text.encode("utf-8")):
        for row in table:
            if row.tag == "Update":
                put, where = _fields(row.find("Set")), _fields(row.find("Where"))
                db.execute(f"UPDATE {table.tag} SET {','.join(k + '=?' for k in put)}"
                           + (f" WHERE {' AND '.join(k + '=?' for k in where)}" if where else ""),
                           [*put.values(), *where.values()])
                continue
            named = _fields(row)
            if row.tag == "Delete":
                db.execute(f"DELETE FROM {table.tag}"
                           + (f" WHERE {' AND '.join(k + '=?' for k in named)}" if named else ""),
                           list(named.values()))
                continue
            verb = {"Row": "INSERT", "Replace": "INSERT OR REPLACE", "InsertOrIgnore": "INSERT OR IGNORE"}[row.tag]
            db.execute(f"{verb} INTO {table.tag} ({','.join(named)}) VALUES ({','.join('?' * len(named))})",
                       list(named.values()))


def apply(db: sqlite3.Connection, modinfo: Path, config: dict[str, str]) -> int:
    """Apply a mod's database files; how many. A file that fails raises."""
    db.create_function("Make_Hash", 1, lambda text: hash(text) & 0xFFFFFFFF)
    files = Modinfo(modinfo, config).files()
    for path in files:
        text = path.read_text(encoding="utf-8-sig", errors="replace")
        try:
            if path.suffix.lower() == ".sql":
                for statement in _statements(text):
                    db.execute(statement)
            else:
                _apply_xml(db, text)
        except (sqlite3.Error, ET.ParseError) as error:
            if "not an error" not in str(error):
                raise RuntimeError(f"{path.name}: {error}") from error
    return len(files)


class Rules:
    """A database's modifiers, each with what it asks for and what carries it."""

    def __init__(self, db: sqlite3.Connection):
        def rows(sql):
            return db.execute(sql).fetchall()

        self.rows = {r[0]: r[1:] for r in rows("SELECT ModifierId, ModifierType, OwnerRequirementSetId, "
                                               "SubjectRequirementSetId, RunOnce, Permanent FROM Modifiers")}
        self.effects = dict(rows("SELECT ModifierType, EffectType FROM DynamicModifiers"))
        self.arguments: dict = collections.defaultdict(dict)
        for name, key, value, extra in rows("SELECT ModifierId, Name, Value, Extra FROM ModifierArguments"):
            self.arguments[name][key] = value if extra is None else f"{value}|{extra}"
        self.any = {r[0] for r in rows("SELECT RequirementSetId FROM RequirementSets "
                                       "WHERE RequirementSetType LIKE '%ANY%'")}
        self.sets, self.wants = collections.defaultdict(list), collections.defaultdict(dict)
        for name, requirement in rows("SELECT RequirementSetId, RequirementId FROM RequirementSetRequirements"):
            self.sets[name].append(requirement)
        for name, key, value in rows("SELECT RequirementId, Name, Value FROM RequirementArguments"):
            self.wants[name][key] = value
        self.kinds = {r[0]: r[1:] for r in rows("SELECT RequirementId, RequirementType, Inverse FROM Requirements")}
        #: Who carries a modifier: the row attaching it, or a modifier that does.
        self.carried, self.by = collections.defaultdict(set), collections.defaultdict(set)
        for (table,) in rows("SELECT name FROM sqlite_master WHERE type = 'table'"):
            if table in ("Modifiers", "ModifierArguments", "ModifierStrings") or "Stash" in table:
                continue
            columns = [r[1] for r in rows(f'PRAGMA table_info("{table}")')]
            if "ModifierId" in columns:
                for row in rows(f'SELECT * FROM "{table}"'):
                    named = dict(zip(columns, row))
                    self.carried[named.pop("ModifierId")].add((table, *(str(v) for v in named.values() if v is not None)))
        for name, arguments in self.arguments.items():
            if arguments.get("ModifierId"):
                self.by[arguments["ModifierId"]].add(name)

    def asks(self, name: str | None, depth: int = 0) -> list[str]:
        """What a requirement set asks for, in words."""
        out = []
        for requirement in self.sets.get(name, ()) if depth < 6 else ():
            kind, inverse = self.kinds.get(requirement, ("?" + requirement, 0))
            wants = self.wants.get(requirement, {})
            if kind == "REQUIREMENT_REQUIREMENTSET_IS_MET":
                inner = self.asks(wants.get("RequirementSetId"), depth + 1)
                out += [f"NOT ({' & '.join(inner)})"] if inverse else inner
            else:
                out.append(("NOT " if inverse else "") + kind.replace("REQUIREMENT_", "")
                           + (f"({', '.join(map(str, wants.values()))})" if wants else ""))
        return [" or ".join(out)] if name in self.any and len(out) > 1 else out

    def gate(self, name: str, seen: tuple = ()) -> list[str]:
        """Everything asked on the way to a modifier: its own sets and those of
        the modifiers that attach it."""
        row = self.rows.get(name)
        out = self.asks(row[1]) + self.asks(row[2]) if row else []
        for carrier in sorted(self.by.get(name, set()) - set(seen)):
            out += self.gate(carrier, (*seen, name))
        return list(dict.fromkeys(out))

    def effect(self, name: str) -> str:
        kind = self.rows[name][0]
        return (self.effects.get(kind) or kind).replace("EFFECT_", "")

    def signature(self, name: str) -> tuple:
        return (self.rows[name], sorted(self.arguments[name].items()), self.gate(name), self.carried[name])


def nobody(gate: list[str]) -> bool:
    """Whether no player ever meets this: both a person and not one, or not yet
    Medieval with the last civic or tech, or an era before the first."""
    text = " ".join(gate)
    return (("PLAYER_IS_HUMAN" in gate and NOT_A_PERSON in gate)
            or "NOT PLAYER_ERA_AT_LEAST(ERA_ANCIENT)" in gate
            or ("NOT PLAYER_ERA_AT_LEAST" in text and ("CIVIC_FUTURE_CIVIC" in text or "TECH_FUTURE_TECH" in text)))


def bonuses(before: Rules, after: Rules) -> dict[str, dict]:
    """The rows only an AI player gets that `before` did not have."""
    out = {}
    for name in after.rows:
        if name in before.rows and after.signature(name) == before.signature(name):
            continue
        gate, effect = after.gate(name), after.effect(name)
        if NOT_A_PERSON not in gate or nobody(gate):
            continue
        if ("DIPLOMA" in effect or effect == "ADJUST_PLAYER_UNIT_BUILD_DISABLED"
                or "RH_YIELD_LAST_RESORT" in after.arguments[name].values()):
            continue
        out[name] = {"effect": effect, "arguments": dict(after.arguments[name]),
                     "asks": [g for g in gate if g != NOT_A_PERSON],
                     "attached": bool(after.carried[name] or after.by[name])}
    return out


def starting_units(db: sqlite3.Connection) -> collections.Counter:
    """AI-only units handed out with an era's start or a district."""
    return collections.Counter(map(tuple, db.execute(
        "SELECT Unit, Era, District, Quantity, OnDistrictCreated, MinDifficulty FROM MajorStartingUnits "
        "WHERE AiOnly = 1")))


def audit(name: str, database: Path, speeds=SPEEDS, root: Path | None = None,
          settings: dict[str, str] | None = None) -> tuple[dict, int, int]:
    """`(AI-only rows, AI-only starting units, files applied)` over the speeds."""
    mod = rival_mods.REGISTRY[name]
    root = root or rival_mods.source_dir(name)
    # v5 as we build it sets its own option; the default here is what it writes.
    config = {**DEFAULTS, **({"RH_AI_CONFIG_MP_COMPAT": "2"} if mod.base else {}), **(settings or {})}
    found, units, applied = {}, 0, 0
    with sqlite3.connect(f"file:{database}?mode=ro", uri=True) as clean:
        before, given = Rules(clean), starting_units(clean)
        if clean.execute("SELECT 1 FROM Modifiers WHERE ModifierId LIKE 'RH\\_%' ESCAPE '\\'").fetchone():
            raise ValueError(f"{database} already has RHAI in it: name a game's without it (--db)")
    for speed in speeds:
        with tempfile.TemporaryDirectory(prefix="civvis-mod-audit-") as scratch:
            copy = Path(scratch) / "gameplay.sqlite"
            shutil.copy(database, copy)
            db = sqlite3.connect(copy)
            try:
                applied = apply(db, root / mod.modinfo, {**config, "GAME_SPEED_TYPE": f"GAMESPEED_{speed}"})
                for row, said in bonuses(before, Rules(db)).items():
                    found.setdefault(row, said)
                units = max(units, sum((starting_units(db) - given).values()))
            finally:
                db.close()
    return found, units, applied


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("name", choices=sorted(rival_mods.REGISTRY))
    ap.add_argument("--db", type=Path, help="a gameplay database without the mod")
    ap.add_argument("--root", type=Path, help="read the mod's files here instead of the fetched ones")
    ap.add_argument("--speed", choices=SPEEDS, action="append", help="only this speed (default: all)")
    ap.add_argument("--set", action="append", default=[], metavar="ID=VALUE", help="one of the mod's setup options")
    ap.add_argument("--ids", action="store_true", help="print the rows' names as JSON")
    args = ap.parse_args(argv)
    database = args.db or civ6_env.user_dir() / "Cache" / "DebugGameplay.sqlite"
    found, units, applied = audit(args.name, database, args.speed or SPEEDS, args.root,
                                  dict(option.split("=", 1) for option in args.set))
    if args.ids:
        print(json.dumps(sorted(found), indent=1))
        return int(bool(found or units))
    for row, said in sorted(found.items(), key=lambda item: (item[1]["effect"], item[0])):
        print(f"{said['effect']} | {row} | {said['arguments']} | {' & '.join(said['asks'])}"
              + ("" if said["attached"] else " | carried by nothing"))
    print(f"{args.name}: {applied} database files, {len(found)} AI-only rows, {units} AI-only starting-unit rows")
    return int(bool(found or units))


if __name__ == "__main__":
    sys.exit(main())
