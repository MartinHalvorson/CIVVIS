"""The planner uses a short repeat to fill its exact memory, including the tail."""
from pathlib import Path
import shutil
import subprocess
import unittest


LUA = shutil.which("lua5.1")


@unittest.skipUnless(LUA, "needs Lua 5.1")
class PlannerZeros(unittest.TestCase):
    memory = Path(__file__).parent / "civ6_control/planner/Memory.lua"

    def test_exact_capacity_with_a_short_repeat(self):
        code = """
        local M, initial, maximum = {}, 1, 512
        local denied = false
        local function globals(m)
            if denied then error("no room for globals") end
            m.g0, m.g1, m.g2 = 42, 1, 0
        end
        local repeat_bytes, limit = string.rep, 0
        string.rep = function(text, count)
            assert(#text * count <= limit, "oversized repeat")
            return repeat_bytes(text, count)
        end
        """ + self.memory.read_text(encoding="utf-8") + """
        -- Include every remainder, one word, and a size near the limit
        -- on results in stock Lua. The spare bytes must stay out of m.
        local sizes = {511,512,513,1023,1024,1025,4095,4096,4097}
        for i=1,65 do sizes[#sizes+1] = i end
        for _, n in ipairs(sizes) do
            limit = math.ceil((n-1)/64)
            local m = M.exact(n)
            assert(m and m.room == n and m.size == 0 and m.limit == 0)
            for j=0,n-1 do assert(m[j] == 0) end
            assert(m[n] == nil and #m == n-1)
        end
        -- Growing the hash part can fail after the array succeeded.
        -- Report a failed allocation, leaving the caller its old table.
        limit = 8
        denied = true
        assert(M.exact(512,true))  -- A new seat gets its globals after collection.
        assert(M.exact(512) == nil)
        denied = false
        assert(M.exact(512) == nil)
        """
        subprocess.run([LUA, "-"], input=code, check=True, text=True)

    def test_clean_up_a_failed_constructor_once(self):
        code = """
        local M, initial, maximum = {}, 1, 512
        local calls = 0
        string.byte = function(_, _, last)
            calls = calls+1
            if last>8192 then error("allocation refused") end
        end
        """ + self.memory.read_text(encoding="utf-8") + """
        local attempts = 0
        function M.sweep(tick)
            attempts = attempts+1
            tick()
        end
        function M.step() end
        local ticks = 0
        local function tick() ticks = ticks+1 end
        local run = arg[1] == "scheduled" and tick or nil
        local a = M.new(run)
        assert(attempts == 1 and calls == 2 and not a.room and a[16383] == 0)
        a[3] = 4
        local b = M.new(run)
        assert(attempts == 1 and calls == 2 and not b.room and b[3] == 0)
        assert(ticks == (run and 1 or 0))
        """
        for mode in ("scheduled", "direct"):
            with self.subTest(mode=mode):
                subprocess.run([LUA, "-", mode], input=code, check=True, text=True)

    def test_cleanup_stops_when_the_host_changes_its_answer(self):
        code = """
        local M, initial, maximum = {}, 1, 512
        local counts, steps = 0, 0
        local mode = arg[1]
        collectgarbage = function(action, work)
            if action == "count" then
                counts = counts + 1
                if counts == 3 then
                    if mode == "denied" then error("no more counts") end
                    if mode == "empty" then return end
                end
                if counts == 2 and mode == "invalid" then return {} end
                return 24000
            end
            if work == 1 then return false end
            steps = steps + 1
            if mode == "stub" then return end
            return true
        end
        string.byte = function(_, _, last)
            if last > 8192 then error("allocation refused") end
        end
        """ + self.memory.read_text(encoding="utf-8") + """
        function M.step() end
        local m = M.new()
        assert(not m.room and m[16383] == 0)
        assert(steps == (mode == "invalid" and 0 or 1))
        """
        for mode in ("denied", "empty", "invalid", "stub"):
            with self.subTest(mode=mode):
                subprocess.run([LUA, "-", mode], input=code, check=True, text=True)

    def test_stock_limit_skips_the_large_allocation(self):
        code = """
        local M, initial, maximum = {}, 1, 512
        local bytes, requested = string.byte, {}
        string.byte = function(s, i, j)
            requested[#requested+1] = j
            if j >= 8192 then error("too many results") end
            return bytes(s, i, j)
        end
        """ + self.memory.read_text(encoding="utf-8") + """
        function M.sweep() error("nothing large to collect") end
        assert(not M.new().room)
        assert(not M.new().room)
        assert(#requested == 1 and requested[1] == 8192)
        """
        subprocess.run([LUA, "-"], input=code, check=True, text=True)

    def test_restricted_collector_keeps_the_original_allocation(self):
        code = """
        local M, initial, maximum = {}, 1, 512
        local rep, asked = string.rep
        string.rep = function(text, count)
            asked = count
            return rep(text, count)
        end
        """ + self.memory.read_text(encoding="utf-8") + """
        for _, mode in ipairs({"missing", "denied", "count-only", "stub"}) do
            if mode == "missing" then
                collectgarbage = nil
            else
                collectgarbage = function(action)
                    if mode == "stub" then return end
                    if mode == "count-only" and action == "count" then return 1 end
                    error("operation disabled")
                end
            end
            asked = nil
            local m = M.exact(512,true)
            assert(m and asked == 511 and m[511] == 0 and m[512] == nil, mode)
        end
        """
        subprocess.run([LUA, "-"], input=code, check=True, text=True)
