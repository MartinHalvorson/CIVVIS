"""`CivvisAdjacencies.sql`: a short list of exceptions that rules out exactly what the long one did."""
from __future__ import annotations

import sqlite3
import sys
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from civ6_control import rivals  # noqa: E402

# The columns that matter here, as in Base/Assets/Gameplay/Data/Schema/01_GameplaySchema.sql.
SCHEMA = """
CREATE TABLE Types (Type TEXT NOT NULL PRIMARY KEY, Kind TEXT NOT NULL);
CREATE TABLE Traits (TraitType TEXT NOT NULL PRIMARY KEY REFERENCES Types(Type) ON DELETE CASCADE,
    Name TEXT, Description TEXT, InternalOnly BOOLEAN NOT NULL DEFAULT 0);
CREATE TABLE Civilizations (CivilizationType TEXT NOT NULL PRIMARY KEY, StartingCivilizationLevelType TEXT NOT NULL);
CREATE TABLE Leaders (LeaderType TEXT NOT NULL PRIMARY KEY);
CREATE TABLE CivilizationLeaders (CivilizationType TEXT NOT NULL REFERENCES Civilizations(CivilizationType),
    LeaderType TEXT NOT NULL REFERENCES Leaders(LeaderType), PRIMARY KEY (CivilizationType, LeaderType));
CREATE TABLE CivilizationTraits (CivilizationType TEXT NOT NULL REFERENCES Civilizations(CivilizationType),
    TraitType TEXT NOT NULL REFERENCES Traits(TraitType) ON DELETE CASCADE, PRIMARY KEY (CivilizationType, TraitType));
CREATE TABLE LeaderTraits (LeaderType TEXT NOT NULL REFERENCES Leaders(LeaderType),
    TraitType TEXT NOT NULL REFERENCES Traits(TraitType) ON DELETE CASCADE, PRIMARY KEY (LeaderType, TraitType));
CREATE TABLE Adjacency_YieldChanges (ID TEXT NOT NULL PRIMARY KEY);
CREATE TABLE ExcludedAdjacencies (TraitType TEXT NOT NULL REFERENCES Traits(TraitType) ON DELETE CASCADE,
    YieldChangeId TEXT NOT NULL REFERENCES Adjacency_YieldChanges(ID) ON DELETE CASCADE,
    PRIMARY KEY (TraitType, YieldChangeId));
"""
FULL, TRIBE, CITY_STATE = ("CIVILIZATION_LEVEL_" + level for level in ("FULL_CIV", "TRIBE", "CITY_STATE"))


def database(civs: dict, leader_traits: dict, excluded: list[tuple[str, str]]) -> sqlite3.Connection:
    """`civs`: name to (level, leaders, traits)."""
    db = sqlite3.connect(":memory:")
    db.executescript("PRAGMA foreign_keys = ON;" + SCHEMA)
    traits = {t for _, _, own in civs.values() for t in own} | {t for own in leader_traits.values() for t in own}
    for trait in sorted(traits | {t for t, _ in excluded}):
        db.execute("INSERT INTO Types VALUES (?, 'KIND_TRAIT')", (trait,))
        db.execute("INSERT INTO Traits (TraitType, Name) VALUES (?, 'LOC')", (trait,))
    for leader in sorted({one for _, leaders, _ in civs.values() for one in leaders}):
        db.execute("INSERT INTO Leaders VALUES (?)", (leader,))
    for civ, (level, leaders, own) in civs.items():
        db.execute("INSERT INTO Civilizations VALUES (?, ?)", (civ, level))
        db.executemany("INSERT INTO CivilizationLeaders VALUES (?, ?)", [(civ, leader) for leader in leaders])
        db.executemany("INSERT INTO CivilizationTraits VALUES (?, ?)", [(civ, trait) for trait in own])
    db.executemany("INSERT INTO LeaderTraits VALUES (?, ?)",
                   [(leader, trait) for leader, own in leader_traits.items() for trait in own])
    db.executemany("INSERT INTO Adjacency_YieldChanges VALUES (?)", [(y,) for y in sorted({y for _, y in excluded})])
    db.executemany("INSERT INTO ExcludedAdjacencies VALUES (?, ?)", excluded)
    return db


def ruled_out(db: sqlite3.Connection) -> dict:
    """What the game core finds for each seat: a civilization, with each leader it can have."""
    def of(table: str, column: str) -> dict:
        found: dict = {}
        for who, bonus in db.execute(f"SELECT {column}, YieldChangeId FROM {table} JOIN ExcludedAdjacencies USING (TraitType)"):
            found.setdefault(who, set()).add(bonus)
        return found
    civs, leaders = of("CivilizationTraits", "CivilizationType"), of("LeaderTraits", "LeaderType")
    seats = db.execute("SELECT CivilizationType, LeaderType FROM Civilizations LEFT JOIN CivilizationLeaders "
                       "USING (CivilizationType)").fetchall()
    return {(c, l): frozenset(civs.get(c, set()) | leaders.get(l, set())) for c, l in seats}


class AdjacencyExceptionsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.sql = rivals.files()["CivvisAdjacencies.sql"]

    def shorten(self, db: sqlite3.Connection) -> list[tuple[str, str]]:
        """Run it, and check that every seat keeps its bonuses. Returns the list that is left."""
        before = ruled_out(db)
        db.executescript(self.sql)
        self.assertEqual(ruled_out(db), before)
        self.assertEqual(db.execute("PRAGMA foreign_key_check").fetchall(), [])
        self.assertEqual(db.execute("SELECT name FROM sqlite_temp_master").fetchall(), [], "nothing is left behind")
        return sorted(db.execute("SELECT TraitType, YieldChangeId FROM ExcludedAdjacencies"))

    def test_a_bonus_for_one_civilization_takes_one_row(self) -> None:
        # Better Balanced Game's way: every other civilization by all of its traits.
        civs = {f"CIV_{i}": (FULL, [f"LEADER_{i}", f"LEADER_{i}_B"], [f"ABILITY_{i}", f"UNIT_{i}"]) for i in range(50)}
        rows = [(trait, "ARABIA_ONLY") for i in range(1, 50) for trait in (f"ABILITY_{i}", f"UNIT_{i}")]
        db = database(civs, {}, rows)
        self.assertEqual(len(rows), 98)
        self.assertEqual(self.shorten(db), [("TRAIT_CIVVIS_WITHOUT_ARABIA_ONLY", "ARABIA_ONLY")])
        self.assertEqual(ruled_out(db)[("CIV_0", "LEADER_0")], frozenset())
        self.assertEqual(ruled_out(db)[("CIV_7", "LEADER_7_B")], {"ARABIA_ONLY"})
        # Twice does no harm: the same mod can be there as a download and as a test copy.
        self.assertEqual(self.shorten(db), [("TRAIT_CIVVIS_WITHOUT_ARABIA_ONLY", "ARABIA_ONLY")])
        # Nor if another mod has its say in between.
        db.execute("INSERT INTO ExcludedAdjacencies VALUES ('ABILITY_0', 'ARABIA_ONLY')")
        self.assertEqual(self.shorten(db), [("TRAIT_CIVVIS_WITHOUT_ARABIA_ONLY", "ARABIA_ONLY")])
        self.assertEqual(ruled_out(db)[("CIV_0", "LEADER_0")], {"ARABIA_ONLY"})

    def test_the_marker_is_never_on_a_screen(self) -> None:
        # Civ6Common.lua lists a civilization's traits without asking whether they are hidden.
        # Of a leader's it skips the hidden ones.
        civs = {"GAUL": (FULL, ["AMBIORIX"], ["GAUL_TRAIT"]), "JAPAN": (FULL, ["HOJO"], ["JAPAN_TRAIT"])}
        db = database(civs, {"HOJO": ["WIND"]}, [("GAUL_TRAIT", "District"), ("WIND", "District")])
        before = db.execute("SELECT * FROM CivilizationTraits").fetchall()
        self.assertEqual(self.shorten(db), [("TRAIT_CIVVIS_WITHOUT_District", "District")])
        self.assertEqual(db.execute("SELECT * FROM CivilizationTraits").fetchall(), before)
        self.assertEqual(db.execute("SELECT Name, Description, InternalOnly FROM Traits WHERE TraitType GLOB 'TRAIT_CIVVIS_*'")
                         .fetchall(), [(None, None, 1)])

    def test_rows_that_no_leader_can_stand_for_stay(self) -> None:
        civs = {"BARBARIAN": (TRIBE, [], ["BARB"]), "KABUL": (CITY_STATE, ["MINOR_KABUL"], ["SMALL"]),
                # One leader for two civilizations: a marker on her would rule out both.
                "ENGLAND": (FULL, ["ELEANOR", "VICTORIA"], ["SEA"]), "FRANCE": (FULL, ["ELEANOR", "CATHERINE"], ["COURT"]),
                "ROME": (FULL, ["TRAJAN"], ["ROADS"]), "GREECE": (FULL, ["PERICLES"], ["PLATO"]),
                "SPAIN": (FULL, ["PHILIP"], ["SHARED"]), "FREE": ("CIVILIZATION_LEVEL_FREE_CITIES", [], ["SHARED"])}
        every = ["BARB", "SMALL", "SEA", "ROADS", "PLATO", "SHARED", "CITY_STATE_LEADER", "NOBODYS"]
        db = database(civs, {"MINOR_KABUL": ["CITY_STATE_LEADER"]}, [(trait, "Bonus") for trait in every])
        left = [trait for trait, _ in self.shorten(db)]
        self.assertEqual(left, sorted(["BARB", "SMALL", "SEA", "SHARED", "CITY_STATE_LEADER", "NOBODYS",
                                       "TRAIT_CIVVIS_WITHOUT_Bonus"]))
        self.assertEqual(db.execute("SELECT LeaderType FROM LeaderTraits WHERE TraitType GLOB 'TRAIT_CIVVIS_*' ORDER BY 1")
                         .fetchall(), [("PERICLES",), ("TRAJAN",)])
        self.assertEqual(ruled_out(db)[("FRANCE", "ELEANOR")], frozenset())

    def test_one_row_stays_as_it_is(self) -> None:
        db = database({"BRAZIL": (FULL, ["PEDRO"], ["AMAZON"])}, {}, [("AMAZON", "Jungle_Science")])
        self.assertEqual(self.shorten(db), [("AMAZON", "Jungle_Science")])
        self.assertEqual(db.execute("SELECT COUNT(*) FROM Traits").fetchone()[0], 1)

    def test_the_mod_runs_it_after_every_other_mod(self) -> None:
        mod = ET.fromstring(rivals.files()[rivals.MANIFEST])
        action, = [a for a in mod.findall("./InGameActions/UpdateDatabase") if a.findtext("File") == "CivvisAdjacencies.sql"]
        self.assertIsNone(action.get("criteria"), "it holds for every game")
        self.assertGreater(int(action.findtext("Properties/LoadOrder")), 300000000)
        self.assertIn("CivvisAdjacencies.sql", [f.text for f in mod.findall("./Files/File")])


if __name__ == "__main__":
    unittest.main()
