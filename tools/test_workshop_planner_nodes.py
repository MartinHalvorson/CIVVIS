"""A search through the keys of a table's node stops where the library's own loop does."""
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.emit import Block, Flow, compare_keys  # noqa: E402
from civ6_control.planner.lower import I32  # noqa: E402
from civ6_control.planner.searches import search_nodes  # noqa: E402

LUA = shutil.which("lua5.1")
M, S = 2**32, 2**31
# v0 is the node, v1 how many lie below it, v2 and v3 the key. v5 keys from
# place v4, v6 bytes of them left; v7 is the number of the key, v8 the word.
NUMBER = ["v8=m[v4/4]", "v6=(v6-4)", f"v7=((v7+1)%{M})", "v4=(v4+4)"]
SIGNED = f"v8=u{{0}}-(v8+{S})%{M}"
HALF = ["v6=(v6-2)", f"v7=((v7+1)%{M})", "z=v4%4", "y=m[(v4-z)/4]",
        "v8=z==0 and y%65536 or (y-y%65536)/65536", "v4=(v4+2)", "v8=(order(v2,v8)%256)"]
CALL = ["v6=(v6-12)", f"v7=((v7+1)%{M})", "v8=(text(m,v2,v4)%256)", "v4=(v4+12)"]


def graph(kind: str, size: int) -> list[Block]:
    """BTreeMap::get as it comes out of lower.py and ordering.py."""
    def block(lines=(), condition="", loop=False):
        return Block(list(lines), condition=condition, loop=loop, count=12)
    start, absent = block(["v3=v3"], "v0==0"), block(["return 0"])
    node = block(["v4=(v0+4)", "y=m[v0/4]", "v5=(y-y%65536)/65536", f"v6=(v5*{size})", f"v7={M - 1}"], loop=True)
    head, ran_out = block(condition="v6~=0", loop=True), block(["v7=v5"])
    down, below = block(condition="v1==0"), block(["v1=(v1-1)", "v0=m[((v0+(v7*4))+140)/4]"])
    found = block(["return v0+v7+1"])
    if kind == "pair":
        first = block(["q4=v4/4", "v8=m[q4]"], "v2==v8")
        a = block([f"u2=(v2+{S})%{M}", SIGNED.format(2)])
        b = block(["v8=m[q4+1]", f"u3=(v3+{S})%{M}", SIGNED.format(3)])
        back = block(["v4=(v4+8)", "v6=(v6-8)", f"v7=((v7+1)%{M})"], "v8>0")
        first.targets, a.targets, b.targets, inner = [b, a], [back], [back], [first, a, b, back]
    else:
        back = first = block({"number": NUMBER, "half": HALF, "call": CALL}[kind],
                             "v2>v8" if kind == "number" else "v8==1")
        inner = [first]
    stop = block(condition="v2==v8" if kind == "number" else "v8==0")
    start.targets, node.targets, head.targets = [absent, node], [head], [first, ran_out]
    ran_out.targets, back.targets, stop.targets = [down], [head, stop], [found, down]
    down.targets, below.targets = [absent, below], [node]
    blocks = [start, node, head, *inner, stop, ran_out, down, below, found, absent]
    for i, b in enumerate(blocks):
        b.index = i
    compare_keys(blocks, [I32] * 9)
    return blocks


TABLE = """
math.randomseed(7)
local floor, random = math.floor, math.random
function order(a,b) return a>b and 1 or a<b and 255 or 0 end
function text(m,a,at) return order(a,m[at/4]*3+m[at/4+1]+m[at/4+2]) end
-- A node has up to 11 keys from its second word and up to 12 nodes below it.
local function table_of(kind, depth, keys)
    local m, free = setmetatable({fuel=1e9}, {__index=function() return 0 end}), 1024
    local function node(level, from, to)
        local at, n = free, to-from+1
        free = free+256
        local here = {}
        if level==0 or n<=3 then
            for i=1,math.min(n,11) do here[i] = from+i-1 end
        else
            for i=1,math.min(3,n) do here[i] = from+floor(i*n/4) end
        end
        m[at/4] = #here*65536+7
        for i,k in ipairs(here) do
            local key = keys[k]
            if kind=="number" then m[at/4+i] = key[1]
            elseif kind=="half" then
                local w = at/4+1+floor((i-1)/2)
                m[w] = m[w]+key[1]*((i-1)%2==0 and 1 or 65536)
            elseif kind=="pair" then m[at/4+i*2-1], m[at/4+i*2] = key[1], key[2]
            else m[at/4+i*3-2], m[at/4+i*3-1], m[at/4+i*3] = floor(key[1]/3), key[1]%3, 0 end
        end
        if level>0 then
            local low = from
            for i=1,#here+1 do
                local high = (here[i] or to+1)-1
                m[at/4+35+i-1] = node(level-1, low, high)
                low = high+2
            end
        end
        return at
    end
    return m, node(depth, 1, #keys)
end
local found, missed = 0, 0
for round=1,400 do
    local most = KIND=="half" and 65535 or KIND=="call" and 3000 or 4294967295
    local seen, keys = {}, {}
    for i=1,random(0,40) do
        local a = random()<.5 and random(0,12) or floor(random()*most)
        if KIND=="pair" and random()<.5 then a = (a+4294967290)%4294967296 end
        local b = KIND=="pair" and (random(0,9)+4294967291)%4294967296 or 0
        if not seen[a..","..b] then seen[a..","..b] = true keys[#keys+1] = {a,b} end
    end
    local function signed(x) return KIND=="pair" and (x+2147483648)%4294967296 or x end
    table.sort(keys, function(p,q)
        if p[1]~=q[1] then return signed(p[1])<signed(q[1]) end
        return signed(p[2])<signed(q[2])
    end)
    local depth = random(0,2)
    local m, root = table_of(KIND, depth, keys)
    for i=1,60 do
        local k = keys[random(1,math.max(1,#keys))] or {5,0}
        local a, b = k[1], k[2]
        if random()<.4 then a = (a+random(0,2))%(most+1) end
        if KIND=="pair" and random()<.4 then b = (b+random(0,2))%4294967296 end
        local x, y = plain(m,root,depth,a,b), quick(m,root,depth,a,b)
        assert(x==y, KIND.." "..tostring(x).." "..tostring(y))
        if x==0 then missed = missed+1 else found = found+1 end
    end
    assert(plain(m,0,0,1,1)==0 and quick(m,0,0,1,1)==0)
end
assert(found>3000 and missed>3000, found.." "..missed)
"""
FUNCTION = """function {name}(m,v0,v1,v2,v3)
local v4,v5,v6,v7,v8,q4,u2,u3,x,y,z,no
local n,p=8,0
{text}end
"""


class Nodes(unittest.TestCase):
    KINDS = (("number", 4), ("pair", 8), ("half", 2), ("call", 12))

    @unittest.skipUnless(LUA, "needs Lua 5.1")
    def test_the_same_key_or_the_same_gap(self):
        for kind, size in self.KINDS:
            with self.subTest(kind=kind):
                plain, quick = Flow(0, graph(kind, size)).text, Flow(0, search_nodes(graph(kind, size))).text
                self.assertNotIn("v6=(v6-", quick)
                self.assertIn("v6=(v6-", plain)
                program = f'KIND="{kind}"\n' + FUNCTION.format(name="plain", text=plain)
                program += FUNCTION.format(name="quick", text=quick) + TABLE
                subprocess.run([LUA, "-"], input=program, text=True, check=True)

    def changed(self, change, kind="number", size=4) -> bool:
        blocks = graph(kind, size)
        by = {name: b for name, b in zip(("start", "node", "head", "first"), blocks)}
        by |= {name: b for name, b in zip(("absent", "found", "below", "down", "ran_out", "stop"), blocks[::-1])}
        change(by)
        return len(search_nodes(blocks)) < len(blocks)

    def test_only_where_nothing_is_missed(self):
        self.assertTrue(self.changed(lambda by: None))
        for name, line in (
            ("found", "return v4"),                 # the place is used behind the loop
            ("found", "return v6"),                 # or the bytes left
            ("ran_out", "v1=v7"),                   # or how far it got without a find
            ("first", "v1=v7"),                     # the number is used in the round
            ("first", "v1=v4"),                     # the place, after it moved
            ("first", "v6=(v6-4)"),                 # two keys in a round
            ("node", "v7=0"),                       # counted from somewhere else
            ("node", "v6=v1"),                      # as many as the caller says
        ):
            with self.subTest(block=name, line=line):
                at = 0 if name in ("found", "ran_out") else 99
                self.assertFalse(self.changed(lambda by: by[name].lines.insert(at, line)))  # noqa: B023


if __name__ == "__main__":
    unittest.main()
