"""The Workshop's wrapped distance matches the nearest of three axial images."""
from pathlib import Path
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
import test_workshop_planner as bench  # noqa: E402

CHECK = """
local function check(a,b,x,y,w)
    local r = b-y
    local function moves(q)
        return math.max(math.abs(q),math.abs(r),math.abs(q+r))
    end
    local d = a-x
    local expected = math.min(moves(d),moves(d-w),moves(d+w)) % 4294967296
    local got = X.planner_wdistance(nil,a%4294967296,b%4294967296,x%4294967296,y%4294967296,w%4294967296)
    assert(expected==got, ("%d %d %d %d %d"):format(a,b,x,y,w))
end
-- Cover ordinary axial positions, the map seam and points many widths away.
for _,w in ipairs({0,1,7,16,74}) do
    for a=-12,12 do for b=-6,6 do
        for _,x in ipairs({-15,-3,0,5,19}) do
            for _,y in ipairs({-5,0,4}) do check(a,b,x,y,w) end
        end
    end end
end
-- The farthest image can exceed the width of a word. Keep the low word
-- after selecting the minimum, also for negative widths.
local edges={-2147483648,-2147483647,-1,0,1,2147483646,2147483647}
for _,w in ipairs(edges) do
    for _,a in ipairs(edges) do for _,b in ipairs(edges) do
        for _,x in ipairs(edges) do
            for _,y in ipairs(edges) do check(a,b,x,y,w) end
        end
    end end
end
"""


class Distance(unittest.TestCase):
    def test_only_the_foundation_function_with_five_words_and_one_result(self):
        module = bench.Builder(b"")
        name = b"_RNvNtCs1_17civvis_foundation3hex17planner_wdistance"

        def add(symbol, arguments=5, result=bench.I32):
            index = module.add((bench.I32,) * arguments, result, [], b"\x41\0" if result else b"")
            module.names[index] = symbol
            return index

        expected = add(name)
        add(name, arguments=4)
        add(name, result=0)
        add(name.replace(b"3hex", b"3map"))
        add(name + b"_extra")
        binary = planner.Module.read(bench.finish(module))
        self.assertEqual(planner.natives(binary), {expected: "planner_wdistance"})

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_three_images_and_low_word_at_the_limits(self):
        source = Path(__file__).parent / "civ6_control/planner/Natives.lua"
        code = "local X={}\n" + source.read_text(encoding="utf-8") + CHECK
        run = subprocess.run([bench.LUA, "-"], input=code.encode(), capture_output=True)
        self.assertEqual(run.returncode, 0, run.stderr.decode(errors="replace"))


if __name__ == "__main__":
    unittest.main()
