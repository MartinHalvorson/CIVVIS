-- "Considered" takes a notice out of the game's list at once, on the interface's
-- thread. Said while the game core walks that list, it ends Civ VI: two Single
-- Player games of 2026-12-24 (turns 103 and 124) died on the frame that changed the
-- government. So it is said only while the core is idle, and never straight after a
-- request, which the core may not have picked up yet.
--
-- Run: lua5.1 tools/civ6_control/mod/considered_when_idle_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()

local failures = 0
local function check(name, got, want)
	if got == want then print("ok   " .. name); return end
	failures = failures + 1
	print(string.format("FAIL %s: got %s, want %s", name, tostring(got), tostring(want)))
end

local host = { busy = false, turn = 103, seat = 3, said = {}, considered = false }
UI = { IsGameCoreBusy = function() return host.busy end }
Game = {
	GetCurrentGameTurn = function() return host.turn end,
	GetLocalPlayer = function() return host.seat end,
}
local function say(what)
	assert(not host.busy, what .. " was said while the core was at work")
	host.said[#host.said + 1] = what
end
local player = {
	GetCulture = function()
		return { SetGovernmentChangeConsidered = function() say("government") end }
	end,
	GetInfluence = function()
		return {
			IsGivingTokensConsidered = function() return host.considered end,
			SetGivingTokensConsidered = function() say("envoy"); host.considered = true end,
		}
	end,
}
CivvisK = {}
local from = assert(source:find("CivvisK.owed = {};", 1, true))
local upto = assert(source:find("\n%-%- ★ AN ORDER THAT THROWS", from))
assert(loadstring(source:sub(from, upto)))()

check("an idle core hears it at once", CivvisK.consider("government", player), true)
check("... once", #host.said, 1)

host.busy = true
check("a busy core is not disturbed", CivvisK.consider("government", player), true)
CivvisK.considerOwed()
check("... nor at the next frame while it still works", #host.said, 1)
host.busy = false
CivvisK.considerOwed()
check("... and hears it once it is idle", #host.said, 2)
CivvisK.considerOwed()
check("... only once", #host.said, 2)

CivvisK.consider("government", player, true)
check("straight after a request it waits, though the core looks idle", #host.said, 2)
CivvisK.considerOwed()
check("... for the next frame", #host.said, 3)

CivvisK.consider("government", player, true)
host.turn = 104
CivvisK.considerOwed()
check("a turn that is over is not answered late", #host.said, 3)
CivvisK.consider("government", player, true)
host.seat = 4
CivvisK.considerOwed()
check("nor another seat's turn", #host.said, 3)

CivvisK.consider("envoy", player)
check("envoys go the same way", host.said[4], "envoy")
CivvisK.consider("envoy", player)
check("... and are not said twice", #host.said, 4)

-- Nothing else in the agent may make the two calls directly.
local _, government = source:gsub(":SetGovernmentChangeConsidered%(true%);", "")
local calls = 0
for line in source:gmatch("[^\n]+") do
	if not line:match("^%s*%-%-") and line:find(":SetGivingTokensConsidered(", 1, true) then
		calls = calls + 1
	end
end
check("one place marks a change of government considered", government, 1)
check("one place marks Envoys considered", calls, 1)
for _, clock in ipairs({ "CivvisQueue%.onPeekPulse = function%(%)", "local function tick%(%)" }) do
	local body = assert(source:match(clock .. "(.-)\nend"))
	check("the clock pays what is owed: " .. clock:gsub("%%", ""),
		body:find("CivvisK.considerOwed()", 1, true) ~= nil, true)
end

if failures > 0 then os.exit(1) end
print("considered_when_idle_test: all passed")
