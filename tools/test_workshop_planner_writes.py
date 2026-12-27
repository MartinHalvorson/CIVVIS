"""Cover the string bridge that loads the image and every decision input."""
from pathlib import Path
import shutil
import subprocess
import unittest


MEMORY = Path(__file__).parent / "civ6_control/planner/Memory.lua"
SETUP = """
local M,initial,maximum={},3,4
local ticks=0
function M.step(m,n)
    assert(n==1024)
    ticks=ticks+1
end
"""
CHECK = """
local bytes={}
for i=1,65568 do bytes[i]=string.char((i*73+math.floor(i/256))%256) end
local data=table.concat(bytes)
local start=65536-8
M.init(start,data)
assert(ticks==0)
local a,b=M.new(),M.new()
local sizes={255,4095,4096,4097,8191,8192,8193,65567,65568}
for n=0,129 do sizes[#sizes+1]=n end
local guard=string.rep("X",4)
for alignment=0,3 do
    local pos=start+alignment
    for _,n in ipairs(sizes) do
        local s=data:sub(1,n)
        M.write(a,pos-4,string.rep("X",n+8))
        ticks=0
        M.write(a,pos,s)
        assert(ticks==math.floor(n/4096))
        assert(M.read(a,pos-4,n+8)==guard..s..guard)
    end
end
assert(M.read(b,start,#data)==data)
local tail=a.limit-16
M.write(a,tail,data:sub(1,16))
assert(not pcall(M.write,a,tail,data:sub(1,17)))
assert(M.read(a,tail,16)==data:sub(1,16))
M.write(a,a.limit,"")

-- At each yield the preceding word group is complete and the next one
-- is untouched. Put the second checkpoint on a memory page boundary.
local pos=65536-8192
local n=3*4096+63
M.write(a,pos,string.rep("X",n+4))
local done=0
M.step=function(seat,count)
    assert(seat==a and count==1024)
    done=done+4096
    assert(M.read(seat,pos+done-64,68)==data:sub(done-63,done)..guard)
end
M.write(a,pos,data:sub(1,n))
assert(done==3*4096)
assert(M.read(a,pos+done,67)==data:sub(done+1,n)..guard)
"""


class Writes(unittest.TestCase):
    @unittest.skipUnless(shutil.which("lua5.1"), "needs Lua 5.1")
    def test_alignment_tails_bounds_and_yields(self):
        program = SETUP + MEMORY.read_text(encoding="utf-8") + CHECK
        subprocess.run(["lua5.1", "-"], input=program, text=True, check=True)
