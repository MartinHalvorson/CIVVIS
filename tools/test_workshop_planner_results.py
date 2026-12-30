"""Comparisons of two pairs of 64-bit values in the Single Player planner."""
from itertools import permutations
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.lower import zero_pair  # noqa: E402
from test_workshop_planner import (  # noqa: E402
    Builder, I64, PAGES, REQUEST, ROOT, TOOLS, access, compare_pages, const, finish, get, i32,
)


class CompareWords(unittest.TestCase):
    def test_never_repeat_a_read_or_make_a_conditional_read_unconditional(self):
        lo = "N.bor(N.bxor(s0,11),N.bxor(v3,22))"
        hi = "N.bor(N.bxor(t0,33),N.bxor(w3,44))"
        self.assertNotIn("N.diff", zero_pair(lo, hi))
        read = "M.load32(m,v1)"
        self.assertEqual(zero_pair(lo.replace("s0", read), hi).count(read), 1)
        high = hi.replace("t0", read)
        self.assertEqual(zero_pair(lo, high), f"(N.diff(s0,11,v3,22)==0 and {high}==0)")

    @TOOLS
    def test_the_position_of_every_word_matters(self):
        module = Builder()
        words = (0xFEDCBA98, 0x89ABCDEF, 0xF1234567, 0x76543210)
        a, b = struct.unpack("<QQ", struct.pack("<4I", *words))
        first = get(1) + const(I64, a) + b"\x85"
        second = i32(REQUEST) + access(0x29, 3, 16) + const(I64, b) + b"\x85"
        mask = first + second + b"\x84"
        roots = [module.add(ROOT, I64, [], mask + suffix) for suffix in
                 (b"\x50\xad", b"\x50\x45\xad", b"")]
        cases = list(permutations(words)) + [(0,) * 4, (2**32 - 1,) * 4]
        for i, j in permutations(range(4), 2):
            changed = list(words)
            changed[i] += 1
            changed[j] -= 1
            cases.append(changed)
        requests = [(0, struct.pack("<II4I", root + 1, 0, *values) + bytes(8))
                    for root in roots for values in cases]
        answers, pages = compare_pages(finish(module), requests)
        self.assertNotIn("N.diff(", pages["CivvisPlanner0000.lua"])
        self.assertEqual([int.from_bytes(bytes.fromhex(row)[:8], "little") for row in answers[:len(cases)]],
                         [1] + [0] * (len(cases) - 1))

    @TOOLS
    def test_every_word_is_read_even_when_another_already_differs(self):
        module = Builder()
        end = PAGES[0] * 65536
        roots = []
        load = get(0) + access(0x29, 2)
        for first, second in ((load, get(1)), (get(1), load)):
            code = first + const(I64, 0x123456789ABCDEF0) + b"\x85"
            code += second + const(I64, 0x2468ACE013579BDF) + b"\x85"
            roots.append(module.add(ROOT, I64, [], code + b"\x84\x50\xad"))
        requests = [(0, struct.pack("<IIQ", root + 1, addr, 0) + bytes(16))
                    for root in roots for addr in (end - 4, end)]
        answers, _ = compare_pages(finish(module), requests)
        self.assertEqual(answers, ["trap"] * len(requests))


if __name__ == "__main__":
    unittest.main()
