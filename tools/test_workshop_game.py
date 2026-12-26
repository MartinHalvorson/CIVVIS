"""No credit for a missing AI turn, duplicate replan, stale module or fallback."""
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_game as game  # noqa: E402


MODULE = "bd" * 32
START = f"CIVVIS_SOLO embedded ready\nCIVVIS_SOLO module {MODULE}\n"


def seat(who=1, turn=7, first=True, follow=False):
    active = "CIVVIS_SOLO embedded active\n" if first else ""
    tag = f"seat={who} turn={turn}"
    receipt = f"CIVVIS_SOLO decided {tag} frame=0 seen=3 applied=2 refused=1 queued=0\n"
    return (f"CIVVIS_SOLO open {tag} human=true\nCIVVIS_SOLO .\n" + active + receipt
            + (receipt.replace("frame=0", "frame=2") if follow else "")
            + f"CIVVIS_SOLO close human=false {tag} why=agent presses=1\n")


class Receipts(unittest.TestCase):
    def test_trial_is_isolated_from_a_subscribed_copy(self):
        rounds = START + seat(follow=True) + seat(3, first=False) + seat(1, 8, False) + seat(3, 8, False)
        expected = dict(module=MODULE, seats=[1, 3], first=7, last=8, turns=4, decisions=5,
                        replans=1, seen=15, reported_applied=10, refused=5,
                        queued=0, queue_applied=0, queue_refused=0, queue_released=0)
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "CivvisPlanner.lua").write_text(f'-- generated\nlocal image={{module="{MODULE}"}}\n')
            log = root / "Automation.log"
            log.write_text("CIVVIS_SOLO embedded time limit\n" + rounds.replace("CIVVIS_", "CIVTRY_"))
            self.assertEqual(game.verify(root, log, [3, 1], 2, trial=True), expected)
            with self.assertRaisesRegex(ValueError, "time limit"):
                game.verify(root, log, [1, 3], 2)
            (root / "CivvisPlanner.lua").write_text("-- missing")
            with self.assertRaisesRegex(ValueError, "module"):
                game.verify(root, log, [1, 3], 2, trial=True)

    def test_cumulative_reports_cover_a_strike_and_do_not_recount_a_found(self):
        # Five-seat trial. On seat 3 the settler first failed off site,
        # then founded after walking. On seat 4 the warrior's strike
        # followed its walk. A second drain repeated both queue reports.
        def delayed(who, turn, refused):
            record = seat(who, turn, follow=True)
            tag = f"seat={who} turn={turn}"
            queue = f"CIVVIS_SOLO queue {tag} queued=1 applied=1 refused=0 released=0"
            return (record.replace("seen=3 applied=2 refused=1 queued=0",
                                   f"seen=5 applied=4 refused={refused} queued=1\n{queue}", 1)
                    .replace("frame=2 seen=3 applied=2 refused=1 queued=0",
                             f"frame=1 seen=2 applied=2 refused=0 queued=1\n{queue}"))

        for who, turn, refused in [(3, 1, 1), (4, 4, 0)]:
            body = START + delayed(who, turn, refused)
            result = game.inspect(body.splitlines(), MODULE, [who], 1)
            self.assertEqual((result["seen"], result["reported_applied"], result["refused"]),
                             (7, 6, refused))
            self.assertEqual((result["queued"], result["queue_applied"], result["queue_refused"]),
                             (1, 1, 0))

    def test_require_settled_queue_totals_including_refusals(self):
        first = "CIVVIS_SOLO queue seat=1 turn=7 queued=1 applied=0 refused=1 released=0"
        second = "CIVVIS_SOLO queue seat=1 turn=7 queued=2 applied=1 refused=1 released=0"
        body = (START + seat(follow=True)).replace("refused=1 queued=0", "refused=0 queued=1\n" + first, 1)
        body = body.replace("refused=1 queued=0", "refused=0 queued=2\n" + second)
        report = game.inspect(body.splitlines(), MODULE, [1], 1, require_queue=True)
        self.assertEqual((report["queued"], report["queue_applied"], report["queue_refused"]), (2, 1, 1))
        for case in (
            body.replace(second, ""), body.replace(first, first.replace("turn=7", "turn=6")),
            body.replace(first, first.replace("seat=1", "seat=2")),
            body.replace(second, second.replace("refused=1", "refused=0")),
            body.replace(second, second.replace("applied=1 refused=1", "applied=2 refused=0")),
            body.replace("refused=0 queued=2", "refused=0 queued=1"),
            body.replace("queued=1", "", 1), body.replace(first, "CIVVIS_SOLO queue bad"),
        ):
            with self.subTest(case=case), self.assertRaises(ValueError):
                game.inspect(case.splitlines(), MODULE, [1], 1, require_queue=True)

    def test_released_reserves_and_turn_over_are_never_successes(self):
        queued = seat().replace("refused=1 queued=0", "refused=0 queued=1")
        receipt = "CIVVIS_SOLO queue seat=1 turn=7 queued=1 applied=0 refused=0 released=1\n"
        released = queued.replace("CIVVIS_SOLO close", receipt + "CIVVIS_SOLO close")
        result = game.inspect((START + released).splitlines(), MODULE, [1], 1)
        self.assertEqual((result["queue_applied"], result["queue_released"]), (0, 1))
        rollover = receipt.replace("refused=0 released=1", "refused=1 released=0")
        following = seat(turn=8, first=False).replace("CIVVIS_SOLO decided", rollover + "CIVVIS_SOLO decided")
        result = game.inspect((START + queued + following).splitlines(), MODULE, [1], 2)
        self.assertEqual((result["queue_applied"], result["queue_refused"]), (0, 1))

    def test_only_historical_analysis_accepts_logs_before_queue_receipts(self):
        body = (START + seat()).replace(" queued=0", "").replace("refused=1", "refused=0")
        report = game.inspect(body.splitlines(), MODULE, [1], 1)
        self.assertIsNone(report["queue_applied"])
        self.assertIsNone(report["queue_refused"])
        self.assertEqual(report["reported_applied"], 2)
        with self.assertRaisesRegex(ValueError, "queue counters"):
            game.inspect(body.splitlines(), MODULE, [1], 1, require_queue=True)

    def test_incomplete_inconsistent_or_fallback_games_fail(self):
        body = START + seat(follow=True)
        for case in (
            "", START, body + body, body + seat(1, 9, False),
            body + "CIVVIS_SOLO embedded invalid decision\n", body.replace(MODULE, "b" * 64),
            body.replace("CIVVIS_SOLO embedded active\n", ""), body.replace("why=agent", "why=planner"),
            body.replace("seat=1 turn=7 frame=2", "seat=2 turn=7 frame=2"),
            body.replace("frame=2", "frame=0"), body.replace("frame=0", "frame=1"),
            body.replace("human=true", "human=false"), body.replace("presses=1", "presses=0"),
            body.replace("seen=3", "seen=0"), body + seat(first=False), body.split("CIVVIS_SOLO close")[0],
            body.replace("CIVVIS_SOLO decided", "another event"),
            body.replace("turn=7 why", "turn=6 why"), body + seat(1, 6, False),
            body + seat(3, 8, False),
        ):
            with self.subTest(case=case), self.assertRaises(ValueError):
                game.inspect(case.splitlines(), MODULE, [1], 1)

    def test_all_expected_turns_and_seats_are_required(self):
        for seats, minimum in (([], 1), ([1, 2], 1), ([1], 2), ([1, 1], 1), ([0], 1), ([1], 0)):
            with self.subTest(seats=seats, minimum=minimum), self.assertRaises(ValueError):
                game.inspect((START + seat()).splitlines(), MODULE, seats, minimum)
        with self.assertRaisesRegex(ValueError, "missing a CIVVIS"):
            game.inspect((START + seat() + seat(3, first=False) + seat(1, 8, False)).splitlines(),
                         MODULE, [1, 3], 2)


if __name__ == "__main__":
    unittest.main()
