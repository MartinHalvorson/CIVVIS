-- ⚠ lupa's Lua 5.1.5 (the local runner) barriers the CLOSURE in
-- lua_setupvalue, not the shared UpVal, so a value written into an upvalue the
-- collector has already marked can be freed while still referenced: the merge
-- 7bd809bdb crashed order_queue_test 6/6 (SIGSEGV/BUS/ABRT/TRAP, varying) right
-- after its agent reload, and heap layout decided which tree crashed (-4f
-- root-caused it, 2026-10-05). A full collection first leaves nothing marked.
-- Harmless under the real lua5.1 CI runs.
do
	local setupvalue = debug.setupvalue
	debug.setupvalue = function(...)
		collectgarbage("collect")
		return setupvalue(...)
	end
end

-- Native turn horizon readback. Loads the shipped agent and exercises its
-- startup and seat survey with a configuration setter that cannot change the
-- already-running game's limit. WorldRankings.lua:1053 reads GetMaxGameTurns.
-- Run: lua5.1 tools/civ6_control/mod/turn_limit_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
-- Keep mocked engine handles rooted, as the host does. Allocating fresh
-- closures on every missing lookup exposes a Lua 5.1 GC use-after-free
-- (reproduced with AddressSanitizer in luaD_precall), unrelated to the turn
-- horizon under test. Do not disable collection or skip the startup checks.
local handle = {}
setmetatable(handle, {
    __index = function() return handle end,
    __call = function() return handle end,
    __newindex = function() end,
})
local function stub() return handle end
setmetatable(_G, { __index = function() return stub() end })
CivvisControlConfig = { MaxTurns = 650, StartAfterTicks = 0, Survey = true }
local configured, native = 250, 250
GameConfiguration = {
    GetMaxTurns = function() return configured end,
    SetMaxTurns = function(n) configured = n end,
    SetTurnLimitType = function() end,
    GetValue = function() return nil end,
}
Game = {
    GetLocalPlayer = function() return 0 end,
    GetCurrentGameTurn = function() return 99 end,
    GetMaxGameTurns = function() return native end,
}
PlayerManager = { GetAliveMajorIDs = function() return { 0, 1 } end }
GameInfo = setmetatable({}, { __index = function()
    return setmetatable({}, { __call = function() return function() return nil end end })
end })
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
local function upvalue(fn, key, replacement)
    for i = 1, 100 do
        local name, value = debug.getupvalue(fn, i)
        if name == nil then break end
        if name == key then
            if replacement ~= nil then debug.setupvalue(fn, i, replacement) end
            return value
        end
    end
    error("missing upvalue " .. key)
end
local start = upvalue(CivvisQueue.onUnitSettled, "ensureStarted")
local survey = upvalue(start, "survey")
local records = {}
upvalue(start, "emit", function(kind, value) records[kind] = value end)
start()
assert(configured == 650, "fixture must reproduce the successful config setter")
assert(records.turn_limit and records.turn_limit.config == 650, "requested configuration stays diagnostic")
assert(records.turn_limit.game == 250, "diagnostic must read the native limit using the shipped API")
assert(records.seat and records.seat.max_turns == 250, "planner seat must use native 250, not requested 650")

native = 300
survey()
assert(records.seat.max_turns == 300, "a later survey must read the current host limit")
native = 0
survey()
assert(records.seat.max_turns == 0, "native zero must not become the configured cap")
Game.GetMaxGameTurns = function() error("unavailable") end
survey()
assert(records.seat.max_turns == -1, "unreadable native limit must stay unknown")
Game.GetMaxGameTurns = function() return nil end
survey()
assert(records.seat.max_turns == -1, "nil native limit must stay unknown")
Game.GetMaxGameTurns = nil
survey()
assert(records.seat.max_turns == -1, "missing native API must stay unknown")

-- The planner keeps major slots by original player id. After a save is
-- loaded the seat survey runs again, including when two players have lost.
assert(records.seat.players == 2, "an older host still reports its live count")
PlayerManager.GetAliveMajorIDs = function() return { 1, 2, 4, 5 } end
PlayerManager.GetWasEverAliveMajors = function() return { {}, {}, {}, {}, {}, {} } end
survey()
assert(records.seat.players == 6, "a reload must keep slots for Russia (4) and Greece (5)")
PlayerManager.GetWasEverAliveMajors = function() return {} end
survey()
assert(records.seat.players == 4, "a partial roster cannot shrink the live count")
PlayerManager.GetWasEverAliveMajors = function() error("unavailable") end
survey()
assert(records.seat.players == 4, "keep the live count if the original roster is unavailable")
PlayerManager.GetAliveMajorIDs = nil
survey()
assert(records.seat.players == -1, "an unreadable roster stays unknown")
print("all native turn limit and seat count checks passed")
