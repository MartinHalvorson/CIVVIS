-- A strict stand-in for Civilization VI, for `play.py`. Two rivals and a human player
-- on the rules of a real ruleset. What the scripts ask must make sense there and what
-- they order must be allowed, or it is a problem. The pace is invented: an order is
-- done on the next turn, or in every other game after what it costs. In every third game the
-- rival's own AI takes a city back the turn after an order, as in Civ VI. Wars, sieges, launches,
-- religions and debts come and go by seed. Builders walk and improve the land, some of them on
-- the orders of the rival's own AI.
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
-- Online games, a game set to Firaxis and the even slots of a split game belong to the
-- game's own AI. While the scripts answer for such a rival they may not order, say or keep a thing.
-- Player 0 is the person. The scripts may tell this one something, unless the whole game is left alone.
local playing
-- With `options.record`, every order as text, for `play.same`.
local orders = {}
local function leftAlone(id)
    return options.table == "online" or options.lineup == "firaxis" or options.lineup == "split" and id > 0 and id % 2 == 0
end
local function record(...)
    if options.record then orders[#orders+1] = table.concat({"turn", turn, "rival", tostring(playing), ...}, " ") end
end
local function count(what, which)
    counts[what] = (counts[what] or 0) + 1
    record(what, tostring(which))
    if playing and leftAlone(playing) then problem("a rival of the original AI got an order: " .. what) end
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
local born = 0
local function newUnit(name, x, y, owner)
    local row = tables.Units.names[name]
    born = born + 1
    local unit = {id = born, x = x, y = y, builder = name == "UNIT_BUILDER", charges = row.BuildCharges or 0, moves = 2, shown = 2, kept = {}}
    unit.GetType, unit.GetUnitType, unit.GetID, unit.GetOwner = constant(row.Index), constant(row.Index), constant(born), constant(owner)
    function unit:GetX() return self.x end
    function unit:GetY() return self.y end
    function unit:GetBuildCharges() return self.charges end
    function unit:GetMovesRemaining() return self.moves end
    function unit:HasMovedIntoZOC() return now.near and self.id % 5 == 0 end
    function unit:GetProperty(key) if self.kept[key] ~= nil then return self.kept[key] end end
    function unit:SetProperty(key, value) self.kept[key] = value end
    return unit
end

local players = {}
-- The religion that spreads: the person's among the rivals, a rival's among the person's cities.
local function spreading(id) return id == 0 and players[1].religion or now.faith end
local function newPlayer(id, seat)
    local me = {id = id, traits = seat and seat.traits or {}, kept = {}, techs = {}, civics = {}, tech = -1, civic = -1,
        government = 0, governed = {[0] = true}, cards = {}, projects = {}, cities = {}, units = {}}
    local techs, culture, stats, treasury, diplomacy = {}, {}, {}, {}, {}
    me.GetID, me.GetTeam, me.IsHuman = constant(id), constant(id), constant(seat == nil)
    me.IsMajor, me.IsAlive, me.WasEverAlive = constant(true), constant(true), constant(true)
    me.GetTechs, me.GetCulture, me.GetStats = constant(techs), constant(culture), constant(stats)
    me.GetTreasury, me.GetDiplomacy = constant(treasury), constant(diplomacy)
    me.GetCities, me.GetUnits = constant(group(me.cities)), constant(group(me.units))
    me.GetCities().GetCapitalCity = function() return me.cities[1] end
    me.GetEra = function() return math.min(7, math.floor(turn / 15)) end
    me.GetFavor, me.IsBarbarian = constant(30), constant(false)
    me.GetResources = constant({IsResourceVisible = function(_, index)
        return byIndex("Resources", index, "IsResourceVisible").PrereqTech == nil
    end})
    me.GetInfluence = constant({GetTokensToGive = constant(0)})
    me.GetTrade = constant({GetOutgoingRouteCapacity = constant(1), GetNumOutgoingRoutes = constant(1)})
    me.GetReligion = constant({GetFaithYield = constant(5),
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
    function me:GetProperty(key) if self.kept[key] ~= nil then return self.kept[key] end end
    function me:SetProperty(key, value)
        assert((seat or playing == id) and (type(value) == "string" or type(value) == "number"), "a property of the wrong kind: " .. key)
        self.kept[key] = value
        if key:find("Memory") then self.memory = value end
    end
    function me:AttachModifierByID(name) assert(tables.Modifiers.names[name], "no modifier " .. tostring(name)) end

    local function reached(row)
        return (not row.PrereqTech or me.techs[tables.Technologies.names[row.PrereqTech].Index] == true)
            and (not row.PrereqCivic or me.civics[tables.Civics.names[row.PrereqCivic].Index] == true)
    end
    me.reached = reached
    local function open(kind, done, needs, name, index, call)
        local row = byIndex(kind, index, call)
        if done[index] then return false end
        for _, before in ipairs(needs[row[name]] or {}) do
            if not done[tables[kind].names[before].Index] then return false end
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
    techs.GetScienceYield = constant(50)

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
            if reached(tables.Policies.names[by]) then return true end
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
    treasury.GetGoldBalance = function() return now.poor and 5 or 300 end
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
    for _, object in ipairs({me, culture, techs, stats, treasury, diplomacy}) do
        for name in pairs(options.lacks) do object[name] = nil end
    end
    players[id] = me
    return me
end

-- Civ VI has one Builder a tile.
local function builderAt(me, x, y)
    for _, unit in ipairs(me.units) do if unit.builder and unit.x == x and unit.y == y then return unit end end
end

local operation = {BUILD = 1, PARAM_BUILDING_TYPE = "building", PARAM_DISTRICT_TYPE = "district",
    PARAM_PROJECT_TYPE = "project", PARAM_UNIT_TYPE = "unit", PARAM_INSERT_MODE = "mode", VALUE_REPLACE_AT = "replace",
    PARAM_QUEUE_DESTINATION_LOCATION = "place", PARAM_X = "x", PARAM_Y = "y"}
local ordered = {building = "Buildings", district = "Districts", project = "Projects", unit = "Units"}
local FORMATION = 7

local function newCity(me)
    local id = #me.cities + 1
    local city = {id = id, districts = {}, buildings = {}, making = 0, left = 0, people = 1}
    city.GetID, city.GetX, city.GetY = constant(id), constant(10 + 5 * id), constant(10 * me.id + 10)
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
    end, GetReligionsInCity = function() return {{Religion = spreading(me.id), Followers = city.people}} end})
    function city:GetPopulation() return self.people end
    function city:GetYield(index) byIndex("Yields", index, "GetYield") return 8 + 2 * self.people end
    -- Room for four and for two more with each of some buildings, and now and then too few amenities.
    city.GetGrowth = constant({GetHousing = function()
            local room = 4
            for name in pairs(city.buildings) do room = room + 2 * (tables.Buildings.names[name].Housing or 0) end
            return room
        end, GetFoodSurplus = function() return 3 - id % 3 end, GetAmenities = constant(1),
        GetAmenitiesNeeded = function() return math.floor(city.people / 3) end})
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
        elseif unit and unit.UnitType == "UNIT_SETTLER" then
            self.people = self.people - 1
            newCity(me)
        elseif unit then
            local x = city:GetX()
            while unit.UnitType == "UNIT_BUILDER" and builderAt(me, x, city:GetY()) do x = x + 1 end
            me.units[#me.units+1] = newUnit(unit.UnitType, x, city:GetY(), me.id)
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
        if row.DistrictType and not placed[row.DistrictType] then place(row.DistrictType, self:GetX() + 2, self:GetY()) end
    end
    me.cities[id] = city
    return city
end

newPlayer(0)
newCity(players[0])
for i, seat in ipairs(options.seats) do
    local me = newPlayer(i, seat)
    newCity(me)
    me.units[1] = newUnit("UNIT_WARRIOR", 20, 10 * i + 10, i)
end
local majors = {players[0], players[1], players[2]}

-- What Builders made, by plot. Woods, hills and resources lie where the numbers of a plot say so.
local improved = {}
local resources = {}
for row in tables.Resources() do
    if row.ResourceClassType ~= "RESOURCECLASS_ARTIFACT" then resources[#resources+1] = row.Index end
end
local function newPlot(x, y)
    local index = 100 * y + x
    return {GetX = constant(x), GetY = constant(y), GetIndex = constant(index), IsWater = constant(false),
        IsCoastalLand = constant(x % 2 == 0), IsImpassable = constant(false), IsFreshWater = constant(true),
        GetOwner = constant((x + y) % 5 == 0 and -1 or math.floor(y / 10) - 1), GetWorkerCount = constant((x + y + turn) % 4 > 0 and 1 or 0),
        GetTerrainType = constant(tables.Terrains.names[x % 3 == 0 and "TERRAIN_PLAINS_HILLS" or "TERRAIN_PLAINS"].Index),
        GetFeatureType = constant(index % 7 == 0 and tables.Features.names.FEATURE_FOREST.Index or -1),
        GetResourceType = constant(index % 4 == 1 and resources[(index + options.seed) % #resources + 1] or -1),
        GetDistrictType = constant(-1), GetImprovementType = function() return improved[index] or -1 end,
        GetAdjacencyYield = function(_, _, _, district, yield)
            byIndex("Districts", district, "GetAdjacencyYield")
            byIndex("Yields", yield, "GetAdjacencyYield")
            return (7 * x + y) % 5
        end}
end
local function near(city, step) return 100 * city:GetY() + city:GetX() + step end
local function unitsAt(x, y)
    local found = {}
    for id = 0, 2 do
        for _, unit in ipairs(players[id].units) do if unit.x == x and unit.y == y then found[#found+1] = unit end end
    end
    -- The only computer unit a rival ever sees nearby: a Warrior of the human player.
    if now.near and (x + 3 * y + turn) % 9 == 0 then found[#found+1] = newUnit("UNIT_WARRIOR", x, y, 0) end
    return found
end
-- Improvements the rules allow on a plot, for the unit panel.
local fits, byBuilder
local function improvementsFor(me, plot)
    if not fits then
        fits, byBuilder = {}, {}
        for row in tables.Improvement_ValidBuildUnits() do byBuilder[row.ImprovementType] = byBuilder[row.ImprovementType] or row.UnitType == "UNIT_BUILDER" end
        for kind, column in pairs({Improvement_ValidTerrains = "TerrainType", Improvement_ValidFeatures = "FeatureType",
                Improvement_ValidResources = "ResourceType"}) do
            for row in tables[kind]() do fits[row[column]] = fits[row[column]] or {} table.insert(fits[row[column]], row) end
        end
    end
    local resource, feature = tables.Resources.rows[plot:GetResourceType()], tables.Features.rows[plot:GetFeatureType()]
    if resource and not me:GetResources():IsResourceVisible(resource.Index) then resource = nil end
    local list, terrain = {}, tables.Terrains.rows[plot:GetTerrainType()]
    for _, row in ipairs(fits[resource and resource.ResourceType or feature and feature.FeatureType or terrain.TerrainType] or {}) do
        local made = tables.Improvements.names[row.ImprovementType]
        if byBuilder[row.ImprovementType] and not made.TraitType and me.reached(made) and me.reached(row) and not (row.MustRemoveFeature and feature) then
            list[#list+1] = made.Index
        end
    end
    return list
end
local function atWork(unit)
    if not unit.builder or unit:GetOwner() ~= playing then error("an order for a unit that is not its Builder", 0) end
    return players[playing]
end
-- The calls for units that each side of the scripts has. The interface looks and does nothing.
local unitOperation = {BUILD_IMPROVEMENT = 11, PARAM_X = "x", PARAM_Y = "y", PARAM_IMPROVEMENT_TYPE = "improvement"}
local unitCalls = {
    CivvisReport = {
        CanStartOperation = function(unit, kind, _, ask, all)
            assert(kind == unitOperation.BUILD_IMPROVEMENT and ask.x == unit.x and ask.y == unit.y, "the panel of another tile")
            local me, plot = atWork(unit), newPlot(unit.x, unit.y)
            if unit:GetMovesRemaining() <= 0 or plot:GetOwner() ~= playing or plot:GetImprovementType() >= 0 then return false end
            local list = improvementsFor(me, plot)
            -- For "no advice" the game gives a number that is no improvement.
            if all then return #list > 0, {list = list, best = plot:GetIndex() % 2 == 0 and list[1] or -559038737} end
            for _, index in ipairs(list) do if tables.Improvements.rows[index].Hash == ask.improvement then return true end end
            return false
        end,
        GetMoveToPathEx = function(unit, goal)
            atWork(unit)
            local x, y, toX, toY = unit.x, unit.y, goal % 100, math.floor(goal / 100)
            local plots = {100 * y + x}
            while (x ~= toX or y ~= toY) and #plots < 30 do
                x = x + (toX > x and 1 or toX < x and -1 or 0)
                y = y + (toY > y and 1 or toY < y and -1 or 0)
                plots[#plots+1] = 100 * y + x
            end
            return {plots = plots}
        end,
        GetReachableMovement = function(unit)
            local far, list = atWork(unit) and unit.moves, {}
            for dx = -far, far do for dy = -far, far do list[#list+1] = 100 * (unit.y + dy) + unit.x + dx end end
            return list
        end},
    CivvisRivals = {
        MoveUnit = function(unit, x, y)
            atWork(unit)
            if unit.moves <= 0 or math.max(math.abs(x - unit.x), math.abs(y - unit.y)) ~= 1 or builderAt(players[playing], x, y) then
                error("a step the unit cannot make", 0)
            end
            unit.x, unit.y, unit.moves = x, y, unit.moves - 1
            count("walk", unit.id .. " to " .. x .. "," .. y)
        end,
        FinishMoves = function(unit) atWork(unit) unit.moves = 0 end,
        Kill = function(unit)
            local me = atWork(unit)
            if (unit.used or 0) < unit.charges then error("a Builder sent away with work left in it", 0) end
            for i = #me.units, 1, -1 do if me.units[i] == unit then table.remove(me.units, i) end end
        end}}
local improvementBuilder = {SetImprovementType = function(plot, index, id)
    local row, worker = byIndex("Improvements", index, "SetImprovementType"), builderAt(players[id], plot:GetX(), plot:GetY())
    if id ~= playing or not worker or worker.moves <= 0 or (worker.used or 0) >= worker.charges then
        error("an improvement without a Builder for it", 0)
    end
    if plot:GetOwner() ~= id or plot:GetImprovementType() >= 0 then error("an improvement where none can be", 0) end
    local allowed = false
    for _, may in ipairs(improvementsFor(players[id], plot)) do allowed = allowed or may == index end
    if not allowed then error("an improvement the rules refuse: " .. row.ImprovementType, 0) end
    improved[plot:GetIndex()], worker.used = index, (worker.used or 0) + 1
    count("improve", row.ImprovementType .. " at " .. plot:GetIndex())
end}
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
-- What GAME_MODE holds: the game's hashes of SINGLEPLAYER, HOTSEAT and INTERNET. Only the
-- interface has `IsHotseat`. The game script stopped on that call, and no Hot Seat rival
-- of versions up to 8 had a strategy.
local gameModes = {single = 3915931367, hotseat = 208129763, online = 1161765858}
local sight = {IsVisible = constant(true), IsUnitVisible = constant(true), IsRevealed = function(_, x) return x % 2 == 0 end}
-- What the person is told (Warn.lua). The game keeps one notice of a kind at a place, and two of a kind can break its panel.
local notices, told, sent = {}, {}, 0
local function sendNotice(id, kind, title, text, x, y)
    local row = byHash("Notifications", kind, "SendNotification")
    assert(id == 0 and playing == 0, "a notice for somebody else")
    for _, words in ipairs({title, text}) do
        assert(type(words) == "string" and not words:find("LOC_") and not words:find("nil"), "words that say nothing: " .. tostring(words))
    end
    assert((x == nil) == (y == nil) and (not x or newPlot(x, y)), "half a place")
    for _, notice in pairs(notices) do assert(notice.kind ~= row.NotificationType, "two notices of a kind: " .. title) end
    assert(not told[title], "told twice: " .. title)
    sent = sent + 1
    told[title], notices[sent] = true, {kind = row.NotificationType}
    count("notice", title)
end
local game = setmetatable({
    GameInfo = tables, ExposedMembers = shared, GameEvents = events, Players = {[0] = players[0], players[1], players[2]},
    PlayersVisibility = {[0] = sight, sight, sight}, DirectionTypes = {NUM_DIRECTION_TYPES = 6},
    PlayerConfigurations = setmetatable({}, {__index = function(_, id)
        local seat = options.seats[id] or {leader = "LEADER_QIN", civ = "CIVILIZATION_CHINA"}
        return {GetLeaderTypeName = constant(seat.leader), GetCivilizationTypeName = constant(seat.civ),
            GetCivilizationDescription = constant(seat.civ), GetCivilizationShortDescription = constant("LOC_" .. seat.civ .. "_NAME"),
            GetLeaderName = constant(seat.leader)}
    end}),
    PlayerManager = {GetAliveMajors = constant(majors), GetWasEverAliveMajors = constant(majors),
        GetAliveMinors = function()
            return {{GetID = constant(9), GetInfluence = constant({GetSuzerain = constant(now.suzerain)})}}
        end},
    GameConfiguration = {IsAnyMultiplayer = constant(options.table ~= "single"), GetStartTurn = constant(1),
        GetGameSpeedType = constant(tables.GameSpeeds.names[options.speed].Hash), GetRuleSet = constant(options.ruleset),
        GetValue = function(key)
            -- Civ VI answers with no value at all, not nil, for a setting the game was not begun with.
            if key:find("^CIVVIS_") and key ~= "CIVVIS_LINEUP" then return end
            return key == "CIVVIS_LINEUP" and options.lineup or key == "GAME_SYNC_RANDOM_SEED" and options.seed
                or key == "GAME_MODE" and gameModes[options.table]
                or options.modes[key] or 0
        end},
    Game = {GetCurrentGameTurn = function() return turn end, GetLocalPlayer = constant(0), SetProperty = constant(nil),
        GetProperty = constant(nil), IsAllowStrategicCommands = constant(true),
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
        end, GetName = function(_, index) return byIndex("Religions", index, "GetName").ReligionType end}),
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
    Map = {GetPlot = newPlot, GetPlotByIndex = function(i) return newPlot(i % 100, math.floor(i / 100)) end,
        GetMapSize = constant(tables.Maps.names.MAPSIZE_SMALL.Hash), GetGridSize = constant(74),
        GetAdjacentPlot = function(x, y, direction) return newPlot(x + 1 + direction % 3, y) end,
        GetPlotDistance = function(x1, y1, x2, y2) return math.max(math.abs(x1 - x2), math.abs(y1 - y2)) end,
        GetPlotXYWithRangeCheck = function(x, y, dx, dy) return newPlot(x + dx, y + dy) end,
        GetCityPlots = constant({GetPurchasedPlots = function(_, city)
            local list = {}
            for step = 1, 4 do list[#list+1], list[#list+2] = near(city, step), near(city, step) + 100 end
            return list
        end})},
    Units = {GetUnitsInPlot = function() return now.near and chance(4) == 0 and {newUnit("UNIT_WARRIOR", 1, 1, 0)} or {} end,
        GetUnitsInPlotLayerID = function(x, y, layer) assert(layer == -1, "units of another layer") return unitsAt(x, y) end},
    MapLayers = {ANY = -1}, UnitOperationTypes = unitOperation, UnitOperationResults = {IMPROVEMENTS = "list", BEST_IMPROVEMENT = "best"},
    CityManager = {
        GetOperationTargets = function(city, kind)
            assert(kind == operation.BUILD, "targets of another operation")
            return {plots = {near(city, 1), near(city, 3)}}
        end,
        RequestOperation = function(city, kind, order)
            local row, unit
            for key, info in pairs(ordered) do
                if order[key] then row, unit = byHash(info, order[key], "RequestOperation"), key == "unit" end
            end
            assert(kind == operation.BUILD and row and order.mode == "replace" and order.place == 0, "a malformed order")
            assert(city.asked ~= turn, "two orders for one city in a turn")
            if order.district then city:places(row.DistrictType, order.x, order.y) end
            if city.making == city.given and city.given ~= 0 then
                -- Two rules that disagree send a city back and forth.
                local name = row.BuildingType or row.DistrictType or row.ProjectType or row.UnitType
                if row.Hash == city.making then problem("an order for what the city builds already: " .. name) end
                if city.dropped[row.Hash] then problem("a city goes back to what it was just taken off: " .. name) end
                city.dropped[city.making] = true
            else city.dropped = {} end
            city.given = row.Hash
            assert(city:GetBuildQueue():CanProduce(unit and {UnitType = row.Hash, MilitaryFormationType = FORMATION}
                or row.Hash), "an order the city cannot start")
            city.making, city.asked, city.left = row.Hash, turn, 0
            count("build", table.concat({row.BuildingType or row.DistrictType or row.ProjectType or row.UnitType,
                "in city", city.id, "at", tostring(order.x), tostring(order.y)}, " "))
        end},
    CityOperationTypes = operation, CityOperationResults = {PLOTS = "plots"}, CityCommandResults = {FAILURE_REASONS = "why"},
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
-- Loading a saved game starts the scripts afresh. Only properties are kept.
local function start(scripts)
    for name in pairs(shared) do shared[name] = nil end
    for _, name in ipairs({"CivvisRivalsActive", "PlayerTurnStartComplete", "BuildingConstructed"}) do events[name] = event() end
    for _, name in ipairs({"CivvisRivals", not options.blind and "CivvisReport" or nil}) do
        local context = setmetatable({UnitManager = unitCalls[name]}, {__index = game})
        if name == "CivvisRivals" then context.ImprovementBuilder = improvementBuilder end
        if name == "CivvisReport" then
            -- The interface does not see yet that a new turn gave the units their moves back.
            context.Players = setmetatable({}, {__index = function(_, id)
                local me = players[id]
                return me and setmetatable({GetUnits = function()
                    local seen = {}
                    for i, unit in ipairs(me.units) do
                        seen[i] = setmetatable({GetMovesRemaining = function() return unit.shown end}, {__index = unit})
                    end
                    return group(seen)
                end}, {__index = me})
            end})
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
    end
end
local function opening(me) return tostring(me.memory):match("^%a+|") or "nothing" end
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
    if turn % 7 == 0 then change() end
    local opened = {}
    if turn == options.reload then
        for i = 1, #options.seats do opened[i] = opening(players[i]) end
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
        for _, unit in ipairs(me.units) do unit.shown, unit.moves = unit.moves, 2 end
        if turn == 20 and i == 1 and options.seed % 2 == 0 then me.religion = tables.Religions.names.RELIGION_BUDDHISM.Index end
        playing = i
        local wants
        for condition = 1, #options.conditions do
            local active = events.CivvisRivalsActive(i, options.conditions[condition])
            if active then record("strategy", options.conditions[condition]) end
            wants = active or wants
        end
        events.PlayerTurnStartComplete(i)
        playing = nil
        if leftAlone(i) then
            count("quiet")
            if wants or next(me.kept) then problem("a rival of the original AI got a strategy") end
        elseif not me.memory and not (options.before and turn < options.reload) then
            problem("a CIVVIS rival got no strategy")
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
        -- Its AI uses a Builder now and then: one step, or a charge for an improvement of its own.
        for n = #me.units, 1, -1 do
            local unit = me.units[n]
            if unit.builder and unit.moves > 0 and (unit.id + turn) % 6 == 0 then
                local x = unit.x + 1 - 2 * (turn % 2)
                if unit.id % 2 == 1 then unit.charges = unit.charges - 1
                elseif not builderAt(me, x, unit.y) then unit.x = x end
                unit.moves = 0
                if unit.charges <= 0 then table.remove(me.units, n) end
            end
        end
        if (opened[i] or "nothing") ~= "nothing" and opening(me) ~= opened[i] then problem("a reload changed the opening of a rival") end
        for key, reason in pairs(me.kept) do
            if key:find("Fault") then problem("kept: " .. tostring(reason):gsub("^%d+: ", "")) end
        end
    end
end
return counts, problems, orders
