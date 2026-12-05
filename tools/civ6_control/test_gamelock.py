"""Tests for the game lock's foreign-run check.

The case that matters is the WEDGE: a harness that dies without teardown leaves
its run tag written into the installed mod, and every later launch is "foreign"
to a process that no longer exists. Civilization VI stays up, so the guard never
expires on its own.

Run: python3 -m unittest tools/civ6_control/test_gamelock.py
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from civ6_control import gamelock  # noqa: E402


class TagHasLiveOwner(unittest.TestCase):
    def setUp(self) -> None:
        self._real = gamelock._processes
        self.addCleanup(lambda: setattr(gamelock, "_processes", self._real))

    def fake(self, rows: list[tuple[int, str]]) -> None:
        gamelock._processes = lambda: rows

    def test_a_driving_harness_counts_as_an_owner(self) -> None:
        self.fake([(4242, "python3 -u tools/civ6_play.py --tag run-A --export-state")])
        self.assertTrue(gamelock._tag_has_live_owner("run-A"))

    def test_the_brain_also_counts(self) -> None:
        self.fake([(4243, "python3 tools/civ6_brain.py --run-dir /runs/run-A")])
        self.assertTrue(gamelock._tag_has_live_owner("run-A"))

    def test_a_tag_with_nothing_behind_it_is_not_owned(self) -> None:
        """The wedge. This is the whole point of the change."""
        self.fake([(1, "/sbin/launchd"), (99, "python3 tools/civ6_play.py --tag run-B")])
        self.assertFalse(gamelock._tag_has_live_owner("run-A"))

    def test_the_tag_alone_is_not_an_owner(self) -> None:
        """A tail, an editor, or a grep carrying the tag holds no game."""
        self.fake([
            (500, "tail -f /Users/x/civvis-civ6-runs/control/run-A-play.log"),
            (501, "grep -r run-A /Users/x/civvis-civ6-runs"),
        ])
        self.assertFalse(gamelock._tag_has_live_owner("run-A"))

    def test_this_process_never_counts_as_the_owner(self) -> None:
        """The self-match trap: a caller carrying the tag must not find itself."""
        self.fake([(os.getpid(), "python3 tools/civ6_play.py --tag run-A")])
        self.assertFalse(gamelock._tag_has_live_owner("run-A"))

    def test_the_parent_never_counts_either(self) -> None:
        self.fake([(os.getppid(), "python3 tools/civ6_civvis_climb.py --tag run-A")])
        self.assertFalse(gamelock._tag_has_live_owner("run-A"))

    def test_an_unreadable_process_table_fails_closed(self) -> None:
        """Cannot prove it is dead -> must not hand out the game."""
        self.fake([])
        self.assertTrue(gamelock._tag_has_live_owner("run-A"))


class ForeignRun(unittest.TestCase):
    """`foreign_run` end to end, with the installation stubbed out."""

    def setUp(self) -> None:
        import civ6_env as env

        self._pids, self._assets = env.game_pids, env.assets_dir
        self._mods = env.scanned_user_mods_dir
        self._procs = gamelock._processes
        self.addCleanup(lambda: setattr(env, "game_pids", self._pids))
        self.addCleanup(lambda: setattr(env, "assets_dir", self._assets))
        self.addCleanup(lambda: setattr(env, "scanned_user_mods_dir", self._mods))
        env.scanned_user_mods_dir = lambda: None  # never this machine's own folder
        self.addCleanup(lambda: setattr(gamelock, "_processes", self._procs))
        self.env = env
        self.scratch = TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.root = Path(self.scratch.name)
        self.hotseat = self.root / "hotseat"
        self.hotseat.mkdir()
        settings = patch.dict(os.environ, {"CIVVIS_HOTSEAT_RUNS": str(self.hotseat)})
        settings.start()
        self.addCleanup(settings.stop)

    def install(self, tmp: Path, tag: str | None, **settings) -> None:
        cfg = tmp / "DLC" / "CivvisControl"
        cfg.mkdir(parents=True, exist_ok=True)
        (cfg / "config.json").write_text(json.dumps({"RunTag": tag, **settings}))
        self.env.assets_dir = lambda *a, **k: tmp

    def test_a_dead_tag_does_not_block_a_new_run(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as td:
            self.install(Path(td), "civvis-DEAD")
            self.env.game_pids = lambda: [1234]          # the game is up
            gamelock._processes = lambda: [(1, "/sbin/launchd")]
            self.assertIsNone(gamelock.foreign_run("civvis-NEW"))

    def test_a_live_foreign_run_still_blocks(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as td:
            self.install(Path(td), "civvis-LIVE")
            self.env.game_pids = lambda: [1234]
            gamelock._processes = lambda: [
                (777, "python3 tools/civ6_play.py --tag civvis-LIVE"),
            ]
            answer = gamelock.foreign_run("civvis-NEW")
            self.assertIsNotNone(answer)
            self.assertIn("civvis-LIVE", answer)

    def test_our_own_tag_is_never_foreign(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as td:
            self.install(Path(td), "civvis-MINE")
            self.env.game_pids = lambda: [1234]
            gamelock._processes = lambda: [
                (777, "python3 tools/civ6_play.py --tag civvis-MINE"),
            ]
            self.assertIsNone(gamelock.foreign_run("civvis-MINE"))

    def test_no_game_running_is_never_foreign(self) -> None:
        import tempfile

        with tempfile.TemporaryDirectory() as td:
            self.install(Path(td), "civvis-DEAD")
            self.env.game_pids = lambda: []
            self.assertIsNone(gamelock.foreign_run("civvis-NEW"))

    def test_hotseat_setup_blocks_verification_before_the_native_child_exists(self) -> None:
        self.install(self.root, "handicap-holy-smoke", Hotseat=True)
        self.env.game_pids = lambda: []
        gamelock._processes = lambda: [
            (237, "/usr/bin/python3 tools/civ6_hotseat.py --tag handicap-holy-smoke"),
        ]
        lock = self.root / "lock"
        with patch.object(gamelock, "LOCK", lock), patch.object(
                gamelock, "OPERATOR_HALT", self.root / "halt"):
            self.assertFalse(gamelock.acquire("civvis-t9-NEW"))
            self.assertFalse(lock.exists(), "a refused launch must not create a lock")
            self.assertIn("Hot Seat setup", gamelock.verification_owner() or "")

    def test_gui_setup_may_write_its_tag_after_process_start(self) -> None:
        self.install(self.root, "hotseat-PERSON", Hotseat=True)
        self.env.game_pids = lambda: []
        gamelock._processes = lambda: [
            (237, '"/Applications/CIVVIS Hot Seat.app/Contents/MacOS/civvis-hotseat" --manual-lobby'),
        ]
        (self.hotseat / "current.json").write_text(json.dumps({"tag": "hotseat-PERSON", "pid": 237}))
        self.assertIn("hotseat-PERSON", gamelock.foreign_run("civvis-t9-NEW") or "")

    def test_an_open_hotseat_is_protected_after_the_player_stops_its_workers(self) -> None:
        self.install(self.root, "hotseat-PERSON", Hotseat=True)
        self.env.game_pids = lambda: [1234]
        gamelock._processes = lambda: [(1, "/sbin/launchd")]
        self.assertIn("Hot Seat game is open", gamelock.foreign_run("civvis-t9-NEW") or "")
        self.assertIsNone(gamelock.foreign_run("hotseat-PERSON"), "allow the same Hot Seat to reattach")

    def test_a_persons_game_installed_in_the_user_mods_folder_is_seen(self) -> None:
        """On a Mac the hot seat's mod is outside the app (`install.install_dir`):
        the installation is asked there too, or an unattended run would start
        over a person's open game."""
        mods = self.root / "Documents" / "Mods"
        (mods / "CivvisControl").mkdir(parents=True)
        (mods / "CivvisControl" / "config.json").write_text(
            json.dumps({"RunTag": "hotseat-PERSON", "Hotseat": True}))
        self.env.assets_dir = lambda *a, **k: self.root  # no DLC copy at all
        self.env.scanned_user_mods_dir = lambda: mods
        self.env.game_pids = lambda: [1234]
        gamelock._processes = lambda: [(1, "/sbin/launchd")]
        self.assertIn("Hot Seat game is open", gamelock.foreign_run("civvis-t9-NEW") or "")
        self.assertIsNone(gamelock.foreign_run("hotseat-PERSON"))
        self.env.scanned_user_mods_dir = lambda: None
        self.assertIsNone(gamelock.foreign_run("civvis-t9-NEW"), "a host with no such folder")

    def test_a_closed_hotseat_with_a_stale_config_and_a_different_run_is_not_busy(self) -> None:
        self.install(self.root, "hotseat-A", Hotseat=True)
        self.env.game_pids = lambda: []
        gamelock._processes = lambda: [
            (237, "/usr/bin/python3 tools/civ6_hotseat.py --tag=hotseat-AB"),
            (238, "tail tools/civ6_hotseat.py --tag hotseat-A"),
        ]
        self.assertIsNone(gamelock.foreign_run("civvis-t9-NEW"))

    def test_verification_owner_reports_a_live_shared_holder_without_touching_it(self) -> None:
        lock = self.root / "lock"
        lock.mkdir()
        holder = lock / "holder.json"
        content = json.dumps({"pid": os.getpid(), "tag": "hotseat-PERSON"})
        holder.write_text(content)
        with patch.object(gamelock, "LOCK", lock), patch.object(gamelock, "foreign_run") as fallback:
            self.assertIn("hotseat-PERSON", gamelock.verification_owner() or "")
            fallback.assert_not_called()
        self.assertEqual(holder.read_text(), content)

    def test_a_dead_holder_is_reclaimed_by_the_next_acquirer(self) -> None:
        self.install(self.root, "hotseat-ENDED", Hotseat=True)
        self.env.game_pids = lambda: []
        gamelock._processes = lambda: [(1, "/sbin/launchd")]
        lock = self.root / "lock"
        lock.mkdir()
        holder = lock / "holder.json"
        stale = json.dumps({"pid": 1999, "tag": "hotseat-ENDED"})
        holder.write_text(stale)
        with patch.object(gamelock, "LOCK", lock), patch.object(gamelock, "_alive", return_value=False), patch.object(
                gamelock, "OPERATOR_HALT", self.root / "halt"):
            self.assertIsNone(gamelock.verification_owner())
            self.assertEqual(holder.read_text(), stale)
            self.assertTrue(gamelock.acquire("civvis-t9-NEW"))
            self.assertEqual(json.loads(holder.read_text())["tag"], "civvis-t9-NEW")


class ExplicitOperatorHalt(unittest.TestCase):
    """A halt must survive the process that asked for it.

    The old live-lock-only design lost a halt as soon as its helper process was
    reaped, allowing an interactive host to race straight into another game.
    """

    def setUp(self) -> None:
        self.tmp = TemporaryDirectory()
        root = Path(self.tmp.name)
        self._lock = gamelock.LOCK
        self._halt = gamelock.OPERATOR_HALT
        self._foreign = gamelock.foreign_run
        gamelock.LOCK = root / "game.lock"
        gamelock.OPERATOR_HALT = root / "operator-halt.json"
        gamelock.foreign_run = lambda tag: None
        self.addCleanup(self._restore)

    def _restore(self) -> None:
        gamelock.release(force=True)
        gamelock.LOCK = self._lock
        gamelock.OPERATOR_HALT = self._halt
        gamelock.foreign_run = self._foreign
        self.tmp.cleanup()

    def test_halt_blocks_acquisition_and_names_the_operator_reason(self) -> None:
        gamelock.request_operator_halt("close the game windows")

        self.assertFalse(gamelock.acquire("civvis-new"))
        description = gamelock.standing_hold()
        self.assertIsNotNone(description)
        self.assertIn("explicitly halted", description)
        self.assertIn("close the game windows", description)

    def test_resume_is_explicit_and_reopens_the_lock(self) -> None:
        gamelock.request_operator_halt()
        self.assertFalse(gamelock.acquire("civvis-new"))

        self.assertTrue(gamelock.clear_operator_halt())
        self.assertTrue(gamelock.acquire("civvis-new"))

    def test_a_malformed_marker_fails_closed(self) -> None:
        gamelock.OPERATOR_HALT.write_text("not json\n")

        self.assertFalse(gamelock.acquire("civvis-new"))
        description = gamelock.standing_hold()
        self.assertIsNotNone(description)
        self.assertIn("unreadable explicit operator halt marker", description)

    def test_halt_status_answers_only_the_explicit_marker(self) -> None:
        """A live holder that drives no run is a standing hold, not a halt.

        `--hold-status` deliberately reports both; `--halt-status` is what a
        process that will STOP something must ask, because the standing half is
        the few-second window between attempts (see the interactive host).
        """
        env = {**os.environ,
               "CIVVIS_OPERATOR_HALT_FILE": str(gamelock.OPERATOR_HALT),
               "CIVVIS_GAME_LOCK_DIR": str(gamelock.LOCK)}
        cli = [sys.executable, str(Path(gamelock.__file__))]
        # Nothing halted, nothing held: both answer no.
        self.assertEqual(
            subprocess.run(cli + ["--halt-status"], env=env,
                           capture_output=True, text=True, timeout=5).returncode, 1)
        # A live holder under a tag nobody drives: standing hold yes, halt no.
        self.assertTrue(gamelock.acquire("civvis-test-orphan-tag"))
        try:
            standing = subprocess.run(cli + ["--hold-status"], env=env,
                                      capture_output=True, text=True, timeout=5)
            self.assertEqual(standing.returncode, 0, standing.stderr)
            self.assertIn("no harness is driving", standing.stdout)
            halt = subprocess.run(cli + ["--halt-status"], env=env,
                                  capture_output=True, text=True, timeout=5)
            self.assertEqual(halt.returncode, 1,
                             f"a standing hold is not an operator halt: {halt.stdout}")
        finally:
            gamelock.release()
        # The explicit marker: both answer yes.
        gamelock.request_operator_halt("maintenance")
        halt = subprocess.run(cli + ["--halt-status"], env=env,
                              capture_output=True, text=True, timeout=5)
        self.assertEqual(halt.returncode, 0, halt.stderr)
        self.assertIn("explicitly halted", halt.stdout)

    def test_hold_status_cli_has_a_machine_readable_exit_code(self) -> None:
        gamelock.request_operator_halt("maintenance")
        result = subprocess.run(
            [sys.executable, str(Path(gamelock.__file__)), "--hold-status"],
            env={**os.environ,
                 "CIVVIS_OPERATOR_HALT_FILE": str(gamelock.OPERATOR_HALT)},
            capture_output=True, text=True, timeout=5,
        )

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("explicitly halted", result.stdout)


class VerificationIntent(unittest.TestCase):
    """Only the exact running marker authorizes unattended verification."""

    def setUp(self) -> None:
        self.tmp = TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.intent = self.root / "operator-intent"
        self.lock = self.root / "game.lock"
        self._real_lock = gamelock.LOCK
        self._real = gamelock.OPERATOR_INTENT
        self._real_halt = gamelock.OPERATOR_HALT
        self._real_foreign = gamelock.foreign_run
        # This class owns its intent fixture, so it must own its lock fixture
        # too.  The real lock is legitimately held while the owner-controlled
        # verification game runs; consulting it here makes this unit test
        # fail merely because the host is doing the work it is testing.
        gamelock.LOCK = self.lock
        gamelock.OPERATOR_INTENT = self.intent
        gamelock.OPERATOR_HALT = self.root / "operator-halt.json"
        gamelock.foreign_run = lambda tag: None
        self.addCleanup(self.cleanup)

    def cleanup(self) -> None:
        gamelock.LOCK = self._real_lock
        gamelock.OPERATOR_INTENT = self._real
        gamelock.OPERATOR_HALT = self._real_halt
        gamelock.foreign_run = self._real_foreign
        self.tmp.cleanup()

    def test_running_is_authorized(self) -> None:
        self.intent.write_text("running\n")
        self.assertEqual(gamelock.verification_intent(), "running")
        self.assertIsNone(gamelock.verification_intent_description())

    def test_stopped_and_missing_are_not_authorized(self) -> None:
        self.intent.write_text("stopped\n")
        self.assertIn("stopped", gamelock.verification_intent_description())
        self.intent.unlink()
        self.assertIn("missing or unreadable",
                      gamelock.verification_intent_description())

    def test_resume_does_not_grant_intent(self) -> None:
        self.intent.write_text("stopped\n")
        gamelock.clear_operator_halt()
        self.assertEqual(gamelock.verification_intent(), "stopped")

    def test_game_acquisition_can_require_running_intent(self) -> None:
        self.intent.write_text("stopped\n")
        self.assertFalse(gamelock.acquire(
            "civvis-intent-gate-test", require_verification_intent=True))

        self.intent.write_text("running\n")
        self.assertTrue(gamelock.acquire(
            "civvis-intent-gate-test", require_verification_intent=True))
        gamelock.release()

    def test_terminal_authorizes_the_window_loop_and_no_background_caller(self) -> None:
        self.intent.write_text("terminal\n")
        # What every keeper, watchdog and background service asks.
        refusal = gamelock.verification_intent_description()
        self.assertIsNotNone(refusal)
        self.assertIn("nothing in the background", refusal)
        # What the loop in the Terminal window asks.
        self.assertIsNone(
            gamelock.verification_intent_description(terminal_window=True))
        self.assertTrue(gamelock.acquire(
            "civvis-intent-gate-test", require_verification_intent=True))
        gamelock.release()

if __name__ == "__main__":
    unittest.main()
