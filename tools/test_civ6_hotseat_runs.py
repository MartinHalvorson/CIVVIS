"""What a hot seat run does and in which order (`HotseatRun` and its two kinds,
`ScriptedTable` and `ManualLobby`, in `tools/civ6_hotseat.py`), a step at a time
with Civ VI, the mod's install and the workers stood in for."""

from __future__ import annotations

import argparse
import contextlib
import io
import json
import os
import signal
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_hotseat as hotseat  # noqa: E402
from test_civ6_hotseat import game_args  # noqa: E402

ENGINE = Path("/frozen/civvis_orders")


class FakeBrains:
    """The workers as they were armed; none is started."""

    def __init__(self, run_dir, tag, seats, orders_db, binary, lanes, log, treatments=None):
        self.seats, self.binary, self.lanes, self.treatments = seats, binary, lanes, treatments
        self.started = False

    def start_all(self) -> None:
        self.started = True


class RunTest(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.run_dir = Path(folder.name)
        self.said: list[str] = []
        #: What was done, in order, by the names `stub` was given.
        self.did: list[str] = []
        self.stub(hotseat, "checkout_revision", new=lambda: "abcd1234")
        self.stub(hotseat, "Brains", new=FakeBrains)

    def stub(self, target, name: str, returns=None, new=None):
        """`target.name` replaced for this test; each call is noted in `did`."""
        def noted(*args, **kwargs):
            self.did.append(name)
            return returns(*args, **kwargs) if callable(returns) else returns
        patcher = patch.object(target, name, new or noted)
        self.addCleanup(patcher.stop)
        return patcher.start()

    def scripted(self, installed: dict | None = None, **options) -> hotseat.ScriptedTable:
        options = {"attach": installed is not None, "turns": None, "stall_seconds": 180.0,
                   "orders_bin": None, "resume_save": None, "treatments": ["gene-a"],
                   "lane_treatments": {"science": ["gene-b"]}, **options}
        return hotseat.ScriptedTable(game_args(**options), self.run_dir,
                                     self.run_dir / "orders.sqlite", self.said.append, installed)

    def manual(self, **options) -> hotseat.ManualLobby:
        options = {"turns": None, "treatments": ["gene-a"],
                   "lane_treatments": {"science": ["gene-b"]}, **options}
        return hotseat.ManualLobby(game_args(**options), self.run_dir,
                                   self.run_dir / "orders.sqlite", self.said.append)


class SharedTest(RunTest):
    def test_both_kinds_of_run_arm_their_workers_with_the_same_genes_and_pace(self) -> None:
        for make in (self.scripted, self.manual):
            for fast, pace in ((False, None), (True, 0.01)):
                with self.subTest(make=make.__name__, fast=fast):
                    run = make(fast_turns=fast)
                    run.seats, run.binary = [1, 2], ENGINE
                    run.arm_brains({1: "science"})
                    brains = run.brains
                    self.assertEqual((brains.seats, brains.binary, brains.lanes),
                                     ([1, 2], ENGINE, {1: "science"}))
                    self.assertEqual(brains.treatments, ["gene-a"])
                    self.assertEqual(brains.lane_treatments, {"science": ["gene-b"]})
                    self.assertEqual(brains.poll_s, pace)
                    self.assertFalse(brains.started, "armed, not started")

    def test_the_loop_relays_at_the_table_s_own_pace_until_a_pass_says_why_it_is_over(self) -> None:
        self.stub(hotseat.signal, "signal")
        self.stub(hotseat, "write_current")
        for fast, pace in ((False, 0.02), (True, 0.01)):
            run, paces = self.scripted(fast_turns=fast), []
            passes = iter([None, None, "Civ VI closed"])
            with patch.object(run, "set_up"), patch.object(run, "close"), \
                    patch.object(run, "one_pass", side_effect=lambda: next(passes)), \
                    patch.object(hotseat, "relay_for",
                                 side_effect=lambda bridges, read_s: paces.append(read_s)):
                self.assertEqual(run.run(), 0)
            self.assertEqual((paces, run.stop_reason), ([pace, pace], "Civ VI closed"))

    def test_how_a_run_ends_is_its_exit_status_and_its_reason(self) -> None:
        self.stub(hotseat.signal, "signal")
        self.stub(hotseat, "write_current")
        for ending, status, reason in (
                (hotseat.NotPlayed(4), 4, "finished"),
                (hotseat.NotPlayed(5, "setup failed"), 5, "setup failed"),
                (hotseat.Stop("signal 15"), 0, "stopped (signal 15)"),
                (hotseat.Stop("another game", reason="another game"), 0, "another game")):
            run = self.scripted()
            with patch.object(run, "set_up", side_effect=ending), patch.object(run, "close") as close:
                self.assertEqual((run.run(), run.stop_reason), (status, reason))
            close.assert_called_once_with()

    @unittest.skipIf(os.name == "nt", "Windows has no SIGTERM: the run polls for stop.json")
    def test_a_stop_whose_signal_was_caught_on_its_way_still_ends_the_run(self) -> None:
        """`civ6_env`'s list of processes catches every error, and while Civ VI is
        not up each pass takes one: 7 stops in 200 landed there and were lost."""
        self.stub(hotseat, "write_current")
        self.stub(hotseat, "relay_for")
        for number in (signal.SIGTERM, signal.SIGINT):
            self.addCleanup(signal.signal, number, signal.getsignal(number))
        run, passes = self.manual(), []

        def one_pass() -> str | None:
            run.look_for_stop()
            passes.append(None)
            with contextlib.suppress(Exception):
                os.kill(os.getpid(), signal.SIGTERM)
            return "the stop was lost" if len(passes) > 1 else None

        with patch.object(run, "set_up"), patch.object(run, "close") as close, \
                patch.object(run, "one_pass", side_effect=one_pass):
            self.assertEqual(run.run(), 0)
        self.assertEqual(run.stop_reason, "stopped (signal 15)")
        self.assertEqual(self.said, ["stopping: signal 15"])
        close.assert_called_once_with()

    def test_every_pass_looks_for_a_stop(self) -> None:
        for make in (self.scripted, self.manual):
            with self.subTest(make=make.__name__):
                run = make()
                run.asked_to_stop, run.monitor = "signal 15", Mock(started=True)
                run.beat, run.brains, run.workers_up = Mock(), Mock(), True
                run.monitor.take_unseated.return_value = []
                with self.assertRaisesRegex(hotseat.Stop, "signal 15"):
                    run.one_pass()

    def test_a_named_person_s_game_is_recorded_when_decided_or_given_up(self) -> None:
        recorded = []
        self.stub(hotseat, "record_person_game",
                  lambda run_dir, log, resigned: recorded.append(resigned))
        for summary, request, want in (
                ({"person": "dev", "result": {"team": 0}}, {}, [False]),
                ({"person": "dev", "result": {"team": 0}}, {"resign": True}, [False]),
                ({"person": "dev", "result": None}, {"resign": True}, [True]),
                ({"person": "dev", "result": None}, {}, []),
                ({"person": None, "result": {"team": 0}}, {}, [])):
            for run in (self.scripted(), self.manual()):
                recorded.clear()
                run.put_on_record(summary, request)
                self.assertEqual(recorded, want, (summary, request))
        self.assertEqual(self.said, [])
        self.scripted().put_on_record({"person": None}, {"resign": True})
        self.assertIn("played under no --name", self.said[-1])
        self.manual().put_on_record({"person": None}, {"resign": True})
        self.assertIn("so there is nothing to resign", self.said[-1])

    def test_the_record_does_not_wait_for_civ_to_close(self) -> None:
        """Closing it can take minutes on a loaded host."""
        self.stub(hotseat.signal, "signal")
        for name in ("record_person_game", "keep_persons_autosave", "read_current"):
            self.stub(hotseat, name)
        self.stub(hotseat, "quit_civ", True)
        self.stub(hotseat.env, "game_pids", [4242])
        self.stub(hotseat.gamelock, "release")
        run = self.scripted()
        run.launched = True
        (self.run_dir / "stop.json").write_text(json.dumps({"quit_game": True}))
        with patch.object(run, "kind", return_value={"person": "dev", "result": {"team": 0}}):
            run.close()
        done = [name for name in self.did if name in ("record_person_game", "quit_civ", "release")]
        self.assertEqual(done, ["record_person_game", "quit_civ", "release"])


class ScriptedTableTest(RunTest):
    def test_the_genes_are_decided_before_the_install_that_carries_their_mod_keys(self) -> None:
        self.stub(hotseat, "resolve_orders_bin", ENGINE)
        self.stub(hotseat, "engine_blocked")
        self.stub(hotseat, "freeze_binary", ENGINE)
        self.stub(hotseat, "live_genome")
        self.stub(hotseat, "kept_genome")
        fresh = self.scripted()
        with patch.object(fresh, "install", side_effect=hotseat.Stop("here")) as install, \
                self.assertRaises(hotseat.Stop):
            fresh.set_up()
        install.assert_called_once_with()
        self.assertEqual(self.did, ["resolve_orders_bin", "engine_blocked", "freeze_binary",
                                    "live_genome"])
        self.did.clear()
        # An attach keeps the genes and the engine the run began with.
        (self.run_dir / hotseat.ORDERS_NAME).write_text("the run's own copy")
        attached = self.scripted({"HotseatStarted": "2026-11-28T03:14:56Z"})
        with patch.object(attached, "open_bridges", side_effect=hotseat.Stop("here")), \
                self.assertRaises(hotseat.Stop):
            attached.set_up()
        self.assertEqual(self.did, ["resolve_orders_bin", "kept_genome"])
        self.assertEqual(attached.binary, self.run_dir / hotseat.ORDERS_NAME)

    def launching(self, menu: bool) -> hotseat.ScriptedTable:
        self.stub(hotseat, "host_strain", {})
        self.stub(hotseat, "strain_line", "host: under strain")
        self.stub(hotseat, "strain_warnings", ["only 4.8 GB of memory is free"])
        for name in ("apply_person_options", "write_current", "fit_on_screen"):
            self.stub(hotseat, name)
        self.stub(hotseat.launcher, "clear_run_logs")
        self.stub(hotseat.launcher, "launch", argparse.Namespace(pid=27184))
        self.stub(hotseat.launcher, "wait_for_launched_main_menu", menu)
        self.stub(hotseat.play, "place_game")
        return self.scripted()

    def test_a_strained_mac_is_named_before_civ_starts_and_the_civ_is_this_run_s(self) -> None:
        run = self.launching(menu=True)
        self.assertFalse(run.launched)
        run.launch()
        self.assertLess(self.did.index("host_strain"), self.did.index("launch"))
        self.assertLess(self.said.index("⚠ only 4.8 GB of memory is free"),
                        self.said.index("Civ VI starting (pid 27184)"))
        self.assertTrue(run.launched)
        self.assertTrue(hotseat.launched_here(self.run_dir, [27184]))
        # A harness that attaches to it owns that Civ VI too, and no other.
        with patch.object(hotseat.env, "game_pids", return_value=[27184]):
            self.assertTrue(self.scripted({}).launched)
        with patch.object(hotseat.env, "game_pids", return_value=[31337]):
            self.assertFalse(self.scripted({}).launched)

    def test_a_launch_that_never_reaches_the_menu_says_what_to_look_for(self) -> None:
        with self.assertRaises(hotseat.NotPlayed) as given_up:
            self.launching(menu=False).launch()
        self.assertEqual(given_up.exception.status, 3)
        self.assertIn("an update, a Steam or 2K dialog", self.said[-1])
        self.assertIn("`civ6-hotseat.sh --stop --quit-game` and the same command again", self.said[-1])

    def test_start_game_is_pressed_again_until_the_game_reports_and_never_when_held(self) -> None:
        clock = [1000.0]
        self.stub(hotseat.time, "monotonic", new=lambda: clock[0])
        self.stub(hotseat, "press_start_again")
        self.stub(hotseat, "not_started_advice", "look at the staging room")
        for options, handed, presses, advice in (({}, None, 5, 1), ({"hold_start": True}, None, 0, 1),
                                                 ({}, {"step": "seats"}, 5, 2)):
            with self.subTest(options=options, handed=handed):
                self.did.clear()
                run = self.scripted(**options)
                run.handed = handed
                run.began_waiting = run.last_advice = run.checked_start = clock[0]
                for _ in range(62):
                    clock[0] += 5.0
                    run.wait_for_start()
                # Every minute; the advice after five, or two when the person
                # was left with the setup.
                self.assertAlmostEqual(self.did.count("press_start_again"), presses, delta=1 if presses else 0)
                self.assertEqual(self.did.count("not_started_advice"), advice)

    def test_a_person_s_game_is_recorded_once_the_moment_it_is_decided(self) -> None:
        self.stub(hotseat, "record_person_game")
        for options, want in (({"name": "dev"}, 1), ({"name": None}, 0),
                              ({"name": None, "civvis_seats": 2}, 0)):
            with self.subTest(options=options):
                self.did.clear()
                (self.run_dir / "summary.json").unlink(missing_ok=True)
                run = self.scripted(**options)
                run.workers_up = True
                run.liveness = argparse.Namespace(alive=lambda: True)
                run.monitor = argparse.Namespace(
                    unattended="civvis_seats" in options, result={"team": 0}, started=True, setup_fault=None,
                    poll=lambda: None, take_unseated=lambda: [], stalled=lambda seconds: False)
                run.brains = argparse.Namespace(keep_alive=lambda: None)
                over = "game over" if run.monitor.unattended else None
                with patch.object(run, "table", return_value={"person": "dev"}):
                    self.assertEqual([run.one_pass(), run.one_pass()], [over, over],
                                     "a person may play one more turn")
                self.assertEqual(self.did.count("record_person_game"), want)
                self.assertEqual((self.run_dir / "summary.json").is_file(), bool(want),
                                 "the record is read from the summary, so that is written first")

    def test_an_unattended_game_goes_on_the_hot_seat_testing_record(self) -> None:
        self.stub(hotseat, "record_hotseat_testing_game")
        won = {"result": {"team": 0}}
        for options, summary, request, want in (
                ({"civvis_seats": 2}, won, {}, 1), ({"civvis_seats": 2}, {"result": None}, {}, 0),
                ({"civvis_seats": 2}, {**won, "setup_fault": "a victory is on"}, {}, 0),
                ({"civvis_seats": 2}, won, {"resign": True}, 0), ({}, won, {}, 0)):
            with self.subTest(options=options, summary=summary, request=request):
                self.did.clear()
                run = self.scripted(**options)
                run.monitor = argparse.Namespace(unattended=bool(options))
                run.put_on_record(summary, request)
                self.assertEqual(self.did.count("record_hotseat_testing_game"), want)

    def test_an_attach_follows_the_installed_game_not_the_command_line(self) -> None:
        self.stub(hotseat, "run_settings")
        config = hotseat.hotseat_config(
            game_args(players=5, name="dev", agents=["holy", "siege", "jack"], firaxis_seats=1,
                      fast_turns=True, fast_animations=2.0, fast_animations_rollover=True),
            self.run_dir, self.run_dir / "orders.sqlite")
        args = game_args(tag=None, players=2, name=None, leader=None)
        hotseat.follow_installed_game(args, config)
        self.assertEqual((args.tag, args.players, args.firaxis_seats, args.civvis_seats),
                         ("hotseat-test", 5, 1, None))
        self.assertEqual((args.name, args.agents, args.leader),
                         ("dev", ["holy", "siege", "jack"], "LEADER_SALADIN"))
        self.assertEqual((args.fast_turns, args.fast_animations, args.fast_animations_rollover),
                         (True, 2.0, True))
        hotseat.follow_installed_game(args, hotseat.hotseat_config(
            game_args(), self.run_dir, self.run_dir / "orders.sqlite"))
        self.assertEqual((args.fast_turns, args.fast_animations, args.fast_animations_rollover),
                         (False, None, False))


class ManualLobbyTest(RunTest):
    def test_a_workshop_copy_in_use_is_handed_the_run_and_nothing_is_installed(self) -> None:
        for name in ("install", "uninstall"):
            self.stub(hotseat.modinstall, name, self.run_dir)
        self.stub(hotseat, "publish_to_workshop", self.run_dir)
        self.stub(hotseat.workshop, "withdraw")
        for copy, want, flags in ((Path("/workshop/copy"), ["copy_in_use", "publish_to_workshop"], (True, False)),
                                  (None, ["copy_in_use", "install", "withdraw"], (False, True))):
            self.did.clear()
            self.stub(hotseat.workshop, "copy_in_use", copy)
            run = self.manual()
            run.install({})
            self.assertEqual(self.did, want)
            self.assertEqual((run.published, run.mod_installed), flags)

    def lobby(self, run: hotseat.ManualLobby, **event) -> None:
        run.monitor = argparse.Namespace(seats=[])
        run.enter_lobby({"hotseat": True, "turn": 1, "max_turns": 250, "players": [
            {"id": seat, "slot": "human"} for seat in range(3)], **event})

    def test_the_quick_game_is_read_back_when_the_game_s_record_arrives(self) -> None:
        run = self.manual()
        run.table_words = "6 players"
        for differs, want in (([], "quick game: table verified as the game reports it (6 players)"),
                              (["map x"], "⚠ quick game: the game differs from the requested table in map x")):
            asked = []
            self.stub(hotseat, "quick_table_read_back",
                      lambda event, table: asked.append(table) or differs)
            run.quick_table, run.brains = {"Map": "Pangaea.lua"}, None
            self.said.clear()
            self.lobby(run)
            self.assertEqual(asked, [{"Map": "Pangaea.lua"}])
            self.assertTrue(any(line.startswith(want) for line in self.said), self.said)
        self.assertEqual((run.seats, run.brains.seats, run.brains.started), ([1, 2], [1, 2], True))

    def test_a_game_that_is_not_hot_seat_ends_the_run_and_a_reload_does_not(self) -> None:
        run = self.manual()
        run.quick_table = None
        self.lobby(run)
        run.brains.stop = lambda: self.did.append("stop")
        run.demux = argparse.Namespace(close=lambda: self.did.append("close"))
        self.stub(hotseat, "_reset_session_storage")
        run.monitor.reset_for_lobby = lambda: self.did.append("reset_for_lobby")
        run.recorded = True
        with self.assertRaises(hotseat.Stop) as stopped:
            run.enter_lobby({"hotseat": False})
        self.assertEqual((stopped.exception.reason, self.did), ("another game", []))
        run.enter_lobby({"hotseat": True, "turn": 7, "players": [
            {"id": 0, "slot": "human"}, {"id": 4, "slot": "human"}]})
        self.assertEqual(self.did, ["stop", "close", "_reset_session_storage", "reset_for_lobby"])
        self.assertEqual((run.seats, run.session, run.recorded), ([4], 1, False))

    def test_the_monitor_is_told_the_rows_whose_bonuses_follow_their_difficulty(self) -> None:
        run = self.manual()
        row = hotseat.modinstall.ROW_LEVEL
        config = {"HotseatAgentCheatLevels": {"5": row, "2": row, "3": 4}}
        self.stub(hotseat, "live_genome")
        self.stub(hotseat, "manual_lobby_config", config)
        self.stub(hotseat.env, "game_pids", [])
        self.stub(hotseat.modinstall, "without_unseated_row_bonuses", lambda config: config)
        self.stub(hotseat.watch, "HotseatLogDemux")
        self.stub(hotseat, "ModdingLog")
        with patch.object(run, "find_engine"), patch.object(run, "freeze_engine", return_value=ENGINE), \
                patch.object(run, "start_beat"), patch.object(run, "install", return_value=self.run_dir), \
                contextlib.redirect_stdout(io.StringIO()):
            run.set_up()
        self.addCleanup(run.monitor.close)
        self.assertEqual(run.monitor.row_bonus_seats, [2, 5])
        # The genes are decided before the config that carries their mod keys.
        self.assertLess(self.did.index("live_genome"), self.did.index("manual_lobby_config"))


if __name__ == "__main__":
    unittest.main()
