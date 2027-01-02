-- A strict stand-in for Civilization VI, for `play.py`. Two rivals and a human player
-- on the rules of a real ruleset. What the scripts ask must make sense there and what
-- they order must be allowed, or it is a problem. The pace is invented: an order is
-- done on the next turn, or in every other game after what it costs. In every third game the
-- rival's own AI takes a city back the turn after an order, as in Civ VI. Wars, sieges, launches,
-- religions and debts come and go by seed. The land lies still: hills, woods, resources, mountains, a sea in the east. Units
-- walk on it a tile at a time, Builders improve it, Settlers found cities where the game would let them.
local tables, options = ...
local problems, counts, turn = {}, {}, 0
local said = {}
local function problem(text)
    text = tostring(text):match("^[^\n]*")
    if not said[text] then
        said[text] = true
        problems[#problems+1] = turn .. " " .. text
    end
end
-- Old online saves, a game set to Firaxis and the even slots of a split game belong to the
-- game's own AI. While the scripts answer for such a rival they may not order, say or keep a thing.
-- Player 0 is the person. The scripts may tell this one something, unless the whole game is left alone.
local playing, assessing
local network = options.table == "network"
-- With `options.record`, every order as text, for `play.same`.
local orders = {}
local function leftAlone(id)
    return options.table == "online" or options.lineup == "firaxis" or options.lineup == "split" and id > 0 and id % 2 == 0
end
local function record(...)
    if options.record then orders[#orders+1] = table.concat({"turn", turn, "rival", tostring(playing), ...}, " ") end
end
-- A peer may choose the same strategy today but store a different one for
-- the next turn. Include the target and value type, even on a repeated write.
local function saving(scope, id, key, value)
    if not options.peerCheck then return end
    local text = type(value) == "number" and string.format("%.17g", value) or tostring(value)
    record("property", scope, tostring(id), #key, key, type(value), text)
end
local function count(what, which)
    counts[what] = (counts[what] or 0) + 1
    record(what, tostring(which))
    if playing and leftAlone(playing) then problem("a rival of the original AI got an order: " .. what) end
    if playing and network then problem("direct order in a network game: " .. what) end
end
local function constant(value) return function() return value end end

-- The rules, as `GameInfo` shows them: by index, by name, by hash, or in order.
for _, info in pairs(tables) do
    local rows, names, hashes = info.rows, info.names, info.hashes
    setmetatable(info, {
        __call = function()
            local i = -1
            return function() i = i + 1 return rows[i] end
        end,
        __index = function(_, key)
            if type(key) == "number" then return rows[key] or hashes[key] end
            return names[key]
        end,
    })
end
local function byIndex(kind, index, call)
    local row = type(index) == "number" and tables[kind].rows[index]
    return row or error(call .. " asks about no such row of " .. kind .. ": " .. tostring(index), 0)
end
local function byHash(kind, hash, call)
    local row = type(hash) == "number" and tables[kind].hashes[hash]
    return row or error(call .. " wants a hash of " .. kind .. ", not " .. tostring(hash), 0)
end
-- What a city can build, by its hash.
local function item(hash)
    return tables.Buildings.hashes[hash] or tables.Districts.hashes[hash] or tables.Projects.hashes[hash] or tables.Units.hashes[hash]
end
-- Many rows for one name: {A = {B, C}}.
local function grouped(kind, from, to)
    local result = {}
    if tables[kind] then
        for row in tables[kind]() do
            result[row[from]] = result[row[from]] or {}
            table.insert(result[row[from]], row[to])
        end
    end
    return result
end
local techNeeds = grouped("TechnologyPrereqs", "Technology", "PrereqTech")
local civicNeeds = grouped("CivicPrereqs", "Civic", "PrereqCivic")
local buildingNeeds = grouped("BuildingPrereqs", "Building", "PrereqBuilding")
local projectNeeds = grouped("ProjectPrereqs", "ProjectType", "PrereqProjectType")
local rulesOut = grouped("MutuallyExclusiveBuildings", "Building", "MutuallyExclusiveBuilding")
local obsoleteBy = grouped("ObsoletePolicies", "PolicyType", "ObsoletePolicy")
local uniques, replaces = {}, {}
for kind, prefix in pairs({BuildingReplaces = "Building", DistrictReplaces = "District"}) do
    for row in tables[kind]() do
        local own, common = row["CivUnique" .. prefix .. "Type"], row["Replaces" .. prefix .. "Type"]
        replaces[own], uniques[common] = common, uniques[common] or {}
        table.insert(uniques[common], own)
    end
end

-- The situation. It changes every seven turns.
local state = options.seed * 7919 + 17
local function chance(n)
    state = (state * 1103515245 + 12345) % 2147483648
    return math.floor(state / 65536) % n
end
local now
local function change()
    now = {siege = chance(5) == 0, pillaged = chance(4) == 0, launched = chance(4) == 0, poor = chance(3) == 0,
        faith = chance(3) == 0 and tables.Religions.names.RELIGION_ISLAM.Index or -1, strength = 50 + chance(900),
        points = {[0] = chance(20), chance(20), chance(20)}, damage = chance(6) == 0 and 30 or 0,
        suzerain = chance(3) - 1, near = chance(3) == 0, war = {}, follows = {}}
    for id = 0, 2 do now.follows[id] = chance(3) > 0 end
    if chance(3) == 0 then now.war[0] = true end
end
change()

local function group(list)
    return {Members = function() return ipairs(list) end, GetCount = function() return #list end,
        FindID = function(_, id)
            for _, member in ipairs(list) do if member.id == id then return member end end
        end}
end
local players = {}
-- Hexagons: six directions, and the distance that goes with them.
local SIDES = {[0] = {0, -1}, {1, 0}, {1, 1}, {0, 1}, {-1, 0}, {-1, -1}}
local function far(x1, y1, x2, y2)
    local dx, dy = x1 - x2, y1 - y2
    if dx < 0 then dx, dy = -dx, -dy end
    if dy < 0 then return dx - dy end
    return dx > dy and dx or dy
end
local function named(kind, name) return tables[kind] and tables[kind].names[name] or nil end

-- The land: {terrain, feature, resource}. A ruleset that lacks a name has bare ground there.
local GROUND = {{"PLAINS"}, {"GRASS"}, {"PLAINS_HILLS"}, {"GRASS_HILLS", "FOREST"}, {"PLAINS", "FOREST"}, {"GRASS", "MARSH"},
    {"PLAINS", "JUNGLE"}, {"PLAINS", nil, "WHEAT"}, {"GRASS_HILLS", nil, "SHEEP"}, {"PLAINS", nil, "WINE"}, {"PLAINS_HILLS", nil, "IRON"},
    {"DESERT"}, {"TUNDRA"}, {"PLAINS", nil, "HORSES"}, {"GRASS_HILLS", nil, "STONE"}, {"GRASS_MOUNTAIN"}, {"PLAINS_HILLS", "JUNGLE"},
    {"GRASS", "FOREST", "SILK"}, {"PLAINS"}, {"GRASS"}}
local SEA = {{"COAST"}, {"COAST", nil, "FISH"}, {"COAST", "REEF"}, {"COAST"}, {"COAST"}}
local WIDE, HIGH, SHORE = 100, 45, 52
local land, Plot = {}, {}
local function plotAt(x, y)
    if x < 0 or x >= WIDE or y < 0 or y >= HIGH then return nil end
    local index = WIDE * y + x
    if not land[index] then
        local sea = x >= SHORE
        local kinds = sea and SEA or GROUND
        local kind = kinds[(x * 7919 + y * 104729 + options.seed * 1299709) % 1000003 % #kinds + 1]
        land[index] = setmetatable({x = x, y = y, index = index, sea = sea, owner = -1, terrain = named("Terrains", "TERRAIN_" .. kind[1]),
            feature = kind[2] and named("Features", "FEATURE_" .. kind[2]), resource = kind[3] and named("Resources", "RESOURCE_" .. kind[3])},
            {__index = Plot})
    end
    return land[index]
end
local function indexOf(what) return function(plot) return plot[what] and plot[what].Index or -1 end end
Plot.GetTerrainType, Plot.GetFeatureType, Plot.GetResourceType = indexOf("terrain"), indexOf("feature"), indexOf("resource")
Plot.GetImprovementType, Plot.GetDistrictType = indexOf("improvement"), indexOf("district")
function Plot:GetX() return self.x end
function Plot:GetY() return self.y end
function Plot:GetIndex() return self.index end
function Plot:GetOwner() return self.owner end
function Plot:IsWater() return self.sea end
function Plot:GetAreaID() return self.sea and 2 or 1 end -- all land hangs together, and so does the sea
function Plot:IsCoastalLand() return not self.sea and (self.x == SHORE - 1 or self.x % 2 == 0) end
function Plot:IsImpassable() return self.terrain.TerrainType:find("_MOUNTAIN") ~= nil end
function Plot:IsHills() return self.terrain.Hills == true end
function Plot:IsCity() return self.city ~= nil end
Plot.IsFreshWater, Plot.IsRoutePillaged, Plot.GetRouteType = constant(true), constant(false), constant(-1)
-- Two tiles in three have a citizen on them.
function Plot:GetWorkerCount() return (self.x + self.y) % 3 > 0 and 1 or 0 end
function Plot:IsRiverCrossingToPlot(to) return (self.index + to.index) % 7 == 0 end
function Plot:GetMovementCost() return 1 + (self:IsHills() and 1 or 0) + (self.feature and not self.sea and 1 or 0) end
-- What it takes to enter: a city costs one, whatever it stands on.
local function entering(plot) return plot.city and 1 or plot:GetMovementCost() end
function Plot:GetYield(index) return byIndex("Yields", index, "GetYield").YieldType == "YIELD_FOOD" and 2 or (self.index + index) % 3 == 0 and 1 or 0 end
function Plot:GetAdjacencyYield(_, _, district, yield)
    byIndex("Districts", district, "GetAdjacencyYield")
    byIndex("Yields", yield, "GetAdjacencyYield")
    return (7 * self.x + self.y) % 5
end
function Plot:CanHaveDistrict(index, id)
    byIndex("Districts", index, "CanHaveDistrict")
    return (self.owner == -1 or self.owner == id) and not self.district and not self.sea and not self:IsImpassable()
end

-- Units. One that is gone stays in its people's list, on no tile, until the turn is over.
local Unit, serial, occupants = {}, 0, nil
local function newUnit(id, name, x, y)
    occupants = nil
    local kind = tables.Units.names[name]
    serial = serial + 1
    return setmetatable({id = serial, owner = id, kind = kind, x = x, y = y, moves = kind.BaseMoves or 2, left = kind.BaseMoves or 2, born = turn, kept = {}}, {__index = Unit})
end
function Unit:GetID() return self.id end
-- In every second game Civ VI knows better than our own look at one tile in six: a city it has not shown stands near, or a unit it
-- does not see. A Settler or Builder that keeps coming back to such a tile walks to and fro for the rest of the game.
local function refuses(plot, id, kind)
    if options.seed % 2 == 1 or (5 * plot.x + 3 * plot.y + options.seed) % 6 > 0 then return false end
    for _, unit in ipairs(players[id].units) do
        if unit.x == plot.x and unit.y == plot.y and (unit.kind[kind] == true or tonumber(unit.kind[kind]) and unit.kind[kind] > 0) then
            unit.visits = unit.visits or {}
            local seen = unit.visits[plot.index] or {}
            unit.visits[plot.index] = seen
            if seen[#seen] ~= turn then seen[#seen+1] = turn end
            count("refused")
            if #seen > 2 and turn - seen[#seen-2] < 10 then problem("a unit goes back to a tile the game refuses: " .. unit.kind.UnitType) end
        end
    end
    return true
end
function Unit:GetOwner() return self.owner end
function Unit:GetType() return self.kind.Index end
Unit.GetUnitType = Unit.GetType
function Unit:GetX() return self.x end
function Unit:GetY() return self.y end
function Unit:GetMaxMoves() return self.kind.BaseMoves or 2 end
function Unit:GetMovesRemaining() return self.moves end
function Unit:ChangeMovesRemaining(by)
    self.moves = self.moves + by
    assert(self.moves >= 0 and self.moves <= self.left, "a unit with moves it cannot have")
end
function Unit:GetBuildCharges() return self.kind.BuildCharges or 0 end
function Unit:GetSpreadCharges() return self.kind.SpreadCharges or 0 end
function Unit:GetReligionType() return players[self.owner].religion or -1 end
function Unit:GetDamage() return self.id % 9 == 0 and 60 or 0 end
Unit.HasMovedIntoZOC = constant(false)
function Unit:GetProperty(key) if self.kept[key] ~= nil then return self.kept[key] end end
function Unit:SetProperty(key, value)
    assert(playing == self.owner and (type(value) == "string" or type(value) == "number"), "a unit's property of the wrong kind: " .. key)
    saving("unit", self.id, key, value)
    self.kept[key] = value
end
local wild, envoys = {}, {[9] = {}, [10] = {}}
-- Work on nearby tiles asks about hundreds of empty plots between moves.
-- Build in player and unit order. A move, arrival or departure invalidates it.
local function indexUnits(group)
    for _, unit in ipairs(group) do
        if unit.x >= 0 and unit.x < WIDE and unit.y >= 0 and unit.y < HIGH then
            local at = WIDE * unit.y + unit.x
            local list = occupants[at] or {}
            list[#list+1] = unit
            occupants[at] = list
        end
    end
end
local function standing(plot)
    if not occupants then
        occupants = {}
        for id = 0, 2 do if players[id] then indexUnits(players[id].units) end end
        indexUnits(wild)
    end
    -- The caller can keep or change the returned list.
    local found = {}
    local here = occupants[plot.index]
    if here then for i = 1, #here do found[i] = here[i] end end
    return found
end
-- Straight ahead, or not at all: nobody walks over a mountain, a Warrior does not swim and a ship stays at sea.
local function way(unit, goal)
    local plots, turns, spent, x, y = {}, {}, 0, unit.x, unit.y
    plots[1], turns[1] = WIDE * y + x, 0
    while x ~= goal.x or y ~= goal.y do
        local right, up = goal.x > x and 1 or goal.x < x and -1 or 0, goal.y > y and 1 or goal.y < y and -1 or 0
        if right * up < 0 then up = 0 end
        x, y = x + right, y + up
        local plot = plotAt(x, y)
        if plot:IsImpassable() or plot.sea ~= (unit.kind.Domain == "DOMAIN_SEA") then return nil end
        spent = spent + entering(plot)
        plots[#plots+1], turns[#turns+1] = plot.index, math.ceil(spent / unit:GetMaxMoves())
    end
    return {plots = plots, turns = turns}
end
local function ownUnit(unit, what)
    assert(unit and unit.x >= 0, what .. " a unit that is gone")
    assert(playing == unit.owner, what .. " somebody else's unit")
end
-- One tile at a time, and the unit has no moves left whatever that tile costs. Where a unit of its own kind stands it stays.
local function moveUnit(unit, x, y)
    ownUnit(unit, "moves")
    local plot = plotAt(x, y)
    assert(plot and far(unit.x, unit.y, x, y) == 1, "a step longer than a tile")
    assert(unit.moves > 0, "a unit without moves moves")
    assert(not plot:IsImpassable() and plot.sea == (unit.kind.Domain == "DOMAIN_SEA"), "a step where it cannot go")
    unit.moves = 0
    for _, other in ipairs(standing(plot)) do
        if other.owner ~= unit.owner or other.kind.FormationClass == unit.kind.FormationClass then return end
    end
    unit.x, unit.y, unit.left = x, y, math.max(0, unit.left - entering(plot))
    occupants = nil
    players[unit.owner]:look(unit)
    count("walk", unit.kind.UnitType .. " to " .. plot.index)
end
local function kill(unit)
    ownUnit(unit, "kills")
    unit.x, unit.y, unit.moves = -9999, -9999, 0
    occupants = nil
end
local function fits(me, plot, kind)
    if not kind or kind.TraitType and not me.traits[kind.TraitType] or not me.reached(kind) or plot.owner ~= me.id or plot.district or plot.city
        or plot.improvement == kind then return false end
    local ground = {Resources = plot.resource and me:sees(plot.resource) and plot.resource, Features = plot.feature, Terrains = plot.terrain}
    for _, what in ipairs({"Resources", "Features", "Terrains"}) do
        local on = ground[what]
        if on then
            local key = what:sub(1, -2) .. "Type"
            for entry in tables["Improvement_Valid" .. what]() do
                if entry.ImprovementType == kind.ImprovementType and entry[key] == on[key] and me.reached(entry) then return true end
            end
            return false
        end
    end
end
local function built(unit)
    local me, plot, list = players[unit.owner], plotAt(unit.x, unit.y), {}
    for entry in tables.Improvement_ValidBuildUnits() do
        local kind = entry.UnitType == unit.kind.UnitType and tables.Improvements.names[entry.ImprovementType]
        if kind and plot and fits(me, plot, kind) then list[#list+1] = kind.Hash end
    end
    return list
end

-- The religion that spreads: the person's among the rivals, a rival's among the person's cities.
local function spreading(id) return id == 0 and players[1].religion or now.faith end
local function newPlayer(id, seat)
    local me = {id = id, traits = seat and seat.traits or {}, kept = {}, techs = {}, civics = {}, tech = -1, civic = -1,
        government = 0, governed = {[0] = true}, cards = {}, projects = {}, cities = {}, units = {}, seen = {},
        spent = 0, faithSpent = 0, pantheon = -1, tokens = 0, goods = {}}
    local techs, culture, stats, treasury, diplomacy = {}, {}, {}, {}, {}
    me.GetID, me.GetTeam, me.IsHuman = constant(id), constant(id), constant(seat == nil)
    me.IsMajor, me.IsAlive, me.WasEverAlive = constant(true), constant(true), constant(true)
    me.IsTurnActive = function() return playing == id end
    me.GetTechs, me.GetCulture, me.GetStats = constant(techs), constant(culture), constant(stats)
    me.GetTreasury, me.GetDiplomacy = constant(treasury), constant(diplomacy)
    me.GetCities, me.GetUnits = constant(group(me.cities)), constant(group(me.units))
    me.GetCities().GetCapitalCity = function() return me.cities[1] end
    me.GetEra = function() return math.min(7, math.floor(turn / 15)) end
    me.GetFavor, me.IsBarbarian = constant(30), constant(false)
    -- What a unit or a city has seen stays known.
    function me:look(who, reach)
        for dx = -(reach or 2), reach or 2 do
            for dy = -(reach or 2), reach or 2 do
                local plot = plotAt(who.x + dx, who.y + dy)
                if plot and far(0, 0, dx, dy) <= (reach or 2) then self.seen[plot.index] = true end
            end
        end
    end
    function me:sees(resource) return (resource.PrereqTech or "") == "" or self.techs[tables.Technologies.names[resource.PrereqTech].Index] == true end
    -- Three luxuries, one of them twice or three times: enough to swap.
    local luxuries = {}
    for one in tables.Resources() do if one.ResourceClassType == "RESOURCECLASS_LUXURY" then luxuries[#luxuries+1] = one.Index end end
    for i = 1, 3 do me.goods[luxuries[(options.seed * 5 + id * 7 + i * 3) % #luxuries + 1]] = i end
    me.GetResources = constant({
        IsResourceVisible = function(_, hash) return me:sees(byHash("Resources", hash, "IsResourceVisible")) end,
        GetResourceAmount = function(_, index) byIndex("Resources", index, "GetResourceAmount") return me.goods[index] or 0 end})
    me.GetDiplomaticAI = constant({GetDiplomaticStateIndex = function(_, other)
        assert(players[other] and other ~= id, "an opinion of nobody")
        return named("DiplomaticStates", now.war[other] and "DIPLO_STATE_WAR" or "DIPLO_STATE_NEUTRAL").Index
    end})
    me.GetInfluence = constant({GetTokensToGive = function() return me.tokens end, CanGiveInfluence = constant(true),
        GiveFreeTokenToPlayer = function(_, minor)
            assert(playing == id and me.tokens > 0 and envoys[minor], "an envoy it does not have, or for nobody")
            envoys[minor][id] = (envoys[minor][id] or 0) + 1
            me.owes = (me.owes or 0) + 1
        end,
        ChangeTokensToGive = function(_, by)
            assert(by == -1 and me.owes == 1, "an envoy that was not sent")
            me.owes, me.tokens = nil, me.tokens - 1
            count("envoy")
        end})
    -- Its only trade route stands empty for half of the time.
    me.GetTrade = constant({GetOutgoingRouteCapacity = constant(1),
        GetNumOutgoingRoutes = function() return turn % 30 < 15 and 1 or 0 end})
    me.GetReligion = constant({GetFaithYield = constant(5),
        GetFaithBalance = function() return 2 * turn - me.faithSpent end,
        GetPantheon = function() return me.pantheon end,
        CanCreatePantheon = function() return me.pantheon < 0 and turn > 4 end,
        GetReligionTypeCreated = function() return seat and me.religion or not seat and now.faith or -1 end,
        GetReligionInMajorityOfCities = function() return now.follows[id] and spreading(id) or me.religion or -1 end})
    function me:GetDistricts()
        local all = {}
        for _, city in ipairs(self.cities) do
            for _, district in ipairs(city.districts) do all[#all+1] = district end
        end
        return group(all)
    end
    -- A property comes back as nothing at all before it is set.
    function me:GetProperty(key)
        local value = self.kept[key]
        if value ~= nil then
            if assessing == id and key:find("Memory") then self.readMemory = value end
            return value
        end
    end
    function me:SetProperty(key, value)
        assert((seat or playing == id) and (type(value) == "string" or type(value) == "number"), "a property of the wrong kind: " .. key)
        saving("player", id, key, value)
        self.kept[key] = value
        if key:find("Memory") then self.memory = value end
    end
    function me:AttachModifierByID(name) assert(tables.Modifiers.names[name], "no modifier " .. tostring(name)) end

    local function reached(row)
        local t, c = tables.Technologies.names[row.PrereqTech or ""], tables.Civics.names[row.PrereqCivic or ""]
        return ((row.PrereqTech or "") == "" or t ~= nil and me.techs[t.Index] == true)
            and ((row.PrereqCivic or "") == "" or c ~= nil and me.civics[c.Index] == true)
    end
    me.reached = reached
    local function open(kind, done, needs, name, index, call)
        local row = byIndex(kind, index, call)
        if done[index] then return false end
        for _, before in ipairs(needs[row[name]] or {}) do
            local b = tables[kind].names[before]
            if not b or not done[b.Index] then return false end
        end
        return true
    end
    function techs:HasTech(index) byIndex("Technologies", index, "HasTech") return me.techs[index] == true end
    function techs:CanResearch(index)
        return open("Technologies", me.techs, techNeeds, "TechnologyType", index, "CanResearch")
    end
    function techs:GetResearchingTech() return me.tech end
    function techs:SetResearchingTech(index)
        assert(self:CanResearch(index), "research it cannot start")
        me.tech = index
        count("research", index)
    end
    -- Gathering Storm hides part of the Future Era.
    function techs:IsTechRevealed(index)
        return byIndex("Technologies", index, "IsTechRevealed").EraType ~= "ERA_FUTURE" or (index + options.seed) % 3 > 0
    end
    -- One rival in three is behind: its Settlers walk with soldiers, and it looks at its first technologies one by one.
    techs.GetScienceYield = constant((options.seed + id) % 3 == 0 and 3 or 50)
    -- A boost counts as progress, as in the game.
    local function boosted(index) return (index * 7 + options.seed + turn / 20) % 5 < 1 end
    function techs:HasBoostBeenTriggered(index) byIndex("Technologies", index, "HasBoostBeenTriggered") return boosted(index) end
    function techs:GetResearchCost(index) return byIndex("Technologies", index, "GetResearchCost").Cost end
    function techs:GetResearchProgress(index) return boosted(index) and math.floor(0.375 * self:GetResearchCost(index)) or 0 end
    function culture:HasBoostBeenTriggered(index) byIndex("Civics", index, "HasBoostBeenTriggered") return boosted(index) end
    function culture:GetCultureCost(index) return byIndex("Civics", index, "GetCultureCost").Cost end

    function culture:HasCivic(index) byIndex("Civics", index, "HasCivic") return me.civics[index] == true end
    function culture:CanProgress(index) return open("Civics", me.civics, civicNeeds, "CivicType", index, "CanProgress") end
    function culture:GetProgressingCivic() return me.civic end
    function culture:SetProgressingCivic(index)
        assert(self:CanProgress(index), "a civic it cannot start")
        me.civic = index
        count("civic", index)
    end
    culture.GetTurnsLeftOnCurrentCivic, culture.GetCultureYield = constant(5), constant(40)
    culture.GetTouristsTo, culture.GetStaycationers = function() return chance(40) end, function() return chance(30) end
    culture.CanChangeGovernmentAtAll, culture.IsInAnarchy = constant(true), constant(false)
    culture.GetCostToUnlockPolicies = constant(0)
    function culture:CivicCompletedThisTurn() return me.finished == turn end
    function culture:GovernmentChangeMade() return me.changed == turn end
    function culture:PolicyChangeMade() return me.carded == turn end
    function culture:GetCurrentGovernment() return me.government end
    function culture:IsGovernmentUnlocked(hash) return reached(byHash("Governments", hash, "IsGovernmentUnlocked")) end
    function culture:GetAnarchyTurns(index)
        byIndex("Governments", index, "GetAnarchyTurns")
        return me.governed[index] and 2 or 0
    end
    function culture:RequestChangeGovernment(hash)
        local row = byHash("Governments", hash, "RequestChangeGovernment")
        assert(reached(row) and not me.governed[row.Index], "a government that is closed or brings Anarchy")
        me.nextGovernment, me.changed = row.Index, turn
        count("government", row.GovernmentType)
        return true
    end
    local function slots()
        local result, kind = {}, tables.Governments.rows[me.government].GovernmentType
        for row in tables.Government_SlotCounts() do
            if row.GovernmentType == kind then
                for _ = 1, row.NumSlots do result[#result+1] = row.GovernmentSlotType end
            end
        end
        return result
    end
    function culture:GetNumPolicySlots() return #slots() end
    function culture:GetSlotType(i) return tables.GovernmentSlots.names[slots()[i+1]].Index end
    function culture:GetSlotPolicy(i) return me.cards[i] or -1 end
    function culture:GetNumPolicySlotsOpen()
        local empty = 0
        for i = 0, #slots() - 1 do if not me.cards[i] then empty = empty + 1 end end
        return empty
    end
    function culture:IsPolicyUnlocked(hash)
        local row = byHash("Policies", hash, "IsPolicyUnlocked")
        return reached(row) and not row.ExplicitUnlock
    end
    function culture:IsPolicyObsolete(hash)
        for _, by in ipairs(obsoleteBy[byHash("Policies", hash, "IsPolicyObsolete").PolicyType] or {}) do
            local newer = tables.Policies.names[by]
            if newer and reached(newer) then return true end
        end
        return false
    end
    function culture:IsPolicyBanned(hash) byHash("Policies", hash, "IsPolicyBanned") return false end
    function culture:CanPolicyBeSlotted(hash) byHash("Policies", hash, "CanPolicyBeSlotted") return true end
    function culture:IsPolicyActive(index)
        byIndex("Policies", index, "IsPolicyActive")
        for _, card in pairs(me.cards) do if card == index then return true end end
        return false
    end
    function culture:RequestPolicyChanges(clear, add)
        local kinds, used = slots(), {}
        assert(#clear == #kinds, "a card request that leaves a slot out")
        for i, kind in ipairs(kinds) do
            local row = byHash("Policies", add[i-1], "RequestPolicyChanges")
            assert(row.GovernmentSlotType == kind or kind == "SLOT_WILDCARD", row.PolicyType .. " in a " .. kind)
            assert(self:IsPolicyUnlocked(row.Hash) and not self:IsPolicyObsolete(row.Hash), row.PolicyType .. " is closed")
            assert(not used[row.Index], row.PolicyType .. " twice")
            used[row.Index], me.cards[i-1] = true, row.Index
        end
        me.carded = turn
        local deck = {}
        for slot = 0, 12 do deck[#deck+1] = tostring(me.cards[slot]) end
        count("card", table.concat(deck, ","))
    end
    -- The game's own AI fills every slot when a civic or a government opens the screen.
    function me:refill()
        local used = {}
        self.cards = {}
        for i, kind in ipairs(slots()) do
            for row in tables.Policies() do
                if not self.cards[i-1] and not used[row.Index] and row.GovernmentSlotType == kind
                    and culture:IsPolicyUnlocked(row.Hash) and not culture:IsPolicyObsolete(row.Hash) then
                    self.cards[i-1], used[row.Index] = row.Index, true
                end
            end
        end
    end

    function stats:GetNumProjectsAdvanced(index)
        local row = byIndex("Projects", index, "GetNumProjectsAdvanced")
        if not seat then return now.launched and row.SpaceRace and 1 or 0 end
        return me.projects[index] or 0
    end
    stats.GetDiplomaticVictoryPoints, stats.GetTourism = function() return now.points[id] end, constant(100)
    stats.GetMilitaryStrength = function() return seat and 100 or now.strength end
    treasury.GetGoldBalance = function() return (now.poor and 5 or 300) - me.spent end
    function treasury:ChangeGoldBalance(by)
        assert(playing == id and by < 0 and self:GetGoldBalance() + by >= 0 and by == me.bought, "Gold for nothing, or more than it has")
        me.spent, me.bought = me.spent - by, nil
        count("land")
    end
    treasury.GetGoldYield, treasury.GetTotalMaintenance = treasury.GetGoldBalance, constant(20)
    treasury.GetUnitMaintenance = constant(10)
    diplomacy.HasMet, diplomacy.CanDeclareWarOn, diplomacy.GetSpyCapacity = constant(true), constant(true), constant(1)
    function diplomacy:IsAtWarWith(other) return now.war[other] == true end
    function diplomacy:IsDiplomaticActionValid(name)
        assert(name:match("^DIPLOACTION_DECLARE_[%u_]+_WAR$") or name:match("^DIPLOACTION_DECLARE_WAR_OF_"), name)
        return chance(2) == 0
    end
    function diplomacy:DeclareWarOn(other, kind)
        assert(players[other] and other ~= id and not now.war[other] and type(kind) == "number", "a war it cannot declare")
        now.war[other] = true
        count("war", other .. " by " .. kind)
    end
    -- Cities where the game would let its own units found them.
    local cities = me.GetCities()
    function cities:IsValidFoundLocation(x, y)
        local plot = plotAt(x, y)
        if not plot or plot.sea or plot:IsImpassable() or plot.owner ~= -1 and plot.owner ~= id or plot.district then return false end
        if refuses(plot, id, "FoundCity") then return false end
        for other = 0, 2 do
            for _, city in ipairs(players[other] and players[other].cities or {}) do
                if far(x, y, city.x, city.y) <= 3 then return false end
            end
        end
        return true
    end
    function cities:Create(x, y)
        local founder
        for _, unit in ipairs(me.units) do if unit.x == x and unit.y == y and unit.kind.FoundCity and unit.moves > 0 then founder = unit end end
        assert(playing == id and founder and self:IsValidFoundLocation(x, y), "a city without a Settler, or where none can be")
        me.founder = founder
        me.newCity(x, y)
        count("found", x .. " " .. y)
    end
    for _, object in ipairs({me, culture, techs, stats, treasury, diplomacy}) do
        for name in pairs(options.lacks) do object[name] = nil end
    end
    players[id] = me
    return me
end

local operation = {BUILD = 1, PARAM_BUILDING_TYPE = "building", PARAM_DISTRICT_TYPE = "district",
    PARAM_PROJECT_TYPE = "project", PARAM_UNIT_TYPE = "unit", PARAM_INSERT_MODE = "mode", VALUE_REPLACE_AT = "replace",
    PARAM_QUEUE_DESTINATION_LOCATION = "place", PARAM_X = "x", PARAM_Y = "y"}
local ordered = {building = "Buildings", district = "Districts", project = "Projects", unit = "Units"}
local FORMATION = 7

local function newCity(me, x, y)
    -- Without a place of its own it is the next one of its people's row.
    local id, own = #me.cities + 1, x == nil
    x, y = x or 10 + 5 * id, y or 10 * me.id + 10
    while own and #me.cities > 0 and not me.GetCities():IsValidFoundLocation(x, y) do
        x = x + 1
        if x >= SHORE then return end
    end
    local city = {id = id, x = x, y = y, districts = {}, buildings = {}, making = 0, left = 0, people = 1}
    city.GetID, city.GetX, city.GetY, city.GetOwner = constant(id), constant(x), constant(y), constant(me.id)
    local centre = plotAt(x, y)
    if centre:IsImpassable() or centre.sea then centre.terrain, centre.sea = named("Terrains", "TERRAIN_PLAINS"), false end
    centre.city, centre.feature, centre.improvement = city, nil, nil
    for dx = -2, 2 do
        for dy = -2, 2 do
            local plot = plotAt(x + dx, y + dy)
            if plot and plot.owner == -1 and far(0, 0, dx, dy) <= 2 then plot.owner = me.id end
        end
    end
    me:look(city, 4)
    -- Its own free tiles, the nearest first.
    local function free(most)
        local list = {}
        for ring = 1, 3 do
            for dx = -ring, ring do
                for dy = -ring, ring do
                    local plot = far(0, 0, dx, dy) == ring and plotAt(x + dx, y + dy)
                    if plot and #list < most and plot.owner == me.id and not plot.district and not plot.city and not plot.sea
                        and not plot:IsImpassable() then list[#list+1] = plot.index end
                end
            end
        end
        return list
    end
    city.free = free
    local function tiles(owner)
        local list = {}
        for dx = -3, 3 do
            for dy = -3, 3 do
                local plot = far(0, 0, dx, dy) <= 3 and plotAt(x + dx, y + dy)
                if plot and plot.owner == owner then list[#list+1] = plot.index end
            end
        end
        return list
    end
    city.tiles, city.sale = function() return tiles(me.id) end, function() return tiles(-1) end
    city.GetGold = constant({GetPlotPurchaseCost = function(_, index) assert(plotAt(index % WIDE, math.floor(index / WIDE)), "the price of no tile") return 40 end})
    city.GetGrowth = constant({GetHousing = function() return 3 + (id + options.seed) % 6 end, GetAmenities = constant(1),
        GetAmenitiesNeeded = function() return math.floor(city.people / 2) end, GetFoodSurplus = function() return 4 - id % 6 end})
    local function has(list, name)
        for own in pairs(list) do if own == name or replaces[own] == name then return true end end
        return false
    end
    -- An ordered district lies on its tile from that turn on, and keeps it. It stands, and
    -- counts for anything else, once it is finished.
    local standing, placed = {}, {}
    local function place(name, x, y)
        local row = tables.Districts.names[name]
        placed[name] = {id = 100 * id + #city.districts, GetType = constant(row.Index), x = x, y = y,
            IsComplete = function() return standing[name] == true end,
            IsPillaged = function() return now.pillaged and standing[name] == true and not row.CityCenter end,
            IsUnderSiege = function() return now.siege end, GetDamage = function() return now.damage end,
            GetX = constant(x), GetY = constant(y),
            GetAdjacencyYield = function(_, yield) byIndex("Yields", yield, "GetAdjacencyYield") return 3 end}
        city.districts[#city.districts+1] = placed[name]
        local plot = plotAt(x, y)
        plot.district, plot.improvement = row, nil
        if not row.CityCenter then plot.feature = nil end
    end
    function city:places(name, x, y)
        local found = placed[name]
        if not found then
            assert(x and y, "a district without a tile")
            return place(name, x, y)
        end
        assert(not x and not y or x == found.x and y == found.y, "a second tile for a district")
    end
    place("DISTRICT_CITY_CENTER", city:GetX(), city:GetY())
    standing.DISTRICT_CITY_CENTER = true
    city.GetDistrictID = constant(city.districts[1].id)
    city.GetDistricts = constant(group(city.districts))
    city.GetBuildings = constant({IsPillaged = constant(false), HasBuilding = function(_, index)
        return city.buildings[byIndex("Buildings", index, "HasBuilding").BuildingType] == true
    end})
    city.GetReligion = constant({GetMajorityReligion = function()
        return (now.follows[me.id] or id % 3 == 0) and spreading(me.id) or me.religion or -1
    end, GetReligionsInCity = function()
        -- Those without a religion are a row of their own (-1), as in the game.
        local list = {{Religion = -1, Followers = math.floor(city.people / 2), Pressure = 50 * city.people}}
        for who, religion in pairs({me.religion or -1, spreading(me.id) or -1}) do
            if religion >= 0 and (who == 1 or religion ~= me.religion) then
                list[#list+1] = {Religion = religion, Followers = math.ceil(city.people / 4), Pressure = 90 * city.people}
            end
        end
        return list
    end})
    function city:GetPopulation() return self.people end
    function city:GetYield(index) byIndex("Yields", index, "GetYield") return 8 + 2 * self.people end
    -- The yield buttons of the city panel. One pressed for nothing is a mistake too.
    local favored = {}
    city.GetCitizens = constant({
        IsYieldFavored = function(_, index)
            return favored[byIndex("Yields", index, "IsYieldFavored").YieldType] == true
        end,
        SetFavoredYield = function(_, index, on)
            local name = byIndex("Yields", index, "SetFavoredYield").YieldType
            assert(type(on) == "boolean" and on ~= (favored[name] == true), "a yield button pressed for nothing")
            favored[name] = on
            count("focus", table.concat({name, tostring(on), "in city", city.id}, " "))
        end})
    function city.torn() return favored.YIELD_GOLD and favored.YIELD_PRODUCTION end

    -- What the scripts gave the city and it has not finished; what they took away again since.
    city.given, city.dropped, city.done = 0, {}, {}
    -- A turn's work: true when that finishes it. The pace is three times Civ VI's, for these
    -- games are short, and what is put aside keeps its progress.
    function city:works()
        -- Not by odd and even: only games with an even seed load a save on the way.
        if options.seed % 4 < 2 then
            self.left = self.left - 1
            return self.left < 0
        end
        self.done[self.making] = (self.done[self.making] or 0) + 3 * (8 + 2 * self.people)
        if self.done[self.making] < (item(self.making).Cost or 50) then return false end
        self.done[self.making] = nil
        return true
    end
    local queue = {GetSize = function() return city.making ~= 0 and 1 or 0 end,
        HasBeenPlaced = function(_, hash)
            local district = tables.Districts.hashes[hash]
            return district ~= nil and placed[district.DistrictType] ~= nil and not standing[district.DistrictType]
        end,
        GetCurrentProductionTypeHash = function() return city.making end}
    city.GetBuildQueue = constant(queue)
    for what, kind in pairs({Unit = "Units", Building = "Buildings", District = "Districts", Project = "Projects"}) do
        queue["Get" .. what .. "Cost"] = function(_, index) return byIndex(kind, index, "a cost").Cost end
        queue["Get" .. what .. "Progress"] = function(_, index) return city.done[byIndex(kind, index, "progress").Hash] or 0 end
    end
    local function open(row) return me.reached(row) and (not row.TraitType or me.traits[row.TraitType] == true) end
    -- A civilization with a version of its own never sees the common one.
    local function own(name, kind)
        for _, unique in ipairs(uniques[name] or {}) do
            local row = tables[kind].names[unique]
            if row and row.TraitType and me.traits[row.TraitType] then return true end
        end
        return false
    end
    function queue:CanProduce(what)
        if type(what) == "table" then
            assert(what.MilitaryFormationType == FORMATION, "a unit without a formation")
            local unit = byHash("Units", what.UnitType, "CanProduce")
            return open(unit) and (unit.PrereqPopulation or 0) <= city.people
        end
        local building, district = tables.Buildings.hashes[what], tables.Districts.hashes[what]
        if building then
            local name, needs, met = building.BuildingType, buildingNeeds[building.BuildingType], false
            if not open(building) or own(name, "Buildings") or has(city.buildings, name) or building.InternalOnly
                or (building.PrereqDistrict and not has(standing, building.PrereqDistrict)) then return false end
            for _, other in ipairs(rulesOut[name] or {}) do if city.buildings[other] then return false end end
            for _, before in ipairs(needs or {}) do met = met or has(city.buildings, before) end
            return needs == nil or met
        elseif district then
            local name = district.DistrictType
            return open(district) and not own(name, "Districts") and not district.InternalOnly and not has(standing, name)
        end
        local project = byHash("Projects", what, "CanProduce")
        if not open(project) or (project.PrereqDistrict and not has(standing, project.PrereqDistrict)) then return false end
        if project.MaxPlayerInstances == 1 and (me.projects[project.Index] or 0) > 0 then return false end
        for _, before in ipairs(projectNeeds[project.ProjectType] or {}) do
            if (me.projects[tables.Projects.names[before].Index] or 0) == 0 then return false end
        end
        return true
    end
    function city:finish()
        local hash = self.making
        self.making, self.given, self.dropped = 0, 0, {}
        local building, district = tables.Buildings.hashes[hash], tables.Districts.hashes[hash]
        local project, unit = tables.Projects.hashes[hash], tables.Units.hashes[hash]
        if building then self.buildings[building.BuildingType] = true
        elseif district then standing[district.DistrictType] = true
        elseif project then
            me.projects[project.Index] = (me.projects[project.Index] or 0) + 1
            if project.SpaceRace then count("launch") end
        elseif unit then
            if unit.UnitType == "UNIT_SETTLER" then self.people = math.max(1, self.people - 1) end
            local x = city.x
            if unit.Domain == "DOMAIN_SEA" then x = SHORE end
            me.units[#me.units+1] = newUnit(me.id, unit.UnitType, x, city.y)
        end
    end
    -- The game's own AI fills a queue the rival left empty, with whatever it may start.
    function city:choose()
        local kinds = {"Buildings", "Buildings", "Districts", "Projects", #me.units < 15 and "Units" or "Buildings"}
        local kind, all = kinds[chance(#kinds) + 1], {}
        for row in tables[kind]() do
            if row.UnitType ~= "UNIT_SETTLER" and not row.SpaceRace and queue:CanProduce(kind == "Units"
                and {UnitType = row.Hash, MilitaryFormationType = FORMATION} or row.Hash) then all[#all+1] = row end
        end
        if #all == 0 then return end
        local row = all[chance(#all) + 1]
        self.making, self.left = row.Hash, 1 + chance(5)
        if row.DistrictType and not placed[row.DistrictType] then
            local spot = plotAt(self.x + 2, self.y)
            local open = free(1)[1]
            if spot.district and open then spot = plotAt(open % WIDE, math.floor(open / WIDE)) end
            place(row.DistrictType, spot.x, spot.y)
        end
    end
    me.cities[id] = city
    return city
end

newPlayer(0)
newCity(players[0])
for i, seat in ipairs(options.seats) do
    local me = newPlayer(i, seat)
    me.newCity = function(x, y) return newCity(me, x, y) end
    newCity(me)
    for _, name in ipairs({"UNIT_WARRIOR", "UNIT_BUILDER", "UNIT_SCOUT"}) do
        -- A total conversion can have no Scout.
        if tables.Units.names[name] then me.units[#me.units+1] = newUnit(i, name, 15, 10 * i + 10) end
    end
end
local majors = {players[0], players[1], players[2]}

local function event()
    local handlers = {}
    return setmetatable({Add = function(handler) handlers[#handlers+1] = handler end}, {__call = function(_, ...)
        local said
        for _, handler in ipairs(handlers) do said = handler(...) or said end
        return said
    end})
end

local shared = {}
local events = {}
local uiEvents = {}
-- What GAME_MODE holds: the game's hashes of SINGLEPLAYER, HOTSEAT and INTERNET. Only the
-- interface has `IsHotseat`. The game script stopped on that call, and no Hot Seat rival
-- of versions up to 8 had a strategy.
local gameModes = {single = 3915931367, hotseat = 208129763, online = 1161765858, network = 1161765858}
local gameProperties = {}
local function sightOf(id)
    return {IsVisible = function(_, x, y) return players[id].seen[y and WIDE * y + x or x] == true end, IsUnitVisible = constant(true),
        IsRevealed = function(_, x, y) return players[id].seen[y and WIDE * y + x or x] == true end}
end
-- The person has seen the land around one capital of the two.
players[0]:look({x = 15, y = 20 + 10 * (options.seed % 2)})
-- Two city-states, and barbarians. Nobody but them is at war with everyone.
local kinds, minors = {}, {}
for leader in tables.Leaders() do if (leader.InheritFrom or ""):find("^LEADER_MINOR_CIV_") then kinds[#kinds+1] = leader.LeaderType end end
for id = 9, 10 do
    local cities = group({{id = 1, GetID = constant(1), GetX = constant(6), GetY = constant(4 * id), GetPopulation = constant(3), GetOwner = constant(id)}})
    minors[#minors+1] = {id = id, GetID = constant(id), IsMajor = constant(false), IsHuman = constant(false), IsAlive = constant(true),
        IsBarbarian = constant(false), GetCities = constant(cities), GetUnits = constant(group({})), GetInfluence = constant({
            GetSuzerain = function() return now.suzerain end, CanReceiveInfluence = constant(true),
            GetTokensReceived = function(_, who) return envoys[id][who] or 0 end,
            GetMostTokensReceived = function() return math.max(envoys[id][0] or 0, envoys[id][1] or 0, envoys[id][2] or 0) end})}
end
local barbarians = {id = 63, GetID = constant(63), IsMajor = constant(false), IsHuman = constant(false), IsAlive = constant(true),
    IsBarbarian = constant(true), GetCities = constant(group({})), GetUnits = constant(group(wild)), GetTeam = constant(63)}
-- What one rival puts before another. The other one takes half of it.
local draft
local DEAL = {OUTGOING = 1, RESOURCES = 1, GOLD = 2, PROPOSED = 1}
local function sendDeal(action, id, other)
    assert(action == DEAL.PROPOSED and id == playing and draft and draft.from == id and draft.to == other, "a deal nobody wrote")
    assert(other ~= 0 and not now.war[other], "an offer to a person or an enemy")
    local goods, payment = {}, nil
    for _, item in ipairs(draft.items) do
        assert(item.amount and item.duration == 30, "half an offer")
        if item.kind == DEAL.RESOURCES then
            assert((item.giver == id or item.giver == other) and not goods[item.giver], "a second luxury or somebody else's")
            assert((players[item.giver].goods[item.value] or 0) >= 2 and item.amount == 1, "an offer of what it needs itself")
            goods[item.giver] = item.value
        else
            assert(item.kind == DEAL.GOLD and item.giver == id and not payment, "Gold it should not ask for")
            -- Against the game's AI a bid still stops at eight. Two CIVVIS
            -- rivals price the luxury and can add Gold to even a swap.
            -- Both bids must leave twenty Gold a turn after maintenance.
            local treasury = players[id]:GetTreasury()
            local limit = treasury:GetGoldYield() - treasury:GetTotalMaintenance() - 20
            if leftAlone(other) then limit = math.min(limit, 8) end
            assert(item.amount > 0 and item.amount % 1 == 0 and item.amount <= limit, "Gold it cannot pay")
            payment = item.amount
        end
    end
    assert(goods[other] and goods[other] ~= goods[id] and (goods[id] or payment), "a gift or a swap for the same luxury")
    count("deal")
    if chance(2) == 0 then
        for _, item in ipairs(draft.items) do
            if item.kind == DEAL.RESOURCES then
                local from, to = players[item.giver].goods, players[item.giver == id and other or id].goods
                from[item.value], to[item.value] = from[item.value] - 1, (to[item.value] or 0) + 1
            end
        end
    end
    draft = nil
end
-- What the person is told (Warn.lua). The game keeps one notice of a kind at a place, and two of a kind can break its panel.
local notices, told, sent = {}, {}, 0
local function sendNotice(id, kind, title, text, x, y)
    local row = byHash("Notifications", kind, "SendNotification")
    assert(id == 0 and playing == 0, "a notice for somebody else")
    for _, words in ipairs({title, text}) do
        assert(type(words) == "string" and not words:find("LOC_") and not words:find("nil"), "words that say nothing: " .. tostring(words))
    end
    assert((x == nil) == (y == nil) and (not x or plotAt(x, y)), "half a place")
    for _, notice in pairs(notices) do assert(notice.kind ~= row.NotificationType, "two notices of a kind: " .. title) end
    assert(not told[title], "told twice: " .. title)
    sent = sent + 1
    told[title], notices[sent] = true, {kind = row.NotificationType}
    count("notice", title)
end
local game = setmetatable({
    GameInfo = tables, ExposedMembers = shared, GameEvents = events, Players = {[0] = players[0], players[1], players[2], [9] = minors[1], [10] = minors[2], [63] = barbarians},
    PlayersVisibility = {[0] = sightOf(0), sightOf(1), sightOf(2)}, DirectionTypes = {NUM_DIRECTION_TYPES = 6},
    PlayerConfigurations = setmetatable({}, {__index = function(_, id)
        local seat = options.seats[id] or minors[id - 8] and {leader = kinds[(options.seed + id) % #kinds + 1], civ = "CIVILIZATION_KABUL"}
            or {leader = "LEADER_QIN", civ = "CIVILIZATION_CHINA"}
        return {GetLeaderTypeName = constant(seat.leader), GetCivilizationTypeName = constant(seat.civ),
            GetCivilizationDescription = constant(seat.civ), GetCivilizationShortDescription = constant("LOC_" .. seat.civ .. "_NAME"),
            GetLeaderName = constant(seat.leader)}
    end}),
    PlayerManager = {GetAliveMajors = constant(majors), GetWasEverAliveMajors = constant(majors),
        GetAliveMinors = constant(minors), GetAlive = constant({players[0], players[1], players[2], minors[1], minors[2], barbarians})},
    GameConfiguration = {IsAnyMultiplayer = constant(options.table ~= "single"), GetStartTurn = constant(1),
        GetGameSpeedType = constant(tables.GameSpeeds.names[options.speed].Hash), GetRuleSet = constant(options.ruleset),
        GetValue = function(key)
            -- Civ VI answers with no value at all, not nil, for a setting the game was not begun with.
            if key:find("^CIVVIS_") and (key ~= "CIVVIS_LINEUP" or options.table == "online") then return end
            -- The setup screen and the observer read the same ruleset as GetRuleSet.
            if key == "RULESET" then return options.ruleset end
            return key == "CIVVIS_LINEUP" and options.lineup or key == "GAME_SYNC_RANDOM_SEED" and options.seed
                or key == "GAME_MODE" and gameModes[options.table]
                or options.modes[key] or 0
        end},
    Game = {GetCurrentGameTurn = function() return turn end, GetLocalPlayer = constant(options.peer and -1 or 0),
        SetProperty = function(_, k, v)
            saving("game", 0, k, v)
            gameProperties[k] = v
        end,
        GetProperty = function(_, k) return gameProperties[k] end, IsAllowStrategicCommands = constant(true),
        IsVictoryEnabled = function(name)
            assert(type(name) == "string", "a victory by its name")
            return tables.Victories.names[name] ~= nil and not options.off[name]
        end,
        GetReligion = constant({GetReligions = function()
            local all = now.faith >= 0 and {{Religion = now.faith, Founder = 0}} or {}
            for id = 1, 2 do
                if players[id].religion then all[#all+1] = {Religion = players[id].religion, Founder = id} end
            end
            return all
        end, GetName = function(_, index) return byIndex("Religions", index, "GetName").ReligionType end,
        IsInSomePantheon = function(_, index)
            byIndex("Beliefs", index, "IsInSomePantheon")
            return players[1].pantheon == index or players[2].pantheon == index
        end,
        FoundPantheon = function(_, id, index)
            local me, belief = players[id], byIndex("Beliefs", index, "FoundPantheon")
            assert(playing == id and me:GetReligion():CanCreatePantheon() and me:GetReligion():GetFaithBalance() >= 0
                and belief.BeliefClassType == "BELIEF_CLASS_PANTHEON", "a pantheon it cannot found")
            me.pantheon, me.faithSpent = index, me.faithSpent + math.floor(25 * tables.GameSpeeds.names[options.speed].CostMultiplier / 100)
            count("pantheon", belief.BeliefType)
        end}),
        GetGreatPeople = constant({CanRecruitPerson = constant(false), GetTimeline = function()
            local people = {}
            for row in tables.GreatPersonIndividuals() do people[#people+1] = {Individual = row.Index, Claimant = -1} end
            return people
        end}),
        GetTechs = constant({GetActiveTechNodes = function()
            local nodes = {}
            for row in tables.Technologies() do
                nodes[#nodes+1] = {TechType = row.Hash, PrereqTechTypes = techNeeds[row.TechnologyType]}
            end
            return nodes
        end})},
    Map = {GetPlot = plotAt, GetPlotByIndex = function(i) return plotAt(i % WIDE, math.floor(i / WIDE)) end, GetPlotCount = constant(WIDE * HIGH),
        GetMapSize = constant(tables.Maps.names.MAPSIZE_SMALL.Hash), GetGridSize = constant(74), GetPlotDistance = far,
        GetAdjacentPlot = function(x, y, direction) return plotAt(x + SIDES[direction][1], y + SIDES[direction][2]) end,
        GetPlotXYWithRangeCheck = function(x, y, dx, dy, range)
            if dx - dy > range or dy - dx > range then return nil end
            return far(0, 0, dx, dy) <= range and plotAt(x + dx, y + dy) or nil
        end,
        GetCityPlots = constant({GetPurchasedPlots = function(_, city) return city.tiles() end})},
    Units = {GetUnitsInPlot = standing, GetUnitsInPlotLayerID = function(x, y) return standing(assert(plotAt(x, y), "units on no tile")) end},
    UnitManager = {MoveUnit = moveUnit, Kill = kill,
        PlaceUnit = function(unit, x, y)
            ownUnit(unit, "places")
            local plot = plotAt(x, y)
            assert(plot and #standing(plot) == 0 and not plot:IsImpassable() and far(unit.x, unit.y, x, y) <= unit:GetMaxMoves(), "a place it cannot reach")
            unit.left = unit.left - far(unit.x, unit.y, x, y)
            unit.x, unit.y = x, y
            occupants = nil
            players[unit.owner]:look(unit)
        end,
        FinishMoves = function(unit) ownUnit(unit, "stops") unit.moves = 0 end,
        GetMoveToPathEx = function(unit, index) return way(unit, plotAt(index % WIDE, math.floor(index / WIDE))) end,
        GetReachableMovement = function(unit)
            local list = {}
            for dx = -unit.moves, unit.moves do
                for dy = -unit.moves, unit.moves do
                    local plot = far(0, 0, dx, dy) <= unit.moves and plotAt(unit.x + dx, unit.y + dy)
                    local route = plot and way(unit, plot)
                    if route and route.turns[#route.turns] <= 1 then list[#list+1] = plot.index end
                end
            end
            return list
        end,
        CanStartOperation = function(unit, kind, target, ask, results)
            assert(kind == "improve" and target == nil and ask.x == unit.x and ask.y == unit.y, "a unit asked to work elsewhere")
            local list = unit.kind.UnitType == "UNIT_BUILDER" and built(unit) or {}
            if results then return #list > 0, {improvements = list, best = list[1]} end
            for _, hash in ipairs(list) do if hash == ask.improvement then return true end end
            return false
        end},
    UnitOperationTypes = {BUILD_IMPROVEMENT = "improve", PARAM_X = "x", PARAM_Y = "y", PARAM_IMPROVEMENT_TYPE = "improvement"},
    UnitOperationResults = {IMPROVEMENTS = "improvements", BEST_IMPROVEMENT = "best"}, MapLayers = {ANY = -1},
    ImprovementBuilder = {
        CanHaveImprovement = function(plot, index, team)
            return fits(players[team], plot, byIndex("Improvements", index, "CanHaveImprovement")) == true and not refuses(plot, team, "BuildCharges")
        end,
        SetImprovementType = function(plot, index, id)
            local kind = byIndex("Improvements", index, "SetImprovementType")
            assert(playing == id and fits(players[id], plot, kind), "an improvement that cannot be there: " .. kind.ImprovementType)
            local worker
            for _, unit in ipairs(standing(plot)) do if unit.owner == id and unit.kind.UnitType == "UNIT_BUILDER" then worker = unit end end
            assert(worker and worker.moves > 0 and (worker.done or 0) < worker:GetBuildCharges(), "an improvement without a Builder")
            worker.done = (worker.done or 0) + 1
            plot.improvement = kind
            count("improve", kind.ImprovementType .. " " .. plot.index)
        end},
    WorldBuilder = {CityManager = constant({SetPlotOwner = function(_, x, y, id, number)
        local plot, city = plotAt(x, y), players[id].cities[number]
        assert(playing == id and plot.owner == -1 and city and far(x, y, city.x, city.y) <= 3 and players[id]:GetTreasury():GetGoldBalance() >= 40, "land it cannot buy")
        plot.owner, players[id].bought = id, -40
    end})},
    DealDirection = DEAL, DealItemTypes = DEAL, DealProposalAction = DEAL,
    DealManager = {SendWorkingDeal = sendDeal,
        ClearWorkingDeal = function(_, id, other) draft = {from = id, to = other, items = {}} end,
        GetWorkingDeal = function(_, id, other)
            assert(draft and draft.from == id and draft.to == other, "a deal of somebody else")
            return {IsValid = function() return #draft.items == 2 or #draft.items == 3 end, AddItemOfType = function(_, kind, giver)
                local item = {kind = kind, giver = giver}
                function item:SetValueType(value) self.value = byIndex("Resources", value, "SetValueType").Index end
                function item:SetAmount(value) self.amount = value end
                function item:SetDuration(value) self.duration = value end
                draft.items[#draft.items+1] = item
                return item
            end}
        end,
        GetPossibleDealItems = function(from, to, kind)
            assert(players[from] and players[to] and from ~= to and kind == DEAL.RESOURCES, "goods of nobody")
            local list = {}
            for index, amount in pairs(players[from].goods) do list[#list+1] = {ForType = index, MaxAmount = amount, IsValid = amount > 0} end
            return list
        end},
    CityManager = {
        GetOperationTargets = function(city, kind)
            assert(kind == operation.BUILD, "targets of another operation")
            return {plots = city.free(4)}
        end,
        GetCommandTargets = function(city, kind, ask)
            assert(kind == "purchase" and ask.plot == 1, "a command of another kind")
            return {plots = city.sale()}
        end,
        RequestOperation = function(city, kind, order)
            local row, unit
            for key, info in pairs(ordered) do
                if order[key] then row, unit = byHash(info, order[key], "RequestOperation"), key == "unit" end
            end
            assert(kind == operation.BUILD and row and order.mode == "replace" and order.place == 0, "a malformed order")
            -- The site of a district may be laid out ahead of its time: the city then goes back to its work in the same turn.
            local laid = city.laid
            city.laid = nil
            if laid and laid.turn == turn and not order.x then
                count("site")
                city.making, city.given, city.left, city.dropped = laid.making, laid.given, laid.left, laid.dropped
            else assert(city.asked ~= turn or order.x and not laid, "two orders for one city in a turn") end
            if order.x and order.district then
                local dropped = {}
                for hash in pairs(city.dropped or {}) do dropped[hash] = true end
                city.laid = {turn = turn, making = city.making, given = city.given, left = city.left, dropped = dropped}
            end
            if order.district then city:places(row.DistrictType, order.x, order.y) end
            if city.making == city.given and city.given ~= 0 then
                -- Two rules that disagree send a city back and forth.
                local name = row.BuildingType or row.DistrictType or row.ProjectType or row.UnitType
                if row.Hash ~= city.making then
                    if city.dropped[row.Hash] then problem("a city goes back to what it was just taken off: " .. name) end
                    city.dropped[city.making] = true
                end
            else city.dropped = {} end
            city.given = row.Hash
            assert(city:GetBuildQueue():CanProduce(unit and {UnitType = row.Hash, MilitaryFormationType = FORMATION}
                or row.Hash), "an order the city cannot start")
            city.making, city.asked, city.left = row.Hash, turn, 0
            count("build", table.concat({row.BuildingType or row.DistrictType or row.ProjectType or row.UnitType,
                "in city", city.id, "at", tostring(order.x), tostring(order.y)}, " "))
            if unit and (row.PromotionClass == "PROMOTION_CLASS_SIEGE" or row.UnitType == "UNIT_BATTERING_RAM"
                or row.UnitType == "UNIT_SIEGE_TOWER") then count("siege", row.UnitType) end
        end},
    CityOperationTypes = operation, CityOperationResults = {PLOTS = "plots"}, CityCommandResults = {FAILURE_REASONS = "why", PLOTS = "plots"},
    CityCommandTypes = {PURCHASE = "purchase", PARAM_PLOT_PURCHASE = "plot"},
    MilitaryFormationTypes = {STANDARD_MILITARY_FORMATION = FORMATION, STANDARD_FORMATION = FORMATION},
    DefenseTypes = {DISTRICT_GARRISON = 0, DISTRICT_OUTER = 1},
    YieldTypes = setmetatable({}, {__index = function(_, name)
        return (tables.Yields.names["YIELD_" .. name] or error("no yield " .. tostring(name), 0)).Index
    end}),
    WarTypes = {SURPRISE_WAR = 1, FORMAL_WAR = 2, HOLY_WAR = 3, GOLDEN_AGE_WAR = 4, WAR_OF_RETRIBUTION = 5,
        IDEOLOGICAL_WAR = 6, TERRITORIAL_WAR = 7},
    TerrainManager = options.ruleset == "RULESET_EXPANSION_2"
        and {GetCoastalLowlandType = constant(0), IsProtected = constant(false)} or nil,
    GlobalParameters = setmetatable({}, {__index = function(_, name)
        return (tables.GlobalParameters.names[name] or {}).Value
    end}),
    NotificationManager = {SendNotification = sendNotice},
    -- The scripts guard much of what they ask. A guard must not hide a mistake here.
    pcall = function(...)
        local result = {pcall(...)}
        if not result[1] then problem(result[2]) end
        return unpack(result, 1, 9)
    end,
    print = function(...)
        local words = {}
        for i = 1, select("#", ...) do words[i] = tostring((select(i, ...))) end
        problem("said: " .. table.concat(words, " "))
    end,
}, {__index = _G})
-- City IDs repeat across players. Only the interface can ask whether a
-- city is an original capital. No city changes hands in these games.
local function interfaceCity(owner, id)
    local player = players[owner]
    local city = player and player:GetCities():FindID(id)
    if city then return {IsOriginalCapital = constant(city == player.cities[1])} end
end

-- Loading a saved game starts the scripts afresh. Only properties are kept. Before
-- that the interface hears that its game is over, and takes back what it has lent.
local closing, lent = nil, {}
local function start(scripts)
    if closing then
        closing()
        for name, mine in pairs(lent) do
            if shared[name] == mine then problem("the interface left " .. name .. " behind") end
        end
        closing, lent = nil, {}
    end
    for name in pairs(shared) do shared[name] = nil end
    uiEvents.PlayerTurnActivated = event()
    for _, name in ipairs({"CivvisRivalsActive", "CivvisElsewhere", "PlayerTurnStartComplete", "BuildingConstructed"}) do events[name] = event() end
    for _, name in ipairs({"CivvisRivals", not options.blind and "CivvisReport" or nil}) do
        local context, before = setmetatable({}, {__index = game}), {}
        -- Change only the mod's traversal. The stand-in must deal the same
        -- board to both Lua states, including when loading a saved game.
        if options.peer then
            context.pairs = function(t)
                local keys = {}
                for k in pairs(t) do keys[#keys+1] = k end
                local i = #keys+1
                return function()
                    i = i-1
                    if i > 0 then return keys[i], t[keys[i]] end
                end, t, nil
            end
        end
        for key, value in pairs(shared) do before[key] = value end
        if name == "CivvisReport" then
            context.Events = uiEvents
            context.ContextPtr = {SetShutdown = function(_, handler) closing = handler end}
            context.CityManager = setmetatable({GetCity = interfaceCity}, {__index = game.CityManager})
            context.GameConfiguration = setmetatable({IsHotseat = constant(options.table == "hotseat")},
                {__index = game.GameConfiguration})
            context.Locale = {Lookup = function(key) return (assert(key:match("^LOC_(.+)_NAME$"), "no such text: " .. key)) end}
            context.NotificationManager = {
                GetList = function(id)
                    local list = {}
                    for number in pairs(id == 0 and notices or {}) do list[#list+1] = number end
                    return list
                end,
                Find = function(id, number) return id == 0 and notices[number] and {GetTypeName = constant(notices[number].kind)} end,
                Dismiss = function(id, number)
                    assert(id == 0 and notices[number], "no such notice")
                    notices[number] = nil
                end}
        end
        setfenv(assert(loadstring(scripts[name], "=" .. name)), context)()
        for key, value in pairs(name == "CivvisReport" and shared or {}) do
            if before[key] ~= value then lent[key] = value end
        end
    end
end
local function opening(memory) return tostring(memory):match("^%a+|") end
-- An older build that cannot even start leaves its rivals to the game's own AI until the
-- save is loaded on this one.
if not options.before then start(options.scripts) else pcall(start, options.before) end

-- The game's own AI takes the cheapest thing when nobody chose.
local function cheapest(kind, may)
    local best
    for row in tables[kind]() do
        if may(row.Index) and (not best or row.Cost < best.Cost) then best = row end
    end
    return best and best.Index or -1
end
for current = 1, options.turns do
    turn = current
    if turn % 7 == 0 then
        change()
        -- All that a city was judged by is drawn anew: to go back to earlier work now is no quarrel of two rules.
        for i = 1, #options.seats do for _, city in ipairs(players[i].cities) do city.dropped = {} end end
        -- A Warrior of the person or of the barbarians beside one of a rival's cities, or nobody.
        players[0].units[1], wild[1] = nil, nil
        occupants = nil
        local seat = players[chance(2) + 1]
        local city = seat and seat.cities[chance(#seat.cities) + 1]
        if now.near and city then
            local stranger = chance(2) == 0
            local one = newUnit(stranger and 63 or 0, "UNIT_WARRIOR", city.x + 1 + chance(3), city.y + chance(3))
            if stranger then wild[1] = one else players[0].units[1] = one end
        end
    end
    local opened = {}
    if turn == options.reload then
        for i = 1, #options.seats do opened[i] = players[i].memory end
        start(options.scripts)
        count("reload")
    end
    playing = 0
    events.PlayerTurnStartComplete(0)
    playing = nil
    for key, reason in pairs(players[0].kept) do
        if key:find("Fault") then problem("kept: " .. tostring(reason):gsub("^%d+: ", "")) end
    end
    for i = 1, #options.seats do
        local me = players[i]
        local techs, culture = me:GetTechs(), me:GetCulture()
        if me.tech >= 0 and not tables.Technologies.rows[me.tech].Repeatable then me.techs[me.tech] = true end
        me.tech = cheapest("Technologies", function(index) return techs:CanResearch(index) end)
        if turn % 2 == 0 and me.civic >= 0 then
            if not tables.Civics.rows[me.civic].Repeatable then me.civics[me.civic] = true end
            me.finished, me.civic = turn, -1
        end
        if me.civic < 0 then me.civic = cheapest("Civics", function(index) return culture:CanProgress(index) end) end
        if me.nextGovernment then
            me.government, me.governed[me.nextGovernment], me.nextGovernment = me.nextGovernment, true, nil
            me:refill()
        elseif me.finished == turn then me:refill() end
        for _, city in ipairs({unpack(me.cities)}) do
            if turn % 3 == 0 then city.people = math.min(12, city.people + 1) end
            if city.making ~= 0 and city:works() then city:finish() end
        end
        if turn % 12 == 0 and #me.cities < 6 then newCity(me) end
        if i == 1 and options.seed % 2 == 0 and (turn == 14 or turn == 20) then
            -- A Great Prophet comes some turns before the religion he founds.
            if turn == 14 and tables.Units.names.UNIT_GREAT_PROPHET then me.prophet = newUnit(i, "UNIT_GREAT_PROPHET", 15, 20) me.units[#me.units+1] = me.prophet
            else
                for n = #me.units, 1, -1 do if me.units[n] == me.prophet then table.remove(me.units, n) end end
                occupants = nil
                me.religion = tables.Religions.names.RELIGION_BUDDHISM.Index
            end
        end
        for _, unit in ipairs(me.units) do unit.moves = unit:GetMaxMoves() unit.left = unit.moves end
        if turn % 9 == 0 then me.tokens = me.tokens + 1 end
        if turn % 40 == 0 then me.spent = 0 end
        playing = i
        local wants
        -- A silent controller can leave the old property untouched. Look
        -- for its read while Civ VI asks for this rival's first decision.
        if turn == options.reload then assessing = i end
        for condition = 1, #options.conditions do
            local active = events.CivvisRivalsActive(i, options.conditions[condition])
            if active then record("strategy", options.conditions[condition]) end
            wants = active or wants
        end
        assessing = nil
        -- Civ VI asks this one for its own plan of a religious win.
        if events.CivvisElsewhere(i) then record("strategy", "elsewhere") end
        events.PlayerTurnStartComplete(i)
        uiEvents.PlayerTurnActivated(i)
        playing = nil
        for n = #me.units, 1, -1 do
            local unit = me.units[n]
            -- A Settler that nobody led for ten turns founds its city as Civ VI's AI would.
            if unit.kind.UnitType == "UNIT_SETTLER" and unit.x >= 0 and turn - unit.born >= 10 then
                newCity(me)
                unit.x = -9999
            end
            if unit.x < 0 then table.remove(me.units, n) occupants = nil end
        end
        for _, unit in ipairs(me.units) do
            if unit.done and unit.done >= unit:GetBuildCharges() then problem("a Builder without charges that goes on") end
            -- The AI has its turn after our orders, and leads elsewhere what still has moves.
            if options.seed % 4 == 0 and unit.x >= 0 and unit.moves > 0 and (unit.kind.FoundCity or unit.kind.UnitType == "UNIT_BUILDER") then
                for step = 0, 5 do
                    local side = SIDES[(turn + unit.id + step) % 6]
                    local plot = plotAt(unit.x + side[1], unit.y + side[2])
                    if plot and not plot.sea and not plot:IsImpassable() and #standing(plot) == 0 then
                        unit.x, unit.y, unit.moves = plot.x, plot.y, 0
                        occupants = nil
                        count("astray")
                        break
                    end
                end
            end
        end
        if me.founder and me.founder.x >= 0 then problem("a Settler that founded a city and goes on") end
        me.founder = nil
        if me.owes then problem("an envoy sent for nothing") end
        if me.bought then problem("land for nothing") end
        if leftAlone(i) then
            count("quiet")
            if wants or next(me.kept) then problem("a rival of the original AI got a strategy") end
        elseif (not me.memory or (network and not wants)) and not (options.before and turn < options.reload) then
            problem("a CIVVIS rival got no strategy")
        elseif network then
            count("network")
        end
        for _, city in ipairs(me.cities) do
            -- In the game, the AI cancels its plan for a city the turn after an order and picks
            -- something else. Here it does so in every third game.
            if options.seed % 3 == 0 and city.making ~= 0 and city.making == city.given and city.asked ~= turn then
                count("taken")
                city.making, city.given = 0, 0
            end
            if city.making == 0 then city:choose() end
            if city.torn() then problem("a city is left to favor two yields") end
        end
        if opening(opened[i]) then
            if opening(me.memory) ~= opening(opened[i]) then problem("a reload changed the opening of a rival")
            elseif not wants or me.readMemory ~= opened[i] then problem("a rival ignored its saved strategy")
            elseif options.before then count("restored") end
        end
        for key, reason in pairs(me.kept) do
            if key:find("Fault") then problem("kept: " .. tostring(reason):gsub("^%d+: ", "")) end
        end
    end
end
return counts, problems, orders
