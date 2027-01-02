"""The text loops written by hand for Lua find what a plain reading finds."""
from collections import Counter
from pathlib import Path
import random
import subprocess
import sys
import tempfile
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
        -- An LF outside the slice, a CR by itself and text after the
        -- first LF must have no effect on where this record ends.
        local lf=part:find("\n",1,true)
        m[out/4],m[out/4+1]=7,7
        X.line_break(m,out,base+from,n)
        assert(answer()==(lf and lf-1))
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
-- A short name in JSON: there is a near miss every few bytes.
for _,near in ipairs({'"a":1,','"go":1,"g":2,','gggggggg','"g'}) do
    local text=near:rep(math.floor(80000/#near))..'"gp"'
    M.write(m,4096,text)
    M.write(m,2048,'"gp"')
    steps=0
    X.memmem(m,out,0,0,4096,#text,2048,4)
    assert(answer()==#text-4 and steps>=80000/4/8, near.." took "..steps.." steps")
end
M.write(m,4096,("x"):rep(80000)..'"needles"')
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

SEARCH = r"""
local m=M.new()
local load32=M.load32
function M.load32(m,a)
    assert(a>=0 and a+4<=m.limit)
    return load32(m,a)
end
local function check(text,key,a,b)
    M.write(m,a,text)
    M.write(m,b,key)
    local at=text:find(key,1,true)
    -- The original scan visits the first aligned word in the last seven
    -- bytes. Only complete 512-word blocks before a hit count. A miss
    -- also charges the final partial block, including a partial word at six.
    local skip=math.max(0,#key-7)
    local first=math.ceil((a+skip)/4)
    local stop=math.floor((a+#text+(#key==6 and 3 or 0))/4)
    local left=math.max(0,stop-first)
    if at then
        local word=math.ceil((a+at-1+skip)/4)
        left=math.floor((word-first)/512)*512
    end
    local saved=M.step
    function M.step(memory,n)
        assert(memory==m and left>0 and n==math.min(512,left)/4)
        left=left-n*4
    end
    m[16],m[17]=7,-1
    X.memmem(m,64,0,0,a,#text,b,#key)
    M.step=saved
    assert(left==0 and m[16]==(at and 1 or 0) and m[17]==(at and at-1 or -1))
end
for _,key in ipairs({'"turn"','aaaaaa','ababab','ababac','a\0\255a\0\255','abcdefg','1234567890',
                     '1234567890a','UNIT_ANTI_TANKS','0123456789abcdefgh','0123456789abcdefghi',
                     'aaaaaaaaaaaaabcdefghijk','abcabcabcabcabcabcabcabc','aaaaabaaaaaaaaaaaaaa'}) do
    -- A complete key just beyond the slice must not turn a miss into a hit.
    local before=key:sub(1,-2)
    M.write(m,4096+#before,key)
    check(before,key,4096,m.limit-#key)
    for offset=0,15 do
        for _,width in ipairs({0,511,512,2040,4090}) do
            local prefix=("?"):rep(width+offset)
            local text=prefix..key..key
            check(text,key,4096,m.limit-#key)
            check(prefix..before,key,4096+offset%4,1024+offset%4)
            check(prefix..key,key,m.limit-#prefix-#key,1024+offset%4)
        end
    end
end
-- At this alignment both ends agree and the middle byte differs.
check("abcdXfghi","abcdefghi",4099,1024)
local key="UNIT_CAVALRY_UPGRADE"
check(("UNIT_CAVALRY_ATTACK"):rep(300)..key,key,4097,1026)
key="WORDabcdefghijklmno"
check(("WORD"):rep(300).."?"..key,key,4096,1025)
-- Two close false hits. A real match can follow the group immediately,
-- including across a boundary between 512-word blocks.
for _,width in ipairs({0,2016,2032,2048}) do
    for i=0,15 do
        check(("?"):rep(width)..("WORD"):rep(8)..("?"):rep(i)..key,key,4096,1027)
    end
end

-- Count reads of the haystack alone. A repeated prefix must not cause
-- the full key to be compared at every word.
local reads
local view=setmetatable({}, {__index=function(_,index)
    if type(index)=="number" and index>=1024 then reads=reads+1 end
    return m[index]
end})
local function miss(text,key,limit)
    M.write(m,4096,text)
    M.write(m,1024,key)
    reads=0
    view[16]=7
    X.memmem(view,64,0,0,4096,#text,1024,#key)
    assert(view[16]==0 and reads>0 and reads<=limit,reads)
end
miss(("?"):rep(8192),key,512)
-- A lone false hit should leave the rest of the scan at full stride.
miss(("?"):rep(12).."WORD"..("?"):rep(8176),key,520)
miss(("WORD"):rep(2048),"WORDabcdefg",2048+4)
miss(("a"):rep(8192),"aaaaaaaaaaaaabcdefghijk",2048)
"""

SKIP = r"""
local m=M.new()
local draw=math.random
math.randomseed(7)
-- The grammar once more, a byte at a time: where a value that begins at `at`
-- ends, or nil. `text` ends where the slice does.
local function skip(text,at)
    local function blank(i) return text:find("[^ \t\r\n]",i) or #text+1 end
    local function str(i)
        while true do
            local c=text:sub(i,i)
            if c=="" or c:byte()<32 then return nil end
            if c=='"' then return i+1 end
            if c=="\\" then
                local e=text:sub(i+1,i+1)
                if e=="u" then
                    if not text:find("^%x%x%x%x",i+2) then return nil end
                    i=i+6
                elseif e~="" and ('"\\/bfnrt'):find(e,1,true) then i=i+2
                else return nil end
            else i=i+1 end
        end
    end
    local value
    local function items(i,close,key)
        i=blank(i)
        if text:sub(i,i)==close then return i+1 end
        while true do
            if key then
                i=blank(i)
                if text:sub(i,i)~='"' then return nil end
                i=str(i+1)
                if not i then return nil end
                i=blank(i)
                if text:sub(i,i)~=":" then return nil end
                i=i+1
            end
            i=value(i)
            if not i then return nil end
            i=blank(i)
            local c=text:sub(i,i)
            if c==close then return i+1 end
            if c~="," then return nil end
            i=i+1
        end
    end
    function value(i)
        i=blank(i)
        local c=text:sub(i,i)
        if c=='"' then return str(i+1) end
        if c=="[" then return items(i+1,"]",false) end
        if c=="{" then return items(i+1,"}",true) end
        for _,w in ipairs{"null","true","false"} do
            if text:sub(i,i+#w-1)==w then return i+#w end
        end
        if c=="-" then i=i+1 c=text:sub(i,i) end
        if c=="0" then i=i+1 if text:find("^%d",i) then return nil end
        elseif c:find("^%d") then i=text:find("%D",i) or #text+1
        else return nil end
        if text:sub(i,i)=="." then
            if not text:find("^%d",i+1) then return nil end
            i=text:find("%D",i+1) or #text+1
        end
        if text:find("^[eE]",i) then
            i=i+1
            if text:find("^[+-]",i) then i=i+1 end
            if not text:find("^%d",i) then return nil end
            i=text:find("%D",i) or #text+1
        end
        return i
    end
    return value(at)
end

local scalars={'0','-0','7','12','-31','105','1.5','-0.25','3e8','4E+2','1.25e-7','1234567','null','true','false',
    '""','"x"','"UNIT_ROCKET"','"a \\"b\\" {[,]}:"','"\\u00e9\\\\"','"\\n\\t\\/"','"é"','"\\uD83D\\ude00"','" "'}
local blanks={'','','','','',' ',' ','\n','\t ','\r\n'}
local function gap() return blanks[draw(#blanks)] end
local function make(depth)
    local kind=draw(depth>0 and 4 or 2)
    if kind<3 then return scalars[draw(#scalars)] end
    local t={}
    for i=1,draw(0,depth>3 and 9 or 5) do
        local v=gap()..make(depth-1)..gap()
        if kind==4 then v=gap()..scalars[draw(16,#scalars)]..gap()..":"..v end
        t[i]=v
    end
    local inner=table.concat(t,",")
    if #t==0 then inner=gap() end
    return kind==3 and "["..inner.."]" or "{"..inner.."}"
end
local tails={',',',"next":1}','}',']','}\n',' ,','','','5','.','e','x','"'}
local spoil={'"','\\','{','}','[',']',',',':','0','1','-','+','.','e','E','n','t','\0','\31','\127','\255',' ','u','/','9','a'}

local original
local function ordinary(memory,self) original=original+1 assert(memory==m) return 4711 end
local ignore=X.ignore_value(ordinary)
local self=256
local right,wrong,rounds=0,0,20000
for round=1,rounds do
    local text=gap()..make(draw(0,round%50==0 and 6 or 3))..tails[draw(#tails)]
    if round%3==0 then
        for _=1,draw(3) do
            local at=draw(math.max(1,#text))
            local new=spoil[draw(#spoil)]
            local how=draw(3)
            text=text:sub(1,at-1)..(how==1 and "" or new)..text:sub(at+(how==2 and 0 or 1))
        end
    end
    local before=('"key":'):sub(1,draw(0,6))
    local base=4096+draw(0,3)
    -- What stands behind the slice must not count.
    M.write(m,base,before..text..(draw(2)==1 and '1234}' or '"}]'))
    m[self/4],m[self/4+1],m[self/4+2]=8,2048,5
    m[self/4+3],m[self/4+4],m[self/4+5],m[self/4+6]=base,#before+#text,#before,128
    original=0
    local want=skip(text,1)
    local got=ignore(m,self)
    assert(m[self/4+3]==base and m[self/4+4]==#before+#text and m[self/4+6]==128)
    if original==1 then
        assert(got==4711 and m[self/4+5]==#before and m[self/4+2]==5)
        -- A number may still go on where the slice ends.
        if want and want<=#text then error(("%q was handed over"):format(text)) end
        if not want then wrong=wrong+1 end
    else
        assert(original==0 and got==0 and m[self/4+2]==0)
        if m[self/4+5]-#before+1~=want then
            error(("%q ends at %s, not %s"):format(text,m[self/4+5]-#before+1,tostring(want)))
        end
        right=right+1
    end
end
assert(right>rounds/2 and wrong>rounds/20,right.." right, "..wrong.." wrong")

-- A long value hands its time back on the way.
local long="["..('{"x":12,"y":-3,"name":"UNIT_WARRIOR"},'):rep(4000).."0]"
M.write(m,4096,long..",")
m[self/4+3],m[self/4+4],m[self/4+5]=4096,#long+1,0
steps=0
assert(ignore(m,self)==0 and m[self/4+5]==#long and steps>=#long/4/8)
"""
UTF8 = r"""
local m=M.new()
local asked=0
local check=X.is_utf8(function(m,a,n) asked=asked+1 return 7 end)
local function says(text) m.sent,m.sent_at=text,4096 return check(m,4096,#text) end
for line in io.lines(arg[1]) do
    local want,hex=line:match("^(%d) (%x*)$")
    local text=hex:gsub("..",function(h) return string.char(tonumber(h,16)) end)
    assert(says(text)==tonumber(want),hex)
    assert(m.sent==false)
end
assert(asked==0)
-- The answer is about this request, and only while it stands in memory.
assert(check(m,4096,3)==7 and asked==1)
m.sent,m.sent_at="abc",4096
assert(check(m,4100,3)==7 and check(m,4096,3)==7 and asked==3)
m.sent,m.sent_at="abc",4096
assert(check(m,4096,2)==7 and asked==4)
"""


def spelled(rng):
    """Text and near misses: every length, the borders of each, cut and swapped."""
    pieces = [b"a", b"\0", b"\x7f", "é".encode(), "ß".encode(), "東".encode(), "🏛".encode(),
              b"\x80", b"\xbf", b"\xc0\xaf", b"\xc1\xbf", b"\xc2\x80", b"\xdf\xbf", b"\xe0\x9f\xbf",
              b"\xe0\xa0\x80", b"\xec\xbf\xbf", b"\xed\x9f\xbf", b"\xed\xa0\x80", b"\xee\x80\x80",
              b"\xf0\x8f\xbf\xbf", b"\xf0\x90\x80\x80", b"\xf4\x8f\xbf\xbf", b"\xf4\x90\x80\x80", b"\xf5\x80\x80\x80",
              b"\xff"]
    for one in pieces:
        for cut in range(len(one) + 1):
            for before in (b"", b"a", "é".encode()):
                for after in (b"", b"a", "é".encode()):
                    yield before + one[:cut] + after
    for _ in range(3000):
        proper = rng.random() < 0.5
        chosen = [p for p in pieces if not proper or is_utf8(p)]
        yield b"".join(rng.choice(chosen) for _ in range(rng.randrange(12)))


def is_utf8(text):
    try:
        text.decode("utf-8")
    except UnicodeDecodeError:
        return False
    return True


class Text(unittest.TestCase):
    def test_the_searches_are_known_by_their_rust_names(self):
        module = bench.Builder(b"")
        searcher = b"_RNvNtNtCsh1FSTMErFKG_6memchr6memmem8searcher"
        rust = {
            searcher + b"21searcher_kind_two_way": (7, "memmem"),
            searcher + b"36searcher_kind_two_way_with_prefilter": (7, "memmem"),
            searcher + b"23prefilter_kind_fallback": (4, None),
            b"_RNvNtNtCshmsjJ8Yu0Qy_6civvis6mirror15embedded_search10link_words": (5, "link_words"),
            b"_RNvNtNtCshmsjJ8Yu0Qy_6civvis6mirror15embedded_search10line_break": (3, "line_break"),
            b"_RNvNtNtCs1_6civvis6mirror15embedded_search10line_break": (4, None),
            b"_RNvNtCs1_6civvis10line_break": (3, None),
            # Three arguments alone cannot tell us what byte LLVM specialized.
            b"_RNvNtCsh1FSTMErFKG_6memchr6memchr6memchr": (3, None),
            b"_RNvNtCs1_6civvis10link_words": (5, None),
        }
        json = b"_RNvMs3_NtCsehjhr8Qwmlj_10serde_json2deINtB5_12DeserializerNtNtB7_4read"
        answers = {
            json + b"7StrReadE12ignore_valueCs5niTRgHkJiV_12civvis_rules": (1, "ignore_value"),
            json + b"7StrReadE14ignore_integerCs5niTRgHkJiV_12civvis_rules": (1, None),
            json + b"9SliceReadE12ignore_valueB7_": (1, None),
            b"_RNvNtCs5niTRgHkJiV_13civvis_orders8embedded7is_utf8": (2, "is_utf8"),
            b"_RNvNtCs5niTRgHkJiV_6civvis8embedded7is_utf8": (2, None),
        }
        known = {}
        for name, (arguments, native) in answers.items():
            i = module.add((I32,) * arguments, I32, [], b"\x41\0")
            module.names[i] = name
            if native:
                known[i] = native
        for name, (arguments, native) in rust.items():
            i = module.add((I32,) * arguments, 0, [], b"")
            module.names[i] = name
            if native:
                known[i] = native
        binary = planner.Module.read(bench.finish(module))
        self.assertEqual(planner.natives(binary), known)
        source = "".join((SOURCE / name).read_text(encoding="utf-8") for name in ("Natives.lua", "Tape.lua"))
        for name in planner.NATIVE:
            first = "ordinary" if name in planner.WRAPPED else "m,"
            self.assertIn(f"function X.{name}({first}", source)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_every_hit_is_the_first_one_and_every_link_the_last(self):
        self.run_lua(CHECK)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_word_search_keeps_the_first_match_and_its_checkpoints(self):
        self.run_lua(SEARCH)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_a_skipped_value_ends_where_the_grammar_says(self):
        self.run_lua(SKIP)

    @unittest.skipUnless(bench.LUA, "needs Lua 5.1")
    def test_a_request_is_utf8_when_python_can_read_it(self):
        texts = list(spelled(random.Random(5)))
        answers = Counter(map(is_utf8, texts))
        self.assertGreater(min(answers[True], answers[False]), 500)
        with tempfile.TemporaryDirectory() as folder:
            cases = Path(folder) / "cases"
            cases.write_text("".join(f"{int(is_utf8(text))} {text.hex()}\n" for text in texts))
            self.run_lua(UTF8.replace("arg[1]", f"{str(cases)!r}"))

    def run_lua(self, check):
        program = SETUP + "".join((SOURCE / name).read_text(encoding="utf-8")
                                  for name in ("Memory.lua", "Natives.lua")) + check
        run = subprocess.run([bench.LUA, "-"], input=program.encode(), capture_output=True)
        self.assertEqual(run.returncode, 0, run.stderr.decode(errors="replace"))


if __name__ == "__main__":
    unittest.main()
