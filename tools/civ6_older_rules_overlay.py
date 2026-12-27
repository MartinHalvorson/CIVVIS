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
# Beliefs that paid otherwise before Gathering Storm, and those it took out: what
# each says and its numbers. ``write_beliefs`` reports one that is missing here.
BELIEFS = {
    "pantheon/divine_spark": (
        "+1 Great Scientist point from each Campus, +1 Great Prophet point from each Holy "
        "Site, and +1 Great Writer point from each Theater Square",
        {
            "campus_gpp": ability_values.by("DIVINE_SPARK_CAMPUS_MODIFIER"),
            "holy_site_gpp": ability_values.by("DIVINE_SPARK_HOLY_SITE_MODIFIER"),
            "theater_square_gpp": ability_values.by("DIVINE_SPARK_THEATER_MODIFIER"),
        },
    ),
    "pantheon/earth_goddess": (
        "+1 Faith from each tile with Charming Appeal or better",
        {"charming_plot_faith": ability_values.by("EARTH_GODDESS_APPEAL_FAITH_MODIFIER", asks=("2",))},
    ),
    "pantheon/fertility_rites": (
        "Your cities grow 10% faster", {"growth_pct": ability_values.by("FERTILITY_RITES_GROWTH")},
    ),
    "pantheon/god_of_craftsmen": (
        "+1 Production from each Mine on a Strategic resource",
        {
            "strategic_mine_production":
                ability_values.by("GOD_OF_CRAFTSMEN_STRATEGIC_MINE_PRODUCTION_MODIFIER"),
        },
    ),
    "pantheon/goddess_of_festivals": (
        "+1 Food from each Plantation of Cocoa, Coffee, Incense, Olives, Tea, Tobacco or Wine",
        {
            "festive_plantation_food":
                ability_values.by("GODDESS_OF_FESTIVALS_PLANTATION_TAG_FOOD_MODIFIER"),
        },
    ),
    "pantheon/goddess_of_the_harvest": (
        "Harvesting a resource or removing a feature pays as much Faith as it pays otherwise",
        {
            "harvest_faith_pct": ability_values.by(
                "GODDESS_OF_THE_HARVEST_HARVEST_MODIFIER",
                "GODDESS_OF_THE_HARVEST_REMOVE_FEATURE_MODIFIER",
            ),
        },
    ),
    "pantheon/goddess_of_the_hunt": (
        "+1 Food from each Camp",
        {"camp_food": ability_values.by("GODDESS_OF_THE_HUNT_CAMP_FOOD_MODIFIER")},
    ),
    "pantheon/initiation_rites": (
        "+50 Faith for each Barbarian Outpost you clear",
        {"camp_cleared_faith": ability_values.by("INITIATION_RITES_FAITH_DISPERSAL_MODIFIER")},
    ),
    "pantheon/lady_of_the_reeds_and_marshes": (
        "+1 Production from each Marsh, Oasis and Desert Floodplains tile",
        {"reeds_production": ability_values.by("LADY_OF_THE_REEDS_PRODUCTION_MODIFIER")},
    ),
    "pantheon/oral_tradition": (
        "+1 Culture from each Plantation of Bananas, Citrus, Cotton, Dyes, Silk, Spices or Sugar",
        {
            "traditional_plantation_culture":
                ability_values.by("ORAL_TRADITION_PLANTATION_TAG_CULTURE_MODIFIER"),
        },
    ),
    "pantheon/religious_settlements": (
        "Your borders grow 15% faster",
        {"border_growth_pct": ability_values.by("RELIGIOUS_SETTLEMENTS_CULTUREBORDER")},
    ),
    "pantheon/river_goddess": (
        "+1 Amenity in each city whose Holy Site is beside a river",
        {
            "river_holy_site_amenities":
                ability_values.by("RIVER_GODDESS_HOLY_SITE_AMENITY_MODIFIER"),
        },
    ),
    "founder/church_property": (
        "+2 Gold for each city following this religion",
        {"gold_per_city": ability_values.by("CHURCH_PROPERTY_GOLD_CITY_MODIFIER")},
    ),
    "founder/cross_cultural_dialogue": (
        "+1 Science for every 5 followers of this religion in other players' cities",
        {
            "foreign_followers_per_science": ability_values.by(
                "CROSS_CULTURAL_DIALOGUE_SCIENCE_FOREIGN_FOLLOWER_MODIFIER", argument="PerXItems"
            ),
        },
    ),
    "founder/papal_primacy": (
        "Each Envoy you send to a city-state also puts 200 pressure for this religion on it",
        {"envoy_religious_pressure": ability_values.by("PAPAL_PRIMACY_PRESSURE_ON_ADOPTION")},
    ),
    "founder/pilgrimage": (
        "+2 Faith for each city of another player that follows this religion",
        {"faith_per_foreign_city": ability_values.by("PILGRIMAGE_FAITH_FOREIGN_CITY_MODIFIER")},
    ),
    "founder/tithe": (
        "+1 Gold for every 4 followers of this religion",
        {"gold_per_followers": ability_values.by("TITHE_GOLD_FOLLOWER_MODIFIER", scale=0.25)},
    ),
    "founder/world_church": (
        "+1 Culture for every 5 followers of this religion in other players' cities",
        {
            "foreign_followers_per_culture": ability_values.by(
                "WORLD_CHURCH_CULTURE_FOREIGN_FOLLOWER_MODIFIER", argument="PerXItems"
            ),
        },
    ),
    "follower/feed_the_world": (
        "Shrines provide +2 Food and Temples +4 Food",
        {
            "shrine_food": ability_values.by("FEED_THE_WORLD_SHRINE_FOOD_MODIFIER"),
            "temple_food": ability_values.by("FEED_THE_WORLD_TEMPLE_FOOD_MODIFIER"),
        },
    ),
    "follower/religious_community": (
        "Shrines and Temples each provide +1 Housing",
        {
            "shrine_housing": ability_values.by("RELIGIOUS_COMMUNITY_SHRINE_HOUSING_MODIFIER"),
            "temple_housing": ability_values.by("RELIGIOUS_COMMUNITY_TEMPLE_HOUSING_MODIFIER"),
        },
    ),
    "follower/warrior_monks": (
        "Cities that follow this religion can buy Warrior Monks with Faith if they have a Temple, whoever owns them",
        {"warrior_monks_in_city": ability_values.by("ALLOW_WARRIOR_MONKS", argument=ability_values.THERE)},
    ),
    "follower/work_ethic": (
        "+1% Production in a city for each of its followers of this religion",
        {"follower_production_pct": ability_values.by("WORK_ETHIC_FOLLOWER_PRODUCTION_MODIFIER")},
    ),
    "enhancer/burial_grounds": (
        "Each Holy Site the founder finishes takes the tiles beside it for its city (a Culture Bomb)",
        {
            "holy_site_culture_bomb": ability_values.by(
                "BURIAL_GROUNDS_CULTURE_BOMB_TRIGGER_HOLY_SITE_MODIFIER",
                argument=ability_values.THERE,
            ),
        },
    ),
}
BELIEF_NAMES = {"defender_of_faith": "defender_of_the_faith"}
# The base game's Papal Primacy strengthens what a city-state of the religion pays.
WITHOUT_NUMBERS = {
    "founder/papal_primacy": "City-states following this religion pay 50% more for Envoys",
}
# Where effects stand.
SYSTEM_FILES = (
    "beliefs", "buildings", "civs", "districts", "governments", "improvements", "policies",
    "projects", "tree_effects", "wonders",
)
# Rows of ``GlobalParameters`` no file of ours has, with what the engine takes
# then (``newest`` in ``crates/civvis-rules/src/rules/parameters.rs``).
UNWRITTEN = {
    "COMBAT_HEAL_CITY_OUTER_DEFENSES": 10,
    "GREAT_WORK_OF_WRITING": 2,
    "SCIENCE_PERCENTAGE_YIELD_PER_POP": 50,
    "TOURISM_TOURISM_TO_MOVE_CITIZEN": 200,
    "UPGRADE_NET_PRODUCTION_PERCENT_COST": 100,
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


def unwritten(path) -> dict[str, float]:
    """What the game has for each number of :data:`UNWRITTEN`."""
    rows = dict(rows_of(path, "select Name, Value from GlobalParameters"))
    # Culture and Tourism of a Great Work of Writing are alike. Gathering Storm
    # left a few people with what everybody's paid before it.
    ((culture, tourism),) = rows_of(path, """
        select YieldChange, Tourism from GreatWorks join GreatWork_YieldChanges
        using (GreatWorkType) where GreatWorkObjectType = 'GREATWORKOBJECT_WRITING'
        group by YieldChange, Tourism order by count(*) desc limit 1""")
    assert culture == tourism, "the engine has one number for both"
    rows["GREAT_WORK_OF_WRITING"] = culture
    return {name: float(rows[name]) for name in UNWRITTEN}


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


def beliefs_of(path: Path) -> dict[str, frozenset]:
    """Each belief by its class and name in our words, and what its modifiers do."""
    modifiers = {
        name: rest for name, *rest in rows_of(
            path,
            "select ModifierId, ModifierType, OwnerRequirementSetId, SubjectRequirementSetId "
            "from Modifiers",
        )
    }
    arguments: dict[str, dict[str, str]] = {}
    for name, field, value in rows_of(path, "select ModifierId, Name, Value from ModifierArguments"):
        arguments.setdefault(name, {})[field] = value
    asked: dict[str, set] = {}
    for row in rows_of(
        path,
        "select RequirementSetId, RequirementId, RequirementType, Name, Value "
        "from RequirementSetRequirements join Requirements using (RequirementId) "
        "left join RequirementArguments using (RequirementId)",
    ):
        asked.setdefault(row[0], set()).add(row[1:])

    def deed(name: str) -> tuple:
        kind, *sets = modifiers.get(name, (None,))
        told = dict(arguments.get(name, {}))
        given = told.pop("ModifierId", None)
        return (
            kind, *(frozenset(asked.get(ask, ())) for ask in sets), frozenset(told.items()),
            deed(given) if given else None,
        )

    beliefs: dict[str, set] = {}
    for belief, kind, modifier in rows_of(
        path,
        "select BeliefType, BeliefClassType, ModifierID from Beliefs "
        "left join BeliefModifiers using (BeliefType)",
    ):
        name = fidelity.slug(belief, "BELIEF_")
        ours = f"{fidelity.slug(kind, 'BELIEF_CLASS_')}/{BELIEF_NAMES.get(name, name)}"
        deeds = beliefs.setdefault(ours, set())
        if modifier:
            deeds.add(deed(modifier))
    return {name: frozenset(deeds) for name, deeds in beliefs.items()}


def write_beliefs(
    older: fidelity.Database, stock_path: Path, older_path: Path, ours: bbg.Ours
) -> tuple[int, list[str]]:
    """Give every belief the rule set reads otherwise its row of ``BELIEFS``, and
    take out those it does not have."""
    eras = [row["EraType"] for row in older.tables["Eras"].values()]
    held = ability_values.attachments(older.tables)
    before, after = beliefs_of(stock_path), beliefs_of(older_path)
    count, problems = 0, []
    for path in sorted(before.keys() - after.keys()):
        kind, name = path.split("/")
        del ours.file("beliefs")[kind][name]
        count += 1
    for path, deeds in sorted(after.items()):
        if before.get(path) == deeds:
            continue
        if path not in BELIEFS:
            problems.append(f"the belief {path} does something else here, and BELIEFS lacks it")
            continue
        note, effects = BELIEFS[path]
        paid = {
            effect: bbg.whole(value) for effect, ability in effects.items()
            if (value := worth(older.tables, held, ability, eras))
        }
        if not paid and path not in WITHOUT_NUMBERS:
            problems.append(f"the belief {path} pays nothing here")
        kind, name = path.split("/")
        ours.file("beliefs")[kind][name] = {
            "note": note if paid else WITHOUT_NUMBERS.get(path, note), "effects": paid,
        }
        count += 1
    return count, problems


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


# Where a deed of a Great Person is written, by the type of its modifier. A name in
# braces is what the modifier names: a yield, a promotion class.
DEEDS = {
    "PLAYER_ADJUST_TRADE_ROUTE_CAPACITY": "effects/trade_capacity",
    "PLAYER_CITIES_ADJUST_MILITARY_UNITS_PRODUCTION": "effects/{PromotionClass}_production_pct",
    "PLAYER_CITIES_ADJUST_TRADE_ROUTE_YIELD_PER_DESTINATION_STRATEGIC_FOR_DOMESTIC":
        "effects/strategic_destination_trade_gold",
    "PLAYER_CITIES_ADJUST_TRADE_ROUTE_YIELD_PER_DESTINATION_STRATEGIC_FOR_INTERNATIONAL":
        "effects/strategic_destination_trade_gold",
    "PLAYER_GRANT_FREE_RESOURCE_FROM_UNIT_PLOT": "effects/plot_luxury",
    "PLAYER_GRANT_INFLUENCE_TOKEN": "effects/envoys",
    "PLAYER_GRANT_RANDOM_TECHNOLOGY_BOOST_BY_ERA": "effects/tech_boosts",
    "PLAYER_GRANT_YIELD": "effects/{YieldType}",
    "PLAYER_UNIT_ADJUST_FLANKING_BONUS_MODIFIER": "effects/naval_flanking_bonus_pct",
    "PLAYER_UNIT_ADJUST_PLUNDER_YIELDS": "effects/naval_trade_plunder_pct",
    "PLAYER_UNIT_ADJUST_UNIT_EXPERIENCE_MODIFIER": "effects/promoted_unit_xp_pct",
    "SINGLE_CITY_ADJUST_CITY_AMENITIES_FROM_GREAT_PEOPLE": "gifts/keeps/amenities",
    "SINGLE_CITY_ADJUST_CITY_HOUSING_FROM_GREAT_PEOPLE": "gifts/keeps/housing",
    "SINGLE_CITY_ADJUST_IDENTITY_PER_TURN": "gifts/keeps/loyalty",
    "SINGLE_CITY_GRANT_RESOURCE_IN_CITY": "effects/{ResourceType}_per_turn",
}
# Deeds that are no amount, and the one that is not carried.
ABSORBS = "UNIT_ABSORB_CITY_STATE_AS_GIFT_AND_APPLY_MODIFIER"
BRINGS = "PLAYER_UNIT_GRANT_UNIT_WITH_EXPERIENCE"
PROMOTES = "PLAYER_UNIT_ADJUST_GRANT_EXPERIENCE"
SAILS = "PLAYER_UNITS_ADJUST_VALID_TERRAIN"
CARD_SLOT = "PLAYER_CULTURE_ADJUST_GOVERNMENT_SLOTS_MODIFIER"
DOMAINS = {"DOMAIN_LAND": "land", "DOMAIN_SEA": "sea"}


def deeds_of(path: Path) -> dict[str, tuple[dict, list[tuple[str, dict]]]]:
    """Each Great Person's row, and what they do: (type of modifier, arguments)."""
    connection = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    connection.row_factory = sqlite3.Row
    people = {
        fidelity.slug(row["GreatPersonIndividualType"], "GREAT_PERSON_INDIVIDUAL_"): (dict(row), [])
        for row in connection.execute("select * from GreatPersonIndividuals")
    }
    modifiers = {name: kind.removeprefix("MODIFIER_") for name, kind in connection.execute(
        "select ModifierId, ModifierType from Modifiers"
    )}
    arguments: dict[str, dict] = {}
    for modifier, name, value in connection.execute(
        "select ModifierId, Name, Value from ModifierArguments"
    ):
        arguments.setdefault(modifier, {})[name] = value
    abilities: dict[str, list[str]] = {}
    for ability, modifier in connection.execute(
        "select UnitAbilityType, ModifierId from UnitAbilityModifiers"
    ):
        abilities.setdefault(ability, []).append(modifier)

    def deeds(modifier: str) -> list[tuple[str, dict]]:
        kind, own = modifiers[modifier], arguments.get(modifier, {})
        if "AbilityType" in own:
            return [deed for given in abilities[own["AbilityType"]] for deed in deeds(given)]
        given = deeds(own["ModifierId"]) if "ModifierId" in own else []
        return given if kind.endswith("ATTACH_MODIFIER") else [(kind, own), *given]

    for person, modifier in connection.execute(
        "select GreatPersonIndividualType, ModifierId from GreatPersonIndividualActionModifiers"
    ):
        people[fidelity.slug(person, "GREAT_PERSON_INDIVIDUAL_")][1].extend(deeds(modifier))
    connection.close()
    return people


def named(arguments: dict, field: str) -> str:
    return re.sub("^(YIELD|PROMOTION_CLASS|RESOURCE|UNIT)_", "", arguments[field]).lower()


def person_of(row: dict, deeds: list[tuple[str, dict]], eras: list[str]) -> dict | None:
    """A Great Person as great_people.json writes one, or None when a deed has no
    words here."""
    out: dict = {}

    def put(where: str, value) -> None:
        *keys, last = where.split("/")
        entry = out
        for key in keys:
            entry = entry.setdefault(key, {})
        entry[last] = value

    sea = row["ActionRequiresMilitaryUnitDomain"] == "DOMAIN_SEA"
    for kind, arguments in deeds:
        if kind in DEEDS:
            names = {name: named(arguments, name) for name in arguments if name.endswith(("Type", "Class"))}
            if names.get("ResourceType", "oil") != "oil":
                return None
            amount = arguments.get("Amount") or arguments["Percent"]
            put(DEEDS[kind].format(**names), bbg.whole(float(amount)))
            if "StartEraType" in arguments:
                put("boost_targets/eras", [
                    eras.index(arguments[name]) for name in ("StartEraType", "EndEraType")
                ])
        elif kind == BRINGS and (unit := named(arguments, "UnitType")) == "quadrireme":
            put(f"effects/free_{unit}", 1)
        elif kind == BRINGS:
            put("gifts/unit", unit)
            if float(arguments["Experience"]) < 0:
                put("gifts/unit_promoted", True)
        elif kind == PROMOTES:
            put(f"effects/{'naval' if sea else 'land'}_unit_promotion_level", 1)
        elif kind == SAILS and arguments["TerrainType"] == "TERRAIN_OCEAN":
            put("effects/naval_ocean_access", 1)
        elif kind == ABSORBS:
            put("gifts/errand", "absorb_city_state")
        elif kind != CARD_SLOT:
            return None
    district = row["ActionRequiresCompletedDistrictType"]
    district = district and fidelity.slug(district, "DISTRICT_")
    if row["GreatPersonClassType"] in ("GREAT_PERSON_CLASS_GENERAL", "GREAT_PERSON_CLASS_ADMIRAL"):
        place = {
            "with": DOMAINS.get(row["ActionRequiresMilitaryUnitDomain"]),
            "promotable": bool(row["ActionRequiresUnitCanGainExperience"]),
            "alone": bool(row["ActionRequiresNoMilitaryUnit"]),
            "district": district,
        }
        for key, value in place.items():
            if value:
                put(f"retires/{key}", value)
        keeps = "keeps" in out.get("gifts", {})
    else:
        keeps = True
    if keeps and district not in (None, "city_center"):
        put("gifts/district", district)
    return out


PERSON_FIELDS = ("effects", "gifts", "boost_targets", "retires")


def write_people(stock_path: Path, older_path: Path, ours: bbg.Ours) -> tuple[int, list[str]]:
    """The Great People who did something else: a Themistocles whose city stays
    loyal, an Adam Smith who brings a card's place and no Governor. Returns how
    many were written and what is wrong with them.

    The same reading of Gathering Storm's rows has to give the person we ship."""
    eras = [era for (era,) in rows_of(older_path, "select EraType from Eras order by ChronologyIndex")]
    before, after = deeds_of(stock_path), deeds_of(older_path)
    people = ours.file("great_people")
    count, problems = 0, []
    for name, (row, deeds) in after.items():
        if name in people:
            same = before[name][1] == deeds and all(
                before[name][0].get(field) == row.get(field)
                for field in row if field.startswith("ActionRequires")
            )
            if same:
                continue
            read = person_of(*before[name], eras)
            shipped = {key: people[name][key] for key in PERSON_FIELDS if people[name].get(key)}
            if read is not None and read != shipped:
                problems.append(f"GreatPeople {name}: Gathering Storm's rows say {read}")
        elif row["GreatPersonClassType"] == "GREAT_PERSON_CLASS_COMANDANTE_GENERAL":
            continue
        else:
            people[name] = {
                "name": name.replace("_", " ").title(),
                "kind": fidelity.slug(row["GreatPersonClassType"], "GREAT_PERSON_CLASS_"),
                "era": eras.index(row["EraType"]),
                "cost": next(
                    person["cost"] for person in people.values()
                    if person["era"] == eras.index(row["EraType"])
                ),
            }
        entry = person_of(row, deeds, eras)
        if entry is None:
            problems.append(f"GreatPeople {name}: no words for {[kind for kind, _ in deeds]}")
            continue
        for field in PERSON_FIELDS:
            bbg.put(people[name], field, entry.get(field))
        count += 1
    for name in before.keys() - after.keys():
        count += people.pop(name, None) is not None
    return count, problems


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


# The files that hold one of the game's tables whole: without the table, nothing.
SYSTEM_TABLES = {
    "CommemorationTypes": "dedications",
    "Governors": "governors",
    "Moments": "historic_moments",
    "RandomEvents": "disasters",
}
# What the engine does without a table of its own.
SWITCHES = {
    "EmergencyAlliances": "emergencies",
    "Eras_XP2": "trade_routes_lengthen_by_era",
    "LoyaltyLevels": "loyalty",
}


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
    for table, file in SYSTEM_TABLES.items():
        if table not in tables:
            count += len(ours.file(file))
            ours.file(file).clear()
    if "Governors" not in tables:
        for civic in ours.file("civics").values():
            count += civic.pop("governor_title", None) is not None
    parameters = ours.file("parameters")
    if "Resolutions" not in tables:
        count += len(parameters["world_congress"])
        parameters["world_congress"] = {}
    if "RandomEvents" not in tables:
        for row in ("meteor_showers_per_game", "reactor_accidents_per_game"):
            count += 1
            parameters[row] = [0] * len(parameters[row])
    for table, switch in SWITCHES.items():
        if table not in tables:
            count += 1
            parameters[switch] = False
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
            if table == "GlobalParameters" and entry in UNWRITTEN:
                continue
            if why is None and ours.write(table, entry, field, value):
                written[table] = written.get(table, 0) + 1
            elif why is None:
                problems.append(f"{table} {entry} {field}: nowhere to write {value!r}")
            else:
                left.setdefault(f"{table}: {why}", []).append(f"{entry} {field}")
        if table in REMOVED:
            gone += [(table, entry) for entry in sorted(set(before) - set(after))]
        if table == "GoodyHuts":
            for entry in before.keys() - after.keys():
                category, _, reward = entry.partition("/")
                rewards = ours.file("goody_huts")[category]
                del rewards[reward]
                if not rewards:
                    del ours.file("goody_huts")[category]
                written[table] = written.get(table, 0) + 1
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
    written["Great People"], wrong = write_people(stock_path, older_path, ours)
    problems += wrong
    written["Beliefs"], wrong = write_beliefs(older, stock_path, older_path, ours)
    problems += wrong
    written["Names"] = drop_names(ours)
    written["Sources"] = count_sources(older_path, ours)
    written["Cards"] = write_cards(older, ours)
    written["Systems"] = drop_systems(older_path, ours)
    before, after = unwritten(stock_path), unwritten(older_path)
    if before != UNWRITTEN:
        problems.append(f"the engine has {UNWRITTEN} where the game has {before}")
    for name, value in after.items():
        if value != before[name]:
            ours.file("parameters")[name.lower()] = bbg.whole(value)
            written["GlobalParameters"] = written.get("GlobalParameters", 0) + 1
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
