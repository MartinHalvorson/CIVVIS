    -- China t158 (042750Z) asked for 20 Coal. The initial refusal
    -- carried a price of 3 Gold now and 5 a turn, under its 620 cap.
    local function coalSession(items)
        resetResource();
        local opts = { incoming = items or quote(20, 3, 41),
            possibleResources = { { ForType = 41, MaxAmount = 20, IsValid = true } } };
        if not items then
            opts.incoming[3] = { kind = DealItemTypes.GOLD, from = 7, amount = 5, duration = 30 };
        end
        local state, player = fixture(opts);
        check("the Science seat asks for Coal", applyOrder(player, 7,
            { kind = "buy", subject = "3", verb = "RESOURCE_COAL=20", x = 620 }, TURN), true);
        open();
        return state, opts;
    end
    resourceRows.RESOURCE_COAL = { ResourceType = "RESOURCE_COAL", Index = 41,
        ResourceClassType = "RESOURCECLASS_STRATEGIC" };
    GameInfo.Resource_Consumption.RESOURCE_COAL = { Accumulate = true };
    CivvisControlConfig.VictoryLane = "science";
    local powered = coalSession();
    answer(DealProposalAction.REJECTED);
    check("a priced Coal refusal only waits", #powered.sends, 1);
    check("the hold keeps the Coal request", trade.pending[3] and trade.pending[3].quote_awaited, true);
    check("the Coal price includes the stream", eventField(lastEvent("deal_quote_wait"), "pay"), "128");
    answer(DealProposalAction.ADJUSTED);
    check("the matching adjusted price buys Coal once", powered.sends[2] and powered.sends[2][1], "accepted");
    check("Coal settles the original session", #sessions.closed, 1);
    answer(DealProposalAction.ADJUSTED);
    check("an echo cannot buy another block", #powered.sends, 2);

    for _, terms in ipairs({ quote(20, nil, 41), quote(20, 621, 41), quote(19, 20, 41), quote(20, 20, 43) }) do
        local refused = coalSession(terms);
        answer(DealProposalAction.REJECTED);
        check("no wait for missing, dear, short or swapped Coal", trade.pending[3], nil);
        check("no proposal follows that refusal", #refused.sends, 1);
    end
    local changed, opts = coalSession();
    answer(DealProposalAction.REJECTED);
    opts.incoming = quote(20, 640, 41);
    answer(DealProposalAction.ADJUSTED);
    check("the second Coal price must still fit", #changed.sends, 1);
    check("a dear counter ends the wait", trade.pending[3], nil);
    local failed = coalSession();
    answer(DealProposalAction.REJECTED);
    answer(DealProposalAction.EQUALIZE_FAILED);
    check("a failed Coal equalization sends nothing", #failed.sends, 1);
    check("a failed Coal equalization closes", trade.sessions[3], nil);
    coalSession();
    answer(DealProposalAction.REJECTED);
    onClosed(901);
    check("closing the session releases the Coal hold", trade.pending[3], nil);
    CivvisControlConfig.VictoryLane = "culture";
    coalSession();
    answer(DealProposalAction.REJECTED);
    check("a different lane retains its Coal protocol", trade.pending[3], nil);
    resourceRows.RESOURCE_COAL, GameInfo.Resource_Consumption.RESOURCE_COAL = nil, nil;
    CivvisControlConfig.VictoryLane = nil;

