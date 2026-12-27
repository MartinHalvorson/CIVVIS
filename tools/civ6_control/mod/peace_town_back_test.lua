-- Offline regression for the first hotseat peace ask of a war, which asks a
-- Firaxis AI for the towns of ours it occupies (`CivvisPeaceTownBack`).
--
-- Run: lua5.1 tools/civ6_control/mod/peace_town_back_test.lua
--
-- 177 filmed seats to 2026-12-27: of 31 peaces with a rival that had taken a
-- town of ours, 11 gave it back, each because the rival's own package held it,
-- and none of our 454 asks named one. A qualifying entry is listed from the
-- rival's side, valid or only missing a dependency, not SubType 1 (a town we
-- hold of theirs), ours by origin and occupied, not one ceded long ago.

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
local exported = { CivvisPeaceTownBack = true, CivvisApplyOrder = true, CivvisK = true }
setmetatable(_G, { __index = function(_, key)
	if exported[key] then return rawget(_G, key); end
	return stub()
end })

CivvisControlConfig = { PeaceRetryTurns = 5, DealSessions = false }

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
local back = rawget(_G, "CivvisPeaceTownBack")
assert(type(back) == "function", "CivvisControlAgent.lua did not export CivvisPeaceTownBack")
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
local function city(id, name, owner, original, occupied)
	return {
		GetID = function() return id end, GetName = function() return name end,
		GetOwner = function() return owner end,
		GetOriginalOwner = function() return original end,
		IsOccupied = function() return occupied == true end,
		IsCapital = function() return false end,
		IsOriginalCapital = function() return false end,
	}
end
local held = {
	[327684] = city(327684, "Jiaodong", RIVAL, US, true),
	[327685] = city(327685, "Handan", RIVAL, US, true),
	[327686] = city(327686, "Ceded Long Ago", RIVAL, US, false),
	[196610] = city(196610, "Their Own", RIVAL, RIVAL, false),
	[393220] = city(393220, "Third Party", RIVAL, 2, true),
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
		Members = none } end, IsMajor = function() return true end,
		IsHuman = function() return false end },
}, { __index = function() return { IsMajor = function() return true end } end })

local added, removed
local function deal(refuses)
	added, removed = {}, {}
	local d = {}
	function d:AddItemOfType(kind, from, to, sub, value)
		if kind ~= DealItemTypes.CITIES then return nil end
		local entry = { from = from, to = to, sub = sub, value = value }
		added[#added + 1] = entry
		return {
			SetSubType = function(_, v) entry.subSet = v end,
			SetValueType = function(_, v) entry.valueSet = v end,
			IsValid = function() return not refuses end,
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

possible = {
	{ ForType = 327684, SubType = 0, IsValid = true },
	{ ForType = 327685, SubType = 2, IsValid = false, ValidationResult = 7 },
	{ ForType = 327686, SubType = 0, IsValid = true },
	{ ForType = 196610, SubType = 0, IsValid = true },
	{ ForType = 393220, SubType = 0, IsValid = true },
	{ ForType = 327684, SubType = 1, IsValid = true },
	{ ForType = 999, SubType = 0, IsValid = true },
}
local got = back(deal(), US, RIVAL)
check("listed from the rival's side", listedFor.from, RIVAL)
check("listed toward us", listedFor.to, US)
check("listed as cities", listedFor.kind, "cities")
check("both occupied towns are asked for", #got, 2)
check("the first is Jiaodong", got[1] and got[1].name, "Jiaodong")
check("a missing dependency still qualifies", got[2] and got[2].name, "Handan")
check("added from the rival", added[1] and added[1].from, RIVAL)
check("added to us", added[1] and added[1].to, US)
check("with the host's own subtype", added[2] and added[2].subSet, 2)
check("by city id", added[1] and added[1].valueSet, 327684)
check("nothing else is added", #added, 2)

possible = { { ForType = 327684, SubType = 0, IsValid = false, ValidationResult = 3 } }
check("an invalid entry is skipped", #back(deal(), US, RIVAL), 0)
possible = { { ForType = 327684, SubType = 0, IsValid = true } }
check("an item the deal refuses is withdrawn", #back(deal(true), US, RIVAL), 0)
check("and removed by its id", removed[1], 327684)
possible = nil
check("no list, nothing asked", #back(deal(), US, RIVAL), 0)

-- The order arm. The host lists the town from both sides: ours to ask for from
-- the rival's, ours to cede from our own.
DealManager.GetPossibleDealItems = function(from)
	return { { ForType = 327684, SubType = from == RIVAL and 0 or 1, IsValid = true } }
end
local function fixture(opts)
	opts = opts or {}
	local state = { asked = 0, ceded = 0, gold = 0 }
	local d = deal()
	local add = d.AddItemOfType
	function d:AddItemOfType(kind, from, to, sub, value)
		if kind == DealItemTypes.AGREEMENTS then
			return { SetSubType = function() end, SetLocked = function() end }
		end
		if kind == DealItemTypes.GOLD then state.gold = state.gold + 1; return nil end
		if from == RIVAL then
			if opts.throw then error("engine refused") end
			state.asked = state.asked + 1
		else
			state.ceded = state.ceded + 1
		end
		return add(self, kind, from, to, sub, value)
	end
	function d:Validate() end
	function d:IsValid() return true end
	DealManager.HasPendingDeal = function() return false end
	DealManager.ClearWorkingDeal = function() end
	DealManager.GetWorkingDeal = function() return d end
	DealManager.SendWorkingDeal = function(action) state.sent = action end
	return state, {
		GetDiplomacy = function() return { IsAtWarWith = function() return true end } end,
		GetTreasury = function() return { GetGoldBalance = function() return 500 end } end,
	}
end
CivvisControlConfig.Hotseat = true
local function peace(player, turn, y)
	return applyOrder(player, US, { kind = "peace", subject = tostring(RIVAL), x = 100, y = y }, turn)
end

local first, player = fixture()
local sent, reason = peace(player, 45)
check("the first ask submits", sent, true)
check("and is a plain submission", reason, "peace_submitted")
check("it asks for the town", first.asked, 1)
check("it does not cede it", first.ceded, 0)
check("it pays nothing", first.gold, 0)
check("it is a proposal", first.sent, "proposed")

local retry
retry, player = fixture()
sent = peace(player, 50)
check("the retry submits", sent, true)
check("without the town", retry.asked, 0)
check("which it cedes, as before", retry.ceded, 1)

local later
later, player = fixture()
sent = peace(player, 90, 1)
check("a later war asks again", later.asked, 1)
check("in place of a town of theirs", later.ceded, 0)

CivvisControlConfig.PeaceAsksTownBack = false
local off
off, player = fixture()
sent = peace(player, 130)
check("switched off: submits", sent, true)
check("switched off: cedes, as before", off.asked == 0 and off.ceded == 1, true)
CivvisControlConfig.PeaceAsksTownBack = nil

CivvisControlConfig.Hotseat = nil
local live
live, player = fixture()
sent = peace(player, 170)
check("outside hotseat: submits", sent, true)
check("outside hotseat: white peace", live.asked + live.ceded, 0)
CivvisControlConfig.Hotseat = true

local broke
broke, player = fixture({ throw = true })
sent, reason = peace(player, 210)
check("a throwing ask does not send", sent, false)
check("a throwing ask is named", reason, "town_back_failed")
check("nothing went out", broke.sent, nil)
broke, player = fixture({ throw = true })
sent = peace(player, 211)
check("the next ask goes out without it", sent, true)
check("and cedes, as before", broke.ceded, 1)

if failures > 0 then error(string.format("%d town-back check(s) failed", failures)) end
print("peace town back: all checks passed")
