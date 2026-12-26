"""The text searches written by hand for Lua find what a plain search finds."""
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import planner  # noqa: E402
import test_workshop_planner as bench  # noqa: E402
from test_workshop_planner import I32  # noqa: E402

SOURCE = Path(__file__).parent / "civ6_control/planner"
SETUP = """
local M,X,P,initial,maximum={},{},{},4,4
for i=0,31 do P[i]=2^i end
local steps=0
function M.step(m,n)
    assert(n>=0 and n<=1024, "one step is too long for a slice of time")
    steps=steps+n
end
"""
CHECK = r"""
local m=M.new()
local draw=math.random
math.randomseed(20)
-- A log in small: names that begin and end alike, and long lines.
local parts={'"kind":"state"','"kind":"seat"','"seat"','"settlement_loyalty"','"loyalty"',
    '"unit":','"UNIT_ROCK_BAND"','"UNIT_ROCKET"','\n','\n','\r\n','\n\n',',',' ','é','x','aaaaaaaa','a','\0','\255'}
local needles={'\n','\0','a','x','\255','",','"x"','"gp"','"why"','"seat"','"turn"','aaaaaa','"state"','"tiles"','aaaaaaa',
    'aaaaaaaaaaaa','"loyalty"','"settlement_loyalty"','"UNIT_ROCK_BAND"','ROCK_BA','"UNIT_ROCKET"\n','é"unit"'}
local out=64
local function answer() if m[out/4]==0 then return nil end; assert(m[out/4]==1); return m[out/4+1] end
local found,missed=0,0
for round=1,900 do
    local t={}
    for i=1,draw(0,round%30==0 and 9000 or 60) do t[i]=parts[draw(#parts)] end
    local text=table.concat(t)
    local base=4096+draw(0,3)
    -- What stands around the text must not count.
    M.write(m,base-8,('"seat"\nx'):rep(1)..text..'"state"\n"seat"')
    for _=1,6 do
        local from=draw(0,#text)
        local n=draw(3)==1 and draw(0,#text-from) or #text-from
        local part=text:sub(from+1,from+n)
        local needle=needles[draw(#needles)]
        if draw(4)==1 and #part>0 then
            local at=draw(#part)
            needle=part:sub(at,at+draw(0,24))
        end
        local want=part:find(needle,1,true)
        local at=2048+draw(0,3)
        M.write(m,at,needle..'"')
        m[out/4],m[out/4+1]=7,7
        if #needle==1 then X.memchr(m,out,needle:byte()+256,base+from,n)
        else X.memmem(m,out,0,0,base+from,n,at,#needle) end
        local got=answer()
        if got~=(want and want-1) then
            error(("%q in %q (%d bytes at %d): %s, not %s"):format(needle,part:sub(1,200),n,base+from,tostring(got),tostring(want and want-1)))
        end
        if want then found=found+1 else missed=missed+1 end
    end
end
assert(found>1500 and missed>1500, found.." found, "..missed.." missed")

-- A long search hands its time back on the way.
M.write(m,4096,("x"):rep(80000)..'"needles"')
M.write(m,2048,'"needles"')
steps=0
X.memmem(m,out,0,0,4096,80009,2048,9)
assert(answer()==80000 and steps>=80000/4/8)
steps=0
X.memchr(m,out,34,4096,80009)
assert(answer()==80000 and steps>=80000/4/8)
steps=0
X.link_words(m,4096,80000,86016,155648,20000)
assert(steps>=80000/4/8)

-- The links of a text: each word leads to the one before it in its bucket.
local heads,previous,room=16384,81920,163840
for round=1,60 do
    local t={}
    for i=1,draw(0,round%10==0 and 6000 or 50) do t[i]=parts[draw(#parts)] end
    local text=table.concat(t)
    local base=room+draw(0,3)
    M.write(m,base,text)
    for i=0,16383 do m[heads/4+i]=0 end
    local count=math.floor(#text/4)
    assert(previous+4*count+4<=room)
    for i=0,count do m[previous/4+i]=77 end
    X.link_words(m,base,#text,heads,previous,count)
    local last={}
    for i=0,count-1 do
        local a,b,c,d=text:byte(4*i+1,4*i+4)
        local bucket=(a+b*256+c*65536+d*16777216)%16381
        assert(m[previous/4+i]==(last[bucket] or 0))
        last[bucket]=i+1
    end
    for i=0,16383 do assert(m[heads/4+i]==(last[i] or 0)) end
    assert(m[previous/4+count]==77)
end
"""


class Text(unittest.TestCase):
    def test_the_searches_are_known_by_their_rust_names(self):
        module = bench.Builder(b"")
        searcher = b"_RNvNtNtCsh1FSTMErFKG_6memchr6memmem8searcher"
        rust = {
            searcher + b"21searcher_kind_two_way": (7, "memmem"),
            searcher + b"36searcher_kind_two_way_with_prefilter": (7, "memmem"),
            searcher + b"23prefilter_kind_fallback": (4, None),
            b"_RNvNtNtCshmsjJ8Yu0Qy_6civvis6mirror15embedded_search10link_words": (5, "link_words"),
            b"_RNvNtCs1_6civvis10link_words": (5, None),
        }
        known = {}
        for name, (arguments, native) in rust.items():
            i = module.add((I32,) * arguments, 0, [], b"")
            module.names[i] = name
            if native:
                known[i] = native
        binary = planner.Module.read(bench.finish(module))
        self.assertEqual(planner.natives(binary), known)
        source = (SOURCE / "Natives.lua").read_text(encoding="utf-8")
        for name in planner.NATIVE:
            self.assertIn(f"function X.{name}(m,", source)

    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_every_hit_is_the_first_one_and_every_link_the_last(self):
        program = SETUP + "".join((SOURCE / name).read_text(encoding="utf-8")
                                  for name in ("Memory.lua", "Natives.lua")) + CHECK
        run = subprocess.run(["lua5.1", "-"], input=program.encode(), capture_output=True)
        self.assertEqual(run.returncode, 0, run.stderr.decode(errors="replace"))


if __name__ == "__main__":
    unittest.main()
