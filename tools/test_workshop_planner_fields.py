"""A test of a part of a word says the same when the part is not cut out first."""
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.emit import Block  # noqa: E402
from civ6_control.planner.fields import FIELDS, ask, test_fields as change  # noqa: E402

LUA = shutil.which("lua5.1")
SIGNS = ("==", "~=", "<", ">", "<=", ">=")


class Fields(unittest.TestCase):
    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_every_question_has_the_same_answer(self):
        # Words with every mix of parts that are nought, one, small or full.
        program = """local words = {}
for _,a in ipairs{0,1,2,11,127,255} do for _,b in ipairs{0,1,3,128,255} do
for _,c in ipairs{0,1,11,254,255} do for _,d in ipairs{0,1,12,255} do
words[#words+1] = a+b*256+c*65536+d*16777216 end end end end
for _,y in ipairs(words) do for _,z in ipairs{1,256,65536,16777216} do
for _,s in ipairs{0,1,2,11,255,256,65535,65536,4294967295} do
"""
        asked = 0
        for field in FIELDS:
            for sign in SIGNS:
                for than in ("0", "1", "2", "11", "255", "65535", "s"):
                    if new := ask(field, sign, than):
                        asked += 1
                        program += f"assert(({field}{sign}{than})==({new}),'{field}{sign}{than}')\n"
        subprocess.run([LUA, "-"], input=program + "end end end\n", text=True, check=True)
        self.assertGreater(asked, 150)

    def graph(self, condition="v1~=0", yes=(), no=(), line="v1=(y-y%65536)/65536"):
        last = Block(["return v2"])
        a, b = Block(list(yes), targets=[last]), Block(list(no), targets=[last])
        top = Block(["y=m[v0/4]", line], condition=condition, targets=[a, b])
        change([top, a, b, last])
        return top, a, b

    def test_a_field_nobody_reads_is_not_cut_out(self):
        top, a, b = self.graph(yes=["v1=7", "v2=v1"])
        self.assertEqual((top.lines, top.condition), (["y=m[v0/4]"], "y>=65536"))
        self.assertEqual((a.lines, b.lines), (["v1=7", "v2=v1"], []))
        for condition, new in (("v1>=v5", "y>=v5*65536"), ("v5>v1", "y<v5*65536"), ("11<=v1", "y>=720896"),
                               ("v5>=v1", "y<(v5+1)*65536")):
            self.assertEqual(self.graph(condition)[0].condition, new)

    def test_a_field_one_way_out_reads_is_cut_out_there(self):
        top, a, b = self.graph(no=["v2=v1+1"])
        self.assertEqual((top.lines, top.condition), (["y=m[v0/4]"], "y>=65536"))
        self.assertEqual((a.lines, b.lines), ([], ["v1=(y-y%65536)/65536", "v2=v1+1"]))

    def test_other_tests_stay(self):
        for wanted in (
            {"yes": ["v2=v1"], "no": ["v2=v1+1"]},          # both ways read it
            {"condition": "v1==v5"},                        # nothing to win
            {"condition": "v1==v1"},
            {"condition": "v1+v5<9"},
            {"condition": "v1~=3", "yes": ["v2=v1"]},
            {"line": "v1=y%65536"},
            {"line": "v1=z==0 and y%65536 or (y-y%65536)/65536"},
        ):
            with self.subTest(**wanted):
                top, _, _ = self.graph(**wanted)
                self.assertEqual(top.lines[1], wanted.get("line", "v1=(y-y%65536)/65536"))
                self.assertEqual(top.condition, wanted.get("condition", "v1~=0"))


if __name__ == "__main__":
    unittest.main()
