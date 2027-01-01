"""A loop that stores one value again and again is one call, with the same words behind it."""
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.emit import LEFT, Block, eights, filled  # noqa: E402

LUA = shutil.which("lua5.1")
PLANNER = Path(__file__).resolve().parent / "civ6_control/planner"
WORDS = "m[v4/4]={value}\nv4=(v4+4)\nv5=(v5-1)\nif v5==0 then\n{then}" + LEFT + "end\n"
HALVES = ("z=v4%4\nx=(v4-z)/4\ny=m[x]\nif z==0 then m[x]=y-y%65536+{value}%65536 "
          "else m[x]=y%65536+{value}%65536*65536 end\n"
          "v4=(v4+2)\nv5=(v5-1)\nif v5==0 then\n{then}" + LEFT + "end\n")
LOOP = """function {name}(m,v4,v5,v2)
local x,y,z,v3,no
{loop}return v4,v5,v3
end
"""
CHECK = """
local function seat()
    local m = setmetatable({limit=65536*4, fuel=1024, pauses=0}, {__index=function() return 0 end})
    for i=0,40 do m[i] = 4294967295-i*65537 end
    m.yield = function() m.pauses = m.pauses+1 end
    return m
end
for _,at in ipairs{8,10,12,14} do
    for _,n in ipairs{1,2,3,4,5,8,31,64,100,1023,1024,1025,2049,5000} do
        for _,v in ipairs{0,1,65535,65536,305419896,4294967295} do
            for kind,size in pairs{words=4,halves=2} do
                if at%size==0 then
                    local a, b = seat(), seat()
                    local x1,x2,x3 = _G[kind](a,at,n,v)
                    local y1,y2,y3 = _G["plain_"..kind](b,at,n,v)
                    assert(x1==y1 and x2==y2 and x3==y3 and x1==at+n*size)
                    for i=0,(at+n*size)/4+3 do assert(a[i]==b[i], kind..at.." "..n.." "..v.." "..i) end
                    assert(a.fuel>0 and (n<2100 or a.pauses>0))
                end
            end
        end
    end
end
"""


def text(loop: str, value: str = "v2", then: str = "v3=7\n") -> str:
    return loop.replace("{value}", value).replace("{then}", then)


class Fills(unittest.TestCase):
    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_the_words_and_registers_of_the_loop(self):
        head = Block(count=12, loop=True)
        program = "M,F,N,image,exports,signatures,targets={},{},{},{},{},{},{}\n"
        program += "trap=error\nfloor=math.floor\n"
        for name in ("Memory.lua", "Runtime.lua"):
            program += (PLANNER / name).read_text(encoding="utf-8")
        for name, loop in (("words", WORDS), ("halves", HALVES)):
            self.assertIn("M.fill", eights(head, text(loop)))
            program += LOOP.format(name=name, loop=eights(head, text(loop)))
            plain = text(loop).replace(LEFT, "break\n")
            program += LOOP.format(name="plain_" + name, loop=f"while 1 do\n{plain}end\n")
        subprocess.run([LUA, "-"], input=program + CHECK, text=True, check=True)

    def test_only_such_a_loop(self):
        for loop in (WORDS, HALVES):
            self.assertIsNotNone(filled(text(loop, value="0")))
            self.assertIsNotNone(filled(text(loop, then="")))
            for other in (
                text(loop, value="v4"),                                 # the value moves with the place
                text(loop, value="v5"),                                 # or with the count
                text(loop, then="if v3==0 then\nv3=1\nend\n"),          # another way out
                text(loop, then="return v3\n"),
                text(loop).replace("(v5-1)", "((v5-1)%4294967296)"),    # may start at none
                text(loop).replace("v4=(v4", "v4=(v6"),                 # another register
                text(loop).replace("(v4+4)", "(v4+8)").replace("(v4+2)", "(v4+4)"),     # with gaps
                "v6=(v6+1)\n" + text(loop),
                text(loop) + "v6=1\n",
            ):
                self.assertIsNone(filled(other), other)


if __name__ == "__main__":
    unittest.main()
