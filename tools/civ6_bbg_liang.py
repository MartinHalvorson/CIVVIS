"""Check Liang's nested, plot and improvement modifiers before projecting them."""

from contextlib import closing
import sqlite3


IMPROVED = "BBG_PLOT_HAS_IMPROVED_RESOURCE"
SETTLED = "BBG_PLOT_HAS_SETTLED_RESOURCE"
FLOOD = "BBG_REQUIRES_PLOT_HAS_FLOODPLAINS"
SOIL = "BBG_REQUIRES_PLOT_HAS_VOLCANIC_SOIL"
RESOURCE = ("PLOT_HAS_ANY_RESOURCE", None, None)
FILTERS = {
    "UNIT_IS_BUILDER": ("ALL", {("UNIT_TYPE_MATCHES", "UnitType", "UNIT_BUILDER")}),
    IMPROVED: ("ALL", {RESOURCE, ("PLOT_HAS_ANY_IMPROVEMENT", None, None)}),
    SETTLED: ("ALL", {RESOURCE, ("PLOT_DISTRICT_TYPE_MATCHES", "DistrictType", "DISTRICT_CITY_CENTER")}),
    FLOOD: ("ANY", {("PLOT_FEATURE_TYPE_MATCHES", "FeatureType", "FEATURE_FLOODPLAINS" + suffix)
                    for suffix in ("", "_GRASSLAND", "_PLAINS")}),
    SOIL: ("ANY", {("PLOT_FEATURE_TYPE_MATCHES", "FeatureType", "FEATURE_VOLCANIC_SOIL")}),
}
PLOTS = {
    "BBG_AGRICULTURE_PROMOTION": ("improved_resource_food", "FOOD", {IMPROVED, SETTLED}),
    "GOVERNOR_PROMOTION_ZONING_COMMISSIONER":
        ("improved_resource_production", "PRODUCTION", {IMPROVED, SETTLED}),
    "GOVERNOR_PROMOTION_REINFORCED_INFRASTRUCTURE":
        ("floodplain_volcanic_production", "PRODUCTION", {FLOOD, SOIL}),
}
GUILD = "GOVERNOR_PROMOTION_BUILDER_GUILDMASTER"


def verify_filter(db, subject):
    mode, terms = FILTERS[subject]
    expected = {("REQUIREMENTSET_TEST_" + mode, "REQUIREMENT_" + term, 0, key, value)
                for term, key, value in terms}
    actual = db.execute("""
        SELECT RequirementSetType,RequirementType,Inverse,Name,Value
        FROM RequirementSets JOIN RequirementSetRequirements USING (RequirementSetId)
        JOIN Requirements USING (RequirementId) LEFT JOIN RequirementArguments USING (RequirementId)
        WHERE RequirementSetId = ?""", (subject,)).fetchall()
    if len(actual) != len(expected) or set(actual) != expected:
        raise ValueError(f"{subject}: conditions changed")


def collect(db, title, kind, subject, args, parts):
    if title == GUILD and kind == "MODIFIER_SINGLE_CITY_ATTACH_MODIFIER" and not subject:
        if parts or args.keys() != {"ModifierId"}:
            raise ValueError("unexpected Guildmaster attachment")
        rows = db.execute("""
            SELECT ModifierType,OwnerRequirementSetId,SubjectRequirementSetId,Name,Value
            FROM Modifiers JOIN ModifierArguments USING (ModifierId) WHERE ModifierId = ?""",
            (args["ModifierId"],)).fetchall()
        if len(rows) != 1 or rows[0][:4] != (
                "MODIFIER_SINGLE_CITY_BUILDER_CHARGES", None, "UNIT_IS_BUILDER", "Amount"):
            raise ValueError("unexpected Guildmaster charge")
        verify_filter(db, "UNIT_IS_BUILDER")
        parts["builder_charges"] = int(rows[0][4])
        return True
    if title not in PLOTS or kind != "MODIFIER_CITY_PLOT_YIELDS_ADJUST_PLOT_YIELD":
        return False
    _, yield_type, filters = PLOTS[title]
    if (subject in parts or subject not in filters or args.keys() != {"Amount", "YieldType"}
            or args["YieldType"] != "YIELD_" + yield_type):
        raise ValueError(f"{title}: unexpected plot modifier")
    verify_filter(db, subject)
    parts[subject] = int(args["Amount"])
    return True


def combine(title, parts):
    if title == GUILD:
        if not parts:
            raise ValueError("missing Guildmaster charge")
        return parts
    if title not in PLOTS:
        return {}
    effect, _, filters = PLOTS[title]
    if parts.keys() != filters or len(set(parts.values())) != 1:
        raise ValueError(f"{title}: incomplete or unequal tile bonuses")
    return {effect: next(iter(parts.values()))}


def improvements(path, rows):
    with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
        types = ("IMPROVEMENT_CITY_PARK", "IMPROVEMENT_FISHERY")
        builders = db.execute("""
            SELECT ImprovementType,TraitType,UnitType,ConsumesCharge,ValidRepairOnly
            FROM Improvements JOIN Improvement_ValidBuildUnits USING (ImprovementType)
            WHERE ImprovementType IN (?,?) ORDER BY ImprovementType""", types).fetchall()
        if builders != [(types[0], "TRAIT_CIVILIZATION_NO_PLAYER", "UNIT_BUILDER", 1, 0),
                        (types[1], None, "UNIT_BUILDER", 1, 0)]:
            raise ValueError("City Park or Fishery builder permissions changed")
        grants = db.execute("""
            SELECT ImprovementType,ModifierType,OwnerRequirementSetId,SubjectRequirementSetId,Name,Value
            FROM ImprovementModifiers JOIN Modifiers USING (ModifierId)
            JOIN ModifierArguments USING (ModifierId) WHERE ImprovementType IN (?,?)
            ORDER BY ModifierType""", types).fetchall()
    if [g[:5] for g in grants] != [
            (types[0], "MODIFIER_SINGLE_CITY_ADJUST_IMPROVEMENT_" + key, None, None, "Amount")
            for key in ("AMENITY", "HOUSING")]:
        raise ValueError("City Park or Fishery modifiers changed")
    park = rows["city_park"]
    park["effects"].pop("adjacent_water_amenity")
    park["effects"].pop("liang_culture")
    park["effects"]["amenity"] = int(grants[0][5])
    park["housing"] = int(grants[1][5])
    rows["fishery"]["effects"].pop("liang_production")
