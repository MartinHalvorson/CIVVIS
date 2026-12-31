"""Every numeric WebAssembly instruction gives Node's result in the Workshop's Lua.

Each instruction becomes small functions of its own: on two registers, on a
register and a constant, and, for a result that is a truth value, as the
condition of a branch and its opposite. tools/civ6_control/planner turns them
into Lua the same way as the planner itself.
"""
from __future__ import annotations

from math import isnan
import operator
from pathlib import Path
import random
import re
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.lower import REAL  # noqa: E402
from civ6_control.planner.wasm import NUMERIC  # noqa: E402
import test_workshop_planner as bench  # noqa: E402
from test_workshop_planner import F32, F64, I32, I64, ROOT, const, get, put  # noqa: E402

TYPES = {"i32": I32, "i64": I64, "f32": F32, "f64": F64}


def instructions():
    """Opcode bytes, name, operand type, result type, number of operands."""
    for code, (arity, name) in NUMERIC.items():
        kind, op = name.split("_", 1)
        source = result = kind
        if op in ("eqz", "eq", "ne") or op[:3] in ("lt_", "gt_", "le_", "ge_") or op in ("lt", "gt", "le", "ge"):
            result = "i32"
        for other in TYPES:
            if f"_{other}" in f"_{op}" and other != kind:
                source = other
        encoded = bytes([code]) if code < 256 else b"\xfc" + bytes([code & 255])
        yield encoded, name, TYPES[source], TYPES[result], arity


def float_bits(value: float, width: int) -> int:
    return int.from_bytes(struct.pack("<f" if width == 32 else "<d", value), "little")


def samples(ty: int, rng: random.Random, trials: int) -> list[int]:
    width = 32 if ty in (I32, F32) else 64
    if ty in (I32, I64):
        out = [0, 1, 2, 3, 7, 8, 15, 16, 31, 32, 33, 63, 64, 65, 2**width - 1, 2**width - 2]
        for n in (31, 32, 53, 63, *range(4, width)):
            if n < width:
                out += [2**n - 1, 2**n, 2**n + 1]
        if width == 64:         # half way between two floats, and just beside
            out += [2**n + 2**(n - 24) * k + off for n in (53, 54, 55, 63) for k in (1, 3) for off in (-1, 0, 1)]
            out.append(2**64 - 2**32)
    else:
        out = [float_bits(x, width) for x in (0.0, -0.0, 0.5, -0.5, 1.5, -2.5, float("inf"), -float("inf"), float("nan"))]
        for x in (1.0, 2.0**31, 2.0**32, 2.0**63, 2.0**64, 2.0**-126):
            for sign in (1, -1):
                out += [float_bits(sign * x, width) + off for off in (-1, 0, 1)]
        out += [1, 2**(width - 1) + 1, float_bits(float("inf"), width) - 1]
        if width == 64:         # half way between two floats of single precision, and just beside
            for x in (1 + 2.0**-24, 1 + 3 * 2.0**-24, 2 - 2.0**-24):
                for n in (0, 127, -125, -126, -127, -128, -130):
                    step = 2.0**max(n, -126)
                    out += [float_bits(2.0**n + (x - 1) * step, 64) + off for off in (-1, 0, 1)]
            out += [float_bits(2.0**-150, 64), 1 << 52]
    return out + [rng.getrandbits(rng.randint(1, width)) for _ in range(trials)]


def number(ty: int, bits: int) -> float:
    layout = "<f" if ty == F32 else "<d"
    return struct.unpack(layout, bits.to_bytes(struct.calcsize(layout), "little"))[0]


def is_nan(ty: int, bits: int) -> bool:
    return ty in (F32, F64) and number(ty, bits) != number(ty, bits)


def literal(ty: int, bits: int) -> bytes:
    """A constant instruction. Every NaN becomes the usual one."""
    if ty in (I32, I64):
        return const(ty, bits)
    return const(ty, float("nan") if is_nan(ty, bits) else number(ty, bits))


def operand(ty: int, index: int) -> bytes:
    """Argument 1 or 4 of a root, both of them raw 64-bit words."""
    word = get(index)
    if ty in (I32, F32):
        word += b"\xa7"
    return word + (b"\xbe" if ty == F32 else b"\xbf" if ty == F64 else b"")


def answer(ty: int) -> bytes:
    """The result on the stack as an i64. A NaN has no bits worth comparing."""
    if ty == I32:
        return b"\xad"
    if ty == I64:
        return b""
    t = 5 if ty == F32 else 6
    same = b"\x5b" if ty == F32 else b"\x61"
    code = put(t) + get(t) + const(ty, 1.25) + get(t) + get(t) + same + b"\x1b"
    return code + (b"\xbc\xad" if ty == F32 else b"\xbd")


class Numbers(unittest.TestCase):
    def test_the_list_is_complete(self):
        self.assertEqual(len(list(instructions())), 136)

    def test_comparisons_with_a_nan_also_hold_in_the_games_own_lua(self):
        # Civ VI runs Havok Script. There a NaN is less than, equal to and
        # greater than every number, itself included, and never unequal.
        class Game(float):
            def __lt__(self, other):
                return isnan(self) or isnan(other) or float(self) < float(other)

            def __gt__(self, other):
                return isnan(self) or isnan(other) or float(self) > float(other)

            def __le__(self, other):
                return isnan(self) or isnan(other) or float(self) <= float(other)

            def __ge__(self, other):
                return isnan(self) or isnan(other) or float(self) >= float(other)

            def __eq__(self, other):
                return isnan(self) or isnan(other) or float(self) == float(other)

            def __ne__(self, other):
                return not self == other

        nan = float("nan")
        self.assertTrue(Game(nan) < Game(1) and Game(nan) == Game(nan) and not Game(nan) != Game(1))
        for name, text in REAL.items():
            code = compile(text.format(a="a", b="b").replace("~=", "!="), name, "eval")
            for a in (-1.0, 0.0, 2.0, float("inf"), nan):
                for b in (-1.0, 0.0, 2.0, float("inf"), nan):
                    want = getattr(operator, name)(a, b)
                    for lua in (float, Game):
                        with self.subTest(op=name, a=a, b=b, lua=lua.__name__):
                            self.assertEqual(eval(code, {"a": lua(a), "b": lua(b)}), want)

    def test_every_check_for_a_nan_works_in_the_games_own_lua(self):
        source = (Path(bench.planner.__file__).parent / "Numbers.lua").read_text(encoding="utf-8")
        checks = [line.strip() for line in source.splitlines()
                  if re.search(r"\b(\w+) ~= \1\b", line) and not line.strip().startswith("--")]
        self.assertGreater(len(checks), 5)
        for line in checks:
            # Alone it is enough only where the NaN goes back as it came.
            self.assertTrue(re.search(r"\b(\w+) ~= \1 or \1 < \1\b", line) or "then return x end" in line
                            or line.startswith("if a ~= a or a "), line)

    @bench.TOOLS
    def test_bitwise_masks_in_either_register_and_both_halves(self):
        # The low byte pair (0, 0) is still read when the upper bytes
        # are nonzero. Include the opposite table corner and both orders
        # of the byte/word case. Neither operand is a compile-time mask.
        words = [0, 1, 255, 256, 0x80000000, 0xFFFFFFFF, 0x00FF0000,
                 0xAA005500000000FF, 0xFFFFFFFF00000000, 0x8000000080000000,
                 # Complement either half, or both. Equal upper words can
                 # have completely different partners in the low half.
                 0xFFFFFFFFFFFFFFFF, 0xFFFFFFFF12345678, 0x12345678FFFFFFFF,
                 0x12345678ABCDEF00, 0x1234567800000000,
                 # Carry across each byte of the paired sums, including
                 # an upper sum with two full words near the limit.
                 0xFE00FF01, 0xFFFF00FF, 0xFFEA7BFF, 0xFFFFDF81,
                 0xFFFFFFFEFFFFDF81, 0xAABBCCDDFFEA7BFF]
        module = bench.Builder()
        second = bench.i32(bench.REQUEST) + bench.access(0x29, 3, 16) + put(4)
        asked = []
        for code, name, source, result, _ in instructions():
            if name.endswith(("_and", "_or", "_xor")):
                body = second + operand(source, 1) + operand(source, 4) + code + answer(result)
                root = module.add(ROOT, I64, [I64], body)
                for a in words:
                    for b in words:
                        asked.append((0, struct.pack("<IIQQ", root + 1, 0, a, b) + bytes(8)))
        self.assertEqual(len(asked), 6 * len(words) ** 2)
        bench.compare(bench.finish(module), asked)

    @bench.TOOLS
    def test_a_negative_zero_is_an_ordinary_zero_once_it_is_an_integer(self):
        # Lua keeps the sign, and only a number made from the integer shows it.
        module = bench.Builder()
        asked = []
        for code, name, source, result, _ in instructions():
            if "_trunc_" in name:
                back = (b"\xb7" if result == I32 else b"\xb9") + b"\xbd"     # to f64, then its bits
                root = module.add(ROOT, I64, [], operand(source, 1) + code + back)
                for x in (0.0, -0.0, 0.75, -0.75, 1.0, 255.5):
                    asked.append((0, struct.pack("<IIQ", root + 1, 0, float_bits(x, 32 if source == F32 else 64))
                                  + bytes(16)))
        self.assertEqual(len(asked), 16 * 6)
        self.assertNotIn("trap", bench.compare(bench.finish(module), asked))

    @bench.TOOLS
    def test_products_with_a_small_sum_of_words(self):
        # Two registers keep the compiler from folding the product. Force
        # a carry into a nearly full high sum, just inside and outside the
        # limit where Lua can still represent every intermediate integer.
        module = bench.Builder()
        second = bench.i32(bench.REQUEST) + bench.access(0x29, 3, 16) + put(4)
        mul = next(code for code, name, *_ in instructions() if name == "i64_mul")
        body = second + operand(I64, 1) + operand(I64, 4) + mul + answer(I64)
        root = module.add(ROOT, I64, [I64], body)
        asked = []
        for total in (0, 1, 691, (1 << 21) - 1, 1 << 21, (1 << 21) + 1):
            for high in {0, min(total, 1), min(total, 256), total // 2, total}:
                small = (high << 32) | (total - high)
                for full in (0xFFFFFFFFFFFFFFFF, 0xFEDCBA9876543210, 0xFFFFFFFF00000001):
                    for a, b in ((full, small), (small, full)):
                        asked.append((0, struct.pack("<IIQQ", root + 1, 0, a, b) + bytes(8)))
        bench.compare(bench.finish(module), asked)

    @bench.TOOLS
    def test_whole_doubles_and_the_numbers_immediately_beside_them(self):
        # Negating a double exercises both reading and writing it. The next
        # double up has the same high word, but its low word must survive.
        module = bench.Builder()
        root = module.add(ROOT, I64, [I64, F32, F64], operand(F64, 1) + b"\x9a" + answer(F64))
        words = [0, 1 << 63, 1, float_bits(float("inf"), 64), float_bits(-float("inf"), 64)]
        for n in range(1, 258):
            bits = float_bits(n, 64)
            words.extend((bits - 1, bits, bits + 1, bits | (1 << 63)))
        asked = [(0, struct.pack("<IIQQ", root + 1, 0, w, 0) + bytes(8)) for w in words]
        bench.compare(bench.finish(module), asked)

    @bench.TOOLS
    def test_demote_near_exact_multiples_of_one_over_256(self):
        # Just past 65536, odd multiples land halfway between two floats.
        # Include the double on either side of each tie and check the sign
        # of zero by returning the actual f32 bits.
        module = bench.Builder()
        body = operand(F64, 1) + b"\xb6" + answer(F32)
        root = module.add(ROOT, I64, [I64, F32, F64], body)
        words = {0, 1, 1 << 63, (1 << 63) + 1}
        for n in (1, 3, 255, 256, 257, 3840, *range(2**24 - 5, 2**24 + 7)):
            for sign in (1, -1):
                bits = float_bits(sign * n / 256, 64)
                words.update((bits - 1, bits, bits + 1))
        asked = [(0, struct.pack("<IIQQ", root + 1, 0, w, 0) + bytes(8)) for w in sorted(words)]
        bench.compare(bench.finish(module), asked)

    @bench.TOOLS
    def test_demote_beside_a_single_and_halfway_to_the_next(self):
        # At every power of two a double holds: the halves an odd and an even
        # single lie beside, the doubles next to each, and all with both signs.
        # The arithmetic for ordinary singles starts and ends inside this range.
        rng = random.Random(24)
        module = bench.Builder()
        root = module.add(ROOT, I64, [I64, F32, F64], operand(F64, 1) + b"\xb6" + answer(F32))
        words = set()
        for exponent in range(-152, 130):
            for m in (0, 1, 2**23 - 1, rng.getrandbits(23), rng.getrandbits(23)):
                for half in (0, 1):
                    bits = (exponent + 1023) << 52 | m << 29 | half << 28
                    words.update((bits - 1, bits, bits + 1, bits + (1 << 27)))
        words.update({w | 1 << 63 for w in words})
        asked = [(0, struct.pack("<IIQQ", root + 1, 0, w, 0) + bytes(8)) for w in sorted(words)]
        bench.compare(bench.finish(module), asked)

    @bench.TOOLS
    def test_every_exponent_of_a_single_reads_back(self):
        module = bench.Builder()
        root = module.add(ROOT, I64, [I64, F32, F64], operand(F32, 1) + b"\xbb" + answer(F64))
        words = [sign << 31 | exponent << 23 | m for sign in (0, 1) for exponent in range(256)
                 for m in (0, 1, 2**22, 2**23 - 1)]
        asked = [(0, struct.pack("<IIQQ", root + 1, 0, w, 0) + bytes(8)) for w in words]
        bench.compare(bench.finish(module), asked)

    @bench.TOOLS
    def test_every_instruction(self):
        rng = random.Random(0xC1_66)
        module = bench.Builder()
        module.more = [0]
        asked = []
        extra = [I64, F32, F64]           # locals 4, 5 and 6

        def ask(root, a, b=0):
            asked.append((0, struct.pack("<IIQQ", root + 1, 0, a, b) + bytes(8)))

        # The second operand comes straight from the request: a Lua number
        # would not keep the bits of a NaN.
        second = bench.i32(bench.REQUEST) + bench.access(0x29, 3, 16) + put(4)
        for code, name, source, result, arity in instructions():
            one = samples(source, rng, 24)
            tail = answer(result)
            if arity == 1:
                root = module.add(ROOT, I64, extra, operand(source, 1) + code + tail)
                for a in one:
                    ask(root, a)
                for a in rng.sample(one, 8):
                    ask(module.add(ROOT, I64, extra, literal(source, a) + code + tail), 0)
                continue
            clean = b""
            if name.endswith("copysign"):         # a NaN's sign is not Lua's to see
                t = 5 if source == F32 else 6
                same = b"\x5b" if source == F32 else b"\x61"
                clean = put(t) + get(t) + const(source, 1.5) + get(t) + get(t) + same + b"\x1b"
            root = module.add(ROOT, I64, extra, second + operand(source, 1) + operand(source, 4) + clean + code + tail)
            for a in one:
                ask(root, a, rng.choice(one))
                ask(root, rng.choice(one[:30]), a)
                ask(root, a, a if rng.random() < 0.5 else a ^ 1)
            for _ in range(12):                     # two constants, which nobody may fold wrongly
                a, b = rng.choice(one[:30]), rng.choice(one)
                if not (name.endswith("copysign") and is_nan(source, b)):
                    ask(module.add(ROOT, I64, extra, literal(source, a) + literal(source, b) + code + tail), 0)
            for b in [*rng.sample(one[:30], 4), *rng.sample(one, 5)]:
                if name.endswith("copysign") and is_nan(source, b):
                    continue
                fixed = literal(source, b)
                root = module.add(ROOT, I64, extra, operand(source, 1) + fixed + code + tail)
                for a in rng.sample(one, 24):
                    ask(root, a)
                if result == I32 and source != I32 or name[4:6] in ("eq", "ne", "lt", "gt", "le", "ge"):
                    # if (a op b) 1 else 2, and the same with the opposite condition
                    for flip in (b"", b"\x45", b"\x45\x45"):
                        root = module.add(ROOT, I64, extra, operand(source, 1) + fixed + code + flip
                                          + b"\x04\x7e" + const(I64, 1) + b"\x05" + const(I64, 2) + b"\x0b")
                        for a in rng.sample(one, 10):
                            ask(root, a)
        answers = bench.compare(bench.finish(module), asked)
        self.assertGreater(len(answers), 20_000)
        self.assertGreater(answers.count("trap"), 100)


if __name__ == "__main__":
    unittest.main()
