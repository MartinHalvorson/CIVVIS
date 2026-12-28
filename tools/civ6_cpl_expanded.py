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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("--write", action="store_true", help="record the verified roster")
    args = parser.parse_args()
    with closing(sqlite3.connect(args.database.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
        result = project(db)
    if args.write:
        OUTPUT.write_text(json.dumps(result, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
    if json.loads(OUTPUT.read_text(encoding="utf-8")) != result:
        parser.error("private roster differs from BBG Expanded")
    print(f"Validated {len(result)} BBG Expanded leaders and {len(CIVS)} additional civilizations")


if __name__ == "__main__":
    main()
