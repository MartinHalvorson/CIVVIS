#!/usr/bin/env python3
"""Whether a pull request changes what `paired-cost` measures, and which change
that is.

    python3 tools/engine_change.py BASELINE >> "$GITHUB_OUTPUT"

`.github/actions/paired-cost-scope` asks this for both jobs of `speed.yml`. It
prints two lines: `measure=true` or `measure=false`, and `change=`, a name for
the change itself.

WHAT IS MEASURED is the `civvis` program, so a change that cannot reach that
program is not raced: 17 minutes of two runners to compare a binary with
itself. Left out are the records only the site reads (`tools/ci_scope.py`),
the sources of the other programs (`src/bin/`), and the files of tests, which
cargo compiles for a test build and for nothing else. Tests are known by their
name, and `tools/test_engine_change.py` follows every `mod` of the tree and
fails when a file of such a name is part of the program.

WHICH CHANGE IT IS, because a pull request is pushed again for other reasons:
`ship` merges `main` into it, a test is mended, a sentence is added to a
document. Its engine change is the same one then, and a change that passed has
passed. Over the 168 runs that built something from 01:31 to 09:52Z on
2026-12-24, 24 measured a change that was already green on the same pull
request and 15 could not have moved the program: 11.2 of 51.1 runner-hours.
The name is a hash of the change's text with its surrounding lines, without
line numbers, so what `main` does elsewhere in a file leaves it alone and what
it does beside the change does not. The harness is part of the name: a new
budget or a new shape measures again.

`speed.yml` keeps a run that passed under that name, in the pull request's own
Actions cache. A red run is never kept, nor one that passed on a
`paired-cost: allow` line. To have a change measured again, delete the entry:
`gh cache list --key paired-cost-passed` and `gh cache delete ID`.
"""

from __future__ import annotations

import hashlib
import re
import subprocess
import sys
from collections.abc import Iterable
from pathlib import Path

import ci_scope

ROOT = Path(__file__).resolve().parent.parent

#: What decides how the measuring is done.
HARNESS = (".github/actions/paired-cost-scope/action.yml", ".github/workflows/speed.yml",
           "tools/ci_merged_base.py", "tools/engine_change.py", "tools/speed_ab.py", "tools/speed_program.py")
#: What cargo builds the program from.
SOURCES = re.compile(r"(?:src|crates|data)/.|(?:Cargo\.toml|Cargo\.lock|build\.rs)$")
OTHER_PROGRAMS = "src/bin/"
TESTS = re.compile(r"(?:src|crates)/(?:.+/)?(?:tests/.+|tests?|[^/]+_tests?)\.rs")


def is_measured(path: str) -> bool:
    """Whether a change to `path` can change what the race finds."""
    if path in HARNESS:
        return True
    if not SOURCES.match(path) or path.startswith(OTHER_PROGRAMS) or TESTS.fullmatch(path):
        return False
    return not ci_scope.is_fast_path(path)


def _git(root: Path, *arguments: str) -> bytes:
    return subprocess.run(["git", "-C", str(root), *arguments], check=True, stdout=subprocess.PIPE).stdout


def changed(baseline: str, root: Path = ROOT) -> list[str]:
    """The paths that differ from `baseline`. `--no-renames`: looking for them
    reads file contents, which this checkout does not have, and it would list
    a file moved out of `src/` only where it went."""
    return ci_scope.read_paths(_git(root, "diff", "--name-only", "--no-renames", "-z", baseline, "HEAD"),
                               nul_delimited=True)


def name_of(baseline: str, paths: Iterable[str], root: Path = ROOT) -> str:
    """One name for the change to `paths`, wherever in its files it stands."""
    text = _git(root, "-c", "core.quotePath=true", "diff", "--no-renames", "--no-ext-diff", "--no-textconv",
                "--no-color", "--diff-algorithm=myers", "--unified=3", "--src-prefix=a/", "--dst-prefix=b/",
                "--binary", baseline, "HEAD", "--", *(f":(literal){path}" for path in paths))
    name = hashlib.sha256()
    for line in text.splitlines(keepends=True):
        # A line of a file starts with a space, `+` or `-`, so these two are
        # git's own: the blobs' names, and where in the file the part stands.
        if line.startswith(b"index "):
            continue
        name.update(b"@@\n" if line.startswith(b"@@ ") else line)
    for path in HARNESS:
        held = root / path
        name.update(hashlib.sha256(held.read_bytes() if held.is_file() else b"").digest())
    return name.hexdigest()


def main(argv: list[str] | None = None) -> int:
    arguments = sys.argv[1:] if argv is None else argv
    if len(arguments) != 1 or arguments[0].startswith("-"):
        print(__doc__, file=sys.stderr)
        return 2
    paths = [path for path in changed(arguments[0]) if is_measured(path)]
    print(f"measure={'true' if paths else 'false'}")
    print(f"change={name_of(arguments[0], paths) if paths else ''}")
    # On stderr: stdout is the step's output file.
    if paths:
        print(f"{len(paths)} changed file(s) can move simulator cost, the first {paths[0]}", file=sys.stderr)
    else:
        print("No engine source, engine data, Cargo or harness change: simulator cost cannot have moved.",
              file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
