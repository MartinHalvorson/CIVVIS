"""Verify the BBG Grand Vizier and the actual recipients of his titles."""

from collections import Counter

RANGE = "PLOT_10_TILES_AWAY_MAX_REQUIREMENTS"
CENTER = "BBG_DISTRICT_IS_DISTRICT_CITY_CENTER_REQSET"
VIZIER = "GOVERNOR_IBRAHIM"
ABILITY = "TRAIT_LEADER_SULEIMAN_GOVERNOR"
TITLES = {
    "GOVERNOR_PROMOTION_PASHA": None,
    "GOVERNOR_PROMOTION_HEAD_FALCONER": "head_falconer",
    "GOVERNOR_PROMOTION_SERASKER": "serasker",
    "GOVERNOR_PROMOTION_KHASS_ODA_BASHI": "khass_oda_bashi",
    "GOVERNOR_PROMOTION_CAPOU_AGHA": "capou_agha",
    "GOVERNOR_PROMOTION_GRAND_VISIER": "grand_vizier",
}


def verify_assignment(db):
    leaders = db.execute("SELECT LeaderType FROM LeaderTraits WHERE TraitType=?", (ABILITY,)).fetchall()
    if leaders != [("LEADER_SULEIMAN",)]:
        raise ValueError("changed leader for the Grand Vizier")
    posts = db.execute("""
        SELECT TraitType, AssignCityState, AssignToMajor FROM Governors
        JOIN Governors_XP2 USING(GovernorType) WHERE GovernorType=?""", (VIZIER,)).fetchone()
    if posts != (ABILITY, 1, 1):
        raise ValueError("changed postings for the Grand Vizier")


def verify_gate(db, subject):
    args = db.execute("""
        SELECT r.RequirementId, s.RequirementSetType, r.RequirementType, r.Inverse, a.Name, a.Value
        FROM RequirementSets s JOIN RequirementSetRequirements USING(RequirementSetId)
        JOIN Requirements r USING(RequirementId) LEFT JOIN RequirementArguments a USING(RequirementId)
        WHERE RequirementSetId=?""", (subject,)).fetchall()
    kind, expected = {
        RANGE: ("REQUIREMENT_PLOT_ADJACENT_TO_OWNER", {"MinDistance": "0", "MaxDistance": "10"}),
        CENTER: ("REQUIREMENT_DISTRICT_TYPE_MATCHES", {"DistrictType": "DISTRICT_CITY_CENTER"}),
    }[subject]
    if (len({row[0] for row in args}) != 1 or len(args) != len(expected)
            or any(row[1:4] != ("REQUIREMENTSET_TEST_ALL", kind, 0) for row in args)
            or {row[4]: str(row[5]) for row in args} != expected):
        raise ValueError(f"changed governor condition {subject}")


def modifier(kind, amount, subject=None, **args):
    return "MODIFIER_" + kind, subject, tuple(sorted(dict(args, Amount=str(amount)).items()))


# Alliance progress uses quarter points in the database and whole points in
# the simulator. Check the actual yield keys for the two population titles.
GRANTS = {
    None: ([
        modifier("GOVERNOR_ADJUST_ALLIANCE_POINTS", 2),
        modifier("GOVERNOR_ADJUST_CITY_MILITARY_UNIT_PRODUCTION", 25),
    ], {"host_alliance_points": 0.5, "military_unit_production_pct": 25}),
    "head_falconer": ([
        modifier("SINGLE_CITY_ADJUST_CITY_YIELD_PER_POPULATION", 1, YieldType="YIELD_SCIENCE"),
    ], {"science_per_pop": 1}),
    "khass_oda_bashi": ([
        modifier("SINGLE_CITY_ADJUST_CITY_YIELD_PER_POPULATION", 1, YieldType="YIELD_CULTURE"),
    ], {"culture_per_pop": 1}),
    "serasker": ([
        modifier("GOVERNOR_ADJUST_DISTRICT_COMBAT_BONUS", 10, RANGE),
    ], {"district_attack_strength_nearby": 10}),
    "capou_agha": ([
        modifier("CITY_ADJUST_CITY_FRIENDLY_COMBAT_BONUS", 3),
        modifier("PLAYER_UNITS_ADJUST_MOVEMENT", 1, RANGE),
    ], {"city_unit_defense": 3, "nearby_unit_movement": 1}),
    "grand_vizier": ([
        modifier("CITY_DISTRICTS_ADJUST_DISTRICT_AMENITY", 5, CENTER),
        modifier("CITY_DISTRICTS_ADJUST_DISTRICT_HOUSING", 5, CENTER),
    ], {"city_amenities": 5, "city_center_housing": 5}),
}


def check(db, title, actual):
    key = TITLES[title]
    expected, effects = GRANTS[key]
    if Counter(actual) != Counter(expected):
        raise ValueError(f"changed grants for Ibrahim in {title}")
    if key is None:
        verify_assignment(db)
    for _, gate, _ in expected:
        if gate:
            verify_gate(db, gate)
    return effects.copy()
