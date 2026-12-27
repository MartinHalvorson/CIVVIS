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
        --rust-lane rust-target-tests --unless-red-on-main control-mod

The jobs are discovered from the run, not listed: any job that is not this
one and not named `--advisory` has to conclude `success`. A `--rust-lane` job
has to be there, and may also conclude `skipped` when `--rust-gate` is
`false` (a change that cannot affect the Rust artifact starts none of them).
A `--pull-request-only` job may conclude `skipped` on a push, and on nothing
else: it is the job that decides for a pull request what a push never has
to ask, and the jobs it decides about are held to a pass there regardless.
`tools/test_ci_gate.py` holds the workflow to the names passed here.

A `--site-lane` job is the site's own check, `published-build`. On a pull
request without Rust its tests run in this job instead, which then reads what
they left (`--site-here`, `with_the_site_read`) as that job's verdict. With
`--site-gate true` it is waited for and held to a pass like any other job,
with one way out: a failure that `main` has too. The run names the commit of
`main` it was merged with (`--tested-main`), a run on `main` tested that commit,
and if the same job failed there the failure is not this pull request's and
is not held against it (`conclusion_on_main`). That is what lets the job bind
without stopping every pull request on a day `main` itself is red. With
`--site-gate false` (every push) the job is not read at all, as an
`--advisory` one is not.

The way out is as wide as what `main` fails and no wider (`beyond_main`).
The job is some thirty test scripts and the steps around them, and "the job
failed on `main` too" used to excuse all of it: on 2026-12-15 `main` failed
one script for 36 minutes (a README edited by hand), and in that time a
pull request that broke a different script merged, because its failure was
"main's too". `main` was then red for that one. So the two failures are
compared: a step that failed here and not there, or a test script that
failed here and not there (`beta/run_tests.py` leaves their names on the job
as an annotation), is the pull request's, and is held against it.

An `--unless-red-on-main` job is held the same way, `--site-gate` included, and
is always read from the run itself: `control-mod`, the tests of the mod that
players have on Steam. It names the tests that failed as the site's job does.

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
from pathlib import Path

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
    unless_red_on_main: Sequence[str] = (),
    on_main: Callable[[str], str] | None = None,
    beyond: Callable[[str, dict], Sequence[str] | None] | None = None,
) -> tuple[str, list[str]]:
    """Judge one reading of the run's jobs.

    Returns `(state, lines)`: `FAILED` as soon as one job has a verdict that
    is not a pass, `PENDING` while any job the gate needs is unfinished or
    not yet listed, `PASSED` otherwise. `lines` says why, one job a line;
    when the gate passes they name each failure that was not held against
    the change, and are empty otherwise.

    `on_main(job)` is asked only about a `site_lane` or an
    `unless_red_on_main` job that failed here:
    what the same job concluded on the `main` this run was merged with
    (`ON_MAIN_FAILED`, `ON_MAIN_PENDING`, or anything else for "it did not
    fail there, as far as can be read").

    `beyond(name, job)` is asked only when it failed there too: what failed
    in this run's `job` that did not fail in `main`'s. Anything it names is
    held against the change; an empty answer, or `None` for "the two cannot
    be compared", leaves the failure `main`'s.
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
    # A job held only against `main` is not read at all where nothing is held.
    against_main = (*site_lane, *unless_red_on_main)
    unread = {*advisory, *(() if site_gate else against_main)}
    held_against_main = [name for name in against_main if name not in unread]
    # A job this one cannot do without is waited for by name, so a run that
    # has not listed it yet is never read as a run that does not have it.
    for name in (*rust_lane, *needs, *held_against_main):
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
        elif conclusion == "failure" and name in held_against_main:
            there = on_main(name) if on_main is not None else ""
            more = beyond(name, job) if there == ON_MAIN_FAILED and beyond is not None else None
            if there == ON_MAIN_FAILED and more:
                failed.append(
                    f"{name}: it failed on the main this was tested with too, but not "
                    f"only as it failed there: {', '.join(more)} failed here and did not "
                    "fail there. That is this change's, or a flake (read it with "
                    "`python3 tools/civvis_collab.py why`, re-run the failed jobs "
                    "if it is one)")
            elif there == ON_MAIN_FAILED:
                excused.append(
                    f"{name}: failed here and on the main this was tested with, "
                    "so it is not held against this change"
                    + ("" if more is not None or beyond is None else
                       " (what failed in each could not be compared)"))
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


# Successful reads of the pages of one workflow run, local to one wait.
JobPages = dict[str, tuple[str, dict]]


class Allowance:
    """What is left of the requests GitHub lets this repository make in an hour.

    Every workflow of the repository spends the same 1,000. In the five hours
    from 03:00 UTC on 2026-12-27 the runners were full, some thirty gates an
    hour waited five minutes each, asking every twenty seconds, and the
    requests ran out before every hour did. Of 160 gates 55 were refused from
    then on, and a pull request whose jobs had all passed was held until the
    hour turned: five minutes on the average, eighteen at worst.

    So a gate asks less often the less there is left, to share it with nine
    others until it is renewed. GitHub says both numbers with every answer, a
    refusal included. In a simulation of such hours that brings the mean delay
    from 156 seconds to 22; in a quiet hour it adds four.
    """

    SHARED_BY = 10
    SLOWEST_SECONDS = 60.0

    def __init__(self) -> None:
        self.left: int | None = None
        self.renewed_at = 0.0

    def hear(self, headers: object) -> None:
        """Read the two numbers from an answer; one without them changes nothing."""
        try:
            left, renewed_at = int(headers["X-RateLimit-Remaining"]), float(headers["X-RateLimit-Reset"])
        except (KeyError, TypeError, ValueError):
            return
        self.left, self.renewed_at = left, renewed_at

    def pause(self, poll_seconds: float, now: float) -> float:
        """Seconds until the next question: `poll_seconds`, or more when little is left."""
        until = self.renewed_at - now
        if self.left is None or until <= 0:
            return poll_seconds
        share = self.SHARED_BY * until / max(self.left, 1)
        # A moment after it is renewed there is no reason left to wait.
        return max(poll_seconds, min(share, self.SLOWEST_SECONDS, until + 2.0))


#: One for the process: every request it makes is paid from the same thousand.
ALLOWANCE = Allowance()


def api_json(url: str, token: str, *, cache: JobPages | None = None) -> dict:
    request = urllib.request.Request(
        url,
        headers={
            "Accept": "application/vnd.github+json",
            "Authorization": f"Bearer {token}",
            "User-Agent": "civvis-ci-gate",
            "X-GitHub-Api-Version": "2022-11-28",
        },
    )
    # A queue can be unchanged for minutes. Revalidate it on every poll.
    # GitHub's authenticated 304 replies spend no primary rate allowance.
    previous = cache.get(url) if cache is not None else None
    if previous is not None:
        request.add_header("If-None-Match", previous[0])
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            answer = json.load(response)
            ALLOWANCE.hear(response.headers)
            if cache is not None:
                if tag := response.headers.get("ETag"):
                    cache[url] = tag, answer
                else:
                    cache.pop(url, None)
            return answer
    except urllib.error.HTTPError as error:
        ALLOWANCE.hear(error.headers)
        if error.code != 304 or previous is None:
            raise
        error.close()
        return previous[1]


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
    """What `job` concluded in the run of this workflow that tested `sha` on
    `main`: `job_on_main`, without the job."""
    return job_on_main(job, api=api, repository=repository, workflow=workflow, sha=sha, token=token, fetch=fetch)[0]


def job_on_main(
    job: str,
    *,
    api: str,
    repository: str,
    workflow: str,
    sha: str,
    token: str,
    fetch: Callable[[str, str], dict] = api_json,
) -> tuple[str, dict]:
    """What `job` concluded in the run of this workflow that tested `sha` on
    `main`, and the job as GitHub lists it there (empty when it is not known).

    ★ A FAILURE `main` HAS TOO IS NOT THE PULL REQUEST'S. A pull request is
    tested as its head merged into one commit of `main`, and `main` is tested
    without it. So "did this change break it" has an answer that needs no
    judgement: the same job, on `main`, without the change. If it failed
    there, the failure came with `main`; holding the change to it would stop
    every pull request for as long as `main` is red, which is what the README
    did on 2026-12-13.

    ★ THE RUN THAT TESTED A COMMIT MAY BE A LATER COMMIT'S. `main` runs its
    gate once at a time, on the newest commit (`concurrency` in `tests.yml`),
    so the run of a commit that was merged while another ran is cancelled
    without having started a job. The next run that was not is the one that
    had this commit in it (`run_after`).

    `ON_MAIN_FAILED` only for that: that run has the job, finished, concluded
    `failure`. `ON_MAIN_PENDING` while that job has not finished (the caller
    waits). Anything else answers the job's own conclusion, or `""`
    when there is no such run or job, no commit was named, or GitHub could
    not be read: none of those is evidence that `main` is at fault, so the
    failure here stands, and a re-run asks again.
    """
    if not sha:
        return "", {}
    try:
        runs = fetch(
            f"{api}/repos/{repository}/actions/runs"
            f"?head_sha={sha}&event=push&per_page=50", token).get("workflow_runs") or []
        mine = [run for run in runs if str(run.get("name") or "") == workflow]
        if not mine:
            return "", {}
        newest = max(mine, key=pushed)
        if replaced(newest):
            newest = run_after(newest, api=api, repository=repository, token=token, fetch=fetch)
            if not newest:
                return "", {}
        jobs = fetch(
            f"{api}/repos/{repository}/actions/runs/{newest.get('id')}/jobs"
            "?filter=latest&per_page=100", token).get("jobs") or []
    except (urllib.error.URLError, TimeoutError, OSError, ValueError, AttributeError):
        return "", {}
    for found in jobs:
        if str(found.get("name") or "") != job:
            continue
        if str(found.get("status") or "").lower() != "completed":
            return ON_MAIN_PENDING, {}
        return str(found.get("conclusion") or "").lower(), found
    # The run has not listed the job yet: it is as unfinished as one at work.
    if str(newest.get("status") or "").lower() != "completed":
        return ON_MAIN_PENDING, {}
    return "", {}


def pushed(run: dict) -> tuple[str, int]:
    """Where a run stands among `main`'s, by when it was made."""
    return str(run.get("created_at") or ""), int(run.get("id") or 0)


def replaced(run: dict) -> bool:
    """Whether a run ended without a verdict: a later commit's took its place
    while it waited, or somebody stopped it."""
    return str(run.get("conclusion") or "").lower() == "cancelled"


def run_after(run: dict, *, api: str, repository: str, token: str, fetch: Callable[[str, str], dict]) -> dict:
    """The first run on `main` made after `run` that was not replaced in its
    turn, finished or not; empty when there is none.

    Any later run had the commit in it. The first is the nearest to it, and
    is the one found unless a hundred merges have been made since: GitHub
    lists the newest first, and that many at most.
    """
    listed = fetch(
        f"{api}/repos/{repository}/actions/workflows/{run.get('workflow_id')}/runs"
        f"?branch=main&event=push&per_page=100&created=%3E%3D{run.get('created_at')}", token).get("workflow_runs") or []
    return min((other for other in listed if pushed(other) > pushed(run) and not replaced(other)),
               key=pushed, default={})


#: The title of the annotation `beta/run_tests.py` leaves on a job whose
#: site tests failed. Its message is the scripts that failed, a space
#: between them. `tools/test_ci_gate.py` holds the two files to one spelling.
SITE_TESTS_FAILED = "site tests failed"
#: The same for the tests of the Steam mod, which `control-mod` runs itself.
MOD_TESTS_FAILED = "mod tests failed"


#: The step that runs the site's tests, under one name in both jobs that have
#: it, so that a failure here can be set beside one on `main`.
SITE_STEP = "The publish pipeline's own tests"


def with_the_site_read(jobs: Iterable[dict], site_lane: Sequence[str], here: str) -> list[dict]:
    """`jobs`, with what the site's tests said wherever they ran.

    On a pull request without Rust they run in this job, which would otherwise
    hold a runner to wait for them, and the site's job stands down. `here` is
    then the file they left (`beta/run_tests.py --said`), and it is read as the
    site job's verdict, so that everything said of that job holds: a failure
    `main` has too is not the change's. No file, or one that cannot be read, is
    a run that ended before its verdict, which is a failure.

    With no `here` the site's job must have run them. One that passed because
    it stood down, in a run where this job did not take them on, has checked
    nothing, and is not a pass.
    """
    if here:
        try:
            scripts = json.loads(Path(here).read_text(encoding="utf-8"))["failed"]
        except (OSError, ValueError, KeyError, TypeError):
            scripts = None
        said = "success" if scripts == [] else "failure"
        return [*(job for job in jobs if job.get("name") not in site_lane),
                *({"name": name, "status": "completed", "conclusion": said, "scripts": scripts,
                   "steps": [{"name": SITE_STEP, "conclusion": said}]} for name in site_lane)]
    return [{**job, "conclusion": "it stood down, and no job ran the site's tests"}
            if job.get("name") in site_lane and str(job.get("conclusion") or "").lower() == "success"
            and any(step.get("name") == SITE_STEP and step.get("conclusion") == "skipped" for step in job.get("steps") or [])
            else job for job in jobs]


def failed_steps(job: dict) -> set[str]:
    """The steps of `job` that failed, by name."""
    return {str(step.get("name") or "") for step in job.get("steps") or []
            if isinstance(step, dict) and str(step.get("conclusion") or "").lower() == "failure"}


def failed_site_tests(job: dict, token: str, fetch: Callable[[str, str], object] = api_json) -> set[str] | None:
    """The site or mod tests that failed in `job`, or None when the job does
    not say: it failed at some other step, or its `beta/run_tests.py` is
    from before the scripts were named, or GitHub will not show its
    annotations to this token. A read that fails some other way (the API is
    briefly down) is raised, for `wait` to ask again."""
    if job.get("scripts"):
        return set(job["scripts"])
    url = str(job.get("check_run_url") or "")
    if not url:
        return None
    try:
        notes = fetch(f"{url}/annotations?per_page=100", token)
    except urllib.error.HTTPError as error:
        if 400 <= error.code < 500 and error.code != 429:
            return None
        raise
    names: set[str] = set()
    for note in notes if isinstance(notes, list) else []:
        if isinstance(note, dict) and str(note.get("title") or "") in (SITE_TESTS_FAILED, MOD_TESTS_FAILED):
            names.update(str(note.get("message") or "").split())
    return names or None


def beyond_main(
    here: dict, there: dict, token: str, fetch: Callable[[str, str], object] = api_json,
) -> list[str] | None:
    """What failed in the job `here` that did not fail in the same job on
    `main` (`there`): empty when there is nothing, None when the two cannot
    be compared.

    ★ A FAILURE `main` HAS IS AN EXCUSE FOR THAT FAILURE, NOT FOR THE JOB.
    Steps first, by name, which the list of jobs already carries: a step
    that failed here and not there. Then, inside the step that runs the
    site's tests, the scripts each run named. Both runs named theirs: a
    script that failed here and not there. Only this one did (the step that
    failed there was another one's, and the step names agree): nothing
    more to compare. Only `main`'s did not (its run is older than the
    naming, for a day after this merged): they cannot be compared, and the
    failure is left `main`'s, as all of them were before.
    """
    mine, theirs = failed_steps(here), failed_steps(there)
    if mine - theirs:
        return [f'the step "{name}"' for name in sorted(mine - theirs)]
    scripts = failed_site_tests(here, token, fetch)
    if scripts is None:
        return [] if mine else None
    on_main = failed_site_tests(there, token, fetch)
    if on_main is None:
        return None
    return sorted(scripts - on_main)


def run_jobs(
    api: str, repository: str, run_id: str, token: str, *, pages: JobPages | None = None,
) -> list[dict]:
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
            f"?filter=latest&per_page=100&page={page}", token, cache=pages).get("jobs") or []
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
    pause: Callable[[float], float] = lambda poll_seconds: ALLOWANCE.pause(poll_seconds, time.time()),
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
        sleep(pause(poll_seconds))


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
                        help="whether this change is held to the `--site-lane` "
                             "and `--unless-red-on-main` jobs")
    parser.add_argument("--unless-red-on-main", action="append", default=[], metavar="JOB",
                        help="another job held like `--site-lane`, always read "
                             "from the run itself")
    parser.add_argument("--site-here", default="", metavar="FILE",
                        help="what the site's tests said when this job ran them "
                             "itself, in place of the `--site-lane` job")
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
    seen_on_main: dict[str, tuple[str, dict]] = {}

    def on_main(job: str) -> str:
        if seen_on_main.get(job, (ON_MAIN_PENDING, {}))[0] == ON_MAIN_PENDING:
            seen_on_main[job] = job_on_main(
                job, api=api, repository=env["GITHUB_REPOSITORY"],
                workflow=env.get("GITHUB_WORKFLOW") or "", sha=args.tested_main, token=token)
        return seen_on_main[job][0]

    def beyond(name: str, here: dict) -> list[str] | None:
        return beyond_main(here, seen_on_main.get(name, ("", {}))[1], token)

    pages: JobPages = {}
    passed = wait(
        lambda: with_the_site_read(
            run_jobs(api, env["GITHUB_REPOSITORY"], env["GITHUB_RUN_ID"], token, pages=pages),
            args.site_lane if args.site_gate == "true" else (), args.site_here),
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
            unless_red_on_main=args.unless_red_on_main,
            on_main=on_main,
            beyond=beyond,
        ),
        timeout_seconds=args.timeout_minutes * 60,
        poll_seconds=args.poll_seconds,
    )
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
