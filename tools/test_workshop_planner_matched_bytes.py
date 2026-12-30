"""Check byte comparisons that compile to XOR and a mask in the Solo planner."""
from pathlib import Path
import random
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_workshop_planner import (  # noqa: E402
    Builder, I64, PAGES, REQUEST, ROOT, TOOLS, access, compare_pages, const, finish, get, put, tee,
)


def compare_bytes():
    module = Builder()
    # Rust's test for a matching byte. A borrow between bytes also sets
    # the next bit if that byte differs in only its least significant bit.
    ones, high = 0x0101010101010101, 0x8080808080808080
    mask = (get(1) + get(0) + access(0x29, 2) + b"\x85" + tee(4)
            + const(I64, -1) + b"\x85" + get(4) + const(I64, -ones)
            + b"\x7c\x83" + const(I64, high) + b"\x83")
    # Only the first may discard the XOR. In the second, the original
    # result in local 4 is still read after computing the mask.
    roots = [module.add(ROOT, I64, [I64, I64], mask + tail)
             for tail in (put(4) + get(4), put(5) + get(4) + get(5) + b"\x85")]
    return finish(module), roots


@TOOLS
class MatchedBytes(unittest.TestCase):
    def test_full_masks_including_borrows_across_the_word_boundary(self):
        binary, roots = compare_bytes()
        rng = random.Random(8401)
        cases = [(rng.getrandbits(64), rng.getrandbits(64)) for _ in range(256)]
        for n in range(256):
            # Every way the eight pairs can agree, differ by one bit
            # or end a chain of borrows, with either value of the low bit.
            a = rng.getrandbits(64)
            for diff in (1, 2, 255):
                xor = sum(diff << (8 * i) for i in range(8) if n & (1 << i))
                cases.append((a, a ^ xor))
        requests = [(0, struct.pack("<IIQQ", root + 1, REQUEST + 16, a, b) + bytes(8))
                    for root in roots for a, b in cases]
        _, pages = compare_pages(binary, requests)
        code = pages["CivvisPlanner0000.lua"]
        self.assertEqual(code.count("N.match_word("), 2)
        self.assertEqual(code.count("N.zero_byte_mask("), 1)

    def test_invalid_low_and_high_words_trap(self):
        binary, roots = compare_bytes()
        end = PAGES[0] * 65536
        requests = [(0, struct.pack("<IIQ", roots[0] + 1, address, 0) + bytes(16))
                    for address in (end - 4, end)]
        replies, _ = compare_pages(binary, requests)
        self.assertEqual(replies, ["trap", "trap"])


if __name__ == "__main__":
    unittest.main()
