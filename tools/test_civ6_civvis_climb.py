"""The climb loop's attempt accounting.

⚠ THIS IS THE FIRST TEST OF ANY civ6_* TOOL, and it exists because the harness spent
eleven of twenty-four attempts in two minutes on a machine where Steam had exited,
then printed "no win in the attempts given". Nothing was wrong with the game, the
mod, or CIVVIS. The loop counted ITERATIONS and reported them as GAMES.

The property under test is one sentence: an attempt that produced no turn does not
spend a rung of the budget. Everything below is that sentence from a different angle.
"""

from pathlib import Path
import argparse
import collections
import json
import os
import re
import signal
import sys
import tempfile
import time
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_civvis_climb as climb
import civ6_brain


class CrashAlertCleanupTest(unittest.TestCase):
    def test_teardown_cleanup_uses_the_crash_only_modal_path(self):
        with mock.patch.object(climb, "run", return_value=""), \
             mock.patch.object(climb.desktop_control, "dismiss_modals", return_value=[]) as dismiss:
            climb.dismiss_crash_dialogs()
        dismiss.assert_called_once_with(crashes_only=True)

    def test_accessibility_failure_cannot_break_teardown(self):
        with mock.patch.object(climb, "run", return_value=""), \
             mock.patch.object(climb.desktop_control, "dismiss_modals", side_effect=OSError("unavailable")):
            climb.dismiss_crash_dialogs()

    def _sweep(self, running):
        with mock.patch.object(climb, "run", return_value="") as run, \
             mock.patch.object(climb.desktop_control, "running_process_names",
                               **({"side_effect": running} if isinstance(running, Exception)
                                  else {"return_value": running})), \
             mock.patch.object(climb.desktop_control, "dismiss_modals", return_value=[]) as dismiss:
            climb.dismiss_crash_dialogs()
        dismiss.assert_called_once_with(crashes_only=True)
        return [call.args[0] for call in run.call_args_list if call.args[0][0] == "osascript"]

    def test_the_sweep_asks_only_for_owners_that_run(self):
        # Measured: each absent owner costs System Events ~2-3.6 s to deny.
        scripts = self._sweep({"steam_osx", "Steam", "Finder"})
        self.assertEqual(len(scripts), 1)
        self.assertIn('{"Steam"}', scripts[0][2])
        for absent in ("Civilization VI", "Civ6", "ReportCrash", "Problem Reporter"):
            self.assertNotIn(f'"{absent}"', scripts[0][2])

    def test_no_running_owner_means_no_applescript_at_all(self):
        self.assertEqual(self._sweep({"Finder"}), [])

    def test_an_unknown_process_list_keeps_every_owner(self):
        for unknown in (None, RuntimeError("System Events unavailable")):
            scripts = self._sweep(unknown)
            self.assertEqual(len(scripts), 1)
            self.assertIn('{"Steam", "Civilization VI", "Civ6", "ReportCrash", '
                          '"Problem Reporter"}', scripts[0][2])


class BusyOnlyCountsARealGame(unittest.TestCase):
    """`pgrep -f` matches command lines, so anything that NAMES the harness hits.

    Twice on 2026-08-19 the lane stalled on this: a leftover agent shell whose
    argv carried `civ6_play|civ6_brain` (from a grep) made every attempt die
    with "something already holds the game; refusing to stop an unowned run",
    while the lock file was empty, no harness ran and Civ 6 was down. The second
    time the shell belonged to a DIFFERENT agent session, which this process
    must not kill. Verify the executable instead, exactly as
    `civvis-game-supervisor.sh` already does for its own scan.
    """

    def _lsof(self, path):
        return f"p1\nftxt\nn{path}\n"

    def test_a_shell_that_merely_names_the_harness_is_not_a_game(self):
        with mock.patch.object(climb, "run", side_effect=[
            "4242\n",                       # pgrep hit
            self._lsof("/bin/zsh"),          # ... but it is a shell
        ]):
            self.assertIsNone(climb.busy(),
                              "a shell carrying the name in its argv is not a game")

    def test_the_python_harness_still_counts(self):
        with mock.patch.object(climb, "run", side_effect=[
            "4242\n",
            self._lsof("/Library/Frameworks/Python.framework/Versions/3.9/.../Python"),
        ]):
            self.assertEqual(climb.busy(), "4242")

    def test_the_game_itself_still_counts(self):
        with mock.patch.object(climb, "run", side_effect=[
            "77\n",
            self._lsof("/Users/x/Steam/common/Sid Meier's Civilization VI/Civ6.app/Content"),
        ]):
            self.assertEqual(climb.busy(), "77")

    def test_an_unresolvable_pid_is_treated_as_real(self):
        """Refusing to touch an unproven game is the safe direction."""
        with mock.patch.object(climb, "run", side_effect=["9\n", ""]):
            self.assertEqual(climb.busy(), "9")

    def test_a_real_game_survives_a_shell_in_the_same_sweep(self):
        with mock.patch.object(climb, "run", side_effect=[
            "4242 77\n",
            self._lsof("/bin/zsh"),
            self._lsof("/Users/x/Civ6.app/Contents/MacOS/Civ6_Exe"),
        ]):
            self.assertEqual(climb.busy(), "77")


class MirrorFreshnessTests(unittest.TestCase):
    def test_follower_output_path_reads_lsof_file_field(self):
        mirror_log = climb.MIRROR_FOLLOW_LOG
        with mock.patch.object(
            climb, "run", return_value=f"p101\nf1\nn{mirror_log}\n"
        ) as run:
            self.assertEqual(
                climb.follower_output_path(101),
                mirror_log,
            )

        run.assert_called_once_with(["lsof", "-a", "-p", "101", "-d", "1", "-Fn"])

    def test_follower_owns_mirror_requires_the_dedicated_runtime_output(self):
        with mock.patch.object(
            climb, "follower_output_path", return_value=climb.MIRROR_FOLLOW_LOG
        ):
            self.assertTrue(climb.follower_owns_mirror(101))
        with mock.patch.object(
            climb, "follower_output_path", return_value=Path("/tmp/other-follow.log")
        ):
            self.assertFalse(climb.follower_owns_mirror(102))

    def test_owned_mirror_pids_uses_runtime_output_and_visible_port(self):
        """A different worktree's follower must survive this batch's refresh."""
        with mock.patch.object(
            climb, "matching_pids", side_effect=[[101, 102], [201, 202]]
        ), mock.patch.object(
            climb, "follower_owns_mirror", side_effect=[True, False]
        ), mock.patch.object(
            climb, "mirror_listener_pids", return_value={202}
        ):
            self.assertEqual(climb.owned_mirror_pids(), [101, 202])

    def test_retire_mirror_stops_the_follower_and_its_detached_server(self):
        """A new batch cannot inherit a mirror process from another build."""
        with mock.patch.object(climb, "owned_mirror_pids", return_value=[101, 202]), \
             mock.patch.object(climb, "process_running", return_value=False), \
             mock.patch.object(climb.os, "kill") as kill:
            self.assertEqual(climb.retire_mirror(), [101, 202])

        self.assertEqual(
            kill.call_args_list,
            [mock.call(101, climb.signal.SIGTERM), mock.call(202, climb.signal.SIGTERM)],
        )

    def test_ensure_mirror_always_starts_a_follower_from_this_checkout(self):
        """A live PID alone proves nothing about which revision it loaded."""
        with mock.patch.object(climb, "retire_mirror", return_value=[101, 202]) as retire, \
             mock.patch.object(climb, "mirror_follower_environment",
                               return_value={"CIVVIS_COMMIT": "a" * 40}) as environment, \
             mock.patch.object(climb, "_detach") as detach:
            climb.ensure_mirror()

        retire.assert_called_once_with()
        environment.assert_called_once_with()
        detach.assert_called_once_with(
            [climb.sys.executable, "-u", str(climb.HERE / "follow.py")],
            climb.MIRROR_FOLLOW_LOG,
            "mirror",
            {"CIVVIS_COMMIT": "a" * 40},
        )

    def test_mirror_follower_promotes_only_a_verified_supervisor_stamp(self):
        """The climb's replacement follower must keep the selected full SHA."""
        commit = "a" * 40
        with mock.patch.dict(climb.os.environ, {
            climb.MIRROR_COMMIT_ENV: commit,
            climb.MIRROR_COMMIT_TIME_ENV: "2026-08-26T00:00:00Z",
            "CIVVIS_COMMIT": "stale",
            "CIVVIS_COMMIT_TIME": "stale-time",
        }, clear=True):
            environment = climb.mirror_follower_environment()

        self.assertEqual(environment, {
            "CIVVIS_COMMIT": commit,
            "CIVVIS_COMMIT_TIME": "2026-08-26T00:00:00Z",
        })

    def test_mirror_follower_drops_an_unverified_or_stale_stamp(self):
        """A mirror cannot call an inherited lie a freshly built revision."""
        with mock.patch.dict(climb.os.environ, {
            climb.MIRROR_COMMIT_ENV: "d451c8e",
            "CIVVIS_COMMIT": "f" * 40,
            "CIVVIS_COMMIT_TIME": "stale-time",
        }, clear=True):
            environment = climb.mirror_follower_environment()

        self.assertNotIn(climb.MIRROR_COMMIT_ENV, environment)
        self.assertNotIn("CIVVIS_COMMIT", environment)
        self.assertNotIn("CIVVIS_COMMIT_TIME", environment)


class PopupClearOwnershipTests(unittest.TestCase):
    """One interactive host owns one popup clearer for the visible Civ VI seat."""

    def test_keeper_lock_requires_a_live_popup_keeper_command(self):
        with tempfile.TemporaryDirectory() as temporary:
            lock = Path(temporary) / "popup.lock"
            lock.mkdir()
            (lock / "pid").write_text("401")
            with mock.patch.object(climb, "POPUP_KEEPER_LOCK", lock), \
                 mock.patch.object(climb, "process_running", return_value=True), \
                 mock.patch.object(
                     climb, "run",
                     return_value="/bin/zsh /tmp/civvis-popup-keeper.sh\n"):
                self.assertEqual(climb.interactive_popup_keeper_pid(), 401)
            with mock.patch.object(climb, "POPUP_KEEPER_LOCK", lock), \
                 mock.patch.object(climb, "process_running", return_value=True), \
                 mock.patch.object(climb, "run", return_value="/bin/zsh /tmp/other.sh\n"):
                self.assertIsNone(climb.interactive_popup_keeper_pid())

    def test_interactive_keeper_retires_both_copies_and_starts_neither(self):
        """⚠ This asserted the keeper's child was PRESERVED, and preserving it
        meant it ran the code it started with for the life of the host.

        Measured 2026-08-28: the clearer had started at 09:03 while
        `popup_clear.py` was last written at 17:13 — eight hours stale, so
        #2711's capture re-check was not in effect. `retiring ... inherited
        clearer` appears ZERO times in the recent climb logs, because on this
        host the keeper always owns the seat and this branch always returned
        first.

        The hazard the old contract guarded — two clearers clicking one UI —
        does not arise: this branch starts none, so the keeper's own revival
        three seconds later is the only one, and it execs the tracked file.
        `detach.assert_not_called()` below is what keeps that true.
        """
        with mock.patch.object(climb, "interactive_popup_keeper_pid", return_value=401), \
             mock.patch.object(climb, "popup_clearer_children", return_value={402}), \
             mock.patch.object(climb, "popup_clearer_pids", return_value=[402, 403]), \
             mock.patch.object(climb, "process_running", return_value=False), \
             mock.patch.object(climb.os, "kill") as kill, \
             mock.patch.object(climb, "_detach") as detach:
            climb.ensure_popup_clear()

        self.assertEqual(sorted(call.args[0] for call in kill.call_args_list),
                         [402, 403])
        for call in kill.call_args_list:
            self.assertEqual(call.args[1], climb.signal.SIGTERM)
        detach.assert_not_called()

    def test_interactive_keeper_prevents_a_new_batch_clearer_when_no_child_is_ready(self):
        with mock.patch.object(climb, "interactive_popup_keeper_pid", return_value=401), \
             mock.patch.object(climb, "popup_clearer_children", return_value=set()), \
             mock.patch.object(climb, "popup_clearer_pids", return_value=[]), \
             mock.patch.object(climb, "_detach") as detach:
            climb.ensure_popup_clear()

        detach.assert_not_called()

    def test_missing_interactive_keeper_keeps_the_batch_fallback(self):
        with mock.patch.object(climb, "interactive_popup_keeper_pid", return_value=None), \
             mock.patch.object(climb, "popup_clearer_pids", return_value=[]), \
             mock.patch.object(climb, "_detach") as detach:
            climb.ensure_popup_clear()

        detach.assert_called_once_with(
            [climb.sys.executable, "-u", str(climb.HERE / "civ6_control" / "popup_clear.py"),
             "--interval", climb.POPUP_CLEAR_INTERVAL, "--runs", str(climb.RUN_ROOT), "--log",
             str(climb.RUN_ROOT.parent / "popup_clear.log")],
            climb.RUN_ROOT.parent / "popup_clear.log", "popups",
        )

class PopupBackstopWiringTests(unittest.TestCase):
    def test_climb_starts_the_popup_backstop_on_a_quarter_second_cadence(self):
        self.assertEqual(climb.POPUP_CLEAR_INTERVAL, "0.25")
        source = Path(climb.__file__).read_text()
        self.assertIn('"--interval", POPUP_CLEAR_INTERVAL', source)


class TeardownOwnershipTests(unittest.TestCase):
    """The ladder must never clean up a run whose ownership it cannot prove."""

    TAG = "civvis-MINE"

    def test_main_refuses_a_busy_game_before_preflight_or_teardown(self):
        """The startup guard is the first defence against a foreign run."""
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            orders_bin = root / "civvis_orders"
            orders_bin.write_text("#!/bin/sh\n")
            argv = ["civ6_civvis_climb.py", "--orders-bin", str(orders_bin),
                    "--logs", str(root / "logs")]
            with mock.patch.object(climb.sys, "argv", argv), \
                 mock.patch.object(climb, "busy", return_value="456\n"), \
                 mock.patch.object(climb, "teardown") as teardown, \
                 mock.patch.object(climb, "run") as run:
                self.assertEqual(3, climb.main())

        teardown.assert_not_called()
        run.assert_not_called()

    def test_an_untagged_cleanup_does_not_touch_a_running_game(self):
        with mock.patch.object(climb, "busy", return_value="123\n"), \
             mock.patch.object(climb, "run") as run:
            self.assertFalse(climb.teardown())

        run.assert_not_called()

    def test_a_foreign_installed_tag_is_preserved_without_acquiring_or_stopping(self):
        with mock.patch.object(climb, "installed_run_tag", return_value="civvis-OTHER"), \
             mock.patch.object(climb.gamelock, "acquire") as acquire, \
             mock.patch.object(climb.launcher, "stop") as stop, \
             mock.patch.object(climb.install, "clear_run_tag") as clear:
            self.assertFalse(climb.teardown(self.TAG))

        acquire.assert_not_called()
        stop.assert_not_called()
        clear.assert_not_called()

    def test_a_matching_tag_waits_for_its_live_controller_instead_of_killing_it(self):
        with mock.patch.object(climb, "installed_run_tag", return_value=self.TAG), \
             mock.patch.object(climb.gamelock, "acquire", return_value=False) as acquire, \
             mock.patch.object(climb, "run") as run, \
             mock.patch.object(climb.launcher, "stop") as stop:
            self.assertFalse(climb.teardown(self.TAG))

        acquire.assert_called_once_with(self.TAG)
        run.assert_not_called()
        stop.assert_not_called()

    def test_matching_orphan_is_locked_then_stopped_and_cleared(self):
        with mock.patch.object(climb, "installed_run_tag", return_value=self.TAG), \
             mock.patch.object(climb.gamelock, "acquire", return_value=True) as acquire, \
             mock.patch.object(climb.gamelock, "release") as release, \
             mock.patch.object(climb, "busy", side_effect=["456\n", None]), \
             mock.patch.object(climb, "run") as run, \
             mock.patch.object(climb.time, "sleep"), \
             mock.patch.object(climb.launcher, "stop", return_value=True) as stop, \
             mock.patch.object(climb.install, "clear_run_tag", return_value=True) as clear, \
             mock.patch.object(climb, "dismiss_crash_dialogs") as dismiss:
            self.assertTrue(climb.teardown(self.TAG))

        acquire.assert_called_once_with(self.TAG)
        self.assertEqual(2, run.call_count, "only tag-specific controller sweeps")
        for call in run.call_args_list:
            self.assertEqual(["pkill", "-f"], call.args[0][:2])
            self.assertIn(re.escape(self.TAG), call.args[0][2])
        stop.assert_called_once_with(timeout_s=45.0)
        clear.assert_called_once_with()
        dismiss.assert_called_once_with()
        release.assert_called_once_with()

    def test_tag_change_after_lock_refuses_before_any_process_is_stopped(self):
        with mock.patch.object(climb, "installed_run_tag",
                               side_effect=[self.TAG, "civvis-OTHER"]), \
             mock.patch.object(climb.gamelock, "acquire", return_value=True), \
             mock.patch.object(climb.gamelock, "release") as release, \
             mock.patch.object(climb, "run") as run, \
             mock.patch.object(climb.launcher, "stop") as stop:
            self.assertFalse(climb.teardown(self.TAG))

        run.assert_not_called()
        stop.assert_not_called()
        release.assert_called_once_with()


class RestartInPlaceHandoffTests(unittest.TestCase):
    """A game the last run parked for a restart in place is the next run's."""

    TAG = "civvis-MINE"

    def test_the_parked_game_is_left_up_and_its_tag_kept_for_the_next_run(self):
        with mock.patch.object(climb, "installed_run_tag", return_value=self.TAG), \
             mock.patch.object(climb.gamelock, "acquire", return_value=True), \
             mock.patch.object(climb.gamelock, "release") as release, \
             mock.patch.object(climb.restart_handoff, "parked_for",
                               return_value=True) as parked, \
             mock.patch.object(climb, "busy", return_value="456"), \
             mock.patch.object(climb, "run") as run, \
             mock.patch.object(climb.time, "sleep"), \
             mock.patch.object(climb.launcher, "stop") as stop, \
             mock.patch.object(climb.install, "clear_run_tag") as clear, \
             mock.patch("sys.stdout"):
            self.assertTrue(climb.teardown(self.TAG))

        parked.assert_called_once_with(self.TAG)
        self.assertEqual(2, run.call_count, "its own harness and brain are still swept")
        stop.assert_not_called()
        clear.assert_not_called()
        release.assert_called_once_with()

    def test_only_the_parked_game_itself_lets_the_next_run_start(self):
        with mock.patch.object(climb.env, "game_pids", return_value=[456]), \
             mock.patch.object(climb.restart_handoff, "standing",
                               return_value={"civ_pids": [456]}):
            self.assertTrue(climb.parked_for_restart("456"))
            self.assertFalse(climb.parked_for_restart("456 789"),
                             "a harness beside the parked game is somebody's run")
        with mock.patch.object(climb.env, "game_pids", return_value=[456]), \
             mock.patch.object(climb.restart_handoff, "standing", return_value=None):
            self.assertFalse(climb.parked_for_restart("456"))
        source = Path(climb.__file__).read_text(encoding="utf-8")
        self.assertIn("    holder = busy()\n    if holder and not parked_for_restart(holder):\n"
                      "        print(\"something already holds the game; refusing to stop "
                      "an unowned run\",", source)


class ExitConfirmationRecoveryTests(unittest.TestCase):
    TAG = "civvis-MINE"

    def test_screen_detector_requires_the_red_blue_exit_button_pair(self):
        try:
            from PIL import Image, ImageDraw
        except ImportError:
            self.skipTest("Pillow is not installed")
        image = Image.new("RGB", (800, 600), (10, 10, 10))
        draw = ImageDraw.Draw(image)
        draw.rectangle((200, 240, 360, 264), fill=(190, 20, 20))
        draw.rectangle((400, 240, 560, 264), fill=(20, 80, 190))
        with tempfile.TemporaryDirectory() as temporary:
            shot = Path(temporary) / "exit.png"
            image.save(shot)
            point = climb.exit_confirmation_ok_pixel(shot)
        self.assertIsNotNone(point)
        self.assertAlmostEqual(point[0], 280, delta=4)
        self.assertAlmostEqual(point[1], 252, delta=4)

    def test_screen_detector_refuses_a_red_control_without_cancel(self):
        try:
            from PIL import Image, ImageDraw
        except ImportError:
            self.skipTest("Pillow is not installed")
        image = Image.new("RGB", (800, 600), (10, 10, 10))
        ImageDraw.Draw(image).rectangle((200, 240, 360, 264), fill=(190, 20, 20))
        with tempfile.TemporaryDirectory() as temporary:
            shot = Path(temporary) / "not-exit.png"
            image.save(shot)
            self.assertIsNone(climb.exit_confirmation_ok_pixel(shot))

    def test_receipt_does_not_adopt_a_reused_pid(self):
        with tempfile.TemporaryDirectory() as temporary:
            old_root = climb.RUN_ROOT
            climb.RUN_ROOT = Path(temporary)
            try:
                path = climb._cleanup_ownership_path(self.TAG)
                path.parent.mkdir(parents=True)
                path.write_text(json.dumps({
                    "tag": self.TAG,
                    "player_pid": 99,
                    "baseline_game_processes": [],
                    "game_processes": [{"pid": 456, "started": "old"}],
                }))
                with mock.patch.object(
                        climb, "_game_process_identities",
                        return_value=[{"pid": 456, "started": "new"}]):
                    self.assertEqual([], climb.owned_cleanup_game_processes(self.TAG))
            finally:
                climb.RUN_ROOT = old_root

    def test_remember_records_only_new_processes(self):
        with tempfile.TemporaryDirectory() as temporary:
            old_root = climb.RUN_ROOT
            climb.RUN_ROOT = Path(temporary)
            try:
                path = climb._cleanup_ownership_path(self.TAG)
                path.parent.mkdir(parents=True)
                path.write_text(json.dumps({
                    "tag": self.TAG,
                    "player_pid": 99,
                    "launch_epoch": 1,
                    "baseline_game_processes": [
                        {"pid": 101, "started": "old"}],
                    "game_processes": [],
                }))
                with mock.patch.object(
                        climb, "_game_process_identities", return_value=[
                            {"pid": 101, "started": "old"},
                            {"pid": 202, "started": "new"},
                        ]), mock.patch.object(
                            climb, "_process_start_epoch", return_value=2):
                    recorded = climb.remember_cleanup_game_processes(self.TAG)
                self.assertEqual([{"pid": 202, "started": "new"}], recorded)
            finally:
                climb.RUN_ROOT = old_root

    def test_remember_adopts_a_game_started_in_the_receipts_own_second(self):
        # `lstart` is whole seconds; the game starts within milliseconds of
        # the receipt (live G72 froze with an empty receipt and its resume
        # was refused). Same second as the receipt: ours. A second earlier:
        # not proven, and still refused.
        with tempfile.TemporaryDirectory() as temporary:
            old_root = climb.RUN_ROOT
            climb.RUN_ROOT = Path(temporary)
            try:
                path = climb._cleanup_ownership_path(self.TAG)
                path.parent.mkdir(parents=True)
                path.write_text(json.dumps({
                    "tag": self.TAG,
                    "player_pid": 99,
                    "launch_epoch": 1000.546,
                    "baseline_game_processes": [],
                    "game_processes": [],
                }))
                epochs = {"same-second": 1000.0, "second-before": 999.0}
                with mock.patch.object(
                        climb, "_game_process_identities", return_value=[
                            {"pid": 202, "started": "same-second"},
                            {"pid": 303, "started": "second-before"},
                        ]), mock.patch.object(
                            climb, "_process_start_epoch",
                            side_effect=lambda stamp: epochs[stamp]):
                    recorded = climb.remember_cleanup_game_processes(self.TAG)
                self.assertEqual([{"pid": 202, "started": "same-second"}], recorded)
            finally:
                climb.RUN_ROOT = old_root

    def test_missing_tag_recovery_clicks_only_the_verified_owned_dialog(self):
        with tempfile.TemporaryDirectory() as temporary:
            old_root = climb.RUN_ROOT
            climb.RUN_ROOT = Path(temporary)
            try:
                path = climb._cleanup_ownership_path(self.TAG)
                path.parent.mkdir(parents=True)
                path.write_text(json.dumps({
                    "tag": self.TAG,
                    "player_pid": 99,
                    "baseline_game_processes": [],
                    "game_processes": [{"pid": 456, "started": "owned"}],
                }))
                with mock.patch.object(climb, "installed_run_tag", return_value=None), \
                     mock.patch.object(climb, "owned_cleanup_game_processes",
                                       return_value=[456]), \
                     mock.patch.object(climb.gamelock, "acquire", return_value=True), \
                     mock.patch.object(climb.gamelock, "release"), \
                     mock.patch.object(climb, "busy", side_effect=["456", None]), \
                     mock.patch.object(climb, "run"), \
                     mock.patch.object(climb.time, "sleep"), \
                     mock.patch.object(climb.launcher, "stop",
                                       side_effect=[False, True]) as stop, \
                     mock.patch.object(climb, "recover_owned_exit_confirmation",
                                       return_value=True) as recover, \
                     mock.patch.object(climb, "dismiss_crash_dialogs"):
                    self.assertTrue(climb.teardown(self.TAG))
                recover.assert_called_once_with(self.TAG)
                self.assertEqual(2, stop.call_count)
                self.assertFalse(path.exists(), "a completed cleanup drops its receipt")
            finally:
                climb.RUN_ROOT = old_root

    def test_missing_tag_without_a_receipt_does_not_stop_a_game(self):
        with mock.patch.object(climb, "installed_run_tag", return_value=None), \
             mock.patch.object(climb, "busy", return_value="456"), \
             mock.patch.object(climb.gamelock, "acquire") as acquire, \
             mock.patch.object(climb.launcher, "stop") as stop:
            self.assertFalse(climb.teardown(self.TAG))
        acquire.assert_not_called()
        stop.assert_not_called()

    def test_recovery_refuses_to_click_when_another_app_is_frontmost(self):
        with mock.patch.object(climb, "owned_cleanup_game_processes", return_value=[456]), \
             mock.patch.object(climb.popup_clear, "frontmost", return_value="Terminal"), \
             mock.patch.object(climb.macos_window, "screenshot") as screenshot, \
             mock.patch.object(climb.macos_input, "click") as click:
            self.assertFalse(climb.recover_owned_exit_confirmation(self.TAG))
        screenshot.assert_not_called()
        click.assert_not_called()

    def test_recovery_clicks_the_detected_button_in_quartz_points(self):
        try:
            from PIL import Image, ImageDraw
        except ImportError:
            self.skipTest("Pillow is not installed")
        image = Image.new("RGB", (800, 600), (10, 10, 10))
        draw = ImageDraw.Draw(image)
        draw.rectangle((200, 240, 360, 264), fill=(190, 20, 20))
        draw.rectangle((400, 240, 560, 264), fill=(20, 80, 190))

        def screenshot(path, **_kwargs):
            image.save(path)
            return True

        with mock.patch.object(climb, "owned_cleanup_game_processes", return_value=[456]), \
             mock.patch.object(climb.popup_clear, "frontmost",
                               return_value="Civ6_Exe_Child"), \
             mock.patch.object(climb.macos_window, "desktop_size",
                               return_value=(400, 300)), \
             mock.patch.object(climb.macos_window, "screenshot",
                               side_effect=screenshot), \
             mock.patch.object(climb.macos_input, "click") as click:
            self.assertTrue(climb.recover_owned_exit_confirmation(self.TAG))
        click.assert_called_once_with(140, 126, hold_s=0.12, check=True)


class _NoWait:
    """The `time` module with `sleep` removed, and nothing else changed."""

    def __init__(self, real):
        self._real = real

    def sleep(self, seconds):
        pass

    def __getattr__(self, name):
        return getattr(self._real, name)


class FakeProc:
    """A play/brain process that starts, is waited on, and is already finished."""

    def __init__(self, *args, **kwargs):
        pass

    def wait(self, timeout=None):
        return 0

    def poll(self):
        return 0

    def send_signal(self, sig):
        pass


class _Harness:
    """Shared rig. NOT a TestCase — subclassing one re-runs all of its tests."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.logs = root / "logs"
        self.logs.mkdir()
        self.runs = root / "runs"
        self.runs.mkdir()
        self.native_logs = root / "native-logs"
        self.native_logs.mkdir()
        native_log_path = mock.patch.object(climb.env, "logs_dir", return_value=self.native_logs)
        native_log_path.start()
        self.addCleanup(native_log_path.stop)
        self.ledger = root / "ladder.jsonl"
        self.orders_bin = root / "civvis_orders"
        self.orders_bin.write_text("#!/bin/sh\n")

        self.saved = {name: getattr(climb, name) for name in
                      ("LEDGER", "BLOCKED_BACKOFF_S", "teardown", "busy",
                       "wake_steam", "outcome_of", "code_state", "RUN_ROOT",
                       "check_attempt_decider", "CRASH_REPORTS", "CRASH_REPORT_WAIT_S",
                       "start_ladder_backfill")}
        climb.start_ladder_backfill = mock.Mock()
        climb.LEDGER = self.ledger
        climb.RUN_ROOT = self.runs
        # Never this seat's own DiagnosticReports: a real Civ crash on the
        # machine running the suite must not leak into a test's run dir.
        self.crash_reports = root / "DiagnosticReports"
        self.crash_reports.mkdir()
        climb.CRASH_REPORTS = self.crash_reports
        # `sleep` is a no-op below, so a real wait would spin on the clock.
        climb.CRASH_REPORT_WAIT_S = 0.0
        climb.BLOCKED_BACKOFF_S = (0.0, 0.0, 0.0)   # the table, without the waiting
        climb.teardown = lambda *args, **kwargs: None
        climb.busy = lambda: None
        climb.check_attempt_decider = lambda *args: True
        self.woke = []
        climb.wake_steam = lambda: self.woke.append(1)

        self.saved_popen = climb.subprocess.Popen
        climb.subprocess.Popen = FakeProc
        self.saved_run = climb.run
        climb.run = lambda cmd, timeout=60.0: "deadbeef"
        # One program unless a test says otherwise; `code_state` gets its own suite.
        climb.code_state = lambda: "deadbeef"

        # The harness waits three seconds between starting the game and starting the
        # brain, which is right for a real launch and is pure dead time here. Without
        # this the suite runs for a minute, and a slow test is a test that gets
        # skipped — which is how the accounting defect survived in the first place.
        self.saved_time = climb.time
        climb.time = _NoWait(climb.time)

        self.steam = True
        # Model the desktop separately from the Steam process. Never read the test host's console.
        console = mock.patch.object(climb.launcher, "desktop_unavailable", return_value=False)
        self.no_desktop = console.start()
        self.addCleanup(console.stop)
        self.saved_steam = climb.launcher.steam_running
        self.saved_binary = climb.launcher.game_binary
        climb.launcher.steam_running = lambda: self.steam
        binary = root / "Civ6"
        binary.write_text("")
        climb.launcher.game_binary = lambda: binary
        self.busy_host: str | None = None
        self.saved_busy = climb.host_health.too_busy
        climb.host_health.too_busy = lambda: self.busy_host

        # ⚠⚠ AND EVERY PRECONDITION THAT LIVES IN THE DEVELOPER'S OWN HOME.
        # Steam and the game binary are stubbed above; the durable operator
        # HALT MARKER was not, and neither was the operator's VICTORY LANE
        # file. Both are real files on a Civilization VI seat, both are
        # consulted per attempt, and both are supposed to override what this
        # harness asks for -- that is their whole purpose. So on the seats
        # where these tests matter most they did not test the climb, they
        # tested the seat: `blocked_reason` returned the seat's halt and
        # `main()` wrote no ledger row, while `operator_victory_lane` replaced
        # the requested lane with the seat's own.
        #
        # Measured on `mbp-m5-max-128` against clean `origin/main`: 16 failures
        # and 6 errors, and 182 OK under an empty `HOME`. Twenty-two tests
        # across `ClimbBudgetTests`, `FrozenBuildTests`, `OneDeciderTests` and
        # `ResumeFromAutosaveTests` failed for a reason no diff could cause,
        # which is a validation nobody can read and nobody trusts.
        #
        # ⭐ DISCOVERED, NEVER LISTED. A hand-written list of state files is
        # complete the day it is written; this repository has paid for that
        # three times. Every `Path` constant these modules hold that points
        # into `$HOME` is redirected under the test's own temporary root, so a
        # constant added later is isolated the day it appears. Paths inside the
        # checkout itself (`HERE`) are left alone -- they are code, not state.
        # `RUN_ROOT` and `LEDGER` are already pointed at the temporary root
        # above and so are skipped here, keeping this sweep out of their way.
        #
        # The PATHS are redirected rather than the readers stubbed out, so each
        # marker is still genuinely READ -- through its own missing-file branch
        # -- and a regression that stopped consulting one would still be caught
        # by `BlockedReasonTests` and `TheOperatorsLaneOutlivesAStaleEnvironment`.
        # ⚠ Resolve BOTH sides. On macOS a relocated `HOME` under `/var/folders`
        # resolves to `/private/var/folders`, and comparing an unresolved
        # constant against a resolved home matched nothing -- the sweep silently
        # did nothing, which its own assertion below now refuses to allow.
        home = Path.home().resolve()
        checkout = Path(climb.__file__).resolve().parent.parent
        self.saved_home_state: list[tuple[object, str, Path]] = []
        for module in (climb, climb.gamelock, climb.launcher):
            for name, value in list(vars(module).items()):
                if not isinstance(value, Path):
                    continue
                resolved = Path(value).resolve()
                if not resolved.is_relative_to(home):
                    continue
                if resolved.is_relative_to(checkout):
                    continue          # code in this worktree, not seat state
                self.saved_home_state.append((module, name, value))
                setattr(module, name,
                        root / "home" / resolved.relative_to(home))
        self.assertTrue(self.saved_home_state,
                        "the sweep found nothing; it has stopped working")

    def tearDown(self):
        for name, value in self.saved.items():
            setattr(climb, name, value)
        climb.subprocess.Popen = self.saved_popen
        climb.run = self.saved_run
        climb.time = self.saved_time
        climb.launcher.steam_running = self.saved_steam
        climb.launcher.game_binary = self.saved_binary
        climb.host_health.too_busy = self.saved_busy
        for module, name, value in self.saved_home_state:
            setattr(module, name, value)
        self.tmp.cleanup()

    def climb_with(self, outcomes, attempts=3, argv_extra=(), revs=None):
        """Run main() with a scripted sequence of per-attempt outcomes.

        `revs` scripts what `code_state()` reports on successive calls, which is how
        a commit landing mid-batch is reproduced without one.
        """
        seq = list(outcomes)
        if revs is not None:
            pending = list(revs)
            climb.code_state = lambda: pending.pop(0) if pending else "deadbeef"

        def outcome_of(tag):
            # The play log is what a blocked row quotes, so write one like the real
            # harness would before reading it back.
            record = seq.pop(0) if seq else {"last_turn": None}
            return dict(record)

        climb.outcome_of = outcome_of
        argv = sys.argv
        sys.argv = ["climb", "--attempts", str(attempts),
                    "--orders-bin", str(self.orders_bin),
                    "--logs", str(self.logs), "--timeout", "0.1", *argv_extra]
        try:
            code = climb.main()
        finally:
            sys.argv = argv
        rows = [json.loads(line) for line in
                self.ledger.read_text().splitlines()] if self.ledger.exists() else []
        return code, rows

class AttemptDeciderPreflightTests(_Harness, unittest.TestCase):
    def setUp(self):
        super().setUp()
        for name in ("ensure_mirror", "ensure_popup_clear", "retire_stale_wedge_watchdog"):
            patcher = mock.patch.object(climb, name)
            patcher.start()
            self.addCleanup(patcher.stop)

    def test_requested_and_dealt_flags_are_checked_on_the_frozen_binary(self):
        import civ6_preflight
        climb.check_attempt_decider = self.saved["check_attempt_decider"]
        with mock.patch.object(civ6_preflight, "check_decider") as checked, \
             mock.patch.object(climb, "screen_words",
                               return_value=["--civvis-without", "screen-row"]):
            code, rows = self.climb_with(
                [{"last_turn": 150}], attempts=1,
                argv_extra=["--no-build", "--victory", "domination",
                            "--with", "new-policy", "--with", "second-policy",
                            "--without", "disabled-policy"])
        self.assertEqual(1, code)
        checked.assert_called_once()
        binary = Path(checked.call_args.args[1])
        self.assertNotEqual(self.orders_bin, binary)
        self.assertEqual(self.orders_bin.read_bytes(), binary.read_bytes())
        self.assertEqual({"with_": ["new-policy", "second-policy"],
                          "without": ["disabled-policy", "screen-row"],
                          "victory": "domination", "strategy": ""}, checked.call_args.kwargs)

    def test_batch_preflight_skips_duplicate_decider_spawn_and_caches_verified_arm(self):
        import civ6_preflight
        climb.check_attempt_decider = self.saved["check_attempt_decider"]
        preflight_cmds: list[list[str]] = []

        def fake_run(cmd, timeout=60.0):
            if any("civ6_preflight.py" in str(word) for word in cmd):
                preflight_cmds.append(list(cmd))
                return "preflight clear (0 warning(s))\n"
            return "deadbeef"

        climb.run = fake_run
        # 1. Two attempts with identical frozen binary SHA and identical arm:
        #    batch preflight passes --skip-decider (no --orders-bin spawn), and
        #    check_decider runs exactly ONCE across both attempts.
        with mock.patch.object(civ6_preflight, "check_decider") as checked, \
             mock.patch.object(climb, "stamp", side_effect=["20261224T010000Z", "20261224T020000Z"]), \
             mock.patch.object(climb, "screen_words", return_value=["--civvis-with", "arm-a"]):
            code, _rows = self.climb_with(
                [{"last_turn": 150}, {"last_turn": 160}], attempts=2,
                argv_extra=["--no-build", "--victory", "domination"])
        self.assertEqual(1, code)
        self.assertEqual(len(preflight_cmds), 1)
        self.assertIn("--skip-decider", preflight_cmds[0])
        self.assertNotIn("--orders-bin", preflight_cmds[0])
        checked.assert_called_once()

        # 2. Two attempts where a live-screen coin flip deals a DIFFERENT arm on
        #    attempt 2: check_decider probes each distinct arm once (2 calls total).
        with mock.patch.object(civ6_preflight, "check_decider") as checked_two, \
             mock.patch.object(climb, "stamp", side_effect=["20261224T030000Z", "20261224T040000Z"]), \
             mock.patch.object(
                 climb, "screen_words",
                 side_effect=lambda _args, tag: (
                     ["--civvis-with", "arm-a"] if "030000Z" in tag
                     else ["--civvis-without", "arm-a"]
                 ),
             ):
            code2, _rows2 = self.climb_with(
                [{"last_turn": 150}, {"last_turn": 160}], attempts=2,
                argv_extra=["--no-build", "--victory", "domination"])
        self.assertEqual(1, code2)
        self.assertEqual(checked_two.call_count, 2)
        self.assertEqual(checked_two.call_args_list[0].kwargs["with_"], ["arm-a"])
        self.assertEqual(checked_two.call_args_list[1].kwargs["without"], ["arm-a"])

    def test_rejected_arm_never_starts_a_player_or_records_a_game(self):
        climb.check_attempt_decider = lambda *args: False
        with mock.patch.object(climb.subprocess, "Popen") as player:
            code, rows = self.climb_with([], attempts=1, argv_extra=["--no-build"])
        self.assertEqual(4, code)
        self.assertEqual([], rows)
        player.assert_not_called()
        self.assertFalse(any(self.runs.glob("*/orders.sqlite")))

    def test_the_climb_runs_and_records_each_balanced_slot_with_its_native_result(self):
        policy = climb.VERIFICATION_POLICY_FILE
        policy.parent.mkdir(parents=True, exist_ok=True)
        policy.write_text(
            "CIVVIS_SEAT_DIFFICULTY_SCHEDULE=blocks\n"
            "CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_PRINCE:1,DIFFICULTY_DEITY:1\n"
            "CIVVIS_SEAT_MAP=Pangaea.lua\nCIVVIS_SEAT_MAP_SIZE=MAPSIZE_DUEL\n"
            "CIVVIS_SEAT_LEADER=LEADER_SIMON_BOLIVAR\n"
            "CIVVIS_SEAT_DEITY_LEADERS=LEADER_SHAKA,LEADER_TOMYRIS\n")
        disabled = ["VICTORY_TECHNOLOGY", "VICTORY_CULTURE", "VICTORY_RELIGIOUS",
                    "VICTORY_DIPLOMATIC"]
        records, picked = [{}, {}], []

        class RecordingPlayer(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                tag = argv[argv.index("--tag") + 1]
                difficulty = argv[argv.index("--difficulty") + 1]
                leader = argv[argv.index("--leader") + 1]
                record = records[len(picked)]
                picked.append((tag, difficulty, leader))
                record.update(last_turn=250, seat={
                    "ctx": "agent", "kind": "seat", "run": tag, "difficulty": difficulty,
                    "map": "Pangaea.lua", "size": "MAPSIZE_DUEL", "players": 2,
                    "speed": "GAMESPEED_ONLINE", "ruleset": "RULESET_EXPANSION_2",
                    "max_turns": 250, "leader": leader,
                    "victories": {"conquest": True, "score": True, "technology": False,
                                  "culture": False, "religious": False, "diplomatic": False},
                }, outcome={"ctx": "agent", "run": tag, "kind": "victory", "won": False,
                            "victory_type": "VICTORY_SCORE", "turns_played": 250})
                super().__init__(argv, *args, **kwargs)

        with mock.patch.object(climb, "run_tag_prefix", return_value="civvis-t9-"), \
             mock.patch.object(climb, "stamp", side_effect=["20261201T010000Z", "20261201T020000Z"]), \
             mock.patch.object(climb, "victories_off_policy", return_value=disabled), \
             mock.patch.object(climb.random.SystemRandom, "shuffle", lambda _, order: order.sort()), \
             mock.patch.object(climb.subprocess, "Popen", RecordingPlayer):
            code, rows = self.climb_with(records, attempts=2,
                                         argv_extra=["--no-build", "--max-turns", "250"])
        self.assertEqual(code, 1)
        self.assertEqual([(difficulty, leader) for _, difficulty, leader in picked], [
            ("DIFFICULTY_DEITY", "LEADER_SHAKA"),
            ("DIFFICULTY_PRINCE", "LEADER_SIMON_BOLIVAR"),
        ])
        self.assertEqual([row["difficulty_block"]["slot"] for row in rows], [1, 2])
        self.assertEqual([row["difficulty_asked"] for row in rows],
                         [difficulty for _, difficulty, _ in picked])
        self.assertEqual([row["leader_asked"] for row in rows], [leader for _, _, leader in picked])
        self.assertEqual(rows[0]["difficulty_block"]["leader"], "LEADER_SHAKA")
        self.assertNotIn("leader", rows[1]["difficulty_block"])
        cursor = json.loads(next((self.runs / ".difficulty-blocks").glob("*.json")).read_text())
        self.assertEqual((cursor["block"], cursor["cursor"], cursor["pending"]), (1, 2, None))


class SavedGameDiagnostics(_Harness, unittest.TestCase):
    def setUp(self):
        super().setUp()
        for name in ("ensure_mirror", "ensure_popup_clear"):
            patcher = mock.patch.object(climb, name)
            patcher.start()
            self.addCleanup(patcher.stop)
        self.input = Path(self.tmp.name) / "AutoSave_0170.Civ6Save"
        self.input.write_bytes(b"exact saved board\x00\xff")
        self.words = ("--load-save", str(self.input),
                      "--diagnostic-label", "Congress denial replay")

    def result(self):
        paths = list(self.runs.glob("*/diagnostic-result.json"))
        self.assertEqual(len(paths), 1)
        return json.loads(paths[0].read_text())

    def test_initial_launch_uses_archived_bytes_and_is_not_a_fresh_sample(self):
        spawned = []
        test = self

        class Recording(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                spawned.append(argv)
                tag = argv[argv.index("--tag") + 1]
                marker = json.loads((test.runs / tag / "native-diagnostic.json").read_text())
                selected = Path(argv[argv.index("--load-save") + 1])
                test.assertNotEqual(selected, test.input)
                test.assertEqual(selected.read_bytes(), test.input.read_bytes())
                manifest = json.loads(Path(marker["input_manifest"]).read_text())
                test.assertEqual(marker["input_sha256"], manifest["sha256"])
                test.assertIsNone(manifest["last_observed_turn"])
                test.assertEqual(argv[argv.index("--civvis-refresh-seconds") + 1], "0.0")
                test.input.write_bytes(b"a later autosave rotation")
                test.assertEqual(selected.read_bytes(), b"exact saved board\x00\xff")
                super().__init__(argv, *args, **kwargs)

        with mock.patch.object(climb.subprocess, "Popen", Recording):
            code, rows = self.climb_with([{"last_turn": 221}], attempts=1,
                                         argv_extra=self.words)
        self.assertEqual(code, 1)
        self.assertEqual(rows, [])
        self.assertFalse(self.ledger.exists())
        self.assertEqual(len(spawned), 1)
        self.assertEqual(self.result()["diagnostic"]["label"], "Congress denial replay")

    def test_recovery_inherits_the_label_before_its_player_starts(self):
        selected = Path(self.tmp.name) / "AutoSave_0207.Civ6Save"
        selected.write_bytes(b"recovery input")
        markers = []
        test = self

        class Recording(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                tag = argv[argv.index("--tag") + 1]
                markers.append(json.loads((test.runs / tag / "native-diagnostic.json").read_text()))
                super().__init__(argv, *args, **kwargs)

        with mock.patch.object(climb.subprocess, "Popen", Recording), \
             mock.patch.object(climb, "wait_watching_the_turn", side_effect=["frozen", "exited"]), \
             mock.patch.object(climb, "_recent_autosaves", return_value=[selected]):
            _, rows = self.climb_with([{"last_turn": 208}, {"last_turn": 221}],
                                     attempts=1, argv_extra=self.words)
        self.assertEqual(rows, [])
        self.assertEqual(len(markers), 2)
        self.assertEqual(markers[0], markers[1])
        self.assertEqual(self.result()["last_turn"], 221)
        self.assertEqual(len(self.result()["resumes"]), 1)

    def test_unarchivable_input_refuses_before_launch(self):
        with mock.patch.object(climb.civ6_save_snapshot, "snapshot", side_effect=OSError("disk full")), \
             mock.patch.object(climb.subprocess, "Popen") as popen:
            code, rows = self.climb_with([], attempts=1, argv_extra=self.words)
        self.assertEqual(code, 4)
        self.assertEqual(rows, [])
        popen.assert_not_called()

    def test_changed_source_does_not_change_diagnostic_recovery(self):
        spawned = []
        test = self
        selected = Path(self.tmp.name) / "AutoSave_0207.Civ6Save"
        selected.write_bytes(b"recovery input")
        first_image = self.orders_bin.read_bytes()

        class Recording(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                spawned.append(argv)
                super().__init__(argv, *args, **kwargs)

        calls = 0

        def finish(*args):
            nonlocal calls
            calls += 1
            if calls == 1:
                test.orders_bin.write_bytes(b"different decider")
                return "frozen"
            return "exited"

        with mock.patch.object(climb.subprocess, "Popen", Recording), \
             mock.patch.object(climb, "wait_watching_the_turn", side_effect=finish), \
             mock.patch.object(climb, "_recent_autosaves", return_value=[selected]):
            _, rows = self.climb_with([{"last_turn": 208}, {"last_turn": 221}], attempts=1,
                                     argv_extra=self.words)
        self.assertEqual(rows, [])
        self.assertEqual(len(spawned), 2)
        images = [Path(argv[argv.index("--civvis-bin") + 1]) for argv in spawned]
        self.assertEqual(images[0], images[1])
        self.assertEqual(images[0].read_bytes(), first_image)
        self.assertEqual(len(self.result()["resumes"]), 1)

    def test_no_native_turn_is_a_single_failed_diagnostic_start(self):
        with mock.patch.object(climb.subprocess, "Popen", wraps=FakeProc) as popen:
            code, rows = self.climb_with([{"last_turn": None}], attempts=1,
                                         argv_extra=self.words)
        self.assertEqual(code, 3)
        self.assertEqual(rows, [])
        self.assertEqual(popen.call_count, 1)
        self.assertIsNone(self.result()["attempt"])

    def test_ambiguous_or_unfrozen_diagnostics_are_rejected_before_seat_work(self):
        cases = [(2, self.words), (1, ("--load-save", str(self.input))),
                 (1, ("--diagnostic-label", "orphan")),
                 (1, (*self.words, "--no-pin")),
                 (1, (*self.words, "--refresh-seconds", "30")),
                 (1, (*self.words, "--screen-gene", "air-surge-2"))]
        for attempts, words in cases:
            with self.subTest(words=words, attempts=attempts), \
                 mock.patch.object(climb, "busy") as busy, \
                 self.assertRaises(SystemExit) as error:
                self.climb_with([], attempts=attempts, argv_extra=words)
            self.assertEqual(error.exception.code, 2)
            busy.assert_not_called()


class DeciderRebuildTests(unittest.TestCase):
    """The climb rebuilds this checkout's own decider before it plays; a supplied
    binary is left alone. See `refresh_orders_binary`."""

    def test_a_supplied_binary_is_not_rebuilt(self):
        with tempfile.TemporaryDirectory() as tmp:
            supplied = Path(tmp) / "civvis_orders"
            supplied.write_bytes(b"x")
            with mock.patch.object(climb.subprocess, "run") as run:
                note = climb.refresh_orders_binary(supplied)
            run.assert_not_called()
            self.assertIn("supplied binary", note)

    def test_the_default_binary_is_rebuilt_with_cargo_release(self):
        default = climb.HERE.parent / "target" / "release" / "civvis_orders"
        with mock.patch.object(climb.subprocess, "run") as run, \
                mock.patch.object(climb, "code_state", lambda: "cafef00d"):
            run.return_value = mock.Mock(returncode=0, stdout="", stderr="")
            note = climb.refresh_orders_binary(default)
        run.assert_called_once()
        cmd = run.call_args.args[0]
        self.assertEqual(cmd[:3], ["cargo", "build", "--release"])
        self.assertIn("--locked", cmd)
        self.assertEqual(cmd[-2:], ["--bin", "civvis_orders"])
        self.assertEqual(run.call_args.kwargs["cwd"], str(climb.HERE.parent))
        self.assertIn("cafef00d", note)

    def test_a_failed_rebuild_is_named_and_the_batch_goes_on(self):
        default = climb.HERE.parent / "target" / "release" / "civvis_orders"
        with mock.patch.object(climb.subprocess, "run") as run:
            run.return_value = mock.Mock(returncode=101, stdout="", stderr="error: boom")
            note = climb.refresh_orders_binary(default)
        self.assertIn("FAILED", note)
        self.assertIn("boom", note)

    def test_no_build_skips_the_rebuild(self):
        default = climb.HERE.parent / "target" / "release" / "civvis_orders"
        with mock.patch.object(climb.subprocess, "run") as run:
            note = climb.refresh_orders_binary(default, enabled=False)
        run.assert_not_called()
        self.assertIn("--no-build", note)


class DeciderProvenanceTests(unittest.TestCase):
    """The climb names the executable, not only the Python bridge checkout."""

    def test_the_attempt_log_line_names_the_binary_digest_and_source(self):
        with tempfile.TemporaryDirectory() as tmp:
            binary = Path(tmp) / "civvis_orders"
            binary.write_bytes(b"decider image")
            line = climb.decider_provenance_line(binary)
            expected_sha = climb.hashlib.sha256(b"decider image").hexdigest()
            with mock.patch.object(climb, "binary_sha256",
                                   side_effect=AssertionError("should not re-hash")):
                cached_line = climb.decider_provenance_line(binary, digest=expected_sha)

        self.assertIn("revision=unknown", line)
        self.assertIn("source=unverified-binary", line)
        self.assertIn(expected_sha, line)
        self.assertIn(str(binary), line)
        self.assertEqual(cached_line, line)

    def test_reload_keeps_the_original_decider_after_its_checkout_rebuilds(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            checkout = root / "checkout"
            binary = checkout / "target" / "release" / "civvis_orders"
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b"first tested image")
            (checkout / ".git").mkdir()
            revision = "a" * 40
            with mock.patch.object(climb, "RUN_ROOT", root / "runs"), \
                 mock.patch.object(civ6_brain, "local_revision", return_value=revision):
                frozen = climb.freeze_attempt_decider(binary, "king-game")
                binary.write_bytes(b"different rebuild")
                self.assertEqual(frozen.read_bytes(), b"first tested image")
                self.assertEqual(civ6_brain.binary_provenance(frozen),
                                 (revision, "attempt-snapshot"))
                self.assertEqual(climb.binary_sha256(frozen),
                                 climb.hashlib.sha256(b"first tested image").hexdigest())
                with self.assertRaises(FileExistsError):
                    climb.freeze_attempt_decider(binary, "king-game")
                frozen.write_bytes(b"tampered snapshot")
                self.assertEqual(civ6_brain.binary_provenance(frozen),
                                 (None, "attempt-snapshot-unverified"))

    def test_interrupted_manifest_write_leaves_no_partial_snapshot_and_can_retry(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            binary = root / "source"
            binary.write_bytes(b"first image")
            snapshots = root / "decider-snapshots"
            write_text = Path.write_text

            def interrupt_manifest(path, *args, **kwargs):
                if path.name in ("civvis_orders.provenance.json", "civvis_orders.provenance.json.tmp"):
                    raise OSError("injected interrupted manifest write")
                return write_text(path, *args, **kwargs)

            with mock.patch.object(climb, "RUN_ROOT", root / "runs"):
                with mock.patch.object(Path, "write_text", interrupt_manifest):
                    with self.assertRaisesRegex(OSError, "interrupted manifest"):
                        climb.freeze_attempt_decider(binary, "same-second")
                self.assertEqual(list(snapshots.iterdir()), [])
                frozen = climb.freeze_attempt_decider(binary, "same-second")
                self.assertEqual(frozen.read_bytes(), b"first image")
                self.assertEqual(climb.freeze_attempt_decider(binary, "same-second"), frozen)

    def test_concurrent_publication_keeps_the_first_pair_and_reuses_only_identical_bytes(self):
        for different in (True, False):
            with self.subTest(different=different), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                first = root / "first"
                other = root / "other"
                first.write_bytes(b"first image")
                other.write_bytes(b"other image" if different else b"first image")
                actual_rename = climb.os.rename
                published = []

                def competing_rename(source, target):
                    # Publish the first image after the other image has been
                    # staged but before its directory reaches the public tag.
                    if not published:
                        published.append(None)
                        published[0] = climb.freeze_attempt_decider(first, "same-second")
                    return actual_rename(source, target)

                with mock.patch.object(climb, "RUN_ROOT", root / "runs"), \
                     mock.patch.object(climb.os, "rename", side_effect=competing_rename):
                    if different:
                        with self.assertRaises(FileExistsError):
                            climb.freeze_attempt_decider(other, "same-second")
                    else:
                        self.assertEqual(climb.freeze_attempt_decider(other, "same-second"),
                                         published[0])
                self.assertEqual(published[0].read_bytes(), b"first image")
                manifest = json.loads(published[0].with_suffix(".provenance.json").read_text())
                self.assertEqual(manifest["source_path"], str(first.resolve()))
                self.assertEqual(manifest["sha256"], climb.binary_sha256(published[0]))

    def test_copy_fallback_keeps_executable_mode_and_still_detects_changed_source(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            binary = root / "source"
            binary.write_bytes(b"first image")
            binary.chmod(0o751)
            with mock.patch.object(climb, "RUN_ROOT", root / "runs"):
                with mock.patch.object(climb, "_clone_attempt_binary", return_value=False) as clone:
                    frozen = climb.freeze_attempt_decider(binary, "portable")
                clone.assert_called_once()
                self.assertEqual(frozen.stat().st_mode & 0o777, 0o751)
                self.assertEqual(frozen.read_bytes(), b"first image")

                def change_during_clone(*args):
                    binary.write_bytes(b"a rebuilt executable")
                    return False

                with mock.patch.object(climb, "_clone_attempt_binary", side_effect=change_during_clone):
                    with self.assertRaisesRegex(OSError, "decider changed while copying"):
                        climb.freeze_attempt_decider(binary, "rebuild")
                self.assertFalse((frozen.parent.parent / "rebuild").exists())


class BlockedReasonTests(unittest.TestCase):
    def test_explicit_operator_halt_is_reported_before_launcher_checks(self):
        halt = ("the game is explicitly halted since 2026-08-31T23:16:59Z "
                "(reason: protected run); run gamelock.py --resume before "
                "starting another game")
        with mock.patch.object(climb.gamelock, "operator_halt_description",
                               return_value=halt), \
             mock.patch.object(climb.launcher, "steam_running") as steam, \
             mock.patch.object(climb.launcher, "game_binary") as binary:
            self.assertEqual(climb.blocked_reason(), halt)

        steam.assert_not_called()
        binary.assert_not_called()


class TheHarnessOwnsItsOwnSeatState(_Harness, unittest.TestCase):
    """The suite must not read the seat's own operator state.

    Every other precondition `blocked_reason` checks was already stubbed in
    `_Harness.setUp`; the durable halt marker was not, and it is the one that
    is routinely PRESENT on a Civilization VI seat. That made twenty-two tests
    in four classes fail on this machine against clean `origin/main` and pass
    under an empty `HOME` -- a red that no diff could cause and no reader
    could act on.
    """

    def test_no_state_path_still_points_into_the_real_home(self):
        """The sweep's own check: after setUp, nothing these modules read is
        under `$HOME` any more except the checkout itself."""
        home = Path.home().resolve()
        checkout = Path(climb.__file__).resolve().parent.parent
        leaks = []
        for module in (climb, climb.gamelock, climb.launcher):
            for name, value in sorted(vars(module).items()):
                if not isinstance(value, Path):
                    continue
                resolved = Path(value).resolve()
                if resolved.is_relative_to(home) and not resolved.is_relative_to(
                        checkout):
                    leaks.append(f"{module.__name__}.{name} = {resolved}")
        self.assertEqual(leaks, [], "these still read the developer's own home")

    def test_the_halt_marker_and_the_lane_file_start_absent(self):
        """An unhalted, unpinned seat is what an unconfigured test should see."""
        self.assertFalse(Path(climb.gamelock.OPERATOR_HALT).exists())
        self.assertFalse(Path(climb.VICTORY_LANE_FILE).exists())

    def test_an_unhalted_seat_plays_the_whole_batch(self):
        """The regression these three attempts stand for: with no halt present
        the batch runs and writes its rows, whatever the real seat is doing.

        `1` is three attempts played without a win, which is a RESULT; `3` is
        the blocked exit that says no conclusion is available, and is what the
        seat's real halt marker used to produce here.
        """
        code, rows = self.climb_with(
            [{"last_turn": 120, "last_score": 200}] * 3, attempts=3)
        self.assertEqual(code, 1, "three games played and none won")
        self.assertEqual(len(rows), 3)
        for row in rows:
            self.assertIsNotNone(row["attempt"], "a played game spends a rung")

    def test_a_halt_at_the_redirected_path_still_blocks(self):
        """Redirecting the PATH rather than stubbing the reader keeps the halt
        genuinely wired: written to where the suite now points, it blocks."""
        marker = Path(climb.gamelock.OPERATOR_HALT)
        marker.parent.mkdir(parents=True, exist_ok=True)
        marker.write_text(json.dumps({
            "pid": 1, "since": "2026-09-09T00:00:00Z", "reason": "test halt",
        }))
        reason = climb.blocked_reason()
        self.assertIsNotNone(reason, "a halt marker must still stop a start")
        self.assertIn("explicitly halted", reason)
        self.assertIn("test halt", reason)
        code, rows = self.climb_with([{"last_turn": 120}], attempts=1)
        self.assertEqual(code, 3,
                         "a halted batch is the no-conclusion exit, not a loss")
        self.assertEqual(rows, [],
                         "a game that never started is not a ledger row")

    def test_a_lane_file_at_the_redirected_path_still_overrides(self):
        """The other half of the leak, and the same fidelity argument: the
        operator's lane file is MEANT to override the requested lane
        (`TheOperatorsLaneOutlivesAStaleEnvironment`). Redirecting the path
        keeps that wired, where stubbing the reader would have hidden it -- and
        it is the seat's real `science` pin that used to answer for
        `--victory domination`.
        """
        lane = Path(climb.VICTORY_LANE_FILE)
        lane.parent.mkdir(parents=True, exist_ok=True)
        lane.write_text("culture\n")
        warnings: list[str] = []
        self.assertEqual(
            climb.operator_victory_lane("domination", warn=warnings.append),
            "culture")
        self.assertTrue(any("overriding" in line for line in warnings))
        lane.unlink()
        self.assertEqual(climb.operator_victory_lane("domination"), "domination")


class ClimbBudgetTests(_Harness, unittest.TestCase):
    def test_backfill_starts_before_preflight_and_retries_between_attempts(self):
        sequence = mock.Mock()
        sequence.backfill.return_value = mock.sentinel.worker
        sequence.preflight.return_value = "preflight clear"
        with mock.patch.object(climb, "start_ladder_backfill", sequence.backfill), \
             mock.patch.object(climb, "run", sequence.preflight):
            self.climb_with([{"last_turn": 110}, {"last_turn": 140}], attempts=2)
        self.assertEqual(sequence.mock_calls[0], mock.call.backfill(self.logs))
        self.assertEqual(sequence.mock_calls[1][0], "preflight")
        calls = sequence.backfill.call_args_list
        self.assertEqual(calls, [mock.call(self.logs), mock.call(self.logs, mock.sentinel.worker)])

    # ---- the regression itself -------------------------------------------------

    def test_dead_steam_spends_no_attempts(self):
        """The 2026-07-31 batch: Steam gone, and the budget must survive untouched."""
        self.steam = False
        code, rows = self.climb_with([], attempts=3)

        self.assertEqual(code, 3, "a batch with no games played is not a loss")
        self.assertEqual(rows, [], "a game that never started is not a ledger row")
        self.assertTrue(self.woke, "it should try to bring Steam back")

    def test_missing_desktop_does_not_wake_steam_or_consume_an_attempt(self):
        self.no_desktop.return_value = True
        self.steam = False
        code, rows = self.climb_with([], attempts=3)
        self.assertEqual((code, rows), (3, []))
        self.assertFalse(self.woke)
        self.assertEqual(list(self.logs.iterdir()), [])

    def test_the_first_game_after_desktop_recovery_is_attempt_one(self):
        self.no_desktop.side_effect = [True, False]
        code, rows = self.climb_with([{"last_turn": 178}], attempts=1)
        self.assertEqual(code, 1)
        self.assertEqual([row["attempt"] for row in rows], [1])
        self.assertFalse(self.woke)

    def test_a_busy_host_spends_no_attempts(self):
        self.busy_host = "this host is too busy to play: its load is 90"
        code, rows = self.climb_with([], attempts=3)
        self.assertEqual((code, rows), (3, []))
        self.assertFalse(self.woke, "the game's client is not what is wrong")

    def test_blocked_start_never_reaches_the_game(self):
        """No run directory, no logs, no mod sync — the gate is BEFORE all of it."""
        self.steam = False
        self.climb_with([], attempts=3)
        self.assertEqual(list(self.logs.iterdir()), [],
                         "a blocked start must not leave empty logs behind")

    # ---- the same judgement, made after the fact --------------------------------

    def test_a_run_with_no_turn_is_a_hole_not_a_loss(self):
        """Steam can die AFTER the gate passes; the record has to be judged too."""
        code, rows = self.climb_with(
            [{"last_turn": None}, {"last_turn": None}, {"last_turn": None}],
            attempts=3)

        self.assertEqual(code, 3)
        self.assertEqual(len(rows), 3, "the holes are still written down")
        for row in rows:
            self.assertIsNone(row["attempt"], "a hole holds no attempt number")
            self.assertIn("blocked", row)

    def test_a_hole_carries_the_reason_it_failed(self):
        (self.logs / "x").write_text("")   # keep the dir; tag names are timestamps
        code, rows = self.climb_with([{"last_turn": None}], attempts=1)
        self.assertTrue(rows[0]["blocked"], "an unexplained hole helps nobody")

    # ---- and a real game still counts exactly once -------------------------------

    def test_measured_runs_spend_exactly_one_rung_each(self):
        code, rows = self.climb_with(
            [{"last_turn": 190, "last_score": 267},
             {"last_turn": 240, "last_score": 119},
             {"last_turn": 104, "last_score": 140}],
            attempts=3)

        self.assertEqual(code, 1, "played out, no win")
        self.assertEqual([r["attempt"] for r in rows], [1, 2, 3])

    def test_holes_do_not_renumber_the_attempts_around_them(self):
        """A batch is compared row to row later; the numbering has to stay honest."""
        code, rows = self.climb_with(
            [{"last_turn": 190}, {"last_turn": None}, {"last_turn": 240}],
            attempts=2)

        played = [r["attempt"] for r in rows if r["attempt"] is not None]
        self.assertEqual(played, [1, 2], "the hole did not consume attempt 2")
        self.assertEqual(code, 1)

    def test_a_blocked_streak_is_broken_by_a_real_game(self):
        """Three holes then a game must not trip the give-up bound (table is 3)."""
        code, rows = self.climb_with(
            [{"last_turn": None}, {"last_turn": None}, {"last_turn": 190},
             {"last_turn": None}, {"last_turn": 240}],
            attempts=2)

        self.assertEqual(code, 1, "the streak reset, so it kept playing")
        self.assertEqual([r["attempt"] for r in rows if r["attempt"]], [1, 2])

    def test_a_retry_plays_the_switches_dealt_with_its_lane(self):
        """A conductor deals a lane and its victory switches together, and the
        next game's as soon as one launches. A retry in the same batch keeps
        the batch's lane, so it keeps the batch's switches: read per attempt,
        five locked-screen starts on 12-17 each armed the diplomatic lane under
        a newer deal's switches, with Diplomatic off."""
        commands = []

        class RecordingPlayer(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                commands.append(list(argv))
                super().__init__(argv, *args, **kwargs)

        dealt = iter([["VICTORY_RELIGIOUS"], ["VICTORY_DIPLOMATIC"], ["VICTORY_CULTURE"]])
        with mock.patch.object(climb, "victories_off_policy",
                               side_effect=lambda *a, **k: next(dealt)), \
             mock.patch.object(climb.subprocess, "Popen", RecordingPlayer):
            code, rows = self.climb_with([{"last_turn": None}, {"last_turn": 190}], attempts=1)
        plays = [c for c in commands if any(str(w).endswith("civ6_play.py") for w in c)]
        self.assertEqual(len(plays), 2, plays)
        for command in plays:
            self.assertIn("--victories-off=VICTORY_RELIGIOUS", command)


class AClosedVictoryIsNotPlayedFor(_Harness, unittest.TestCase):
    """The lane and the victory switches are two policy keys. 10 of 36 Deity
    games of 2026-12-20..24 were assigned a victory that was off, and played
    that lane's own rules for it."""

    def lane(self, lane, off):
        said = []
        return climb.open_victory_lane(lane, off, warn=said.append), said

    def test_a_closed_lane_becomes_science(self):
        for lane in ("religious", "diplomatic"):
            got, said = self.lane(lane, ["VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"])
            self.assertEqual(got, "science")
            self.assertIn(f"the {lane} victory is off", said[0])

    def test_an_open_lane_is_left_alone(self):
        for lane in climb.VICTORY_LANES:
            self.assertEqual(self.lane(lane, []), (lane, []))
        self.assertEqual(self.lane("religious", ["VICTORY_DIPLOMATIC"]), ("religious", []))
        self.assertEqual(self.lane("civvis", list(climb.VICTORY_TYPES)), ("civvis", []))

    def test_with_science_off_too_no_lane_is_assigned(self):
        off = [v for v in climb.VICTORY_TYPES if v not in ("VICTORY_CONQUEST", "VICTORY_SCORE")]
        for lane in ("science", "culture", "religious", "diplomatic"):
            self.assertEqual(self.lane(lane, off)[0], "civvis")
        self.assertEqual(self.lane("domination", off), ("domination", []))

    def test_every_lane_but_civvis_names_a_victory(self):
        self.assertEqual(set(climb.LANE_VICTORIES), set(climb.VICTORY_LANES) - {"civvis"})
        self.assertEqual(set(climb.LANE_VICTORIES.values()), set(climb.VICTORY_TYPES))

    def played(self, off, argv_extra=()):
        commands = []

        class RecordingPlayer(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                commands.append(list(argv))
                super().__init__(argv, *args, **kwargs)

        with mock.patch.object(climb, "victories_off_policy", return_value=off), \
             mock.patch.object(climb.subprocess, "Popen", RecordingPlayer):
            _, rows = self.climb_with([{"last_turn": 190}], attempts=1,
                                      argv_extra=["--victory", "religious", *argv_extra])
        play, = [c for c in commands if any(str(w).endswith("civ6_play.py") for w in c)]
        return play[play.index("--civvis-victory") + 1], rows[0]

    def test_the_game_and_its_row_carry_the_lane_played(self):
        lane, row = self.played(["VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"])
        self.assertEqual((lane, row["victory_target"], row["victory_dealt"]),
                         ("science", "science", "religious"))

    def test_an_open_religious_game_is_played_as_dealt(self):
        lane, row = self.played(["VICTORY_DIPLOMATIC"])
        self.assertEqual((lane, row["victory_target"]), ("religious", "religious"))
        self.assertNotIn("victory_dealt", row)


class FrozenBuildTests(_Harness, unittest.TestCase):
    """A batch is a comparison, so every row in it has to be the same program.

    ⚠ THE REAL CASE: the ladder was deliberately frozen at `1ee5dcb` with eleven
    attempts queued, a commit landed at 12:45, and attempts 14 onward silently ran
    `23878b2` under the same column headings. `code_rev` recorded the change and
    nothing enforced the freeze — it existed only as an intention.
    """

    def test_a_commit_mid_batch_ends_the_batch(self):
        code, rows = self.climb_with(
            [{"last_turn": 191, "last_score": 267},
             {"last_turn": 240, "last_score": 119}],
            attempts=6,
            # pin, attempt 1, attempt 2, then the 12:45 commit lands
            revs=["1ee5dcb", "1ee5dcb", "1ee5dcb", "23878b2"])

        self.assertEqual(code, 4, "a changed build is not a played-out batch")
        self.assertEqual([r["code_rev"] for r in rows], ["1ee5dcb", "1ee5dcb"])
        self.assertEqual(len(rows), 2, "no row was written for the new program")

    def test_no_pin_lets_revisions_mix_when_asked(self):
        code, rows = self.climb_with(
            [{"last_turn": 191}, {"last_turn": 240}],
            attempts=2, argv_extra=("--no-pin",),
            revs=["1ee5dcb", "23878b2"])

        self.assertEqual(code, 1, "played out")
        self.assertEqual([r["code_rev"] for r in rows], ["1ee5dcb", "23878b2"])

    def test_an_unchanged_build_runs_the_whole_batch(self):
        code, rows = self.climb_with(
            [{"last_turn": 191}, {"last_turn": 240}, {"last_turn": 104}],
            attempts=3, revs=["1ee5dcb"] * 8)

        self.assertEqual(code, 1)
        self.assertEqual(len(rows), 3)

    def test_a_supplied_binary_rebuild_ends_the_pinned_batch(self):
        original = climb.freeze_attempt_decider
        launches = []

        def mutate_after_freeze(source, tag):
            image = original(source, tag)
            if not launches:
                self.orders_bin.write_bytes(b"new executable image")
            launches.append(image)
            return image

        with mock.patch.object(climb, "stamp", side_effect=[
                "20260928T000000Z", "20260928T000001Z"]), \
             mock.patch.object(climb, "freeze_attempt_decider",
                               side_effect=mutate_after_freeze), \
             mock.patch.object(climb.subprocess, "Popen", wraps=FakeProc) as popen:
            code, rows = self.climb_with(
                [{"last_turn": 191}, {"last_turn": 240}], attempts=2)
        self.assertEqual(code, 4)
        self.assertEqual(len(rows), 1)
        players = [call for call in popen.call_args_list
                   if any(Path(arg).name == "civ6_play.py" for arg in call.args[0])]
        self.assertEqual(len(players), 1)
        self.assertEqual(launches[0].read_bytes(), b"#!/bin/sh\n")

    def test_a_dirty_tree_that_changes_also_ends_the_batch(self):
        """An edit to uncommitted work is a new program too, and `+dirty` hid it."""
        code, rows = self.climb_with(
            [{"last_turn": 191}], attempts=3,
            revs=["1ee5dcb+9f2c1e04", "1ee5dcb+9f2c1e04", "1ee5dcb+a7b0c331"])

        self.assertEqual(code, 4)
        self.assertEqual(len(rows), 1)


class CodeStateTests(unittest.TestCase):
    """`rev+dirty` cannot tell two uncommitted states apart. The fingerprint can."""

    def setUp(self):
        self.saved_run = climb.run

    def tearDown(self):
        climb.run = self.saved_run

    def _state(self, rev, diff="", status=""):
        def fake(cmd, timeout=60.0):
            if "rev-parse" in cmd:
                return rev
            return status if "status" in cmd else diff
        climb.run = fake
        return climb.code_state()

    def test_a_clean_tree_is_named_by_its_revision_alone(self):
        self.assertEqual(self._state("1ee5dcb\n"), "1ee5dcb")

    def test_two_different_dirty_trees_get_different_names(self):
        one = self._state("1ee5dcb\n", diff="diff --git a/x b/x\n+one\n")
        two = self._state("1ee5dcb\n", diff="diff --git a/x b/x\n+two\n")
        self.assertNotEqual(one, two, "this is the whole point of the fingerprint")
        self.assertTrue(one.startswith("1ee5dcb+"))

    def test_the_same_dirty_tree_keeps_its_name(self):
        diff = "diff --git a/x b/x\n+same\n"
        self.assertEqual(self._state("1ee5dcb\n", diff=diff),
                         self._state("1ee5dcb\n", diff=diff))

    def test_a_new_untracked_tool_changes_the_name(self):
        """A file that appears mid-session changes what runs; `git diff` cannot see it."""
        clean = self._state("1ee5dcb\n")
        added = self._state("1ee5dcb\n", status="?? tools/civ6_newthing.py\n")
        self.assertNotEqual(clean, added)

    def test_a_git_failure_is_never_accepted_as_a_revision(self):
        """`run()` returns stdout+stderr, so a non-repo handed back its own error.

        The ledger recorded rows whose identity was the words `fatal: not a git
        repository`, and the hash appended to it was a hash of that same message —
        so every non-repo tree pinned alike. Two different programs, one name, which
        is precisely what this function exists to prevent.
        """
        name = self._state("fatal: not a git repository (or any of the "
                           "parent directories): .git\n")
        self.assertNotIn("fatal", name)
        self.assertNotIn(" ", name)
        self.assertTrue(name.startswith("nogit+"), name)

    def test_two_non_git_trees_that_differ_get_different_names(self):
        """The old code gave both the same name, because it hashed the error text."""
        import pathlib
        import tempfile

        def name_for(body):
            with tempfile.TemporaryDirectory() as tmp:
                root = pathlib.Path(tmp)
                (root / "tools").mkdir()
                (root / "tools" / "civ6_play.py").write_text(body)
                saved, climb.HERE = climb.HERE, root / "tools"
                try:
                    return self._state("fatal: not a git repository\n")
                finally:
                    climb.HERE = saved

        self.assertNotEqual(name_for("one"), name_for("two"))
        self.assertEqual(name_for("same"), name_for("same"))



class BatchPowerTests(unittest.TestCase):
    """A batch that reports a result without its power is how an underpowered
    number gets quoted. The line is printed where the operator reads the
    batch, not left in a table nobody opens."""

    def test_it_reproduces_the_measured_sample_sizes(self):
        # Cross-check against the arithmetic computed independently from the
        # ladder in the 2026-08-17 study: ~152 games per arm separates the
        # measured 25% Settler win rate from 40%, ~58 from 50%.
        self.assertLessEqual(climb.resolvable_win_rate(152), 0.40 + 0.005)
        self.assertGreater(climb.resolvable_win_rate(152), 0.25)
        self.assertLessEqual(climb.resolvable_win_rate(60), 0.50 + 0.005)

    def test_a_bigger_batch_resolves_a_finer_effect(self):
        coarse = climb.resolvable_win_rate(8)
        fine = climb.resolvable_win_rate(400)
        self.assertIsNotNone(coarse)
        self.assertIsNotNone(fine)
        self.assertGreater(coarse, fine)

    def test_a_single_attempt_is_named_a_smoke_test(self):
        line = climb.batch_power_line(1)
        self.assertIn("smoke test", line)
        self.assertNotIn("80% power", line)

    def test_the_line_says_PER_ARM_so_a_batch_is_not_read_as_a_comparison(self):
        # The number is per arm; a single pinned batch is HALF of a paired
        # comparison, and the line must not let it read as the whole thing.
        self.assertIn("PER ARM", climb.batch_power_line(8))


class BatchCompositionTests(unittest.TestCase):
    """A game killed by our own clock is not a loss, and nothing said so."""

    def test_a_clean_batch_says_so_without_a_warning(self):
        line = climb.batch_composition_line(collections.Counter({"stopped": 8}))
        self.assertIn("8/8 played to a finish", line)
        self.assertNotIn("NOT a loss", line)

    def test_an_unfinished_attempt_is_named_and_disclaimed(self):
        # The row carries `outcome.won = None`, so any win rate counting
        # `won == True` over all rows scores it a non-win. The batch has to
        # say it happened or the number is quietly wrong.
        line = climb.batch_composition_line(
            collections.Counter({"stopped": 5, "timeout": 3}))
        self.assertIn("5/8 played to a finish", line)
        self.assertIn("timeout=3", line)
        self.assertIn("NOT a loss", line)

    def test_an_empty_batch_does_not_claim_a_denominator(self):
        line = climb.batch_composition_line(collections.Counter())
        self.assertIn("measured nothing", line)
        self.assertNotIn("0/0", line)

    def test_every_ending_is_named_not_just_the_known_ones(self):
        # Reasons are whatever the harness wrote; an unfamiliar one must still
        # appear rather than be folded into a catch-all.
        line = climb.batch_composition_line(
            collections.Counter({"stopped": 1, "attempt frozen; resume failed": 1}))
        self.assertIn("attempt frozen; resume failed=1", line)


class BusyPatternTest(unittest.TestCase):
    """`busy()` must see a running game, not a command line that names one.

    The pattern was `Civ6_Exe|civ6_play.py|civ6_brain.py` and `pgrep -f` matches
    whole command lines, so the harness's own window probe --
    `osascript -e 'tell ... process "Civ6_Exe_Child" ...'`, which the mirror
    keeper runs while the lane is idle -- reported a game that was not running.
    `start` then refused ("something already holds the game"), the batch recorded
    PLAYED NO TURNS, and four of those put the supervisor to sleep for ten
    minutes. Measured 2026-08-18 with no game running at all.
    """

    def _match(self, command: str) -> bool:
        return re.search(climb.RUNNING_GAME_PATTERN, command) is not None

    def test_a_running_game_and_its_harness_are_seen(self) -> None:
        for command in (
            "/Users/x/Civ6.app/Contents/MacOS/Civ6_Exe_Child",
            "/usr/bin/python3 /Users/x/CIVVIS/tools/civ6_play.py --tag civvis-1",
            "/usr/bin/python3 /Users/x/CIVVIS/tools/civ6_brain.py --run-dir /x",
        ):
            self.assertTrue(self._match(command), command)

    def test_a_mention_is_not_a_running_game(self) -> None:
        for command in (
            'osascript -e tell application "System Events" to tell process '
            '"Civ6_Exe_Child" to get position of window 1',
            "pgrep -fl Civ6_Exe|civ6_play.py|civ6_brain.py",
            "/bin/zsh -c echo checking civ6_play.py status",
        ):
            self.assertFalse(self._match(command), command)

if __name__ == "__main__":
    unittest.main()


class WedgedAttempt(unittest.TestCase):
    """★★★★★ An attempt whose harness is blocked must be killed FROM OUTSIDE.

    `civ6_play --frozen-seconds` watches the turn from inside its own poll loop.
    On 2026-08-02 that did not save run civvis-20260802T064240Z: it wedged at
    turn 206 on `WorldCongressBetweenTurns` for over ten minutes with the flag
    armed, and never fired — no rescue line, no summary.json, so `follow` had
    not returned. Replaying that run's events shows the in-loop logic WOULD have
    fired, so it was right and simply never ran.

    ⚠ The mod appends to events.jsonl from inside the GAME. A growing file proves
    the game is alive, not the harness. Only another process can see that.
    """

    # How much the fake clock advances per `play.wait()`. The real loop is paced
    # by that call blocking for up to 20 s; here it stands in for "the harness
    # waited a bit and the attempt is still running", and 0.1 against the 3 s
    # budget below gives 30 passes — enough for the lock-credit logic to run
    # more than once, and instant.
    WAIT_STEP_S = 0.1

    class _Play:
        """A subprocess that never exits until it is signalled.

        ⚠ `wait` ADVANCES THE CLOCK, and that is what makes these tests fast.
        The real one blocks; this one used to return instantly, so the waiter
        span a hot loop against real `time.time()` for the whole 3 s budget —
        6 seconds of burned CPU across this class, on every PR's CI gate and
        every local validation. Moving the clock here keeps the loop's pacing
        faithful (one pass per wait) without spending any of it.
        """

        def __init__(self, clock=None, step=0.0):
            self.signalled = None
            self._dead = False
            self._clock = clock
            self._step = step

        def wait(self, timeout=None):
            if self._clock is not None:
                self._clock["t"] += self._step
            if self._dead:
                return 0
            raise climb.subprocess.TimeoutExpired("play", timeout or 0)

        def send_signal(self, sig):
            self.signalled = sig
            self._dead = True

        def kill(self):
            self._dead = True

    def _run(self, turns, frozen_s, locked_probe=None, paused_probe=None):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "run").mkdir()
            events = root / "run" / "events.jsonl"
            events.write_text("".join(
                json.dumps({"kind": "turn", "turn": t}) + "\n" for t in turns))
            original = climb.RUN_ROOT
            climb.RUN_ROOT = root
            # ⚠ The waiter reads `time.time()`, not `monotonic`. Pinning it is
            # also what makes the assertions mean anything: a budget waited out
            # in real time asserts on whatever the machine managed in three
            # seconds, which is not the same number twice under load.
            clock = {"t": 0.0}
            try:
                play = self._Play(clock, self.WAIT_STEP_S)
                with mock.patch.object(climb.time, "time", lambda: clock["t"]):
                    # Both probes are pinned: the defaults read this host's
                    # real screen and its real operator pause file.
                    why = climb.wait_watching_the_turn(
                        play, "run", 3.0, frozen_s,
                        locked_probe=locked_probe or (lambda: False),
                        paused_probe=paused_probe or (lambda: False))
                return why, play.signalled
            finally:
                climb.RUN_ROOT = original

    def test_a_locked_screen_does_not_kill_a_healthy_attempt(self):
        """⚠⚠ A LOCKED SCREEN IS NOT A STALLED GAME.

        `civ6_play` waits at the macOS authentication boundary instead of
        scripting past it. Neither timer here knew that: `deadline` is wall
        clock and `last_turn_at` cannot advance while the game is not being
        driven, so a long enough lock killed a healthy attempt.

        Live: run `civvis-20260804T102440Z` reached turn 82 with 4 cities and
        score 185, then was stopped by "attempt exceeded its own timeout" after
        the session locked mid-game.

        With the screen reported LOCKED and `frozen_s=0`, the pre-fix code kills
        the attempt immediately. It must not.
        """
        original_cap = climb.LOCK_CREDIT_CAP_S
        # A ZERO cap keeps the test bounded: the first locked slice exceeds it.
        # Without ANY cap the loop spins forever, because every locked slice
        # extends the deadline it is racing — precisely what the first version
        # of this fix did, and the fake `play.wait` returns instantly so almost
        # no wall clock accrues to reach a larger cap.
        climb.LOCK_CREDIT_CAP_S = 0.0
        started = time.time()
        try:
            why, signalled = self._run([1, 2, 206], frozen_s=0.0,
                                        locked_probe=lambda: True)
        finally:
            climb.LOCK_CREDIT_CAP_S = original_cap
        self.assertNotEqual(
            why, "frozen",
            "a locked screen must not be read as a frozen turn")
        self.assertEqual(
            why, "locked",
            "past the credit cap the attempt must end, and must SAY it was the lock")

    def test_a_permanent_lock_cannot_hang_the_attempt_forever(self):
        """⚠ An unbounded pause holds the game hostage on a machine left locked.

        Every locked slice extends the deadline it is racing, so without a cap
        this loop never terminates. Bounded here by construction: the call must
        return rather than run past the test's own patience.
        """
        original_cap = climb.LOCK_CREDIT_CAP_S
        climb.LOCK_CREDIT_CAP_S = 0.0
        started = time.time()
        try:
            why, signalled = self._run([1, 2, 206], frozen_s=600.0,
                                        locked_probe=lambda: True)
        finally:
            climb.LOCK_CREDIT_CAP_S = original_cap
        self.assertEqual(why, "locked")
        self.assertLess(time.time() - started, 30.0,
                        "the capped wait must resolve promptly, not spin")

    def test_an_operator_pause_holds_the_attempt_clock(self):
        """The operator's Pause holds our turn on purpose (`live_pause`).

        The first slice reads turn 151 unpaused; then with `frozen_s=0` any
        slice that judges the turn would kill the attempt, so surviving forty
        paused slices — past the 3 s hard budget, too — proves the pause
        credits both clocks. Once lifted the guard stands again: the same
        frozen turn is killed on the very next slice.
        """
        probes = []

        def paused():
            probes.append(len(probes))
            return 2 <= len(probes) <= 41

        why, signalled = self._run([1, 2, 151], frozen_s=0.0, paused_probe=paused)
        self.assertEqual(why, "frozen")
        self.assertEqual(signalled, climb.signal.SIGTERM)
        self.assertEqual(len(probes), 42,
                         "killed only on the first slice after the pause lifted")

    def test_an_unlocked_frozen_turn_is_still_killed(self):
        """The pause must be conditional — with the screen UNLOCKED the guard stands."""
        why, signalled = self._run([1, 2, 206], frozen_s=0.0,
                                   locked_probe=lambda: False)
        self.assertEqual(why, "frozen")
        self.assertEqual(signalled, climb.signal.SIGTERM)

    def test_a_frozen_turn_is_killed_from_outside(self):
        why, signalled = self._run([1, 2, 206], frozen_s=0.0)
        self.assertEqual(why, "frozen", "a stuck turn must end the attempt")
        self.assertEqual(signalled, climb.signal.SIGTERM)

    def test_setup_has_no_turn_and_must_not_be_killed(self):
        """⚠ Killing every attempt before it starts is the failure this must not have."""
        why, signalled = self._run([], frozen_s=0.0)
        self.assertNotEqual(why, "frozen", "no turn seen yet is not a frozen turn")
        self.assertIsNone(signalled)

    def test_a_patient_setting_lets_a_slow_attempt_live(self):
        why, signalled = self._run([1, 2, 3], frozen_s=600.0)
        self.assertNotEqual(why, "frozen")
        self.assertIsNone(signalled)


class KilledAttemptSaysSo(unittest.TestCase):
    """⚠⚠⚠ A row with a turn count and a score and NO reason reads like a
    finished game.

    `outcome_of` reads what `civ6_play` wrote on its way out, and a run this loop
    SIGTERMs never gets there. `civvis-20260811T115348Z` is in the ladder that
    way: turn 194 of 250, score 490, stopped by the outer watchdog while still
    advancing, `reason` absent. I included it in medians myself before noticing.

    The loop knows why it killed the attempt. These pin that it says so, and that
    it never overwrites a reason the harness did supply.
    """

    @staticmethod
    def _stamp(record, why):
        """The rule under test, applied exactly as the loop applies it."""
        if record.get("reason") is None and why is not None:
            record["reason"] = f"attempt {why}"
        return record

    def test_a_killed_attempt_is_not_mistaken_for_a_finished_one(self):
        row = self._stamp({"last_turn": 194, "last_score": 490}, "timeout")
        self.assertEqual(row["reason"], "attempt timeout")

    def test_a_lock_is_named_as_a_lock(self):
        """The log already refuses to blame a timeout for an unattended machine;
        the ledger must not either."""
        row = self._stamp({"last_turn": 82}, "locked")
        self.assertEqual(row["reason"], "attempt locked")

    def test_the_harnesss_own_reason_always_wins(self):
        """`civ6_play` saw the ending from inside. That answer is better."""
        row = self._stamp({"last_turn": 250, "reason": "stopped"}, "timeout")
        self.assertEqual(row["reason"], "stopped")

    def test_nothing_is_invented_when_the_loop_has_no_verdict(self):
        row = self._stamp({"last_turn": 250}, None)
        self.assertIsNone(row.get("reason"))


class MissingSummaryExitProvenanceTests(unittest.TestCase):
    """A child that vanishes after turns must leave more than ``attempt exited``.

    `civvis-20260820T210941Z` reached turn 95 with four cities, then its child
    exited without `summary.json`. The old row retained the turn but discarded
    the only remaining OS-level signal: the child's return code.
    """

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.saved_root = climb.RUN_ROOT
        climb.RUN_ROOT = self.root

    def tearDown(self):
        climb.RUN_ROOT = self.saved_root
        self.tmp.cleanup()

    def test_an_exit_without_a_summary_preserves_status_and_last_state(self):
        run = self.root / "civvis-exited"
        run.mkdir()
        outcome = {"last_turn": 95, "last_score": 203, "rival_best": 396,
                   "cities": 4, "army": 7}

        detail = climb.record_unexplained_child_exit(
            "civvis-exited", "exited", -9, outcome)

        self.assertEqual(detail["returncode"], -9)
        self.assertEqual(detail["watcher_reason"], "exited")
        self.assertEqual(detail["last_observed"], outcome)
        self.assertEqual(
            json.loads((run / "exit.json").read_text()), detail,
            "the run-local sidecar survives for a later ledger backfill")

    def test_outcome_of_reloads_the_exit_sidecar(self):
        run = self.root / "civvis-exited"
        run.mkdir()
        (run / "events.jsonl").write_text(
            json.dumps({"kind": "turn", "turn": 95, "score": 203,
                        "rival_best": 396, "cities": 4, "army": 7}) + "\n")
        detail = climb.record_unexplained_child_exit(
            "civvis-exited", "exited", 137, climb.outcome_of("civvis-exited"))

        self.assertEqual(climb.outcome_of("civvis-exited")["child_exit"], detail)

    def test_a_real_summary_or_a_non_exit_never_gets_the_artifact(self):
        run = self.root / "civvis-finished"
        run.mkdir()
        (run / "summary.json").write_text(json.dumps({"reason": "stopped"}))
        self.assertIsNone(climb.record_unexplained_child_exit(
            "civvis-finished", "exited", 0, {}))
        self.assertFalse((run / "exit.json").exists())

        self.assertIsNone(climb.record_unexplained_child_exit(
            "civvis-finished", "frozen", -15, {}))
        self.assertFalse((run / "exit.json").exists())


class OuterWatchdogOrdering(unittest.TestCase):
    """⚠⚠⚠ The backstop must sit ABOVE the budget it backs, not underneath it.

    `civ6_play --timeout` stopped being a hard stop in #1532: the budget now
    extends while a run can still reach `--max-turns`, up to `--timeout-ceiling`
    (1.5x by default). This watchdog stayed at `--timeout + 600`, which put a
    6000 s kill underneath 8100 s of legitimate inner budget.

    It fired on healthy games. Run `civvis-20260811T115348Z` was stopped at turn
    194 of 250, score 490, still advancing — 100 min 41 s in, `timeout + 600` to
    the second. The SIGTERM also costs the summary, so the ladder keeps a row
    with `last_turn` and `last_score` and NO `reason`, which reads like a
    finished game.
    """

    @staticmethod
    def _args(timeout=5400.0, ceiling=None):
        from types import SimpleNamespace
        return SimpleNamespace(timeout=timeout, timeout_ceiling=ceiling)

    def test_the_watchdog_outlives_the_childs_ceiling(self):
        args = self._args()
        ceiling = climb.attempt_ceiling(args)
        self.assertGreater(
            ceiling + 600, ceiling,
            "the backstop must be strictly later than the budget it backs")
        self.assertGreater(
            ceiling + 600, args.timeout + 600,
            "the old formula is exactly the bug: it sat below the ceiling")

    def test_the_default_matches_civ6_plays_own(self):
        """Both sides default to 1.5x, so an unset flag cannot invert them."""
        self.assertEqual(climb.attempt_ceiling(self._args(5400.0)), 8100.0)

    def test_an_explicit_ceiling_is_honoured_on_both_sides(self):
        """Passing --timeout-ceiling equal to --timeout restores a hard stop."""
        self.assertEqual(climb.attempt_ceiling(self._args(5400.0, 5400.0)), 5400.0)


class SettingsDealt(unittest.TestCase):
    """★★★★★ A row dealt something other than what was asked must say so.

    `is_win` refuses to count a VICTORY at the wrong rung. That check only ever
    fires on a win, so every losing row — all of them, so far — was written with
    `difficulty_asked: DIFFICULTY_SETTLER` beside a seat that said otherwise, and
    nothing said a word.

    Measured 2026-08-02: 25 consecutive runs dealt DIFFICULTY_SETTLER and the
    26th dealt DIFFICULTY_PRINCE on identical setup code. Rare, not chronic —
    which is why it has to be RECORDED rather than watched for.
    """

    # ⚠ This used to be a local re-declaration "in the same shape" as the climb's
    # inline comparison. It was a second copy of a rule, and a second copy of a rule
    # is a test that goes green while the shipped one changes underneath it. Call
    # the shipped function.
    _mismatch = staticmethod(climb.settings_mismatch)

    ASKED = {"difficulty": "DIFFICULTY_SETTLER", "map_size": "MAPSIZE_SMALL",
             "speed": "GAMESPEED_ONLINE", "leader": "LEADER_TRAJAN"}

    DEALT = {"difficulty": "DIFFICULTY_SETTLER", "size": "MAPSIZE_SMALL",
             "speed": "GAMESPEED_ONLINE", "leader": "LEADER_TRAJAN"}

    def test_the_rung_the_game_actually_dealt_is_recorded(self):
        dealt = {**self.DEALT, "difficulty": "DIFFICULTY_PRINCE"}
        found = self._mismatch(self.ASKED, dealt)
        self.assertIn("difficulty", found)
        self.assertEqual(found["difficulty"]["dealt"], "DIFFICULTY_PRINCE")
        self.assertNotIn("map_size", found, "settings that matched must stay quiet")

    def test_a_matching_game_records_nothing(self):
        """⚠ A field that always fires says nothing. Silence is the healthy case."""
        self.assertEqual(self._mismatch(self.ASKED, self.DEALT), {})

    def test_a_seat_dealt_the_wrong_leader_is_recorded(self):
        """The 2026-08-03 census: 190 runs, Trajan 4 of them, and no row said so.

        The picker verifies its own click, so this should never fire — which is
        exactly the argument for recording it rather than trusting it.
        """
        found = self._mismatch(self.ASKED, {**self.DEALT, "leader": "LEADER_TOKUGAWA"})
        self.assertEqual(found["leader"],
                         {"asked": "LEADER_TRAJAN", "dealt": "LEADER_TOKUGAWA"})

    def test_asking_for_no_leader_accepts_whatever_is_dealt(self):
        """`--leader ""` is a deliberate random deal, not a field to police."""
        asked = {**self.ASKED, "leader": ""}
        self.assertEqual(self._mismatch(asked, {**self.DEALT, "leader": "LEADER_GORGO"}),
                         {})

    def test_a_seat_that_could_not_be_read_is_not_a_mismatch(self):
        """⚠ Absent is not wrong. An old export naming nothing must not be
        reported as the game having dealt the wrong rung."""
        self.assertEqual(self._mismatch(self.ASKED, {}), {})


class BatchPinStalenessTests(unittest.TestCase):
    """The pin line must say when the tree is behind, or a stale tree is invisible.

    On 2026-08-02 the batch tree ran hours behind `origin/main` with four merged
    fixes unbuilt, and `batch pinned to 1000a13` read exactly as it would have on
    main. Reporting is enough — pinning to an old commit is a legitimate way to keep
    a batch comparable — but it must not be silent.
    """

    def test_the_helper_reports_rather_than_refuses(self) -> None:
        source = (Path(__file__).resolve().parent
                  / "civ6_civvis_climb.py").read_text(encoding="utf-8")
        start = source.index("def commits_behind_main()")
        whole = source[start:source.index("\ndef ", start + 10)]
        # ⚠ Assert against CODE, not prose. The docstring says "does not fetch",
        # and a substring check that reads the docstring is checking the comment.
        opening = whole.index('"""')
        code = whole[whole.index('"""', opening + 3) + 3:]
        self.assertIn("rev-list", code)
        self.assertIn("HEAD..origin/main", code)
        # ⚠ Must never fetch: a batch cannot depend on the network.
        self.assertNotIn("fetch", code)
        # ⚠ Must never abort: an old pin is legitimate.
        self.assertNotIn("sys.exit", code)

    def test_the_pin_line_carries_the_staleness(self) -> None:
        source = (Path(__file__).resolve().parent
                  / "civ6_civvis_climb.py").read_text(encoding="utf-8")
        # ⚠ Assert on the PRINT EXPRESSION, not the neighbourhood. The first version
        # of this test read 700 characters either side, so it passed unchanged when
        # the staleness was computed and then never concatenated — which is exactly
        # the bug it exists to catch.
        start = source.index('print(f"batch pinned to {pinned}"')
        statement = source[start:source.index("flush=True)", start)]
        self.assertIn("staleness", statement,
                      f"the computed staleness must reach the printed line: {statement}")
        before = source[start - 700:start]
        self.assertIn("commits_behind_main()", before)
        self.assertIn("behind origin/main", before)


class OneDeciderTests(_Harness, unittest.TestCase):
    """The climb must not start a decider; it must configure the one `civ6_play` runs.

    ⚠⚠⚠ Measured live 2026-08-03 on `civvis-20260803T185256Z`: TWO `civ6_brain.py`
    processes on one run dir, one `orders.sqlite` and one `why.log` —

        pid 81760   civ6_brain.py ...                 (spawned by civ6_play)
        pid 81772   civ6_brain.py --war-from-plan     (spawned by the climb)

    It hid because both deciders are deterministic over the same `events.jsonl`, so
    their logs agreed turn for turn, and nothing compared the two CONFIGURATIONS —
    which differed on exactly the flag the operator had just turned on.
    """

    def _play_argv(self, argv_extra=()):
        """The argv the climb hands to `civ6_play.py`, and every other spawn."""
        seen = []

        class Recording(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                seen.append(list(argv))
                super().__init__(argv, *args, **kwargs)

        climb.subprocess.Popen = Recording
        try:
            # Every victory on, whatever this computer's own policy file says:
            # a lane whose victory is off there is played as Science.
            with mock.patch.object(climb, "victories_off_policy", return_value=[]):
                self.climb_with([{"last_turn": 40}], attempts=1, argv_extra=argv_extra)
        finally:
            climb.subprocess.Popen = FakeProc
        return seen

    def test_the_climb_starts_exactly_one_process_and_it_is_not_a_brain(self):
        spawned = self._play_argv()
        brains = [argv for argv in spawned
                  if any("civ6_brain.py" in str(word) for word in argv)]
        self.assertEqual(brains, [], "the climb must not spawn its own decider")
        plays = [argv for argv in spawned
                 if any("civ6_play.py" in str(word) for word in argv)]
        self.assertEqual(len(plays), 1)

    def test_every_decider_setting_reaches_the_process_that_runs_it(self):
        """A setting the climb keeps to itself is a setting that grew a second brain."""
        play = next(argv for argv in self._play_argv()
                    if any("civ6_play.py" in str(word) for word in argv))
        words = [str(word) for word in play]
        self.assertIn("--civvis-decides", words)
        # ⚠ NOT `--civvis-war-from-plan`. That is the one setting the climb must
        # NOT pass: `civ6_play` refuses it as replay-only, the climb's own second
        # brain was the only thing that ever applied it live, and asking for it is
        # now refused before any of this runs. See `WarFromPlanGuardTests`.
        self.assertNotIn("--civvis-war-from-plan", words)
        self.assertIn("--civvis-victory", words)
        self.assertIn("--civvis-strategy", words)
        # The chain's one default, not a copy of it — the climb declared its own
        # `science` until 2026-08-18 and `civ6_play` declared another beside it.
        self.assertEqual(words[words.index("--civvis-victory") + 1],
                         climb.DEFAULT_VICTORY)
        self.assertEqual(words[words.index("--civvis-strategy") + 1], "")
        # `--orders-bin` used to reach only the climb's own brain, so `civ6_play`
        # fell back to its repo-relative default and a worktree without a build died
        # with "CIVVIS decision binary does not exist" while the flag naming a real
        # binary sat on the command line.
        # Since 5e4a00073 the flag names this attempt's frozen copy of that
        # binary, so a rebuild during the game cannot change its decider.
        self.assertIn("--civvis-bin", words)
        frozen = Path(words[words.index("--civvis-bin") + 1])
        self.assertEqual(frozen.parent.parent.name, "decider-snapshots")
        self.assertEqual(frozen.read_bytes(), self.orders_bin.read_bytes())

    def test_domination_and_auto_remain_explicit_opt_ins(self):
        play = next(
            argv for argv in self._play_argv(("--victory", "domination", "--strategy", "auto"))
            if any("civ6_play.py" in str(word) for word in argv)
        )
        words = [str(word) for word in play]
        self.assertEqual(words[words.index("--civvis-victory") + 1], "domination")
        self.assertEqual(words[words.index("--civvis-strategy") + 1], "auto")

    def test_the_three_lanes_that_were_unreachable_now_reach_the_game(self):
        """Culture, Religion and Diplomacy are implemented in `advanced.rs` and were
        absent from this launcher's `choices`, so argparse rejected them before
        anything could be measured. A lane the engine plays and the ladder cannot
        select is a lane that does not exist."""
        for lane in ("culture", "religious", "diplomatic"):
            with self.subTest(lane=lane):
                play = next(argv for argv in self._play_argv(("--victory", lane))
                            if any("civ6_play.py" in str(word) for word in argv))
                words = [str(word) for word in play]
                self.assertEqual(words[words.index("--civvis-victory") + 1], lane)

    def test_civ6_play_forwards_the_war_flag_to_the_brain(self):
        """The far end of the same wire. A flag `civ6_play` accepts and drops is worse
        than one it does not accept: the climb would look configured and not be."""
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text(
            encoding="utf-8")
        self.assertIn('"--civvis-war-from-plan"', source)
        self.assertIn("if args.civvis_war_from_plan:", source)
        self.assertIn('command.append("--war-from-plan")', source)


class WarFromPlanGuardTests(_Harness, unittest.TestCase):
    """`--war-from-plan` must not reach a live game behind `civ6_play`'s back.

    ⚠⚠⚠ `civ6_play.main` refuses `--civvis-war-from-plan` and says why: the override
    declares on a plan's preferred rival even when the planner DECLINED war, and
    live run `live-loop-rome-20260802-0800` forced one under a Religion plan on turn
    37, spent 213 turns in Recovery asking for peace, and finished 400-1081.

    The climb bypassed that guard for a day — not deliberately, but because it ran
    its OWN `civ6_brain.py`, which takes the flag directly. Removing the second
    decider is what made the conflict visible; this keeps it visible.
    """

    def test_asking_for_war_from_plan_refuses_the_batch(self):
        code, rows = self.climb_with([{"last_turn": 40}], attempts=1,
                                     argv_extra=("--war-from-plan",))
        self.assertEqual(code, 4, "a refused configuration is not a played batch")
        self.assertEqual(rows, [], "and it must not spend a rung or write a row")

    def test_the_default_batch_still_runs(self):
        """⚠ A guard that refuses everything is not a guard. Silence is the healthy case."""
        code, rows = self.climb_with([{"last_turn": 40}], attempts=1)
        self.assertEqual(code, 1)
        self.assertEqual(len(rows), 1)

    def test_civ6_play_still_holds_the_guard_this_one_defers_to(self):
        """If that guard is ever lifted, this refusal is stale and must go with it."""
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text(
            encoding="utf-8")
        self.assertIn('if "--civvis-war-from-plan" in raw_argv:', source)
        self.assertIn("replay-only", source)


class EndScreenEvidenceTests(unittest.TestCase):
    """`reached_end_screen` was keyed on an event that has NEVER been emitted.

    ⚠⚠⚠ Measured across every run on this machine: 250 runs, 145
    `autoclose_armed` for `EndGameMenu`, and ZERO `autoclose`. `armed` fires when
    the context registers its handler — at game START, line 19 of a real run — and
    the `autoclose` this looked for cannot happen at all, because Civilization VI
    halts the Game Core when it shows the end-of-game screen and the shim ticks off
    the frame loop that just stopped.

    So the column read `None` on all 250 rows while its name promised the opposite.
    """

    # ⚠ NOT `_outcome`: `unittest.TestCase` uses `self._outcome` for its own
    # `_Outcome` result recorder, so that name silently shadows the framework
    # and every call fails with "'_Outcome' object is not callable".
    def _row(self, events, tmp):
        run = Path(tmp) / "civvis-x"
        run.mkdir()
        (run / "events.jsonl").write_text(
            "\n".join(json.dumps(e) for e in events) + "\n")
        saved = climb.RUN_ROOT
        climb.RUN_ROOT = Path(tmp)
        try:
            return climb.outcome_of("civvis-x")
        finally:
            climb.RUN_ROOT = saved

    def test_a_terminal_event_means_the_game_reached_its_end(self):
        with tempfile.TemporaryDirectory() as tmp:
            record = self._row([
                {"kind": "turn", "turn": 250, "score": 479},
                {"kind": "victory", "turn": 251, "won": False, "team": 4},
            ], tmp)
        self.assertTrue(record["reached_end_screen"])
        self.assertEqual(record["end_screen_turn"], 251)

    def test_a_rivals_victory_still_counts_as_the_game_ending(self):
        """⚠ The question is 'did the game reach its end', not 'did we win'.
        `won()` remains the only thing that decides whose victory it was."""
        with tempfile.TemporaryDirectory() as tmp:
            record = self._row([
                {"kind": "victory", "turn": 251, "won": False, "team": 4},
            ], tmp)
        self.assertTrue(record["reached_end_screen"])
        self.assertFalse(climb.won(record))

    def test_the_armed_event_alone_is_not_an_ending(self):
        """⚠ `autoclose_armed` fires at game START. Counting it would mark every
        run as having reached its end screen, including the ones that hung."""
        with tempfile.TemporaryDirectory() as tmp:
            record = self._row([
                {"kind": "autoclose_armed", "screen": "EndGameMenu", "seconds": 10.0},
                {"kind": "turn", "turn": 42},
            ], tmp)
        self.assertIsNone(record["reached_end_screen"])

    def test_a_hung_run_is_not_reported_as_ended(self):
        with tempfile.TemporaryDirectory() as tmp:
            record = self._row([{"kind": "turn", "turn": 87}], tmp)
        self.assertIsNone(record["reached_end_screen"])


class FinalScreenHoldTests(unittest.TestCase):
    """The harness retains the native ending before shutting down the game."""

    def test_the_harness_holds_before_it_stops_the_game(self):
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text(
            encoding="utf-8")
        hold = source.index("holding the final screen")
        stop = source.index("game_stopped = launcher.stop()")
        self.assertLess(hold, stop,
                        "holding after the game is killed holds nothing")

    def test_the_hold_only_happens_when_the_game_actually_ended(self):
        """⚠ A stall or a wrong-modes refusal has nothing worth looking at, and
        holding there would add ten seconds to every failure in a batch."""
        source = (Path(__file__).resolve().parent / "civ6_play.py").read_text(
            encoding="utf-8")
        self.assertIn('if state["outcome"] and (args.end_game_seconds > 0 or finish_win_movie):', source)


class IdleSettlerTests(unittest.TestCase):
    """A settler nobody ordered is invisible on every other column in the row.

    ⚠⚠⚠ Measured across the archive 2026-08-03: 54 of 142 runs of >=50 turns (38%)
    park a settler for >=15 consecutive turns at FULL movement — median streak 37,
    worst 143. The applied-order rate never dips, because no order is issued to
    fail, and `why.log` actively reports it as "marching".
    """

    def _run(self, states, tmp):
        run = Path(tmp) / "r"
        run.mkdir()
        (run / "events.jsonl").write_text(
            "\n".join(json.dumps(s) for s in states) + "\n")
        return climb.longest_idle_settler(run / "events.jsonl")

    @staticmethod
    def _state(turn, x, y, moves, uid=7):
        return {"kind": "state", "turn": turn,
                "units": [{"kind": "UNIT_SETTLER", "id": uid,
                           "x": x, "y": y, "moves": moves}]}

    def test_a_settler_that_sits_at_full_movement_is_counted(self):
        with tempfile.TemporaryDirectory() as tmp:
            states = [self._state(t, 5, 5, 2) for t in range(1, 12)]
            self.assertEqual(self._run(states, tmp), 10)

    def test_a_settler_that_moves_is_not_idle(self):
        """⚠ The healthy case must read zero, or the column says nothing."""
        with tempfile.TemporaryDirectory() as tmp:
            states = [self._state(t, 5, 5 + t, 1) for t in range(1, 12)]
            self.assertEqual(self._run(states, tmp), 0)

    def test_a_settler_out_of_movement_is_NOT_idle(self):
        """⚠⚠ THE WHOLE POINT OF THE TEST. A unit that SPENT its movement was
        asked to act and failed — that is blocked, which is a different defect and
        a legitimate outcome. Only a unit still holding movement was never asked."""
        with tempfile.TemporaryDirectory() as tmp:
            states = [self._state(t, 5, 5, 0) for t in range(1, 12)]
            self.assertEqual(self._run(states, tmp), 0)

    def test_the_streak_resets_when_the_settler_finally_moves(self):
        with tempfile.TemporaryDirectory() as tmp:
            states = ([self._state(t, 5, 5, 2) for t in range(1, 6)]
                      + [self._state(6, 6, 5, 2)]
                      + [self._state(t, 6, 5, 2) for t in range(7, 10)])
            self.assertEqual(self._run(states, tmp), 4, "longest streak, not the last")

    def test_two_settlers_are_tracked_apart(self):
        """⚠ A shared counter would let a moving settler clear a parked one's streak."""
        with tempfile.TemporaryDirectory() as tmp:
            states = []
            for t in range(1, 10):
                states.append({"kind": "state", "turn": t, "units": [
                    {"kind": "UNIT_SETTLER", "id": 1, "x": 5, "y": 5, "moves": 2},
                    {"kind": "UNIT_SETTLER", "id": 2, "x": 9, "y": t, "moves": 2},
                ]})
            self.assertEqual(self._run(states, tmp), 8)

    def test_no_settlers_reads_zero(self):
        with tempfile.TemporaryDirectory() as tmp:
            states = [{"kind": "state", "turn": t, "units": []} for t in range(1, 5)]
            self.assertEqual(self._run(states, tmp), 0)


class PassThroughFlagsReachTheGame(unittest.TestCase):
    """Every boolean flag this loop defines must actually be FORWARDED.

    ⚠⚠ THE CHAIN IS FOUR LINKS AND THE FOURTH IS THE ONE THAT BREAKS. The mod
    reads a `cfg` key, `civ6_play.py` sets it from a flag, and this loop builds a
    FIXED argument list — so a flag can exist at every other layer and still be
    unreachable from a live game. `#1098` shipped exactly that way, and the
    envoy lane sat behind the same gap: `civ6_play.py` has taken `--envoys` all
    along and nothing could pass it.

    This is a source-level assertion rather than a behavioural one because the
    argument list is built inside the attempt loop, and a test that had to reach
    it would be testing the harness rather than the chain. The failure it exists
    to catch is textual: a flag declared and never forwarded.
    """

    SOURCE = (Path(__file__).resolve().parent / "civ6_civvis_climb.py").read_text()
    PLAY = (Path(__file__).resolve().parent / "civ6_play.py").read_text()

    def test_every_flag_civ6_play_also_accepts_is_actually_forwarded(self) -> None:
        """A flag both layers know about, that this loop never passes on, is #1098."""
        import re

        declared = set(
            re.findall(r'ap\.add_argument\("--([a-z0-9-]+)", action="store_true"', self.SOURCE)
        )
        self.assertIn("envoys", declared)

        missing = []
        for flag in sorted(declared):
            # Only flags the FAR END understands can be forwarded at all; the
            # rest are this loop's own business.
            if f'"--{flag}"' not in self.PLAY:
                continue
            if f'(["--{flag}"] if args.{flag.replace("-", "_")} else [])' not in self.SOURCE:
                missing.append(flag)
        self.assertEqual(
            [], missing,
            f"declared here and understood by civ6_play, but never forwarded: {missing}",
        )

    def test_envoys_is_forwarded_and_civ6_play_accepts_it(self) -> None:
        self.assertIn('(["--envoys"] if args.envoys else [])', self.SOURCE)
        # The far end of the link must exist, or forwarding it is a crash.
        self.assertIn('"--envoys"', self.PLAY)

    def test_envoys_defaults_off_because_the_lane_can_segfault(self) -> None:
        self.assertIn(
            'ap.add_argument("--envoys", action="store_true", default=False',
            self.SOURCE,
            "the envoy lane must stay opt-in while chooseEnvoy has a SIGSEGV history",
        )


class ResumeFromAutosaveTests(_Harness, unittest.TestCase):
    """A frozen or crashed attempt reloads an autosave, not its partial score.

    ★★★★★ Three leading games died on the 900 s watchdog on 2026-08-16 with a
    turn-fresh `AutoSave_NNNN.Civ6Save` on disk (t178 leading 804 vs 715, t207,
    t102 leading with the lane's first capture). See `resume_from_autosave`.
    """

    class _Args:
        max_resumes = 2
        resume_min_turn = climb.RESUME_MIN_TURN

    def test_opening_summary_that_survives_a_hard_kill_is_published_as_partial(self):
        import civ6_play

        tag = "civvis-t9-20261201T055459Z"
        directory = self.runs / tag
        directory.mkdir()
        seat = {"kind": "seat", "ctx": "agent", "run": tag, "players": 2,
                "difficulty": "DIFFICULTY_DEITY", "map_seed": -1833055359, "game_seed": -1833055360}
        record = {"seat": seat, "last_turn": 215, "last_score": 900,
                  "victory": {"kind": "defeat", "ours": False}}
        summary = directory / "summary.json"
        with mock.patch.object(civ6_play, "publish_run_in_background") as publish:
            climb.publish_t9_opening_for_reload(tag, record)
            raw = json.loads(summary.read_text())
            self.assertEqual(raw["seat"], seat)
            self.assertEqual(raw["last_turn"], 215)
            self.assertEqual(raw["difficulty"], "DIFFICULTY_DEITY")
            self.assertTrue(raw["partial"])
            self.assertIsNone(raw["outcome"])
            publish.assert_called_once_with(directory)
            # Preserve a complete root summary and never publish it twice
            # from the recovery branch.
            publish.reset_mock()
            summary.write_text(json.dumps({"tag": tag, "partial": False, "seat": seat}))
            original = summary.read_bytes()
            climb.publish_t9_opening_for_reload(tag, record)
            self.assertEqual(summary.read_bytes(), original)
            publish.assert_not_called()

    def test_t9_recovery_publication_requires_matching_native_opening_evidence(self):
        import civ6_play

        tag = "civvis-t9-20261201T120056Z"
        directory = self.runs / tag
        directory.mkdir()
        seat = {"kind": "seat", "ctx": "agent", "run": tag, "players": 2,
                "difficulty": "DIFFICULTY_DEITY", "map_seed": -1336387455, "game_seed": -1336387456}
        summary = directory / "summary.json"
        summary.write_text(json.dumps({"tag": tag, "partial": True, "last_turn": 87, "outcome": None}))
        with mock.patch.object(civ6_play, "publish_run_in_background") as publish:
            for record in ({"seat": {**seat, "run": "wrong"}, "last_turn": 87},
                           {"seat": {**seat, "ctx": "setup"}, "last_turn": 87},
                           {"seat": {**seat, "map_seed": "seed"}, "last_turn": 87},
                           {"seat": seat, "last_turn": 87, "outcome": {"kind": "victory", "won": False}},
                           {"last_turn": 87}, {"seat": seat, "last_turn": None}):
                climb.publish_t9_opening_for_reload(tag, record)
            publish.assert_not_called()
            climb.publish_t9_opening_for_reload(tag, {"seat": seat, "last_turn": 87})
            self.assertEqual(json.loads(summary.read_text()), {"tag": tag, "partial": True,
                                                              "last_turn": 87, "outcome": None, "seat": seat})
            publish.assert_called_once_with(directory)

    def test_the_opening_is_queued_once_before_the_first_continuation(self):
        import civ6_play

        tag = "civvis-t9-20261201T120056Z"
        seat = {"kind": "seat", "ctx": "agent", "run": tag, "players": 2,
                "difficulty": "DIFFICULTY_DEITY", "map_seed": -1336387455, "game_seed": -1336387456}
        test = self
        queued = []
        def publish(directory):
            self.assertEqual(json.loads((directory / "summary.json").read_text())["seat"], seat)
            queued.append(directory.name)

        class Recording(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                if "--load-save" in argv:
                    test.assertEqual(queued, [tag])
                super().__init__(argv, *args, **kwargs)

        with mock.patch.object(climb, "stamp", return_value="20261201T120056Z"), \
             mock.patch.object(climb, "run_tag_prefix", return_value="civvis-t9-"), \
             mock.patch.object(climb, "wait_watching_the_turn", side_effect=["frozen", "frozen", "exited"]), \
             mock.patch.object(climb, "_recent_autosaves", return_value=[Path(f"/saves/AutoSave_{n}.Civ6Save")
                                                                         for n in (100, 99, 98, 97)]), \
             mock.patch.object(civ6_play, "publish_run_in_background", side_effect=publish), \
             mock.patch.object(climb.subprocess, "Popen", Recording):
            _, rows = self.climb_with([{"last_turn": 87, "seat": seat}, {"last_turn": 102}, {"last_turn": 176}],
                                      attempts=1)
        self.assertEqual(queued, [tag])
        self.assertEqual(len(rows[0]["resumes"]), 2)

    def test_the_policy_resumes_only_a_frozen_mid_game_within_budget(self):
        args = self._Args()
        seen = []

        def finder(newer_than=None):
            seen.append(newer_than)
            return Path("/saves/AutoSave_0102.Civ6Save")

        frozen = {"last_turn": 102, "last_score": 340}
        self.assertEqual(
            climb.resume_from_autosave(frozen, "frozen", 0, args, 1234.5, latest=finder),
            Path("/saves/AutoSave_0102.Civ6Save"))
        self.assertEqual(seen, [1234.5], "only autosaves written since the attempt began")
        # No crash evidence: a timeout, a locked screen, a normal exit — no resume.
        for why in ("timeout", "locked", "exited", None):
            self.assertIsNone(climb.resume_from_autosave(frozen, why, 0, args, 0.0, latest=finder))
        # Too early to be worth the load flow.
        self.assertIsNone(climb.resume_from_autosave(
            {"last_turn": climb.RESUME_MIN_TURN - 1}, "frozen", 0, args, 0.0, latest=finder))
        # No turn ever seen.
        self.assertIsNone(climb.resume_from_autosave({"last_turn": None}, "frozen", 0, args, 0.0, latest=finder))
        # Already on an end screen: the game is over, whatever the watchdog saw.
        self.assertIsNone(climb.resume_from_autosave(
            {"last_turn": 231, "end_screen_turn": 231}, "frozen", 0, args, 0.0, latest=finder))
        # Budget spent.
        self.assertIsNone(climb.resume_from_autosave(frozen, "frozen", 2, args, 0.0, latest=finder))
        # No autosave since the attempt began: nothing to reload.
        self.assertIsNone(climb.resume_from_autosave(frozen, "frozen", 0, args, 0.0,
                                                     latest=lambda newer_than=None: None))

    def test_native_crash_reloads_only_without_a_game_result(self):
        args = self._Args()
        save = Path("/saves/AutoSave_0199.Civ6Save")
        crashed = {"last_turn": 200, "reason": "game exited", "game_stopped": True}
        finder = lambda newer_than=None: save
        self.assertEqual(climb.resume_from_autosave(
            crashed, "exited", 0, args, 1234.5, latest=finder), save)
        for changed in ({"game_stopped": False}, {"reason": "stopped"},
                        {"end_screen_turn": 200}, {"retire_requested": True}):
            record = {**crashed, **changed}
            self.assertIsNone(climb.resume_from_autosave(
                record, "exited", 0, args, 1234.5, latest=finder))
        self.assertIsNone(climb.resume_from_autosave(
            crashed, "exited", args.max_resumes, args, 1234.5, latest=finder))

    def test_a_crashed_game_keeps_its_native_logs_and_crash_report_before_the_reload(self):
        (self.native_logs / "net_message_debug.log").write_text("GameCore RECV (0): last")
        stale = self.crash_reports / "Civ6_Exe_Child-2026-11-03-071230.ips"
        stale.write_text("an earlier game's crash")
        os.utime(stale, (1.0, 1.0))
        test = self

        class Recording(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                if "--load-save" in argv:
                    logs = list(test.runs.glob("*/native-crash-logs/net_message_debug.log"))
                    test.assertEqual(len(logs), 1)
                    test.assertEqual(logs[0].read_text(), "GameCore RECV (0): last")
                    reports = sorted(p.name for p in
                                     test.runs.glob("*/native-crash-report/*.ips"))
                    test.assertEqual(reports, ["Civ6_Exe_Child-2026-11-04-094633.ips"])
                    # The relaunch truncates Logs; the snapshot must not follow.
                    (test.native_logs / "net_message_debug.log").write_text("")
                else:
                    # The game this launch starts is the one that crashes.
                    (test.crash_reports / "Civ6_Exe_Child-2026-11-04-094633.ips") \
                        .write_text('{"exception":"EXC_BAD_ACCESS"}')
                super().__init__(argv, *args, **kwargs)

        with mock.patch.object(climb, "wait_watching_the_turn",
                               side_effect=["exited", "exited"]), \
             mock.patch.object(climb, "_recent_autosaves",
                               return_value=[Path("/saves/AutoSave_0279.Civ6Save")]), \
             mock.patch.object(climb.subprocess, "Popen", Recording):
            _, rows = self.climb_with([
                {"last_turn": 280, "reason": "game exited", "game_stopped": True},
                {"last_turn": 300, "reason": "finished"},
            ], attempts=1)
        self.assertEqual(rows[0]["last_turn"], 300)
        self.assertEqual(len(rows[0]["resumes"]), 1)
        self.assertEqual(len(list(self.runs.glob("*/native-crash-logs/manifest.json"))), 1)

    def test_an_ordinary_exit_or_freeze_takes_no_crash_snapshot(self):
        with mock.patch.object(climb, "preserve_crash_evidence") as preserved:
            self.climb_with([{"last_turn": 250, "reason": "finished"}], attempts=1)
        preserved.assert_not_called()
        with mock.patch.object(climb, "wait_watching_the_turn",
                               side_effect=["frozen", "exited"]), \
             mock.patch.object(climb, "_recent_autosaves",
                               return_value=[Path("/saves/AutoSave_0101.Civ6Save")]), \
             mock.patch.object(climb, "preserve_crash_evidence") as preserved:
            self.climb_with([{"last_turn": 102}, {"last_turn": 250}], attempts=1)
        preserved.assert_not_called()

    def test_crash_evidence_failure_does_not_prevent_recovery(self):
        with mock.patch.object(climb, "wait_watching_the_turn",
                               side_effect=["exited", "exited"]), \
             mock.patch.object(climb, "_recent_autosaves",
                               return_value=[Path("/saves/AutoSave_0279.Civ6Save")]), \
             mock.patch.object(climb.civ6_native_log_snapshot, "snapshot",
                               side_effect=OSError("disk full")), \
             mock.patch.object(climb.civ6_native_log_snapshot, "copy_crash_reports",
                               side_effect=OSError("disk full")) as copied:
            _, rows = self.climb_with([
                {"last_turn": 280, "reason": "game exited", "game_stopped": True},
                {"last_turn": 300, "reason": "finished"},
            ], attempts=1)
        self.assertEqual(rows[0]["last_turn"], 300)
        copied.assert_called_once()

    def test_crashed_game_is_reloaded_instead_of_spending_a_new_attempt(self):
        newest = Path("/saves/AutoSave_0200.Civ6Save")
        selected = Path("/saves/AutoSave_0199.Civ6Save")
        spawned = []

        class Recording(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                spawned.append(list(argv))
                super().__init__(argv, *args, **kwargs)

        with mock.patch.object(climb, "wait_watching_the_turn",
                               side_effect=["exited", "exited"]), \
             mock.patch.object(climb, "_recent_autosaves",
                               return_value=[newest, selected]), \
             mock.patch.object(climb.subprocess, "Popen", Recording):
            _, rows = self.climb_with([
                {"last_turn": 200, "reason": "game exited", "game_stopped": True},
                {"last_turn": 240, "reason": "finished"},
            ], attempts=1)
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["last_turn"], 240)
        self.assertEqual(rows[0]["resumes"][0]["save"], selected.name)
        self.assertEqual(len([argv for argv in spawned if "--load-save" in argv]), 1)

    def test_successive_resumes_step_back_instead_of_reloading_the_same_hang(self):
        args = self._Args()
        saves = [
            Path("/saves/AutoSave_0181.Civ6Save"),
            Path("/saves/AutoSave_0180.Civ6Save"),
            Path("/saves/AutoSave_0179.Civ6Save"),
        ]
        finder = lambda newer_than=None: saves
        frozen = {"last_turn": 181}

        # ⚠⚠ THE FIRST STEP BACK IS THE PARKED TURN ITSELF. This asserted that
        # resume 1 reloads AutoSave_0181 — the save written AT the turn that
        # hung — which reproduces the hang and spends half the budget on a board
        # already known to fail. Live 2026-08-30: run civvis-20260830T131438Z
        # parked at t44, `-cont1` reloaded AutoSave_0044 and parked AT THE SAME
        # TURN ON THE SAME BLOCKER, and only `-cont2` on AutoSave_0043 escaped —
        # then the game reached t112 with 8 cities and had no resume left when
        # it parked again. The name of this test was always the right contract;
        # the numbers were one step behind it.
        self.assertEqual(
            climb.resume_from_autosave(
                frozen, "frozen", 0, args, 1234.5, recent=finder,
            ),
            saves[1],
        )
        self.assertEqual(
            climb.resume_from_autosave(
                frozen, "frozen", 1, args, 1234.5, recent=finder,
            ),
            saves[2],
        )

    def test_one_hang_is_reloaded_at_most_three_times(self):
        """civvis-20261112T112009Z hung at t90, t89 and t88 across two reloads
        (40 minutes); a fourth stride back is not taken. A caller that does
        not track episodes keeps the whole budget."""
        class Args:
            max_resumes = 6
            resume_min_turn = climb.RESUME_MIN_TURN

        saves = [Path(f"/saves/AutoSave_{n:04d}.Civ6Save") for n in range(90, 40, -1)]
        finder = lambda newer_than=None: saves
        frozen = {"last_turn": 88}
        self.assertEqual(climb.RESUME_EPISODE_MAX, 3)
        self.assertIsNotNone(climb.resume_from_autosave(
            frozen, "frozen", 2, Args(), 1234.5, recent=finder, stride_index=2))
        self.assertIsNone(climb.resume_from_autosave(
            frozen, "frozen", 3, Args(), 1234.5, recent=finder, stride_index=3))
        # A new episode (a freeze two or more turns later) reloads again.
        self.assertIsNotNone(climb.resume_from_autosave(
            frozen, "frozen", 3, Args(), 1234.5, recent=finder, stride_index=0))
        # No episode tracking: the historical stride sequence, budget only.
        self.assertIsNotNone(climb.resume_from_autosave(
            frozen, "frozen", 3, Args(), 1234.5, recent=finder))

    def test_a_short_rolling_list_never_reuses_a_clamped_resume(self):
        args = self._Args()
        args.max_resumes = 6
        saves = [Path(f"/saves/AutoSave_{n:04d}.Civ6Save") for n in range(88, 78, -1)]
        finder = lambda newer_than=None: saves
        used = {"AutoSave_0087.Civ6Save", "AutoSave_0084.Civ6Save",
                "AutoSave_0079.Civ6Save"}

        self.assertEqual(
            climb.resume_from_autosave(
                {"last_turn": 88}, "frozen", 3, args, 1234.5,
                recent=finder, used_saves=used,
            ),
            Path("/saves/AutoSave_0080.Civ6Save"),
            "a clamped stride must skip saves already used by this attempt",
        )

    def test_native_snapshot_failure_does_not_prevent_recovery(self):
        with mock.patch.object(climb, "wait_watching_the_turn", side_effect=["frozen", "exited"]), \
             mock.patch.object(climb, "_recent_autosaves",
                               return_value=[Path("/saves/AutoSave_0101.Civ6Save")]), \
             mock.patch.object(climb.civ6_native_log_snapshot, "snapshot",
                               side_effect=OSError("disk full")) as snapshot:
            _, rows = self.climb_with(
                [{"last_turn": 102, "last_score": 340, "rival_best": 324},
                 {"last_turn": 250, "last_score": 910, "rival_best": 880}], attempts=1)
        self.assertEqual(rows[0]["last_turn"], 250)
        snapshot.assert_called_once()

    def test_selected_save_is_archived_after_cleanup_before_reload(self):
        newest = Path(self.tmp.name) / "AutoSave_0102.Civ6Save"
        selected = Path(self.tmp.name) / "AutoSave_0101.Civ6Save"
        newest.write_bytes(b"parked board")
        original = b"selected recovery board\x00\xff"
        selected.write_bytes(original)
        cleaned = []
        test = self

        class Recording(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                if "--load-save" in argv:
                    test.assertEqual(argv[argv.index("--load-save") + 1], str(selected))
                    continuation = argv[argv.index("--tag") + 1]
                    manifests = list(test.runs.glob("*/native-recovery-save/manifest.json"))
                    test.assertEqual(len(manifests), 1)
                    manifest = manifests[0]
                    report = json.loads(manifest.read_text())
                    test.assertIn(report["frozen_tag"], cleaned)
                    test.assertEqual(report["root_tag"], report["frozen_tag"])
                    test.assertEqual(report["continuation_tag"], continuation)
                    test.assertEqual(report["source"], str(selected.absolute()))
                    test.assertEqual(report["last_observed_turn"], 102)
                    test.assertEqual((manifest.parent / report["archive"]).read_bytes(), original)
                    newest.unlink()
                    selected.unlink()  # Simulate a later game's autosave cleanup.
                super().__init__(argv, *args, **kwargs)

        with mock.patch.object(climb, "wait_watching_the_turn", side_effect=["frozen", "exited"]), \
             mock.patch.object(climb, "_recent_autosaves", return_value=[newest, selected]), \
             mock.patch.object(climb, "teardown", side_effect=lambda tag: cleaned.append(tag)), \
             mock.patch.object(climb.subprocess, "Popen", Recording):
            _, rows = self.climb_with([{"last_turn": 102}, {"last_turn": 250}], attempts=1)
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["resumes"][0]["save"], selected.name)
        archives = list(self.runs.glob("*/native-recovery-save/*.Civ6Save"))
        self.assertEqual([path.read_bytes() for path in archives], [original])

    def test_save_snapshot_failure_reports_it_and_keeps_the_original_reload(self):
        selected = Path("/saves/AutoSave_0101.Civ6Save")
        spawned = []

        class Recording(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                spawned.append(list(argv))
                super().__init__(argv, *args, **kwargs)

        with mock.patch.object(climb, "wait_watching_the_turn", side_effect=["frozen", "exited"]), \
             mock.patch.object(climb, "_recent_autosaves", return_value=[selected]), \
             mock.patch.object(climb.civ6_save_snapshot, "snapshot",
                               side_effect=OSError("disk full")) as snapshot, \
             mock.patch.object(climb.subprocess, "Popen", Recording), \
             mock.patch("builtins.print") as printed:
            _, rows = self.climb_with([{"last_turn": 102}, {"last_turn": 250}], attempts=1)
        self.assertEqual(rows[0]["last_turn"], 250)
        snapshot.assert_called_once()
        reloads = [argv for argv in spawned if "--load-save" in argv]
        self.assertEqual(len(reloads), 1)
        self.assertEqual(reloads[0][reloads[0].index("--load-save") + 1], str(selected))
        self.assertTrue(any("selected save snapshot failed: disk full" in str(call)
                            for call in printed.call_args_list))

    def test_unproven_cleanup_does_not_archive_or_launch_a_continuation(self):
        with mock.patch.object(climb, "wait_watching_the_turn", return_value="frozen"), \
             mock.patch.object(climb, "teardown", return_value=False), \
             mock.patch.object(climb.civ6_save_snapshot, "snapshot") as snapshot:
            self.climb_with([{"last_turn": 102}], attempts=1)
        snapshot.assert_not_called()

    def test_finished_games_do_not_snapshot_an_unselected_save(self):
        with mock.patch.object(climb.civ6_save_snapshot, "snapshot") as snapshot:
            self.climb_with([{"last_turn": 250}], attempts=1)
        snapshot.assert_not_called()

    def test_conquest_ancestry_failure_does_not_prevent_recovery(self):
        with mock.patch.object(climb, "wait_watching_the_turn", side_effect=["frozen", "exited"]), \
             mock.patch.object(climb, "_recent_autosaves",
                               return_value=[Path("/saves/AutoSave_0101.Civ6Save")]), \
             mock.patch("civ6_conquest.write_recovery_chain",
                        side_effect=OSError("disk full")) as ancestry:
            code, rows = self.climb_with(
                [{"last_turn": 102, "last_score": 340, "rival_best": 324},
                 {"last_turn": 250, "last_score": 910, "rival_best": 880}], attempts=1)
        self.assertEqual(code, 1)
        self.assertEqual(rows[0]["last_turn"], 250)
        self.assertEqual(len(rows[0]["resumes"]), 1)
        ancestry.assert_called_once()

    def test_a_frozen_attempt_is_reloaded_under_a_cont_tag_and_scored_from_it(self):
        spawned = []
        (self.native_logs / "AI.csv").write_text("rival turn evidence")
        test = self

        class Recording(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                if "--load-save" in argv:
                    snapshots = list(test.runs.glob("*/native-freeze-logs/AI.csv"))
                    test.assertEqual(len(snapshots), 1)
                    test.assertEqual(snapshots[0].read_text(), "rival turn evidence")
                    cont = argv[argv.index("--tag") + 1]
                    chain = json.loads((test.runs / cont / "recovery-chain.json").read_text())
                    test.assertEqual(chain["current"], cont)
                    test.assertEqual(chain["segments"], [chain["root"], cont])
                    test.assertEqual(chain["reloads"][0]["save"],
                                     Path(argv[argv.index("--load-save") + 1]).name)
                    (test.native_logs / "AI.csv").write_text("replacement on launch")
                spawned.append(list(argv))
                super().__init__(argv, *args, **kwargs)

        verdicts = ["frozen", "exited"]
        saved_wait = climb.wait_watching_the_turn
        saved_recent = climb._recent_autosaves
        climb.wait_watching_the_turn = lambda *a, **k: verdicts.pop(0)
        # ⚠ ONE TURN BACK, not the parked turn's own save. `resume_from_autosave`
        # skips the autosave written AT the turn that hung, because reloading it
        # reproduces the hang — so `AutoSave_0102.Civ6Save` for a t102 freeze is
        # no longer a candidate and no resume would be attempted at all.
        climb._recent_autosaves = lambda newer_than=None: [
            Path("/saves/AutoSave_0101.Civ6Save")
        ]
        climb.subprocess.Popen = Recording
        try:
            code, rows = self.climb_with(
                [{"last_turn": 102, "last_score": 340, "rival_best": 324},
                 {"last_turn": 250, "last_score": 910, "rival_best": 880}],
                attempts=1)
        finally:
            climb.wait_watching_the_turn = saved_wait
            climb._recent_autosaves = saved_recent
            climb.subprocess.Popen = FakeProc

        self.assertEqual(code, 1, "played out, no win")
        self.assertEqual(len(rows), 1, "one attempt, one row — the freeze is not a row")
        row = rows[0]
        self.assertEqual(row["attempt"], 1)
        self.assertEqual(row["last_turn"], 250, "the score is the continuation's")
        self.assertEqual(row["last_score"], 910)
        # (The rig's scripted outcome carries no `reason`, so the climb stamps
        # the watcher's verdict — "exited" here, as for every rig row.)
        self.assertNotEqual(row.get("reason"), "attempt frozen",
                            "a resumed-and-finished game is not 'attempt frozen'")
        cont = row["resumed_from"] + "-cont1"
        # `from_turn` is the turn that FROZE; `save` is the board reloaded, which
        # is one turn back because the parked turn's own save reproduces the hang.
        self.assertEqual(row["resumes"], [{"tag": cont, "from_turn": 102,
                                           "save": "AutoSave_0101.Civ6Save"}])

        plays = [argv for argv in spawned if any("civ6_play.py" in str(w) for w in argv)]
        self.assertEqual(len(plays), 2, "the original launch and one continuation")
        first, second = plays
        self.assertNotIn("--load-save", first)
        self.assertIn("--load-save", second)
        # One turn back: the parked turn's own save reproduces the hang, so it is
        # not a candidate. See `resume_from_autosave`.
        self.assertEqual(second[second.index("--load-save") + 1], "/saves/AutoSave_0101.Civ6Save")
        self.assertEqual(second[second.index("--tag") + 1], cont)
        self.assertEqual(first[first.index("--tag") + 1], row["resumed_from"])
        # Everything else about the continuation is the original command.
        def without(argv, *flags):
            out, skip = [], False
            for word in argv:
                if skip:
                    skip = False
                    continue
                if word in flags:
                    skip = True
                    continue
                out.append(word)
            return out
        self.assertEqual(without(first, "--tag", "--orders-db"),
                         without(second, "--tag", "--orders-db", "--load-save"))

    def test_the_resume_budget_is_bounded_and_the_last_freeze_is_the_row(self):
        # ⚠ The budget is SIX — a game can park more than once at DIFFERENT
        # turns (run civvis-20260830T223229Z parked at t66, was rescued one turn
        # back, played 27 more turns, then parked again at t93; run
        # civvis-20260831T140630Z parked FOUR times by t118 and was killed at
        # 0.589 of the leader when the old budget of three ran dry). So this
        # needs a seventh verdict to prove the seventh attempt is refused. The
        # save list is long because autosaves accumulate one per turn and the
        # resume floor is t20; a short list would force the stride to clamp
        # onto a board that just failed.
        verdicts = ["frozen"] * 7
        saved_wait = climb.wait_watching_the_turn
        saved_recent = climb._recent_autosaves
        climb.wait_watching_the_turn = lambda *a, **k: verdicts.pop(0)
        climb._recent_autosaves = lambda newer_than=None: [
            Path(f"/saves/AutoSave_{n:04d}.Civ6Save") for n in range(160, 130, -1)
        ]
        try:
            code, rows = self.climb_with(
                [{"last_turn": 102}, {"last_turn": 140}, {"last_turn": 151},
                 {"last_turn": 158}, {"last_turn": 159}, {"last_turn": 160},
                 {"last_turn": 160}],
                attempts=1)
        finally:
            climb.wait_watching_the_turn = saved_wait
            climb._recent_autosaves = saved_recent

        self.assertEqual(len(rows), 1)
        row = rows[0]
        self.assertEqual(row["last_turn"], 160)
        self.assertEqual(row["reason"], "attempt frozen", "still frozen after the budget: say so")
        self.assertEqual([r["from_turn"] for r in row["resumes"]],
                         [102, 140, 151, 158, 159, 160])
        # Distinct freezes restart at one-back. The final t158, t159 and t160
        # parks are adjacent, so they use progressively wider strides. The
        # overall six-resume budget still ends the attempt after this row.
        self.assertEqual([r["save"] for r in row["resumes"]],
                         ["AutoSave_0159.Civ6Save", "AutoSave_0158.Civ6Save",
                          "AutoSave_0157.Civ6Save", "AutoSave_0156.Civ6Save",
                          "AutoSave_0155.Civ6Save", "AutoSave_0151.Civ6Save"])
        self.assertTrue(row["resumes"][-1]["tag"].endswith("-cont6"))

    def test_a_resume_that_never_reaches_a_turn_keeps_the_frozen_row(self):
        verdicts = ["frozen", "exited"]
        saved_wait = climb.wait_watching_the_turn
        saved_recent = climb._recent_autosaves
        climb.wait_watching_the_turn = lambda *a, **k: verdicts.pop(0)
        # ⚠ ONE TURN BACK, not the parked turn's own save. `resume_from_autosave`
        # skips the autosave written AT the turn that hung, because reloading it
        # reproduces the hang — so `AutoSave_0102.Civ6Save` for a t102 freeze is
        # no longer a candidate and no resume would be attempted at all.
        climb._recent_autosaves = lambda newer_than=None: [
            Path("/saves/AutoSave_0101.Civ6Save")
        ]
        try:
            code, rows = self.climb_with(
                [{"last_turn": 102, "last_score": 340}, {"last_turn": None}],
                attempts=1)
        finally:
            climb.wait_watching_the_turn = saved_wait
            climb._recent_autosaves = saved_recent
        self.assertEqual(len(rows), 1, "the frozen game is the row, not a hole")
        row = rows[0]
        self.assertEqual(row["attempt"], 1, "and it spends its rung like any played game")
        self.assertEqual(row["last_turn"], 102)
        self.assertEqual(row["last_score"], 340)
        self.assertEqual(row["reason"], "attempt frozen; resume failed")
        self.assertTrue(row["resume_failed"]["tag"].endswith("-cont1"))
        self.assertEqual([r["from_turn"] for r in row["resumes"]], [102])

    def test_a_reload_refused_at_turn_minus_one_keeps_the_frozen_row(self):
        """Live civvis-t12-20261206T055855Z: frozen at t125, its `-cont1` refused
        at the seat check with `wrong_game_victories` and civ6_play's starting
        `turn: -1`. The row must be the game played to t125, not the refusal."""
        verdicts = ["frozen", "exited"]
        saved_wait = climb.wait_watching_the_turn
        saved_recent = climb._recent_autosaves
        climb.wait_watching_the_turn = lambda *a, **k: verdicts.pop(0)
        climb._recent_autosaves = lambda newer_than=None: [
            Path("/saves/AutoSave_0124.Civ6Save")
        ]
        try:
            code, rows = self.climb_with(
                [{"last_turn": 125, "last_score": 410},
                 {"last_turn": -1, "last_score": -1, "reason": "wrong_game_victories"}],
                attempts=1)
        finally:
            climb.wait_watching_the_turn = saved_wait
            climb._recent_autosaves = saved_recent
        self.assertEqual(len(rows), 1)
        row = rows[0]
        self.assertEqual(row["last_turn"], 125)
        self.assertEqual(row["last_score"], 410)
        self.assertEqual(row["reason"], "attempt frozen; resume failed")
        self.assertTrue(row["resume_failed"]["tag"].endswith("-cont1"))

    def test_a_reload_asks_for_the_victory_switches_its_attempt_launched_with(self):
        """A conductor deals the NEXT game's CIVVIS_VICTORIES_OFF as soon as a game
        launches. Live 12-05..06: 5 of 8 T11 reloads and both T12 reloads asked
        for the next game's switches and refused their own save. The attempt
        and its `-contN` are handed the one list read when the attempt launched."""
        verdicts = ["frozen", "exited"]
        saved_wait = climb.wait_watching_the_turn
        saved_recent = climb._recent_autosaves
        climb.wait_watching_the_turn = lambda *a, **k: verdicts.pop(0)
        climb._recent_autosaves = lambda newer_than=None: [
            Path("/saves/AutoSave_0124.Civ6Save")
        ]
        commands = []

        class RecordingPlayer(FakeProc):
            def __init__(self, argv, *args, **kwargs):
                commands.append(list(argv))
                super().__init__(argv, *args, **kwargs)

        dealt = iter([["VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"],
                      ["VICTORY_DIPLOMATIC"], ["VICTORY_DIPLOMATIC"]])
        try:
            with mock.patch.object(climb, "victories_off_policy",
                                   side_effect=lambda *a, **k: next(dealt)), \
                 mock.patch.object(climb.subprocess, "Popen", RecordingPlayer):
                self.climb_with([{"last_turn": 125, "last_score": 410},
                                 {"last_turn": 130, "last_score": 430}], attempts=1)
        finally:
            climb.wait_watching_the_turn = saved_wait
            climb._recent_autosaves = saved_recent
        plays = [c for c in commands if any(str(w).endswith("civ6_play.py") for w in c)]
        self.assertEqual(len(plays), 2, plays)
        self.assertIn("--load-save", plays[1])
        for command in plays:
            self.assertIn("--victories-off=VICTORY_RELIGIOUS,VICTORY_DIPLOMATIC", command)

    def test_the_live_rotation_does_not_replay_a_short_list(self):
        verdicts = ["frozen"] * 4 + ["exited"]
        saved_wait = climb.wait_watching_the_turn
        saved_recent = climb._recent_autosaves
        climb.wait_watching_the_turn = lambda *a, **k: verdicts.pop(0)
        climb._recent_autosaves = lambda newer_than=None: [
            Path(f"/saves/AutoSave_{n:04d}.Civ6Save") for n in range(88, 78, -1)
        ]
        try:
            code, rows = self.climb_with(
                [{"last_turn": 88}] * 5, attempts=1,
            )
        finally:
            climb.wait_watching_the_turn = saved_wait
            climb._recent_autosaves = saved_recent

        self.assertEqual(code, 1)
        self.assertEqual(len(rows), 1)
        # Three reloads, each a different board, and then the hang is given
        # up (`RESUME_EPISODE_MAX`): the fourth freeze at the same turn used
        # to clamp onto `AutoSave_0080`, a board between two that had already
        # hung.
        self.assertEqual(
            [resume["save"] for resume in rows[0]["resumes"]],
            ["AutoSave_0087.Civ6Save", "AutoSave_0084.Civ6Save",
             "AutoSave_0079.Civ6Save"],
        )

    def test_resumes_can_be_switched_off(self):
        verdicts = ["frozen"]
        saved_wait = climb.wait_watching_the_turn
        saved_recent = climb._recent_autosaves
        climb.wait_watching_the_turn = lambda *a, **k: verdicts.pop(0)
        # ⚠ ONE TURN BACK, not the parked turn's own save. `resume_from_autosave`
        # skips the autosave written AT the turn that hung, because reloading it
        # reproduces the hang — so `AutoSave_0102.Civ6Save` for a t102 freeze is
        # no longer a candidate and no resume would be attempted at all.
        climb._recent_autosaves = lambda newer_than=None: [
            Path("/saves/AutoSave_0101.Civ6Save")
        ]
        try:
            code, rows = self.climb_with([{"last_turn": 102}], attempts=1,
                                         argv_extra=("--max-resumes", "0"))
        finally:
            climb.wait_watching_the_turn = saved_wait
            climb._recent_autosaves = saved_recent
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["reason"], "attempt frozen")
        self.assertNotIn("resumes", rows[0])


class LadderBackfillTests(unittest.TestCase):
    """The loop replays whatever the automatic recording missed.

    Recording a summary is best-effort by design — `civ6_play.py` swallows the
    failure so a bookkeeping error can never cost a finished game. That trade
    only holds if something comes back for the misses, and until #1835 nothing
    did: 41 summaries sat unrecorded for three days, one of them the project's
    first Settler victory.
    """

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.runs = Path(self.tmp.name) / "control"
        self.runs.mkdir()
        patch = mock.patch.object(climb, "RUN_ROOT", self.runs)
        patch.start()
        self.addCleanup(patch.stop)
        self.logs = Path(self.tmp.name)
        self.ledger = self.runs / "ladder.json"
        self.ledger.write_text('{"attempts": [], "wins": {}}')

    def write_summary(self, tag: str, **extra) -> None:
        body = {"tag": tag, "finished_utc": "2026-08-16T06:49:58Z",
                "difficulty": "DIFFICULTY_SETTLER", "configured": True,
                "last_turn": 250, "last_score": 1021, "reason": "stopped",
                "outcome": None}
        body.update(extra)
        run_dir = self.runs / tag
        run_dir.mkdir()
        (run_dir / "summary.json").write_text(json.dumps(body))

    def test_an_unrecorded_summary_is_recorded_by_the_worker(self):
        self.write_summary("civvis-dropped")
        worker = climb.start_ladder_backfill(self.logs)
        self.assertEqual(worker.wait(timeout=10), 0)
        state = json.loads(self.ledger.read_text())
        self.assertEqual([a["tag"] for a in state["attempts"]],
                         ["civvis-dropped"])

    def test_a_dropped_win_still_claims_its_rung(self):
        self.write_summary("civvis-dropped-win", outcome={
            "kind": "victory", "won": True, "victory": 0})
        worker = climb.start_ladder_backfill(self.logs)
        self.assertEqual(worker.wait(timeout=10), 0)
        state = json.loads(self.ledger.read_text())
        self.assertEqual(state["wins"]["DIFFICULTY_SETTLER"]["tag"],
                         "civvis-dropped-win")

    def test_a_broken_ledger_never_costs_an_attempt(self):
        # The record is worth less than the game: a backfill that cannot run
        # must report and return, not raise into the loop.
        self.ledger.write_text("{ this is not json")
        self.write_summary("civvis-1")
        worker = climb.start_ladder_backfill(self.logs)
        self.assertNotEqual(worker.wait(timeout=10), 0)
        self.assertIn("JSONDecodeError", (self.logs / "ladder-backfill.log").read_text())

    def test_an_in_flight_backfill_does_not_hold_or_duplicate_startup(self):
        worker = mock.Mock()
        worker.poll.return_value = None
        with mock.patch.object(climb.subprocess, "Popen") as popen:
            self.assertIs(climb.start_ladder_backfill(self.logs, worker), worker)
        worker.wait.assert_not_called()
        popen.assert_not_called()

    def test_failed_spawn_is_best_effort(self):
        with mock.patch.object(climb.subprocess, "Popen", side_effect=OSError("no fork")):
            self.assertIsNone(climb.start_ladder_backfill(self.logs))


class BatchRefreshSecondsTests(unittest.TestCase):
    """A pinned batch measures one program; a single attempt keeps live upgrades.

    The brain re-execs itself onto every origin/main advance at a turn
    boundary, so without this route a "pinned" batch still measures a moving
    program — the ledger stamped one `code_rev` on a run whose decider walked
    through four revisions.
    """

    def test_a_pinned_batch_freezes_the_decider(self):
        self.assertEqual(climb.batch_refresh_seconds(None, "abc1234", 8), 0.0)

    def test_a_single_attempt_keeps_the_brains_live_upgrade(self):
        self.assertIsNone(climb.batch_refresh_seconds(None, "abc1234", 1))

    def test_an_unpinned_batch_is_left_alone(self):
        self.assertIsNone(climb.batch_refresh_seconds(None, None, 8))

    def test_the_operators_choice_always_stands(self):
        self.assertEqual(climb.batch_refresh_seconds(30.0, "abc1234", 8), 30.0)
        self.assertEqual(climb.batch_refresh_seconds(0.0, None, 1), 0.0)

    @staticmethod
    def _play_args(**changes):
        from types import SimpleNamespace
        values = dict(
            difficulty="DIFFICULTY_SETTLER", map="Continents.lua",
            map_size="MAPSIZE_SMALL",
            speed="GAMESPEED_ONLINE", leader=None, max_turns=250,
            timeout=7200.0, timeout_ceiling=None, probe_citizens=False,
            campus_specialist=False, envoys=False, envoy_place=False,
            envoy_levy=False, envoy_consider=False, victory="science",
            strategy="auto", war_from_plan=False, tile_export_every=25,
            refresh_seconds=None, no_peace_deterrence=False, with_=[], without=[],
            no_counter_resolutions=False, combat_frames=0, replan_frames=2,
            settler_escort_cap_sync=True, restart_below_leader_ratio=None,
        )
        values.update(changes)
        return SimpleNamespace(**values)

    def test_a_player_count_reaches_the_play_command_only_when_set(self):
        """`CIVVIS_SEAT_PLAYERS` (operator 2026-12-03: "start playing 3 civ battles
        on duel maps") forwards `--players`; unset keeps today's command line."""
        base = climb.play_command(self._play_args(), "t", Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--players", base)
        three = climb.play_command(self._play_args(players=3), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual(three[three.index("--players") + 1], "3")

    def test_victory_switches_reach_the_play_command_once_read(self):
        """Unset keeps today's command line (civ6_play reads the policy); a list,
        even an empty one, is passed as one `--victories-off=` word."""
        base = climb.play_command(self._play_args(), "t", Path("orders.sqlite"), Path("civvis_orders"))
        self.assertFalse([w for w in base if w.startswith("--victories-off")])
        none_off = climb.play_command(self._play_args(victories_off=[]), "t-cont1",
                                      Path("orders.sqlite"), Path("civvis_orders"))
        self.assertIn("--victories-off=", none_off)
        two_off = climb.play_command(
            self._play_args(victories_off=["VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"]), "t",
            Path("orders.sqlite"), Path("civvis_orders"))
        self.assertIn("--victories-off=VICTORY_RELIGIOUS,VICTORY_DIPLOMATIC", two_off)
        self.assertEqual([w for w in two_off if not w.startswith("--victories-off")], base)

    def test_reached_a_turn_reads_none_and_minus_one_as_no_turn(self):
        self.assertFalse(climb.reached_a_turn({}))
        self.assertFalse(climb.reached_a_turn({"last_turn": None}))
        self.assertFalse(climb.reached_a_turn({"last_turn": -1}))
        self.assertFalse(climb.reached_a_turn({"last_turn": True}))
        self.assertTrue(climb.reached_a_turn({"last_turn": 0}))
        self.assertTrue(climb.reached_a_turn({"last_turn": 125}))

    def test_deal_sessions_reach_the_play_command_only_when_asked(self):
        """`off` keeps today's command line; `all` and `peace` forward the
        matching civ6_play flag."""
        def cmd(mode):
            return climb.play_command(self._play_args(deal_sessions=mode), "t",
                                      Path("orders.sqlite"), Path("civvis_orders"))
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual(cmd("off"), base)
        self.assertEqual(cmd(None), base)
        self.assertIn("--deal-sessions", cmd("all"))
        self.assertIn("--peace-deal-sessions", cmd("peace"))
        self.assertIn("--trade-deal-sessions", cmd("trade"))
        self.assertNotIn("--deal-sessions", base)

    def test_a_continuation_carries_the_hung_rivals_quarantine(self):
        """`--deal-session-quarantine PLAYER:TURN` once per held rival, in a
        stable order; without a hold the command line is today's."""
        base = climb.play_command(self._play_args(), "t-cont1",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--deal-session-quarantine", base)
        self.assertEqual(
            climb.play_command(self._play_args(), "t-cont1", Path("orders.sqlite"),
                               Path("civvis_orders"), quarantine={}), base)
        held = climb.play_command(self._play_args(), "t-cont1", Path("orders.sqlite"),
                                  Path("civvis_orders"), quarantine={5: 164, 1: 150})
        words = [held[i + 1] for i, word in enumerate(held)
                 if word == "--deal-session-quarantine"]
        self.assertEqual(words, ["1:150", "5:164"])
        self.assertEqual([word for word in held
                          if word not in ("--deal-session-quarantine", "1:150", "5:164")],
                         base)

    def test_a_continuation_carries_the_shorter_peace_hold(self):
        """`--deal-session-peace-quarantine PLAYER:TURN` once per held rival,
        beside the game-long hold; without one the command line is today's."""
        base = climb.play_command(self._play_args(), "t-cont1", Path("orders.sqlite"),
                                  Path("civvis_orders"), quarantine={3: 1037})
        self.assertNotIn("--deal-session-peace-quarantine", base)
        self.assertEqual(
            climb.play_command(self._play_args(), "t-cont1", Path("orders.sqlite"),
                               Path("civvis_orders"), quarantine={3: 1037},
                               peace_hold={}), base)
        held = climb.play_command(self._play_args(), "t-cont1", Path("orders.sqlite"),
                                  Path("civvis_orders"), quarantine={3: 1037},
                                  peace_hold={5: 60, 3: 47})
        words = [held[i + 1] for i, word in enumerate(held)
                 if word == "--deal-session-peace-quarantine"]
        self.assertEqual(words, ["3:47", "5:60"])
        self.assertIn("3:1037", held)

    def test_a_rival_that_hung_once_is_asked_for_peace_again(self):
        """Live civvis-t12-20261213T042944Z: the t37 peace ask hung the
        Ottomans' turn, and the game-long hold sent none of the 13 peace asks
        after it until the seat was eliminated at t134. One hang holds peace
        ten turns; a second hang of the same rival holds it for the game."""
        quarantine, peace, hangs = {}, {}, {}
        last = 37 + climb.HUNG_RIVAL_QUARANTINE_TURNS
        climb.hold_hung_rival(quarantine, peace, hangs, 3, last)
        self.assertEqual(quarantine, {3: last}, "every other ask: the rest of the game")
        self.assertEqual(peace, {3: 37 + climb.HUNG_RIVAL_PEACE_HOLD_TURNS})
        self.assertLess(peace[3], quarantine[3])
        climb.hold_hung_rival(quarantine, peace, hangs, 5, 52 + climb.HUNG_RIVAL_QUARANTINE_TURNS)
        self.assertEqual(peace[3], 37 + climb.HUNG_RIVAL_PEACE_HOLD_TURNS,
                         "another rival leaves the first one's hold alone")
        again = 58 + climb.HUNG_RIVAL_QUARANTINE_TURNS
        climb.hold_hung_rival(quarantine, peace, hangs, 3, again)
        self.assertEqual(peace[3], again, "a second hang holds peace for the game")
        self.assertEqual(quarantine[3], again)
        self.assertEqual(hangs, {3: 2, 5: 1})

    def test_the_hung_rival_is_read_from_the_frozen_runs_own_events(self):
        """Live civvis-20261113T171033Z-cont3: a peace session with player 5
        at t149 closed `counter_not_sent`, then `ai_phase_stall` with
        `active_players: [5]`. The hold runs fifteen turns past the stall."""
        import tempfile

        def events(rows):
            run = Path(tempfile.mkdtemp())
            (run / "events.jsonl").write_text(
                "".join(json.dumps(row) + "\n" for row in rows) + "not json\n")
            return run

        session = {"kind": "deal_session", "phase": "closed", "target": 5, "turn": 149,
                   "why": "counter_not_sent"}
        stall = {"kind": "ai_phase_stall", "active_players": [5], "turn": 149}
        self.assertEqual(climb.hung_rival_quarantine(events([session, stall])),
                         (5, 149 + climb.HUNG_RIVAL_QUARANTINE_TURNS))
        # The hold lasts the game: a rival that hung once hangs on the next ask.
        self.assertGreaterEqual(149 + climb.HUNG_RIVAL_QUARANTINE_TURNS, 1000)
        # The last stall record is the one that froze the run.
        earlier = {"kind": "ai_phase_stall", "active_players": [1], "turn": 120}
        self.assertEqual(
            climb.hung_rival_quarantine(events(
                [{**session, "target": 1, "turn": 120}, earlier, session, stall])),
            (5, 149 + climb.HUNG_RIVAL_QUARANTINE_TURNS))
        # No session with that rival on that turn: not this cause, no hold.
        self.assertIsNone(climb.hung_rival_quarantine(events([stall])))
        self.assertIsNone(climb.hung_rival_quarantine(
            events([{**session, "target": 4}, stall])))
        self.assertIsNone(climb.hung_rival_quarantine(
            events([{**session, "turn": 148}, stall])))
        # A stall that names nobody, or several players, holds nobody.
        self.assertIsNone(climb.hung_rival_quarantine(
            events([session, {**stall, "active_players": []}])))
        self.assertIsNone(climb.hung_rival_quarantine(
            events([session, {**stall, "active_players": [4, 5]}])))
        self.assertIsNone(climb.hung_rival_quarantine(
            events([session, {**stall, "turn": None}])))
        # No stall record, no events file.
        self.assertIsNone(climb.hung_rival_quarantine(events([session])))
        self.assertIsNone(climb.hung_rival_quarantine(Path(tempfile.mkdtemp())))

    def test_a_submitted_trade_offer_names_the_hung_rival_too(self):
        """Live civvis-t11-20261210T065830Z-cont3: no `deal_session` rows (the
        deal-session modes are off), a Great Work sale to player 2 submitted
        at t197, then `ai_phase_stall` with `active_players: [2]`. 27 of 27
        stalls on 2026-12-10 looked like this and none was quarantined."""
        import tempfile

        def events(rows):
            run = Path(tempfile.mkdtemp())
            (run / "events.jsonl").write_text(
                "".join(json.dumps(row) + "\n" for row in rows))
            return run

        offer = {"kind": "deal_offer", "reason": "asked", "submitted": True,
                 "target": 2, "turn": 197, "verb": "GREATWORK_LISZT_1=1"}
        stall = {"kind": "ai_phase_stall", "active_players": [2], "core_busy": False,
                 "deal_state": [{"incoming": 3, "outgoing": 1, "pending": False, "with": 2}],
                 "turn": 197}
        self.assertEqual(climb.hung_rival_quarantine(events([offer, stall])),
                         (2, 197 + climb.HUNG_RIVAL_QUARANTINE_TURNS))
        # Offers to others that turn do not move the hold off the hung rival.
        self.assertEqual(
            climb.hung_rival_quarantine(events(
                [{**offer, "target": 1}, offer, {**offer, "target": 3}, stall])),
            (2, 197 + climb.HUNG_RIVAL_QUARANTINE_TURNS))
        # An offer never submitted went to nobody; another rival or turn is
        # not this hang.
        self.assertIsNone(climb.hung_rival_quarantine(
            events([{**offer, "submitted": False}, stall])))
        self.assertIsNone(climb.hung_rival_quarantine(
            events([{**offer, "target": 3}, stall])))
        self.assertIsNone(climb.hung_rival_quarantine(
            events([{**offer, "turn": 196}, stall])))

    def test_deal_sessions_mode_reads_flag_then_env_then_policy_file(self):
        import tempfile
        warnings = []
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertEqual(climb.deal_sessions_mode(None, {}, missing), "off")
            policy.write_text("# comment\nCIVVIS_DEAL_SESSIONS=peace  # trial\n")
            self.assertEqual(climb.deal_sessions_mode(None, {}, policy), "peace")
            self.assertEqual(
                climb.deal_sessions_mode(None, {"CIVVIS_DEAL_SESSIONS": "all"}, policy), "all")
            self.assertEqual(climb.deal_sessions_mode("off", {"CIVVIS_DEAL_SESSIONS": "all"},
                                                      policy), "off")
            policy.write_text("CIVVIS_DEAL_SESSIONS=sometimes\n")
            self.assertEqual(climb.deal_sessions_mode(None, {}, policy, warnings.append), "off")
        self.assertEqual(len(warnings), 1)

    def test_the_played_tree_names_a_switch_the_host_policy_leaves_unsaid(self):
        # A host whose policy file names none of the ladder's switches plays
        # the tree's (`deploy/live-policy.txt`); what the host does name, off
        # included, still decides, and the environment decides over both.
        with tempfile.TemporaryDirectory() as tmp:
            host, tree, missing = Path(tmp) / "policy", Path(tmp) / "tree", Path(tmp) / "absent"
            tree.write_text("# the ladder's\nCIVVIS_DEAL_SESSIONS=all\nCIVVIS_WC_JOIN_CAST=1  # votes\n")
            self.assertEqual(climb.deal_sessions_mode(None, {}, missing, tree=tree), "all")
            self.assertIs(climb.wc_join_cast_mode(None, {}, missing), False)
            self.assertIs(climb.policy_switch("CIVVIS_WC_JOIN_CAST", None, {}, missing, tree), True)
            self.assertIs(climb.policy_switch("CIVVIS_DV_JOIN_CAST", None, {}, missing, tree), False)
            host.write_text("CIVVIS_SEAT_LEADER=random\n")
            self.assertEqual(climb.deal_sessions_mode(None, {}, host, tree=tree), "all")
            self.assertIs(climb.policy_switch("CIVVIS_WC_JOIN_CAST", None, {}, host, tree), True)
            host.write_text("CIVVIS_DEAL_SESSIONS=off\nCIVVIS_WC_JOIN_CAST=0\n")
            self.assertEqual(climb.deal_sessions_mode(None, {}, host, tree=tree), "off")
            self.assertIs(climb.policy_switch("CIVVIS_WC_JOIN_CAST", None, {}, host, tree), False)
            self.assertEqual(
                climb.deal_sessions_mode(None, {"CIVVIS_DEAL_SESSIONS": "peace"}, host, tree=tree),
                "peace")
            self.assertIs(
                climb.policy_switch("CIVVIS_WC_JOIN_CAST", None, {"CIVVIS_WC_JOIN_CAST": "1"},
                                    host, tree), True)
            self.assertIs(climb.policy_switch("CIVVIS_WC_JOIN_CAST", False, {}, missing, tree), False)
            # A caller that names its own policy file reads that file alone.
            self.assertEqual(climb.deal_sessions_mode(None, {}, missing), "off")
            self.assertEqual(climb.policy_value("CIVVIS_DEAL_SESSIONS", {}, missing), "")
            self.assertEqual(climb.policy_value("CIVVIS_DEAL_SESSIONS", {}, missing, missing), "")

    def test_the_tree_policy_file_names_only_switches_the_climb_reads(self):
        # A key nothing reads would sit in `deploy/live-policy.txt` as a
        # setting the ladder appears to play. The keys are discovered from the
        # climb's own source, not listed here.
        source = Path(climb.__file__).read_text(encoding="utf-8")
        switches = set(re.findall(r'policy_switch\("(CIVVIS_[A-Z0-9_]+)"', source))
        self.assertGreaterEqual(len(switches), 10, "the climb's switch keys were not found")
        self.assertTrue(climb.TREE_POLICY_FILE.is_file(), climb.TREE_POLICY_FILE)
        named = {}
        for number, line in enumerate(climb.TREE_POLICY_FILE.read_text(encoding="utf-8").splitlines(), 1):
            line = line.split("#", 1)[0].strip()
            if not line:
                continue
            key, sep, value = line.partition("=")
            self.assertTrue(sep and value, f"line {number} is not KEY=VALUE: {line!r}")
            self.assertNotIn(key, named, f"{key} is named twice")
            named[key] = value
        self.assertTrue(named, "the tree policy file names no switch")
        for key, value in named.items():
            if key == "CIVVIS_DEAL_SESSIONS":
                self.assertIn(value, climb.DEAL_SESSION_FLAGS)
                self.assertEqual(
                    climb.deal_sessions_mode(None, {}, Path("/nonexistent/policy"),
                                             tree=climb.TREE_POLICY_FILE), value)
                continue
            self.assertIn(key, switches, f"{key} is not a key the climb reads")
            self.assertIn(value.lower(), climb.DEAL_ASK_ON_TICK_ON + ("0", "false", "no", "off"))
            self.assertIs(
                climb.policy_switch(key, None, {}, Path("/nonexistent/policy"), climb.TREE_POLICY_FILE),
                value.lower() in climb.DEAL_ASK_ON_TICK_ON)

    def test_the_deferred_deal_question_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--deal-ask-on-tick", base)
        armed = climb.play_command(self._play_args(deal_ask_on_tick=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--deal-ask-on-tick"], base)
        self.assertEqual(armed.count("--deal-ask-on-tick"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.deal_ask_on_tick_mode(None, {}, missing), False)
            policy.write_text("# comment\nCIVVIS_DEAL_ASK_ON_TICK=1  # trial\n")
            self.assertIs(climb.deal_ask_on_tick_mode(None, {}, policy), True)
            self.assertIs(climb.deal_ask_on_tick_mode(False, {}, policy), False)
            self.assertIs(
                climb.deal_ask_on_tick_mode(None, {"CIVVIS_DEAL_ASK_ON_TICK": "off"}, policy),
                False)
            self.assertIs(
                climb.deal_ask_on_tick_mode(None, {"CIVVIS_DEAL_ASK_ON_TICK": "yes"}, missing),
                True)
            self.assertIs(climb.deal_ask_on_tick_mode(True, {}, missing), True)

    def test_declining_a_left_refusal_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--deal-counter-refuse", base)
        armed = climb.play_command(self._play_args(deal_counter_refuse=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--deal-counter-refuse"], base)
        self.assertEqual(armed.count("--deal-counter-refuse"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.deal_counter_refuse_mode(None, {}, missing), False)
            policy.write_text("CIVVIS_DEAL_ASK_ON_TICK=1\n")
            self.assertIs(climb.deal_counter_refuse_mode(None, {}, policy), False)
            policy.write_text("CIVVIS_DEAL_ASK_ON_TICK=1\nCIVVIS_DEAL_COUNTER_REFUSE=on  # trial\n")
            self.assertIs(climb.deal_counter_refuse_mode(None, {}, policy), True)
            self.assertIs(climb.deal_counter_refuse_mode(False, {}, policy), False)
            self.assertIs(climb.deal_counter_refuse_mode(
                None, {"CIVVIS_DEAL_COUNTER_REFUSE": "0"}, policy), False)
            self.assertIs(climb.deal_counter_refuse_mode(
                None, {"CIVVIS_DEAL_COUNTER_REFUSE": "1"}, missing), True)
            self.assertIs(climb.deal_ask_on_tick_mode(None, {}, policy), True)

    def test_proposing_a_priced_luxury_refusal_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--luxury-quote-proposals", base)
        armed = climb.play_command(self._play_args(luxury_quote_proposals=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--luxury-quote-proposals"], base)
        self.assertEqual(armed.count("--luxury-quote-proposals"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.luxury_quote_proposals_mode(None, {}, missing), False)
            policy.write_text("CIVVIS_DEAL_COUNTER_REFUSE=1\n")
            self.assertIs(climb.luxury_quote_proposals_mode(None, {}, policy), False)
            policy.write_text("CIVVIS_LUXURY_QUOTE_PROPOSALS=1  # trial\n")
            self.assertIs(climb.luxury_quote_proposals_mode(None, {}, policy), True)
            self.assertIs(climb.luxury_quote_proposals_mode(False, {}, policy), False)
            self.assertIs(climb.luxury_quote_proposals_mode(
                None, {"CIVVIS_LUXURY_QUOTE_PROPOSALS": "off"}, policy), False)
            self.assertIs(climb.luxury_quote_proposals_mode(
                None, {"CIVVIS_LUXURY_QUOTE_PROPOSALS": "on"}, missing), True)

    def test_withdrawing_an_unanswered_proposal_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--unanswered-proposal-withdraw", base)
        armed = climb.play_command(self._play_args(unanswered_proposal_withdraw=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--unanswered-proposal-withdraw"],
                         base)
        self.assertEqual(armed.count("--unanswered-proposal-withdraw"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.unanswered_proposal_withdraw_mode(None, {}, missing), False)
            policy.write_text("CIVVIS_LUXURY_QUOTE_PROPOSALS=1\n")
            self.assertIs(climb.unanswered_proposal_withdraw_mode(None, {}, policy), False)
            policy.write_text("CIVVIS_UNANSWERED_PROPOSAL_WITHDRAW=1  # trial\n")
            self.assertIs(climb.unanswered_proposal_withdraw_mode(None, {}, policy), True)
            self.assertIs(climb.unanswered_proposal_withdraw_mode(False, {}, policy), False)
            self.assertIs(climb.unanswered_proposal_withdraw_mode(
                None, {"CIVVIS_UNANSWERED_PROPOSAL_WITHDRAW": "off"}, policy), False)
            self.assertIs(climb.unanswered_proposal_withdraw_mode(
                None, {"CIVVIS_UNANSWERED_PROPOSAL_WITHDRAW": "on"}, missing), True)

    def test_joining_the_diplomatic_victory_winner_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--dv-join-winner", base)
        armed = climb.play_command(self._play_args(dv_join_winner=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--dv-join-winner"], base)
        self.assertEqual(armed.count("--dv-join-winner"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.dv_join_winner_mode(None, {}, missing), False)
            policy.write_text("CIVVIS_UNANSWERED_PROPOSAL_WITHDRAW=1\n")
            self.assertIs(climb.dv_join_winner_mode(None, {}, policy), False)
            policy.write_text("CIVVIS_DV_JOIN_WINNER=1  # trial\n")
            self.assertIs(climb.dv_join_winner_mode(None, {}, policy), True)
            self.assertIs(climb.dv_join_winner_mode(False, {}, policy), False)
            self.assertIs(climb.dv_join_winner_mode(
                None, {"CIVVIS_DV_JOIN_WINNER": "off"}, policy), False)
            self.assertIs(climb.dv_join_winner_mode(
                None, {"CIVVIS_DV_JOIN_WINNER": "on"}, missing), True)

    def test_joining_the_congress_plurality_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--wc-join-plurality", base)
        armed = climb.play_command(self._play_args(wc_join_plurality=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--wc-join-plurality"], base)
        self.assertEqual(armed.count("--wc-join-plurality"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.wc_join_plurality_mode(None, {}, missing), False)
            policy.write_text("CIVVIS_DV_JOIN_WINNER=1\n")
            self.assertIs(climb.wc_join_plurality_mode(None, {}, policy), False)
            policy.write_text("CIVVIS_WC_JOIN_PLURALITY=1  # trial\n")
            self.assertIs(climb.wc_join_plurality_mode(None, {}, policy), True)
            self.assertIs(climb.wc_join_plurality_mode(False, {}, policy), False)
            self.assertIs(climb.wc_join_plurality_mode(
                None, {"CIVVIS_WC_JOIN_PLURALITY": "off"}, policy), False)
            self.assertIs(climb.wc_join_plurality_mode(
                None, {"CIVVIS_WC_JOIN_PLURALITY": "on"}, missing), True)

    def test_carrying_the_tie_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--wc-carry-tie", base)
        armed = climb.play_command(self._play_args(wc_carry_tie=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--wc-carry-tie"], base)
        self.assertEqual(armed.count("--wc-carry-tie"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.wc_carry_tie_mode(None, {}, missing), False)
            policy.write_text("CIVVIS_WC_JOIN_CAST=1\n")
            self.assertIs(climb.wc_carry_tie_mode(None, {}, policy), False)
            policy.write_text("CIVVIS_WC_CARRY_TIE=1\n")
            self.assertIs(climb.wc_carry_tie_mode(None, {}, policy), True)
            self.assertIs(climb.wc_carry_tie_mode(False, {}, policy), False)
            self.assertIs(climb.wc_carry_tie_mode(
                None, {"CIVVIS_WC_CARRY_TIE": "on"}, missing), True)

    def test_carrying_an_offered_target_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--wc-carry-offered", base)
        armed = climb.play_command(self._play_args(wc_carry_offered=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--wc-carry-offered"], base)
        self.assertEqual(armed.count("--wc-carry-offered"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.wc_carry_offered_mode(None, {}, missing), False)
            policy.write_text("CIVVIS_WC_JOIN_CAST=1\n")
            self.assertIs(climb.wc_carry_offered_mode(None, {}, policy), False)
            policy.write_text("CIVVIS_WC_CARRY_OFFERED=1\n")
            self.assertIs(climb.wc_carry_offered_mode(None, {}, policy), True)
            self.assertIs(climb.wc_carry_offered_mode(False, {}, policy), False)
            self.assertIs(climb.wc_carry_offered_mode(
                None, {"CIVVIS_WC_CARRY_OFFERED": "on"}, missing), True)

    def test_joining_the_competitions_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--wc-join-competitions", base)
        armed = climb.play_command(self._play_args(wc_join_competitions=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--wc-join-competitions"], base)
        self.assertEqual(armed.count("--wc-join-competitions"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.wc_join_competitions_mode(None, {}, missing), False)
            policy.write_text("CIVVIS_WC_JOIN_CAST=1\n")
            self.assertIs(climb.wc_join_competitions_mode(None, {}, policy), False)
            policy.write_text("CIVVIS_WC_JOIN_COMPETITIONS=1\n")
            self.assertIs(climb.wc_join_competitions_mode(None, {}, policy), True)
            self.assertIs(climb.wc_join_competitions_mode(False, {}, policy), False)
            self.assertIs(climb.wc_join_competitions_mode(
                None, {"CIVVIS_WC_JOIN_COMPETITIONS": "on"}, missing), True)

    def test_the_military_edge_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--wc-military-edge", base)
        armed = climb.play_command(self._play_args(wc_military_edge=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--wc-military-edge"], base)
        self.assertEqual(armed.count("--wc-military-edge"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.wc_military_edge_mode(None, {}, missing), False)
            policy.write_text("CIVVIS_DV_CLAIM_CAST=1\n")
            self.assertIs(climb.wc_military_edge_mode(None, {}, policy), False)
            policy.write_text("CIVVIS_WC_MILITARY_EDGE=1\n")
            self.assertIs(climb.wc_military_edge_mode(None, {}, policy), True)
            self.assertIs(climb.wc_military_edge_mode(False, {}, policy), False)
            self.assertIs(climb.wc_military_edge_mode(
                None, {"CIVVIS_WC_MILITARY_EDGE": "on"}, missing), True)

    def test_the_cast_priced_claim_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--dv-claim-cast", base)
        armed = climb.play_command(self._play_args(dv_claim_cast=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--dv-claim-cast"], base)
        self.assertEqual(armed.count("--dv-claim-cast"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.dv_claim_cast_mode(None, {}, missing), False)
            policy.write_text("CIVVIS_DV_JOIN_CAST=1\n")
            self.assertIs(climb.dv_claim_cast_mode(None, {}, policy), False)
            policy.write_text("CIVVIS_DV_CLAIM_CAST=1\n")
            self.assertIs(climb.dv_claim_cast_mode(None, {}, policy), True)
            self.assertIs(climb.dv_claim_cast_mode(False, {}, policy), False)
            self.assertIs(climb.dv_claim_cast_mode(
                None, {"CIVVIS_DV_CLAIM_CAST": "on"}, missing), True)

    def test_the_diplomatic_victory_join_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--dv-join-cast", base)
        armed = climb.play_command(self._play_args(dv_join_cast=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--dv-join-cast"], base)
        self.assertEqual(armed.count("--dv-join-cast"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.dv_join_cast_mode(None, {}, missing), False)
            policy.write_text("CIVVIS_WC_JOIN_CAST=1\n")
            self.assertIs(climb.dv_join_cast_mode(None, {}, policy), False)
            policy.write_text("CIVVIS_DV_JOIN_CAST=1\n")
            self.assertIs(climb.dv_join_cast_mode(None, {}, policy), True)
            self.assertIs(climb.dv_join_cast_mode(False, {}, policy), False)
            self.assertIs(climb.dv_join_cast_mode(
                None, {"CIVVIS_DV_JOIN_CAST": "on"}, missing), True)

    def test_joining_the_cast_votes_is_opt_in_and_reaches_the_play_command(self):
        import tempfile
        base = climb.play_command(self._play_args(), "t",
                                  Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--wc-join-cast", base)
        armed = climb.play_command(self._play_args(wc_join_cast=True), "t",
                                   Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual([word for word in armed if word != "--wc-join-cast"], base)
        self.assertEqual(armed.count("--wc-join-cast"), 1)
        with tempfile.TemporaryDirectory() as tmp:
            policy = Path(tmp) / "policy"
            missing = Path(tmp) / "absent"
            self.assertIs(climb.wc_join_cast_mode(None, {}, missing), False)
            policy.write_text("CIVVIS_WC_JOIN_PLURALITY=1\n")
            self.assertIs(climb.wc_join_cast_mode(None, {}, policy), False)
            policy.write_text("CIVVIS_WC_JOIN_CAST=1  # every regular resolution\n")
            self.assertIs(climb.wc_join_cast_mode(None, {}, policy), True)
            self.assertIs(climb.wc_join_cast_mode(False, {}, policy), False)
            self.assertIs(climb.wc_join_cast_mode(
                None, {"CIVVIS_WC_JOIN_CAST": "off"}, policy), False)
            self.assertIs(climb.wc_join_cast_mode(
                None, {"CIVVIS_WC_JOIN_CAST": "on"}, missing), True)

    def test_the_leader_score_line_reaches_the_play_command_only_when_set(self):
        """Legacy launchers retain their argv shape; live play ignores it and
        defaults to the full-game policy when the option is absent."""
        cmd = climb.play_command(
            self._play_args(restart_below_leader_ratio=0.50), "t",
            Path("orders.sqlite"), Path("civvis_orders"))
        self.assertIn("--restart-below-leader-ratio", cmd)
        self.assertEqual(cmd[cmd.index("--restart-below-leader-ratio") + 1], "0.5")
        self.assertNotIn(
            "--restart-below-leader-ratio",
            climb.play_command(self._play_args(), "t",
                               Path("orders.sqlite"), Path("civvis_orders")))

    def test_a_screened_gene_is_dealt_one_arm_per_game_from_its_tag(self):
        """The arm is a function of the game's tag alone, so a `-contN`
        continuation inherits it and the ledger can re-derive it; the arm equal
        to the gene's live default is unarmed and the other is the gene's one
        flag; the labels reach civ6_play either way."""
        import genes
        host_only = next(row.tag for row in genes.genes() if row.host_only)
        held_opt_in = next(row.tag for row in genes.genes()
                           if row.opt_in and genes.live_arm(row.tag)["live_default"] == "off")
        for gene, on_words, off_words in (
            (host_only, [], ["--civvis-without", host_only]),
            (held_opt_in, ["--civvis-with", held_opt_in], []),
        ):
            arms = {climb.screen_arm(f"civvis-2026090{i}T000000Z", gene, "DIFFICULTY_KING",
                                     "science") for i in range(1, 40)}
            self.assertEqual(arms, {"on", "off"}, "forty tags must deal both arms")
            tag = "civvis-20260901T132005Z"
            arm = climb.screen_arm(tag, gene, "DIFFICULTY_KING", "science")
            self.assertEqual(climb.screen_arm(tag + "-cont3", gene, "DIFFICULTY_KING",
                                              "science"), arm)
            self.assertEqual(climb.screen_stem(tag + "-cont12"), tag)
            args = self._play_args(screen_gene=gene, difficulty="DIFFICULTY_KING")
            for segment in (tag, tag + "-cont1"):
                cmd = climb.play_command(args, segment, Path("db"), Path("bin"))
                expected = on_words if arm == "on" else off_words
                arm_words = cmd[:cmd.index("--screen-gene")]
                self.assertEqual([w for w in arm_words
                                  if w in ("--civvis-with", "--civvis-without", gene)],
                                 expected, segment)
                self.assertEqual(cmd[cmd.index("--screen-gene") + 1], gene)
                self.assertEqual(cmd[cmd.index("--screen-arm") + 1], arm)
        # Unscreened batches are byte-identical to before.
        cmd = climb.play_command(self._play_args(), "t", Path("db"), Path("bin"))
        self.assertNotIn("--screen-gene", cmd)

    def test_a_screen_with_no_live_arm_is_refused_but_the_batch_is_not(self):
        import genes
        production = next(row.tag for row in genes.genes() if row.production)
        host_only = next(row.tag for row in genes.genes() if row.host_only)
        self.assertEqual(climb.screen_deal(self._play_args()), ([], {}))
        self.assertEqual(climb.screen_deal(self._play_args(screen_gene=host_only)), ([host_only], {}))
        for why, words in (("cannot be screened", {"screen_gene": production}),
                           ("unknown tag", {"screen_gene": "no-such-gene"}),
                           ("batch's own arm", {"screen_gene": host_only, "without": [host_only]}),
                           ("batch's own arm", {"screen_gene": host_only, "with_": [host_only]})):
            dealt, idle = climb.screen_deal(self._play_args(**words))
            self.assertEqual(dealt, [], why)
            self.assertIn(why, idle[words["screen_gene"]])

    def test_every_rule_of_a_screen_has_its_own_coin_and_one_word_each(self):
        """Several rules share a game: each arm is that rule's own hash of the
        tag, so any two split their games into four about equal cells."""
        import live_screen
        rules = list(live_screen.menu())[:3]
        args = self._play_args(screen_gene=",".join(rules), difficulty="DIFFICULTY_KING",
                               screen_idle={"d-rule": "it is on this host's force list"})
        cells = {}
        for n in range(400):
            tag = f"civvis-20260901T{n:06d}Z"
            cmd = climb.play_command(args, tag, Path("db"), Path("bin"))
            arms = live_screen.arms_of(cmd[cmd.index("--screen-gene") + 1], cmd[cmd.index("--screen-arm") + 1])
            self.assertEqual(arms, {rule: climb.screen_arm(tag, rule, "DIFFICULTY_KING", args.victory)
                                    for rule in rules}, "the arm one rule alone would be dealt")
            self.assertEqual(cmd[cmd.index("--screen-idle") + 1], "d-rule=it is on this host's force list")
            cells[tuple(arms.values())] = cells.get(tuple(arms.values()), 0) + 1
        self.assertEqual(len(cells), 8)
        self.assertGreater(min(cells.values()), 25, cells)

    def test_play_command_preserves_leader_in_new_and_resumed_games(self):
        for requested in (None, "LEADER_PERICLES", "LEADER_TRAJAN"):
            for save in (None, Path("AutoSave.Civ6Save")):
                with self.subTest(requested=requested, save=save):
                    cmd = climb.play_command(
                        self._play_args(leader=requested), "t",
                        Path("orders.sqlite"), Path("civvis_orders"), load_save=save)
                    self.assertEqual(cmd[cmd.index("--leader") + 1],
                                     requested or climb.ROMAN_LEADER)

    def test_the_lobby_reaches_the_play_command_for_new_and_resumed_games(self):
        """★ THE MAP WAS NEVER FORWARDED, so every ladder game played the
        `civ6_play` default whatever a host asked for. Size and speed were
        forwarded but the map had no flag at all to forward. All three cross
        verbatim now, and a resumed attempt is driven by the same world as the
        attempt it continues — reloading a Pangaea autosave into a command line
        that says Continents would describe the wrong game in the ledger."""
        args = self._play_args(map="Pangaea.lua", map_size="MAPSIZE_TINY",
                               speed="GAMESPEED_STANDARD")
        for save in (None, Path("AutoSave.Civ6Save")):
            with self.subTest(save=save):
                cmd = climb.play_command(args, "t", Path("orders.sqlite"),
                                         Path("civvis_orders"), load_save=save)
                for flag, expected in (("--map", "Pangaea.lua"),
                                       ("--map-size", "MAPSIZE_TINY"),
                                       ("--speed", "GAMESPEED_STANDARD")):
                    self.assertEqual(cmd[cmd.index(flag) + 1], expected)

    def test_the_climb_offers_exactly_the_maps_play_can_be_driven_to(self):
        """Discovered from `civ6_play.OPTIONS`, never restated: a second copy of
        the list is complete the day it is written and wrong afterwards."""
        import civ6_play
        self.assertEqual(climb.MAP_SCRIPTS, list(civ6_play.OPTIONS["map_type"]))
        self.assertIn("Pangaea.lua", climb.MAP_SCRIPTS)

    def test_new_and_resumed_games_keep_firaxis_in_the_upper_left(self):
        for save in (None, Path("AutoSave.Civ6Save")):
            with self.subTest(save=save):
                cmd = climb.play_command(self._play_args(), "t",
                                         Path("orders.sqlite"), Path("civvis_orders"),
                                         load_save=save)
                for flag, expected in (("--window-side", "left"),
                                       ("--window-frac", "0.5"), ("--window-vfrac", "0.5")):
                    self.assertEqual(cmd[cmd.index(flag) + 1], expected)

    def test_the_mid_turn_frames_reach_the_play_command(self):
        """The combat frame (#2132) was never forwarded by the climb, so no
        ladder run ever played it; both frame counts now cross verbatim, the
        replan frames on by default and withholdable with 0."""
        cmd = climb.play_command(self._play_args(), "t",
                                 Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual(cmd[cmd.index("--replan-frames") + 1], "2")
        self.assertEqual(cmd[cmd.index("--combat-frames") + 1], "0")
        cmd = climb.play_command(self._play_args(replan_frames=0, combat_frames=1), "t",
                                 Path("orders.sqlite"), Path("civvis_orders"))
        self.assertEqual(cmd[cmd.index("--replan-frames") + 1], "0")
        self.assertEqual(cmd[cmd.index("--combat-frames") + 1], "1")

    def test_the_safe_escort_setting_reaches_play_for_both_values(self):
        cmd = climb.play_command(self._play_args(), "t",
                                 Path("orders.sqlite"), Path("civvis_orders"))
        self.assertIn("--settler-escort-cap-sync", cmd)
        self.assertNotIn("--no-settler-escort-cap-sync", cmd)
        self.assertIn(
            "--no-settler-escort-cap-sync",
            climb.play_command(self._play_args(settler_escort_cap_sync=False), "t",
                               Path("orders.sqlite"), Path("civvis_orders")),
            "an explicit batch opt-out must reach civ6_play.py",
        )

    def test_the_batch_cli_declares_the_safe_default_and_opt_out(self):
        source = Path(climb.__file__).read_text()
        self.assertIn('ap.add_argument("--settler-escort-cap-sync", dest="settler_escort_cap_sync",\n'
                      '                    action="store_true", default=True,', source)
        self.assertIn('ap.add_argument("--no-settler-escort-cap-sync", dest="settler_escort_cap_sync",\n'
                      '                    action="store_false",', source)

    def test_a_withheld_deterrence_reaches_the_play_command(self):
        cmd = climb.play_command(self._play_args(no_peace_deterrence=True), "t",
                                 Path("orders.sqlite"), Path("civvis_orders"))
        self.assertIn("--no-peace-deterrence", cmd)
        cmd = climb.play_command(self._play_args(), "t",
                                 Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--no-peace-deterrence", cmd)

    def test_every_attempt_bakes_the_fast_dialogue_timer(self):
        cmd = climb.play_command(self._play_args(), "t",
                                 Path("orders.sqlite"), Path("civvis_orders"))
        at = cmd.index("--dialogue-seconds")
        self.assertEqual(cmd[at + 1], "0.25")

    def test_a_congress_control_batch_reaches_the_play_command(self):
        cmd = climb.play_command(
            self._play_args(no_counter_resolutions=True), "t",
            Path("orders.sqlite"), Path("civvis_orders"))
        self.assertIn("--no-counter-resolutions", cmd)
        self.assertNotIn(
            "--no-counter-resolutions",
            climb.play_command(self._play_args(), "t",
                               Path("orders.sqlite"), Path("civvis_orders")),
            "the treatment half withholds nothing",
        )

    def test_a_batch_can_be_the_control_half_of_a_live_ab(self):
        cmd = climb.play_command(
            self._play_args(without=["peacetime-deterrence"]), "t",
            Path("orders.sqlite"), Path("civvis_orders"))
        at = cmd.index("--civvis-without")
        self.assertEqual(cmd[at + 1], "peacetime-deterrence")
        self.assertNotIn(
            "--civvis-without",
            climb.play_command(self._play_args(), "t",
                               Path("orders.sqlite"), Path("civvis_orders")),
            "the treatment half withholds nothing",
        )

    def test_a_batch_can_restore_a_ledger_held_live_gene(self):
        cmd = climb.play_command(
            self._play_args(with_=["stacked-escort"]), "t",
            Path("orders.sqlite"), Path("civvis_orders"))
        at = cmd.index("--civvis-with")
        self.assertEqual(cmd[at + 1], "stacked-escort")
        self.assertNotIn(
            "--civvis-with",
            climb.play_command(self._play_args(), "t",
                               Path("orders.sqlite"), Path("civvis_orders")),
            "the deployment arm must not turn a held gene back on",
        )

    def test_the_freeze_reaches_the_play_command(self):
        cmd = climb.play_command(self._play_args(refresh_seconds=0.0), "t",
                                 Path("orders.sqlite"), Path("civvis_orders"))
        at = cmd.index("--civvis-refresh-seconds")
        self.assertEqual(cmd[at + 1], "0.0")

    def test_no_choice_sends_no_refresh_flag(self):
        cmd = climb.play_command(self._play_args(), "t",
                                 Path("orders.sqlite"), Path("civvis_orders"))
        self.assertNotIn("--civvis-refresh-seconds", cmd)


class TheWedgeWatchdogGetsThisBatchsBuildToo(unittest.TestCase):
    """⚠⚠ Every helper is refreshed per batch except the one that kills games.

    `retire_popup_clearers` and `retire_mirror` both exist so "this batch gets
    the current build". The agent wedge watchdog had no equivalent: the
    interactive host starts it once and thereafter only ADOPTS it across
    supervisor restarts, so a zsh script that loads its code at process start
    keeps running yesterday's copy for as long as the host lives.

    Measured on 2026-08-28, and it cost the diagnosis of three wedged games:
    #2698 taught the watchdog to `sample` a wedged Civilization VI before
    killing it, merged 15:34, and the 15:58 wedge captured nothing because the
    watchdog process had started at 14:04.
    """

    def test_an_inherited_watchdog_is_stopped(self):
        with mock.patch.object(climb, "matching_pids",
                               return_value=[4242]) as found, \
                mock.patch.object(climb.os, "kill") as killed:
            stopped = climb.retire_stale_wedge_watchdog()
        self.assertEqual(stopped, [4242])
        self.assertEqual(found.call_args[0][0],
                         "civvis-agent-wedge-watchdog.sh")
        killed.assert_called_once_with(4242, signal.SIGTERM)

    def test_no_watchdog_is_not_an_error(self):
        with mock.patch.object(climb, "matching_pids",
                               return_value=[]), \
                mock.patch.object(climb.os, "kill") as killed:
            self.assertEqual(climb.retire_stale_wedge_watchdog(), [])
        killed.assert_not_called()

    def test_a_watchdog_that_died_first_is_not_reported_stopped(self):
        with mock.patch.object(climb, "matching_pids",
                               return_value=[1, 2]), \
                mock.patch.object(climb.os, "kill",
                                  side_effect=[ProcessLookupError, None]):
            self.assertEqual(climb.retire_stale_wedge_watchdog(), [2])

    def test_a_refusal_does_not_stop_the_batch(self):
        """A helper we may not signal is a warning, never a dead batch."""
        with mock.patch.object(climb, "matching_pids",
                               return_value=[7]), \
                mock.patch.object(climb.os, "kill",
                                  side_effect=PermissionError("denied")):
            self.assertEqual(climb.retire_stale_wedge_watchdog(), [])

    def test_it_never_starts_one_itself(self):
        """Starting a second is the duplicate this avoids; the host owns it."""
        source = (Path(__file__).resolve().parent
                  / "civ6_civvis_climb.py").read_text(encoding="utf-8")
        body = source[source.index("def retire_stale_wedge_watchdog"):
                      source.index("def ensure_popup_clear")]
        self.assertNotIn("_detach", body)
        self.assertNotIn("Popen", body)

    def test_the_batch_retires_it_beside_the_other_helpers(self):
        source = (Path(__file__).resolve().parent
                  / "civ6_civvis_climb.py").read_text(encoding="utf-8")
        self.assertIn("ensure_popup_clear()\n"
                      "    # The host restarts this one; see "
                      "`retire_stale_wedge_watchdog`.\n"
                      "    retire_stale_wedge_watchdog()", source)


class ExitWhileStaleIsFrozen(unittest.TestCase):
    """⭐⭐⭐ THE WEDGE WATCHDOG'S KILL MUST REACH THE RESUME PATH.

    Civ 6 writes an autosave every turn, and `resume_from_autosave` reloads one
    into a FRESH Civ 6 — the only thing that recovers a parked core, whose own
    process no longer answers input at all. But it runs ONLY for `why ==
    "frozen"`, and `frozen_s` here is 900 s while the external wedge watchdog
    signals the player after five confirmed one-minute samples. So the watchdog
    always won the race, `play.wait()` returned, the attempt was filed as
    "exited", and the autosave on disk was discarded.

    The evidence is the run tags: seven `<tag>-contN` runs exist, every one from
    08-17..19, and NONE since the watchdog began signalling — which is exactly
    the window in which parked cores became the dominant way a run dies, taking
    games as deep as t179 holding 15 cities at 0.763 of the leader.
    """

    class _DyingPlay:
        """A player that exits on the Nth wait, as an outside signal makes it."""

        def __init__(self, clock, step, die_on):
            self.signalled = None
            self._clock, self._step = clock, step
            self._die_on, self._waits = die_on, 0

        def wait(self, timeout=None):
            self._waits += 1
            self._clock["t"] += self._step
            if self._waits >= self._die_on:
                return 0
            raise climb.subprocess.TimeoutExpired("play", timeout or 0)

        def send_signal(self, sig):
            self.signalled = sig

        def kill(self):
            pass

    def _run(self, die_on, step=60.0, frozen_s=900.0, handoff=None):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "run").mkdir()
            (root / "run" / "events.jsonl").write_text(
                json.dumps({"kind": "turn", "turn": 102}) + "\n")
            if handoff is not None:
                (root / "run" / climb.WEDGE_HANDOFF_MARKER).write_text(handoff)
            original = climb.RUN_ROOT
            climb.RUN_ROOT = root
            clock = {"t": 0.0}
            try:
                play = self._DyingPlay(clock, step, die_on)
                with mock.patch.object(climb.time, "time", lambda: clock["t"]):
                    return climb.wait_watching_the_turn(
                        play, "run", 100_000.0, frozen_s,
                        locked_probe=lambda: False, paused_probe=lambda: False)
            finally:
                climb.RUN_ROOT = original

    def test_a_player_killed_on_a_stale_turn_is_frozen_not_exited(self):
        # The turn lands at t=60 and the player is signalled at t=360, so the
        # turn had been stale for 300 s — past EXIT_WHILE_STALE_S (240 s), and
        # about when the watchdog's fifth no-progress sample confirms a wedge.
        self.assertEqual(self._run(die_on=6), "frozen")

    def test_a_game_that_simply_ends_is_still_exited(self):
        # Stale for only 60 s: an attempt reaching its own end screen must not
        # be reloaded from an autosave.
        self.assertEqual(self._run(die_on=2), "exited")

    def test_the_threshold_sits_under_the_watchdogs_confirmation(self):
        """The watchdog confirms over five 60 s samples; this must be below it
        so its signal is what arrives, and above a normal end."""
        self.assertLess(climb.EXIT_WHILE_STALE_S, 5 * 60)
        self.assertGreaterEqual(climb.EXIT_WHILE_STALE_S, 3 * 60)

    def test_a_written_handoff_is_frozen_however_fresh_the_turn(self):
        """⚠⚠ THE WATCHDOG'S OTHER TRIGGER DOES NOT WAIT FOR THE CLOCK.

        A unit blocker repeated on one turn hands the run over after six
        sightings, and the mod re-raises it every few seconds. Run
        `civvis-20260831T085324Z-cont1` reloaded AutoSave_0119, re-wedged at
        t120 on ENDTURN_BLOCKING_UNITS and was handed to the climb at 09:44:13,
        two minutes after its first turn: the stale test read "exited", the
        game was filed as killed at t120, and two of three resumes went unused.
        The marker the watchdog now writes before signalling is the handoff.
        """
        marker = json.dumps({"tag": "run", "turn": 120,
                             "reason": "repeating unit blocker "
                                       "ENDTURN_BLOCKING_UNITS at t120 "
                                       "(19 sightings)"})
        # Stale for only 60 s — the exact case the clock alone files as exited.
        self.assertEqual(self._run(die_on=2, handoff=marker), "frozen")

    def test_an_unreadable_handoff_still_hands_the_run_over(self):
        """Existence is the signal; the body is for the log. The watchdog only
        ever writes the file on its reload branch, so a torn or odd body must
        not turn a handoff back into a discarded game."""
        self.assertEqual(self._run(die_on=2, handoff="not json"), "frozen")
        self.assertEqual(self._run(die_on=2, handoff="[1, 2]"), "frozen")

    def test_without_a_handoff_the_clock_still_decides(self):
        """An older watchdog writes nothing; the stale-turn rule stays."""
        self.assertEqual(self._run(die_on=2), "exited")
        self.assertEqual(self._run(die_on=6), "frozen")

    def test_the_handoff_is_read_from_the_runs_own_directory(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "a").mkdir()
            (root / "a" / climb.WEDGE_HANDOFF_MARKER).write_text(
                json.dumps({"turn": 88, "reason": "NO GAME PROGRESS"}))
            original = climb.RUN_ROOT
            climb.RUN_ROOT = root
            try:
                self.assertEqual(climb.wedge_handoff("a"),
                                 {"turn": 88, "reason": "NO GAME PROGRESS"})
                self.assertIsNone(climb.wedge_handoff("a-cont1"),
                                  "a continuation is a new run with no handoff")
            finally:
                climb.RUN_ROOT = original


class HistoricalAbandonedGamesAreNotReloaded(unittest.TestCase):
    """⚠ A HISTORICAL ABANDONED GAME MUST STAY ABANDONED.

    Current verification games never make an automatic score retirement, but
    older rows can still have one. A retirement leaves the turn stale while
    the end screens settle, which now reads as "frozen" — so without this
    guard the resume path would reload the very game that was deliberately
    ended.
    """

    def _args(self):
        import argparse
        return argparse.Namespace(max_resumes=2,
                                  resume_min_turn=climb.RESUME_MIN_TURN)

    def test_a_retired_attempt_is_not_resumed(self):
        record = {"last_turn": 150, "retire_requested": True}
        self.assertIsNone(climb.resume_from_autosave(
            record, "frozen", 0, self._args(), 0.0,
            latest=lambda newer_than=None: Path("/saves/AutoSave_0150.Civ6Save")))

    def test_a_wedged_attempt_at_the_same_turn_still_is(self):
        record = {"last_turn": 150}
        self.assertEqual(
            climb.resume_from_autosave(
                record, "frozen", 0, self._args(), 0.0,
                latest=lambda newer_than=None: Path("/s/AutoSave_0150.Civ6Save")),
            Path("/s/AutoSave_0150.Civ6Save"))
class TheKeepersOwnClearerGetsThisBatchsBuildToo(unittest.TestCase):
    """⚠⚠ It never did, and it silently ran yesterday's code for a whole day.

    `ensure_popup_clear` retired only UNOWNED clearers when the interactive
    keeper owned the seat, then returned. On this host the keeper always owns
    it, so `retiring ... inherited clearer` appears ZERO times in the recent
    climb logs and the keeper's child kept whatever code it started with.

    Measured 2026-08-28: the clearer had started at 09:03 and
    `popup_clear.py` was last written at 17:13 — eight hours stale, so #2711's
    three-second capture re-check, written that afternoon precisely to stop the
    popup backstop going blind, was not in effect at all.

    Same defect as #2699 for the wedge watchdog.
    """

    def test_the_owned_clearer_is_retired_as_well_as_the_unowned_ones(self):
        with mock.patch.object(climb, "interactive_popup_keeper_pid",
                               return_value=4242), \
                mock.patch.object(climb, "popup_clearer_children",
                                  return_value={7001}), \
                mock.patch.object(climb, "popup_clearer_pids",
                                  return_value=[7001, 9002]), \
                mock.patch.object(climb, "retire_popup_clearers") as retired:
            climb.ensure_popup_clear()
        retired_sets = [call.args[0] for call in retired.call_args_list]
        self.assertIn([9002], retired_sets, "unowned leftovers must still go")
        self.assertIn([7001], retired_sets,
                      "the keeper's own clearer must be retired so the keeper "
                      "revives it on the current build")

    def test_it_still_starts_no_clearer_of_its_own(self):
        """Exactly one clearer: the keeper's revival, never a second."""
        with mock.patch.object(climb, "interactive_popup_keeper_pid",
                               return_value=4242), \
                mock.patch.object(climb, "popup_clearer_children",
                                  return_value=set()), \
                mock.patch.object(climb, "popup_clearer_pids", return_value=[]), \
                mock.patch.object(climb, "retire_popup_clearers"), \
                mock.patch.object(climb, "_detach") as detached:
            climb.ensure_popup_clear()
        detached.assert_not_called()

    def test_the_retire_happens_before_the_branch_returns(self):
        source = (Path(__file__).resolve().parent
                  / "civ6_civvis_climb.py").read_text(encoding="utf-8")
        branch = source[source.index("keeper_pid = interactive_popup_keeper_pid()"):]
        branch = branch[:branch.index("\n    retire_popup_clearers(popup_clearer_pids()")]
        self.assertIn("the keeper's own clearer so this", branch)
        self.assertLess(branch.index("the keeper's own clearer so this"),
                        branch.index("        return"))


class ARivalsDefeatIsNotOurEnding(unittest.TestCase):
    """⚠⚠⚠ A RIVAL'S ELIMINATION WAS READ AS THE GAME ENDING.

    `outcome_of` treated every `victory` / `defeat` / `gameover` event as the
    game reaching its end. Counting a rival's VICTORY is deliberate — that does
    end the game — but a rival's DEFEAT is an elimination and the others play on.

    Run `civvis-20260830T104408Z` emitted
    `{"kind":"defeat","ours":false,"player":11,"turn":38}` for a seat knocked out
    on turn 38 and then played to turn 88. The row recorded `end_screen_turn =
    38` for a game that ran fifty turns longer, and because
    `resume_from_autosave` refuses a run that already reached an end screen, it
    blocked the reload of the FIRST wedge the watchdog handoff ever gave the
    climb — with `AutoSave_0088.Civ6Save` sitting on disk.
    """

    # ⚠ NOT `_outcome`: unittest stores its own `_Outcome` result recorder on
    # the instance under that name, so it silently shadows the framework and
    # every call fails with "'_Outcome' object is not callable". The same trap
    # is documented above.
    def _row(self, *events):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "run").mkdir()
            (root / "run" / "events.jsonl").write_text(
                "".join(json.dumps(event) + "\n" for event in events))
            original = climb.RUN_ROOT
            climb.RUN_ROOT = root
            try:
                return climb.outcome_of("run")
            finally:
                climb.RUN_ROOT = original

    TURN = {"kind": "turn", "turn": 88, "score": 130}

    def test_a_rival_knocked_out_does_not_end_our_game(self):
        row = self._row(
            {"kind": "defeat", "ours": False, "player": 11, "turn": 38},
            self.TURN)
        self.assertIsNone(row["end_screen_turn"], "the game played on to t88")
        self.assertEqual(row["last_turn"], 88)

    def test_our_own_defeat_still_ends_it(self):
        row = self._row({"kind": "defeat", "ours": True, "turn": 38},
                            self.TURN)
        self.assertEqual(row["end_screen_turn"], 38)

    def test_a_defeat_from_before_the_flag_is_still_ours(self):
        """Only an explicit `ours: false` is excluded — an older event carries
        no opinion, and every existing row already assumes it was ours."""
        row = self._row({"kind": "defeat", "turn": 38}, self.TURN)
        self.assertEqual(row["end_screen_turn"], 38)

    def test_a_rivals_victory_still_ends_it(self):
        """Deliberate, and unchanged: somebody else winning ends the game."""
        row = self._row({"kind": "victory", "ours": False, "turn": 38},
                            self.TURN)
        self.assertEqual(row["end_screen_turn"], 38)


class TheParkedTurnsSaveIsNeverReloaded(unittest.TestCase):
    """⚠⚠ RELOADING THE TURN THAT JUST PARKED REPRODUCES THE PARK.

    `saves` is newest first, so `saves[0]` is the autosave written at the end of
    the parked board — the very state that deadlocked. The numeric suffix is a
    Civ VI save counter, not a game-turn witness. Measured twice:

    - 2026-08-24: "reloading the exact same t181 save twice reproduced the same
      engine-side PLEASE WAIT spin twice" — the observation this rotation exists
      for.
    - 2026-08-30: run `civvis-20260830T131438Z` parked at t44 on
      `ENDTURN_BLOCKING_GIVE_INFLUENCE_TOKEN`; `-cont1` reloaded AutoSave_0044
      and parked AT THE SAME TURN ON THE SAME BLOCKER; `-cont2` reloaded
      AutoSave_0043 and played on to turn 112 with 8 cities.

    The rotation walked one save back per attempt but started one step too late,
    so the first attempt was always spent on the board known to fail — half of a
    two-resume budget. That same game then parked again at t112 with nothing
    left to recover with.
    """

    def _args(self):
        import argparse
        return argparse.Namespace(max_resumes=2,
                                  resume_min_turn=climb.RESUME_MIN_TURN)

    SAVES = [Path("AutoSave_0044.Civ6Save"),
             Path("AutoSave_0043.Civ6Save"),
             Path("AutoSave_0042.Civ6Save")]

    def test_the_first_resume_skips_the_turn_that_parked(self):
        got = climb.resume_from_autosave(
            {"last_turn": 44}, "frozen", 0, self._args(), 0.0,
            recent=lambda newer_than=None: list(self.SAVES))
        self.assertEqual(got, Path("AutoSave_0043.Civ6Save"),
                         "reloading t44 after parking at t44 is a spent resume")

    def test_the_civ6_save_counter_is_not_treated_as_the_game_turn(self):
        """The filename counter and the mirrored game turn are different axes.

        The live t52 game had AutoSave_0066 as its newest file, and a t184
        freeze reloaded AutoSave_0175 through _0177 while each continuation
        still restored t184. The newest mtime-ordered save must be skipped even
        when its numeric suffix does not equal the mirrored turn.
        """
        saves = [Path("AutoSave_0066.Civ6Save"),
                 Path("AutoSave_0065.Civ6Save"),
                 Path("AutoSave_0064.Civ6Save")]
        got = climb.resume_from_autosave(
            {"last_turn": 52}, "frozen", 0, self._args(), 0.0,
            recent=lambda newer_than=None: list(saves))
        self.assertEqual(got, saves[1])

    def test_the_second_resume_reaches_well_past_the_first(self):
        """⚠⚠ ADJACENT BOUNDARIES REPLAY INTO THE SAME DEADLOCK, so the second
        attempt must not sample the board next door to the first.

        Three parks on 2026-08-30: t44 escaped at one back and played on to t112;
        t62 parked again at one back; t136 parked again at one back AND at two
        back. The t136 game spent both attempts on boards one turn apart.
        """
        saves = [Path(f"AutoSave_{n:04d}.Civ6Save") for n in range(44, 36, -1)]
        got = climb.resume_from_autosave(
            {"last_turn": 44}, "frozen", 1, self._args(), 0.0,
            recent=lambda newer_than=None: list(saves))
        self.assertEqual(got, Path("AutoSave_0040.Civ6Save"),
                         "four turns back, not two")

    def test_a_short_autosave_list_takes_the_oldest_it_has(self):
        """The stride is a reach, not a requirement: with only two candidates the
        second attempt takes the older rather than giving up."""
        got = climb.resume_from_autosave(
            {"last_turn": 44}, "frozen", 1, self._args(), 0.0,
            recent=lambda newer_than=None: list(self.SAVES))
        self.assertEqual(got, Path("AutoSave_0042.Civ6Save"))

    def test_an_unparsable_name_is_kept_rather_than_dropped(self):
        """A name this cannot read is still a candidate after the parked one."""
        saves = [Path("AutoSave_0066.Civ6Save"),
                 Path("civvis-resume.Civ6Save"),
                 Path("AutoSave_0043.Civ6Save")]
        got = climb.resume_from_autosave(
            {"last_turn": 44}, "frozen", 0, self._args(), 0.0,
            recent=lambda newer_than=None: list(saves))
        self.assertEqual(got, Path("civvis-resume.Civ6Save"))


class TheThirdResumeSamplesSomewhereNew(unittest.TestCase):
    """⚠ A GAME CAN PARK MORE THAN ONCE, AT DIFFERENT TURNS.

    Run `civvis-20260830T223229Z` parked at t66, was rescued ONE turn back,
    played 27 more turns, and parked again at t93 — a genuinely new deadlock, not
    a replay of the first. Across 2026-08-30, 5 of the 14 runs that used a resume
    (36%) exhausted the budget, so a third attempt earns its place.

    It needs its own stride index: without one it would reload the same board the
    second attempt just failed on, which is the waste #2817 removed.
    """

    def _args(self):
        import argparse
        return argparse.Namespace(max_resumes=3,
                                  resume_min_turn=climb.RESUME_MIN_TURN)

    SAVES = [Path(f"AutoSave_{n:04d}.Civ6Save") for n in range(93, 78, -1)]

    def test_each_attempt_reaches_somewhere_the_last_did_not(self):
        picks = [climb.resume_from_autosave(
                     {"last_turn": 93}, "frozen", i, self._args(), 0.0,
                     recent=lambda newer_than=None: list(self.SAVES))
                 for i in range(3)]
        self.assertEqual(len(set(picks)), 3, f"three distinct boards: {picks}")
        self.assertEqual(picks, [Path("AutoSave_0092.Civ6Save"),
                                 Path("AutoSave_0089.Civ6Save"),
                                 Path("AutoSave_0084.Civ6Save")])

    def test_a_fourth_attempt_is_refused(self):
        """The budget still bounds the loop."""
        self.assertIsNone(climb.resume_from_autosave(
            {"last_turn": 93}, "frozen", 3, self._args(), 0.0,
            recent=lambda newer_than=None: list(self.SAVES)))


class ResumesPastTheThirdKeepWalkingBack(unittest.TestCase):
    """⚠⚠ A DETERMINISTIC PARK SURVIVES STRIDES, AND THE BUDGET IS SIX.

    On 2026-08-31 three of seven parks (t88, t147, t40) replayed into the same
    deadlock from one back AND four back, and were escaped only by the nine-back
    stride. With three stride entries and a six-resume budget (#2861), resumes
    four to six all clamped to the last index and reloaded the very board the
    third attempt had just failed on — the front-of-rotation waste #2817 removed,
    back at the tail. Each later attempt now reaches strictly further back.
    """

    def _args(self, budget=6):
        import argparse
        return argparse.Namespace(max_resumes=budget,
                                  resume_min_turn=climb.RESUME_MIN_TURN)

    # A game that parked at t88 with an autosave for every turn since t40.
    SAVES = [Path(f"AutoSave_{n:04d}.Civ6Save") for n in range(88, 39, -1)]

    def _pick(self, attempt, saves=None):
        return climb.resume_from_autosave(
            {"last_turn": 88}, "frozen", attempt, self._args(), 0.0,
            recent=lambda newer_than=None: list(saves or self.SAVES))

    def test_the_fourth_resume_is_strictly_older_than_the_third(self):
        third, fourth = self._pick(2), self._pick(3)
        self.assertEqual(third, Path("AutoSave_0079.Civ6Save"))
        self.assertLess(climb._autosave_turn(fourth), climb._autosave_turn(third),
                        f"the fourth attempt replayed the third's board: {fourth}")
        self.assertEqual(fourth, Path("AutoSave_0072.Civ6Save"))

    def test_every_attempt_in_the_budget_reaches_a_strictly_older_board(self):
        turns = [climb._autosave_turn(self._pick(i)) for i in range(6)]
        self.assertEqual(turns, [87, 84, 79, 72, 63, 52])
        self.assertEqual(turns, sorted(turns, reverse=True))
        self.assertEqual(len(set(turns)), 6)

    def test_a_stride_past_the_oldest_autosave_clamps_to_the_oldest(self):
        """A short list is still a different board from the one that parked;
        running out of stride must not turn into running out of resumes."""
        short = [Path(f"AutoSave_{n:04d}.Civ6Save") for n in range(88, 76, -1)]
        # Eleven candidates once t88's own save is dropped: indexes 15, 24 and
        # 35 are all past the end and every one takes the oldest, t77.
        for attempt in (3, 4, 5):
            with self.subTest(attempt=attempt):
                self.assertEqual(self._pick(attempt, short),
                                 Path("AutoSave_0077.Civ6Save"))
        # The strides inside the list are untouched by the clamp.
        self.assertEqual(self._pick(2, short), Path("AutoSave_0079.Civ6Save"))

    def test_the_budget_still_ends_the_rotation(self):
        self.assertIsNone(self._pick(6))
        self.assertEqual(len(climb.RESUME_STEPS), 6,
                         "one distinct stride per resume in the default budget")

    def test_new_freeze_turn_restarts_the_stride_without_resetting_the_budget(self):
        """The t88 match reached t112; its fifth resume should test t111, not t86."""
        prior = [{"from_turn": 88, "save": f"AutoSave_{n:04d}.Civ6Save"}
                 for n in (87, 84, 79, 72)]
        saves = [Path(f"AutoSave_{n:04d}.Civ6Save") for n in range(112, 79, -1)]
        used = {row["save"] for row in prior}
        stride = climb.resume_stride_index(prior, 112)
        self.assertEqual(stride, 0)
        self.assertEqual(
            climb.resume_from_autosave(
                {"last_turn": 112}, "frozen", len(prior), self._args(), 0.0,
                recent=lambda newer_than=None: saves, used_saves=used,
                stride_index=stride,
            ),
            Path("AutoSave_0111.Civ6Save"),
        )
        self.assertEqual(climb.resume_stride_index(prior + [{"from_turn": 112}], 112), 1)
        self.assertEqual(climb.resume_stride_index(prior + [{"from_turn": 112}], 113), 1,
                         "one-back from t113 would replay the t112 freeze")
        self.assertIsNone(climb.resume_from_autosave(
            {"last_turn": 112}, "frozen", 6, self._args(), 0.0,
            recent=lambda newer_than=None: saves, stride_index=0,
        ))


class TheOperatorsLaneOutlivesAStaleEnvironment(unittest.TestCase):
    """⚠⚠ `CIVVIS_VICTORY` is read ONCE, by a supervisor that runs for days.

    Measured 2026-08-31: the supervisor still held the environment it inherited
    on Aug 28, so a lane exported into the keeper's login shell pinned every
    game after it and no merge to `main` could move the ladder. The climb is
    spawned per game, so a file read HERE changes the lane without restarting a
    host that must stay Terminal-owned to write inside `Civ6.app`.
    """

    def lane(self, contents, requested="diplomatic"):
        warnings = []
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / ".civvis-victory-lane"
            if contents is not None:
                path.write_text(contents, encoding="utf-8")
            got = climb.operator_victory_lane(
                requested, path=path, warn=warnings.append)
        return got, warnings

    def test_an_absent_file_changes_nothing(self):
        got, warnings = self.lane(None)
        self.assertEqual(got, "diplomatic")
        self.assertEqual(warnings, [])

    def test_a_named_lane_overrides_the_inherited_one(self):
        got, warnings = self.lane("science\n")
        self.assertEqual(got, "science")
        self.assertTrue(any("science" in w for w in warnings),
                        "an override must say so; a silent one is how the "
                        "stale environment went unnoticed for three days")

    def test_agreeing_with_the_flag_is_silent(self):
        got, warnings = self.lane("science\n", requested="science")
        self.assertEqual(got, "science")
        self.assertEqual(warnings, [])

    def test_an_unknown_lane_is_ignored_not_fatal(self):
        # ⚠ The opposite of `~/.civvis-live-force-on`, which refuses the batch.
        # Correct there, wrong here: a typo must not stop an unattended ladder.
        got, warnings = self.lane("sciense\n")
        self.assertEqual(got, "diplomatic")
        self.assertTrue(warnings)

    def test_an_empty_file_is_not_a_lane(self):
        got, warnings = self.lane("   \n")
        self.assertEqual(got, "diplomatic")
        self.assertEqual(warnings, [])

    def test_every_lane_the_launcher_offers_is_accepted(self):
        for lane in climb.VICTORY_LANES:
            got, _ = self.lane(f"{lane}\n")
            self.assertEqual(got, lane)


class TheOperatorsTurnCapOutlivesAStaleEnvironment(unittest.TestCase):
    """The long-lived host must not freeze the score clock at its old value."""

    def cap(self, contents, requested=250):
        warnings = []
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / ".civvis-turn-cap"
            if contents is not None:
                path.write_text(contents, encoding="utf-8")
            got = climb.operator_turn_cap(
                requested, path=path, warn=warnings.append)
        return got, warnings

    def test_an_absent_file_changes_nothing(self):
        got, warnings = self.cap(None)
        self.assertEqual(got, 250)
        self.assertEqual(warnings, [])

    def test_a_positive_cap_overrides_the_inherited_default(self):
        got, warnings = self.cap("650\n")
        self.assertEqual(got, 650)
        self.assertTrue(any("650" in warning for warning in warnings))

    def test_an_agreeing_cap_is_silent(self):
        got, warnings = self.cap("650\n", requested=650)
        self.assertEqual(got, 650)
        self.assertEqual(warnings, [])

    def test_malformed_and_non_positive_values_are_ignored(self):
        for contents in ("six-fifty\n", "0\n", "-1\n"):
            with self.subTest(contents=contents):
                got, warnings = self.cap(contents)
                self.assertEqual(got, 250)
                self.assertTrue(warnings)

    def test_an_override_names_the_speed_limit_it_replaces(self):
        # 650 was set for Online and silently replaced Standard's 500 on 11-03.
        warnings = []
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / ".civvis-turn-cap"
            path.write_text("650\n", encoding="utf-8")
            got = climb.operator_turn_cap(
                500, path=path, warn=warnings.append, speed="GAMESPEED_STANDARD")
        self.assertEqual(got, 650)
        self.assertEqual(len(warnings), 1)
        self.assertIn("overriding 500 (GAMESPEED_STANDARD's own limit)", warnings[0])


class EachSpeedPlaysToItsOwnTurnLimit(unittest.TestCase):
    """`--max-turns` defaulted to 250, Online's limit, whatever the speed."""

    def test_every_speed_without_max_turns(self):
        for speed, turns in (("GAMESPEED_ONLINE", 250), ("GAMESPEED_QUICK", 330),
                             ("GAMESPEED_STANDARD", 500), ("GAMESPEED_EPIC", 750),
                             ("GAMESPEED_MARATHON", 1500)):
            with self.subTest(speed=speed):
                self.assertEqual(climb.game_turn_limit(None, speed), turns)

    def test_an_explicit_max_turns_wins(self):
        self.assertEqual(climb.game_turn_limit(300, "GAMESPEED_STANDARD"), 300)

    def test_a_non_positive_max_turns_is_no_answer(self):
        self.assertEqual(climb.game_turn_limit(0, "GAMESPEED_STANDARD"), 500)

    def test_an_unknown_speed_warns_and_plays_the_default_speed_limit(self):
        warnings = []
        got = climb.game_turn_limit(None, "GAMESPEED_LUDICROUS", warn=warnings.append)
        self.assertEqual(got, 250)
        self.assertEqual(len(warnings), 1)
        self.assertIn("GAMESPEED_LUDICROUS", warnings[0])

    def test_the_parser_leaves_max_turns_to_the_speed(self):
        source = Path(climb.__file__).read_text(encoding="utf-8")
        self.assertIn('ap.add_argument("--max-turns", type=int, default=None)', source)
        self.assertIn("game_turn_limit(args.max_turns, args.speed)", source)


class OperatorSeatTests(unittest.TestCase):
    """The per-game seat keys (operator 2026-10-31: random leader, 6p
    Continents, Lv 7 70% / Lv 8 30%) are read from the policy file."""

    def _args(self):
        return argparse.Namespace(leader="LEADER_PERICLES", difficulty="DIFFICULTY_IMMORTAL",
                                  map="Pangaea.lua", map_size="MAPSIZE_TINY", victory="diplomatic")

    def _seat(self, text, rng=None):
        with tempfile.TemporaryDirectory() as temporary:
            policy = Path(temporary) / "policy"
            policy.write_text(text)
            args, warnings = self._args(), []
            applied = climb.operator_seat(args, path=policy, warn=warnings.append, rng=rng)
            return args, applied, warnings

    def test_the_operator_mix_sets_every_seat_key(self) -> None:
        args, applied, _ = self._seat(
            "CIVVIS_LEADER=LEADER_PERICLES\n"
            "CIVVIS_SEAT_LEADER=random  # Civ VI's Random Leader\n"
            "CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_IMMORTAL:70,DIFFICULTY_DEITY:30\n"
            "CIVVIS_SEAT_MAP=Continents.lua\n"
            "CIVVIS_SEAT_MAP_SIZE=MAPSIZE_SMALL\n")
        self.assertEqual(args.leader, climb.RANDOM_LEADER)
        self.assertIn(args.difficulty, ("DIFFICULTY_IMMORTAL", "DIFFICULTY_DEITY"))
        self.assertEqual((args.map, args.map_size), ("Continents.lua", "MAPSIZE_SMALL"))
        self.assertEqual(set(applied), {"leader", "difficulty", "map", "map_size"})
        # The random leader survives the default, so `--leader random` reaches civ6_play.
        self.assertEqual(climb.resolve_live_leader(args.leader), climb.RANDOM_LEADER)

    def test_the_difficulty_mix_follows_its_weights(self) -> None:
        import random
        rng = random.Random(7)
        rolls = collections.Counter(
            self._seat("CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_IMMORTAL:70,DIFFICULTY_DEITY:30\n",
                       rng=rng)[0].difficulty for _ in range(2000))
        self.assertEqual(set(rolls), {"DIFFICULTY_IMMORTAL", "DIFFICULTY_DEITY"})
        self.assertAlmostEqual(rolls["DIFFICULTY_DEITY"] / 2000, 0.30, delta=0.04)

    def test_shuffled_blocks_defer_the_draw_to_the_owned_game_launch(self) -> None:
        args, applied, _ = self._seat(
            "CIVVIS_SEAT_DIFFICULTY_SCHEDULE=blocks\n"
            "CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_PRINCE:2,DIFFICULTY_DEITY:8\n")
        self.assertEqual(applied, {"difficulty_schedule": "blocks"})
        self.assertEqual(args.difficulty_block_weights,
                         (("DIFFICULTY_DEITY", 4), ("DIFFICULTY_PRINCE", 1)))
        self.assertEqual(args.difficulty, self._args().difficulty)

    def test_shuffled_blocks_do_not_silently_fall_back_to_independent_draws(self) -> None:
        for mix in ("", "DIFFICULTY_PRINCE:0.1,DIFFICULTY_DEITY:0.9", "DIFFICULTY_DEITY:nan"):
            with self.subTest(mix=mix), self.assertRaises(ValueError):
                self._seat(f"CIVVIS_SEAT_DIFFICULTY_SCHEDULE=blocks\n"
                           f"CIVVIS_SEAT_DIFFICULTY_MIX={mix}\n")

    def test_block_only_deity_leaders_keep_the_rest_of_the_seat(self) -> None:
        base = ("CIVVIS_SEAT_DIFFICULTY_SCHEDULE=blocks\n"
                "CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_PRINCE:1,DIFFICULTY_DEITY:4\n")
        leaders = "CIVVIS_SEAT_DEITY_LEADERS=LEADER_SHAKA, LEADER_TOMYRIS\n"
        args, applied, _ = self._seat(base + leaders)
        self.assertEqual(applied["deity_leaders"], ("LEADER_SHAKA", "LEADER_TOMYRIS"))
        self.assertEqual(args.leader, self._args().leader)
        args.load_save, args.max_turns, args.speed = None, 250, "GAMESPEED_ONLINE"
        with tempfile.TemporaryDirectory() as temporary:
            schedule = climb.difficulty_blocks_for(args, Path(temporary), "civvis-t9-", [])
            self.assertEqual(schedule.seat["leader"], self._args().leader)
            self.assertEqual(schedule.deity_leaders, args.deity_leaders)
        args, _, _ = self._seat(leaders)
        self.assertFalse(hasattr(args, "deity_leaders"))

    def test_block_leaders_keep_the_profile_and_accept_a_deity_override(self) -> None:
        shared = "CIVVIS_SEAT_BLOCK_LEADERS=LEADER_ALEXANDER, LEADER_AMBIORIX\n"
        base = ("CIVVIS_SEAT_DIFFICULTY_SCHEDULE=blocks\n"
                "CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_PRINCE:1,DIFFICULTY_DEITY:4\n"
                "CIVVIS_SEAT_DEITY_LEADERS=LEADER_SHAKA,LEADER_TOMYRIS\n")
        args, applied, _ = self._seat(base + shared)
        self.assertEqual(applied["block_leaders"], ("LEADER_ALEXANDER", "LEADER_AMBIORIX"))
        self.assertEqual(applied["deity_leaders"], ("LEADER_SHAKA", "LEADER_TOMYRIS"))
        self.assertEqual(args.leader, self._args().leader)
        args.load_save, args.max_turns, args.speed = None, 250, "GAMESPEED_ONLINE"
        with tempfile.TemporaryDirectory() as temporary:
            schedule = climb.difficulty_blocks_for(args, Path(temporary), "civvis-t9-", [])
            self.assertEqual(schedule.seat["leader"], self._args().leader)
            self.assertEqual(schedule.block_leaders, args.block_leaders)
            self.assertEqual(schedule.deity_leaders, args.deity_leaders)
        args, applied, warns = self._seat(base + "CIVVIS_SEAT_BLOCK_LEADERS=LEADER_ALEXANDER,random\n")
        self.assertNotIn("block_leaders", applied)
        self.assertIn("deity_leaders", applied)
        self.assertTrue(any("CIVVIS_SEAT_BLOCK_LEADERS" in warning for warning in warns))
        args, _, _ = self._seat(shared)
        self.assertFalse(hasattr(args, "block_leaders"))

    def test_malformed_deity_rosters_leave_the_active_block_intact(self) -> None:
        for roster in ("LEADER_SHAKA, LEADER_SHAKA", "LEADER_NOT_A_REAL_PLAYER",
                       "LEADER_SHAKA,", "random"):
            with self.subTest(roster=roster):
                args, applied, messages = self._seat(
                    "CIVVIS_SEAT_DIFFICULTY_SCHEDULE=blocks\n"
                    "CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_DEITY:1\n"
                    f"CIVVIS_SEAT_DEITY_LEADERS={roster}\n")
                self.assertFalse(hasattr(args, "deity_leaders"))
                self.assertEqual(applied, {"difficulty_schedule": "blocks"})
                self.assertTrue(any("distinct playable" in m for m in messages))

    def test_balanced_duel_requires_the_native_tournament_profile(self) -> None:
        args, _, _ = self._seat(
            "CIVVIS_SEAT_DIFFICULTY_SCHEDULE=blocks\n"
            "CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_PRINCE:1,DIFFICULTY_DEITY:4\n"
            "CIVVIS_SEAT_MAP=Pangaea.lua\nCIVVIS_SEAT_MAP_SIZE=MAPSIZE_DUEL\n"
            "CIVVIS_SEAT_LEADER=LEADER_SIMON_BOLIVAR\n")
        args.load_save = None
        args.max_turns = 250
        args.speed = "GAMESPEED_ONLINE"
        with tempfile.TemporaryDirectory() as temporary:
            schedule = climb.difficulty_blocks_for(args, Path(temporary), "civvis-t9-", [
                "VICTORY_TECHNOLOGY", "VICTORY_CULTURE", "VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"])
            self.assertEqual(schedule.seat, {
                "map": "Pangaea.lua", "size": "MAPSIZE_DUEL", "players": 2,
                "speed": "GAMESPEED_ONLINE", "max_turns": 250, "ruleset": "RULESET_EXPANSION_2",
                "leader": "LEADER_SIMON_BOLIVAR",
                "victories": {"conquest": True, "score": True, "technology": False,
                              "culture": False, "religious": False, "diplomatic": False},
            })
            args.load_save = "/saved-board.Civ6Save"
            self.assertIsNone(climb.difficulty_blocks_for(args, Path(temporary), "civvis-t9-", []))

    def test_three_majors_on_a_duel_map_reach_the_schedule_and_the_command(self) -> None:
        """Operator 2026-12-03: "start playing 3 civ battles on duel maps"."""
        args, applied, _ = self._seat(
            "CIVVIS_SEAT_DIFFICULTY_SCHEDULE=blocks\n"
            "CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_DEITY:1\n"
            "CIVVIS_SEAT_MAP=Pangaea.lua\nCIVVIS_SEAT_MAP_SIZE=MAPSIZE_DUEL\n"
            "CIVVIS_SEAT_PLAYERS=3\n")
        self.assertEqual((args.players, applied["players"]), (3, 3))
        args.load_save = None
        args.max_turns = 250
        args.speed = "GAMESPEED_ONLINE"
        with tempfile.TemporaryDirectory() as temporary:
            schedule = climb.difficulty_blocks_for(args, Path(temporary), "civvis-t10-", [])
            self.assertEqual(schedule.seat["players"], 3)

    def test_a_bad_player_count_keeps_the_size_default(self) -> None:
        for raw in ("1", "21", "three"):
            with self.subTest(raw=raw):
                args, applied, warnings = self._seat(f"CIVVIS_SEAT_PLAYERS={raw}\n")
                self.assertNotIn("players", applied)
                self.assertIsNone(getattr(args, "players", None))
                self.assertEqual(len(warnings), 1)

    def test_the_victory_mix_rolls_only_the_named_lanes(self) -> None:
        import random
        rng = random.Random(3)
        mix = "CIVVIS_SEAT_VICTORY_MIX=culture:1,science:1,religious:1,domination:1\n"
        rolls = collections.Counter(self._seat(mix, rng=rng)[0].victory for _ in range(800))
        self.assertEqual(set(rolls), {"culture", "science", "religious", "domination"})
        self.assertTrue(all(150 <= n <= 250 for n in rolls.values()), rolls)

    def test_a_bad_victory_mix_keeps_the_lane(self) -> None:
        args, applied, warnings = self._seat("CIVVIS_SEAT_VICTORY_MIX=diplomacy:1,science\n")
        self.assertEqual((args.victory, applied, len(warnings)), ("diplomatic", {}, 1))

    def test_a_single_difficulty_pins_it(self) -> None:
        args, _, _ = self._seat("CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_DEITY\n")
        self.assertEqual(args.difficulty, "DIFFICULTY_DEITY")

    def test_malformed_values_are_ignored_with_a_warning(self) -> None:
        args, applied, warnings = self._seat(
            "CIVVIS_SEAT_LEADER=pericles\n"
            "CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_GODLIKE:100\n"
            "CIVVIS_SEAT_MAP=Atlantis.lua\n"
            "CIVVIS_SEAT_MAP_SIZE=MAPSIZE_ENORMOUS\n")
        self.assertEqual(vars(args), vars(self._args()))
        self.assertEqual(applied, {})
        self.assertEqual(len(warnings), 4)

    def test_absent_keys_and_a_missing_file_change_nothing(self) -> None:
        args, applied, warnings = self._seat("CIVVIS_LEADER=LEADER_GORGO\n")
        self.assertEqual((vars(args), applied, warnings), (vars(self._args()), {}, []))
        args = self._args()
        self.assertEqual(climb.operator_seat(args, path=Path("/nonexistent/policy")), {})
        self.assertEqual(vars(args), vars(self._args()))


class RunTagPrefixTest(unittest.TestCase):
    """A tournament played in single player tags its games into its own range."""

    def prefix(self, value):
        return climb.run_tag_prefix(read=lambda key: value if key == "CIVVIS_TAG_PREFIX" else None)

    def test_unset_is_the_plain_prefix(self) -> None:
        self.assertEqual(self.prefix(None), "civvis-")
        self.assertEqual(self.prefix("  "), "civvis-")

    def test_a_tournament_prefix_is_taken(self) -> None:
        self.assertEqual(self.prefix("civvis-t6-"), "civvis-t6-")
        self.assertEqual(self.prefix("civvis-"), "civvis-")

    def test_anything_else_falls_back(self) -> None:
        for bad in ("civvis-t6", "t6-", "civvis-t6-x-", "../civvis-t6-", "civvis-T6-"):
            with mock.patch("builtins.print"):
                self.assertEqual(self.prefix(bad), "civvis-", bad)

    def test_a_tournament_tag_sorts_into_its_range(self) -> None:
        tag = self.prefix("civvis-t6-") + "20261122T020000Z"
        self.assertTrue("civvis-t6-20261121T204000Z" < tag < "civvis-t7-")
        self.assertFalse("civvis-20261120T045254Z" < tag < "civvis-t")


class FiraxisSelfPlayOnceTests(_Harness, unittest.TestCase):
    """`~/.civvis-firaxis-self-play-once`: the next game is one Firaxis
    self-play game, once, and the attempt after it is an ordinary one."""

    def setUp(self):
        super().setUp()
        for name in ("ensure_mirror", "ensure_popup_clear", "retire_stale_wedge_watchdog"):
            patcher = mock.patch.object(climb, name)
            patcher.start()
            self.addCleanup(patcher.stop)
        for target, name, value in ((climb, "installed_run_tag", None),
                                    (climb.env, "game_pids", [])):
            patcher = mock.patch.object(target, name, return_value=value)
            patcher.start()
            self.addCleanup(patcher.stop)
        # The rig moved every home path under its own root, this one included.
        self.marker = climb.FIRAXIS_SELF_PLAY_ONCE
        self.assertNotEqual(self.marker.resolve(),
                            (Path.home() / ".civvis-firaxis-self-play-once").resolve())
        self.marker.parent.mkdir(parents=True, exist_ok=True)
        # Every game launched, and whether the marker was still there as it was.
        self.launched = []
        test = self

        class Launched(FakeProc):
            def __init__(self, command, *args, **kwargs):
                test.launched.append((list(command), test.marker.exists()))

        climb.subprocess.Popen = Launched

    @staticmethod
    def _value(command, flag):
        return command[command.index(flag) + 1]

    def test_the_next_game_is_one_self_play_game_and_then_the_attempt(self):
        self.marker.touch()
        code, rows = self.climb_with([{"last_turn": 190, "last_score": 267}], attempts=1,
                                     argv_extra=["--no-build", "--difficulty",
                                                 "DIFFICULTY_KING"])
        self.assertEqual(code, 1, "the batch's own attempt was played, and lost")
        self.assertEqual(len(self.launched), 2)
        (first, marker_at_first), (second, _) = self.launched
        # The self-play game first, with the marker already gone.
        self.assertIn("--firaxis-self-play", first)
        self.assertFalse(marker_at_first, "consumed before the launch")
        self.assertTrue(self._value(first, "--tag").startswith("firaxis-selfplay-"))
        self.assertEqual(self._value(first, "--difficulty"), "DIFFICULTY_DEITY")
        self.assertNotIn("--civvis-decides", first)
        # Then the ordinary attempt, at the level the batch was asked for.
        self.assertNotIn("--firaxis-self-play", second)
        self.assertIn("--civvis-decides", second)
        self.assertTrue(self._value(second, "--tag").startswith("civvis-"))
        self.assertEqual(self._value(second, "--difficulty"), "DIFFICULTY_KING")
        self.assertFalse(self.marker.exists())
        # It spent no attempt and wrote no ladder row of its own.
        self.assertEqual([row["attempt"] for row in rows], [1])
        # Its log is beside the attempt's, under its own name; nothing of it
        # is among the lane's runs.
        tag = self._value(first, "--tag")
        self.assertTrue((self.logs / f"{tag}-play.log").is_file())
        self.assertEqual([path.name for path in self.runs.iterdir()
                          if path.name.startswith("firaxis")], [])

    def test_it_happens_once_in_a_batch_of_several(self):
        self.marker.touch()
        self.climb_with([{"last_turn": 190}, {"last_turn": 200}], attempts=2,
                        argv_extra=["--no-build"])
        kinds = ["self-play" if "--firaxis-self-play" in command else "attempt"
                 for command, _ in self.launched]
        self.assertEqual(kinds, ["self-play", "attempt", "attempt"])

    def test_without_the_marker_the_batch_is_what_it_was(self):
        code, rows = self.climb_with([{"last_turn": 190}], attempts=1,
                                     argv_extra=["--no-build"])
        self.assertEqual(len(self.launched), 1)
        self.assertNotIn("--firaxis-self-play", self.launched[0][0])
        self.assertEqual([row["attempt"] for row in rows], [1])

    def test_a_marker_that_cannot_be_removed_starts_no_self_play_game(self):
        # A folder with something in it stands for a file this user may not
        # remove: left alone it would ask for a game at every cycle.
        self.marker.mkdir()
        (self.marker / "kept").touch()
        code, rows = self.climb_with([{"last_turn": 190}], attempts=1,
                                     argv_extra=["--no-build"])
        self.assertEqual(len(self.launched), 1)
        self.assertNotIn("--firaxis-self-play", self.launched[0][0])
        self.assertTrue(self.marker.exists())
        self.assertEqual([row["attempt"] for row in rows], [1])

    def test_a_blocked_start_leaves_the_marker_for_the_next_cycle(self):
        self.marker.touch()
        self.steam = False
        code, rows = self.climb_with([], attempts=1, argv_extra=["--no-build"])
        self.assertEqual(code, 3)
        self.assertEqual(self.launched, [])
        self.assertTrue(self.marker.exists(), "nothing was launched, so nothing was asked")

    def test_a_seat_that_is_not_ready_plays_its_attempt_and_keeps_the_marker(self):
        # A popup clearer from before this arm would click the game's setup.
        self.marker.touch()
        with mock.patch.object(climb, "firaxis_self_play_blocked",
                               return_value="the popup clearer does not stand down yet"):
            code, rows = self.climb_with([{"last_turn": 190}], attempts=1,
                                         argv_extra=["--no-build"])
        self.assertEqual(len(self.launched), 1)
        self.assertNotIn("--firaxis-self-play", self.launched[0][0])
        self.assertTrue(self.marker.exists(), "asked again at the next cycle")
        self.assertEqual([row["attempt"] for row in rows], [1])

    def test_the_view_the_marker_asks_for_reaches_the_game(self):
        self.marker.write_text("observe-none\n")
        self.climb_with([{"last_turn": 190}], attempts=1, argv_extra=["--no-build"])
        self.assertEqual(self._value(self.launched[0][0], "--firaxis-self-play-observe"),
                         "none")


class ReservedSelfPlayHoldClimbTest(unittest.TestCase):
    """`civ6_civvis_climb.py` respects a reserved self-play benchmark hour strictly
    between games without burning `blocked_streak` or failing the batch."""

    def test_wait_returns_zero_when_absent_or_expired_and_waits_until_clear(self):
        import io
        from contextlib import redirect_stdout
        import self_play_hold

        with tempfile.TemporaryDirectory() as tmp:
            hold = Path(tmp) / "reserved.json"
            self.assertEqual(
                climb.wait_for_reserved_self_play_hold(hold, poll_s=0.1, sleep=lambda _s: None),
                0,
            )

            # Expired hold fails open immediately.
            self_play_hold.acquire_hold(hold, ttl_seconds=1.0, pid=os.getpid(), now=100.0)
            self.assertEqual(
                climb.wait_for_reserved_self_play_hold(hold, poll_s=0.1, sleep=lambda _s: None),
                0,
            )

            # Live hold waits until released without raising or touching Civ VI.
            self_play_hold.acquire_hold(hold, ttl_seconds=600.0, pid=os.getpid())
            sleeps = []

            def fake_sleep(seconds: float) -> None:
                sleeps.append(seconds)
                if len(sleeps) >= 3:
                    self_play_hold.release_hold(hold)

            with redirect_stdout(io.StringIO()) as out:
                waited = climb.wait_for_reserved_self_play_hold(hold, poll_s=12.0, sleep=fake_sleep)
            self.assertEqual(waited, 3)
            self.assertEqual(sleeps, [12.0, 12.0, 12.0])
            self.assertIn("waiting between games while reserved benchmark hour holds the lane", out.getvalue())

    def test_retire_poll_interval_is_tightened(self):
        self.assertLessEqual(climb.RETIRE_POLL_SECONDS, 0.1)
