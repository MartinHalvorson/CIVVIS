-- Hotseat deals v1, the acting half: the `deal` order (`CivvisTrade.seatOrder`
-- through the real `applyOrder`) and its send inside the MAKE_DEAL session
-- (`CivvisTrade.seatSend`, reached through the real
-- `CivvisOnDiplomacyStatement`). The contract is
-- ~/civvis-civ6-runs/hotseat/findings/trade-deals-design.md.
--
-- Pinned here: each verb sends exactly the shipped deal screen's action and
-- nothing else, from this seat only, inside a session it opened and then
-- closed; a deal that changed since the board was read is not accepted; our
-- terms are built item by item as the screen builds them, and a refused item
-- leaves no half-built deal; the person is never sent terms they refused; a
-- sale or purchase to a human seat in hotseat is refused, not left to expire;
-- and nothing of it exists outside hotseat.
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_deal_orders_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function(_, key)
	if key == "CivvisTrade" or key == "CivvisApplyOrder" or key == "CivvisOnDiplomacyStatement" then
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
	if type(line) == "string" and line:find('"kind":"deal_', 1, true) then
		events[#events + 1] = line
	end
end

DealDirection = { OUTGOING = "outgoing", INCOMING = "incoming" }
DealItemTypes = { RESOURCES = "resources", FAVOR = "favor", GOLD = "gold",
	AGREEMENTS = "agreements", GREATWORK = "greatwork", CAPTIVE = "captive", CITIES = "cities" }
DealAgreementTypes = { OPEN_BORDERS = "open_borders", JOINT_WAR = "joint_war" }
DealProposalAction = { PROPOSED = "PROPOSED", ACCEPTED = "ACCEPTED", REJECTED = "REJECTED",
	ADJUSTED = "ADJUSTED", CLOSED = "CLOSED", EQUALIZE = "EQUALIZE" }
local resourceRows = {
	RESOURCE_DYES = { ResourceType = "RESOURCE_DYES", Index = 12, ResourceClassType = "RESOURCECLASS_LUXURY" },
	RESOURCE_IRON = { ResourceType = "RESOURCE_IRON", Index = 44, ResourceClassType = "RESOURCECLASS_STRATEGIC" },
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
Players = setmetatable({}, { __index = function(_, id)
	return { IsHuman = function() return humans[id] end, IsMajor = function() return true end }
end })
PlayerManager = { GetAliveMajorIDs = function() return { 0, 1, 2, 3, 4, 5 } end }
local diplomacy = {
	HasMet = function(_, other) return other ~= 5 end,
	IsAtWarWith = function() return false end,
}
local player = { GetDiplomacy = function() return diplomacy end }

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
				GetParameterValue = function(_, key) return item[key] end,
			}
		end
	end
	function d:GetItemCount() return #list end
	function d:AddItemOfType(kind, from)
		local item = { kind = kind, from = from, id = #list + 1 }
		list[#list + 1] = item
		return {
			SetDuration = function(_, v) item.duration = v end,
			SetAmount = function(_, v) item.amount = v end,
			SetValueType = function(_, v) item.value = v end,
			SetSubType = function(_, v) item.sub = v end,
			SetParameterValue = function(_, key, v) item[key] = v end,
			GetMaxAmount = function() return (opts.max or {})[kind] or 999 end,
			IsValid = function() return opts.itemValid ~= false end,
			GetID = function() return item.id end,
		}
	end
	function d:RemoveItemByID(id)
		for i, item in ipairs(list) do if item.id == id then table.remove(list, i); return end end
	end
	function d:Validate() note("validate") end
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
		if action == "PROPOSED" or action == "ADJUSTED" then
			pending[a] = pending[a] or {}; pending[a][b] = true
		elseif action == "CLOSED" then
			if pending[a] then pending[a][b] = nil end
		elseif opts.sticky then
			-- An answer the engine has not taken: their deal stays pending.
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
assert(type(applyOrder) == "function" and type(trade.seatOrder) == "function")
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
local function reset()
	for i = #log, 1, -1 do log[i] = nil end
end
local function logged(prefix)
	local n = 0
	for _, entry in ipairs(log) do if entry:sub(1, #prefix) == prefix then n = n + 1 end end
	return n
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
local function idOf(dir, a, b, pid)
	local _, _, id = trade.seatSides(DealManager.GetWorkingDeal(dir, a, b), pid)
	return id
end

check("deal orders go out after the frame's unit orders", trade.SESSION_ORDER_KINDS.deal, true)

-- Refusals that touch nothing.
reset()
CivvisControlConfig.Hotseat = false
check("not outside hotseat", order("deal", 0, "ACCEPT"), "deal_not_hotseat")
CivvisControlConfig.Hotseat = true
check("a verb the contract lacks", order("deal", 0, "HAGGLE"), "deal_verb_unknown")
check("an item the grammar lacks", order("deal", 1, "PROPOSE;give=GOLD=x"), "deal_item_unknown:GOLD=x")
check("a Firaxis AI is the sell/buy lane's", order("deal", 4, "PROPOSE;give=GOLD=5"), "deal_not_human")
check("an unmet seat", order("deal", 5, "PROPOSE;give=GOLD=5"), "deal_not_met")
check("not ourselves", order("deal", 2, "PROPOSE;give=GOLD=5"), "deal_target_unmapped")
check("nothing incoming to accept", order("deal", 0, "ACCEPT"), "deal_none_incoming")
check("nothing pending to withdraw", order("deal", 1, "WITHDRAW"), "deal_not_pending")
check("no session for a refusal", logged("session:"), 0)
check("a refusal is written down for the verdict", last("deal_refused") ~= nil, true)
check("with the seat", field(last("deal_refused"), "to"), "1")
check("the verb", field(last("deal_refused"), "verb"), "WITHDRAW")
check("and the mod's reason", field(last("deal_refused"), "why"), "deal_not_pending")
check("no send for a refusal", logged("send:"), 0)

-- The person's offer: Dyes for 30 turns against 5 Gold a turn.
pending[0] = { [2] = true }
working.incoming = { [2] = { [0] = {
	{ kind = "resources", from = 0, value = 12, amount = 1, duration = 30 },
	{ kind = "gold", from = 2, amount = 5, duration = 30 },
} } }
local offer = idOf("incoming", 2, 0, 2)
check("a changed deal is not accepted", order("deal", 0, "ACCEPT", offer + 1), "deal_changed")
check("and opens no session", logged("session:"), 0)
local why, ok = order("deal", 0, "ACCEPT", offer)
check("accepted", why, "deal_accepted")
check("accept order ok", ok, true)
check("one MAKE_DEAL session to the person", logged("session:2>0:MAKE_DEAL"), 1)
check("their deal copied to ours", logged("copy:2>0"), 1)
check("ACCEPTED sent once, by this seat", logged("send:ACCEPTED:2>0"), 1)
check("nothing else sent", logged("send:"), 1)
check("the session closed", logged("close:55"), 1)
check("deal_answer sent", field(last("deal_answer"), "sent"), "true")
check("deal_answer verb", field(last("deal_answer"), "verb"), "ACCEPT")
check("their deal no longer pending after", field(last("deal_answer"), "pending_from_them"), "false")
check("the session is released", trade.sessions[0], nil)

-- Accept, but the copy does not match: nothing is sent.
reset()
pending[0] = { [2] = true }
opts.unequal = true
check("accept asked", order("deal", 0, "ACCEPT", offer), "deal_accepted")
opts.unequal = false
check("unequal deals: no ACCEPTED", logged("send:"), 0)
check("says why", field(last("deal_answer"), "why"), "deals_not_equal")
check("and still closes", logged("close:55"), 1)

-- ★ The person's deal never reached our INCOMING copy (live trade-live-2c:
-- every recipient read it from the proposer's OUTGOING deal). An ACCEPT then
-- sends our OUTGOING deal rebuilt as the exact copy of theirs, not the empty
-- copy of an empty INCOMING deal.
reset()
pending[0] = { [2] = true }
working.incoming[2][0] = {}
working.outgoing = working.outgoing or {}
working.outgoing[0] = { [2] = {
	{ kind = "resources", from = 0, value = 12, amount = 1, duration = 30 },
	{ kind = "gold", from = 2, amount = 5, duration = 30 },
} }
local theirs = idOf("outgoing", 0, 2, 2)
check("their deal, priced from our chair", theirs, offer)
check("accepted from their outgoing deal", order("deal", 0, "ACCEPT", theirs), "deal_accepted")
check("nothing copied from the empty INCOMING", logged("copy:2>0"), 0)
check("ACCEPTED sent", logged("send:ACCEPTED:2>0"), 1)
check("what we sent is their deal, item by item", idOf("outgoing", 2, 0, 2), theirs)
check("two items", #items("outgoing", 2, 0), 2)
check("the Dyes come from them", items("outgoing", 2, 0)[1].from, 0)
check("the Gold a turn from us", items("outgoing", 2, 0)[2].from, 2)
check("for 30 turns", items("outgoing", 2, 0)[2].duration, 30)
check("deal_answer says it was rebuilt", field(last("deal_answer"), "mirrored"), "true")
check("and that INCOMING was empty", field(last("deal_answer"), "incoming_items"), "0")
-- A rebuilt deal that does not hash to the deal the decider priced is not sent.
reset()
check("a different deal is not rebuilt", trade.seatMirror(2, 0, theirs + 1), nil)
check("and leaves nothing behind", #items("outgoing", 2, 0), 0)
check("nothing to rebuild", select(2, trade.seatMirror(2, 1, nil)), "mirror_nothing")
-- The answer is written down for the proposer's context, keyed
-- "proposer:answerer", with the deal's id as the proposer reckons it.
local said = ExposedMembers.CivvisDealAnswers and ExposedMembers.CivvisDealAnswers["0:2"]
check("the answer is written down for the proposer", said ~= nil and said.verb, "ACCEPT")
check("under the proposer's own id of the deal", said ~= nil and said.id, idOf("outgoing", 0, 2, 0))
-- ★ A stale INCOMING copy (live trade-live-3 t46: seat 4's counter of turn
-- 38 still there while its counter of turn 45 was pending): the proposer's
-- OUTGOING deal is the one read, priced and accepted.
reset()
pending[0] = { [2] = true }
working.incoming[2][0] = { { kind = "gold", from = 0, amount = 9, duration = 0 } }
working.outgoing[0][2] = {
	{ kind = "resources", from = 0, value = 12, amount = 1, duration = 30 },
	{ kind = "gold", from = 2, amount = 5, duration = 30 },
}
local _, staleRead, _, staleSource = trade.seatTheirs(2, 0)
check("their outgoing deal is read first", staleSource, "their_outgoing")
check("the stale copy's id is no deal to accept", order("deal", 0, "ACCEPT", idOf("incoming", 2, 0, 2)), "deal_changed")
check("their pending deal is", order("deal", 0, "ACCEPT", theirs), "deal_accepted")
check("rebuilt from theirs, not copied from the stale one", logged("copy:2>0"), 0)
check("what we sent is their pending deal", idOf("outgoing", 2, 0, 2), theirs)
working.incoming[2][0] = {
	{ kind = "resources", from = 0, value = 12, amount = 1, duration = 30 },
	{ kind = "gold", from = 2, amount = 5, duration = 30 },
}

-- One hotseat session at a time; one left from an earlier turn is closed.
reset()
pending[0] = { [2] = true }
trade.sessions[3] = { kind = "hotseat", turn = turn, sent = false, sessionID = 77 }
check("a second session waits for a later frame", order("deal", 0, "REJECT"), "deal_session_open")
check("no session asked", logged("session:"), 0)
trade.sessions[3].turn = turn - 1
check("one from an earlier turn is closed first", order("deal", 0, "REJECT"), "deal_rejected")
check("the stale one closed", logged("close:77"), 1)
check("and dropped", trade.sessions[3], nil)
check("the new one went out", logged("send:REJECTED:2>0"), 1)
trade.sessions[3] = { kind = "sell", turn = turn - 1 }
pending[0] = { [2] = true }
check("a ladder session is not ours to close", order("deal", 0, "REJECT"), "deal_rejected")
check("still there", trade.sessions[3] ~= nil, true)
trade.sessions[3] = nil
pending[0] = { [2] = true }

-- Reject.
reset()
check("rejected", order("deal", 0, "REJECT"), "deal_rejected")
check("REJECTED sent", logged("send:REJECTED:2>0"), 1)

-- A session of ours already open with that seat.
pending[0] = { [2] = true }
trade.sessions[0] = { kind = "sell" }
check("one session at a time", order("deal", 0, "REJECT"), "deal_session_busy")
trade.sessions[0] = nil

-- Propose to seat 1: 50 Gold (clipped to what we hold) for 10 Iron.
reset()
possible[1] = { resources = { { ForType = 44, IsValid = true } } }
opts.max = { gold = 30 }
check("proposed", order("deal", 1, "PROPOSE;give=GOLD=50;get=RESOURCE_IRON=10"), "deal_proposed")
opts.max = nil
local built = items("outgoing", 2, 1)
check("two items built", #built, 2)
check("gold from us", built[1].from, 2)
check("gold clipped to the maximum", built[1].amount, 30)
check("a lump", built[1].duration, 0)
check("iron from them", built[2].from, 1)
check("iron by index", built[2].value, 44)
check("ten of it", built[2].amount, 10)
check("PROPOSED sent", logged("send:PROPOSED:2>1"), 1)
check("our proposal is tracked", trade.seat.mine[1] ~= nil, true)
check("by the id of what was sent", trade.seat.mine[1].id, idOf("outgoing", 2, 1, 2))
check("we remember the amount they saw", trade.seat.mine[1].give[1].amount, 30)
check("the board reader can price the payment", trade.seat.mine[1].give[1].type, "GOLD")
check("and the goods", trade.seat.mine[1].get[1].type, "RESOURCE")
check("iron is a strategic", trade.seat.mine[1].get[1].class, "strategic")
check("a second proposal while one is pending", order("deal", 1, "PROPOSE;give=GOLD=5"), "deal_pending_exists")
pending[2][1] = nil
turn = 31
check("and too soon after the last", order("deal", 1, "PROPOSE;give=GOLD=5"), "deal_cooldown")

-- An item the other side cannot give leaves nothing behind.
reset()
turn = 40
check("an item not on their table", order("deal", 1, "PROPOSE;give=GOLD=5;get=RESOURCE_SILK=1@30"),
	"deal_item_refused:RESOURCE_SILK")
check("the half-built deal is cleared", #items("outgoing", 2, 1), 0)
check("no session", logged("session:"), 0)
opts.dealValid = false
check("an invalid deal", order("deal", 1, "PROPOSE;give=GOLD=5"), "deal_invalid")
opts.dealValid = nil
check("is not sent", logged("send:"), 0)

-- Great Work, Open Borders and a luxury, built as the screen builds them.
reset()
possible[2] = {
	greatwork = { { ForType = 900, ForTypeDescriptionID = 61, IsValid = true } },
	resources = { { ForType = 12, IsValid = true } },
}
possible[3] = { agreements = { { SubType = "open_borders", Duration = 20, IsValid = true } } }
check("a mixed proposal", order("deal", 3, "PROPOSE;give=GREATWORK#900,RESOURCE_DYES=1@30;get=OPEN_BORDERS@30"),
	"deal_proposed")
built = items("outgoing", 2, 3)
check("the work's description", built[1].sub, 61)
check("the work's instance", built[1].value, 900)
check("a luxury for 30 turns", built[2].duration, 30)
check("open borders from them", built[3].from, 3)
check("by subtype", built[3].sub, "open_borders")
check("for the entry's duration", built[3].duration, 20)
check("the host sets the term we remember", trade.seat.mine[3].get[1].duration, 20)
check("the work keeps its class", trade.seat.mine[3].give[1].object, "GREATWORKOBJECT_WRITING")
check("the luxury keeps its name", trade.seat.mine[3].give[2].name, "RESOURCE_DYES")

-- Counter: our terms in place of theirs, ADJUSTED.
reset()
pending[1] = { [2] = true }
working.incoming[2][1] = { { kind = "gold", from = 1, amount = 10 } }
trade.seat.seen[1] = { id = idOf("incoming", 2, 1, 2), first = 39, round = 1 }
check("countered", order("deal", 1, "COUNTER;get=GOLD=20", idOf("incoming", 2, 1, 2)), "deal_countered")
check("ADJUSTED sent", logged("send:ADJUSTED:2>1"), 1)
check("our counter carries round 2", trade.seat.mine[1].round, 2)
check("the counter also records typed terms", trade.seat.mine[1].get[1].type, "GOLD")

-- Withdraw.
reset()
check("withdrawn", order("deal", 3, "WITHDRAW"), "deal_withdrawn")
check("CLOSED sent", logged("send:CLOSED:2>3"), 1)

-- The person is never sent terms they refused.
reset()
turn = 60
pending[0] = nil
possible[0] = { resources = {} }
check("an offer to the person", order("deal", 0, "PROPOSE;give=GOLD=40"), "deal_proposed")
local toPerson = trade.seat.mine[0].id
pending[2][0] = nil
turn = 61
trade.seatBoard(player, 2, turn)
check("their silence is a refusal", trade.seat.refused[toPerson] ~= nil, true)
check("the board keeps the refused terms",
	trade.seatBoard(player, 2, turn).refused_by_person[1].give[1].amount, 40)
check("the person refused Gold",
	trade.seatBoard(player, 2, turn).refused_by_person[1].give[1].type, "GOLD")
turn = 80
check("the same terms are not sent again", order("deal", 0, "PROPOSE;give=GOLD=40"), "deal_refused_before")
check("other terms may be", order("deal", 0, "PROPOSE;give=GOLD=41"), "deal_proposed")

-- The board: a counter to our proposal is named as one; items carry class
-- and object.
pending = { [2] = { [1] = true } }
working.outgoing[2][1] = { { kind = "gold", from = 2, amount = 7 } }
trade.seat.mine[1] = nil
turn = 81
trade.seatBoard(player, 2, turn)
local ours = trade.seat.mine[1].id
pending = { [1] = { [2] = true } }
working.incoming[2][1] = {
	{ kind = "resources", from = 1, value = 12, amount = 1, duration = 30 },
	{ kind = "greatwork", from = 2, value = 900, sub = 61 },
}
turn = 82
local b = trade.seatBoard(player, 2, turn)
check("our proposal resolved as countered", b.outcomes[#b.outcomes].outcome, "countered")
check("the outcome carries what we offered", b.outcomes[#b.outcomes].give[1].amount, 7)
check("the incoming deal names the proposal it counters", b.incoming[1].counter_of, ours)
check("round 2", b.incoming[1].round, 2)
check("a luxury says so", b.incoming[1].get[1].class, "luxury")
check("a strategic says so", trade.seatItem({ GetType = function() return "resources" end,
	GetValueType = function() return 44 end, GetAmount = function() return 10 end,
	GetDuration = function() return 0 end, GetSubType = function() return nil end }).class, "strategic")
check("a Great Work says its object", b.incoming[1].give[1].object, "GREATWORKOBJECT_WRITING")

-- Our proposal's outcome, said by the seat that answered it (`seatSaid`):
-- the engine's own answer event never reaches us on their turn.
turn = 90
reset()
pending = {}
possible[1] = { resources = { { ForType = 44, IsValid = true } } }
check("proposed again", order("deal", 1, "PROPOSE;give=GOLD=5;get=RESOURCE_IRON=10"), "deal_proposed")
local proposal = trade.seat.mine[1].id
ExposedMembers.CivvisDealAnswers["2:1"] = { id = proposal, verb = "ACCEPT", turn = 90 }
pending = {}
turn = 91
local answered = trade.seatBoard(player, 2, turn)
check("an accepted proposal reads accepted", answered.outcomes[#answered.outcomes].outcome, "accepted")
check("and says who said so", answered.outcomes[#answered.outcomes].said, "ACCEPT")
check("the accepted outcome keeps the typed goods", answered.outcomes[#answered.outcomes].get[1].type, "RESOURCE")
check("and the right item", answered.outcomes[#answered.outcomes].get[1].name, "RESOURCE_IRON")
turn = 95
check("proposed once more", order("deal", 1, "PROPOSE;give=GOLD=6;get=RESOURCE_IRON=10"), "deal_proposed")
ExposedMembers.CivvisDealAnswers["2:1"] = { id = proposal, verb = "ACCEPT", turn = 90 }
pending = {}
turn = 96
local older = trade.seatBoard(player, 2, turn)
check("an answer to another deal is not this one's", older.outcomes[#older.outcomes].outcome, "closed")
ExposedMembers.CivvisDealAnswers = nil

-- Series 5 Game 9. A sent offer can make *both* pending flags true.
-- The two working deals can still hold the last exchange.
do
	local oldSeat, oldPending, oldWorking, oldTurn = trade.seat, pending, working, turn
	local oldFree, oldPeace = CivvisControlConfig.HotseatFreeForAll, DealAgreementTypes.MAKE_PEACE
	CivvisControlConfig.HotseatFreeForAll = true
	DealAgreementTypes.MAKE_PEACE = "peace"
	trade.seat = { v = 1, seen = {}, mine = {}, outcomes = {}, heard = {}, refused = {}, counter = {}, proposed = {} }
	local function board() return trade.seatBoard(player, 2, turn) end
	local function answer(id, verb, when)
		ExposedMembers.CivvisDealAnswers = { ["2:1"] = { id = id, verb = verb, turn = when } }
	end
	local function send(when)
		turn, pending = when, {}
		check("sent a real proposal on turn " .. when, order("deal", 1, "PROPOSE;give=GOLD=22;get=RESOURCE_IRON=8"), "deal_proposed")
		return trade.seat.mine[1].id
	end
	local function both()
		pending = { [1] = { [2] = true }, [2] = { [1] = true } }
	end
	working = { outgoing = { [1] = { [2] = {
		{ kind = "resources", from = 2, value = 12, amount = 1, duration = 30 },
		{ kind = "gold", from = 1, amount = 78 },
	} } } }
	local offer = idOf("outgoing", 1, 2, 2)
	local previous = send(61)
	answer(previous, "ACCEPT", 61)
	turn, pending = 62, {}
	check("first exchange accepted", board().outcomes[1].outcome, "accepted")

	-- The fresh offer comes from the other seat. No send from this one.
	turn = 67
	both()
	local fresh = board()
	check("no second proposal of the old goods", #fresh.outgoing, 0)
	check("the incoming offer survives", fresh.incoming[1].id, offer)
	check("it starts a new round", fresh.incoming[1].round, 1)
	check("it answers nothing", fresh.incoming[1].counter_of, nil)
	pending = {}
	check("no second acceptance in history", #board().outcomes, 1)
	CivvisControlConfig.HotseatFreeForAll = false
	both()
	check("ordinary hotseat still recovers a pending deal", #board().outgoing, 1)
	pending = {}
	board()
	CivvisControlConfig.HotseatFreeForAll = true

	-- An actual repeat has the same id. Its answer needs the right date.
	check("same terms, same id", send(73), previous)
	check("an actual second send stays visible", #board().outgoing, 1)
	turn, pending = 74, {}
	local settled = board().outcomes
	check("old acceptance is not a new answer", settled[#settled].outcome, "closed")
	send(80)
	answer(previous, "ACCEPT", 81)
	turn, pending = 81, {}
	settled = board().outcomes
	check("same terms can be accepted again", settled[#settled].outcome, "accepted")

	-- Seat 9 saw a Wine offer immediately after sending its own on turn 108,
	-- before the other seat had played. It accepted that old offer on 109.
	trade.seat.counter[1] = { of = 999, round = 4 }
	send(108)
	both()
	check("no instant counter from another player", #board().incoming, 0)
	turn = 109
	check("still awaiting the reply", #board().incoming, 0)
	reset()
	check("a delayed order cannot accept the old goods", order("deal", 1, "ACCEPT", offer), "deal_none_incoming")
	check("no extra send", logged("send:"), 0)
	both()
	answer(previous, "COUNTER", 107)
	check("an old counter cannot revive the offer", #board().incoming, 0)
	answer(previous, "COUNTER", 110)
	check("no answer from a later turn", #board().incoming, 0)
	answer(previous, "COUNTER", 109)
	local counter = board().incoming[1]
	check("a genuine counter may repeat those terms", counter and counter.id, offer)
	check("it answers this proposal", counter and counter.counter_of, previous)
	check("it is round two", counter and counter.round, 2)
	turn, pending = 110, {}
	board()

	-- A distinct reply and an offer of peace still reach the board.
	send(115)
	both()
	check("the stale contents stay out", #board().incoming, 0)
	turn = 116
	working.outgoing[1][2][2].amount = 79
	check("changed terms survive", #board().incoming, 1)
	turn, pending = 117, {}
	board()
	send(121)
	both()
	working.outgoing[1][2] = { { kind = "agreements", from = 1, sub = "peace" },
		{ kind = "agreements", from = 2, sub = "peace" } }
	check("the separate peace session survives", #board().incoming, 1)

	turn, pending = 122, {}
	board()
	working.outgoing[1][2] = { { kind = "gold", from = 1, amount = 8 } }
	send(127)
	both()
	check("before an engine answer", #board().incoming, 0)
	turn = 128
	trade.seatHeard(1, 2, DealProposalAction.ADJUSTED)
	check("the direct engine answer also counts", #board().incoming, 1)
	turn, pending = 129, {}
	board()
	CivvisControlConfig.HotseatFreeForAll = false
	send(134)
	both()
	check("ordinary hotseat shows both sides", #board().incoming, 1)

	ExposedMembers.CivvisDealAnswers = nil
	CivvisControlConfig.HotseatFreeForAll, DealAgreementTypes.MAKE_PEACE = oldFree, oldPeace
	trade.seat, pending, working, turn = oldSeat, oldPending, oldWorking, oldTurn
end

-- A statement in a session already sent sends nothing more.
reset()
trade.sessions[1] = { kind = "hotseat", sent = true, verb = "REJECT", action = "REJECTED" }
CivvisOnDiplomacyStatement(1, 2, { SessionID = 55, StatementType = "MAKE_DEAL" })
check("no second send", logged("send:"), 0)
trade.sessions[1] = nil

-- In hotseat a sale or purchase to a human seat is refused at once.
check("no sale to a human seat", order("sell", 1, "RESOURCE_DYES=1", 10), "deal_human_seat")
check("no purchase from one", order("buy", 0, "OPEN_BORDERS", 28), "deal_human_seat")
CivvisControlConfig.Hotseat = false
check("outside hotseat the sale lane is unchanged", order("sell", 1, "RESOURCE_DYES=1", 10) ~= "deal_human_seat", true)
CivvisControlConfig.Hotseat = true

-- ★★★ A FIRAXIS AI'S DEAL THE DECIDER ACCEPTS (seat 4). Phoenicia's
-- counter to the Culture seat's Open Borders ask (rhai5-match-20261218T040455Z):
-- Open Borders to us for 1 Gold, our own ask still pending beside it.
local function clearEvents() for i = #events, 1, -1 do events[i] = nil end end
local function aiDeal(list, ours)
	reset(); clearEvents()
	pending = { [4] = { [2] = true } }
	if ours then pending[2] = { [4] = true } end
	working = { outgoing = { [4] = { [2] = list } } }
	return idOf("outgoing", 4, 2, 2)
end
trade.sessions = {}
turn = 120
local aiId = aiDeal({
	{ kind = DealItemTypes.AGREEMENTS, from = 4, sub = DealAgreementTypes.OPEN_BORDERS, duration = 30, id = 1 },
	{ kind = DealItemTypes.GOLD, from = 2, amount = 1, duration = 0, id = 2 },
}, true)
check("an AI's deal the decider accepts is accepted", order("deal", 4, "ACCEPT", aiId), "deal_accepted")
check("ACCEPTED sent once, from us to it", logged("send:ACCEPTED:2>4"), 1)
check("no session is opened for it", logged("session:"), 0)
check("nothing else sent", logged("send:"), 1)
local accepted = items("outgoing", 2, 4)
check("what we accept is their deal, item for item", #accepted, 2)
check("their Open Borders", accepted[1] and accepted[1].sub, DealAgreementTypes.OPEN_BORDERS)
check("our 1 Gold", accepted[2] and accepted[2].amount, 1)
check("written down as an answer to an AI", field(last("deal_answer"), "to_kind"), "ai")
check("sent without a session", field(last("deal_answer"), "sessionless"), "true")
check("with our own ask pending beside it", field(last("deal_answer"), "pending_from_us"), "true")
check("ours is not withdrawn in the same frame", logged("send:CLOSED"), 0)
check("one accept to an AI a turn", order("deal", 4, "ACCEPT"), "deal_ai_accepted_this_turn")
-- A later frame: their deal is gone, so it landed, and our own ask goes.
trade.pending[4] = { turn = turn - 1, direction = "buy" }
trade.aiDealCheck(2, turn)
check("the ask it answered waits for nothing more", trade.pending[4], nil)
check("their deal gone: landed", field(last("deal_ai_accept"), "phase"), "landed")
check("for the deal accepted", field(last("deal_ai_accept"), "id"), tostring(aiId))
check("our own ask withdrawn once theirs landed", logged("send:CLOSED:2>4"), 1)
clearEvents()
trade.aiDealCheck(2, turn)
check("written down once", last("deal_ai_accept"), nil)

-- Gold for nothing (rhai5-match-20261217T051110Z, turn 68: 11 Gold from an AI).
turn = turn + 1
aiId = aiDeal({ { kind = DealItemTypes.GOLD, from = 4, amount = 11, duration = 0, id = 1 } })
check("a deal changed since the board read it is not accepted", order("deal", 4, "ACCEPT", aiId + 1), "deal_changed")
check("Gold for nothing is taken", order("deal", 4, "ACCEPT", aiId), "deal_accepted")
trade.pending[4] = { turn = turn, direction = "buy" }
trade.aiDealCheck(2, turn)
check("landed", field(last("deal_ai_accept"), "phase"), "landed")
check("nothing of ours to withdraw", logged("send:CLOSED"), 0)
check("this turn's own ask still waits", trade.pending[4] ~= nil, true)
trade.pending[4] = nil

-- An accept the engine does not take: still pending as the same deal a turn
-- on. That AI's deals go back to the sell/buy lane for the match.
turn = turn + 1
aiId = aiDeal({ { kind = DealItemTypes.GOLD, from = 4, amount = 7, duration = 0, id = 1 } })
opts.sticky = true
check("accepted", order("deal", 4, "ACCEPT", aiId), "deal_accepted")
trade.aiDealCheck(2, turn)
check("still pending the same turn: not judged yet", last("deal_ai_accept"), nil)
turn = turn + 1
trade.aiDealCheck(2, turn)
check("still pending a turn on: missed", field(last("deal_ai_accept"), "phase"), "missed")
check("its deals are the lane's again", order("deal", 4, "ACCEPT", aiId), "deal_not_human")
opts.sticky = nil
trade.aiDealMissed = nil

-- A haggle nobody takes: Pearls at 24 Gold, answered with 7
-- (rhai5-ffa-20261224T034131Z, turns 114 to 131).
turn = turn + 1
local function haggle()
	aiDeal({ { kind = DealItemTypes.GOLD, from = 4, amount = 7, duration = 0, id = 1 } }, true)
	trade.seat.mine[4] = { id = 1, first = turn }
end
haggle()
turn = turn + 1
trade.clearOldHaggles(player, 2, turn)
check("a day-old haggle stands", logged("send:"), 0)
turn = turn + 1
trade.clearOldHaggles(player, 2, turn)
check("ours is taken back", logged("send:CLOSED:2>4"), 1)
check("theirs is refused", logged("send:REJECTED:2>4"), 1)
check("written down with the turn it was asked", field(last("deal_cleared"), "asked_turn"), tostring(turn - 2))
haggle()
trade.seat.mine[4].first = turn - 5
trade.clearOldHaggles(player, 2, turn)
check("once a turn", logged("send:"), 0)
turn = turn + 1
diplomacy.IsAtWarWith = function(_, other) return other == 4 end
trade.clearOldHaggles(player, 2, turn)
check("a war's deals are the peace arm's", logged("send:"), 0)
diplomacy.IsAtWarWith = function() return false end
trade.sessions[4] = { kind = "buy", turn = turn }
trade.clearOldHaggles(player, 2, turn)
check("not inside an open session", logged("send:"), 0)
trade.sessions[4] = nil
trade.seat.mine[4] = nil
trade.seat.mine[1] = { id = 1, first = turn - 9 }
pending = { [2] = { [1] = true } }
trade.clearOldHaggles(player, 2, turn)
check("a proposal to a CIVVIS seat is its own to answer", logged("send:"), 0)
trade.seat.mine[1] = nil

-- Copy an invitation to the other seat, preserving the cause as well as the target.
do
	local invitation = { kind = DealItemTypes.AGREEMENTS, from = 0, sub = DealAgreementTypes.JOINT_WAR,
		duration = 30, value = 4, WarType = -7 }
	local old = working.outgoing[0]
	working.outgoing[0] = { [2] = { invitation } }
	local id = idOf("outgoing", 0, 2, 2)
	check("joint war copied", trade.seatMirror(2, 0, id) ~= nil, true)
	check("war type", items("outgoing", 2, 0)[1].WarType, -7)
	check("target", items("outgoing", 2, 0)[1].value, 4)
	invitation.WarType = 14
	check("changed war type", trade.seatMirror(2, 0, id), nil)
	invitation.WarType = nil
	check("missing war type", trade.seatMirror(2, 0, idOf("outgoing", 0, 2, 2)), nil)
	local was = pending[0]
	pending[0] = { [2] = true }
	reset()
	invitation.WarType, invitation.value = -7, 3
	check("changed target", order("deal", 0, "ACCEPT", id), "deal_changed")
	CivvisControlConfig.HotseatSeatsNeverWar = true
	check("protected teammate", order("deal", 0, "ACCEPT", idOf("outgoing", 0, 2, 2)), "joint_war_unavailable")
	CivvisControlConfig.HotseatSeatsNeverWar = nil
	invitation.value = 4
	working.outgoing[0][2][2] = { kind = DealItemTypes.GOLD, from = 2, amount = 15 }
	check("no payment", order("deal", 0, "ACCEPT", idOf("outgoing", 0, 2, 2)), "joint_war_unavailable")
	working.outgoing[0][2][2] = nil
	check("no unpriced acceptance", order("deal", 0, "ACCEPT"), "joint_war_unavailable")
	local seats = CivvisControlConfig.HotseatSeats
	CivvisControlConfig.HotseatFreeForAll, CivvisControlConfig.HotseatSeats = true, { 0, 2 }
	check("no team at a free-for-all table", order("deal", 0, "ACCEPT", id), "joint_war_unavailable")
	CivvisControlConfig.HotseatFreeForAll, CivvisControlConfig.HotseatSeats = nil, seats
	check("nothing agreed", logged("send:ACCEPTED:2>0"), 0)
	check("agreed with the original terms", order("deal", 0, "ACCEPT", id), "deal_accepted")
	check("one acceptance", logged("send:ACCEPTED:2>0"), 1)
	pending[0] = was
	working.outgoing[0] = old
end
-- What is never accepted from an AI.
turn = turn + 1
aiDeal({ { kind = DealItemTypes.AGREEMENTS, from = 4, sub = DealAgreementTypes.JOINT_WAR, id = 1 } })
check("an agreement but Open Borders", order("deal", 4, "ACCEPT"), "deal_ai_agreement")
aiDeal({ { kind = DealItemTypes.CITIES, from = 2, sub = 0, value = 77, id = 1 },
	{ kind = DealItemTypes.GOLD, from = 4, amount = 500, duration = 0, id = 2 } })
check("a city of ours", order("deal", 4, "ACCEPT"), "deal_ai_our_city")
aiDeal({ { kind = DealItemTypes.GOLD, from = 4, amount = 9, duration = 0, id = 1 } })
diplomacy.IsAtWarWith = function(_, other) return other == 4 end
check("at war it is the peace arm's", order("deal", 4, "ACCEPT"), "deal_at_war")
diplomacy.IsAtWarWith = function() return false end
trade.sessions[4] = { kind = "buy", turn = turn }
check("not inside the lane's own session", order("deal", 4, "ACCEPT"), "deal_session_busy")
trade.sessions[4] = nil
check("a counter to an AI is still the lane's", order("deal", 4, "COUNTER;give=GOLD=1"), "deal_not_human")
check("and a proposal", order("deal", 4, "PROPOSE;give=GOLD=1"), "deal_not_human")
pending = {}
check("nothing pending from it", order("deal", 4, "ACCEPT"), "deal_none_incoming")
aiDeal({ { kind = DealItemTypes.GOLD, from = 4, amount = 9, duration = 0, id = 1 } })
CivvisControlConfig.HotseatAcceptsAiDeals = false
check("switched off: refused as before", order("deal", 4, "ACCEPT"), "deal_not_human")
CivvisControlConfig.HotseatAcceptsAiDeals = nil
check("no ACCEPTED for any of these", logged("send:ACCEPTED"), 0)
check("and each refusal written down", field(last("deal_refused"), "why"), "deal_not_human")

-- In Single Player a peace ask can be the seat's last action. Its first
-- look at its own pending terms is then the following turn.
do
	turn = 182
	DealAgreementTypes.MAKE_PEACE = "peace"
	local terms = {
		{ kind = "agreements", sub = "peace", from = 1 },
		{ kind = "agreements", sub = "peace", from = 2 },
		{ kind = "gold", from = 2, amount = 1, duration = 30 },
	}
	working.outgoing = { [2] = { [1] = terms } }
	pending = { [2] = { [1] = true } }
	local offer = { turn = 181, items = terms }
	CivvisSolo = { seat = 2, person = function() return 0 end,
		fellow = function(p) return p == 1 end,
		mail = function(a, b) if a == 2 and b == 1 then return offer end end }
	CivvisControlConfig.SoloSeat = true
	ExposedMembers.CivvisSoloTerms = function(a, b, expected)
		if a == 2 and b == 1 and expected == terms then return terms end
	end
	local function read()
		trade.seat.mine[1] = nil
		return trade.seatBoard(player, 2, turn).outgoing[1]
	end
	local ask = read()
	check("mail dates the pending treaty", ask.proposed_turn, 181)
	check("one turn awaiting peace", ask.pending_turns, 1)
	check("the payment stays on our side", ask.give[2].amount, 1)
	turn = 183
	check("keep the original date on later reads", trade.seatBoard(player, 2, turn).outgoing[1].proposed_turn, 181)
	turn = 182
	offer.items = {}
	check("replaced offer has its own date", read().proposed_turn, turn)
	offer.items = terms
	terms[1].sub = "open_borders"
	check("no mutual treaty", read().proposed_turn, turn)
	terms[1].sub = "peace"
	offer.turn = 183
	check("no future send", read().proposed_turn, turn)
	offer.turn = 181
	CivvisControlConfig.SoloSeat = false
	check("ordinary hotseat stays local", read().proposed_turn, turn)
	CivvisControlConfig.SoloSeat = true
	CivvisSolo.mail = function() error("unavailable") end
	check("mail failure keeps the board", read().proposed_turn, turn)
end

print = realPrint
if failures > 0 then
	print(string.format("%d hotseat deal order check(s) failed", failures))
	os.exit(1)
end
print("all hotseat deal order checks passed")
