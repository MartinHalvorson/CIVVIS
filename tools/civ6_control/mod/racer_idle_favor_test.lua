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

-- Run: lua5.1 tools/civ6_control/mod/racer_idle_favor_test.lua
-- `racer-spends-its-idle-favor` (`RacerSpendsIdleFavor`): a seat racing the
-- Congress splits its bank over the ordinary resolutions, and repeats the vote
-- that won a resolution earlier in the game.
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

local RACE = { VictoryLane = "domination", OtherCongressRacer = true, RacerSpendsIdleFavor = true }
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

-- The even share of the bank.
local A, B, DV = { rtype = "WC_RES_LUXURY" }, { rtype = "WC_RES_TRADE_TREATY" }, { rtype = "WC_RES_DIPLOVICTORY" }
local function votes(entries, current, bank, have, cfg, rivals)
    local n, price = CivvisRacerIdleVotes(entries, current, bank, have or 1, costs, cfg or RACE, rivals or 5)
    return n and (n .. " for " .. price) or "as it was"
end
check("two resolutions share 128 Favor", votes({ A, B }, A, 128), "5 for 60")
check("the last one takes what is left", votes({ A, B }, B, 68), "5 for 60")
check("the Diplomatic Victory ballot has had its share", votes({ DV, A, B }, A, 128), "5 for 60")
check("one vote more than there are rivals is enough", votes({ A, B }, A, 900), "6 for 90")
check("four at a small table", votes({ A, B }, A, 900, 1, nil, 2), "4 for 36")
check("a count already as high stands", votes({ A, B }, A, 900, 8), "as it was")
check("an empty bank casts the free vote", votes({ A, B }, A, 11), "as it was")
check("the host's own limit holds", (function()
    local few = { MaxVotes = 3 }
    for k = 0, 11 do few[k] = 3 * (k + 1) * k end
    return CivvisRacerIdleVotes({ A }, A, 900, 1, few, RACE, 5)
end)(), 3)
check("off without the tag", votes({ A, B }, A, 900, 1, { VictoryLane = "diplomatic" }), "as it was")
check("off for a seat that does not race", votes({ A, B }, A, 900, 1,
    { VictoryLane = "culture", RacerSpendsIdleFavor = true }), "as it was")

-- The vote that won before.
local YIELDS = { "LOC_YIELD_GOLD_NAME", "LOC_YIELD_FAITH_NAME", "LOC_YIELD_PRODUCTION_NAME" }
local FAITHS = { "LOC_RELIGION_BUDDHISM", "LOC_RELIGION_CATHOLICISM" }
local own = nil
GameInfo = { Religions = { [7] = { Name = "LOC_RELIGION_CATHOLICISM" } } }
Players = { [0] = { GetReligion = function() return {
    GetReligionTypeCreated = function() return own or -1 end } end } }
local function again(rtype, targets, option, target, cfg)
    local o, s = CivvisRacerLastWinner(rtype, targets, { [rtype] = { option = option, target = target } }, 0, cfg or RACE)
    return o and (o .. "/" .. s) or "own choice"
end
check("the option and target that won", again("WC_RES_MERCENARY_COMPANIES", YIELDS, 2, "LOC_YIELD_PRODUCTION_NAME"), "2/3")
check("a player target comes as a number", again("WC_RES_TRADE_TREATY", { 0, 2, 4 }, 1, "4"), "1/3")
check("a tie names nothing", again("WC_RES_MERCENARY_COMPANIES", YIELDS, 0, "LOC_YIELD_GOLD_NAME"), "own choice")
check("nor does a target no longer offered", again("WC_RES_TRADE_TREATY", { 0, 2 }, 1, "4"), "own choice")
check("no penalty on ourselves", again("WC_RES_TRADE_TREATY", { 0, 2, 4 }, 2, "0"), "own choice")
check("the bonus on ourselves", again("WC_RES_TRADE_TREATY", { 0, 2, 4 }, 1, "0"), "1/1")
check("a kind not voted on before", CivvisRacerLastWinner("WC_RES_LUXURY", YIELDS, {}, 0, RACE), nil)
check("no history at all", CivvisRacerLastWinner("WC_RES_LUXURY", YIELDS, nil, 0, RACE), nil)
check("a rival's faith is not strengthened", again("WC_RES_WORLD_RELIGION", FAITHS, 1, "LOC_RELIGION_BUDDHISM"), "own choice")
check("a rival's faith is condemned", again("WC_RES_WORLD_RELIGION", FAITHS, 2, "LOC_RELIGION_BUDDHISM"), "2/1")
own = 7
check("our own faith is strengthened", again("WC_RES_WORLD_RELIGION", FAITHS, 1, "LOC_RELIGION_CATHOLICISM"), "1/2")
check("our own faith is not condemned", again("WC_RES_WORLD_RELIGION", FAITHS, 2, "LOC_RELIGION_CATHOLICISM"), "own choice")
check("off without its tag", again("WC_RES_MERCENARY_COMPANIES", YIELDS, 1, "LOC_YIELD_GOLD_NAME",
    { VictoryLane = "diplomatic" }), "own choice")

-- The production ballot: 128 Favor, two resolutions no count of the racer's
-- affords under its cap (t101 of the filmed game of 2026-12-26).
local bank = 128
local LUXURIES = { "LOC_RESOURCE_CITRUS_NAME", "LOC_RESOURCE_COCOA_NAME" }
local SESSION = {
    { "WC_RES_LUXURY", "ResourceType", LUXURIES },
    { "WC_RES_TRADE_TREATY", "PlayerType", { 0, 2, 3 } },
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
            GetDiplomaticVictoryPoints = function() return player == 3 and 8 or 4 end,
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
local tally = upvalue(vote, "envoyTally")
config.VictoryLane, config.OtherCongressRacer = "domination", true
local function ballot(armed, last)
    requests, config.RacerSpendsIdleFavor, tally.wc_last_win = {}, armed, last
    vote(0)
    local out = {}
    for _, row in ipairs(SESSION) do
        local r = requests[row[1]]
        out[#out + 1] = r and (r.option .. "/" .. r.selection .. "x" .. r.votes) or "none"
    end
    return table.concat(out, " ")
end
local HISTORY = { WC_RES_LUXURY = { option = 1, target = "LOC_RESOURCE_COCOA_NAME" },
    WC_RES_TRADE_TREATY = { option = 2, target = "3" } }
check("without the tag: a free vote each", ballot(nil, HISTORY), "1/0x1 1/0x1")
check("with it: the bank is split", ballot(true, nil), "1/0x5 1/0x5")
check("and what won before is voted for again", ballot(true, HISTORY), "1/1x5 2/2x5")

if failures > 0 then os.exit(1) end
print("PASS")
