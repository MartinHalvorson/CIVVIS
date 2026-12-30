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
        item = (self.ends.get((start, label)) or [LOSS]).pop(0)
        marks = None
        if isinstance(item, tuple):
            end, marks = item
        else:
            end = item
        if end is not None:
            folder = self.root / "out" / "seats" / start / label
            folder.mkdir(parents=True)
            payload = dict(
                start=start, label=label, leader=value["--leader"], victory=value["--victory"], until=250, checkout="abc",
                victories_off=seat.victories_off(value["--victories-off"]) if "--victories-off" in value else [],
                binary_sha256=series.sha256_file(Path(value["--bin"])), valid=isinstance(end, dict),
                outcome=end if isinstance(end, dict) else None, **({} if isinstance(end, dict) else {"error": end}))
            if "--with" in value:
                payload["with_genes"] = seat.gene_tags(value["--with"])
            if "--without" in value:
                payload["without_genes"] = seat.gene_tags(value["--without"])
            if "--rival-mods" in value:
                from civ6_control import rival_mods

                payload["rival_mods"] = value["--rival-mods"].split(",")
                payload["seat"] = {"rival_mods": [rival_mods.REGISTRY[name].mod_id for name in payload["rival_mods"]]}
            if marks is not None:
                payload["economy_marks"] = marks
            (folder / "seat.json").write_text(json.dumps(payload))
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

    def test_early_results_are_graded_even_before_the_first_economy_mark(self):
        self.ends = {("s-001", "base"): [dict(DEAD, turn=25)],
                     ("s-001", "change"): [dict(WIN, turn=30)]}
        self.new("--games", "1")
        found = series.report(series.load_plan("s"))
        self.assertEqual(found["pairs"]["change"]["grade_delta"], 1.0)
        self.assertNotIn("median_t100_production", found["arms"]["base"])

    def test_reordered_or_already_forced_genes_do_not_make_a_new_arm(self):
        build = self.root / "old"
        with mock.patch.object(seat.lane_force, "live_genome", return_value=["one"]):
            for left, right in [(":+two,+three", ":+three,+two"), ("", ":+one")]:
                self.assertIn("build of its own", self.refused("--games", "1", "--arm", f"a={build}{left}",
                                                             "--arm", f"b={build}{right}"))
        self.assertFalse(series.folder("s").exists())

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

    def test_single_binary_gene_arms_rival_mods_and_board_grades(self):
        marks_low = {
            "100": {"production": 92},
            "150": {"science": 120, "rival_science": 180, "production": 110, "rival_production": 160,
                    "population": 32, "rival_population": 45, "cities": 5, "rival_cities": 7},
        }
        marks_high = {
            "100": {"production": 136},
            "150": {"science": 210, "rival_science": 180, "production": 195, "rival_production": 160,
                    "population": 48, "rival_population": 45, "cities": 8, "rival_cities": 7},
        }
        self.ends = {
            ("s-001", "base"): [(LOSS, marks_low)],
            ("s-001", "treated"): [(WIN, marks_high)],
            ("s-002", "base"): [(LOSS, marks_low)],
            ("s-002", "treated"): [(LOSS, marks_high)],
        }
        build = self.root / "old"
        code, said = self.run_series(
            "--arm", f"base={build}",
            "--arm", f"treated={build}:+settle-sooner,-one",
            "--rival-mods", "rhai-5",
            "--games", "2",
        )
        self.assertEqual(code, 0)
        self.assertTrue(all(c[c.index("--rival-mods") + 1] == "rhai-5" for c in self.commands))
        treated_cmds = [c for c in self.commands if c[c.index("--label") + 1] == "treated"]
        self.assertEqual(len(treated_cmds), 2)
        for cmd in treated_cmds:
            self.assertEqual(cmd[cmd.index("--with") + 1], "settle-sooner")
            self.assertEqual(cmd[cmd.index("--without") + 1], "one")
        found = series.report(series.load_plan("s"))
        self.assertAlmostEqual(found["arms"]["base"]["median_t100_production"], 92.0)
        self.assertAlmostEqual(found["arms"]["treated"]["median_t100_production"], 136.0)
        self.assertGreater(found["pairs"]["treated"]["grade_delta"], 0.1)
        self.assertEqual(found["pairs"]["treated"]["graded_starts"], 2)
        self.assertIn("rivals: rhai-5", said)
        self.assertIn("mean grade +", said)
        self.assertIn("t100 prod 136", said)

        # Identical gene treatments on the same binary are still refused.
        dup = ["--arm", f"a={build}:+settle-sooner", "--arm", f"b={build}:+settle-sooner"]
        said_err = io.StringIO()
        with contextlib.redirect_stderr(said_err), self.assertRaises(SystemExit):
            series.main(["play", "dup", "--games", "1", *dup])
        self.assertIn("build of its own", said_err.getvalue())

        # A seat report missing this arm's with_genes or rival_mods is rejected.
        report_file = self.root / "out/seats/s-001/treated/seat.json"
        kept = json.loads(report_file.read_text())
        self.assertIn("rival", self.refused("--rival-mods", "rhai-5-fair"))
        for key, wrong in [("with_genes", []), ("rival_mods", []), ("seat", None), ("seat", {"rival_mods": []})]:
            report_file.write_text(json.dumps({**kept, key: wrong}))
            self.assertIn(key, series.report(series.load_plan("s"))["left_out"]["s-001 treated"])
        report_file.write_text(json.dumps(kept))


if __name__ == "__main__":
    unittest.main()
