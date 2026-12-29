#!/usr/bin/env python3
"""Genes that are on and can never act, because a switch above them is off.

A gene often lives inside another: ``siege-rally-holds`` was read only while the
Objective Board plans the army. When a batch turned ``objective-board`` off on
2026-12-22, the gene stayed on in the default genome and on the live list and
did nothing from then on, and no table said so. #8247 had found twelve such
genes by hand five days before.

    python3 tools/silent_genes.py             # the live seat: defaults, live list, lane lists
    python3 tools/silent_genes.py --default   # the default genome alone, what the simulator plays

It reads the source and plays nothing. A gene is silent when every place that
reads its flag lies inside ``if self.<off flag> { .. }``, after ``if !self.<off
flag> { return .. }``, or in a function called only from such places. It misses
more than it invents: a condition with ``||`` gates nothing, and neither does a
function whose name is used twice. Read the code before acting on a line.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import codemap  # noqa: E402
import lane_force  # noqa: E402

FLAGS_FILE = "src/ai/advanced/treatment_flags.rs"
_ROW = re.compile(r'Gene\s*\{\s*tag:\s*"([^"]+)",\s*field:\s*"([^"]+)",\s*kind:\s*Kind::(\w+),'
                  r'\s*enable:\s*\w+::(\w+)')
_FLAG = re.compile(r"([\w.]+)\s*=>\s*(enable_\w+)")
_FN = re.compile(r"\bfn (\w+)[^;{]*\{")
_IF = re.compile(r"\bif ([^{};]*?)\{")
_SELF = re.compile(r"(!?)\bself\.(\w+)\b(?!\()")
_BRACE = re.compile(r"[{}]")


def _shut(text: str, at: int, depth: int = 0) -> int:
    """The offset after the brace that closes the one at ``at``, or, from
    inside a block (``depth`` 1), after the brace that closes that block."""
    for brace in _BRACE.finditer(text, at):
        depth += 1 if brace.group() == "{" else -1
        if depth == 0:
            return brace.end()
    return len(text)


def _code(text: str) -> str:
    """The source without comments and its inline test module, offsets kept."""
    text = re.sub(r"//[^\n]*", lambda comment: " " * len(comment.group()), text)
    tests = codemap._INLINE_TEST.search(text)
    return text[: tests.start()] if tests else text


def _is_use(text: str, start: int, end: int) -> bool:
    """Whether the word calls a function or hands it over (``.map(name)``,
    ``Self::name``), and is not a variable or a field of the same name."""
    before, after = text[max(0, start - 2):start], text[end:end + 1]
    if text[max(0, start - 4):start] in ("mod ", "use "):
        return False
    return (after == "(" or before == "::" or text.startswith("::<", end)
            or (after in "),;" and not before.endswith(".")))


def registry(repo: Path) -> dict[str, tuple[str, str]]:
    """Gene tag to (the field its switch sets, kind). The registry's own field
    name is a label, and for a few genes not the one the code reads."""
    fields = {enable: name.split(".")[-1]
              for name, enable in _FLAG.findall((repo / FLAGS_FILE).read_text(encoding="utf-8"))}
    return {tag: (fields.get(enable, label), kind)
            for tag, label, kind, enable in _ROW.findall((repo / codemap.GENES).read_text(encoding="utf-8"))}


def armed_tags(repo: Path, default_only: bool = False) -> set[str]:
    """The opt-ins on by default, and for the live seat those its lists add."""
    tags = set(json.loads((repo / codemap.LEDGER).read_text(encoding="utf-8"))["rules"]["deployment_genome"])
    if not default_only:
        tags |= set(lane_force.parse((repo / codemap.LIVE_GENES).read_text(encoding="utf-8")))
        for path in lane_force.lane_files(repo / codemap.LANE_GENES).values():
            tags |= set(lane_force.parse(path.read_text(encoding="utf-8")))
    return tags


def silent(armed: set[str], repo: Path = codemap.REPO) -> dict[str, list[str]]:
    """Off gene -> the genes of ``armed`` that act only through it."""
    rows = registry(repo)
    sharing: dict[str, set[str]] = defaultdict(set)
    for tag, (flag, _) in rows.items():
        sharing[flag].add(tag)
    # Only an opt-in can be off everywhere; the live seat plays every other kind.
    on = {tag for tag, (_, kind) in rows.items() if tag in armed or kind != "OptIn"}
    off = {flag for flag, tags in sharing.items() if not tags & on}

    code = {path: _code(text) for path, text in codemap.shipping_rust(repo).items()
            if path not in (codemap.GENES, FLAGS_FILE)}
    functions = [(path, found.start(), _shut(text, found.end() - 1), found.group(1))
                 for path, text in code.items() for found in _FN.finditer(text)]
    count = Counter(name for *_, name in functions)
    single = {name for name, times in count.items() if times == 1}

    calls: dict[str, list[tuple[str, int]]] = defaultdict(list)
    reads: dict[str, list[tuple[str, int]]] = defaultdict(list)
    gates: dict[str, list[tuple[str, int, int]]] = defaultdict(list)
    for path, text in code.items():
        for word in re.finditer(r"\w+", text):
            name, at = word.group(), word.start()
            if name in sharing and text[at - 1:at] == "." and text[word.end():word.end() + 1] != "(":
                reads[name].append((path, at))
            elif name in single and text[at - 3:at] != "fn " and _is_use(text, at, word.end()):
                calls[name].append((path, at))
        for test in _IF.finditer(text):
            condition, opening = test.group(1), test.end() - 1
            for negated, flag in _SELF.findall(condition):
                if flag not in off:
                    continue
                end = _shut(text, opening)
                if not negated and "||" not in condition:
                    gates[flag].append((path, opening, end))
                elif negated and "&&" not in condition and re.match(r"\{\s*return\b", text[opening:]):
                    # To the end of the block, not of the function: a
                    # `return` in a closure leaves only the closure.
                    gates[flag].append((path, end, _shut(text, end, 1)))

    # Each function once, with the calls to it from outside its own body.
    called = [(path, start, end, outside) for path, start, end, name in functions if name in single
              if (outside := [place for place in calls[name]
                              if not (place[0] == path and start <= place[1] < end)])]

    found: dict[str, list[str]] = {}
    for flag, spans in gates.items():
        def inside(place: tuple[str, int]) -> bool:
            return any(path == place[0] and start <= place[1] < end for path, start, end in spans)

        waiting = called
        while True:
            reached = [entry for entry in waiting if all(map(inside, entry[3]))]
            if not reached:
                break
            spans.extend(entry[:3] for entry in reached)
            waiting = [entry for entry in waiting if entry not in reached]
        children = sorted(tag for other, tags in sharing.items()
                          if other != flag and reads[other] and all(map(inside, reads[other]))
                          for tag in tags & armed)
        if children:
            found["/".join(sorted(sharing[flag]))] = children
    return dict(sorted(found.items()))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--default", action="store_true", help="the default genome alone, without the live lists")
    args = parser.parse_args(argv)
    found = silent(armed_tags(codemap.REPO, args.default))
    whose = "on by default" if args.default else "armed for the live seat"
    print(f"{sum(map(len, found.values()))} genes {whose} can never act")
    for parent, children in found.items():
        print(f"  {parent} is off, so these do nothing: {', '.join(children)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
