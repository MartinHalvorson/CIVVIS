"""What the league pays for the Audience Chamber, Foreign Ministry and Intelligence Agency.

Their other effects are the game's own. The Warlord's Throne is in ``civ6_bbg_overlay``.
"""

import civ6_ability_values as ability_values

GOVERNED = (None, (("REQUIREMENT_CITY_HAS_GOVERNOR", "0", (), None),))

# Building, modifier, its type, for which cities, its arguments, our effect and figure.
ROWS = (
    ("GOV_TALL", "GOV_TALL_HOUSING_BUFF", "CITIES_ADJUST_POLICY_HOUSING", GOVERNED,
     [("Amount", "3")], "audience_chamber", "governor_city_housing", 3),
    ("GOV_TALL", "GOV_TALL_AMENITY_BUFF", "CITIES_ADJUST_AMENITIES_FROM_GOVERNORS", GOVERNED,
     [("Amount", "1")], "audience_chamber", "governor_city_amenity", 1),
    ("GOV_TALL", "GOV_TALL_FOOD_BUFF", "CITIES_ADJUST_CITY_YIELD_CHANGE", GOVERNED,
     [("Amount", "3"), ("YieldType", "YIELD_FOOD")], "audience_chamber", "governor_city_food", 3),
    ("GOV_CITYSTATES", "GOV_BUILDING_CS_BONUS_INFLUENCE_CPLMOD", "ADJUST_INFLUENCE_POINTS_PER_TURN", None,
     [("Amount", "2")], "foreign_ministry", "influence_points", 2),
    ("GOV_CITYSTATES", "FOREIGN_MINISTRY_ENVOYS", "GRANT_INFLUENCE_TOKEN", None,
     [("Amount", "2")], "foreign_ministry", "envoys", 2),
    ("GOV_SPIES", "BBG_INTEL_AGENCY_SPY_PROD_BONUS", "UNITS_ADJUST_UNIT_PRODUCTION", None,
     [("Amount", "50"), ("UnitType", "UNIT_SPY")], "intelligence_agency", "spy_production_pct", 50),
)


def apply(tables, buildings) -> int:
    """Write the figures, once every row says what the engine does with them."""
    for building, modifier, kind, cities, arguments, ours, effect, figure in ROWS:
        said = ability_values.circumstances(tables, modifier, set())
        wanted = {
            "type": "MODIFIER_PLAYER_" + kind, "once": ("0", "0"),
            "for whom": None, "to what": cities, "arguments": arguments,
        }
        if ("BUILDING_" + building, modifier) not in tables["BuildingModifiers"] or said != wanted:
            raise ValueError(f"{modifier} differs from what the engine pays: {said}")
        buildings.setdefault(ours, {}).setdefault("effects", {})[effect] = figure
    return len(ROWS)
