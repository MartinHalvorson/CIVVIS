#!/usr/bin/env python3
"""Write what Civilization VI's two older rule sets do otherwise as CIVVIS overlays.

CIVVIS plays by Gathering Storm. The Steam mod's rivals also play games started
under Rise and Fall and under Standard Rules, where a good part of that does not
exist: no Buttress and no Refining, no stock of Iron or Oil that a unit is paid
from, no Exoplanet Expedition at the end of the space race. This tool builds the
game's own database for each rule set from the files of the installed game, reads
it through ``civ6_fidelity`` as the audit does, and writes every difference from
Gathering Storm into ``mods/rise-and-fall/`` and ``mods/standard-rules/``.

What a rule set does not have is removed, so nothing plans with it. What CIVVIS
has no row for is on ``LEFT_OUT`` with its reason.

Usage::

    python3 tools/civ6_older_rules_overlay.py            # write both
    python3 tools/civ6_older_rules_overlay.py --check    # compare

It needs an installed Civilization VI with both expansions, so no hosted runner
can run it.
"""

from __future__ import annotations

import argparse
import dataclasses
import re
import sqlite3
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_ability_values as ability_values  # noqa: E402
import civ6_bbg_overlay as bbg  # noqa: E402
import civ6_congress as congress  # noqa: E402
import civ6_env  # noqa: E402
import civ6_fidelity as fidelity  # noqa: E402
from civ6_control.rivals import play  # noqa: E402

NEWEST = "RULESET_EXPANSION_2"
RULE_SETS = {
    "RULESET_EXPANSION_1": (
        "rise-and-fall",
        "Rise and Fall",
        "Civilization VI under the Rise and Fall rules, as far as they are data: what Gathering "
        "Storm added is gone, and what it changed has its old numbers.",
    ),
    "RULESET_STANDARD": (
        "standard-rules",
        "Standard Rules",
        "Civilization VI under the rules of the base game, as far as they are data: what both "
        "expansions added is gone, and what they changed has its old numbers.",
    ),
}
MODS = fidelity.REPO / "mods"

# Tables whose rows are ours to rewrite, and of those the ones from which a row
# the rule set does not have is removed.
CARRIED = frozenset(
    """Units Technologies Civics Buildings Districts Adjacency Boosts GlobalParameters
    Happinesses Resources Features Improvements ImprovementUpgrades Wonders Policies
    Governments Projects GreatPeople GoodyHuts Abilities UnitProductionCards""".split()
)
REMOVED = frozenset(
    """Units Technologies Civics Buildings Districts Improvements Wonders Policies
    Governments Projects""".split()
)
# Fields the engine reads from the board of the running game, or not at all.
LEFT_OUT = {
    ("Resources", "feature"): "where a map puts it; the game has its map",
    ("Resources", "terrain"): "where a map puts it; the game has its map",
    ("Resources", "frequency"): "where a map puts it; the game has its map",
    ("Improvements", "feature"): "the game says where a Builder may work",
    ("Improvements", "tourism_from"): "Tourism from Gold is not modelled",
    ("Buildings", "rock_concert_tourism"): "nobody gives a concert",
    ("Policies", "only_under"): "the game offers a card or does not",
}


CIV_NAMES = {"Ottoman": "Ottomans"}
# What a rule set has no use for when it lacks a system, by the system's own table.
# Without electric power a Factory is what it says it is.
SYSTEMS = {
    # Gathering Storm brought carbon dioxide, disasters and Diplomatic Favor with it.
    "Buildings_XP2": re.compile(
        r"power|powered_\w+|power_\w+|full_power_\w+|\w+_per_power|\w*renewable_\w+|reactor_\w+"
        r"|\w*co2_\w+|disaster_\w+|drought_\w+|diplomatic_favor\w*|favor_per_broadcast_center"
        r"|spaceport_power"
    ),
    # Loyalty, Governors and the ages.
    "Governors": re.compile(r"\w*loyalty\w*|governor_\w+|no_governor_\w+|golden_\w+"),
}
# Fields of a building, a card and so on that are not effects and stay.
NO_EFFECTS = frozenset(("power_plant_production", "governor_titles"))
# Cards the older rule sets have and Gathering Storm does not, and cards that
# pay without the conditions it gave them, in our words for what they do. A * is
# every specialty district.
CARDS = {
    "arsenal_of_democracy": {
        "allied_suzerain_trade_food": ability_values.by("ARSENALOFDEMOCRACY_TRADEROUTEFOODFROMALLY"),
        "allied_suzerain_trade_production":
            ability_values.by("ARSENALOFDEMOCRACY_TRADEROUTEPRODUCTIONFROMALLY"),
    },
    "meritocracy": {
        "city_yield_with:*:culture": ability_values.by("MERITOCRACY_DISTRICTCULTURE"),
    },
    "patriotic_war": {},
    "police_state": {
        "city_amenities": ability_values.by("POLICESTATE_LOSEAMENITY"),
        "enemy_spy_level": ability_values.by("POLICESTATE_SPYDEFENSE", scale=-1),
    },
    "sack": {},
    "free_market": {
        "commercial_building_gold_pct": ability_values.by(
            "FREEMARKET_DOUBLEMARKET", "FREEMARKET_DOUBLEBANK", "FREEMARKET_DOUBLESTOCKEXCHANGE"
        ),
    },
    "grand_opera": {
        "theater_building_culture_pct": ability_values.by(
            "GRANDOPERA_DOUBLEAMPHITHEATER", "GRANDOPERA_DOUBLEMUSEUMART",
            "GRANDOPERA_DOUBLEBROADCASTCENTER",
        ),
    },
    "rationalism": {
        "campus_building_science_pct": ability_values.by(
            "RATIONALISM_DOUBLELIBRARY", "RATIONALISM_DOUBLEUNIVERSITY",
            "RATIONALISM_DOUBLERESEARCHLABS",
        ),
    },
    "simultaneum": {
        "holy_site_building_faith_pct": ability_values.by(
            "SIMULTANEUM_DOUBLESHRINE", "SIMULTANEUM_DOUBLETEMPLE"
        ),
    },
}
# Where effects stand.
SYSTEM_FILES = (
    "beliefs", "buildings", "civs", "districts", "governments", "improvements", "policies",
    "projects", "tree_effects", "wonders",
)
# Rows of ``GlobalParameters`` the engine has a default for and no row.
UNWRITTEN = ("SCIENCE_PERCENTAGE_YIELD_PER_POP",)
# Numbers that are written in the engine's source.
ENGINE_CONSTANTS = {
    "TOURISM_TOURISM_TO_MOVE_CITIZEN": "the game says how many tourists a rival has",
}


def database_of(assets: Path, ruleset: str, folder: Path):
    """The game's own database under ``ruleset``, with every civilization pack,
    as the audit reads one, and the civilizations it has."""
    connection = play.rules(assets, ruleset, None).db
    connection.commit()
    path = folder / f"{ruleset}.sqlite"
    copy = sqlite3.connect(path)
    connection.backup(copy)
    copy.close()
    civs = {
        fidelity.slug(name, "CIVILIZATION_").replace("_", " ").title()
        for (name,) in connection.execute(
            "select CivilizationType from Civilizations "
            "where StartingCivilizationLevelType = 'CIVILIZATION_LEVEL_FULL_CIV'"
        )
    }
    database = fidelity.load_cache_database(path, require_gathering_storm=ruleset == NEWEST)
    return database, path, civs


def fill(older: fidelity.Database) -> None:
    """Make an older database readable for the projections of the newest one: a
    table it does not have is empty."""
    for table in fidelity.TABLE_KEYS:
        older.tables.setdefault(table, {})


def worth(tables, held, ability, eras, card=None):
    """An ability's number where some of what it names does not exist: Limes
    hurries the Tsikhe only in rule sets that have one."""
    kept = [
        at for at, name in enumerate(ability.modifiers)
        if (name,) in tables["Modifiers"] or (name,) in tables["Requirements"] or ability.tagged
    ]
    if kept and len(kept) < len(ability.modifiers):
        scale = ability.scale
        ability = dataclasses.replace(
            ability,
            modifiers=tuple(ability.modifiers[at] for at in kept),
            scale=tuple(scale[at] for at in kept) if isinstance(scale, tuple) else scale,
        )
    return bbg_worth(tables, held, ability, eras, card)


bbg_worth = ability_values.worth


def write_cards(older: fidelity.Database, ours: bbg.Ours) -> int:
    """Write ``CARDS`` as far as the rule set has them. Its cards that pay for
    Campus and other buildings ask nothing of the city, which is a least
    population and a least adjacency of 0 (``requires_…`` in abilities.json)."""
    eras = [row["EraType"] for row in older.tables["Eras"].values()]
    held = ability_values.attachments(older.tables)
    specialties = [
        name for name, district in ours.file("districts").items()
        if district.get("specialty", True) and not district.get("replaces")
    ]
    count = 0
    for name, effects in CARDS.items():
        for effect, ability in effects.items():
            if any(modifier in held for modifier in ability.modifiers):
                value = bbg.whole(worth(older.tables, held, ability, eras))
                pays = ours.file("policies")[name].setdefault("effects", {})
                for district in specialties if "*" in effect else ("",):
                    pays[effect.replace("*", district)] = value
                    count += 1
    return count


# The game's tables that say whose place a unique unit, building or district takes.
REPLACES = {
    "units": ("UnitReplaces", "CivUniqueUnitType", "ReplacesUnitType", "UNIT_"),
    "buildings": ("BuildingReplaces", "CivUniqueBuildingType", "ReplacesBuildingType", "BUILDING_"),
    "districts": ("DistrictReplaces", "CivUniqueDistrictType", "ReplacesDistrictType", "DISTRICT_"),
}


def write_replaced(stock_path: Path, older_path: Path, ours: bbg.Ours) -> int:
    """Whose place a unique takes: Egypt's Chariot Archer took the Heavy Chariot's
    once, and a Winged Hussar nobody's before there were Cuirassiers."""
    count = 0
    for file, (table, unique, common, prefix) in REPLACES.items():
        query = f"select {unique}, {common} from {table}"
        before, after = (
            {fidelity.slug(own, prefix): fidelity.slug(other, prefix) for own, other in rows_of(path, query)}
            for path in (stock_path, older_path)
        )
        for name, entry in ours.file(file).items():
            if before.get(name) != after.get(name):
                bbg.put(entry, "replaces", after.get(name))
                count += 1
    return count


def write_gifts(older_path: Path, ours: bbg.Ours) -> int:
    """The unit a Great Person brings, where it is another one: Samori Toure's
    were Infantry before there were Spec Ops."""
    brought = {
        fidelity.slug(person, "GREAT_PERSON_INDIVIDUAL_"): fidelity.slug(unit, "UNIT_")
        for person, unit in rows_of(
            older_path,
            "select GreatPersonIndividualType, Value from GreatPersonIndividualActionModifiers "
            "join ModifierArguments using (ModifierId) where Name = 'UnitType'",
        )
    }
    count = 0
    for name, person in ours.file("great_people").items():
        unit = person.get("gifts", {}).get("unit")
        if unit and brought.get(name, unit) != unit:
            person["gifts"]["unit"] = brought[name]
            count += 1
    return count


# How the one card and the one Governor's title that speak of strategic resources
# read before Gathering Storm.
ONE_SOURCE = {
    "modern_strategic_resource_rate": None,
    "one_strategic_source_is_enough": 1,
}
ONE_SOURCE_NOTE = "One source of a strategic resource is enough for its units in every city."


def count_sources(older_path: Path, ours: bbg.Ours) -> int:
    """Before Gathering Storm a strategic resource was the number of its sources,
    not a stock. A unit or a project asks for one of them, a unit in a city without
    the district for its kind for two, and none is used up."""
    if rows_of(older_path, "select 1 from sqlite_master where name = 'Resource_Consumption'"):
        return 0
    ours.file("parameters")["strategic_resources_are_sources"] = True
    count = 1
    for file in ("units", "projects"):
        for entry in ours.file(file).values():
            if entry.get("requires_resource"):
                entry["resource_cost"] = 1
                count += 1
    card = ours.file("policies")["resource_management"]
    card["note"] = ONE_SOURCE_NOTE
    for effect, value in ONE_SOURCE.items():
        bbg.put(card["effects"], effect, value)
    if magnus := ours.file("governors").get("magnus"):
        magnus["promotions"]["black_marketeer"]["effects"]["strategic_resource_discount_pct"] = 100
        count += 1
    return count + 1


def drop_names(ours: bbg.Ours) -> int:
    """Take the names of what is gone out of the lists of what stays."""
    count = 0

    def keep(entry: dict, field: str, file: str) -> None:
        nonlocal count
        names = entry.get(field)
        left = [name for name in names or () if name in ours.file(file)]
        if names and len(left) < len(names):
            count += len(names) - len(left)
            if isinstance(names, dict):
                entry[field] = {name: names[name] for name in left}
            else:
                bbg.put(entry, field, left)

    for building in ours.file("buildings").values():
        for field in ("excludes", "requires_any", "requires"):
            keep(building, field, "buildings")
    for district in ours.file("districts").values():
        keep(district, "excludes", "districts")
    for unit in ours.file("units").values():
        keep(unit, "builds", "improvements")
    for difficulty in ours.file("difficulties").values():
        keep(difficulty, "barb_field_techs", "techs")
    classes = {unit.get("promotion_class") for unit in ours.file("units").values()}
    for name, promotion in list(ours.file("promotions").items()):
        if promotion["class"] not in classes:
            del ours.file("promotions")[name]
            count += 1
    return count


def rows_of(path: Path, query: str, *values) -> list[tuple]:
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    try:
        return connection.execute(query, values).fetchall()
    finally:
        connection.close()


def drop_systems(older_path: Path, ours: bbg.Ours) -> int:
    """Take out what only means something beside a system the rule set lacks."""
    tables = {name for (name,) in rows_of(older_path, "select name from sqlite_master")}
    lacked = [words for table, words in SYSTEMS.items() if table not in tables]
    count = 0

    def visit(entry: dict) -> None:
        nonlocal count
        for key in list(entry):
            if key not in NO_EFFECTS and any(words.fullmatch(key) for words in lacked):
                del entry[key]
                count += 1
            elif isinstance(entry[key], dict):
                visit(entry[key])

    for file in SYSTEM_FILES:
        for entry in ours.file(file).values():
            if isinstance(entry, dict):
                visit(entry)
    return count


def build(assets: Path, ruleset: str, folder: Path, newest: tuple):
    """(files, report lines, problems) for one of the older rule sets."""
    stock, stock_path, stock_civs = newest
    older, older_path, civs = database_of(assets, ruleset, folder)
    fill(older)
    ours, problems = bbg.Ours(), []
    bbg.drop_rules_for_others(older, older_path, ours)
    written: dict[str, int] = {}
    left: dict[str, list[str]] = {}

    gone: list[tuple[str, str]] = []
    other: list[str] = []
    for (table, _, before), (_, _, after) in zip(fidelity.audits(stock), fidelity.audits(older)):
        if table not in CARRIED:
            if differing := bbg.changes(before, after, False):
                other.append(f"{table} {len(list(differing))}")
            continue
        # A boost is carried whole or not at all.
        unknown_boosts = {
            entry for entry, row in after.items()
            if table == "Boosts" and str(row.get("trigger")).startswith("?")
        }
        for entry, field, value in bbg.changes(before, after, table in bbg.NODE_TABLES):
            why = LEFT_OUT.get((table, field)) or bbg.reason(table, entry, field)
            if why is None and not ours.models(table, entry):
                why = "CIVVIS does not have it"
            if why is None and entry in unknown_boosts:
                why = bbg.UNKNOWN_BOOST
            if why is None and table == "GlobalParameters" and entry in ENGINE_CONSTANTS:
                why = ENGINE_CONSTANTS[entry]
            if why is None and ours.write(table, entry, field, value):
                written[table] = written.get(table, 0) + 1
            elif why is None:
                problems.append(f"{table} {entry} {field}: nowhere to write {value!r}")
            else:
                left.setdefault(f"{table}: {why}", []).append(f"{entry} {field}")
        if table in REMOVED:
            gone += [(table, entry) for entry in sorted(set(before) - set(after))]
        for entry in sorted(set(after) - set(before)):
            if table == "Projects" and entry.startswith("launch_mars_") or table == "Policies":
                ours.file(bbg.FILES[table])[entry] = {"effects": {}} if table == "Policies" else {}
                for field, value in after[entry].items():
                    if bbg.reason(table, entry, field) is None and value not in (None, False, []):
                        ours.write(table, entry, field, bbg.whole(value))
            elif table == "UnitProductionCards":
                ours.write(table, entry, "classes", after[entry]["classes"])
            elif table not in bbg.NODE_TABLES:
                left.setdefault(f"{table}: only here", []).append(entry)
                continue
            written[table] = written.get(table, 0) + 1
    # Nothing a player does boosts Lasers: a Great Scientist or a Spy has to.
    for tree in ("techs", "civics"):
        for node in ours.file(tree).values():
            if "boost" in node and "trigger" not in node["boost"]:
                del node["boost"]
    for name in ours.file("projects").keys() - ours.shipped["projects"].keys():
        ours.file("projects")[name]["requires"] = [
            fidelity.slug(needed, "PROJECT_") for (needed,) in rows_of(
                older_path,
                "select PrereqProjectType from ProjectPrereqs where ProjectType = ?",
                f"PROJECT_{name.upper()}",
            )
        ]
    # What goes is still named above: a district as a neighbour, a civilization
    # as whose ability a number is.
    for table, entry in gone:
        if ours.remove(table, entry):
            written[table] = written.get(table, 0) + 1
            for nodes in ours.file("tree_effects").values():
                nodes.pop(entry, None)
    gone_civs = {CIV_NAMES.get(name, name) for name in stock_civs - civs}
    if unknown := gone_civs - ours.file("civs").keys():
        problems.append(f"no civilization of ours is called {', '.join(sorted(unknown))}")
    for civ in gone_civs & ours.file("civs").keys():
        del ours.file("civs")[civ]
        written["Civilizations"] = written.get("Civilizations", 0) + 1
    written["Replaced"] = write_replaced(stock_path, older_path, ours)
    written["Gifts"] = write_gifts(older_path, ours)
    written["Names"] = drop_names(ours)
    written["Sources"] = count_sources(older_path, ours)
    written["Cards"] = write_cards(older, ours)
    written["Systems"] = drop_systems(older_path, ours)
    for name in UNWRITTEN:
        value = float(older.tables["GlobalParameters"][(name,)]["Value"])
        if value != float(stock.tables["GlobalParameters"][(name,)]["Value"]):
            ours.file("parameters")[name.lower()] = bbg.whole(value)
            written["GlobalParameters"] += 1
    files = {
        name: part
        for name in sorted(ours.files)
        if (part := bbg.overlay_of(ours.shipped[name], ours.files[name]))
    }
    report = [f"{RULE_SETS[ruleset][1]}: {sum(written.values())} differences written"]
    report += [f"  {table}: {count}" for table, count in written.items()]
    report += [f"left out, {why}: {', '.join(rows)}" for why, rows in left.items()]
    report.append(f"tables that are not carried: {', '.join(other)}")
    return files, report, problems


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--assets", type=Path, help="the game's Assets folder; found when left out")
    parser.add_argument("--check", action="store_true", help="compare with the committed overlays")
    args = parser.parse_args()
    assets = civ6_env.assets_dir(args.assets)
    ability_values.worth = worth
    # Neither older rule set has a World Congress, and ours stays as it is.
    congress.project = lambda _tables: {}
    stale: list[str] = []
    failed = False
    with tempfile.TemporaryDirectory() as scratch:
        newest = database_of(assets, NEWEST, Path(scratch))
        for ruleset, (name, title, description) in RULE_SETS.items():
            files, report, problems = build(assets, ruleset, Path(scratch), newest)
            files["mod"] = {"name": title, "description": description}
            print("\n".join(report))
            for problem in problems:
                print(f"PROBLEM {title}: {problem}", file=sys.stderr)
            failed = failed or bool(problems)
            out = MODS / name
            for file, part in files.items():
                path = out / f"{file}.json"
                if not path.is_file() or path.read_text(encoding="utf-8") != bbg.text(part):
                    stale.append(f"{name}/{file}")
                    if not args.check and not problems:
                        out.mkdir(parents=True, exist_ok=True)
                        path.write_text(bbg.text(part), encoding="utf-8")
            stale += [
                f"{name}/{path.stem}: no longer needed"
                for path in sorted(out.glob("*.json")) if path.stem not in files
            ]
    if args.check and stale:
        print(f"differs from the game: {', '.join(stale)}", file=sys.stderr)
    return 1 if failed or args.check and stale else 0


if __name__ == "__main__":
    raise SystemExit(main())
