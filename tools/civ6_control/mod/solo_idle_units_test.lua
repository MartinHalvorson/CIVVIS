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
io.write("solo_idle_units_test: ok\n")
