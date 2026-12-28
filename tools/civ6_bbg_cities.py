"""Validate the BBG economy rules specific to Yongle and Victoria, Age of Steam."""

from contextlib import closing
from pathlib import Path
import sqlite3

import civ6_ability_values as values


def dockyards(path: Path) -> bool:
    row = ("BBG_AOS_ADJENCY_IZ_RND",)
    with closing(sqlite3.connect(f"file:{path}?mode=ro", uri=True)) as db:
        income = list(db.execute("""
            SELECT DistrictType, YieldType, YieldChange, TilesRequired, AdjacentDistrict,
                   PrereqTech, PrereqCivic
            FROM District_Adjacencies JOIN Adjacency_YieldChanges ON YieldChangeId=ID
            WHERE ID=?
        """, row))
        eligible = set(db.execute("""
            SELECT CivilizationType FROM CivilizationTraits EXCEPT
            SELECT CivilizationType FROM CivilizationTraits JOIN ExcludedAdjacencies USING (TraitType)
            WHERE YieldChangeId=?
        """, row))
        excluded = set(db.execute("""
            SELECT LeaderType FROM LeaderTraits JOIN ExcludedAdjacencies USING (TraitType)
            WHERE YieldChangeId=? AND LeaderType IN (
                'LEADER_VICTORIA', 'LEADER_ELIZABETH', 'LEADER_ELEANOR_ENGLAND', 'LEADER_VICTORIA_ALT')
        """, row))
    return (
        income == [("DISTRICT_INDUSTRIAL_ZONE", "YIELD_PRODUCTION", 1, 1,
                    "DISTRICT_ROYAL_NAVY_DOCKYARD", None, None)]
        and eligible == {("CIVILIZATION_ENGLAND",)}
        and excluded == {("LEADER_VICTORIA",), ("LEADER_ELIZABETH",), ("LEADER_ELEANOR_ENGLAND",)}
    )


def matches(tables: dict, path: Path) -> bool:
    """The Workshop modifier can leave an inactive trait reference after deletion."""
    traits = tables["TraitModifiers"]
    steam, lijia = "TRAIT_LEADER_VICTORIA_ALT", "TRAIT_LEADER_YONGLE"
    workshop = "VICTORIA_PRODUCTION_WORKSHOP"
    if (steam, workshop) in traits and (workshop,) in tables["Modifiers"]:
        return False

    def pays(trait, name, effect, args, subjects=(), mode=None):
        if trait and (trait, name) not in traits:
            return False
        return values.circumstances(tables, name, set()) == {
            "type": "MODIFIER_" + effect, "once": ("0", "0"), "arguments": args,
            "for whom": None, "to what": (mode, subjects) if subjects else None,
        }

    def need(kind, key, value):
        return "REQUIREMENT_" + kind, "0", ((key, value),), None

    def building(name):
        return need("CITY_HAS_BUILDING", "BuildingType", "BUILDING_" + name)

    citizens = need("CITY_HAS_X_POPULATION", "Amount", "10")
    for kind, amount in (("SCIENCE", "0.7"), ("CULTURE", "0.5"), ("GOLD", "0.5")):
        if not pays(lijia, f"YONGLE_{kind}_POPULATION", "PLAYER_CITIES_ADJUST_CITY_YIELD_PER_POPULATION",
                    [("Amount", amount), ("YieldType", "YIELD_" + kind)], (citizens,)):
            return False

    for mark, pop, kind in (("EUREKA", "13", "TECHNOLOGY"), ("INSPI", "18", "CIVIC")):
        tag = f"BBG_YONGLE_{mark}_{pop}_POP_"
        gate = need("CITY_HAS_X_POPULATION", "Amount", pop)
        if not (pays(lijia, tag + "GIVER", "PLAYER_CITIES_ATTACH_MODIFIER",
                     [("ModifierId", tag + "MODIFIER")], (gate,))
                and pays(None, tag + "MODIFIER", f"PLAYER_GRANT_RANDOM_{kind}_BOOST_GOODY_HUT",
                         [("Amount", "1")])):
            return False

    wall = "ImprovementType", "IMPROVEMENT_GREAT_WALL"
    if (lijia, "BBG_YONGLE_WALL_FOOD") in traits or not pays(
        lijia, "BBG_YONGLE_WALL_FOOD_ADJACENT", "PLAYER_ADJUST_PLOT_YIELD",
        [("Amount", "1"), ("YieldType", "YIELD_FOOD")],
        (need("PLOT_ADJACENT_IMPROVEMENT_TYPE_MATCHES", *wall),
         need("PLOT_IMPROVEMENT_TYPE_MATCHES", *wall)), "REQUIREMENTSET_TEST_ALL"
    ):
        return False
    production = [("Amount", "5"), ("YieldType", "YIELD_PRODUCTION")]
    city_pct = "PLAYER_CITIES_ADJUST_CITY_YIELD_MODIFIER"
    plants = ("COAL_POWER_PLANT", "FOSSIL_FUEL_POWER_PLANT", "POWER_PLANT")
    industrial = "TRAIT_ADJUST_INDUSTRIAL_ZONE_BUILDINGS_PRODUCTION"
    engineer = "BBG_ENGINEER_LIGHTHOUSE_DOCKYARD"
    strategic = need("PLOT_IMPROVED_RESOURCE_CLASS_TYPE_MATCHES", "ResourceClassType", "RESOURCECLASS_STRATEGIC")
    return all((
        pays(steam, "VICTORIA_PRODUCTION_FACTORY", city_pct, production, (building("FACTORY"),)),
        pays(steam, "VICTORIA_PRODUCTION_POWER_PLANT", city_pct, production,
             tuple(map(building, plants)), "REQUIREMENTSET_TEST_ANY"),
        pays(steam, industrial, "PLAYER_CITIES_ADJUST_BUILDING_PRODUCTION",
             [("Amount", "20"), ("DistrictType", "DISTRICT_INDUSTRIAL_ZONE")]),
        ("TRAIT_CIVILIZATION_INDUSTRIAL_REVOLUTION", industrial) not in traits,
        pays(steam, "VICTORIA_STRATEGIC_RESOURCE", "PLAYER_ADJUST_PLOT_YIELD",
             [("Amount", "1"), ("YieldType", "YIELD_PRODUCTION")], (strategic,)),
        pays(steam, engineer + "_GIVER", "PLAYER_CITIES_ATTACH_MODIFIER", [("ModifierId", engineer)]),
        pays(None, engineer, "SINGLE_CITY_ADJUST_GREAT_PERSON_POINT",
             [("Amount", "1"), ("GreatPersonClassType", "GREAT_PERSON_CLASS_ENGINEER")], (building("LIGHTHOUSE"),)),
        dockyards(path),
    ))
