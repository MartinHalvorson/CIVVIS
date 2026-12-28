"""Exercise full-width products in an emitted planner against WebAssembly."""
from pathlib import Path
import random
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_workshop_planner import (  # noqa: E402
    Builder, I64, REQUEST, ROOT, TOOLS, WIDE, access, compare, finish, get, i32,
)


class Products(unittest.TestCase):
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
