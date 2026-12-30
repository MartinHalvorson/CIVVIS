-- Offline regression for the planner's ALLIANCE (`CivvisAllianceStep`): on a
-- Diplomatic seat a friendship is asked first, then the ALLIANCE agreement in
-- a MAKE_DEAL session, accepted back only when the rival accepts. Harness
-- copied from deal_session_test.lua.
--
-- (deal_session_test.lua's header follows.)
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
-- Run: lua5.1 tools/civ6_control/mod/alliance_ask_test.lua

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

local events = {}
local realPrint = print
print = function(line)
	if type(line) == "string" and (line:find('"kind":"deal_', 1, true)
			or line:find('"kind":"peace_', 1, true)
			or line:find('"kind":"orphan_', 1, true)
			or line:find('"kind":"alliance_', 1, true)
			or line:find('"kind":"borders_', 1, true)
			or line:find('"kind":"aid_gift_', 1, true)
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
DealAgreementTypes = { MAKE_PEACE = "make_peace", OPEN_BORDERS = "open_borders", ALLIANCE = "alliance" }
DealProposalAction = {
	PENDING = "pending", PROPOSED = "proposed", ACCEPTED = "accepted", REJECTED = "rejected",
	ADJUSTED = "adjusted", EQUALIZE = "equalize", EQUALIZE_FAILED = "equalize_failed",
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
		dealsEqual = opts.dealsEqual ~= false }
	local nextId = 100
	local function newItem(kind)
		local item = { kind = kind, id = nextId }
		nextId = nextId + 1
		function item:SetValueType(v) self.valueType = v end
		function item:SetSubType(v) self.subType = v end
		function item:GetSubType() return self.subType end
		function item:SetDuration(v) self.duration = v end
		function item:SetAmount(v) self.amount = v end
		function item:GetAmount() return self.amount end
		function item:SetLocked(v) self.locked = v end
		function item:GetMaxAmount() return 999 end
		function item:IsValid() return true end
		function item:GetID() return self.id end
		function item:GetFromPlayerID() return self.owner end
		function item:GetType() return self.kind end
		function item:GetDuration() return self.duration end
		function item:GetValueType() return self.valueType end
		function item:SetParameterValue(k, v) self[k] = v end
		function item:GetParameterValue(k) return self[k] end
		return item
	end
	local outgoing = {}
	function outgoing:GetItemCount() return #state.items end
	function outgoing:Items()
		local i = 0
		return function() i = i + 1; return state.items[i] end
	end
	function outgoing:AddItemOfType(kind, owner)
		local item = newItem(kind); item.owner = owner
		state.items[#state.items + 1] = item
		return item
	end
	function outgoing:Validate()
		state.validated = (state.validated or 0) + 1
		if opts.change then opts.change(state.items) end
	end
	function outgoing:IsValid() return opts.dealValid ~= false end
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
		HasPendingDeal = function() return false end,
		ClearWorkingDeal = function(direction)
			state.cleared = direction
			state.clears = (state.clears or 0) + 1
		end,
		GetWorkingDeal = function(direction)
			if direction == DealDirection.INCOMING then return incoming end
			return outgoing
		end,
		GetPossibleDealItems = function(pid, subject, kind)
			if kind == DealItemTypes.RESOURCES then
				return { { ForType = 12, MaxAmount = 3, IsValid = true } }
			end
			if kind == DealItemTypes.AGREEMENTS and not opts.noBorders then
				return { { SubType = DealAgreementTypes.OPEN_BORDERS, Duration = 30, IsValid = true } }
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
				GetAllianceType = function() return state.allianceType or -1 end,
				IsDiplomaticActionValid = function(_, action)
					state.validity = state.validity or {}
					state.validity[#state.validity + 1] = action
					return not (opts.invalid and opts.invalid[action])
				end,
			}
		end,
		GetTreasury = function() return { GetGoldBalance = function() return 400 end } end,
		GetCulture = function() return {
			GetTouristsTo = function() return 0 end,
			GetStaycationers = function() return (opts.domestic or {})[7] or 0 end,
		} end,
	}
	Players = setmetatable({ [7] = player }, {
		__index = function(_, id) return {
			IsMajor = function() return true end,
			GetDiplomaticAI = function() return {
				GetDiplomaticStateIndex = function() return opts.stateIndex or 0 end,
			} end,
			GetCulture = function() return {
				GetTouristsTo = function() return (opts.tourists or {})[id] or 0 end,
				GetStaycationers = function() return (opts.domestic or {})[id] or 0 end,
			} end,
		} end,
	})
	return state, player
end

local function alliance(p, subject, verb)
	return applyOrder(p, 7, { kind = "alliance", subject = tostring(subject), verb = verb or "ALLIANCE_RESEARCH" }, TURN)
end

-- Solo can be planning for 7 while the person at 0 is still local.
do
	local localPlayer = Game.GetLocalPlayer
	Game.GetLocalPlayer = function() return 0 end
	local declared = "DIPLO_STATE_DECLARED_FRIEND"
	local actor, calls = {}, 0
	function actor:IsDiplomaticActionValid(action, target, reasons)
		calls = calls + 1
		if self ~= actor or target ~= 3 or reasons ~= true then return false end
		if action == "DIPLOACTION_ALLIANCE_RESEARCH" then return false, {FailureReasons = {"taken"}} end
		if action == "DIPLOACTION_ALLIANCE_CULTURAL" then error("unavailable") end
		if action == "DIPLOACTION_ALLIANCE_RELIGIOUS" then return nil end
		return true
	end
	GameInfo.DiplomaticActions = { DIPLOACTION_ALLIANCE = {} }
	check("no typed alliances in Standard Rules", #CivvisK.allianceOffers(actor, 3, declared), 0)
	for _, kind in ipairs({"RESEARCH", "CULTURAL", "RELIGIOUS", "MILITARY", "ECONOMIC"}) do
		GameInfo.DiplomaticActions["DIPLOACTION_ALLIANCE_" .. kind] = {}
	end
	check("friendly is not declared", #CivvisK.allianceOffers(actor, 3, "DIPLO_STATE_FRIENDLY"), 0)
	check("no unavailable action queried", calls, 0)
	check("only this actor's exact options", table.concat(CivvisK.allianceOffers(actor, 3, declared), ","),
		"ALLIANCE_MILITARY,ALLIANCE_ECONOMIC")
	check("five separate typed checks", calls, 5)
	check("a missing API grants nothing", #CivvisK.allianceOffers({}, 3, declared), 0)
	actor.IsDiplomaticActionValid = function() return nil end
	check("no permission carried from the previous frame", #CivvisK.allianceOffers(actor, 3, declared), 0)
	Game.GetLocalPlayer = localPlayer
end

-- ── Not yet declared friends: the friendship goes first ──
TURN = 100
local friendly, friendlyPlayer = fixture({ stateIndex = 0 })
local ok, why = alliance(friendlyPlayer, 3)
check("a friendly rival is asked the friendship first", why, "alliance_friendship_asked")
check("the friendship ask succeeds", ok, true)
check("the friendship is the host's DECLARE_FRIEND session",
	sessions.requested[#sessions.requested] and sessions.requested[#sessions.requested].kind, "DECLARE_FRIEND")
check("no working deal goes out with the friendship", #friendly.sends, 0)
check("the friendship step is in the ledger", eventField(lastEvent("alliance_request"), "step"), "friendship")
local requested = #sessions.requested
ok, why = alliance(friendlyPlayer, 3)
check("a second ask inside the cooldown waits", why, "alliance_cooldown")
check("the cooldown opens no session", #sessions.requested, requested)

-- An invitation uses the acting seat's offer, including when the target is player zero.
do
	DealAgreementTypes.JOINT_WAR = "joint"
	GameInfo.Civics = { CIVIC_FOREIGN_TRADE = { Index = 14 } }
	local function invite(opts)
		local state, actor = fixture(opts)
		actor.GetCulture = function()
			return { HasCivic = function(_, i) return i == 14 and not opts.early end }
		end
		for _, i in ipairs({ 0, 3, 4, 5 }) do
			local player = Players[i]
			player.IsAlive = function() return true end
			Players[i] = player
		end
		DealManager.GetPossibleDealItems = function(pid, other, kind, sub, deal)
			assert(pid == 7 and other == 3 and kind == "agreements")
			if deal == nil then
				assert(sub == DealManager.GetWorkingDeal("outgoing"))
				return { { SubType = "joint", Duration = 30 } }
			end
			assert(sub == "joint")
			local function war(target, valid)
				return { SubType = sub, ForType = target, Parameters = { WarType = -83 }, IsValid = valid }
			end
			return { war(4), war(0, not opts.changed), war(0, not opts.changed), war(5, false), war(7), war(3) }
		end
		return state, function()
			return applyOrder(actor, 7, { kind = "joint_war", subject = "3", verb = "0" }, TURN)
		end
	end
	local opts = { early = true }
	local state, send = invite(opts)
	check("no menu before our civic", trade.jointTargets(7, 3), nil)
	opts.early = false
	check("visible targets", table.concat(trade.jointTargets(7, 3), ","), "0,4")
	opts.changed = true
	check("offer gone", send(), false)
	opts.changed = false
	state.items[1] = { kind = "gold" }
	check("never replace an existing offer", send(), false)
	check("the offer is left in place", state.cleared, nil)
	state, send = invite({ change = function(items) items[1].WarType = 100 end })
	check("different war on validation", send(), false)
	check("invalid offer cleared", state.cleared, "outgoing")
	for i, outcome in ipairs({ "agreed", "declined", "counter", "unequal", "changed", "late" }) do
		TURN = 54 + 6 * i
		state, send = invite({ dealsEqual = outcome ~= "unequal" })
		local id = 1010 + i
		check("invitation", send(), true)
		check("no declaration", sessions.requested[#sessions.requested].kind, "MAKE_DEAL")
		check("partner", sessions.requested[#sessions.requested].subject, 3)
		check("target", state.items[1].valueType, 0)
		check("host war type", state.items[1].WarType, -83)
		if outcome == "late" then state.items[1].valueType = 4 end
		onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = id })
		if outcome == "late" then
			check("changed before opening", #state.sends, 0)
		else
			check("invitation sent", state.sends[1] and state.sends[1][1], "proposed")
			if outcome == "changed" then state.items[1].WarType = 104 end
			local reply = ({ declined = "rejected", counter = "adjusted" })[outcome] or "accepted"
			onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = id, DealAction = reply })
			check("only the requested war can be agreed", #state.sends, outcome == "agreed" and 2 or 1)
			if outcome == "agreed" then check("their agreement", state.sends[2][1], "accepted") end
		end
		check("invitation closed", trade.sessions[3], nil)
	end
	-- In Single Player and Hot Seat there is no synchronous answer.
	-- Send once on opening and leave the other seat free to reply later.
	CivvisControlConfig.Hotseat = true
	CivvisControlConfig.HotseatSeats = { 3, 7 }
	CivvisControlConfig.DealSessions = false
	for i, outcome in ipairs({ "proposal", "changed", "late" }) do
		TURN = 93 + 3 * i
		state, send = invite({})
		check("seat invitation", send(), true)
		check("wait for the opening", #state.sends, 0)
		check("seat session", trade.sessions[3].verb, "JOINT_WAR")
		if outcome == "changed" then state.items[1].WarType = 88 end
		if outcome == "late" then TURN = TURN + 1 end
		onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 1060 + i })
		check("only a current offer is sent", #state.sends, outcome == "proposal" and 1 or 0)
		if outcome == "proposal" then check("ask", state.sends[1][1], "proposed") end
		check("no session kept open", trade.sessions[3], nil)
	end
	-- At a free-for-all table no two of our seats go to war together.
	TURN = 108
	CivvisControlConfig.HotseatFreeForAll = true
	state, send = invite({})
	check("a free-for-all seat is offered no partner of its own mod", trade.jointTargets(7, 3), nil)
	check("and asks for none", send(), false)
	check("nothing left on the table", #state.sends, 0)
	CivvisControlConfig.HotseatSeats = { 7 }
	check("a player of another mod may still be asked", table.concat(trade.jointTargets(7, 3), ","), "0,4")
	CivvisControlConfig.HotseatFreeForAll = nil
	CivvisControlConfig.Hotseat = nil
	CivvisControlConfig.HotseatSeats = nil
	CivvisControlConfig.DealSessions = true
end

-- ── Declared friends: the ALLIANCE agreement in a MAKE_DEAL session ──
TURN = 110
do
	local declined, player = fixture({ stateIndex = 1, dealValid = false })
	local sent, result = alliance(player, 21)
	check("invalid alliance does not submit", sent, false)
	check("invalid alliance reports failed validation", result, "invalid_deal")
	check("invalid alliance discards its agreement", declined.clears, 2)
end
local friends, friendsPlayer = fixture({ stateIndex = 1 })
ok, why = alliance(friendsPlayer, 3)
check("declared friends are asked the alliance", why, "alliance_asked")
check("leave the proposed alliance intact", friends.clears, 1)
check("the alliance ask succeeds", ok, true)
local item = friends.items[1]
check("the item is an agreement", item and item.kind, "agreements")
check("the agreement is an alliance", item and item.subType, "alliance")
check("the alliance type is the planner's", item and item.valueType, "ALLIANCE_RESEARCH")
check("the item is locked, as the shipped screen locks it", item and item.locked, true)
check("the item is ours", item and item.owner, 7)
check("the session is a MAKE_DEAL", sessions.requested[#sessions.requested].kind, "MAKE_DEAL")
check("the session is registered as an alliance", trade.sessions[3] and trade.sessions[3].kind, "alliance")
check("the host validated the specific alliance action",
	friends.validity and friends.validity[1], "DIPLOACTION_ALLIANCE_RESEARCH")
check("nothing is sent before the session opens", #friends.sends, 0)
-- Our opening statement puts the question as PROPOSED.
onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 950 })
check("the question is PROPOSED", friends.sends[1] and friends.sends[1][1], "proposed")
-- The rival accepts: accepted back, session closed.
onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 950, DealAction = DealProposalAction.ACCEPTED })
check("an accepted alliance is accepted back", friends.sends[2] and friends.sends[2][1], "accepted")
check("the answer is in the ledger", eventField(lastEvent("alliance_response"), "accepted"), "true")
check("the alliance session is closed by us", sessions.closed[#sessions.closed], 950)
check("the alliance session is forgotten", trade.sessions[3], nil)

-- ── A refusal is walked away from ──
TURN = 130
local refused, refusedPlayer = fixture({ stateIndex = 1 })
ok, why = alliance(refusedPlayer, 3)
check("the refused ask still goes out", why, "alliance_asked")
onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 951 })
local closedBefore = #sessions.closed
onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 951, DealAction = DealProposalAction.REJECTED })
check("a refusal sends nothing back", #refused.sends, 1)
check("a refusal is in the ledger", eventField(lastEvent("alliance_response"), "accepted"), "false")
-- The refusal waits for the rival's counter rather than closing under it.
check("a refused session stays open for the counter", #sessions.closed, closedBefore)
check("the session is still ours", trade.sessions[3] and trade.sessions[3].kind, "alliance")
check("the wait is in the ledger", eventField(lastEvent("deal_session"), "phase"), "counter_wait")
-- For as long as an answer is waited for: `CivvisTrade.COUNTER_HOLD_SECONDS`.
check("the closer holds for the counter", holds[#holds] and holds[#holds].seconds, 3)
-- The counter: refused as the shipped deal view refuses, then closed.
onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 951, StatementSubType = "POSITIVE" })
check("the counter is refused", refused.sends[2] and refused.sends[2][1], "rejected")
check("the counter is answered in the ledger", eventField(lastEvent("counter_answered"), "statement"), "POSITIVE")
check("a refused session is closed after its counter", sessions.closed[#sessions.closed], 951)
check("the refused session is forgotten", trade.sessions[3], nil)
-- A refusal whose counter never comes: the hold's close is no unanswered ask.
TURN = 135
local quiet, quietPlayer = fixture({ stateIndex = 1 })
alliance(quietPlayer, 3)
onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 953 })
onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 953, DealAction = DealProposalAction.REJECTED })
local unansweredBefore = trade.unanswered
onClosed(953)
check("no counter: the close is in the ledger", eventField(lastEvent("deal_session"), "why"), "counter_not_sent")
check("no counter: not counted unanswered", trade.unanswered, unansweredBefore)
check("no counter: the turn is not held", trade.turnHold, nil)
check("no counter: the session is forgotten", trade.sessions[3], nil)
-- `AllianceCounterHoldSeconds = 0` restores the immediate close.
TURN = 138
CivvisControlConfig.AllianceCounterHoldSeconds = 0
local prompt, promptPlayer = fixture({ stateIndex = 1 })
-- (Seat 6: seat 3 is inside the ask cooldown.)
alliance(promptPlayer, 6)
onStatement(7, 6, { StatementType = "MAKE_DEAL", SessionID = 954 })
onStatement(6, 7, { StatementType = "MAKE_DEAL", SessionID = 954, DealAction = DealProposalAction.REJECTED })
check("hold 0: a refused session is closed at once", sessions.closed[#sessions.closed], 954)
CivvisControlConfig.AllianceCounterHoldSeconds = nil
-- Accepted but unequal: nothing is accepted back.
TURN = 140
local unequal, unequalPlayer = fixture({ stateIndex = 1, dealsEqual = false })
alliance(unequalPlayer, 3)
onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 952 })
onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 952, DealAction = DealProposalAction.ACCEPTED })
check("an unequal acceptance is not accepted back", #unequal.sends, 1)

-- ── An old offer is not a busy rival ──
-- rhai5-ffa-20261225T120025Z seat 1: a purchase asked at t79 stood in the way
-- of the Research Alliance with a declared friend at t83, t113 and t143.
CivvisControlConfig.Hotseat = true
TURN = 150
local _, stalePlayer = fixture({ stateIndex = 1 })
trade.pending[5] = { turn = 149, direction = "buy" }
check("last turn's offer still holds the ask", select(2, alliance(stalePlayer, 5)), "alliance_session_busy")
check("and the offer is kept", trade.pending[5] ~= nil, true)
-- The planner says it once in thirty turns; the ask that never left is ours to repeat.
TURN = 151
trade.askOwedAlliances(stalePlayer, 7, TURN, {}, applyOrder)
check("the owed ask goes out once the offer is old", eventField(lastEvent("alliance_owed"), "reason"), "alliance_asked")
check("it names the turn it was asked", eventField(lastEvent("alliance_owed"), "asked_turn"), "150")
check("the old offer is written down as expired", eventField(lastEvent("deal_expired"), "asked_turn"), "149")
check("the alliance session is open", trade.sessions[5] and trade.sessions[5].kind, "alliance")
trade.sessions[5] = nil
local owedEvents = #events
TURN = 152
trade.askOwedAlliances(stalePlayer, 7, TURN, {}, applyOrder)
check("an ask that left is not repeated", #events, owedEvents)

-- A deal of ours the host still holds: owed until it is gone.
TURN = 160
local held, heldPlayer = fixture({ stateIndex = 1 })
local ours = true
DealManager.HasPendingDeal = function() return ours end
check("the host's pending deal holds the ask", select(2, alliance(heldPlayer, 6)), "alliance_session_busy")
TURN = 161
trade.askOwedAlliances(heldPlayer, 7, TURN, {}, applyOrder)
check("the ask is still owed", eventField(lastEvent("alliance_owed"), "submitted"), "false")
check("nothing is sent into it", #held.sends, 0)
ours = false
TURN = 162
trade.askOwedAlliances(heldPlayer, 7, TURN, {}, applyOrder)
check("then it goes out", eventField(lastEvent("alliance_owed"), "reason"), "alliance_asked")
trade.sessions[6] = nil

-- What ends an owed ask: a newer word from the planner, and time.
for _, case in ipairs({ { "war", 1 }, { "alliance", 1 }, { nil, 6 } }) do
	TURN = 170
	local _, owedPlayer = fixture({ stateIndex = 1 })
	trade.sessions[8] = { kind = "sell", turn = TURN }
	alliance(owedPlayer, 8)
	trade.sessions[8] = nil
	owedEvents = #events
	TURN = TURN + case[2]
	trade.askOwedAlliances(owedPlayer, 7, TURN, case[1] and { { kind = case[1], subject = "8" } } or {}, applyOrder)
	check("not repeated after " .. (case[1] or "five turns"), #events, owedEvents)
end
CivvisControlConfig.Hotseat = nil

-- ── The guards ──
TURN = 200
local guard, guardPlayer = fixture({ stateIndex = 1 })
guard.allianceType = 2
check("an existing alliance is not asked again", select(2, alliance(guardPlayer, 3)), "alliance_already_allied")
guard.allianceType = -1
guard.atWar = true
check("no alliance with an enemy", select(2, alliance(guardPlayer, 3)), "alliance_at_war")
guard.atWar = false
check("an unknown alliance type is refused", select(2, alliance(guardPlayer, 3, "ALLIANCE_IMPERIAL")), "alliance_unknown_type")
local _, coldPlayer = fixture({ stateIndex = 2 })
check("an unfriendly rival is not asked", select(2, alliance(coldPlayer, 4)), "alliance_friendship_not_friendly")
local _, closedPlayer = fixture({ stateIndex = 1, invalid = { DIPLOACTION_ALLIANCE_RESEARCH = true } })
check("an alliance the host does not offer is not asked", select(2, alliance(closedPlayer, 5)), "alliance_not_offered")
local stale = closedPlayer:GetDiplomacy()
stale.IsDiplomaticActionValid = nil
closedPlayer.GetDiplomacy = function() return stale end
check("an unreadable check at dispatch cancels the ask", select(2, alliance(closedPlayer, 5)), "alliance_not_offered")
-- A culture racer at half the bar is neither befriended nor allied: the
-- counter's war on its tourism sources must stay open.
PlayerManager = { GetAliveMajorIDs = function() return { 7, 3, 4, 5 } end }
TURN = 220
local _, racerPlayer = fixture({ stateIndex = 1, tourists = { [3] = 60 }, domestic = { [7] = 100, [4] = 40 } })
check("an allied culture racer is not asked", select(2, alliance(racerPlayer, 3)), "alliance_culture_racer")
local _, racerFriend = fixture({ stateIndex = 0, tourists = { [3] = 60 }, domestic = { [7] = 100 } })
check("nor befriended", select(2, alliance(racerFriend, 3)), "alliance_culture_racer")
check("the share is the racer's tourists over the highest other domestic",
	CivvisAllianceCultureRacer(3, {}), true)
local _, calm = fixture({ stateIndex = 1, tourists = { [3] = 30 }, domestic = { [7] = 100 } })
check("below half the bar the alliance is asked", select(2, alliance(calm, 3)), "alliance_asked")
check("the share is configurable", CivvisAllianceCultureRacer(3, { AllianceCultureRacerShare = 0.25 }), true)

CivvisControlConfig.VictoryLane = "domination"
local _, offPlayer = fixture({ stateIndex = 1 })
check("another lane asks nothing", select(2, alliance(offPlayer, 6)), "alliance_off_lane")
CivvisControlConfig.VictoryLane = "diplomatic"
CivvisControlConfig.DiploAllies = false
check("the switch turns it off", select(2, alliance(offPlayer, 6)), "alliance_off_lane")
CivvisControlConfig.DiploAllies = nil

-- `culture-seat-allies`: a Culture seat asks only under `CultureAllies`,
-- and no other lane does.
CivvisControlConfig.VictoryLane = "culture"
local _, culturePlayer = fixture({ stateIndex = 1 })
check("a culture seat asks nothing by default", select(2, alliance(culturePlayer, 6)), "alliance_off_lane")
CivvisControlConfig.CultureAllies = true
local _, cultureAsks = fixture({ stateIndex = 1 })
check("a culture seat asks under CultureAllies", select(2, alliance(cultureAsks, 6)), "alliance_asked")
CivvisControlConfig.VictoryLane = "domination"
local _, dominationAsks = fixture({ stateIndex = 1 })
check("CultureAllies opens only the culture lane", select(2, alliance(dominationAsks, 6)), "alliance_off_lane")
-- `science-seat-allies`: a Science seat asks only under `ScienceAllies`.
CivvisControlConfig.CultureAllies = nil
CivvisControlConfig.VictoryLane = "science"
local _, sciencePlayer = fixture({ stateIndex = 1 })
check("a science seat asks nothing by default", select(2, alliance(sciencePlayer, 6)), "alliance_off_lane")
CivvisControlConfig.CultureAllies = true
local _, scienceCulture = fixture({ stateIndex = 1 })
check("CultureAllies does not open the science lane", select(2, alliance(scienceCulture, 6)), "alliance_off_lane")
CivvisControlConfig.CultureAllies = nil
CivvisControlConfig.ScienceAllies = true
local _, scienceAsks = fixture({ stateIndex = 1 })
check("a science seat asks under ScienceAllies", select(2, alliance(scienceAsks, 5)), "alliance_asked")
CivvisControlConfig.VictoryLane = "diplomatic"
CivvisControlConfig.ScienceAllies = nil

-- `military-alliance-shield`: under `MilitaryAllies` a Military Alliance is
-- asked on any lane, and nothing else is. (Past every earlier ask's cooldown.)
TURN = 300
CivvisControlConfig.VictoryLane = "domination"
local _, shieldOff = fixture({ stateIndex = 1 })
check("a domination seat asks no military alliance by default",
	select(2, alliance(shieldOff, 6, "ALLIANCE_MILITARY")), "alliance_off_lane")
CivvisControlConfig.MilitaryAllies = true
local _, shieldOn = fixture({ stateIndex = 1 })
check("MilitaryAllies opens the military alliance on a domination seat",
	select(2, alliance(shieldOn, 8, "ALLIANCE_MILITARY")), "alliance_asked")
local _, shieldResearch = fixture({ stateIndex = 1 })
check("MilitaryAllies opens no other kind",
	select(2, alliance(shieldResearch, 5, "ALLIANCE_RESEARCH")), "alliance_off_lane")
CivvisControlConfig.VictoryLane = "science"
local _, shieldScience = fixture({ stateIndex = 1 })
check("MilitaryAllies opens the military alliance on a science seat",
	select(2, alliance(shieldScience, 9, "ALLIANCE_MILITARY")), "alliance_asked")
CivvisControlConfig.VictoryLane = "diplomatic"
CivvisControlConfig.DiploAllies = false
local _, shieldSwitch = fixture({ stateIndex = 1 })
check("the switch still turns it off",
	select(2, alliance(shieldSwitch, 6, "ALLIANCE_MILITARY")), "alliance_off_lane")
CivvisControlConfig.DiploAllies = nil
CivvisControlConfig.MilitaryAllies = nil

-- `military-alliance-shield-2`: under `ShieldAllies` any type is asked on
-- any lane (the binary passes only that desk's own ask).
CivvisControlConfig.VictoryLane = "domination"
CivvisControlConfig.ShieldAllies = true
local _, shieldEconomic = fixture({ stateIndex = 1 })
check("ShieldAllies opens an economic alliance on a domination seat",
	select(2, alliance(shieldEconomic, 10, "ALLIANCE_ECONOMIC")), "alliance_asked")
CivvisControlConfig.ShieldAllies = nil
local _, shieldGone = fixture({ stateIndex = 1 })
check("without ShieldAllies the economic alliance stays off the lane",
	select(2, alliance(shieldGone, 11, "ALLIANCE_ECONOMIC")), "alliance_off_lane")
CivvisControlConfig.VictoryLane = "diplomatic"

-- ── `friend-gift-grants-borders`: a gift that grants our Open Borders is an
-- agreement too, so it goes out in a session and is held and refused as one ──
local function bordersGift(p, subject, gold, perTurn)
	return applyOrder(p, 7, { kind = "aid_gift", subject = tostring(subject), verb = "TRIBUTE_BORDERS", x = tostring(gold), y = perTurn and tostring(perTurn) }, TURN)
end
TURN = 200
CivvisControlConfig.AllianceCounterHoldSeconds = nil
local grant, grantPlayer = fixture()
ok, why = bordersGift(grantPlayer, 11, 10)
check("the grant is submitted", ok, true)
check("it carries our Gold", grant.items[1] and grant.items[1].kind .. grant.items[1].amount, "gold10")
check("and our Open Borders", grant.items[2] and grant.items[2].subType .. grant.items[2].owner, "open_borders7")
check("for the entry's thirty turns", grant.items[2] and grant.items[2].duration, 30)
check("in a MAKE_DEAL session", sessions.requested[#sessions.requested].kind, "MAKE_DEAL")
check("of its own kind", trade.sessions[11] and trade.sessions[11].kind, "borders")
check("nothing goes out before the session opens", #grant.sends, 0)
check("it goes out after the frame's unit orders", trade.sessionOrder({ kind = "aid_gift", verb = "TRIBUTE_BORDERS" }), true)
check("a Gold gift does not wait", trade.sessionOrder({ kind = "aid_gift", verb = "TRIBUTE" }), false)
check("a friendship does not join it", select(2, applyOrder(grantPlayer, 7,
	{ kind = "friendship", subject = "11" }, TURN)), "friendship_deal_open")
onStatement(7, 11, { StatementType = "MAKE_DEAL", SessionID = 970 })
check("the grant is PROPOSED", grant.sends[1] and grant.sends[1][1], "proposed")
onStatement(11, 7, { StatementType = "MAKE_DEAL", SessionID = 970, DealAction = DealProposalAction.ACCEPTED })
check("an accepted grant is accepted back", grant.sends[2] and grant.sends[2][1], "accepted")
check("the grant's answer is in the ledger", eventField(lastEvent("borders_response"), "submitted"), "true")
check("its session is closed", trade.sessions[11], nil)
check("and the friendship may be asked", ({ applyOrder(grantPlayer, 7,
	{ kind = "friendship", subject = "11" }, TURN) })[1], true)
check("one gift a rival in thirty turns", select(2, bordersGift(grantPlayer, 11, 10)), "aid_gift_cooldown")
-- Refused: the rival's counter is waited for and refused, as an alliance's is.
local cold, coldPlayer = fixture({ stateIndex = 2 })
bordersGift(coldPlayer, 12, 40)
onStatement(7, 12, { StatementType = "MAKE_DEAL", SessionID = 971 })
onStatement(12, 7, { StatementType = "MAKE_DEAL", SessionID = 971, DealAction = DealProposalAction.REJECTED })
check("a refused grant waits for the counter", eventField(lastEvent("deal_session"), "phase"), "counter_wait")
onStatement(12, 7, { StatementType = "MAKE_DEAL", SessionID = 971, StatementSubType = "POSITIVE" })
check("and refuses it", cold.sends[2] and cold.sends[2][1], "rejected")
check("then forgets the session", trade.sessions[12], nil)
-- Gold we do not have yet goes by the turn, for thirty turns.
local paid, paidPlayer = fixture()
ok, why = bordersGift(paidPlayer, 14, 0, 6)
check("a gift by the turn is submitted", ok, true)
check("at that much a turn", paid.items[1] and paid.items[1].kind .. paid.items[1].amount, "gold6")
check("for thirty turns", paid.items[1] and paid.items[1].duration, 30)
check("beside our Open Borders", paid.items[2] and paid.items[2].subType, "open_borders")
check("and the ledger says so", eventField(lastEvent("aid_gift_request"), "per_turn"), "6")
check("no Gold either way is no gift", select(2, bordersGift(paidPlayer, 15, 0)), "aid_gift_no_amount")
-- The host does not offer the item: the Gold was priced beside it, so none goes.
local barred, barredPlayer = fixture({ noBorders = true })
local asks = #sessions.requested
ok, why = bordersGift(barredPlayer, 13, 40)
check("no borders to give, no gift", why, "deal_item_refused:OPEN_BORDERS")
check("and no session", #sessions.requested, asks)
check("the working deal is cleared", barred.cleared, "outgoing")

-- ── SoloSeat: Split-game seatKind and human-facing Alliances ──
do
	local befCalls, ready = 0, true
	CivvisControlConfig.Hotseat = true
	CivvisControlConfig.SoloSeat = true
	CivvisControlConfig.DealSessions = false
	CivvisControlConfig.HotseatSeats = { 1, 2, 3, 4, 5, 6, 7 }
	CivvisSolo = {
		seat = 7,
		person = function() return 0 end,
		fellow = function(other) return other == 3 or other == 5 end,
		befriend = function(to) befCalls = befCalls + 1; return true, "friendship_asked" end,
		allyReady = function() return ready end,
	}
	check("SoloSeat seatKind: person", trade.seatKind(0), "person")
	check("SoloSeat seatKind: self", trade.seatKind(7), "civvis")
	check("SoloSeat seatKind: fellow CIVVIS", trade.seatKind(3), "civvis")
	check("SoloSeat seatKind: Split Firaxis AI is ai, not civvis", trade.seatKind(2), "ai")

	TURN = 340
	-- Before friendship, human player has NEUTRAL (not AI FRIENDLY); alliance
	-- routes pre-friendship through CivvisSolo.befriend instead of raw RequestSession.
	GameInfo.DiplomaticStates[3] = { StateType = "DIPLO_STATE_NEUTRAL" }
	local neutralBefore = #sessions.requested
	local _, neutralHuman = fixture({ stateIndex = 3, invalid = { DIPLOACTION_ALLIANCE_RESEARCH = true } })
	ok, why = alliance(neutralHuman, 0)
	check("SoloSeat neutral human routes through CivvisSolo.befriend", why, "friendship_asked")
	check("SoloSeat human friendship invokes befriend once", befCalls, 1)
	check("SoloSeat human friendship opens no raw session", #sessions.requested, neutralBefore)

	-- Declared friends with human (even if GetDiplomaticAI returns nil state):
	-- sends locked ALLIANCE deal directly via DealManager.SendWorkingDeal.
	TURN = 350
	local humanFriends, humanPlayer = fixture({ stateIndex = 99 })
	ok, why = alliance(humanPlayer, 0)
	check("SoloSeat declared-friend human alliance succeeds", why, "alliance_asked")
	check("SoloSeat human alliance sends PROPOSED directly",
		humanFriends.sends[1] and humanFriends.sends[1][1], "proposed")
	check("SoloSeat human alliance locks agreement item",
		humanFriends.items[1] and humanFriends.items[1].locked, true)

	-- Human refusal backoff (`CivvisSolo.allyReady`) holds the next ask.
	TURN = 360
	ready = false
	ok, why = alliance(humanPlayer, 0)
	check("SoloSeat human alliance respects allyReady cooldown", why, "alliance_cooldown")

	-- SoloSeat rejects sell/buy EQUALIZE asks even for Firaxis AI in Split games.
	local _, splitPlayer = fixture({})
	check("SoloSeat sell to Split Firaxis AI refused",
		select(2, applyOrder(splitPlayer, 7, { kind = "sell", subject = "2", verb = "RESOURCE_DYES=1", x = "20" }, TURN)),
		"deal_human_seat")
	check("SoloSeat buy from Split Firaxis AI refused",
		select(2, applyOrder(splitPlayer, 7, { kind = "buy", subject = "2", verb = "RESOURCE_DYES;GPT_CAP=0", x = "20", y = "20" }, TURN)),
		"deal_human_seat")

	CivvisSolo = nil
	CivvisControlConfig.SoloSeat = nil
	CivvisControlConfig.Hotseat = nil
	CivvisControlConfig.HotseatSeats = nil
	CivvisControlConfig.DealSessions = true
end

if failures > 0 then
	realPrint(failures .. " failure(s)")
	os.exit(1)
end
realPrint("alliance ask: all ok")
