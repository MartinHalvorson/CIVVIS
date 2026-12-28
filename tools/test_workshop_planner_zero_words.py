"""The words a zero test may read without calculating an OR."""
from pathlib import Path
import struct
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from civ6_control.planner.lower import zero_pair, zero_word  # noqa: E402
from test_workshop_planner import Builder, I64, ROOT, TOOLS, compare, finish, get, questions  # noqa: E402


class ZeroWords(unittest.TestCase):
    def test_only_registers_and_literals_can_skip_the_second_zero_test(self):
        self.assertEqual(zero_pair("N.bor(v0,t1)", "N.bor(w0,s1)"), "v0+t1+w0+s1==0")
        self.assertEqual(zero_pair("v0", "w0"), "v0+w0==0")
        self.assertEqual(zero_word("N.bor(v0,s1)"), "v0+s1")
        # A second load or call must still be conditional.
        for high in ("M.load32(m,v1)", "m[v0/4]", "N.bor(w0,t1)+1", "N.bor(w0,m[v2])"):
            self.assertEqual(zero_pair("v1", high), f"(v1==0 and {high}==0)")

    @TOOLS
    def test_zero_or_and_not_zero_in_both_widths(self):
        module = Builder()
        x, y = get(0), get(1)
        lo = x + y + b"\xa7\x72"  # i32.wrap_i64, i32.or
        wide = x + b"\xac" + y + b"\x84"  # i64.extend_i32_s, i64.or
        branch = lo + b"\x04\x7f\x41\x01\x05\x41\x00\x0b"  # if the OR is nonzero
        zero = b"\x42\x00"  # i64.const 0
        tests = [lo + b"\x45", y + b"\x50", wide + b"\x50", branch,
                 wide + zero + b"\x52", zero + wide + b"\x51",
                 lo + b"\x41\x00\x47", x + b"\x41\x00\x46",
                 wide + y + b"\x51", y + wide + b"\x52"]
        roots = [module.add(ROOT, I64, [], code + extra + b"\xad")
                 for code in tests for extra in (b"", b"\x45")]
        # The same OR used as a number still needs the actual bit pattern.
        roots.append(module.add(ROOT, I64, [], wide))
        binary = finish(module)
        code = "".join(planner._pages(planner.Module.read(binary)))
        self.assertRegex(code, r"\b\w+\+\w+\+\w+\+\w+==0")
        self.assertRegex(code, r"\b\w+\+\w+\+\w+\+\w+~=0")
        self.assertRegex(code, r"if \w+\+\w+~=0 then")
        # Only the numerical result and the comparisons to a nonzero
        # operand use the original pair of OR calls.
        self.assertEqual(code.count(planner._CALLS["N.bor("]), 10)
        requests = questions(roots, 1706, 64)
        for root in roots:
            for a in (0, 1, (1 << 31) - 1, 1 << 31, (1 << 32) - 1):
                for b in (0, 1, (1 << 32) - 1, 1 << 32, 1 << 63, (1 << 64) - 1):
                    requests.append((0, struct.pack("<IIQ", root + 1, a, b) + bytes(16)))
        compare(binary, requests)


if __name__ == "__main__":
    unittest.main()
