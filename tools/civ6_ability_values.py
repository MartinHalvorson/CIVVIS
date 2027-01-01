"""What an ability is worth, held to the game's own number.

Nearly everything a card, a belief, a Governor or a leader does in Civilization
VI is a row of ``Modifiers`` with its amount in ``ModifierArguments``. CIVVIS
keeps the amount as a number of the entry it belongs to (``effects`` in
``data/*.json``), or, where the rule is code, in ``data/abilities.json`` under
the modifier's own name. ``ABILITIES`` pairs each of those numbers with its
modifiers. ``civ6_fidelity.py`` compares the two as the table ``Abilities``, and
``civ6_bbg_overlay.py`` writes what Better Balanced Game makes of them.

The table has the numbers that a ruleset CIVVIS plays changes, not every one of
them. A number belongs here when the engine reads it as an amount: a key that
only says that an ability is there, with the amount in code, would pass the audit
and change nothing.
"""

from __future__ import annotations

from dataclasses import dataclass

# The tables that give a modifier to somebody, and the column that names it.
ATTACHMENTS = {
    "BeliefModifiers": "ModifierId",
    "BuildingModifiers": "ModifierId",
    "CommemorationModifiers": "ModifierId",
    "DistrictModifiers": "ModifierId",
    "GameModifiers": "ModifierId",
    "GovernmentModifiers": "ModifierId",
    "GovernorModifiers": "ModifierId",
    "GovernorPromotionModifiers": "ModifierId",
    "GreatPersonIndividualActionModifiers": "ModifierId",
    "GreatPersonIndividualBirthModifiers": "ModifierId",
    "PolicyModifiers": "ModifierId",
    "TechnologyModifiers": "ModifierId",
    "TraitModifiers": "ModifierId",
    "UnitAbilityModifiers": "ModifierId",
    "UnitPromotionModifiers": "ModifierId",
}

# The rest of what is read here: ``civ6_fidelity.TABLE_KEYS`` takes both.
TABLES = {
    **{
        table: (owner, column)
        for (table, column), owner in zip(
            ATTACHMENTS.items(),
            (
                "BeliefType", "BuildingType", "CommemorationType", "DistrictType",
                "ModifierId", "GovernmentType", "GovernorType", "GovernorPromotionType",
                "GreatPersonIndividualType", "GreatPersonIndividualType", "PolicyType",
                "TechnologyType", "TraitType", "UnitAbilityType", "UnitPromotionType",
            ),
        )
    },
    # Read by itself: ``attachments`` does not look for a modifier on a civic.
    "CivicModifiers": ("CivicType", "ModifierId"),
    "RequirementSets": "RequirementSetId",
    "TypeTags": ("Type", "Tag"),
}


@dataclass(frozen=True)
class Ability:
    """The modifiers behind one number.

    ``scale`` turns the game's number into ours: -1 where the game takes away
    what our key calls a reduction, 100 where ours is a percentage. ``add`` sums
    the modifiers, which otherwise have to agree. ``requirement`` reads a
    requirement's argument in place of a modifier's; a requirement no ruleset
    row names is a 0. ``asks`` is what the modifier's subject has to be asked,
    where two of our keys are one modifier under different conditions: the
    values of the requirements' arguments, or nothing.

    ``scale`` has one part for each modifier where each is worth something else:
    1 a level is 1, 2 and 3. ``whom`` is a requirement, or what one asks for, that
    the modifier has to have: a number for that condition alone. ``given_by`` is
    the modifier that hands out the ability this one is part of: a ruleset can
    take the first away and leave the second. ``owner`` is who has to have it, where
    a ruleset gives it to somebody else. ``tagged`` is a class of unit, and
    the names are abilities then: 1 for those that reach it.

    ``unasked`` is a modifier without a condition, and ``pays`` one for this yield,
    or with "" for none: a ruleset can turn Favor into Culture under one name.

    A number of a policy card or a government counts only the modifiers it has.
    """

    modifiers: tuple[str, ...]
    argument: str = "Amount"
    scale: float | tuple[float, ...] = 1
    add: bool = False
    requirement: bool = False
    asks: tuple[str, ...] | None = None
    whom: str | None = None
    given_by: str | None = None
    owner: str | None = None
    tagged: str | None = None
    unasked: bool = False
    pays: str | None = None


def by(*modifiers: str, **how) -> Ability:
    return Ability(modifiers, **how)


def halves(card: str) -> Ability:
    """A card that pays once for the size of a city and once for its district."""
    rows = f"{card}_BUILDING_YIELDS_HIGH"
    return by(f"{rows}_POP", f"{rows}_ADJACENCY", add=True)


YIELDS = ("food", "production", "gold", "science", "culture", "faith")
ATTACKING = "REQUIREMENT_PLAYER_IS_ATTACKING"


def every_yield(path: str, *modifiers: str) -> dict[str, Ability]:
    """One modifier for six yields, which we write one by one."""
    return {f"{path}/{name}": by(*modifiers) for name in YIELDS}


def kept(government: str, abilities: dict[str, Ability]) -> dict[str, Ability]:
    """What a government pays and its legacy card goes on paying."""
    return {
        f"{place}/{field}": ability
        for place in (
            f"governments/{government}/effects", f"policies/gov_{government}/legacy_effects",
        )
        for field, ability in abilities.items()
    }


def trade(*rows: str) -> Ability:
    return by(*(f"{row}{end}" for row in rows for end in ("ALLY", "SUZERAIN")))


GOVERNMENTS: dict[str, Ability] = {
    **kept("autocracy", {
        **every_yield("capital_yields", "AUTOCRACY_CAPITAL"),
        **every_yield(
            "government_district_yields", "AUTOCRACY_PLAZA_DISTRICT",
            "AUTOCRACY_DIPLOMATIC_DISTRICT",
        ),
        "monument_yields/food": by("BBG_MONUMENT_FOOD_AUTOCRACY_1_DISTRICT"),
        "monument_yields/production": by("BBG_MONUMENT_PRODUCTION_AUTOCRACY_1_DISTRICT"),
    }),
    # A row for each promotion, all but the Giant Death Robot's, gives the 1.
    **kept("oligarchy", {
        "promotion_combat_strength":
            by(
                "BBG_OLIGARCHY_BONUS_COMBAT_MODIFIER",
                given_by="BBG_OLIGARCHY_PROMOTION_AMBUSH_GIVER",
            ),
    }),
    "governments/oligarchy/effects/melee_combat_strength":
        by("OLIGARCHY_MELEE_BUFF", given_by="OLIGARCHY_MELEE"),
    "policies/gov_oligarchy/legacy_effects/melee_combat_strength":
        by("OLIGARCHY_LEGACY_MELEE_BUFF", given_by="OLIGARCHY_LEGACY_MELEE"),
    "governments/oligarchy/effects/unit_xp_pct":
        by("OLIGARCHY_UNIT_EXPERIENCE", "BBG_OLIGARCHY_UNIT_EXPERIENCE", add=True),
    "policies/gov_oligarchy/legacy_effects/unit_xp_pct": by("BBG_OLIGARCHY_UNIT_EXPERIENCE"),
    "governments/oligarchy/effects/civilian_home_start_movement":
        by("BBG_OLIGARCHY_UNIT_MOVEMENT_NON_MILITARY"),
    **kept("monarchy", {
        "walled_city_diplomatic_favor": by("MONARCHY_STARFORT_FAVOR", pays=""),
        "renaissance_walls_culture": by("MONARCHY_STARFORT_FAVOR", pays="YIELD_CULTURE"),
    }),
    **kept("merchant_republic", {
        "naval_movement":
            by(
                "BBG_MERCHANT_REPUBLIC_MOVEMENT_BUFF",
                given_by="BBG_MERCHANT_REPUBLIC_SEA_MOVEMENT",
            ),
        "embarked_movement": by("BBG_MERCHANT_REPUBLIC_EMBARKED_MOVEMENT"),
    }),
    **kept("communism", {"governor_production_per_pop": by("COMMUNISM_PRODUCTIVE_PEOPLE")}),
    "governments/communism/effects/science_pct": by("COMMUNISM_SCIENCE"),
    "governments/communism/effects/campus_science_pct": by("BBG_COMMUNISM_SCIENCE_BONUS"),
    **kept("democracy", {
        "allied_suzerain_trade_food":
            trade("DEMOCRACY_TRADEROUTEFOODFROM", "DEMOCRACY_TRADEROUTEFOODTO"),
        "allied_suzerain_trade_production":
            trade("DEMOCRACY_TRADEROUTEPRODUCTIONFROM", "DEMOCRACY_TRADEROUTEPRODUCTIONTO"),
        "allied_suzerain_trade_gold":
            trade("BBG_DEMOCRACY_TRADE_ROUTE_GOLD_FROM_", "BBG_DEMOCRACY_TRADE_ROUTE_GOLD_TO_"),
        "alliance_points": by("DEMOCRACY_ALLIANCEPOINTS"),
    }),
    "governments/democracy/effects/euphoric_yield_pct":
        by(
            "BBG_DEMOCRACY_EMPIRE_EUPHORIC_CULTURE", "BBG_DEMOCRACY_EMPIRE_EUPHORIC_FAITH",
            "BBG_DEMOCRACY_EMPIRE_EUPHORIC_GOLD",
        ),
    **kept("fascism", {"war_weariness_reduction_pct": by("FASCISM_WAR_WEARINESS", scale=-1)}),
    "governments/fascism/effects/attack_combat_strength":
        by("FASCISM_ATTACK_BUFF", given_by="FASCISM_ATTACK", whom=ATTACKING),
    "governments/fascism/effects/combat_strength":
        by("FASCISM_ATTACK_BUFF", given_by="FASCISM_ATTACK", unasked=True),
    "governments/fascism/effects/strength_reaches_robots":
        by("ABILITY_FASCISM_ATTACK_BUFF", tagged="CLASS_GIANT_DEATH_ROBOT"),
    "policies/gov_fascism/legacy_effects/attack_combat_strength":
        by("FASCISM_LEGACY_ATTACK_BUFF", given_by="FASCISM_LEGACY_ATTACK", whom=ATTACKING),
    "policies/gov_fascism/legacy_effects/away_combat_strength":
        by(
            "FASCISM_LEGACY_ATTACK_BUFF", given_by="FASCISM_LEGACY_ATTACK",
            whom="REQUIREMENT_UNIT_IN_OWNER_TERRITORY",
        ),
    "policies/gov_fascism/legacy_effects/strength_reaches_robots":
        by("ABILITY_FASCISM_LEGACY_ATTACK_BUFF", tagged="CLASS_GIANT_DEATH_ROBOT"),
    "governments/corporate_libertarianism/effects/commercial_encampment_production_pct":
        by(
            "CORPORATE_LIBERTARIANISM_COMMERCIAL_HUB_PRODUCTION",
            "CORPORATE_LIBERTARIANISM_ENCAMPMENT_PRODUCTION",
        ),
    "governments/corporate_libertarianism/effects/science_pct":
        by("CORPORATE_LIBERTARIANISM_SCIENCE_PENALTY"),
    "governments/corporate_libertarianism/effects/combat_strength":
        by(
            "BBG_CORPORATE_LIBERALISM_COMBAT_STRENGTH_MODIFIER",
            given_by="BBG_CORPORATE_LIBERALISM_COMBAT_STRENGTH_GIVER",
        ),
    **{
        f"governments/corporate_libertarianism/effects/{field}":
            by(
                "BBG_CORPORATE_LIBERALISM_COMBAT_STRENGTH_ABILITY",
                tagged="CLASS_ALL_COMBAT_UNITS",
            )
        for field in ("strength_reaches_robots", "strength_reaches_carriers")
    },
    "governments/corporate_libertarianism/effects/commercial_hub_gold_pct":
        by("BBG_CORPORATE_LIBERALISM_GOLD_CHUB"),
    "governments/corporate_libertarianism/effects/armed_city_unit_production_pct":
        by("BBG_CORPORATE_LIBERALISM_UNIT_PRODUCTION"),
    "governments/corporate_libertarianism/effects/fuel_per_turn":
        by(*(
            f"BBG_GOV_CORPORATE_LIBERALISM_{fuel}_ACCUMULATION_MODIFIER"
            for fuel in ("ALUMINUM", "OIL", "URANIUM")
        )),
    "governments/digital_democracy/effects/combat_strength":
        by("DIGITAL_DEMOCRACY_DEBUFF", given_by="DIGITAL_DEMOCRACY_COMBAT_STRENGTH_PENALTY"),
    "governments/digital_democracy/effects/incoming_tourism_pct":
        by("BBG_DIGITAL_DEMOCRACY_REDUCE_OPPONENT_TOURISM", argument="Modifier", scale=-1),
    # Every district but the City Center.
    "governments/digital_democracy/effects/tourism_per_district":
        by(*(
            f"BBG_DIGITAL_DEMOCRACY_TOURISM_DISTRICT_{district}_MODIFIER"
            for district in (
                "AERODROME", "AQUEDUCT", "CAMPUS", "CANAL", "COMMERCIAL_HUB", "DAM",
                "DIPLOMATIC_QUARTER", "ENCAMPMENT", "ENTERTAINMENT_COMPLEX", "GOVERNMENT",
                "HARBOR", "HOLY_SITE", "INDUSTRIAL_ZONE", "NEIGHBORHOOD", "PRESERVE",
                "SPACEPORT", "THEATER", "WATER_ENTERTAINMENT_COMPLEX",
            )
        )),
    "governments/synthetic_technocracy/effects/power_per_city":
        by("SYNTHETIC_TECHNOCRACY_CITY_POWER"),
    "governments/synthetic_technocracy/effects/project_production_pct":
        by("SYNTHETIC_TECHNOCRACY_CITY_PROJECT_PRODUCTION"),
    "governments/synthetic_technocracy/effects/space_project_production_pct":
        by(*(
            f"BBG_TECHNOCRACY_SYNTHETIC_PROJECT_{project}_BONUS_PROD"
            for project in (
                "LAUNCH_EARTH_SATELLITE", "LAUNCH_MOON_LANDING", "LAUNCH_MARS_BASE",
                "LAUNCH_EXOPLANET_EXPEDITION", "ORBITAL_LASER", "TERRESTRIAL_LASER",
            )
        )),
    # The four districts, and the ones that replace them.
    "governments/synthetic_technocracy/effects/works_production_pct":
        by(*(
            f"BBG_TECHNOCRACY_SYNTHETIC_DISTRICT_{district}_BONUS_PRODUCTION_{what}"
            for district in (
                "CAMPUS", "OBSERVATORY", "SEOWON", "HARBOR", "COTHON", "ROYAL_NAVY_DOCKYARD",
                "INDUSTRIAL_ZONE", "HANSA", "OPPIDUM", "SPACEPORT",
            )
            for what in ("DISTRICT", "BUILDING")
        )),
}

# Only whether the modifier is there: it has no amount.
THERE = "(attached)"

# What Lady of the Reeds and Marshes asks of a plot, in the game and in the league.
DESERT_REEDS = ("FEATURE_FLOODPLAINS", "FEATURE_MARSH", "FEATURE_OASIS")
WETLANDS = (
    "FEATURE_FOUNTAIN_OF_YOUTH", "FEATURE_MARSH", "FEATURE_OASIS", "FEATURE_PANTANAL",
    "FEATURE_UBSUNUR_HOLLOW", "FEATURE_UBSUNUR_HOLLOW",
)

# What holds in every city of a belief's religion or pantheon, the belief hands to
# the cities: the condition on the one that hands it out is ``CITY_FOLLOWS_*``.
BELIEFS: dict[str, Ability] = {
    # Pantheons.
    "beliefs/pantheon/city_patron_goddess/effects/first_district_production_pct":
        by("CITY_PATRON_GODDESS_DISTRICT_PRODUCTION_MODIFIER"),
    "beliefs/pantheon/dance_of_the_aurora/effects/holy_site_tundra_faith":
        by("DANCE_OF_THE_AURORA_FAITHTUNDRAADJACENCY"),
    "beliefs/pantheon/dance_of_the_aurora/effects/holy_site_tundra_hills_faith":
        by("DANCE_OF_THE_AURORA_FAITHTUNDRAHILLSADJACENCY"),
    # The Scientist's row asks for a Library, or in the league for the Campus.
    "beliefs/pantheon/divine_spark/effects/campus_gpp":
        by("DIVINE_SPARK_SCIENTIST_MODIFIER", asks=("DISTRICT_CAMPUS",)),
    "beliefs/pantheon/divine_spark/effects/library_gpp":
        by("DIVINE_SPARK_SCIENTIST_MODIFIER", asks=("BUILDING_LIBRARY",)),
    "beliefs/pantheon/divine_spark/effects/workshop_gpp":
        by("BBG_DIVINE_SPARK_ENGINEER_MODIFIER"),
    "beliefs/pantheon/earth_goddess/effects/breathtaking_appeal_faith":
        by("EARTH_GODDESS_APPEAL_FAITH_MODIFIER", asks=("4",)),
    "beliefs/pantheon/earth_goddess/effects/charming_appeal_faith":
        by("EARTH_GODDESS_APPEAL_FAITH_MODIFIER", asks=("2", "DISTRICT_CITY_CENTER")),
    "beliefs/pantheon/fertility_rites/effects/dry_city_housing":
        by("BBG_FERTILITY_HOUSING_MODIFIER"),
    "beliefs/pantheon/fertility_rites/effects/free_builder":
        by("FERTILITY_RITES_BUILDER_MODIFIER"),
    "beliefs/pantheon/fertility_rites/effects/growth_pct": by("FERTILITY_RITES_GROWTH"),
    "beliefs/pantheon/fertility_rites/effects/staple_resource_food":
        by("FERTILITY_RITES_TAG_FOOD_MODIFIER"),
    "beliefs/pantheon/god_of_craftsmen/effects/strategic_resource_accumulation":
        by("BBG_GODS_OF_CRAFTSMEN_RESOURCES_MODIFIER"),
    "beliefs/pantheon/god_of_healing/effects/fishing_boats_culture":
        by("OPEN_SEA_FISHINGBOATS_CULTURE_MODIFIER"),
    "beliefs/pantheon/god_of_healing/effects/holy_site_heal":
        by("GOD_OF_HEALING_UNIT_HEALING_MODIFIER"),
    "beliefs/pantheon/god_of_the_forge/effects/early_military_production_pct":
        by("GOD_OF_THE_FORGE_UNIT_ANCIENT_CLASSICAL_PRODUCTION_MODIFIER"),
    "beliefs/pantheon/god_of_war/effects/faith_on_kill_near_holy_site_pct":
        by("GOD_OF_WAR_FAITH_KILLS_MODIFIER", argument="PercentDefeatedStrength"),
    "beliefs/pantheon/god_of_war/effects/war_building_gpp":
        by(*(
            f"BBG_WAR_AND_PLUNDER_{building}_MODIFIER"
            for building in (
                "BARRACKS_STABLE", "LIGHTHOUSE", "MARKET", "MILITARY_ACADEMY", "SEAPORT",
                "STOCK_EXCHANGE",
            )
        )),
    "beliefs/pantheon/goddess_of_fire/effects/beside_volcano_faith":
        by("BBG_FIRE_GODDESS_NEXT_VOLCANO_MODIFIER"),
    "beliefs/pantheon/goddess_of_fire/effects/geothermal_faith":
        by("BBG_FIRE_GODDESS_GEOTHERMAL_MODIFIER"),
    "beliefs/pantheon/goddess_of_fire/effects/volcanic_geothermal_faith":
        by(
            "GODDESS_OF_FIRE_FEATURES_FAITH_MODIFIER",
            asks=("FEATURE_GEOTHERMAL_FISSURE", "FEATURE_VOLCANIC_SOIL"),
        ),
    "beliefs/pantheon/goddess_of_fire/effects/volcanic_soil_faith":
        by("GODDESS_OF_FIRE_FEATURES_FAITH_MODIFIER", asks=("FEATURE_VOLCANIC_SOIL",)),
    "beliefs/pantheon/goddess_of_the_hunt/effects/camp_gold":
        by("BBG_GODDESS_OF_THE_HUNT_CAMP_GOLD_MODIFIER"),
    "beliefs/pantheon/goddess_of_the_hunt/effects/camp_production":
        by("GODDESS_OF_THE_HUNT_CAMP_PRODUCTION_MODIFIER"),
    "beliefs/pantheon/initiation_rites/effects/camp_cleared_faith":
        by("INITIATION_RITES_FAITH_DISPERSAL_MODIFIER"),
    "beliefs/pantheon/initiation_rites/effects/camp_cleared_heal":
        by("INITIATION_RITES_HEALING_DISPERSAL_MODIFIER"),
    "beliefs/pantheon/initiation_rites/effects/free_warrior":
        by("BBG_INITIATION_RITES_FREE_WARRIOR_MODIFIER"),
    "beliefs/pantheon/initiation_rites/effects/unit_production_faith_pct":
        by("BBG_INITIATION_RITES_FAITH_YIELD_MODIFIER", argument="UnitProductionPercent"),
    "beliefs/pantheon/lady_of_the_reeds_and_marshes/effects/improved_floodplains_production":
        by(*(
            f"BBG_REEDS_MARSHES_{place}_FLOODPLAINS{land}_MODIFIER"
            for place in ("CITYCENTER", "IMPROVED")
            for land in ("", "_GRASS", "_PLAINS")
        )),
    "beliefs/pantheon/lady_of_the_reeds_and_marshes/effects/reeds_production":
        by("LADY_OF_THE_REEDS_PRODUCTION2_MODIFIER", asks=DESERT_REEDS),
    "beliefs/pantheon/lady_of_the_reeds_and_marshes/effects/wetland_production":
        by("LADY_OF_THE_REEDS_PRODUCTION2_MODIFIER", asks=WETLANDS),
    "beliefs/pantheon/monument_to_the_gods/effects/ancient_classical_wonder_production_pct":
        by("MONUMENT_TO_THE_GODS_ANCIENTCLASSICALWONDER_MODIFIER"),
    "beliefs/pantheon/religious_idols/effects/resource_mine_faith":
        by("RELIGIOUS_IDOLS_BONUS_MINE_FAITH_MODIFIER", "RELIGIOUS_IDOLS_LUXURY_MINE_FAITH_MODIFIER"),
    "beliefs/pantheon/religious_idols/effects/resource_mine_gold":
        by(
            "RELIGIOUS_IDOLS_BONUS_MINE_GOLD_MODIFIER_BBG",
            "RELIGIOUS_IDOLS_LUXURY_MINE_GOLD_MODIFIER_BBG",
        ),
    "beliefs/pantheon/religious_settlements/effects/border_growth_pct":
        by("RELIGIOUS_SETTLEMENTS_CULTUREBORDER"),
    "beliefs/pantheon/religious_settlements/effects/free_settler":
        by("RELIGIOUS_SETTLEMENTS_SETTLER_MODIFIER"),
    "beliefs/pantheon/religious_settlements/effects/new_city_tiles":
        by("BBG_RELIGIOUS_SETTLEMENT_TILE_GRAB_MODIFIER"),
    "beliefs/pantheon/religious_settlements/effects/settler_production_pct":
        by("BBG_RELIGIOUS_SETTLEMENT_SETTLER_PROD_MODIFIER"),
    "beliefs/pantheon/river_goddess/effects/river_holy_site_amenities":
        by("RIVER_GODDESS_HOLY_SITE_AMENITIES_MODIFIER"),
    "beliefs/pantheon/river_goddess/effects/river_holy_site_faith":
        by("BBG_RIVER_GODDESS_HOLY_SITE_FAITH_MODIFIER"),
    "beliefs/pantheon/river_goddess/effects/river_holy_site_housing":
        by("RIVER_GODDESS_HOLY_SITE_HOUSING_MODIFIER"),
    "beliefs/pantheon/sacred_path/effects/holy_site_forest_faith":
        by("BBG_SACRED_PATH_WOODS_FAITH_ADJACENCY"),
    "beliefs/pantheon/sacred_path/effects/holy_site_marsh_faith":
        by("BBG_SACRED_PATH_MARSHES_FAITH_ADJACENCY"),
    "beliefs/pantheon/stone_circles/effects/quarry_faith":
        by("STONE_CIRCLES_QUARRY_FAITH_MODIFIER"),
    "beliefs/pantheon/stone_circles/effects/quarry_production":
        by("STONE_CIRCLES_QUARRY_PROD_MODIFIER_BBG"),
    # Founder beliefs.
    "beliefs/founder/cross_cultural_dialogue/effects/foreign_followers_per_science":
        by("CROSS_CULTURAL_DIALOGUE_SCIENCE_FOREIGN_FOLLOWER_MODIFIER", argument="PerXItems"),
    "beliefs/founder/cross_cultural_dialogue/effects/science_per_followers":
        by("CROSS_CULTURAL_DIALOGUE_SCIENCE_FOLLOWER_MODIFIER", scale=0.25),
    "beliefs/founder/lay_ministry/effects/culture_per_theater_square":
        by("LAY_MINISTRY_CULTURE_DISTRICTS_MODIFIER"),
    "beliefs/founder/lay_ministry/effects/faith_per_holy_site":
        by("LAY_MINISTRY_FAITH_DISTRICTS_MODIFIER"),
    "beliefs/founder/pilgrimage/effects/faith_per_city_at_theology":
        by("BBG_PILGRIMAGE_FAITH_CITY_THEOLOGY_MODIFIER"),
    "beliefs/founder/stewardship/effects/gold_per_commercial_hub":
        by("STEWARDSHIP_GOLD_DISTRICTS_MODIFIER"),
    "beliefs/founder/stewardship/effects/science_per_campus":
        by("STEWARDSHIP_SCIENCE_DISTRICTS_MODIFIER"),
    "beliefs/founder/tithe/effects/gold_per_city": by("TITHE_GOLD_CITY_MODIFIER"),
    "beliefs/founder/tithe/effects/gold_per_city_at_theology":
        by("BBG_TITHE_GOLD_CITY_THEOLOGY_MODIFIER"),
    "beliefs/founder/world_church/effects/culture_per_followers":
        by("WORLD_CHURCH_CULTURE_FOLLOWER_MODIFIER", scale=0.25),
    "beliefs/founder/world_church/effects/foreign_followers_per_culture":
        by("WORLD_CHURCH_CULTURE_FOREIGN_FOLLOWER_MODIFIER", argument="PerXItems"),
    # Follower beliefs.
    "beliefs/follower/divine_inspiration/effects/wonder_faith":
        by("DIVINE_INSPIRATION_WONDER_FAITH_MODIFIER"),
    "beliefs/follower/feed_the_world/effects/shrine_food":
        by("FEED_THE_WORLD_SHRINE_FOOD3_MODIFIER"),
    "beliefs/follower/feed_the_world/effects/shrine_housing":
        by("FEED_THE_WORLD_SHRINE_HOUSING_MODIFIER"),
    "beliefs/follower/feed_the_world/effects/temple_food":
        by("FEED_THE_WORLD_TEMPLE_FOOD3_MODIFIER"),
    "beliefs/follower/feed_the_world/effects/temple_housing":
        by("FEED_THE_WORLD_TEMPLE_HOUSING_MODIFIER"),
    "beliefs/follower/jesuit_education/effects/science_culture_building_discount_pct":
        by(*(
            f"BBG_PURCHASE_CHEAPER_BUILDING_{building}"
            for building in (
                "AMPHITHEATER", "BROADCAST_CENTER", "LIBRARY", "MUSEUM_ART", "MUSEUM_ARTIFACT",
                "RESEARCH_LAB", "UNIVERSITY",
            )
        )),
    "beliefs/follower/religious_community/effects/shrine_gold":
        by("BBG_RELIGIOUS_COMMUNITY_SHRINE_GOLD_MODIFIER"),
    "beliefs/follower/religious_community/effects/temple_gold":
        by("BBG_RELIGIOUS_COMMUNITY_TEMPLE_GOLD_MODIFIER"),
    "beliefs/follower/religious_community/effects/trade_gold_per_holy_building":
        by(*(
            f"RELIGIOUS_COMMUNITY_{building}_TRADING_MODIFIER"
            for building in ("HOLY_SITE", "SHRINE", "TEMPLE", "TIER3")
        )),
    "beliefs/follower/warrior_monks/effects/warrior_monks_in_city":
        # The stock grant is direct. The BBG reader also checks the attached city grant.
        by("ALLOW_WARRIOR_MONKS", argument=THERE),
    "beliefs/follower/work_ethic/effects/holy_site_production_from_adjacency":
        by("WORK_ETHIC_ADJACENCY_PRODUCTION_2", argument=THERE),
    "beliefs/follower/work_ethic/effects/shrine_production":
        by("WORK_ETHIC_SHRINE_PRODUCTION_MODIFIER"),
    "beliefs/follower/work_ethic/effects/temple_production":
        by("WORK_ETHIC_TEMPLE_PRODUCTION_MODIFIER"),
    # The one that hands it out asks for the districts.
    "beliefs/follower/zen_meditation/effects/amenity_one_specialty":
        by("ZEN_MEDITATION_AMENITY", argument=THERE, asks=("1",)),
    "beliefs/follower/zen_meditation/effects/amenity_two_specialty":
        by("ZEN_MEDITATION_AMENITY", argument=THERE, asks=("2",)),
    # Enhancer beliefs.
    "beliefs/enhancer/defender_of_the_faith/effects/friendly_city_combat_strength":
        by("DEFENDER_OF_FAITH_COMBAT_BONUS_MODIFIER", unasked=True),
    "beliefs/enhancer/defender_of_the_faith/effects/friendly_city_defense_strength":
        by("DEFENDER_OF_FAITH_COMBAT_BONUS_MODIFIER", whom=ATTACKING),
    # The units beside a Holy Site of the religion, or in the league those of its founder.
    "beliefs/enhancer/holy_waters/effects/holy_waters_heal":
        by("HOLY_WATERS_HEALING_MODIFIER", asks=("0",)),
    "beliefs/enhancer/holy_waters/effects/holy_waters_unit_heal":
        by("HOLY_WATERS_HEALING_MODIFIER", given_by="HOLY_WATERS_HEALING", unasked=True),
    "beliefs/enhancer/holy_order/effects/religious_unit_faith_discount_pct":
        by("HOLY_ORDER_APOSTLE_DISCOUNT_MODIFIER", "HOLY_ORDER_MISSIONARY_DISCOUNT_MODIFIER"),
    "beliefs/enhancer/just_war/effects/foreign_city_combat_strength":
        by("JUST_WAR_COMBAT_BONUS_MODIFIER"),
}

KEYED: dict[str, Ability] = {
    **GOVERNMENTS,
    **BELIEFS,
    # Policy cards and governments.
    "policies/bastions/effects/city_defense": by("BASTIONS_OUTERDEFENSE"),
    "policies/bastions/effects/city_ranged": by("BASTIONS_RANGEDSTRIKE"),
    "policies/communications_office/effects/governor_loyalty_per_title":
        by("COMMUNICATIONS_OFFICE_GOVERNOR_IDENTITY_PER_TITLE"),
    "policies/defense_of_motherland/effects/home_war_weariness_reduction_pct":
        by("DEFENSEOFMOTHERLAND_DOMESTICWARWEARINESS", scale=-1),
    "policies/defense_of_motherland/effects/support_production_pct":
        by(
            "DEFENSEOFMOTHERLAND_ATOMIC_SUPPORT_PRODUCTION",
            "DEFENSEOFMOTHERLAND_INFORMATION_SUPPORT_PRODUCTION",
            "DEFENSEOFMOTHERLAND_MODERN_SUPPORT_PRODUCTION",
        ),
    "policies/free_market/effects/commercial_building_gold_pct": halves("FREEMARKET"),
    "policies/grand_opera/effects/theater_building_culture_pct": halves("GRANDOPERA"),
    "policies/limes/effects/wall_production_pct":
        by(
            "LIMES_CASTLEPRODUCTION", "LIMES_STARFORTPRODUCTION",
            "LIMES_TSIKHEPRODUCTION", "LIMES_WALLSPRODUCTION",
        ),
    "policies/martial_law/effects/garrison_loyalty": by("MARTIALLAW_GARRISONIDENTITY"),
    "policies/martial_law/effects/war_weariness_reduction_pct":
        by("MARTIALLAW_OVERALLWARWEARINESS", scale=-1),
    "policies/professional_army/effects/upgrade_gold_discount_pct":
        by("PROFESSIONAL_ARMY_UNITUPGRADEDISCOUNT"),
    "policies/rationalism/effects/campus_building_science_pct": halves("RATIONALISM"),
    "policies/simultaneum/effects/holy_site_building_faith_pct": halves("SIMULTANEUM"),
    # Cards Better Balanced Game rebuilds, and its new ones. A number the shipped
    # rules have no modifier for is a 0 in them.
    **{
        f"policies/{card}/effects/{district}_adjacency_pct": by(*modifiers, add=True)
        for card, district, modifiers in (
            ("craftsmen", "industrial_zone", ("CRAFTSMEN_DISTRICTPRODUCTION",)),
            ("empirical_method", "campus", ("BBG_EMPIRICAL_METHOD_SCIENCE",)),
            ("master_artisans", "industrial_zone", ("BBG_MASTER_ARTISANS_PROD",)),
            ("natural_philosophy", "campus", ("NATURALPHILOSOPHY_DISTRICTSCIENCE",)),
            ("naval_infrastructure", "harbor", ("NAVALINFRASTRUCTURE_HARBORGOLD",)),
            ("town_charters", "commercial_hub", ("TOWNCHARTERS_DISTRICTGOLD",)),
        )
    },
    **{
        f"policies/{card}/effects/city_yield_with:{what}": by(modifier)
        for card, what, modifier in (
            ("craftsmen", "industrial_zone:production", "BBG_CRAFTSMEN_FLAT_PROD"),
            ("kolkhoz", "campus:food", "BBG_KOLKHOZ_FOOD_CAMPUS"),
            ("kolkhoz", "campus:production", "BBG_KOLKHOZ_PROD_CAMPUS"),
            ("kolkhoz", "industrial_zone:food", "BBG_KOLKHOZ_FOOD_IZ"),
            ("kolkhoz", "industrial_zone:production", "BBG_KOLKHOZ_PROD_IZ"),
            ("natural_philosophy", "campus:science", "BBG_NATURAL_PHILOSOPHY_FLAT_SCIENCE"),
            ("naval_infrastructure", "harbor:gold", "BBG_NAVAL_INFRASTRUCTURE_FLAT_GOLD"),
            ("town_charters", "commercial_hub:gold", "BBG_TOWNCHARTERS_FLAT_GOLD"),
        )
    },
    **{
        f"policies/{card}/effects/building_yield:{what}": by(modifier)
        for card, what, modifier in (
            ("military_research", "armory:science", "BBG_MILITARYRESEARCH_ARMORY_SCIENCE_MODIFIER"),
            ("military_research", "hangar:science", "BBG_MILITARYRESEARCH_HANGAR_SCIENCE_MODIFIER"),
            ("military_research", "medieval_walls:science",
             "BBG_MILITARYRESEARCH_MEDIEVALWALLS_SCIENCE_MODIFIER"),
            ("military_research", "shipyard:science",
             "BBG_MILITARYRESEARCH_SHIPYARD_SCIENCE_MODIFIER"),
            ("third_alternative", "seaport:culture",
             "BBG_THIRDALTERNATIVE_SEAPORT_CULTURE_MODIFIER"),
            ("third_alternative", "seaport:gold", "BBG_THIRDALTERNATIVE_SEAPORT_GOLD_MODIFIER"),
        )
    },
    "policies/arms_race/effects/nuclear_device_production_pct":
        by("BBG_ARMS_RACE_FASTER_NUKE", "BBG_ARMS_RACE_FASTER_THERMO"),
    "policies/battlefield_medicine/effects/foreign_land_heal":
        by("BBG_BATTLEFIELD_MEDICINE_HEAL_ENEMY", "BBG_BATTLEFIELD_MEDICINE_HEAL_NEUTRAL"),
    "policies/caravansaries/effects/international_trade_production":
        by("BBG_CARAVANSARIES_TRADEROUTEPRODUCTION"),
    "policies/triangular_trade/effects/international_trade_production":
        by("BBG_TRIANGULAR_TRADE_TRADEROUTEPRODUCTION"),
    "policies/collectivization/effects/domestic_trade_production":
        by("COLLECTIVIZATION_INTERNAL_TRADE_PRODUCTION"),
    "policies/collectivization/effects/trade_gold": by("BBG_COLLECTIVIZATION_GOLD"),
    "policies/colonial_offices/effects/foreign_continent_production_pct":
        by("COLONIALTAXES_FOREIGNPRODUCTION"),
    "policies/discipline/effects/barbarian_combat": by("DISCIPLINE_BARBARIANCOMBAT"),
    "policies/discipline/effects/recon_sight": by("BBG_DISCIPLINE_RECON_VISION"),
    "policies/equestrian_orders/effects/early_strategic_resource_income":
        by("BBG_POLICY_GIVE_FREE_HORSE", "BBG_POLICY_GIVE_FREE_IRON"),
    "policies/drill_manuals/effects/industrial_strategic_resource_income":
        by("BBG_POLICY_GIVE_FREE_COAL", "BBG_POLICY_GIVE_FREE_NITER"),
    "policies/resource_management/effects/modern_strategic_resource_income":
        by("BBG_POLICY_GIVE_FREE_ALUMINUM", "BBG_POLICY_GIVE_FREE_OIL"),
    "policies/resource_management/effects/improved_strategic_production":
        by("BBG_RESOURCE_MANAGEMENT_IMPROVED_STRATEGIC_RESOURCE_PRODUCTION"),
    "policies/military_standardization/effects/upgrade_gold_discount_pct":
        by("BBG_UPGRADE_DISCOUNT_45"),
    "policies/force_modernization/effects/upgrade_gold_discount_pct":
        by("BBG_UPGRADE_DISCOUNT_50", "PROFESSIONAL_ARMY_UNITUPGRADEDISCOUNT", add=True),
    "policies/force_modernization/effects/strategic_unit_cost_discount_pct":
        by("PROFESSIONAL_ARMY_RESOURCE_DISCOUNT_MODIFIER_CPLMOD"),
    "policies/retinues/effects/strategic_unit_cost_discount_pct":
        by("PROFESSIONAL_ARMY_RESOURCE_DISCOUNT_MODIFIER_CPLMOD"),
    "policies/gunboat_diplomacy/effects/gold_per_envoy":
        by("MERCHANTCONFEDERATION_INFLUENCETOKENGOLD"),
    "policies/gunboat_diplomacy/effects/open_city_state_borders":
        by("GUNBOATDIPLOMACY_OPENBORDERS", argument=THERE),
    "policies/sovereign_state/effects/open_city_state_borders":
        by("GUNBOATDIPLOMACY_OPENBORDERS", argument=THERE),
    "policies/insulae/effects/housing_at_1_district":
        by("INSULAE_SPECIALTYHOUSING", asks=("1",)),
    "policies/insulae/effects/housing_at_2_districts":
        by("INSULAE_SPECIALTYHOUSING", asks=("2",)),
    "policies/liberalism/effects/amenity_at_1_district":
        by("LIBERALISM_SPECIALTYAMENITY", asks=("1",)),
    "policies/liberalism/effects/amenity_at_2_districts":
        by("LIBERALISM_SPECIALTYAMENITY", asks=("2",)),
    "policies/medina_quarter/effects/housing_at_3_districts":
        by("MEDINAQUARTER_SPECIALTYHOUSING"),
    "policies/medina_quarter/effects/housing_per_specialty_district":
        by("BBG_MEDINA_HOUSING_DISTRICT"),
    "policies/military_command_center/effects/aerodrome_production_pct":
        by(
            "BBG_MILITARY_COMMAND_CENTER_AERODROME_BUILDING_PRODUCTION",
            "BBG_MILITARY_COMMAND_CENTER_AERODROME_PRODUCTION",
        ),
    "policies/military_command_center/effects/military_port_production_pct":
        by(
            "VETERANCY_ENCAMPMENT_BUILDINGS_PRODUCTION", "VETERANCY_ENCAMPMENT_PRODUCTION",
            "VETERANCY_HARBOR_BUILDINGS_PRODUCTION", "VETERANCY_HARBOR_PRODUCTION",
        ),
    "policies/praetorium/effects/governor_loyalty": by("PRAETORIUM_GOVERNORIDENTITY"),
    "policies/praetorium/effects/conquered_city_production_pct":
        by("BBG_PRAETORIUM_PRODUCTION_TO_CONQUERED_CITIES"),
    # The game counts alliance points in quarters.
    "policies/prosperity_pact/effects/alliance_points_per_turn":
        by("BBG_PROSPERITY_PACT_ALLIANCE_POINTS", scale=0.25),
    "policies/raj/effects/suzerain_all_yields":
        by(*(f"RAJ_{name}PERTRIBUTARY" for name in ("CULTURE", "FAITH", "GOLD", "SCIENCE"))),
    **{
        f"policies/raj/effects/city_state_route_{ours}": by(f"BBG_RAJ_CITY_TRADE_ROUTE_{theirs}")
        for ours, theirs in (
            ("culture", "CULTURE"), ("faith", "FAITH"), ("food", "FOOD"),
            ("production", "PROD"), ("science", "SCIENCE"),
        )
    },
    "policies/religious_orders/effects/religious_unit_foreign_spread_pct":
        by("BBG_RELIGIOUS_ORDERS_MORE_EFFECTIVE"),
    "policies/sports_media/effects/city_amenities":
        by("SPORTSMEDIA_STADIUMENTERTAINMENT", asks=()),
    "policies/sports_media/effects/stadium_amenity":
        by("SPORTSMEDIA_STADIUMENTERTAINMENT", asks=("BUILDING_STADIUM",)),
    # Governors.
    "governors/amani/promotions/emissary/effects/foreign_city_loyalty":
        by("EMISSARY_IDENTITY_PRESSURE_TO_FOREIGN_CITIES", scale=-1),
    "governors/ibrahim/effects/military_unit_production_pct": by("PASHA_BONUS_UNIT_PRODUCTION"),
    "governors/magnus/effects/harvest_pct": by("GROUNDBREAKER_BONUS_HARVEST_YIELDS"),
    "governors/reyna/effects/incoming_foreign_trade_gold":
        by("FOREIGN_EXCHANGE_GOLD_FROM_FOREIGN_TRADE_PASSING_THROUGH"),
    "governors/victor/promotions/garrison_commander/effects/city_unit_defense":
        by("GARRISON_COMMANDER_ADJUST_CITY_COMBAT_BONUS"),
    # Great People.
    "great_people/dwight_eisenhower/gifts/every_city/military_unit_production_pct":
        by("GREATPERSON_DWIGHT_EISENHOWER_ACTIVE"),
    "great_people/ibn_khaldun/gifts/every_city/happiness_yield_pct":
        by(*(
            f"GREAT_PERSON_INDIVIDUAL_IBN_KHALDUN_EMPIRE_HAPPY_{name}"
            for name in ("CULTURE", "FAITH", "GOLD", "PRODUCTION", "SCIENCE")
        )),
    "great_people/jamsetji_tata/effects/campus_tourism": by("GREATPERSON_CAMPUS_TOURISM"),
    "great_people/john_spilsbury/gifts/keeps/toys": by("GREATPERSON_GRANT_TOYS"),
    "great_people/margaret_mead/effects/culture": by("GREAT_PERSON_GRANT_LOTSO_CULTURE"),
    "great_people/margaret_mead/effects/science": by("GREAT_PERSON_GRANT_LOTSO_SCIENCE"),
    "great_people/masaru_ibuka/effects/industrial_zone_tourism":
        by("GREATPERSON_INDUSTRIAL_ZONE_TOURISM"),
    "great_people/raja_todar_mal/effects/domestic_route_gold_per_specialty_pct":
        by("GREATPERSON_DOMESTIC_ROUTE_GOLD_PER_SPECIALTY_DISTRICT", scale=100),
    "great_people/tupac_amaru/gifts/unit":
        by("GREAT_PERSON_INDIVIDUAL_TUPAC_AMARU_ACTIVE", argument="UnitType"),
    "modifiers/greatperson_ana_nzinga_active/effects/envoys":
        by("GREATPERSON_ANA_NZINGA_ACTIVE"),
    # Buildings, Wonders, districts and improvements.
    "buildings/chancery/effects/spy_capture_or_kill_science_per_level":
        by("CHANCERY_COUNTERYSPY_SCIENCE"),
    "buildings/film_studio/effects/modern_civ_tourism_pct":
        by("FILMSTUDIO_ENHANCEDLATETOURISM", argument="Modifier"),
    "buildings/prasat/effects/culture_per_population": by("PRASAT_CULTURE_POPULATION"),
    "buildings/shopping_mall/effects/tourism": by("SHOPPING_MALL_TOURISM"),
    "buildings/tsikhe/effects/siege_support_immunity":
        by(
            "TSIKHE_PREVENT_BYPASS_OUTER_DEFENSE",
            "TSIKHE_PREVENT_MELEE_ATTACK_OUTER_DEFENSES",
            argument=THERE,
        ),
    "districts/cothon/effects/naval_heal_full": by("COTHON_HEALFRIENDLY", scale=0.01),
    "districts/cothon/effects/naval_settler_production_pct":
        by("COTHON_NAVAL_UNIT_PRODUCTION", "COTHON_SETTLER_PRODUCTION"),
    "districts/suguba/effects/gold_faith_purchase_discount_pct":
        by(
            "SUGUBA_CHEAPER_BUILDING_PURCHASE", "SUGUBA_CHEAPER_DISTRICT_PURCHASE",
            "SUGUBA_CHEAPER_UNIT_PURCHASE",
        ),
    "improvements/feitoria/effects/foreign_route_gold": by("TRADE_GOLD_FROM_FEITORIA"),
    "modifiers/statueliberty_diplovp/effects/diplomatic_victory_points":
        by("STATUELIBERTY_DIPLOVP"),
    "wonders/apadana/effects/envoys_per_wonder":
        by("APADANA_AWARD_TWO_INFLUENCE_TOKEN_MODIFIER"),
    "wonders/etemenanki/effects/empire_marsh_science": by("ETEMENANKI_SCIENCE_MARSH"),
    "wonders/statue_of_zeus/effects/anti_cavalry_production_pct":
        by("STAUEZEUS_ANTI_CAVALRY_PRODUCTION"),
    # Units, promotions and civilizations.
    "promotions/ambush/effects/combat_all": by("AMBUSH_INCREASED_COMBAT_STRENGTH"),
    "promotions/battlecry/effects/attack_vs_melee_ranged": by("BATTLECRY_BONUS_VS_MELEE_RANGED"),
    "promotions/cobra_strike/effects/combat_all": by("COBRA_STRIKE_INCREASED_COMBAT_STRENGTH"),
    "promotions/embolon/effects/vs_naval": by("EMBOLON_BONUS_VS_NAVAL"),
    "promotions/exploding_palms/effects/combat_all":
        by("EXPLODING_PALMS_INCREASED_COMBAT_STRENGTH"),
    "promotions/garrison/effects/district_defense": by("GARRISON_BONUS_DISTRICTS"),
    "promotions/line_of_battle/effects/ranged_vs_naval": by("LINE_OF_BATTLE_BONUS_VS_NAVAL"),
    "units/tagma/effects/adjacent_combat_strength": by("TAGMA_COMBAT_STRENGTH"),
    "units/tagma/effects/adjacent_religious_strength": by("TAGMA_RELIGIOUS_COMBAT"),
    "civs/Babylon/effects/science_pct": by("TRAIT_SCIENCE_DECREASE"),
    "civs/Byzantium/effects/holy_city_combat_strength": by("BYZANTIUM_COMBAT_HOLY_CITIES"),
    "civs/England/effects/industrial_zone_building_production_pct":
        by("TRAIT_ADJUST_INDUSTRIAL_ZONE_BUILDINGS_PRODUCTION"),
    "civs/Hungary/effects/levied_unit_combat_strength": by("RAVEN_LEVY_COMBAT"),
    "civs/Hungary/effects/levied_unit_movement": by("RAVEN_LEVY_MOVEMENT"),
    "civs/Mali/effects/building_production_pct": by("TRAIT_LESS_BUILDING_PRODUCTION"),
    "civs/Zulu/effects/formation_combat_strength":
        by("TRAIT_LAND_ARMIES_COMBAT_STRENGTH", "TRAIT_LAND_CORPS_COMBAT_STRENGTH"),
}

KILL = "PercentDefeatedStrength"
# ``data/abilities.json`` names a modifier outright. These say more than that.
NAMED: dict[str, Ability] = {
    # Leaders' own Combat Strength.
    "ambiorix_ranged": by("ABILITY_AMBIORIX_NEIGHBOR_COMBAT_BONUS", tagged="CLASS_RANGED"),
    "barbarossa_combat_bonus_vs_unique_units":
        by(
            "BARBAROSSA_COMBAT_BONUS_VS_CITY_STATES",
            whom="REQUIREMENT_OPPONENT_UNIT_TAG_MATCHES",
        ),
    "bbg_science_on_kills": by("BBG_SCIENCE_ON_KILLS", argument=KILL),
    "bbg_sumer_influence_point_per_alliance_level":
        by(
            *(f"BBG_SUMER_INFLUENCE_POINT_PER_ALLIANCE_LEVEL_{level}" for level in (1, 2, 3)),
            scale=(1, 1 / 2, 1 / 3),
        ),
    "bbg_summer_combat_ally":
        by(
            *(f"BBG_SUMMER_COMBAT_ALLY_{level}" for level in (1, 2, 3)),
            scale=(1, 1 / 2, 1 / 3),
        ),
    "genghis_khan_heavy_cavalry":
        by(
            "TRAIT_CAVALRY_CAPTURE_CAVALRY", "TRAIT_COMBAT_BONUS_FOR_CAVALRY",
            argument=THERE, whom="PROMOTION_CLASS_HEAVY_CAVALRY",
        ),
    "hojo_tokimune_combat_bonus":
        by("HOJO_TOKIMUNE_COASTAL_COMBAT_BONUS", "HOJO_TOKIMUNE_SHALLOW_WATER_COMBAT_BONUS"),
    "leader_all_combat_units":
        by(
            "ABILITY_PHILIP_II_COMBAT_BONUS_OTHER_RELIGION",
            "ABILITY_TOMYRIS_BONUS_VS_WOUNDED_UNITS",
            tagged="CLASS_ALL_COMBAT_UNITS",
        ),
    "leader_warrior_monk":
        by(
            "ABILITY_AMBIORIX_NEIGHBOR_COMBAT_BONUS",
            "ABILITY_HOJO_TOKIMUNE_COASTAL_COMBAT_BONUS",
            "ABILITY_MUTAL_COMBAT_STRENGTH_NEAR_CAPITAL",
            tagged="CLASS_WARRIOR_MONK",
        ),
    "menelik_hills_combat": by("MENELIK_HILLS_COMBAT", given_by="TRAIT_HILLS_COMBAT"),
    "montezuma_aircraft":
        by("ABILITY_MONTEZUMA_COMBAT_BONUS_PER_LUXURY", tagged="CLASS_AIRCRAFT"),
    "nihang_strength":
        by(*(f"NIHANG_{name}_STRENGTH" for name in ("ACADEMY", "ARMORY", "BARRACKS"))),
    "trait_adjust_jointwar_experience":
        by("TRAIT_ADJUST_JOINTWAR_EXPERIENCE", argument="Range"),
    "trait_adjust_jointwar_plunder":
        by("TRAIT_ADJUST_JOINTWAR_PLUNDER", argument="Multiplier"),
    "trait_faith_into_science_hills":
        by("TRAIT_FAITH_INTO_CULTURE_HILLS", "TRAIT_FAITH_INTO_SCIENCE_HILLS"),
    "trait_faith_into_science_resource":
        by(
            "TRAIT_FAITH_INTO_CULTURE_HILLS", "TRAIT_FAITH_INTO_SCIENCE_HILLS",
            whom="REQUIREMENT_PLOT_RESOURCE_VISIBLE",
        ),
    "trait_grant_culture_unit_trained_bronze_working":
        by("TRAIT_GRANT_CULTURE_UNIT_TRAINED", argument=THERE, whom="TECH_BRONZE_WORKING"),
    "trait_leader_faith_kills": by("TRAIT_LEADER_FAITH_KILLS", argument=KILL),
    "trieu_unfriendly_movement":
        by("TRIEU_UNFRIENDLY_MOVEMENT", owner="ABILITY_TRIEU_FEATURES"),
    "voi_chien_unfriendly_movement":
        by("TRIEU_UNFRIENDLY_MOVEMENT", owner="ABILITY_VOI_CHIEN"),
    "trieu_features_robot": by("ABILITY_TRIEU_FEATURES", tagged="CLASS_GIANT_DEATH_ROBOT"),
    # The league's colonies are far away and not overseas.
    "colony_distance_from_capital":
        by(
            "BBG_REQUIRES_OBJECT_8_TILES_OR_MORE_FROM_CAPITAL",
            argument="MinDistance", requirement=True,
        ),
    "minor_civ_ayutthaya_culture_complete_building":
        by("MINOR_CIV_AYUTTHAYA_CULTURE_COMPLETE_BUILDING", argument="BuildingProductionPercent"),
    "minor_civ_ngazargamu_armory_purchase_bonus":
        by(*(
            f"MINOR_CIV_NGAZARGAMU_{building}_PURCHASE_BONUS"
            for building in ("ARMORY", "BARRACKS_STABLE", "MILITARY_ACADEMY")
        )),
    "monument_to_the_gods_end_era":
        by("MONUMENT_TO_THE_GODS_ANCIENTCLASSICALWONDER_MODIFIER", argument="EndEra"),
    "steel_unlock_urban_defenses": by("STEEL_UNLOCK_URBAN_DEFENSES", argument="DefenseValue"),
    "trait_powered_buildings_more_production":
        by(*(
            f"TRAIT_POWERED_BUILDINGS_MORE_{name}"
            for name in ("CULTURE", "FOOD", "GOLD", "PRODUCTION", "SCIENCE")
        )),
}


def abilities(load) -> dict[str, Ability]:
    """Every pair, by the path of our number: ``file/entry/.../key``."""
    named = {
        f"abilities/{name}": NAMED.get(
            name, by(name.upper(), requirement=name.startswith("requires_"))
        )
        for name in load("abilities")
    }
    return {**KEYED, **named}


def at(load, path: str):
    """Our number, or 0 where a ruleset has taken the key out."""
    name, *keys = path.split("/")
    here = load(name)
    for key in keys:
        if key not in here:
            return 0
        here = here[key]
    return here


# ------------------------------------------------------------ the game's side


def attachments(tables: dict) -> dict[str, set[tuple[str, str]]]:
    """Who has each modifier, one given by another modifier included."""
    direct: dict[str, set[tuple[str, str]]] = {}
    for table, column in ATTACHMENTS.items():
        owner = TABLES[table][0]
        for row in tables.get(table, {}).values():
            direct.setdefault(row[column], set()).add((table, row[owner]))
    arguments = tables.get("ModifierArguments", {})
    givers: dict[str, set[str]] = {}
    for (modifier, name), row in arguments.items():
        if name == "ModifierId":
            givers.setdefault(row["Value"], set()).add(modifier)

    def owners(modifier: str, seen: frozenset = frozenset()) -> set[tuple[str, str]]:
        found = set(direct.get(modifier, ()))
        for giver in givers.get(modifier, set()) - seen:
            found |= owners(giver, seen | {giver})
        return found

    return {modifier: owners(modifier) for modifier in {*direct, *givers}}


def value_of(text: str, eras: list[str]):
    """One argument as our files write it."""
    if text.startswith("ERA_"):
        return eras.index(text)
    if text.startswith("UNIT_"):
        return text.removeprefix("UNIT_").lower()
    # One amount for each of several yields, always the same.
    amounts = {float(part) for part in text.split(",")}
    if len(amounts) != 1:
        raise ValueError(f"different amounts in {text!r}")
    return amounts.pop()


# The tables whose entries are carried whole, and what the game calls them.
WHOLE = {
    "policies": ("PolicyModifiers", "POLICY_"),
    "governments": ("GovernmentModifiers", "GOVERNMENT_"),
    "beliefs": ("BeliefModifiers", "BELIEF_"),
}
# The files that sort their entries into classes, and the names of ours that are
# not the game's.
IN_CLASSES = frozenset(("beliefs",))
GAME_NAMES = {"defender_of_the_faith": "defender_of_faith"}


def card_of(path: str) -> tuple[str, str] | None:
    """The policy card, government or belief a number of ours belongs to, by the
    game's table and name."""
    name, *rest = path.split("/")
    if name not in WHOLE:
        return None
    return whole_entry(name, rest[1 if name in IN_CLASSES else 0])


def whole_entry(file: str, entry: str) -> tuple[str, str]:
    table, prefix = WHOLE[file]
    return table, prefix + GAME_NAMES.get(entry, entry).upper()


def asked(tables: dict, modifier: str) -> tuple[str, ...]:
    """The arguments of the requirements a modifier has for its subject."""
    name = tables["Modifiers"].get((modifier,), {}).get("SubjectRequirementSetId")
    wanted = {
        row["RequirementId"]
        for row in tables["RequirementSetRequirements"].values()
        if name and row["RequirementSetId"] == name
    }
    return tuple(sorted(
        row["Value"] for key, row in tables["RequirementArguments"].items() if key[0] in wanted
    ))


def has_condition(tables: dict, modifier: str, what: str) -> bool:
    """Whether a modifier has a requirement of this type, or one that names this."""
    row = tables["Modifiers"].get((modifier,), {})
    sets = {row.get("OwnerRequirementSetId"), row.get("SubjectRequirementSetId")} - {None, ""}
    wanted = {
        row["RequirementId"]
        for row in tables["RequirementSetRequirements"].values()
        if row["RequirementSetId"] in sets
    }
    return any(
        tables["Requirements"].get((name,), {}).get("RequirementType") == what for name in wanted
    ) or any(
        key[0] in wanted and row["Value"] == what
        for key, row in tables["RequirementArguments"].items()
    )


def holds(tables: dict, held: dict, ability: Ability, card: tuple | None, modifier: str) -> bool:
    """Whether somebody has the modifier, in the way the number of ours means."""
    owners = held.get(modifier, set())
    # The card hands the ability out, and the modifier is the ability's.
    of_card = held.get(ability.given_by, set()) if ability.given_by else owners
    if not owners or card and card not in of_card:
        return False
    if ability.unasked and any(
        tables["Modifiers"].get((modifier,), {}).get(column)
        for column in ("OwnerRequirementSetId", "SubjectRequirementSetId")
    ):
        return False
    if ability.pays is not None:
        paid = tables["ModifierArguments"].get((modifier, "YieldType"), {}).get("Value", "")
        if paid != ability.pays:
            return False
    if ability.owner and ability.owner not in {name for _, name in owners}:
        return False
    if ability.given_by and not held.get(ability.given_by):
        return False
    if ability.whom and not has_condition(tables, modifier, ability.whom):
        return False
    return ability.asks is None or asked(tables, modifier) == ability.asks


def worth(
    tables: dict, held: dict, ability: Ability, eras: list[str], card: tuple | None = None,
):
    """The number the database gives one ability: 0 when nobody has it."""
    if ability.tagged:
        reached = {(name, ability.tagged) in tables["TypeTags"] for name in ability.modifiers}
        if len(reached) != 1:
            raise ValueError(f"{', '.join(ability.modifiers)} differ about {ability.tagged}")
        return int(reached.pop())
    found = []
    scales = ability.scale
    if not isinstance(scales, tuple):
        scales = (scales,) * len(ability.modifiers)
    if len(scales) != len(ability.modifiers):
        raise ValueError(f"{len(scales)} scales for {', '.join(ability.modifiers)}")
    for modifier, scale in zip(ability.modifiers, scales):
        if ability.requirement:
            row = tables["RequirementArguments"].get((modifier, ability.argument))
            if row is None and (modifier,) not in tables["Requirements"]:
                found.append(0)
                continue
        elif not holds(tables, held, ability, card, modifier):
            found.append(0)
            continue
        elif ability.argument == THERE:
            found.append(1)
            continue
        else:
            row = tables["ModifierArguments"].get((modifier, ability.argument))
        if row is None:
            raise KeyError(f"{modifier} has no {ability.argument}")
        value = value_of(row["Value"], eras)
        found.append(value if isinstance(value, str) else round(value * scale, 6))
    if ability.add:
        return sum(found)
    if len(set(found)) != 1:
        raise ValueError(f"{', '.join(ability.modifiers)} differ: {found}")
    return found[0]


def requirement_set(tables: dict, name: str | None, members: dict, own: set) -> object:
    """What a requirement set asks, sets inside it included."""
    if not name:
        return None
    asked = []
    for requirement in members.get(name, ()):
        row = tables["Requirements"].get((requirement,), {})
        arguments = {
            key[1]: entry["Value"]
            for key, entry in tables["RequirementArguments"].items()
            if key[0] == requirement and key not in own
        }
        inner = arguments.pop("RequirementSetId", None)
        asked.append((
            row.get("RequirementType"), row.get("Inverse", "0"), tuple(sorted(arguments.items())),
            requirement_set(tables, inner, members, own),
        ))
    kind = tables["RequirementSets"].get((name,), {}).get("RequirementSetType")
    # One requirement is asked the same way by "all of these" and "any of these".
    return (kind if len(asked) > 1 else None, tuple(sorted(asked, key=repr))) if asked else None


def circumstances(tables: dict, modifier: str, own: set) -> dict[str, object]:
    """All a modifier says besides its amount: who has it, when it holds, for
    whom, and what else it is told. ``own`` are the arguments that ``ABILITIES``
    compares as numbers of their own."""
    members: dict[str, list[str]] = {}
    for row in tables["RequirementSetRequirements"].values():
        members.setdefault(row["RequirementSetId"], []).append(row["RequirementId"])
    row = tables["Modifiers"].get((modifier,), {})
    return {
        "type": row.get("ModifierType"),
        "once": (row.get("RunOnce", "0"), row.get("Permanent", "0")),
        "for whom": requirement_set(tables, row.get("OwnerRequirementSetId"), members, own),
        "to what": requirement_set(tables, row.get("SubjectRequirementSetId"), members, own),
        "arguments": sorted(
            (key[1], entry["Value"])
            for key, entry in tables["ModifierArguments"].items()
            if key[0] == modifier and key not in own
        ),
    }


# A modifier under another condition than in the game, where another number of
# ours has the rest.
CONDITIONS_TOLD = {
    "TOMYRIS_BONUS_VS_WOUNDED_UNITS": "bbg_tomyris_bonus_vs_wounded_units_medieval_modifier",
}


def told_apart(before: dict, after: dict, load) -> dict[str, list[str]]:
    """The numbers whose modifiers two databases do not merely value differently,
    with what differs. One that nobody has any more is a 0 and is left out."""
    pairs = abilities(load)
    own = {(name, pair.argument) for pair in pairs.values() for name in pair.modifiers}
    had, held = attachments(before), attachments(after)
    conditions = {*CONDITIONS_TOLD, *(
        name for pair in pairs.values() if pair.whom or pair.unasked for name in pair.modifiers
    )}
    found: dict[str, list[str]] = {}
    for path, pair in pairs.items():
        card = card_of(path)
        for modifier in pair.modifiers:
            if pair.requirement or pair.tagged or not holds(after, held, pair, card, modifier):
                continue
            # What one ruleset adds has nothing to be compared with.
            if not holds(before, had, pair, card, modifier):
                continue
            was, now = circumstances(before, modifier, own), circumstances(after, modifier, own)
            unlike = [
                part for part in was
                if was[part] != now[part]
                and not (modifier in conditions and part in ("for whom", "to what"))
            ]
            if card is None and pair.owner is None and had.get(modifier) != held[modifier]:
                unlike.append("owner")
            if unlike:
                found.setdefault(path, []).append(f"{modifier}: {', '.join(unlike)}")
    return found


def project_abilities(tables: dict, eras: list[str], load) -> dict[str, dict]:
    if not tables.get("ModifierArguments"):
        return {}
    held = attachments(tables)
    return {
        path: {"value": worth(tables, held, ability, eras, card_of(path))}
        for path, ability in abilities(load).items()
    }


def ours_abilities(load) -> dict[str, dict]:
    return {path: {"value": at(load, path)} for path in abilities(load)}


# ------------------------------------------- cards that hurry units of an era

# The game has a modifier for each class of unit in each era, and we have an
# effect for each family of classes with the eras beside it.
UNIT_PRODUCTION = "MODIFIER_PLAYER_CITIES_ADJUST_UNIT_TAG_ERA_PRODUCTION"
PRODUCTION_CLASSES = {
    "infantry_production_pct": ("melee", "anti_cavalry", "ranged"),
    "recon_production_pct": ("recon",),
    "siege_production_pct": ("siege",),
    "cavalry_production_pct": ("light_cavalry", "heavy_cavalry"),
    "naval_production_pct": ("naval_melee", "naval_ranged", "naval_raider"),
    "naval_raider_production_pct": ("naval_raider",),
    "carrier_production_pct": ("naval_carrier",),
    "air_production_pct": ("air_fighter", "air_bomber"),
    "support_production_pct": ("support",),
}
# The eras a unit can be of: the game has no row for the Future era.
UNIT_ERAS = tuple(range(8))


def project_unit_production(tables: dict, eras: list[str]) -> dict[str, dict]:
    """By card and class of unit: how much faster, and in which eras."""
    cards: dict[str, dict[str, dict[int, float]]] = {}
    for row in tables.get("PolicyModifiers", {}).values():
        modifier = row["ModifierId"]
        if tables["Modifiers"].get((modifier,), {}).get("ModifierType") != UNIT_PRODUCTION:
            continue
        said = {
            name: tables["ModifierArguments"][modifier, name]["Value"]
            for name in ("Amount", "EraType", "UnitPromotionClass")
        }
        kind = said["UnitPromotionClass"].removeprefix("PROMOTION_CLASS_").lower()
        at = cards.setdefault(row["PolicyType"].removeprefix("POLICY_").lower(), {})
        at.setdefault(kind, {})[eras.index(said["EraType"])] = float(said["Amount"])
    out = {}
    for card, classes in cards.items():
        out[card] = {"classes": {}}
        for kind, amounts in sorted(classes.items()):
            if len(set(amounts.values())) != 1:
                raise ValueError(f"{card} hurries {kind} by different amounts")
            out[card]["classes"][kind] = [next(iter(amounts.values())), sorted(amounts)]
    return out


def ours_unit_production(load) -> dict[str, dict]:
    out = {}
    for card, entry in load("policies").items():
        eras = entry.get("unit_eras") or UNIT_ERAS
        gaps = entry.get("unit_era_gaps", {})
        classes = {
            kind: [float(entry["effects"][effect]), [e for e in eras if e not in gaps.get(kind, ())]]
            for effect, kinds in PRODUCTION_CLASSES.items()
            if effect in entry.get("effects", {})
            for kind in kinds
        }
        if classes:
            out[card] = {"classes": dict(sorted(classes.items()))}
    return out


def write_unit_production(entry: dict, classes: dict) -> None:
    """The same the other way round: a card's effects, eras and gaps."""
    effects = entry.setdefault("effects", {})
    for effect in PRODUCTION_CLASSES:
        effects.pop(effect, None)
    left = dict(classes)
    for effect, kinds in PRODUCTION_CLASSES.items():
        amounts = {left[kind][0] for kind in kinds if kind in left}
        if len(amounts) != 1 or not all(kind in left for kind in kinds):
            continue
        effects[effect] = amounts.pop()
        for kind in kinds:
            del left[kind]
    if left:
        raise ValueError(f"no effect hurries {sorted(left)} alone")
    eras = sorted({era for _, some in classes.values() for era in some})
    gaps = {
        kind: missing for kind, (_, some) in classes.items()
        if (missing := [era for era in eras if era not in some])
    }
    for field, value in (("unit_eras", eras), ("unit_era_gaps", gaps)):
        entry.pop(field, None)
        if value:
            entry[field] = value


# ------------------------------------------------ what a card does and we do not

def league_card_parts(tables: dict) -> set[tuple[str, str]]:
    """The exact rows handled outside the common numeric comparisons."""
    checked = set()
    always = {"once": ("0", "0"), "for whom": None, "to what": None}
    public = "PUBLICTRANSPORT_FARMREPLACEGOLD"
    grant = circumstances(tables, public, set())
    # SQLite's game cache stores these two Boolean arguments as 1.
    grant["arguments"] = [
        (key, "1" if value == "true" else value) for key, value in grant["arguments"]
    ]
    if grant == {
        **always, "type": "MODIFIER_PLAYER_DISTRICT_CREATE_YIELD",
        "arguments": [
            ("Amount", "50"), ("DistrictType", "DISTRICT_NEIGHBORHOOD"),
            ("ImprovementType", "IMPROVEMENT_FARM"), ("MustReplaceImprovement", "1"),
            ("YieldBasedOnAppeal", "1"), ("YieldType", "YIELD_GOLD"),
        ],
    }:
        checked.add(("POLICY_PUBLIC_TRANSPORT", public))

    # The text ability does no work. Both the government and its legacy
    # separately grant the movement that the numeric importer already reads.
    label = "BBG_MERCHANT_REPUBLIC_ADD_EMBARKED_ABILITY_TEXT_ONLY"
    ability = "BBG_ABILITY_MERCHANT_REPUBLIC_EMBARKED_MOVEMENT"
    move = "BBG_MERCHANT_REPUBLIC_EMBARKED_MOVEMENT"
    if (not any(unit == ability for unit, _ in tables["UnitAbilityModifiers"])
            and circumstances(tables, label, set()) == {
                **always, "type": "MODIFIER_PLAYER_UNITS_GRANT_ABILITY",
                "arguments": [("AbilityType", ability)],
            } and circumstances(tables, move, set()) == {
                **always, "type": "MODIFIER_PLAYER_ADJUST_EMBARKED_MOVEMENT",
                "arguments": [("Amount", "1")],
            }):
        for table, owner in (("PolicyModifiers", "POLICY_GOV_MERCHANT_REPUBLIC"),
                             ("GovernmentModifiers", "GOVERNMENT_MERCHANT_REPUBLIC")):
            if (owner, move) in tables[table]:
                checked.add((owner, label))

    # In BBG alone the Jahazi does not exist. The complete Expanded table
    # checks the four naval cards and their production grant in civ6_cpl_units.
    jahazi = "POLICY_SUK_JAHAZI_PRODUCTION"
    if (jahazi,) not in tables["Modifiers"] and ("UNIT_SUK_JAHAZI",) not in tables["Units"]:
        # name_new_cards has already normalized BBG_POLICY_NAVAL_GUILDS.
        checked.add(("POLICY_NAVAL_GUILDS", jahazi))
    return checked


# Gorgo's Strength from the government she has: only a host's board has her.
FOR_GORGO = "BBG_GIVE_MODIFIER_GORGO_GOVERNMENT_"
# What a belief gives to Mvemba a Nzinga alone, who cannot found a religion.
FOR_KONGO = "BBG_KONGO_"
# One row for each promotion, which is ``promotion_combat_strength``.
FOR_PROMOTIONS = "BBG_OLIGARCHY_PROMOTION_"
# The same number for another set of cities, which is
# ``abilities/colony_distance_from_capital``.
FOR_COLONIES = frozenset((
    "COLONIALOFFICES_FOREIGNGROWTH", "COLONIALOFFICES_FOREIGNIDENTITY",
    "COLONIALTAXES_FOREIGNGOLD", "COLONIALTAXES_FOREIGNPRODUCTION",
))


def card_parts_left_out(before: dict, after: dict, load) -> set[tuple[str, str]]:
    """What another ruleset changes about the cards, the governments and the
    beliefs and no number of ours says."""
    pairs = abilities(load)
    own = {(name, pair.argument) for pair in pairs.values() for name in pair.modifiers}
    said: dict[tuple, set[str]] = {}
    for path, pair in pairs.items():
        if card := card_of(path):
            rows = (pair.given_by,) if pair.given_by else pair.modifiers
            said.setdefault(card, set()).update(rows)
            said.setdefault(card, set()).update(pair.modifiers if pair.tagged else ())

    # Our modifiers.json has it, and its attachment is the entry's.
    for file in WHOLE:
        entries = load(file)
        for group in entries.values() if file in IN_CLASSES else (entries,):
            for name, entry in group.items():
                attached = {modifier.upper() for modifier in entry.get("modifiers", ())}
                said.setdefault(whole_entry(file, name), set()).update(attached)

    def held(tables: dict) -> dict[tuple, dict[str, list[tuple[str, str]]]]:
        """What each card brings, and the rows that hand each of them out."""
        cards: dict[tuple, dict[str, list[tuple[str, str]]]] = {}
        given = {
            key[0]: row["Value"]
            for key, row in tables["ModifierArguments"].items() if key[1] == "ModifierId"
        }
        for table, _ in WHOLE.values():
            for row in tables[table].values():
                name = row["ModifierId"]
                card = table, row[TABLES[table][0]]
                brought = cards.setdefault(card, {}).setdefault(given.get(name, name), [])
                if name in given:
                    brought.append((repr(circumstances(tables, name, own)), name))
        return cards

    was, now = held(before), held(after)
    left = set()
    for card in sorted(was.keys() | now.keys()):
        for modifier in sorted(was.get(card, {}).keys() | now.get(card, {}).keys()):
            kind = {
                tables["Modifiers"].get((modifier,), {}).get("ModifierType")
                for tables in (before, after)
            }
            if modifier.startswith((FOR_GORGO, FOR_PROMOTIONS, FOR_KONGO)):
                continue
            # Handed out under other conditions, whatever it is.
            before_it, after_it = (
                sorted(cards.get(card, {}).get(modifier, ())) for cards in (was, now)
            )
            if before_it and after_it and [how for how, _ in before_it] != [
                how for how, _ in after_it
            ]:
                left.update(
                    (card[1], name) for _, name in after_it if name not in said.get(card, set())
                )
            if modifier in said.get(card, set()) | FOR_COLONIES or UNIT_PRODUCTION in kind:
                continue
            both = card in was and card in now and modifier in was[card] and modifier in now[card]
            if both and circumstances(before, modifier, own) == circumstances(after, modifier, own):
                continue
            left.add((card[1], modifier))
    return left
