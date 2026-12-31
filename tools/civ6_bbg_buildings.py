"""What the league's buildings, districts, technologies and civics do, row by row.

``apply`` checks each attached row and writes its effect. ``census`` then names every
modifier that one of them has in the league and not in the game, has no
longer, or has with other conditions or amounts, and that nothing here answers for.
"""

import civ6_ability_values as abilities
import civ6_bbg_supplies as supplies
from civ6_bbg_conditions import requirement

DISCOUNT_CIVICS = ("MERCENARIES", "NATIONALISM", "MOBILIZATION", "IDEOLOGY")

# Changed rows that another part of the generator writes or the engine has by itself.
ELSEWHERE = {
    "AQUEDUCT": "the same condition, one requirement set deeper",
    "BATH": "the same condition, one requirement set deeper",
    "CHANCERY": "an amount that the overlay writes",
    "FILM_STUDIO": "an amount that the overlay writes",
    "GOV_CITYSTATES": "civ6_bbg_plaza",
    "GOV_CONQUEST": "civ6_bbg_overlay.throne_matches",
    "GOV_SPIES": "civ6_bbg_plaza",
    "GOV_TALL": "civ6_bbg_plaza",
    "HOLY_SITE": "Gandhi's own bonus",
    "MOSQUE": "civ6_bbg_preachers",
    "PAGODA": "an effect that the overlay writes",
    "PRASAT": "an amount that the overlay writes",
    "SHOPPING_MALL": "an amount that the overlay writes",
    "STAVE_CHURCH": "an effect that the overlay writes",
    "SUGUBA": "an amount that the overlay writes",
    "TECH_STEEL": "an amount that the overlay writes",
}
# Changed rows that the engine does not have.
MISSING = {
    "CIVIC_IDEOLOGY": "open borders with city-states, and the strength of a religious war",
    "CIVIC_RAPID_DEPLOYMENT": "a promotion that leaves the unit its moves",
    "TECH_BUTTRESS": "opens the Ocean",
    "TECH_CARTOGRAPHY": "makes the Ocean as cheap as Coast",
    "GOV_FAITH": "soldiers for Faith only in a city that its owner founded",
    "TSIKHE": "3 Faith in a Golden Age where the game has 4",
}
COTHON_AMOUNTS = ("COTHON_HEALFRIENDLY", "COTHON_NAVAL_UNIT_PRODUCTION", "COTHON_SETTLER_PRODUCTION")
# Chandragupta's soldiers: ``src/game/leader_india.rs``.
CHANDRAGUPTA = "BBG_CHANDRA_"


def held_by(tables: dict) -> dict[str, set[str]]:
    held: dict[str, set[str]] = {}
    for table, prefix in (("BuildingModifiers", "BUILDING_"), ("DistrictModifiers", "DISTRICT_")):
        for owner, modifier in tables[table]:
            held.setdefault(owner.removeprefix(prefix), set()).add(modifier)
    for table in ("TechnologyModifiers", "CivicModifiers"):
        for owner, modifier in tables[table]:
            held.setdefault(owner, set()).add(modifier)
    return held


def improvement(name: str):
    return requirement("PLOT_IMPROVEMENT_TYPE_MATCHES", ("ImprovementType", "IMPROVEMENT_" + name))


def apply(
    tables: dict, buildings: dict, districts: dict, techs: dict, tree: dict
) -> set[tuple[str, str]]:
    """Write the effects and return the rows that were checked."""
    held = held_by(tables)
    checked: set[tuple[str, str]] = set()

    def check(owner, modifier, kind, *, target=None, whole=None, once=("0", "0"), **args):
        found = abilities.circumstances(tables, modifier, set())
        if modifier not in held.get(owner, ()) or found != {
            "type": "MODIFIER_" + kind, "once": once, "for whom": None,
            "to what": whole or ((None, (target,)) if target else None),
            "arguments": sorted(args.items()),
        }:
            raise ValueError(f"Unexpected grant or requirements for {modifier} on {owner}: {found}")
        checked.add((owner, modifier))

    def gone(owner, *modifiers):
        for modifier in modifiers:
            if modifier in held.get(owner, ()):
                raise ValueError(f"Stock grant still active for {modifier} on {owner}")
            checked.add((owner, modifier))

    def effects(name: str) -> dict:
        return buildings[name].setdefault("effects", {})

    # Tiles.
    plots = "CITY_PLOT_YIELDS_ADJUST_PLOT_YIELD"
    made = {"Amount": "1", "YieldType": "YIELD_PRODUCTION"}
    for mill in ("WATER_MILL", "PALGUM"):
        # The stock river test otherwise rules out league cities whose own
        # production menu offers the mill, even when every other check passes.
        key = "BUILDING_" + mill
        if tables["Buildings"].get((key,), {}).get("RequiresAdjacentRiver") != "0":
            raise ValueError(f"Expected {key} without a river requirement")
        del effects(mill.lower())["requires_river_city"]
        check(mill, "BBG_WATERMILL_PRODUCTION_FARM", plots, target=improvement("FARM"), **made)
        effects(mill.lower())["farm_production"] = 1
    check("WATER_MILL", "BBG_WATERMILL_PRODUCTION_TERRACE_FARM", plots,
          target=improvement("TERRACE_FARM"), **made)
    effects("water_mill")["terrace_farm_production"] = 1
    gone("WATER_MILL", *(f"WATERMILL_ADD{it}" for it in ("MAIZEYIELD", "RICEFOOD", "WHEATYIELD")))
    del effects("water_mill")["cereal_resource_food"]
    no_farm = ("REQUIREMENT_PLOT_IMPROVEMENT_TYPE_MATCHES", "1",
               (("ImprovementType", "IMPROVEMENT_FARM"),), None)
    check("PALGUM", "PALGUM_ADDFOOD", plots, Amount="1", YieldType="YIELD_FOOD",
          whole=("REQUIREMENTSET_TEST_ALL", (requirement("PLOT_HAS_ANY_IMPROVEMENT"), no_farm,
                                             requirement("PLOT_IS_FRESH_WATER"))))
    palgum = effects("palgum")
    palgum["fresh_water_improved_food"] = palgum.pop("fresh_water_tile_food")
    check("SHIPYARD", "BBG_SHIPYARD_FISHERY_PRODUCTION", plots, target=improvement("FISHERY"), **made)
    bare = ("REQUIREMENT_PLOT_HAS_ANY_IMPROVEMENT", "1", (), None)
    check("SHIPYARD", "SHIPYARD_UNIMPROVED_COAST_PRODUCTION", plots, Amount="2",
          YieldType="YIELD_PRODUCTION",
          whole=("REQUIREMENTSET_TEST_ALL",
                 (bare, requirement("PLOT_TERRAIN_TYPE_MATCHES", ("TerrainType", "TERRAIN_COAST")))))
    effects("shipyard").update(fishery_production=1, unimproved_coast_production=2)

    # Trade.
    for owner, row, sent, received in (("BANK", "BANK", 2, 1), ("GRAND_BAZAAR", "BANK", 2, 1),
                                       ("STOCK_EXCHANGE", "STOCK_EXCHANGE", 4, 2)):
        for domestic, where in (("1", "DOMESTIC"), ("0", "INTERNATIONAL")):
            for side, kind, amount in (("FROM", "FOR_" + where, sent), ("TO", "TO_OTHERS", received)):
                check(owner, f"BBG_{row}_TRADEROUTE_{side}_{where}",
                      "SINGLE_CITY_ADJUST_TRADE_ROUTE_YIELD_" + kind, Amount=str(amount),
                      Domestic=domestic, YieldType="YIELD_GOLD")
        effects(owner.lower()).update(origin_route_gold=sent, destination_route_gold=received)
    check("GRAND_BAZAAR", "BBG_GRAND_BAZAAR_TRADEROUTE_CAPACITY",
          "PLAYER_ADJUST_TRADE_ROUTE_CAPACITY", Amount="1")
    buildings["grand_bazaar"]["trade_route_capacity"] = 1

    # Cities and players.
    gone("ELECTRONICS_FACTORY", "ELECTRONICSFACTORY_CULTURE")
    flat = tables["Building_YieldChanges"].get(("BUILDING_ELECTRONICS_FACTORY", "YIELD_CULTURE"), {})
    if flat.get("YieldChange") != "4":  # the overlay writes it with the other yields
        raise ValueError("The Electronics Factory has no Culture of its own")
    del effects("electronics_factory")["electricity_culture"]
    for arena in ("ARENA", "TLACHTLI"):
        check(arena, "BBG_ARENA_TOURISM", "PLAYER_DISTRICT_ADJUST_TOURISM_CHANGE", Amount="3")
        effects(arena.lower())["tourism"] = 3
        del effects(arena.lower())["tourism_after_conservation"]
    # The mod deletes the modifier and leaves its link and its amount.
    if ("CONSERVATION_ARENA_TOURISM",) in tables["Modifiers"]:
        raise ValueError("Conservation still brings Arenas Tourism")
    checked.add(("CIVIC_CONSERVATION", "CONSERVATION_ARENA_TOURISM"))
    check("BASILIKOI_PAIDES", "BASILIKOI_PAIDES_SCIENCE_TRAINED_UNIT",
          "SINGLE_CITY_GRANT_YIELD_PER_UNIT_COST", once=("1", "1"), UnitProductionPercent="20",
          YieldType="YIELD_SCIENCE")
    effects("basilikoi_paides")["science_per_unit_cost_pct"] = 20

    # Districts.
    for harbor in ("HARBOR", "COTHON", "ROYAL_NAVY_DOCKYARD"):
        check(harbor, "BBG_HARBOR_HOUSING", "CITY_DISTRICTS_ADJUST_DISTRICT_HOUSING", Amount="1",
              target=requirement("DISTRICT_TYPE_MATCHES", ("DistrictType", "DISTRICT_HARBOR")))
        districts[harbor.lower()]["housing"] = 1
    check("NEIGHBORHOOD", "BBG_NEIGHBORHOOD_FOOD", "PLAYER_DISTRICT_ADJUST_BASE_YIELD_CHANGE",
          Amount="2", YieldType="YIELD_FOOD")
    districts["neighborhood"]["yields"] = {"food": 2}
    gone("ACROPOLIS", "CIVIC_AWARD_ONE_INFLUENCE_TOKEN")
    districts["acropolis"]["modifiers"].remove("civic_award_one_influence_token__envoys")
    gone("OPPIDUM", "OPPIDUM_GRANT_TECH_APPRENTICESHIP")
    del districts["oppidum"]["effects"]["unlock_apprenticeship"]
    corps = {"Amount": "5", "UnitDomain": "DOMAIN_LAND"}
    check("IKANDA", "IKANDA_TRAINED_CORPS_ARMY_DISCOUNT", "CITY_CORPS_ARMY_ADJUST_DISCOUNT", **corps)
    for civic in DISCOUNT_CIVICS:
        check("IKANDA", f"BBG_IKANDA_TRAINED_CORPS_ARMY_DISCOUNT_{civic}",
              "CITY_CORPS_ARMY_ADJUST_DISCOUNT",
              target=requirement("PLAYER_HAS_CIVIC", ("CivicType", "CIVIC_" + civic)), **corps)
    districts["ikanda"]["effects"].update(corps_army_discount_pct=5, corps_army_discount_civic_pct=5)

    check("CIVIC_NUCLEAR_PROGRAM", "BBG_RESEARCH_LAB_SCIENCE_NUCLEAR_PROGRAM_BONUS",
          "PLAYER_CITIES_ADJUST_BUILDING_YIELD_CHANGE", Amount="3",
          BuildingType="BUILDING_RESEARCH_LAB", YieldType="YIELD_SCIENCE")
    tree["civics"].setdefault("nuclear_program", {})["research_lab_science"] = 3
    # A technology's Spy, the same row the civics have.
    check("TECH_MILITARY_SCIENCE", "CIVIC_GRANT_SPY", "PLAYER_GRANT_SPY", Amount="1")
    spies = techs["military_science"].setdefault("modifiers", [])
    spies.append("civic_grant_spy")
    return checked


def census(stock: dict, league: dict, wonders: set[str], checked: set[tuple[str, str]]) -> list[str]:
    """What changes on any of them and nothing here answers for."""
    had, held = held_by(stock), held_by(league)
    known = wonders | ELSEWHERE.keys() | MISSING.keys()
    problems = []
    for owner in sorted((had.keys() | held.keys()) - known):
        for name in sorted(had.get(owner, set()) | held.get(owner, set())):
            before, after = (
                abilities.circumstances(tables, name, set()) if name in rows.get(owner, ()) else None
                for tables, rows in ((stock, had), (league, held))
            )
            if (
                before == after or (owner, name) in checked or name.startswith(CHANDRAGUPTA)
                or (owner == "COTHON" and name in COTHON_AMOUNTS)
                or (after and after["type"] in (supplies.IMPORT, supplies.EXTRACT))
            ):
                continue
            problems.append(f"{owner} {name}: nothing of ours says it")
    return problems
