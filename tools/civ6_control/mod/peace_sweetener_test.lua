-- Offline regression for the hotseat peace offer that carries a small
-- multi-turn Gold payment (`CivvisPeaceSweetener`).
--
-- Run: lua5.1 tools/civ6_control/mod/peace_sweetener_test.lua
--
-- Hotseat rhai5-match-20261217T013828Z: nothing answers an RHAI rival's
-- counter in hotseat, and several counters asked only a few Gold beyond
-- peace (Cree's turn-124 one: 3 Gold and 1 Gold a turn for 30 turns). The
-- item is built the way the shipped screen builds multi-turn Gold
-- (Expansion2 DiplomacyDealView.lua OnClickAvailableMultiTurnGold :936-946):
-- AddItemOfType(GOLD, from), SetDuration first, the amount clipped to
-- GetMaxAmount. The budget is #7966's for a counter we pay: net income at
-- least ten times the rate, a treasury of thirty times it.

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
local exported = { CivvisPeaceSweetener = true, CivvisApplyOrder = true, CivvisK = true }
setmetatable(_G, { __index = function(_, key)
	if exported[key] then return rawget(_G, key); end
	return stub()
end })

CivvisControlConfig = { PeaceRetryTurns = 5, DealSessions = false }

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
local sweeten = rawget(_G, "CivvisPeaceSweetener")
assert(type(sweeten) == "function", "CivvisControlAgent.lua did not export CivvisPeaceSweetener")
local applyOrder = rawget(_G, "CivvisApplyOrder")
assert(type(applyOrder) == "function", "CivvisControlAgent.lua did not export CivvisApplyOrder")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end

local US, RIVAL = 0, 1
DealItemTypes = { AGREEMENTS = "agreements", GOLD = "gold", CITIES = "cities" }
DealAgreementTypes = { MAKE_PEACE = "make_peace" }
DealDirection = { OUTGOING = "outgoing" }
DealProposalAction = { PROPOSED = "proposed" }
local function none() return function() return nil end end
Players = setmetatable({
	[US] = { GetCities = function() return { Members = none } end,
		IsMajor = function() return true end },
	[RIVAL] = { GetCities = function() return { FindID = function() return nil end,
		Members = none } end, IsMajor = function() return true end },
}, { __index = function() return { IsMajor = function() return true end } end })

-- A treasury: Gold yield, maintenance and balance.
local function player(yield, upkeep, balance)
	return {
		GetDiplomacy = function() return { IsAtWarWith = function() return true end } end,
		GetTreasury = function()
			return {
				GetGoldYield = function() return yield end,
				GetTotalMaintenance = function() return upkeep end,
				GetGoldBalance = function() return balance end,
			}
		end,
	}
end

-- A working deal that records its Gold items. `opts.max` is the item's
-- GetMaxAmount, `opts.itemInvalid` makes the item refuse, `opts.dealRefusesGold`
-- makes the whole deal invalid while a Gold item stands in it, `opts.throw`
-- raises inside the item.
local function deal(opts)
	opts = opts or {}
	local d = { gold = {}, removed = {}, items = {} }
	local nextId = 100
	function d:AddItemOfType(kind, from)
		d.items[#d.items + 1] = kind
		if kind == DealItemTypes.AGREEMENTS then
			return { SetSubType = function() end, SetLocked = function() end }
		end
		if kind ~= DealItemTypes.GOLD then return nil end
		nextId = nextId + 1
		local entry = { id = nextId, from = from }
		d.gold[#d.gold + 1] = entry
		return {
			SetDuration = function(_, v)
				if opts.throw then error("engine refused") end
				entry.duration = v
			end,
			GetMaxAmount = function() return opts.max or 1000 end,
			SetAmount = function(_, v) entry.amount = v end,
			IsValid = function() return not opts.itemInvalid end,
			GetID = function() return entry.id end,
		}
	end
	function d:RemoveItemByID(id)
		d.removed[#d.removed + 1] = id
		for i, entry in ipairs(d.gold) do
			if entry.id == id then table.remove(d.gold, i) break end
		end
	end
	function d:Validate() end
	function d:IsValid() return not (opts.dealRefusesGold and #d.gold > 0) end
	return d
end

-- The rate: the most `HotseatPeaceSweetenerGpt` allows (3) that the budget
-- carries, from our side, for 30 turns.
local d = deal()
local rate, id = sweeten(d, US, player(50, 10, 500), 0)
check("a rich seat pays the full rate", rate, 3)
check("the item's id is returned", id, 101)
check("one Gold item", #d.gold, 1)
check("paid from our side", d.gold[1] and d.gold[1].from, US)
check("for thirty turns", d.gold[1] and d.gold[1].duration, 30)
check("at the rate", d.gold[1] and d.gold[1].amount, 3)

check("income 20 carries 2 a turn", (sweeten(deal(), US, player(30, 10, 500), 0)), 2)
check("income 9 carries nothing", (sweeten(deal(), US, player(19, 10, 500), 0)), 0)
d = deal()
sweeten(d, US, player(19, 10, 500), 0)
check("and adds no item", #d.gold, 0)
check("a 60 Gold treasury carries 2 a turn", (sweeten(deal(), US, player(50, 0, 60), 0)), 2)
check("a tribute on the same offer comes first", (sweeten(deal(), US, player(50, 0, 60), 40)), 0)
check("the item's own maximum caps it", (sweeten(deal({ max = 1 }), US, player(50, 0, 500), 0)), 1)
d = deal({ max = 0 })
check("a zero maximum pays nothing", (sweeten(d, US, player(50, 0, 500), 0)), 0)
check("and the empty item is removed", d.removed[1], 101)
d = deal({ itemInvalid = true })
check("an item the engine refuses pays nothing", (sweeten(d, US, player(50, 0, 500), 0)), 0)
check("and is removed", d.removed[1], 101)
CivvisControlConfig.HotseatPeaceSweetenerGpt = 5
check("the configured rate", (sweeten(deal(), US, player(100, 0, 1000), 0)), 5)
CivvisControlConfig.HotseatPeaceSweetenerGpt = 0
check("a zero rate pays nothing", (sweeten(deal(), US, player(100, 0, 1000), 0)), 0)
CivvisControlConfig.HotseatPeaceSweetenerGpt = nil

-- The order arm: a hotseat peace offer carries the payment before the send.
local sent
DealManager = {
	GetPossibleDealItems = function() return nil end,
	HasPendingDeal = function() return false end,
	ClearWorkingDeal = function() end,
	SendWorkingDeal = function(action) sent = action end,
}
local function peace(d, who, turn, y, x)
	DealManager.GetWorkingDeal = function() return d end
	sent = nil
	return applyOrder(who, US, { kind = "peace", subject = tostring(RIVAL), y = y, x = x }, turn)
end
local rich = player(50, 10, 500)

-- The rival is one of the computer's: a seat's offer goes out in a session.
rawget(Players, RIVAL).IsHuman = function() return false end
CivvisControlConfig.Hotseat = true
-- The Series 5 lobby bars Gold and cities. The first offer can otherwise
-- pay each turn even with a zero cap. A later one can add a lump sum too.
do
	local switches = { NO_TRADING_GOLD = true, NO_TRADING_CITIES = 1 }
	local config = rawget(_G, "GameConfiguration")
	GameConfiguration = { GetValue = function(key) return switches[key] end }
	local queries, possible = 0, DealManager.GetPossibleDealItems
	DealManager.GetPossibleDealItems = function(_, _, kind)
		if kind == DealItemTypes.CITIES then queries = queries + 1 end
	end
	local first, retry, city, all = deal(), deal(), deal(), deal()
	check("white peace is still sent", peace(first, rich, 10), true)
	check("no payment each turn", #first.gold, 0)
	check("a retry still goes out", peace(retry, rich, 16, 0, 67), true)
	check("no payment or tribute on a retry", #retry.gold, 0)
	switches.NO_TRADING_GOLD = nil
	check("a city order can still make peace", peace(city, rich, 28, 1), true)
	check("a barred city request does not become a gift", #city.gold, 0)
	check("no towns asked for or ceded", queries, 0)
	switches = { DIPLOMATIC_DEAL = 1 }
	check("the general trade ban permits peace", peace(all, rich, 34, 0, 67), true)
	check("without any payment", #all.gold, 0)
	check("without any city", queries, 0)
	DealManager.GetPossibleDealItems = possible
	GameConfiguration = config
end
local hot = deal()
local ok, reason = peace(hot, rich, 49)
check("hotseat peace submits", ok, true)
check("hotseat peace reason", reason, "peace_submitted")
check("hotseat peace is a proposal", sent, "proposed")
check("hotseat peace carries the payment", #hot.gold, 1)
check("of 3 a turn", hot.gold[1] and hot.gold[1].amount, 3)

CivvisControlConfig.HotseatPeaceSweetener = false
local off = deal()
ok = peace(off, rich, 55)
check("switched off: still submits", ok, true)
check("switched off: no payment", #off.gold, 0)
CivvisControlConfig.HotseatPeaceSweetener = nil

local ask = deal()
ok = peace(ask, rich, 67, 1)
check("a city ask still submits", ok, true)
check("a city ask carries no payment", #ask.gold, 0)

local poor = deal()
ok = peace(poor, player(5, 10, 0), 73)
check("a poor seat still submits", ok, true)
check("a poor seat pays nothing", #poor.gold, 0)

local refused = deal({ dealRefusesGold = true })
ok = peace(refused, rich, 79)
check("a deal that will not take the payment still submits", ok, true)
check("without the payment", #refused.gold, 0)

CivvisControlConfig.Hotseat = nil
local live = deal()
ok = peace(live, rich, 85)
check("outside hotseat: submits", ok, true)
check("outside hotseat: no payment", #live.gold, 0)

CivvisControlConfig.Hotseat = true
d = deal({ throw = true })
local threw = pcall(sweeten, d, US, rich, 0)
check("a throwing item passes the error on", threw, false)
check("after removing the half-built item", #d.gold, 0)
local broke = deal({ throw = true })
ok = peace(broke, rich, 91)
check("a throwing payment: the offer still goes out", ok, true)
check("a proposal", sent, "proposed")
check("without the half-built item", #broke.gold, 0)
local after = deal()
ok = peace(after, rich, 97)
check("the next ask goes out", ok, true)
check("without a payment: the rival is marked", #after.gold, 0)

if failures > 0 then error(string.format("%d peace sweetener check(s) failed", failures)) end
print("peace sweetener: all checks passed")
