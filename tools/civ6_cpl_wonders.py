#!/usr/bin/env python3
"""Check the CPL practice natural wonder overlay against a resolved Firaxis game.

Run on the private host after the pinned mods and Gathering Storm have loaded.
Only gameplay numbers and identifiers are projected. See docs/CPL_WONDERS.md.
"""

from __future__ import annotations

import argparse
import json
import sqlite3
import sys
from contextlib import closing
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_bbg_overlay import overlay_of  # noqa: E402
from civ6_fidelity import FEATURE_ALIASES, TERRAIN_ALIASES  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "mods/cpl-practice/features.json"
EXCLUDED = {"matterhorn", "bermuda_triangle", "namib_sand_sea"}
ALIASES = dict(FEATURE_ALIASES, namib="namib_sand_sea")
SHAPES = {1: "single", 2: "adjacent", 3: "triangle", 4: "diamond"}
SPECIAL = {"PLACEMENT_ZHANGYE_DANXIA": "straight", "PLACEMENT_RORAIMA": "roraima",
           "PLACEMENT_CLIFFS_DOVER": "shore", "PLACEMENT_GIANTS_CAUSEWAY": "causeway",
           "PLACEMENT_YOSEMITE": "east_west", "PLACEMENT_TORRES_DEL_PAINE": "east_west",
           "PLACEMENT_PIOPIOTAHI": "coastal_triangle", "PLACEMENT_PAITITI": "pointing_up",
           "PLACEMENT_GIBRALTAR": "single", "PLACEMENT_MOSI_OA_TUNYA": "single"}


def name(feature: str) -> str:
    key = feature.removeprefix("FEATURE_").lower()
    return ALIASES.get(key, key)


def biome(terrain: str) -> str:
    key = terrain.removeprefix("TERRAIN_").lower().removesuffix("_hills").removesuffix("_mountain")
    return TERRAIN_ALIASES.get(key, key)


def exact(terrain: str) -> str:
    suffix = "_mountain" if terrain.endswith("_MOUNTAIN") else "_hills" if terrain.endswith("_HILLS") else ""
    return biome(terrain) + suffix


def placement(row, column):
    terrain = column("Feature_ValidTerrains", "TerrainType")
    flat = {biome(t) for t in terrain if not t.endswith(("_HILLS", "_MOUNTAIN"))}
    hills = {biome(t) for t in terrain if t.endswith("_HILLS")}
    mountain = {biome(t) for t in terrain if t.endswith("_MOUNTAIN")}
    if not terrain or (flat and hills and flat != hills):
        raise ValueError(f"unsupported terrain for {row['FeatureType']}")
    shape = SPECIAL[row["CustomPlacement"]] if row["CustomPlacement"] else SHAPES[row["Tiles"]]
    ground = flat | hills | ({"mountain"} if mountain else set())
    site = dict(terrain=sorted(ground), shape=shape, tiles=row["Tiles"])
    if mountain:
        site["mountain_terrain"] = sorted(mountain)
    if bool(flat) != bool(hills) and not ground.intersection({"coast", "ocean"}):
        site["hills"] = bool(hills)
    near = column("Feature_AdjacentTerrains", "TerrainType")
    if near:
        if any(t.endswith("_MOUNTAIN") for t in near):
            raise ValueError("new adjacent mountain requirement")
        land = {biome(t) for t in near if not t.endswith("_HILLS")} - {"coast", "ocean"}
        if land != {biome(t) for t in near if t.endswith("_HILLS")}:
            raise ValueError("new adjacent elevation requirement")
        site["adjacent_terrain"] = sorted({biome(t) for t in near})
    # Collapse an elevation test to a biome only when every height of
    # that biome is forbidden. The common map generator can use a bit mask.
    blocked = {exact(t) for t in column("Feature_NotAdjacentTerrains", "TerrainType")}
    whole = {"coast"} if row["NoCoast"] else set()
    land = {"grassland", "plains", "snow", "tundra", "desert"}
    groups = {kind: {kind, kind + "_hills"} for kind in land}
    groups["mountain"] = {kind + "_mountain" for kind in land}
    groups["coast"] = {"coast"}
    for key, heights in groups.items():
        if heights <= blocked:
            whole.add(key)
            blocked -= heights
    if whole:
        site["not_adjacent_terrain"] = sorted(whole)
    if blocked:
        site["not_adjacent_types"] = sorted(blocked)
    for table, key, field in (("Feature_AdjacentFeatures", "FeatureTypeAdjacent", "adjacent_feature"),
                              ("Feature_NotNearFeatures", "FeatureTypeAvoid", "avoid_feature")):
        codes = column(table, key)
        if codes:
            site[field] = sorted(name(c) for c in codes)
    if row["MaxDistanceLand"] or row["MinDistanceLand"]:
        site["land_distance"] = [row["MinDistanceLand"], row["MaxDistanceLand"]]
    for source, target in (("NoAdjacentFeatures", "no_adjacent_features"), ("NoRiver", "no_river"),
                           ("RequiresRiver", "requires_river"), ("Coast", "requires_coast")):
        if row[source]:
            site[target] = True
    if shape == "causeway":
        # The generator grows the water end from a flat headland.
        site["terrain"].remove("coast")
        site.update(hills=False, water_tiles=1, adjacent_terrain=["coast"])
    if site.get("requires_coast") and site.get("adjacent_terrain", ["coast"]) == ["coast"]:
        site["adjacent_terrain"] = ["coast"]
        del site["requires_coast"]
    return site


def inherited():
    """Apply BBG to the stock wonders. Leave effects outside the projection alone."""
    base = json.loads((ROOT / "data/features.json").read_text())
    frozen = {"contextual_modifiers", "effects"}
    original = {k: {key: v for key, v in row.items() if key not in frozen}
                for k, row in base.items() if row.get("natural_wonder")}

    def merge(data, part):
        for key, value in part.items():
            if value is None:
                data.pop(key, None)
            elif isinstance(value, dict):
                merge(data.setdefault(key, {}), value)
            else:
                data[key] = value

    changes = json.loads((ROOT / "mods/better-balanced-game/features.json").read_text())
    merge(original, {key: row for key, row in changes.items() if key in original})
    for spec in original.values():
        site = spec["placement"]
        site.setdefault("shape", "single")
        for key, values in site.items():
            if isinstance(values, list) and key != "land_distance":
                values.sort()
    return original


def load(database: Path) -> dict:
    if not database.is_file():
        raise ValueError("missing gameplay database")
    with closing(sqlite3.connect(database.resolve().as_uri() + "?mode=ro", uri=True)) as db:
        db.row_factory = sqlite3.Row
        rows = list(db.execute("SELECT * FROM Features WHERE NaturalWonder=1 ORDER BY FeatureType"))
        originals = stock()
        pool = {name(r["FeatureType"]) for r in rows}
        if (len(rows) != 54 or len(pool) != len(rows) or len(pool - EXCLUDED) != 51
                or not originals <= pool or len(pool - originals) != 20):
            raise ValueError("natural wonder roster changed, check the pinned game and exclusions")
        resolved = {name(r["FeatureType"]): project(db, r) for r in rows}
        return overlay_of(inherited(), resolved)


def stock() -> set[str]:
    data = json.loads((ROOT / "data/features.json").read_text())
    return {key for key, value in data.items() if value.get("natural_wonder")}


def project(db, row):
    feature = row["FeatureType"]

    def column(table, key):
        return {item[0] for item in db.execute(f"SELECT {key} FROM {table} WHERE FeatureType=?", (feature,))}

    spec = {"natural_wonder": True, "placement": placement(row, column)}
    for table, target in (("Feature_YieldChanges", "yields"), ("Feature_AdjacentYields", "adjacent_yields")):
        changes = db.execute(f"SELECT YieldType, YieldChange FROM {table} WHERE FeatureType=?", (feature,))
        values = {code.removeprefix("YIELD_").lower(): amount for code, amount in changes if amount}
        if values:
            spec[target] = values
    for field, target in (("MovementChange", "move_cost"), ("Appeal", "appeal"),
                          ("DefenseModifier", "defense"), ("SightThroughModifier", "sight_through")):
        if row[field]:
            spec[target] = row[field]
    for field, target in (("Impassable", "impassable"), ("AddsFreshWater", "fresh_water"),
                          ("Lake", "lake"), ("DoubleAdjacentTerrainYield", "doubles_adjacent_ground")):
        if row[field]:
            spec[target] = True
    if 1 in column("Features_XP2", "Volcano"):
        spec["volcano"] = True
    return spec


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path, help="DebugGameplay.sqlite from a verified private game")
    parser.add_argument("--write", action="store_true", help="replace only the CPL features overlay")
    args = parser.parse_args()
    try:
        overlay = load(args.database)
        if args.write:
            OUTPUT.parent.mkdir(exist_ok=True)
            OUTPUT.write_text(json.dumps(overlay, indent=2, sort_keys=True) + "\n")
        if json.loads(OUTPUT.read_text()) != overlay:
            parser.error("CPL natural wonder data differs from the game")
    except (OSError, ValueError, KeyError, sqlite3.Error) as error:
        parser.error(str(error))
    extra = overlay.keys() - stock()
    print(f"{len(stock())} stock and {len(extra)} added wonders, {len((stock() | extra) - EXCLUDED)} eligible")


if __name__ == "__main__":
    main()
