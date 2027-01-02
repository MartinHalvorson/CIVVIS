-- Direct technology progression for computer opponents, tailored to each
-- victory specialty. The game's own AI researches everything: 16 of 19
-- recorded science winners held all 77 technologies when they won. Expanding
-- each lane's milestone chain through `GameInfo.TechnologyPrereqs()` skips
-- off-path branches (49%-87% of total tree science saved in Gathering Storm).
-- It begins with what brings most for its price (firstStep). Later a rival on a
-- technology that its next goal does not need is put on the cheapest one that it
-- does. This is the choice a player makes on the research screen: only a technology
-- the game lets this rival research now (`CanResearch`), and nothing is given.
--
-- Shipped Civ VI API & data lines:
--   Base/Assets/UI/Choosers/ResearchChooser.lua:71,335 (`CanResearch`, `GetResearchingTech`)
--   Base/Assets/UI/Screens/TechTree.lua:1078,1107,1248,1423 (`GetResearchingTech`, `CanResearch`, `IsTechRevealed`)
--   Base/Assets/Gameplay/Data/Schema/01_GameplaySchema.sql:2688 (`TechnologyPrereqs`)
--   Base/Assets/Gameplay/Data/Technologies.xml:81,93,99-101,110,112,116,118-119,125,127,129-130,133,138,147,557,561
--   DLC/Expansion2/Data/Expansion2_Technologies.xml:273-287,358 (`TECH_SEASTEADS_DIPLOVP`)
--   DLC/TreeRandomizer/Data/TreeRandomizer_ConfigData.xml:4-6 (`GAMEMODE_TREE_RANDOMIZER`)
--
-- For `moonshot`, the University and Research Lab come first because the
-- science they add pays for the rest. Shipbuilding goes before them, for
-- Settlers cannot cross water without it, and Machinery between them so a
-- scholar still has Crossbowmen. Then one launch at a time, Rocketry first:
-- the spaceport takes about 14 turns, and the later launches' technologies are
-- finished meanwhile.
local techGoals = {
    ocean = {"TECH_CARTOGRAPHY"},
    foundry = {"TECH_CONSTRUCTION", "TECH_APPRENTICESHIP", "TECH_EDUCATION", "TECH_INDUSTRIALIZATION"},
    moonshot = {
        "TECH_SHIPBUILDING",
        "TECH_EDUCATION",
        "TECH_MACHINERY",
        "TECH_INDUSTRIALIZATION",
        "TECH_CHEMISTRY",
        "TECH_ROCKETRY",
        "TECH_SATELLITES",
        "TECH_NANOTECHNOLOGY",
    },
    tourist = {
        "TECH_SHIPBUILDING",
        "TECH_EDUCATION",
        "TECH_PRINTING",
        "TECH_FLIGHT",
        "TECH_RADIO",
        "TECH_COMPUTERS",
    },
    swing = {
        "TECH_SHIPBUILDING",
        "TECH_EDUCATION",
        "TECH_ASTRONOMY",
        "TECH_CHEMISTRY",
        "TECH_COMPUTERS",
    },
    holy = {
        "TECH_SHIPBUILDING",
        "TECH_EDUCATION",
        "TECH_MACHINERY",
        "TECH_CARTOGRAPHY",
        "TECH_FLIGHT",
    },
    siege = {
        "TECH_APPRENTICESHIP",
        "TECH_MACHINERY",
        "TECH_BALLISTICS",
        "TECH_MILITARY_SCIENCE",
        "TECH_STEEL",
        "TECH_FLIGHT",
        "TECH_ADVANCED_FLIGHT",
        "TECH_STEALTH_TECHNOLOGY",
    },
    score = {
        "TECH_SHIPBUILDING",
        "TECH_EDUCATION",
        "TECH_INDUSTRIALIZATION",
        "TECH_CHEMISTRY",
        "TECH_ROCKETRY",
    },
}

local techBefore, techStages
local function techPath(lane)
    if not techBefore then
        techBefore, techStages = {}, {}
        for row in GameInfo.TechnologyPrereqs() do
            techBefore[row.Technology] = techBefore[row.Technology] or {}
            table.insert(techBefore[row.Technology], row.PrereqTech)
        end
    end
    if techStages[lane] then return techStages[lane] end
    local stages = {}
    for _, goal in ipairs(techGoals[lane] or techGoals.score) do
        local found = {}
        local function need(name)
            local info = GameInfo.Technologies[name]
            if not info or found[info.Index] then return end
            found[info.Index] = info
            for _, prereq in ipairs(techBefore[name] or {}) do need(prereq) end
        end
        need(goal)
        -- The base game and Rise and Fall send three modules to Mars.
        -- Nanotechnology covers Hydroponics. The other two have their own branches.
        if lane == "moonshot" and goal == "TECH_NANOTECHNOLOGY" and GameInfo.Projects then
            for _, key in ipairs({"PROJECT_LAUNCH_MARS_REACTOR", "PROJECT_LAUNCH_MARS_HABITATION"}) do
                local project = GameInfo.Projects[key]
                if project and project.PrereqTech then need(project.PrereqTech) end
            end
        end
        if next(found) ~= nil then table.insert(stages, found) end
    end
    techStages[lane] = stages
    return stages
end

-- The Future Era's prerequisites are drawn for each game and hidden until a
-- player uncovers them. Only the interface knows what this rival can see, so
-- the report's context answers (ExposedMembers.CivvisRivalsBeyond), and without
-- its answer nothing is ordered.
local function pastMars(id, techs)
    local found, shown = {}, ExposedMembers and ExposedMembers.CivvisRivalsBeyond
    if not shown then return found end
    local known = techs and {}
    if known then
        for row in GameInfo.Technologies() do known[row.Index] = techs:HasTech(row.Index) or nil end
    end
    local path, visible, places = shown(id, known)
    for _, index in ipairs(path or {}) do found[index] = GameInfo.Technologies[index] end
    if not techs or not visible then return found end

    -- Only the space race looks for the hidden rest of the way. The interface knows where (CivvisReport.lua, search).
    -- The first place counts in which the game lets this rival research something.
    for _, group in ipairs(places or {}) do
        local open = {}
        for _, index in ipairs(group) do
            if techs:CanResearch(index) then open[index] = GameInfo.Technologies[index] end
        end
        if next(open) then return open end
    end
    return found
end

-- Gathering Storm's Seasteads grants +1 Diplomatic Victory Point
-- (`TECH_SEASTEADS_DIPLOVP`, Expansion2_Technologies.xml:358). Take it as soon
-- as the game allows (`CanResearch`); while its randomized prerequisites are
-- still hidden, follow any revealed path to it from `pastMars` or uncover it
-- through Information Era technologies (starting with any already researchable,
-- such as Telecommunications right after Computers).
local function pastSeasteads(id, techs)
    local goal = GameInfo.Technologies.TECH_SEASTEADS
    if not goal or techs:HasTech(goal.Index) then return {} end
    if techs:CanResearch(goal.Index) then return {[goal.Index] = goal} end
    local shown = pastMars(id)
    if shown[goal.Index] then
        local found = {}
        for index, info in pairs(shown) do
            if info.TechnologyType ~= "TECH_SMART_MATERIALS"
                and info.TechnologyType ~= "TECH_OFFWORLD_MISSION" then
                found[index] = info
            end
        end
        return found
    end
    local ready, infoEra = {}, {}
    local function need(name)
        local info = GameInfo.Technologies[name]
        if not info or infoEra[info.Index] then return end
        infoEra[info.Index] = info
        for _, prereq in ipairs((techBefore and techBefore[name]) or {}) do need(prereq) end
    end
    for row in GameInfo.Technologies() do
        if row.EraType == "ERA_INFORMATION" and not techs:HasTech(row.Index) then
            if techs:CanResearch(row.Index) then ready[row.Index] = row end
            need(row.TechnologyType)
        end
    end
    -- Nothing shown while the Information Era still has something to research: no answer, or nothing to look for.
    if next(shown) == nil and next(infoEra) ~= nil then return {} end
    if next(ready) ~= nil then return ready end
    if next(infoEra) ~= nil then return infoEra end
    local future = {}
    for row in GameInfo.Technologies() do
        if row.EraType == "ERA_FUTURE" and not row.Repeatable and not techs:HasTech(row.Index)
            and row.TechnologyType ~= "TECH_OFFWORLD_MISSION"
            and row.TechnologyType ~= "TECH_FUTURE_TECH" then
            future[row.Index] = row
        end
    end
    return future
end

-- Past its goals a rival finishes a cheap technology that Civ VI's AI has begun.
local expensiveTech = 120
local activeLane, activeFounding, activeFull

-- A forecast can look fourteen technologies ahead. The same unimproved plots
-- serve every step, but a resource can come into sight partway through.
-- Keep these facts only until coming returns. The next call surveys anew.
local function survey(id)
    local land, seen = {}, {}
    local range = math.max(3, tonumber(GlobalParameters and GlobalParameters.CITY_MAX_BUY_PLOT_RANGE) or 3)
    for _, city in Players[id]:GetCities():Members() do
        local x, y = city:GetX(), city:GetY()
        for dx = -range, range do
            for dy = -range, range do
                local plot = Map.GetPlotXYWithRangeCheck(x, y, dx, dy, range)
                if plot and plot:GetOwner() == id then
                    local index = plot:GetIndex()
                    if not seen[index] and plot:GetImprovementType() < 0 and plot:GetDistrictType() < 0 then
                        seen[index] = true
                        local resource, feature = plot:GetResourceType(), plot:GetFeatureType()
                        local hill = feature < 0 and plot:IsHills()
                        if resource >= 0 or feature >= 0 or hill then
                            land[#land+1] = {resource = resource, feature = feature, hill = hill}
                        end
                    end
                end
            end
        end
    end
    return land
end

local function knownLandResource(id, techs, index)
    local kind = GameInfo.Resources[index]
    if not kind then return nil end
    local resources = Players[id] and Players[id].GetResources and Players[id]:GetResources()
    if resources and resources.IsResourceVisible and not resources:IsResourceVisible(kind.Hash) then return nil end
    local reveal = kind.PrereqTech and GameInfo.Technologies[kind.PrereqTech]
    if kind.PrereqTech and (not reveal or not techs:HasTech(reveal.Index)) then return nil end
    if kind.PrereqCivic then
        local civic = GameInfo.Civics and GameInfo.Civics[kind.PrereqCivic]
        local culture = Players[id] and Players[id].GetCulture and Players[id]:GetCulture()
        if not civic or (culture and culture.HasCivic and not culture:HasCivic(civic.Index)) then return nil end
    end
    return kind
end

-- Timber. A Lumber Mill gives a forest two Production, twice what a Mine gives a hill, and asks for no more than
-- Construction. The way to space passes that only before Chemistry, around turn 95 at Online speed, so that until then one
-- worked tile in seven was a forest that no Builder could improve. A rival with three such forests learns it early: once it
-- knows Writing, for its schools come first. Only one that is behind: on Deity it lost more by the delay than it won.
local function timber(id, techs, land)
    local mill, writing = GameInfo.Improvements.IMPROVEMENT_LUMBER_MILL, GameInfo.Technologies.TECH_WRITING
    local goal = mill and mill.PrereqTech and GameInfo.Technologies[mill.PrereqTech]
    if not goal or techs:HasTech(goal.Index) or writing and not techs:HasTech(writing.Index) then return end
    local fits, count = {}, 0
    for row in GameInfo.Improvement_ValidFeatures() do
        if row.ImprovementType == mill.ImprovementType and not row.PrereqTech and not row.PrereqCivic then fits[row.FeatureType] = true end
    end
    for _, tile in ipairs(land) do
        local grows = not knownLandResource(id, techs, tile.resource) and GameInfo.Features[tile.feature]
        if grows and fits[grows.FeatureType] then count = count + 1 end
    end
    if count < 3 then return end
    local found = {}
    local function need(name)
        local info = GameInfo.Technologies[name]
        if not info or found[info.Index] or techs:HasTech(info.Index) then return end
        found[info.Index] = info
        for _, prereq in ipairs(techBefore[name] or {}) do need(prereq) end
    end
    need(goal.TechnologyType)
    return found
end

-- The first technologies. Civ VI's AI begins with Astrology: at Prince the test rivals knew Writing on turn 42 and had the
-- first Campus after turn 50, twenty turns after a good player. Here a rival takes what brings most for its price: Writing,
-- which opens its schools, and what its own land asks for (a resource that waits for an improvement, hills for Mines).
-- Archery and Masonry come with them, for barbarians and walls. A rival that is not behind goes its usual way.
local firstWorth, landTechs = {TECH_WRITING = 8, TECH_ARCHERY = 1.5, TECH_MASONRY = 1.5}
local resourceClass = {RESOURCECLASS_LUXURY = 3, RESOURCECLASS_BONUS = 1.5, RESOURCECLASS_STRATEGIC = 1}
local function missing(techs, name, found)
    local info = GameInfo.Technologies[name]
    if not info or found[info.Index] or techs:HasTech(info.Index) then return 0 end
    found[info.Index] = info
    local left = math.max(1, techs:GetResearchCost(info.Index) - techs:GetResearchProgress(info.Index)) -- a boost counts as progress
    for _, prereq in ipairs(techBefore[name] or {}) do left = left + missing(techs, prereq, found) end
    return left
end

local function firstStep(id, techs, land)
    if not landTechs then
        landTechs = {}
        for row in GameInfo.Improvement_ValidResources() do
            local made = GameInfo.Improvements[row.ImprovementType]
            local tech = made and not made.TraitType and made.Domain ~= "DOMAIN_SEA"
                and made.PrereqTech and GameInfo.Technologies[made.PrereqTech]
            if tech and tech.EraType == "ERA_ANCIENT" then landTechs[row.ResourceType] = tech.TechnologyType end
        end
    end
    local worth, hills = {}, 0
    for name, value in pairs(firstWorth) do worth[name] = value end
    for _, tile in ipairs(land) do
        local kind = knownLandResource(id, techs, tile.resource)
        local tech = kind and landTechs[kind.ResourceType]
        if tech then worth[tech] = (worth[tech] or 0) + (resourceClass[kind.ResourceClassType] or 0)
        elseif not kind and tile.hill then hills = hills + 1 end
    end
    worth.TECH_MINING = (worth.TECH_MINING or 0) + 0.5 * math.min(6, hills)
    local best, most
    for name, value in pairs(worth) do
        local found = {}
        local left = missing(techs, name, found)
        if left > 0 then
            local speed = GameInfo.GameSpeeds and GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()]
            local mult = speed and tonumber(speed.CostMultiplier)
            local rate = value * (mult and mult > 0 and mult or 100) / 100 / left
            if rate >= 0.018 and (not most or rate > most or rate == most and name < best.name) then best, most = {name = name, found = found}, rate end
        end
    end
    return best and best.found
end

local function nextGoal(id, techs, forecast)
    local lane = activeLane or "moonshot"
    if activeFounding then
        local astrology = GameInfo.Technologies.TECH_ASTROLOGY
        if astrology and not techs:HasTech(astrology.Index) then
            return {[astrology.Index] = astrology}, 0
        end
    end
    local stages, slow = techPath(lane), behind(Players[id])
    if slow then
        local land = forecast and forecast.land or survey(id)
        if forecast then forecast.land = land end
        local first = firstStep(id, techs, land)
        if first then return first, 0 end
        local wood = timber(id, techs, land)
        if wood then return wood, 0 end
    end
    for _, stage in ipairs(stages) do
        local ship, school = GameInfo.Technologies.TECH_SHIPBUILDING, GameInfo.Technologies.TECH_EDUCATION
        local later = slow and ship and school and stage[ship.Index] and not stage[school.Index] and not activeFull and not techs:HasTech(school.Index)
        for index in pairs(stage) do
            if not later and not techs:HasTech(index) then return stage, slow and 0 or expensiveTech end
        end
    end
    if lane == "moonshot" then return pastMars(id, techs), expensiveTech end
    if lane == "swing" then return pastSeasteads(id, techs), expensiveTech end
    return {}, expensiveTech
end

-- What will be researched next and in which order, the technology under way first: the cities earn boosts by it (Cities.lua, boostJobs).
-- The same rule as below, followed for up to fourteen technologies; it ends where the Future Era still hides what comes next.
-- Base/Assets/UI/Screens/CivicsTree.lua:2407 and DLC/TreeRandomizer/Data/TreeRandomizer_GameCapabilities.xml:8.
local function techTreeShuffled()
    local shuffled = GameConfiguration.GetValue("GAMEMODE_TREE_RANDOMIZER")
    if shuffled and tonumber(shuffled) ~= 0 then return true end
    return GameCapabilities ~= nil and GameCapabilities.HasCapability ~= nil
        and GameCapabilities.HasCapability("CAPABILITY_TREE_RANDOMIZER") == true
end

local function coming(id)
    if techTreeShuffled() then return {} end
    local techs, known, plan = Players[id]:GetTechs(), {}, {}
    local ahead, forecast = {}, {}
    function ahead:HasTech(index) return known[index] or techs:HasTech(index) end
    function ahead:GetResearchCost(index) return techs:GetResearchCost(index) end
    function ahead:GetResearchProgress(index) return techs:GetResearchProgress(index) end
    function ahead:CanResearch(index)
        if self:HasTech(index) then return false end
        if techs:CanResearch(index) then return true end
        local info = GameInfo.Technologies[index]
        local before = info and techBefore and techBefore[info.TechnologyType]
        for _, name in ipairs(before or {}) do
            local prereq = GameInfo.Technologies[name]
            if not prereq or not self:HasTech(prereq.Index) then return false end
        end
        return before ~= nil
    end
    local now = techs:GetResearchingTech()
    if now and now >= 0 then plan[1], known[now] = now, true end
    while #plan < 14 do
        local best
        for index, info in pairs((nextGoal(id, ahead, forecast))) do
            if ahead:CanResearch(index) and (not best or info.Cost < best.Cost or info.Cost == best.Cost and index < best.Index) then best = info end
        end
        if not best then break end
        plan[#plan+1], known[best.Index] = best.Index, true
    end
    return plan
end
-- The cities may be earning a boost right now (Cities.lua, boostJobs). Such a technology waits while another one can be researched,
-- of this stage or of the next ones up to Mars.
local function earningNow(id)
    local ask = ExposedMembers and ExposedMembers.CivvisRivalsEarning
    return ask and ask(id) or {}
end
local function meanwhile(techs, later)
    for _, stage in ipairs(techPath(activeLane or "moonshot")) do
        local best
        for index, info in pairs(stage) do
            if not later[index] and not techs:HasTech(index) and techs:CanResearch(index) and (not best or info.Cost < best.Cost
                or info.Cost == best.Cost and index < best.Index) then best = info end
        end
        if best then return best end
    end
end

local function researchOrder(id, techs, lastPoint)
    local now = techs:GetResearchingTech()
    local point = lastPoint and GameInfo.Technologies.TECH_SEASTEADS
    if point and not techs:HasTech(point.Index) then
        if now == point.Index then return nil end
        if techs:CanResearch(point.Index) then return point.Index end
    end
    local needed, floor = nextGoal(id, techs)
    local current = now and now >= 0 and GameInfo.Technologies[now]
    local later = earningNow(id)
    if current and (needed[now] and not later[now] or current.Cost < floor) then return nil end
    local best
    for index, info in pairs(needed) do
        if not later[index] and not techs:HasTech(index) and techs:CanResearch(index) and (not best or info.Cost < best.Cost
            or info.Cost == best.Cost and index < best.Index) then best = info end
    end
    best = best or next(later) and meanwhile(techs, later)
    if not best then
        if current and needed[now] then return nil end
        for index, info in pairs(needed) do
            if not techs:HasTech(index) and techs:CanResearch(index) and (not best or info.Cost < best.Cost
                or info.Cost == best.Cost and index < best.Index) then best = info end
        end
    end
    return best and best.Index ~= now and (current or best.Cost >= floor) and best.Index or nil
end

-- The way to the first launch is everyone's, for the Research Lab lies on it and
-- pays for the rest: with goals of their own from the start, the religious,
-- cultural and diplomatic rivals of our Deity tests had neither a Research Lab nor
-- Rocketry by turn 110. Past Rocketry the lane decides. A rival that lives by war
-- keeps its own choice, which brings it Universities thirty turns before the war
-- list does. Rivals that a player picked for one kind of victory follow its list.
local function techLane(choice, enabled, mode, techs)
    local lane = choice and choice.lane
    local rocketry = GameInfo.Technologies.TECH_ROCKETRY
    if lane and enabled and enabled.moonshot and not techGoals[mode]
        and rocketry and not techs:HasTech(rocketry.Index) then return "moonshot" end
    if not lane then return enabled and enabled.moonshot and "moonshot" or "score" end
    if lane ~= "score" and lane ~= "foundry" and enabled and not enabled[lane] then return "score" end
    return techGoals[lane] and lane or "score"
end

-- A coastal diplomat or founder still missing a civilization needs ocean
-- passage. Use only this player's cities and contacts, never a rival's map.
-- One that is behind learns Education first (nextGoal), unless its land is full.
local function chartOcean(player, lane, choice)
    if lane ~= "swing" and lane ~= "holy" then return false end
    if choice.support == "GUARD" or choice.lastPoint or choice.job == "FOUND"
        or not trained(player, "TECH_SHIPBUILDING") or trained(player, "TECH_CARTOGRAPHY")
        or not GameInfo.Technologies.TECH_CARTOGRAPHY
        or behind(player) and not choice.full and not trained(player, "TECH_EDUCATION") then return false end
    local diplomacy = player:GetDiplomacy()
    for _, other in ipairs(PlayerManager.GetAliveMajors()) do
        if other:GetID() ~= player:GetID() and not diplomacy:HasMet(other:GetID()) then
            for _, city in player:GetCities():Members() do
                if read(Map.GetPlot(city:GetX(), city:GetY()), "IsCoastalLand", false) then return true end
            end
            return false
        end
    end
    return false
end

local function directResearch(player, choice, enabled, mode)
    -- The Tech and Civic Shuffle mode draws a tree of its own, partly hidden.
    if techTreeShuffled() then return end
    local techs = player and player.GetTechs and player:GetTechs()
    if not (techs and techs.HasTech and techs.CanResearch and techs.GetResearchingTech
        and techs.SetResearchingTech and GameInfo.Technologies and GameInfo.TechnologyPrereqs) then return end
    activeLane, activeFounding, activeFull = techLane(choice, enabled, mode, techs), choice and choice.job == "FOUND", choice and choice.full
    if chartOcean(player, activeLane, choice) then activeLane = "ocean" end
    local order = researchOrder(player:GetID(), techs, choice and choice.lastPoint)
    if order then techs:SetResearchingTech(order) end
end
