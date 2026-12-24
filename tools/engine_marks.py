#!/usr/bin/env python3
"""Take the "this is rarely called" marks out of the browser engine's source.

`beta/publish.sh` runs this over its scratch copy of the source, beside
tools/wasm_gene_prune.py. The simulator's code marks functions `#[cold]` that a
native batch game on a flat map hardly calls: the globe's distance, the search
that is not on a plain grid, the slow side of a cache. The compiler then makes
them small instead of fast, and treats every branch that leads to one as the
unlikely one. civvis.ai plays on a globe, where several of them are among the
most called functions of a turn. Its engine is compiled from a record of real
browser games (tools/engine_profile.py), which says how often each function
runs; a mark by hand only contradicts it.

A mark says nothing about what a function does, so a game is the same with and
without. Only a line that is the mark and nothing else is touched, and it is
left blank, so that every line keeps its number. `#[inline(never)]`, which most
of them carry as well, stays: it is what keeps the engine small.

    tools/engine_marks.py <source-tree>
"""

from __future__ import annotations

import pathlib
import re
import sys

MARK = re.compile(r"^[ \t]*#\[cold\][ \t]*$", re.MULTILINE)


def sources(root: pathlib.Path) -> list[pathlib.Path]:
    """The Rust files the engine is compiled from."""
    return sorted([*(root / "src").rglob("*.rs"), *(root / "crates").rglob("*.rs")])


def take_out(root: pathlib.Path) -> tuple[int, int]:
    """Blank every mark under `root`; how many there were, in how many files."""
    marks = files = 0
    for path in sources(root):
        text = path.read_text(encoding="utf-8")
        out, count = MARK.subn("", text)
        if count:
            path.write_text(out, encoding="utf-8")
            marks += count
            files += 1
    return marks, files


def main(argv: list[str]) -> int:
    if len(argv) != 1 or not (pathlib.Path(argv[0]) / "src").is_dir():
        print("usage: tools/engine_marks.py <source-tree>", file=sys.stderr)
        return 2
    marks, files = take_out(pathlib.Path(argv[0]))
    print(f"   {marks} marks of rarely called code taken out of {files} files")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
