"""Check the generated Single Player planner's word operations against WebAssembly."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from test_workshop_planner import (  # noqa: E402
    Builder, DATA, I32, I64, PAGES, ROOT, SPECIAL, TOOLS, access, compare_pages, const, finish, get, i32,
    put, questions, tee,
)


class WordOperations(unittest.TestCase):
    @TOOLS
    def test_loop_reads_both_halves_and_all_four_bytes(self):
        module = Builder(bytes(range(256)) * 16)
        requests = []
        # Sum nine adjacent values with and without sign extension. Some
        # loops have a nonzero address offset, some a wide result.
        for op, stride, hint, offset in (
            (0x2c, 1, 0, 0), (0x2d, 1, 0, 5), (0x2e, 2, 1, 0), (0x2f, 2, 1, 2),
            (0x30, 1, 0, 1), (0x33, 2, 1, 0), (0x33, 2, 0, 1),
        ):
            load = get(0) + access(op, hint, offset) + (b"\xad" if op < 0x30 else b"")
            code = (i32(9) + put(4) + b"\x03\x40" + get(1) + load + b"\x7c" + put(1)
                    + get(0) + i32(stride) + b"\x6a" + put(0)
                    + get(4) + i32(1) + b"\x6b" + tee(4) + b"\x0d\x00\x0b" + get(1))
            root = module.add(ROOT, I64, [I32], code)
            for start in range(0, 256, 1 << hint):
                requests.append((start % 2, struct.pack("<II", root + 1, DATA + start) + bytes(24)))
        _, pages = compare_pages(finish(module), requests)
        body = pages["CivvisPlanner0000.lua"]
        self.assertIn("if z==0 then", body)
        self.assertIn("M.load16(", body)   # An unaligned half can cross a word.

    @TOOLS
    def test_short_read_can_replace_its_pointer_or_keep_an_older_copy(self):
        data = struct.pack("<8H", 0, 0xffff, 0x8000, 0x7fff, 1, 0, 0xff00, 0xff)
        module = Builder(data)
        requests = []
        for op, hint in ((0x2d, 0), (0x2f, 1)):
            load = get(0) + access(op, hint)
            for code in (load + tee(0) + get(0) + b"\x6a", get(0) + load + tee(0) + b"\x6b"):
                root = module.add(ROOT, I64, [], code + b"\xad")
                for i in range(0, len(data), 1 << hint):
                    requests.append((0, struct.pack("<II", root + 1, DATA + i) + bytes(24)))
        answers, pages = compare_pages(finish(module), requests)
        self.assertNotIn("trap", answers)
        body = pages["CivvisPlanner0000.lua"]
        self.assertIn("if z~=0 then z=W[z]", body)
        self.assertRegex(body, r"if z==0 then (\w+)=m\[\1/4\]")

    @TOOLS
    def test_single_bit_masks_wrap_at_64_and_preserve_both_words(self):
        module = Builder()
        mask = const(I64, 1) + get(0) + b"\xad\x86"
        cases = [mask, mask + get(1) + b"\x84", get(1) + mask + b"\x83\x50\xad",
                 mask + mask + b"\x7c", const(I64, 1) + get(1) + b"\x86"]
        roots = [module.add(ROOT, I64, [], code) for code in cases]
        requests = questions(roots, 708, 64)
        for root in roots:
            for bit in range(64):
                for count in (bit, 64 + bit, 0xffffffc0 + bit):
                    requests.append((0, struct.pack("<IIQ", root + 1, count, (1 << bit) | count) + bytes(16)))
        _, pages = compare_pages(finish(module), requests)
        self.assertNotIn(planner._CALLS["N.shl64("], "".join(pages.values()))

    @TOOLS
    def test_sign_of_a_signed_word_and_a_different_second_operand(self):
        module = Builder()
        positive = get(0) + i32(0) + b"\x4a"
        negative = get(0) + i32(0) + b"\x48"
        other = get(1) + b"\xa7" + i32(0) + b"\x48"
        sign = positive + negative + b"\x6b"
        cases = [sign, sign + i32(255) + b"\x71", positive + other + b"\x6b"]
        roots = [module.add(ROOT, I64, [], code + b"\xad") for code in cases]
        requests = [(0, struct.pack("<IIQ", root + 1, x, y) + bytes(16))
                    for root in roots for x in SPECIAL for y in SPECIAL]
        _, pages = compare_pages(finish(module), requests)
        self.assertEqual(pages["CivvisPlanner0000.lua"].count("and 1 or 0)-("), 1)

    @TOOLS
    def test_every_position_and_both_forms_of_the_test(self):
        module = Builder()
        # Shift by a variable count, then either keep the low bit of the
        # wrapped word or test that bit for zero on the whole i64.
        shift = get(1) + get(0) + b"\xad\x88"
        bit = shift + b"\xa7" + i32(1) + b"\x71"
        clear = shift + const(I64, 1) + b"\x83\x50"
        cases = [bit + b"\xad", clear + b"\xad",
                 bit + b"\x04\x7e" + get(1) + b"\x05" + const(I64, -1) + b"\x0b",
                 clear + get(0) + b"\x6a\xad"]
        roots = [module.add(ROOT, I64, [], code) for code in cases]
        requests = questions(roots, 709, 64)
        for root in roots:
            for n in range(64):
                for x in (1 << n, (1 << n) - 1, (2**64 - 1) ^ (1 << n)):
                    for count in (n, 0xffffffc0 + n):
                        requests.append((0, struct.pack("<IIQ", root + 1, count, x) + bytes(16)))
        _, pages = compare_pages(finish(module), requests)
        self.assertNotIn(planner._CALLS["N.shr_u64("], "".join(pages.values()))

    @TOOLS
    def test_other_masks_and_a_block_boundary_still_shift(self):
        shift = get(1) + get(0) + b"\xad\x88"
        cases = [shift + b"\xa7" + i32(3) + b"\x71\xad",
                 shift + const(I64, 2) + b"\x83\x50\xad",
                 shift + const(I64, 1) + b"\x83",
                 b"\x01" * 507 + shift + const(I64, 1) + b"\x83\x50\xac"]
        for i, code in enumerate(cases):
            with self.subTest(case=i):
                module = Builder()
                root = module.add(ROOT, I64, [], code)
                _, pages = compare_pages(finish(module), questions([root], 710, 96))
                self.assertIn(planner._CALLS["N.shr_u64("], "".join(pages.values()))

    @TOOLS
    def test_both_words_of_the_value_and_count_must_be_in_bounds(self):
        module = Builder()
        load = get(0) + access(0x29, 2)
        bit = load + get(1) + b"\x88\xa7" + i32(1) + b"\x71"
        clear = get(1) + load + b"\x88" + const(I64, 1) + b"\x83\x50"
        mask = const(I64, 1) + load + b"\x86"
        cases = [bit + b"\xad", bit + b"\x1a" + const(I64, 0), clear + b"\xad", mask]
        roots = [module.add(ROOT, I64, [], code) for code in cases]
        end = PAGES[0] * 65536
        requests = [(0, struct.pack("<IIQ", root + 1, address, x) + bytes(16))
                    for address in (end - 8, end - 4) for root in roots for x in (0, 31, 32, 2**64 - 1)]
        answers, _ = compare_pages(finish(module), requests)
        half = len(requests) // 2
        self.assertNotIn("trap", answers[:half])
        self.assertEqual(answers[half:], ["trap"] * half)


if __name__ == "__main__":
    unittest.main()
