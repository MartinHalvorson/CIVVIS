"""The gates compare a pull request with the `main` it is merged with.

Every case here is played out in real Git repositories, cloned one commit
deep the way the gates check out, because the whole question is what Git
will still say in a shallow clone.
"""

from __future__ import annotations

import contextlib
import io
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import ci_merged_base  # noqa: E402
import ci_scope  # noqa: E402
import engine_change  # noqa: E402

REPO = Path(__file__).resolve().parents[1]
RUST_SCOPE = REPO / ".github/actions/rust-gate-scope/action.yml"
COST_SCOPE = REPO / ".github/actions/paired-cost-scope/action.yml"
TESTS = REPO / ".github/workflows/tests.yml"
SPEED = REPO / ".github/workflows/speed.yml"


def script_of(action: Path, step_id: str) -> str:
    """The shell a composite action's step runs, as the runner would see it."""
    text = action.read_text(encoding="utf-8")
    step = re.split(r"\n    - ", text.split("\n  steps:\n", 1)[1])
    (wanted,) = [part for part in step if f"id: {step_id}\n" in part]
    body = wanted.split("      run: |\n", 1)[1]
    return "\n".join(
        line[8:] for line in body.splitlines() if line.startswith("        ")
    )


class Fixture(unittest.TestCase):
    """`main` moves between the event's base and the merge GitHub builds.

        old main ── newer main (somebody else's Rust) ── merge   <- HEAD
              \\                                        /
               └── the pull request (documentation) ──┘
    """

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.full = self.root / "full"
        self.full.mkdir()
        self.git(self.full, "init", "-b", "main")
        self.git(self.full, "config", "user.name", "Fixture")
        self.git(self.full, "config", "user.email", "fixture@example.invalid")
        (self.full / "src").mkdir()
        (self.full / "docs").mkdir()
        (self.full / "src/lib.rs").write_text("old\n")
        (self.full / "docs/a.md").write_text("old\n")
        self.old_main = self.commit("old main")
        (self.full / "src/lib.rs").write_text("somebody else's Rust\n")
        self.new_main = self.commit("newer main")
        self.git(self.full, "checkout", "-b", "feature", self.old_main)
        (self.full / "docs/a.md").write_text("this pull request\n")
        self.head = self.commit("the pull request")
        self.git(self.full, "checkout", "--detach", self.new_main)
        self.git(self.full, "merge", "--no-ff", self.head, "-m",
                 f"Merge {self.head} into {self.new_main}")
        self.merge = self.git(self.full, "rev-parse", "HEAD")
        self.git(self.full, "branch", "pull-merge", self.merge)

    def git(self, cwd, *args):
        return subprocess.run(["git", *args], cwd=cwd, check=True,
                              text=True, capture_output=True).stdout.strip()

    def commit(self, message):
        self.git(self.full, "add", "--all")
        self.git(self.full, "commit", "-m", message)
        return self.git(self.full, "rev-parse", "HEAD")

    def shallow(self, revision, name="limited"):
        """A clone one commit deep at `revision`, as actions/checkout makes."""
        remote = self.root / f"{name}.git"
        self.git(self.root, "clone", "--bare", str(self.full), str(remote))
        self.git(remote, "update-ref", "refs/heads/checked-out", revision)
        limited = self.root / name
        # file:// is required: a plain local clone ignores --depth.
        self.git(self.root, "clone", "--depth=1", "--no-tags",
                 "--branch", "checked-out", remote.as_uri(), str(limited))
        self.assertEqual(
            self.git(limited, "rev-parse", "--is-shallow-repository"), "true")
        return limited

    def answer(self, repo, event_base, event_head):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = ci_merged_base.main([
                "--repo", str(repo),
                "--event-base", event_base, "--event-head", event_head])
        self.assertEqual(code, 0)
        return out.getvalue().strip(), err.getvalue()


class TheBaseIsTheMainThatWasMergedWith(Fixture):
    def test_a_lagging_event_base_is_replaced_by_the_merge_parent(self):
        limited = self.shallow(self.merge)
        base, said = self.answer(limited, self.old_main, self.head)
        self.assertEqual(base, self.new_main)
        # The log says why the two differ, with both commits.
        self.assertIn(self.old_main, said)
        self.assertIn(self.new_main, said)

    def test_an_event_base_that_is_current_is_kept_and_nothing_is_said(self):
        limited = self.shallow(self.merge)
        base, said = self.answer(limited, self.new_main, self.head)
        self.assertEqual(base, self.new_main)
        self.assertEqual(said, "")

    def test_a_shallow_clone_cannot_answer_by_ancestry(self):
        """Why the parents are read from the commit object."""
        limited = self.shallow(self.merge)
        asked = subprocess.run(["git", "rev-parse", "--verify", "HEAD^1"],
                               cwd=limited, capture_output=True)
        self.assertNotEqual(asked.returncode, 0)
        self.assertEqual(ci_merged_base.parents(limited),
                         [self.new_main, self.head])

    def test_the_pull_requests_own_merge_of_main_is_not_mistaken_for_it(self):
        """A workflow that checked out the head must not read its parents.

        The head is often the routine "merge origin/main before ready"
        commit. Its first parent is the branch, and what separates the two
        is `main`'s changes, not the pull request's: reading it as the base
        would let a pull request that changes Rust skip the Rust suite.
        """
        self.git(self.full, "checkout", "feature")
        self.git(self.full, "merge", "--no-ff", self.new_main, "-m",
                 "Merge origin/main")
        ready = self.git(self.full, "rev-parse", "HEAD")
        self.assertEqual(len(ci_merged_base.parents(self.full, ready)), 2)
        limited = self.shallow(ready, "headonly")
        base, _ = self.answer(limited, self.old_main, ready)
        self.assertEqual(base, self.old_main)

    def test_a_commit_that_is_no_merge_keeps_the_event_base(self):
        limited = self.shallow(self.head, "plain")
        base, _ = self.answer(limited, self.old_main, self.head)
        self.assertEqual(base, self.old_main)

    def test_a_merge_of_some_other_head_keeps_the_event_base(self):
        limited = self.shallow(self.merge)
        base, _ = self.answer(limited, self.old_main, "f" * 40)
        self.assertEqual(base, self.old_main)

    def test_three_parents_keep_the_event_base(self):
        self.assertEqual(
            ci_merged_base.merged_base(["a" * 40, "b" * 40, "c" * 40],
                                       "d" * 40, "b" * 40),
            "d" * 40)

    def test_only_headers_are_read_as_parents(self):
        commit = (
            b"tree " + b"1" * 40 + b"\n"
            b"parent " + b"2" * 40 + b"\n"
            b"parent " + b"3" * 40 + b"\n"
            b"author A <a@example.invalid> 1 +0000\n"
            b"gpgsig -----BEGIN-----\n"
            b" parent " + b"4" * 40 + b"\n"
            b" -----END-----\n"
            b"\n"
            b"parent " + b"5" * 40 + b"\n"
        )
        self.assertEqual(ci_merged_base.parents_in(commit),
                         ["2" * 40, "3" * 40])

    def test_a_short_or_missing_commit_id_is_refused(self):
        for base, head in (("", self.head), (self.old_main, "abc123"),
                           ("main", self.head)):
            with self.subTest(base=base, head=head):
                with contextlib.redirect_stderr(io.StringIO()):
                    with self.assertRaises(SystemExit) as stopped:
                        ci_merged_base.main(["--repo", str(self.full),
                                             "--event-base", base,
                                             "--event-head", head])
                self.assertNotEqual(stopped.exception.code, 0)


class TheRunSaysWhichMainItTested(Fixture):
    """`--notice`: the record `civvis_collab.py ship` reads back."""

    def say(self, repo, event_head, *extra):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = ci_merged_base.main(
                ["--repo", str(repo), "--notice", "--event-head", event_head, *extra])
        self.assertEqual(code, 0)
        self.assertEqual(err.getvalue(), "")
        return out.getvalue()

    def test_the_gates_checkout_names_the_main_it_is_merged_with(self):
        limited = self.shallow(self.merge)
        self.assertEqual(self.say(limited, self.head),
                         f"::notice title=tested-main::{self.new_main}\n")
        # The event's base plays no part in it, lagging or not.
        self.assertEqual(self.say(limited, self.head, "--event-base", self.old_main),
                         f"::notice title=tested-main::{self.new_main}\n")

    def test_a_checkout_that_is_not_that_merge_records_nothing(self):
        """Nothing, not a guess: `ship` reads no record as "test again"."""
        for name, revision, head in (
            ("the head itself", self.head, self.head),
            ("main", self.new_main, self.head),
            ("a merge of some other head", self.merge, self.old_main),
        ):
            with self.subTest(name):
                said = self.say(self.shallow(revision, name.replace(" ", "-")), head)
                self.assertNotIn("::", said)
                self.assertIn("nothing to record", said)

    def test_the_pull_requests_own_merge_of_main_records_nothing(self):
        """A head that is itself "merge `origin/main` before ready" has two
        parents too, and its first is the branch."""
        self.git(self.full, "checkout", "feature")
        self.git(self.full, "merge", "--no-ff", self.new_main, "-m", "Merge main")
        routine = self.git(self.full, "rev-parse", "HEAD")
        said = self.say(self.shallow(routine, "routine"), routine)
        self.assertNotIn("::", said)

    def test_the_base_is_still_required_when_a_base_is_what_is_asked_for(self):
        with contextlib.redirect_stderr(io.StringIO()) as said:
            with self.assertRaises(SystemExit) as stopped:
                ci_merged_base.main(["--repo", str(self.full),
                                     "--event-head", self.head])
        self.assertNotEqual(stopped.exception.code, 0)
        self.assertIn("--event-base is required", said.getvalue())

    def test_a_malformed_head_is_refused_in_this_mode_too(self):
        with contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit) as stopped:
                ci_merged_base.main(["--repo", str(self.full), "--notice",
                                     "--event-head", "HEAD"])
        self.assertNotEqual(stopped.exception.code, 0)

    def scope_steps(self):
        job = TESTS.read_text(encoding="utf-8").split("\n  scope:\n", 1)[1]
        job = job.split("\n  cargo-test:\n", 1)[0]
        steps = re.split(r"(?m)^      - ", job.split("\n    steps:\n", 1)[1])
        code = ["\n".join(line for line in step.splitlines()
                          if not line.lstrip().startswith("#")) for step in steps]
        # What stands before the first step is the job's own comment.
        return [step for step in code if step.strip()]

    def test_the_scope_job_says_it_and_only_on_a_pull_request(self):
        """`scope`, because it is over in seconds: GitHub attaches a job's
        notices when the job ends, and `ship` has to be able to read one
        while the gate is still running."""
        checkout, said = self.scope_steps()[:2]
        self.assertIn("uses: actions/checkout@v4", checkout)
        self.assertIn("name: Say which main this run tests", said)
        self.assertIn("if: github.event_name == 'pull_request'", said)
        self.assertIn("HEAD_SHA: ${{ github.event.pull_request.head.sha }}", said)
        self.assertIn(
            'run: python3 tools/ci_merged_base.py --notice --event-head "$HEAD_SHA"',
            said)
        self.assertEqual(TESTS.read_text(encoding="utf-8").count("--notice"), 1,
                         "one job speaks for the run: the one `ship` reads")
        self.assertEqual(SPEED.read_text(encoding="utf-8").count("--notice"), 0)

    def test_the_scope_job_checks_out_the_merge_with_the_tool_in_it(self):
        """The notice is read from the commit the job checked out, so the job
        must check out GitHub's merge of the pull request: no `ref:`."""
        checkout = self.scope_steps()[0]
        self.assertNotIn("ref:", checkout)
        self.assertIn("tools/ci_merged_base.py", checkout)
        self.assertNotIn("fetch-depth", checkout,
                         "one commit deep is enough: the parents are read "
                         "from the commit object")


class TheScopeAction(Fixture):
    """The scope action's own script, run in the shallow clone."""

    def decide(self, limited, event_base, event_head, green=""):
        """`green` stands in for what GitHub would name as the last commit of
        `main` whose gate passed; a pull request does not ask."""
        (limited / "tools").mkdir(exist_ok=True)
        (limited / "tools/ci_last_green_main.py").write_text(f"print({green!r})\n" if green else "")
        for tool in ("ci_merged_base.py", "ci_scope.py"):
            (limited / "tools" / tool).write_text(
                (REPO / "tools" / tool).read_text(encoding="utf-8"),
                encoding="utf-8")
        output = self.root / "github-output"
        output.write_text("")
        ran = subprocess.run(
            ["bash", "-c", script_of(RUST_SCOPE, "scope")], cwd=limited,
            env=dict(os.environ, BASE_SHA=event_base, HEAD_SHA=event_head,
                     GITHUB_OUTPUT=str(output)),
            text=True, capture_output=True)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return output.read_text().strip()


class TheRustGateAsksAboutThisPullRequestOnly(TheScopeAction):
    def test_somebody_elses_rust_does_not_send_documentation_through_the_suite(self):
        # The premise: against the lagging base the difference includes Rust.
        self.assertTrue(ci_scope.requires_rust_gate(
            self.git(self.full, "diff", "--name-only",
                     self.old_main, self.merge).splitlines()))
        limited = self.shallow(self.merge)
        # And it names the `main` the merge was built on, not the lagging
        # base: that is the commit whose own run the gate asks whether a
        # failure of the site's check came with `main` (`tools/ci_gate.py`).
        self.assertEqual(self.decide(limited, self.old_main, self.head),
                         f"merged_main={self.new_main}\nrust_gate=false")

    def test_this_pull_requests_rust_still_runs_the_suite(self):
        self.git(self.full, "checkout", "feature")
        (self.full / "src/new.rs").write_text("mine\n")
        head = self.commit("the pull request changes Rust")
        self.git(self.full, "checkout", "--detach", self.new_main)
        self.git(self.full, "merge", "--no-ff", head, "-m", "merge")
        merge = self.git(self.full, "rev-parse", "HEAD")
        limited = self.shallow(merge, "rust")
        self.assertEqual(self.decide(limited, self.old_main, head),
                         f"merged_main={self.new_main}\nrust_gate=true")

    def test_a_head_checkout_falls_back_to_the_wider_comparison(self):
        """Not GitHub's merge: compare with the event's base, as before."""
        self.git(self.full, "checkout", "feature")
        (self.full / "src/new.rs").write_text("mine\n")
        self.commit("the pull request changes Rust")
        self.git(self.full, "merge", "--no-ff", self.new_main, "-m",
                 "Merge origin/main")
        ready = self.git(self.full, "rev-parse", "HEAD")
        limited = self.shallow(ready, "ready")
        # The commit named is then the event's base: a commit of `main`
        # with a run of its own all the same.
        self.assertEqual(self.decide(limited, self.old_main, ready),
                         f"merged_main={self.old_main}\nrust_gate=true")


class ARunOnMainAsksWhatChangedSinceTheLastGreenOne(TheScopeAction):
    """The same script on a push to `main`, where the payload has no pull
    request. The commit it compares with is the last whose gate passed, and
    not the push before, which may have had no run."""

    def setUp(self):
        super().setUp()
        self.git(self.full, "checkout", "--detach", self.new_main)
        (self.full / "src/reads.rs").write_text(
            '// see docs/only-mentioned.md\nconst T: &str = include_str!("../docs/compiled-in.md");\n')
        (self.full / "docs").mkdir(exist_ok=True)
        self.green = self.commit("Rust that reads a document")

    def push(self, *paths, green=None):
        """The answer for a push that writes `paths` on what is there."""
        for path in paths:
            (self.full / path).parent.mkdir(parents=True, exist_ok=True)
            (self.full / path).write_text(f"changed {path}\n")
        after = self.commit("the push")
        limited = self.shallow(after, "push-" + "-".join(path.replace("/", "-") for path in paths))
        return self.decide(limited, "", "", green=self.green if green is None else green)

    def test_a_push_that_changes_nothing_rust_reads_does_not_run_the_suite(self):
        self.assertEqual(self.push("docs/plain.md", "tools/x.py", "beta/page.html"), "rust_gate=false")

    def test_a_document_only_mentioned_in_a_comment_is_not_read(self):
        self.assertEqual(self.push("docs/only-mentioned.md"), "rust_gate=false")

    def test_a_push_of_rust_or_of_the_rules_runs_it(self):
        self.assertEqual(self.push("src/new.rs", "docs/plain.md"), "rust_gate=true")
        self.assertEqual(self.push("data/rules.json"), "rust_gate=true")

    def test_a_document_rust_compiles_in_runs_it_whatever_its_folder(self):
        """The pull request that changed it was let off by its folder."""
        self.assertFalse(ci_scope.requires_rust_gate(["docs/compiled-in.md"]))
        self.assertEqual(self.push("docs/compiled-in.md", "docs/plain.md"), "rust_gate=true")

    def test_rust_merged_since_counts_though_the_push_itself_has_none(self):
        """★ The fault this comparison is for. The merge of Rust came while
        another run was at work, and the merge of a document took its place
        before it had started: this run is the first to have that Rust."""
        (self.full / "src/first.rs").write_text("first\n")
        self.commit("a merge of Rust, whose run was replaced")
        self.assertEqual(self.push("docs/second.md"), "rust_gate=true")

    def test_rust_that_came_and_went_since_does_not(self):
        """Two trees are compared, and Rust has the one that passed."""
        (self.full / "src/first.rs").write_text("first\n")
        self.commit("a merge of Rust")
        (self.full / "src/first.rs").unlink()
        self.commit("and its revert")
        self.assertEqual(self.push("docs/third.md"), "rust_gate=false")

    def test_without_a_commit_to_compare_with_the_suite_runs(self):
        for name, green in (("none has passed", ""), ("one the server will not give", "1" * 40)):
            with self.subTest(name):
                self.assertEqual(self.push(f"docs/{name.replace(' ', '-')}.md", green=green), "rust_gate=true")


class BothGatesAskThroughTheTool(unittest.TestCase):
    def test_each_scope_action_compares_with_the_tools_answer(self):
        rust = script_of(RUST_SCOPE, "scope")
        self.assertIn('base="$(python3 tools/ci_merged_base.py', rust)
        self.assertIn('git fetch --no-tags --depth=1 origin "$base"', rust)
        self.assertIn('git diff --no-renames --name-only -z "$base..HEAD"', rust)
        self.assertNotIn('"$BASE_SHA..HEAD"', rust)

        cost = script_of(COST_SCOPE, "base")
        self.assertIn('baseline="$(python3 tools/ci_merged_base.py', cost)
        self.assertIn('git fetch --no-tags --depth=1 --filter=blob:none origin "$baseline"', cost)
        self.assertIn('echo "sha=$baseline" >> "$GITHUB_OUTPUT"', cost)
        measure = COST_SCOPE.read_text(encoding="utf-8").split("      id: scope\n", 1)[1].split("\n    - ", 1)[0]
        self.assertIn('run: python3 tools/engine_change.py "$BASELINE" >> "$GITHUB_OUTPUT"\n', measure)
        self.assertNotIn("CIVVIS_BASE_SHA", measure)
        self.assertIn("BASELINE: ${{ steps.base.outputs.sha }}", measure)

    def test_a_failed_lookup_stops_the_step(self):
        """`base="$(...)"` must not carry on with an empty base.

        Played in a repository whose checkout lacks the tool, so the lookup
        is the first thing that can fail and `git fetch` the next thing that
        would speak.
        """
        for action, step, shell in ((RUST_SCOPE, "scope", ["bash", "-c"]),
                                    (COST_SCOPE, "base", ["bash", "-e", "-c"])):
            with self.subTest(action=action.parent.name):
                with tempfile.TemporaryDirectory() as bare:
                    def git(*args):
                        subprocess.run(["git", *args], cwd=bare, check=True,
                                       capture_output=True)
                    git("init", "-b", "main")
                    git("-c", "user.name=Fixture",
                        "-c", "user.email=fixture@example.invalid",
                        "commit", "--allow-empty", "-m", "only")
                    ran = subprocess.run(
                        [*shell, script_of(action, step)], cwd=bare,
                        env=dict(os.environ, BASE_SHA="a" * 40,
                                 HEAD_SHA="b" * 40, CIVVIS_BASE_SHA="a" * 40,
                                 CIVVIS_HEAD_SHA="b" * 40,
                                 GITHUB_OUTPUT=os.devnull),
                        text=True, capture_output=True)
                self.assertNotEqual(ran.returncode, 0)
                self.assertIn("ci_merged_base.py", ran.stderr)
                self.assertNotIn("origin", ran.stderr)

    def test_every_caller_passes_both_commits_of_the_event(self):
        for workflow, action in ((TESTS, "rust-gate-scope"),
                                 (SPEED, "paired-cost-scope")):
            asking = 5 if workflow == TESTS else 2
            text = workflow.read_text(encoding="utf-8")
            calls = text.split(f"uses: ./.github/actions/{action}\n")[1:]
            self.assertEqual(len(calls), asking, workflow.name)
            for call in calls:
                call = call.split("\n\n", 1)[0].split("\n      - ", 1)[0]
                self.assertIn(
                    "base-sha: ${{ github.event.pull_request.base.sha }}", call)
                self.assertIn(
                    "head-sha: ${{ github.event.pull_request.head.sha }}", call)

    def test_the_sparse_scope_checkout_brings_the_tool(self):
        text = TESTS.read_text(encoding="utf-8")
        sparse = text.split("sparse-checkout: |\n", 1)[1]
        sparse = sparse.split("sparse-checkout-cone-mode", 1)[0]
        self.assertEqual(
            sorted(line.strip() for line in sparse.splitlines() if line.strip()),
            ["tools/ci_merged_base.py"])

    def test_the_baseline_is_built_from_the_scope_steps_commit(self):
        text = SPEED.read_text(encoding="utf-8")
        baseline = text.split("\n  paired-cost-baseline:\n", 1)[1]
        self.assertIn("BASELINE: ${{ steps.scope.outputs.base }}", baseline)
        self.assertIn('git checkout --detach "$BASELINE"', baseline)
        # Nothing in the workflow reads the event's base any other way.
        self.assertNotIn("CIVVIS_BASE_SHA", text)
        self.assertEqual(text.count("github.event.pull_request.base.sha"), 2)

    def test_a_change_to_the_tool_is_measured(self):
        """It picks the baseline, so it is part of the harness."""
        self.assertTrue(engine_change.is_measured("tools/ci_merged_base.py"))


if __name__ == "__main__":
    unittest.main()
