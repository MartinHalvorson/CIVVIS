"""Decision-board evidence for private Premier combat reviews."""

import gzip
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_stacks as audit  # noqa: E402


def unit(uid, role="MELEE", x=5, y=5):
    return dict(id=uid, x=x, y=y, kind="UNIT_TEST", **{"class": "PROMOTION_CLASS_" + role})


def board(turn=5, frame=0, **changes):
    state = dict(kind="state", run="native", turn=turn, frame=frame, cities=[dict(x=5, y=5)],
                 units=[unit(16), unit(5, "RANGED")], rivals=[dict(at_war=True, units=[unit(19, x=8)])])
    state.update(changes)
    return state


def native(*frames, wrap=False):
    rows = [dict(kind="tiles", width=14), *frames]
    return audit.review(((0, e) for e in rows), wrap)


class CombatOpenings(unittest.TestCase):
    def test_opening_is_once_and_only_the_last_look_is_compared(self):
        a = board()
        b = board(frame=1)
        c = board(frame=2, units=[unit(16), unit(7, "RANGED")])
        result = native(a, b, c, board(6))
        self.assertEqual((result["frames"], result["openings"], result["threatened"]), (4, 2, 2))
        first, second = result["review"]
        self.assertEqual(first["units"], [5, 16])
        self.assertTrue(first["on_site"])
        self.assertIs(first["still_together"], False)
        self.assertIsNone(second["still_together"])
        self.assertTrue(native(a, b)["review"][0]["still_together"])
        self.assertFalse(native(board(units=[]), b)["review"])

    def test_naval_support_and_religious_groups_are_distinct(self):
        ships = [unit(10, "NAVAL_MELEE"), unit(11, "NAVAL_RANGED")]
        support = [unit(12, "SUPPORT"), unit(13, "SUPPORT")]
        religious = [unit(14, "APOSTLE"), dict(kind="UNIT_MISSIONARY", x=5, y=5, id=15)]
        ignored = [unit(16, "AIR_BOMBER"), unit(17, "AIR_FIGHTER"), unit(18, "SPY")]
        self.assertEqual(native(board(units=[unit(1), ships[0], support[0], religious[0]] + ignored))["review"], [])
        combined = native(board(units=ships + support + religious + ignored))
        self.assertEqual([g["layer"] for g in combined["review"]], ["naval", "religious", "support"])

    def test_war_and_range_are_both_required(self):
        for enemy in (dict(at_war=False, units=[unit(8)]), dict(at_war=True, units=[unit(8, x=9)]),
                      dict(at_war=True, units=[unit(8, "SUPPORT")]), dict(at_war=True, units=[])):
            self.assertFalse(native(board(rivals=[enemy]))["review"])
        self.assertFalse(native(board(units=[unit(1, x=10), unit(2, x=10)]))["review"])
        minor = dict(at_war=True, units=[unit(8, "NAVAL_RANGED")])
        self.assertTrue(native(board(rivals=[], minors=[minor]))["review"])

    def test_odd_even_and_wrapped_coordinates(self):
        for pos in ((7, 8), (4, 8), (7, 2), (4, 2)):
            self.assertTrue(audit.close((5, 5), pos, None), pos)
            self.assertTrue(audit.close(pos, (5, 5), None), pos)
        self.assertFalse(audit.close((5, 4), (7, 7), None))
        self.assertTrue(audit.close((5, 4), (3, 7), None))
        a = board(cities=[dict(x=0, y=5)], rivals=[dict(at_war=True, units=[unit(8, x=11)])],
                  units=[unit(1, x=0), unit(2, x=0)])
        self.assertTrue(native(a, wrap=True)["review"])
        self.assertFalse(native(a)["review"])

    def test_unique_district_and_unfinished_district(self):
        district = dict(x=6, y=5, type="DISTRICT_THANH", complete=True)
        a = board(cities=[dict(x=9, y=8, districts=[district])])
        for kind in audit.BASES:
            district["type"] = kind
            item, = native(a)["review"]
            self.assertFalse(item["on_site"])
            self.assertEqual(item["facility"], kind)
        district["complete"] = False
        self.assertFalse(native(a)["review"])

    def test_no_combat_class_invented(self):
        a = board(units=[unit(1), dict(id=2, x=5, y=5, kind="UNIT_MODDED", combat=20)])
        report = native(a)
        self.assertEqual(report["unclassified_own_combat"], 1)
        self.assertFalse(report["review"])

    def test_victory_snapshot_is_not_a_second_opening(self):
        terminal = board(197, terminal_snapshot=True)
        result = native(board(197), board(197, 1), terminal)
        self.assertEqual((result["frames"], result["openings"], len(result["review"])), (2, 1, 1))
        with self.assertRaisesRegex(ValueError, "no opening boards"):
            native(terminal)
        with self.assertRaisesRegex(ValueError, "final scoreboard"):
            native(board(197), terminal, board(198))

    def test_invalid_records_cannot_report_an_empty_review(self):
        for frames in [(), (board(frame=1),), (board(), board()), (board(), board(frame=2)),
                       (board(7), board(3)), (board(), board(6, run="different")),
                       (board(units=[unit(1), unit(1)]),)]:
            with self.subTest(frames=frames), self.assertRaises(ValueError):
                native(*frames)
        with self.assertRaisesRegex(ValueError, "initial tiles"):
            audit.review([(1, board())], True)
        with self.assertRaisesRegex(ValueError, "inconsistent map"):
            native(board(), dict(kind="tiles", width=19))

    def test_workshop_seats_stay_independent(self):
        def capture(seat, frame, **changes):
            header = dict(format="tsv", seat=seat, frame=frame, turn=5)
            header.update(changes)
            b = board(frame=frame, run=f"embedded-p{seat}")
            if seat == 2:
                b["rivals"] = []
            lines = [header, dict(kind="tiles", width=14), b]
            return [seat, "\n".join(map(json.dumps, lines)) + "\n", ""]

        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "sample.jsonl.gz"

            def check(*rows):
                with gzip.open(path, "wt") as target:
                    for row in [dict(seats=[1, 2], frames=3), *rows]:
                        print(json.dumps(row), file=target)
                return audit.review(audit.recordings(path, True), True)

            one, two, end = capture(1, 0), capture(2, 0), capture(1, 1)
            report = check(one, two, end)
            item, = report["review"]
            self.assertEqual((item["seat"], report["threatened"]), (1, 1))
            self.assertTrue(item["still_together"])
            for rows in [(one, two), (one, two, capture(1, 1, turn=6)),
                         (one, two, [2, end[1], ""]), (one, two, capture(1, 1, format="other"))]:
                with self.assertRaises(ValueError):
                    check(*rows)


if __name__ == "__main__":
    unittest.main()
