"""Test a part of a word without cutting it out first.

A byte or half word in memory is the remainder of a remainder, divided. To
learn whether it is nought, or less than a number, the division and most of
the remainders are not needed: the upper half of y is nought where y is less
than 65536. This is for fields that are only tested. Where one way out of
the test goes on to use the field, it is cut out on that way.
"""
from __future__ import annotations

from collections import defaultdict
import re

from .lower import Block
from .searches import NAME, unused

CUT = re.compile(r"([vs]\d+)=(.+)")
TEST = re.compile(r"([stvw]\d+|\d+)(==|~=|<=|>=|<|>)([stvw]\d+|\d+)")
# The field, what holds it with all that lies below, and how far up it lies.
FIELDS = {
    "(y-y%65536)/65536": ("y", 65536),
    "(y-y%16777216)/16777216": ("y", 16777216),
    "(y%16777216-y%65536)/65536": ("y%16777216", 65536),
    "(y%65536-y%256)/256": ("y%65536", 256),
    "(y-y%z)/z%256": ("y/z%256", 1),
}


TURNED = {"<": ">", ">": "<", "<=": ">=", ">=": "<=", "==": "==", "~=": "~="}


def ask(field: str, test: str, than: str) -> str | None:
    """What says the same of the whole."""
    held, low = FIELDS[field]
    if not than.isdigit():
        if test in ("==", "~="):
            return None
        if test in (">", "<="):
            test, than = {">": ">=", "<=": "<"}[test], f"({than}+1)"
        return f"{held}{test}{than}" + (f"*{low}" if low > 1 else "")
    number = int(than)
    if test in ("==", "~=") and number:
        return None if low == 1 else f"{held}-y%{low}{test}{number*low}"
    if test in (">", "<="):
        test, number = {">": ">=", "<=": "<"}[test], number + 1
    elif test in ("==", "~="):
        test, number = {"~=": ">=", "==": "<"}[test], 1
    return f"{held}{test}{number*low}"


def test_fields(blocks: list[Block]) -> None:
    """Change tests of fields that nobody reads, or only one way out does."""
    incoming = defaultdict(int)
    for b in blocks:
        for t in b.targets:
            incoming[t] += 1
    for b in blocks:
        cut = CUT.fullmatch(b.lines[-1]) if b.lines and len(b.targets) == 2 and not b.switch else None
        if not cut or cut[2] not in FIELDS:
            continue
        name = cut[1]
        test = TEST.fullmatch(b.condition)
        if not test or (test[1] == name) == (test[3] == name):
            continue
        sign, than = (test[2], test[3]) if test[1] == name else (TURNED[test[2]], test[1])
        asked = ask(cut[2], sign, than)
        if not asked:
            continue
        users = [t for t in b.targets if not unused(name, [t])]
        if users and (len(users) > 1 or b.targets[0] is b.targets[1] or incoming[users[0]] != 1 or users[0].loop
                      or sign in ("==", "~=") and than != "0"):
            continue
        line = b.lines.pop()
        b.condition = asked
        if users:
            users[0].lines.insert(0, line)
