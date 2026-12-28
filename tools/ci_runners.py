#!/usr/bin/env python3
"""Who has GitHub's runners, and what became of the gate's runs.

The account runs forty jobs at a time (`ALL_RUNNERS` in
`tools/hosted_games.py`). When all are taken, every job of every push waits
for one: on 2026-12-26 a run of the gate took a median 12.9 minutes from push
to verdict, and its slowest job spent nine of them waiting. Each time somebody
asked where the runners had gone it was counted again by hand, with a script
that was thrown away. This is that count.

    python3 tools/ci_runners.py now              # who holds a runner, who waits, how long
    python3 tools/ci_runners.py jobs --hours 2   # runner time by workflow and job
    python3 tools/ci_runners.py gate --hours 6   # what became of each run of the gate

`now` asks for the runs under way and their jobs. `jobs` and `gate` ask for
every run begun in the hours named, one request a run: six hours of a busy
day is some hundreds of the 5,000 requests an hour `gh` may make, and `jobs`
over every workflow is the dearer of the two.

`gate` says of each run on a pull request what became of it: it was on the
commit that merged, a newer push cancelled it, it ended red, or it ended green
on a commit that did not merge. Then the same by session (the third part of a
task branch's name), and for the red runs which step failed.

It reads and writes nothing but its report, and nothing calls it but a
person: it is a count, not a check.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import re
import subprocess
import sys
from collections import Counter, defaultdict
from collections.abc import Callable, Iterable, Sequence
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent.parent

#: The gate, by its file in `.github/workflows/`, the job whose name `main`
#: requires, and the step of it that waits for the others: that step is red
#: whenever another job is, so it is no cause of its own.
#: `tools/test_ci_runners.py` holds these to the workflow.
GATE = "tests.yml"
VERDICT_JOB = "cargo-test"
VERDICT_STEP = "Every other job of this gate passed"

#: What became of a run of the gate, in the order the report prints them.
MERGED = "on the commit that merged"
CANCELLED = "cancelled by a newer push"
RED = "red, on a commit that did not merge"
GREEN = "green, on a commit that did not merge"
FATES = (MERGED, CANCELLED, RED, GREEN)

#: A run listed as under way that began longer ago than this is one GitHub
#: forgot, not one that holds a runner.
STALE_HOURS = 6

Fetch = Callable[[str], Any]


def gh_api(path: str) -> Any:
    """One request through `gh`, which fills `{owner}` and `{repo}` in."""
    done = subprocess.run(["gh", "api", path], capture_output=True, text=True, cwd=ROOT)
    if done.returncode != 0:
        raise SystemExit(f"gh api {path}: {done.stderr.strip() or 'failed'}")
    return json.loads(done.stdout)


def when(text: str) -> dt.datetime:
    return dt.datetime.fromisoformat(text.replace("Z", "+00:00"))


def got_a_runner(job: dict) -> bool:
    """Whether a job was ever given a runner.

    ★ NOT BY ITS TIMES. GitHub writes a waiting job as started the second it
    was asked for, and one cancelled while it waited as finished when it was
    cancelled: by its times it held a runner all the while it waited for one.
    The count this tool replaces read the times, and so said that runs
    cancelled by a newer push took 29.2 of the gate's 106.8 runner-hours in
    six hours of 2026-12-26; they took 11.5 of 89.1. What tells the two apart
    is the runner's number, which a job that never had one lacks.
    """
    return bool(job.get("runner_id"))


def held(job: dict, now: dt.datetime) -> float:
    """Seconds a job has held a runner. A job that was never given one, or
    that was skipped, held none."""
    if not got_a_runner(job) or not job.get("started_at") or job.get("conclusion") == "skipped":
        return 0.0
    end = when(job["completed_at"]) if job.get("completed_at") else now
    return max(0.0, (end - when(job["started_at"])).total_seconds())


def waited(job: dict, now: dt.datetime) -> float:
    """Seconds between a job's being asked for and its runner: until now for
    one that still waits, and until it was cancelled for one that never got
    one."""
    if job.get("conclusion") == "skipped" or not job.get("created_at"):
        return 0.0
    if got_a_runner(job):
        end = when(job["started_at"])
    else:
        end = when(job["completed_at"]) if job.get("completed_at") else now
    return max(0.0, (end - when(job["created_at"])).total_seconds())


def job_name(job: dict) -> str:
    """A job's name without the number of its place in a matrix."""
    return re.sub(r" \([^)]*\)$", "", str(job.get("name") or "?"))


def session(branch: str) -> str:
    """The session a task branch belongs to: `agent/<machine>/<session>/<task>`."""
    parts = (branch or "").split("/")
    return parts[2] if len(parts) >= 4 and parts[0] == "agent" else (branch or "?")


def fate(run: dict, merged_heads: Iterable[str]) -> str:
    """What became of a finished run of the gate on a pull request."""
    if run.get("head_sha") in set(merged_heads):
        return MERGED
    return {"cancelled": CANCELLED, "failure": RED, "success": GREEN}.get(
        run.get("conclusion") or "", str(run.get("conclusion") or "unfinished"))


def failed_steps(jobs: Iterable[dict]) -> list[tuple[str, str]]:
    """(job, step) for every step that failed, without the verdict's own."""
    found = []
    for job in jobs:
        for step in job.get("steps") or []:
            if step.get("conclusion") != "failure":
                continue
            if job_name(job) == VERDICT_JOB and str(step.get("name", "")).startswith(VERDICT_STEP):
                continue
            found.append((job_name(job), str(step.get("name") or "?")))
    return found


def middle(values: Sequence[float]) -> float:
    ordered = sorted(values)
    return ordered[len(ordered) // 2] if ordered else 0.0


def runs_of(workflow: str, since: dt.datetime, fetch: Fetch, event: str = "") -> list[dict]:
    """Every run a workflow began since then. GitHub lists a thousand runs of
    the repository and no more, however far back the date goes, so the runs
    are asked for a workflow at a time."""
    stamp = since.strftime("%Y-%m-%dT%H:%M:%SZ")
    found: list[dict] = []
    for page in range(1, 31):
        query = f"repos/{{owner}}/{{repo}}/actions/workflows/{workflow}/runs?per_page=100&page={page}&created=>{stamp}"
        got = fetch(query + (f"&event={event}" if event else "")).get("workflow_runs", [])
        found += got
        if len(got) < 100:
            break
    return found


def workflows(fetch: Fetch) -> list[dict]:
    """Every workflow of the repository: there are more than one page of them."""
    found: list[dict] = []
    for page in range(1, 11):
        got = fetch(f"repos/{{owner}}/{{repo}}/actions/workflows?per_page=100&page={page}").get("workflows", [])
        found += got
        if len(got) < 100:
            break
    return found


def jobs_of(run: dict, fetch: Fetch) -> list[dict]:
    return fetch(f"repos/{{owner}}/{{repo}}/actions/runs/{run['id']}/jobs?per_page=100").get("jobs", [])


def each(items: Sequence[Any], ask: Callable[[Any], Any]) -> list[Any]:
    """`ask` of every item, eight at a time, in the items' order."""
    with ThreadPoolExecutor(8) as pool:
        return list(pool.map(ask, items))


def table(rows: Sequence[Sequence[Any]], head: Sequence[str]) -> str:
    cells = [[str(cell) for cell in row] for row in [head, *rows]]
    widths = [max(len(row[at]) for row in cells) for at in range(len(head))]
    return "\n".join(
        "  ".join(cell.ljust(width) if at == 0 else cell.rjust(width)
                  for at, (cell, width) in enumerate(zip(row, widths))).rstrip()
        for row in cells)


def hours(seconds: float) -> str:
    return f"{seconds / 3600:.1f}"


def now_report(jobs: Sequence[dict], now: dt.datetime, all_runners: int) -> str:
    """Who holds a runner at this moment, and who waits for one."""
    holding = [job for job in jobs if job.get("status") == "in_progress"]
    waiting = [job for job in jobs if job.get("status") == "queued"]
    waits = [waited(job, now) for job in waiting]
    lines = [f"{len(holding)} jobs hold a runner (the account runs {all_runners} at a time), "
             f"{len(waiting)} wait for one"
             + (f": a median {middle(waits):.0f} s so far, {max(waits):.0f} s the longest" if waits else "")]
    names = Counter(job_name(job) for job in holding)
    asked = defaultdict(list)
    for job in waiting:
        asked[job_name(job)].append(waited(job, now))
    rows = [(name, names.get(name, 0), len(asked.get(name, ())),
             f"{middle(asked[name]):.0f}" if asked.get(name) else "-")
            for name in sorted({*names, *asked}, key=lambda name: (-names.get(name, 0), -len(asked.get(name, ())), name))]
    if rows:
        lines += ["", table(rows, ("job", "hold", "wait", "waited s"))]
    return "\n".join(lines)


def jobs_report(per_workflow: dict[str, Sequence[dict]], now: dt.datetime, span_hours: float) -> str:
    """Runner time by workflow and job over the hours asked for."""
    by: dict[tuple[str, str], list[dict]] = defaultdict(list)
    for workflow, jobs in per_workflow.items():
        for job in jobs:
            if got_a_runner(job) and job.get("conclusion") != "skipped":
                by[(workflow, job_name(job))].append(job)
    total = sum(held(job, now) for jobs in by.values() for job in jobs)
    rows = []
    for (workflow, name), jobs in sorted(by.items(), key=lambda item: -sum(held(job, now) for job in item[1])):
        took = [held(job, now) for job in jobs]
        lost = sum(held(job, now) for job in jobs if job.get("conclusion") == "cancelled")
        rows.append((f"{workflow} / {name}", len(jobs), hours(sum(took)),
                     f"{100 * sum(took) / total:.1f}%" if total else "-", f"{middle(took):.0f}",
                     f"{middle([waited(job, now) for job in jobs]):.0f}", hours(lost)))
    head = (f"{hours(total)} runner-hours in {span_hours:g} h: {total / 3600 / span_hours:.1f} runners all the time"
            if span_hours else f"{hours(total)} runner-hours")
    return "\n".join([head, "", table(rows, ("workflow / job", "jobs", "runner-h", "share", "held s",
                                              "waited s", "cancelled runner-h"))])


def gate_report(runs: Sequence[dict], jobs: Sequence[Sequence[dict]], merged_heads: Iterable[str],
                now: dt.datetime, span_hours: float) -> str:
    """What became of the gate's runs on pull requests: `runs` and the jobs of
    each, in the same order."""
    merged = set(merged_heads)
    took = [sum(held(job, now) for job in of) for of in jobs]
    total = sum(took)
    share = lambda seconds: f"{100 * seconds / total:.1f}%" if total else "-"
    lines = [f"{len(runs)} runs of the gate on pull requests in {span_hours:g} h, {hours(total)} runner-hours"
             + (f": {total / 3600 / span_hours:.1f} runners all the time" if span_hours else "")]

    fates = [fate(run, merged) for run in runs]
    rows = []
    for kind in [*FATES, *sorted(set(fates) - set(FATES))]:
        mine = [seconds for seconds, what in zip(took, fates) if what == kind]
        if mine or kind in FATES:
            rows.append((kind, len(mine), hours(sum(mine)), share(sum(mine))))
    lines += ["", table(rows, ("what became of the run", "runs", "runner-h", "share"))]

    verdicts, slowest = [], []
    for run, of in zip(runs, jobs):
        last = next((job for job in of if job_name(job) == VERDICT_JOB and job.get("completed_at")), None)
        if run.get("conclusion") in ("success", "failure") and last and run.get("run_started_at"):
            verdicts.append((when(last["completed_at"]) - when(run["run_started_at"])).total_seconds())
            slowest.append(max((waited(job, now) for job in of), default=0.0))
    if verdicts:
        lines += ["", f"push to verdict, {len(verdicts)} runs that reached one: a median {middle(verdicts) / 60:.1f} min; "
                      f"the job that waited longest for a runner waited a median {middle(slowest) / 60:.1f} min"]

    by: dict[str, list[tuple[float, str]]] = defaultdict(list)
    for run, seconds, what in zip(runs, took, fates):
        by[session(run.get("head_branch") or "")].append((seconds, what))
    rows = [(name, len(mine), hours(sum(seconds for seconds, _ in mine)), share(sum(seconds for seconds, _ in mine)),
             sum(1 for _, what in mine if what == CANCELLED),
             hours(sum(seconds for seconds, what in mine if what == CANCELLED)),
             sum(1 for _, what in mine if what == RED))
            for name, mine in sorted(by.items(), key=lambda item: -sum(seconds for seconds, _ in item[1]))]
    lines += ["", table(rows[:15], ("session", "runs", "runner-h", "share", "cancelled", "cancelled runner-h", "red"))]

    steps: Counter[tuple[str, str]] = Counter()
    red = 0
    for of, what in zip(jobs, fates):
        if what == RED:
            red += 1
            steps.update(set(failed_steps(of)))
    if steps:
        rows = [(f"{job} / {step}", count) for (job, step), count in steps.most_common(12)]
        lines += ["", table(rows, (f"step that failed, of {red} red runs", "runs"))]
    return "\n".join(lines)


def merged_head(branch: str, owner: str, fetch: Fetch) -> str:
    """The commit a branch's pull request merged at, or '' when it has not."""
    pulls = fetch(f"repos/{{owner}}/{{repo}}/pulls?head={owner}:{branch}&state=all&per_page=5")
    return next((pull["head"]["sha"] for pull in pulls if pull.get("merged_at")), "")


def under_way(fetch: Fetch, now: dt.datetime) -> list[dict]:
    runs = []
    for status in ("in_progress", "queued"):
        runs += fetch(f"repos/{{owner}}/{{repo}}/actions/runs?status={status}&per_page=100").get("workflow_runs", [])
    fresh = now - dt.timedelta(hours=STALE_HOURS)
    return [run for run in runs if when(run["created_at"]) > fresh]


def main(argv: Sequence[str] | None = None, fetch: Fetch = gh_api, now: dt.datetime | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0],
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("now", help="who holds a runner and who waits")
    for name, default, text in (("jobs", 2.0, "runner time by workflow and job"),
                                ("gate", 6.0, "what became of the gate's runs on pull requests")):
        sub = commands.add_parser(name, help=text)
        sub.add_argument("--hours", type=float, default=default, help=f"how far back to count (default: {default:g})")
    args = parser.parse_args(argv)
    now = now or dt.datetime.now(dt.timezone.utc)

    if args.command == "now":
        import hosted_games
        runs = under_way(fetch, now)
        jobs = [job for of in each(runs, lambda run: jobs_of(run, fetch)) for job in of]
        print(now_report(jobs, now, hosted_games.ALL_RUNNERS))
        return 0

    since = now - dt.timedelta(hours=args.hours)
    if args.command == "jobs":
        listed = workflows(fetch)
        per_workflow: dict[str, list[dict]] = {}
        for workflow in listed:
            file = Path(workflow["path"]).name
            runs = [run for run in runs_of(file, since, fetch) if run.get("conclusion") != "skipped"]
            if runs:
                per_workflow[file.removesuffix(".yml")] = [
                    job for of in each(runs, lambda run: jobs_of(run, fetch)) for job in of]
        print(jobs_report(per_workflow, now, args.hours))
        return 0

    runs = [run for run in runs_of(GATE, since, fetch, event="pull_request")
            if run.get("status") == "completed" and run.get("conclusion") != "skipped"]
    jobs = each(runs, lambda run: jobs_of(run, fetch))
    owners = {run["head_branch"]: run["repository"]["owner"]["login"] for run in runs if run.get("head_branch")}
    heads = each(sorted(owners), lambda branch: merged_head(branch, owners[branch], fetch))
    print(gate_report(runs, jobs, [head for head in heads if head], now, args.hours))
    return 0


if __name__ == "__main__":
    sys.exit(main())
