-- Dramatic Ages: one Wildcard slot goes to a golden card while one is on offer.
--
-- The mode takes the dedications away, so its golden cards are all a Golden Age pays.
-- The planner does not know them. Its deck filled every slot, and three rivals held
-- none in 25 turns of Golden Age (lab game b20-modes, t61-t85). This plays the agent's
-- own deck code, with the seat's part from CivvisSoloSeat.lua, against a host with that
-- game's government and cards.
--
-- Run: lua5.1 tools/civ6_control/mod/policy_golden_cards_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."
local realPrint = print
print = function() end

local checks, failures = 0, 0
local function check(name, got, want)
	checks = checks + 1
	if got == want then realPrint("ok   " .. name) else
		failures = failures + 1
		realPrint("FAIL " .. name .. ": " .. tostring(got) .. " != " .. tostring(want))
	end
end

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

local LOG = {}
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
CivvisControlConfig = { RunTag = "policy-golden-cards-test" }

local M, E, D, W = "SLOT_MILITARY", "SLOT_ECONOMIC", "SLOT_DIPLOMATIC", "SLOT_WILDCARD"
local rows = {
	{ "AGOGE", M }, { "CONSCRIPTION", M }, { "DISCIPLINE", M },
	{ "CARAVANSARIES", E }, { "COLONIZATION", E }, { "ILKUM", E },
	{ "NATURAL_PHILOSOPHY", E }, { "URBAN_PLANNING", E }, { "CHARISMATIC_LEADER", D },
	{ "MONASTICISM", W, "RequiresDarkAge" }, { "ISOLATIONISM", W, "RequiresDarkAge" },
	{ "FREE_ENQUIRY", W, "RequiresGoldenAge" }, { "MONUMENTALITY", W, "RequiresGoldenAge" },
	{ "EXODUS_OF_THE_EVANGELISTS", W, "RequiresGoldenAge" },
	{ "MANDALA_STATE", W, "RequiresGoldenAge" }, { "PRAETORIAN_GUARD", W, "RequiresGoldenAge" },
}
local policies, xp1, xp1Reads, byHash = {}, {}, 0, {}
for i, row in ipairs(rows) do
	local card = { Index = i, Hash = 1000 + i, PolicyType = "POLICY_" .. row[1], GovernmentSlotType = row[2], age = row[3] }
	policies[i], policies[card.PolicyType], byHash[card.Hash] = card, card, card
	if row[3] then xp1[card.PolicyType] = { [row[3]] = true } end
end
setmetatable(policies, { __call = function()
	local i = 0
	return function() i = i + 1; return rows[i] and policies[i] or nil end
end })
local slotRows = { { GovernmentSlotType = M }, { GovernmentSlotType = E }, { GovernmentSlotType = D }, { GovernmentSlotType = W } }
local slotIds = { [M] = 1, [E] = 2, [D] = 3, [W] = 4 }
for i = 1, 4 do slotRows[slotRows[i].GovernmentSlotType] = slotRows[i] end
GameInfo = setmetatable({
	Policies = policies, GovernmentSlots = slotRows,
	Policies_XP1 = setmetatable({}, { __index = function(_, key) xp1Reads = xp1Reads + 1; return xp1[key] end }),
	Districts = { [7] = { DistrictType = "DISTRICT_CAMPUS" }, [8] = { DistrictType = "DISTRICT_SEOWON" },
		[9] = { DistrictType = "DISTRICT_ENCAMPMENT" } },
	DistrictReplaces = function()
		local done = false
		return function()
			if not done then
				done = true
				return { CivUniqueDistrictType = "DISTRICT_SEOWON", ReplacesDistrictType = "DISTRICT_CAMPUS" }
			end
		end
	end,
}, { __index = function(_, key)
	if key == "UnitOperations" or key == "UnitCommands" then
		return setmetatable({}, { __index = function(_, name) return { Hash = name } end })
	end
	return stub()
end })

-- The host: a government's slots, the cards in them, and the age that opens the rest.
local host
local CLASSICAL_REPUBLIC, CHIEFDOM, MONARCHY = { E, E, D, W }, { M, E }, { M, M, E, D, W, W }
local function reset(government, cards)
	host = { slots = government, held = {}, mode = true, age = "RequiresGoldenAge", price = 0, made = false,
		turn = 61, calls = {}, districts = { { 7, true } }, refuses = {}, government = 1, civic = false }
	for i = 1, #government do
		host.held[i] = cards[i] and policies["POLICY_" .. cards[i]].Index or -1
	end
	LOG, xp1Reads = {}, 0
	CivvisControlConfig.VictoryLane, CivvisControlConfig.SoloEmbedded = nil, true
	if CivvisPolicy then
		CivvisPolicy.signature, CivvisPolicy.sent_signature, CivvisPolicy.sent_turn = nil, nil, -1
		CivvisPolicy.attempt_turn, CivvisPolicy.full_deck, CivvisPolicy.waiting = -1, nil, nil
		CivvisPolicy.pending, CivvisPolicy.savedHand = nil, false
		if CivvisSolo.golden then CivvisSolo.golden.tries = 0 end
	end
end
local function offered(hash)
	local card = byHash[hash]
	return card.age == nil or card.age == host.age
end
local culture = {
	GetNumPolicySlots = function() return #host.slots end,
	GetNumPolicySlotsOpen = function()
		local open = 0
		for i = 1, #host.slots do if host.held[i] < 0 then open = open + 1 end end
		return open
	end,
	GetSlotType = function(_, i) return slotIds[host.slots[i + 1]] end,
	GetSlotPolicy = function(_, i) return host.held[i + 1] end,
	GetCurrentGovernment = function() return host.government end,
	GetCostToUnlockPolicies = function() return host.price end,
	PolicyChangeMade = function() return host.made end,
	CivicCompletedThisTurn = function() return host.civic end,
	IsPolicyUnlocked = function(_, hash) return offered(hash) end,
	IsPolicyObsolete = function(_, hash) return not offered(hash) end,
	IsPolicyBanned = function() return false end,
	CanPolicyBeSlotted = function(_, hash) return offered(hash) end,
}
-- A request with a card in a slot that does not take it, or with a card the game refuses,
-- changes nothing at all.
function culture:RequestPolicyChanges(clear, add)
	host.calls[#host.calls + 1] = { clear = clear, add = add }
	for slot, hash in pairs(add) do
		local card, kind = byHash[hash], host.slots[slot + 1]
		assert(kind == W or kind == card.GovernmentSlotType, card.PolicyType .. " in " .. tostring(kind))
		if host.refuses[card.PolicyType] then return end
	end
	for _, slot in ipairs(clear) do host.held[slot + 1] = -1 end
	for slot, hash in pairs(add) do host.held[slot + 1] = byHash[hash].Index end
	host.made = true
end
local player = {
	GetCulture = function() return culture end,
	IsTurnActive = function() return true end,
	GetDistricts = function()
		return { Members = function()
			local list = {}
			for i, d in ipairs(host.districts) do
				list[i] = { GetType = function() return d[1] end, IsComplete = function() return d[2] end }
			end
			return ipairs(list)
		end }
	end,
}

setmetatable(_G, { __index = function(_, key)
	if key == "CivvisApplyOrder" or key == "CivvisPolicy" or key == "CivvisSolo" then return nil end
	return stub()
end })
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
local function text(name)
	local file = assert(io.open(here .. "/" .. name)); local all = file:read("*a"); file:close()
	return all
end
-- The seat's part, as it stands in the section that only the Steam mod gets.
CivvisSolo = { channel = { emit = function(_, _, line) LOG[#LOG + 1] = line; return true end } }
local part = text("CivvisSoloSeat.lua"):match("%-%- BEGIN only for the built%-in engine.-\n(\t%-%- [^\n]*DRAMATIC AGES.-)%-%- END only for the built%-in engine")
if part then assert(loadstring(part))() end
Game = {
	GetCurrentGameTurn = function() return host.turn end,
	GetLocalPlayer = function() return 0 end,
	IsAllowStrategicCommands = function() return true end,
}
GameConfiguration = {
	IsAnyMultiplayer = function() return false end,
	GetValue = function(key) if key == "GAMEMODE_DRAMATICAGES" and host.mode then return true end end,
}
Players = { [0] = player }
CivvisSeat = { mine = function() return true end }

local function short(list)
	local out = {}
	for _, name in ipairs(list) do out[#out + 1] = (name:gsub("^POLICY_", "")) end
	table.sort(out)
	return table.concat(out, ",")
end
local function held()
	local names = {}
	for i = 1, #host.slots do
		if host.held[i] >= 0 then names[#names + 1] = policies[host.held[i]].PolicyType end
	end
	return short(names)
end
local function wild()
	local names = {}
	for i, kind in ipairs(host.slots) do
		if kind == W then names[#names + 1] = host.held[i] >= 0 and policies[host.held[i]].PolicyType or "-" end
	end
	return short(names)
end
-- The turn's board: what the agent reads of its own hand, and the slots it reports.
local function board()
	local details, names = {}, {}
	for i, kind in ipairs(host.slots) do
		local name = host.held[i] >= 0 and policies[host.held[i]].PolicyType or nil
		details[i] = { slot = i - 1, slot_type = kind, policy = name }
		names[#names + 1] = name
	end
	CivvisPolicy.observe(0, culture, names, host.turn, #host.slots)
	local golden = CivvisControlConfig.SoloEmbedded and CivvisSolo.golden
	if golden then details = golden.beside(player, culture, details) end
	local kinds = CivvisPolicy.slotTypes(details) or {}
	return string.format("%d/%d/%d/%d", kinds[M] or 0, kinds[E] or 0, kinds[D] or 0, kinds[W] or 0)
end
local function nextTurn(price)
	host.turn, host.made, host.price, host.civic = host.turn + 1, false, price or 0, false
	return board()
end
local function deck(text)
	local names = {}
	for name in text:gmatch("[^,]+") do names[#names + 1] = "POLICY_" .. name end
	local _, why = CivvisApplyOrder(player, 0, { kind = "policy_deck", verb = table.concat(names, ",") }, host.turn)
	return why
end
-- End Turn, as the agent asks for it: a card change may hold it for a moment.
local clock = 100
local function endTurn()
	clock = clock + 10
	local waits = CivvisPolicy.settleDeck(host.turn, clock)
	CivvisPolicy.settleDeck(host.turn, clock + 1)
	return waits
end
local function lastEvent(kind)
	for i = #LOG, 1, -1 do
		if LOG[i]:find('"kind":"' .. kind .. '"', 1, true) then return LOG[i] end
	end
	return ""
end

-- 1. Seat 1 of b20-modes at t64: the planner wants Ilkum, and a golden card is on offer.
local REPUBLIC = { "COLONIZATION", "NATURAL_PHILOSOPHY", "CHARISMATIC_LEADER", "URBAN_PLANNING" }
reset(CLASSICAL_REPUBLIC, REPUBLIC)
check("before, the board shows every slot", board(), "0/2/1/1")
check("the planner's deck goes out", deck("CHARISMATIC_LEADER,ILKUM,NATURAL_PHILOSOPHY,URBAN_PLANNING"), "policy_deck")
check("with the golden card in the Wildcard slot", wild(), "FREE_ENQUIRY")
check("for the one card the seat did not hold", held(),
	"CHARISMATIC_LEADER,FREE_ENQUIRY,NATURAL_PHILOSOPHY,URBAN_PLANNING")
check("in one request", #host.calls, 1)
check("that clears every slot first", #host.calls[1].clear, 4)

-- 2. The planner now plans the other three, and nobody takes a card out again.
check("the board counts that slot out", nextTurn(), "0/2/1/0")
check("the planner's three cards are in already",
	deck("CHARISMATIC_LEADER,NATURAL_PHILOSOPHY,URBAN_PLANNING"), "policy_deck_already_applied")
check("End Turn has nothing to add", endTurn(), false)
check("a deck planned before the card was in changes nothing",
	deck("CHARISMATIC_LEADER,ILKUM,NATURAL_PHILOSOPHY,URBAN_PLANNING"), "policy_deck_already_applied")
check("no second request", #host.calls, 1)
nextTurn()
check("a card it does trade goes in", deck("CARAVANSARIES,CHARISMATIC_LEADER,NATURAL_PHILOSOPHY"), "policy_deck")
check("beside the golden card", held(), "CARAVANSARIES,CHARISMATIC_LEADER,FREE_ENQUIRY,NATURAL_PHILOSOPHY")
for turn = 1, 12 do
	nextTurn()
	host.civic = turn % 2 == 0
	deck("CARAVANSARIES,CHARISMATIC_LEADER,NATURAL_PHILOSOPHY")
	endTurn()
end
check("twelve free changes later still two requests", #host.calls, 2)

-- 3. The Golden Age ends: the slot is the planner's again, whether the game empties it or not.
for _, emptied in ipairs({ true, false }) do
	local name = emptied and "emptied: " or "left in: "
	reset(CLASSICAL_REPUBLIC, { "CARAVANSARIES", "NATURAL_PHILOSOPHY", "CHARISMATIC_LEADER", "FREE_ENQUIRY" })
	check(name .. "while it lasts the slot is taken", board(), "0/2/1/0")
	host.age = "RequiresDarkAge"
	if emptied then host.held[4] = -1 end
	check(name .. "then the board shows it again", nextTurn(), "0/2/1/1")
	check(name .. "the planner's four cards go in",
		deck("CARAVANSARIES,CHARISMATIC_LEADER,NATURAL_PHILOSOPHY,URBAN_PLANNING"), "policy_deck")
	check(name .. "and no dark card with them", held(),
		"CARAVANSARIES,CHARISMATIC_LEADER,NATURAL_PHILOSOPHY,URBAN_PLANNING")
	nextTurn()
	check(name .. "which settles it", deck("CARAVANSARIES,CHARISMATIC_LEADER,NATURAL_PHILOSOPHY,URBAN_PLANNING"),
		"policy_deck_already_applied")
end

-- 4. Seat 1 at t61: the era opens the deck, and the planner changes nothing.
reset(CLASSICAL_REPUBLIC, REPUBLIC)
board()
check("End Turn takes the card itself", endTurn(), true)
check("for the one in the Wildcard slot", held(), "CHARISMATIC_LEADER,COLONIZATION,FREE_ENQUIRY,NATURAL_PHILOSOPHY")
check("once", #host.calls, 1)
nextTurn()
check("and not again", endTurn() or #host.calls > 1, false)

-- 5. A change that costs Gold is not made, and the planner is told of its own deck.
reset(CLASSICAL_REPUBLIC, REPUBLIC)
host.price = 130
board()
check("no free change, no golden card", endTurn() or #host.calls > 0, false)
check("the deck waits", deck("CHARISMATIC_LEADER,ILKUM,NATURAL_PHILOSOPHY,URBAN_PLANNING"), "policy_change_locked")
check("and is named as the planner ordered it", lastEvent("policy_deck_deferred"):find(
	'"desired":["POLICY_CHARISMATIC_LEADER","POLICY_ILKUM","POLICY_NATURAL_PHILOSOPHY","POLICY_URBAN_PLANNING"]', 1, true) ~= nil, true)

-- 6. Which card: the lane's best that pays here.
for _, case in ipairs({
	{ "science", { { 7, true } }, "FREE_ENQUIRY" }, { "science", { { 8, true } }, "FREE_ENQUIRY" },
	{ "science", { { 7, false }, { 9, true } }, "MONUMENTALITY" }, { "culture", { { 7, true } }, "MONUMENTALITY" },
	{ "domination", { { 7, true } }, "PRAETORIAN_GUARD" }, { "religious", { { 7, true } }, "MONUMENTALITY" },
}) do
	reset(CLASSICAL_REPUBLIC, REPUBLIC)
	CivvisControlConfig.VictoryLane, host.districts = case[1], case[2]
	board(); endTurn()
	check("a " .. case[1] .. " seat with district " .. case[2][1][1] .. (case[2][1][2] and "" or " unfinished"), wild(), case[3])
end

-- 7. Two Wildcard slots: one golden card, and the planner keeps the other.
reset(MONARCHY, { nil, nil, "URBAN_PLANNING", "CHARISMATIC_LEADER", "NATURAL_PHILOSOPHY", "COLONIZATION" })
host.held = { -1, -1, policies.POLICY_URBAN_PLANNING.Index, policies.POLICY_CHARISMATIC_LEADER.Index,
	policies.POLICY_NATURAL_PHILOSOPHY.Index, policies.POLICY_COLONIZATION.Index }
board()
check("a deck for six slots", deck("CHARISMATIC_LEADER,COLONIZATION,CONSCRIPTION,DISCIPLINE,NATURAL_PHILOSOPHY,URBAN_PLANNING"), "policy_deck")
check("keeps its Military cards, which need no Wildcard slot", held(),
	"CHARISMATIC_LEADER,COLONIZATION,CONSCRIPTION,DISCIPLINE,FREE_ENQUIRY,URBAN_PLANNING")
check("one Wildcard slot is left to the planner", nextTurn(), "2/1/1/1")

-- 8. No Wildcard slot, no golden card; and a deck for another government is refused as ever.
reset(CHIEFDOM, { "AGOGE", "URBAN_PLANNING" })
check("Chiefdom shows its two slots", board(), "1/1/0/0")
check("and its deck goes out as it is", deck("AGOGE,NATURAL_PHILOSOPHY") .. " " .. held(), "policy_deck AGOGE,NATURAL_PHILOSOPHY")
check("with nothing to add", endTurn(), false)
reset(CLASSICAL_REPUBLIC, REPUBLIC)
board()
check("three Military cards still do not fit one Wildcard slot", deck("AGOGE,CONSCRIPTION,DISCIPLINE,URBAN_PLANNING"),
	"policy_deck_does_not_fit")
check("and nothing is sent", #host.calls, 0)

-- 9. A card the game will not take holds the planner's deck up twice, not for ever.
reset(CLASSICAL_REPUBLIC, REPUBLIC)
host.refuses.POLICY_FREE_ENQUIRY, host.refuses.POLICY_MONUMENTALITY = true, true
host.refuses.POLICY_PRAETORIAN_GUARD, host.refuses.POLICY_MANDALA_STATE = true, true
board()
for try = 1, 2 do
	deck("CARAVANSARIES,CHARISMATIC_LEADER,NATURAL_PHILOSOPHY,URBAN_PLANNING"); nextTurn()
	check("try " .. try .. " changed nothing", held(), "CHARISMATIC_LEADER,COLONIZATION,NATURAL_PHILOSOPHY,URBAN_PLANNING")
end
deck("CARAVANSARIES,CHARISMATIC_LEADER,NATURAL_PHILOSOPHY,URBAN_PLANNING"); nextTurn()
check("then the deck goes out alone", held(), "CARAVANSARIES,CHARISMATIC_LEADER,NATURAL_PHILOSOPHY,URBAN_PLANNING")
check("and no golden card is tried again", endTurn() or #host.calls > 3, false)
host.age, host.refuses = nil, {}
nextTurn()
host.age = "RequiresGoldenAge"
nextTurn()
check("before the next Golden Age", endTurn() and wild(), "FREE_ENQUIRY")

-- 10. A Dark Age: its cards have drawbacks and are the planner's business.
reset(CLASSICAL_REPUBLIC, REPUBLIC)
host.age = "RequiresDarkAge"
check("every slot is on the board", board(), "0/2/1/1")
check("nothing at End Turn", endTurn(), false)
deck("CHARISMATIC_LEADER,ILKUM,NATURAL_PHILOSOPHY,URBAN_PLANNING")
check("the deck as ordered", held(), "CHARISMATIC_LEADER,ILKUM,NATURAL_PHILOSOPHY,URBAN_PLANNING")

-- 11. Without the mode nothing changes, even with such cards on offer, and nobody asks.
reset(CLASSICAL_REPUBLIC, REPUBLIC)
host.mode = false
check("the board shows every slot", board(), "0/2/1/1")
check("End Turn adds nothing", endTurn(), false)
check("the deck goes out", deck("CHARISMATIC_LEADER,ILKUM,NATURAL_PHILOSOPHY,URBAN_PLANNING"), "policy_deck")
check("as ordered", held(), "CHARISMATIC_LEADER,ILKUM,NATURAL_PHILOSOPHY,URBAN_PLANNING")
check("no card was looked at for its age", xp1Reads, 0)

-- 12. Nor for a seat of the ladder or the desktop app, which plays with the mode as before.
reset(CLASSICAL_REPUBLIC, REPUBLIC)
CivvisControlConfig.SoloEmbedded = nil
check("its board shows every slot", board(), "0/2/1/1")
check("nothing at End Turn", endTurn(), false)
deck("CHARISMATIC_LEADER,ILKUM,NATURAL_PHILOSOPHY,URBAN_PLANNING")
check("its deck as ordered", held(), "CHARISMATIC_LEADER,ILKUM,NATURAL_PHILOSOPHY,URBAN_PLANNING")

-- 13. A failure in here costs the golden card, never the planner's deck or its board.
reset(CLASSICAL_REPUBLIC, REPUBLIC)
player.GetDistricts = function() error("no districts") end
check("the board stands", board(), "0/2/1/1")
check("End Turn goes on", endTurn(), false)
deck("CHARISMATIC_LEADER,ILKUM,NATURAL_PHILOSOPHY,URBAN_PLANNING")
check("and the deck goes out", held(), "CHARISMATIC_LEADER,ILKUM,NATURAL_PHILOSOPHY,URBAN_PLANNING")

-- 14. And the board the planner reads is built that way.
check("the board's slots are those beside the golden cards", text("CivvisControlAgent.lua"):find(
	"and CivvisSolo.golden.beside(player, pcult, policy_slot_details) or policy_slot_details),", 1, true) ~= nil, true)

realPrint(checks .. " checks, " .. failures .. " failures")
os.exit(failures == 0 and 0 or 1)
