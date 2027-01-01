-- Late in a game a Single Player rival that the built-in engine plays sends no request for
-- a unit that only stays where it is: the end of its turn uses up all moves at once.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local host = {}
setmetatable(host, {
	__index = function() return host end, __call = function() return host end,
	__newindex = function() end,
})
setmetatable(_G, { __index = function() return host end })
ExposedMembers = {}
local OP, rows = {}, {}
for i, name in ipairs({ "SKIP_TURN", "FORTIFY", "ALERT", "MOVE_TO" }) do -- this build has no SLEEP
	OP[name] = 1000 + i
	rows["UNITOPERATION_" .. name] = { Hash = 1000 + i }
end
GameInfo = { UnitOperations = rows }
local sent = {}
local shipped = {
	RequestOperation = function(...) sent[#sent + 1] = { select("#", ...), ... } end,
	CanStartOperation = function() return "asked" end,
}
local turn = 75
CivvisFrames = { GROUND_LOOKS_TO = 75 }
local function load(embedded)
	UnitManager, Events, sent = shipped, host, {}
	Game = { GetCurrentGameTurn = function() return turn end }
	GameConfiguration = { GetStartTurn = function() return 1 end }
	CivvisControlConfig = { HotseatSeat = 3, SoloSeat = true, SoloEmbedded = embedded }
	assert(loadfile(here .. "/CivvisSoloSeat.lua"))()
	for _, name in ipairs({ "SKIP_TURN", "ALERT", "FORTIFY" }) do UnitManager.RequestOperation("unit", OP[name]) end
	UnitManager.RequestOperation("unit", OP.MOVE_TO, { 5, 6 })
	return #sent
end
assert(load(true) == 2, "only what does something goes out")
assert(sent[1][1] == 2 and sent[1][2] == "unit" and sent[1][3] == OP.FORTIFY, "exactly its two arguments")
assert(sent[2][1] == 3 and sent[2][3] == OP.MOVE_TO and sent[2][4][2] == 6)
assert(UnitManager.CanStartOperation() == "asked", "all else is the game's own")
turn = 74
assert(load(true) == 4, "early turns are as they were")
turn = 200
assert(load(nil) == 4 and UnitManager == shipped, "the desktop app's rivals send what they did")

-- A walk that the turn before left unfinished: whatever is asked of the unit takes its
-- place. Only what nobody asked anything of is cancelled, behind the first orders.
do
	local CANCEL, calls, walks, gone = 2001, {}, {}, {}
	local function unit(id) return { GetID = function() return id end } end
	shipped.GetUnit = function(pid, id) assert(pid == 3) return not gone[id] and unit(id) or nil end
	shipped.GetQueuedDestination = function(it) return walks[it:GetID()] end
	shipped.CanStartCommand = function(_, what, _, test) return what == CANCEL and test == true end
	shipped.RequestCommand = function(it, what) calls[#calls + 1] = it:GetID() .. ":" .. what end
	rows = { UNITOPERATION_SKIP_TURN = rows.UNITOPERATION_SKIP_TURN, UNITOPERATION_MOVE_TO = rows.UNITOPERATION_MOVE_TO }
	GameInfo = { UnitOperations = rows, UnitCommands = { UNITCOMMAND_CANCEL = { Hash = CANCEL } } }
	turn = 80
	load(true)
	local solo = CivvisSolo
	local function begin() -- the agent's sweep of the opening, of combat units whose walk goes on
		calls, gone = {}, {}
		for id = 1, 5 do walks[id] = 400 + id; assert(solo.leavesPath(id, false, false), "no cancel now") end
	end
	begin()
	assert(solo.leftPath(1) and not solo.leftPath(9), "the board shows it as cancelled")
	assert(solo.leavesPath(1, false, true), "nor before the order that takes its place")
	assert(not solo.leavesPath(6, true, false) and not solo.leavesPath(6, true, true), "one under way is cancelled at once")
	UnitManager.RequestOperation(unit(1), OP.MOVE_TO, { 5, 6 })
	UnitManager.RequestOperation(unit(2), OP.SKIP_TURN) -- never sent, so it takes no place
	gone[3], walks[4] = true, nil -- it fell, or its walk ended by itself
	solo.dropPaths(3)
	assert(table.concat(calls, " ") == "2:2001 5:2001" or table.concat(calls, " ") == "5:2001 2:2001", table.concat(calls, " "))
	assert(not solo.leftPath(2), "the next board shows what is there")
	calls = {}
	solo.dropPaths(3)
	assert(#calls == 0, "once a turn")
	-- A unit can be sent to a clan before any order (Barbarian Clans).
	GameInfo.UnitCommands.UNITCOMMAND_TREAT_WITH_CLAN_DISPERSE = { Hash = 2002 }
	load(true)
	assert(not CivvisSolo.leavesPath(1, false, false), "with clans every walk is cancelled first")
end
io.write("solo_idle_units_test: ok\n")
