"""A late board copy must let the UI draw without charging for another look."""
from pathlib import Path
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_workshop_planner import LUA  # noqa: E402


@unittest.skipUnless(LUA, "needs Lua 5.1")
class CopyPauses(unittest.TestCase):
    def test_large_moves_can_resume_without_changing_bytes_or_fuel(self):
        src = Path(__file__).parent / "civ6_control/planner"
        runtime = "".join((src / name).read_text(encoding="utf-8")
                          for name in ("Memory.lua", "Runtime.lua"))
        code = """
        local M, initial, maximum, image = {}, 1, 256, {}
        if arg[1]=="scalar" then unpack=nil end
        """ + runtime + """
        local m = M.new()
        assert(M.grow(m,255)==1)
        local pattern = {}
        for i=1,251 do pattern[i]=string.char(i) end
        local bytes = string.rep(table.concat(pattern),4200)
        local function check(d,s,n)
            M.write(m,0,bytes)
            local charged, probes, since = 0, 0, 0
            local function boundary(probe)
                assert(since<=150,"too long without a draw")
                since=0
                if probe then probes=probes+1 else charged=charged+1 end
                coroutine.yield()
            end
            m.fuel, m.yield = 177, boundary
            local thread = coroutine.create(function()
                debug.sethook(function() since=since+1 end,"",10000)
                M.copy(m,d,s,n)
                debug.sethook()
            end)
            repeat
                local ok, err=coroutine.resume(thread)
                assert(ok,err)
            until coroutine.status(thread)=="dead"
            m.yield=nil
            assert(since<=150 and probes>0)
            if n%4==0 then assert(charged==1 and m.fuel==1024)
            else assert(charged==0 and m.fuel==177) end
            local expected=bytes:sub(1,d)..bytes:sub(s+1,s+n)..bytes:sub(d+n+1)
            assert(M.read(m,0,#bytes)==expected)
        end
        check(4,0,959932)
        check(0,4,959932)
        check(0,0,959932)
        for _,n in ipairs({131076,262144,262148,262268,262272}) do check(0,4,n) end
        for n=959929,959931 do check(0,4,n) end
        check(524288,0,524287)
        -- A sparse zero page can be the source, also without a scheduler.
        M.copy(m,4,m.limit-524288,524288)
        assert(M.read(m,4,524288)==string.rep(string.char(0),524288))
        -- Even the first block must stay untouched on a bounds trap.
        local before = M.read(m,0,#bytes)
        m.yield = function() error("yield before trap") end
        for _,p in ipairs({{0,m.limit-524288},{m.limit-524288,0}}) do
            local ok, err = pcall(M.copy,m,p[1],p[2],524289)
            assert(not ok and err:find("out of bounds"))
        end
        m.yield=nil
        assert(M.read(m,0,#bytes)==before)
        """
        for mode in ("unpack", "scalar"):
            with self.subTest(mode=mode):
                subprocess.run([LUA, "-", mode], input=code, text=True, check=True)


if __name__ == "__main__":
    unittest.main()
