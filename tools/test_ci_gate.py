"""`cargo-test` still carries the whole Rust gate now that it is several jobs.

`tests.yml` runs the gate's compiles side by side: `cargo-test` runs the
library's unit tests while `rust-target-tests`, `rust-tool-tests` and
`rust-warnings` build the rest. Only `cargo-test` is required on `main`, so
the split is safe only while three things hold, and each is checked here
against the workflow as it is written:

* the last step of `cargo-test` reads the other jobs (`tools/ci_gate.py`) and
  every job of the workflow is accounted for in that call, the repository's
  ratchets among them (`repository-ratchets`, which compiles nothing);
* `cargo-test` itself waits on nothing, so its check run exists from the
  first second of a run;
* the two test jobs between them select every test target the crate has.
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


def workflow_jobs() -> dict:
    """Each job of tests.yml and its text, comments stripped.

    Read as text on purpose: a runner's Python has no YAML parser, and the
    stripping is what keeps a job named in a comment from counting.
    """
    lines = []
    for line in WORKFLOW.read_text(encoding="utf-8").splitlines():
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
    LANE = ("rust-target-tests", "rust-tool-tests", "rust-warnings")
    ADVISORY = ("published-build", "control-mod")

    def judge(self, jobs, rust_gate=True, push=False):
        return ci_gate.verdict(
            jobs, own="cargo-test", rust_lane=self.LANE,
            advisory=self.ADVISORY, rust_gate=rust_gate,
            pull_request_only=("scope",), push=push)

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

    def test_a_failure_does_not_wait_for_the_jobs_still_running(self):
        state, lines = self.judge(self.run_of(
            rust_tool_tests=job("rust-tool-tests", conclusion="failure"),
            rust_target_tests=job("rust-target-tests", "in_progress", None)))
        self.assertEqual(state, ci_gate.FAILED)
        self.assertIn("rust-tool-tests: failure", lines)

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
        self.assertEqual(len(lines), 3)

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
        waiting = self.run_of(scope=unstarted, rust_tool_tests=job("rust-tool-tests", "queued", None))
        self.assertEqual(self.judge(waiting, push=True), (ci_gate.PENDING, ["rust-tool-tests: queued"]))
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
        jobs = self.run_of() + [job("published-build", conclusion="failure"),
                                job("control-mod", "in_progress", None)]
        self.assertEqual(self.judge(jobs), (ci_gate.PASSED, []))

    def test_a_run_that_does_not_list_this_job_is_not_trusted(self):
        state, lines = self.judge([job("scope"), job("cargo-test (1)")])
        self.assertEqual(state, ci_gate.FAILED)
        self.assertIn("cargo-test", lines[0])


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
        forever = iter(lambda: (ci_gate.PENDING, ["rust-tool-tests: in_progress"]), None)
        passed, said, waited = self.wait(forever, timeout_seconds=100.0)
        self.assertFalse(passed)
        self.assertEqual(waited, 100.0)
        self.assertEqual(said[-1], "timed out waiting on: rust-tool-tests: in_progress")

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


class TheWorkflowKeepsTheBargain(unittest.TestCase):
    def test_cargo_test_ends_by_reading_the_other_jobs(self):
        body = workflow_jobs()["cargo-test"]
        steps = re.findall(r"^      - (?:name|uses): (.*)$", body, re.M)
        self.assertEqual(steps[-1], "Every other job of this gate passed")
        last = body[body.rindex("      - name: Every other job of this gate passed"):]
        self.assertIn("python3 tools/ci_gate.py", last)
        self.assertIn("GH_TOKEN: ${{ github.token }}", last)
        # A conditional or tolerated verdict step is a gate that can be skipped.
        self.assertNotIn("if:", last)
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
        self.assertTrue(lane and advisory)
        # The jobs started by `scope` are exactly the ones the verdict lets
        # be skipped when the change needs no Rust.
        started_by_scope = sorted(
            name for name, body in jobs.items()
            if re.search(r"(?m)^    needs: scope$", body))
        self.assertEqual(started_by_scope, sorted(lane))
        for name in lane:
            with self.subTest(job=name):
                self.assertIn(self.STARTED + "\n", jobs[name] + "\n")
                self.assertEqual(len(re.findall(r"(?m)^    if:", jobs[name])), 1)
        # Whatever is left is discovered at run time and has to pass.
        self.assertEqual(
            sorted(set(jobs) - set(lane) - set(advisory)),
            ["cargo-test", "repository-ratchets", "scope"])
        for name in advisory:
            with self.subTest(advisory=name):
                self.assertIn(name, jobs)
                self.assertIn(name, collab.ADVISORY_CHECKS)
        for name in (*lane, "repository-ratchets", "scope"):
            with self.subTest(folded=name):
                self.assertEqual(collab.FOLDED_CHECKS.get(name), "cargo-test")

    # What starts a Rust job: on a pull request `scope`'s answer, on a push
    # nothing but the push. `!cancelled()` is there because a job whose
    # needed job was skipped is skipped too unless its own condition calls a
    # status function, and on a push `scope` is skipped.
    STARTED = ("    if: ${{ !cancelled() && (github.event_name != 'pull_request' "
               "|| needs.scope.outputs.rust_gate == 'true') }}")

    def test_a_push_queues_the_rust_jobs_with_the_run(self):
        """★ `scope` did nothing on a push and still waited for a runner,
        with the three Rust jobs waiting behind it; `cargo-test` then
        finished first and held its runner until they were done (5.7
        runner-hours in five on 2026-12-13, tests.yml has the account). So a
        push does not start it."""
        jobs = workflow_jobs()
        self.assertIn("    if: github.event_name == 'pull_request' && github.event.pull_request.changed_files > 0\n",
                      jobs["scope"])
        self.assertEqual(len(re.findall(r"(?m)^    if:", jobs["scope"])), 1)
        # The verdict is told which job that is, and no other.
        self.assertEqual(gate_arguments("--pull-request-only"), ["scope"])
        # On a push the verdict holds the Rust jobs to a pass, skipped or not.
        self.assertIn("--rust-gate \"${{ github.event_name != 'pull_request' "
                      "|| steps.scope.outputs.rust_gate == 'true' }}\"", jobs["cargo-test"])
        # Every other job is one a push starts, so `scope` is the only job
        # whose being skipped there the verdict has to be told about.
        for name, body in jobs.items():
            if name == "scope":
                continue
            with self.subTest(job=name):
                conditions = re.findall(r"(?m)^    if: (.*)$", body)
                self.assertEqual(len(conditions), 1)
                self.assertIn("github.event_name != 'pull_request' || ", conditions[0])

    RATCHETS = (
        "python3 tools/civvis_worktree_audit.py --selftest",
        "python3 tools/check_differential_golden.py",
        "python3 tools/civvis_inert.py --max 0",
        "python3 tools/gene_fires.py --max 0",
        "python3 tools/civ6_fidelity.py --check --max 0",
        "python3 tools/civ6_trajectory_fidelity.py --check --max 0",
        "python3 tools/genes.py check",
    )

    def test_the_ratchets_run_beside_the_unit_tests_and_still_bind(self):
        """They were the last steps of `cargo-test`. In a job of their own
        they answer in a minute and add nothing to the longest job, and they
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
        # No ratchet is conditional or tolerated.
        steps = ratchets[ratchets.index("    steps:"):]
        self.assertNotIn("if:", steps)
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

    def test_the_rust_jobs_compile_as_cargo_test_does(self):
        jobs = workflow_jobs()
        environment = re.search(r"(?m)^    env:\n((?:      .*\n)+)", jobs["cargo-test"])
        self.assertIsNotNone(environment)
        for name in gate_arguments("--rust-lane"):
            with self.subTest(job=name):
                self.assertIn(environment.group(0), jobs[name])
                self.assertIn("uses: ./.github/actions/rust-gate-toolchain", jobs[name])

    def test_every_rust_job_compiles_without_local_lto(self):
        """`lto = false` still runs ThinLTO over the crate's own codegen
        units; only `"off"` stops it, and a bare `off` is YAML for false."""
        jobs = workflow_jobs()
        for name in ("cargo-test", *gate_arguments("--rust-lane")):
            with self.subTest(job=name):
                self.assertRegex(jobs[name], r'(?m)^      CARGO_PROFILE_CI_LTO: "off"$')

    def test_a_red_run_names_every_failing_test(self):
        """Stopping at the first failure cost a second trip through the gate
        on a quarter of the branches that failed a test (`tests.yml` has the
        count). Every command of the gate that runs Rust tests runs them all.
        """
        workflow = WORKFLOW.read_text(encoding="utf-8")
        commands = re.findall(r"(?m)^\s+run: (cargo (?:nextest run|test)\b.*)$", workflow)
        # The unit tests, the same again a process each on `main`, the other
        # targets, the doc-tests and the tools.
        self.assertEqual(len(commands), 5, commands)
        for command in commands:
            with self.subTest(command=command):
                self.assertIn(" --no-fail-fast", command)
        # And none is hidden in a script block where the pattern cannot see it.
        self.assertEqual(len(re.findall(r"\bcargo (?:nextest run|test) ", re.sub(r"(?m)^\s*#.*$", "", workflow))), 5)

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
        self.assertEqual(command, "cargo test --profile ci --locked --lib --no-fail-fast")
        self.assertEqual(condition, "github.event_name != 'pull_request' || steps.scope.outputs.rust_gate == 'true'")

    # One `main` commit in sixteen: a commit's id is as good as a die, and
    # unlike a die it gives the same answer when the run is run again.
    SAMPLED = "github.event_name != 'pull_request' && endsWith(github.sha, '0')"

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
        self.assertLess(order.index("Run the library's unit tests"), order.index(again))
        # Whatever it selects, the verdict's command selects: same profile,
        # same target, the two spellings of one build.
        verdict = steps["Run the library's unit tests"][1]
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
        on_main, _, sampled = steps[again][0].partition(" && ")
        self.assertEqual(on_main, "github.event_name != 'pull_request'")
        ending = re.fullmatch(r"endsWith\(github\.sha, '([0-9a-f])'\)", sampled)
        self.assertIsNotNone(ending, sampled)
        # The verdict is never sampled: every commit's tests run once.
        self.assertNotIn("endsWith", steps["Run the library's unit tests"][0])
        uncommented = "\n".join(workflow_jobs().values())
        self.assertEqual(uncommented.count("endsWith(github.sha"), 2)

    def test_the_two_test_jobs_take_every_test_target(self):
        """`--lib` and `--bins --test '*'` are everything nextest selects by
        default only while the crate has no example or bench target."""
        jobs = workflow_jobs()
        self.assertIn("cargo test --profile ci --locked --lib --no-fail-fast\n",
                      jobs["cargo-test"] + "\n")
        self.assertIn("cargo nextest run --cargo-profile ci --locked --bins --test '*' --no-fail-fast\n",
                      jobs["rust-target-tests"] + "\n")
        self.assertIn("cargo test --doc --profile ci --locked",
                      jobs["rust-target-tests"])
        manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        for table in ("[[example]]", "[[bench]]", "[workspace]"):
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


if __name__ == "__main__":
    unittest.main()
