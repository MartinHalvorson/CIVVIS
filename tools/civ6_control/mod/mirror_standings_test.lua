-- Execute the display report with a local, a met and an unmet major.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a"); f:close()
local block = assert(source:match("%-%- BEGIN mirror totals\n(.-)%-%- END mirror totals"))
local function read(fn, fallback)
    local ok, value = pcall(fn)
    if ok then return value end
    return fallback
end
local env = setmetatable({
    CivvisK = {readEra = read}, try = read, cfg = {},
    GameInfo = {Units = {[1] = {FormationClass = "FORMATION_CLASS_AIR"}}},
    Players = {}, PlayerConfigurations = {}, PlayerManager = {},
    YieldTypes = {PRODUCTION = 0, FOOD = 1},
}, {__index = _G})
local chunk = assert(loadstring(block))
setfenv(chunk, env); chunk()
local missing
local function city(index)
    return {
        GetPopulation = function() return 5 end,
        GetYield = function(_, y)
            if y == 1 then return 12 end
            if index == missing then error("unavailable") end
            return index == 1 and 25 or 15.5
        end,
        GetGrowth = function() return {
            GetFoodSurplus = function() return 2 end,
            GetHousing = function() return 4 end,
            GetAmenities = function() return index end,
            GetAmenitiesNeeded = function() return 3 end,
        } end,
        GetCulturalIdentity = function() return {GetLoyaltyPerTurn = function() return -1 end} end,
    }
end
local function roster(items)
    return {Members = function() return ipairs(items) end, GetCount = function() return #items end}
end
local cities = {}
for i = 1, 10 do cities[i] = city(i) end
for id = 0, 2 do
    env.PlayerConfigurations[id] = {GetCivilizationTypeName = function() return "CIVILIZATION_" .. id end}
    env.Players[id] = {
        GetCities = function() return roster(id == 2 and {} or cities) end,
        GetUnits = function() return roster({{GetUnitType = function() return 1 end}}) end,
        GetTreasury = function() return {
            GetGoldYield = function() return 8 end, GetTotalMaintenance = function() return 11 end,
        } end,
    }
end
local public = {city_count = 10, population = 50}
local function report()
    local rows = env.CivvisK.mirrorStandings(2, {2, 1, 0}, {unit_count = 0, military_unit_count = 0},
        {{player = 1, public_stats = public}}, function() return {suzerain_count = 3} end, {})
    assert(#rows == 3)
    return rows[1], rows[2], rows[3]
end
local us, met, unmet = report()
assert(us.production == 0 and us.unit_count == 0 and us.avg_food_surplus == nil)
assert(met.cities == 10 and met.production == 164.5 and met.food == 120 and met.population == 50)
assert(met.avg_food_surplus == 2 and met.avg_housing_surplus == -1 and met.avg_loyalty_per_turn == -1)
assert(met.avg_amenity_surplus == 2.5 and met.p10_amenity_surplus == -1.1)
assert(met.unit_count == 1 and met.military_unit_count == 1)
assert(met.gold_yield == 8 and met.gold_per_turn == -3)
assert(unmet.player == 0 and unmet.production == 164.5 and unmet.suzerain_count == 3)
assert(public.production == nil and public.unit_count == nil, "the rival state must stay fogged")
-- Each rival's assignment lives in the observer record only. Later plans
-- can differ. Reading it must never ask the gameplay script to pick one.
local lineup, properties, memory = "site", {}, {}
env.GameConfiguration = {GetValue = function(key)
    assert(key == "CIVVIS_LINEUP")
    return lineup
end}
env.Game = {GetProperty = function(_, key) return properties[key] end}
for id = 0, 2 do
    env.Players[id].IsHuman = function() return false end
    env.Players[id].GetProperty = function(_, key) return memory[key] end
end
memory.CivvisRivalsMemory1 = "moonshot|tourist|18|27"
properties.CivvisRivalsSite1 = "10=siege,0=foundry,11=swing,1=holy"
env.cfg.AiFixSeats = "0,1,2"
us, met, unmet = report()
assert(us.civvis_opening == nil and met.civvis_opening == "holy" and unmet.civvis_opening == "foundry")
assert(public.civvis_opening == nil and public.hotseat_lane == nil)
env.cfg.AiFixSeats = "0,11"
us, met, unmet = report()
assert(not met.civvis_opening and unmet.civvis_opening == "foundry")
env.cfg.AiFixSeats, env.cfg.AiFixTrial, env.cfg.AiFixRest = "1", true, "0"
memory.CivvisTrialRivalsMemory1 = "jack|swing|70|81"
us, met, unmet = report()
assert(met.civvis_opening == "jack" and unmet.civvis_opening == "foundry")
lineup = "mixed"
us, met, unmet = report()
assert(met.civvis_opening == "jack" and unmet.civvis_opening == "moonshot")
lineup = "forward"
assert(select(2, report()).civvis_opening == "forward")
memory.CivvisTrialRivalsMemory1 = nil
assert(not select(2, report()).civvis_opening, "no assignment yet")
env.cfg = {AiFixSeats = ""}
assert(not select(2, report()).civvis_opening)
env.cfg.AiFixSeats = "1"
env.Players[1].IsHuman = function() return true end
assert(not select(2, report()).civvis_opening)
-- Dev Playtesting has the configured Hot Seat lanes, even for players
-- marked human by the engine. No lane applies to a Firaxis player.
env.cfg = {Hotseat = true, HotseatPersonBoard = true, HotseatSeats = {1},
    VictoryLane = "civvis", HotseatSeatLanes = {["1"] = "science"}}
us, met, unmet = report()
assert(not us.hotseat_lane and met.hotseat_lane == "science" and not unmet.hotseat_lane)
env.cfg.HotseatSeatLanes = {}
assert(select(2, report()).hotseat_lane == "civvis")
env.cfg.HotseatSeat = 2
assert(not select(2, report()).hotseat_lane, "a decision worker only knows its own lane")
env.cfg = {}
for _, row in ipairs({us, met, unmet}) do
    for _, value in pairs(row) do assert(type(value) ~= "table", "no unit or city details") end
end
missing = 4
us, met, unmet = report()
assert(met.production == nil and met.food == 120 and met.unit_count == 1, "never publish a partial sum")
-- Never at a free-for-all Hot Seat table: a seat's log is read as evidence there.
assert(source:find("if eventKind == nil and cfg.SoloEmbedded ~= true and cfg.HotseatFreeForAll ~= true then%s+CivvisK.guard%(function%(%)%s+local rows = CivvisK.mirrorStandings"))
assert(source:find('emit("mirror_standings", { turn = turn, frame = frame or 0, local_player = pid, rows = rows })', 1, true))
print("playtest standings checks passed")
