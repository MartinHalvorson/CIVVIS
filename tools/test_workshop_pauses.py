"""Offline evidence from a mixed or interrupted Single Player log."""
import unittest

import workshop_game
import workshop_pauses as pauses


def trace(*entries):
    return ["CIVVIS_SOLO " + s + "\n" for s in entries]


def opened(seat, turn, human="true"):
    return f"open seat={seat} turn={turn} human={human}"


def decision(seat, turn, frame=0):
    return f"decided seat={seat} turn={turn} frame={frame} seen=4 applied=2 refused=1 queued=1"


def closed(seat, turn, why="agent"):
    return f"close human=false seat={seat} turn={turn} why={why} presses=1"


def timing(seat, turn, seconds):
    return (f"time seat={seat} turn={turn} looks=2 board=0.020 thinking={seconds:.3f} "
            "orders=0.230 last=0.321 closing=0.030 frames=705 work=45000")


class Pauses(unittest.TestCase):
    def test_missing_handoff_does_not_borrow_another_rivals_reply(self):
        lines = trace("embedded ready", "embedded missed turn", opened(1, 42, "false"),
                      closed(1, 42, "planner"), opened(2, 42), decision(2, 42), closed(2, 42),
                      opened(1, 43), decision(1, 43), closed(1, 43))
        row, = pauses.inspect(lines)["sessions"]
        self.assertEqual(row["seats"][1]["unmarked"], [42])
        self.assertEqual(row["seats"][2]["dispatches"], 1)
        self.assertEqual(row["notices"][0]["reason"], "missed turn")
        self.assertIsNone(row["notices"][0]["seat"])
        self.assertEqual(row["seats"][1]["last_dispatch"], 43)

    def test_global_limit_after_two_looks_preserves_evidence_beyond_failure(self):
        lines = trace("embedded ready", opened(2, 91), "embedded active", decision(2, 91),
                      decision(2, 91, 1), "embedded time limit", closed(2, 91, "planner"),
                      timing(2, 91, 120.5), opened(4, 91, "false"))
        session, = pauses.inspect(lines)["sessions"]
        notice, = session["notices"]
        self.assertEqual((notice["seat"], notice["turn"], notice["dispatches"]), (2, 91, 2))
        self.assertEqual(notice["scope"], "planner")
        self.assertEqual(session["seats"][2]["slowest"]["thinking_s"], 120.5)
        self.assertEqual(session["seats"][4]["unmarked"], [91])
        self.assertTrue(session["seats"][4]["unfinished"])
        with self.assertRaises(ValueError):
            workshop_game.inspect(lines, "a" * 64, [2, 4], 1)

    def test_retry_date_is_not_a_dispatch(self):
        lines = trace("embedded ready", opened(4, 100), "embedded time limit seat=4 turn=100 again=101",
                      closed(4, 100, "planner"), opened(5, 100), decision(5, 100), closed(5, 100),
                      opened(4, 101), decision(4, 101), closed(4, 101), opened(4, 102),
                      "embedded time limit seat=4 turn=102 again=110", closed(4, 102, "planner"),
                      "embedded ready", opened(4, 110), decision(4, 110), closed(4, 110))
        before, after = pauses.inspect(lines)["sessions"]
        first, second = before["notices"]
        self.assertEqual(first["scope"], "seat")
        self.assertEqual(first["next_dispatch"], 101)
        self.assertEqual(second["retry"], 110)
        self.assertIsNone(second["next_dispatch"])
        self.assertEqual(after["seats"][4]["last_dispatch"], 110)

    def test_untrusted_text_and_repeated_receipts(self):
        lines = ["CIVVISJSON privateboard", "CIVTRY_SOLO embedded ready"] + trace(
            opened(1, 4), decision(1, 4), decision(1, 4), decision(2, 4), "embedded privateboard",
            "time " + "9" * 10000, closed(1, 4, "privateboard"), timing(1, 4, 2), timing(1, 4, 3))
        report = pauses.inspect(lines)
        only, = report["sessions"]
        self.assertNotIn("privateboard", str(report))
        self.assertEqual(only["seats"][1]["dispatches"], 1)
        self.assertGreaterEqual(only["unreadable"], 5)
        self.assertEqual(only["seats"][1]["slowest"]["thinking_s"], 2)

    def test_a_reply_is_not_a_successful_handoff(self):
        lines = trace(opened(3, 5), decision(3, 5), closed(3, 5).replace("human=false", "human=true"),
                      opened(2, 6), closed(2, 6), opened(3, 6), opened(2, 7))
        row, = pauses.inspect(lines)["sessions"]
        self.assertEqual(row["seats"][3]["still_marked"], [5])
        self.assertEqual(row["seats"][3]["unfinished"], [6])
        self.assertEqual(row["seats"][2]["closed_without_reply"], [6])
        self.assertEqual(row["seats"][2]["unfinished"], [7])

    def test_no_game_and_cutoff_before_open(self):
        with self.assertRaises(ValueError):
            pauses.inspect(["CIVVISJSON privateboard", "CIVVIS_SOLO ."])
        result, = pauses.inspect(trace("embedded time limit"))["sessions"]
        row, = result["notices"]
        self.assertIsNone(row["turn"])
        self.assertIsNone(row["seat"])

    def test_trial_prefix_and_switch_to_earlier_save(self):
        lines = trace("embedded ready", opened(1, 80), decision(1, 80), closed(1, 80),
                      opened(1, 78), decision(1, 78), closed(1, 78))
        with self.assertRaises(ValueError):
            pauses.inspect(lines, trial=True)
        before, after = pauses.inspect(lines)["sessions"]
        self.assertEqual(before["seats"][1]["last_dispatch"], 80)
        self.assertEqual(after["seats"][1]["last_dispatch"], 78)


if __name__ == "__main__":
    unittest.main()
