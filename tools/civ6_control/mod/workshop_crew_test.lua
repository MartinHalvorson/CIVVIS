-- What the built subscriber Lua has a rival's idle Builders do: the interface half that picks
-- (Crew.lua) and the game half that does it (Work.lua), on a strip of tiles.
-- Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"),
    "expected the Workshop game fixture before its first match")
file:close()
local script, report = assert(loadstring(setup .. "\nreturn script, report"))()
local picks = assert(report:match("(local improvements\nlocal function improvable.-function crewOrders%(id, ready, denied%).-\nend\nend\n)"))
local reads = assert(report:match("(local function read%(.-\nend\n)")) .. (report:match("(local function behind%(player%).-\nend\n)") or "")
local does = assert(script:match('(local function stepCost%(from, to%).-\nlocal workKey, denied = "[%w]+", {}\nlocal function putToWork%(player%).-\nend\n)'))
assert(report:find("ExposedMembers.CivvisRivalsCrew = crewOrders", 1, true))
assert(script:find('order(player, turn, "put Builders to work", putToWork, player)', 1, true))
assert(report:find('"GetProperty", nil, ' .. does:match('workKey, denied = ("[%w]+")'), 1, true), "both halves count under one name")

local function constant(value) return function() return value end end
local function rows(key, list)
    local out = setmetatable({}, {__call = function() local i = 0 return function() i = i + 1 return list[i] end end})
    for i, row in ipairs(list) do
        row.Index, row.Hash = i - 1, -7 * i -- the first row of a table has the number 0, as in the game
        out[i - 1], out[row[key]], out[row.Hash] = row, row, row
    end
    return out
end
local info = {
    Units = rows("UnitType", {{UnitType = "UNIT_BUILDER", Combat = 0, RangedCombat = 0, FormationClass = "FORMATION_CLASS_CIVILIAN", Domain = "DOMAIN_LAND"},
        {UnitType = "UNIT_WARRIOR", Combat = 20, RangedCombat = 0, FormationClass = "FORMATION_CLASS_LAND_COMBAT", Domain = "DOMAIN_LAND"},
        {UnitType = "UNIT_SCOUT", Combat = 10, RangedCombat = 0, FormationClass = "FORMATION_CLASS_LAND_COMBAT", Domain = "DOMAIN_LAND", PromotionClass = "PROMOTION_CLASS_RECON"}}),
    Improvements = rows("ImprovementType", {{ImprovementType = "IMPROVEMENT_FARM", Buildable = true},
        {ImprovementType = "IMPROVEMENT_MINE", Buildable = true, PrereqTech = "TECH_MINING"},
        {ImprovementType = "IMPROVEMENT_LUMBER_MILL", Buildable = true, PrereqTech = "TECH_MACHINERY"},
        {ImprovementType = "IMPROVEMENT_PLANTATION", Buildable = true, PrereqTech = "TECH_IRRIGATION"},
        {ImprovementType = "IMPROVEMENT_OIL_WELL", Buildable = false}, {ImprovementType = "IMPROVEMENT_FORT", Buildable = true}}),
    -- An Oil Well is a Builder's work though the table has it as not buildable. A Fort is not.
    Improvement_ValidBuildUnits = rows("Row", {{Row = 1, ImprovementType = "IMPROVEMENT_FARM", UnitType = "UNIT_BUILDER"},
        {Row = 2, ImprovementType = "IMPROVEMENT_MINE", UnitType = "UNIT_BUILDER"},
        {Row = 3, ImprovementType = "IMPROVEMENT_LUMBER_MILL", UnitType = "UNIT_BUILDER"},
        {Row = 4, ImprovementType = "IMPROVEMENT_PLANTATION", UnitType = "UNIT_BUILDER"},
        {Row = 5, ImprovementType = "IMPROVEMENT_OIL_WELL", UnitType = "UNIT_BUILDER"},
        {Row = 6, ImprovementType = "IMPROVEMENT_FORT", UnitType = "UNIT_MILITARY_ENGINEER"}}),
    Improvement_ValidTerrains = rows("Row", {{Row = 1, ImprovementType = "IMPROVEMENT_FARM", TerrainType = "TERRAIN_PLAINS"},
        {Row = 2, ImprovementType = "IMPROVEMENT_MINE", TerrainType = "TERRAIN_HILLS"}}),
    Improvement_ValidFeatures = rows("Row", {{Row = 1, ImprovementType = "IMPROVEMENT_LUMBER_MILL", FeatureType = "FEATURE_FOREST"}}),
    Improvement_ValidResources = rows("Row", {{Row = 1, ImprovementType = "IMPROVEMENT_PLANTATION", ResourceType = "RESOURCE_SILK", MustRemoveFeature = false},
        {Row = 2, ImprovementType = "IMPROVEMENT_PLANTATION", ResourceType = "RESOURCE_BANANAS", MustRemoveFeature = true},
        {Row = 3, ImprovementType = "IMPROVEMENT_OIL_WELL", ResourceType = "RESOURCE_OIL", MustRemoveFeature = false},
        {Row = 4, ImprovementType = "IMPROVEMENT_FORT", ResourceType = "RESOURCE_IRON", MustRemoveFeature = false}}),
    Resources = rows("ResourceType", {{ResourceType = "RESOURCE_SILK", ResourceClassType = "RESOURCECLASS_LUXURY"},
        {ResourceType = "RESOURCE_BANANAS", ResourceClassType = "RESOURCECLASS_BONUS"},
        {ResourceType = "RESOURCE_OIL", ResourceClassType = "RESOURCECLASS_STRATEGIC"},
        {ResourceType = "RESOURCE_IRON", ResourceClassType = "RESOURCECLASS_STRATEGIC"}}),
    Terrains = rows("TerrainType", {{TerrainType = "TERRAIN_PLAINS"}, {TerrainType = "TERRAIN_HILLS"}, {TerrainType = "TERRAIN_DESERT"}}),
    Features = rows("FeatureType", {{FeatureType = "FEATURE_FOREST", Removable = true}}),
    Technologies = rows("TechnologyType", {{TechnologyType = "TECH_MINING"}, {TechnologyType = "TECH_MACHINERY"}, {TechnologyType = "TECH_IRRIGATION"}}),
    Civics = {CIVIC_CRAFTSMANSHIP = {Index = 91}},
    -- The third Mine is a boost for one technology, the third improvement of any kind here for a civic.
    Boosts = rows("BoostID", {{BoostID = 1, TechnologyType = "TECH_MACHINERY", BoostClass = "BOOST_TRIGGER_HAVE_X_IMPROVEMENTS", ImprovementType = "IMPROVEMENT_MINE", NumItems = 3},
        {BoostID = 2, TechnologyType = "TECH_IRRIGATION", BoostClass = "BOOST_TRIGGER_HAVE_X_UNITS", NumItems = 2},
        {BoostID = 3, TechnologyType = "TECH_IRRIGATION", BoostClass = "BOOST_TRIGGER_IMPROVE_SPECIFIC_RESOURCE", ImprovementType = "IMPROVEMENT_PLANTATION", ResourceType = "RESOURCE_SILK"}}),
    GameSpeeds = {ONLINE = {CostMultiplier = 50}},
    Routes = rows("RouteType", {{RouteType = "ROUTE_ANCIENT_ROAD", MovementCost = 1, SupportsBridges = false},
        {RouteType = "ROUTE_MODERN_ROAD", MovementCost = 0.5, SupportsBridges = true}}),
}
local BUILDER, FARM, MINE, MILL, PLANTATION, WELL = 0, 0, 1, 2, 3, 4

-- Seat 1's land, one tile a step: P plains, H hills, D desert, W water, F forest. In small letters nobody works it.
-- Hills and forest take two moves. `tiles` adds to single tiles: resource, owner, district, improved, hidden,
-- offers (what the unit panel lists), best, road, pillaged (the road), river (between this tile and the one before it).
local function match(line, tiles, units)
    local h = {turn = 40, plots = {}, units = {}, asked = 0, eligible = true}
    for x = 1, #line do
        local letter, more = line:sub(x, x), tiles and tiles[x] or {}
        local kind = letter:upper()
        local plot = {improvement = more.improved == true and FARM or more.improved or -1, more = more}
        plot.GetIndex, plot.GetX, plot.GetY = constant(x), constant(x), constant(0)
        plot.GetOwner = constant(more.owner or 1)
        plot.GetDistrictType, plot.IsWater = constant(more.district and 0 or -1), constant(kind == "W")
        plot.GetWorkerCount = constant(letter == kind and 1 or 0)
        plot.GetTerrainType = constant(info.Terrains["TERRAIN_" .. (({H = "HILLS", D = "DESERT"})[kind] or "PLAINS")].Index)
        plot.GetFeatureType = constant(kind == "F" and 0 or -1)
        plot.GetResourceType = constant(more.resource and info.Resources["RESOURCE_" .. more.resource].Index or -1)
        plot.GetImprovementType = function(self) return self.improvement end
        plot.IsCity = constant(more.city == true)
        plot.offers = more.offers or ({P = {FARM}, H = {FARM, MINE}, F = {MILL}})[kind] or {}
        plot.cost = (kind == "H" or kind == "F") and 2 or 1
        plot.GetMovementCost, plot.GetRouteType = constant(plot.cost), constant(more.road or -1)
        plot.IsRoutePillaged = constant(more.pillaged == true)
        plot.IsRiverCrossingToPlot = function(_, other)
            local later = other:GetX() > x and other or plot
            return math.abs(other:GetX() - x) == 1 and later.more.river == true
        end
        h.plots[x] = plot
    end
    for id, spec in ipairs(units) do
        local unit = {x = spec.x, charges = spec.charges or 3, moves = spec.moves or 2, shown = spec.moves or 2, used = spec.used}
        unit.full = unit.moves
        unit.GetID, unit.GetOwner = constant(id), constant(spec.owner or 1)
        unit.GetType, unit.GetUnitType = constant(spec.scout and 2 or spec.soldier and 1 or BUILDER), constant(spec.scout and 2 or spec.soldier and 1 or BUILDER)
        function unit:GetX() return self.x end
        unit.GetY = constant(0)
        function unit:GetBuildCharges() return self.charges end
        function unit:GetMovesRemaining() return self.moves end
        function unit:GetMaxMoves() return self.full end
        function unit:ChangeMovesRemaining(change)
            self.moves = self.moves + change
            assert(self.moves >= 0 and self.moves <= self.full, "no more moves than it had")
        end
        function unit:HasMovedIntoZOC() return spec.held == true end
        function unit:GetDamage() return spec.damage or 0 end
        -- Civ VI returns nothing at all, not nil, for a property nobody has set.
        function unit:GetProperty() if self.used ~= nil then return self.used end end
        function unit:SetProperty(_, value) self.used = value end
        h.units[id] = unit
    end
    -- The interface sees where everything is, but not yet that a new turn gave the units their moves back.
    local function seen(unit) return setmetatable({GetMovesRemaining = function() return unit.shown end}, {__index = unit}) end
    local function own(view)
        local list = {}
        for _, unit in pairs(h.units) do if unit:GetOwner() == 1 then list[#list+1] = view and view(unit) or unit end end
        return function() return ipairs(list) end
    end
    local player = {GetID = constant(1), GetTeam = constant(1), IsBarbarian = constant(false),
        GetCities = constant({Members = function() return ipairs({{}}) end}),
        GetDiplomacy = constant({IsAtWarWith = function(_, id) return id == 2 end, CanDeclareWarOn = function(_, id) return id == 3 end}),
        GetTechs = constant({HasTech = function(_, index) return not (h.lacks and info.Technologies[index].TechnologyType == h.lacks) end,
            HasBoostBeenTriggered = function() return h.triggered == true end, GetResearchCost = constant(h.dear or 100),
            GetScienceYield = function() return h.science or 0 end}),
        GetCulture = constant({HasCivic = constant(true)}),
        GetResources = constant({IsResourceVisible = function(_, hash)
            assert(info.Resources[hash].Hash == hash, "a resource is asked for by its hash")
            return h.refining or info.Resources[hash].ResourceType ~= "RESOURCE_OIL"
        end})}
    local interface = setmetatable({GetUnits = function() return {Members = own(seen)} end}, {__index = player})
    function player:GetUnits() return {Members = own(), FindID = function(_, id) return assert(h.units[id]) end} end
    local function at(x) local list = {} for _, unit in pairs(h.units) do if unit.x == x then list[#list+1] = unit end end return list end
    -- A road helps between two tiles that have one, a river costs two moves more without a bridge. A city costs one on any ground,
    -- and no river counts at a city.
    local function price(x, step)
        local from, to = h.plots[x], h.plots[x + step]
        local one, two = info.Routes[from:GetRouteType()], info.Routes[to:GetRouteType()]
        local road = one and two and not from:IsRoutePillaged() and not to:IsRoutePillaged()
        local cost = (to:IsCity() or h.light) and 1 or to.cost
        if road then cost = math.min(cost, math.max(one.MovementCost, two.MovementCost)) end
        local river = from:IsRiverCrossingToPlot(to) and not from:IsCity() and not to:IsCity()
        return cost + (river and not (road and one.SupportsBridges and two.SupportsBridges) and 2 or 0)
    end
    local env = setmetatable({GameInfo = info, ExposedMembers = {},
        Players = {[1] = interface, [2] = {IsBarbarian = constant(false)}, [3] = {IsBarbarian = constant(false), IsMajor = constant(true), IsHuman = constant(true)}, [63] = {IsBarbarian = constant(true), IsMajor = constant(false)}},
        eligible = function() return h.eligible end, civvisSeat = constant(false), Game = {GetCurrentGameTurn = function() return h.turn end},
        GameConfiguration = {GetStartTurn = constant(1), GetGameSpeedType = constant("ONLINE")},
        PlayersVisibility = {[1] = {IsVisible = function(_, x) return not h.plots[x].more.hidden end, IsUnitVisible = constant(true)}},
        GlobalParameters = {MOVEMENT_RIVER_COST = 2, CITY_MOVEMENT_COST = 1},
        MapLayers = {ANY = -1}, Units = {GetUnitsInPlotLayerID = function(x, _, layer) assert(layer == -1) return at(x) end,
            GetUnitsInPlot = function(plot) return at(plot:GetX()) end},
        UnitOperationTypes = {PARAM_X = "x", PARAM_Y = "y", PARAM_IMPROVEMENT_TYPE = "kind", BUILD_IMPROVEMENT = "improve"},
        UnitOperationResults = {IMPROVEMENTS = "list", BEST_IMPROVEMENT = "best"},
        Map = {GetPlot = function(x, y) assert(y == 0) return h.plots[x] end, GetPlotByIndex = function(index) return h.plots[index] end,
            GetPlotDistance = function(ax, _, bx) return math.abs(ax - bx) end,
            GetPlotXYWithRangeCheck = function(x, _, dx, dy, range) assert(math.abs(dx) <= range) return dy == 0 and h.plots[x + dx] or nil end,
            GetCityPlots = constant({GetPurchasedPlots = function() local all = {} for x, p in ipairs(h.plots) do if p:GetOwner() == 1 then all[#all+1] = x end end return all end})},
        UnitManager = {
            CanStartOperation = function(unit, operation, _, ask, list)
                assert(operation == "improve" and ask.x == unit.x and ask.y == 0)
                local plot = h.plots[unit.x]
                h.asked = h.asked + 1
                if unit:GetMovesRemaining() == 0 then return false end
                if list then return #plot.offers > 0, {list = plot.offers, best = plot.more.best or -559038737} end
                for _, kind in ipairs(plot.offers) do if info.Improvements[kind].Hash == ask.kind then return plot.more.closed ~= true end end
                return false
            end,
            GetMoveToPathEx = function(unit, goal)
                local plots, step = {unit.x}, goal > unit.x and 1 or -1
                for x = unit.x + step, goal, step do plots[#plots+1] = x end
                return {plots = plots}
            end,
            -- This one knows of the new turn: in 25 recorded games only 28 of 5,000 walks had no tile in reach.
            GetReachableMovement = function(unit)
                local found = {}
                for step = -1, 1, 2 do
                    local x, left = unit.x + step, unit.moves
                    while h.plots[x] and left > 0 and (left >= price(x - step, step) or left == unit.full) do
                        found[#found+1], left, x = x, left - price(x - step, step), x + step
                    end
                end
                return found[1] and found or nil
            end,
            -- Civ VI goes a single tile, whatever the goal, and takes all the moves the unit has left. It does not go where
            -- another civilian stands.
            MoveUnit = function(unit, x, y)
                assert(y == 0 and math.abs(x - unit.x) == 1 and unit.moves > 0, "one step")
                assert(unit.moves >= price(unit.x, x - unit.x) or unit.moves == unit.full, "a step the unit cannot make")
                for _, other in ipairs(at(x)) do if other:GetType() == BUILDER then return end end
                if h.wall ~= x then unit.x, unit.moves = x, 0 end
            end,
            PlaceUnit = function(unit, x, y)
                assert(y == 0 and #at(x) == 0, "two units on one tile")
                if not h.nailed then unit.x = x end
            end,
            FinishMoves = function(unit) unit.moves = 0 end,
            -- One that is gone stays in the lists until the end of the turn, on no tile.
            Kill = function(unit) unit.x, unit.gone = -9999, true end},
        ImprovementBuilder = {
            -- The engine's own word on what fits a tile, whoever stands there.
            CanHaveImprovement = function(plot, kind, team)
                assert(team == 1)
                for _, offer in ipairs(plot.offers) do if offer == kind then return plot.more.closed ~= true end end
                return false
            end,
            SetImprovementType = function(plot, kind, id) assert(id == 1) if not h.stubborn then plot.improvement = kind end end}},
        {__index = _G})
    env.ExposedMembers.CivvisRivalsCrew = setfenv(assert(loadstring(reads .. picks .. "return crewOrders")), env)()
    local work = setfenv(assert(loadstring(does .. "return putToWork")), env)()
    -- The rival's next turn. Units have their moves again.
    function h:go(turns)
        for _ = 1, turns or 1 do
            h.turn = h.turn + 1
            for _, unit in pairs(h.units) do unit.shown, unit.moves = unit.moves, unit.full end
            work(player)
            for uid, unit in pairs(h.units) do if unit.gone then h.units[uid] = nil end end
            -- Civ VI's own AI has its turn after the script and leads away a Builder that still has moves.
            for _, unit in pairs(h.units) do if h.restless and unit:GetOwner() == 1 and unit.moves > 0 then unit.x, unit.moves = unit.x + h.restless, 0 end end
        end
        return self
    end
    return h
end

-- A Builder improves the worked tile it stands on.
local h = match("P", nil, {{x = 1}}):go()
assert(h.plots[1].improvement == FARM and h.units[1].used == 1 and h.units[1].moves == 0, "one charge and the rest of the turn")
assert(match("H", nil, {{x = 1}}):go().plots[1].improvement == MINE, "a Mine before a Farm")
assert(match("H", {{offers = {FARM}}}, {{x = 1}}):go().plots[1].improvement == FARM, "or what the panel offers")
assert(match("P", {{resource = "SILK", offers = {PLANTATION}, best = PLANTATION}}, {{x = 1}}):go().plots[1].improvement == PLANTATION)
assert(match("p", {{resource = "SILK", offers = {PLANTATION}}}, {{x = 1}}):go().plots[1].improvement == PLANTATION, "a luxury nobody works yet")

-- The unit keeps count of the charges it used here, next to those the game takes, and leaves with the last one.
h = match("PP", nil, {{x = 1, charges = 1}}):go()
assert(h.plots[1].improvement == FARM and not h.units[1])
h = match("PP", nil, {{x = 1, charges = 2}}):go()
assert(h.units[1].used == 1)
h.units[1].charges = 1 -- the game took the other one for an order of its own AI
assert(not h:go().units[1] and h.plots[2].improvement == -1)
-- A tile that did not take the improvement costs nothing.
h = match("P", nil, {{x = 1}})
h.stubborn = true
assert(h:go().units[1].used == nil and h.units[1].moves == 2)

-- A tile that the game does not take is left alone for ten turns.
h = match("PddddP", {{closed = true}}, {{x = 1}}):go()
assert(h.units[1].x == 1 and h.units[1].used == nil)
assert(h:go().units[1].x == 3, "it goes on to the next one")
h = match("PddddD", {{closed = true}}, {{x = 1}}):go(2)
h.plots[1].more.closed = false
assert(h:go(9).plots[1].improvement == -1 and h:go().plots[1].improvement == FARM, "after ten turns it asks again")
-- So it is when Civ VI's AI has led the Builder away by the next turn: without that it came back to the tile for good.
h = match("PddddddP", {{closed = true}}, {{x = 1}})
h.restless = 2
h:go(4)
assert(h.plots[8].improvement == FARM and h.plots[1].improvement == -1, "it works elsewhere")
-- And for one that comes to such a tile with a move to spare.
h = match("PddddddddP", {{closed = true}}, {{x = 2}})
h.restless = 2
h:go(1)
assert(h.units[1].x == 3, "refused, and led away")
h:go(4)
assert(h.plots[10].improvement == FARM, "nor does it come back")

-- One that has no moves is left alone.
assert(match("P", nil, {{x = 1, moves = 0}}):go(3).plots[1].improvement == -1)
-- One that is on no tile does not keep the others from their work.
assert(match("P", nil, {{x = -9999}, {x = 1}}):go().plots[1].improvement == FARM)

-- Otherwise it walks to the best tile near, as far as its moves go: a short way counts, and a luxury more than a field.
h = match("ddddP", nil, {{x = 1}}):go()
assert(h.units[1].x == 3 and h:go().units[1].x == 5 and h.plots[5].improvement == -1)
-- It came on its last move, and the interface shows it without any and offers nothing: the rules say what to build.
assert(h:go().units[1].x == 5 and h.plots[5].improvement == FARM)
-- With a move to spare it builds the moment it comes.
h = match("dP", nil, {{x = 1}}):go()
assert(h.units[1].x == 2 and h.units[1].moves == 0 and h.plots[2].improvement == FARM and h.units[1].used == 1)
assert(match("dP", {[2] = {closed = true}}, {{x = 1}}):go().units[1].used == nil, "not what the engine refuses")
h = match("dhhP", nil, {{x = 1}}):go()
assert(h.units[1].x == 2 and h.units[1].moves == 0, "one tile of hills a turn")
assert(h:go().units[1].x == 3 and h.plots[4].improvement == -1 and h:go().plots[4].improvement == FARM)
-- What is left of its moves on the way it does not keep: Civ VI's AI must not take it elsewhere with them.
h = match("dwP", nil, {{x = 1, moves = 4}, {x = 2, owner = 3}}):go()
assert(h.units[1].x == 1)
h = match("dddhP", nil, {{x = 1, moves = 3}}):go()
assert(h.units[1].x == 3 and h.units[1].moves == 0, "one of the three was left, and the hills take two")
-- A road takes it as far as the road does, a river costs what it costs, and a tile where another of our own Builders
-- stands is passed, not stopped on.
h = match("ddddddP", {{road = 1}, {road = 1}, {road = 1}, {road = 1}, {road = 1}, {road = 1}, {road = 1}}, {{x = 1}}):go()
assert(h.units[1].x == 5, "four tiles of a good road in a turn")
h = match("ddddddP", {{road = 1}, {road = 1}, {road = 1, pillaged = true}, {road = 1}, {road = 1}, {road = 1}, {road = 1}}, {{x = 1}}):go()
assert(h.units[1].x == 3, "none where it is broken")
h = match("dddP", {[3] = {river = true}}, {{x = 1}}):go()
assert(h.units[1].x == 2 and h.units[1].moves == 0, "the river takes more than it has left")
assert(h:go().units[1].x == 3 and h.units[1].moves == 0 and h:go().units[1].x == 4)
h = match("dddddP", {[2] = {owner = -1}}, {{x = 1, moves = 4}, {x = 3, moves = 0}}):go()
assert(h.units[1].x == 5 and h.units[2].x == 3, "past the other one")
-- So is a city on a hill in a bend of a river with one of our people in it: no more than a move in and a move out. In a game with
-- a person the script reckoned four, so a Builder stood before its capital for thirteen turns.
local bend = {[4] = {district = true, city = true, river = true}, [5] = {river = true}}
h = match("dddHdP", bend, {{x = 3}, {x = 4, moves = 0}}):go()
assert(h.units[1].x == 5 and h.units[1].moves == 0, "in and out")
assert(match("ddddHdP", {[5] = bend[4], [6] = bend[5]}, {{x = 3}}):go().units[1].x == 5, "a tile and the city in a turn")
-- Should the game keep it there all the same, it looks for work on another side as long as the other one is in the way.
h = match("PdddddhdP", {[7] = bend[4], [8] = bend[5]}, {{x = 6}, {x = 7, moves = 0}})
h.nailed = true
assert(h:go().units[1].x == 6 and h:go().units[1].x == 4, "away from there")
h = match("PdddddhdP", {[7] = bend[4], [8] = bend[5]}, {{x = 6}, {x = 7, moves = 0}})
h.nailed = true
h:go()
h.units[2].x = -9999
assert(h:go().units[1].x == 8, "through the city once it is empty")
-- One that did move was not held up: where it went before is no matter.
h = match("PdddddP", nil, {{x = 4}, {x = 7, moves = 0}}):go()
assert(h.units[1].x == 2, "by the third tile")
h.plots[1].improvement, h.units[2].x = FARM, 3
assert(h:go().units[1].x == 4, "and back past the other one")
-- How far it gets is the game's word. Some people cross hills like open ground, and then our own sum is too high.
h = match("dhhhdP", nil, {{x = 1, moves = 4}, {x = 2, moves = 0}, {x = 3, moves = 0}, {x = 4, moves = 0}})
h.light = true
assert(h:go().units[1].x == 5 and h.units[1].moves == 0, "past three")
-- Never past somebody else's.
h = match("dddddP", nil, {{x = 1, moves = 4}, {x = 3, owner = 3}}):go()
assert(h.units[1].x == 2)
-- Something in the way that the interface did not see: it stops there.
h = match("ddddP", nil, {{x = 1}})
h.wall = 3
assert(h:go().units[1].x == 2 and h:go().units[1].x == 2)

assert(match("Pdddds", {[6] = {resource = "SILK", offers = {PLANTATION}}}, {{x = 3}}):go().units[1].x == 5, "silk before a field")
assert(match("Pdddd", {[5] = {resource = "OIL"}}, {{x = 3}}):go().units[1].x == 1, "it does not know of the oil")
h = match("Pdddd", {[5] = {resource = "OIL", offers = {WELL}}}, {{x = 3}})
h.refining = true
assert(h:go().units[1].x == 5 and h:go().plots[5].improvement == WELL, "a well once it does")
assert(match("Pdddd", {[5] = {resource = "IRON"}}, {{x = 3}}):go().units[1].x == 1, "a Fort is not its work")
h = match("Pdddd", {[5] = {resource = "SILK"}}, {{x = 3}})
h.lacks = "TECH_IRRIGATION"
assert(h:go().units[1].x == 1, "nor how to use the silk")
assert(match("Pdddf", {[5] = {resource = "BANANAS"}}, {{x = 3}}):go().units[1].x == 1, "trees in the way would have to be felled")
assert(match("d" .. ("d"):rep(8) .. "P", nil, {{x = 1}}):go(3).units[1].x == 1, "nine tiles are too far")
-- Two do not walk to one tile, and none to a tile where another stands.
h = match("ddddP", nil, {{x = 1}, {x = 2}}):go()
assert(h.units[2].x == 4 and h.units[1].x == 1)

-- It stays where a step would not be safe or allowed.
for what, case in pairs({
    ["an enemy beside the tile"] = {"dddPd", nil, {{x = 1}, {x = 5, owner = 2, soldier = true}}},
    ["a barbarian beside it"] = {"dddPd", nil, {{x = 1}, {x = 5, owner = 63, soldier = true}}},
    ["foreign land"] = {"ddP", {[2] = {owner = 3}}, {{x = 1}}},
    ["water"] = {"dwP", nil, {{x = 1}}},
    ["another civilian, too far to pass"] = {"dhP", nil, {{x = 1}, {x = 2, moves = 0}}},
}) do assert(match(unpack(case)):go(3).units[1].x == 1, what) end
-- Where it stopped beside an enemy the turn before it goes on: the interface tells of that too late.
assert(match("ddP", nil, {{x = 1, held = true}}):go(3).units[1].x == 3, "nothing holds it any more")
assert(match("dddPd", nil, {{x = 1}, {x = 5, owner = 3, soldier = true}}):go().units[1].x == 3, "a person's soldier in peace")
assert(match("dddPd", {[5] = {hidden = true}}, {{x = 1}, {x = 5, owner = 2, soldier = true}}):go().units[1].x == 3, "nor does it know of one it cannot see")
assert(match("ddP", {[2] = {owner = -1}}, {{x = 1}}):go().units[1].x == 3, "nobody's land")
-- Danger is an enemy within two tiles of where it would stand at the end of the turn, unless a fit soldier of ours stands there.
local FOE, OUTLAW = {x = 7, owner = 2, soldier = true}, {x = 7, owner = 63, soldier = true}
h = match("dddddPd", nil, {{x = 1}, {x = 8, owner = 2, soldier = true}}) -- off the map: nobody is there
assert(h:go(3).plots[6].improvement == FARM)
assert(match("ddddPdd", nil, {{x = 1}, FOE}):go(4).units[1].x == 1, "the field lies two tiles from the enemy")
h = match("ddddPdd", nil, {{x = 1}, FOE, {x = 5, soldier = true}}):go(3)
assert(h.plots[5].improvement == FARM, "with a soldier on it that is safe")
assert(match("ddddPdd", nil, {{x = 1}, FOE, {x = 5, soldier = true, damage = 60}}):go(4).units[1].x == 1, "not with one that is half dead")
assert(match("ddddPdd", nil, {{x = 1}, {x = 7, owner = 63, scout = true}}):go(3).plots[5].improvement == FARM, "barbarian Scouts take nobody")
-- One in danger leaves for the safest tile it reaches, before any work. Two do not flee to one tile.
h = match("ddddPdd", nil, {{x = 5}, FOE}):go()
assert(h.units[1].x == 4 and h.plots[5].improvement == -1, "it leaves the field")
assert(h:go(2).units[1].x <= 4 and h.plots[5].improvement == -1, "and does not come back while the enemy is there")
h.units[2].x = -9999
assert(h:go(4).plots[5].improvement == FARM, "but afterwards")
h = match("ddddddd", nil, {{x = 5}, {x = 6, moves = 4}, OUTLAW}):go()
assert(h.units[1].x == 4 and h.units[2].x == 3, "both go")
h = match("ddddPdd", {[5] = {city = true}}, {{x = 5}, FOE}):go()
assert(h.units[1].x == 5, "nobody takes it in our city")
-- The Builders of a rival that is not behind work on, but go to no tile with an enemy near.
h = match("ddddPdd", nil, {{x = 5}, FOE})
h.science = 99
assert(h:go().units[1].x == 5 and h.plots[5].improvement == FARM, "at work")
h = match("ddddPdd", nil, {{x = 1}, FOE})
h.science = 99
assert(h:go(4).units[1].x == 1, "the field lies two tiles from the enemy")

-- It keeps to the tile it is on the way to, though another becomes a little better.
h = match("ddddddP", nil, {{x = 1}}):go()
assert(h.units[1].x == 3)
h.plots[1].GetWorkerCount = constant(1)
assert(h:go().units[1].x == 5)

-- Mod & game-mode compatibility: land Builders ignore DOMAIN_SEA improvements (Fishing Boats on Amber)
-- and Monopolies Improvements_MODE Industry/Corporation rows, and tolerate missing PrereqTech rows.
do
    local savedImp, savedBuild, savedRes, savedResTable, savedMode = info.Improvements,
        info.Improvement_ValidBuildUnits, info.Improvement_ValidResources, info.Resources, info.Improvements_MODE
    local BOATS, INDUSTRY, LAND_MINE = 0, 1, 2
    info.Improvements = rows("ImprovementType", {
        {ImprovementType = "IMPROVEMENT_FISHING_BOATS", Buildable = true, Domain = "DOMAIN_SEA"},
        {ImprovementType = "IMPROVEMENT_INDUSTRY", Buildable = true},
        {ImprovementType = "IMPROVEMENT_MINE", Buildable = true, PrereqTech = "TECH_MINING"},
        {ImprovementType = "IMPROVEMENT_FARM", Buildable = true},
        {ImprovementType = "IMPROVEMENT_SOLAR_FARM", Buildable = true, PrereqTech = "TECH_SATELLITES"},
    })
    info.Improvement_ValidBuildUnits = rows("Row", {
        {Row = 1, ImprovementType = "IMPROVEMENT_FISHING_BOATS", UnitType = "UNIT_BUILDER"},
        {Row = 2, ImprovementType = "IMPROVEMENT_INDUSTRY", UnitType = "UNIT_BUILDER"},
        {Row = 3, ImprovementType = "IMPROVEMENT_MINE", UnitType = "UNIT_BUILDER"},
        {Row = 4, ImprovementType = "IMPROVEMENT_FARM", UnitType = "UNIT_BUILDER"},
        {Row = 5, ImprovementType = "IMPROVEMENT_SOLAR_FARM", UnitType = "UNIT_BUILDER"},
    })
    info.Improvements_MODE = rows("ImprovementType", {
        {ImprovementType = "IMPROVEMENT_INDUSTRY", Industry = true, Corporation = false},
    })
    info.Improvement_ValidResources = rows("Row", {
        {Row = 1, ImprovementType = "IMPROVEMENT_FISHING_BOATS", ResourceType = "RESOURCE_AMBER", MustRemoveFeature = false},
        {Row = 2, ImprovementType = "IMPROVEMENT_INDUSTRY", ResourceType = "RESOURCE_AMBER", MustRemoveFeature = false},
        {Row = 3, ImprovementType = "IMPROVEMENT_SOLAR_FARM", ResourceType = "RESOURCE_AMBER", MustRemoveFeature = false},
        {Row = 4, ImprovementType = "IMPROVEMENT_MINE", ResourceType = "RESOURCE_AMBER", MustRemoveFeature = false},
    })
    info.Resources = rows("ResourceType", {
        {ResourceType = "RESOURCE_AMBER", ResourceClassType = "RESOURCECLASS_LUXURY"},
    })
    local amber = match("Pdddd", {[5] = {resource = "AMBER", offers = {LAND_MINE}}}, {{x = 3}}):go(2)
    assert(amber.plots[5].improvement == LAND_MINE and amber.plots[5].improvement ~= BOATS
        and amber.plots[5].improvement ~= INDUSTRY,
        "land Amber builds Mine, not Fishing Boats or Monopolies Industry")
    info.Improvements, info.Improvement_ValidBuildUnits, info.Improvement_ValidResources,
        info.Resources, info.Improvements_MODE = savedImp, savedBuild, savedRes, savedResTable, savedMode
end

-- Unrevealed resources on a tile must neither steer offered() away from a Mine nor attract a Builder
-- before their reveal technology is unlocked, even when IsResourceVisible returns true early.
do
    local hillWithHiddenOil = match("Hdd", {[1] = {resource = "OIL", offers = {FARM, MINE}, best = FARM}}, {{x = 1}}):go()
    assert(hillWithHiddenOil.plots[1].improvement == MINE,
        "hidden Oil under a hill does not block a Mine in favor of a Farm")
    info.Resources.RESOURCE_SILK.PrereqTech = "TECH_IRRIGATION"
    local earlySilk = match("PddP", {[4] = {resource = "SILK", offers = {PLANTATION}}}, {{x = 1}})
    earlySilk.lacks = "TECH_IRRIGATION"
    earlySilk:go()
    assert(earlySilk.plots[1].improvement == FARM and earlySilk.units[1].x == 1,
        "a resource waiting on its reveal technology does not pull a Builder away")
    info.Resources.RESOURCE_SILK.PrereqTech = nil
end
print("workshop_crew_test: ok")
