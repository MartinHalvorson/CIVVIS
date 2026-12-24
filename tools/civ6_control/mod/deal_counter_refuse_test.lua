-- Offline regression for `DealCounterRefuse` (opt-in): when a refused (REJECTED)
-- peace or alliance ask's counter hold runs out with the refusal left on the
-- deal screen, the agent declines it with REJECTED and lets the game close the
-- session, instead of the closer's bare close. Live 2026-11-15..16: of 68 such
-- asks closed `counter_not_sent`, the 59 that did not hang all showed the
-- refusal as conversation (`MAKE_DEAL, AI_REFUSE_DEAL`, answered CHOICE_EXIT),
-- and all 9 that hung had no dialogue and the deal screen up. This pins:
--   * the default and the 59 dialogue-path cases are untouched (nothing is
--     sent, the hold is not re-armed, the close is `counter_not_sent`);
--   * ADJUSTED answers, trade sessions and a conversation panel that is
--     showing are untouched;
--   * the target case sends REJECTED once, re-arms the hold before the send,
--     and closes `rejected_working_deal` with `closer` game or ladder;
--   * a counter processed after our REJECTED is refused (`after_refusal`),
--     and the echo of our own refusal is not taken for it;
--   * the closer (CivvisControlAutoClose.lua) hands an expired hold to the
--     agent only under the switch, and keeps holding when the agent re-arms.
-- Agent harness copied from deal_ask_on_tick_test.lua.
--
-- Run: lua5.1 tools/civ6_control/mod/deal_counter_refuse_test.lua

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
	DealSessions = true, DealSessionHoldSeconds = 4, DealSessionStandDown = 3,
	VictoryLane = "diplomatic" }
local cfg = CivvisControlConfig

local events = {}
local realPrint = print
print = function(line)
	if type(line) == "string" and (line:find('"kind":"deal_', 1, true)
			or line:find('"kind":"alliance_', 1, true)
			or line:find('"kind":"peace_', 1, true)
			or line:find('"kind":"counter_', 1, true)) then
		events[#events + 1] = line
	end
end

-- LuaEvents: record the holds the agent sets, and the listeners it adds.
local holds, listeners = {}, {}
LuaEvents = setmetatable({}, { __index = function(t, name)
	local event = setmetatable({
		Add = function(fn) listeners[name] = fn end,
		Remove = function() end,
	}, { __call = function(_, a, b, c)
		if name == "CivvisDealSession" then
			holds[#holds + 1] = { subject = a, open = b, seconds = c }
		end
	end })
	rawset(t, name, event)
	return event
end })

DealDirection = { OUTGOING = "outgoing", INCOMING = "incoming" }
DealItemTypes = { RESOURCES = "resources", FAVOR = "favor", GOLD = "gold", AGREEMENTS = "agreements", GREATWORK = "greatwork", CITIES = "cities" }
DealAgreementTypes = { MAKE_PEACE = "make_peace", OPEN_BORDERS = "open_borders", ALLIANCE = "alliance" }
DealProposalAction = {
	PENDING = "pending", PROPOSED = "proposed", ACCEPTED = "accepted", REJECTED = "rejected",
	ADJUSTED = "adjusted", EQUALIZE = "equalize", EQUALIZE_FAILED = "equalize_failed",
}
GameInfo = {
	Resources = setmetatable({}, { __index = function() return nil end }),
	Resource_Consumption = {},
	GreatWorks = {},
	DiplomaticStates = {
		[0] = { StateType = "DIPLO_STATE_FRIENDLY" },
		[1] = { StateType = "DIPLO_STATE_DECLARED_FRIEND" },
		[2] = { StateType = "DIPLO_STATE_UNFRIENDLY" },
	},
}
DB = { MakeHash = function(name) return name end }
local TURN = 50
Game = {
	GetLocalPlayer = function() return 7 end,
	GetCurrentGameTurn = function() return TURN end,
}

local sessions = { closed = {}, open = {} }
DiplomacyResponseTypes = { INITIAL = 0, ACKNOWLEDGE = 1 }
DiplomacyManager = {
	GetKeyName = function(key) return key end,
	FindOpenSessionID = function() return nil end,
	HasQueuedSession = function() return true end,
	RequestSession = function() end,
	CloseSession = function(id) sessions.closed[#sessions.closed + 1] = id end,
	IsSessionIDOpen = function(id) return sessions.open[id] ~= false end,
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
local function eventField(line, key)
	if line == nil then return nil end
	local quoted = line:match('"' .. key .. '":"([^"]*)"')
	if quoted ~= nil then return quoted end
	return line:match('"' .. key .. '":([^,}]*)')
end
local function phases(phase)
	local n = 0
	for _, line in ipairs(events) do
		if line:find('"phase":"' .. phase .. '"', 1, true) then n = n + 1 end
	end
	return n
end

-- One rival's deal manager (`opts.onSend` sees every SendWorkingDeal).
local function fixture(opts)
	opts = opts or {}
	local state = { sends = {}, atWar = opts.atWar or false }
	local outgoing = {}
	function outgoing:AddItemOfType(kind, owner)
		local item = { kind = kind, owner = owner }
		function item:SetValueType(v) self.valueType = v end
		function item:SetSubType(v) self.subType = v end
		function item:GetSubType() return self.subType end
		function item:SetDuration(v) self.duration = v end
		function item:SetAmount(v) self.amount = v end
		function item:SetLocked(v) self.locked = v end
		function item:GetMaxAmount() return 999 end
		function item:IsValid() return true end
		function item:GetID() return 1 end
		return item
	end
	function outgoing:Validate() end
	function outgoing:IsValid() return true end
	function outgoing:RemoveItemByID() end
	DealManager = {
		HasPendingDeal = function() return false end,
		ClearWorkingDeal = function() end,
		GetWorkingDeal = function() return outgoing end,
		GetPossibleDealItems = function() return {} end,
		CopyIncomingToOutgoingWorkingDeal = function() end,
		AreWorkingDealsEqual = function() return true end,
		SendWorkingDeal = function(action, pid, subject)
			state.sends[#state.sends + 1] = { action = action, subject = subject, holds = #holds }
			if opts.onSend ~= nil then opts.onSend(action) end
		end,
	}
	local player = {
		GetDiplomacy = function()
			return {
				HasMet = function() return true end,
				IsAtWarWith = function() return state.atWar end,
				HasOpenBordersFrom = function() return false end,
				GetAllianceType = function() return -1 end,
				IsDiplomaticActionValid = function() return true end,
			}
		end,
		GetTreasury = function() return { GetGoldBalance = function() return 400 end } end,
		GetCulture = function() return {
			GetTouristsTo = function() return 0 end,
			GetStaycationers = function() return 0 end,
		} end,
	}
	Players = setmetatable({ [7] = player }, {
		__index = function() return {
			IsMajor = function() return true end,
			GetDiplomaticAI = function() return {
				GetDiplomaticStateIndex = function() return 1 end,
			} end,
			GetCulture = function() return {
				GetTouristsTo = function() return 0 end,
				GetStaycationers = function() return 0 end,
			} end,
		} end,
	})
	return state, player
end

-- An alliance (or, with `peace`, a peace) ask to `subject` answered `verdict`.
local function refused(subject, sessionID, verdict, peace, opts)
	TURN = TURN + 1
	local state, player = fixture(opts or { atWar = peace })
	if peace then
		applyOrder(player, 7, { kind = "peace", subject = tostring(subject) }, TURN)
	else
		applyOrder(player, 7, { kind = "alliance", subject = tostring(subject),
			verb = "ALLIANCE_RESEARCH" }, TURN)
	end
	onStatement(7, subject, { StatementType = "MAKE_DEAL", SessionID = sessionID })
	check("ask " .. subject .. " is put", state.sends[1] and state.sends[1].action, "proposed")
	onStatement(subject, 7, { StatementType = "MAKE_DEAL", SessionID = sessionID,
		StatementSubType = "AI_REFUSE_DEAL", DealAction = verdict or DealProposalAction.REJECTED })
	check("ask " .. subject .. " waits for its counter",
		eventField(lastEvent("deal_session"), "phase"), "counter_wait")
	return state
end
local expired = function(screen, subject, dealUp)
	return listeners.CivvisDealHoldExpired(screen, subject, dealUp)
end

check("the closer's hold expiry reaches the agent", type(listeners.CivvisDealHoldExpired), "function")
check("the closer's dialogue reaches the agent", type(listeners.CivvisDealDialogue), "function")

-- ── Off (the default): an expired hold changes nothing ──
local off = refused(3, 900)
local holdsBefore = #holds
expired("DiplomacyDealView", 3, true)
expired("DiplomacyActionView", 3, true)
check("off: nothing more is sent", #off.sends, 1)
check("off: the hold is not re-armed", #holds, holdsBefore)
trade.settleRefused()
check("off: the backstop does nothing", trade.sessions[3] ~= nil, true)
onClosed(900)
check("off: the close is counter_not_sent", eventField(lastEvent("deal_session"), "why"), "counter_not_sent")

cfg.DealCounterRefuse = true

-- ── On, the dialogue path (the 59 that did not hang): untouched ──
local talk = refused(4, 901)
listeners.CivvisDealDialogue(4, "MAKE_DEAL", "AI_REFUSE_DEAL")
holdsBefore = #holds
expired("DiplomacyActionView", 4, false)
expired("DiplomacyDealView", 4, true)
check("dialogue: nothing more is sent", #talk.sends, 1)
check("dialogue: the hold is not re-armed", #holds, holdsBefore)
check("dialogue: no refusal in the ledger", phases("refusing"), 0)
onClosed(901)
check("dialogue: the close is counter_not_sent", eventField(lastEvent("deal_session"), "why"), "counter_not_sent")
-- The dialogue can land before our handler reads the verdict.
TURN = TURN + 1
local early, earlyPlayer = fixture()
applyOrder(earlyPlayer, 7, { kind = "alliance", subject = "10", verb = "ALLIANCE_RESEARCH" }, TURN)
onStatement(7, 10, { StatementType = "MAKE_DEAL", SessionID = 902 })
listeners.CivvisDealDialogue(10, "MAKE_DEAL", "AI_REFUSE_DEAL")
onStatement(10, 7, { StatementType = "MAKE_DEAL", SessionID = 902,
	StatementSubType = "AI_REFUSE_DEAL", DealAction = DealProposalAction.REJECTED })
expired("DiplomacyDealView", 10, true)
check("dialogue first: nothing more is sent", #early.sends, 1)
onClosed(902)
check("dialogue first: counter_not_sent", eventField(lastEvent("deal_session"), "why"), "counter_not_sent")
-- The opening's own conversation statement is not a refusal dialogue.
local opening = refused(11, 903)
listeners.CivvisDealDialogue(11, "MAKE_DEAL", "NONE")
holdsBefore = #holds
-- ...but a conversation panel that is showing is not the deal screen.
expired("DiplomacyActionView", 11, false)
check("conversation showing: nothing more is sent", #opening.sends, 1)
check("conversation showing: the hold is not re-armed", #holds, holdsBefore)
onClosed(903)
check("conversation showing: counter_not_sent", eventField(lastEvent("deal_session"), "why"), "counter_not_sent")

-- ── On, an ADJUSTED answer: untouched ──
local adjusted = refused(12, 904, DealProposalAction.ADJUSTED)
expired("DiplomacyDealView", 12, true)
check("adjusted: nothing more is sent", #adjusted.sends, 1)
onClosed(904)
check("adjusted: counter_not_sent", eventField(lastEvent("deal_session"), "why"), "counter_not_sent")

-- ── On, a trade session in a counter wait: untouched ──
trade.sessions[13] = { kind = "sell", sent = true, sessionID = 905,
	counter_wait = { turn = TURN, refusal = DealProposalAction.REJECTED } }
local sendsBefore = 0
DealManager.SendWorkingDeal = function() sendsBefore = sendsBefore + 1 end
expired("DiplomacyDealView", 13, true)
check("trade: nothing is sent", sendsBefore, 0)
trade.close(7, 13, "test_trade", true)

-- ── On, the hang shape: REJECTED, no dialogue, deal screen up ──
local left = refused(5, 906)
holdsBefore = #holds
expired("DiplomacyDealView", 5, true)
check("left: REJECTED is sent", left.sends[2] and left.sends[2].action, "rejected")
check("left: ...to that rival", left.sends[2] and left.sends[2].subject, 5)
check("left: ...once", #left.sends, 2)
check("left: the hold is re-armed before the send", left.sends[2] and left.sends[2].holds, holdsBefore + 1)
check("left: ...for the grace", holds[holdsBefore + 1].seconds, 2)
check("left: ...as open", holds[holdsBefore + 1].open, true)
check("left: the ledger says refusing", eventField(lastEvent("deal_session"), "phase"), "refusing")
check("left: ...from the deal view", eventField(lastEvent("deal_session"), "screen"), "DiplomacyDealView")
check("left: the session stays registered for its counter", trade.sessions[5] ~= nil, true)
local closedBefore = #sessions.closed
onClosed(906)
check("left: the game's close is rejected_working_deal",
	eventField(lastEvent("deal_session"), "why"), "rejected_working_deal")
check("left: ...closed by the game", eventField(lastEvent("deal_session"), "closer"), "game")
check("left: no second CloseSession of ours", #sessions.closed, closedBefore)
check("left: the hold is released", holds[#holds].open, false)
check("left: the session is forgotten", trade.sessions[5], nil)
check("left: it is not an unanswered ask", trade.turnHold, nil)

-- The action view's expiry acts the same when its conversation panel is hidden
-- or unreadable, and peace is handled like an alliance.
local peace = refused(14, 907, nil, true)
expired("DiplomacyActionView", 14, nil)
check("peace, unreadable panel: REJECTED is sent", peace.sends[2] and peace.sends[2].action, "rejected")
onClosed(907)
check("peace: rejected_working_deal", eventField(lastEvent("deal_session"), "why"), "rejected_working_deal")

-- ── A counter processed after our REJECTED is refused like any other ──
local late = refused(6, 908)
expired("DiplomacyDealView", 6, true)
onStatement(6, 7, { StatementType = "MAKE_DEAL", SessionID = 908,
	StatementSubType = "HUMAN_REFUSE_DEAL" })
check("echo: our own refusal echoed is not the counter", #late.sends, 2)
check("echo: ...and is in the ledger", eventField(lastEvent("counter_wait"), "reason"), "refusal_echo")
check("echo: the session still waits", trade.sessions[6] ~= nil, true)
onStatement(6, 7, { StatementType = "MAKE_DEAL", SessionID = 908, StatementSubType = "POSITIVE" })
check("late counter: refused", late.sends[3] and late.sends[3].action, "rejected")
check("late counter: counter_answered after the refusal",
	eventField(lastEvent("counter_answered"), "after_refusal"), "true")
check("late counter: closed by us", sessions.closed[#sessions.closed], 908)
check("late counter: the close says counter_answered",
	eventField(lastEvent("deal_session"), "why"), "counter_answered")

-- ── The grace runs out: the ordinary closer takes it ──
local slow = refused(8, 909)
expired("DiplomacyDealView", 8, true)
holdsBefore = #holds
expired("DiplomacyDealView", 8, true)
expired("DiplomacyActionView", 8, true)
check("grace out: nothing more is sent", #slow.sends, 2)
check("grace out: the hold is not re-armed again", #holds, holdsBefore)
onClosed(909)
check("grace out: rejected_working_deal", eventField(lastEvent("deal_session"), "why"), "rejected_working_deal")
check("grace out: ...closed by the closer", eventField(lastEvent("deal_session"), "closer"), "ladder")

-- ── The send throws: the screen goes straight back to the closer ──
local broken = refused(9, 910, nil, false, { onSend = function(action)
	if action == DealProposalAction.REJECTED then error("no deal manager") end
end })
expired("DiplomacyDealView", 9, true)
check("throw: the ledger says refuse_failed", eventField(lastEvent("deal_session"), "phase"), "refuse_failed")
check("throw: the hold is released to the closer", holds[#holds].seconds, 0)
holdsBefore = #holds
expired("DiplomacyDealView", 9, true)
check("throw: it is not tried again", #holds, holdsBefore)
onClosed(910)
check("throw: the close is counter_not_sent", eventField(lastEvent("deal_session"), "why"), "counter_not_sent")

-- ── A close that never reaches us is settled from the tick ──
refused(15, 911)
expired("DiplomacyDealView", 15, true)
trade.settleRefused()
check("backstop: an open session is left alone", trade.sessions[15] ~= nil, true)
sessions.open[911] = false
trade.settleRefused()
check("backstop: a closed one is settled", trade.sessions[15], nil)
check("backstop: rejected_working_deal", eventField(lastEvent("deal_session"), "why"), "rejected_working_deal")

-- An unanswered proposal still has its original session. The old withdrawal
-- path waited for its close and sent REJECTED into a new session instead.
do
	local now, other, sid = 100, 24, 1000
	local readClock = CivvisClock.now
	CivvisClock.now = function() return now end
	cfg.DealAskOnTick = true
	cfg.UnansweredProposalWithdraw = true
	local function silent(kind, opts)
		TURN, sid, now = TURN + 1, sid + 1, now + 50
		local state = fixture(opts or { atWar = kind == "peace" })
		state.open = sid
		state.pending = false
		state.human = false
		state.initiator = 7
		state.incoming, state.outgoing = 2, 2
		Players[other] = { IsHuman = function() return state.human end }
		DiplomacyManager.FindOpenSessionID = function() return state.open end
		DiplomacyManager.GetSessionInfo = function() return { FromPlayer = state.initiator } end
		DealManager.HasPendingDeal = function() return state.pending end
		DealManager.GetWorkingDeal = function(direction)
			return { GetItemCount = function() return state[direction] end }
		end
		trade.ask(7, other, "PROPOSED", kind, TURN)
		onStatement(7, other, { StatementType = "MAKE_DEAL", SessionID = sid })
		trade.askDeferred()
		assert(#state.sends == 1 and state.sends[1].action == "proposed")
		return state, trade.sessions[other]
	end
	local state = silent("peace")
	now = now + 1.99
	trade.settleRefused()
	check("silent peace preserves the normal answer window", #state.sends, 1)
	now = now + 0.02
	trade.settleRefused()
	check("silent peace withdraws in its own session", state.sends[2] and state.sends[2].action, "rejected")
	check("silent peace waits for the game to close", holds[#holds].seconds, 2)
	check("the withdrawal records the missing verdict", eventField(lastEvent("deal_session"), "unanswered"), "true")
	trade.settleRefused()
	onStatement(other, 7, { StatementType = "MAKE_DEAL", SessionID = sid,
		StatementSubType = "AI_REFUSE_DEAL", DealAction = DealProposalAction.REJECTED })
	onStatement(other, 7, { StatementType = "MAKE_DEAL", SessionID = sid,
		DealAction = DealProposalAction.ACCEPTED })
	check("a late verdict cannot submit or repeat the withdrawal", #state.sends, 2)
	onClosed(sid)
	check("a silent close clears ownership", trade.sessions[other], nil)
	check("a silent close creates no post-close hold", trade.turnHold, nil)
	check("the next tick cannot reopen the session", trade.holdsEndTurn(TURN), false)
	check("there was one withdrawal", #state.sends, 2)

	state = silent("alliance", { onSend = function(action)
		if action == "rejected" then onClosed(sid) end
	end })
	now = now + 4
	trade.settleRefused()
	check("silent alliance withdraws", #state.sends, 2)
	check("synchronous close wins over the grace", holds[#holds].open, false)
	check("synchronous close releases the session", trade.sessions[other], nil)

	state = silent("peace")
	now = now + 5
	trade.settleRefused()
	state.pending = true
	onStatement(other, 7, { StatementType = "MAKE_DEAL", SessionID = sid,
		StatementSubType = "POSITIVE", DealAction = DealProposalAction.ADJUSTED })
	check("a late counter waits while the engine has a deal pending", #state.sends, 2)
	state.pending = false
	onStatement(other, 7, { StatementType = "MAKE_DEAL", SessionID = sid,
		StatementSubType = "POSITIVE", DealAction = DealProposalAction.ADJUSTED })
	check("a genuine following counter is refused", state.sends[3] and state.sends[3].action, "rejected")
	check("the counter closes normally", trade.sessions[other], nil)

	state = silent("peace")
	state.pending = true
	now = now + 4
	trade.settleRefused()
	check("an engine-pending package is never touched", #state.sends, 1)
	state.pending = false
	now = now + 0.25
	trade.settleRefused()
	check("the next safe tick can withdraw", #state.sends, 2)
	onClosed(sid)

	state = silent("peace")
	now = now + 1
	onStatement(other, 7, { StatementType = "MAKE_DEAL", SessionID = sid,
		StatementSubType = "AI_ACCEPT_DEAL", DealAction = DealProposalAction.ACCEPTED })
	now = now + 4
	trade.settleRefused()
	check("a timely acceptance keeps the host confirmation path", state.sends[2] and state.sends[2].action, "accepted")
	check("no withdrawal after an acceptance", #state.sends, 2)
	state.atWar = false
	trade.pollPeace()
	check("the host's peace ends the session", trade.sessions[other], nil)

	local function missingCounter()
		local trial, session = silent("peace")
		now = now + 0.47
		onStatement(other, 7, { StatementType = "MAKE_DEAL", SessionID = sid,
			StatementSubType = "AI_REFUSE_DEAL", DealAction = DealProposalAction.REJECTED })
		trial.incoming, trial.outgoing = 3, 3
		return trial, session
	end
	state = missingCounter()
	now = now + 1.99
	trade.settleRefused()
	check("refusal restarts the counter window", #state.sends, 1)
	now = now + 0.02
	trade.settleRefused()
	check("a changed package without a counter statement is declined", state.sends[2] and state.sends[2].action, "rejected")
	check("the changed package has its own trace", eventField(lastEvent("deal_session"), "screen"), "changed_package")
	trade.settleRefused()
	onStatement(other, 7, { StatementType = "MAKE_DEAL", SessionID = sid,
		StatementSubType = "AI_REFUSE_DEAL", DealAction = DealProposalAction.REJECTED })
	check("a repeated tick and refusal echo cannot answer twice", #state.sends, 2)
	onClosed(sid)
	check("the changed package releases ownership", trade.sessions[other], nil)

	for _, case in ipairs({
		{ "unchanged terms", function(s) s.outgoing, s.incoming = 2, 2 end },
		{ "one copy", function(s) s.outgoing = 2 end },
		{ "different terms", function() DealManager.AreWorkingDealsEqual = function() return false end end },
		{ "unreadable copies", function() DealManager.AreWorkingDealsEqual = nil end },
		{ "not white peace", function(_, s) s.asked_items = 3 end },
		{ "unknown ask", function(_, s) s.asked_items = nil end },
		{ "counter arriving", function(_, s) s.counter_wait.answering = true end },
		{ "adjusted", function(_, s) s.counter_wait.refusal = DealProposalAction.ADJUSTED end },
		{ "dialogue", function(_, s) s.refusal_dialogue = true end },
		{ "pending", function(s) s.pending = true end },
		{ "treaty pending", function(_, s) s.peace_pending = {} end },
		{ "other session", function(s) s.open = sid + 1 end },
		{ "peace", function(s) s.atWar = false end },
		{ "human", function(s) s.human = true end },
		{ "expired", function(_, s) s.end_turn_hold_expired = true end },
	}) do
		local trial, session = missingCounter()
		case[2](trial, session)
		now = now + 2.4
		trade.settleRefused()
		check("changed package guard " .. case[1], #trial.sends, 1)
		trade.sessions[other] = nil
	end

	for _, case in ipairs({
		{ "off", function() cfg.UnansweredProposalWithdraw = false end },
		{ "counter handling off", function() cfg.DealCounterRefuse = false end },
		{ "hotseat", function() cfg.Hotseat = true end },
		{ "human", function(s) s.human = true end },
		{ "unknown player", function(s) s.human = nil end },
		{ "unknown pending state", function(s) s.pending = nil end },
		{ "session changed", function(s) s.open = sid + 1 end },
		{ "session closed", function() sessions.open[sid] = false end },
		{ "other initiator", function(s) s.initiator = other end },
		{ "no incoming package", function(s) s.incoming = 0 end },
		{ "no outgoing package", function(s) s.outgoing = 0 end },
		{ "war ended", function(s) s.atWar = false end },
		{ "turn changed", function() TURN = TURN + 1 end },
		{ "answer received", function(_, session) session.counter_wait = {} end },
		{ "treaty pending", function(_, session) session.peace_pending = {} end },
		{ "adjustment", function(_, session) session.peace_adjusted = true end },
		{ "dialogue", function(_, session) session.refusal_dialogue = true end },
		{ "trade", function(_, session) session.kind = "buy" end },
		{ "unsent", function(_, session) session.sent = false end },
		{ "expired", function(_, session) session.end_turn_hold_expired = true end },
		{ "clock missing", function(_, session) session.reply_at = nil end },
	}) do
		local trial, session = silent("peace")
		case[2](trial, session)
		now = now + 5
		trade.settleRefused()
		check("silent guard " .. case[1], #trial.sends, 1)
		trade.sessions[other] = nil
		cfg.Hotseat, cfg.UnansweredProposalWithdraw, cfg.DealCounterRefuse = false, true, true
	end

	state = silent("peace", { atWar = true, onSend = function(action)
		if action == "rejected" then error("host refused") end
	end })
	now = now + 4
	trade.settleRefused()
	trade.settleRefused()
	check("a thrown withdrawal does not loop", #state.sends, 2)
	check("a thrown withdrawal is not a received verdict", trade.sessions[other].counter_wait, nil)
	trade.sessions[other] = nil
	CivvisClock.now = readClock
	cfg.DealAskOnTick, cfg.UnansweredProposalWithdraw = nil, nil
end

-- A rival's price for the peace we asked for: paid when it is affordable
-- Gold, Favor, resources, great works or towns of ours it already holds;
-- refused for anything else.
do
	local other, sid = 30, 1400
	local TOWN = 327684
	local function item(from, kind, duration, amount, subtype)
		return {
			GetFromPlayerID = function() return from end,
			GetType = function() return kind end,
			GetSubType = function() return subtype or "make_peace" end,
			GetDuration = function() return duration end,
			GetAmount = function() return amount end,
			GetValueType = function() return amount end,
		}
	end
	local function lump(amount) return item(7, "gold", 0, amount) end
	local function rate(amount) return item(7, "gold", 30, amount) end
	local function town(subtype) return item(7, "cities", 0, TOWN, subtype or 1) end
	local function favor(amount) return item(7, "favor", 0, amount) end
	local function good(kind, duration, amount) return item(7, kind, duration, amount) end
	-- `price` builds the rival's package beyond mutual peace, `ours` our copy.
	local function ask(price, opts)
		opts = opts or {}
		other, sid, TURN = other + 1, sid + 1, TURN + 1
		local state, player = fixture({ atWar = true, onSend = opts.onSend })
		CivvisApplyOrder(player, 7, { kind = "peace", verb = "MAKE_PEACE",
			subject = tostring(other), x = 0, y = 0 }, TURN)
		onStatement(7, other, { StatementType = "MAKE_DEAL", SessionID = sid })
		assert(state.sends[1].action == "proposed")
		local function package(extra, valid)
			local list, checked = { item(7, "agreements", 0), item(other, "agreements", 0) }, false
			for _, entry in ipairs(extra) do list[#list + 1] = entry end
			return {
				GetItemCount = function() return #list + (opts.hidden or 0) end,
				Validate = function() checked = true end,
				IsValid = function() return checked and valid end,
				Items = function()
					local i = 0
					return function() i = i + 1 return list[i] end
				end,
			}
		end
		local incoming = package(price(), true)
		local outgoing = package((opts.ours or price)(), not opts.invalid)
		local holder = opts.holder or other
		Players[other] = {
			IsHuman = function() return opts.human or false end,
			IsMajor = function() return true end,
			GetCities = function()
				return { FindID = function(_, id)
					return id == TOWN and not opts.gone and {
						GetOriginalOwner = function() return opts.founder or 7 end,
						GetOwner = function() return holder end,
						IsOriginalCapital = function() return opts.capital or false end,
					} or nil
				end }
			end,
		}
		player.GetTreasury = function()
			return {
				GetGoldBalance = function() return opts.balance or 86 end,
				GetGoldYield = function() return 18 + (opts.net or 9) end,
				GetTotalMaintenance = function() return 18 end,
			}
		end
		DiplomacyManager.FindOpenSessionID = function() return opts.otherSession or sid end
		DiplomacyManager.GetSessionInfo = function() return { FromPlayer = opts.initiator or 7 } end
		DealManager.HasPendingDeal = function() return opts.pending or false end
		DealManager.AreWorkingDealsEqual = function() return not opts.different end
		DealManager.GetWorkingDeal = function(direction)
			return direction == "incoming" and incoming or outgoing
		end
		if opts.refusedFirst then
			onStatement(other, 7, { StatementType = "MAKE_DEAL", SessionID = sid,
				StatementSubType = "AI_REFUSE_DEAL", DealAction = "rejected" })
			assert(trade.sessions[other].counter_wait)
		end
		if opts.before then opts.before(trade.sessions[other], state) end
		local function counter()
			onStatement(other, 7, { StatementType = "MAKE_DEAL", SessionID = sid,
				StatementSubType = opts.statement or "POSITIVE", DealAction = "adjusted" })
		end
		counter()
		return state, counter
	end

	-- 20261216T184711Z t41: one Gold and five a turn, against 86 and +9.7.
	local paid, again = ask(function() return { lump(1), rate(5) } end)
	check("the first counter is paid", paid.sends[2].action, "accepted")
	check("the ledger has the lump sum", eventField(lastEvent("peace_counter"), "gold"), "1")
	check("the ledger has the rate", eventField(lastEvent("peace_counter"), "gold_per_turn"), "5")
	check("a submitted agreement stays pending", trade.sessions[other].peace_pending.turn, TURN)
	again()
	check("a duplicate counter gets no second answer", #paid.sends, 2)
	paid.atWar = false
	trade.pollPeace()
	check("peace is confirmed from host diplomacy", eventField(lastEvent("peace_result"), "enacted"), "true")
	check("the confirmed session closes", trade.sessions[other], nil)

	local immediate = ask(function() return { rate(4) } end, { onSend = function(action)
		if action == "accepted" then
			onStatement(other, 7, { StatementType = "MAKE_DEAL", SessionID = sid, DealAction = "accepted" })
		end
	end })
	check("an immediate echo is owned", #immediate.sends, 2)
	TURN = TURN + 1
	trade.pollPeace()
	check("still at war is not a treaty", eventField(lastEvent("peace_result"), "enacted"), "false")

	for _, case in ipairs({
		{ "a price after a refusal", function() return { rate(4) } end, { refusedFirst = true } },
		-- 20261216T221215Z t88: the town alone, while losing 5.9 Gold a turn.
		{ "a town already lost, at a deficit", function() return { town() } end, { balance = 6, net = -6 } },
		{ "the town and some Gold", function() return { town(), lump(18), rate(1) } end, { balance = 21, net = 1 } },
		{ "a lump sum at a deficit", function() return { lump(36) } end, { balance = 238, net = -10 } },
		{ "whatever the rival adds", function() return { rate(5), item(other, "favor", 0, 11) } end },
		{ "the largest price", function() return { rate(10) } end, { net = 40 } },
		-- 20261220T083418Z t60, Deity: 21 Favor, and the rival added Gold.
		{ "Favor", function() return { favor(21), item(other, "gold", 0, 60) } end },
		{ "the largest Favor", function() return { favor(100) } end },
		-- 20261222T113401Z t75, Deity: 10 Horses, and the rival added Niter and Gold.
		{ "a strategic resource", function() return { good("resources", 0, 10) } end },
		{ "a luxury for thirty turns", function() return { good("resources", 30, 1) } end },
		-- A great work's item answers no amount.
		{ "a great work", function() return { good("greatwork", nil, nil) } end },
		-- 20261221T010720Z t136, Deity: London, already lost, 4 Gold and 3 a turn.
		{ "our lost original capital", function() return { town(), lump(4), rate(3) } end, { capital = true } },
	}) do
		local state = ask(case[2], case[3])
		check("accepts " .. case[1], state.sends[2].action, "accepted")
	end
	ask(function() return { favor(8), good("resources", 0, 10), good("greatwork", nil, nil) } end)
	check("the ledger has the Favor", eventField(lastEvent("peace_counter"), "favor"), "8")
	check("the ledger has the goods", eventField(lastEvent("peace_counter"), "goods"), "2")

	local five = function() return { rate(5) } end
	for _, case in ipairs({
		{ "more than the treasury holds", function() return { lump(87) } end },
		{ "a rate that empties the treasury", five, { net = 2 } },
		{ "a price over the limit", function() return { lump(1), rate(10) } end, { net = 90 } },
		{ "another term", function() return { item(7, "gold", 10, 5) } end },
		{ "more Favor than the limit", function() return { favor(101) } end },
		{ "an unreadable Favor", function() return { favor(nil) } end },
		{ "four resources", function()
			local x = good("resources", 0, 1)
			return { x, x, x, x }
		end },
		{ "an item of a kind it does not price", function() return { good("captive", 0, 1) } end },
		{ "an unreadable amount", function() return { item(7, "gold", 30, nil) } end },
		{ "a third party", function() return { item(8, "gold", 30, 5) } end },
		{ "another agreement", function() return { item(other, "agreements", 0, nil, "open_borders") } end },
		{ "items it cannot read", five, { hidden = 1 } },
		{ "an ordinary city transfer", function() return { town(0) } end },
		{ "a city we hold", function() return { town() } end, { holder = 7 } },
		{ "a vanished town", function() return { town() } end, { gone = true } },
		{ "another empire's town", function() return { town() } end, { founder = 8 } },
		{ "our original capital while we hold it", function() return { town() } end, { capital = true, holder = 7 } },
		{ "a different price in our copy", five, { ours = function() return { rate(6) } end } },
		{ "a different Favor in our copy", function() return { favor(8) } end, { ours = function() return { favor(9) } end } },
		{ "an invalid deal", five, { invalid = true } },
		{ "different copies", five, { different = true } },
		{ "a deal pending", five, { pending = true } },
		{ "a human", five, { human = true } },
		{ "another session", five, { otherSession = 0 } },
		{ "another initiator", five, { initiator = 8 } },
		{ "a non-positive statement", five, { statement = "AI_REFUSE_DEAL" } },
		{ "a withdrawn question", five, { before = function(s) s.withdraw_attempted = true end } },
		{ "a peace already made", five, { before = function(_, s) s.atWar = false end } },
		{ "a second payment this turn", five, { before = function() trade.peace_counter_turn = TURN end } },
		{ "a hotseat rival", five, { before = function() cfg.Hotseat = true end } },
	}) do
		local opts = case[3] or {}
		opts.refusedFirst = true
		local state = ask(case[2], opts)
		check("declines " .. case[1], state.sends[2] and state.sends[2].action, "rejected")
		check("one answer for " .. case[1], #state.sends, 2)
		cfg.Hotseat = false
	end

	local failed = ask(five, { onSend = function(action)
		if action == "accepted" then error("host threw") end
	end })
	check("a thrown acceptance is never retried", #failed.sends, 2)
	check("a thrown acceptance releases ownership", trade.sessions[other], nil)
	check("a thrown acceptance is recorded", eventField(lastEvent("peace_counter"), "submitted"), "false")
end

-- ── Wiring: both agent pumps run the backstop ──
local src = assert(io.open(here .. "/CivvisControlAgent.lua")):read("*a")
local tickAt = assert(src:find("local function onGameCoreTick()", 1, true))
local tickEnd = assert(src:find("\nend\n", tickAt, true))
check("the game-core tick runs the backstop",
	src:sub(tickAt, tickEnd):find("CivvisK.guard(CivvisTrade.settleRefused);", 1, true) ~= nil, true)
local pulseAt = assert(src:find("CivvisQueue.onUiPulse = function(source)", 1, true))
local pulseEnd = assert(src:find("\nend;\n", pulseAt, true))
check("the UI pulse runs it too",
	src:sub(pulseAt, pulseEnd):find("CivvisK.guard(CivvisTrade.settleRefused);", 1, true) ~= nil, true)

-- ── The closer: an expired hold goes to the agent only under the switch ──
-- Load the real CivvisControlAutoClose.lua as one leader-screen context, with
-- LuaEvents dispatched synchronously the way the game does.
local function closerContext(name, refuse, agentReply)
	local bus, calls = {}, { refuseDeal = 0, expired = {}, dialogue = {} }
	local env
	local Events = setmetatable({}, { __index = function(t, event)
		local entry = setmetatable({ Add = function(fn)
			bus[event] = bus[event] or {}
			table.insert(bus[event], fn)
		end, Remove = function() end }, { __call = function(_, ...)
			if event == "CivvisDealHoldExpired" then
				calls.expired[#calls.expired + 1] = { ... }
				if agentReply then agentReply(env, ...) end
			elseif event == "CivvisDealDialogue" then
				calls.dialogue[#calls.dialogue + 1] = { ... }
			end
			for _, fn in ipairs(bus[event] or {}) do fn(...) end
		end })
		rawset(t, event, entry)
		return entry
	end })
	local hidden, conversationHidden = false, true
	local tick
	env = {
		CivvisControlConfig = { DealCounterRefuse = refuse, CivvisDecides = false },
		ContextPtr = {
			GetID = function() return name end,
			IsHidden = function() return hidden end,
			SetHide = function(_, value) hidden = value end,
			SetUpdate = function(_, fn) tick = fn end,
			SetShowHandler = function() end,
		},
		Controls = { ConversationContainer = { IsHidden = function() return conversationHidden end } },
		LuaEvents = Events,
		Events = setmetatable({}, { __index = function() return { Add = function() end } end }),
		ExposedMembers = {},
		Automation = { Log = function() end },
		Game = Game,
		include = function() end,
		OnRefuseDeal = function() calls.refuseDeal = calls.refuseDeal + 1; hidden = true end,
		pcall = pcall, type = type, tonumber = tonumber, tostring = tostring, string = string,
		math = math, table = table, pairs = pairs, ipairs = ipairs, setmetatable = setmetatable,
		select = select, unpack = unpack, error = error, next = next, os = os,
	}
	local closerChunk = assert(loadfile(here .. "/CivvisControlAutoClose.lua"))
	setfenv(closerChunk, env)
	closerChunk()
	assert(type(tick) == "function", name .. ": the closer did not arm")
	return {
		calls = calls, tick = function(dt) tick(dt) end,
		hold = function(subject, seconds) Events.CivvisDealSession(subject, true, seconds) end,
		setConversation = function(v) conversationHidden = v end,
		up = function() return not hidden end,
	}
end
local function runFor(ctx, seconds)
	for _ = 1, math.floor(seconds / 0.1 + 0.5) do ctx.tick(0.1) end
end

local plain = closerContext("DiplomacyDealView", nil, nil)
plain.hold(5, 3)
runFor(plain, 3.5)
check("closer off: the expiry is not handed over", #plain.calls.expired, 0)
check("closer off: the deal view is refused as before", plain.calls.refuseDeal, 1)

-- The agent re-arms: the closer keeps holding, then closes when it declines.
local reArmed = 0
local held = closerContext("DiplomacyDealView", true, function(env, screen, subject, dealUp)
	if reArmed == 0 then
		reArmed = 1
		env.LuaEvents.CivvisDealSession(subject, true, 2)
	end
end)
held.hold(5, 3)
runFor(held, 3.05)
check("closer on: the expiry is handed to the agent", #held.calls.expired, 1)
check("closer on: ...naming the screen", held.calls.expired[1][1], "DiplomacyDealView")
check("closer on: ...the session's rival", held.calls.expired[1][2], 5)
check("closer on: ...and the deal screen up", held.calls.expired[1][3], true)
check("closer on: a re-armed hold is not closed", held.calls.refuseDeal, 0)
runFor(held, 1.5)
check("closer on: still held inside the grace", held.calls.refuseDeal, 0)
runFor(held, 1)
check("closer on: the grace's expiry is handed over too", #held.calls.expired, 2)
check("closer on: then the ordinary close runs", held.calls.refuseDeal, 1)

-- Not re-armed (the dialogue path): the close runs on the same expiry.
local declined = closerContext("DiplomacyDealView", true, function() end)
declined.hold(4, 3)
runFor(declined, 3.5)
check("closer on, agent declines: closed at the expiry", declined.calls.refuseDeal, 1)

-- The action view reports its conversation panel as the deal screen's state.
local action = closerContext("DiplomacyActionView", true, function() end)
action.hold(4, 3)
action.setConversation(false)
runFor(action, 3.05)
check("action view: the expiry is handed over", #action.calls.expired, 1)
check("action view: a showing conversation reads as no deal screen", action.calls.expired[1][3], false)
local actionDeal = closerContext("DiplomacyActionView", true, function() end)
actionDeal.hold(5, 3)
runFor(actionDeal, 3.05)
check("action view: a hidden conversation reads as the deal screen", actionDeal.calls.expired[1][3], true)

-- ── The closer's dialogue report: only under the switch ──
local src2 = assert(io.open(here .. "/CivvisControlAutoClose.lua")):read("*a")
local wrapAt = assert(src2:find("ApplyStatement = function(handler, statementType, subType, toPlayer, statement)", 1, true))
local observedAt = assert(src2:find("dialogueObserved = true;", wrapAt, true))
local rankAt = assert(src2:find("local rank = {", observedAt, true))
local block = src2:sub(observedAt, rankAt)
check("the dialogue report is gated on the switch",
	block:find("if cfg.DealCounterRefuse == true then", 1, true) ~= nil, true)
check("the dialogue report names the speaker, statement and subtype",
	block:find("LuaEvents.CivvisDealDialogue(statement.FromPlayer, statementType, subType);", 1, true) ~= nil, true)

if failures > 0 then
	realPrint(failures .. " failure(s)")
	os.exit(1)
end
realPrint("deal counter refuse: all ok")
