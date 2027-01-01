"""Compare the Workshop planner's short integer operations with WebAssembly."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from civ6_control.planner.lower import zero_pair  # noqa: E402
from test_workshop_planner import (  # noqa: E402
    Builder, I64, PAGES, REQUEST, ROOT, SPECIAL, TOOLS, WIDE, access, compare_pages,
    const, finish, get, i32, questions,
)


class WordOps(unittest.TestCase):
    @TOOLS
    def test_either_word_can_have_only_two_low_bytes(self):
        module = Builder()
        # Both inputs are variable so none of the constant mask specializations apply.
        args = get(0) + get(1) + b"\xa7"
        roots = [module.add(ROOT, I64, [], args + bytes([op]) + b"\xad")
                 for op in (0x71, 0x72, 0x73)]  # i32.and, or, xor
        words = (0, 1, 0xFF, 0x100, 0x8080, 0xFFFE, 0xFFFF, 0x10000, 0x10001,
                 0xFF00FF, 0x1000000, 0x80000000, 0xF0F01234, 0xFFFFFFFE, 0xFFFFFFFF)
        requests = [(0, struct.pack("<IIQ", root + 1, x, y) + bytes(16))
                    for root in roots for x in words for y in words]
        _, pages = compare_pages(finish(module), requests)
        for name in ("N.band(", "N.bor(", "N.bxor("):
            self.assertIn(planner._CALLS[name], "".join(pages.values()))

    @TOOLS
    def test_only_an_unsigned_byte_can_leave_the_upper_bytes_untouched(self):
        for op in (0x31, 0x30, 0x33):  # i64.load8_u, load8_s, load16_u
            module = Builder()
            requests = []
            value = get(0) + access(op, 0)
            for code in (get(1) + value, value + get(1)):
                root = module.add(ROOT, I64, [], code + b"\x85" + const(I64, 3) + b"\x7e")
                for x in (0, 0x100, 0x89ABCDEF01234567, 2**64 - 1):
                    for byte in range(256):
                        data = struct.pack("<IIQBB", root + 1, REQUEST + 16, x, byte, 0xFF)
                        requests.append((0, data + bytes(14)))
            _, pages = compare_pages(finish(module), requests)
            # Only the unsigned byte can skip a full XOR before the product.
            self.assertEqual(planner._CALLS["N.bxor("] in "".join(pages.values()), op != 0x31)

    @TOOLS
    def test_masked_xor_keeps_all_bits_of_wide_and_sparse_masks(self):
        module = Builder()
        mask = get(0)
        lo = get(1) + b"\xa7"
        hi = get(1) + const(I64, 32) + b"\x88\xa7"
        xor = hi + lo + b"\x73"
        roots = [module.add(ROOT, I64, [], code + b"\xad") for code in (
            mask + xor + b"\x71",
            xor + mask + b"\x71",
            mask + xor + b"\x71\x45",
            mask + hi + lo + b"\x72\x71",  # OR instead of XOR
        )]
        requests = questions(roots, 573, 64)
        for root in roots:
            for m in (*range(256), 256, 511, 0x80000000, 0x55555555, 0xFFFFFFFF):
                for words in (0, 0xFF000000, 0xFFFFFFFE00000001, 0x89ABCD76FEDCBA98):
                    requests.append((0, struct.pack("<IIQ", root + 1, m, words) + bytes(16)))
        _, pages = compare_pages(finish(module), requests)
        self.assertEqual("".join(pages.values()).count(planner._CALLS["N.masked_xor("]), 3)

    @TOOLS
    def test_signed_halves_keep_the_sign_bit_and_round_down(self):
        module = Builder()
        x, y = get(0), get(1)
        roots = [module.add(ROOT, I64, [], code) for code in (
            x + i32(1) + b"\x75\xad",                         # i32.shr_s, zero extend
            x + i32(33) + b"\x75" + y + b"\xa7\x6a\xac",      # masked count, add, sign extend
            y + const(I64, 1) + b"\x87",                      # i64.shr_s crosses the words
            y + const(I64, 33) + b"\x87",
        )]
        requests = questions(roots, 812, 64)
        for root in roots:
            for a in SPECIAL:
                for b in WIDE:
                    requests.append((0, struct.pack("<IIQ", root + 1, a, b) + bytes(16)))
        _, pages = compare_pages(finish(module), requests)
        self.assertNotIn(planner._CALLS["N.shr_s("], "".join(pages.values()))

    @TOOLS
    def test_either_word_can_differ_in_a_pair_of_xors(self):
        module = Builder()
        a, b = 0x123456789ABCDEF0, 0x2468ACE013579BDF
        left = get(1) + const(I64, a) + b"\x85"
        right = i32(REQUEST) + access(0x29, 3, 16) + const(I64, b) + b"\x85"
        mask = left + right + b"\x84"
        tests = [mask + b"\x50\xad", mask + b"\x50\x45\xad", mask]
        roots = [module.add(ROOT, I64, [], code) for code in tests]
        requests = questions(roots, 813, 64)
        for root in roots:
            for diff in [0] + [1 << bit for bit in range(64)]:
                for x, y in ((a ^ diff, b), (a, b ^ diff)):
                    requests.append((0, struct.pack("<IIQQ", root + 1, 0, x, y) + bytes(8)))
        _, pages = compare_pages(finish(module), requests)
        code = "".join(pages.values())
        # Only the numeric result needs its four XORs.
        self.assertEqual(code.count(planner._CALLS["N.bxor("]), 4)

    @TOOLS
    def test_unaligned_words_and_a_numeric_use_of_the_same_mask(self):
        module = Builder()
        a, b = 0x12345678, 0x4321
        # Read six bytes at every alignment. The last case uses the mask itself.
        left = get(0) + access(0x28, 0) + i32(a) + b"\x73"
        right = get(0) + access(0x2f, 0, 4) + i32(b) + b"\x73"
        mask = left + right + b"\x72"
        roots = [module.add(ROOT, I64, [], mask + op + b"\xad")
                 for op in (b"\x45", i32(0) + b"\x47", b"")]
        requests = []
        for root in roots:
            for offset in range(4):
                for diff in [0] + [1 << bit for bit in range(48)]:
                    value = ((b << 32) | a) ^ diff
                    data = struct.pack("<II", root + 1, REQUEST + 8 + offset)
                    requests.append((0, (data + bytes(offset) + value.to_bytes(6, "little")).ljust(32, b"\0")))
        _, pages = compare_pages(finish(module), requests)
        self.assertEqual(pages["CivvisPlanner0000.lua"].count("N.diff("), 2)

    def test_a_conditional_high_load_stays_conditional(self):
        high = "N.bor(N.bxor(M.load32(m,v0),123),N.bxor(v1,456))"
        self.assertEqual(zero_pair("s0", high), f"(s0==0 and {high}==0)")

    @TOOLS
    def test_a_first_mismatch_cannot_hide_an_invalid_second_read(self):
        module = Builder()
        left = get(1) + const(I64, 0x123456789ABCDEF0) + b"\x85"
        right = get(0) + access(0x29, 2) + const(I64, 0x2468ACE013579BDF) + b"\x85"
        wide = left + right + b"\x84\x50\xad"
        first = get(1) + b"\xa7" + i32(123) + b"\x73"
        second = get(0) + access(0x28, 0, 4) + i32(456) + b"\x73"
        narrow = first + second + b"\x72\x45\xad"
        end = PAGES[0] * 65536
        roots = [module.add(ROOT, I64, [], code) for code in (wide, narrow)]
        requests = [(0, struct.pack("<IIQ", root + 1, end - 4, 0) + bytes(16)) for root in roots]
        answers, _ = compare_pages(finish(module), requests)
        self.assertEqual(answers, ["trap", "trap"])

    @TOOLS
    def test_all_constant_signed_shifts_byte_bitmasks_and_bounded_i64_divisions_lower_without_calls(self):
        module = Builder()
        x, y = get(0), get(1)
        xb = x + i32(255) + b"\x71"
        yb = y + b"\xa7" + i32(255) + b"\x71"
        roots = [module.add(ROOT, I64, [], code) for code in (
            x + i32(0) + b"\x75\xad",                         # i32.shr_s by 0
            x + i32(2) + b"\x75\xad",                         # i32.shr_s by 2
            x + i32(8) + b"\x75\xad",                         # i32.shr_s by 8
            x + i32(16) + b"\x74" + i32(16) + b"\x75\xad",    # (x << 16) >>_s 16 (zeros >= 16)
            x + i32(24) + b"\x74" + i32(24) + b"\x75\xad",    # (x << 24) >>_s 24 (zeros >= 24)
            y + const(I64, 12) + b"\x87",                     # i64.shr_s by 12
            y + const(I64, 44) + b"\x87",                     # i64.shr_s by 44
            xb + (y + b"\xa7") + b"\x71\xad",                 # byte AND word -> O[...]
            (y + b"\xa7") + xb + b"\x72\xad",                 # word OR byte -> (... - O[...])
            xb + yb + b"\x73\xad",                            # byte XOR byte -> (... - 2*O[...])
            (x + b"\xad") + const(I64, 10) + b"\x80",         # i64.div_u with hi == 0
            (x + b"\xad") + const(I64, 10) + b"\x82",         # i64.rem_u with hi == 0
        )]
        requests = questions(roots, 814, 64)
        for root in roots:
            for a in SPECIAL:
                for b in (0, 1, 255, 256, 0x80000000, 0xFFFFFFFF0000007F, 2**64 - 1):
                    requests.append((0, struct.pack("<IIQ", root + 1, a, b) + bytes(16)))
        _, pages = compare_pages(finish(module), requests)
        code = pages["CivvisPlanner0000.lua"]
        self.assertNotIn(planner._CALLS["N.shr_s("], code)
        self.assertNotIn(planner._CALLS["N.band("], code)
        self.assertNotIn(planner._CALLS["N.bor("], code)
        self.assertNotIn(planner._CALLS["N.bxor("], code)
        self.assertNotIn("N.div_u64(", code)
        self.assertNotIn("N.rem_u64(", code)


if __name__ == "__main__":
    unittest.main()
