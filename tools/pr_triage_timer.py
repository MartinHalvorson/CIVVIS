#!/usr/bin/env python3
"""Put aging open PRs on one recurring GitHub triage queue."""

import argparse
from datetime import datetime, timedelta, timezone
import html
import json
import os
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _common  # noqa: E402


TITLE = "Pull request triage timer"
MARKER = "<!-- civvis-pr-triage-timer -->"
WARNING = timedelta(hours=2)
DEADLINE = timedelta(hours=6)


def api(path, *, paginate=False, method="GET", data=None):
    command = ["gh", "api", "--method", method]
    if paginate:
        command += ["--paginate", "--slurp"]
    if data is not None:
        command += ["--input", "-"]
    output = subprocess.run(command + [path], input=json.dumps(data) if data is not None else None,
                            capture_output=True, text=True, check=True).stdout
    payload = json.loads(output)
    return [item for page in payload for item in page] if paginate else payload


def timestamp(value):
    return datetime.fromisoformat(value.replace("Z", "+00:00"))


def from_outside(pull):
    """Whether its branch is in somebody else's copy of the repository
    (a copy deleted since is `None`)."""
    return (pull["head"]["repo"] or {}).get("full_name") != pull["base"]["repo"]["full_name"]


def compose(pulls, now, repo):
    overdue, due_soon, outside = [], [], []
    for pull in sorted(pulls, key=lambda p: (p["created_at"], p["number"])):
        if from_outside(pull):
            # By number alone: agents work from this list, and the title is a
            # stranger's to word.
            outside.append(f"- [#{int(pull['number'])}]({_common.SOURCE_URL}/pull/{int(pull['number'])})")
            continue
        opened = timestamp(pull["created_at"])
        age = now - opened
        if age < WARNING:
            continue
        destination = overdue if age >= DEADLINE else due_soon
        number = int(pull["number"])
        title = html.escape(pull["title"].replace("@", "＠"), quote=False).replace("|", "&#124;")
        title = title.replace("\n", " ").replace("[", "&#91;").replace("]", "&#93;")
        state = "Draft" if pull["draft"] else "Ready"
        due = (opened + DEADLINE).strftime("%b %d %H:%M UTC")
        # Under `SOURCE_URL`: the queue is a public issue, and the
        # repository's own address spells its owner.
        destination.append(f"| [#{number}]({_common.SOURCE_URL}/pull/{number}) | {title} | {state} | {due} |")

    lines = [MARKER, "Review starts at **2 hours** and is overdue at **6 hours** from opening. "
             "The queue refreshes every 30 minutes. Ship useful work through its normal checks. "
             "Close empty, obsolete, or superseded work after review. "
             "The timer never merges or closes PRs. An active CI run is not a reason to restart it."]
    for header, rows in (("Overdue (6 hours or more)", overdue), ("Due soon (2–6 hours)", due_soon)):
        lines.extend(("", f"## {header}", ""))
        if rows:
            lines.extend(("| PR | Title | Review stage | Due |", "| --- | --- | --- | --- |", *rows))
        else:
            lines.append("None.")
    if outside:
        lines.extend(("", "## From outside: the owner's to decide", "",
                      "The project takes no code from outside now (`CONTRIBUTING.md`). "
                      "Do not ship, run or copy from these.", "", *outside))
    # A title is quoted as its author wrote it; the queue is a public issue
    # (`_common.public_text`).
    return _common.public_text("\n".join(lines) + "\n"), bool(overdue or due_soon)


def update(repo, body, actionable):
    base = f"repos/{repo}/issues"
    records = api(f"{base}?state=all&creator=github-actions%5Bbot%5D&per_page=100", paginate=True)
    existing = next((row for row in records if row["title"] == TITLE and MARKER in (row.get("body") or "")), None)
    if existing is None:
        if not actionable:
            return
        issue = api(base, method="POST", data={"title": TITLE, "body": body})
        print(_common.source_link(issue["html_url"]))
        return
    desired_state = "open" if actionable else "closed"
    changes = {}
    if existing["body"] != body:
        changes["body"] = body
    if existing["state"] != desired_state:
        changes["state"] = desired_state
    if changes:
        api(f"{base}/{existing['number']}", method="PATCH", data=changes)
    print(_common.source_link(existing["html_url"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", default=_common.repository_slug())
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    pulls = api(f"repos/{args.repo}/pulls?state=open&per_page=100", paginate=True)
    body, actionable = compose(pulls, datetime.now(timezone.utc), args.repo)
    if args.dry_run:
        print(body, end="")
        return
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with Path(summary).open("a", encoding="utf-8") as handle:
            handle.write(body)
    update(args.repo, body, actionable)


if __name__ == "__main__":
    main()
