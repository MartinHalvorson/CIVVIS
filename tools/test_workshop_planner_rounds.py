"""A loop charges its rounds itself, and pauses exactly where M.step would."""
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.emit import LEFT, SHARE, Block, Flow, charge, eights  # noqa: E402

LUA = shutil.which("lua5.1")
RUNTIME = Path(__file__).resolve().parent / "civ6_control/planner/Runtime.lua"
HEAD = "M,F,N,image,exports,signatures,targets={},{},{},{},{},{},{}\n"
CHECK = """
local function seat(fuel)
    local m = {fuel=fuel, pauses={}, at=0}
    m.yield = function() m.pauses[#m.pauses+1] = m.at end
    return m
end
for _,fuel in ipairs{1,63,64,65,1000,1024} do
    for rounds=0,40 do
        local a, b = seat(fuel), seat(fuel)
        -- Calls one after another share what is left of the budget.
        for call=1,60 do
            loop(a,rounds)
            local left = SHARE
            for i=1,rounds do
                b.at = b.at+1
                left = left-STEPS
                if left<=0 then M.step(b,SHARE-left) left=SHARE end
            end
        end
        assert(a.fuel==b.fuel and a.at==b.at and #a.pauses==#b.pauses)
        for i,at in ipairs(b.pauses) do assert(a.pauses[i]==at) end
        assert(rounds*STEPS<SHARE or #b.pauses>0)
    end
end
-- Without a scheduler there is nothing to pause for.
local m = {fuel=1}
loop(m,SHARE/8)
assert(m.fuel>1 and m.fuel<=1024)
"""


class Rounds(unittest.TestCase):
    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_the_same_pauses_as_the_function_it_stands_for(self):
        for count in (1, 8, 13, 100, 512, 4000):
            with self.subTest(count=count):
                loop = ("function loop(m,rounds)\nlocal n=SHARE\nfor i=1,rounds do\nm.at=(m.at or 0)+1\n"
                        + charge(Block(count=count, loop=True)) + "end\nend\n")
                work = f"SHARE,STEPS={SHARE},{max(8, min(512, count))}\n"
                program = HEAD + RUNTIME.read_text(encoding="utf-8") + loop + work + CHECK
                subprocess.run([LUA, "-"], input=program, text=True, check=True)


LEAVES = """
-- Left in round `rounds`, by a break that also says where to go (`p`) or by
-- a return, or never entered again after its last whole eight.
for _,fuel in ipairs{1,63,64,65,1000,1024} do
    for rounds=1,40 do
        for _,way in ipairs{"leave","answer"} do
            local a, b = seat(fuel), seat(fuel)
            for call=1,60 do
                local before = a.at
                assert(_G[way](a,rounds)==rounds and a.at==before+rounds)
                for i=1,rounds do
                    b.at = b.at+1
                    if i%8==0 and i<rounds then M.step(b,WORK) end
                end
            end
            assert(a.fuel==b.fuel and #a.pauses==#b.pauses)
            for i,at in ipairs(b.pauses) do assert(a.pauses[i]==at) end
        end
    end
end
"""


class Eights(unittest.TestCase):
    """A loop without another inside takes its rounds in eights."""

    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_every_round_runs_once_and_every_eighth_may_pause(self):
        step = "m.at=m.at+1\nk=k+1\n"
        for count in (1, 8, 13, 100, 512, 4000):
            with self.subTest(count=count):
                head = Block(count=count, loop=True)
                program = HEAD + RUNTIME.read_text(encoding="utf-8")
                for name, out, end in (
                    ("leave", "if k==rounds then\np=3\n" + LEFT + "end\n", "assert(p==3)\nreturn k\n"),
                    ("answer", "if k==rounds then\nreturn k\nend\n", ""),
                ):
                    program += (f"function {name}(m,rounds)\nlocal no\nlocal k,p=0,0\n"
                                + eights(head, step + out) + end + "end\n")
                program += f"WORK={8 * max(8, min(512, count))}\n" + CHECK[:CHECK.index("for _,fuel")] + LEAVES
                subprocess.run([LUA, "-"], input=program, text=True, check=True)

    def test_only_an_innermost_loop_does(self):
        # outer: while a do  inner: while b do end  end
        end = Block(["return "], count=1)
        inner = Block(["s1=s1-1"], count=3, loop=True, condition="s1>0")
        outer = Block(["s1=9"], count=3, loop=True, condition="s0>0")
        after = Block(["s0=s0-1"], count=1)
        first = Block(["s0=5"], targets=[outer], count=1)
        outer.targets, inner.targets, after.targets = [inner, end], [inner, after], [outer]
        for i, b in enumerate((first, outer, inner, after, end)):
            b.index = i
        text = Flow(0, [first, outer, inner, after, end]).text
        self.assertEqual((text.count("for ni=1,8 do"), text.count("n=n-8 if n<=0 ")), (1, 1))
        self.assertLess(text.index("n=n-8 if n<=0 "), text.index("for ni=1,8 do"))
        self.assertNotIn(LEFT, text)
        # It tells of whole eights, and leaves the rest to the loop around it.
        # The game would get far fewer chances to draw without those.
        self.assertIn("no=m.fuel-64 if no>0 ", text)
        self.assertIn(f"if no then n=n-{4*8} break end\n", text)
        inner.count = 300
        text = Flow(0, [first, outer, inner, after, end]).text
        self.assertIn("no=m.fuel-2400 if no>0 ", text)
        self.assertIn(f"if no then n=n-{4*300} break end\n", text)
        self.assertIn("n=n-8 if n<=0 ", text)
        # Nobody asks for the rest of a loop that stands alone.
        self.assertIn("if no then break end\n", eights(inner, "a=1\n" + LEFT))

    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_loops_behind_the_way_out_stay_within_the_locals(self):
        # 150 registers, seven more names and every loop in the next one's way out.
        head = Block(count=9, loop=True)
        text = "s1=s1+1\n"
        for _ in range(40):
            text = eights(head, f"s0=s0+1\nif s0%3==0 then\n{text}{LEFT}end\n")
        self.assertIn("for ni=", text)
        self.assertIn("n=n-9 ", text)
        names = ",".join(f"s{i}" for i in range(150))
        program = f"local function f(m)\nlocal {names}\nlocal x,y,z,n,p,no\ns0,s1,n=0,0,8\n{text}return s0,s1\nend\n"
        program += "local s0,s1=f({fuel=1e9})\nassert(s0==120 and s1==1, s0)\n"
        subprocess.run([LUA, "-"], input=program, text=True, check=True)


if __name__ == "__main__":
    unittest.main()
