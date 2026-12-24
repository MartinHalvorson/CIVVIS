-- Policy cards for a rival. The game's own AI rates a card that builds walls
-- (Limes) at 500 to 1,800 points and one that doubles what every Campus gets from
-- its neighbors (Natural Philosophy) at 100 to 200, so in ten recorded seats that
-- card was in for 1% of turns 50 to 100 and Rationalism never.
--
-- A rival's own choice stands unless a higher yield fits one of its slots.
-- Follow GovernmentScreen.lua:1385-1422 and 1540-1570. Ask for unlocked,
-- legal cards only when changes are free. Ask at the start of the turn the
-- rival completes a civic, just after its own choice. The game refuses
-- a request that comes later.
local cardDistricts, cardBuildings
local function cardTypes()
    if cardDistricts then return end
    cardDistricts, cardBuildings = {}, {}
    local kinds = {DISTRICT_CAMPUS = "campus", DISTRICT_THEATER = "theater", DISTRICT_INDUSTRIAL_ZONE = "industry"}
    for name, kind in pairs(kinds) do
        if GameInfo.Districts[name] then cardDistricts[GameInfo.Districts[name].Index] = kind end
    end
    for row in GameInfo.DistrictReplaces() do
        local kind, own = kinds[row.ReplacesDistrictType], GameInfo.Districts[row.CivUniqueDistrictType]
        if kind and own then cardDistricts[own.Index] = kind end
    end
    local yields = {DISTRICT_CAMPUS = "YIELD_SCIENCE", DISTRICT_THEATER = "YIELD_CULTURE"}
    for row in GameInfo.Building_YieldChanges() do
        local info = GameInfo.Buildings[row.BuildingType]
        if info and not info.IsWonder and yields[info.PrereqDistrict or ""] == row.YieldType then
            cardBuildings[info.Index] = {kind = kinds[info.PrereqDistrict], amount = row.YieldChange}
        end
    end
end

-- What each card adds a turn, in yields. `held` are the cards that are in now: a
-- district already shows the yield a card doubles.
local function cardWorth(player, held)
    cardTypes()
    -- Rationalism and Grand Opera double building yields in the base game.
    -- Each expansion awards half for population and half for adjacency
    -- (Expansion1_Policies.xml in each expansion's Data folder).
    local ruleset = GameConfiguration and GameConfiguration.GetRuleSet and GameConfiguration.GetRuleSet()
    local population, adjacency = 15, 4
    if ruleset == "RULESET_EXPANSION_1" then population, adjacency = 10, 3 end
    local science, culture, production = GameInfo.Yields.YIELD_SCIENCE.Index, GameInfo.Yields.YIELD_CULTURE.Index,
        GameInfo.Yields.YIELD_PRODUCTION.Index
    local own = {campus = science, theater = culture, industry = production}
    local doubled = {campus = held.POLICY_NATURAL_PHILOSOPHY or held.POLICY_FIVE_YEAR_PLAN,
        theater = held.POLICY_AESTHETICS or held.POLICY_SPORTS_MEDIA,
        industry = held.POLICY_FIVE_YEAR_PLAN or held.POLICY_CRAFTSMEN}
    local near, more, count = {campus = 0, theater = 0, industry = 0}, {campus = 0, theater = 0}, 0
    for _, city in player:GetCities():Members() do
        count = count + 1
        local here = {}
        for _, district in city:GetDistricts():Members() do
            local kind = cardDistricts[district:GetType()]
            if kind and district:IsComplete() and not district:IsPillaged() then
                here[kind] = read(district, "GetAdjacencyYield", 0, own[kind]) / (doubled[kind] and 2 or 1)
                near[kind] = near[kind] + here[kind]
            end
        end
        local built = city:GetBuildings()
        for index, info in pairs(cardBuildings) do
            if here[info.kind] and built:HasBuilding(index) then
                local halves = ruleset == "RULESET_STANDARD" and 2
                    or ((city:GetPopulation() >= population and 1 or 0) + (here[info.kind] >= adjacency and 1 or 0))
                more[info.kind] = more[info.kind] + info.amount / 2 * halves
            end
        end
    end
    return {
        POLICY_NATURAL_PHILOSOPHY = 1.25 * near.campus,
        POLICY_FIVE_YEAR_PLAN = 1.25 * near.campus + near.industry,
        POLICY_RATIONALISM = 1.25 * more.campus,
        POLICY_AESTHETICS = near.theater,
        POLICY_SPORTS_MEDIA = near.theater,
        POLICY_GRAND_OPERA = more.theater,
        POLICY_URBAN_PLANNING = count,
    }
end

-- Count only this rival's city-states (ReportScreen.lua:463-467). Raj pays two
-- Science and two Culture per city-state, even before its Gold and Faith. The
-- later cards each add 5% per city-state. Estimate from the rival's own top bar
-- (TopPanel.lua:107,119) and factor out the card's boost if already active.
local function cityStateCards(player, culture, held, worth)
    if not (PlayerManager and PlayerManager.GetAliveMinors) then return end
    local id, diplo = player:GetID(), player:GetDiplomacy()
    local count = 0
    for _, minor in ipairs(PlayerManager.GetAliveMinors() or {}) do
        if read(diplo, "HasMet", false, minor:GetID())
            and read(read(minor, "GetInfluence"), "GetSuzerain", -1) == id then count = count + 1 end
    end
    if count == 0 then return end
    local function bonus(card, yield, weight)
        if type(yield) ~= "number" or yield <= 0 then return end
        local rate = 0.05 * count
        worth[card] = weight * yield * rate / (held[card] and 1 + rate or 1)
    end
    worth.POLICY_RAJ = (1.25 * 2 + 2) * count
    bonus("POLICY_INTERNATIONAL_SPACE_AGENCY", read(read(player, "GetTechs"), "GetScienceYield"), 1.25)
    bonus("POLICY_COLLECTIVE_ACTIVISM", read(culture, "GetCultureYield"), 1)
end

-- The rest cannot be counted here. A Settler is not even allowed under Isolationism.
local plainCard = {POLICY_LIBERALISM = 8, POLICY_COLONIZATION = 6, POLICY_ISOLATIONISM = 1}

-- The slots of the government screen's request, or nil when the rival's own choice stands.
local function betterCards(player, culture)
    local slots, held, total = {}, {}, read(culture, "GetNumPolicySlots")
    if type(total) ~= "number" or total <= 0 then return nil end
    for i = 0, total - 1 do
        -- The screen uses -1 for an empty slot. Never clear an unreadable card.
        local index = read(culture, "GetSlotPolicy", nil, i)
        local row = type(index) == "number" and index >= 0 and GameInfo.Policies[index]
        local slotType = read(culture, "GetSlotType", nil, i)
        local kind = slotType and GameInfo.GovernmentSlots[slotType]
        if not kind or (index ~= -1 and not row) then return nil end
        slots[i] = {row = row, kind = kind.GovernmentSlotType}
        if row then held[row.PolicyType] = true end
    end
    local worth = cardWorth(player, held)
    cityStateCards(player, culture, held, worth)
    -- Only consider switching from Diplomatic League to another diplomatic card
    -- if the rival is out of Envoys (CityStates.lua:635).
    local idleLeague = held.POLICY_DIPLOMATIC_LEAGUE and read(read(player, "GetInfluence"), "GetTokensToGive") == 0
    for _, slot in pairs(slots) do
        local name = slot.row and slot.row.PolicyType
        slot.worth = name and (worth[name] or plainCard[name] or 5) or 0
    end
    local wanted = {}
    for name, value in pairs(worth) do
        local row = GameInfo.Policies[name]
        if row and value >= 4 and not held[name] and culture:IsPolicyUnlocked(row.Hash)
            and not culture:IsPolicyObsolete(row.Hash) and not culture:IsPolicyBanned(row.Hash)
            and culture:CanPolicyBeSlotted(row.Hash) then
            wanted[#wanted+1] = {row = row, worth = value}
        end
    end
    table.sort(wanted, function(a, b)
        if a.worth ~= b.worth then return a.worth > b.worth end
        return a.row.Index < b.row.Index
    end)
    local changed = false
    for _, card in ipairs(wanted) do
        local best, kind = nil, card.row.GovernmentSlotType
        for i = 0, total - 1 do
            local slot = slots[i]
            -- New diplomatic choices only fill vacancies or replace an idle
            -- League. Leave other diplomatic, alliance and defense plans alone.
            local replace = kind ~= "SLOT_DIPLOMATIC" or not slot.row
                or (idleLeague and slot.row.PolicyType == "POLICY_DIPLOMATIC_LEAGUE")
            -- For equal gains, leave the wildcard free for another type.
            if replace and (slot.kind == kind or slot.kind == "SLOT_WILDCARD") and slot.worth < card.worth
                and (not best or slot.worth < slots[best].worth
                    or (slot.worth == slots[best].worth and slot.kind == kind and slots[best].kind ~= kind)) then
                best = i
            end
        end
        if best then
            slots[best].row, slots[best].worth, changed = card.row, card.worth, true
        end
    end
    if not changed then return nil end
    local clear, add = {}, {}
    for i = 0, total - 1 do
        -- Confirm is disabled until every slot is filled. Leave the whole
        -- choice to Civ VI when we cannot complete the set ourselves.
        if not (slots[i].row and slots[i].row.Hash) then return nil end
        clear[#clear+1] = i
        add[i] = slots[i].row.Hash
    end
    return clear, add
end

local function chooseCards(id)
    local player = Players[id]
    if not eligible(player) then return end
    local culture = player:GetCulture()
    if not (culture and culture.RequestPolicyChanges and culture.CanPolicyBeSlotted
        and culture.IsPolicyBanned) then return end
    -- GovernmentScreen.lua:842-852,1383-1401. Check the acting player's
    -- edit window as well as the cost. An empty slot can open it between civics.
    local ok, allowed = pcall(Game and Game.IsAllowStrategicCommands, id)
    if not ok or allowed ~= true or read(culture, "PolicyChangeMade") ~= false
        or read(culture, "GetCostToUnlockPolicies") ~= 0 then return end
    if read(culture, "CivicCompletedThisTurn") ~= true then
        local open = read(culture, "GetNumPolicySlotsOpen")
        if type(open) ~= "number" or open <= 0 then return end
    end
    local clear, add = betterCards(player, culture)
    if clear then culture:RequestPolicyChanges(clear, add) end
end
