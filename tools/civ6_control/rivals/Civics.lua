-- A rival's late government, through its civics. Civ VI's own AI changes to every
-- government it unlocks, also from a better one. Left alone, nearly every rival in
-- our Deity test games took Totalitarianism right after Ideology and then built its
-- schools and rockets under Fascism, which helps armies. Class Struggle costs the
-- same, and Communism adds 0.6 Production a citizen and 10% Science in every city.
--
-- So once a rival has Ideology it takes Class Struggle, in the race for space then
-- Synthetic Technocracy (30% on city projects), and after that no civic that would
-- change its government again. The game sometimes falls back to an early government
-- all the same, and going back to one it has had costs three turns of Anarchy. Then
-- it is free to take the next modern one. A rival that lives by war keeps its own
-- choices. A list of earlier goals cost our test rivals 13% of their Culture.
-- Before Ideology a founder under pressure can seek Theology. Otherwise
-- take a first six-slot government only when its civic is already cheap.
--
-- This is the choice a player makes on the civics screen: only a civic the chooser
-- offers this rival now (`CanProgress`), and nothing is given. That question exists
-- on the interface side alone, like the one after the present government: in the
-- game script a culture object has neither, so the report asks them.
--
-- Shipped Civ VI API lines:
--   DLC/BlackDeathScenario/Scripts/BlackDeathScenario.lua:98,184-190
--     (`pCulture:SetProgressingCivic` taking `.Index`)
--   Base/Assets/UI/Choosers/CivicsChooser.lua:68,325 (`CanProgress`, `GetProgressingCivic`)
--   Base/Assets/Gameplay/Data/Schema/01_GameplaySchema.sql:639 (`CivicPrereqs`)
--   DLC/TreeRandomizer/Data/TreeRandomizer_ConfigData.xml:4-6 (`GAMEMODE_TREE_RANDOMIZER`)
local function civicOpen(id, index)
    local ask = ExposedMembers and ExposedMembers.CivvisRivalsCivicOpen
    return ask ~= nil and ask(id, index) == true
end

-- Does it have a government of the Modern Era or later?
local function modernGovernment(id)
    local ask = ExposedMembers and ExposedMembers.CivvisRivalsModern
    return ask ~= nil and ask(id) == true
end

-- The next government civic to reach, or nil when the rival has the one it should keep.
local function governmentGoal(culture, space)
    for _, name in ipairs({"CIVIC_CLASS_STRUGGLE", space and "CIVIC_SYNTHETIC_TECHNOCRACY" or nil}) do
        local info = GameInfo.Civics[name]
        if info and not culture:HasCivic(info.Index) then return info end
    end
end

local civicBefore, civicGoverns
local function civicTree()
    if civicBefore then return end
    civicBefore, civicGoverns = {}, {}
    for row in GameInfo.CivicPrereqs() do
        civicBefore[row.Civic] = civicBefore[row.Civic] or {}
        table.insert(civicBefore[row.Civic], row.PrereqCivic)
    end
    for row in GameInfo.Governments() do
        if row.PrereqCivic then civicGoverns[row.PrereqCivic] = true end
    end
end

local function civicOrder(id, culture, space, lastPoint, theology, early)
    local now = culture:GetProgressingCivic()
    if early and not theology then
        local ask = ExposedMembers and ExposedMembers.CivvisRivalsShortGovernment
        if not ask or read(culture, "CivicCompletedThisTurn") ~= true then return end
        if now and now >= 0 and not culture:HasCivic(now)
            and read(culture, "GetTurnsLeftOnCurrentCivic", 0) <= 1 then return end
        return ask(id, now)
    end
    -- Finish what is a turn away. Never guess how much work is left.
    if theology and now and now >= 0 and read(culture, "GetTurnsLeftOnCurrentCivic", 0) <= 1 then return nil end
    -- CIVIC_MITIGATION_GRANT_DIPLOVP gives one point on completion.
    local point = lastPoint and GameInfo.Civics.CIVIC_GLOBAL_WARMING_MITIGATION
    if point and not culture:HasCivic(point.Index) then
        if now == point.Index then return nil end
        if civicOpen(id, point.Index) then return point.Index end
    end
    civicTree()
    local current = now and now >= 0 and GameInfo.Civics[now]
    local goal, wanted = theology or governmentGoal(culture, space), {}
    local function need(name)
        local info = GameInfo.Civics[name]
        if not info or wanted[info.Index] then return end
        wanted[info.Index] = info
        for _, before in ipairs(civicBefore[name] or {}) do need(before) end
    end
    if goal then
        need(goal.CivicType)
        if current and wanted[now] then return nil end
    else
        if not (current and civicGoverns[current.CivicType] and modernGovernment(id)) then return nil end
        for row in GameInfo.Civics() do
            if not civicGoverns[row.CivicType] then wanted[row.Index] = row end
        end
    end
    local best
    for index, info in pairs(wanted) do
        if not culture:HasCivic(index) and civicOpen(id, index) and (not best or info.Cost < best.Cost
            or info.Cost == best.Cost and index < best.Index) then best = info end
    end
    return best and best.Index
end

local function directCivics(player, choice)
    -- The Tech and Civic Shuffle mode draws a tree of its own, partly hidden.
    local shuffled = GameConfiguration.GetValue("GAMEMODE_TREE_RANDOMIZER")
    if shuffled and tonumber(shuffled) ~= 0 then return end
    local culture = player and player.GetCulture and player:GetCulture()
    local ideology = GameInfo.Civics and GameInfo.Civics.CIVIC_IDEOLOGY
    if not (culture and culture.HasCivic and culture.GetProgressingCivic and culture.SetProgressingCivic
        and ideology and GameInfo.CivicPrereqs and GameInfo.Governments) then return end
    local lane = choice and choice.lane
    if not lane or lane == "siege" then return end
    local theology
    local early = not culture:HasCivic(ideology.Index)
    if early then
        local feudalism = GameInfo.Civics.CIVIC_FEUDALISM
        if not (feudalism and culture:HasCivic(feudalism.Index)) then return end
        if choice.needsTheology then
            theology = GameInfo.Civics.CIVIC_THEOLOGY
            if not theology or culture:HasCivic(theology.Index) then return end
        end
    end
    local order = civicOrder(player:GetID(), culture, lane == "moonshot", choice.lastPoint, theology, early)
    if order then culture:SetProgressingCivic(order) end
end
