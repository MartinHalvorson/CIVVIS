"""Branch on the order of two integer keys without materialising an Ordering.

Rust's sorted tables test Greater to keep searching, then Equal or Less to
choose how to stop. A coordinate can arrive at those tests from either a
comparison of the first words or one of the second words. Every incoming
edge must supply an ordering, and its actual bytes must be dead on exit.
"""
from __future__ import annotations

from collections import defaultdict
import re

from .lower import Block, I32, NAME, S, W

ASSIGN = re.compile(r"((?:[vwst]\d+)(?:,[vwst]\d+)*)=(?!=)")
WORD = rf"(?:[uv]\d+|\(v\d+\+{S}\)%{W})"
WORDS = re.compile(rf"x,y=({WORD}),({WORD})")
ORDER = f"(x>y and 1 or x<y and {W-1} or 0)"
GREATER = re.compile(r"(v\d+)==1")
BYTE = re.compile(r"(v\d+)=\((s\d+)%256\)")


def unused(name: str, successors: list[Block]) -> bool:
    """All paths overwrite this register before reading it, or never read it."""
    todo, seen = list(successors), set()
    while todo:
        b = todo.pop()
        if b in seen:
            continue
        seen.add(b)
        for line in b.lines:
            write = ASSIGN.match(line)
            if name in NAME.findall(line, write.end() if write else 0):
                return False
            if write and name in write[1].split(","):
                break
        else:
            if name in NAME.findall(b.condition):
                return False
            todo.extend(b.targets)
    return True


def operands(lines: list[str], result: str, types: list[int]):
    if len(lines) < 2 or lines[-1] != f"{result}={ORDER}":
        return None
    m = WORDS.fullmatch(lines[-2])
    if not m or any(types[int(i)] != I32 for i in re.findall(r"[uv](\d+)", m[0])):
        return None
    return m[1], m[2]


def compare_keys(blocks: list[Block], types: list[int]) -> None:
    tests = [b for b in blocks if len(b.targets) == 2 and not b.switch and GREATER.fullmatch(b.condition)]
    if not tests:
        return
    incoming = defaultdict(list)
    for b in blocks:
        for target in b.targets:
            incoming[target].append(b)
    for b in tests:
        reg = b.condition.split("=")[0]
        more, stop = b.targets
        if (stop is blocks[0] or incoming[stop] != [b] or stop.lines or stop.switch
                or len(stop.targets) != 2):
            continue
        exits = [more, *stop.targets]
        if not unused(reg, exits):
            continue
        byte = BYTE.fullmatch(b.lines[-1]) if b.lines else None
        if byte and byte[1] == reg:
            # A scalar. Neither branch needs even the temporary stack slot.
            pair = operands(b.lines[:-1], byte[2], types)
            if (not pair or not unused(byte[2], exits)
                    or stop.condition not in (f"{reg}==0", f"{reg}==255")):
                continue
            left, right = pair
            del b.lines[-3:]
        else:
            # Keep the sign of the last comparison on each path to the join.
            # The difference of two i32 words is exact in Lua's double.
            if (b is blocks[0] or not incoming[b] or any(reg in NAME.findall(line) for line in b.lines)
                    or stop.condition not in (f"({reg}%256)==0", f"({reg}%256)==255")):
                continue
            sources = incoming[b]
            pairs = [operands(s.lines, reg, types) for s in sources]
            if not all(pairs) or any(s.targets != [b] for s in sources):
                continue
            for source, (a, c) in zip(sources, pairs, strict=True):
                source.lines[-2:] = [f"{reg}={a}-{c}"]
            left, right = reg, "0"
        b.condition = f"{left}>{right}"
        relation = "==" if stop.condition.endswith("==0") else "<"
        stop.condition = f"{left}{relation}{right}"
