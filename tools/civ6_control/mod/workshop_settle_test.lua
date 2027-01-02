-- What the built subscriber Lua has a rival's Settlers do: the interface half that picks the place and the way (Settle.lua)
-- and the game half that walks there and founds the city (Work.lua), on a small map of hexes.
-- Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"), "expected the Workshop game fixture before its first match")
file:close()
local script, report = assert(loadstring(setup .. "\nreturn script, report"))()
local picks = assert(report:match("(local settleOrders, openPlaces\ndo\n.-\nfunction settleOrders%(id, denied%).-\nend\nend\n)"))
local does = assert(script:match("(local function stepCost%(from, to%).-\n)local workKey"))
    .. assert(script:match("(local barred = {}\nlocal function leadSettlers%(player%).-\nend\n)"))
local stands = assert(report:match("(local function enemyNear%(player, plot.-\nend\n)")) .. assert(report:match("(local function occupied%(id, plot%).-\nend\n)"))
local escorts = picks:find("local function freeSoldiers", 1, true)
if escorts then stands = stands .. assert(report:match("(local peril, holds, refuge, nearbyPlots\ndo\n.-\nend\nend\n)")) end
local reads = assert(report:match("(local function read%(.-\nend\n)")) .. (report:match("(local function behind%(player%).-\nend\n)") or "")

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
    Units = rows("UnitType", {{UnitType = "UNIT_SETTLER", FoundCity = true, Combat = 0, RangedCombat = 0, FormationClass = "FORMATION_CLASS_CIVILIAN", Domain = "DOMAIN_LAND", BaseMoves = 2},
        {UnitType = "UNIT_WARRIOR", Combat = 20, RangedCombat = 0, FormationClass = "FORMATION_CLASS_LAND_COMBAT", Domain = "DOMAIN_LAND", PromotionClass = "PROMOTION_CLASS_MELEE", BaseMoves = 2},
        {UnitType = "UNIT_SCOUT", Combat = 10, RangedCombat = 0, FormationClass = "FORMATION_CLASS_LAND_COMBAT", Domain = "DOMAIN_LAND", PromotionClass = "PROMOTION_CLASS_RECON", BaseMoves = 3},
        {UnitType = "UNIT_GALLEY", Combat = 30, RangedCombat = 0, FormationClass = "FORMATION_CLASS_NAVAL", Domain = "DOMAIN_SEA", PromotionClass = "PROMOTION_CLASS_NAVAL_MELEE", BaseMoves = 3},
        {UnitType = "UNIT_MISSIONARY", Combat = 0, RangedCombat = 0, FormationClass = "FORMATION_CLASS_CIVILIAN", Domain = "DOMAIN_LAND", BaseMoves = 2, ReligiousStrength = 100, SpreadCharges = 3},
        {UnitType = "UNIT_INQUISITOR", Combat = 0, RangedCombat = 0, FormationClass = "FORMATION_CLASS_CIVILIAN", Domain = "DOMAIN_LAND", BaseMoves = 2, ReligiousStrength = 75, SpreadCharges = 3, RequiresInquisition = true},
        {UnitType = "UNIT_BUILDER", Combat = 0, RangedCombat = 0, FormationClass = "FORMATION_CLASS_CIVILIAN", Domain = "DOMAIN_LAND", BaseMoves = 2}}),
    Yields = rows("YieldType", {{YieldType = "YIELD_FOOD"}, {YieldType = "YIELD_PRODUCTION"}, {YieldType = "YIELD_GOLD"}, {YieldType = "YIELD_SCIENCE"}, {YieldType = "YIELD_CULTURE"}, {YieldType = "YIELD_FAITH"}}),
    Resources = rows("ResourceType", {{ResourceType = "RESOURCE_SILK", ResourceClassType = "RESOURCECLASS_LUXURY"}, {ResourceType = "RESOURCE_IRON", ResourceClassType = "RESOURCECLASS_STRATEGIC"}}),
    Terrains = rows("TerrainType", {{TerrainType = "TERRAIN_PLAINS"}, {TerrainType = "TERRAIN_PLAINS_HILLS", Hills = true}, {TerrainType = "TERRAIN_DESERT"},
        {TerrainType = "TERRAIN_COAST"}, {TerrainType = "TERRAIN_OCEAN"}, {TerrainType = "TERRAIN_PLAINS_MOUNTAIN"}}),
    Technologies = rows("TechnologyType", {{TechnologyType = "TECH_SHIPBUILDING"}, {TechnologyType = "TECH_CARTOGRAPHY"}}),
    Features = rows("FeatureType", {{FeatureType = "FEATURE_JUNGLE", Settlement = true}, {FeatureType = "FEATURE_GEOTHERMAL_FISSURE", Settlement = true},
        {FeatureType = "FEATURE_OASIS", Settlement = false}}),
    -- What a Campus gets from the land beside it, some of Civ VI's own rows.
    Adjacency_YieldChanges = rows("ID", {{ID = "Mountains_Science", YieldType = "YIELD_SCIENCE", YieldChange = 1, TilesRequired = 1, AdjacentTerrain = "TERRAIN_PLAINS_MOUNTAIN"},
        {ID = "Jungle_Science", YieldType = "YIELD_SCIENCE", YieldChange = 1, TilesRequired = 2, AdjacentFeature = "FEATURE_JUNGLE"},
        {ID = "Geothermal_Science", YieldType = "YIELD_SCIENCE", YieldChange = 2, TilesRequired = 1, AdjacentFeature = "FEATURE_GEOTHERMAL_FISSURE"},
        {ID = "Reef_Science", YieldType = "YIELD_SCIENCE", YieldChange = 2, TilesRequired = 1, AdjacentFeature = "FEATURE_REEF"}, -- not under every ruleset
        {ID = "District_Science", YieldType = "YIELD_SCIENCE", YieldChange = 1, TilesRequired = 2, OtherDistrictAdjacent = true},
        {ID = "Desert_Faith", YieldType = "YIELD_FAITH", YieldChange = 1, TilesRequired = 1, AdjacentTerrain = "TERRAIN_DESERT"}}),
    District_Adjacencies = rows("Row", {{Row = 1, DistrictType = "DISTRICT_CAMPUS", YieldChangeId = "Mountains_Science"}, {Row = 2, DistrictType = "DISTRICT_CAMPUS", YieldChangeId = "Jungle_Science"},
        {Row = 3, DistrictType = "DISTRICT_CAMPUS", YieldChangeId = "Geothermal_Science"}, {Row = 4, DistrictType = "DISTRICT_CAMPUS", YieldChangeId = "Reef_Science"},
        {Row = 5, DistrictType = "DISTRICT_CAMPUS", YieldChangeId = "District_Science"}, {Row = 6, DistrictType = "DISTRICT_HOLY_SITE", YieldChangeId = "Desert_Faith"}}),
    Routes = rows("RouteType", {}), GameSpeeds = {ONLINE = {CostMultiplier = 50}},
    Improvements = rows("ImprovementType", {{ImprovementType = "IMPROVEMENT_GOODY_HUT"}, {ImprovementType = "IMPROVEMENT_BARBARIAN_CAMP"}}),
}
local SETTLER, WARRIOR, SCOUT, BUILDER = 0, 1, 2, 6
-- p plains, h hills, d desert, c coast, o ocean, m mountain; in capitals with fresh water; ? is land that nobody has seen.
local ground = {p = {1, 1, 0}, h = {1, 2, 0}, d = {0, 0, 0}, c = {1, 0, 1}, o = {1, 0, 0}, m = {0, 0, 0}, ["?"] = {1, 1, 0}}
local kinds = {p = 0, h = 1, d = 2, c = 3, o = 4, m = 5, ["?"] = 0}
local function axial(x, y) return x - math.floor(y / 2), y end
local function apart(x1, y1, x2, y2)
    local q1, r1 = axial(x1, y1)
    local q2, r2 = axial(x2, y2)
    return (math.abs(q1 - q2) + math.abs(r1 - r2) + math.abs(q1 - q2 + r1 - r2)) / 2
end

-- `lines` from the south up. `more`: cities, units (owner, kind, x, y, moves), land = {["x,y"] = owner}, silk and iron = {["x,y"] = true},
-- moat = {["x,y"] = true} for tiles with a river all around, crowd, techs, war = {[owner] = true}, rules.
local function world(lines, more)
    more = more or {}
    local h = {turn = more.turn or 30, plots = {}, units = {}, cities = {}, wide = #lines[1], techs = more.techs or {}, war = more.war or {}, closed = {}, refuses = more.refuses or {}}
    local function at(x, y) return h.plots[y * h.wide + x] end
    for y, line in ipairs(lines) do
        assert(#line == h.wide, "every row is as long as the first")
        for x = 1, #line do
            local letter = line:sub(x, x)
            local kind, plot = letter:lower(), {}
            local index, key = (y - 1) * h.wide + x - 1, (x - 1) .. "," .. (y - 1)
            plot.kind, plot.x, plot.y, plot.index, plot.seen = kind, x - 1, y - 1, index, kind ~= "?"
            plot.GetX, plot.GetY, plot.GetIndex = constant(x - 1), constant(y - 1), constant(index)
            plot.IsWater, plot.IsImpassable = constant(kind == "c" or kind == "o"), constant(kind == "m")
            plot.GetOwner = function() return h.land[key] or -1 end
            plot.GetDistrictType = function() return h.town[key] and 0 or -1 end
            plot.GetTerrainType, plot.IsFreshWater = constant(kinds[kind]), constant(letter ~= kind)
            plot.GetFeatureType = function() return more.feature and more.feature[key] or -1 end
            plot.GetYield = function(_, i) return ground[kind][i + 1] or 0 end
            plot.GetResourceType = function() return more.silk and more.silk[key] and 0 or more.iron and more.iron[key] and 1 or -1 end
            plot.GetMovementCost, plot.GetRouteType, plot.IsRoutePillaged = constant(kind == "h" and 2 or 1), constant(-1), constant(false)
            plot.moat = more.moat and more.moat[key] == true
            plot.IsRiverCrossingToPlot = function(_, other) return plot.moat ~= other.moat end
            plot.IsCity = function() return h.town[key] == true end
            plot.GetImprovementType = function() return more.built and more.built[key] or -1 end
            h.plots[index] = plot
        end
    end
    h.land, h.town = more.land or {}, {}
    local function near(plot)
        local list = {}
        for _, step in ipairs({{0, 1}, {1, 0}, {1, -1}, {0, -1}, {-1, 0}, {-1, 1}}) do
            local q, r = axial(plot.x, plot.y)
            q, r = q + step[1], r + step[2]
            local x = q + math.floor(r / 2)
            if x >= 0 and x < h.wide and at(x, r) then list[#list+1] = at(x, r) end
        end
        return list
    end
    -- Land that hangs together has one number, and so has each sea.
    local areas = 0
    for index = 0, h.wide * #lines - 1 do
        local list, first = {h.plots[index]}, 1
        if not h.plots[index].area then areas = areas + 1 h.plots[index].area = areas end
        while list[first] do
            for _, other in ipairs(near(list[first])) do
                if not other.area and other:IsWater() == list[first]:IsWater() then other.area, list[#list+1] = list[first].area, other end
            end
            first = first + 1
        end
    end
    for _, plot in pairs(h.plots) do plot.GetAreaID = constant(plot.area) end
    for _, plot in pairs(h.plots) do
        local coastal = false
        for _, other in ipairs(near(plot)) do coastal = coastal or other:IsWater() end
        plot.IsCoastalLand = constant(coastal and not plot:IsWater())
    end
    function h:city(owner, x, y, people)
        local city = {owner = owner, GetX = constant(x), GetY = constant(y), GetPopulation = constant(people or 3)}
        h.cities[#h.cities+1], h.town[x .. "," .. y] = city, true
        for _, plot in pairs(h.plots) do
            local key = plot.x .. "," .. plot.y
            if apart(x, y, plot.x, plot.y) <= 1 and not h.land[key] then h.land[key] = owner end
        end
    end
    for _, city in ipairs(more.cities or {}) do h:city(unpack(city)) end
    function h:unit(owner, kind, x, y, moves)
        local unit = {id = #h.units + 1, owner = owner, kind = kind, x = x, y = y, moves = moves or 2}
        function unit:GetID() return self.id end
        function unit:GetOwner() return self.owner end
        function unit:GetType() return self.kind end
        function unit:GetX() return self.x end
        function unit:GetY() return self.y end
        -- At the start of a rival's turn the interface still has the news of the turn before: no moves for everyone who moved,
        -- and who came into an enemy's reach. The game script knows better.
        function unit:GetMovesRemaining() if h.asks then return self.shown or self.moves end return self.moves end
        function unit:GetMaxMoves() return 2 end
        function unit:HasMovedIntoZOC() return h.asks == true and self.held == true end
        function unit:GetDamage() return self.damage or 0 end
        function unit:ChangeMovesRemaining(change) self.moves = self.moves + change end
        h.units[unit.id] = unit
        return unit
    end
    for _, unit in ipairs(more.units or {}) do h:unit(unpack(unit)) end
    local function on(x, y) local list = {} for _, unit in pairs(h.units) do if unit.x == x and unit.y == y then list[#list+1] = unit end end return list end
    local function members(list, owner)
        return {Members = function()
            local own = {}
            for _, one in pairs(list) do if one.owner == owner then own[#own+1] = one end end
            table.sort(own, function(a, b) return (a.id or 0) < (b.id or 0) end)
            return ipairs(own)
        end}
    end
    -- Seat 0 is the person's. `friends`: with those no war is possible now.
    h.players, h.people, h.friends = {}, more.people or {[0] = true}, more.friends or {}
    for id = 0, 6 do
        local cities = members(h.cities, id)
        cities.GetCount = function() local n = 0 for _, city in ipairs(h.cities) do if city.owner == id then n = n + 1 end end return n end
        cities.IsValidFoundLocation = function(_, x, y) return not h.refuses[x .. "," .. y] end
        cities.Create = function(_, x, y) h:city(id, x, y, 1) h.founded = {x = x, y = y, turn = h.turn} end
        local units = members(h.units, id)
        units.FindID = function(_, uid) return h.units[uid] end
        h.players[id] = {GetID = constant(id), IsMajor = constant(id < 5), IsBarbarian = constant(id == 6), IsHuman = function() return h.people[id] == true end,
            GetCities = constant(cities), GetUnits = constant(units),
            GetResources = constant({IsResourceVisible = function(_, hash) return info.Resources[hash].Hash == hash end, GetResourceAmount = function(_, i) return more.owned and more.owned[i] or 0 end}),
            GetTechs = constant({HasTech = function(_, i) return h.techs[info.Technologies[i].TechnologyType] == true end,
                GetScienceYield = function() return h.science or 0 end}),
            GetDiplomacy = constant({HasMet = constant(true), IsAtWarWith = function(_, other) return h.war[other] == true end,
                CanDeclareWarOn = function(_, other) return not h.war[other] and not h.friends[other] end})}
    end
    local function plotOf(where, y)
        if type(where) == "table" then return where end
        return y and at(where, y) or not y and h.plots[where] or nil
    end
    local sea = function() return h.techs.TECH_SHIPBUILDING == true end
    -- What a step costs. A city costs one on any ground, and no river counts at a city. Some people cross hills like open ground.
    local function price(from, to)
        if to:IsCity() or h.light then return 1 end
        return to:GetMovementCost() + (from.moat ~= to.moat and not from:IsCity() and 2 or 0)
    end
    -- With `crowd` nobody walks through somebody else's unit that he sees, as in the game.
    local function held(unit, plot)
        for _, other in ipairs(more.crowd and on(plot.x, plot.y) or {}) do if other.owner ~= unit.owner and not other.hidden then return true end end
        return false
    end
    -- The way with the fewest turns, and its turns so far, for a unit with two moves; land and water both, once the people can sail.
    local function way(unit, goal)
        local dist, from, open = {}, {}, {}
        local start = at(unit.x, unit.y)
        dist[start.index], open[start.index] = 0, true
        while next(open) do
            local best
            for index in pairs(open) do if not best or dist[index] < dist[best] or dist[index] == dist[best] and index < best then best = index end end
            open[best] = nil
            if best == goal then break end
            for _, other in ipairs(near(h.plots[best])) do
                local foreign = other:GetOwner() ~= -1 and other:GetOwner() ~= unit.owner
                if not other:IsImpassable() and not foreign and (not other:IsWater() or sea() or h.plots[best]:IsWater()) and not h.closed[other.index]
                    and not held(unit, other) then
                    local cost = dist[best] + price(h.plots[best], other)
                    if not dist[other.index] or cost < dist[other.index] then dist[other.index], from[other.index], open[other.index] = cost, best, true end
                end
            end
        end
        if not dist[goal] then return nil end
        local plots, turns, index = {}, {}, goal
        while index do table.insert(plots, 1, index) table.insert(turns, 1, math.ceil(dist[index] / 2)) index = from[index] end
        return {plots = plots, turns = turns}, dist
    end
    local env = setmetatable({
        GameInfo = info, Players = h.players, GlobalParameters = {MOVEMENT_RIVER_COST = 2, CITY_MOVEMENT_COST = 1}, MapLayers = {ANY = -1},
        ExposedMembers = {}, eligible = function(player) return player:GetID() > 0 end, civvisSeat = function(id) return id > 0 end,
        Game = {GetCurrentGameTurn = function() return h.turn end},
        GameConfiguration = {GetStartTurn = constant(1), GetRuleSet = constant(more.rules or "RULESET_EXPANSION_2"), GetGameSpeedType = constant("ONLINE")},
        PlayerManager = {GetAlive = function() local list = {} for id = 0, 6 do list[#list+1] = h.players[id] end return list end,
            GetAliveMajors = function() local list = {} for id = 0, 4 do list[#list+1] = h.players[id] end return list end},
        PlayersVisibility = setmetatable({}, {__index = function()
            local function seen(_, where, y) local plot = plotOf(where, y) return plot ~= nil and plot.seen end
            return {IsRevealed = seen, IsVisible = function(self, where, y)
                h.sights = (h.sights or 0) + 1
                return seen(self, where, y) and not plotOf(where, y).foggy
            end, IsUnitVisible = function(_, unit) return not unit.hidden end}
        end}),
        Units = {GetUnitsInPlotLayerID = function(x, y) return on(x, y) end, GetUnitsInPlot = function(plot) return on(plot.x, plot.y) end},
        Map = {GetPlotCount = constant(h.wide * #lines), GetPlotByIndex = function(index) return h.plots[index] end, GetPlot = function(x, y) return at(x, y) end, GetPlotDistance = apart,
            GetPlotXYWithRangeCheck = function(x, y, dx, dy, range)
                if range == 4 then h.looks = (h.looks or 0) + 1 end
                local q, r = axial(x, y)
                q, r = q + dx, r + dy
                local col = q + math.floor(r / 2)
                return apart(x, y, col, r) <= range and col >= 0 and col < h.wide and r >= 0 and at(col, r) or nil
            end,
            GetAdjacentPlot = function(x, y, dir) return at(x, y) and near(at(x, y))[dir + 1] end},
        UnitManager = {
            GetMoveToPathEx = function(unit, goal) return (way(unit, goal)) end,
            GetReachableMovement = function(unit)
                local _, dist = way(unit, -1)
                dist = dist or select(2, way(unit, at(unit.x, unit.y).index))
                local list = {}
                for index, cost in pairs(h.reach(unit)) do if cost <= unit.moves then list[#list+1] = index end end
                return list
            end,
            MoveUnit = function(unit, x, y)
                assert(apart(unit.x, unit.y, x, y) == 1 and unit.moves > 0 and at(x, y), "one step")
                if h.denies == at(x, y).index then return end
                -- Two of a class do not share a tile; a soldier and a Settler do.
                local class = info.Units[unit.kind].FormationClass
                for _, other in ipairs(on(x, y)) do if info.Units[other.kind].FormationClass == class or other.owner ~= unit.owner then return end end
                local cost = price(at(unit.x, unit.y), at(x, y))
                unit.x, unit.y, unit.moves, unit.spent = x, y, 0, (unit.spent or 0) + cost
            end,
            PlaceUnit = function(unit, x, y)
                assert(#on(x, y) == 0 and h.reach(unit)[at(x, y).index], "a free tile within its moves")
                if not h.nailed then unit.x, unit.y = x, y end
            end,
            FinishMoves = function(unit) assert(unit.moves > 0) unit.moves = 0 end,
            Kill = function(unit) h.units[unit.id] = nil end,
        },
    }, {__index = _G})
    function h.reach(unit)
        local dist, list = {[at(unit.x, unit.y).index] = 0}, {at(unit.x, unit.y)}
        local first = 1
        while list[first] do
            local plot = list[first]
            first = first + 1
            for _, other in ipairs(near(plot)) do
                local cost = dist[plot.index] + price(plot, other)
                if first == 2 then cost = math.min(cost, 2) end -- one tile a turn is always possible
                if not other:IsImpassable() and cost <= 2 and (not dist[other.index] or cost < dist[other.index]) and not held(unit, other)
                    and (not other:IsWater() or sea() or plot:IsWater()) then dist[other.index], list[#list+1] = cost, other end
            end
        end
        dist[at(unit.x, unit.y).index] = nil
        return dist
    end
    h.settle, h.places, h.peril = setfenv(assert(loadstring(reads .. stands .. picks .. "return settleOrders, openPlaces, peril", "=Settle.lua")), env)()
    local settle = h.settle
    h.settle = function(id, denied)
        h.asks = true
        local orders = settle(id, denied)
        h.asks = false
        return orders
    end
    -- What the game half was told this turn stays readable.
    env.ExposedMembers.CivvisRivalsSettle = function(id, denied) h.told = h.settle(id, denied) return h.told end
    h.lead = setfenv(assert(loadstring(does .. "return leadSettlers", "=Work.lua")), env)()
    -- Some turns of seat 1.
    function h:go(turns, each)
        for _ = 1, turns or 1 do
            self.lead(self.players[1])
            if each then each(self) end
            self.turn = self.turn + 1
            for _, unit in pairs(self.units) do unit.shown, unit.moves = unit.moves, 2 end
        end
        return self
    end
    h.at, h.env = at, env
    return h
end
local function plain(wide, high, letter)
    local lines = {}
    for y = 1, high do lines[y] = (letter or "p"):rep(wide) end
    return lines
end
local function put(lines, x, y, letter)
    lines[y + 1] = lines[y + 1]:sub(1, x) .. letter .. lines[y + 1]:sub(x + 2)
    return lines
end

-- The same map on two peers, with hash keys visited in opposite orders.
-- At 14% danger the guarded Settler must stay put on both.
do
    local function peer(reverse)
        local w = world(plain(12, 9), {
            units = {{6, WARRIOR, 6, 4}, {6, WARRIOR, 7, 4}, {6, WARRIOR, 3, 4}}
        })
        function w.env.pairs(t)
            local keys
            if t["6,1"] then keys = {"6,1", "6,2", "6,3"}
            elseif t.YIELD_FOOD == 1 then
                keys = {"YIELD_FOOD", "YIELD_PRODUCTION", "YIELD_GOLD", "YIELD_SCIENCE", "YIELD_CULTURE"}
            else return pairs(t) end
            local i = 0
            return function()
                i = i + 1
                local k = keys[reverse and #keys + 1 - i or i]
                if k then return k, assert(t[k]) end
            end
        end
        local spot, player = w.at(5, 4), w.players[1]
        local risk = w.peril(player, spot, true)
        local score = assert(picks:match("(local tileYields.-\nend\n)"))
        local land = setfenv(assert(loadstring(score .. "return landValue")), w.env)()
        spot.GetYield = function(_, i) return ({1, 1, 4})[i + 1] or 0 end
        return risk, land(player, 1, spot).value
    end
    local a, first = peer(false)
    local b, second = peer(true)
    assert(a == 0.14 and b == 0.14, "guarded 12 + 1 + 1 must never pass the < 14% check")
    assert(first == second and math.abs(first - 2.8) < 1e-10, "peer order cannot break a site tie")
end

-- It goes to the best place near home, keeps to it, founds the city there and is gone.
local h = world(put(plain(16, 11), 7, 5, "P"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 3, 5}}})
local order = h.settle(1)[1]
assert(order.unit == 1 and order.goal == h.at(7, 5).index and #order.steps == 2, "fresh water is worth the way")
local goals = {}
h:go(3, function(w) goals[#goals+1] = w.told[1] and w.told[1].goal end)
assert(h.founded and h.founded.x == 7 and h.founded.y == 5 and h.founded.turn == 32 and #h.cities == 2, "two turns of walking, and the city at the start of the next")
assert(not h.units[1], "the Settler is in it")
assert(#goals == 3)
for _, goal in ipairs(goals) do assert(goal == order.goal, "it does not change its mind") end

-- Never within three tiles of a city, ours or not, nor where someone else owns the land, nor on a tile the rival has not seen.
h = world(put(plain(16, 11), 6, 5, "P"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 3, 5}}})
local goal = h.at(0, 0) and h.settle(1)[1].goal
assert(goal ~= h.at(6, 5).index and apart(h.plots[goal].x, h.plots[goal].y, 3, 5) >= 4)
h = world(put(plain(16, 11), 7, 5, "P"), {cities = {{1, 3, 5}, {5, 9, 5}}, units = {{1, SETTLER, 3, 5}}})
goal = h.settle(1)[1].goal
assert(apart(h.plots[goal].x, h.plots[goal].y, 9, 5) >= 4, "three tiles from a city-state too")
h = world(put(plain(16, 11), 7, 5, "P"), {cities = {{1, 3, 5}}, land = {["7,5"] = 2}, units = {{1, SETTLER, 3, 5}}})
assert(h.settle(1)[1].goal ~= h.at(7, 5).index)
h = world(put(plain(16, 11), 7, 5, "?"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 3, 5}}})
assert(h.settle(1)[1].goal ~= h.at(7, 5).index)

-- Loyalty: not where more of their people than of ours live around, and not beside their city. Standard Rules have no loyalty.
local border = {cities = {{1, 2, 5, 3}, {2, 13, 5, 12}}, units = {{1, SETTLER, 5, 5}}}
h = world(put(plain(16, 11), 8, 5, "P"), border)
goal = h.settle(1)[1].goal
assert(goal ~= h.at(8, 5).index and h.plots[goal].x <= 7)
h = world(put(plain(16, 11), 7, 5, "P"), {cities = {{1, 2, 5, 9}, {2, 13, 5, 3}}, units = {{1, SETTLER, 5, 5}}})
assert(h.settle(1)[1].goal == h.at(7, 5).index, "enough of our people")

-- How far it goes for fresh water.
local function fetches(x)
    local w = world(put(plain(18, 11), x, 5, "P"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 3, 5}}})
    return w.settle(1)[1].goal == w.at(x, 5).index
end
assert(fetches(11) and not fetches(12), "eight tiles")

-- Two Settlers do not aim at the same place, nor at two that shut each other out.
h = world(plain(20, 11), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 3, 5}, {1, SETTLER, 4, 5}}})
local two = h.settle(1)
assert(#two == 2 and apart(h.plots[two[1].goal].x, h.plots[two[1].goal].y, h.plots[two[2].goal].x, h.plots[two[2].goal].y) >= 4)
local last = {two[1].steps[#two[1].steps], two[2].steps[#two[2].steps]}
assert(last[1] ~= last[2], "nor end on one tile")

-- An enemy within two tiles of the goal turns it to another place. With one of our soldiers on the tile it goes there.
local function guarded(more, extra)
    local units = {{1, SETTLER, 3, 5}}
    for _, unit in ipairs(more) do units[#units+1] = unit end
    local opts = {cities = {{1, 3, 5}}, war = {[2] = true}, units = units}
    for k, v in pairs(extra or {}) do opts[k] = v end
    return world(put(plain(16, 11), 7, 5, "P"), opts)
end
assert(guarded({{2, WARRIOR, 8, 5}}).settle(1)[1].goal ~= 5 * 16 + 7)
assert(guarded({{3, WARRIOR, 8, 5}}).settle(1)[1].goal ~= 5 * 16 + 7, "unallied major can declare surprise war")
assert(guarded({{3, WARRIOR, 8, 5}}, {friends = {[3] = true}}).settle(1)[1].goal == 5 * 16 + 7, "bound by friendship or treaty")
assert(guarded({{3, WARRIOR, 8, 5}, {1, WARRIOR, 7, 5}}).settle(1)[1].goal == 5 * 16 + 7, "escorted Settler settles beside unallied major")
assert(guarded({{2, WARRIOR, 8, 5}, {1, WARRIOR, 7, 5}}).settle(1)[1].goal == 5 * 16 + 7)
assert(guarded({{6, WARRIOR, 8, 5}}).settle(1)[1].goal ~= 5 * 16 + 7, "barbarians")
assert(guarded({{6, SCOUT, 8, 5}}).settle(1)[1].goal == 5 * 16 + 7, "their Scout is harmless")
h = guarded({{2, WARRIOR, 8, 5}})
h.units[2].hidden = true
assert(h.settle(1)[1].goal == 5 * 16 + 7, "nobody knows of a soldier that is not seen")

if escorts then
    -- With a soldier at its side it passes an enemy that stops it alone, and both arrive.
    local lines = put(plain(16, 11), 7, 5, "P")
    local function away(more) return world(lines, {cities = {{1, 3, 5}}, units = more}) end
    h = away({{1, SETTLER, 3, 5}, {1, WARRIOR, 3, 5}, {6, WARRIOR, 8, 6}})
    h:go(3, function(w)
        local settler, soldier = w.units[1], w.units[2]
        assert(not settler or settler.x == soldier.x and settler.y == soldier.y, "side by side")
    end)
    assert(h.founded and h.founded.x == 7 and h.founded.y == 5 and h.founded.turn == 32)
    assert(h.units[2].x == 7 and h.units[2].y == 5, "the soldier stays as the garrison for this turn")
    -- One that is near joins it without a delay. A Scout is no soldier, nor is one that is badly hurt.
    h = away({{1, SETTLER, 3, 5}, {1, WARRIOR, 4, 6}})
    h:go(1)
    assert(h.units[1].x == 5 and h.units[2].x == h.units[1].x and h.units[2].y == h.units[1].y, "both on one tile")
    -- Whether it moved the turn before does not matter, nor whether it stopped beside an enemy then.
    h = away({{1, SETTLER, 3, 5}, {1, WARRIOR, 4, 6}})
    for i = 1, 2 do h.units[i].shown, h.units[i].held = 0, true end
    assert(h.settle(1)[1].guard == 2 and #h.settle(1)[1].steps > 0, "news of the turn before")
    h = away({{1, SETTLER, 3, 5}, {1, SCOUT, 4, 6}})
    assert(h.settle(1)[1].guard == nil)
    h = away({{1, SETTLER, 3, 5}, {1, WARRIOR, 4, 6}})
    h.units[2].damage = 60
    assert(h.settle(1)[1].guard == nil)
    -- Alone in the open and in reach of an enemy it turns away, and with no other way out it goes home and waits there.
    local function far(w, steps, x, y) local plot = w.plots[steps[#steps]] return apart(plot.x, plot.y, x, y) end
    h = world(lines, {cities = {{1, 3, 5}}, units = {{1, SETTLER, 5, 5}, {6, WARRIOR, 7, 5}}})
    assert(far(h, h.settle(1)[1].steps, 7, 5) > 2, "out of its reach")
    h = world(lines, {cities = {{1, 3, 5}}, units = {{1, SETTLER, 5, 5}, {6, WARRIOR, 7, 5}, {6, WARRIOR, 5, 7}, {6, WARRIOR, 5, 3}, {6, WARRIOR, 3, 7}, {6, WARRIOR, 3, 3}}})
    order = h.settle(1)[1]
    assert(order and order.wait and order.steps[#order.steps] == h.at(3, 5).index, "home")
    h:go(1)
    assert(h.units[1].x == 3 and h.units[1].y == 5)
    order = h.settle(1)[1]
    assert(#order.steps == 0 and order.wait, "nobody takes it in the city")
    -- A soldier from farther away comes for it. Then they go.
    h:unit(1, WARRIOR, 0, 9)
    order = h.settle(1)[1]
    assert(order.guard == 7 and #order.way > 2, "called")
    -- But not from a city that needs it itself.
    h = world(lines, {cities = {{1, 3, 5}, {1, 3, 9}}, units = {{1, SETTLER, 5, 5}, {1, WARRIOR, 3, 9}, {6, WARRIOR, 6, 5}, {6, WARRIOR, 5, 9}}})
    order = h.settle(1)[1]
    assert(order and not order.guard, "that city has an enemy near")
    -- With a badly hurt soldier it is as good as alone: both get out of the enemy's reach.
    h = world(lines, {cities = {{1, 3, 5}}, units = {{1, SETTLER, 5, 5}, {1, WARRIOR, 5, 5}, {6, WARRIOR, 7, 5}}})
    h.units[2].damage = 60
    order = h.settle(1)[1]
    assert(far(h, order.steps, 7, 5) > 2 and order.guard == 2)
    h:go(1)
    assert(h.units[1].x == h.units[2].x and h.units[1].y == h.units[2].y, "they stay together")
    -- An enemy that went out of sight a turn ago still counts, one gone for two turns does not.
    h = world(lines, {cities = {{1, 3, 5}}, units = {{1, SETTLER, 3, 5}, {6, WARRIOR, 8, 5}}})
    assert(h.settle(1)[1].goal ~= 5 * 16 + 7)
    local function lost(turns)
        local w = world(lines, {cities = {{1, 3, 5}}, units = {{1, SETTLER, 3, 5}, {6, WARRIOR, 8, 5}}})
        w.settle(1)
        w.units[2].hidden, w.turn = true, w.turn + turns
        return w.at(7, 5), w
    end
    local spot, w = lost(1)
    assert(w.peril(w.players[1], spot) == 0.5, "it may be there yet")
    local looks = w.looks
    assert(w.peril(w.players[1], spot, true) == 0.12, "the escort can change")
    assert(looks > 0 and w.looks == looks, "the same center adds no more tiles this turn")
    local sights = w.sights
    w.turn = w.turn + 1
    assert(w.peril(w.players[1], spot) == 0 and w.sights > sights, "look again next turn")
    assert(w.looks == looks, "only the plot indices survive across turns")
    -- These centers are 1,024 indices apart. Reusing the slot must not
    -- send a search on the other end of the map back to the first center.
    local tall = world(plain(16, 68), {cities = {{1, 3, 5}}, units = {{6, WARRIOR, 6, 65}}})
    assert(tall.peril(tall.players[1], tall.at(5, 1)) == 0)
    assert(tall.peril(tall.players[1], tall.at(5, 65)) == 0.5)
    spot, w = lost(2)
    assert(w.peril(w.players[1], spot) == 0)
    -- What a soldier on the tile is worth, and that ships threaten only who is at sea.
    h = world(lines, {cities = {{1, 3, 5}}, units = {{6, WARRIOR, 9, 5}, {1, WARRIOR, 8, 5}, {1, WARRIOR, 7, 5}}})
    assert(h.peril(h.players[1], h.at(8, 5)) == 0.12 and h.peril(h.players[1], h.at(7, 5)) == 0.01 and h.peril(h.players[1], h.at(6, 5)) == 0)
    assert(h.peril(h.players[1], h.at(8, 4)) == 0.5 or h.peril(h.players[1], h.at(8, 4)) == 0.14)
    h = world({("p"):rep(10), ("p"):rep(10), ("c"):rep(10), ("c"):rep(10)}, {cities = {{1, 1, 0}}, units = {{6, 3, 5, 2}}})
    assert(h.peril(h.players[1], h.at(5, 1)) == 0 and h.peril(h.players[1], h.at(6, 2)) == 0.5, "a ship")
    -- An enemy comes near and this is a good place as well: it founds the city right here. On poor land it does not.
    h = world(put(put(plain(18, 11), 7, 5, "P"), 9, 5, "P"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 7, 5}}, silk = {["12,5"] = true}})
    assert(h.settle(1)[1].goal == h.at(9, 5).index, "silk is worth the way")
    h:unit(6, WARRIOR, 9, 6)
    h.turn = h.turn + 1
    order = h.settle(1)[1]
    assert(order.goal == h.at(7, 5).index and #order.steps == 0 and not order.wait, "here and now")
    h:go(1)
    assert(h.founded and h.founded.x == 7 and h.founded.y == 5, "without another step")
    -- Its companion was on the way to a place beside that one, and looks for another at once.
    h = world(put(put(put(plain(18, 13), 7, 5, "P"), 9, 5, "P"), 6, 8, "P"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 7, 5}, {1, SETTLER, 5, 9}}, silk = {["12,5"] = true}})
    local both = h.settle(1)
    assert(both[1].goal == h.at(9, 5).index and both[2].goal == h.at(6, 8).index)
    h:unit(6, WARRIOR, 9, 6)
    h.turn = h.turn + 1
    both = h.settle(1)
    assert(both[1].goal == h.at(7, 5).index and #both[1].steps == 0, "here and now")
    assert(both[2] and both[2].goal ~= h.at(6, 8).index, "not beside it")
    h = world(put(plain(16, 11, "d"), 12, 5, "P"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 8, 5}, {6, WARRIOR, 10, 5}}})
    order = h.settle(1)[1]
    assert(not order or order.goal ~= h.at(8, 5).index or #order.steps > 0 or order.lost, "a desert is no place for a city")
    -- A person's soldier takes a Settler that walks alone as soon as the person declares war, so in peace too it is kept away
    -- from, or a soldier goes along. That holds for a rival that is not behind as well.
    for _, science in ipairs({0, 99}) do
        local function beside(more, options)
            local all = options or {}
            all.cities, all.units = {{1, 3, 5}}, more
            local w = world(lines, all)
            w.science = science
            return w
        end
        local function shadowed(options) return beside({{1, SETTLER, 5, 5}, {0, WARRIOR, 7, 5}}, options) end
        h = shadowed()
        assert(far(h, h.settle(1)[1].steps, 7, 5) > 2, "out of the reach of a person's Warrior")
        h = shadowed({friends = {[0] = true}})
        assert(h.settle(1)[1].goal == 5 * 16 + 7 and #h.settle(1)[1].steps > 0, "no war is possible with a friend")
        -- Computer neighbors capable of declaring war are treated symmetrically with human neighbors.
        for _, unallied in ipairs({{people = {}}, {people = {[0] = true, [1] = true, [2] = true}, own = true}}) do
            h = shadowed(unallied)
            if unallied.own then h.units[2].owner = 2 end
            assert(far(h, h.settle(1)[1].steps, 7, 5) > 2, "computer and human neighbors follow the same rule")
        end
        h = shadowed({people = {[0] = true, [1] = true, [2] = true}, friends = {[2] = true}, own = true})
        h.units[2].owner = 2
        assert(h.settle(1)[1].goal == 5 * 16 + 7 and #h.settle(1)[1].steps > 0, "a friend's Warrior is safe")
        h = shadowed()
        h.units[2].hidden = true
        assert(h.settle(1)[1].goal == 5 * 16 + 7, "nobody knows of it")
        -- One that stays beside the way for good: the Settler goes with a soldier and founds its city.
        h = beside({{1, SETTLER, 5, 5}, {1, WARRIOR, 3, 5}, {0, WARRIOR, 7, 6}})
        h:go(6, function(w)
            local settler, soldier = w.units[1], w.units[2]
            assert(not settler or w.at(settler.x, settler.y):IsCity() or w.peril(w.players[1], w.at(settler.x, settler.y), false, true) <= 0.12,
                "never alone beside the person's Warrior")
            assert(soldier, "its own Warrior")
        end)
        assert(h.founded, "the city stands within six turns")
        -- The person's Warrior keeps beside the Settler, as in the game where one was lost: each turn it goes next to it. When
        -- the rival's turn ends, the Settler has a soldier with it, is in the city or out of the Warrior's reach.
        h = beside({{1, SETTLER, 3, 5}, {1, WARRIOR, 1, 7}, {0, WARRIOR, 6, 8}})
        h:go(9, function(w)
            local settler, soldier, stranger = w.units[1], w.units[2], w.units[3]
            if not settler then return end
            local function gap(plot) return apart(plot.x, plot.y, settler.x, settler.y) end
            assert(soldier.x == settler.x and soldier.y == settler.y or w.at(settler.x, settler.y):IsCity() or gap(stranger) > 2,
                "alone in its reach on turn " .. w.turn)
            local best
            for index = 0, 16 * 11 - 1 do
                local plot = w.plots[index]
                if apart(plot.x, plot.y, stranger.x, stranger.y) <= 2 and gap(plot) > 0 and not plot:IsCity() and (not best or gap(plot) < gap(best)) then best = plot end
            end
            stranger.x, stranger.y = best.x, best.y
        end)
        assert(h.founded, "and the city is founded all the same")
        -- A Builder works on: only a war makes it leave.
        h = beside({{0, WARRIOR, 8, 5}})
        local spot = h.at(7, 5)
        assert(h.peril(h.players[1], spot) == 0 and select(2, h.peril(h.players[1], spot)) == true)
        assert(h.peril(h.players[1], spot, false, true) == 0.5 and h.peril(h.players[1], spot, true, true) == 0.12)
        assert(select(2, h.peril(h.players[1], h.at(4, 5))) == true and select(2, h.peril(h.players[1], h.at(3, 5))) == false, "four tiles")
        h.war[0], h.turn = true, h.turn + 1
        assert(h.peril(h.players[1], spot) == 0.5, "at war it counts for everybody")
    end
    -- A rival that is not behind only keeps away from the enemies it sees: no soldier goes along, none is called, and with
    -- its way closed and an enemy near a Settler is left to Civ VI's AI.
    local function rich(more)
        local w = away(more)
        w.science = 99
        return w
    end
    h = rich({{1, SETTLER, 3, 5}, {1, WARRIOR, 3, 5}, {1, WARRIOR, 4, 6}})
    order = h.settle(1)[1]
    assert(order.goal == 5 * 16 + 7 and #order.steps > 0 and not order.guard, "alone")
    h = rich({{1, SETTLER, 3, 5}, {6, WARRIOR, 8, 5}})
    assert(h.settle(1)[1].goal ~= 5 * 16 + 7, "an enemy one tile from it")
    h.turn = h.turn + 1
    local other = h.settle(1)[1].goal
    assert(other ~= 5 * 16 + 7)
    h = rich({{1, SETTLER, 3, 5}, {6, WARRIOR, 8, 5}})
    h.units[2].hidden = true
    assert(h.settle(1)[1].goal == 5 * 16 + 7, "what it does not see it does not fear")
    h = rich({{1, SETTLER, 3, 5}, {6, WARRIOR, 8, 5}, {1, WARRIOR, 7, 5}})
    assert(h.settle(1)[1].goal == 5 * 16 + 7, "a soldier of its own holds the place")
    h = rich({{1, SETTLER, 5, 5}, {6, WARRIOR, 5, 7}})
    h.reach = function() return {} end
    assert(#h.settle(1) == 0, "in danger: Civ VI's AI takes it away")
    h = rich({{1, SETTLER, 5, 5}})
    h.reach = function() return {} end
    assert(h.settle(1)[1].wait, "else it waits for its way")
end

-- The way is closed: it waits for three turns, then takes another place, and not the old one for eight turns.
h = world(put(plain(16, 11), 7, 5, "P"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 3, 5}}})
h:go(1)
local first, x, y = h.settle(1)[1].goal, h.units[1].x, h.units[1].y
assert(first == 5 * 16 + 7 and x > 3)
for index, plot in pairs(h.plots) do if apart(x, y, plot.x, plot.y) == 1 then h.closed[index] = true end end
local env_reach = h.reach
h.reach = function() return {} end
for turn = 1, 3 do
    local wait = h.settle(1)[1]
    assert(wait.goal == first and wait.wait and #wait.steps == 0, "it waits")
    h.turn = h.turn + 1
end
h.closed, h.reach = {}, env_reach
local other = h.settle(1)[1]
assert(other.goal ~= first and #other.steps > 0, "somewhere else")

-- A rival with one city, on a hill in a bend of a river, a Settler in it and a Builder on the first tile of the Settler's way, as on
-- turn two of every Deity game. No two of these people share a tile. In one game the Settler stood in the city for twelve turns
-- and the Builder, who wanted to go through the city, for thirteen: the script added the hill and the river to the price of the
-- jump, and at a city neither costs anything.
local function bend(more)
    local all = more or {}
    all.cities, all.moat = {{1, 3, 5}}, {["3,5"] = true}
    all.units = all.units or {{1, SETTLER, 3, 5}, {1, BUILDER, 4, 5}}
    return world(put(put(plain(16, 11), 7, 5, "P"), 3, 5, "h"), all)
end
for _, science in ipairs({0, 99}) do
    h = bend()
    h.science = science
    h:go(1)
    assert(h.told[1].goal == h.at(7, 5).index and h.told[1].steps[1] == h.at(4, 5).index, "over the Builder's tile")
    assert(h.units[1].x == 5 and h.units[1].y == 5 and h.units[1].shown == 0, "past him, with both of its moves")
    h:go(2)
    assert(h.founded and h.founded.x == 7 and h.founded.turn == 32)
    -- Should the game not let it jump, it steps aside the next turn.
    h = bend()
    h.science, h.nailed = science, true
    h:go(1)
    assert(h.units[1].x == 3 and h.units[1].y == 5, "held up")
    h:go(1)
    assert(apart(h.units[1].x, h.units[1].y, 3, 5) == 1, "by another tile")
    h:go(4)
    assert(h.founded and h.founded.x == 7 and h.founded.y == 5 and h.founded.turn <= 34)
    -- If the Builder has left by then it goes straight on.
    h = bend()
    h.science, h.nailed = science, true
    h:go(1)
    h.units[2].x, h.units[2].y = 9, 9
    h:go(1)
    assert(h.units[1].x == 5 and h.units[1].y == 5, "nobody is in its way any more")
    -- How far it gets is the game's word, also where our own sum of the prices is higher.
    h = world(put(put(put(plain(16, 11), 9, 5, "P"), 6, 5, "h"), 7, 5, "h"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 5, 5}, {1, BUILDER, 6, 5}}})
    h.science, h.light = science, true
    h:go(1)
    assert(h.told[1].goal == h.at(9, 5).index and h.units[1].x == 7 and h.units[1].y == 5, "over the hills")
end

-- A place falls, for a city that nobody knew of stands near it. The Settler that was on the way there takes another one, but not
-- the one that its companion is on the way to nor one beside that. In one game both then changed their minds.
h = world(put(put(plain(20, 11), 7, 5, "P"), 13, 5, "P"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 9, 5}, {1, SETTLER, 14, 7}}})
two = h.settle(1)
assert(two[1].goal == h.at(7, 5).index and two[2].goal == h.at(13, 5).index)
h:city(5, 8, 3)
h.turn = h.turn + 1
local aims = {}
for _, job in ipairs(h.settle(1)) do aims[job.unit] = h.plots[job.goal] end
assert(aims[2] == h.at(13, 5), "the second keeps its place")
assert(aims[1] and apart(aims[1].x, aims[1].y, 8, 3) >= 4 and apart(aims[1].x, aims[1].y, 13, 5) >= 4, "and the first one leaves it alone")

-- A mountain range with a pass, and another pass far away. A stranger steps into the near one: the Settler waits a turn for him
-- instead of turning back at once. If he stays it goes around, and where a wall comes into sight it does not wait at all.
local range = plain(18, 11)
for y = 0, 9 do if y ~= 5 then put(range, 8, y, "m") end end
put(range, 10, 5, "P")
for _, science in ipairs({0, 99}) do
    local function meets(change)
        local w = world(range, {cities = {{1, 3, 5}}, units = {{1, SETTLER, 4, 5}}, crowd = true})
        w.science = science
        w:go(1)
        assert(w.told[1].goal == w.at(10, 5).index and w.units[1].x == 6 and w.units[1].y == 5, "two tiles from the pass")
        change(w)
        w:go(1)
        return w, w.units[1]
    end
    local w, settler = meets(function(w) w:unit(5, WARRIOR, 8, 5) end)
    assert(settler.x == 6 and settler.y == 5 and settler.shown == 0 and w.told[1].wait, "it waits, and Civ VI's AI does not lead it away")
    w.units[2].x = 12
    w:go(3)
    assert(w.founded and w.founded.x == 10 and w.founded.y == 5 and w.founded.turn == 34, "one turn late")
    w, settler = meets(function(w) w:unit(5, WARRIOR, 8, 5) end)
    w:go(1)
    assert(settler.y > 5, "around, by the other pass")
    w:go(12)
    assert(w.founded and w.founded.x == 10 and w.founded.y == 5)
    w, settler = meets(function(w) w.closed[w.at(8, 5).index] = true end)
    assert(settler.y > 5, "around at once")
    w, settler = meets(function(w)
        w.closed[w.at(8, 5).index] = true
        w:unit(5, WARRIOR, 7, 7).hidden = true
    end)
    assert(settler.y > 5, "nobody knows of a stranger who is not seen")
    -- Nor does it wait beside an enemy.
    w, settler = meets(function(w)
        w.war[5] = true
        w:unit(5, WARRIOR, 8, 5)
    end)
    assert(settler.x ~= 6 or settler.y ~= 5, "away from there")
    -- A turn without any way does not make it forget how near it was.
    w, settler = meets(function(w) w.closed[w.at(8, 5).index], w.closed[w.at(8, 10).index] = true, true end)
    assert(settler.x == 6 and settler.y == 5, "there is no way")
    w.closed = {}
    w:unit(5, WARRIOR, 8, 5)
    w:go(1)
    assert(settler.x == 6 and settler.y == 5 and w.told[1].goal == w.at(10, 5).index, "it waits for him")
    -- One that comes and goes does not hold it up for good.
    w = meets(function(w) w:unit(5, WARRIOR, 8, 5) end)
    for turn = 1, 7 do
        w.units[2].x = turn % 3 < 2 and 8 or 12
        w:go(1)
    end
    assert(w.founded, "a city on one side or the other")
    -- The game does not let it into the pass, for somebody whom it does not see or for another reason, and there is no other
    -- way: after three turns it takes another place.
    for _, reason in ipairs({"hidden", "denied"}) do
        w, settler = meets(function(w)
            w.closed[w.at(8, 10).index] = true
            if reason == "hidden" then w:unit(5, WARRIOR, 8, 5).hidden = true else w.denies = w.at(8, 5).index end
        end)
        w:go(1)
        assert(settler.x == 7 and w.told[1].goal == w.at(10, 5).index, reason)
        w:go(4)
        assert(not w.told[1] or w.told[1].goal ~= w.at(10, 5).index, "elsewhere: " .. reason)
    end
end
-- Where it waits for a stranger it founds no city, though the land is not bad there.
h = world(range, {cities = {{1, 1, 5}}, units = {{1, SETTLER, 4, 5}}, crowd = true})
h:go(1)
h:unit(5, WARRIOR, 8, 5)
h:go(1)
assert(not h.founded and h.told[1].goal == h.at(10, 5).index and h.told[1].wait, "it keeps to its goal")

-- The game refuses the place once it is there: it goes elsewhere.
h = world(put(plain(16, 11), 7, 5, "P"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 3, 5}}, refuses = {["7,5"] = true}})
h:go(8)
assert(h.founded and not (h.founded.x == 7 and h.founded.y == 5))
-- Civ VI's own AI has its turn after the script: a Settler that still has moves is led away by the time the rival's next turn
-- comes. In one game of three a Settler walked to and fro like that to the end, beside a city-state it had not seen.
local function restless(w)
    for _, unit in pairs(w.units) do
        if unit.owner == 1 and unit.kind == SETTLER and unit.moves > 0 then unit.x, unit.moves = unit.x + (unit.x >= 7 and -2 or 2), 0 end
    end
end
for _, science in ipairs({0, 99}) do
    h = world(put(plain(16, 11), 7, 5, "P"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 3, 5}}, refuses = {["7,5"] = true}})
    h.science = science
    h:go(12, restless)
    assert(h.founded and not (h.founded.x == 7 and h.founded.y == 5), "a city elsewhere")
end

-- An oasis, a natural wonder that one can walk on or burnt forest: the game has no city there, so nobody goes.
h = world(put(plain(16, 11), 7, 5, "P"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 3, 5}}, feature = {["7,5"] = 2}})
assert(info.Features[2].Settlement == false and h.settle(1)[1].goal ~= h.at(7, 5).index)
h = world(put(plain(16, 11), 7, 5, "P"), {cities = {{1, 3, 5}}, units = {{1, SETTLER, 3, 5}}, feature = {["7,5"] = 0}})
assert(h.settle(1)[1].goal == h.at(7, 5).index, "in a jungle it may stand")

-- Good land in sight over a strait does not hide the one place that it can reach.
local shores = {}
for y = 1, 4 do shores[y] = ("p"):rep(26) end
for y = 5, 7 do shores[y] = ("c"):rep(26) end
for y = 8, 12 do shores[y] = ("P"):rep(26) end
h = world(shores, {cities = {{1, 13, 1}}, units = {{1, SETTLER, 13, 1}}})
assert(h.settle(1)[1] and h.plots[h.settle(1)[1].goal].y < 4, "on its own island")
h = world(shores, {cities = {{1, 13, 1}}, units = {{1, SETTLER, 13, 3}}, techs = {TECH_SHIPBUILDING = true}})
assert(h.plots[h.settle(1)[1].goal].y > 6, "over the strait once its people go to sea")

-- At sea it keeps out of an enemy ship's reach on the water too. It used to wait beside the ship until it was taken, for only
-- land counted as safe, and that of a rival that is not behind did not look at ships at all.
local sound = {}
for y = 1, 2 do sound[y] = ("d"):rep(20) end
for y = 3, 11 do sound[y] = ("c"):rep(20) end
for y = 12, 14 do sound[y] = ("P"):rep(20) end
for _, science in ipairs({0, 99}) do
    h = world(sound, {cities = {{1, 3, 0}}, units = {{1, SETTLER, 6, 6}, {6, 3, 6, 9}}, techs = {TECH_SHIPBUILDING = true}})
    h.science = science
    h:go(8, function(w)
        local settler, ship = w.units[1], w.units[2]
        if not settler then return end
        assert(not w.at(settler.x, settler.y):IsWater() or apart(settler.x, settler.y, ship.x, ship.y) > 2, "out of its reach")
        local x, y, far
        for _, plot in pairs(w.plots) do -- the galley comes after it, three tiles a turn
            local rest = apart(plot.x, plot.y, settler.x, settler.y)
            if plot:IsWater() and apart(plot.x, plot.y, ship.x, ship.y) <= 3 and rest > 0 and (not far or rest < far) then x, y, far = plot.x, plot.y, rest end
        end
        ship.x, ship.y = x, y
    end)
    assert(h.founded and h.founded.y > 10, "and it lands")
end
h = world(sound, {cities = {{1, 3, 0}}, units = {{1, SETTLER, 6, 6}, {6, 3, 5, 7}}, techs = {TECH_SHIPBUILDING = true}})
order = h.settle(1)[1]
assert(order.steps[1] and apart(h.plots[order.steps[#order.steps]].x, h.plots[order.steps[#order.steps]].y, 5, 7) > 2, "away from a ship beside it")

-- A barbarian in his camp guards the only way round the mountains. Every other turn the Settler stepped to the tile nearest to
-- its goal, a dead end, and back, to the end of the game. Now it gives that land up and founds its city on this side.
local ridge = plain(16, 12, "d")
for y = 0, 8 do put(ridge, 8, y, "m") end
for y = 3, 7 do for x = 9, 13 do put(ridge, x, y, "p") end end
put(ridge, 10, 5, "P")
for y = 9, 11 do for x = 0, 3 do put(ridge, x, y, "p") end end
for _, science in ipairs({0, 99}) do
    h = world(ridge, {cities = {{1, 3, 5}}, units = {{1, SETTLER, 6, 5}, {6, WARRIOR, 8, 10}}})
    h.science = science
    h:go(14)
    assert(h.founded and h.founded.x < 8, "a city on this side of the mountains")
    h = world(ridge, {cities = {{1, 3, 5}}, units = {{1, SETTLER, 6, 5}}})
    h.science = science
    h:go(8)
    assert(h.founded and h.founded.x == 10 and h.founded.y == 5, "with the way open it goes there")
end

-- No good place: two looks later a poor one will do, and it does not look every turn.
h = world(plain(9, 5, "d"), {cities = {{1, 0, 2}}, units = {{1, SETTLER, 1, 2}}})
assert(#h.settle(1) == 0, "nothing worth ten")
h.turn = h.turn + 3
assert(#h.settle(1) == 0)
h.turn = h.turn + 3
h = world(put(put(put(plain(9, 5, "d"), 5, 2, "p"), 5, 1, "p"), 6, 2, "p"), {cities = {{1, 0, 2}}, units = {{1, SETTLER, 1, 2}}})
local poor = {}
for turn = 1, 8 do poor[turn] = h.settle(1)[1] and h.settle(1)[1].goal or false h.turn = h.turn + 1 end
assert(not poor[1] and not poor[6] and poor[7], "the third look takes it")

-- Free places: how many more cities there is room for, less the Settlers that have none yet.
do
    local w = world(plain(24, 11, "P"), {cities = {{1, 3, 5}}, silk = {["7,5"] = true}})
    local player, asks = w.players[1], 0
    player:GetResources().GetResourceAmount = function() asks = asks + 1 return 0 end
    w.places(player, 3)
    assert(asks == 1, "overlapping sites ask about the same silk once")
    w.at(7, 5).seen, w.turn = false, w.turn + 4
    w.places(player, 3)
    assert(asks == 1, "no resource from an unrevealed plot")
    w.at(7, 5).seen, w.turn = true, w.turn + 4
    w.places(player, 3)
    assert(asks == 2, "a new search checks the stock again")
    w.land["7,5"], w.turn = 2, w.turn + 4
    w.places(player, 3)
    assert(asks == 2, "a rival's new border takes the silk out of the running")
end
h = world(plain(24, 11, "P"), {cities = {{1, 3, 5}}})
assert(h.places(h.players[1], 3) == 3, "room for as many as it is asked about")
h = world(plain(12, 9, "P"), {cities = {{1, 3, 4}}})
local free = h.places(h.players[1], 9)
assert(free > 1 and free < 9, "as many as fit")
h = world(plain(12, 9, "P"), {cities = {{1, 3, 4}}, units = {{1, SETTLER, 3, 4}}})
assert(h.places(h.players[1], 9) == free - 1, "one of them is for the Settler that has none yet")
h = world(plain(12, 9, "P"), {cities = {{1, 3, 4}}, units = {{1, SETTLER, 3, 4}}})
h.settle(1)
assert(h.places(h.players[1], 9) <= free - 1, "or the one it is on the way to")
h = world(plain(12, 9), {cities = {{1, 3, 4}}})
assert(h.places(h.players[1], 9) == 0, "poor land is no reason to train a Settler")
h = world(plain(5, 5, "P"), {cities = {{1, 2, 2}}})
assert(h.places(h.players[1], 3) == 0, "a full island")
h = world(plain(24, 5, "P"), {cities = {{1, 2, 2}, {2, 8, 2, 9}}})
assert(h.places(h.players[1], 3) == 0, "shut in by a neighbor")
h = world({("p"):rep(6) .. ("c"):rep(4) .. ("P"):rep(8), ("p"):rep(6) .. ("c"):rep(4) .. ("P"):rep(8), ("p"):rep(6) .. ("c"):rep(4) .. ("P"):rep(8),
    ("p"):rep(6) .. ("c"):rep(4) .. ("P"):rep(8), ("p"):rep(6) .. ("c"):rep(4) .. ("P"):rep(8)}, {cities = {{1, 3, 2}}})
assert(h.places(h.players[1], 3) == 0, "not over water before Shipbuilding")
h.techs.TECH_SHIPBUILDING, h.turn = true, h.turn + 4
assert(h.places(h.players[1], 3) > 0)
h = world({("p"):rep(6) .. ("o"):rep(4) .. ("P"):rep(8), ("p"):rep(6) .. ("o"):rep(4) .. ("P"):rep(8), ("p"):rep(6) .. ("o"):rep(4) .. ("P"):rep(8),
    ("p"):rep(6) .. ("o"):rep(4) .. ("P"):rep(8), ("p"):rep(6) .. ("o"):rep(4) .. ("P"):rep(8)}, {cities = {{1, 3, 2}}, techs = {TECH_SHIPBUILDING = true}})
assert(h.places(h.players[1], 3) == 0, "not over the ocean before Cartography")
h.techs.TECH_CARTOGRAPHY, h.turn = true, h.turn + 4
assert(h.places(h.players[1], 3) > 0)

-- The first city is Civ VI's own affair, unless none comes: from the fourth turn on this script lands the people.
h = world({"cccppppppp", "cccppppppp", "cccppppppp", "cccppppppp", "cccppppppp"}, {turn = 3, units = {{1, SETTLER, 1, 2}}})
assert(#h.settle(1) == 0)
h.turn = 5
h:go(8)
assert(h.founded and not h.at(h.founded.x, h.founded.y):IsWater())

-- A strategic deposit whose reveal technology is still unknown adds nothing to a site, even if IsResourceVisible is true.
do
    info.Technologies.TECH_BRONZE_WORKING = {Index = 2, TechnologyType = "TECH_BRONZE_WORKING"}
    info.Technologies[2] = info.Technologies.TECH_BRONZE_WORKING
    info.Resources.RESOURCE_IRON.PrereqTech = "TECH_BRONZE_WORKING"
    local w = world(plain(12, 7), {cities = {{1, 2, 3}}, iron = {["7,3"] = true}})
    local score = assert(picks:match("(local tileYields.-\nend\n)"))
    local land = setfenv(assert(loadstring(score .. "return landValue")), w.env)()
    local hidden = land(w.players[1], 1, w.at(7, 3))
    assert(hidden.gain == nil and hidden.resource == nil, "unrevealed Iron scores no strategic bonus before Bronze Working")
    w.techs.TECH_BRONZE_WORKING = true
    local revealed = land(w.players[1], 1, w.at(7, 3))
    assert(revealed.gain == 1.5 and revealed.resource == info.Resources.RESOURCE_IRON.Index, "revealed Iron scores once Bronze Working is known")
    info.Resources.RESOURCE_IRON.PrereqTech = nil
    info.Technologies.TECH_BRONZE_WORKING, info.Technologies[2] = nil, nil
end
-- A newly founded foreign city in stale fog is unseen until actively sighted,
-- and once sighted stays remembered when fog closes back over it.
do
    local fogMap = put(plain(16, 11), 7, 5, "P")
    local w = world(fogMap, {cities = {{1, 2, 5}}, units = {{1, SETTLER, 4, 5}}})
    for _, plot in pairs(w.plots) do
        if apart(plot.x, plot.y, 10, 5) <= 2 then plot.foggy = true end
    end
    w:city(0, 10, 5, 6)
    assert(w.settle(1)[1].goal == w.at(7, 5).index, "unseen fog city is not detected before active sight")
    for _, plot in pairs(w.plots) do plot.foggy = false end
    w.turn = w.turn + 1
    assert(w.settle(1)[1].goal ~= w.at(7, 5).index, "actively sighted city blocks adjacent settling")
    for _, plot in pairs(w.plots) do
        if apart(plot.x, plot.y, 10, 5) <= 2 then plot.foggy = true end
    end
    w.turn = w.turn + 1
    assert(w.settle(1)[1].goal ~= w.at(7, 5).index, "last-seen city stays remembered after re-entering fog")
end
print("workshop_settle_test: ok")
