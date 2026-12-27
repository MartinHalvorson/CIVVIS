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

-- Run: lua5.1 tools/civ6_control/mod/racer_names_winner_test.lua
-- `racer-names-the-likely-winner` (`RacerNamesLikelyWinner`): a seat racing the
-- Congress that cannot win the Diplomatic Victory resolution gives its free
-- vote to the rival with the most points instead of casting it against them.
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

local RACE = { VictoryLane = "domination", OtherCongressRacer = true, RacerNamesLikelyWinner = true }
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


local ALL = { 0, 1, 2, 3, 4, 5 }
local function likely(change)
    local v = { targets = ALL, leader = 3, points = 8, option = 2, votes = 1, mode = "free",
        ganged = false, config = RACE }
    for key, value in pairs(change or {}) do v[key] = value end
    return CivvisRacerLikelyWinner(v.targets, v.leader, v.points, 0, v.option, v.votes,
        v.mode, v.ganged, v.config)
end
check("the leader's place on the ballot", likely(), 4)
check("a claim stands", likely({ option = 1, mode = "race", votes = 9 }), nil)
check("a bought denial stands", likely({ mode = "deny", votes = 6 }), nil)
check("so does a brace", likely({ mode = "brace" }), nil)
check("not when the rivals vote against the leader", likely({ points = 16, ganged = true }), nil)
check("not when it could end the game", likely({ points = 17 }), nil)
check("never ourselves", likely({ leader = 0 }), nil)
check("a leader the ballot does not offer", likely({ targets = { 0, 1 } }), nil)
check("no rival met", likely({ leader = -1 }), nil)
check("off without the tag", likely({ config = { VictoryLane = "diplomatic" } }), nil)
check("off for a seat that does not race", likely({ config = { VictoryLane = "culture",
    RacerNamesLikelyWinner = true } }), nil)

-- The production ballot: the points resolution and one other.
local bank, lead = 40, 8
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
        GetDiplomaticVictoryPoints = function() return 6 end,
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
local function ballot(armed, favor, points)
    requests, config.RacerNamesLikelyWinner, bank, lead = {}, armed, favor, points
    vote(0)
    local r = requests.WC_RES_DIPLOVICTORY
    return r and (r.option .. "/" .. r.selection .. "x" .. r.votes) or "none"
end
check("without the tag: against the leader", ballot(nil, 40, 8), "2/3x1")
check("with it: for the leader", ballot(true, 40, 8), "1/3x1")
check("a bank that can claim still claims", ballot(true, 400, 8):sub(1, 4), "1/0x")
check("a leader the others vote against", ballot(true, 40, 16), "2/3x1")

if failures > 0 then os.exit(1) end
print("PASS")
