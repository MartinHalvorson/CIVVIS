#!/usr/bin/env python3
"""Lean ledger publish for a hotspot host (operator goal 2026-12-09).

Runs `civ6_ladder.publish_run` UNCHANGED except for its git calls:

- the ledger is fetched into refs/lean/ledger. The harness's own tracking ref
  refs/remotes/origin/ledger carries a .lock file on this host, so the
  automatic publish at the end of every game segment fails fast (the summary
  stays on disk, "publish can be retried later") instead of downloading;
- ~/CIVVIS is a blob:none partial clone of origin, so the ledger fetch is
  commits and trees only. `write-tree` gets --missing-ok (adding one run never
  needs the ledger's other ~30 GB of blobs, but write-tree would lazily fetch
  every one of them to check they exist), and every git call except `show` /
  `cat-file` (the 2.7 MB results.jsonl and any summary lacking a results line)
  runs with GIT_NO_LAZY_FETCH=1, so nothing else can start a download.

Usage: civvis-lean-publish.py [TAG ...]
  no TAG: every civvis-t11-* run under ~/civvis-civ6-runs/control with a
  summary.json, oldest first (publish_run answers "already" for one on the
  branch).
"""
import os
import sys
from pathlib import Path

sys.path.insert(0, os.path.expanduser("~/CIVVIS/tools"))
import civ6_ladder as L  # noqa: E402

RUNS = Path.home() / "civvis-civ6-runs" / "control"
HARNESS_REF = "refs/remotes/origin/ledger"
LEAN_REF = "refs/lean/ledger"
LAZY_OK = {"show", "cat-file"}
_orig_git = L._git


def lean_git(repo, *args, env=None, check=True, stdin=None, **more):
    args = [a.replace(HARNESS_REF, LEAN_REF) if isinstance(a, str) else a for a in args]
    if args and args[0] == "write-tree":
        args.insert(1, "--missing-ok")
    env = dict(env or {})
    if not args or args[0] not in LAZY_OK:
        env["GIT_NO_LAZY_FETCH"] = "1"
    return _orig_git(repo, *args, env=env, check=check, stdin=stdin, **more)  # e.g. timeout (12-12)


L._git = lean_git


def main(argv):
    tags = argv or sorted(p.parent.name for p in RUNS.glob("civvis-t11-*/summary.json"))
    bad = 0
    for tag in tags:
        try:
            print(tag, L.publish_run(tag, RUNS), flush=True)
        except Exception as exc:  # noqa: BLE001 - report and go on
            bad += 1
            print(tag, "FAILED", str(exc)[:300], flush=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
