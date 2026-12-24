-- The city orders of the built subscriber Lua, for one rival at a time.
-- Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"),
    "expected the Workshop game fixture before its first match")
file:close()
local report = assert(loadstring(setup .. "\nreturn report"))()
local text = assert(report:match("(local cityChoices, districtBase.-local function directCities%(id, lane, job, support%).-\nend\n)"))
assert(report:find("ExposedMembers.CivvisRivalsCities = directCities", 1, true))

local function constant(value) return function() return value end end
local hashes = 0
local function rows(key, list)
    local out = setmetatable({}, {__call = function() local i = 0 return function() i = i + 1 return list[i] end end})
    for i, row in ipairs(list) do
        hashes = hashes - 7
        row.Index, row.Hash = i, hashes
        out[i], out[row[key]], out[hashes] = row, row, row
    end
    return out
end
local info = {
    Buildings = rows("BuildingType", {
        {BuildingType = "BUILDING_LIBRARY"}, {BuildingType = "BUILDING_UNIVERSITY"}, {BuildingType = "BUILDING_MADRASA"},
        {BuildingType = "BUILDING_RESEARCH_LAB"}, {BuildingType = "BUILDING_WORKSHOP"}, {BuildingType = "BUILDING_FACTORY"},
        {BuildingType = "BUILDING_COAL_POWER_PLANT"}, {BuildingType = "BUILDING_FOSSIL_FUEL_POWER_PLANT"}, {BuildingType = "BUILDING_POWER_PLANT"},
        {BuildingType = "BUILDING_SHRINE"}, {BuildingType = "BUILDING_TEMPLE"}, {BuildingType = "BUILDING_STAVE_CHURCH"},
        {BuildingType = "BUILDING_AMPHITHEATER"}, {BuildingType = "BUILDING_MUSEUM_ART"}, {BuildingType = "BUILDING_MUSEUM_ARTIFACT"},
        {BuildingType = "BUILDING_BROADCAST_CENTER"},
        {BuildingType = "BUILDING_CONSULATE"}, {BuildingType = "BUILDING_CHANCERY"},
        {BuildingType = "BUILDING_BARRACKS", PrereqDistrict = "DISTRICT_ENCAMPMENT"},
        {BuildingType = "BUILDING_STABLE", PrereqDistrict = "DISTRICT_ENCAMPMENT"},
        {BuildingType = "BUILDING_ARMORY", PrereqDistrict = "DISTRICT_ENCAMPMENT"},
        {BuildingType = "BUILDING_MILITARY_ACADEMY", PrereqDistrict = "DISTRICT_ENCAMPMENT"},
        {BuildingType = "BUILDING_HANGAR", PrereqDistrict = "DISTRICT_AERODROME"},
        {BuildingType = "BUILDING_AIRPORT", PrereqDistrict = "DISTRICT_AERODROME"},
        {BuildingType = "BUILDING_WALLS", OuterDefenseHitPoints = 100}, {BuildingType = "BUILDING_ORACLE", IsWonder = true},
        {BuildingType = "BUILDING_STATUE_LIBERTY", IsWonder = true}, {BuildingType = "BUILDING_FLOOD_BARRIER"},
        {BuildingType = "BUILDING_GRANARY", OuterDefenseHitPoints = 0},
        {BuildingType = "BUILDING_PALACE"},
        {BuildingType = "BUILDING_GOV_WIDE", PrereqDistrict = "DISTRICT_GOVERNMENT"},
        {BuildingType = "BUILDING_GOV_TALL", PrereqDistrict = "DISTRICT_GOVERNMENT"},
        {BuildingType = "BUILDING_GOV_CONQUEST", PrereqDistrict = "DISTRICT_GOVERNMENT"},
        {BuildingType = "BUILDING_GOV_FAITH", PrereqDistrict = "DISTRICT_GOVERNMENT"},
        {BuildingType = "BUILDING_GOV_CITYSTATES", PrereqDistrict = "DISTRICT_GOVERNMENT"},
        {BuildingType = "BUILDING_GOV_SPIES", PrereqDistrict = "DISTRICT_GOVERNMENT"},
        {BuildingType = "BUILDING_QUEENS_BIBLIOTHEQUE", PrereqDistrict = "DISTRICT_GOVERNMENT"},
        {BuildingType = "BUILDING_GOV_SCIENCE", PrereqDistrict = "DISTRICT_GOVERNMENT"},
        {BuildingType = "BUILDING_GOV_CULTURE", PrereqDistrict = "DISTRICT_GOVERNMENT"},
        {BuildingType = "BUILDING_GOV_MILITARY", PrereqDistrict = "DISTRICT_GOVERNMENT"}}),
    BuildingReplaces = rows("CivUniqueBuildingType", {{CivUniqueBuildingType = "BUILDING_MADRASA", ReplacesBuildingType = "BUILDING_UNIVERSITY"},
        {CivUniqueBuildingType = "BUILDING_STAVE_CHURCH", ReplacesBuildingType = "BUILDING_TEMPLE"}}),
    Religions = rows("ReligionType", {{ReligionType = "RELIGION_PANTHEON", Pantheon = true}, {ReligionType = "RELIGION_BUDDHISM", Pantheon = false}}),
    Districts = rows("DistrictType", {{DistrictType = "DISTRICT_CAMPUS"}, {DistrictType = "DISTRICT_SEOWON"},
        {DistrictType = "DISTRICT_THEATER"}, {DistrictType = "DISTRICT_HOLY_SITE"}, {DistrictType = "DISTRICT_LAVRA"},
        {DistrictType = "DISTRICT_INDUSTRIAL_ZONE"}, {DistrictType = "DISTRICT_DIPLOMATIC_QUARTER"},
        {DistrictType = "DISTRICT_AERODROME"}, {DistrictType = "DISTRICT_ENCAMPMENT"}, {DistrictType = "DISTRICT_HARBOR"},
        {DistrictType = "DISTRICT_GOVERNMENT", PrereqCivic = "CIVIC_STATE_WORKFORCE", MaxPerPlayer = 1},
        {DistrictType = "DISTRICT_SPACEPORT"}}),
    DistrictReplaces = rows("CivUniqueDistrictType", {
        {CivUniqueDistrictType = "DISTRICT_SEOWON", ReplacesDistrictType = "DISTRICT_CAMPUS"},
        {CivUniqueDistrictType = "DISTRICT_LAVRA", ReplacesDistrictType = "DISTRICT_HOLY_SITE"},
    }),
    Projects = rows("ProjectType", {{ProjectType = "PROJECT_ORBITAL_LASER", SpaceRace = true},
        {ProjectType = "PROJECT_TERRESTRIAL_LASER", SpaceRace = true}, {ProjectType = "PROJECT_ENHANCE_DISTRICT_CAMPUS", SpaceRace = false},
        {ProjectType = "PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE", SpaceRace = false},
        {ProjectType = "PROJECT_ENHANCE_DISTRICT_HOLY_SITE", SpaceRace = false},
        {ProjectType = "PROJECT_ENHANCE_DISTRICT_THEATER", SpaceRace = false},
        {ProjectType = "PROJECT_CARBON_RECAPTURE", SpaceRace = false},
        {ProjectType = "PROJECT_SEND_AID", SpaceRace = false}, {ProjectType = "PROJECT_TRAIN_ATHLETES", SpaceRace = false},
        {ProjectType = "PROJECT_LAUNCH_EARTH_SATELLITE", SpaceRace = true}, {ProjectType = "PROJECT_LAUNCH_MOON_LANDING", SpaceRace = true}}),
    Units = rows("UnitType", {{UnitType = "UNIT_SETTLER", Combat = 0, PopulationCost = 1}, {UnitType = "UNIT_TRADER", Combat = 0}, {UnitType = "UNIT_WARRIOR", Combat = 20},
        {UnitType = "UNIT_BUILDER", Combat = 0, BuildCharges = 3},
        {UnitType = "UNIT_SCOUT", Combat = 10, PromotionClass = "PROMOTION_CLASS_RECON"},
        {UnitType = "UNIT_BATTERING_RAM", Combat = 0, Cost = 65}, {UnitType = "UNIT_SIEGE_TOWER", Combat = 0, Cost = 100}, {UnitType = "UNIT_ANTIAIR_GUN", Combat = 0, AntiAirCombat = 90},
        {UnitType = "UNIT_CATAPULT", Combat = 25, Bombard = 35, PromotionClass = "PROMOTION_CLASS_SIEGE"},
        {UnitType = "UNIT_BOMBARD", Combat = 45, Bombard = 55, PromotionClass = "PROMOTION_CLASS_SIEGE"},
        {UnitType = "UNIT_BOMBER", Combat = 85, Bombard = 110, PromotionClass = "PROMOTION_CLASS_AIR_BOMBER"}}),
    Improvements = rows("ImprovementType", {{ImprovementType = "IMPROVEMENT_FARM"}, {ImprovementType = "IMPROVEMENT_MINE", PrereqTech = "TECH_MINING"},
        {ImprovementType = "IMPROVEMENT_LUMBER_MILL", PrereqTech = "TECH_MACHINERY"}}),
    Improvement_ValidTerrains = rows("Row", {{Row = 1, ImprovementType = "IMPROVEMENT_FARM", TerrainType = "TERRAIN_PLAINS"},
        {Row = 2, ImprovementType = "IMPROVEMENT_FARM", TerrainType = "TERRAIN_PLAINS_HILLS", PrereqCivic = "CIVIC_CIVIL_ENGINEERING"},
        {Row = 3, ImprovementType = "IMPROVEMENT_MINE", TerrainType = "TERRAIN_PLAINS_HILLS"}}),
    Improvement_ValidFeatures = rows("Row", {{Row = 1, ImprovementType = "IMPROVEMENT_FARM", FeatureType = "FEATURE_FLOODPLAINS"},
        {Row = 2, ImprovementType = "IMPROVEMENT_LUMBER_MILL", FeatureType = "FEATURE_FOREST"}}),
    Terrains = rows("TerrainType", {{TerrainType = "TERRAIN_PLAINS"}, {TerrainType = "TERRAIN_PLAINS_HILLS"}, {TerrainType = "TERRAIN_DESERT"}}),
    Features = rows("FeatureType", {{FeatureType = "FEATURE_FLOODPLAINS"}, {FeatureType = "FEATURE_FOREST"}}),
    Technologies = rows("TechnologyType", {{TechnologyType = "TECH_MINING"}, {TechnologyType = "TECH_MACHINERY"},
        {TechnologyType = "TECH_APPRENTICESHIP"}, {TechnologyType = "TECH_ROCKETRY"}}),
    Civics = rows("CivicType", {{CivicType = "CIVIC_CIVIL_ENGINEERING"}, {CivicType = "CIVIC_FEUDALISM"}}),
    Eras = {ERA_MODERN = {ChronologyIndex = 6}, ERA_ATOMIC = {ChronologyIndex = 7}, ERA_INFORMATION = {ChronologyIndex = 8}},
    GreatPersonIndividuals = {},
    Yields = {YIELD_SCIENCE = {Index = 11}, YIELD_CULTURE = {Index = 12}, YIELD_PRODUCTION = {Index = 13}, YIELD_FAITH = {Index = 15}},
}
for name, row in pairs({TURING = {"SCIENTIST", "MODERN"}, AMMAL = {"SCIENTIST", "ATOMIC"}, STEPHANIE_KWOLEK = {"SCIENTIST", "INFORMATION"},
    JANE_DREW = {"ENGINEER", "ATOMIC"}, ROBERT_GODDARD = {"ENGINEER", "MODERN"}, SERGEI_KOROLEV = {"ENGINEER", "ATOMIC"},
    WERNHER_VON_BRAUN = {"ENGINEER", "INFORMATION"}}) do
    info.GreatPersonIndividuals[name] = {GreatPersonIndividualType = "GREAT_PERSON_INDIVIDUAL_" .. name,
        GreatPersonClassType = "GREAT_PERSON_CLASS_" .. row[1], EraType = "ERA_" .. row[2]}
end
local function find(name)
    for kind, list in pairs({BUILDING = info.Buildings, DISTRICT = info.Districts, PROJECT = info.Projects, UNIT = info.Units}) do
        if list[name] then return list[name], kind end
    end
    error("unknown " .. name)
end
local OPERATIONS = {BUILD = "build", PARAM_BUILDING_TYPE = "building", PARAM_DISTRICT_TYPE = "district", PARAM_PROJECT_TYPE = "project", PARAM_UNIT_TYPE = "unit",
    PARAM_INSERT_MODE = "mode", VALUE_REPLACE_AT = "replace", PARAM_QUEUE_DESTINATION_LOCATION = "place", PARAM_X = "x", PARAM_Y = "y"}
-- Tiles 1 to 4: what a Campus gains from its neighbors there.
local tiles = {1, 3, 3, 2}

-- Land that citizens work: its terrain, and what else is there.
local function land(spec) return {spec = spec} end
local FIELD, WET, HILL, WOODS, SAND = land({"PLAINS"}), land({"DESERT", "FLOODPLAINS"}), land({"PLAINS_HILLS"}), land({"PLAINS", "FOREST"}), land({"DESERT"})
local plots = {}
local function plot(tile)
    local spec, index = tile.spec, #plots + 101
    local feature = spec[2] and info.Features["FEATURE_" .. spec[2]].Index or -1
    plots[index] = {GetWorkerCount = constant(spec.idle and 0 or 1), GetDistrictType = constant(spec.district and 1 or -1),
        GetImprovementType = constant(spec.improved and 0 or -1), IsWater = constant(spec.water or false),
        GetFeatureType = constant(feature), GetTerrainType = constant(info.Terrains["TERRAIN_" .. spec[1]].Index)}
    plots[#plots+1] = false
    return index
end

-- A city: {now=, can={names it can start}, ever={names it could make one day}, has={districts}, tiles={offered}, land={worked}}.
local function city(id, spec)
    local can, ever, districts = {}, {}, {}
    for _, name in ipairs(spec.can or {}) do can[find(name).Hash], ever[find(name).Hash] = true, true end
    for _, name in ipairs(spec.ever or {}) do ever[find(name).Hash] = true end
    for _, name in ipairs(spec.has or {}) do
        districts[#districts+1] = {GetType = constant(find(name).Index), IsComplete = constant(not spec.open),
            GetX = spec.site and constant(spec.site * 10), GetY = spec.site and constant(spec.site * 10 + 1)}
    end
    local function done(index, list) for name, amount in pairs(spec.done or {}) do if list[name] and list[name].Index == index then return amount end end return 0 end
    local owned = {Members = function() return ipairs(districts) end}
    if spec.pillaged ~= nil then
        function owned:IsPillaged(index)
            assert(index == info.Districts.DISTRICT_SPACEPORT.Index)
            return spec.pillaged
        end
    end
    return {spec = spec, GetID = constant(id), GetDistricts = constant(owned),
        GetBuildings = constant({HasBuilding = function(_, index)
            for _, name in ipairs(spec.built or {}) do if info.Buildings[name].Index == index then return true end end
            return false
        end}),
        GetYield = function(_, index) assert(index == 13) return spec.pace or 10 end,
        GetPopulation = constant(spec.people or 3),
        GetBuildQueue = constant({GetCurrentProductionTypeHash = constant(spec.now and find(spec.now).Hash or 0),
            GetBuildingCost = constant(spec.cost or 300), GetBuildingProgress = function(_, index) return done(index, info.Buildings) end,
            GetProjectCost = constant(100), GetDistrictCost = constant(200), HasBeenPlaced = constant(spec.placed or false),
            GetUnitCost = function(_, index)
                if index == info.Units.UNIT_SETTLER.Index or index == info.Units.UNIT_TRADER.Index then return spec.settler or 80 end
                return spec.price or 60
            end,
            GetUnitProgress = function(_, index) return done(index, info.Units) end,
            GetProjectProgress = function(_, index) return done(index, info.Projects) end,
            GetDistrictProgress = function(_, index) return done(index, info.Districts) end,
            CanProduce = function(_, hash, first, second)
                if type(hash) == "table" then
                    assert(hash.MilitaryFormationType == "one unit", "a unit is asked for with its formation")
                    hash = hash.UnitType
                end
                if first == true then return ever[hash] == true and not spec.repairOnly end
                assert(first == false and second == true, "the panel's second question")
                return can[hash] == true, {reasons = spec.reasons}
            end})}
end

info.Terrains.TERRAIN_COAST = info.Terrains.TERRAIN_COAST or {TerrainType = "TERRAIN_COAST", Index = 77}
info.Yields.YIELD_GOLD = {Index = 14}
info.Buildings.BUILDING_STATUE_LIBERTY.PrereqCivic = "CIVIC_CIVIL_ENGINEERING"
-- The orders by city: a name, and for a district "NAME tile".
local function direct(cities, options)
    options = options or {}
    local list, orders = {}, {}
    for i, spec in ipairs(cities) do list[i] = city(i, spec) end
    local crew = {}
    for i, charges in ipairs(options.crew or {}) do
        crew[i] = {GetType = constant(info.Units.UNIT_BUILDER.Index), GetBuildCharges = constant(charges)}
    end
    for _ = 1, options.army or 1 do crew[#crew+1] = {GetType = constant(info.Units.UNIT_WARRIOR.Index)} end
    for _, name in ipairs(options.guns or {}) do crew[#crew+1] = {GetType = constant(info.Units[name].Index)} end
    for _ = 1, options.scouts or 0 do crew[#crew+1] = {GetType = constant(info.Units.UNIT_SCOUT.Index)} end
    local function major(id, points)
        return {GetID = constant(id), GetTeam = constant(options.team == id and 1 or id),
            GetStats = constant({GetDiplomaticVictoryPoints = constant(points or 0)}),
            GetCities = constant({Members = function() return ipairs(options.liberty == id and {city(1, {built = {"BUILDING_STATUE_LIBERTY"}})} or {}) end})}
    end
    local player = {GetID = constant(1), GetTeam = constant(1), GetCities = constant({GetCount = constant(options.count or #cities), Members = function() return ipairs(list) end}),
        GetUnits = constant({Members = function() return ipairs(crew) end}),
        GetReligion = constant({GetReligionTypeCreated = constant(options.faith and info.Religions[options.faith].Index or -1)}),
        GetTechs = constant({HasTech = function(_, index) return (options.knows or {})[info.Technologies[index].TechnologyType] == true end}),
        GetCulture = constant({HasCivic = function(_, index) return (options.knows or {})[info.Civics[index].CivicType] == true end}),
        GetStats = constant({GetNumProjectsAdvanced = function(_, index) return (options.flown or {})[info.Projects[index].ProjectType] and 1 or 0 end,
            GetDiplomaticVictoryPoints = constant(options.own or 0)}),
        GetDiplomacy = constant({IsAtWarWith = function(_, id) assert(id ~= 1, "never asks about itself") return options.war == id end,
            HasMet = function(_, id) return options.unmet ~= id end})}
    local speeds = options.speed == false and {} or {[-27] = {CostMultiplier = options.speed or 50}}
    local env = setmetatable({GameInfo = setmetatable({GameSpeeds = speeds}, {__index = info}),
        GameConfiguration = {GetStartTurn = constant(options.start or 1), GetGameSpeedType = constant(-27)},
        Players = {[1] = player}, GlobalParameters = {DIPLOMATIC_VICTORY_POINTS_REQUIRED = 20},
        Game = {GetCurrentGameTurn = constant(options.turn or 60), IsVictoryEnabled = function(name)
                if name == "VICTORY_TECHNOLOGY" then return options.space ~= false end
                assert(name == "VICTORY_DIPLOMATIC")
                return options.votes ~= false
            end,
            GetGreatPeople = options.people and constant({GetTimeline = constant(options.people)})},
        eligible = constant(options.eligible ~= false), plays = constant(true), CityOperationTypes = OPERATIONS, CityOperationResults = {PLOTS = "plots"},
        CityCommandResults = {FAILURE_REASONS = "reasons"},
        DirectionTypes = {NUM_DIRECTION_TYPES = 6}, PlayerManager = {GetAliveMajors = constant({major(0), major(1, 19), major(2, options.points)})},
        MilitaryFormationTypes = {STANDARD_MILITARY_FORMATION = "one unit"},
        TerrainManager = options.low and {
            GetCoastalLowlandType = function(p) return options.low[p:GetIndex()] or -1 end,
            IsProtected = function(p) return (options.protected or {})[p:GetIndex()] == true end},
        Map = {GetPlot = function(x, y)
            assert(y == x + 1)
            return {GetIndex = constant(x / 10)}
        end, GetAdjacentPlot = function(x, y, direction)
            assert(y == x + 1 and direction >= 0 and direction < 6)
            local adj = (options.neighbors or {})[x / 10]
            if adj then
                local side = adj[direction]
                if not side then return nil end
                local dt = side.district and (type(side.district) == "string" and info.Districts[side.district].Index or side.district) or -1
                return {GetOwner = constant(side.owner or 1), GetDistrictType = constant(dt),
                    IsWater = constant(side.water or false), IsImpassable = constant(side.impassable or false)}
            end
            local side = (options.coast or {})[x / 10]
            if not side or direction ~= 4 then return nil end
            return {GetTerrainType = constant(side.land and 1 or info.Terrains.TERRAIN_COAST.Index), GetOwner = constant(side.owner or 1),
                GetDistrictType = constant(side.district or -1), GetFeatureType = constant(side.feature or -1), GetResourceType = constant(side.resource or -1)}
        end, GetCityPlots = constant({GetPurchasedPlots = function(_, town)
            local own = {}
            for i, tile in ipairs(town.spec.land or {}) do own[i] = plot(tile) end
            return own
        end}), GetPlotByIndex = function(index)
            if index > 100 then return plots[index] end
            return {GetIndex = constant(index), GetX = constant(index * 10), GetY = constant(index * 10 + 1),
                GetOwner = constant(1), GetAdjacencyYield = function(_, owner, town, district, yield)
                    assert(owner == 1 and list[town] and info.Districts[district])
                    local wanted = {DISTRICT_THEATER = 12, DISTRICT_SPACEPORT = 13, DISTRICT_INDUSTRIAL_ZONE = 13,
                        DISTRICT_HARBOR = 14, DISTRICT_HOLY_SITE = 15, DISTRICT_LAVRA = 15}
                    return yield == (wanted[info.Districts[district].DistrictType] or 11) and tiles[index] or 99
                end}
        end},
        CityManager = {
            GetOperationTargets = function(town, kind, params)
                if params.building then
                    assert(kind == "build" and info.Buildings[params.building].BuildingType == "BUILDING_STATUE_LIBERTY")
                    return {plots = town.spec.shore}
                end
                assert(kind == "build" and params.district)
                return town.spec.tiles and {plots = town.spec.tiles} or {}
            end,
            RequestOperation = function(town, kind, params)
                assert(kind == "build" and params.mode == "replace" and params.place == 0, "in place of what is under way")
                assert(not orders[town:GetID()], "one order for a city")
                local hash = params.building or params.district or params.project or params.unit
                local row = info.Buildings[hash] or info.Districts[hash] or info.Projects[hash] or info.Units[hash]
                assert(info.Buildings[hash] and params.building or info.Districts[hash] and params.district or info.Projects[hash] and params.project
                    or info.Units[hash] and params.unit)
                local name = row.BuildingType or row.DistrictType or row.ProjectType or row.UnitType
                if params.x then
                    assert((params.district or params.building) and params.y == params.x + 1 and not town.spec.placed)
                    name = name .. " " .. params.x / 10
                else assert(not params.district and params.building ~= info.Buildings.BUILDING_STATUE_LIBERTY.Hash or town.spec.placed) end
                orders[town:GetID()] = name
            end},
        read = function(object, method, fallback, ...) if object[method] then return object[method](object, ...) end return fallback end}, {__index = _G})
    -- Turns that share a `match` share what the script remembers between them.
    local match = options.match or {}
    match.env = env
    if not match.run then
        local script = assert(loadstring(text .. "return directCities"))
        setfenv(script, setmetatable({}, {__index = function(_, name) return match.env[name] end}))
        match.run = script()
    end
    match.run(1, options.lane or "moonshot", options.job, options.support)
    return orders
end
local function gets(spec, options, want)
    options = options or {}
    options.count = options.count or 5
    local got = direct({spec}, options)[1]
    assert(got == want, tostring(got) .. " instead of " .. tostring(want))
end
local LIBRARY, UNIVERSITY, CAMPUS, WALLS = "BUILDING_LIBRARY", "BUILDING_UNIVERSITY", "DISTRICT_CAMPUS", "BUILDING_WALLS"

-- An idle city: the first school it can start, then the lane's other buildings.
gets({can = {WALLS, "BUILDING_WORKSHOP", UNIVERSITY, LIBRARY}}, nil, LIBRARY)
gets({can = {WALLS, "BUILDING_WORKSHOP", UNIVERSITY}}, nil, UNIVERSITY)
gets({can = {WALLS, "BUILDING_WORKSHOP"}}, nil, "BUILDING_WORKSHOP")
gets({can = {WALLS, "BUILDING_GRANARY"}}, nil, nil)
gets({can = {LIBRARY, "BUILDING_SHRINE"}}, {lane = "holy"}, "BUILDING_SHRINE")
gets({can = {LIBRARY, "BUILDING_AMPHITHEATER"}}, {lane = "tourist"}, "BUILDING_AMPHITHEATER")
-- A people's own version of a building counts as that building.
gets({can = {"BUILDING_MADRASA", "BUILDING_WORKSHOP"}}, nil, "BUILDING_MADRASA")
-- Only what it can start right now: the order would fail and cost the city a turn.
gets({ever = {LIBRARY}}, nil, nil)
gets({ever = {LIBRARY}, can = {UNIVERSITY}}, nil, UNIVERSITY)

-- A Campus goes on the offered tile with the best neighbors, once, in an empire that has settled.
gets({can = {CAMPUS}, tiles = {1, 4, 3, 2}}, nil, CAMPUS .. " 2")
gets({can = {CAMPUS}, tiles = {4, 1}}, nil, CAMPUS .. " 4")
gets({can = {CAMPUS, "BUILDING_WORKSHOP"}, tiles = nil}, nil, "BUILDING_WORKSHOP")
gets({can = {CAMPUS}, tiles = {1}, has = {CAMPUS}}, nil, nil)
gets({can = {"DISTRICT_SEOWON"}, tiles = {1}}, nil, "DISTRICT_SEOWON 1")
gets({can = {CAMPUS}, tiles = {1}, has = {"DISTRICT_SEOWON"}}, nil, nil)
gets({can = {CAMPUS}, tiles = {1}}, {count = 3, turn = 44}, nil)
gets({can = {CAMPUS}, tiles = {1}}, {count = 4, turn = 44}, CAMPUS .. " 1")
gets({can = {CAMPUS}, tiles = {1}}, {count = 3, turn = 45}, CAMPUS .. " 1")
gets({can = {"DISTRICT_THEATER"}, tiles = {1, 2}}, {lane = "tourist"}, "DISTRICT_THEATER 2")

-- A city at work is only asked to put a school before what can wait.
for _, now in ipairs({WALLS, "BUILDING_ORACLE", "BUILDING_BARRACKS", "DISTRICT_ENCAMPMENT", "PROJECT_ENHANCE_DISTRICT_CAMPUS", "UNIT_WARRIOR"}) do
    gets({now = now, can = {LIBRARY}}, nil, LIBRARY)
    gets({now = now, can = {"BUILDING_WORKSHOP", "BUILDING_SHRINE"}}, {lane = "holy"}, nil)
end
for _, now in ipairs({"UNIT_SETTLER", "BUILDING_GRANARY", "BUILDING_TEMPLE", "DISTRICT_HARBOR", "PROJECT_ORBITAL_LASER", UNIVERSITY,
    "BUILDING_STATUE_LIBERTY"}) do
    gets({now = now, can = {LIBRARY}}, nil, nil)
end
-- In a war with a major power soldiers come first, walls still wait.
gets({now = "UNIT_WARRIOR", can = {LIBRARY}}, {war = 2}, nil)
gets({now = WALLS, can = {LIBRARY}}, {war = 2}, LIBRARY)

-- A rival that must defend itself, and any seat that is not a rival, is left alone.
gets({can = {LIBRARY}}, {support = "GUARD"}, nil)
gets({can = {LIBRARY}}, {support = "SETTLE"}, LIBRARY)
gets({can = {LIBRARY}}, {eligible = false}, nil)

-- When the plan wants another city, the next Settler comes before the schools, from the
-- first city that can spare a citizen. Civ VI alone orders it when a party already waits.
local SETTLER = "UNIT_SETTLER"
local function wants(more) more = more or {} more.support = "EXPAND" return more end
gets({can = {LIBRARY, SETTLER}}, wants(), SETTLER)
gets({can = {LIBRARY, SETTLER}}, wants({count = 1, turn = 6}), SETTLER)
gets({can = {LIBRARY, SETTLER}}, nil, LIBRARY)
gets({can = {LIBRARY, SETTLER}}, {support = "TRADE"}, LIBRARY)
gets({can = {LIBRARY, SETTLER}}, {support = "GUARD"}, nil)
gets({can = {LIBRARY, SETTLER}}, wants({eligible = false}), nil)
gets({can = {LIBRARY, SETTLER}, people = 2}, wants(), SETTLER)
gets({can = {LIBRARY, SETTLER}, people = 1}, wants(), LIBRARY)
gets({can = {LIBRARY}, ever = {SETTLER}}, wants(), LIBRARY)
gets({now = SETTLER, can = {LIBRARY, SETTLER}}, wants(), nil)
for _, now in ipairs({WALLS, "BUILDING_ORACLE", "DISTRICT_ENCAMPMENT"}) do gets({now = now, can = {SETTLER}}, wants(), SETTLER) end
for _, now in ipairs({"BUILDING_GRANARY", UNIVERSITY, "UNIT_BUILDER"}) do gets({now = now, can = {SETTLER}}, wants(), nil) end
-- It does not travel alone, and a Scout is no escort. A soldier under way waits only
-- when there is one for every city, and never in a war.
gets({can = {LIBRARY, SETTLER}}, wants({army = 0}), LIBRARY)
gets({can = {LIBRARY, SETTLER}}, wants({army = 0, scouts = 2}), LIBRARY)
gets({now = "UNIT_WARRIOR", can = {SETTLER}}, wants({army = 5}), SETTLER)
gets({now = "UNIT_WARRIOR", can = {SETTLER}}, wants({army = 4, scouts = 1}), nil)
gets({now = "UNIT_WARRIOR", can = {SETTLER}}, wants({army = 5, war = 2}), nil)
gets({now = "UNIT_WARRIOR", can = {SETTLER}}, wants({army = 5, lane = "siege"}), SETTLER)
gets({now = WALLS, can = {SETTLER}}, wants({war = 2}), SETTLER)
-- 12 turns at most on Online speed, 24 on Standard. Work already done counts.
gets({can = {LIBRARY, SETTLER}, settler = 120}, wants(), SETTLER)
gets({can = {LIBRARY, SETTLER}, settler = 121}, wants(), LIBRARY)
gets({can = {LIBRARY, SETTLER}, settler = 240}, wants({speed = 100}), SETTLER)
gets({can = {LIBRARY, SETTLER}, settler = 241}, wants({speed = 100}), LIBRARY)
gets({can = {LIBRARY, SETTLER}, settler = 130, done = {[SETTLER] = 10}}, wants(), SETTLER)
-- One at a time, where it is done first.
local colony = direct({{can = {LIBRARY, SETTLER}, pace = 10}, {can = {LIBRARY, SETTLER}, pace = 20}, {now = "BUILDING_GRANARY", can = {SETTLER}, pace = 30},
    {can = {LIBRARY, SETTLER}, pace = 20}}, wants({count = 5}))
assert(colony[1] == LIBRARY and colony[2] == SETTLER and not colony[3] and colony[4] == LIBRARY, "the first of the two fastest")
colony = direct({{can = {LIBRARY, SETTLER}, pace = 20}, {now = SETTLER, pace = 5}}, wants({count = 5}))
assert(colony[1] == LIBRARY and not colony[2], "one that is under way is enough")
colony = direct({{can = {"DISTRICT_SPACEPORT", SETTLER}, tiles = {1}, pace = 20}, {can = {LIBRARY, SETTLER}, pace = 10}}, wants({count = 5, job = "PORT"}))
assert(colony[1] == "DISTRICT_SPACEPORT 1" and colony[2] == SETTLER, "not in the city that builds the Spaceport")

-- A Trader for an empty trade route goes the same way. It takes no citizen along.
local TRADER = "UNIT_TRADER"
local function trades(more) more = more or {} more.support = "TRADE" return more end
gets({can = {LIBRARY, SETTLER, TRADER}}, trades(), TRADER)
gets({can = {LIBRARY, SETTLER, TRADER}}, wants(), SETTLER)
gets({can = {LIBRARY, TRADER}}, wants(), LIBRARY)
gets({can = {LIBRARY, TRADER}, people = 1}, trades(), TRADER)
gets({can = {LIBRARY, TRADER}}, trades({army = 0}), LIBRARY)
gets({can = {LIBRARY, TRADER}, settler = 121}, trades(), LIBRARY)
gets({now = TRADER, can = {LIBRARY, TRADER}}, trades(), nil)
gets({now = WALLS, can = {TRADER}}, trades(), TRADER)
gets({now = "BUILDING_GRANARY", can = {TRADER}}, trades(), nil)
for _, support in ipairs({"SCREEN", "CREDIT", "DENY_VOTE"}) do gets({can = {LIBRARY, SETTLER, TRADER}}, {support = support}, LIBRARY) end
colony = direct({{now = "BUILDING_GRANARY", can = {TRADER}, pace = 30}, {can = {LIBRARY, TRADER}, pace = 10}, {can = {LIBRARY, TRADER}, pace = 20}}, trades({count = 5}))
assert(not colony[1] and colony[2] == LIBRARY and colony[3] == TRADER, "one Trader, where it is done first")

-- One Temple for a rival that has founded a religion: without it no Apostles, and
-- no Inquisition. It comes before the schools, and only where work can wait.
local TEMPLE, FAITH = "BUILDING_TEMPLE", "RELIGION_BUDDHISM"
gets({can = {LIBRARY, TEMPLE}}, {faith = FAITH}, TEMPLE)
gets({can = {LIBRARY, "BUILDING_STAVE_CHURCH"}}, {faith = FAITH}, "BUILDING_STAVE_CHURCH")
gets({can = {LIBRARY, TEMPLE}}, nil, LIBRARY)
gets({can = {LIBRARY, TEMPLE}}, {faith = "RELIGION_PANTHEON"}, LIBRARY)
gets({can = {LIBRARY}, ever = {TEMPLE}}, {faith = FAITH}, LIBRARY)
gets({can = {LIBRARY, TEMPLE}}, {faith = FAITH, count = 3, turn = 44}, LIBRARY)
gets({can = {LIBRARY, TEMPLE}}, {faith = FAITH, support = "GUARD"}, nil)
gets({can = {LIBRARY, TEMPLE}}, {faith = FAITH, eligible = false}, nil)
gets({now = "UNIT_SETTLER", can = {TEMPLE}}, {faith = FAITH}, nil)
gets({now = WALLS, can = {TEMPLE}}, {faith = FAITH}, TEMPLE)
gets({now = "UNIT_WARRIOR", can = {TEMPLE}}, {faith = FAITH, war = 2}, nil)
for _, other in ipairs({{built = {TEMPLE}}, {built = {"BUILDING_STAVE_CHURCH"}}, {now = TEMPLE}}) do
    local towns = direct({{can = {LIBRARY, TEMPLE}}, other}, {faith = FAITH, count = 5})
    assert(towns[1] == LIBRARY and not towns[2], "one Temple is enough")
end
local towns = direct({{can = {LIBRARY, TEMPLE}, pace = 10}, {can = {LIBRARY, TEMPLE}, pace = 20}, {now = "BUILDING_GRANARY", can = {TEMPLE}, pace = 30}},
    {faith = FAITH, count = 5})
assert(towns[1] == LIBRARY and towns[2] == TEMPLE and not towns[3], "in the most productive city that is free")
towns = direct({{can = {LIBRARY, TEMPLE}, pace = 20}, {can = {LIBRARY, TEMPLE}, pace = 10}}, {faith = FAITH, count = 5})
assert(towns[1] == TEMPLE and towns[2] == LIBRARY, "whatever the order of the cities")
towns = direct({{can = {"DISTRICT_SPACEPORT", TEMPLE}, tiles = {1}, pace = 20}, {can = {LIBRARY}, pace = 10}}, {faith = FAITH, count = 5, job = "PORT"})
assert(towns[1] == "DISTRICT_SPACEPORT 1", "not in the city that builds the Spaceport")

-- A rival eight points from a diplomatic win: the project that scores in a World
-- Congress competition comes before work that can wait, in half of the cities.
local AID = "PROJECT_SEND_AID"
gets({can = {LIBRARY, AID}}, {points = 12}, AID)
gets({can = {LIBRARY, "PROJECT_TRAIN_ATHLETES"}}, {points = 12}, "PROJECT_TRAIN_ATHLETES")
gets({now = WALLS, can = {LIBRARY, AID}}, {points = 12}, AID)
gets({now = "BUILDING_GRANARY", can = {AID}}, {points = 12}, nil)
gets({can = {LIBRARY, AID}}, {points = 11}, LIBRARY)
gets({can = {LIBRARY, AID}}, {points = 12, unmet = 2}, LIBRARY)
gets({can = {LIBRARY, AID}}, {points = 12, team = 2}, LIBRARY)
gets({can = {LIBRARY, AID}}, {points = 12, votes = false}, LIBRARY)
gets({can = {LIBRARY, AID}}, {points = 12, support = "GUARD"}, nil)
gets({can = {LIBRARY, AID}}, {points = 12, job = "LASER"}, LIBRARY)
gets({can = {LIBRARY, AID}}, {points = 12, count = 3, turn = 44}, LIBRARY)
local function aid(pace, now) return {now = now, can = {LIBRARY, AID}, pace = pace} end
local crews = direct({aid(10), aid(40), aid(20), aid(30), aid(5)}, {points = 12})
assert(crews[2] == AID and crews[4] == AID, "the two most productive of five")
assert(crews[1] == LIBRARY and crews[3] == LIBRARY and crews[5] == LIBRARY, "the others go on")
crews = direct({aid(10, AID), aid(40), aid(20), aid(30), aid(5)}, {points = 12})
assert(not crews[1] and crews[2] == AID and crews[4] == LIBRARY, "one that is at it counts, and stays")

-- From eight points the Statue of Liberty is worth more to a rival than a school. One
-- city builds it, the one that is done first, where the game offers a plot.
local LIBERTY, HARBOR = "BUILDING_STATUE_LIBERTY", "DISTRICT_HARBOR"
local KNOWS = {CIVIC_CIVIL_ENGINEERING = true}
local function shore(pace, now, done) return {now = now, can = {LIBRARY, LIBERTY}, shore = {7}, pace = pace, done = {[LIBERTY] = done}} end
local function race(more) more.points, more.knows = more.points or 8, more.knows or KNOWS return more end
gets(shore(10), race({}), LIBERTY .. " 7")
gets(shore(10, WALLS), race({}), LIBERTY .. " 7")
gets(shore(10, "BUILDING_GRANARY"), race({}), nil)
gets(shore(10), race({points = 7}), LIBRARY)
gets(shore(10), race({own = 8}), LIBRARY)
gets(shore(10), race({unmet = 2}), LIBRARY)
gets(shore(10), race({votes = false}), LIBRARY)
gets(shore(10), race({support = "GUARD"}), nil)
gets(shore(10), race({knows = {CIVIC_FEUDALISM = true}}), LIBRARY)
gets(shore(10), race({liberty = 2}), LIBRARY)
gets(shore(10), race({liberty = 0}), LIBRARY)
gets(shore(9), race({}), LIBRARY) -- 34 turns
gets(shore(9, nil, 30), race({}), LIBERTY .. " 7") -- 30 turns, some of it was done before
gets(shore(9), race({speed = 100}), LIBERTY .. " 7") -- on Standard speed it may take twice as long
gets({can = {LIBRARY, LIBERTY}, shore = {}, pace = 12}, race({}), LIBRARY)
crews = direct({shore(12), shore(30), shore(20)}, race({count = 5}))
assert(crews[1] == LIBRARY and crews[2] == LIBERTY .. " 7" and crews[3] == LIBRARY, "one city, the fastest")
crews = direct({shore(30), shore(12, LIBERTY)}, race({count = 5}))
assert(crews[1] == LIBRARY and not crews[2], "one that is under way is enough")
-- It stands beside a Harbor. Without one that comes first, next to open coast, and
-- only where both are done in time: here 200 and 300 Production.
local function bay(pace, now) return {now = now, can = {LIBRARY, HARBOR}, tiles = {1, 2, 3}, pace = pace} end
local OPEN = {[2] = {}, [1] = {}}
gets(bay(17), race({coast = OPEN}), HARBOR .. " 2")
gets(bay(17, WALLS), race({coast = OPEN}), HARBOR .. " 2")
gets(bay(16), race({coast = OPEN}), LIBRARY)
gets(bay(17), race({points = 7, coast = OPEN}), LIBRARY)
gets(bay(17), race({knows = {CIVIC_FEUDALISM = true}, coast = OPEN}), LIBRARY)
gets(bay(17), race({liberty = 2, coast = OPEN}), LIBRARY)
gets(bay(17), race({coast = {}}), LIBRARY)
for _, side in ipairs({{land = true}, {owner = 2}, {district = 3}, {feature = 0}, {resource = 5}}) do
    gets(bay(17), race({coast = {[1] = side, [2] = side, [3] = side}}), LIBRARY)
end
crews = direct({bay(40), shore(12), bay(18, HARBOR)}, race({count = 5, coast = OPEN}))
assert(crews[1] == LIBRARY and crews[2] == LIBRARY and not crews[3], "a Harbor under way comes first")
crews = direct({bay(40), shore(12), bay(60)}, race({count = 5, coast = OPEN}))
assert(crews[1] == LIBRARY and crews[2] == LIBRARY and crews[3] == HARBOR .. " 2", "8 turns for both beat 25 for the Statue alone")
-- What the game's own auction took a city off is taken up again, in its old place.
local function again(town) town.placed, town.shore, town.tiles = true, nil, nil return town end
gets(again(shore(10, WALLS, 40)), race({}), LIBERTY)
gets(again(shore(9)), race({}), LIBRARY)
crews = direct({shore(40), again(shore(10))}, race({count = 5}))
assert(crews[1] == LIBRARY and crews[2] == LIBERTY, "never a second place for it")
crews = direct({again(shore(10)), shore(40)}, race({count = 5}))
assert(crews[1] == LIBERTY and crews[2] == LIBRARY, "whichever city comes first")
gets(again(bay(17)), race({coast = OPEN}), HARBOR)
crews = bay(14) crews.placed, crews.tiles, crews.done = true, nil, {[HARBOR] = 80}
gets(crews, race({coast = OPEN}), HARBOR) -- 120 and 300 left
crews = direct({bay(18), shore(12)}, race({count = 5, coast = OPEN}))
assert(crews[1] == LIBRARY and crews[2] == LIBERTY .. " 7", "25 turns beat 28")

-- With a ship in flight the stations that speed it up come before anything.
local ORBITAL, GROUND = "PROJECT_ORBITAL_LASER", "PROJECT_TERRESTRIAL_LASER"
gets({now = "BUILDING_TEMPLE", can = {GROUND, ORBITAL, LIBRARY}}, {job = "LASER"}, ORBITAL)
gets({now = "BUILDING_TEMPLE", can = {GROUND, LIBRARY}}, {job = "LASER"}, GROUND)
gets({can = {GROUND, TEMPLE}}, {job = "LASER", faith = FAITH}, GROUND)
gets({now = ORBITAL, can = {GROUND, LIBRARY}}, {job = "LASER"}, nil)
gets({now = GROUND, can = {GROUND, LIBRARY}}, {job = "LASER"}, nil)
gets({now = "BUILDING_TEMPLE", can = {GROUND, ORBITAL}}, {job = "LAUNCH"}, nil)

-- The space race runs where it ends first: a spaceport costs 200 here, a launch 100.
local PORT, EARTH, MOON = "DISTRICT_SPACEPORT", "PROJECT_LAUNCH_EARTH_SATELLITE", "PROJECT_LAUNCH_MOON_LANDING"
local function race(cities, options, want)
    options.count = 5
    local got = direct(cities, options)
    for i in ipairs(cities) do assert(got[i] == want[i], "city " .. i .. ": " .. tostring(got[i]) .. " instead of " .. tostring(want[i])) end
end
local weak, strong = {can = {PORT, LIBRARY}, tiles = {1}, pace = 10}, {can = {PORT, LIBRARY}, tiles = {1, 4}, pace = 20}
race({weak, strong}, {job = "PORT"}, {LIBRARY, PORT .. " 4"})
race({weak, strong}, {job = "PORT", support = "GUARD"}, {nil, PORT .. " 4"})
race({weak, strong}, {job = "RESEARCH", support = "GUARD"}, {nil, PORT .. " 4"})
race({weak, strong}, {job = "CAMPUS"}, {LIBRARY, LIBRARY})
-- One that is under way goes on, unless another city saves more than three turns.
race({{now = PORT, can = {LIBRARY}, pace = 10}, strong}, {job = "PORT"}, {nil, PORT .. " 4"})
race({{now = PORT, can = {LIBRARY}, pace = 10, done = {[PORT] = 180}}, strong}, {job = "PORT"}, {nil, LIBRARY})
race({weak, {now = PORT, can = {LIBRARY}, pace = 20}}, {job = "PORT"}, {LIBRARY, nil})
-- The fastest city has no tile left for one: the next best builds it.
race({weak, {can = {PORT}, tiles = {}, pace = 40}, {can = {PORT}, tiles = {2}, pace = 30}}, {job = "PORT"}, {LIBRARY, nil, PORT .. " 2"})
race({weak, {can = {PORT}, tiles = {}, pace = 40}}, {job = "PORT"}, {PORT .. " 1", nil})
-- One that was placed before is taken up again on its own tile.
race({weak, {can = {PORT}, placed = true, pace = 20}}, {job = "PORT"}, {LIBRARY, PORT})
-- With two spaceports the faster one launches, and is not sent back to school.
local port = {has = {PORT}, can = {EARTH, LIBRARY}, pace = 10}
race({port, {has = {PORT}, can = {EARTH, LIBRARY}, pace = 20}}, {job = "LAUNCH"}, {LIBRARY, EARTH})
race({{has = {PORT}, can = {EARTH, LIBRARY}, pace = 10, done = {[EARTH] = 60}}, {has = {PORT}, can = {EARTH, LIBRARY}, pace = 20}},
    {job = "LAUNCH"}, {EARTH, LIBRARY})
race({port, {now = EARTH, has = {PORT}, can = {LIBRARY}, pace = 20}}, {job = "LAUNCH"}, {LIBRARY, nil})
race({{has = {PORT}, open = true, can = {EARTH, LIBRARY}}}, {job = "LAUNCH"}, {LIBRARY})
-- A launch that was made is over. The next one counts, and a stronger city still gets a port of its own.
race({{has = {PORT}, can = {EARTH, MOON, LIBRARY}, pace = 10}}, {job = "LAUNCH", flown = {[EARTH] = true}}, {MOON})
race({port, {can = {PORT, LIBRARY}, tiles = {1}, pace = 40}}, {job = "LAUNCH"}, {EARTH, PORT .. " 1"})
race({port, {can = {PORT, LIBRARY}, tiles = {1}, pace = 20}}, {job = "LAUNCH"}, {EARTH, LIBRARY})
race({weak, strong}, {job = "LAUNCH", flown = {[EARTH] = true, [MOON] = true}}, {LIBRARY, LIBRARY})
gets({now = "BUILDING_TEMPLE", can = {GROUND, LIBRARY}}, {job = "LASER", support = "GUARD"}, GROUND)
gets({can = {LIBRARY}}, {job = "LASER", support = "GUARD"}, nil)

-- A pillaged Spaceport cannot launch or set the time a new site has to beat.
-- Repair the district on its existing plot if the city can resume production.
local broken = {has = {PORT}, pillaged = true, placed = true, can = {PORT, EARTH}, repairOnly = true,
    done = {[PORT] = 150}, pace = 18}
gets(broken, {job = "PORT"}, PORT)
gets(broken, {job = "CAMPUS"}, nil)
gets(broken, {job = "LAUNCH", eligible = false}, nil)
-- Repair costs 50 here. At 18 Production the program takes 14 turns, versus 20
-- in the working port. The working city launches while the faster city repairs.
race({port, broken}, {job = "LAUNCH"}, {EARTH, PORT})
race({weak, broken}, {job = "PORT"}, {LIBRARY, PORT})
-- At exactly three turns saved, leave the work to the running port.
race({port, {has = {PORT}, pillaged = true, placed = true, can = {PORT}, pace = 14, done = {[PORT] = 162}}},
    {job = "LAUNCH"}, {EARTH, nil})
race({port, {has = {PORT}, pillaged = true, placed = true, can = {PORT}, pace = 14, done = {[PORT] = 163}}},
    {job = "LAUNCH"}, {EARTH, PORT})
race({weak, {has = {PORT}, pillaged = true, placed = true, now = PORT, done = {[PORT] = 150}, pace = 18}},
    {job = "PORT"}, {LIBRARY, nil})
-- A launch that was stopped goes on after the repair if that is sooner than a new start
-- in the working port: here that takes 5 turns. The repair takes 2, the rest of the launch 1.
local quick = {has = {PORT}, can = {EARTH}, pace = 20}
local function stopped(made, extra)
    local city = {has = {PORT}, pillaged = true, placed = true, can = {PORT}, pace = 20, done = {[PORT] = 160, [EARTH] = made}}
    for key, value in pairs(extra or {}) do city[key] = value end
    return city
end
race({quick, stopped(80)}, {job = "LAUNCH"}, {EARTH, PORT})
race({quick, stopped(60)}, {job = "LAUNCH"}, {EARTH, PORT})
race({quick, stopped(40)}, {job = "LAUNCH"}, {EARTH, nil})
race({quick, stopped(nil)}, {job = "LAUNCH"}, {EARTH, nil})
race({quick, stopped(80, {now = PORT})}, {job = "LAUNCH"}, {EARTH, nil})
race({quick, stopped(80, {now = "UNIT_WARRIOR"})}, {job = "LAUNCH"}, {EARTH, nil})
race({quick, stopped(80, {reasons = {"Flooded"}})}, {job = "LAUNCH"}, {EARTH, nil})
-- On the turn of the damage Civ VI reports the Spaceport as not started, and the city is
-- idle just then. A repair takes a quarter of the cost: 3 turns here.
race({quick, stopped(80, {done = {[EARTH] = 80}})}, {job = "LAUNCH"}, {EARTH, PORT})
race({quick, stopped(60, {done = {[EARTH] = 60}})}, {job = "LAUNCH"}, {EARTH, nil})
race({port, {has = {PORT}, pillaged = true, placed = true, can = {PORT}, pace = 18}}, {job = "LAUNCH"}, {EARTH, PORT})
-- Only for the launch that comes next.
race({quick, stopped(80, {can = {PORT}})}, {job = "LAUNCH", flown = {[EARTH] = true}}, {nil, nil})
-- Repaired, it launches there.
race({quick, stopped(80, {pillaged = false, can = {EARTH}})}, {job = "LAUNCH"}, {nil, EARTH})
-- No permission to repair, no placed plot, or a flooded location. Try the next
-- city instead of treating the unusable port as a very fast launch site.
race({weak, {has = {PORT}, pillaged = true, placed = true, ever = {PORT}, pace = 80}}, {job = "PORT"}, {PORT .. " 1", nil})
race({weak, {has = {PORT}, pillaged = true, can = {PORT}, tiles = {3}, pace = 80}}, {job = "PORT"}, {PORT .. " 1", nil})
race({weak, {has = {PORT}, pillaged = true, placed = true, can = {PORT}, reasons = {"Flooded"}, pace = 80}},
    {job = "RESEARCH"}, {PORT .. " 1", nil})
for _, current in ipairs({EARTH, ORBITAL, "UNIT_WARRIOR", "UNIT_SETTLER", "BUILDING_FLOOD_BARRIER", "BUILDING_STATUE_LIBERTY"}) do
    gets({has = {PORT}, pillaged = true, placed = true, now = current, can = {PORT}}, {job = "LAUNCH", war = 2}, nil)
end
gets({has = {PORT}, pillaged = true, placed = true, now = "UNIT_WARRIOR", can = {PORT}}, {job = "LAUNCH"}, nil)
gets({has = {PORT}, pillaged = false, placed = true, can = {EARTH, PORT}}, {job = "LAUNCH"}, EARTH)
gets({has = {PORT}, pillaged = true, placed = true, can = {PORT}, now = WALLS}, {job = "RESEARCH"}, PORT)

-- A Gathering Storm Spaceport can flood halfway through a launch. Prefer safe
-- sites and use a gap between launches for a barrier at an existing low port.
local BARRIER = "BUILDING_FLOOD_BARRIER"
local coast = {job = "PORT", low = {[2] = 0, [3] = 0, [4] = 2}}
gets({can = {PORT}, tiles = {2, 4, 1}}, coast, PORT .. " 1")
gets({can = {PORT}, tiles = {2, 4}}, coast, PORT .. " 4")
gets({can = {PORT}, tiles = {3, 2}}, coast, PORT .. " 2")
gets({can = {PORT}, tiles = {2}}, coast, PORT .. " 2")
gets({can = {PORT}, tiles = {2, 1}}, {job = "PORT", low = {[2] = 0}, protected = {[2] = true}}, PORT .. " 2")
gets({can = {CAMPUS}, tiles = {1, 2}}, coast, CAMPUS .. " 2")
local waiting = {has = {PORT}, site = 2, now = "UNIT_WARRIOR", can = {BARRIER, LIBRARY}}
gets(waiting, {job = "RESEARCH", low = coast.low}, BARRIER)
gets(waiting, {job = "LAUNCH", low = coast.low, war = 2}, nil)
gets(waiting, {job = "LAUNCH", low = coast.low, support = "GUARD"}, nil)
gets(waiting, {job = "LAUNCH"}, LIBRARY)
gets(waiting, {job = "LAUNCH", low = {}}, LIBRARY)
gets(waiting, {job = "LAUNCH", low = coast.low, protected = {[2] = true}}, LIBRARY)
gets(waiting, {job = "CAMPUS", low = coast.low}, LIBRARY)
gets({has = {PORT}, site = 2, ever = {BARRIER}, can = {LIBRARY}}, coast, LIBRARY)
gets({has = {PORT}, site = 2, open = true, can = {BARRIER, LIBRARY}}, coast, LIBRARY)
gets({has = {PORT}, can = {BARRIER, LIBRARY}}, coast, LIBRARY)
for _, now in ipairs({BARRIER, EARTH, ORBITAL, "UNIT_SETTLER", "BUILDING_STATUE_LIBERTY"}) do
    gets({has = {PORT}, site = 2, now = now, can = {BARRIER, LIBRARY}}, coast, nil)
end
gets(waiting, {job = "RESEARCH", low = coast.low, eligible = false}, nil)
-- Older rulesets have no barrier, even if the UI supplies the terrain methods.
local flood = info.Buildings[BARRIER]
info.Buildings[BARRIER] = nil
gets({can = {PORT}, tiles = {2, 1}}, coast, PORT .. " 2")
gets({has = {PORT}, site = 2, can = {LIBRARY}}, coast, LIBRARY)
info.Buildings[BARRIER] = flood
gets({has = {PORT}, site = 2, can = {EARTH, BARRIER}}, coast, EARTH)
gets({has = {PORT}, site = 2, can = {ORBITAL, BARRIER}}, {job = "LASER", low = coast.low}, ORBITAL)
race({{has = {PORT}, site = 2, can = {BARRIER, EARTH}, pace = 6}, port}, coast, {BARRIER, EARTH})

-- A Builder for every three tiles of bare land that citizens work.
local BUILDER = "UNIT_BUILDER"
local bare = {FIELD, WET, FIELD}
gets({can = {BUILDER, LIBRARY}, land = bare}, nil, BUILDER)
gets({can = {LIBRARY}, land = bare}, nil, LIBRARY)
gets({ever = {BUILDER}, can = {LIBRARY}, land = bare}, nil, LIBRARY)
gets({can = {BUILDER, LIBRARY}, land = {FIELD, WET}}, nil, LIBRARY)
gets({now = "UNIT_WARRIOR", can = {BUILDER, LIBRARY}, land = bare}, nil, BUILDER)
gets({now = "UNIT_WARRIOR", can = {BUILDER, LIBRARY}, land = bare}, {war = 2}, nil)
gets({now = UNIVERSITY, can = {BUILDER}, land = bare}, nil, nil)
gets({can = {BUILDER, LIBRARY}, land = bare}, {support = "GUARD"}, nil)
gets({can = {BUILDER, LIBRARY}, land = bare}, {count = 3, turn = 44}, LIBRARY)
-- The four-city threshold can be reached early. Otherwise count turns played
-- at this speed, even if the starting era advances the calendar.
for _, clock in ipairs({{50, 45}, {67, 61}, {100, 90}, {150, 135}, {300, 270}, {false, 90}}) do
    for _, start in ipairs({1, 160}) do
        local last = {count = 3, start = start, turn = start + clock[2] - 2, speed = clock[1]}
        local ready = {count = 3, start = start, turn = last.turn + 1, speed = clock[1]}
        local early = {count = 4, start = start, turn = start, speed = clock[1]}
        gets({can = {CAMPUS}, tiles = {1}}, last, nil)
        gets({can = {CAMPUS}, tiles = {1}}, ready, CAMPUS .. " 1")
        gets({can = {CAMPUS}, tiles = {1}}, early, CAMPUS .. " 1")
        gets({can = {BUILDER, LIBRARY}, land = bare}, last, LIBRARY)
        gets({can = {BUILDER, LIBRARY}, land = bare}, ready, BUILDER)
        gets({can = {BUILDER, LIBRARY}, land = bare}, early, BUILDER)
    end
end
gets({can = {BUILDER, GROUND}, land = bare}, {job = "LASER"}, GROUND)
-- Not for land nobody works, that is improved, built on, water, or that nothing fits yet.
for _, spec in ipairs({{"PLAINS", idle = true}, {"PLAINS", improved = true}, {"PLAINS", district = true}, {"PLAINS", water = true},
    {"DESERT"}, {"PLAINS", "FOREST"}, {"PLAINS_HILLS"}}) do
    gets({can = {BUILDER, LIBRARY}, land = {FIELD, FIELD, land(spec)}}, nil, LIBRARY)
end
gets({can = {BUILDER, LIBRARY}, land = {FIELD, FIELD, HILL}}, {knows = {TECH_MINING = true}}, BUILDER)
gets({can = {BUILDER, LIBRARY}, land = {FIELD, FIELD, HILL}}, {knows = {CIVIC_CIVIL_ENGINEERING = true}}, BUILDER)
gets({can = {BUILDER, LIBRARY}, land = {FIELD, FIELD, WOODS}}, {knows = {TECH_MACHINERY = true}}, BUILDER)
gets({can = {BUILDER, LIBRARY}, land = {FIELD, FIELD, SAND}}, {knows = {TECH_MINING = true, TECH_MACHINERY = true}}, LIBRARY)
-- The work of Builders on the map and under way counts, and the city with the most bare land goes first.
gets({can = {BUILDER, LIBRARY}, land = bare}, {crew = {1}}, LIBRARY)
gets({can = {BUILDER, LIBRARY}, land = {FIELD, FIELD, FIELD, FIELD}}, {crew = {1}}, BUILDER)
race({{can = {BUILDER, LIBRARY}, land = {FIELD, FIELD}}, {can = {BUILDER, LIBRARY}, land = bare}}, {}, {LIBRARY, BUILDER})
race({{can = {BUILDER, LIBRARY}, land = bare}, {can = {BUILDER, LIBRARY}, land = bare}}, {}, {BUILDER, BUILDER})
race({{can = {BUILDER, LIBRARY}, land = {FIELD, FIELD, FIELD, WET, WET, WET}}, {can = {BUILDER, LIBRARY}}}, {}, {BUILDER, LIBRARY})
race({{now = BUILDER, land = bare}, {can = {BUILDER, LIBRARY}, land = {FIELD}}}, {}, {nil, LIBRARY})
race({{can = {BUILDER, LIBRARY}, land = {FIELD, FIELD}}, {can = {BUILDER, LIBRARY}, land = {FIELD}}}, {}, {BUILDER, LIBRARY})
-- The city that races for space is not sent for one.
race({{has = {PORT}, can = {EARTH, BUILDER}, land = bare}, {can = {BUILDER, LIBRARY}, land = {FIELD}}}, {job = "LAUNCH"}, {EARTH, BUILDER})

-- From Apprenticeship until Rocketry the city that is to launch gets its Workshop, Factory,
-- power plant and Industrial Zone before work that can wait, after the schools.
local SHOP, FACTORY, PLANT, ZONE = "BUILDING_WORKSHOP", "BUILDING_FACTORY", "BUILDING_COAL_POWER_PLANT", "DISTRICT_INDUSTRIAL_ZONE"
local function early(more)
    more = more or {}
    more.count, more.lane = more.count or 5, more.lane or "holy"
    more.knows = more.knows or {TECH_APPRENTICESHIP = true}
    return more
end
local strong, weak = {now = "UNIT_WARRIOR", can = {SHOP}, pace = 30}, {now = "UNIT_WARRIOR", can = {SHOP}, pace = 20}
for _, lane in ipairs({"holy", "tourist", "swing", "siege", "score", "moonshot"}) do
    race({weak, strong}, early({lane = lane}), {nil, SHOP})
end
race({strong, weak}, early(), {SHOP, nil})
gets({now = "UNIT_WARRIOR", can = {FACTORY, PLANT}}, early(), FACTORY)
gets({now = "UNIT_WARRIOR", can = {PLANT}}, early(), PLANT)
gets({now = "UNIT_WARRIOR", can = {ZONE}, tiles = {1, 2, 4}}, early(), ZONE .. " 2")
gets({now = "UNIT_WARRIOR", can = {LIBRARY, SHOP}}, early(), LIBRARY)
gets({now = UNIVERSITY, can = {SHOP}}, early(), nil)
gets({now = "UNIT_WARRIOR", can = {SHOP}}, early({war = 2}), nil)
gets({now = "UNIT_WARRIOR", can = {SHOP}}, early({support = "GUARD"}), nil)
gets({now = "UNIT_WARRIOR", can = {SHOP}}, early({count = 3, turn = 44}), nil)
gets({now = "UNIT_WARRIOR", can = {SHOP}}, early({space = false}), nil)
gets({now = "UNIT_WARRIOR", can = {SHOP}}, early({knows = {}}), nil)
gets({now = "UNIT_WARRIOR", can = {SHOP}}, early({knows = {TECH_APPRENTICESHIP = true, TECH_ROCKETRY = true}}), nil)
-- An Industrial Zone counts a quarter more.
race({{now = "UNIT_WARRIOR", can = {SHOP}, pace = 24}, {now = "UNIT_WARRIOR", can = {FACTORY}, has = {ZONE}, pace = 20}}, early(), {nil, FACTORY})
race({{now = "UNIT_WARRIOR", can = {SHOP}, pace = 26}, {now = "UNIT_WARRIOR", can = {FACTORY}, has = {ZONE}, pace = 20}}, early(), {SHOP, nil})
-- The others train the Builders, and one it has begun makes way, but only for such work.
race({{can = {BUILDER, SHOP}, land = bare, pace = 30}, {can = {BUILDER, LIBRARY}, land = bare}}, early(), {SHOP, BUILDER})
gets({now = BUILDER, can = {SHOP}}, early(), SHOP)
gets({now = BUILDER, can = {WALLS}}, early(), nil)
gets({now = BUILDER, can = {SHOP}}, early({knows = {}}), nil)
-- It stays the one until another makes half as much again, or it is lost.
local match = {}
local function later(first, second, want)
    race({{now = "UNIT_WARRIOR", can = {SHOP}, pace = first}, {now = "UNIT_WARRIOR", can = {SHOP}, pace = second}}, early({match = match}), want)
end
later(30, 20, {SHOP, nil})
later(20, 30, {SHOP, nil})
later(20, 31, {nil, SHOP})
later(29, 20, {nil, SHOP})
race({{now = "UNIT_WARRIOR", can = {SHOP}, pace = 5}}, early({match = match}), {SHOP})

-- In the space race a city with nothing better to do earns Great People: Scientists
-- where it has a Campus, and otherwise Engineers, but only those who help a launch.
local GRANTS, WORKS = "PROJECT_ENHANCE_DISTRICT_CAMPUS", "PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE"
local function offer(name, owner) return {Individual = name, Claimant = owner} end
local late, koro = {offer("AMMAL")}, {offer("SERGEI_KOROLEV", -1)}
gets({can = {GRANTS, WORKS}}, {people = late}, GRANTS)
gets({can = {WORKS}}, {people = late}, nil)
gets({can = {WORKS}}, {people = koro}, WORKS)
gets({can = {GRANTS}}, {people = koro}, nil)
gets({can = {GRANTS, WORKS}}, {people = {offer("SERGEI_KOROLEV"), offer("STEPHANIE_KWOLEK")}}, GRANTS)
for _, name in ipairs({"ROBERT_GODDARD", "WERNHER_VON_BRAUN"}) do gets({can = {WORKS}}, {people = {offer(name)}}, WORKS) end
for _, list in ipairs({{}, {offer("TURING")}, {offer("JANE_DREW")}, {offer("STEPHANIE_KWOLEK", 3)}, {offer("SERGEI_KOROLEV", 0)}, {{}}}) do
    gets({can = {GRANTS, WORKS}}, {people = list}, nil)
end
gets({can = {GRANTS, WORKS}}, {}, nil)
-- With a Spaceport to build or a launch ahead the Science alone is worth it.
for _, job in ipairs({"PORT", "LAUNCH", "RESEARCH"}) do gets({can = {GRANTS, WORKS}}, {job = job}, GRANTS) end
gets({can = {GRANTS}}, {job = "INDUSTRY"}, nil)
gets({can = {GRANTS}}, {job = "INDUSTRY", people = late}, GRANTS)
-- Not for another plan, not while it must defend itself, not once laser stations count.
gets({can = {GRANTS}}, {people = late, lane = "tourist"}, nil)
gets({can = {GRANTS}}, {people = late, support = "GUARD"}, nil)
gets({can = {GRANTS}}, {people = late, job = "LASER"}, nil)
-- After schools and Builders, instead of what can wait, and only when it can start.
gets({can = {GRANTS, LIBRARY}}, {people = late}, LIBRARY)
gets({can = {GRANTS, BUILDER}, land = bare}, {people = late}, BUILDER)
gets({ever = {GRANTS}}, {people = late}, nil)
for _, now in ipairs({WALLS, "BUILDING_ORACLE", "DISTRICT_ENCAMPMENT"}) do gets({now = now, can = {GRANTS}}, {people = late}, GRANTS) end
for _, now in ipairs({"BUILDING_GRANARY", "UNIT_SETTLER", "DISTRICT_HARBOR", "BUILDING_STATUE_LIBERTY", EARTH}) do
    gets({now = now, can = {GRANTS}}, {people = late}, nil)
end
-- A project under way is finished, also the other one.
gets({now = GRANTS, can = {GRANTS}}, {people = late}, nil)
gets({now = WORKS, can = {GRANTS, WORKS}}, {people = late}, nil)
-- Soldiers wait in peace when there is one for every city.
gets({now = "UNIT_WARRIOR", can = {GRANTS}}, {people = late, army = 5}, GRANTS)
gets({now = "UNIT_WARRIOR", can = {GRANTS}}, {people = late, army = 4}, nil)
gets({now = "UNIT_WARRIOR", can = {GRANTS}}, {people = late, army = 5, war = 2}, nil)
gets({now = "UNIT_WARRIOR", can = {GRANTS}}, {people = late, army = 4, crew = {3, 3}}, nil)
-- The city that launches goes on with it, the others help.
race({port, {can = {GRANTS}}, {can = {WORKS}}}, {job = "LAUNCH", people = koro}, {EARTH, GRANTS, WORKS})

-- Every city gets its own order.
local all = direct({{can = {LIBRARY}}, {now = "UNIT_SETTLER", can = {LIBRARY}}, {can = {CAMPUS}, tiles = {3}}}, {turn = 50})
assert(all[1] == LIBRARY and all[2] == nil and all[3] == CAMPUS .. " 3")

-- Schools come first for every opening, since most rivals end up in the space race: a Campus before
-- an Industrial Zone, a Holy Site or a Diplomatic Quarter, and those are left to Civ VI's own choice.
for _, lane in ipairs({"moonshot", "tourist", "holy", "swing", "siege", "score"}) do
    for _, job in ipairs({"FOUND", "INDUSTRY", "SIEGE", "CONGRESS"}) do
        for _, other in ipairs({"DISTRICT_INDUSTRIAL_ZONE", "DISTRICT_HOLY_SITE", "DISTRICT_DIPLOMATIC_QUARTER"}) do
            gets({can = {other, CAMPUS}, tiles = {1}}, {lane = lane, job = job}, CAMPUS .. " 1")
            gets({can = {other}, tiles = {1}}, {lane = lane, job = job}, nil)
        end
        -- In peace soldiers and Encampments wait for a school whatever the opening.
        for _, now in ipairs({"UNIT_WARRIOR", "DISTRICT_ENCAMPMENT", "BUILDING_BARRACKS"}) do
            gets({now = now, can = {LIBRARY}}, {lane = lane, job = job}, LIBRARY)
        end
    end
    -- Nothing but Settlers and Civ VI's own orders before the fourth city, not even a Holy Site.
    gets({can = {"DISTRICT_HOLY_SITE", CAMPUS}, tiles = {1}}, {lane = lane, job = "FOUND", count = 1, turn = 15}, nil)
end

-- 7. Government Plaza (`DISTRICT_GOVERNMENT`) + Tier 1-3 Plaza buildings.
local PLAZA = "DISTRICT_GOVERNMENT"
local WIDE, TALL, CONQUEST = "BUILDING_GOV_WIDE", "BUILDING_GOV_TALL", "BUILDING_GOV_CONQUEST"
local FAITH_GOV, CITYSTATES, SPIES, BIBLIO = "BUILDING_GOV_FAITH", "BUILDING_GOV_CITYSTATES", "BUILDING_GOV_SPIES", "BUILDING_QUEENS_BIBLIOTHEQUE"
local ROYAL, MUSEUM, WAR_DEPT = "BUILDING_GOV_SCIENCE", "BUILDING_GOV_CULTURE", "BUILDING_GOV_MILITARY"

-- Placement: 1 per empire, in capital (Palace +25% bonus) or much stronger production city,
-- preferring tiles next to existing specialty districts, then open owned land.
gets({can = {PLAZA, LIBRARY}, tiles = {3, 1, 2}}, {lane = "moonshot"}, PLAZA .. " 1")
gets({can = {PLAZA, LIBRARY}, tiles = {1, 2, 3, 4}}, {lane = "moonshot", neighbors = {
    [1] = {[0] = {water = true}, [1] = {impassable = true}},
    [2] = {[0] = {}, [1] = {}, [2] = {}}, -- 3 open owned land tiles (score 3)
    [3] = {[0] = {district = "DISTRICT_CAMPUS"}}, -- 1 specialty district (score 4)
    [4] = {[0] = {district = "DISTRICT_SEOWON"}, [1] = {district = "DISTRICT_THEATER"}}, -- 2 specialty districts (score 8)
}}, PLAZA .. " 4")
-- Foreign districts do not count toward adjacency benefit.
gets({can = {PLAZA, LIBRARY}, tiles = {1, 2}}, {lane = "moonshot", neighbors = {
    [1] = {[0] = {owner = 2, district = "DISTRICT_CAMPUS"}, [1] = {owner = 2, district = "DISTRICT_THEATER"}},
    [2] = {[0] = {district = "DISTRICT_LAVRA"}},
}}, PLAZA .. " 2")
-- Capital (BUILDING_PALACE) beats a slightly stronger non-capital; a far stronger city still wins.
race({{can = {PLAZA, LIBRARY}, built = {"BUILDING_PALACE"}, tiles = {1}, pace = 20},
    {can = {PLAZA, LIBRARY}, tiles = {2}, pace = 24}}, {lane = "moonshot"}, {PLAZA .. " 1", LIBRARY})
race({{can = {PLAZA, LIBRARY}, built = {"BUILDING_PALACE"}, tiles = {1}, pace = 10},
    {can = {PLAZA, LIBRARY}, tiles = {2}, pace = 20}}, {lane = "moonshot"}, {LIBRARY, PLAZA .. " 2"})
-- When the strongest city has no tile left, fall back to the next eligible city.
race({{can = {PLAZA, LIBRARY}, tiles = {}, pace = 30}, {can = {PLAZA, LIBRARY}, tiles = {2}, pace = 15}},
    {lane = "moonshot"}, {LIBRARY, PLAZA .. " 2"})

-- 1-per-empire exclusivity: never place a second Government Plaza anywhere.
race({{now = PLAZA, can = {LIBRARY}, pace = 10}, {can = {PLAZA, LIBRARY}, tiles = {2}, pace = 30}},
    {lane = "moonshot"}, {nil, LIBRARY})
race({{has = {PLAZA}, can = {LIBRARY}, pace = 10}, {can = {PLAZA, LIBRARY}, tiles = {2}, pace = 30}},
    {lane = "moonshot"}, {LIBRARY, LIBRARY})
-- Resume an interrupted placed Plaza on its own tile, never starting a second one elsewhere.
race({{has = {PLAZA}, open = true, placed = true, can = {PLAZA, LIBRARY}, pace = 10},
    {can = {PLAZA, LIBRARY}, tiles = {2}, pace = 30}}, {lane = "moonshot"}, {PLAZA, LIBRARY})
race({{placed = true, now = "UNIT_SETTLER", can = {PLAZA}, pace = 10},
    {can = {PLAZA, LIBRARY}, tiles = {2}, pace = 30}}, {lane = "moonshot"}, {nil, LIBRARY})

-- Priority guards: opening, GUARD, LASER, Spaceport, Spaceport Flood Barrier, Statue of Liberty, war, canWait.
gets({can = {PLAZA, LIBRARY}, tiles = {1}}, {count = 3, turn = 44}, LIBRARY)
gets({can = {PLAZA, LIBRARY}, tiles = {1}}, {support = "GUARD"}, nil)
gets({can = {PLAZA, GROUND}, tiles = {1}}, {job = "LASER"}, GROUND)
gets({can = {PLAZA, LIBRARY}, tiles = {1}}, {eligible = false}, nil)
gets({ever = {PLAZA}, can = {LIBRARY}, tiles = {1}}, nil, LIBRARY)
gets({now = WALLS, can = {PLAZA}, tiles = {1}}, nil, PLAZA .. " 1")
gets({now = "BUILDING_ORACLE", can = {PLAZA}, tiles = {1}}, nil, PLAZA .. " 1")
gets({now = "UNIT_SETTLER", can = {PLAZA}, tiles = {1}}, nil, nil)
gets({now = "BUILDING_GRANARY", can = {PLAZA}, tiles = {1}}, nil, nil)
gets({now = "UNIT_WARRIOR", can = {PLAZA}, tiles = {1}}, {war = 2}, nil)
gets({now = "UNIT_WARRIOR", can = {PLAZA}, tiles = {1}}, {lane = "siege"}, PLAZA .. " 1")
gets({now = "DISTRICT_ENCAMPMENT", can = {PLAZA}, tiles = {1}}, {lane = "siege"}, PLAZA .. " 1")
race({{can = {PORT, PLAZA}, tiles = {1}, pace = 30}, {can = {PLAZA, LIBRARY}, tiles = {2}, pace = 15}},
    {job = "PORT"}, {PORT .. " 1", PLAZA .. " 2"})
gets({has = {PORT, PLAZA}, site = 2, can = {BARRIER, WIDE}}, {job = "RESEARCH", low = coast.low}, BARRIER)
gets({has = {PLAZA}, can = {LIBERTY, WIDE}, shore = {7}, pace = 12}, {points = 8, knows = KNOWS}, LIBERTY .. " 7")

-- All 6 specialties: Tier 1, Tier 2, Tier 3 lane selection and mutual exclusion.
local allT1 = {WIDE, TALL, CONQUEST, LIBRARY}
local allT2 = {FAITH_GOV, CITYSTATES, SPIES, LIBRARY}
local allT2WithSweden = {BIBLIO, FAITH_GOV, CITYSTATES, SPIES, LIBRARY}
local allT3 = {ROYAL, MUSEUM, WAR_DEPT, LIBRARY}
local laneGovPlan = {
    moonshot = {WIDE, SPIES, SPIES, ROYAL},
    tourist = {WIDE, SPIES, BIBLIO, MUSEUM},
    holy = {TALL, FAITH_GOV, FAITH_GOV, MUSEUM},
    swing = {WIDE, CITYSTATES, CITYSTATES, ROYAL},
    siege = {CONQUEST, SPIES, SPIES, WAR_DEPT},
    score = {WIDE, SPIES, BIBLIO, MUSEUM},
}
for lane, want in pairs(laneGovPlan) do
    gets({has = {PLAZA}, can = allT1}, {lane = lane, count = 5}, want[1])
    gets({has = {PLAZA}, built = {want[1]}, can = allT2}, {lane = lane, count = 5}, want[2])
    gets({has = {PLAZA}, built = {want[1]}, can = allT2WithSweden}, {lane = lane, count = 5}, want[3])
    gets({has = {PLAZA}, built = {want[1], want[2]}, can = allT3}, {lane = lane, count = 5}, want[4])
    -- Once all 3 tiers are built, fall through to normal buildings.
    gets({has = {PLAZA}, built = {want[1], want[2], want[4]}, can = {WIDE, SPIES, ROYAL, LIBRARY}}, {lane = lane}, LIBRARY)
end
-- Wide empires (>= 8 cities) switch Tier 1 to Audience Chamber (`BUILDING_GOV_TALL`), except `siege`.
for _, lane in ipairs({"moonshot", "tourist", "swing", "score"}) do
    gets({has = {PLAZA}, can = allT1}, {lane = lane, count = 8}, TALL)
end
gets({has = {PLAZA}, can = allT1}, {lane = "siege", count = 8}, CONQUEST)
gets({has = {PLAZA}, can = allT1}, {lane = "holy", count = 4}, TALL)

-- Tier mutual exclusion and prerequisite ordering: any built Tier N satisfies Tier N,
-- and missing Tier N never skips ahead to Tier N+1.
gets({has = {PLAZA}, built = {TALL}, can = {WIDE, SPIES}}, {lane = "moonshot"}, SPIES)
gets({has = {PLAZA}, built = {WIDE}, can = {CONQUEST, SPIES}}, {lane = "siege"}, SPIES)
gets({has = {PLAZA}, built = {WIDE, BIBLIO}, can = {SPIES, ROYAL}}, {lane = "moonshot"}, ROYAL)
gets({has = {PLAZA}, built = {WIDE, FAITH_GOV}, can = {CITYSTATES, ROYAL}}, {lane = "swing"}, ROYAL)
gets({has = {PLAZA}, built = {}, can = {SPIES, ROYAL, LIBRARY}}, {lane = "moonshot"}, LIBRARY)
gets({has = {PLAZA}, built = {WIDE}, can = {ROYAL, LIBRARY}}, {lane = "moonshot"}, LIBRARY)
-- Never re-order or cancel a Plaza building already under construction (even a non-preferred one).
for _, inProgress in ipairs({WIDE, TALL, CONQUEST, SPIES, ROYAL}) do
    gets({has = {PLAZA}, now = inProgress, can = {WIDE, SPIES, ROYAL, LIBRARY}}, {lane = "moonshot"}, nil)
end

-- Base Game (`RULESET_STANDARD`): `DISTRICT_GOVERNMENT` is absent -> graceful no-op, zero Lua errors.
local savedPlaza = info.Districts[PLAZA]
info.Districts[PLAZA] = nil
gets({can = {LIBRARY}, tiles = {1}}, {lane = "moonshot"}, LIBRARY)
gets({can = {CAMPUS}, tiles = {1, 2}}, {lane = "moonshot"}, CAMPUS .. " 2")
info.Districts[PLAZA] = savedPlaza
-- Rise & Fall (`RULESET_EXPANSION_1`): `BUILDING_QUEENS_BIBLIOTHEQUE` is absent -> falls back cleanly to SPIES.
local savedBiblio = info.Buildings[BIBLIO]
info.Buildings[BIBLIO] = nil
gets({has = {PLAZA}, built = {WIDE}, can = {SPIES, LIBRARY}}, {lane = "tourist"}, SPIES)
gets({has = {PLAZA}, built = {WIDE}, can = {SPIES, LIBRARY}}, {lane = "score"}, SPIES)
info.Buildings[BIBLIO] = savedBiblio


-- A rival that means to conquer trains a ram and two guns once it has four soldiers, for
-- without them Civ VI's own attack on a walled city hardly ever strikes.
local RAM, TOWER, CATAPULT, BOMBARD, FLAK = "UNIT_BATTERING_RAM", "UNIT_SIEGE_TOWER", "UNIT_CATAPULT", "UNIT_BOMBARD", "UNIT_ANTIAIR_GUN"
local function campaign(more)
    more = more or {}
    more.lane, more.job, more.army, more.war = more.lane or "siege", more.job or "SIEGE", more.army or 4, more.war or 2
    return more
end
local ready = {LIBRARY, RAM, CATAPULT, FLAK, "UNIT_BOMBER"}
gets({can = ready}, campaign(), RAM)
gets({can = {LIBRARY, RAM, TOWER, CATAPULT}}, campaign(), TOWER)
gets({can = {LIBRARY, CATAPULT, BOMBARD}}, campaign(), BOMBARD)
gets({can = {LIBRARY, FLAK, "UNIT_BOMBER"}}, campaign(), LIBRARY)
gets({can = ready}, campaign({guns = {RAM}}), CATAPULT)
gets({can = ready}, campaign({guns = {TOWER}}), CATAPULT)
gets({can = ready}, campaign({guns = {RAM, RAM, CATAPULT}}), CATAPULT)
gets({can = ready}, campaign({guns = {RAM, CATAPULT, BOMBARD}}), LIBRARY)
gets({can = ready}, campaign({guns = {CATAPULT, CATAPULT}}), RAM)
gets({can = {LIBRARY, CATAPULT}}, campaign({guns = {CATAPULT, CATAPULT}}), LIBRARY)
gets({can = ready}, campaign({guns = {FLAK, FLAK, "UNIT_BOMBER"}}), RAM)
gets({can = ready}, campaign({army = 3}), LIBRARY)
gets({can = ready}, campaign({army = 3, guns = {CATAPULT}}), LIBRARY)
gets({can = ready}, campaign({lane = "moonshot", job = "INDUSTRY"}), LIBRARY)
gets({can = ready}, campaign({support = "GUARD"}), nil)
-- What takes more than twelve turns is too dear.
gets({can = ready, price = 120, pace = 10}, campaign(), RAM)
gets({can = ready, price = 121, pace = 10}, campaign(), LIBRARY)
gets({can = ready, price = 200, pace = 10, done = {[CATAPULT] = 100}}, campaign(), CATAPULT)
-- Soldiers in training wait only where every city has one. Schools do not wait.
gets({now = "UNIT_WARRIOR", can = ready}, campaign({count = 4}), RAM)
gets({now = "UNIT_WARRIOR", can = ready}, campaign({count = 5}), nil)
gets({now = UNIVERSITY, can = ready}, campaign(), nil)
gets({now = WALLS, can = {RAM, CATAPULT}}, campaign(), RAM)
-- One order a turn, in the city that is done first, and what is under way counts.
crews = direct({{can = ready, pace = 8}, {can = ready, pace = 12}, {can = ready, pace = 9}}, campaign())
assert(crews[1] == LIBRARY and crews[2] == RAM and crews[3] == LIBRARY, "the fastest city")
crews = direct({{now = RAM}, {now = CATAPULT}, {can = ready}}, campaign())
assert(not crews[1] and not crews[2] and crews[3] == CATAPULT, "the second gun")
crews = direct({{now = RAM}, {now = CATAPULT}, {can = ready}}, campaign({guns = {CATAPULT}}))
assert(crews[3] == LIBRARY, "all there or under way")
-- In peace a soldier in training waits for a school, but not a siege unit it still needs.
local function peace(more) more = campaign(more); more.war = nil; return more end
gets({now = "UNIT_WARRIOR", can = {LIBRARY}}, peace(), LIBRARY)
gets({now = CATAPULT, can = ready}, peace(), nil)
gets({now = CATAPULT, can = ready}, peace({guns = {RAM, CATAPULT}}), nil)
gets({now = CATAPULT, can = ready}, peace({guns = {RAM, CATAPULT, BOMBARD}}), LIBRARY)
gets({now = CATAPULT, can = ready}, peace({lane = "moonshot", job = "INDUSTRY"}), LIBRARY)
-- A World Congress competition can win the game, other projects wait.
gets({now = "PROJECT_SEND_AID", can = {RAM, CATAPULT}}, campaign(), nil)
gets({now = "PROJECT_CARBON_RECAPTURE", can = {RAM, CATAPULT}}, campaign(), RAM)
print("ok: city orders")
