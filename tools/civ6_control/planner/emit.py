"""Emit Lua 5.1 functions for the planner's control-flow graphs.

No dynamic loading or interpreter in the game. Lua 5.1 lacks goto and limits
locals, jumps and nesting. `Flow` finds the if, else and while a graph came
from. Where a path has to pass over code that others stop at, a small number
says so. Only oversized functions need several chunks, with a shared frame to
carry their registers across them and a numeric dispatch in between.
"""
from __future__ import annotations

from collections import Counter, defaultdict
import re

from .lower import I64, Block, Function, negate
from .ordering import ASSIGN, compare_keys
from .reuse import Graph, share
from .searches import search_nodes
from .fields import test_fields

LEFT = "\0"            # where a loop in eights is left
REGISTER = re.compile(r"\b[qstuvw]\d+\b")
DIRECT_RETURN = re.compile(r"(?m)^s0=([qstuvw]?\d+)\nreturn s0$")

# The table lookup compares eight bytes at once. Both XOR results must
# be overwritten by the mask itself. Restrict high inputs to high words
# so neither can depend on the assignment of the low word.
MATCH_BYTES = re.compile(
    r"(?m)^(v\d+)=N\.bxor\(([vs]\d+),([vs]\d+)\)\n"
    r"(w\d+)=N\.bxor\(([wt]\d+),([wt]\d+)\)\n"
    r"\1,\4=N\.zero_byte_mask\(\1,\4\)$"
)

# IdMap multiplies an unsigned ID by 0x9e3779b97f4a7c15 and masks the
# XOR of the two words. Accept only two adjacent, complete assignments
# to registers. Either word of the product may be needed again.
ROSTER_SLOT = re.compile(
    r"(?m)^([vs]\d+),([wt]\d+)=N\.mul64\(([vswt]\d+),0,2135587861,2654435769\)\n"
    r"([vs]\d+)=N\.masked_xor\(([vswt]\d+),(?:\1,\2|\2,\1)\)$"
)

# A loop that stores one value in place after place. Neither the address nor
# the count wraps, or the translator would say so: the count is at least one.
FILL = re.compile(
    r"(?:m\[(?P<word>v\d+)/4\]=(?P<value>[stuvw]?\d+)\n"
    r"|z=(?P<half>v\d+)%4\nx=\((?P=half)-z\)/4\ny=m\[x\]\nif z==0 then "
    r"m\[x\]=y-y%65536\+(?P<low>[stuvw]?\d+)%65536 else m\[x\]=y%65536\+(?P=low)%65536\*65536 end\n)"
    r"(?P<at>v\d+)=\((?P=at)\+(?P<size>[24])\)\n"
    r"(?P<left>v\d+)=\((?P=left)-1\)\n"
    r"if (?P=left)==0 then\n(?P<then>(?:(?!if |else|end|while |for |return)[^\n\0]*\n)*)\0end\n"
)


def filled(body: str) -> str | None:
    """The same stores by one of the two fills of Memory.lua."""
    found = FILL.fullmatch(body)
    if not found:
        return None
    wide = found["word"] is not None
    at, left, value = found["at"], found["left"], found["value"] if wide else found["low"]
    if at != (found["word"] or found["half"]) or found["size"] != "24"[wide] or len({at, left, value}) < 3:
        return None
    return (f"M.fill{32 if wide else 16}(m,{at},{value},{left})\n"
            f"{at}=({at}+({left}*{found['size']}))\n{left}=0\n{found['then']}")


def roster_slot(match: re.Match[str]) -> str:
    lo, hi, key, out, mask = match.groups()
    # The mask must already have its final value before the multiplication.
    # Keep the three destinations distinct for a single Lua assignment.
    if mask in (lo, hi) or out in (lo, hi):
        return match[0]
    return f"{lo},{hi},{out}=N.roster_slot({key},{mask})"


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


def reached(blocks: list[Block]) -> list[Block]:
    """The blocks some path leads to, with an exit of its own for each block
    that takes a short one."""
    seen, work = {blocks[0]}, [blocks[0]]
    while work:
        for t in work.pop().targets:
            if t not in seen:
                seen.add(t)
                work.append(t)
    own = defaultdict(list)
    for b in blocks:
        if b in seen:
            for t in dict.fromkeys(b.targets):
                if short_exit(t):
                    copy = Block(t.lines, count=t.count, depth=t.depth)
                    b.targets = [copy if u is t else u for u in b.targets]
                    own[t].append(copy)
    return [c for b in blocks if b in seen for c in own.get(b) or [b]]


SHARE = 96              # of the 1024 steps between two chances for the game to draw


def weight(b: Block) -> int:
    """The steps of a round."""
    return max(8, min(512, b.count))


def charge(b: Block) -> str:
    """A loop tells the turn controller of its work, a share at a time.

    This is M.step written out: late in a game a turn comes here millions of
    times, and the call cost more than the work. The counter holds what is
    left of the budget while it is not counting. It is one for all loops of
    a function: most end after a few rounds, and only together tell of any.
    """
    return (f"n=n-{weight(b)} if n<=0 then n=m.fuel+n-{SHARE} "
            f"if n>0 then m.fuel=n else M.tick(m) end n={SHARE} end\n")


def eights(b: Block, body: str, within: int = 0, nested: bool = False) -> str:
    """A loop with no other loop in it takes its rounds in eights. (The way
    out of it may stand in its text and hold loops of its own.)

    One step of a counted loop takes the place of the four that count a
    round, test the counter and go back to the top. `no` tells a loop that
    was left from one that has done its eight and goes on. It tells of every
    whole eight, and leaves the rest, four rounds on average, to the loop
    around it.

    Lua keeps four of its 200 locals for a counted loop. Where many stand
    behind the way out, this one counts by hand.
    """
    if fill := filled(body):
        return fill
    if body.count("for ni=") > 8:
        return "while 1 do\n" + charge(b) + body.replace(LEFT, "break\n") + "end\n"
    work = weight(b) + within
    left = LEFT in body
    rest = f"n=n-{4*work} " if nested else ""
    return ("while 1 do\n" + ("no=nil\n" if left else "") + "for ni=1,8 do\n"
            + body.replace(LEFT, "no=1\nbreak\n") + "end\n" + (f"if no then {rest}break end\n" if left else "")
            + f"no=m.fuel-{8*work} if no>0 then m.fuel=no else M.tick(m) end\nend\n")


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


def _split(test: str, low: str, high: str, *, subtree: bool) -> str:
    """A right subtree is exactly one if, so it can share this branch's end.
    A leaf can start with an if but still have more statements after it."""
    head = f"if {test} then\n{low}"
    return head + ("else" + high if subtree else f"else\n{high}end\n")


def dispatch(parts: list[tuple[int, str, int]]) -> str:
    """Balanced by how often a part is likely to be entered: eight times as
    often for every loop it stands in. A large match stays cheap that way, and
    what goes round in an inner loop is found first."""
    if len(parts) == 1:
        return parts[0][1]
    weight = [8 ** min(depth, 6) for _, _, depth in parts]
    total, below, k, best = sum(weight), 0, 1, None
    for i in range(1, len(parts)):
        below += weight[i-1]
        if best is None or abs(total - 2 * below) < best:
            k, best = i, abs(total - 2 * below)
    return _split(f"p<{parts[k][0]}", dispatch(parts[:k]), dispatch(parts[k:]),
                  subtree=len(parts) - k > 1)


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


def nesting(text: str) -> int:
    """How many blocks stand around the innermost line."""
    depth = most = 0
    for line in text.split("\n"):
        if line == "end":
            depth -= 1
        elif line.endswith((" then", " do")) and not line.startswith("elseif "):
            depth += 1
            most = max(most, depth)
    if depth:
        raise AssertionError("blocks do not pair up")
    return most


class TooDeep(Exception):
    """More nested blocks than are safe in one Lua function."""


class Flow:
    """Nested Lua for a control-flow graph, without a dispatch.

    With one head to every loop, dominators are enough (Ramsey, Beyond
    Relooper, 2022). A block with one way in stands where that way leads. Any
    other stands behind the code of its dominator, and a path that ends just
    before it falls into it. A path to something further on writes its number
    to p first, and what it must not enter on the way tests p. Numbers grow
    with the place in the text, so a p left over from earlier lets everything
    pass.
    """
    NESTED = 12          # ifs around a block before it moves behind them
    DEEPEST = 60         # blocks around a line; Lua's parser stops at 200

    def __init__(self, index: int, blocks: list[Block]):
        self.index = index
        self.aux: list[str] = []
        graph = Graph(blocks)
        loops, ways, above, self.around = graph.loops, graph.ways, graph.above, graph.around
        self.loops = loops
        # Those with another loop inside keep their own counter.
        self.eights = set(loops) - {head for b in loops for head in self.around[b] if head is not b}
        self.within = defaultdict(int)      # work of searches in such a loop
        for b in blocks:
            for loop in self.around[b][:1]:
                if loop in self.eights:
                    self.within[loop] += b.untold
        self.inside = defaultdict(list)     # behind a block's own branches
        self.behind = defaultdict(list)     # behind the end of a loop
        self.level = {blocks[0]: None}      # the loop whose text a block stands in
        self.inline = set()
        nested = {blocks[0]: 0}
        for b in blocks[1:]:
            d, own = above[b], self.around[b][1:] if b in loops else self.around[b]
            self.level[b] = d if d in loops else self.level[d]
            if len(ways[b]) == 1 and nested[d] < self.NESTED and (b not in loops or own == self.around[d]):
                self.inline.add(b)
                nested[b] = nested[d] + 1
                continue
            nested[b] = 0
            left = [head for head in self.around[d] if head not in own]
            if left:
                self.behind[left[-1]].append(b)
                self.level[b] = self.level[left[-1]]
            else:
                self.inside[d].append(b)
        self.number, self.again = {}, {}
        work, n = [(blocks[0], False)], 0
        while work:
            b, placed = work.pop()
            if placed is None:
                n += 1
                self.again[b] = n
                continue
            if placed:
                n += 1
                self.number[b] = n
            then = [(t, False) for t in dict.fromkeys(b.targets) if t in self.inline and above[t] is b]
            then += [(t, True) for t in self.inside[b]]
            if b in loops:
                then += [(b, None)] + [(t, True) for t in self.behind[b]]
            work += reversed(then)
        self.left = defaultdict(set)        # where the breaks of a loop go
        self.text, rest = self.region(blocks[0], None, None, None, 0)
        if rest:
            raise AssertionError("a path runs out of the function")
        if nesting(self.text) > self.DEEPEST:
            raise TooDeep

    def jump(self, t: Block, after, broken, loop) -> tuple[str, set]:
        again = loop is not None and t in self.around[loop]
        number = self.again[t] if again else self.number[t]
        if t is loop if again else self.level[t] is loop:
            return ("" if t is after else f"p={number}\n"), {t}
        self.left[loop].add(t)
        leave = LEFT if loop in self.eights else "break\n"
        return (leave if t is broken else f"p={number}\n" + leave), set()

    def leaf(self, t: Block, after, broken, loop, deep) -> tuple[str, set]:
        if t in self.inline and not (loop is not None and t in self.around[loop]):
            return self.region(t, after, broken, loop, deep)
        return self.jump(t, after, broken, loop)

    def tree(self, b: Block, after, broken, loop, deep) -> tuple[str, set]:
        """A block and its branches, up to where they meet again."""
        if deep > 200:
            raise TooDeep
        text = ""
        if b in self.loops and b not in self.eights:
            text = charge(b)
        if b.lines:
            text += "\n".join(b.lines) + "\n"
        if b.untold and self.around[b] and self.around[b][0] not in self.eights:
            text += f"n=n-{b.untold}\n"
        if b.switch:
            cases = list(dict.fromkeys(b.targets))
            key = f"J[{self.index}][{len(self.aux)+1}]"
            self.aux.append(f"{key}={{{','.join(str(cases.index(t)) for t in b.targets[:-1])}}}\n")
            text += f"x={key}[({b.condition})+1] or {cases.index(b.targets[-1])}\n"
            more, rest = self.match(list(enumerate(cases)), after, broken, loop, deep + 1)
            return text + more, rest
        if len(b.targets) == 2:
            (yes, a), (no, c) = (self.leaf(t, after, broken, loop, deep + 1) for t in b.targets)
            if yes and not a:
                # Nothing comes back from the first branch.
                text += f"if {b.condition} then\n{yes}end\n{no}"
            elif no and not c:
                text += f"if {negate(b.condition)} then\n{no}end\n{yes}"
            elif yes and no:
                text += f"if {b.condition} then\n{yes}else\n{no}end\n"
            elif yes:
                text += f"if {b.condition} then\n{yes}end\n"
            elif no:
                text += f"if {negate(b.condition)} then\n{no}end\n"
            return text, a | c
        if b.targets:
            more, rest = self.leaf(b.targets[0], after, broken, loop, deep)
            return text + more, rest
        return text, set()

    def match(self, cases, after, broken, loop, deep) -> tuple[str, set]:
        if len(cases) == 1:
            return self.leaf(cases[0][1], after, broken, loop, deep)
        k = len(cases) // 2
        low, a = self.match(cases[:k], after, broken, loop, deep + 1)
        high, c = self.match(cases[k:], after, broken, loop, deep + 1)
        return _split(f"x<{cases[k][0]}", low, high, subtree=len(cases) - k > 1), a | c

    def region(self, b: Block, after, broken, loop, deep) -> tuple[str, set]:
        """Everything a block dominates. Returns its text and where the paths
        that reach the end of it are going."""
        out = []
        while b is not None:
            if b in self.loops:
                queue = self.behind[b]
                exit_ = queue[0] if queue else after
                body, rest = self.tree(b, self.inside[b][0] if self.inside[b] else b, exit_, b, deep + 1)
                body, rest, last = self.queue([body], rest, self.inside[b], b, exit_, b, deep + 1)
                if last is not None:
                    more, rest = self.region(last, b, exit_, b, deep + 1)
                    body += more
                if not rest <= {b}:
                    raise AssertionError("a path misses the end of its loop")
                body = ("p=0\n" if "if p" in body else "") + body
                out.append(eights(b, body, self.within[b], len(self.around[b]) > 1) if b in self.eights else "while 1 do\n" + body + "end\n")
                rest = set(self.left[b])
                # Some go on to leave the loop around this one as well.
                far = {t for t in rest if (t is not loop if loop and t in self.around[loop]
                                           else self.level[t] is not loop)}
                if far:
                    leave = LEFT if loop in self.eights else "break\n"
                    out.append(leave if far == rest else f"if p>{self.again[loop]} then\n{leave}end\n")
                    self.left[loop] |= far
                    rest -= far
            else:
                queue = self.inside[b]
                text, rest = self.tree(b, queue[0] if queue else after, broken, loop, deep)
                out.append(text)
            text, rest, b = self.queue(out, rest, queue, after, broken, loop, deep)
            out = [text]
        return "".join(out), rest

    def queue(self, out, rest, blocks, after, broken, loop, deep):
        """Places blocks one behind the other. The last one is handed back
        when nothing has to pass it, for the caller to go on with."""
        for i, b in enumerate(blocks):
            then = blocks[i+1] if i + 1 < len(blocks) else after
            if b not in rest:
                raise AssertionError("no path leads to a block")
            if rest == {b} and i + 1 == len(blocks):
                return "".join(out), rest, b
            text, more = self.region(b, then, broken, loop, deep + 1)
            out.append(f"if p<={self.number[b]} then\n{text}end\n")
            rest = rest - {b} | more
        return "".join(out), rest, None


class Output:
    def __init__(self, fn: Function):
        self.fn = fn
        self.aux: list[str] = []
        blocks = reached(compact(fn.blocks))
        self.given = []
        for i in range(fn.params):
            self.given.append(f"v{i}")
            if fn.types[i] == I64:
                self.given.append(f"w{i}")
        self.zeros = zeroed(blocks, set(self.given))
        room = 150 - len(fn.names | set(self.given))
        if room > 0 and sum(len(line) for b in blocks for line in b.lines) < 100_000:
            blocks, shared = share(blocks, room)
            fn.names |= set(shared)
        compare_keys(blocks, fn.types)
        self.blocks = blocks = search_nodes(blocks)
        test_fields(blocks)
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
            text = "while 1 do\n" + self.body(b) + "end\n"
            self.head = None
            return text
        return self.body(b)

    def switches(self, b: Block) -> bool:
        return b.switch or any(t.index < 0 and self.switches(t) for t in b.targets)

    def body(self, b: Block) -> str:
        text = ""
        if b.loop:
            text = charge(b)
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
        parts, aux = [], self.aux
        try:
            flow = Flow(f.index, self.blocks)
            code, aux = flow.text, flow.aux
        except TooDeep:
            code = None
        if code is None or len(code) > 120_000:
            self.roots = groups(diamonds(self.blocks))
            parts, aux = [(b.index, self.root(b), b.depth) for b in self.roots], self.aux
            code = dispatch(parts)
        if aux:
            yield f"J[{f.index}]={{}}\n"
            yield from aux
        head = f"F[{f.index}]=function({','.join(['m'] + self.given)})\n"
        names = [n for n in sorted(f.names, key=lambda n: (n[0], int(n[1:]))) if n not in self.given]
        temps = ["x", "y", "z"] if f.temps or any(b.switch for b in self.blocks) else []
        loops = any(b.loop for b in f.blocks)
        if len(code) > 120_000:
            # A round may leave its chunk and come back with a fresh counter.
            chunk_locals = f"local {','.join(temps)}\n" if temps else ""
            chunk_locals += "local n=1\n" if loops else ""
            where = {n: i + 1 for i, n in enumerate(self.given + names)}
            head += "local r={" + ",".join(self.given) + "}\n"
            head += "".join(f"r[{where[n]}]=0\n" for n in self.zeros)
            yield from self.chunked(head, parts, where, chunk_locals)
            return
        if "N.zero_byte_mask(" in code:
            code = MATCH_BYTES.sub(r"\1=N.match_word(\2,\3,0)\n\4=N.match_word(\5,\6,\1)", code)
        if "N.masked_xor(" in code:
            code = ROSTER_SLOT.sub(roster_slot, code)
        # Each exit can return its register or integer directly. A call may
        # yield extra results, and split functions have a separate protocol.
        if "s0" in names and "return s0\n" in code:
            code = DIRECT_RETURN.sub(r"return \1", code)
            if "s0" not in code:
                names.remove("s0")
        used = Counter(REGISTER.findall(code))
        if len(self.given) + len(names) > 150:
            # The registers used most stay registers.
            keep = set(self.given) | set(sorted(names, key=lambda n: -used[n])[:max(0, 140 - len(self.given))])
            where = {n: i + 1 for i, n in enumerate(n for n in names if n not in keep)}
            head += "local r={}\n" + "".join(f"r[{where[n]}]=0\n" for n in self.zeros if n in where)
            code = frame(code, where)
            names = [n for n in names if n in keep]
        zero = [n for n in self.zeros if n in names]
        # Lua 5.1 looks up locals from last to first as it parses each use.
        # Put frequent names last, leaving arguments and initializers alone.
        rest = sorted((n for n in names if n not in zero), key=used.__getitem__) + temps
        if zero:
            head += f"local {','.join(zero)}=" + ",".join("0" for _ in zero) + "\n"
        if rest:
            head += "local " + ",".join(rest) + "\n"
        jumps = parts or re.search(r"\bp[<>=]", code)
        if "for ni=" in code:
            head += "local no\n"
        loops = re.search(r"\bn=n-", code)
        if loops and jumps:
            head += f"local n,p={SHARE},0\n"
        elif loops:
            head += f"local n={SHARE}\n"
        elif jumps:
            head += "local p=0\n"
        if parts:
            code = "while 1 do\n" + code + "end\n"
        # Falling off a Lua function returns no values. Do this last, so
        # every return inside a loop, branch or chunk still exits it.
        yield head + code.removesuffix("return \n") + "end\n"

    def chunked(self, head: str, parts: list[tuple[int, str, int]], where: dict, temps: str):
        """Split at join points. A nil counter means the whole function returned."""
        f = self.fn
        width = 128
        while width > 1 and any(
            sum(len(body) for _, body, _ in parts[i:i+width]) > 100_000
            for i in range(0, len(parts), width)
        ):
            width //= 2
        yield f"L[{f.index}]={{}}\n"
        for i in range(0, len(parts), width):
            text = dispatch(parts[i:i+width])
            text = re.sub(r"(?m)^return ?(.*)$", lambda m: "return nil" + ("," + m[1] if m[1] else ""), text)
            # A chunk runs until the next jump out of its range. Keep its
            # busiest registers local for that whole visit. Only a jump to
            # another chunk needs them back in r. A return ends the call.
            used = Counter(REGISTER.findall(text))
            keep = [name for name, uses in used.most_common(16) if uses >= 20]
            load = save = ""
            if keep:
                slots = [f"r[{where[name]}]" for name in keep]
                load = f"local {','.join(keep)}={','.join(slots)}\n"
                save = "".join(f"{slot}={name}\n" for slot, name in zip(slots, keep, strict=True))
            text = frame(text, {name: slot for name, slot in where.items() if name not in keep})
            yield (f"L[{f.index}][{i // width}]=function(m,r,p)\n{temps}{load}"
                   f"while p>={i} and p<{i+width} do\n{text}end\n{save}return p\nend\n")
        yield (head + "local p,result,high=0\n"
               f"while p do p,result,high=L[{f.index}][(p-p%{width})/{width}](m,r,p) end\n"
               "return result,high\nend\n")


def frame(code: str, where: dict[str, int]) -> str:
    return REGISTER.sub(lambda m: f"r[{where[m[0]]}]" if m[0] in where else m[0], code)
