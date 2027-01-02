-- Offline regression for the hotseat rule that a CIVVIS seat runs no hostile
-- spy mission in another CIVVIS seat's city (`CivvisHotseatSpyRefused`).
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_seat_spy_test.lua
--
-- Hotseat rhai5-match-20261217T051110Z: MoonshotMaven led the tech race and
-- both other CIVVIS seats posted Spies "against Scotland's space race" in its
-- cities. A hotseat result is ours when any of our seats wins.

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
local exported = { CivvisHotseatSpyRefused = true, CivvisApplyOrder = true, CivvisK = true,
	CivvisResolveActions = true }
-- Operation rows resolve to their own names as hashes.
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
local refused = rawget(_G, "CivvisHotseatSpyRefused")
assert(type(refused) == "function", "CivvisControlAgent.lua did not export CivvisHotseatSpyRefused")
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

-- The map: (10, 10) is seat 2's Edinburgh, (20, 20) an RHAI rival's (3)
-- city, (30, 30) our own, (40, 40) unowned.
local owners = { ["10,10"] = 2, ["20,20"] = 3, ["30,30"] = 1, ["40,40"] = -1 }
Map = {
	GetPlot = function(x, y)
		local owner = owners[tostring(x) .. "," .. tostring(y)]
		if owner == nil then return nil end
		return { GetOwner = function() return owner end }
	end,
}

-- The rule itself, from seat 1.
check("outside hotseat nothing is refused", refused(1, "SPY_DISRUPT_ROCKETRY", 10, 10), false)
cfg.Hotseat = true
cfg.HotseatSeats = { 0, 1, 2 }
check("independent by default: spy mission allowed", refused(1, "SPY_DISRUPT_ROCKETRY", 10, 10), false)
cfg.HotseatSpiesSpareSeats = true
for _, verb in ipairs({ "SPY_DISRUPT_ROCKETRY", "SPY_SABOTAGE_PRODUCTION", "SPY_SIPHON_FUNDS",
		"SPY_GREAT_WORK_HEIST", "SPY_NEUTRALIZE_GOVERNOR", "SPY_RECRUIT_PARTISANS",
		"SPY_FOMENT_UNREST", "SPY_FABRICATE_SCANDAL", "SPY_BREACH_DAM" }) do
	check(verb .. " in a fellow seat's city is refused", refused(1, verb, 10, 10), true)
end
for _, verb in ipairs({ "SPY_TRAVEL_NEW_CITY", "SPY_COUNTERSPY", "SPY_LISTENING_POST",
		"SPY_GAIN_SOURCES", "SPY_STEAL_TECH_BOOST" }) do
	check(verb .. " in a fellow seat's city stays allowed", refused(1, verb, 10, 10), false)
end
check("seat numbers may come as text", refused("1", "SPY_DISRUPT_ROCKETRY", 10, 10), true)
check("a hostile mission on an RHAI rival is allowed", refused(1, "SPY_DISRUPT_ROCKETRY", 20, 20), false)
check("our own city is no fellow seat's", refused(1, "SPY_SABOTAGE_PRODUCTION", 30, 30), false)
check("an unowned plot is no fellow seat's", refused(1, "SPY_SABOTAGE_PRODUCTION", 40, 40), false)
check("an unreadable plot is no fellow seat's", refused(1, "SPY_SABOTAGE_PRODUCTION", 50, 50), false)
check("a seat outside the list is not held", refused(4, "SPY_DISRUPT_ROCKETRY", 10, 10), false)
cfg.HotseatSpiesSpareSeats = false
check("switched off: nothing is refused", refused(1, "SPY_DISRUPT_ROCKETRY", 10, 10), false)
cfg.HotseatSpiesSpareSeats = true
cfg.HotseatSeats = nil
check("no seat list: nothing is refused", refused(1, "SPY_DISRUPT_ROCKETRY", 10, 10), false)
cfg.HotseatSpiesSpareSeats = nil

-- The order arm: a hostile mission at a fellow seat's city is refused before
-- the engine is asked; the same mission at an RHAI rival's city reaches it.
local requested
UnitManager = {
	GetUnit = function(_, id)
		return { GetID = function() return id end, GetX = function() return 0 end,
			GetY = function() return 0 end, GetOwner = function() return 1 end,
			GetType = function() return 1 end, GetUnitType = function() return 1 end }
	end,
	CanStartOperation = function() return true end,
	RequestOperation = function() requested = true end,
	GetOperationTargets = function() return {} end,
}
local function spy(verb, x, y, turn)
	requested = false
	return applyOrder(stub(), 1, { kind = "unit", subject = "77", verb = verb, x = x, y = y }, turn)
end

cfg.Hotseat = true
cfg.HotseatSeats = { 0, 1, 2 }
cfg.HotseatSpiesSpareSeats = true
local ok, reason = spy("SPY_DISRUPT_ROCKETRY", 10, 10, 158)
check("the order on a fellow seat's Spaceport is refused", ok, false)
check("as a teammate's", reason, "hotseat_teammate_spy")
check("before the engine is asked", requested, false)
ok, reason = spy("SPY_DISRUPT_ROCKETRY", 20, 20, 159)
check("the same order on an RHAI rival is not refused as a teammate's", reason ~= "hotseat_teammate_spy", true)
check("and reaches the engine", requested, true)
ok, reason = spy("SPY_STEAL_TECH_BOOST", 10, 10, 160)
check("a Tech Boost steal in a fellow seat's city reaches the engine", requested, true)

cfg.Hotseat = nil
ok, reason = spy("SPY_DISRUPT_ROCKETRY", 10, 10, 161)
check("outside hotseat the rule is silent", reason ~= "hotseat_teammate_spy", true)

if failures > 0 then error(string.format("%d hotseat seat spy check(s) failed", failures)) end
print("hotseat seat spy: all checks passed")
