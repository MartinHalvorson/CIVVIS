-- `publicEmpireStats` exports food, production, unit_count and
-- military_unit_count for the local seat (`subjectId == pid`) only, and omits
-- those fogged totals for every foreign rival while keeping public counts.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a"); f:close()
local block = assert(source:match(
    "\tlocal function (publicEmpireStats%(subject, suzerainCounts%).-\n\tend)\n"),
    "publicEmpireStats is no longer where the exporter keeps it")
local env = setmetatable({
    pid = 3, CivvisK = {},
    try = function(fn, fallback)
        local ok, value = pcall(fn)
        if ok then return value end
        return fallback
    end,
    wonderBuildingIndices = {},
    YieldTypes = {FOOD = 0, PRODUCTION = 1},
    GameInfo = {
        Units = {
            [1] = {FormationClass = "FORMATION_CLASS_LAND_COMBAT"},
            [2] = {FormationClass = "FORMATION_CLASS_NAVAL"},
            [3] = {FormationClass = "FORMATION_CLASS_AIR"},
            [4] = {FormationClass = "FORMATION_CLASS_CIVILIAN"},
            [5] = {FormationClass = "FORMATION_CLASS_SUPPORT"},
        },
        WMDs = {},
    },
}, {__index = _G})
local roster = assert(source:match("(function CivvisK%.unitTotals.-\nend)"))
local chunk = assert(loadstring(roster .. "\nlocal function " .. block .. "\nreturn publicEmpireStats"))
setfenv(chunk, env)
local publicEmpireStats = chunk()

local function unitOf(kind)
    return {GetUnitType = function()
        if kind == nil then error("not a valid instance") end
        return kind
    end}
end
local function cityOf(pop, food, prod, forbidYield)
    return {
        GetPopulation = function() return pop end,
        GetYield = function(_, y)
            assert(not forbidYield, "rival city yield must not be read")
            return y == 0 and food or prod
        end,
        GetBuildings = function() return {HasBuilding = function() return false end} end,
    }
end
local function subjectWith(kinds, cities, forbidUnits)
    local units = {}
    for index = 1, #kinds do units[index] = unitOf(kinds[index] or nil) end
    local cityList = cities or {}
    return {
        GetID = function() return 3 end,
        GetCities = function() return {Members = function() return ipairs(cityList) end} end,
        GetWMDs = function() return nil end,
        GetUnits = function()
            assert(not forbidUnits, "rival unit roster must not be walked")
            return {Members = function() return ipairs(units) end}
        end,
    }
end

-- Local seat (pid == 3): food, production, unit_count and military_unit_count cross.
local stats = publicEmpireStats(subjectWith({1, 2, 3, 4, 4, 5}, {cityOf(7, 14, 19)}), nil)
assert(stats.unit_count == 6, "every unit on the local roster is a unit")
assert(stats.military_unit_count == 3,
    "land, naval and air combat formations are the army; civilians and support are not")
assert(stats.city_count == 1 and stats.population == 7)
assert(stats.food == 14 and stats.production == 19)

-- Local seat with no units reports a real nought, not the unread sentinel.
stats = publicEmpireStats(subjectWith({}), nil)
assert(stats.unit_count == 0 and stats.military_unit_count == 0)

-- A local unit that throws on its type is still a unit; only its class is lost.
stats = publicEmpireStats(subjectWith({1, false, 2}), nil)
assert(stats.unit_count == 3, "a unit that will not answer still counts")
assert(stats.military_unit_count == 2)

-- A local roster that cannot be read leaves the sentinel the mirror reads as
-- "no figure", and the rest of the aggregate still crosses.
local unreadable = subjectWith({})
unreadable.GetUnits = function() error("no roster") end
stats = publicEmpireStats(unreadable, {[3] = 2})
assert(stats.unit_count == -1 and stats.military_unit_count == -1)
assert(stats.suzerain_count == 2 and stats.city_count == 0)

-- Foreign rival (subjectId 3 ~= pid 0): food, production, unit_count and
-- military_unit_count are omitted and never read from the host, while public
-- totals (city_count, population, suzerain_count) still cross.
env.pid = 0
stats = publicEmpireStats(
    subjectWith({1, 2, 3}, {cityOf(5, 11, 16, true), cityOf(4, 9, 12, true)}, true),
    {[3] = 2}
)
assert(stats.city_count == 2 and stats.population == 9 and stats.suzerain_count == 2)
assert(stats.food == nil and stats.production == nil, "rival fogged food/production must be omitted")
assert(stats.unit_count == nil and stats.military_unit_count == nil, "rival fogged unit counts must be omitted")

-- Fails closed when pid is unavailable.
env.pid = nil
stats = publicEmpireStats(subjectWith({1}, {cityOf(3, 6, 8, true)}, true), {[3] = 1})
assert(stats.food == nil and stats.production == nil and stats.unit_count == nil and stats.military_unit_count == nil)

-- The spectator counts Wonders for its standings. The embedded planner uses
-- the city's actual building list and never needs that second empire tally.
local totals = assert(source:match("%-%- BEGIN public totals(.-)%-%- END public totals"))
local catalogs, scans = 0, 0
env.GameInfo.Buildings = function()
    catalogs = catalogs + 1
    local rows = {{Index=1, IsWonder=true}, {Index=2}, {Index=3, IsWonder=true}}
    local n = 0
    return function() n = n + 1; return rows[n] end
end
local function reading(embedded, own, broken)
    env.cfg = {SoloEmbedded=embedded}
    env.pid = own and 3 or 0
    local read = assert(loadstring(totals .. "\nreturn publicEmpireStats"))
    setfenv(read, env)
    local city = cityOf(5, 8, 13, not own)
    city.GetBuildings = function()
        return {HasBuilding=function(_, i)
            scans = scans + 1
            if broken then return nil end
            return i == 1
        end}
    end
    return read()(subjectWith({1}, {city}, not own), {[3] = 2})
end
for _, own in ipairs({true, false}) do
    local solo = reading(true, own, false)
    assert(solo.wonder_count == nil and catalogs == 0 and scans == 0)
    assert(solo.population == 5 and solo.city_count == 1 and solo.suzerain_count == 2)
    assert(solo.food == (own and 8 or nil) and solo.production == (own and 13 or nil))
end
assert(reading(false, false, false).wonder_count == 1)
assert(reading(nil, true, false).wonder_count == 1)
assert(catalogs == 2 and scans == 4)
assert(reading(false, false, true).wonder_count == -1)

print("unit count export checks passed")
