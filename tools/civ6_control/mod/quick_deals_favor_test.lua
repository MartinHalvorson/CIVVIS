-- Offline native Quick Deals fixture. Drives the actual order, serial session
-- owner, statement callback, and selected offer's final acceptance.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
	return setmetatable({}, { __index = stub, __call = stub, __newindex = function() end })
end
setmetatable(_G, { __index = function(_, key)
	if key == "CivvisApplyOrder" or key == "CivvisOnDiplomacyStatement" or key == "CivvisTrade" then
		return rawget(_G, key)
	end
	return stub()
end })
CivvisControlConfig = { DealSessions = true }
local lines, realPrint = {}, print
print = function(line)
	if type(line) == "string" then lines[#lines + 1] = line end
end
assert(loadfile(here .. "/CivvisControlAgent.lua"))()

local trade = CivvisTrade
local turn, now, open, asks, sends, outgoing, incoming, caps, cash
CivvisClock.now = function() return now end
Game = {
	GetLocalPlayer = function() return 0 end,
	GetCurrentGameTurn = function() return turn end,
}
DealDirection = { OUTGOING = "outgoing", INCOMING = "incoming" }
DealItemTypes = { FAVOR = "favor", GOLD = "gold" }
DealProposalAction = { EQUALIZE = "equalize", ACCEPTED = "accepted",
	ADJUSTED = "adjusted", REJECTED = "rejected" }
DiplomacyResponseTypes = { INITIAL = 1, ACKNOWLEDGE = 2 }
DiplomacyManager = {
	GetKeyName = function(key) return key end,
	FindOpenSessionID = function(_, other) return open and open.target == other and open.id or nil end,
	RequestSession = function(_, other, kind)
		assert(open == nil and kind == "MAKE_DEAL", "one session at a time")
		asks[#asks + 1] = other
		open = { id = #asks, target = other }
	end,
	CloseSession = function(id)
		assert(open and open.id == id, "close exactly the owned session")
		open = nil
	end,
}

local function item(kind, owner, amount, duration)
	return {
		GetFromPlayerID = function() return owner end,
		GetType = function() return kind end,
		GetAmount = function() return amount end,
		GetDuration = function() return duration end,
	}
end
local function quote(buy, other, amount, gold, duration, extra)
	local payer, owner = buy and 0 or other, buy and other or 0
	local list = { item("favor", owner, amount, 0), item("gold", payer, gold, duration) }
	if extra then list[3] = item("luxury", payer, 1, 30) end
	return { Items = function()
		local i = 0
		return function() i = i + 1; return list[i] end
	end }
end
DealManager = {
	HasPendingDeal = function() return false end,
	ClearWorkingDeal = function(_, _, other) outgoing[other] = nil end,
	GetWorkingDeal = function(direction, _, other)
		if direction == "incoming" then return incoming end
		if outgoing[other] then return outgoing[other] end
		local draft = {
			IsValid = function() return true end,
			Validate = function() end,
			AddItemOfType = function(self, kind, owner)
				assert(kind == "favor")
				self.owner = owner
				return {
					SetDuration = function(_, value) self.duration = value end,
					GetMaxAmount = function()
						assert(self.duration == 0, "read the lot maximum with lump duration")
						return caps[other] or 200
					end,
					SetAmount = function(_, value) self.amount = value end,
					GetAmount = function() return self.amount end,
					IsValid = function() return true end,
				}
			end,
		}
		outgoing[other] = draft
		return draft
	end,
	CopyIncomingToOutgoingWorkingDeal = function(_, other) outgoing[other] = incoming end,
	AreWorkingDealsEqual = function(_, other) return outgoing[other] == incoming end,
	SendWorkingDeal = function(action, _, other)
		assert(open and open.target == other, "send in the owned MAKE_DEAL session")
		sends[#sends + 1] = { action, other }
		if action == "accepted" then
			-- Firaxis may echo our acceptance before the original send returns.
			CivvisOnDiplomacyStatement(other, 0, { SessionID = open.id, StatementType = "MAKE_DEAL",
				DealAction = "accepted", RespondingToDealAction = "accepted" })
		end
	end,
}
Players = {
	[0] = {
		IsTurnActive = function() return true end,
		GetTreasury = function() return { GetGoldBalance = function() return cash end } end,
		GetDiplomacy = function() return {
			HasMet = function() return true end, IsAtWarWith = function() return false end,
		} end,
	},
}
for _, id in ipairs({ 1, 2, 3 }) do
	Players[id] = { IsMajor = function() return true end, IsAlive = function() return true end,
		IsHuman = function() return id == 3 end }
end

local function start(kind, limit, others)
	turn, now, cash = 70, 100, 500
	open, asks, sends, outgoing, incoming, caps = nil, {}, {}, {}, nil, {}
	trade.pending, trade.asked, trade.sessions = {}, {}, {}
	trade.favorMarket, trade.favorProbeAsked = nil, nil
	local ok, reason = CivvisApplyOrder(Players[0], 0,
		{ kind = "favor_market", subject = 1, verb = kind .. ":FAVOR=20;" .. (others or "2"), x = limit }, turn)
	assert(ok and reason == "favor_market_started")
	assert(trade.holdsEndTurn(turn), "hold End Turn between queued probes")
end

local function ask(other, amount)
	trade.favorMarketTick()
	assert(open and open.target == other, "a fair quote needs the requested rival")
	assert(outgoing[other].amount == amount, "the host receives the priced lot")
	CivvisOnDiplomacyStatement(0, other, { SessionID = open.id, StatementType = "MAKE_DEAL" })
	assert(sends[#sends][1] == "equalize")
end

local function reply(other, items, action)
	incoming = items
	local before = #sends
	CivvisOnIncomingDeal(other, 0, action or "adjusted")
	assert(#sends == before and open, "parallel incoming-deal callback cannot accept")
	CivvisOnDiplomacyStatement(other, 0, { SessionID = open.id, StatementType = "MAKE_DEAL",
		DealAction = action or "adjusted", RespondingToDealAction = "equalize" })
	assert(open == nil)
end

-- For the same 20 Favor, 3 Gold/turn for 30 turns is a 90-Gold contract.
-- A low first offer is never accepted and the selected rival is re-quoted.
start("sell", 40)
ask(1, 20)
trade.favorMarketTick()
assert(#asks == 1)
reply(1, quote(false, 1, 20, 1, 0))
ask(2, 20)
reply(2, quote(false, 2, 20, 3, 30))
assert(#sends == 2, "quotes never execute")
assert(next(trade.asked) == nil, "price checks do not cool down the ordinary market")
ask(2, 20)
reply(2, quote(false, 2, 20, 3, 30))
assert(#sends == 4 and sends[4][1] == "accepted" and sends[4][2] == 2)
trade.favorMarketTick()
assert(trade.favorMarket == nil)

-- A favorable quote that deteriorates at commit is not a fill.
start("buy", 120)
ask(1, 20)
reply(1, quote(true, 1, 20, 3, 30))
ask(2, 20)
reply(2, quote(true, 2, 20, 1, 0))
ask(2, 20)
reply(2, quote(true, 2, 20, 3, 30))
assert(#sends == 3)

-- Normalize clipped purchases per point, not by sticker price. Reject a
-- quote with extra goods and skip human seats even if included by the planner.
start("buy", 80, "2,3")
caps[1] = 10
ask(1, 10)
reply(1, quote(true, 1, 10, 25, 0, true))
ask(2, 20)
reply(2, quote(true, 2, 20, 2, 15))
trade.favorMarketTick()
assert(open == nil and #asks == 2)
ask(2, 20)
cash = 120
reply(2, quote(true, 2, 20, 30, 0))
assert(#sends == 3, "enforce the current cash reserve on commit")

start("buy", 80)
caps[1] = 10
ask(1, 10)
reply(1, quote(true, 1, 10, 21, 0))
ask(2, 20)
reply(2, quote(true, 2, 20, 2, 20))
ask(2, 20)
reply(2, quote(true, 2, 20, 2, 20))
assert(#sends == 4 and sends[4][2] == 2, "40 for 20 beats 21 for 10")

-- A late opening gets no request. A disconnected or unanswered session
-- aborts the scan instead of opening another behind it.
start("sell", 5)
trade.favorMarketTick()
local id = open.id
now = now + 4
assert(not trade.holdsEndTurn(turn), "the market cannot extend the normal opening timeout")
turn = turn + 1
CivvisOnDiplomacyStatement(0, 1, { SessionID = id, StatementType = "MAKE_DEAL" })
trade.favorMarketTick()
assert(#sends == 0 and #asks == 1 and open == nil and trade.favorMarket == nil)
realPrint("quick_deals_favor_test: ok")
