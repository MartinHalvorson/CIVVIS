-- Hotseat: the board marks each rival another CIVVIS seat of this table plays
-- (`rivals[].fellow_seat`, from `HotseatSeats`), so the decider's space-race
-- threat readers pass a fellow seat over (`Game::shares_the_win`).
--
-- Hotseat rhai5-match-20261217T051110Z: HolyRoller trained Spies "against
-- Scotland's space race" and sent them to MoonshotMaven's Stirling and
-- Edinburgh, and from turn 169 journalled "Countering Scotland's launch with
-- war" 92 times; MoonshotMaven trained Spies "against Netherlands's space
-- race". Scotland was MoonshotMaven, Netherlands HolyRoller, and
-- MoonshotMaven's Science win at turn 212 was the series' first.
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_fellow_seat_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
setmetatable(_G, { __index = function(_, key)
	if key == "CivvisFellowSeat" then return rawget(_G, key) end
	return stub()
end })

-- Seat 2 is this context's; 1, 2 and 3 are CIVVIS seats, 0 the person, 4
-- and 5 Firaxis AIs.
CivvisControlConfig = { Hotseat = true, HotseatSeat = 2, HotseatSeats = { 1, 2, 3 },
	HotseatHumanSeats = { 0 } }
ExposedMembers = {}
local local_player = 2
Game = {
	GetLocalPlayer = function() return local_player end,
	GetCurrentGameTurn = function() return 1 end,
}

local realPrint = print
print = function() end
local source
do
	local file = assert(io.open(here .. "/CivvisControlAgent.lua", "r"))
	source = file:read("*a")
	file:close()
end
local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
print = realPrint
local fellow = rawget(_G, "CivvisFellowSeat")
assert(type(fellow) == "function", "CivvisControlAgent.lua did not export CivvisFellowSeat")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end

check("independent by default: no fellow seat mark", fellow(1), nil)
CivvisControlConfig.HotseatFellowSeats = true
check("another CIVVIS seat is a fellow seat when team mode is enabled", fellow(1), true)
check("so is the third", fellow(3), true)
check("a seat number as a string", fellow("3"), true)
check("our own seat is not", fellow(2), nil)
check("the person is not", fellow(0), nil)
check("a Firaxis AI is not", fellow(4), nil)
check("nor an unknown player", fellow(nil), nil)

-- In another seat's context the fellow seats change with it.
local_player = 1
check("seat 1's context: seat 2 is a fellow seat", fellow(2), true)
check("seat 1's context: its own seat is not", fellow(1), nil)
local_player = 2

CivvisControlConfig.HotseatFellowSeats = false
check("switched off: no mark", fellow(1), nil)
CivvisControlConfig.HotseatFellowSeats = true

CivvisControlConfig.Hotseat = false
check("outside hotseat: no mark", fellow(1), nil)
CivvisControlConfig.Hotseat = true
CivvisControlConfig.HotseatFellowSeats = nil

-- The mark travels on each rival row of the board, beside `person`.
local row = source:match("\n(\t+)person = %(function%(%)")
check("the rival row writes person", row ~= nil, true)
check("and fellow_seat beside it", source:find("\n" .. (row or "") .. "fellow_seat = CivvisFellowSeat%(otherId%),") ~= nil, true)

if failures > 0 then error(string.format("%d hotseat fellow seat check(s) failed", failures)) end
print("hotseat fellow seat: all checks passed")
