#!/usr/bin/env python3
"""The reaper removes finished task worktrees and nothing else, and the audit
looks outside them.

On 2026-08-18 it removed `civvis-spectator-src` — the tree the live civvis.ai
exhibition runs its supervisor from — and took the exhibition down. That tree
passed every check the reaper had: clean, idle, HEAD plainly on GitHub. It was
never a task worktree at all. `docs/SPECTATOR_DEPLOY.md` prescribes creating it
with `--detach`, so the shape that distinguishes it was already written down and
simply not consulted.

The second half is the blind spot found on 2026-08-22: the audit only ever
looked at REGISTERED WORKTREES, and every byte actually at risk that day was
outside one — 2,253 lines of operator scripts and the build-parity loop, in `~`
and in the loose non-git `~/civvis-*` directories, on no git object at all.
`LooseFilesAreScanned` is that hole, and each test below is one way the scan can
go quiet while work is lost.
"""

from __future__ import annotations

import io
import os
import shutil
import subprocess
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civvis_worktree_audit as audit  # noqa: E402


def run(*args, cwd=None):
    return subprocess.run(args, cwd=cwd, capture_output=True, text=True, check=True)


def a_repo_with(tmp: Path, worktrees: dict[str, str]) -> Path:
    """A real repo with a real remote and real worktrees, keyed name -> branch.

    A branch of `None` means detached, which is the case that mattered.
    """
    origin = tmp / "origin.git"
    run("git", "init", "--bare", "-q", str(origin))
    repo = tmp / "repo"
    run("git", "clone", "-q", str(origin), str(repo))
    run("git", "-C", str(repo), "config", "user.email", "t@example.com")
    run("git", "-C", str(repo), "config", "user.name", "t")
    (repo / "a.txt").write_text("one\n")
    run("git", "-C", str(repo), "add", "a.txt")
    run("git", "-C", str(repo), "commit", "-qm", "one")
    run("git", "-C", str(repo), "branch", "-M", "main")
    run("git", "-C", str(repo), "push", "-q", "-u", "origin", "main")
    for name, branch in worktrees.items():
        target = tmp / name
        if branch is None:
            run("git", "-C", str(repo), "worktree", "add", "-q", "--detach",
                str(target), "origin/main")
        else:
            run("git", "-C", str(repo), "worktree", "add", "-q", "-b", branch,
                str(target), "origin/main")
    return repo


class ItFindsTheCloneItRunsFrom(unittest.TestCase):
    """`--repo` defaulted to `~/CIVVIS`. On a machine whose clone has another
    name the documented `--reap` printed FETCH FAILED and reaped nothing."""

    def test_from_the_management_checkout_and_from_a_task_worktree(self):
        with TemporaryDirectory() as tmp:
            tmp = Path(tmp).resolve()
            repo = a_repo_with(tmp, {"civvis-task": "agent/m/a/task-1"})
            for tree in (repo, tmp / "civvis-task"):
                with self.subTest(run_from=tree.name):
                    (tree / "tools").mkdir(exist_ok=True)
                    script = tree / "tools" / "civvis_worktree_audit.py"
                    self.assertEqual(audit.default_repo(str(script)), str(repo))

    def test_outside_a_repository_it_keeps_the_old_default(self):
        import os
        with TemporaryDirectory() as tmp:
            script = Path(tmp).resolve() / "tools" / "civvis_worktree_audit.py"
            script.parent.mkdir()
            self.assertEqual(audit.default_repo(str(script)),
                             os.path.expanduser("~/CIVVIS"))

    def test_the_default_is_this_clone(self):
        """What a bare `civvis_worktree_audit.py --reap` now audits."""
        here = Path(__file__).resolve().parents[1]
        listed = run("git", "-C", str(here), "worktree", "list", "--porcelain").stdout
        self.assertEqual(audit.default_repo(),
                         listed.splitlines()[0].split(" ", 1)[1])
        self.assertTrue(Path(audit.default_repo(), ".git").exists())


class OnlyTaskWorktreesAreRemoved(unittest.TestCase):
    def reaped(self, repo: Path):
        with mock.patch.object(audit, "process_is_running_from", lambda p: False), \
             mock.patch.object(audit, "on_github", lambda repo, head: True):
            return audit.reap(str(repo), [], idle_minutes=0.0, apply=False)

    def test_a_detached_deploy_checkout_is_never_a_candidate(self):
        """The exact shape of `civvis-spectator-src`, and the exact outage."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"deploy": None})
            rows = self.reaped(repo)
            self.assertEqual(
                [r["path"] for r in rows], [],
                "a detached worktree is a deploy checkout, not finished task "
                "work; removing one took civvis.ai down",
            )

    def test_a_task_worktree_is_still_a_candidate(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"task": "agent/m/a/finished-thing"})
            rows = self.reaped(repo)
            self.assertEqual(len(rows), 1, rows)
            self.assertTrue(rows[0]["branch"].startswith("agent/"))

    def test_a_branch_that_is_not_agent_shaped_is_spared(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"other": "somebodys-deploy-branch"})
            self.assertEqual(self.reaped(repo), [])


class ARunningServiceIsNeverReaped(unittest.TestCase):
    def test_a_tree_a_process_runs_from_is_spared_whatever_its_branch(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"task": "agent/m/a/looks-finished"})
            with mock.patch.object(audit, "process_is_running_from", lambda p: True), \
                 mock.patch.object(audit, "on_github", lambda repo, head: True):
                rows = audit.reap(str(repo), [], idle_minutes=0.0, apply=False)
            self.assertEqual(rows, [], "a live service is not finished work")

    def test_being_unable_to_tell_means_not_removing(self):
        """`ps` or `lsof` failing must not read as 'nothing is running'."""
        def explode(*a, **k):
            raise OSError("no ps here")

        with mock.patch.object(audit.subprocess, "run", explode):
            self.assertTrue(audit.process_is_running_from("/tmp/anything"))

    def test_a_quiet_directory_is_reported_as_not_running(self):
        with TemporaryDirectory() as raw:
            self.assertFalse(audit.process_is_running_from(raw))


def a_loose_home(tmp: Path) -> Path:
    """A scan root shaped like this machine's: loose files and output dirs."""
    home = tmp / "home"
    (home / "civvis-logs").mkdir(parents=True)
    (home / "civvis-logs" / "runs").mkdir()
    (home / "civvis-tool.sh").write_text("#!/bin/zsh\necho hi\n")
    # ⚠ THE REGRESSION. An allowlist of .py/.sh/.rs/.lua/.js/.html/.md reported
    # the build-parity harness clean while sim.mjs, saveload.mjs and mapcheck.mjs
    # were on no git object anywhere.
    (home / "civvis-logs" / "sim.mjs").write_text("export const x = 1;\n")
    (home / "civvis-logs" / "run.log").write_text("noise\n")
    (home / "civvis-logs" / "ledger.jsonl.bak3").write_text("rotated\n")
    (home / "civvis-logs" / "runs" / "iter-1.json").write_text("{}\n")
    return home


class LooseFilesAreScanned(unittest.TestCase):
    """Work outside a worktree is the work this fleet actually loses."""

    def scan(self, repo: Path, home: Path, depth=0, rescue=False):
        return audit.loose_audit(str(repo), str(home), ["civvis-*"], depth,
                                 rescue, set())

    def stranded(self, rows):
        return {Path(r["path"]).name: r for r in rows
                if r["kind"] == "STRANDED-ON-DISK"}

    def test_an_mjs_beside_tracked_python_is_found(self):
        """The allowlist bug: .mjs is not a suffix anybody thought to list."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo, home = a_repo_with(tmp, {}), a_loose_home(tmp)
            found = self.stranded(self.scan(repo, home))
            self.assertIn("civvis-logs", found,
                          "a loose directory holding an untracked .mjs must be "
                          f"reported, got {found}")
            self.assertIn(".mjs", found["civvis-logs"]["detail"],
                          "the per-suffix breakdown is what makes an unexpected "
                          "file class visible without an allowlist")

    def test_a_log_file_is_not_a_finding(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo, home = a_repo_with(tmp, {}), a_loose_home(tmp)
            files = [f for r in self.scan(repo, home) for f in r.get("files", [])]
            self.assertFalse([f for f in files if f.endswith(".log")],
                             "run output is denied by suffix, or the signal "
                             "drowns: 5,150 of 5,313 findings were machine output")
            self.assertFalse([f for f in files if ".bak" in f],
                             "ledger.jsonl.bak3 is one rotation, not a new suffix")

    def test_the_depth_bound_is_reported_never_silent(self):
        """A bound nobody is told about is how a scan reports a clean lie."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo, home = a_repo_with(tmp, {}), a_loose_home(tmp)
            rows = self.scan(repo, home, depth=0)
            bounds = [r for r in rows if r["kind"] == "SCAN-BOUNDS"]
            self.assertTrue(bounds, f"the pruned depth must be printed, got {rows}")
            self.assertIn("director", bounds[0]["detail"])
            self.assertFalse(
                [f for r in rows for f in r.get("files", []) if "runs" in f],
                "depth 0 must not descend into runs/ — that is the bound",
            )

    def test_a_registered_worktree_is_left_to_the_other_half(self):
        """Its files are covered by reachability, a better question than this."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"civvis-task": "agent/m/a/thing"})
            (tmp / "civvis-task" / "untracked.py").write_text("x = 1\n")
            rows = audit.loose_audit(str(repo), str(tmp), ["civvis-*"], 0, False,
                                     {str(Path(tmp / "civvis-task").resolve())})
            self.assertFalse(self.stranded(rows),
                             f"a worktree must not be reported twice, got {rows}")

    def test_a_partial_clone_does_not_ask_github_about_each_file(self):
        """One question to the remote took over 75 s in the live checkout."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo, home = a_repo_with(tmp, {}), a_loose_home(tmp)
            asked = tmp / "asked"
            server = tmp / "upload-pack"
            server.write_text(f'#!/bin/sh\necho >> "{asked}"\nexec git-upload-pack "$@"\n')
            server.chmod(0o755)
            for key, value in (("remote.origin.promisor", "true"),
                               ("remote.origin.partialclonefilter", "blob:none"),
                               ("remote.origin.uploadpack", str(server))):
                run("git", "-C", str(repo), "config", key, value)
            unknown = tmp / "unknown.txt"
            unknown.write_text("in no git object\n")
            subprocess.run(["git", "-C", str(repo), "cat-file", "-e", "1" * 40],
                           capture_output=True)
            self.assertTrue(asked.exists(), "fixture: git asks by itself")
            asked.unlink()

            self.assertEqual(audit.stranded_blobs(str(repo), [str(unknown)]),
                             [str(unknown)])
            self.assertIn("civvis-logs", self.stranded(self.scan(repo, home)))
            self.assertFalse(asked.exists(), "the scan asked the remote")

    def test_a_slow_git_call_says_so(self):
        with TemporaryDirectory() as raw:
            repo = a_repo_with(Path(raw), {})
            for limit, said in ((0, True), (3600, False)):
                with mock.patch.object(audit, "SLOW_GIT_SECONDS", limit), \
                     mock.patch("sys.stderr", new_callable=io.StringIO) as err:
                    audit.git("rev-parse", "HEAD", repo=str(repo))
                self.assertEqual("SLOW: 0 s in git" in err.getvalue(), said)

    def test_a_batch_check_of_the_wrong_length_raises(self):
        """The second alignment guard: a short batch-check clears live files.

        `zip` stops at the shorter side, so a truncated read would silently drop
        the tail of the file list from the answer and report it as tracked.
        """
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {})
            for name in ("a", "b", "c"):
                (tmp / name).write_text(f"{name}\n")
            paths = [str(tmp / n) for n in ("a", "b", "c")]

            class ShortRead:
                stdout = "cafebabe missing\n"          # one line for three paths
                returncode = 0

            # hash-object answers correctly; only the batch-check is short, so
            # this pins the second guard and nothing else.
            three = "\n".join(["cafebabe"] * 3)
            with mock.patch.object(audit, "git", lambda *a, **k: three), \
                 mock.patch.object(audit.subprocess, "run",
                                   lambda *a, **k: ShortRead()):
                with self.assertRaisesRegex(RuntimeError, "batch-check returned"):
                    audit.stranded_blobs(str(repo), paths)

    def test_a_symlink_is_not_followed(self):
        """A link into a 179 GB run tree, or a loop, is not this scan's work."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {})
            loose = tmp / "civvis-links"
            loose.mkdir()
            (tmp / "elsewhere.rs").write_text("fn main() {}\n")
            (loose / "link.rs").symlink_to(tmp / "elsewhere.rs")
            rows = self.scan(repo, tmp, depth=1)
            self.assertFalse(
                [f for r in rows for f in r.get("files", []) if "link.rs" in f],
                "a symlink is a second name for a file, not a second file",
            )

    def test_a_nested_clone_is_not_this_repos_problem(self):
        """~/civvis-fleet/src is a second CIVVIS clone: 2,890 false alarms."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {})
            nested = tmp / "civvis-fleet"
            nested.mkdir()
            run("git", "init", "-q", str(nested / "src"))
            (nested / "src" / "only-here.rs").write_text("fn main() {}\n")
            # ⚠ depth=1, deliberately. At depth 0 the walk never reaches
            # `src/` at all and this test passes with the nested-repo check
            # deleted — it proved the bound, not the exclusion.
            rows = self.scan(repo, tmp, depth=1)
            self.assertFalse(
                [f for r in rows for f in r.get("files", []) if "only-here" in f],
                "a directory with its own .git is on GitHub through its own "
                "remote, not this one",
            )
            bounds = [r for r in rows if r["kind"] == "SCAN-BOUNDS"]
            self.assertTrue(bounds and "nested git repo" in bounds[0]["detail"],
                            f"the skipped clone must be counted, got {rows}")

    def test_a_nested_clone_at_the_scan_root_is_also_skipped(self):
        """The top-level loop has its own copy of the check; both must hold."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {})
            clone = tmp / "civvis-clone"
            run("git", "init", "-q", str(clone))
            (clone / "only-here.rs").write_text("fn main() {}\n")
            rows = self.scan(repo, tmp, depth=1)
            self.assertFalse(
                [f for r in rows for f in r.get("files", []) if "only-here" in f],
                "a scanned entry that is itself a clone belongs to its own remote",
            )

    def test_rescue_saves_the_bytes_outside_refs_heads_and_converges(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo, home = a_repo_with(tmp, {}), a_loose_home(tmp)
            origin = tmp / "origin.git"
            rows = self.scan(repo, home, rescue=True)
            self.assertTrue(all(r.get("saved") for r in self.stranded(rows).values()),
                            f"a rescue must report what it saved, got {rows}")
            refs = run("git", "-C", str(origin), "for-each-ref",
                       "--format=%(refname)").stdout.split()
            # ⚠ The production pre-push hook refuses any refs/heads/ name that is
            # not an agent branch, so a snapshot written there is silently
            # refused while the audit reports the files as saved.
            self.assertFalse([r for r in refs if r.startswith("refs/heads/wip")],
                             f"snapshots must not land under refs/heads: {refs}")
            ref = [r for r in refs if "stranded" in r]
            self.assertTrue(ref, f"expected a stranded ref, got {refs}")
            saved = run("git", "-C", str(origin), "show",
                        f"{ref[0]}:civvis-logs/sim.mjs").stdout
            self.assertIn("export const x = 1;", saved)
            # Hole 3 of the original sweep was "it could only report". If the
            # scan cannot go quiet, the 15-minute log is the thing nobody reads.
            self.assertFalse(self.stranded(self.scan(repo, home)),
                             "a rescued file must stop being reported")

    def test_a_failed_push_reads_as_not_rescued(self):
        """`hash-object -w` has already written the blobs locally by then."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo, home = a_repo_with(tmp, {}), a_loose_home(tmp)
            with mock.patch.object(audit, "push_wip", lambda *a, **k: False):
                rows = self.scan(repo, home, rescue=True)
            for row in self.stranded(rows).values():
                self.assertIsNone(row["saved"])
                self.assertIn("NOT RESCUED", row["detail"])

    def test_a_short_hash_object_read_raises_rather_than_mispairing(self):
        """Alignment is the contract: a silent slip clears the wrong file."""
        with TemporaryDirectory() as raw:
            repo = a_repo_with(Path(raw), {})
            with mock.patch.object(audit, "git", lambda *a, **k: "deadbeef"):
                # ⚠ Match the MESSAGE. Both guards raise RuntimeError, so a bare
                # assertRaises passes with either one deleted and neither is
                # tested.
                with self.assertRaisesRegex(RuntimeError, "hash-object returned"):
                    audit.stranded_blobs(str(repo), ["/a", "/b", "/c"])


class ARescueNamesNobody(unittest.TestCase):
    """A rescue is pushed to a public remote: its ref's name, its commit
    message and the loose bytes it carries are read by anybody.

    Measured 2026-12-12 on the real remote: the stranded ref of one machine
    held 298 commits, every message quoted its home directory and 45 of its
    546 files named its account; and a worktree still sitting on a branch
    from before machine IDs were made neutral was rescued under that name.
    """

    def setUp(self):
        import test_no_personal_information as rules
        self.rules = rules
        self.old_machine = rules.FLEET + "-mbp-m5-max-128"

    def refused(self, data) -> list:
        data = data.encode() if isinstance(data, str) else data
        return [label for _, label in self.rules.findings(data)]

    def test_a_retired_machine_id_is_swapped_and_every_other_branch_is_kept(self):
        old = f"agent/{self.old_machine}/claude-04/rival-war-pace-20261101T000000Z-ab12"
        shown = audit.public_branch(old)
        self.assertEqual(shown, "agent/mbp-m5-max-128/claude-04/rival-war-pace-20261101T000000Z-ab12")
        for branch in ("agent/mbp-m5-max-128/claude/x-20261212T000000Z-ab12", "main", "HEAD",
                       "detached/0123456789ab", "stranded/mbp-m5-max-128", "agent/x"):
            with self.subTest(branch=branch):
                self.assertEqual(audit.public_branch(branch), branch)

    def test_an_agent_id_that_spells_a_name_is_swapped_as_well(self):
        old = f"agent/mbp-m5-max-128/claude-{self.rules.GIVEN}-61/no-wonder-on-a-reef-20261212T060632Z-7ca9"
        shown = audit.public_branch(old)
        self.assertEqual(len(shown), len(old))
        self.assertFalse(self.refused(shown), shown)
        self.assertTrue(shown.startswith("agent/mbp-m5-max-128/claude-"))
        self.assertTrue(shown.endswith("-61/no-wonder-on-a-reef-20261212T060632Z-7ca9"))

    def test_a_table_that_cannot_be_read_costs_the_name_never_the_rescue(self):
        import civvis_collab

        def broken(machine):
            raise RuntimeError("no table")

        old = f"agent/{self.old_machine}/claude-04/task"
        with mock.patch.object(civvis_collab, "retired_machine", broken):
            shown = audit.public_branch(old)
        self.assertRegex(shown, r"^agent/host-[0-9a-f]{10}/claude-04/task$")
        self.assertFalse(self.refused(shown))

    def test_a_worktree_on_an_old_branch_is_rescued_under_the_canonical_name(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            branch = f"agent/{self.old_machine}/claude-04/task-20261101T000000Z-ab12"
            repo = a_repo_with(tmp, {"tree": branch})
            (tmp / "tree" / "b.txt").write_text("uncommitted\n")
            rows = audit.audit(str(repo), 30, True)
            dirty = [r for r in rows if r["kind"].startswith("DIRTY")]
            self.assertTrue(dirty and dirty[0]["saved"], rows)
            self.assertFalse(self.refused(dirty[0]["detail"]), dirty[0]["detail"])
            refs = run("git", "-C", str(tmp / "origin.git"), "for-each-ref",
                       "--format=%(refname)").stdout.split()
            self.assertIn("refs/civvis/wip/agent/mbp-m5-max-128/claude-04/task-20261101T000000Z-ab12", refs)
            self.assertFalse([ref for ref in refs if self.refused(ref)], refs)
            # The local mirror is what `on_github` reads: same name, same commit.
            self.assertTrue(audit.on_github(str(repo), dirty[0]["saved"]))

    def test_a_loose_file_is_published_without_the_name_and_still_converges(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {})
            # A scan root shaped like a home directory, named as one was.
            home = tmp / "Users" / self.old_machine
            home.mkdir(parents=True)
            script = f"#!/bin/zsh\ncd /Users/{self.old_machine}/CIVVIS && cargo test\n"
            (home / "civvis-tool.sh").write_text(script)
            (home / "civvis-plain.txt").write_text("names nobody\n")
            scan = lambda rescue: audit.loose_audit(  # noqa: E731
                str(repo), str(home), ["civvis-*"], 0, rescue, set())
            rows = [r for r in scan(True) if r["kind"] == "STRANDED-ON-DISK"]
            self.assertTrue(rows and all(r.get("saved") for r in rows), rows)
            self.assertIn("2 file(s)", rows[0]["detail"])
            origin = str(tmp / "origin.git")
            ref = [r for r in run("git", "-C", origin, "for-each-ref",
                                  "--format=%(refname)").stdout.split() if "stranded" in r][0]
            saved = run("git", "-C", origin, "show", f"{ref}:civvis-tool.sh").stdout
            self.assertFalse(self.refused(saved), saved)
            self.assertEqual(len(saved), len(script))
            self.assertTrue(saved.endswith("/CIVVIS && cargo test\n"))
            self.assertEqual(run("git", "-C", origin, "show", f"{ref}:civvis-plain.txt").stdout,
                             "names nobody\n")
            message = run("git", "-C", origin, "log", "-1", "--format=%B", ref).stdout
            self.assertFalse(self.refused(message), message)
            self.assertIn("2 file(s)", message)
            # The file's own bytes are still what the next scan looks for.
            self.assertFalse([r for r in scan(False) if r["kind"] == "STRANDED-ON-DISK"],
                             "a rescued file must stop being reported")

    def test_a_rewrite_that_cannot_run_still_saves_the_bytes(self):
        import impersonal

        def broken(*args):
            raise RuntimeError("no rewrite")

        with mock.patch.object(impersonal, "transformed", broken), \
             mock.patch.object(sys, "stderr"):
            self.assertEqual(audit.public_bytes("x.sh", b"as it is\n"), b"as it is\n")


class ASnapshotHoldsWorkAndNotBuilds(unittest.TestCase):
    """2026-12-23: a worktree's `target-dbg/` made its snapshot 1.23 GiB, two
    files of it over GitHub's limit. It could never be pushed, the source beside
    it was never saved, and every sweep spent ten minutes finding that out."""

    def with_new_files(self, tmp: Path, branches: list[str | None]) -> Path:
        repo = a_repo_with(tmp, {f"tree{i}": branch for i, branch in enumerate(branches)})
        for i in range(len(branches)):
            (tmp / f"tree{i}" / "new.py").write_text(f"print({i})\n")
        return repo

    def files(self, tmp: Path, sha: str) -> set[str]:
        return set(run("git", "-C", str(tmp / "origin.git"), "ls-tree", "-r",
                       "--name-only", sha).stdout.split("\n")) - {""}

    def test_build_output_and_files_github_refuses_stay_behind_and_are_named(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = self.with_new_files(tmp, ["agent/m/a/task"])
            tree = tmp / "tree0"
            built = tree / "target-dbg" / "debug" / "deps"
            built.mkdir(parents=True)
            (tree / "target-dbg" / audit.BUILD_TAG).write_text("Signature: 8a477f597d28d172789f06886806bc55\n")
            (built / "libcivvis.rlib").write_text("object code\n")
            (tree / "a.txt").write_text("edited\n")
            (tree / "notes with space").mkdir()
            (tree / "notes with space" / "caf\u00e9.md").write_text("work\n")
            (tree / "huge.bin").write_bytes(b"0" * 2000)
            with mock.patch.object(audit, "SNAPSHOT_MAX_BYTES", 1000):
                rows = audit.audit(str(repo), 30, True)
            saved = rows[0]["saved"]
            self.assertTrue(saved, rows)
            shown = run("git", "-C", str(tmp / "origin.git"), "-c", "core.quotePath=false",
                        "ls-tree", "-r", "--name-only", saved).stdout.splitlines()
            self.assertEqual(sorted(shown), ["a.txt", "new.py", "notes with space/caf\u00e9.md"])
            self.assertEqual(run("git", "-C", str(repo), "show", f"{saved}:a.txt").stdout, "edited\n")
            message = run("git", "-C", str(repo), "log", "-1", "--format=%B", saved).stdout
            self.assertIn("  target-dbg/\n", message)
            self.assertIn("  huge.bin\n", message)
            self.assertNotIn("libcivvis", message)
            # The agent's own index is as it was.
            self.assertIn("?? new.py", run("git", "-C", str(tree), "status", "--porcelain").stdout)

    def test_a_deleted_file_is_deleted_in_the_snapshot(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = self.with_new_files(tmp, ["agent/m/a/task"])
            (tmp / "tree0" / "a.txt").unlink()
            rows = audit.audit(str(repo), 30, True)
            self.assertEqual(self.files(tmp, rows[0]["saved"]), {"new.py"})

    def test_two_detached_worktrees_do_not_replace_each_other(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = self.with_new_files(tmp, [None, None])
            rows = [r for r in audit.audit(str(repo), 30, True) if r["kind"].startswith("DIRTY")]
            self.assertEqual(len(rows), 2)
            refs = dict(reversed(line.split()) for line in run(
                "git", "-C", str(tmp / "origin.git"), "for-each-ref",
                "--format=%(objectname) %(refname)", "refs/civvis/wip").stdout.splitlines())
            self.assertEqual(set(refs.values()), {r["saved"] for r in rows})
            for row in rows:
                # The report names the ref that holds it.
                name = row["detail"].split("-> ")[1]
                self.assertEqual(refs[name], row["saved"], row["detail"])
            self.assertNotIn("refs/civvis/wip/HEAD", refs)
            # The next sweep writes the same two.
            audit.audit(str(repo), 30, True)
            again = run("git", "-C", str(tmp / "origin.git"), "for-each-ref",
                        "--format=%(refname)", "refs/civvis/wip").stdout.split()
            self.assertEqual(sorted(again), sorted(refs))

    def test_an_unchanged_tree_is_pushed_once(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = self.with_new_files(tmp, ["agent/m/a/task"])
            tree = tmp / "tree0"
            first = audit.audit(str(repo), 30, True)[0]["saved"]
            with mock.patch.object(audit, "push_wip_all", side_effect=lambda _, wanted: self.assertFalse(wanted) or set()):
                self.assertEqual(audit.audit(str(repo), 30, True)[0]["saved"], first)
            # A changed file, a new HEAD under the same files, and a snapshot
            # gone from the remote are each saved again.
            (tree / "new.py").write_text("print('more')\n")
            second = audit.audit(str(repo), 30, True)[0]["saved"]
            self.assertNotEqual(second, first)
            run("git", "-C", str(tree), "commit", "-q", "--allow-empty", "-m", "on")
            third = audit.audit(str(repo), 30, True)[0]["saved"]
            self.assertNotEqual(third, second)
            ref = "refs/civvis/wip/agent/m/a/task"
            run("git", "-C", str(tmp / "origin.git"), "update-ref", "-d", ref)
            saved = audit.audit(str(repo), 30, True)[0]["saved"]
            held = run("git", "-C", str(tmp / "origin.git"), "rev-parse", ref).stdout.strip()
            self.assertEqual(held, saved)

    def test_a_saved_tree_keeps_its_snapshot_and_its_unpushed_commit(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = self.with_new_files(tmp, ["agent/m/a/task"])
            tree = tmp / "tree0"
            run("git", "-C", str(tree), "commit", "-q", "--allow-empty", "-m", "local only")
            ref = "refs/civvis/wip/agent/m/a/task"
            first = audit.audit(str(repo), 30, True)
            # As when another clone saved it: the remote has it, this one no ref.
            run("git", "-C", str(repo), "update-ref", "-d", ref)
            again = audit.audit(str(repo), 30, True)
            for rows in (first, again):
                self.assertEqual([r["kind"] for r in rows], ["DIRTY-ACTIVE"])
            held = run("git", "-C", str(tmp / "origin.git"), "rev-parse", ref).stdout.strip()
            self.assertEqual({held}, {first[0]["saved"], again[0]["saved"]})
            head = run("git", "-C", str(tree), "rev-parse", "HEAD").stdout.strip()
            self.assertTrue(audit.on_github(str(repo), head))

    def test_every_tree_goes_in_one_push(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = self.with_new_files(tmp, [f"agent/m/a/task{i}" for i in range(4)])
            real, pushes = subprocess.run, []

            def counted(args, *rest, **kw):
                if "push" in args:
                    pushes.append(args)
                return real(args, *rest, **kw)

            with mock.patch.object(audit.subprocess, "run", counted):
                rows = audit.audit(str(repo), 30, True)
            self.assertEqual(len(pushes), 1)
            self.assertTrue(all(r["saved"] for r in rows), rows)

    def test_one_refused_tree_does_not_stop_the_others(self):
        """Refused by GitHub, or by the pre-push hook, which stops the whole push."""
        refuse = {
            "origin.git/hooks/update": '#!/bin/sh\ncase "$1" in *task1) exit 1;; esac\n',
            "repo/.git/hooks/pre-push": "#!/bin/sh\n! grep -q task1\n",
        }
        for where, script in refuse.items():
            with self.subTest(where), TemporaryDirectory() as raw:
                tmp = Path(raw)
                repo = self.with_new_files(tmp, [f"agent/m/a/task{i}" for i in range(4)])
                (tmp / where).parent.mkdir(exist_ok=True)
                (tmp / where).write_text(script)
                (tmp / where).chmod(0o755)
                rows = {r["branch"][-1]: r for r in audit.audit(str(repo), 30, True)}
                self.assertEqual({k for k, r in rows.items() if r["saved"]}, {"0", "2", "3"})
                self.assertIn("NOT SNAPSHOTTED", rows["1"]["detail"])
                held = run("git", "-C", str(repo), "ls-remote", "origin", "refs/civvis/wip/*").stdout
                self.assertEqual({line.split()[0] for line in held.splitlines()},
                                 {r["saved"] for r in rows.values() if r["saved"]})

    def test_what_was_left_out_is_part_of_what_was_saved(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = self.with_new_files(tmp, ["agent/m/a/task"])
            first = audit.audit(str(repo), 30, True)[0]["saved"]
            (tmp / "tree0" / "huge.bin").write_bytes(b"0" * 2000)
            with mock.patch.object(audit, "SNAPSHOT_MAX_BYTES", 1000):
                second = audit.audit(str(repo), 30, True)[0]["saved"]
            self.assertNotEqual(first, second)
            message = run("git", "-C", str(repo), "log", "-1", "--format=%B", second).stdout
            self.assertIn("  huge.bin\n", message)

    def test_the_agents_index_only_says_which_files_to_read(self):
        """Staged, half staged, unstaged by hand, conflicted, or no index at
        all: the snapshot is the files on disk."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = self.with_new_files(tmp, ["agent/m/a/task"])
            tree = tmp / "tree0"
            index = Path(run("git", "-C", str(tree), "rev-parse", "--path-format=absolute",
                             "--git-path", "index").stdout.strip())

            def saved() -> dict[str, str]:
                sha = audit.audit(str(repo), 30, True)[0]["saved"]
                return {name: run("git", "-C", str(repo), "show", f"{sha}:{name}").stdout
                        for name in self.files(tmp, sha)}

            run("git", "-C", str(tree), "add", "new.py")
            (tree / "new.py").write_text("print('later')\n")
            on_disk = {"a.txt": "one\n", "new.py": "print('later')\n"}
            self.assertEqual(saved(), on_disk)
            run("git", "-C", str(tree), "rm", "-q", "--cached", "a.txt")
            before = index.read_bytes()
            self.assertEqual(saved(), on_disk)
            self.assertEqual(index.read_bytes(), before, "the agent's index is untouched")
            # A conflict leaves three entries for one file.
            blob = run("git", "-C", str(tree), "hash-object", "-w", "new.py").stdout.strip()
            subprocess.run(["git", "-C", str(tree), "update-index", "--index-info"], text=True,
                           input="".join(f"100644 {blob} {stage}\ta.txt\n" for stage in (1, 2, 3)),
                           check=True)
            (tree / "a.txt").write_text("<<<<<<< ours\n")
            on_disk["a.txt"] = "<<<<<<< ours\n"
            self.assertEqual(saved(), on_disk)
            index.unlink()
            self.assertEqual(saved(), on_disk)

    def test_a_listing_that_fails_is_no_rescue(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = self.with_new_files(tmp, ["agent/m/a/task"])
            with mock.patch.object(audit, "untracked_work", return_value=None):
                rows = audit.audit(str(repo), 30, True)
            self.assertIsNone(rows[0]["saved"])
            self.assertIn("NOT SNAPSHOTTED", rows[0]["detail"])


class TheStrandedChainIsTheRemotes(unittest.TestCase):
    """Each rescue of loose files is a child of the one before it, and the ref
    is pushed with `--force`. The parent has to be what the remote holds: a
    clone that chains onto its own last push puts that push back."""

    LABEL = "shared-label"

    def a_second_clone(self, tmp: Path) -> Path:
        other = tmp / "other"
        run("git", "clone", "-q", str(tmp / "origin.git"), str(other))
        run("git", "-C", str(other), "config", "user.email", "t@example.com")
        run("git", "-C", str(other), "config", "user.name", "t")
        return other

    def rescue(self, repo: Path, home: Path, name: str, text: str):
        home.mkdir(exist_ok=True)
        (home / name).write_text(text)
        saved = audit.rescue_loose(str(repo), str(home), [str(home / name)], self.LABEL)
        self.assertTrue(saved, f"{name} was not rescued")
        return saved

    def chain(self, tmp: Path) -> list[str]:
        return run("git", "-C", str(tmp / "origin.git"), "rev-list",
                   f"refs/civvis/wip/stranded/{self.LABEL}").stdout.split()

    def test_two_clones_with_one_label_add_to_one_chain(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {})
            other = self.a_second_clone(tmp)
            first = self.rescue(repo, tmp / "home-a", "civvis-a.txt", "from the first clone\n")
            second = self.rescue(other, tmp / "home-b", "civvis-b.txt", "from the second clone\n")
            third = self.rescue(repo, tmp / "home-a", "civvis-c.txt", "the first clone again\n")
            # Before: the second clone had never seen the ref, so its rescue
            # was a root commit and its push dropped the first clone's.
            self.assertEqual(self.chain(tmp), [third, second, first])
            shown = run("git", "-C", str(tmp / "origin.git"), "show",
                        f"{first}:civvis-a.txt").stdout
            self.assertEqual(shown, "from the first clone\n")

    def test_a_chain_replaced_on_the_remote_is_not_put_back(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {})
            origin = str(tmp / "origin.git")
            before = self.rescue(repo, tmp / "home-a", "civvis-a.txt", "one\n")
            # The remote's chain is written again (same tree, another message).
            tree = run("git", "-C", origin, "rev-parse", f"{before}^{{tree}}").stdout.strip()
            again = subprocess.run(
                ["git", "-C", origin, "-c", "user.name=t", "-c", "user.email=t@example.com",
                 "commit-tree", tree, "-m", "the same files, said another way"],
                capture_output=True, text=True, check=True).stdout.strip()
            run("git", "-C", origin, "update-ref",
                f"refs/civvis/wip/stranded/{self.LABEL}", again)
            after = self.rescue(repo, tmp / "home-a", "civvis-b.txt", "two\n")
            self.assertEqual(self.chain(tmp), [after, again])

    def test_a_ref_the_remote_does_not_hold_yet_is_still_started(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {})
            self.assertFalse(audit.fetch_wip(str(repo), f"stranded/{self.LABEL}"))
            first = self.rescue(repo, tmp / "home-a", "civvis-a.txt", "one\n")
            self.assertEqual(self.chain(tmp), [first])


class ASettledPullRequestShortensTheClock(unittest.TestCase):
    """The merged/closed-PR fast path, and every way it must decline.

    Measured on `mbp-m5-max-128` on 2026-09-01: 47 registered worktrees on
    already MERGED or CLOSED branches held 143 GB of `target/`, because the
    hourly job's 24-hour idle window never catches up with ~10 new worktrees a
    day. A settled pull request is GitHub's own statement that the task is
    over, so such a tree may go after SETTLED_PR_IDLE_MINUTES instead — with
    `gh` silent or doubtful, behaviour must be byte-for-byte the old one.
    """

    def reap(self, repo, *, apply=False, settled=None, idle_minutes=1440,
             settled_idle=60, idle_for_minutes=90.0):
        with mock.patch.object(audit, "process_is_running_from", lambda p: False), \
             mock.patch.object(audit, "on_github", lambda repo, head: True), \
             mock.patch.object(audit, "newest_edit",
                               lambda p: audit.time.time() - idle_for_minutes * 60), \
             mock.patch.object(audit, "branch_pr_settled_heads",
                               lambda repo, branch: settled):
            return audit.reap(str(repo), [], idle_minutes=idle_minutes,
                              apply=apply, settled_idle_minutes=settled_idle)

    def test_a_settled_pr_is_reaped_inside_the_general_window(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"task": "agent/m/a/settled-thing"})
            head = run("git", "-C", str(tmp / "task"), "rev-parse",
                       "HEAD").stdout.strip()
            rows = self.reap(repo, settled=[head])
            self.assertEqual(len(rows), 1, rows)
            self.assertIn("PR settled", rows[0]["why"],
                          "the log must say WHY the short window applied")

    def test_no_answer_from_gh_means_todays_behaviour_exactly(self):
        """gh missing, erroring, no PR, or an OPEN PR all return None."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"task": "agent/m/a/no-answer"})
            self.assertEqual(self.reap(repo, settled=None), [],
                             "without a positive settled answer the general "
                             "idle window stands")

    def test_the_short_window_is_still_a_window(self):
        """A settled PR does not excuse a tree edited minutes ago."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"task": "agent/m/a/still-warm"})
            head = run("git", "-C", str(tmp / "task"), "rev-parse",
                       "HEAD").stdout.strip()
            self.assertEqual(
                self.reap(repo, settled=[head], idle_for_minutes=5.0), [],
                "an agent may still be sitting in the tree")

    def test_gh_is_not_asked_once_the_general_window_has_passed(self):
        """The fast path must add zero API calls to the already-eligible case."""
        def explode(repo, branch):
            raise AssertionError("gh must not be consulted past --idle-minutes")

        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"task": "agent/m/a/long-idle"})
            with mock.patch.object(audit, "process_is_running_from",
                                   lambda p: False), \
                 mock.patch.object(audit, "on_github", lambda repo, head: True), \
                 mock.patch.object(audit, "newest_edit", lambda p: 0.0), \
                 mock.patch.object(audit, "branch_pr_settled_heads", explode):
                rows = audit.reap(str(repo), [], idle_minutes=1440, apply=False)
            self.assertEqual(len(rows), 1, rows)
            self.assertNotIn("PR settled", rows[0]["why"])

    def test_apply_deletes_the_branch_only_when_the_pr_head_matches(self):
        """The tip a settled PR holds at refs/pull/N/head may go; a tip the PR
        never saw may be local-only work and keeps its name."""
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"task": "agent/m/a/tip-matches"})
            head = run("git", "-C", str(tmp / "task"), "rev-parse",
                       "HEAD").stdout.strip()
            rows = self.reap(repo, apply=True, settled=[head])
            self.assertEqual([r["removed"] for r in rows], [True], rows)
            self.assertFalse((tmp / "task").is_dir())
            heads = run("git", "-C", str(repo), "for-each-ref",
                        "--format=%(refname:short)", "refs/heads").stdout.split()
            self.assertNotIn("agent/m/a/tip-matches", heads,
                             "a tip the PR holds forever needs no local name")

    def test_a_locked_tree_stays_and_is_not_called_removed(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"task": "agent/m/a/locked"})
            head = run("git", "-C", str(tmp / "task"), "rev-parse",
                       "HEAD").stdout.strip()
            run("git", "-C", str(repo), "worktree", "lock", str(tmp / "task"))
            rows = self.reap(repo, apply=True, settled=[head])
            self.assertEqual([r["removed"] for r in rows], [False], rows)
            self.assertTrue((tmp / "task").is_dir())
            heads = run("git", "-C", str(repo), "for-each-ref",
                        "--format=%(refname:short)", "refs/heads").stdout.split()
            self.assertIn("agent/m/a/locked", heads)

    def test_apply_keeps_a_branch_whose_tip_the_pr_never_saw(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"task": "agent/m/a/tip-differs"})
            rows = self.reap(repo, apply=True, settled=["f" * 40])
            self.assertEqual([r["removed"] for r in rows], [True], rows)
            self.assertFalse((tmp / "task").is_dir(),
                             "the worktree and its target/ still go")
            heads = run("git", "-C", str(repo), "for-each-ref",
                        "--format=%(refname:short)", "refs/heads").stdout.split()
            self.assertIn("agent/m/a/tip-differs", heads,
                          "a tip no settled PR preserves must keep its branch")


class SettledHeadsAreEstablishedConservatively(unittest.TestCase):
    """`branch_pr_settled_heads` answers None on every doubt, and doubt is the
    default: the fast path may only ever fire on a positive `gh` answer."""

    def with_gh_saying(self, stdout, returncode=0):
        class Answer:
            pass

        answer = Answer()
        answer.stdout = stdout
        answer.returncode = returncode
        with mock.patch.object(audit.shutil, "which", lambda n: "/usr/bin/gh"), \
             mock.patch.object(audit.subprocess, "run", lambda *a, **k: answer):
            return audit.branch_pr_settled_heads("/repo", "agent/m/a/x")

    def test_every_pr_settled_yields_their_heads(self):
        self.assertEqual(
            self.with_gh_saying(
                '[{"state": "MERGED", "headRefOid": "aaa"},'
                ' {"state": "CLOSED", "headRefOid": "bbb"}]'),
            ["aaa", "bbb"])

    def test_one_open_pr_blocks_the_fast_path(self):
        self.assertIsNone(
            self.with_gh_saying(
                '[{"state": "MERGED", "headRefOid": "aaa"},'
                ' {"state": "OPEN", "headRefOid": "bbb"}]'),
            "an open PR is a task still in play, whatever the mtime says")

    def test_no_pr_at_all_is_not_settled(self):
        self.assertIsNone(self.with_gh_saying("[]"),
                          "a branch that never shipped waits the full window")

    def test_a_gh_error_is_not_settled(self):
        self.assertIsNone(self.with_gh_saying("", returncode=1))

    def test_garbage_json_is_not_settled(self):
        self.assertIsNone(self.with_gh_saying("not json"))

    def test_no_gh_binary_is_not_settled(self):
        with mock.patch.object(audit.shutil, "which", lambda n: None):
            self.assertIsNone(
                audit.branch_pr_settled_heads("/repo", "agent/m/a/x"))

    def test_main_and_detached_are_never_settled(self):
        for branch in ("", "HEAD", "main"):
            self.assertIsNone(audit.branch_pr_settled_heads("/repo", branch))


class GitHubIsAskedOnce(unittest.TestCase):
    """246 commits asked about one at a time took 218 seconds, and the sync that
    does it did not pull again until it had finished."""

    def commit(self, tree: Path, name: str) -> str:
        (tree / name).write_text(name)
        run("git", "-C", str(tree), "add", name)
        run("git", "-C", str(tree), "commit", "-qm", name)
        return run("git", "-C", str(tree), "rev-parse", "HEAD").stdout.strip()

    def test_one_question_tells_the_published_from_the_missing(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw)
            repo = a_repo_with(tmp, {"a": "agent/m/a/a", "b": "agent/m/a/b", "c": "agent/m/a/c"})
            main = run("git", "-C", str(repo), "rev-parse", "HEAD").stdout.strip()
            lost, pushed, saved = (self.commit(tmp / name, name) for name in "abc")
            run("git", "-C", str(tmp / "b"), "push", "-q", "origin", "HEAD:refs/heads/b")
            run("git", "-C", str(repo), "update-ref", "refs/civvis/wip/c", saved)
            everything = [main, lost, pushed, saved]
            real, calls = subprocess.run, []

            def counted(command, *args, **kwargs):
                calls.append(command)
                return real(command, *args, **kwargs)

            with mock.patch.object(audit.subprocess, "run", counted):
                self.assertEqual(audit.missing_from_github(str(repo), everything), {lost})
            self.assertEqual(len(calls), 1)
            self.assertEqual([audit.on_github(str(repo), sha) for sha in everything],
                             [True, False, True, True])
            found = audit.audit(str(repo), 0, rescue=False)
            self.assertEqual([row["path"] for row in found], [str((tmp / "a").resolve())])

    def test_a_git_that_fails_never_says_a_commit_is_safe(self):
        """The reaper deletes the tree of a commit this calls safe."""
        with TemporaryDirectory() as raw:
            repo = a_repo_with(Path(raw), {})
            main = run("git", "-C", str(repo), "rev-parse", "HEAD").stdout.strip()
            unknown = "1" * 40
            self.assertEqual(audit.missing_from_github(str(repo), [main, unknown]), {unknown})
            self.assertFalse(audit.on_github(str(repo), unknown))
            self.assertFalse(audit.on_github(str(repo), ""))
            self.assertFalse(audit.on_github(str(Path(raw) / "gone"), main))


@unittest.skipUnless(shutil.which("zsh"), "the sync is a zsh script")
class TheSyncFetchesPullRequestsOnce(unittest.TestCase):
    """It fetched every pull request's ref once for each local branch: 192 times
    a sweep, in which it pulled nothing."""

    def test_a_sweep_over_several_finished_branches(self):
        with TemporaryDirectory() as raw:
            tmp = Path(raw).resolve()
            names = {name: f"agent/m/a/{name}" for name in ("closed", "merged", "lost")}
            repo = a_repo_with(tmp, names)
            for name in names:
                (tmp / name / name).write_text(name)
                run("git", "-C", str(tmp / name), "add", name)
                run("git", "-C", str(tmp / name), "commit", "-qm", name)
            for number, name in enumerate(("closed", "merged"), 1):
                run("git", "-C", str(tmp / name), "push", "-q", "origin",
                    f"HEAD:refs/pull/{number}/head")
            home, tools = tmp / "home", tmp / "bin"
            home.mkdir()
            tools.mkdir()
            repo.rename(home / "CIVVIS")
            run("git", "-C", str(home / "CIVVIS"), "worktree", "repair",
                *(str(tmp / name) for name in names))
            log = tmp / "git.log"
            (tools / "git").write_text(
                f'#!/bin/sh\necho "$*" >> "{log}"\nexec "{shutil.which("git")}" "$@"\n')
            (tools / "gh").write_text("#!/bin/sh\nexit 0\n")
            for stub in tools.iterdir():
                stub.chmod(0o755)
            sync = Path(audit.__file__).with_name("civvis_sync.sh")
            swept = subprocess.run(
                ["zsh", str(sync)], capture_output=True, text=True,
                env={**os.environ, "HOME": str(home),
                     "PATH": f"{tools}{os.pathsep}{os.environ['PATH']}"})
            flagged = [line.split("NO PR: ")[1].split()[0]
                       for line in swept.stdout.splitlines() if "NO PR: " in line]
            self.assertEqual(flagged, [names["lost"]], swept.stdout + swept.stderr)
            fetches = [line for line in log.read_text().splitlines() if "refs/pull/*/head" in line]
            self.assertEqual(len(fetches), 1, fetches)


if __name__ == "__main__":
    unittest.main()
