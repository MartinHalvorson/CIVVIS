"""The effective BBG defaults must survive loading the other practice mods."""

import os
import sqlite3
import sys
import unittest
from contextlib import closing
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_victory as victory  # noqa: E402


def install(db):
    """Fill only the tables used in the private host check."""
    db.executescript("""
        CREATE TABLE IF NOT EXISTS GlobalParameters(Name, Value);
        CREATE TABLE Resolutions(ResolutionType, EarliestEra);
        INSERT INTO Resolutions VALUES ('WC_RES_DIPLOVICTORY','ERA_MEDIEVAL');
        CREATE TABLE Civics(CivicType, Cost);
        INSERT INTO Civics VALUES ('CIVIC_FUTURE_CIVIC',5250);
        CREATE TABLE ModifierArguments(ModifierId, Name, Value);
        CREATE TABLE GreatWorks(GreatWorkType, GreatWorkObjectType, Tourism);
        CREATE TABLE GreatWork_YieldChanges(GreatWorkType, YieldType, YieldChange);
        CREATE TABLE Building_GreatWorks(GreatWorkSlotType, NonUniquePersonYield, NonUniquePersonTourism);
        CREATE TABLE TechnologyModifiers(TechnologyType, ModifierId);
        CREATE TABLE CivicModifiers(CivicType, ModifierId);
        CREATE TABLE ProjectCompletionModifiers(ProjectType, ModifierId);
    """)
    db.executemany("INSERT INTO GlobalParameters VALUES (?,?)", victory.GLOBALS.items())
    for (key, arg), amount in victory.BONUSES.items():
        db.execute("INSERT INTO ModifierArguments VALUES (?,?,?)", (key, arg, amount))
        owner = victory.UNLOCKS[key]
        table, _ = victory.LINKS[owner.split("_", 1)[0]]
        db.execute(f"INSERT INTO {table} VALUES (?,?)", (owner, key))
        if arg == "ScalingFactor":
            work = key.split("GREATWORKOBJECT_")[-1] if "GREATWORKOBJECT_" in key else "WRITING"
            db.execute("INSERT INTO ModifierArguments VALUES (?,'GreatWorkObjectType',?)",
                       (key, "GREATWORKOBJECT_" + work))
    for name, (tourism, primary, amount) in victory.WORKS.items():
        db.execute("INSERT INTO GreatWorks VALUES (?,?,?)", (name, "GREATWORKOBJECT_" + name, tourism))
        db.execute("INSERT INTO GreatWork_YieldChanges VALUES (?,?,?)", (name, "YIELD_" + primary, amount))
    for name, values in victory.SLOTS.items():
        db.execute("INSERT INTO Building_GreatWorks VALUES (?,?,?)", ("GREATWORKSLOT_" + name, *values))
    db.commit()


class VictoryRules(unittest.TestCase):
    def test_reject_drift_even_if_lobby_values_are_present(self):
        with closing(sqlite3.connect(":memory:")) as db:
            install(db)
            self.assertEqual(victory.check(db)["requirements"]["TOURISM_TOURISM_TO_MOVE_CITIZEN"], 150)
            for sql in (
                "UPDATE GlobalParameters SET Value='200' WHERE Name='TOURISM_TOURISM_TO_MOVE_CITIZEN'",
                "UPDATE GlobalParameters SET Value='10' WHERE Name='GREATWORK_ART_LOCK_TIME'",
                "UPDATE Resolutions SET EarliestEra='ERA_MODERN'",
                "UPDATE Civics SET Cost=3500",
                "UPDATE ModifierArguments SET Value=10 WHERE Name='Multiplier'",
                "UPDATE ModifierArguments SET Value='GREATWORKOBJECT_MUSIC' WHERE Name='GreatWorkObjectType'",
                "DELETE FROM CivicModifiers WHERE CivicType='CIVIC_OPERA_BALLET'",
                "UPDATE TechnologyModifiers SET TechnologyType='TECH_WRITING'",
                "DELETE FROM ProjectCompletionModifiers",
                "DELETE FROM GreatWorks WHERE GreatWorkType='LANDSCAPE'",
                "DELETE FROM GreatWork_YieldChanges WHERE GreatWorkType='ARTIFACT'",
                "UPDATE GreatWorks SET Tourism=2 WHERE GreatWorkType='RELIC'",
                "UPDATE Building_GreatWorks SET NonUniquePersonYield=1",
                "INSERT INTO GreatWorks VALUES ('missing','GREATWORKOBJECT_MUSIC',8)",
            ):
                with self.subTest(sql=sql), self.assertRaisesRegex(ValueError, "BBG Default"):
                    db.execute(sql)
                    victory.check(db)
                db.rollback()

    @unittest.skipUnless(os.getenv("CIVVIS_CPL_VICTORY_DATABASE"), "requires a private Premier host database")
    def test_actual_host(self):
        path = Path(os.environ["CIVVIS_CPL_VICTORY_DATABASE"])
        with closing(sqlite3.connect(path.resolve().as_uri() + "?mode=ro&immutable=1", uri=True)) as db:
            actual = victory.check(db)
        self.assertEqual(actual["profile"], "bbg_default")
        self.assertGreater(actual["works"]["WRITING"], 1)
        self.assertEqual(actual["bonuses"]["COMPUTERS_BOOST_ALL_TOURISM"], 50)


if __name__ == "__main__":
    unittest.main()
