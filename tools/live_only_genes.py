#!/usr/bin/env python3
"""Which genes no simulated game can read, and the list that keeps them.

A batch of simulated games switches a gene on or off by how the seats that had
it did. For a gene that only the live Civilization VI seat acts on, the two
halves of a batch play the same game, and what the batch reads is the deal of
the seeds. Over the 21 newest reports of 2026-12-24 the win z of these genes
spread by 1.01, where chance alone gives 1.00; the other genes' spread by 1.60.
The rule that turns a default at |z| >= 2 still turned them, one reading in
twenty: `tribute-warms-the-neighbour` went on and off three times between
12-05 and 12-22, and a ranked game played whichever it met.

`tools/live_only_genes.json` names them, each with where it does act, and
`tools/evidence_floor.py` leaves the genes in it as they ship. They are decided
by hand or by live games. `python3 tools/live_only_genes.py` prints what the
source says today; `tools/test_live_only_genes.py` holds the list to it, so a
new gene of this kind cannot be left off and one that a simulated game comes to
read cannot stay on.

HOST_ONLY ROWS ARE NOT HERE. They are outside the variable genome already.

HOW IT IS READ. A gene's `enable` sets one or more flags. Each place that reads
a flag is followed: into the function around it, then to every place that names
that function, until it ends in the live program (`src/bin/civvis_orders*`), in
a file for bench seats that play as a live one (`PLAYS_AS_LIVE`), in a function
nothing calls, or anywhere else, and anywhere else counts as a
simulated game: another program, code outside a function, a function the
browser is given. The reading errs one way: a name shared with something else
or an `enable` that does more than set flags counts as read too.
"""

from __future__ import annotations

import json
import re
import sys
from collections import defaultdict
from functools import lru_cache
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LIST = ROOT / "tools" / "live_only_genes.json"
REGISTRY = "src/ai/advanced/genes.rs"
TOGGLES = "src/ai/advanced/treatment_flags.rs"
#: The one program that plays the Civilization VI seat. Every other program
#: under `src/bin` plays or reads simulated games.
LIVE_PROGRAM = "src/bin/civvis_orders"
#: Files that act for a bench seat told to play as a live one alone
#: (`AdvancedAi::keeps_its_assignment`, `gene_screen --assigned-lanes-stay`). No
#: batch the ledger reads is played that way.
PLAYS_AS_LIVE = ("src/ai/advanced/diplomacy/live_world_leader.rs",)

WORD = re.compile(r"[A-Za-z_]\w*")
TOGGLE = re.compile(r"^\s*([\w.]+)\s*=>\s*(enable_\w+),\s*disable_\w+\s*;", re.M)
FUNCTION = re.compile(r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+(\w+)")
TEST_MODULE = re.compile(r"^(\s*)#\[cfg\(test\)\]\s*\n\1(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{.*?^\1\}", re.M | re.S)
#: Comments and strings, matched together so that `//` in a string is no comment.
NOT_CODE = re.compile(r'//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\])*"', re.S)


def code_of(text: str) -> str:
    """`text` without its comments, strings and test modules, line for line."""
    def blank(found: re.Match) -> str:
        return "\n" * found[0].count("\n")
    return TEST_MODULE.sub(blank, NOT_CODE.sub(lambda m: ('""' if m[0][0] == '"' else "") + blank(m), text))


def is_test(path: str) -> bool:
    name = path.rsplit("/", 1)[-1]
    return "/tests/" in path or path.startswith("tests/") or name in ("tests.rs", "test.rs") \
        or name.endswith(("_test.rs", "_tests.rs"))


class Source:
    """The Rust sources, by path, and every place that names a word."""

    def __init__(self, files: dict[str, str]):
        self.registry = files.get(REGISTRY, "")
        self.toggles = NOT_CODE.sub(lambda m: "\n" * m[0].count("\n"), files.get(TOGGLES, ""))
        self.lines = {path: code_of(text).split("\n") for path, text in files.items()
                      if path not in (REGISTRY, TOGGLES) and not is_test(path)}
        self.named: dict[str, list[tuple[str, int]]] = defaultdict(list)
        for path, lines in self.lines.items():
            for number, line in enumerate(lines):
                for word in set(WORD.findall(line)):
                    self.named[word].append((path, number))
        self.set_by = {enable: flag.split(".")[-1] for flag, enable in TOGGLE.findall(self.toggles)}

    def flags_of(self, enable: str) -> set[str] | None:
        """The flags `enable` sets, or None when it does anything else."""
        if enable in self.set_by:
            return {self.set_by[enable]}
        body = re.search(rf"^(\s*)pub(?:\([^)]*\))? fn {enable}\(&mut self\) \{{(.*?)^\1\}}", self.toggles, re.M | re.S)
        if not body:
            return None
        words = [statement.strip() for statement in body[2].split(";") if statement.strip()]
        sets = [re.fullmatch(r"self\.(?:\w+\.)*(\w+)\s*=\s*(?:true|false)", statement) for statement in words]
        return {found[1] for found in sets} if sets and all(sets) else None

    @lru_cache(maxsize=None)
    def functions(self, path: str) -> list[tuple[int, int, str, bool]]:
        """Each function of a file: its first and last line, its name, and
        whether something that is not Rust calls it (the browser's build)."""
        lines, found = self.lines[path], []
        for start, line in enumerate(lines):
            if not (head := FUNCTION.match(line)):
                continue
            close = head[1] + "}"
            end = start if line.rstrip().endswith("}") else next(
                (n for n in range(start + 1, len(lines)) if lines[n].startswith(close)), len(lines) - 1)
            above = "".join(lines[max(0, start - 4):start + 1])
            found.append((start, end, head[2], any(w in above for w in ("wasm_bindgen", "no_mangle", "extern "))))
        return found

    def function_at(self, path: str, number: int) -> tuple[str, bool] | None:
        """The innermost function whose body holds this line."""
        around = [entry for entry in self.functions(path) if entry[0] <= number <= entry[1]]
        return around[-1][2:] if around else None

    @lru_cache(maxsize=None)
    def flag_reads(self, flag: str) -> tuple[tuple[str, int], ...]:
        """Where a flag is named and neither declared, given a value nor set."""
        given = re.compile(rf"\b{flag}\s*(?::\s*(?:bool|true|false)\b|=\s*(?:true|false)\b)")
        return tuple((path, number) for path, number in self.named[flag]
                     if flag in WORD.findall(given.sub("", self.lines[path][number]))
                     and not re.match(rf"\s*(?:pub(?:\([^)]*\))?\s+)?mod {flag};", self.lines[path][number]))

    @lru_cache(maxsize=None)
    def calls(self, function: str) -> tuple[tuple[str, int], ...]:
        """Where a function of this name is called or handed on. A flag or a
        module of the same name is neither."""
        call = re.compile(rf"(?<!fn )\b{function}\s*(?:\(|::<)|::{function}\b")
        return tuple((path, number) for path, number in self.named[function] if call.search(self.lines[path][number]))

    def simulated(self, flag: str) -> str | None:
        """A place where a simulated game comes to read this flag."""
        ahead, seen = list(self.flag_reads(flag)), set()
        while ahead:
            path, number = ahead.pop()
            if path in PLAYS_AS_LIVE or path.startswith((LIVE_PROGRAM + ".rs", LIVE_PROGRAM + "/")):
                continue
            around = self.function_at(path, number)
            if around is None or around[1] or path.startswith(("src/bin/", "crates/")):
                return f"{path}:{number + 1}"
            if around[0] not in seen:
                seen.add(around[0])
                ahead += self.calls(around[0])
        return None


def read_sources(root: Path = ROOT) -> Source:
    return Source({str(path.relative_to(root)): path.read_text(encoding="utf-8")
                   for top in ("src", "crates") for path in (root / top).rglob("*.rs")})


def live_only(source: Source) -> set[str]:
    """The variable genes that no simulated game reads, by the source."""
    import genes
    found = set()
    for row in genes.genes_from_text(source.registry):
        flags = None if row.host_only else source.flags_of("enable_" + row.toggle.removeprefix("enable_"))
        if flags and not any(map(source.simulated, flags)):
            found.add(row.tag)
    return found


def listed(path: Path = LIST) -> frozenset[str]:
    """The genes a batch of simulated games leaves as they ship."""
    return frozenset(json.loads(path.read_text(encoding="utf-8"))["genes"])


def main() -> int:
    today, held = live_only(read_sources()), listed()
    for tag in sorted(today | held):
        print(f"{'listed' if tag in held else 'MISSING':8} {'' if tag in today else 'a simulated game reads it: '}{tag}")
    return 0 if today == held else 1


if __name__ == "__main__":
    sys.exit(main())
