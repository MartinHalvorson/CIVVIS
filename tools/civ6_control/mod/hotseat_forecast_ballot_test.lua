-- `CivvisHotseatForecast`: at a Hot Seat table against RHAI v5 the ballot
-- names what RHAI usually votes for, and nothing about the votes cast now.
--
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
local WORKS = { "LOC_GREAT_WORK_OBJECT_WRITING_NAME", "LOC_GREAT_WORK_OBJECT_SCULPTURE_NAME" }
local PLANTS = { "LOC_BUILDING_POWER_PLANT_EXPANSION2_NAME", "LOC_BUILDING_COAL_POWER_PLANT_NAME" }
local PEOPLE = { "LOC_GREAT_PERSON_CLASS_GENERAL_NAME", "LOC_GREAT_PERSON_CLASS_SCIENTIST_NAME" }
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
local table_ = { Hotseat = true, HotseatForecastBallot = true, VictoryLane = "science" }
local function pick(rtype, targets, cfg, option, leader)
    local o, s = CivvisHotseatForecast(rtype, targets, cfg or table_, option or 1, leader)
    return tostring(o) .. "/" .. tostring(s)
end

-- The pure choice.
check("mercenaries: A on Faith", pick("WC_RES_MERCENARY_COMPANIES", YIELDS, nil, 2), "1/3")
check("advisory: A on Melee", pick("WC_RES_MILITARY_ADVISORY", CLASSES), "1/2")
check("sovereignty: B on Scientific", pick("WC_RES_SOVEREIGNTY", MINORS), "2/2")
check("heritage: B on Sculpture", pick("WC_RES_HERITAGE_ORG", WORKS), "2/2")
check("energy: B on Coal", pick("WC_RES_GLOBAL_ENERGY_TREATY", PLANTS), "2/2")
check("borders: B on the points leader", pick("WC_RES_BORDER_CONTROL", { 0, 1, 2, 3 }, nil, 1, 3), "2/4")
check("borders: a leader not on the ballot leaves it",
    pick("WC_RES_BORDER_CONTROL", { 0, 1, 2 }, nil, 1, 3), "nil/nil")
check("borders: no leader leaves it", pick("WC_RES_BORDER_CONTROL", { 0, 1 }, nil, 1, nil), "nil/nil")
check("borders: B on a culture threat stands",
    pick("WC_RES_BORDER_CONTROL", { 0, 1, 2, 3 }, nil, 2, 3), "nil/nil")
check("heritage: a Culture seat keeps its Tourism", pick("WC_RES_HERITAGE_ORG", WORKS,
    { Hotseat = true, HotseatForecastBallot = true, VictoryLane = "culture" }), "nil/nil")
check("a target not offered leaves the ballot",
    pick("WC_RES_MERCENARY_COMPANIES", { "LOC_YIELD_GOLD_NAME" }), "nil/nil")
check("no targets leaves the ballot", pick("WC_RES_SOVEREIGNTY", nil), "nil/nil")
for _, rtype in ipairs({ "WC_RES_PATRONAGE", "WC_RES_URBAN_DEVELOPMENT", "WC_RES_DIPLOVICTORY",
        "WC_RES_TRADE_TREATY", "WC_RES_LUXURY" }) do
    check(rtype .. " is left alone", pick(rtype, PEOPLE, nil, 1, 3), "nil/nil")
end
check("not at a single-player table", pick("WC_RES_MERCENARY_COMPANIES", YIELDS,
    { HotseatForecastBallot = true }), "nil/nil")
check("not without its switch", pick("WC_RES_MERCENARY_COMPANIES", YIELDS, { Hotseat = true }), "nil/nil")
check("not without a config", tostring(CivvisHotseatForecast("WC_RES_MERCENARY_COMPANIES", YIELDS)), "nil")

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
local seat = ballot("science", true)
check("ballot: borders B on player 3", seat.WC_RES_BORDER_CONTROL, "2/3x1")
check("ballot: mercenaries A on Faith", seat.WC_RES_MERCENARY_COMPANIES, "1/2x1")
check("ballot: advisory A on Melee", seat.WC_RES_MILITARY_ADVISORY, "1/1x1")
check("ballot: sovereignty B on Scientific", seat.WC_RES_SOVEREIGNTY, "2/1x1")
check("ballot: urban development as before", seat.WC_RES_URBAN_DEVELOPMENT, "1/0x1")

-- Off, the seat votes as it did.
local off = ballot("science", nil)
check("off: borders A on ourselves", off.WC_RES_BORDER_CONTROL, "1/0x1")
check("off: mercenaries B on Production", off.WC_RES_MERCENARY_COMPANIES, "2/0x1")
check("off: advisory on the first target", off.WC_RES_MILITARY_ADVISORY, "1/0x1")
check("off: sovereignty on the first target", off.WC_RES_SOVEREIGNTY, "1/0x1")

-- A seat racing the Congress buys its own count of votes for the same choice.
config.LaneCongressRacer = true
local racer = ballot("religious", true)
check("racer: borders B on player 3 with two votes", racer.WC_RES_BORDER_CONTROL, "2/3x2")
check("racer: mercenaries A on Faith with two votes", racer.WC_RES_MERCENARY_COMPANIES, "1/2x2")
check("racer: advisory A on Melee with three votes", racer.WC_RES_MILITARY_ADVISORY, "1/1x3")
check("racer: sovereignty B on Scientific with four votes", racer.WC_RES_SOVEREIGNTY, "2/1x4")

if failures > 0 then
    print(string.format("%d FAILED", failures))
    os.exit(1)
end
print("all Hot Seat forecast ballot checks passed")
