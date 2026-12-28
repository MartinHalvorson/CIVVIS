-- The defender hears only a surprise confirmed by both the game and its own board.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local host = {}
setmetatable(host, {
	__index = function() return host end, __call = function() return host end,
	__newindex = function() end,
})
setmetatable(_G, { __index = function() return host end })
ExposedMembers = {}
CivvisControlConfig = { Hotseat = true, HotseatSeat = 2, SoloSeat = true, RunTag = "test" }
local log, say = {}, print
print = function(line)
	if line:find("solo_declaration", 1, true) then log[#log + 1] = line end
end
CivvisSolo = { counted = function(turn) return turn end } -- an ordinary start (CivvisSoloSeat.lua)
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
local function board(pid, turn)
	CivvisK.surpriseWars(pid, turn, {
		{ player = 1, at_war = true }, { player = 3, at_war = false },
		{ player = 4, at_war = true }, { player = 5, at_war = true },
	})
end
local function contains(line, token)
	assert(line and line:find(token, 1, true), token)
end
board(2, 50)
local first = { seat = 2, turn = 50, surprises = { [1] = true, [3] = true, [5] = true, [6] = true } }
ExposedMembers.CivvisSoloOpen = first
board(1, 50)
board(2, 49)
board(2, 51)
CivvisControlConfig.SoloSeat = false
board(2, 50)
assert(#log == 0, "only the active computer seat's board")
CivvisControlConfig.SoloSeat = true
board(2, 50)
board(2, 50)
assert(#log == 2, "one notice per met attacker at war, even after a replan")
for i, from in ipairs({1,5}) do
	contains(log[i], '"from_player":' .. from)
	contains(log[i], '"to_player":2')
	contains(log[i], '"statement":"DECLARE_SURPRISE_WAR"')
	contains(log[i], '"turn":50')
end
ExposedMembers.CivvisSoloOpen = { seat = 2, turn = 51 }
board(2, 51)
assert(#log == 2, "no renewal")
say("ok Single Player surprise declarations belong to one seat and turn")
