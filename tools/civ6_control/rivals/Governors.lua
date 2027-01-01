-- Legal, zero-cheat Governor title, promotion, and city-assignment steering for
-- a CIVVIS rival, tailored to its specialty lane and military defense state.
--
-- Shipped Civ VI API audit (verified against GameCore_XP1.dll, GameCore_XP2.dll,
-- GameCore_XP2_FinalRelease.map, Civ6_Exe_Child, and shipped Expansion1/2 UI):
--   Gameplay context (`Lua_IPlayerGovernors.obj`) exposes ONLY `GetGovernorPoints`,
--   `GetGovernorPointsSpent`, and `ChangeGovernorPoints` (which grants free titles
--   and is NEVER called here).
--   InGame UI context (`Cache_Lua_IPlayerGovernors.obj`, `XP2_Cache_Lua_IPlayerGovernors.obj`,
--   `Cache_Lua_IGovernor.obj`) exposes the read/query methods on `player:GetGovernors()`:
--     `DLC/Expansion2/UI/Additions/GovernorPanel.lua:54-108,540-583`
--     `DLC/Expansion2/UI/Additions/GovernorDetailsPanel.lua:60-97,159-212,337-381`
--     `DLC/Expansion1/UI/Additions/GovernorAssignmentChooser.lua:179-180,377-380`
--     `DLC/Expansion2/UI/Additions/GovernorAssignmentChooser.lua:179-180,377,402-405`
--     `DLC/Expansion1/Data/Expansion1_Governors.xml` & `DLC/Expansion2/Data/Expansion2_Governors.xml`
--   Operations submitted via `UI.RequestPlayerOperation(id, PlayerOperations.*, params)`:
--     * Query methods (`HasGovernor`, `GetGovernor`, `CanEverAppointGovernor`,
--       `CanAppointGovernor`, `CanEarnPromotion`, `CanAssignGovernor`, `HasPromotion`)
--       take `.Hash`.
--     * Operation parameters (`PARAM_GOVERNOR_TYPE`, `PARAM_GOVERNOR_PROMOTION_TYPE`,
--       `PARAM_PLAYER_ONE`, `PARAM_CITY_DEST`) take row `.Index` and city/player IDs
--       (NEVER `.Hash`, which crashes GameCore).
--
-- Ruleset safety & zero-cheat guarantees:
--   * Base Game (`RULESET_STANDARD`) lacks `GameInfo.Governors` and `player:GetGovernors()`:
--     returns nil cleanly with zero errors.
--   * Never calls `ChangeGovernorPoints` or grants titles; appoints/promotes ONLY when
--     `GetGovernorPoints() - GetGovernorPointsSpent() > 0` and engine checks allow it.
--   * Enforces `GameInfo.GovernorPromotionSets`, `GameInfo.GovernorPromotionPrereqs`,
--     and `CanEarnPromotion(gov.Hash, promo.Hash)` before requesting any promotion.
--   * Issues at most one asynchronous player operation per rival per turn.

local governorLaneAliases = {
    science = "moonshot",
    culture = "tourist",
    domination = "siege",
    religion = "holy",
    diplo = "swing",
    diplomacy = "swing",
    moonshot = "moonshot",
    tourist = "tourist",
    siege = "siege",
    holy = "holy",
    swing = "swing",
    score = "score",
}

-- Ordered appointment (`promo == nil`) and promotion (`promo ~= nil`) steps per lane.
-- Every identifier matches shipped Expansion1/Expansion2 Governors XML (`Governors`
-- and `GovernorPromotions`). Promotions moved between governors across rulesets
-- (such as `GOVERNOR_PROMOTION_MERCHANT_CURATOR`, on Reyna in R&F and Pingala in GS)
-- are dynamically filtered via `GameInfo.GovernorPromotionSets`.
local governorPlans = {
    moonshot = {
        {gov = "GOVERNOR_THE_EDUCATOR"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_GRANTS"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_EXPEDITION"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_SPACE_INITIATIVE"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_SURPLUS_LOGISTICS"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_INDUSTRIALIST"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_VERTICAL_INTEGRATION"},
        {gov = "GOVERNOR_THE_BUILDER"},
        {gov = "GOVERNOR_THE_BUILDER", promo = "GOVERNOR_PROMOTION_ZONING_COMMISSIONER"},
    },
    tourist = {
        {gov = "GOVERNOR_THE_EDUCATOR"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_GRANTS"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_MERCHANT_CURATOR"},
        {gov = "GOVERNOR_THE_BUILDER"},
        {gov = "GOVERNOR_THE_BUILDER", promo = "GOVERNOR_PROMOTION_ZONING_COMMISSIONER"},
        {gov = "GOVERNOR_THE_BUILDER", promo = "GOVERNOR_PROMOTION_REINFORCED_INFRASTRUCTURE"},
        {gov = "GOVERNOR_THE_BUILDER", promo = "GOVERNOR_PROMOTION_PARKS_RECREATION"},
        {gov = "GOVERNOR_THE_CARDINAL"},
        {gov = "GOVERNOR_THE_AMBASSADOR"},
    },
    siege = {
        {gov = "GOVERNOR_THE_DEFENDER"},
        {gov = "GOVERNOR_THE_DEFENDER", promo = "GOVERNOR_PROMOTION_GARRISON_COMMANDER"},
        {gov = "GOVERNOR_THE_DEFENDER", promo = "GOVERNOR_PROMOTION_EMBRASURE"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_EXPEDITION"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_BLACK_MARKETEER"},
        {gov = "GOVERNOR_THE_EDUCATOR"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_GRANTS"},
    },
    holy = {
        {gov = "GOVERNOR_THE_CARDINAL"},
        {gov = "GOVERNOR_THE_CARDINAL", promo = "GOVERNOR_PROMOTION_CARDINAL_LAYING_ON_OF_HANDS"},
        {gov = "GOVERNOR_THE_CARDINAL", promo = "GOVERNOR_PROMOTION_CARDINAL_CITADEL_OF_GOD"},
        {gov = "GOVERNOR_THE_CARDINAL", promo = "GOVERNOR_PROMOTION_CARDINAL_PATRON_SAINT"},
        {gov = "GOVERNOR_THE_EDUCATOR"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_GRANTS"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_EXPEDITION"},
    },
    swing = {
        {gov = "GOVERNOR_THE_AMBASSADOR"},
        {gov = "GOVERNOR_THE_EDUCATOR"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_GRANTS"},
        {gov = "GOVERNOR_THE_AMBASSADOR", promo = "GOVERNOR_PROMOTION_AMBASSADOR_EMISSARY"},
        {gov = "GOVERNOR_THE_AMBASSADOR", promo = "GOVERNOR_PROMOTION_LOCAL_INFORMANTS"},
        {gov = "GOVERNOR_THE_AMBASSADOR", promo = "GOVERNOR_PROMOTION_AMBASSADOR_PUPPETEER"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_EXPEDITION"},
    },
    score = {
        {gov = "GOVERNOR_THE_EDUCATOR"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR"},
        {gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_GRANTS"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_EXPEDITION"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_SURPLUS_LOGISTICS"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_INDUSTRIALIST"},
        {gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_VERTICAL_INTEGRATION"},
        {gov = "GOVERNOR_THE_BUILDER"},
        {gov = "GOVERNOR_THE_BUILDER", promo = "GOVERNOR_PROMOTION_ZONING_COMMISSIONER"},
        {gov = "GOVERNOR_THE_DEFENDER"},
        {gov = "GOVERNOR_THE_DEFENDER", promo = "GOVERNOR_PROMOTION_GARRISON_COMMANDER"},
    },
}

local defenseSteps = {
    {gov = "GOVERNOR_THE_DEFENDER"},
    {gov = "GOVERNOR_THE_DEFENDER", promo = "GOVERNOR_PROMOTION_GARRISON_COMMANDER"},
    {gov = "GOVERNOR_THE_DEFENDER", promo = "GOVERNOR_PROMOTION_EMBRASURE"},
}

local governorDistrictKind, governorPalaceIndex
local function governorLookupTables()
    if governorDistrictKind then return governorDistrictKind, governorPalaceIndex end
    governorDistrictKind = {}
    local base = {
        DISTRICT_CAMPUS = "campus",
        DISTRICT_THEATER = "theater",
        DISTRICT_HOLY_SITE = "holy",
        DISTRICT_INDUSTRIAL_ZONE = "industry",
        DISTRICT_SPACEPORT = "spaceport",
        DISTRICT_CITY_CENTER = "center",
    }
    if GameInfo.Districts then
        for name, kind in pairs(base) do
            local row = GameInfo.Districts[name]
            if row and row.Index ~= nil then governorDistrictKind[row.Index] = kind end
        end
    end
    if GameInfo.DistrictReplaces and GameInfo.Districts then
        for row in GameInfo.DistrictReplaces() do
            local kind = base[row.ReplacesDistrictType]
            local own = kind and GameInfo.Districts[row.CivUniqueDistrictType]
            if own and own.Index ~= nil then governorDistrictKind[own.Index] = kind end
        end
    end
    local palace = GameInfo.Buildings and GameInfo.Buildings.BUILDING_PALACE
    governorPalaceIndex = palace and palace.Index or nil
    return governorDistrictKind, governorPalaceIndex
end

-- Build promotion membership (`sets[govType][promoType] = true`) and prereqs
-- (`prereqs[promoType] = {prereqType, ...}`) from the live ruleset database.
local function governorSchema()
    local sets, prereqs = {}, {}
    for row in GameInfo.GovernorPromotionSets() do
        if row and row.GovernorType and row.GovernorPromotion then
            sets[row.GovernorType] = sets[row.GovernorType] or {}
            sets[row.GovernorType][row.GovernorPromotion] = true
        end
    end
    for row in GameInfo.GovernorPromotionPrereqs() do
        if row and row.GovernorPromotionType and row.PrereqGovernorPromotion then
            local list = prereqs[row.GovernorPromotionType]
            if not list then
                list = {}
                prereqs[row.GovernorPromotionType] = list
            end
            list[#list + 1] = row.PrereqGovernorPromotion
        end
    end
    return sets, prereqs
end

local function isBaseAbility(promoRow)
    return promoRow and (promoRow.BaseAbility == true or promoRow.BaseAbility == 1 or promoRow.Level == 0)
end

-- Civ VI Governor promotion prereqs use OR semantics across multiple rows for
-- the same promotion (e.g. Grants requires Connoisseur OR Researcher).
local function prereqSatisfied(govObj, promoType, prereqs)
    local needed = prereqs[promoType]
    if not needed or #needed == 0 then return true end
    for _, reqType in ipairs(needed) do
        local reqRow = GameInfo.GovernorPromotions[reqType]
        if reqRow and reqRow.Hash ~= nil then
            if isBaseAbility(reqRow) or read(govObj, "HasPromotion", false, reqRow.Hash) == true then
                return true
            end
        end
    end
    return false
end

local function governorAvailableTitles(governors)
    local points = read(governors, "GetGovernorPoints", nil)
    local spent = read(governors, "GetGovernorPointsSpent", nil)
    if type(points) ~= "number" or type(spent) ~= "number" then return 0 end
    local available = points - spent
    return available > 0 and available or 0
end

local function canLegallyAppoint(governors, govRow)
    if not (govRow and govRow.Hash ~= nil and govRow.Index ~= nil) then return false end
    if governorAvailableTitles(governors) <= 0 then return false end
    if read(governors, "CanAppoint", false) ~= true then return false end
    if read(governors, "HasGovernor", true, govRow.Hash) ~= false then return false end
    if read(governors, "CanEverAppointGovernor", false, govRow.Hash) ~= true then return false end
    if governors.CanAppointGovernor and read(governors, "CanAppointGovernor", false, govRow.Hash) ~= true then
        return false
    end
    return true
end

local function canLegallyPromote(governors, govRow, promoRow, sets, prereqs)
    if not (govRow and govRow.Hash ~= nil and govRow.Index ~= nil) then return false end
    if not (promoRow and promoRow.Hash ~= nil and promoRow.Index ~= nil) then return false end
    if isBaseAbility(promoRow) then return false end
    if governorAvailableTitles(governors) <= 0 then return false end
    local allowed = sets[govRow.GovernorType]
    if not (allowed and allowed[promoRow.GovernorPromotionType]) then return false end
    if read(governors, "HasGovernor", false, govRow.Hash) ~= true then return false end
    local govObj = read(governors, "GetGovernor", nil, govRow.Hash)
    if not govObj then return false end
    if read(govObj, "HasPromotion", true, promoRow.Hash) ~= false then return false end
    if not prereqSatisfied(govObj, promoRow.GovernorPromotionType, prereqs) then return false end
    if read(governors, "CanEarnPromotion", false, govRow.Hash, promoRow.Hash) ~= true then return false end
    return true
end

local function cityFacts(city)
    local kinds, palace = governorLookupTables()
    local info = {
        pop = tonumber(read(city, "GetPopulation", 0)) or 0,
        siege = false, damage = 0,
        capital = false,
        campus = false, theater = false, holy = false, industry = false, spaceport = false,
    }
    local buildings = read(city, "GetBuildings")
    if palace and buildings and read(buildings, "HasBuilding", false, palace) == true then
        info.capital = true
    end
    local districts = read(city, "GetDistricts")
    if districts and districts.Members then
        for _, district in districts:Members() do
            local dType = read(district, "GetType")
            local kind = dType and kinds[dType]
            if kind == "center" then
                info.siege = read(district, "IsUnderSiege", false) == true
                info.damage = tonumber(read(district, "GetDamage", 0)) or 0
            elseif kind and read(district, "IsComplete", false) == true and read(district, "IsPillaged", false) ~= true then
                info[kind] = true
            end
        end
    end
    return info
end

local function isAtWarWithMajor(player)
    local diplo = read(player, "GetDiplomacy")
    if not (diplo and PlayerManager and PlayerManager.GetAliveMajors) then return false end
    local id = player:GetID()
    for _, other in ipairs(PlayerManager.GetAliveMajors() or {}) do
        local oid = other and other:GetID()
        if oid ~= nil and oid ~= id and read(diplo, "IsAtWarWith", false, oid) == true then
            return true
        end
    end
    return false
end

local function findThreatenedCity(player, support)
    local cities = read(player, "GetCities")
    if not (cities and cities.Members) then return nil, false end
    local atWar = isAtWarWithMajor(player)
    local guard = support == "GUARD"
    local best, bestScore, bestId = nil, -1, math.huge
    local count = 0
    for _, city in cities:Members() do
        count = count + 1
        local cid = read(city, "GetID")
        if cid ~= nil then
            local f = cityFacts(city)
            local urgent = f.siege or f.damage > 0
            if urgent or guard or atWar then
                local score = (f.siege and 1000 or 0) + (f.damage > 0 and (300 + f.damage) or 0)
                    + (not f.capital and 40 or 10) + f.pop
                if urgent or guard then
                    if score > bestScore or (score == bestScore and cid < bestId) then
                        best, bestScore, bestId = city, score, cid
                    end
                end
            end
        end
    end
    -- The last answer: whether that city is besieged or damaged, and not only the best place to wait in.
    return best, (best ~= nil) or guard or (atWar and count > 0 and support == "SCREEN"), bestScore >= 300
end

local function cityScoreForGovernor(govType, lane, f)
    if govType == "GOVERNOR_THE_EDUCATOR" then
        return f.pop * 10 + (f.campus and 35 or 0)
            + (f.theater and (lane == "tourist" and 35 or 10) or 0)
            + (f.spaceport and 25 or 0) + (f.capital and 10 or 0)
    elseif govType == "GOVERNOR_THE_CARDINAL" then
        return (f.holy and 60 or 0) + f.pop * 5 + (f.capital and 5 or 0)
    elseif govType == "GOVERNOR_THE_DEFENDER" then
        return (f.siege and 1000 or 0) + (f.damage > 0 and (300 + f.damage) or 0)
            + (not f.capital and 30 or 10) + f.pop * 2
    elseif govType == "GOVERNOR_THE_RESOURCE_MANAGER" then
        return f.pop * 8 + (f.industry and 30 or 0) + (f.capital and 20 or 0)
    elseif govType == "GOVERNOR_THE_BUILDER" then
        return f.pop * 6 + (f.industry and 20 or 0) + (f.theater and (lane == "tourist" and 20 or 0) or 0)
            + (f.capital and 10 or 0)
    end
    return f.pop * 6 + (f.capital and 10 or 0)
end

local function bestCityForGovernor(player, governors, govRow, lane)
    local id = player:GetID()
    -- Amani (`AssignCityState == 1`) prefers a met City-State in Diplo/City-State play.
    if (govRow.AssignCityState == true or govRow.AssignCityState == 1)
        and PlayerManager and PlayerManager.GetAliveMinors then
        local diplo = read(player, "GetDiplomacy")
        local bestCs, bestOwner, bestScore, bestId = nil, nil, -1, math.huge
        for _, minor in ipairs(PlayerManager.GetAliveMinors() or {}) do
            local mid = minor and minor:GetID()
            if mid ~= nil and diplo and read(diplo, "HasMet", false, mid) == true
                and read(diplo, "IsAtWarWith", false, mid) ~= true then
                local mcities = read(minor, "GetCities")
                local suzerain = read(read(minor, "GetInfluence"), "GetSuzerain", -1)
                if mcities and mcities.Members then
                    for _, city in mcities:Members() do
                        local cid = read(city, "GetID")
                        if cid ~= nil and read(governors, "CanAssignGovernor", false, govRow.Hash, city) == true then
                            local score = (suzerain ~= id and 50 or 20) + (tonumber(read(city, "GetPopulation", 0)) or 0)
                            if score > bestScore or (score == bestScore and (mid < (bestOwner or math.huge)
                                or (mid == bestOwner and cid < bestId))) then
                                bestCs, bestOwner, bestScore, bestId = city, mid, score, cid
                            end
                        end
                    end
                end
            end
        end
        if bestCs then return bestCs, bestOwner end
    end

    local cities = read(player, "GetCities")
    if not (cities and cities.Members) then return nil, nil end
    local bestCity, bestScore, bestId = nil, -math.huge, math.huge
    for _, city in cities:Members() do
        local cid = read(city, "GetID")
        if cid ~= nil and read(governors, "CanAssignGovernor", false, govRow.Hash, city) == true then
            local currentGov = read(governors, "GetAssignedGovernor", nil, city)
            -- Avoid displacing another owned governor during routine idle assignment.
            if currentGov == nil then
                local score = cityScoreForGovernor(govRow.GovernorType, lane, cityFacts(city))
                if score > bestScore or (score == bestScore and cid < bestId) then
                    bestCity, bestScore, bestId = city, score, cid
                end
            end
        end
    end
    return bestCity, bestCity and id or nil
end

local function submitAppoint(id, govRow)
    if not (PlayerOperations and PlayerOperations.APPOINT_GOVERNOR ~= nil
        and PlayerOperations.PARAM_GOVERNOR_TYPE ~= nil) then return nil end
    local params = {}
    params[PlayerOperations.PARAM_GOVERNOR_TYPE] = govRow.Index
    UI.RequestPlayerOperation(id, PlayerOperations.APPOINT_GOVERNOR, params)
    return "appoint:" .. govRow.GovernorType
end

local function submitPromote(id, govRow, promoRow)
    if not (PlayerOperations and PlayerOperations.PROMOTE_GOVERNOR ~= nil
        and PlayerOperations.PARAM_GOVERNOR_TYPE ~= nil
        and PlayerOperations.PARAM_GOVERNOR_PROMOTION_TYPE ~= nil) then return nil end
    local params = {}
    params[PlayerOperations.PARAM_GOVERNOR_TYPE] = govRow.Index
    params[PlayerOperations.PARAM_GOVERNOR_PROMOTION_TYPE] = promoRow.Index
    UI.RequestPlayerOperation(id, PlayerOperations.PROMOTE_GOVERNOR, params)
    return "promote:" .. govRow.GovernorType .. ":" .. promoRow.GovernorPromotionType
end

local function submitAssign(id, govRow, cityOwner, city)
    local cid = read(city, "GetID")
    if cid == nil or cityOwner == nil then return nil end
    if not (PlayerOperations and PlayerOperations.ASSIGN_GOVERNOR ~= nil
        and PlayerOperations.PARAM_GOVERNOR_TYPE ~= nil
        and PlayerOperations.PARAM_PLAYER_ONE ~= nil
        and PlayerOperations.PARAM_CITY_DEST ~= nil) then return nil end
    local params = {}
    params[PlayerOperations.PARAM_GOVERNOR_TYPE] = govRow.Index
    params[PlayerOperations.PARAM_PLAYER_ONE] = cityOwner
    params[PlayerOperations.PARAM_CITY_DEST] = cid
    UI.RequestPlayerOperation(id, PlayerOperations.ASSIGN_GOVERNOR, params)
    return "assign:" .. govRow.GovernorType .. ":" .. tostring(cityOwner) .. ":" .. tostring(cid)
end

-- Run at most one legal Governor action (appoint, assign, or promote) for rival `id`.
-- Returns a plain string `"<action>:<governor>[:<detail>]"` when an operation was
-- submitted, or `nil` when no legal action is needed or available.
local function chooseGovernors(id, lane, support)
    if not (GameInfo and GameInfo.Governors and GameInfo.GovernorPromotions
        and GameInfo.GovernorPromotionSets and GameInfo.GovernorPromotionPrereqs) then
        return nil
    end
    if not (UI and UI.RequestPlayerOperation and PlayerOperations) then return nil end
    local player = Players[id]
    if not eligible(player) then return nil end
    local ok, allowed = pcall(Game and Game.IsAllowStrategicCommands, id)
    if not ok or allowed ~= true then return nil end
    local governors = read(player, "GetGovernors", nil)
    if not governors then return nil end

    local normalized = governorLaneAliases[lane] or "score"
    local plan = governorPlans[normalized] or governorPlans.score
    local sets, prereqs = governorSchema()
    local available = governorAvailableTitles(governors)
    local threatenedCity, underThreat, pressed = findThreatenedCity(player, support)

    -- 1. Defense override: when under active siege/GUARD threat, prioritize Victor
    --    (appoint if unappointed and title available, else rush Victor to the threatened city).
    if underThreat then
        local victorRow = GameInfo.Governors.GOVERNOR_THE_DEFENDER
        if victorRow and victorRow.Hash ~= nil and victorRow.Index ~= nil then
            local hasVictor = read(governors, "HasGovernor", false, victorRow.Hash) == true
            if not hasVictor then
                if available > 0 and canLegallyAppoint(governors, victorRow) then
                    return submitAppoint(id, victorRow)
                end
            elseif threatenedCity ~= nil then
                local victorObj = read(governors, "GetGovernor", nil, victorRow.Hash)
                if victorObj and (tonumber(read(victorObj, "GetNeutralizedTurns", 0)) or 0) == 0 then
                    local curCity = read(victorObj, "GetAssignedCity", nil)
                    local threatId = read(threatenedCity, "GetID")
                    local curId = curCity and read(curCity, "GetID")
                    -- He takes turns to settle in, so he stays where the fighting is, and where it was until it breaks out elsewhere.
                    local held = curCity and cityFacts(curCity)
                    if curId ~= threatId and not (held and (not pressed or held.siege or held.damage > 0))
                        and read(governors, "CanAssignGovernor", false, victorRow.Hash, threatenedCity) == true then
                        return submitAssign(id, victorRow, id, threatenedCity)
                    end
                end
            end
        end
    end

    -- 2. Assign any already-appointed, non-neutralized idle Governor to its best legal city
    --    (costs zero titles and immediately activates yields / loyalty / envoys).
    local seenGov = {}
    local function maybeAssignIdle(govType)
        if seenGov[govType] then return nil end
        seenGov[govType] = true
        local govRow = GameInfo.Governors[govType]
        if not (govRow and govRow.Hash ~= nil and govRow.Index ~= nil) then return nil end
        if read(governors, "HasGovernor", false, govRow.Hash) ~= true then return nil end
        local govObj = read(governors, "GetGovernor", nil, govRow.Hash)
        if not govObj then return nil end
        if (tonumber(read(govObj, "GetNeutralizedTurns", 0)) or 0) > 0 then return nil end
        if read(govObj, "GetAssignedCity", nil) ~= nil then return nil end
        local targetCity, targetOwner = bestCityForGovernor(player, governors, govRow, normalized)
        if targetCity and targetOwner ~= nil then
            return submitAssign(id, govRow, targetOwner, targetCity)
        end
        return nil
    end

    for _, step in ipairs(plan) do
        local res = maybeAssignIdle(step.gov)
        if res then return res end
    end
    local victorIdle = maybeAssignIdle("GOVERNOR_THE_DEFENDER")
    if victorIdle then return victorIdle end

    -- 2b. When no titles are waiting to be spent, relocate an already-assigned
    --     Governor whose high-payoff ability is stranded:
    --       * Amani (`AssignCityState == 1`) parked in a domestic city (or a
    --         City-State now at war) when a peaceful met City-State is open.
    --       * Space-Initiative Pingala (`GOVERNOR_THE_EDUCATOR`) in a city
    --         without a Spaceport when another unoccupied city has an active Spaceport.
    if available <= 0 then
        local amaniRow = GameInfo.Governors.GOVERNOR_THE_AMBASSADOR
        if amaniRow and amaniRow.Hash ~= nil and amaniRow.Index ~= nil
            and read(governors, "HasGovernor", false, amaniRow.Hash) == true then
            local amaniObj = read(governors, "GetGovernor", nil, amaniRow.Hash)
            local curCity = amaniObj and (tonumber(read(amaniObj, "GetNeutralizedTurns", 0)) or 0) == 0
                and read(amaniObj, "GetAssignedCity", nil)
            local curOwner = curCity and read(curCity, "GetOwner", id)
            local diplo = read(player, "GetDiplomacy")
            if curCity and (curOwner == id or (diplo and read(diplo, "IsAtWarWith", false, curOwner) == true)) then
                local targetCity, targetOwner = bestCityForGovernor(player, governors, amaniRow, normalized)
                if targetCity and targetOwner ~= nil and targetOwner ~= id then
                    return submitAssign(id, amaniRow, targetOwner, targetCity)
                end
            end
        end
        local eduRow = normalized == "moonshot" and GameInfo.Governors.GOVERNOR_THE_EDUCATOR or nil
        local spaceRow = eduRow and GameInfo.GovernorPromotions.GOVERNOR_PROMOTION_EDUCATOR_SPACE_INITIATIVE or nil
        if eduRow and eduRow.Hash ~= nil and eduRow.Index ~= nil and spaceRow and spaceRow.Hash ~= nil
            and read(governors, "HasGovernor", false, eduRow.Hash) == true then
            local eduObj = read(governors, "GetGovernor", nil, eduRow.Hash)
            local curCity = eduObj and (tonumber(read(eduObj, "GetNeutralizedTurns", 0)) or 0) == 0
                and read(eduObj, "HasPromotion", false, spaceRow.Hash) == true
                and read(eduObj, "GetAssignedCity", nil)
            if curCity and not cityFacts(curCity).spaceport then
                local cities = read(player, "GetCities")
                local bestSp, bestScore, bestId = nil, -math.huge, math.huge
                if cities and cities.Members then
                    for _, city in cities:Members() do
                        local cid = read(city, "GetID")
                        if cid ~= nil and read(governors, "CanAssignGovernor", false, eduRow.Hash, city) == true
                            and read(governors, "GetAssignedGovernor", nil, city) == nil then
                            local f = cityFacts(city)
                            if f.spaceport then
                                local score = cityScoreForGovernor(eduRow.GovernorType, normalized, f)
                                if score > bestScore or (score == bestScore and cid < bestId) then
                                    bestSp, bestScore, bestId = city, score, cid
                                end
                            end
                        end
                    end
                end
                if bestSp then return submitAssign(id, eduRow, id, bestSp) end
            end
        end
        return nil
    end

    -- 3. Spend at most one legally earned unspent title (`available > 0`).

    if underThreat then
        for _, step in ipairs(defenseSteps) do
            if step.promo then
                local govRow = GameInfo.Governors[step.gov]
                local promoRow = GameInfo.GovernorPromotions[step.promo]
                if canLegallyPromote(governors, govRow, promoRow, sets, prereqs) then
                    return submitPromote(id, govRow, promoRow)
                end
            end
        end
    end

    local hasCityStates = true
    if PlayerManager and PlayerManager.GetAliveMinorIDs then
        local ok, minors = pcall(PlayerManager.GetAliveMinorIDs)
        if ok and type(minors) == "table" then hasCityStates = #minors > 0 end
    elseif PlayerManager and PlayerManager.GetAliveMinors then
        local ok, minors = pcall(PlayerManager.GetAliveMinors)
        if ok and type(minors) == "table" then hasCityStates = #minors > 0 end
    end

    for _, step in ipairs(plan) do
        local govRow = GameInfo.Governors[step.gov]
        if govRow and govRow.Hash ~= nil and govRow.Index ~= nil
            and (hasCityStates or step.gov ~= "GOVERNOR_THE_AMBASSADOR") then
            if step.promo == nil then
                if canLegallyAppoint(governors, govRow) then
                    return submitAppoint(id, govRow)
                end
            else
                local promoRow = GameInfo.GovernorPromotions[step.promo]
                if canLegallyPromote(governors, govRow, promoRow, sets, prereqs) then
                    return submitPromote(id, govRow, promoRow)
                end
            end
        end
    end

    -- Fallback for governor-overhaul mods (e.g. YAGM) that rewire promotion
    -- prerequisites so none of our stock-ordered steps are immediately earnable.
    local seenGov = {}
    for _, step in ipairs(plan) do
        if not seenGov[step.gov] and (hasCityStates or step.gov ~= "GOVERNOR_THE_AMBASSADOR") then
            seenGov[step.gov] = true
            local govRow = GameInfo.Governors[step.gov]
            local allowed = govRow and sets[govRow.GovernorType]
            if allowed and read(governors, "HasGovernor", false, govRow.Hash) == true then
                local bestRow
                for promoType in pairs(allowed) do
                    local promoRow = GameInfo.GovernorPromotions[promoType]
                    if canLegallyPromote(governors, govRow, promoRow, sets, prereqs) then
                        local bestLvl = bestRow and (tonumber(bestRow.Level) or 99) or 100
                        local curLvl = tonumber(promoRow.Level) or 99
                        if not bestRow or curLvl < bestLvl
                            or (curLvl == bestLvl and (promoRow.Index or 0) < (bestRow.Index or 0)) then
                            bestRow = promoRow
                        end
                    end
                end
                if bestRow then return submitPromote(id, govRow, bestRow) end
            end
        end
    end

    return nil
end

if localGame and ExposedMembers then
    ExposedMembers.CivvisRivalsGovernors = civvisGame and chooseGovernors or nil
end
