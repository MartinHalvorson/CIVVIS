#!/usr/bin/env python3
"""Classify a pull-request diff for CIVVIS's fast validation lane.

Documentation, repository tooling, site files and a few named workflows
can omit Rust compilation. Every unknown path runs the full suite until
it is shown to leave the Rust artifact unchanged.

The workflow consumes the one-line output through ``GITHUB_OUTPUT``:

    git diff --name-only -z BASE...HEAD | python3 tools/ci_scope.py --paths0
"""

from __future__ import annotations

import argparse
import posixpath
import re
import sys
from collections.abc import Iterable
from pathlib import Path


# The tooling suite in repository-ratchets covers every ``tools/test_*.py``
# file, and that job still runs the repository-integrity ratchets for this
# lane.  These are therefore safe *candidates* for omitting only Rust's clean
# compilation and nextest run.  Everything outside this small set is fail-closed
# into the Rust suite.
#
# ``beta/`` is the published site: its pages, the scripts that fill them and
# their tests, which `published-build` runs on every pull request, this lane
# or not (`beta/run_tests.py`). Until 2026-12-23 a word on a page ran the
# Rust suite, 1,530 s of runner time, because tests of the server read the
# pages; what they held is in `beta/site_pages_test.py` now.
FAST_PREFIXES = ("docs/", "tools/", "beta/")

# The three files of ``beta/`` that Rust still reads: the shim, which stands in
# for the server in the browser, the router, and the words for the AI's genes,
# which the engine is built with. `tools/test_ci_scope_site.py`
# reads every Rust source and fails unless this is exactly that list.
SITE_FILES_RUST_READS = frozenset(("beta/_worker.js", "beta/rule_words.json", "beta/shim.js"))

# The records the site's charts are drawn from that are kept in the tree. The
# rest of ``data/`` is the game's rules and the engine's own files, so each
# folder and file is spelled out. The same test fails when a Rust source
# names one.
SITE_DATA = ("data/interpretability/", "data/performance/", "data/research/")
SITE_DATA_FILES = frozenset(("data/chronology.json", "data/tournaments.json"))

# A release or queue update can change what it checks out or uploads without
# changing the engine. The tooling, site and mod checks still run. Keep these
# exact paths visible to the Rust input audit in test_ci_scope.py. The gate
# workflows themselves and new workflows still get the full suite.
RELEASE_AND_QUEUE_WORKFLOWS = frozenset((
    ".github/workflows/hotseat-bundle.yml",
    ".github/workflows/pr-triage-timer.yml",
    ".github/workflows/release-auto-daily.yml",
    ".github/workflows/release.yml",
    ".github/workflows/to-prod-auto-6h.yml",
    ".github/workflows/to-prod-manual-only.yml",
    ".github/workflows/to-test-auto-30.yml",
))

# ★ A workflow that exists to measure something on a runner, on a draft pull
# request that is closed with its figures and never merged
# (`docs/VERSION_CONTROL.md`, "An experiment on a runner"). Every push to one
# started the whole Rust suite. That cost 12.8 runner-hours across eleven pull requests
# of 2026-12-13, an afternoon the account's forty runners were all taken. A workflow
# file of its own cannot change the Rust artifact or any other workflow, and
# `tools/test_ci_scope.py` fails on a tree that holds one, so such a pull
# request cannot merge: there is nothing here for the Rust suite to protect.
# One file name, spelled out; any other change in the same pull request still
# decides for itself.
EXPERIMENT_WORKFLOW = re.compile(r"\.github/workflows/exp-[a-z0-9]+(?:-[a-z0-9]+)*\.yml")


# ★ FAST BY ITS FOLDER, AND READ BY RUST ALL THE SAME. The two prefixes above
# say "documentation and tooling cannot change the Rust artifact", and for
# these files that is not so: a Rust source takes each of them in whole
# (`include_str!`) or opens it by name. Four are in the engine itself
# (`tools/civ6_control/vocab.json` is the vocabulary `src/mirror.rs` is built
# with, `docs/gene_ledger.json`, `GENE_HEURISTIC_RANKING.md` and the words
# for it in `beta/rule_words.json` are compiled into the library); the rest are held to something by a Rust test. A pull
# request that changed only one of them skipped the Rust suite, so nothing
# built the engine with it and no test that reads it ran before the merge:
# the first to say so would have been `main`, where every pull request is
# then tested against a tree that fails. Of the 400 pull requests merged from
# 2026-12-14 to 12-16, thirty took the fast lane, and six of those changed
# `CivvisControlAgent.lua`, which a test of `civvis_orders` reads.
#
# Spelled out, like everything else here: the job that asks has the list of
# changed paths and not the tree. `tools/test_ci_scope.py` reads every Rust
# source for the fast-lane files it names and fails unless this is exactly
# that list, so a new `include_str!` of a document adds its line in the same
# pull request, and a file nothing reads any more loses it.
READ_BY_RUST = frozenset((
    "GENE_HEURISTIC_RANKING.md",
    "beta/rule_words.json",
    "docs/AI_GUIDE.md",
    "docs/ASSAULT_FORECAST.md",
    "docs/HOST_ENEMY_MODEL.md",
    "docs/SIM_DEBUGGER.md",
    "docs/SPECTATOR_DEPLOY.md",
    "docs/civ6_ladder.json",
    "docs/core_state_classes.json",
    "docs/eval/2026-11-05-same-turn-wall-handoff.native.json",
    "docs/gene_ledger.json",
    "tools/civ6_control/mod/CivvisControlAgent.lua",
    "tools/civ6_control/vocab.json",
    "tools/civ6_unit_flag_plates.py",
    "tools/civ6_unit_glyphs.py",
    "tools/fixtures/native_repair_postconditions.json",
    "tools/victory_clock_fit/clock_model.json",
))


def is_fast_path(path: str) -> bool:
    """Whether ``path`` is eligible to omit Rust compilation: fast by its
    folder, and not a file Rust reads."""
    return fast_by_its_folder(path) and posixpath.normpath(path.replace("\\", "/")) not in READ_BY_RUST


def fast_by_its_folder(path: str) -> bool:
    """Whether the folder or exact filename makes ``path`` a fast-lane candidate.

    Git itself produces normalized relative paths, but reject malformed input
    here as well: this classifier protects a merge gate and must never turn an
    unexpected path spelling into a fast-lane decision.
    """
    normalized = path.replace("\\", "/")
    if (
        not normalized
        or normalized.startswith("/")
        or normalized.startswith("../")
        or "/../" in normalized
        or normalized.endswith("/..")
        or "\0" in normalized  # two paths read as one: a NUL-delimited list read as lines
    ):
        return False
    if normalized.startswith(FAST_PREFIXES):
        return posixpath.normpath(normalized) not in SITE_FILES_RUST_READS
    # Only as Git spells it: `data/research/../rules.json` is refused above.
    if normalized.startswith(SITE_DATA) or normalized in SITE_DATA_FILES:
        return normalized.endswith(".json")
    if path in RELEASE_AND_QUEUE_WORKFLOWS or EXPERIMENT_WORKFLOW.fullmatch(normalized):
        return True
    return "/" not in normalized and normalized.endswith(".md")


def requires_rust_gate(paths: Iterable[str]) -> bool:
    """Return whether any changed path requires the full Rust suite.

    An empty or malformed file list is not evidence that Rust is irrelevant.
    Treat it as full scope rather than letting an Actions checkout, git diff,
    or future workflow edit accidentally convert a real change into a bypass.
    """
    changed = list(paths)
    return not changed or any(not is_fast_path(path) for path in changed)


#: Where the Rust that cargo builds is kept.
RUST_FOLDERS = ("src", "crates", "tests", "benches", "examples")


def rust_code(root: Path) -> str:
    """Every line of Rust under `root` that is not a comment."""
    sources = [root / "build.rs"]
    for folder in RUST_FOLDERS:
        sources += sorted((root / folder).rglob("*.rs"))
    return "\n".join(
        line
        for source in sources
        if source.is_file()
        for line in source.read_text(encoding="utf-8", errors="replace").splitlines()
        if not line.lstrip().startswith("//")
    )


def named_in_rust(paths: Iterable[str], root: Path) -> list[str]:
    """The paths that some line of Rust under `root` spells out.

    A file Rust compiles in (`include_str!("../../docs/gene_ledger.json")`)
    or a test opens is named by its path from the root, whatever folder it is
    in, so a change to it is a change to what Rust sees. A mention in a
    comment is not one. A push to `main` is held to this and a pull request
    is not: on a push nothing after it looks again until the next change that
    runs the suite. No Rust found at all is a tree that cannot be judged, and
    names everything.
    """
    code = rust_code(root)
    return [path for path in paths if not code or path in code]


def read_paths(data: bytes, *, nul_delimited: bool) -> list[str]:
    """Decode Git's path stream, preserving unusual valid filenames."""
    separator = b"\0" if nul_delimited else b"\n"
    return [
        item.decode("utf-8", "surrogateescape")
        for item in data.split(separator)
        if item
    ]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--paths0",
        action="store_true",
        help="read NUL-delimited paths from stdin (the git-safe form)",
    )
    parser.add_argument(
        "--named-in-rust",
        metavar="ROOT",
        type=Path,
        help="also run the suite for a file that a Rust source under ROOT names",
    )
    args = parser.parse_args(argv)
    paths = read_paths(sys.stdin.buffer.read(), nul_delimited=args.paths0)
    needed = requires_rust_gate(paths)
    if not needed and args.named_in_rust is not None:
        named = named_in_rust(paths, args.named_in_rust)
        # On stderr: stdout is the step's output file.
        for path in named:
            print(f"{path}: a Rust source names it", file=sys.stderr)
        needed = bool(named)
    print("rust_gate=" + ("true" if needed else "false"))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
