#!/usr/bin/env python3
"""Certify GitHub's planner pages for a checkout whose scripts changed after GitHub tested them.

    python3 tools/workshop_retest.py RUN --checkout FOLDER

The Workshop item carries the pages of a manual wasm-qualify run of main, because that run
also compared them with the site. `workshop_planner.py --from-run` accepts them only at the run's
own commit. When a release branch then changes a script that belongs to the planner's inputs but
is not compiled into the pages, their certificate no longer fits. GitHub keeps pages for main
alone, and another system makes other pages from the same sources: on 2026-12-31 a Mac with
GitHub's versions of rustc and Binaryen made a module with 6 functions fewer.

FOLDER is a checkout of the run's commit. The official import runs there. Every input of the planner
must be the same there and here, except SCRIPTS. Then the recordings are played again here with
GitHub's pages, against the native engine and the Wasm built from this checkout. The orders must
also be the ones GitHub got. Only then does this checkout have a certificate."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import subprocess
import sys

import workshop_planner as planner

#: Inputs of the certificate that no page is made from. This one is a part of the controller, which
#: every release puts together from its own source (`civ6_control/solo.py`).
SCRIPTS = frozenset({"tools/civ6_control/mod/CivvisSoloEmbedded.lua"})

# Each checkout names its own inputs with its own code. The last line is [source_id, {file: fingerprint}].
INPUTS = """
import json, workshop_planner as planner
whole, seen = planner.fingerprint, {}
def note(files):
    seen.update({file.relative_to(planner.ROOT).as_posix(): whole([file]) for file in files})
    return whole(files)
planner.fingerprint = note
print(json.dumps([planner.source_id(), seen]))
"""


def inputs(checkout: Path) -> tuple[str, dict[str, str]]:
    told = subprocess.run([sys.executable, "-c", INPUTS], cwd=checkout / "tools", stdout=subprocess.PIPE, check=True)
    source, files = json.loads(told.stdout.splitlines()[-1])
    return source, files


def qualified(run: int, checkout: Path) -> tuple[dict[str, str], dict]:
    """GitHub's pages and their report, if this checkout differs from the run's commit in SCRIPTS alone."""
    if checkout.resolve() == planner.ROOT.resolve():
        raise ValueError("at the run's own commit use workshop_planner.py --from-run")
    subprocess.run([sys.executable, "tools/workshop_planner.py", "--from-run", str(run)], cwd=checkout,
                   stdout=subprocess.DEVNULL, check=True)
    source, then = inputs(checkout)
    _, now = inputs(planner.ROOT)
    if other := sorted(name for name in then.keys() | now.keys()
                       if then.get(name) != now.get(name) and name not in SCRIPTS):
        raise ValueError(f"{len(other)} inputs of the pages changed since run {run}: {', '.join(other[:5])}")
    found = planner.read_cache(checkout / "target/workshop-planner.zip", source)
    if found is None:
        raise ValueError(f"the import of run {run} left no certificate in {checkout}")
    if found[1]["shared_sha256"] != planner.workshop_sources.local():
        raise ValueError("the sources shared with the site changed")
    return found


def decisions(report: dict) -> dict:
    """What the recordings showed, without the memory a process happened to take."""
    return {kind: {game: {name: {k: v for k, v in row.items() if k != "memory_bytes"} for name, row in rows.items()}
                   for game, rows in report[kind].items()} for kind in ("replay", "live_replay")}


def retest(pages: dict[str, str], report: dict, *, jobs: int = 2) -> dict:
    """The build and all its tests as always. Only the pages are GitHub's and not the ones translated here."""
    def given(_wasm: Path, directory: Path, roster: dict[str, str]) -> tuple[dict, dict]:
        if roster != report["roster"]:
            raise ValueError("the engine built here has other strategies than GitHub's pages")
        for name, source in pages.items():
            (directory / name).write_bytes(source.encode())
        return pages, {**{k: report[k] for k in ("sha256", "roster", "shared_sha256", "search_helpers")}, "replay": {}}

    translate, planner._translate = planner._translate, given
    try:
        _, tested = planner.certified(jobs=jobs, refresh=True)
    finally:
        planner._translate = translate
    if decisions(tested) != decisions(report):
        planner.CACHE.unlink()
        raise ValueError("the same pages gave other orders than on GitHub")
    return tested


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("run", type=int, help="the manual wasm-qualify run of main")
    ap.add_argument("--checkout", type=Path, required=True, help="a checkout of that run's commit")
    ap.add_argument("--jobs", type=int, default=2)
    args = ap.parse_args()
    print(json.dumps(retest(*qualified(args.run, args.checkout), jobs=args.jobs), indent=2))
