"""Read the closed wasm32 module emitted by the turn planner build.

The input is checked with WebAssembly.validate in the build, before translation.
This reader is deliberately narrower. Refuse new features, imports, or sections
rather than silently losing decisions as the toolchain changes.
"""
from __future__ import annotations

import struct
from dataclasses import dataclass, field


class Reader:
    def __init__(self, data: bytes):
        self.data = data
        self.pos = 0

    def byte(self) -> int:
        v = self.data[self.pos]
        self.pos += 1
        return v

    def take(self, n: int) -> bytes:
        pos = self.pos
        self.pos += n
        if self.pos > len(self.data):
            raise ValueError("truncated wasm")
        return self.data[pos:self.pos]

    def leb(self, signed=False) -> int:
        b = self.data[self.pos]
        self.pos += 1
        if b < 128:
            return b - 128 if signed and b >= 64 else b
        value, shift = b & 127, 7
        while b & 128:
            b = self.data[self.pos]
            self.pos += 1
            value |= (b & 127) << shift
            shift += 7
            if shift > 70:
                raise ValueError("invalid LEB128")
        return value - (1 << shift) if signed and b & 64 else value

    def blob(self) -> bytes:
        return self.take(self.leb())

    def check(self, value: int, expect: int) -> None:
        if value != expect:
            raise ValueError(f"expected {expect}, found {value} at {self.pos}")

    def done(self) -> None:
        self.check(self.pos, len(self.data))

    def limits(self) -> tuple[int, int | None]:
        flags = self.leb()
        if flags not in (0, 1):
            raise ValueError("expected 32-bit unshared memory/table")
        return self.leb(), self.leb() if flags else None

    def constant(self, op: int) -> int | float:
        if op == 0x41:
            return self.leb(True) & 0xffff_ffff
        if op == 0x42:
            return self.leb(True) & 0xffff_ffff_ffff_ffff
        if op in (0x43, 0x44):
            return struct.unpack("<f" if op == 0x43 else "<d", self.take(4 if op == 0x43 else 8))[0]
        raise ValueError(f"unsupported constant opcode {op:#x}")

    def init(self, op=0x41) -> int | float:
        self.check(self.byte(), op)
        value = self.constant(op)
        self.check(self.byte(), 11)
        return value


@dataclass
class Module:
    # (parameter types, result types). Type IDs are kept for indirect calls.
    types: list[tuple[bytes, bytes]] = field(default_factory=list)
    names: dict[int, str] = field(default_factory=dict)
    words_only: set[int] = field(default_factory=set)
    signatures: list[int] = field(default_factory=list)
    type_ids: list[int] = field(default_factory=list)
    table: dict[int, int] = field(default_factory=dict)
    memory: tuple[int, int | None] = (0, None)
    globals: list[tuple[int, int | float]] = field(default_factory=list)
    exports: dict[str, int] = field(default_factory=dict)
    code: list[bytes] = field(default_factory=list)
    data: list[tuple[int, bytes]] = field(default_factory=list)

    @classmethod
    def read(cls, binary: bytes) -> Module:
        m = cls()
        r = Reader(binary)
        if r.take(8) != b"\0asm\1\0\0\0":
            raise ValueError("expected WebAssembly 1")
        while r.pos < len(binary):
            tag, part = r.byte(), Reader(r.blob())
            if tag:
                m.section(tag, part)
                part.done()
            elif part.blob() == b"name":
                m.read_names(part)
        r.check(len(m.code), len(m.signatures))
        if not m.memory[0]:
            raise ValueError("expected exported linear memory")
        return m

    @property
    def stack(self) -> int:
        """Top of the compiler's own stack if global 0 is its pointer, else 0.
        It grows down from there, in steps of 16 bytes."""
        ty, value = self.globals[0] if self.globals else (0, 0)
        return value if ty == 127 and value >= 65536 and value % 16 == 0 else 0

    def read_names(self, r: Reader) -> None:
        while r.pos < len(r.data):
            tag, part = r.byte(), Reader(r.blob())
            if tag == 1:
                for _ in range(part.leb()):
                    index = part.leb()
                    self.names[index] = part.blob().decode(errors="replace")

    def section(self, tag: int, r: Reader) -> None:
        if tag == 1:
            seen = {}
            for _ in range(r.leb()):
                r.check(r.byte(), 0x60)
                args, results = r.blob(), r.blob()
                if len(results) > 1 or set(args + results) - {124, 125, 126, 127}:
                    raise ValueError("expected numeric single-result signatures")
                if set(args + results) <= {127}:
                    self.words_only.add(len(self.types))
                self.type_ids.append(seen.setdefault((args, results), len(self.types)))
                self.types.append((args, results))
        elif tag == 2:
            if r.leb():
                raise ValueError("planner must be self-contained, found host imports")
        elif tag == 3:
            self.signatures = [r.leb() for _ in range(r.leb())]
        elif tag == 4:
            r.check(r.leb(), 1)
            r.check(r.byte(), 0x70)
            r.limits()
        elif tag == 5:
            r.check(r.leb(), 1)
            self.memory = r.limits()
        elif tag == 6:
            for _ in range(r.leb()):
                ty = r.byte()
                r.byte()  # mutability, already checked by the validator
                self.globals.append((ty, r.init(0x41 + 127 - ty)))
        elif tag == 7:
            for _ in range(r.leb()):
                name = r.blob().decode()
                kind, index = r.byte(), r.leb()
                if kind == 0:
                    self.exports[name] = index
        elif tag == 9:
            for _ in range(r.leb()):
                r.check(r.leb(), 0)
                offset = r.init()
                for i in range(r.leb()):
                    self.table[offset + i] = r.leb()
        elif tag == 10:
            self.code = [r.blob() for _ in range(r.leb())]
        elif tag == 11:
            for _ in range(r.leb()):
                r.check(r.leb(), 0)
                self.data.append((r.init(), r.blob()))
        elif tag == 12:
            r.leb()  # datacount
        else:
            raise ValueError(f"unsupported wasm section {tag}")


# Core instruction encodings, in binary order. An entry records the arity and
# the corresponding Lua helper, even when the emitter has a faster inline form.
NUMERIC: dict[int, tuple[int, str]] = {}


def _ops(code, ty, arity, suffixes):
    for offset, suffix in enumerate(suffixes.split()):
        NUMERIC[code + offset] = arity, ty + "_" + suffix


for _ty, _cmp, _arith in (("i32", 0x45, 0x67), ("i64", 0x50, 0x79)):
    _ops(_cmp, _ty, 1, "eqz")
    _ops(_cmp + 1, _ty, 2, "eq ne lt_s lt_u gt_s gt_u le_s le_u ge_s ge_u")
    _ops(_arith, _ty, 1, "clz ctz popcnt")
    _ops(_arith + 3, _ty, 2, "add sub mul div_s div_u rem_s rem_u and or xor shl shr_s shr_u rotl rotr")
for _ty, _cmp, _arith in (("f32", 0x5b, 0x8b), ("f64", 0x61, 0x99)):
    _ops(_cmp, _ty, 2, "eq ne lt gt le ge")
    _ops(_arith, _ty, 1, "abs neg ceil floor trunc nearest sqrt")
    _ops(_arith + 7, _ty, 2, "add sub mul div min max copysign")
_ops(0xa7, "i32", 1, "wrap_i64 trunc_f32_s trunc_f32_u trunc_f64_s trunc_f64_u")
_ops(0xac, "i64", 1, "extend_i32_s extend_i32_u trunc_f32_s trunc_f32_u trunc_f64_s trunc_f64_u")
_ops(0xb2, "f32", 1, "convert_i32_s convert_i32_u convert_i64_s convert_i64_u demote_f64")
_ops(0xb7, "f64", 1, "convert_i32_s convert_i32_u convert_i64_s convert_i64_u promote_f32")
_ops(0xbc, "i32", 1, "reinterpret_f32")
_ops(0xbd, "i64", 1, "reinterpret_f64")
_ops(0xbe, "f32", 1, "reinterpret_i32")
_ops(0xbf, "f64", 1, "reinterpret_i64")
_ops(0xc0, "i32", 1, "extend8_s extend16_s")
_ops(0xc2, "i64", 1, "extend8_s extend16_s extend32_s")
for _i, _ty in enumerate(("i32", "i64")):
    _ops(0xfc00 + _i * 4, _ty, 1, "trunc_sat_f32_s trunc_sat_f32_u trunc_sat_f64_s trunc_sat_f64_u")

MEMORY = """i32_load i64_load f32_load f64_load
i32_load8_s i32_load8_u i32_load16_s i32_load16_u
i64_load8_s i64_load8_u i64_load16_s i64_load16_u i64_load32_s i64_load32_u
i32_store i64_store f32_store f64_store i32_store8 i32_store16
i64_store8 i64_store16 i64_store32""".split()
