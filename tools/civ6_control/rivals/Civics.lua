-- Direct civic progression for computer opponents. Stock Civ VI AI wanders
-- across the Civic tree, spending Culture on off-path branches before key
-- governments, economic spikes and victory civics. A rival on a civic past
-- the Ancient Era that its next goal does not need is moved to the cheapest
-- civic that it does. This is the choice a player makes on the civics screen:
-- only a civic the game lets this rival progress now (`CanProgress`), and
-- nothing is given.
--
-- Shipped Civ VI API lines:
--   DLC/BlackDeathScenario/Scripts/BlackDeathScenario.lua:98,184-190
--     (`pCulture:SetProgressingCivic` taking `.Index`)
--   Base/Assets/UI/Choosers/CivicsChooser.lua:68,325 (`CanProgress`, `GetProgressingCivic`)
--   Base/Assets/UI/Screens/CivicsTree.lua:1251,1274,1279,2364 (`HasCivic`, `CivicPrereqs`)
--   Base/Assets/Gameplay/Data/Schema/01_GameplaySchema.sql:639 (`CivicPrereqs`)
--   DLC/TreeRandomizer/Data/TreeRandomizer_ConfigData.xml:4-6 (`GAMEMODE_TREE_RANDOMIZER`)
local civicGoals = {
    moonshot = {
        "CIVIC_POLITICAL_PHILOSOPHY",
        "CIVIC_FEUDALISM",
        "CIVIC_THE_ENLIGHTENMENT",
        "CIVIC_IDEOLOGY",
        "CIVIC_CLASS_STRUGGLE",
        "CIVIC_SPACE_RACE",
        "CIVIC_GLOBALIZATION",
        "CIVIC_SYNTHETIC_TECHNOCRACY",
    },
    tourist = {
        "CIVIC_POLITICAL_PHILOSOPHY",
        "CIVIC_FEUDALISM",
        "CIVIC_HUMANISM",
        "CIVIC_NATURAL_HISTORY",
        "CIVIC_CONSERVATION",
        "CIVIC_CULTURAL_HERITAGE",
        "CIVIC_COLD_WAR",
        "CIVIC_SOCIAL_MEDIA",
        "CIVIC_ENVIRONMENTALISM",
    },
    holy = {
        "CIVIC_POLITICAL_PHILOSOPHY",
        "CIVIC_THEOLOGY",
        "CIVIC_FEUDALISM",
        "CIVIC_REFORMED_CHURCH",
        "CIVIC_THE_ENLIGHTENMENT",
        "CIVIC_IDEOLOGY",
    },
    swing = {
        "CIVIC_POLITICAL_PHILOSOPHY",
        "CIVIC_FEUDALISM",
        "CIVIC_DIPLOMATIC_SERVICE",
        "CIVIC_CIVIL_ENGINEERING",
        "CIVIC_IDEOLOGY",
        "CIVIC_SUFFRAGE",
        "CIVIC_GLOBALIZATION",
        "CIVIC_NEAR_FUTURE_GOVERNANCE",
    },
    siege = {
        "CIVIC_POLITICAL_PHILOSOPHY",
        "CIVIC_FEUDALISM",
        "CIVIC_MERCENARIES",
        "CIVIC_NATIONALISM",
        "CIVIC_MOBILIZATION",
        "CIVIC_TOTALITARIANISM",
    },
    score = {
        "CIVIC_POLITICAL_PHILOSOPHY",
        "CIVIC_FEUDALISM",
        "CIVIC_THE_ENLIGHTENMENT",
        "CIVIC_IDEOLOGY",
        "CIVIC_GLOBALIZATION",
    },
}

local civicBefore, civicStages
local function civicPath(lane)
    if not civicBefore then
        civicBefore, civicStages = {}, {}
        for row in GameInfo.CivicPrereqs() do
            civicBefore[row.Civic] = civicBefore[row.Civic] or {}
            table.insert(civicBefore[row.Civic], row.PrereqCivic)
        end
    end
    if civicStages[lane] then return civicStages[lane] end
    local stages = {}
    for _, goal in ipairs(civicGoals[lane] or civicGoals.score) do
        local found = {}
        local function need(name)
            local info = GameInfo.Civics[name]
            if not info or found[info.Index] then return end
            found[info.Index] = info
            for _, prereq in ipairs(civicBefore[name] or {}) do need(prereq) end
        end
        need(goal)
        if next(found) ~= nil then table.insert(stages, found) end
    end
    civicStages[lane] = stages
    return stages
end

-- Gathering Storm's Future Era civic prerequisites are drawn per game and
-- hidden until uncovered. Only the UI context reads `GetActiveCivicNodes` and
-- `IsCivicRevealed` (CivicsTree.lua:1423-1424, :1619-1623), so the report
-- answers via `ExposedMembers.CivvisRivalsBeyondCivics` for Diplomatic seats
-- chasing Global Warming Mitigation (+1 Diplomatic Victory Point).
local function pastCivics(id, lane)
    if lane ~= "swing" then return {} end
    local found, shown = {}, ExposedMembers and ExposedMembers.CivvisRivalsBeyondCivics
    for _, index in ipairs(shown and shown(id) or {}) do found[index] = GameInfo.Civics[index] end
    return found
end

local function nextCivic(id, lane, culture)
    for _, stage in ipairs(civicPath(lane)) do
        for index in pairs(stage) do
            if not culture:HasCivic(index) then return stage end
        end
    end
    return pastCivics(id, lane)
end

-- Keep Ancient Era openings. Once the first government is available, a
-- founder blocked on its first Temple can also pick a cheap prerequisite.
local expensiveCivic = 110
local function civicOrder(id, lane, culture, temple)
    local now = culture:GetProgressingCivic()
    if type(now) ~= "number" or now < -1 then return end
    local current = now >= 0 and GameInfo.Civics[now]
    if now >= 0 and not current then return end
    local pp, theology = GameInfo.Civics.CIVIC_POLITICAL_PHILOSOPHY, GameInfo.Civics.CIVIC_THEOLOGY
    local waiting = temple and pp and theology and culture:HasCivic(pp.Index) and not culture:HasCivic(theology.Index)
    -- Use the existing holy path just until Theology. The saved plan stays
    -- intact, including when another lane is defending a founded religion.
    local needed = nextCivic(id, waiting and "holy" or lane, culture)
    if current and needed[now] then return end
    if waiting and current then
        local turns = culture.GetTurnsLeft and culture:GetTurnsLeft()
        if type(turns) ~= "number" or turns <= 1 then return end
    elseif current and current.Cost < expensiveCivic then
        return
    end
    local best
    for index, info in pairs(needed) do
        if not culture:HasCivic(index) and culture:CanProgress(index) == true and (not best or info.Cost < best.Cost
            or info.Cost == best.Cost and index < best.Index) then best = info end
    end
    return best and (waiting or current or best.Cost >= expensiveCivic) and best.Index or nil
end

local function civicLane(choice, enabled)
    local lane = choice and choice.lane
    if not lane then return enabled and enabled.moonshot and "moonshot" or "score" end
    if lane ~= "score" and enabled and not enabled[lane] then return "score" end
    return civicGoals[lane] and lane or "score"
end

-- Some player reads are only available in the UI. Reject a stale view of
-- the current civic. No game objects or commands cross this boundary.
local function civicView(id, culture, choices, temple)
    local native = culture.HasCivic and culture.CanProgress and culture.GetProgressingCivic
    if native and (not temple or culture.GetTurnsLeft) then return culture end
    local state = choices and choices(id)
    -- Only interrupting another civic for Theology needs a timer. A missing
    -- timer must not disable ordinary native choices or leave an idle slot.
    if not state then return native and culture or nil end
    if culture.GetProgressingCivic and culture:GetProgressingCivic() ~= state.now then return end
    return {
        GetProgressingCivic = function() return state.now end,
        GetTurnsLeft = function() return state.turns end,
        HasCivic = function(_, i) return state[i] == "known" end,
        CanProgress = function(_, i) return state[i] == "available" end,
    }
end

local function directCivics(player, choice, enabled, choices)
    -- The Tech and Civic Shuffle mode draws a tree of its own, partly hidden.
    local shuffled = GameConfiguration.GetValue("GAMEMODE_TREE_RANDOMIZER")
    if shuffled and tonumber(shuffled) ~= 0 then return end
    local culture = player and player.GetCulture and player:GetCulture()
    if not (culture and culture.SetProgressingCivic and GameInfo.Civics and GameInfo.CivicPrereqs) then return end
    local temple = choice and choice.needsTheology and enabled and enabled.holy
    if temple and choice.support == "GUARD" then return end
    local id = player:GetID()
    local view = civicView(id, culture, choices, temple)
    if not view then return end
    local lane = civicLane(choice, enabled)
    local order = civicOrder(id, lane, view, temple)
    if order and (view == culture or not culture.CanProgress or culture:CanProgress(order) == true) then
        culture:SetProgressingCivic(order)
    end
end
