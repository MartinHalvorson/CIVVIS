#!/usr/bin/env python3
"""Write Better Balanced Game's numbers as a CIVVIS rules overlay.

The Civilization Players League plays on Better Balanced Game (BBG), a rules
mod made of SQL that edits the game's own database. This tool runs those edits
on a copy of the database, in the order the mod's own manifest gives, projects
the game before and after through ``civ6_fidelity``, and writes each number the
mod changed into ``mods/better-balanced-game/``.

Only a change the mod made is written, so a place where CIVVIS already differs
from the game stays as it is. Afterwards every projection is read again with the
overlay merged in: a number that still differs must be on ``NOT_CARRIED`` with
its reason, or the run fails.

What an ability, a policy card or a belief does is a row of ``Modifiers`` and
is not read here. The report counts what the mod changes there.

Usage::

    git clone --branch 7.5.1 \\
        https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame.git
    python3 tools/civ6_bbg_overlay.py --mod BetterBalancedGame          # write
    python3 tools/civ6_bbg_overlay.py --mod BetterBalancedGame --check  # compare

It needs the compiled database the game leaves in its Cache directory, so no
hosted runner can run it.
"""

from __future__ import annotations

import argparse
import copy
import json
import re
import shutil
import sqlite3
import sys
import tempfile
import xml.etree.ElementTree as ET
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_fidelity as fidelity  # noqa: E402

OUT = fidelity.REPO / "mods" / "better-balanced-game"
MANIFEST = "BetterBalancedGame.modinfo"

# The manifest's steps that wait for a lobby option or another mod. The league
# leaves each of these options at the mod's default, and the victory options'
# defaults name a setting the mod's own lobby page never writes. Every other
# condition asks for the expansion or for a leader the full game has.
OPTIONAL_CRITERIA = frozenset(
    """BBS core_bbcc bbcc_cap standard_bbcc no_rng_bbcc legacy_bbcc CVSetting_1
    CVSetting_2 SVSetting_1 SVSetting_2 DVSetting_1 DVSetting_2 RVSetting_1
    RVSetting_2 TerritorialSetting_1 GlobalSetting_1 GlobalSetting_2
    GlobalSetting_BBG_Legacy Settlers_Sent_Back BBGExpanded_WIP
    BBGExpanded_Release ModManager""".split()
)

# A change CIVVIS has no field for, by table, entry and field (None is any).
UNKNOWN_BOOST = "the engine has no such trigger"
NO_NEIGHBOUR = "a district does not count this neighbour"
DRAWN_COST = "drawn from TechnologyRandomCosts, which the mod leaves alone"
NOT_CARRIED: dict[tuple[str, str | None, str | None], str] = {
    ("Boosts", "nationalism", None): UNKNOWN_BOOST,
    ("Boosts", "steel", "count"): "a building asked for no times is one asked for once",
    **{
        ("Technologies", node, "cost"): DRAWN_COST
        for node in ("advanced_ai", "advanced_power_cells", "cybernetics",
                     "predictive_systems", "seasteads", "smart_materials")
    },
    ("Improvements", "seaside_resort", "tourism_from"): "Tourism from Gold is not modelled",
}


# ---------------------------------------------------------------- the mod's SQL


def steps(mod: Path) -> list[tuple[str, list[str]]]:
    """The manifest's database steps in the order the game runs them."""
    found = []
    actions = ET.parse(mod / MANIFEST).getroot().find("InGameActions")
    for place, action in enumerate(actions if actions is not None else ()):
        if action.tag != "UpdateDatabase":
            continue
        wants = {(entry.text or "").strip() for entry in action.findall("Criteria")}
        if wants & OPTIONAL_CRITERIA:
            continue
        order = int(action.findtext("Properties/LoadOrder") or 0)
        files = [(entry.text or "").strip() for entry in action.iter("File")]
        found.append((order, place, action.get("id") or "", files))
    return [(name, files) for _, _, name, files in sorted(found)]


def statements(sql: str):
    """Each statement of a script, whole, a trigger's own semicolons included."""
    held = ""
    for line in sql.splitlines(True):
        held += line
        if sqlite3.complete_statement(held):
            yield held
            held = ""
    if held.strip():
        yield held


def run_mod(mod: Path, stock: Path, out: Path) -> int:
    """Run the mod on a copy of ``stock``. Returns how many statements ran; one
    that fails stops the run, since the game would have stopped there too."""
    shutil.copyfile(stock, out)
    connection = sqlite3.connect(out, isolation_level=None)
    # The game's own function, called by a trigger for each new type's Hash.
    # Nothing here reads that column; it has to be unlike the others.
    connection.create_function("Make_Hash", 1, lambda name: zlib.crc32(str(name).encode()))
    ran = 0
    try:
        for _, files in steps(mod):
            for name in files:
                script = mod / name
                # The manifest lists three files the mod no longer ships.
                if not script.is_file():
                    print(f"not in the mod: {name}", file=sys.stderr)
                    continue
                for statement in statements(script.read_text(encoding="utf-8-sig")):
                    try:
                        connection.execute(statement)
                    except sqlite3.Error as error:
                        raise SystemExit(f"{name}: {error}\n{statement.strip()[:400]}")
                    ran += 1
    finally:
        connection.close()
    return ran


# --------------------------------------------------------------- what it changed


def whole(value):
    """A number without a needless fraction, sets as sorted lists."""
    if isinstance(value, float) and value.is_integer():
        return int(value)
    if isinstance(value, (set, frozenset, list, tuple)):
        return sorted(value) if isinstance(value, (set, frozenset)) else [whole(v) for v in value]
    if isinstance(value, dict):
        return {key: whole(entry) for key, entry in value.items()}
    return value


def seated_leader(connection: sqlite3.Connection, civ: str, name: str) -> str:
    """The game's id for the leader CIVVIS seats for a civilization."""
    words = set(re.sub(r"[^a-z ]", "", name.lower().replace("-", " ")).split())
    leaders = {
        leader: set(leader.removeprefix("LEADER_").lower().split("_"))
        for (leader,) in connection.execute(
            "select LeaderType from CivilizationLeaders where CivilizationType = ?",
            (f"CIVILIZATION_{civ.upper().replace(' ', '_')}",),
        )
    }
    # Either spelling can be the longer one: Mvemba a Nzinga is LEADER_MVEMBA,
    # and Peter is LEADER_PETER_GREAT.
    found = [leader for leader, spelled in leaders.items() if spelled <= words]
    found = found or [leader for leader, spelled in leaders.items() if words <= spelled]
    if len(found) != 1:
        raise SystemExit(f"{civ}: which leader is {name}? {found}")
    return found[0]


def drop_rules_for_others(database: fidelity.Database, path: Path, ours: Ours) -> None:
    """Keep the adjacency rules that hold for the players CIVVIS seats.

    The game writes a bonus of one leader as a rule for everybody with all the
    others excluded, and a bonus one leader lacks as a rule with that one
    excluded. A unique district is judged by its own leader, and a common one by
    most of them.
    """
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        holders: dict[str, set[str]] = {}
        for trait, leader in connection.execute(
            "select TraitType, LeaderType from LeaderTraits union "
            "select c.TraitType, l.LeaderType from CivilizationTraits c "
            "join CivilizationLeaders l using (CivilizationType)"
        ):
            holders.setdefault(trait, set()).add(leader)
        without: dict[str, set[str]] = {}
        for rule, trait in connection.execute(
            "select YieldChangeId, TraitType from ExcludedAdjacencies"
        ):
            without.setdefault(rule, set()).update(holders.get(trait, ()))
        leaders = connection.execute("select count(*) from CivilizationLeaders").fetchone()[0]
        rows = database.tables["District_Adjacencies"]
        for key, row in list(rows.items()):
            excluded = without.get(row["YieldChangeId"], set())
            district = fidelity.slug(row["DistrictType"], "DISTRICT_")
            civ = ours.file("districts").get(district, {}).get("unique_to")
            if excluded and civ:
                leader = seated_leader(connection, civ, ours.file("civs")[civ]["leader"])
                dropped = leader in excluded
            else:
                dropped = len(excluded) * 2 > leaders
            if dropped:
                del rows[key]
    finally:
        connection.close()


def drop_level_above_ecstatic(database: fidelity.Database) -> None:
    """Take out a happiness level the mod adds over the best one.

    BBG reuses the row of Unhappy for a level from 8 Amenities up, so that the
    game's own menu shows it, and lets Unrest and Displeased close the gap. Its
    rates are Ecstatic's: only two abilities ask whether a city is on it.
    """
    levels = database.tables["Happinesses"]
    best = next(row for row in levels.values() if row["HappinessType"] == "HAPPINESS_ECSTATIC")
    rates = ("GrowthModifier", "NonFoodYieldModifier")
    for key, row in list(levels.items()):
        if float(row.get("MinimumAmenityScore") or 0) <= float(best["MinimumAmenityScore"]):
            continue
        if any(float(row[rate]) != float(best[rate]) for rate in rates):
            raise SystemExit(f"{row['HappinessType']} has rates of its own over Ecstatic")
        del levels[key]


def without_unknown_cards(rows: dict, cards: set[str]) -> dict:
    """``ObsoletePolicies`` as a ruleset without the mod's new cards would have
    it: a card retired by a new one is retired by whatever retires that one."""
    successors: dict[str, set[str]] = {}
    for row in rows.values():
        if later := row.get("ObsoletePolicy"):
            successors.setdefault(row["PolicyType"], set()).add(later)

    def known(card: str, seen: frozenset = frozenset()) -> set[str]:
        found = set()
        for later in successors.get(card, set()) - seen:
            found |= {later} if later in cards else known(later, seen | {later})
        return found

    # The same row can say that a card goes with the last Great Person of a kind.
    kept = {
        key: {field: value for field, value in row.items() if field != "ObsoletePolicy"}
        for key, row in rows.items() if row["PolicyType"] in cards
    }
    for card in sorted(successors.keys() & cards):
        for later in sorted(known(card)):
            kept[card, later, "retires"] = {"PolicyType": card, "ObsoletePolicy": later}
    return kept


def changes(before: dict[str, dict], after: dict[str, dict], every_row: bool = False):
    """(entry, field, new value) for every field the mod changed, in the rows
    both have or in every row."""
    for entry in sorted(set(before) | set(after) if every_row else set(before) & set(after)):
        old, new = before.get(entry, {}), after.get(entry, {})
        for field in sorted(set(old) | set(new)):
            if old.get(field) != new.get(field):
                yield entry, field, whole(new.get(field))


# --------------------------------------------------------- writing it our way


def put(entry: dict, field: str, value) -> None:
    """Set a field, or drop it when the game has nothing there."""
    if value is None or value == "" or value == {} or value == []:
        entry.pop(field, None)
    elif value != entry.get(field, 0 if value == 0 else None) or field in entry:
        entry[field] = value


def put_plunder(entry: dict, value) -> None:
    put(entry, "plunder_type", value[0] if value else None)
    put(entry, "plunder_amount", value[1] if value else None)


def put_land(entry: dict, value) -> None:
    """A lake is a coast tile to the game and a terrain of its own here."""
    land = set(value or ())
    if "coast" in land and "lake" in entry.get("terrain", ()):
        land.add("lake")
    put(entry, "terrain", sorted(land))


class Ours:
    """CIVVIS's rule files, with the mod's numbers written into them."""

    def __init__(self) -> None:
        self.shipped: dict[str, dict] = {}
        self.files: dict[str, dict] = {}

    def file(self, name: str) -> dict:
        if name not in self.files:
            path = fidelity.REPO / "data" / f"{name}.json"
            self.shipped[name] = json.loads(path.read_text(encoding="utf-8"))
            self.files[name] = copy.deepcopy(self.shipped[name])
        return self.files[name]

    def models(self, table: str, entry: str) -> bool:
        """Whether CIVVIS has this row at all."""
        if table == "RandomEvents":
            return True
        if table == "GoodyHuts":
            category, _, subtype = entry.partition("/")
            return subtype in self.file("goody_huts").get(category, {})
        if table in ("Boosts", "ImprovementUpgrades"):
            return self.tree(entry) is not None
        return table not in FILES or entry in self.file(FILES[table])

    def tree(self, node: str) -> str | None:
        return next((tree for tree in ("techs", "civics") if node in self.file(tree)), None)

    def write(self, table: str, entry: str, field: str, value) -> bool:
        """Write one change. False when CIVVIS has nowhere to put it."""
        writer = getattr(self, f"_{table.lower()}", None)
        if writer is not None:
            return writer(entry, field, value)
        if table not in FILES:
            return False
        put(self.file(FILES[table])[entry], field, value)
        return True

    def _globalparameters(self, name: str, _field: str, value) -> bool:
        parameters = self.file("parameters")
        if name.lower() not in parameters:
            return False
        parameters[name.lower()] = value
        return True

    def _happinesses(self, band: str, field: str, value) -> bool:
        put(self.file("parameters")["happiness"][band], field, value)
        return True

    def remove(self, table: str, entry: str) -> bool:
        """Drop a row the mod drops. False when CIVVIS has no such row."""
        if table == "Happinesses":
            rows = self.file("parameters")["happiness"]
        elif table in FILES:
            rows = self.file(FILES[table])
        else:
            return False
        return rows.pop(entry, None) is not None

    def _districts(self, name: str, field: str, value) -> bool:
        entry = self.file("districts")[name]
        put_plunder(entry, value) if field == "plunder" else put(entry, field, value)
        return True

    def _adjacency(self, name: str, field: str, value) -> bool:
        entry = self.file("districts")[name]
        source, _, yield_name = field.rpartition("_")
        if source not in ADJACENCY_KINDS and source not in self.file("districts"):
            return False
        sources = entry.setdefault("adjacency", {})
        kept = {**sources.get(source, {}), yield_name: value or 0}
        put(sources, source, {key: amount for key, amount in kept.items() if amount})
        return True

    def _boosts(self, node: str, field: str, value) -> bool:
        if str(value).startswith("?"):
            return False
        # A trigger asked for once is written without a count.
        boost = self.file(self.tree(node))[node].setdefault("boost", {})
        put(boost, field, None if field == "count" and value in (0, 1) else value)
        return True

    def _goodyhuts(self, name: str, field: str, value) -> bool:
        category, _, subtype = name.partition("/")
        if field == "amount":
            return False
        put(self.file("goody_huts")[category][subtype], field, value)
        return True

    def _resources(self, name: str, field: str, value) -> bool:
        entry = self.file("resources")[name]
        put_land(entry, value) if field == "terrain" else put(entry, field, value)
        return True

    def _improvements(self, name: str, field: str, value) -> bool:
        entry = self.file("improvements")[name]
        if field == "plunder":
            put_plunder(entry, value)
        elif field == "housing":
            # The game counts an improvement's Housing in halves.
            put(entry, field, whole((value or 0) / 2))
        elif field == "terrain":
            put_land(entry, value)
        elif field == "feature":
            gated = set(entry.get("feature_after_civic", ()))
            put(entry, field, sorted(set(value or ()) - gated))
        elif field == "tourism_from":
            if value and value not in fidelity.TOURISM_EFFECTS:
                return False
            effects = entry.setdefault("effects", {})
            for source, effect in fidelity.TOURISM_EFFECTS.items():
                put(effects, effect, 1 if source == value else None)
        else:
            put(entry, field, value if value is not False else None)
        return True

    def _improvementupgrades(self, node: str, field: str, value) -> bool:
        grants = self.file("tree_effects")[self.tree(node)]
        if value or node in grants:
            put(grants.setdefault(node, {}), field, value or None)
        return True

    def _wonders(self, name: str, field: str, value) -> bool:
        entry = self.file("wonders")[name]
        effects = entry.get("effects", {})
        if field == "flat_only":
            put(entry, "hills", False if value else None)
        elif field in ("yields", "regional_range") and "regional_faith" in effects:
            # Jebel Barkal's Faith for the cities around it is an effect here.
            if value:
                return False
            effects.pop("regional_faith" if field == "yields" else "regional_faith_range", None)
        else:
            put(entry, field, value)
        return True

    def _policies(self, name: str, field: str, value) -> bool:
        cards = self.file("policies")
        if field == "replaces":
            value = value[0] if value and len(value) == 1 else value
        put(cards[name], field, value)
        return True

    def _randomevents(self, name: str, field: str, value) -> bool:
        kind, _, severity = name.partition(":")
        kind, _, wonder = kind.partition("@")
        at = int(severity) - 1
        if field.startswith("per_game_"):
            setting = fidelity.RANDOM_EVENT_SETTINGS.index(field.removeprefix("per_game_").upper())
            # The mod deletes the row of an event that no longer happens.
            rate = float(value or 0)
            if kind in fidelity.RANDOM_EVENT_PARAMETERS:
                # One list for every severity: the check fails if they part.
                self.file("parameters")[fidelity.RANDOM_EVENT_PARAMETERS[kind]][setting] = int(rate)
                return True
            event = self.file("disasters")[kind]
            tiers = event["natural_wonders"][wonder] if wonder else event["per_intensity_tiers"]
            tiers[setting][at] = rate
            return True
        if kind in fidelity.RANDOM_EVENTS_BY_RATE:
            return False
        event = self.file("disasters")[kind]
        rows = event["wonder_rows"][wonder] if wonder else event
        if field in fidelity.RANDOM_EVENT_DAMAGES.values() and at < len(rows.get("damage", ())):
            put(rows["damage"][at], field, float(value) if value else None)
            return True
        return False


# Which file holds a table's rows. The fields are the file's own unless
# ``Ours`` has a writer for the table.
FILES = {
    "Units": "units",
    "Technologies": "techs",
    "Civics": "civics",
    "Buildings": "buildings",
    "Districts": "districts",
    "Adjacency": "districts",
    "GreatPeople": "great_people",
    "Terrains": "terrains",
    "Features": "features",
    "Resources": "resources",
    "Improvements": "improvements",
    "Wonders": "wonders",
    "Policies": "policies",
    "Governments": "governments",
    "Projects": "projects",
    "Promotions": "promotions",
}

# What a district can be next to, besides another district
# (``Rules::adjacency_count_of``).
ADJACENCY_KINDS = frozenset(
    """self river mountain forest rainforest natural_wonder reef
    great_barrier_reef geothermal_fissure pamukkale district city_center wonder
    coast_resource strategic_resource luxury_resource resource mine quarry
    lumber_mill plantation farm""".split()
)


# Neighbours the mod's rules name and the engine has no count for: the Nubian
# Pyramid, an oasis, and single Natural Wonders.
UNCOUNTED_NEIGHBOURS = frozenset(
    """nubian_pyramid oasis eyjafjallajokull kilimanjaro matterhorn
    mount_everest roraima torres_del_paine vesuvius yosemite
    zhangye_danxia""".split()
)

# Tables whose rows are fields of a technology or civic: one that appears or
# goes is a change to a node both rulesets have.
NODE_TABLES = frozenset(("Boosts", "ImprovementUpgrades"))


def overlay_of(shipped, changed):
    """The smallest overlay that turns one file into the other: objects merge,
    null removes, anything else replaces (``crates/civvis-rules/src/mods.rs``)."""
    out = {}
    for key in sorted(set(shipped) | set(changed)):
        if key not in changed:
            out[key] = None
        elif key not in shipped:
            out[key] = changed[key]
        elif isinstance(shipped[key], dict) and isinstance(changed[key], dict):
            if part := overlay_of(shipped[key], changed[key]):
                out[key] = part
        elif shipped[key] != changed[key]:
            out[key] = changed[key]
    return out


def reason(table: str, entry: str, field: str) -> str | None:
    if table == "Adjacency" and field.rpartition("_")[0] in UNCOUNTED_NEIGHBOURS:
        return NO_NEIGHBOUR
    for key in ((table, entry, field), (table, entry, None), (table, None, None)):
        if key in NOT_CARRIED:
            return NOT_CARRIED[key]
    return None


# --------------------------------------------------------------------- the run


def build(mod: Path, stock_path: Path, modded_path: Path):
    """(files, report lines, problems) for the mod on this database."""
    statements_run = run_mod(mod, stock_path, modded_path)
    stock = fidelity.load_cache_database(stock_path)
    modded = fidelity.load_cache_database(modded_path)
    ours, problems = Ours(), []
    drop_rules_for_others(stock, stock_path, ours)
    drop_rules_for_others(modded, modded_path, ours)
    modded.tables["ObsoletePolicies"] = without_unknown_cards(
        modded.tables["ObsoletePolicies"],
        {f"POLICY_{name.upper()}" for name in ours.file("policies")},
    )
    drop_level_above_ecstatic(modded)
    written: dict[str, int] = {}
    left: dict[str, list[str]] = {}
    new_rows: dict[str, list[str]] = {}
    for (table, _, before), (_, _, after) in zip(fidelity.audits(stock), fidelity.audits(modded)):
        for entry, field, value in changes(before, after, table in NODE_TABLES):
            why = reason(table, entry, field)
            if why is None and not ours.models(table, entry):
                why = "CIVVIS does not have it"
            if why is None and ours.write(table, entry, field, value):
                written[table] = written.get(table, 0) + 1
            elif why is None:
                problems.append(f"{table} {entry} {field}: nowhere to write {value!r}")
            else:
                left.setdefault(f"{table}: {why}", []).append(f"{entry} {field}")
        if table in NODE_TABLES:
            continue
        if added := sorted(set(after) - set(before)):
            new_rows[table] = added
        for entry in sorted(set(before) - set(after)):
            if ours.remove(table, entry):
                written[table] = written.get(table, 0) + 1

    # Read the result again the way the audit reads the shipped files.
    shipped_reader = fidelity.load_ours
    fidelity.load_ours = lambda name: ours.files.get(name) or shipped_reader(name)
    try:
        for audit in fidelity.audits(modded):
            result = fidelity.compare(*audit)
            for row in result["divergences"]:
                if reason(row["table"], row["entry"], row["field"]) is None:
                    problems.append(
                        "{table} {entry} {field}: {ours} is not {theirs}".format(**row)
                    )
    finally:
        fidelity.load_ours = shipped_reader

    files = {
        name: part
        for name in sorted(ours.files)
        if (part := overlay_of(ours.shipped[name], ours.files[name]))
    }
    report = [f"{statements_run} statements, {sum(written.values())} numbers written"]
    report += [f"  {table}: {count}" for table, count in written.items()]
    report += [f"not carried, {why}: {', '.join(rows)}" for why, rows in left.items()]
    report += [f"new in {table}: {', '.join(rows)}" for table, rows in new_rows.items()]
    report.append(modifier_report(stock_path, modded_path))
    return files, report, problems


def modifier_report(stock: Path, modded: Path) -> str:
    """What the mod changes in the rows that say what things do."""
    connection = sqlite3.connect(f"file:{modded}?mode=ro", uri=True)
    try:
        connection.execute("attach database ? as stock", (f"file:{stock}?mode=ro",))
        count = lambda sql: connection.execute(f"select count(*) from ({sql})").fetchone()[0]
        added = count("select ModifierId from Modifiers except select ModifierId from stock.Modifiers")
        gone = count("select ModifierId from stock.Modifiers except select ModifierId from Modifiers")
        changed = count(
            "select distinct a.ModifierId from ModifierArguments a join stock.ModifierArguments b "
            "on a.ModifierId = b.ModifierId and a.Name = b.Name where a.Value is not b.Value"
        )
    finally:
        connection.close()
    return f"modifiers, not read here: {added} new, {gone} removed, {changed} with another value"


def text(value) -> str:
    return json.dumps(value, indent=2, sort_keys=True, ensure_ascii=False) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--mod", required=True, type=Path, help="a checkout of the mod")
    parser.add_argument("--cache", help="the game's compiled database; found when left out")
    parser.add_argument("--check", action="store_true", help="compare with the committed overlay")
    args = parser.parse_args()
    stock = fidelity.find_cache_database(args.cache)
    if stock is None:
        print("no compiled gameplay database found; pass --cache <path>", file=sys.stderr)
        return 2
    with tempfile.TemporaryDirectory() as scratch:
        files, report, problems = build(args.mod, stock, Path(scratch) / "modded.sqlite")
    print("\n".join(report))
    for problem in problems:
        print(f"PROBLEM {problem}", file=sys.stderr)
    if problems:
        return 1
    stale = [
        name for name, part in files.items()
        if not (OUT / f"{name}.json").is_file()
        or (OUT / f"{name}.json").read_text(encoding="utf-8") != text(part)
    ]
    extra = sorted(
        path.stem for path in OUT.glob("*.json")
        if path.stem != "mod" and path.stem not in files
    )
    if args.check:
        if stale or extra:
            print(f"differs from the mod: {', '.join(stale + extra)}", file=sys.stderr)
        return 1 if stale or extra else 0
    OUT.mkdir(parents=True, exist_ok=True)
    for name in stale:
        (OUT / f"{name}.json").write_text(text(files[name]), encoding="utf-8")
    if extra:
        print(f"no longer needed: {', '.join(extra)}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
