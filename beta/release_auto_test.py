#!/usr/bin/env python3
"""The daily release: release-auto-daily's own step, run for real.

civvis.ai/download links `releases/latest/download/<asset>`, and from
v0.6.1 (2026-08-07) to v0.7.0 (2026-12-09) nobody pushed a release tag, so the
page handed out a four-month-old program while the site moved every six hours.
`release-auto-daily` now cuts a release once a day from the commit `/` serves,
by calling release.yml with a tag and a commit. It runs on a schedule, on main
only, so a slip in it would first show as a release that should not exist, or
as the download page going stale again with nobody noticing.

So this takes the step that decides out of the workflow file as it ships and
runs it against a small repository, with a `curl` that answers `/`'s
`build.json` from a file; and it reads the two files for the wiring between
them: the step's outputs reach release.yml, and release.yml builds, checks and
tags the commit it is handed rather than the head of main.

    python3 beta/release_auto_test.py
"""

from __future__ import annotations

import os
import pathlib
import re
import subprocess
import sys
import tempfile
import textwrap
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORKFLOWS = ROOT / ".github" / "workflows"
DAILY = WORKFLOWS / "release-auto-daily.yml"
RELEASE = WORKFLOWS / "release.yml"
STEP = "Pick what civvis.ai serves and the next version"

#: `/`'s `build.json`, answered from a file. No file is a site that cannot be
#: reached, which is what `curl -f` says with exit 22.
CURL = textwrap.dedent(
    """\
    #!/bin/bash
    case "${@: -1}" in
      https://civvis.pages.dev/build.json) ;;
      *) echo "curl: not the site: ${@: -1}" >&2; exit 2 ;;
    esac
    [ -f "$SITE/build.json" ] || exit 22
    cat "$SITE/build.json"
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


def job(workflow: pathlib.Path, name: str) -> str:
    """The text of the job called `name`, up to the next job."""
    text = workflow.read_text(encoding="utf-8")
    jobs = text.split("\njobs:\n", 1)[1]
    found = re.search(rf"^  {re.escape(name)}:\n(.*?)(?=^  \S|\Z)", jobs, re.S | re.M)
    assert found, f"{workflow.name} has no job {name}"
    return found.group(1)


class Repo:
    """An origin with commits a, b, c on main and s beside it, and a runner's clone."""

    def __init__(self, scratch: str):
        self.scratch = pathlib.Path(scratch)
        self.origin = self.scratch / "origin.git"
        self.clone = self.scratch / "clone"
        self.site = self.scratch / "site"
        self.fakes = self.scratch / "bin"
        self.site.mkdir()
        self.fakes.mkdir()
        (self.fakes / "curl").write_text(CURL, encoding="utf-8")
        (self.fakes / "curl").chmod(0o755)
        self.env = {
            **os.environ,
            "PATH": f"{self.fakes}{os.pathsep}{os.environ['PATH']}",
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.invalid",
            "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.invalid",
            "SITE": str(self.site),
            "GITHUB_OUTPUT": str(self.scratch / "output"),
            "GITHUB_STEP_SUMMARY": str(self.scratch / "summary"),
        }
        self.work = self.scratch / "work"
        self.git("init", "-q", "--bare", str(self.origin), at=self.scratch)
        self.git("symbolic-ref", "HEAD", "refs/heads/main", at=self.origin)
        self.git("init", "-q", str(self.work), at=self.scratch)
        self.git("checkout", "-q", "-b", "main", at=self.work)
        self.commits = {}
        for name in "abc":
            self.commits[name] = self.commit(name)
        self.git("checkout", "-q", "-b", "beside", self.commits["a"], at=self.work)
        self.commits["s"] = self.commit("s")
        self.git("push", "-q", str(self.origin), "main", "beside", at=self.work)

    def git(self, *args: str, at: pathlib.Path) -> str:
        return subprocess.run(
            ["git", *args], cwd=at, env=self.env, check=True, capture_output=True, text=True
        ).stdout.strip()

    def commit(self, name: str) -> str:
        self.git("commit", "-q", "--allow-empty", "-m", name, at=self.work)
        return self.git("rev-parse", "HEAD", at=self.work)

    def state(self, *, tags: dict[str, str], front: str | None) -> None:
        """Which commit each tag names and what `/` serves; None is unreadable."""
        for tag, commit in tags.items():
            self.git("tag", "-f", tag, self.commits.get(commit, commit), at=self.origin)
        if self.clone.exists():
            self.git("fetch", "-q", "--tags", "--force", "origin", at=self.clone)
        else:
            self.git("clone", "-q", str(self.origin), str(self.clone), at=self.scratch)
        path = self.site / "build.json"
        path.unlink(missing_ok=True)
        if front is not None:
            path.write_text('{"commit": "%s"}' % self.commits.get(front, front), encoding="utf-8")

    def run(self, script: str) -> tuple[int, dict[str, str], str]:
        """Run the step as the runner does; its exit, its outputs and what it said."""
        output = pathlib.Path(self.env["GITHUB_OUTPUT"])
        output.write_text("", encoding="utf-8")
        path = self.scratch / "step.sh"
        path.write_text(script, encoding="utf-8")
        done = subprocess.run(
            ["bash", "-e", str(path)], cwd=self.clone, env=self.env,
            capture_output=True, text=True,
        )
        outputs = dict(line.split("=", 1) for line in output.read_text(encoding="utf-8").splitlines())
        return done.returncode, outputs, done.stdout + done.stderr


class ThePickStep(unittest.TestCase):
    """Release what `/` serves, as the next patch version, forward, or nothing."""

    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.repo = Repo(scratch.name)
        self.script = step(DAILY, STEP)
        # Nothing for the runner to fill in: what runs here is what runs there.
        self.assertNotIn("${{", self.script)

    def pick(self, *, tags, front):
        self.repo.state(tags=tags, front=front)
        code, outputs, said = self.repo.run(self.script)
        self.assertEqual(code, 0, said)
        return outputs, said

    def test_it_releases_what_the_front_page_serves_as_the_next_patch(self):
        outputs, said = self.pick(tags={"v0.7.0": "a"}, front="b")
        self.assertEqual(outputs, {"go": "true", "tag": "v0.7.1", "sha": self.repo.commits["b"]}, said)

    def test_it_releases_the_front_page_not_the_head_of_main(self):
        outputs, _ = self.pick(tags={"v0.7.0": "a"}, front="b")
        self.assertNotEqual(outputs["sha"], self.repo.commits["c"])

    def test_a_release_that_already_holds_the_site_builds_nothing(self):
        outputs, said = self.pick(tags={"v0.7.0": "b"}, front="b")
        self.assertEqual(outputs, {"go": "false"})
        self.assertIn("already holds", said)

    def test_it_only_moves_forward(self):
        # Somebody released c by hand; the site still serves b.
        outputs, said = self.pick(tags={"v0.7.0": "c"}, front="b")
        self.assertEqual(outputs, {"go": "false"})
        self.assertIn("only moves forward", said)

    def test_a_site_serving_something_not_on_main_is_not_released(self):
        outputs, said = self.pick(tags={"v0.7.0": "a"}, front="s")
        self.assertEqual(outputs, {"go": "false"})
        self.assertIn("not on main", said)

    def test_not_knowing_what_the_site_serves_releases_nothing(self):
        unknown = "0123456789abcdef0123456789abcdef01234567"
        for front in (None, "unknown", unknown, "main"):
            with self.subTest(front=front):
                outputs, said = self.pick(tags={"v0.7.0": "a"}, front=front)
                self.assertEqual(outputs, {"go": "false"})
                self.assertIn("could not read", said)

    def test_versions_are_counted_as_versions_and_only_vx_y_z_counts(self):
        # v0.10.0 is newer than v0.9.0 though it sorts first as text; the hot
        # seat prerelease's tag and a release candidate are not releases here.
        tags = {"v0.9.0": "a", "v0.10.0": "a", "hotseat": "b", "v0.11.0-rc1": "a", "vnext": "a"}
        outputs, said = self.pick(tags=tags, front="b")
        self.assertEqual(outputs, {"go": "true", "tag": "v0.10.1", "sha": self.repo.commits["b"]}, said)

    def test_a_minor_version_pushed_by_hand_is_counted_on_from(self):
        outputs, _ = self.pick(tags={"v0.7.3": "a", "v0.8.0": "a"}, front="b")
        self.assertEqual(outputs["tag"], "v0.8.1")

    def test_with_no_release_tag_at_all_nothing_is_invented(self):
        outputs, said = self.pick(tags={"hotseat": "a"}, front="b")
        self.assertEqual(outputs, {"go": "false"})
        self.assertIn("no vX.Y.Z tag", said)


class TheWiring(unittest.TestCase):
    """What the step picks is what release.yml builds, checks and tags."""

    def test_the_daily_run_hands_its_pick_to_release_yml(self):
        call = job(DAILY, "release")
        self.assertIn("uses: ./.github/workflows/release.yml", call)
        self.assertIn("needs.pick.outputs.go == 'true'", call)
        self.assertIn("tag: ${{ needs.pick.outputs.tag }}", call)
        self.assertIn("sha: ${{ needs.pick.outputs.sha }}", call)
        pick = job(DAILY, "pick")
        for name in ("go", "tag", "sha"):
            self.assertIn(f"{name}: ${{{{ steps.pick.outputs.{name} }}}}", pick)

    def test_release_yml_can_be_called_with_a_tag_and_a_commit(self):
        text = RELEASE.read_text(encoding="utf-8")
        trigger = text.split("\non:\n", 1)[1].split("\npermissions:", 1)[0]
        call = trigger.split("workflow_call:", 1)[1].split("workflow_dispatch:", 1)[0]
        for name in ("tag", "sha"):
            self.assertRegex(call, rf"\n      {name}:\n(        .*\n)*?        required: true")
        # The pushed tag still releases, as it always has.
        self.assertIn('tags: ["v*"]', trigger)

    def test_release_yml_builds_and_checks_the_commit_it_is_handed(self):
        for name in ("build", "publish"):
            with self.subTest(job=name):
                self.assertRegex(
                    job(RELEASE, name),
                    r"- uses: actions/checkout@v4\n\s+with:\n(\s+#.*\n)*\s+ref: \$\{\{ inputs\.sha \}\}",
                )

    def test_a_called_run_publishes_and_tags_that_commit_as_the_latest(self):
        publish = job(RELEASE, "publish")
        condition = re.search(r"^    if: (.+)$", publish, re.M).group(1)
        self.assertIn("inputs.tag != ''", condition)
        self.assertIn("startsWith(github.ref, 'refs/tags/v')", condition)
        self.assertIn("tag_name: ${{ inputs.tag || github.ref_name }}", publish)
        self.assertIn("target_commitish: ${{ inputs.sha || github.sha }}", publish)
        self.assertIn('make_latest: "true"', publish)


if __name__ == "__main__":
    sys.exit(0 if unittest.main(exit=False, verbosity=2).result.wasSuccessful() else 1)
