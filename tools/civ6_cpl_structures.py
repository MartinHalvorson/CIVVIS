#!/usr/bin/env python3
"""Verify or refresh the BBG Expanded structure overlay from a resolved lab database."""

from __future__ import annotations

import argparse
import json
import sqlite3
from contextlib import closing
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MOD = ROOT / "mods/cpl-practice"

# Stable simulator keys. Ownership and membership are checked through TraitType,
# including the two leader traits, independently of the English localization.
KEYS = {
    "IMPROVEMENT_LIME_THULE_WBH": "hunters_house",
    "IMPROVEMENT_CVS_ANACAONA_UI": "conuco",
    "DISTRICT_CVS_TAINO_UI": "taino_batey",
    "DISTRICT_SUK_DZONG": "dzong",
    "DISTRICT_LIME_TEO_TOLLAN": "pochteca_enclave",
    "BUILDING_MER_COFFEE_HOUSE": "coffee_house",
    "BUILDING_MER_HLAIW": "hlaiw",
    "BUILDING_SUK_PILLAR_TOMB": "pillar_tomb",
    "LEADER_BUILDING_LIME_PHOE_AHIRAM_TOMB": "royal_tomb",
}


def read(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def key(host):
    return host.split("_", 1)[1].lower()


def project(db):
    import civ6_cpl_expanded

    roster = civ6_cpl_expanded.project(db)
    owners = {seat["host"]: seat["civ"] for seat in roster}
    owners.update({seat["civilization"]: seat["civ"] for seat in roster if seat["civilization_ability"]})
    db.row_factory = sqlite3.Row
    found = {}
    result = {}
    for kind in ("Building", "District", "Improvement"):
        result[kind.lower() + "s"] = specs = {}
        rows = db.execute(f"""
            SELECT * FROM {kind}s JOIN (
                SELECT TraitType, CivilizationType AS OwnerKey FROM CivilizationTraits
                UNION SELECT TraitType, LeaderType AS OwnerKey FROM LeaderTraits
            ) USING (TraitType)
        """)
        for row in rows:
            if row["OwnerKey"] not in owners:
                continue
            host = row[kind + "Type"]
            if host not in KEYS or host in found:
                raise ValueError(f"unexpected or ambiguous {host}")
            found[host] = row["OwnerKey"]
            specs[KEYS[host]] = structure(db, kind, host, row, owners[row["OwnerKey"]])
    if found.keys() != KEYS.keys():
        raise ValueError(f"missing {KEYS.keys() - found.keys()}")
    if (found["LEADER_BUILDING_LIME_PHOE_AHIRAM_TOMB"] != "LEADER_LIME_PHOE_AHIRAM"
            or found["IMPROVEMENT_CVS_ANACAONA_UI"] != "LEADER_CVS_ANACAONA"):
        raise ValueError("unexpected leader unlock")
    result["districts"].update(wonder_adjacencies(db))
    return result


def wonder_adjacencies(db):
    """The extra natural wonders also affect ordinary districts on the Premier board."""
    import civ6_cpl_wonders as wonders
    import civ6_fidelity as fidelity

    added = {k for k, spec in read(MOD / "features.json").items() if spec.get("natural_wonder")}
    result = {}
    for row in db.execute("""
            SELECT d.DistrictType, y.* FROM District_Adjacencies d
            JOIN Adjacency_YieldChanges y ON y.ID=d.YieldChangeId
            JOIN Features f ON f.FeatureType=y.AdjacentFeature
            WHERE f.NaturalWonder AND y.YieldType GLOB 'YIELD_*'
            """):
        feature = wonders.name(row["AdjacentFeature"])
        if feature not in added:
            continue
        if (any(row[k] for k in ("PrereqTech", "PrereqCivic", "ObsoleteTech", "ObsoleteCivic"))
                or db.execute("SELECT 1 FROM ExcludedAdjacencies WHERE YieldChangeId=?", (row["ID"],)).fetchone()):
            raise ValueError(f"conditional wonder adjacency {row['ID']}")
        district = fidelity.slug(row["DistrictType"], "DISTRICT_")
        adjacent = result.setdefault(district, {"adjacency": {}})["adjacency"]
        amounts = adjacent.setdefault(feature, {})
        kind = key(row["YieldType"])
        if kind in amounts:
            raise ValueError(f"repeated wonder adjacency {row['ID']}")
        amounts[kind] = row["YieldChange"] / row["TilesRequired"]
    return result


def structure(db, kind, host, row, owner):
    def records(fields, table):
        return db.execute(f"SELECT {fields} FROM {kind}_{table} WHERE {kind}Type=?", (host,))

    def yields(table):
        return {key(y): n for y, n in records("YieldType,YieldChange", table) if n}

    spec = {"unique_to": owner}
    for column, name in (("PrereqTech", "tech"), ("PrereqCivic", "civic"), ("PrereqDistrict", "district"),
                         ("PlunderType", "plunder_type")):
        if column in row.keys() and row[column]:
            spec[name] = key(row[column])
    for column, name in (("Cost", "cost"), ("Maintenance", "maintenance"), ("Appeal", "appeal"),
                         ("Entertainment", "amenity"), ("CitizenSlots", "citizen_slots"),
                         ("RegionalRange", "regional_range"), ("PlunderAmount", "plunder_amount")):
        if column in row.keys() and row[column]:
            spec[name] = row[column]
    if kind == "Improvement":
        spec["yields"] = yields("YieldChanges")
        ground = {key(t) for t, in records("TerrainType", "ValidTerrains")}
        flats = {name for name in ground if not name.endswith("_hills")}
        if ground != flats | {name + "_hills" for name in flats}:
            raise ValueError(f"unexpected hills for {host}")
        spec["terrain"] = sorted("grassland" if t == "grass" else t for t in flats)
        features = [key(f) for f, in records("FeatureType", "ValidFeatures")]
        if features:
            spec["feature"] = features
        if row["Housing"]:
            spec["housing"] = row["Housing"] / row["TilesRequired"]
        spec["same_adjacent_valid"] = bool(row["SameAdjacentValid"])
        if row["RequiresAdjacentBonusOrLuxury"]:
            spec["requires_adjacent_resource_classes"] = ["bonus", "luxury"]
        (source, tech, factor), = records("TourismSource,PrereqTech,ScalingFactor", "Tourism")
        if (tech, factor) != ("TECH_FLIGHT", 100):
            raise ValueError(f"unexpected tourism for {host}")
        if source == "TOURISMSOURCE_FAITH":
            spec["effects"] = {"faith_tourism_after_flight": 1}
        elif source != "TOURISMSOURCE_CULTURE":
            raise ValueError(source)
        return spec

    (replacement,), = db.execute(f"""
        SELECT Replaces{kind}Type FROM {kind}Replaces WHERE CivUnique{kind}Type=?
    """, (host,))
    spec["replaces"] = key(replacement)
    points = {k.removeprefix("GREAT_PERSON_CLASS_").lower(): n
              for k, n in records("GreatPersonClassType,PointsPerTurn", "GreatPersonPoints")}
    if points:
        spec["great_person_points"] = points
    if kind == "Building":
        spec["yields"] = yields("YieldChanges")
        requires = [key(b) for b, in db.execute("SELECT PrereqBuilding FROM BuildingPrereqs WHERE Building=?", (host,))]
        if requires:
            spec["requires"] = requires
        for slot, slots in records("GreatWorkSlotType,NumSlots", "GreatWorks"):
            if slot != "GREATWORKSLOT_PALACE":
                raise ValueError(slot)
            spec["great_work_slots"] = {"any": slots}
        if spec["replaces"] == "monument":
            spec["effects"] = read(ROOT / "data/buildings.json")["monument"]["effects"]
    else:
        if not row["RequiresPopulation"]:
            spec["specialty"] = False
        if row["MaxPerPlayer"] > 0:
            spec["max_per_empire"] = int(row["MaxPerPlayer"])
        if citizens := yields("CitizenYieldChanges"):
            spec["citizen_yields"] = citizens
        districts = read(ROOT / "data/districts.json")
        if spec["replaces"] == "diplomatic_quarter":
            spec["effects"] = districts["diplomatic_quarter"]["effects"]
        else:
            spec["adjacency"] = adjacency(db, host)
            if spec["replaces"] == "entertainment_complex":
                spec["excludes"] = districts["entertainment_complex"]["excludes"]
                spec["adjacency_to_originals"] = True
    return spec


def adjacency(db, host):
    """Only rows attached to this district, excluding artificial placement preferences."""
    result = {}
    for row in db.execute("""
            SELECT c.* FROM District_Adjacencies a JOIN Adjacency_YieldChanges c ON c.ID=a.YieldChangeId
            WHERE a.DistrictType=? AND c.ID NOT LIKE 'Rh_%'
            """, (host,)):
        if row["OtherDistrictAdjacent"]:
            source = "district"
        elif row["AdjacentNaturalWonder"]:
            source = "natural_wonder"
        elif (row["AdjacentTerrain"] or "").endswith("_MOUNTAIN"):
            source = "mountain"
        elif other := row["AdjacentDistrict"] or row["AdjacentFeature"]:
            source = "government_plaza" if other == "DISTRICT_GOVERNMENT" else key(other)
        else:
            raise ValueError(f"unsupported adjacency {row['ID']}")
        amount = row["YieldChange"] / row["TilesRequired"]
        if result.setdefault(source, {}).setdefault(key(row["YieldType"]), amount) != amount:
            raise ValueError(f"conflicting adjacency for {source}")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    with closing(sqlite3.connect(args.database.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
        result = project(db)
    for group, specs in result.items():
        path = MOD / f"{group}.json"
        # The luxury resources also extend three existing improvements.
        current = read(path) if path.exists() else {}
        if group == "improvements":
            specs = {n: s for n, s in current.items() if "resources" in s} | specs
        if args.write:
            path.write_text(json.dumps(specs, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        elif current != specs:
            parser.error(f"private {group} differ from BBG Expanded")
    print(f"Verified {len(KEYS)} BBG Expanded structures")


if __name__ == "__main__":
    main()
