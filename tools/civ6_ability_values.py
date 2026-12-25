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
    "RequirementSets": "RequirementSetId",
}


@dataclass(frozen=True)
class Ability:
    """The modifiers behind one number.

    ``scale`` turns the game's number into ours: -1 where the game takes away
    what our key calls a reduction, 100 where ours is a percentage. ``add`` sums
    the modifiers, which otherwise have to agree. ``requirement`` reads a
    requirement's argument in place of a modifier's.
    """

    modifiers: tuple[str, ...]
    argument: str = "Amount"
    scale: float = 1
    add: bool = False
    requirement: bool = False


def by(*modifiers: str, **how) -> Ability:
    return Ability(modifiers, **how)


def halves(card: str) -> Ability:
    """A card that pays once for the size of a city and once for its district."""
    rows = f"{card}_BUILDING_YIELDS_HIGH"
    return by(f"{rows}_POP", f"{rows}_ADJACENCY", add=True)


# Only whether the modifier is there: it has no amount.
THERE = "(attached)"

KEYED: dict[str, Ability] = {
    # Beliefs.
    "beliefs/pantheon/city_patron_goddess/effects/first_district_production_pct":
        by("CITY_PATRON_GODDESS_DISTRICT_PRODUCTION_MODIFIER"),
    "beliefs/pantheon/god_of_the_forge/effects/early_military_production_pct":
        by("GOD_OF_THE_FORGE_UNIT_ANCIENT_CLASSICAL_PRODUCTION_MODIFIER"),
    "beliefs/pantheon/monument_to_the_gods/effects/ancient_classical_wonder_production_pct":
        by("MONUMENT_TO_THE_GODS_ANCIENTCLASSICALWONDER_MODIFIER"),
    "beliefs/founder/lay_ministry/effects/culture_per_theater_square":
        by("LAY_MINISTRY_CULTURE_DISTRICTS_MODIFIER"),
    "beliefs/founder/lay_ministry/effects/faith_per_holy_site":
        by("LAY_MINISTRY_FAITH_DISTRICTS_MODIFIER"),
    "beliefs/founder/stewardship/effects/gold_per_commercial_hub":
        by("STEWARDSHIP_GOLD_DISTRICTS_MODIFIER"),
    "beliefs/founder/stewardship/effects/science_per_campus":
        by("STEWARDSHIP_SCIENCE_DISTRICTS_MODIFIER"),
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
    "beliefs/enhancer/defender_of_the_faith/effects/friendly_city_combat_strength":
        by("DEFENDER_OF_FAITH_COMBAT_BONUS_MODIFIER"),
    "beliefs/enhancer/holy_order/effects/religious_unit_faith_discount_pct":
        by("HOLY_ORDER_APOSTLE_DISCOUNT_MODIFIER", "HOLY_ORDER_MISSIONARY_DISCOUNT_MODIFIER"),
    "beliefs/enhancer/just_war/effects/foreign_city_combat_strength":
        by("JUST_WAR_COMBAT_BONUS_MODIFIER"),
    # Policy cards and governments.
    "policies/bastions/effects/city_defense": by("BASTIONS_OUTERDEFENSE"),
    "policies/bastions/effects/city_ranged": by("BASTIONS_RANGEDSTRIKE"),
    "policies/communications_office/effects/governor_loyalty":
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
    "policies/gov_communism/legacy_effects/governor_production_per_pop":
        by("COMMUNISM_PRODUCTIVE_PEOPLE"),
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
    "governments/communism/effects/governor_production_per_pop":
        by("COMMUNISM_PRODUCTIVE_PEOPLE"),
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
    "civs/Byzantium/effects/holy_city_combat_strength": by("BYZANTIUM_COMBAT_HOLY_CITIES"),
    "civs/England/effects/industrial_zone_building_production_pct":
        by("TRAIT_ADJUST_INDUSTRIAL_ZONE_BUILDINGS_PRODUCTION"),
    "civs/Hungary/effects/levied_unit_combat_strength": by("RAVEN_LEVY_COMBAT"),
    "civs/Hungary/effects/levied_unit_movement": by("RAVEN_LEVY_MOVEMENT"),
    "civs/Zulu/effects/formation_combat_strength":
        by("TRAIT_LAND_ARMIES_COMBAT_STRENGTH", "TRAIT_LAND_CORPS_COMBAT_STRENGTH"),
}

# ``data/abilities.json`` names a modifier outright. These say more than that.
NAMED: dict[str, Ability] = {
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


def worth(tables: dict, held: dict, ability: Ability, eras: list[str]):
    """The number the database gives one ability: 0 when nobody has it."""
    found = []
    for modifier in ability.modifiers:
        if ability.requirement:
            row = tables["RequirementArguments"].get((modifier, ability.argument))
        elif not held.get(modifier):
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
        found.append(value if isinstance(value, str) else round(value * ability.scale, 6))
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


def told_apart(before: dict, after: dict, load) -> dict[str, list[str]]:
    """The numbers whose modifiers two databases do not merely value differently,
    with what differs. One that nobody has any more is a 0 and is left out."""
    pairs = abilities(load)
    own = {(name, pair.argument) for pair in pairs.values() for name in pair.modifiers}
    had, held = attachments(before), attachments(after)
    found: dict[str, list[str]] = {}
    for path, pair in pairs.items():
        for modifier in pair.modifiers:
            if pair.requirement or not held.get(modifier):
                continue
            was, now = circumstances(before, modifier, own), circumstances(after, modifier, own)
            unlike = [part for part in was if was[part] != now[part]]
            if had.get(modifier) != held[modifier]:
                unlike.append("owner")
            if unlike:
                found.setdefault(path, []).append(f"{modifier}: {', '.join(unlike)}")
    return found


def project_abilities(tables: dict, eras: list[str], load) -> dict[str, dict]:
    if not tables.get("ModifierArguments"):
        return {}
    held = attachments(tables)
    return {
        path: {"value": worth(tables, held, ability, eras)}
        for path, ability in abilities(load).items()
    }


def ours_abilities(load) -> dict[str, dict]:
    return {path: {"value": at(load, path)} for path in abilities(load)}
