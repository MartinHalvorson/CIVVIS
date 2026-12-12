"""The copy of the run ledger: what it carries over, what it rewrites, how it
goes on after being cut off, and that making it the ledger loses no run."""
from __future__ import annotations

import gzip
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import commit_identity  # noqa: E402
import ledger_clean_copy as lcc  # noqa: E402
import test_no_personal_information as check_names  # noqa: E402

SOURCE = "refs/heads/ledger"
TARGET = "refs/civvis/ledger-clean"


def _text(value) -> str:
    return value if isinstance(value, str) else value.decode()


#: A home directory the check refuses, spelled from the check's own names so
#: that this file carries none.
HOME = "/Users/" + _text(check_names.GIVEN).lower()


def log(tag: str, *, named: bool, lines: int = 40) -> bytes:
    """A run's event log as the ledger stores it; `named` puts the one line
    the old logs carried, the path of the orders file under a home directory."""
    home = HOME if named else "/srv/runs"
    rows = [f'{{"i": {i}, "run": "{tag}", "kind": "turn"}}' for i in range(lines)]
    rows[5] = (f'{{"kind": "orders_channel", "path": "{home}/civvis-civ6-runs/control/'
               f'{tag}/orders.sqlite", "run": "{tag}"}}')
    return lcc.packed(("\n".join(rows) + "\n").encode())


def git(repo: Path, *args: str, stdin: bytes | None = None, env: dict | None = None) -> str:
    done = subprocess.run(["git", "-C", str(repo), *args], input=stdin, capture_output=True,
                          env={**os.environ, **commit_identity.FLEET_IDENTITY, **(env or {})})
    if done.returncode != 0:
        raise AssertionError(f"git {' '.join(args)}: {done.stderr.decode()}")
    return done.stdout.decode().strip()


class Remote:
    """A bare repository that answers as the host does: filtered fetches and
    objects asked for by name."""

    def __init__(self, home: Path):
        self.path = home / "remote.git"
        git(home, "init", "-q", "--bare", str(self.path))
        git(self.path, "config", "uploadpack.allowFilter", "true")
        git(self.path, "config", "uploadpack.allowAnySHA1InWant", "true")
        self.url = self.path.as_uri()

    def publish(self, files: dict, ref: str = SOURCE) -> str:
        """One commit on `ref` setting `files`, as a publisher adds a run."""
        parent = subprocess.run(["git", "-C", str(self.path), "rev-parse", "-q", "--verify", ref],
                                capture_output=True).stdout.decode().strip()
        index = {"GIT_INDEX_FILE": str(self.path / "test-index")}
        git(self.path, "read-tree", parent or "--empty", env=index)
        for path, data in files.items():
            blob = git(self.path, "hash-object", "-w", "--stdin", stdin=data)
            git(self.path, "update-index", "--add", "--cacheinfo", f"100644,{blob},{path}", env=index)
        tree = git(self.path, "write-tree", env=index)
        commit = git(self.path, "commit-tree", tree, *(["-p", parent] if parent else []), "-m", "run")
        git(self.path, "update-ref", ref, commit)
        return commit

    def tip(self, ref: str) -> str:
        return subprocess.run(["git", "-C", str(self.path), "rev-parse", "-q", "--verify", ref],
                              capture_output=True).stdout.decode().strip()

    def tree(self, ref: str) -> dict:
        out = {}
        for line in git(self.path, "ls-tree", "-r", ref).splitlines():
            meta, path = line.split("\t", 1)
            out[path] = meta.split()[2]
        return out

    def read(self, ref: str, path: str) -> bytes:
        return subprocess.run(["git", "-C", str(self.path), "cat-file", "blob", f"{ref}:{path}"],
                              capture_output=True, check=True).stdout

    def commits(self, ref: str) -> list:
        return git(self.path, "rev-list", ref).split()


class Fixture(unittest.TestCase):
    def setUp(self):
        self._home = tempfile.TemporaryDirectory(prefix="ledger-clean-test-")
        self.addCleanup(self._home.cleanup)
        home = Path(self._home.name)
        self.remote = Remote(home)
        (home / "scratch").mkdir()
        self.scratch = lcc.Scratch(home / "scratch", self.remote.url)
        self.said: list = []

    def copy(self, **options):
        options.setdefault("jobs", 1)
        return lcc.copy(self.scratch, say=self.said.append, **options)

    def runs(self, named: int, clean: int) -> dict:
        files = {"results.jsonl": b'{"run": "any"}\n'}
        for i in range(named):
            files[f"runs/old-{i}/events.jsonl.gz"] = log(f"old-{i}", named=True)
            files[f"runs/old-{i}/summary.json"] = b'{"tag": "old-%d"}\n' % i
        for i in range(clean):
            files[f"runs/new-{i}/events.jsonl.gz"] = log(f"new-{i}", named=False)
            files[f"runs/new-{i}/summary.json"] = b'{"tag": "new-%d"}\n' % i
        return files


class TheCopy(Fixture):
    def test_a_log_the_check_accepts_is_carried_over_as_the_blob_it_is(self):
        self.remote.publish(self.runs(named=0, clean=2))
        counts = self.copy()
        self.assertEqual((counts["same"], counts["rewritten"], counts["refused"]), (5, 0, 0))
        self.assertEqual(self.remote.tree(TARGET), self.remote.tree(SOURCE))

    def test_a_log_that_names_a_home_directory_is_rewritten_and_nothing_else_in_it(self):
        self.remote.publish(self.runs(named=1, clean=1))
        counts = self.copy()
        self.assertEqual((counts["same"], counts["rewritten"], counts["refused"]), (4, 1, 0))
        path = "runs/old-0/events.jsonl.gz"
        before = gzip.decompress(self.remote.read(SOURCE, path))
        stored = self.remote.read(TARGET, path)
        after = gzip.decompress(stored)
        self.assertTrue(lcc.refuses(before))
        self.assertFalse(lcc.refuses(after))
        self.assertEqual(len(after), len(before))
        changed = [i for i, (a, b) in enumerate(zip(before.split(b"\n"), after.split(b"\n"))) if a != b]
        self.assertEqual(changed, [5])
        self.assertNotIn(HOME.encode(), after)
        # Stored as the ledger stores a log: no timestamp in the archive.
        self.assertEqual(stored[4:8], b"\0\0\0\0")
        self.assertEqual(stored, lcc.packed(after))
        # Every other file is the same blob.
        source, target = self.remote.tree(SOURCE), self.remote.tree(TARGET)
        self.assertEqual({p for p in source if source[p] != target[p]}, {path})

    def test_a_small_file_that_names_somebody_is_rewritten_as_it_is(self):
        files = self.runs(named=0, clean=1)
        files["runs/new-0/summary.json"] = ('{"orders": "%s/x/orders.sqlite"}\n' % HOME).encode()
        self.remote.publish(files)
        counts = self.copy()
        self.assertEqual(counts["rewritten"], 1)
        self.assertFalse(lcc.refuses(self.remote.read(TARGET, "runs/new-0/summary.json")))

    def test_every_commit_of_the_copy_is_the_fleets(self):
        self.remote.publish(self.runs(named=2, clean=1))
        self.copy(chunk_bytes=1)
        for commit in self.remote.commits(TARGET):
            raw = subprocess.run(["git", "-C", str(self.remote.path), "cat-file", "commit", commit],
                                 capture_output=True).stdout
            self.assertFalse(lcc.refuses(raw), raw)


class InParts(Fixture):
    def test_small_files_first_then_one_commit_a_part_of_logs(self):
        self.remote.publish(self.runs(named=3, clean=0))
        counts = self.copy(chunk_bytes=1)  # every log a part of its own
        self.assertEqual(counts["parts"], 4)
        self.assertEqual(len(self.remote.commits(TARGET)), 4)
        self.assertEqual(set(self.remote.tree(TARGET)), set(self.remote.tree(SOURCE)))

    def test_a_run_that_is_cut_off_is_gone_on_from(self):
        self.remote.publish(self.runs(named=3, clean=0))
        first = self.copy(chunk_bytes=1, max_parts=2)
        self.assertEqual((first["parts"], first["left"]), (2, 2))
        held = self.remote.tip(TARGET)
        second = self.copy(chunk_bytes=1)
        self.assertEqual((second["parts"], second["left"], second["rewritten"]), (2, 0, 2))
        self.assertIn(held, self.remote.commits(TARGET))
        self.assertEqual(set(self.remote.tree(TARGET)), set(self.remote.tree(SOURCE)))

    def test_no_time_left_starts_no_part(self):
        self.remote.publish(self.runs(named=1, clean=0))
        counts = self.copy(seconds=-1)
        self.assertEqual((counts["parts"], counts["left"]), (0, 3))
        self.assertEqual(self.remote.tip(TARGET), "")

    def test_a_second_run_with_nothing_new_writes_nothing(self):
        files = self.runs(named=1, clean=1)
        files["runs/new-0/summary.json"] = ('{"orders": "%s/x"}\n' % HOME).encode()
        self.remote.publish(files)
        self.copy()
        held = self.remote.tip(TARGET)
        counts = self.copy()
        self.assertEqual(self.remote.tip(TARGET), held)
        # The rewritten small file is looked at again and comes out the same.
        self.assertEqual((counts["rewritten"], counts["left"]), (1, 0))

    def test_the_results_file_is_carried_again_when_it_changes(self):
        self.remote.publish(self.runs(named=0, clean=1))
        self.copy()
        self.remote.publish({"results.jsonl": b'{"run": "any"}\n{"run": "more"}\n'})
        self.copy()
        self.assertEqual(self.remote.read(TARGET, "results.jsonl"),
                         self.remote.read(SOURCE, "results.jsonl"))

    def test_small_files_are_asked_for_together_and_logs_a_number_at_a_time(self):
        logs = [(f"runs/{name}/events.jsonl.gz", name) for name in "abcde"]
        self.assertEqual(lcc.picked([("a.json", "1"), ("b.json", "2")] + logs, 2),
                         [("a.json", "1"), ("b.json", "2")])
        self.assertEqual(lcc.picked(logs, 2), logs[:2])

    def test_a_part_is_cut_to_what_one_push_takes(self):
        part = [("a", "1"), ("b", "2"), ("c", "3")]
        sizes = {"1": 60, "2": 30, "3": 30}
        self.assertEqual(lcc.fitting(part, sizes, 100), part[:2])
        # One file larger than a push takes is still a part.
        self.assertEqual(lcc.fitting(part, {"1": 500, "2": 1, "3": 1}, 100), part[:1])

    def test_a_log_the_copy_holds_is_not_asked_for_again(self):
        source = {"runs/a/events.jsonl.gz": "aa", "results.jsonl": "bb"}
        target = {"runs/a/events.jsonl.gz": "cc", "results.jsonl": "dd"}
        self.assertEqual([row[0] for row in lcc.pending(source, target)], ["results.jsonl"])

    def test_the_tree_is_never_asked_for_a_size(self):
        # `ls-tree -l` in a repository without the files fetches every one.
        self.remote.publish(self.runs(named=1, clean=1))
        asked: list = []
        real = lcc.git

        def recording(repo, *args, **options):
            asked.append(args)
            return real(repo, *args, **options)

        with mock.patch.object(lcc, "git", recording):
            self.copy()
        listings = [args for args in asked if args and args[0] == "ls-tree"]
        self.assertTrue(listings)
        self.assertFalse([args for args in listings if "-l" in args or "--long" in args])


class WhatTheRewriteCannotFix(Fixture):
    def test_it_is_left_out_counted_and_the_check_fails(self):
        self.remote.publish(self.runs(named=1, clean=1))
        with mock.patch.object(lcc.impersonal, "rewritten", lambda data: data):
            counts = self.copy()
        self.assertEqual(counts["refused"], 1)
        self.assertNotIn("runs/old-0/events.jsonl.gz", self.remote.tree(TARGET))
        state = lcc.compare(self.scratch, self.scratch.tip(SOURCE), self.scratch.tip(TARGET))
        self.assertEqual((state["missing"], state["same"]), (1, 4))

    def test_swap_refuses_a_copy_that_is_not_whole(self):
        self.remote.publish(self.runs(named=1, clean=0))
        before = self.remote.tip(SOURCE)
        with mock.patch.object(lcc.impersonal, "rewritten", lambda data: data):
            with self.assertRaises(RuntimeError):
                lcc.swap(self.scratch, say=self.said.append, jobs=1)
        self.assertEqual(self.remote.tip(SOURCE), before)


class TheSwap(Fixture):
    def test_the_copy_becomes_the_ledger_and_the_old_history_is_not_under_it(self):
        old = [self.remote.publish(self.runs(named=2, clean=0)),
               self.remote.publish({"runs/new-9/events.jsonl.gz": log("new-9", named=False)})]
        paths = set(self.remote.tree(SOURCE))
        self.copy()
        copied = self.remote.tip(TARGET)
        now = lcc.swap(self.scratch, say=self.said.append, jobs=1)
        self.assertEqual(now, copied)
        self.assertEqual(self.remote.tip(SOURCE), copied)
        self.assertEqual(self.remote.tip(TARGET), "")
        self.assertEqual(set(self.remote.tree(SOURCE)), paths)
        self.assertFalse(set(old) & set(self.remote.commits(SOURCE)))
        for path in paths:
            stored = self.remote.read(SOURCE, path)
            self.assertFalse(lcc.refuses(gzip.decompress(stored) if path.endswith(".gz") else stored))

    def test_a_run_published_before_the_swap_is_in_it(self):
        self.remote.publish(self.runs(named=1, clean=0))
        self.copy()
        self.remote.publish({"runs/late/events.jsonl.gz": log("late", named=False),
                             "runs/late/summary.json": b'{"tag": "late"}\n'})
        lcc.swap(self.scratch, say=self.said.append, jobs=1)
        self.assertIn("runs/late/events.jsonl.gz", self.remote.tree(SOURCE))

    def test_a_run_published_while_the_copy_was_checked_is_not_overwritten(self):
        self.remote.publish(self.runs(named=1, clean=0))
        real, calls = lcc.copy, []

        def copy_then_a_publisher_lands(scratch, **options):
            counts = real(scratch, **options)
            if not calls:
                self.remote.publish({"runs/racing/events.jsonl.gz": log("racing", named=True)})
            calls.append(counts)
            return counts

        with mock.patch.object(lcc, "copy", copy_then_a_publisher_lands):
            lcc.swap(self.scratch, say=self.said.append, jobs=1)
        self.assertEqual(len(calls), 2)
        self.assertIn("runs/racing/events.jsonl.gz", self.remote.tree(SOURCE))
        self.assertFalse(lcc.refuses(gzip.decompress(
            self.remote.read(SOURCE, "runs/racing/events.jsonl.gz"))))

    def test_a_publisher_goes_on_from_the_new_ledger(self):
        self.remote.publish(self.runs(named=1, clean=0))
        lcc.swap(self.scratch, say=self.said.append, jobs=1)
        moved = self.remote.tip(SOURCE)
        self.remote.publish({"runs/after/summary.json": b'{"tag": "after"}\n'})
        self.assertEqual(self.remote.commits(SOURCE)[1], moved)

    def test_the_command_does_not_swap_without_being_told_to(self):
        self.assertEqual(lcc.main(["swap"]), 2)


class TheWorkflow(unittest.TestCase):
    """It builds the copy and checks it; it never makes it the ledger."""

    def setUp(self):
        path = Path(__file__).resolve().parent.parent / ".github/workflows/ledger-clean-manual-only.yml"
        self.text = path.read_text()

    def test_it_runs_only_when_asked(self):
        self.assertIn("workflow_dispatch:", self.text)
        self.assertNotIn("schedule:", self.text)
        self.assertNotIn("pull_request", self.text)

    def test_it_copies_and_checks_and_does_not_swap(self):
        self.assertIn("tools/ledger_clean_copy.py copy", self.text)
        self.assertIn("tools/ledger_clean_copy.py check", self.text)
        commands = [line for line in self.text.splitlines() if not line.lstrip().startswith("#")]
        self.assertFalse([line for line in commands if "swap" in line])


if __name__ == "__main__":
    unittest.main()
