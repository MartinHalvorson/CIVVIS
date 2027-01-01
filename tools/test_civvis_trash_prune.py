#!/usr/bin/env python3
"""Unit tests for `tools/ops/civvis_trash_prune.py`, with a folder in Finder's place."""
from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path(__file__).resolve().parent / "ops"))

import civvis_trash_prune as pruner  # noqa: E402

DAY = 86400.0


@unittest.skipIf(sys.platform == "win32", "the tool is for a Mac")
class TrashTests(unittest.TestCase):
    def setUp(self):
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.home = Path(held.name).resolve()
        self.trash = self.home / ".Trash"
        self.trash.mkdir()
        self.now = time.time()
        self.came, self.said, self.elsewhere, self.moves = {}, [], [], []
        self.refuse = None

    def item(self, name: str, days: float, text: str = "x") -> Path:
        path = self.trash / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        self.came[self.trash / Path(name).parts[0]] = self.now - days * DAY
        return path

    def finder(self, script: str, *args: str) -> str:
        if self.refuse == script:
            raise pruner.FinderError("Not authorized to send Apple events to Finder. (-1743)")
        if script == pruner.NAMES:
            return "".join(f"file://{quote(str(p))}\n" for p in (*self.trash.iterdir(), *self.elsewhere))
        self.moves.append(args)
        for place in args[1:]:
            os.rename(place, Path(args[0]) / Path(place).name)
        return ""

    def prune(self, **options) -> int:
        return pruner.prune(self.home, now=self.now, ask=self.finder, since=self.came.get,
                            say=self.said.append, **options)

    def left(self):
        return sorted(p.name for p in self.trash.iterdir())

    def test_what_has_been_there_two_days_goes_and_the_rest_stays(self):
        self.item("old film [Game 9] é | No Diplo.mp4", 2.01)
        self.item("old folder/inner/file.txt", 30)
        self.item("yesterday.mp4", 1.9)
        self.assertEqual(self.prune(), 0)
        self.assertEqual(self.left(), ["yesterday.mp4"])
        holding = self.home / pruner.HOLDING
        self.assertEqual(list(holding.iterdir()), [])
        self.assertIn("deleted 2 items", self.said[-1])
        record = (self.home / pruner.RECORD).read_text(encoding="utf-8")
        self.assertEqual(len(record.splitlines()), 2)

    def test_the_day_it_came_decides_and_not_the_age_of_the_file(self):
        path = self.item("from last year.mp4", 0.1)
        os.utime(path, (self.now - 400 * DAY, self.now - 400 * DAY))
        self.assertEqual(self.prune(), 0)
        self.assertEqual(self.left(), ["from last year.mp4"])

    def test_an_item_without_a_date_stays(self):
        self.item("unknown.txt", 9)
        self.came.clear()
        self.assertEqual(self.prune(), 0)
        self.assertEqual(self.left(), ["unknown.txt"])
        self.assertIn("did not say", self.said[0])

    def test_another_disks_trash_is_not_looked_at(self):
        other = self.home / "disk" / ".Trashes" / "501" / "theirs.txt"
        other.parent.mkdir(parents=True)
        other.write_text("x", encoding="utf-8")
        self.elsewhere, self.came[other] = [other], self.now - 9 * DAY
        self.assertEqual(self.prune(), 0)
        self.assertTrue(other.exists())
        self.assertEqual(self.moves, [])

    def test_a_dry_run_names_and_deletes_nothing(self):
        self.item("old.txt", 3)
        self.assertEqual(self.prune(dry=True), 0)
        self.assertEqual((self.left(), self.moves), (["old.txt"], []))
        self.assertIn("would delete old.txt, there for 3.0 days", self.said[0])

    def test_without_finders_permission_nothing_goes_and_it_says_why(self):
        self.item("old.txt", 3)
        for script in (pruner.NAMES, pruner.MOVE):
            self.refuse = script
            self.assertEqual(self.prune(), 1)
            self.assertEqual(self.left(), ["old.txt"])
            self.assertIn("-1743", self.said[-1])

    def test_what_a_stopped_run_took_out_goes_next_time(self):
        stranded = self.home / pruner.HOLDING / "1-0" / "film.mp4"
        stranded.parent.mkdir(parents=True)
        stranded.write_text("x", encoding="utf-8")
        self.assertEqual(self.prune(), 0)
        self.assertFalse(stranded.parent.exists())

    def test_a_read_only_folder_goes_and_what_a_link_points_at_stays(self):
        outside = self.home / "mine.txt"
        outside.write_text("x", encoding="utf-8")
        folder = self.item("locked/file.txt", 3).parent
        (folder / "link").symlink_to(outside)
        folder.chmod(0o500)
        self.addCleanup(lambda: folder.exists() and folder.chmod(0o700))
        self.assertEqual(self.prune(), 0)
        self.assertEqual(self.left(), [])
        self.assertTrue(outside.exists())

    @unittest.skipUnless(sys.platform == "darwin", "macOS records it")
    def test_macos_says_when_a_file_came_to_its_folder(self):
        source = self.home / "made earlier.txt"
        source.write_text("x", encoding="utf-8")
        os.utime(source, (self.now - 50 * DAY, self.now - 50 * DAY))
        before = time.time()
        moved = source.rename(self.trash / "made earlier.txt")
        self.assertAlmostEqual(pruner.arrived(moved), before, delta=5)
        self.assertIsNone(pruner.arrived(self.trash / "nothing here"))

    @unittest.skipUnless(sys.platform == "darwin", "AppleScript")
    def test_both_scripts_compile(self):
        for script in (pruner.NAMES, pruner.MOVE):
            done = subprocess.run(["/usr/bin/osacompile", "-o", str(self.home / "s.scpt"), "-e", script],
                                  capture_output=True, text=True)
            self.assertEqual(done.returncode, 0, done.stderr)


if __name__ == "__main__":
    unittest.main()
