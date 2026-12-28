"""Retirements whose target, gift or activation conditions change in BBG.

Read the actions attached to each person, not just matching modifier names.
Magellan's old modifier still exists but is now attached to Chola.
"""

from contextlib import closing
from pathlib import Path
import sqlite3


def action(kind, *, target="UNIT_GREATPERSON", once=True, permanent=True, subject=None,
           **arguments):
    return (target, kind, int(once), int(permanent), None, subject, tuple(sorted(arguments.items())))


def unit(name, experience="-1"):
    return action("PLAYER_UNIT_GRANT_UNIT_WITH_EXPERIENCE", UnitType="UNIT_" + name,
                  Experience=experience, UniqueOverride="1")


def resource(name, amount="2"):
    return action("PLAYER_ADJUST_FREE_RESOURCE_EXTRACTION", ResourceType="RESOURCE_" + name,
                  Amount=amount)


def ships(formation):
    return action("PLAYER_CITIES_ADJUST_MILITARY_UNITS_PRODUCTION", once=False,
                  Amount="25", PromotionClass="PROMOTION_CLASS_NAVAL_" + formation)


ALONE = {"NoMilitaryUnit": 1}
ACTIVATIONS = {
    "aethelflaed": (ALONE, [
        action("PLAYER_GRANT_UNIT_IN_CAPITAL", UnitType="UNIT_TREBUCHET",
               AllowUniqueOverride="1", Amount="1"),
    ]),
    "boudica": (ALONE, [
        action("PLAYER_GRANT_UNIT_IN_CAPITAL", UnitType="UNIT_MILITARY_ENGINEER",
               Amount="1", subject="PLAYER_HAS_AT_LEAST_ONE_CITY_REQUIREMENTS"),
    ]),
    "dandara": (ALONE, [
        action("SINGLE_CITY_GRANT_UNIT_BY_CLASS_IN_NEAREST_CITY",
               UnitPromotionClassType="PROMOTION_CLASS_SUPPORT"),
    ]),
    "douglas_macarthur": (ALONE, [unit("TANK"), resource("URANIUM")]),
    "ferdinand_magellan": ({}, [
        action("PLAYER_UNITS_GRANT_ABILITY", target="PLAYER", once=False,
               AbilityType="ABILITY_CHOLA_NAVAL_COMBAT"),
    ]),
    "francis_drake": (ALONE, [
        unit("PRIVATEER"), ships("RANGED"), ships("RAIDER"),
        action("PLAYER_UNITS_GRANT_ABILITY", target="PLAYER", once=False,
               AbilityType="ABILITY_FRANCIS_DRAKE_PLUNDER_BONUS"),
    ]),
    "joan_of_arc": ({"MilitaryUnitDomain": "DOMAIN_LAND",
                     "UnitMilitaryFormation": "STANDARD_MILITARY_FORMATION"}, [
        action("PLAYER_UNIT_ADJUST_MILITARY_FORMATION", target="UNIT_DOMAIN_MILITARY_IN_TILE",
               MilitaryFormationType="ARMY_MILITARY_FORMATION"),
    ]),
    "napoleon_bonaparte": (ALONE, [unit("OBSERVATION_BALLOON", "0")]),
    "rajendra_chola": ({"VisibleLuxury": 1}, [
        action("PLAYER_GRANT_YIELD", Amount="300", YieldType="YIELD_GOLD"),
        action("PLAYER_GRANT_FREE_RESOURCE_FROM_UNIT_PLOT", Amount="1"),
    ]),
    "rani_lakshmibai": (ALONE, [unit("HELICOPTER"), resource("OIL", "1")]),
    "simon_bolivar": (ALONE, [unit("TANK"), resource("OIL")]),
    "sudirman": ({"OwnedTile": 1, "CompletedDistrictType": "DISTRICT_CITY_CENTER"},
                 [unit("FIGHTER"), resource("ALUMINUM")]),
}


def actions(db, name):
    key = "GREAT_PERSON_INDIVIDUAL_" + name.upper()
    person = db.execute("SELECT * FROM GreatPersonIndividuals WHERE GreatPersonIndividualType=?",
                        (key,)).fetchone()
    if not person:
        return None
    requirements = {k.removeprefix("ActionRequires"): person[k] for k in person.keys()
                    if k.startswith("ActionRequires") and person[k]}
    grants = []
    for row in db.execute("""
            SELECT AttachmentTargetType, ModifierType, RunOnce, Permanent,
                   OwnerRequirementSetId, SubjectRequirementSetId, ModifierId
            FROM GreatPersonIndividualActionModifiers LEFT JOIN Modifiers USING (ModifierId)
            WHERE GreatPersonIndividualType=?""", (key,)):
        target, kind, once, permanent, owner, subject, modifier = row
        if not target or not kind:
            return None
        # The game stores SQL booleans as 1 or 0 in its final gameplay cache.
        args = tuple((k, {"true": "1", "false": "0"}.get(str(v).lower(), v))
                     for k, v in db.execute(
                         "SELECT Name, Value FROM ModifierArguments WHERE ModifierId=? ORDER BY Name",
                         (modifier,)))
        grants.append((target.removeprefix("GREAT_PERSON_ACTION_ATTACHMENT_TARGET_"),
                       kind.removeprefix("MODIFIER_"), once, permanent, owner, subject, args))
    return requirements, sorted(grants)


def sole_requirement(db, group, kind, name, value):
    rows = db.execute("""
        SELECT RequirementSetType, RequirementType, Inverse, Name, Value
        FROM RequirementSets JOIN RequirementSetRequirements USING (RequirementSetId)
        LEFT JOIN Requirements USING (RequirementId)
        LEFT JOIN RequirementArguments USING (RequirementId)
        WHERE RequirementSetId=?""", (group,))
    return [tuple(row) for row in rows] == [("REQUIREMENTSET_TEST_ALL", kind, 0, name, value)]


def naval_bonus(db, ability, kind, amount):
    classes = {row[0] for row in db.execute("SELECT Tag FROM TypeTags WHERE Type=?", (ability,))}
    grants = [tuple(row) for row in db.execute("""
        SELECT ModifierType, OwnerRequirementSetId, SubjectRequirementSetId, Name, Value
        FROM UnitAbilityModifiers JOIN Modifiers USING (ModifierId)
        LEFT JOIN ModifierArguments USING (ModifierId) WHERE UnitAbilityType=?""", (ability,))]
    return (classes == {"CLASS_NAVAL_" + s for s in ("MELEE", "RANGED", "RAIDER", "CARRIER")}
            and grants == [(kind, None, None, "Amount", amount)])


def changes(path: Path):
    """Return complete replacements of the changed fields. Remove the old
    relic, formation, conversion or loyalty effects before adding the new ones."""
    with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        db.row_factory = sqlite3.Row
        for name, (requires, grants) in ACTIVATIONS.items():
            if actions(db, name) != (requires, sorted(grants)):
                raise ValueError(f"{name} has different actions or retirement conditions")
        if not sole_requirement(db, "PLAYER_HAS_AT_LEAST_ONE_CITY_REQUIREMENTS",
                                "REQUIREMENT_PLAYER_HAS_AT_LEAST_NUMBER_CITIES", "Amount", "1"):
            raise ValueError("Boudica has a different city requirement")
        if not naval_bonus(db, "ABILITY_CHOLA_NAVAL_COMBAT",
                           "MODIFIER_UNIT_ADJUST_COMBAT_STRENGTH", "3"):
            raise ValueError("Magellan gives a different naval combat bonus")
        if not naval_bonus(db, "ABILITY_FRANCIS_DRAKE_PLUNDER_BONUS",
                           "MODIFIER_PLAYER_UNIT_ADJUST_PLUNDER_YIELDS", "50"):
            raise ValueError("Drake gives a different plunder bonus")

    alone = {"alone": True}
    return {
        "aethelflaed": {"retires": alone, "gifts": {"unit": "trebuchet", "unit_site": "capital"}},
        "boudica": {"retires": alone, "gifts": {"unit": "military_engineer", "unit_site": "capital"}},
        "dandara": {"gifts": {"unit_class": "support", "unit_site": "nearest_city"}},
        "douglas_macarthur": {"effects": {"uranium_per_turn": 2}},
        "ferdinand_magellan": {"effects": {"naval_combat_strength": 3}},
        "francis_drake": {"effects": {"naval_trade_plunder_pct": 50,
                                      "naval_ranged_production_pct": 25,
                                      "naval_raider_production_pct": 25}},
        "joan_of_arc": {"effects": {"land_unit_formation": 2},
                        "retires": {"with": "land", "single": True}},
        "napoleon_bonaparte": {"retires": alone, "effects": {},
                               "gifts": {"unit": "observation_balloon"}},
        "rajendra_chola": {"effects": {"gold": 300, "plot_luxury": 1}},
        "rani_lakshmibai": {"effects": {"oil_per_turn": 1},
                            "gifts": {"unit": "helicopter", "unit_promoted": True}},
        "simon_bolivar": {"effects": {"oil_per_turn": 2}, "retires": alone,
                          "gifts": {"unit": "tank", "unit_promoted": True}},
        "sudirman": {"effects": {"aluminum_per_turn": 2},
                     "gifts": {"unit": "fighter", "unit_promoted": True}},
    }
