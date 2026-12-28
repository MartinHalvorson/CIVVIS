"""Distinguish governors assigned by two opponents of the same civilization."""

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_conduct, cpl_draft, cpl_events  # noqa: E402
from civ6_control.cpl_governors import AMANI, VICTOR  # noqa: E402

KOREA = "CIVILIZATION_KOREA"
FIRST, OTHER = KOREA + ":1", KOREA + ":5"
CITY, AWAY = "LOC_CITY_NAME_CAHOKIA", "LOC_CITY_NAME_GENEVA"
MINOR = "CIVILIZATION_CAHOKIA"


class GovernorTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name)
        self.review = cpl_conduct.Review(self.path)
        self.court = self.review.court
        self.leaders = list(cpl_draft.CIVILIZATIONS)[:8]
        self.leaders[1], self.leaders[5] = "LEADER_SEJONG", "LEADER_SEONDEOK"
        self.observed = {f"leader.{i}": leader for i, leader in enumerate(self.leaders)}
        self.roster = [f"{cpl_draft.CIVILIZATIONS[l]}:{i}" for i, l in enumerate(self.leaders)]
        self.rows = ["Turn, EventType, GovernorName, Owner, City"]

    def snapshot(self, turn, count):
        seats = ",".join(k + "=none" for k in self.roster)
        self.court.read(f"CPLCOURT {turn} 2 {count} {seats}".split(), self.review)

    def assigned(self, seat, turn, city, name=AMANI):
        self.court.read(f"CPLGOV {turn} assigned {seat} {name} 19 65536 {city}".split(), self.review)
        self.rows.append(f"{turn}, Governor Assigned, {name}, {KOREA}, {city}")

    def check(self, last):
        self.court.check(self.review, last, self.observed)
        (self.path / "Governors.csv").write_text("\n".join(self.rows) + "\n")
        cpl_events.governors(self.review, {CITY: MINOR})
        self.assertFalse(any(self.court.moves.values()))

    def test_crossing_paths_do_not_create_a_return(self):
        self.snapshot(2, 0)
        self.assigned(FIRST, 2, CITY)
        self.assigned(OTHER, 2, AWAY)
        self.snapshot(3, 2)
        self.assigned(OTHER, 3, CITY)
        self.check(3)
        self.assertEqual(self.review.counts["quick_amani_returns"], 0)
        self.assertFalse(self.review.flags or self.review.incomplete)

    def test_same_turn_suzerainty_loss_belongs_to_the_right_player(self):
        self.snapshot(2, 0)
        self.assigned(FIRST, 2, CITY)
        self.assigned(OTHER, 2, CITY)
        self.snapshot(3, 2)
        for seat in (FIRST, OTHER):
            self.assigned(seat, 3, AWAY)
        self.snapshot(4, 4)
        for seat in (FIRST, OTHER):
            self.assigned(seat, 4, CITY)
        self.review.suzerainty.turns = {3: {MINOR: OTHER}, 4: {MINOR: OTHER}}
        self.review.suzerainty.changes[3, MINOR] = [(OTHER, "none"), ("none", OTHER)]
        self.check(4)
        self.assertFalse(self.review.incomplete)
        self.assertEqual(self.review.counts["quick_amani_returns"], 2)
        self.assertEqual(len(self.review.flags), 1)
        self.assertIn(OTHER, self.review.flags[0])

    def test_cahokia_the_other_korean_leader_lost_suzerainty(self):
        # Reproduce the turn 109 and 110 order from a private Seven Seas game.
        self.snapshot(2, 0)
        self.assigned(FIRST, 2, CITY)
        self.snapshot(3, 1)
        self.assigned(FIRST, 3, AWAY)
        self.snapshot(4, 2)
        self.assigned(FIRST, 4, CITY)
        self.review.suzerainty.turns = {3: {MINOR: OTHER}, 4: {MINOR: "none"}}
        self.review.suzerainty.changes[3, MINOR] = [(OTHER, "none")]
        self.check(4)
        self.assertEqual(self.review.counts["quick_amani_returns"], 1)
        self.assertFalse(self.review.flags or self.review.incomplete)

    def test_explicit_victor_departure_and_ejection_are_preserved(self):
        self.snapshot(2, 0)
        self.assigned(FIRST, 2, CITY, VICTOR)
        self.court.read(f"CPLGOV 2 ejected {FIRST} {VICTOR} 1 65536 {CITY}".split(), self.review)
        self.rows.append(f"2, Governor Unassigned, {VICTOR}, {KOREA}, {CITY}")
        self.assigned(FIRST, 2, CITY, VICTOR)
        self.snapshot(3, 3)
        self.check(3)
        self.assertEqual(self.review.counts["governor_ejections"], 1)
        self.assertIn(FIRST, self.review.flags[0])
        self.assertFalse(self.review.incomplete)

    def test_silent_callback_or_corrupt_snapshot_cannot_clear_review(self):
        self.snapshot(2, 1)
        self.snapshot(2, 1)
        self.court.read("CPLGOV 2 unknown".split(), self.review)
        self.court.read("CPLCOURT 3 2 1 unknown".split(), self.review)
        self.rows.append(f"2, Governor Assigned, {AMANI}, {KOREA}, {CITY}")
        self.check(3)
        self.assertTrue({"governor event count", "governor snapshot", "governor callback",
                         "Amani status", "governor coverage", "unresolved governor seat"}
                        <= self.review.incomplete)

    def test_seat_must_match_both_suzerainty_observations_and_the_draft(self):
        self.snapshot(2, 0)
        self.observed["leader.5"] = self.leaders[2]
        self.review.suzerainty.turns[2] = {MINOR: KOREA}
        self.check(2)
        self.assertIn("governor roster differs from draft", self.review.incomplete)
        self.assertIn("suzerain seat", self.review.incomplete)

    def test_old_ambiguous_governors_stay_under_review(self):
        self.rows.append(f"2, Governor Assigned, {AMANI}, {KOREA}, {CITY}")
        self.check(2)
        self.assertIn("duplicate civilization without governor seats", self.review.incomplete)

    def test_stripped_snapshots_are_detected_from_suzerain_seats(self):
        self.review.suzerainty.turns[2] = {MINOR: FIRST}
        self.check(2)
        self.assertIn("governor coverage", self.review.incomplete)
