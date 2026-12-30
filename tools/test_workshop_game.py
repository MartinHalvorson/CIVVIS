"""No credit for a missing AI turn, duplicate replan, stale module or fallback."""
from pathlib import Path
import re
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
    def test_a_turn_may_end_by_itself_only_when_the_mod_let_the_seat_go(self):
        quiet = seat().replace("presses=1", "presses=0 quiet")
        self.assertEqual(game.inspect((START + quiet).splitlines(), MODULE, [1], 1)["without_switch"], 1)
        self.assertEqual(game.inspect((START + seat()).splitlines(), MODULE, [1], 1)["without_switch"], 0)
        for close in ("presses=0", "presses=1 quiet"):
            with self.subTest(close=close), self.assertRaises(ValueError):
                game.inspect((START + seat().replace("presses=1", close)).splitlines(), MODULE, [1], 1)

    def test_tactics_come_from_the_loaded_planner(self):
        for choice in ("standard", "experimental"):
            mode = "CIVVIS_SOLO tactics " + choice + "\n"
            report = game.inspect((START + mode + seat()).splitlines(), MODULE, [1], 1)
            self.assertIs(report["live_rules"], choice == "experimental")
            for bad in (START + mode + mode + seat(), START + seat() + mode,
                        START + mode.replace(choice, "other") + seat()):
                with self.assertRaisesRegex(ValueError, "tactical profile"):
                    game.inspect(bad.splitlines(), MODULE, [1], 1)

    def test_trial_is_isolated_from_a_subscribed_copy(self):
        rounds = START + seat(follow=True) + seat(3, first=False) + seat(1, 8, False) + seat(3, 8, False)
        expected = dict(module=MODULE, seats=[1, 3], first=7, last=8, turns=4, without_switch=0, decisions=5,
                        replans=1, seen=15, reported_applied=10, refused=5,
                        queued=0, queue_applied=0, queue_refused=0, queue_released=0, pace=[])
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

    def test_pace_is_the_mean_turn_of_all_seats_by_what_it_waited_for(self):
        def spent(who, turn, looks, *seconds, frames, work):
            names = ("board", "thinking", "orders", "last", "closing")
            return (f"CIVVIS_SOLO time seat={who} turn={turn} looks={looks} "
                    + " ".join(f"{name}={value:.3f}" for name, value in zip(names, seconds))
                    + f" frames={frames} work={work}\n")

        slow = spent(1, 20, 3, 0.25, 1.5, 0.75, 0.5, 1, frames=100, work=30000)
        # A seat's line comes with the frame after its turn: the next seat has opened by then.
        rounds = (seat(1, 20) + seat(3, 20, False).replace("CIVVIS_SOLO .\n", slow)
                  + spent(3, 20, 1, 0.75, 0.5, 0, 0.5, 1, frames=35, work=14000)
                  + seat(1, 21, False) + seat(3, 21, False)
                  + spent(3, 21, 0, 0.5, 0, 0, 0, 0.5, frames=0, work=0))
        report = game.inspect((START + rounds).splitlines(), MODULE, [1, 3], 2)
        self.assertEqual(report["pace"], [
            dict(turns="1-20", rivals=2, looks=2, board_s=0.5, thinking_s=1, orders_s=0.375, last_s=0.5,
                 closing_s=1, frames_per_s=20, work_per_s=22000),
            dict(turns="21-40", rivals=1, looks=0, board_s=0.5, thinking_s=0, orders_s=0, last_s=0,
                 closing_s=0.5, frames_per_s=0, work_per_s=None)])
        for bad in (slow + slow, slow.replace("seat=1", "seat=2"), slow.replace("board=0.250", "board=-0.25"),
                    slow.replace(" frames=100", "")):
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "times of"):
                game.inspect((START + rounds.replace(slow, bad)).splitlines(), MODULE, [1, 3], 2)

    def test_reads_the_line_of_times_the_controller_writes(self):
        source = Path(__file__).resolve().parent / "civ6_control/mod/CivvisSoloEmbedded.lua"
        line = re.search(r'"CIVVIS_SOLO (time [^"]+)\\n"', source.read_text(encoding="utf-8"))[1]
        self.assertTrue(game.TIME.fullmatch(line.replace("%d", "12").replace("%.3f", "0.125")), line)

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
