-- What a rival's cities build next. Civ VI's own AI holds an auction between
-- armies, walls, wonders and everything else, and schools often lose it: at turn
-- 100 of our Deity test games a third of its cities had no Campus and half had no
-- University. Give each specialty its own priorities before the common schools.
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

-- What to look for in a city that has nothing under way, by the rival's lane.
local schools = {"BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "DISTRICT_CAMPUS", "BUILDING_RESEARCH_LAB"}
local cityPlans = {
    foundry = {"BUILDING_WORKSHOP", "BUILDING_FACTORY", "DISTRICT_INDUSTRIAL_ZONE"},
    swing = {"BUILDING_CONSULATE", "BUILDING_CHANCERY", "DISTRICT_DIPLOMATIC_QUARTER"},
    siege = {"BUILDING_ARMORY", "BUILDING_MILITARY_ACADEMY", "BUILDING_BARRACKS", "DISTRICT_ENCAMPMENT"},
    tourist = {"BUILDING_AMPHITHEATER", "BUILDING_MUSEUM_ART", "BUILDING_MUSEUM_ARTIFACT", "DISTRICT_THEATER",
        "BUILDING_BROADCAST_CENTER"},
    holy = {"BUILDING_SHRINE", "BUILDING_TEMPLE", "DISTRICT_HOLY_SITE"},
}
local airPlan = {"BUILDING_HANGAR", "BUILDING_AIRPORT", "DISTRICT_AERODROME"}
local otherPlan = {"BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "DISTRICT_CAMPUS", "BUILDING_RESEARCH_LAB",
    "BUILDING_WORKSHOP", "BUILDING_FACTORY"}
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

-- A completed Terrestrial Laser Station adds five Power demand. Its speed
-- bonus lasts only while this city is powered. Industrial Zone Logistics
-- supplies all the Power while active (Expansion2_Projects.xml:59,127-133,
-- 193-201). Keep it running if it is the only reason the lights are on.
local function powerLasers(city, queue, current, zone)
    local power = read(city, "GetPower")
    if not (zone and power and GameInfo.Buildings_XP2) then return false end
    local active = current == zone.Hash
    local full = read(power, "IsFullyPowered")
    local project = read(power, "IsFullyPoweredByActiveProject")
    if not (full == false and project == false or active and full == true and project == true) then return false end
    local required = read(power, "GetRequiredPower")
    local free = read(power, "GetFreePower")
    local temporary = read(power, "GetTemporaryPower")
    if not (required and free and temporary) then return false end
    if required < 5 or free < 0 or temporary < 0 or free + temporary >= required then return false end

    -- Count even pillaged buildings against the demand. Only an extra five
    -- beyond that upper bound is evidence for a station in this city.
    local buildings, load, known = city:GetBuildings(), 0, false
    for row in GameInfo.Buildings_XP2() do
        if (row.RequiredPower or 0) > 0 then
            local info = GameInfo.Buildings[row.BuildingType]
            if not info then return false end
            known = true
            if buildings:HasBuilding(info.Index) then load = load + row.RequiredPower end
        end
    end
    return known and required >= load + 5 and (active or canMake(queue, zone))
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
-- Government Plaza has no adjacency yield of its own; it grants +1 major
-- adjacency to adjacent specialty districts (Expansion1_Districts.xml:47-58,
-- 69-73). Prefer tiles next to existing specialty districts, then open owned
-- land tiles that can host future ones.
local function plazaWorth(plot)
    if not (DirectionTypes and Map.GetAdjacentPlot) then return 0 end
    local score = 0
    for direction = 0, DirectionTypes.NUM_DIRECTION_TYPES - 1 do
        local side = Map.GetAdjacentPlot(plot:GetX(), plot:GetY(), direction)
        if side and side:GetOwner() == plot:GetOwner() then
            local kind = side:GetDistrictType()
            if kind >= 0 and neighborYield[districtBase[kind]] then
                score = score + 4
            elseif kind < 0 and not read(side, "IsWater", false) and not read(side, "IsImpassable", false) then
                score = score + 1
            end
        end
    end
    return score
end

-- Placing a district takes the tile out of use. Among equally good sites
-- spare the tile a citizen works or a Builder improved (PlotToolTip.lua:652,670).
local function unusedSite(plot)
    return read(plot, "GetWorkerCount", 0) == 0 and read(plot, "GetImprovementType", -1) < 0
end

local function districtOrder(player, city, row, yield, fits)
    local offer = CityManager.GetOperationTargets(city, CityOperationTypes.BUILD, {[CityOperationTypes.PARAM_DISTRICT_TYPE] = row.Hash})
    local yieldRow = yield and GameInfo.Yields and GameInfo.Yields[yield]
    local best, highest, most, unused
    for _, index in pairs(offer and offer[CityOperationResults.PLOTS] or {}) do
        local plot = Map.GetPlotByIndex(index)
        if plot and (not fits or fits(plot, player)) then
            local worth = yieldRow and read(plot, "GetAdjacencyYield", 0, player:GetID(), city:GetID(), row.Index, yieldRow.Index)
                or row.DistrictType == "DISTRICT_GOVERNMENT" and plazaWorth(plot) or 0
            local height = row.DistrictType == "DISTRICT_SPACEPORT" and lowland(plot) or math.huge
            if not best or height > highest or height == highest and worth > most then
                best, highest, most, unused = plot, height, worth, nil
            elseif height == highest and worth == most then
                if unused == nil then unused = unusedSite(best) end
                local free = unusedSite(plot)
                if free and not unused or free == unused and index < best:GetIndex() then
                    best, unused = plot, free
                end
            end
        end
    end
    if not best then return nil end
    local order = buildOrder(row, "DISTRICT")
    order[CityOperationTypes.PARAM_X], order[CityOperationTypes.PARAM_Y] = best:GetX(), best:GetY()
    return order
end

-- A placed district keeps its plot. A repair can be absent from the list of
-- new districts. Check the city can start work now, including flood warnings
-- (ProductionPanel.lua:386-404, 1910-1941, 1996).
local function canResume(queue, row)
    local ready, results = queue:CanProduce(row.Hash, false, true)
    local reasons = results and CityCommandResults and results[CityCommandResults.FAILURE_REASONS]
    return ready == true and not (reasons and next(reasons))
end

local function plannedDistrict(player, city, queue, row, yield, district, idle)
    if district then
        if not idle or district:GetType() ~= row.Index then return end
        if read(district, "IsComplete", true) and not read(city:GetDistricts(), "IsPillaged", false, row.Index) then return end
    elseif not canMake(queue, row) then return end
    if read(queue, "HasBeenPlaced", false, row.Hash) then
        if idle and canResume(queue, row) then return buildOrder(row, "DISTRICT") end
    elseif not district then
        return districtOrder(player, city, row, yield)
    end
end

local function nextOrder(player, city, queue, plan, settled, idle, skip)
    local has = {}
    for _, district in city:GetDistricts():Members() do has[districtBase[district:GetType()]] = district end
    for _, name in ipairs(plan) do
        for _, choice in ipairs(cityChoices[name] or {}) do
            if choice.kind == "BUILDING" then
                if canMake(queue, choice.row) then return buildOrder(choice.row, "BUILDING") end
            elseif settled and choice.row ~= skip then
                local order = plannedDistrict(player, city, queue, choice.row, neighborYield[name], has[name], idle)
                if order then return order end
            end
        end
    end
end

-- Work that can wait for a school: walls, wonders, Encampments, city projects and,
-- in peace, soldiers. The game keeps what a city has already put into it. The Statue
-- of Liberty never waits: its four points can win the game.
local function canWait(hash, atWar, keepArmy)
    local row = GameInfo.Buildings[hash]
    if row and row.BuildingType == "BUILDING_STATUE_LIBERTY" then return false end
    if row then
        if row.IsWonder or (row.OuterDefenseHitPoints or 0) > 0 then return true end
        return not keepArmy and row.PrereqDistrict == "DISTRICT_ENCAMPMENT"
    end
    row = GameInfo.Districts[hash]
    if row then return not keepArmy and row.DistrictType == "DISTRICT_ENCAMPMENT" end
    row = GameInfo.Projects[hash]
    if row then return not row.SpaceRace end
    row = GameInfo.Units[hash]
    return row ~= nil and not atWar and not keepArmy and (row.Combat or 0) > 0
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
    return read(site.queue, "HasBeenPlaced", false, port.Hash) and canResume(site.queue, port)
end

-- What a Spaceport still takes. A repair starts with three quarters done (52 of 54
-- recorded ones), but on the turn of the damage the queue reports nothing done yet.
local function portWork(site, port)
    local cost = read(site.queue, "GetDistrictCost", 0, port.Index)
    local made = read(site.queue, "GetDistrictProgress", 0, port.Index)
    return math.max(0, cost - math.max(made, site.pillaged and cost * 0.75 or 0))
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
            -- Sabotage or a raid stops a launch, and it would start from nothing in another
            -- city. What was made is kept: the repair and the rest are often done sooner.
            local back, least = nil, math.ceil(turns)
            for _, row in ipairs(rows) do
                local made = row.pillaged and read(row.queue, "GetProjectProgress", 0, project.Index) or 0
                if made > 0 and canBuildPort(row, port) then
                    local need = math.ceil(portWork(row, port) / row.pace)
                        + math.ceil((read(row.queue, "GetProjectCost", 0, project.Index) - made) / row.pace)
                    if need < least then back, least = row, need end
                end
            end
            if back then
                taken[back.city:GetID()] = true
                if back.now ~= port.Hash then
                    CityManager.RequestOperation(back.city, CityOperationTypes.BUILD, buildOrder(port, "DISTRICT"))
                end
            end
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
            row.ends = (portWork(row, port) + left) / row.pace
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
            local kind = {needs = GameInfo.Improvements[name], terrains = {}, features = {},
                gain = name == "IMPROVEMENT_FARM" and 0.5 or 1}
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
    local gain
    for _, kind in ipairs(improvements) do
        local place = feature and kind.features[feature.FeatureType] or not feature and terrain and kind.terrains[terrain.TerrainType]
        if allowed(kind.needs) and place and allowed(place) then gain = math.max(gain or 0, kind.gain) end
    end
    return gain
end

-- The production panel's cost and progress are by index, turns by hash
-- (ProductionPanel.lua:2126-2138). Choose one idle queue across the empire.
local function trainFirst(player, taken, unit, gain, limit)
    local ask = {Hash = {UnitType = unit.Hash, MilitaryFormationType = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION}}
    local best, soonest
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        local current = queue:GetCurrentProductionTypeHash()
        if not gain and current == unit.Hash then return end
        if not taken[city:GetID()] and (not current or current == 0)
                and (gain or city:GetPopulation() >= 2) and canMake(queue, ask) then
            local cost = read(queue, "GetUnitCost", 0, unit.Index)
            local left = math.max(0, cost - read(queue, "GetUnitProgress", 0, unit.Index))
            local turns = read(queue, "GetTurnsLeft", 0, unit.Hash)
            if turns <= 0 then
                local pace = read(city, "GetYield", 0, GameInfo.Yields.YIELD_PRODUCTION.Index)
                turns = pace > 0 and math.ceil(left / pace) or math.huge
            end
            if cost > 0 and turns < math.huge and (not gain or turns + left / gain <= limit)
                    and (not best or turns < soonest or turns == soonest and city:GetID() < best:GetID()) then
                best, soonest = city, turns
            end
        end
    end
    if best then
        taken[best:GetID()] = true
        CityManager.RequestOperation(best, CityOperationTypes.BUILD, buildOrder(unit, "UNIT"))
    end
end

-- EXPAND already passed the planner's defense, victory and city-site checks.
-- Do not keep training Settlers while one still needs a site.
local function expand(player, taken)
    local settler = GameInfo.Units.UNIT_SETTLER
    if not settler then return end
    for _, unit in player:GetUnits():Members() do
        if unit:GetType() == settler.Index then return end
    end
    trainFirst(player, taken, settler)
end

-- As many Builders as there is such land for, counting the work of those it has and
-- those under way, in the cities with the most of it, but not in the launch city.
local function sendBuilders(player, taken, atWar, site, limit)
    local builder = GameInfo.Units.UNIT_BUILDER
    if not builder then return end
    -- The game wants to know a unit's formation as well when it is asked for one.
    local ask = {Hash = {UnitType = builder.Hash, MilitaryFormationType = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION}}
    local work, farms, rows = 0, 0, {}
    for _, unit in player:GetUnits():Members() do
        if unit:GetType() == builder.Index then work = work - unit:GetBuildCharges() end
    end
    for _, city in player:GetCities():Members() do
        local queue, bare = city:GetBuildQueue(), 0
        for _, index in pairs(Map.GetCityPlots():GetPurchasedPlots(city) or {}) do
            local plot = Map.GetPlotByIndex(index)
            if plot and plot:GetWorkerCount() > 0 and plot:GetDistrictType() < 0 and plot:GetImprovementType() < 0
                    and not plot:IsWater() then
                local gain = improvable(player, plot)
                if gain then bare = bare + 1 end
                if gain == 0.5 then farms = farms + 1 end
            end
        end
        local now = queue:GetCurrentProductionTypeHash()
        work = work + bare
        if now == builder.Hash then work = work - builder.BuildCharges end
        if not limit and bare > 0 and city:GetID() ~= site and not taken[city:GetID()] and (not now or now == 0 or canWait(now, atWar)) then
            rows[#rows+1] = {city = city, queue = queue, bare = bare}
        end
    end
    if limit then
        -- production_first.rs credits existing charges with the best jobs.
        -- Approximate a Mine or Mill as +1 Production, a Farm as +1 Food.
        local jobs = math.min(work, builder.BuildCharges)
        local mines = math.min(jobs, math.max(0, work - farms))
        if jobs > 0 then trainFirst(player, taken, builder, mines + 0.5 * (jobs - mines), limit) end
        return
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

-- One city launches, and it makes about a fifth of its rival's Production. Great
-- People carry the rest over: Stephanie Kwolek and Wernher von Braun double the pace
-- of every launch, Carl Sagan and Sergei Korolev bring most of one. A player earns
-- them with city projects, and a Campus project also turns 15% of its city's
-- Production into Science, for which the next launch often waits.
local spaceEngineers = {GREAT_PERSON_INDIVIDUAL_ROBERT_GODDARD = true, GREAT_PERSON_INDIVIDUAL_SERGEI_KOROLEV = true,
    GREAT_PERSON_INDIVIDUAL_WERNHER_VON_BRAUN = true}
local function peopleForSpace(scientist)
    local people = Game.GetGreatPeople and Game.GetGreatPeople()
    local engineer = false
    for _, entry in ipairs(people and read(people, "GetTimeline", {}) or {}) do
        local person = (entry.Claimant == nil or entry.Claimant == -1)
            and entry.Individual and GameInfo.GreatPersonIndividuals[entry.Individual]
        if person then
            -- From the Atomic Era on the Scientists who help a launch are next in line.
            if not scientist and person.GreatPersonClassType == "GREAT_PERSON_CLASS_SCIENTIST" and GameInfo.Eras[person.EraType].ChronologyIndex
                >= GameInfo.Eras.ERA_ATOMIC.ChronologyIndex then scientist = true end
            if spaceEngineers[person.GreatPersonIndividualType] then engineer = true end
            if scientist and engineer then break end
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
local function firstTemple(player, taken, atWar)
    local own = read(read(player, "GetReligion"), "GetReligionTypeCreated", -1)
    local faith = own >= 0 and GameInfo.Religions[own]
    if not faith or faith.Pantheon then return end
    local best, order, pace = nil, nil, -1
    local damaged = false
    for _, city in player:GetCities():Members() do
        local queue, buildings = city:GetBuildQueue(), city:GetBuildings()
        local current = queue:GetCurrentProductionTypeHash()
        local idle = not current or current == 0
        for _, choice in ipairs(cityChoices.BUILDING_TEMPLE or {}) do
            local row = choice.row
            if current == row.Hash then return end
            if read(buildings, "HasBuilding", false, row.Index) then
                if not read(buildings, "IsPillaged", false, row.Index) then return end
                -- A damaged Temple rules out a new one. An idle city can
                -- restore it in one turn. Its Apostles follow the city's
                -- majority religion (ProductionPanel.lua:1284-1290, 2073).
                if not damaged then best, order = nil, nil end
                damaged = true
                if idle and not taken[city:GetID()] and (not best or city:GetID() < best:GetID())
                        and read(read(city, "GetReligion"), "GetMajorityReligion", -1) == own
                        and canMake(queue, row) and read(queue, "GetTurnsLeft", 0, row.Hash) == 1 then
                    best, order = city, buildOrder(row, "BUILDING")
                end
            elseif not damaged and not taken[city:GetID()] and (idle or canWait(current, atWar)) then
                local rate = read(city, "GetYield", 0, GameInfo.Yields.YIELD_PRODUCTION.Index)
                if rate > pace and canMake(queue, row) then
                    best, order, pace = city, buildOrder(row, "BUILDING"), rate
                end
            end
        end
    end
    if best then
        taken[best:GetID()] = true
        CityManager.RequestOperation(best, CityOperationTypes.BUILD, order)
    end
end

-- Government Plaza (1 per empire, unlocked at CIVIC_STATE_WORKFORCE;
-- Expansion1_Districts.xml:19) and its mutually exclusive Tier 1-3 buildings
-- (Expansion1_Buildings.xml:27-35,97-114,123-142; Expansion2_Buildings_Major.xml:27,46-62).
-- Absent in Base Game (`RULESET_STANDARD`), where `DISTRICT_GOVERNMENT` is nil.
local plazaTiers = {
    {"BUILDING_GOV_WIDE", "BUILDING_GOV_TALL", "BUILDING_GOV_CONQUEST"},
    {"BUILDING_QUEENS_BIBLIOTHEQUE", "BUILDING_GOV_FAITH", "BUILDING_GOV_CITYSTATES", "BUILDING_GOV_SPIES"},
    {"BUILDING_GOV_SCIENCE", "BUILDING_GOV_CULTURE", "BUILDING_GOV_MILITARY"},
}
local plazaPlans = {
    moonshot = {{"BUILDING_GOV_WIDE"}, {"BUILDING_GOV_SPIES"}, {"BUILDING_GOV_SCIENCE"}},
    tourist = {{"BUILDING_GOV_WIDE"}, {"BUILDING_QUEENS_BIBLIOTHEQUE", "BUILDING_GOV_SPIES"}, {"BUILDING_GOV_CULTURE"}},
    holy = {{"BUILDING_GOV_TALL"}, {"BUILDING_GOV_FAITH"}, {"BUILDING_GOV_CULTURE"}},
    swing = {{"BUILDING_GOV_WIDE"}, {"BUILDING_GOV_CITYSTATES"}, {"BUILDING_GOV_SCIENCE"}},
    siege = {{"BUILDING_GOV_CONQUEST"}, {"BUILDING_GOV_SPIES"}, {"BUILDING_GOV_MILITARY"}},
    score = {{"BUILDING_GOV_WIDE"}, {"BUILDING_QUEENS_BIBLIOTHEQUE", "BUILDING_GOV_SPIES"}, {"BUILDING_GOV_CULTURE"}},
}
local function governmentPlaza(player, taken, ports, atWar, lane)
    local plaza = GameInfo.Districts and GameInfo.Districts.DISTRICT_GOVERNMENT
    if not plaza then return end
    local plazaCity, plazaComplete, placedCity
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        if queue:GetCurrentProductionTypeHash() == plaza.Hash then
            taken[city:GetID()] = true
            return
        end
        for _, district in city:GetDistricts():Members() do
            if districtBase[district:GetType()] == "DISTRICT_GOVERNMENT" then
                plazaCity = city
                plazaComplete = read(district, "IsComplete", true)
                break
            end
        end
        if not plazaCity and read(queue, "HasBeenPlaced", false, plaza.Hash) then placedCity = city end
    end
    local function canOrder(city, queue, current)
        local id = city:GetID()
        return not taken[id] and not (ports[id] and portBarrier(ports[id], queue))
            and (not current or current == 0 or canWait(current, atWar))
    end
    -- Resume a placed but unfinished Plaza on its existing plot; never place a second one.
    local pending = not plazaComplete and (plazaCity or placedCity) or nil
    if pending then
        local queue = pending:GetBuildQueue()
        local current = queue:GetCurrentProductionTypeHash()
        if canOrder(pending, queue, current) and canMake(queue, plaza) then
            local order = read(queue, "HasBeenPlaced", false, plaza.Hash) and buildOrder(plaza, "DISTRICT")
                or districtOrder(player, pending, plaza)
            if order then
                taken[pending:GetID()] = true
                CityManager.RequestOperation(pending, CityOperationTypes.BUILD, order)
            end
        end
        return
    end
    -- Completed Plaza: build the next lane-appropriate Tier 1, 2, or 3 building.
    if plazaCity then
        local queue, buildings = plazaCity:GetBuildQueue(), plazaCity:GetBuildings()
        local current = queue:GetCurrentProductionTypeHash()
        for _, tier in ipairs(plazaTiers) do
            for _, name in ipairs(tier) do
                local row = GameInfo.Buildings[name]
                if row and current == row.Hash then
                    taken[plazaCity:GetID()] = true
                    return
                end
            end
        end
        if not canOrder(plazaCity, queue, current) then return end
        local plan = plazaPlans[lane] or plazaPlans.moonshot
        local wideEnough = player:GetCities():GetCount() >= 8
        for tierIndex, tier in ipairs(plazaTiers) do
            local built = false
            for _, name in ipairs(tier) do
                local row = GameInfo.Buildings[name]
                if row and read(buildings, "HasBuilding", false, row.Index) then
                    built = true
                    break
                end
            end
            if not built then
                local wants = tierIndex == 1 and wideEnough and lane ~= "siege" and lane ~= "holy"
                    and {"BUILDING_GOV_TALL"} or plan[tierIndex]
                for _, name in ipairs(wants) do
                    local row = GameInfo.Buildings[name]
                    if row and canMake(queue, row) then
                        taken[plazaCity:GetID()] = true
                        CityManager.RequestOperation(plazaCity, CityOperationTypes.BUILD, buildOrder(row, "BUILDING"))
                        return
                    end
                end
                return
            end
        end
        return
    end
    -- No Government Plaza yet: place it in the capital or strongest free production city.
    local palace = GameInfo.Buildings and GameInfo.Buildings.BUILDING_PALACE
    local best, bestOrder, bestScore = nil, nil, -1
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        local current = queue:GetCurrentProductionTypeHash()
        if canOrder(city, queue, current) and canMake(queue, plaza) then
            local score = read(city, "GetYield", 0, GameInfo.Yields.YIELD_PRODUCTION.Index)
            if palace and read(city:GetBuildings(), "HasBuilding", false, palace.Index) then score = score * 1.25 end
            if not best or score > bestScore or (score == bestScore and city:GetID() < best:GetID()) then
                local order = districtOrder(player, city, plaza)
                if order then best, bestOrder, bestScore = city, order, score end
            end
        end
    end
    if best then
        taken[best:GetID()] = true
        CityManager.RequestOperation(best, CityOperationTypes.BUILD, bestOrder)
    end
end

-- First place in one of the World Congress competitions is worth Diplomatic points.
-- A leader short of a few can win the game with one that nobody else enters. From
-- eight points before that, work that can wait gives way to the project that scores,
-- in up to half of the cities.
local contests = {"PROJECT_SEND_AID", "PROJECT_TRAIN_ATHLETES", "PROJECT_TRAIN_ASTRONAUTS", "PROJECT_DECOMMISSION_COAL_POWER_PLANT"}
-- Points still needed for a diplomatic win, by the strongest known rival and by us.
local function votesLeft(player, diplo)
    if not Game.IsVictoryEnabled("VICTORY_DIPLOMATIC") then return math.huge, math.huge end
    local function points(who) return read(read(who, "GetStats"), "GetDiplomaticVictoryPoints", 0) end
    local goal, most = tonumber(GlobalParameters.DIPLOMATIC_VICTORY_POINTS_REQUIRED) or 20, 0
    for _, other in ipairs(PlayerManager.GetAliveMajors()) do
        if other:GetTeam() ~= player:GetTeam() and diplo:HasMet(other:GetID()) then most = math.max(most, points(other)) end
    end
    return goal - most, goal - points(player)
end

-- GetResourceType includes unrevealed Oil. As in the companion's
-- visibleResourceName, check both the database unlock and this seat's
-- visibility. IsResourceVisible alone can be true before Refining.
local function knownResource(plot, player)
    local index = plot:GetResourceType()
    if not index or index < 0 then return false end
    local row = GameInfo.Resources and GameInfo.Resources[index]
    if not row then return false end
    if row.PrereqTech then
        local tech = GameInfo.Technologies[row.PrereqTech]
        if not tech or not player:GetTechs():HasTech(tech.Index) then return false end
    end
    if row.PrereqCivic then
        local civic = GameInfo.Civics[row.PrereqCivic]
        if not civic or not player:GetCulture():HasCivic(civic.Index) then return false end
    end
    local resources = read(player, "GetResources")
    return read(resources, "IsResourceVisible", false, row.Hash) == true
end

-- Open coast next to a tile: with a Harbor there, the Statue of Liberty has a place.
local function besideCoast(plot, player)
    local coast = GameInfo.Terrains.TERRAIN_COAST
    for direction = 0, DirectionTypes.NUM_DIRECTION_TYPES - 1 do
        local side = Map.GetAdjacentPlot(plot:GetX(), plot:GetY(), direction)
        if side and coast and side:GetOwner() == plot:GetOwner() and side:GetTerrainType() == coast.Index
            and side:GetDistrictType() < 0 and side:GetFeatureType() < 0 and not knownResource(side, player) then return true end
    end
    return false
end

-- The Statue of Liberty is worth four of the twenty points, and there is only one.
-- In nine recorded games the player worked on it in six and no rival ever did. Many
-- rivals had the civic for it in time, few had the Harbor it stands beside. So one
-- city builds first the Harbor, then the Statue: the city that is done with it first.
local function claimStatue(player, taken, atWar, finish)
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
        -- For the last four points the planner already found a city that can
        -- build the Statue. A Harbor in another city need not finish first.
        if current == statue.Hash or (not finish and under and districtBase[under.Index] == "DISTRICT_HARBOR") then return end
        if not taken[city:GetID()] and (not current or current == 0 or canWait(current, atWar)) then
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
            elseif not finish then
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

-- The tracker gives the player the time remaining (WorldCrisisTracker.lua:33,65).
-- Both sorts of Aid use the same project. Keep its latest scoring opportunity.
local scoringProjects = {
    EMERGENCY_SEND_AID = "PROJECT_SEND_AID",
    EMERGENCY_SEND_MILITARY_AID = "PROJECT_SEND_AID",
    EMERGENCY_WORLD_GAMES = "PROJECT_TRAIN_ATHLETES",
    EMERGENCY_SPACE_STATION = "PROJECT_TRAIN_ASTRONAUTS",
    EMERGENCY_CLIMATE_ACCORDS = "PROJECT_DECOMMISSION_COAL_POWER_PLANT",
}
local function competitionDeadlines(id)
    local last = {}
    local manager = Game.GetEmergencyManager and Game.GetEmergencyManager()
    if not (manager and GameInfo.EmergencyAlliances) then return last end
    for _, event in ipairs(read(manager, "GetEmergencyInfoTable", {}, id)) do
        local left = tonumber(event.TurnsLeft)
        if event.HasBegun and left and left >= 0 then
            local info = event.EmergencyType and GameInfo.EmergencyAlliances[event.EmergencyType]
            local project = info and scoringProjects[info.EmergencyType]
            if project then
                for _, member in ipairs(event.MemberIDs or {}) do
                    if tonumber(member) == id then last[project] = math.max(last[project] or 0, left) end
                end
            end
        end
    end
    return last
end

-- Only completion scores. Allow one turn of leeway for faster production.
-- Leave invested work and unknown estimates alone. The panel passes the
-- project name to GetTurnsLeft (ProductionPanel.lua:2231).
local function inTime(queue, project, left)
    if not left then return true end
    local turns = read(queue, "GetTurnsLeft", 0, project.ProjectType)
    return type(turns) ~= "number" or turns <= left + 1 or read(queue, "GetProjectProgress", nil, project.Index) ~= 0
end

local function compete(player, taken, atWar)
    local open, room = {}, player:GetCities():GetCount() / 2
    local last
    for _, city in player:GetCities():Members() do
        local id, queue = city:GetID(), city:GetBuildQueue()
        local current = queue:GetCurrentProductionTypeHash()
        local free = not taken[id] and (not current or current == 0 or canWait(current, atWar))
        local option
        for _, name in ipairs(contests) do
            local row = GameInfo.Projects[name]
            if row and current == row.Hash then
                taken[id], room = true, room - 1
                option = nil
                break
            end
            if row and free and not option and canMake(queue, row) then
                last = last or competitionDeadlines(player:GetID())
                if inTime(queue, row, last[name]) then option = row end
            end
        end
        if option then
            open[#open+1] = {city = city, row = option, pace = read(city, "GetYield", 0, GameInfo.Yields.YIELD_PRODUCTION.Index)}
        end
    end
    table.sort(open, function(a, b) return a.pace > b.pace end)
    for _, entry in ipairs(open) do
        if room < 1 then break end
        room, taken[entry.city:GetID()] = room - 1, true
        CityManager.RequestOperation(entry.city, CityOperationTypes.BUILD, buildOrder(entry.row, "PROJECT"))
    end
end

-- Ask about the strongest ranged units first, including unique replacements.
-- The production panel checks both listing and current availability for the
-- standard formation (ProductionPanel.lua:2119-2138).
local rangedUnits
local function rangedChoices()
    if rangedUnits then return rangedUnits end
    rangedUnits = {}
    for row in GameInfo.Units() do
        if row.Domain == "DOMAIN_LAND" and row.PromotionClass == "PROMOTION_CLASS_RANGED" and row.RangedCombat then
            rangedUnits[#rangedUnits+1] = row
        end
    end
    table.sort(rangedUnits, function(a, b)
        if a.RangedCombat ~= b.RangedCombat then return a.RangedCombat > b.RangedCombat end
        return a.Hash < b.Hash
    end)
    return rangedUnits
end

-- Training the first Crossbowman also upgrades the shots of every walled city.
-- Ask the city itself, since the unit that set the mark may have died long ago
-- (UnitPanel.lua:2322-2326). A city whose walls fell reports zero, so check
-- the others. Count stronger units already in production.
local function strengthenStrikes(player, taken)
    local districts = read(player, "GetDistricts")
    if not (districts and districts.Members and DefenseTypes and DefenseTypes.DISTRICT_OUTER) then return end
    local strength = 0
    for _, district in districts:Members() do
        local row = GameInfo.Districts[district:GetType()]
        if row and row.CityCenter and read(district, "GetMaxDamage", 0, DefenseTypes.DISTRICT_OUTER) > 0 then
            local strike = read(district, "GetAttackStrength")
            if type(strike) == "number" and strike > strength then strength = strike end
        end
    end
    if strength == 0 then return end
    local free = {}
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        local current = queue:GetCurrentProductionTypeHash()
        local unit = current and GameInfo.Units[current]
        if unit and unit.Domain ~= "DOMAIN_AIR" and unit.UnitType ~= "UNIT_GIANT_DEATH_ROBOT" then
            strength = math.max(strength, unit.RangedCombat or 0)
        end
        -- Leave walls, soldiers, civilian work and space projects in place.
        local building = current and GameInfo.Buildings[current]
        local project = current and GameInfo.Projects[current]
        if not taken[city:GetID()] and (not current or current == 0 or canWait(current, true)
                and not (project and project.OuterDefenseRepair)
                and (not building or (building.OuterDefenseHitPoints or 0) == 0)) then
            free[#free+1] = city
        end
    end
    if #free == 0 then return end
    -- A whole tier of improvement, within six turns on Online speed.
    local limit = 6 * speedCost() / 50
    local best, choice, turns
    for _, row in ipairs(rangedChoices()) do
        if row.RangedCombat < strength + 10 or choice and row.RangedCombat < choice.RangedCombat then break end
        local ask = {Hash = {UnitType = row.Hash, MilitaryFormationType = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION}}
        for _, city in ipairs(free) do
            local queue = city:GetBuildQueue()
            if canMake(queue, ask) then
                local time = read(queue, "GetTurnsLeft", 0, row.Hash)
                if time > 0 and time <= limit and (not best or time < turns or time == turns and city:GetID() < best:GetID()) then
                    best, choice, turns = city, row, time
                end
            end
        end
    end
    if best then
        taken[best:GetID()] = true
        CityManager.RequestOperation(best, CityOperationTypes.BUILD, buildOrder(choice, "UNIT"))
    end
end

-- One city builds the Spaceport and nearly every launch, and most rivals end up in that
-- race whatever they opened with. From Apprenticeship until Rocketry the city that is to do
-- it gets its Industrial Zone, Workshop, Factory and power plant before work that can wait,
-- and the others train the Builders. It is the one with the most Production, an Industrial
-- Zone counting a quarter more, and stays the one unless another makes half as much again.
local launchSites = {}
local sitePlan = {"BUILDING_WORKSHOP", "BUILDING_FACTORY", "BUILDING_COAL_POWER_PLANT",
    "BUILDING_FOSSIL_FUEL_POWER_PLANT", "BUILDING_POWER_PLANT", "DISTRICT_INDUSTRIAL_ZONE"}
local function launchSite(player)
    local id, techs = player:GetID(), player:GetTechs()
    local function knows(name)
        local info = GameInfo.Technologies[name]
        return info ~= nil and techs:HasTech(info.Index)
    end
    if not Game.IsVictoryEnabled("VICTORY_TECHNOLOGY") or not knows("TECH_APPRENTICESHIP") or knows("TECH_ROCKETRY") then return end
    local best, most, kept = nil, 0, 0
    for _, city in player:GetCities():Members() do
        local pace = read(city, "GetYield", 0, GameInfo.Yields.YIELD_PRODUCTION.Index)
        for _, district in city:GetDistricts():Members() do
            if districtBase[district:GetType()] == "DISTRICT_INDUSTRIAL_ZONE" then pace = pace * 1.25 break end
        end
        if city:GetID() == launchSites[id] then kept = pace end
        if not best or pace > most or pace == most and city:GetID() < best then best, most = city:GetID(), pace end
    end
    if kept == 0 or most > 1.5 * kept then launchSites[id] = best end
    return launchSites[id]
end

local function directCities(id, lane, job, support)
    local player = Players[id]
    if not eligible(player, id) or not (CityManager and CityManager.RequestOperation) then return end
    cityTypes()
    local taken, ports = {}, {}
    if job == "PORT" or job == "LAUNCH" or job == "RESEARCH" then spaceProgram(player, taken, ports) end
    local guard = support == "GUARD"
    if guard and job ~= "LASER" then strengthenStrikes(player, taken) end
    local diplo, atWar = player:GetDiplomacy(), false
    for _, other in ipairs(PlayerManager.GetAliveMajors()) do
        local rival = other:GetID()
        if rival ~= id and read(diplo, "IsAtWarWith", false, rival) then atWar = true break end
    end
    local settled = pastOpening(player)
    local site = settled and not guard and launchSite(player) or nil
    if settled and not guard and job ~= "LASER" then
        local short, own = votesLeft(player, diplo)
        local finish = job == "STATUE" and own <= 4
        if finish or (job == "CONGRESS" and own <= 12) or (short < own and short <= 12) then
            claimStatue(player, taken, atWar, finish)
        end
        if short <= 8 then compete(player, taken, atWar) end
        firstTemple(player, taken, atWar)
        governmentPlaza(player, taken, ports, atWar, lane)
    end
    if not guard and job ~= "LASER" then
        -- ProdMaxxer asks for one profitable Builder before its Settler,
        -- including before four cities. Both precede ordinary schools.
        if lane == "foundry" then sendBuilders(player, taken, atWar, nil, 40 * speedCost() / 100) end
        if support == "EXPAND" then expand(player, taken) end
        if settled and lane ~= "foundry" then sendBuilders(player, taken, atWar, site) end
    end
    local campus, zone = GameInfo.Projects.PROJECT_ENHANCE_DISTRICT_CAMPUS, GameInfo.Projects.PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE
    local projects = lane == "moonshot" and job ~= "LASER" and not guard and campus and zone
    local science, engineer, safe
    -- Civ VI applies these orders after the callback. Ask for a single
    -- Diplomatic Quarter even if several cities offer it on the same turn.
    local quarter = GameInfo.Districts.DISTRICT_DIPLOMATIC_QUARTER
    local quarterOrdered = false
    local specialty = lane == "siege" and job == "AIR" and airPlan or cityPlans[lane]
    if job == "INDUSTRY" and lane == "moonshot" then specialty = cityPlans.foundry end
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        local current = queue:GetCurrentProductionTypeHash()
        local idle = not current or current == 0
        local order
        if job == "LASER" then
            for _, name in ipairs(laserStations) do
                local row = GameInfo.Projects[name]
                if row and (current == row.Hash or canMake(queue, row)) then
                    if name == "PROJECT_TERRESTRIAL_LASER" and powerLasers(city, queue, current, zone)
                        and (current ~= row.Hash or canMake(queue, row)) then row = zone end
                    taken[city:GetID()] = true
                    if current ~= row.Hash then order = buildOrder(row, "PROJECT") end
                    break
                end
            end
        end
        local here = city:GetID() == site
        local unit = here and current and GameInfo.Units[current]
        local others = unit and (unit.UnitType == "UNIT_BUILDER" or unit.UnitType == "UNIT_MILITARY_ENGINEER")
        -- A conqueror keeps its military queue even at peace. Otherwise
        -- the very next turn could replace its new Encampment with a school.
        if not order and not guard and not taken[city:GetID()] and (idle or others or canWait(current, atWar, lane == "siege")) then
            local port = ports[city:GetID()]
            order = port and portBarrier(port, queue)
            if not order and idle and specialty then
                -- A Prophet bid or an industrial opening starts from the second city.
                local ready = settled or (job == "FOUND" or lane == "foundry") and player:GetCities():GetCount() >= 2
                order = nextOrder(player, city, queue, specialty, ready, true, quarterOrdered and quarter)
                if order and quarter and order[CityOperationTypes.PARAM_DISTRICT_TYPE] == quarter.Hash then
                    quarterOrdered = true
                end
            end
            order = order or nextOrder(player, city, queue, idle and otherPlan or schools, settled, idle)
                or here and nextOrder(player, city, queue, sitePlan, settled, idle)
        end
        if not order and projects and not taken[city:GetID()] and current ~= campus.Hash and current ~= zone.Hash
            and (idle or canWait(current, atWar)) then
            -- Only a city free to run a project needs the Great Person list.
            -- Share it for this pass, never across another rival's turn.
            if science == nil then
                science, engineer = peopleForSpace(job == "PORT" or job == "LAUNCH" or job == "RESEARCH")
            end
            -- Only count soldiers if a project might displace a unit.
            local unit = not idle and GameInfo.Units[current]
            if unit and (science or engineer) and safe == nil then
                safe = soldiers(player) >= player:GetCities():GetCount()
            end
            if not unit or safe then
                if science and canMake(queue, campus) then order = buildOrder(campus, "PROJECT")
                elseif engineer and canMake(queue, zone) then order = buildOrder(zone, "PROJECT") end
            end
        end
        if order then CityManager.RequestOperation(city, CityOperationTypes.BUILD, order) end
    end
end
