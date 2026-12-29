"""Compare Rust's word-at-a-time byte tests with the emitted Lua."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from test_workshop_planner import Builder, I64, ROOT, TOOLS, compare, const, finish, get, i32, questions, tee  # noqa: E402


def mask(value, other=None):
    # (0x01010100 - value) | value
    return i32(0x01010100) + value + b"\x6b" + (value if other is None else other) + b"\x72"


class ByteSearch(unittest.TestCase):
    @TOOLS
    def test_full_byte_mask_keeps_borrows_between_the_words(self):
        module = Builder(b"")
        ones = 0x0101010101010101
        high = 0x8080808080808080

        def search(*, local=4, other=4, flip=-1, sub=ones, mask=high, op=b"\x83"):
            return (get(1) + tee(local) + const(I64, flip) + b"\x85" + get(other)
                    + const(I64, -sub) + b"\x7c" + op + const(I64, mask) + b"\x83")

        # Test the mask itself, the original local, several near misses,
        # and a wide local index. The mask can also flag a 1 after a 0.
        # A return can end a valid function before the end of the probe.
        early = get(1) + tee(4) + const(I64, -1) + b"\x85" + get(4) + const(I64, -ones) + b"\x0f"
        cases = [search(), search() + get(4) + b"\x85", search(other=5),
                 search(flip=-2), search(sub=ones + 1), search(mask=high >> 1),
                 search(op=b"\x84"), early, b"\x01" * 505 + search()]
        roots = [module.add(ROOT, I64, [I64, I64], code) for code in cases]
        roots.append(module.add(ROOT, I64, [I64] * 125, search(local=128, other=128)))
        binary = finish(module)
        code = "".join(planner._pages(planner.Module.read(binary)))
        self.assertEqual(code.count("N.zero_byte_mask("), 3)
        requests = questions(roots, 909, 64)
        for root in roots:
            for n in range(256):
                word = sum((n >> i & 1) << (i * 8) for i in range(8))
                requests.append((0, struct.pack("<IIQ", root + 1, 0, word) + bytes(16)))
        compare(binary, requests)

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
        self.assertEqual(code.count("%2^24<2^16"), 6)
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
