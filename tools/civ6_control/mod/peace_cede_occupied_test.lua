-- Offline regression for the hotseat peace offer that cedes the towns the
-- rival already holds (`CivvisPeaceCedeOccupied`).
--
-- Run: lua5.1 tools/civ6_control/mod/peace_cede_occupied_test.lua
--
-- Hotseat rhai5-match-20261217T013828Z: Cree held Scythia's Kul Oba and India
-- held Ethiopia's Mekele; each answered our white peace with mutual peace and
-- that occupied town ceded on our side. A qualifying entry is the shipped
-- screen's own (Expansion2 DiplomacyDealView.lua :1907-1944, :1574-1597):
-- listed from our side, SubType 1 (CEDE_OCCUPIED), its ID in the occupier's
-- list, valid or only missing a dependency; the occupier is the subject, the
-- town is ours by origin and never a capital.

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
local exported = { CivvisPeaceCedeOccupied = true, CivvisApplyOrder = true, CivvisK = true }
setmetatable(_G, { __index = function(_, key)
	if exported[key] then return rawget(_G, key); end
	return stub()
end })

CivvisControlConfig = { PeaceRetryTurns = 5, DealSessions = false }

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
local cede = rawget(_G, "CivvisPeaceCedeOccupied")
assert(type(cede) == "function", "CivvisControlAgent.lua did not export CivvisPeaceCedeOccupied")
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

-- Seat 0 (us) at war with seat 1 (the occupier).
local US, RIVAL = 0, 1
local function city(id, name, owner, original, capital, originalCapital)
	return {
		GetID = function() return id end, GetName = function() return name end,
		GetOwner = function() return owner end,
		GetOriginalOwner = function() return original end,
		IsCapital = function() return capital == true end,
		IsOriginalCapital = function() return originalCapital == true end,
	}
end
-- In the occupier's list (`FindID` on the subject's cities).
local held = {
	[262147] = city(262147, "Kul Oba", RIVAL, US),
	[262148] = city(262148, "Issyk", RIVAL, US),
	[65536] = city(65536, "Pokrovka", RIVAL, US, false, true),
	[131073] = city(131073, "Now Capital", RIVAL, US, true, false),
	[196610] = city(196610, "Their Own", RIVAL, RIVAL),
	[393220] = city(393220, "Third Party", RIVAL, 2),
}
local possible, listedFor
DealValidationResult = { MISSING_DEPENDENCY = 7 }
DealItemTypes = { AGREEMENTS = "agreements", GOLD = "gold", CITIES = "cities" }
DealAgreementTypes = { MAKE_PEACE = "make_peace" }
DealDirection = { OUTGOING = "outgoing" }
DealProposalAction = { PROPOSED = "proposed" }
local function none() return function() return nil end end
Players = setmetatable({
	[US] = { GetCities = function() return { Members = none } end,
		IsMajor = function() return true end },
	[RIVAL] = { GetCities = function() return { FindID = function(_, id) return held[id] end,
		Members = none } end, IsMajor = function() return true end },
}, { __index = function() return { IsMajor = function() return true end } end })

local added, removed
local function deal(validFor)
	added, removed = {}, {}
	local d = {}
	function d:AddItemOfType(kind, from, to, sub, value)
		if kind ~= DealItemTypes.CITIES then return nil end
		local entry = { kind = kind, from = from, to = to, sub = sub, value = value }
		added[#added + 1] = entry
		return {
			SetSubType = function(_, v) entry.subSet = v end,
			SetValueType = function(_, v) entry.valueSet = v end,
			IsValid = function() return validFor == nil or validFor[value] == true end,
			GetID = function() return value end,
		}
	end
	function d:RemoveItemByID(id) removed[#removed + 1] = id end
	return d
end
DealManager = {
	GetPossibleDealItems = function(from, to, kind)
		listedFor = { from = from, to = to, kind = kind }
		return possible
	end,
}

-- The two qualifying towns are ceded; a capital, an original capital, the
-- rival's own town, a third party's town and our own (SubType 0) are not.
possible = {
	{ ForType = 262147, SubType = 1, IsValid = true },
	{ ForType = 262148, SubType = 1, IsValid = false, ValidationResult = 7 },
	{ ForType = 65536, SubType = 1, IsValid = true },
	{ ForType = 131073, SubType = 1, IsValid = true },
	{ ForType = 196610, SubType = 1, IsValid = true },
	{ ForType = 393220, SubType = 1, IsValid = true },
	{ ForType = 262147, SubType = 0, IsValid = true },
	{ ForType = 999, SubType = 1, IsValid = true },
}
local got = cede(deal(), US, RIVAL)
check("listed from our side", listedFor.from, US)
check("listed toward the rival", listedFor.to, RIVAL)
check("listed as cities", listedFor.kind, "cities")
check("two towns ceded", #got, 2)
check("first ceded is Kul Oba", got[1] and got[1].name, "Kul Oba")
check("a missing dependency still qualifies", got[2] and got[2].name, "Issyk")
check("added from us", added[1] and added[1].from, US)
check("added to the rival", added[1] and added[1].to, RIVAL)
check("CEDE_OCCUPIED subtype", added[1] and added[1].sub, 1)
check("subtype set", added[1] and added[1].subSet, 1)
check("by city id", added[1] and added[1].valueSet, 262147)
check("only the qualifying items are added", #added, 2)

possible = { { ForType = 262147, SubType = 1, IsValid = false, ValidationResult = 3 } }
check("an invalid entry is skipped", #cede(deal(), US, RIVAL), 0)
possible = { { ForType = 262147, SubType = 1, IsValid = true } }
got = cede(deal({}), US, RIVAL)
check("an item the deal refuses is withdrawn", #got, 0)
check("and removed by its id", removed[1], 262147)
possible = nil
check("no list, nothing ceded", #cede(deal(), US, RIVAL), 0)

-- The order arm: a hotseat white peace carries the cession before the send;
-- outside hotseat, or with `PeaceCedesOccupied = false`, it is white peace.
local function fixture(opts)
	opts = opts or {}
	local state = { calls = {}, items = {} }
	local d = deal()
	local add = d.AddItemOfType
	function d:AddItemOfType(kind, from, to, sub, value)
		state.items[#state.items + 1] = kind
		if kind == DealItemTypes.AGREEMENTS then
			return { SetSubType = function() end, SetLocked = function() end }
		end
		if kind == DealItemTypes.CITIES and opts.throw then error("engine refused") end
		return add(self, kind, from, to, sub, value)
	end
	function d:Validate() end
	function d:IsValid() return true end
	DealManager.HasPendingDeal = function() return false end
	DealManager.ClearWorkingDeal = function() end
	DealManager.GetWorkingDeal = function() return d end
	DealManager.SendWorkingDeal = function(action) state.sent = action end
	local player = {
		GetDiplomacy = function() return { IsAtWarWith = function() return true end } end,
		GetTreasury = function() return { GetGoldBalance = function() return 0 end } end,
	}
	return state, player
end
local function ceded(state)
	local n = 0
	for _, kind in ipairs(state.items) do if kind == DealItemTypes.CITIES then n = n + 1 end end
	return n
end
possible = { { ForType = 262147, SubType = 1, IsValid = true } }

-- The rival is one of the computer's: a seat's offer goes out in a session.
rawget(Players, RIVAL).IsHuman = function() return false end
CivvisControlConfig.Hotseat = true
local function peace(player, turn, y)
	return applyOrder(player, US, { kind = "peace", subject = tostring(RIVAL), y = y }, turn)
end
local hot, hotPlayer = fixture()
local sent, reason = peace(hotPlayer, 49)
check("hotseat peace submits", sent, true)
check("hotseat peace reason", reason, "peace_submitted")
check("hotseat peace cedes the occupied town", ceded(hot), 1)
check("hotseat peace is a proposal", hot.sent, "proposed")

CivvisControlConfig.PeaceCedesOccupied = false
local off, offPlayer = fixture()
sent = peace(offPlayer, 55)
check("switched off: still submits", sent, true)
check("switched off: white peace", ceded(off), 0)
CivvisControlConfig.PeaceCedesOccupied = nil

local ask, askPlayer = fixture()
sent = peace(askPlayer, 67, 1)
check("a city ask still submits", sent, true)
check("a city ask is never a cession", ceded(ask), 0)

CivvisControlConfig.Hotseat = nil
local live, livePlayer = fixture()
sent = peace(livePlayer, 73)
check("outside hotseat: submits", sent, true)
check("outside hotseat: white peace", ceded(live), 0)

CivvisControlConfig.Hotseat = true
local broke, brokePlayer = fixture({ throw = true })
sent, reason = peace(brokePlayer, 79)
check("a throwing cession does not send", sent, false)
check("a throwing cession is named", reason, "cede_failed")
check("nothing went out", broke.sent, nil)
local after, afterPlayer = fixture({ throw = true })
sent = peace(afterPlayer, 80)
check("the next ask goes out white", sent, true)
check("without a cession", ceded(after), 0)

if failures > 0 then error(string.format("%d peace cession check(s) failed", failures)) end
print("peace cede occupied: all checks passed")
