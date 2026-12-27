"""Compare Rust's word-at-a-time byte tests with the emitted Lua."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from test_workshop_planner import Builder, I64, ROOT, TOOLS, compare, finish, get, i32, questions  # noqa: E402


def mask(value, other=None):
    # (0x01010100 - value) | value
    return i32(0x01010100) + value + b"\x6b" + (value if other is None else other) + b"\x72"


class ByteSearch(unittest.TestCase):
    @TOOLS
    def test_high_bits_of_either_word_keep_the_mask_value(self):
        module = Builder(b"")
        x, y = get(0), get(1) + b"\xa7"
        # Test the actual bits (multiple high bytes can be set), both
        # senses of a branch and similar operations that must stay distinct.
        expr = x + y + b"\x72" + i32(0x80808080) + b"\x71"
        cases = [expr, expr + b"\x45", expr + i32(0) + b"\x47",
                 x + y + b"\x73" + i32(0x80808080) + b"\x71",
                 x + y + b"\x72" + i32(0x80808000) + b"\x71"]
        roots = [module.add(ROOT, I64, [], code + b"\xad") for code in cases]
        binary = finish(module)
        code = "".join(planner._pages(planner.Module.read(binary)))
        self.assertEqual(code.count("N.byte_high_bits("), 3)
        requests = questions(roots, 881, 64)

        def word(bits):
            return sum((128 if bits >> i & 1 else 127) << (8 * i) for i in range(4))

        for root in roots:
            for bits in range(256):
                requests.append((0, struct.pack("<IIQ", root + 1, word(bits), word(bits >> 4)) + bytes(16)))
        compare(binary, requests)

    @TOOLS
    def test_compared_words_and_near_misses(self):
        module = Builder(b"")
        x, y = get(0), get(1) + b"\xa7"
        high = i32(0x80808080)
        cases = [mask(x), mask(x) + mask(y) + b"\x71", mask(x, y), mask(x) + mask(y, x) + b"\x71"]
        roots = [module.add(ROOT, I64, [], expr + high + b"\x71" + high + op + b"\xad")
                 for expr in cases for op in (b"\x46", b"\x47")]
        binary = finish(module)
        code = "".join(planner._pages(planner.Module.read(binary)))
        # One-word and two-word forms, for both equality and inequality.
        # The two forms that OR in a different word must stay unchanged.
        self.assertEqual(code.count("%16777216<65536"), 6)
        requests = questions(roots, 487, 48)
        for root in roots:
            for value in (0, 1, 127, 128, 255):
                for shift in range(0, 32, 8):
                    word = (0xFFFFFFFF & ~(255 << shift)) | (value << shift)
                    for a, b in ((word, 0x01010101), (0x01010101, word)):
                        requests.append((0, struct.pack("<IIQ", root + 1, a, b) + bytes(16)))
        compare(binary, requests)


if __name__ == "__main__":
    unittest.main()
