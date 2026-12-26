"""Emit Lua 5.1 functions for the planner's control-flow graphs.

No dynamic loading or interpreter in the game. Lua 5.1 lacks goto and limits
locals, jumps and nesting. Use ordinary if/else for single-entry paths and a
small numeric dispatch for join points. Only oversized functions need several
chunks, with a shared frame to carry their locals and stack slots across them.
"""
from __future__ import annotations

from collections import Counter
import re

from .lower import Block, Function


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
    roots = []
    for b in blocks:
        if depth[b]:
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


_REGISTER = re.compile(r"\b([vs])([0-9]+)\b")


def frame(code: str, nlocals: int) -> str:
    def move(match):
        slot = int(match[2]) + (nlocals if match[1] == "s" else 0)
        return f"r[{slot+1}]"
    return _REGISTER.sub(move, code)


class Output:
    def __init__(self, fn: Function):
        self.fn = fn
        self.aux: list[str] = []
        self.roots = groups(compact(fn.blocks))

    def jump(self, target: Block) -> str:
        return f"p={target.index}\n" if target.index >= 0 else self.body(target)

    def body(self, b: Block) -> str:
        text = ""
        if b.loop or b is self.roots[0]:
            text = f"M.step(m,{max(8, min(512, b.count))})\n"
        if b.lines:
            text += "\n".join(b.lines) + "\n"
        if b.switch:
            key = f"J[{self.fn.index}][{len(self.aux)+1}]"
            entries = ",".join(str(t.index) for t in b.targets[:-1])
            self.aux.append(f"{key}={{{entries}}}\n")
            text += f"p={key}[({b.condition})+1] or {b.targets[-1].index}\n"
        elif len(b.targets) == 2:
            yes, no = b.targets
            text += (f"if {b.condition} then\n" + self.jump(yes)
                     + "else\n" + self.jump(no) + "end\n")
        elif b.targets:
            text += self.jump(b.targets[0])
        return text

    def chunks(self):
        f = self.fn
        parts = [(b.index, self.body(b)) for b in self.roots]
        if self.aux:
            yield f"J[{f.index}]={{}}\n"
            yield from self.aux
        args = ",".join(["m"] + [f"v{i}" for i in range(f.params)])
        head = f"F[{f.index}]=function({args})\n"
        code = dispatch(parts)
        large = len(code) > 120_000
        if f.nlocals + f.slots > 150 or large:
            head += "local r={" + ",".join(f"v{i}" for i in range(f.params)) + "}\n"
            if f.nlocals > f.params:
                head += f"for i={f.params+1},{f.nlocals} do r[i]=0 end\n"
            if large:
                yield from self.chunked(head, parts)
                return
            code = frame(code, f.nlocals)
        else:
            count = f.nlocals - f.params
            if count:
                vs = ",".join(f"v{i}" for i in range(f.params, f.nlocals))
                head += f"local {vs}=" + ",".join(["0"] * count) + "\n"
            if f.slots:
                head += "local " + ",".join(f"s{i}" for i in range(f.slots)) + "\n"
        if len(parts) > 1 or "p=" in code:
            code = "local p=0\nwhile true do\n" + code + "end\n"
        yield head + code + "end\n"

    def chunked(self, head: str, parts: list[tuple[int, str]]):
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
            text = text.replace("return s0\n", "return nil,s0\n").replace("return\n", "return nil\n")
            text = frame(text, f.nlocals)
            yield (f"L[{f.index}][{i // width}]=function(m,r,p)\n"
                   f"while p>={i} and p<{i+width} do\n" + text + "end\nreturn p\nend\n")
        yield (head + "local p,result=0\n"
               f"while p do p,result=L[{f.index}][floor(p/{width})](m,r,p) end\n"
               "return result\nend\n")
