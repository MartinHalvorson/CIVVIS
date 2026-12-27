local answerDeal
do
-- What a CIVVIS rival says to a deal a person puts before it. Civ VI's own AI still answers first. Its price jumps about, and
-- it let 20 Diplomatic Favor go for one Gold. So what it takes, the rival takes only when the deal is worth it by its own
-- price (Price.lua), and when it names terms that are too low the rival names its own. What Civ VI's AI refuses stays refused.
--
-- A gift is taken as before, and so is what a peace brings. A war or an alliance has no price in Gold: Civ VI's AI decides,
-- as long as the rest of such a deal costs the rival little. DiplomacyDealView_CivvisRivals.lua asks here from the trade screen.
local pactCost = 150
local lanes = {tourist = "culture", holy = "religion", siege = "domination", moonshot = "science", foundry = "science", swing = "diplomacy"}

local function laneOf(player, id)
    local ask, key = ExposedMembers.CivvisRivalsAgent, nil
    if ask then
        local ok, name = pcall(ask, id)
        key = ok and name
    end
    -- An all-rounder may have chosen since. The mod remembers the plan of a rival it plays itself.
    if not lanes[key] and eligible(player, id) then key = read(player, "GetProperty", "", "CivvisRivalsMemory1"):match("^%a+|(%a+)|") end
    return lanes[key]
end

-- The buildings with room for Great Works, and the works each kind of room takes.
local halls, takes
local function works(seen, city)
    if not halls then
        halls, takes = {}, {}
        for row in GameInfo.Building_GreatWorks() do
            local hall = GameInfo.Buildings[row.BuildingType]
            if hall then halls[hall.Index] = true end
        end
        for row in GameInfo.GreatWork_ValidSubTypes() do
            local kinds = takes[row.GreatWorkSlotType] or {}
            takes[row.GreatWorkSlotType], kinds[#kinds+1] = kinds, row.GreatWorkObjectType
        end
    end
    local buildings = city:GetBuildings()
    for index in pairs(halls) do
        if buildings:HasBuilding(index) then
            for slot = 0, read(buildings, "GetNumGreatWorkSlots", 0, index) - 1 do
                local work = read(buildings, "GetGreatWorkInSlot", -1, index, slot)
                if work >= 0 then
                    local row = GameInfo.GreatWorks[read(buildings, "GetGreatWorkTypeFromIndex", -1, work)]
                    if row then seen.works[row.GreatWorkObjectType] = (seen.works[row.GreatWorkObjectType] or 0) + 1 end
                else
                    local row = GameInfo.GreatWorkSlotTypes[read(buildings, "GetGreatWorkSlotType", -1, index, slot)]
                    for _, kind in ipairs(row and takes[row.GreatWorkSlotType] or {}) do seen.room[kind] = (seen.room[kind] or 0) + 1 end
                end
            end
        end
    end
end

-- The rival's own position. It never looks at anybody else's.
local function positionOf(player, id)
    -- The turn after the last one, whatever turn the game began on; 0 without a limit (TopPanel.lua:386).
    -- `GameConfiguration.GetMaxTurns` is only the box for a chosen limit: 500 at every speed.
    local left = (Game.GetGameEndTurn and Game.GetGameEndTurn() or 0) - Game.GetCurrentGameTurn()
    local stats, treasury, stock = read(player, "GetStats"), read(player, "GetTreasury"), read(player, "GetResources")
    local seen = {lane = laneOf(player, id), speed = GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].CostMultiplier,
        era = read(Game.GetEras and Game.GetEras(), "GetCurrentEra") or read(player, "GetEra", 0), turnsLeft = left > 0 and left or 100,
        gold = math.max(read(treasury, "GetGoldBalance", 0), 0), income = read(treasury, "GetGoldYield", 0) - read(treasury, "GetTotalMaintenance", 0),
        favor = math.max(read(player, "GetFavor", 0), 0), military = read(stats, "GetMilitaryStrength", 0), tourism = read(stats, "GetTourism", 0),
        luxuries = {}, stock = {}, accrual = {}, fuel = {}, works = {}, room = {}, cities = {}, cap = 50}
    for row in GameInfo.Resources() do
        local name = row.ResourceType
        if row.ResourceClassType == "RESOURCECLASS_LUXURY" then
            seen.luxuries[name] = read(stock, "GetResourceAmount", 0, row.Index)
        elseif row.ResourceClassType == "RESOURCECLASS_STRATEGIC" then
            -- As the top panel counts them (TopPanel_Expansion2.lua:47-55).
            seen.stock[name], seen.cap = read(stock, "GetResourceAmount", 0, row.Index), math.max(seen.cap, read(stock, "GetResourceStockpileCap", 0, name))
            seen.accrual[name] = read(stock, "GetResourceAccumulationPerTurn", 0, name) + read(stock, "GetResourceImportPerTurn", 0, name)
                + read(stock, "GetBonusResourcePerTurn", 0, name)
            seen.fuel[name] = read(stock, "GetUnitResourceDemandPerTurn", 0, name) + read(stock, "GetPowerResourceDemandPerTurn", 0, name)
        end
    end
    for _, city in player:GetCities():Members() do
        local growth = read(city, "GetGrowth")
        local function yield(kind) return read(city, "GetYield", 0, kind) end
        seen.cities[#seen.cities+1] = {pop = city:GetPopulation(), housing = read(growth, "GetHousing", 0), amenities = read(growth, "GetAmenities", 0),
            needed = read(growth, "GetAmenitiesNeeded", 0), luxury = read(growth, "GetAmenitiesFromLuxuries"), turns = read(growth, "GetTurnsUntilGrowth", 0),
            surplus = read(growth, "GetFoodSurplus", 0), percent = read(growth, "GetHappinessNonFoodYieldModifier", 0),
            loyalty = read(read(city, "GetCulturalIdentity"), "GetLoyaltyPerTurn", 0),
            yields = {production = yield(YieldTypes.PRODUCTION), gold = yield(YieldTypes.GOLD), science = yield(YieldTypes.SCIENCE),
                culture = yield(YieldTypes.CULTURE), faith = yield(YieldTypes.FAITH)}}
        works(seen, city)
    end
    return seen
end

-- One item of the screen, as Price.lua takes it (DiplomacyDealView.lua:2244-2290 and :2495).
local function itemOf(item)
    local kind, found = item:GetType(), {id = item:GetID(), amount = item:GetAmount() or 0, duration = item:GetDuration() or 0, type = "OTHER"}
    if kind == DealItemTypes.GOLD then
        found.type = "GOLD"
    elseif kind == DealItemTypes.RESOURCES then
        local row = GameInfo.Resources[item:GetValueType()]
        local class = row and row.ResourceClassType
        found.type, found.name = "RESOURCE", row and row.ResourceType
        found.class = class == "RESOURCECLASS_LUXURY" and "luxury" or class == "RESOURCECLASS_STRATEGIC" and "strategic"
    elseif kind == DealItemTypes.AGREEMENTS then
        if item:GetSubType() == DealAgreementTypes.OPEN_BORDERS then found.type, found.name = "AGREEMENT", "OPEN_BORDERS" else found.type = "PACT" end
    elseif kind == DealItemTypes.GREATWORK then
        local row = GameInfo.GreatWorks[item:GetSubType()]
        found.type, found.object = "GREATWORK", row and row.GreatWorkObjectType
    elseif kind == DealItemTypes.CITIES then
        found.type = "CITY"
    elseif DealItemTypes.FAVOR and kind == DealItemTypes.FAVOR then
        found.type = "FAVOR"
    end
    return found
end

local function sides(deal, id)
    local give, get = {}, {}
    for item in deal:Items() do
        local list = item:GetFromPlayerID() == id and give or get
        list[#list+1] = itemOf(item)
    end
    return give, get
end

-- The same goods in any order give the same key.
local function keyOf(give, get)
    local keys = {}
    for side, items in ipairs({give, get}) do
        for _, item in ipairs(items) do
            keys[#keys+1] = table.concat({side, item.type, item.name or item.object or "", item.amount, item.duration}, " ")
        end
    end
    table.sort(keys)
    return table.concat(keys, ",")
end

-- Change one side of the deal on the screen from `old` to `new`.
local function rewrite(deal, giver, old, new)
    local left = {}
    for _, item in ipairs(new) do
        if item.id then
            left[item.id] = item.amount
        else
            local gold = deal:AddItemOfType(DealItemTypes.GOLD, giver)
            if not gold then return false end
            -- The duration first: the most a side can pay depends on it (DiplomacyDealView.lua:874).
            gold:SetDuration(item.duration)
            gold:SetAmount(item.amount)
        end
    end
    for _, item in ipairs(old) do
        if not left[item.id] then
            deal:RemoveItemByID(item.id)
        elseif left[item.id] ~= item.amount then
            deal:FindItemByID(item.id):SetAmount(left[item.id])
        end
    end
    return true
end

-- What each rival is asked for its terms, and the deal it has turned down though Civ VI's AI would take it.
local asked, vetoed = {}, {}

-- Put the rival's own terms on the screen and before Civ VI's AI, which has to take them as well. `old` is the deal it was asked about.
local function propose(p, from, to, partner, holds, old)
    if DealManager.HasPendingDeal(to, from) then return end
    DealManager.CopyIncomingToOutgoingWorkingDeal(to, from)
    local deal = DealManager.GetWorkingDeal(DealDirection.OUTGOING, to, from)
    local give, get = sides(deal, from)
    local terms = Price.counter(p, give, get, partner, holds)
    if not terms or not rewrite(deal, from, give, terms.give) or not rewrite(deal, to, get, terms.get) then return end
    deal:Validate()
    if not deal:IsValid() then return end
    asked[from].old = old
    DealManager.SendWorkingDeal(DealProposalAction.INSPECT, to, from)
    return true
end

-- `action` is how Civ VI's AI answered for the rival `from`. `press` counts the times the person asked the rival for its terms,
-- and is nil while they put the deal together themselves. Returns the answer to show and the leader's words, false while the
-- rival waits for Civ VI's word on its own terms, and nil when the answer stands.
function answerDeal(from, to, action, press)
    local player, say = Players[from], DealProposalAction
    if to ~= Game.GetLocalPlayer() or not inLineup(player, from) or read(player:GetDiplomacy(), "IsAtWarWith", false, to) then return end
    local deal = DealManager.GetWorkingDeal(DealDirection.INCOMING, to, from)
    if not deal then return end
    local mine = press and asked[from] or nil
    if press and (not mine or mine.press ~= press) then mine = {press = press} end
    asked[from] = mine
    local give, get = sides(deal, from)
    local key = keyOf(give, get)
    -- The game tells every answer twice, as an event and in the leader's words. The second word on the old terms comes when
    -- the rival's own are out already, or even answered.
    if mine and mine.said and mine.key == key then return mine.said end
    if mine and mine.old == key and not mine.late then
        mine.late = true
        return false
    end
    -- What the person sees once the rival has named terms of its own.
    local function last(answer)
        if mine and mine.old then mine.key, mine.said = key, answer end
        return mine and mine.said
    end
    -- Asked for terms, Civ VI's AI has none for a deal it finds fine. The person sees such a deal turned down by us.
    local fine = action == say.ACCEPTED or action == say.ADJUSTED or (mine and action == say.EQUALIZE_FAILED and vetoed[from] == key)
    if not press then vetoed[from] = nil end
    if not fine then return last(say.EQUALIZE_FAILED) end
    if #give == 0 then return end
    local seen, partner = positionOf(player, from), Players[to]
    local state = GameInfo.DiplomaticStates[read(read(player, "GetDiplomaticAI"), "GetDiplomaticStateIndex", -1, to)]
    local friend = state and (state.StateType == "DIPLO_STATE_DECLARED_FRIEND" or state.StateType == "DIPLO_STATE_ALLIED")
    seen.credit = not friend and math.max(50, seen.gold / 5) or nil
    local p, treasury = Price.position(seen), read(partner, "GetTreasury")
    local other = {military = read(read(partner, "GetStats"), "GetMilitaryStrength", 0)}
    local ours, unpriced = Price.priced(give)
    local theirs, more = Price.priced(get)
    local whole, fair = unpriced + more == 0, nil
    if whole then
        fair = Price.fair(p, ours, theirs, other)
    else
        local free = pactCost
        for _, item in ipairs(get) do if item.type == "CITY" then return end end
        for _, item in ipairs(give) do if item.type ~= "PACT" and not Price.has(item) then free = 0 end end
        fair = Price.net(p, ours, theirs, other) + free >= Price.margin(p, ours, theirs, other)
    end
    if fair then return last(say.ADJUSTED) end
    if not press then
        vetoed[from] = key
        return say.REJECTED, "LOC_DIPLO_DEAL_UNFAIR"
    end
    local income = read(treasury, "GetGoldYield", 0) - read(treasury, "GetTotalMaintenance", 0)
    if whole and not mine.old and propose(p, from, to, other, {gold = read(treasury, "GetGoldBalance", 0), income = income}, key) then return false end
    return say.EQUALIZE_FAILED
end
end
