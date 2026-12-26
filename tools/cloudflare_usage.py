#!/usr/bin/env python3
"""Read from Cloudflare how many of the day's free Worker requests are used, and say when half are gone.

The free plan runs a Worker or a Pages Function 100,000 times a day, over the
whole account, from midnight to midnight UTC. civvis.ai is a Pages site with a
`_worker.js`, so every request that neither Cloudflare's edge cache nor
`beta/_routes.json` answers is one of them. On 2026-12-24 the day's were gone
by 22:55 UTC, and the only word of it was three emails to the account's owner:
nothing in the repository could see the count, so nobody working here knew
until the owner said so, and the plan was upgraded the next day.

`.github/workflows/cloudflare-usage-auto-3h.yml` runs this every three hours.
It prints, for each of the last days, what Cloudflare counted, and for the last
24 hours which addresses were asked for most without the edge's cache
answering. When today has used half of the allowance, or is on its way past
all of it, it opens one issue that names the owner, and closes it when a day
stays under again. When the count cannot be read, the issue says that instead
and which permission the token lacks: a meter that reads nothing must not look
like a quiet day.

Reads `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`. Without them it says
so and reads nothing (exit 0: a repository without the secrets is not broken).

Usage:
    python3 tools/cloudflare_usage.py --dry-run    # read and print, touch no issue
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
import urllib.error
import urllib.request
from datetime import date, datetime, timedelta, timezone
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Sequence, Tuple

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _common  # noqa: E402
from site_watch import api  # noqa: E402

API = "https://api.cloudflare.com/client/v4"
#: Runs of a Worker or a Pages Function a day on the free plan, account-wide.
ALLOWANCE = 100_000
PROJECT = "civvis"
ZONE = "civvis.ai"
ROUTES = Path(__file__).resolve().parent.parent / "beta" / "_routes.json"
#: What counts a run, by the name Cloudflare's analytics gives the count.
DATASETS = (("Pages Functions", "pagesFunctionsInvocationsAdaptiveGroups"),
            ("Workers", "workersInvocationsAdaptive"))
#: An answer with one of these came from the edge and asked nothing of Pages.
FROM_THE_EDGE = {"hit", "stale", "updating", "none", "unknown"}
#: Before this much of the day has passed, its pace says little.
PACE_AFTER_HOURS = 3
TITLE = "civvis.ai and the day's free Worker requests"
MARKER = "<!-- civvis-cloudflare-usage -->"

Call = Callable[..., Tuple[int, Dict[str, Any]]]


def cloudflare(token: str) -> Call:
    """`call(method, path, body)` against the API: the status and the decoded reply."""

    def call(method: str, path: str, body: Optional[dict] = None) -> Tuple[int, Dict[str, Any]]:
        request = urllib.request.Request(
            API + path, method=method, data=None if body is None else json.dumps(body).encode(),
            headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json",
                     "Accept": "application/json"})
        try:
            with urllib.request.urlopen(request, timeout=30) as reply:
                return reply.status, json.load(reply)
        except urllib.error.HTTPError as error:
            try:
                return error.code, json.load(error)
            except ValueError:
                return error.code, {}
        except (urllib.error.URLError, TimeoutError, ValueError) as error:
            return 0, {"errors": [{"message": str(error)}]}

    return call


def asked(call: Call, query: str) -> Tuple[Optional[dict], str]:
    """One GraphQL query's `data`, or None and what Cloudflare said instead."""
    status, reply = call("POST", "/graphql", {"query": query})
    said = "; ".join(str(error.get("message", error)) if isinstance(error, dict) else str(error)
                     for error in reply.get("errors") or [])
    if said or status != 200 or not isinstance(reply.get("data"), dict):
        return None, said or f"HTTP {status}"
    return reply["data"], ""


def days(now: datetime, count: int) -> List[date]:
    """The last `count` UTC days, today last."""
    today = now.astimezone(timezone.utc).date()
    return [today - timedelta(days=back) for back in range(count - 1, -1, -1)]


def counts_query(account: str, dataset: str, dates: Sequence[date]) -> str:
    """Each day's requests by script, one alias a day: no dimension of time is
    asked for, so the answer does not depend on which ones a dataset has."""
    parts = " ".join(
        f'd{index}: {dataset}(limit: 1000, filter: {{datetime_geq: "{day}T00:00:00Z", '
        f'datetime_leq: "{day}T23:59:59Z"}}) {{ sum {{ requests }} dimensions {{ scriptName }} }}'
        for index, day in enumerate(dates))
    return f'{{ viewer {{ accounts(filter: {{accountTag: "{account}"}}) {{ {parts} }} }} }}'


def counted(data: dict, dates: Sequence[date]) -> Dict[date, Dict[str, int]]:
    """{day: {script: requests}} from the answer to `counts_query`."""
    account = ((data.get("viewer") or {}).get("accounts") or [{}])[0]
    found: Dict[date, Dict[str, int]] = {}
    for index, day in enumerate(dates):
        scripts: Dict[str, int] = {}
        for row in account.get(f"d{index}") or []:
            name = str((row.get("dimensions") or {}).get("scriptName") or "?")
            scripts[name] = scripts.get(name, 0) + int((row.get("sum") or {}).get("requests") or 0)
        found[day] = scripts
    return found


def read(call: Call, account: str, dates: Sequence[date]):
    """What each dataset counted, by day and script, and what could not be read."""
    counts, unread = {}, {}
    for name, dataset in DATASETS:
        data, said = asked(call, counts_query(account, dataset, dates))
        if data is None:
            unread[name] = said
        else:
            counts[name] = counted(data, dates)
    return counts, unread


def totals(counts: Dict[str, Dict[date, Dict[str, int]]], dates: Sequence[date]) -> Dict[date, int]:
    return {day: sum(sum(by_day.get(day, {}).values()) for by_day in counts.values()) for day in dates}


def pace(so_far: int, now: datetime) -> Optional[int]:
    """What today comes to at this rate, once enough of it has passed to say."""
    passed = now.astimezone(timezone.utc)
    seconds = passed.hour * 3600 + passed.minute * 60 + passed.second
    return so_far * 86400 // seconds if seconds >= PACE_AFTER_HOURS * 3600 else None


def too_many(daily: Dict[date, int], now: datetime, warn_at: int) -> List[str]:
    """Why the owner is told, or nothing: yesterday's whole count, today's so
    far, and today's pace."""
    dates = sorted(daily)
    limit = ALLOWANCE * warn_at // 100
    why = []
    if len(dates) > 1 and daily[dates[-2]] >= limit:
        why.append(f"{dates[-2]} used {daily[dates[-2]]:,} of the day's {ALLOWANCE:,}")
    today = daily[dates[-1]]
    if today >= limit:
        why.append(f"today has used {today:,} of {ALLOWANCE:,}")
    else:
        coming = pace(today, now)
        if coming is not None and coming >= ALLOWANCE:
            why.append(f"today is at {today:,} and on its way to {coming:,}, over the {ALLOWANCE:,} there are")
    return why


def kept_from_the_worker(path: str, rules: Sequence[str]) -> bool:
    """Whether `_routes.json` answers `path` without the Worker. A `*` stands
    for anything, slashes too, as Pages reads it."""
    return any(re.fullmatch(".*".join(map(re.escape, rule.split("*"))), path) for rule in rules)


def excluded() -> List[str]:
    try:
        return list(json.loads(ROUTES.read_text(encoding="utf-8")).get("exclude") or [])
    except (OSError, ValueError):
        return []


def zone_of(call: Call, name: str) -> Optional[str]:
    status, reply = call("GET", f"/zones?name={name}")
    found = reply.get("result") or []
    return str(found[0].get("id")) if status == 200 and found else None


def traffic_query(zone: str, since: str, until: str) -> str:
    return (f'{{ viewer {{ zones(filter: {{zoneTag: "{zone}"}}) {{ '
            f'asked: httpRequestsAdaptiveGroups(limit: 500, filter: {{datetime_geq: "{since}", '
            f'datetime_leq: "{until}"}}, orderBy: [count_DESC]) '
            f'{{ count dimensions {{ clientRequestPath cacheStatus }} }} }} }} }}')


def traffic(call: Call, now: datetime, rules: Sequence[str], rows: int = 25):
    """The last 24 hours on the public address: how the edge answered, and the
    addresses asked for most that it did not answer from its cache. Lines to
    print, or one line saying why there are none."""
    zone = zone_of(call, ZONE)
    if zone is None:
        return [f"The zone {ZONE} could not be found with this token: what was asked for is not listed."]
    until = now.astimezone(timezone.utc).replace(microsecond=0)
    stamp = "%Y-%m-%dT%H:%M:%SZ"
    data, said = asked(call, traffic_query(zone, (until - timedelta(hours=24)).strftime(stamp),
                                           until.strftime(stamp)))
    if data is None:
        return [f"What was asked for could not be read: {said}"]
    found = (((data.get("viewer") or {}).get("zones") or [{}])[0]).get("asked") or []
    by_answer: Dict[str, int] = {}
    by_path: Dict[str, int] = {}
    for row in found:
        answer = str(row["dimensions"].get("cacheStatus") or "none").lower()
        by_answer[answer] = by_answer.get(answer, 0) + int(row["count"])
        if answer not in FROM_THE_EDGE:
            path = str(row["dimensions"].get("clientRequestPath") or "?")
            by_path[path] = by_path.get(path, 0) + int(row["count"])
    lines = ["How the edge answered, last 24 hours (the 500 largest groups): "
             + ", ".join(f"{name} {count:,}" for name, count in sorted(by_answer.items(), key=lambda item: -item[1])),
             "", "| Asked of Pages, not answered from the edge's cache | Requests | Runs the Worker |", "|---|---:|---|"]
    for path, count in sorted(by_path.items(), key=lambda item: -item[1])[:rows]:
        lines.append(f"| `{path}` | {count:,} | {'no (`_routes.json`)' if kept_from_the_worker(path, rules) else 'yes'} |")
    return lines


def fails_open(call: Call, account: str) -> Optional[bool]:
    """Whether the site goes on without its Worker once the day's requests are
    gone (static files still answer), or answers with an error. None: not said."""
    status, reply = call("GET", f"/accounts/{account}/pages/projects/{PROJECT}")
    production = ((reply.get("result") or {}).get("deployment_configs") or {}).get("production") or {}
    value = production.get("fail_open")
    return value if status == 200 and isinstance(value, bool) else None


def table(counts, dates: Sequence[date], now: datetime) -> List[str]:
    daily = totals(counts, dates)
    lines = ["| Day (UTC) | Requests | Of the day's 100,000 | By script |", "|---|---:|---:|---|"]
    for day in dates:
        scripts: Dict[str, int] = {}
        for by_day in counts.values():
            for name, count in by_day.get(day, {}).items():
                scripts[name] = scripts.get(name, 0) + count
        split = ", ".join(f"{name} {count:,}" for name, count in sorted(scripts.items(), key=lambda item: -item[1]))
        lines.append(f"| {day} | {daily[day]:,} | {daily[day] * 100 / ALLOWANCE:.1f}% | {split or 'none'} |")
    coming = pace(daily[dates[-1]], now)
    if coming is not None:
        lines += ["", f"Today so far, at {now.astimezone(timezone.utc):%H:%M} UTC; at this rate the day ends near {coming:,}."]
    return lines


def compose(why: Sequence[str], unread: Dict[str, str], body: Sequence[str]) -> str:
    """The issue's words: what is wrong first, then what was read."""
    lines = [MARKER]
    if unread:
        lines += ["The usage meter cannot read how many Worker requests the account has used, so nothing here warns "
                  f"before the day's {ALLOWANCE:,} are gone:", "",
                  *(f"- **{name}**: {said}" for name, said in unread.items()), "",
                  "The token in the `CLOUDFLARE_API_TOKEN` secret needs **Account → Account Analytics → Read** "
                  "(Cloudflare dashboard → My Profile → API Tokens → the token → Edit). For the list of addresses, "
                  "also **Zone → Analytics → Read** and **Zone → Zone → Read** on the site's zone.", ""]
    if why:
        lines += [f"Cloudflare's free plan runs the site's Worker {ALLOWANCE:,} times a day, midnight to midnight UTC. "
                  "Past that the Worker stops until the next day:", "", *(f"- {reason}" for reason in why), ""]
    lines += [*body, "",
              "What keeps an address from the Worker: `beta/README.md`, at `beta/_routes.json`. "
              "`tools/cloudflare_usage.py` reads this every three hours and closes this when the count can be read "
              "and a day stays under."]
    return "\n".join(lines)


def update(repo: str, why: Sequence[str], unread: Dict[str, str], body: Sequence[str]) -> None:
    """Open, reopen or close the one issue, and name the owner when it opens."""
    base = f"repos/{repo}/issues"
    ours = [row for row in api(f"{base}?state=all&creator=github-actions%5Bbot%5D&per_page=100")
            if row["title"] == TITLE and MARKER in (row.get("body") or "")]
    issue = ours[0] if ours else None
    if not why and not unread:
        if issue and issue["state"] == "open":
            api(f"{base}/{issue['number']}/comments", method="POST",
                data={"body": "The count is read again, and under the warning line."})
            api(f"{base}/{issue['number']}", method="PATCH", data={"state": "closed"})
        return
    text = compose(why, unread, body)
    if issue and issue["state"] == "open":
        if issue["body"] != text:
            api(f"{base}/{issue['number']}", method="PATCH", data={"body": text})
        return
    if issue:
        api(f"{base}/{issue['number']}", method="PATCH", data={"state": "open", "body": text})
    else:
        issue = api(base, method="POST", data={"title": TITLE, "body": text})
    said = "; ".join(why) if why else "the usage meter cannot read Cloudflare's count"
    api(f"{base}/{issue['number']}/comments", method="POST",
        data={"body": f"@{repo.split('/')[0]}: {said}. The list above has the rest."})


def main(argv: Optional[Sequence[str]] = None, *, now: Optional[datetime] = None,
         call: Optional[Call] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repo", default=_common.repository_slug())
    parser.add_argument("--days", type=int, default=7, help="how many days to list (default: %(default)s)")
    parser.add_argument("--warn-at", type=int, default=50,
                        help="percent of the day's allowance at which the owner is told (default: %(default)s)")
    parser.add_argument("--dry-run", action="store_true", help="read and print, touch no issue")
    args = parser.parse_args(argv)
    token = os.environ.get("CLOUDFLARE_API_TOKEN", "").strip()
    account = os.environ.get("CLOUDFLARE_ACCOUNT_ID", "").strip()
    if not token or not re.fullmatch(r"[0-9a-f]{32}", account):
        print("CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID are not both set: nothing is read.")
        return 0
    now = now or datetime.now(timezone.utc)
    call = call or cloudflare(token)
    dates = days(now, max(2, args.days))
    counts, unread = read(call, account, dates)
    body: List[str] = []
    why: List[str] = []
    if counts:
        body += table(counts, dates, now)
        # A count that is only half read is no reason to call a day quiet, and
        # is reason enough to call it loud.
        why = too_many(totals(counts, dates), now, args.warn_at)
    open_ = fails_open(call, account)
    body += ["", "When the day's requests are gone the site "
             + {True: "goes on without its Worker: Pages answers with the files alone (fail open).",
                False: "answers with an error page until midnight UTC (fail closed).",
                None: "does what its Pages setting says, which this token could not read."}[open_],
             "", *traffic(call, now, excluded())]
    for name, said in unread.items():
        print(f"::warning title=Cloudflare's count of {name} could not be read::{said}")
    for reason in why:
        print(f"::warning title=The day's free Worker requests::{reason}")
    text = "\n".join(body)
    print(text)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as out:
            out.write(text + "\n")
    if not args.dry_run:
        update(args.repo, why, unread, body)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
