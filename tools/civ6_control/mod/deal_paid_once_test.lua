-- Offline regression: a purchase is paid for once and logged as bought. Every
-- case replays a live game against a rival whose engine completes a deal the
-- moment one side accepts what the other put forward, as the game's own logs
-- show it (DiplomacyDeals.log and DiplomacyManager.csv of 2026-12-22):
--   * a PROPOSED deal the rival accepts is finished with its AI_ACCEPT_DEAL;
--   * a priced refusal of an EQUALIZE is two statements, REJECTED and then
--     ADJUSTED (the quote), and only our ACCEPTED finishes that one;
--   * a deal finished twice is paid twice while the rival has another lot.
-- Five cash bids below were logged as declined after their Iron arrived,
-- one paid 80 Gold for 20 Iron, and the quotes marked `twice` are deals
-- the engine enacted a second time.
--
-- Run: lua5.1 tools/civ6_control/mod/deal_paid_once_test.lua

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
		return rawget(_G, key)
	end
	return stub()
end })

CivvisControlConfig = { TradeRetryTurns = 3, TradeResponseTurns = 2, PeaceRetryTurns = 5,
	DealSessions = true, DealSessionHoldSeconds = 4, DealSessionStandDown = 3,
	StrategicCashCeilingBid = true, VictoryLane = "domination", LuxuryQuoteProposals = true }

local events = {}
local realPrint = print
print = function(line)
	if type(line) == "string" and line:find('"kind":"deal_', 1, true) then
		events[#events + 1] = line
	end
end
LuaEvents = setmetatable({}, { __index = function(t, name)
	local event = setmetatable({ Add = function() end, Remove = function() end },
		{ __call = function() end })
	rawset(t, name, event)
	return event
end })

DealDirection = { OUTGOING = "outgoing", INCOMING = "incoming" }
DealItemTypes = { RESOURCES = "resources", FAVOR = "favor", GOLD = "gold", AGREEMENTS = "agreements", GREATWORK = "greatwork" }
DealAgreementTypes = { MAKE_PEACE = "make_peace", OPEN_BORDERS = "open_borders" }
DealProposalAction = {
	PENDING = "pending", PROPOSED = "proposed", ACCEPTED = "accepted", REJECTED = "rejected",
	ADJUSTED = "adjusted", EQUALIZE = "equalize", EQUALIZE_FAILED = "equalize_failed", INSPECT = "inspect",
}
local iron = { ResourceType = "RESOURCE_IRON", Index = 43,
	ResourceClassType = "RESOURCECLASS_STRATEGIC" }
GameInfo = {
	Resources = setmetatable({}, { __index = function(_, key)
		if key == 43 or key == "RESOURCE_IRON" then return iron end
		return nil
	end }),
	Resource_Consumption = { RESOURCE_IRON = { Accumulate = true } },
	GreatWorks = {},
}
local TURN = 1
Game = {
	GetLocalPlayer = function() return 0 end,
	GetCurrentGameTurn = function() return TURN end,
}
local closed = {}
DiplomacyResponseTypes = { INITIAL = 0, ACKNOWLEDGE = 1 }
DiplomacyManager = {
	GetKeyName = function(key) return key end,
	FindOpenSessionID = function() return nil end,
	HasQueuedSession = function() return true end,
	RequestSession = function() end,
	CloseSession = function(id) closed[#closed + 1] = id end,
	IsSessionIDOpen = function() return true end,
}

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
local applyOrder = rawget(_G, "CivvisApplyOrder")
local onStatement = rawget(_G, "CivvisOnDiplomacyStatement")
local trade = rawget(_G, "CivvisTrade")
assert(type(applyOrder) == "function" and type(onStatement) == "function" and type(trade) == "table",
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
local function event(kind)
	for i = #events, 1, -1 do
		if events[i]:find('"kind":"' .. kind .. '"', 1, true) then return events[i] end
	end
	return nil
end
local function field(line, key)
	return line and (line:match('"' .. key .. '":"([^"]*)"') or line:match('"' .. key .. '":([^,}]*)')) or nil
end

-- A rival and its engine. `gold` our treasury, `pay` the Gold this deal moves
-- at once, `lots` how many the rival can sell, `incoming` its side of the
-- answer, `yes` whether it accepts a proposal of ours, `late` whether the
-- treasury is only written after the verdict reaches us.
local function rival(spec)
	local state = { gold = spec.gold, lots = spec.lots or 2, enacted = 0, sends = {}, queue = {} }
	local function enact(late)
		if state.lots == 0 or state.gold < spec.pay then return end
		state.lots, state.enacted = state.lots - 1, state.enacted + 1
		if late then state.owed = (state.owed or 0) + spec.pay else state.gold = state.gold - spec.pay end
	end
	local function say(action) state.queue[#state.queue + 1] = action end
	local function item(kind, owner)
		local self = { kind = kind, owner = owner }
		function self:SetValueType(v) self.valueType = v end
		function self:SetSubType(v) self.subType = v end
		function self:SetDuration(v) self.duration = v end
		function self:SetAmount(v) self.amount = v end
		function self:SetLocked() end
		function self:GetAmount() return self.amount end
		function self:GetMaxAmount() return math.floor(state.gold) end
		function self:IsValid() return true end
		function self:GetID() return 1 end
		return self
	end
	local outgoing = { AddItemOfType = function(_, kind, owner) return item(kind, owner) end,
		Validate = function() end, IsValid = function() return true end, RemoveItemByID = function() end }
	local incoming = { Items = function()
		local i = 0
		return function()
			i = i + 1
			local it = spec.incoming[i]
			return it and {
				GetType = function() return it.kind end,
				GetFromPlayerID = function() return it.from end,
				GetDuration = function() return it.duration or 0 end,
				GetAmount = function() return it.amount or 0 end,
				GetValueType = function() return it.valueType end,
				GetSubType = function() return it.subType end,
			} or nil
		end
	end }
	DealManager = {
		HasPendingDeal = function() return false end,
		ClearWorkingDeal = function() end,
		GetWorkingDeal = function(direction)
			return direction == DealDirection.INCOMING and incoming or outgoing
		end,
		GetPossibleDealItems = function(_, _, kind)
			return kind == DealItemTypes.RESOURCES
				and { { ForType = 43, MaxAmount = 10, IsValid = true } } or {}
		end,
		CopyIncomingToOutgoingWorkingDeal = function() end,
		AreWorkingDealsEqual = function() return true end,
		SendWorkingDeal = function(action)
			state.sends[#state.sends + 1] = action
			if action == "equalize" then
				say("rejected")
				say(spec.second or "adjusted")
			elseif action == "proposed" then
				if spec.yes ~= false then enact(spec.late); say("accepted") else say("adjusted") end
			elseif action == "accepted" then
				enact(false)
			end
		end,
	}
	state.player = {
		GetDiplomacy = function() return {
			HasMet = function() return true end,
			IsAtWarWith = function() return false end,
			HasOpenBordersFrom = function() return false end,
		} end,
		GetTreasury = function() return { GetGoldBalance = function() return state.gold end } end,
	}
	Players = setmetatable({ [0] = state.player }, {
		__index = function() return { IsMajor = function() return true end } end,
	})
	trade.pending, trade.asked, trade.sessions = {}, {}, {}
	trade.unanswered, trade.disabled, trade.turnHold = 0, false, nil
	events, closed = {}, {}
	TURN = spec.turn
	return state
end
-- The session opens and the rival's statements arrive in order; one for a
-- session we have closed is dropped.
local function play(state, from)
	onStatement(0, from, { StatementType = "MAKE_DEAL", SessionID = from })
	local i = 0
	while state.queue[i + 1] ~= nil do
		i = i + 1
		if #closed == 0 then
			onStatement(from, 0, { StatementType = "MAKE_DEAL", SessionID = from, DealAction = state.queue[i] })
		end
		state.gold, state.owed = state.gold - (state.owed or 0), 0
	end
	return state
end
local function gold(amount, duration)
	return { kind = DealItemTypes.GOLD, from = 0, amount = amount, duration = duration or 0 }
end

-- ── The seven accepted cash bids: ten Iron each ──
for _, case in ipairs({
	{ run = "20261220T232724Z", turn = 51, from = 5, gold = 125.8555, pay = 40, late = true }, -- paid 80
	{ run = "20261220T182416Z", turn = 60, from = 1, gold = 199.02, pay = 114, late = true, lots = 1 },
	{ run = "20261221T001602Z", turn = 96, from = 1, gold = 142.7, pay = 52 }, -- the five "declined"
	{ run = "20261221T001602Z", turn = 103, from = 1, gold = 190.7, pay = 100 },
	{ run = "20261221T001602Z", turn = 113, from = 1, gold = 136.4, pay = 46 },
	{ run = "20261222T152134Z", turn = 74, from = 1, gold = 137.2, pay = 52 },
	{ run = "20261222T152134Z", turn = 125, from = 1, gold = 261.0, pay = 150 },
}) do
	local name = case.run .. " t" .. case.turn
	case.incoming = { { kind = DealItemTypes.RESOURCES, from = case.from, valueType = 43, amount = 10 }, gold(case.pay) }
	local state = rival(case)
	check(name .. ": the bid is ordered", applyOrder(state.player, 0,
		{ kind = "buy", subject = tostring(case.from), verb = "RESOURCE_IRON=10", x = case.pay }, TURN), true)
	play(state, case.from)
	check(name .. ": ten Iron, once", state.enacted, 1)
	check(name .. ": paid once", math.abs(case.gold - state.gold - case.pay) < 0.001, true)
	check(name .. ": nothing is sent after the verdict", table.concat(state.sends, " "), "proposed")
	check(name .. ": logged as bought", field(event("deal_closed"), "pay"), tostring(case.pay))
	check(name .. ": ...finished by the rival", field(event("deal_closed"), "finished"), "true")
	check(name .. ": not as declined", event("deal_declined"), nil)
	check(name .. ": the response is in budget", field(event("deal_response"), "within_budget"), "true")
	check(name .. ": settled and closed", trade.pending[case.from] == nil and #closed, 1)
end

-- ── Purchases at the rival's own price ──
local function luxury(from, index) return { kind = DealItemTypes.RESOURCES, from = from, valueType = index, amount = 1, duration = 30 } end
local passage = { kind = DealItemTypes.AGREEMENTS, from = 5, subType = DealAgreementTypes.OPEN_BORDERS }
for _, case in ipairs({
	{ run = "20261222T132436Z", turn = 82, from = 1, want = "RESOURCES:11", pay = 11, twice = true,
		incoming = { luxury(1, 11), gold(11), gold(1, 30) } },
	{ run = "20261222T132436Z", turn = 82, from = 2, want = "RESOURCES:53", pay = 15, yes = false,
		incoming = { luxury(2, 53), gold(15) } },
	{ run = "20261222T165539Z", turn = 106, from = 2, want = "RESOURCES:27", pay = 15, twice = true,
		incoming = { luxury(2, 27), gold(15) } },
	{ run = "20261216T011752Z", turn = 48, from = 5, want = "OPEN_BORDERS", pay = 16, twice = true,
		incoming = { passage, gold(16) } },
}) do
	local name = case.run .. " t" .. case.turn .. " rival " .. case.from
	case.gold = 200
	local state = rival(case)
	trade.pending[case.from] = { direction = "buy", want = case.want, verb = "QUOTE", ceiling = 200, turn = TURN }
	trade.ask(0, case.from, "EQUALIZE", "buy", TURN)
	play(state, case.from)
	check(name .. ": bought once", state.enacted, 1)
	check(name .. ": paid once", case.gold - state.gold, case.pay)
	check(name .. ": the quote is accepted, nothing proposed", table.concat(state.sends, " "), "equalize accepted")
	check(name .. ": the wait is logged with the price", field(event("deal_quote_wait"), "want"), case.want)
	check(name .. ": logged as bought", field(event("deal_closed"), "want"), case.want)
	check(name .. ": ...by our acceptance", field(event("deal_closed"), "finished"), nil)
	check(name .. ": settled and closed", trade.pending[case.from] == nil and #closed, 1)
end

-- Mac Deity t30. Both refusals answered the screen's INSPECT. The
-- ADJUSTED statement in that same frame answered our EQUALIZE.
local function reply(action, to)
	onStatement(5, 0, { StatementType = "MAKE_DEAL", SessionID = 5, DealAction = action,
		RespondingToDealAction = to })
end
local function inspect(incoming, want)
	local state = rival({ turn = 30, gold = 28, pay = 14, incoming = incoming })
	trade.pending[5] = { direction = "buy", want = want, verb = "QUOTE", ceiling = 28, turn = TURN }
	trade.ask(0, 5, "EQUALIZE", "buy", TURN)
	onStatement(5, 0, { StatementType = "MAKE_DEAL", SessionID = 5 })
	reply("rejected", "inspect")
	return state
end
for _, item in ipairs({ { passage, "OPEN_BORDERS" }, { luxury(5, 11), "RESOURCES:11" } }) do
	local state = inspect({ item[1], gold(14) }, item[2])
	local asked = trade.sessions[5]
	asked.reply_at = 123
	reply("rejected", "inspect")
	check(item[2] .. ": a repeated inspection leaves the quote open", #closed, 0)
	reply("accepted", "inspect")
	check(item[2] .. ": the original deadline stands", asked.reply_at, 123)
	check(item[2] .. ": no offer or acceptance on inspection", table.concat(state.sends, " "), "equalize")
	reply("adjusted", "equalize")
	reply("adjusted", "equalize")
	check(item[2] .. ": paid once", state.gold, 14)
	check(item[2] .. ": the quote alone is accepted", table.concat(state.sends, " "), "equalize accepted")
	check(item[2] .. ": logged as bought", field(event("deal_closed"), "want"), item[2])
	check(item[2] .. ": settled and closed", trade.pending[5] == nil and #closed, 1)
end
for _, answer in ipairs({ "rejected", "equalize_failed", "over budget", "changed item" }) do
	local items = { passage, gold(14) }
	local state = inspect(items, "OPEN_BORDERS")
	reply("rejected", "inspect")
	local action = answer
	if answer == "over budget" then items[2], action = gold(29), "adjusted"
	elseif answer == "changed item" then items[1], action = luxury(5, 11), "adjusted" end
	reply(action, "equalize")
	check(answer .. ": no purchase", table.concat(state.sends, " "), "equalize")
	check(answer .. ": the real answer closes", trade.pending[5] == nil and #closed, 1)
end

-- A quote that never comes: the second statement refuses again or fails.
for _, second in ipairs({ "rejected", "equalize_failed" }) do
	local state = rival({ turn = 90, gold = 200, pay = 15, second = second, incoming = { luxury(2, 53), gold(15) } })
	trade.pending[2] = { direction = "buy", want = "RESOURCES:53", verb = "QUOTE", ceiling = 200, turn = TURN }
	trade.ask(0, 2, "EQUALIZE", "buy", TURN)
	play(state, 2)
	check(second .. " after the price: nothing is bought", state.enacted, 0)
	check(second .. " after the price: nothing is sent", table.concat(state.sends, " "), "equalize")
	check(second .. " after the price: declined", field(event("deal_declined"), "action"), second)
	check(second .. " after the price: settled and closed", trade.pending[2] == nil and #closed, 1)
end

if failures > 0 then
	realPrint(failures .. " failure(s)")
	os.exit(1)
end
realPrint("deal paid once: all ok")
