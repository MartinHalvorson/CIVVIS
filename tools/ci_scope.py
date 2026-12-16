#!/usr/bin/env python3
"""Classify a pull-request diff for CIVVIS's fast validation lane.

Only documentation, repository tooling, top-level Markdown, and the workflow
file of an experiment that is never merged are allowed to skip Rust
compilation.  Every other path defaults to the full Rust suite.  The
allowlist is deliberately narrow: a new kind of tracked file must pay for the
full suite until somebody has explicitly shown that it cannot affect the Rust
artifact.

The workflow consumes the one-line output through ``GITHUB_OUTPUT``:

    git diff --name-only -z BASE...HEAD | python3 tools/ci_scope.py --paths0
"""

from __future__ import annotations

import argparse
import posixpath
import re
import sys
from collections.abc import Iterable


# The tooling suite in collaboration-policy.yml covers every ``tools/test_*.py``
# file, and cargo-test still runs its repository-integrity ratchets for this
# lane.  These are therefore safe *candidates* for omitting only Rust's clean
# compilation and nextest run.  Everything outside this small set is fail-closed
# into the Rust suite.
FAST_PREFIXES = ("docs/", "tools/")

# ★ A workflow that exists to measure something on a runner, on a draft pull
# request that is closed with its figures and never merged
# (`docs/VERSION_CONTROL.md`, "An experiment on a runner"). Every push to one
# started the whole Rust suite, because any path under `.github/` does:
# 12.8 runner-hours that measured nothing, over the eleven such pull requests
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
# (`include_str!`) or opens it by name. Three are in the engine itself
# (`tools/civ6_control/vocab.json` is the vocabulary `src/mirror.rs` is built
# with, `docs/gene_ledger.json` and `GENE_HEURISTIC_RANKING.md` are compiled
# into the library); the rest are held to something by a Rust test. A pull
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
    "docs/AI_GUIDE.md",
    "docs/ASSAULT_FORECAST.md",
    "docs/HOST_ENEMY_MODEL.md",
    "docs/SIMULATOR_PERFORMANCE.md",
    "docs/SIM_DEBUGGER.md",
    "docs/SPECTATOR_DEPLOY.md",
    "docs/civ6_ladder.json",
    "docs/core_state_classes.json",
    "docs/eval/2026-08-18-we-screen-against-a-religion-game-and-lose-a-diplomacy-game.md",
    "docs/eval/2026-11-05-same-turn-wall-handoff.native.json",
    "docs/gene_ledger.json",
    "tools/civ6_control/mod/CivvisControlAgent.lua",
    "tools/civ6_control/vocab.json",
    "tools/civ6_unit_flag_plates.py",
    "tools/civ6_unit_glyphs.py",
    "tools/fixtures/native_repair_postconditions.json",
))


def is_fast_path(path: str) -> bool:
    """Whether ``path`` is eligible to omit Rust compilation: fast by its
    folder, and not a file Rust reads."""
    return fast_by_its_folder(path) and posixpath.normpath(path.replace("\\", "/")) not in READ_BY_RUST


def fast_by_its_folder(path: str) -> bool:
    """Whether ``path`` is where documentation and tooling are kept.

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
        return True
    if EXPERIMENT_WORKFLOW.fullmatch(normalized):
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
    args = parser.parse_args(argv)
    paths = read_paths(sys.stdin.buffer.read(), nul_delimited=args.paths0)
    print("rust_gate=" + ("true" if requires_rust_gate(paths) else "false"))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
