#!/usr/bin/env python3
"""Publish a daily inventory of work that exists but is going nowhere.

Three shapes of stranded work have each cost this fleet real progress, and
none of them is visible from any single machine:

- **Commentless closes.** A PR closed unmerged with a written rationale is a
  decision; one closed silently is indistinguishable from an accident. On
  2026-08-05 two of them (#1250, #1252) triggered a full cross-machine
  forensic sweep that a one-line closing comment would have made unnecessary.
  A claim closed with no file in it held no work, so it is not one of these.
- **Idle task branches.** A branch whose last real commit is more than a day
  old, and which no PR settled, is work only one disk plus GitHub remembers —
  and nothing routinely asks whether it was meant to land.
- **Rescue snapshots.** `civvis_worktree_audit.py --rescue` preserves dirty
  worktrees under `refs/civvis/wip/*` precisely so bytes survive a dead
  session. Preservation without review is a graveyard, not a rescue.
- **Workflow runs that never end.** A run stuck non-terminal is work GitHub
  believes is still happening. `release.yml` run 31116714949 — the re-run of
  the `v0.6.1` tag build — held `queued` with **zero jobs ever allocated** from
  2026-08-06 until it was cancelled 390 hours later. No `timeout-minutes` can
  reach that: the timeout clock starts when a runner picks a job up, and this
  run had no jobs. Nothing in the repository asked whether a run was still
  alive, so the only bound on it was somebody noticing.

This report upserts a single issue (title below) rather than filing new ones:
one place to look, no notification pile, and the issue's edit history is the
fleet's stranded-work timeline for free. Rows carry enough to act on —
branch, age, subject, line counts — so triage happens from the issue without
an archaeology session. An empty report writes "nothing stranded" rather than
skipping the update: silence must be distinguishable from breakage.

Closing the issue is the operator's "cycle remediated" signal, not the end of
the report: the upsert finds the issue in either state and keeps writing the
timeline into it, and reopens it only when an actionable row — a commentless
close or an idle branch — appears again. Rescue snapshots alone never reopen
it; they are preserved history and would otherwise pin the issue open
forever. Before 2026-08-07 the search covered open issues only, so the first
close would have silently forked the timeline into a fresh issue.

    GH_TOKEN=... ./tools/stranded_work_report.py [--dry-run]
"""

from __future__ import annotations

import argparse
import datetime
import json
import os
import re
import sys
from pathlib import Path
from typing import Sequence
from urllib.parse import quote
import urllib.request

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _common  # noqa: E402

REPOSITORY = _common.repository_slug()
ISSUE_TITLE = "Stranded work report"
ISSUE_LABEL = "stranded-work"
CLOSE_WINDOW_DAYS = 7
IDLE_HOURS = 24
# GitHub cancels a job that has waited 24 hours for a hosted runner, and the
# longest `timeout-minutes` in this repository is 90. A run still non-terminal
# past a day is therefore one that cannot finish on its own.
STUCK_RUN_HOURS = 24
# GitHub ends every workflow run after 35 days. A record that still says "queued"
# after that is not a run any more, and nothing can be done about it: on
# 2026-12-28 GitHub refused to cancel and to force-cancel all six it had, from
# July to September ("Cannot cancel a workflow run that has not been queued yet").
DEAD_RUN_HOURS = 35 * 24
#: How many branches one question to GitHub names (`pulls_of`).
BRANCHES_A_QUESTION = 50
#: Rescue snapshots listed, newest first; the older ones are counted. An issue
#: holds 262,144 characters and this one had reached 189,483 on 2026-12-24.
RESCUE_ROWS = 40


def github_url(kind: str, value: str) -> str:
    """Return an encoded link to this repository suitable for a report row.

    Under `SOURCE_URL`, which forwards to GitHub: the report is a public
    issue, and the repository's own address spells its owner."""
    return f"{_common.SOURCE_URL}/{kind}/{quote(value, safe='/')}"


git = _common.git


def api(path: str, method: str = "GET", data: dict | None = None):
    request = urllib.request.Request(
        f"https://api.github.com{path}",
        method=method,
        data=json.dumps(data).encode() if data is not None else None,
        headers={
            "Authorization": f"Bearer {os.environ['GH_TOKEN']}",
            "Accept": "application/vnd.github+json",
        },
    )
    with urllib.request.urlopen(request) as response:
        return json.load(response)


def graphql(query: str) -> dict:
    """One question to GitHub's GraphQL API; an answer with errors is none."""
    answer = api("/graphql", "POST", {"query": query})
    if answer.get("errors") or not answer.get("data"):
        raise RuntimeError(f"GitHub did not answer: {answer.get('errors')}")
    return answer["data"]


def pulls_of(branches: Sequence[str]) -> dict[str, list[dict]]:
    """Every pull request of each of these branches.

    ⚠ Asked by branch, never by walking the closed pull requests. The walk
    stopped at the newest thousand, which was weeks of them in August and four
    days of them in December: by 2026-12-24 it called 290 snapshots of merged
    work stranded, in a list of 851. This costs one request for
    `BRANCHES_A_QUESTION` branches however long the repository's history is.
    """
    owner, name = REPOSITORY.split("/")
    found: dict[str, list[dict]] = {}
    for start in range(0, len(branches), BRANCHES_A_QUESTION):
        some = branches[start:start + BRANCHES_A_QUESTION]
        fields = " ".join(
            f"b{at}: pullRequests(headRefName: {json.dumps(branch)}, first: 10) "
            "{ nodes { number state comments { totalCount } } }"
            for at, branch in enumerate(some))
        answer = graphql(f"{{ repository(owner: {json.dumps(owner)}, name: {json.dumps(name)}) "
                         f"{{ {fields} }} }}")["repository"]
        for at, branch in enumerate(some):
            found[branch] = answer[f"b{at}"]["nodes"]
    return found


def settled(pulls: Sequence[dict]) -> str | None:
    """How a branch's pull requests settled its work, or None if none did.

    A pull request closed with a comment is a decision, the same rule
    `commentless_closes` reads by, so its branch is kept and not stranded.
    """
    if any(pull["state"] == "MERGED" for pull in pulls):
        return "merged"
    if any(pull["state"] == "OPEN" for pull in pulls):
        return "open"
    if any(pull["comments"]["totalCount"] for pull in pulls):
        return "closed with a reason"
    return None


def commentless_closes(now: datetime.datetime) -> list[str]:
    """Closed-unmerged PRs from the window whose thread holds no comment.

    ⚠ GitHub is asked for exactly these. Reading the newest hundred closed
    pull requests and looking for them there covered a week in August and half
    a day in December: on 2026-12-24 it found none, and four had been closed
    the day before.

    The search only says where to look: its index went on answering "no
    comments" for an hour after 20 of them had one (2026-12-28). So each one
    found is asked how many it has now.

    A claim that never got a file is left out: closing it lost nothing. One
    session closed three such claims within three hours on 2026-12-28, each
    with its measurement in the description.
    """
    since = now - datetime.timedelta(days=CLOSE_WINDOW_DAYS)
    query = (f"repo:{REPOSITORY} is:pr is:closed is:unmerged comments:0 "
             f"closed:>={since.isoformat(timespec='seconds')}Z")
    found = graphql(f"{{ search(query: {json.dumps(query)}, type: ISSUE, first: 100) "
                    "{ issueCount nodes { ... on PullRequest "
                    "{ number title closedAt headRefName changedFiles comments { totalCount } } } } }")["search"]
    rows = [
        f"- [#{pull['number']}]({github_url('pull', str(pull['number']))}) "
        f"{pull['headRefName']} closed "
        f"{pull['closedAt'][:16]} with no stated reason — "
        f"{pull['title'][:80]}"
        for pull in found["nodes"] if pull["changedFiles"] and not pull["comments"]["totalCount"]
    ]
    if found["issueCount"] > len(found["nodes"]):
        rows.append(f"\n_{found['issueCount'] - len(found['nodes'])} more are not listed._")
    return rows


def idle_branches(now: datetime.datetime) -> list[str]:
    """agent/* branches whose tip is real work, aging, and which no pull
    request settled (`settled`)."""
    # The report clock is naive UTC. Git gives epoch seconds, while calling
    # timestamp() on a naive datetime would use this workstation's time zone.
    now_seconds = now.replace(tzinfo=datetime.timezone.utc).timestamp()
    idle = []
    git("fetch", "--prune", "--no-tags", "origin", "+refs/heads/agent/*:refs/remotes/origin/agent/*",
        "+refs/heads/main:refs/remotes/origin/main")
    for line in git(
        "for-each-ref", "refs/remotes/origin/agent/",
        "--format=%(refname:short)\t%(committerdate:unix)\t%(contents:subject)",
    ).splitlines():
        name, stamp, subject = line.split("\t", 2)
        branch = name.removeprefix("origin/")
        if subject.startswith("claim:"):
            continue
        age_hours = (now_seconds - int(stamp)) / 3600
        if age_hours < IDLE_HOURS:
            continue
        ahead = git("rev-list", "--count", f"origin/main..{name}").strip()
        if ahead in ("", "0"):
            continue
        idle.append((branch, name, age_hours, ahead, subject))
    pulls = pulls_of([branch for branch, *_ in idle])
    rows, kept = [], 0
    for branch, name, age_hours, ahead, subject in idle:
        how = settled(pulls[branch])
        if how:
            kept += how != "open"
            continue
        stat = git("diff", "--shortstat", f"origin/main...{name}").strip()
        rows.append(
            f"- [{branch}]({github_url('tree', branch)}) idle "
            f"{age_hours / 24:.1f}d, {ahead} commits ahead "
            f"({stat or 'no diff'}) — {subject[:70]}"
        )
    if rows and kept:
        rows.append(f"\n_{kept} more idle branch(es) are kept: their pull request "
                    "merged, or was closed with the reason in it._")
    return rows


def branch_of(ref: str) -> str:
    """The agent branch a snapshot was taken from."""
    return ref.removeprefix("refs/civvis/wip/")


def rescue_refs() -> list[str]:
    """Snapshots whose work nobody settled, newest first, and a count of the rest.

    ⚠ A LIST OF 151 IS NOT A TO-DO LIST. This reported every snapshot the audit
    had ever preserved, in one undifferentiated wall, and the wall is why the
    section was never drained: the overwhelming majority are the preserved
    history of work that DID land, and nothing distinguished them from the few
    that hold something nobody ever merged. By 2026-12-24 it was 851 again.

    A snapshot whose branch merged, or whose pull request was closed with a
    reason, is finished business. Of what is left the newest `RESCUE_ROWS` are
    listed and the older ones counted, so the list stays one a person reads.

    Note a snapshot is NOT judged by diffing it against `main`. The fleet
    squash-merges, so a snapshot of work that landed still shows its whole diff
    against main forever — measured 2026-08-18, 150 of 151 did. That test would
    call almost everything stranded, which is exactly as useless as calling
    nothing stranded.
    """
    git("fetch", "origin", "+refs/civvis/wip/*:refs/civvis/wip/*")
    snapshots = [line.split("\t", 2) for line in git(
        "for-each-ref", "refs/civvis/wip/", "--sort=-committerdate",
        "--format=%(refname)\t%(committerdate:iso-strict)\t%(contents:subject)",
    ).splitlines()]
    notes = []
    try:
        pulls = pulls_of([branch_of(ref) for ref, _, _ in snapshots])
    except Exception:  # noqa: BLE001 - a report that cannot reach GitHub still reports
        pulls = {}
        notes.append("GitHub did not say which of these branches merged, so merged work is among them.")
    left = []
    counts = {"merged": 0, "closed with a reason": 0}
    for ref, date, subject in snapshots:
        how = settled(pulls.get(branch_of(ref), []))
        if how in counts:
            counts[how] += 1
        else:
            left.append((ref, date, subject))
    rows = []
    for ref, date, subject in left[:RESCUE_ROWS]:
        stat = git("diff", "--shortstat", f"{ref}^", ref).strip()
        rows.append(f"- `{branch_of(ref)}` ({date[:16]}, {stat or 'empty'}) — {subject[:70]}")
    if len(left) > RESCUE_ROWS:
        notes.append(f"{len(left) - RESCUE_ROWS} older snapshot(s) are not listed: "
                     "`git ls-remote origin 'refs/civvis/wip/*'` names them all.")
    if any(counts.values()):
        notes.append(f"{sum(counts.values())} further snapshot(s) are preserved history: the pull "
                     f"request merged ({counts['merged']}) or was closed with a reason "
                     f"({counts['closed with a reason']}).")
    return rows + [f"\n_{note}_" for note in notes]


def stuck_runs(now: datetime.datetime) -> list[str]:
    """Workflow runs GitHub still calls queued or in-progress after a day.

    Asked per status rather than by listing every run and filtering: the
    repository takes hundreds of runs a day and the two non-terminal states
    are a handful at any moment, so this is two small pages instead of a
    paged crawl of the whole history.

    ⚠ Report the run, never cancel it. A long `in_progress` run can be a real
    build somebody is waiting on; a report that acts on its own findings is
    how a queue tool becomes the outage.

    Records older than any run can be (`DEAD_RUN_HOURS`) are counted in a note.
    """
    rows, dead = [], 0
    for status in ("queued", "in_progress"):
        try:
            payload = api(f"/repos/{REPOSITORY}/actions/runs"
                          f"?status={status}&per_page=100")
        except Exception:  # noqa: BLE001 - a report that loses one API still reports
            continue
        for run in payload.get("workflow_runs", []):
            started = run.get("run_started_at") or run.get("created_at")
            if not started:
                continue
            age_hours = (now - datetime.datetime.fromisoformat(
                started.rstrip("Z"))).total_seconds() / 3600
            if age_hours < STUCK_RUN_HOURS:
                continue
            if age_hours > DEAD_RUN_HOURS:
                dead += 1
                continue
            rows.append(
                f"- [{run.get('name') or 'run'} #{run['id']}]({_common.source_link(run['html_url'])}) "
                f"{status} {age_hours / 24:.1f}d on `{run.get('head_branch')}` "
                f"({run.get('event')}) — {(run.get('display_title') or '')[:70]}")
    if dead:
        rows.append(f"\n_{dead} older record(s) still say queued or in progress. GitHub ends a run "
                    "after 35 days and refuses to cancel these, so they ask for nothing._")
    return rows


def compose(now: datetime.datetime) -> tuple[str, bool]:
    """The report body, and whether any row actually demands a remedy."""
    sections = [
        ("Closed without a word", commentless_closes(now), True,
         "Add a closing comment stating why, or reopen and land it."),
        ("Idle branches holding real commits", idle_branches(now), True,
         "Open a PR, hand the branch off, or delete it with the reason in a "
         "closing comment on its claim PR."),
        ("Rescue snapshots (`refs/civvis/wip/*`)", rescue_refs(), False,
         "Land what was meant to land; the rest is preserved history and can "
         "stay."),
        ("Workflow runs that never ended", stuck_runs(now), True,
         "Check nothing is waiting on it, then `gh run cancel <id>`. Past "
         "GitHub's own 24-hour queue limit a run will not start on its own, "
         "and `timeout-minutes` never covered a run with no jobs."),
    ]
    parts = [
        f"_Generated {now.isoformat(timespec='minutes')}Z by "
        f"`tools/stranded_work_report.py`. One issue, updated in place; "
        f"its edit history is the timeline._",
    ]
    actionable = False
    for title, rows, demands_remedy, remedy in sections:
        # A note under the rows, in italics, asks for nothing by itself.
        listed = any(row.startswith("- ") for row in rows)
        actionable = actionable or (demands_remedy and listed)
        parts.append(f"\n## {title}\n")
        parts.append("\n".join(rows if listed else ["Nothing stranded here today.", *rows]))
        if listed:
            parts.append(f"\n_Remedy: {remedy}_")
    # The rows quote branch names and commit subjects as they were written;
    # the issue is public (`_common.public_text`).
    return _common.public_text("\n".join(parts)), actionable


def upsert(body: str, actionable: bool) -> None:
    issues = api(f"/repos/{REPOSITORY}/issues?state=all"
                 f"&labels={ISSUE_LABEL}&per_page=10")
    existing = next((i for i in issues if i["title"] == ISSUE_TITLE), None)
    if existing is None:
        created = api(f"/repos/{REPOSITORY}/issues", "POST",
                      {"title": ISSUE_TITLE, "body": body,
                       "labels": [ISSUE_LABEL]})
        print(f"created issue #{created['number']}")
        return
    update: dict[str, str] = {"body": body}
    if actionable and existing["state"] == "closed":
        update["state"] = "open"
    api(f"/repos/{REPOSITORY}/issues/{existing['number']}", "PATCH", update)
    reopened = " and reopened it" if "state" in update else ""
    print(f"updated issue #{existing['number']}{reopened}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true",
                        help="print the report instead of writing the issue")
    args = parser.parse_args(argv)
    now = datetime.datetime.now(datetime.timezone.utc).replace(
        microsecond=0, tzinfo=None)
    body, actionable = compose(now)
    if args.dry_run:
        print(body)
        return 0
    upsert(body, actionable)
    return 0


if __name__ == "__main__":
    sys.exit(main())
