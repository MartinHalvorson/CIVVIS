"""Conditional and grouped benefits of the Cardinal in the league.

Combat pressure and passive pressure share a switch in the simulator.
Curator has one coefficient for all six object types. Verify both groups
before emitting one value.
"""

CONNOISSEUR = "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR"
CURATOR = "GOVERNOR_PROMOTION_MERCHANT_CURATOR"
CITADEL = "GOVERNOR_PROMOTION_CARDINAL_CITADEL_OF_GOD"
SIX = "BBG_REQUIRES_PLOT_SIX_TILES_AWAY_REQSET"
HAS_SITE = "BBG_CITY_HAS_DISTRICT_HOLY_SITE"
PROPHET = "DISTRICT_IS_HOLY_SITE"
OBJECTS = {"GREATWORKOBJECT_" + name for name in
           ("LANDSCAPE", "MUSIC", "PORTRAIT", "RELIGIOUS", "SCULPTURE", "WRITING")}


def require(db, group, kind, args):
    rows = db.execute("""
        SELECT r.RequirementType, r.Inverse, a.Name, a.Value FROM RequirementSets s
        JOIN RequirementSetRequirements USING (RequirementSetId)
        JOIN Requirements r USING (RequirementId)
        LEFT JOIN RequirementArguments a USING (RequirementId)
        WHERE RequirementSetId=? AND RequirementSetType='REQUIREMENTSET_TEST_ALL'
    """, (group,)).fetchall()
    actual = sorted((name, int(inverse), key, str(value)) for name, inverse, key, value in rows)
    expected = sorted(("REQUIREMENT_" + kind, 0, key, value) for key, value in args.items())
    if actual != expected:
        raise ValueError(f"changed requirement {group}: {actual}")


def collect(db, title, kind, subject, args, group):
    """Return True only for a recognized special case. Other rows go to EFFECTS."""
    if title == CURATOR and kind == "MODIFIER_SINGLE_CITY_ADJUST_TOURISM" and not subject:
        if set(args) != {"GreatWorkObjectType", "ScalingFactor"}:
            raise ValueError("unexpected Curator tourism")
        field = args["GreatWorkObjectType"]
        value = int(args["ScalingFactor"]) - 100
    elif title == CONNOISSEUR and not subject and kind in (
            "MODIFIER_SINGLE_CITY_RELIGION_IGNORE_COMBAT", "MODIFIER_SINGLE_CITY_RELIGION_IGNORE_PRESSURE"):
        if args != {"Enable": "1"}:
            raise ValueError("changed religious protection")
        field = kind.rsplit("_", 1)[1]
        value = 1
    elif title == CITADEL and subject == SIX and kind == "MODIFIER_PLAYER_CITIES_ATTACH_MODIFIER":
        if set(args) != {"ModifierId"}:
            raise ValueError("unexpected Faith attachment")
        require(db, SIX, "PLOT_ADJACENT_TO_OWNER", {"MinDistance": "0", "MaxDistance": "6"})
        require(db, HAS_SITE, "CITY_HAS_DISTRICT", {"DistrictType": "DISTRICT_HOLY_SITE"})
        attached = db.execute("""
            SELECT m.ModifierType, m.OwnerRequirementSetId, m.SubjectRequirementSetId, a.Name, a.Value
            FROM Modifiers m JOIN ModifierArguments a USING (ModifierId) WHERE ModifierId=?
        """, (args["ModifierId"],)).fetchall()
        data = {key: val for mod, owner, req, key, val in attached
                if mod == "MODIFIER_SINGLE_CITY_ADJUST_YIELD_CHANGE" and not owner and req == HAS_SITE}
        if len(attached) != 2 or data.get("YieldType") != "YIELD_FAITH" or "Amount" not in data:
            raise ValueError("unexpected Holy Site Faith")
        field = "nearby_holy_site_faith"
        value = int(data["Amount"])
    elif (title == CITADEL and subject == PROPHET
          and kind == "MODIFIER_SINGLE_CITY_DISTRICTS_ADJUST_GREAT_PERSON_POINTS"):
        require(db, PROPHET, "DISTRICT_TYPE_MATCHES", {"DistrictType": "DISTRICT_HOLY_SITE"})
        if set(args) != {"Amount", "GreatPersonClassType"} or args["GreatPersonClassType"] != "GREAT_PERSON_CLASS_PROPHET":
            raise ValueError("unexpected Prophet points")
        field = "holy_site_prophet_points"
        value = int(args["Amount"])
    else:
        return False
    if field in group:
        raise ValueError(f"{title}: duplicate {field}")
    group[field] = value
    return True


def combine(title, group):
    if title == CURATOR:
        if group.keys() != OBJECTS or len(set(group.values())) != 1:
            raise ValueError("Curator object bonuses differ")
        return {"great_work_tourism_pct": next(iter(group.values()))}
    if title == CONNOISSEUR:
        if group != {"COMBAT": 1, "PRESSURE": 1}:
            raise ValueError("incomplete Connoisseur protection")
        return {"ignore_foreign_religious_pressure": 1}
    if title == CITADEL and group.keys() != {"nearby_holy_site_faith", "holy_site_prophet_points"}:
        raise ValueError("incomplete Citadel of God bonuses")
    return group
