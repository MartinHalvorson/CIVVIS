"""Emit Lua 5.1 functions for the planner's control-flow graphs.

No dynamic loading or interpreter in the game. Lua 5.1 lacks goto and limits
locals, jumps and nesting. Use ordinary if/else for single-entry paths, a while
loop for a loop that is entered at one place and left for good, and a small
numeric dispatch for the other join points. Only oversized functions need
several chunks, with a shared frame to carry their registers across them.
"""
from __future__ import annotations

from collections import Counter
import re

from .lower import I64, Block, Function

ASSIGN = re.compile(r"((?:[vwst]\d+)(?:,[vwst]\d+)*)=(?!=)")
REGISTER = re.compile(r"\b[vwst]\d+\b")


def compact(blocks: list[Block]) -> list[Block]:
    """Resolve trivial jumps, then coalesce simple fall-throughs."""
    empty = {}
    for b in reversed(blocks):
        if len(b.targets) == 1 and not b.lines and not b.loop and b is not blocks[0]:
            dest = b.targets[0]
            if dest is not b and empty.get(dest, dest) is not b:
                empty[b] = empty.get(dest, dest)
    live = [b for b in blocks if b not in empty]
    for b in live:
        b.targets = [empty.get(t, t) for t in b.targets]
        if b.targets and all(t is b.targets[0] for t in b.targets):
            b.targets = b.targets[:1]
            b.switch = False
    incoming = Counter(t for b in live for t in b.targets)
    incoming[blocks[0]] += 1
    out = []
    for b in reversed(live):
        if len(b.targets) == 1:
            t = b.targets[0]
            if t.index > b.index and incoming[t] == 1 and not t.loop and len(t.lines) + len(b.lines) < 400:
                b.lines.extend(t.lines)
                b.targets, b.condition, b.switch = t.targets, t.condition, t.switch
                b.count += t.count
                incoming[t] = 0
        out.append(b)
    return [b for b in reversed(out) if incoming[b]]


def short_exit(b: Block) -> bool:
    """A return or a trap costs less where it happens than as a destination."""
    return not b.targets and len(b.lines) <= 2 and not b.loop


def diamonds(blocks: list[Block]) -> list[Block]:
    """Emit a local if/else when both arms continue in the same place.

    Do this after checking register initialization, while the two arms are
    still distinct paths. Never move a loop head or duplicate another entry.
    Bound the number of lines folded into an arm so the Lua parser's nesting
    and jump limits remain well out of reach.
    """
    incoming = Counter(t for b in blocks for t in b.targets)
    incoming[blocks[0]] += 1

    def arm(parent, child):
        return (child.index > parent.index and not child.loop and incoming[child] == 1
                and len(child.targets) == 1 and len(child.lines) <= 40)

    for b in reversed(blocks):
        if len(b.targets) != 2 or b.switch:
            continue
        yes, no = b.targets
        y = yes.targets[0] if arm(b, yes) else None
        n = no.targets[0] if arm(b, no) else None
        if y is no:
            tail = no
        elif n is yes:
            tail = yes
        elif y is not None and y is n:
            tail = y
        else:
            continue
        b.lines.append(f"if {b.condition} then")
        if yes is not tail:
            b.lines.extend(yes.lines)
            incoming[yes] = 0
        if no is not tail:
            b.lines.append("else")
            b.lines.extend(no.lines)
            incoming[no] = 0
        b.lines.append("end")
        incoming[tail] -= 1
        b.targets = [tail]
        if (tail.index > b.index and not tail.loop and incoming[tail] == 1
                and len(b.lines) + len(tail.lines) <= 100):
            incoming[tail] = 0
            b.lines.extend(tail.lines)
            b.targets, b.condition, b.switch = tail.targets, tail.condition, tail.switch
    return [b for b in blocks if incoming[b]]


def groups(blocks: list[Block]) -> list[Block]:
    """Only destinations of non-inlined edges need a program counter."""
    incoming = Counter(t for b in blocks for t in b.targets)
    limit = 12
    depth = Counter()
    for b in blocks:
        if not b.switch and depth[b] < limit:
            for t in b.targets:
                if incoming[t] == 1 and b.index < t.index and not t.loop:
                    depth[t] = depth[b] + 1
    switched = {t for b in blocks if b.switch for t in b.targets}
    roots = []
    for b in blocks:
        if depth[b] or (short_exit(b) and b not in switched and b is not blocks[0]):
            b.index = -1
        else:
            b.index = len(roots)
            roots.append(b)
    return roots


def dispatch(parts: list[tuple[int, str]]) -> str:
    """Balanced by target count so a large match stays cheap to enter."""
    if len(parts) == 1:
        return parts[0][1]
    k = len(parts) // 2
    return (f"if p<{parts[k][0]} then\n" + dispatch(parts[:k]) +
            "else\n" + dispatch(parts[k:]) + "end\n")


def zeroed(blocks: list[Block], params: set[str]) -> list[str]:
    """Locals some path can read before writing them. wasm starts them at zero."""
    facts = {}
    for b in blocks:
        first, wrote = set(), set()
        for line in b.lines:
            m = ASSIGN.match(line)
            first |= {n for n in REGISTER.findall(line[m.end():] if m else line) if n not in wrote}
            if m:
                wrote |= set(m[1].split(","))
        first |= {n for n in REGISTER.findall(b.condition) if n not in wrote}
        facts[b] = first, wrote
    every = params.union(*(w for _, w in facts.values()))
    known = {b: set(every) for b in blocks}
    known[blocks[0]] = set(params)
    work = list(blocks)
    while work:
        todo = []
        for b in work:
            out = known[b] | facts[b][1]
            for t in b.targets:
                if not known[t] <= out:
                    known[t] &= out
                    todo.append(t)
        work = todo
    need = set().union(*(facts[b][0] - known[b] for b in blocks))
    return sorted(need, key=lambda n: (int(n[1:]), n[0]))


class Output:
    def __init__(self, fn: Function):
        self.fn = fn
        self.aux: list[str] = []
        blocks = compact(fn.blocks)
        self.given = []
        for i in range(fn.params):
            self.given.append(f"v{i}")
            if fn.types[i] == I64:
                self.given.append(f"w{i}")
        self.zeros = zeroed(blocks, set(self.given))
        self.roots = groups(diamonds(blocks))
        self.head = None
        self.closed = False

    def jump(self, target: Block) -> str:
        if target is self.head:
            return ""                      # the end of the while body
        if target.index < 0:
            return self.body(target)
        return f"p={target.index}\n" + ("break\n" if self.head else "")

    def back(self, b: Block, seen: set) -> bool:
        """Does a path from b, without leaving this group, return to its head?"""
        return any(t is self.probe or (t.index < 0 and self.back(t, seen)) for t in b.targets)

    def root(self, b: Block) -> str:
        """A group, as a loop of its own when nothing else jumps to its head."""
        self.probe = b
        if b.loop and not b.switch and self.back(b, set()) and not self.switches(b):
            self.head = b
            text = "while true do\n" + self.body(b) + "end\n"
            self.head = None
            return text
        return self.body(b)

    def switches(self, b: Block) -> bool:
        return b.switch or any(t.index < 0 and self.switches(t) for t in b.targets)

    def body(self, b: Block) -> str:
        text = ""
        if b.loop:
            n = max(8, min(512, b.count))
            text = f"m.fuel=m.fuel-{n} if m.fuel<=0 then M.tick(m) end\n"
        if b.lines:
            text += "\n".join(b.lines) + "\n"
        if b.switch:
            key = f"J[{self.fn.index}][{len(self.aux)+1}]"
            entries = ",".join(str(t.index) for t in b.targets[:-1])
            self.aux.append(f"{key}={{{entries}}}\n")
            text += f"p={key}[({b.condition})+1] or {b.targets[-1].index}\n"
        elif len(b.targets) == 2:
            yes, no = (self.jump(t) for t in b.targets)
            if yes and no:
                text += f"if {b.condition} then\n{yes}else\n{no}end\n"
            elif yes:
                text += f"if {b.condition} then\n{yes}end\n"
            else:
                text += f"if not({b.condition}) then\n{no}end\n"
        elif b.targets:
            text += self.jump(b.targets[0])
        return text

    def chunks(self):
        f = self.fn
        parts = [(b.index, self.root(b)) for b in self.roots]
        if self.aux:
            yield f"J[{f.index}]={{}}\n"
            yield from self.aux
        head = f"F[{f.index}]=function({','.join(['m'] + self.given)})\n"
        code = dispatch(parts)
        names = [n for n in sorted(f.names, key=lambda n: (n[0], int(n[1:]))) if n not in self.given]
        temps = "local x,y\n" if f.temps else ""
        if len(code) > 120_000:
            where = {n: i + 1 for i, n in enumerate(self.given + names)}
            head += "local r={" + ",".join(self.given) + "}\n"
            head += "".join(f"r[{where[n]}]=0\n" for n in self.zeros)
            yield from self.chunked(head, parts, where, temps)
            return
        if len(self.given) + len(names) > 150:
            # The registers used most stay registers.
            used = Counter(REGISTER.findall(code))
            keep = set(self.given) | set(sorted(names, key=lambda n: -used[n])[:max(0, 140 - len(self.given))])
            where = {n: i + 1 for i, n in enumerate(n for n in names if n not in keep)}
            head += "local r={}\n" + "".join(f"r[{where[n]}]=0\n" for n in self.zeros if n in where)
            code = frame(code, where)
            names = [n for n in names if n in keep]
        zero = [n for n in self.zeros if n in names]
        rest = [n for n in names if n not in zero]
        if zero:
            head += f"local {','.join(zero)}=" + ",".join("0" for _ in zero) + "\n"
        if rest:
            head += "local " + ",".join(rest) + "\n"
        head += temps
        if len(parts) > 1 or "p=" in code:
            code = "local p=0\nwhile true do\n" + code + "end\n"
        yield head + code + "end\n"

    def chunked(self, head: str, parts: list[tuple[int, str]], where: dict, temps: str):
        """Split at join points. A nil counter means the whole function returned."""
        f = self.fn
        width = 128
        while width > 1 and any(
            sum(len(body) for _, body in parts[i:i+width]) > 100_000
            for i in range(0, len(parts), width)
        ):
            width //= 2
        yield f"L[{f.index}]={{}}\n"
        for i in range(0, len(parts), width):
            text = dispatch(parts[i:i+width])
            text = re.sub(r"(?m)^return ?(.*)$", lambda m: "return nil" + ("," + m[1] if m[1] else ""), text)
            text = frame(text, where)
            yield (f"L[{f.index}][{i // width}]=function(m,r,p)\n{temps}"
                   f"while p>={i} and p<{i+width} do\n" + text + "end\nreturn p\nend\n")
        yield (head + "local p,result,high=0\n"
               f"while p do p,result,high=L[{f.index}][(p-p%{width})/{width}](m,r,p) end\n"
               "return result,high\nend\n")


def frame(code: str, where: dict[str, int]) -> str:
    return REGISTER.sub(lambda m: f"r[{where[m[0]]}]" if m[0] in where else m[0], code)
