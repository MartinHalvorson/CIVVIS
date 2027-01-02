-- The research orders of the built subscriber Lua, with the players and game
-- events of workshop_rivals_test.lua. Run from the repository root under Lua 5.1.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"),
    "expected the Workshop game fixture before its first match")
file:close()
local world, constant, report = assert(loadstring(setup .. "\nreturn world, constant, report"))()

-- Exact Gathering Storm technology DAG (77 technologies, 95 static prereqs
-- from DebugGameplay.sqlite). Future Era technologies have no static prereqs;
-- live randomized edges are passed per test.
local specs = {
    {"POTTERY", 25, "ERA_ANCIENT", {}},
    {"ANIMAL_HUSBANDRY", 25, "ERA_ANCIENT", {}},
    {"MINING", 25, "ERA_ANCIENT", {}},
    {"SAILING", 50, "ERA_ANCIENT", {}},
    {"ASTROLOGY", 50, "ERA_ANCIENT", {}},
    {"IRRIGATION", 50, "ERA_ANCIENT", {"POTTERY"}},
    {"ARCHERY", 50, "ERA_ANCIENT", {"ANIMAL_HUSBANDRY"}},
    {"WRITING", 50, "ERA_ANCIENT", {"POTTERY"}},
    {"MASONRY", 80, "ERA_ANCIENT", {"MINING"}},
    {"BRONZE_WORKING", 80, "ERA_ANCIENT", {"MINING"}},
    {"THE_WHEEL", 80, "ERA_ANCIENT", {"MINING"}},
    {"CELESTIAL_NAVIGATION", 120, "ERA_CLASSICAL", {"ASTROLOGY", "SAILING"}},
    {"CURRENCY", 120, "ERA_CLASSICAL", {"WRITING"}},
    {"HORSEBACK_RIDING", 120, "ERA_CLASSICAL", {"ARCHERY"}},
    {"IRON_WORKING", 120, "ERA_CLASSICAL", {"BRONZE_WORKING"}},
    {"SHIPBUILDING", 200, "ERA_CLASSICAL", {"SAILING"}},
    {"MATHEMATICS", 200, "ERA_CLASSICAL", {"CURRENCY"}},
    {"CONSTRUCTION", 200, "ERA_CLASSICAL", {"HORSEBACK_RIDING", "MASONRY"}},
    {"ENGINEERING", 200, "ERA_CLASSICAL", {"THE_WHEEL"}},
    {"MILITARY_TACTICS", 300, "ERA_MEDIEVAL", {"MATHEMATICS"}},
    {"APPRENTICESHIP", 300, "ERA_MEDIEVAL", {"CURRENCY", "HORSEBACK_RIDING"}},
    {"MACHINERY", 300, "ERA_MEDIEVAL", {"ENGINEERING", "IRON_WORKING"}},
    {"EDUCATION", 390, "ERA_MEDIEVAL", {"APPRENTICESHIP", "MATHEMATICS"}},
    {"STIRRUPS", 390, "ERA_MEDIEVAL", {"APPRENTICESHIP", "HORSEBACK_RIDING"}},
    {"MILITARY_ENGINEERING", 390, "ERA_MEDIEVAL", {"CONSTRUCTION"}},
    {"CASTLES", 390, "ERA_MEDIEVAL", {"CONSTRUCTION"}},
    {"CARTOGRAPHY", 600, "ERA_RENAISSANCE", {"BUTTRESS"}},
    {"MASS_PRODUCTION", 600, "ERA_RENAISSANCE", {"BUTTRESS", "EDUCATION", "MILITARY_TACTICS"}},
    {"BANKING", 600, "ERA_RENAISSANCE", {"EDUCATION", "STIRRUPS"}},
    {"GUNPOWDER", 600, "ERA_RENAISSANCE", {"APPRENTICESHIP", "MILITARY_ENGINEERING", "STIRRUPS"}},
    {"PRINTING", 600, "ERA_RENAISSANCE", {"MACHINERY"}},
    {"SQUARE_RIGGING", 730, "ERA_RENAISSANCE", {"CARTOGRAPHY"}},
    {"ASTRONOMY", 730, "ERA_RENAISSANCE", {"EDUCATION"}},
    {"METAL_CASTING", 730, "ERA_RENAISSANCE", {"GUNPOWDER"}},
    {"SIEGE_TACTICS", 730, "ERA_RENAISSANCE", {"CASTLES"}},
    {"INDUSTRIALIZATION", 930, "ERA_INDUSTRIAL", {"MASS_PRODUCTION", "SQUARE_RIGGING"}},
    {"SCIENTIFIC_THEORY", 930, "ERA_INDUSTRIAL", {"ASTRONOMY", "BANKING"}},
    {"BALLISTICS", 930, "ERA_INDUSTRIAL", {"METAL_CASTING"}},
    {"MILITARY_SCIENCE", 930, "ERA_INDUSTRIAL", {"PRINTING", "SIEGE_TACTICS"}},
    {"STEAM_POWER", 1070, "ERA_INDUSTRIAL", {"INDUSTRIALIZATION"}},
    {"SANITATION", 1070, "ERA_INDUSTRIAL", {"SCIENTIFIC_THEORY"}},
    {"ECONOMICS", 1070, "ERA_INDUSTRIAL", {"METAL_CASTING", "SCIENTIFIC_THEORY"}},
    {"RIFLING", 1070, "ERA_INDUSTRIAL", {"BALLISTICS", "MILITARY_SCIENCE"}},
    {"FLIGHT", 1250, "ERA_MODERN", {"INDUSTRIALIZATION", "SCIENTIFIC_THEORY"}},
    {"REPLACEABLE_PARTS", 1250, "ERA_MODERN", {"ECONOMICS"}},
    {"STEEL", 1250, "ERA_MODERN", {"RIFLING"}},
    {"ELECTRICITY", 1370, "ERA_MODERN", {"STEAM_POWER"}},
    {"RADIO", 1370, "ERA_MODERN", {"FLIGHT", "STEAM_POWER"}},
    {"CHEMISTRY", 1370, "ERA_MODERN", {"REPLACEABLE_PARTS", "SANITATION"}},
    {"COMBUSTION", 1370, "ERA_MODERN", {"REFINING", "STEEL"}},
    {"ADVANCED_FLIGHT", 1480, "ERA_ATOMIC", {"RADIO"}},
    {"ROCKETRY", 1480, "ERA_ATOMIC", {"CHEMISTRY", "RADIO"}},
    {"ADVANCED_BALLISTICS", 1480, "ERA_ATOMIC", {"REPLACEABLE_PARTS", "STEEL"}},
    {"COMBINED_ARMS", 1480, "ERA_ATOMIC", {"COMBUSTION", "STEEL"}},
    {"PLASTICS", 1480, "ERA_ATOMIC", {"COMBUSTION"}},
    {"COMPUTERS", 1660, "ERA_ATOMIC", {"ELECTRICITY", "RADIO"}},
    {"NUCLEAR_FISSION", 1660, "ERA_ATOMIC", {"ADVANCED_BALLISTICS", "COMBINED_ARMS"}},
    {"SYNTHETIC_MATERIALS", 1660, "ERA_ATOMIC", {"PLASTICS"}},
    {"TELECOMMUNICATIONS", 1850, "ERA_INFORMATION", {"COMPUTERS"}},
    {"SATELLITES", 1850, "ERA_INFORMATION", {"ADVANCED_FLIGHT", "ROCKETRY"}},
    {"GUIDANCE_SYSTEMS", 1850, "ERA_INFORMATION", {"ADVANCED_BALLISTICS", "ROCKETRY"}},
    {"LASERS", 1850, "ERA_INFORMATION", {"NUCLEAR_FISSION"}},
    {"COMPOSITES", 1850, "ERA_INFORMATION", {"SYNTHETIC_MATERIALS"}},
    {"STEALTH_TECHNOLOGY", 1850, "ERA_INFORMATION", {"SYNTHETIC_MATERIALS"}},
    {"ROBOTICS", 2155, "ERA_INFORMATION", {"COMPUTERS", "GUIDANCE_SYSTEMS", "LASERS", "SATELLITES"}},
    {"NANOTECHNOLOGY", 2155, "ERA_INFORMATION", {"COMPOSITES"}},
    {"NUCLEAR_FUSION", 2155, "ERA_INFORMATION", {"LASERS"}},
    {"BUTTRESS", 300, "ERA_MEDIEVAL", {"MATHEMATICS", "SHIPBUILDING"}},
    {"REFINING", 1250, "ERA_MODERN", {"RIFLING"}},
    {"SEASTEADS", 2200, "ERA_FUTURE", {}},
    {"ADVANCED_AI", 2200, "ERA_FUTURE", {}},
    {"ADVANCED_POWER_CELLS", 2200, "ERA_FUTURE", {}},
    {"CYBERNETICS", 2200, "ERA_FUTURE", {}},
    {"SMART_MATERIALS", 2200, "ERA_FUTURE", {}},
    {"PREDICTIVE_SYSTEMS", 2200, "ERA_FUTURE", {}},
    {"OFFWORLD_MISSION", 2500, "ERA_FUTURE", {}},
    {"FUTURE_TECH", 2600, "ERA_FUTURE", {}, true},
}

local ID, NAME, COST, BEFORE = {}, {}, {}, {}
local TOTAL_ALL, TOTAL_STATIC = 0, 0
for index, spec in ipairs(specs) do
    ID[spec[1]], NAME[index], COST[index] = index, spec[1], spec[2]
    TOTAL_ALL = TOTAL_ALL + spec[2]
    if spec[3] ~= "ERA_FUTURE" then TOTAL_STATIC = TOTAL_STATIC + spec[2] end
end
for index, spec in ipairs(specs) do
    BEFORE[index] = {}
    for _, pre in ipairs(spec[4]) do
        BEFORE[index][#BEFORE[index] + 1] = assert(ID[pre], pre)
    end
end
assert(#specs == 77 and TOTAL_ALL == 77250 and TOTAL_STATIC == 58950)

local GS_ONLY = {
    [ID.BUTTRESS] = true,
    [ID.REFINING] = true,
    [ID.SEASTEADS] = true,
    [ID.ADVANCED_AI] = true,
    [ID.ADVANCED_POWER_CELLS] = true,
    [ID.CYBERNETICS] = true,
    [ID.SMART_MATERIALS] = true,
    [ID.PREDICTIVE_SYSTEMS] = true,
    [ID.OFFWORLD_MISSION] = true,
}

-- The live tree names a technology by hash (Civilopedia, TechTree.lua), so a
-- hash taken for an index finds nothing here either.
local function hash(index) return -1000003 * index end
local function hashes(list)
    local out = {}
    for i, index in ipairs(list or {}) do out[i] = hash(index) end
    return out
end

local function buildTree(info, options)
    local rows, prereqs, nodes = {}, {}, {}
    local baseOnly = options.baseOnly == true
    local extra = options.futurePrereqs or {}
    local baseSwap = {[ID.BUTTRESS] = ID.SHIPBUILDING, [ID.REFINING] = ID.RIFLING}
    for index, spec in ipairs(specs) do
        if not (baseOnly and GS_ONLY[index]) then
            local row = {
                Index = index,
                TechnologyType = "TECH_" .. spec[1],
                Cost = spec[2],
                EraType = spec[3],
                Repeatable = spec[5] == true,
            }
            rows[index], rows[row.TechnologyType], rows[hash(index)] = row, row, row
            local liveBefore = extra[index] or BEFORE[index]
            local mapped = {}
            for _, pre in ipairs(liveBefore) do
                local resolved = baseOnly and baseSwap[pre] or pre
                if not (baseOnly and GS_ONLY[resolved]) then mapped[#mapped + 1] = resolved end
            end
            nodes[#nodes + 1] = {TechType = hash(index), PrereqTechTypes = hashes(mapped)}
            if spec[3] ~= "ERA_FUTURE" then
                for _, pre in ipairs(mapped) do
                    prereqs[#prereqs + 1] = {Technology = row.TechnologyType, PrereqTech = "TECH_" .. NAME[pre]}
                end
            end
        end
    end
    local function each(list) return function() local i = 0 return function() i = i + 1 return list[i] end end end
    info.Technologies = setmetatable({}, {__index = rows, __call = each(rows)})
    if not options.missingPrereqs then info.TechnologyPrereqs = each(prereqs) end
    return nodes
end

-- What the first technologies are chosen by: the rival's own land. `land` lists its tiles, {resource=, feature=, hills=, owner=,
-- improved=, district=}, round one city; none unless the test says so.
local function each(list) return function() local i = 0 return function() i = i + 1 return list[i] end end end
local function named(key, list)
    local out = {}
    for i, row in ipairs(list) do row.Index = i - 1 out[i - 1], out[row[key]] = row, row end
    return setmetatable(out, {__call = each(list)})
end
local function ground(h, land, seat)
    h.info.Improvements = named("ImprovementType", {{ImprovementType = "IMPROVEMENT_FARM"}, {ImprovementType = "IMPROVEMENT_MINE", PrereqTech = "TECH_MINING"},
        {ImprovementType = "IMPROVEMENT_PASTURE", PrereqTech = "TECH_ANIMAL_HUSBANDRY"}, {ImprovementType = "IMPROVEMENT_PLANTATION", PrereqTech = "TECH_IRRIGATION"},
        {ImprovementType = "IMPROVEMENT_LUMBER_MILL", PrereqTech = "TECH_CONSTRUCTION"}, {ImprovementType = "IMPROVEMENT_OIL_WELL", PrereqTech = "TECH_STEEL"},
        {ImprovementType = "IMPROVEMENT_HACIENDA", PrereqTech = "TECH_POTTERY", TraitType = "TRAIT_HACIENDA"}})
    h.info.Improvement_ValidFeatures = each({{ImprovementType = "IMPROVEMENT_LUMBER_MILL", FeatureType = "FEATURE_FOREST"},
        {ImprovementType = "IMPROVEMENT_LUMBER_MILL", FeatureType = "FEATURE_JUNGLE", PrereqCivic = "CIVIC_MERCANTILISM"}})
    h.info.Improvement_ValidResources = each({{ImprovementType = "IMPROVEMENT_PASTURE", ResourceType = "RESOURCE_SHEEP"},
        {ImprovementType = "IMPROVEMENT_PLANTATION", ResourceType = "RESOURCE_WINE"}, {ImprovementType = "IMPROVEMENT_HACIENDA", ResourceType = "RESOURCE_WINE"},
        {ImprovementType = "IMPROVEMENT_MINE", ResourceType = "RESOURCE_IRON"}, {ImprovementType = "IMPROVEMENT_OIL_WELL", ResourceType = "RESOURCE_OIL"}})
    h.info.Resources = named("ResourceType", {{ResourceType = "RESOURCE_SHEEP", ResourceClassType = "RESOURCECLASS_BONUS"},
        {ResourceType = "RESOURCE_WINE", ResourceClassType = "RESOURCECLASS_LUXURY"},
        {ResourceType = "RESOURCE_IRON", ResourceClassType = "RESOURCECLASS_STRATEGIC", PrereqTech = "TECH_BRONZE_WORKING"},
        {ResourceType = "RESOURCE_OIL", ResourceClassType = "RESOURCECLASS_STRATEGIC", PrereqTech = "TECH_STEEL"}})
    h.info.Features = named("FeatureType", {{FeatureType = "FEATURE_FOREST"}, {FeatureType = "FEATURE_JUNGLE"}})
    local plots = {}
    for i, tile in ipairs(land or {}) do
        plots[i] = {GetIndex = constant(i), GetOwner = constant(tile.owner or seat), IsHills = constant(tile.hills == true),
            GetResourceType = constant(tile.resource and h.info.Resources["RESOURCE_" .. tile.resource].Index or -1),
            GetFeatureType = constant(tile.feature and h.info.Features["FEATURE_" .. tile.feature].Index or -1),
            GetImprovementType = constant(tile.improved and 0 or -1), GetDistrictType = constant(tile.district and 0 or -1)}
    end
    h.env.Map.GetPlotXYWithRangeCheck = function(_, _, dx, dy, reach)
        assert(reach == 3)
        return plots[(dx + 3) * 7 + dy + 4]
    end
    if land then
        h:addCity(0)
        for _, city in h.players[seat]:GetCities():Members() do city.GetX, city.GetY = constant(0), constant(0) end
    end
end

local function closure(targets)
    local has = {}
    local function add(i)
        if has[i] then return end
        has[i] = true
        for _, pre in ipairs(BEFORE[i]) do add(pre) end
    end
    for _, t in ipairs(targets) do add(t) end
    return has
end

local function turnGS(now, has, options)
    options = options or {}
    local h = world(options.mode or "moonshot")
    if options.coast then h:addCity() end
    if options.allMet then for id = 0, 5 do h.p.met[id] = true end end
    h.env.GlobalParameters.DIPLOMATIC_VICTORY_POINTS_REQUIRED = options.goal
    if type(options.off) == "string" then
        h.off[options.off] = true
    elseif type(options.off) == "table" then
        for _, key in ipairs(options.off) do h.off[key] = true end
    end
    if options.founded then
        h.faiths = {{Religion = 1, Founder = options.seat or 1}}
    end
    if options.full then
        h.env.ExposedMembers.CivvisRivalsObserve = function(id, religion)
            local seen = h.observe(id, religion)
            seen.places = 0
            return seen
        end
    end
    if options.dvp then
        h.players[options.seat or 1].stats.GetDiplomaticVictoryPoints = constant(options.dvp)
    end
    if options.shuffled ~= nil then
        local get = h.env.GameConfiguration.GetValue
        h.env.GameConfiguration.GetValue = function(key)
            if key == "GAMEMODE_TREE_RANDOMIZER" then return options.shuffled end
            return get(key)
        end
    end
    if options.capability ~= nil then
        h.env.GameCapabilities = {HasCapability = function(cap)
            return cap == "CAPABILITY_TREE_RANDOMIZER" and options.capability == true
        end}
    end
    if options.speedCost ~= nil then
        h.info.GameSpeeds[1].CostMultiplier = options.speedCost
    end
    for key, tech in pairs(options.modules or {}) do
        h.info.Projects[key] = {PrereqTech = tech}
    end
    local nodes = buildTree(h.info, options)
    ground(h, options.land, options.seat or 1)
    local extra = options.futurePrereqs or {}
    local baseOnly = options.baseOnly == true
    local baseSwap = {[ID.BUTTRESS] = ID.SHIPBUILDING, [ID.REFINING] = ID.RIFLING}
    local own = {}
    for k, v in pairs(has or {}) do own[k] = v end
    local techs = {now = now, has = own, orders = 0}
    local function prereqsOf(i)
        local list = extra[i] or BEFORE[i] or {}
        if not baseOnly then return list end
        local out = {}
        for _, pre in ipairs(list) do out[#out + 1] = baseSwap[pre] or pre end
        return out
    end
    function techs:HasTech(i) return self.has[i] == true end
    function techs:GetScienceYield() return options.science or 0 end
    function techs:GetResearchCost(i) return COST[i] end
    -- In the game a boost counts as progress: about three eighths of the price (Online, December 2026).
    function techs:GetResearchProgress(i)
        return ((options.progress or {})[i] or 0) + ((options.boosted or {})[i] and 0.375 * self:GetResearchCost(i) or 0)
    end
    if options.boosted then function techs:HasBoostBeenTriggered(i) return options.boosted[i] == true end end
    function techs:GetResearchingTech() return self.now end
    function techs:CanResearch(i)
        if options.blocked and options.blocked[i] then return false end
        if specs[i][3] == "ERA_FUTURE" and not extra[i] then return false end
        for _, pre in ipairs(prereqsOf(i)) do if not self.has[pre] then return false end end
        return not self.has[i]
    end
    function techs:SetResearchingTech(i)
        assert(self:CanResearch(i), "an order the game would not allow: " .. tostring(NAME[i]))
        assert(not self:HasTech(i), "already researched: " .. tostring(NAME[i]))
        self.now, self.orders = i, self.orders + 1
    end
    if options.missing then techs[options.missing] = nil end
    local seat = options.seat or 1
    if options.missingTechs then
        h.players[seat].tech = nil
    else
        h.players[seat].tech = techs
    end
    if options.interface then
        -- With `late` the interface has not heard yet of the technologies finished this turn.
        local late = options.late or {}
        local seen = setmetatable({IsTechRevealed = function(_, i)
            if specs[i][3] ~= "ERA_FUTURE" then return true end
            for _, pre in ipairs(prereqsOf(i)) do if techs.has[pre] and not late[pre] then return true end end
            return false
        end, HasTech = function(_, i) return techs.has[i] == true and not late[i] end}, {__index = techs})
        local env = setmetatable({
            Players = {[seat] = {GetTechs = constant(seen)}},
            GameInfo = h.info,
            Game = {GetTechs = constant({GetActiveTechNodes = constant(nodes)})},
        }, {__index = h.env})
        local text = assert(report:match("(local function search%(has, needs.-\nlocal function beyond%(id, known%).-\nend\n)"))
        local run = assert(loadstring(text .. "return beyond"))
        setfenv(run, env)
        h.env.ExposedMembers.CivvisRivalsBeyond = options.interface == true and run() or options.interface
    end
    -- What its cities are earning a boost for right now (Cities.lua, boostsUnderWay).
    if options.earning then
        h.env.ExposedMembers.CivvisRivalsEarning = function(id)
            assert(id == seat)
            local list = {}
            for _, name in ipairs(options.earning) do list[ID[name]] = true end
            return list
        end
    end
    h:load()
    h:start(seat)
    return techs, h
end

-- Helper: replay a full lane from starting techs until steering stops.
-- Because `ancientOpening` covers every tech under `expensiveTech` (120) on
-- any lane, leaving `t.now = -1` (idle) asks `Research.lua` for every single
-- remaining tech on the lane in exact order and stops once the lane completes.
local function traceLane(mode, startHas, options)
    options = options or {}
    options.mode = mode
    local t, h = turnGS(-1, startHas or {}, options)
    local picked, guard = {}, 0
    while guard < 90 do
        guard = guard + 1
        if t.now == -1 or t.has[t.now] then
            t.now = -1
            h.turn = h.turn + 1
            h:start(1)
            if t.now == -1 then break end
        end
        picked[#picked + 1] = NAME[t.now]
        t.has[t.now] = true
    end
    local spent = 0
    for i = 1, #specs do if t.has[i] then spent = spent + COST[i] end end
    return picked, t, spent
end

-- =========================================================================
-- Part 1: Compact-tree unit tests (moonshot, Base/XP1 Mars modules, pastMars)
-- =========================================================================
do
    local names = {"MINING", "ASTROLOGY", "FLIGHT", "ROCKETRY", "LASERS", "NANOTECHNOLOGY", "SATELLITES",
        "ROBOTICS", "STEALTH_TECHNOLOGY", "NUCLEAR_FUSION", "SEASTEADS", "SMART_MATERIALS", "CYBERNETICS", "OFFWORLD_MISSION"}
    local costs = {50, 50, 1200, 1480, 1850, 1900, 1850, 1875, 1900, 1900, 2300, 2200, 2200, 2500}
    local MINING, ASTROLOGY, FLIGHT, ROCKETRY, LASERS, NANO, SATELLITES = 1, 2, 3, 4, 5, 6, 7
    local ROBOTICS, STEALTH, FUSION, SEASTEADS, SMART, CYBER, OFFWORLD = 8, 9, 10, 11, 12, 13, 14
    local before = {[FLIGHT] = {MINING}, [ROCKETRY] = {FLIGHT}, [LASERS] = {MINING}, [NANO] = {ROCKETRY}, [SATELLITES] = {MINING},
        [ROBOTICS] = {MINING}, [STEALTH] = {MINING}, [FUSION] = {LASERS},
        [SEASTEADS] = {STEALTH}, [SMART] = {SEASTEADS, LASERS}, [CYBER] = {NANO}, [OFFWORLD] = {SMART}}
    local function tree(info)
        local rows, prereqs, nodes = {}, {}, {}
        for index, name in ipairs(names) do
            local row = {Index = index, TechnologyType = "TECH_" .. name, Cost = costs[index],
                EraType = index >= SEASTEADS and "ERA_FUTURE" or index >= LASERS and "ERA_INFORMATION" or "ERA_ATOMIC"}
            rows[index], rows[row.TechnologyType], rows[hash(index)] = row, row, row
            nodes[index] = {TechType = hash(index), PrereqTechTypes = hashes(before[index])}
            for _, prereq in ipairs(index < SEASTEADS and before[index] or {}) do
                prereqs[#prereqs + 1] = {Technology = row.TechnologyType, PrereqTech = "TECH_" .. names[prereq]}
            end
        end
        local function each(list) return function() local i = 0 return function() i = i + 1 return list[i] end end end
        info.Technologies = setmetatable({}, {__index = rows, __call = each(rows)})
        info.TechnologyPrereqs = each(prereqs)
        return nodes
    end
    local function upTo(last, lasers)
        local has = {}
        for i = 1, last do has[i] = i ~= LASERS or lasers == true end
        has[SATELLITES] = last >= NANO
        return has
    end
    local function turn(now, has, options)
        options = options or {}
        local h = world(options.mode or "moonshot")
        if options.off then h.off[options.off] = true end
        if options.shuffled ~= nil then
            local get = h.env.GameConfiguration.GetValue
            h.env.GameConfiguration.GetValue = function(key)
                if key == "GAMEMODE_TREE_RANDOMIZER" then return options.shuffled end
                return get(key)
            end
        end
        if options.capability ~= nil then
        h.env.GameCapabilities = {HasCapability = function(cap)
            return cap == "CAPABILITY_TREE_RANDOMIZER" and options.capability == true
        end}
    end
    if options.speedCost ~= nil then
        h.info.GameSpeeds[1].CostMultiplier = options.speedCost
    end
    for key, tech in pairs(options.modules or {}) do h.info.Projects[key] = {PrereqTech = tech} end
        local nodes = tree(h.info)
        ground(h, nil, options.seat or 1)
        local techs = {now = now, has = has, orders = 0}
        function techs:HasTech(i) return self.has[i] == true end
        function techs:GetResearchCost(i) return costs[i] end
        function techs:GetResearchProgress() return 0 end
        function techs:GetResearchingTech() return self.now end
        function techs:CanResearch(i)
            for _, prereq in ipairs(before[i] or {}) do if not self.has[prereq] then return false end end
            return not self.has[i]
        end
        function techs:SetResearchingTech(i)
            assert(self:CanResearch(i), "an order the game would not allow: " .. names[i])
            self.now, self.orders = i, self.orders + 1
        end
        if options.missing then techs[options.missing] = nil end
        local seat = options.seat or 1
        h.players[seat].tech = techs
        if options.interface then
            local seen = setmetatable({IsTechRevealed = function(_, i)
                for _, prereq in ipairs(before[i]) do if techs.has[prereq] then return true end end
                return i < SEASTEADS
            end}, {__index = techs})
            local env = setmetatable({Players = {[seat] = {GetTechs = constant(seen)}},
                GameInfo = h.info, Game = {GetTechs = constant({GetActiveTechNodes = constant(nodes)})}}, {__index = h.env})
            local text = assert(report:match("(local function search%(has, needs.-\nlocal function beyond%(id, known%).-\nend\n)"))
            local run = assert(loadstring(text .. "return beyond"))
            setfenv(run, env)
            h.env.ExposedMembers.CivvisRivalsBeyond = options.interface == true and run() or options.interface
        end
        h:load()
        h:start(seat)
        return techs, h
    end

    local techs, h = turn(LASERS, {true})
    assert(techs.now == FLIGHT, "off Lasers, onto the cheapest that a launch needs")
    h.turn = h.turn + 1
    h:start(1)
    assert(techs.orders == 1, "an order that stands is not given twice")
    techs.has[FLIGHT], techs.now, h.turn = true, -1, h.turn + 1
    h:start(1)
    assert(techs.now == ROCKETRY, "an idle rival gets the next one")
    assert(turn(ASTROLOGY, {true}).now == FLIGHT, "a cheap technology off the way waits too")
    assert(turn(-1, {}).now == MINING, "and a cheap one on the way is ordered")
    assert(turn(ROCKETRY, upTo(FLIGHT)).orders == 0, "one the next launch needs is left alone")
    assert(turn(SATELLITES, upTo(FLIGHT)).now == ROCKETRY, "Rocketry first: the spaceport takes longest")
    assert(turn(NANO, upTo(ROCKETRY)).now == SATELLITES, "then the Moon, then Mars")
    assert(turn(LASERS, {}).now == MINING, "off an expensive one even when the next step is cheap")
    assert(turn(LASERS, {true}, {seat = 0}).orders == 0, "never for a person")
    assert(turn(LASERS, {true}, {seat = 6}).orders == 0, "never for a city-state")
    for _, call in ipairs({"HasTech", "CanResearch", "GetResearchingTech", "SetResearchingTech"}) do
        assert(turn(LASERS, {true}, {missing = call}).orders == 0, "without " .. call .. " nothing is ordered")
    end
    for _, on in ipairs({true, 1, "1", "true"}) do
        assert(turn(LASERS, {true}, {shuffled = on}).orders == 0, "a shuffled tree is left to the AI")
    end
    for _, off in ipairs({false, 0, "0"}) do assert(turn(LASERS, {true}, {shuffled = off}).orders == 1, "the ordinary tree") end

    -- In the base game and Rise and Fall, all three modules follow the Moon.
    local earlier = {modules = {
        PROJECT_LAUNCH_MARS_HABITATION = "TECH_ROBOTICS",
        PROJECT_LAUNCH_MARS_REACTOR = "TECH_NUCLEAR_FUSION",
        PROJECT_LAUNCH_MARS_HYDROPONICS = "TECH_NANOTECHNOLOGY",
    }}
    local moon = upTo(ROCKETRY)
    moon[SATELLITES] = true
    assert(turn(ROBOTICS, moon).now == NANO, "Gathering Storm only needs Nanotechnology for Mars")
    assert(turn(ROBOTICS, moon, earlier).orders == 0, "keep researching the habitation module")
    assert(turn(LASERS, moon, earlier).orders == 0, "keep the prerequisite for the reactor")
    local modules = upTo(NANO)
    assert(turn(-1, modules, earlier).now == LASERS, "the reactor needs Lasers before Nuclear Fusion")
    modules[LASERS] = true
    assert(turn(-1, modules, earlier).now == ROBOTICS, "the cheaper module comes first")
    modules[ROBOTICS] = true
    assert(turn(-1, modules, earlier).now == FUSION, "finish the last missing module")
    modules[FUSION] = true
    assert(turn(-1, modules, earlier).orders == 0, "do not order research after all three modules")

    -- Past Mars for moonshot.
    techs, h = turn(CYBER, upTo(NANO), {interface = true})
    assert(techs.now == CYBER, "Smart Materials is hidden, and what is in sight of the Future Era may uncover it")
    for _, step in ipairs({{LASERS, "nothing more is in sight: the way to Nuclear Fusion"},
        {FUSION, "Smart Materials is in sight, but Seasteads before it is not: that it leads through Stealth is not known"},
        {ROBOTICS, "then Robotics"}, {STEALTH, "then the rest of the Information Era"}, {SEASTEADS, "this game's own way there"},
        {SMART, "the exoplanet expedition"}, {OFFWORLD, "then the laser stations"}}) do
        techs.has[techs.now], techs.now, h.turn = true, CYBER, h.turn + 1
        h:start(1)
        assert(techs.now == step[1], step[2] .. ", not " .. names[techs.now])
    end
    techs.has[OFFWORLD], techs.now, h.turn = true, CYBER, h.turn + 1
    h:start(1)
    assert(techs.now == CYBER, "past the last launch it is left alone")
    assert(turn(CYBER, upTo(SEASTEADS, true)).orders == 0, "without the interface nothing past Mars is ordered")
    assert(turn(CYBER, upTo(SEASTEADS, true), {interface = function() return {} end}).orders == 0, "nor when it has no answer")
end

-- =========================================================================
-- Part 2: Full 77-tech Gathering Storm DAG replays across all six lanes
-- =========================================================================
local function indexMap(list)
    local m = {}
    for i, name in ipairs(list) do m[name] = i end
    return m
end

-- Seed with the three 25-cost + Sailing/Writing/Archery/Masonry/Bronze/Wheel Ancient techs
-- so traceLane steps cleanly past the cheap opening floor (120).
local ancientOpening = closure({ID.SAILING, ID.WRITING, ID.ARCHERY, ID.MASONRY, ID.BRONZE_WORKING, ID.THE_WHEEL})

do
    local industry = indexMap(traceLane("foundry", ancientOpening))
    assert(industry.CONSTRUCTION < industry.APPRENTICESHIP and industry.APPRENTICESHIP < industry.EDUCATION
        and industry.EDUCATION < industry.INDUSTRIALIZATION and not industry.ROCKETRY)
end

-- 2a. Moonshot (Science): Shipbuilding -> Education -> Machinery -> Chemistry -> Rocketry -> Satellites -> Nanotechnology.
local moonOrder, moonT, moonSpent = traceLane("moonshot", ancientOpening)
local moonIdx = indexMap(moonOrder)
assert(moonIdx.EDUCATION < moonIdx.SHIPBUILDING, "moonshot: schools before ships while there is land for a city")
assert(moonIdx.EDUCATION < moonIdx.MACHINERY, "moonshot: Education before Machinery")
assert(moonIdx.MACHINERY < moonIdx.CHEMISTRY, "moonshot: Machinery before Chemistry")
assert(moonIdx.CHEMISTRY < moonIdx.ROCKETRY, "moonshot: Chemistry before Rocketry")
assert(moonIdx.ROCKETRY < moonIdx.SATELLITES, "moonshot: Rocketry before Satellites")
assert(moonIdx.SATELLITES < moonIdx.NANOTECHNOLOGY, "moonshot: Satellites before Nanotechnology")
assert(not moonT.has[ID.ASTROLOGY] and not moonT.has[ID.CELESTIAL_NAVIGATION]
    and not moonT.has[ID.COMPUTERS] and not moonT.has[ID.TELECOMMUNICATIONS]
    and not moonT.has[ID.STEALTH_TECHNOLOGY] and not moonT.has[ID.LASERS],
    "moonshot skips off-path religious, culture, naval and stealth branches")
assert(moonSpent == 39370, "moonshot GS static cost expected 39370, got " .. moonSpent)

-- Smart Materials and Offworld Mission draw their own prerequisites. A space
-- rival with one of those targets still hidden should try the technologies
-- that can lead into the Future Era before finishing the rest of the tree.
do
    local ready = closure({ID.NANOTECHNOLOGY, ID.ROBOTICS, ID.MACHINERY})
    local options = {interface = true, futurePrereqs = {
        [ID.SMART_MATERIALS] = {ID.NUCLEAR_FUSION},
        [ID.OFFWORLD_MISSION] = {ID.SMART_MATERIALS},
    }}
    for _, side in ipairs({ID.STEALTH_TECHNOLOGY, ID.TELECOMMUNICATIONS}) do
        local t, h = turnGS(side, ready, options)
        assert(t.now == ID.NUCLEAR_FUSION, "hidden Smart Materials: try Nuclear Fusion before " .. NAME[side])
        for _, nextTech in ipairs({ID.SMART_MATERIALS, ID.OFFWORLD_MISSION}) do
            t.has[t.now], t.now, h.turn = true, side, h.turn + 1
            h:start(1)
            assert(t.now == nextTech, "follow the revealed launch path")
        end
        t.has[t.now], t.now, h.turn = true, side, h.turn + 1
        h:start(1)
        assert(t.now == side and t.orders == 3, "give research back after Offworld Mission")
    end

    local flight = closure({ID.NANOTECHNOLOGY, ID.SATELLITES, ID.NUCLEAR_FUSION,
        ID.GUIDANCE_SYSTEMS, ID.COMPUTERS, ID.MACHINERY})
    flight[ID.SMART_MATERIALS] = true
    assert(turnGS(ID.STEALTH_TECHNOLOGY, flight, {interface = true, futurePrereqs = {
        [ID.OFFWORLD_MISSION] = {ID.ROBOTICS},
    }}).now == ID.ROBOTICS, "hidden Offworld Mission: try Robotics first")

    -- A visible Offworld Mission can still have a hidden prerequisite. Here
    -- Smart Materials reveals the goal, but Seasteads has yet to reveal
    -- Advanced Power Cells. Cybernetics is already a known, legal step.
    local partial = {interface = true, futurePrereqs = {
        [ID.CYBERNETICS] = {ID.NANOTECHNOLOGY},
        [ID.SEASTEADS] = {ID.SMART_MATERIALS},
        [ID.ADVANCED_POWER_CELLS] = {ID.SEASTEADS},
        [ID.OFFWORLD_MISSION] = {ID.SMART_MATERIALS, ID.CYBERNETICS, ID.ADVANCED_POWER_CELLS},
        [ID.FUTURE_TECH] = {ID.NANOTECHNOLOGY},
    }}
    local laser, game = turnGS(ID.STEALTH_TECHNOLOGY, flight, partial)
    for _, expected in ipairs({ID.CYBERNETICS, ID.SEASTEADS, ID.ADVANCED_POWER_CELLS, ID.OFFWORLD_MISSION}) do
        assert(laser.now == expected, "Offworld Mission: expected " .. NAME[expected] .. ", got " .. NAME[laser.now])
        laser.has[expected], laser.now, game.turn = true, ID.STEALTH_TECHNOLOGY, game.turn + 1
        game:start(1)
    end
    assert(laser.orders == 4, "stop after Offworld Mission")
    partial.blocked = {[ID.CYBERNETICS] = true, [ID.SEASTEADS] = true}
    assert(turnGS(ID.STEALTH_TECHNOLOGY, flight, partial).now == ID.ROBOTICS,
        "when all the visible Future choices are blocked, keep the Information Era route")

    local hidden = {interface = true, futurePrereqs = {
        [ID.CYBERNETICS] = {ID.NANOTECHNOLOGY},
        [ID.OFFWORLD_MISSION] = {ID.CYBERNETICS},
    }}
    assert(turnGS(ID.STEALTH_TECHNOLOGY, flight, hidden).now == ID.CYBERNETICS,
        "after Smart Materials try an available Future technology while Offworld Mission is hidden")
    -- Before Smart Materials an open Future technology comes first too: over the 48 trees we recorded that took 7,100
    -- Science to Smart Materials, and the Information Era first 7,600.
    hidden.futurePrereqs[ID.SMART_MATERIALS] = {ID.NUCLEAR_FUSION}
    local way, watch = turnGS(ID.STEALTH_TECHNOLOGY, ready, hidden)
    for _, expected in ipairs({ID.CYBERNETICS, ID.NUCLEAR_FUSION, ID.SMART_MATERIALS}) do
        assert(way.now == expected, "Smart Materials: expected " .. NAME[expected] .. ", got " .. NAME[way.now])
        way.has[expected], way.now, watch.turn = true, ID.STEALTH_TECHNOLOGY, watch.turn + 1
        watch:start(1)
    end

    -- A different draw, a modded tree or a blocked choice can still need either branch.
    local shown = {interface = true, futurePrereqs = {
        [ID.SMART_MATERIALS] = {ID.NANOTECHNOLOGY, ID.STEALTH_TECHNOLOGY, ID.NUCLEAR_FUSION},
    }}
    assert(turnGS(ID.STEALTH_TECHNOLOGY, ready, shown).orders == 0, "keep an actual revealed prerequisite")
    options.blocked = {[ID.NUCLEAR_FUSION] = true}
    assert(turnGS(ID.TELECOMMUNICATIONS, ready, options).orders == 0, "keep the fallback when no preferred choice is legal")
    ready[ID.NUCLEAR_FUSION] = true
    local step = {interface = true, futurePrereqs = {
        [ID.CYBERNETICS] = {ID.NANOTECHNOLOGY},
        [ID.SMART_MATERIALS] = {ID.CYBERNETICS},
        [ID.FUTURE_TECH] = {ID.NANOTECHNOLOGY},
    }}
    local t, h = turnGS(ID.TELECOMMUNICATIONS, ready, step)
    assert(t.now == ID.CYBERNETICS, "a revealed Future Era technology can uncover Smart Materials")
    t.has[t.now], t.now, h.turn = true, ID.TELECOMMUNICATIONS, h.turn + 1
    h:start(1)
    assert(t.now == ID.SMART_MATERIALS, "take Smart Materials as soon as Cybernetics uncovers it")

    ready[ID.STEALTH_TECHNOLOGY], ready[ID.ASTROLOGY] = true, true
    step.futurePrereqs[ID.SMART_MATERIALS] = {ID.TELECOMMUNICATIONS}
    step.blocked = {[ID.CYBERNETICS] = true}
    assert(turnGS(ID.CELESTIAL_NAVIGATION, ready, step).now == ID.TELECOMMUNICATIONS,
        "a blocked technology and repeatable Future Tech cannot crowd out the remaining branch")
end

-- 2b. Tourist (Culture): Shipbuilding -> Education -> Printing -> Flight -> Radio -> Computers.
local tourOrder, tourT, tourSpent = traceLane("tourist", ancientOpening)
local tourIdx = indexMap(tourOrder)
assert(tourIdx.EDUCATION < tourIdx.SHIPBUILDING, "tourist: schools before ships while there is land for a city")
assert(tourIdx.EDUCATION < tourIdx.PRINTING, "tourist: Education before Printing")
assert(tourIdx.MACHINERY < tourIdx.PRINTING, "tourist: Machinery (Crossbowmen) pulled in for Printing")
assert(tourIdx.PRINTING < tourIdx.FLIGHT, "tourist: Printing before Flight")
assert(tourIdx.FLIGHT < tourIdx.RADIO, "tourist: Flight before Radio")
assert(tourIdx.RADIO < tourIdx.COMPUTERS, "tourist: Radio before Computers")
assert(not tourT.has[ID.ASTROLOGY] and not tourT.has[ID.GUNPOWDER]
    and not tourT.has[ID.CHEMISTRY] and not tourT.has[ID.STEEL]
    and not tourT.has[ID.ROCKETRY] and not tourT.has[ID.NANOTECHNOLOGY],
    "tourist skips religious, military and space branches")
assert(tourSpent == 15765 + COST[ID.MASONRY], "tourist GS cost expected 15845 (15765 closure + seeded Masonry), got " .. tourSpent)
-- Disabling Science Victory must NOT disable tourist tech steering.
local tourNoSci = turnGS(ID.GUNPOWDER, closure({ID.SHIPBUILDING, ID.EDUCATION, ID.MACHINERY, ID.MILITARY_ENGINEERING, ID.STIRRUPS}),
    {mode = "tourist", off = "VICTORY_TECHNOLOGY"})
assert(tourNoSci.now == ID.PRINTING, "tourist still chases Printing even when Science Victory is off")
-- Disabling Culture Victory stops tourist from chasing Computers over score fallback.
local tourNoCult = turnGS(ID.COMPUTERS, closure({ID.ELECTRICITY, ID.RADIO, ID.EDUCATION, ID.INDUSTRIALIZATION}),
    {mode = "tourist", off = {"VICTORY_CULTURE", "VICTORY_TECHNOLOGY", "VICTORY_DIPLOMATIC", "VICTORY_CONQUEST", "VICTORY_RELIGIOUS"}})
assert(tourNoCult.now ~= ID.COMPUTERS, "with Culture Victory disabled, tourist falls back cleanly to score")

-- 2c. Swing (Diplomacy): Shipbuilding -> Education -> Astronomy -> Chemistry -> Computers -> Future Era Seasteads.
local swingOrder, swingT, swingSpent = traceLane("swing", ancientOpening)
local swingIdx = indexMap(swingOrder)
assert(swingIdx.EDUCATION < swingIdx.SHIPBUILDING, "swing: schools before ships while there is land for a city")
assert(swingIdx.EDUCATION < swingIdx.ASTRONOMY, "swing: Education before Astronomy (Potala Palace)")
assert(swingIdx.ASTRONOMY < swingIdx.CHEMISTRY, "swing: Astronomy before Chemistry (Research Lab & Sanitation/Orszaghaz)")
assert(swingIdx.CHEMISTRY < swingIdx.COMPUTERS, "swing: Chemistry before Computers")
assert(not swingT.has[ID.ASTROLOGY] and not swingT.has[ID.MACHINERY]
    and not swingT.has[ID.PRINTING] and not swingT.has[ID.STEEL]
    and not swingT.has[ID.ROCKETRY] and not swingT.has[ID.SEASTEADS],
    "swing skips off-path military/space and stops at Computers without UI interface")
assert(swingSpent == 21145 + COST[ID.BRONZE_WORKING] + COST[ID.THE_WHEEL],
    "swing static GS cost expected 21305 (21145 closure + seeded Bronze/Wheel), got " .. swingSpent)

-- Swing Future Era `TECH_SEASTEADS` (+1 Diplomatic Victory Point):
-- Case 1: Seasteads is already legally researchable (CanResearch == true) -> take it immediately even without UI.
local swingPreSea = closure({ID.ASTRONOMY, ID.CHEMISTRY, ID.COMPUTERS, ID.TELECOMMUNICATIONS})
local seaReady = turnGS(ID.ROCKETRY, swingPreSea, {mode = "swing", futurePrereqs = {[ID.SEASTEADS] = {ID.TELECOMMUNICATIONS}}})
assert(seaReady.now == ID.SEASTEADS, "swing takes Seasteads immediately once CanResearch is true")

-- Case 2: Seasteads hidden behind Telecommunications; with UI interface, immediately takes Telecommunications
-- (already researchable right after Computers, NOT dropping back to cheap Iron Working/Masonry!), then Seasteads, then stops.
local swingAtComp = closure({ID.ASTRONOMY, ID.CHEMISTRY, ID.COMPUTERS})
local seaHidden, seaH = turnGS(ID.ROCKETRY, swingAtComp, {
    mode = "swing",
    interface = true,
    futurePrereqs = {
        [ID.SEASTEADS] = {ID.TELECOMMUNICATIONS},
        [ID.SMART_MATERIALS] = {ID.LASERS},
        [ID.OFFWORLD_MISSION] = {ID.SMART_MATERIALS},
    },
})
assert(seaHidden.now == ID.TELECOMMUNICATIONS,
    "swing uncovers hidden Seasteads via already-open Information Era Telecommunications, not " .. tostring(NAME[seaHidden.now]))
seaHidden.has[ID.TELECOMMUNICATIONS], seaHidden.now, seaH.turn = true, ID.ROCKETRY, seaH.turn + 1
seaH:start(1)
assert(seaHidden.now == ID.SEASTEADS, "once Telecommunications unlocks Seasteads, swing takes Seasteads (+1 DVP)")
seaHidden.has[ID.SEASTEADS], seaHidden.now, seaH.turn = true, ID.ROCKETRY, seaH.turn + 1
seaH:start(1)
assert(seaHidden.now == ID.ROCKETRY, "once Seasteads is finished, swing stops steering")

-- Case 3: Seasteads revealed as an ancestor of Smart Materials in `beyond` (requires Stealth + Robotics),
-- while Smart Materials also requires Lasers -> swing finishes Seasteads's prereqs, takes Seasteads, skips Smart Materials.
local swingWithStealth = closure({ID.ASTRONOMY, ID.CHEMISTRY, ID.COMPUTERS, ID.STEALTH_TECHNOLOGY, ID.TELECOMMUNICATIONS})
local seaRev, seaRevH = turnGS(ID.CYBERNETICS, swingWithStealth, {
    mode = "swing",
    interface = true,
    futurePrereqs = {
        [ID.SEASTEADS] = {ID.STEALTH_TECHNOLOGY, ID.TELECOMMUNICATIONS},
        [ID.SMART_MATERIALS] = {ID.SEASTEADS, ID.LASERS},
        [ID.OFFWORLD_MISSION] = {ID.SMART_MATERIALS},
        [ID.CYBERNETICS] = {ID.TELECOMMUNICATIONS},
    },
})
assert(seaRev.now == ID.SEASTEADS, "swing prioritizes Seasteads when both prereqs are done")
seaRev.has[ID.SEASTEADS], seaRev.now, seaRevH.turn = true, ID.CYBERNETICS, seaRevH.turn + 1
seaRevH:start(1)
assert(seaRev.now == ID.CYBERNETICS, "swing does not chase Smart Materials after finishing Seasteads")

-- Case 4: Seasteads hidden behind a Tier-1 Future tech after all Information Era techs are done.
local allInfo = {}
for i = 1, #specs do if specs[i][3] ~= "ERA_FUTURE" then allInfo[i] = true end end
local seaTier2, seaTier2H = turnGS(ID.FUTURE_TECH, allInfo, {
    mode = "swing",
    dvp = 12,
    interface = true,
    futurePrereqs = {
        [ID.CYBERNETICS] = {ID.TELECOMMUNICATIONS},
        [ID.SEASTEADS] = {ID.CYBERNETICS},
        [ID.SMART_MATERIALS] = {ID.LASERS},
        [ID.OFFWORLD_MISSION] = {ID.SMART_MATERIALS},
        [ID.FUTURE_TECH] = {ID.TELECOMMUNICATIONS},
    },
})
assert(seaTier2.now == ID.CYBERNETICS, "swing takes researchable Tier-1 Future tech to uncover Tier-2 Seasteads")
seaTier2.has[ID.CYBERNETICS], seaTier2.now, seaTier2H.turn = true, ID.FUTURE_TECH, seaTier2H.turn + 1
seaTier2H:start(1)
assert(seaTier2.now == ID.SEASTEADS, "swing then takes newly unlocked Seasteads")

-- Case 4b: at the end of the Information Era the interface shows nothing past Mars yet: both goals lie in the second column of
-- the last era. The first column is then what leads there. The rival used to be left without an order for the rest of the game.
local twoColumns = {
    [ID.ADVANCED_AI] = {ID.ROBOTICS}, [ID.CYBERNETICS] = {ID.NANOTECHNOLOGY}, [ID.PREDICTIVE_SYSTEMS] = {ID.NUCLEAR_FUSION},
    [ID.SEASTEADS] = {ID.ADVANCED_AI}, [ID.SMART_MATERIALS] = {ID.CYBERNETICS}, [ID.ADVANCED_POWER_CELLS] = {ID.PREDICTIVE_SYSTEMS},
    [ID.OFFWORLD_MISSION] = {ID.SMART_MATERIALS}, [ID.FUTURE_TECH] = {ID.TELECOMMUNICATIONS},
}
local informed = {}
for i = 1, #specs do if specs[i][3] ~= "ERA_FUTURE" then informed[i] = true end end
local farSea, farSeaH = turnGS(ID.FUTURE_TECH, informed, {mode = "swing", dvp = 12, interface = true, futurePrereqs = twoColumns})
for _ = 1, 4 do
    if farSea.has[ID.SEASTEADS] then break end
    assert(farSea.now ~= ID.FUTURE_TECH and specs[farSea.now][3] == "ERA_FUTURE", "it looks for Seasteads: " .. tostring(NAME[farSea.now]))
    farSea.has[farSea.now], farSea.now, farSeaH.turn = true, ID.FUTURE_TECH, farSeaH.turn + 1
    farSeaH:start(1)
end
assert(farSea.has[ID.SEASTEADS], "and comes to it")

-- Case 5: Seasteads hidden and interface absent or empty -> nothing ordered; Base/XP1 -> stops at Computers.
assert(turnGS(ID.ROCKETRY, swingAtComp, {mode = "swing",
    futurePrereqs = {[ID.SEASTEADS] = {ID.TELECOMMUNICATIONS}}}).orders == 0,
    "without interface, hidden Seasteads is not guessed")
assert(turnGS(ID.ROCKETRY, swingAtComp, {mode = "swing", interface = function() return {} end,
    futurePrereqs = {[ID.SEASTEADS] = {ID.TELECOMMUNICATIONS}}}).orders == 0,
    "with empty interface, hidden Seasteads is not guessed")
local swingBaseOrder, swingBaseT = traceLane("swing", ancientOpening, {baseOnly = true})
assert(indexMap(swingBaseOrder).COMPUTERS and not swingBaseT.has[ID.SEASTEADS],
    "Base/XP1 swing stops cleanly at Computers")

-- 2d. Holy (Religion): early Astrology rush while Prophet open (`FOUND`), then
-- Shipbuilding -> Education -> Machinery -> Cartography -> Flight.
-- Turn 1 Prophet race open: steers even from cheap Pottery (25) or idle (-1) onto Astrology (50)!
local holyT1 = turnGS(ID.POTTERY, {}, {mode = "holy"})
assert(holyT1.now == ID.ASTROLOGY and holyT1.orders == 1,
    "holy with Prophet open (FOUND) immediately rushes Astrology over cheap Pottery")
assert(turnGS(-1, {}, {mode = "holy"}).now == ID.ASTROLOGY,
    "idle holy rival with Prophet open rushes Astrology")
assert(turnGS(ID.ASTROLOGY, {}, {mode = "holy"}).orders == 0,
    "holy already researching Astrology gets no redundant order")
-- Once Astrology is owned, cheap Ancient techs (< 120) stay the AI's own choice again.
assert(turnGS(ID.POTTERY, {[ID.ASTROLOGY] = true}, {mode = "holy"}).orders == 0,
    "after Astrology, cheap Ancient techs stay the AI's own choice")
-- Once founded (job == TEMPLE / SPREAD), cheap Ancient techs are NOT overridden for Astrology.
assert(turnGS(ID.POTTERY, {}, {mode = "holy", founded = true}).orders == 0,
    "founded holy rival leaves cheap Pottery alone")
-- After Shipbuilding, reach unseen rivals before another university.
for _, lane in ipairs({"swing", "holy"}) do
    local ready = closure({ID.BUTTRESS, ID.ASTROLOGY})
    -- (One that is behind in Science takes the cheap first technologies its land asks for before that.)
    assert(turnGS(ID.EDUCATION, ready, {mode=lane, founded=true, coast=true, science=999}).now == ID.CARTOGRAPHY)
    assert(turnGS(ID.EDUCATION, ready, {mode=lane, founded=true, coast=true, allMet=true, science=999}).now == ID.EDUCATION)
    assert(turnGS(ID.EDUCATION, ready, {mode=lane, founded=true, science=999}).now == ID.EDUCATION)
    -- One that is behind learns Education before it looks for them. It used to get no order at all from Shipbuilding on, for
    -- ships came first by one rule and schools by the other.
    local sails = {ID.SHIPBUILDING, ID.WRITING, ID.MASONRY, ID.ARCHERY, ID.ASTROLOGY}
    local got = traceLane(lane, closure(sails), {founded=true, coast=true})
    local place = indexMap(got)
    assert(place.EDUCATION and place.CARTOGRAPHY and place.EDUCATION < place.CARTOGRAPHY, lane .. " behind, on the coast: " .. table.concat(got, " "))
    assert(turnGS(ID.EDUCATION, closure({ID.BUTTRESS, ID.ASTROLOGY, ID.WRITING, ID.MASONRY, ID.ARCHERY}), {mode=lane, founded=true, coast=true, full=true}).now == ID.CARTOGRAPHY,
        "with no land left ships still come first")
end
-- Full holy progression after Astrology:
local holyStart = closure({ID.ASTROLOGY, ID.SAILING, ID.WRITING, ID.ARCHERY, ID.MASONRY, ID.BRONZE_WORKING, ID.THE_WHEEL})
local holyOrder, holyT, holySpent = traceLane("holy", holyStart, {founded = true})
local holyIdx = indexMap(holyOrder)
assert(holyIdx.EDUCATION < holyIdx.SHIPBUILDING, "holy: schools before ships while there is land for a city")
assert(holyIdx.EDUCATION < holyIdx.MACHINERY, "holy: Education (Universities) before Machinery")
assert(holyIdx.MACHINERY < holyIdx.CARTOGRAPHY, "holy: Machinery (Crossbowmen) before Cartography (ocean Apostles)")
assert(holyIdx.CARTOGRAPHY < holyIdx.FLIGHT, "holy: Cartography before Flight")
assert(not holyT.has[ID.GUNPOWDER] and not holyT.has[ID.CHEMISTRY]
    and not holyT.has[ID.STEEL] and not holyT.has[ID.COMPUTERS]
    and not holyT.has[ID.ROCKETRY] and not holyT.has[ID.NANOTECHNOLOGY],
    "holy stays lean and skips off-path military, computers and space branches")
assert(holySpent == 9745 + COST[ID.MASONRY], "holy GS cost expected 9825 (9745 closure + seeded Masonry), got " .. holySpent)

-- 2e. Siege (Domination): Apprenticeship -> Machinery -> Ballistics -> Military Science
-- -> Steel -> Flight -> Advanced Flight -> Stealth Technology.
local siegeOrder, siegeT, siegeSpent = traceLane("siege", ancientOpening)
local siegeIdx = indexMap(siegeOrder)
assert(siegeIdx.APPRENTICESHIP < siegeIdx.MACHINERY, "siege: Apprenticeship (Men-at-Arms) before Machinery")
assert(siegeIdx.MACHINERY < siegeIdx.BALLISTICS, "siege: Machinery (Crossbowmen) before Ballistics")
assert(siegeIdx.GUNPOWDER < siegeIdx.BALLISTICS and siegeIdx.METAL_CASTING < siegeIdx.BALLISTICS,
    "siege pulls in Gunpowder & Bombards for Ballistics")
assert(siegeIdx.BALLISTICS < siegeIdx.MILITARY_SCIENCE, "siege: Ballistics before Military Science (Cavalry)")
assert(siegeIdx.PRINTING < siegeIdx.MILITARY_SCIENCE, "siege pulls in Printing (+3 combat strength) for Military Science")
assert(siegeIdx.MILITARY_SCIENCE < siegeIdx.STEEL, "siege: Military Science before Steel (Artillery)")
assert(siegeIdx.STEEL < siegeIdx.FLIGHT, "siege: Steel before Flight (Biplanes/Balloons)")
assert(siegeIdx.FLIGHT < siegeIdx.ADVANCED_FLIGHT, "siege: Flight before Advanced Flight (Bombers)")
assert(siegeIdx.ADVANCED_FLIGHT < siegeIdx.STEALTH_TECHNOLOGY, "siege: Advanced Flight before Stealth Technology (Jet Bombers)")
assert(siegeIdx.COMBUSTION < siegeIdx.STEALTH_TECHNOLOGY and siegeIdx.PLASTICS < siegeIdx.STEALTH_TECHNOLOGY,
    "siege pulls in Combustion (Tanks) & Plastics (Infantry) on the way to Stealth Technology")
assert(not siegeT.has[ID.ASTROLOGY] and not siegeT.has[ID.CELESTIAL_NAVIGATION]
    and not siegeT.has[ID.SANITATION] and not siegeT.has[ID.ECONOMICS]
    and not siegeT.has[ID.CHEMISTRY] and not siegeT.has[ID.COMPUTERS]
    and not siegeT.has[ID.ROCKETRY] and not siegeT.has[ID.NANOTECHNOLOGY],
    "siege skips off-path religious, science and culture branches")
assert(siegeSpent == 29125, "siege GS cost expected 29125, got " .. siegeSpent)

-- 2f. Score fallback (all five specialist victories disabled):
-- Shipbuilding -> Education -> Industrialization -> Chemistry -> Rocketry.
local allOff = {"VICTORY_RELIGIOUS", "VICTORY_CULTURE", "VICTORY_TECHNOLOGY", "VICTORY_DIPLOMATIC", "VICTORY_CONQUEST"}
local scoreOrder, scoreT, scoreSpent = traceLane("tourist", ancientOpening, {off = allOff})
local scoreIdx = indexMap(scoreOrder)
assert(scoreIdx.EDUCATION < scoreIdx.SHIPBUILDING, "score: schools before ships while there is land for a city")
assert(scoreIdx.EDUCATION < scoreIdx.INDUSTRIALIZATION, "score: Education before Industrialization")
assert(scoreIdx.INDUSTRIALIZATION < scoreIdx.CHEMISTRY, "score: Industrialization before Chemistry")
assert(scoreIdx.CHEMISTRY < scoreIdx.ROCKETRY, "score: Chemistry before Rocketry")
assert(not scoreT.has[ID.ASTROLOGY] and not scoreT.has[ID.MACHINERY]
    and not scoreT.has[ID.PRINTING] and not scoreT.has[ID.STEEL]
    and not scoreT.has[ID.COMPUTERS] and not scoreT.has[ID.SATELLITES]
    and not scoreT.has[ID.NANOTECHNOLOGY],
    "score skips specialist-only religious, military, culture and late-space branches")
assert(scoreSpent == 19595 + COST[ID.BRONZE_WORKING] + COST[ID.THE_WHEEL],
    "score GS cost expected 19755 (19595 closure + seeded Bronze/Wheel), got " .. scoreSpent)

-- 2g. The mixed lineup, dealt one lane a seat: every rival takes the way to the
-- first launch, with the Research Lab on it, the one that lives by war as well.
local scholar = closure({ID.ASTROLOGY, ID.MASONRY, ID.SHIPBUILDING, ID.EDUCATION, ID.MACHINERY})
local function mixed(now, has, options)
    local got = {}
    options = options or {}
    for seat = 1, 5 do
        options.mode, options.seat = options.mode or "mixed", seat
        local t = turnGS(now, has, options)
        got[NAME[t.now]] = (got[NAME[t.now]] or 0) + 1
    end
    return got
end
local onPath = closure({ID.ROCKETRY})
for lineup, least in pairs({mixed = 5, strong = 5, split = 2}) do -- half of a split table is Firaxis' own
    local on = 0
    for name, count in pairs(mixed(ID.PRINTING, scholar, {mode = lineup})) do
        if onPath[ID[name]] then on = on + count end
    end
    assert(on >= least, lineup .. ": " .. on .. " rivals on the way to Rocketry")
end
-- Nobody stays on a technology off that way, not even the one that lives by war.
local learned = mixed(ID.PRINTING, closure({ID.SHIPBUILDING, ID.EDUCATION, ID.MACHINERY, ID.CHEMISTRY}))
assert(not learned.PRINTING, "a rival kept Printing")
-- Only a lineup picked for conquest goes for its guns first.
local armed = closure({ID.ASTROLOGY, ID.SHIPBUILDING, ID.EDUCATION, ID.MACHINERY, ID.CHEMISTRY})
assert(mixed(ID.TELECOMMUNICATIONS, armed, {mode = "siege"}).BALLISTICS == 5, "conquest keeps its own list")
for name in pairs(mixed(ID.TELECOMMUNICATIONS, armed)) do assert(onPath[ID[name]], "off the way to Rocketry: " .. name) end
-- Without a Science Victory each lane keeps its own list.
local alone = mixed(ID.TELECOMMUNICATIONS, scholar, {off = "VICTORY_TECHNOLOGY"})
assert(alone.PRINTING and alone.PRINTING >= 1, "the cultural rival still wants Printing")
assert(not alone.TELECOMMUNICATIONS, "and the one that lives by war its guns")
-- The Prophet race comes first for a religious rival.
local early = mixed(ID.POTTERY, {})
assert(early.ASTROLOGY == 1 and early.POTTERY == 4, "Astrology for the one that founds a religion")
-- Past Rocketry a rival that is about to win another way follows its own lane.
local voter = 0
for seat = 1, 5 do
    local t, h = turnGS(ID.PRINTING, scholar, {mode = "mixed", seat = seat})
    for i in pairs(onPath) do t.has[i] = true end
    h.players[seat].stats.GetDiplomaticVictoryPoints = constant(14)
    t.now, h.turn = ID.PRINTING, h.turn + 1
    h:start(seat)
    if t.now == ID.ELECTRICITY then voter = voter + 1
    else assert(t.now == ID.PRINTING or closure({ID.SATELLITES})[t.now] or closure({ID.ADVANCED_FLIGHT})[t.now]
        or closure({ID.STEALTH_TECHNOLOGY})[t.now], "seat " .. seat .. " on " .. NAME[t.now]) end
end
assert(voter == 1, "one seat finishes its diplomatic victory, not " .. voter)

-- With one point to go, take Seasteads even if the space program or the
-- ordinary diplomatic path would have picked a different technology.
do
    local ready = closure({ID.ROCKETRY, ID.ADVANCED_FLIGHT, ID.NUCLEAR_FUSION})
    local function pick(options, now, has)
        options.mode, options.dvp = options.mode or "mixed", options.dvp or 19
        options.futurePrereqs = {[ID.SEASTEADS] = {ID.NUCLEAR_FUSION}}
        return turnGS(now or ID.SATELLITES, has or ready, options)
    end
    for _, mode in ipairs({"mixed", "split", "strong", "jack", "swing"}) do
        local t = pick({mode = mode})
        assert(t.now == ID.SEASTEADS and t.orders == 1, mode .. " can finish with Seasteads")
    end
    local active = pick({}, ID.SEASTEADS)
    assert(active.now == ID.SEASTEADS and active.orders == 0, "keep working toward the last point")
    assert(pick({goal = "16", dvp = 15}).now == ID.SEASTEADS, "use this game's target")
    for _, options in ipairs({{dvp = 18}, {dvp = 20}, {goal = "21"}, {off = "VICTORY_DIPLOMATIC"},
        {mode = "moonshot"}, {mode = "split", seat = 2}, {mode = "firaxis"}, {shuffled = 1},
        {baseOnly = true}, {blocked = {[ID.SEASTEADS] = true}}}) do
        assert(pick(options).now ~= ID.SEASTEADS, "no last point available to this rival")
    end
    assert(pick({}, nil, closure({ID.ROCKETRY, ID.ADVANCED_FLIGHT})).now ~= ID.SEASTEADS,
        "wait for this game's missing prerequisite")
    ready[ID.SEASTEADS] = true
    assert(pick({}).now ~= ID.SEASTEADS, "already researched")
end

-- =========================================================================
-- Part 3: Safety, tie-breaking, Base/XP1 ruleset & missing-API resilience
-- =========================================================================
-- Deterministic lowest-Index tie-breaking when two researchable prereqs tie in Cost:
-- Currency (13, cost 120) vs Horseback Riding (14, cost 120), both needed for Apprenticeship.
local tiePre = closure({ID.WRITING, ID.ARCHERY, ID.BRONZE_WORKING, ID.THE_WHEEL, ID.MASONRY})
assert(turnGS(ID.IRON_WORKING, tiePre, {mode = "siege"}).now == ID.CURRENCY,
    "deterministic lowest-Index tie-break between equal-cost Currency (13) and Horseback Riding (14)")

-- Blocked/unresearchable goal never produces an illegal SetResearchingTech call.
assert(turnGS(ID.CELESTIAL_NAVIGATION, closure({ID.ASTROLOGY, ID.MACHINERY, ID.CHEMISTRY, ID.RADIO}),
    {mode = "moonshot", blocked = {[ID.ROCKETRY] = true}}).orders == 0,
    "blocked goal tech is never forced")

-- Base/XP1 rulesets without Buttress/Refining/Future Era still progress cleanly across every lane.
for _, mode in ipairs({"moonshot", "tourist", "swing", "holy", "siege"}) do
    local baseOrder = traceLane(mode, ancientOpening, {baseOnly = true, founded = true})
    assert(#baseOrder >= 15, mode .. " Base/XP1 should steer full milestone chain, got " .. #baseOrder)
end

-- Missing GameInfo.TechnologyPrereqs or player:GetTechs fail cleanly with zero errors.
assert(turnGS(ID.CELESTIAL_NAVIGATION, ancientOpening, {missingPrereqs = true}).orders == 0,
    "without GameInfo.TechnologyPrereqs nothing is ordered")
assert(turnGS(ID.CELESTIAL_NAVIGATION, ancientOpening, {missingTechs = true}).orders == 0,
    "without player:GetTechs nothing is ordered")

-- The interface hears of a technology only the turn after it is finished; the game script knows at once, and tells it.
do
    local ready = closure({ID.NANOTECHNOLOGY, ID.ROBOTICS, ID.MACHINERY, ID.NUCLEAR_FUSION})
    local options = {interface = true, late = {[ID.NUCLEAR_FUSION] = true}, futurePrereqs = {
        [ID.SMART_MATERIALS] = {ID.NUCLEAR_FUSION}, [ID.OFFWORLD_MISSION] = {ID.SMART_MATERIALS}}}
    assert(turnGS(-1, ready, options).now == ID.SMART_MATERIALS, "no turn of Science for something else")
    -- The way to Smart Materials in sight goes before what may uncover it, that before the Information Era, and one
    -- Future technology behind another comes last while the ship is still to come. After it, first.
    local both = {interface = true, futurePrereqs = {[ID.CYBERNETICS] = {ID.NANOTECHNOLOGY}, [ID.ADVANCED_AI] = {ID.CYBERNETICS, ID.ROBOTICS},
        [ID.SMART_MATERIALS] = {ID.SEASTEADS}, [ID.SEASTEADS] = {ID.STEALTH_TECHNOLOGY}, [ID.OFFWORLD_MISSION] = {ID.SEASTEADS}}}
    ready[ID.NUCLEAR_FUSION], ready[ID.CYBERNETICS] = nil, true
    assert(turnGS(-1, ready, both).now == ID.NUCLEAR_FUSION, "Nuclear Fusion before a second Future technology")
    ready[ID.SMART_MATERIALS] = true
    assert(turnGS(-1, ready, both).now == ID.ADVANCED_AI, "with the ship on its way the other way round")
end
-- The first technologies: what brings most for its price. Writing opens the schools, the land asks for the rest.
do
    local SHEEP, WINE, IRON, HILL = {resource = "SHEEP"}, {resource = "WINE"}, {resource = "IRON"}, {hills = true}
    local function first(land, has, options)
        options = options or {}
        options.land = land
        return NAME[turnGS(-1, has or {}, options).now] or "nothing"
    end
    local function same(land, want, has, options)
        local got = first(land, has, options)
        assert(got == want, got .. " instead of " .. want)
    end
    same({}, "POTTERY")
    same({}, "WRITING", closure({ID.POTTERY}))
    same({}, "ANIMAL_HUSBANDRY", closure({ID.WRITING})) -- for Archery
    same({}, "ARCHERY", closure({ID.WRITING, ID.ANIMAL_HUSBANDRY}))
    same({SHEEP, SHEEP}, "ANIMAL_HUSBANDRY") -- 3 for 25 of Science, before 8 for the 75 of Pottery and Writing
    same({SHEEP}, "POTTERY")
    same({WINE}, "IRRIGATION", closure({ID.WRITING}))
    same({{resource = "WINE", improved = true}}, "ANIMAL_HUSBANDRY", closure({ID.WRITING}))
    for _, tile in ipairs({{resource = "SHEEP", owner = 2}, {resource = "SHEEP", improved = true}, {resource = "SHEEP", district = true}}) do
        same({tile, tile, tile}, "POTTERY")
    end
    -- Hills for Mines, six at most. Iron is not in sight before Bronze Working: the tile counts as the hill it looks like.
    same({HILL, HILL, HILL, HILL, HILL}, "POTTERY")
    same({HILL, HILL, HILL, HILL, HILL, HILL}, "MINING")
    same({HILL, HILL, HILL, HILL, HILL, {resource = "IRON", hills = true}}, "MINING")
    same({HILL, HILL, HILL, HILL, HILL, {hills = true, feature = "FOREST"}}, "POTTERY")
    same({HILL, HILL, HILL, HILL, HILL, IRON}, "POTTERY")
    -- A boost counts once: the game has it in the progress of the technology already.
    same({SHEEP, SHEEP}, "POTTERY", nil, {boosted = {[ID.WRITING] = true}})
    same({SHEEP, SHEEP, SHEEP}, "ANIMAL_HUSBANDRY", nil, {boosted = {[ID.WRITING] = true}})
    -- The rival that founds a religion starts with Astrology all the same.
    same({SHEEP, SHEEP}, "ASTROLOGY", nil, {mode = "holy"})
    -- With no land left for a city ships come before schools.
    local full = traceLane("moonshot", ancientOpening, {full = true})
    local place = indexMap(full)
    assert(place.SHIPBUILDING < place.EDUCATION, "no place for a city on this side of the water")
    -- All of this only for a rival whose Science is behind. Another one goes its usual way.
    same({}, "nothing", nil, {science = 999}) -- cheap ones are left to Civ VI's AI
    same({SHEEP, SHEEP}, "nothing", nil, {science = 999})
    local rich = indexMap(traceLane("moonshot", ancientOpening, {science = 999}))
    assert(rich.SHIPBUILDING < rich.EDUCATION, "ships first, as before")
    local poor = indexMap(traceLane("moonshot", ancientOpening, {}))
    assert(poor.SHIPBUILDING > poor.EDUCATION, "schools first")
end
-- Three forests a Builder cannot improve yet, and it knows Writing: Construction, for its Lumber Mills.
do
    local WOOD = {feature = "FOREST"}
    local function follows(land, has, want, what)
        local got = NAME[turnGS(-1, has or ancientOpening, {land = land, mode = "moonshot"}).now]
        assert(got == want, what .. ": " .. tostring(got) .. " instead of " .. want)
    end
    local riders = closure({ID.SHIPBUILDING, ID.WRITING, ID.HORSEBACK_RIDING, ID.MASONRY, ID.BRONZE_WORKING, ID.THE_WHEEL})
    follows({WOOD, WOOD, WOOD}, nil, "HORSEBACK_RIDING", "on the way")
    follows({WOOD, WOOD, WOOD}, riders, "CONSTRUCTION", "the goal")
    follows({WOOD, WOOD}, riders, "CURRENCY", "too few")
    -- Two cities share the same two forests. Seeing each again cannot
    -- bring Construction forward in either a forecast or a real order.
    local t, h = turnGS(-1, riders, {land = {WOOD, WOOD}})
    h:addCity(0)
    for _, city in h.players[1]:GetCities():Members() do city.GetX, city.GetY = constant(0), constant(0) end
    t.now = -1
    assert(h.env.ExposedMembers.CivvisRivalsComing(1)[1] == ID.CURRENCY, "two forests counted once")
    h.turn = h.turn + 1
    h:start(1)
    assert(t.now == ID.CURRENCY, "same order after looking ahead")
    for _, tile in ipairs({{feature = "FOREST", owner = 2}, {feature = "FOREST", improved = true}, {feature = "FOREST", district = true},
        {feature = "FOREST", resource = "WINE"}, {feature = "JUNGLE"}, {}}) do
        follows({WOOD, WOOD, tile}, closure({ID.SHIPBUILDING, ID.WRITING, ID.HORSEBACK_RIDING, ID.MASONRY, ID.BRONZE_WORKING, ID.THE_WHEEL, ID.IRRIGATION}),
            "CURRENCY", "not a forest for a Lumber Mill")
    end
    -- An unrevealed deposit under a forest does not hide the woods from Lumber Mill planning; once revealed, it does.
    follows({WOOD, WOOD, {feature = "FOREST", resource = "OIL"}}, riders, "CONSTRUCTION", "hidden Oil under a forest still counts as woods")
    follows({WOOD, WOOD, {feature = "FOREST", resource = "IRON"}},
        closure({ID.SHIPBUILDING, ID.WRITING, ID.HORSEBACK_RIDING, ID.MASONRY, ID.THE_WHEEL}),
        "CONSTRUCTION", "hidden Iron under a forest still counts as woods")
    follows({WOOD, WOOD, {feature = "FOREST", resource = "IRON"}}, riders,
        "CURRENCY", "revealed Iron under a forest blocks a Lumber Mill")
    assert(NAME[turnGS(-1, riders, {land = {WOOD, WOOD, WOOD}, mode = "moonshot", science = 999}).now] == "CURRENCY", "not for one that is not behind")
    riders[ID.CONSTRUCTION] = true
    follows({WOOD, WOOD, WOOD}, riders, "CURRENCY", "it knows how")
end
-- Boosts earned by the cities (Cities.lua, boostJobs).
do
    -- One survey per forecast. Make Sheep appear with Pottery so the second
    -- choice has to use knowledge acquired during this very forecast.
    local sheep, wood = {resource = "SHEEP"}, {feature = "FOREST"}
    local t, h = turnGS(-1, {}, {land = {sheep, sheep, sheep, sheep, sheep, wood, wood, wood}})
    t.now = -1
    h.info.Resources.RESOURCE_SHEEP.PrereqTech = "TECH_POTTERY"
    local lookup, calls, lost = h.env.Map.GetPlotXYWithRangeCheck, 0, false
    h.env.Map.GetPlotXYWithRangeCheck = function(...)
        calls = calls + 1
        if not lost then return lookup(...) end
    end
    local plan = h.env.ExposedMembers.CivvisRivalsComing(1)
    assert(#plan == 14 and plan[1] == ID.POTTERY and plan[2] == ID.ANIMAL_HUSBANDRY, "newly visible Sheep")
    assert(calls == 49, "one survey for resources, hills and forests")
    -- A second request, even on this turn, has to see the loss of the land.
    lost, calls = true, 0
    plan = h.env.ExposedMembers.CivvisRivalsComing(1)
    assert(calls == 49 and plan[1] == ID.POTTERY and plan[2] == ID.WRITING, "fresh survey")
end
do
    -- They go by the research's own timetable: the technology under way, then the next ones as they will be chosen.
    -- The first case is a rival's very first turn, when one that is behind weighs its first technologies by their price.
    for _, has in ipairs({{}, ancientOpening, closure({ID.CHEMISTRY}), closure({ID.CHEMISTRY, ID.ROCKETRY})}) do
        local _, h = turnGS(-1, has, {})
        local plan = h.env.ExposedMembers.CivvisRivalsComing(1)
        local order = traceLane("moonshot", has, {})
        assert(#plan == 14, #plan .. " technologies ahead")
        for i, index in ipairs(plan) do assert(NAME[index] == order[i], i .. ": " .. NAME[index] .. " instead of " .. order[i]) end
        -- Asking changes nothing.
        assert(h.players[1].tech.orders == 1, "one order")
    end
    local t, h = turnGS(ID.SANITATION, closure({ID.CHEMISTRY}), {})
    assert(h.env.ExposedMembers.CivvisRivalsComing(1)[1] == t.now, "what is under way comes first")

    -- A technology whose boost is being earned waits while there is another one to research.
    local has = closure({ID.CHEMISTRY})
    local function first(options) return NAME[turnGS(-1, has, options).now] end
    local best = first({})
    local other = first({earning = {best}})
    assert(other and other ~= best, "another one meanwhile")
    assert(first({earning = {other}}) == best, "one that is not at hand waits for nothing")
    assert(NAME[turnGS(ID[best], has, {earning = {best}}).now] == other, "also when it is under way")
    assert(NAME[turnGS(ID[other], has, {earning = {best}}).now] == other, "the other one is finished first")
    -- With nothing else to research it goes on.
    local blocked = {}
    for i in ipairs(specs) do if i ~= ID[best] then blocked[i] = true end end
    assert(first({earning = {best}, blocked = blocked}) == best, "better than nothing")
    assert(NAME[turnGS(ID[best], has, {earning = {best}, blocked = blocked}).now] == best, "it stays")
    -- Another lane looks along its own way.
    local culture = NAME[turnGS(-1, has, {mode = "tourist"}).now]
    local instead = NAME[turnGS(-1, has, {mode = "tourist", earning = {culture}}).now]
    local order = indexMap(traceLane("tourist", has, {}))
    assert(instead ~= culture and order[instead], "of the way to its own goals")
    -- Nothing is being earned and the way is closed: what Civ VI's AI has chosen stays.
    blocked = {[ID[best]] = true}
    for i in ipairs(specs) do blocked[i] = true end
    assert(turnGS(-1, has, {blocked = blocked}).now == -1, "no order")

    -- Mod compatibility: GameCapabilities shuffle gate suppresses both directResearch and coming();
    -- dual-domain resources (Amber) ignore DOMAIN_SEA improvements on land; missing resource PrereqTech
    -- and invalid CostMultiplier = 0 do not crash or divide by zero.
    local st, sh = turnGS(ID.POTTERY, {}, {capability = true})
    assert(st.now == ID.POTTERY and st.orders == 0, "CAPABILITY_TREE_RANDOMIZER disables directResearch")
    assert(#sh.env.ExposedMembers.CivvisRivalsComing(1) == 0, "CAPABILITY_TREE_RANDOMIZER empties coming()")
    assert(turnGS(-1, {}, {speedCost = 0}).orders == 1, "CostMultiplier = 0 falls back safely")
    do
        local h = world("moonshot")
        buildTree(h.info, {})
        h.info.Improvements = named("ImprovementType", {
            {ImprovementType = "IMPROVEMENT_MINE", PrereqTech = "TECH_MINING"},
            {ImprovementType = "IMPROVEMENT_FISHING_BOATS", PrereqTech = "TECH_SAILING", Domain = "DOMAIN_SEA"},
        })
        h.info.Improvement_ValidFeatures = each({})
        h.info.Improvement_ValidResources = each({
            {ImprovementType = "IMPROVEMENT_MINE", ResourceType = "RESOURCE_AMBER"},
            {ImprovementType = "IMPROVEMENT_FISHING_BOATS", ResourceType = "RESOURCE_AMBER"},
        })
        h.info.Resources = named("ResourceType", {
            {ResourceType = "RESOURCE_AMBER", ResourceClassType = "RESOURCECLASS_LUXURY"},
            {ResourceType = "RESOURCE_URANIUM", ResourceClassType = "RESOURCECLASS_STRATEGIC", PrereqTech = "TECH_FUTURE_TECH"},
        })
        h.info.Technologies.TECH_FUTURE_TECH = nil
        h.info.Features = named("FeatureType", {})
        local amber = {GetIndex = constant(1), GetOwner = constant(1), IsHills = constant(false),
            GetResourceType = constant(0), GetFeatureType = constant(-1), GetImprovementType = constant(-1), GetDistrictType = constant(-1)}
        local ghost = {GetIndex = constant(2), GetOwner = constant(1), IsHills = constant(false),
            GetResourceType = constant(1), GetFeatureType = constant(-1), GetImprovementType = constant(-1), GetDistrictType = constant(-1)}
        local tiles = {amber, amber, amber, ghost}
        h.env.Map.GetPlotXYWithRangeCheck = function(_, _, dx, dy) return tiles[(dx + 3) * 7 + dy + 4] end
        h:addCity(0)
        for _, city in h.players[1]:GetCities():Members() do city.GetX, city.GetY = constant(0), constant(0) end
        local techs = {now = -1, has = {}, orders = 0,
            HasTech = function() return false end, GetScienceYield = constant(0),
            GetResearchCost = function(_, i) return COST[i] end, GetResearchProgress = constant(0),
            GetResearchingTech = function(self) return self.now end,
            CanResearch = function(_, i) return #(BEFORE[i] or {}) == 0 end,
            SetResearchingTech = function(self, i) self.now, self.orders = i, self.orders + 1 end}
        h.players[1].tech = techs
        h:load()
        h:start(1)
        assert(NAME[techs.now] == "MINING", "land Amber picks Mining, not Sailing: got " .. tostring(NAME[techs.now]))
    end
end

print("AI fix research orders passed")
