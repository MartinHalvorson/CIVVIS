#!/usr/bin/env python3
"""What the page scripts of one publish keep for each other (`fill_cache.py`).

    python3 beta/fill_cache_test.py
"""

from __future__ import annotations

import os
import pathlib
import subprocess
import tempfile
import unittest
from unittest import mock

import fill_cache
import home_rankings
import research_page


class InAPublish(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.scratch = pathlib.Path(scratch.name)
        self.folder = self.scratch / "not made yet" / "fill-cache"
        told = mock.patch.dict(os.environ, {"CIVVIS_FILL_CACHE": str(self.folder)})
        told.start()
        self.addCleanup(told.stop)
        self.built = 0

    def build(self, record=("a", 1)):
        self.built += 1
        return record

    def test_a_record_is_built_once_and_read_after_that(self):
        at = fill_cache.place("page")
        self.assertEqual(at, self.folder / "page.json")
        self.assertEqual(fill_cache.kept(at, self.build), ("a", 1))
        # Off the file it is JSON's: a list.
        self.assertEqual(fill_cache.kept(at, self.build), ["a", 1])
        self.assertEqual(self.built, 1)
        self.assertEqual([entry.name for entry in self.folder.iterdir()], ["page.json"])

    def test_a_record_read_from_something_else_has_a_file_of_its_own(self):
        places = [fill_cache.place("results", *read_from) for read_from in (
            (), ("tree", "abc"), ("tree", "abd"), ("tree", None), ("treeabc",), ("tree", "abc", True))]
        self.assertEqual(len(set(places)), len(places))
        self.assertEqual(fill_cache.place("results", pathlib.Path("tree"), lambda: "abc"), places[1])
        self.assertRegex(places[1].name, r"^results_[0-9a-f]{16}\.json$")

    def test_a_record_nobody_could_read_is_asked_for_again(self):
        at = fill_cache.place("page")
        self.assertIsNone(fill_cache.kept(at, lambda: self.build(None)))
        self.assertEqual(fill_cache.kept(at, self.build), ("a", 1))
        self.assertEqual(self.built, 2)

    def test_the_caller_says_which_records_it_can_use(self):
        at = fill_cache.place("page")
        fill_cache.keep(at, None)
        self.assertIsNone(fill_cache.kept(at, self.build, usable=lambda record: True))
        self.assertEqual(self.built, 0)
        fill_cache.keep(at, {"part": 1})
        self.assertEqual(fill_cache.kept(at, lambda: self.build({"whole": 2}), usable=lambda record: "whole" in record), {"whole": 2})
        self.assertEqual(fill_cache.held(at), {"whole": 2})

    def test_a_file_that_is_no_record_is_built_again_and_one_that_cannot_be_written_is_not_kept(self):
        at = fill_cache.place("page")
        self.assertIs(fill_cache.held(at), fill_cache.NOTHING)
        fill_cache.keep(at, 1)
        at.write_text('{"cut off', encoding="utf-8")
        self.assertIs(fill_cache.held(at), fill_cache.NOTHING)
        self.assertEqual(fill_cache.kept(at, self.build), ("a", 1))
        blocked = self.scratch / "a file"
        blocked.write_text("", encoding="utf-8")
        self.assertEqual(fill_cache.kept(blocked / "page.json", self.build), ("a", 1))

    def test_scripts_side_by_side_do_not_write_one_file(self):
        """They all wrote `<name>.tmp` until 2026-12-24, so one could put
        another's half-written file in place."""
        at, moved = fill_cache.place("page"), []
        with mock.patch.object(pathlib.Path, "replace", lambda own, to: moved.append((own.name, to))):
            for process in (11, 12):
                with mock.patch.object(os, "getpid", return_value=process):
                    fill_cache.keep(at, process)
        self.assertEqual(moved, [("page.11.tmp", at), ("page.12.tmp", at)])

    def test_a_file_s_stamp_changes_with_the_file(self):
        path = self.scratch / "void.json"
        self.assertEqual(fill_cache.stamp(path), "")
        path.write_text("1", encoding="utf-8")
        os.utime(path, ns=(5, 5))
        self.assertEqual(fill_cache.stamp(path), "1:5")

    def test_a_ref_stands_at_a_commit_or_has_none(self):
        git = lambda *args: subprocess.run(["git", "-C", str(self.scratch), "-c", "user.name=t", "-c", "user.email=t@t", *args],
                                           check=True, capture_output=True, text=True).stdout.strip()
        git("init", "-q")
        self.assertIsNone(fill_cache.revision(self.scratch, "HEAD"))
        git("commit", "-q", "--allow-empty", "-m", "one")
        self.assertEqual(fill_cache.revision(self.scratch, "HEAD"), git("rev-parse", "HEAD"))
        self.assertIsNone(fill_cache.revision(self.scratch, "refs/remotes/origin/ledger"))
        with mock.patch.object(subprocess, "run", side_effect=OSError("no git")):
            self.assertIsNone(fill_cache.revision(self.scratch, "HEAD"))

    def test_a_record_without_the_build_orders_is_not_given_for_one_with_them(self):
        with mock.patch.object(research_page, "_research", side_effect=lambda source, builds: {"build_orders": [1] if builds else None}):
            self.assertIsNone(research_page.research(self.scratch, include_build_orders=False)["build_orders"])
            self.assertEqual(research_page.research(self.scratch)["build_orders"], [1])

    def test_a_run_s_mods_are_read_off_the_ledger_once(self):
        """The folder's file is named before a loop that counts bytes and is
        written after it."""
        summaries = {"a": b'{"rival_mods": ["m"]}', "b": b"{}"}
        trees = {tag: str(at) * 40 for at, tag in enumerate(summaries, 1)}
        batch = b"".join(b"%s blob %d\n%s\n" % (b"0" * 40, len(body), body) for body in summaries.values())
        self.addCleanup(home_rankings._MODDED_TAGS_MEMO.clear)
        with mock.patch.object(home_rankings, "_ledger_rev", return_value="abc"), \
                mock.patch.object(research_page, "run_trees", return_value=trees), \
                mock.patch.object(home_rankings.subprocess, "run", return_value=mock.Mock(stdout=batch)) as asked:
            for _ in range(2):
                home_rankings._MODDED_TAGS_MEMO.clear()
                self.assertEqual(home_rankings._modded_run_tags(self.scratch, ["a", "b", "gone"]), {"a"})
            self.assertEqual(asked.call_count, 1)


class OutsideAPublish(unittest.TestCase):
    def test_nothing_is_kept_and_no_revision_is_asked_for(self):
        with mock.patch.dict(os.environ, {"CIVVIS_FILL_CACHE": ""}):
            asked = mock.Mock(return_value="abc")
            at = fill_cache.place("page", "tree", asked)
            self.assertIsNone(at)
            asked.assert_not_called()
            self.assertIs(fill_cache.held(at), fill_cache.NOTHING)
            fill_cache.keep(at, 1)
            self.assertEqual([fill_cache.kept(at, lambda: n) for n in (1, 2)], [1, 2])


if __name__ == "__main__":
    unittest.main()
