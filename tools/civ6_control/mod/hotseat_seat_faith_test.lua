-- Offline regression for the hotseat rule that a CIVVIS seat spares a fellow
-- seat's religion (`CivvisHotseatFaithRefused`).
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_seat_faith_test.lua
--
-- Hotseat rhai5-match-20261217T051110Z, turn 202: HolyRoller's Buddhism held
-- the majority in every civilization but MoonshotMaven's, another CIVVIS
-- seat, which bought counterweight Missionaries against it. A hotseat result
-- is ours when any of our seats wins.

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
local exported = { CivvisHotseatFaithRefused = true, CivvisApplyOrder = true, CivvisK = true,
	CivvisResolveActions = true, CivvisHotseatSpreaderRefused = true }
-- Operation and command rows resolve to their own names as hashes.
GameInfo = setmetatable({}, { __index = function(_, key)
	if key == "UnitOperations" or key == "UnitCommands" then
		return setmetatable({}, { __index = function(_, name) return { Hash = name } end })
	end
	return stub()
end })
setmetatable(_G, { __index = function(_, key)
	if exported[key] then return rawget(_G, key); end
	return stub()
end })

CivvisControlConfig = { PeaceRetryTurns = 5, DealSessions = false }

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
local refused = rawget(_G, "CivvisHotseatFaithRefused")
assert(type(refused) == "function", "CivvisControlAgent.lua did not export CivvisHotseatFaithRefused")
local applyOrder = rawget(_G, "CivvisApplyOrder")
assert(type(applyOrder) == "function", "CivvisControlAgent.lua did not export CivvisApplyOrder")
local resolveActions = rawget(_G, "CivvisResolveActions")
assert(type(resolveActions) == "function", "CivvisControlAgent.lua did not export CivvisResolveActions")
resolveActions()

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end

local cfg = CivvisControlConfig

-- Seat 0 founded religion 3 (HolyRoller's Buddhism), seat 1 religion 5
-- (TouristTrap's Catholicism); seat 2, MoonshotMaven, founded none; 4 is an
-- RHAI rival that founded 7 (Protestantism).
local founded = { [0] = 3, [1] = 5, [2] = -1, [4] = 7 }
local met = { [0] = true, [1] = true, [2] = true, [4] = true }
Players = setmetatable({}, { __index = function(_, id)
	return {
		GetReligion = function()
			return { GetReligionTypeCreated = function() return founded[id] end }
		end,
		GetDiplomacy = function()
			return { HasMet = function(_, other) return met[other] == true end }
		end,
	}
end })
-- Cities by the tile a religious unit stands on: (10, 10) is one of ours on
-- Buddhism, (20, 20) on Protestantism, (30, 30) on Catholicism, (40, 40) on
-- none; (50, 50) is in no city's borders.
local majorities = { ["10,10"] = 3, ["20,20"] = 7, ["30,30"] = 5, ["40,40"] = -1 }
Map = { GetPlot = function(x, y) return { key = tostring(x) .. "," .. tostring(y) } end }
Cities = { GetPlotPurchaseCity = function(plot)
	local majority = majorities[plot.key]
	if majority == nil then return nil end
	return { GetReligion = function()
		return { GetMajorityReligion = function() return majority end }
	end }
end }
-- The units on a tile, for a condemn: (60, 60) holds HolyRoller's Apostle,
-- (65, 65) a MoonshotMaven unit, (70, 70) an RHAI rival's.
local stacks = { ["60,60"] = { 0 }, ["65,65"] = { 2 }, ["70,70"] = { 4 } }
Units = { GetUnitsInPlotLayerID = function(x, y)
	local out = {}
	for _, owner in ipairs(stacks[tostring(x) .. "," .. tostring(y)] or {}) do
		out[#out + 1] = { GetOwner = function() return owner end }
	end
	return out
end }
local function unitAt(x, y, religion)
	return { GetX = function() return x end, GetY = function() return y end,
		GetReligionType = function() return religion end }
end

-- The rule itself, from MoonshotMaven (seat 2, science lane).
local protestant = 7
check("outside hotseat nothing is refused", refused(2, unitAt(10, 10, protestant), "SPREAD_RELIGION"), false)
cfg.Hotseat = true
cfg.HotseatSeats = { 0, 1, 2 }
cfg.VictoryLane = "science"
check("independent by default: spread is not refused",
	refused(2, unitAt(10, 10, protestant), "SPREAD_RELIGION"), false)
cfg.HotseatSparesSeatFaith = true
met[0] = false
check("unmet fellow seat's religion is not peeked",
	refused(2, unitAt(10, 10, protestant), "SPREAD_RELIGION"), false)
met[0] = true
check("a counterweight spread into our Buddhist city is refused",
	refused(2, unitAt(10, 10, protestant), "SPREAD_RELIGION"), true)
check("so is a purge of the fellow seat's faith there",
	refused(2, unitAt(10, 10, protestant), "REMOVE_HERESY"), true)
check("a spread into a TouristTrap-founded majority is refused too",
	refused(2, unitAt(30, 30, protestant), "SPREAD_RELIGION"), true)
check("a spread into an RHAI rival's faith stays allowed",
	refused(2, unitAt(20, 20, protestant), "SPREAD_RELIGION"), false)
check("a city with no majority stays open", refused(2, unitAt(40, 40, protestant), "SPREAD_RELIGION"), false)
check("outside any city's borders nothing is refused",
	refused(2, unitAt(50, 50, protestant), "SPREAD_RELIGION"), false)
check("a unit carrying a fellow seat's own faith may spread it",
	refused(2, unitAt(30, 30, 3), "SPREAD_RELIGION"), false)
check("seat numbers may come as text", refused("2", unitAt(10, 10, protestant), "SPREAD_RELIGION"), true)
check("other operations are not this rule's", refused(2, unitAt(10, 10, protestant), "FORTIFY"), false)
check("a seat outside the list is not held", refused(4, unitAt(10, 10, protestant), "SPREAD_RELIGION"), false)

-- The religious lane converts every civilization, fellow seats included.
cfg.VictoryLane = "religious"
check("the religious seat spreads into a fellow seat's majority",
	refused(0, unitAt(30, 30, 3), "SPREAD_RELIGION"), false)
check("and may purge it", refused(0, unitAt(30, 30, 3), "REMOVE_HERESY"), false)
check("but never condemns a fellow seat's unit", refused(0, unitAt(65, 65, 3), "CONDEMN_HERETIC"), true)
check("its own unit on the tile is no fellow seat's", refused(0, unitAt(60, 60, 3), "CONDEMN_HERETIC"), false)
cfg.VictoryLane = "science"
check("no seat condemns a fellow seat's unit", refused(2, unitAt(60, 60, nil), "CONDEMN_HERETIC"), true)
check("an RHAI rival's unit may be condemned", refused(2, unitAt(70, 70, nil), "CONDEMN_HERETIC"), false)
check("an empty tile holds no fellow seat's unit", refused(2, unitAt(80, 80, nil), "CONDEMN_HERETIC"), false)

-- Nothing founded by a fellow seat: nothing to spare.
founded[0], founded[1] = -1, -1
check("no fellow-founded faith: the spread goes", refused(2, unitAt(10, 10, protestant), "SPREAD_RELIGION"), false)
founded[0], founded[1] = 3, 5
cfg.HotseatSparesSeatFaith = false
check("switched off: nothing is refused", refused(2, unitAt(10, 10, protestant), "SPREAD_RELIGION"), false)
cfg.HotseatSparesSeatFaith = true

-- The order arm: the counterweight spread is refused before the engine is
-- asked; the same spread into an RHAI rival's faith reaches it.
local requested, at = false, { 10, 10 }
UnitManager = {
	GetUnit = function(_, id)
		return { GetID = function() return id end, GetX = function() return at[1] end,
			GetY = function() return at[2] end, GetOwner = function() return 2 end,
			GetType = function() return 1 end, GetUnitType = function() return 1 end,
			GetReligionType = function() return protestant end }
	end,
	CanStartOperation = function() return true end,
	RequestOperation = function() requested = true end,
	CanStartCommand = function() return true end,
	RequestCommand = function() requested = true end,
	GetOperationTargets = function() return {} end,
}
local function order(verb, x, y, turn)
	requested, at = false, { x, y }
	return applyOrder(stub(), 2, { kind = "unit", subject = "91", verb = verb }, turn)
end

local ok, reason = order("SPREAD_RELIGION", 10, 10, 167)
check("the counterweight spread order is refused", ok, false)
check("as a fellow seat's faith", reason, "hotseat_teammate_faith")
check("before the engine is asked", requested, false)
ok, reason = order("SPREAD_RELIGION", 20, 20, 168)
check("a spread into an RHAI rival's faith is not refused as a fellow seat's",
	reason ~= "hotseat_teammate_faith", true)
check("and reaches the engine", requested, true)
ok, reason = order("CONDEMN_HERETIC", 60, 60, 170)
check("a condemn of a fellow seat's Apostle is refused", reason, "hotseat_teammate_faith")
check("before the engine is asked", requested, false)

-- ★★ A seat off the religious lane buys only a fellow seat's spreaders
-- (`CivvisHotseatSpreaderRefused`). rhai5-match-20261218T075324Z:
-- TouristTrap (seat 1 here, Catholicism 5) bought 5 Catholic Missionaries
-- while HolyRoller's Buddhism (seat 0, religion 3) took its cities. A bought
-- unit carries its city's majority.
local buying = rawget(_G, "CivvisHotseatSpreaderRefused")
assert(type(buying) == "function", "CivvisControlAgent.lua did not export CivvisHotseatSpreaderRefused")
local function cityOn(majority)
	return { GetReligion = function()
		return { GetMajorityReligion = function()
			if majority == "throws" then error("no read") end
			return majority
		end }
	end }
end
cfg.Hotseat, cfg.VictoryLane = true, "culture"
cfg.HotseatBuysSeatFaith = true
check("a Missionary bought in a city on our own faith is refused", buying(1, cityOn(5), "UNIT_MISSIONARY"), true)
check("so is an Apostle", buying(1, cityOn(5), "UNIT_APOSTLE"), true)
check("and one in a city on an RHAI rival's faith", buying(1, cityOn(7), "UNIT_MISSIONARY"), true)
check("a Missionary bought in a city on HolyRoller's faith goes: it spreads the team's",
	buying(1, cityOn(3), "UNIT_MISSIONARY"), false)
check("an Apostle there too", buying(1, cityOn(3), "UNIT_APOSTLE"), false)
check("an Inquisitor is not this rule's", buying(1, cityOn(5), "UNIT_INQUISITOR"), false)
check("nor a Guru", buying(1, cityOn(5), "UNIT_GURU"), false)
check("nor a soldier", buying(1, cityOn(5), "UNIT_MUSKETMAN"), false)
check("an unread majority refuses nothing", buying(1, cityOn("throws"), "UNIT_MISSIONARY"), false)
check("seat numbers may come as text", buying("1", cityOn(5), "UNIT_MISSIONARY"), true)
check("a seat outside the list is not held", buying(4, cityOn(7), "UNIT_MISSIONARY"), false)
cfg.VictoryLane = "religious"
check("the religious seat buys in any city", buying(0, cityOn(5), "UNIT_MISSIONARY"), false)
cfg.VictoryLane = "culture"
founded[0], founded[2] = -1, -1
check("no fellow seat has founded a faith: nothing is refused", buying(1, cityOn(5), "UNIT_MISSIONARY"), false)
founded[0], founded[2] = 3, -1
cfg.HotseatBuysSeatFaith = false
check("switched off: nothing is refused", buying(1, cityOn(5), "UNIT_MISSIONARY"), false)
cfg.HotseatBuysSeatFaith = true
cfg.HotseatSparesSeatFaith = false
check("off with the rule it extends", buying(1, cityOn(5), "UNIT_MISSIONARY"), false)
cfg.HotseatSparesSeatFaith = true
cfg.Hotseat = nil
check("outside hotseat nothing is refused", buying(1, cityOn(5), "UNIT_MISSIONARY"), false)
cfg.Hotseat = true

-- The purchase arm: refused before the engine is asked.
local shop = cityOn(5)
local buyer = { GetCities = function() return { FindID = function() return shop end } end }
CityManager = {
	CanStartCommand = function() return true end,
	RequestCommand = function() requested = true end,
	GetCommandTargets = function() return {} end,
}
local function purchase(verb, majority, turn)
	requested, shop = false, cityOn(majority)
	return applyOrder(buyer, 1, { kind = "purchase_faith", subject = "65536", verb = verb }, turn)
end
ok, reason = purchase("UNIT_MISSIONARY", 5, 54)
check("the Catholic Missionary purchase is refused", ok, false)
check("as a fellow seat's faith", reason, "hotseat_teammate_faith")
check("before the engine is asked", requested, false)
ok, reason = purchase("UNIT_MISSIONARY", 3, 55)
check("a purchase in a Buddhist city is not refused as a fellow seat's faith",
	reason ~= "hotseat_teammate_faith", true)

-- Turn 158 in rhai5-match-20261220T210838Z. Haarlem offered TouristTrap
-- a 70 Faith Missionary and a 210 Faith Apostle that the purchase arm
-- would refuse. Keep the city's other choices and their prices.
local prices = { UNIT_MISSIONARY = 70, UNIT_APOSTLE = 210, UNIT_ROCK_BAND = 400 }
GameInfo.Yields = { YIELD_GOLD = { Index = 0 }, YIELD_FAITH = { Index = 1 } }
GameInfo.Units = function()
	local name
	return function()
		name = next(prices, name)
		if name then return { UnitType = name, Hash = name, PurchaseYield = "YIELD_FAITH" } end
	end
end
GameInfo.Buildings = function() return function() end end
GameInfo.Districts = GameInfo.Buildings
CityCommandTypes = { PARAM_UNIT_TYPE = 1, PARAM_YIELD_TYPE = 2, PURCHASE = 3 }
local function menu(majority, owner)
	local city = cityOn(majority)
	city.GetOwner = function() return owner end
	city.GetGold = function()
		return { GetPurchaseCost = function(self, currency, hash) return prices[hash] end }
	end
	local offered = {}
	for _, entry in ipairs(CivvisMenus.purchasable(city)) do offered[entry.t] = entry.f end
	return offered
end
cfg.VictoryLane = "culture"
local own = menu(5, 1)
check("no Missionary that the seat cannot buy", own.UNIT_MISSIONARY, nil)
check("no Apostle that the seat cannot buy", own.UNIT_APOSTLE, nil)
check("the Rock Band stays at its price", own.UNIT_ROCK_BAND, 400)
check("a fellow seat's faith is eligible", menu(3, 1).UNIT_MISSIONARY, 70)
check("an unreadable majority leaves the menu intact", menu("throws", 1).UNIT_APOSTLE, 210)
check("a missing owner leaves the menu intact", menu(5).UNIT_MISSIONARY, 70)
cfg.HotseatBuysSeatFaith = false
check("the same switch turns off the menu rule", menu(5, 1).UNIT_APOSTLE, 210)
cfg.HotseatBuysSeatFaith = true
cfg.VictoryLane = "religious"
check("the religious lane still buys its own faith", menu(3, 0).UNIT_MISSIONARY, 70)
cfg.VictoryLane = "science"
check("the science seat also spares the team religion", menu(7, 2).UNIT_MISSIONARY, nil)
cfg.Hotseat = nil
check("ordinary play keeps the menu", menu(5, 1).UNIT_APOSTLE, 210)
ok, reason = order("SPREAD_RELIGION", 10, 10, 171)
check("outside hotseat the rule is silent", reason ~= "hotseat_teammate_faith", true)

if failures > 0 then error(string.format("%d hotseat seat faith check(s) failed", failures)) end
print("hotseat seat faith: all checks passed")
