-- Hotseat: a CIVVIS seat accepts a human seat's pending peace when its own
-- plan asks for that peace (`CivvisHotseatPeaceAccept`, reached through the
-- real `applyOrder` peace arm, and `CivvisTrade.seatPeaceAnswer` in the
-- `deal` order), inside the MAKE_DEAL session the deal orders use.
--
-- Hotseat rhai5-match-20261217T051110Z: the three CIVVIS seats asked each
-- other for peace from turn 149 to 189 and every ask ended
-- `no_peace_response`; each proposal sat pending at the other seat, which
-- could neither price it nor answer it at war.
--
-- And our own offer to a seat is sent in such a session, or it is not there
-- when that seat plays (`CivvisTrade.peaceBySession`).
--
-- And an AI's pending peace is offered back on its own terms
-- (`CivvisHotseatAiPeace`): rhai5-match-20261217T100113Z's Scotland offered
-- TouristTrap peace from turn 38 while the seat's own ask sat pending beside
-- it, and every later ask returned `pending`. An AI's package may ask our
-- Favor or a strategic lump (`CivvisHotseatAiPeacePrice`): Scotland's peace
-- for 30 Favor at turns 65 and 117, Arabia's for 5 Niter at turn 153.
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_peace_accept_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function(_, key)
	if key == "CivvisTrade" or key == "CivvisApplyOrder" or key == "CivvisOnDiplomacyStatement"
			or key == "CivvisHotseatPeaceAccept" or key == "CivvisHotseatAiPeace"
			or key == "CivvisHotseatAiPeacePrice" then
		return rawget(_G, key)
	end
	return stub()
end })

-- Seat 2 is this context's; 1, 2 and 3 are CIVVIS seats, 0 the person, 4 a
-- Firaxis AI, 5 a seat we have not met.
CivvisControlConfig = { Hotseat = true, HotseatSeat = 2, HotseatSeats = { 1, 2, 3 },
	HotseatHumanSeats = { 0 }, TradeRetryTurns = 3, TradeResponseTurns = 2 }
-- Shared by every UI context in the game (`seatSaid`, `seatNote`).
ExposedMembers = {}

local events = {}
local realPrint = print
print = function(line)
	if type(line) == "string" and (line:find('"kind":"deal_', 1, true)
			or line:find('"kind":"peace_', 1, true)) then
		events[#events + 1] = line
	end
end

DealDirection = { OUTGOING = "outgoing", INCOMING = "incoming" }
DealItemTypes = { RESOURCES = "resources", FAVOR = "favor", GOLD = "gold",
	AGREEMENTS = "agreements", GREATWORK = "greatwork", CAPTIVE = "captive", CITIES = "cities" }
DealAgreementTypes = { OPEN_BORDERS = "open_borders", JOINT_WAR = "joint_war", MAKE_PEACE = "make_peace" }
DealProposalAction = { PROPOSED = "PROPOSED", ACCEPTED = "ACCEPTED", REJECTED = "REJECTED",
	ADJUSTED = "ADJUSTED", CLOSED = "CLOSED", EQUALIZE = "EQUALIZE" }
local resourceRows = {
	RESOURCE_DYES = { ResourceType = "RESOURCE_DYES", Index = 12, ResourceClassType = "RESOURCECLASS_LUXURY" },
	RESOURCE_IRON = { ResourceType = "RESOURCE_IRON", Index = 44, ResourceClassType = "RESOURCECLASS_STRATEGIC" },
	RESOURCE_NITER = { ResourceType = "RESOURCE_NITER", Index = 46, ResourceClassType = "RESOURCECLASS_STRATEGIC" },
	RESOURCE_SILK = { ResourceType = "RESOURCE_SILK", Index = 30, ResourceClassType = "RESOURCECLASS_LUXURY" },
}
GameInfo = {
	Resources = setmetatable({}, { __index = function(_, key)
		if type(key) == "number" then
			for _, row in pairs(resourceRows) do if row.Index == key then return row end end
			return nil
		end
		return resourceRows[key]
	end, __call = function() local rows, i = {}, 0
		for _, row in pairs(resourceRows) do rows[#rows + 1] = row end
		return function() i = i + 1; return rows[i] end
	end }),
	GreatWorks = { [61] = { GreatWorkType = "GREATWORK_POE_1", GreatWorkObjectType = "GREATWORKOBJECT_WRITING" } },
	Resource_Consumption = {},
}

local turn = 30
Game = {
	GetLocalPlayer = function() return 2 end,
	GetCurrentGameTurn = function() return turn end,
}
local humans = { [0] = true, [1] = true, [2] = true, [3] = true, [4] = false, [5] = true }
-- A treasury of 200 Gold with 40 a turn net: the peace budget pays up to 300
-- Gold over thirty turns.
local treasury = { GetGoldBalance = function() return 200 end, GetGoldYield = function() return 50 end,
	GetTotalMaintenance = function() return 10 end }
local noCities = { Members = function() return function() return nil end end,
	FindID = function() return nil end }
-- Cities by the player whose list they are in, then by ID: `held[4][983052]`.
local held = {}
local function citiesOf(id)
	if held[id] == nil then return noCities end
	return { Members = noCities.Members, FindID = function(_, city) return held[id][city] end }
end
-- Our Diplomatic Favor and strategic stockpile, as the turn-153 seat held them.
local favorHeld, stock = 35, { RESOURCE_NITER = 5 }
local stockpile = { GetResourceAmount = function(_, resource) return stock[resource] or 0 end }
Players = setmetatable({}, { __index = function(_, id)
	return { IsHuman = function() return humans[id] end, IsMajor = function() return true end,
		GetTreasury = function() return treasury end, GetCities = function() return citiesOf(id) end,
		GetDiplomacy = function() return diplomacy end, GetFavor = function() return favorHeld end,
		GetResources = function() return stockpile end }
end })
PlayerManager = { GetAliveMajorIDs = function() return { 0, 1, 2, 3, 4, 5 } end }
-- At war with the person (0), CIVVIS seats 1 and 3 and the Firaxis AI (4).
local war = { [0] = true, [1] = true, [3] = true, [4] = true }
diplomacy = {
	HasMet = function(_, other) return other ~= 5 end,
	IsAtWarWith = function(_, other) return war[other] == true end,
	-- The turn each war began (`since`), nil when not set: no lock.
	since = {},
	-- The engine's own word, when set; else the shipped ten turns.
	can = {},
	GetAtWarChangeTurn = function(self, other) return self.since[other] end,
	CanMakePeaceWith = function(self, other)
		if self.can[other] ~= nil then return self.can[other] end
		return self.since[other] == nil or turn - self.since[other] >= 10
	end,
}
local player = { GetDiplomacy = function() return diplomacy end,
	GetTreasury = function() return treasury end }

-- The deal manager. `pending[a][b]` = HasPendingDeal(a, b); working deals are
-- item lists by direction and pair; `possible[from]` lists what `from` can
-- put on the table. Sends move the pending flags the way the screen expects.
local pending, working, possible, log = {}, {}, {}, {}
local opts = {}
local function note(entry) log[#log + 1] = entry end
local function deal(dir, a, b)
	working[dir] = working[dir] or {}
	working[dir][a] = working[dir][a] or {}
	working[dir][a][b] = working[dir][a][b] or {}
	local list = working[dir][a][b]
	local d = {}
	function d:Items()
		local i = 0
		return function()
			i = i + 1
			local item = list[i]
			if item == nil then return nil end
			return {
				GetType = function() return item.kind end,
				GetFromPlayerID = function() return item.from end,
				GetDuration = function() return item.duration or 0 end,
				GetAmount = function() return item.amount end,
				GetValueType = function() return item.value end,
				GetSubType = function() return item.sub end,
				IsLocked = function() return item.locked == true end,
			}
		end
	end
	function d:GetItemCount() return #list end
	function d:AddItemOfType(kind, from, to, sub, value)
		if kind == DealItemTypes.CITIES and (type(to) ~= "number" or type(sub) ~= "number" or type(value) ~= "number") then
			error("DealItemTypes.CITIES requires 5-arg AddItemOfType(kind, from, to, sub, value)")
		end
		local item = { kind = kind, from = from, to = to, sub = sub, value = value, id = #list + 1 }
		list[#list + 1] = item
		return {
			SetDuration = function(_, v)
				if item.kind == DealItemTypes.CITIES then error("SetDuration called on DealItemTypes.CITIES") end
				item.duration = v
			end,
			SetAmount = function(_, v) item.amount = v end,
			SetValueType = function(_, v) item.value = v end,
			SetSubType = function(_, v) item.sub = v end,
			SetLocked = function(_, v) item.locked = v end,
			GetMaxAmount = function() return (opts.max or {})[kind] or 999 end,
			IsValid = function() return opts.itemValid ~= false end,
			GetID = function() return item.id end,
		}
	end
	function d:RemoveItemByID(id)
		for i, item in ipairs(list) do if item.id == id then table.remove(list, i); return end end
	end
	function d:Validate()
		note("validate")
		-- `lose(item)`: what the engine leaves of an item on OUR copy of a
		-- deal: false drops it, a number is its amount.
		if opts.lose == nil or dir ~= DealDirection.OUTGOING or a ~= 2 then return end
		for i = #list, 1, -1 do
			local left = opts.lose(list[i])
			if left == false then table.remove(list, i) elseif type(left) == "number" then list[i].amount = left end
		end
	end
	function d:IsValid() return opts.dealValid ~= false end
	return d
end
local function items(dir, a, b) return ((working[dir] or {})[a] or {})[b] or {} end
DealManager = {
	HasPendingDeal = function(a, b) return (pending[a] or {})[b] == true end,
	GetWorkingDeal = function(dir, a, b) return deal(dir, a, b) end,
	ClearWorkingDeal = function(dir, a, b)
		note("clear:" .. a .. ">" .. b)
		working[dir] = working[dir] or {}
		working[dir][a] = working[dir][a] or {}
		working[dir][a][b] = {}
	end,
	GetPossibleDealItems = function(from, to, kind) return ((possible[from] or {})[kind]) or {} end,
	CopyIncomingToOutgoingWorkingDeal = function(a, b)
		note("copy:" .. a .. ">" .. b)
		local copy = {}
		for i, item in ipairs(items("incoming", a, b)) do copy[i] = item end
		working.outgoing = working.outgoing or {}
		working.outgoing[a] = working.outgoing[a] or {}
		working.outgoing[a][b] = copy
	end,
	AreWorkingDealsEqual = function(a, b)
		if opts.unequal then return false end
		return #items("incoming", a, b) == #items("outgoing", a, b)
	end,
	SendWorkingDeal = function(action, a, b)
		note("send:" .. tostring(action) .. ":" .. a .. ">" .. b)
		-- `sticky`: the engine keeps both deals whatever we send.
		if opts.sticky and (action == "CLOSED" or action == "REJECTED") then return end
		if action == "PROPOSED" or action == "ADJUSTED" then
			pending[a] = pending[a] or {}; pending[a][b] = true
		elseif action == "CLOSED" then
			if pending[a] then pending[a][b] = nil end
		else
			if pending[b] then pending[b][a] = nil end
		end
	end,
}
local openStatement = true
DiplomacyManager = {
	GetKeyName = function(v) return v end,
	FindOpenSessionID = function() return nil end,
	HasQueuedSession = function() return false end,
	RequestSession = function(a, b, kind)
		note("session:" .. a .. ">" .. b .. ":" .. kind)
		-- Our own opening statement, delivered inside the request as the
		-- engine may.
		if openStatement then
			CivvisOnDiplomacyStatement(a, b, { SessionID = 55, StatementType = "MAKE_DEAL" })
		end
	end,
	CloseSession = function(id) note("close:" .. tostring(id)) end,
}
NotificationTypes = { DIPLOMACY_SESSION = 91 }
NotificationManager = { GetList = function() return {} end, FindType = function() return nil end }

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
local applyOrder = rawget(_G, "CivvisApplyOrder")
local trade = rawget(_G, "CivvisTrade")
local accept = rawget(_G, "CivvisHotseatPeaceAccept")
assert(type(applyOrder) == "function" and type(trade.seatOrder) == "function")
assert(type(accept) == "function", "CivvisControlAgent.lua did not export CivvisHotseatPeaceAccept")
assert(type(trade.seatPeaceAnswer) == "function", "CivvisTrade.seatPeaceAnswer is missing")
for i = #events, 1, -1 do events[i] = nil end

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		realPrint(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		realPrint(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function order(kind, subject, verb, x)
	local ok, why = applyOrder(player, 2, { kind = kind, subject = subject, verb = verb, x = x }, turn)
	return why, ok
end
local function logged(prefix)
	local n = 0
	for _, entry in ipairs(log) do if entry:sub(1, #prefix) == prefix then n = n + 1 end end
	return n
end
local function at(prefix)
	for i, entry in ipairs(log) do if entry:sub(1, #prefix) == prefix then return i end end
	return math.huge
end
local function last(kind)
	for i = #events, 1, -1 do
		if events[i]:find('"kind":"' .. kind .. '"', 1, true) then return events[i] end
	end
end
local function field(line, key)
	if line == nil then return nil end
	local quoted = line:match('"' .. key .. '":"([^"]*)"')
	if quoted ~= nil then return quoted end
	return line:match('"' .. key .. '":([^,}]*)')
end
-- `from` offers us peace: mutual peace plus `extra` items, pending to seat 2.
local function offer(from, extra)
	for i = #log, 1, -1 do log[i] = nil end
	for i = #events, 1, -1 do events[i] = nil end
	pending = { [from] = { [2] = true } }
	working = { outgoing = { [from] = { [2] = {
		{ kind = DealItemTypes.AGREEMENTS, from = from, sub = DealAgreementTypes.MAKE_PEACE, id = 1 },
		{ kind = DealItemTypes.AGREEMENTS, from = 2, sub = DealAgreementTypes.MAKE_PEACE, id = 2 },
	} } } }
	local list = working.outgoing[from][2]
	for _, item in ipairs(extra or {}) do
		item.id = #list + 1
		list[#list + 1] = item
	end
	turn = turn + 1
end

-- Turn 188: MoonshotMaven's pending peace with 3 Gold a turn to us.
offer(1, { { kind = DealItemTypes.GOLD, from = 1, amount = 3, duration = 30 } })
local why, ok = order("peace", 1)
check("our plan's peace with a CIVVIS seat takes its pending offer", why, "peace_accepted")
check("as a success", ok, true)
check("inside the MAKE_DEAL session", logged("session:2>1:MAKE_DEAL"), 1)
check("ACCEPTED sent once, by this seat", logged("send:ACCEPTED:2>1"), 1)
check("no proposal of our own", logged("send:PROPOSED"), 0)
check("their deal is no longer pending", (pending[1] or {})[2], nil)
check("the acceptance is written down", field(last("peace_accept"), "target"), "1")
check("at no cost to us", field(last("peace_accept"), "gold_per_turn"), "0")
check("as sent", field(last("peace_accept"), "submitted"), "true")
check("and answered as a deal", field(last("deal_answer"), "action"), "ACCEPTED")

-- A price inside the peace budget: 5 Gold a turn of ours.
offer(0, { { kind = DealItemTypes.GOLD, from = 2, amount = 5, duration = 30 } })
check("the person's priced peace inside the budget is taken", order("peace", 0), "peace_accepted")
check("what we pay is written down", field(last("peace_accept"), "gold_per_turn"), "5")

-- Beyond the budget: 20 Gold a turn is 600 over thirty turns.
offer(1, { { kind = DealItemTypes.GOLD, from = 2, amount = 20, duration = 30 } })
check("a peace past the budget is not taken", order("peace", 1) ~= "peace_accepted", true)
check("and not accepted", logged("send:ACCEPTED"), 0)
check("no acceptance written", last("peace_accept"), nil)

-- Something besides peace and Gold from us: our Silk.
offer(1, { { kind = DealItemTypes.RESOURCES, from = 2, value = 30, amount = 1, duration = 30 } })
check("a peace that takes a resource of ours is not taken", order("peace", 1) ~= "peace_accepted", true)
check("and not accepted", logged("send:ACCEPTED"), 0)

-- A deal with no peace in it, at war.
pending = { [1] = { [2] = true } }
working = { outgoing = { [1] = { [2] = {
	{ kind = DealItemTypes.GOLD, from = 1, amount = 5, duration = 0, id = 1 } } } } }
check("a trade at war is no peace", order("peace", 1) ~= "peace_accepted", true)
check("and the deal order still refuses it at war", order("deal", 1, "ACCEPT"), "deal_at_war")

-- The deal order itself may accept a peace at war.
offer(3, {})
check("a deal ACCEPT of a pending peace at war goes out", select(2, order("deal", 3, "ACCEPT")), true)
check("ACCEPTED sent", logged("send:ACCEPTED:2>3"), 1)
offer(3, {})
check("but REJECT at war is still refused", order("deal", 3, "REJECT"), "deal_at_war")

-- A Firaxis AI's package is not answered in a session: it is offered back.
-- (The offer back is what follows with the accept switched off; the accept
-- itself is checked at the end.)
CivvisControlConfig.HotseatAiPeaceAccepts = false
-- Turn 38 of rhai5-match-20261217T100113Z: Scotland's peace for 2 Gold a
-- turn of ours, with our own ask still pending beside it.
local aiPeace = rawget(_G, "CivvisHotseatAiPeace")
assert(type(aiPeace) == "function", "CivvisControlAgent.lua did not export CivvisHotseatAiPeace")
offer(4, { { kind = DealItemTypes.GOLD, from = 2, amount = 2, duration = 30 } })
pending[2] = { [4] = true }
check("the session helper still says no to an AI", accept(player, 2, 4, turn), false)
why, ok = order("peace", 4)
check("an AI's pending peace is offered back", why, "peace_offered_back")
check("as a success", ok, true)
check("no session is opened with the AI", logged("session:"), 0)
check("nothing is accepted", logged("send:ACCEPTED"), 0)
check("our own pending ask is withdrawn", logged("send:CLOSED:2>4"), 1)
check("their package is refused", logged("send:REJECTED:2>4"), 1)
check("one proposal goes out", logged("send:PROPOSED:2>4"), 1)
check("withdrawn before it is refused", at("send:CLOSED") < at("send:REJECTED"), true)
check("and refused before the proposal", at("send:REJECTED") < at("send:PROPOSED"), true)
local sent = items("outgoing", 2, 4)
check("the proposal holds two items", #sent, 2)
check("our peace first", sent[1] and sent[1].sub, DealAgreementTypes.MAKE_PEACE)
check("locked, as the peace arm locks it", sent[1] and sent[1].locked, true)
check("then the Gold they asked of us", sent[2] and sent[2].kind, DealItemTypes.GOLD)
check("from us", sent[2] and sent[2].from, 2)
check("2 a turn", sent[2] and sent[2].amount, 2)
check("for thirty turns", sent[2] and sent[2].duration, 30)
check("our proposal is pending", (pending[2] or {})[4], true)
check("written down as offered", field(last("peace_ai_offer"), "phase"), "offered")
check("with its price", field(last("peace_ai_offer"), "gold_per_turn"), "2")
check("and the withdrawal", field(last("peace_ai_offer"), "withdrawn"), "true")
check("the same turn's next order waits", order("peace", 4), "peace_cooldown")

-- Turn 74: peace with 6 Gold to us. What they add is left out.
offer(4, { { kind = DealItemTypes.GOLD, from = 4, amount = 6, duration = 0 } })
turn = turn + 5
check("peace with their Gold is offered back", order("peace", 4), "peace_offered_back")
sent = items("outgoing", 2, 4)
check("as our peace alone", #sent, 1)
check("their Gold is left out", field(last("peace_ai_offer"), "gifts_left"), "1")
check("nothing of ours was pending to withdraw", logged("send:CLOSED"), 0)

-- Within the retry window the arm asks no more of the same AI.
offer(4, {})
check("a second package inside the window is not offered back", order("peace", 4) ~= "peace_offered_back", true)
check("and nothing is withdrawn", logged("send:CLOSED") + logged("send:REJECTED"), 0)

-- The engine keeps both deals: nothing is proposed over them.
offer(4, {})
turn = turn + 5
pending[2] = { [4] = true }
opts.sticky = true
check("with the pair still pending the arm stays pending", order("peace", 4), "pending")
check("no proposal over a pending pair", logged("send:PROPOSED"), 0)
check("written down as kept for a later frame", field(last("peace_ai_offer"), "phase"), "queued")
check("still reading both deals pending", field(last("peace_ai_offer"), "theirs_left"), "true")
-- The engine closes both after the call returns: the next frame sends it.
opts.sticky = nil
pending = {}
check("the next frame sends the kept offer", order("peace", 4), "peace_offered_back")
check("one proposal", logged("send:PROPOSED:2>4"), 1)
check("written down as offered", field(last("peace_ai_offer"), "phase"), "offered")
check("from the turn it was kept", field(last("peace_ai_offer"), "queued_turn"), tostring(turn))

-- Beyond the budget, a resource of ours, or no peace: never offered back.
offer(4, { { kind = DealItemTypes.GOLD, from = 2, amount = 20, duration = 30 } })
turn = turn + 5
check("an AI's peace past the budget is not offered back", order("peace", 4) ~= "peace_offered_back", true)
check("and nothing is withdrawn", logged("send:CLOSED") + logged("send:REJECTED"), 0)
check("and nothing written", last("peace_ai_offer"), nil)
offer(4, { { kind = DealItemTypes.RESOURCES, from = 2, value = 30, amount = 1, duration = 30 } })
turn = turn + 5
check("an AI's peace for our Silk is not offered back", order("peace", 4) ~= "peace_offered_back", true)
check("a CIVVIS seat's offer is not this helper's", aiPeace(player, 2, 1, turn), false)
check("and the deal order leaves an AI at war to the peace arm", order("deal", 4, "ACCEPT"), "deal_at_war")

-- Turn 153: Arabia's peace for 5 Niter of ours, with 7 Gold and 1 a turn
-- of its own. Our Niter is offered back; their Gold is left out.
offer(4, { { kind = DealItemTypes.RESOURCES, from = 2, value = 46, amount = 5, duration = 0 },
	{ kind = DealItemTypes.GOLD, from = 4, amount = 7, duration = 0 },
	{ kind = DealItemTypes.GOLD, from = 4, amount = 1, duration = 30 } })
turn = turn + 5
check("an AI's peace for our Niter is offered back", order("peace", 4), "peace_offered_back")
sent = items("outgoing", 2, 4)
check("as our peace and the Niter", #sent, 2)
check("the Niter is a resource", sent[2] and sent[2].kind, DealItemTypes.RESOURCES)
check("from us", sent[2] and sent[2].from, 2)
check("of the Niter row", sent[2] and sent[2].value, 46)
check("5 of it", sent[2] and sent[2].amount, 5)
check("at once", sent[2] and sent[2].duration, 0)
check("the lump is written down", field(last("peace_ai_offer"), "strategic"), "5")
check("their Gold is left out", field(last("peace_ai_offer"), "gifts_left"), "2")

-- More Niter than we hold, or past the cap: not offered back.
offer(4, { { kind = DealItemTypes.RESOURCES, from = 2, value = 46, amount = 6, duration = 0 } })
turn = turn + 5
check("an AI's peace for more Niter than we hold is not offered back",
	order("peace", 4) ~= "peace_offered_back", true)
stock.RESOURCE_NITER = 40
offer(4, { { kind = DealItemTypes.RESOURCES, from = 2, value = 46, amount = 25, duration = 0 } })
check("nor for more than 20 in all", order("peace", 4) ~= "peace_offered_back", true)
stock.RESOURCE_NITER = 5
check("and nothing is withdrawn", logged("send:CLOSED") + logged("send:REJECTED"), 0)

-- Turn 65: Scotland's peace for 30 of our Favor, with 35 held.
offer(4, { { kind = DealItemTypes.FAVOR, from = 2, amount = 30 } })
check("an AI's peace for our Favor is offered back", order("peace", 4), "peace_offered_back")
sent = items("outgoing", 2, 4)
check("as our peace and the Favor", #sent, 2)
check("the Favor", sent[2] and sent[2].kind, DealItemTypes.FAVOR)
check("30 of it", sent[2] and sent[2].amount, 30)
check("the Favor is written down", field(last("peace_ai_offer"), "favor"), "30")

-- More Favor than we hold, or past the cap: not offered back.
offer(4, { { kind = DealItemTypes.FAVOR, from = 2, amount = 40 } })
turn = turn + 5
check("an AI's peace for more Favor than we hold is not offered back",
	order("peace", 4) ~= "peace_offered_back", true)
favorHeld = 300
offer(4, { { kind = DealItemTypes.FAVOR, from = 2, amount = 120 } })
check("nor for more than 100", order("peace", 4) ~= "peace_offered_back", true)
favorHeld = 35

-- With our Gold too, the Gold budget still holds.
offer(4, { { kind = DealItemTypes.FAVOR, from = 2, amount = 10 },
	{ kind = DealItemTypes.GOLD, from = 2, amount = 20, duration = 30 } })
check("Favor beside Gold past the budget is not offered back", order("peace", 4) ~= "peace_offered_back", true)
offer(4, { { kind = DealItemTypes.FAVOR, from = 2, amount = 10 },
	{ kind = DealItemTypes.RESOURCES, from = 2, value = 30, amount = 1, duration = 30 } })
check("nor Favor beside our Silk", order("peace", 4) ~= "peace_offered_back", true)

-- A CIVVIS seat's peace is priced as before: no Favor.
offer(1, { { kind = DealItemTypes.FAVOR, from = 2, amount = 10 } })
check("a seat's peace for our Favor is not taken", order("peace", 1) ~= "peace_accepted", true)
check("and not accepted", logged("send:ACCEPTED"), 0)

-- ★ rhai5-ffa-20261227T140851Z, TouristTrap (here seat 2) and Rome (4): Rome
-- took Xi'an, the seat's original capital, at turn 130 and at 135 offered
-- peace for it, 5 Gold and 1 Gold a turn. The capital priced as nothing, so
-- the package was never answered and the war went on with one city left.
local function xian(owner, original)
	return { GetOwner = function() return owner end, GetOriginalOwner = function() return original end,
		IsOriginalCapital = function() return true end }
end
local function capitalPeace(sub)
	return { { kind = DealItemTypes.CITIES, from = 2, sub = sub or 1, value = 983052, amount = 0, duration = 0 },
		{ kind = DealItemTypes.GOLD, from = 2, amount = 5, duration = 0 },
		{ kind = DealItemTypes.GOLD, from = 2, amount = 1, duration = 30 } }
end
held[4] = { [983052] = xian(4, 2) }
offer(4, capitalPeace())
turn = turn + 5
check("an AI's peace for the capital it took is offered back", order("peace", 4), "peace_offered_back")
sent = items("outgoing", 2, 4)
check("as our peace, the capital and both Gold terms", #sent, 4)
check("the capital is a city", sent[2] and sent[2].kind, DealItemTypes.CITIES)
check("from us", sent[2] and sent[2].from, 2)
check("ceded as an occupied city", sent[2] and sent[2].sub, 1)
check("by its ID", sent[2] and sent[2].value, 983052)
check("one town written down", field(last("peace_ai_offer"), "towns"), "1")
check("and the Gold", field(last("peace_ai_offer"), "gold"), "5")

-- Beside 8 of our Favor, as Cairo in rhai5-ffa-20261227T022207Z, turn 125.
offer(4, { capitalPeace()[1], { kind = DealItemTypes.FAVOR, from = 2, amount = 8 } })
turn = turn + 5
check("the capital beside our Favor is offered back", order("peace", 4), "peace_offered_back")
check("with the Favor", field(last("peace_ai_offer"), "favor"), "8")

-- Never one we still hold, never one that was not ours, never outside CEDE_OCCUPIED.
for _, case in ipairs({
	{ "a capital we still hold", xian(2, 2), 1 },
	{ "a capital that was never ours", xian(4, 5), 1 },
	{ "a capital as a city of our own", xian(4, 2), 0 },
}) do
	held[4] = { [983052] = case[2] }
	offer(4, capitalPeace(case[3]))
	turn = turn + 5
	check(case[1] .. " is not offered back", order("peace", 4) ~= "peace_offered_back", true)
	check("and nothing is withdrawn", logged("send:CLOSED") + logged("send:REJECTED"), 0)
end
held[4] = { [983052] = xian(4, 2) }

-- Past the Gold budget the capital changes nothing.
local dear = capitalPeace()
dear[3].amount = 20
offer(4, dear)
turn = turn + 5
check("the capital past the Gold budget is not offered back", order("peace", 4) ~= "peace_offered_back", true)

-- The same price from a human seat: one rule for people and computers.
held[4], held[1] = nil, { [983052] = xian(1, 2) }
offer(1, capitalPeace())
check("a seat's peace for the capital it took is taken", order("peace", 1), "peace_accepted")
check("one town written down", field(last("peace_accept"), "towns"), "1")
held[1] = { [983052] = xian(2, 2) }
offer(1, capitalPeace())
check("but not for a capital we still hold", order("peace", 1) ~= "peace_accepted", true)
held = {}

-- The extras switched off: Gold and towns only.
CivvisControlConfig.HotseatAiPeaceExtras = false
offer(4, { { kind = DealItemTypes.FAVOR, from = 2, amount = 30 } })
turn = turn + 5
check("extras off: Favor is not offered back", order("peace", 4) ~= "peace_offered_back", true)
CivvisControlConfig.HotseatAiPeaceExtras = nil

-- Switched off.
offer(4, {})
turn = turn + 5
CivvisControlConfig.HotseatTakesAiPeace = false
check("switched off: not offered back", order("peace", 4) ~= "peace_offered_back", true)
check("and nothing is withdrawn", logged("send:CLOSED") + logged("send:REJECTED"), 0)
CivvisControlConfig.HotseatTakesAiPeace = nil

-- Switched off, and outside hotseat.
offer(1, {})
CivvisControlConfig.HotseatAcceptsPeace = false
check("switched off: not taken", order("peace", 1) ~= "peace_accepted", true)
check("and nothing is accepted", logged("send:ACCEPTED"), 0)
CivvisControlConfig.HotseatAcceptsPeace = nil
offer(1, {})
CivvisControlConfig.Hotseat = false
check("outside hotseat: the helper says no", accept(player, 2, 1, turn), false)
check("and the deal order is not hotseat's", order("deal", 1, "ACCEPT"), "deal_not_hotseat")
CivvisControlConfig.Hotseat = true

-- No pending offer: the arm asks as before.
for i = #log, 1, -1 do log[i] = nil end
pending, working = {}, {}
turn = turn + 1
check("with nothing pending the arm asks its own peace", order("peace", 1) ~= "peace_accepted", true)
check("and accepts nothing", logged("send:ACCEPTED"), 0)

-- ★ rhai5-match-20261217T191328Z, TouristTrap and Khmer (here seat 2 and the
-- AI, 4): our ask of turn 131 pending at Khmer, its counter of 134 (peace,
-- its Dyes and 34 Gold a turn to us) pending beside it, and the decider's
-- next peace order not before 141. The end of the frame's orders answers it.
local tick = rawget(_G, "CivvisHotseatAiPeaceTick")
assert(type(tick) == "function", "CivvisControlAgent.lua did not export CivvisHotseatAiPeaceTick")
local function counter()
	for i = #log, 1, -1 do log[i] = nil end
	for i = #events, 1, -1 do events[i] = nil end
	pending = { [2] = { [4] = true }, [4] = { [2] = true } }
	working = { outgoing = { [4] = { [2] = {
		{ kind = DealItemTypes.AGREEMENTS, from = 4, sub = DealAgreementTypes.MAKE_PEACE, id = 1 },
		{ kind = DealItemTypes.AGREEMENTS, from = 2, sub = DealAgreementTypes.MAKE_PEACE, id = 2 },
		{ kind = DealItemTypes.RESOURCES, from = 4, value = 12, amount = 1, duration = 30, id = 3 },
		{ kind = DealItemTypes.GOLD, from = 4, amount = 34, duration = 30, id = 4 },
	} } } }
end
trade.aiPeaceTried, trade.aiPeaceQueued = {}, nil
pending, working = { [2] = { [4] = true } }, {}
turn = turn + 20
check("turn 131: our ask pending, the arm reads it pending", order("peace", 4), "pending")
turn = turn + 3
counter()
opts.sticky = true
check("turn 134: the frame's tick sends nothing over the pending pair", tick(player, 2, turn), 0)
check("our ask is withdrawn", logged("send:CLOSED:2>4"), 1)
check("their counter is refused", logged("send:REJECTED:2>4"), 1)
check("no proposal while both read pending", logged("send:PROPOSED"), 0)
check("the offer is kept", field(last("peace_ai_offer"), "phase"), "queued")
check("with nothing asked of us", field(last("peace_ai_offer"), "terms"), "0")
check("and their Dyes and Gold left out", field(last("peace_ai_offer"), "gifts_left"), "2")
check("a frame later with both still pending, it waits", tick(player, 2, turn), 0)
check("sending nothing again", logged("send:CLOSED") + logged("send:REJECTED") + logged("send:PROPOSED"), 2)
opts.sticky = nil
pending = {}
for i = #log, 1, -1 do log[i] = nil end
check("once both are gone the tick sends the kept offer", tick(player, 2, turn), 1)
check("one proposal to Khmer", logged("send:PROPOSED:2>4"), 1)
sent = items("outgoing", 2, 4)
check("our peace alone", #sent, 1)
check("locked", sent[1] and sent[1].locked, true)
check("written down as offered", field(last("peace_ai_offer"), "phase"), "offered")
check("from the kept offer", field(last("peace_ai_offer"), "queued_turn"), tostring(turn))
check("our proposal is pending", (pending[2] or {})[4], true)
check("and the tick adds nothing beside it", tick(player, 2, turn), 0)
check("so one proposal in all", logged("send:PROPOSED"), 1)
check("the peace order that turn waits on it", order("peace", 4), "peace_cooldown")

-- A kept offer the engine never clears is dropped after two turns.
trade.aiPeaceTried, trade.aiPeaceQueued = {}, nil
turn = turn + 1
counter()
opts.sticky = true
tick(player, 2, turn)
check("kept", field(last("peace_ai_offer"), "phase"), "queued")
turn = turn + 1
check("a turn on, still waiting", tick(player, 2, turn), 0)
check("with nothing new written", field(last("peace_ai_offer"), "phase"), "queued")
turn = turn + 1
tick(player, 2, turn)
check("two turns on it is dropped", field(last("peace_ai_offer"), "phase"), "queue_expired")
check("never proposed", logged("send:PROPOSED"), 0)
check("and the arm's window is spent", trade.aiPeaceTried[4], turn)
opts.sticky = nil

-- A kept offer the budget no longer pays is dropped unsent.
trade.aiPeaceTried, trade.aiPeaceQueued = {}, nil
turn = turn + 1
counter()
working.outgoing[4][2][3] = { kind = DealItemTypes.GOLD, from = 2, amount = 2, duration = 30, id = 3 }
working.outgoing[4][2][4] = nil
opts.sticky = true
pending[2][4] = true
tick(player, 2, turn)
check("a priced counter is kept", field(last("peace_ai_offer"), "phase"), "queued")
opts.sticky = nil
pending = {}
local afford = trade.peaceAffordable
trade.peaceAffordable = function() return false end
check("with the budget gone the tick sends nothing", tick(player, 2, turn), 0)
check("written down as unaffordable", field(last("peace_ai_offer"), "phase"), "queue_unaffordable")
check("no proposal", logged("send:PROPOSED"), 0)
trade.peaceAffordable = afford

-- No recent ask of ours: the tick leaves an AI's package alone.
trade.aiPeaceTried, trade.aiPeaceQueued = {}, nil
turn = turn + 40
counter()
pending[2] = nil
check("no recent ask: the tick does nothing", tick(player, 2, turn), 0)
check("and sends nothing", logged("send:"), 0)

-- While we win the war (`CivvisHotseatPeaceHeld`), nothing.
pending, working = { [2] = { [4] = true } }, {}
check("a fresh ask's turn", order("peace", 4), "pending")
counter()
local savedPeaceHeld = CivvisHotseatPeaceHeld
CivvisHotseatPeaceHeld = function() return true end
check("held while winning: the tick does nothing", tick(player, 2, turn), 0)
check("and sends nothing", logged("send:"), 0)
CivvisHotseatPeaceHeld = savedPeaceHeld

-- Not at war with it: nothing.
war[4] = nil
check("at peace: the tick does nothing", tick(player, 2, turn), 0)
check("and sends nothing", logged("send:"), 0)
war[4] = true

-- Switched off: the arm reads still pending as before, and the tick is idle.
CivvisControlConfig.HotseatAiPeaceWaits = false
trade.aiPeaceTried, trade.aiPeaceQueued = {}, nil
counter()
opts.sticky = true
check("waits off: the tick does nothing", tick(player, 2, turn), 0)
check("and sends nothing", logged("send:"), 0)
order("peace", 4)
check("the peace order still withdraws and refuses", logged("send:CLOSED:2>4") + logged("send:REJECTED:2>4"), 2)
check("written down as still pending", field(last("peace_ai_offer"), "phase"), "still_pending")
check("and nothing kept", trade.aiPeaceQueued == nil or trade.aiPeaceQueued[4] == nil, true)
opts.sticky = nil
CivvisControlConfig.HotseatAiPeaceWaits = nil

-- ★★★ The accept. rhai5-match-20261218T040455Z, HolyRoller and Khmer
-- (here seat 2 and the AI, 4): at turn 93 our ask drew Khmer's counter in
-- the same frame, peace with three items of its own to us, and nothing of
-- ours was left pending. It is accepted as it stands.
CivvisControlConfig.HotseatAiPeaceAccepts = nil
local function package(extra, oursPending)
	for i = #log, 1, -1 do log[i] = nil end
	for i = #events, 1, -1 do events[i] = nil end
	pending = { [4] = { [2] = true } }
	if oursPending then pending[2] = { [4] = true } end
	working = { outgoing = { [4] = { [2] = {
		{ kind = DealItemTypes.AGREEMENTS, from = 4, sub = DealAgreementTypes.MAKE_PEACE, id = 1 },
		{ kind = DealItemTypes.AGREEMENTS, from = 2, sub = DealAgreementTypes.MAKE_PEACE, id = 2 },
	} } } }
	local list = working.outgoing[4][2]
	for _, item in ipairs(extra or {}) do
		local copy = {}
		for k, v in pairs(item) do copy[k] = v end
		copy.id = #list + 1
		list[#list + 1] = copy
	end
end
local gifts = {
	{ kind = DealItemTypes.GOLD, from = 4, amount = 40, duration = 0 },
	{ kind = DealItemTypes.GOLD, from = 4, amount = 2, duration = 30 },
	{ kind = DealItemTypes.RESOURCES, from = 4, value = 12, amount = 1, duration = 30 },
}
trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted, trade.aiPeaceAcceptMissed = {}, nil, nil, nil
pending, working = { [2] = { [4] = true } }, {}
turn = turn + 30
check("turn 88: our ask pending, the arm reads it pending", order("peace", 4), "pending")
turn = turn + 5
package(gifts)
check("turn 93: the tick takes Khmer's package", tick(player, 2, turn), 1)
check("ACCEPTED sent once", logged("send:ACCEPTED:2>4"), 1)
check("nothing refused", logged("send:REJECTED"), 0)
check("nothing withdrawn", logged("send:CLOSED"), 0)
check("no proposal of ours", logged("send:PROPOSED"), 0)
check("written down as accepted", field(last("peace_ai_offer"), "phase"), "accepted")
check("at no price to us", field(last("peace_ai_offer"), "terms"), "0")
sent = items("outgoing", 2, 4)
check("what we accept is their package, item for item", #sent, 5)
check("their Gold to us included", sent[3] and sent[3].from == 4 and sent[3].amount, 40)
check("their resource included", sent[5] and sent[5].kind, DealItemTypes.RESOURCES)
check("their package no longer pending", (pending[4] or {})[2], nil)
check("the same turn's peace order waits on it", order("peace", 4), "peace_cooldown")
-- The war ends: the accept is written down as landed.
war[4] = nil
for i = #events, 1, -1 do events[i] = nil end
tick(player, 2, turn)
check("at peace: written down as landed", field(last("peace_ai_offer"), "phase"), "accept_landed")
check("for the turn it was sent", field(last("peace_ai_offer"), "accepted_turn"), tostring(turn))
war[4] = true

-- ★★ Our copy of their package loses a gift. rhai5-ffa-20261230T124207Z turn
-- 72: Georgia's peace for 29 Gold with two gifts to seat 3 stopped at
-- `mirror_differs`, was refused, and a city fell two turns later.
local paid = { { kind = DealItemTypes.GOLD, from = 2, amount = 29, duration = 0 }, gifts[2], gifts[3] }
local function short(extra, lose)
	trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted, trade.aiPeaceAcceptMissed = {}, nil, nil, nil
	turn = turn + 5
	package(extra)
	opts.lose = lose
	order("peace", 4)
	opts.lose = nil
end
local function silkless(item) if item.kind == DealItemTypes.RESOURCES then return false end end
short(paid, silkless)
check("a copy one gift short is accepted", field(last("peace_ai_offer"), "phase"), "accepted")
check("ACCEPTED sent once", logged("send:ACCEPTED:2>4"), 1)
check("nothing refused", logged("send:REJECTED"), 0)
sent = items("outgoing", 2, 4)
check("with everything but that gift", #sent, 4)
check("our 29 Gold in it", sent[3] and sent[3].from == 2 and sent[3].amount, 29)
check("the gift is written down",
	last("peace_ai_offer"):find('"mirror_lacks":["get|RESOURCE|RESOURCE_DYES||30|1>none"]', 1, true) ~= nil, true)

short(paid, function(item) if item.kind == DealItemTypes.GOLD and item.from == 4 then return 1 end end)
check("so is one with a smaller gift", field(last("peace_ai_offer"), "phase"), "accepted")
check("and both amounts are written down",
	last("peace_ai_offer"):find("get|GOLD|||30|2>1", 1, true) ~= nil, true)

for _, case in ipairs({
	{ "our Gold is missing", function(item) if item.kind == DealItemTypes.GOLD and item.from == 2 then return false end end },
	{ "we pay less", function(item) if item.kind == DealItemTypes.GOLD and item.from == 2 then return 28 end end },
	{ "we would get more", function(item) if item.kind == DealItemTypes.GOLD and item.from == 4 then return 3 end end },
	{ "no peace is left in it", function(item)
		if item.kind == DealItemTypes.AGREEMENTS then return false end end },
}) do
	short(paid, case[2])
	check("not when " .. case[1], logged("send:ACCEPTED"), 0)
	check("which is written down", field(last("peace_ai_offer"), "accept_why"), "mirror_differs")
end

CivvisControlConfig.HotseatAiPeaceShortGifts = false
short(paid, silkless)
check("switched off, a copy one gift short is not accepted", logged("send:ACCEPTED"), 0)
check("but still written down", last("peace_ai_offer"):find("mirror_lacks", 1, true) ~= nil, true)
CivvisControlConfig.HotseatAiPeaceShortGifts = nil

-- A peace binds both sides whichever lists it.
short(paid, function(item) if item.kind == DealItemTypes.AGREEMENTS and item.from == 4 then return false end end)
check("a copy with our peace item alone is accepted", field(last("peace_ai_offer"), "phase"), "accepted")

-- ★★ An AI's peace that lists its own side only. rhai5-ffa-20261230T124207Z:
-- the Cree's peace for nothing stood from turn 76, three turns after our own
-- last ask, and priced as no peace.
local function onesided(extra, since)
	trade.aiPeaceQueued, trade.aiPeaceAccepted, trade.aiPeaceAcceptMissed = nil, nil, nil
	turn = turn + 5
	package(extra, true)
	table.remove(working.outgoing[4][2], 2)
	trade.aiPeaceTried = { [4] = since and turn - since or nil }
	return order("peace", 4)
end
onesided()
check("their one-sided peace is accepted", field(last("peace_ai_offer"), "phase"), "accepted")
check("ACCEPTED sent once", logged("send:ACCEPTED:2>4"), 1)
check("nothing refused or withdrawn", logged("send:REJECTED") + logged("send:CLOSED"), 0)
sent = items("outgoing", 2, 4)
check("with their peace item alone", #sent == 1 and sent[1].from, 4)
onesided(nil, 3)
check("also inside our own retry window", logged("send:ACCEPTED:2>4"), 1)
onesided({ paid[1] }, 3)
check("but not one that costs us Gold", logged("send:"), 0)
onesided({ paid[1] })
check("which waits for the window", logged("send:ACCEPTED:2>4"), 1)
-- Our copy cannot be sent: the window stands and nothing is refused.
opts.lose = function() return false end
onesided(nil, 3)
opts.lose = nil
check("inside the window a failed accept refuses nothing", logged("send:"), 0)
check("and leaves the window as it was", trade.aiPeaceTried[4], turn - 3)
CivvisControlConfig.HotseatOneSidedPeace = false
onesided()
check("switched off, it is no peace", logged("send:"), 0)
CivvisControlConfig.HotseatOneSidedPeace = nil
offer(1, {})
table.remove(working.outgoing[1][2], 2)
check("a CIVVIS seat's one-sided peace is not taken", order("peace", 1) ~= "peace_accepted", true)

-- Turns 48 to 63: peace for 3 Gold and 1 a turn of ours, inside the budget.
trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted = {}, nil, nil
pending, working = { [2] = { [4] = true } }, {}
turn = turn + 6
order("peace", 4)
package({ { kind = DealItemTypes.GOLD, from = 2, amount = 3, duration = 0 },
	{ kind = DealItemTypes.GOLD, from = 2, amount = 1, duration = 30 } })
check("a priced package inside the budget is taken", tick(player, 2, turn), 1)
check("ACCEPTED", logged("send:ACCEPTED:2>4"), 1)
sent = items("outgoing", 2, 4)
check("with the Gold of ours it asked", sent[3] and sent[3].from == 2 and sent[3].amount, 3)
check("and the Gold a turn", sent[4] and sent[4].duration, 30)
check("the price is written down", field(last("peace_ai_offer"), "gold_per_turn"), "1")

-- Past the budget it is not taken (nor offered back).
trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted = {}, nil, nil
pending, working = { [2] = { [4] = true } }, {}
turn = turn + 6
order("peace", 4)
package({ { kind = DealItemTypes.GOLD, from = 2, amount = 20, duration = 30 } })
check("past the budget: the tick takes nothing", tick(player, 2, turn), 0)
check("nothing accepted", logged("send:ACCEPTED"), 0)

-- Rome, Series 5 Game 10 t83. The pending flag survived the order
-- until the end of the packet. Both callers saw the same free peace.
do
    local cfg = CivvisControlConfig
    local ffa, humans = cfg.HotseatFreeForAll, cfg.HotseatHumanSeats
    cfg.HotseatFreeForAll, cfg.HotseatHumanSeats = true, {}
    local send = DealManager.SendWorkingDeal
    DealManager.SendWorkingDeal = function(action, a, b)
        send(action, a, b)
        if action == "ACCEPTED" then
            pending[b] = pending[b] or {}
            pending[b][a] = true
        end
    end
    trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted = {}, nil, nil
    turn = turn + 6
    package({gifts[1]}, true)
    local _, took = order("peace", 4, "MAKE_PEACE")
    check("the ordered acceptance goes out", took, true)
    check("the pending flag is no second opportunity", tick(player, 2, turn), 0)
    check("one acceptance across order and tick", logged("send:ACCEPTED:2>4"), 1)
    war[4] = nil
    tick(player, 2, turn)
    check("the one acceptance lands", field(last("peace_ai_offer"), "phase"), "accept_landed")
    check("our original deal closes once", logged("send:CLOSED:2>4"), 1)
    war[4], DealManager.SendWorkingDeal = true, send
    cfg.HotseatFreeForAll, cfg.HotseatHumanSeats = ffa, humans
end

-- A deal of ours beside it (rhai5-ffa-20261230T043713Z, Korea's free peace
-- to seat 9 at turn 66): accepted all the same, nothing withdrawn first.
trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted = {}, nil, nil
pending, working = { [2] = { [4] = true } }, {}
turn = turn + 6
order("peace", 4)
package(nil, true)
opts.sticky = true
check("a free peace beside a deal of ours is taken at once", tick(player, 2, turn), 1)
check("ACCEPTED once", logged("send:ACCEPTED:2>4"), 1)
check("nothing of ours withdrawn first", logged("send:CLOSED"), 0)
check("theirs not refused", logged("send:REJECTED"), 0)
check("no proposal", logged("send:PROPOSED"), 0)
check("written down as accepted", field(last("peace_ai_offer"), "phase"), "accepted")
check("over a deal of ours", field(last("peace_ai_offer"), "ours_pending"), "true")
check("nothing kept for later", (trade.aiPeaceQueued or {})[4], nil)
opts.sticky = nil
-- The war over with our ask still pending: the ask is withdrawn.
war[4] = nil
pending = { [2] = { [4] = true } }
tick(player, 2, turn)
check("at peace: landed", field(last("peace_ai_offer"), "phase"), "accept_landed")
check("our leftover ask is withdrawn", logged("send:CLOSED:2>4"), 1)
check("and that is written down", field(last("peace_ai_offer"), "withdrawn"), "true")
war[4] = true
-- An empty deal of ours that went with the peace: nothing to withdraw.
trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted = {}, nil, nil
pending, working = { [2] = { [4] = true } }, {}
turn = turn + 6
order("peace", 4)
package(nil, true)
tick(player, 2, turn)
war[4], pending = nil, {}
tick(player, 2, turn)
check("nothing pending at peace: nothing withdrawn", logged("send:CLOSED"), 0)
war[4] = true

-- With that switched off, our own ask is withdrawn, their package kept, and
-- accepted on the frame ours is gone.
CivvisControlConfig.HotseatAiPeaceOverOurs = false
trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted = {}, nil, nil
pending, working = { [2] = { [4] = true } }, {}
turn = turn + 6
order("peace", 4)
package(gifts, true)
opts.sticky = true
check("with ours pending the tick accepts nothing yet", tick(player, 2, turn), 0)
check("ours is withdrawn", logged("send:CLOSED:2>4"), 1)
check("theirs is kept, not refused", logged("send:REJECTED"), 0)
check("nothing accepted yet", logged("send:ACCEPTED"), 0)
check("kept for the accept", field(last("peace_ai_offer"), "phase"), "queued")
check("marked as an accept", field(last("peace_ai_offer"), "accept"), "true")
opts.sticky = nil
pending[2] = nil
check("ours gone, theirs there: the tick accepts it", tick(player, 2, turn), 1)
check("ACCEPTED once", logged("send:ACCEPTED:2>4"), 1)
check("written down as accepted from the queue", field(last("peace_ai_offer"), "phase"), "accepted")
check("an accept", field(last("peace_ai_offer"), "accept"), "true")
-- With the withdrawal landing at once, the accept goes in the same call.
trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted = {}, nil, nil
turn = turn + 6
pending, working = { [2] = { [4] = true } }, {}
order("peace", 4)
package(gifts, true)
check("withdrawal landing at once: accepted in the same call", tick(player, 2, turn), 1)
check("withdrawn then accepted", at("send:CLOSED") < at("send:ACCEPTED"), true)
check("nothing refused", logged("send:REJECTED"), 0)

-- A kept accept whose package has moved past the budget is not sent.
trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted = {}, nil, nil
turn = turn + 6
pending, working = { [2] = { [4] = true } }, {}
order("peace", 4)
package(gifts, true)
opts.sticky = true
tick(player, 2, turn)
opts.sticky = nil
pending[2] = nil
working.outgoing[4][2][3] = { kind = DealItemTypes.GOLD, from = 2, amount = 25, duration = 30, id = 3 }
check("moved past the budget: nothing accepted", tick(player, 2, turn), 0)
check("written down", field(last("peace_ai_offer"), "accept_why"), "price_moved")
check("no ACCEPTED", logged("send:ACCEPTED"), 0)

CivvisControlConfig.HotseatAiPeaceOverOurs = nil

-- An accept that does not land: still at war a turn on. One miss is not
-- the end of accepts; after two that war goes back to the offer back.
trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted, trade.aiPeaceAcceptMissed = {}, nil, nil, nil
turn = turn + 6
pending, working = { [2] = { [4] = true } }, {}
order("peace", 4)
package(gifts)
check("accepted", tick(player, 2, turn), 1)
turn = turn + 1
pending, working = {}, {}
for i = #events, 1, -1 do events[i] = nil end
tick(player, 2, turn)
check("still at war a turn on: written down as missed", field(last("peace_ai_offer"), "phase"), "accept_missed")
check("one miss counted", trade.aiPeaceAcceptMissed[4], 1)
trade.aiPeaceTried = {}
turn = turn + 1
pending, working = { [2] = { [4] = true } }, {}
order("peace", 4)
package(gifts)
check("after one miss the next package is accepted again", tick(player, 2, turn), 1)
check("ACCEPTED again", logged("send:ACCEPTED:2>4"), 1)
check("not refused", logged("send:REJECTED"), 0)
turn = turn + 1
pending, working = {}, {}
tick(player, 2, turn)
check("a second miss counted", trade.aiPeaceAcceptMissed[4], 2)
trade.aiPeaceTried = {}
turn = turn + 1
pending, working = { [2] = { [4] = true } }, {}
order("peace", 4)
package(gifts)
check("after two misses the next package is offered back", tick(player, 2, turn), 1)
check("refused", logged("send:REJECTED:2>4"), 1)
check("our own peace proposed", logged("send:PROPOSED:2>4"), 1)
check("not accepted", logged("send:ACCEPTED"), 0)
-- Peace clears the miss for the next war.
war[4] = nil
tick(player, 2, turn)
check("at peace the miss is forgotten", (trade.aiPeaceAcceptMissed or {})[4], nil)
war[4] = true

-- ★★ Inside the war's first ten turns (rhai5-match-20261218T054224Z, Khmer
-- on the Culture seat from 171, its package accepted at 180 and missed):
-- nothing is accepted, refused, offered back or asked, and no miss is
-- counted; on the tenth turn the package is accepted.
trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted, trade.aiPeaceAcceptMissed = {}, nil, nil, nil
trade.aiPeaceLockSeen = nil
turn = turn + 6
diplomacy.since[4] = turn - 9
package(gifts)
check("nine turns into the war the peace order asks nothing", order("peace", 4), "peace_locked")
check("their package: the tick sends nothing", tick(player, 2, turn), 0)
check("nothing accepted", logged("send:ACCEPTED"), 0)
check("nothing refused", logged("send:REJECTED"), 0)
check("nothing offered back", logged("send:PROPOSED"), 0)
check("written down as locked", field(last("peace_ai_offer"), "phase"), "peace_locked")
check("with the turn the war began", field(last("peace_ai_offer"), "war_turn"), tostring(turn - 9))
check("and the turns it needs", field(last("peace_ai_offer"), "war_min_turns"), "10")
check("and the engine's own word", field(last("peace_ai_offer"), "can_make_peace"), "false")
check("which decided it", field(last("peace_ai_offer"), "by"), "engine")
local lockedRows = 0
for _, line in ipairs(events) do
	if line:find("peace_locked", 1, true) then lockedRows = lockedRows + 1 end
end
check("written down once that turn", lockedRows, 1)
check("no accept to read as missed", (trade.aiPeaceAccepted or {})[4], nil)
turn = turn + 1
check("the tenth turn: the package is accepted", tick(player, 2, turn), 1)
check("ACCEPTED", logged("send:ACCEPTED:2>4"), 1)
check("no miss counted", (trade.aiPeaceAcceptMissed or {})[4], nil)
diplomacy.since[4] = nil

-- ★★ The engine's word, not the parameter (rhai5-match-20261218T075324Z:
-- Maori on the Culture seat from 75, `CanMakePeaceWith` false at 83 and true
-- at 88, while RHAI's `DIPLOMACY_WAR_MIN_TURNS` reads 15): thirteen turns in,
-- with the engine saying yes, the peace order asks and the package is taken.
GlobalParameters = { DIPLOMACY_WAR_MIN_TURNS = 15 }
trade.aiPeaceTried, trade.aiPeaceAccepted, trade.aiPeaceLockSeen = {}, nil, nil
turn = turn + 6
diplomacy.since[4] = turn - 13
pending, working = { [2] = { [4] = true } }, {}
check("thirteen turns in, the engine saying yes: the order is not locked",
	order("peace", 4) ~= "peace_locked", true)
trade.aiPeaceTried, trade.aiPeaceAccepted = {}, nil
package(gifts)
check("and the package is accepted", tick(player, 2, turn), 1)
check("no lock written", field(last("peace_ai_offer"), "phase"), "accepted")
GlobalParameters = nil
-- The engine saying no is a lock at any age.
trade.aiPeaceTried, trade.aiPeaceAccepted, trade.aiPeaceLockSeen = {}, nil, nil
turn = turn + 6
diplomacy.since[4], diplomacy.can[4] = turn - 20, false
package(gifts)
check("twenty turns in, the engine saying no: the order asks nothing", order("peace", 4), "peace_locked")
check("nothing accepted", logged("send:ACCEPTED"), 0)
diplomacy.can[4] = nil
-- Without the engine's word: the war's age against ten turns, or
-- `HotseatAiPeaceLockTurns`.
local canMake = diplomacy.CanMakePeaceWith
diplomacy.CanMakePeaceWith = nil
trade.aiPeaceTried, trade.aiPeaceAccepted, trade.aiPeaceLockSeen = {}, nil, nil
turn = turn + 6
diplomacy.since[4] = turn - 9
package(gifts)
check("no engine word, nine turns in: the order asks nothing", order("peace", 4), "peace_locked")
check("decided by the war's age", field(last("peace_ai_offer"), "by"), "war_age")
check("no engine word written", field(last("peace_ai_offer"), "can_make_peace"), nil)
turn = turn + 1
check("no engine word, the tenth turn: accepted", tick(player, 2, turn), 1)
CivvisControlConfig.HotseatAiPeaceLockTurns = 3
trade.aiPeaceTried, trade.aiPeaceAccepted = {}, nil
turn = turn + 6
diplomacy.since[4] = turn - 3
pending, working = { [2] = { [4] = true } }, {}
package(gifts)
check("HotseatAiPeaceLockTurns shortens the fallback", tick(player, 2, turn), 1)
CivvisControlConfig.HotseatAiPeaceLockTurns = nil
diplomacy.CanMakePeaceWith = canMake
diplomacy.since[4] = nil

-- Switched off: offered back, as above.
CivvisControlConfig.HotseatAiPeaceAccepts = false
trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted = {}, nil, nil
turn = turn + 6
pending, working = { [2] = { [4] = true } }, {}
order("peace", 4)
package(gifts)
tick(player, 2, turn)
check("accept off: nothing accepted", logged("send:ACCEPTED"), 0)
check("offered back instead", logged("send:PROPOSED:2>4"), 1)
CivvisControlConfig.HotseatAiPeaceAccepts = nil

-- ★ OUR OWN OFFER TO A SEAT GOES OUT IN A SESSION (rhai5-ffa-20261224T133025Z:
-- seats 0 and 1 asked each other seven times from turn 131, each offer sent
-- with no session, and none was pending when the other seat played).
local function fresh()
	for i = #log, 1, -1 do log[i] = nil end
	for i = #events, 1, -1 do events[i] = nil end
	pending, working, trade.sessions = {}, {}, {}
	turn = turn + 6
end
CivvisControlConfig.DealSessions = false -- as every hotseat installs it
fresh()
why, ok = order("peace", 1)
check("a peace offer to a CIVVIS seat is submitted", why, "peace_submitted")
check("as a success", ok, true)
check("in one MAKE_DEAL session", logged("session:2>1:MAKE_DEAL"), 1)
check("PROPOSED once", logged("send:PROPOSED:2>1"), 1)
check("from inside the session", at("session:2>1") < at("send:PROPOSED"), true)
check("which is closed after it", at("send:PROPOSED") < at("close:55"), true)
check("it is pending at the other seat", (pending[2] or {})[1], true)
sent = items("outgoing", 2, 1)
check("it is our peace", sent[1] and sent[1].sub, DealAgreementTypes.MAKE_PEACE)
check("locked", sent[1] and sent[1].locked, true)
check("with the sweetener", sent[2] and sent[2].kind, DealItemTypes.GOLD)
check("written down as a peace", field(last("deal_answer"), "verb"), "PEACE")
check("and as sent", field(last("deal_answer"), "sent"), "true")
check("no session is left", trade.sessions[1], nil)
check("no deal of ours to follow", trade.seat.mine[1], nil)
check("the same turn's next order finds it pending", order("peace", 1), "peace_cooldown")

-- To the person and to the other CIVVIS seat alike; an AI's goes direct.
fresh()
check("a peace offer to the person", order("peace", 0), "peace_submitted")
check("goes in a session too", logged("session:2>0:MAKE_DEAL"), 1)
fresh()
check("a peace offer to an AI", order("peace", 4), "peace_submitted")
check("opens no session", logged("session:"), 0)
check("and is sent", logged("send:PROPOSED:2>4"), 1)

-- One session at a time: the second offer of a frame waits, with no retry
-- wait of its own.
fresh()
openStatement = false
check("the first offer opens its session", order("peace", 1), "peace_submitted")
check("nothing is sent before it opens", logged("send:"), 0)
why, ok = order("peace", 3)
check("the second waits", why, "deal_session_open")
check("as not done", ok, false)
check("written down as not asked", field(last("deal_session"), "phase"), "unasked")
check("of that seat", field(last("deal_session"), "target"), "3")
CivvisOnDiplomacyStatement(2, 1, { SessionID = 56, StatementType = "MAKE_DEAL" })
check("the first goes out when its session opens", logged("send:PROPOSED:2>1"), 1)
openStatement = true
check("then the second goes out the same turn", order("peace", 3), "peace_submitted")
check("in its own session", logged("send:PROPOSED:2>3"), 1)

-- A session that never opened is closed on a later turn, and the offer goes
-- out again.
fresh()
openStatement = false
order("peace", 1)
openStatement = true
turn = turn + 6
check("after a session that never opened the offer goes out", order("peace", 1), "peace_submitted")
check("once", logged("send:PROPOSED:2>1"), 1)

-- A send that throws is no ask: the next turn asks again.
local realSend = DealManager.SendWorkingDeal
local function boom() error("send") end
fresh()
DealManager.SendWorkingDeal = boom
why, ok = order("peace", 1)
check("a send that throws is not done", ok, false)
check("and says why", why, "send_threw")
local unasked = 0
for _, line in ipairs(events) do if line:find('"phase":"unasked"', 1, true) then unasked = unasked + 1 end end
check("written down once as not asked", unasked, 1)
DealManager.SendWorkingDeal = realSend
turn = turn + 1
check("the next turn asks again", order("peace", 1), "peace_submitted")
fresh()
openStatement = false
order("peace", 1)
DealManager.SendWorkingDeal = boom
CivvisOnDiplomacyStatement(2, 1, { SessionID = 57, StatementType = "MAKE_DEAL" })
DealManager.SendWorkingDeal = realSend
openStatement = true
turn = turn + 1
check("also when the session opened later", order("peace", 1), "peace_submitted")

-- What goes out is what the other seat's arm takes: our offer, read back.
fresh()
order("peace", 1)
local offered = items("outgoing", 2, 1)
-- The engine's `Validate` puts peace on both sides of the deal.
local mirrored = { { kind = DealItemTypes.AGREEMENTS, from = 2, sub = DealAgreementTypes.MAKE_PEACE, id = 1 } }
for i, item in ipairs(offered) do
	mirrored[i + 1] = { kind = item.kind, from = item.from == 2 and 1 or 2, sub = item.sub,
		amount = item.amount, duration = item.duration, id = i + 1 }
end
fresh()
pending = { [1] = { [2] = true } }
working = { outgoing = { [1] = { [2] = mirrored } } }
check("the seat it is sent to takes it", order("peace", 1), "peace_accepted")

-- Switched off: sent with no session, as before.
CivvisControlConfig.HotseatPeaceInSession = false
fresh()
check("switched off: still submitted", order("peace", 1), "peace_submitted")
check("with no session", logged("session:"), 0)
check("sent directly", logged("send:PROPOSED:2>1"), 1)
CivvisControlConfig.HotseatPeaceInSession = nil
CivvisControlConfig.DealSessions = nil

-- Mirroring a human/seat peace deal carrying CEDE_OCCUPIED uses 5-arg AddItemOfType
-- without SetDuration and preserves IsLocked on MAKE_PEACE.
fresh()
held[1] = { [983052] = { GetOwner = function() return 1 end, GetOriginalOwner = function() return 2 end } }
pending = { [1] = { [2] = true } }
working = { outgoing = { [1] = { [2] = {
	{ kind = DealItemTypes.AGREEMENTS, from = 1, sub = DealAgreementTypes.MAKE_PEACE, locked = true, id = 1 },
	{ kind = DealItemTypes.AGREEMENTS, from = 2, sub = DealAgreementTypes.MAKE_PEACE, locked = true, id = 2 },
	{ kind = DealItemTypes.CITIES, from = 2, sub = 1, value = 983052, id = 3 },
} } } }
check("seatMirror accepts CEDE_OCCUPIED peace using 5-arg CITIES add", order("peace", 1), "peace_accepted")
local mirroredOut = items("outgoing", 2, 1)
check("seatMirror preserves locked MAKE_PEACE", mirroredOut[1] and mirroredOut[1].locked, true)
check("seatMirror passes 5-arg receiver on CITIES", mirroredOut[3] and mirroredOut[3].to, 1)
check("seatMirror passes 5-arg sub on CITIES", mirroredOut[3] and mirroredOut[3].sub, 1)
check("seatMirror passes 5-arg city id on CITIES", mirroredOut[3] and mirroredOut[3].value, 983052)

-- Offering back an AI peace package carrying CEDE_OCCUPIED also uses 5-arg AddItemOfType.
fresh()
held[4] = { [983053] = { GetOwner = function() return 4 end, GetOriginalOwner = function() return 2 end } }
pending = { [4] = { [2] = true } }
working = { outgoing = { [4] = { [2] = {
	{ kind = DealItemTypes.AGREEMENTS, from = 4, sub = DealAgreementTypes.MAKE_PEACE, locked = true, id = 1 },
	{ kind = DealItemTypes.AGREEMENTS, from = 2, sub = DealAgreementTypes.MAKE_PEACE, locked = true, id = 2 },
	{ kind = DealItemTypes.CITIES, from = 2, sub = 1, value = 983053, id = 3 },
} } } }
local aiRow = {}
local aiWhy = trade.aiPeacePropose(2, 4, { { kind = DealItemTypes.CITIES, from = 2, sub = 1, value = 983053, duration = 0 } }, aiRow)
check("aiPeacePropose accepts CEDE_OCCUPIED using 5-arg CITIES add", aiWhy, nil)
local aiOut = items("outgoing", 2, 4)
check("aiPeacePropose passes 5-arg receiver on CITIES", aiOut[2] and aiOut[2].to, 4)
check("aiPeacePropose passes 5-arg sub on CITIES", aiOut[2] and aiOut[2].sub, 1)
check("aiPeacePropose passes 5-arg city id on CITIES", aiOut[2] and aiOut[2].value, 983053)
held = {}

-- Computer offers may be accepted as they stand. Sending terms back as
-- our own proposal and answering another human slot obey the lobby.
do
	local switches = { NO_TRADING_GOLD = 1, NO_TRADING_CITIES = true,
		NO_TRADING_STRATEGICS = true, NO_TRADING_FAVOR = true, NO_TRADING_CAPTIVES = true }
	GameConfiguration = { GetValue = function(key) return switches[key] end }
	fresh()
	offer(1)
	check("a seat may still offer plain peace", trade.seatPeaceAnswer(2, 1, "ACCEPT"), true)
	offer(0, { { kind = DealItemTypes.GOLD, from = 2, amount = 5, duration = 30 } })
	check("no Gold demanded by a person", trade.seatPeaceAnswer(2, 0, "ACCEPT"), false)
	offer(1, { { kind = DealItemTypes.GOLD, from = 1, amount = 3, duration = 30 } })
	check("no Gold from a CIVVIS seat", order("peace", 1) ~= "peace_accepted", true)
	check("no acceptance sent", logged("send:ACCEPTED"), 0)
	offer(1, { { kind = DealItemTypes.RESOURCES, from = 1, value = 44, amount = 5, duration = 0 } })
	check("no Iron from a seat", trade.seatPeaceAnswer(2, 1, "ACCEPT"), false)
	offer(1, { { kind = DealItemTypes.RESOURCES, from = 1, value = 12, amount = 1, duration = 30 } })
	check("Dyes may still come with peace", trade.seatPeaceAnswer(2, 1, "ACCEPT"), true)
	switches.NO_TRADING_LUXURIES = true
	check("a separate luxury ban also applies", trade.seatPeaceAnswer(2, 1, "ACCEPT"), false)
	switches.NO_TRADING_LUXURIES = nil
	offer(1, { { kind = DealItemTypes.CAPTIVE, from = 1, value = 21 } })
	check("no captive beside the treaty", trade.seatPeaceAnswer(2, 1, "ACCEPT"), false)
	for _, term in ipairs({
		{ kind = DealItemTypes.GOLD, from = 2, amount = 3, duration = 30 },
		{ kind = DealItemTypes.FAVOR, from = 2, amount = 30, duration = 0 },
		{ kind = DealItemTypes.CITIES, from = 2, sub = 1, value = 983053, duration = 0 },
		{ kind = DealItemTypes.RESOURCES, from = 2, value = 46, amount = 5, duration = 0 },
	}) do
		fresh()
		check("no new proposal with " .. term.kind, trade.aiPeacePropose(2, 4, { term }, {}), "trade_banned")
		check("no send with " .. term.kind, logged("send:PROPOSED"), 0)
	end
	-- The same test must hold after the old package clears on a later frame.
	fresh()
	trade.aiPeaceQueued = { [4] = { turn = turn, price = { gold = 80, gold_per_turn = 3 },
		terms = { { kind = DealItemTypes.GOLD, from = 2, amount = 80, duration = 0 },
			{ kind = DealItemTypes.GOLD, from = 2, amount = 3, duration = 30 } } } }
	check("a queued payment stays unsent", trade.aiPeaceSendQueued(2, 4, turn), false)
	check("the lobby stopped it", field(last("peace_ai_offer"), "why"), "trade_banned")
	check("no queued proposal", logged("send:PROPOSED"), 0)
	fresh()
	trade.aiPeaceTried, trade.aiPeaceQueued, trade.aiPeaceAccepted, trade.aiPeaceAcceptMissed = {}, nil, nil, nil
	pending = { [2] = { [4] = true } }
	order("peace", 4)
	package({ { kind = DealItemTypes.GOLD, from = 2, amount = 3, duration = 30 } })
	check("the computer can ask for Gold", tick(player, 2, turn), 1)
	check("the original package is accepted", logged("send:ACCEPTED:2>4"), 1)
	check("no new offer", logged("send:PROPOSED"), 0)
end

print = realPrint
if failures > 0 then error(string.format("%d hotseat peace accept check(s) failed", failures)) end
print("hotseat peace accept: all checks passed")
