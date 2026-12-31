"""Floating-point fields read by the Steam planner, compared with WebAssembly."""
import math
from pathlib import Path
import struct
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from test_workshop_planner import (  # noqa: E402
    ANSWER, F64, I32, LUA, PAGES, REQUEST, TOOLS, Builder, access, compare_pages, const, get, i32, put, tee,
)


def fields(address: int) -> bytes:
    """Negate two doubles, substituting a marker for any NaN payload."""
    module = Builder()
    code = i32(address) + put(1)
    for offset in (0, 8):
        # f64.ne with itself distinguishes NaN. Negation exposes both zero signs.
        code += (i32(ANSWER) + get(1) + access(0x2B, 3, offset) + tee(2) + get(2)
                 + b"\x62\x04\x7c" + const(F64, 42.75) + b"\x05" + get(2) + b"\x9a\x0b"
                 + access(0x39, 3, offset))
    return module.finish(module.add((I32,), I32, [I32, F64], code + i32(ANSWER)))


class DoubleFields(unittest.TestCase):
    def test_never_repeat_a_call_or_an_address_calculation(self):
        for args in ("M.load64(m,v0)", "m[q1],F[1](m)", "m[q1],m[q2]", "m[q1],m[q1+v0]", "v0,v1"):
            with self.subTest(args=args):
                self.assertNotIn("hL[", planner._shorten(f"return N.f64({args})"))

    @TOOLS
    def test_low_word_sign_and_exceptional_values_across_seats(self):
        # The second value has exactly the same high word as a table entry.
        # It differs from that entry by the smallest possible increment.
        requests = [(i % 2, struct.pack("<dd", i, math.nextafter(i, math.inf))) for i in range(257)]
        requests.extend([
            (0, struct.pack("<dd", -0.0, 0.0)),
            (1, struct.pack("<dd", -12.5, 257.0)),
            (0, struct.pack("<dd", math.inf, -math.inf)),
            (1, struct.pack("<QQ", 0x7FF8000000000000, 0xFFF0000000000001)),
            (0, struct.pack("<QQ", 0x8000000000000001, 0x7FEFFFFFFFFFFFFF)),
        ])
        answers, pages = compare_pages(fields(REQUEST), requests)
        self.assertNotIn("trap", answers)
        self.assertIn("hL[(m[", pages["CivvisPlanner0000.lua"])
        self.assertIn("/8192]", pages["CivvisPlanner0000.lua"])

    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_common_fields_still_hit_the_table(self):
        # A missing entry would quietly take the slower decoder and give the same answer.
        program = """
            N,P,W,O = {},{},{},{}
            dofile("Numbers.lua")
            local function check(x)
                local l,h = N.bits64(x)
                assert(l == 0 and N.by_high[h / 8192] == x)
                assert(N.by_high[(h + 1) / 8192] == nil)
            end
            for x = 0,256 do check(x) end
            assert(N.by_high[2146435072 / 8192] == nil and N.f64(0, 2146435072) == math.huge)
            assert(N.by_high[4293918720 / 8192] == nil and N.f64(0, 4293918720) == -math.huge)
            assert(N.by_high[2147483648 / 8192] == nil)
        """
        subprocess.run([LUA, "-"], cwd=planner.HERE, input=program, text=True, check=True, timeout=10)

    @TOOLS
    def test_fractional_keys_do_not_round_to_a_cached_word(self):
        requests = []
        for x in (*range(257), math.inf, -math.inf):
            # Keep the low half zero and change just the high word by one.
            _, high = struct.unpack("<II", struct.pack("<d", x))
            requests.append((0, struct.pack("<IIII", 0, high + 1, 0, (high - 1) & 0xFFFFFFFF)))
        answers, _ = compare_pages(fields(REQUEST), requests)
        self.assertNotIn("trap", answers)

    @TOOLS
    def test_zero_low_word_does_not_mask_a_missing_high_word(self):
        end = PAGES[0] * 65536
        for address in (end - 16, end - 12, end - 8):
            with self.subTest(address=address):
                answers, _ = compare_pages(fields(address), [(0, b"\0")])
                self.assertEqual(answers, ["0000000000000080" * 2 if address == end - 16 else "trap"])


if __name__ == "__main__":
    unittest.main()
