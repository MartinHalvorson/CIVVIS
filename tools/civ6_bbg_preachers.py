"""Check the league's religious building grants against their active modifiers."""

import civ6_ability_values as abilities
from civ6_bbg_conditions import requirement


def apply(tables, buildings, wonders):
    held = abilities.attachments(tables)

    def check(building, modifier, kind, *, target=None, flags=("0", "0"), **args):
        owner = ("BuildingModifiers", "BUILDING_" + building)
        if held.get(modifier) != {owner} or abilities.circumstances(tables, modifier, set()) != {
            "type": "MODIFIER_" + kind, "once": flags, "for whom": None,
            "to what": (None, (target,)) if target else None,
            "arguments": sorted(args.items()),
        }:
            raise ValueError(f"Unexpected grant or requirements for {modifier}")

    check("STAVE_CHURCH", "STAVECHURCH_RESOURCE_FAITH", "CITY_PLOT_YIELDS_ADJUST_PLOT_YIELD",
          target=requirement("PLOT_RESOURCE_VISIBLE"), Amount="1", YieldType="YIELD_FAITH")
    check("STAVE_CHURCH", "STAVE_CHURCH_FAITHWOODSADJACENCY", "SINGLE_CITY_FEATURE_ADJACENCY",
          Amount="0", Description="LOC_STAVE_CHURCH_FOREST_FAITH", DistrictType="DISTRICT_HOLY_SITE",
          FeatureType="FEATURE_FOREST", YieldType="YIELD_FAITH")

    spreaders = {unit for unit, tag in tables["TypeTags"] if tag == "CLASS_RELIGIOUS_SPREAD"}
    if spreaders != {"UNIT_APOSTLE", "UNIT_MISSIONARY", "UNIT_INQUISITOR"}:
        raise ValueError("Unexpected religious spread class")
    check("MOSQUE", "MOSQUE_ADJUST_SPREAD_CHARGES", "SINGLE_CITY_RELIGIOUS_SPREADS",
          target=requirement("UNIT_TAG_MATCHES", ("Tag", "CLASS_RELIGIOUS_SPREAD")),
          flags=("0", "1"), Amount="2")
    check("MOSQUE", "BBG_MOSQUE_GRANT_MISSIONARY", "SINGLE_CITY_GRANT_UNIT_IN_CITY",
          flags=("1", "1"), Amount="1", UnitType="UNIT_MISSIONARY")
    # Stock modifier definitions can survive in the database after BBG
    # removes their links. They must not pay out alongside the new effects.
    for key in ("HAGIA_SOPHIA_ADJUST_RELIGIOUS_CHARGES", "MEENAKSHITEMPLE_FREE_GURU", "PAGODA_ADJUST_FAVOR"):
        if held.get(key):
            raise ValueError(f"Stock grant still active for {key}")
    check("PAGODA", "BBG_PAGODA_INFLUENCE", "PLAYER_ADJUST_INFLUENCE_POINTS_PER_TURN", Amount="1")
    if any(building == "BUILDING_DAR_E_MEHR" for building, _ in tables["Building_YieldsPerEra"]):
        raise ValueError("Unexpected era yield for BUILDING_DAR_E_MEHR")
    check("HAGIA_SOPHIA", "BBG_HAGIA_SOFIA_SCIENCE_SHRINE", "PLAYER_CITIES_ADJUST_BUILDING_YIELD_CHANGE",
          Amount="2", BuildingType="BUILDING_SHRINE", YieldType="YIELD_SCIENCE")
    check("MEENAKSHI_TEMPLE", "MEENAKSHI_TEMPLE_GRANT_FREE_APOSTLES", "SINGLE_CITY_GRANT_UNIT_IN_CITY",
          Amount="2", UnitType="UNIT_APOSTLE")
    check("MEENAKSHI_TEMPLE", "MEENAKSHITEMPLE_GURU_DISCOUNT", "PLAYER_CITIES_ADJUST_UNIT_PURCHASE_COST",
          Amount="30", UnitType="UNIT_GURU")
    for feature in ("FOREST", "JUNGLE"):
        check("MEENAKSHI_TEMPLE", "BBG_MEENAKSHI_FAITH_" + feature, "PLAYER_ADJUST_PLOT_YIELD",
              target=requirement("PLOT_FEATURE_TYPE_MATCHES", ("FeatureType", "FEATURE_" + feature)),
              Amount="1", YieldType="YIELD_FAITH")

    buildings["mosque"]["effects"].update(religious_unit_spread_charges=2, missionaries=1)
    del buildings["dar_e_mehr"]["effects"]["faith_per_era_since_built"]
    del buildings["pagoda"]["effects"]["diplomatic_favor"]
    buildings["pagoda"]["effects"]["influence_points"] = 1
    hagia = wonders["hagia_sophia"]["effects"]
    del hagia["religious_spread_charges"]
    hagia["empire_shrine_science"] = 2
    temple = wonders["meenakshi_temple"]["effects"]
    del temple["gurus"]
    temple.update(apostles=2, empire_woods_rainforest_faith=1)
    stave = buildings["stave_church"]["effects"]
    del stave["holy_site_woods_adjacency"]
    stave["visible_resource_faith"] = 1
