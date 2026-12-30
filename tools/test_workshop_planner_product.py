"""Exercise full-width products in an emitted planner against WebAssembly."""
from pathlib import Path
import random
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from test_workshop_planner import (  # noqa: E402
    Builder, I64, REQUEST, ROOT, TOOLS, WIDE, access, compare, compare_pages, const,
    finish, get, i32,
)


class Products(unittest.TestCase):
    @TOOLS
    def test_constant_word_sums_at_the_exact_product_limit(self):
        # The bound applies to the sum of the two words, including
        # products where the carry into the high word is nearly 2**21.
        limit = 2**21
        small = [0, 1, 10, 0x100000001B3, limit, limit << 32,
                 (1 << 32) | (limit - 1), ((limit - 1) << 32) | 1]
        large = [limit + 1, 1 << 32 | limit, limit << 32 | 1, 2**64 - 1]
        rng = random.Random(2841)
        values = WIDE + [rng.getrandbits(64) for _ in range(128)]
        for factors, helper in ((small, False), (large, True)):
            module = Builder()
            requests = []
            for factor in factors:
                root = module.add(ROOT, I64, [], get(1) + const(I64, factor) + b"\x7e")
                requests.extend((0, struct.pack("<IIQ", root + 1, 0, x) + bytes(16)) for x in values)
            _, pages = compare_pages(finish(module), requests)
            self.assertEqual(planner._CALLS["N.mul64("] in "".join(pages.values()), helper)

    @TOOLS
    def test_a_new_byte_and_a_product_can_reuse_the_same_registers(self):
        module = Builder()
        # The rules loader updates the two words after every byte. Read
        # the next byte at a different offset each time through the chain.
        code = get(1)
        for offset in range(16, 24):
            code += i32(REQUEST) + access(0x31, 0, offset) + b"\x85" + const(I64, 0x100000001B3) + b"\x7e"
        root = module.add(ROOT, I64, [], code)
        requests = [(0, struct.pack("<IIQQQ", root + 1, 0, x, y, 0)) for x in WIDE for y in WIDE]
        _, pages = compare_pages(finish(module), requests)
        emitted = "".join(pages.values())
        self.assertEqual(emitted.count(planner._CALLS["N.mul64("]), 0)
        self.assertEqual(emitted.count(planner._CALLS["N.bxor("]), 0)

    @TOOLS
    def test_two_full_words_and_carries_at_the_half_word_boundaries(self):
        module = Builder(b"")
        # Read both inputs as integers, including values whose bit patterns
        # would be NaNs if passed through the floating point arguments.
        multiply = get(1) + i32(REQUEST) + access(0x29, 3, 16) + b"\x7e"
        root = module.add(ROOT, I64, [], multiply)
        values = WIDE + [
            2**21 - 1, 2**21, 2**21 + 1,
            0xFFFF0000FFFF, 0xFFFF0000FFFF0000, 0xFFFFFFFF0000FFFF,
        ]
        pairs = [(x, y) for x in values for y in values]
        rng = random.Random(9696)
        pairs.extend((rng.getrandbits(64), rng.getrandbits(64)) for _ in range(2048))
        compare(finish(module), [(0, struct.pack("<IIQQQ", root + 1, 0, x, y, 0)) for x, y in pairs])
