"""Exercise the two sides of the recorded-order comparison without a game install."""
from __future__ import annotations

import gzip
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_lab_match as match  # noqa: E402


class Match(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.binary = self.root / "worker"
        self.binary.write_bytes(b"lab")
        self.record = dict(valid=True, label="fixture", player_profile=True, binary_sha256=match.sha256_file(self.binary),
                           victory="science", forced=["a"], turns=2, until=2)
        self.events = self.root / "events.jsonl"
        self.trace = self.root / "decisions.jsonl"
        self.engine = mock.Mock()
        self.frames = [(1, 0), (1, 1), (2, 0)]
        self.orders = [dict(kind="unit", subject=89, verb="MOVE_TO", x=5, y=13)]
        self.boards = [dict(kind="seat", local_player=0)]
        self.replies = []
        for turn, frame in self.frames:
            self.boards.append(dict(kind="state", turn=turn, frame=frame))
            self.replies.append(dict(run="fixture", binary_on_disk_sha256=self.record["binary_sha256"],
                                     decision=dict(turn=turn, frame=frame), orders=self.orders))
        self.boards.append(dict(kind="state", turn=3, terminal_snapshot=True))
        for row in self.boards:
            row["run"] = "fixture"

    @staticmethod
    def send(header, data):
        return f"{header['turn']}\t{header['frame']}\t1\nunit\t89\tMOVE_TO\t5\t13\n".encode()

    def write(self):
        self.events.write_bytes(b"".join(json.dumps(row).encode() + b"\n" for row in self.boards))
        self.trace.write_bytes(b"".join(json.dumps(row).encode() + b"\n" for row in self.replies))

    def run_match(self):
        self.write()
        self.engine.ask.side_effect = self.send
        return match.compare(self.engine, self.events, self.trace, self.record)

    def test_game_and_replan_in_one_session(self):
        self.boards.insert(2, dict(kind="orders", frame=0, turn=1))
        result = self.run_match()
        self.assertEqual((result["turns"], result["frames"], result["replans"], result["orders"]), (2, 3, 1, 3))
        self.engine.start_match.assert_called_once_with(0)
        calls = self.engine.ask.call_args_list
        self.assertEqual(len(calls), 3)
        self.assertEqual(calls[1].args[0], dict(seat=0, turn=1, frame=1, plan="science", format="tsv"))
        self.assertEqual([json.loads(row)["kind"] for row in calls[1].args[1].splitlines()], ["orders", "state"])

    def test_compare_archive_and_report_inputs(self):
        self.write()
        self.engine.ask.side_effect = self.send
        (self.root / "seat.json").write_text(json.dumps(self.record))
        with gzip.open(self.root / "events.jsonl.gz", "wb") as f:
            f.write(self.events.read_bytes())
        with mock.patch.object(match.planner, "live_profiles", return_value={"science": ["a"]}), \
                mock.patch("workshop_trial.tested_files", return_value={"package_sha256": "tested"}), \
                mock.patch.object(match.planner, "PackagedPlanner") as factory:
            factory.return_value.__enter__.return_value = self.engine
            result = match.verify(self.root, self.root, self.binary)
        self.assertEqual(result["tested"]["events_sha256"], match.sha256_file(self.events))
        self.assertEqual(result["tested"]["package_sha256"], "tested")
        self.assertEqual(result["decisions_sha256"], match.sha256_file(self.trace))

    def test_archive_requires_a_matching_lab_seat_before_the_first_board(self):
        source = self.root / "events.jsonl.gz"
        for rows in [self.boards[1:], self.boards + self.boards, [dict(self.boards[0], local_player=False)],
                     self.boards[:1] + [dict(self.boards[1], run="another")],
                     self.boards[:1] + [dict(self.boards[1], frame=False)]]:
            source.write_bytes(gzip.compress(b"".join(json.dumps(row).encode() + b"\n" for row in rows)))
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                match.unpack(source, self.events, "fixture")

    def test_profile_must_match_the_recorded_arm(self):
        with mock.patch.object(match, "player_tags", return_value=["a"]):
            self.assertEqual(match.check_profile(self.record, self.binary), "science")
            for k, value in [("valid", False), ("player_profile", None), ("binary_sha256", "other"), ("forced", ["b"])]:
                with self.subTest(k=k), self.assertRaises(ValueError):
                    match.check_profile(dict(self.record, **{k: value}), self.binary)
        for tags in ([], ["a", "a"]):
            with mock.patch.object(match.planner, "live_profiles", return_value={"science": tags}), \
                    self.assertRaises(ValueError):
                match.player_tags(self.binary, "science")

    def test_order_differences_are_located_in_the_played_turn(self):
        for changed in ([], [dict(self.orders[0], x=4)], self.orders * 2):
            self.replies[1]["orders"] = changed
            with self.subTest(changed=changed), self.assertRaisesRegex(ValueError, "turn 1, frame 1, row"):
                self.run_match()

    def test_no_substitute_worker_label_or_frame(self):
        row = self.replies[1]
        for k, changed in [("run", "next"), ("binary_on_disk_sha256", "other"), ("decision", dict(turn=1, frame=2)),
                           ("decision", dict(turn=1, frame=True))]:
            self.replies[1] = dict(row, **{k: changed})
            with self.subTest(k=k), self.assertRaisesRegex(ValueError, "worker, run or board"):
                self.run_match()

    def test_missing_and_extra_decisions(self):
        extra = self.replies.pop()
        with self.assertRaisesRegex(ValueError, "missing recorded"):
            self.run_match()
        self.replies.extend((extra, extra))
        with self.assertRaisesRegex(ValueError, "unmatched"):
            self.run_match()

    def test_real_result_may_interrupt_a_turn(self):
        self.record["turns"] = 1
        with self.assertRaisesRegex(ValueError, "unexplained"):
            self.run_match()
        self.record["outcome"] = dict(turn=2)
        self.assertEqual(self.run_match()["frames"], 3)

    def test_a_missing_opening_or_a_late_cut_is_an_error(self):
        self.boards.pop(1)
        self.replies.pop(0)
        with self.assertRaisesRegex(ValueError, "opening"):
            self.run_match()
        self.boards.pop(1)
        self.replies.pop(0)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            self.run_match()

    def test_foreign_seat_cannot_supply_a_board(self):
        self.boards[0]["local_player"] = 1
        with self.assertRaisesRegex(ValueError, "seat"):
            self.run_match()


if __name__ == "__main__":
    unittest.main()
