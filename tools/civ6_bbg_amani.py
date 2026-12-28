"""Check BBG's Diplomat promotions, conditional grants and route properties."""

from collections import Counter


TITLES = {
    "GOVERNOR_PROMOTION_AMBASSADOR_MESSENGER": None,
    "BBG_GOVERNOR_PROMOTION_NEGOTIATOR": "negotiator",
    "GOVERNOR_PROMOTION_AMBASSADOR_AFFLUENCE": "affluence",
    "GOVERNOR_PROMOTION_LOCAL_INFORMANTS": "local_informants",
    "GOVERNOR_PROMOTION_AMBASSADOR_FOREIGN_INVESTOR": "foreign_investor",
    "GOVERNOR_PROMOTION_AMBASSADOR_PUPPETEER": "puppeteer",
}

RESOURCES = ("HORSES", "IRON", "NITER", "COAL", "ALUMINUM", "OIL", "URANIUM")
PLAZA = (
    ("GOV_TALL", "GOV_WIDE", "GOV_CONQUEST"),
    ("GOV_CITYSTATES", "GOV_FAITH", "GOV_SPIES", "QUEENS_BIBLIOTHEQUE"),
    ("GOV_MILITARY", "GOV_SCIENCE", "GOV_CULTURE"),
)


def conditions(db, name, test, requirements):
    rows = db.execute("""
        SELECT s.RequirementSetType, r.RequirementId, r.RequirementType, r.Inverse, a.Name, a.Value
        FROM RequirementSets s JOIN RequirementSetRequirements j USING(RequirementSetId)
        JOIN Requirements r USING(RequirementId) LEFT JOIN RequirementArguments a USING(RequirementId)
        WHERE s.RequirementSetId = ?""", (name,))
    groups = {}
    for logic, requirement, kind, inverse, key, value in rows:
        if logic != "REQUIREMENTSET_TEST_" + test or str(inverse).lower() not in ("0", "false"):
            raise ValueError(f"changed test or negation in {name}")
        groups.setdefault((requirement, kind), []).append((key, str(value)))
    actual = Counter((kind, tuple(sorted(args))) for (_, kind), args in groups.items())
    expected = Counter(("REQUIREMENT_" + kind, tuple(sorted(args.items()))) for kind, args in requirements)
    if actual != expected:
        raise ValueError(f"changed conditions in {name}")


def rule(kind, subject=None, **kwargs):
    return "MODIFIER_" + kind, subject, tuple(sorted((k, str(v)) for k, v in kwargs.items()))


def check(db, title, actual):
    """All gates matter. Matching only the displayed Amount can double a grant."""
    name = TITLES[title]
    if name is None:
        expected = [rule("GOVERNOR_ADJUST_CITY_ENVOYS", Amount=2)]
        result = {"city_state_envoys": 2, "city_state_route_food": 2, "city_state_route_production": 2}
        gate = "CITY_HAS_OWN_AMANI_TRADEROUT_REQSET_BBG"
        conditions(db, gate, "ALL", [
            ("PLOT_PROPERTY_MATCHES", {"PropertyName": flag, "PropertyMinimum": "1"})
            for flag in ("AMANI_ESTABLISHED_CS", "TRADER_TO_AMANI_CS")
        ])
        for resource in ("FOOD", "PRODUCTION"):
            expected.append(rule("PLAYER_CITIES_ADJUST_CITY_YIELD_CHANGE", gate,
                                 YieldType="YIELD_" + resource, Amount=2))
        rows = db.execute("""
            SELECT m.ModifierId, m.ModifierType, m.OwnerRequirementSetId
            FROM TraitModifiers a JOIN Modifiers m USING(ModifierId)
            WHERE a.TraitType='TRAIT_LEADER_MAJOR_CIV' AND m.SubjectRequirementSetId=?""", (gate,))
        for modifier, kind, owner in rows:
            if owner:
                raise ValueError("unexpected Amani trader restriction")
            args = db.execute("SELECT Name, Value FROM ModifierArguments WHERE ModifierId=?", (modifier,))
            actual.append((kind, gate, tuple(sorted((key, str(val)) for key, val in args))))
    elif name == "negotiator":
        expected = [rule("PLAYER_CITIES_ADJUST_INNER_DEFENSE", Amount=5),
                    rule("CITY_ADJUST_SIEGE_PROTECTION", Protected=1)]
        result = {"garrison_strength": 5, "city_siege_immunity": 1}
    elif name == "affluence":
        expected = []
        for res in RESOURCES:
            gate = f"BBG_PLAYER_CAN_SEE_RESOURCE_{res}_REQSET"
            args = {"ResourceType": "RESOURCE_" + res}
            conditions(db, gate, "ALL", [("PLAYER_HAS_RESOURCE_VISIBILITY", args)])
            expected.append(rule("PLAYER_ADJUST_FREE_RESOURCE_IMPORT_EXTRACTION", gate, Amount=2, **args))
        result = {"revealed_strategic_per_turn": 2}
    elif name == "local_informants":
        expected = [rule("CITY_ADJUST_SPY_BONUS", Amount=3),
                    rule("GOVERNOR_ADJUST_GOVERNOR_IDENTITY_PRESSURE", Amount=4, DomesticCities=1)]
        result = {"enemy_spy_level": -3, "nearby_city_loyalty": 4}
    elif name == "foreign_investor":
        expected = []
        for tier, buildings in enumerate(PLAZA, 1):
            gate = f"BBG_PLAYER_HAS_GOV_T{tier}_REQSET"
            conditions(db, gate, "ANY", [
                ("PLAYER_HAS_BUILDING", {"BuildingType": "BUILDING_" + building}) for building in buildings
            ])
            expected.append(rule("PLAYER_ADJUST_EXTRA_FAVOR_PER_TURN", gate, Amount=1))
            expected.append(rule("PLAYER_ADJUST_INFLUENCE_POINTS_PER_TURN", gate, Amount=1))
        result = {"favor_per_plaza_tier": 1, "influence_per_plaza_tier": 1}
    else:
        assert name == "puppeteer"
        expected = [rule("GOVERNOR_ADJUST_CITY_ENVOYS_MODIFIER", Percent=100)]
        result = {"city_state_envoys_multiplier": 2}
    if Counter(expected) != Counter(actual):
        raise ValueError(f"changed Amani grants for {title}")
    return result
