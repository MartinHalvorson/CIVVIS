"""Static CPL practice unit checks plus an optional resolved-host comparison."""

from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_units as units  # noqa: E402
import civ6_bbg_overlay as overlay  # noqa: E402

DATABASE = os.environ.get("CIVVIS_CPL_DATABASE")
OVERLAY = json.loads(units.OUTPUT.read_text(encoding="utf-8"))


class ExpandedUnits(unittest.TestCase):
    def test_advancement_checks_both_rosters_and_all_three_links(self):
        row = {"class": "military", "strength": 62, "promotion_class": "light_cavalry",
               "replaces": "cavalry", "upgrade_to": "helicopter"}
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript("""
                CREATE TABLE Units(UnitType, CanTrain, Combat, RangedCombat, Bombard, PromotionClass);
                CREATE TABLE UnitReplaces(CivUniqueUnitType, ReplacesUnitType);
                CREATE TABLE UnitUpgrades(Unit, UpgradeUnit);
                INSERT INTO Units VALUES
                    ('UNIT_RUSSIAN_COSSACK',1,62,0,0,'PROMOTION_CLASS_LIGHT_CAVALRY'),
                    ('UNIT_RH_NUCLEAR_BOMBER',1,85,0,0,'PROMOTION_CLASS_AIR_BOMBER'),
                    ('UNIT_BUILDER',1,0,0,0,NULL);
                INSERT INTO UnitReplaces VALUES ('UNIT_RUSSIAN_COSSACK','UNIT_CAVALRY');
                INSERT INTO UnitUpgrades VALUES ('UNIT_RUSSIAN_COSSACK','UNIT_HELICOPTER');
            """)
            self.assertEqual(units.advancement(db, {"cossack": row}), 1)
            for field in ("promotion_class", "replaces", "upgrade_to"):
                with self.subTest(field=field), self.assertRaisesRegex(ValueError, "cossack"):
                    units.advancement(db, {"cossack": row | {field: None}})
            with self.assertRaisesRegex(ValueError, "cossack"):
                units.advancement(db, {})
            with self.assertRaisesRegex(ValueError, "duplicate"):
                units.advancement(db, {"cossack": row, "duplicate": row})
            db.execute("INSERT INTO UnitUpgrades VALUES ('UNIT_RUSSIAN_COSSACK','UNIT_TANK')")
            with self.assertRaisesRegex(ValueError, "Multiple military advancement paths"):
                units.advancement(db, {"cossack": row})

    @unittest.skipUnless(DATABASE, "requires a private CPL gameplay database")
    def test_cossack_bonus_follows_its_owner_in_the_league(self):
        path = Path(DATABASE)
        tables = overlay.fidelity.load_cache_database(path).tables
        with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)) as db:
            self.assertTrue(overlay.cossack_matches(db, tables))
            bonus = tables["Modifiers"][("COSSACK_LOCAL_COMBAT",)]
            bonus["SubjectRequirementSetId"] = bonus["OwnerRequirementSetId"]
            bonus["OwnerRequirementSetId"] = None
            self.assertFalse(overlay.cossack_matches(db, tables))

    def test_all_eighteen_distinctives_have_a_real_path(self):
        def base(name):
            return json.loads((units.ROOT / "data" / f"{name}.json").read_text(encoding="utf-8"))

        catalog = base("units") | OVERLAY
        self.assertEqual(set(units.NAMES.values()) - set(base("units")), {
            "macana", "uhlan", "ehuatl_wearer", "dogsled_hunter", "grenzer", "great_diplomat",
            "militond", "gadrauht", "jahazi", "rta_pa",
            "longbowman", "onager", "panzer",
        })
        self.assertEqual(len(units.NAMES), 18)
        for name in units.NAMES.values():
            row = base("units").get(name, {}) | OVERLAY.get(name, {})
            self.assertIn("unique_to", row, name)
            for key in ("upgrade_to", "replaces"):
                if key in row:
                    self.assertIn(row[key], catalog, name)
            for key, table in (("tech", "techs"), ("civic", "civics"), ("requires_resource", "resources")):
                if key in row:
                    self.assertIn(row[key], base(table), name)
        self.assertFalse(OVERLAY["great_diplomat"]["buildable"])
        self.assertEqual(OVERLAY["dogsled_hunter"]["builds"], ["hunters_house"])
        self.assertEqual(OVERLAY["jahazi"]["builds"], ["fishing_boats"])
        league = units.ROOT / "mods" / "better-balanced-game" / "units.json"
        self.assertEqual(json.loads(league.read_text(encoding="utf-8"))["bireme"]["strength"], 39)
        self.assertNotIn("strength", OVERLAY["bireme"])
        for name in ("bireme", "galley", "viking_longship"):
            self.assertEqual(OVERLAY[name]["upgrade_to"], "cog")
        self.assertEqual(OVERLAY["cog"]["upgrade_to"], "caravel")

    def test_steel_thunder_replaces_the_right_units(self):
        for unit, civ, before, after, promotion in (
            ("longbowman", "England", "crossbowman", "field_cannon", "ranged"),
            ("onager", "Rome", "catapult", "trebuchet", "siege"),
            ("panzer", "Germany", "tank", "modern_armor", "heavy_cavalry"),
        ):
            row = OVERLAY[unit]
            self.assertEqual((row["unique_to"], row["replaces"], row["upgrade_to"], row["promotion_class"]),
                             (civ, before, after, promotion))
        self.assertEqual(OVERLAY["longbowman"]["civic"], "medieval_faires")
        self.assertNotIn("tech", OVERLAY["longbowman"])
        self.assertEqual(OVERLAY["onager"]["effects"], {"free_promotion": 1})
        self.assertEqual(OVERLAY["onager"]["bombard_strength"], 35)
        self.assertEqual(OVERLAY["panzer"]["resource_maintenance"], 1)
        self.assertEqual(OVERLAY["panzer"]["clear_terrain_start_movement"], 1)

    @unittest.skipUnless(DATABASE, "requires a private CPL gameplay database")
    def test_steel_thunder_rejects_missing_or_inverted_bonuses(self):
        uri = Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1"
        with closing(sqlite3.connect(uri, uri=True)) as source, closing(sqlite3.connect(":memory:")) as db:
            source.backup(db)
            self.assertTrue(units.steel_bonuses_match(db))
            for change in (
                "UPDATE Requirements SET Inverse=0 WHERE RequirementId='BBG_PANZER_IS_NOT_ADJACENT'",
                "DELETE FROM TypeTags WHERE Type='UNIT_ENGLISH_LONGBOWMAN' AND Tag='CLASS_ENGLISH_LONGBOWMAN'",
                "DELETE FROM UnitAbilityModifiers WHERE ModifierId='PLUS_4_LONGBOWMAN_ADJACENCY_COMBAT_BONUS_ATTACH'",
                "UPDATE ModifierArguments SET Value='2' WHERE ModifierId='BBG_ONAGER_FREE_PROMOTION'",
            ):
                with self.subTest(change=change):
                    db.execute(change)
                    self.assertFalse(units.steel_bonuses_match(db))
                    db.rollback()
            db.execute("DELETE FROM LeaderTraits WHERE TraitType='TRAIT_CIVILIZATION_UNIT_ROMAN_ONAGER'")
            with self.assertRaisesRegex(ValueError, "Steel & Thunder unit owner"):
                units.owners(db)

    @unittest.skipUnless(DATABASE, "requires a private CPL gameplay database")
    def test_active_rows_and_modifiers(self):
        uri = Path(DATABASE).resolve().as_uri() + "?mode=ro&immutable=1"
        with closing(sqlite3.connect(uri, uri=True)) as db:
            self.assertEqual(units.project(db), OVERLAY)
            retreats = {unit for unit, in db.execute(
                "SELECT UnitType FROM Units WHERE CanRetreatWhenCaptured=1")}
            self.assertEqual(retreats.intersection(units.owners(db)), {"UNIT_GREAT_DIPLOMAT"})
            # Check the combat effects by walking from the unit through the
            # active TypeTags. A dormant modifier alone is not evidence.
            for host, modifier, amount in (
                ("CVS_TAINO_UU", "BBG_CVS_TAINO_UU_AGAINST_STRONGER_UNITS", 5),
                ("CVS_TAINO_UU", "ANTI_SPEAR", 10),
                ("CVS_TAINO_UU", "MODIFIER_CVS_TAINO_UU_POST_FAITH", 50),
                ("CVS_TAINO_UU", "BBG_UNITS_MINUS_AGAINST_CITY_BEFORE_CLASSICAL", -5),
                ("LIME_THULE_DOGSLED", "BBG_UNITS_MINUS_AGAINST_CITY_BEFORE_CLASSICAL", -5),
                ("MER_MILITOND", "MER_MILITOND_DISTRICT", 5),
                ("MER_GADRAUHT", "ABILITY_MER_GADRAUHT_CULTURE_VICTORY", 50),
                ("MER_GRENZER", "MODIFIER_MER_GRENZER_NEAR_TERRITORY", 5),
                ("MER_GRENZER", "BBG_NO_SUPPORT_BONUS_MODIFIER", -100),
                ("SUK_TIBET_RTA_PA", "BBG_NO_SUPPORT_BONUS_MODIFIER", -100),
            ):
                self.assertEqual(units.abilities(db, "UNIT_" + host)[modifier], str(amount))
            self.assertEqual(db.execute("""
                SELECT ModifierId, Value FROM TraitModifiers JOIN ModifierArguments USING (ModifierId)
                WHERE TraitType IN ('TRAIT_CIVILIZATION_UNIT_MER_GADRAUHT',
                                    'TRAIT_CIVILIZATION_UNIT_SUK_JAHAZI') AND Name='Amount'
                ORDER BY 1
                """).fetchall(), [
                    ("BBG_GADRAUHT_LOSE_POPULATION_IN_CITIES_WITHOUT_TEMPLE", "-1"),
                    ("SUK_JAHAZI_YIELD_BONUS", "2"),
                ])
            self.assertEqual(db.execute("""
                SELECT a.ModifierId, m.SubjectRequirementSetId, arg.Value
                FROM UnitAbilityModifiers a JOIN Modifiers m USING (ModifierId)
                JOIN ModifierArguments arg USING (ModifierId)
                WHERE UnitAbilityType IN ('ABILITY_SUK_JAHAZI', 'ABILITY_SUK_JAHAZI_EMBARKED_MOVEMENT')
                ORDER BY 1
                """).fetchall(), [
                    ("SUK_JAHAZI_GRANT_UNIT_ABILITY", "SUK_JAHAZI_AOE", "ABILITY_SUK_JAHAZI_EMBARKED_MOVEMENT"),
                    ("SUK_JAHAZI_MOVEMENT_SPEED", None, "1"),
                ])
            for condition, checks in {
                "GRENZER_TERRITORY_NEARBY_REQSET": [("PLOT_ADJACENT_FRIENDLY_TERRITORY", 0, "MaxRange", "3"),
                                                    ("PLOT_ADJACENT_FRIENDLY_TERRITORY", 0, "MinRange", "0")],
                "SUK_JAHAZI_AOE": [("PLOT_ADJACENT_TO_OWNER", 0, "MaxDistance", "2"),
                                  ("PLOT_ADJACENT_TO_OWNER", 0, "MinDistance", "0"),
                                  ("UNIT_EMBARKED", 0, None, None)],
                "BBG_NO_TEMPLE_REQSET": [("CITY_HAS_BUILDING", 1, "BuildingType", "BUILDING_TEMPLE")],
                "URBAN_WARFARE_REQUIREMENTS": [("PLOT_HAS_ANY_DISTRICT", 0, None, None),
                                              ("COMBAT_TYPE_MATCHES", 0, "CombatType", "COMBAT_MELEE")],
            }.items():
                actual = db.execute("""
                    SELECT substr(RequirementType, 13), Inverse, Name, Value FROM RequirementSetRequirements
                    JOIN Requirements USING (RequirementId) LEFT JOIN RequirementArguments USING (RequirementId)
                    WHERE RequirementSetId=?
                    """, (condition,)).fetchall()
                self.assertCountEqual(actual, checks, condition)
            self.assertEqual(db.execute("""
                SELECT UnitType FROM Units JOIN UnitUpgrades ON Unit=UnitType
                WHERE UpgradeUnit='UNIT_DLV_COG' ORDER BY 1
                """).fetchall(), [("UNIT_GALLEY",), ("UNIT_NORWEGIAN_LONGSHIP",), ("UNIT_PHOENICIA_BIREME",)])


if __name__ == "__main__":
    unittest.main()
