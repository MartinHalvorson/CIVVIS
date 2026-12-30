"""Random WebAssembly programs give the same bytes in Node and in the Workshop's Lua.

The planner reaches the game as Lua 5.1 that tools/civ6_control/planner writes
from the compiled engine. These tests write small modules of their own, run
them in both languages and compare every answer and the memory left behind.

    python3 tools/test_workshop_planner.py          # what CI runs
    python3 tools/test_workshop_planner.py 1 500    # the random modules 1 to 500
"""
from __future__ import annotations

from contextlib import nullcontext
import json
from pathlib import Path
import random
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from civ6_control.planner.emit import Flow  # noqa: E402
from civ6_control.planner.wasm import Module  # noqa: E402

I32, I64, F32, F64 = 0x7F, 0x7E, 0x7D, 0x7C
TOP = 65536          # of the shadow stack, which starts there and grows down
DATA = 65536         # 4 KiB that programs read and write
ANSWER = DATA + 4096
REQUEST = ANSWER + 16
WINDOW = (DATA, 4096)
PAGES = (3, 5)                  # at first, and at most
NAMES = {I32: "i32", I64: "i64", F32: "f32", F64: "f64"}


def leb(n: int) -> bytes:
    return bytes([n]) if n < 128 else bytes([128 | (n & 127)]) + leb(n >> 7)


def sleb(n: int) -> bytes:
    out = b""
    while not -64 <= n < 64:
        out += bytes([128 | (n & 127)])
        n >>= 7
    return out + bytes([n & 127])


def blob(s: bytes) -> bytes:
    return leb(len(s)) + s


def section(n: int, body: bytes) -> bytes:
    return bytes([n]) + blob(body)


def vector(items) -> bytes:
    items = list(items)
    return leb(len(items)) + b"".join(items)


def const(ty: int, v) -> bytes:
    if ty == I32:
        return b"\x41" + sleb((v + 2**31) % 2**32 - 2**31)
    if ty == I64:
        return b"\x42" + sleb((v + 2**63) % 2**64 - 2**63)
    return b"\x43" + struct.pack("<f", v) if ty == F32 else b"\x44" + struct.pack("<d", v)


def i32(v: int) -> bytes:
    return const(I32, v)


def get(i: int) -> bytes:
    return b"\x20" + leb(i)


def put(i: int) -> bytes:
    return b"\x21" + leb(i)


def tee(i: int) -> bytes:
    return b"\x22" + leb(i)


def access(op: int, hint: int, offset: int = 0) -> bytes:
    return bytes([op, hint]) + leb(offset)


class Builder:
    """A module with the planner's interface: input, decide and output_len."""

    def __init__(self, image: bytes = b"", imports: bool = False):
        self.types: list[bytes] = []
        self.functions: list[tuple[int, list[int], bytes]] = []
        self.signatures: list[tuple[tuple, int]] = []
        self.image = image
        self.imports = imports
        self.names: dict[int, bytes] = {}
        self.more: list[int] = []            # further globals
        self.add((I32,), I32, [], i32(REQUEST))
        self.add((), I32, [], b"\x23\x02")                  # output_len: g2

    def type(self, params: tuple, result: int) -> int:
        t = b"\x60" + vector(bytes([p]) for p in params) + vector([bytes([result])] if result else [])
        if t not in self.types:
            self.types.append(t)
        return self.types.index(t)

    def add(self, params: tuple, result: int, extra: list[int], code: bytes) -> int:
        self.functions.append((self.type(params, result), extra, code))
        self.signatures.append((params, result))
        return len(self.functions) - 1

    def finish(self, decide: int) -> bytes:
        body = b"\0asm\1\0\0\0" + section(1, vector(self.types))
        if self.imports:
            body += section(2, b"\x01\x01m\x01x\x00\x00")
        n = len(self.functions)
        body += section(3, vector(leb(t) for t, _, _ in self.functions))
        body += section(4, b"\x01\x70\x00" + leb(n + 1))
        body += section(5, b"\x01\x01" + leb(PAGES[0]) + leb(PAGES[1]))
        # The stack pointer, a number programs change, the answer's length.
        body += section(6, vector(b"\x7f\x01" + i32(v) + b"\x0b" for v in (TOP, 7, 16, *self.more)))
        body += section(7, vector(blob(k) + bytes([t]) + leb(i) for k, t, i in (
            (b"input", 0, 0), (b"decide", 0, decide), (b"output_len", 0, 1), (b"memory", 2, 0))))
        body += section(9, b"\x01\x00" + i32(1) + b"\x0b" + vector(leb(i) for i in range(n)))
        code = []
        for _, extra, text in self.functions:
            code.append(blob(vector(b"\x01" + bytes([t]) for t in extra) + text + b"\x0b"))
        body += section(10, vector(code))
        if self.image:
            body += section(11, b"\x01\x00" + i32(DATA) + b"\x0b" + blob(self.image))
        if self.names:
            body += section(0, blob(b"name") + section(1, vector(leb(i) + blob(s) for i, s in self.names.items())))
        return body


INTEGER = "add sub mul div_s div_u rem_s rem_u and or xor shl shr_s shr_u rotl rotr".split()
COMPARE = "eq ne lt_s lt_u gt_s gt_u le_s le_u ge_s ge_u".split()
FLOATING = "add sub mul div min max copysign".split()
UNARY = "abs neg ceil floor trunc nearest sqrt".split()
FIRST = {I32: 0x6A, I64: 0x7C}
TEST = {I32: 0x46, I64: 0x51}
SPECIAL = [0, 1, 2, 3, 4, 7, 8, 15, 16, 31, 32, 33, 63, 64, 127, 128, 255, 256, 65535, 65536, 0x7FFFFFFF,
           0x80000000, 0x80000001, 0xFFFFFFFE, 0xFFFFFFFF, 0x01010101, 0x80808080, 0x7F7F7F7F, 0x0FF00FF0]
WIDE = SPECIAL + [2**32, 2**32 + 1, 2**53 - 1, 2**53, 2**53 + 1, 2**63 - 1, 2**63, 2**64 - 1, 0x9E3779B97F4A7C15,
                  0x0101010101010101, 0x8080808080808080, 0xFFFFFFFF00000000]
REAL = [0.0, -0.0, 0.5, -0.5, 1.0, -1.5, 2.5, 3.0, 1e-300, -5e-324, 1e18, 4294967296.0, -2147483649.0, 9.3e18, 1e300,
        float("inf"), -float("inf"), float("nan")]


CLOSED = -2         # a loop that nothing inside may send on to its next round


class Program:
    """One random function. It uses what compiled Rust uses and stays within what
    Rust promises: an access claims no more alignment than it has, the stack
    pointer moves in steps of 16, and no program looks at a NaN's bits."""

    def __init__(self, rng: random.Random, module: Builder, params: tuple, result: int, size: int):
        self.rng, self.module = rng, module
        self.params, self.result = params, result
        self.types = list(params)
        self.budget = size
        self.labels: list[tuple[int, int]] = []      # (result type, loop counter, -1 or CLOSED)
        self.frozen: set[int] = set()
        self.quiet: set[int] = set()                 # read only where a loop says so
        self.types += [I32, I32, I32, I64, I64, F64, F64, F32]
        if size > 1000:
            self.types += [rng.choice((I32, I64, F64)) for _ in range(120)]
        self.pointers = [self.own(I32), self.own(I32)]
        self.frame = self.own(I32) if rng.random() < 0.5 else None
        self.spare = {ty: self.own(ty) for ty in (I32, I64, F32, F64)}
        code = b"".join(self.aim(p) for p in self.pointers)
        if self.frame is not None:
            code = b"\x23\x00" + i32(48) + b"\x6b" + tee(self.frame) + b"\x24\x00" + code
        self.labels.append((result, -1))
        body = self.block(0)
        while size > 1000 and self.budget > 0:
            body += self.block(0)
        code += b"\x02" + bytes([result]) + body + self.value(result, 0) + b"\x0b"
        self.labels.pop()
        code += self.mix(result)
        if self.frame is not None:
            code += get(self.frame) + i32(48) + b"\x6a\x24\x00"
        self.code = code

    def own(self, ty: int) -> int:
        self.types.append(ty)
        self.frozen.add(len(self.types) - 1)
        return len(self.types) - 1

    def local(self, ty: int, write: bool = False) -> int:
        return self.rng.choice([i for i, t in enumerate(self.types)
                                if t == ty and not (write and i in self.frozen) and i not in self.quiet])

    def mix(self, result: int) -> bytes:
        """Let every register count, so that no wrong value goes unseen."""
        if result not in (I32, I64):
            return b""
        code = b""
        for i, ty in enumerate(self.types):
            if ty in (F32, F64) or i == self.spare[I64] or i in self.quiet:
                continue
            code += const(result, 0x9E3779B1) + bytes([FIRST[result] + 2]) + get(i)
            if ty != result:
                code += b"\xa7" if result == I32 else b"\xad"
            code += bytes([FIRST[result] + 9])
        for i, ty in enumerate(self.types):
            if ty in (F32, F64):
                t = self.spare[ty]
                code += get(i) + tee(t) + const(ty, 1.5) + get(t) + get(t) + (b"\x5b" if ty == F32 else b"\x61") + b"\x1b"
                code += (b"\xbc" if ty == F32 else b"\xbd")
                if result == I32 and ty == F64:
                    code += b"\xa7"
                elif result == I64 and ty == F32:
                    code += b"\xad"
                code += bytes([FIRST[result]])
        return code

    def aim(self, pointer: int) -> bytes:
        return self.value(I32, 9) + i32(0x7F0) + b"\x71" + i32(DATA + 256) + b"\x6a" + put(pointer)

    # Values

    def constant(self, ty: int) -> bytes:
        rng = self.rng
        if ty == I32:
            return i32(rng.choice(SPECIAL) if rng.random() < 0.7 else rng.getrandbits(rng.randint(1, 32)))
        if ty == I64:
            return const(I64, rng.choice(WIDE) if rng.random() < 0.7 else rng.getrandbits(rng.randint(1, 64)))
        return const(ty, rng.choice(REAL) if ty == F64 else rng.choice([x for x in REAL if not 1e30 < abs(x) < 1e301]))

    def bits(self, ty: int, depth: int) -> bytes:
        """A float that is no NaN, for whoever looks at its bits."""
        t = self.spare[ty]
        same = b"\x5b" if ty == F32 else b"\x61"
        return (self.value(ty, depth) + tee(t) + const(ty, 1.5) + get(t) + get(t) + same + b"\x1b")

    def place(self, size: int) -> tuple[bytes, int, int]:
        """An address, the alignment to claim and the immediate offset."""
        rng = self.rng
        hint = rng.randint(0, size) if rng.random() < 0.3 else size
        offset = rng.randrange(0, 200) >> hint << hint
        kind = rng.randrange(7)
        if kind == 6:
            # An array behind the pointer, and an index that may be below zero.
            n = rng.randint(hint, 4)
            index = self.value(I32, 9) + i32(15) + b"\x71" + i32(-rng.randrange(0, 12)) + b"\x6a"
            index += i32(n) + b"\x74" if n else b""
            return get(rng.choice(self.pointers)) + index + b"\x6a", hint, offset
        if kind == 0 and self.frame is not None:
            return get(self.frame), hint, rng.randrange(0, 48 - (1 << size) + 1) >> hint << hint
        base = get(rng.choice(self.pointers))
        if kind == 1:
            n = rng.choice([-240, -16, -8, 8, 16, 128]) >> hint << hint
            return base + i32(n) + b"\x6a", hint, offset
        if kind == 2:
            return base + self.value(I32, 9) + i32(0xF8 >> hint << hint) + b"\x71\x6a", hint, offset
        if kind == 3:
            return i32(DATA + rng.randrange(0, 2048) // 8 * 8), hint, offset
        if kind == 4:
            # A pointer in a register with no more alignment than it claims.
            p = self.spare[I32]
            return base + i32(rng.randrange(-8, 8) >> hint << hint) + b"\x6a" + put(p) + get(p), hint, offset
        return base, hint, offset

    def value(self, ty: int, depth: int) -> bytes:
        rng = self.rng
        self.budget -= 1
        if depth > 6 or self.budget < 0 or rng.random() < 0.2:
            return self.constant(ty) if rng.random() < 0.2 else get(self.local(ty))
        roll = rng.random()
        deeper = depth + 1
        if roll > 0.93 and ty in (I32, I64):
            # A value waits while code that may change what it was read from runs.
            kept, change = self.integer(ty, 6) if rng.random() < 0.6 else get(self.local(ty)), b""
            if rng.random() < 0.4:
                place = get(rng.choice(self.pointers))
                size = 2 if ty == I32 else rng.choice((2, 3))
                at = rng.randrange(0, 8) << size
                kept = place + access(0x28 if ty == I32 else 0x29, size, at)
                change = place + self.value(I32, 6) + access(0x36, 2, at + rng.choice((0, 4) if ty == I64 else (0,)))
            self.labels.append((ty, -1))
            code = kept + b"\x02" + bytes([ty]) + change + self.statement(deeper) + self.statement(deeper)
            code += self.value(ty, deeper) + b"\x0b" + bytes([FIRST[ty] + rng.choice((0, 1, 9))])
            self.labels.pop()
            return code
        if roll < 0.05:
            return self.value(ty, deeper) + tee(self.local(ty, True))
        if roll < 0.10:
            return self.value(ty, deeper) + self.value(ty, deeper) + self.value(I32, deeper) + b"\x1b"
        if roll < 0.14:
            self.labels.append((ty, -1))
            code = b"\x02" + bytes([ty]) + self.block(deeper) + self.value(ty, deeper) + b"\x0b"
            self.labels.pop()
            return code
        if roll < 0.17:
            test = self.value(I32, deeper)
            self.labels.append((ty, -1))
            code = test + b"\x04" + bytes([ty]) + self.block(deeper) + self.value(ty, deeper)
            code += b"\x05" + self.block(deeper) + self.value(ty, deeper) + b"\x0b"
            self.labels.pop()
            return code
        if roll < 0.21:
            called = self.call(ty, deeper)
            if called:
                return called
        if ty in (I32, I64):
            return self.integer(ty, deeper)
        return self.floating(ty, deeper)

    def integer(self, ty: int, depth: int) -> bytes:
        rng = self.rng
        roll = rng.random()
        if roll < 0.08:
            # Fields of a word: where a sum could stand for an or, just about.
            width = 32 if ty == I32 else 64
            n = rng.randrange(1, width)
            near = const(ty, max(0, (1 << n) + rng.choice((-1, 0, 1))))
            field = self.value(ty, depth) + const(ty, n) + bytes([FIRST[ty] + rng.choice((10, 11, 12))])
            if rng.random() < 0.5:
                field = self.value(ty, depth) + const(ty, (1 << rng.randint(n, width)) - (1 << n)) + bytes([FIRST[ty] + 7])
            if rng.random() < 0.5:
                near = self.value(ty, depth) + near + bytes([FIRST[ty] + 7])
            return field + near + bytes([FIRST[ty] + rng.choice((0, 1, 7, 8, 9))])
        if roll < 0.10 and ty == I32:
            # Sums that pass 2^53 before anyone takes them modulo 2^32.
            a, b, c = (self.value(I32, depth) + i32(rng.randint(18, 23)) + b"\x74" for _ in "abc")
            return a + b + rng.choice((b"\x6a", b"\x6b")) + c + rng.choice((b"\x6a", b"\x6b"))
        if roll < 0.13 and ty == I32:
            # Less, equal, greater as -1, 0, 1, from two comparisons.
            source = rng.choice((I32, I32, I64))
            pair = get(self.local(source)) + (self.constant(source) if rng.random() < 0.4 else get(self.local(source)))
            sign = rng.randrange(2)
            return (pair + bytes([TEST[source] + 4 + sign]) + pair + bytes([TEST[source] + 2 + sign])
                    + rng.choice((b"\x6b", b"\x6b", b"\x6a", b"\x73")))
        if roll < 0.45:
            op = rng.choice(INTEGER)
            a = self.value(ty, depth)
            b = self.constant(ty) if rng.random() < 0.45 else self.value(ty, depth)
            if op[:3] in ("div", "rem"):
                b += const(ty, 5) + bytes([FIRST[ty] + 8])          # never zero, never -1 for a signed one
                if op.endswith("_s"):
                    b += const(ty, 2**(30 if ty == I32 else 62) + 5) + bytes([FIRST[ty] + 7])
            return a + b + bytes([FIRST[ty] + INTEGER.index(op)])
        if roll < 0.52:
            return self.value(ty, depth) + bytes([(0x67 if ty == I32 else 0x79) + rng.randrange(3)])
        if roll < 0.57:
            ops = b"\xc0\xc1" if ty == I32 else b"\xc2\xc3\xc4"
            return self.value(ty, depth) + bytes([rng.choice(ops)])
        if roll < 0.62:
            source = rng.choice((F32, F64))
            op = (0 if source == F32 else 2) + (4 if ty == I64 else 0) + rng.randrange(2)
            return self.value(source, depth) + b"\xfc" + bytes([op])
        if roll < 0.65:
            source = F32 if ty == I32 else F64
            return self.bits(source, depth) + (b"\xbc" if ty == I32 else b"\xbd")
        if roll < 0.80:
            names = [n for n in range(14) if n in ((0, 4, 5, 6, 7) if ty == I32 else (1, 8, 9, 10, 11, 12, 13))]
            op = rng.choice(names)
            size = {0: 2, 1: 3, 4: 0, 5: 0, 6: 1, 7: 1, 8: 0, 9: 0, 10: 1, 11: 1, 12: 2, 13: 2}[op]
            address, hint, offset = self.place(size)
            return address + access(0x28 + op, hint, offset)
        if ty == I64:
            wide = self.value(I32, depth) + rng.choice((b"\xac", b"\xad"))
            if rng.random() < 0.3:
                pair = [wide, self.value(I64, depth)]
                rng.shuffle(pair)
                return pair[0] + pair[1] + self.condition(depth) + b"\x1b"
            return wide
        if roll < 0.86:
            return self.value(I64, depth) + b"\xa7"
        if roll < 0.88:
            return b"\x23\x01"
        return self.condition(depth)

    def condition(self, depth: int) -> bytes:
        rng = self.rng
        ty = rng.choice((I32, I32, I32, I64, I64, F64, F32))
        if rng.random() < 0.2 and self.budget > 0:
            self.budget -= 1
            code = self.condition(depth)
            roll = rng.random()
            if roll < 0.5:              # not
                return code + rng.choice((b"\x45", i32(1) + b"\x73", i32(0) + b"\x46", i32(0) + b"\x47"))
            return code + self.condition(depth) + rng.choice((b"\x71", b"\x72", b"\x73", b"\x46"))
        if ty in (I32, I64):
            if rng.random() < 0.25:
                return self.value(ty, depth) + (b"\x45" if ty == I32 else b"\x50")
            b = self.constant(ty) if rng.random() < 0.5 else self.value(ty, depth)
            return self.value(ty, depth) + b + bytes([TEST[ty] + rng.randrange(10)])
        return self.value(ty, depth) + self.value(ty, depth) + bytes([(0x5B if ty == F32 else 0x61) + rng.randrange(6)])

    def floating(self, ty: int, depth: int) -> bytes:
        rng = self.rng
        roll = rng.random()
        base = 0x8B if ty == F32 else 0x99
        if roll < 0.45:
            op = rng.choice(FLOATING)
            b = self.bits(ty, depth) if op == "copysign" else self.value(ty, depth)
            return self.value(ty, depth) + b + bytes([base + 7 + FLOATING.index(op)])
        if roll < 0.60:
            return self.value(ty, depth) + bytes([base + rng.randrange(7)])
        if roll < 0.75:
            source = rng.choice((I32, I64))
            op = (0xB2 if ty == F32 else 0xB7) + (0 if source == I32 else 2) + rng.randrange(2)
            return self.value(source, depth) + bytes([op])
        if roll < 0.80:
            return self.value(F64 if ty == F32 else F32, depth) + (b"\xb6" if ty == F32 else b"\xbb")
        if roll < 0.85:
            return self.value(I32 if ty == F32 else I64, depth) + (b"\xbe" if ty == F32 else b"\xbf")
        address, hint, offset = self.place(2 if ty == F32 else 3)
        return address + access(0x2A if ty == F32 else 0x2B, hint, offset)

    def call(self, ty: int, depth: int) -> bytes:
        found = [i for i, (_, r) in enumerate(self.module.signatures) if r == ty and i > 1]
        if not found:
            return b""
        i = self.rng.choice(found)
        params = self.module.signatures[i][0]
        code = b"".join(self.value(p, depth + 2) for p in params)
        if self.rng.random() < 0.3:
            return code + i32(i + 1) + b"\x11" + leb(self.module.type(params, ty)) + b"\x00"
        return code + b"\x10" + leb(i)

    # Statements

    def block(self, depth: int) -> bytes:
        return b"".join(self.statement(depth + 1) for _ in range(self.rng.randint(0, 3 if depth > 2 else 5)))

    def statement(self, depth: int) -> bytes:
        rng = self.rng
        self.budget -= 1
        if self.budget < 0:
            return b""
        roll = rng.random()
        if roll < 0.34 or depth > 5:
            ty = rng.choice((I32, I32, I32, I64, I64, F64, F32))
            return self.value(ty, depth) + put(self.local(ty, True))
        if roll < 0.52:
            return self.store(depth)
        if roll < 0.56:
            return self.aim(rng.choice(self.pointers))
        if roll < 0.66:
            self.labels.append((0, -1))
            code = b"\x04\x40" + self.block(depth)
            if rng.random() < 0.5:
                code += b"\x05" + self.block(depth)
            self.labels.pop()
            return self.condition(depth) + code + b"\x0b"
        if roll < 0.73:
            self.labels.append((0, -1))
            code = b"\x02\x40" + self.block(depth) + b"\x0b"
            self.labels.pop()
            return code
        if roll < 0.80 and rng.random() < 0.4:
            return self.walk(depth)
        if roll < 0.80:
            counter = self.own(I32)
            self.labels.append((0, counter))
            code = i32(rng.randint(1, 4)) + put(counter) + b"\x03\x40" + self.block(depth) + self.again(counter, 0)
            self.labels.pop()
            code += b"\x0b"
            if rng.random() < 0.7:
                return code
            # Another shape: out at the top or in the middle, and back from the end.
            counter = self.own(I32)
            self.labels += [(0, -1), (0, counter)]
            code += i32(rng.randint(1, 5)) + put(counter) + b"\x02\x40\x03\x40" + get(counter) + i32(1) + b"\x6b"
            code += tee(counter) + i32(1) + b"\x48\x0d\x01" + (self.block(depth) if rng.random() < 0.5 else b"\x01")
            code += self.condition(depth) + b"\x0d\x01\x0c\x00\x0b\x0b"
            del self.labels[-2:]
            return code
        if roll < 0.89:
            return self.leave(depth)
        if roll < 0.92:
            # A switch: one block around the other, each with its own ending.
            n = rng.randint(1, 4)
            self.labels += [(0, -1)] * (n + 1)
            test = self.value(I32, depth)
            del self.labels[-n - 1:]
            code = b"\x02\x40" * (n + 1) + test + b"\x0e" + leb(n)
            code += b"".join(leb(rng.randint(0, n)) for _ in range(n + 1))
            for i in range(n + 1):
                self.labels += [(0, -1)] * (n - i)
                code += b"\x0b" + self.block(depth + 1)
                del self.labels[len(self.labels) - (n - i):]
            return code
        if roll < 0.95:
            size = rng.choice((1, 3, 4, 8, 13, 48, 200))
            step = rng.choice((1, 4, 8))
            to = get(rng.choice(self.pointers)) + i32(rng.randrange(0, 32) // step * step) + b"\x6a"
            count = i32(size) if rng.random() < 0.6 else self.value(I32, depth) + i32(0x7F) + b"\x71"
            if rng.random() < 0.3:
                return to + self.value(I32, depth) + count + b"\xfc\x0b\x00"
            source = get(rng.choice(self.pointers)) + i32(rng.randrange(0, 32) // step * step) + b"\x6a"
            return to + source + count + b"\xfc\x0a\x00\x00"
        if roll < 0.98:
            return self.value(I32, depth) + b"\x24\x01"
        called = self.call(rng.choice((I32, I64, F64)), depth)
        return called + b"\x1a" if called else b""

    def walk(self, depth: int) -> bytes:
        """A loop over an array: a counter that goes up, down or up to zero, and
        an address made of a base and that counter, mostly used to read."""
        rng = self.rng
        index, at = self.own(I32), self.own(I32)
        self.quiet |= {index, at}
        rounds, step = rng.randint(1, 5), rng.choice((1, 1, 2, 4, 8, 12))
        scale = rng.choice([n for n in (1, 2, 4, 8, 16) if rounds * step * n <= 240])
        kind = rng.randrange(4)
        first, last = [(0, rounds * step), (-rounds * step, 0), (rounds * step, 0), (-1, rounds - 1)][kind]
        if kind == 2:
            step = -step
        elif kind == 3:
            step = 1
        moved = get(index) + i32(step) + b"\x6a"
        where = get(rng.choice(self.pointers)), get(index) + (i32(scale) + b"\x6c" if scale > 1 else b"")
        test = get(index) + i32(last) + b"\x46\x0d\x01" if rng.random() < 0.7 else b""      # out at the top
        around = [(0, -1), (0, CLOSED)] if test else [(0, CLOSED)]
        self.labels += around
        body = b"".join(where if rng.random() < 0.5 else where[::-1]) + b"\x6a" + put(at)
        early = rng.random() < 0.3
        body += moved + put(index) if early else b""
        for _ in range(rng.randint(1, 3)):
            op, size = rng.choice(((0x28, 2), (0x2C, 0), (0x2D, 0), (0x2E, 1), (0x2F, 1)))
            hint = min(size, (scale & -scale).bit_length() - 1)
            offset = rng.randrange(0, 64) >> hint << hint
            body += get(at) + access(op, hint, offset) + put(self.local(I32, True))
            body += self.statement(depth + 2) if rng.random() < 0.3 else b""
        other = rng.random()
        if other < 0.1:
            body += get(at) + put(self.local(I32, True))
        elif other < 0.2:
            body += get(at) + get(index) + access(0x36, 0, 4)
        elif other < 0.3:
            body += get(at) + self.value(I32, depth + 2) + b"\x49" + put(self.local(I32, True))
        if rng.random() < 0.2:
            body += get(index) + put(self.local(I32, True))
        del self.labels[-len(around):]
        if not early:
            body += moved + put(index)
        if test:
            code = b"\x02\x40\x03\x40" + test + body + b"\x0c\x00\x0b\x0b"
        else:
            code = b"\x03\x40" + body + get(index) + i32(last) + b"\x47\x0d\x00\x0b"
        return i32(first) + put(index) + code

    def again(self, counter: int, depth: int) -> bytes:
        return get(counter) + i32(1) + b"\x6b" + tee(counter) + i32(0) + b"\x4a\x0d" + leb(depth)

    def leave(self, depth: int) -> bytes:
        """A conditional jump out of any block around here, or on to a loop's next round."""
        if self.rng.random() < 0.05:
            code = get(self.frame) + i32(48) + b"\x6a\x24\x00" if self.frame is not None else b""
            self.labels.append((0, -1))
            code += self.value(self.result, depth) + b"\x0f\x0b"
            self.labels.pop()
            return self.condition(depth) + b"\x04\x40" + code
        k = self.rng.randrange(len(self.labels))
        ty, counter = self.labels[-1 - k]
        if counter == CLOSED:
            return b""
        if counter >= 0:
            return self.condition(depth) + b"\x04\x40" + self.again(counter, k + 1) + b"\x0b"
        if ty:
            return self.value(ty, depth) + self.condition(depth) + b"\x0d" + leb(k) + put(self.local(ty, True))
        if self.rng.random() < 0.2:
            return self.condition(depth) + b"\x04\x40\x0c" + leb(k + 1) + b"\x0b"
        return self.condition(depth) + b"\x0d" + leb(k)

    def store(self, depth: int) -> bytes:
        rng = self.rng
        op = rng.randrange(0x36, 0x3F)
        size = {0x36: 2, 0x37: 3, 0x38: 2, 0x39: 3, 0x3A: 0, 0x3B: 1, 0x3C: 0, 0x3D: 1, 0x3E: 2}[op]
        address, hint, offset = self.place(size)
        if op == 0x39 and rng.random() < 0.4:
            # Moving a double keeps every bit, a NaN's too.
            source, near, at = self.place(3)
            return address + source + access(0x2B, 3, at) + access(op, hint, offset) if hint == near == 3 else b""
        if op == 0x37 and rng.random() < 0.3:
            # Eight bytes moved by four: the words read and written overlap.
            base, at = get(rng.choice(self.pointers)), rng.randrange(1, 40) * 4
            return (base + base + access(0x29, 2, at)
                    + (const(I64, 1) + b"\x7c" if rng.random() < 0.5 else b"")
                    + access(0x37, 2, at + rng.choice((-4, 0, 4))))
        if op in (0x38, 0x39):
            data = self.bits(F32 if op == 0x38 else F64, depth)
        else:
            data = self.value(I32 if op in (0x36, 0x3A, 0x3B) else I64, depth)
        return address + data + access(op, hint, offset)


ROOT = (I32, I64, F64, F32)


def random_module(seed: int, *, functions: int = 14, size: int = 220) -> tuple[bytes, int]:
    """A module of random functions, the later ones calling the earlier ones."""
    rng = random.Random(seed)
    module = Builder(bytes(rng.getrandbits(8) if rng.random() < 0.7 else 0 for _ in range(4096)))
    roots = []
    for n in range(functions):
        if n % 2:
            params, result = ROOT, I64
        else:
            params = tuple(rng.choice((I32, I64, F64, F32)) for _ in range(rng.randint(0, 4)))
            result = rng.choice((I32, I64, F64))
        p = Program(rng, module, params, result, size)
        if n % 2:
            roots.append(len(module.functions))
        module.add(params, result, p.types[len(params):], p.code)
    return finish(module), roots


def finish(module: Builder) -> bytes:
    """Add decide: a request names a root by its place in the table and gives four
    arguments. The answer is the root's result and two globals. Root 0 stands for
    the memory itself."""
    kind = module.type(ROOT, I64)
    decide = (i32(16) + b"\x24\x02" + i32(REQUEST) + access(0x28, 2) + b"\x45\x04\x7f"
              + i32(WINDOW[1]) + b"\x24\x02" + i32(WINDOW[0]) + b"\x05"
              + i32(ANSWER) + i32(REQUEST) + access(0x28, 2, 4) + i32(REQUEST) + access(0x29, 3, 8)
              + i32(REQUEST) + access(0x2B, 3, 16) + i32(REQUEST) + access(0x2A, 2, 24)
              + i32(REQUEST) + access(0x28, 2) + b"\x11" + leb(kind) + b"\x00" + access(0x37, 3)
              + i32(ANSWER) + b"\x23\x01" + access(0x36, 2, 8)
              + i32(ANSWER) + b"\x23\x00" + access(0x36, 2, 12) + i32(ANSWER) + b"\x0b")
    return module.finish(module.add((I32,), I32, [], decide))


REFERENCE = r"""
function answers([binary, text]) {
    const module = new WebAssembly.Module(Buffer.from(binary, "hex"));
    const seats = {}, out = [];
    for (const row of text.trim().split("\n")) {
        const [seat, hex] = row.split(" "), request = Buffer.from(hex, "hex");
        const e = seats[seat] ??= new WebAssembly.Instance(module).exports;
        try {
            const at = e.input(request.length);
            new Uint8Array(e.memory.buffer).set(request, at);
            const to = e.decide(request.length);
            out.push(Buffer.from(e.memory.buffer, to, e.output_len()).toString("hex"));
        } catch (why) {
            if (!(why instanceof WebAssembly.RuntimeError)) throw why;
            out.push("trap");
            delete seats[seat];
        }
    }
    return out;
}
require("readline").createInterface({input: process.stdin}).on("line", line => {
    try {
        console.log(JSON.stringify(answers(JSON.parse(line))));
    } catch (error) {
        console.log(JSON.stringify({error: String(error)}));
    }
});
"""

REPLAY = r"""
local file = dofile
function include(name) file(name..".lua") end
-- The game does not supply these. Generated code must not need them.
_G, rawget, rawset, loadstring, load, require, dofile = nil,nil,nil,nil,nil,nil,nil
include("CivvisPlanner")
assert(CivvisPlanner.version==1 and not CivvisPlannerImage)
local seats = {}
for row in io.lines() do
    local seat, hex = row:match("(%S+) (%S+)")
    local request = hex:gsub("..", function(x) return string.char(tonumber(x,16)) end)
    seats[seat] = seats[seat] or CivvisPlanner.new(0)
    local co = coroutine.create(seats[seat].decide)
    local ok, answer = coroutine.resume(co, seats[seat], request, coroutine.yield)
    while ok and coroutine.status(co)~="dead" do ok, answer = coroutine.resume(co) end
    if ok then
        print((answer:gsub(".", function(c) return string.format("%02x", c:byte()) end)))
    else
        -- The first words of a trap, or the full story of a fault.
        assert(answer:find("integer") or answer:find("planner"), answer)
        print("trap")
        seats[seat] = nil
    end
end
"""

# CreateProcess treats the .1 as an extension. Run the exact executable
# the prerequisite check found, including .exe on native Windows.
LUA = shutil.which("lua5.1")
TOOLS = unittest.skipUnless(shutil.which("node") and LUA, "needs Node and Lua 5.1")


def lua_bytes(script: str) -> bytes:
    """Capture io.write exactly. The Windows Lua console expands LF to CRLF."""
    with tempfile.TemporaryDirectory() as root:
        code = 'io.output(assert(io.open("result", "wb")))\n' + script
        subprocess.run([LUA, "-"], cwd=root, input=code.encode(), check=True)
        return (Path(root) / "result").read_bytes()


def reference() -> subprocess.Popen[str]:
    """One Node process can run many modules. Each has fresh instances for its own seats."""
    return subprocess.Popen(["node", "-e", REFERENCE], text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE)


def small_pages(size: int = 50_000):
    """Force page breaks in the translated code and data, leaving the loader its real limit."""
    pages = planner._pages

    def split(module):
        with patch.object(planner, "MAX_SOURCE", size):
            yield from pages(module)

    return patch.object(planner, "_pages", split)


def compare(binary: bytes, requests: list[tuple[int, bytes]], *, page: int = 0,
            node: subprocess.Popen[str] | None = None) -> list[str]:
    """Both languages' answers to the same requests, which have to agree."""
    return compare_pages(binary, requests, page=page, node=node)[0]


def compare_pages(binary: bytes, requests: list[tuple[int, bytes]], *, page: int = 0,
                  node: subprocess.Popen[str] | None = None) -> tuple[list[str], dict[str, str]]:
    """Return the answers and the exact Lua sources that produced them in this run."""
    text = "".join(f"{seat} {data.hex()}\n" for seat, data in requests)
    with reference() if node is None else nullcontext(node) as worker:
        worker.stdin.write(json.dumps([binary.hex(), text]) + "\n")
        worker.stdin.flush()
        reply = worker.stdout.readline()
        if not reply:
            raise RuntimeError("Node ended before returning the reference answers")
        want = json.loads(reply)
        if isinstance(want, dict):
            raise ValueError(want["error"])
    # Node just validated these exact bytes to compute the expected answers.
    with small_pages(page) if page else nullcontext():
        payload = planner._render_validated(binary)
    with tempfile.TemporaryDirectory() as root:
        path = Path(root)
        (path / "replay.lua").write_text(REPLAY)
        for name, source in payload.items():
            (path / name).write_text(source)
        run = subprocess.run([LUA, "replay.lua"], cwd=path, input=text, text=True, timeout=120,
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        got = run.stdout.split()
    if run.returncode or len(want) != len(requests) or got != want:
        i = next((i for i, (a, b) in enumerate(zip(want, got)) if a != b), min(len(got), len(want)))
        seat, data = requests[min(i, len(requests) - 1)]
        wasm, lua = ([*answers, "nothing"][min(i, len(answers))][:64] for answers in (want, got))
        raise AssertionError(f"request {i} (seat {seat}, {data[:32].hex()}): WebAssembly gives {wasm}, "
                             f"Lua gives {lua}. {run.stderr[-1500:]}")
    return got, payload


def questions(roots: list[int], seed: int, each: int) -> list[tuple[int, bytes]]:
    rng = random.Random(seed)
    out = []
    for _ in range(each):
        for root in roots:
            a = rng.choice(SPECIAL) if rng.random() < 0.5 else rng.getrandbits(32)
            b = rng.choice(WIDE) if rng.random() < 0.5 else rng.getrandbits(64)
            c = struct.pack("<d", rng.choice(REAL)) if rng.random() < 0.6 else rng.randbytes(8)
            d = struct.pack("<f", rng.choice([*REAL[:12], float("nan")])) if rng.random() < 0.6 else rng.randbytes(4)
            out.append((rng.randrange(2), struct.pack("<IIQ", root + 1, a, b) + c + d + bytes(4)))
    return out + [(seat, bytes(32)) for seat in (0, 1)]


def run_seed(seed: int, each: int = 12, *, node: subprocess.Popen[str] | None = None) -> int:
    binary, roots = random_module(seed)
    # Small pages now and then, so that functions meet across pages.
    asked = questions(roots, seed, each)
    compare(binary, asked, page=60_000 if seed % 4 == 0 else 0, node=node)
    return len(asked)


class ReadModule(unittest.TestCase):
    def test_refuses_what_the_game_could_not_supply(self):
        module = Builder()
        decide = module.add((I32,), I32, [], i32(ANSWER))
        good = module.finish(decide)
        Module.read(good)
        module.imports = True
        with self.assertRaisesRegex(ValueError, "host imports"):
            Module.read(module.finish(decide))
        with self.assertRaisesRegex(ValueError, "section"):
            Module.read(good + section(13, b"\0"))
        with self.assertRaisesRegex(ValueError, "truncated"):
            Module.read(good[:-1])


@TOOLS
class Differential(unittest.TestCase):
    def test_reference_starts_each_module_with_fresh_seats(self):
        m = Builder()
        # Increment the mutable global, then return it.
        root = m.add(ROOT, I64, [], b"\x23\x01" + i32(1) + b"\x6a\x24\x01\x23\x01\xad")
        binary = finish(m)
        request = struct.pack("<I", root + 1) + bytes(28)
        asked = [(0, request), (0, request), (1, request)]
        with reference() as node:
            initial = compare(binary, asked, node=node)
            self.assertEqual([int.from_bytes(bytes.fromhex(r)[:8], "little") for r in initial], [8, 9, 8])
            with self.assertRaisesRegex(ValueError, "CompileError"):
                compare(binary[:-1], asked, node=node)
            self.assertEqual(compare(binary, asked, node=node), initial)

    def test_random_programs(self):
        with reference() as node:
            for seed in range(1, 41):
                with self.subTest(seed=seed):
                    self.assertGreater(run_seed(seed, node=node), 80)

    def test_functions_that_would_nest_too_deeply(self):
        # Those get a dispatch over their joins, like the ones too long for
        # one chunk. Low limits make every program take that way, or pass over
        # more code on the way that is left.
        for limits, seeds in (({"DEEPEST": 0}, range(1, 9)), ({"NESTED": 1}, range(9, 17))):
            with reference() as node, patch.multiple(Flow, **limits):
                for seed in seeds:
                    with self.subTest(seed=seed, **limits):
                        self.assertGreater(run_seed(seed, node=node), 80)

    def test_a_function_too_large_for_one_chunk_or_for_the_registers(self):
        # Lua allows 200 locals and jumps of 131071 instructions.
        for size, mark in ((6000, "local r={}"), (20000, "while p do p,result,high=L[")):
            for seed in (1, 2):
                binary, roots = random_module(seed, functions=4, size=size)
                _, pages = compare_pages(binary, questions(roots, seed, 6))
                self.assertIn(mark, "".join(pages.values()))

    def test_traps_stop_only_their_own_seat(self):
        module = Builder()
        kind = module.type(ROOT, I64)
        a, b = get(0), get(1) + b"\xa7"
        bodies = [
            a + b + b"\x6d\xad",                                          # i32.div_s
            a + b + b"\x70\xad",                                          # i32.rem_u
            get(1) + const(I64, 0) + b"\x80",                             # i64.div_u by zero
            get(1) + const(I64, -1) + b"\x7f",                            # i64.div_s
            get(2) + b"\xb0",                                             # i64.trunc_f64_s
            get(2) + b"\xab\xad",                                         # i32.trunc_f64_u
            a + b"\x04\x40\x00\x0b" + get(1),                             # unreachable
            get(0) + get(1) + get(2) + get(3) + i32(1) + b"\x11" + leb(kind) + b"\x00",  # wrong signature
        ]
        roots = [module.add(ROOT, I64, [], body) for body in bodies]
        cases = [(0, 5, 0, 1.0), (1, 2**31, 2**32 - 1, 2.0**63), (0, 7, 2**63, -1.0), (1, 0, 3, float("nan")),
                 (0, 2**32 - 1, 2**64 - 1, 4294967295.5), (1, 9, 1, -0.5)]
        asked = [(seat, struct.pack("<IIQd", root + 1, x, y, z) + bytes(8)) for seat, x, y, z in cases for root in roots]
        answers = compare(finish(module), asked)
        self.assertGreater(answers.count("trap"), 12)
        self.assertGreater(len(asked) - answers.count("trap"), 12)

    def test_library_searches_written_by_hand(self):
        # The same functions as plain byte loops, under the names the generator
        # looks for. Node runs these bodies, Lua the hand-written ones.
        rng = random.Random(8)
        text = bytes(rng.choices(b'abc"\\\n\x00\xff', (30, 20, 20, 1, 1, 1, 1, 1), k=4096))
        module = Builder(text[:3000] + text[:900])          # with long equal stretches

        def loop(count, body):      # local 4 counts up to `count` unless body leaves the block
            return (b"\x02\x40\x03\x40" + get(4) + count + b"\x4f\x0d\x01" + body
                    + get(4) + i32(1) + b"\x6a" + put(4) + b"\x0c\x00\x0b\x0b")

        def byte(base):
            return base + get(4) + b"\x6a" + access(0x2D, 0)
        # memchr(out, needle, start, length): out[0] = found, out[1] = where
        hit = get(0) + i32(1) + access(0x36, 2) + get(0) + get(4) + access(0x36, 2, 4) + b"\x0f"
        memchr = module.add((I32,) * 4, 0, [I32], loop(
            get(3), byte(get(2)) + get(1) + i32(255) + b"\x71\x46\x04\x40" + hit + b"\x0b")
            + get(0) + i32(0) + access(0x36, 2))
        # memcmp(a, b, length); two unused locals keep the counter at 4
        differ = byte(get(0)) + byte(get(1)) + b"\x47\x04\x40"
        differ += byte(get(0)) + byte(get(1)) + b"\x6b\x0f\x0b"
        memcmp = module.add((I32,) * 3, I32, [I32, I32], loop(get(2), differ) + i32(0))
        # skip_to_escape(slice, strict): slice = start, length, index
        at = get(0) + access(0x28, 2) + get(0) + access(0x28, 2, 8) + b"\x6a" + access(0x2D, 0) + tee(2)
        skip = module.add((I32,) * 2, 0, [I32], b"\x02\x40\x03\x40" + get(0) + access(0x28, 2, 8) + get(0)
                          + access(0x28, 2, 4) + b"\x4f\x0d\x01" + at + i32(34) + b"\x46" + get(2) + i32(92) + b"\x46\x72"
                          + get(2) + i32(32) + b"\x49" + get(1) + b"\x71\x72\x0d\x01" + get(0) + get(0)
                          + access(0x28, 2, 8) + i32(1) + b"\x6a" + access(0x36, 2, 8) + b"\x0c\x00\x0b\x0b")
        # the same, for a compiler that saw nobody pass anything but true
        always = module.add((I32,), 0, [], get(0) + i32(1) + b"\x10" + leb(skip))
        # core's memchr_aligned has memchr's arguments
        core = module.add((I32,) * 4, 0, [], get(0) + get(1) + get(2) + get(3) + b"\x10" + leb(memchr))
        # same_bytes(a, length, b, length)
        same = module.add((I32,) * 4, I32, [], get(1) + get(3) + b"\x46\x04\x7f" + get(0) + get(2) + get(1)
                          + b"\x10" + leb(memcmp) + b"\x45\x05" + i32(0) + b"\x0b")
        # roundf(x), by way of a double: floor(|x| + 0.5) with the sign of x
        wide = get(0) + b"\xbb"
        roundf = module.add((F32,), F32, [], wide + b"\x99" + const(F64, 0.5) + b"\xa0\x9c" + wide + b"\xa6\xb6")
        module.names = {memchr: b"_RNvNtNtCs_6memchr6memchr6memchr", memcmp: b"memcmp",
                        skip: b"_RNvMs3_NtCs_10serde_json4readNtB5_9SliceRead14skip_to_escape",
                        always: b"_RNvMs4_NtCs_10serde_json4readNtB5_9SliceRead14skip_to_escape",
                        core: b"_RNvNtNtCs_4core5slice6memchr14memchr_aligned",
                        same: b"_RNvNtCs_17civvis_foundation7specmap10same_bytes", roundf: b"roundf"}
        out = i32(ANSWER + 32)
        start, length = i32(DATA) + get(0), get(1) + b"\xa7"
        clear = out + const(I64, 5 + (7 << 32)) + access(0x37, 3)
        found = out + access(0x29, 3)
        third = get(2) + b"\xfc\x03"                              # i32 from the double
        roots = [
            module.add(ROOT, I64, [], clear + out + third + start + b"\x6a" + length + b"\x10" + leb(memchr) + found),
            module.add(ROOT, I64, [], start + b"\x6a" + i32(DATA) + third + b"\x6a" + length
                       + b"\x10" + leb(memcmp) + b"\xac"),
            module.add(ROOT, I64, [], out + start + b"\x6a" + access(0x36, 2) + out + length + access(0x36, 2, 4)
                       + out + third + access(0x36, 2, 8) + out + third + i32(1) + b"\x71\x10" + leb(skip)
                       + out + access(0x35, 2, 8)),
            module.add(ROOT, I64, [], out + start + b"\x6a" + access(0x36, 2) + out + length + access(0x36, 2, 4)
                       + out + third + access(0x36, 2, 8) + out + b"\x10" + leb(always) + out + access(0x35, 2, 8)),
            module.add(ROOT, I64, [], clear + out + third + start + b"\x6a" + length + b"\x10" + leb(core) + found),
            # the third number is the other text, the fourth what its length adds
            module.add(ROOT, I64, [], start + b"\x6a" + length + i32(DATA) + third + b"\x6a" + length
                       + get(3) + b"\xa8\x6a\x10" + leb(same) + b"\xad"),
            module.add(ROOT, I64, [], get(3) + b"\x10" + leb(roundf) + b"\xbc\xad"),
        ]
        asked = []
        for _ in range(1000):
            first, count = rng.randrange(1500), rng.choice((0, 1, 2, 3, 4, 5, 7, 8, 9, 31, 64, 800))
            asked.append((0, struct.pack("<IIQd", roots[0] + 1, first, count, rng.choice(b'ab"\\\n\x00\xffz')) + bytes(8)))
            other = first + 3000 if first + count <= 900 and rng.random() < 0.7 else rng.randrange(1500)
            if rng.random() < 0.5:
                first, other = first & ~3, other & ~3
            asked.append((0, struct.pack("<IIQd", roots[1] + 1, first, count, other) + bytes(8)))
            for root in roots[2:4]:
                asked.append((0, struct.pack("<IIQd", root + 1, first, count, rng.randrange(count + 1)) + bytes(8)))
            asked.append((0, struct.pack("<IIQd", roots[4] + 1, first, count, rng.choice(b'ab"\\\n\x00\xffz')) + bytes(8)))
            asked.append((0, struct.pack("<IIQdf", roots[5] + 1, first, count, other, rng.random() < 0.1) + bytes(4)))
        near = [n + d for n in (0.0, 1.0, 2.0, 3.0, 1023.0, 4194304.0, 8388607.0, 16777216.0) for d in (0.0, 0.5, 0.25)]
        near += [0.49999997, 0.50000006, 1.4999999, 2.4999998, 1e-45, 1e-38, 4.5e15, 3.4e38, float("inf")]
        near += [struct.unpack("<f", rng.getrandbits(32).to_bytes(4, "little"))[0] for _ in range(1000)]
        for x in near:
            if x == x:              # nobody looks at the bits of a NaN
                for y in (x, -x):
                    asked.append((0, struct.pack("<IIQdf", roots[6] + 1, 0, 0, 0, y) + bytes(4)))
        binary = finish(module)
        answers, pages = compare_pages(binary, asked)
        bound = {name: sum(page.count(f"]=D.X.{name}\n") for page in pages.values())
                 for name in ("memchr", "memcmp", "skip_to_escape", "same_bytes", "roundf")}
        self.assertEqual(bound, {"memchr": 2, "memcmp": 1, "skip_to_escape": 2, "same_bytes": 1, "roundf": 1})
        for i, root in enumerate(roots):    # found and not found, less and equal and greater
            kinds = {a[:16] for (_, data), a in zip(asked, answers) if data[0] == root + 1}
            self.assertGreater(len(kinds), 1 if i == 5 else 2)      # equal or not

    def test_missing_page_never_arms_the_turn_controller(self):
        # Even a page of constants has to register. An include that failed
        # quietly used to leave every function present.
        module = Builder(bytes(range(256)) * 235)
        with small_pages():
            payload = planner.render(finish(module))
        self.assertNotIn("F[0]=", payload["CivvisPlanner0000.lua"])
        with tempfile.TemporaryDirectory() as root:
            for name, text in payload.items():
                (Path(root) / name).write_text(text)
            subprocess.run([LUA, "-e", """
                CivvisPlanner={version=1}
                function include(name)
                    if name~='CivvisPlanner0000' then dofile(name..'.lua') end
                end
                local ok,err=pcall(include,'CivvisPlanner')
                assert(not ok and err:find("missing CIVVIS planner page"))
                assert(not CivvisPlanner and not CivvisPlannerImage)
                """], check=True, cwd=root)


if __name__ == "__main__" and len(sys.argv) > 2:
    if not LUA:
        sys.exit("needs Lua 5.1")
    first, last = int(sys.argv[1]), int(sys.argv[2])
    # Bound the number of compiled modules one Node process can retain.
    for start in range(first, last + 1, 50):
        with reference() as node:
            for number in range(start, min(last + 1, start + 50)):
                try:
                    run_seed(number, node=node)
                except Exception as why:
                    print(f"module {number}: {str(why)[:1800]}", flush=True)
                    sys.exit(1)
                if number % 25 == 0:
                    print(f"{number} modules agree", flush=True)
    sys.exit()

if __name__ == "__main__":
    unittest.main()
