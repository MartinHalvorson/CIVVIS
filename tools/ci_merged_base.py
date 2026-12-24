#!/usr/bin/env python3
"""Name the commit of `main` that a pull request's checks really run against.

GitHub checks a pull request out as a merge commit of its own making: the
pull request's head merged into `main`. The first parent of that commit is
the `main` it was merged with, and the tree under test differs from that
commit by the pull request's changes and by nothing else.

The event's payload names a base commit too, `pull_request.base.sha`, and
the gates used to compare against that one on the assumption that the two
are the same commit. They are not always. The payload lags: when `main`
moves shortly before a push, the merge is built on the new tip while the
payload still names the old one. Over 150 `paired-cost` runs on 2026-12-13
the two differed in 28.

Comparing against the payload's commit then counts what other pull requests
merged in between as this pull request's work:

- `paired-cost` races "old main" against "new main plus this change", so a
  cost or a saving somebody else merged is reported as this change's;
- a change to documentation is measured, or sent through the whole Rust
  suite, because somebody else's Rust landed a minute earlier.

    python3 tools/ci_merged_base.py --event-base SHA --event-head SHA

prints the commit to compare `HEAD` against. It is the first parent of
`HEAD` when `HEAD` is that merge commit, and the event's base otherwise.

    python3 tools/ci_merged_base.py --notice --event-head SHA

says the same thing where it can be read back afterwards. It prints the
workflow command that pins a notice titled `tested-main` to the job, with
that first parent as its text, and `civvis_collab.py ship` reads the notice
to learn how far `main` has moved since a run began. The gate's `scope` job
runs it: every job of a run checks out the same commit, and that one is over
in seconds, which is when GitHub attaches a job's notices. It prints the notice
only when `HEAD` is that merge commit: a run that cannot say exactly which
`main` it tested says nothing, and `ship` treats nothing as "merge `main`
and test again".

"Is that merge commit" is checked, not assumed: `HEAD` must have exactly two
parents and the second must be the pull request's head. A workflow that
checks out the head itself would otherwise be read wrongly on the day the
head is the routine "merge `origin/main` before ready" commit, whose first
parent is the branch and whose difference from it is `main`'s changes rather
than the pull request's. Falling back to the event's base is the safe
direction: that comparison can only see more changed paths, never fewer.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

SHA = re.compile(r"[0-9a-f]{40}")


def parents_in(commit: bytes) -> list[str]:
    """The parents a raw commit object records, in order."""
    header = commit.split(b"\n\n", 1)[0]
    return [
        line.split(b" ", 1)[1].strip().decode("ascii")
        for line in header.split(b"\n")
        # A signature's continuation lines begin with a space, so only a
        # real header can start with the word.
        if line.startswith(b"parent ")
    ]


def parents(repo: Path, revision: str = "HEAD") -> list[str]:
    """The parents the commit object itself records.

    Read from the object and not asked of `git rev-parse HEAD^1`: the gates
    check out one commit deep, and in a shallow repository Git answers every
    ancestry question as if that commit had no parents at all.
    """
    raw = subprocess.run(
        ["git", "-C", str(repo), "cat-file", "commit", revision],
        check=True, capture_output=True,
    ).stdout
    return parents_in(raw)


#: The title of the notice `--notice` pins to the job. `civvis_collab.py`
#: looks for it by this name (`TESTED_MAIN_NOTICE` there; a test holds the
#: two together).
NOTICE = "tested-main"


def tested_main(recorded: list[str], event_head: str) -> str | None:
    """The `main` under test, when the checkout is the pull request's merge.

    ``None`` for anything else: the head itself, a merge of some other pair,
    an ordinary commit.
    """
    if len(recorded) == 2 and recorded[1] == event_head:
        return recorded[0]
    return None


def merged_base(recorded: list[str], event_base: str, event_head: str) -> str:
    """The commit to compare the checked-out commit against."""
    return tested_main(recorded, event_head) or event_base


def notice(recorded: list[str], event_head: str) -> str | None:
    """The workflow command that records the `main` under test on the job."""
    tested = tested_main(recorded, event_head)
    if tested is None or not SHA.fullmatch(tested):
        return None
    return f"::notice title={NOTICE}::{tested}"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n", 1)[0])
    parser.add_argument("--event-base",
                        help="pull_request.base.sha from the event payload")
    parser.add_argument("--event-head", required=True,
                        help="pull_request.head.sha from the event payload")
    parser.add_argument("--notice", action="store_true",
                        help="record the main under test on the job, for "
                             "`ship` to read back, instead of printing a base")
    parser.add_argument("--repo", type=Path, default=Path("."))
    args = parser.parse_args(argv)
    if not args.notice and args.event_base is None:
        parser.error("--event-base is required")
    for name, value in (("--event-base", args.event_base),
                        ("--event-head", args.event_head)):
        if value is not None and not SHA.fullmatch(value):
            parser.error(f"{name} must be a full commit id, got {value!r}")

    if args.notice:
        command = notice(parents(args.repo), args.event_head)
        if command is None:
            print("this checkout is not the pull request merged with main; "
                  "nothing to record")
        else:
            print(command)
        return 0

    base = merged_base(parents(args.repo), args.event_base, args.event_head)
    if base != args.event_base:
        print(f"main moved: the event names {args.event_base} as the base, "
              f"and this pull request is merged with {base}",
              file=sys.stderr)
    print(base)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
