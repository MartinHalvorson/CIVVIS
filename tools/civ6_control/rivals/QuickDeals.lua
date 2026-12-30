-- Optional compatibility wrapper for wltk's Quick Deals mod (5aceed03-8639-4a81-8cbf-03f54d543502).
-- Active only when Quick Deals is enabled alongside CIVVIS AI fix. Quick Deals asks Civ VI's
-- AI about a CIVVIS rival as about any other, and the rival holds the answer against its own
-- price (Price.lua/Deals.lua), as on the trade screen: an offer is listed when both take it.
-- Its rows open the trade screen for review. Stock Firaxis rivals keep Quick Deals' behavior.
local contexts = {
    qd_offerautomator = true,
    qd_popuptab_sale = true,
    qd_popuptab_purchase = true,
    qd_popuptab_exchange = true,
}
local context = string.lower(ContextPtr and ContextPtr:GetID() or "")
if not contexts[context] then return end
include(context .. ".lua")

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
            or (DealItemTypes.CITIES and kind == DealItemTypes.CITIES) then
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
        takeConverted = function()
            local offer = converted
            converted, told = nil, true
            return offer
        end,
        -- The trade screen asks Civ VI's AI once more, and that may now refuse what it has just offered for a luxury.
        -- Both sides have agreed to these terms, so they stand until a deal with the rival is made.
        hasAgreed = function(pid, other)
            return opened ~= nil and opened.pid == pid and opened.other == other and opened.turn == Game.GetCurrentGameTurn()
                and termsKey(DealManager.GetWorkingDeal(DealDirection.INCOMING, pid, other)) == opened.key
        end,
        verifyForDetails = function(pid, other, expectedKey, expectedTurn, expectedToken)
            return verifyAndConsume(pid, other, expectedKey, expectedTurn, expectedToken, true)
        end,
    }
    if ExposedMembers then ExposedMembers.CivvisRivalsQDState = state end

    LuaEvents.QD_StartAIOfferFetch.Remove(startFetch)
    OnStartAIOfferFetch = function(pid, rivals, items, sellingType, subtype, ...)
        if not api() then return startFetch(pid, rivals, items, sellingType, subtype, ...) end
        if HasJobRunning() then
            hasPending = true
            return startFetch(pid, rivals, items, sellingType, subtype, ...)
        end
        fetchJob, named = newJob(pid, rivals), false
        fetchJob.asking = sellingType ~= nil
        if ExposedMembers then ExposedMembers.CivvisRivalsQDFetch = nil end
        return startFetch(pid, fetchJob.all, items, sellingType, subtype, ...)
    end
    LuaEvents.QD_StartAIOfferFetch.Add(OnStartAIOfferFetch)

    -- Quick Deals comes here with the terms Civ VI's AI has named or taken, or with none. When they are not worth it to
    -- the rival, its own go before Civ VI's AI in the same talk, once, and are listed only if that takes them.
    ContinueToNextAIOfferFetch = function(other, sessionId, ...)
        local job = fetchJob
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
    ContinueAIOfferFetch = function(lastAction, answer, ...)
        if named and lastAction == DealProposalAction.INSPECT then
            named = false
            if answer ~= DealProposalAction.ACCEPTED then answer = DealProposalAction.REJECTED end
        end
        return continueFetch(lastAction, answer, ...)
    end

    EndAIOfferFetch = function(...)
        local job = fetchJob
        fetchJob = nil
        if hasPending then
            hasPending = false
            return endFetch(...)
        end
        if isCurrent(job) and ExposedMembers then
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
    LuaEvents.QD_StartAIGoldExchange.Add(OnStartAIGoldExchange)

    -- Gold for Gold is a loan. Quick Deals feels its way to the best rate Civ VI's AI gives on all the Gold of a rival. One
    -- of ours lends a stranger little, so it looks for the rate on that.
    SendDealForInspection = function(deal, other, ...)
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
            if HasJobRunning() then hasPending = true end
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
    LuaEvents.QD_StartMultiTurnGoldUpdate.Add(OnStartMultiTurnGoldUpdate)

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
            offer = restored and GetPlayerOfferInDeal(restored, pid, other, isAISelling) or nil
        end
        askedIn[pairKey(pid, other)] = job.session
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
    LuaEvents.QD_StartAIOfferAccept.Add(OnStartAIOfferAccept)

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
    LuaEvents.QDDealPopup_CloseRequest.Add(OnPopupCloseRequested)

    -- "View deal" in another mod's panel: these are the terms both sides have agreed to, and the other drafts go.
    LuaEvents.QD_RequestDealScreen.Add(function(other)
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
    LuaEvents.QD_OnSurpriseSession.Add(OnSurpriseSession)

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
    if ContextPtr and ContextPtr.SetShutdown then
        ContextPtr:SetShutdown(function()
            invalidateSession(nil)
            if ExposedMembers and ExposedMembers.CivvisRivalsQDState == state then
                ExposedMembers.CivvisRivalsQDState = nil
            end
        end)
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

local function onMergedOffers(offers, ...)
    clearReviewable()
    local pid = Game.GetLocalPlayer()
    local turn = Game.GetCurrentGameTurn()
    -- Quick Deals has met our rivals too. Their rows are the ones they agreed to themselves.
    local state = ExposedMembers and ExposedMembers.CivvisRivalsQDState
    local both = {}
    for _, offer in ipairs(offers or {}) do
        if not (state and state.isManaged(offer.PlayerId, pid)) then both[#both + 1] = offer end
    end
    local book = ExposedMembers and (isExchange and ExposedMembers.CivvisRivalsQDExchange or ExposedMembers.CivvisRivalsQDFetch)
    if api() and not ContextPtr:IsHidden() and book and book.pid == pid and book.turn == turn then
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
endEvent.Add(onMergedOffers)

LuaEvents.QD_EndMultiTurnGoldUpdate.Remove(endMtg)
OnEndMultiTurnGoldUpdate = function(offers, controlInstance, ...)
    local state = ExposedMembers and ExposedMembers.CivvisRivalsQDState
    local ours = state and not ContextPtr:IsHidden() and state.takeConverted()
    if ours then
        offers = {ours}
    elseif state and offers and offers[1] and state.isManaged(offers[1].PlayerId, Game.GetLocalPlayer()) then
        offers = {}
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
LuaEvents.QD_EndMultiTurnGoldUpdate.Add(OnEndMultiTurnGoldUpdate)

if type(showTab) == "function" and LuaEvents.QD_PopupShowTab then
    LuaEvents.QD_PopupShowTab.Remove(showTab)
    OnShowTab = function(...)
        clearReviewable()
        return showTab(...)
    end
    LuaEvents.QD_PopupShowTab.Add(OnShowTab)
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

PopulateAIOffer = function(offer, controls, ...)
    populate(offer, controls, ...)
    if not controls then return end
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

if LuaEvents.QDDealPopup_CloseRequest then LuaEvents.QDDealPopup_CloseRequest.Add(clearReviewable) end
if LuaEvents.QD_OnSurpriseSession then LuaEvents.QD_OnSurpriseSession.Add(clearReviewable) end
if Events and Events.LocalPlayerTurnEnd then Events.LocalPlayerTurnEnd.Add(clearReviewable) end
if Events and Events.LocalPlayerChanged then Events.LocalPlayerChanged.Add(clearReviewable) end
