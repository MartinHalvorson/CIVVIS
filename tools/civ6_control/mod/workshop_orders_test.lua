-- What the game script does in a rival's name with what that rival owns: envoys, the pantheon, land, and the walks of its
-- preachers and explorers (Work.lua). Each at the price a player pays, and nothing when it cannot be done.
-- Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"), "expected the Workshop game fixture before its first match")
file:close()
local script = assert(loadstring(setup .. "\nreturn script"))()
local function part(pattern) return assert(script:match(pattern), pattern) end
local function constant(value) return function() return value end end
local function rows(key, list)
    local out = setmetatable({}, {__call = function() local i = 0 return function() i = i + 1 return list[i] end end})
    for i, row in ipairs(list) do
        row.Index = i - 1 -- the first row of a table has the number 0, as in the game
        out[i - 1] = row
        if row[key] then out[row[key]] = row end
    end
    return out
end


-- The pantheon. `land`: tiles as {feature=, terrain=, resource=, owner=} round the city.
do
local info = {
    GlobalParameters = {RELIGION_PANTHEON_MIN_FAITH = {Value = "25"}}, GameSpeeds = {[7] = {CostMultiplier = 50}, [8] = {CostMultiplier = 100}},
    Features = rows("FeatureType", {{FeatureType = "FEATURE_MARSH"}, {FeatureType = "FEATURE_JUNGLE"}}),
    Terrains = rows("TerrainType", {{TerrainType = "TERRAIN_PLAINS"}, {TerrainType = "TERRAIN_DESERT"}, {TerrainType = "TERRAIN_TUNDRA_HILLS"}}),
    Resources = rows("ResourceType", {{ResourceType = "RESOURCE_DEER"}, {ResourceType = "RESOURCE_IRON", ResourceClassType = "RESOURCECLASS_STRATEGIC", PrereqTech = "TECH_BRONZE_WORKING"}}),
    Technologies = {TECH_BRONZE_WORKING = {Index = 0}},
    Improvement_ValidResources = rows("Row", {{ResourceType = "RESOURCE_DEER", ImprovementType = "IMPROVEMENT_CAMP"}, {ResourceType = "RESOURCE_IRON", ImprovementType = "IMPROVEMENT_MINE"}}),
    Beliefs = rows("BeliefType", {{BeliefType = "BELIEF_RELIGIOUS_SETTLEMENTS"}, {BeliefType = "BELIEF_FERTILITY_RITES"}, {BeliefType = "BELIEF_LADY_OF_THE_REEDS_AND_MARSHES"},
        {BeliefType = "BELIEF_GODDESS_OF_THE_HUNT"}, {BeliefType = "BELIEF_GOD_OF_CRAFTSMEN"}, {BeliefType = "BELIEF_DESERT_FOLKLORE"}, {BeliefType = "BELIEF_GOD_OF_THE_FORGE"}}),
}
for _, row in ipairs({"RELIGIOUS_SETTLEMENTS", "FERTILITY_RITES", "LADY_OF_THE_REEDS_AND_MARSHES", "GODDESS_OF_THE_HUNT", "GOD_OF_CRAFTSMEN",
    "DESERT_FOLKLORE", "GOD_OF_THE_FORGE"}) do info.Beliefs["BELIEF_" .. row].BeliefClassType = "BELIEF_CLASS_PANTHEON" end
local found = part("(local function foundPantheon%(player, lane%).-\nend\n)")
local function pantheon(faith, land, more)
    more = more or {}
    local plots, chosen = {}, nil
    for i, tile in ipairs(land or {}) do
        local function of(tab, name) return name and tab[name].Index or -1 end
        plots[i] = {GetIndex = constant(i), GetX = constant(i), GetY = constant(0), GetOwner = constant(tile.owner or 1),
            GetFeatureType = constant(of(info.Features, tile.feature)),
            GetTerrainType = constant(of(info.Terrains, tile.terrain or "TERRAIN_PLAINS")), GetResourceType = constant(of(info.Resources, tile.resource))}
    end
    local player = {GetID = constant(1),
        GetReligion = constant({GetPantheon = constant(more.has or -1), CanCreatePantheon = constant(not more.barred), GetFaithBalance = constant(faith)}),
        GetTechs = constant({HasTech = constant(more.iron == true)}),
        GetCulture = constant({HasCivic = constant(more.civic ~= false)}),
        GetResources = constant({IsResourceVisible = function(_, hash) return more.visible ~= false and hash ~= nil end}),
        GetCities = constant({GetCount = constant(1), Members = function() return ipairs({{GetX = constant(0), GetY = constant(0)}}) end})}
    local sight = more.hidden and {[1] = {IsRevealed = function(_, x) return not more.hidden[x] end}} or nil
    local env = setmetatable({GameInfo = info, PlayersVisibility = sight,
        Game = {GetReligion = function()
            assert(not more.has, "nothing is asked of the game while the rival has its pantheon")
            return {IsInSomePantheon = function(_, index) return more.taken ~= nil and info.Beliefs[index].BeliefType == "BELIEF_" .. more.taken end,
                FoundPantheon = function(_, id, index) assert(id == 1 and not chosen) chosen = info.Beliefs[index].BeliefType:sub(8) end}
        end},
        GameConfiguration = {GetGameSpeedType = constant(more.speed or 7)},
        Map = {GetPlotXYWithRangeCheck = function(_, _, dx, dy, reach) assert(reach == 3) return plots[(dx + 3) * 7 + dy + 4] end}}, {__index = _G})
    setfenv(assert(loadstring(found .. "return foundPantheon")), env)()(player, more.lane or "moonshot")
    return chosen
end
assert(pantheon(13) == "RELIGIOUS_SETTLEMENTS", "a free Settler")
assert(pantheon(12) == nil and pantheon(24, nil, {speed = 8}) == nil and pantheon(25, nil, {speed = 8}), "at the usual price for the game's speed")
assert(pantheon(50, nil, {has = 3}) == nil and pantheon(50, nil, {barred = true}) == nil)
local FREE = {taken = "RELIGIOUS_SETTLEMENTS"}
assert(pantheon(13, nil, FREE) == "FERTILITY_RITES", "nobody else's")
-- A mod can keep a stock belief and take it out of the pantheons (Create Pantheon does with all of them).
info.Beliefs.BELIEF_RELIGIOUS_SETTLEMENTS.BeliefClassType = "BELIEF_CLASS_CP_DISABLED"
assert(pantheon(13) == "FERTILITY_RITES", "none that a mod has switched off")
info.Beliefs.BELIEF_RELIGIOUS_SETTLEMENTS.BeliefClassType = "BELIEF_CLASS_PANTHEON"
local function tiles(count, what) local list = {} for i = 1, count do list[i] = what end return list end
assert(pantheon(13, tiles(3, {feature = "FEATURE_MARSH"}), FREE) == "LADY_OF_THE_REEDS_AND_MARSHES")
assert(pantheon(13, tiles(3, {feature = "FEATURE_MARSH", owner = -1}), FREE) == "LADY_OF_THE_REEDS_AND_MARSHES", "nobody's land will be its own")
assert(pantheon(13, tiles(3, {feature = "FEATURE_MARSH", owner = -1}), {taken = "RELIGIOUS_SETTLEMENTS", hidden = {[1] = true, [2] = true, [3] = true}}) == "FERTILITY_RITES",
    "unrevealed unowned marshes stay hidden under fog")
assert(pantheon(13, tiles(3, {feature = "FEATURE_MARSH", owner = 2}), FREE) == "FERTILITY_RITES", "somebody else's land does not count")
assert(pantheon(13, tiles(3, {resource = "RESOURCE_DEER"}), FREE) == "GODDESS_OF_THE_HUNT")
info.Resources.RESOURCE_DEER.Hash = -77
assert(pantheon(13, tiles(3, {resource = "RESOURCE_DEER"}), {taken = "RELIGIOUS_SETTLEMENTS", visible = false}) == "FERTILITY_RITES",
    "a game-mode-disabled resource does not count")
info.Civics = {CIVIC_NATURAL_HISTORY = {Index = 0}}
info.Resources.RESOURCE_DEER.PrereqCivic = "CIVIC_NATURAL_HISTORY"
assert(pantheon(13, tiles(3, {resource = "RESOURCE_DEER"}), {taken = "RELIGIOUS_SETTLEMENTS", civic = false}) == "FERTILITY_RITES",
    "a civic-gated resource waits for its civic")
assert(pantheon(13, tiles(3, {resource = "RESOURCE_DEER"}), {taken = "RELIGIOUS_SETTLEMENTS", civic = true}) == "GODDESS_OF_THE_HUNT")
info.Resources.RESOURCE_DEER.PrereqCivic, info.Resources.RESOURCE_DEER.Hash, info.Civics = nil, nil, nil
-- It does not know of iron before Bronze Working, and two tiles for a city are all that count.
local ores = tiles(6, {resource = "RESOURCE_IRON"})
assert(pantheon(13, ores, {taken = "RELIGIOUS_SETTLEMENTS"}) == "FERTILITY_RITES")
assert(pantheon(13, ores, {taken = "FERTILITY_RITES", iron = true}) == "RELIGIOUS_SETTLEMENTS")
-- Faith from the desert counts for a rival that plays for its religion.
local sands = tiles(16, {terrain = "TERRAIN_DESERT"})
sands[1], sands[2] = {feature = "FEATURE_MARSH", terrain = "TERRAIN_DESERT"}, {feature = "FEATURE_MARSH", terrain = "TERRAIN_DESERT"}
assert(pantheon(13, sands, {taken = "RELIGIOUS_SETTLEMENTS"}) == "FERTILITY_RITES")
assert(pantheon(13, sands, {taken = "FERTILITY_RITES", lane = "holy"}) == "RELIGIOUS_SETTLEMENTS")
end


-- The walks. A strip of plains; `walls` are tiles nobody enters. A unit that stands nowhere (the game keeps those) is left alone.
do
local walks = part("(local function stepCost%(from, to%).-\nlocal function walk%(unit, steps, sure%).-\nend\n)")
local function walkers(lead, job, spec, walls)
    local plots = {}
    for x = 0, 9 do
        plots[x] = {GetX = constant(x), GetY = constant(0), GetMovementCost = constant(1), GetRouteType = constant(-1), IsRoutePillaged = constant(false),
            IsRiverCrossingToPlot = constant(false), IsWater = constant(false), IsCity = constant(false)}
    end
    local unit = {x = spec.x, moves = spec.moves or 2, finished = false}
    unit.GetX, unit.GetY = function() return unit.x end, constant(0)
    unit.GetOwner, unit.GetMaxMoves, unit.HasMovedIntoZOC = constant(1), constant(spec.moves or 2), constant(false)
    unit.GetMovesRemaining = function() return unit.moves end
    unit.ChangeMovesRemaining = function(_, change) unit.moves = unit.moves + change end
    local player = {GetID = constant(1), GetUnits = constant({FindID = function(_, id) return id == 5 and unit or nil end})}
    local env = setmetatable({GameInfo = {Routes = {}}, GlobalParameters = {MOVEMENT_RIVER_COST = 2}, Units = {GetUnitsInPlot = constant({})},
        Map = {GetPlot = function(x) return plots[x] end, GetPlotByIndex = function(x) return plots[x] end},
        UnitManager = {MoveUnit = function(_, x) if x ~= walls then unit.x, unit.moves = x, 0 end end, FinishMoves = function() unit.moves, unit.finished = 0, true end},
        ExposedMembers = {CivvisRivalsPreach = constant({job}), CivvisRivalsExplore = constant({job})}}, {__index = _G})
    setfenv(assert(loadstring(walks .. part("(local function " .. lead .. "%(player%).-\nend\n)") .. "return " .. lead)), env)()(player)
    return unit
end
end

-- One thing after the other: a tile is bought for what the cities were told, and explorers take the preachers that rest.
local last = 0
for _, what in ipairs({"direct cities",
    "found a pantheon",
    "lead Settlers",
    "put Builders to work",
}) do
    local at = assert(script:find('order(player, turn, "' .. what .. '"', 1, true), what)
    assert(at > last, what)
    last = at
end
print("workshop_orders_test: ok")
