"""A loop charges its rounds itself, and pauses exactly where M.step would."""
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.emit import Block, charge  # noqa: E402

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
            local left = 8
            for i=1,rounds do
                b.at = b.at+1
                left = left-1
                if left==0 then left=8 M.step(b,WORK) end
            end
        end
        assert(a.fuel==b.fuel and a.at==b.at and #a.pauses==#b.pauses)
        for i,at in ipairs(b.pauses) do assert(a.pauses[i]==at) end
        assert(rounds<8 or #b.pauses>0)
    end
end
-- Without a scheduler there is nothing to pause for.
local m = {fuel=1}
loop(m,20)
assert(m.fuel==1024-WORK or m.fuel==1024)
"""


class Rounds(unittest.TestCase):
    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_the_same_pauses_as_the_function_it_stands_for(self):
        for count in (1, 8, 13, 100, 512, 4000):
            with self.subTest(count=count):
                loop = ("function loop(m,rounds)\nlocal n=8\nfor i=1,rounds do\nm.at=(m.at or 0)+1\n"
                        + charge(Block(count=count, loop=True)) + "end\nend\n")
                work = f"WORK={8 * max(8, min(512, count))}\n"
                program = HEAD + RUNTIME.read_text(encoding="utf-8") + loop + work + CHECK
                subprocess.run([LUA, "-"], input=program, text=True, check=True)


if __name__ == "__main__":
    unittest.main()
