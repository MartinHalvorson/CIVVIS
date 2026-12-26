-- Direct technology progression for computer opponents, tailored to each
-- victory specialty. The game's own AI researches everything: 16 of 19
-- recorded science winners held all 77 technologies when they won. Expanding
-- each lane's milestone chain through `GameInfo.TechnologyPrereqs()` skips
-- off-path branches (49%-87% of total tree science saved in Gathering Storm).
-- A rival on a technology past the cheap opening ones that its next goal does
-- not need is put on the cheapest one that it does. This is the choice a player
-- makes on the research screen: only a technology the game lets this rival
-- research now (`CanResearch`), and nothing is given.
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

local function toMars()
    return techPath("moonshot")
end

-- The Future Era's prerequisites are drawn for each game and hidden until a
-- player uncovers them. Only the interface knows what this rival can see, so
-- the report's context answers (ExposedMembers.CivvisRivalsBeyond), and without
-- its answer nothing is ordered.
local function pastMars(id, techs)
    local found, shown = {}, ExposedMembers and ExposedMembers.CivvisRivalsBeyond
    if not shown then return found end
    local path, visible = shown(id)
    for _, index in ipairs(path or {}) do found[index] = GameInfo.Technologies[index] end
    if not techs or not visible then return found end

    -- Offworld Mission can be visible while one of its prerequisites is
    -- hidden. The report adds Information Era branches to the search in
    -- that case. A Future technology on the path is a known step toward
    -- lasers. Take it first if the chooser offers it.
    local smart = GameInfo.Technologies.TECH_SMART_MATERIALS
    local lasers = smart and techs:HasTech(smart.Index)
    local preferred, ready, steps = {}, false, {}
    for index, info in pairs(found) do
        local name = info.TechnologyType
        if info.EraType == "ERA_FUTURE" then
            if not lasers then return found end
            if techs:CanResearch(index) then steps[index] = info end
        elseif name ~= "TECH_STEALTH_TECHNOLOGY" and name ~= "TECH_TELECOMMUNICATIONS" then
            preferred[index] = info
            ready = ready or techs:CanResearch(index)
        end
    end
    if next(steps) then return steps end
    -- Look for Smart Materials through Nanotechnology, Robotics and
    -- Nuclear Fusion. Once we have it, the next discovery needed for
    -- lasers often lies beyond a Future technology already in view.
    if ready and not lasers then return preferred end

    local open = {}
    for _, index in ipairs(visible) do
        if techs:CanResearch(index) then open[index] = GameInfo.Technologies[index] end
    end
    if next(open) then return open end
    return ready and preferred or found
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
    if next(shown) == nil then return {} end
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

-- The first technologies are cheap and feed growth. They stay the AI's own choice,
-- except Astrology while a Religious rival is still racing for a Great Prophet.
local expensiveTech = 120
local activeLane, activeFounding

local function nextGoal(id, techs)
    local lane = activeLane or "moonshot"
    if activeFounding then
        local astrology = GameInfo.Technologies.TECH_ASTROLOGY
        if astrology and not techs:HasTech(astrology.Index) then
            return {[astrology.Index] = astrology}, 0
        end
    end
    for _, stage in ipairs(techPath(lane)) do
        for index in pairs(stage) do
            if not techs:HasTech(index) then return stage, expensiveTech end
        end
    end
    if lane == "moonshot" then return pastMars(id, techs), expensiveTech end
    if lane == "swing" then return pastSeasteads(id, techs), expensiveTech end
    return {}, expensiveTech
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
    if current and (needed[now] or current.Cost < floor) then return nil end
    local best
    for index, info in pairs(needed) do
        if not techs:HasTech(index) and techs:CanResearch(index) and (not best or info.Cost < best.Cost
            or info.Cost == best.Cost and index < best.Index) then best = info end
    end
    return best and (current or best.Cost >= floor) and best.Index or nil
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
local function chartOcean(player, lane, choice)
    if lane ~= "swing" and lane ~= "holy" then return false end
    if choice.support == "GUARD" or choice.lastPoint or choice.job == "FOUND"
        or not trained(player, "TECH_SHIPBUILDING") or trained(player, "TECH_CARTOGRAPHY")
        or not GameInfo.Technologies.TECH_CARTOGRAPHY then return false end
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
    local shuffled = GameConfiguration.GetValue("GAMEMODE_TREE_RANDOMIZER")
    if shuffled and tonumber(shuffled) ~= 0 then return end
    local techs = player and player.GetTechs and player:GetTechs()
    if not (techs and techs.HasTech and techs.CanResearch and techs.GetResearchingTech
        and techs.SetResearchingTech and GameInfo.Technologies and GameInfo.TechnologyPrereqs) then return end
    if choice and choice.lane == "siege" and enabled and enabled.moonshot and not techGoals[mode] then return end
    activeLane, activeFounding = techLane(choice, enabled, mode, techs), choice and choice.job == "FOUND"
    if chartOcean(player, activeLane, choice) then activeLane = "ocean" end
    local order = researchOrder(player:GetID(), techs, choice and choice.lastPoint)
    if order then techs:SetResearchingTech(order) end
end
