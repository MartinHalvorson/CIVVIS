"""Compare conditional BBG ability rows with the simulator's combat and purchase rules."""

import civ6_ability_values as abilities

# Changed subject requirements in addition to the values projected by the generator.
SUBJECTS = {
    "abilities/great_turkish_bombard_strength": ["GREAT_TURKISH_BOMBARD_STRENGTH"],
    "abilities/minor_civ_ngazargamu_armory_purchase_bonus":
        ["MINOR_CIV_NGAZARGAMU_BARRACKS_STABLE_PURCHASE_BONUS"],
    "abilities/spear_of_fionn_adjust_combat_strength": ["SPEAR_OF_FIONN_ADJUST_COMBAT_STRENGTH"],
    "civs/Zulu/effects/formation_combat_strength":
        ["TRAIT_LAND_ARMIES_COMBAT_STRENGTH", "TRAIT_LAND_CORPS_COMBAT_STRENGTH"],
    "promotions/battlecry/effects/attack_vs_melee_ranged": ["BATTLECRY_BONUS_VS_MELEE_RANGED"],
}


def requirement(kind, *args, nested=None):
    return ("REQUIREMENT_" + kind, "0", args, nested)


def verify(tables):
    """Inspect the actual links, tests and values, including each suzerain attachment."""
    held = abilities.attachments(tables)
    all_of, any_of = "REQUIREMENTSET_TEST_ALL", "REQUIREMENTSET_TEST_ANY"

    def check(name, owner, kind, target, permanent="0", **args):
        row = abilities.circumstances(tables, name, set())
        # The private cache serializes SQLite booleans as 0/1. The source
        # SQL database stores the equivalent true/false strings.
        if "Corps" in args:
            row["arguments"] = [
                (key, {"0": "false", "1": "true"}.get(value, value) if key == "Corps" else value)
                for key, value in row["arguments"]
            ]
        if held.get(name) != {owner} or row != {
            "type": "MODIFIER_" + kind, "once": ("0", permanent),
            "for whom": None, "to what": target, "arguments": sorted(args.items()),
        }:
            raise ValueError(f"Unexpected BBG modifier or owner for {name}")

    attack = requirement("PLAYER_IS_ATTACKING")
    strength = "UNIT_ADJUST_COMBAT_STRENGTH"
    check("SPEAR_OF_FIONN_ADJUST_COMBAT_STRENGTH", ("UnitAbilityModifiers", "ABILITY_SPEAR_OF_FIONN"),
          strength, (None, (attack,)), Amount="3")
    classes = ("ANTI_CAVALRY", "MELEE", "MONK", "NIHANG", "RANGED", "RECON")
    opponents = (any_of, tuple(
        requirement("OPPONENT_UNIT_PROMOTION_CLASS_MATCHES", ("UnitPromotionClass", "PROMOTION_CLASS_" + key))
        for key in classes
    ))
    check("BATTLECRY_BONUS_VS_MELEE_RANGED", ("UnitPromotionModifiers", "PROMOTION_BATTLECRY"),
          strength, (all_of, (attack, requirement("REQUIREMENTSET_IS_MET", nested=opponents))), Amount="5")
    for formation, corps in (("ARMIES", "false"), ("CORPS", "true")):
        check(f"TRAIT_LAND_{formation}_COMBAT_STRENGTH", ("TraitModifiers", "TRAIT_LEADER_AMABUTHO"),
              "PLAYER_CORPS_ARMY_MODIFIED_STRENGTH",
              (None, (requirement("PLAYER_HAS_CIVIC", ("CivicType", "CIVIC_MOBILIZATION")),)),
              Amount="2", Corps=corps, Domain="DOMAIN_LAND")

    ability = "ABILITY_GREAT_TURKISH_BOMBARD"
    check("TRAIT_SIEGE_ABILITY", ("TraitModifiers", "TRAIT_CIVILIZATION_GREAT_TURKISH_BOMBARD"),
          "PLAYER_UNITS_GRANT_ABILITY", None, permanent="1", AbilityType=ability)
    if {tag for name, tag in tables["TypeTags"] if name == ability} != {"CLASS_SIEGE"}:
        raise ValueError("Great Turkish Bombard must apply to Siege")
    check("GREAT_TURKISH_BOMBARD_STRENGTH", ("UnitAbilityModifiers", ability), strength, None, Amount="3")

    owner = ("TraitModifiers", "MINOR_CIV_NGAZARGAMU_TRAIT")
    suzerain = (all_of, tuple(requirement("PLAYER_IS_" + key)
                              for key in ("AT_PEACE", "SUZERAIN", "SUZERAIN_BONUS_ENABLED")))
    tiers = {
        "BARRACKS_STABLE": ("BARRACKS", "BASILIKOI_PAIDES", "ORDU", "STABLE"),
        "ARMORY": ("ARMORY",),
        "MILITARY_ACADEMY": ("MILITARY_ACADEMY",),
    }
    prefix = "MINOR_CIV_NGAZARGAMU_"
    for tier, buildings in tiers.items():
        key = tier + "_PURCHASE_BONUS"
        check(prefix + "UNIQUE_INFLUENCE_" + key, owner, "ALL_PLAYERS_ATTACH_MODIFIER",
              suzerain, ModifierId=prefix + key)
        target = (any_of if len(buildings) > 1 else None, tuple(
            requirement("CITY_HAS_BUILDING", ("BuildingType", "BUILDING_" + item)) for item in buildings
        ))
        check(prefix + key, owner, "PLAYER_CITIES_ADJUST_UNITS_PURCHASE_COST", target,
              Amount="10", UnitDomain="DOMAIN_LAND")


def take_verified(tables, differences):
    """Consume only the known stock-to-BBG changes, after checking their active rows."""
    verify(tables)
    for path, ids in SUBJECTS.items():
        if differences.get(path) != [row + ": to what" for row in ids]:
            raise ValueError(f"Unexpected change from stock for {path}")
    for path in SUBJECTS:
        del differences[path]
