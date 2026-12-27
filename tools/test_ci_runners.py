#!/usr/bin/env python3
"""`ci_runners.py` counts what a run held and what became of it."""

import contextlib
import datetime as dt
import io
import re
import unittest
from pathlib import Path

import ci_runners

ROOT = Path(__file__).resolve().parent.parent
NOW = dt.datetime(2026, 12, 27, 3, 0, 0, tzinfo=dt.timezone.utc)


def at(minute: float) -> str:
    """A time `minute` minutes after two o'clock, as GitHub writes it."""
    moment = dt.datetime(2026, 12, 27, 2, 0, 0, tzinfo=dt.timezone.utc) + dt.timedelta(minutes=minute)
    return moment.strftime("%Y-%m-%dT%H:%M:%SZ")


def job(name, created, started=None, completed=None, conclusion=None, steps=()):
    """A job as GitHub lists it. One that was never given a runner (`started`
    left out) is written as started the second it was asked for, with no
    runner's number: so is one that waits, and one cancelled while it waited."""
    status = "completed" if completed is not None else "in_progress" if started is not None else "queued"
    return {"name": name, "status": status, "conclusion": conclusion,
            "runner_id": 1000320208 if started is not None else (0 if completed is not None else None),
            "created_at": at(created), "started_at": at(started if started is not None else created),
            "completed_at": at(completed) if completed is not None else None,
            "steps": [{"name": step, "conclusion": outcome} for step, outcome in steps]}


def run(number, branch, sha, conclusion, started=0):
    return {"id": number, "head_branch": branch, "head_sha": sha, "status": "completed",
            "conclusion": conclusion, "created_at": at(started), "run_started_at": at(started),
            "repository": {"owner": {"login": "owner"}}}


class WhatAJobHeld(unittest.TestCase):
    def test_a_finished_job_held_its_runner_from_start_to_end(self):
        self.assertEqual(ci_runners.held(job("a", 0, 2, 7, "success"), NOW), 300)
        self.assertEqual(ci_runners.waited(job("a", 0, 2, 7, "success"), NOW), 120)

    def test_a_job_at_work_holds_one_until_now_and_a_waiting_one_none(self):
        self.assertEqual(ci_runners.held(job("a", 50, 55), NOW), 300)
        self.assertEqual(ci_runners.held(job("a", 50), NOW), 0)
        self.assertEqual(ci_runners.waited(job("a", 50), NOW), 600)

    def test_a_job_cancelled_while_it_waited_held_no_runner(self):
        """Its times say it started when it was asked for and ended when it
        was cancelled, seven minutes later: it spent them waiting."""
        never = job("a", 0, None, 7, "cancelled")
        self.assertEqual(never["started_at"], never["created_at"])
        self.assertEqual(ci_runners.held(never, NOW), 0)
        self.assertEqual(ci_runners.waited(never, NOW), 420)

    def test_a_job_cancelled_at_work_held_its_runner_until_then(self):
        self.assertEqual(ci_runners.held(job("a", 0, 5, 7, "cancelled"), NOW), 120)

    def test_a_skipped_job_took_nothing(self):
        skipped = job("a", 0, 1, 1, "skipped")
        self.assertEqual((ci_runners.held(skipped, NOW), ci_runners.waited(skipped, NOW)), (0, 0))

    def test_a_matrix_job_is_counted_under_one_name(self):
        self.assertEqual(ci_runners.job_name({"name": "play (3)"}), "play")
        self.assertEqual(ci_runners.job_name({"name": "site-rehearsal / publish"}), "site-rehearsal / publish")

    def test_a_task_branch_names_its_session(self):
        self.assertEqual(ci_runners.session("agent/m4-air/codex-47/walls-20261226T010203Z-a31f"), "codex-47")
        self.assertEqual(ci_runners.session("main"), "main")


class WhatBecameOfARun(unittest.TestCase):
    def test_the_four_ends(self):
        merged = {"m"}
        self.assertEqual(ci_runners.fate(run(1, "b", "m", "success"), merged), ci_runners.MERGED)
        self.assertEqual(ci_runners.fate(run(1, "b", "x", "cancelled"), merged), ci_runners.CANCELLED)
        self.assertEqual(ci_runners.fate(run(1, "b", "x", "failure"), merged), ci_runners.RED)
        self.assertEqual(ci_runners.fate(run(1, "b", "x", "success"), merged), ci_runners.GREEN)

    def test_the_run_on_the_merged_commit_is_that_whatever_it_concluded(self):
        """A run cancelled and started again on the commit that merged was
        still spent on what merged."""
        self.assertEqual(ci_runners.fate(run(1, "b", "m", "cancelled"), {"m"}), ci_runners.MERGED)

    def test_the_verdicts_own_step_is_no_cause(self):
        jobs = [
            job("cargo-test", 0, 1, 9, "failure", [(ci_runners.VERDICT_STEP, "failure"), ("Run the library's unit tests", "success")]),
            job("repository-ratchets", 0, 1, 4, "failure", [("Every gene has been shown to fire in at least one game", "failure")]),
            job("rust-warnings", 0, 1, 3, "success", [("The crate compiles without warnings", "success")]),
        ]
        self.assertEqual(ci_runners.failed_steps(jobs),
                         [("repository-ratchets", "Every gene has been shown to fire in at least one game")])

    def test_a_test_that_fails_in_the_verdict_job_is_a_cause(self):
        jobs = [job("cargo-test", 0, 1, 9, "failure", [("Run the library's unit tests", "failure")])]
        self.assertEqual(ci_runners.failed_steps(jobs), [("cargo-test", "Run the library's unit tests")])

    def test_the_names_are_the_workflows(self):
        """The gate's file, its required job and that job's last step: renamed
        there, the report would count the wrong things without a word."""
        source = (ROOT / ".github" / "workflows" / ci_runners.GATE).read_text(encoding="utf-8")
        self.assertRegex(source, rf"(?m)^  {re.escape(ci_runners.VERDICT_JOB)}:$")
        self.assertRegex(source, rf"(?m)^      - name: {re.escape(ci_runners.VERDICT_STEP)}$")


class TheReports(unittest.TestCase):
    def gate(self):
        runs = [
            run(1, "agent/m/alpha/one-20261226T010203Z-aaaa", "merged", "success"),
            run(2, "agent/m/alpha/one-20261226T010203Z-aaaa", "old", "cancelled"),
            run(3, "agent/m/beta/two-20261226T010203Z-bbbb", "red", "failure"),
            run(4, "agent/m/beta/two-20261226T010203Z-bbbb", "green", "success"),
        ]
        jobs = [
            [job("cargo-test", 0, 3, 13, "success"), job("rust-warnings", 0, 9, 11, "success")],   # 12 min
            # 12 min: the second job waited all seven minutes and held nothing.
            [job("cargo-test", 0, 1, 7, "cancelled"), job("scope", 0, 1, 7, "cancelled"),
             job("rust-warnings", 0, None, 7, "cancelled")],
            [job("cargo-test", 0, 1, 19, "failure", [(ci_runners.VERDICT_STEP, "failure")]),
             job("repository-ratchets", 0, 1, 7, "failure", [("Test the repository tooling", "failure")])],  # 24 min
            [job("cargo-test", 0, 1, 13, "success")],                                                 # 12 min
        ]
        return ci_runners.gate_report(runs, jobs, ["merged"], NOW, 6)

    def test_the_gate_report_adds_up(self):
        said = self.gate()
        self.assertIn("4 runs of the gate on pull requests in 6 h, 1.0 runner-hours: 0.2 runners all the time", said)
        rows = {line.split("  ")[0]: line.split() for line in said.splitlines()}
        self.assertEqual(rows[ci_runners.MERGED][-3:], ["1", "0.2", "20.0%"])
        self.assertEqual(rows[ci_runners.CANCELLED][-3:], ["1", "0.2", "20.0%"])
        self.assertEqual(rows[ci_runners.RED][-3:], ["1", "0.4", "40.0%"])
        self.assertEqual(rows[ci_runners.GREEN][-3:], ["1", "0.2", "20.0%"])

    def test_it_says_who_and_why(self):
        said = self.gate()
        rows = {line.split()[0]: line.split() for line in said.splitlines() if line.strip()}
        # session, runs, runner-hours, share, cancelled, cancelled runner-hours, red
        self.assertEqual(rows["beta"], ["beta", "2", "0.6", "60.0%", "0", "0.0", "1"])
        self.assertEqual(rows["alpha"], ["alpha", "2", "0.4", "40.0%", "1", "0.2", "0"])
        self.assertIn("step that failed, of 1 red runs", said)
        self.assertIn("repository-ratchets / Test the repository tooling", said)
        self.assertNotIn(f"cargo-test / {ci_runners.VERDICT_STEP}", said)

    def test_it_says_how_long_a_verdict_took_and_how_long_a_job_waited(self):
        # Three runs reached a verdict, after 13, 19 and 13 minutes; their
        # slowest jobs waited 9, 1 and 1 minutes for a runner.
        self.assertIn("push to verdict, 3 runs that reached one: a median 13.0 min; "
                      "the job that waited longest for a runner waited a median 1.0 min", self.gate())

    def test_who_holds_a_runner_now(self):
        jobs = [job("cargo-test", 50, 52), job("cargo-test", 55, 58), job("play (0)", 30, 31),
                job("rust-warnings", 50), job("rust-warnings", 56), job("scope", 58),
                job("done", 0, 1, 2, "success")]
        said = ci_runners.now_report(jobs, NOW, 40)
        self.assertIn("3 jobs hold a runner (the account runs 40 at a time), 3 wait for one: "
                      "a median 240 s so far, 600 s the longest", said)
        rows = {line.split()[0]: line.split() for line in said.splitlines()[2:]}
        self.assertEqual(rows["cargo-test"], ["cargo-test", "2", "0", "-"])
        self.assertEqual(rows["rust-warnings"], ["rust-warnings", "0", "2", "600"])
        self.assertNotIn("done", rows)

    def test_runner_time_by_job(self):
        said = ci_runners.jobs_report({
            "tests": [job("cargo-test", 0, 1, 31, "success"), job("cargo-test", 0, 5, 20, "cancelled"),
                      job("cargo-test", 0, None, 40, "cancelled"), job("cargo-test", 30)],
            "wasm-qualify": [job("wasm-qualify", 0, 2, 17, "success"), job("idle", 0, 1, 1, "skipped")],
        }, NOW, 2)
        self.assertIn("1.0 runner-hours in 2 h: 0.5 runners all the time", said)
        rows = {line.split("  ")[0]: line.split() for line in said.splitlines()}
        # jobs, runner-hours, share, median held, median waited, cancelled runner-hours
        self.assertEqual(rows["tests / cargo-test"][-6:], ["2", "0.8", "75.0%", "1800", "300", "0.2"])
        self.assertEqual(rows["wasm-qualify / wasm-qualify"][-6:], ["1", "0.2", "25.0%", "900", "120", "0.0"])
        self.assertNotIn("idle", said)


class WhatItAsksGitHub(unittest.TestCase):
    def test_runs_are_asked_for_a_workflow_at_a_time_until_a_short_page(self):
        asked = []

        def fetch(path):
            asked.append(path)
            page = int(re.search(r"[?&]page=(\d+)", path).group(1))
            return {"workflow_runs": [{"id": page * 1000 + at_} for at_ in range(100 if page < 3 else 7)]}

        since = dt.datetime(2026, 12, 26, 21, 0, 0, tzinfo=dt.timezone.utc)
        runs = ci_runners.runs_of("tests.yml", since, fetch, event="pull_request")
        self.assertEqual(len(runs), 207)
        self.assertEqual(len(asked), 3)
        self.assertTrue(all("/actions/workflows/tests.yml/runs?" in path for path in asked))
        self.assertTrue(all("created=>2026-12-26T21:00:00Z" in path and path.endswith("&event=pull_request")
                            for path in asked))

    def test_the_gate_count_end_to_end(self):
        branch = "agent/m/alpha/one-20261226T010203Z-aaaa"
        runs = [run(1, branch, "merged", "success"), run(2, branch, "old", "cancelled"),
                {**run(3, branch, "empty", "skipped")}, {**run(4, branch, "live", None), "status": "in_progress"}]
        jobs = {1: [job("cargo-test", 0, 1, 7, "success")], 2: [job("cargo-test", 0, 1, 4, "cancelled")]}

        def fetch(path):
            if "/actions/workflows/tests.yml/runs?" in path:
                return {"workflow_runs": runs}
            if "/jobs?" in path:
                return {"jobs": jobs[int(re.search(r"/runs/(\d+)/jobs", path).group(1))]}
            if "/pulls?head=owner:" in path:
                return [{"merged_at": "2026-12-27T02:30:00Z", "head": {"sha": "merged"}}]
            raise AssertionError(path)

        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(ci_runners.main(["gate", "--hours", "1"], fetch=fetch, now=NOW), 0)
        said = out.getvalue()
        # The skipped run and the one still at work are not runs that ended.
        self.assertIn("2 runs of the gate on pull requests in 1 h", said)
        rows = {line.split("  ")[0]: line.split() for line in said.splitlines()}
        self.assertEqual(rows[ci_runners.MERGED][-3:-1], ["1", "0.1"])
        self.assertEqual(rows[ci_runners.CANCELLED][-3:-1], ["1", "0.1"])

    def test_every_workflow_is_listed_past_the_first_page(self):
        asked = []

        def fetch(path):
            asked.append(path)
            page = int(re.search(r"[?&]page=(\d+)", path).group(1))
            return {"workflows": [{"path": f".github/workflows/w{page}-{at_}.yml"} for at_ in range(100 if page < 2 else 6)]}

        self.assertEqual(len(ci_runners.workflows(fetch)), 106)
        self.assertEqual(len(asked), 2)

    def test_a_run_github_forgot_holds_no_runner(self):
        fresh = {"id": 1, "created_at": "2026-12-27T02:50:00Z"}
        stale = {"id": 2, "created_at": "2026-12-25T02:50:00Z"}
        fetch = lambda path: {"workflow_runs": [fresh, stale] if "status=in_progress" in path else []}
        self.assertEqual(ci_runners.under_way(fetch, NOW), [fresh])


if __name__ == "__main__":
    unittest.main()
