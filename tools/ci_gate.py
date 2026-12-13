#!/usr/bin/env python3
"""Fold the verdict of every other job in a workflow run into this job's.

`cargo-test` is the check `main`'s branch protection and `ship` both wait on,
by that name. It used to be one job that compiled the crate three times, one
compile after another. The compiles now run side by side as separate jobs,
and this is the last step of `cargo-test`: it reads the other jobs of the
same run and fails unless each one passed, so the one required name still
carries the whole gate.

It is a step in a job that starts with the run, not a job that `needs:` the
others. A job that waits on `needs:` has no check run until they finish, so
for the length of a re-run GitHub and `ship` would both be reading the
previous attempt's verdict under the required name, and under `if: always()`
a cancelled run would report a failure instead of a cancellation that `ship`
knows how to retry.

    python3 tools/ci_gate.py --rust-gate true \
        --rust-lane rust-target-tests --advisory published-build

The jobs are discovered from the run, not listed: any job that is not this
one and not named `--advisory` has to conclude `success`. A `--rust-lane` job
has to be there, and may also conclude `skipped` when `--rust-gate` is
`false` (a change that cannot affect the Rust artifact starts none of them).
A `--pull-request-only` job may conclude `skipped` on a push, and on nothing
else: it is the job that decides for a pull request what a push never has
to ask, and the jobs it decides about are held to a pass there regardless.
`tools/test_ci_gate.py` holds the workflow to the names passed here.

`speed.yml` uses the same step for the same reason: `paired-cost` builds the
candidate while `paired-cost-baseline` builds the base commit, and it reads
that job's verdict (`--needs`) before it downloads the binary.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
import urllib.error
import urllib.request
from collections.abc import Callable, Iterable, Sequence

PASSED = "passed"
PENDING = "pending"
FAILED = "failed"


def verdict(
    jobs: Iterable[dict],
    *,
    own: str,
    rust_lane: Sequence[str] = (),
    advisory: Sequence[str] = (),
    rust_gate: bool = True,
    needs: Sequence[str] = (),
    pull_request_only: Sequence[str] = (),
    push: bool = False,
) -> tuple[str, list[str]]:
    """Judge one reading of the run's jobs.

    Returns `(state, lines)`: `FAILED` as soon as one job has a verdict that
    is not a pass, `PENDING` while any job the gate needs is unfinished or
    not yet listed, `PASSED` otherwise. `lines` says why, one job a line.
    """
    listed: dict[str, dict] = {}
    for job in jobs:
        listed[str(job.get("name") or "")] = job
    if own not in listed:
        # The job names here are job ids only while no job sets `name:`. If
        # this job cannot find itself, no other name can be trusted either.
        return FAILED, [
            f"this job ({own}) is not among the run's jobs: {sorted(listed)}"
        ]

    failed: list[str] = []
    pending: list[str] = []
    # A job this one cannot do without is waited for by name, so a run that
    # has not listed it yet is never read as a run that does not have it.
    for name in (*rust_lane, *needs):
        if name not in listed and name != own and name not in advisory:
            pending.append(f"{name}: not started")
    for name in sorted(listed):
        if name == own or name in advisory:
            continue
        job = listed[name]
        status = str(job.get("status") or "").lower()
        conclusion = str(job.get("conclusion") or "").lower()
        if status != "completed":
            pending.append(f"{name}: {status or 'unknown'}")
        elif conclusion == "success":
            continue
        elif conclusion == "skipped" and name in rust_lane and not rust_gate:
            continue
        elif conclusion == "skipped" and name in pull_request_only and push:
            continue
        else:
            failed.append(f"{name}: {conclusion or 'no conclusion'}")
    if failed:
        return FAILED, failed + pending
    if pending:
        return PENDING, pending
    return PASSED, []


def run_jobs(api: str, repository: str, run_id: str, token: str) -> list[dict]:
    """The latest execution of every job in the run.

    `filter=latest` is what makes "Re-run failed jobs" read correctly: a job
    that passed in an earlier attempt and was not run again is still listed,
    with the verdict it earned.
    """
    jobs: list[dict] = []
    page = 1
    while True:
        request = urllib.request.Request(
            f"{api}/repos/{repository}/actions/runs/{run_id}/jobs"
            f"?filter=latest&per_page=100&page={page}",
            headers={
                "Accept": "application/vnd.github+json",
                "Authorization": f"Bearer {token}",
                "User-Agent": "civvis-ci-gate",
                "X-GitHub-Api-Version": "2022-11-28",
            },
        )
        with urllib.request.urlopen(request, timeout=30) as response:
            batch = json.load(response).get("jobs") or []
        jobs.extend(batch)
        if len(batch) < 100:
            return jobs
        page += 1


def wait(
    read: Callable[[], list[dict]],
    judge: Callable[[list[dict]], tuple[str, list[str]]],
    *,
    timeout_seconds: float,
    poll_seconds: float,
    sleep: Callable[[float], None] = time.sleep,
    clock: Callable[[], float] = time.monotonic,
    say: Callable[[str], None] = print,
) -> bool:
    """Poll until the run's other jobs pass, one fails, or time runs out.

    A read that fails (the API is briefly unreachable or rate-limited) is
    retried, never taken as a verdict in either direction.
    """
    deadline = clock() + timeout_seconds
    last = ""
    while True:
        try:
            state, lines = judge(read())
        except (urllib.error.URLError, TimeoutError, OSError, ValueError) as error:
            state, lines = PENDING, [f"could not read the run's jobs: {error}"]
        if state == PASSED:
            say("every other job of this gate passed")
            return True
        report = "; ".join(lines)
        if state == FAILED:
            say(f"the gate does not pass: {report}")
            return False
        if report != last:
            say(f"waiting on: {report}")
            last = report
        if clock() >= deadline:
            say(f"timed out waiting on: {report}")
            return False
        sleep(poll_seconds)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--rust-gate", choices=("true", "false"), default="true",
                        help="whether this change needs the Rust suite "
                             "(only `--rust-lane` jobs read it)")
    parser.add_argument("--rust-lane", action="append", default=[], metavar="JOB",
                        help="a job that runs only when the Rust suite is needed")
    parser.add_argument("--advisory", action="append", default=[], metavar="JOB",
                        help="a job of the same workflow that does not gate a merge")
    parser.add_argument("--needs", action="append", default=[], metavar="JOB",
                        help="a job that must be listed and pass, whatever "
                             "the change is")
    parser.add_argument("--pull-request-only", action="append", default=[], metavar="JOB",
                        help="a job that a push does not start: skipped there "
                             "is not a failure, and anywhere else it is")
    parser.add_argument("--timeout-minutes", type=float, default=40.0)
    parser.add_argument("--poll-seconds", type=float, default=20.0)
    args = parser.parse_args(argv)

    env = os.environ
    token = env.get("GH_TOKEN") or env.get("GITHUB_TOKEN") or ""
    missing = [name for name in ("GITHUB_REPOSITORY", "GITHUB_RUN_ID", "GITHUB_JOB")
               if not env.get(name)]
    if missing or not token:
        print("not inside a workflow run: missing "
              + ", ".join(missing + ([] if token else ["GH_TOKEN"])), file=sys.stderr)
        return 2
    api = env.get("GITHUB_API_URL") or "https://api.github.com"

    passed = wait(
        lambda: run_jobs(api, env["GITHUB_REPOSITORY"], env["GITHUB_RUN_ID"], token),
        lambda jobs: verdict(
            jobs,
            own=env["GITHUB_JOB"],
            rust_lane=args.rust_lane,
            advisory=args.advisory,
            rust_gate=args.rust_gate == "true",
            needs=args.needs,
            pull_request_only=args.pull_request_only,
            # Only the one event by its own name: anything else, or a run
            # that does not say, is held to the stricter reading.
            push=env.get("GITHUB_EVENT_NAME") == "push",
        ),
        timeout_seconds=args.timeout_minutes * 60,
        poll_seconds=args.poll_seconds,
    )
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
