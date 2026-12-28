"""District specialists and Great Person income in league play."""

import civ6_fidelity as fidelity

# Replacements inherit their family's values unless their own row differs.
SPECIALISTS = {
    "campus": {"science": 3},
    "holy_site": {"faith": 3},
    "encampment": {"gold": 2, "production": 2},
    "harbor": {"food": 1, "gold": 3},
    "theater_square": {"culture": 3},
    "industrial_zone": {"production": 3},
    "seowon": {"science": 3, "food": 1},
}
POINTS = {"lavra": {"prophet": 1}, "royal_navy_dockyard": {"admiral": 1}}


def lavra_matches(db):
    grants = {}
    for key, kind, owner, target, field, value in db.execute("""
            SELECT ModifierId, ModifierType, OwnerRequirementSetId, SubjectRequirementSetId, Name, Value
            FROM TraitModifiers JOIN Modifiers USING(ModifierId) LEFT JOIN ModifierArguments USING(ModifierId)
            WHERE TraitType='TRAIT_CIVILIZATION_DISTRICT_LAVRA'
            AND ModifierId!='TRAIT_EXPENDED_GREAT_PERSON_TILES'
    """):
        if kind != "MODIFIER_PLAYER_CITIES_ADJUST_GREAT_PERSON_POINT_BASE" or owner is not None:
            return False
        grants.setdefault((key, target), {})[field] = value
    if grants != {
        ("TRAIT_SHRINE_WRITING_POINTS", "REQUIREMENTS_CITY_HAS_TEMPLE"):
            {"Amount": "1", "GreatPersonClassType": "GREAT_PERSON_CLASS_WRITER"},
        ("TRAIT_TEMPLE_ARTIST_POINTS", "REQUIREMENTS_CITY_HAS_TIER3RELIGIOUS"):
            {"Amount": "1", "GreatPersonClassType": "GREAT_PERSON_CLASS_ARTIST"},
    }:
        return False
    worship = {"CATHEDRAL", "DAR_E_MEHR", "GURDWARA", "MEETING_HOUSE", "MOSQUE",
               "PAGODA", "STUPA", "SYNAGOGUE", "WAT"}
    for target, test, buildings in (("TEMPLE", "ALL", {"TEMPLE"}), ("TIER3RELIGIOUS", "ANY", worship)):
        rows = db.execute("""
            SELECT RequirementSetType, RequirementType, Inverse, Name, Value
            FROM RequirementSets JOIN RequirementSetRequirements USING(RequirementSetId)
            JOIN Requirements USING(RequirementId) LEFT JOIN RequirementArguments USING(RequirementId)
            WHERE RequirementSetId=?
        """, ("REQUIREMENTS_CITY_HAS_" + target,))
        if set(map(tuple, rows)) != {
            ("REQUIREMENTSET_TEST_" + test, "REQUIREMENT_CITY_HAS_BUILDING", 0, "BuildingType", "BUILDING_" + name)
            for name in buildings
        }:
            return False
    return True


def apply(db, districts):
    """Require every resolved replacement to match the specialist rules."""
    if not lavra_matches(db):
        raise ValueError("Lavra Writer or Artist grants changed")
    for table, key, prefix, values in (
        ("District_CitizenYieldChanges", "citizen_yields", "YIELD_", SPECIALISTS),
        ("District_GreatPersonPoints", "great_person_points", "GREAT_PERSON_CLASS_", POINTS),
    ):
        expected = {}
        for name, district in districts.items():
            value = values.get(name, district.get(key, {}))
            if key == "citizen_yields" and not value and "replaces" in district:
                family = district["replaces"]
                value = values.get(family, districts[family].get(key, {}))
            if value:
                expected[name] = value
        actual = {}
        for district, field, value in db.execute("SELECT * FROM " + table):
            name = "dzong" if district == "DISTRICT_SUK_DZONG" else fidelity.slug(district, "DISTRICT_")
            actual.setdefault(name, {})[field.removeprefix(prefix).lower()] = value
        if actual != expected:
            changed = sorted(k for k in actual.keys() | expected.keys() if actual.get(k) != expected.get(k))
            raise ValueError(f"League {table} differ for {changed}")
    for key, values in (("citizen_yields", SPECIALISTS), ("great_person_points", POINTS)):
        for name, row in values.items():
            districts[name][key] = row.copy()
    return 10
