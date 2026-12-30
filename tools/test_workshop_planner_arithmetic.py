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

LUAC = shutil.which("luac5.1")


class Arithmetic(unittest.TestCase):
    def test_integer_limits_only_at_whole_operands(self):
        for before, after in [
            ("x=4294967295\n", "x=2^32-1\n"),
            ("return 4294967294", "return 2^32-2"),
            ("if x~=2147483647 then", "if x~=2^31-1 then"),
            ("if x<9007199254740992 then", "if x<2^53 then"),
            ("return f(4294967295,4294967293)", "return f(2^32-1,2^32-3)"),
            ("x=t and 4294967295 or 0", "x=t and 2^32-1 or 0"),
            ("x=m[4294967295-1]", "x=m[2^32-1-1]"),
        ]:
            self.assertEqual(planner._compact(before), after)
        for code in [
            "x=42949672950", "x=14294967295", "x=0.4294967295", "x=4294967295.0",
            "x=-4294967295", "x=t-4294967295", "x=t/4294967295", "x=4294967295^t",
            "x=4294967295%t", "x=4294967295*t", "x=4294967295/t",
            "x=4294967295e-1", 'M.init(0,"x=4294967295")', "z='x=4294967295'",
        ]:
            self.assertEqual(planner._compact(code), code)

    @unittest.skipUnless(LUAC, "luac5.1 required")
    def test_integer_limits_fold_to_the_same_bytecode(self):
        original = """local x,m=...
if x~=4294967295 then
x=m[2147483647-x]
end
return x<9007199254740992 and 4294967294 or 4294967295
"""
        compact = planner._compact(original)
        self.assertIn("x~=2^32-1", compact)
        self.assertLess(len(compact), len(original))

        def bytecode(code):
            return subprocess.check_output([LUAC, "-s", "-o", "-", "-"], input=code.encode())

        self.assertEqual(bytecode(original), bytecode(compact))

    def test_call_operands_keep_their_precedence_and_result_count(self):
        same = "f(m,(g()),(...),(x+y)*z,x/(y+z),(x^y)^z,(x+y)%z)"
        self.assertEqual(planner._shorten(same), same)
        self.assertEqual(planner._shorten("f(m,(x+12),(m[y+5]*2),(x-y))"),
                         "f(m,x+12,m[y+5]*2,x-y)")

    def test_only_complete_memory_indexes_with_a_word_offset(self):
        same = "m[(x+32)/4],m[(v80+3)/4],m[(v80+8)/4+1],r[(v80+8)/4],m[(v80+8)%4]"
        self.assertEqual(planner._shorten(same), same)
        self.assertEqual(planner._shorten("m[(v80+24)/4]=m[(s92+65536)/4]"),
                         "m[v80/4+6]=m[s92/4+16384]")
        self.assertEqual(planner._shorten("m[(r[1]+24)/4]=m[(r[127]+7)/4]"),
                         "m[r[1]/4+6]=m[(r[127]+7)/4]")

    @unittest.skipUnless(bench.LUA, "needs lua5.1")
    def test_word_indexes_do_not_wrap_at_the_end_of_the_address_space(self):
        body = "return m[(v80+4)/4],m[(v80+4294967292)/4]"
        shortened = planner._shorten(body)
        self.assertLess(len(shortened), len(body))
        source = f"""
local m=setmetatable({{}},{{__index=function(_,i) return i end}})
local function a(v80) {body} end
local function b(v80) {shortened} end
for _,x in ipairs({{0,1,2,3,4,65532,16777216,4294967292,4294967295}}) do
  local p,q=a(x)
  local r,s=b(x)
  assert(p==r and q==s)
end
"""
        subprocess.run([bench.LUA, "-"], input=source, text=True, check=True, timeout=10)

    def test_only_entire_integer_tokens(self):
        same = ("a2147483648,42949672960,12147483648,2147483648.0,0.4294967296,"
                "4294967296^y,2147483648 ^ y,65536^2,65536.5,0.16777216,a65536,167772160")
        self.assertEqual(planner._shorten(same), same)
        self.assertEqual(planner._shorten("x=(y+2147483648)%4294967296"), "x=(y+2^31)%2^32")
        self.assertEqual(planner._shorten("x=(y%16777216)/65536"), "x=(y%2^24)/2^16")

    def test_an_or_with_a_zero_is_answered_without_a_call(self):
        code = "local v0,v1=...\nreturn N.bor(v0,v1)+1"
        inline = planner._EITHER_ZERO.sub("", code)
        self.assertEqual(inline, "local v0,v1=...\nreturn +1")
        shortened = planner._shorten(code)
        self.assertIn("(o==0 and v or v==0 and o or B(v,o))+1", shortened)
        # Loads and constants are read once, so these stay as they are.
        for same in ("N.bor(m[v0],v1)", "N.bor(v0,8)", "N.bor(N.bxor(v0,v1),v2)", "N.band(v0,v1)"):
            self.assertNotIn("==0", planner._shorten(same))

    @unittest.skipUnless(bench.LUA, "lua5.1 is not installed")
    def test_an_or_with_a_zero_gives_the_other_operand(self):
        shortened = planner._shorten("local v0,v1=...\nreturn N.bor(v0,v1)+1")
        source = f"""
local calls=0
local function B(x,y) calls=calls+1 assert(x~=0 and y~=0) return -5 end
local f=function(...) {shortened} end
for _,x in ipairs({{0,1,2^31,2^32-1}}) do
  assert(f(x,0)==x+1 and f(0,x)==x+1)
end
assert(calls==0 and f(3,4)==-4 and calls==1)
"""
        subprocess.run([bench.LUA, "-"], input=source, text=True, check=True, timeout=10)

    def test_only_arithmetic_with_unchanged_grouping(self):
        pairs = [
            ("x=(a+(b*4))%2^32", "x=(a+b*4)%2^32"),
            ("x=(a-b)+c", "x=a-b+c"),
            ("m[(x*2)/4]=s-(t%2^16)+z", "m[x*2/4]=s-t%2^16+z"),
            ("x=f((a+b)-c,m[q]-(z/8))", "x=f(a+b-c,m[q]-z/8)"),
            ("if (q%2^16)~=0 then", "if q%2^16~=0 then"),
        ]
        for source, short in pairs:
            self.assertEqual(planner._compact(source), short)
        for keep in [
            "x=(a+b)*c", "x=(x-z)/4", "x=(a-b)%2^32", "x=(a*b)^2",
            "x=a-(b+c)+d", "x=a/(b*c)+d", "x=a+(b*c)^2", "x=a-(b*c)/d",
            "x=-(a*b)+c", "x=a+(-b*c)+d", "x=f(x+y)+z", "a,b=(f())",
            'x="m[(a*2)/4]"', "-- x=(a-b)+c",
        ]:
            self.assertEqual(planner._compact(keep), keep)

    @unittest.skipUnless(LUAC, "needs luac5.1")
    def test_compacted_arithmetic_emits_the_same_instructions(self):
        body = """local x,y,z,m=...
x=(x+(z*4))%2^32
m[(y*16)/4]=(x-y)-z
if (x%2^16)~=0 then
x=(m[y]+x)-z
elseif (y-z)>=x then
x=m[x]-(y*7)+z
end
return x/(y*z),x-(y-z),x+(y*z)^2
"""
        def bytecode(text):
            return subprocess.check_output([LUAC, "-s", "-o", "-", "-"], input=text.encode())

        short = planner._compact(body)
        self.assertLess(len(short), len(body))
        self.assertEqual(bytecode(short), bytecode(body))

    @unittest.skipUnless(bench.LUA, "needs lua5.1")
    def test_spaces_between_tokens_survive_compaction(self):
        body = ("if (x==0 or y[1]) and x~=y[2] then\nreturn (x-1)*2\nend\n"
                "if x~=0 then return end\nreturn \n")
        short = planner._compact(body)
        self.assertEqual(short, "if(x==0 or y[1])and x~=y[2]then\nreturn(x-1)*2\nend\n"
                                "if x~=0 then return end\nreturn\n")
        for text in ('x="if (x) then"', "x='v1[2] then'", "x=[[a (b) c]]", "-- (x) then"):
            self.assertEqual(planner._compact(text), text)
        # Same source name and line breaks, so compare the entire function.
        source = f"""
local function compiled(body)
  return string.dump(assert(loadstring('return function(x,y) '..body..' end', 'test'))())
end
assert(compiled([=[{body}]=])==compiled([=[{short}]=]))
"""
        subprocess.run([bench.LUA, "-"], input=source, text=True, check=True, timeout=10)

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

    @unittest.skipUnless(LUAC, "needs luac5.1")
    def test_same_bytecode_for_carries_and_signed_comparisons(self):
        def bytecode(text):
            return subprocess.check_output([LUAC, "-s", "-o", "-", "-"], input=text.encode())

        source = """local x,y,m,f=...
x=((x+y)%4294967296)
x=(x%16777216)/65536
y=(x<2147483648 and x or x-4294967296)
m[x+4]=(y/4294967296)
f(m,(x+12),(m[y+5]*2),(x-y))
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
