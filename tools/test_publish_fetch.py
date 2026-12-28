#!/usr/bin/env python3
"""The publish job fetches what a publish reads, and a publish can read it.

`.github/scripts/publish-fetch.sh` replaces a `fetch-depth: 0` checkout that
downloaded every branch and tag, the ledger's 38 GB of game logs among them.
What it promises is checked here against a repository built for the purpose
and fetched over `file://`, which is served by the same upload-pack as
GitHub's: the promoted revision and the ledger's small files are in the
clone, the game logs are not and can still be read, and nothing else came.
"""

from __future__ import annotations

import os
import re
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / ".github" / "scripts" / "publish-fetch.sh"
WORKFLOW = ROOT / ".github" / "workflows" / "to-test-auto-30.yml"
SPARSE = """          sparse-checkout-cone-mode: false
          sparse-checkout: |
            /*
            !/docs/eval/
"""

#: What a ledger holds, in kind: the small files the pages read, and a
#: summary and a log for each game.
LEDGER = {
    "results.jsonl": b'{"key": "r1"}\n{"key": "r2"}\n',
    "people.jsonl": b'{"name": "somebody"}\n',
    "benchmarks/self_play_hours.jsonl": b'{"hour": 1}\n',
    "runs/r1/summary.json": b'{"tag": "r1"}\n',
    "runs/r1/events.jsonl.gz": b"the log of r1, which is megabytes on the real ledger\n",
    "runs/r2/summary.json": b'{"tag": "r2"}\n',
    "runs/r2/events.jsonl.gz": b"the log of r2\n",
    "runs/a run with spaces/summary.json": b'{"tag": "spaces"}\n',
    "runs/a run with spaces/events.jsonl.gz": b"the log of a run with spaces\n",
    # Not a log, whatever its name ends in.
    "notes/about events.jsonl.gz.md": b"a note\n",
    # The same content at two paths is one object, asked for twice.
    "runs/r2/summary.copy.json": b'{"tag": "r1"}\n',
}
LOGS = sorted(path for path in LEDGER if path.endswith("/events.jsonl.gz"))
SMALL = sorted(path for path in LEDGER if path not in LOGS)

#: No command here takes a second. One that has not ended in a minute is a
#: failure to report, not to wait for.
PATIENCE = 60


class Fixture(unittest.TestCase):
    """A repository with a `main`, a promoted tag, a ledger, and the other
    branches and tags the real one has, and a clone as actions/checkout
    leaves it: one commit deep, at the commit the run publishes."""

    sparse = False
    stable_tag = "lightweight"
    with_ledger = True
    ledger = LEDGER

    @classmethod
    def setUpClass(cls):
        cls.scratch = Path(tempfile.mkdtemp(prefix="civvis-publish-fetch-"))
        cls.addClassCleanup(shutil.rmtree, cls.scratch, ignore_errors=True)
        cls.env = {
            "PATH": os.environ["PATH"],
            "HOME": str(cls.scratch / "home"),
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_TERMINAL_PROMPT": "0",
            "GIT_AUTHOR_NAME": "publish fetch test",
            "GIT_AUTHOR_EMAIL": "fetch@example.invalid",
            "GIT_COMMITTER_NAME": "publish fetch test",
            "GIT_COMMITTER_EMAIL": "fetch@example.invalid",
        }
        (cls.scratch / "home").mkdir()
        cls.remote = cls.scratch / "remote"
        cls.git("init", "--quiet", "--initial-branch=main", str(cls.remote), cwd=cls.scratch)
        # What GitHub allows a client: a filter, and an object asked for by id.
        cls.git("config", "uploadpack.allowFilter", "true", cwd=cls.remote)
        cls.git("config", "uploadpack.allowAnySHA1InWant", "true", cwd=cls.remote)

        cls.write(cls.remote, {"README.md": b"the site before\n", "beta/page.html": b"<p>before</p>\n"})
        cls.commit("a revision promoted once")
        cls.write(cls.remote, {"README.md": b"the promoted site\n", "beta/page.html": b"<p>promoted</p>\n"})
        if cls.sparse:
            cls.write(cls.remote, {"docs/eval/old.xz": b"old evaluation",
                                   "docs/gene_screens/one.json": b"promoted report"})
        cls.promoted = cls.commit("the promoted revision")
        cls.git("tag", "archive/another-name-for-the-promoted-revision", cwd=cls.remote)
        if cls.stable_tag == "lightweight":
            cls.git("tag", "site-stable", cwd=cls.remote)
        elif cls.stable_tag == "annotated":
            cls.git("tag", "-a", "-m", "promoted", "site-stable", cwd=cls.remote)
        cls.write(cls.remote, {"beta/page.html": b"<p>between</p>\n"})
        cls.commit("a commit between the two")
        cls.git("tag", "archive/an-old-branch", cwd=cls.remote)
        cls.write(cls.remote, {"beta/page.html": b"<p>head</p>\n", "src/lib.rs": b"// the engine\n"})
        if cls.sparse:
            cls.write(cls.remote, {"docs/eval/old.xz": b"revised evaluation",
                                   "docs/gene_screens/one.json": b"new report"})
        cls.head = cls.commit("the commit this run publishes")

        cls.git("checkout", "--quiet", "-b", "agent/somebody/a-task", cwd=cls.remote)
        cls.write(cls.remote, {"beta/unmerged.html": b"<p>somebody's work</p>\n"})
        cls.commit("work nobody is publishing")

        if cls.with_ledger:
            cls.git("checkout", "--quiet", "--orphan", "ledger", cwd=cls.remote)
            cls.git("rm", "--quiet", "-r", "--cached", ".", cwd=cls.remote)
            for stray in ("README.md", "beta", "src", "docs"):
                target = cls.remote / stray
                shutil.rmtree(target) if target.is_dir() else target.unlink(missing_ok=True)
            cls.write(cls.remote, {"older.jsonl": b'{"key": "a file since removed"}\n',
                                   "runs/r0/events.jsonl.gz": b"a log since removed\n"})
            cls.commit("the ledger as it was")
            (cls.remote / "older.jsonl").unlink()
            (cls.remote / "runs" / "r0" / "events.jsonl.gz").unlink()
            cls.write(cls.remote, cls.ledger)
            cls.ledger_tip = cls.commit("the ledger now")
            cls.git("tag", "archive/another-name-for-the-ledger", cwd=cls.remote)
        cls.git("checkout", "--quiet", "main", cwd=cls.remote)

        # The clone, as actions/checkout leaves it without `fetch-depth`.
        cls.clone = cls.scratch / "clone"
        cls.git("init", "--quiet", str(cls.clone), cwd=cls.scratch)
        cls.git("remote", "add", "origin", cls.remote.as_uri(), cwd=cls.clone)
        # actions/checkout v4 fetches the commits and trees first in sparse mode.
        options = ["--filter=blob:none"] if cls.sparse else []
        cls.git("fetch", "--quiet", "--no-tags", "--depth=1", *options, "origin", cls.head, cwd=cls.clone)
        if cls.sparse:
            cls.git("config", "core.sparseCheckout", "true", cwd=cls.clone)
            patterns = [line.strip() for line in SPARSE.splitlines()[2:]]
            (cls.clone / ".git/info/sparse-checkout").write_text("\n".join(patterns) + "\n", encoding="utf-8")
        cls.git("checkout", "--quiet", "--detach", "FETCH_HEAD", cwd=cls.clone)

        cls.runner_temp = cls.scratch / "runner-temp"
        cls.runner_temp.mkdir()
        cls.github_path = cls.scratch / "github-path"
        cls.github_path.write_text("")
        cls.ran = subprocess.run(
            ["bash", str(SCRIPT)], cwd=cls.clone, capture_output=True, text=True, timeout=PATIENCE,
            env={**cls.env, "RUNNER_TEMP": str(cls.runner_temp), "GITHUB_PATH": str(cls.github_path)})
        # What the clone held when the script was done, before any test read
        # a log and so fetched it.
        offline = {**cls.env, "GIT_NO_LAZY_FETCH": "1"}
        cls.held_at_first = {
            path: cls.git("cat-file", "-e", f"refs/remotes/origin/ledger:{path}", cwd=cls.clone,
                          env=offline, check=False).returncode == 0
            for path in (cls.ledger if cls.with_ledger else {})}

    @classmethod
    def git(cls, *args, cwd, env=None, check=True):
        ran = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True, env=env or cls.env,
                             timeout=PATIENCE)
        if check and ran.returncode:
            raise AssertionError(f"git {' '.join(args)}: {ran.stderr}")
        return ran.stdout.strip() if check else ran

    @classmethod
    def write(cls, root, files):
        for path, content in files.items():
            target = root / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(content)

    @classmethod
    def commit(cls, message):
        cls.git("add", "--all", cwd=cls.remote)
        cls.git("commit", "--quiet", "-m", message, cwd=cls.remote)
        return cls.git("rev-parse", "HEAD", cwd=cls.remote)

    # --- readers, as the publish has them -------------------------------

    def offline(self):
        """A reader that tells git not to fetch, as `tools/live_status.py`
        does, on the path the job had before this script ran."""
        return {**self.env, "GIT_NO_LAZY_FETCH": "1"}

    def with_the_scripts_git(self, **more):
        """The path of the steps after this one: what the script appended to
        `GITHUB_PATH` comes first."""
        added = self.github_path.read_text().split()
        return {**self.env, "PATH": os.pathsep.join([*added, self.env["PATH"]]), **more}

    def read(self, spec, env):
        return subprocess.run(["git", "cat-file", "blob", spec], cwd=self.clone, capture_output=True, env=env,
                              timeout=PATIENCE)

    def held(self, spec):
        """Whether the clone holds the object, without asking the server."""
        return self.git("cat-file", "-e", spec, cwd=self.clone, env=self.offline(), check=False).returncode == 0


class WhatItFetches(Fixture):
    def test_it_ran(self):
        self.assertEqual(self.ran.returncode, 0, self.ran.stderr)
        self.assertRegex(self.ran.stdout, r"fetched what a publish reads in \d+ s; \S+ on disk\n$")

    def test_the_promoted_revision_is_there_whole(self):
        self.assertEqual(self.git("rev-parse", "refs/tags/site-stable^{commit}", cwd=self.clone), self.promoted)
        for path, content in (("README.md", b"the promoted site\n"), ("beta/page.html", b"<p>promoted</p>\n")):
            with self.subTest(path=path):
                self.assertEqual(self.read(f"{self.promoted}:{path}", self.offline()).stdout, content)
        # A lane is built in a worktree of it, with no network.
        lane = self.scratch / f"lane-{type(self).__name__}"
        self.git("worktree", "add", "--quiet", "--detach", str(lane), self.promoted, cwd=self.clone, env=self.offline())
        self.addCleanup(self.git, "worktree", "remove", "--force", str(lane), cwd=self.clone)
        self.assertEqual((lane / "beta" / "page.html").read_bytes(), b"<p>promoted</p>\n")

    def test_the_ledgers_tip_is_there_with_every_file_but_the_logs(self):
        self.assertEqual(self.git("rev-parse", "refs/remotes/origin/ledger", cwd=self.clone), self.ledger_tip)
        for path in SMALL:
            with self.subTest(path=path):
                self.assertEqual(self.read(f"refs/remotes/origin/ledger:{path}", self.offline()).stdout, LEDGER[path])
        self.assertEqual(self.held_at_first, {path: path in SMALL for path in LEDGER})
        self.assertIn(f"ledger: {len(SMALL)} files fetched, {len(LOGS)} game logs left to be fetched when read\n",
                      self.ran.stdout)

    def test_a_log_is_fetched_when_it_is_read(self):
        """By a reader that lets git fetch, as `beta/research_page.py` is."""
        path = "runs/r1/events.jsonl.gz"                      # each test that reads a log reads its own
        self.assertFalse(self.held(f"refs/remotes/origin/ledger:{path}"))
        read = self.read(f"refs/remotes/origin/ledger:{path}", self.with_the_scripts_git())
        self.assertEqual((read.returncode, read.stdout), (0, LEDGER[path]), read.stderr)
        self.assertTrue(self.held(f"refs/remotes/origin/ledger:{path}"))

    def test_a_reader_that_forbids_fetching_reads_a_log_too(self):
        """`tools/live_status.py` sets `GIT_NO_LAZY_FETCH`, at whichever
        revision a lane is built from. The git the script puts first on the
        path is what keeps that from reading a log as absent."""
        path = "runs/r2/events.jsonl.gz"
        spec = f"refs/remotes/origin/ledger:{path}"
        self.assertFalse(self.held(spec))
        without = self.read(spec, self.offline())
        self.assertNotEqual(without.returncode, 0)
        self.assertEqual(without.stdout, b"")
        read = self.read(spec, self.with_the_scripts_git(GIT_NO_LAZY_FETCH="1"))
        self.assertEqual((read.returncode, read.stdout), (0, LEDGER[path]), read.stderr)
        # And through one process asked for many, as `tree_blobs` asks.
        other = "refs/remotes/origin/ledger:runs/a run with spaces/events.jsonl.gz"
        self.assertFalse(self.held(other))
        batch = subprocess.run(["git", "cat-file", "--batch"], cwd=self.clone, capture_output=True, timeout=PATIENCE,
                               input=(other + "\n").encode(), env=self.with_the_scripts_git(GIT_NO_LAZY_FETCH="1"))
        self.assertIn(LEDGER["runs/a run with spaces/events.jsonl.gz"], batch.stdout)

    def test_the_git_it_adds_is_git_in_every_other_way(self):
        added = self.github_path.read_text().split()
        self.assertEqual(added, [str(self.runner_temp / "publish-git")])
        shim = (Path(added[0]) / "git").read_text()
        self.assertEqual(shim.splitlines()[:2], ["#!/bin/sh", "unset GIT_NO_LAZY_FETCH"])
        self.assertRegex(shim.splitlines()[2], r'^exec "/[^"]*/git" "\$@"$')
        self.assertNotIn(str(self.runner_temp), shim.splitlines()[2])      # the real one, not itself
        env = self.with_the_scripts_git()
        self.assertEqual(self.git("rev-parse", "HEAD", cwd=self.clone, env=env), self.head)
        failed = self.git("rev-parse", "--verify", "--quiet", "refs/heads/nothing", cwd=self.clone, env=env, check=False)
        self.assertEqual(failed.returncode, 1)                              # and its exit code is git's

    def test_nothing_else_came(self):
        refs = self.git("for-each-ref", "--format=%(refname)", cwd=self.clone).splitlines()
        self.assertEqual(sorted(refs), ["refs/remotes/origin/ledger", "refs/tags/site-stable"])
        # One commit of each: no history of `main` or of the tag.
        for name, commit in (("head", self.head), ("promoted", self.promoted)):
            with self.subTest(commit=name):
                self.assertEqual(self.git("rev-list", "--count", commit, cwd=self.clone, env=self.offline()), "1")
        # No file the ledger held before and no longer lists.
        self.assertNotIn("a log since removed", self.all_content())
        self.assertNotIn("a file since removed", self.all_content())

    def test_the_ledgers_commits_and_directories_come_with_their_history_and_no_file_of_it(self):
        """The history is what lets git's server send `runs` as the small
        difference it keeps it as, which is what makes a path through it
        cheap to ask for (the script says how much)."""
        self.assertEqual(self.git("rev-list", "--count", self.ledger_tip, cwd=self.clone, env=self.offline()), "2")
        before = self.git("rev-parse", f"{self.ledger_tip}^", cwd=self.clone, env=self.offline())
        listed = self.git("ls-tree", "-r", "--name-only", before, cwd=self.clone, env=self.offline()).splitlines()
        self.assertEqual(sorted(listed), ["older.jsonl", "runs/r0/events.jsonl.gz"])
        for path in listed:
            with self.subTest(path=path):
                self.assertFalse(self.held(f"{before}:{path}"))
        self.assertNotIn("somebody's work", self.all_content())
        self.assertNotIn("between", self.all_content())
        self.assertNotIn("before", self.all_content())

    def all_content(self):
        """Every blob the clone holds, as text."""
        listed = self.git("cat-file", "--batch-all-objects", "--batch-check", cwd=self.clone, env=self.offline())
        blobs = [line.split()[0] for line in listed.splitlines() if line.split()[1] == "blob"]
        return "".join(self.read(blob, self.offline()).stdout.decode("utf-8", "replace") for blob in blobs)

    def test_the_short_id_stays_nine_characters(self):
        self.assertEqual(self.git("rev-parse", "--short", "HEAD", cwd=self.clone), self.head[:9])
        self.assertEqual(self.git("rev-parse", "--short", self.promoted, cwd=self.clone), self.promoted[:9])


class SparseSite(Fixture):
    sparse = True

    def test_both_lanes_have_their_reports_offline_without_the_evaluation_archive(self):
        self.assertEqual(self.ran.returncode, 0, self.ran.stderr)
        offline = {**self.offline(), "GIT_ALLOW_PROTOCOL": ""}
        lane = self.scratch / "stable"
        self.git("worktree", "add", "--quiet", "--detach", str(lane), self.promoted, cwd=self.clone, env=offline)
        self.addCleanup(self.git, "worktree", "remove", "--force", str(lane), cwd=self.clone)
        for tree, rev, report in ((self.clone, self.head, b"new report"), (lane, self.promoted, b"promoted report")):
            with self.subTest(rev=rev):
                self.assertEqual((tree / "docs/gene_screens/one.json").read_bytes(), report)
                self.assertFalse((tree / "docs/eval").exists())
                self.assertNotEqual(self.read(f"{rev}:docs/eval/old.xz", offline).returncode, 0)


class AnAnnotatedTag(Fixture):
    stable_tag = "annotated"

    def test_the_promoted_revision_is_the_commit_the_tag_names(self):
        self.assertEqual(self.ran.returncode, 0, self.ran.stderr)
        self.assertEqual(self.git("rev-parse", "refs/tags/site-stable^{commit}", cwd=self.clone), self.promoted)
        self.assertEqual(self.read(f"{self.promoted}:README.md", self.offline()).stdout, b"the promoted site\n")


class BeforeTheFirstPromotion(Fixture):
    stable_tag = None

    def test_no_tag_is_no_failure_and_the_ledger_still_comes(self):
        self.assertEqual(self.ran.returncode, 0, self.ran.stderr)
        self.assertIn("no site-stable tag: the stable lane follows head\n", self.ran.stdout)
        refs = self.git("for-each-ref", "--format=%(refname)", cwd=self.clone).splitlines()
        self.assertEqual(refs, ["refs/remotes/origin/ledger"])
        self.assertEqual(self.read("refs/remotes/origin/ledger:results.jsonl", self.offline()).stdout,
                         LEDGER["results.jsonl"])


class ARepositoryWithoutALedger(Fixture):
    with_ledger = False

    def test_it_says_so_and_fetches_the_rest(self):
        self.assertEqual(self.ran.returncode, 0, self.ran.stderr)
        self.assertIn("no ledger branch: the pages are published without the games\n", self.ran.stdout)
        refs = self.git("for-each-ref", "--format=%(refname)", cwd=self.clone).splitlines()
        self.assertEqual(refs, ["refs/tags/site-stable"])
        self.assertEqual(self.github_path.read_text().split(), [str(self.runner_temp / "publish-git")])


class ALedgerOfLogsAlone(Fixture):
    ledger = {path: content for path, content in LEDGER.items() if path.endswith("/events.jsonl.gz")}

    def test_a_list_of_nothing_does_not_fetch_everything(self):
        """`git fetch --stdin` with nothing on it fetches the remote's every
        branch. The script does not run it then."""
        self.assertEqual(self.ran.returncode, 0, self.ran.stderr)
        self.assertIn("ledger: 0 files fetched, 3 game logs left to be fetched when read\n", self.ran.stdout)
        refs = self.git("for-each-ref", "--format=%(refname)", cwd=self.clone).splitlines()
        self.assertEqual(sorted(refs), ["refs/remotes/origin/ledger", "refs/tags/site-stable"])


class TheWorkflowUsesIt(unittest.TestCase):
    def publish_job(self):
        text = WORKFLOW.read_text(encoding="utf-8")
        return text[text.index("\n  publish:\n"):]

    def test_the_publish_checks_out_one_commit_and_then_runs_the_script(self):
        job = self.publish_job()
        self.assertIn("      - uses: actions/checkout@v4\n"
                      "        with:\n"
                      "          ref: ${{ github.ref == 'refs/heads/main' && 'main' || github.sha }}\n"
                      + SPARSE, job)
        self.assertIn("      - name: Fetch what the two lanes read\n"
                      "        run: bash .github/scripts/publish-fetch.sh\n", job)
        qualification = WORKFLOW.with_name("wasm-qualify.yml").read_text(encoding="utf-8")
        self.assertIn("          ref: ${{ github.event.pull_request.head.sha || github.sha }}\n" + SPARSE, qualification)
        self.assertEqual(job.count("actions/checkout@"), 1)
        uncommented = "\n".join(line for line in job.splitlines() if not line.lstrip().startswith("#"))
        self.assertNotIn("fetch-depth", uncommented)
        self.assertNotRegex(uncommented, r"\bgit fetch\b")

    def test_it_runs_before_anything_that_reads_what_it_fetches(self):
        job = self.publish_job()
        fetch = job.index("      - name: Fetch what the two lanes read\n")
        for later in ("      - name: Resolve the two lanes\n", "      - name: Build the stable lane\n",
                      "      - name: Build the test lane\n"):
            with self.subTest(step=later.strip()):
                self.assertLess(fetch, job.index(later))
        # The stable lane is resolved from the tag this fetched.
        self.assertIn("git rev-parse --verify --quiet 'refs/tags/site-stable^{commit}'", job)

    def test_the_script_names_what_the_pages_read(self):
        """The ledger's ref as the page builders spell it, and the one kind
        of file left on the server."""
        script = SCRIPT.read_text(encoding="utf-8")
        self.assertIn('"+refs/heads/ledger:refs/remotes/origin/ledger"', script)
        self.assertIn(r"awk '!/\/events\.jsonl\.gz$/ {print $1}'", script)
        readers = [ROOT / "beta" / name for name in ("research_page.py", "elo_page.py", "home_rankings.py",
                                                     "general_page.py", "control_times.py", "self_play_hours.py")]
        refs = set()
        for reader in readers:
            refs.update(re.findall(r'"(refs/[^":]+):[^"]*"', reader.read_text(encoding="utf-8")))
        self.assertEqual(refs, {"refs/remotes/origin/ledger"})
        # The one large kind of file a page asks the ledger for is the kind
        # the script leaves to be fetched when read.
        self.assertIn('EVENTS_REF = "refs/remotes/origin/ledger:runs/{tag}/events.jsonl.gz"',
                      (ROOT / "beta" / "research_page.py").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
