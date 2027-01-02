-- Offline regression for the deal SESSION lane: a sale, a passage purchase
-- and a peace offer are asked inside a `MAKE_DEAL` diplomacy session, the way
-- the shipped screens do, because a session-less working deal is never
-- evaluated — 636 EQUALIZE asks and 253 peace proposals went out over 42 live
-- runs and not one answer ever came back. This test loads the shipped agent
-- and drives the real order arms, the real statement handler and the real
-- closer against a fixture that plays the engine's part: the session opens,
-- our opening statement puts the question, the rival's statement carries the
-- verdict, the answer is accepted or walked away from, and the session is
-- closed by us. It also pins the stand-down: three unanswered sessions and
-- the lane stops opening screens for the run.
--
-- Run: lua5.1 tools/civ6_control/mod/deal_session_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function(_, key)
	if key == "CivvisApplyOrder" or key == "CivvisOnIncomingDeal" or key == "CivvisTrade"
			or key == "CivvisOnDiplomacyStatement" or key == "CivvisOnDealSessionClosed" then
		return rawget(_G, key);
	end
	return stub()
end })

CivvisControlConfig = { TradeRetryTurns = 3, TradeResponseTurns = 2, PeaceRetryTurns = 5,
	DealSessions = true, DealSessionHoldSeconds = 4, DealSessionStandDown = 3 }

local events = {}
local realPrint = print
print = function(line)
	if type(line) == "string" and (line:find('"kind":"deal_', 1, true)
			or line:find('"kind":"peace_', 1, true)
			or line:find('"kind":"orphan_', 1, true)
			or line:find('"kind":"counter_', 1, true)) then
		events[#events + 1] = line
	end
end

-- The one channel the contexts share: record what the agent tells the closer.
local holds = {}
LuaEvents = setmetatable({
	CivvisDealSession = function(subject, open, seconds)
		holds[#holds + 1] = { subject = subject, open = open, seconds = seconds }
	end,
}, { __index = function() return stub() end })

DealDirection = { OUTGOING = "outgoing", INCOMING = "incoming" }
DealItemTypes = { RESOURCES = "resources", FAVOR = "favor", GOLD = "gold", AGREEMENTS = "agreements", GREATWORK = "greatwork" }
DealAgreementTypes = { MAKE_PEACE = "make_peace", OPEN_BORDERS = "open_borders" }
DealProposalAction = {
	PENDING = "pending", PROPOSED = "proposed", ACCEPTED = "accepted", REJECTED = "rejected",
	ADJUSTED = "adjusted", EQUALIZE = "equalize", EQUALIZE_FAILED = "equalize_failed", INSPECT = "inspect",
}
local resourceRows = { RESOURCE_DYES = { ResourceType = "RESOURCE_DYES", Index = 12 } }
GameInfo = {
	Resources = setmetatable({}, { __index = function(_, key)
		if type(key) == "number" then
			for _, row in pairs(resourceRows) do if row.Index == key then return row end end
			return nil
		end
		return resourceRows[key]
	end }),
	Resource_Consumption = {},
	GreatWorks = {},
}
local TURN = 50
Game = {
	GetLocalPlayer = function() return 7 end,
	GetCurrentGameTurn = function() return TURN end,
}

local sessions = { requested = {}, closed = {}, nextId = 900 }
DiplomacyResponseTypes = { INITIAL = 0, ACKNOWLEDGE = 1 }
DiplomacyManager = {
	GetKeyName = function(key) return key end,
	FindOpenSessionID = function() return nil end,
	HasQueuedSession = function() return true end,
	RequestSession = function(pid, subject, kind)
		sessions.requested[#sessions.requested + 1] = { pid = pid, subject = subject, kind = kind }
	end,
	CloseSession = function(id) sessions.closed[#sessions.closed + 1] = id end,
}

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))

local applyOrder = rawget(_G, "CivvisApplyOrder")
local onStatement = rawget(_G, "CivvisOnDiplomacyStatement")
local onClosed = rawget(_G, "CivvisOnDealSessionClosed")
local trade = rawget(_G, "CivvisTrade")
assert(type(applyOrder) == "function" and type(onStatement) == "function"
	and type(onClosed) == "function" and type(trade) == "table",
	"CivvisControlAgent.lua did not export the session lane")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		realPrint(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		realPrint(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function lastEvent(kind)
	for i = #events, 1, -1 do
		if events[i]:find('"kind":"' .. kind .. '"', 1, true) then return events[i] end
	end
	return nil
end
local function lastAnswer()
	for i = #events, 1, -1 do
		if events[i]:find('"kind":"deal_session"', 1, true)
				and events[i]:find('"phase":"answered"', 1, true) then return events[i] end
	end
end
local function eventField(line, key)
	if line == nil then return nil end
	local quoted = line:match('"' .. key .. '":"([^"]*)"')
	if quoted ~= nil then return quoted end
	return line:match('"' .. key .. '":([^,}]*)')
end

-- The engine's part: one rival's deal manager, with `opts.incoming` as the
-- rival's answer.
local function fixture(opts)
	opts = opts or {}
	local state = { sends = {}, items = {}, atWar = opts.atWar or false,
		dealsEqual = opts.dealsEqual ~= false, pending = opts.pending == true, gold = opts.gold or 400 }
	local nextId = 100
	local function newItem(kind)
		local item = { kind = kind, id = nextId }
		nextId = nextId + 1
		function item:SetValueType(v) self.valueType = v end
		function item:SetSubType(v) self.subType = v end
		function item:GetSubType() return self.subType end
		function item:SetDuration(v) self.duration = v end
		function item:SetAmount(v)
			self.amount = (kind == DealItemTypes.GOLD and opts.goldReadbackMismatch) and v + 1 or v
		end
		function item:SetLocked(v) self.locked = v end
		function item:GetAmount() return self.amount end
		function item:GetMaxAmount()
			if kind == DealItemTypes.GOLD then
				assert(self.duration == 0, "one-time Gold maximum requires duration first")
				if opts.goldMaxMissing then return nil end
				return opts.goldMax or 999
			end
			return 999
		end
		function item:IsValid() return not (kind == DealItemTypes.GOLD and opts.goldInvalid) end
		function item:GetID() return self.id end
		return item
	end
	local outgoing = {}
	function outgoing:AddItemOfType(kind, owner)
		if kind == DealItemTypes.GOLD and opts.noGoldItem then return nil end
		local item = newItem(kind); item.owner = owner
		state.items[#state.items + 1] = item
		return item
	end
	function outgoing:Validate() state.validated = (state.validated or 0) + 1 end
	function outgoing:IsValid() return opts.dealInvalid ~= true end
	function outgoing:RemoveItemByID() end
	local incoming = {}
	function incoming:Items()
		local list = opts.incoming or {}
		local i = 0
		return function()
			i = i + 1
			local spec = list[i]
			if spec == nil then return nil end
			return {
				GetType = function() return spec.kind end,
				GetFromPlayerID = function() return spec.from end,
				GetDuration = function() return spec.duration or 0 end,
				GetAmount = function() return spec.amount or 0 end,
				GetValueType = function() return spec.valueType end,
				GetSubType = function() return spec.subType end,
			}
		end
	end
	DealManager = {
		HasPendingDeal = function() return state.pending end,
		ClearWorkingDeal = function(direction) state.cleared = direction end,
		GetWorkingDeal = function(direction)
			if direction == DealDirection.INCOMING then return incoming end
			return outgoing
		end,
		GetPossibleDealItems = function(pid, subject, kind)
			if kind == DealItemTypes.RESOURCES then
				return opts.possibleResources or { { ForType = 12, MaxAmount = 3, IsValid = true } }
			end
			return {}
		end,
		CopyIncomingToOutgoingWorkingDeal = function() state.copied = true end,
		AreWorkingDealsEqual = function() return state.dealsEqual end,
		SendWorkingDeal = function(action, pid, subject)
			state.sends[#state.sends + 1] = { action, pid, subject, holds = #holds }
			if opts.onSend ~= nil then opts.onSend(action) end
		end,
	}
	local player = {
		GetDiplomacy = function()
			return {
				HasMet = function() return true end,
				IsAtWarWith = function() return state.atWar end,
				HasOpenBordersFrom = function() return false end,
			}
		end,
		GetTreasury = function() return { GetGoldBalance = function()
			if opts.goldMissing then return nil end
			return state.gold
		end } end,
	}
	Players = setmetatable({ [7] = player }, {
		__index = function() return { IsMajor = function() return true end } end,
	})
	return state, player
end

-- A Great Work ask refused at a price waits for the quote behind the refusal
-- and accepts it once, sending nothing in between (`deal_paid_once_test.lua`
-- has the live games). This drives the real session lifecycle.
;(function()
    local function resetWork()
        trade.pending, trade.asked, trade.sessions = {}, {}, {};
        trade.unanswered, trade.disabled, trade.turnHold = 0, false, nil;
        sessions.requested, sessions.closed = {}, {};
        events, holds = {}, {};
    end
    local function quote(work, gold, gpt, extra)
        local items = {
            { kind = DealItemTypes.GREATWORK, from = 3, valueType = work or 13 },
            { kind = DealItemTypes.GOLD, from = 7, amount = gold or 50 },
            { kind = DealItemTypes.GOLD, from = 7, amount = gpt or 5, duration = 30 },
        };
        if extra then items[#items + 1] = extra; end
        return items;
    end
    local function answer(action)
        onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 901,
            DealAction = action });
    end
    local function workSession(opts)
        resetWork();
        opts = opts or {};
        opts.incoming = opts.incoming or quote();
        local state = fixture(opts);
        trade.pending[3] = { direction = "buy", want = "GREATWORK:13",
            ceiling = opts.ceiling or 184, gold_cap = opts.goldCap, gpt_cap = opts.gptCap, turn = TURN };
        trade.ask(7, 3, "EQUALIZE", "buy", TURN);
        onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 901 });
        return state;
    end

    local fair = workSession();
    answer(DealProposalAction.REJECTED);
    check("an affordable work price is waited on, not proposed back", #fair.sends, 1);
    check("the wait is on the ledger with its price", eventField(lastEvent("deal_quote_wait"), "want"), "GREATWORK:13");
    check("no decline is filed", lastEvent("deal_declined"), nil);
    check("the wait preserves the pending purchase", trade.pending[3] ~= nil, true);
    check("the wait keeps the MAKE_DEAL session open", #sessions.closed, 0);
    check("the wait renews the answer hold", holds[#holds] and holds[#holds].seconds, 30);
    answer(DealProposalAction.ADJUSTED);
    check("the quote is accepted", fair.sends[2] and fair.sends[2][1], "accepted");
    check("acceptance settles the pending request", trade.pending[3], nil);
    check("acceptance closes the session once", #sessions.closed, 1);
    answer(DealProposalAction.ADJUSTED);
    check("a late echo of the quote sends nothing", #fair.sends, 2);

    workSession();
    TURN = TURN + 1;
    answer(DealProposalAction.REJECTED);
    check("a late quote refreshes the wait", trade.pending[3].turn, TURN);
    answer(DealProposalAction.ADJUSTED);
    check("a late quote answers the original ask", eventField(lastEvent("deal_closed"), "asked_turn"), tostring(TURN - 1));
    TURN = TURN - 1;

    local financed = workSession({ ceiling = 500, goldCap = 227, gptCap = 20,
        incoming = quote(13, 105, 12) });
    answer(DealProposalAction.REJECTED);
    answer(DealProposalAction.ADJUSTED);
    check("an affordable financed quote is accepted", financed.sends[2] and financed.sends[2][1], "accepted");

    for name, spec in pairs({
        cash = { cash = 228, gpt = 0, limit = 20 },
        income = { cash = 0, gpt = 11, limit = 10 },
        total = { cash = 200, gpt = 13, limit = 20 },
    }) do
        local excess = workSession({ ceiling = 500, goldCap = 227, gptCap = spec.limit,
            incoming = quote(13, spec.cash, spec.gpt) });
        answer(DealProposalAction.REJECTED);
        check(name .. " limit declines at once", trade.pending[3], nil);
        check(name .. " limit sends nothing", #excess.sends, 1);
    end
    -- Native 082733Z t99: proposing a changed 8 Gold + 9 GPT package
    -- returned the original 58 Gold + 7 GPT quote, then repeatedly stalled.
    -- Until that native protocol is understood, do not mutate the quote.
    local constrained = workSession({ ceiling = 500, goldCap = 22, gptCap = 20,
        incoming = quote(13, 58, 7) });
    answer(DealProposalAction.REJECTED);
    check("a component-constrained work quote sends no changed proposal", #constrained.sends, 1);
    check("a component-constrained work quote is never copied for mutation", constrained.copied, nil);
    check("the constrained work ask releases its pending request", trade.pending[3], nil);
    check("the constrained work session closes once", #sessions.closed, 1);
    answer(DealProposalAction.ADJUSTED);
    check("a late counterquote cannot revive the declined work ask", #constrained.sends, 1);
    check("a declined constrained quote cannot record a purchase", lastEvent("deal_closed"), nil);

    local laterIncome = quote();
    local adjustedIncome = workSession({ ceiling = 500, goldCap = 227, gptCap = 10, incoming = laterIncome });
    answer(DealProposalAction.REJECTED);
    laterIncome[3].amount = 11;
    answer(DealProposalAction.ADJUSTED);
    check("a quote cannot exceed the GPT cap", #adjustedIncome.sends, 1);

    local refused = workSession();
    answer(DealProposalAction.REJECTED);
    answer(DealProposalAction.REJECTED);
    check("a second rejection sends nothing", #refused.sends, 1);
    check("a second rejection clears the request", trade.pending[3], nil);
    check("a second rejection closes the session", #sessions.closed, 1);

    for name, incoming in pairs({
        over_budget = quote(13, 60, 5),
        substituted_work = quote(14, 50, 0),
        collateral = quote(13, 50, 0, { kind = DealItemTypes.FAVOR, from = 7, amount = 20 }),
        foreign_item = quote(13, 50, 0, { kind = DealItemTypes.RESOURCES, from = 3, amount = 1, valueType = 12 }),
        no_price = quote(13, 0, 0),
    }) do
        local guarded = workSession({ incoming = incoming });
        answer(DealProposalAction.REJECTED);
        check(name .. " is not waited on", lastEvent("deal_quote_wait"), nil);
        check(name .. " sends nothing", #guarded.sends, 1);
        check(name .. " closes the session", #sessions.closed, 1);
    end
    local changedQuote = quote();
    local changedPrice = workSession({ incoming = changedQuote });
    answer(DealProposalAction.REJECTED);
    changedQuote[2].amount, changedQuote[3].amount = 185, 0;
    answer(DealProposalAction.ADJUSTED);
    check("a dearer quote still respects the original ceiling", #changedPrice.sends, 1);
    check("an over-budget adjustment clears the request", trade.pending[3], nil);

    local changedItem = quote();
    local substituted = workSession({ incoming = changedItem });
    answer(DealProposalAction.REJECTED);
    changedItem[1].valueType = 14;
    answer(DealProposalAction.ADJUSTED);
    check("a quote cannot substitute the purchased work", #substituted.sends, 1);

    -- An Open Borders price is waited on the same way. The two full Pericles
    -- games of 2026-11-15 asked 34 and 31 times; 24 and 25 answers were the
    -- passage alone, priced inside the ceiling and sent REJECTED, and were
    -- walked away from; 1 and 3 closed.
    local function passageSession(opts)
        opts = opts or {};
        opts.incoming = opts.incoming or {
            { kind = DealItemTypes.AGREEMENTS, from = 3, subType = DealAgreementTypes.OPEN_BORDERS },
            { kind = DealItemTypes.GOLD, from = 7, amount = opts.price or 14 },
        };
        local state = workSession(opts);
        trade.pending[3].want = "OPEN_BORDERS";
        trade.pending[3].ceiling = opts.ceiling or 28;
        return state;
    end
    local passage = passageSession();
    answer(DealProposalAction.REJECTED);
    check("an affordable Open Borders price is waited on", eventField(lastEvent("deal_quote_wait"), "want"), "OPEN_BORDERS");
    check("the passage is not proposed back", #passage.sends, 1);
    check("the passage wait keeps its pending purchase", trade.pending[3] ~= nil, true);
    check("the passage wait keeps the MAKE_DEAL session open", #sessions.closed, 0);
    check("the passage wait renews the answer hold", holds[#holds] and holds[#holds].seconds, 30);
    answer(DealProposalAction.ADJUSTED);
    check("the passage quote is accepted", passage.sends[2] and passage.sends[2][1], "accepted");
    check("the accepted passage settles the pending request", trade.pending[3], nil);
    check("the accepted passage closes the session once", #sessions.closed, 1);
    check("the closed passage is on the ledger", eventField(lastEvent("deal_closed"), "want"), "OPEN_BORDERS");

    local dear = passageSession({ price = 103 });
    answer(DealProposalAction.REJECTED);
    check("a passage priced above the ceiling is not waited on", lastEvent("deal_quote_wait"), nil);
    check("…and settles as declined", trade.pending[3], nil);
    check("...and sends nothing", #dear.sends, 1);
    local free = passageSession({ incoming = {
        { kind = DealItemTypes.AGREEMENTS, from = 3, subType = DealAgreementTypes.OPEN_BORDERS },
    } });
    answer(DealProposalAction.REJECTED);
    check("a refusal that names no price is not waited on", lastEvent("deal_quote_wait"), nil);
    local padded = passageSession({ incoming = {
        { kind = DealItemTypes.AGREEMENTS, from = 3, subType = DealAgreementTypes.OPEN_BORDERS },
        { kind = DealItemTypes.GOLD, from = 7, amount = 14 },
        { kind = DealItemTypes.RESOURCES, from = 7, valueType = 43, amount = 1 },
    } });
    answer(DealProposalAction.REJECTED);
    check("a passage price that also takes a resource of ours is not waited on", lastEvent("deal_quote_wait"), nil);
    local twoWay = passageSession({ incoming = {
        { kind = DealItemTypes.AGREEMENTS, from = 3, subType = DealAgreementTypes.OPEN_BORDERS },
        { kind = DealItemTypes.RESOURCES, from = 3, valueType = 43, amount = 1 },
        { kind = DealItemTypes.GOLD, from = 7, amount = 14 },
    } });
    answer(DealProposalAction.REJECTED);
    check("a passage price with another item on their side is not waited on", lastEvent("deal_quote_wait"), nil);
    -- A resource ask keeps its own protocol (see the next block): the answer
    -- handler never sends a second request for one.
    local resource = workSession({ incoming = {
        { kind = DealItemTypes.RESOURCES, from = 3, valueType = 43, amount = 1 },
        { kind = DealItemTypes.GOLD, from = 7, amount = 50 },
    } });
    trade.pending[3].want = "RESOURCES:43";
    answer(DealProposalAction.REJECTED);
    check("other purchase protocols retain their existing behavior", #resource.sends, 1);

    local unequal = workSession({ dealsEqual = false });
    answer(DealProposalAction.REJECTED);
    answer(DealProposalAction.ADJUSTED);
    check("an unequal copy of the quote is not accepted", #unequal.sends, 1);
    check("an unequal copy settles the request", trade.pending[3], nil);

    workSession();
    answer(DealProposalAction.REJECTED);
    onClosed(901);
    check("a timed-out wait releases the pending request", trade.pending[3], nil);
    check("a timed-out wait releases the session", trade.sessions[3], nil);
    resetWork();
end)()


-- Native 135842Z t146: re-entering EQUALIZE with a paid PROPOSED led to
-- a late EQUALIZE_FAILED and a core-idle stall. Build one funded offer BEFORE
-- opening the session, wait for the verdict, and own any following counter.
;(function()
    local function resetResource()
        trade.pending, trade.asked, trade.sessions = {}, {}, {};
        trade.unanswered, trade.disabled, trade.turnHold = 0, false, nil;
        sessions.requested, sessions.closed = {}, {};
        events, holds = {}, {};
    end
    local function quote(amount, payment, resource)
        local items = { { kind = DealItemTypes.RESOURCES, from = 3,
            valueType = resource or 43, amount = amount or 2 } };
        if payment then items[#items + 1] = { kind = DealItemTypes.GOLD, from = 7, amount = payment }; end
        return items;
    end
    local function answer(action)
        onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 901, DealAction = action });
    end
    local function open()
        onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 901 });
    end
    local function resourceSession(opts)
        resetResource(); opts = opts or {};
        opts.incoming = opts.incoming or quote();
        local state = fixture(opts);
        trade.pending[3] = { direction = "buy", want = "RESOURCES:43", want_amount = 2,
            strategic = true, verb = "RESOURCE_IRON=2", ceiling = 45, turn = TURN };
        trade.ask(7, 3, "EQUALIZE", "buy", TURN);
        open();
        return state;
    end
    local bare = resourceSession();
    answer(DealProposalAction.REJECTED);
    check("legacy resource refusal never re-enters the core with PROPOSED", #bare.sends, 1);
    check("legacy refusal settles its pending want", trade.pending[3], nil);
    check("legacy refusal closes once", #sessions.closed, 1);
    answer(DealProposalAction.EQUALIZE_FAILED);
    check("late failed equalization cannot revive a resource quote", #bare.sends, 1);
    check("late failed equalization cannot close twice", #sessions.closed, 1);
    for _, verdict in ipairs({ DealProposalAction.ACCEPTED, DealProposalAction.ADJUSTED }) do
        local legacy = resourceSession({ incoming = quote(2, 40) });
        answer(verdict);
        check("legacy confirmed resource quote still closes " .. verdict,
            legacy.sends[2] and legacy.sends[2][1], "accepted");
    end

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
    local short, shortOpts = coalSession();
    answer(DealProposalAction.REJECTED);
    shortOpts.incoming = quote(19, 80, 41);
    answer(DealProposalAction.ADJUSTED);
    check("a smaller block does not buy", #short.sends, 1);
    local broken, brokenOpts = coalSession();
    answer(DealProposalAction.REJECTED);
    brokenOpts.incoming = quote(20, 80, 41);
    brokenOpts.incoming[3] = setmetatable({}, { __index = function() error("unreadable item") end });
    answer(DealProposalAction.ADJUSTED);
    check("a partial read after the priced refusal cannot buy", #broken.sends, 1);
    local echo = coalSession();
    answer(DealProposalAction.REJECTED);
    answer(DealProposalAction.REJECTED);
    check("a second refusal ends the wait", trade.pending[3], nil);
    check("a second refusal gets no proposal", #echo.sends, 1);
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

    CivvisControlConfig.StrategicCashCeilingBid = true;
    CivvisControlConfig.VictoryLane = "domination";
    resourceRows.RESOURCE_IRON = { ResourceType = "RESOURCE_IRON", Index = 43,
        ResourceClassType = "RESOURCECLASS_STRATEGIC" };
    GameInfo.Resource_Consumption.RESOURCE_IRON = { Accumulate = true };
    local function cashSession(opts, deferOpen)
        resetResource(); opts = opts or {};
        opts.incoming = opts.incoming or quote(2, 34);
        if opts.gold == nil then opts.gold = 129 end
        opts.possibleResources = { { ForType = 43, MaxAmount = 10, IsValid = true } };
        local state, player = fixture(opts);
        state.ordered = applyOrder(player, 7,
            { kind = "buy", subject = "3", verb = "RESOURCE_IRON=2", x = 34 }, TURN);
        if not deferOpen then open(); end
        return state;
    end
    local paid = cashSession(nil, true);
    check("the real buy arm prepares the cash offer", paid.ordered, true);
    check("the offer waits for a session", #paid.sends, 0);
    check("the request opens MAKE_DEAL", sessions.requested[1] and sessions.requested[1].kind, "MAKE_DEAL");
    check("the pending offer protects ask-time cash", trade.pending[3] and trade.pending[3].cash_reserve, 95);
    check("the pending offer records its bid", trade.pending[3] and trade.pending[3].cash_offer_bid, 34);
    check("the initial resource is requested from the rival", paid.items[1] and paid.items[1].owner, 3);
    check("the initial resource quantity is exact", paid.items[1] and paid.items[1].amount, 2);
    check("payment exists before the opening statement", paid.items[2] and paid.items[2].amount, 34);
    check("payment belongs to us", paid.items[2] and paid.items[2].owner, 7);
    check("payment uses no future income", paid.items[2] and paid.items[2].duration, 0);
    open();
    check("the first and only question is PROPOSED", paid.sends[1] and paid.sends[1][1], "proposed");
    check("there is no initial EQUALIZE", #paid.sends, 1);
    check("the ledger identifies a funded initial offer", eventField(lastEvent("deal_offer"), "cash_bid"), "34");
    answer(DealProposalAction.ACCEPTED);
    check("a bid the rival accepts is finished: nothing is sent back", #paid.sends, 1);
    check("...and logged as bought", eventField(lastEvent("deal_closed"), "finished"), "true");
    check("acceptance settles the request", trade.pending[3], nil);
    check("acceptance closes once", #sessions.closed, 1);

    local adjusted = cashSession({ incoming = quote(2, 30) });
    answer(DealProposalAction.ADJUSTED);
    check("a cheaper valid host adjustment can close", adjusted.sends[2] and adjusted.sends[2][1], "accepted");
    local sync = cashSession({ onSend = function(action)
        if action == DealProposalAction.PROPOSED then answer(DealProposalAction.ACCEPTED); end
    end });
    check("a synchronous verdict sends nothing back", #sync.sends, 1);
    check("a synchronous verdict is logged as bought", eventField(lastEvent("deal_closed"), "finished"), "true");
    check("a synchronous verdict closes once", #sessions.closed, 1);
    check("a synchronous verdict leaves no pending offer", trade.pending[3], nil);
    local limited = cashSession({ goldMax = 20, incoming = quote(2, 20) });
    check("the native maximum clips the initial bid", limited.items[2] and limited.items[2].amount, 20);
    check("native clipping preserves the original reserve", trade.pending[3] and trade.pending[3].cash_reserve, 95);
    answer(DealProposalAction.ACCEPTED);
    check("the clipped valid bid is bought", eventField(lastEvent("deal_closed"), "pay"), "20");

    for name, opts in pairs({
        insufficient_cash = { gold = 33 }, missing_balance = { goldMissing = true },
        nonfinite_balance = { gold = math.huge }, nan_balance = { gold = 0/0 },
        unknown_maximum = { goldMaxMissing = true }, invalid_gold = { goldInvalid = true },
        nonfinite_maximum = { goldMax = 0/0 }, infinite_maximum = { goldMax = math.huge },
        no_native_cash = { goldMax = 0 }, invalid_deal = { dealInvalid = true },
        missing_gold_item = { noGoldItem = true }, wrong_readback = { goldReadbackMismatch = true },
    }) do
        local blocked = cashSession(opts, true);
        check(name .. " cannot prepare a cash offer", blocked.ordered, false);
        check(name .. " cannot open a session", #sessions.requested, 0);
        check(name .. " cannot send a deal", #blocked.sends, 0);
        check(name .. " leaves no pending ask", trade.pending[3], nil);
    end
    local preSpent = cashSession(nil, true); preSpent.gold = 120;
    open();
    check("spending before session acknowledgement prevents submission", #preSpent.sends, 0);
    check("a stale cash budget clears its pending ask", trade.pending[3], nil);
    check("a stale cash budget closes its session", #sessions.closed, 1);
    local thrown = cashSession({ onSend = function(action)
        if action == DealProposalAction.PROPOSED then error("fixture send failure"); end
    end });
    check("a throwing initial send is not retried", #thrown.sends, 1);
    check("a throwing initial send clears its pending ask", trade.pending[3], nil);
    check("a throwing initial send closes once", #sessions.closed, 1);

    for name, items in pairs({
        over_budget = quote(2, 35), short_quantity = quote(1, 34), wrong_resource = quote(2, 34, 42),
        future_income = { { kind = DealItemTypes.RESOURCES, from = 3, valueType = 43, amount = 2 },
            { kind = DealItemTypes.GOLD, from = 7, amount = 1, duration = 30 } },
        collateral = { { kind = DealItemTypes.RESOURCES, from = 3, valueType = 43, amount = 2 },
            { kind = DealItemTypes.FAVOR, from = 7, amount = 10 } },
    }) do
        local blocked = cashSession({ incoming = items });
        answer(DealProposalAction.ADJUSTED);
        check(name .. " cannot be accepted", #blocked.sends, 1);
        check(name .. " settles without buying", trade.pending[3], nil);
    end
    local unequal = cashSession({ dealsEqual = false });
    answer(DealProposalAction.ACCEPTED);
    check("unequal working deals cannot be accepted", #unequal.sends, 1);
    local delayed = cashSession(); delayed.gold = 120;
    answer(DealProposalAction.ADJUSTED);
    check("cash spent awaiting a verdict cannot consume the reserve", #delayed.sends, 1);
    check("cash spent awaiting a verdict settles without buying", trade.pending[3], nil);

    local refused = cashSession();
    answer(DealProposalAction.REJECTED);
    check("a refusal cannot submit another resource offer", #refused.sends, 1);
    check("a refusal settles the pending want", trade.pending[3], nil);
    check("a refusal keeps ownership for the following counter", #sessions.closed, 0);
    check("the following counter has a bounded hold", holds[#holds] and holds[#holds].seconds, 4);
    answer(DealProposalAction.REJECTED);
    answer(DealProposalAction.EQUALIZE_FAILED);
    check("duplicate refusal callbacks do not submit or close", #refused.sends + #sessions.closed, 1);
    answer(DealProposalAction.PROPOSED);
    check("a following counter is refused using the shipped action", refused.sends[2] and refused.sends[2][1], "rejected");
    check("a following counter closes once", #sessions.closed, 1);
    local syncCounter = cashSession({ onSend = function(action)
        if action == DealProposalAction.REJECTED then answer(DealProposalAction.PROPOSED); end
    end });
    answer(DealProposalAction.REJECTED);
    answer(DealProposalAction.PROPOSED);
    check("a synchronous counter callback cannot re-enter its refusal", #syncCounter.sends, 2);
    check("a synchronous counter callback closes once", #sessions.closed, 1);
    local timed = cashSession(); answer(DealProposalAction.REJECTED);
    onClosed(901);
    check("the bounded closer releases a missing counter", trade.sessions[3], nil);
    check("a refused offer is not an unanswered session", trade.unanswered, 0);
    check("a missing counter submits no further offer", #timed.sends, 1);

    CivvisControlConfig.StrategicCashCeilingBid = nil;
    local off = cashSession();
    check("default cash-off behavior keeps EQUALIZE", off.sends[1] and off.sends[1][1], "equalize");
    check("cash-off behavior adds no payment", #off.items, 1);
    CivvisControlConfig.StrategicCashCeilingBid = true;
    CivvisControlConfig.VictoryLane = "science";
    local offLane = cashSession();
    check("non-Domination behavior keeps EQUALIZE", offLane.sends[1] and offLane.sends[1][1], "equalize");
    check("non-Domination behavior adds no payment", #offLane.items, 1);
    CivvisControlConfig.VictoryLane = "domination";

    -- Native131031Z t143 / cont1+cont2 t140: preserve the barter regression.
    local barter = resourceSession({ incoming = {
        { kind = DealItemTypes.RESOURCES, from = 3, valueType = 40, amount = 6 },
        { kind = DealItemTypes.RESOURCES, from = 7, valueType = 19, amount = 1, duration = 30 },
        { kind = DealItemTypes.RESOURCES, from = 7, valueType = 41, amount = 1 },
    } });
    trade.pending[3].want, trade.pending[3].want_amount = "RESOURCES:40", 6;
    trade.pending[3].verb = "RESOURCE_ALUMINUM=6;RESOURCE_IVORY=1,RESOURCE_COAL=1";
    trade.pending[3].gave = { ["RESOURCES:19"] = 1, ["RESOURCES:41"] = 1 };
    trade.pending[3].ceiling = 21;
    answer(DealProposalAction.REJECTED);
    check("the captured Aluminum barter matches its authorized items", eventField(lastEvent("deal_response"), "matches"), "true");
    check("the captured Aluminum barter is within budget", eventField(lastEvent("deal_response"), "within_budget"), "true");
    check("a rejected barter sends no new proposal", #barter.sends, 1);
    check("a rejected barter settles its pending request", trade.pending[3], nil);
    check("a rejected barter closes its session once", #sessions.closed, 1);
    answer(DealProposalAction.EQUALIZE_FAILED);
    check("late failed equalization cannot revive barter", #barter.sends, 1);
    CivvisControlConfig.StrategicCashCeilingBid = nil;
    CivvisControlConfig.VictoryLane = nil;
    resourceRows.RESOURCE_IRON = nil;
    GameInfo.Resource_Consumption.RESOURCE_IRON = nil;
    resetResource();
end)()

-- ── A sale: session first, question on our statement, close on theirs ──
local sale, player = fixture({ incoming = {
	{ kind = "gold", from = 3, duration = 0, amount = 90 },
	{ kind = "resources", from = 7, duration = 30, amount = 1, valueType = 12 },
} })
local ok, why = applyOrder(player, 7, { kind = "sell", subject = "3", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
check("the sale is asked", ok, true)
check("the sale says asked", why, "sell_asked")
check("no working deal is sent before the session", #sale.sends, 0)
check("a MAKE_DEAL session is requested", sessions.requested[1] and sessions.requested[1].kind, "MAKE_DEAL")
check("the session names the rival", sessions.requested[1] and sessions.requested[1].subject, 3)
check("the closer is told to hold", holds[1] and holds[1].open, true)
check("the hold carries the configured seconds", holds[1] and holds[1].seconds, 4)
check("the session is registered", trade.sessions[3] ~= nil, true)
check("the opening is in the ledger", eventField(lastEvent("deal_session"), "phase"), "opening")

-- Unrelated diplomacy must not claim the pending outgoing deal's session.
onStatement(3, 7, { StatementType = "GREETING", SessionID = 899 })
check("a greeting does not send the pending offer", #sale.sends, 0)
check("a greeting does not bind its session", trade.sessions[3] and trade.sessions[3].sessionID, nil)
onStatement(7, 3, { StatementType = "MAKE_DEAL" })
check("an opening without a session id does not send", #sale.sends, 0)

-- Our own opening statement: the session is live, the question goes out.
onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 901 })
check("the question is EQUALIZE", sale.sends[1] and sale.sends[1][1], "equalize")
check("the question names both players", sale.sends[1] and (sale.sends[1][2] .. ":" .. sale.sends[1][3]), "7:3")
check("the session id is kept", trade.sessions[3] and trade.sessions[3].sessionID, 901)
check("the ask is in the ledger", eventField(lastEvent("deal_session"), "phase"), "asked")
-- The rival answers from the game core, behind the turn's queued commands
-- (DiplomacyActionView.lua:2582): live answers took up to 14.7 s, and a
-- session the 4-second opening hold closed first froze the game four times.
check("the ask re-arms the closer's hold", holds[#holds] and holds[#holds].open, true)
check("the answer window outlasts the opening hold", holds[#holds] and holds[#holds].seconds, 30)
check("the hold is re-armed before the question goes out", sale.sends[1] and sale.sends[1].holds, #holds)
check("the ask records its answer window", eventField(lastEvent("deal_session"), "hold"), "30")

trade.unanswered = 2
-- Firaxis distinguishes the opening acknowledgement from deal evaluation
-- (DiplomacyActionView.lua:2547-2559). Neither it nor another session's
-- response may accept the fixture's already-populated incoming deal.
onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 901,
	StatementSubType = "NONE", ResponseType = DiplomacyResponseTypes.ACKNOWLEDGE,
	DealAction = DealProposalAction.ADJUSTED })
onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 901 })
onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 999,
	DealAction = DealProposalAction.ADJUSTED })
onStatement(3, 7, { StatementType = "GREETING", SessionID = 901,
	DealAction = DealProposalAction.ADJUSTED })
check("nonanswers do not accept an incoming deal", #sale.sends, 1)
check("nonanswers keep the deal session open", trade.sessions[3] ~= nil, true)
check("nonanswers do not close native sessions", #sessions.closed, 0)
check("nonanswers do not reset the stand-down count", trade.unanswered, 2)

-- The rival's statement carries its verdict: a fair answer is accepted and
-- the session is closed by us.
onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 901, DealAction = DealProposalAction.ADJUSTED })
check("a fair answer is accepted", sale.sends[2] and sale.sends[2][1], "accepted")
check("the close is in the ledger", eventField(lastEvent("deal_closed"), "gold"), "90")
check("the session names the sale", eventField(lastAnswer(), "session_kind"), "sell")
check("the session carries the original item", eventField(lastAnswer(), "asked_verb"), "RESOURCE_DYES=1")
check("the session names its opening turn", eventField(lastAnswer(), "asked_turn"), tostring(TURN))
check("the session is closed by us", sessions.closed[1], 901)
check("the session is forgotten", trade.sessions[3], nil)
check("the closer is released", holds[#holds] and holds[#holds].open, false)
check("the answer resets the unanswered count", trade.unanswered, 0)

-- ── A lowball is walked away from, and the session still closes ──
TURN = 60
local low, lowPlayer = fixture({ incoming = {
	{ kind = "gold", from = 3, duration = 0, amount = 20 },
	{ kind = "resources", from = 7, duration = 30, amount = 1, valueType = 12 },
} })
applyOrder(lowPlayer, 7, { kind = "sell", subject = "3", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 902 })
onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 902, DealAction = DealProposalAction.ADJUSTED })
check("a lowball is not accepted", #low.sends, 1)
check("a lowball is in the ledger", eventField(lastEvent("deal_declined"), "worth"), "20")
check("a declined session is closed too", sessions.closed[2], 902)

-- ── An answer delivered from inside the send still releases the closer ──
-- The answer window is armed before the send, so the close an inline answer
-- triggers is the last thing the closer hears; armed after, it would hold a
-- closed session's screen for the whole window.
TURN = 65
local inline, inlinePlayer
inline, inlinePlayer = fixture({
	incoming = {
		{ kind = "gold", from = 3, duration = 0, amount = 20 },
		{ kind = "resources", from = 7, duration = 30, amount = 1, valueType = 12 },
	},
	onSend = function(action)
		if action == "equalize" then
			onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 907,
				DealAction = DealProposalAction.ADJUSTED })
		end
	end,
})
applyOrder(inlinePlayer, 7, { kind = "sell", subject = "3", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 907 })
check("an inline answer is read as the answer", eventField(lastEvent("deal_declined"), "worth"), "20")
check("an inline answer closes the session", trade.sessions[3], nil)
check("the closer ends released after an inline answer", holds[#holds] and holds[#holds].open, false)

-- ── Peace rides the same lane: PROPOSED on our statement, then waits for the
-- host frame that proves ACCEPTED actually ended the war. ──
TURN = 70
local peace, peacePlayer = fixture({ atWar = true })
ok, why = applyOrder(peacePlayer, 7, { kind = "peace", subject = "5" }, TURN)
check("peace is submitted through the lane", ok, true)
check("peace says submitted", why, "peace_submitted")
check("peace waits for its session", #peace.sends, 0)
check("peace requests a MAKE_DEAL session", sessions.requested[#sessions.requested].kind, "MAKE_DEAL")
onStatement(7, 5, { StatementType = "MAKE_DEAL", SessionID = 903 })
check("the peace offer is PROPOSED once the session is live", peace.sends[1] and peace.sends[1][1], "proposed")
onStatement(5, 7, { StatementType = "MAKE_DEAL", SessionID = 903,
	StatementSubType = "NONE", ResponseType = DiplomacyResponseTypes.INITIAL,
	DealAction = DealProposalAction.ADJUSTED })
onStatement(5, 7, { StatementType = "MAKE_DEAL", SessionID = 903 })
check("a peace greeting does not consume the offer", trade.sessions[5] ~= nil, true)
check("a peace greeting does not submit another deal", #peace.sends, 1)

onStatement(5, 7, { StatementType = "MAKE_DEAL", SessionID = 903, DealAction = DealProposalAction.ACCEPTED })
check("an accepted peace is enacted by our ACCEPTED", peace.sends[2] and peace.sends[2][1], "accepted")
check("the peace answer is in the ledger", eventField(lastEvent("peace_response"), "accepted"), "true")
check("a peace answer keeps its kind", eventField(lastAnswer(), "session_kind"), "peace")
check("the answer is not called enacted before a host frame",
	eventField(lastEvent("peace_response"), "enacted"), "false")
check("the accepted session waits for the host frame", trade.sessions[5] ~= nil, true)
peace.atWar = false
trade.pollPeace()
check("the host frame proves peace", eventField(lastEvent("peace_result"), "enacted"), "true")
check("the peace session is closed", sessions.closed[#sessions.closed], 903)

-- Match the shipped `OnProposeOrAcceptDeal` path when the returned working
-- deal is not equal: send ADJUSTED and keep the session alive instead of
-- claiming that an ACCEPTED call enacted an invalid package.
TURN = 75
local adjusted, adjustedPlayer = fixture({ atWar = true, dealsEqual = false })
applyOrder(adjustedPlayer, 7, { kind = "peace", subject = "12" }, TURN)
onStatement(7, 12, { StatementType = "MAKE_DEAL", SessionID = 905 })
onStatement(12, 7, { StatementType = "MAKE_DEAL", SessionID = 905, DealAction = DealProposalAction.ACCEPTED })
check("an unequal accepted deal is adjusted", adjusted.sends[2] and adjusted.sends[2][1], "adjusted")
check("an unequal accepted deal is not enacted", eventField(lastEvent("peace_response"), "enacted"), "false")
check("an adjusted peace session stays open", trade.sessions[12] ~= nil, true)
adjusted.dealsEqual = true
onStatement(12, 7, { StatementType = "MAKE_DEAL", SessionID = 905, DealAction = DealProposalAction.ACCEPTED })
check("a reconciled deal is accepted", adjusted.sends[3] and adjusted.sends[3][1], "accepted")
adjusted.atWar = false
trade.pollPeace()
check("a reconciled deal proves peace", eventField(lastEvent("peace_result"), "enacted"), "true")

-- An adjusted answer is not an accepted treaty. If the closer later ends the
-- still-open session, it must be closed without manufacturing a peace result.
TURN = 78
local adjustedClosed, adjustedClosedPlayer = fixture({ atWar = true, dealsEqual = false })
applyOrder(adjustedClosedPlayer, 7, { kind = "peace", subject = "13" }, TURN)
onStatement(7, 13, { StatementType = "MAKE_DEAL", SessionID = 906 })
onStatement(13, 7, { StatementType = "MAKE_DEAL", SessionID = 906, DealAction = DealProposalAction.ACCEPTED })
onClosed(906)
check("an adjusted session closes", trade.sessions[13], nil)
check("an adjusted close has no synthetic peace result",
	eventField(lastEvent("peace_result"), "target"), "12")

-- Native 20261108T022611Z t146: after our equal ACCEPTED, the engine
-- repeated ACCEPTED with unequal working deals, then PROPOSED and ACCEPTED.
-- None may turn the outstanding acceptance into an adjusted/rejected counter.
-- Also deliver that sequence inside SendWorkingDeal: its callback can re-enter.
;(function()
    TURN = 79
    local reentered = false
    local pending, pendingPlayer
    pending, pendingPlayer = fixture({ atWar = true, onSend = function(action)
        if action ~= DealProposalAction.ACCEPTED or reentered then return end
        reentered = true
        pending.dealsEqual = false
        for _, followup in ipairs({ DealProposalAction.ACCEPTED,
                DealProposalAction.PROPOSED, DealProposalAction.ACCEPTED }) do
            onStatement(20, 7, { StatementType = "MAKE_DEAL", SessionID = 920,
                DealAction = followup })
        end
    end })
    applyOrder(pendingPlayer, 7, { kind = "peace", subject = "20" }, TURN)
    onStatement(7, 20, { StatementType = "MAKE_DEAL", SessionID = 920 })
    onStatement(20, 7, { StatementType = "MAKE_DEAL", SessionID = 920,
        DealAction = DealProposalAction.ACCEPTED })
    check("reentrant peace followups do not adjust or reject", #pending.sends, 2)
    check("reentrant peace stays owned until host confirmation", trade.sessions[20] ~= nil, true)
    onStatement(20, 7, { StatementType = "MAKE_DEAL", SessionID = 920,
        DealAction = DealProposalAction.PROPOSED })
    check("later peace followups do not restart negotiation", #pending.sends, 2)
    pending.atWar = false
    trade.pollPeace()
    check("pending peace is proven by the host", eventField(lastEvent("peace_result"), "target"), "20")
    check("pending peace host result is enacted", eventField(lastEvent("peace_result"), "enacted"), "true")
    check("confirmed pending peace releases its session", trade.sessions[20], nil)

    local inline, inlinePlayer
    inline, inlinePlayer = fixture({ atWar = true, onSend = function(action)
        if action ~= DealProposalAction.ACCEPTED then return end
        inline.atWar = false
        onClosed(921)
    end })
    applyOrder(inlinePlayer, 7, { kind = "peace", subject = "21" }, TURN)
    onStatement(7, 21, { StatementType = "MAKE_DEAL", SessionID = 921 })
    onStatement(21, 7, { StatementType = "MAKE_DEAL", SessionID = 921,
        DealAction = DealProposalAction.ACCEPTED })
    check("inline host confirmation releases peace ownership", trade.sessions[21], nil)
    check("inline host confirmation is recorded", eventField(lastEvent("peace_result"), "target"), "21")
    check("inline peace confirmation does not rearm the hold", holds[#holds].open, false)

    local failed, failedPlayer = fixture({ atWar = true, onSend = function(action)
        if action == DealProposalAction.ACCEPTED then error("send failed") end
    end })
    applyOrder(failedPlayer, 7, { kind = "peace", subject = "22" }, TURN)
    onStatement(7, 22, { StatementType = "MAKE_DEAL", SessionID = 922 })
    onStatement(22, 7, { StatementType = "MAKE_DEAL", SessionID = 922,
        DealAction = DealProposalAction.ACCEPTED })
    check("failed peace submission releases ownership", trade.sessions[22], nil)
    check("failed peace submission releases the hold", holds[#holds].open, false)
    check("failed peace submission does not invent a host result", eventField(lastEvent("peace_result"), "target"), "21")
end)()

-- Mac t62: two INSPECT replies arrived just after the question was
-- sent. A reply to PROPOSED came third. The screen can also inspect
-- while we are waiting for a counter from this same rival.
;(function()
	local function reply(other, action, response)
		onStatement(other, 7, { StatementType = "MAKE_DEAL", SessionID = 900 + other,
			DealAction = action, RespondingToDealAction = response })
	end
	local function open(other, cost)
		local state, player
		state, player = fixture({ atWar = true, gold = 240, onSend = function(action)
			if action == "accepted" and cost then state.gold = state.gold - cost end
		end })
		if cost then
			trade.noteAskMarker("peace", other, TURN - 12)
			trade.restoreAskMarker("peace", other)
		end
		applyOrder(player, 7, { kind = "peace", subject = tostring(other), x = cost }, TURN)
		onStatement(7, other, { StatementType = "MAKE_DEAL", SessionID = 900 + other })
		return state
	end
	local before = lastEvent("peace_response")
	local war = open(38)
	reply(38, "rejected", "inspect")
	reply(38, "rejected", "inspect")
	check("inspections are neither a refusal nor a counter", #war.sends, 1)
	check("no premature peace response", lastEvent("peace_response") == before, true)
	reply(38, "rejected", "proposed")
	check("a real refusal waits for a counter", trade.sessions[38] and trade.sessions[38].counter_wait ~= nil, true)
	reply(38, "rejected", "inspect")
	check("a late inspection cannot consume the counter", #war.sends, 1)
	reply(38, "adjusted", "proposed")
	check("an unpriced counter is answered", war.sends[2] and war.sends[2][1], "rejected")
	check("the counter releases the session", trade.sessions[38], nil)

	local peace = open(39)
	reply(39, "accepted", "inspect")
	check("inspection never accepts a peace", #peace.sends, 1)
	reply(39, "accepted", "proposed")
	check("their acceptance of our proposal ends the bidding", #peace.sends, 1)
	check("a verdict is not a second submission", eventField(lastEvent("peace_response"), "submitted"), "false")
	check("the response records who signed", eventField(lastEvent("peace_response"), "rival_signed"), "true")
	check("wait for the host", trade.sessions[39] and trade.sessions[39].peace_pending ~= nil, true)
	reply(39, "accepted", "proposed")
	check("no payment on a duplicate verdict", #peace.sends, 1)
	peace.atWar = false
	trade.pollPeace()
	check("the host confirms peace", eventField(lastEvent("peace_result"), "target"), "39")

	-- T144, 192803Z. The first host frame already showed peace and
	-- 240 -> 180 Gold before the response. A second ACCEPTED cost 60 more.
	local paid = open(40, 60)
	check("the proposal carries the concession", eventField(lastEvent("peace_request"), "concession"), "60")
	paid.atWar, paid.gold = false, 180
	reply(40, "accepted", "proposed")
	check("pay a peace concession once", paid.gold, 180)
	check("the already signed treaty closes", trade.sessions[40], nil)
	check("record the host result", eventField(lastEvent("peace_result"), "target"), "40")

	local untagged = open(98)
	untagged.atWar, untagged.dealsEqual = false, false
	reply(98, "accepted", nil)
	check("no adjustment after confirmed peace even without a tag", #untagged.sends, 1)
	check("an untagged peace is still confirmed", eventField(lastEvent("peace_result"), "target"), "98")

	local pending = open(99)
	reply(99, "accepted", "proposed")
	onClosed(999)
	check("a closed screen cannot prove a treaty", eventField(lastEvent("peace_result"), "enacted"), "false")
	check("the host was checked for the right rival", eventField(lastEvent("peace_result"), "target"), "99")
	check("closing did not resend", #pending.sends, 1)

	-- Only a displayed refusal of the proposal gets the shorter wait.
	-- The other screen may still have a deal to refuse.
	local cfg = CivvisControlConfig
	local decides, limit = cfg.CivvisDecides, cfg.PeaceCounterHoldSeconds
	cfg.CivvisDecides = true
	for i, case in ipairs({ "displayed", "not displayed", "pending", "override", "untagged",
			"unknown", "other speaker", "other line" }) do
		local id = 100 + i
		local state = open(id)
		if case ~= "not displayed" then trade.onDealDialogue(id, "MAKE_DEAL", "AI_REFUSE_DEAL") end
		state.pending = case == "pending"
		if case == "unknown" then state.pending = nil end
		cfg.PeaceCounterHoldSeconds = case == "override" and 7 or nil
		local proposal = case ~= "untagged" and "proposed" or nil
		onStatement(id, 7, { StatementType = "MAKE_DEAL", SessionID = 900 + id,
			Initiator = case == "other speaker" and id or 7, DealAction = "rejected",
			StatementSubType = case == "other line" and "POSITIVE" or "AI_REFUSE_DEAL",
			RespondingToDealAction = proposal })
		local expected = case == "displayed" and 1.5 or cfg.PeaceCounterHoldSeconds or 3
		check("peace counter hold " .. case, holds[#holds].seconds, expected)
		check("no send at the refusal " .. case, #state.sends, 1)
		reply(id, "adjusted", "proposed")
		check("can still answer a counter " .. case, #state.sends, 2)
	end
	cfg.CivvisDecides, cfg.PeaceCounterHoldSeconds = decides, limit
end)()

TURN = 80
local refused, refusedPlayer = fixture({ atWar = true })
applyOrder(refusedPlayer, 7, { kind = "peace", subject = "6" }, TURN)
onStatement(7, 6, { StatementType = "MAKE_DEAL", SessionID = 904 })
local closedBeforePeaceRefusal = #sessions.closed
onStatement(6, 7, { StatementType = "MAKE_DEAL", SessionID = 904, DealAction = DealProposalAction.REJECTED })
check("a refused peace sends nothing more", #refused.sends, 1)
check("the refusal is in the ledger", eventField(lastEvent("peace_response"), "accepted"), "false")

-- A refusal may be followed by the rival's counter in this same session.
-- Closing at the refusal loses ownership before that next statement arrives.
check("a refused peace keeps its session for the counter", trade.sessions[6] ~= nil, true)
check("a peace refusal does not close under its counter", #sessions.closed, closedBeforePeaceRefusal)
check("the peace counter wait is recorded", eventField(lastEvent("deal_session"), "phase"), "counter_wait")
check("the peace counter hold is three seconds", holds[#holds] and holds[#holds].seconds, 3)
onStatement(6, 7, { StatementType = "MAKE_DEAL", SessionID = 9999, StatementSubType = "POSITIVE" })
onStatement(6, 7, { StatementType = "GREETING", SessionID = 904, StatementSubType = "POSITIVE" })
onStatement(7, 6, { StatementType = "MAKE_DEAL", SessionID = 904, StatementSubType = "POSITIVE" })
check("unrelated statements do not consume a peace counter", #refused.sends, 1)
onStatement(6, 7, { StatementType = "MAKE_DEAL", SessionID = 904, StatementSubType = "POSITIVE" })
check("the peace counter is refused", refused.sends[2] and refused.sends[2][1], "rejected")
check("the peace counter is recorded", eventField(lastEvent("counter_answered"), "statement"), "POSITIVE")
check("peace closes after the counter is answered", sessions.closed[#sessions.closed], 904)
check("the answered peace counter is forgotten", trade.sessions[6], nil)
check("a refused counter does not enact peace", refused.atWar, true)
check("a counter with no deal behind it records no terms",
	lastEvent("counter_answered"):find('"we_give"', 1, true), nil)
check("…and still names the ask it answered", eventField(lastEvent("counter_answered"), "session_kind"), "peace")

-- ★★ RECORD ONLY: the package a rival answers a peace proposal with is read
-- before it is refused (`CivvisTrade.counterTerms`), and nothing else changes.
;(function()
	local function price()
		return {
			{ kind = DealItemTypes.AGREEMENTS, from = 7, subType = DealAgreementTypes.MAKE_PEACE },
			{ kind = DealItemTypes.AGREEMENTS, from = 33, subType = DealAgreementTypes.MAKE_PEACE },
			{ kind = DealItemTypes.GOLD, from = 7, amount = 240 },
			{ kind = DealItemTypes.GOLD, from = 7, amount = 6, duration = 30 },
		}
	end
	TURN = 81
	local priced, pricedPlayer = fixture({ atWar = true, incoming = price(), dealsEqual = false })
	applyOrder(pricedPlayer, 7, { kind = "peace", subject = "33" }, TURN)
	onStatement(7, 33, { StatementType = "MAKE_DEAL", SessionID = 933 })
	onStatement(33, 7, { StatementType = "MAKE_DEAL", SessionID = 933, DealAction = DealProposalAction.REJECTED })
	check("a plain refusal records no terms", lastEvent("peace_response"):find('"we_give"', 1, true), nil)
	onStatement(33, 7, { StatementType = "MAKE_DEAL", SessionID = 933, StatementSubType = "POSITIVE",
		DealAction = DealProposalAction.ADJUSTED })
	local counter = lastEvent("counter_answered")
	check("the priced counter is still refused", priced.sends[2] and priced.sends[2][1], "rejected")
	check("…and nothing else is sent for it", #priced.sends, 2)
	check("the counter's price is on the record: what we would give",
		counter:find('"we_give":[{"duration":0,"name":"MAKE_PEACE","type":"AGREEMENT"},'
			.. '{"amount":240,"duration":0,"type":"GOLD"},{"amount":6,"duration":30,"type":"GOLD"}]', 1, true) ~= nil, true)
	check("…and what we would get",
		counter:find('"we_get":[{"duration":0,"name":"MAKE_PEACE","type":"AGREEMENT"}]', 1, true) ~= nil, true)
	check("…how many items it held", eventField(counter, "terms_items"), "4")
	check("…that it is not the deal we proposed", eventField(counter, "terms_equal"), "false")
	check("…and that the engine held none pending", eventField(counter, "terms_pending"), "false")
	check("the priced counter closes its session", sessions.closed[#sessions.closed], 933)
	check("a refused priced counter does not enact peace", priced.atWar, true)

	-- The first answer can be the package itself.
	TURN = 82
	local adjusted, adjustedPlayer = fixture({ atWar = true, incoming = price() })
	applyOrder(adjustedPlayer, 7, { kind = "peace", subject = "34" }, TURN)
	onStatement(7, 34, { StatementType = "MAKE_DEAL", SessionID = 934 })
	onStatement(34, 7, { StatementType = "MAKE_DEAL", SessionID = 934, DealAction = DealProposalAction.ADJUSTED })
	local answer = lastEvent("peace_response")
	check("an ADJUSTED answer is not an acceptance", eventField(answer, "accepted"), "false")
	check("…and its package is on the record",
		answer:find('{"amount":240,"duration":0,"type":"GOLD"}', 1, true) ~= nil, true)
	check("…with its item count", eventField(answer, "terms_items"), "4")
	check("an ADJUSTED answer sends nothing", #adjusted.sends, 1)
	onClosed(934)

	-- A long package is listed eight items a side and counted whole.
	TURN = 83
	local long = {}
	for i = 1, 11 do long[i] = { kind = DealItemTypes.GOLD, from = 7, amount = i } end
	local _, longPlayer = fixture({ atWar = true, incoming = long })
	applyOrder(longPlayer, 7, { kind = "peace", subject = "35" }, TURN)
	onStatement(7, 35, { StatementType = "MAKE_DEAL", SessionID = 935 })
	onStatement(35, 7, { StatementType = "MAKE_DEAL", SessionID = 935, DealAction = DealProposalAction.ADJUSTED })
	local listed = lastEvent("peace_response")
	check("a long package is counted whole", eventField(listed, "terms_items"), "11")
	check("…lists its eighth item", listed:find('{"amount":8,"duration":0,"type":"GOLD"}', 1, true) ~= nil, true)
	check("…and not its ninth", listed:find('{"amount":9,"duration":0,"type":"GOLD"}', 1, true), nil)
	onClosed(935)
end)()

TURN = 84
local noCounter, noCounterPlayer = fixture({ atWar = true })
applyOrder(noCounterPlayer, 7, { kind = "peace", subject = "18" }, TURN)
onStatement(7, 18, { StatementType = "MAKE_DEAL", SessionID = 918 })
onStatement(18, 7, { StatementType = "MAKE_DEAL", SessionID = 918, DealAction = DealProposalAction.REJECTED })
local unansweredBeforePeaceCounter = trade.unanswered
onClosed(918)
check("no peace counter closes with its own reason", eventField(lastEvent("deal_session"), "why"), "counter_not_sent")
check("a refused peace is not an unanswered ask", trade.unanswered, unansweredBeforePeaceCounter)
check("no peace counter leaves no held turn", trade.turnHold, nil)
check("no peace counter leaves no session", trade.sessions[18], nil)

CivvisControlConfig.PeaceCounterHoldSeconds = 0
TURN = 85
local immediate, immediatePlayer = fixture({ atWar = true })
applyOrder(immediatePlayer, 7, { kind = "peace", subject = "19" }, TURN)
onStatement(7, 19, { StatementType = "MAKE_DEAL", SessionID = 919 })
onStatement(19, 7, { StatementType = "MAKE_DEAL", SessionID = 919, DealAction = DealProposalAction.REJECTED })
check("zero peace counter hold restores immediate close", trade.sessions[19], nil)
check("zero hold closes the actual session", sessions.closed[#sessions.closed], 919)
CivvisControlConfig.PeaceCounterHoldSeconds = nil

CivvisControlConfig.DealSessions = "trade"
TURN = 86
local requestedBeforeTradeOnly = #sessions.requested
local directPeace, directPeacePlayer = fixture({ atWar = true })
applyOrder(directPeacePlayer, 7, { kind = "peace", subject = "20" }, TURN)
check("trade-only peace retains its direct proposal", directPeace.sends[1] and directPeace.sends[1][1], "proposed")
check("trade-only peace opens no session", #sessions.requested, requestedBeforeTradeOnly)
check("trade-only peace registers no counter wait", trade.sessions[20], nil)

-- ── A rival whose turn hung is not asked in a session again after the reload ──
-- Live civvis-20261113T012816Z hung six times at t69-75 on one alliance ask
-- to the same rival: every reload asked again. The climb bakes the rival and
-- the last turn of the hold into the config.
CivvisControlConfig.DealSessions = true
CivvisControlConfig.DealSessionQuarantine = "41:95,42:88"
TURN = 87
local requestedBeforeQuarantine = #sessions.requested
-- ★★ ...AND IS SENT NOTHING. The quarantine used to take the direct send;
-- live 2026-11-16 that send hung the rival whenever a friendship or
-- delegation session of ours opened to it in the same frame (014237Z-cont1
-- to -cont3 t81, 041918Z-cont2 t81, -cont3 t76), and no direct send was ever
-- answered. So nothing goes out, the working deal is cleared, and the arm
-- reports the ask as not submitted.
local held, heldSeller = fixture()
local okHeld, whyHeld = applyOrder(heldSeller, 7,
	{ kind = "sell", subject = "41", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
check("a quarantined rival is sent nothing", #held.sends, 0)
check("a quarantined rival opens no session", #sessions.requested, requestedBeforeQuarantine)
check("a quarantined ask owns no session", trade.sessions[41], nil)
check("the quarantine is in the ledger", eventField(lastEvent("deal_session"), "phase"), "quarantined")
check("…with its last turn", eventField(lastEvent("deal_session"), "until_turn"), "95")
check("…and says nothing went out", eventField(lastEvent("deal_session"), "sent"), "false")
check("a quarantined sale clears its working deal", held.cleared, DealDirection.OUTGOING)
check("a quarantined sale is not submitted", okHeld, false)
check("…and says why", whyHeld, "quarantined")
check("the sale ledger says it was not submitted", eventField(lastEvent("deal_offer"), "submitted"), "false")
check("…because of the quarantine", eventField(lastEvent("deal_offer"), "reason"), "quarantined")
check("a quarantined sale leaves no pending ask", trade.pending[41], nil)
check("a quarantined sale keeps its retry wait", trade.asked[41], TURN)
check("the quarantine is read per rival", trade.quarantinedUntil(42), 88)
check("a rival not named is not quarantined", trade.quarantinedUntil(6), nil)
local heldBuy, heldBuyer = fixture()
local okBuy, whyBuy = applyOrder(heldBuyer, 7, { kind = "buy", subject = "42", verb = "OPEN_BORDERS", x = 90 }, TURN)
check("a quarantined purchase is sent nothing", #heldBuy.sends, 0)
check("a quarantined purchase is not submitted", okBuy, false)
check("…and says why", whyBuy, "quarantined")
check("a quarantined purchase leaves no pending ask", trade.pending[42], nil)
check("a quarantined purchase keeps its retry wait", trade.asked[42], TURN)
local heldPeace, heldPeacePlayer = fixture({ atWar = true })
local okPeace, whyPeace = applyOrder(heldPeacePlayer, 7, { kind = "peace", subject = "42" }, TURN)
check("a quarantined peace opens no session", #sessions.requested, requestedBeforeQuarantine)
check("a quarantined peace registers no counter wait", trade.sessions[42], nil)
check("a quarantined peace is sent nothing", #heldPeace.sends, 0)
check("a quarantined peace is not submitted", okPeace, false)
check("…and says why", whyPeace, "quarantined")
check("the peace ledger says it was not submitted", eventField(lastEvent("peace_request"), "submitted"), "false")
-- The retry window holds, so the next turn's order is not asked again.
TURN = 88
local againPeace, againPeacePlayer = fixture({ atWar = true })
local _, whyAgain = applyOrder(againPeacePlayer, 7, { kind = "peace", subject = "42" }, TURN)
check("a quarantined peace waits out its retry window", whyAgain, "peace_cooldown")
check("…sending nothing then either", #againPeace.sends, 0)
TURN = 87
-- Another rival keeps its session.
local free, freePlayer = fixture({ atWar = true })
applyOrder(freePlayer, 7, { kind = "peace", subject = "43" }, TURN)
check("a rival outside the quarantine still gets its session", #sessions.requested,
	requestedBeforeQuarantine + 1)
trade.close(7, 43, "test_quarantine_other")
-- The hold ends after its last turn.
TURN = 96
local released, releasedSeller = fixture()
applyOrder(releasedSeller, 7, { kind = "sell", subject = "41", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
check("after the last turn the rival is asked in a session again", #sessions.requested,
	requestedBeforeQuarantine + 2)
check("…and nothing is sent before the session opens", #released.sends, 0)
trade.close(7, 41, "test_quarantine_over")
-- A changed or cleared setting is read again.
CivvisControlConfig.DealSessionQuarantine = ""
check("an empty quarantine holds nobody", trade.quarantinedUntil(41), nil)
CivvisControlConfig.DealSessionQuarantine = nil
check("no quarantine holds nobody", trade.quarantinedUntil(42), nil)

-- ── A peace ask has its own, shorter hold ──
-- Live civvis-t12-20261213T042944Z: the t37 peace ask hung the Ottomans'
-- turn, the game-long hold sent none of the 13 peace asks after it, and the
-- seat was eliminated at t134. The climb now names a shorter peace hold.
CivvisControlConfig.DealSessions = true
CivvisControlConfig.DealSessionQuarantine = "44:1090,45:1090,46:1090"
CivvisControlConfig.DealSessionPeaceQuarantine = "44:91,46:95"
TURN = 92
local requestedBeforePeaceHold = #sessions.requested
local heldTrade, heldTradeSeller = fixture()
local okTrade, whyTrade = applyOrder(heldTradeSeller, 7,
	{ kind = "sell", subject = "44", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
check("a hung rival's trade ask keeps the game-long hold", whyTrade, "quarantined")
check("…sending nothing", #heldTrade.sends, 0)
check("…and not submitted", okTrade, false)
local reopened, reopenedPlayer = fixture({ atWar = true })
local okReopened = applyOrder(reopenedPlayer, 7, { kind = "peace", subject = "44" }, TURN)
check("a peace ask past its own hold opens its session", #sessions.requested,
	requestedBeforePeaceHold + 1)
check("…and is not refused", okReopened, true)
trade.close(7, 44, "test_peace_hold_over")
local inside, insidePlayer = fixture({ atWar = true })
local _, whyInside = applyOrder(insidePlayer, 7, { kind = "peace", subject = "46" }, TURN)
check("inside its own hold a peace ask is held", whyInside, "quarantined")
check("…sending nothing", #inside.sends, 0)
check("…with the peace hold's last turn in the ledger",
	eventField(lastEvent("deal_session"), "until_turn"), "95")
local unnamed, unnamedPlayer = fixture({ atWar = true })
local _, whyUnnamed = applyOrder(unnamedPlayer, 7, { kind = "peace", subject = "45" }, TURN)
check("a rival the peace hold does not name keeps the game-long hold for peace", whyUnnamed,
	"quarantined")
check("…opening no session", #sessions.requested, requestedBeforePeaceHold + 1)
check("the peace hold is read per rival", trade.peaceQuarantinedUntil(46), 95)
check("a rival not named has no peace hold", trade.peaceQuarantinedUntil(45), nil)
CivvisControlConfig.DealSessionPeaceQuarantine = ""
check("an empty peace hold holds nobody", trade.peaceQuarantinedUntil(44), nil)
CivvisControlConfig.DealSessionQuarantine = nil
CivvisControlConfig.DealSessionPeaceQuarantine = nil

-- ── Peace-only mode keeps trade asks direct but still opens a peace session ──
CivvisControlConfig.DealSessions = "peace"
TURN = 90
local requestedBeforePeaceOnly = #sessions.requested
local peaceOnlySale, peaceOnlySeller = fixture()
applyOrder(peaceOnlySeller, 7,
	{ kind = "sell", subject = "3", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
check("peace-only sends sales directly", peaceOnlySale.sends[1] and peaceOnlySale.sends[1][1], "equalize")
check("peace-only sale opens no session", #sessions.requested, requestedBeforePeaceOnly)
check("peace-only sale does not spend the unanswered budget", trade.unanswered, 0)
local peaceOnly, peaceOnlyPlayer = fixture({ atWar = true })
applyOrder(peaceOnlyPlayer, 7, { kind = "peace", subject = "14" }, TURN)
check("peace-only peace waits for a session", #peaceOnly.sends, 0)
check("peace-only peace opens a session", #sessions.requested, requestedBeforePeaceOnly + 1)
onStatement(7, 14, { StatementType = "MAKE_DEAL", SessionID = 907 })
check("peace-only peace sends in the session", peaceOnly.sends[1] and peaceOnly.sends[1][1], "proposed")
onStatement(14, 7, { StatementType = "MAKE_DEAL", SessionID = 907,
	DealAction = DealProposalAction.REJECTED })
CivvisControlConfig.DealSessions = true

-- ── Unanswered sessions are counted, and the third stands the lane down ──
for i = 1, 3 do
	TURN = 100 + i * 10
	local quiet, quietPlayer = fixture()
	local asked = applyOrder(quietPlayer, 7, { kind = "sell", subject = "3", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
	check("unanswered ask " .. i .. " goes out", asked, true)
	onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 910 + i })
	-- The closer's ladder shuts the screen; the core reports the session closed.
	onClosed(910 + i)
	check("unanswered session " .. i .. " is counted", trade.unanswered, i)
	check("unanswered session " .. i .. " drops the ask", trade.pending[3], nil)
	check("unanswered session " .. i .. " says the question went out",
		eventField(lastEvent("deal_session"), "sent"), "true")
	check("unanswered session " .. i .. " records a queued rival session",
		eventField(lastEvent("deal_session"), "queued"), "true")
end
check("the lane stands down after three", trade.disabled, true)
check("the stand-down is in the ledger", lastEvent("deal_sessions_stood_down") ~= nil, true)
local requestedBefore = #sessions.requested
TURN = 150
local direct, directPlayer = fixture()
applyOrder(directPlayer, 7, { kind = "sell", subject = "3", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
check("a stood-down lane asks directly", direct.sends[1] and direct.sends[1][1], "equalize")
check("a stood-down lane opens no session", #sessions.requested, requestedBefore)

-- ── The auto-closer honours the hold, and only for the diplomacy views ──
-- ── A sent ask closed unanswered holds the end turn (G72 t126 wedge) ──
-- The rival's verdict still arrives, as its own session to us; ending the
-- turn under it is the wedge. Hold until the rival speaks or the window ends.
local queue = rawget(_G, "CivvisQueue")
local clock, endTurns = 1000.0, 0
UI = setmetatable({ GetElapsedTime = function() return clock end,
       HasSentTurnComplete = function() return false end,
       RequestAction = function() endTurns = endTurns + 1 end },
       { __index = function() return stub() end })
ActionTypes = { ACTION_ENDTURN = "end_turn" }
CivvisControlConfig.DealAnswerHoldSeconds = 30
-- A fresh lane: the earlier sections' unanswered asks left holds and sessions.
trade.disabled, trade.unanswered, trade.turnHold = false, 0, nil
trade.sessions, trade.pending, trade.asked = {}, {}, {}
local function holdPhase() return eventField(lastEvent("deal_turn_hold"), "phase") end

TURN = 200
local held, heldPlayer = fixture()
check("a held-turn ask goes out",
	applyOrder(heldPlayer, 7, { kind = "sell", subject = "3", verb = "RESOURCE_DYES=1", x = 60 }, TURN), true)
onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 960 })
onClosed(960)
check("a sent ask closed unanswered holds the turn", holdPhase(), "held")
queue.requestEndTurn(TURN)
check("…the end turn is not requested", endTurns, 0)
check("…and the hold says so once", holdPhase(), "holding")
clock = clock + 10
queue.requestEndTurn(TURN, { REASON = "UserForced" })
check("…a forced end turn is held too", endTurns, 0)
onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 961 })
check("the rival speaking releases the hold", holdPhase(), "released")
check("…naming why", eventField(lastEvent("deal_turn_hold"), "why"), "rival_spoke")
clock = clock + 1
queue.requestEndTurn(TURN)
check("…and the turn ends", endTurns, 1)

TURN = 210
local quiet2, quiet2Player = fixture()
applyOrder(quiet2Player, 7, { kind = "sell", subject = "3", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 962 })
onClosed(962)
clock = clock + 29
queue.requestEndTurn(TURN)
check("inside the window the turn is held", endTurns, 1)
clock = clock + 2
queue.requestEndTurn(TURN)
check("after DealAnswerHoldSeconds the turn ends", endTurns, 2)
check("…the hold expired", eventField(lastEvent("deal_turn_hold"), "why"), "expired")

TURN = 220
local stale, stalePlayer = fixture()
applyOrder(stalePlayer, 7, { kind = "sell", subject = "3", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 964 })
onClosed(964)
TURN = 221
clock = clock + 1
queue.requestEndTurn(TURN)
check("a hold from an earlier turn does not hold this one", endTurns, 3)
check("…it is dropped as over", eventField(lastEvent("deal_turn_hold"), "why"), "turn_over")

-- An ask that never went out (no opening statement) leaves no hold.
TURN = 230
local unsent, unsentPlayer = fixture()
applyOrder(unsentPlayer, 7, { kind = "sell", subject = "3", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
local before = #events
for subject, session in pairs(trade.sessions) do
	if subject == 3 then session.sent = false end
end
trade.abandon(3, "session_closed")
check("an unsent ask closed unanswered holds nothing", trade.turnHold, nil)
clock = clock + 1
queue.requestEndTurn(TURN)
check("…the turn ends at once", endTurns, 4)

-- A normal session can still be opening or awaiting its answer when the
-- order batch reaches EndTurn. Native 20261108T084123Z t147 forced EndTurn
-- while one counter waited and another rival's request queued behind it.
do
	local saved = { sessions = trade.sessions, pending = trade.pending, asked = trade.asked,
		hold = trade.turnHold, disabled = trade.disabled, unanswered = trade.unanswered,
		now = CivvisClock.now, turn = TURN, ends = endTurns }
	local activeClock = 3000
	CivvisClock.now = function() return activeClock end
	trade.sessions, trade.pending, trade.asked = {}, {}, {}
	trade.turnHold, trade.disabled, trade.unanswered = nil, false, 0
	TURN = 600
	fixture()
	trade.ask(7, 3, "PROPOSED", "alliance", TURN)
	queue.requestEndTurn(TURN)
	check("an opening session holds the normal end turn", endTurns, saved.ends)
	activeClock = activeClock + 0.3
	queue.requestEndTurn(TURN, { REASON = "UserForced" })
	check("an opening session holds the forced end turn", endTurns, saved.ends)
	onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 1400 })
	check("the first active question was actually sent", trade.sessions[3].sent, true)
	activeClock = activeClock + 0.3
	queue.requestEndTurn(TURN)
	check("a sent session awaiting its verdict holds the turn", endTurns, saved.ends)
	onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 1400,
		DealAction = DealProposalAction.REJECTED })
	check("the refused alliance is waiting for its counter", trade.sessions[3].counter_wait ~= nil, true)
	check("an alliance answer keeps its kind", eventField(lastAnswer(), "session_kind"), "alliance")
	trade.ask(7, 4, "EQUALIZE", "trade", TURN)
	activeClock = activeClock + 0.3
	queue.requestEndTurn(TURN, { REASON = "UserForced" })
	check("a counter and a queued second opening hold the turn", endTurns, saved.ends)
	trade.close(7, 3, "counter_answered")
	activeClock = activeClock + 0.3
	queue.requestEndTurn(TURN)
	check("closing one rival does not release the other opening", endTurns, saved.ends)
	trade.askDeferred()
	onStatement(7, 4, { StatementType = "MAKE_DEAL", SessionID = 1401 })
	activeClock = activeClock + 0.3
	queue.requestEndTurn(TURN)
	check("the second rival's pending verdict still holds", endTurns, saved.ends)
	activeClock = activeClock + 29.4
	check("the sent question gets its full reply window after opening",
		trade.holdsEndTurn(TURN), true)
	trade.close(7, 4, "answered")
	activeClock = activeClock + 0.3
	queue.requestEndTurn(TURN)
	check("all active sessions closed permits the end turn", endTurns, saved.ends + 1)

	TURN = 601
	trade.ask(7, 3, "EQUALIZE", "trade", TURN)
	activeClock = activeClock + 31
	queue.requestEndTurn(TURN, { REASON = "UserForced" })
	check("an active session cannot hold beyond its deadline", endTurns, saved.ends + 2)
	trade.close(7, 3, "test_expired")
	-- An opening queued behind another session waits for the end turn itself.
	TURN = 606
	check("the opening hold is three seconds", trade.OPENING_HOLD_SECONDS, 3)
	trade.ask(7, 3, "EQUALIZE", "trade", TURN)
	activeClock = activeClock + trade.OPENING_HOLD_SECONDS - 0.1
	check("an opening is held just inside its own bound", trade.holdsEndTurn(TURN), true)
	activeClock = activeClock + 0.2
	check("an opening nobody asked through stops holding", trade.holdsEndTurn(TURN), false)
	check("…naming why", eventField(lastEvent("deal_active_hold"), "why"), "opening_unasked")
	trade.close(7, 3, "test_opening")
	TURN = 607
	trade.ask(7, 3, "EQUALIZE", "trade", TURN)
	activeClock = activeClock + trade.OPENING_HOLD_SECONDS - 0.5
	onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 1402 })
	activeClock = activeClock + 29.5
	check("a question asked at the bound still gets its full reply window",
		trade.holdsEndTurn(TURN), true)
	trade.close(7, 3, "test_late_ask")

	-- ── A peace or alliance session that opens after the release is closed, not asked ──
	-- Live civvis-20261113T171033Z-cont3 t149: the third peace ask of the
	-- turn was still queued at 8 s, the end turn went out, the session
	-- opened 1 ms later, the rival refused, its counter stayed "Adding to
	-- pending" and its turn never ended. 16 of 33 hangs in 105 games.
	TURN = 608
	local late, latePlayer = fixture({ atWar = true })
	applyOrder(latePlayer, 7, { kind = "peace", subject = "31" }, TURN)
	check("the queued peace waits for its session", #late.sends, 0)
	check("the queued peace owns a session", trade.sessions[31] ~= nil, true)
	activeClock = activeClock + 8.1
	check("the queued peace opening stops holding the turn", trade.holdsEndTurn(TURN), false)
	local closedBeforeLate, unansweredBeforeLate = #sessions.closed, trade.unanswered
	onStatement(7, 31, { StatementType = "MAKE_DEAL", SessionID = 1403 })
	check("a peace session opening after the release puts no question", #late.sends, 0)
	check("…and says so", eventField(lastEvent("deal_session"), "phase"), "unasked")
	check("…naming why", eventField(lastEvent("deal_session"), "why"), "opened_after_end_turn")
	check("…it stays owned until the rival acknowledges", trade.sessions[31] ~= nil, true)
	check("…and is not closed under the acknowledgement", #sessions.closed, closedBeforeLate)
	onStatement(7, 31, { StatementType = "MAKE_DEAL", SessionID = 1403 })
	check("a repeated opening statement still puts no question", #late.sends, 0)
	onStatement(31, 7, { StatementType = "MAKE_DEAL", SessionID = 1403,
		StatementSubType = "NONE", ResponseType = DiplomacyResponseTypes.ACKNOWLEDGE })
	check("the acknowledgement closes the unasked session", sessions.closed[#sessions.closed], 1403)
	check("…with its own reason", eventField(lastEvent("deal_session"), "why"), "opened_after_end_turn")
	check("…leaving no session", trade.sessions[31], nil)
	check("…no unanswered ask", trade.unanswered, unansweredBeforeLate)
	check("…no held turn", trade.turnHold, nil)
	check("…and the closer is released", holds[#holds].open, false)
	-- The question never reached the rival, so the retry wait never started.
	TURN = 609
	local requestedBeforeRetry = #sessions.requested
	applyOrder(latePlayer, 7, { kind = "peace", subject = "31" }, TURN)
	check("the unasked peace is asked again the next turn", #sessions.requested, requestedBeforeRetry + 1)
	onStatement(7, 31, { StatementType = "MAKE_DEAL", SessionID = 1404 })
	check("…and asked inside its hold it does put the question",
		late.sends[1] and late.sends[1][1], "proposed")
	trade.close(7, 31, "test_late_retry")
	-- An asked peace keeps its retry wait: only the unasked one is given back.
	TURN = 610
	local requestedBeforeCooldown = #sessions.requested
	applyOrder(latePlayer, 7, { kind = "peace", subject = "31" }, TURN)
	check("an asked peace still waits out its retry turns", #sessions.requested, requestedBeforeCooldown)

	-- Two enemies asked in one turn share one leader screen. The second
	-- offer's three seconds start when the first talk is over, however long
	-- that took, and it still does not hold the turn for ever.
	TURN = 640
	local both, bothPlayer = fixture({ atWar = true })
	trade.ask(7, 31, "PROPOSED", "peace", TURN)
	trade.ask(7, 32, "PROPOSED", "peace", TURN)
	onStatement(7, 31, { StatementType = "MAKE_DEAL", SessionID = 1420 })
	activeClock = activeClock + 5
	check("a queued peace offer waits out the talk before it", trade.holdsEndTurn(TURN), true)
	check("…and has not run out of time", trade.sessions[32].end_turn_hold_expired, nil)
	trade.close(7, 31, "answered")
	activeClock = activeClock + trade.OPENING_HOLD_SECONDS - 0.1
	check("its three seconds start when the screen is free", trade.holdsEndTurn(TURN), true)
	trade.askDeferred()
	onStatement(7, 32, { StatementType = "MAKE_DEAL", SessionID = 1421 })
	check("the second enemy hears its offer", trade.sessions[32].sent, true)
	check("…inside the turn", trade.sessions[32].unasked, nil)
	trade.close(7, 32, "answered")
	TURN = 641
	trade.ask(7, 31, "PROPOSED", "peace", TURN)
	trade.ask(7, 32, "PROPOSED", "peace", TURN)
	trade.close(7, 31, "answered")
	activeClock = activeClock + trade.OPENING_HOLD_SECONDS + 0.1
	check("a peace offer the free screen never opened for lets the turn end",
		trade.holdsEndTurn(TURN), false)
	trade.close(7, 32, "test_unopened")
	-- A trade ask waits the same way: it stands in our own line, and a talk
	-- asked for once the screen is free opens (2,327 of 2,330).
	TURN = 642
	trade.ask(7, 31, "PROPOSED", "peace", TURN)
	trade.ask(7, 32, "EQUALIZE", "trade", TURN)
	activeClock = activeClock + trade.OPENING_HOLD_SECONDS + 0.1
	trade.close(7, 31, "answered")
	check("a trade ask in line waits for the free screen", trade.holdsEndTurn(TURN), true)
	activeClock = activeClock + trade.OPENING_HOLD_SECONDS + 0.1
	check("…and no longer than its three seconds", trade.holdsEndTurn(TURN), false)
	trade.close(7, 32, "test_trade")

	-- ── One talk at a time (`in_line`) ──
	-- Live civvis-t12-20261228T232903Z t100: three luxury asks went out
	-- together, the third opened only after the end turn and was never put.
	TURN = 650
	local line = fixture()
	trade.sessions, trade.turnHold = {}, nil
	local function requestedFrom(first)
		local who = {}
		for i = first + 1, #sessions.requested do who[#who + 1] = sessions.requested[i].subject end
		return table.concat(who, ",")
	end
	local before = #sessions.requested
	for _, rival in ipairs({ 44, 41, 43 }) do
		check("an ask is taken whether or not the screen is free",
			trade.ask(7, rival, "EQUALIZE", "buy", TURN), "session")
	end
	check("only the first talk is requested", requestedFrom(before), "44")
	check("the last ask says it stands in line", eventField(lastEvent("deal_session"), "phase"), "in_line")
	trade.askDeferred()
	check("no tick opens a second talk beside the first", requestedFrom(before), "44")
	-- A talk the waiting rival opens itself is not ours to speak in.
	onStatement(41, 7, { StatementType = "MAKE_DEAL", SessionID = 1430 })
	check("an ask in line is not put into the rival's own talk", #line.sends, 0)
	onStatement(7, 44, { StatementType = "MAKE_DEAL", SessionID = 1431 })
	onClosed(nil)
	check("…nor lost to a close that names no session", trade.sessions[41] ~= nil, true)
	activeClock = activeClock + 4
	check("an unanswered first talk keeps the turn and the line", trade.holdsEndTurn(TURN), true)
	trade.close(7, 44, "answered")
	check("the close itself opens nothing", requestedFrom(before), "44")
	trade.askDeferred()
	check("the tick opens the next in order of asking", requestedFrom(before), "44,41")
	activeClock = activeClock + trade.OPENING_HOLD_SECONDS - 0.1
	check("the second talk has its own three seconds", trade.holdsEndTurn(TURN), true)
	onStatement(7, 41, { StatementType = "MAKE_DEAL", SessionID = 1432 })
	trade.close(7, 41, "answered")
	trade.askDeferred()
	onStatement(7, 43, { StatementType = "MAKE_DEAL", SessionID = 1433 })
	check("every rival of the turn was asked", requestedFrom(before), "44,41,43")
	check("…and each question went out once", #line.sends, 3)
	trade.close(7, 43, "answered")
	check("an empty line lets the turn end", trade.holdsEndTurn(TURN), false)

	-- A screen that opens for nobody costs the turn three seconds in all, and
	-- the asks behind it are given back for the next turn.
	TURN = 651
	before = #sessions.requested
	local unansweredInLine = trade.unanswered
	trade.ask(7, 44, "EQUALIZE", "buy", TURN)
	trade.pending[41] = { direction = "buy", want = "LUXURY_ANY", turn = TURN, asked_before = 639 }
	trade.asked[41] = TURN
	trade.ask(7, 41, "EQUALIZE", "buy", TURN)
	activeClock = activeClock + trade.OPENING_HOLD_SECONDS + 0.1
	check("a screen that never opens ends the wait for the whole line", trade.holdsEndTurn(TURN), false)
	trade.askDeferred()
	check("nothing is requested once the turn is let go", requestedFrom(before), "44")
	check("the ask in line leaves it unasked", trade.sessions[41], nil)
	check("…saying why", eventField(lastEvent("deal_session"), "why"), "turn_over_in_line")
	check("…owing no answer", trade.unanswered, unansweredInLine)
	check("…its offer withdrawn", trade.pending[41], nil)
	check("…and its retry wait given back", trade.asked[41], 639)
	trade.close(7, 44, "test_line")

	-- An ask left in line by a turn that is over goes the same way.
	TURN = 652
	trade.ask(7, 44, "EQUALIZE", "trade", TURN)
	trade.ask(7, 41, "EQUALIZE", "trade", TURN)
	trade.close(7, 44, "answered")
	TURN = 653
	before = #sessions.requested
	trade.askDeferred()
	check("last turn's ask is not opened this turn", requestedFrom(before), "")
	check("…and is gone", trade.sessions[41], nil)
	check("…on the ledger under the turn it was asked", eventField(lastEvent("deal_session"), "turn"), "652")

	-- Nor is another Hot Seat player's.
	trade.ask(7, 44, "EQUALIZE", "trade", TURN)
	trade.ask(7, 41, "EQUALIZE", "trade", TURN)
	trade.close(7, 44, "answered")
	trade.sessions[41].asker = 2
	trade.askDeferred()
	check("an ask of another seat is not opened by this one", requestedFrom(before), "44")
	check("…and is gone", trade.sessions[41], nil)

	-- A rival that owes an answer holds the turn: no new talk beside that.
	trade.ask(7, 44, "EQUALIZE", "trade", TURN)
	trade.ask(7, 41, "EQUALIZE", "trade", TURN)
	trade.sessions[44] = nil
	trade.turnHold = { turn = TURN, target = 44, at = activeClock }
	before = #sessions.requested
	trade.askDeferred()
	check("the line waits while a closed talk is owed its answer", requestedFrom(before), "")
	trade.turnHold = nil
	trade.askDeferred()
	check("…and moves on after it", requestedFrom(before), "41")
	trade.close(7, 41, "test_line")

	-- The switch puts them all into the engine's queue at once, as before.
	TURN = 654
	CivvisControlConfig.DealTalksInLine = false
	before = #sessions.requested
	trade.ask(7, 44, "EQUALIZE", "trade", TURN)
	trade.ask(7, 41, "EQUALIZE", "trade", TURN)
	check("DealTalksInLine = false requests every talk at once", requestedFrom(before), "44,41")
	CivvisControlConfig.DealTalksInLine = nil
	trade.close(7, 44, "test_line")
	trade.close(7, 41, "test_line")

	-- An unanswered talk (`abandon`) and its `turnHold` give the next rival in
	-- line a fresh three seconds once the hold clears, instead of dropping it.
	TURN = 655
	local unansweredSave, standDownSave = trade.unanswered, CivvisControlConfig.DealSessionStandDown
	CivvisControlConfig.DealSessionStandDown = 99
	local holdState = fixture()
	trade.ask(7, 44, "EQUALIZE", "buy", TURN)
	trade.ask(7, 41, "EQUALIZE", "buy", TURN)
	activeClock = activeClock + 5
	trade.abandon(44, "expired")
	check("an abandoned unopened talk leaves three seconds for the next rival",
		trade.holdsEndTurn(TURN), true)
	before = #sessions.requested
	trade.askDeferred()
	check("…and the next rival in line opens", requestedFrom(before), "41")
	trade.close(7, 41, "test_abandon_unopened")

	TURN = 656
	trade.ask(7, 44, "EQUALIZE", "buy", TURN)
	trade.ask(7, 41, "EQUALIZE", "buy", TURN)
	onStatement(7, 44, { StatementType = "MAKE_DEAL", SessionID = 1440 })
	activeClock = activeClock + 2
	onClosed(1440)
	check("a sent talk closed unanswered starts turnHold", trade.turnHold ~= nil, true)
	activeClock = activeClock + 6
	check("the turn stays held during turnHold without expiring the line", trade.holdsEndTurn(TURN), true)
	check("…queued ask is still live behind turnHold", trade.sessions[41].end_turn_hold_expired, nil)
	onStatement(44, 7, { StatementType = "MAKE_DEAL", SessionID = 1441 })
	activeClock = activeClock + trade.OPENING_HOLD_SECONDS - 0.1
	check("after the rival speaks, the queued ask gets its own three seconds", trade.holdsEndTurn(TURN), true)
	before = #sessions.requested
	trade.askDeferred()
	check("…and opens once turnHold clears", requestedFrom(before), "41")
	trade.close(7, 41, "test_turnhold_line")

	-- Asks queued on later replan frames still let go together at 3 s when the
	-- first talk never opens, without cascading into a fresh RequestSession.
	TURN = 657
	before = #sessions.requested
	trade.ask(7, 44, "EQUALIZE", "buy", TURN)
	activeClock = activeClock + 1.0
	holdState.cleared = nil
	trade.ask(7, 41, "EQUALIZE", "buy", TURN)
	activeClock = activeClock + 2.1
	check("staggered asks let go as soon as the jammed first opening expires",
		trade.holdsEndTurn(TURN), false)
	trade.askDeferred()
	check("no second RequestSession fires into a jammed screen", requestedFrom(before), "44")
	check("the queued ask drops unasked and clears its outgoing draft",
		trade.sessions[41] == nil and holdState.cleared == DealDirection.OUTGOING, true)
	trade.close(7, 44, "test_staggered_jam")

	-- A dead rival or one CIVVIS went to war with leaves the line unasked.
	TURN = 658
	local warLine, warPlayer = fixture()
	Players[41] = { IsMajor = function() return true end, IsAlive = function() return false end }
	Players[42] = { IsMajor = function() return true end, IsAlive = function() return true end }
	Players[43] = { IsMajor = function() return true end, IsAlive = function() return true end }
	trade.ask(7, 44, "EQUALIZE", "buy", TURN)
	trade.ask(7, 41, "EQUALIZE", "buy", TURN)
	trade.ask(7, 42, "EQUALIZE", "buy", TURN)
	trade.ask(7, 43, "EQUALIZE", "buy", TURN)
	CivvisQueue.warRequests[42] = TURN
	trade.close(7, 44, "answered")
	before = #sessions.requested
	trade.askDeferred()
	check("dead and war-targeted rivals are skipped in line and the next peaceful rival opens",
		requestedFrom(before), "43")
	check("skipped rivals were dropped from sessions",
		trade.sessions[41] == nil and trade.sessions[42] == nil, true)
	CivvisQueue.warRequests[42] = nil
	trade.close(7, 43, "test_war_dead_skip")
	trade.unanswered, CivvisControlConfig.DealSessionStandDown = unansweredSave, standDownSave

	-- The alliance arm the same, and its marker goes back to the turn before.
	TURN = 611
	local lateAlly = fixture()
	CivvisK.allianceAsked = CivvisK.allianceAsked or {}
	trade.noteAskMarker("alliance", 32, 600)
	CivvisK.allianceAsked[32] = TURN
	trade.ask(7, 32, "PROPOSED", "alliance", TURN)
	activeClock = activeClock + 8.1
	check("the queued alliance opening stops holding the turn", trade.holdsEndTurn(TURN), false)
	-- The rival's statement can be the first one this context sees.
	onStatement(32, 7, { StatementType = "MAKE_DEAL", SessionID = 1405,
		StatementSubType = "NONE", ResponseType = DiplomacyResponseTypes.ACKNOWLEDGE })
	check("a late alliance puts no question", #lateAlly.sends, 0)
	check("a late alliance seen first from the rival closes at once", sessions.closed[#sessions.closed], 1405)
	check("…leaving no session", trade.sessions[32], nil)
	check("the alliance retry marker is the one before this ask", CivvisK.allianceAsked[32], 600)
	check("a marker is given back once", trade.restoreAskMarker("alliance", 32), false)

	-- The closer can hide the view before the acknowledgement arrives.
	TURN = 612
	trade.ask(7, 33, "PROPOSED", "alliance", TURN)
	activeClock = activeClock + 8.1
	check("a second queued alliance stops holding", trade.holdsEndTurn(TURN), false)
	onStatement(7, 33, { StatementType = "MAKE_DEAL", SessionID = 1406 })
	local unansweredBeforeHidden = trade.unanswered
	onClosed(1406)
	check("an unasked session closed under us is not an unanswered ask",
		trade.unanswered, unansweredBeforeHidden)
	check("…closes with the unasked reason", eventField(lastEvent("deal_session"), "why"),
		"opened_after_end_turn")
	check("…holds no turn", trade.turnHold, nil)
	check("…and leaves no session", trade.sessions[33], nil)

	-- A trade ask is closed too. On a computer whose sessions open slowly
	-- late trade asks hung 3 rival turns in 90, and none in 223 once closed
	-- (issue #9425). Its retry wait and its pending offer go with it.
	for at, order in ipairs({
		{ kind = "sell", subject = "34", verb = "RESOURCE_DYES=1", x = 60 },
		{ kind = "buy", subject = "34", verb = "OPEN_BORDERS", x = 90 },
	}) do
		local name = "a late " .. order.kind
		TURN = 613 + 10 * at
		trade.asked[34], trade.pending[34] = 590, nil
		local lateTrade, lateTrader = fixture()
		check(name .. " is ordered", applyOrder(lateTrader, 7, order, TURN), true)
		check(name .. " starts its retry wait", trade.asked[34], TURN)
		activeClock = activeClock + 8.1
		check(name .. " opening stops holding", trade.holdsEndTurn(TURN), false)
		local session = 1500 + at
		onStatement(7, 34, { StatementType = "MAKE_DEAL", SessionID = session })
		check(name .. " puts no question", #lateTrade.sends, 0)
		check(name .. " says why", eventField(lastEvent("deal_session"), "why"), "opened_after_end_turn")
		check(name .. " leaves no pending offer", trade.pending[34], nil)
		check(name .. " gives its retry wait back", trade.asked[34], 590)
		onStatement(34, 7, { StatementType = "MAKE_DEAL", SessionID = session,
			StatementSubType = "NONE", ResponseType = DiplomacyResponseTypes.ACKNOWLEDGE })
		check(name .. " closes on the acknowledgement", sessions.closed[#sessions.closed], session)
		check(name .. " leaves no session", trade.sessions[34], nil)
		check(name .. " holds no turn", trade.turnHold, nil)
		TURN = TURN + 1
		check(name .. " is asked again the next turn", applyOrder(lateTrader, 7, order, TURN), true)
		onStatement(7, 34, { StatementType = "MAKE_DEAL", SessionID = session + 50 })
		check(name .. " asked in time puts its question",
			lateTrade.sends[1] and lateTrade.sends[1][1], "equalize")
		trade.close(7, 34, "test_late_trade")
	end
	-- A luxury ask waits for the last luxury ask, so that marker goes back as well.
	trade.asked[34], trade.asked["luxury:34"] = 640, 640
	trade.pending[34] = { asked_before = 600, luxury_before = false, direction = "buy" }
	check("a luxury ask gives back", trade.restoreAskMarker("buy", 34), true)
	check("…the rival's marker", trade.asked[34], 600)
	check("…and the luxury's, which was never asked", trade.asked["luxury:34"], nil)
	trade.asked[34] = nil

	-- ── The counter after a refusal is waited for three seconds ──
	-- 406 counters came inside 0.62 s and 25 more inside 0.7 s; the one that
	-- had not come was waited for 30 seconds and its rival's turn hung all
	-- the same (civvis-20261115T104756Z t112).
	TURN = 614
	local slow = fixture()
	trade.ask(7, 35, "PROPOSED", "alliance", TURN)
	onStatement(7, 35, { StatementType = "MAKE_DEAL", SessionID = 1408 })
	activeClock = activeClock + 20
	onStatement(35, 7, { StatementType = "MAKE_DEAL", SessionID = 1408,
		DealAction = DealProposalAction.REJECTED })
	check("a refused alliance waits for its counter", trade.sessions[35].counter_wait ~= nil, true)
	check("the counter wait is three seconds", holds[#holds].seconds, 3)
	check("…and is the one constant", trade.COUNTER_HOLD_SECONDS, 3)
	activeClock = activeClock + 2
	check("the refusal restarts the reply window", trade.holdsEndTurn(TURN), true)
	onStatement(35, 7, { StatementType = "MAKE_DEAL", SessionID = 1408, StatementSubType = "POSITIVE" })
	check("a counter arriving inside the wait is refused",
		slow.sends[2] and slow.sends[2][1], "rejected")
	check("…and says how long it took", eventField(lastEvent("counter_answered"), "waited"), "2")
	check("…and the session closes", sessions.closed[#sessions.closed], 1408)
	TURN = 602
	trade.ask(7, 3, "EQUALIZE", "trade", TURN)
	TURN = 603
	check("an active session from another turn holds nothing", trade.holdsEndTurn(TURN), false)
	trade.close(7, 3, "test_old_turn")
	TURN = 604
	trade.ask(7, 3, "EQUALIZE", "trade", TURN)
	activeClock = activeClock - 1
	check("a backwards clock cannot leave an active hold", trade.holdsEndTurn(TURN), false)
	trade.close(7, 3, "test_clock")
	CivvisClock.now = function() return nil end
	TURN = 605
	trade.ask(7, 3, "EQUALIZE", "trade", TURN)
	check("an unreadable clock cannot leave an active hold", trade.holdsEndTurn(TURN), false)
	trade.close(7, 3, "test_no_clock")
	trade.sessions, trade.pending, trade.asked = saved.sessions, saved.pending, saved.asked
	trade.turnHold, trade.disabled, trade.unanswered = saved.hold, saved.disabled, saved.unanswered
	CivvisClock.now, TURN, endTurns = saved.now, saved.turn, saved.ends
end

-- ── A rival's session queued behind a dismissed screen is answered (G75 t133) ──
-- Our peace asks made 2 and 3 open their own sessions to us; 2's was refused,
-- 3's queued and opened behind a view the closer had already dismissed, so
-- nothing answered it and Civ un-readied every end turn for 3.5 minutes.
local realDiplomacy = DiplomacyManager
local open, answers = {}, {}
local stuck = false
local function closeIt(id)
	answers[#answers + 1] = "close:" .. id
	if not stuck then open[id] = nil end
end
DiplomacyManager = setmetatable({
	FindOpenSessionID = function(pid, other)
		for id, s in pairs(open) do
			if s.with == other and pid == 7 then return id end
		end
		return nil
	end,
	GetSessionInfo = function(id)
		local s = open[id]
		return s and { FromPlayer = s.from, ToPlayer = 7 } or nil
	end,
	IsSessionIDOpen = function(id) return open[id] ~= nil end,
	CloseSession = closeIt,
	AddResponse = function(id, pid, answer)
		answers[#answers + 1] = "respond:" .. id .. ":" .. answer
	end,
	HasQueuedSession = function() return false end,
}, { __index = realDiplomacy })
PlayerManager = { GetAliveMajorIDs = function() return { 7, 2, 3 } end }
local rejected = {}
local realDeals = DealManager
DealManager = setmetatable({
	SendWorkingDeal = function(action, pid, other) rejected[#rejected + 1] = action .. ":" .. other end,
}, { __index = realDeals })
local orphanDeals = DealManager
CivvisControlConfig.OrphanSessionSeconds = 10
local function orphan() return lastEvent("orphan_session_answered") end

TURN = 240
trade.sessions, trade.turnHold = {}, nil
open[971] = { with = 3, from = 3 }
queue.requestEndTurn(TURN)
check("the first end turn goes out", endTurns, 5)
clock = clock + 5
queue.requestEndTurn(TURN)
check("a session open 5 s into the end turn is left to the closer", #answers, 0)
clock = clock + 5.5
queue.requestEndTurn(TURN)
check("after OrphanSessionSeconds the rival's session is refused", rejected[1], "rejected:3")
check("…then closed, as OnRefuseDeal(true) does", answers[1], "close:971")
check("…and the session is gone", open[971], nil)
check("the event names the rival", eventField(orphan(), "target"), "3")
check("…how it was answered", eventField(orphan(), "how"), "refused")
check("…that we did not own it", eventField(orphan(), "owned"), "false")
check("…and that it closed", eventField(orphan(), "still_open"), "false")
clock = clock + 1
queue.requestEndTurn(TURN)
check("with nothing open, the end turn goes out again", #answers, 1)

-- A session that will not close escalates once per second, then gives up.
TURN = 250
stuck = true
open[972] = { with = 2, from = 2 }
queue.requestEndTurn(TURN)
clock = clock + 10.5
queue.requestEndTurn(TURN)
clock = clock + 0.5
queue.requestEndTurn(TURN)
check("the net checks at most once a second", #answers, 2)
clock = clock + 0.6
queue.requestEndTurn(TURN)
check("a session still open is answered NEGATIVE", answers[3], "respond:972:NEGATIVE")
clock = clock + 1.1
queue.requestEndTurn(TURN)
check("…then closed bare", answers[4], "close:972")
clock = clock + 1.1
queue.requestEndTurn(TURN)
check("…then given up on", #answers, 4)
check("…and said so", eventField(lastEvent("orphan_session_stuck"), "session"), "972")
clock = clock + 1.1
queue.requestEndTurn(TURN)
check("…once", #answers, 4)
stuck, open = false, {}

-- At a 2x debug timescale the UI clock runs twice as fast, and both windows
-- still wait REAL seconds (CivvisClock divides the scale out): the 30 s
-- answer hold and the 10 s orphan net each take twice as many UI seconds.
local realClock = rawget(_G, "CivvisClock")
realClock.setScale(2)
trade.disabled, trade.unanswered, trade.turnHold = false, 0, nil
trade.sessions, trade.pending, trade.asked = {}, {}, {}
TURN = 260
local slow, slowPlayer = fixture()
applyOrder(slowPlayer, 7, { kind = "sell", subject = "3", verb = "RESOURCE_DYES=1", x = 60 }, TURN)
onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 966 })
onClosed(966)
DealManager = orphanDeals
local endsBefore = endTurns
clock = clock + 50
queue.requestEndTurn(TURN)
check("at 2x, 50 UI seconds (25 real) still hold the turn", endTurns, endsBefore)
clock = clock + 12
queue.requestEndTurn(TURN)
check("…31 real seconds release it", endTurns, endsBefore + 1)
check("…as expired", eventField(lastEvent("deal_turn_hold"), "why"), "expired")
TURN = 262
open[973] = { with = 3, from = 3 }
local answersBefore = #answers
queue.requestEndTurn(TURN)
clock = clock + 15
queue.requestEndTurn(TURN)
check("at 2x, 15 UI seconds (7.5 real) leave the session to the closer", #answers, answersBefore)
clock = clock + 6
queue.requestEndTurn(TURN)
check("…10.5 real seconds answer it", answers[#answers], "close:973")
open = {}
-- Back to the plain UI clock the sections below stamp holds with.
realClock.scale, realClock.offset = 1, 0

-- A session we opened is closed (not refused) and our ledger is closed with it.
TURN = 260
trade.sessions = { [3] = { kind = "sell", action = "EQUALIZE", turn = TURN, sent = true } }
open[973] = { with = 3, from = 7 }
local rejectedBefore = #rejected
queue.requestEndTurn(TURN)
clock = clock + 10.5
queue.requestEndTurn(TURN)
check("our own session is not refused", #rejected, rejectedBefore)
check("…it is closed", answers[#answers], "close:973")
check("…the event says we owned it", eventField(orphan(), "owned"), "true")
check("…and the ledger closes it as orphaned", eventField(lastEvent("deal_session"), "why"), "orphaned")
check("…leaving no session behind", trade.sessions[3], nil)

-- The deliberate unanswered-deal hold is not second-guessed.
TURN = 270
open[974] = { with = 3, from = 3 }
trade.turnHold = { turn = TURN, target = 3, at = clock }
local answersBefore = #answers
queue.requestEndTurn(TURN)
clock = clock + 12
CivvisTrade.answerOrphanSessions(TURN)
check("inside a deal hold the session is left alone", #answers, answersBefore)
trade.turnHold, open = nil, {}

-- Windows v13 t94: the rival was temporarily local for End Turn. The
-- person's controller saw their session from the other side and refused it.
do
	TURN = 269
	open[996] = { with = 3, from = 3 }
	queue.requestEndTurn(TURN)
	clock = clock + 11
	local before, rejectedBefore = #answers, #rejected
	local saved = rawget(_G, "ExposedMembers")
	ExposedMembers = { CivvisSoloOpen = { person = 3, seat = 7, borrowed = true } }
	local solo = CivvisControlConfig.SoloSeat
	CivvisControlConfig.SoloSeat = true
	check("the rival still runs its own controller", trade.borrowedTurn(), false)
	CivvisControlConfig.SoloSeat = solo
	trade.answerOrphanSessions(TURN)
	check("the person's controller cannot close their rival's session", #answers, before)
	check("it cannot reject an offer for the borrowed rival", #rejected, rejectedBefore)
	ExposedMembers.CivvisSoloOpen = nil
	trade.answerOrphanSessions(TURN)
	check("the guard leaves the normal recovery available", #answers > before, true)
	ExposedMembers = saved
	open = {}
end

-- Three luxury offers at t106. The first was dismissed. Of the remaining
-- two, both were "open" but Civ delivered the higher player ID first.
do
	TURN = 271
	local queued = true
	DiplomacyManager.HasQueuedSession = function(pid) return pid == 7 and queued end
	local before, refused = #answers, #rejected
	open[975], open[976] = { with = 2, from = 2 }, { with = 3, from = 3 }
	queue.requestEndTurn(TURN)
	clock = clock + 10.5
	trade.answerOrphanSessions(TURN)
	check("a queued session is not ours to answer until its statement", #answers, before)
	onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 976 })
	onStatement(2, 1, { StatementType = "MAKE_DEAL", SessionID = 975 })
	onClosed(974)
	clock = clock + 1.1
	trade.answerOrphanSessions(TURN)
	check("only the delivered offer is refused", #rejected, refused + 1)
	check("its rival spoke ahead of the lower player ID", rejected[refused + 1], "rejected:3")
	check("the delivered session closes", answers[before + 1], "close:976")
	check("the queued offer is intact", open[975] ~= nil, true)
	onClosed(976)
	open[976] = { with = 3, from = 3 }
	clock = clock + 1.1
	trade.answerOrphanSessions(TURN)
	check("a reused ID is not proof of delivery", #answers, before + 1)
	open[976] = nil
	onStatement(2, 7, { StatementType = "MAKE_DEAL", SessionID = 975 })
	queued = false
	clock = clock + 1.1
	trade.answerOrphanSessions(TURN)
	check("the other offer gets its own refusal", rejected[refused + 2], "rejected:2")
	check("waiting did not spend a retry", eventField(orphan(), "try"), "1")
	check("both sessions closed in order", answers[before + 2], "close:975")
	onClosed(975)
end

DiplomacyManager, DealManager, PlayerManager = realDiplomacy, realDeals, nil
UI = nil  -- back to the stub for the sections below

local closerSrc = assert(io.open(here .. "/CivvisControlAutoClose.lua")):read("*a")
check("the closer listens for the session hold",
	closerSrc:find("LuaEvents.CivvisDealSession.Add(", 1, true) ~= nil, true)
check("the closer holds only the diplomacy views",
	closerSrc:find("local civvisDealView = NAME == \"DiplomacyActionView\" or NAME == \"DiplomacyDealView\";", 1, true) ~= nil, true)
check("the hold is bounded by the seconds it was given",
	closerSrc:find("dealHold = dealHold - dt;", 1, true) ~= nil, true)
check("an expired owned hold enters the force-close path",
	closerSrc:find("dealForceClose = true;", 1, true) ~= nil, true)
check("the owned hold can bypass an unfinished fade",
	closerSrc:find("if civvisDealView and not dealForceClose", 1, true) ~= nil, true)
check("a host-closed owned session keeps force-close latched",
	closerSrc:find("else\n\t\t\t\t\tdealHold = 0;\n\t\t\t\t\t-- CivvisTrade emits this event", 1, true) ~= nil, true)

-- ── A host close before the hold expires must still close the UI ──
-- The live t40 wedge happened in this ordering: the host closed the
-- Civvis-owned session before its four-second hold elapsed, the listener
-- cleared the hold, and `BlackFadeAnim:IsStopped()` stayed false forever.
-- Exercise the actual listener and update callback so a source-only check
-- cannot regress to the old `dealForceClose = false` behavior.
local oldGlobalMetatable = getmetatable(_G)
setmetatable(_G, nil)
local autoCloseConfig = CivvisControlConfig
autoCloseConfig.AnnouncementSeconds = 0.05
autoCloseConfig.DialogueSeconds = 0.05
autoCloseConfig.RunTag = "deal-session-autoclose-test"

local hidden = false
local update = nil
local sessionListener = nil
local closeCalls = 0
ContextPtr = {
	GetID = function() return "DiplomacyActionView" end,
	IsHidden = function() return hidden end,
	SetHide = function(_, value) hidden = value end,
	SetUpdate = function(_, callback) update = callback end,
}
Controls = {
	BlackFadeAnim = { IsStopped = function() return false end },
}
CloseFocusedState = function()
	closeCalls = closeCalls + 1
	hidden = true
end
LuaEvents = {
	CivvisDealSession = {
		Add = function(callback) sessionListener = callback end,
	},
}
Automation = { Log = function() end }
include = function() end

local autoCloseChunk, autoCloseErr = loadfile(here .. "/CivvisControlAutoClose.lua")
assert(autoCloseChunk, "could not load the autoclose shim: " .. tostring(autoCloseErr))
local autoCloseRan, autoCloseRuntimeErr = pcall(autoCloseChunk)
assert(autoCloseRan, "CivvisControlAutoClose.lua raised in deal-session test: " .. tostring(autoCloseRuntimeErr))
assert(type(sessionListener) == "function", "the autoclose shim did not register the deal listener")
assert(type(update) == "function", "the autoclose shim did not register an update callback")

-- The opening hold is still honored while the session is live.
sessionListener(4, true, 4)
update(0.05)
check("a live deal session does not close during its hold", closeCalls, 0)

-- The ask re-arms the hold with the answer window: a slow answer is not
-- closed out from under it when the opening hold's four seconds run out.
sessionListener(4, true, 30)
update(4.5)
check("an asked deal outlives the opening hold", closeCalls, 0)

-- The host closes it early. With the old listener this next update waits on
-- the never-stopping fade and leaves `closeCalls` at zero.
sessionListener(4, false, 0)
update(0.05)
check("an early host close enters the native close ladder", closeCalls, 1)
check("the early host close hides the action view", hidden, true)

-- At a 2x debug timescale the frame deltas run twice as fast, and the answer
-- hold still waits 30 REAL seconds: the closer divides each delta by the
-- scale the agent shares, and says which scale it read.
update(0.05)  -- a hidden frame resets the closer for the next show
ExposedMembers = { CivvisTimeScale = 2, CivvisClockAck = { scale = {}, at = {} } }
hidden = false
local closesAt2x = closeCalls
sessionListener(4, true, 30)
update(25); update(25)
check("at 2x, 50 frame seconds (25 real) keep the asked deal open", closeCalls, closesAt2x)
check("…and the closer acknowledges the scale it read",
	ExposedMembers.CivvisClockAck.scale.DiplomacyActionView, 2)
update(11)
update(0.05)
check("…31 real seconds end the hold", closeCalls, closesAt2x + 1)
-- A missing or nonsense scale reads as 1, and is acknowledged as 1, so the
-- agent sees the disagreement and reverts the timescale.
ExposedMembers = { CivvisTimeScale = "fast", CivvisClockAck = { scale = {}, at = {} } }
update(0.05)
check("a nonsense scale reads as 1", ExposedMembers.CivvisClockAck.scale.DiplomacyActionView, 1)
ExposedMembers = nil
update(0.05)
check("a missing shared table still ticks", type(update), "function")

-- A direct deal can also leave a live session on an otherwise blank action
-- view.  The ordinary close rung calls CloseSession, but Firaxis does not hide
-- the view as part of that API.  Exercise all ten native rungs: the first nine
-- are deliberately inert, while the session rung must prove it closed and
-- finish the same context without closing a replacement session.
local orphanHidden = false
local orphanUpdate = nil
local orphanCloseFocusedCalls = 0
local orphanCloseCalls = 0
local orphanSessionCloses = 0
local orphanSessionOpen = true
ContextPtr = {
	GetID = function() return "DiplomacyActionView" end,
	IsHidden = function() return orphanHidden end,
	SetHide = function(_, value) orphanHidden = value end,
	SetUpdate = function(_, callback) orphanUpdate = callback end,
}
Controls = {
	BlackFadeAnim = { IsStopped = function() return true end },
}
ms_ActiveSessionID = 77
ms_currentViewMode = -1
CloseFocusedState = function()
	orphanCloseFocusedCalls = orphanCloseFocusedCalls + 1
end
Close = function()
	orphanCloseCalls = orphanCloseCalls + 1
	orphanHidden = true
end
DiplomacyManager = {
	CloseSession = function(sessionID)
		check("the closer shuts only the captured session", sessionID, 77)
		orphanSessionCloses = orphanSessionCloses + 1
		orphanSessionOpen = false
	end,
	IsSessionIDOpen = function(sessionID)
		check("the closer verifies the captured session", sessionID, 77)
		return orphanSessionOpen
	end,
}
LuaEvents = {
	CivvisDealSession = {
		Add = function() end,
	},
}
local orphanChunk, orphanErr = loadfile(here .. "/CivvisControlAutoClose.lua")
assert(orphanChunk, "could not reload the autoclose shim: " .. tostring(orphanErr))
local orphanRan, orphanRuntimeErr = pcall(orphanChunk)
assert(orphanRan, "CivvisControlAutoClose.lua raised in orphan-session test: " .. tostring(orphanRuntimeErr))
assert(type(orphanUpdate) == "function", "the orphan-session closer has no update callback")
for rung = 1, 10 do
	orphanUpdate(rung == 1 and 0.05 or 30.01)
end
check("the first nine rungs leave the blank session visible", orphanCloseFocusedCalls, 6)
check("the verified session is closed once", orphanSessionCloses, 1)
check("a closed blank session finishes its action view", orphanCloseCalls, 1)
check("the session finalizer hides the action view", orphanHidden, true)

setmetatable(_G, oldGlobalMetatable)

if failures > 0 then
	realPrint(string.format("%d failure(s)", failures))
	os.exit(1)
end
realPrint("all deal session checks passed")
