"""Exercise the additional domestic-only restriction separately from ordinary Premier matches."""

from collections import Counter
from contextlib import closing
from pathlib import Path
import sqlite3
import sys
from types import SimpleNamespace
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_governors as governors, cpl_records  # noqa: E402


class DomesticPractice(unittest.TestCase):
    def test_only_the_ambassador_loses_city_state_access(self):
        with closing(sqlite3.connect(":memory:")) as db:
            db.executescript("""
                CREATE TABLE Governors(GovernorType, AssignCityState);
                INSERT INTO Governors VALUES ('GOVERNOR_THE_AMBASSADOR',1),('GOVERNOR_IBRAHIM',1),
                 ('GOVERNOR_LIME_TEO_OWL_EMISSARY',1), ('GOVERNOR_THE_EDUCATOR',0);
            """)
            self.assertEqual(cpl_records.amani_policy(db, False), {})
            with self.assertRaisesRegex(ValueError, "eligibility"):
                cpl_records.amani_policy(db, True)
            db.executescript(cpl_records.DOMESTIC_AMANI)
            self.assertEqual(cpl_records.amani_policy(db, True), {"amani_policy": "domestic"})
            with self.assertRaisesRegex(ValueError, "eligibility"):
                cpl_records.amani_policy(db, False)
            db.execute("UPDATE Governors SET AssignCityState=0")
            with self.assertRaisesRegex(ValueError, "eligibility"):
                cpl_records.amani_policy(db, True)

    def audit(self, post, visit, allowed):
        court = governors.Court()
        review = SimpleNamespace(suzerainty=SimpleNamespace(turns={}, changes={}),
                                 incomplete=set(), flags=[], counts=Counter())
        observed = {"amani_city_states": str(int(allowed))}
        seats = []
        for index, (leader, civ) in enumerate(list(governors.cpl_draft.CIVILIZATIONS.items())[:8]):
            actor = f"{civ}:{index}"
            observed[f"leader.{index}"] = leader
            if index == 0:
                court.read(f"CPLGOV 1 assigned {actor} {governors.AMANI} {visit} 4 CITY_A".split(), review)
            seats.append(f"{actor}=" + (f"{post}:4:1:0" if index == 0 else "none"))
        court.read(["CPLCOURT", "2", "2", "1", ",".join(seats)], review)
        court.check(review, 2, observed)
        self.assertFalse(review.incomplete)
        return review.flags

    def test_callbacks_and_turn_starts_independently_witness_a_visit(self):
        self.assertEqual(self.audit(0, 0, False), [])
        self.assertEqual(self.audit(8, 8, True), [])
        self.assertEqual(len(self.audit(0, 8, False)), 1)
        self.assertEqual(len(self.audit(8, 0, False)), 1)

    def test_domestic_policy_needs_coverage(self):
        review = SimpleNamespace(suzerainty=SimpleNamespace(turns={}, changes={}), incomplete=set())
        governors.Court().check(review, 2, {"amani_city_states": "0"})
        self.assertIn("domestic Amani requires governor coverage", review.incomplete)
