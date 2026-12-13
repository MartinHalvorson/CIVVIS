#!/usr/bin/env python3
"""Rewrite closed pull requests, closed issues and their comments so that
what a reader is shown names nobody.

The tree has been held clean since 2026-12-11 by
`tools/test_no_personal_information.py`, which reads tracked files. A pull
request's title and description are not tracked files, and nothing read them:
on 2026-12-12 the check refused the description of 4,519 of the 7,025 closed
pull requests. Most quote a machine ID from when one could be built from a
person's name; 1,443 hold more than that (a computer's name, a home directory,
this repository's address on GitHub, which spells its owner).

Each record the check refuses is put through the rewrite the reports use
(`_common.public_text`), after a link to a page of this repository has become
the same page under `civvis.ai/github`, which forwards there. A record the
check accepts is not touched.

Open pull requests and open issues are left alone, and so are comments on
them: that text belongs to whoever is working there, and the policy checks
read it. They are reached the first run after they close.

    public_records_scrub.py --dry-run
    public_records_scrub.py --limit 600

It is run by a workflow, with the workflow's own token, for a reason: an edit
made with that token starts no workflow. Made by an account, each edit of a
pull request starts the two checks that listen for `edited`, on pull requests
that closed months ago.

What it cannot change: a pull request's branch name and author, the text
GitHub keeps in an edit's history, and the commit on `main` that carries the
same description.

Prints counts, never the text. Exit 1 when the records cannot be listed; an
edit GitHub refuses is counted and the run goes on.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import time
from pathlib import Path
from typing import Any, Callable, Dict, Iterable, Iterator, List, Optional, Sequence, Set, Tuple

sys.path.insert(0, str(Path(__file__).resolve().parent))
import _common  # noqa: E402

#: Edits in one run. The workflow's token is allowed 1,000 requests an hour
#: for the whole repository, and the other workflows live on the same 1,000.
LIMIT = 600
PAUSE_SECONDS = 1.0

#: (kind, the number or id it is edited by, the fields that hold text)
Record = Tuple[str, int, Dict[str, str]]

_MENTION = re.compile(r"(?<![\w`/.@-])@([A-Za-z0-9][A-Za-z0-9-]*)")

PULL_REQUESTS = """
query($owner: String!, $name: String!, $cursor: String) {
  repository(owner: $owner, name: $name) {
    pullRequests(first: 100, after: $cursor, states: [CLOSED, MERGED],
                 orderBy: {field: CREATED_AT, direction: ASC}) {
      pageInfo { hasNextPage endCursor }
      nodes { number title body }
    }
  }
}"""

ISSUES = """
query($owner: String!, $name: String!, $cursor: String) {
  repository(owner: $owner, name: $name) {
    issues(first: 100, after: $cursor, states: [CLOSED],
           orderBy: {field: CREATED_AT, direction: ASC}) {
      pageInfo { hasNextPage endCursor }
      nodes { number title body }
    }
  }
}"""


def names_somebody(text: str) -> bool:
    import test_no_personal_information as rules

    return any(True for _ in rules.findings(text.encode("utf-8")))


def own_pages(slug: str) -> "re.Pattern[str]":
    """A link to a page of this repository on GitHub, up to the page's path."""
    return re.compile(r"https?://(?:www\.)?github\.com/" + re.escape(slug) + r"(?=[/?#\s)>\]\"'`.,;:!*|]|$)",
                      re.IGNORECASE)


def public(text: str, slug: str) -> str:
    """`text` as it may be shown: this repository's pages linked through the
    site, the names rewritten, and no mention the rewrite itself made.

    The last matters because a stand-in can be somebody's account: turning
    `@a-persons-handle` into `@some-other-word` would notify whoever holds
    that other name. A mention that was not in the text before loses its `@`.
    """
    linked = own_pages(slug).sub(_common.SOURCE_URL, text) if slug else text
    rewritten = _common.public_text(linked)
    before = {name.lower() for name in _MENTION.findall(text)}
    return _MENTION.sub(lambda m: m.group(0) if m.group(1).lower() in before else m.group(1), rewritten)


class GitHub:
    """The calls the scrub makes, through `gh` and whatever token it holds."""

    def __init__(self, slug: str):
        self.slug = slug
        self.owner, _, self.name = slug.partition("/")

    def _run(self, *arguments: str, data: Optional[Dict[str, Any]] = None) -> Any:
        done = subprocess.run(
            ("gh", "api") + arguments + (("--input", "-") if data is not None else ()),
            input=json.dumps(data) if data is not None else None,
            capture_output=True, text=True, check=True,
        )
        return json.loads(done.stdout) if done.stdout.strip() else None

    def _connection(self, query: str, field: str) -> Iterator[Dict[str, Any]]:
        cursor = None
        while True:
            arguments = ["graphql", "-f", f"query={query}", "-f", f"owner={self.owner}", "-f", f"name={self.name}"]
            if cursor:
                arguments += ["-f", f"cursor={cursor}"]
            page = self._run(*arguments)["data"]["repository"][field]
            yield from page["nodes"]
            if not page["pageInfo"]["hasNextPage"]:
                return
            cursor = page["pageInfo"]["endCursor"]

    def records(self) -> Iterator[Record]:
        for node in self._connection(PULL_REQUESTS, "pullRequests"):
            yield "pull request", int(node["number"]), {"title": node["title"] or "", "body": node["body"] or ""}
        for node in self._connection(ISSUES, "issues"):
            yield "issue", int(node["number"]), {"title": node["title"] or "", "body": node["body"] or ""}
        still_open = {int(item["number"]) for page in self._run(
            "--paginate", "--slurp", f"repos/{self.slug}/issues?state=open&per_page=100") for item in page}
        for page in self._run("--paginate", "--slurp", f"repos/{self.slug}/issues/comments?per_page=100"):
            for comment in page:
                parent = str(comment.get("issue_url") or "").rsplit("/", 1)[-1]
                if parent.isdigit() and int(parent) in still_open:
                    continue
                yield "comment", int(comment["id"]), {"body": comment.get("body") or ""}

    def edit(self, kind: str, number: int, fields: Dict[str, str]) -> None:
        path = {"pull request": f"repos/{self.slug}/pulls/{number}",
                "issue": f"repos/{self.slug}/issues/{number}",
                "comment": f"repos/{self.slug}/issues/comments/{number}"}[kind]
        self._run("--method", "PATCH", path, data=fields)


def scrub(records: Iterable[Record], edit: Callable[[str, int, Dict[str, str]], None], *, slug: str,
          dry_run: bool, limit: int = LIMIT, pause: float = PAUSE_SECONDS,
          say: Callable[[str], None] = print) -> Dict[str, Dict[str, int]]:
    """Rewrite what the check refuses; the counts, by kind of record."""
    counts: Dict[str, Dict[str, int]] = {}
    edits = 0
    for kind, number, fields in records:
        tally = counts.setdefault(kind, {"read": 0, "named": 0, "rewritten": 0, "still named": 0,
                                         "refused by GitHub": 0, "left for the next run": 0})
        tally["read"] += 1
        if not names_somebody("\n".join(fields.values())):
            continue
        tally["named"] += 1
        changed = {key: public(value, slug) for key, value in fields.items()}
        changed = {key: value for key, value in changed.items() if value != fields[key]}
        if not changed or names_somebody("\n".join({**fields, **changed}.values())):
            # The rewrite does not know this name. Editing would leave the
            # record refused and spend an edit on every run after this one.
            tally["still named"] += 1
            continue
        if dry_run:
            tally["rewritten"] += 1
            continue
        if edits >= limit:
            tally["left for the next run"] += 1
            continue
        edits += 1
        try:
            edit(kind, number, changed)
            tally["rewritten"] += 1
        except (subprocess.CalledProcessError, OSError):
            tally["refused by GitHub"] += 1
        if pause:
            time.sleep(pause)
    for kind, tally in counts.items():
        say(f"{kind}s: " + ", ".join(f"{count} {label}" for label, count in tally.items() if count or label == "read"))
    if dry_run:
        say("dry run: nothing edited")
    return counts


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--limit", type=int, default=LIMIT, help=f"edit at most this many records (default {LIMIT})")
    parser.add_argument("--dry-run", action="store_true", help="count, edit nothing")
    args = parser.parse_args(argv)
    slug = _common.repository_slug()
    if not slug:
        print("::error::could not tell which repository this is; nothing edited")
        return 1
    github = GitHub(slug)
    try:
        scrub(github.records(), github.edit, slug=slug, dry_run=args.dry_run, limit=args.limit)
    except (subprocess.CalledProcessError, OSError, ValueError, KeyError, TypeError) as error:
        print(f"::error::could not list the records ({type(error).__name__}); the run stopped there")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
