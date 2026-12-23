-- What a space race needs. The game's own AI researches everything: 16 of 19
-- recorded science winners held all 77 technologies when they won. In
-- Gathering Storm the launches up to Mars need 55 of those, half the cost. A rival on an
-- expensive technology that the next launch does not need is put on the cheapest
-- one that it does. This is the choice a player makes on the research screen:
-- only a technology the game lets this rival research now, and nothing is given.
--
-- One launch at a time, Rocketry first: the spaceport takes about 14 turns, and
-- the later launches' technologies are finished meanwhile.
local launches
local function toMars()
    if launches then return launches end
    local before, stages = {}, {}
    for row in GameInfo.TechnologyPrereqs() do
        before[row.Technology] = before[row.Technology] or {}
        table.insert(before[row.Technology], row.PrereqTech)
    end
    for _, launch in ipairs({"TECH_ROCKETRY", "TECH_SATELLITES", "TECH_NANOTECHNOLOGY"}) do
        local found = {}
        local function need(name)
            local info = GameInfo.Technologies[name]
            if not info or found[info.Index] then return end
            found[info.Index] = info
            for _, prereq in ipairs(before[name] or {}) do need(prereq) end
        end
        need(launch)
        -- The base game and Rise and Fall send three modules to Mars.
        -- Nanotechnology covers Hydroponics. The other two have their own branches.
        if launch == "TECH_NANOTECHNOLOGY" and GameInfo.Projects then
            for _, key in ipairs({"PROJECT_LAUNCH_MARS_REACTOR", "PROJECT_LAUNCH_MARS_HABITATION"}) do
                local project = GameInfo.Projects[key]
                if project and project.PrereqTech then need(project.PrereqTech) end
            end
        end
        table.insert(stages, found)
    end
    launches = stages
    return stages
end

-- The Future Era's prerequisites are drawn for each game and hidden until a
-- player uncovers them. Only the interface knows what this rival can see, so
-- the report's context answers (ExposedMembers.CivvisRivalsBeyond), and without
-- its answer nothing is ordered.
local function pastMars(id)
    local found, shown = {}, ExposedMembers and ExposedMembers.CivvisRivalsBeyond
    for _, index in ipairs(shown and shown(id) or {}) do found[index] = GameInfo.Technologies[index] end
    return found
end

local function nextLaunch(id, techs)
    for _, stage in ipairs(toMars()) do
        for index in pairs(stage) do
            if not techs:HasTech(index) then return stage end
        end
    end
    return pastMars(id)
end

-- Early technologies are cheap and feed growth. They stay the AI's own choice.
local expensiveTech = 1000
local function researchOrder(id, techs)
    local needed, now = nextLaunch(id, techs), techs:GetResearchingTech()
    local current = now and now >= 0 and GameInfo.Technologies[now]
    if current and (needed[now] or current.Cost < expensiveTech) then return nil end
    local best
    for index, info in pairs(needed) do
        if not techs:HasTech(index) and techs:CanResearch(index) and (not best or info.Cost < best.Cost
            or info.Cost == best.Cost and index < best.Index) then best = info end
    end
    return best and (current or best.Cost >= expensiveTech) and best.Index or nil
end

local function directResearch(player, choice, enabled)
    if not enabled.moonshot or choice.lane == "siege" then return end
    -- The Tech and Civic Shuffle mode draws a tree of its own, partly hidden.
    local shuffled = GameConfiguration.GetValue("GAMEMODE_TREE_RANDOMIZER")
    if shuffled and tonumber(shuffled) ~= 0 then return end
    local techs = player:GetTechs()
    if not (techs and techs.CanResearch and techs.GetResearchingTech and techs.SetResearchingTech
        and GameInfo.TechnologyPrereqs) then return end
    local order = researchOrder(player:GetID(), techs)
    if order then techs:SetResearchingTech(order) end
end
