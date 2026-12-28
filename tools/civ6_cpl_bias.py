#!/usr/bin/env python3
"""Rebuild simulator start preferences from a resolved Premier game database."""

from __future__ import annotations

import argparse
import collections
import json
import sqlite3
import sys
from contextlib import closing
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_expanded as expanded  # noqa: E402
from civ6_bbg_overlay import overlay_of  # noqa: E402
from civ6_control import cpl_draft  # noqa: E402
from civ6_fidelity import FEATURE_ALIASES, TERRAIN_ALIASES  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = ROOT / "mods/cpl-practice/civs.json"
ALIASES = {"Babylon": "BABYLON_STK", "Ottomans": "OTTOMAN"}
CUSTOM = {"continent_split", "i_am_salty", "hydrophobic", "king_of_the_north", "mountain_lover"}


def civs():
    roster = json.loads((ROOT / "data/leader_roster.json").read_text())["leaders"]
    return {row["civ"]: "CIVILIZATION_" + ALIASES.get(row["civ"], row["civ"].upper().replace(" ", "_"))
            for row in roster if row["pool"] == "civ6"}


def feature(name):
    key = name.removeprefix("FEATURE_").lower()
    return FEATURE_ALIASES.get(key, key)


def terrain(name, tier):
    base = name.removeprefix("TERRAIN_").lower()
    if base.endswith("_mountain"):
        return dict(terrain="mountain", tier=tier)
    if base in ("coast", "ocean"):
        return dict(terrain=base, tier=tier)
    climate = base.removesuffix("_hills")
    return dict(terrain=TERRAIN_ALIASES.get(climate, climate), hills=base.endswith("_hills"), tier=tier)


def bias(db, key):
    def rows(table, fields):
        return sorted(db.execute(f"SELECT {fields} FROM {table} WHERE CivilizationType=?", (key,)))

    out = {}
    ground = [terrain(name, tier) for tier, name in rows("StartBiasTerrains", "Tier, TerrainType")]
    if ground:
        out["terrain"] = ground
    more = collections.defaultdict(dict)
    for category, table, field in (("feature", "StartBiasFeatures", "FeatureType"),
                                   ("resource", "StartBiasResources", "ResourceType")):
        groups = collections.defaultdict(list)
        for tier, value in rows(table, "Tier, " + field):
            groups[tier].append(feature(value) if category == "feature" else value.removeprefix("RESOURCE_").lower())
        for tier, names in groups.items():
            if category in out:
                more[tier][category] = names
            else:
                out[category] = names
                out[category + "_tier"] = tier
    for tier, name, kind, resource, extra in rows("StartBiasNegatives",
                                                  "Tier, FeatureType, TerrainType, ResourceType, Extra"):
        if not name or kind or resource or extra:
            raise ValueError(f"unsupported negative placement row for {key}")
        more[tier].setdefault("avoid_feature", []).append(feature(name))
    if more:
        out["additional"] = [dict(tier=tier, **group) for tier, group in sorted(more.items())]
    river = rows("StartBiasRivers", "Tier")
    if river:
        [(out["river_tier"],)] = river
    special = rows("StartBiasCustom", "CustomPlacement")
    if special:
        [(kind,)] = special
        value = kind.removeprefix("CUSTOM_").lower()
        if value not in CUSTOM:
            raise ValueError(f"unsupported custom placement for {key}")
        out["placement"] = value
    return out


def project(db):
    cpl_draft.verify_roster(db)
    original = json.loads((ROOT / "data/civs.json").read_text())
    bbg = json.loads((ROOT / "mods/better-balanced-game/civs.json").read_text())
    result = {}
    for civ, key in sorted(civs().items()):
        if set(bbg.get(civ, {})).intersection({"start_bias", "starts_at_sea"}):
            raise ValueError(f"BBG now supplies placement rules for {civ}, update the inherited projection")
        rows = list(db.execute("""
            SELECT l.LeaderType, COALESCE(x.OceanStart,0)
            FROM CivilizationLeaders l JOIN Civilizations c USING (CivilizationType)
            LEFT JOIN Leaders_XP2 x USING (LeaderType)
            WHERE l.CivilizationType=? AND c.StartingCivilizationLevelType='CIVILIZATION_LEVEL_FULL_CIV'
        """, (key,)))
        ocean = {value for name, value in rows if name in cpl_draft.LEADERS}
        if len(ocean) != 1 or not ocean <= {0, 1}:
            raise ValueError(f"missing or inconsistent playable ocean starts for {civ}")
        base = {k: v for k, v in original[civ].items() if k in ("start_bias", "starts_at_sea")}
        resolved = {}
        if next(iter(ocean)):
            resolved["starts_at_sea"] = True
        if preferences := bias(db, key):
            resolved["start_bias"] = preferences
        if changes := overlay_of(base, resolved):
            result[civ] = changes
    # BBG Expanded has seven additional civilizations. Three names also
    # occur in the neutral historical roster. Never inherit those effects.
    for row in expanded.project(db):
        if not row["civilization_ability"]:
            continue
        civ = row["civ"]
        if civ in bbg or civ in result:
            raise ValueError(f"overlapping Expanded identity for {civ}")
        resolved = {"leader": row["name"], "ability": row["civilization_ability"]}
        if preferences := bias(db, row["civilization"]):
            resolved["start_bias"] = preferences
        result[civ] = overlay_of(original.get(civ, {}), resolved)
    return result


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("database", type=Path)
    ap.add_argument("--write", action="store_true", help="replace the start preference overlay after review")
    args = ap.parse_args()
    with closing(sqlite3.connect(args.database.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
        result = project(db)
    if args.write:
        OUTPUT.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    if result != json.loads(OUTPUT.read_text()):
        ap.error("resolved starts differ from the practice overlay")
    print(f"Checked {len(civs())} standard and {len(expanded.CIVS)} additional civilizations")


if __name__ == "__main__":
    main()
