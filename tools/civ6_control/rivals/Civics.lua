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
-- Make targeted exceptions when the empire already has the districts
-- that can use a specialist's next civic.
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

local function specialistCivic(player, choice)
    if choice.support == "GUARD" or choice.lastPoint then return end
    local function missing(key)
        if not enacted(player, key) then return GameInfo.Civics[key] end
    end
    if choice.job == "TOUR" and enacted(player, "CIVIC_HUMANISM") then
        return missing("CIVIC_CULTURAL_HERITAGE") or missing("CIVIC_ENVIRONMENTALISM")
            or missing("CIVIC_SOCIAL_MEDIA")
    end
    local districts = read(player, "GetDistricts")
    if not (districts and districts.Members) then return end
    if choice.mode == "holy" and choice.job == "TEMPLE" and enacted(player, "CIVIC_FEUDALISM") then
        replacements()
        for _, district in districts:Members() do
            local row = GameInfo.Districts[district:GetType()]
            if row and districtFields[row.DistrictType] == "sites" and read(district, "IsComplete", true)
                and not read(district, "IsPillaged", false) then return missing("CIVIC_THEOLOGY") end
        end
    end
    local statue = GameInfo.Buildings.BUILDING_STATUE_LIBERTY
    local statueCivic = statue and (statue.PrereqCivic or (not statue.PrereqTech and "CIVIC_CIVIL_ENGINEERING"))
    if choice.lane == "swing" and statueCivic and not enacted(player, statueCivic)
        and not Game:GetProperty("CivvisRivalsLiberty1") and (enacted(player, "CIVIC_DIVINE_RIGHT")
        or enacted(player, "CIVIC_EXPLORATION") or enacted(player, "CIVIC_REFORMED_CHURCH")) then
        local ports = {DISTRICT_HARBOR = true}
        for row in GameInfo.DistrictReplaces() do
            if row.ReplacesDistrictType == "DISTRICT_HARBOR" then ports[row.CivUniqueDistrictType] = true end
        end
        for _, district in districts:Members() do
            local row = GameInfo.Districts[district:GetType()]
            if row and ports[row.DistrictType] then return missing(statueCivic) end
        end
    end
end

local function civicOrder(id, culture, space, lastPoint, priority)
    local now = culture:GetProgressingCivic()
    -- Finish what is a turn away. Never guess how much work is left.
    if priority and now and now >= 0 and read(culture, "GetTurnsLeftOnCurrentCivic", 0) <= 1 then return nil end
    -- CIVIC_MITIGATION_GRANT_DIPLOVP gives one point on completion.
    local point = lastPoint and GameInfo.Civics.CIVIC_GLOBAL_WARMING_MITIGATION
    if point and not culture:HasCivic(point.Index) then
        if now == point.Index then return nil end
        if civicOpen(id, point.Index) then return point.Index end
    end
    civicTree()
    local current = now and now >= 0 and GameInfo.Civics[now]
    local goal, wanted = priority or governmentGoal(culture, space), {}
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
    if (shuffled and tonumber(shuffled) ~= 0)
        or (GameCapabilities ~= nil and GameCapabilities.HasCapability ~= nil
            and GameCapabilities.HasCapability("CAPABILITY_TREE_RANDOMIZER") == true) then return end
    local culture = player and player.GetCulture and player:GetCulture()
    local ideology = GameInfo.Civics and GameInfo.Civics.CIVIC_IDEOLOGY
    if not (culture and culture.HasCivic and culture.GetProgressingCivic and culture.SetProgressingCivic
        and ideology and GameInfo.CivicPrereqs and GameInfo.Governments) then return end
    local lane = choice and choice.lane
    if not lane or lane == "siege" then return end
    local priority
    if not culture:HasCivic(ideology.Index) then
        if choice.needsTheology and enacted(player, "CIVIC_FEUDALISM") and not enacted(player, "CIVIC_THEOLOGY") then
            priority = GameInfo.Civics.CIVIC_THEOLOGY
        end
        priority = priority or specialistCivic(player, choice)
        if not priority then return end
    elseif enacted(player, "CIVIC_CLASS_STRUGGLE") or enacted(player, "CIVIC_SUFFRAGE") then
        priority = specialistCivic(player, choice)
    end
    local order = civicOrder(player:GetID(), culture, lane == "moonshot", choice.lastPoint, priority)
    if order then culture:SetProgressingCivic(order) end
end
