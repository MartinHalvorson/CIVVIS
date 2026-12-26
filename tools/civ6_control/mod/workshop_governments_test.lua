-- Zero-anarchy government upgrades of the built subscriber Lua.
-- Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"),
    "expected the Workshop game fixture before its first match")
file:close()
local world, constant, report = assert(loadstring(setup .. "\nreturn world, constant, report"))()
local text = assert(report:match("(local governmentTiers =.-local function chooseGovernment%(id, lane%).-\nend\n)"),
    "expected Governments.lua block inside built CivvisReport.lua")
assert(report:find("ExposedMembers.CivvisRivalsGovernments = civvisGame and chooseGovernment or nil", 1, true))

-- Exact Gathering Storm DebugGameplay.sqlite rows:
--   {Index, GovernmentType, PrereqCivic, Tier, Types.Hash}
local gsRows = {
    {0,  "GOVERNMENT_CHIEFDOM",                  nil,                              nil,     1855162266},
    {1,  "GOVERNMENT_AUTOCRACY",                 "CIVIC_POLITICAL_PHILOSOPHY",     "Tier1", 1163285806},
    {2,  "GOVERNMENT_OLIGARCHY",                 "CIVIC_POLITICAL_PHILOSOPHY",     "Tier1", -1635089126},
    {3,  "GOVERNMENT_CLASSICAL_REPUBLIC",        "CIVIC_POLITICAL_PHILOSOPHY",     "Tier1", 809918684},
    {4,  "GOVERNMENT_MONARCHY",                  "CIVIC_DIVINE_RIGHT",             "Tier2", -644568663},
    {5,  "GOVERNMENT_THEOCRACY",                 "CIVIC_REFORMED_CHURCH",          "Tier2", -2062098032},
    {6,  "GOVERNMENT_MERCHANT_REPUBLIC",         "CIVIC_EXPLORATION",              "Tier2", 1854204056},
    {7,  "GOVERNMENT_FASCISM",                   "CIVIC_TOTALITARIANISM",          "Tier3", 1650225613},
    {8,  "GOVERNMENT_COMMUNISM",                 "CIVIC_CLASS_STRUGGLE",           "Tier3", -1842268724},
    {9,  "GOVERNMENT_DEMOCRACY",                 "CIVIC_SUFFRAGE",                 "Tier3", -2126710697},
    {10, "GOVERNMENT_CORPORATE_LIBERTARIANISM",  "CIVIC_CORPORATE_LIBERTARIANISM", "Tier4", -1044891228},
    {11, "GOVERNMENT_DIGITAL_DEMOCRACY",         "CIVIC_DIGITAL_DEMOCRACY",        "Tier4", -1432636308},
    {12, "GOVERNMENT_SYNTHETIC_TECHNOCRACY",     "CIVIC_SYNTHETIC_TECHNOCRACY",    "Tier4", 1403453710},
}

local function buildGovernments(baseOnly)
    local list, byKey = {}, {}
    for _, spec in ipairs(gsRows) do
        if not (baseOnly and spec[4] == "Tier4") then
            local row = {
                Index = spec[1],
                GovernmentType = spec[2],
                PrereqCivic = spec[3],
                Tier = not baseOnly and spec[4] or nil,
                Hash = spec[5],
            }
            list[#list + 1] = row
            byKey[row.Index], byKey[row.GovernmentType], byKey[row.Hash] = row, row, row
        end
    end
    return setmetatable(byKey, {__call = function()
        local i = 0
        return function() i = i + 1 return list[i] end
    end})
end

local function setOf(names)
    local out = {}
    for _, name in ipairs(names or {}) do out[name] = true end
    return out
end

-- Exercise chooseGovernment(1, lane) against realistic Cache_Lua_IPlayerCulture guards.
local function decide(lane, currentName, unlockedNames, options)
    options = options or {}
    local govs = buildGovernments(options.baseOnly)
    local unlocked = setOf(unlockedNames)
    local anarchy = options.anarchy or {}
    local currentIndex = currentName and assert(govs[currentName], currentName).Index or -1
    local requested, requests = nil, 0
    local culture = {
        GetCurrentGovernment = function()
            if options.unknown then return nil end
            return options.index or currentIndex
        end,
        IsInAnarchy = function() return options.inAnarchy == true end,
        CanChangeGovernmentAtAll = function() return options.canChange ~= false end,
        GovernmentChangeMade = function() return options.changeMade == true end,
        CivicCompletedThisTurn = function() return options.civicDone ~= false end,
        GetCostToUnlockPolicies = function() return options.cost or 0 end,
        IsGovernmentUnlocked = function(_, hash)
            -- Shipped GovernmentScreen.lua:2334 passes government.Hash (never Index).
            assert(type(hash) == "number" and math.abs(hash) > 1000, "IsGovernmentUnlocked requires .Hash, got " .. tostring(hash))
            local row = govs[hash]
            return row ~= nil and unlocked[row.GovernmentType] == true
        end,
        GetAnarchyTurns = function(_, index)
            -- Shipped GovernmentScreen.lua:885-886 passes government.Index (never Hash).
            assert(type(index) == "number" and index >= 0 and index <= 12, "GetAnarchyTurns requires .Index, got " .. tostring(index))
            if options.anarchyThrow then error("anarchy read failed") end
            local row = govs[index]
            return row and (anarchy[row.GovernmentType] or 0) or 0
        end,
        RequestChangeGovernment = function(_, hash)
            -- Shipped GovernmentScreen.lua:912 passes government.Hash (never Index).
            assert(type(hash) == "number" and math.abs(hash) > 1000, "RequestChangeGovernment requires .Hash, got " .. tostring(hash))
            local row = assert(govs[hash], "unknown government hash " .. tostring(hash))
            requests = requests + 1
            requested = row.GovernmentType
            if options.noAnswer then return nil end
            if options.reject then return false end
            if options.sync then currentIndex = row.Index end
            return true
        end,
    }
    if options.missing then culture[options.missing] = nil end
    -- `open` is a civic of the second government that could be studied next.
    culture.HasCivic = constant(false)
    culture.CanProgress = function(_, index) return options.open ~= nil and index == options.open end
    local info = {Governments = options.missing ~= "Governments" and govs or nil,
        Civics = {CIVIC_DIVINE_RIGHT = {Index = 51}, CIVIC_EXPLORATION = {Index = 52}, CIVIC_REFORMED_CHURCH = {Index = 53}}}
    local player = {GetCulture = constant(options.missing ~= "culture" and culture or nil)}
    local game = {}
    if options.missing ~= "IsAllowStrategicCommands" then
        game.IsAllowStrategicCommands = function(id)
            assert(id == 1, "check the rival's permission, not the human's")
            if options.permissionError then error("unavailable") end
            return options.allowed ~= false
        end
    end
    local env = setmetatable({
        Game = game,
        GameInfo = info,
        Players = {[1] = player},
        eligible = constant(options.eligible ~= false),
        civvisGame = true,
        read = function(object, method, fallback, ...)
            if object and object[method] then
                local ok, value = pcall(object[method], object, ...)
                if ok and value ~= nil then return value end
            end
            return fallback
        end,
    }, {__index = _G})
    local run = assert(loadstring(text .. "return chooseGovernment"))
    setfenv(run, env)
    local pending, picked = run()(1, lane)
    assert(requests <= 1, "at most one government request per turn")
    return requested, pending, picked
end

local function expectSwitch(lane, cur, unlocked, want, options)
    local got, pending, picked = decide(lane, cur, unlocked, options)
    assert(got == want, string.format("lane=%s cur=%s: got %s, want %s", tostring(lane), tostring(cur), tostring(got), tostring(want)))
    if want == nil then
        assert(pending == false and picked == nil, "no switch must return pending=false")
    elseif options and (options.reject or options.noAnswer) then
        assert(pending == false and picked == nil, "rejected switch must not report pending")
    elseif options and options.sync then
        assert(pending == false and picked == want, "synchronous switch must clear pending")
    else
        assert(pending == true and picked == want, "asynchronous switch must report pending=true")
    end
end

-- 1. Full Tier 0 -> 1 -> 2 -> 3 -> 4 ladder for all six specialties.
local allT1 = {"GOVERNMENT_CHIEFDOM", "GOVERNMENT_AUTOCRACY", "GOVERNMENT_OLIGARCHY", "GOVERNMENT_CLASSICAL_REPUBLIC"}
local allT2 = {"GOVERNMENT_MONARCHY", "GOVERNMENT_THEOCRACY", "GOVERNMENT_MERCHANT_REPUBLIC"}
local allT3 = {"GOVERNMENT_FASCISM", "GOVERNMENT_COMMUNISM", "GOVERNMENT_DEMOCRACY"}
local allT4 = {"GOVERNMENT_CORPORATE_LIBERTARIANISM", "GOVERNMENT_DIGITAL_DEMOCRACY", "GOVERNMENT_SYNTHETIC_TECHNOCRACY"}
local function merge(...)
    local out = {}
    for _, list in ipairs({...}) do
        for _, v in ipairs(list) do out[#out + 1] = v end
    end
    return out
end

local expectedLadder = {
    moonshot = {"GOVERNMENT_CLASSICAL_REPUBLIC", "GOVERNMENT_MERCHANT_REPUBLIC", "GOVERNMENT_COMMUNISM", "GOVERNMENT_SYNTHETIC_TECHNOCRACY"},
    tourist  = {"GOVERNMENT_CLASSICAL_REPUBLIC", "GOVERNMENT_MERCHANT_REPUBLIC", "GOVERNMENT_DEMOCRACY", "GOVERNMENT_DIGITAL_DEMOCRACY"},
    swing    = {"GOVERNMENT_CLASSICAL_REPUBLIC", "GOVERNMENT_MONARCHY",          "GOVERNMENT_DEMOCRACY", "GOVERNMENT_DIGITAL_DEMOCRACY"},
    holy     = {"GOVERNMENT_CLASSICAL_REPUBLIC", "GOVERNMENT_THEOCRACY",         "GOVERNMENT_COMMUNISM", "GOVERNMENT_DIGITAL_DEMOCRACY"},
    siege    = {"GOVERNMENT_OLIGARCHY",          "GOVERNMENT_MONARCHY",          "GOVERNMENT_FASCISM",   "GOVERNMENT_CORPORATE_LIBERTARIANISM"},
    score    = {"GOVERNMENT_CLASSICAL_REPUBLIC", "GOVERNMENT_MERCHANT_REPUBLIC", "GOVERNMENT_COMMUNISM", "GOVERNMENT_SYNTHETIC_TECHNOCRACY"},
}
for lane, ladder in pairs(expectedLadder) do
    expectSwitch(lane, "GOVERNMENT_CHIEFDOM", allT1, ladder[1])
    expectSwitch(lane, ladder[1], merge(allT1, allT2), ladder[2])
    expectSwitch(lane, ladder[2], merge(allT1, allT2, allT3), ladder[3])
    expectSwitch(lane, ladder[3], merge(allT1, allT2, allT3, allT4), ladder[4])
    -- Already in the peak government: stay put.
    expectSwitch(lane, ladder[4], merge(allT1, allT2, allT3, allT4), nil)
end

-- 2. Same-tier upgrade from suboptimal government (0 anarchy) and monotonic stability.
expectSwitch("moonshot", "GOVERNMENT_OLIGARCHY", allT1, "GOVERNMENT_CLASSICAL_REPUBLIC")
expectSwitch("moonshot", "GOVERNMENT_FASCISM", merge(allT1, allT2, allT3), "GOVERNMENT_COMMUNISM")
expectSwitch("holy", "GOVERNMENT_MONARCHY", merge(allT1, allT2), "GOVERNMENT_THEOCRACY")
expectSwitch("swing", "GOVERNMENT_MERCHANT_REPUBLIC", merge(allT1, allT2), "GOVERNMENT_MONARCHY")
expectSwitch("siege", "GOVERNMENT_CLASSICAL_REPUBLIC", allT1, "GOVERNMENT_OLIGARCHY")
expectSwitch("siege", "GOVERNMENT_DEMOCRACY", merge(allT1, allT2, allT3), "GOVERNMENT_FASCISM")
-- Never switch sideways to a lower-ranked government of the same tier.
expectSwitch("moonshot", "GOVERNMENT_COMMUNISM", merge(allT1, allT2, allT3), nil)
expectSwitch("siege", "GOVERNMENT_FASCISM", merge(allT1, allT2, allT3), nil)


-- 3. Tier 4 specialty penalty protection: never downgrade from optimal Tier 3 into a harmful Tier 4.
expectSwitch("moonshot", "GOVERNMENT_COMMUNISM", {"GOVERNMENT_COMMUNISM", "GOVERNMENT_CORPORATE_LIBERTARIANISM", "GOVERNMENT_DIGITAL_DEMOCRACY"}, nil)
expectSwitch("tourist", "GOVERNMENT_DEMOCRACY", {"GOVERNMENT_DEMOCRACY", "GOVERNMENT_SYNTHETIC_TECHNOCRACY", "GOVERNMENT_CORPORATE_LIBERTARIANISM"}, nil)
expectSwitch("tourist", "GOVERNMENT_COMMUNISM", {"GOVERNMENT_COMMUNISM", "GOVERNMENT_SYNTHETIC_TECHNOCRACY"}, nil)
expectSwitch("siege", "GOVERNMENT_FASCISM", {"GOVERNMENT_FASCISM", "GOVERNMENT_DIGITAL_DEMOCRACY", "GOVERNMENT_SYNTHETIC_TECHNOCRACY"}, nil)
-- But if stuck in Tier 2, a Tier 4 government still beats Tier 2.
expectSwitch("moonshot", "GOVERNMENT_MERCHANT_REPUBLIC", {"GOVERNMENT_MERCHANT_REPUBLIC", "GOVERNMENT_DIGITAL_DEMOCRACY"}, "GOVERNMENT_DIGITAL_DEMOCRACY")
expectSwitch("swing", "GOVERNMENT_DEMOCRACY", {"GOVERNMENT_DEMOCRACY", "GOVERNMENT_SYNTHETIC_TECHNOCRACY"}, "GOVERNMENT_SYNTHETIC_TECHNOCRACY")

-- 4. HARD ZERO-ANARCHY GUARD: never pick any government with GetAnarchyTurns(Index) > 0.
expectSwitch("moonshot", "GOVERNMENT_MONARCHY", merge(allT1, allT2, allT3), "GOVERNMENT_DEMOCRACY",
    {anarchy = {GOVERNMENT_COMMUNISM = 3}})
expectSwitch("moonshot", "GOVERNMENT_FASCISM", merge(allT1, allT2, allT3), nil,
    {anarchy = {GOVERNMENT_COMMUNISM = 3, GOVERNMENT_DEMOCRACY = 3}})
-- If GetAnarchyTurns throws, fail closed (never risk anarchy).
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {anarchyThrow = true})
-- Never request a change while already in Anarchy.
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {inAnarchy = true})

-- 5. Legal change-window guards (GovernmentScreen.lua:589-600,859-873).
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {canChange = false})
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {changeMade = true})
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {civicDone = false})
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {cost = 60})
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {eligible = false})
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {allowed = false})
expectSwitch("moonshot", nil, allT1, nil, {allowed = false})
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {permissionError = true})
-- GovernmentScreen.lua:2250-2255 uses -1 for no government. A failed read
-- or an unknown government cannot open the special initial change window.
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {unknown = true, civicDone = false})
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {index = -2})
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {index = 1000})
-- No active government (e.g. emerging from Anarchy): legal even without civicDone / cost == 0,
-- still obeying the 0-anarchy guard!
expectSwitch("moonshot", nil, allT1, "GOVERNMENT_CLASSICAL_REPUBLIC", {civicDone = false, cost = 60})
expectSwitch("moonshot", nil, allT1, "GOVERNMENT_AUTOCRACY",
    {civicDone = false, cost = 60, anarchy = {GOVERNMENT_CLASSICAL_REPUBLIC = 3}})
-- Async vs sync vs rejected return values.
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, "GOVERNMENT_CLASSICAL_REPUBLIC", {sync = true})
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, "GOVERNMENT_CLASSICAL_REPUBLIC", {reject = true})
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, "GOVERNMENT_CLASSICAL_REPUBLIC", {noAnswer = true})
-- Unknown lane falls back to score.
expectSwitch(nil, "GOVERNMENT_CHIEFDOM", allT1, "GOVERNMENT_CLASSICAL_REPUBLIC")

-- 6. Base Game (RULESET_STANDARD): no .Tier column and no Tier 4 governments.
expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, "GOVERNMENT_CLASSICAL_REPUBLIC", {baseOnly = true})
expectSwitch("moonshot", "GOVERNMENT_CLASSICAL_REPUBLIC", merge(allT1, allT2), "GOVERNMENT_MERCHANT_REPUBLIC", {baseOnly = true})
expectSwitch("moonshot", "GOVERNMENT_MERCHANT_REPUBLIC", merge(allT1, allT2, allT3), "GOVERNMENT_COMMUNISM", {baseOnly = true})
expectSwitch("siege", "GOVERNMENT_CHIEFDOM", allT1, "GOVERNMENT_OLIGARCHY", {baseOnly = true})
expectSwitch("siege", "GOVERNMENT_MONARCHY", merge(allT1, allT2, allT3), "GOVERNMENT_FASCISM", {baseOnly = true})

-- 7. Missing APIs degrade cleanly without error.
for _, missing in ipairs({"culture", "Governments", "GetCurrentGovernment", "IsGovernmentUnlocked",
    "IsAllowStrategicCommands", "GovernmentChangeMade", "GetCostToUnlockPolicies", "IsInAnarchy",
    "CanChangeGovernmentAtAll", "CivicCompletedThisTurn", "GetAnarchyTurns", "RequestChangeGovernment"}) do
    expectSwitch("moonshot", "GOVERNMENT_CHIEFDOM", allT1, nil, {missing = missing})
end

-- 8. Full CivvisRivals.lua integration: government runs BEFORE cards, skips cards
--    when an async government switch is pending, runs cards when sync or unchanged,
--    and isolates errors without blocking cards or cities.
do
    local row = world("moonshot")
    local seq = {}
    row.env.ExposedMembers.CivvisRivalsGovernments = function(id, lane)
        assert(id == 1 and lane == "moonshot")
        seq[#seq + 1] = "gov"
        return true -- async switch pending
    end
    row.env.ExposedMembers.CivvisRivalsCards = function(id)
        seq[#seq + 1] = "cards:" .. id
    end
    row.env.ExposedMembers.CivvisRivalsCities = function(id)
        seq[#seq + 1] = "cities:" .. id
    end
    row:start(0)
    assert(#seq == 0, "never a human player")
    row:start(1)
    assert(#seq == 2 and seq[1] == "gov" and seq[2] == "cities:1",
        "pending async government switch must skip same-tick cards and still direct cities")

    -- When no switch is pending (false / sync), cards run right after government.
    seq = {}
    row.env.ExposedMembers.CivvisRivalsGovernments = function(id, lane)
        assert(id == 1 and lane == "moonshot")
        seq[#seq + 1] = "gov"
        return false
    end
    row:next()
    assert(#seq == 3 and seq[1] == "gov" and seq[2] == "cards:1" and seq[3] == "cities:1",
        "unchanged or synchronous government must run cards right after government")

    -- Fault isolation: an error in choose government records the fault and still runs cards + cities.
    seq = {}
    local said = {}
    row.env.print = function(...) said[#said + 1] = table.concat({...}, " ") end
    row.env.ExposedMembers.CivvisRivalsGovernments = function() error("no such government") end
    row:next()
    assert(#said == 1 and said[1]:find("could not choose government 1", 1, true))
    assert(row.players[1].properties.CivvisRivalsFault1:find("could not choose government", 1, true))
    assert(#seq == 2 and seq[1] == "cards:1" and seq[2] == "cities:1",
        "government error must never block cards or cities")
end

-- 9. Firaxis mode clears ExposedMembers.CivvisRivalsGovernments on report load.
do
    local row = world("firaxis")
    row.env.ExposedMembers.CivvisRivalsGovernments = function() end
    setfenv(assert(loadstring(report, "CivvisReport.lua")), row.env)()
    assert(row.env.ExposedMembers.CivvisRivalsGovernments == nil, "firaxis mode must clear CivvisRivalsGovernments")
    assert(next(row.env.ExposedMembers) == nil)
end

print("ok: zero-anarchy government upgrades (all 6 lanes, 13 GS governments, base game fallback, async card coordination)")
