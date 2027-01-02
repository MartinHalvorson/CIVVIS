"""`cargo-test` still carries the whole Rust gate now that it is several jobs.

`tests.yml` runs the gate's compiles side by side: `cargo-test` runs the
library's unit tests while `rust-target-tests` and `rust-warnings` build the
rest. Only `cargo-test` is required on `main`, so the split is safe only
while three things hold, and each is checked here against the workflow as it
is written:

* the last step of `cargo-test` reads the other jobs (`tools/ci_gate.py`) and
  every job of the workflow is accounted for in that call, the repository's
  ratchets among them (`repository-ratchets`, which compiles nothing);
* `cargo-test` itself waits on nothing, so its check run exists from the
  first second of a run;
* the two test jobs between them select every test target the crate has.

`rust-target-tests` builds once, with the `developer-tools` feature on, for the
shipping binaries, the integration tests and the developer tools alike. That
is a fair test of what ships only while the feature adds to the library and
changes nothing in it, and while something still compiles every target
without it. `OneBuildForTheSmallerTests` holds both.
"""

from pathlib import Path
import re
import sys
import unittest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))

import ci_gate  # noqa: E402
import civvis_collab as collab  # noqa: E402

WORKFLOW = ROOT / ".github" / "workflows" / "tests.yml"


def job(name, status="completed", conclusion="success"):
    return {"name": name, "status": status, "conclusion": conclusion}


def workflow_jobs(workflow: Path = WORKFLOW) -> dict:
    """Each job of a workflow, tests.yml unless named, and its text, comments stripped.

    Read as text on purpose: a runner's Python has no YAML parser, and the
    stripping is what keeps a job named in a comment from counting.
    """
    lines = []
    for line in workflow.read_text(encoding="utf-8").splitlines():
        head, _, _ = line.partition("#")
        if head.strip():
            lines.append(head.rstrip())
    jobs: dict = {}
    name = None
    inside = False
    for line in lines:
        if line.startswith("jobs:"):
            inside = True
            continue
        if not inside:
            continue
        found = re.match(r"^  ([A-Za-z][\w-]*):$", line)
        if found:
            name = found.group(1)
            jobs[name] = []
        elif name:
            jobs[name].append(line)
    return {name: "\n".join(body) for name, body in jobs.items()}


def gate_arguments(flag: str) -> list:
    return re.findall(rf"{flag} ([\w-]+)", workflow_jobs()["cargo-test"])


class TheVerdict(unittest.TestCase):
    LANE = ("rust-target-tests", "rust-warnings")
    ADVISORY = ("some-advice",)
    SITE = ("published-build",)

    def judge(self, jobs, rust_gate=True, push=False, site_gate=False, on_main=None):
        return ci_gate.verdict(
            jobs, own="cargo-test", rust_lane=self.LANE,
            advisory=self.ADVISORY, rust_gate=rust_gate,
            pull_request_only=("scope",), push=push,
            site_lane=self.SITE, site_gate=site_gate, on_main=on_main)

    def run_of(self, **overrides):
        jobs = {name: job(name) for name in ("scope", "cargo-test", *self.LANE)}
        jobs["cargo-test"] = job("cargo-test", "in_progress", None)
        jobs.update({name.replace("_", "-"): value for name, value in overrides.items()})
        return [value for value in jobs.values() if value is not None]

    def test_every_other_job_passing_passes(self):
        self.assertEqual(self.judge(self.run_of()), (ci_gate.PASSED, []))

    def test_one_failed_job_fails_the_gate_and_is_named(self):
        state, lines = self.judge(
            self.run_of(rust_warnings=job("rust-warnings", conclusion="failure")))
        self.assertEqual(state, ci_gate.FAILED)
        self.assertEqual(lines, ["rust-warnings: failure"])

    def test_a_job_that_may_be_skipped_does_not_end_the_reading(self):
        """The jobs are read in the order of their names. One that is let
        off (a Rust job a change does not need, the pull request's own job
        on a push) is passed over, and the jobs after it are still read: a
        `break` there for the `continue` passed every job later in the
        alphabet unread, and no test noticed."""
        skipped = {name.replace("-", "_"): job(name, conclusion="skipped") for name in self.LANE}
        later = job("zz-a-later-job", conclusion="failure")
        # A change that does not need Rust: the Rust jobs are skipped, the one after them failed.
        self.assertEqual(self.judge(self.run_of(**skipped, zz_a_later_job=later), rust_gate=False),
                         (ci_gate.FAILED, ["zz-a-later-job: failure"]))
        self.assertEqual(self.judge(self.run_of(**skipped, zz_a_later_job=job("zz-a-later-job", "in_progress", None)),
                                    rust_gate=False), (ci_gate.PENDING, ["zz-a-later-job: in_progress"]))
        # A push: the pull request's own job is skipped, the one after it failed.
        self.assertEqual(self.judge(self.run_of(scope=job("scope", conclusion="skipped"), zz_a_later_job=later), push=True),
                         (ci_gate.FAILED, ["zz-a-later-job: failure"]))
        # And this job itself, and one that does not gate, are passed over, not stopped at.
        state, lines = ci_gate.verdict(
            [job("a-first-job", "in_progress", None), job("b-later", conclusion="failure")], own="a-first-job")
        self.assertEqual((state, lines), (ci_gate.FAILED, ["b-later: failure"]))
        state, lines = ci_gate.verdict(
            [job("a-first-job", "in_progress", None), job("b-advisory", conclusion="failure"),
             job("c-later", conclusion="failure")], own="a-first-job", advisory=("b-advisory",))
        self.assertEqual((state, lines), (ci_gate.FAILED, ["c-later: failure"]))

    def test_asked_nothing_it_takes_the_strict_reading(self):
        """What `verdict` assumes of a caller that does not say: the change
        needs Rust, this is not a push, the site's check binds."""
        jobs = [job("cargo-test", "in_progress", None), job("rust-target-tests", conclusion="skipped"), job("scope")]
        self.assertEqual(ci_gate.verdict(jobs, own="cargo-test", rust_lane=("rust-target-tests",)),
                         (ci_gate.FAILED, ["rust-target-tests: skipped"]))
        jobs = [job("cargo-test", "in_progress", None), job("scope", conclusion="skipped")]
        self.assertEqual(ci_gate.verdict(jobs, own="cargo-test", pull_request_only=("scope",)),
                         (ci_gate.FAILED, ["scope: skipped"]))
        jobs = [job("cargo-test", "in_progress", None), job("published-build", "in_progress", None)]
        self.assertEqual(ci_gate.verdict(jobs, own="cargo-test", site_lane=("published-build",)),
                         (ci_gate.PENDING, ["published-build: in_progress"]))

    def test_a_failure_does_not_wait_for_the_jobs_still_running(self):
        state, lines = self.judge(self.run_of(
            rust_warnings=job("rust-warnings", conclusion="failure"),
            rust_target_tests=job("rust-target-tests", "in_progress", None)))
        self.assertEqual(state, ci_gate.FAILED)
        self.assertIn("rust-warnings: failure", lines)

    def test_an_unfinished_job_is_waited_for(self):
        for status in ("queued", "in_progress", "waiting", "pending"):
            with self.subTest(status=status):
                state, lines = self.judge(self.run_of(
                    rust_target_tests=job("rust-target-tests", status, None)))
                self.assertEqual(state, ci_gate.PENDING)
                self.assertEqual(lines, [f"rust-target-tests: {status}"])

    def test_a_rust_job_the_run_has_not_listed_yet_is_waited_for(self):
        """A job behind `needs:` may not be listed until what it needs ends."""
        state, lines = self.judge(self.run_of(rust_warnings=None))
        self.assertEqual(state, ci_gate.PENDING)
        self.assertEqual(lines, ["rust-warnings: not started"])

    def test_a_needed_job_is_waited_for_by_name_then_held_to_a_pass(self):
        """`paired-cost` reads `paired-cost-baseline` this way before it
        downloads the binary that job built."""
        own = job("paired-cost", "in_progress", None)

        def judge(*others):
            return ci_gate.verdict([own, *others], own="paired-cost",
                                   needs=("paired-cost-baseline",))

        self.assertEqual(judge(), (ci_gate.PENDING,
                                   ["paired-cost-baseline: not started"]))
        self.assertEqual(judge(job("paired-cost-baseline", "in_progress", None))[0],
                         ci_gate.PENDING)
        self.assertEqual(judge(job("paired-cost-baseline")), (ci_gate.PASSED, []))
        for conclusion in ("failure", "cancelled", "skipped", "timed_out"):
            with self.subTest(conclusion=conclusion):
                self.assertEqual(
                    judge(job("paired-cost-baseline", "completed", conclusion)),
                    (ci_gate.FAILED, [f"paired-cost-baseline: {conclusion}"]))

    def test_no_other_verdict_is_a_pass(self):
        for conclusion in ("failure", "cancelled", "timed_out", "skipped",
                           "neutral", "action_required", "stale", "", None):
            with self.subTest(conclusion=conclusion):
                state, _ = self.judge(self.run_of(
                    rust_target_tests=job("rust-target-tests", conclusion=conclusion)))
                self.assertEqual(state, ci_gate.FAILED)

    def test_skipped_rust_jobs_pass_only_when_the_change_needs_no_rust(self):
        skipped = {name.replace("-", "_"): job(name, conclusion="skipped")
                   for name in self.LANE}
        self.assertEqual(self.judge(self.run_of(**skipped), rust_gate=False),
                         (ci_gate.PASSED, []))
        state, lines = self.judge(self.run_of(**skipped), rust_gate=True)
        self.assertEqual(state, ci_gate.FAILED)
        self.assertEqual(len(lines), len(self.LANE))

    def test_a_skipped_scope_job_is_never_a_pass_on_a_pull_request(self):
        """`scope` failing or being skipped is how the Rust jobs would all be
        skipped on a change that needs them."""
        for rust_gate in (True, False):
            with self.subTest(rust_gate=rust_gate):
                state, lines = self.judge(
                    self.run_of(scope=job("scope", conclusion="skipped")),
                    rust_gate=rust_gate)
                self.assertEqual(state, ci_gate.FAILED)
                self.assertEqual(lines, ["scope: skipped"])

    def test_a_push_does_not_start_scope_and_is_held_to_the_rust_jobs_all_the_same(self):
        """★ On a push `scope` has nothing to decide and is not started
        (tests.yml says what its place in the queue cost). That excuses the
        one job's being skipped and nothing else: the jobs it would have
        started are still waited for and still have to pass."""
        unstarted = job("scope", conclusion="skipped")
        self.assertEqual(self.judge(self.run_of(scope=unstarted), push=True), (ci_gate.PASSED, []))
        # Skipped, and only skipped.
        for conclusion in ("failure", "cancelled", "timed_out", ""):
            with self.subTest(scope=conclusion):
                state, lines = self.judge(self.run_of(scope=job("scope", conclusion=conclusion)), push=True)
                self.assertEqual((state, lines), (ci_gate.FAILED, [f"scope: {conclusion or 'no conclusion'}"]))
        # The Rust jobs skipped with it are a failure: a push always needs them.
        skipped = {name.replace("-", "_"): job(name, conclusion="skipped") for name in self.LANE}
        state, lines = self.judge(self.run_of(scope=unstarted, **skipped), push=True)
        self.assertEqual(state, ci_gate.FAILED)
        self.assertEqual(lines, [f"{name}: skipped" for name in sorted(self.LANE)])
        # They are waited for, listed or not yet.
        waiting = self.run_of(scope=unstarted, rust_target_tests=job("rust-target-tests", "queued", None))
        self.assertEqual(self.judge(waiting, push=True), (ci_gate.PENDING, ["rust-target-tests: queued"]))
        unlisted = self.run_of(scope=unstarted, rust_warnings=None)
        self.assertEqual(self.judge(unlisted, push=True), (ci_gate.PENDING, ["rust-warnings: not started"]))
        # No other job's skip is excused by the event.
        state, lines = self.judge(
            self.run_of(scope=unstarted) + [job("repository-ratchets", conclusion="skipped")], push=True)
        self.assertEqual((state, lines), (ci_gate.FAILED, ["repository-ratchets: skipped"]))
        # And the job has to be named: the event alone excuses nothing.
        state, lines = ci_gate.verdict(
            self.run_of(scope=unstarted), own="cargo-test", rust_lane=self.LANE,
            advisory=self.ADVISORY, push=True)
        self.assertEqual((state, lines), (ci_gate.FAILED, ["scope: skipped"]))

    def test_a_job_nobody_named_is_held_to_a_pass(self):
        """Discovered, not listed: a job added to the workflow tomorrow gates
        the merge without anybody remembering to add it here."""
        state, lines = self.judge(
            self.run_of() + [job("a-new-job", conclusion="failure")])
        self.assertEqual((state, lines), (ci_gate.FAILED, ["a-new-job: failure"]))

    def test_advisory_jobs_are_not_read(self):
        jobs = self.run_of() + [job("some-advice", conclusion="failure")]
        self.assertEqual(self.judge(jobs), (ci_gate.PASSED, []))
        jobs = self.run_of() + [job("some-advice", "in_progress", None)]
        self.assertEqual(self.judge(jobs), (ci_gate.PASSED, []))

    def test_a_run_that_does_not_list_this_job_is_not_trusted(self):
        state, lines = self.judge([job("scope"), job("cargo-test (1)")])
        self.assertEqual(state, ci_gate.FAILED)
        self.assertIn("cargo-test", lines[0])


class TheSiteCheck(unittest.TestCase):
    """`published-build` holds a pull request, unless the change touches
    nothing but tooling or the same job failed on the `main` it was tested
    with."""

    HELD = ("published-build: failure, and it did not fail on the main this was "
            "tested with: it is this change's, or a flake (read it with "
            "`python3 tools/civvis_collab.py why`, re-run the failed jobs if it is one)")
    EXCUSED = ("published-build: failed here and on the main this was tested with, "
               "so it is not held against this change")
    WAITING = "published-build: failed here; waiting for the same job on the main this was tested with"
    BEYOND = ("published-build: it failed on the main this was tested with too, but not only as it "
              "failed there: {} failed here and did not fail there. That is this change's, or a flake "
              "(read it with `python3 tools/civvis_collab.py why`, re-run the failed jobs if it is one)")

    def judge(self, site, *, site_gate=True, on_main=None, **more):
        jobs = [job("scope"), job("cargo-test", "in_progress", None),
                *(job(name) for name in TheVerdict.LANE)]
        if site is not None:
            jobs.append(site)
        return ci_gate.verdict(
            jobs, own="cargo-test", rust_lane=TheVerdict.LANE,
            pull_request_only=("scope",), site_lane=("published-build",),
            site_gate=site_gate, on_main=on_main, **more)

    def asked(self, answer):
        calls = []

        def on_main(name):
            calls.append(name)
            return answer

        return on_main, calls

    def test_a_pass_passes_and_main_is_not_asked(self):
        on_main, calls = self.asked("failure")
        self.assertEqual(self.judge(job("published-build"), on_main=on_main), (ci_gate.PASSED, []))
        self.assertEqual(calls, [])

    def test_it_is_waited_for(self):
        for status in ("queued", "in_progress"):
            with self.subTest(status=status):
                self.assertEqual(self.judge(job("published-build", status, None)),
                                 (ci_gate.PENDING, [f"published-build: {status}"]))
        # And by name, before the run has listed it.
        self.assertEqual(self.judge(None), (ci_gate.PENDING, ["published-build: not started"]))

    def test_a_failure_that_main_does_not_have_is_the_changes(self):
        for there in ("success", "", "cancelled", "skipped", "timed_out", "neutral", "FAILURE", "failed"):
            with self.subTest(on_main=there):
                on_main, calls = self.asked(there)
                self.assertEqual(self.judge(job("published-build", conclusion="failure"), on_main=on_main),
                                 (ci_gate.FAILED, [self.HELD]))
                self.assertEqual(calls, ["published-build"])
        # Nobody to ask is not an excuse either.
        self.assertEqual(self.judge(job("published-build", conclusion="failure")),
                         (ci_gate.FAILED, [self.HELD]))

    def test_a_failure_that_main_has_too_is_not_held_against_the_change(self):
        on_main, calls = self.asked(ci_gate.ON_MAIN_FAILED)
        self.assertEqual(ci_gate.ON_MAIN_FAILED, "failure")
        self.assertEqual(self.judge(job("published-build", conclusion="failure"), on_main=on_main),
                         (ci_gate.PASSED, [self.EXCUSED]))
        self.assertEqual(calls, ["published-build"])

    def test_the_excuse_is_as_wide_as_what_main_fails_and_no_wider(self):
        failed = job("published-build", conclusion="failure")
        on_main, _ = self.asked(ci_gate.ON_MAIN_FAILED)
        asked = []

        def beyond(answer):
            def ask(name, found):
                asked.append((name, found))
                return answer
            return ask

        # Something failed here that did not fail there: the change's.
        self.assertEqual(self.judge(failed, on_main=on_main, beyond=beyond(["b_test.py", 'the step "Bundle budget"'])),
                         (ci_gate.FAILED, [self.BEYOND.format('b_test.py, the step "Bundle budget"')]))
        # It is asked about the job of this run, by name.
        self.assertEqual(asked, [("published-build", failed)])
        # Nothing did: main's, as before.
        self.assertEqual(self.judge(failed, on_main=on_main, beyond=beyond([])), (ci_gate.PASSED, [self.EXCUSED]))
        # They cannot be compared: main's, and it says it could not look.
        self.assertEqual(self.judge(failed, on_main=on_main, beyond=beyond(None)),
                         (ci_gate.PASSED, [self.EXCUSED + " (what failed in each could not be compared)"]))

    def test_what_is_beyond_main_is_asked_only_of_a_failure_main_has(self):
        def never(name, found):
            self.fail("asked what is beyond main of a failure main does not have")

        for there in ("success", "", ci_gate.ON_MAIN_PENDING):
            with self.subTest(on_main=there):
                on_main, _ = self.asked(there)
                state, _ = self.judge(job("published-build", conclusion="failure"), on_main=on_main, beyond=never)
                self.assertNotEqual(state, ci_gate.PASSED)
        on_main, _ = self.asked(ci_gate.ON_MAIN_FAILED)
        self.assertEqual(self.judge(job("published-build"), on_main=on_main, beyond=never), (ci_gate.PASSED, []))

    def test_it_excuses_that_one_job_and_no_other(self):
        on_main, _ = self.asked(ci_gate.ON_MAIN_FAILED)
        jobs = [job("scope"), job("cargo-test", "in_progress", None),
                job("rust-target-tests"), job("rust-warnings", conclusion="failure"),
                job("published-build", conclusion="failure")]
        state, lines = ci_gate.verdict(
            jobs, own="cargo-test", rust_lane=TheVerdict.LANE, pull_request_only=("scope",),
            site_lane=("published-build",), on_main=on_main)
        self.assertEqual((state, lines), (ci_gate.FAILED, ["rust-warnings: failure"]))
        # Nor a job that is not the site's: `main` is never asked about it.
        on_main, calls = self.asked(ci_gate.ON_MAIN_FAILED)
        state, lines = ci_gate.verdict(
            [job("cargo-test", "in_progress", None), job("scope"), *(job(name) for name in TheVerdict.LANE),
             job("published-build"), job("a-new-job", conclusion="failure")],
            own="cargo-test", rust_lane=TheVerdict.LANE, pull_request_only=("scope",),
            site_lane=("published-build",), on_main=on_main)
        self.assertEqual((state, lines, calls), (ci_gate.FAILED, ["a-new-job: failure"], []))

    def test_while_mains_own_run_is_unfinished_the_gate_waits(self):
        on_main, _ = self.asked(ci_gate.ON_MAIN_PENDING)
        self.assertEqual(ci_gate.ON_MAIN_PENDING, "pending")
        self.assertEqual(self.judge(job("published-build", conclusion="failure"), on_main=on_main),
                         (ci_gate.PENDING, [self.WAITING]))

    def test_only_a_failure_can_be_excused(self):
        """A cancelled, timed-out or skipped job tested nothing: `main`
        having failed it says nothing about that."""
        for conclusion in ("cancelled", "timed_out", "skipped", "neutral", "action_required", ""):
            with self.subTest(conclusion=conclusion):
                on_main, calls = self.asked(ci_gate.ON_MAIN_FAILED)
                self.assertEqual(self.judge(job("published-build", conclusion=conclusion), on_main=on_main),
                                 (ci_gate.FAILED, [f"published-build: {conclusion or 'no conclusion'}"]))
                self.assertEqual(calls, [])

    def test_a_push_is_not_held_to_it(self):
        """`--site-gate false`: not read and not waited for, whatever it
        says, as an advisory job is not."""
        on_main, calls = self.asked("success")
        for site in (job("published-build", conclusion="failure"), job("published-build", "in_progress", None),
                     job("published-build", "queued", None), job("published-build"), None):
            with self.subTest(site=site):
                self.assertEqual(self.judge(site, site_gate=False, on_main=on_main), (ci_gate.PASSED, []))
        self.assertEqual(calls, [])

    def test_naming_it_advisory_as_well_still_means_advisory(self):
        on_main, calls = self.asked("success")
        jobs = [job("scope"), job("cargo-test", "in_progress", None), *(job(name) for name in TheVerdict.LANE),
                job("published-build", conclusion="failure")]
        self.assertEqual(ci_gate.verdict(
            jobs, own="cargo-test", rust_lane=TheVerdict.LANE, pull_request_only=("scope",),
            advisory=("published-build",), site_lane=("published-build",), on_main=on_main),
            (ci_gate.PASSED, []))
        self.assertEqual(calls, [])


class WhatMainSaidOfTheSameJob(unittest.TestCase):
    """`conclusion_on_main`: the job's verdict in `main`'s own run at the
    commit a pull request was tested with."""

    SHA = "a" * 40

    def ask(self, runs, jobs=None, *, job_name="published-build", sha=None, workflow="cargo-test"):
        asked = []

        def fetch(url, token):
            asked.append((url, token))
            if "/jobs?" in url:
                if isinstance(jobs, Exception):
                    raise jobs
                return {"jobs": jobs or []}
            if isinstance(runs, Exception):
                raise runs
            return {"workflow_runs": runs}

        said = ci_gate.conclusion_on_main(
            job_name, api="https://api.example", repository="an/example", workflow=workflow,
            sha=self.SHA if sha is None else sha, token="t", fetch=fetch)
        return said, asked

    @staticmethod
    def a_run(run_id=7, name="cargo-test", status="completed", created="2026-12-14T05:52:00Z"):
        return {"id": run_id, "name": name, "status": status, "created_at": created}

    def test_of_two_runs_at_that_commit_it_reads_the_one_made_last(self):
        """A run made again for the same commit is a new run with a new
        number; the newest is the one whose time is latest, and its number
        settles two made in the same second."""
        older = self.a_run(run_id=90, created="2026-12-14T05:52:00Z")
        newer = self.a_run(run_id=12, created="2026-12-14T06:10:00Z")
        for runs in ([older, newer], [newer, older]):
            _, asked = self.ask(runs, [job("published-build", conclusion="failure")])
            self.assertIn("/actions/runs/12/jobs?", asked[1][0])
        twin = self.a_run(run_id=91, created="2026-12-14T05:52:00Z")
        for runs in ([older, twin], [twin, older]):
            _, asked = self.ask(runs, [job("published-build", conclusion="failure")])
            self.assertIn("/actions/runs/91/jobs?", asked[1][0])

    def test_it_asks_for_the_push_run_of_this_workflow_at_that_commit(self):
        said, asked = self.ask([self.a_run()], [job("published-build", conclusion="failure")])
        self.assertEqual(said, ci_gate.ON_MAIN_FAILED)
        self.assertEqual([url for url, _ in asked], [
            f"https://api.example/repos/an/example/actions/runs?head_sha={self.SHA}&event=push&per_page=50",
            "https://api.example/repos/an/example/actions/runs/7/jobs?filter=latest&per_page=100"])
        self.assertEqual({token for _, token in asked}, {"t"})

    def test_what_the_job_concluded_there_is_what_is_answered(self):
        for conclusion in ("success", "failure", "cancelled", "skipped", "timed_out"):
            with self.subTest(conclusion=conclusion):
                said, _ = self.ask([self.a_run()], [job("scope"), job("published-build", conclusion=conclusion)])
                self.assertEqual(said, conclusion)
        said, _ = self.ask([self.a_run()], [job("published-build", conclusion="FAILURE")])
        self.assertEqual(said, "failure")

    def test_a_job_still_at_work_there_is_pending(self):
        for status in ("queued", "in_progress", "waiting"):
            with self.subTest(status=status):
                said, _ = self.ask([self.a_run(status="in_progress")], [job("published-build", status, None)])
                self.assertEqual(said, ci_gate.ON_MAIN_PENDING)
        # A run that has not listed the job yet is as unfinished.
        said, _ = self.ask([self.a_run(status="queued")], [job("scope")])
        self.assertEqual(said, ci_gate.ON_MAIN_PENDING)
        # A finished run without the job never had it.
        said, _ = self.ask([self.a_run()], [job("scope")])
        self.assertEqual(said, "")

    def test_another_workflows_run_at_that_commit_is_not_asked(self):
        said, asked = self.ask([self.a_run(3, "collaboration-policy"), self.a_run(4, "speed")],
                               [job("published-build", conclusion="failure")])
        self.assertEqual((said, len(asked)), ("", 1))
        said, asked = self.ask([self.a_run(3, "collaboration-policy"), self.a_run(9), self.a_run(4, "speed")],
                               [job("published-build", conclusion="failure")])
        self.assertEqual(said, "failure")
        self.assertIn("/actions/runs/9/jobs?", asked[1][0])

    def test_of_two_runs_there_the_newer_is_read(self):
        older = self.a_run(5, created="2026-12-14T05:52:00Z")
        newer = self.a_run(6, created="2026-12-14T06:30:00Z")
        for runs in ([older, newer], [newer, older]):
            _, asked = self.ask(runs, [job("published-build")])
            self.assertIn("/actions/runs/6/jobs?", asked[1][0])
        # The same second: the higher id.
        _, asked = self.ask([self.a_run(8), self.a_run(12), self.a_run(9)], [job("published-build")])
        self.assertIn("/actions/runs/12/jobs?", asked[1][0])

    #: `main`'s runs by the minute they were made: one at a time, so most
    #: were replaced while they waited.
    def after(self, *later, jobs, own="cancelled"):
        """What is said of a commit whose own run ended `own`, with `later`
        runs `(minute, id, conclusion)`; no conclusion is one unfinished."""
        def listed(minute, run_id, conclusion):
            return {**self.a_run(run_id, status="completed" if conclusion else "in_progress",
                                 created=f"2026-12-24T18:{minute:02}:00Z"), "conclusion": conclusion, "workflow_id": 55}

        asked = []

        def fetch(url, token):
            asked.append(url)
            if "/jobs?" in url:
                return {"jobs": jobs}
            if "/workflows/" in url:
                # As GitHub lists them: newest first, this commit's own too.
                return {"workflow_runs": [listed(*run) for run in sorted([*later, (10, 7, own)], reverse=True)]}
            return {"workflow_runs": [listed(10, 7, own)]}

        said = ci_gate.conclusion_on_main("published-build", api="https://api.example", repository="an/example",
                                          workflow="cargo-test", sha=self.SHA, token="t", fetch=fetch)
        return said, asked

    def test_a_commit_whose_run_was_replaced_was_tested_by_the_next_that_ran(self):
        failed = [job("published-build", conclusion="failure")]
        said, asked = self.after((12, 8, "cancelled"), (15, 9, "failure"), (30, 11, "success"), jobs=failed)
        self.assertEqual(said, ci_gate.ON_MAIN_FAILED)
        self.assertEqual(asked[1:], [
            "https://api.example/repos/an/example/actions/workflows/55/runs"
            "?branch=main&event=push&per_page=100&created=%3E%3D2026-12-24T18:10:00Z",
            "https://api.example/repos/an/example/actions/runs/9/jobs?filter=latest&per_page=100"])
        # An older run, listed because GitHub's filter goes by the second,
        # did not have the commit in it.
        said, asked = self.after((10, 6, "failure"), (15, 9, "success"), jobs=failed)
        self.assertIn("/runs/9/jobs?", asked[-1])

    def test_it_waits_for_that_run_and_no_other(self):
        at_work = [job("published-build", "in_progress", None)]
        self.assertEqual(self.after((12, 8, "cancelled"), (15, 9, None), jobs=at_work)[0], ci_gate.ON_MAIN_PENDING)
        # One still waiting for its turn has listed no job at all.
        self.assertEqual(self.after((15, 9, None), jobs=[])[0], ci_gate.ON_MAIN_PENDING)
        # Later runs that go on do not matter once it has a verdict.
        done = [job("published-build", conclusion="success")]
        self.assertEqual(self.after((15, 9, "success"), (30, 11, None), jobs=done)[0], "success")

    def test_a_commit_no_run_has_tested_is_no_excuse(self):
        said, asked = self.after((12, 8, "cancelled"), jobs=[job("published-build", conclusion="failure")])
        self.assertEqual((said, len(asked)), ("", 2))

    def test_a_commit_with_a_verdict_of_its_own_asks_no_further(self):
        for own in ("success", "failure", None):
            with self.subTest(own=own):
                _, asked = self.after((15, 9, "failure"), jobs=[job("published-build")], own=own)
                self.assertEqual(len(asked), 2)
                self.assertIn("/runs/7/jobs?", asked[1])

    def test_nothing_to_read_is_no_excuse(self):
        import urllib.error
        self.assertEqual(self.ask([self.a_run()], [job("published-build", conclusion="failure")], sha=""), ("", []))
        self.assertEqual(self.ask([], [])[0], "")
        for error in (urllib.error.URLError("down"), TimeoutError(), OSError("reset"), ValueError("not JSON"),
                      urllib.error.HTTPError("u", 403, "rate limited", None, None)):
            with self.subTest(error=error):
                self.assertEqual(self.ask(error)[0], "")
                self.assertEqual(self.ask([self.a_run()], error)[0], "")


class WhatFailedHereAndNotOnMain(unittest.TestCase):
    """`beyond_main`, and the two readings it compares."""

    TESTS = "The publish pipeline's own tests"

    @staticmethod
    def site(address, *failed, passed=("Check out", "Build the lanes")):
        return {"name": "published-build", "status": "completed", "conclusion": "failure", "check_run_url": address,
                "steps": [*({"name": name, "conclusion": "success"} for name in passed),
                          *({"name": name, "conclusion": "failure"} for name in failed),
                          {"name": "Deploy", "conclusion": "skipped"}]}

    @staticmethod
    def notes(*scripts, title=None):
        return [{"annotation_level": "warning", "title": "", "message": "Node.js 20 is deprecated."},
                {"annotation_level": "failure", "title": ci_gate.SITE_TESTS_FAILED if title is None else title,
                 "message": " ".join(scripts)},
                {"annotation_level": "failure", "title": "", "message": "Process completed with exit code 1."}]

    def fetch(self, answers):
        asked = []

        def fetch(url, token):
            asked.append((url, token))
            answer = answers[url]
            if isinstance(answer, Exception):
                raise answer
            return answer

        return fetch, asked

    def test_the_steps_that_failed_by_name(self):
        self.assertEqual(ci_gate.failed_steps(self.site("x", "Bundle budget", self.TESTS)), {"Bundle budget", self.TESTS})
        self.assertEqual(ci_gate.failed_steps(self.site("x")), set())
        for odd in ({}, {"steps": None}, {"steps": ["a step"]}, {"steps": [{"name": "a", "conclusion": "skipped"}]}):
            with self.subTest(job=odd):
                self.assertEqual(ci_gate.failed_steps(odd), set())
        self.assertEqual(ci_gate.failed_steps({"steps": [{"name": "a", "conclusion": "FAILURE"}]}), {"a"})

    def test_the_scripts_a_job_named(self):
        fetch, asked = self.fetch({"https://api/check-runs/7/annotations?per_page=100": self.notes("a_test.py", "test_b.py")})
        self.assertEqual(ci_gate.failed_site_tests({"check_run_url": "https://api/check-runs/7"}, "t", fetch),
                         {"a_test.py", "test_b.py"})
        self.assertEqual(asked, [("https://api/check-runs/7/annotations?per_page=100", "t")])

    def test_a_job_that_named_none_does_not_say(self):
        """Not an empty set: "it failed no script" would excuse nothing and
        accuse nothing, and it is not what was read."""
        url = "https://api/check-runs/7/annotations?per_page=100"
        for answer in ([], self.notes("a_test.py", title="some other title"), self.notes(), {"message": "Not Found"},
                       [None, "text"]):
            with self.subTest(answer=answer):
                fetch, _ = self.fetch({url: answer})
                self.assertIsNone(ci_gate.failed_site_tests({"check_run_url": "https://api/check-runs/7"}, "t", fetch))
        # A job with no address is not asked about.
        fetch, asked = self.fetch({})
        self.assertIsNone(ci_gate.failed_site_tests({}, "t", fetch))
        self.assertEqual(asked, [])

    def test_a_refusal_is_no_answer_and_an_outage_is_asked_again(self):
        import io
        import urllib.error
        url = "https://api/check-runs/7/annotations?per_page=100"
        for code in (400, 403, 404, 410, 499):
            with self.subTest(code=code):
                refusal = urllib.error.HTTPError(url, code, "no", None, io.BytesIO())
                self.addCleanup(refusal.close)
                fetch, _ = self.fetch({url: refusal})
                self.assertIsNone(ci_gate.failed_site_tests({"check_run_url": "https://api/check-runs/7"}, "t", fetch))
        # `wait` retries a read that raises; a verdict either way would be a guess.
        for error in (urllib.error.HTTPError(url, 500, "server error", None, io.BytesIO()),
                      urllib.error.HTTPError(url, 502, "bad gateway", None, io.BytesIO()),
                      urllib.error.HTTPError(url, 429, "slow down", None, io.BytesIO()),
                      urllib.error.URLError("unreachable"), TimeoutError()):
            with self.subTest(error=error):
                self.addCleanup(getattr(error, "close", lambda: None))
                fetch, _ = self.fetch({url: error})
                with self.assertRaises(type(error)):
                    ci_gate.failed_site_tests({"check_run_url": "https://api/check-runs/7"}, "t", fetch)

    def beyond(self, here, there, scripts):
        fetch, asked = self.fetch({f"{address}/annotations?per_page=100": answer for address, answer in scripts.items()})
        return ci_gate.beyond_main(here, there, "t", fetch), [url.split("/")[0] for url, _ in asked]

    def test_a_script_that_failed_here_and_not_there(self):
        here, there = self.site("here", self.TESTS), self.site("there", self.TESTS)
        said, asked = self.beyond(here, there, {"here": self.notes("battle_page_test.py", "idle_frames_test.py"),
                                                "there": self.notes("battle_page_test.py")})
        self.assertEqual((said, asked), (["idle_frames_test.py"], ["here", "there"]))
        # The same scripts, or fewer: nothing.
        for mine in (("battle_page_test.py",), ("a_test.py", "battle_page_test.py")):
            said, _ = self.beyond(here, there, {"here": self.notes(*mine),
                                                "there": self.notes("battle_page_test.py", "a_test.py", "z_test.py")})
            self.assertEqual(said, [])
        # In the file's order, whatever order they were named in.
        said, _ = self.beyond(here, there, {"here": self.notes("z_test.py", "a_test.py", "m_test.py"),
                                            "there": self.notes("m_test.py")})
        self.assertEqual(said, ["a_test.py", "z_test.py"])

    def test_a_step_that_failed_here_and_not_there_and_nothing_more_is_read(self):
        here, there = self.site("here", "Bundle budget", self.TESTS), self.site("there", self.TESTS)
        self.assertEqual(self.beyond(here, there, {}), (['the step "Bundle budget"'], []))
        # Main failed at a step this run got through: the tests here are this run's own.
        here, there = self.site("here", self.TESTS), self.site("there", "Build the lanes", passed=("Check out",))
        self.assertEqual(self.beyond(here, there, {}), ([f'the step "{self.TESTS}"'], []))

    def test_the_same_step_and_no_scripts_named_here_is_nothing_more(self):
        """The step that failed in both is not the tests' (the build is
        broken on `main`): there is nothing finer to compare."""
        here, there = self.site("here", "Build the lanes", passed=()), self.site("there", "Build the lanes", passed=())
        self.assertEqual(self.beyond(here, there, {"here": []}), ([], ["here"]))

    def test_what_cannot_be_compared(self):
        here, there = self.site("here", self.TESTS), self.site("there", self.TESTS)
        # Main's run did not name its scripts.
        self.assertEqual(self.beyond(here, there, {"here": self.notes("a_test.py"), "there": []}), (None, ["here", "there"]))
        # Neither run lists a step that failed, and this one named nothing.
        self.assertEqual(self.beyond(job("published-build", conclusion="failure"), {}, {}), (None, []))

    def test_the_runner_names_its_scripts_under_the_title_this_reads(self):
        """`beta/run_tests.py` takes the title from this file, and writes
        the annotation in the form GitHub keeps a title from."""
        source = (ROOT / "beta" / "run_tests.py").read_text(encoding="utf-8")
        self.assertIn("from ci_gate import SITE_TESTS_FAILED", source)
        self.assertIn('say(f"::error title={SITE_TESTS_FAILED}::" + " ".join(result.name for result in failed))', source)
        self.assertRegex(ci_gate.SITE_TESTS_FAILED, r"^[a-z ]+$", "no comma or colon: the title ends at either")

    def test_the_mod_job_names_its_tests_under_a_title_this_reads(self):
        """And runs every one of them: the loop does not end at a failure."""
        body = workflow_jobs()["control-mod"]
        self.assertIn("tests=(tools/civ6_control/mod/*_test.lua)", body)
        self.assertIn('python3 tools/run_mod_tests.py "${tests[@]}"', body)
        self.assertEqual(ci_gate.MOD_TESTS_FAILED, "mod tests failed")
        notes = self.notes("a_test.lua", "b_test.lua", title=ci_gate.MOD_TESTS_FAILED)
        self.assertEqual(ci_gate.failed_site_tests({"check_run_url": "here"}, "t", lambda url, token: notes),
                         {"a_test.lua", "b_test.lua"})


class TheReads(unittest.TestCase):
    """`run_jobs` and `api_json`: what is asked of GitHub, and how."""

    def jobs_of(self, *sizes):
        """`run_jobs` on a run whose pages hold `sizes` jobs, and what it asked."""
        from unittest import mock
        pages = [[job(f"job-{page}-{number}") for number in range(size)] for page, size in enumerate(sizes, 1)]
        asked = []

        def fetch(url, token, *, cache=None):
            asked.append((url, token))
            return {"jobs": pages.pop(0)} if pages else {}

        with mock.patch.object(ci_gate, "api_json", side_effect=fetch):
            found = ci_gate.run_jobs("https://api.example", "an/example", "77", "t")
        return found, asked

    def test_a_run_of_few_jobs_is_one_question(self):
        found, asked = self.jobs_of(8)
        self.assertEqual([one["name"] for one in found], [f"job-1-{number}" for number in range(8)])
        self.assertEqual(asked, [
            ("https://api.example/repos/an/example/actions/runs/77/jobs?filter=latest&per_page=100&page=1", "t")])

    def test_a_run_of_many_jobs_is_read_to_its_last_page(self):
        """The gate holds a change to every job of the run. A hundred come
        to a page, and a job on a page that was not asked for is a job that
        was never read."""
        found, asked = self.jobs_of(100, 100, 37)
        self.assertEqual(len(found), 237)
        self.assertEqual(found[0]["name"], "job-1-0")
        self.assertEqual(found[-1]["name"], "job-3-36")
        self.assertEqual([url.rsplit("&page=", 1)[1] for url, _ in asked], ["1", "2", "3"])
        # A last page that is exactly full is followed by one that is empty.
        found, asked = self.jobs_of(100, 0)
        self.assertEqual((len(found), len(asked)), (100, 2))
        found, asked = self.jobs_of(100)
        self.assertEqual((len(found), len(asked)), (100, 2))
        # Ninety-nine is a last page.
        found, asked = self.jobs_of(99, 50)
        self.assertEqual((len(found), len(asked)), (99, 1))
        # A run GitHub lists no jobs for is an empty list, not an error.
        found, asked = self.jobs_of()
        self.assertEqual((found, len(asked)), ([], 1))

    def test_a_question_is_put_with_the_token_and_answered_as_json(self):
        import http.server
        import threading
        seen = []

        class Answer(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                seen.append((self.path, self.headers.get("Authorization"), self.headers.get("Accept"),
                             self.headers.get("User-Agent"), self.headers.get("X-GitHub-Api-Version")))
                body = b'{"jobs": [{"name": "cargo-test"}], "total_count": 1}'
                self.send_response(200)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *args):
                pass

        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Answer)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            said = ci_gate.api_json(f"http://127.0.0.1:{server.server_address[1]}/repos/an/example/x?page=1", "the-token")
        finally:
            server.shutdown()
            server.server_close()
        self.assertEqual(said, {"jobs": [{"name": "cargo-test"}], "total_count": 1})
        self.assertEqual(seen, [("/repos/an/example/x?page=1", "Bearer the-token", "application/vnd.github+json",
                                 "civvis-ci-gate", "2022-11-28")])


class TheCommandLine(unittest.TestCase):
    """`main()`: what each argument and each variable of the run comes to."""

    RUN = {"GITHUB_REPOSITORY": "an/example", "GITHUB_RUN_ID": "1", "GITHUB_JOB": "cargo-test",
           "GH_TOKEN": "t", "GITHUB_EVENT_NAME": "pull_request", "GITHUB_WORKFLOW": "cargo-test"}

    def gate(self, jobs, *arguments, environment=None):
        import contextlib
        import io
        import os
        from unittest import mock
        out, err, read = io.StringIO(), io.StringIO(), []

        def run_jobs(api, repository, run_id, token, *, pages):
            read.append((api, repository, run_id, token))
            return jobs

        with mock.patch.dict(os.environ, self.RUN if environment is None else environment, clear=True), \
                mock.patch.object(ci_gate, "run_jobs", side_effect=run_jobs), \
                mock.patch.object(ci_gate.time, "sleep"), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = ci_gate.main(["--poll-seconds", "0", *arguments])
        return code, out.getvalue().splitlines(), err.getvalue().strip(), read

    SKIPPED = [job("cargo-test", "in_progress", None), job("scope"), job("rust-target-tests", conclusion="skipped")]

    def test_a_skipped_rust_job_passes_only_a_change_said_not_to_need_rust(self):
        lane = ("--rust-lane", "rust-target-tests")
        code, said, _, _ = self.gate(self.SKIPPED, *lane, "--rust-gate", "false")
        self.assertEqual((code, said), (0, ["every other job of this gate passed"]))
        code, said, _, _ = self.gate(self.SKIPPED, *lane, "--rust-gate", "true")
        self.assertEqual((code, said), (1, ["the gate does not pass: rust-target-tests: skipped"]))
        # Not said: it needs Rust.
        code, said, _, _ = self.gate(self.SKIPPED, *lane)
        self.assertEqual((code, said), (1, ["the gate does not pass: rust-target-tests: skipped"]))

    def test_each_page_is_revalidated_and_a_later_failure_is_seen(self):
        import contextlib
        import io
        import json
        import os
        import urllib.error
        from unittest import mock

        seen = []

        def answer(request, timeout):
            page = int(request.full_url.rsplit("=", 1)[1])
            tag = request.get_header("If-none-match")
            seen.append((page, tag))
            if len(seen) > 6:
                self.fail("the gate missed the failure")
            if tag and len(seen) != 6:
                raise urllib.error.HTTPError(request.full_url, 304, "Not modified", {}, io.BytesIO())
            if page == 1:
                jobs = [job("cargo-test", "in_progress", None)] + [job(f"other-{j}") for j in range(99)]
            elif tag is None:
                jobs = [job("scope", "in_progress", None)]
            else:
                jobs = [job("scope", conclusion="failure")]
            reply = io.BytesIO(json.dumps({"jobs": jobs}).encode())
            reply.headers = {"ETag": f'W/"{page}-{len(seen)}"'}
            return reply

        with mock.patch.dict(os.environ, self.RUN, clear=True), \
                mock.patch.object(ci_gate.urllib.request, "urlopen", side_effect=answer), \
                contextlib.redirect_stdout(io.StringIO()) as output:
            code = ci_gate.main(["--poll-seconds", "0", "--needs", "scope"])
        self.assertEqual(code, 1)
        self.assertIn("scope: failure", output.getvalue())
        self.assertEqual(seen, [(1, None), (2, None)] + [(1, 'W/"1-1"'), (2, 'W/"2-2"')] * 2)

    def test_only_a_validated_304_can_reuse_an_answer(self):
        import io
        import urllib.error
        from unittest import mock

        url = "https://api.example/jobs"
        first = io.BytesIO(b'{"jobs": []}')
        first.headers = {"ETag": '"old"'}
        newer = io.BytesIO(b'{"jobs": [{}]}')
        newer.headers = {}
        cache = {}
        errors = [urllib.error.HTTPError(url, n, "test", {}, io.BytesIO()) for n in (403, 304)]
        with mock.patch.object(ci_gate.urllib.request, "urlopen",
                               side_effect=[first, errors[0], newer, errors[1]]) as read:
            ci_gate.api_json(url, "t", cache=cache)
            with self.assertRaises(urllib.error.HTTPError):
                ci_gate.api_json(url, "t", cache=cache)
            self.assertEqual(ci_gate.api_json(url, "t", cache=cache), {"jobs": [{}]})
            with self.assertRaises(urllib.error.HTTPError):
                ci_gate.api_json(url, "t", cache=cache)
        self.assertEqual([c.args[0].get_header("If-none-match") for c in read.call_args_list],
                         [None, '"old"', '"old"', None])

    def test_the_run_is_read_by_its_own_number_with_the_token_it_was_given(self):
        passed = [job("cargo-test", "in_progress", None), job("scope")]
        code, _, _, read = self.gate(passed)
        self.assertEqual((code, read), (0, [("https://api.github.com", "an/example", "1", "t")]))
        # Either name for the token, and GitHub's own address when the run names one.
        other = {**self.RUN, "GITHUB_TOKEN": "g", "GITHUB_API_URL": "https://api.example"}
        del other["GH_TOKEN"]
        code, _, _, read = self.gate(passed, environment=other)
        self.assertEqual((code, read), (0, [("https://api.example", "an/example", "1", "g")]))
        code, _, _, read = self.gate(passed, environment={**self.RUN, "GITHUB_TOKEN": "g"})
        self.assertEqual((code, read), (0, [("https://api.github.com", "an/example", "1", "t")]))

    def test_outside_a_workflow_run_it_says_what_is_missing_and_reads_nothing(self):
        for missing in ("GITHUB_REPOSITORY", "GITHUB_RUN_ID", "GITHUB_JOB", "GH_TOKEN"):
            with self.subTest(missing=missing):
                environment = {name: value for name, value in self.RUN.items() if name != missing}
                code, said, complaint, read = self.gate([], environment=environment)
                self.assertEqual((code, said, read), (2, [], []))
                self.assertEqual(complaint, f"not inside a workflow run: missing {missing}")
        code, _, complaint, read = self.gate([], environment={})
        self.assertEqual((code, read), (2, []))
        self.assertEqual(complaint, "not inside a workflow run: missing GITHUB_REPOSITORY, GITHUB_RUN_ID, GITHUB_JOB, GH_TOKEN")

    def test_the_minutes_it_was_given_are_the_seconds_it_waits(self):
        import contextlib
        import io
        import os
        from unittest import mock
        how = {}

        def wait(read, judge, **given):
            how.update(given)
            return False

        with mock.patch.dict(os.environ, self.RUN, clear=True), mock.patch.object(ci_gate, "wait", side_effect=wait), \
                contextlib.redirect_stdout(io.StringIO()):
            code = ci_gate.main(["--timeout-minutes", "2.5", "--poll-seconds", "7"])
        self.assertEqual((code, how), (1, {"timeout_seconds": 150.0, "poll_seconds": 7.0}))
        # Unsaid: forty minutes, asked every twenty seconds.
        with mock.patch.dict(os.environ, self.RUN, clear=True), mock.patch.object(ci_gate, "wait", side_effect=wait), \
                contextlib.redirect_stdout(io.StringIO()):
            ci_gate.main([])
        self.assertEqual(how, {"timeout_seconds": 2400.0, "poll_seconds": 20.0})


class TheAllowance(unittest.TestCase):
    """A thousand requests an hour, for every workflow of the repository."""

    def pause(self, left, until, poll=20.0):
        allowance = ci_gate.Allowance()
        allowance.hear({"X-RateLimit-Remaining": str(left), "X-RateLimit-Reset": "5000"})
        return allowance.pause(poll, 5000.0 - until)

    def test_the_less_is_left_the_less_often_it_asks(self):
        self.assertEqual(self.pause(1000, 1800), 20.0)
        self.assertEqual(self.pause(900, 3600), 40.0)
        self.assertEqual(self.pause(300, 1200), 40.0)
        self.assertEqual(self.pause(40, 1200), 60.0)
        # Refused: it looks again once the hour has turned, or each minute until then.
        self.assertEqual(self.pause(0, 1200), 60.0)
        self.assertEqual(self.pause(0, 30), 32.0)
        self.assertEqual(self.pause(0, 5), 20.0)
        # Never sooner than it was told to ask.
        self.assertEqual(self.pause(0, 30, poll=90.0), 90.0)

    def test_with_nothing_heard_or_the_hour_turned_it_keeps_its_pace(self):
        self.assertEqual(ci_gate.Allowance().pause(20.0, 0.0), 20.0)
        self.assertEqual(self.pause(0, 0), 20.0)
        self.assertEqual(self.pause(0, -100), 20.0)

    def test_an_answer_that_does_not_say_changes_nothing(self):
        allowance = ci_gate.Allowance()
        allowance.hear({"X-RateLimit-Remaining": "7", "X-RateLimit-Reset": "5000"})
        for headers in ({}, None, {"X-RateLimit-Remaining": "1"}, {"X-RateLimit-Remaining": "x", "X-RateLimit-Reset": "1"}):
            with self.subTest(headers=headers):
                allowance.hear(headers)
                self.assertEqual((allowance.left, allowance.renewed_at), (7, 5000.0))

    def test_every_kind_of_answer_is_heard(self):
        """Read as `urllib` gives them: names in any case, a refusal and a 304 included."""
        import email.message
        import io
        import urllib.error
        from unittest import mock

        def headers(left):
            said = email.message.Message()
            said["x-ratelimit-remaining"], said["x-ratelimit-reset"], said["etag"] = str(left), "5000", '"tag"'
            return said

        url, cache = "https://api.example/jobs", {}
        first = io.BytesIO(b'{"jobs": []}')
        first.headers = headers(3)
        with mock.patch.object(ci_gate, "ALLOWANCE", ci_gate.Allowance()) as allowance, \
                mock.patch.object(ci_gate.urllib.request, "urlopen", side_effect=[
                    first, urllib.error.HTTPError(url, 304, "same", headers(2), io.BytesIO()),
                    urllib.error.HTTPError(url, 403, "refused", headers(0), io.BytesIO())]):
            ci_gate.api_json(url, "t", cache=cache)
            self.assertEqual(allowance.left, 3)
            ci_gate.api_json(url, "t", cache=cache)
            self.assertEqual(allowance.left, 2)
            with self.assertRaises(urllib.error.HTTPError):
                ci_gate.api_json(url, "t", cache=cache)
            self.assertEqual(allowance.left, 0)


class TheWait(unittest.TestCase):
    def wait(self, readings, timeout_seconds=600.0):
        """Feed `wait` one reading per poll; a reading may be an exception."""
        said, clock = [], [0.0]
        readings = iter(readings)

        def read():
            reading = next(readings)
            if isinstance(reading, Exception):
                raise reading
            return reading

        passed = ci_gate.wait(
            read, lambda state: state, timeout_seconds=timeout_seconds,
            poll_seconds=20.0, sleep=lambda seconds: clock.__setitem__(0, clock[0] + seconds),
            clock=lambda: clock[0], say=said.append)
        return passed, said, clock[0]

    def test_it_asks_less_often_when_told_to(self):
        clock, readings = [0.0], iter([(ci_gate.PENDING, ["a: queued"])] * 2 + [(ci_gate.PASSED, [])])
        self.assertTrue(ci_gate.wait(
            lambda: next(readings), lambda state: state, timeout_seconds=600.0, poll_seconds=20.0,
            sleep=lambda seconds: clock.__setitem__(0, clock[0] + seconds), clock=lambda: clock[0],
            pause=lambda poll_seconds: poll_seconds + 7, say=lambda line: None))
        self.assertEqual(clock[0], 54.0)

    def test_it_waits_until_the_jobs_pass(self):
        passed, said, waited = self.wait([
            (ci_gate.PENDING, ["rust-target-tests: in_progress"]),
            (ci_gate.PENDING, ["rust-target-tests: in_progress"]),
            (ci_gate.PASSED, []),
        ])
        self.assertTrue(passed)
        self.assertEqual(waited, 40.0)
        # The same wait is reported once, not once a poll.
        self.assertEqual(said, ["waiting on: rust-target-tests: in_progress",
                                "every other job of this gate passed"])

    def test_a_failure_not_held_against_the_change_is_said_and_the_gate_passes(self):
        passed, said, _ = self.wait([
            (ci_gate.PENDING, [TheSiteCheck.WAITING]),
            (ci_gate.PASSED, [TheSiteCheck.EXCUSED]),
        ])
        self.assertTrue(passed)
        self.assertEqual(said, [
            "waiting on: " + TheSiteCheck.WAITING,
            "not held against this change: " + TheSiteCheck.EXCUSED,
            "every other job of this gate passed"])

    def test_a_failure_ends_the_wait(self):
        passed, said, _ = self.wait([
            (ci_gate.PENDING, ["rust-warnings: queued"]),
            (ci_gate.FAILED, ["rust-warnings: failure"]),
        ])
        self.assertFalse(passed)
        self.assertEqual(said[-1], "the gate does not pass: rust-warnings: failure")

    def test_an_unreadable_run_is_retried_not_judged(self):
        passed, said, _ = self.wait([
            OSError("connection reset"),
            ValueError("not JSON"),
            (ci_gate.PASSED, []),
        ])
        self.assertTrue(passed)
        self.assertIn("could not read the run's jobs", said[0])

    def test_it_gives_up_at_the_deadline_and_fails(self):
        forever = iter(lambda: (ci_gate.PENDING, ["rust-target-tests: in_progress"]), None)
        passed, said, waited = self.wait(forever, timeout_seconds=100.0)
        self.assertFalse(passed)
        self.assertEqual(waited, 100.0)
        self.assertEqual(said[-1], "timed out waiting on: rust-target-tests: in_progress")

    def test_outside_a_run_it_refuses_rather_than_passes(self):
        import contextlib
        import io
        import os
        from unittest import mock
        with mock.patch.dict(os.environ, {}, clear=True), \
                contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(ci_gate.main(["--rust-gate", "true"]), 2)


    def test_only_a_push_by_its_own_name_excuses_the_job_a_push_does_not_start(self):
        """The event is read from the run, and anything but `push` exactly
        (another event, none at all) is held to the stricter reading."""
        import contextlib
        import io
        import os
        from unittest import mock
        lane = TheVerdict.LANE
        jobs = [job("scope", conclusion="skipped"), job("cargo-test", "in_progress", None),
                *(job(name) for name in lane)]
        run = {"GITHUB_REPOSITORY": "an/example", "GITHUB_RUN_ID": "1", "GITHUB_JOB": "cargo-test", "GH_TOKEN": "t"}
        named = ["--pull-request-only", "scope"]
        for name in lane:
            named += ["--rust-lane", name]
        cases = [("push", named, 0), ("pull_request", named, 1), ("merge_group", named, 1),
                 ("workflow_dispatch", named, 1), ("", named, 1), (None, named, 1), ("PUSH", named, 1),
                 ("push", named[2:], 1)]
        for event, arguments, expected in cases:
            with self.subTest(event=event, named=arguments is named):
                environment = dict(run) if event is None else {**run, "GITHUB_EVENT_NAME": event}
                with mock.patch.dict(os.environ, environment, clear=True), \
                        mock.patch.object(ci_gate, "run_jobs", return_value=jobs), \
                        contextlib.redirect_stdout(io.StringIO()):
                    self.assertEqual(ci_gate.main(arguments), expected)


class TheSiteCheckInARun(unittest.TestCase):
    """`main()` with the arguments the workflow gives it."""

    RUN = {"GITHUB_REPOSITORY": "an/example", "GITHUB_RUN_ID": "1", "GITHUB_JOB": "cargo-test",
           "GH_TOKEN": "t", "GITHUB_EVENT_NAME": "pull_request", "GITHUB_WORKFLOW": "cargo-test"}
    NAMED = ["--pull-request-only", "scope", "--rust-lane", "rust-target-tests", "--rust-lane", "rust-warnings",
             "--site-lane", "published-build", "--unless-red-on-main", "control-mod", "--poll-seconds", "0"]

    def run_gate(self, site, *arguments, on_main=(), environment=None, there=None, scripts=None, mod=None):
        """`on_main`: what `main`'s run answers each time it is asked.
        `there`: the job as `main`'s run lists it. `scripts`: the test
        scripts each job's annotations name, by the job's address."""
        import contextlib
        import io
        import os
        from unittest import mock
        jobs = [job("scope"), job("cargo-test", "in_progress", None), job("rust-target-tests"),
                job("rust-warnings"), mod or job("control-mod"), site]
        answers, asked, out = list(on_main), [], io.StringIO()

        def conclusion(name, **how):
            asked.append((name, how))
            answer = answers.pop(0)
            return answer, (there or {}) if answer == "failure" else {}

        def named(found, token, fetch=None):
            return (scripts or {}).get(found.get("check_run_url"))

        with mock.patch.dict(os.environ, environment or self.RUN, clear=True), \
                mock.patch.object(ci_gate, "run_jobs", return_value=jobs), \
                mock.patch.object(ci_gate, "job_on_main", side_effect=conclusion), \
                mock.patch.object(ci_gate, "failed_site_tests", side_effect=named), \
                mock.patch.object(ci_gate.time, "sleep"), \
                contextlib.redirect_stdout(out):
            code = ci_gate.main([*self.NAMED, *arguments])
        return code, asked, out.getvalue().splitlines()

    def test_a_mod_test_holds_the_change_that_broke_it_and_no_other(self):
        def mod(address):
            return {"name": "control-mod", "status": "completed", "conclusion": "failure", "check_run_url": address,
                    "steps": [{"name": "Every mod test the tree ships", "conclusion": "failure"}]}

        site, broken = job("published-build"), mod("here")
        one, two = {"a_test.lua"}, {"a_test.lua", "b_test.lua"}
        for on_main, scripts, expected in (
                (["success"], {}, 1),
                (["failure"], {"here": one, "there": one}, 0),
                (["failure"], {"here": two, "there": one}, 1),
                ([""], {}, 1)):
            with self.subTest(on_main=on_main, scripts=scripts):
                code, asked, said = self.run_gate(site, mod=broken, on_main=on_main, there=mod("there"), scripts=scripts)
                self.assertEqual((code, [name for name, _ in asked]), (expected, ["control-mod"]))
                self.assertIn("control-mod: ", "".join(said))
        # A push is held to neither of the two, and waits for neither.
        self.assertEqual(self.run_gate(site, "--site-gate", "false", mod=broken)[:2], (0, []))
        unfinished = job("control-mod", "in_progress", None)
        self.assertEqual(self.run_gate(site, "--site-gate", "false", mod=unfinished)[:2], (0, []))

    FAILED = job("published-build", conclusion="failure")
    TESTS = "The publish pipeline's own tests"

    @staticmethod
    def site_job(address, *failed_steps):
        return {**job("published-build", conclusion="failure"), "check_run_url": address,
                "steps": [{"name": "Build the lanes", "conclusion": "success"},
                          *({"name": name, "conclusion": "failure"} for name in failed_steps)]}

    def test_a_site_failure_of_the_changes_own_fails_the_gate(self):
        code, asked, said = self.run_gate(self.FAILED, "--site-gate", "true", "--tested-main", "b" * 40,
                                          on_main=["success"])
        self.assertEqual(code, 1)
        self.assertEqual(said, ["the gate does not pass: " + TheSiteCheck.HELD])
        # Asked about that job, at the commit the run named, in this workflow.
        (name, how), = asked
        self.assertEqual(name, "published-build")
        self.assertEqual(how, {"api": "https://api.github.com", "repository": "an/example",
                               "workflow": "cargo-test", "sha": "b" * 40, "token": "t"})

    def test_one_that_main_has_too_passes_and_says_so(self):
        here, there = self.site_job("here", self.TESTS), self.site_job("there", self.TESTS)
        code, asked, said = self.run_gate(
            here, "--site-gate", "true", "--tested-main", "b" * 40, on_main=["failure"], there=there,
            scripts={"here": {"battle_page_test.py"}, "there": {"battle_page_test.py", "other_test.py"}})
        self.assertEqual((code, len(asked)), (0, 1))
        self.assertEqual(said, ["not held against this change: " + TheSiteCheck.EXCUSED,
                                "every other job of this gate passed"])

    def test_a_script_that_main_does_not_fail_is_the_changes_though_main_is_red(self):
        """2026-12-15: `main` failed `battle_page_test.py` for 36 minutes, and
        the pull request that broke `idle_frames_test.py` merged in them."""
        here, there = self.site_job("here", self.TESTS), self.site_job("there", self.TESTS)
        code, asked, said = self.run_gate(
            here, "--site-gate", "true", "--tested-main", "b" * 40, on_main=["failure"], there=there,
            scripts={"here": {"battle_page_test.py", "idle_frames_test.py"}, "there": {"battle_page_test.py"}})
        self.assertEqual((code, len(asked)), (1, 1))
        self.assertEqual(said, ["the gate does not pass: " + TheSiteCheck.BEYOND.format("idle_frames_test.py")])

    def test_a_step_that_main_does_not_fail_is_the_changes_too(self):
        here, there = self.site_job("here", "Bundle budget", self.TESTS), self.site_job("there", self.TESTS)
        code, _, said = self.run_gate(
            here, "--site-gate", "true", "--tested-main", "b" * 40, on_main=["failure"], there=there,
            scripts={"here": {"battle_page_test.py"}, "there": {"battle_page_test.py"}})
        self.assertEqual(code, 1)
        self.assertEqual(said, ["the gate does not pass: " + TheSiteCheck.BEYOND.format('the step "Bundle budget"')])

    def test_what_cannot_be_compared_is_left_mains_and_said_to_be(self):
        """`main`'s run is from before its scripts were named: for a day
        after this merged, and whenever GitHub will not show the names."""
        here, there = self.site_job("here", self.TESTS), self.site_job("there", self.TESTS)
        code, _, said = self.run_gate(
            here, "--site-gate", "true", "--tested-main", "b" * 40, on_main=["failure"], there=there,
            scripts={"here": {"idle_frames_test.py"}})
        self.assertEqual(code, 0)
        self.assertEqual(said, ["not held against this change: " + TheSiteCheck.EXCUSED
                                + " (what failed in each could not be compared)",
                                "every other job of this gate passed"])

    def test_mains_run_is_asked_again_until_it_has_a_verdict_and_then_no_more(self):
        code, asked, said = self.run_gate(self.FAILED, "--site-gate", "true", "--tested-main", "b" * 40,
                                          on_main=["pending", "pending", "failure"])
        self.assertEqual((code, len(asked)), (0, 3))
        self.assertEqual(said[0], "waiting on: " + TheSiteCheck.WAITING)
        self.assertEqual(len(said), 3)
        self.assertTrue(said[1].startswith("not held against this change: " + TheSiteCheck.EXCUSED))
        code, asked, _ = self.run_gate(self.FAILED, "--site-gate", "true", "--tested-main", "b" * 40,
                                       on_main=["pending", "success"])
        self.assertEqual((code, len(asked)), (1, 2))

    def test_held_is_the_default_and_false_is_not_held(self):
        code, asked, _ = self.run_gate(self.FAILED, on_main=[""])
        self.assertEqual((code, [how["sha"] for _, how in asked]), (1, [""]))
        code, asked, said = self.run_gate(self.FAILED, "--site-gate", "false", "--tested-main", "b" * 40)
        self.assertEqual((code, asked, said), (0, [], ["every other job of this gate passed"]))
        code, asked, _ = self.run_gate(job("published-build", "in_progress", None), "--site-gate", "false")
        self.assertEqual((code, asked), (0, []))

    def test_a_passing_site_check_asks_main_nothing(self):
        code, asked, _ = self.run_gate(job("published-build"), "--site-gate", "true", "--tested-main", "b" * 40)
        self.assertEqual((code, asked), (0, []))

    def test_a_verdict_from_main_is_kept_while_the_gate_waits_on_another_job(self):
        import contextlib
        import io
        import os
        from unittest import mock
        waiting = [job("scope"), job("cargo-test", "in_progress", None), job("rust-target-tests"),
                   job("rust-warnings", "in_progress", None), job("control-mod"), self.FAILED]
        done = [*waiting[:3], job("rust-warnings"), job("control-mod"), self.FAILED]
        asked = []

        def conclusion(name, **how):
            asked.append(name)
            return "failure", {}

        with mock.patch.dict(os.environ, self.RUN, clear=True), \
                mock.patch.object(ci_gate, "run_jobs", side_effect=[waiting, waiting, waiting, done]), \
                mock.patch.object(ci_gate, "job_on_main", side_effect=conclusion), \
                mock.patch.object(ci_gate.time, "sleep"), \
                contextlib.redirect_stdout(io.StringIO()):
            code = ci_gate.main([*self.NAMED, "--site-gate", "true", "--tested-main", "b" * 40])
        self.assertEqual((code, asked), (0, ["published-build"]))

    def test_every_test_of_this_file_is_one_the_runner_finds(self):
        """A helper named `run` replaces the method a test case is run by,
        and the class then runs nothing and fails nothing."""
        import inspect
        for name, found in inspect.getmembers(sys.modules[__name__], inspect.isclass):
            if issubclass(found, unittest.TestCase):
                with self.subTest(case=name):
                    self.assertIs(found.run, unittest.TestCase.run)
                    self.assertTrue(unittest.defaultTestLoader.getTestCaseNames(found))


class TheSiteCheckInThisJob(unittest.TestCase):
    """On a pull request without Rust `cargo-test` runs the site's tests and
    `published-build` stands down."""

    STOOD_DOWN = {**job("published-build"), "steps": [{"name": ci_gate.SITE_STEP, "conclusion": "skipped"}]}
    MAIN = ("--site-gate", "true", "--tested-main", "b" * 40)
    THERE = TheSiteCheckInARun.site_job("there", ci_gate.SITE_STEP)

    def gate(self, said, site=STOOD_DOWN, **how):
        import json
        import tempfile
        from pathlib import Path
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "site-said.json"
            if said is not None:
                path.write_text(said if isinstance(said, str) else json.dumps({"failed": said}))
            return TheSiteCheckInARun("run_gate").run_gate(site, *self.MAIN, "--site-here", str(path), **how)

    def test_a_pass_here_is_the_site_checks_pass(self):
        for site in (self.STOOD_DOWN, job("published-build", "queued", None), job("published-build", conclusion="cancelled")):
            with self.subTest(site=site):
                self.assertEqual(self.gate([], site), (0, [], ["every other job of this gate passed"]))

    def test_a_failure_here_is_held_by_the_same_rule(self):
        code, asked, said = self.gate(["a_test.py"], on_main=["success"])
        self.assertEqual((code, asked[0][0], said), (1, "published-build", ["the gate does not pass: " + TheSiteCheck.HELD]))

    def compare(self, here, there):
        """With the real reading of this job's scripts, and `main`'s given."""
        from unittest import mock
        real = ci_gate.failed_site_tests
        with mock.patch.object(ci_gate, "api_json", side_effect=AssertionError("this job's own scripts are not fetched")):
            self.assertEqual(real({"scripts": here}, "t"), set(here))
        return ci_gate.beyond_main(
            ci_gate.with_the_site_read([], ["published-build"], self.file(here))[0], self.THERE, "t",
            lambda url, token: [{"title": ci_gate.SITE_TESTS_FAILED, "message": " ".join(there)}])

    def file(self, failed):
        import json
        import tempfile
        from pathlib import Path
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        path = Path(folder.name) / "said.json"
        path.write_text(json.dumps({"failed": failed}))
        return str(path)

    def test_a_script_main_fails_too_is_mains_and_another_one_is_not(self):
        self.assertEqual(self.compare(["a_test.py"], ["a_test.py", "b_test.py"]), [])
        self.assertEqual(self.compare(["a_test.py", "c_test.py"], ["a_test.py"]), ["c_test.py"])
        self.assertEqual(self.gate(["a_test.py"], on_main=["failure"], there=self.THERE)[0], 0)

    def test_tests_that_never_reached_a_verdict_have_failed(self):
        for said in (None, "", "{}", "[]", '{"failed": null}'):
            with self.subTest(said=said):
                self.assertEqual(self.gate(said, on_main=[""])[0], 1)

    def test_a_site_job_that_stood_down_for_nobody_is_not_a_pass(self):
        code, asked, said = TheSiteCheckInARun("run_gate").run_gate(self.STOOD_DOWN, *self.MAIN)
        self.assertEqual((code, asked), (1, []))
        self.assertEqual(said, ["the gate does not pass: published-build: it stood down, and no job ran the site's tests"])


class TheWorkflowKeepsTheBargain(unittest.TestCase):
    def test_cargo_test_ends_by_reading_the_other_jobs(self):
        body = workflow_jobs()["cargo-test"]
        steps = re.findall(r"^      - (?:name|uses): (.*)$", body, re.M)
        self.assertEqual(steps[-1], "Every other job of this gate passed")
        last = body[body.rindex("      - name: Every other job of this gate passed"):]
        self.assertIn("python3 tools/ci_gate.py", last)
        self.assertIn("GH_TOKEN: ${{ github.token }}", last)
        # A conditional or tolerated verdict step is a gate that can be
        # skipped. The one condition is the event: on a push no check name is
        # waited for, and the run's own verdict is every job's.
        self.assertEqual(re.findall(r"(?m)^\s+if: .*$", last), ["        if: github.event_name == 'pull_request'"])
        self.assertNotIn("continue-on-error", last)
        self.assertNotIn("|| true", last)
        # Listing a run's jobs needs this, and the job sets its own
        # permissions, so the workflow's default does not reach it.
        self.assertRegex(body, r"permissions:\n      contents: read\n\s+actions: read")

    def test_cargo_test_waits_on_no_other_job(self):
        """A job behind `needs:` has no check run until those jobs finish, so
        the required name would show a previous attempt's verdict meanwhile."""
        self.assertNotRegex(workflow_jobs()["cargo-test"], r"(?m)^    needs:")

    def test_every_job_of_the_workflow_is_accounted_for(self):
        jobs = workflow_jobs()
        lane = gate_arguments("--rust-lane")
        advisory = gate_arguments("--advisory")
        site = gate_arguments("--site-lane")
        mod = gate_arguments("--unless-red-on-main")
        self.assertTrue(lane)
        self.assertEqual(site, ["published-build"])
        self.assertEqual(mod, ["control-mod"])
        self.assertEqual(advisory, [])
        # The jobs that ask whether the change needs Rust are the compile
        # jobs the verdict names, `cargo-test`, and the site's, which
        # compiles the library for the browser.
        asking = sorted(name for name, body in jobs.items()
                        if "uses: ./.github/actions/rust-gate-scope\n" in body)
        self.assertEqual(asking, sorted([*lane, *site, "cargo-test"]))
        # Whatever is left is discovered at run time and has to pass.
        self.assertEqual(
            sorted(set(jobs) - set(lane) - set(advisory) - set(site) - set(mod)),
            ["cargo-test", "repository-ratchets", "scope"])
        for name in (*site, *mod):
            with self.subTest(against_main=name):
                self.assertIn(name, jobs)
                self.assertEqual(collab.HELD_UNLESS_RED_ON_MAIN.get(name), "cargo-test")
                self.assertNotIn(name, collab.ADVISORY_CHECKS)
                self.assertNotIn(name, collab.FOLDED_CHECKS)
        for name in advisory:
            with self.subTest(advisory=name):
                self.assertIn(name, jobs)
                self.assertIn(name, collab.ADVISORY_CHECKS)
        for name in (*lane, "repository-ratchets", "scope"):
            with self.subTest(folded=name):
                self.assertEqual(collab.FOLDED_CHECKS.get(name), "cargo-test")

    def test_the_site_check_compiles_rust_only_where_rust_can_have_changed(self):
        """Its own tests run always; the compiler, its cache and the check it
        is there for do not, and nothing else depends on the answer."""
        steps = re.split(r"\n      - ", workflow_jobs()["published-build"])
        asked = [step.split("\n", 1)[0] for step in steps
                 if "\n        if: steps.scope.outputs.rust_gate == 'true'\n" in step + "\n"]
        self.assertEqual(asked, ["uses: dtolnay/rust-toolchain@stable", "uses: actions/cache@v4",
                                 "uses: ./.github/actions/rustc-on-every-core",
                                 "name: The library still compiles for the browser"])
        self.assertEqual(sum("rust_gate" in step for step in steps), 5)

    def test_one_job_and_only_one_runs_the_sites_tests(self):
        """The two conditions are each other's opposite, the step has one name
        (a failure is set beside `main`'s by it) and the same inputs, and the
        gate reads the site's own job except where this one ran them."""
        def step(job):
            [found] = [one.rstrip() for one in re.split(r"\n      - ", re.sub(r"(?m)^ *#.*\n", "", workflow_jobs()[job]))
                       if "uses: ./.github/actions/site-checks\n" in one]
            return found.splitlines()

        here, there = step("cargo-test"), step("published-build")
        self.assertIn("        if: github.event_name == 'pull_request' && steps.scope.outputs.rust_gate != 'true'", here)
        self.assertIn("        if: github.event_name != 'pull_request' || steps.scope.outputs.rust_gate == 'true'", there)
        self.assertEqual(here[0], f"name: {ci_gate.SITE_STEP}")
        own = ("        if:", "        id: site", "        continue-on-error: true")
        self.assertEqual([line for line in here if not line.startswith(own)],
                         [line for line in there if not line.startswith("        if:")])
        self.assertNotIn("continue-on-error", "\n".join(there))
        # A failure here is judged by the last step, which is told of it.
        self.assertIn("            --site-here \"${{ steps.site.outcome != 'skipped' && "
                      "format('{0}/site-said.json', runner.temp) || '' }}\" \\\n", workflow_jobs()["cargo-test"])
        self.assertIn('--said "$RUNNER_TEMP/site-said.json"\n',
                      (ROOT / ".github/actions/site-checks/action.yml").read_text(encoding="utf-8"))

    def test_the_site_check_is_held_on_a_pull_request_and_never_on_a_push(self):
        step = workflow_jobs()["cargo-test"]
        # Every pull request, whatever it changes: no answer of `scope`
        # lets one off. A push is never held.
        self.assertIn("            --site-gate \"${{ github.event_name == 'pull_request' }}\" \\\n", step)
        self.assertNotIn("site_gate", step)
        self.assertIn('            --tested-main "${{ steps.scope.outputs.merged_main }}" \\\n', step)
        self.assertEqual(step.count("--site-gate"), 1)
        self.assertEqual(step.count("--tested-main"), 1)

    def test_the_scope_action_says_which_main_the_run_was_merged_with(self):
        action = (ROOT / ".github" / "actions" / "rust-gate-scope" / "action.yml").read_text(encoding="utf-8")
        for output in ("rust_gate", "merged_main"):
            with self.subTest(output=output):
                self.assertIn(f"  {output}:\n", action)
                self.assertIn(f"    value: ${{{{ steps.scope.outputs.{output} }}}}\n", action)
        # The commit the diff is taken against is the one named.
        self.assertIn('        base="$(python3 tools/ci_merged_base.py \\\n'
                      '          --event-base "$BASE_SHA" --event-head "$HEAD_SHA")"\n'
                      '        echo "merged_main=$base" >> "$GITHUB_OUTPUT"\n', action)
        # The site's job runs for every pull request the gate runs for, on
        # its own.
        site = workflow_jobs()["published-build"]
        self.assertNotRegex(site, r"(?m)^    needs:")
        self.assertIn("    if: github.event_name != 'pull_request' || "
                      "github.event.pull_request.changed_files > 0\n", site)

    def test_an_empty_claim_takes_no_runner(self):
        """Every task opens a pull request with an empty commit. Of the 500
        pull-request runs up to 2026-12-23T06:35Z, 163 were for one, and each
        claim cost 7.8 runner-minutes checking `main` against itself (speed
        4.0, collaboration-policy 2.6, rust-quality 0.7, overwrite-guard 0.6)
        while finished work waited in the same queue.

        Only `opened` is let off. `overwrite-guard` also starts on `edited`
        and `ready_for_review`, whose payload can lag a push by seconds, and a
        required check that was skipped counts as passed on `main`.
        """
        opened = "github.event.action != 'opened' || github.event.pull_request.changed_files > 0"
        # ...and `speed.yml` lets drafts off besides (`tools/test_speed_ab.py`).
        speed = (f"({opened}) && (!github.event.pull_request.draft "
                 "|| startsWith(github.event.pull_request.title, 'Experiment'))")
        workflows = WORKFLOW.parent
        for name, jobs in (("speed", ["paired-cost", "paired-cost-baseline"]),
                           ("quality", ["rust-quality"]),
                           ("overwrite-guard", ["overwrite-guard"])):
            found = workflow_jobs(workflows / f"{name}.yml")
            self.assertEqual(sorted(found), jobs)
            for job_name in jobs:
                with self.subTest(job=job_name):
                    self.assertEqual(re.findall(r"(?m)^    if: (.*)$", found[job_name]),
                                     [speed if name == "speed" else opened])
        # The ownership block is the whole point of a claim, so that is read.
        policy = workflow_jobs(workflows / "collaboration-policy.yml")["collaboration-policy"]
        self.assertNotRegex(policy, r"(?m)^    if:")

    def test_an_edited_description_starts_only_what_reads_it(self):
        """`collaboration-policy` starts again at every edit of a description
        and when a draft is marked ready, and `ship` does both. While the
        tooling suite was a step of it, a commit whose suite had passed had it
        run again: 206 of the 502 runs of the four hours to
        2026-12-24T17:26Z were of a commit that already had one, and those
        that reached the suite took 116 s each."""
        workflows = WORKFLOW.parent
        policy = workflow_jobs(workflows / "collaboration-policy.yml")["collaboration-policy"]
        checks_out, reads = re.sub(r"(?m)^ *#.*\n", "", policy).split("      - ")[1:]
        self.assertTrue(checks_out.startswith("uses: actions/checkout@v4\n"))
        self.assertTrue(reads.rstrip().endswith("run: python3 tools/civvis_collab.py check-pr"), reads)
        # The suite is where a commit has it once, and `cargo-test` reads it.
        ratchets = workflow_jobs()["repository-ratchets"]
        self.assertIn("        if: success() || failure()\n        run: python3 tools/run_tool_tests.py\n", ratchets)
        self.assertNotIn("edited", WORKFLOW.read_text(encoding="utf-8").split("\njobs:\n", 1)[0].split("\non:\n", 1)[1])
        starts_again = sorted(path.name for path in workflows.glob("*.yml")
                              if re.search(r"(?m)^    types: .*\bedited\b", path.read_text(encoding="utf-8")))
        self.assertEqual(starts_again, ["collaboration-policy.yml", "overwrite-guard.yml"])

    def test_no_job_waits_for_another_to_join_the_queue(self):
        """★ The three Rust jobs had `needs: scope`, so with runners short
        they joined the queue one whole wait after `cargo-test`, which then
        held a runner doing nothing until they were done: 26.1 runner-hours over
        85 gates on 2026-12-23, and 17 gates out of time with their own tests
        passed (tests.yml has the account)."""
        for name, body in workflow_jobs().items():
            with self.subTest(job=name):
                self.assertNotRegex(body, r"(?m)^    needs:")
                self.assertNotIn("needs.", re.sub(r"(?m)^\s*#.*$", "", body))

    # Whether a step of a Rust job has anything to do, on a pull request and
    # on a push alike.
    NEEDS_RUST = "steps.scope.outputs.rust_gate == 'true'"

    PULL_REQUEST_ONLY = "github.event_name == 'pull_request' && github.event.pull_request.changed_files > 0"

    def test_each_rust_job_asks_for_itself_and_every_later_step_heeds_it(self):
        jobs = workflow_jobs()
        gate = re.search(r"(?m)^    if: (.*)$", jobs["cargo-test"]).group(1)
        asked = re.search(r"      - name: Decide whether .*?(?=^      (?:- |#))",
                          jobs["cargo-test"], re.M | re.S).group(0)
        checkout = re.search(r"      - id: objects\n(?:        .*\n)*      - uses: actions/checkout@v4\n(?:        .*\n)*",
                             re.sub(r"(?m)^\s*#.*\n", "", jobs["cargo-test"])).group(0)
        for name in gate_arguments("--rust-lane"):
            body = re.sub(r"(?m)^\s*#.*\n", "", jobs[name].rstrip() + "\n")
            with self.subTest(job=name):
                # A share of the tests is a pull request's (`main` has them all
                # in `cargo-test`); the others run whenever that job does.
                self.assertEqual(re.findall(r"(?m)^    if: (.*)$", body), [
                    self.PULL_REQUEST_ONLY if self.builds_a_share(body) else gate])
                steps = re.split(r"(?m)^(?=      - )", body.split("    steps:\n", 1)[1])[1:]
                # The same tree `cargo-test` checks out, in the same two
                # steps, archives left behind (`tools/test_ci_checkouts.py`).
                self.assertEqual(steps[0] + steps[1], checkout)
                # The question is put exactly as `cargo-test` puts it, and
                # its failing is the job's.
                self.assertEqual(steps[2], asked)
                for step in steps[3:]:
                    with self.subTest(step=step.splitlines()[0]):
                        (condition,) = re.findall(r"(?m)^        if: (.*)$", step)
                        self.assertIn(self.NEEDS_RUST, condition)
                        self.assertNotIn("||", condition)

    def test_a_push_does_not_start_scope(self):
        """Nothing reads its notice there, and a job with nothing to do
        still waits for a runner."""
        jobs = workflow_jobs()
        self.assertIn("    if: github.event_name == 'pull_request' && github.event.pull_request.changed_files > 0\n",
                      jobs["scope"])
        self.assertEqual(len(re.findall(r"(?m)^    if:", jobs["scope"])), 1)
        # The verdict is told which job that is, and no other.
        self.assertEqual(gate_arguments("--pull-request-only"), ["scope"])
        # The verdict is told what the jobs were told. They are listed on a
        # push whatever the answer, and a job that is skipped there fails it.
        self.assertIn("--rust-gate \"${{ steps.scope.outputs.rust_gate == 'true' }}\"", jobs["cargo-test"])
        # Every other job is one a push starts, but for the second share of
        # the unit tests, all of which a push has in `cargo-test`. The verdict
        # need not be told of that one: it is not asked for on a push.
        shares = [name for name, body in jobs.items() if name != "cargo-test" and self.builds_a_share(body)]
        self.assertEqual(shares, ["rust-unit-tests-second"])
        (asked,) = [step for step in jobs["cargo-test"].split("\n      - ") if "python3 tools/ci_gate.py" in step]
        self.assertIn("\n        if: github.event_name == 'pull_request'\n", asked)
        for name, body in jobs.items():
            if name == "scope":
                continue
            with self.subTest(job=name):
                (condition,) = re.findall(r"(?m)^    if: (.*)$", body)
                if name in shares:
                    self.assertEqual(condition, self.PULL_REQUEST_ONLY)
                else:
                    self.assertIn("github.event_name != 'pull_request' || ", condition)

    RATCHETS = (
        "python3 tools/civvis_worktree_audit.py --selftest",
        "python3 tools/check_differential_golden.py",
        "python3 tools/civvis_inert.py --max 0",
        "python3 tools/gene_fires.py --max 0",
        "python3 tools/civ6_fidelity.py --check --max 0",
        "python3 tools/civ6_trajectory_fidelity.py --check --max 0",
        "python3 tools/genes.py check",
        "python3 tools/run_tool_tests.py",
        "python3 tools/eval_manifest.py --check",
    )

    def test_the_ratchets_run_beside_the_unit_tests_and_still_bind(self):
        """They were the last steps of `cargo-test`. In a job of their own
        they answer in two minutes and add nothing to the longest job, and they
        still gate a merge only while `cargo-test` waits for that job by name."""
        jobs = workflow_jobs()
        ratchets, gate = jobs["repository-ratchets"], jobs["cargo-test"]
        self.assertEqual(gate_arguments("--needs"), ["repository-ratchets"])
        # It starts with the run, and it runs whenever `cargo-test` does: the
        # same condition, and none that asks whether the change needs Rust.
        self.assertNotRegex(ratchets, r"(?m)^    needs:")
        condition = re.search(r"(?m)^    if: (.*)$", gate)
        self.assertIsNotNone(condition)
        self.assertEqual(re.findall(r"(?m)^    if: (.*)$", ratchets),
                         [condition.group(1)])
        self.assertNotIn("rust_gate", ratchets)
        for command in self.RATCHETS:
            with self.subTest(ratchet=command):
                self.assertEqual((ratchets + "\n").count(f"run: {command}\n"), 1)
                self.assertNotIn(command, gate, "it would run twice")
        # No ratchet is conditional or tolerated. Of the two conditions here,
        # one is on a step that checks nothing (it lists a pull request's
        # files), and the other has the tooling's tests run after a check
        # above them failed too.
        steps = re.sub(r"(?m)^ *#.*\n", "", ratchets[ratchets.index("    steps:"):])
        self.assertEqual(re.findall(r"- name: (.*)\n        if: (.*)\n", steps), [
            ("List what this pull request changes", "github.event_name == 'pull_request'"),
            ("Test the repository tooling", "success() || failure()")])
        self.assertEqual(steps.count("if:"), 2)
        self.assertNotIn("continue-on-error", steps)
        self.assertNotIn("|| true", steps)
        # `genes.py check` reads the commits the ledger names; they are
        # fetched in this job, before it.
        self.assertLess(
            ratchets.index("- name: Fetch clean source revisions for ledger checks"),
            ratchets.index("run: python3 tools/genes.py check"))
        self.assertNotIn("Fetch clean source revisions", gate)

    def test_no_job_sets_a_display_name(self):
        """The verdict finds jobs by the names the API reports, which are the
        job ids only while no job has a `name:` of its own."""
        for name, body in workflow_jobs().items():
            with self.subTest(job=name):
                self.assertNotRegex(body, r"(?m)^    name:")

    #: The one compiler flag a job of the gate may set, and only a job that
    #: builds a share of the unit tests (`tools/harness_share.py`): a helper
    #: that only the other share's tests call is unused in that build.
    SHARE_FLAGS = "      RUSTFLAGS: --cap-lints allow\n"
    #: And the one setting of its own a job may build with, only where its tests
    #: take seconds (`test_only_the_job_whose_tests_take_seconds_...`).
    UNOPTIMISED = '      CARGO_PROFILE_CI_OPT_LEVEL: "0"\n'

    def builds_a_share(self, job: str) -> bool:
        return "python3 tools/harness_share.py " in re.sub(r"(?m)^\s*#.*$", "", job)

    def test_the_rust_jobs_compile_as_cargo_test_does(self):
        jobs = workflow_jobs()
        environment = re.search(r"(?m)^    env:\n((?:      .*\n)+)", jobs["cargo-test"])
        self.assertIsNotNone(environment)
        self.assertIn(self.SHARE_FLAGS, environment.group(0))
        shared = environment.group(0).replace(self.SHARE_FLAGS, "")
        self.assertRegex(shared, r"\A    env:\n(?:      [A-Z_]+: .+\n)+\Z")
        for name in gate_arguments("--rust-lane"):
            with self.subTest(job=name):
                own = re.search(r"(?m)^    env:\n((?:      .*\n)+)", jobs[name])
                self.assertIsNotNone(own)
                set_apart = self.UNOPTIMISED if name == "rust-target-tests" else self.SHARE_FLAGS
                without_notes = re.sub(r"(?m)^ *#.*\n", "", own.group(0))
                self.assertEqual(without_notes.replace(set_apart, ""), re.sub(r"(?m)^ *#.*\n", "", shared))
                self.assertIn("uses: ./.github/actions/rust-gate-toolchain", jobs[name])

    def test_only_a_share_of_the_unit_tests_is_built_with_its_warnings_capped(self):
        """`rust-warnings` is the job that holds the crate to no warning, and
        it reads every test: it must never be the one that cannot see them."""
        jobs = workflow_jobs()
        sharing = [name for name in ("cargo-test", *gate_arguments("--rust-lane"))
                   if self.builds_a_share(jobs[name])]
        self.assertGreaterEqual(len(sharing), 2, sharing)
        self.assertNotIn("rust-warnings", sharing)
        for name, body in jobs.items():
            with self.subTest(job=name):
                code = re.sub(r"(?m)^\s*#.*$", "", body)
                self.assertEqual(code.count("cap-lints"), 1 if name in sharing else 0)
                self.assertEqual(self.SHARE_FLAGS in code, name in sharing)

    def test_the_compiling_jobs_ask_for_no_linker_and_install_none(self):
        """The compiler links with its own LLD on the runners' target, ahead
        of anything on PATH. The flag that asked for LLD and the package
        installed for it changed nothing in a paired measurement (#7512), and
        the install had failed `main`'s gate when an unrelated package
        repository was down. A linker setting that comes back has to come
        with a measurement that says it is the linker."""
        jobs = workflow_jobs()
        compiling = ("cargo-test", *gate_arguments("--rust-lane"))
        for name in compiling:
            with self.subTest(job=name):
                # The one flag there is caps lints in a share of the unit
                # tests and names no linker.
                flags = re.findall(r"(?m)^.*RUSTFLAGS.*\n", re.sub(r"(?m)^\s*#.*\n", "", jobs[name]))
                self.assertEqual(flags, [self.SHARE_FLAGS] if self.builds_a_share(jobs[name]) else [])
                self.assertNotIn("fuse-ld", jobs[name])
                self.assertNotIn("install-apt-packages", jobs[name])
                self.assertNotRegex(jobs[name], r"\bapt(?:-get)?\b")
        action = (ROOT / ".github" / "actions" / "rust-gate-toolchain"
                  / "action.yml").read_text(encoding="utf-8")
        steps = [line.partition("#")[0].rstrip() for line in action.splitlines()]
        steps = "\n".join(line for line in steps if line.strip())
        self.assertNotIn("install-apt-packages", steps)
        self.assertNotRegex(steps, r"\bapt(?:-get)?\b")
        self.assertNotIn("lld", steps)
        self.assertIn("uses: dtolnay/rust-toolchain@stable", steps)
        # The profile and the crate's cargo configuration name no linker
        # either, so the compiler's default is what every one of them gets.
        manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        self.assertNotRegex(manifest, r"(?m)^\s*linker\s*=")
        for config in (ROOT / ".cargo" / "config.toml", ROOT / ".cargo" / "config"):
            if config.is_file():
                text = config.read_text(encoding="utf-8")
                self.assertNotIn("fuse-ld", text)
                self.assertNotRegex(text, r"(?m)^\s*linker\s*=")

    def test_every_rust_job_compiles_without_local_lto(self):
        """`lto = false` still runs ThinLTO over the crate's own codegen
        units; only `"off"` stops it, and a bare `off` is YAML for false."""
        jobs = workflow_jobs()
        for name in ("cargo-test", *gate_arguments("--rust-lane")):
            with self.subTest(job=name):
                self.assertRegex(jobs[name], r'(?m)^      CARGO_PROFILE_CI_LTO: "off"$')

    def test_what_is_optimised_less_than_what_ships(self):
        """`rust-target-tests` spent five minutes optimising a library for
        tests that run in seconds: not at all. A pull request's unit tests: at
        1, which builds a share 92 s sooner and runs its tests in 51 s, not
        45 (without optimisation they would take minutes)."""
        jobs = workflow_jobs()
        found = {name: re.findall(r"(?m)^ +CARGO_PROFILE_CI_OPT_LEVEL: (.*)$", body) for name, body in jobs.items()}
        self.assertEqual({name: level for name, level in found.items() if level}, {
            "rust-target-tests": ['"0"', self.CRATES_LEVEL], "cargo-test": ['"1"'], "rust-unit-tests-second": ['"1"']})

    #: 1 on a pull request, as the library's unit tests are built; on `main`
    #: what the program ships at.
    CRATES_LEVEL = "${{ github.event_name == 'pull_request' && '1' || '3' }}"

    def test_the_tests_of_the_crates_beside_the_library_are_optimised(self):
        """The map tests left the library for a crate of their own (#10034) and
        so for the job that optimises nothing, where they took 200 s, not 30."""
        steps = workflow_jobs()["rust-target-tests"].split("\n      - ")
        leveled = [step for step in steps[1:] if "CARGO_PROFILE_CI_OPT_LEVEL" in step]
        self.assertEqual(len(leveled), 1)
        self.assertIn("\n        run: cargo test --workspace --exclude civvis ", leveled[0])
        self.assertIn(f"\n          CARGO_PROFILE_CI_OPT_LEVEL: {self.CRATES_LEVEL}\n", leveled[0])
        profile = (ROOT / "Cargo.toml").read_text(encoding="utf-8").split("[profile.release]\n", 1)[1].split("\n[", 1)[0]
        self.assertNotRegex(profile, r"(?m)^opt-level", "3 is what a release build has when it names no level")

    def test_main_runs_every_unit_test_as_optimised_as_what_ships(self):
        """That is what lets a pull request's be built for the wait. The level
        is set on the pull request's own step, and nothing else in the job,
        nor for all of it, says another than the profile's."""
        gate = workflow_jobs()["cargo-test"]
        leveled = [step for step in gate.split("\n      - ") if "CARGO_PROFILE_CI_OPT_LEVEL" in step]
        self.assertEqual(len(leveled), 1)
        self.assertRegex(leveled[0], r"(?m)^        if: github\.event_name == 'pull_request' && ")
        (mains,) = [step for step in gate.split("\n      - ") if step.startswith("name: Run all of the library's unit tests\n")]
        self.assertRegex(mains, r"(?m)^        run: cargo test --profile ci --locked --lib --no-fail-fast$")
        self.assertNotIn("env:", mains)
        profile = (ROOT / "Cargo.toml").read_text(encoding="utf-8").split("[profile.ci]\n", 1)[1].split("\n[", 1)[0]
        self.assertNotRegex(profile, r"(?m)^opt-level")

    def test_a_red_run_names_every_failing_test(self):
        """Stopping at the first failure cost a second trip through the gate
        on a quarter of the branches that failed a test (`tests.yml` has the
        count). Every command of the gate that runs Rust tests runs them all.
        """
        workflow = WORKFLOW.read_text(encoding="utf-8")
        commands = re.findall(
            r"(?m)^\s+run: (?:python3 tools/harness_share\.py \d+/\d+ -- )?(cargo (?:nextest run|test)\b.*)$",
            workflow)
        # The unit tests in their two shares, all of them in one build and
        # again a process to a test on `main`, the other targets, workspace
        # member crates, the doc-tests and the tools.
        self.assertEqual(len(commands), 8, commands)
        for command in commands:
            with self.subTest(command=command):
                self.assertIn(" --no-fail-fast", command)
        # And none is hidden in a script block where the pattern cannot see it.
        self.assertEqual(len(re.findall(r"\bcargo (?:nextest run|test) ", re.sub(r"(?m)^\s*#.*$", "", workflow))), 8)

    def steps_of(self, job: str) -> dict:
        """Each named step of a job: its `if` (or None) and its `run`."""
        found = {}
        for text in re.split(r"\n      - ", workflow_jobs()[job]):
            name = re.match(r"(?:name|uses): (.+)", text)
            if name:
                condition = re.search(r"\n        if: (.+)", text)
                command = re.search(r"\n        run: (.+)", text)
                found[name.group(1)] = (condition.group(1) if condition else None,
                                        command.group(1) if command else None)
        return found

    def test_the_unit_tests_run_in_one_process(self):
        """★ A process to each test cost a third more: 184 and 186 s under
        nextest against 122 and 123 s as `cargo test` runs the same binary,
        measured twice on one runner (`tests.yml` has the account). This is
        the step every pull request with a Rust change waits for."""
        steps = self.steps_of("cargo-test")
        condition, command = steps["Run the library's unit tests"]
        # Its share of them (`tools/harness_share.py`, which builds the
        # share and then gives the command as it is written here).
        self.assertRegex(command, r"\Apython3 tools/harness_share\.py 1/[2-9] -- cargo test ")
        self.assertEqual(self.the_command_a_share_runs(command),
                         "cargo test --profile ci --locked --lib --no-fail-fast")
        self.assertEqual(condition, "github.event_name == 'pull_request' && steps.scope.outputs.rust_gate == 'true'")
        # And `main` has all of them by the same command, in one build. The
        # two conditions between them are "the change needs Rust".
        self.assertEqual(steps["Run all of the library's unit tests"], (
            "github.event_name != 'pull_request' && steps.scope.outputs.rust_gate == 'true'",
            self.the_command_a_share_runs(command)))

    @staticmethod
    def the_command_a_share_runs(step: str) -> str:
        return re.sub(r"\Apython3 tools/harness_share\.py \d+/\d+ -- ", "", step)

    # One `main` commit in sixteen: a commit's id is as good as a die, and
    # unlike a die it gives the same answer when the run is run again.
    # Of those that ran the tests: there is no binary to run again otherwise.
    SAMPLED = ("github.event_name != 'pull_request' && endsWith(github.sha, '0') "
               "&& steps.scope.outputs.rust_gate == 'true'")

    def test_a_process_to_each_test_is_run_on_main_only_and_after_the_verdict(self):
        """It is what prints each test's time and what a test that leans on
        another's leavings fails under. No pull request waits for it: the
        step that installs nextest and the step that uses it both run only
        for a push."""
        steps = self.steps_of("cargo-test")
        again = "Run them again a process to each, for each test's time"
        self.assertEqual(steps[again], (self.SAMPLED,
                                        "cargo nextest run --cargo-profile ci --locked --lib --no-fail-fast"))
        self.assertEqual(steps["taiki-e/install-action@nextest"][0], self.SAMPLED)
        order = list(steps)
        self.assertLess(order.index("taiki-e/install-action@nextest"), order.index(again))
        self.assertLess(order.index("Run all of the library's unit tests"), order.index(again))
        # Whatever it selects, the verdict's command selects: same profile,
        # same target, the two spellings of one build.
        verdict = steps["Run all of the library's unit tests"][1]
        self.assertEqual(steps[again][1].replace("nextest run --cargo-profile", "test --profile"), verdict)
        # And nothing else in the job needs nextest, so nothing can run
        # where it was not installed.
        uses = [name for name, (_, command) in steps.items() if command and "nextest" in command]
        self.assertEqual(uses, [again])

    def test_the_second_run_is_of_a_sample_of_mains_commits(self):
        """★ It holds a runner for minutes and the account has forty: on
        every push it was seven runner-hours a day for the same list of
        times. The sample must still be of `main` only, must be the same
        sample for the step that installs nextest and the step that runs it
        (or the run fails for want of the tool), and must be a real one: an
        id always ends in one of sixteen characters."""
        steps = self.steps_of("cargo-test")
        again = "Run them again a process to each, for each test's time"
        self.assertEqual(steps[again][0], steps["taiki-e/install-action@nextest"][0])
        on_main, sampled, tested = steps[again][0].split(" && ")
        self.assertEqual(on_main, "github.event_name != 'pull_request'")
        self.assertEqual(tested, "steps.scope.outputs.rust_gate == 'true'")
        ending = re.fullmatch(r"endsWith\(github\.sha, '([0-9a-f])'\)", sampled)
        self.assertIsNotNone(ending, sampled)
        # The verdict is never sampled: every commit's tests run once.
        self.assertNotIn("endsWith", steps["Run all of the library's unit tests"][0])
        # The install and the run, in the one job that has `main`'s unit
        # tests, all of them, so that a sampled commit has every test's time.
        jobs = workflow_jobs()
        checks = (ROOT / ".github/actions/site-checks/action.yml").read_text(encoding="utf-8")
        uncommented = "\n".join([*jobs.values(), checks])
        # The one other sample of the workflow is the site's: the push that
        # plays every page (`beta/changed_paths_test.py`), the same one.
        self.assertEqual(uncommented.count("endsWith(github.sha"), 2 + 1)
        self.assertIn(f"!{sampled}", checks)
        self.assertEqual(jobs["cargo-test"].count(steps[again][0]), 2)

    def test_the_two_test_jobs_take_every_test_target(self):
        """`--lib`, every shipping binary and `--test '*'` are everything
        nextest selects by default only while the crate has no example or
        bench target. (`--bins` named the binaries until the job took the
        feature: `OneBuildForTheSmallerTests` holds the names to the crate.)"""
        jobs = workflow_jobs()
        self.assertIn("cargo test --profile ci --locked --lib --no-fail-fast\n",
                      jobs["cargo-test"] + "\n")
        self.assertIn("cargo nextest run --cargo-profile ci --locked --features developer-tools"
                      " --bin civvis --bin civvis_orders --test '*' --no-fail-fast\n",
                      jobs["rust-target-tests"] + "\n")
        self.assertIn("cargo test --workspace --exclude civvis --profile ci --locked --no-fail-fast\n",
                      jobs["rust-target-tests"] + "\n")
        self.assertIn("cargo test --doc --profile ci --locked",
                      jobs["rust-target-tests"])
        manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        self.assertIn("[workspace]", manifest)
        for table in ("[[example]]", "[[bench]]"):
            with self.subTest(table=table):
                self.assertNotIn(
                    table, manifest,
                    f"Cargo.toml gained {table}: decide which job of tests.yml "
                    "builds and tests it, then widen this test")
        for directory in ("examples", "benches"):
            with self.subTest(directory=directory):
                self.assertFalse(
                    (ROOT / directory).exists(),
                    f"{directory}/ holds targets Cargo discovers by itself and "
                    "neither test job of tests.yml selects")
        # A `[[test]]` table can turn the harness or the target off; `--test
        # '*'` covers whatever it declares, but say so when one appears.
        self.assertNotIn("[[test]]", manifest)


FEATURE = "developer-tools"


def binaries() -> dict:
    """Each `[[bin]]` of the crate and the features it requires."""
    manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    found = {}
    for table in re.split(r"^\[\[bin\]\]\n", manifest, flags=re.MULTILINE)[1:]:
        table = re.split(r"^\[", table, flags=re.MULTILINE)[0]
        name = re.search(r'^name = "([^"]+)"', table, flags=re.MULTILINE).group(1)
        required = re.search(r"^required-features = \[(.*)\]", table, flags=re.MULTILINE)
        found[name] = re.findall(r'"([^"]+)"', required.group(1)) if required else []
    return found


def step_script(job: str, step: str) -> str:
    """The lines of a step's `run: |`, as the runner's shell is given them."""
    text = WORKFLOW.read_text(encoding="utf-8")
    start = text.index(f"\n  {job}:\n")
    body = text[start:].split(f"      - name: {step}\n", 1)[1]
    lines = body.split("        run: |\n", 1)[1].splitlines()
    script = []
    for line in lines:
        if line.strip() and not line.startswith("          "):
            break
        script.append(line[10:])
    return "\n".join(script) + "\n"


class OneBuildForTheSmallerTests(unittest.TestCase):
    """★ `rust-target-tests` compiles the library once for three steps.

    The developer tools are built with the `developer-tools` feature, and a
    feature changes the library's fingerprint, so their tests had a job and a
    second compile of the library to themselves: 477 s for the two builds on
    one runner against 337 s for the one (#7491, 2026-12-13), three
    runner-minutes on every run of the gate. One build serves all three steps
    only if each passes the same features, and it tests what ships only while
    the feature is an addition and the build without it is still held.
    """

    TESTS = "Run the binaries' own tests and the integration tests"
    DOCS = "Validate Rust documentation examples"
    TOOLS = "Tournament settings, provenance, and isolated live-action regressions"

    def steps(self) -> dict:
        return TheWorkflowKeepsTheBargain.steps_of(self, "rust-target-tests")

    def test_the_three_steps_are_one_job_and_one_feature_set(self):
        jobs = workflow_jobs()
        self.assertNotIn("rust-tool-tests", jobs)
        steps = self.steps()
        commands = [steps[name][1] for name in (self.TESTS, self.DOCS, self.TOOLS)]
        for command in commands:
            with self.subTest(command=command):
                # One spelling of the feature, the profile and the lock in
                # each: a difference in any is a second build of the library.
                self.assertEqual(command.count(f"--features {FEATURE}"), 1)
                self.assertEqual(command.count("--features"), 1)
                self.assertRegex(command, r"--(cargo-)?profile ci\b")
                self.assertIn("--locked", command)
                self.assertIn("--no-fail-fast", command)
                self.assertNotIn("--release", command)
                self.assertNotIn("--all-features", command)
        # And nothing in the job's own environment sets one of them apart.
        # (No compiler flag is set at all since the linker flag went; one on
        # a single step would rebuild the library for that step.)
        self.assertNotIn("RUSTFLAGS", jobs["rust-target-tests"])
        self.assertNotIn("CARGO_TARGET_DIR", jobs["rust-target-tests"])

    def test_the_tools_are_tested_whatever_the_steps_before_them_said(self):
        # They had a job of their own, which a failing integration test did
        # not stop. `!cancelled()` and not `always()`: a cancelled run stops.
        steps = self.steps()
        self.assertEqual(steps[self.TOOLS][0],
                         "${{ !cancelled() && steps.scope.outputs.rust_gate == 'true' }}")
        self.assertEqual(steps[self.TESTS][0], TheWorkflowKeepsTheBargain.NEEDS_RUST)
        order = list(steps)
        self.assertLess(order.index(self.TESTS), order.index(self.TOOLS))

    def test_every_shipping_binary_is_named_and_no_tool_is_run_for_one(self):
        """`--bins` would do the first half by itself, and with the feature
        on it would also build and run the fifteen tools' harnesses."""
        steps = self.steps()
        crate = binaries()
        shipping = sorted(name for name, needs in crate.items() if not needs)
        self.assertEqual(sorted(re.findall(r"--bin (\w+)", steps[self.TESTS][1])), shipping,
                         "a binary without required-features is tested by name in "
                         "rust-target-tests: name the new one there")
        self.assertNotIn("--bins", steps[self.TESTS][1])
        self.assertIn("--test '*'", steps[self.TESTS][1])
        tools = re.findall(r"--bin (\w+)", steps[self.TOOLS][1])
        # A tool's tests leave the gate by changing this line, not by a slip
        # of the workflow's.
        self.assertEqual(tools, ["gene_screen", "live_divergence", "victory_eval", "science_race", "audit"])
        for name in tools:
            with self.subTest(tool=name):
                self.assertEqual(crate.get(name), [FEATURE])
        # The only feature a binary asks for is the one the job passes.
        self.assertLessEqual({feature for needs in crate.values() for feature in needs}, {FEATURE})

    def test_the_feature_only_adds_functions(self):
        """Why a build with the feature stands in for one without: with it
        on, every line without it is still compiled, unchanged. That holds
        while the feature is only ever the condition on a whole public
        function, never on a statement, never negated, never read with
        `cfg!`. This is every mention of it in the crate's sources."""
        manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        self.assertIn(f"\n{FEATURE} = []\n", manifest,
                      "the feature turns on another feature or a dependency: "
                      "it no longer only adds to this crate")
        self.assertNotRegex(manifest, r"(?m)^default = \[[^\]]*developer-tools")
        mentions = 0
        for folder in ("src", "tests"):
            for path in sorted((ROOT / folder).rglob("*.rs")):
                lines = path.read_text(encoding="utf-8").splitlines()
                for number, line in enumerate(lines):
                    if FEATURE not in line and "developer_tools" not in line:
                        continue
                    where = f"{path.relative_to(ROOT)}:{number + 1}"
                    if line.lstrip().startswith("//"):
                        continue
                    mentions += 1
                    self.assertEqual(line.strip(), f'#[cfg(feature = "{FEATURE}")]', where)
                    following = next(text.strip() for text in lines[number + 1:]
                                     if text.strip() and not text.strip().startswith(("///", "//", "#[")))
                    self.assertRegex(following, r"^pub fn \w+", where)
        self.assertGreater(mentions, 0, "the feature gates nothing: the scan has stopped finding it")

    def test_the_build_without_the_feature_is_every_target_and_no_feature(self):
        job = workflow_jobs()["rust-warnings"]
        self.assertIn("cargo check --workspace --profile ci --locked --all-targets", job)
        self.assertNotIn("--features", job)
        self.assertNotIn("|| true", job)

    def run_the_check(self, said: str, status: int):
        """The step's own lines, with a `cargo` that says this and exits so.

        In colour unless it is asked for none, as cargo does on a runner,
        where `CARGO_TERM_COLOR` is `always`.
        """
        import os
        import subprocess
        import tempfile
        script = step_script("rust-warnings", "The crate compiles without warnings")
        with tempfile.TemporaryDirectory() as folder:
            cargo = Path(folder) / "cargo"
            coloured = re.sub(r"\b(warning|error)\b", "\x1b[1m\x1b[33m\\1\x1b[0m", said)
            cargo.write_text(
                f"#!/bin/sh\ncase \"$*\" in *'--color never'*) cat <<'SAID'\n{said}\nSAID\n;;\n"
                f"*) cat <<'SAID'\n{coloured}\nSAID\n;; esac\nexit {status}\n", encoding="utf-8")
            cargo.chmod(0o755)
            return subprocess.run(
                ["bash", "--noprofile", "--norc", "-eo", "pipefail", "-c", script],
                env={**os.environ, "PATH": f"{folder}{os.pathsep}{os.environ['PATH']}", "RUNNER_TEMP": folder},
                capture_output=True, text=True, check=False)

    def test_a_crate_that_does_not_compile_without_the_feature_fails_there(self):
        error = ("src/bin/civvis.rs:12:5: error[E0425]: cannot find function "
                 "`table_with_located_cities` in module `odds`\nerror: could not compile `civvis`")
        ran = self.run_the_check(error, 101)
        self.assertEqual(ran.returncode, 101, ran.stdout + ran.stderr)
        self.assertIn("does not compile without the developer-tools feature", ran.stdout)
        self.assertIn("E0425", ran.stdout)

    def test_a_warning_still_fails_it_and_a_clean_build_passes(self):
        warned = self.run_the_check("src/game.rs:7:9: warning: unused variable: `x`", 0)
        self.assertEqual(warned.returncode, 1, warned.stdout + warned.stderr)
        self.assertIn("src/game.rs:7:9: warning", warned.stdout)
        ws_warned = self.run_the_check(
            "crates/civvis-foundation/src/hex.rs:7:9: warning: unused variable: `x`", 0
        )
        self.assertEqual(ws_warned.returncode, 1, ws_warned.stdout + ws_warned.stderr)
        self.assertIn("crates/civvis-foundation/src/hex.rs:7:9: warning", ws_warned.stdout)
        # A dependency's warning is not this repository's build to break.
        clean = self.run_the_check("/home/runner/.cargo/registry/x/lib.rs:1:1: warning: unused\n"
                                   "    Finished `ci` profile", 0)
        self.assertEqual(clean.returncode, 0, clean.stdout + clean.stderr)
        self.assertIn("no rustc warnings in src/ or crates/", clean.stdout)
        # A warning and an error together are both shown; the warning's is the exit.
        both = self.run_the_check("src/game.rs:7:9: warning: unused variable: `x`\n"
                                  "src/game.rs:9:1: error: expected item", 101)
        self.assertEqual(both.returncode, 1)


if __name__ == "__main__":
    unittest.main()
