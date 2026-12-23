-- Policy cards for a rival. The game's own AI rates a card that builds walls
-- (Limes) at 500 to 1,800 points and one that doubles what every Campus gets from
-- its neighbors (Natural Philosophy) at 100 to 200, so in ten recorded seats that
-- card was in for 1% of turns 50 to 100 and Rationalism never.
--
-- A rival's own choice stands, except that a card with a yield we can count takes
-- the economic or wildcard slot of one worth less. Same rules as the government
-- screen (GovernmentScreen.lua:1385-1422, :1540-1570): only cards this rival has
-- unlocked and may slot, and only while a change costs it nothing, which is the
-- turn it completes a civic. It asks at the start of that turn, after the rival's
-- own choice: the game refuses a request that comes later. Nothing is given.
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
-- The rest cannot be counted here. A Settler is not even allowed under Isolationism.
local plainCard = {POLICY_LIBERALISM = 8, POLICY_COLONIZATION = 6, POLICY_ISOLATIONISM = 1}

-- The slots of the government screen's request, or nil when the rival's own choice stands.
local function betterCards(player, culture)
    local slots, held, total = {}, {}, culture:GetNumPolicySlots()
    for i = 0, total - 1 do
        local index = culture:GetSlotPolicy(i)
        local row = index and index >= 0 and GameInfo.Policies[index]
        local kind = GameInfo.GovernmentSlots[culture:GetSlotType(i)]
        slots[i] = {row = row, kind = kind and kind.GovernmentSlotType}
        if row then held[row.PolicyType] = true end
    end
    local worth = cardWorth(player, held)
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
        local best
        for i = 0, total - 1 do
            local slot = slots[i]
            if (slot.kind == card.row.GovernmentSlotType or slot.kind == "SLOT_WILDCARD") and slot.worth < card.worth
                and (not best or slot.worth < slots[best].worth) then best = i end
        end
        if best then
            slots[best].row, slots[best].worth, changed = card.row, card.worth, true
        end
    end
    if not changed then return nil end
    local clear, add = {}, {}
    for i = 0, total - 1 do
        clear[#clear+1] = i
        if slots[i].row then add[i] = slots[i].row.Hash end
    end
    return clear, add
end

local function chooseCards(id)
    local player = Players[id]
    if not eligible(player) then return end
    local culture = player:GetCulture()
    if not (culture and culture.RequestPolicyChanges and culture.GetCostToUnlockPolicies
        and culture.CanPolicyBeSlotted and culture.IsPolicyBanned and culture.GetSlotType) then return end
    if culture:GetCostToUnlockPolicies() ~= 0 then return end
    local clear, add = betterCards(player, culture)
    if clear then culture:RequestPolicyChanges(clear, add) end
end
