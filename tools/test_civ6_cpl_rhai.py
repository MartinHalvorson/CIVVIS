"""The Premier correction must match a stock-AI control and leave AI steering intact."""

from pathlib import Path
import os
import sqlite3
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_balance as compare  # noqa: E402
from civ6_control import cpl_rhai as shared  # noqa: E402


class Balance(unittest.TestCase):
    def setUp(self):
        self.db = db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.executescript("""
            CREATE TABLE GlobalParameters(Name PRIMARY KEY,Value TEXT);
            CREATE TABLE ModifierArguments(ModifierId, Name, Value TEXT);
            CREATE TABLE TraitModifiers(TraitType, ModifierId);
            CREATE TABLE DiplomaticActions(DiplomaticActionType, Cost, WarmongerPercent,
                CaptureWarmongerPercent, RazeWarmongerPercent);
            CREATE TABLE DiplomaticStates(StateType,DiplomaticYieldBonus);
            CREATE TABLE Improvement_ValidTerrains(ImprovementType,TerrainType,PrereqTech,
                PrereqCivic, PRIMARY KEY(ImprovementType,TerrainType));
            CREATE TABLE TypeTags(Type,Tag);
            INSERT INTO GlobalParameters VALUES ('AI_TURNS_BETWEEN_TRADES','12');
            INSERT INTO TraitModifiers VALUES ('major','RH_NUCLEAR_BOMBER_BUILD_DISABLED_HUMAN');
            INSERT INTO TypeTags VALUES ('ABILITY_ALPINE_TRAINING','CLASS_HEAVY_CHARIOT');
        """)
        db.executemany("INSERT INTO GlobalParameters VALUES (?, '15')", [(k,) for k in shared.PARAMETERS])
        db.executemany("INSERT INTO ModifierArguments VALUES (?, 'Amount', ?)",
                       [("MINOR_CIV_PRODUCTION_MILITARY", "350"), ("MINOR_CIV_PRODUCTION_WALLS", "500")])
        db.executemany("INSERT INTO TraitModifiers VALUES ('trait', ?)", [(k,) for k in shared.DETACH])
        db.executemany("INSERT INTO DiplomaticStates VALUES (?, 0)", [("DIPLO_STATE_" + k,) for k in shared.YIELDS])
        db.executemany("INSERT INTO DiplomaticActions VALUES (?, 5, 40, 40, 170)",
                       [("DIPLOACTION_DECLARE_" + k,) for k in shared.WARS])
        db.executescript(shared.sql())

    def test_rules_and_weight_boundaries(self):
        self.assertEqual(shared.check(self.db), shared.receipt())
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM Improvement_ValidTerrains").fetchone(), (20,))
        self.assertEqual(self.db.execute("SELECT PrereqCivic FROM Improvement_ValidTerrains "
                                         "WHERE ImprovementType='IMPROVEMENT_FARM'").fetchall(),
                         [("CIVIC_CIVIL_ENGINEERING",)] * 2)
        self.assertEqual(self.db.execute("SELECT Value FROM GlobalParameters WHERE Name LIKE 'AI_%'").fetchall(),
                         [("12",)])
        self.assertEqual(self.db.execute("SELECT ModifierId FROM TraitModifiers").fetchall(),
                         [("RH_NUCLEAR_BOMBER_BUILD_DISABLED_HUMAN",)])

    def test_each_kind_of_drift_and_missing_rows_fail(self):
        for query in [
            "UPDATE GlobalParameters SET Value='15' WHERE Name='DIPLOMACY_WAR_MIN_TURNS'",
            "DELETE FROM GlobalParameters WHERE Name='CIVVIS_CPL_SHARED_RULES'",
            "UPDATE ModifierArguments SET Value=500 WHERE ModifierId='MINOR_CIV_PRODUCTION_WALLS'",
            "DELETE FROM DiplomaticStates WHERE StateType='DIPLO_STATE_DECLARED_FRIEND'",
            "UPDATE DiplomaticActions SET Cost=5",
            "UPDATE Improvement_ValidTerrains SET PrereqCivic=NULL WHERE ImprovementType='IMPROVEMENT_FARM'",
            "INSERT INTO TypeTags VALUES ('ABILITY_ALPINE_TRAINING','CLASS_HEAVY_CHARIOT')",
            "INSERT INTO TraitModifiers VALUES ('minor','RH_MINOR_CIV_FREE_ANCIENT_WALLS')",
            "INSERT INTO TraitModifiers VALUES ('major','AI_NO_UNIT_DRONE')",
        ]:
            with self.subTest(query=query):
                self.db.execute("SAVEPOINT variant")
                self.db.execute(query)
                with self.assertRaises(ValueError):
                    shared.check(self.db)
                self.db.execute("ROLLBACK TO variant")
                self.db.execute("RELEASE variant")

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_DATABASE"), "requires a private host game")
    def test_host_and_legacy_reconstruction(self):
        db = sqlite3.connect(Path(os.environ["CIVVIS_CPL_DATABASE"]).resolve().as_uri() + "?mode=ro", uri=True)
        self.addCleanup(db.close)
        if db.execute("SELECT 1 FROM GlobalParameters WHERE Name=?", (shared.MARK,)).fetchone():
            self.assertEqual(shared.check(db), shared.receipt())
        else:
            # A legacy room can exercise the migration. Never write to its archive.
            with self.assertRaises(ValueError):
                shared.check(db)
            db.backup(self.db)
            self.db.executescript(shared.sql())
            self.assertEqual(shared.check(self.db), shared.receipt())
        if path := os.getenv("CIVVIS_CPL_STOCK_DATABASE"):
            stock = sqlite3.connect(Path(path).resolve().as_uri() + "?mode=ro", uri=True)
            self.addCleanup(stock.close)
            self.assertEqual(shared.check(stock, stock=True), shared.receipt())

    def test_reference_includes_drift_inside_existing_and_rival_only_tables(self):
        other = sqlite3.connect(":memory:")
        self.addCleanup(other.close)
        self.db.backup(other)
        other.executescript("""
            CREATE TABLE RivalWeights(key,value);
            INSERT INTO RivalWeights VALUES ('start', 9);
            UPDATE GlobalParameters SET Value='11' WHERE Name='AI_TURNS_BETWEEN_TRADES';
        """)
        original = compare.differences(self.db, other)
        with patch.object(compare, "REFERENCE", compare.fingerprint(original)):
            self.assertEqual(compare.check_reference(original), compare.REFERENCE)
            for edit in ("UPDATE RivalWeights SET value=1",
                         "UPDATE GlobalParameters SET Value='10' WHERE Name='AI_TURNS_BETWEEN_TRADES'"):
                other.execute("SAVEPOINT tamper")
                other.execute(edit)
                with self.assertRaisesRegex(ValueError, "differences require review"):
                    compare.check_reference(compare.differences(self.db, other))
                other.execute("ROLLBACK TO tamper")
                other.execute("RELEASE tamper")

    def test_differences_count_duplicates_and_reject_unknown_drift(self):
        other = sqlite3.connect(":memory:")
        self.addCleanup(other.close)
        self.db.backup(other)
        self.assertFalse(compare.differences(self.db, other)["residual"])
        other.execute("INSERT INTO TraitModifiers SELECT * FROM TraitModifiers")
        diff = compare.differences(self.db, other)["residual"]
        self.assertEqual(list(diff), ["TraitModifiers"])
        self.assertEqual(diff["TraitModifiers"]["added"], 1)
        other.execute("DELETE FROM Improvement_ValidTerrains")
        with self.assertRaisesRegex(ValueError, "Improvement_ValidTerrains"):
            compare.differences(self.db, other)
        other.execute("DROP TABLE Improvement_ValidTerrains")
        with self.assertRaisesRegex(ValueError, "missing gameplay"):
            compare.differences(self.db, other)
