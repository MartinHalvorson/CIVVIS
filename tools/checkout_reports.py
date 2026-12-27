#!/usr/bin/env python3
"""Bring the evidence a job reads into a checkout that left it out.

A batch of self-play publishes a report every 50 minutes. On 2026-12-24 there
were 231 of them under `docs/gene_screens/`, 1.1 GB of the 2 GB a checkout
wrote, growing by 100 MB a day, and the tooling opens 23. The compressed
archives of `docs/eval/` were another 557 MB, and on a pull request it opens
none. The compressed recordings under `docs/gene_screens/` and
`docs/performance/` weighed another 55 MB on 2026-12-27.
`repository-ratchets` runs this before the tooling tests to recover

* those `docs/gene_ledger.json` names, which `genes.py` holds the ledger to;
* the newest that hold the evidence rule's games (`tools/evidence_floor.py`)
  and a quarter over; the fires gate starts at the first of them;
* any a script of `tools/` names, tests included;
* any the pull request changes (`CIVVIS_CHANGED_FILES`), so that no check
  passes a file it could not see.

The list is a saving and not a promise: the two readers that go back through
the evidence as far as they need, the fires gate and the evidence rule, bring
what else they come to before they give an answer that an absent file could
change. On a checkout with everything in it this does nothing. A file deleted
by hand is not one the checkout left out, and is never brought back.

Usage:
    python3 tools/checkout_reports.py          # what the jobs read
    python3 tools/checkout_reports.py --all    # everything left out
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path
from typing import Iterable

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
import evidence_floor  # noqa: E402

FOLDER = "docs/gene_screens"
ARCHIVES = "docs/eval"
PERFORMANCE = "docs/performance"
EVIDENCE = (FOLDER, ARCHIVES, PERFORMANCE)
COMPRESSED = (f"/{ARCHIVES}/**/*.xz", f"/{ARCHIVES}/**/*.gz", f"/{FOLDER}/**/*.gz", f"/{PERFORMANCE}/**/*.gz")
LEFT_OUT = (f"/{FOLDER}/*-standard-continuous-*.json", *COMPRESSED)
#: Seats a game has, for the games a report's name gives in seats.
SEATS = 6
_SEATS = re.compile(r"-(\d+)-total-seats-")


def _git(root: Path, *args: str, **kwargs) -> bytes:
    return subprocess.run(["git", "-C", str(root), *args], check=True, stdout=subprocess.PIPE, **kwargs).stdout


def left_out(root: Path = ROOT, *folders: str) -> list[str]:
    """The files marked skip-worktree under the given folders.
    With no folders the evidence readers want only the JSON reports.
    Compressed recordings are fetched by name when a check needs one.
    """
    try:
        told = _git(root, "ls-files", "-t", "-z", "--", *(folders or (FOLDER,)), stderr=subprocess.DEVNULL)
    except (OSError, subprocess.CalledProcessError):
        return []
    return sorted(entry[2:] for entry in told.decode().split("\0")
                  if entry.startswith("S ") and (folders or entry.endswith(".json")))


def needed(absent: Iterable[str], root: Path = ROOT, changed: str | None = None) -> list[str]:
    """Those of `absent` that a check of `tools/` reads."""
    absent = set(absent)
    if not absent:
        return []
    ledger = json.loads((root / "docs" / "gene_ledger.json").read_text(encoding="utf-8"))
    wanted = {entry.get("path") for group in ("sources", "reporting_batches") for entry in ledger.get(group, [])}
    # Counted over the ones already here too, or a second run would go on back.
    tracked = _git(root, "ls-files", "-z", "--", FOLDER).decode().split("\0")
    seats = 0
    for _, path in sorted(((found.group(1), path) for path in tracked
                           if (found := evidence_floor.BATCH_START.search(path))), reverse=True):
        if seats >= evidence_floor.WINDOW_GAMES * SEATS * 5 / 4:
            break
        wanted.add(path)
        played = _SEATS.search(path)
        seats += int(played.group(1)) if played else 0
    named = set()
    for script in (root / "tools").rglob("*.py"):
        text = script.read_text(encoding="utf-8", errors="replace")
        if "-standard-continuous-" in text or ".gz" in text:
            named.update(re.findall(r"(?<![\w.-])[\w.-]+(?:-standard-continuous-[\w.-]+\.json|\.gz\b)", text))
    wanted |= {path for path in absent if path.rsplit("/", 1)[-1] in named}
    listing = os.environ.get("CIVVIS_CHANGED_FILES", "") if changed is None else changed
    if listing:
        wanted |= set(Path(listing).read_text(encoding="utf-8", errors="surrogateescape").split("\0"))
    return sorted(wanted & absent)


def bring(root: Path, paths: list[str]) -> None:
    """Check `paths` out, all in one fetch when their contents are not here.
    `paths` are files `left_out` named, so only a sparse checkout is changed."""
    if not paths:
        return
    _git(root, "config", "core.sparseCheckoutCone", "false")
    _git(root, "sparse-checkout", "add", "--stdin",
         input="".join(f"/{path}\n" for path in paths).encode())
    still = set(paths) & set(left_out(root, *EVIDENCE))
    if still:
        raise SystemExit(f"git left out {len(still)} file(s) it was asked for, the first {min(still)}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--all", action="store_true", help="everything this checkout left out")
    args = parser.parse_args()
    absent = left_out(ROOT, *EVIDENCE)
    paths = absent if args.all else needed(absent)
    bring(ROOT, paths)
    print(f"{len(paths)} of the {len(absent)} files this checkout left out are here now")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
