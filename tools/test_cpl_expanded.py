"""Check the practice overlay offline and, when available, against a lab game's resolved data."""

from __future__ import annotations

import json
import os
from pathlib import Path
import sqlite3
import unittest

ROOT = Path(__file__).resolve().parents[1]
MOD = ROOT / "mods/cpl-practice"
DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


def read(folder: Path, name: str) -> dict:
    return json.loads((folder / f"{name}.json").read_text())


def resolved_resources(db: sqlite3.Connection) -> dict:
    """Only the six additional luxury items. No graphics, text or private game state."""
    result = {}
    for key, frequency, sea, beside_land, amenities in db.execute("""
            SELECT ResourceType, Frequency, SeaFrequency, AdjacentToLand, Happiness FROM Resources
            WHERE (ResourceType GLOB 'RESOURCE_P0K_*' OR ResourceType='RESOURCE_CVS_POMEGRANATES')
                AND ResourceClassType='RESOURCECLASS_LUXURY'
        """):
        if amenities != 4:
            raise ValueError(f"{key} does not use the four-amenity luxury rule")

        def records(query):
            return db.execute(query + " WHERE ResourceType=? ORDER BY 1", (key,)).fetchall()

        ground = [name.removeprefix("TERRAIN_").lower().replace("grass", "grassland")
                  for name, in records("SELECT TerrainType FROM Resource_ValidTerrains")]
        flat = [name for name in ground if not name.endswith("_hills")]
        hills = [name.removesuffix("_hills") for name in ground if name.endswith("_hills")]
        features = [name.removeprefix("FEATURE_").lower() for name, in records(
            "SELECT FeatureType FROM Resource_ValidFeatures")]
        jobs = [job for job, in records("SELECT ImprovementType FROM Improvement_ValidResources")]
        if key == "RESOURCE_P0K_PENGUINS":
            if jobs != ["IMPROVEMENT_CAMP", "IMPROVEMENT_FISHING_BOATS"] or (sea, beside_land) != (1, 1):
                raise ValueError("expected both land and coastal Penguins")
        elif len(jobs) != 1 or sea or beside_land:
            raise ValueError(f"unexpected placement for {key}")
        row = {
            "class": "luxury", "frequency": frequency, "terrain": flat,
            "improvement": jobs[0].removeprefix("IMPROVEMENT_").lower(),
            "yields": {kind.removeprefix("YIELD_").lower(): value for kind, value in records(
                "SELECT YieldType, YieldChange FROM Resource_YieldChanges")},
        }
        if sea:
            row["sea_frequency"] = sea
        if hills != flat:
            row["hill_terrain"] = hills
        if features:
            row["feature"] = [name.replace("floodplains_grassland", "grassland_floodplains")
                              .replace("floodplains_plains", "plains_floodplains") for name in features]
        result[key.removeprefix("RESOURCE_").lower()] = row
    return result


class Expanded(unittest.TestCase):
    def test_only_the_six_expanded_luxuries_and_their_improvements_are_added(self):
        added = read(MOD, "resources")
        self.assertEqual(added["p0k_papyrus"]["yields"], {"science": 1, "production": 1})
        self.assertEqual(set(added), {"p0k_plums", "p0k_penguins", "p0k_maple", "p0k_papyrus", "p0k_opal",
                                      "cvs_pomegranates"})
        self.assertTrue(set(added).isdisjoint(read(ROOT / "data", "resources")))
        self.assertTrue(set(added).isdisjoint(read(ROOT / "mods/better-balanced-game", "resources")))
        base = read(ROOT / "data", "improvements")
        bbg = read(ROOT / "mods/better-balanced-game", "improvements")
        associations = {key: row for key, row in read(MOD, "improvements").items() if "resources" in row}
        self.assertEqual(set(associations), {spec["improvement"] for spec in added.values()} | {"fishing_boats"})
        for name, spec in associations.items():
            existing = bbg.get(name, {}).get("resources", base[name]["resources"])
            extra = sorted(key for key, row in added.items() if row["improvement"] == name)
            if name == "fishing_boats":
                extra.append("p0k_penguins")
            self.assertEqual(spec, {"resources": existing + extra})

    @unittest.skipUnless(DATABASE, "needs a CPL lab game's DebugGameplay.sqlite")
    def test_matches_the_active_gameplay_database(self):
        db = sqlite3.connect(Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1", uri=True)
        self.addCleanup(db.close)
        self.assertEqual(resolved_resources(db), read(MOD, "resources"))


if __name__ == "__main__":
    unittest.main()
