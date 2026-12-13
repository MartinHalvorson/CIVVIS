#!/usr/bin/env python3
"""Publish finished games whose publish failed (2026-12-13, Elo goal).

The conductor moves its stamp before it publishes, so a run whose publish fails
(a ledger fetch in flight, no network) is never tried again. The keeper's
10-minute tick runs this: every civvis-t11/t12 summary older than 15 minutes and
younger than 3 days that the local ledger ref does not hold goes to
~/civvis-lean-publish.py again (publish_run answers "already" for one that is
there). Prints nothing when there is nothing to do.
"""
import os
import re
import subprocess
import time
from pathlib import Path

HOME = Path.home()
RUNS = HOME / "civvis-civ6-runs" / "control"
TAG = re.compile(r"civvis-t1[12]-\d{8}T\d{6}Z(?:-cont\d+)?")
now = time.time()
late = [
    p.parent.name
    for p in sorted(RUNS.glob("civvis-t1[12]-*/summary.json"))
    if 900 < now - p.stat().st_mtime < 3 * 86400 and TAG.fullmatch(p.parent.name)
]
if late:
    names = subprocess.run(
        ["git", "-C", str(HOME / "CIVVIS"), "ls-tree", "-r", "--name-only", "refs/lean/ledger"],
        capture_output=True, text=True, check=True, env={**os.environ, "GIT_NO_LAZY_FETCH": "1"},
    ).stdout
    held = set(TAG.findall(names))
    missing = [t for t in late if t not in held]
    busy = subprocess.run(["pgrep", "-f", "civvis-lean-publish.py"], capture_output=True).returncode == 0
    if missing and not busy:
        done = subprocess.run(
            ["python3", str(HOME / "civvis-lean-publish.py"), *missing], capture_output=True, text=True
        )
        stamp = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
        print(stamp, "republish:", " ".join((done.stdout + done.stderr).split())[:600], flush=True)
