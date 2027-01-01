#!/usr/bin/env python3
"""Unit tests for `tools/ops/civvis_video_prune.py`."""
from __future__ import annotations

import contextlib
import io
import json
import os
import plistlib
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent / "ops"))

import civvis_video_prune as pruner  # noqa: E402
import mac_job  # noqa: E402

DAY = 86400.0
BIG = pruner.MIN_VIDEO_BYTES


@unittest.skipIf(sys.platform == "win32", "the tool is for a Mac that films")
class Case(unittest.TestCase):
    """A change time cannot be set back, so the clock of a run goes forward."""

    def setUp(self):
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.home = Path(held.name).resolve()
        self.films = self.home / pruner.FILMS[0]
        self.match, self.preview = (self.home / rel for rel in pruner.WORK)
        self.said, self.told = [], []

    def file(self, path: Path, size: int = BIG) -> Path:
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("wb") as out:
            out.truncate(size)  # sparse: takes no room
        return path

    def receipt(self, recording: Path, status: str = "verified", days_ago: float = 0.0) -> Path:
        path = self.home / pruner.RECEIPTS / "video-7.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps({
            "video": str(self.home / "Desktop/Series 5/seven.mp4"),  # never made: it was uploaded
            "source": [{"file": str(recording)}], "review": {"status": status}}), encoding="utf-8")
        os.utime(path, (time.time() - days_ago * DAY,) * 2)
        return path

    def prune(self, days: float = 0.0, **more) -> int:
        more.setdefault("free_gb", 1000.0)
        more.setdefault("opened", set())
        return pruner.prune(home=self.home, now=time.time() + days * DAY,
                            say=self.said.append, tell=self.told.append, **more)


class Recordings(Case):
    def test_it_goes_three_days_after_its_video_was_verified(self):
        film = self.file(self.films / "tag/01.mp4")
        self.receipt(film)
        self.prune(days=2.9)
        self.assertTrue(film.exists())
        self.prune(days=3.1)
        self.assertFalse(film.exists(), "the finished video left the Desktop; that must not matter")

    def test_without_a_verified_video_it_stays_and_is_counted(self):
        bare = self.file(self.films / "tag/01.mp4", 2_150_000_000)
        other = self.file(self.films / "tag/02.mp4")
        self.receipt(other, status="waiting")
        self.prune(days=400)
        self.assertTrue(bare.exists() and other.exists())
        self.assertIn("2.2 GB of recordings stay", " ".join(self.said))

    def test_a_broken_receipt_verifies_nothing(self):
        film = self.file(self.films / "tag/01.mp4")
        for text in ("{", "[]", '{"review": null}', '{"review": {"status": "verified"}}'):
            self.receipt(film).write_text(text, encoding="utf-8")
            self.assertEqual(self.prune(days=9), 0)
            self.assertTrue(film.exists(), text)

    def test_films_inside_the_work_folder_follow_the_rule_for_recordings(self):
        film = self.file(self.home / pruner.FILMS[1] / "tag/01.mp4")
        self.prune(days=400)
        self.assertTrue(film.exists())


class WorkingFiles(Case):
    def test_an_idle_render_goes_and_the_records_beside_it_stay(self):
        video = self.file(self.match / "production/render-1/master.mp4")
        small = self.file(self.match / "production/cards/card.mp4", BIG - 1)
        plan = self.file(self.match / "production/render-1/plan.json", 10)
        self.prune(days=2.9)
        self.assertTrue(video.exists())
        self.prune(days=3.1)
        self.assertFalse(video.exists())
        self.assertTrue(small.exists() and plan.exists())

    def test_a_copy_that_kept_its_old_date_is_not_old(self):
        video = self.file(self.preview / "finish/new.mp4")
        os.utime(video, (0, 0))
        self.prune(days=1)
        self.assertTrue(video.exists())

    def test_rendered_pictures_go_by_the_folder(self):
        few = [self.file(self.preview / f"few/{n}.jpg", 1) for n in range(pruner.MIN_PICTURES - 1)]
        many = [self.file(self.preview / f"many/{n}.jpg", 1) for n in range(pruner.MIN_PICTURES)]
        self.prune(days=4)
        self.assertTrue(all(p.exists() for p in few))
        self.assertFalse(any(p.exists() for p in many))

    def test_keep_protects_its_folder_and_all_below(self):
        video = self.file(self.preview / "finish/films/nine.mp4")
        part = self.file(self.preview / "finish/films/x/nine.mp4.sb-1-a")
        beside = self.file(self.preview / "finish/other.mp4")
        (self.preview / "finish/films/KEEP").touch()
        self.prune(days=400, free_gb=1.0)
        self.assertTrue(video.exists() and part.exists())
        self.assertFalse(beside.exists())

    def test_low_space_shortens_the_wait(self):
        video = self.file(self.match / "production/master.mp4")
        self.prune(days=0.6)
        self.assertTrue(video.exists())
        self.prune(days=0.6, free_gb=150.0)
        self.assertFalse(video.exists())

    def test_only_leftovers_go_from_the_finished_masters(self):
        folder = self.home / pruner.LEFTOVERS_ONLY[0] / "win"
        master = self.file(folder / "master.mp4")
        left = self.file(folder / "master.mp4.sb-a8657f9f-dee4PQ")
        self.prune(days=0.9)
        self.assertTrue(left.exists())
        self.prune(days=400)
        self.assertTrue(master.exists())
        self.assertFalse(left.exists())

    def test_links_are_not_followed(self):
        outside = self.file(self.home / "Desktop/finished.mp4")
        self.match.mkdir(parents=True)
        (self.match / "link.mp4").symlink_to(outside)
        (self.match / "folder").symlink_to(outside.parent)
        self.prune(days=400)
        self.assertTrue(outside.exists() and (self.match / "link.mp4").is_symlink())


class Safety(Case):
    def test_an_open_file_stays(self):
        video = self.file(self.match / "production/master.mp4")
        self.prune(days=9, opened={str(video)})
        self.assertTrue(video.exists())

    def test_nothing_goes_when_lsof_cannot_answer(self):
        video = self.file(self.match / "production/master.mp4")
        silent = subprocess.CompletedProcess([], 1, stdout="", stderr="")
        with mock.patch.object(pruner.subprocess, "run", return_value=silent):
            self.assertEqual(self.prune(days=9, opened=None), 1)
        self.assertTrue(video.exists())

    @unittest.skipUnless(shutil.which("lsof") or os.path.exists("/usr/sbin/lsof"), "no lsof")
    def test_lsof_sees_a_file_this_process_holds(self):
        video = self.file(self.match / "production/master.mp4")
        with video.open("rb"):
            self.assertEqual(self.prune(days=9, opened=None), 0)
        self.assertTrue(video.exists())

    def test_a_dry_run_changes_nothing(self):
        video = self.file(self.match / "production/master.mp4")
        before = sorted(self.home.rglob("*"))
        self.prune(days=9, dry=True, free_gb=10.0)
        self.assertTrue(video.exists())
        self.assertEqual(sorted(p for p in self.home.rglob("*") if p.name != "Logs" and p.name != "Library"),
                         before)
        self.assertEqual(self.told, [])
        self.assertIn("would delete 1 working files", " ".join(self.said))

    def test_each_deletion_is_written_down(self):
        video = self.file(self.match / "production/master.mp4")
        self.prune(days=9)
        line = json.loads((self.home / "Library/Logs/civvis-video-prune.jsonl").read_text(encoding="utf-8"))
        self.assertEqual((line["path"], line["bytes"]), (str(video), BIG))

    def test_a_mac_that_films_nothing_is_left_alone(self):
        self.assertEqual(self.prune(free_gb=1.0), 0)
        self.assertEqual((self.said, self.told, list(self.home.iterdir())), ([], [], []))


class Notice(Case):
    def test_low_space_names_the_trash_once_a_day_and_deletes_none_of_it(self):
        self.films.mkdir(parents=True)
        trashed = self.file(self.home / pruner.TRASH[0] / "one.mp4", 60_000_000_000)
        self.prune(free_gb=100.0)
        self.prune(free_gb=100.0)
        self.assertEqual(self.told, ["100 GB free. The Trash holds 60 GB: empty it to get that back."])
        self.prune(days=1.1, free_gb=100.0)
        self.assertEqual(len(self.told), 2)
        self.assertTrue(trashed.exists())

    def test_plenty_of_space_says_nothing(self):
        self.films.mkdir(parents=True)
        self.prune(free_gb=pruner.NOTICE_GB)
        self.assertEqual(self.said, [])


class Install(Case):
    """`mac_job`, which installs this tool and the one for the Trash."""

    def install(self, code: int = 0, branch: str = "main"):
        calls = []

        def run(*args):
            calls.append(args[0])
            return subprocess.CompletedProcess(args, code if args[0] == "bootstrap" else 0, "", "disabled")
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()) as err:
            done = mac_job.install(self.home, pruner.LABEL, Path(pruner.__file__), pruner.EVERY_SECONDS,
                                   run, lambda script: branch)
        return done, calls, err.getvalue(), self.home / f"Library/LaunchAgents/{pruner.LABEL}.plist"

    def test_the_job_runs_the_tracked_file(self):
        done, calls, _, plist = self.install()
        self.assertEqual((done, calls), (0, ["bootout", "bootstrap"]))
        job = plistlib.loads(plist.read_bytes())
        self.assertEqual(job["ProgramArguments"][1], str(Path(pruner.__file__).resolve()))
        self.assertEqual(job["StandardOutPath"], str(self.home / "Library/Logs/civvis-video-prune.log"))
        with contextlib.redirect_stdout(io.StringIO()):
            mac_job.uninstall(self.home, pruner.LABEL, lambda *args: None)
        self.assertFalse(plist.exists())

    def test_a_task_checkout_installs_nothing(self):
        for branch in ("agent/m/a/task", ""):
            done, calls, said, plist = self.install(branch=branch)
            self.assertEqual((done, calls, plist.exists()), (1, [], False))
            self.assertIn("holds main", said)

    def test_a_job_somebody_switched_off_is_reported_and_not_switched_on(self):
        done, calls, said, _ = self.install(code=5)
        self.assertEqual(done, 1)
        self.assertIn("disabled", said)
        self.assertNotIn("enable", calls)


if __name__ == "__main__":
    unittest.main()
