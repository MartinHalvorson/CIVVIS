"""BBG scientist, engineer and merchant action replacements.

The ordinary projection covers charges, eras, costs and existing ability
amounts. Check the entire set of attached deeds for the changed activations.
"""

from contextlib import closing
from functools import partial
from pathlib import Path
import sqlite3

from civ6_bbg_commanders import action, actions, sole_requirement


deed = partial(action, target="DISTRICT_IN_TILE")


def boost(era, end=None):
    return deed("PLAYER_GRANT_RANDOM_TECHNOLOGY_BOOST_BY_ERA", Amount="1",
                StartEraType="ERA_" + era, EndEraType="ERA_" + (end or era))


ACTIVATIONS = {
    "alan_turing": ("CAMPUS", [
        boost("MODERN"),
        deed("PLAYER_GRANT_SPECIFIC_TECH_BOOST", once=False, permanent=False,
             TechType="TECH_COMPUTERS", GrantTechIfBoosted="1"),
    ]),
    "alfred_nobel": ("CAMPUS", [
        boost("MODERN", "ATOMIC"), deed("PLAYER_ADJUST_FREE_GREAT_PERSON_POINTS", Amount="100"),
        deed("PLAYER_ADJUST_DIPLOMATIC_VICTORY_POINTS", target="PLAYER", once=False, permanent=False,
             Amount="1"),
    ]),
    "dmitri_mendeleev": ("CAMPUS", [
        boost("INDUSTRIAL"), deed("PLAYER_GRANT_SPECIFIC_TECH_BOOST", TechType="TECH_CHEMISTRY"),
        deed("PLAYER_CITIES_ADJUST_BUILDING_PRODUCTION", target="PLAYER", once=False, permanent=False,
             Amount="50", BuildingType="BUILDING_RESEARCH_LAB"),
    ]),
    "euclid": ("CAMPUS", [
        deed("PLAYER_GRANT_SPECIFIC_TECH_BOOST", TechType="TECH_MATHEMATICS"),
        deed("SINGLE_CITY_EXTRA_DISTRICT", Amount="1"),
    ]),
    "alvar_aalto": ("CITY_CENTER", [
        deed("SINGLE_CITY_ADJUST_CITY_APPEAL", Amount="1"),
        deed("CITY_PLOT_YIELDS_ADJUST_PLOT_YIELD", once=False, subject="PLOT_BREATHTAKING_APPEAL",
             Amount="2", YieldType="YIELD_GOLD"),
    ]),
    "mimar_sinan": ("CITY_CENTER", [
        deed("SINGLE_CITY_ADJUST_CITY_HOUSING_FROM_GREAT_PEOPLE", Amount="1"),
        deed("SINGLE_CITY_ADJUST_CITY_AMENITIES_FROM_GREAT_PEOPLE", Amount="1"),
    ]),
    "sarah_breedlove": ("COMMERCIAL_HUB", [
        deed("PLAYER_ADJUST_TRADE_ROUTE_TOURISM_MODIFIER", Amount="25"),
        deed("PLAYER_ADJUST_TRADE_ROUTE_CAPACITY", Amount="1"),
    ]),
}


def breathtaking_matches(db):
    return sole_requirement(db, "PLOT_BREATHTAKING_APPEAL",
                            "REQUIREMENT_PLOT_IS_APPEAL_BETWEEN", "MinimumAppeal", "4")


def project(path: Path, people: dict) -> int:
    with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        db.row_factory = sqlite3.Row
        for name, (district, grants) in ACTIVATIONS.items():
            requires = {"OwnedTile": 1, "CompletedDistrictType": "DISTRICT_" + district}
            if actions(db, name) != (requires, sorted(grants)):
                raise ValueError(f"{name} has different actions or retirement conditions")
        if not breathtaking_matches(db):
            raise ValueError("Aalto has a different appeal requirement")
    people["alan_turing"]["boost_targets"]["grant_if_boosted"] = True
    people["alfred_nobel"]["effects"]["diplomatic_victory_points"] = 1
    people["dmitri_mendeleev"]["effects"]["research_lab_production_pct"] = 50
    euclid = people["euclid"]
    euclid["effects"]["tech_boosts"] = 1
    del euclid["boost_targets"]["eras"]
    euclid["gifts"] = {"district": "campus", "keeps": {"district_slots": 1}}
    people["alvar_aalto"]["gifts"]["keeps"]["breathtaking_gold"] = 2
    sinan = people["mimar_sinan"]
    del sinan["effects"]["industrial_zone_culture_bomb"]
    sinan["gifts"]["keeps"] = {"housing": 1, "amenities": 1}
    people["sarah_breedlove"]["effects"]["trade_capacity"] = 1
    return len(ACTIVATIONS)
