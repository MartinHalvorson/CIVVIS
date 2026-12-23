-- What a space race needs. The game's own AI researches everything: 16 of 19
-- recorded science winners held all 77 technologies when they won, and the
-- launches up to Mars rest on 55 of them, half the total cost. So a rival on an
-- expensive technology that no launch needs is put on the cheapest one that a
-- launch does. This is the choice a player makes on the research screen: only a
-- technology the game lets this rival research now, and nothing is given.
local marsTechs
local function toMars()
    if marsTechs then return marsTechs end
    local before, found = {}, {}
    for row in GameInfo.TechnologyPrereqs() do
        before[row.Technology] = before[row.Technology] or {}
        table.insert(before[row.Technology], row.PrereqTech)
    end
    local function need(name)
        local info = GameInfo.Technologies[name]
        if not info or found[info.Index] then return end
        found[info.Index] = info
        for _, prereq in ipairs(before[name] or {}) do need(prereq) end
    end
    for _, name in ipairs({"TECH_ROCKETRY", "TECH_SATELLITES", "TECH_NANOTECHNOLOGY"}) do need(name) end
    marsTechs = found
    return found
end

-- The Future Era's prerequisites are drawn for each game and hidden until a
-- player uncovers them. Only the interface knows which this rival can see, so
-- the report's context answers (ExposedMembers.CivvisRivalsBeyond). Without it
-- the last two launches wait until the game offers their own technology.
local beyondMars = {"TECH_SMART_MATERIALS", "TECH_OFFWORLD_MISSION"}
local function pastMars(id, techs)
    local found = {}
    local shown = ExposedMembers and ExposedMembers.CivvisRivalsBeyond
    local ok, list = pcall(shown or error, id)
    if ok and list then
        for _, index in ipairs(list) do found[index] = GameInfo.Technologies[index] end
        return found
    end
    for _, name in ipairs(beyondMars) do
        local info = GameInfo.Technologies[name]
        if info and not techs:HasTech(info.Index) then found[info.Index] = info return found end
    end
    return found
end

-- Early technologies are cheap and feed growth. They stay the AI's own choice.
local expensiveTech = 1000
local function researchOrder(id, techs)
    local needed, missing = toMars(), false
    for index in pairs(needed) do
        if not techs:HasTech(index) then missing = true break end
    end
    if not missing then needed = pastMars(id, techs) end
    local now = techs:GetResearchingTech()
    local current = now and now >= 0 and GameInfo.Technologies[now]
    if current and (needed[now] or current.Cost < expensiveTech) then return nil end
    local best
    for index, info in pairs(needed) do
        if not techs:HasTech(index) and techs:CanResearch(index) and (not best or info.Cost < best.Cost
            or info.Cost == best.Cost and index < best.Index) then best = info end
    end
    return best and best.Cost >= expensiveTech and best.Index or nil
end

local function directResearch(player, choice, enabled)
    if not enabled.moonshot or choice.lane == "siege" then return end
    local techs = player:GetTechs()
    if not (techs and techs.CanResearch and techs.GetResearchingTech and techs.SetResearchingTech
        and GameInfo.TechnologyPrereqs) then return end
    local order = researchOrder(player:GetID(), techs)
    if order then techs:SetResearchingTech(order) end
end
