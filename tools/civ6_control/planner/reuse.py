"""Registers for two things the planner's code asks for again and again.

A word is read as m[(v1+8)/4] and a signed number compared as (v1+S)%W. While
v1 stays the same, so do v1/4 and its shifted form. Where one is needed again
it goes to a register of its own, q1 or u1, and into a loop that never writes
v1 it goes from outside. Nothing is worked out more often than before.
"""
from __future__ import annotations

from collections import defaultdict
import re

from .lower import S, W, Block

WORD = re.compile(r"(?<![\w\])])(?:\((v\d+)([+-]\d+)\)|(v\d+))/4(?![\w.])")
SIGN = f"+{S})%{W}"
SIGNED = re.compile(rf"\((v\d+)\+{S}\)%{W}(?!\w)")
WRITTEN = re.compile(r"((?:[vwst]\d+)(?:,[vwst]\d+)*)=(?!=)")


class Graph:
    """What leads where. WebAssembly has structured control flow only, so every
    loop has one head, and in the blocks' own order forward edges lead on."""

    def __init__(self, blocks: list[Block]):
        self.blocks = blocks
        place = {b: i for i, b in enumerate(blocks)}
        self.ways, self.back = ways, back = defaultdict(list), defaultdict(list)
        for b in blocks:
            for t in dict.fromkeys(b.targets):
                (ways if place[t] > place[b] else back)[t].append(b)
        self.loops = loops = set(back)
        # Dominators, in one pass over the forward edges.
        self.above, self.height = above, height = {blocks[0]: None}, {blocks[0]: 0}
        for b in blocks[1:]:
            d, *rest = ways[b]
            for q in rest:
                while q is not d:
                    if height[q] >= height[d]:
                        q = above[q]
                    else:
                        d = above[d]
            above[b], height[b] = d, height[d] + 1
        # The loops around every block, innermost first, and what is in each.
        self.around = {b: () for b in blocks}
        self.body: dict[Block, set[Block]] = {}
        for head in blocks:
            if head not in loops:
                continue
            body, work = {head}, list(back[head])
            while work:
                b = work.pop()
                if b not in body:
                    body.add(b)
                    work += ways[b]
                    if b in loops:
                        work += back[b]
            self.body[head] = body
            for b in body:
                self.around[b] = (head, *self.around[b])

    def covers(self, a: Block, b: Block) -> bool:
        """Every way to b leads through a."""
        while self.height[b] > self.height[a]:
            b = self.above[b]
        return a is b


def uses(text: str) -> list[str]:
    # Most instructions use neither form. The two markers are mandatory
    # parts of the expressions checked by WORD and SIGNED.
    names = ["q" + (m[1] or m[3])[1:] for m in WORD.finditer(text)] if "/4" in text else []
    if SIGN in text:
        names.extend("u" + m[1][1:] for m in SIGNED.finditer(text))
    return names


def writes(line: str) -> list[str]:
    m = WRITTEN.match(line)
    return [k + n[1:] for n in m[1].split(",") if n[0] == "v" for k in "qu"] if m else []


def formula(name: str) -> str:
    return f"{name}=v{name[1:]}/4" if name[0] == "q" else f"{name}=(v{name[1:]}+{S})%{W}"


def replace(text: str, have) -> str:
    """The text with the registers for what they hold."""
    def word(m):
        v = m[1] or m[3]
        if "q" + v[1:] not in have:
            return m[0]
        n = int(m[2] or 0)
        n = n // 4 if n % 4 == 0 else n / 4
        new = f"q{v[1:]}" + (f"{n:+}" if n else "")
        around = text[m.start()-1:m.start()], text[m.end():m.end()+1]
        return new if around in (("[", "]"), ("=", "")) or not n else f"({new})"

    if "/4" in text:
        text = WORD.sub(word, text)
    if SIGN in text:
        text = SIGNED.sub(lambda m: "u" + m[1][1:] if "u" + m[1][1:] in have else m[0], text)
    return text


def share(blocks: list[Block], room: int) -> tuple[list[Block], list[str]]:
    """Add at most `room` such registers. Returns the blocks and their names."""
    if room <= 0:
        return blocks, []
    need = {b: [uses(line) for line in b.lines] + [uses(b.condition)] for b in blocks}
    count = defaultdict(int)
    graph = Graph(blocks)
    for b in blocks:
        weight = 8 ** min(6, len(graph.around[b]))
        for names in need[b]:
            for n in names:
                count[n] += weight
    names = {n for n, c in count.items() if c > 1}
    if len(names) > room:
        names = set(sorted(names, key=lambda n: (-count[n], n))[:room])
    if not names:
        return blocks, []
    lost = {b: [writes(line) for line in b.lines] + [[]] for b in blocks}
    need = {b: [[n for n in line if n in names] for line in lines] for b, lines in need.items()}
    changed = {b: {n for line in lines for n in line} & names for b, lines in lost.items()}

    # Into a loop from outside, when every round needs it. Outer loops first.
    before = defaultdict(list)
    held = {head: set() for head in graph.loops}
    for head in blocks:
        if head not in graph.loops:
            continue
        body, ends = graph.body[head], graph.back[head]
        written = set().union(*(changed[b] for b in body))
        for n in sorted({n for b in body for line in need[b] for n in line} - written):
            if any(n in held[h] for h in graph.around[head][1:]):
                continue
            if any(any(n in line for line in need[b]) and all(graph.covers(b, e) for e in ends) for b in body):
                held[head].add(n)
                before[head].append(n)
    if before:
        place = {b: i for i, b in enumerate(blocks)}
        out = []
        for b in blocks:
            for head in [b] if b in before else []:
                # One new block that every way from outside leads through.
                step = Block([formula(n) for n in before[head]], [head], depth=max(0, head.depth - 1))
                for q in graph.ways[head]:
                    q.targets = [step if t is head else t for t in q.targets]
                need[step] = [[] for _ in step.lines] + [[]]
                lost[step] = [[] for _ in step.lines] + [[]]
                changed[step] = set()
                out.append(step)
            out.append(b)
        blocks = out
        graph = Graph(blocks)
    given = {b: set() for b in blocks}
    for head, new in before.items():
        for q in graph.ways[head]:
            given[q] |= set(new)

    # What is at hand at the start of every block, on all ways to it.
    def after(b, have):
        have = have | given[b]
        for line, gone in zip(need[b], lost[b]):
            if line:
                have.update(line)
            if gone:
                have.difference_update(gone)
        return have

    ways = defaultdict(list)
    for b in blocks:
        for t in dict.fromkeys(b.targets):
            ways[t].append(b)
    ready = {b: set(names) for b in blocks}
    ready[blocks[0]] = set()
    work = list(blocks)
    while work:
        todo = {}
        for b in work:
            out = after(b, ready[b])
            for t in dict.fromkeys(b.targets):
                if not ready[t] <= out:
                    ready[t] = ready[t] & out
                    todo[t] = True
        work = list(todo)
    # And what some way from its end still asks for.
    asked = {b: set() for b in blocks}
    work = list(reversed(blocks))
    while work:
        todo = {}
        for b in work:
            later = set().union(*(asked[t] for t in b.targets)) if b.targets else set()
            for line, gone in zip(reversed(need[b]), reversed(lost[b])):
                if gone:
                    later.difference_update(gone)
                if line:
                    later.update(line)
            later -= given[b]
            if not later <= asked[b]:
                asked[b] |= later
                for q in ways[b]:
                    todo[q] = True
        work = list(todo)

    taken = set()
    for b in blocks:
        later = set().union(*(asked[t] for t in b.targets)) if b.targets else set()
        wanted = []
        for line, gone in zip(reversed(need[b]), reversed(lost[b])):
            if gone:
                later = later.difference(gone)
            wanted.append(later)
            if line:
                later = later.union(line)
        wanted.reverse()
        have, lines = ready[b] | given[b], []
        for i, (line, gone) in enumerate(zip(need[b], lost[b])):
            for n in dict.fromkeys(line):
                if n not in have and (n in wanted[i] or line.count(n) > 1):
                    lines.append(formula(n))
                    have.add(n)
                    taken.add(n)
            if i < len(b.lines):
                lines.append(replace(b.lines[i], have) if line else b.lines[i])
            elif line:
                b.condition = replace(b.condition, have)
            if gone:
                have.difference_update(gone)
        b.lines = lines
        taken |= given[b]
    return blocks, sorted(taken, key=lambda n: (int(n[1:]), n[0]))
