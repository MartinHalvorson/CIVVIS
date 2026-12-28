#!/usr/bin/env python3
"""Resolve BBG Expanded identities and their distinctive content in a private host database."""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
from contextlib import closing
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_draft  # noqa: E402

OUTPUT = cpl_draft.CATALOG.with_name("expanded.json")

# English names, capital keys and the leader's distinguishing trait. A type
# without a corresponding row in the resolved database is never a substitute.
LEADERS = {
    "CVS_ANACAONA": ("Anacaona", "Yaguana", "YAGUANA", "CVS_ANACAONA_UA"),
    "JFD_OLYMPIAS": ("Olympias", "Aigai", "AIGAI", "JFD_CABEIRI_MYSTERIES"),
    "JFD_STANISLAW": ("Stanislaw II", "Warsaw", "WARSAW", "JFD_NATIONAL_EDUCATION"),
    "LIME_PHOE_AHIRAM": ("Ahiram", "Byblos", "BYBLOS", "LIME_PHOE_AHIRAM_MERCHANT_PRINCES"),
    "LIME_TEO_OWL": ("Spearthrower Owl", "Teotihuacan", "TEOTIHUACAN", "LIME_TEO_OWL_FIRE_IS_BORN"),
    "LIME_THULE_DAVE": ("Kiviuq", "Qilakitsoq", "LIME_THULE_DAVE_QILAKITSOQ", "LIME_THULE_DAVE_HEART_NOT_STONE"),
    "LL_TEKINICH_II": ("Te' K'inich II", "Oxhuitzá", "LIME_TE_KINICH_CARACOL", "LL_TEKINICH_II_WRATH_OF_VENUS"),
    "MER_MARIA_THERESA": ("Maria Theresa", "Vienna", "MER_AUSTRIA_1", "MER_THERESIAN_REFORM"),
    "MER_THEODORIC": ("Theodoric", "Ravenna", "RAVENNA", "MER_THEODORIC_GOTHORUM_ROMANORUMQUE"),
    "SUK_AL_HASAN": ("Al-Hasan ibn Sulaiman", "Kilwa Kisiwani", "SUK_SWAHILI_KILWA_KISIWANI", "SUK_HUSUNI_KUBWA"),
    "SUK_TRISONG_DETSEN": ("Trisong Detsen", "Lhasa", "SUK_TIBET_LHASA", "SUK_CAPTURE_OF_CHANGAN"),
    "SUK_VERCINGETORIX_DLC": ("Vercingetorix", "Bibracte", "BIBRACTE", "SUK_GALLIC_WAR"),
}
CIVS = {
    "CVS_TAINO": ("Taino", "CVS_TAINO_UA"),
    "LIME_TEOTIHUACAN": ("Teotihuacan", "LIME_TEO_MEN_BECOME_GODS"),
    "LIME_THULE": ("Thule", "LIME_THULE_HUNTING_BOWHEAD"),
    "MER_AUSTRIA": ("Austria", "MER_CROWNLANDS"),
    "MER_GOTHS": ("Goths", "MER_GOTHIC_MIGRATION"),
    "SUK_SWAHILI": ("Swahili", "SUK_CORAL_CONSTRUCTION"),
    "SUK_TIBET": ("Tibet", "SUK_DHARMA_KINGS"),
}


def project(db):
    cpl_draft.verify_roster(db)
    result = []
    for short, (name, capital, location, trait) in LEADERS.items():
        host = "LEADER_" + short
        key = cpl_draft.CIVILIZATIONS[host]
        rows = list(db.execute("""
            SELECT CapitalName FROM CivilizationLeaders JOIN LeaderTraits USING (LeaderType)
            WHERE LeaderType=? AND CivilizationType=? AND TraitType=?
        """, (host, key, "TRAIT_LEADER_" + trait)))
        if rows != [("LOC_CITY_NAME_" + location,)]:
            raise ValueError(f"unexpected capital or ability for {host}")
        code = key.removeprefix("CIVILIZATION_")
        civ, ability = CIVS.get(code, (code.title(), None))
        if ability and not db.execute("""
                SELECT 1 FROM CivilizationTraits WHERE CivilizationType=? AND TraitType=?
                """, (key, "TRAIT_CIVILIZATION_" + ability)).fetchone():
            raise ValueError(f"missing ability for {key}")
        result.append(dict(host=host, name=name, capital=capital, civ=civ, civilization=key,
                           leader_ability=trait.lower(), civilization_ability=ability.lower() if ability else None))
    if len({r["civ"] for r in result if r["civilization_ability"]}) != 7:
        raise ValueError("incomplete BBG Expanded roster")
    return result


def anacaona_policies_match(db):
    """Check the policy and dedication grants, including their leader gates."""
    leader = "REQSET_CVS_LEADER_IS_TAINO"
    batey = leader + "_AND_CITY_HAS_DISTRICT"
    civic = leader + "_AND_UNLOCKED_POLITICAL_PHILOSOPHY"
    checks = {("REQUIREMENT_PLAYER_LEADER_TYPE_MATCHES", "LeaderType", "LEADER_CVS_ANACAONA", 0)}
    for key, extra in (
        (leader, set()),
        (batey, {("REQUIREMENT_CITY_HAS_DISTRICT", "DistrictType", "DISTRICT_CVS_TAINO_UI", 0)}),
        (civic, {("REQUIREMENT_PLAYER_HAS_CIVIC", "CivicType", "CIVIC_POLITICAL_PHILOSOPHY", 0)}),
    ):
        rows = db.execute("""
            SELECT r.RequirementType,a.Name,a.Value,r.Inverse,s.RequirementSetType
            FROM RequirementSets s JOIN RequirementSetRequirements USING(RequirementSetId)
            JOIN Requirements r USING(RequirementId) LEFT JOIN RequirementArguments a USING(RequirementId)
            WHERE s.RequirementSetId=?
        """, (key,)).fetchall()
        if {tuple(r[:4]) for r in rows} != checks | extra or any(
                extra and r[4] != "REQUIREMENTSET_TEST_ALL" for r in rows):
            return False

    food = {
        "THEATER": ("FRESCOES", "LITERARY_TRADITION", "SYMPHONIES"),
        "CAMPUS": ("INSPIRATION", "NOBEL_PRIZE"),
        "INDUSTRIAL_ZONE": ("INVENTION", "NOBEL_PRIZE"),
        "COMMERCIAL_HUB": ("LAISSEZ_FAIRE", "TRAVELING_MERCHANTS"),
        "HARBOR": ("LAISSEZ_FAIRE", "NAVIGATION"),
        "ENCAMPMENT": ("MILITARY_ORGANIZATION", "STRATEGOS"),
        "HOLY_SITE": ("REVELATION",),
    }
    expected = {}
    for district, cards in food.items():
        host = "DISTRICT_" + district
        target = "BBG_DISTRICT_IS_" + host + "_REQSET"
        tests = db.execute("""
            SELECT RequirementType, Inverse, Name, Value FROM RequirementSetRequirements
            JOIN Requirements USING(RequirementId) LEFT JOIN RequirementArguments USING(RequirementId)
            WHERE RequirementSetId=?
        """, (target,))
        if list(map(tuple, tests)) != [("REQUIREMENT_DISTRICT_TYPE_MATCHES", 0, "DistrictType", host)]:
            return False
        buildings = db.execute("SELECT BuildingType FROM Buildings WHERE PrereqDistrict=?", (host,)).fetchall()
        for card in cards:
            policy = "POLICY_" + card
            prefix = "BBG_" + policy + "_FOOD_"
            expected[policy, prefix + host] = (
                "MODIFIER_PLAYER_DISTRICTS_ADJUST_YIELD_CHANGE", leader, target,
                {"Amount": "2", "YieldType": "YIELD_FOOD"})
            for (building,) in buildings:
                expected[policy, prefix + building] = (
                    "MODIFIER_PLAYER_CITIES_ADJUST_BUILDING_YIELD_CHANGE", leader, None,
                    {"Amount": "1", "YieldType": "YIELD_FOOD", "BuildingType": building})
    if len(expected) != 98:
        return False
    for (card,) in db.execute("SELECT PolicyType FROM Policies WHERE GovernmentSlotType='SLOT_DIPLOMATIC'"):
        expected[card, "LIME_LILI_" + card + "_AMENITIES"] = (
            "MODIFIER_PLAYER_CITIES_ADJUST_POLICY_AMENITY", None, batey, {"Amount": "1"})
    for slot, ages in {
        "ECONOMIC": ("SCIENTIFIC", "ECONOMIC", "AERONAUTICAL"),
        "DIPLOMATIC": ("CULTURAL", "EXPLORATION", "ESPIONAGE"),
        "WILDCARD": ("INFRASTRUCTURE", "INDUSTRIAL", "TOURISM"),
        "MILITARY": ("RELIGIOUS", "MILITARY", "AUTOMATON"),
    }.items():
        for age in ages:
            expected["COMMEMORATION_" + age, "BBG_MODIFIER_" + slot + "_POLICY_SLOT_ON_DEDICATION"] = (
                "MODIFIER_PLAYER_CULTURE_ADJUST_GOVERNMENT_SLOTS_MODIFIER", None, civic,
                {"Amount": "1", "GovernmentSlotType": "SLOT_" + slot})
    actual = {}
    for source, modifier, kind, owner, target, name, value in db.execute("""
            SELECT source,ModifierId,ModifierType,OwnerRequirementSetId,SubjectRequirementSetId,Name,Value
            FROM (
                SELECT PolicyType AS source, ModifierId FROM PolicyModifiers
                WHERE ModifierId GLOB 'BBG_POLICY_*_FOOD_*' OR ModifierId GLOB 'LIME_LILI_*_AMENITIES'
                UNION ALL
                SELECT CommemorationType,ModifierId FROM CommemorationModifiers
                WHERE ModifierId GLOB 'BBG_MODIFIER_*_POLICY_SLOT_ON_DEDICATION'
            ) JOIN Modifiers USING(ModifierId) JOIN ModifierArguments USING(ModifierId)
    """):
        actual.setdefault((source, modifier), (kind, owner, target, {}))[3][name] = value
    return actual == expected


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("--write", action="store_true", help="record the verified roster")
    args = parser.parse_args()
    with closing(sqlite3.connect(args.database.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
        result = project(db)
        if not anacaona_policies_match(db):
            parser.error("Anacaona policy or dedication grants differ from the accepted host")
    if args.write:
        OUTPUT.write_text(json.dumps(result, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
    if json.loads(OUTPUT.read_text(encoding="utf-8")) != result:
        parser.error("private roster differs from BBG Expanded")
    print(f"Validated {len(result)} BBG Expanded leaders and {len(CIVS)} additional civilizations")


if __name__ == "__main__":
    main()
