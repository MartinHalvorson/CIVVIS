-- Offline regression for the luxury ask's own retry wait. The mod kept one
-- `TradeRetryTurns` marker a rival for every deal, so the Favor sale of turn 3
-- of the six-turn deal week refused the luxury ask of turn 4 to the same rival
-- as `buy_cooldown`: 423 of them in 203 live games of 2026-12-11 to 12-23.
--
-- The orders below are the recorded ones of two games, put through the real
-- sell and buy arms: civvis-t12-20261222T183345Z t93-t108 (rival 2, Favor sale
-- answered with 2 Gold, then the luxury swap; and the Iron sale of t108 that
-- the luxury ask of t106 refused) and civvis-t12-20261222T181724Z
-- t135-t136 (rival 3, a Great Work ask that opened no session, then the swap).
--
-- What the wait must still stop: a second luxury ask inside three turns, a
-- second deal with one rival in one turn, an ask over a deal in flight, every
-- other purchase, and a luxury ask paid in strategics (its rule,
-- `luxury-asks-pay-in-strategics-2`, is on trial and must not change).
--
-- Run: lua5.1 tools/civ6_control/mod/deal_luxury_wait_test.lua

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
	DealSessions = true, DealSessionHoldSeconds = 4, DealSessionStandDown = 3 }

local events = {}
local realPrint = print
print = function(line)
	if type(line) == "string" and (line:find('"kind":"deal_', 1, true)
			or line:find('"kind":"counter_', 1, true)) then
		events[#events + 1] = line
	end
end

local holds = {}
LuaEvents = setmetatable({
	CivvisDealSession = function(subject, open, seconds)
		holds[#holds + 1] = { subject = subject, open = open, seconds = seconds }
	end,
}, { __index = function() return stub() end })

DealDirection = { OUTGOING = "outgoing", INCOMING = "incoming" }
DealItemTypes = { RESOURCES = "resources", FAVOR = "favor", GOLD = "gold",
	AGREEMENTS = "agreements", GREATWORK = "greatwork" }
DealAgreementTypes = { MAKE_PEACE = "make_peace", OPEN_BORDERS = "open_borders" }
DealProposalAction = {
	PENDING = "pending", PROPOSED = "proposed", ACCEPTED = "accepted", REJECTED = "rejected",
	ADJUSTED = "adjusted", EQUALIZE = "equalize", EQUALIZE_FAILED = "equalize_failed",
}
-- Their Jade (18) is the luxury we lack; our Truffles (31) the spare we swap.
local resourceRows = {
	RESOURCE_JADE = { ResourceType = "RESOURCE_JADE", Index = 18, ResourceClassType = "RESOURCECLASS_LUXURY" },
	RESOURCE_AMBER = { ResourceType = "RESOURCE_AMBER", Index = 19, ResourceClassType = "RESOURCECLASS_LUXURY" },
	RESOURCE_TRUFFLES = { ResourceType = "RESOURCE_TRUFFLES", Index = 31, ResourceClassType = "RESOURCECLASS_LUXURY" },
	RESOURCE_IRON = { ResourceType = "RESOURCE_IRON", Index = 43, ResourceClassType = "RESOURCECLASS_STRATEGIC" },
}
GameInfo = {
	Resources = setmetatable({}, { __index = function(_, key)
		if type(key) == "number" then
			for _, row in pairs(resourceRows) do if row.Index == key then return row end end
			return nil
		end
		return resourceRows[key]
	end }),
	Resource_Consumption = { RESOURCE_IRON = { Accumulate = true } },
	GreatWorks = {},
}
local TURN = 120
Game = {
	GetLocalPlayer = function() return 7 end,
	GetCurrentGameTurn = function() return TURN end,
}

local sessions = { requested = {}, closed = {} }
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
local trade = rawget(_G, "CivvisTrade")
assert(type(applyOrder) == "function" and type(onStatement) == "function"
	and type(trade) == "table", "CivvisControlAgent.lua did not export the session lane")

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

-- The engine's part: any rival, our seat (7), `opts.incoming` the rival's
-- working deal when it answers.
local function fixture(opts)
	local state = { sends = {}, items = {}, pending = false,
		dealsEqual = opts.dealsEqual ~= false, gold = opts.gold or 400 }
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
		function item:GetMaxAmount() return 999 end
		function item:IsValid() return true end
		function item:GetID() return self.id end
		return item
	end
	local outgoing = {}
	function outgoing:AddItemOfType(kind, owner)
		local item = newItem(kind); item.owner = owner
		state.items[#state.items + 1] = item
		return item
	end
	function outgoing:Validate() end
	function outgoing:IsValid() return true end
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
		GetPossibleDealItems = function(owner, other, kind)
			if kind ~= DealItemTypes.RESOURCES then return {} end
			if owner ~= 7 then
				return opts.theirTable or { { ForType = 18, MaxAmount = 2, IsValid = true } }
			end
			return { { ForType = 31, MaxAmount = 3, IsValid = true },
				{ ForType = 43, MaxAmount = 20, IsValid = true } }
		end,
		CopyIncomingToOutgoingWorkingDeal = function() state.copied = true end,
		AreWorkingDealsEqual = function() return state.dealsEqual end,
		SendWorkingDeal = function(action, pid, subject)
			state.sends[#state.sends + 1] = { action, pid, subject, holds = #holds }
			if opts.onSend ~= nil then opts.onSend(action) end
		end,
	}
	local owned = { [18] = 0, [19] = 0, [31] = 3, [43] = 0 }
	local player = {
		GetDiplomacy = function()
			return {
				HasMet = function() return true end,
				IsAtWarWith = function() return false end,
				HasOpenBordersFrom = function() return false end,
			}
		end,
		GetTreasury = function() return { GetGoldBalance = function() return state.gold end } end,
		GetResources = function()
			return { GetResourceAmount = function(_, forType) return owned[forType] end }
		end,
	}
	Players = setmetatable({ [7] = player }, {
		__index = function() return { IsMajor = function() return true end } end,
	})
	return state, player
end

local function reset()
	trade.pending, trade.asked, trade.sessions = {}, {}, {}
	trade.unanswered, trade.disabled, trade.turnHold = 0, false, nil
	sessions.requested, sessions.closed = {}, {}
	events, holds = {}, {}
end
local function open()
	onStatement(7, 3, { StatementType = "MAKE_DEAL", SessionID = 901 })
end
local function answer(action)
	onStatement(3, 7, { StatementType = "MAKE_DEAL", SessionID = 901, DealAction = action })
end


-- The mod's sell arm reads the Favor item's own maximum (999 in the fixture).
local JADE = { { ForType = 18, MaxAmount = 2, IsValid = true } }
local function order(rival, turn, kind, verb, x)
	TURN = turn
	local before = #sessions.requested
	local _, player = fixture({ theirTable = JADE })
	local ok, why = applyOrder(player, 7,
		{ kind = kind, subject = tostring(rival), verb = verb, x = x, y = 0 }, turn)
	return ok, why, #sessions.requested - before
end
-- The rival answers and the session closes, as it did the same turn live.
local function settle(rival)
	trade.pending[rival], trade.sessions[rival] = nil, nil
end
GameInfo.GreatWorks = {}

-- civvis-t12-20261222T183345Z, rival 2.
reset()
local ok, why, opened = order(2, 93, "sell", "FAVOR=93", 168)
check("t93: the Favor sale is asked", why, "sell_asked")
check("t93: the shared marker is set", trade.asked[2], 93)
settle(2)
ok, why, opened = order(2, 94, "buy", "LUXURY_ANY;RESOURCE_TRUFFLES=1", 265)
check("t94: the luxury swap is asked the turn after (was buy_cooldown)", why, "buy_asked")
check("t94: one session opens", opened, 1)
check("t94: it asks for the luxury we lack", trade.pending[2] and trade.pending[2].want, "RESOURCES:18")
settle(2)
ok, why, opened = order(2, 96, "buy", "LUXURY_ANY", 265)
check("two turns after a luxury ask the next one waits", why, "buy_cooldown")
check("and opens nothing", opened, 0)
ok, why = order(2, 99, "sell", "FAVOR=130", 234)
check("t99: the Favor sale is asked again", why, "sell_asked")
settle(2)
ok, why = order(2, 100, "buy", "LUXURY_ANY;RESOURCE_TRUFFLES=1", 265)
check("t100: the luxury swap is asked again (was buy_cooldown)", why, "buy_asked")
settle(2)
ok, why = order(2, 106, "buy", "LUXURY_ANY", 265)
check("t106: a luxury is asked for again", why, "buy_asked")
settle(2)
ok, why = order(2, 108, "sell", "RESOURCE_IRON=10", 200)
check("t108: ten Iron are offered two turns later (was sell_cooldown)", why, "sell_asked")
settle(2)
ok, why = order(2, 109, "sell", "FAVOR=130", 234)
check("a second sale still waits for the first", why, "sell_cooldown")

-- civvis-t12-20261222T181724Z, rival 3: the marker came from no deal at all.
reset()
ok, why, opened = order(3, 135, "buy", "GREATWORK_ANY", 732)
check("t135: no Great Work to ask for", why, "buy_no_great_work")
check("t135: no session opened", opened, 0)
check("t135: the shared marker is set all the same", trade.asked[3], 135)
ok, why = order(3, 136, "buy", "LUXURY_ANY;RESOURCE_TRUFFLES=1", 265)
check("t136: the luxury swap is asked (was buy_cooldown)", why, "buy_asked")

-- One deal a rival a turn, whichever arm asked first.
reset()
order(2, 94, "sell", "FAVOR=93", 168)
settle(2)
ok, why, opened = order(2, 94, "buy", "LUXURY_ANY", 265)
check("the same turn's second deal waits", why, "buy_cooldown")
check("and opens nothing", opened, 0)

reset()
order(2, 94, "buy", "LUXURY_ANY", 265)
settle(2)
ok, why = order(2, 94, "sell", "FAVOR=93", 168)
check("nor does a sale follow a luxury ask in one turn", why, "sell_cooldown")

-- A deal still in flight is never overwritten.
reset()
order(2, 93, "sell", "FAVOR=93", 168)
ok, why = order(2, 94, "buy", "LUXURY_ANY", 265)
check("an unanswered sale still holds the rival", why, "buy_pending")

-- A luxury ask that found nothing to ask for is not repeated every turn.
reset()
local _, player = fixture({ theirTable = {} })
TURN = 94
ok, why = applyOrder(player, 7, { kind = "buy", subject = "2", verb = "LUXURY_ANY", x = 265, y = 0 }, 94)
check("no luxury on their table", why, "buy_no_luxury")
ok, why = order(2, 95, "buy", "LUXURY_ANY", 265)
check("it waits before asking again", why, "buy_cooldown")

-- A rival is waited on by itself.
ok, why = order(4, 95, "buy", "LUXURY_ANY", 265)
check("another rival is asked at once", why, "buy_asked")

-- Everything else keeps the shared wait.
reset()
order(2, 93, "sell", "FAVOR=93", 168)
settle(2)
ok, why = order(2, 94, "buy", "LUXURY_ANY;RESOURCE_IRON=4", 265)
check("a luxury ask paid in strategics waits as before", why, "buy_cooldown")
ok, why = order(2, 94, "buy", "OPEN_BORDERS", 265)
check("an Open Borders ask waits as before", why, "buy_cooldown")
ok, why = order(2, 94, "buy", "RESOURCE_IRON=10", 265)
check("a strategic purchase waits as before", why, "buy_cooldown")

if failures > 0 then
	realPrint(failures .. " failure(s)")
	os.exit(1)
end
realPrint("all checks passed")
