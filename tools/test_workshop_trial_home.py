"""Ownership, setup and reload checks for opt-in shared Workshop trials."""
from __future__ import annotations

from contextlib import redirect_stderr
import fcntl
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import workshop_live_replay
import workshop_trial as w
import workshop_trial_home as homes


class SharedLab(unittest.TestCase):
    def setUp(self):
        self.lab = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.enterContext(patch.object(w.lab, "LAB", self.lab))
        self.leave = self.enterContext(patch.object(w.lab, "leave_seat"))
        self.games = self.enterContext(patch.object(w.lab, "open_games", return_value={}))
        self.enterContext(patch.object(w.lab, "claim_home", side_effect=AssertionError))
        self.stage = self.lab / "stage"
        self.stage.mkdir()
        (self.stage / "test").write_text("original")

    def game(self, group, **settings):
        return w.Trial(self.stage, "MAPSIZE_DUEL", "site", w.RULESETS[0], 3, homes=group, **settings)

    def test_never_takes_existing_or_running_home(self):
        old = self.lab / "homes/1000000000"
        old.mkdir(parents=True)
        (old / "lock").write_text("unrelated")
        self.games.return_value = {41: 1_000_000_001}
        seat = w.lab.SEAT
        with (patch.object(homes.secrets, "randbelow", side_effect=[0, 1, 2]),
              self.assertRaisesRegex(RuntimeError, "failed"), w.profile(shared_lab=True) as group):
            game = self.game(group)
            self.assertEqual((w.lab.LAB, w.lab.SEAT, game.number), (self.lab, seat, 1_000_000_002))
            self.assertTrue(game.slot.owned())
            with (game.root / "lock").open() as second, self.assertRaises(BlockingIOError):
                fcntl.flock(second, fcntl.LOCK_EX | fcntl.LOCK_NB)
            raise RuntimeError("failed")
        self.leave.assert_called_once_with()
        self.assertFalse(game.root.exists())
        self.assertFalse(group.logs.exists())
        self.assertEqual((old / "lock").read_text(), "unrelated")

    def test_retain_active_or_replaced_home(self):
        with redirect_stderr(io.StringIO()) as log, w.profile(shared_lab=True) as group:
            active, replaced = group.new(), group.new()
            self.games.return_value = {34: active.number}
            (replaced.root / "lock").unlink()
            (replaced.root / "lock").touch()
            with self.assertRaisesRegex(RuntimeError, "lost"):
                replaced.check(replaced.root)
        self.assertTrue(active.root.exists() and replaced.root.exists())
        self.assertEqual(log.getvalue().count("kept lab home"), 2)
        self.assertTrue(replaced.lock.closed and active.lock.closed)

    def test_refuse_linked_lab_and_nonempty_home(self):
        link = self.lab / "homes"
        link.symlink_to(self.stage)
        with self.assertRaisesRegex(RuntimeError, "links"), homes.reserve():
            self.fail()
        link.unlink()
        with w.profile(shared_lab=True) as group, patch.object(w, "available"):
            game = self.game(group)
            (game.root / "old").touch()
            with self.assertRaisesRegex(RuntimeError, "fresh"):
                game.prepare()

    def test_reload_finds_our_own_save_and_never_edits_the_stage(self):
        def make_home(number, **_):
            doc = self.lab / "homes" / str(number) / w.lab.DOCUMENTS
            (doc / "Mods").mkdir(parents=True)
            (doc / "Saves/Single/auto").mkdir(parents=True)
            return doc

        def trace(home, copy, original, **_):
            self.assertTrue(home.name.startswith("civvis-trial-") and copy.is_relative_to(home))
            self.assertEqual((original / "test").read_text(), "original")
            (copy / "test").write_text("traced")

        leaf = "Saves/Single/auto/AutoSave_0002.Civ6Save"
        (make_home(1) / leaf).write_bytes(b"other")
        with (w.profile(shared_lab=True) as group, patch.object(w, "available"),
              patch.object(w.lab, "make_home", make_home), patch.object(w.lab, "install_mods"),
              patch.object(w, "gate_human"), patch.object(w, "tested_files", return_value={}),
              patch.object(workshop_live_replay, "instrument", trace)):
            new = self.game(group, native=self.lab / "worker")
            new.prepare()
            first = new.root / w.lab.DOCUMENTS
            self.assertEqual((first / "Mods/CivvisRivals/test").read_text(), "traced")
            (first / leaf).write_bytes(b"our save")
            reload = self.game(group, first=2)
            reload.prepare()
            doc = reload.root / w.lab.DOCUMENTS
            self.assertTrue(new.fresh and not reload.fresh)
            self.assertNotEqual(new.number, reload.number)
            self.assertEqual((doc / "Mods/CivvisRivals/test").read_text(), "original")
            self.assertEqual((doc / f"Saves/Single/{w.lab.SAVE}.Civ6Save").read_bytes(), b"our save")
        self.assertEqual((self.stage / "test").read_text(), "original")
        self.assertFalse(new.root.exists() or reload.root.exists())

    def test_shared_games_keep_launch_and_operator_checks(self):
        with (w.profile(shared_lab=True) as group,
              patch.object(w.gamelock, "operator_halt_description", return_value=None) as stop,
              patch.object(w.lab, "seat_taken", return_value="user game") as seat,
              patch.object(w.operator_presence, "hid_idle_seconds", return_value=0)):
            game = self.game(group)
            with self.assertRaisesRegex(RuntimeError, "user game"):
                game.prepare()
            seat.return_value = None
            with self.assertRaisesRegex(RuntimeError, "desktop"):
                game.launch_command()
            stop.return_value = "operator halt"
            with self.assertRaisesRegex(RuntimeError, "operator halt"):
                game.launch_command()

    def test_label_shared_results_without_changing_the_package_identity(self):
        with w.profile(shared_lab=True) as group:
            game = self.game(group, first=2, opening=b"explicit save")
            game.tested = {"package_sha256": "same"}
            with (patch.object(game, "play", return_value="turn 4"),
                  patch.object(game, "report", return_value={}), patch.object(game, "stop")):
                self.assertEqual(game.exercise(), {"shared_lab": True, "tested": game.tested})
