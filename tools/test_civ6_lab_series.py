"""A pinned series of lab games. No installed game is needed: a stand-in writes each game's report."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_lab_seat as seat  # noqa: E402
import civ6_lab_series as series  # noqa: E402
from civ6_lab_series import lab  # noqa: E402

WIN = dict(kind="victory", won=True, victory_type="VICTORY_RELIGIOUS", turn=150)
LOSS = dict(kind="victory", won=False, victory_type="VICTORY_TECHNOLOGY", turn=185)
DEAD = dict(kind="defeat", ours=True, turn=80)


class Series(unittest.TestCase):
    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name).resolve()
        for target, value in [("LAB", self.root), ("open_games", lambda: {})]:
            self.enterContext(mock.patch.object(lab, target, value))
        self.enterContext(mock.patch.object(series.brain, "local_revision", return_value="abc"))
        self.enterContext(mock.patch.object(sys, "platform", "darwin"))
        self.enterContext(mock.patch.object(series.signal, "signal"))
        self.commands: list[list[str]] = []
        self.ends: dict[tuple[str, str], list] = {}
        for build in ("old", "new"):
            (self.root / build).write_text(build)

    def game(self, command: list[str], start_new_session: bool) -> mock.Mock:
        """The seat runner, without Civilization VI: its parser, and the report it would leave."""
        self.assertTrue(start_new_session)
        self.commands.append(command)
        value = {key: command[command.index(key) + 1] for key in command if key.startswith("--")}
        start, label = command[2], value["--label"]
        end = (self.ends.get((start, label)) or [LOSS]).pop(0)
        if end is not None:
            folder = self.root / "out" / "seats" / start / label
            folder.mkdir(parents=True)
            (folder / "seat.json").write_text(json.dumps(dict(
                start=start, label=label, leader=value["--leader"], victory=value["--victory"], until=250, checkout="abc",
                victories_off=seat.victories_off(value["--victories-off"]) if "--victories-off" in value else [],
                binary_sha256=series.sha256_file(Path(value["--bin"])), valid=isinstance(end, dict),
                outcome=end if isinstance(end, dict) else None, **({} if isinstance(end, dict) else {"error": end}))))
        return mock.Mock(wait=lambda: 0, poll=lambda: 0)

    def run_series(self, *words: str) -> tuple[int, str]:
        said = io.StringIO()
        with mock.patch.object(series.subprocess, "Popen", self.game), contextlib.redirect_stdout(said):
            code = series.main(["play", "s", *words])
        return code, said.getvalue()

    def new(self, *words: str) -> tuple[int, str]:
        return self.run_series("--arm", f"base={self.root / 'old'}", "--arm", f"change={self.root / 'new'}", *words)

    def refused(self, *words: str) -> str:
        said = io.StringIO()
        with contextlib.redirect_stderr(said), self.assertRaises(SystemExit):
            self.run_series(*words)
        return said.getvalue()

    def test_every_start_goes_to_both_builds_with_one_leader_and_the_same_rules(self):
        code, _ = self.new("--games", "4", "--leaders", "LEADER_A,LEADER_B", "--victory", "religious",
                           "--victories-off", "VICTORY_DIPLOMATIC")
        self.assertEqual(code, 0)
        dealt = [(c[2], c[c.index("--label") + 1], c[c.index("--leader") + 1]) for c in self.commands]
        self.assertEqual(dealt[:4], [("s-001", "base", "LEADER_A"), ("s-001", "change", "LEADER_A"),
                                     ("s-002", "change", "LEADER_B"), ("s-002", "base", "LEADER_B")])
        self.assertEqual(len(set(dealt)), 8)
        self.assertTrue(all(c[c.index("--victories-off") + 1] == "VICTORY_DIPLOMATIC" for c in self.commands))

    def test_the_seat_runner_takes_the_command(self):
        self.new("--games", "1", "--victories-off", "VICTORY_DIPLOMATIC,VICTORY_RELIGIOUS")
        with mock.patch.object(lab, "require_notice", side_effect=InterruptedError), self.assertRaises(InterruptedError), \
                mock.patch.object(seat.os, "access", return_value=True):
            seat.main(self.commands[0][2:])

    def test_the_table_counts_wins_and_compares_start_by_start(self):
        self.ends = {("s-001", "base"): [LOSS], ("s-001", "change"): [WIN], ("s-002", "base"): [DEAD], ("s-002", "change"): [WIN],
                     ("s-003", "base"): [WIN], ("s-003", "change"): [WIN], ("s-004", "base"): [WIN], ("s-004", "change"): [LOSS]}
        self.new("--games", "4")
        found = series.report(series.load_plan("s"))
        self.assertEqual([(row["games"], row["wins"]) for row in found["arms"].values()], [(4, 2), (4, 3)])
        self.assertEqual(found["arms"]["base"]["lost_to"], {"Technology": 1, "eliminated": 1})
        self.assertEqual(found["pairs"], {"change": dict(starts=4, gains=2, losses=1, p=1.0)})
        with contextlib.redirect_stdout(io.StringIO()) as said:
            series.main(["read", "s"])
        self.assertIn("won 2 that base lost, lost 1 that it won", said.getvalue())

    def test_a_series_goes_on_with_the_builds_it_began_with(self):
        self.ends = {("s-001", "change"): [None]}
        code, said = self.new("--games", "2")
        self.assertEqual((code, len(self.commands)), (1, 2))
        self.assertIn("3 games not played yet", said)
        (self.root / "old").write_text("rebuilt")
        code, said = self.run_series()
        self.assertEqual((code, len(self.commands)), (0, 5))
        self.assertNotIn("left out", said)
        self.run_series()
        self.assertEqual(len(self.commands), 5)

    def test_a_broken_game_is_played_again_then_named(self):
        self.ends = {("s-001", "base"): ["crash", WIN], ("s-001", "change"): ["crash"] * 9}
        code, said = self.new("--games", "1")
        self.assertEqual((code, len(self.commands)), (1, 2 + series.TRIES))
        self.assertIn("left out: s-001 change: crash", said)
        self.assertEqual(series.report(series.load_plan("s"))["arms"]["base"]["wins"], 1)
        self.run_series()
        self.assertEqual(len(self.commands), 2 + series.TRIES)

    def test_a_game_somebody_stopped_keeps_its_tries(self):
        self.ends = {("s-001", "base"): [*series.STOPPED, seat.HALTED, WIN]}
        code, _ = self.new("--games", "1")
        self.assertEqual(code, 0)
        self.assertEqual(len(list((self.root / "out/seats/s-001").glob("base.stopped-*"))), len(series.STOPPED) + 1)

    def test_a_game_of_another_plan_does_not_count(self):
        self.new("--games", "1")
        report = self.root / "out/seats/s-001/base/seat.json"
        for key, value in [("victories_off", ["VICTORY_SCORE"]), ("binary_sha256", "other"), ("leader", "LEADER_X"),
                           ("checkout", "def"), ("until", 60)]:
            kept = report.read_text()
            report.write_text(json.dumps({**json.loads(kept), key: value}))
            self.assertIn(key, series.report(series.load_plan("s"))["left_out"]["s-001 base"])
            report.write_text(kept)

    def test_refusals(self):
        same = ["--arm", f"a={self.root / 'old'}", "--arm", f"b={self.root / 'old'}"]
        self.assertIn("build of its own", self.refused("--games", "1", *same))
        self.assertFalse(series.folder("s").exists())
        self.assertIn("needs --games", self.refused("--games", "1"))
        self.assertIn("diplomatic victory is off", self.refused("--games", "1", *same[:2], "--victory", "diplomatic",
                                                                "--victories-off", "VICTORY_DIPLOMATIC"))
        self.new("--games", "1")
        self.assertIn("has a plan already", self.refused("--games", "9"))
        with mock.patch.object(series.brain, "local_revision", return_value="def"):
            self.assertIn("belongs to checkout abc", self.refused())
        self.assertEqual(len(self.commands), 2)

    def test_ctrl_c_stops_the_open_games_and_leaves_the_rest(self):
        self.new("--games", "1")
        plan, child = {**series.load_plan("s"), "games": 3}, mock.Mock()
        release = series.threading.Event()
        child.poll.return_value = None
        child.wait.side_effect = release.wait
        child.send_signal.side_effect = lambda _: release.set()
        begun = series.threading.Event()

        def run(*_, **__):
            begun.set()
            return child

        join = series.threading.Thread.join

        def first_join(thread, timeout=None):
            begun.wait(5)
            series.threading.Thread.join = join
            raise KeyboardInterrupt

        with mock.patch.object(series.threading.Thread, "join", first_join), mock.patch.object(series.subprocess, "Popen", run):
            unplayed = series.play_series(plan, 1, 1)
        child.send_signal.assert_called_once_with(series.signal.SIGTERM)
        self.assertEqual(unplayed, 4)


if __name__ == "__main__":
    unittest.main()
