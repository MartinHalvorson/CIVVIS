#!/usr/bin/env python3
"""Test to prod on a clock: the promotion workflows' own steps, run for real.

Since 2026-11-23 (operator: "auto run the test to prod every 6 hrs for now")
`to-prod-auto-6h` moves the `site-stable` tag every six hours to the commit
`/test` is serving, and `to-test-auto-30`'s gate lets a half-hourly tick
publish a promotion whose own deploy never ran. Nobody watches either, and
neither runs in a pull request's checks: a workflow with a schedule runs on
main only, so a slip in one of these steps would first show as a front page
that moved when it should not have, or as a `/test` that stopped following
main.

So this takes the steps out of the workflow files as they ship and runs them
against a small repository: an origin holding a few commits and the tag, and
a clone standing for the runner's checkout. What is stood in for is what the
steps reach outside the repository: the two lanes' `build.json` (a `curl` on
the path that answers from two files), GitHub's API (a `gh` that reads and
moves the origin's tag and returns site directory IDs).

    python3 beta/promotion_test.py
"""

from __future__ import annotations

import datetime
import json
import os
import pathlib
import re
import subprocess
import tempfile
import textwrap
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORKFLOWS = ROOT / ".github" / "workflows"
AUTO = WORKFLOWS / "to-prod-auto-6h.yml"
MANUAL = WORKFLOWS / "to-prod-manual-only.yml"
PUBLISH = WORKFLOWS / "to-test-auto-30.yml"

#: The lanes' `build.json`, answered from two files. A lane with no file is a
#: lane that cannot be reached, which is what `curl -f` says with exit 22.
CURL = textwrap.dedent(
    """\
    #!/bin/bash
    case "${@: -1}" in
      https://civvis.pages.dev/test/build.json) lane="$LANES/test.json" ;;
      https://civvis.pages.dev/build.json) lane="$LANES/root.json" ;;
      *) echo "curl: not a lane: ${@: -1}" >&2; exit 2 ;;
    esac
    [ -f "$lane" ] || exit 22
    cat "$lane"
    """
)

#: Stand in for the branch, tag and tree calls made by the workflows.
GH = textwrap.dedent(
    """\
    #!/bin/bash
    method=GET; path=""; sha=""
    while [ "$#" -gt 0 ]; do
      case "$1" in
        api) ;;
        -H|-F|--jq) shift ;;
        -X) shift; method="$1" ;;
        -f) shift; sha="${1#sha=}" ;;
        *) path="$1" ;;
      esac
      shift
    done
    case "$method $path" in
      "GET repos/"*"/commits/tags/site-stable")
        git -C "$ORIGIN" rev-parse --verify --quiet 'refs/tags/site-stable^{commit}' ;;
      "GET repos/"*"/commits/main")
        [ -z "${NO_MAIN:-}" ] && git -C "$ORIGIN" rev-parse --verify --quiet 'refs/heads/main^{commit}' ;;
      "GET repos/"*"/commits/ledger")
        git -C "$ORIGIN" rev-parse --verify --quiet 'refs/heads/ledger^{commit}' ;;
      "GET repos/"*"/git/trees/"*)
        cat "$LANES/${path##*/}.tree" ;;
      "PATCH repos/"*"/git/refs/tags/site-stable")
        git -C "$ORIGIN" update-ref refs/tags/site-stable "$sha" ;;
      *) echo "gh: not a call these steps make: $method $path" >&2; exit 2 ;;
    esac
    """
)

def step(workflow: pathlib.Path, name: str) -> str:
    """The script of the step called `name`, as the runner would be handed it."""
    lines = workflow.read_text(encoding="utf-8").splitlines()
    at = next(i for i, line in enumerate(lines) if line.strip() == f"- name: {name}")
    run = next(i for i in range(at + 1, len(lines)) if lines[i].strip() == "run: |")
    depth = len(lines[run]) - len(lines[run].lstrip())
    body = []
    for line in lines[run + 1:]:
        if line.strip() and len(line) - len(line.lstrip()) <= depth:
            break
        body.append(line)
    return textwrap.dedent("\n".join(body)) + "\n"


class Site:
    """An origin with commits a, b, c on main and s beside it, and a runner's clone."""

    def __init__(self, scratch: str):
        self.scratch = pathlib.Path(scratch)
        self.origin = self.scratch / "origin.git"
        self.clone = self.scratch / "clone"
        self.lanes = self.scratch / "lanes"
        self.fakes = self.scratch / "bin"
        self.lanes.mkdir()
        self.fakes.mkdir()
        for name, text in (("curl", CURL), ("gh", GH)):
            (self.fakes / name).write_text(text, encoding="utf-8")
            (self.fakes / name).chmod(0o755)
        self.env = {
            **os.environ,
            "PATH": f"{self.fakes}{os.pathsep}{os.environ['PATH']}",
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.invalid",
            "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.invalid",
            "LANES": str(self.lanes),
            "ORIGIN": str(self.origin),
            "GITHUB_REPOSITORY": "someone/civvis",
            "GITHUB_OUTPUT": str(self.scratch / "output"),
            "GITHUB_STEP_SUMMARY": str(self.scratch / "summary"),
            "GH_TOKEN": "none",
        }
        work = self.scratch / "work"
        self.git("init", "-q", "--bare", str(self.origin), at=self.scratch)
        self.git("symbolic-ref", "HEAD", "refs/heads/main", at=self.origin)
        self.git("init", "-q", str(work), at=self.scratch)
        self.git("checkout", "-q", "-b", "main", at=work)
        self.commits = {}
        for name in "abc":
            self.commits[name] = self.commit(work, name)
        self.git("checkout", "-q", "-b", "beside", self.commits["a"], at=work)
        self.commits["s"] = self.commit(work, "s")
        self.git("push", "-q", str(self.origin), "main", "beside", at=work)
        self.git("clone", "-q", str(self.origin), str(self.clone), at=self.scratch)

    def git(self, *args: str, at: pathlib.Path) -> str:
        return subprocess.run(
            ["git", *args], cwd=at, env=self.env, check=True, capture_output=True, text=True
        ).stdout.strip()

    def commit(self, work: pathlib.Path, name: str) -> str:
        self.git("commit", "-q", "--allow-empty", "-m", name, at=work)
        return self.git("rev-parse", "HEAD", at=work)

    def state(self, *, tag: str | None, root: str | None, test: str | None,
              ledger: str | None = None, test_ledger: str | None = None) -> None:
        """Where the tag is and what each lane says it serves; None is absent."""
        if tag is None:
            self.git("update-ref", "-d", "refs/tags/site-stable", at=self.origin)
        else:
            self.git("update-ref", "refs/tags/site-stable", self.commits.get(tag, tag), at=self.origin)
        if ledger is None:
            self.git("update-ref", "-d", "refs/heads/ledger", at=self.origin)
        else:
            self.git("update-ref", "refs/heads/ledger", self.commits.get(ledger, ledger), at=self.origin)
        self.git("fetch", "-q", "--prune", "--prune-tags", "--tags", "--force", "origin", at=self.clone)
        for lane, commit in (("root", root), ("test", test)):
            path = self.lanes / f"{lane}.json"
            path.unlink(missing_ok=True)
            if commit is not None:
                extra = ""
                if lane == "test" and test_ledger is not None:
                    extra = ', "ledger": "%s"' % self.commits.get(test_ledger, test_ledger)
                path.write_text('{"commit": "%s"%s}' % (self.commits.get(commit, commit), extra), encoding="utf-8")

    def tag(self, name: str = "site-stable") -> str | None:
        found = subprocess.run(
            ["git", "rev-parse", "--verify", "--quiet", f"refs/tags/{name}^{{commit}}"],
            cwd=self.origin, env=self.env, capture_output=True, text=True,
        ).stdout.strip()
        return next((name for name, sha in self.commits.items() if sha == found), found or None)

    def run(self, script: str, **env: str) -> tuple[int, dict[str, str], str]:
        """Run a step as the runner does; its exit, its outputs and what it said."""
        output = pathlib.Path(self.env["GITHUB_OUTPUT"])
        output.write_text("", encoding="utf-8")
        path = self.scratch / "step.sh"
        path.write_text(script, encoding="utf-8")
        done = subprocess.run(
            ["bash", "-e", str(path)], cwd=self.clone, env={**self.env, **env},
            capture_output=True, text=True,
        )
        outputs = dict(line.split("=", 1) for line in output.read_text(encoding="utf-8").splitlines())
        return done.returncode, outputs, done.stdout + done.stderr


class TheTagStep(unittest.TestCase):
    """`to-prod-auto-6h` promotes what /test serves, forward, or nothing."""

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.site = Site(scratch.name)
        self.script = step(AUTO, "Point site-stable at what /test serves")
        # Nothing for the runner to fill in: what runs here is what runs there.
        self.assertNotIn("${{", self.script)

    def promote(self, **state):
        self.site.state(**state)
        code, outputs, said = self.site.run(self.script)
        self.assertEqual(code, 0, said)
        return outputs, said

    def test_it_promotes_the_commit_test_serves_not_the_head_of_main(self):
        outputs, said = self.promote(tag="a", root="a", test="b")
        self.assertEqual(outputs, {"moved": "true", "sha": self.site.commits["b"], "back": self.site.commits["a"]})
        self.assertEqual(self.site.tag(), "b", said)

    def test_a_front_page_already_on_that_commit_deploys_nothing(self):
        outputs, said = self.promote(tag="b", root="b", test="b")
        self.assertEqual(outputs, {"moved": "false"})
        self.assertEqual(self.site.tag(), "b")
        self.assertIn("already serves", said)

    def test_a_promotion_that_never_deployed_is_deployed_again(self):
        # The tag is on b and `/` still serves a: the last deploy did not run.
        outputs, _ = self.promote(tag="b", root="a", test="b")
        self.assertEqual(outputs, {"moved": "true", "sha": self.site.commits["b"], "back": self.site.commits["a"]})
        self.assertEqual(self.site.tag(), "b")

    def test_it_only_moves_forward(self):
        outputs, said = self.promote(tag="b", root="b", test="a")
        self.assertEqual(outputs, {"moved": "false"})
        self.assertEqual(self.site.tag(), "b")
        self.assertIn("only moves forward", said)

    def test_a_tag_somebody_put_past_test_stays_where_it_was_put(self):
        outputs, said = self.promote(tag="c", root="a", test="b")
        self.assertEqual(outputs, {"moved": "false"})
        self.assertEqual(self.site.tag(), "c")
        self.assertIn("stays where it was put", said)

    def test_a_test_lane_that_is_not_on_main_is_not_promoted(self):
        outputs, said = self.promote(tag="a", root="a", test="s")
        self.assertEqual(outputs, {"moved": "false"})
        self.assertEqual(self.site.tag(), "a")
        self.assertIn("not on main", said)

    def test_not_knowing_what_a_lane_serves_moves_nothing(self):
        unknown = "0123456789abcdef0123456789abcdef01234567"
        for root, test in (("a", None), (None, "b"), ("a", "unknown"), ("a", unknown), (unknown, "b"), ("a", "main")):
            with self.subTest(root=root, test=test):
                outputs, said = self.promote(tag="a", root=root, test=test)
                self.assertEqual(outputs, {"moved": "false"})
                self.assertEqual(self.site.tag(), "a")
                self.assertIn("could not read", said)

    def test_after_going_back_nothing_is_promoted_until_a_person_does(self):
        # `b` was broken and `/` is on `a` again (site-back-manual-only).
        self.site.git("update-ref", "refs/tags/site-held", self.site.commits["b"], at=self.site.origin)
        for test in ("b", "c"):
            outputs, said = self.promote(tag="a", root="a", test=test)
            self.assertEqual(outputs, {"moved": "false"})
            self.assertEqual(self.site.tag(), "a")
            self.assertIn("run to-prod-manual-only", said)
        by_hand = step(MANUAL, "Point site-stable at the chosen revision").replace("${{ inputs.ref }}", "origin/main")
        self.assertNotIn("${{", by_hand)
        for _ in range(2):  # and again, with no `site-held` to take away
            self.site.state(tag="a", root="a", test="c")
            code, _, said = self.site.run(by_hand)
            self.assertEqual(code, 0, said)
            self.assertEqual((self.site.tag(), self.site.tag("site-held")), ("c", None))
        outputs, _ = self.promote(tag="a", root="a", test="c")
        self.assertEqual(outputs["moved"], "true")

    def test_the_first_promotion_needs_no_tag(self):
        outputs, _ = self.promote(tag=None, root="a", test="b")
        self.assertEqual(outputs["moved"], "true")
        self.assertEqual(self.site.tag(), "b")


class TheTagGoesBack(unittest.TestCase):
    """A failed deploy returns the tag to what `/` serves, and only its own move."""

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.site = Site(scratch.name)
        self.script = step(AUTO, "Point site-stable back at what / serves")
        self.assertNotIn("${{", self.script)

    def test_the_tag_returns_to_the_commit_the_front_page_serves(self):
        self.site.state(tag="b", root="a", test="b")
        code, _, said = self.site.run(self.script, SHA=self.site.commits["b"], BACK=self.site.commits["a"])
        self.assertEqual(code, 0, said)
        self.assertEqual(self.site.tag(), "a")

    def test_a_tag_moved_since_is_somebodys_choice(self):
        self.site.state(tag="c", root="a", test="b")
        code, _, said = self.site.run(self.script, SHA=self.site.commits["b"], BACK=self.site.commits["a"])
        self.assertEqual(code, 0, said)
        self.assertEqual(self.site.tag(), "c")
        self.assertIn("left alone", said)

    def test_only_a_failure_puts_it_back(self):
        # A cancelled deploy leaves the tag for the next scheduled run, which
        # the gate below lets through; putting it back would undo a promotion
        # every time a tick took its place in the queue.
        text = AUTO.read_text(encoding="utf-8")
        self.assertIn("needs.deploy.result == 'failure'", text)
        self.assertNotIn("needs.deploy.result != 'success'", text)


class TheGate(unittest.TestCase):
    """The scheduled check considers what changed since the last build."""

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.site = Site(scratch.name)
        self.script = step(PUBLISH, "Is a scheduled deploy worth it?")

    def trees(self, name, *, beta="1", web="2", truncated=False):
        rows = [{"path": path, "type": "tree", "sha": sha * 40}
                for path, sha in (("beta", beta), ("web", web), ("src", name)) if sha]
        path = self.site.lanes / (self.site.commits[name] + ".tree")
        path.write_text(json.dumps({"tree": rows, "truncated": truncated}), encoding="utf-8")

    def gate(self, *, event="schedule", promotion="", begun="c", no_main="", age=None, **state):
        script = self.script.replace("${{ github.event_name }}", event).replace("${{ inputs.promotion }}", promotion)
        self.assertNotIn("${{", script)
        self.site.state(**state)
        if age is not None:
            path = self.site.lanes / "test.json"
            record = json.loads(path.read_text(encoding="utf-8"))
            when = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(minutes=age)
            record["built_at"] = when.strftime("%Y-%m-%dT%H:%M:%SZ")
            path.write_text(json.dumps(record), encoding="utf-8")
        code, outputs, said = self.site.run(script, GITHUB_SHA=self.site.commits[begun], NO_MAIN=no_main)
        self.assertEqual(code, 0, said)
        return outputs["go"], said

    def test_nothing_new_and_nothing_promoted_is_nothing_to_do(self):
        go, said = self.gate(tag="a", root="a", test="c")
        self.assertEqual(go, "false")
        self.assertIn("nothing to do", said)
        go, said = self.gate(tag="a", root="a", test="c", ledger="b", test_ledger="b")
        self.assertEqual(go, "false")
        self.assertIn("nothing to do", said)

    def test_a_tick_that_waited_asks_about_main_as_it_is_now(self):
        # Created when main was at b, and started after another publish had
        # sent c: the job below would publish c again.
        go, said = self.gate(tag="a", root="a", test="c", begun="b")
        self.assertEqual(go, "false", said)
        self.assertIn(f"already serves {self.site.commits['c']}", said)
        # And /test on the commit the run was created with is behind main.
        go, said = self.gate(tag="a", root="a", test="b", begun="b")
        self.assertEqual(go, "true", said)
        # Not told what main is, it goes by the commit it has.
        go, said = self.gate(tag="a", root="a", test="b", begun="b", no_main="yes")
        self.assertEqual(go, "false", said)

    def test_the_publish_takes_main_when_it_starts(self):
        text = PUBLISH.read_text(encoding="utf-8")
        job = text[text.index("\n  publish:\n"):]
        self.assertRegex(job, r"- uses: actions/checkout@v4\n        with:\n          ref: \$\{\{ github\.ref == 'refs/heads/main' && 'main' \|\| github\.sha \}\}\n")
        # Everything after builds what was checked out, whatever that is.
        self.assertIn('head="$(git rev-parse HEAD)"', job)
        self.assertNotIn("GITHUB_SHA", job)
        self.assertEqual(job.count("github.sha"), 1)

    def test_engine_changes_and_ledger_updates_wait_at_most_two_hours_before_the_next_tick(self):
        self.trees("b")
        self.trees("c")
        for state in (dict(test="b"), dict(test="c", ledger="b", test_ledger="a")):
            with self.subTest(state=state):
                go, said = self.gate(tag="a", root="a", age=119, **state)
                self.assertEqual(go, "false", said)
                self.assertIn("two hours", said)
                go, said = self.gate(tag="a", root="a", age=120, **state)
                self.assertEqual(go, "true", said)
                if "ledger" in state:
                    self.assertIn("ledger moved", said)

    def test_web_and_beta_each_publish_on_the_next_tick(self):
        self.trees("b")
        for directory in ("web", "beta"):
            self.trees("c", **{directory: "3"})
            go, said = self.gate(tag="a", root="a", test="b", age=5)
            self.assertEqual(go, "true", (directory, said))

    def test_no_monthly_workflow_history_is_needed(self):
        self.assertNotIn("actions/runs", self.script)
        self.assertNotIn("workflow_runs", self.script)
        self.assertNotIn("site-publishes", PUBLISH.read_text(encoding="utf-8"))
        subprocess.run(["bash", "-n"], input=self.script, check=True, text=True)

    def test_an_unreadable_or_incomplete_tree_does_not_delay_an_update(self):
        for options in (None, dict(truncated=True), dict(web=""), dict(beta="?")):
            if options:
                for name in ("b", "c"):
                    self.trees(name, **options)
            go, said = self.gate(tag="a", root="a", test="b", age=10)
            self.assertEqual(go, "true", (options, said))

    def test_a_missing_or_future_build_time_cannot_block_a_refresh(self):
        self.trees("b")
        self.trees("c")
        for test, age in ((None, None), ("b", None), ("b", -60)):
            go, said = self.gate(tag="a", root="a", test=test, age=age)
            self.assertEqual(go, "true", said)

    def test_a_pending_promotion_bypasses_batching_even_when_test_is_current(self):
        self.trees("b")
        self.trees("c")
        for test in ("b", "c"):
            go, said = self.gate(tag="b", root="a", test=test, age=5)
            self.assertEqual(go, "true", said)
            self.assertIn("a promotion is waiting", said)

    def test_a_tag_or_a_front_page_that_cannot_be_read_is_nothing_waiting(self):
        go, _ = self.gate(tag=None, root="a", test="c")
        self.assertEqual(go, "false")
        go, _ = self.gate(tag="b", root=None, test="c")
        self.assertEqual(go, "false")

    def test_a_promotion_calling_in_is_not_gated(self):
        # to-prod-auto-6h's runs are scheduled ones. Without its say-so the
        # gate could skip a promotion because /test is already up to date.
        go, said = self.gate(promotion="true", tag="a", root="a", test="c")
        self.assertEqual(go, "true")
        self.assertIn("no gate", said)
        go, _ = self.gate(event="workflow_dispatch", tag="a", root="a", test="c")
        self.assertEqual(go, "true")


class TheWiring(unittest.TestCase):
    def test_only_the_two_promotion_workflows_call_the_publisher_with_deployment_enabled(self):
        callers = {
            path.name for path in WORKFLOWS.glob("*.yml")
            if "uses: ./.github/workflows/to-test-auto-30.yml" in path.read_text(encoding="utf-8")
            # A rehearsal sends nothing, so it spends nothing.
            and "      deploy: false\n      rehearsal: true\n" not in path.read_text(encoding="utf-8")
        }
        self.assertEqual(callers, {AUTO.name, MANUAL.name})

    def test_the_two_promotions_take_turns(self):
        groups = [
            re.search(r"^concurrency:\n(?:\s*#.*\n)*\s+group: (\S+)$", path.read_text(encoding="utf-8"), re.M).group(1)
            for path in (AUTO, MANUAL)
        ]
        self.assertEqual(groups[0], groups[1])

    def test_it_runs_every_six_hours_and_says_it_has_decided(self):
        text = AUTO.read_text(encoding="utf-8")
        self.assertEqual(re.findall(r'^\s+- cron: "(.+)"$', text, re.M), ["12 */6 * * *"])
        self.assertRegex(text, r"uses: \./\.github/workflows/to-test-auto-30\.yml\n(?:.*\n)*?\s+promotion: true")
        self.assertIn("promotion:\n        type: boolean\n        default: false", PUBLISH.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
