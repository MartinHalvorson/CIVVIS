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
local turn, now, open, closing, asks, sends, outgoing, incoming, caps, cash
CivvisClock.now = function() return now end
Game = {
	GetLocalPlayer = function() return 0 end,
	GetCurrentGameTurn = function() return turn end,
}
DealDirection = { OUTGOING = "outgoing", INCOMING = "incoming" }
DealItemTypes = { FAVOR = "favor", GOLD = "gold", RESOURCES = "resources" }
DealProposalAction = { EQUALIZE = "equalize", ACCEPTED = "accepted",
	ADJUSTED = "adjusted", REJECTED = "rejected" }
DiplomacyResponseTypes = { INITIAL = 1, ACKNOWLEDGE = 2 }
DiplomacyManager = {
	GetKeyName = function(key) return key end,
	FindOpenSessionID = function(_, other)
		local visible = open or closing
		return visible and visible.target == other and visible.id or nil
	end,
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

local function item(kind, owner, amount, duration, value)
	return {
		GetValueType = function() return value end,
		GetFromPlayerID = function() return owner end,
		GetType = function() return kind end,
		GetAmount = function() return amount end,
		GetDuration = function() return duration end,
	}
end
local function quote(buy, other, amount, gold, duration, extra, asset)
	local payer, owner = buy and 0 or other, buy and other or 0
	local list = { asset or item("favor", owner, amount, 0), item("gold", payer, gold, duration) }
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
				assert(kind == "favor" or kind == "resources")
				self.owner = owner
				return {
					SetValueType = function(_, value) self.value = value end,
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

local function reset()
	turn, now, cash = 70, 100, 500
	closing = nil
	open, asks, sends, outgoing, incoming, caps = nil, {}, {}, {}, nil, {}
	trade.pending, trade.asked, trade.sessions = {}, {}, {}
	trade.favorMarket, trade.favorProbeAsked, trade.luxuryProbeAsked = nil, nil, nil
end
local function start(kind, limit, others)
	reset()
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

-- T123133Z turn 63. The last rival pays six per turn against three for
-- 20 Favor. The engine can still expose its session after CloseSession.
local function lastBid()
	start("sell", 30)
	ask(1, 20)
	reply(1, quote(false, 1, 20, 3, 30))
	ask(2, 20)
	closing = open
	reply(2, quote(false, 2, 20, 6, 30))
	trade.favorMarketTick()
end
lastBid()
assert(trade.favorMarket and trade.holdsEndTurn(turn), "keep the best bid while its probe closes")
trade.favorMarketTick()
local _, waits = table.concat(lines, "\n"):gsub("quote_closing", "")
assert(waits == 1, "report the handoff once")
assert(next(trade.pending) == nil and next(trade.asked) == nil and next(trade.sessions) == nil)
assert(#asks == 2 and #sends == 2 and not open, "no duplicate ask or early acceptance")
closing = nil
ask(2, 20)
reply(2, quote(false, 2, 20, 6, 30))
assert(#asks == 3 and #sends == 4 and sends[4][1] == "accepted" and sends[4][2] == 2)

lastBid()
now = now + 6
assert(not trade.holdsEndTurn(turn), "the original deadline still bounds the handoff")
trade.favorMarketTick()
assert(not trade.favorMarket and #asks == 2 and #sends == 2)
lastBid()
turn = turn + 1
closing = nil
trade.favorMarketTick()
assert(not trade.favorMarket and #asks == 2 and #sends == 2, "do not carry an offer into a new turn")
lastBid()
closing = { target = 2, id = 90 }
trade.favorMarketTick()
closing = nil
trade.favorMarketTick()
assert(not trade.favorMarket and #asks == 2 and #sends == 2, "leave another session alone")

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

-- The same serial session owner can sell one spare for 30 turns. The
-- catalogue and net holdings can each change between bids.
local silk = { ResourceClassType = "RESOURCECLASS_LUXURY", ResourceType = "RESOURCE_SILK", Index = 17 }
GameInfo = { Resources = { [17] = silk, RESOURCE_SILK = silk,
	RESOURCE_IRON = { ResourceClassType = "RESOURCECLASS_STRATEGIC", Index = 18 } } }
local copies, available
Players[0].GetResources = function()
	return { GetResourceAmount = function(_, id) assert(id == 17); return copies end }
end
DealManager.GetPossibleDealItems = function(from, other, kind, draft)
	assert(from == 0 and kind == "resources" and draft == outgoing[other])
	return { { ForType = 17, IsValid = true, MaxAmount = available } }
end
do
	-- Read the real exporter with no luxury on the rival's side.
	local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
	local source = file:read("*a"); file:close()
	local expression = assert(source:match("our_tradeable_resources = (try%(function%(%).-end, nil%)),"))
	local read = assert(loadstring("return " .. expression))
	local env = setmetatable({
		cfg = CivvisControlConfig, player = Players[0], pid = 0, otherId = 2, theirLuxuries = {},
		turn = 71, frame = 0, try = function(f) return f() end,
	}, { __index = _G })
	setfenv(read, env)
	reset()
	available = 1
	assert(read().RESOURCE_SILK == 1 and #asks == 0)
	env.frame = 1
	assert(read() == nil, "combat replans do not read another catalogue")
	env.frame, env.turn = 0, 70
	assert(read() == nil, "preserve the swap window")
	env.turn = 68
	assert(read().RESOURCE_SILK == 1, "the strategics' own market turn")
end
local function sale(others, stock, resource)
	reset()
	turn, copies, available = 71, stock or 2, 1
	trade.favorProbeAsked = { [1] = 69, [2] = 69 }
	return CivvisApplyOrder(Players[0], 0, { kind = "luxury_market", subject = 1,
		verb = (resource or "RESOURCE_SILK") .. ";" .. others, x = 50 }, turn)
end
local function bid(other, gold, duration, asset)
	reply(other, quote(false, other, 1, gold, duration, false, asset or item("resources", 0, 1, 30, 17)))
end
-- T113524Z turn 47. The final bidder offers 5 Gold per turn for Silk.
assert(sale("2"))
ask(1, 1)
bid(1, 2, 0)
ask(2, 1)
closing = open
bid(2, 5, 30)
trade.favorMarketTick()
assert(trade.favorMarket and not open and #asks == 2)
closing = nil
ask(2, 1)
bid(2, 4, 30)
assert(#sends == 3, "even after a delay, a lower re-quote is refused")

assert(not sale("2", 1), "keep the last copy")
assert(not sale("2", 3, "RESOURCE_IRON"), "a strategic names its lot")
assert(sale("2,3"))
ask(1, 1)
assert(outgoing[1].value == 17 and outgoing[1].owner == 0 and outgoing[1].duration == 30)
bid(1, 3, 30)
ask(2, 1)
bid(2, 80, 0)
trade.favorMarketTick()
assert(not open and #asks == 2, "never open the AI auction with a human seat")
ask(2, 1)
bid(2, 80, 0)
assert(#sends == 4 and sends[4][1] == "accepted" and sends[4][2] == 2,
	"80 now beats three per turn at the resource discount")
assert(table.concat(lines, "\n"):find("RESOURCE_SILK=1x30", 1, true))
assert(trade.favorProbeAsked[1] == 69, "luxury quotes leave the favor market alone")
for _, asset in ipairs({ item("resources", 0, 1, 30, 18), item("resources", 0, 2, 30, 17),
		item("resources", 0, 1, 0, 17), item("favor", 0, 1, 0), item("resources", 1, 1, 30, 17) }) do
	assert(sale(""))
	ask(1, 1)
	bid(1, 500, 0, asset)
	trade.favorMarketTick()
	assert(#asks == 1 and #sends == 1 and not trade.favorMarket, "reject substituted terms")
end
assert(sale(""))
ask(1, 1)
bid(1, 1, 30)
trade.favorMarketTick()
assert(#sends == 1 and not trade.favorMarket, "do not undersell")
assert(sale(""))
ask(1, 1)
bid(1, 4, 30)
available = 0
trade.favorMarketTick()
assert(#sends == 1 and not open, "the re-quote needs a transferable copy")
assert(sale(""))
ask(1, 1)
bid(1, 4, 30)
ask(1, 1)
copies = 1
bid(1, 4, 30)
assert(#sends == 2, "check stock a final time before accepting")
assert(sale(""))
ask(1, 1)
bid(1, 4, 30)
ask(1, 1)
bid(1, 3, 30)
assert(#sends == 2, "reject a deteriorated bid even if still above the floor")

-- civvis-t12-20261222T130815Z t178-179: rivals 5, 3 and 1 were asked to sell a
-- luxury, and the next turn's sale of three spare Silk priced none of them,
-- because the ask had put all three on the retry wait. Here rivals 1 and 2.
local function waiting(at, luxuryAt)
	trade.asked = { [1] = at, [2] = at, ["luxury:1"] = luxuryAt, ["luxury:2"] = luxuryAt }
end
assert(sale("2", 3))
waiting(70, 70)
ask(1, 1)
bid(1, 2, 0)
ask(2, 1)
bid(2, 5, 30)
ask(2, 1)
bid(2, 5, 30)
assert(#sends == 4 and sends[4][1] == "accepted" and sends[4][2] == 2,
	"yesterday's luxury ask does not hold up today's sale")
for name, case in pairs({
	["a Favor sale two turns ago"] = { 69, nil },
	["a Favor sale after an older luxury ask"] = { 70, 64 },
	["a luxury ask of this very turn"] = { 71, 71 },
}) do
	assert(sale("2", 3))
	waiting(case[1], case[2])
	trade.favorMarketTick()
	trade.favorMarketTick()
	assert(#asks == 0, name .. " still holds the rival")
end

-- A strategic lot leaves the stockpile at once, all ten or none, and only
-- above the ten units kept back.
local iron = GameInfo.Resources.RESOURCE_IRON
iron.ResourceType, GameInfo.Resources[18] = "RESOURCE_IRON", iron
GameInfo.Resource_Consumption = { RESOURCE_IRON = { Accumulate = true } }
local stock, room = 30, { [1] = 40, [2] = 40 }
Players[0].GetResources = function()
	return { GetResourceAmount = function(_, id) assert(id == 18); return stock end }
end
DealManager.GetPossibleDealItems = function(_, other)
	return { { ForType = 18, IsValid = true, MaxAmount = room[other] } }
end
local function lot(verb, held)
	reset()
	turn, stock, room = 71, held or 30, { [1] = 40, [2] = 40 }
	return CivvisApplyOrder(Players[0], 0,
		{ kind = "luxury_market", subject = 1, verb = verb, x = 100 }, turn)
end
local function offered(other, gold, duration, asset)
	reply(other, quote(false, other, 10, gold, duration, false, asset or item("resources", 0, 10, 0, 18)))
end
assert(not lot("RESOURCE_IRON=10;2", 19), "ten stay home")
assert(not lot("RESOURCE_IRON=9;2"), "never a part lot")
assert(not lot("RESOURCE_SILK=2;2"), "one luxury at a time")
assert(lot("RESOURCE_IRON=10;2"))
ask(1, 10)
assert(outgoing[1].value == 18 and outgoing[1].owner == 0 and outgoing[1].duration == 0)
offered(1, 120, 0)
ask(2, 10)
offered(2, 8, 30)
ask(2, 10)
offered(2, 8, 30)
assert(#sends == 4 and sends[4][1] == "accepted" and sends[4][2] == 2, "200 over 30 turns beats 120")
local said = table.concat(lines, "\n")
assert(said:find("RESOURCE_IRON=10x0", 1, true) and said:find("strategic_market_quote", 1, true))
assert(lot("RESOURCE_IRON=10;"))
ask(1, 10)
offered(1, 99, 0)
trade.favorMarketTick()
assert(#sends == 1 and not trade.favorMarket, "not under the floor")
for _, asset in ipairs({ item("resources", 0, 11, 0, 18), item("resources", 0, 10, 30, 18),
		item("resources", 0, 10, 0, 17), item("resources", 1, 10, 0, 18) }) do
	assert(lot("RESOURCE_IRON=10;"))
	ask(1, 10)
	offered(1, 900, 0, asset)
	trade.favorMarketTick()
	assert(#sends == 1 and not trade.favorMarket, "reject substituted strategic terms")
end
assert(lot("RESOURCE_IRON=10;2"))
room[1] = 9
trade.favorMarketTick()
assert(#asks == 0, "no room for the lot, no session")
ask(2, 10)
offered(2, 150, 0)
ask(2, 10)
stock = 19
offered(2, 150, 0)
assert(#sends == 2, "the stock is read a last time before accepting")

-- What a city of ours is worth to a rival: asked, written down, never sold.
do
	local cfg = CivvisControlConfig
	cfg.CityPriceAsk, cfg.CivvisDecides = true, true
	DealItemTypes.CITIES = "cities"
	DefenseTypes = { DISTRICT_GARRISON = "garrison", DISTRICT_OUTER = "outer" }
	local towns, verdict, atWar, blows
	Map = { GetPlot = function(x) return x end }
	CityManager = { GetDistrictAt = function(x)
		return setmetatable({ GetDamage = function(_, pool) return pool == "garrison" and (blows[x] or 0) or 0 end },
			{ __index = function() return function() return 0 end end })
	end }
	Players[0].GetCities = function()
		return { Members = function() return ipairs(towns) end }
	end
	Players[0].GetDiplomacy = function() return {
		HasMet = function() return true end, IsAtWarWith = function(_, id) return id == atWar end,
	} end
	local income = { 40, 300, 900 }
	for id = 1, 3 do
		Players[id].GetID = function() return id end
		Players[id].GetTreasury = function() return { GetGoldYield = function() return income[id] end } end
	end
	Players[0].GetID = function() return 0 end
	PlayerManager = { GetAliveMajors = function() return { Players[0], Players[1], Players[2], Players[3] } end }
	local function town(id, people, capital)
		return { GetID = function() return id end, GetName = function() return "T" .. id end,
			GetPopulation = function() return people end, IsCapital = function() return capital end,
			GetX = function() return id end, GetY = function() return 0 end }
	end
	DealManager.GetPossibleDealItems = function(from, _, kind)
		assert(from == 0 and kind == "cities")
		local list = {}
		for _, city in ipairs(towns) do
			list[#list + 1] = { ForType = city.GetID(), SubType = 0, IsValid = verdict == nil,
				ValidationResult = verdict }
		end
		return list
	end
	DealManager.GetWorkingDeal = function(direction, _, other)
		if direction == "incoming" then return incoming end
		if not outgoing[other] then
			outgoing[other] = { IsValid = function() return true end, Validate = function() end,
				AddItemOfType = function(self, kind, owner, to, sub, id)
					assert(kind == "cities" and owner == 0 and to == other and sub == 0)
					self.amount, self.city = 1, id
					return { SetSubType = function() end, SetValueType = function(_, v) assert(v == id) end,
						IsValid = function(_, deal) return deal == self end }
				end }
		end
		return outgoing[other]
	end
	local function begin(at, damage)
		reset()
		turn, atWar, verdict, blows = at, nil, nil, damage or {}
		towns = { town(1, 1, true), town(2, 5, false), town(3, 2, false) }
		trade.cityProbeAsked, trade.cityPriceTurn, trade.cityPriceSilent = nil, nil, nil
		trade.unanswered, lines = 0, {}
		trade.cityPriceStart(0, turn)
	end
	local function price(other, action)
		reply(other, quote(false, other, 1, 12, 30, false, item("cities", 0, 0, 0, 3)), action)
	end
	local function log() return table.concat(lines, "\n") end

	begin(50)
	assert(trade.holdsEndTurn(turn), "the turn waits for the answers")
	ask(2, 1) -- The richest rival first, and never the human in seat 3.
	assert(outgoing[2].city == 3, "the smallest town, not the capital")
	price(2)
	ask(1, 1)
	price(1, "accepted")
	for _ = 1, 3 do trade.favorMarketTick() end
	assert(trade.favorMarket == nil and not open and #asks == 2, "each rival is asked once")
	assert(#sends == 2 and sends[1][1] == "equalize" and sends[2][1] == "equalize", "a city is never sold")
	assert(next(outgoing) == nil and next(trade.pending) == nil and next(trade.asked) == nil)
	assert(not trade.holdsEndTurn(turn))
	local _, quotes = log():gsub("city_price_quote", "")
	assert(quotes == 2 and log():find('"gold_per_turn": *12') and log():find('"city": *3'), log())
	trade.cityPriceStart(0, turn)
	assert(trade.favorMarket == nil, "once a turn")

	-- A town under fire goes first, and every fifth turn.
	begin(55)
	assert(trade.favorMarket == nil)
	begin(55, { [2] = 60 })
	assert(trade.favorMarket.city.id == 2)
	begin(56, { [2] = 60 })
	assert(trade.favorMarket == nil)

	-- A town the host will not list is written down with the reason.
	begin(60)
	verdict = 7
	trade.favorMarketTick()
	trade.favorMarketTick()
	trade.favorMarketTick()
	assert(#asks == 0 and trade.favorMarket == nil and log():find('"reason": *"7"'), log())

	-- Silence ends the question and leaves the lane for peace asks alone.
	begin(70)
	trade.favorMarketTick()
	trade.abandon(2, "session_closed")
	assert(trade.unanswered == 0 and trade.cityPriceSilent and not trade.disabled)
	open, trade.turnHold, trade.favorMarket = nil, nil, nil
	turn = 80
	trade.cityPriceStart(0, turn)
	assert(trade.favorMarket == nil, "a silent game is not asked again")

	-- Off unless asked for, before turn 40, behind another deal, and in Hot Seat.
	begin(30)
	assert(trade.favorMarket == nil)
	for key, value in pairs({ CityPriceAsk = false, Hotseat = true, DealSessions = "peace" }) do
		local was = cfg[key]
		cfg[key] = value
		begin(50)
		assert(trade.favorMarket == nil, key)
		cfg[key] = was
	end
	reset()
	turn, trade.cityPriceTurn, trade.cityPriceSilent = 50, nil, nil
	trade.pending[1] = { turn = 50 }
	trade.cityPriceStart(0, turn)
	assert(trade.favorMarket == nil and trade.cityPriceTurn == nil, "asked once the other deal is done")
end
realPrint("quick_deals_favor_test: ok")
