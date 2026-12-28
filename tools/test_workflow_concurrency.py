#!/usr/bin/env python3
"""A run on `main` that a later merge can replace takes nothing as tested.

GitHub Actions allows one run at work and one waiting per concurrency group; a
third arrival cancels the one that waits, whatever `cancel-in-progress` says.
A workflow that runs on pushes to `main` is therefore one of two kinds:

- **A run for each commit.** Its group has the commit in it, nothing replaces
  anything, and a run may compare with the push before it, which had a run of
  its own.
- **One run at a time, on the newest commit.** Its group is one name for all
  of `main`. The newest commit has every merge before it in it, so nothing
  goes untested; but the push before this one may have had no run at all.

Until 2026-12-24 only the first kind was allowed: from 2026-08-07 to 08-18
three workflows had been of the second kind without meaning to, and one of
their runs that did finish could still have skipped what a cancelled run
before it never tested. The fault to guard against is that one. A run of the
second kind must not read `github.event.before`, and must not be cancelled at
its work, or with a merge every few minutes none would ever finish.

The workflows are discovered, not listed.
"""

from __future__ import annotations

import re
import unittest
from pathlib import Path

GITHUB = Path(__file__).resolve().parent.parent / ".github"
WORKFLOWS = GITHUB / "workflows"

#: Anything that varies per commit. `github.sha` is the ordinary answer.
PER_COMMIT = ("github.sha", "github.run_id", "github.event.after")

#: How a workflow, or an action it uses, names the push before this one.
PUSH_BEFORE = "github.event.before"


def _block(source: str, header: str) -> str:
    """The indented block under a top-level `header:` key, or ''."""
    out, inside = [], False
    for line in source.splitlines():
        if line.startswith(f"{header}:"):
            inside = True
            continue
        if inside and line and not line[0].isspace():
            break
        if inside:
            out.append(line)
    return "\n".join(out)


def pushes_to_main(source: str) -> bool:
    trigger = _block(source, "on")
    if "push:" not in trigger:
        return False
    after = trigger.split("push:", 1)[1]
    return "main" in after.split("\n\n", 1)[0][:200]


def concurrency(source: str, key: str) -> str | None:
    match = re.search(rf"^\s*{key}:\s*(.+?)\s*$", _block(source, "concurrency"), re.MULTILINE)
    return match.group(1) if match else None


#: A run at work that a newer push to its pull request ends: always, or on a
#: pull request only (a run on `main`, or one started by hand, is its own).
ENDS_AT_THE_NEXT_PUSH = ("true", "${{ github.event_name == 'pull_request' }}")

#: The workflows of a pull request whose replaced run is left to finish, each
#: with why that costs nothing worth a line of YAML. A run that nobody will
#: read holds one of the runners every gate shares: on 2026-12-26 `wasm-qualify`
#: was here in all but name, at 172 runs of twelve minutes in six hours.
LEFT_TO_FINISH = {
    "cloudflare-usage-auto-3h.yml":
        "On a pull request only when the check itself changes: 4 runs in a day, 76 s the longest.",
    "live-decisions.yml":
        "On a pull request only when the check itself changes: 1 run in a day.",
    "wasm-paired-cost.yml":
        "On a pull request only when the comparison itself changes: no run in a day.",
    "site-rehearsal.yml":
        "Its jobs are the publish workflow's, and the group there ends a rehearsal at the next push.",
}


def runs_on_pull_requests(source: str) -> bool:
    return re.search(r"(?m)^  pull_request(_target)?:", _block(source, "on")) is not None


def without_comments(source: str) -> str:
    return re.sub(r"(?m)^\s*#.*$", "", source)


def actions_used(source: str) -> list[Path]:
    """The repository's own actions a workflow or an action uses, and theirs."""
    found = [GITHUB / "actions" / name / "action.yml"
             for name in dict.fromkeys(re.findall(r"uses: \./\.github/actions/([\w-]+)", source))]
    return found + [deeper for path in found for deeper in actions_used(path.read_text(encoding="utf-8"))]


def faults(source: str, uses: dict[str, str]) -> list[str]:
    """What is wrong with a workflow that runs on pushes to `main`; `uses` is
    the text of each action it uses."""
    group = concurrency(source, "group")
    if group is None or any(token in group for token in PER_COMMIT):
        return []
    wrong = [f"{name} reads {PUSH_BEFORE}, and that push may have had no run: compare with "
             "the last commit that passed (`tools/ci_last_green_main.py`)"
             for name, text in {"the workflow": source, **uses}.items() if PUSH_BEFORE in without_comments(text)]
    cancels = concurrency(source, "cancel-in-progress") or "false"
    if cancels not in ("false", "${{ github.event_name == 'pull_request' }}"):
        wrong.append(f"cancel-in-progress is {cancels}: a run at work on main has to finish")
    return wrong


class ARunThatCanBeReplacedTakesNothingAsTested(unittest.TestCase):
    def on_main(self) -> dict[str, str]:
        found = {path.name: path.read_text(encoding="utf-8") for path in sorted(WORKFLOWS.glob("*.yml"))}
        self.assertTrue(found, f"no workflows found under {WORKFLOWS}")
        return {name: source for name, source in found.items() if pushes_to_main(source)}

    def test_every_workflow_that_runs_on_main_is_one_kind_or_the_other(self):
        checked = self.on_main()
        # Were the parser above to stop matching, there would be nothing to
        # hold.
        self.assertIn("tests.yml", checked)
        for name, source in checked.items():
            with self.subTest(workflow=name):
                self.assertEqual(faults(source, {
                    path.parent.name: path.read_text(encoding="utf-8") for path in actions_used(source)}), [])

    def test_the_gate_runs_once_at_a_time_and_finishes(self):
        source = (WORKFLOWS / "tests.yml").read_text(encoding="utf-8")
        self.assertEqual(concurrency(source, "group"), "cargo-test-${{ github.event.pull_request.number || 'main' }}")
        self.assertEqual(concurrency(source, "cancel-in-progress"), "${{ github.event_name == 'pull_request' }}")
        # It may read which commit passed.
        self.assertRegex(without_comments(source), r"\npermissions:\n  contents: read\n\s*actions: read\n")

    def test_the_lint_of_changed_lines_is_a_pull_requests(self):
        """It judges what a change touched, `ship` requires it, and no tool
        reads a run of it on `main`."""
        self.assertNotIn("quality.yml", self.on_main())
        source = without_comments((WORKFLOWS / "quality.yml").read_text(encoding="utf-8"))
        self.assertRegex(_block(source, "on"), r"(?m)^  pull_request:$")
        self.assertNotIn(PUSH_BEFORE, source)

    def test_the_faults_it_is_for(self):
        def workflow(group, cancel, body=""):
            return (f"on:\n  push:\n    branches: [main]\n\nconcurrency:\n  group: {group}\n"
                    f"  cancel-in-progress: {cancel}\n\njobs:\n  one:\n{body}")

        before = "    env:\n      X: ${{ github.event.before }}\n"
        self.assertTrue(pushes_to_main(workflow("a", "false")))
        for name, source, uses, wrong in (
            ("one at a time", workflow("gate-main", "false"), {}, 0),
            ("on a pull request only", workflow("gate-main", "${{ github.event_name == 'pull_request' }}"), {}, 0),
            ("cancelled at work", workflow("gate-main", "true"), {}, 1),
            ("compares with the push before", workflow("gate-main", "false", before), {}, 1),
            ("an action of its does", workflow("gate-main", "false"), {"scope": before}, 1),
            ("only says so", workflow("gate-main", "false", "  # never github.event.before\n"), {}, 0),
            ("a run for each commit", workflow("gate-${{ github.sha }}", "true", before), {"scope": before}, 0),
        ):
            with self.subTest(name):
                self.assertEqual(len(faults(source, uses)), wrong)

    def test_the_actions_of_the_gate_are_read_too(self):
        names = {path.parent.name for path in actions_used((WORKFLOWS / "tests.yml").read_text(encoding="utf-8"))}
        self.assertLessEqual({"rust-gate-scope", "site-checks"}, names)

    def test_a_run_for_the_engine_starts_for_its_crates(self):
        # The engine is `src/` and `crates/`. A list of paths with one and not
        # the other lets a change to the rules or the maps through unseen.
        for path in sorted(WORKFLOWS.glob("*.yml")):
            source = without_comments(path.read_text(encoding="utf-8"))
            for folder, other in (("src/**", "crates/**"), ("crates/**", "src/**")):
                with self.subTest(workflow=path.name, folder=folder):
                    if f'"{folder}"' in source:
                        self.assertIn(f'"{other}"', source)

    def test_pull_request_runs_are_still_keyed_on_the_pull_request(self):
        """On a pull request a newer push supersedes an older one, and
        cancelling is savings."""
        for name in ("tests.yml", "quality.yml", "collaboration-policy.yml"):
            with self.subTest(workflow=name):
                group = concurrency((WORKFLOWS / name).read_text(encoding="utf-8"), "group")
                self.assertIsNotNone(group, f"{name} lost its concurrency group")
                self.assertIn("github.event.pull_request.number", group)

    def of_pull_requests(self) -> dict[str, str]:
        found = {path.name: path.read_text(encoding="utf-8") for path in sorted(WORKFLOWS.glob("*.yml"))}
        return {name: source for name, source in found.items() if runs_on_pull_requests(source)}

    def test_a_replaced_run_of_a_pull_request_gives_up_its_runner(self):
        """`ship` reads the checks of the newest commit. A run for an older one
        that is left at work holds a runner the gate is waiting for, and where
        the group is the pull request's the newer run stands behind it."""
        checked = self.of_pull_requests()
        # Were the parser to stop matching, there would be nothing to hold.
        self.assertLessEqual({"tests.yml", "quality.yml", "wasm-qualify.yml", "speed.yml"}, set(checked))
        for name, source in checked.items():
            if name in LEFT_TO_FINISH:
                continue
            with self.subTest(workflow=name):
                self.assertIn(
                    concurrency(source, "cancel-in-progress"), ENDS_AT_THE_NEXT_PUSH,
                    f"{name} runs on pull requests and leaves a replaced run at work: end it at the "
                    "next push, or say in LEFT_TO_FINISH why it costs nothing")

    def test_what_is_left_to_finish_is_still_left_to_finish(self):
        """A name stays on that list only while it is true of the workflow."""
        checked = self.of_pull_requests()
        for name, why in LEFT_TO_FINISH.items():
            with self.subTest(workflow=name):
                self.assertTrue(why)
                self.assertIn(name, checked, f"{name} no longer runs on pull requests")
                self.assertNotIn(concurrency(checked[name], "cancel-in-progress"), ENDS_AT_THE_NEXT_PUSH)
        # What `site-rehearsal.yml` is excused by.
        publish = (WORKFLOWS / "to-test-auto-30.yml").read_text(encoding="utf-8")
        self.assertIn("uses: ./.github/workflows/to-test-auto-30.yml", checked["site-rehearsal.yml"])
        self.assertIn("inputs.rehearsal", concurrency(publish, "group"))
        self.assertEqual(concurrency(publish, "cancel-in-progress"), "${{ inputs.rehearsal || false }}")

    def test_an_engine_built_by_hand_is_never_ended_for_another(self):
        """`wasm-qualify` builds an engine for a pull request and, started by
        hand, for an experiment: the first is replaced by a push, the second
        is its commit's own."""
        source = (WORKFLOWS / "wasm-qualify.yml").read_text(encoding="utf-8")
        group = concurrency(source, "group")
        self.assertIn("github.event.pull_request.number", group)
        self.assertIn("inputs.source_ref", group)
        self.assertEqual(concurrency(source, "cancel-in-progress"), "${{ github.event_name == 'pull_request' }}")


if __name__ == "__main__":
    unittest.main()
