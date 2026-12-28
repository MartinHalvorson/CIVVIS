-- Optional compatibility wrapper for wltk's Quick Deals mod (5aceed03-8639-4a81-8cbf-03f54d543502).
-- Active only when Quick Deals is enabled alongside CIVVIS AI fix. CIVVIS rivals are
-- quoted locally with Price.lua/Deals.lua across Sale, Purchase and Exchange and routed
-- through Details for review. Stock Firaxis rivals keep Quick Deals' native behavior.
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

local function freePair(pid, other)
    return not DealManager.HasPendingDeal(pid, other)
        and not DealManager.HasPendingDeal(other, pid)
        and DiplomacyManager.FindOpenSessionID(pid, other) == nil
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
        or type(OnSurpriseSession) ~= "function" then
        return
    end

    local startFetch, endFetch = OnStartAIOfferFetch, EndAIOfferFetch
    local startExchange, endExchange = OnStartAIGoldExchange, EndAIGoldExchange
    local startMtg = OnStartMultiTurnGoldUpdate
    local startAccept, endAccept = OnStartAIOfferAccept, EndAIOfferAccept
    local popupClose, surpriseSession = OnPopupCloseRequested, OnSurpriseSession

    local fetchJob, exchangeJob, hasPending = nil, nil, false
    local drafts, quoted, accepting = {}, {}, {}
    local sessionToken, openingFor = 0, nil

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

    local function invalidateSession(keepOther)
        sessionToken = sessionToken + 1
        quoted, accepting = {}, {}
        fetchJob, exchangeJob, hasPending = nil, nil, false
        if ExposedMembers then
            ExposedMembers.CivvisRivalsQDFetch = nil
            ExposedMembers.CivvisRivalsQDExchange = nil
        end
        local pid = Game and Game.GetLocalPlayer and Game.GetLocalPlayer() or -1
        if pid ~= -1 then clearOurDrafts(pid, keepOther) end
    end

    local function splitRivals(pid, rivals)
        local native, ours = {}, {}
        for _, other in ipairs(rivals or {}) do
            if isManaged(other, pid) then
                ours[#ours + 1] = other
            else
                native[#native + 1] = other
            end
        end
        return native, ours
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
        else
            drafts[pair] = nil
        end
        return true
    end

    local state = {
        isManaged = isManaged,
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
        local native, ours = splitRivals(pid, rivals)
        fetchJob = {
            pid = pid,
            turn = Game.GetCurrentGameTurn(),
            asking = sellingType ~= nil,
            ours = ours,
            token = sessionToken,
        }
        if ExposedMembers then ExposedMembers.CivvisRivalsQDFetch = nil end
        return startFetch(pid, native, items, sellingType, subtype, ...)
    end
    LuaEvents.QD_StartAIOfferFetch.Add(OnStartAIOfferFetch)

    EndAIOfferFetch = function(...)
        local job = fetchJob
        fetchJob = nil
        if hasPending then
            hasPending = false
            return endFetch(...)
        end
        if job and api() and Game.GetCurrentGameTurn() == job.turn and job.token == sessionToken then
            local pid, rows = job.pid, {}
            for _, other in ipairs(job.ours) do
                local deal, pair = prepareDraft(pid, other)
                if deal then
                    local ok, built, equalized = pcall(function()
                        if job.asking then
                            AddAIOfferedItemsToDeal(deal, other)
                        else
                            AddHumanOfferedItemsToDeal(deal, other)
                        end
                        return quoteDeal(other, pid, deal, job.asking and "purchase" or "sale")
                    end)
                    local offer, fp
                    if ok and built and validDeal(deal) then
                        offer = GetPlayerOfferInDeal(deal, pid, other, job.asking)
                        fp = termsKey(deal)
                    end
                    if offer and fp then
                        offer.Civvis = true
                        offer.Equalized = equalized
                        drafts[pair] = fp
                        quoted[pair] = {
                            key = fp,
                            turn = job.turn,
                            token = job.token,
                            mode = job.asking and "purchase" or "sale",
                        }
                        rows[#rows + 1] = { offer = offer, key = fp }
                    else
                        DealManager.ClearWorkingDeal(DealDirection.OUTGOING, pid, other)
                    end
                end
            end
            if ExposedMembers then
                ExposedMembers.CivvisRivalsQDFetch = {
                    pid = pid,
                    turn = job.turn,
                    token = job.token,
                    rows = rows,
                }
            end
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
        local native, ours = splitRivals(pid, rivals)
        exchangeJob = {
            pid = pid,
            turn = Game.GetCurrentGameTurn(),
            isPlayerOTG = isPlayerOTG == true,
            ours = ours,
            token = sessionToken,
        }
        if ExposedMembers then ExposedMembers.CivvisRivalsQDExchange = nil end
        return startExchange(pid, native, isPlayerOTG, ...)
    end
    LuaEvents.QD_StartAIGoldExchange.Add(OnStartAIGoldExchange)

    EndAIGoldExchange = function(...)
        local job = exchangeJob
        exchangeJob = nil
        if hasPending then
            hasPending = false
            return endExchange(...)
        end
        if job and api() and Game.GetCurrentGameTurn() == job.turn and job.token == sessionToken then
            local pid, rows = job.pid, {}
            for _, other in ipairs(job.ours) do
                local deal, pair = prepareDraft(pid, other)
                if deal then
                    local ok, built, equalized = pcall(quoteDeal, other, pid, deal, "exchange", {
                        isPlayerOTG = job.isPlayerOTG,
                    })
                    local offer, fp
                    if ok and built and validDeal(deal) then
                        offer = GetPlayerOfferInDeal(deal, pid, other, true)
                        fp = termsKey(deal)
                    end
                    if offer and fp and offer.OfferedItems and #offer.OfferedItems == 1 then
                        offer.Civvis = true
                        offer.Equalized = equalized
                        drafts[pair] = fp
                        quoted[pair] = {
                            key = fp,
                            turn = job.turn,
                            token = job.token,
                            mode = "exchange",
                        }
                        rows[#rows + 1] = { offer = offer, key = fp }
                    else
                        DealManager.ClearWorkingDeal(DealDirection.OUTGOING, pid, other)
                    end
                end
            end
            if ExposedMembers then
                ExposedMembers.CivvisRivalsQDExchange = {
                    pid = pid,
                    turn = job.turn,
                    token = job.token,
                    rows = rows,
                }
            end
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
        local built, equalized = quoteDeal(other, pid, deal, "mtg", {
            delta = delta,
            isPlayerMTG = isPlayerMTG == true,
            isGoldExchange = isGoldExchange == true,
        })
        if built and validDeal(deal) then
            local offer = GetPlayerOfferInDeal(deal, pid, other, (isPlayerMTG == true) or (isGoldExchange == true))
            local fp = termsKey(deal)
            if offer and fp then
                offer.Civvis = true
                offer.Equalized = equalized
                offer.CivvisKey = fp
                offer.CivvisTurn = turn
                offer.CivvisToken = sessionToken
                drafts[pair] = fp
                quoted[pair] = { key = fp, turn = turn, token = sessionToken, mode = q.mode }
                LuaEvents.QD_EndMultiTurnGoldUpdate({ offer }, controlInstance)
                return
            end
        end
        LuaEvents.QD_EndMultiTurnGoldUpdate({}, controlInstance)
    end
    LuaEvents.QD_StartMultiTurnGoldUpdate.Add(OnStartMultiTurnGoldUpdate)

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
        openingFor = nil
        invalidateSession(keep)
        return popupClose(...)
    end
    LuaEvents.QDDealPopup_CloseRequest.Add(OnPopupCloseRequested)

    LuaEvents.QD_OnSurpriseSession.Remove(surpriseSession)
    OnSurpriseSession = function(...)
        openingFor = nil
        invalidateSession(nil)
        return surpriseSession(...)
    end
    LuaEvents.QD_OnSurpriseSession.Add(OnSurpriseSession)

    local function onTurnInvalidated()
        openingFor = nil
        invalidateSession(nil)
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
    local book = ExposedMembers and (isExchange and ExposedMembers.CivvisRivalsQDExchange or ExposedMembers.CivvisRivalsQDFetch)
    if api() and not ContextPtr:IsHidden() and book and book.pid == pid and book.turn == turn then
        local both = {}
        for _, offer in ipairs(offers or {}) do both[#both + 1] = offer end
        for _, row in ipairs(book.rows or {}) do
            reviewable[row.offer.PlayerId] = { key = row.key, turn = turn, token = book.token }
            both[#both + 1] = row.offer
        end
        offers = both
    end
    return endHandler(offers, ...)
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
