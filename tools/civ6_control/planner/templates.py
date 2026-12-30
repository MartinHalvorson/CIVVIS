"""Share branch tables and compile repeated Lua bodies once per template."""
from __future__ import annotations

from collections import defaultdict
from collections.abc import Iterable
import re

# In addition to the page locals, a closure may refer to these many numbers.
# Ten page bindings and 32 helper aliases leave room for 18 more
# upvalues under Lua 5.1's limit of 60. Leave one spare.
CAPTURES = 17
_HEAD = re.compile(r"^(?:F\[\d+\]|L\[\d+\]\[\d+\])=(?=function\(m\b)")
_NUMBER = re.compile(r"\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b")
# The emitter never uses K followed by a digit. Skip strings and comments
# altogether. In particular, no part of a data segment is program text.
_UNSAFE = re.compile(r"""["'#]|--|\[\[|\bK\d+\b""")
_JUMP = re.compile(r"J\[\d+\]\[\d+\]")


def share_jumps(chunks: Iterable[str], tables: dict[str, str]) -> Iterable[str]:
    """Give identical branch tables one slot across all the generated functions."""
    # Each function declares its private keys before its code. Keep the first
    # declaration of each row at that point, even across page boundaries.
    slots = {}
    for code in chunks:
        if code.startswith("J["):
            key, row = code.split("=", 1)
            if not _JUMP.fullmatch(key):
                # Discard the outer table. An inner row can also be empty.
                assert row == "{}\n"
                continue
            if row not in tables:
                tables[row] = f"J[{len(tables) + 1}]"
                yield f"{tables[row]}={row}"
            slots[key] = tables[row]
        elif slots and "J[" in code:
            yield _JUMP.sub(lambda match: slots[match[0]], code)
        else:
            yield code


def _share(parts: list[str], group: list[int], limit: int) -> None:
    heads, numbers = [], []
    for i in group:
        head, body = parts[i].split("=", 1)
        heads.append(head)
        numbers.append(_NUMBER.findall(body))

    # Keep common literals in the code. An address used in several places
    # takes one upvalue if those places agree in every specialization.
    params, tokens = {}, []
    for values in zip(*numbers, strict=True):
        if len(set(values)) == 1:
            tokens.append(values[0])
        else:
            tokens.append(params.setdefault(values, f"K{len(params)}"))
            if len(params) > CAPTURES:
                return
    if not params:
        # Whole functions were already deduplicated by Wasm body. Two
        # different functions can still have an identical chunk. Its L
        # entry, unlike a native wrapper in F, is never replaced.
        if heads[0].startswith("L"):
            for i, head in zip(group[1:], heads[1:], strict=True):
                parts[i] = f"{head}={heads[0]}\n"
        return

    args = iter(tokens)
    template = _NUMBER.sub(lambda _: next(args), body)
    # All pages see the same F. A function only looks up other slots when
    # called, so build its whole family at the first definition, before
    # any aliases or wrappers can read them. Keep the constructor local.
    # L chunks must wait for the table of their particular function.
    original = sum(len(parts[i]) for i in group)
    if heads[0].startswith("F"):
        calls = "".join(f"f({head[2:-1]},{','.join(row)})\n"
                        for head, row in zip(heads, zip(*params), strict=True))
        block = f"do\nlocal function f(slot,{','.join(params.values())})\nF[slot]={template}end\n{calls}end\n"
        if len(block) <= limit and len(block) < original:
            parts[group[0]] = block
            for i in group[1:]:
                parts[i] = ""
            return

    # Keep the constructor in the temporary image for calls on later pages.
    make = "D.make" + heads[0][2:-1].replace("][", "_")
    instances = [f"{head}={make}({','.join(row)})\n"
                 for head, row in zip(heads, zip(*params), strict=True)]
    instances[0] = f"{make}=function({','.join(params.values())})\nreturn {template}end\n" + instances[0]
    if max(map(len, instances)) > limit or sum(map(len, instances)) >= original:
        return
    for i, code in zip(group, instances, strict=True):
        parts[i] = code


def share_bodies(chunks: Iterable[str], limit: int) -> list[str]:
    """Group only complete function definitions with identical nonnumeric text."""
    parts = list(chunks)
    groups = defaultdict(list)
    for i, code in enumerate(parts):
        match = _HEAD.match(code)
        if match and not _UNSAFE.search(code):
            groups[code[0], _NUMBER.sub("#", code[match.end():])].append(i)
    for group in groups.values():
        if len(group) > 1:
            _share(parts, group, limit)
    return parts
