-- The `turn` record's `rival_ai`: what Real Strategy chose for each major
-- (`ExposedMembers.RST.Data`, RealStrategy.lua:51), every 5th turn.
--
-- Operator 2026-12-06: "please get real strategy working correctly so we can
-- playtest this." The seat's `rival_mods` proves only that the mod LOADED;
-- this proves its script is choosing. It must be nil, not an empty object, in
-- a game without the mod (so a stock game's turn records are unchanged), it
-- must never throw into the turn record, and a field the mod did not set is
-- absent, never invented.
--
-- Run: lua5.1 tools/civ6_control/mod/rival_ai_readback_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local body = assert(source:match("\n(CivvisRivalAi = function%(turn%).-\nend;)\n"))
local _, sites = source:gsub("rival_ai = CivvisRivalAi%(turn%),\n%s*major_production = CivvisMajorProduction%(%),", "")
assert(sites == 2, "both turn records carry it: " .. sites)

local alive = { 0, 1, 2 }
local tryErrors = 0
local env = setmetatable({
	try = function(fn, fallback)
		local ok, v = pcall(fn)
		if ok then return v end
		tryErrors = tryErrors + 1
		return fallback
	end,
	PlayerManager = { GetAliveMajorIDs = function() return alive end },
	ExposedMembers = {},
	cfg = { AiFixSeats = "" },
}, { __index = _G })
local chunk = assert(loadstring(body)); setfenv(chunk, env); chunk()
local read = env.CivvisRivalAi

assert(read(10) == nil, "a game without Real Strategy reports nothing")
assert(tryErrors == 0, "missing ExposedMembers.RST must not throw into try/agent_error: " .. tryErrors)
env.ExposedMembers.RST = {}
assert(read(10) == nil, "Real Strategy's UI half alone (no Data) reports nothing")
assert(tryErrors == 0, "missing RST.Data must not throw into try/agent_error: " .. tryErrors)
env.ExposedMembers.RST.Data = {}
assert(read(10) == nil, "an empty table reports nothing: no major was ever refreshed")

env.ExposedMembers.RST.Data = {
	[0] = { ActiveStrategy = "NONE", TurnRefreshStrategy = -1 },
	[1] = { ActiveStrategy = "SCIENCE", TurnRefreshStrategy = 7, Priorities = { 1, 2 } },
	[2] = { ActiveStrategy = 4, TurnRefreshStrategy = "x" },
	[3] = { ActiveStrategy = "CONQUEST", TurnRefreshStrategy = 9 },
}
local got = read(10)
assert(got["1"].strategy == "SCIENCE" and got["1"].refreshed == 7, "a chosen strategy and its turn")
assert(got["1"].Priorities == nil, "only the strategy and its turn go on the wire")
assert(got["0"].strategy == "NONE" and got["0"].refreshed == -1, "the not-yet-chosen state is reported as is")
assert(got["2"].strategy == nil and got["2"].refreshed == nil, "a field of the wrong type is absent")
assert(got["3"] == nil, "a major that is not alive is not reported")
assert(got[1] == nil, "keys are strings, so the wire object never becomes an array")
assert(read(11) == nil and read(12) == nil, "only every 5th turn")
assert(read(nil) == nil, "no turn, no reading")

-- CIVVIS AI fix in the computer seats: each seat's newest plan and the last
-- turn the game asked the mod for one. Our seat keeps no plan of the mod's.
env.ExposedMembers = { CivvisRivalsStatus = function() return "mixed", 9, nil end }
local plans = { [1] = "61:MOON/-,1:OPEN/-", [2] = "1:OPEN/GUARD" }
env.Players = {}
for id = 0, 2 do env.Players[id] = { GetProperty = function(_, key)
	return key == "CivvisRivalsHistory1" and plans[id] or nil
end } end
assert(read(10) == nil, "a game that did not ask for it reports nothing")
env.cfg.AiFixSeats = "1,2"
got = read(10)
assert(got["1"].strategy == "MOON/-" and got["1"].refreshed == 9, "the newest plan, and the last turn asked")
assert(got["2"].strategy == "OPEN/GUARD" and got["0"] == nil, "every seat that plays it, not ours")
assert(got["1"].fault == nil, "no order failed")
local plan = env.Players[1].GetProperty
env.Players[1].GetProperty = function(p, key)
	if key == "CivvisRivalsFault1" then return "74: could not go to war: no diplomacy" end
	return plan(p, key)
end
assert(read(10)["1"].fault == "74: could not go to war: no diplomacy", "an order that failed, and why")
env.Players[1].GetProperty = plan
env.ExposedMembers.CivvisRivalsStatus = nil
assert(read(10)["1"].refreshed == nil, "a copy that does not say when it was asked")
env.cfg.AiFixTrial = true
assert(read(10) == nil, "the published copy's plan is not a trial build's")
env.ExposedMembers.CivvisTrialRivalsStatus = function() return "mixed", 8, nil end
env.Players[1].GetProperty = function(_, key) return key == "CivvisTrialRivalsHistory1" and "5:CAMPUS/EXPAND" or nil end
got = read(10)
assert(got["1"].strategy == "CAMPUS/EXPAND" and got["1"].refreshed == 8 and got["2"] == nil)
env.cfg.AiFixTrial = nil
env.Players[1].GetProperty = env.Players[2].GetProperty
plans = {}
assert(read(10) == nil, "a mod that never planned reports nothing")

env.PlayerManager = { GetAliveMajorIDs = function() error("no player manager") end }
assert(read(15) == nil, "a call that throws reads as no reading")
env.PlayerManager = { GetAliveMajorIDs = function() return alive end }
env.ExposedMembers = setmetatable({}, { __index = function() error("locked") end })
assert(read(15) == nil, "an ExposedMembers that throws reads as no reading")

print("rival ai readback checks passed")
