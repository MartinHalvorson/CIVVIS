"""What the league's Wonders do: each effect against the row that is attached for it.

``apply`` writes the effects. ``census`` then goes over every modifier a Wonder has
in the league and not in the game, has no longer, or has with other conditions or
amounts: one that is neither written by a check nor named in ``LEFT_OUT`` stops the run.
"""

import civ6_ability_values as abilities
from civ6_bbg_conditions import requirement

FLOODPLAINS = ("FLOODPLAINS", "FLOODPLAINS_GRASSLAND", "FLOODPLAINS_PLAINS")
SHIPS = ("CARRIER", "MELEE", "RAIDER", "RANGED")
ERAS = ("ANCIENT", "CLASSICAL", "MEDIEVAL", "RENAISSANCE", "INDUSTRIAL", "MODERN", "ATOMIC",
        "INFORMATION")

# Rows that change and that the engine does not have, or has from elsewhere.
LEFT_OUT = {
    "ALHAMBRA": "Gorgo's own bonus",
    "ETEMENANKI": "civ6_bbg_overlay.marsh_wonders_match and its Farm condition",
    "HAGIA_SOPHIA": "civ6_bbg_preachers",
    "KOTOKU_IN": "Warrior Monks for Faith whatever the city follows",
    "MACHU_PICCHU": "the Natural Wonders that count as Mountains",
    "MEENAKSHI_TEMPLE": "civ6_bbg_preachers",
    "STATUE_LIBERTY": "an amount that the overlay writes",
    "STATUE_OF_ZEUS": "an amount that the overlay writes",
}


def held_by(tables: dict) -> dict[str, set[str]]:
    held: dict[str, set[str]] = {}
    for building, modifier in tables["BuildingModifiers"]:
        held.setdefault(building.removeprefix("BUILDING_"), set()).add(modifier)
    return held


def feature(name: str):
    return requirement("PLOT_FEATURE_TYPE_MATCHES", ("FeatureType", "FEATURE_" + name))


def terrain(name: str):
    return requirement("CITY_HAS_X_TERRAIN_TYPE", ("Amount", "5"), ("Hills", "1"),
                       ("TerrainType", "TERRAIN_" + name))


def apply(tables: dict, wonders: dict) -> set[tuple[str, str]]:
    """Write the effects into ``wonders`` and return the rows that were checked."""
    held = held_by(tables)
    checked: set[tuple[str, str]] = set()

    def check(building, modifier, kind, *, target=None, whole=None, once=("0", "0"), **args):
        found = abilities.circumstances(tables, modifier, set())
        if modifier not in held.get(building, ()) or found != {
            "type": "MODIFIER_" + kind, "once": once, "for whom": None,
            "to what": whole or ((None, (target,)) if target else None),
            "arguments": sorted(args.items()),
        }:
            raise ValueError(f"Unexpected Wonder grant or requirements for {modifier}: {found}")
        checked.add((building, modifier))

    def gone(building, *modifiers):
        for modifier in modifiers:
            if modifier in held.get(building, ()):
                raise ValueError(f"Stock grant still active for {modifier}")
            checked.add((building, modifier))

    def effects(name: str) -> dict:
        return wonders[name].setdefault("effects", {})

    plots = "PLAYER_ADJUST_PLOT_YIELD"
    built = ("1", "1")

    # Tiles.
    for kind in ("PRODUCTION", "CULTURE"):
        name = f"CHICHEN_ITZA_JUNGLE_{kind}"
        check("CHICHEN_ITZA", name, plots, target=feature("JUNGLE"), Amount="1",
              ModifierId=name + "_MODIFIER", YieldType="YIELD_" + kind)
    chichen = effects("chichen_itza")
    del chichen["city_rainforest_culture"], chichen["city_rainforest_production"]
    chichen.update(empire_rainforest_culture=1, empire_rainforest_production=1)

    for plain in FLOODPLAINS:
        for kind in ("CULTURE", "FOOD"):
            check("MONT_ST_MICHEL", f"MONT_ST_MICHEL_{kind}_FEATURE_{plain}", plots,
                  target=feature(plain), Amount="1", YieldType="YIELD_" + kind)
    for kind, plain in zip(("", "GRASS_", "PLAINS_"), FLOODPLAINS):
        check("GREAT_BATH", f"BBG_GREAT_BATH_FOOD_{kind}FLOODPLAINS",
              "CITY_PLOT_YIELDS_ADJUST_PLOT_YIELD", target=feature(plain), Amount="1",
              YieldType="YIELD_FOOD")
    effects("mont_st_michel").update(empire_floodplain_culture=1, empire_floodplain_food=1)
    effects("great_bath")["city_floodplain_food"] = 1

    lake = "HUEY_LAKE_CULTURE_MODIFIER"
    check("HUEY_TEOCALLI", "HUEY_LAKE_CULTURE", "ALL_CITIES_ATTACH_MODIFIER",
          target=requirement("PLAYER_OWNS_OBJECT"), ModifierId=lake)
    if abilities.circumstances(tables, lake, set()) != {
        **abilities.circumstances(tables, "HUEY_LAKE_FOOD_MODIFIER", set()),
        "arguments": [("Amount", "2"), ("YieldType", "YIELD_CULTURE")],
    }:
        raise ValueError("Huey Teocalli pays Culture on other tiles than Food")
    effects("huey_teocalli")["empire_lake_culture"] = 2

    # Trade.
    for kind, amount in (("GOLD", "2"), ("SCIENCE", "1")):
        check("UNIVERSITY_SANKORE", f"UNIVERSITY_SANKORE_ADD_{kind}_TO_TRADEROUTE",
              "PLAYER_ADJUST_TRADE_ROUTE_YIELD", Amount=amount, YieldType="YIELD_" + kind)
    check("UNIVERSITY_SANKORE", "UNIVERSITY_SANKORE_ADD_TRADER_CAPACITY",
          "PLAYER_ADJUST_TRADE_ROUTE_CAPACITY", Amount="1")
    gone("UNIVERSITY_SANKORE", "SANKORE_TRADE_OFFER_SCIENCE")
    sankore = effects("university_of_sankore")
    del sankore["incoming_foreign_route_science"]
    sankore.update(trade_route_capacity=1, empire_route_gold=2, empire_route_science=1)

    check("GREAT_ZIMBABWE", "GREAT_ZIMBABWE_ADDTRADEROUTE", "PLAYER_ADJUST_TRADE_ROUTE_CAPACITY",
          Amount="2")
    check("GREAT_ZIMBABWE", "BBG_GREAT_ZIMBABWE_GRANT_TRADER", "SINGLE_CITY_GRANT_UNIT_IN_CITY",
          once=built, Amount="2", UnitType="UNIT_TRADER")
    effects("great_zimbabwe").update(trade_route_capacity=2, free_trader=2)

    for side in ("FROM", "TO"):
        check("COLOSSUS", f"COLOSSUS_GOLD_{side}_INCOMING_FOREIGN",
              f"SINGLE_CITY_ADJUST_TRADE_ROUTE_YIELD_{side}_OTHERS", Amount="2",
              YieldType="YIELD_GOLD")
    effects("colossus").update(incoming_foreign_route_gold=2, incoming_route_city_gold=2)

    # Cities.
    check("HANGING_GARDENS", "HANGING_GARDENS_REGIONAL_HOUSING",
          "PLAYER_CITIES_ADJUST_BUILDING_HOUSING", Amount="1",
          target=requirement("PLOT_ADJACENT_BUILDING_TYPE_MATCHES",
                             ("BuildingType", "BUILDING_HANGING_GARDENS"), ("MaxRange", "6"),
                             ("MinRange", "0")))
    effects("hanging_gardens").update(regional_housing=1, regional_housing_range=6)
    check("TAJ_MAHAL", "TAJ_MAHAL_GOLD_MODIFIER_IN_ALL_CITIES",
          "PLAYER_CITIES_ADJUST_CITY_YIELD_MODIFIER", target=requirement("PLAYER_HAS_GOLDEN_AGE"),
          Amount="10", YieldType="YIELD_GOLD")
    effects("taj_mahal")["golden_age_gold_pct"] = 10
    for name, kind, amount in (("AMUNDSEN_SNOW_ADDSCIENCEYIELD", "SCIENCE", "20"),
                               ("AMUNDSEN_SNOW_ADDPRODUCTIONYIELD", "PRODUCTION", "10")):
        check("AMUNDSEN_SCOTT_RESEARCH_STATION", name, "PLAYER_CITIES_ADJUST_CITY_YIELD_MODIFIER",
              target=terrain("TUNDRA"), Amount=amount, YieldType="YIELD_" + kind)
    station = effects("amundsen_scott_research_station")
    station["tundra_condition_double"] = station.pop("snow_condition_double")

    # The players.
    check("ORSZAGHAZ", "ORSZAGHAZ_DOUBLE_FAVOR_SUZERAIN",
          "PLAYER_ADJUST_SUZERAIN_FAVOR_MULTIPLIER", Amount="300")
    check("ORSZAGHAZ", "CIVIC_AWARD_TWO_INFLUENCE_TOKENS", "PLAYER_GRANT_INFLUENCE_TOKEN",
          Amount="2")
    # The mod's text says 25%. The row it attaches is Monarchy's.
    check("ORSZAGHAZ", "MONARCHY_ENVOYS", "PLAYER_GOVERNMENT_FLAT_BONUS", Amount="50",
          BonusType="GOVERNMENTBONUS_ENVOYS")
    effects("orszaghaz").update(suzerain_diplomatic_favor_pct=300, envoys=2, influence_pct=50)
    gone("PYRAMIDS", "PYRAMID_GRANT_BUILDERS")
    del effects("pyramids")["free_builder"]
    for building, name in (("CRISTO_REDENTOR", "cristo_redentor"),
                           ("ST_BASILS_CATHEDRAL", "st_basils_cathedral")):
        check(building, "WONDER_GRANT_RELIC_BBG", "PLAYER_GRANT_RELIC", once=built, Amount="1")
        effects(name)["relics"] = 1
    check("SYDNEY_OPERA_HOUSE", "BBG_OPERA_SYDNEY_ROCKBAND", "SINGLE_CITY_GRANT_UNIT_IN_CITY",
          Amount="2", UnitType="UNIT_ROCK_BAND")
    effects("sydney_opera_house")["free_rock_bands"] = 2

    # Units.
    for era in ERAS:
        for ship in SHIPS:
            check("VENETIAN_ARSENAL", f"{era}_NAVAL_{ship}_PRODUCTION",
                  "PLAYER_CITIES_ADJUST_UNIT_TAG_ERA_PRODUCTION", Amount="75",
                  EraType="ERA_" + era, UnitPromotionClass="PROMOTION_CLASS_NAVAL_" + ship)
    gone("VENETIAN_ARSENAL", *(f"VENETIAN_ARSENAL_EXTRANAVAL{it}"
                               for it in ("CARRIER", "MELEE", "RANGED")))
    arsenal = effects("venetian_arsenal")
    del arsenal["duplicate_naval_units"]
    arsenal["empire_naval_unit_production_pct"] = 75
    elsewhere = tuple(("REQUIREMENT_UNIT_DOMAIN_MATCHES", "1", (("UnitDomain", it),), None)
                      for it in ("DOMAIN_AIR", "DOMAIN_SEA"))
    check("TERRACOTTA_ARMY", "TERRACOTTA_ARMY_LEVEL_UP_UNITS",
          "PLAYER_UNITS_ADJUST_GRANT_EXPERIENCE", once=built, Amount="-1",
          whole=("REQUIREMENTSET_TEST_ALL", elsewhere))
    army = effects("terracotta_army")
    army["promote_current_land_units"] = army.pop("promote_all_current_units")
    check("TORRE_DE_BELEM", "BBG_TORRE_LEVEL_UP_NAVAL", "PLAYER_UNITS_ADJUST_GRANT_EXPERIENCE",
          once=built, target=requirement("UNIT_DOMAIN_MATCHES", ("UnitDomain", "DOMAIN_SEA")),
          Amount="-1")
    gone("TORRE_DE_BELEM", "TORREDEBELEM_CHEAPEST_BUILDING", "TORREDEBELEM_TRADE_GOLD_LUXURIES")
    torre = effects("torre_de_belem")
    del torre["free_foreign_continent_city_center_building"]
    del torre["origin_international_luxury_gold"]
    torre["promote_current_ships"] = 1
    return checked


def census(stock: dict, league: dict, wonders: set[str], checked: set[tuple[str, str]]) -> list[str]:
    """What changes on a Wonder and nothing here answers for."""
    had, held = held_by(stock), held_by(league)
    problems = []
    for wonder in sorted(wonders - LEFT_OUT.keys()):
        before, after = had.get(wonder, set()), held.get(wonder, set())
        changed = {
            it for it in before & after
            if abilities.circumstances(stock, it, set()) != abilities.circumstances(league, it, set())
        }
        problems += [
            f"Wonder {wonder} {it}: nothing of ours says it"
            for it in sorted((before ^ after | changed) - {name for of, name in checked if of == wonder})
        ]
    return problems
