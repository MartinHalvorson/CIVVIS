-- ⚠ lupa's Lua 5.1.5 (the local runner) barriers the CLOSURE in
-- lua_setupvalue, not the shared UpVal; a full collection first leaves
-- nothing marked (see congress_claim_denial_test.lua). Harmless under the
-- real lua5.1 CI runs.
do
	local setupvalue = debug.setupvalue
	debug.setupvalue = function(...)
		collectgarbage("collect")
		return setupvalue(...)
	end
end

-- Run: lua5.1 tools/civ6_control/mod/racer_wastes_no_ballot_test.lua
-- `racer-wastes-no-late-ballot` (`RacerWastesNoBallot`): near the Diplomatic
-- Victory a seat racing the Congress votes against itself only from 19 points.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
    return setmetatable({}, {
        __index = function() return stub() end,
        __call = function() return stub() end,
        __newindex = function() end,
    })
end
setmetatable(_G, { __index = function() return stub() end })
assert(pcall(assert(loadfile(here .. "/CivvisControlAgent.lua"))))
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
local tick = upvalue(CivvisQueue.onUiPulse, "tick")
local config = { Play = true, CivvisDecides = false, CounterResolutions = false,
    VictoryLane = "diplomatic" }
upvalue(tick, "cfg", config)
local hooks = {}
Events = setmetatable({ WorldCongressStage1 = { Add = function(fn) hooks.stage = fn end } },
    { __index = function() return stub() end })
LuaEvents = setmetatable({ CivvisCongressBallot = { Add = function(fn) hooks.popup = fn end } },
    { __index = function() return stub() end })
Automation = { Log = function() end }

local TAG = { RacerWastesNoBallot = true }
local failures = 0
local function check(name, got, want)
    if got ~= want then
        failures = failures + 1
        print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
    else
        print("ok " .. name)
    end
end
-- Quick prices: 3n(n-1).
local costs = { MaxVotes = 12 }
for k = 0, 11 do costs[k] = 3 * (k + 1) * k end


-- The brace: B on ourselves for the point it earns when the others vote us down.
check("without the tag from sixteen", CivvisRacerBraces(16, {}), true)
check("or from fourteen after any vote on us", CivvisRacerBraces(14, {}, 3, 0), true)
check("with it not on eighteen", CivvisRacerBraces(18, TAG), false)
check("whatever was cast on us", CivvisRacerBraces(18, TAG, 9, 0), false)
check("but on nineteen", CivvisRacerBraces(19, TAG), true)
check("also after one that carried", CivvisRacerBraces(19, TAG, 9, 1), true)
check("the floor is a setting", CivvisRacerBraces(17,
    { RacerWastesNoBallot = true, DiploRacerBraceFrom = 17 }), true)

-- The production ballot: the points resolution and one other.
local ALL = { 0, 1, 2, 3, 4, 5 }
local bank, lead, own = 40, 8, 6
local SESSION = {
    { "WC_RES_DIPLOVICTORY", "PlayerType", ALL },
    { "WC_RES_LUXURY", "ResourceType", { "LOC_RESOURCE_CITRUS_NAME", "LOC_RESOURCE_COCOA_NAME" } },
}
local wc = {
    GetVotesandFavorCost = function() return costs end,
    GetResolutions = function()
        local list = { Stage = 2147483647 }
        for i, row in ipairs(SESSION) do
            list[i] = { Type = row[1], TargetType = row[2], PossibleTargets = row[3] }
        end
        return list
    end,
}
Game = {
    GetLocalPlayer = function() return 0 end,
    GetCurrentGameTurn = function() return 143 end,
    GetCurrentTurnSegment = function() return "TURNSEG_WORLDCONGRESS_1" end,
    GetWorldCongress = function() return wc end,
}
DB = { MakeHash = function(name) return name end }
Players = { [0] = {
    IsTurnActive = function() return false end,
    GetFavor = function() return bank end,
    GetFavorEnteringCongress = function() return bank end,
    GetStats = function() return {
        GetDiplomaticVictoryPoints = function() return own end,
    } end,
    GetScore = function() return 900 end,
} }
for id = 1, 5 do
    local player = id
    Players[id] = {
        GetStats = function() return {
            GetDiplomaticVictoryPoints = function() return player == 3 and lead or 4 end,
        } end,
        GetScore = function() return player == 3 and 1000 or 800 end,
    }
end
PlayerManager = { GetAliveMajorIDs = function() return { 0, 1, 2, 3, 4, 5 } end }
GameInfo = { Resolutions = {} }
for index, row in ipairs(SESSION) do
    GameInfo.Resolutions[row[1]] = { ResolutionType = row[1], Hash = row[1] }
end
PlayerOperations = {
    PARAM_RESOLUTION_TYPE = "type", PARAM_WORLD_CONGRESS_VOTES = "votes",
    PARAM_RESOLUTION_OPTION = "option", PARAM_RESOLUTION_SELECTION = "selection",
    WORLD_CONGRESS_RESOLUTION_VOTE = "vote", WORLD_CONGRESS_SUBMIT_TURN = "submit",
}
local requests = {}
UI = { RequestPlayerOperation = function(pid, operation, params)
    assert(pid == 0)
    if operation == "vote" then requests[params.type] = params end
end }
tick()
local cast = upvalue(hooks.popup, "castBallot")
local vote = upvalue(cast, "voteWorldCongress")
config.VictoryLane, config.OtherCongressRacer = "domination", true
config.RacerNamesLikelyWinner = true
local function ballot(armed, favor, ours, points)
    requests, config.RacerWastesNoBallot = {}, armed
    bank, own, lead = favor, ours, points
    vote(0)
    local r = requests.WC_RES_DIPLOVICTORY
    return r and (r.option .. "/" .. r.selection .. "x" .. r.votes) or "none"
end
check("on sixteen it votes against itself", ballot(nil, 100, 16, 9), "2/0x1")
check("with the tag it claims", ballot(true, 100, 16, 9), "1/0x6")
check("or, with no Favor, names the likely winner", ballot(true, 5, 16, 9), "1/3x1")
check("and a full bank claims", ballot(true, 500, 16, 9):sub(1, 4), "1/0x")
check("on eighteen it claims too", ballot(true, 500, 18, 9):sub(1, 4), "1/0x")
check("on nineteen it votes against itself", ballot(true, 500, 19, 9), "2/0x1")

if failures > 0 then os.exit(1) end
print("PASS")
