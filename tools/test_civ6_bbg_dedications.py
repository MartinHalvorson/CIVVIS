"""Check BBG 7.5.1 dedication era windows and Drums of War conversion."""

import copy
import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import civ6_bbg_dedications as bbg_dedications  # noqa: E402
import civ6_bbg_overlay as bbg_overlay  # noqa: E402

ERAS = [
    "ERA_ANCIENT",
    "ERA_CLASSICAL",
    "ERA_MEDIEVAL",
    "ERA_RENAISSANCE",
    "ERA_INDUSTRIAL",
    "ERA_MODERN",
    "ERA_ATOMIC",
    "ERA_INFORMATION",
    "ERA_FUTURE",
]

BBG_WINDOWS = [
    ("COMMEMORATION_INFRASTRUCTURE", "ERA_CLASSICAL", "ERA_MEDIEVAL"),
    ("COMMEMORATION_CULTURAL", "ERA_CLASSICAL", "ERA_MEDIEVAL"),
    ("COMMEMORATION_SCIENTIFIC", "ERA_CLASSICAL", "ERA_MEDIEVAL"),
    ("COMMEMORATION_RELIGIOUS", "ERA_CLASSICAL", "ERA_MEDIEVAL"),
    ("COMMEMORATION_EXPLORATION", "ERA_RENAISSANCE", "ERA_RENAISSANCE"),
    ("COMMEMORATION_ECONOMIC", "ERA_RENAISSANCE", "ERA_RENAISSANCE"),
    ("COMMEMORATION_MILITARY", "ERA_RENAISSANCE", "ERA_INDUSTRIAL"),
    ("COMMEMORATION_INDUSTRIAL", "ERA_RENAISSANCE", "ERA_RENAISSANCE"),
    ("COMMEMORATION_ESPIONAGE", "ERA_INDUSTRIAL", None),
    ("COMMEMORATION_AERONAUTICAL", "ERA_INDUSTRIAL", None),
    ("COMMEMORATION_TOURISM", "ERA_INDUSTRIAL", None),
    ("COMMEMORATION_AUTOMATON", "ERA_MODERN", None),
]


class BbgDedicationsOverlay(unittest.TestCase):
    def test_apply_matches_committed_bbg_dedications_overlay(self):
        base = json.loads((ROOT / "data/dedications.json").read_text(encoding="utf-8"))
        working = copy.deepcopy(base)
        with tempfile.TemporaryDirectory() as directory:
            db_path = Path(directory) / "modded.sqlite"
            con = sqlite3.connect(db_path)
            try:
                con.execute("CREATE TABLE Eras (EraType TEXT, ChronologyIndex INT)")
                con.executemany(
                    "INSERT INTO Eras VALUES (?, ?)",
                    [(era, idx) for idx, era in enumerate(ERAS)],
                )
                con.execute(
                    "CREATE TABLE CommemorationTypes "
                    "(CommemorationType TEXT, MinimumGameEra TEXT, MaximumGameEra TEXT)"
                )
                con.executemany("INSERT INTO CommemorationTypes VALUES (?, ?, ?)", BBG_WINDOWS)
                con.execute(
                    "CREATE TABLE CommemorationModifiers "
                    "(CommemorationType TEXT, ModifierId TEXT)"
                )
                con.execute(
                    "INSERT INTO CommemorationModifiers VALUES (?, ?)",
                    ("COMMEMORATION_RELIGIOUS", "COMMEMORATION_AERONAUTICAL_GREAT_PERSON_QUEST"),
                )
                con.commit()
            finally:
                con.close()
            bbg_dedications.apply(db_path, working)

        overlay = bbg_overlay.overlay_of(base, working)
        committed = json.loads(
            (ROOT / "mods/better-balanced-game/dedications.json").read_text(encoding="utf-8")
        )
        self.assertEqual(overlay, committed)
        self.assertEqual(
            (ROOT / "mods/better-balanced-game/dedications.json").read_text(encoding="utf-8"),
            bbg_overlay.text(overlay),
        )


if __name__ == "__main__":
    unittest.main()
