"""Group only equivalent Merchant bonuses on the exact recipients in BBG."""

DISTRICTS = ("COMMERCIAL_HUB", "HARBOR")
BOTH = "BBG_CITY_HAS_MARKET_AND_LIGHTHOUSE_REQSET"
FORESTRY = "BBG_PLOT_HAS_ANY_FEATURE_NO_IMPROVEMENTS_OR_BREATHTAKING_REQSET"
UNIMPROVED = "PLOT_HAS_ANY_FEATURE_NO_IMPROVEMENTS"
ECONOMICS = "BBG_UTILS_PLAYER_HAS_TECH_ECONOMICS"
PASSING = "CITY_ADJUST_YIELD_FROM_FOREIGN_TRADE_ROUTES_PASSING_THROUGH"


def check(db, name, *terms, mode="ALL"):
    rows = db.execute("""
        SELECT RequirementSetType, RequirementType, Inverse, Name, Value
        FROM RequirementSets JOIN RequirementSetRequirements USING (RequirementSetId)
        JOIN Requirements USING (RequirementId) LEFT JOIN RequirementArguments USING (RequirementId)
        WHERE RequirementSetId = ?""", (name,)).fetchall()
    wanted = {("REQUIREMENTSET_TEST_" + mode, "REQUIREMENT_" + term, inverse, key, value)
              for term, inverse, key, value in terms}
    if len(rows) != len(wanted) or set(rows) != wanted:
        raise ValueError(f"{name}: Reyna conditions changed")


def key(kind, owner=None, subject=None, **args):
    return "MODIFIER_" + kind, owner, subject, tuple(sorted(args.items()))


def expected(db, title):
    """The rows that must each occur exactly once on the given title."""
    ability = title.removeprefix("GOVERNOR_PROMOTION_MERCHANT_")
    if ability == "LAND_ACQUISITION":
        return {
            key("SINGLE_CITY_CULTURE_BORDER_EXPANSION"): "border_growth_pct",
            key(PASSING, YieldType="YIELD_GOLD"): "incoming_foreign_trade_gold",
        }
    if ability == "TAX_COLLECTOR":
        return {
            key("CITY_ADJUST_CITIZEN_GOLD_PER_TURN"): "gold_per_pop",
            key("PLAYER_ADJUST_TRADE_ROUTE_CAPACITY"): "trade_route_capacity",
        }
    if ability == "HARBORMASTER":
        check(db, BOTH, ("CITY_HAS_BUILDING", 0, "BuildingType", "BUILDING_MARKET"),
              ("CITY_HAS_BUILDING", 0, "BuildingType", "BUILDING_LIGHTHOUSE"))
        rows = {key("PLAYER_ADJUST_TRADE_ROUTE_CAPACITY", subject=BOTH): "market_lighthouse_capacity"}
        for district in DISTRICTS:
            need = "DISTRICT_IS_" + district
            check(db, need, ("DISTRICT_TYPE_MATCHES", 0, "DistrictType", "DISTRICT_" + district))
            row = key("CITY_DISTRICTS_ADJUST_YIELD_MODIFIER", subject=need, YieldType="YIELD_GOLD")
            rows[row] = "commercial_harbor_adjacency_pct"
        return rows
    if ability == "FORESTRY_MANAGEMENT":
        check(db, FORESTRY, ("REQUIREMENTSET_IS_MET", 0, "RequirementSetId", UNIMPROVED),
              ("PLOT_IS_APPEAL_BETWEEN", 0, "MinimumAppeal", "4"), mode="ANY")
        check(db, UNIMPROVED, ("PLOT_HAS_ANY_FEATURE", 0, None, None),
              ("PLOT_HAS_ANY_IMPROVEMENT", 1, None, None))
        return {
            key("GOVERNOR_ADJUST_FEATURE_NO_IMPROVEMENT_APPEAL"): "appeal",
            key("CITY_PLOT_YIELDS_ADJUST_PLOT_YIELD", subject=FORESTRY, YieldType="YIELD_GOLD"):
                "forestry_gold",
        }
    if ability == "CONTRACTOR":
        # The Premier database adds the Jahazi. Verify all members of each
        # ruleset's support formation before grouping their discounts.
        units = db.execute("SELECT UnitType FROM Units WHERE FormationClass='FORMATION_CLASS_SUPPORT'")
        return {
            key("CITY_ADJUST_CAN_PURCHASE_DISTRICTS", CanPurchase="1"): "gold_purchase_districts",
            key("SINGLE_CITY_ADJUST_ALL_BUILDINGS_PURCHASE_COST"): "building_purchase_discount_pct",
            **{key("SINGLE_CITY_ADJUST_UNIT_PURCHASE_COST", UnitType=unit): "support_purchase_discount_pct"
               for unit, in units},
        }
    if ability == "BBG_GOVERNOR_PROMOTION_MANAGER":
        check(db, ECONOMICS, ("PLAYER_HAS_TECHNOLOGY", 0, "TechnologyType", "TECH_ECONOMICS"))
        return {key(PASSING, owner=owner, YieldType=kind): name
                for owner, name in [(None, "foreign_exchange"), (ECONOMICS, "economics_foreign_exchange")]
                for kind in ("YIELD_SCIENCE", "YIELD_CULTURE")}
    raise ValueError(f"{title}: unknown Reyna promotion")


def collect(remaining, result, kind, owner, subject, args):
    raw = args.pop("Amount", None)
    row = kind, owner, subject, tuple(sorted(args.items()))
    effect = remaining.pop(row, None)
    if effect is None or (effect == "gold_purchase_districts") != (raw is None):
        raise ValueError(f"unexpected Reyna modifier {row}")
    amount = 1 if raw is None else int(raw)
    if result.setdefault(effect, amount) != amount:
        raise ValueError(f"unequal Reyna bonuses for {effect}")
