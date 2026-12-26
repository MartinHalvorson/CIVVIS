"""Lower validated wasm32 to a graph of Lua 5.1 basic blocks.

The operand stack has a fixed height at every label. Keep expressions local
to their block. Before a write, call or jump, spill any pending reads that
would see a new value, using the same numbered slots on every incoming edge.
A branch carrying a result may also have to discard intervening operands.
"""
from __future__ import annotations

import math
import re
from dataclasses import dataclass, field

from .wasm import MEMORY, NUMERIC, Module, Reader


def literal(value: int | float) -> str:
    if isinstance(value, int):
        return f"N.i64({value & 0xffffffff},{value >> 32})" if value >= 2**53 else str(value)
    if math.isnan(value):
        return "(0/0)"
    if math.isinf(value):
        return "(-1/0)" if value < 0 else "(1/0)"
    if value == 0 and math.copysign(1, value) < 0:
        # A 5.1 chunk interns the constants +0 and -0 as the same table key.
        return "(-1/math.huge)"
    return f"({value!r})" if value < 0 else repr(value)


def test(expr: str) -> str:
    if expr.endswith(" and 1 or 0)"):
        return expr[1:-12]
    return expr + "~=0"


COMPARE = {"eq": "==", "ne": "~=", "lt": "<", "gt": ">", "le": "<=", "ge": ">="}


# The JSON reader compares eight bytes at once. Match the exact arithmetic
# after the first local read and i64.const, independent of function indices.
# "word" means another read of that same local. A different expression goes
# through the regular numeric helpers.
_ONES = 0x0101010101010101
_ESCAPE_MASK = (
    "i64_xor", -_ONES, "i64_add",
    "word", -32 * _ONES, "i64_add", "i64_or",
    "word", 92 * _ONES, "i64_xor", -_ONES, "i64_add", "i64_or",
    "word", -1, "i64_xor", "i64_and", 128 * _ONES, "i64_and",
)


def escape_mask(r: Reader, word: str) -> bool:
    """Consume only a complete match, leaving the cursor intact on a miss."""
    if not re.fullmatch(r"v\d+", word):
        return False
    probe = Reader(r.data)
    probe.pos = r.pos
    for part in _ESCAPE_MASK:
        op = probe.byte()
        if part == "word":
            if op != 32 or probe.leb() != int(word[1:]):
                return False
        elif isinstance(part, int):
            if op != 0x42 or probe.constant(op) != part % (1 << 64):
                return False
        elif op not in NUMERIC or NUMERIC[op][1] != part:
            return False
    r.pos = probe.pos
    return True


def numeric(name: str, args: list[str]) -> str:
    ty, op = name[:3], name[4:]
    a = args[0]
    if op == "eqz":
        return f"({a}==0 and 1 or 0)"
    if name in ("i32_eq", "i32_ne") and args[1] == "2155905152":
        # The byte-search loop tests (((0x01010100 - x) | x) & 0x80808080)
        # against 0x80808080. Starting at the low byte, 0 - b sets the
        # high bit for 1..128, and b sets it for 128..255. Every nonzero
        # byte borrows one from the next 0x01, so the first zero is the
        # first failure. Match only a single register read on both sides.
        word = re.fullmatch(r"N\.i32_and\(N\.i32_or\(\(\(16843008-([vs]\d+)\)%W\),\1\),2155905152\)", a)
        if word:
            x = word[1]
            nonzero = (
                f"({x}%256~=0 and {x}%65536>=256 and "
                f"{x}%16777216>=65536 and {x}>=16777216)"
            )
            return f"({'not ' if op == 'ne' else ''}{nonzero} and 1 or 0)"
    if ty != "i64" and op.removesuffix("_u") in COMPARE:
        return f"({a}{COMPARE[op.removesuffix('_u')]}{args[1]} and 1 or 0)"
    if name == "i32_add":
        return f"(({a}+{args[1]})%W)"
    if name == "i32_sub":
        return f"(({a}-{args[1]})%W)"
    if name == "i32_mul" and any(v.isdigit() and int(v) <= 2**21 for v in args):
        return f"(({a}*{args[1]})%W)"
    if op in ("and", "shr_u", "shl") and ty == "i32" and args[1].isdigit():
        b = int(args[1])
        if op == "and":
            if (b & (b + 1)) == 0:
                return f"({a}%{b+1})"
            if (b & (b - 1)) == 0:
                return f"(({a}%{b*2})>={b} and {b} or 0)"
            unit = 2**32 - b
            if (unit & (unit - 1)) == 0:
                return f"(floor({a}/{unit})*{unit})"
        if op == "shl":
            return f"(({a}*{1 << (b % 32)})%W)"
        if op == "shr_u":
            return f"floor({a}/{1 << (b % 32)})"
    if name in ("f64_convert_i32_u", "i64_extend_i32_u", "f64_promote_f32"):
        return a
    # Keep floating arithmetic behind the numeric helpers. Lua 5.1 folds
    # constant expressions into an interned number, losing the sign of -0.
    return f"N.{name}({','.join(args)})"


@dataclass(eq=False, slots=True)
class Block:
    lines: list[str] = field(default_factory=list)
    # No successors for return or trap, one for jump, two for conditional,
    # otherwise a list of table targets including the default as last entry.
    targets: list[Block] = field(default_factory=list)
    condition: str = ""
    switch: bool = False
    count: int = 0
    loop: bool = False
    index: int = -1


@dataclass(slots=True)
class Label:
    op: int
    height: int
    result: int
    end: Block
    head: Block | None = None
    other: Block | None = None
    reachable: bool = False


class Function:
    def __init__(self, module: Module, index: int):
        self.module = module
        self.index = index
        self.params, self.results = module.types[module.signatures[index]]
        self.nlocals = self.params
        self.slots = 0
        self.blocks: list[Block] = []
        self.stack: list[str] = []
        self.labels: list[Label] = []
        self.here: Block | None = None
        self.r = Reader(module.code[index])
        self.read()

    def start(self, block: Block, height: int) -> None:
        self.here = block
        block.index = len(self.blocks)
        self.blocks.append(block)
        self.stack = [self.slot(i) for i in range(height)]

    def slot(self, i: int) -> str:
        self.slots = max(self.slots, i + 1)
        return f"s{i}"

    def spill(self, i: int) -> None:
        dst = self.slot(i)
        src = self.stack[i]
        if src != dst:
            self.here.lines.append(dst + "=" + src)
            self.stack[i] = dst

    def flush(self) -> None:
        for i, value in enumerate(self.stack):
            if not value.isdigit():
                self.spill(i)

    def sync(self) -> None:
        for i in range(len(self.stack)):
            self.spill(i)

    def push(self, value: str, eager=False) -> None:
        self.stack.append(value)
        if eager or len(value) > 160:
            # A pending expression lower on the stack may still reference a
            # slot it consumed (s0+s1 followed by a second load into s1).
            for i in range(len(self.stack) - 1):
                if "s" in self.stack[i] and not self.stack[i].startswith("s"):
                    self.spill(i)
            self.spill(len(self.stack) - 1)

    def popn(self, n: int) -> list[str]:
        if n == 0:
            return []
        if n > len(self.stack):
            raise ValueError("stack underflow")
        args = self.stack[-n:]
        del self.stack[-n:]
        return args

    def edge(self, depth: int) -> Block:
        target = self.labels[-1-depth]
        if target.op == 3:
            return target.head
        target.reachable = True
        if target.result and target.height + 1 != len(self.stack):
            move = Block([self.slot(target.height) + "=" + self.stack[-1]], [target.end])
            move.index = len(self.blocks)
            self.blocks.append(move)
            return move
        return target.end

    def branch(self, op: int) -> None:
        r = self.r
        if op == 14:
            depths = [r.leb() for _ in range(r.leb() + 1)]
        elif op == 15:
            depths = [len(self.labels) - 1]
        else:
            depths = [r.leb()]
        if self.here is None:
            return
        if op in (13, 14):
            c = self.stack.pop()
            self.here.condition = c if op == 14 else test(c)
        self.sync()
        self.here.targets = [self.edge(d) for d in depths]
        self.here.switch = op == 14
        if op == 13:
            after = Block()
            self.here.targets.append(after)
            self.start(after, len(self.stack))
        else:
            self.here = None

    def open(self, op: int) -> None:
        ty = self.r.byte()
        if ty not in (64, 124, 125, 126, 127):
            raise ValueError(f"unsupported block type {ty:#x}")
        if self.here and op == 4:
            self.here.condition = test(self.stack.pop())
        label = Label(op, len(self.stack), int(ty != 64), Block())
        self.labels.append(label)
        if self.here is None or op == 2:
            return
        self.sync()
        if op == 3:
            label.head = Block(loop=True)
            self.here.targets = [label.head]
            self.start(label.head, label.height)
        elif op == 4:
            yes, label.other = Block(), Block()
            self.here.targets = [yes, label.other]
            self.start(yes, label.height)

    def close(self, op: int) -> None:
        label = self.labels[-1]
        if self.here:
            if len(self.stack) != label.height + label.result:
                raise ValueError(f"invalid stack height {len(self.stack)} at end of block {label}")
            self.sync()
            label.reachable = True
            self.here.targets = [label.end]
        self.here = None
        if op == 5:
            if label.other is not None:
                self.start(label.other, label.height)
                label.other = None
            return
        self.labels.pop()
        if label.other is not None:
            label.other.targets = [label.end]
            label.other.index = len(self.blocks)
            self.blocks.append(label.other)
            label.reachable = True
        if label.reachable:
            self.start(label.end, label.height + label.result)

    def invoke(self, indirect: bool) -> None:
        r = self.r
        index = r.leb()
        if indirect:
            r.check(r.leb(), 0)
        if self.here is None:
            return
        sig = index if indirect else self.module.signatures[index]
        n, result = self.module.types[sig]
        fn = f"F[{index}]"
        if indirect:
            fn = f"M.indirect({self.stack.pop()},{self.module.type_ids[sig]})"
        args = ",".join(["m"] + self.popn(n))
        self.flush()
        call = f"{fn}({args})"
        if result:
            self.push(call, eager=True)
        else:
            self.here.lines.append(call)

    def memory(self, op: int) -> None:
        self.r.leb()  # declared alignment, arbitrary unaligned accesses are legal
        offset = self.r.leb()
        if self.here is None:
            return
        name = MEMORY[op - 0x28]
        value = self.stack.pop() if op >= 0x36 else None
        address = self.stack.pop()
        if offset:
            address += f"+{offset}"
        if value is None:
            # Keep the page lookup and the aligned path in one helper.
            self.push(f"M.{name}(m,{address})", eager=True)
        else:
            self.flush()
            self.here.lines.append(f"M.{name}(m,{address},{value})")

    def read(self) -> None:
        r = self.r
        for _ in range(r.leb()):
            self.nlocals += r.leb()
            if r.byte() not in (124, 125, 126, 127):
                raise ValueError("non-numeric local")
        self.labels = [Label(0, 0, self.results, Block())]
        self.start(Block(), 0)
        while self.labels:
            op = r.byte()
            if self.here is not None:
                # Split very long straight-line code as well as branches.
                # A generated page or a single Lua jump must fit even after
                # inlining, and a long basic block must still yield to the UI.
                if self.here.count >= 512:
                    self.sync()
                    after = Block(loop=True)
                    self.here.targets = [after]
                    self.start(after, len(self.stack))
                self.here.count += 1
            if op == 0xfc:
                op = 0xfc00 + r.leb()
            if op == 0:
                if self.here:
                    self.here.lines.append('error("planner trapped")')
                    self.here = None
            elif op == 1:
                continue
            elif op in (2, 3, 4):
                self.open(op)
            elif op in (5, 11):
                self.close(op)
            elif 12 <= op <= 15:
                self.branch(op)
            elif op in (16, 17):
                self.invoke(op == 17)
            elif op == 26:
                if self.here:
                    self.stack.pop()
            elif op == 27:
                if self.here:
                    a, b, c = self.popn(3)
                    self.push(f"({test(c)} and {a} or {b})")
            elif 32 <= op <= 36:
                var = ("v" if op < 35 else "m.g") + str(r.leb())
                if self.here:
                    if op in (32, 35):
                        self.push(var)
                    else:
                        value = self.stack.pop()
                        self.flush()
                        self.here.lines.append(var + "=" + value)
                        if op == 34:
                            self.push(var)
            elif 0x28 <= op <= 0x3e:
                self.memory(op)
            elif op in (0x3f, 0x40):
                r.check(r.leb(), 0)
                if self.here:
                    if op == 0x3f:
                        self.push("m.size")
                    else:
                        pages = self.stack.pop()
                        self.flush()
                        self.push(f"M.grow(m,{pages})", eager=True)
            elif 0x41 <= op <= 0x44:
                value = r.constant(op)
                if self.here:
                    if (op == 0x42 and value == 34 * _ONES and self.stack
                            and self.here.count + len(_ESCAPE_MASK) <= 512
                            and escape_mask(r, self.stack[-1])):
                        self.here.count += len(_ESCAPE_MASK)
                        self.push(f"N.escape_mask({self.stack.pop()})")
                    else:
                        self.push(literal(value))
            elif op in NUMERIC:
                arity, name = NUMERIC[op]
                if self.here:
                    expr = numeric(name, self.popn(arity))
                    trap = "_trunc_f" in name or ("_div_" in name or "_rem_" in name)
                    self.push(expr, eager=trap)
            elif op in (0xfc0a, 0xfc0b):
                r.check(r.leb(), 0)
                if op == 0xfc0a:
                    r.check(r.leb(), 0)
                if self.here:
                    args = ",".join(self.popn(3))
                    self.flush()
                    name = "copy" if op == 0xfc0a else "fill"
                    self.here.lines.append(f"M.{name}(m,{args})")
            else:
                raise ValueError(f"unsupported opcode {op:#x} at byte {r.pos}")
        if self.here:
            self.here.lines.append("return s0" if self.results else "return")
        r.done()
