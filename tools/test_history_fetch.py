#!/usr/bin/env python3
"""No job downloads every file of every branch to read history.

`fetch-depth: 0` asks actions/checkout for every branch and tag with its whole
history. One of those branches is the ledger, whose tip holds the game logs:
38 GB on 2026-12-15, and 6% more each week. A checkout of all of it was 192 to
599 s of jobs that were given ten and fifteen minutes; on 2026-12-13 the daily
release's `pick` job was cancelled inside it and nothing was released.

A job that needs the history rarely needs the files, and never those. This
holds every workflow to saying which files it leaves out (`filter:`), and the
four that were changed together to what was measured for each (#7709): what
the job reads, and that the checkout it now makes still has it.
"""

from __future__ import annotations

import contextlib
import io
import os
import re
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import conflict_hotspots  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
WORKFLOWS = ROOT / ".github" / "workflows"

#: No command here takes a second.
PATIENCE = 60


def uncommented(text: str) -> str:
    """A workflow without its comment lines: what GitHub runs."""
    return "\n".join(line for line in text.splitlines() if not line.lstrip().startswith("#")) + "\n"


def job(workflow: str, name: str) -> str:
    """One job of a workflow, as text. Indentation, not PyYAML: this suite
    runs wherever the repository is checked out."""
    text = uncommented((WORKFLOWS / workflow).read_text(encoding="utf-8"))
    start = text.index(f"\n  {name}:\n") + 1
    after = re.search(r"^  [A-Za-z0-9_-]+:\s*$", text[start + 1:].split("\n", 1)[1], flags=re.M)
    return text[start:] if after is None else text[start:start + 1 + len(text[start + 1:].split("\n", 1)[0]) + 1 + after.start()]


def checkouts(text: str) -> list[dict[str, str]]:
    """What each `actions/checkout` step of a workflow is given (`with:`)."""
    found = []
    lines = uncommented(text).splitlines()
    for index, line in enumerate(lines):
        if not re.search(r"\buses:\s*actions/checkout@", line):
            continue
        given: dict[str, str] = {}
        indent = None
        block = None
        for later in lines[index + 1:]:
            if not later.strip():
                continue
            depth = len(later) - len(later.lstrip())
            if indent is None:
                if later.strip() != "with:":
                    break
                indent = depth
                continue
            if depth <= indent:
                break
            # A multi-line sparse checkout is one input, including its exclusions.
            if block and depth > block[1]:
                given[block[0]] += later.strip() + "\n"
                continue
            key, _, value = later.strip().partition(":")
            block = (key.strip(), depth) if value.strip() == "|" else None
            given[key.strip()] = "" if block else value.strip()
        found.append(given)
    return found


def megabytes(limit: str) -> float:
    number, unit = re.fullmatch(r"blob:limit=(\d+)([kmg])", limit).groups()
    return int(number) * {"k": 1 / 1024, "m": 1, "g": 1024}[unit]


class NoCheckoutFetchesEveryFile(unittest.TestCase):
    def test_a_checkout_of_all_history_says_which_files_it_leaves_out(self):
        asked = 0
        for path in sorted(WORKFLOWS.glob("*.yml")):
            for given in checkouts(path.read_text(encoding="utf-8")):
                # An expression can select zero on one event (quality.yml
                # does so on manual runs). Only a fixed positive depth
                # guarantees a shallow checkout on every event.
                if re.fullmatch(r"[1-9]\d*", given.get("fetch-depth", "1")):
                    continue
                asked += 1
                with self.subTest(workflow=path.name):
                    self.assertRegex(
                        given.get("filter", ""), r"^blob:(none|limit=\d+[km])$",
                        f"{path.name} checks out every branch with every file: 38 GB and five to ten minutes "
                        "since the ledger's game logs. Name what it can do without (`filter: blob:none` for a "
                        "job that reads commits, `blob:limit=3m` for one that reads source files), or fetch "
                        "what it reads by name (.github/scripts/publish-fetch.sh).")
        self.assertGreaterEqual(asked, 7)          # the reader above still finds them

    def test_the_reader_reads_a_checkout_as_it_is_written(self):
        text = """
jobs:
  one:
    steps:
      - uses: actions/checkout@v4
      - name: Named
        uses: actions/checkout@v4
        with:
          # a comment is not a key
          fetch-depth: 0
          filter: blob:none
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0

          ref: ${{ github.sha }}
      - run: echo "fetch-depth: 0"
"""
        self.assertEqual(checkouts(text), [{}, {"fetch-depth": "0", "filter": "blob:none"},
                                           {"fetch-depth": "0", "ref": "${{ github.sha }}"}])
        self.assertEqual(megabytes("blob:limit=3m"), 3)
        self.assertEqual(megabytes("blob:limit=512k"), 0.5)


class WhatEachJobReads(unittest.TestCase):
    def test_release_and_promotion_use_commits_and_tags_without_a_working_tree(self):
        history = {"cat-file", "merge-base", "tag", "rev-parse"}
        for workflow, name, commands in (
                ("release-auto-daily.yml", "pick", history),
                ("to-prod-auto-6h.yml", "move-the-tag", history | {"push"}),
                ("to-prod-manual-only.yml", "move-the-tag", {"rev-parse", "tag", "push"})):
            with self.subTest(workflow=workflow):
                pick = job(workflow, name)
                self.assertEqual(checkouts(pick), [{
                    "fetch-depth": "0", "filter": "blob:none",
                    "sparse-checkout-cone-mode": "false", "sparse-checkout": "'!/*'",
                }])
                # A command reading file contents would fetch them on demand.
                self.assertEqual(set(re.findall(r"\bgit ([a-z-]+)", pick)), commands)
                self.assertNotIn("git cat-file -p", pick)
                self.assertNotIn("git cat-file blob", pick)

    def test_the_hotspot_check_asks_which_paths_merges_changed_and_reads_no_file(self):
        objective = job("census.yml", "objective")
        self.assertEqual(checkouts(objective), [{"fetch-depth": "0", "filter": "blob:none"}])
        self.assertIn("      - run: python3 tools/conflict_hotspots.py --check\n", objective)
        self.assertNotIn("--modes", objective)     # the half of the tool that does read files
        # The check as it runs, with every git command it starts written down.
        ran: list[list[str]] = []
        real = subprocess.run

        def recorded(argv, *args, **kwargs):
            ran.append([str(word) for word in argv])
            return real(argv, *args, **kwargs)

        conflict_hotspots.touched.cache_clear()
        conflict_hotspots.subprocess.run = recorded
        try:
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                conflict_hotspots.main(["--check"])
        finally:
            conflict_hotspots.subprocess.run = real
        git = [argv[3:] for argv in ran if argv[:2] == ["git", "-C"]]
        self.assertEqual(len(git), len(ran), ran[:3])
        self.assertTrue(git)
        for argv in git:
            # The newest merges by name, and the paths those merges changed:
            # commits and directories. Neither is a file's content.
            asked = tuple(argv[:len(conflict_hotspots.TOUCHED_BY)])
            if asked != conflict_hotspots.TOUCHED_BY:
                self.assertEqual([argv[0], argv[2]], ["log", "--format=%H"], argv)
            self.assertFalse(any(":" in word and not word.startswith("--") for word in argv), argv)

    def test_the_inventory_reads_the_files_branches_change_and_they_are_under_the_limit(self):
        report = job("stranded-work-report.yml", "report")
        given = checkouts(report)
        self.assertEqual(given, [{"fetch-depth": "0", "filter": "blob:limit=3m"}])
        limit = megabytes(given[0]["filter"]) * 1024 * 1024
        # What a branch's diff reads is the files it changed: source. Every
        # source file is held by the checkout, with room to grow; one that
        # outgrew the limit would be fetched at each diff that touches it,
        # one request a diff, and the limit is what to raise then.
        tracked = subprocess.run(["git", "-C", str(ROOT), "ls-files", "-z"], capture_output=True, timeout=PATIENCE)
        self.assertEqual(tracked.returncode, 0, tracked.stderr)
        source = [name for name in tracked.stdout.decode().split("\0")
                  if name.rsplit(".", 1)[-1] in conflict_hotspots.SOURCE_EXTENSIONS and (ROOT / name).is_file()]
        self.assertGreater(len(source), 500)
        largest = max(source, key=lambda name: (ROOT / name).stat().st_size)
        self.assertLess((ROOT / largest).stat().st_size, limit * 0.8,
                        f"{largest} is within a fifth of what stranded-work-report.yml's checkout leaves out")
        # The tool counts changed lines, which is what reads them.
        tool = (ROOT / "tools" / "stranded_work_report.py").read_text(encoding="utf-8")
        self.assertIn('git("diff", "--shortstat", f"origin/main...{name}")', tool)

    def test_the_qualification_fetches_what_a_lane_reads_and_one_commit_of_a_source_it_lacks(self):
        qualify = job("wasm-qualify.yml", "wasm-qualify")
        self.assertEqual(checkouts(qualify), [{
            "ref": "${{ github.event.pull_request.head.sha || github.sha }}",
            "sparse-checkout-cone-mode": "false", "sparse-checkout": "/*\n!/docs/eval/\n",
        }])
        self.assertNotIn("fetch-depth", qualify)
        checkout = qualify.index("- uses: actions/checkout@v4\n")
        fetch = qualify.index("        run: bash .github/scripts/publish-fetch.sh\n")
        resolve = qualify.index("      - name: Resolve the requested source\n")
        lane = qualify.index("./beta/publish.sh --commit")
        self.assertLess(checkout, fetch)
        self.assertLess(fetch, resolve)
        self.assertLess(resolve, lane)
        self.assertIn('            git fetch --no-tags --depth=1 origin "$wanted"\n', qualify)
        self.assertEqual(len(re.findall(r"\bgit fetch\b", qualify)), 1)


class ACheckoutWithoutTheFiles(unittest.TestCase):
    """The claims above, against git itself: a repository with merges, a
    release tag, an agent branch and a ledger of logs, cloned the two ways the
    jobs now clone."""

    @classmethod
    def setUpClass(cls):
        cls.scratch = Path(tempfile.mkdtemp(prefix="civvis-history-fetch-"))
        cls.addClassCleanup(shutil.rmtree, cls.scratch, ignore_errors=True)
        cls.env = {"PATH": os.environ["PATH"], "HOME": str(cls.scratch), "GIT_CONFIG_NOSYSTEM": "1",
                   "GIT_CONFIG_GLOBAL": os.devnull,
                   "GIT_AUTHOR_NAME": "history fetch test", "GIT_AUTHOR_EMAIL": "history@example.invalid",
                   "GIT_COMMITTER_NAME": "history fetch test", "GIT_COMMITTER_EMAIL": "history@example.invalid"}
        source = cls.scratch / "source"
        cls.git("init", "--quiet", "-b", "main", str(source), at=cls.scratch)
        cls.git("config", "uploadpack.allowFilter", "true", at=source)
        cls.git("config", "uploadpack.allowAnySHA1InWant", "true", at=source)

        def commit(files: dict, message: str) -> str:
            for name, content in files.items():
                (source / name).parent.mkdir(parents=True, exist_ok=True)
                (source / name).write_bytes(content if isinstance(content, bytes) else content.encode())
            cls.git("add", "--all", at=source)
            cls.git("commit", "--quiet", "-m", message, at=source)
            return cls.git("rev-parse", "HEAD", at=source)

        cls.first = commit({"src/lib.rs": "pub fn turn() {}\n", "web/app.js": "let a = 1;\n"}, "the first commit")
        cls.git("tag", "-a", "v0.7.0", "-m", "v0.7.0", at=source)
        cls.git("tag", "hotseat", at=source)
        for number in (1, 2):
            cls.git("checkout", "--quiet", "-b", f"task-{number}", at=source)
            commit({"src/lib.rs": f"pub fn turn() {{}}\n// task {number}\n", f"docs/note-{number}.md": "a note\n"}, f"task {number}")
            cls.git("checkout", "--quiet", "main", at=source)
            cls.git("merge", "--quiet", "--no-ff", "-m", f"task {number} (#{number})", f"task-{number}", at=source)
            cls.git("branch", "--quiet", "-D", f"task-{number}", at=source)
        cls.front = cls.git("rev-parse", "HEAD", at=source)
        cls.merges = cls.git("log", "--merges", "--format=%H", at=source).split()
        # Agent branches: one changes source, one adds a file over the limit as well.
        cls.git("checkout", "--quiet", "-b", "agent/m1/x/small-1", at=source)
        commit({"web/app.js": "let a = 1;\nlet b = 2;\nlet c = 3;\n"}, "a small change")
        cls.git("checkout", "--quiet", "-b", "agent/m1/x/large-2", "main", at=source)
        commit({"src/lib.rs": "pub fn turn() { /* edited */ }\n// task 2\n", "docs/evidence.bin": os.urandom(6000)}, "source, and evidence")
        # The ledger: a history of its own, a small file, and a log over the limit.
        cls.git("checkout", "--quiet", "--orphan", "ledger", at=source)
        cls.git("rm", "--quiet", "-rf", ".", at=source)
        commit({"results.jsonl": '{"game": 1}\n', "runs/g1/events.jsonl.gz": os.urandom(9000)}, "a game")
        cls.log = cls.git("rev-parse", "HEAD:runs/g1/events.jsonl.gz", at=source)
        cls.git("checkout", "--quiet", "main", at=source)
        cls.clones = {}
        for name, options in (("full", []), ("none", ["--filter=blob:none"]), ("limit", ["--filter=blob:limit=1k"])):
            cls.clones[name] = cls.scratch / name
            cls.git("clone", "--quiet", *options, source.as_uri(), str(cls.clones[name]), at=cls.scratch)
        # What each clone held as it was made, before any test asked it for more.
        cls.small = cls.git("rev-parse", "origin/ledger:results.jsonl", at=cls.clones["full"])
        cls.evidence = cls.git("rev-parse", "origin/agent/m1/x/large-2:docs/evidence.bin", at=cls.clones["full"])
        cls.old_source = cls.git("rev-parse", f"{cls.first}:src/lib.rs", at=cls.clones["full"])
        cls.at_first = {name: {blob for blob in (cls.log, cls.small, cls.evidence, cls.old_source) if cls.has(name, blob)}
                        for name in cls.clones}

    @classmethod
    def git(cls, *args, at, lazy=True, check=True):
        env = cls.env if lazy else {**cls.env, "GIT_NO_LAZY_FETCH": "1"}
        ran = subprocess.run(["git", *args], cwd=at, capture_output=True, text=True, env=env, timeout=PATIENCE)
        if check and ran.returncode:
            raise AssertionError(f"git {' '.join(args)} in {at.name}: {ran.stderr}")
        return ran.stdout.strip() if check else ran

    @classmethod
    def has(cls, clone: str, blob: str) -> bool:
        return cls.git("cat-file", "-e", blob, at=cls.clones[clone], lazy=False, check=False).returncode == 0

    def test_qualification_rejects_a_moved_checkout_but_allows_a_historical_engine(self):
        qualify = job("wasm-qualify.yml", "wasm-qualify")
        step = qualify.split("      - name: Resolve the requested source\n", 1)[1].split("\n      - ", 1)[0]
        script = textwrap.dedent(step.split("run: |\n", 1)[1])
        output = self.scratch / "qualified"

        def resolve(event, queued, source=""):
            output.write_text("")
            env = dict(self.env, GITHUB_EVENT_NAME=event, GITHUB_SHA=queued,
                       GITHUB_OUTPUT=str(output), QUAL_SOURCE_REF=source)
            return subprocess.run(["bash", "-c", script], env=env, cwd=self.clones["full"],
                                  text=True, capture_output=True, timeout=PATIENCE)

        moved = resolve("workflow_dispatch", self.first)
        self.assertNotEqual(moved.returncode, 0)
        self.assertIn("publisher checkout differs", moved.stdout)
        self.assertEqual(output.read_text(), "")
        for source in ("", self.first):
            result = resolve("workflow_dispatch", self.front, source)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(output.read_text().strip(), f"sha={source or self.front}")
        # A PR's event SHA is its merge commit. The checkout is the PR head.
        result = resolve("pull_request", self.first, self.first)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(output.read_text().strip(), f"sha={self.front}")

    def test_every_branch_tag_and_commit_is_there_and_the_logs_are_not(self):
        everything = self.git("rev-list", "--all", "--count", at=self.clones["full"])
        refs = self.git("for-each-ref", "--format=%(refname) %(objectname)", at=self.clones["full"])
        for name in ("none", "limit"):
            with self.subTest(clone=name):
                self.assertEqual(self.git("rev-list", "--all", "--count", at=self.clones[name], lazy=False), everything)
                self.assertEqual(self.git("for-each-ref", "--format=%(refname) %(objectname)", at=self.clones[name]), refs)
                self.assertNotIn(self.log, self.at_first[name])
        self.assertEqual(self.at_first["full"], {self.log, self.small, self.evidence, self.old_source})
        # Under the limit is held, over it is not; with no file, only what
        # the working tree is made of.
        self.assertEqual(self.at_first["limit"], {self.small, self.old_source})
        self.assertEqual(self.at_first["none"], set())

    def test_daily_release_uses_the_site_even_when_a_promotion_is_in_flight(self):
        """Execute the real picker with a site that can change between requests."""
        pick = textwrap.dedent(job("release-auto-daily.yml", "pick").split("        run: |\n", 1)[1])
        at = self.scratch / "daily"
        self.git("clone", "--filter=blob:none", "--no-checkout", (self.scratch / "source").as_uri(),
                 str(at), at=self.scratch)
        outgoing = self.merges[1]
        outputs, waits = self.scratch / "outputs", self.scratch / "waits"
        # No network or waiting. The fake site switches after two recorded
        # sleeps. The file works across curl's command substitutions.
        stubs = r"""
            curl() {
              local n
              n=$(wc -l < "$WAITS")
              if (( n < 2 )); then echo "$FIRST"; else echo "$LATER"; fi
            }
            sleep() { echo "$1" >> "$WAITS"; }
        """

        def run(first, later, event="schedule"):
            for path in (outputs, waits):
                path.write_text("")
            env = dict(self.env, GITHUB_OUTPUT=str(outputs), GITHUB_STEP_SUMMARY=os.devnull,
                       GIT_NO_LAZY_FETCH="1", GITHUB_EVENT_NAME=event, WAITS=str(waits),
                       FIRST='{"commit":"' + first + '"}', LATER='{"commit":"' + later + '"}')
            result = subprocess.run(["bash", "-c", stubs + pick], cwd=at, env=env,
                                    capture_output=True, text=True, timeout=PATIENCE)
            self.assertEqual(result.returncode, 0, result.stderr)
            decision = dict(line.split("=", 1) for line in outputs.read_text().splitlines())
            return decision, [int(n) for n in waits.read_text().split()]

        old = {"go": "true", "tag": "v0.7.1", "sha": outgoing}
        new = dict(old, sha=self.front)
        self.git("tag", "-f", "site-stable", self.front, at=at, lazy=False)
        self.assertEqual(run(outgoing, self.front), (new, [30, 30]))
        self.assertEqual(run(self.first, self.front), (new, [30, 30]))
        self.assertEqual(run(outgoing, self.front, "workflow_dispatch"), (old, []))
        self.assertEqual(run(self.front, outgoing), (new, []))
        # A tag alone must never be the source. A slow deploy leaves us with
        # the actual front page. An unreadable or unrelated page stops us.
        self.assertEqual(run(outgoing, outgoing), (old, [30] * 10))
        ledger = self.git("rev-parse", "origin/ledger", at=at)
        for unavailable in ("", "0" * 40, ledger):
            self.assertEqual(run(outgoing, unavailable)[0], {"go": "false"})
        for other in (self.first, ledger):
            self.git("tag", "-f", "site-stable", other, at=at)
            self.assertEqual(run(outgoing, self.front), (old, []))
        self.git("tag", "-d", "site-stable", at=at, lazy=False)
        self.assertEqual(run(outgoing, self.front), (old, []))
        self.assertEqual(run(self.first, outgoing), ({"go": "false"}, []))
        self.assertEqual(list(at.iterdir()), [at / ".git"])

    def test_what_the_release_asks_is_answered_from_the_commits(self):
        """Select a release and move a tag against the local fixture with no file blobs."""
        def asked(at):
            self.git("cat-file", "-e", f"{self.front}^{{commit}}", at=at, lazy=False)
            self.git("merge-base", "--is-ancestor", self.front, "origin/main", at=at, lazy=False)
            tags = self.git("tag", "--list", "v*", "--sort=-v:refname", at=at, lazy=False)
            held = self.git("rev-parse", "v0.7.0^{commit}", at=at, lazy=False)
            self.git("merge-base", "--is-ancestor", held, self.front, at=at, lazy=False)
            return tags, held
        source = self.scratch / "source"
        at = self.scratch / "pick"
        self.git("clone", "--filter=blob:none", "--no-checkout", source.as_uri(), str(at), at=self.scratch)
        # checkout@v4 writes the non-cone patterns before the first checkout.
        self.git("config", "core.sparseCheckout", "true", at=at)
        (at / ".git/info/sparse-checkout").write_text("!/*\n", encoding="utf-8")
        self.git("checkout", "--detach", "HEAD", at=at, lazy=False)
        self.assertEqual(list(at.iterdir()), [at / ".git"])
        self.assertEqual(asked(at), ("v0.7.0", self.first))
        self.assertEqual(asked(at), asked(self.clones["full"]))
        self.git("tag", "-f", "site-stable", self.front, at=at, lazy=False)
        self.git("push", "-f", source.as_uri(), "refs/tags/site-stable", at=at, lazy=False)
        self.assertEqual(self.git("rev-parse", "site-stable^{commit}", at=source), self.front)
        kinds = self.git("cat-file", "--batch-all-objects", "--batch-check=%(objecttype)", at=at, lazy=False)
        self.assertNotIn("blob", kinds.splitlines())

    def test_the_paths_a_merge_changed_are_read_from_its_directories(self):
        """`conflict_hotspots.touched` and `recent_merges`, as the tool asks."""
        def asked(clone):
            at = self.clones[clone]
            newest = self.git("log", "origin/main", "--format=%H", "-5", at=at, lazy=False).split()
            together = self.git(*conflict_hotspots.TOUCHED_BY, *self.merges, at=at, lazy=False)
            return newest, [self.git("show", "--name-only", "--format=", "-m", "--first-parent", sha, at=at, lazy=False)
                            for sha in self.merges], together
        newest, paths, together = asked("none")
        self.assertEqual(newest[0], self.front)
        self.assertEqual(paths, ["docs/note-2.md\nsrc/lib.rs", "docs/note-1.md\nsrc/lib.rs"])
        # `touched_by`, the one command the check asks for every merge at once.
        self.assertEqual([block.split() for block in together.split("\0")[1:]],
                         [[sha, *changed.split()] for sha, changed in zip(self.merges, paths)])
        self.assertEqual(asked("none"), asked("full"))
        # A file's content as it once was is another matter: not there, and
        # not asked for. (`--modes` asks, and is given it, a request a file.)
        self.assertNotIn(self.old_source, self.at_first["none"])
        self.assertEqual(self.git("show", f"{self.first}:src/lib.rs", at=self.clones["none"]), "pub fn turn() {}")

    def test_a_branchs_changed_lines_are_counted_from_files_under_the_limit(self):
        small = "origin/main...origin/agent/m1/x/small-1"
        large = "origin/main...origin/agent/m1/x/large-2"
        full = self.clones["full"]
        # Source alone: nothing is fetched to count it.
        counted = self.git("diff", "--shortstat", small, at=self.clones["limit"], lazy=False)
        self.assertEqual(counted, "1 file changed, 2 insertions(+)")
        self.assertEqual(counted, self.git("diff", "--shortstat", small, at=full))
        # A branch that also adds a file over the limit: fetched when the
        # diff reads it, and the count is the full checkout's.
        self.assertNotIn(self.evidence, self.at_first["limit"])
        self.assertEqual(self.git("diff", "--shortstat", large, at=self.clones["limit"]),
                         self.git("diff", "--shortstat", large, at=full))
        self.assertTrue(self.has("limit", self.evidence))
        self.assertFalse(self.has("limit", self.log))             # and still no log
        self.assertEqual(self.git("rev-list", "--count", "origin/main..origin/agent/m1/x/large-2", at=self.clones["limit"], lazy=False), "1")


if __name__ == "__main__":
    unittest.main()
