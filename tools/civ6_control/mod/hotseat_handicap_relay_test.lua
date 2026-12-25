-- The AI bonuses, read back (`hotseat_handicap`): what the gameplay script
-- CivvisHotseatHandicap.lua did for each seat reaches the harness through the
-- hand-over screen's context (CivvisControlAutoClose.lua,
-- `CivvisHotseatScreen.relayHandicap`), once each, in order, ahead of the
-- `hotseat_turn` it is announced with.
-- Run: lua5.1 tools/civ6_control/mod/hotseat_handicap_relay_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function read(name)
	local handle = assert(io.open(here .. "/" .. name, "r"))
	local text = handle:read("*a")
	handle:close()
	return text
end
local function has(text, part)
	assert(text:find(part, 1, true), "missing " .. part .. " in " .. text)
end

-- The gameplay side, on host-shaped APIs (as hotseat_handicap_test.lua).
local turn, ocean = 1, false
local start = { GetX = function() return 21 end, GetY = function() return 18 end }
local function player(isHuman)
	local p = { properties = {}, mods = {}, count = 2 }
	function p:IsHuman() return isHuman end
	function p:GetProperty(key) if self.properties[key] ~= nil then return self.properties[key] end end
	function p:SetProperty(key, value) self.properties[key] = value end
	function p:AttachModifierByID(id) self.mods[#self.mods + 1] = id end
	function p:GetStartingPlot() return start end
	function p:GetCities()
		return { GetCapitalCity = function() if turn > 1 then return start end end }
	end
	function p:GetUnits() return { GetCount = function() return self.count end } end
	return p
end
local broken = { IsHuman = function() error('the "seat" broke') end }
Players = { [0] = player(true), player(true), player(true), player(false), player(true), broken }
Game = { GetCurrentGameTurn = function() return turn end }
GameConfiguration = { IsHotseat = function() return true end, GetStartTurn = function() return 1 end,
	GetStartEra = function() return "START_ERA" end }
UnitManager = { InitUnitValidAdjacentHex = function(pid)
	if not ocean then Players[pid].count = Players[pid].count + 1 end
end }
GameInfo = {
	Modifiers = setmetatable({}, { __index = function(_, key)
		if not key:find("BOOSTS") then return true end
	end }),
	Eras = setmetatable({}, { __index = function() return { EraType = "ERA_ANCIENT" } end }),
}
local activate
local gameplayEvents = { PlayerTurnStarted = { Add = function(fn) activate = fn end } }
GameEvents = gameplayEvents
local function loadGameplay(levels, newGame)
	CivvisControlConfig = { HotseatAgentCheatLevels = levels, HotseatAgentCheatNewGame = newGame }
	activate = nil
	dofile(here .. "/CivvisHotseatHandicap.lua")
end

-- The UI side: the hand-over screen's block of AutoClose, as
-- hotseat_cover_queue_test.lua loads it, on the same ExposedMembers.
local closer = read("CivvisControlAutoClose.lua")
local screenBlock = assert(closer:match("(CivvisHotseatScreen = { .-\n)if NAME == \"PlayerChange\" then"),
	"AutoClose defines CivvisHotseatScreen before the PlayerChange arm")
local reports = {}
local function screen(shared)
	local env = {
		cfg = { Hotseat = true, HotseatHumanSeats = { 0 }, HotseatSeats = { 1, 2, 3, 4 } }, RUN = "hs",
		tonumber = tonumber, tostring = tostring, type = type, pcall = pcall,
		ipairs = ipairs, string = string,
		report = function(kind, fields) reports[#reports + 1] = { kind = kind, fields = fields or "" } end,
		Game = { GetLocalPlayer = function() return 0 end, GetCurrentGameTurn = function() return turn end },
		ExposedMembers = shared,
		Events = { LocalPlayerTurnBegin = { Add = function() end },
		           LocalPlayerTurnEnd = { Add = function() end } },
		LuaEvents = { CivvisHotseatStartTurn = { Add = function() end } },
		ContextPtr = { SetUpdate = function() end },
	}
	local chunk = assert(loadstring(screenBlock))
	setfenv(chunk, env)
	chunk()
	return env.CivvisHotseatScreen
end
local function said(from)
	local out = {}
	for i = from, #reports do out[#out + 1] = reports[i] end
	return out
end

-- Nothing to say: no table yet (an install without the bonuses), or nonsense.
ExposedMembers = {}
local ui = screen(ExposedMembers)
assert(ui.relayHandicap() == 0)
ExposedMembers.CivvisHandicapReports = "garbage"
assert(ui.relayHandicap() == 0)
ExposedMembers.CivvisHandicapReports = nil

-- A new game's first turn: two bonus seats, one at sea (its Warriors wait for
-- a capital), and a bonus row that turned out to be Civ VI's AI.
loadGameplay({ ["1"] = 4, ["2"] = 1, ["3"] = 4, ["5"] = 2 }, true)
activate(0)
activate(1)
ocean = true
activate(2)
ocean = false
activate(3)
activate(3)
ui.announce("begin")
local round = said(1)
assert(#round == 7, "the script's load, five bonus entries, then the turn: " .. #round)
assert(round[7].kind == "hotseat_turn", "the bonuses are said before the turn that carries them")
for i = 1, 6 do assert(round[i].kind == "hotseat_handicap", round[i].kind) end
has(round[1].fields, '"player":-1,"status":"loaded"')
has(round[2].fields, '"player":1,"status":"applied","level":4,"attachments":7')
has(round[3].fields, '"player":1,"status":"warriors","added":4,"pending":0')
has(round[4].fields, '"player":2,"status":"applied","level":1,"attachments":7')
has(round[5].fields, '"player":2,"status":"warriors","added":0,"pending":1')
has(round[6].fields, '"player":3,"status":"refused","level":4,"why":"the row is not a Hot Seat human')

-- Each entry once: the next announcement says only what is new.
local mark = #reports + 1
ui.announce("end")
assert(#said(mark) == 1 and reports[mark].kind == "hotseat_turn", "nothing said twice")
turn = 2
activate(1)
activate(2)
mark = #reports + 1
ui.announce("begin")
local later = said(mark)
assert(#later == 2, "turn 2: the late Warrior only (no 'carried' in the game that applied it)")
has(later[1].fields, '"player":2,"status":"warriors","added":1,"pending":0')

-- A second context (or the same one reloaded) shares the cursor: no repeats.
local other = screen(ExposedMembers)
assert(other.relayHandicap() == 0, "the cursor is shared through ExposedMembers")

-- A failure's text is passed on without the quotes that would break the line.
activate(5)
mark = #reports + 1
assert(ui.relayHandicap() == 1)
has(reports[mark].fields, '"player":5,"status":"failed","why":"')
assert(not reports[mark].fields:match('"why":".*".*"'), reports[mark].fields)

-- A save loaded later: a fresh Lua state (ExposedMembers and the cursor too).
-- The seat that has its bonuses says so once; a changed request is refused
-- and the saved level kept; a seat whose save has none is told why, once.
ExposedMembers = {}
ui = screen(ExposedMembers)
turn = 9
Players[2].properties.CivvisHandicapLevel = 1
loadGameplay({ ["1"] = 4, ["2"] = 3, ["4"] = 2 }, false)
for _ = 1, 3 do
	activate(1)
	activate(2)
	activate(4)
end
mark = #reports + 1
assert(ui.relayHandicap() == 4, "the load, then one entry per seat")
has(reports[mark].fields, '"player":-1,"status":"loaded"')
has(reports[mark + 1].fields, '"player":1,"status":"carried","level":4')
has(reports[mark + 2].fields, '"player":2,"status":"kept","saved":1,"requested":3')
has(reports[mark + 3].fields, '"player":4,"status":"refused","level":2,"why":"this save has no AI bonuses')
assert(#Players[4].mods == 0 and #Players[1].mods == 7, "a load attaches nothing")

-- No gameplay turn hook: said for the whole table (player -1).
ExposedMembers = {}
ui = screen(ExposedMembers)
GameEvents = nil
loadGameplay({ ["1"] = 4 }, true)
mark = #reports + 1
assert(ui.relayHandicap() == 1)
has(reports[mark].fields, '"player":-1,"status":"refused","why":"no gameplay turn hook"')
GameEvents = gameplayEvents
print("hotseat_handicap_relay_test: ok")
