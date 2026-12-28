"""Retain suspected violations and gaps in the private host observations."""

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_conduct, cpl_events  # noqa: E402

VICTOR = "LOC_GOVERNOR_THE_DEFENDER_NAME"
AMANI = "LOC_GOVERNOR_THE_AMBASSADOR_NAME"
MAYA = "CIVILIZATION_MAYA"
MINOR = "CIVILIZATION_HATTUSA"
CITY = "LOC_CITY_NAME_HATTUSA"


class EventTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name)
        self.minors = [MINOR] + [f"CIVILIZATION_TEST_{n}" for n in range(11)]
        self.capitals = {key.replace("CIVILIZATION_", "LOC_CITY_NAME_"): key for key in self.minors}
        self.game = cpl_conduct.Review(self.path)

    def record(self, name, lines):
        (self.path / name).write_text("\n".join(lines) + "\n", encoding="utf-8")

    def appoint(self, key, turn, unassign=False):
        first = f"Governor Assigned, {key}, {MAYA}, {CITY}"
        second = f"Governor Assigned, {key}, {MAYA}, LOC_CITY_NAME_CALAKMUL"
        if unassign:
            second = f"Governor Unassigned, {key}, {MAYA}, {CITY}"
        self.record("Governors.csv", ["Turn, EventType, GovernorName, Owner, City",
                                      "9, " + first, "10, " + second, f"{turn}, " + first])
        cpl_events.governors(self.game, self.capitals)

    def lead(self, turn, chief):
        states = ",".join(f"{minor}={chief if minor == MINOR else 'none'}" for minor in self.minors)
        return f"CPLLEAD {turn} 4 {states}"

    def test_rapid_returns_only_need_review_when_suzerainty_could_have_been_lost(self):
        for before, after, review in [(MAYA, "none", True), (MAYA, MAYA, False), ("none", "none", False),
                                      ("none", MAYA, False), ("unknown", MAYA, True)]:
            with self.subTest(before=before, after=after):
                self.game = cpl_conduct.Review(self.path)
                for turn, chief in ((10, before), (11, after)):
                    self.game.suzerainty.read(self.lead(turn, chief).split(), self.game)
                self.appoint(AMANI, 15)
                self.assertEqual(bool(self.game.flags), review)
                self.assertEqual(self.game.counts["quick_amani_returns"], 1)

    def test_recording_the_same_chief_at_turn_boundaries_cannot_hide_a_midturn_loss(self):
        for turn in (10, 11):
            self.game.suzerainty.read(self.lead(turn, "none").split(), self.game)
        for old, new in (("none", MAYA), (MAYA, "none")):
            self.game.suzerainty.read(f"CPLSHIFT 10 {MINOR} {old} {new}".split(), self.game)
        self.appoint(AMANI, 11, unassign=True)
        self.assertIn("Amani", self.game.flags[0])

    def test_the_sixth_turn_is_clear_and_an_unobserved_early_return_is_held(self):
        self.appoint(AMANI, 16)
        self.assertEqual(self.game.flags, [])
        self.appoint(AMANI, 12)
        self.assertIn("Amani", self.game.flags[0])

    def test_victor_same_turn_return_including_implicit_unassignment(self):
        for direct in (True, False):
            self.game = cpl_conduct.Review(self.path)
            self.appoint(VICTOR, 11, direct)
            self.assertEqual(self.game.flags, [])
            self.appoint(VICTOR, 10, direct)
            self.assertIn("Victor", self.game.flags[0])

    def test_cross_check_routes_by_origin_and_destination(self):
        self.record("Game_TradeManager.csv", [
            "Turn, Event, Origin City, Destination City, Attached Resource, Origin Yields",
            "4, Route Started, A, B", "4, Route Started, C, D",
            "5, Route Ended (Plundered), C, D", "5, Route Ended (Canceled), A, B",
            "6, Route Started, A, B", "8, Route Ended (War Declared), A, B",
            "9, Route Started, C, D", "10, Route Ended (War Declared), C, D",
            "11, Route Started, C, D", "12, Route Ended (City Destroyed), C, D",
            "13, Route Started, A, B", "34, Route Ended (Expired), A, B",
        ])
        cpl_events.routes(self.game)
        self.assertEqual(len(self.game.flags), 2)
        self.assertIn("turn 5", self.game.flags[0])
        self.assertIn("turn 10", self.game.flags[1])
        self.assertEqual(self.game.counts["routes_started"], 6)
        self.assertFalse(self.game.incomplete)

    def test_war_ending_a_city_state_route_needs_positive_continuous_ownership(self):
        def record(origin=CITY, target="LOC_CITY_NAME_PALENQUE", reason="War Declared"):
            self.record("Game_TradeManager.csv", [
                "Turn, Event, Origin City, Destination City",
                f"22, Route Started, {origin}, {target}",
                f"23, Route Ended ({reason}), {origin}, {target}",
            ])

        def observed():
            game = cpl_conduct.Review(self.path)
            for turn in (22, 23, 24):
                game.transfers.read(f"CPLWATCH {turn} 3 0".split(), game)
                game.suzerainty.read(self.lead(turn, "none").split(), game)
                game.holds[turn] = {key: str(8 + i) for i, key in enumerate(self.minors)}
            return game

        record()
        game = observed()
        cpl_events.routes(game, self.capitals)
        self.assertEqual(game.counts["independent_trader_wars"], 1)
        self.assertEqual(game.counts["routes_started"], 1)
        self.assertFalse(game.flags or game.incomplete)
        for change in [
                lambda g: g.holds[22].update({MINOR: "1"}),
                lambda g: g.holds[23].update({MINOR: "replaced"}),
                lambda g: g.holds[24].update({MINOR: "11"}),
                lambda g: g.holds.pop(24),
                lambda g: g.transfers.watch.pop(22),
                lambda g: g.transfers.watch.update({23: 1}),
                lambda g: g.transfers.read("CPLCITY 23 transfer 3 4".split(), g),
                lambda g: g.suzerainty.turns[23].update({MINOR: "gone"}),
                lambda g: g.suzerainty.changes[23, MINOR].append(("none", "gone")),
                lambda g: g.suzerainty.turns[22].update({MINOR: "unknown"})]:
            game = observed()
            change(game)
            cpl_events.routes(game, self.capitals)
            self.assertEqual(len(game.flags), 1)
            self.assertEqual(game.counts["independent_trader_wars"], 0)
        for kwargs in ({"reason": "Canceled"}, {"origin": "LOC_CITY_NAME_TIKAL", "target": CITY}):
            game = observed()
            record(**kwargs)
            cpl_events.routes(game, self.capitals)
            self.assertEqual(len(game.flags), 1)

    def test_malformed_or_missing_routes_and_governor_records(self):
        self.record("Game_TradeManager.csv", ["Turn, Event, Origin City, Destination City",
                                              "8, Route Ended (Expired), B, A"])
        cpl_events.routes(self.game)
        cpl_events.governors(self.game, self.capitals)
        self.assertEqual(self.game.incomplete, {"Governors.csv", "Game_TradeManager.csv"})

    def transfer_record(self, omit=(), extra=(), replace=None, removals=(), watched=None):
        lines = []
        for turn in range(2, 6):
            held = ",".join(f"{minor}={i + 8}" for i, minor in enumerate(self.minors))
            if turn == 4 and replace:
                held = held.replace(f"{MINOR}=8", f"{MINOR}={replace}")
            if turn not in omit:
                count = sum(t < turn for t, _ in removals) if watched is None else watched
                lines.append(f"CPLWATCH {turn} 3 {count}")
            lines.extend((self.lead(turn, "none"), f"CPLHOLD {turn} {held}", f"CPLFUNDS {turn} 8 8"))
            lines.extend(f"CPLCITY {turn} {row}" for t, row in removals if turn == t)
        self.record("Automation.log", lines + list(extra))
        self.record("City_BuildQueue.csv", ["Game Turn, City, Production Added"])
        self.record("Governors.csv", ["Turn, EventType, GovernorName, Owner, City"])
        self.record("Game_TradeManager.csv", ["Turn, Event, Origin City, Destination City"])
        self.game = cpl_conduct.Review(self.path)
        self.game.cities({"minors": ",".join(f"{name}@{i}:4" for i, name in enumerate(self.minors))}, 5)
        return self.game

    def test_major_removals_need_intact_minors_inside_and_around_every_event(self):
        snapshot = ",".join(f"{minor}={i + 8}" for i, minor in enumerate(self.minors))
        event = f"removed 4 524295 {snapshot}"
        result = self.transfer_record(removals=[(3, event), (3, event.replace("524295", "524296"))])
        self.assertFalse(result.incomplete)
        self.assertEqual(result.counts["verified_major_removals"], 2)
        self.assertEqual(result.counts["verified_turns_without_city_state_transfers"], 4)
        self.assertNotIn("verified_turns_without_transfers", result.counts)
        for changed in (event.replace("removed", "transfer"), event.replace("removed", "liberated"),
                        event.replace("4 524295", "8 524295"), event.replace("4 524295", "14 524295"),
                        event.replace("=8,", "=9,"), event.replace("=8,", "=4,"), event + ",EXTRA",
                        event.rsplit(",", 1)[0], "removed 4 524295", "removed 8 524295"):
            with self.subTest(event=changed):
                self.assertIn("Cultural_Identity.csv", self.transfer_record(removals=[(3, changed)]).incomplete)
        for options in ({"replace": "9"}, {"omit": [2]}, {"watched": 0}, {"watched": 1}):
            self.assertIn("Cultural_Identity.csv", self.transfer_record(removals=[(3, event)], **options).incomplete)
        self.assertIn("Cultural_Identity.csv", self.transfer_record(removals=[(5, event)]).incomplete)

    def test_no_transfer_log_requires_positive_coverage_of_all_twelve_holders(self):
        result = self.transfer_record()
        self.assertEqual(result.incomplete, set())
        self.assertEqual(result.counts["verified_turns_without_transfers"], 4)
        for kwargs in ({"omit": [3]}, {"replace": "1"}, {"replace": "empty"}, {"replace": "replaced"},
                       {"replace": "13"}, {"extra": ["CPLWATCH 5 3 0"]}, {"extra": ["CPLCITY 2 removed 8 42"]}):
            with self.subTest(kwargs=kwargs):
                self.assertIn("Cultural_Identity.csv", self.transfer_record(**kwargs).incomplete)

    def test_legacy_logs_keep_their_evidence_requirements(self):
        self.assertIn("Cultural_Identity.csv", self.transfer_record(omit=range(2, 6)).incomplete)
        self.record("Cultural_Identity.csv", ["wrong columns"])
        self.assertIn("Cultural_Identity.csv", self.transfer_record().incomplete)

    def test_liberation_and_inconsistent_coverage_are_never_silent(self):
        game = self.transfer_record(extra=("CPLCITY 4 liberated 8 42", "CPLSHIFT 0 broken", "CPLCITY 8 busy"))
        self.assertIn("liberation", game.flags[0])
        self.assertIn("suzerainty evidence", game.incomplete)
        self.assertIn("city transfer event", game.incomplete)


if __name__ == "__main__":
    unittest.main()
