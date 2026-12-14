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

A `--site-lane` job is the site's own check, `published-build`. With
`--site-gate true` it is waited for and held to a pass like any other job,
with one way out: a failure that `main` has too. The run names the commit of
`main` it was merged with (`--tested-main`), that commit has a run of its own,
and if the same job failed there the failure is not this pull request's and
is not held against it (`conclusion_on_main`). That is what lets the job bind
without stopping every pull request on a day `main` itself is red. With
`--site-gate false` (every push) the job is not read at all, as an
`--advisory` one is not.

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
    site_lane: Sequence[str] = (),
    site_gate: bool = True,
    on_main: Callable[[str], str] | None = None,
) -> tuple[str, list[str]]:
    """Judge one reading of the run's jobs.

    Returns `(state, lines)`: `FAILED` as soon as one job has a verdict that
    is not a pass, `PENDING` while any job the gate needs is unfinished or
    not yet listed, `PASSED` otherwise. `lines` says why, one job a line;
    when the gate passes they name each failure that was not held against
    the change, and are empty otherwise.

    `on_main(job)` is asked only about a `site_lane` job that failed here:
    what the same job concluded on the `main` this run was merged with
    (`ON_MAIN_FAILED`, `ON_MAIN_PENDING`, or anything else for "it did not
    fail there, as far as can be read").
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
    excused: list[str] = []
    # A site job the change is not held to is not read at all.
    unread = {*advisory, *(() if site_gate else site_lane)}
    held_site = [name for name in site_lane if site_gate and name not in advisory]
    # A job this one cannot do without is waited for by name, so a run that
    # has not listed it yet is never read as a run that does not have it.
    for name in (*rust_lane, *needs, *held_site):
        if name not in listed and name != own and name not in unread:
            pending.append(f"{name}: not started")
    for name in sorted(listed):
        if name == own or name in unread:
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
        elif conclusion == "failure" and name in held_site:
            there = on_main(name) if on_main is not None else ""
            if there == ON_MAIN_FAILED:
                excused.append(
                    f"{name}: failed here and on the main this was tested with, "
                    "so it is not held against this change")
            elif there == ON_MAIN_PENDING:
                pending.append(
                    f"{name}: failed here; waiting for the same job on the main "
                    "this was tested with")
            else:
                failed.append(
                    f"{name}: failure, and it did not fail on the main this was "
                    "tested with: it is this change's, or a flake (read it with "
                    "`python3 tools/civvis_collab.py why`, re-run the failed jobs "
                    "if it is one)")
        else:
            failed.append(f"{name}: {conclusion or 'no conclusion'}")
    if failed:
        return FAILED, failed + pending
    if pending:
        return PENDING, pending
    return PASSED, excused


#: What `on_main` answers for a job that failed on `main` too, and for one
#: whose run there has not finished. Anything else is "not known to have
#: failed there", and the failure here stands.
ON_MAIN_FAILED = "failure"
ON_MAIN_PENDING = "pending"


def api_json(url: str, token: str) -> dict:
    request = urllib.request.Request(
        url,
        headers={
            "Accept": "application/vnd.github+json",
            "Authorization": f"Bearer {token}",
            "User-Agent": "civvis-ci-gate",
            "X-GitHub-Api-Version": "2022-11-28",
        },
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.load(response)


def conclusion_on_main(
    job: str,
    *,
    api: str,
    repository: str,
    workflow: str,
    sha: str,
    token: str,
    fetch: Callable[[str, str], dict] = api_json,
) -> str:
    """What `job` concluded in `main`'s own run of this workflow at `sha`.

    ★ A FAILURE `main` HAS TOO IS NOT THE PULL REQUEST'S. A pull request is
    tested as its head merged into one commit of `main`, and every commit of
    `main` gets a run of this workflow when it is pushed. So "did this change
    break it" has an exact answer that needs no judgement: the same job, on
    the same `main`, without the change. If it failed there, the failure
    came with `main`; holding the change to it would stop every pull request
    for as long as `main` is red, which is what the README did on 2026-12-13.

    `ON_MAIN_FAILED` only for that: the newest push run of the workflow at
    that commit has the job, finished, concluded `failure`. `ON_MAIN_PENDING`
    while that job has not finished (the caller waits; the run began before
    this one did). Anything else answers the job's own conclusion, or `""`
    when there is no such run or job, no commit was named, or GitHub could
    not be read: none of those is evidence that `main` is at fault, so the
    failure here stands, and a re-run asks again.
    """
    if not sha:
        return ""
    try:
        runs = fetch(
            f"{api}/repos/{repository}/actions/runs"
            f"?head_sha={sha}&event=push&per_page=50", token).get("workflow_runs") or []
        mine = [run for run in runs if str(run.get("name") or "") == workflow]
        if not mine:
            return ""
        newest = max(mine, key=lambda run: (str(run.get("created_at") or ""), int(run.get("id") or 0)))
        jobs = fetch(
            f"{api}/repos/{repository}/actions/runs/{newest.get('id')}/jobs"
            "?filter=latest&per_page=100", token).get("jobs") or []
    except (urllib.error.URLError, TimeoutError, OSError, ValueError, AttributeError):
        return ""
    for found in jobs:
        if str(found.get("name") or "") != job:
            continue
        if str(found.get("status") or "").lower() != "completed":
            return ON_MAIN_PENDING
        return str(found.get("conclusion") or "").lower()
    # The run has not listed the job yet: it is as unfinished as one at work.
    if str(newest.get("status") or "").lower() != "completed":
        return ON_MAIN_PENDING
    return ""


def run_jobs(api: str, repository: str, run_id: str, token: str) -> list[dict]:
    """The latest execution of every job in the run.

    `filter=latest` is what makes "Re-run failed jobs" read correctly: a job
    that passed in an earlier attempt and was not run again is still listed,
    with the verdict it earned.
    """
    jobs: list[dict] = []
    page = 1
    while True:
        batch = api_json(
            f"{api}/repos/{repository}/actions/runs/{run_id}/jobs"
            f"?filter=latest&per_page=100&page={page}", token).get("jobs") or []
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
            for line in lines:
                say(f"not held against this change: {line}")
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
    parser.add_argument("--site-lane", action="append", default=[], metavar="JOB",
                        help="the site's own check: held to a pass when "
                             "`--site-gate` is true, unless it failed on the "
                             "tested main too; not read otherwise")
    parser.add_argument("--site-gate", choices=("true", "false"), default="true",
                        help="whether this change is held to the `--site-lane` jobs")
    parser.add_argument("--tested-main", default="", metavar="SHA",
                        help="the commit of main this run was merged with")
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

    # Asked once a job and only for one that failed here; an answer that is
    # a verdict is kept, "not finished yet" is asked again at the next poll.
    seen_on_main: dict[str, str] = {}

    def on_main(job: str) -> str:
        if seen_on_main.get(job, ON_MAIN_PENDING) == ON_MAIN_PENDING:
            seen_on_main[job] = conclusion_on_main(
                job, api=api, repository=env["GITHUB_REPOSITORY"],
                workflow=env.get("GITHUB_WORKFLOW") or "", sha=args.tested_main, token=token)
        return seen_on_main[job]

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
            site_lane=args.site_lane,
            site_gate=args.site_gate == "true",
            on_main=on_main,
        ),
        timeout_seconds=args.timeout_minutes * 60,
        poll_seconds=args.poll_seconds,
    )
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
