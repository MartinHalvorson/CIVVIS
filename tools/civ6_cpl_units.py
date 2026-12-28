#!/usr/bin/env python3
"""Check the CPL unit overlay against the resolved Expansion2 gameplay database."""

from __future__ import annotations

import argparse
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_expanded  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "mods/cpl-practice/units.json"

# These are all units attached through either LeaderTraits or CivilizationTraits
# of the twelve additional seats, including the five returning civilizations.
NAMES = {
    "CVS_TAINO_UU": "macana",
    "MACEDONIAN_HYPASPIST": "hypaspist",
    "JFD_UHLAN": "uhlan",
    "POLISH_HUSSAR": "winged_hussar",
    "PHOENICIA_BIREME": "bireme",
    "LIME_TEO_OWL_WARRIOR": "ehuatl_wearer",
    "LIME_THULE_DOGSLED": "dogsled_hunter",
    "MAYAN_HULCHE": "hulche",
    "MER_GRENZER": "grenzer",
    "GREAT_DIPLOMAT": "great_diplomat",
    "MER_MILITOND": "militond",
    "MER_GADRAUHT": "gadrauht",
    "SUK_JAHAZI": "jahazi",
    "SUK_TIBET_RTA_PA": "rta_pa",
    "GAUL_GAESATAE": "gaesatae",
}
LEADER_UNITS = {"uhlan": "LEADER_JFD_STANISLAW", "militond": "LEADER_MER_THEODORIC"}
BOATS = {"UNIT_DLV_COG": "cog", "UNIT_GALLEY": "galley", "UNIT_NORWEGIAN_LONGSHIP": "viking_longship"}
BUILDS = {"IMPROVEMENT_LIME_THULE_WBH": "hunters_house", "IMPROVEMENT_FISHING_BOATS": "fishing_boats"}


def owners(db):
    result = {}
    for leader in civ6_cpl_expanded.project(db):
        for kind, owner in (("Leader", leader["host"]), ("Civilization", leader["civilization"])):
            for unit, in db.execute(f"""
                    SELECT UnitType FROM Units JOIN {kind}Traits USING (TraitType)
                    WHERE {kind}Traits.{kind}Type=?
                    """, (owner,)):
                name = NAMES.get(unit.removeprefix("UNIT_"))
                if unit in result or not name or LEADER_UNITS.get(name) != (owner if kind == "Leader" else None):
                    raise ValueError(f"unexpected unit or ownership: {unit}, {owner}")
                result[unit] = leader["civ"]
    if set(result) != {"UNIT_" + host for host in NAMES}:
        raise ValueError("missing a distinctive BBG Expanded unit")
    return result


def abilities(db, unit):
    # Follow attached, active abilities only. Old modifiers left in the database
    # without an ability (e.g. ignore Hills on the Rta Pa) confer no effect.
    return dict(db.execute("""
        SELECT DISTINCT m.ModifierId, a.Value FROM TypeTags u
        JOIN TypeTags t USING (Tag) JOIN UnitAbilities b ON b.UnitAbilityType=t.Type
        JOIN UnitAbilityModifiers m USING (UnitAbilityType)
        JOIN ModifierArguments a USING (ModifierId)
        WHERE u.Type=? AND b.Inactive=0 AND a.Name IN
            ('Percent', 'Amount', 'Ignore', 'CanMove', 'PercentDefeatedStrength')
        """, (unit,)))


def jahazi_production(db):
    """All four naval cards cover the Swahili support vessel once in Expanded."""
    bonus = "POLICY_SUK_JAHAZI_PRODUCTION"
    cards = {row[0] for row in db.execute(
        "SELECT PolicyType FROM PolicyModifiers WHERE ModifierId=?", (bonus,),
    )}
    modifier = db.execute("""
        SELECT ModifierType, RunOnce, Permanent, OwnerRequirementSetId, SubjectRequirementSetId
        FROM Modifiers WHERE ModifierId=?
    """, (bonus,)).fetchone()
    args = dict(db.execute(
        "SELECT Name, Value FROM ModifierArguments WHERE ModifierId=?", (bonus,),
    ))
    return (cards == {"POLICY_MARITIME_INDUSTRIES", "BBG_POLICY_NAVAL_GUILDS",
                      "POLICY_PRESS_GANGS", "POLICY_INTERNATIONAL_WATERS"}
            and modifier is not None
            and tuple(modifier) == ("MODIFIER_PLAYER_UNITS_ADJUST_UNIT_PRODUCTION", 0, 0, None, None)
            and args == {"Amount": "100", "UnitType": "UNIT_SUK_JAHAZI"})


def project(db):
    def load(path):
        return json.loads((ROOT / path / "units.json").read_text(encoding="utf-8"))

    stock = load("data")
    bbg = load("mods/better-balanced-game")
    base = {name: row | bbg.get(name, {}) for name, row in stock.items()}
    if not jahazi_production(db):
        raise ValueError("Expanded Jahazi production differs from the four naval cards")
    links = owners(db)
    links.update(dict.fromkeys(BOATS))  # All three galley variants upgrade through the Cog.
    result = {}
    for unit, civ in links.items():
        cursor = db.execute("""
            SELECT u.*, x.ResourceCost, x.CanEarnExperience AS EarnsXp, x.CanFormMilitaryFormation,
                   r.ReplacesUnitType, v.UpgradeUnit FROM Units u
            LEFT JOIN Units_XP2 x USING (UnitType)
            LEFT JOIN UnitReplaces r ON r.CivUniqueUnitType=u.UnitType
            LEFT JOIN UnitUpgrades v ON v.Unit=u.UnitType
            WHERE u.UnitType=?
            """, (unit,))
        record, = cursor.fetchall()
        row = dict(zip((c[0] for c in cursor.description), record))
        name = BOATS.get(unit) or NAMES[unit.removeprefix("UNIT_")]
        spec = {"class": {"FORMATION_CLASS_CIVILIAN": "civilian", "FORMATION_CLASS_SUPPORT": "support"}
                .get(row["FormationClass"], "military"), "moves": row["BaseMoves"], "cost": row["Cost"]}
        if civ:
            spec["unique_to"] = civ
        for key, column in (("maintenance", "Maintenance"), ("strength", "Combat"),
                            ("ranged_strength", "RangedCombat"), ("range", "Range"),
                            ("charges", "BuildCharges"), ("resource_cost", "ResourceCost")):
            if row[column]:
                spec[key] = row[column]
        for key, column, prefix in (
                ("tech", "PrereqTech", "TECH_"), ("civic", "PrereqCivic", "CIVIC_"),
                ("obsolete_tech", "MandatoryObsoleteTech", "TECH_"),
                ("requires_resource", "StrategicResource", "RESOURCE_"),
                ("promotion_class", "PromotionClass", "PROMOTION_CLASS_"),
                ("replaces", "ReplacesUnitType", "UNIT_"), ("upgrade_to", "UpgradeUnit", "UNIT_")):
            if value := row[column]:
                spec[key] = BOATS.get(value, value.removeprefix(prefix).lower())
        for key, column in (("buildable", "CanTrain"), ("earns_xp", "EarnsXp"),
                            ("can_formations", "CanFormMilitaryFormation")):
            if row[column] == 0:
                spec[key] = False
        if row["ZoneOfControl"]:
            spec["zone_of_control"] = True
        if row["BaseSightRange"] != 2:
            spec["sight"] = row["BaseSightRange"]
        if row["Domain"] == "DOMAIN_SEA":
            spec["domain"] = "sea"
        builds = [BUILDS[t] for t, in db.execute("""
            SELECT ImprovementType FROM Improvement_ValidBuildUnits
            WHERE UnitType=? AND ConsumesCharge=1 AND ValidRepairOnly=0 ORDER BY 1
            """, (unit,))]
        if builds:
            spec["builds"] = builds
        mods = abilities(db, unit)
        if "IGNOREZOC_IGNORE_ZOC" in mods and row["Domain"] == "DOMAIN_LAND":
            spec["cavalry"] = True
        if "MOD_IGNORE_TERRAIN_COST" in mods:
            spec["ignores_terrain_movement_cost"] = True
        effects = {}
        if row["PrereqPopulation"] == 2:
            effects["needs_two_citizens"] = 1
        if mods.get("CORBACI_FREE_PROMOTION") == "-1":
            effects["free_promotion"] = 1
        if "JFD_UHLAN_FLANKING_BONUS" in mods:
            effects["flanking_multiplier"] = 1 + int(mods["JFD_UHLAN_FLANKING_BONUS"]) / 100
        if "SUK_RTA_PA_MOVE_AFTER_ATTACKING" in mods:
            effects["move_after_attack"] = int(mods["SUK_RTA_PA_MOVE_AFTER_ATTACKING"])
        if effects:
            spec["effects"] = effects
        # Keep inherited effects, e.g. Bireme trade protection. A returning
        # unit contributes only its differences from the BBG overlay.
        delta = {k: v for k, v in spec.items() if base.get(name, {}).get(k) != v}
        if delta:
            result[name] = delta
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    with closing(sqlite3.connect(args.database.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
        result = project(db)
    if args.write:
        OUTPUT.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    if result != json.loads(OUTPUT.read_text(encoding="utf-8")):
        parser.error("CPL units differ from the accepted host")
    print(f"Verified {len(NAMES)} distinctive units and the Cog upgrade path")


if __name__ == "__main__":
    main()
