-- What a rival's cities build next. Civ VI's own AI holds an auction between
-- armies, walls, wonders and everything else, and schools often lose it: at turn
-- 100 of our Deity test games a third of its cities had no Campus and half had no
-- University. Here schools go first, and the auction decides the rest.
--
-- An order is the one the production panel gives a player (ProductionPanel.lua:
-- 334-420 and 2119-2135). It is only for something the game says this city can
-- start now, at its full cost, on a tile the game offers. Nothing is given away.
local cityChoices, districtBase
local function cityTypes()
    if cityChoices then return end
    cityChoices, districtBase = {}, {}
    local function add(base, row, kind)
        cityChoices[base] = cityChoices[base] or {}
        table.insert(cityChoices[base], {row = row, kind = kind})
    end
    for row in GameInfo.Buildings() do add(row.BuildingType, row, "BUILDING") end
    for row in GameInfo.BuildingReplaces() do
        add(row.ReplacesBuildingType, GameInfo.Buildings[row.CivUniqueBuildingType], "BUILDING")
    end
    for row in GameInfo.Districts() do
        add(row.DistrictType, row, "DISTRICT")
        districtBase[row.Index] = row.DistrictType
    end
    for row in GameInfo.DistrictReplaces() do
        local own = GameInfo.Districts[row.CivUniqueDistrictType]
        add(row.ReplacesDistrictType, own, "DISTRICT")
        districtBase[own.Index] = row.ReplacesDistrictType
    end
end

-- What to look for in a city that has nothing under way, by the rival's lane and stage.
local schools = {"BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "DISTRICT_CAMPUS", "BUILDING_RESEARCH_LAB"}
local cityPlans = {
    moonshot = {"BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "DISTRICT_CAMPUS", "BUILDING_RESEARCH_LAB",
        "BUILDING_WORKSHOP", "BUILDING_FACTORY", "BUILDING_COAL_POWER_PLANT",
        "BUILDING_FOSSIL_FUEL_POWER_PLANT", "BUILDING_POWER_PLANT", "DISTRICT_INDUSTRIAL_ZONE"},
    tourist = {"BUILDING_AMPHITHEATER", "BUILDING_MUSEUM_ART", "BUILDING_MUSEUM_ARTIFACT", "DISTRICT_THEATER",
        "BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "DISTRICT_CAMPUS", "BUILDING_BROADCAST_CENTER", "BUILDING_RESEARCH_LAB",
        "BUILDING_WORKSHOP"},
    holy = {"BUILDING_SHRINE", "BUILDING_TEMPLE", "DISTRICT_HOLY_SITE", "BUILDING_LIBRARY", "BUILDING_UNIVERSITY",
        "DISTRICT_CAMPUS", "BUILDING_RESEARCH_LAB", "BUILDING_WORKSHOP"},
    swing = {"BUILDING_CONSULATE", "BUILDING_CHANCERY", "DISTRICT_DIPLOMATIC_QUARTER", "BUILDING_LIBRARY",
        "BUILDING_UNIVERSITY", "DISTRICT_CAMPUS", "BUILDING_RESEARCH_LAB", "BUILDING_WORKSHOP", "BUILDING_FACTORY",
        "DISTRICT_INDUSTRIAL_ZONE"},
    siege = {"BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "BUILDING_WORKSHOP", "BUILDING_FACTORY",
        "BUILDING_BARRACKS", "BUILDING_STABLE", "BUILDING_ARMORY", "BUILDING_MILITARY_ACADEMY",
        "DISTRICT_CAMPUS", "DISTRICT_INDUSTRIAL_ZONE", "BUILDING_RESEARCH_LAB"},
    score = {"BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "DISTRICT_CAMPUS", "BUILDING_AMPHITHEATER", "DISTRICT_THEATER",
        "BUILDING_RESEARCH_LAB", "BUILDING_WORKSHOP", "BUILDING_FACTORY", "DISTRICT_INDUSTRIAL_ZONE",
        "BUILDING_MUSEUM_ART", "BUILDING_MUSEUM_ARTIFACT", "BUILDING_BROADCAST_CENTER"},
}
local stagePlans = {
    INDUSTRY = {"BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "BUILDING_WORKSHOP", "BUILDING_FACTORY",
        "BUILDING_COAL_POWER_PLANT", "BUILDING_FOSSIL_FUEL_POWER_PLANT", "BUILDING_POWER_PLANT",
        "DISTRICT_INDUSTRIAL_ZONE", "DISTRICT_CAMPUS", "BUILDING_RESEARCH_LAB"},
    TOUR = {"BUILDING_AMPHITHEATER", "BUILDING_MUSEUM_ART", "BUILDING_MUSEUM_ARTIFACT", "BUILDING_BROADCAST_CENTER",
        "DISTRICT_THEATER", "BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "DISTRICT_CAMPUS", "BUILDING_RESEARCH_LAB",
        "BUILDING_WORKSHOP", "BUILDING_FACTORY"},
    AIR = {"BUILDING_AIRPORT", "BUILDING_HANGAR", "DISTRICT_AERODROME", "BUILDING_MILITARY_ACADEMY",
        "BUILDING_ARMORY", "BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "BUILDING_WORKSHOP", "BUILDING_FACTORY",
        "DISTRICT_INDUSTRIAL_ZONE", "DISTRICT_CAMPUS", "BUILDING_RESEARCH_LAB"},
}
local function lanePlan(lane, job)
    if lane == "moonshot" and job == "INDUSTRY" then return stagePlans.INDUSTRY end
    if lane == "tourist" and job == "TOUR" then return stagePlans.TOUR end
    if lane == "siege" and job == "AIR" then return stagePlans.AIR end
    return cityPlans[lane] or cityPlans.moonshot
end
local neighborYield = {
    DISTRICT_CAMPUS = "YIELD_SCIENCE",
    DISTRICT_THEATER = "YIELD_CULTURE",
    DISTRICT_HOLY_SITE = "YIELD_FAITH",
    DISTRICT_INDUSTRIAL_ZONE = "YIELD_PRODUCTION",
    DISTRICT_HARBOR = "YIELD_GOLD",
    DISTRICT_COMMERCIAL_HUB = "YIELD_GOLD",
}
local laserStations = {"PROJECT_ORBITAL_LASER", "PROJECT_TERRESTRIAL_LASER"}

-- The first question is whether the city could ever make it, the second whether it
-- can start now. After a yes to the first alone the order fails and a turn is lost.
local function canMake(queue, row)
    return queue:CanProduce(row.Hash, true) == true and queue:CanProduce(row.Hash, false, true) == true
end

local function buildOrder(row, kind)
    return {[CityOperationTypes["PARAM_" .. kind .. "_TYPE"]] = row.Hash,
        [CityOperationTypes.PARAM_INSERT_MODE] = CityOperationTypes.VALUE_REPLACE_AT,
        [CityOperationTypes.PARAM_QUEUE_DESTINATION_LOCATION] = 0}
end

-- Gathering Storm's coastal warning, available on a player's own plots
-- (SettlerWarningIconManager.lua:65-72). A higher band floods later. A dry
-- or protected site is preferable to any of them for a Spaceport.
local function lowland(plot)
    if not (plot and GameInfo.Buildings.BUILDING_FLOOD_BARRIER and TerrainManager
        and TerrainManager.GetCoastalLowlandType and TerrainManager.IsProtected) then return nil end
    local band = TerrainManager.GetCoastalLowlandType(plot)
    if band and band >= 0 and TerrainManager.IsProtected(plot) == false then return band end
end
local function districtOrder(player, city, row, yield, fits)
    local offer = CityManager.GetOperationTargets(city, CityOperationTypes.BUILD, {[CityOperationTypes.PARAM_DISTRICT_TYPE] = row.Hash})
    local yieldRow = yield and GameInfo.Yields and GameInfo.Yields[yield]
    local best, highest, most
    for _, index in pairs(offer and offer[CityOperationResults.PLOTS] or {}) do
        local plot = Map.GetPlotByIndex(index)
        if plot and (not fits or fits(plot)) then
            local worth = yieldRow and read(plot, "GetAdjacencyYield", 0, player:GetID(), city:GetID(), row.Index, yieldRow.Index) or 0
            local height = row.DistrictType == "DISTRICT_SPACEPORT" and lowland(plot) or math.huge
            if not best or height > highest or height == highest and (worth > most or worth == most and index < best:GetIndex()) then
                best, highest, most = plot, height, worth
            end
        end
    end
    if not best then return nil end
    local order = buildOrder(row, "DISTRICT")
    order[CityOperationTypes.PARAM_X], order[CityOperationTypes.PARAM_Y] = best:GetX(), best:GetY()
    return order
end

local function nextOrder(player, city, queue, plan, settled, job)
    local has = {}
    for _, district in city:GetDistricts():Members() do has[districtBase[district:GetType()]] = true end
    for _, name in ipairs(plan) do
        for _, choice in ipairs(cityChoices[name] or {}) do
            if choice.kind == "BUILDING" then
                if canMake(queue, choice.row) then return buildOrder(choice.row, "BUILDING") end
            elseif (settled or (job == "FOUND" and name == "DISTRICT_HOLY_SITE")) and not has[name] and canMake(queue, choice.row) then
                local order = districtOrder(player, city, choice.row, neighborYield[name])
                if order then return order end
            end
        end
    end
end

-- Work that can wait for a school: walls, wonders, Encampments (except in the
-- domination lane), city projects and, in peace, soldiers (except in siege).
-- The game keeps what a city has already put into it. The Statue of Liberty
-- never waits: its four points can win the game.
local function canWait(hash, atWar, lane)
    local row = GameInfo.Buildings[hash]
    if row and row.BuildingType == "BUILDING_STATUE_LIBERTY" then return false end
    if row then
        if row.IsWonder or (row.OuterDefenseHitPoints or 0) > 0 then return true end
        return lane ~= "siege" and row.PrereqDistrict == "DISTRICT_ENCAMPMENT"
    end
    row = GameInfo.Districts[hash]
    if row then return lane ~= "siege" and row.DistrictType == "DISTRICT_ENCAMPMENT" end
    row = GameInfo.Projects[hash]
    if row then return not row.SpaceRace end
    row = GameInfo.Units[hash]
    return row ~= nil and not atWar and lane ~= "siege" and (row.Combat or 0) > 0
end

-- A completed but pillaged Spaceport needs work before it can launch.
-- For a district the city already has, the production panel checks whether
-- work can start now and whether the location is flooded. It keeps the plot
-- (ProductionPanel.lua:386-404, 1910-1941, 1996).
local function canBuildPort(site, port)
    if site.port then return false end
    if site.now == port.Hash then return true end
    if not site.pillaged then return canMake(site.queue, port) end
    -- Only interrupt work that can wait for a school. Keep soldiers even in peace.
    if site.now and site.now ~= 0 and not canWait(site.now, true) then return false end
    if not read(site.queue, "HasBeenPlaced", false, port.Hash) then return false end
    local ready, results = site.queue:CanProduce(port.Hash, false, true)
    local reasons = results and CityCommandResults and results[CityCommandResults.FAILURE_REASONS]
    return ready == true and not (reasons and next(reasons))
end

-- The space race goes to the city that finishes it first. In 61 of 144 recorded
-- programs the launches were in the rival's strongest city. In 40 another city
-- made half as much Production again, or more.
local launchNames = {"PROJECT_LAUNCH_EARTH_SATELLITE", "PROJECT_LAUNCH_MOON_LANDING", "PROJECT_LAUNCH_MARS_BASE",
    "PROJECT_LAUNCH_MARS_REACTOR", "PROJECT_LAUNCH_MARS_HABITATION", "PROJECT_LAUNCH_MARS_HYDROPONICS",
    "PROJECT_LAUNCH_EXOPLANET_EXPEDITION"}
local function spaceProgram(player, taken, ports)
    local stats, port = player:GetStats(), GameInfo.Districts.DISTRICT_SPACEPORT
    if not (stats and port) then return end
    local open, rows, left = {}, {}, 0
    for _, name in ipairs(launchNames) do
        local project = GameInfo.Projects[name]
        if project and read(stats, "GetNumProjectsAdvanced", 0, project.Index) == 0 then open[#open+1] = project end
    end
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        local row = {city = city, queue = queue, now = queue:GetCurrentProductionTypeHash(),
            pace = math.max(1, read(city, "GetYield", 1, GameInfo.Yields.YIELD_PRODUCTION.Index))}
        local districts = city:GetDistricts()
        for _, district in districts:Members() do
            if district:GetType() == port.Index and read(district, "IsComplete", true) then
                row.pillaged = read(districts, "IsPillaged", false, port.Index)
                row.port, ports[city:GetID()] = not row.pillaged, district
            end
        end
        rows[#rows+1] = row
    end
    if #open == 0 or #rows == 0 then return end
    for _, project in ipairs(open) do left = left + read(rows[1].queue, "GetProjectCost", 0, project.Index) end
    -- The launch at hand goes to the spaceport that finishes it first.
    local ends
    for _, row in ipairs(rows) do
        if row.port then ends = math.min(ends or math.huge, left / row.pace) end
    end
    for _, project in ipairs(open) do
        local best, turns
        for _, row in ipairs(rows) do
            if row.port and (row.now == project.Hash or canMake(row.queue, project)) then
                local need = (read(row.queue, "GetProjectCost", 0, project.Index)
                    - read(row.queue, "GetProjectProgress", 0, project.Index)) / row.pace
                if not best or need < turns then best, turns = row, need end
            end
        end
        if best then
            taken[best.city:GetID()] = true
            if best.now ~= project.Hash then
                CityManager.RequestOperation(best.city, CityOperationTypes.BUILD, buildOrder(project, "PROJECT"))
            end
            break
        end
    end
    -- A spaceport goes where the whole program would end first, also beside one in
    -- a weak city if that saves more than three turns. A city may be able to make
    -- one and have no tile for it: then the next best is asked.
    local sites = {}
    for _, row in ipairs(rows) do
        if not taken[row.city:GetID()] and canBuildPort(row, port) then
            row.ends = (read(row.queue, "GetDistrictCost", 0, port.Index) - read(row.queue, "GetDistrictProgress", 0, port.Index)
                + left) / row.pace
            if row.now == port.Hash then ends = math.min(ends or math.huge, row.ends) end
            sites[#sites+1] = row
        end
    end
    table.sort(sites, function(a, b)
        if a.ends ~= b.ends then return a.ends < b.ends end
        return a.city:GetID() < b.city:GetID()
    end)
    for _, site in ipairs(sites) do
        if site.ends + 3 >= (ends or math.huge) then return end
        local order = (site.pillaged or read(site.queue, "HasBeenPlaced", false, port.Hash)) and buildOrder(port, "DISTRICT")
            or districtOrder(player, site.city, port, "YIELD_PRODUCTION")
        if order then
            taken[site.city:GetID()] = true
            CityManager.RequestOperation(site.city, CityOperationTypes.BUILD, order)
            return
        end
    end
end

-- Builders for land that citizens work and nobody has improved. At turn 90 of our
-- Deity test games a rival had 67 citizens and 31 improved tiles: half its people
-- worked bare land, while a Builder costs less than a Library and serves three tiles.
local improvements
local function improvable(player, plot)
    if not improvements then
        improvements = {}
        for _, name in ipairs({"IMPROVEMENT_FARM", "IMPROVEMENT_MINE", "IMPROVEMENT_LUMBER_MILL"}) do
            local kind = {needs = GameInfo.Improvements[name], terrains = {}, features = {}}
            for row in GameInfo.Improvement_ValidTerrains() do
                if row.ImprovementType == name then kind.terrains[row.TerrainType] = row end
            end
            for row in GameInfo.Improvement_ValidFeatures() do
                if row.ImprovementType == name then kind.features[row.FeatureType] = row end
            end
            improvements[#improvements+1] = kind
        end
    end
    local function allowed(row)
        return row and (not row.PrereqTech or player:GetTechs():HasTech(GameInfo.Technologies[row.PrereqTech].Index))
            and (not row.PrereqCivic or player:GetCulture():HasCivic(GameInfo.Civics[row.PrereqCivic].Index))
    end
    -- What grows on a tile decides alone: a Farm fits plains, not the woods on them.
    local feature, terrain = GameInfo.Features[plot:GetFeatureType()], GameInfo.Terrains[plot:GetTerrainType()]
    for _, kind in ipairs(improvements) do
        local place = feature and kind.features[feature.FeatureType] or not feature and terrain and kind.terrains[terrain.TerrainType]
        if allowed(kind.needs) and place and allowed(place) then return true end
    end
    return false
end

-- As many Builders as there is such land for, counting the work of those it has and
-- those under way, in the cities with the most of it.
local function sendBuilders(player, taken, atWar, lane)
    local builder = GameInfo.Units.UNIT_BUILDER
    if not builder then return end
    -- The game wants to know a unit's formation as well when it is asked for one.
    local ask = {Hash = {UnitType = builder.Hash, MilitaryFormationType = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION}}
    local work, rows = 0, {}
    for _, unit in player:GetUnits():Members() do
        if unit:GetType() == builder.Index then work = work - unit:GetBuildCharges() end
    end
    for _, city in player:GetCities():Members() do
        local queue, bare = city:GetBuildQueue(), 0
        for _, index in pairs(Map.GetCityPlots():GetPurchasedPlots(city) or {}) do
            local plot = Map.GetPlotByIndex(index)
            if plot and plot:GetWorkerCount() > 0 and plot:GetDistrictType() < 0 and plot:GetImprovementType() < 0
                    and not plot:IsWater() and improvable(player, plot) then bare = bare + 1 end
        end
        local now = queue:GetCurrentProductionTypeHash()
        work = work + bare
        if now == builder.Hash then work = work - builder.BuildCharges end
        if bare > 0 and not taken[city:GetID()] and (not now or now == 0 or canWait(now, atWar, lane)) then
            rows[#rows+1] = {city = city, queue = queue, bare = bare}
        end
    end
    table.sort(rows, function(a, b)
        if a.bare ~= b.bare then return a.bare > b.bare end
        return a.city:GetID() < b.city:GetID()
    end)
    for _, row in ipairs(rows) do
        if work < builder.BuildCharges then return end
        if canMake(row.queue, ask) then
            taken[row.city:GetID()] = true
            work = work - builder.BuildCharges
            CityManager.RequestOperation(row.city, CityOperationTypes.BUILD, buildOrder(builder, "UNIT"))
        end
    end
end

-- Leave room for Settlers until the fourth city or the equivalent of turn
-- 45 on Online speed. Count turns since this game's start, as the report does.
local function speedCost()
    local speed = GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()]
    return speed and speed.CostMultiplier or 100
end

local function pastOpening(player)
    if player:GetCities():GetCount() >= 4 then return true end
    local turn = Game.GetCurrentGameTurn() - GameConfiguration.GetStartTurn() + 1
    return turn * 50 >= 45 * speedCost()
end

-- Scouts fight too, but hold nothing: they do not count.
local function soldiers(player)
    local count = 0
    for _, unit in player:GetUnits():Members() do
        local row = GameInfo.Units[unit:GetType()]
        if (row.Combat or 0) > 0 and row.PromotionClass ~= "PROMOTION_CLASS_RECON" then count = count + 1 end
    end
    return count
end

-- The next Settler, before anybody has to wait for it. Civ VI first opens a settling
-- party and picks its site, and only then orders the Settler: in 20 logged games a
-- party stood waiting for units on a third of the first 100 turns. A party takes a
-- unit that exists before it orders one, so a Settler already trained goes at once.
--
-- A Trader for a trade route that stands empty is the same. At Prince the wish for one
-- lasted nine turns on average (94 of them, read every five turns, so short ones are
-- missed), and after the opening the plan asks for no Settler as long as it lasts.
--
-- The plan says when either is wanted, and that none is in a queue (EXPAND and TRADE,
-- see `response`). The city that is done first trains it, in place of work that can
-- wait. A soldier under way only waits when every city has one, and a rival without
-- any gets that first: a Settler does not travel alone.
local trainees = {EXPAND = "UNIT_SETTLER", TRADE = "UNIT_TRADER"}
local function train(player, taken, atWar, lane, support)
    local unit = trainees[support] and GameInfo.Units[trainees[support]]
    if not unit then return end
    local guards = soldiers(player)
    if guards == 0 then return end
    local ask = {Hash = {UnitType = unit.Hash, MilitaryFormationType = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION}}
    -- 12 turns on Online speed, where everything costs half. A city that needs longer
    -- does more for its rival by growing.
    local best, least = nil, 12 * speedCost() / 50
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        local now = queue:GetCurrentProductionTypeHash()
        if now == unit.Hash then return end
        local free = not now or now == 0 or canWait(now, atWar, lane)
            and (not GameInfo.Units[now] or guards >= player:GetCities():GetCount())
        if free and not taken[city:GetID()] and city:GetPopulation() > (unit.PopulationCost or 0) then
            local turns = (read(queue, "GetUnitCost", math.huge, unit.Index) - read(queue, "GetUnitProgress", 0, unit.Index))
                / math.max(1, read(city, "GetYield", 1, GameInfo.Yields.YIELD_PRODUCTION.Index))
            if (turns < least or not best and turns == least) and canMake(queue, ask) then best, least = city, turns end
        end
    end
    if best then
        taken[best:GetID()] = true
        CityManager.RequestOperation(best, CityOperationTypes.BUILD, buildOrder(unit, "UNIT"))
    end
end

-- One city launches, and it makes about a fifth of its rival's Production. Great
-- People carry the rest over: Stephanie Kwolek and Wernher von Braun double the pace
-- of every launch, Carl Sagan and Sergei Korolev bring most of one. A player earns
-- them with city projects, and a Campus project also turns 15% of its city's
-- Production into Science, for which the next launch often waits.
local spaceEngineers = {GREAT_PERSON_INDIVIDUAL_ROBERT_GODDARD = true, GREAT_PERSON_INDIVIDUAL_SERGEI_KOROLEV = true,
    GREAT_PERSON_INDIVIDUAL_WERNHER_VON_BRAUN = true}
local function peopleForSpace()
    local people = Game.GetGreatPeople and Game.GetGreatPeople()
    local scientist, engineer = false, false
    for _, entry in ipairs(people and read(people, "GetTimeline", {}) or {}) do
        local person = entry.Individual and GameInfo.GreatPersonIndividuals[entry.Individual]
        if person and (entry.Claimant == nil or entry.Claimant == -1) then
            -- From the Atomic Era on the Scientists who help a launch are next in line.
            if person.GreatPersonClassType == "GREAT_PERSON_CLASS_SCIENTIST" and GameInfo.Eras[person.EraType].ChronologyIndex
                >= GameInfo.Eras.ERA_ATOMIC.ChronologyIndex then scientist = true end
            if spaceEngineers[person.GreatPersonIndividualType] then engineer = true end
        end
    end
    return scientist, engineer
end

local function soldiers(player)
    local count = 0
    for _, unit in player:GetUnits():Members() do
        if (GameInfo.Units[unit:GetType()].Combat or 0) > 0 then count = count + 1 end
    end
    return count
end

-- What opens a wall: a ram or a siege tower, beside which every melee unit gets its
-- full strength against the city, and guns. The best that a rival can have comes first.
local siegeTrain
local function siegeKind(row)
    if row.UnitType == "UNIT_BATTERING_RAM" or row.UnitType == "UNIT_SIEGE_TOWER" then return "ram" end
    return row.PromotionClass == "PROMOTION_CLASS_SIEGE" and "gun" or nil
end
local function siegeTypes()
    if siegeTrain then return siegeTrain end
    siegeTrain = {ram = {}, gun = {}}
    for row in GameInfo.Units() do
        local kind = siegeTrain[siegeKind(row) or 0]
        if kind then kind[#kind+1] = row end
    end
    for _, kind in pairs(siegeTrain) do
        table.sort(kind, function(a, b)
            if (a.Bombard or 0) ~= (b.Bombard or 0) then return (a.Bombard or 0) > (b.Bombard or 0) end
            if a.Cost ~= b.Cost then return a.Cost > b.Cost end
            return a.UnitType < b.UnitType
        end)
    end
    return siegeTrain
end

-- Civ VI starts an attack on a walled city whether or not it has anything to open the
-- walls with, and then waits for a siege unit nobody trains. In 15 games against its own
-- AI 235 of 429 such attacks had none, and three of those ever struck. With one 13% did,
-- with two or three a quarter. Before turn 60 four of the five rivals with a ram struck,
-- one of the nine with guns alone. So a rival that means to conquer gets a ram, then two
-- guns, once it has four soldiers to go with them. A soldier in training waits for them
-- if every city has one.
local function bringSiege(player, taken, atWar, lane)
    local have, army = {ram = 0, gun = 0}, 0
    local function counted(row)
        local kind = row and siegeKind(row)
        if kind then have[kind] = have[kind] + 1 end
        return kind
    end
    for _, unit in player:GetUnits():Members() do
        local row = GameInfo.Units[unit:GetType()]
        if not counted(row) and (row.Combat or 0) > 0 then army = army + 1 end
    end
    if army < 4 then return end
    local free, cities = {}, player:GetCities()
    for _, city in cities:Members() do
        local now = city:GetBuildQueue():GetCurrentProductionTypeHash()
        local unit = now and GameInfo.Units[now] or nil
        if not counted(unit) and not taken[city:GetID()] and (not now or now == 0
                or canWait(now, atWar, lane) or army >= cities:GetCount() and unit and (unit.Combat or 0) > 0) then
            free[#free+1] = city
        end
    end
    local function order(kind)
        for _, unit in ipairs(siegeTypes()[kind]) do
            local ask = {Hash = {UnitType = unit.Hash, MilitaryFormationType = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION}}
            -- 12 turns on Online speed, where everything costs half.
            local best, least = nil, 12 * speedCost() / 50
            for _, city in ipairs(free) do
                local queue = city:GetBuildQueue()
                local turns = (read(queue, "GetUnitCost", math.huge, unit.Index) - read(queue, "GetUnitProgress", 0, unit.Index))
                    / math.max(1, read(city, "GetYield", 1, GameInfo.Yields.YIELD_PRODUCTION.Index))
                if (turns < least or not best and turns == least) and canMake(queue, ask) then best, least = city, turns end
            end
            if best then
                taken[best:GetID()] = true
                CityManager.RequestOperation(best, CityOperationTypes.BUILD, buildOrder(unit, "UNIT"))
                return true
            end
        end
    end
    -- After Civil Engineering nobody can train a ram.
    if have.ram == 0 and order("ram") then return end
    if have.gun < 2 then order("gun") end
end

-- A Spaceport the rival already built can be on low ground. On one map
-- the first coastal flood coincided with an expedition stopping at 900 of
-- 1,050 Production. Use a gap between launches to protect that district.
local function portBarrier(port, queue)
    local barrier = GameInfo.Buildings.BUILDING_FLOOD_BARRIER
    if not (barrier and Map.GetPlot and canMake(queue, barrier)) then return end
    local x, y = read(port, "GetX"), read(port, "GetY")
    if x and y and lowland(Map.GetPlot(x, y)) then return buildOrder(barrier, "BUILDING") end
end

-- Only a Temple lets a city train Apostles, and only an Apostle can launch the
-- Inquisition that wins its own cities back. Every founder gets one Temple, in the
-- most productive city that can start it.
local function firstTemple(player, taken, atWar, lane)
    local own = read(read(player, "GetReligion"), "GetReligionTypeCreated", -1)
    local faith = own >= 0 and GameInfo.Religions[own]
    if not faith or faith.Pantheon then return end
    local best, order, pace = nil, nil, -1
    for _, city in player:GetCities():Members() do
        local queue, buildings = city:GetBuildQueue(), city:GetBuildings()
        local current = queue:GetCurrentProductionTypeHash()
        for _, choice in ipairs(cityChoices.BUILDING_TEMPLE or {}) do
            local row = choice.row
            if current == row.Hash or read(buildings, "HasBuilding", false, row.Index) then return end
            local free = not current or current == 0 or canWait(current, atWar, lane)
            local rate = read(city, "GetYield", 0, GameInfo.Yields.YIELD_PRODUCTION.Index)
            if free and not taken[city:GetID()] and rate > pace and canMake(queue, row) then
                best, order, pace = city, buildOrder(row, "BUILDING"), rate
            end
        end
    end
    if best then
        taken[best:GetID()] = true
        CityManager.RequestOperation(best, CityOperationTypes.BUILD, order)
    end
end

-- First place in one of the World Congress competitions is worth Diplomatic points.
-- A leader short of a few can win the game with one that nobody else enters. From
-- eight points before that, work that can wait gives way to the project that scores,
-- in up to half of the cities.
local contests = {"PROJECT_SEND_AID", "PROJECT_TRAIN_ATHLETES", "PROJECT_TRAIN_ASTRONAUTS", "PROJECT_DECOMMISSION_COAL_POWER_PLANT"}
-- How many points the strongest rival it has met is short of a diplomatic win,
-- whether that rival is ahead of this one, and whether Diplomatic Victory is enabled.
local function votesLeft(player, diplo)
    if not Game.IsVictoryEnabled("VICTORY_DIPLOMATIC") then return math.huge, false, false end
    local function points(who) return read(read(who, "GetStats"), "GetDiplomaticVictoryPoints", 0) end
    local goal, most = tonumber(GlobalParameters.DIPLOMATIC_VICTORY_POINTS_REQUIRED) or 20, 0
    for _, other in ipairs(PlayerManager.GetAliveMajors()) do
        if other:GetTeam() ~= player:GetTeam() and diplo:HasMet(other:GetID()) then most = math.max(most, points(other)) end
    end
    return goal - most, most > points(player), true
end

-- Open coast next to a tile: with a Harbor there, the Statue of Liberty has a place.
local function besideCoast(plot)
    local coast = GameInfo.Terrains.TERRAIN_COAST
    for direction = 0, DirectionTypes.NUM_DIRECTION_TYPES - 1 do
        local side = Map.GetAdjacentPlot(plot:GetX(), plot:GetY(), direction)
        if side and coast and side:GetTerrainType() == coast.Index and side:GetOwner() == plot:GetOwner()
            and side:GetDistrictType() < 0 and side:GetFeatureType() < 0 and side:GetResourceType() < 0 then return true end
    end
    return false
end

-- The Statue of Liberty is worth four of the twenty points, and there is only one.
-- In nine recorded games the player worked on it in six and no rival ever did. Many
-- rivals had the civic for it in time, few had the Harbor it stands beside. So one
-- city builds first the Harbor, then the Statue: the city that is done with it first.
local function claimStatue(player, taken, atWar, lane)
    local statue = GameInfo.Buildings.BUILDING_STATUE_LIBERTY
    local civic = statue and GameInfo.Civics[statue.PrereqCivic]
    if not civic or not player:GetCulture():HasCivic(civic.Index) then return end
    for _, other in ipairs(PlayerManager.GetAliveMajors()) do
        for _, city in other:GetCities():Members() do
            if city:GetBuildings():HasBuilding(statue.Index) then return end
        end
    end
    -- 30 turns on Online speed, where everything costs half.
    local limit = 30 * speedCost() / 50
    local best, order, least = nil, nil, limit
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        local current = queue:GetCurrentProductionTypeHash()
        local under = current and GameInfo.Districts[current]
        if current == statue.Hash or under and districtBase[under.Index] == "DISTRICT_HARBOR" then return end
        if not taken[city:GetID()] and (not current or current == 0 or canWait(current, atWar, lane)) then
            local pace = math.max(1, read(city, "GetYield", 1, GameInfo.Yields.YIELD_PRODUCTION.Index))
            local left = read(queue, "GetBuildingCost", 0, statue.Index) - read(queue, "GetBuildingProgress", 0, statue.Index)
            if canMake(queue, statue) then
                -- The game's own auction sometimes takes the city off a wonder that is
                -- under way. It keeps its place and is taken up again without one
                -- (ProductionPanel.lua:343-361).
                if left / pace <= limit and read(queue, "HasBeenPlaced", false, statue.Hash) then
                    best, order, least = city, buildOrder(statue, "BUILDING"), 0
                elseif left / pace <= least then
                    local offer = CityManager.GetOperationTargets(city, CityOperationTypes.BUILD, {[CityOperationTypes.PARAM_BUILDING_TYPE] = statue.Hash})
                    local _, index = next(offer and offer[CityOperationResults.PLOTS] or {})
                    local plot = index and Map.GetPlotByIndex(index)
                    if plot then
                        best, order, least = city, buildOrder(statue, "BUILDING"), left / pace
                        order[CityOperationTypes.PARAM_X], order[CityOperationTypes.PARAM_Y] = plot:GetX(), plot:GetY()
                    end
                end
            else
                for _, choice in ipairs(cityChoices.DISTRICT_HARBOR or {}) do
                    local row = choice.row
                    local ends = (left + read(queue, "GetDistrictCost", 0, row.Index) - read(queue, "GetDistrictProgress", 0, row.Index)) / pace
                    local harbor = ends <= least and canMake(queue, row) and (read(queue, "HasBeenPlaced", false, row.Hash)
                        and buildOrder(row, "DISTRICT") or districtOrder(player, city, row, "YIELD_GOLD", besideCoast))
                    if harbor then best, order, least = city, harbor, ends end
                end
            end
        end
    end
    if best then
        taken[best:GetID()] = true
        CityManager.RequestOperation(best, CityOperationTypes.BUILD, order)
    end
end

local function compete(player, taken, atWar, lane)
    local open, room = {}, player:GetCities():GetCount() / 2
    for _, city in player:GetCities():Members() do
        local id, queue = city:GetID(), city:GetBuildQueue()
        local current = queue:GetCurrentProductionTypeHash()
        local free = not taken[id] and (not current or current == 0 or canWait(current, atWar, lane))
        for _, name in ipairs(contests) do
            local row = GameInfo.Projects[name]
            if row and current == row.Hash then
                taken[id], room = true, room - 1
                break
            end
            if row and free and canMake(queue, row) then
                open[#open+1] = {city = city, row = row, pace = read(city, "GetYield", 0, GameInfo.Yields.YIELD_PRODUCTION.Index)}
                break
            end
        end
    end
    table.sort(open, function(a, b) return a.pace > b.pace end)
    for _, entry in ipairs(open) do
        if room < 1 then break end
        room, taken[entry.city:GetID()] = room - 1, true
        CityManager.RequestOperation(entry.city, CityOperationTypes.BUILD, buildOrder(entry.row, "PROJECT"))
    end
end

local function laneProject(lane, job)
    if lane == "holy" and job == "FOUND" then return GameInfo.Projects.PROJECT_ENHANCE_DISTRICT_HOLY_SITE end
    if lane == "tourist" and job == "TOUR" then return GameInfo.Projects.PROJECT_ENHANCE_DISTRICT_THEATER end
    if lane == "swing" and job == "CONGRESS" then return GameInfo.Projects.PROJECT_CARBON_RECAPTURE end
end

local function directCities(id, lane, job, support)
    local player = Players[id]
    if not eligible(player) or not (CityManager and CityManager.RequestOperation) then return end
    cityTypes()
    local taken, ports = {}, {}
    if job == "PORT" or job == "LAUNCH" or job == "RESEARCH" then spaceProgram(player, taken, ports) end
    -- A rival that must defend itself keeps its own choices, all but the space race.
    local guard = support == "GUARD"
    local diplo, atWar = player:GetDiplomacy(), false
    for _, other in ipairs(PlayerManager.GetAliveMajors()) do
        if other:GetID() ~= id and read(diplo, "IsAtWarWith", false, other:GetID()) then atWar = true end
    end
    if lane == "siege" and not guard then bringSiege(player, taken, atWar, lane) end
    train(player, taken, atWar, lane, support)
    local settled = pastOpening(player)
    if settled and not guard and job ~= "LASER" then
        local short, behind, diploOn = votesLeft(player, diplo)
        local swingRace = lane == "swing" and diploOn and (job == "STATUE" or job == "CONGRESS")
        if (behind and short <= 12) or swingRace then claimStatue(player, taken, atWar, lane) end
        if short <= 8 or swingRace then compete(player, taken, atWar, lane) end
        firstTemple(player, taken, atWar, lane)
        sendBuilders(player, taken, atWar, lane)
    end
    local campus, zone = GameInfo.Projects.PROJECT_ENHANCE_DISTRICT_CAMPUS, GameInfo.Projects.PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE
    local science, engineer = false, false
    if lane == "moonshot" and job ~= "LASER" and not guard and campus and zone then
        science, engineer = peopleForSpace()
        science = science or job == "PORT" or job == "LAUNCH" or job == "RESEARCH"
    end
    local specialtyProject = not guard and job ~= "LASER" and laneProject(lane, job) or nil
    -- With a soldier for every city the next one can wait too.
    local safe = (science or engineer) and soldiers(player) >= player:GetCities():GetCount()
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        local current = queue:GetCurrentProductionTypeHash()
        local idle = not current or current == 0
        local order
        if job == "LASER" then
            for _, name in ipairs(laserStations) do
                local row = GameInfo.Projects[name]
                if row and current == row.Hash then break end
                if row and canMake(queue, row) then order = buildOrder(row, "PROJECT") break end
            end
        end
        if not order and not guard and not taken[city:GetID()] and (idle or canWait(current, atWar, lane)) then
            local port = ports[city:GetID()]
            order = port and portBarrier(port, queue)
                or nextOrder(player, city, queue, idle and lanePlan(lane, job) or schools, settled, job)
        end
        if not order and (science or engineer) and not taken[city:GetID()] and current ~= campus.Hash and current ~= zone.Hash
            and (idle or canWait(current, atWar, lane) and (safe or not GameInfo.Units[current])) then
            if science and canMake(queue, campus) then order = buildOrder(campus, "PROJECT")
            elseif engineer and canMake(queue, zone) then order = buildOrder(zone, "PROJECT") end
        end
        if not order and specialtyProject and not taken[city:GetID()] and current ~= specialtyProject.Hash
            and (idle or (job == "FOUND" and canWait(current, atWar, lane)))
            and canMake(queue, specialtyProject) then
            order = buildOrder(specialtyProject, "PROJECT")
        end
        if order then CityManager.RequestOperation(city, CityOperationTypes.BUILD, order) end
    end
end
