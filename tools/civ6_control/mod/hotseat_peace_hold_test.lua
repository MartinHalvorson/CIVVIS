-- Hotseat: no peace is asked, accepted or offered back while the seat is
-- winning that war (`CivvisHotseatPeaceHold`, read by the real `applyOrder`
-- peace arm and by `CivvisHotseatAiPeace`).
--
-- The operator's condition for the hotseat peace arms: peace is always
-- favourable to us, and an AI never buys off an attack about to land. Across
-- the four matches of the series none of 247 peace asks and 102 AI peace
-- packages came with a city of that rival near falling to us; the closest was
-- Scotland's package to TouristTrap at turn 74 of rhai5-match-20261217T100113Z,
-- with Haddington at 2 of 200 and its walls at 13 of 100, a siege that came to
-- nothing. These cases pin both sides: a siege that can take the city holds the
-- peace, and every losing or pointless war still reaches the ask.
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_peace_hold_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
local exported = { CivvisApplyOrder = true, CivvisTrade = true, CivvisHotseatPeaceHold = true,
	CivvisHotseatAiPeace = true, CivvisHotseatAiPeacePrice = true, CivvisHotseatPeaceAccept = true,
	CivvisHotseatPeaceHeld = true, CivvisHotseatPeaceUnpaid = true }
setmetatable(_G, { __index = function(_, key)
	if exported[key] then return rawget(_G, key) end
	return stub()
end })

-- Seat 2 is ours; 1, 2 and 3 are CIVVIS seats; 4 is an RHAI AI.
CivvisControlConfig = { Hotseat = true, HotseatSeat = 2, HotseatSeats = { 1, 2, 3 },
	PeaceRetryTurns = 5, DealSessions = false }

local events = {}
local realPrint = print
print = function(line)
	if type(line) == "string" and line:find('"kind":"peace_', 1, true) then
		events[#events + 1] = line
	end
end

local turn = 120
Game = {
	GetLocalPlayer = function() return 2 end,
	GetCurrentGameTurn = function() return turn end,
}
DefenseTypes = { DISTRICT_GARRISON = "garrison", DISTRICT_OUTER = "outer" }
DealDirection = { OUTGOING = "outgoing", INCOMING = "incoming" }
DealItemTypes = { GOLD = "gold", AGREEMENTS = "agreements", CITIES = "cities" }
DealAgreementTypes = { MAKE_PEACE = "make_peace" }
DealProposalAction = { PROPOSED = "PROPOSED", CLOSED = "CLOSED", REJECTED = "REJECTED" }
GameInfo = {
	Units = {
		[1] = { UnitType = "UNIT_MAN_AT_ARMS", Domain = "DOMAIN_LAND" },
		[2] = { UnitType = "UNIT_CROSSBOWMAN", Domain = "DOMAIN_LAND" },
		[3] = { UnitType = "UNIT_QUADRIREME", Domain = "DOMAIN_SEA" },
		[4] = { UnitType = "UNIT_BUILDER", Domain = "DOMAIN_LAND" },
	},
}

-- The board: cities and units per player, a defence per plot, what seat 2 sees.
local board
local function reset()
	board = { cities = {}, units = {}, defence = {}, hidden = {} }
end
reset()
local function city(owner, name, x, y, opts)
	opts = opts or {}
	board.cities[owner] = board.cities[owner] or {}
	table.insert(board.cities[owner], {
		GetX = function() return x end, GetY = function() return y end,
		GetName = function() return name end,
		GetOriginalOwner = function() return opts.original or owner end,
		IsOccupied = function() return opts.occupied == true end,
	})
	board.defence[x .. "," .. y] = { damage = opts.damage or 0, max = 200,
		wall = opts.wall or 0, maxWall = opts.maxWall or 0 }
end
local function unit(owner, kind, x, y)
	board.units[owner] = board.units[owner] or {}
	local combat = kind == 4 and 0 or 35
	table.insert(board.units[owner], {
		GetType = function() return kind end, GetX = function() return x end,
		GetY = function() return y end, GetCombat = function() return combat end,
		GetRangedCombat = function() return kind == 2 and 40 or 0 end,
	})
end
local function members(list)
	return { Members = function()
		local i = 0
		return function()
			i = i + 1
			if list[i] == nil then return nil end
			return i, list[i]
		end
	end }
end
Map = {
	GetPlot = function(x, y) return { x = x, y = y } end,
	GetPlotDistance = function(x1, y1, x2, y2)
		return math.max(math.abs(x1 - x2), math.abs(y1 - y2))
	end,
}
CityManager = { GetDistrictAt = function(plot)
	local d = board.defence[plot.x .. "," .. plot.y]
	if d == nil then return nil end
	return {
		GetDefenseStrength = function() return 40 end,
		GetDamage = function(_, kind) return kind == "outer" and d.wall or d.damage end,
		GetMaxDamage = function(_, kind) return kind == "outer" and d.maxWall or d.max end,
	}
end }
PlayersVisibility = setmetatable({}, { __index = function()
	return { IsVisible = function(_, x, y) return not board.hidden[x .. "," .. y] end,
		IsUnitVisible = function(_, unit) return unit:GetX() ~= board.undetected end }
end })

local diplomacy = {
	HasMet = function() return true end,
	IsAtWarWith = function(_, other) return other == 3 or other == 4 end,
}
Players = setmetatable({}, { __index = function(_, id)
	return {
		IsHuman = function() return id ~= 4 end,
		IsMajor = function() return true end,
		GetDiplomacy = function() return diplomacy end,
		GetUnits = function() return members(board.units[id] or {}) end,
		GetCities = function() return members(board.cities[id] or {}) end,
		GetTreasury = function() return { GetGoldYield = function() return 60 end,
			GetTotalMaintenance = function() return 10 end,
			GetGoldBalance = function() return 300 end } end,
	}
end })
local player = Players[2]

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
local applyOrder = rawget(_G, "CivvisApplyOrder")
local hold = rawget(_G, "CivvisHotseatPeaceHold")
local aiPeace = rawget(_G, "CivvisHotseatAiPeace")
local trade = rawget(_G, "CivvisTrade")
assert(type(applyOrder) == "function", "CivvisControlAgent.lua did not export CivvisApplyOrder")
assert(type(hold) == "function", "CivvisControlAgent.lua did not export CivvisHotseatPeaceHold")
assert(type(aiPeace) == "function", "CivvisControlAgent.lua did not export CivvisHotseatAiPeace")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		realPrint(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		realPrint(string.format("ok   %s = %s", name, tostring(got)))
	end
end
-- The peace order as the bridge sends it; its reason, and the held row if any.
local function peace(subject)
	for i = #events, 1, -1 do events[i] = nil end
	local _, why = applyOrder(player, 2, { kind = "peace", subject = subject }, turn)
	local held
	for _, line in ipairs(events) do
		if line:find('"kind":"peace_held"', 1, true) then held = line end
	end
	return why, held
end
local function field(line, key)
	return line and line:match('"' .. key .. '":([^,}]+)')
end

-- 1. A siege that can take the city: walls down, a third of its hit points
-- gone, two of our soldiers within two tiles. No ask, no accept, no offer back.
reset()
city(4, "Canberra", 10, 10, { damage = 70, wall = 100, maxWall = 100 })
unit(2, 1, 11, 10); unit(2, 2, 9, 12)
local why, held = peace(4)
check("winning siege holds the peace", why, "peace_held_winning")
check("held row names the soldiers", field(held, "near"), "2")
check("held row names the city", field(held, "city"), '"Canberra"')

-- 2. Haddington, turn 74 of T100113Z: 2 of 200, walls 13 of 100, three of our
-- soldiers beside it. A siege that cannot yet take it: peace goes on.
reset()
city(4, "Haddington", 10, 10, { damage = 2, wall = 13, maxWall = 100 })
unit(2, 1, 11, 10); unit(2, 1, 9, 10); unit(2, 2, 10, 12)
why, held = peace(4)
check("a dent in the walls does not hold the peace", why ~= "peace_held_winning", true)
check("no held row for a dent", held, nil)

-- 3. Half its hit points gone, no walls, one soldier beside it: held.
reset()
city(4, "Sydney", 10, 10, { damage = 100 })
unit(2, 1, 10, 11)
check("half gone with one soldier holds", (peace(4)), "peace_held_winning")

-- 4. A quarter gone but only one soldier near: a pointless war still ends.
reset()
city(4, "Sydney", 10, 10, { damage = 60 })
unit(2, 1, 10, 11); unit(2, 1, 20, 20)
check("a lone soldier at a scratched city does not hold", (peace(4)) ~= "peace_held_winning", true)

-- 5. Ships, builders and soldiers out of reach are no siege.
reset()
city(4, "Darwin", 10, 10, { damage = 150, wall = 100, maxWall = 100 })
unit(2, 3, 11, 10); unit(2, 3, 9, 10); unit(2, 4, 10, 11); unit(2, 1, 13, 10)
check("ships, builders and distant soldiers are no siege", (peace(4)) ~= "peace_held_winning", true)

-- 6. A city we cannot see is not read.
reset()
city(4, "Perth", 10, 10, { damage = 150, wall = 100, maxWall = 100 })
unit(2, 1, 11, 10); unit(2, 1, 9, 10)
board.hidden["10,10"] = true
check("an unseen city holds nothing", (peace(4)) ~= "peace_held_winning", true)

-- 7. Our own city falling to them: peace stands even beside a winning siege.
reset()
city(4, "Canberra", 10, 10, { damage = 70, wall = 100, maxWall = 100 })
unit(2, 1, 11, 10); unit(2, 2, 9, 12)
city(2, "Jakarta", 30, 30, { damage = 120 })
unit(4, 1, 31, 30)
local reading = hold(2, 4)
check("the siege is still read", reading.siege ~= nil, true)
check("the falling city is read", reading.falling, "Jakarta")
check("a falling city of ours lets the peace through", (peace(4)) ~= "peace_held_winning", true)
-- ... but not a hurt city with no soldier of theirs in sight.
board.hidden["31,30"] = true
check("an unseen attacker reads no fall", (peace(4)), "peace_held_winning")
board.hidden["31,30"], board.undetected = nil, 31
check("an undetected attacker reads no fall on a visible plot", hold(2, 4).falling, nil)
board.undetected = nil

-- 7b. M3 T100113Z turn 192: Kerma, Nubia's own city, taken by the Ottomans
-- that turn, read 80 of 200 with its walls gone and four of TouristTrap's
-- soldiers beside it while Nubia lost a city every two turns. A city of ours
-- they hold more of than we hold of theirs is no war we are winning.
reset()
city(4, "Kerma", 10, 10, { damage = 80, wall = 400, maxWall = 400, original = 2, occupied = true })
unit(2, 1, 11, 10); unit(2, 1, 9, 10); unit(2, 2, 10, 12); unit(2, 2, 11, 11)
reading = hold(2, 4)
check("Kerma reads as a siege", reading.siege ~= nil, true)
check("they hold one of ours", reading.theirs_held, 1)
check("losing ground lets the peace through", (peace(4)) ~= "peace_held_winning", true)
-- ... and even ground (one each) holds again.
city(2, "Sennar", 30, 30, { original = 4, occupied = true })
check("even ground with a siege holds", (peace(4)), "peace_held_winning")

-- 7c. Walls three quarters gone, three of ours beside it: the breach is
-- about to land, held. M3 turn 155 Bremen's shape (walls 60 of 100, two
-- soldiers) is not.
reset()
city(4, "Brisbane", 10, 10, { damage = 0, wall = 75, maxWall = 100 })
unit(2, 1, 11, 10); unit(2, 1, 9, 10); unit(2, 2, 10, 12)
check("walls three quarters gone with three soldiers holds", (peace(4)), "peace_held_winning")
reset()
city(4, "Bremen", 10, 10, { damage = 0, wall = 60, maxWall = 100 })
unit(2, 1, 11, 10); unit(2, 1, 9, 10)
check("walls at sixty with two soldiers does not hold", (peace(4)) ~= "peace_held_winning", true)
reset()
city(4, "Brisbane", 10, 10, { damage = 0, wall = 75, maxWall = 100 })
unit(2, 1, 11, 10); unit(2, 1, 9, 10)
check("walls three quarters gone with two soldiers does not hold", (peace(4)) ~= "peace_held_winning", true)

-- 8. By default, another CIVVIS seat is held like any other rival; only when
-- team mode (`HotseatSeatsNeverWar = true`) is opted in does it yield.
reset()
city(3, "Uppsala", 10, 10, { damage = 70, wall = 100, maxWall = 100 })
unit(2, 1, 11, 10); unit(2, 2, 9, 12)
check("independent by default: the besieger holds against a CIVVIS rival", (peace(3)), "peace_held_winning")
reset()
city(3, "Uppsala", 10, 10, { damage = 70, wall = 100, maxWall = 100 })
unit(2, 1, 11, 10); unit(2, 2, 9, 12)
CivvisControlConfig.HotseatSeatsNeverWar = true
check("a protected teammate is never held", hold(2, 3), nil)
check("a protected teammate's peace reaches the arms", (peace(3)) ~= "peace_held_winning", true)
CivvisControlConfig.HotseatSeatsNeverWar = nil

-- 9. Off the hotseat table, or switched off: nothing is read.
reset()
city(4, "Canberra", 10, 10, { damage = 70, wall = 100, maxWall = 100 })
unit(2, 1, 11, 10); unit(2, 2, 9, 12)
CivvisControlConfig.HotseatHoldsAWinningWar = false
check("switched off holds nothing", hold(2, 4), nil)
check("switched off, the peace goes on", (peace(4)) ~= "peace_held_winning", true)
CivvisControlConfig.HotseatHoldsAWinningWar = nil
CivvisControlConfig.Hotseat = false
check("off the hotseat table holds nothing", hold(2, 4), nil)
CivvisControlConfig.Hotseat = true

-- 10. Ground: an AI losing cities to us is not paid to stop. The offer-back
-- arm reads the AI's pending package; the deal plumbing is the tested one of
-- hotseat_peace_accept_test.lua, so here it is stubbed to a priced package
-- and to deals the engine keeps pending: one that passes the hold is kept
-- for a later frame (`queued`).
local priceAsked
trade.seatTheirs = function() return true, { Items = function() return function() return nil end end,
	GetItemCount = function() return 0 end } end
trade.peaceAffordable = function() return true end
rawset(_G, "CivvisHotseatAiPeacePrice", function() return priceAsked end)
DealManager = { HasPendingDeal = function() return true end, SendWorkingDeal = function() end,
	ClearWorkingDeal = function() end }
local function offerBack()
	for i = #events, 1, -1 do events[i] = nil end
	trade.aiPeaceTried, trade.aiPeaceQueued = {}, nil
	local took = aiPeace(player, 2, 4, turn)
	local phase
	for _, line in ipairs(events) do
		if line:find('"kind":"peace_ai_offer"', 1, true) then phase = line:match('"phase":"([^"]+)"') end
	end
	return took, phase
end
reset()
city(2, "Canberra", 10, 10, { original = 4, occupied = true })
priceAsked = { gold = 13, gold_per_turn = 0, towns = 0 }
local took, phase = offerBack()
check("an AI losing ground is not paid", phase, "unpaid_losing")
check("and nothing is offered back", took, false)
-- The same price from a side that is not losing ground goes on to the deal.
reset()
took, phase = offerBack()
check("a side holding its own is offered back", phase, "queued")
-- They hold one of ours as well: even ground, the price is paid.
reset()
city(2, "Canberra", 10, 10, { original = 4, occupied = true })
city(4, "Makassar", 20, 20, { original = 2, occupied = true })
took, phase = offerBack()
check("even ground pays the price", phase, "queued")
-- Free peace from a side losing ground is always taken.
reset()
city(2, "Canberra", 10, 10, { original = 4, occupied = true })
priceAsked = { gold = 0, gold_per_turn = 0, towns = 0 }
took, phase = offerBack()
check("free peace from a losing side goes on", phase, "queued")

-- 11. Our own ask while they lose ground to us goes out white: no tribute,
-- sweetener or ceded town. Without ground it carries the sweetener as before.
-- No AI package here, and none kept from section 10.
trade.seatTheirs = function() return false end
trade.aiPeaceQueued = nil
local sent
local function workingDeal()
	local list = {}
	local d = {}
	function d:AddItemOfType(kind, from)
		local item = { kind = kind, from = from, id = #list + 1 }
		list[#list + 1] = item
		return {
			SetSubType = function(_, v) item.sub = v end, SetLocked = function() end,
			SetDuration = function(_, v) item.duration = v end,
			SetAmount = function(_, v) item.amount = v end, SetValueType = function() end,
			GetMaxAmount = function() return 999 end, IsValid = function() return true end,
			GetID = function() return item.id end,
		}
	end
	function d:RemoveItemByID(id)
		for i, item in ipairs(list) do if item.id == id then table.remove(list, i); return end end
	end
	function d:Validate() end
	function d:IsValid() return true end
	function d:GetItemCount() return #list end
	d.list = list
	return d
end
local current
DealManager = {
	HasPendingDeal = function() return false end,
	ClearWorkingDeal = function() current = workingDeal() end,
	GetWorkingDeal = function() current = current or workingDeal(); return current end,
	GetPossibleDealItems = function() return {} end,
	SendWorkingDeal = function(action) if action == "PROPOSED" then sent = current end end,
}
local function goldItems()
	local n = 0
	for _, item in ipairs((sent or {}).list or {}) do
		if item.kind == "gold" then n = n + 1 end
	end
	return n
end
local function ask(x)
	sent, current = nil, nil
	turn = turn + 10
	applyOrder(player, 2, { kind = "peace", subject = 4, x = x, y = 0 }, turn)
	return sent ~= nil
end
reset()
check("a war we hold our own in asks", ask(0), true)
check("and the ask carries the sweetener", goldItems(), 1)
check("a second ask carries the tribute too", ask(40) and goldItems(), 2)
reset()
city(2, "Canberra", 10, 10, { original = 4, occupied = true })
check("ground reads unpaid", rawget(_G, "CivvisHotseatPeaceUnpaid")(2, 4, turn + 10), true)
check("while they lose ground our ask goes out", ask(40), true)
check("white: no tribute and no sweetener", goldItems(), 0)

print = realPrint
if failures > 0 then
	error(failures .. " hotseat peace hold check(s) failed")
end
print("all hotseat peace hold checks passed")
