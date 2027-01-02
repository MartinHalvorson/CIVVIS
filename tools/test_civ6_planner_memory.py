"""Every memory instruction leaves the same bytes in WebAssembly and in the Workshop's Lua.

Each load and store runs with every alignment it can claim, at the edges of
words, pages and the memory itself, before and after the memory grows. Seats
share the code and the initial data and nothing else.
"""
from __future__ import annotations

from pathlib import Path
import random
import re
import struct
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.planner.wasm import MEMORY  # noqa: E402
import test_workshop_planner as bench  # noqa: E402
from test_workshop_planner import F32, F64, I32, I64, ROOT, access, const, get, i32  # noqa: E402

PAGE = 65536
EDGE = 3 * PAGE                 # where the memory ends at first


def natural(name: str) -> int:
    """log2 of an access's bytes, from its name."""
    for size, bits in enumerate(("8", "16", "32", "64")):
        if name[4:].lstrip("loadstre").startswith(bits):
            return size
    return 2 if name[1:3] == "32" else 3


class Memory(unittest.TestCase):
    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_large_growth_leaves_unused_words_zero_and_private(self):
        memory = Path(__file__).parent / "civ6_control/planner/Memory.lua"
        code = """
        local M,initial,maximum={},1,512
        local stored=rawget
        rawget,rawset=nil,nil
        function M.step() end
        """ + memory.read_text(encoding="utf-8") + """
        local a,b=M.new(),M.new()
        local page=65536
        M.store32(a,page-4,1234)
        assert(M.grow(a,263)==1 and a.size==264 and a.limit==264*page)
        local edge=a.limit
        local word=edge/4-1
        assert(a[word]==0 and stored(a,word)==nil and b[word]==nil)
        assert(a[-1]==nil and a[word+1]==nil and a.yield==nil)
        assert(M.load32(a,page-4)==1234 and M.load32(a,page)==0)
        assert(M.read(a,edge-9,9)==string.rep(string.char(0),9))
        assert(stored(a,word)==nil)
        M.store64(a,edge-9,123456789,4294967295)
        local lo,hi=M.load64(a,edge-9)
        assert(lo==123456789 and hi==4294967295 and M.load8(a,edge-1)==0)
        assert(not pcall(M.read,a,edge,1) and not pcall(M.write,a,edge,"x"))
        assert(M.grow(a,249)==4294967295 and a.limit==edge and a[word+1]==nil)
        assert(M.grow(a,0)==264 and M.grow(a,248)==264)
        assert(a[word+1]==0 and a[a.limit/4]==nil and a[a.limit/4-1]==0)
        M.fill(a,edge-1,65,9)
        M.copy(a,edge+1,edge-1,10)
        assert(M.read(a,edge-1,12)==string.rep("A",11)..string.char(0))
        assert(M.grow(b,511)==1 and b[word]==0 and b[word+1]==0)
        b[word]=42
        assert(b[word]==42 and a[word]~=42)
        -- A scheduler hears of it first, each time the array has to double.
        local c,told=M.new(),0
        c.yield=function(large) assert(large=="large"); told=told+1; assert(c.size==1 or c.size==264) end
        assert(M.grow(c,0)==1 and M.grow(c,512)==4294967295 and told==0)
        assert(M.grow(c,263)==1 and told==9 and M.grow(c,1)==264 and told==9)
        """
        subprocess.run([bench.LUA, "-"], input=code, text=True, check=True)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_the_array_grows_when_the_scheduler_says_so_and_not_on_a_later_write(self):
        """Lua counts and moves a table on the first write past its array: up to 60 ms."""
        memory = Path(__file__).parent / "civ6_control/planner/Memory.lua"
        code = """
        local M,initial,maximum={},92,1024
        """ + memory.read_text(encoding="utf-8") + """
        local page=16384
        function M.step(m,n) assert(n<=4096) if m.yield then m.yield() end end
        collectgarbage("stop")
        local function held() return collectgarbage("count") end
        -- How often writes into the new pages, from the last word back, moved the table.
        local function moves(m,from)
            local count,before=0,held()
            for _,i in ipairs({m.size*page-1,m.size*page-2,from*page+5,from*page}) do
                m[i]=1
                if held()-before>1000 then count=count+1 end
                before=held()
            end
            for i=from*page,m.size*page-1 do m[i]=1 end
            return count+(held()-before>1000 and 1 or 0)
        end
        for _,made in ipairs({false,true}) do
            M.exact=function(words)
                if not made then return end
                local m={room=words}
                for i=0,words-1 do m[i]=0 end
                return m
            end
            local m=M.new()
            m[92*page-1]=7
            local large,ticks=0,0
            local first=made and 164 or 128
            m.yield=function(big)
                ticks=ticks+1
                if big=="large" then large=large+1 assert(m.size<=first or m.size<=256) end
            end
            local told=0
            for _,to in ipairs({120,130,170,200,250,254,270,280,300}) do
                local old=m.size
                -- Words without a value in front of the edge are the trap: a copy of
                -- absent ones leaves them anywhere, and a large growth at its end.
                for i=20*page,20*page+5000 do m[i]=nil end
                if to~=200 then assert(M.grow(m,to-old)==old) else M.grow(m,to-old) end
                local crossed=old<=first and to>first or old<=256 and to>256
                told=told+(crossed and 1 or 0)
                assert(large==told, to)
                if to~=200 and to~=250 then assert(moves(m,old)==0, to) end
                assert((made or m[to*page]==nil) and m.limit==to*65536 and m[92*page-1]==7)
            end
            assert(told==2 and ticks>told)
            -- Without a scheduler nothing is done ahead, as before.
            m.yield=nil
            assert(M.grow(m,212)==300 and M.grow(m,8)==512 and large==2)
            m=nil
            collectgarbage("collect") collectgarbage("stop")
        end
        """
        subprocess.run([bench.LUA, "-"], input=code, text=True, check=True)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_a_long_copy_stops_on_the_way(self):
        memory = Path(__file__).parent / "civ6_control/planner/Memory.lua"
        code = """
        local read=unpack
        for _,bulk in ipairs({true,false}) do
            local unpack=bulk and read or nil
            local M,initial,maximum={},8,512
        """ + memory.read_text(encoding="utf-8") + """
            M.step=function() end
            local m=M.new()
            for _,n in ipairs({4095,8193,32767,32768,32769,40000}) do
                for _,by in ipairs({{0,60000},{60000,0},{0,3},{3,0},{5,5}}) do
                    for rest=0,3 do
                        local d,s=by[1],by[2]
                        for i=0,100000 do m[i]=(i*2654435761)%4294967296 end
                        local bytes=4*n+rest
                        local want,before=M.read(m,4*s,bytes),M.read(m,4*d+bytes,4)
                        local stops=0
                        m.yield=function(why) assert(why==true) stops=stops+1 end
                        M.copy(m,4*d,4*s,bytes)
                        m.yield=nil
                        -- Onto its own later bytes, a slice with a rest goes the slow way.
                        local slow=rest>0 and d>s and d<s+n
                        assert(stops==(n>32768 and not slow and 1 or 0))
                        assert(M.read(m,4*d,bytes)==want and M.read(m,4*d+bytes,4)==before)
                        assert(d==0 or m[d-1]==((d-1)*2654435761)%4294967296)
                    end
                end
            end
        end
        """
        subprocess.run([bench.LUA, "-"], input=code, text=True, check=True)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_a_table_made_to_measure_is_filled_grown_and_moved(self):
        memory = Path(__file__).parent / "civ6_control/planner/Memory.lua"
        code = """
        local M,initial,maximum={},2,512
        local stored=rawget
        rawget,rawset=nil,nil
        """ + memory.read_text(encoding="utf-8") + """
        local page,steps,made=16384,0,{}
        function M.step(m,n) assert(m.yield) steps=steps+n end
        -- Standard Lua cannot return so many values at once.
        assert(M.exact(20000)==nil)
        local ticks,large=0,0
        local function tick(big) ticks=ticks+1 if big=="large" then large=large+1 end end
        M.init(131000,"abcdef")
        local plain=M.new(tick)
        assert(plain.room==nil and M.fit(plain,tick)==plain)
        M.exact=function(words)
            local m={room=words}
            for i=0,words-1 do m[i]=0 end
            made[#made+1]=words
            return m
        end
        ticks=0
        local a=M.new(tick)
        assert(ticks>0 and #made==1 and a.room==74*page and a.size==2 and a.limit==2*65536)
        assert(M.read(a,130998,10)=="\\0\\0abcdef\\0\\0" and a.yield==nil and a[0]==0)
        a.g0,a.g1=77,1.5
        a.yield=tick
        assert(M.fit(a,tick)==a and M.grow(a,64)==2 and M.fit(a,tick)==a and #made==1)
        a.yield=nil
        assert(large==0)
        M.store32(a,66*65536-4,4242)
        assert(M.grow(a,1)==66)
        steps=0
        local b=M.fit(a,tick)
        assert(b~=a and #made==2 and b.room==91*page and steps==67*page)
        -- A scheduler hears of the move first, and of growth beyond the room.
        assert(large==1)
        b.yield=tick
        M.grow(b,24)
        assert(large==1 and b.size==91)
        -- Even one instruction per word would mean walking the whole
        -- table again. Keep the full charge for Faster CIVVIS turns.
        steps=0
        debug.sethook(function() error("rescanned the filled table") end,"",b.room)
        M.grow(b,1)
        debug.sethook()
        assert(large==2 and steps==b.room)
        b.size,b.limit,b.yield=67,67*65536,nil
        assert(b.size==67 and b.limit==67*65536 and b.g0==77 and b.g1==1.5 and b.g2==nil)
        assert(b.yield==nil and b.fuel==1024 and M.fit(b,tick)==b)
        assert(M.read(b,130998,10)=="\\0\\0abcdef\\0\\0" and M.load32(b,66*65536-4)==4242)
        assert(not pcall(M.read,b,b.limit,1))
        -- Beyond its room a word is absent until something is written there.
        assert(M.grow(b,33)==67 and stored(b,92*page)==nil and b[92*page]==0)
        M.store32(b,100*65536-4,99)
        local d=M.fit(b)
        assert(d.room==124*page and M.load32(d,100*65536-4)==99 and stored(d,92*page)==0)
        assert(M.load32(d,66*65536-4)==4242 and stored(d,100*page)==0 and d[124*page]==nil)
        -- unpack can now copy missing words back into the original range.
        -- At the next crossing those holes must be filled before resizing.
        b.yield=tick
        M.copy(b,0,92*65536,128)
        assert(stored(b,1)==nil and b[1]==0)
        steps=0
        assert(M.grow(b,29)==100 and large==3 and steps==128*page)
        assert(stored(b,1)==0 and stored(b,128*page-1)==0)
        assert(M.load32(b,66*65536-4)==4242)
        -- What a move left is collected step by step, and not without a scheduler.
        local held=setmetatable({},{__mode="v"})
        local function leave() held[1]={string.rep("y",30000000)} end
        leave()
        local before=collectgarbage("count")
        M.sweep()
        assert(collectgarbage("count")>=before)
        ticks=0
        M.sweep(tick)
        assert(ticks>0 and held[1]==nil and collectgarbage("count")<before-20480)
        local collect=collectgarbage
        collectgarbage=nil
        M.sweep(tick)
        collectgarbage=function(what) if what=="step" then error("not here") end return 1 end
        M.sweep(tick)
        collectgarbage=collect
        -- The next seat can use the same headroom without copying a table.
        local e=M.new()
        assert(e.room==d.room and e.size==2 and #made==4)
        assert(M.grow(e,114)==2 and M.fit(e,tick)==e and #made==4)
        assert(M.load32(e,100*65536-4)==0 and M.load32(d,100*65536-4)==99)
        -- Even a seat that still fits teaches the next one how much to ask for.
        assert(M.fit(d,tick)==d and M.new().room==(116+24)*page)
        -- Tables made beforehand go to the next seats, whatever their room, and only
        -- then is another one made.
        local n=#made
        assert(M.prepare(2,200)==2 and #made==n+2 and made[#made]==200*page)
        local p,q=M.new(tick),M.new()
        assert(#made==n+2 and p~=q and p.room==200*page and q.room==200*page and p.size==2)
        assert(M.read(p,130998,10)=="\\0\\0abcdef\\0\\0" and p.yield==nil and M.fit(p,tick)==p)
        assert(M.new().room==(116+24)*page and #made==n+3)
        assert(M.prepare(1,1)==1 and made[#made]==(2+72)*page)
        M.new()
        -- What nobody takes any more is given back.
        n=#made
        assert(M.prepare(2,200)==2) M.release()
        assert(M.new().room~=200*page and #made==n+3)
        -- Where the host refuses there are none, and a seat starts as it can.
        M.exact=function() return nil,true end
        assert(M.prepare(3,200)==0 and M.new(tick).room==nil)
        """
        subprocess.run([bench.LUA, "-"], input=code, text=True, check=True)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_a_seat_needs_no_more_of_lua_than_the_parity_check_gives_it(self):
        # tools/workshop_parity.mjs loads the released planner with only these.
        memory = Path(__file__).parent / "civ6_control/planner/Memory.lua"
        parity = (Path(__file__).parent / "workshop_parity.mjs").read_text(encoding="utf-8")
        given = re.search(r"local env = \{(.*?)\}", parity, re.S)[1]
        code = "local env={" + given + "}\nlocal chunk=assert(loadstring(io.read('*a')))\nsetfenv(chunk,env)()\n"
        body = "local M,initial,maximum={},1,512\n" + memory.read_text(encoding="utf-8") + """
        function M.step() end
        local m=M.new(function() end)
        assert(M.fit(m,M.step)==m and m.room==nil and M.exact(20000)==nil)
        M.sweep(M.step)
        M.store32(m,8,5)
        assert(M.grow(m,300)==1 and M.fit(m)==m and M.load32(m,8)==5 and M.load32(m,300*65536)==0)
        """
        subprocess.run([bench.LUA, "-e", code], input=body, text=True, check=True)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_an_index_with_a_fraction_reads_the_word_that_starts_there(self):
        memory = Path(__file__).parent / "civ6_control/planner/Memory.lua"
        code = """
        local M,initial,maximum={},1,512
        local stored=rawget
        rawget,rawset=nil,nil
        function M.step() end
        """ + memory.read_text(encoding="utf-8") + """
        local m=M.new()
        local bytes=""
        for i=0,39 do bytes=bytes..string.char((i*71+200)%256) end
        local function check()
            M.write(m,m.limit-#bytes,bytes)
            for a=m.limit-#bytes,m.limit-4 do assert(m[a/4]==M.load32(m,a)) end
            -- The last bytes of the memory, with zeroes behind them.
            for n=1,3 do
                local a,want=m.limit-n,0
                for i=n-1,0,-1 do want=want*256+M.load8(m,a+i) end
                assert(m[a/4]==want)
                assert(m[(m.limit+n)/4]==nil and m[-n/4]==nil)
            end
        end
        check()
        assert(M.grow(m,1)==1)
        check()
        assert(M.grow(m,400)==2)
        assert(m[70*65536/4+0.25]==m[1000.5])
        check()
        -- Between words that were never written, and next to one that was.
        local a=300*65536
        assert(m[a/4+0.75]==0 and stored(m,a/4)==nil)
        M.store32(m,a+4,4278255360)
        for i=1,7 do assert(m[(a+i)/4]==M.load32(m,a+i)) end
        assert(stored(m,a/4)==nil and stored(m,a/4+0.75)==nil)
        """
        subprocess.run([bench.LUA, "-"], input=code, text=True, check=True)

    @bench.TOOLS
    def test_fields_of_a_record_at_every_alignment(self):
        """Fields far from a pointer are read as if it were aligned."""
        rng = random.Random(0xF1E1D)
        module = bench.Builder(rng.randbytes(4096))
        requests = []
        for name in (n for n in MEMORY if n.startswith("i") and "load" in n):
            size = natural(name)
            for hint in range(size + 1):
                for offset in (0, 4, 16, 17, 18, 19, 22, 23, 64):
                    offset = offset >> hint << hint
                    load = access(0x28 + MEMORY.index(name), hint, offset)
                    grow = b"\xad" if name.startswith("i32") else b""
                    # From a register, a register plus a constant and a pointer in memory.
                    for kind, pointer in enumerate((get(0), get(0) + i32(24) + b"\x6a",
                                                    i32(bench.ANSWER + 12) + access(0x28, 2))):
                        keep = i32(bench.ANSWER + 12) + get(0) + access(0x36, 2) if kind == 2 else b""
                        root = module.add(ROOT, I64, [], keep + pointer + load + grow)
                        for byte in range(0, 4, 1 << hint):
                            at = bench.DATA + 4 * rng.randrange(900) + byte
                            requests.append((0, struct.pack("<IIQ", root + 1, at, 0) + bytes(16)))
                            # The last field of the memory.
                            last = EDGE - (1 << size) - offset - (24 if kind == 1 else 0)
                            requests.append((1, struct.pack("<IIQ", root + 1, last, 0) + bytes(16)))
        for n in range(0, 40, 8):       # give the last bytes of the memory a value
            root = module.add(ROOT, I64, [], get(0) + get(1) + access(0x37, 3) + get(1))
            requests.insert(0, (1, struct.pack("<IIQ", root + 1, EDGE - 8 - n, rng.getrandbits(64)) + bytes(16)))
        answers, pages = bench.compare_pages(bench.finish(module), requests)
        self.assertNotIn("trap", answers)
        body = "".join(code for name, code in pages.items() if name != "CivvisPlanner.lua")
        for form in (r"m\[\w+/4\+\w+\]%256", r"m\[\(m\[\d+\]\+\w+\)/4\]%256"):
            self.assertTrue(re.search(form, body), form)

    @bench.TOOLS
    def test_aligned_half_words_include_zero_and_sign_bits_in_either_half(self):
        data = struct.pack("<8H", 0, 0xffff, 0x8000, 0x7fff, 1, 0, 0xffff, 0x8000)
        module = bench.Builder(data)
        requests = []
        for opcode in (0x2e, 0x2f, 0x32, 0x33):  # i32 and i64, signed and unsigned
            for offset in (0, 2):
                code = get(0) + access(opcode, 1, offset)
                if opcode < 0x30:
                    code += b"\xad"  # i64.extend_i32_u
                root = module.add(ROOT, I64, [], code)
                for byte in range(0, len(data), 2):
                    address = bench.DATA + byte - offset
                    requests.append((byte // 2 % 2, struct.pack("<II", root + 1, address) + bytes(24)))
        answers = bench.compare(bench.finish(module), requests)
        self.assertNotIn("trap", answers)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_loop_replaces_only_the_requested_half(self):
        module = bench.Builder(bytes(range(256)) * 16)
        requests = []
        for opcode, value, hint, offset in (
            (0x3b, get(1) + b"\xa7", 1, 0),  # wrap i64 to i32
            (0x3d, get(1), 1, 2),
            (0x3b, i32(0), 1, 4),
            (0x3d, get(1), 0, 1),            # unaligned, including across words
        ):
            # Seven consecutive stores leave a neighbor at one end of
            # the run. Start in both halves to check both neighbors.
            code = (i32(7) + b"\x21\x04\x03\x40"
                    + get(0) + value + access(opcode, hint, offset)
                    + get(0) + i32(2) + b"\x6a\x21\x00"
                    + get(4) + i32(1) + b"\x6b\x22\x04\x0d\x00\x0b" + get(1))
            root = module.add(ROOT, I64, [I32], code)
            for n, v in enumerate((0, 0xffff, 0x8000, 0x10000, 0xdeadbeef, 2**64 - 1)):
                addr = bench.DATA + 256 * root + 24 * n + (n % 2) * 2
                requests.append((n % 2, struct.pack("<IIQ", root + 1, addr, v) + bytes(16)))
        requests.extend([(0, bytes(32)), (1, bytes(32))])
        answers, pages = bench.compare_pages(bench.finish(module), requests)
        self.assertNotIn("trap", answers)
        generated = "".join(body for name, body in pages.items() if name != "CivvisPlanner.lua")
        self.assertIn("if z==0 then m[x]=", generated)
        self.assertNotIn("z=W[z]", generated)
        self.assertIn("M.store16(", generated)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_new_seats_fill_gaps_and_apply_overlapping_segments_in_order(self):
        from civ6_control import planner
        from types import SimpleNamespace
        memory = Path(__file__).parent / "civ6_control/planner/Memory.lua"
        data = [(64, b"word" * 27), (65, b"odd"), (4, b"back"), (8, b""), (197, b"tail!"),
                (160, bytes(8193) + b"last"), (0, b"first"), (PAGE-3, b"end"), (64, b"wide")]
        # Packed writes go backwards, overlap and cross two batch boundaries.
        data.extend((20000 - 9*i, bytes(8) + i.to_bytes(2, "little")) for i in range(520))
        expected = bytearray(PAGE)
        for a, s in data:
            expected[a:a+len(s)] = s
        code = ("local M,initial={},1\n" + memory.read_text(encoding="utf-8")
                + "\nM.step=function() end\n" + "".join(planner._image(SimpleNamespace(data=data))) + """
        local a,b=M.new(),M.new()
        M.store8(a,0,0)
        assert(M.load8(b,0)~=0)
        io.write(M.read(b,0,b.limit))
        M.init(b.limit,"x")
        assert(not pcall(M.new))
        """)
        self.assertEqual(bench.lua_bytes(code), expected)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_every_pair_in_the_byte_lookup(self):
        numbers = Path(__file__).parent / "civ6_control/planner/Numbers.lua"
        code = ("local O,N,P,W={},{},{},{}\n" + numbers.read_text(encoding="utf-8") + """
        for i=0,65535 do io.write(string.char(O[i])) end
        """)
        expected = bytes(x & y for x in range(256) for y in range(256))
        self.assertEqual(bench.lua_bytes(code), expected)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_a_long_text_moves_the_same_from_every_byte_of_a_word(self):
        memory = Path(__file__).parent / "civ6_control/planner/Memory.lua"
        code = "local M,initial={},1\n" + memory.read_text(encoding="utf-8") + """
        local m = M.new()
        M.step = function() end
        local t = {}
        for i=1,9200 do t[i] = string.char(i*i*7%251) end
        -- A stretch nobody ever wrote is zero as well.
        local bytes = table.concat(t)
        for _,n in ipairs({124,127,128,131,132,257,4095,4096,4099,4230,8300}) do
            for d=0,3 do
                for _,s in ipairs({4,5,6,7,130,131,133,300,301,302,303}) do
                    M.write(m,1024,bytes)
                    M.copy(m,1024+d,1024+s,n)
                    local want = bytes:sub(1,d)..bytes:sub(s+1,s+n)..bytes:sub(d+n+1)
                    assert(M.read(m,1024,#bytes)==want,n.." bytes from "..s.." to "..d)
                end
                M.write(m,1024,bytes)
                M.copy(m,1024+d,40960+d,n)
                local want = bytes:sub(1,d)..string.rep("\\0",n)..bytes:sub(d+n+1)
                assert(M.read(m,1024,#bytes)==want,n.." zeros at "..d)
            end
        end
        """
        subprocess.run([bench.LUA, "-"], input=code, text=True, check=True)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_partial_words_with_overlap_and_at_the_end_of_memory(self):
        memory = Path(__file__).parent / "civ6_control/planner/Memory.lua"
        code = "local M,initial={},1\n" + memory.read_text(encoding="utf-8") + """
        local m = M.new()
        M.step = function() end
        local bytes = ""
        for i=0,95 do bytes = bytes..string.char(i*71%256) end
        local base = m.limit-#bytes
        for n=0,35 do
            local edge = #bytes-n
            for d=0,7 do
                for _,s in ipairs({0,1,2,3,4,5,6,7,40,41,42,43,edge}) do
                    M.write(m,base,bytes)
                    M.copy(m,base+d,base+s,n)
                    local expected=bytes:sub(1,d)..bytes:sub(s+1,s+n)..bytes:sub(d+n+1)
                    assert(M.read(m,base,#bytes)==expected)
                end
                M.write(m,base,bytes)
                M.copy(m,base+edge,base+d,n)
                local expected=bytes:sub(1,edge)..bytes:sub(d+1,d+n)
                assert(M.read(m,base,#bytes)==expected)
                assert(not pcall(M.copy,m,base+edge,base+d,n+1))
                assert(not pcall(M.copy,m,base+d,base+edge,n+1))
                assert(M.read(m,base,#bytes)==expected)
            end
        end
        """
        subprocess.run([bench.LUA, "-"], input=code, text=True, check=True)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_aligned_moves_with_overlap_sparse_words_and_no_unpack(self):
        memory = Path(__file__).parent / "civ6_control/planner/Memory.lua"
        code = """
        local read = unpack
        for _,bulk in ipairs({true,false}) do
            local M,initial,maximum={},1,512
            local groups,unpack=0
            if bulk then
                unpack=function(m,first,last)
                    groups=groups+1
                    return read(m,first,last)
                end
            end
        """ + memory.read_text(encoding="utf-8") + """
            local m=M.new()
            assert(M.grow(m,256)==1)
            local top=m.limit/4
            local function move(d,s,n,copy)
                local expected,ticks={},0
                for i=-1,n do expected[i]=m[d+i] end
                for i=0,n-1 do expected[i]=m[s+i] end
                M.step=function(seat,words)
                    assert(seat==m and words==n)
                    ticks=ticks+1
                end
                if copy then copy(m,4*d,4*s) else M.copy(m,4*d,4*s,4*n) end
                for i=-1,n do assert(m[d+i]==expected[i]) end
                assert(ticks==(n>=64 and 1 or 0))
            end
            for _,n in ipairs({11,12,13,31,32,33,63,64,65,1023,1024,1025}) do
                for i=0,n+2 do m[i]=i+1 end
                move(0,1,n)
                move(1,0,n)
                move(2,2,n)
                -- Mix implicit zeroes and a real word right at the limit.
                m[top-n+3]=123456789
                move(0,top-n,n)
                m[top-n+3]=nil
                assert(not pcall(M.copy,m,0,4*(top-n),4*n+4))
            end
            assert((groups>0)==bulk)
            for _,n in ipairs({12,18,30}) do
                local copy=assert(M["copy"..(4*n)])
                local prior=groups
                for i=0,n+2 do m[i]=i+1 end
                move(0,1,n,copy)
                move(1,0,n,copy)
                move(2,2,n,copy)
                m[top-n+3]=123456789
                move(0,top-n,n,copy)
                m[top-n+3]=nil
                assert(groups-prior==(bulk and 4 or 0))
                assert(not pcall(copy,m,0,4*(top-n+1)))
                assert(not pcall(copy,m,4*(top-n+1),0))
            end
        end
        """
        subprocess.run([bench.LUA, "-"], input=code, text=True, check=True)

    @bench.TOOLS
    def test_constant_length_copies_match_wasm_at_every_alignment(self):
        module = bench.Builder(bytes(range(256)) * 16)
        asked = []

        def ask(index, dest, src):
            asked.append((0, struct.pack("<IIQdf", index, dest, src, 0, 0) + bytes(4)))

        for n in (48, 72, 120, 52):
            code = get(0) + get(1) + b"\xa7" + i32(n) + b"\xfc\x0a\x00\x00" + get(1)
            index = module.add(ROOT, I64, [], code) + 1
            for d in range(4):
                for s in range(4):
                    # Overlap in both directions, reading back the whole window.
                    for dest, src in ((d, 8+s), (8+d, s)):
                        ask(index, bench.DATA + dest, bench.DATA + src)
                        ask(0, 0, 0)
            ask(index, EDGE - n, bench.DATA)
            ask(index, bench.DATA, EDGE - n)
            ask(0, 0, 0)
            ask(index, EDGE - n + 4, bench.DATA)
            ask(index, bench.DATA, EDGE - n + 4)
        answers, pages = bench.compare_pages(bench.finish(module), asked)
        self.assertEqual(answers.count("trap"), 8)
        body = "".join(code for name, code in pages.items() if name != "CivvisPlanner.lua")
        for n in (48, 72, 120):
            self.assertIn(f"M.copy{n}(m,", body)
        self.assertNotIn("M.copy52(", body)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_unaligned_moves_keep_neighboring_bytes_and_yield_after_each_block(self):
        memory = Path(__file__).parent / "civ6_control/planner/Memory.lua"
        code = "local M,initial={},1\n" + memory.read_text(encoding="utf-8") + """
        local m, data = M.new(), {}
        for i=1,17000 do data[i]=string.char((i+math.floor(i/256)*17)%256) end
        local bytes=table.concat(data)
        local base=m.limit-#bytes
        for d=8404,8407 do
            for offset=0,3 do
                for _,n in ipairs({15,16,17,31,32,33,4095,4096,4097,4111,4112,4113,8191,8192,8195}) do
                    -- Overlap in the forward direction or copy from below.
                    for _,s in ipairs({d+offset,d+offset-8400}) do
                        if d%4+s%4~=0 then
                            M.step=function() end
                            M.write(m,base,bytes)
                            local ticks=0
                            M.step=function(seat,words)
                                ticks=ticks+1
                                assert(seat==m and words==1024)
                                local edge=ticks*4096
                                assert(M.load8(m,base+d+edge-1)==bytes:byte(s+edge))
                                assert(M.load8(m,base+d+edge)==bytes:byte(d+edge+1))
                            end
                            M.copy(m,base+d,base+s,n)
                            assert(ticks==math.floor(n/4096))
                            M.step=function() end
                            local expected=bytes:sub(1,d)..bytes:sub(s+1,s+n)..bytes:sub(d+n+1)
                            assert(M.read(m,base,#bytes)==expected)
                        end
                    end
                end
            end
        end
        """
        subprocess.run([bench.LUA, "-"], input=code, text=True, check=True)

    @bench.TOOLS
    def test_every_access_and_bulk_instruction(self):
        rng = random.Random(0xCAFE)
        # Exercise both dense growth and a jump past the 256-page boundary
        # against WebAssembly, using the same number of reads and writes.
        self.addCleanup(setattr, bench, "PAGES", bench.PAGES)
        bench.PAGES = (bench.PAGES[0], 264)
        module = bench.Builder(bytes(i % 251 for i in range(4096)))
        window = bench.WINDOW = (1, EDGE - 2)       # neither end at a word
        self.addCleanup(setattr, bench, "WINDOW", (bench.DATA, 4096))
        roots, bulk = [], {}
        for i, name in enumerate(MEMORY):
            ty = {"i32": I32, "i64": I64, "f32": F32, "f64": F64}[name[:3]]
            for hint in range(natural(name) + 1):
                for offset in (0, 40):
                    op = access(0x28 + i, hint, offset)
                    if "load" in name:
                        code = get(0) + op
                        if ty in (F32, F64):        # the data hold no NaN, see below
                            code += b"\xbc" if ty == F32 else b"\xbd"
                        code += b"\xad" if ty in (I32, F32) else b""
                    else:
                        value = {I32: get(1) + b"\xa7", I64: get(1), F32: get(3), F64: get(2)}[ty]
                        code = get(0) + value + op + get(1)
                    roots.append((module.add(ROOT, I64, [], code), hint, offset, natural(name)))
        low, high = get(1) + b"\xa7", get(1) + const(I64, 32) + b"\x88\xa7"
        # What a copy or fill leaves: the words around its first, middle and last bytes.
        half, look = high + i32(1) + b"\x76", b""
        for at in (b"", half + b"\x6a", half + i32(-8) + b"\x6a\x6a", high + b"\x6a", high + i32(-8) + b"\x6a\x6a"):
            look += const(I64, 7) + b"\x89" + get(0) + at + i32(1) + b"\x6b" + i32(-8) + b"\x71" + access(0x29, 3) + b"\x85"
        bulk["copy"] = module.add(ROOT, I64, [], get(0) + low + high + b"\xfc\x0a\x00\x00" + get(1) + look)
        bulk["fill"] = module.add(ROOT, I64, [], get(0) + low + high + b"\xfc\x0b\x00" + get(1) + look)
        bulk["grow"] = module.add(ROOT, I64, [], get(0) + b"\x40\x00\xad")
        bulk["size"] = module.add(ROOT, I64, [], b"\x3f\x00\xad")
        asked = []

        def ask(seat, root, a, b=0, c=0.0, d=0.0):
            asked.append((seat, struct.pack("<IIQdf", root + 1, a, b, c, d) + bytes(4)))

        def accesses(seat, end, rounds):
            for _ in range(rounds):
                for root, hint, offset, size in roots:
                    edge = rng.choice((8, 4096, PAGE, bench.DATA + 64, bench.DATA + 2048, EDGE - PAGE, EDGE, end, end))
                    at = edge + rng.randint(-20, 12)
                    at = min(at, end - (1 << size)) - offset >> hint << hint
                    if at < 0 or bench.REQUEST - 60 < at + offset < bench.REQUEST + 40:
                        continue
                    ask(seat, root, at, rng.getrandbits(64), rng.choice((-1.5, 2.0**-1074, 1e300, -0.0)),
                        rng.choice((0.5, -2.0**-149, 3e38)))

        def moves(seat, end):
            top = bench.DATA + 5000          # above the request
            for _ in range(400):
                n = rng.choice((0, 0, 1, 2, 3, 4, 5, 7, 8, 12, 31, 64, 257, 4109, 20_000))
                to, source = (rng.choice((top + rng.randrange(40), 24 + rng.randrange(8), end - n - rng.randrange(9)))
                              for _ in "ab")
                ask(seat, bulk["copy"], to, source + (n << 32))
                n = rng.choice((0, 0, 1, 2, 3, 4, 5, 7, 8, 9, 63, 4200, 20_000))
                ask(seat, bulk["fill"], rng.choice((top + rng.randrange(40), end - n)), rng.getrandbits(32) + (n << 32))

        # Two seats, in turns. One grows to the most the module allows.
        for seat in (0, 1):
            accesses(seat, EDGE, 2)
            moves(seat, EDGE)
        ask(0, bulk["grow"], 0)
        ask(0, bulk["grow"], 1)
        ask(0, bulk["grow"], bench.PAGES[1])  # over the limit
        ask(0, bulk["grow"], bench.PAGES[1] - 4)
        ask(0, bulk["grow"], 1)
        ask(0, bulk["size"], 0)
        ask(1, bulk["size"], 0)
        grown = bench.PAGES[1] * PAGE
        accesses(0, grown, 4)
        moves(0, grown)
        accesses(1, EDGE, 1)
        asked += [(0, bytes(32) + tail) for tail in (b"", b"\xff", b"\x80\x81", b"abc")]     # requests end anywhere
        # Past the end a bulk instruction traps, and the seat starts afresh.
        for seat, end in ((1, EDGE), (0, grown), (1, EDGE)):
            ask(seat, bulk["fill" if seat else "copy"], end - 3, bench.DATA + (4 << 32))
        ask(1, bulk["copy"], bench.DATA, EDGE - 3 + (4 << 32))
        ask(1, bulk["grow"], 1)
        asked += [(1, bytes(32)), (0, bytes(32))]
        ask(0, bulk["size"], 0)
        answers = bench.compare(bench.finish(module), asked)
        self.assertEqual(answers.count("trap"), 4)
        self.assertEqual(len(answers[-3]), 2 * window[1])


if __name__ == "__main__":
    unittest.main()
