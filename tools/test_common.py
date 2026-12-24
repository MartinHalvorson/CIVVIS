#!/usr/bin/env python3
"""Regression checks for `tools/_common.py`'s shared helpers."""

from __future__ import annotations

import datetime
import hashlib
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import _common  # noqa: E402


class RepoRootTest(unittest.TestCase):
    def test_repo_root_is_the_parent_of_tools(self) -> None:
        root = _common.repo_root()
        self.assertTrue((root / "tools" / "_common.py").is_file())
        self.assertEqual(root, Path(__file__).resolve().parent.parent)


class SourceLinkTest(unittest.TestCase):
    """A page of this repository is shown under the site's address."""

    def link(self, url, slug="someone/CIVVIS"):
        with mock.patch.object(_common, "repository_slug", return_value=slug):
            return _common.source_link(url)

    def test_a_page_of_this_repository_moves_under_the_site(self):
        for rest in ("", "/", "/pull/7", "/actions/runs/31116714949", "/tree/agent/a/b",
                     "/issues/9#issuecomment-1", "/blob/main/docs/ELO.md?plain=1"):
            with self.subTest(rest=rest):
                self.assertEqual(self.link("https://github.com/someone/CIVVIS" + rest),
                                 "https://civvis.ai/github" + rest)

    def test_the_owner_is_matched_whatever_its_case(self):
        self.assertEqual(self.link("https://github.com/SomeOne/civvis/pull/7"),
                         "https://civvis.ai/github/pull/7")

    def test_anything_else_comes_back_as_given(self):
        for url in (None, "", "https://example.invalid/8", "https://github.com/owner/CIVVIS/pull/7",
                    "https://github.com/someone/CIVVIS-fork/pull/7", "https://github.com/someone",
                    "https://api.github.com/repos/someone/CIVVIS/pulls/7"):
            with self.subTest(url=url):
                self.assertEqual(self.link(url), url)

    def test_a_tree_that_is_no_clone_changes_nothing(self):
        self.assertEqual(self.link("https://github.com/someone/CIVVIS/pull/7", slug=""),
                         "https://github.com/someone/CIVVIS/pull/7")


class PublicTextTest(unittest.TestCase):
    """What a report publishes names nobody, and says the rest as written."""

    def test_a_quoted_branch_name_and_subject_lose_the_name_and_nothing_else(self):
        import test_no_personal_information as rules

        subject = (f"Merge remote-tracking branch 'origin/agent/{rules.FLEET}-mbp-m5-max-128/"
                   f"claude-04/rival-war-pace' into agent/{rules.GIVEN}-m4-air/x")
        shown = _common.public_text(subject)
        self.assertEqual(len(shown), len(subject))
        self.assertFalse(list(rules.findings(shown.encode())), shown)
        self.assertIn("/claude-04/rival-war-pace' into agent/", shown)

    def test_text_that_names_nobody_is_unchanged(self):
        for text in ("", "| [#3](https://civvis.ai/github/pull/3) | Player HUD opens on four rows | Ready |",
                     "San Martín frees a city — and Martin Luther founds a religion ünïcode"):
            with self.subTest(text=text):
                self.assertEqual(_common.public_text(text), text)


class RunTest(unittest.TestCase):
    def test_run_captures_stdout_in_text_mode(self) -> None:
        result = _common.run([sys.executable, "-c", "print('hi')"])
        self.assertEqual(result.stdout.strip(), "hi")
        self.assertIsInstance(result.stdout, str)

    def test_run_raises_on_nonzero_exit_by_default(self) -> None:
        with self.assertRaises(subprocess.CalledProcessError):
            _common.run([sys.executable, "-c", "import sys; sys.exit(3)"])

    def test_run_check_false_returns_completed_process(self) -> None:
        result = _common.run(
            [sys.executable, "-c", "import sys; sys.exit(3)"], check=False)
        self.assertEqual(result.returncode, 3)

    def test_run_respects_cwd(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            result = _common.run([sys.executable, "-c",
                                   "import os; print(os.getcwd())"], cwd=tmp)
            self.assertEqual(Path(result.stdout.strip()).resolve(),
                              Path(tmp).resolve())


class GitTest(unittest.TestCase):
    def test_git_returns_stdout_string(self) -> None:
        out = _common.git("rev-parse", "--show-toplevel",
                           cwd=str(_common.repo_root()))
        self.assertTrue(out.strip())

    def test_git_failure_returns_output_rather_than_raising(self) -> None:
        # A bogus subcommand must not raise -- callers rely on getting back
        # whatever stdout git produced (typically empty) rather than a
        # CalledProcessError, matching the two call sites this replaces.
        out = _common.git("not-a-real-git-subcommand")
        self.assertIsInstance(out, str)

    def test_git_accepts_cwd(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            # Not a git repo, so `git -C <tmp> rev-parse ...` fails; the
            # function still returns a string (its empty stdout) rather than
            # raising.
            out = _common.git("rev-parse", "--show-toplevel", cwd=tmp)
            self.assertEqual(out, "")


class NewestRunTest(unittest.TestCase):
    def test_returns_none_when_no_subdirectory_qualifies(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            self.assertIsNone(_common.newest_run(tmp, "events.jsonl"))

    def test_ignores_subdirectories_without_the_pattern_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "no-events").mkdir()
            (root / "no-events" / "other.txt").write_text("x")
            self.assertIsNone(_common.newest_run(tmp, "events.jsonl"))

    def test_picks_the_most_recently_modified_events_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            older = root / "run-a"
            newer = root / "run-b"
            older.mkdir()
            newer.mkdir()
            (older / "events.jsonl").write_text("{}\n")
            (newer / "events.jsonl").write_text("{}\n")
            # Force an unambiguous mtime ordering; directory iteration order
            # is not otherwise guaranteed to match creation order.
            import os
            import time
            now = time.time()
            os.utime(older / "events.jsonl", (now - 100, now - 100))
            os.utime(newer / "events.jsonl", (now, now))
            self.assertEqual(_common.newest_run(tmp, "events.jsonl"), newer)


class ReadEventsTest(unittest.TestCase):
    def test_parses_valid_json_lines(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            events_path = Path(tmp) / "events.jsonl"
            events_path.write_text('{"kind": "state", "turn": 1}\n'
                                    '{"kind": "state", "turn": 2}\n')
            events = _common.read_events(events_path)
            self.assertEqual(events, [{"kind": "state", "turn": 1},
                                       {"kind": "state", "turn": 2}])

    def test_skips_malformed_lines(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            events_path = Path(tmp) / "events.jsonl"
            events_path.write_text('{"ok": true}\n'
                                    'not json\n'
                                    '{"ok": false}\n')
            events = _common.read_events(events_path)
            self.assertEqual(events, [{"ok": True}, {"ok": False}])

    def test_accepts_a_run_directory_and_resolves_events_jsonl(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            (run_dir / "events.jsonl").write_text('{"a": 1}\n')
            self.assertEqual(_common.read_events(run_dir), [{"a": 1}])


class UtcNowTest(unittest.TestCase):
    def test_returns_a_timezone_aware_utc_datetime(self) -> None:
        now = _common.utc_now()
        self.assertIsInstance(now, datetime.datetime)
        self.assertIsNotNone(now.tzinfo)
        self.assertEqual(now.utcoffset(), datetime.timedelta(0))

    def test_is_close_to_wall_clock_time(self) -> None:
        before = datetime.datetime.now(datetime.timezone.utc)
        now = _common.utc_now()
        after = datetime.datetime.now(datetime.timezone.utc)
        self.assertLessEqual(before, now)
        self.assertLessEqual(now, after)


class UtcStampTest(unittest.TestCase):
    def test_an_epoch_moment_and_now_read_the_same_way(self) -> None:
        self.assertEqual(_common.utc_stamp(0), "1970-01-01T00:00:00Z")
        self.assertRegex(_common.utc_stamp(), r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")


class WriteJsonAtomicTest(unittest.TestCase):
    def test_it_makes_the_folder_and_leaves_no_scratch_file(self) -> None:
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "new" / "record.json"
            _common.write_json_atomic(path, {"b": 1, "a": 2})
            self.assertEqual(path.read_text(encoding="utf-8"), '{\n  "a": 2,\n  "b": 1\n}\n')
            self.assertEqual(list(path.parent.iterdir()), [path])

    def test_a_write_that_fails_keeps_the_old_file(self) -> None:
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "record.json"
            _common.write_json_atomic(path, {"kept": True})
            with mock.patch.object(_common.os, "replace", side_effect=OSError), self.assertRaises(OSError):
                _common.write_json_atomic(path, {"kept": False})
            self.assertIn("true", path.read_text(encoding="utf-8"))
            self.assertEqual(list(path.parent.iterdir()), [path])


class Sha256FileTest(unittest.TestCase):
    def test_a_file_longer_than_one_piece_is_hashed_whole(self) -> None:
        payload = b"abc" * (1024 * 1024)
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "binary"
            path.write_bytes(payload)
            self.assertEqual(_common.sha256_file(path), hashlib.sha256(payload).hexdigest())


class PullRequestFilesTest(unittest.TestCase):
    def test_the_list_is_read_whole_and_no_list_is_not_an_empty_one(self) -> None:
        with tempfile.TemporaryDirectory() as scratch:
            listing = Path(scratch) / "changed"
            listing.write_bytes(b"docs/a.md\0tools/b c.py\0")
            self.assertEqual(_common.pull_request_files(str(listing)), {"docs/a.md", "tools/b c.py"})
            with mock.patch.dict("os.environ", {"CIVVIS_CHANGED_FILES": str(listing)}):
                self.assertEqual(_common.pull_request_files(), {"docs/a.md", "tools/b c.py"})
            listing.write_bytes(b"")
            self.assertEqual(_common.pull_request_files(str(listing)), set())
            self.assertIsNone(_common.pull_request_files(str(Path(scratch) / "absent")))
        with mock.patch.dict("os.environ", {"CIVVIS_CHANGED_FILES": ""}):
            self.assertIsNone(_common.pull_request_files())


class StripRustCommentsTest(unittest.TestCase):
    def test_line_and_block_comments_go_and_code_stays(self) -> None:
        self.assertEqual(_common.strip_rust_comments("a /* x\ny */ b // c\nd"), "a  b \nd")


if __name__ == "__main__":
    unittest.main()
