"""The short arithmetic form must compile to the same Lua instructions."""
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
from civ6_control.planner.lower import negate  # noqa: E402
import test_workshop_planner as bench  # noqa: E402


class Arithmetic(unittest.TestCase):
    def test_only_entire_integer_tokens(self):
        same = ("a2147483648,42949672960,12147483648,2147483648.0,0.4294967296,"
                "4294967296^y,2147483648 ^ y,65536^2,65536.5,0.16777216,a65536,167772160")
        self.assertEqual(planner._shorten(same), same)
        self.assertEqual(planner._shorten("x=(y+2147483648)%4294967296"), "x=(y+2^31)%2^32")
        self.assertEqual(planner._shorten("x=(y%16777216)/65536"), "x=(y%2^24)/2^16")

    def test_negate_a_word_comparison_without_inverting_a_float_or_nested_test(self):
        self.assertEqual(negate("m[q0+14]~=1"), "m[q0+14]==1")
        self.assertEqual(negate("m[(v1+4)/4]==m[q2]"), "m[(v1+4)/4]~=m[q2]")
        for expression in ("(m[q1]<v0)", "m[q1]==v0 or v1==0", "m[q1]<(v1>0 and 1 or 0)"):
            self.assertEqual(negate(expression), f"not({expression})")

    def test_grouping_and_multiple_results(self):
        same = 'x=(a+b)*(c+d)\nx=(a+b)%f(m)\nx,y=(f(m))\nreturn (f(m))\nx=(")")\n'
        self.assertEqual(planner._shorten(same), same)
        self.assertEqual(planner._shorten("m[x+4]=((a+b)*(c+d))\nx=(f(m))\n"),
                         "m[x+4]=(a+b)*(c+d)\nx=f(m)\n")

    @unittest.skipUnless(shutil.which("luac5.1"), "needs luac5.1")
    def test_same_bytecode_for_carries_and_signed_comparisons(self):
        def bytecode(text):
            return subprocess.check_output(["luac5.1", "-s", "-o", "-", "-"], input=text.encode())

        source = """local x,y,m,f=...
x=((x+y)%4294967296)
x=(x%16777216)/65536
y=(x<2147483648 and x or x-4294967296)
m[x+4]=(y/4294967296)
x=(f(m))
return (x+2147483648)%4294967296,y
"""
        short = planner._shorten(source)
        self.assertLess(len(short), len(source))
        self.assertEqual(bytecode(short), bytecode(source))

    @bench.TOOLS
    def test_heap_is_not_compacted_as_arithmetic(self):
        data = b"\nx=(2147483648)\ny=(4294967296)\n"
        module = bench.Builder(data)
        pages = planner.render(bench.finish(module))
        self.assertIn(planner._literal(data), "".join(pages.values()))


if __name__ == "__main__":
    unittest.main()
