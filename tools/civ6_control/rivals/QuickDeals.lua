-- Optional compatibility wrapper for wltk's Quick Deals mod (5aceed03-8639-4a81-8cbf-03f54d543502).
-- Active only when Quick Deals is enabled alongside CIVVIS AI fix. Quick Deals asks Civ VI's
-- AI about a CIVVIS rival as about any other, and the rival holds the answer against its own
-- price (Price.lua/Deals.lua), as on the trade screen: an offer is listed when both take it.
-- Its rows open the trade screen for review. Stock Firaxis rivals keep Quick Deals' behavior, except in the Purchase tab:
-- there every good that any rival can sell has a row of its own, at its least price (`goods` below).
local contexts = {
    qd_offerautomator = true,
    qd_popuptab_sale = true,
    qd_popuptab_purchase = true,
    qd_popuptab_exchange = true,
}
local context = string.lower(ContextPtr and ContextPtr:GetID() or "")
if not contexts[context] then return end
include(context .. ".lua")

-- A save can be loaded from inside a game. Should LuaEvents outlast that, a listener left there answers in the next
-- game as well. So these go at shutdown.
local leaving = {}
local function hear(event, f)
    event.Add(f)
    leaving[#leaving + 1] = function() event.Remove(f) end
end
if ContextPtr.SetShutdown then
    ContextPtr:SetShutdown(function()
        for _, leave in ipairs(leaving) do pcall(leave) end
    end)
end

local function api()
    local fn = ExposedMembers and ExposedMembers.CivvisRivalsQuickDeal
    return type(fn) == "function" and fn or nil
end

local function isManaged(other, pid)
    local fn = api()
    if not fn then return false end
    local ok, yes = pcall(fn, "managed", other, pid)
    return ok and yes == true
end

local function isApproved(other, pid, deal)
    local fn = api()
    if not fn then return false end
    local ok, yes = pcall(fn, "approve", other, pid, deal)
    return ok and yes == true
end

local function quoteDeal(other, pid, deal, mode, opts)
    local fn = api()
    if not fn then return false, false end
    local ok, built, equalized = pcall(fn, "quote", other, pid, deal, mode, opts)
    if not ok then
        print("CIVVIS AI fix could not price a Quick Deals offer", other, tostring(built))
        return false, false
    end
    return built == true, equalized ~= false
end

local function pairKey(pid, other)
    return tostring(pid) .. ":" .. tostring(other)
end

local function outgoing(pid, other)
    return DealManager.GetWorkingDeal(DealDirection.OUTGOING, pid, other)
end

-- Civ VI may still be closing the talk in which Quick Deals has just asked a rival.
local askedIn = {}
local function freePair(pid, other)
    local open = DiplomacyManager.FindOpenSessionID(pid, other)
    return not DealManager.HasPendingDeal(pid, other)
        and not DealManager.HasPendingDeal(other, pid)
        and (open == nil or open == askedIn[pairKey(pid, other)])
end

local function validDeal(deal)
    if not deal then return false end
    local res = deal:Validate()
    if res ~= nil and DealValidationResult and res ~= DealValidationResult.VALID then return false end
    if deal.IsValid then return deal:IsValid() == true end
    return res == nil or (DealValidationResult and res == DealValidationResult.VALID)
end

-- Bind a quote to the exact items, amounts, durations and sub-types on the table.
local function termsKey(deal)
    if not deal then return nil end
    local rows = {}
    for item in deal:Items() do
        local kind = item:GetType()
        local value, subtype = "", ""
        if kind == DealItemTypes.RESOURCES or kind == DealItemTypes.GREATWORK
            or (DealItemTypes.CITIES and kind == DealItemTypes.CITIES)
            or (DealItemTypes.CAPTIVE and kind == DealItemTypes.CAPTIVE) then
            value = tostring(item:GetValueType() or "")
        end
        if kind == DealItemTypes.AGREEMENTS or kind == DealItemTypes.GREATWORK then
            subtype = tostring(item:GetSubType() or "")
        end
        rows[#rows + 1] = table.concat({
            tostring(item:GetFromPlayerID() or ""),
            tostring(kind or ""),
            tostring(item:GetAmount() or 0),
            tostring(item:GetDuration() or 0),
            value,
            subtype,
        }, ":")
    end
    table.sort(rows)
    return #rows > 0 and table.concat(rows, ";") or nil
end

if context == "qd_offerautomator" then
    if type(OnStartAIOfferFetch) ~= "function" or type(EndAIOfferFetch) ~= "function"
        or type(OnStartAIGoldExchange) ~= "function" or type(EndAIGoldExchange) ~= "function"
        or type(OnStartMultiTurnGoldUpdate) ~= "function" or type(OnStartAIOfferAccept) ~= "function"
        or type(EndAIOfferAccept) ~= "function" or type(HasJobRunning) ~= "function"
        or type(GetPlayerOfferInDeal) ~= "function" or type(AddAIOfferedItemsToDeal) ~= "function"
        or type(AddHumanOfferedItemsToDeal) ~= "function" or type(OnPopupCloseRequested) ~= "function"
        or type(OnSurpriseSession) ~= "function" or type(SendDealForInspection) ~= "function"
        or type(ContinueAIOfferFetch) ~= "function" or type(ContinueToNextAIOfferFetch) ~= "function"
        or type(ContinueAIGoldExchange) ~= "function" or type(ContinueToNextAIGoldExchange) ~= "function"
        or type(ContinueMultiTurnGoldUpdate) ~= "function" or type(EndMultiTurnGoldUpdate) ~= "function"
        or type(GetPlayerGoldInDeal) ~= "function" or type(UpdatePlayerGoldInDeal) ~= "function" then
        return
    end

    local startFetch, endFetch = OnStartAIOfferFetch, EndAIOfferFetch
    local startExchange, endExchange = OnStartAIGoldExchange, EndAIGoldExchange
    local startMtg = OnStartMultiTurnGoldUpdate
    local startAccept, endAccept = OnStartAIOfferAccept, EndAIOfferAccept
    local popupClose, surpriseSession = OnPopupCloseRequested, OnSurpriseSession
    local continueFetch, nextFetch = ContinueAIOfferFetch, ContinueToNextAIOfferFetch
    local continueExchange, nextExchange = ContinueAIGoldExchange, ContinueToNextAIGoldExchange
    local continueMtg, endMtg = ContinueMultiTurnGoldUpdate, EndMultiTurnGoldUpdate
    local inspectDeal = SendDealForInspection

    local fetchJob, exchangeJob, mtgJob, hasPending = nil, nil, nil, false
    -- The rival whose own terms are before Civ VI's AI, and the row whose Gold has just been changed.
    local named, converted = false, nil
    -- Civ VI's AI has a whole deal of a search by goods before it, and says yes or no to that.
    local whole = false
    local drafts, quoted, accepting = {}, {}, {}
    -- `opened`: the terms of the row whose trade screen the person has asked for.
    local sessionToken, openingFor, opened = 0, nil, nil
    -- Another mod can have its own panels in place of Quick Deals' three, as the accessibility mod Civ VI Access has. Ours are
    -- not loaded then, and what a panel asks for is answered here. `book`: the rows of the last search, `taken` by our panel.
    -- `told`: our panel has shown the row whose Gold was changed. `closed`: what was agreed when the window closed.
    local book, told, closed = nil, false, nil

    local function clearOurDrafts(pid, keepOther)
        for pair, fp in pairs(drafts) do
            local p, o = pair:match("^(%-?%d+):(%-?%d+)$")
            p, o = tonumber(p), tonumber(o)
            if p == pid and o ~= keepOther then
                if freePair(p, o) then
                    local deal = outgoing(p, o)
                    if deal and termsKey(deal) == fp then
                        DealManager.ClearWorkingDeal(DealDirection.OUTGOING, p, o)
                    end
                end
                drafts[pair] = nil
            end
        end
    end

    local function invalidateSession(keepOther, keepDrafts)
        sessionToken = sessionToken + 1
        quoted, accepting = {}, {}
        fetchJob, exchangeJob, mtgJob, hasPending = nil, nil, nil, false
        named, converted, book = false, nil, nil
        if ExposedMembers then
            ExposedMembers.CivvisRivalsQDFetch = nil
            ExposedMembers.CivvisRivalsQDExchange = nil
        end
        local pid = Game and Game.GetLocalPlayer and Game.GetLocalPlayer() or -1
        if not keepDrafts then closed = nil end
        if pid ~= -1 and not keepDrafts then clearOurDrafts(pid, keepOther) end
    end

    local function prepareDraft(pid, other)
        if not isManaged(other, pid) or not freePair(pid, other) then return nil end
        local pair = pairKey(pid, other)
        -- An offer on its way to the trade screen stays as it was approved.
        if accepting[pair] then return nil end
        local deal = outgoing(pid, other)
        if not deal then return nil end
        if deal:GetItemCount() ~= 0 then
            -- No talk is open, so this is left from an earlier one. Civ VI clears it before
            -- the next talk (DiplomacyActionView.lua:455), and Quick Deals before its offers.
            DealManager.ClearWorkingDeal(DealDirection.OUTGOING, pid, other)
            deal = outgoing(pid, other)
            if not deal then return nil end
        end
        drafts[pair], quoted[pair] = nil, nil
        return deal, pair
    end

    local function clearTable(pid, other)
        DealManager.ClearWorkingDeal(DealDirection.OUTGOING, pid, other)
        return outgoing(pid, other)
    end

    -- A search asks every rival in turn. One of ours that is busy with another deal is left out.
    local function newJob(pid, rivals)
        local job = {pid = pid, turn = Game.GetCurrentGameTurn(), token = sessionToken, all = {}, ours = {}, isOurs = {}}
        for _, other in ipairs(rivals or {}) do
            if not isManaged(other, pid) then
                job.all[#job.all + 1] = other
            elseif prepareDraft(pid, other) then
                job.all[#job.all + 1], job.ours[#job.ours + 1], job.isOurs[other] = other, other, true
            end
        end
        return job
    end

    -- Civ VI's AI takes what is on the table. The rival does too when it is worth it by its own price.
    local function takes(job, other)
        local pid, pair = job.pid, pairKey(job.pid, other)
        local deal = outgoing(pid, other)
        if not validDeal(deal) or deal:GetItemCount(pid, other) == 0 or deal:GetItemCount(other, pid) == 0
            or not isApproved(other, pid, deal) then
            return false
        end
        drafts[pair] = termsKey(deal)
        quoted[pair] = {key = drafts[pair], turn = job.turn, token = job.token}
        return true
    end

    -- The rows of our rivals. `isRow` says which offers the tab can show.
    local function rowsOf(job, isAISelling, isRow)
        local rows = {}
        for _, other in ipairs(job.ours) do
            local pair = pairKey(job.pid, other)
            local q, deal = quoted[pair], outgoing(job.pid, other)
            local offer = q and deal and termsKey(deal) == q.key and GetPlayerOfferInDeal(deal, job.pid, other, isAISelling)
            if offer and isRow(offer) then
                offer.Civvis = true
                rows[#rows + 1] = {offer = offer, key = q.key}
            else
                drafts[pair], quoted[pair] = nil, nil
                if freePair(job.pid, other) then clearTable(job.pid, other) end
            end
        end
        return {pid = job.pid, turn = job.turn, token = job.token, rows = rows}
    end

    local function isCurrent(job)
        return job and api() and Game.GetCurrentGameTurn() == job.turn and job.token == sessionToken
    end

    -- Purchase. Quick Deals puts what a rival has to spare and the person lacks into one offer, and lists nothing when all of it
    -- together is too dear. Here every good a rival can sell is asked for by itself, its last copy too, and has a row of its own:
    -- at the least Gold for which the rival and Civ VI's AI both let it go, or as out of reach, with what is asked. Nothing is
    -- called priceless: a rival's own price is known however high it is, and what has none is refused only once Civ VI's AI has
    -- turned down all the Gold the person has. Another mod's panel shows one row a rival, and gets Quick Deals' offers as before.
    local goods = {}
    do
        -- What a rival sells of a stockpile at a time, besides all of it that the person has room for.
        local BLOCK = 10
        local addTheirs = AddAIOfferedItemsToDeal

        function goods.wanted(sellingType)
            return sellingType ~= nil and type(ITEM_TYPE) == "table" and type(DealManager.GetPossibleDealItems) == "function"
                and ExposedMembers ~= nil and ExposedMembers.CivvisRivalsQDGoods == true
        end

        -- Every good of the chosen kind that the trade screen would let the rival sell.
        local function cfgFlag(key)
            local v = GameConfiguration and GameConfiguration.GetValue and GameConfiguration.GetValue(key)
            return v == true or v == 1
        end

        local function listOf(pid, other, selling, subtype)
            if cfgFlag("DIPLOMATIC_DEAL") then return {} end
            local list, deal = {}, outgoing(pid, other)
            local function each(kind, take)
                if kind == nil or not deal then return end
                for _, entry in ipairs(DealManager.GetPossibleDealItems(other, pid, kind, deal) or {}) do
                    -- The screen greys out the rest (DiplomacyDealView.lua:1911).
                    if entry.IsValid ~= false or (DealValidationResult and entry.ValidationResult ~= nil
                        and entry.ValidationResult == DealValidationResult.MISSING_DEPENDENCY) then
                        for _, good in ipairs({take(entry)}) do
                            good.kind, good.giver, good.taker, good.name = kind, other, pid, entry.ForTypeName
                            list[#list + 1] = good
                        end
                    end
                end
            end
            if selling == ITEM_TYPE.LUXURY_RESOURCES or selling == ITEM_TYPE.STRATEGIC_RESOURCES then
                local luxury = selling == ITEM_TYPE.LUXURY_RESOURCES
                if cfgFlag(luxury and "NO_TRADING_LUXURIES" or "NO_TRADING_STRATEGICS") then return list end
                each(DealItemTypes.RESOURCES, function(entry)
                    local row, most = GameInfo.Resources[entry.ForType], entry.MaxAmount or 0
                    if not row or most <= 0 or (subtype ~= nil and entry.ForType ~= subtype)
                        or row.ResourceClassType ~= (luxury and "RESOURCECLASS_LUXURY" or "RESOURCECLASS_STRATEGIC") then
                        return
                    end
                    if luxury or not g_IsXP2Active then return {value = entry.ForType, amount = 1, turns = 30} end
                    -- What does not fit into the person's stockpile would be lost.
                    most = math.floor(math.min(most, ResourceAmountNeeded(pid, entry.ForType, true)))
                    if most <= 0 then return end
                    if most <= BLOCK then return {value = entry.ForType, amount = most, turns = 0} end
                    return {value = entry.ForType, amount = BLOCK, turns = 0}, {value = entry.ForType, amount = most, turns = 0}
                end)
            elseif ITEM_TYPE.FAVOR ~= nil and selling == ITEM_TYPE.FAVOR then
                if cfgFlag("NO_TRADING_FAVOR") then return list end
                each(DealItemTypes.FAVOR, function(entry)
                    local amount = math.floor(math.min(DIPLOMATIC_FAVOR_THRESHOLD or 20, entry.MaxAmount or 0))
                    if amount > 0 then return {value = DIPLOMATIC_FAVOR_INDEX, amount = amount, turns = 0} end
                end)
            elseif selling == ITEM_TYPE.GREAT_WORKS and subtype ~= nil then
                if cfgFlag("NO_TRADING_GREATWORKS") then return list end
                local wanted = GameInfo.GreatWorkObjectTypes[subtype]
                each(DealItemTypes.GREATWORK, function(entry)
                    local work = GameInfo.GreatWorks[entry.ForTypeDescriptionID]
                    if work and wanted and work.GreatWorkObjectType == wanted.GreatWorkObjectType then
                        return {value = entry.ForType, sub = entry.ForTypeDescriptionID, amount = 1, turns = 0}
                    end
                end)
            elseif selling == "civvis_borders" then
                if cfgFlag("NO_TRADING_AGREEMENTS") then return list end
                each(DealItemTypes.AGREEMENTS, function(entry)
                    if entry.SubType == DealAgreementTypes.OPEN_BORDERS then return {sub = entry.SubType, turns = entry.Duration} end
                end)
            elseif selling == "civvis_cities" then
                if cfgFlag("NO_TRADING_CITIES") then return list end
                -- Most of these are not for sale to anybody who could pay, so the first question is whether all their Gold would do.
                each(DealItemTypes.CITIES, function(entry) return {value = entry.ForType, sub = entry.SubType, dear = true} end)
            elseif selling == "civvis_captives" then
                if cfgFlag("NO_TRADING_CAPTIVES") then return list end
                each(DealItemTypes.CAPTIVE, function(entry) return {value = entry.ForType, dear = true} end)
            end
            return list
        end

        local function put(deal, thing)
            local kind = thing.kind
            local item
            if DealItemTypes.CITIES and kind == DealItemTypes.CITIES then
                item = deal:AddItemOfType(kind, thing.giver, thing.taker, thing.sub, thing.value)
            else
                item = deal:AddItemOfType(kind, thing.giver)
            end
            if not item then return false end
            if thing.sub ~= nil then item:SetSubType(thing.sub) end
            if thing.value ~= nil then item:SetValueType(thing.value) end
            -- The duration first: the most a side can pay depends on it (DiplomacyDealView.lua:874).
            if thing.turns ~= nil then item:SetDuration(thing.turns) end
            if (thing.amount or 0) > 0 then item:SetAmount(thing.amount) end
            return true
        end

        -- What is on the table, to be laid out again when the person picks the row.
        -- Skip engine-generated dependent child items attached to a city (resources/Great Works),
        -- which Civ VI re-spawns automatically when layOut re-adds the parent city.
        local function thingsOn(deal, pid, other)
            local things = {}
            for item in deal:Items() do
                if not (deal.GetItemParent and deal:GetItemParent(item) ~= nil) then
                    local kind, giver = item:GetType(), item:GetFromPlayerID()
                    local thing = {kind = kind, giver = giver, taker = giver == pid and other or pid, amount = item:GetAmount(), turns = item:GetDuration()}
                    if kind ~= DealItemTypes.GOLD then
                        thing.value = item:GetValueType()
                        if kind == DealItemTypes.AGREEMENTS or kind == DealItemTypes.GREATWORK or kind == DealItemTypes.CITIES then
                            thing.sub = item:GetSubType()
                        end
                        if kind == DealItemTypes.AGREEMENTS then thing.value = nil end
                        if (thing.turns or 0) == 0 and (kind == DealItemTypes.CITIES or kind == DealItemTypes.CAPTIVE) then thing.turns = nil end
                    end
                    things[#things + 1] = thing
                end
            end
            return things
        end

        local function layOut(pid, other, things)
            local deal = clearTable(pid, other)
            if not deal then return nil end
            for _, thing in ipairs(things) do
                if not put(deal, thing) then return nil end
            end
            return deal
        end

        -- The good on the table with `units` of the person's Gold: what they hold first, and then a Gold a turn at a time.
        local function bid(job, other, units)
            if units > 0 and cfgFlag("NO_TRADING_GOLD") then return nil end
            local one = job.ask
            local deal = layOut(job.pid, other, {one.good})
            if deal and units > 0 then
                local now = math.min(units, one.purse)
                UpdatePlayerGoldInDeal(deal, job.pid, now, units - now)
            end
            return deal
        end

        local function addRow(job, other, things)
            local one = job.ask
            job.ask = nil
            local deal = layOut(job.pid, other, things or {one.good})
            local key = deal and termsKey(deal)
            if not key then return end
            local row = {pid = job.pid, other = other, turn = job.turn, token = job.token, ours = job.isOurs[other] == true,
                things = thingsOn(deal, job.pid, other), key = key, name = one.good.name, short = things == nil}
            local offer
            if things then
                offer = GetPlayerOfferInDeal(deal, job.pid, other, true)
                job.found[other] = (job.found[other] or 0) + 1
            else
                -- Without a price of the rival's own it wants more than all the person has.
                local price = one.least and one.least.short and one.least.price
                offer = {PlayerId = other, OneTimeGold = price or 0, MultiTurnGold = 0, Total = price or math.huge, Equalized = true,
                    OfferedItems = GetPlayerOfferedItemsInDeal(deal, other), HasNonGoldItem = not price,
                    CivvisShort = {price = price or nil, gold = one.purse, income = one.most - one.purse}}
            end
            if not offer then return end
            for _, item in ipairs(offer.OfferedItems or {}) do
                item.Name = row.name
                -- The panel sorts by the price of each.
                if (item.Amount or 0) < 1 then item.Amount = 1 end
            end
            offer.Civvis = row.ours or nil
            offer.CivvisRow = row
            job.rows[#job.rows + 1] = {offer = offer, key = key}
        end

        -- Lays out the next question to Civ VI's AI. Notes a row for every good that is settled, and goes on with the next one.
        -- False when nothing is left to ask of this rival.
        local function arrange(job, other)
            while true do
                local one = job.ask
                if not one then
                    job.n = job.n + 1
                    local good = job.goods[other][job.n]
                    if not good then return false end
                    local deal = layOut(job.pid, other, {good})
                    if deal and deal:GetItemCount() > 0 and deal:Validate() == DealValidationResult.VALID then
                        local own = GetPlayerGoldInDeal(deal, job.pid)
                        one = {good = good, purse = math.floor(math.max(own.MaxOneTimeGold or 0, 0)), low = 0}
                        one.most = one.purse + math.floor(math.max(own.MaxMultiTurnGold or 0, 0))
                        if job.isOurs[other] then
                            local ok, least = pcall(api(), "least", other, job.pid, deal)
                            if not ok then print("CIVVIS AI fix could not price a good in Quick Deals", other, tostring(least)) end
                            one.least = ok and least or nil
                        end
                        job.ask = one
                    end
                elseif one.least and one.least.short or one.refused then
                    addRow(job, other, nil)
                elseif one.least and not one.stage then
                    one.stage, one.low, one.at = "own", one.least.lump + one.least.turnly, one.least.lump + one.least.turnly
                    if bid(job, other, one.at) then return true end
                    one.refused = true
                elseif not one.high and (one.asked or one.good.dear) then
                    one.stage, one.at = "all", one.most
                    if one.most > one.low and bid(job, other, one.at) then return true end
                    one.refused = true
                elseif not one.asked then
                    -- One side only: Civ VI's AI is asked what it would take.
                    one.stage, one.asked = "terms", true
                    if bid(job, other, 0) then return true end
                    one.refused = true
                elseif one.high - one.low <= 1 then
                    addRow(job, other, one.things)
                else
                    one.stage, one.at = "between", math.floor((one.low + one.high) / 2)
                    if bid(job, other, one.at) then return true end
                    one.low = one.at
                end
            end
        end

        -- The rival's good is on the table with something for it, and the rival takes that by its own price as well.
        local function agreed(job, other)
            local deal, good, found = outgoing(job.pid, other), job.ask.good, false
            if not validDeal(deal) or deal:GetItemCount(job.pid, other) == 0 then return nil end
            for item in deal:Items() do
                if item:GetFromPlayerID() == other and item:GetType() == good.kind
                    and (good.kind == DealItemTypes.AGREEMENTS or good.kind == DealItemTypes.FAVOR or item:GetValueType() == good.value) then
                    found = true
                end
            end
            if not found or (job.isOurs[other] and not isApproved(other, job.pid, deal)) then return nil end
            return thingsOn(deal, job.pid, other)
        end

        local function goOn(job, other, sessionId)
            if arrange(job, other) then return SendDealForInspection(outgoing(job.pid, other), other, sessionId) end
            clearTable(job.pid, other)
            -- Quick Deals settles a deal with another AI at a click when it is still the last one it agreed to.
            if job.found[other] == 1 and not job.isOurs[other] then
                for _, row in ipairs(job.rows) do
                    local its = row.offer.CivvisRow
                    if its.other == other and not its.short and layOut(job.pid, other, its.things) then
                        its.settles = DealManager.AreWorkingDealsEqual(job.pid, other) == true
                    end
                end
            end
            askedIn[pairKey(job.pid, other)] = sessionId
            return nextFetch(other, sessionId)
        end

        -- Civ VI's AI has answered, with yes or no to a whole deal or with terms of its own on the table.
        function goods.answered(job, other, sessionId, yes)
            local one = job.ask
            if one then
                local things = yes and agreed(job, other)
                if one.stage == "own" or one.stage == "terms" then
                    if things then addRow(job, other, things) end
                elseif things then
                    one.high, one.things = one.at, things
                elseif one.stage == "all" then
                    one.refused = true
                else
                    one.low = one.at
                end
            end
            return goOn(job, other, sessionId)
        end

        function goods.begin(job, selling, subtype)
            job.selling, job.subtype, job.goods, job.rows, job.found, job.n = selling, subtype, {}, {}, {}, 0
        end

        AddAIOfferedItemsToDeal = function(deal, other, ...)
            local job = fetchJob
            if not job or not job.goods then return addTheirs(deal, other, ...) end
            job.other, job.n, job.ask = other, 0, nil
            job.goods[other] = listOf(job.pid, other, job.selling, job.subtype)
            -- Quick Deals sends what is on the table now.
            if not arrange(job, other) then clearTable(job.pid, other) end
        end

        -- The person picks a row: its terms go back on the table, as they were agreed this turn.
        function goods.lay(row)
            local pair = pairKey(row.pid, row.other)
            if row.turn ~= Game.GetCurrentGameTurn() or row.token ~= sessionToken or HasJobRunning() or accepting[pair]
                or not freePair(row.pid, row.other) then
                return false
            end
            local deal = outgoing(row.pid, row.other)
            if termsKey(deal) ~= row.key then deal = layOut(row.pid, row.other, row.things) end
            if not deal or termsKey(deal) ~= row.key or not (row.short or validDeal(deal)) then
                clearTable(row.pid, row.other)
                return false
            end
            drafts[pair], quoted[pair] = nil, nil
            if row.ours and not row.short then
                drafts[pair] = row.key
                quoted[pair] = {key = row.key, turn = row.turn, token = row.token}
            end
            return true
        end

        -- The same row with the terms its arrows have led to.
        function goods.changed(row)
            local deal = outgoing(row.pid, row.other)
            local key = deal and termsKey(deal)
            if not key then return row end
            local now = {}
            for name, value in pairs(row) do now[name] = value end
            now.things, now.key = thingsOn(deal, row.pid, row.other), key
            return now
        end
    end

    -- One final approval check shared by Details review and direct Accept.
    local function verifyAndConsume(pid, other, expectedKey, expectedTurn, expectedToken, forDetails)
        local pair = pairKey(pid, other)
        if not isManaged(other, pid) or accepting[pair] then return false end
        local q = quoted[pair]
        local turn = Game.GetCurrentGameTurn()
        if not q or q.turn ~= turn or q.token ~= sessionToken then
            quoted[pair] = nil
            return false
        end
        if expectedKey ~= nil and (q.key ~= expectedKey or q.turn ~= expectedTurn or q.token ~= expectedToken) then
            quoted[pair] = nil
            return false
        end
        if not freePair(pid, other) then
            quoted[pair] = nil
            return false
        end
        local deal = outgoing(pid, other)
        if not validDeal(deal) or termsKey(deal) ~= q.key or not isApproved(other, pid, deal) then
            quoted[pair] = nil
            return false
        end
        quoted[pair] = nil
        accepting[pair] = true
        if forDetails then
            openingFor = other
            opened = {pid = pid, other = other, key = q.key, turn = turn}
        else
            drafts[pair] = nil
        end
        return true
    end

    local state = {
        isManaged = isManaged,
        layRow = goods.lay,
        changedRow = goods.changed,
        takeConverted = function()
            local offer = converted
            converted, told = nil, true
            return offer
        end,
        -- The trade screen asks Civ VI's AI once more, and that may now refuse what it has just offered for a luxury.
        -- Both sides have agreed to these terms, so they stand until a deal with the rival is made.
        -- When C++ DealManager rejects on the second ask without populating INCOMING, fall back to OUTGOING.
        hasAgreed = function(pid, other)
            if opened == nil or opened.pid ~= pid or opened.other ~= other or opened.turn ~= Game.GetCurrentGameTurn() then
                return false
            end
            local incKey = termsKey(DealManager.GetWorkingDeal(DealDirection.INCOMING, pid, other))
            if incKey ~= nil then return incKey == opened.key end
            return termsKey(outgoing(pid, other)) == opened.key
        end,
        verifyForDetails = function(pid, other, expectedKey, expectedTurn, expectedToken)
            return verifyAndConsume(pid, other, expectedKey, expectedTurn, expectedToken, true)
        end,
    }
    if ExposedMembers then ExposedMembers.CivvisRivalsQDState = state end

    LuaEvents.QD_StartAIOfferFetch.Remove(startFetch)
    OnStartAIOfferFetch = function(pid, rivals, items, sellingType, subtype, ...)
        local each = goods.wanted(sellingType)
        -- No tab may take the rows of an earlier search for its own.
        if ExposedMembers then ExposedMembers.CivvisRivalsQDFetch = nil end
        if not api() and not each then return startFetch(pid, rivals, items, sellingType, subtype, ...) end
        if HasJobRunning() then
            hasPending = true
            return startFetch(pid, rivals, items, sellingType, subtype, ...)
        end
        fetchJob, named = newJob(pid, rivals), false
        fetchJob.asking = sellingType ~= nil
        if each then goods.begin(fetchJob, sellingType, subtype) end
        return startFetch(pid, fetchJob.all, items, sellingType, subtype, ...)
    end
    hear(LuaEvents.QD_StartAIOfferFetch, OnStartAIOfferFetch)

    -- Quick Deals comes here with the terms Civ VI's AI has named or taken, or with none. When they are not worth it to
    -- the rival, its own go before Civ VI's AI in the same talk, once, and are listed only if that takes them.
    ContinueToNextAIOfferFetch = function(other, sessionId, ...)
        local job = fetchJob
        -- The terms Civ VI's AI has named, or none, or a table Civ VI does not allow.
        if job and job.goods then return goods.answered(job, other, sessionId, job.ask ~= nil and job.ask.stage == "terms") end
        if job and job.isOurs[other] then
            if not takes(job, other) then
                local deal, first = clearTable(job.pid, other), job.isOurs[other] ~= "named"
                job.isOurs[other] = "named"
                if first and deal then
                    if job.asking then AddAIOfferedItemsToDeal(deal, other) else AddHumanOfferedItemsToDeal(deal, other) end
                    if quoteDeal(other, job.pid, deal, job.asking and "purchase" or "sale") and validDeal(deal) then
                        named = other
                        return SendDealForInspection(deal, other, sessionId)
                    end
                    clearTable(job.pid, other)
                end
            end
            askedIn[pairKey(job.pid, other)] = sessionId
        end
        return nextFetch(other, sessionId, ...)
    end

    -- Quick Deals knows a yes and a no to a whole offer, and would wait for ever on anything else.
    ContinueAIOfferFetch = function(lastAction, answer, sessionId, ...)
        local job = fetchJob
        if whole and lastAction == DealProposalAction.INSPECT then
            whole = false
            if job and job.goods and job.ask and job.ask.stage ~= "terms" then
                return goods.answered(job, job.other, sessionId, answer == DealProposalAction.ACCEPTED)
            end
            if answer ~= DealProposalAction.ACCEPTED then answer = DealProposalAction.REJECTED end
        end
        if named and lastAction == DealProposalAction.INSPECT then
            named = false
            if answer ~= DealProposalAction.ACCEPTED then answer = DealProposalAction.REJECTED end
        end
        return continueFetch(lastAction, answer, sessionId, ...)
    end

    EndAIOfferFetch = function(...)
        local job = fetchJob
        fetchJob = nil
        if hasPending then
            hasPending = false
            return endFetch(...)
        end
        if job and job.goods and ExposedMembers then
            if job.turn == Game.GetCurrentGameTurn() and job.token == sessionToken then
                book = {pid = job.pid, turn = job.turn, token = job.token, rows = job.rows, goods = true}
                ExposedMembers.CivvisRivalsQDFetch = book
            end
        elseif isCurrent(job) and ExposedMembers then
            book = rowsOf(job, job.asking, function() return true end)
            ExposedMembers.CivvisRivalsQDFetch = book
        end
        return endFetch(...)
    end

    LuaEvents.QD_StartAIGoldExchange.Remove(startExchange)
    OnStartAIGoldExchange = function(pid, rivals, isPlayerOTG, ...)
        if not api() then return startExchange(pid, rivals, isPlayerOTG, ...) end
        if HasJobRunning() then
            hasPending = true
            return startExchange(pid, rivals, isPlayerOTG, ...)
        end
        exchangeJob, named = newJob(pid, rivals), false
        exchangeJob.isPlayerOTG = isPlayerOTG == true
        if ExposedMembers then ExposedMembers.CivvisRivalsQDExchange = nil end
        return startExchange(pid, exchangeJob.all, isPlayerOTG, ...)
    end
    hear(LuaEvents.QD_StartAIGoldExchange, OnStartAIGoldExchange)

    -- Gold for Gold is a loan. Quick Deals feels its way to the best rate Civ VI's AI gives on all the Gold of a rival. One
    -- of ours lends a stranger little, so it looks for the rate on that.
    SendDealForInspection = function(deal, other, ...)
        if fetchJob and fetchJob.goods then
            deal = outgoing(fetchJob.pid, other)
            if not deal or deal:GetItemCount() == 0 then return ContinueToNextAIOfferFetch(other, ...) end
            whole = fetchJob.ask ~= nil and fetchJob.ask.stage ~= "terms"
        end
        local job = exchangeJob
        if deal and job and job.isOurs[other] and not job.isPlayerOTG then
            job.credit = job.credit or {}
            job.credit[other] = job.credit[other] or api() and api()("credit", other, job.pid) or math.huge
            local over = GetPlayerGoldInDeal(deal, other).OneTimeGold - job.credit[other]
            if over > 0 then UpdatePlayerGoldInDeal(deal, other, -math.ceil(over), 0) end
        end
        return inspectDeal(deal, other, ...)
    end

    -- Then as in a search for goods: the rival's own rate, once, when the best of Civ VI's AI is not worth it.
    ContinueToNextAIGoldExchange = function(other, sessionId, ...)
        local job = exchangeJob
        if job and job.isOurs[other] then
            if not takes(job, other) then
                local deal, first = clearTable(job.pid, other), job.isOurs[other] ~= "named"
                job.isOurs[other] = "named"
                if first and deal and quoteDeal(other, job.pid, deal, "exchange", {isPlayerOTG = job.isPlayerOTG}) and validDeal(deal) then
                    named = other
                    return SendDealForInspection(deal, other, sessionId)
                end
                clearTable(job.pid, other)
            end
            askedIn[pairKey(job.pid, other)] = sessionId
        end
        return nextExchange(other, sessionId, ...)
    end

    ContinueAIGoldExchange = function(lastAction, answer, sessionId, ...)
        local other = named
        if exchangeJob and other and lastAction == DealProposalAction.INSPECT then
            named = false
            if answer ~= DealProposalAction.ACCEPTED then clearTable(exchangeJob.pid, other) end
            return ContinueToNextAIGoldExchange(other, sessionId)
        end
        return continueExchange(lastAction, answer, sessionId, ...)
    end

    EndAIGoldExchange = function(...)
        local job = exchangeJob
        exchangeJob = nil
        if hasPending then
            hasPending = false
            return endExchange(...)
        end
        if isCurrent(job) and ExposedMembers then
            book = rowsOf(job, true, function(offer)
                return offer.OfferedItems and #offer.OfferedItems == 1
            end)
            ExposedMembers.CivvisRivalsQDExchange = book
        end
        return endExchange(...)
    end

    LuaEvents.QD_StartMultiTurnGoldUpdate.Remove(startMtg)
    OnStartMultiTurnGoldUpdate = function(pid, other, delta, controlInstance, isPlayerMTG, isGoldExchange, goldRatio, ...)
        if not api() or not isManaged(other, pid) then
            if HasJobRunning() then
                hasPending = true
            else
                converted = nil
            end
            return startMtg(pid, other, delta, controlInstance, isPlayerMTG, isGoldExchange, goldRatio, ...)
        end
        if HasJobRunning() then return end
        local pair = pairKey(pid, other)
        local q = quoted[pair]
        local turn = Game.GetCurrentGameTurn()
        if not q or q.turn ~= turn or q.token ~= sessionToken or accepting[pair] or not freePair(pid, other) then
            LuaEvents.QD_EndMultiTurnGoldUpdate({}, controlInstance)
            return
        end
        local deal = outgoing(pid, other)
        if not deal or termsKey(deal) ~= q.key then
            quoted[pair] = nil
            LuaEvents.QD_EndMultiTurnGoldUpdate({}, controlInstance)
            return
        end
        converted = nil
        mtgJob = {pid = pid, other = other, turn = turn, token = sessionToken, row = controlInstance, opts = {
            delta = delta,
            isPlayerMTG = isPlayerMTG == true,
            isGoldExchange = isGoldExchange == true,
        }}
        return startMtg(pid, other, delta, controlInstance, isPlayerMTG, isGoldExchange, goldRatio, ...)
    end
    hear(LuaEvents.QD_StartMultiTurnGoldUpdate, OnStartMultiTurnGoldUpdate)

    -- The arrows of a row trade Gold now against Gold a turn. The rival names its price for that, and when it has none or
    -- Civ VI's AI refuses it, Quick Deals looks for the terms of Civ VI's AI. The row keeps its old ones unless both agree.
    local function restore(job)
        local deal = outgoing(job.pid, job.other)
        for who, was in pairs(job.was or {}) do
            local now = GetPlayerGoldInDeal(deal, who)
            UpdatePlayerGoldInDeal(deal, who, was.OneTimeGold - now.OneTimeGold, was.MultiTurnGold - now.MultiTurnGold)
        end
        return deal
    end

    ContinueMultiTurnGoldUpdate = function(other, lastAction, answer, sessionId, ...)
        local job = mtgJob
        if not job or job.native then return continueMtg(other, lastAction, answer, sessionId, ...) end
        local pid, deal = job.pid, outgoing(job.pid, job.other)
        other = job.other
        if lastAction == nil then
            local open = DiplomacyManager.FindOpenSessionID(pid, other)
            if open == nil then return continueMtg(other) end
            lastAction, sessionId = 0, open
        end
        job.session = sessionId
        if lastAction == 0 then
            job.was = {[pid] = GetPlayerGoldInDeal(deal, pid), [other] = GetPlayerGoldInDeal(deal, other)}
            if quoteDeal(other, pid, deal, "mtg", job.opts) and validDeal(deal) then
                return SendDealForInspection(deal, other, sessionId)
            end
        elseif answer == DealProposalAction.ACCEPTED then
            DiplomacyManager.CloseSession(sessionId)
            return EndMultiTurnGoldUpdate()
        end
        job.native = true
        restore(job)
        return continueMtg(other, 0, 0, sessionId)
    end

    EndMultiTurnGoldUpdate = function(...)
        local job = mtgJob
        mtgJob = nil
        if job then askedIn[pairKey(job.pid, job.other)] = job.session end
        if hasPending then
            hasPending = false
            converted = nil
            return endMtg(...)
        end
        if not job then return endMtg(...) end
        local pid, other = job.pid, job.other
        local deal = outgoing(pid, other)
        local isAISelling = job.opts.isPlayerMTG or job.opts.isGoldExchange
        local offer = isCurrent(job) and takes(job, other) and GetPlayerOfferInDeal(deal, pid, other, isAISelling)
        if offer then
            offer.Civvis = true
            offer.CivvisKey, offer.CivvisTurn, offer.CivvisToken = termsKey(deal), job.turn, job.token
            converted = offer
        else
            local restored = restore(job)
            if restored and isCurrent(job) then takes(job, other) end
            offer = restored and GetPlayerOfferInDeal(restored, pid, other, isAISelling) or nil
        end
        told = false
        endMtg(...)
        -- Quick Deals has told the panel what Civ VI's AI said. The row of another mod's panel gets what is on the table.
        if not told and offer and not HasJobRunning() then
            converted = nil
            LuaEvents.QD_EndMultiTurnGoldUpdate({offer}, job.row)
        end
    end

    LuaEvents.QD_StartAIOfferAccept.Remove(startAccept)
    OnStartAIOfferAccept = function(pid, other, ...)
        if not api() or not isManaged(other, pid) then
            if HasJobRunning() then hasPending = true end
            return startAccept(pid, other, ...)
        end
        if accepting[pairKey(pid, other)] then return end
        if HasJobRunning() then
            hasPending = true
            return startAccept(pid, other, ...)
        end
        if not verifyAndConsume(pid, other, nil, nil, nil, false) then return end
        return startAccept(pid, other, ...)
    end
    hear(LuaEvents.QD_StartAIOfferAccept, OnStartAIOfferAccept)

    EndAIOfferAccept = function(...)
        accepting = {}
        if hasPending then hasPending = false end
        return endAccept(...)
    end

    LuaEvents.QDDealPopup_CloseRequest.Remove(popupClose)
    OnPopupCloseRequested = function(...)
        local keep = openingFor
        openingFor, closed = nil, nil
        -- The window closes before it asks for the trade screen (qd_dealpopup.lua:202), and only our panel says so first.
        if keep == nil and book and not book.taken then
            closed = {pid = Game.GetLocalPlayer(), turn = Game.GetCurrentGameTurn(), quoted = quoted}
        end
        invalidateSession(keep, closed ~= nil)
        return popupClose(...)
    end
    hear(LuaEvents.QDDealPopup_CloseRequest, OnPopupCloseRequested)

    -- "View deal" in another mod's panel: these are the terms both sides have agreed to, and the other drafts go.
    hear(LuaEvents.QD_RequestDealScreen, function(other)
        local was, pid = closed, Game.GetLocalPlayer()
        closed = nil
        if not was or was.pid ~= pid then return end
        local managedOther = isManaged(other, pid)
        clearOurDrafts(pid, managedOther and other or nil)
        if not managedOther or was.turn ~= Game.GetCurrentGameTurn() then return end
        local q = was.quoted[pairKey(pid, other)]
        if q and q.turn == was.turn and termsKey(outgoing(pid, other)) == q.key then
            opened = {pid = pid, other = other, key = q.key, turn = was.turn}
        end
    end)

    LuaEvents.QD_OnSurpriseSession.Remove(surpriseSession)
    OnSurpriseSession = function(...)
        openingFor, closed = nil, nil
        invalidateSession(nil)
        return surpriseSession(...)
    end
    hear(LuaEvents.QD_OnSurpriseSession, OnSurpriseSession)

    local function onTurnInvalidated()
        openingFor, opened, closed = nil, nil, nil
        invalidateSession(nil)
    end
    if Events and Events.DiplomacyDealEnacted then
        Events.DiplomacyDealEnacted.Add(function(from, to)
            if opened and (from == opened.other or to == opened.other) then opened = nil end
        end)
    end
    if Events and Events.LocalPlayerTurnEnd then Events.LocalPlayerTurnEnd.Add(onTurnInvalidated) end
    if Events and Events.LocalPlayerChanged then Events.LocalPlayerChanged.Add(onTurnInvalidated) end
    leaving[#leaving + 1] = function()
        invalidateSession(nil)
        if ExposedMembers and ExposedMembers.CivvisRivalsQDState == state then
            ExposedMembers.CivvisRivalsQDState = nil
        end
    end
    return
end

-- Sale, Purchase and Exchange tabs: merge CIVVIS quotes, route managed rows through Details,
-- and preserve native behavior for stock Firaxis rivals.
local isExchange = context == "qd_popuptab_exchange"
local endEvent = isExchange and LuaEvents.QD_EndAIGoldExchange or LuaEvents.QD_EndAIOfferFetch
local endHandler = isExchange and OnEndAIGoldExchange or OnEndAIOfferFetch
if type(endHandler) ~= "function" or type(OnEndMultiTurnGoldUpdate) ~= "function"
    or type(PopulateAIOffer) ~= "function" or type(OnShowDealDetails) ~= "function"
    or type(OnAcceptDeal) ~= "function" then
    return
end

local endMtg = OnEndMultiTurnGoldUpdate
local populate = PopulateAIOffer
local showDetails, acceptDeal = OnShowDealDetails, OnAcceptDeal
local showTab = OnShowTab
local reviewable = {}

local function clearReviewable()
    reviewable = {}
end

-- The Purchase tab has a row for every good of a rival, so a line of controls stands for a good and not for a rival.
local rowOf = setmetatable({}, {__mode = "k"})
local setAmountTo = OnUpdateMultiTurnGold
if context == "qd_popuptab_purchase" and ExposedMembers and type(ITEM_TYPE_OPTIONS) == "table" and type(setAmountTo) == "function" then
    ExposedMembers.CivvisRivalsQDGoods = true
    -- What a rival can sell besides Quick Deals' own kinds, in the game's words.
    for _, option in ipairs({
        {"LOC_DIPLOACTION_OPEN_BORDERS_NAME", "civvis_borders"},
        {"LOC_REPORTS_CITIES", "civvis_cities"},
        {"LOC_ESPIONAGEOVERVIEW_CAPTURED_SPIES_HEADER", "civvis_captives"},
    }) do
        ITEM_TYPE_OPTIONS[#ITEM_TYPE_OPTIONS + 1] = option
    end
    local iconOf, toolTipOf = GetItemTypeIcon, GetItemToolTip
    GetItemTypeIcon = function(item, ...)
        if DealItemTypes.CITIES and item.Type == DealItemTypes.CITIES then return "ICON_BUILDINGS", 45 end
        if DealItemTypes.CAPTIVE and item.Type == DealItemTypes.CAPTIVE then return "ICON_UNIT_SPY" end
        return iconOf(item, ...)
    end
    GetItemToolTip = function(item, ...) return toolTipOf(item, ...) or item.Name or "" end
    -- The arrows of a row, and a right click on its Gold.
    OnUpdateMultiTurnGold = function(other, delta, controls, ...)
        local row = controls and rowOf[controls]
        if row then
            local state = ExposedMembers.CivvisRivalsQDState
            if row.short or not state or not state.layRow(row) then return end
        end
        return setAmountTo(other, delta, controls, ...)
    end
    leaving[#leaving + 1] = function() ExposedMembers.CivvisRivalsQDGoods = nil end
end

local function onMergedOffers(offers, ...)
    clearReviewable()
    local pid = Game.GetLocalPlayer()
    local turn = Game.GetCurrentGameTurn()
    -- Quick Deals has met our rivals too. Their rows are the ones they agreed to themselves.
    local state = ExposedMembers and ExposedMembers.CivvisRivalsQDState
    local book = ExposedMembers and (isExchange and ExposedMembers.CivvisRivalsQDExchange or ExposedMembers.CivvisRivalsQDFetch)
    local isNow = book and not ContextPtr:IsHidden() and book.pid == pid and book.turn == turn
    if isNow and book.goods then
        book.taken = true
        local rows = {}
        for _, row in ipairs(book.rows) do rows[#rows + 1] = row.offer end
        return endHandler(rows, ...)
    end
    local both = {}
    for _, offer in ipairs(offers or {}) do
        if not (state and state.isManaged(offer.PlayerId, pid)) then both[#both + 1] = offer end
    end
    if api() and isNow then
        book.taken = true
        for _, row in ipairs(book.rows or {}) do
            reviewable[row.offer.PlayerId] = { key = row.key, turn = turn, token = book.token }
            both[#both + 1] = row.offer
        end
    end
    return endHandler(both, ...)
end

endEvent.Remove(endHandler)
if isExchange then
    OnEndAIGoldExchange = onMergedOffers
else
    OnEndAIOfferFetch = onMergedOffers
end
hear(endEvent, onMergedOffers)

LuaEvents.QD_EndMultiTurnGoldUpdate.Remove(endMtg)
OnEndMultiTurnGoldUpdate = function(offers, controlInstance, ...)
    local state = ExposedMembers and ExposedMembers.CivvisRivalsQDState
    local ours = state and not ContextPtr:IsHidden() and state.takeConverted()
    if ours then
        offers = {ours}
    elseif state and offers and offers[1] and state.isManaged(offers[1].PlayerId, Game.GetLocalPlayer()) then
        offers = {}
    end
    local row = controlInstance and rowOf[controlInstance]
    if row and state and offers and offers[1] then
        local updated = state.changedRow(row)
        offers[1].CivvisRow = updated
        rowOf[controlInstance] = updated
        for _, item in ipairs(offers[1].OfferedItems or {}) do
            item.Name = row.name
            if (item.Amount or 0) < 1 then item.Amount = 1 end
        end
    end
    if not ContextPtr:IsHidden() and offers and #offers > 0 and offers[1].Civvis then
        local offer = offers[1]
        reviewable[offer.PlayerId] = {
            key = offer.CivvisKey,
            turn = offer.CivvisTurn,
            token = offer.CivvisToken,
        }
    end
    return endMtg(offers, controlInstance, ...)
end
hear(LuaEvents.QD_EndMultiTurnGoldUpdate, OnEndMultiTurnGoldUpdate)

if type(showTab) == "function" and LuaEvents.QD_PopupShowTab then
    LuaEvents.QD_PopupShowTab.Remove(showTab)
    OnShowTab = function(...)
        clearReviewable()
        return showTab(...)
    end
    hear(LuaEvents.QD_PopupShowTab, OnShowTab)
end

OnShowDealDetails = function(other, ...)
    local pid = Game.GetLocalPlayer()
    local state = ExposedMembers and ExposedMembers.CivvisRivalsQDState
    if state and state.isManaged(other, pid) then
        local row = reviewable[other]
        if not row then return end
        reviewable[other] = nil
        if not state.verifyForDetails(pid, other, row.key, row.turn, row.token) then return end
    end
    return showDetails(other, ...)
end

OnAcceptDeal = function(other, ...)
    local pid = Game.GetLocalPlayer()
    local state = ExposedMembers and ExposedMembers.CivvisRivalsQDState
    if state and state.isManaged(other, pid) then
        return OnShowDealDetails(other, ...)
    end
    return acceptDeal(other, ...)
end

-- A row of the Purchase tab: its button opens the trade screen with the good and its price, or with the good alone when the
-- price is out of reach, for the person to offer something else.
local function showRow(offer, row, controls)
    local state = ExposedMembers and ExposedMembers.CivvisRivalsQDState
    local function currentRow()
        return (controls and rowOf[controls]) or row
    end
    local function view()
        local active = currentRow()
        if not state or not state.layRow(active) then return end
        if active.short then return showDetails(active.other) end
        reviewable[active.other] = {key = active.key, turn = active.turn, token = active.token}
        return OnShowDealDetails(active.other)
    end
    local settles = row.settles and not row.short and not offer.HasNonGoldItem
    if controls.AcceptDeal then
        controls.AcceptDeal:SetHide(not settles)
        controls.AcceptDeal:RegisterCallback(Mouse.eLClick, function()
            local active = currentRow()
            if state and state.layRow(active) and DealManager.AreWorkingDealsEqual(active.pid, active.other) then
                return OnAcceptDeal(active.other)
            end
            return view()
        end)
    end
    if controls.DealDetails then
        controls.DealDetails:SetHide(settles == true)
        controls.DealDetails:RegisterCallback(Mouse.eLClick, view)
    end
    -- Bind click directly on SelectButton so LeaderIcon:AttachInstance() does not call Reset() and hide Relationship/TeamRibbon badges.
    if controls.LeaderTargetIcon and controls.LeaderTargetIcon.SelectButton then
        controls.LeaderTargetIcon.SelectButton:RegisterCallback(Mouse.eLClick, view)
    elseif controls.LeaderTargetIcon and LeaderIcon then
        LeaderIcon:AttachInstance(controls.LeaderTargetIcon):RegisterCallback(Mouse.eLClick, view)
    end
    local short = offer.CivvisShort
    if not short then return end
    local function gold(amount) return tostring(amount) .. " [ICON_Gold]" end
    local has = gold(short.gold) .. " + " .. gold(short.income) .. "/[ICON_Turn]"
    if controls.IncreaseMTG then controls.IncreaseMTG:SetDisabled(true) end
    if controls.DecreaseMTG then controls.DecreaseMTG:SetDisabled(true) end
    if controls.OneTimeGold then
        if controls.OneTimeGold.AmountText then
            controls.OneTimeGold.AmountText:SetText("[COLOR:Civ6Red]" .. (short.price or ">" .. short.gold) .. "[ENDCOLOR]")
        end
        if controls.OneTimeGold.SelectButton then
            controls.OneTimeGold.SelectButton:SetDisabled(true)
            if controls.OneTimeGold.SelectButton.SetToolTipString then
                controls.OneTimeGold.SelectButton:SetToolTipString("")
            end
        end
    end
    if not short.price and controls.MultiTurnGold then
        if controls.MultiTurnGold.AmountText then
            controls.MultiTurnGold.AmountText:SetText("[COLOR:Civ6Red]>" .. short.income .. "[ENDCOLOR]")
        end
        if controls.UnknownType and controls.UnknownType.SelectButton then
            controls.UnknownType.SelectButton:SetHide(true)
        end
    end
    if controls.ExtraIndicator then
        controls.ExtraIndicator:SetHide(false)
        controls.ExtraIndicator:SetToolTipString(Locale.Lookup("LOC_DEAL_GOLD_NOT_ENOUGH_IN_TREASURY") .. ": " .. has
            .. (short.price and " < " .. gold(short.price) or ""))
    end
end

PopulateAIOffer = function(offer, controls, ...)
    populate(offer, controls, ...)
    if not controls then return end
    rowOf[controls] = offer and offer.CivvisRow or nil
    if offer and offer.CivvisRow then return showRow(offer, offer.CivvisRow, controls) end
    if offer and offer.Civvis then
        if controls.DealDetails then
            if controls.AcceptDeal then controls.AcceptDeal:SetHide(true) end
            controls.DealDetails:SetHide(false)
            controls.DealDetails:RegisterCallback(Mouse.eLClick, function() OnShowDealDetails(offer.PlayerId) end)
        elseif controls.AcceptDeal then
            if controls.AcceptDeal.LocalizeAndSetText then
                controls.AcceptDeal:LocalizeAndSetText("LOC_DIPLO_CHOICE_VIEW_DEAL")
            elseif controls.AcceptDeal.SetText then
                controls.AcceptDeal:SetText(Locale and Locale.Lookup("LOC_DIPLO_CHOICE_VIEW_DEAL") or "Details")
            end
            controls.AcceptDeal:RegisterCallback(Mouse.eLClick, function() OnShowDealDetails(offer.PlayerId) end)
        end
    elseif isExchange and controls.AcceptDeal then
        -- InstanceManager pools rows across refreshes: restore stock label for Firaxis rivals.
        if controls.AcceptDeal.LocalizeAndSetText then
            controls.AcceptDeal:LocalizeAndSetText("LOC_DIPLOMACY_DEAL_ACCEPT_DEAL")
        elseif controls.AcceptDeal.SetText then
            controls.AcceptDeal:SetText(Locale and Locale.Lookup("LOC_DIPLOMACY_DEAL_ACCEPT_DEAL") or "Accept Deal")
        end
    end
end

if LuaEvents.QDDealPopup_CloseRequest then hear(LuaEvents.QDDealPopup_CloseRequest, clearReviewable) end
if LuaEvents.QD_OnSurpriseSession then hear(LuaEvents.QD_OnSurpriseSession, clearReviewable) end
if Events and Events.LocalPlayerTurnEnd then Events.LocalPlayerTurnEnd.Add(clearReviewable) end
if Events and Events.LocalPlayerChanged then Events.LocalPlayerChanged.Add(clearReviewable) end
