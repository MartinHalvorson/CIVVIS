"""Compare the planner's postponed i32 remainders with the Wasm that asked for them."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.lower import lower  # noqa: E402
from civ6_control.planner.wasm import Module  # noqa: E402
from test_workshop_planner import (  # noqa: E402
    Builder, I64, ROOT, TOOLS, access, compare, finish, get, i32, questions,
)

A, B = get(0), get(1) + b"\xa7"
ADD, MUL, SIGNED = b"\x6a", b"\x6c", b"\x6f"


def rem(k):
    return i32(k) + b"\x70"


@TOOLS
class Remainders(unittest.TestCase):
    def check(self, *expressions):
        module = Builder()
        roots = [module.add(ROOT, I64, [], expr + b"\xad") for expr in expressions]
        binary = finish(module)
        edges = (0, 1, 4092, 4093, 65520, 65521, 2**31 - 1, 2**31, 2**32 - 2, 2**32 - 1)
        cases = [(0, struct.pack("<IIQ", root + 1, x, y) + bytes(16))
                 for root in roots for x in edges for y in edges]
        compare(binary, cases + questions(roots, 8129, 100))
        program = Module.read(binary)
        return ["\n".join(line for block in lower(program, root).blocks for line in block.lines)
                for root in roots]

    def test_only_the_last_remainder_is_needed(self):
        p = rem(65521)
        total, byte = self.check(A + p + i32(28705) + MUL + B + p + ADD + p,
                                 A + i32(255) + b"\x71" + p)
        self.assertEqual(total.count("%65521"), 1)
        self.assertNotIn("%65521", byte)

    def test_wrap_other_divisor_and_negative_operands(self):
        p = rem(65521)
        wrap, other, signed, negative = self.check(
            A + p + B + ADD + p, A + p + B + rem(313) + ADD + p,
            A + i32(65521) + SIGNED + i32(7) + MUL + p, A + p + i32(-1) + ADD + p)
        self.assertEqual(wrap.count("%65521"), 2)
        self.assertIn("%313", other)
        self.assertIn("rem_s", signed)
        self.assertIn("%4294967296", negative)

    def test_only_lift_the_product_that_stays_exact(self):
        # The reduced products both fit in a word. Only the first unreduced
        # product always stays below 2^52.
        p = rem(4093)
        small, large = self.check(*(A + p + i32(k) + MUL + p for k in (2**20 - 1, 2**20 + 1)))
        self.assertEqual(small.count("%4093"), 1)
        self.assertEqual(large.count("%4093"), 2)

    def test_byte_reads_survive_and_zero_divisors_still_trap(self):
        byte = A + i32(255) + b"\x71" + access(0x2D, 0)
        self.check(byte + rem(65521), A + rem(0) + rem(7))
