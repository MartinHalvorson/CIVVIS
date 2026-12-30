-- The game's own trade screen takes this file in at its end: DiplomacyDealView.lua loads every file whose name begins like
-- this one's. DealLoader.lua brings it to a screen that does not, and then it may come twice. A CIVVIS rival then answers a person's deal at its own price (Deals.lua). The rest of the screen, and the deals
-- with everybody else, stay as they are.
local shipped, inspect, equalize, stopAsking = OnDiplomacyIncomingDeal, ProposeWorkingDeal, RequestEqualizeWorkingDeal, OnConfirmSetDealItemUnacceptable
if shipped and inspect and equalize and SetLeaderDialog and ExposedMembers and Events.DiplomacyIncomingDeal and not CivvisRivalsDealScreen then
    CivvisRivalsDealScreen = true
    local press, presses = nil, 0
    -- The person has changed the deal, and the screen asks whether the rival takes it.
    function ProposeWorkingDeal(...)
        press = nil
        return inspect(...)
    end
    -- Marking an item "Stop Asking" sends INSPECT directly, not through ProposeWorkingDeal.
    if stopAsking then
        function OnConfirmSetDealItemUnacceptable(...)
            press = nil
            return stopAsking(...)
        end
    end
    -- The person asks what it would take.
    function RequestEqualizeWorkingDeal(...)
        presses = presses + 1
        press = presses
        return equalize(...)
    end
    function OnDiplomacyIncomingDeal(from, to, action)
        local ask, words = ExposedMembers.CivvisRivalsDeal, nil
        if ask and not ms_bIsDemand then
            -- Quick Deals talks to the rivals behind this screen. Then nobody has asked here what it would take.
            local open, quick = not (ContextPtr and ContextPtr:IsHidden()), ExposedMembers.CivvisRivalsQDState
            if open and action == DealProposalAction.REJECTED and quick and quick.hasAgreed(to, from) then
                action = DealProposalAction.ADJUSTED
            end
            local ok, answer, text = pcall(ask, from, to, action, open and press or nil)
            if not ok then
                print("CIVVIS AI fix could not weigh a deal", from, tostring(answer))
            elseif answer == false then
                return
            elseif answer then
                action, words = answer, text
            end
        end
        shipped(from, to, action)
        if words then SetLeaderDialog(words, "") end
    end
    Events.DiplomacyIncomingDeal.Remove(shipped)
    Events.DiplomacyIncomingDeal.Add(OnDiplomacyIncomingDeal)
end
