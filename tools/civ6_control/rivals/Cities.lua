local train, boostsUnderWay, directCities
do
-- What a rival's cities build next. Civ VI's own AI holds an auction between
-- armies, walls, wonders and everything else, and schools often lose it: at turn
-- 100 of our Deity test games a third of its cities had no Campus and half had no
-- University. Give each specialty its own priorities before the common schools.
--
-- An order is the one the production panel gives a player (ProductionPanel.lua:
-- 334-420 and 2119-2135). It is only for something the game says this city can
-- start now, at its full cost, on a tile the game offers. Nothing is given away.
local cityChoices, districtBase
local heroProjects = {}
local function cityTypes()
    if cityChoices then return end
    local choices, base = {}, {}
    local function add(kindBase, row, kind)
        if not row then return end
        choices[kindBase] = choices[kindBase] or {}
        table.insert(choices[kindBase], {row = row, kind = kind})
    end
    for row in GameInfo.Buildings() do add(row.BuildingType, row, "BUILDING") end
    for row in GameInfo.BuildingReplaces() do
        add(row.ReplacesBuildingType, GameInfo.Buildings[row.CivUniqueBuildingType], "BUILDING")
    end
    for row in GameInfo.Districts() do
        add(row.DistrictType, row, "DISTRICT")
        base[row.Index] = row.DistrictType
    end
    for row in GameInfo.DistrictReplaces() do
        local own = GameInfo.Districts[row.CivUniqueDistrictType]
        if own then
            add(row.ReplacesDistrictType, own, "DISTRICT")
            base[own.Index] = row.ReplacesDistrictType
        end
    end
    -- Filled only with Heroes & Legends. It names the Heroes of other mods as well.
    if GameInfo.HeroClasses then
        for row in GameInfo.HeroClasses() do heroProjects[row.CreationProjectType] = true end
    end
    cityChoices, districtBase = choices, base
end

-- A project that somebody else can win first: a launch, or a Hero, who goes to the first civilization to devote
-- a Monument to him (Babylon_Heroes_Civilopedia_Text_MODE.xml:43). A city does that once.
local function isRace(project) return project.SpaceRace or heroProjects[project.ProjectType] or false end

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
-- Those are for a specialist the player picked. Among mixed strategies the schools come first with every rival: a win waits
-- for Science whatever the plan began with.
local mixedPlans = {
    tourist = {"BUILDING_AMPHITHEATER", "BUILDING_MUSEUM_ART", "BUILDING_MUSEUM_ARTIFACT", "DISTRICT_THEATER",
        "BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "DISTRICT_CAMPUS", "BUILDING_BROADCAST_CENTER", "BUILDING_RESEARCH_LAB",
        "BUILDING_WORKSHOP"},
    holy = {"BUILDING_SHRINE", "BUILDING_TEMPLE", "BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "DISTRICT_CAMPUS",
        "BUILDING_RESEARCH_LAB", "BUILDING_WORKSHOP"},
}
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

-- Civ VI's AI looks at a city again the turn after one of our orders and often gives it other work. A Campus then took nine turns
-- more than its own work in our test games. So what a city was told is told again every turn until it is done. Of the projects
-- only the space race and a Hero are: the others fill a gap, and what the AI finds to build in the meantime is as good.
local toldTo = {}
local function tell(city, order)
    local again = {}
    for key, value in pairs(order) do if key ~= CityOperationTypes.PARAM_X and key ~= CityOperationTypes.PARAM_Y then again[key] = value end end
    local item = order[CityOperationTypes.PARAM_DISTRICT_TYPE] or order[CityOperationTypes.PARAM_BUILDING_TYPE] or order[CityOperationTypes.PARAM_UNIT_TYPE]
    local project = order[CityOperationTypes.PARAM_PROJECT_TYPE]
    if project and isRace(GameInfo.Projects[project]) then item = project end
    toldTo[city:GetOwner() .. "/" .. city:GetID()] = {turn = Game.GetCurrentGameTurn(), item = item, order = again}
    CityManager.RequestOperation(city, CityOperationTypes.BUILD, order)
end
local function holdOn(city, current)
    local key, now = city:GetOwner() .. "/" .. city:GetID(), Game.GetCurrentGameTurn()
    local last = toldTo[key]
    if not last or last.turn == now then return end
    if now < last.turn then
        toldTo[key] = nil
        return
    end
    if last.item and last.item == current then CityManager.RequestOperation(city, CityOperationTypes.BUILD, last.order)
    else toldTo[key] = nil end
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

-- `idle`: the city has no work. `only`: nothing but a district to place. `skip`: a district not to be ordered.
local function nextOrder(player, city, queue, plan, settled, idle, only, skip)
    local has, begun = {}, {}
    for _, district in city:GetDistricts():Members() do
        local name = districtBase[district:GetType()]
        has[name], begun[name] = district, not read(district, "IsComplete", true)
    end
    for _, name in ipairs(plan) do
        for _, choice in ipairs(cityChoices[name] or {}) do
            if choice.kind == "BUILDING" then
                if not only and canMake(queue, choice.row) then return buildOrder(choice.row, "BUILDING") end
            -- One that was put aside half done comes first and stays where it is. Civ VI's AI often went to other work the turn after
            -- it was placed: a Campus took nine turns more than its own work in our test games, and one in eight was never finished.
            elseif choice.row == skip then -- another city was told to build the only one this turn
            elseif begun[name] then
                if not only and has[name]:GetType() == choice.row.Index and read(queue, "HasBeenPlaced", false, choice.row.Hash)
                    and canMake(queue, choice.row) and canResume(queue, choice.row) then return buildOrder(choice.row, "DISTRICT") end
            -- One that was pillaged is repaired by a city that has no work.
            elseif has[name] then
                if idle and not only and has[name]:GetType() == choice.row.Index and read(city:GetDistricts(), "IsPillaged", false, choice.row.Index)
                    and read(queue, "HasBeenPlaced", false, choice.row.Hash) and canResume(queue, choice.row) then
                    return buildOrder(choice.row, "DISTRICT")
                end
            elseif settled and read(queue, "HasBeenPlaced", false, choice.row.Hash) then
                if idle and not only and canMake(queue, choice.row) and canResume(queue, choice.row) then return buildOrder(choice.row, "DISTRICT") end
            elseif settled and canMake(queue, choice.row) then
                local order = districtOrder(player, city, choice.row, neighborYield[name])
                if order then return order end
            end
        end
    end
end

-- A district keeps the price of the turn it is placed on (406 of 428 that were put aside in our test games did), and that price grows
-- by one to four percent a turn. So a city with people for another district lays out the site at once, and goes on with its work in
-- the same turn. A tile that somebody works has to wait: it is worth more than the price.
local function sameWork(city, hash)
    if not hash or hash == 0 then return nil end
    -- A Corps or an Army bears the number of its unit: a city that trains one is left to it.
    if GameInfo.Units[hash] and read(city:GetBuildQueue(), "GetCurrentProductionTypeModifier", 0) ~= 0 then return nil end
    for kind, rows in pairs({UNIT = GameInfo.Units, BUILDING = GameInfo.Buildings, DISTRICT = GameInfo.Districts, PROJECT = GameInfo.Projects}) do
        if rows[hash] then
            -- Two cities can work on a project that is done only once. When the first is through, the second could not take it up again.
            if kind == "PROJECT" and not canMake(city:GetBuildQueue(), rows[hash]) then return nil end
            return buildOrder(rows[hash], kind)
        end
    end
end
local function placeNext(city, current, order, plan)
    local key = city:GetOwner() .. "/" .. city:GetID()
    local last = toldTo[key]
    local back = order or last and last.turn == Game.GetCurrentGameTurn() and last.order or sameWork(city, current)
    -- A district it is told to build this turn comes first.
    if not back or back[CityOperationTypes.PARAM_DISTRICT_TYPE] and (order or last and back == last.order) then return end
    local site = plan(true)
    local x = site and site[CityOperationTypes.PARAM_X]
    local plot = x and Map.GetPlot(x, site[CityOperationTypes.PARAM_Y])
    if not plot or plot:GetWorkerCount() > 0 then return end
    CityManager.RequestOperation(city, CityOperationTypes.BUILD, site)
    if back ~= order then tell(city, back) end
    return site
end

-- Work that can wait for a school: walls, wonders, Encampments, city projects and,
-- in peace, soldiers. The game keeps what a city has already put into it. The Statue
-- of Liberty never waits: its four points can win the game. Nor does a launch or a Hero.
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
    if row then return not isRace(row) end
    row = GameInfo.Units[hash]
    return row ~= nil and not atWar and not keepArmy and (row.Combat or 0) > 0
end

-- In a major war an unfinished first wall can be the difference between
-- holding the city and losing both the wall and the school. Leave it on
-- the queue if it has started and the banner says three turns or less.
-- The banner includes bonuses to wall production that GetYield misses.
local function finishWalls(city, queue, current, atWar)
    if not atWar or not current or current == 0 then return false end
    local walls = GameInfo.Buildings.BUILDING_WALLS
    if not walls or current ~= walls.Hash then return false end
    local made = read(queue, "GetBuildingProgress", 0, walls.Index)
    local cost = read(queue, "GetBuildingCost", 0, walls.Index)
    if made <= 0 or cost <= made then return false end
    local left = read(queue, "GetTurnsLeft", nil, walls.BuildingType)
    if left ~= nil then return left > 0 and left <= 3 end
    local production = GameInfo.Yields and GameInfo.Yields.YIELD_PRODUCTION
    local pace = production and read(city, "GetYield", 0, production.Index)
    return pace and cost - made <= 3 * pace
end

local spaceProgram
do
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
function spaceProgram(player, taken, ports)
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
                    tell(back.city, buildOrder(port, "DISTRICT"))
                end
            end
            taken[best.city:GetID()] = true
            if best.now ~= project.Hash then
                tell(best.city, buildOrder(project, "PROJECT"))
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
            tell(site.city, order)
            return
        end
    end
end
end

-- Builders for land that citizens work and nobody has improved. At turn 90 of our
-- Deity test games a rival had 67 citizens and 31 improved tiles: half its people
-- worked bare land, while a Builder costs less than a Library and serves three tiles.
-- As many Builders as there is such land for, counting the work of those it has and
-- those under way, in the cities with the most of it, but not in the launch city.
-- With a limit only one, whose cost comes back within that many turns, from the idle
-- city that has it soonest. The production panel's cost and progress are by index,
-- turns by hash (ProductionPanel.lua:2126-2138).
local function trainFirst(player, taken, unit, gain, limit)
    local ask = {Hash = {UnitType = unit.Hash, MilitaryFormationType = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION}}
    local best, soonest
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        local current = queue:GetCurrentProductionTypeHash()
        if not taken[city:GetID()] and (not current or current == 0) and canMake(queue, ask) then
            local cost = read(queue, "GetUnitCost", 0, unit.Index)
            local left = math.max(0, cost - read(queue, "GetUnitProgress", 0, unit.Index))
            local turns = read(queue, "GetTurnsLeft", 0, unit.Hash)
            if turns <= 0 then
                local pace = read(city, "GetYield", 0, GameInfo.Yields.YIELD_PRODUCTION.Index)
                turns = pace > 0 and math.ceil(left / pace) or math.huge
            end
            if cost > 0 and turns < math.huge and turns + left / gain <= limit
                    and (not best or turns < soonest or turns == soonest and city:GetID() < best:GetID()) then
                best, soonest = city, turns
            end
        end
    end
    if best then
        taken[best:GetID()] = true
        tell(best, buildOrder(unit, "UNIT"))
    end
end

local function sendBuilders(player, taken, atWar, site, limit)
    local builder = GameInfo.Units.UNIT_BUILDER
    if not builder then return end
    -- The game wants to know a unit's formation as well when it is asked for one.
    local ask = {Hash = {UnitType = builder.Hash, MilitaryFormationType = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION}}
    local work, farms, rows = 0, 0, {}
    for _, unit in player:GetUnits():Members() do
        -- Work.lua keeps count of the charges it used.
        if unit:GetType() == builder.Index then
            work = work - unit:GetBuildCharges() + (read(unit, "GetProperty", nil, "CivvisRivalsWork1") or 0)
        end
    end
    for _, city in player:GetCities():Members() do
        local queue, bare = city:GetBuildQueue(), 0
        for _, index in pairs(Map.GetCityPlots():GetPurchasedPlots(city) or {}) do
            local plot = Map.GetPlotByIndex(index)
            if plot and siteWorth(player, plot) > 1 then
                bare = bare + 1
                if limit and siteWorth(player, plot) == 2 and not improvable(player, plot, "IMPROVEMENT_MINE")
                    and not improvable(player, plot, "IMPROVEMENT_LUMBER_MILL") then farms = farms + 1 end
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
            tell(row.city, buildOrder(builder, "UNIT"))
        end
    end
end

-- Leave room for Settlers until the fourth city or the equivalent of turn
-- 45 on Online speed. Count turns since this game's start, as the report does.
local function speedCost()
    local speed = GameInfo.GameSpeeds and GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()]
    local cost = speed and tonumber(speed.CostMultiplier)
    return cost and cost > 0 and cost or 100
end

local function pastOpening(player)
    if player:GetCities():GetCount() >= 4 then return true end
    local turn = Game.GetCurrentGameTurn() - GameConfiguration.GetStartTurn() + 1
    return turn * 50 >= 45 * speedCost()
end

-- Scouts fight too, but hold nothing: they do not count.
local function guardsOf(player)
    local count = 0
    for _, unit in player:GetUnits():Members() do
        local row = GameInfo.Units[unit:GetType()]
        if row and (row.Combat or 0) > 0 and row.PromotionClass ~= "PROMOTION_CLASS_RECON" then count = count + 1 end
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
-- Ask at most one city per turn. Check the queues again against the plan's
-- limit. The city that is done first trains it, in place of work that can
-- wait. A soldier under way only waits when every city has one, and a rival without
-- any gets that first: a Settler does not travel alone.
local trainees = {EXPAND = "UNIT_SETTLER", TRADE = "UNIT_TRADER"}
function train(player, taken, atWar, support, settlerLimit)
    local unit = trainees[support] and GameInfo.Units[trainees[support]]
    if not unit then return end
    local guards = guardsOf(player)
    if guards == 0 then return end
    local room = support == "EXPAND" and settlerLimit or 1
    local ask = {Hash = {UnitType = unit.Hash, MilitaryFormationType = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION}}
    -- 12 turns on Online speed, where everything costs half. A city that needs longer
    -- does more for its rival by growing.
    local best, least = nil, 12 * speedCost() / 50
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        local now = queue:GetCurrentProductionTypeHash()
        if now == unit.Hash then
            room = room - 1
            if room <= 0 then return end
        end
        local free = not now or now == 0 or canWait(now, atWar)
            and (not GameInfo.Units[now] or guards >= player:GetCities():GetCount())
        if free and not taken[city:GetID()] and city:GetPopulation() > (unit.PopulationCost or 0) then
            local turns = (read(queue, "GetUnitCost", math.huge, unit.Index) - read(queue, "GetUnitProgress", 0, unit.Index))
                / math.max(1, read(city, "GetYield", 1, GameInfo.Yields.YIELD_PRODUCTION.Index))
            if (turns < least or not best and turns == least) and canMake(queue, ask) then best, least = city, turns end
        end
    end
    if best then
        taken[best:GetID()] = true
        tell(best, buildOrder(unit, "UNIT"))
    end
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
            local atomic = GameInfo.Eras and GameInfo.Eras.ERA_ATOMIC
            local era = person.EraType and GameInfo.Eras and GameInfo.Eras[person.EraType]
            if not scientist and person.GreatPersonClassType == "GREAT_PERSON_CLASS_SCIENTIST"
                and atomic and era and era.ChronologyIndex >= atomic.ChronologyIndex then scientist = true end
            if spaceEngineers[person.GreatPersonIndividualType] then engineer = true end
            if scientist and engineer then break end
        end
    end
    return scientist, engineer
end

local function soldiers(player)
    local count = 0
    for _, unit in player:GetUnits():Members() do
        local row = GameInfo.Units[unit:GetType()]
        if row and (row.Combat or 0) > 0 then count = count + 1 end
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
        tell(best, order)
    end
end

local governmentPlaza
do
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
function governmentPlaza(player, taken, ports, atWar, lane)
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
                tell(pending, order)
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
                        tell(plazaCity, buildOrder(row, "BUILDING"))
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
        tell(best, bestOrder)
    end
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

local claimStatue
do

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
function claimStatue(player, taken, atWar, finish)
    local statue = GameInfo.Buildings.BUILDING_STATUE_LIBERTY
    if not statue then return end
    if statue.PrereqCivic then
        local civic = GameInfo.Civics and GameInfo.Civics[statue.PrereqCivic]
        if not civic or not player:GetCulture():HasCivic(civic.Index) then return end
    end
    if statue.PrereqTech then
        local tech = GameInfo.Technologies and GameInfo.Technologies[statue.PrereqTech]
        if not tech or not player:GetTechs():HasTech(tech.Index) then return end
    end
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
                    local index
                    for _, candidate in pairs(offer and offer[CityOperationResults.PLOTS] or {}) do
                        if not index or candidate < index then index = candidate end
                    end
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
        tell(best, order)
    end
end
end

local compete
do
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

function compete(player, taken, atWar)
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
        tell(entry.city, buildOrder(entry.row, "PROJECT"))
    end
end
end

local strengthenStrikes
do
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
function strengthenStrikes(player, taken)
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

local regionalIndustry
do
-- A Factory serves every city whose center lies within six tiles of its Industrial Zone: three Production each, and three
-- more with power, before what a rival's difficulty adds. The plant beside it brings that power, and with it every
-- Research Lab in reach makes eight Science instead of three. Half of the rivals in our Deity test games had no Factory
-- at turn 100, and four of ten cities were out of reach of one at turn 120. So the city whose zone reaches most of
-- the others builds the zone, the Workshop, the Factory and the plant before all work that can wait, and after it the
-- one that reaches most of the rest.
local industryPlan = {"BUILDING_FACTORY", "BUILDING_WORKSHOP", "DISTRICT_INDUSTRIAL_ZONE"}
local powerPlants = {
    {"BUILDING_COAL_POWER_PLANT", "RESOURCE_COAL"},
    {"BUILDING_FOSSIL_FUEL_POWER_PLANT", "RESOURCE_OIL"},
    {"BUILDING_POWER_PLANT", "RESOURCE_URANIUM"},
}
function regionalIndustry(player, taken, atWar)
    local techs, first = player:GetTechs(), GameInfo.Technologies.TECH_APPRENTICESHIP
    local factory = GameInfo.Buildings.BUILDING_FACTORY
    if not factory or not first or not techs:HasTech(first.Index) then return end
    local range, rows, production = factory.RegionalRange or 0, {}, GameInfo.Yields.YIELD_PRODUCTION.Index
    -- Only the plants of Gathering Storm burn something. The one of the older rules runs by itself.
    local burns = GameInfo.Buildings.BUILDING_COAL_POWER_PLANT ~= nil
    local function makes(hash, name)
        for _, choice in ipairs(cityChoices[name] or {}) do if hash == choice.row.Hash then return true end end
        return false
    end
    local function stands(buildings, name)
        for _, choice in ipairs(cityChoices[name] or {}) do if buildings:HasBuilding(choice.row.Index) then return true end end
        return false
    end
    for _, city in player:GetCities():Members() do
        local queue, buildings = city:GetBuildQueue(), city:GetBuildings()
        local row = {city = city, queue = queue, now = queue:GetCurrentProductionTypeHash(), x = city:GetX(), y = city:GetY(),
            pace = math.max(1, read(city, "GetYield", 1, production))}
        for _, district in city:GetDistricts():Members() do
            if districtBase[district:GetType()] == "DISTRICT_INDUSTRIAL_ZONE" then row.zone, row.x, row.y = true, district:GetX(), district:GetY() end
        end
        row.shop, row.factory = stands(buildings, "BUILDING_WORKSHOP"), stands(buildings, "BUILDING_FACTORY")
        for _, name in ipairs(industryPlan) do row.busy = row.busy or makes(row.now, name) end
        rows[#rows+1] = row
    end
    local function reached(row, mark)
        local count = 0
        for _, other in ipairs(rows) do
            if not other.served and Map.GetPlotDistance(row.x, row.y, other.city:GetX(), other.city:GetY()) <= range then
                count = count + 1
                if mark then other.served = true end
            end
        end
        return count
    end
    local function free(row)
        return not taken[row.city:GetID()] and (not row.now or row.now == 0 or canWait(row.now, atWar))
    end
    for _, row in ipairs(rows) do
        if row.factory then
            reached(row, true)
            -- The plant, where the fuel for it is at hand.
            local makingPlant = false
            for _, entry in ipairs(powerPlants) do
                local plant = GameInfo.Buildings[entry[1]]
                if plant and row.now == plant.Hash then
                    makingPlant = true
                    break
                end
            end
            if makingPlant then
                taken[row.city:GetID()] = true
            elseif free(row) then
                for _, entry in ipairs(powerPlants) do
                    local plant, resource = GameInfo.Buildings[entry[1]], GameInfo.Resources[entry[2]]
                    if plant and canMake(row.queue, plant)
                        and (not burns or resource and read(player:GetResources(), "GetResourceAmount", 0, resource.Index) > 0) then
                        taken[row.city:GetID()] = true
                        tell(row.city, buildOrder(plant, "BUILDING"))
                        break
                    end
                end
            end
        end
    end
    -- 40 turns on Online speed: what the cities in reach make by then decides, less what the wait costs.
    local horizon = 80 * speedCost() / 100
    for _ = 1, 2 do
        local best, most = nil, 0
        for _, row in ipairs(rows) do
            if not row.factory and not row.tried then
                local count, work = reached(row), 0
                for _, name in ipairs(industryPlan) do
                    local kind, choice = name:sub(1, 8) == "DISTRICT" and "District" or "Building", (cityChoices[name] or {})[1]
                    local done = name == "BUILDING_WORKSHOP" and row.shop or kind == "District" and row.zone
                    if choice and not done then
                        work = work + math.max(0, read(row.queue, "Get" .. kind .. "Cost", 0, choice.row.Index) - read(row.queue, "Get" .. kind .. "Progress", 0, choice.row.Index))
                    end
                end
                local worth = count * (horizon - work / row.pace) * (row.busy and 1.25 or 1)
                if count >= 3 and (worth > most or worth == most and best and row.city:GetID() < best.city:GetID()) then best, most = row, worth end
            end
        end
        if not best then return end
        best.tried = true
        reached(best, true)
        if best.busy then taken[best.city:GetID()] = true
        elseif free(best) then
            local order = nextOrder(player, best.city, best.queue, industryPlan, true, false)
            if order then
                taken[best.city:GetID()] = true
                tell(best.city, order)
            end
        end
    end
end
end

local claimWonder
do
-- Whether a city works for one of the World Congress competitions, on the Statue of Liberty, on a Hero, or on a launch or its Spaceport.
local function goesOn(hash)
    if not hash or hash == 0 then return false end
    local building, district, project = GameInfo.Buildings[hash], GameInfo.Districts[hash], GameInfo.Projects[hash]
    if building then return building.BuildingType == "BUILDING_STATUE_LIBERTY" end
    if district then return district.DistrictType == "DISTRICT_SPACEPORT" end
    for _, name in ipairs(contests) do if project and project.ProjectType == name then return true end end
    return project ~= nil and isRace(project)
end

-- Two wonders are worth most to the rival that leads in Science. The Great Library gives its owner a boost whenever another
-- player recruits a Great Scientist: about thirteen times from turn 50 on in CIVVIS's Deity test games (Online speed), for 200
-- Production. Oxford University gives two technologies and a fifth more Science in its city. Left to Civ VI's AI it was
-- chance which of five rivals had the Library, and in seven games of ten the one that led in Science went without Oxford,
-- while two or three put Production into it. So the rival that makes the most Science of all it has met, as the leader
-- ribbon shows them, builds both as soon as it knows how, in the city that is done first. The others leave them to the AI.
local scienceWonders = {"BUILDING_GREAT_LIBRARY", "BUILDING_OXFORD_UNIVERSITY"}
function claimWonder(player, taken, atWar)
    local diplo, techs, culture = player:GetDiplomacy(), player:GetTechs(), player:GetCulture()
    local mine = techs:GetScienceYield()
    for _, other in ipairs(PlayerManager.GetAliveMajors()) do
        if other:GetID() ~= player:GetID() and diplo:HasMet(other:GetID()) and other:GetTechs():GetScienceYield() > mine then return end
    end
    for _, name in ipairs(scienceWonders) do
        local wonder = GameInfo.Buildings[name]
        local tech, civic = wonder and GameInfo.Technologies[wonder.PrereqTech or ""], wonder and GameInfo.Civics[wonder.PrereqCivic or ""]
        if tech and techs:HasTech(tech.Index) or civic and culture:HasCivic(civic.Index) then
            local best, queueOf, soonest, begun
            for _, city in player:GetCities():Members() do
                local queue, id = city:GetBuildQueue(), city:GetID()
                local now = queue:GetCurrentProductionTypeHash()
                if now == wonder.Hash then begun, taken[id] = true, true end
                -- What is nearly done comes first, and so does a Settler.
                local wait = now and now ~= 0 and not canWait(now, atWar) and read(queue, "GetTurnsLeft", 0) or 0
                local under = now and now ~= 0 and GameInfo.Units[now]
                local settler = under and under.FoundCity
                if not begun and not taken[id] and not settler and not goesOn(now) and canMake(queue, wonder) then
                    local left = read(queue, "GetBuildingCost", math.huge, wonder.Index) - read(queue, "GetBuildingProgress", 0, wonder.Index)
                    local turns = left / math.max(1, read(city, "GetYield", 1, GameInfo.Yields.YIELD_PRODUCTION.Index)) + (wait <= 3 and wait or 0)
                    if turns <= 18 * speedCost() / 50 and (not soonest or turns < soonest) then best, queueOf, soonest = city, queue, turns end
                end
            end
            if best and not begun then
                taken[best:GetID()] = true
                local now = queueOf:GetCurrentProductionTypeHash()
                if not now or now == 0 or canWait(now, atWar) or read(queueOf, "GetTurnsLeft", 0) > 3 then
                    local order = buildOrder(wonder, "BUILDING")
                    if not read(queueOf, "HasBeenPlaced", false, wonder.Hash) then
                        -- The tile that is least missed.
                        local offer = CityManager.GetOperationTargets(best, CityOperationTypes.BUILD, {[CityOperationTypes.PARAM_BUILDING_TYPE] = wonder.Hash})
                        local site, least
                        for _, index in pairs(offer and offer[CityOperationResults.PLOTS] or {}) do
                            local plot = Map.GetPlotByIndex(index)
                            if plot then
                                local loss = (plot:GetWorkerCount() > 0 and 2 or 0) + (plot:GetImprovementType() >= 0 and 2 or 0) + (knownResource(plot, player) and 3 or 0)
                                if not site or loss < least or loss == least and index < site:GetIndex() then site, least = plot, loss end
                            end
                        end
                        if site then order[CityOperationTypes.PARAM_X], order[CityOperationTypes.PARAM_Y] = site:GetX(), site:GetY()
                        else order, taken[best:GetID()] = nil, nil end
                    end
                    if order then tell(best, order) end
                end
            end
        end
    end
end
end

local boostJobs, boostOrder, earning
do
-- Boosts a city can earn. A boost pays two fifths of a technology. The winners of our 384 Deity test games went without it for a
-- third of all Science on the way to the last launch, while from turn 110 on their cities put two fifths of their Production into
-- Campus projects, which give back 15% of it. Two Drones, three Tanks or a nuclear plant give back 50 to 180%, once. So a city
-- that has nothing better to do makes what the next technologies ask for, the best return first, as a player does.
local boostKinds
local function boostList()
    if boostKinds then return boostKinds end
    local list, units = {}, {}
    for row in GameInfo.Units() do units[row.UnitType] = {{row = row}} end
    for row in GameInfo.UnitReplaces() do
        local bucket, own = units[row.ReplacesUnitType], GameInfo.Units[row.CivUniqueUnitType]
        if bucket and own then table.insert(bucket, {row = own}) end
    end
    for row in GameInfo.Boosts() do
        local tech, class, kind = GameInfo.Technologies[row.TechnologyType or ""], row.BoostClass, nil
        local district = GameInfo.Districts[row.DistrictType or ""]
        if class == "BOOST_TRIGGER_HAVE_X_BUILDINGS" or class == "BOOST_TRIGGER_CONSTRUCT_BUILDING" then
            kind = {what = "BUILDING", choices = cityChoices[row.BuildingType or ""]}
        elseif class == "BOOST_TRIGGER_OWN_X_UNITS_OF_TYPE" then kind = {what = "UNIT", choices = units[row.Unit1Type or ""]}
        elseif class == "BOOST_TRIGGER_HAVE_UNIT_AND_IMPROVEMENT" then
            -- An Ironclad and a Mine on coal: the ship alone is no boost.
            kind = {what = "UNIT", choices = units[row.Unit1Type or ""], built = GameInfo.Improvements[row.ImprovementType or ""], on = GameInfo.Resources[row.ResourceType or ""]}
        elseif class == "BOOST_TRIGGER_HAVE_X_DISTRICTS" and district and (not district.RequiresPopulation or row.DistrictType == "DISTRICT_AERODROME") then
            kind = {what = "DISTRICT", choices = cityChoices[row.DistrictType]}
        end
        if kind and kind.choices and tech then
            kind.index, kind.count = tech.Index, math.max(1, row.NumItems or 1)
            list[#list+1] = kind
        end
    end
    boostKinds = list
    return boostKinds
end

local function boostPrice(queue, kind, row)
    local name = kind.what == "UNIT" and "Unit" or kind.what == "DISTRICT" and "District" or "Building"
    return math.max(1, read(queue, "Get" .. name .. "Cost", 0, row.Index) - read(queue, "Get" .. name .. "Progress", 0, row.Index))
end
local function boostLand(player, kind)
    if not kind.built or not kind.on then return true end
    for _, city in player:GetCities():Members() do
        for _, index in pairs(Map.GetCityPlots():GetPurchasedPlots(city) or {}) do
            local plot = Map.GetPlotByIndex(index)
            if plot and plot:GetImprovementType() == kind.built.Index and knownResource(plot, player) and plot:GetResourceType() == kind.on.Index then return true end
        end
    end
    return false
end
local function boostMade(queue, kind, row)
    if kind.what ~= "UNIT" then return canMake(queue, row) end
    return canMake(queue, {Hash = {UnitType = row.Hash, MilitaryFormationType = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION}})
end

-- What is open now: the boosts whose work is worth it, the best return first, and how long the quickest free city needs for one
-- piece. A city that is at such work goes on with it. `earning` tells the research which technologies had better wait (Research.lua).
earning = {}
function boostJobs(player, taken, lane, atWar)
    local techs, id, jobs, own, start = player:GetTechs(), player:GetID(), {}, {}, {}
    earning[id] = {}
    -- When each technology comes up, by the research's own order: a boost is worth its price only before three fifths of it are done.
    local science, spent = math.max(1, read(techs, "GetScienceYield", 1)), 0
    local ask = ExposedMembers and ExposedMembers.CivvisRivalsComing
    local plan = ask and ask(id) or {}
    if not plan[1] then return jobs end
    for _, index in ipairs(plan) do
        start[index] = spent / science
        spent = spent + math.max(0, read(techs, "GetResearchCost", 0, index) - read(techs, "GetResearchProgress", 0, index))
    end
    for _, unit in player:GetUnits():Members() do own[unit:GetType()] = (own[unit:GetType()] or 0) + 1 end
    for _, kind in ipairs(boostList()) do
        if start[kind.index] and not techs:HasTech(kind.index) and not read(techs, "HasBoostBeenTriggered", true, kind.index) and boostLand(player, kind) then
            local cost, done = read(techs, "GetResearchCost", 0, kind.index), read(techs, "GetResearchProgress", 0, kind.index)
            local limit = math.min(8 * speedCost() / 50, start[kind.index] + math.max(0, 0.6 * cost - done) / science + 1)
            local left, price, room = kind.count, math.huge, 0
            if kind.what == "UNIT" then for _, choice in ipairs(kind.choices) do left = left - (own[choice.row.Index] or 0) end end
            for _, city in player:GetCities():Members() do
                local key, queue = city:GetID(), city:GetBuildQueue()
                local now, stands = queue:GetCurrentProductionTypeHash(), false
                for _, choice in ipairs(kind.choices) do
                    if now == choice.row.Hash then stands, earning[id][kind.index], taken[key] = true, true, true
                    elseif kind.what == "BUILDING" then stands = stands or city:GetBuildings():HasBuilding(choice.row.Index)
                    elseif kind.what == "DISTRICT" then
                        for _, district in city:GetDistricts():Members() do
                            if district:GetType() == choice.row.Index and read(district, "IsComplete", true) then stands = true end
                        end
                    end
                end
                if stands then left = left - 1
                elseif left > 0 and not taken[key] and (not now or now == 0 or canWait(now, atWar)) then
                    local pace, most = math.max(1, read(city, "GetYield", 1, GameInfo.Yields.YIELD_PRODUCTION.Index)), 0
                    for _, choice in ipairs(kind.choices) do
                        if boostMade(queue, kind, choice.row) then
                            local work = boostPrice(queue, kind, choice.row)
                            price, most = math.min(price, work), math.max(most, math.floor(limit / math.ceil(work / pace)))
                        end
                    end
                    room = room + (kind.what == "UNIT" and most or math.min(1, most))
                end
            end
            local gain = math.min(0.4 * cost, cost - done)
            if left > 0 and room >= left and gain >= 0.3 * left * price then
                jobs[#jobs+1] = {kind = kind, left = left, rate = gain / (left * price), limit = limit}
            end
        end
    end
    table.sort(jobs, function(a, b)
        if a.rate ~= b.rate then return a.rate > b.rate end
        return a.kind.index < b.kind.index
    end)
    return jobs
end

function boostOrder(player, city, queue, jobs)
    if not jobs[1] then return nil end
    local pace = math.max(1, read(city, "GetYield", 1, GameInfo.Yields.YIELD_PRODUCTION.Index))
    for _, job in ipairs(jobs) do
        for _, choice in ipairs(job.left > 0 and job.kind.choices or {}) do
            local row = choice.row
            if math.ceil(boostPrice(queue, job.kind, row) / pace) <= job.limit and boostMade(queue, job.kind, row) then
                local order = job.kind.what == "DISTRICT" and not read(queue, "HasBeenPlaced", false, row.Hash) and districtOrder(player, city, row)
                    or buildOrder(row, job.kind.what)
                if job.kind.what ~= "DISTRICT" or order[CityOperationTypes.PARAM_X] or read(queue, "HasBeenPlaced", false, row.Hash) then
                    job.left, earning[player:GetID()][job.kind.index] = job.left - 1, true
                    return order
                end
            end
        end
    end
end
function boostsUnderWay(id) return earning[id] end
end

-- The laser a city works on or can start.
local function laserWork(city, queue, current, zone)
    for _, name in ipairs(laserStations) do
        local row = GameInfo.Projects[name]
        if row and (current == row.Hash or canMake(queue, row)) then
            if name == "PROJECT_TERRESTRIAL_LASER" and powerLasers(city, queue, current, zone)
                and (current ~= row.Hash or canMake(queue, row)) then return zone end
            return row
        end
    end
end

-- Civ VI's AI chooses work for its cities after the orders of `directCities`. When it wanted a soldier from the city that was to
-- launch, it put the launch aside every turn, eleven in a row in one of our test games, while the other Spaceports stood idle. And
-- the orders came too early to see a Spaceport that was finished that turn. In Single Player both are settled when the rival's turn
-- is activated ("post DoTurn processing", CityBannerManager.lua:2668), so there the space race has the last word.
local spaceJob = {}
local function lastWord(id)
    local job, player = spaceJob[id], Players[id]
    spaceJob[id] = nil
    if not job or not eligible(player) then return end
    if job ~= "LASER" then return spaceProgram(player, {}, {}) end
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        local current = queue:GetCurrentProductionTypeHash()
        local row = laserWork(city, queue, current, GameInfo.Projects.PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE)
        if row and current ~= row.Hash then
            local order = buildOrder(row, "PROJECT")
            tell(city, order)
        end
    end
end
if civvisGame and not GameConfiguration.IsAnyMultiplayer() and Events and Events.PlayerTurnActivated then
    pcall(function()
        Events.PlayerTurnActivated.Add(function(id)
            local ok, why = pcall(lastWord, id)
            if not ok then print("CIVVIS AI fix could not repeat the orders of the space race", id, tostring(why)) end
        end)
    end)
end

local citiesTurn
function directCities(id, lane, job, support, picked, settlerLimit)
    local now = Game and Game.GetCurrentGameTurn and Game.GetCurrentGameTurn()
    if now and citiesTurn and now < citiesTurn then
        toldTo, launchSites, spaceJob = {}, {}, {}
        for k in pairs(earning) do earning[k] = nil end
    end
    if now then citiesTurn = now end
    local player = Players[id]
    if not eligible(player, id) or not (CityManager and CityManager.RequestOperation) then return end
    cityTypes()
    spaceJob[id] = (job == "PORT" or job == "LAUNCH" or job == "RESEARCH" or job == "LASER") and job or nil
    local taken, ports = {}, {}
    if job == "PORT" or job == "LAUNCH" or job == "RESEARCH" then spaceProgram(player, taken, ports) end
    local guard = support == "GUARD"
    if guard and job ~= "LASER" then strengthenStrikes(player, taken) end
    local diplo, atWar = player:GetDiplomacy(), false
    for _, other in ipairs(PlayerManager.GetAliveMajors()) do
        local rival = other:GetID()
        if rival ~= id and read(diplo, "IsAtWarWith", false, rival) then atWar = true break end
    end
    -- ProdMaxxer asks for one profitable Builder before its Settler, including before four cities.
    if lane == "foundry" and not guard and job ~= "LASER" then sendBuilders(player, taken, atWar, nil, 40 * speedCost() / 100) end
    train(player, taken, atWar, support, settlerLimit)
    local settled = pastOpening(player)
    local site = settled and not guard and launchSite(player) or nil
    if settled and not guard and job ~= "LASER" then
        claimWonder(player, taken, atWar)
        local short, own = votesLeft(player, diplo)
        local finish = job == "STATUE" and own <= 4
        if finish or (job == "CONGRESS" and own <= 12) or (short < own and short <= 12) then
            claimStatue(player, taken, atWar, finish)
        end
        if short <= 8 then compete(player, taken, atWar) end
        firstTemple(player, taken, atWar)
        governmentPlaza(player, taken, ports, atWar, lane)
        regionalIndustry(player, taken, atWar)
        if lane ~= "foundry" then sendBuilders(player, taken, atWar, site) end
    end
    local campus, zone = GameInfo.Projects.PROJECT_ENHANCE_DISTRICT_CAMPUS, GameInfo.Projects.PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE
    local projects = lane == "moonshot" and job ~= "LASER" and not guard and campus and zone
    local science, engineer, safe
    -- Civ VI applies these orders after the callback. Ask for a single
    -- Diplomatic Quarter even if several cities offer it on the same turn.
    local quarter = GameInfo.Districts.DISTRICT_DIPLOMATIC_QUARTER
    local quarterOrdered = false
    local function sent(order)
        if order and quarter and order[CityOperationTypes.PARAM_DISTRICT_TYPE] == quarter.Hash then quarterOrdered = true end
    end
    local specialty = mixedPlans[lane]
    if picked then
        specialty = lane == "siege" and job == "AIR" and airPlan or job == "INDUSTRY" and lane == "moonshot" and cityPlans.foundry or cityPlans[lane]
    end
    -- Only count soldiers when a boost or a project might displace a
    -- unit. The same coverage rule applies to both throughout this pass.
    local function canSpare(current)
        if not GameInfo.Units[current] then return true end
        if safe == nil then safe = soldiers(player) >= player:GetCities():GetCount() end
        return safe
    end
    -- No city works for a boost on the defensive, and then no technology waits for one.
    earning[id] = nil
    local boosts = not guard and job ~= "LASER" and boostJobs(player, taken, lane, atWar) or {}
    for _, city in player:GetCities():Members() do
        local queue = city:GetBuildQueue()
        local current = queue:GetCurrentProductionTypeHash()
        local idle = not current or current == 0
        local order
        if job == "LASER" then
            local row = laserWork(city, queue, current, zone)
            if row then
                taken[city:GetID()] = true
                if current ~= row.Hash then order = buildOrder(row, "PROJECT") end
            end
        end
        local here = city:GetID() == site
        if not here and not ports[city:GetID()] and finishWalls(city, queue, current, atWar) then
            taken[city:GetID()] = true
        end
        local unit = here and current and GameInfo.Units[current]
        local others = unit and (unit.UnitType == "UNIT_BUILDER" or unit.UnitType == "UNIT_MILITARY_ENGINEER")
        local function plan(only)
            local port, found = ports[city:GetID()], nil
            if port then found = portBarrier(port, queue) end
            if not found and (idle or only) and specialty then
                -- A Prophet bid or an industrial opening starts from the second city.
                local ready = settled or (job == "FOUND" or lane == "foundry") and player:GetCities():GetCount() >= 2
                found = nextOrder(player, city, queue, specialty, ready, idle, only, quarterOrdered and quarter)
            end
            return found or nextOrder(player, city, queue, (idle or only) and otherPlan or schools, settled, idle, only)
                or here and nextOrder(player, city, queue, sitePlan, settled, idle, only)
        end
        -- A conqueror keeps its military queue even at peace. Otherwise
        -- the very next turn could replace its new Encampment with a school.
        if not order and not guard and not taken[city:GetID()] and (idle or others or canWait(current, atWar, picked and lane == "siege")) then order = plan() end
        local wonder = current and GameInfo.Buildings[current]
        if not order and not guard and not taken[city:GetID()] and not (wonder and wonder.IsWonder)
            and (idle or canWait(current, atWar) and canSpare(current)) then order = boostOrder(player, city, queue, boosts) end
        if not order and projects and not taken[city:GetID()] and current ~= campus.Hash and current ~= zone.Hash
            and (idle or canWait(current, atWar) and canSpare(current)) then
            -- Only a city free to run a project needs the Great Person list.
            -- Share it for this pass, never across another rival's turn.
            if science == nil then
                science, engineer = peopleForSpace(job == "PORT" or job == "LAUNCH" or job == "RESEARCH")
            end
            if science and canMake(queue, campus) then order = buildOrder(campus, "PROJECT")
            elseif engineer and canMake(queue, zone) then order = buildOrder(zone, "PROJECT") end
        end
        sent(order)
        if not guard then sent(placeNext(city, current, order, plan)) end
        if order then tell(city, order)
        elseif not guard then holdOn(city, current) end
    end
end
end
