#!/usr/bin/env python3
"""Delete the site's old Cloudflare Pages deployments.

A Pages deployment is an immutable snapshot of the whole site, and it is not
replaced by the next one: it goes on being served at an address of its own
(`<id>.civvis.pages.dev`), which the deploying run prints in its log. So a
page that is taken off the site is still public, as it was, at every older
deployment's address. Measured 2026-12-12: the first deployment whose address
the run logs still show (2026-12-03) answers 200 and serves a front page the
check on personal information refuses, eleven hours after that page was fixed
on the site.

Nothing in publishing reads an old deployment. A promotion moves a tag and
deploys again (`to-test-auto-30`), and both lanes are rebuilt from git every
time. What an old deployment is good for is the dashboard's rollback, and the
newest few are kept for that.

A dry run also reports the Cloudflare build stages in the retained sample.
Past deletions and builds on other projects are outside this list.

    site_deployments_prune.py --keep 20
    site_deployments_prune.py --keep 20 --before 2026-12-12T03:00:00Z
    site_deployments_prune.py --keep 20 --dry-run

Kept, always: the newest deployment, the one the project serves and the one it
calls its latest. Kept by `--keep N`: the N newest. `--before` deletes one made
before that time even among the N newest.

Reads `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`. Without them it says
so and deletes nothing (exit 0: a repository without the secrets is not
broken). Exit 1 when the deployments cannot be listed; a deployment Cloudflare
refuses to delete is counted and left.
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime, timezone
from typing import Any, Callable, Dict, List, Optional, Sequence, Set, Tuple

API = "https://api.cloudflare.com/client/v4"
PROJECT = "civvis"
#: Cloudflare lists at most this many deployments a page.
PAGE = 25
#: Under the API's 1,200 requests in five minutes, with room for the deploys.
PAUSE_SECONDS = 0.3
RETRIES = 4

Call = Callable[[str, str], Tuple[int, Dict[str, Any]]]


def cloudflare(token: str) -> Call:
    """`call(method, path)` against the API: the status and the decoded reply."""

    def call(method: str, path: str) -> Tuple[int, Dict[str, Any]]:
        request = urllib.request.Request(
            API + path, method=method,
            headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"},
        )
        for attempt in range(RETRIES):
            try:
                with urllib.request.urlopen(request, timeout=30) as reply:
                    return reply.status, json.loads(reply.read() or b"{}")
            except urllib.error.HTTPError as error:
                status = error.code
                try:
                    body = json.loads(error.read() or b"{}")
                except ValueError:
                    body = {}
                if status != 429 and status < 500:
                    return status, body
            except (urllib.error.URLError, TimeoutError, ValueError):
                status, body = 0, {}
            if attempt + 1 < RETRIES:
                time.sleep(5 * (attempt + 1))
        return status, body

    return call


def made(deployment: Dict[str, Any]) -> datetime:
    """When a deployment was made; one with no readable time sorts as newest,
    so that it is kept rather than deleted on a guess."""
    try:
        text = str(deployment.get("created_on") or "")
        when = datetime.fromisoformat(text.replace("Z", "+00:00"))
        return when if when.tzinfo else when.replace(tzinfo=timezone.utc)
    except ValueError:
        return datetime.max.replace(tzinfo=timezone.utc)


def moment(text: str) -> datetime:
    when = datetime.fromisoformat(text.strip().replace("Z", "+00:00"))
    return when if when.tzinfo else when.replace(tzinfo=timezone.utc)


def listed(call: Call, account: str, project: str) -> Optional[List[Dict[str, Any]]]:
    """Every deployment of the project, newest first; None when a page cannot
    be read (a partial list would make an old deployment look like the newest)."""
    found: Dict[str, Dict[str, Any]] = {}
    page = 1
    while True:
        status, reply = call(
            "GET", f"/accounts/{account}/pages/projects/{project}/deployments?page={page}&per_page={PAGE}")
        if status != 200 or not reply.get("success"):
            return None
        rows = reply.get("result") or []
        for row in rows:
            if row.get("id"):
                found[str(row["id"])] = row
        total = (reply.get("result_info") or {}).get("total_count")
        if not rows or (isinstance(total, int) and len(found) >= total):
            break
        page += 1
    return sorted(found.values(), key=made, reverse=True)


def served(call: Call, account: str, project: str) -> Optional[Set[str]]:
    """The deployments the project itself points at: what it serves, and what
    it calls its latest. None when the project cannot be read."""
    status, reply = call("GET", f"/accounts/{account}/pages/projects/{project}")
    if status != 200 or not reply.get("success"):
        return None
    result = reply.get("result") or {}
    return {str(part["id"]) for part in (result.get("canonical_deployment"), result.get("latest_deployment"))
            if isinstance(part, dict) and part.get("id")}


def doomed(deployments: Sequence[Dict[str, Any]], *, keep: int, before: Optional[datetime],
           protected: Set[str]) -> List[Dict[str, Any]]:
    """Which of `deployments` (newest first) go, oldest first."""
    out = []
    for position, deployment in enumerate(deployments):
        if position == 0 or str(deployment.get("id")) in protected:
            continue
        if position >= max(keep, 1) or (before is not None and made(deployment) < before):
            out.append(deployment)
    return out[::-1]


def build_summary(deployments: Sequence[Dict[str, Any]]) -> str:
    """Count observed Pages build stages separately from uploads and quota."""
    started = idle = 0
    for deployment in deployments:
        stages = deployment.get("stages")
        if not isinstance(stages, list):
            continue
        builds = [s for s in stages if isinstance(s, dict) and s.get("name") == "build"]
        if any(s.get("started_on") for s in builds):
            started += 1
        elif len(builds) == 1 and builds[0].get("status") == "idle":
            idle += 1
    unknown = len(deployments) - started - idle
    return (f"Cloudflare build stages for {len(deployments)} retained deployments "
            f"({started} started, {idle} idle, {unknown} unknown). Monthly quota is unavailable here.")


def prune(call: Call, account: str, *, project: str = PROJECT, keep: int, before: Optional[datetime],
          dry_run: bool, limit: int, pause: float = PAUSE_SECONDS,
          say: Callable[[str], None] = print) -> int:
    deployments = listed(call, account, project)
    protected = served(call, account, project)
    if deployments is None or protected is None:
        say("::error::could not read the project's deployments; nothing deleted")
        return 1
    going = doomed(deployments, keep=keep, before=before, protected=protected)
    say(f"{len(deployments)} deployment(s); {len(going)} to delete, {len(deployments) - len(going)} kept")
    if going:
        say(f"oldest to delete was made {going[0].get('created_on')}, newest {going[-1].get('created_on')}")
    if dry_run:
        say(build_summary(deployments))
        say("dry run: nothing deleted")
        return 0
    deleted = refused = 0
    for deployment in going[:limit]:
        status, reply = call(
            "DELETE", f"/accounts/{account}/pages/projects/{project}/deployments/{deployment['id']}")
        if status == 200 and reply.get("success", True):
            deleted += 1
        else:
            refused += 1
            if refused <= 5:
                errors = "; ".join(str(e.get("message")) for e in reply.get("errors") or [] if isinstance(e, dict))
                say(f"::warning::Cloudflare kept the deployment made {deployment.get('created_on')}: "
                    f"HTTP {status} {errors}".rstrip())
        if pause:
            time.sleep(pause)
    left = len(going) - deleted - refused
    say(f"deleted {deleted}, refused {refused}" + (f", {left} left for the next run" if left else ""))
    return 0


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--keep", type=int, default=20, help="how many of the newest deployments stay (default 20)")
    parser.add_argument("--before", type=moment, default=None,
                        help="also delete a deployment made before this time (ISO 8601, UTC unless it says otherwise)")
    parser.add_argument("--limit", type=int, default=1500, help="delete at most this many in one run")
    parser.add_argument("--project", default=PROJECT)
    parser.add_argument("--dry-run", action="store_true", help="count, delete nothing")
    args = parser.parse_args(argv)
    token = os.environ.get("CLOUDFLARE_API_TOKEN", "")
    account = os.environ.get("CLOUDFLARE_ACCOUNT_ID", "")
    if not token or not account:
        print("::warning::CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID are not set; nothing deleted")
        return 0
    return prune(cloudflare(token), account, project=args.project, keep=args.keep, before=args.before,
                 dry_run=args.dry_run, limit=args.limit)


if __name__ == "__main__":
    sys.exit(main())
