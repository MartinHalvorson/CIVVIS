local swapLuxuries
do
-- Spare luxuries for luxuries, or for a little Gold. A second copy of a luxury pleases nobody, and the first copy of another kind pleases four
-- cities. Two people at one table swap them at once. Civ VI's own AI does so once in several games: in 148 recorded games
-- a rival took one luxury from another rival every hundred turns, and at turn 100 it held five kinds and five spare copies.
--
-- The offer is that of the trade screen (DiplomacyDealView.lua:1316-1345 and 1712-1722 in Gathering Storm): one of ours, of
-- which we have two or more, or some Gold a turn, for one of theirs, of which they show two or more. Civ VI's AI answers for
-- the other rival and takes it or leaves it. A person is never asked. No talk is opened: an offer needs none, and an open one holds the turn.
local offered = {}
-- What a player could trade away, as the screen lists it for the other side.
local function goods(from, to)
    local list = {}
    for _, entry in ipairs(DealManager.GetPossibleDealItems(from, to, DealItemTypes.RESOURCES) or {}) do
        local row = GameInfo.Resources[entry.ForType]
        if row and row.ResourceClassType == "RESOURCECLASS_LUXURY" and entry.IsValid ~= false and (entry.MaxAmount or 0) > 0 then
            list[row.Index] = entry.MaxAmount
        end
    end
    return list
end

-- Put `terms` {giver, kind of item, resource or nil, amount, optional duration} before the other rival. True when the offer went out.
local function offerDeal(id, other, terms)
    DealManager.ClearWorkingDeal(DealDirection.OUTGOING, id, other)
    local deal = DealManager.GetWorkingDeal(DealDirection.OUTGOING, id, other)
    if not deal then return end
    for _, term in ipairs(terms) do
        local item = deal:AddItemOfType(term[2], term[1])
        if not item then return end
        if term[3] then item:SetValueType(term[3]) end
        if term[5] == 0 then
            -- The trade screen resolves the cap after switching to lump Gold.
            item:SetDuration(0)
            if read(item, "GetMaxAmount", 0) < term[4] then return end
            item:SetAmount(term[4])
            if read(item, "GetDuration", -1) ~= 0 or read(item, "GetAmount", 0) ~= term[4] then return end
        else
            item:SetAmount(term[4])
            item:SetDuration(30)
        end
    end
    if not deal:IsValid() then return end
    DealManager.SendWorkingDeal(DealProposalAction.PROPOSED, id, other)
    return true
end

-- The kinds of `list` with two copies or more, the largest heap first.
local function spare(list, fits)
    local order = {}
    for index, amount in pairs(list) do
        if amount >= 2 and fits(index) then order[#order+1] = index end
    end
    table.sort(order, function(a, b)
        if list[a] ~= list[b] then return list[a] > list[b] end
        return a < b
    end)
    return order
end

function swapLuxuries(id)
    local player = Players[id]
    if not eligible(player) or not (DealManager and DealManager.GetPossibleDealItems and DealManager.SendWorkingDeal) then return end
    local turn, stock, diplo = Game.GetCurrentGameTurn(), player:GetResources(), player:GetDiplomacy()
    local gone, coming, treasury = {}, {}, read(player, "GetTreasury")
    local income = read(treasury, "GetGoldYield", 0) - read(treasury, "GetTotalMaintenance", 0)
    -- In private Premier practice a change in either budget could make
    -- a running payment illegal. Pay the same total up front. Keep a
    -- reserve of one opening bid and account for every pending offer.
    local marker = GameInfo.GlobalParameters and GameInfo.GlobalParameters.CIVVIS_CPL_UNASSISTED
    local cash = marker and tonumber(marker.Value) == 1
    local budget = cash and math.floor(read(treasury, "GetGoldBalance", 0)) - 60 or 0
    for _, partner in ipairs(PlayerManager.GetAliveMajors()) do
        local other = partner:GetID()
        if other ~= id and not partner:IsHuman() and read(diplo, "HasMet", false, other) and not read(diplo, "IsAtWarWith", true, other) then
            local ours, theirs = goods(id, other), goods(other, id)
            for index, amount in pairs(gone) do ours[index] = ours[index] and ours[index] - amount end
            local give = spare(ours, function(index) return not theirs[index] end)
            local take = spare(theirs, function(index) return not coming[index] and read(stock, "GetResourceAmount", 1, index) == 0 end)
            -- One offer to a rival a turn. What it refused is not asked again for ten turns.
            local sent = false
            for _, mine in ipairs(give) do
                for _, wish in ipairs(take) do
                    local key = table.concat({id, other, mine, wish}, ":")
                    if not sent and (offered[key] or -10) <= turn - 10 then
                        offered[key] = turn
                        sent = offerDeal(id, other, {{id, DealItemTypes.RESOURCES, mine, 1}, {other, DealItemTypes.RESOURCES, wish, 1}})
                        if sent then gone[mine], coming[wish] = (gone[mine] or 0) + 1, true end
                    end
                end
            end
            -- Nothing to swap: Gold a turn. Two is enough for most, and a refusal raises the next offer by two.
            for _, wish in ipairs(take) do
                local key = table.concat({id, other, wish}, ":")
                local last = offered[key]
                local price = last and last.turn > turn - 12 and last.price + 2 or 2
                local total = cash and price * 30 or price
                if not sent and price <= 8 and income >= 20 + price and (not cash or budget >= total) then
                    offered[key] = {turn = turn, price = price}
                    sent = offerDeal(id, other, {{id, DealItemTypes.GOLD, nil, total, cash and 0 or 30},
                        {other, DealItemTypes.RESOURCES, wish, 1}})
                    if sent then
                        income, coming[wish] = income - price, true
                        if cash then budget = budget - total end
                    end
                end
            end
        end
    end
end
end
