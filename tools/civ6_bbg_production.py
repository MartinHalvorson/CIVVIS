"""Check the league construction and Great Person traits paid in Rust."""

import civ6_ability_values as values


NOBEL = "CIVILIZATION_NOBEL_PRIZE"
FLEET = "CIVILIZATION_TREASURE_FLEET"
DISTRICTS = (
    ("LEADER_LINCOLN", "BBG_LINCOLN_AQUEDUCT_BONUS_PRODUCTION", "AQUEDUCT", 100),
    ("LEADER_LINCOLN", "BBG_MODIFIER_BOOST_INDUSTRIAL_ZONE_PRODUCTION", "INDUSTRIAL_ZONE", 100),
    ("LEADER_SAHEL_MERCHANTS", "BBG_MANSA_HOLY_SITE_BONUS_PRODUCTION", "HOLY_SITE", 10),
    ("CIVILIZATION_EARLY_OCEAN_NAVIGATION", "THUNDERBOLT_HOLY_SITE_DISTRICT_BOOST", "HOLY_SITE", 50),
)
BUILDINGS = (
    (NOBEL, "BBG_SWEDEN_CAMPUS_BUILDINGS_PRODUCTION", "CAMPUS", 50),
    (NOBEL, "BBG_SWEDEN_GOV_BUILDINGS_PRODUCTION", "GOVERNMENT", 50),
    (NOBEL, "BBG_SWEDEN_INDUSTRIAL_BUILDINGS_PRODUCTION", "INDUSTRIAL_ZONE", 50),
    ("LEADER_ELEANOR_LOYALTY", "THEATER_BUILDING_PRODUCTION_BONUS_CPLMOD", "THEATER", 100),
    ("LEADER_QIN", "BBG_QIN_UNIFIER_ENCAMPMENT_BUILDING_PRODUCTION", "ENCAMPMENT", 50),
    ("LEADER_SAHEL_MERCHANTS", "BBG_MANSA_HOLY_SITE_BONUS_PRODUCTION_BUILDING", "HOLY_SITE", 10),
    ("LEADER_HARALD_ALT", "BBG_VARANGIAN_HOLY_SITE_BONUS_PRODUCTION_BUILDING", "HOLY_SITE", 25),
)
RIVERS = (
    ("LEADER_MEDITERRANEAN", "BBG_CLEO_FASTER_HUB_RIVER", "COMMERCIAL_HUB"),
    ("LEADER_MEDITERRANEAN", "BBG_CLEO_FASTER_THEATER_RIVER", "THEATER"),
    ("LEADER_CLEOPATRA_ALT", "BBG_PTOLE_FASTER_CAMPUS_RIVER", "CAMPUS"),
    ("LEADER_CLEOPATRA_ALT", "BBG_PTOLE_FASTER_ENCAMPMENT_RIVER", "ENCAMPMENT"),
    ("LEADER_RAMSES", "BBG_PTOLE_FASTER_HS_RIVER", "HOLY_SITE"),
    ("LEADER_RAMSES", "BBG_PTOLE_FASTER_IZ_RIVER", "INDUSTRIAL_ZONE"),
)


def matches(tables: dict) -> bool:
    traits = tables["TraitModifiers"]

    def pays(owner, name, effect, amount, extra=None, gate=None):
        if ("TRAIT_" + owner, name) not in traits:
            return False
        return values.circumstances(tables, name, set()) == {
            "type": "MODIFIER_PLAYER_" + effect,
            "once": ("0", "0"),
            "arguments": [("Amount", str(amount))] + ([extra] if extra else []),
            "for whom": None,
            "to what": (None, (gate,)) if gate else None,
        }

    for kind, rows in (("DISTRICT", DISTRICTS), ("BUILDING", BUILDINGS)):
        for trait, modifier, district, amount in rows:
            if not pays(trait, modifier, f"CITIES_ADJUST_{kind}_PRODUCTION", amount,
                        ("DistrictType", "DISTRICT_" + district)):
                return False
    river = ("REQUIREMENT_PLOT_ADJACENT_TO_RIVER", "0", (), None)
    for trait, modifier, district in RIVERS:
        if not pays(trait, modifier, "CITIES_ADJUST_DISTRICT_PRODUCTION", 15,
                    ("DistrictType", "DISTRICT_" + district), river):
            return False

    # Sweden.sql deletes the stock modifiers. A database built without
    # cascading deletes can retain references that no longer pay points.
    if any((trait, name) in traits and (name,) in tables["Modifiers"] for trait, name in (
        ("TRAIT_" + FLEET, "TRAIT_INTERCONTINENTAL_BUILDER"),
        ("TRAIT_" + FLEET, "TRAIT_INTERCONTINENTAL_DISTRICT_PRODUCTION"),
        ("TRAIT_" + NOBEL, "TRAIT_GREAT_ENGINEER_FACTORY_MODIFIER"),
        ("TRAIT_" + NOBEL, "TRAIT_GREAT_SCIENTIST_UNIVERSITY_MODIFIER"),
    )):
        return False
    distant = ("REQUIREMENT_PLOT_NEAR_CAPITAL", "0", (("MinDistance", "8"),), None)
    if not pays(FLEET, "BBG_TRAIT_DISTANCE_DISTRICT_PRODUCTION",
                "CITIES_ADJUST_ALL_DISTRICTS_PRODUCTION", 25, gate=distant):
        return False
    for person, buildings in (
        ("SCIENTIST", ("LIBRARY", "UNIVERSITY", "RESEARCH_LAB")),
        ("ENGINEER", ("WORKSHOP", "FACTORY", "COAL_POWER_PLANT", "FOSSIL_FUEL_POWER_PLANT", "POWER_PLANT")),
    ):
        for building in buildings:
            required = (("BuildingType", "BUILDING_" + building),)
            if not pays(NOBEL, "BBG_SWEDEN_BONUS_GPP_BUILDING_" + building,
                        "CITIES_ADJUST_GREAT_PERSON_POINT", 1,
                        ("GreatPersonClassType", "GREAT_PERSON_CLASS_" + person),
                        ("REQUIREMENT_CITY_HAS_BUILDING", "0", required, None)):
                return False
    return pays(NOBEL, "TRAIT_GREATPERSON_FAVOR_MODIFIER", "ADJUST_GREATPERSON_FAVOR_MODIFIER", 20)
