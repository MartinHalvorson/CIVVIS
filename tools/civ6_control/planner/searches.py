"""Look for a key in a node of Rust's sorted tables with one counted loop.

The library walks the keys of a node with the bytes that are left, the place
of the key and its number, and keeps all three up in every round. Lua's own
loop needs none of them: the place where it stops says the same. The
comparison stays as it is, whatever the keys are.
"""
from __future__ import annotations

from collections import defaultdict
import re

from .lower import S, W, Block

MORE = re.compile(r"(v\d+)(~=|==)0")
HALF = re.compile(r"=(?:\(y-y%65536\)/65536|y%65536)$")     # the count a node keeps: never many
FIXED = re.compile(rf"(u\d+)=\((v\d+)\+{S}\)%{W}")           # a key made ready to compare
NAME = re.compile(r"\b[qstuvw]\d+\b")
WRITE = re.compile(r"((?:[qstuvw]\d+|[xyz])(?:,(?:[qstuvw]\d+|[xyz]))*)=(?!=)")


def writes(line: str) -> list[str]:
    found = WRITE.match(line)
    return found[1].split(",") if found else []


def last_write(name: str, b: Block, incoming: dict) -> str:
    """The line that gave a register its value at the end of a block."""
    seen = set()
    while b not in seen:
        seen.add(b)
        for line in reversed(b.lines):
            if name in writes(line):
                return line
        if len(incoming[b]) == 1:
            b = incoming[b][0]
    return ""


def unused(name: str, blocks: list[Block]) -> bool:
    """Every path from here writes this register before it reads it, or never reads it."""
    todo, seen = list(blocks), set()
    while todo:
        b = todo.pop()
        if b in seen:
            continue
        seen.add(b)
        for line in b.lines:
            if name in NAME.findall(line.split("=", 1)[1] if writes(line) else line):
                return False
            if name in writes(line):
                break
        else:
            if name in NAME.findall(b.condition):
                return False
            todo.extend(b.targets)
    return True


def one_round(head: Block, first: Block) -> list[Block] | None:
    """The blocks of a round: one, or one that parts and comes together."""
    if head in first.targets:
        return [first]
    if len(first.targets) != 2:
        return None
    a, b = first.targets
    if a is b or len(a.targets) != 1 or a.targets != b.targets or head not in a.targets[0].targets:
        return None
    return [first, a, b, a.targets[0]]


def counted(head: Block, incoming: dict) -> bool:
    """Make one block of a loop that looks through the keys of a node."""
    more = MORE.fullmatch(head.condition)
    if head.lines or head.switch or len(head.targets) != 2 or not more:
        return False
    left = more[1]
    first, end = head.targets if more[2] == "~=" else head.targets[::-1]
    blocks = one_round(head, first)
    if not blocks or end in blocks:
        return False
    back = blocks[-1]
    if len(back.targets) != 2 or any(b.switch or b.loop for b in blocks):
        return False
    stop = back.targets[back.targets[0] is head]
    before = [b for b in incoming[head] if b is not back]
    if (stop in (head, *blocks) or not before or len(before) + 1 != len(incoming[head])
            or any(set(incoming[t]) != ({head} if t is first else {first}) for t in blocks[:-1])
            or len(blocks) == 4 and set(incoming[back]) != set(blocks[1:3])):
        return False

    # Three registers go up or down by one key in every round.
    lines = [(b, line) for b in blocks for line in b.lines]
    size = next((m[1] for _, line in lines if (m := re.fullmatch(rf"{left}=\(?\({left}-(\d+)\)(?:%{W}\))?", line))), None)
    place = size and [(b, m[1]) for b, line in lines if (m := re.fullmatch(rf"(v\d+)=\(?\(\1\+{size}\)(?:%{W}\))?", line))]
    number = [(b, m[1]) for b, line in lines if (m := re.fullmatch(rf"(v\d+)=\(\(\1\+1\)%{W}\)", line))]
    if not place or len(place) != 1 or len(number) != 1:
        return False
    (moved, place), (_, number) = place[0], number[0]
    steps = {left, place, number}
    if len(steps) != 3 or not {b for b, line in lines if steps & set(writes(line))} <= {first, back}:
        return False
    if sum(bool(steps & set(writes(line))) for _, line in lines) != 3:
        return False
    # The count goes on from -1, and there are never many keys.
    for b in before:
        source = NAME.findall(last_write(left, b, incoming).partition("=")[2])
        if (last_write(number, b, incoming) != f"{number}={W - 1}"
                or not any(HALF.search(last_write(n, b, incoming)) for n in source)):
            return False

    # What they held in a round nobody may miss, in the loop or behind it.
    slots, changed = set(), {n for _, line in lines for n in writes(line)}
    ready: list[str] = []
    text: dict[Block, list[str]] = {}
    passed = False
    for b in blocks:
        text[b] = []
        for line in b.lines:
            name = writes(line)
            if steps & set(name):
                passed |= name == [place]
                continue
            if place in NAME.findall(line) and passed:
                return False
            if {left, number} & set(NAME.findall(line)):
                return False
            if re.fullmatch(rf"q\d+={place}/4", line):
                if b is not first or text[b] and any(name[0] in NAME.findall(t) for t in text[b]):
                    return False
                slots.add(name[0])
                continue
            fixed = FIXED.fullmatch(line)
            if fixed and fixed[2] not in changed:
                if line not in ready:
                    ready.append(line)
                continue
            text[b].append(line)
        if steps & set(NAME.findall(b.condition)):
            return False
    out = [stop, end]
    hoisted = [line.partition("=")[0] for line in ready]
    if (not all(unused(n, out) for n in (left, place, *slots, *hoisted))
            or not unused(number, [end])
            or any(sum(n in writes(line) for _, line in lines) != 1 for n in (*slots,))
            or any({line for _, line in lines if n in writes(line)} != {r} for n, r in zip(hoisted, ready, strict=True))):
        return False

    # Keys that are read as words are counted in words, others in bytes.
    words = bool(slots) or any(f"m[{place}/4" in line for b in blocks for line in text[b])
    if words and int(size) % 4:
        return False
    start, step, there = (f"{place}/4", int(size) // 4, "(ni*4)") if words else (place, int(size), "ni")

    def put(line: str) -> str:
        line = line.replace(f"m[{place}/4", "m[ni")
        for slot in slots:
            line = re.sub(rf"\b{slot}\b", "ni", line)
        return re.sub(rf"\b{place}\b", there, line)

    body = [put(line) for line in text[first]]
    if len(blocks) == 4:
        body += [f"if {put(first.condition)} then", *(put(line) for line in text[blocks[1]]), "else",
                 *(put(line) for line in text[blocks[2]]), "end", *(put(line) for line in text[back])]
    going = put(back.condition)
    leave = f"{number}=" + (f"ni-{start}" if step == 1 else f"(ni-{start})/{step}")
    # (`not` costs nothing here, and keeps what the test says of a NaN.)
    body += [f"if {f'not({going})' if back.targets[0] is head else going} then {leave} break end"]
    last = f"({place}+{left})/4" if words else f"{place}+{left}"
    head.lines = [*ready, f"for ni={start},{last}-{step}" + (f",{step}" if step > 1 else "") + " do",
                  *body, "end"]
    head.condition, head.targets, head.loop = f"{number}=={W - 1}", [end, stop], False
    head.untold = 4 * max(8, min(512, head.count))      # it stops at the fourth key on average
    return True


def search_nodes(blocks: list[Block]) -> list[Block]:
    """The same graph with each of these loops as one block."""
    incoming = defaultdict(list)
    for b in blocks:
        for t in b.targets:
            incoming[t].append(b)
    heads = [b for b in blocks if b.loop and b is not blocks[0]]
    if not [b for b in heads if counted(b, incoming)]:
        return blocks
    seen, todo = {blocks[0]}, [blocks[0]]
    while todo:
        for t in todo.pop().targets:
            if t not in seen:
                seen.add(t)
                todo.append(t)
    return [b for b in blocks if b in seen]
