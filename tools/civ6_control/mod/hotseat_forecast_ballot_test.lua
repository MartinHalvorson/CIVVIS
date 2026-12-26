-- A legacy Hot Seat config cannot select rival-specific targets or vote counts.
-- Run: lua5.1 tools/civ6_control/mod/hotseat_forecast_ballot_test.lua
do
	-- See congress_submission_test.lua: lupa's Lua 5.1.5 needs a collection first.
	local setupvalue = debug.setupvalue
	debug.setupvalue = function(...)
		collectgarbage("collect")
		return setupvalue(...)
	end
end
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
    Hotseat = true, HotseatForecastBallot = true, VictoryLane = "science" }
upvalue(tick, "cfg", config)
local hooks = {}
Events = setmetatable({ WorldCongressStage1 = { Add = function(fn) hooks.stage = fn end } },
    { __index = function() return stub() end })
LuaEvents = setmetatable({ CivvisCongressBallot = { Add = function(fn) hooks.popup = fn end } },
    { __index = function() return stub() end })
Automation = { Log = function() end }

-- The targets as the filmed Hot Seat games list them, in this order.
local CLASSES = { "LOC_PROMOTION_CLASS_RECON_NAME", "LOC_PROMOTION_CLASS_MELEE_NAME",
    "LOC_PROMOTION_CLASS_RANGED_NAME" }
local YIELDS = { "LOC_YIELD_PRODUCTION_NAME", "LOC_YIELD_GOLD_NAME", "LOC_YIELD_FAITH_NAME" }
local MINORS = { "LOC_MINOR_CIV_RELIGIOUS_TRAIT_NAME", "LOC_MINOR_CIV_SCIENTIFIC_TRAIT_NAME" }
local DISTRICTS = { "LOC_DISTRICT_CITY_CENTER_NAME", "LOC_DISTRICT_HOLY_SITE_NAME" }

local failures = 0
local function check(name, got, want)
    if got ~= want then
        failures = failures + 1
        print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
    else
        print("ok " .. name)
    end
end
-- The production ballot.
local bank = 300
local costs = { MaxVotes = 20 }
for k = 0, 20 do costs[k] = 2 * (k + 1) * k end
local SESSION = {
    { "WC_RES_BORDER_CONTROL", "PlayerType", { 0, 1, 2, 3 } },
    { "WC_RES_MERCENARY_COMPANIES", "YieldType", YIELDS },
    { "WC_RES_MILITARY_ADVISORY", "UnitPromotionClass", CLASSES },
    { "WC_RES_SOVEREIGNTY", "MinorCivBonusType", MINORS },
    { "WC_RES_URBAN_DEVELOPMENT", "DistrictType", DISTRICTS },
    { "WC_RES_PUBLIC_RELATIONS", "PlayerType", { 0, 1, 2, 3 } },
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
for id = 1, 3 do
    local player = id
    Players[id] = {
        GetStats = function() return {
            GetDiplomaticVictoryPoints = function() return player == 3 and 8 or 4 end,
        } end,
        GetScore = function() return player == 3 and 1000 or 800 end,
        GetFavorEnteringCongress = function() return player == 2 and 90 or 40 end,
    }
end
PlayerManager = { GetAliveMajorIDs = function() return { 0, 1, 2, 3 } end }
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
local function ballot(lane, switch)
    requests = {}
    config.VictoryLane = lane
    config.HotseatForecastBallot = switch
    vote(0)
    local out = {}
    for _, row in ipairs(SESSION) do
        local r = requests[row[1]]
        out[row[1]] = r and (r.option .. "/" .. r.selection .. "x" .. r.votes) or "none"
    end
    return out
end

-- `selection` is zero-based. Player 3 leads on Diplomatic Victory points.
config.HotseatSeats = { 0, 1 }
local ordinary = ballot("science", nil)
check("borders A on ourselves", ordinary.WC_RES_BORDER_CONTROL, "1/0x1")
check("mercenaries B on Production", ordinary.WC_RES_MERCENARY_COMPANIES, "2/0x1")
check("advisory on the first target", ordinary.WC_RES_MILITARY_ADVISORY, "1/0x1")
check("sovereignty on the first target", ordinary.WC_RES_SOVEREIGNTY, "1/0x1")

for _, lane in ipairs({ "science", "religious", "diplomatic", "culture" }) do
    config.LaneCongressRacer = lane ~= "science"
    local expected = ballot(lane, nil)
    local legacy = ballot(lane, true)
    for _, row in ipairs(SESSION) do
        local kind = row[1]
        assert(expected[kind] ~= "none", kind)
        check(lane .. " ignores legacy switch for " .. kind, legacy[kind], expected[kind])
    end
end

if failures > 0 then
    print(string.format("%d FAILED", failures))
    os.exit(1)
end
print("all Hot Seat forecast ballot checks passed")
