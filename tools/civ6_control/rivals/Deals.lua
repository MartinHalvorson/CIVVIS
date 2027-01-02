local answerDeal, quickDeal
do
-- What a CIVVIS rival says to a deal a person puts before it. Civ VI's own AI still answers first. Its price jumps about, and
-- it let 20 Diplomatic Favor go for one Gold. So what it takes, the rival takes only when the deal is worth it by its own
-- price (Price.lua), and when it names terms that are too low the rival names its own. What Civ VI's AI refuses stays refused.
--
-- A gift is taken as before, and so is what a peace brings. A war or an alliance has no price in Gold: Civ VI's AI decides,
-- as long as the rest of such a deal costs the rival little. Both DiplomacyDealView_CivvisRivals.lua and QuickDeals.lua ask here.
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
    local speedRow = GameInfo.GameSpeeds and GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()]
    local speedMult = speedRow and tonumber(speedRow.CostMultiplier)
    local seen = {lane = laneOf(player, id), speed = speedMult and speedMult > 0 and speedMult or 100,
        era = read(Game.GetEras and Game.GetEras(), "GetCurrentEra") or read(player, "GetEra", 0), turnsLeft = left > 0 and left or 100,
        gold = math.max(read(treasury, "GetGoldBalance", 0), 0), income = read(treasury, "GetGoldYield", 0) - read(treasury, "GetTotalMaintenance", 0),
        favor = math.max(read(player, "GetFavor", 0), 0), military = read(stats, "GetMilitaryStrength", 0), tourism = read(stats, "GetTourism", 0),
        luxuries = {}, stock = {}, accrual = {}, fuel = {}, works = {}, room = {}, cities = {}, cap = 50,
        -- Only Gathering Storm has stockpiles. Elsewhere a deal lends a copy, and the other core has none of the calls below.
        copies = stock ~= nil and not stock.GetResourceStockpileCap}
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

-- Each rival's position is read once a turn, by the first that deals with it.
local places, placed = {}, nil
local function placeOf(id)
    local turn = Game.GetCurrentGameTurn()
    if placed ~= turn then places, placed = {}, turn end
    places[id] = places[id] or Price.position(positionOf(Players[id], id))
    return places[id]
end

local function tradeBanned(key)
    local v = GameConfiguration and GameConfiguration.GetValue and GameConfiguration.GetValue(key)
    return v == true or v == 1
end

-- What rival `id` pays rival `other` for one copy of the luxury `wish`, in Gold a turn, and the most it should: halfway, and three
-- quarters of the way, from the least the one would sell for to the most the other would pay, each by its own price. With `mine`
-- it gives a copy of that as well, and pays what evens the two gains out. Nil when there is too little in it for either.
function fairTerms(id, other, wish, mine)
    if tradeBanned("DIPLOMATIC_DEAL") or tradeBanned("NO_TRADING_LUXURIES") then return nil end
    local function copy(index)
        local row = GameInfo.Resources and GameInfo.Resources[index]
        if not row then return nil end
        return {{type = "RESOURCE", class = "luxury", name = row.ResourceType, amount = 1, duration = 30}}
    end
    local want, give = copy(wish), mine and copy(mine) or {}
    if not want or not give or not Players[id] or not Players[other] then return nil end
    local ours, theirs = placeOf(id), placeOf(other)
    local worth, cost = Price.net(ours, give, want, theirs), -Price.net(theirs, want, give, ours)
    local gain, turnly = worth - cost, Price.net(ours, {}, {{type = "GOLD", amount = 1, duration = 30}}, theirs)
    -- Each side should come away with 5 Gold, the least a deal has to bring (`Price.margin`).
    if not (gain >= 10 and gain < math.huge and turnly and turnly > 0) then return nil end
    local price = math.max(math.floor((worth + cost) / 2 / turnly + 0.5), 0)
    -- A swap that leaves us less than a quarter of the gain, and the other has nothing to pay with, is not fair either.
    if worth - price * turnly < gain / 4 then return nil end
    return price, math.floor((cost + gain * 3 / 4) / turnly)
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
        -- Skip engine-generated dependent child items attached to a city (resources/Great Works),
        -- which belong to the city transfer rather than separate priced goods.
        if not (deal.GetItemParent and deal:GetItemParent(item) ~= nil) then
            local list = item:GetFromPlayerID() == id and give or get
            list[#list+1] = itemOf(item)
        end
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
            if tradeBanned("NO_TRADING_GOLD") then return false end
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
local asked, vetoed, dealTurn = {}, {}, nil
local function freshDeals()
    local turn = Game and Game.GetCurrentGameTurn and Game.GetCurrentGameTurn()
    if turn and turn ~= dealTurn then
        asked, vetoed, dealTurn = {}, {}, turn
    end
end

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

local function hasTimed(items)
    for _, item in ipairs(items) do
        if (item.duration or 0) > 0 then return true end
    end
    return false
end

local function lasting(items)
    local list = {}
    for _, item in ipairs(items) do
        if (item.duration or 0) <= 0 then list[#list+1] = item end
    end
    return list
end

local function lentOf(p, give, get, other)
    return -Price.net(p, lasting(give), {}, other) - Price.net(p, {}, lasting(get), other)
end

local function managed(from, to)
    local player = Players[from]
    if to ~= Game.GetLocalPlayer() or not inLineup(player, from) or read(player, "IsHuman", false) then return nil end
    local partner = Players[to]
    if partner then
        local myTeam, theirTeam = read(player, "GetTeam", nil), read(partner, "GetTeam", nil)
        if myTeam ~= nil and myTeam == theirTeam then return nil end
    end
    if read(player:GetDiplomacy(), "IsAtWarWith", false, to) then return nil end
    return player
end

local function contextOf(from, to)
    local player = managed(from, to)
    if not player then return nil end
    local seen, partner = positionOf(player, from), Players[to]
    if not partner then return nil end
    local state = GameInfo.DiplomaticStates[read(read(player, "GetDiplomaticAI"), "GetDiplomaticStateIndex", -1, to)]
    local friend = state and (state.StateType == "DIPLO_STATE_DECLARED_FRIEND" or state.StateType == "DIPLO_STATE_ALLIED")
    seen.credit = not friend and math.max(50, seen.gold / 5) or nil
    return Price.position(seen), {military = read(read(partner, "GetStats"), "GetMilitaryStrength", 0)}, partner
end

-- A captured Spy ("OTHER") or a Corporation's Product that the rival would get has no price here. Counted as nothing it was refused
-- at any sum. The game decides, unless the rival gives goods that do have a price: 20 Favor for a Spy and 1 Gold stay unfair.
local function gameDecides(give, get)
    local found = false
    for _, item in ipairs(get) do
        found = found or item.type == "OTHER" or (item.type == "GREATWORK" and not Price.has(item))
    end
    if not found then return false end
    for _, item in ipairs(give) do
        if item.type == "PACT" or (item.type ~= "GOLD" and Price.has(item)) then return false end
    end
    return true
end

-- Whether the deal is fair, whether every item has a price, and whether the game's own answer stands.
local function evaluate(p, give, get, other)
    if #give == 0 then return true, true, false end
    local ours, unpriced = Price.priced(give)
    local theirs, more = Price.priced(get)
    if unpriced + more == 0 then return Price.fair(p, ours, theirs, other), true, false end
    local hasPact, giveGood = false, false
    for _, item in ipairs(get) do
        if item.type == "CITY" then return true, false, true end
        if item.type == "PACT" then hasPact = true end
    end
    for _, item in ipairs(give) do
        if item.type == "PACT" then hasPact = true
        elseif item.type == "FAVOR" or item.type == "RESOURCE" or item.type == "GREATWORK" or item.type == "AGREEMENT" then
            giveGood = true
        elseif not Price.has(item) then
            hasPact = false
            break
        end
    end
    local free = (hasPact and not giveGood) and pactCost or 0
    if p.credit and hasTimed(theirs) and lentOf(p, ours, theirs, other) > p.credit then return false, false, false end
    if gameDecides(give, get) then return true, false, true end
    return Price.net(p, ours, theirs, other) + free >= Price.margin(p, ours, theirs, other), false, false
end

local function goldCaps(deal, pid)
    local maxLump, maxGpt
    for item in deal:Items() do
        if item:GetFromPlayerID() == pid and item:GetType() == DealItemTypes.GOLD then
            if (item:GetDuration() or 0) == 0 then maxLump = read(item, "GetMaxAmount", 0)
            else maxGpt = read(item, "GetMaxAmount", 0) end
        end
    end
    local function probe(dur)
        local item = deal:AddItemOfType(DealItemTypes.GOLD, pid)
        if not item then return 0 end
        item:SetDuration(dur)
        local cap = math.max(0, math.floor(read(item, "GetMaxAmount", 0)))
        deal:RemoveItemByID(item:GetID())
        return cap
    end
    return math.max(0, math.floor(maxLump or probe(0))), math.max(0, math.floor(maxGpt or probe(30)))
end

local function setGold(deal, pid, lump, gpt)
    local foundLump, foundGpt, remove = nil, nil, {}
    for item in deal:Items() do
        if item:GetFromPlayerID() == pid and item:GetType() == DealItemTypes.GOLD then
            if (item:GetDuration() or 0) == 0 then
                if not foundLump and lump > 0 then foundLump = item else remove[#remove+1] = item:GetID() end
            else
                if not foundGpt and gpt > 0 then foundGpt = item else remove[#remove+1] = item:GetID() end
            end
        end
    end
    for _, id in ipairs(remove) do deal:RemoveItemByID(id) end
    local function apply(existing, amount, dur)
        if amount <= 0 then return true end
        local item = existing or deal:AddItemOfType(DealItemTypes.GOLD, pid)
        if not item then return false end
        item:SetDuration(dur)
        local cap = read(item, "GetMaxAmount")
        if cap and amount > math.floor(cap) then
            if not existing then deal:RemoveItemByID(item:GetID()) end
            return false
        end
        item:SetAmount(amount)
        return true
    end
    return apply(foundLump, lump, 0) and apply(foundGpt, gpt, 30)
end

local function withoutGold(items)
    local out = {}
    for _, item in ipairs(items) do
        if item.type ~= "GOLD" then out[#out+1] = item end
    end
    return out
end

local function withAmounts(items, lump, gpt)
    local out = {}
    for _, item in ipairs(items) do out[#out+1] = item end
    if lump > 0 then out[#out+1] = {type = "GOLD", amount = lump, duration = 0} end
    if gpt > 0 then out[#out+1] = {type = "GOLD", amount = gpt, duration = 30} end
    return out
end

local function validWorking(deal)
    local res = deal:Validate()
    if res ~= nil and DealValidationResult and res ~= DealValidationResult.VALID then return false end
    if deal.IsValid then return deal:IsValid() == true end
    return true
end

-- The least Gold the rival `from` sells what it has on the table for, to the last coin, and how the person can pay it: `lump`
-- now and `turnly` a turn. `short` when they cannot. Nil for what has no price of the rival's own, as a city.
local function leastFor(from, to, deal)
    if tradeBanned("DIPLOMATIC_DEAL") or tradeBanned("NO_TRADING_GOLD") then return nil end
    local p, other = contextOf(from, to)
    if not p or not deal then return nil end
    local give, get = sides(deal, from)
    local ours, unpriced = Price.priced(give)
    if #ours == 0 or unpriced > 0 or #get > 0 then return nil end
    local cost = -Price.net(p, ours, {}, other)
    if cost ~= cost or cost == math.huge then return nil end
    -- The margin is 5 Gold or a twentieth of what changes hands. Nothing below this start can be enough.
    local price = math.max(1, math.floor(math.max(cost + 5, cost / 0.95)))
    while not Price.fair(p, ours, withAmounts({}, price, 0), other) do price = price + 1 end
    local purse, income = goldCaps(deal, to)
    if price <= purse then return {price = price, lump = price, turnly = 0} end
    local factor = math.max(Price.net(p, {}, {{type = "GOLD", amount = 1, duration = 30}}, other), 1)
    local first = math.max(1, math.floor((price - purse) / factor))
    for turnly = first, math.min(first + 2, income) do
        if Price.fair(p, ours, withAmounts({}, purse, turnly), other) then return {price = price, lump = purse, turnly = turnly} end
    end
    return {price = price, short = true}
end

local function quoteQuickDeal(from, to, deal, mode, opts)
    local p, other = contextOf(from, to)
    if not p or not deal then return false, false end
    local factor = math.max(Price.net(p, {}, {{type = "GOLD", amount = 1, duration = 30}}, other), 1)
    if mode == "purchase" then
        local give, get = sides(deal, from)
        local ours, unpriced = Price.priced(give)
        if #give == 0 or unpriced > 0 or #get > 0 then return false, false end
        local maxLump, maxGpt = goldCaps(deal, to)
        local terms = Price.counter(p, ours, {}, other, {gold = maxLump, income = maxGpt})
        if not terms or not rewrite(deal, from, give, terms.give) or not rewrite(deal, to, get, terms.get) then return false, false end
        if not validWorking(deal) then return false, false end
        local finalGive, finalGet = sides(deal, from)
        return evaluate(p, finalGive, finalGet, other) == true, true
    elseif mode == "sale" then
        local give, get = sides(deal, from)
        local theirs, more = Price.priced(get)
        if #get == 0 or more > 0 or #give > 0 then return false, false end
        local worth = Price.net(p, {}, theirs, other)
        if worth <= 5 or worth == math.huge then return false, false end
        local budget = worth - math.max(5, 0.05 * worth)
        if budget < 1 then return false, false end
        local maxLump, maxGpt = goldCaps(deal, from)
        local lumpCap = math.min(maxLump, math.floor(p.gold))
        if p.credit then
            local lastingGet = math.max(Price.net(p, {}, lasting(theirs), other), 0)
            lumpCap = math.min(lumpCap, math.max(0, math.floor(p.credit + lastingGet)))
        end
        local gptCap = math.min(maxGpt, math.max(0, math.floor(p.income)))
        local lump = math.max(0, math.min(lumpCap, math.floor(budget)))
        local gpt = math.max(0, math.min(gptCap, math.floor((budget - lump) / factor)))
        while (lump > 0 or gpt > 0) and not Price.fair(p, withAmounts({}, lump, gpt), theirs, other) do
            if lump > 0 then lump = lump - 1 else gpt = gpt - 1 end
        end
        if lump == 0 and gpt == 0 then return false, false end
        if not setGold(deal, from, lump, gpt) or not validWorking(deal) then return false, false end
        local finalGive, finalGet = sides(deal, from)
        if not evaluate(p, finalGive, finalGet, other) then return false, false end
        local equalized = not (lump == maxLump and gpt == maxGpt and lump + gpt * factor < budget - factor)
        return true, equalized
    elseif mode == "exchange" then
        local aiMaxLump, aiMaxGpt = goldCaps(deal, from)
        local myMaxLump, myMaxGpt = goldCaps(deal, to)
        local aiLump, aiGpt, myLump, myGpt = 0, 0, 0, 0
        if opts and opts.isPlayerOTG then
            local gptCap = math.min(aiMaxGpt, math.max(0, math.floor(p.income)))
            if gptCap <= 0 or myMaxLump <= 5 then return false, false end
            aiGpt = math.min(gptCap, math.floor((myMaxLump - math.max(5, 0.05 * myMaxLump)) / factor))
            if aiGpt <= 0 then return false, false end
            myLump = math.max(math.ceil(aiGpt * factor / 0.95), math.ceil(aiGpt * factor + 5))
            while myLump <= myMaxLump and not Price.fair(p, withAmounts({}, 0, aiGpt), withAmounts({}, myLump, 0), other) do
                myLump = myLump + 1
            end
            if myLump > myMaxLump then
                aiGpt = aiGpt - 1
                if aiGpt <= 0 then return false, false end
                myLump = math.max(math.ceil(aiGpt * factor / 0.95), math.ceil(aiGpt * factor + 5))
                while myLump <= myMaxLump and not Price.fair(p, withAmounts({}, 0, aiGpt), withAmounts({}, myLump, 0), other) do
                    myLump = myLump + 1
                end
            end
            if myLump <= 0 or myLump > myMaxLump then return false, false end
        else
            local lumpCap = math.min(aiMaxLump, math.floor(p.gold))
            if p.credit then lumpCap = math.min(lumpCap, math.max(0, math.floor(p.credit))) end
            if lumpCap <= 0 or myMaxGpt <= 0 then return false, false end
            local maxWorth = myMaxGpt * factor
            aiLump = math.min(lumpCap, math.floor(maxWorth - math.max(5, 0.05 * maxWorth)))
            if aiLump <= 0 then return false, false end
            myGpt = math.max(1, math.ceil(aiLump / (0.95 * factor)), math.ceil((aiLump + 5) / factor))
            while myGpt <= myMaxGpt and not Price.fair(p, withAmounts({}, aiLump, 0), withAmounts({}, 0, myGpt), other) do
                myGpt = myGpt + 1
            end
            if myGpt > myMaxGpt then return false, false end
        end
        if not setGold(deal, from, aiLump, aiGpt) or not setGold(deal, to, myLump, myGpt) or not validWorking(deal) then
            return false, false
        end
        local finalGive, finalGet = sides(deal, from)
        return evaluate(p, finalGive, finalGet, other) == true, true
    elseif mode == "mtg" then
        local give, get = sides(deal, from)
        local delta = math.floor(opts and opts.delta or 0)
        if delta == 0 then return false, false end
        local isPlayerMTG = opts and opts.isPlayerMTG == true
        local isExchange = opts and opts.isGoldExchange == true
        local aiMaxLump, aiMaxGpt = goldCaps(deal, from)
        local myMaxLump, myMaxGpt = goldCaps(deal, to)
        local function goldOf(items)
            local l, g = 0, 0
            for _, item in ipairs(items) do
                if item.type == "GOLD" then
                    if (item.duration or 0) > 0 then g = g + item.amount else l = l + item.amount end
                end
            end
            return l, g
        end
        local aiLump, aiGpt = goldOf(give)
        local myLump, myGpt = goldOf(get)
        local newAiLump, newAiGpt, newMyLump, newMyGpt = aiLump, aiGpt, myLump, myGpt
        if isExchange then
            if isPlayerMTG then
                newMyGpt = math.max(1, math.min(myMaxGpt, myGpt + delta))
                if newMyGpt == myGpt then return false, false end
                local lumpCap = math.min(aiMaxLump, math.floor(p.gold))
                if p.credit then lumpCap = math.min(lumpCap, math.max(0, math.floor(p.credit))) end
                local worth = newMyGpt * factor
                newAiLump = math.min(lumpCap, math.floor(worth - math.max(5, 0.05 * worth)))
                while newAiLump > 0 and not Price.fair(p, withAmounts({}, newAiLump, 0), withAmounts({}, 0, newMyGpt), other) do
                    newAiLump = newAiLump - 1
                end
                if newAiLump <= 0 or newAiLump == aiLump then return false, false end
                newAiGpt, newMyLump = 0, 0
            else
                local gptCap = math.min(aiMaxGpt, math.max(0, math.floor(p.income)))
                newAiGpt = math.max(1, math.min(gptCap, aiGpt + delta))
                if newAiGpt == aiGpt then return false, false end
                newMyLump = math.max(math.ceil(newAiGpt * factor / 0.95), math.ceil(newAiGpt * factor + 5))
                while newMyLump <= myMaxLump and not Price.fair(p, withAmounts({}, 0, newAiGpt), withAmounts({}, newMyLump, 0), other) do
                    newMyLump = newMyLump + 1
                end
                if newMyLump <= 0 or newMyLump > myMaxLump then return false, false end
                newAiLump, newMyGpt = 0, 0
            end
        elseif isPlayerMTG then
            local ours, unpriced = Price.priced(withoutGold(give))
            local theirsBase, more = Price.priced(withoutGold(get))
            if #ours == 0 or unpriced > 0 or more > 0 then return false, false end
            newMyGpt = math.max(0, math.min(myMaxGpt, myGpt + delta))
            if newMyGpt == myGpt then return false, false end
            local baseNet = Price.net(p, ours, withAmounts(theirsBase, 0, newMyGpt), other)
            local baseMargin = Price.margin(p, ours, withAmounts(theirsBase, 0, newMyGpt), other)
            local short = baseMargin - baseNet
            newMyLump = short > 0 and math.ceil(short) or 0
            while newMyLump <= myMaxLump and not Price.fair(p, ours, withAmounts(theirsBase, newMyLump, newMyGpt), other) do
                newMyLump = newMyLump + 1
            end
            if newMyLump > myMaxLump or (newMyLump == 0 and newMyGpt == 0) then return false, false end
        else
            local theirs, more = Price.priced(withoutGold(get))
            local oursBase, unpriced = Price.priced(withoutGold(give))
            if #theirs == 0 or more > 0 or unpriced > 0 then return false, false end
            local gptCap = math.min(aiMaxGpt, math.max(0, math.floor(p.income)))
            newAiGpt = math.max(0, math.min(gptCap, aiGpt + delta))
            if newAiGpt == aiGpt then return false, false end
            local worth = Price.net(p, oursBase, theirs, other)
            local budget = worth - math.max(5, 0.05 * worth)
            local lumpCap = math.min(aiMaxLump, math.floor(p.gold))
            if p.credit then
                local lastingGet = math.max(Price.net(p, {}, lasting(theirs), other), 0)
                lumpCap = math.min(lumpCap, math.max(0, math.floor(p.credit + lastingGet)))
            end
            newAiLump = math.max(0, math.min(lumpCap, math.floor(budget - newAiGpt * factor)))
            while newAiLump > 0 and not Price.fair(p, withAmounts(oursBase, newAiLump, newAiGpt), theirs, other) do
                newAiLump = newAiLump - 1
            end
            if (newAiLump == 0 and newAiGpt == 0) or not Price.fair(p, withAmounts(oursBase, newAiLump, newAiGpt), theirs, other) then
                return false, false
            end
        end
        if not setGold(deal, from, newAiLump, newAiGpt) or not setGold(deal, to, newMyLump, newMyGpt)
            or not validWorking(deal) then
            setGold(deal, from, aiLump, aiGpt)
            setGold(deal, to, myLump, myGpt)
            return false, false
        end
        local finalGive, finalGet = sides(deal, from)
        if not evaluate(p, finalGive, finalGet, other) then
            setGold(deal, from, aiLump, aiGpt)
            setGold(deal, to, myLump, myGpt)
            return false, false
        end
        return true, true
    end
    return false, false
end

function quickDeal(op, from, to, deal, mode, opts)
    if op == "managed" then return managed(from, to) ~= nil end
    if op == "approve" then
        local p, other = contextOf(from, to)
        if not p or not deal then return false end
        local give, get = sides(deal, from)
        return evaluate(p, give, get, other) == true
    end
    if op == "quote" then return quoteQuickDeal(from, to, deal, mode, opts) end
    if op == "least" then return leastFor(from, to, deal) end
    -- The most it lends this person, nil without a limit.
    if op == "credit" then
        local p = contextOf(from, to)
        return p and p.credit
    end
    return false
end

-- `action` is how Civ VI's AI answered for the rival `from`. `press` counts the times the person asked the rival for its terms,
-- and is nil while they put the deal together themselves. Returns the answer to show and the leader's words, false while the
-- rival waits for Civ VI's word on its own terms, and nil when the answer stands.
function answerDeal(from, to, action, press)
    freshDeals()
    local say = DealProposalAction
    if not managed(from, to) then return end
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
    local p, other, partner = contextOf(from, to)
    if not p then return end
    local fair, whole, cityGift = evaluate(p, give, get, other)
    if cityGift then return end
    if fair then return last(say.ADJUSTED) end
    if not press then
        vetoed[from] = key
        return say.REJECTED, "LOC_DIPLO_DEAL_UNFAIR"
    end
    local treasury = read(partner, "GetTreasury")
    local income = read(treasury, "GetGoldYield", 0) - read(treasury, "GetTotalMaintenance", 0)
    if whole and not mine.old and propose(p, from, to, other, {gold = read(treasury, "GetGoldBalance", 0), income = income}, key) then return false end
    return say.EQUALIZE_FAILED
end
end
