-- Offline regression for the Spies of a Single Player rival that Civ VI's own "Manage
-- Spy" may still be steering (`CivvisSpyWatch`; CivvisSolo.lua, guardSpies).
--
-- Run: lua5.1 tools/civ6_control/mod/solo_spy_watch_test.lua
--
-- Playtest 12, t153 to t155: Civ VI played one turn of Hungary, and two turns later
-- sent off a Spy our engine had given a mission. The game core stopped.

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
GameInfo = setmetatable({}, { __index = function(_, key)
	if key == "UnitOperations" or key == "UnitCommands" then
		return setmetatable({}, { __index = function(_, name) return { Hash = name } end })
	end
	return stub()
end })
local exported = { CivvisSpyWatch = true, CivvisApplyOrder = true, CivvisResolveActions = true }
setmetatable(_G, { __index = function(_, key)
	if exported[key] then return rawget(_G, key); end
	return stub()
end })
CivvisControlConfig = { DealSessions = false }
ExposedMembers = {}

assert(loadfile(here .. "/CivvisControlAgent.lua"))()
local watch = assert(rawget(_G, "CivvisSpyWatch"))
local apply = assert(rawget(_G, "CivvisApplyOrder"))
assert(rawget(_G, "CivvisResolveActions"))()

local function spy(id, x, y)
	local u = { id = id, x = x, y = y, op = -1 }
	function u:GetID() return self.id end
	function u:GetX() return self.x end
	function u:GetY() return self.y end
	function u:GetSpyOperation() return self.op end
	return u
end
local away, returns = 0, 90
local player = { GetDiplomacy = function() return {
	GetNumSpiesOffMap = function() return away end,
	GetNthOffMapSpy = function(_, owner, i)
		assert(owner == 2 and i >= 0 and i < away)
		return { ReturnTurn = returns }
	end,
} end }
-- One look at the board, as the export takes it.
local function look(turn, ...)
	watch.held = 0
	for _, u in ipairs({ ... }) do
		local own = u.GetSpyOperation and u.op ~= -1 and "UNITOPERATION_SPY_GAIN_SOURCES" or nil
		local watched = watch.holds(u, 2, turn)
		local operation, ends = watch.board(u, 2, turn, own, own and 99)
		-- The planner orders no Spy on a journey. A real mission is told as it is.
		if own then
			assert(operation == own and ends == 99)
		elseif watched then
			assert(operation == "UNITOPERATION_SPY_TRAVEL_NEW_CITY" and ends == turn + 1)
		else
			assert(operation == nil and ends == nil)
		end
	end
	watch.finish(player, 2)
	return watch.held
end

-- Without the Single Player mod, and for a seat nobody watches, nothing changes.
local a = spy(7, 10, 11)
assert(not watch.holds(a, 2, 5) and look(5, a) == 0)
ExposedMembers.CivvisSoloSpies = { [3] = { on = true } }
assert(not watch.holds(a, 2, 5) and look(5, a) == 0)

-- Idle on one tile at three openings: ours at the third, however often we look.
local seats = { [2] = { on = true } }
ExposedMembers.CivvisSoloSpies = seats
assert(look(20, a) == 1 and look(20, a) == 1 and look(21, a) == 1 and look(21, a) == 1)
assert(look(22, a) == 0 and seats[2] == false and not watch.holds(a, 2, 22))

-- A mission or a move by Civ VI starts the count again.
seats[2] = { on = true }
assert(look(30, a) == 1); a.op = 12
assert(look(31, a) == 1 and look(38, a) == 1); a.op = -1
assert(look(39, a) == 1 and look(40, a) == 1); a.x = 14
assert(look(41, a) == 1 and look(42, a) == 1 and look(43, a) == 0 and seats[2] == false)

-- One on a journey is not on the board. It comes back as a new unit, which waits too.
seats[2] = { on = true }; away = 1
assert(look(50, a) == 1 and look(51, a) == 1 and look(52, a) == 0 and seats[2].on)
away = 0
local b = spy(9, 30, 31)
assert(look(53, a, b) == 1 and not watch.holds(a, 2, 53) and watch.holds(b, 2, 53))
-- Ours again, `a` may work while `b` waits.
a.op = 12
assert(look(54, a, b) == 1 and not watch.holds(a, 2, 54))
assert(look(55, a, b) == 0 and seats[2] == false)

-- The game's list also names Spies with no return turn. They are not on their way.
seats[2] = { on = true }; away, returns = 2, -1
assert(look(56) == 0 and seats[2] == false)
away, returns = 0, 90

-- A unit Civ VI is taking off the map holds nobody up, and gets no order.
seats[2] = { on = true }
local gone = spy(11, -9999, -9999)
assert(watch.holds(gone, 2, 60) and look(60, gone) == 0 and seats[2] == false)
-- A Spy whose state cannot be read is left alone.
seats[2] = { on = true }
local dumb = spy(12, 1, 1); dumb.GetSpyOperation = nil
assert(look(61, dumb) == 1 and look(65, dumb) == 1 and seats[2].on)
-- An empire without Spies is free at once.
assert(look(66) == 0 and seats[2] == false)

-- The order itself: refused by name while the Spy is watched, sent once it is ours.
local asked = {}
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y" }
local target = spy(21, 5, 5)
target.GetMovesRemaining = function() return 2 end
Players = setmetatable({}, { __index = function() return setmetatable({
	GetUnits = function() return { FindID = function() return target end, Members = function() return ipairs({ target }) end } end,
}, { __index = function() return stub() end }) end })
UnitManager = setmetatable({
	GetUnit = function() return target end,
	CanStartOperation = function() return true end,
	RequestOperation = function(_, hash) asked[#asked + 1] = hash end,
}, { __index = function() return stub() end })
local function order(turn)
	return apply(Players[2], 2, { kind = "unit", subject = 21, verb = "SPY_GAIN_SOURCES", x = 5, y = 5 }, turn)
end
seats[2] = { on = true }
for turn = 70, 71 do
	local ok, why = order(turn)
	assert(ok == false and why == "spy_with_civ_vi" and #asked == 0, tostring(why))
end
local ok, why = order(72)
assert(ok and #asked == 1, tostring(why))
print("solo_spy_watch_test: ok")
