-- Exercise the shipped levy-badge readback, not a second implementation.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
	return setmetatable({}, { __index = function() return stub() end,
		__call = function() return stub() end, __newindex = function() end })
end
setmetatable(_G, { __index = function() return stub() end })
Automation = { Log = function() end }
CivvisControlConfig = { Play = false }
Players = {}
dofile(here .. "/CivvisControlAgent.lua")

local function unit(owner, original, properties)
	return {
		GetOwner = function() return owner end,
		GetOriginalOwner = function() return original end,
		GetProperty = function(_, key) return (properties or {})[key] end,
	}
end
local holder, elapsed, limit = 0, 8, 15
Players[42] = { GetInfluence = function()
	return {
		GetSuzerain = function() return holder end,
		GetLevyTurnCounter = function() return elapsed end,
		GetLevyTurnLimit = function() return limit end,
	}
end }
local levy = CivvisK.unitLevy(unit(0, 42), 102)
assert(levy and levy.from == 42 and levy.turns_left == 7, "the city-state's own active counter is authoritative")
assert(CivvisK.unitLevy(unit(0, 0), 102) == nil, "an ordinary own unit is not borrowed")
assert(CivvisK.unitLevy(unit(0, 12), 102) == nil, "a foreign original owner is not by itself a lease")
holder = 1
assert(CivvisK.unitLevy(unit(0, 42), 102) == nil, "a changed suzerain invalidates a countdown from the city-state")
holder, elapsed = 0, -1
assert(CivvisK.unitLevy(unit(0, 42), 102) == nil, "inactive counter is not a lease")
levy = CivvisK.unitLevy(unit(0, 42, { LEVY_TURN = 95, LEVY_DURATION = 15 }), 102)
assert(levy and levy.from == 42 and levy.turns_left == 8, "read explicit native lease before the city-state fallback")
assert(CivvisK.unitLevy(unit(0, 42, { LEVY_TURN = 87, LEVY_DURATION = 15 }), 102).turns_left == 0,
	"the last observed turn is still on the borrowed roster")
assert(CivvisK.unitLevy(unit(0, 42, { LEVY_TURN = 86, LEVY_DURATION = 15 }), 102) == nil,
	"do not make an expired lease permanent")
elapsed, limit = 8, math.huge
assert(CivvisK.unitLevy(unit(0, 42), 102) == nil, "invalid countdown never enters the export")
print("PASS: native levy source and lifetime, explicit lease, counter, old and invalid units")
