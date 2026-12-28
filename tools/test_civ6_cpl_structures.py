"""The nine CPL structures, including checks against an optional resolved gameplay DB."""

import os
import sqlite3
import sys
import unittest
from contextlib import closing
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_structures as structures  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")


def overlay(table):
    specs = structures.read(structures.MOD / f"{table}.json")
    return {k: v for k, v in specs.items() if table != "improvements" or "resources" not in v}


class Structures(unittest.TestCase):
    def test_inventory_and_replacement_targets(self):
        added = set()
        for table in ("buildings", "districts", "improvements"):
            stock = structures.read(structures.ROOT / f"data/{table}.json")
            bbg = structures.read(structures.ROOT / f"mods/better-balanced-game/{table}.json")
            for name, row in overlay(table).items():
                if table == "districts" and set(row) == {"adjacency"}:
                    self.assertIn(name, stock)
                    continue
                self.assertNotIn(name, added | set(stock) | set(bbg))
                added.add(name)
                if table != "improvements":
                    self.assertIn(row["replaces"], stock)
        self.assertEqual(added, set(structures.KEYS.values()))
        self.assertEqual(len(added), 9)
        self.assertEqual(overlay("buildings")["royal_tomb"]["unique_to"], "Phoenicia")
        self.assertEqual(overlay("buildings")["coffee_house"]["great_work_slots"], {"any": 3})
        self.assertFalse(overlay("districts")["pochteca_enclave"]["specialty"])
        for spec in overlay("improvements").values():
            self.assertFalse(spec["same_adjacent_valid"])
            self.assertEqual(spec["requires_adjacent_resource_classes"], ["bonus", "luxury"])

    def test_extra_natural_wonders_pay_only_the_listed_districts(self):
        districts = overlay("districts")
        mountains = ("cerro_de_potosi", "gibraltar", "grand_mesa", "kailash", "krakatoa", "sinai", "sri_pada")
        short = {k: row["adjacency"] for k, row in districts.items() if set(row) == {"adjacency"}}
        self.assertEqual(short, {
            "campus": {**{k: {"science": 1} for k in mountains},
                       "bioluminescent_bay": {"science": 2}, "old_faithful": {"science": 2}},
            "commercial_hub": {"salar_de_uyuni": {"gold": 2}},
        })

    @unittest.skipUnless(DATABASE, "needs the CPL lab gameplay database")
    def test_bbg_adjacency_matches_the_attached_rows_in_the_resolved_game(self):
        import civ6_fidelity as fidelity

        rows = structures.read(structures.ROOT / "mods/better-balanced-game/districts.json")
        stock = structures.read(structures.ROOT / "data/features.json")
        def listed(key):
            return key in ("nubian_pyramid", "oasis") or stock.get(key, {}).get("natural_wonder")

        projected = {(district, source, kind): amount
                     for district, spec in rows.items() for source, yields in spec.get("adjacency", {}).items()
                     if listed(source) for kind, amount in yields.items()}
        expected = {}
        with closing(sqlite3.connect(Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
            for district, feature, improvement, kind, amount, count, excluded in db.execute("""
                    SELECT d.DistrictType, y.AdjacentFeature, y.AdjacentImprovement, y.YieldType,
                           y.YieldChange, y.TilesRequired, e.TraitType
                    FROM District_Adjacencies d JOIN Adjacency_YieldChanges y ON d.YieldChangeId=y.ID
                    LEFT JOIN ExcludedAdjacencies e ON d.YieldChangeId=e.YieldChangeId
                    WHERE y.YieldType GLOB 'YIELD_*'
                      AND (y.AdjacentFeature IS NOT NULL OR y.AdjacentImprovement='IMPROVEMENT_PYRAMID')
                    """):
                source = fidelity.adjacency_source({"AdjacentFeature": feature, "AdjacentImprovement": improvement})
                # The Reef and Pamukkale already have stock adjacency.
                if not listed(source) or source in ("great_barrier_reef", "pamukkale"):
                    continue
                self.assertIsNone(excluded)
                name = fidelity.slug(district, "DISTRICT_")
                expected[name, source, structures.key(kind)] = amount / count
        self.assertEqual(len(expected), 16)
        self.assertEqual(projected, expected)

    @unittest.skipUnless(DATABASE, "needs the CPL lab gameplay database")
    def test_resolved_rows(self):
        with closing(sqlite3.connect(Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
            for group, specs in structures.project(db).items():
                self.assertEqual(overlay(group), specs)

    @unittest.skipUnless(DATABASE, "needs the CPL lab gameplay database")
    def test_attached_modifiers_and_progression(self):
        db = sqlite3.connect(Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1", uri=True)
        self.addCleanup(db.close)

        def amounts(table, host, prefix):
            return dict(db.execute(f"""
                SELECT ModifierId, CAST(Value AS REAL) FROM {table}Modifiers JOIN ModifierArguments USING(ModifierId)
                WHERE {table}Type=? AND Name='Amount' AND ModifierId LIKE ?
            """, (host, prefix + "%")))

        self.assertEqual(amounts("Building", "BUILDING_SUK_PILLAR_TOMB", "SUK_PILLAR_TOMB_"), {
            f"SUK_PILLAR_TOMB_{n}_YIELD_{kind}": value for n in (2, 4)
            for kind, value in (("GOLD", 2), ("SCIENCE", 1))})
        self.assertEqual(amounts("Building", "BUILDING_MER_COFFEE_HOUSE", "COFFEE_HOUSE_"),
                         {"COFFEE_HOUSE_DISTRICT_CULTURE": 1, "COFFEE_HOUSE_DISTRICT_SCIENCE": 1})
        self.assertEqual(amounts("Building", "BUILDING_MER_HLAIW", "MER_HLAIW_"),
                         {"MER_HLAIW_CULTURE_PER_POP": .25, "MER_HLAIW_FAITH_PER_POP": .25})
        self.assertEqual(amounts("Improvement", "IMPROVEMENT_LIME_THULE_WBH", "BBG_WBH_"),
                         {"BBG_WBH_FOOD_SNOW": 2, "BBG_WBH_FOOD_TUNDRA": 1})
        self.assertEqual(set(db.execute("""
            SELECT PrereqCivic, YieldType, BonusYieldChange FROM Improvement_BonusYieldChanges
            WHERE ImprovementType='IMPROVEMENT_CVS_ANACAONA_UI'
        """)), {(c, "YIELD_CULTURE", 1) for c in ("CIVIC_MEDIEVAL_FAIRES", "CIVIC_NATURAL_HISTORY")})
        discounts = amounts("District", "DISTRICT_SUK_DZONG", "SUK_DZONG_BUILDING_")
        self.assertIn("SUK_DZONG_BUILDING_SHRINE", discounts)
        self.assertEqual(set(discounts.values()), {10})
        self.assertEqual(dict(db.execute("""
            SELECT DistrictType, CostProgressionParam1 FROM Districts
            WHERE DistrictType IN ('DISTRICT_SUK_DZONG','DISTRICT_CVS_TAINO_UI','DISTRICT_LIME_TEO_TOLLAN')
        """)), {"DISTRICT_SUK_DZONG": 35, "DISTRICT_CVS_TAINO_UI": 35, "DISTRICT_LIME_TEO_TOLLAN": 25})

    @unittest.skipUnless(DATABASE, "needs the CPL lab gameplay database")
    def test_active_movement_defense_training_and_purchase_rules(self):
        db = sqlite3.connect(Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1", uri=True)
        self.addCleanup(db.close)

        def arguments(group):
            return set(db.execute("""
                SELECT Name, Value FROM RequirementSetRequirements
                JOIN RequirementArguments USING(RequirementId) WHERE RequirementSetId=?
            """, (group,)))

        movement, = db.execute("""
            SELECT SubjectRequirementSetId, SubjectStackLimit, CAST(Value AS INTEGER)
            FROM BuildingModifiers JOIN Modifiers USING(ModifierId) JOIN ModifierArguments USING(ModifierId)
            WHERE BuildingType='BUILDING_MER_HLAIW' AND ModifierType='MODIFIER_PLAYER_UNITS_ADJUST_MOVEMENT'
            AND Name='Amount'
        """)
        self.assertEqual(movement[1:], (1, 1))
        classes = "BBG_REQUIREMENT_UNIT_IS_NON_CAVALRY"
        self.assertEqual(arguments(movement[0]), {
            ("MinDistance", "0"), ("MaxDistance", "6"), ("RequirementSetId", classes)})
        self.assertEqual(arguments(classes), {
            ("UnitPromotionClass", f"PROMOTION_CLASS_{c}")
            for c in ("MELEE", "RANGED", "ANTI_CAVALRY", "RECON", "SIEGE")})

        defense, = db.execute("""
            SELECT SubjectRequirementSetId, CAST(Value AS INTEGER)
            FROM TraitModifiers JOIN Modifiers USING(ModifierId) JOIN ModifierArguments USING(ModifierId)
            WHERE TraitType='TRAIT_CIVILIZATION_DISTRICT_SUK_DZONG' AND Name='Amount'
        """)
        self.assertEqual(defense[1], 5)
        self.assertEqual(arguments(defense[0]), {
            ("DistrictType", "DISTRICT_SUK_DZONG"), ("MinRange", "0"), ("MaxRange", "0")})
        self.assertEqual(list(db.execute("""
            SELECT Inverse FROM RequirementSetRequirements JOIN Requirements USING(RequirementId)
            WHERE RequirementSetId=? AND RequirementType='REQUIREMENT_PLAYER_IS_ATTACKING'
        """, (defense[0],))), [(1,)])

        training, = db.execute("""
            SELECT parent.SubjectRequirementSetId, child.SubjectRequirementSetId, CAST(amount.Value AS INTEGER)
            FROM TraitModifiers JOIN Modifiers parent USING(ModifierId)
            JOIN ModifierArguments attach USING(ModifierId) JOIN Modifiers child ON child.ModifierId=attach.Value
            JOIN ModifierArguments amount ON amount.ModifierId=child.ModifierId
            WHERE TraitType='TRAIT_LEADER_SUK_CAPTURE_OF_CHANGAN' AND amount.Name='Amount'
        """)
        self.assertEqual(training[2], -1)
        self.assertEqual(arguments(training[1]), {("UnitDomain", "DOMAIN_LAND")})
        worship = "SUK_CAPTURE_OF_CHANGAN_HAS_WORSHIP_BUILDING_REQUIREMENTS"
        self.assertEqual(arguments(training[0]), {
            ("DistrictType", "DISTRICT_SUK_DZONG"), ("DistrictType", "DISTRICT_ENCAMPMENT"),
            ("RequirementSetId", worship)})
        buildings = structures.read(structures.ROOT / "data/buildings.json")
        self.assertEqual(arguments(worship), {
            ("BuildingType", f"BUILDING_{k.upper()}") for k, b in buildings.items() if b.get("worship_belief")})

        districts = dict(db.execute("""
            SELECT Value, SubjectRequirementSetId FROM TraitModifiers JOIN Modifiers USING(ModifierId)
            JOIN ModifierArguments USING(ModifierId) WHERE TraitType='TRAIT_CIVILIZATION_SUK_DHARMA_KINGS'
            AND ModifierType='MODIFIER_SUK_DHARMA_KINGS_ENABLE_BUILDING_FAITH_PURCHASE' AND Name='DistrictType'
        """))
        self.assertEqual(set(districts), {f"DISTRICT_{d}" for d in (
            "AERODROME", "CAMPUS", "COMMERCIAL_HUB", "DIPLOMATIC_QUARTER", "ENCAMPMENT",
            "ENTERTAINMENT_COMPLEX", "HARBOR", "HOLY_SITE", "INDUSTRIAL_ZONE", "PRESERVE",
            "THEATER", "WATER_ENTERTAINMENT_COMPLEX")})
        mountain = "SUK_DHARMA_KINGS_ADJACENT_MOUNTAIN_REQUIREMENTS"
        for district, group in districts.items():
            self.assertEqual(arguments(group), {("DistrictType", district), ("RequirementSetId", mountain)})
        self.assertEqual(arguments(mountain), {("TerrainType", f"TERRAIN_{terrain}_MOUNTAIN")
                                               for terrain in ("GRASS", "PLAINS", "DESERT", "TUNDRA", "SNOW")})


if __name__ == "__main__":
    unittest.main()
