-- The see-through wait (`HotseatSeeThrough`, `tools/civ6_hotseat.py --see-through`):
-- CivvisHotseatCover.lua drawn see-through, the person's own fog (through
-- CivvisHotseatObserver.lua), their camera held and moved only by them, and
-- nothing of a CIVVIS seat's drawn or clickable. Without the key the cover is
-- exactly what it was (hotseat_cover_test.lua and the others run it that way;
-- section 1 here pins the seams this file adds).
-- Run: lua5.1 tools/civ6_control/mod/hotseat_see_through_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function read(name)
	local handle = assert(io.open(here .. "/" .. name, "r"))
	local text = handle:read("*a")
	handle:close()
	return text
end
local source = read("CivvisHotseatCover.lua")
local layout = read("CivvisHotseatCover.xml")

local MOUSE = { LButtonDown = 1, LButtonUp = 2, MouseMove = 3, MouseWheel = 4, RButtonUp = 5 }
local KEY = { KeyDown = 10, KeyUp = 11 }
local KEYS = { VK_LEFT = 37, VK_UP = 38, VK_RIGHT = 39, VK_DOWN = 40, VK_ESCAPE = 27, D = 68 }
local GROUPS = { "/InGame/HUD", "/InGame/TopLevelHUD", "/InGame/Screens", "/InGame/DiplomacyRibbon",
	"/InGame/PartialScreenHooks", "/InGame/BannerAndFlags", "/InGame/SelectedUnit",
	"/InGame/WorldViewPlotMessages",
	-- Every other layer of the map built for the seat that is playing.
	"/InGame/WorldViewIconsManager", "/InGame/DistrictPlotIconManager", "/InGame/PlotInfo",
	"/InGame/TourismBannerManager", "/InGame/MapPinManager", "/InGame/SelectedMapPinContainer",
	"/InGame/SelectedUnitContainer",
	"/InGame/HotSeatBackground/HotseatBackground" }
-- The groups a screen's own bulk show brings back (InGame.lua:161): also drawn
-- below the window while the cover is see-through.
local STAGED = { "/InGame/HUD", "/InGame/TopLevelHUD", "/InGame/Screens" }
-- Screens that are no popup: the cover is opaque while one is up.
local SCREENS = { "/InGame/DiplomacyActionView", "/InGame/DiplomacyDealView", "/InGame/LeaderScene",
	"/InGame/ChooseArtifact", "/InGame/EspionageEscape" }

-- A game: whose turn, who the engine draws the fog for, where the camera is.
local function load(config, prepare)
	local world = { pid = 0, turn = 1, active = { [0] = true }, paused = {}, observer = 0,
		camX = 300, camY = 200, zoom = 0.5, mouseX = 0.5, mouseY = 0.5, edgePan = true,
		hidden = {}, offset = {}, screens = {}, menuQueued = false, noObserver = false, held = nil,
		-- The person's own option, as saved and as the running game has it.
		savedCycle = 1, cycle = true }
	local did = { queued = 0, dequeued = 0, logs = {}, menus = 0, hides = {}, sets = {}, gets = 0,
		looks = {}, plots = {}, pans = {}, zooms = {}, drags = {}, glassEvents = {}, text = nil,
		shown = {}, focus = 0, cycles = {}, snaps = {}, offsets = {}, holds = {}, kept = 0, keptAt = "" }
	local handlers = {}
	local function event(name)
		return setmetatable({ Add = function(f) handlers[name] = f end },
			{ __call = function(_, ...)
				if name == "PlayerChange_OpenInGameOptionsMenu" then did.menus = did.menus + 1 end
				if name == "CivvisCoverGlass" then did.glassEvents[#did.glassEvents + 1] = tostring((...)) end
			end })
	end
	local function control(name)
		return {
			SetHide = function(self, hide) did.shown[name] = not hide end,
			SetText = function(self, text) if name == "GlassText" then did.text = text end end,
			SetTexture = function() end, CalculateSize = function() end, RegisterCallback = function() end,
			SetSizeX = function() end, SetOffsetX = function() end,
		}
	end
	local controls = {}
	for _, name in ipairs({ "Shade", "Backdrop", "Lines", "Hint", "Glass", "GlassText", "Detail", "MenuButton",
			"Wait", "WaitFill", "WaitText", "Note" }) do
		controls[name] = control(name)
	end
	-- The groups the cover hides: every one showing, as in a running game.
	local groups = {}
	for _, path in ipairs(GROUPS) do
		groups[path] = {
			IsHidden = function() return world.hidden[path] == true end,
			SetHide = function(self, hide)
				world.hidden[path] = hide
				did.hides[#did.hides + 1] = path .. "=" .. tostring(hide)
			end,
			SetOffsetVal = function(self, x, y)
				world.offset[path] = y
				did.offsets[#did.offsets + 1] = path .. "=" .. x .. "," .. y
			end,
		}
	end
	local screens = {}
	for _, path in ipairs(SCREENS) do
		screens[path] = { IsHidden = function() return world.screens[path] ~= true end }
	end
	local gameMenu, endGameMenu = {}, {}
	local env = {
		CivvisControlConfig = config, include = function() end,
		tonumber = tonumber, tostring = tostring, type = type, pcall = pcall, ipairs = ipairs,
		pairs = pairs, next = next, string = string, table = table, math = math, setmetatable = setmetatable,
		Automation = { Log = function(line) did.logs[#did.logs + 1] = line end },
		PopupPriority = { Utmost = 100, HotSeatBackground = 101, PausePanel = 102 },
		UIManager = {
			QueuePopup = function() did.queued = did.queued + 1 end,
			DequeuePopup = function() did.dequeued = did.dequeued + 1 end,
			IsInPopupQueue = function(self, ctx) return ctx == gameMenu and world.menuQueued end,
			GetNormalizedMousePos = function() return world.mouseX, world.mouseY end,
		},
		Options = {
			GetAudioOption = function() return 50 end, SetAudioOption = function() end,
			GetUserOption = function(group, name)
				assert(group == "Gameplay" and name == "AutoUnitCycle")
				return world.savedCycle
			end,
		},
		UserConfiguration = {
			IsEdgePanEnabled = function() return world.edgePan end,
			IsAutoUnitCycle = function() return world.cycle end,
			SetValue = function(name, value)
				assert(name == "AutoUnitCycle")
				world.cycle = value == 1 or value == true
				did.cycles[#did.cycles + 1] = tostring(value)
			end,
		},
		Controls = controls,
		Mouse = { eLClick = 1 }, MouseEvents = MOUSE, KeyEvents = KEY, Keys = KEYS,
		InterfaceModeTypes = { SELECTION = 1 },
		ExposedMembers = { CivvisSeatBeat = {} },
		Game = { GetLocalPlayer = function() return world.pid end,
		         GetCurrentGameTurn = function() return world.turn end },
		Players = setmetatable({}, { __index = function(_, pid)
			return { IsTurnActive = function() return world.active[pid] == true end,
			         GetCities = function() return { GetCapitalCity = function() end } end }
		end }),
		PlayerConfigurations = setmetatable({}, { __index = function(_, pid)
			return { GetWantsPause = function() return world.paused[pid] == true end,
			         GetHotseatPassword = function() return "" end,
			         GetPlayerName = function() return "Player " .. (pid + 1) end }
		end }),
		UI = {
			GetMapLookAtWorldTarget = function() return world.camX, world.camY end,
			GetPlotCoordFromWorld = function(wx, wy) return math.floor(wx / 64 + 0.5), math.floor(wy / 64 + 0.5) end,
			GridToWorld = function(px, py) return px * 64, py * 64, 0 end,
			GetMapZoom = function() return world.zoom end,
			SetMapZoom = function(zoom, x, y)
				did.zooms[#did.zooms + 1] = { zoom, x, y }
				world.zoom = zoom
			end,
			LookAtPlot = function(px, py, zoom, time, atOnce)
				if atOnce == true then
					-- The form that puts the camera there at once (NaturalWonderPopup.lua:178).
					assert(time == 0.0 and type(zoom) == "number")
					did.snaps[#did.snaps + 1] = px .. "," .. py .. "@" .. string.format("%.2f", zoom)
					world.camX, world.camY, world.zoom = px * 64, py * 64, zoom
				else
					did.plots[#did.plots + 1] = px .. "," .. py
				end
			end,
			LookAtPosition = function(wx, wy)
				did.looks[#did.looks + 1] = wx .. "," .. wy
				world.camX, world.camY = wx, wy
			end,
			FocusMap = function(wx, wy)
				did.focus = did.focus + 1
				world.camX, world.camY = wx, wy
			end,
			PanMap = function(x, y) did.pans[#did.pans + 1] = x .. "," .. y end,
			GetWorldFromNormalizedScreenPos_NoWrap = function(x, y) return x * 1000, y * 1000 end,
			DragMap = function(...) did.drags[#did.drags + 1] = { ... } end,
			GetHeadSelectedUnit = function() end, GetHeadSelectedCity = function() end,
			GetInterfaceMode = function() return 1 end, SetInterfaceMode = function() end,
			GetElapsedTime = function() return nil end,
		},
		Events = {}, LuaEvents = {},
	}
	if not world.noObserver then
		-- CivvisHotseatObserver.lua's side of the table.
		env.ExposedMembers.CivvisObserver = {
			set = function(pid)
				did.sets[#did.sets + 1] = pid
				world.observer = pid
				return true, ""
			end,
			get = function()
				did.gets = did.gets + 1
				return world.observer, world.pid
			end,
			-- The gameplay side keeps a seat by itself (CivvisHotseatObserver.lua).
			hold = function(pid)
				did.holds[#did.holds + 1] = tostring(pid)
				world.held = pid
				if pid ~= nil then world.observer = pid end
				return true
			end,
			kept = function() return did.kept, did.keptAt, 14 end,
		}
	end
	for _, name in ipairs({ "LocalPlayerTurnEnd", "LocalPlayerTurnBegin", "LoadScreenClose", "TeamVictory",
			"UserRequestClose", "PlayerDefeat", "LocalPlayerChanged", "Camera_Updated", "EndWonderReveal",
			"PlayerTurnActivated", "PlayerTurnDeactivated", "RemotePlayerTurnBegin", "RemotePlayerTurnEnd",
			"TurnBegin", "TurnEnd", "GameCoreEventPublishComplete" }) do
		env.Events[name] = event(name)
	end
	for _, name in ipairs({ "PlayerChange_Close", "EndGameMenu_Shown", "EndGameMenu_OneMoreTurn",
			"EndGameMenu_Closed", "PlayerChange_OpenInGameOptionsMenu", "CivvisHotseatStartTurn",
			"CivvisCoverGlass", "CivvisFastAnimations", "CivvisCoverGlassHold",
			"DiploScene_SceneOpened" }) do
		env.LuaEvents[name] = event(name)
	end
	env.ContextPtr = {
		LookUpControl = function(self, path)
			if path == "/InGame/TopOptionsMenu" then return gameMenu end
			if path == "/InGame/EndGameMenu" then return endGameMenu end
			return screens[path] or groups[path]
		end,
		SetShutdown = function(self, f) handlers.shutdown = f end,
		SetHide = function() end,
		SetInputHandler = function(self, f, struct) handlers.input, did.struct = f, struct end,
		SetUpdate = function(self, f) handlers.update = f end,
	}
	if prepare then prepare(env) end
	local chunk = assert(loadstring(source))
	setfenv(chunk, env)
	chunk()
	return env.CivvisHotseatCover, world, did, handlers, env
end
local function last(did, kind)
	for i = #did.logs, 1, -1 do
		if did.logs[i]:find('"kind":"' .. kind .. '"', 1, true) then return did.logs[i] end
	end
	return ""
end
local function count(did, kind)
	local n = 0
	for _, line in ipairs(did.logs) do
		if line:find('"kind":"' .. kind .. '"', 1, true) then n = n + 1 end
	end
	return n
end
local function message(kind, extra)
	local input = { GetMessageType = function() return kind end }
	for k, v in pairs(extra or {}) do input[k] = function() return v end end
	return input
end
local function config(extra)
	local out = { Hotseat = true, RunTag = "hs", HotseatSeats = { 1, 2 }, HotseatHumanSeats = { 0 },
	              HotseatCover = true, HotseatAutoStart = true, HotseatCoverTimer = true,
	              HotseatNames = { ["1"] = "CIVVIS jack 1", ["2"] = "CIVVIS jack 2" } }
	for k, v in pairs(extra or {}) do out[k] = v end
	return out
end
-- The game loads on the person's turn 1; their hand-over is pressed.
local function start(handlers, world)
	world.pid, world.turn, world.active, world.paused = 0, 1, { [0] = true }, { [0] = true }
	handlers.LoadScreenClose()
	world.paused[0] = false
	handlers.PlayerChange_Close(0)
end
-- The engine makes a seat the observer at a seat change. A seat the gameplay
-- side holds (CivvisHotseatObserver.lua) is put back by it at that moment,
-- before the UI hears anything.
local function engineObserver(world, pid)
	world.observer = pid
	if world.held ~= nil and world.held ~= pid then
		world.observer = world.held
		world.keeps = (world.keeps or 0) + 1
	end
end
-- The person ends their turn: the engine makes the next seat the observer
-- before the event is raised.
local function personEnds(handlers, world)
	engineObserver(world, 1)
	handlers.LocalPlayerTurnEnd()
	world.active[0] = false
end
-- A CIVVIS seat's turn begins: the seat changes (the engine makes it the
-- observer), its hand-over is pressed, its turn begins.
local function seatBegins(handlers, world, pid)
	world.pid, world.active = pid, { [pid] = true }
	engineObserver(world, pid)
	if handlers.LocalPlayerChanged then handlers.LocalPlayerChanged() end
	handlers.LocalPlayerTurnBegin()
end

-- 0. The layout: the bar is a control of the cover's own, hidden until asked for.
do
	assert(layout:find('<Container ID="Glass" Size="parent,parent" Hidden="1">', 1, true))
	assert(layout:find('<Box ID="GlassBar" Anchor="L,T" Size="parent,%d+" Color="%d+,%d+,%d+,255" ConsumeMouse="1"/>'),
		"an opaque bar over the top bar, which takes the clicks on it")
	local glass = layout:match('<Container ID="Glass".-</Container>')
	local _, boxes = glass:gsub("<Box ", "")
	assert(boxes == 1, "no control over the map: the handler gets the mouse")
	assert(layout:find('<Box ID="Shade"', 1, true) < layout:find('<Container ID="Glass"', 1, true))
end

-- 1. Without the key the cover is what it was. -------------------------------
do
	local cover, world, did, handlers = load(config())
	assert(did.struct ~= true, "the shipped handler form")
	assert(handlers.LocalPlayerChanged == nil and handlers.Camera_Updated == nil
		and handlers.CivvisCoverGlassHold == nil and handlers.GameCoreEventPublishComplete == nil
		and handlers.PlayerTurnActivated == nil and handlers.TurnBegin == nil, "no new listener")
	assert(not last(did, "hotseat_cover_armed"):find("see_through", 1, true), "the armed record as it was")
	start(handlers, world)
	personEnds(handlers, world)
	seatBegins(handlers, world, 1)
	for _ = 1, 20 do handlers.update(0.05) end
	assert(cover.up and cover.glass == nil)
	assert(did.gets == 0 and #did.sets == 0 and #did.holds == 0, "the observer is never asked for, set or held")
	assert(#did.hides == 0 and #did.offsets == 0 and #did.looks == 0 and #did.pans == 0 and #did.snaps == 0
		and did.focus == 0 and #did.cycles == 0, "nothing hidden or moved, no camera call, the game's options untouched")
	assert(did.shown.Shade == nil and did.shown.Glass == nil, "the shade and the bar are never touched")
	assert(count(did, "hotseat_see_through") == 0)
	assert(handlers.input(KEY.KeyDown, KEYS.VK_RIGHT) == true and #did.pans == 0, "a key is consumed, no more")
	-- Their turn: the saved view by its plot, as before.
	world.pid, world.turn, world.active, world.paused = 0, 2, { [0] = true }, { [0] = true }
	handlers.LocalPlayerTurnBegin()
	world.paused[0] = false
	handlers.PlayerChange_Close(0)
	assert(#did.plots == 1 and #did.looks == 0, "LookAtPlot, not LookAtPosition")
end
-- The key without a cover to see through is no key.
for _, extra in ipairs({ { HotseatCover = false }, { HotseatHumanSeats = {} }, { Hotseat = false } }) do
	extra.HotseatSeeThrough = true
	local cover, world, did, handlers = load(config(extra))
	assert(cover.seeThrough() == false)
	assert(cover.glassUp(0) == false and cover.glass == nil)
end

-- 2. With it: the wait is on their own map. ----------------------------------
do
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true }))
	assert(did.struct == true, "the struct handler: the wheel and the pointer are only there")
	assert(last(did, "hotseat_cover_armed"):find('"see_through":true', 1, true))
	-- The load and their own first hand-over: opaque, as ever.
	start(handlers, world)
	assert(cover.glass == nil and did.shown.Shade == nil and not cover.up)
	-- Their own turn: the gameplay side is already told whose fog to keep,
	-- so the seat change at their end of turn never shows.
	assert(world.held == 0 and cover.holding == 0 and table.concat(did.holds, " ") == "0",
		"held from the start of their own turn")

	-- They end their turn.
	personEnds(handlers, world)
	local g = cover.glass
	assert(cover.up and g ~= nil and g.seat == 0, "see-through from their end of turn")
	assert(did.shown.Shade == false and did.shown.Backdrop == false, "nothing drawn over the map")
	assert(did.shown.Lines == false and did.shown.Hint == false and did.shown.Glass == true,
		"the bar instead of the middle lines")
	assert(#did.hides == #GROUPS, "every group that was showing is hidden: " .. #did.hides)
	-- ...the resource icons, plot buttons and pins the map builds for the seat
	-- that is playing among them, each by its own name.
	for _, path in ipairs({ "/InGame/WorldViewIconsManager", "/InGame/PlotInfo", "/InGame/MapPinManager" }) do
		assert(world.hidden[path] == true, path)
	end
	-- The groups a closing screen shows again are also below the window.
	assert(#did.offsets == #STAGED, "moved once: " .. #did.offsets)
	for _, path in ipairs(STAGED) do assert(world.offset[path] == 30000, path) end
	-- The fog never left them: the gameplay side put them back as the engine
	-- changed seats, before this side heard of their end of turn.
	assert(world.observer == 0 and world.held == 0 and world.keeps == 1
		and table.concat(did.holds, " ") == "0", "held by the gameplay side: " .. table.concat(did.holds, " "))
	assert(#did.sets == 0, "nothing left for this side to set")
	assert(last(did, "hotseat_see_through"):find('"on":true', 1, true)
		and last(did, "hotseat_see_through"):find('"hold":true', 1, true))
	-- Their camera: held on the plot under their view (64 world units a plot
	-- here: 300,200 is plot 5,3), put there at once as their turn ends.
	assert(g.px == 5 and g.py == 3 and g.exact == false and did.snaps[#did.snaps] == "5,3@0.50")
	assert(world.camX == 320 and world.camY == 192 and g.wx == 320 and g.wy == 192)
	-- Nothing is auto-selected while they wait (the camera follows a selection):
	-- the game's own switch is off, and was theirs to begin with.
	assert(world.cycle == false and table.concat(did.cycles, " ") == "0")

	-- The seat changes: the engine makes it the observer and moves the camera
	-- to its own place; the cover makes the person the observer and puts the
	-- camera back in the same event.
	world.pid, world.active, world.observer = 1, { [1] = true }, 1
	world.camX, world.camY = 1800, 900
	handlers.LocalPlayerChanged(1, 0)
	assert(world.observer == 0 and #did.sets == 1, "set again at the seat change, once")
	assert(world.camX == 320 and world.camY == 192, "and the camera is on their plot again at once")
	world.camX, world.camY = 1800, 900
	handlers.LocalPlayerTurnBegin()
	assert(world.camX == 320 and world.camY == 192 and #did.sets == 1, "at its turn begin too")
	handlers.update(0.016)
	assert(did.text:find("CIVVIS is taking its turn: CIVVIS jack 1, turn 1", 1, true)
		and did.text:find("Esc opens the game menu", 1, true), did.text)
	-- Every frame, whatever the game did to it; and from the hand-over's own
	-- frame and on a camera update, without waiting for the frame.
	local snaps = #did.snaps
	for _ = 1, 30 do
		world.camX = 1800
		handlers.update(0.016)
		assert(world.camX == 320)
	end
	assert(#did.snaps == snaps + 30 and did.focus == 0 and #did.looks == 0, "by the snap, not by easing there")
	world.camX = 1800
	handlers.CivvisCoverGlassHold()
	assert(world.camX == 320)
	world.camX = 1800
	handlers.Camera_Updated()
	assert(world.camX == 320)
	-- (The hold moves the camera itself: an update raised by it is not answered.)
	g.holding = true
	snaps = #did.snaps
	handlers.Camera_Updated()
	assert(#did.snaps == snaps)
	g.holding = false
	-- A screen CIVVIS raises shows the HUD again (InGame.lua:161): hidden again
	-- on the next frame, and below the window for the frame in between.
	world.hidden["/InGame/HUD"] = false
	assert(world.offset["/InGame/HUD"] == 30000, "shown or not, it is not on the window")
	handlers.update(0.016)
	assert(world.hidden["/InGame/HUD"] == true and #did.offsets == #STAGED, "moved once, not every frame")
	-- The fog is looked at on every frame, and at every moment of a turn the
	-- UI hears: an observer that slipped is put back on the very next one.
	local gets = did.gets
	for _ = 1, 100 do handlers.update(0.01) end
	assert(did.gets - gets >= 100, "every frame: " .. (did.gets - gets))
	local sets = #did.sets
	world.observer = 1
	handlers.update(0.01)
	assert(world.observer == 0 and #did.sets == sets + 1 and g.slips.frame == 1, "put back on the next frame")
	for _, name in ipairs({ "PlayerTurnActivated", "PlayerTurnDeactivated", "RemotePlayerTurnBegin",
			"RemotePlayerTurnEnd", "TurnBegin", "TurnEnd", "GameCoreEventPublishComplete" }) do
		world.observer = 1
		world.camX = 1800
		handlers[name](1)
		assert(world.observer == 0 and world.camX == 320, name .. ": without waiting for the frame")
	end
	assert(g.slips.heard == 7 and g.slips.frame == 1 and #did.sets == sets + 8)
	-- (Nothing slipped: nothing set, nothing counted.)
	handlers.GameCoreEventPublishComplete()
	handlers.update(0.01)
	assert(#did.sets == sets + 8 and g.slips.heard == 7 and g.slips.frame == 1)

	-- Their hands. An arrow key moves the focus from the point it is held at,
	-- a screen's width in 1.2 s (the test's screen is 1000 wide), and the
	-- camera follows it (FocusMap), whatever the game does to the camera.
	assert(handlers.input(message(KEY.KeyDown, { GetKey = KEYS.VK_RIGHT })) == true)
	snaps = #did.snaps
	for _ = 1, 12 do
		world.camX = 1800
		handlers.update(0.1)
	end
	assert(math.abs(world.camX - 1320) < 0.01 and world.camY == 192, "one screen to the right: " .. world.camX)
	assert(#did.snaps == snaps and g.exact == true, "their own pan is not snapped to plots")
	-- A camera update while they pan is theirs: not answered.
	handlers.Camera_Updated()
	assert(#did.snaps == snaps)
	handlers.input(message(KEY.KeyDown, { GetKey = KEYS.VK_UP }))
	handlers.update(0.12)
	assert(math.abs(world.camX - 1420) < 0.01 and math.abs(world.camY - 292) < 0.01, "held keys add up")
	handlers.input(message(KEY.KeyUp, { GetKey = KEYS.VK_UP }))
	handlers.input(message(KEY.KeyUp, { GetKey = KEYS.VK_RIGHT }))
	handlers.update(0.1)
	assert(math.abs(world.camX - 1420) < 0.01 and math.abs(g.wx - 1420) < 0.01 and #did.snaps == snaps,
		"released: it stays exactly where they put it")
	assert(#did.pans == 0, "the cover's own focus, not UI.PanMap")
	-- The game does not let the camera past the edge of the map it shows: a
	-- camera left well behind the focus asked for is where the focus is.
	handlers.input(message(KEY.KeyDown, { GetKey = KEYS.VK_RIGHT }))
	handlers.update(0.12)
	world.camX = 1100
	handlers.update(0.12)
	assert(math.abs(world.camX - 1200) < 0.01, "not 1620: on from where the game stopped it")
	-- (A camera the game moved somewhere else, ahead or off to the side, is not that.)
	world.camX, world.camY = 5000, 2000
	handlers.update(0.12)
	assert(math.abs(world.camX - 1300) < 0.01 and math.abs(world.camY - 292) < 0.01)
	handlers.update(0.144)
	handlers.input(message(KEY.KeyUp, { GetKey = KEYS.VK_RIGHT }))
	handlers.update(0.1)
	assert(math.abs(world.camX - 1420) < 0.01)
	-- Any other key is consumed and moves nothing.
	assert(handlers.input(message(KEY.KeyDown, { GetKey = KEYS.D })) == true)
	handlers.update(0.1)
	assert(math.abs(world.camX - 1420) < 0.01)
	-- The next turn event settles it on the plot under it (1420,292 is plot 22,5).
	world.observer = 2
	world.camX, world.camY = 64, 64
	handlers.LocalPlayerTurnEnd()
	assert(world.observer == 0 and g.exact == false and g.px == 22 and g.py == 5
		and world.camX == 1408 and world.camY == 320, "settled: " .. world.camX .. "," .. world.camY)
	world.pid, world.active = 2, { [2] = true }
	handlers.LocalPlayerChanged(2, 1)
	handlers.LocalPlayerTurnBegin()
	-- The wheel zooms (WorldInput.lua:1454-1465), and the held camera keeps the zoom they chose.
	handlers.input(message(MOUSE.MouseWheel, { GetWheel = 120 }))
	local z = did.zooms[#did.zooms]
	assert(math.abs(z[1] - (0.5 - 120 / 12000 * 6)) < 1e-9 and z[2] == 0 and z[3] == 0)
	handlers.update(0.016)
	assert(did.snaps[#did.snaps] == "22,5@0.44" and math.abs(g.zoom - 0.44) < 1e-9)
	for _ = 1, 30 do handlers.input(message(MOUSE.MouseWheel, { GetWheel = -120 })) end
	assert(g.zoom == 1, "never past the game's own range")
	for _ = 1, 9 do handlers.input(message(MOUSE.MouseWheel, { GetWheel = 120 })) end
	-- A click that drags nothing moves nothing: the camera stays held on its plot.
	handlers.update(0.016)
	snaps = #did.snaps
	handlers.input(message(MOUSE.LButtonDown))
	world.camX = 64
	handlers.update(0.016)
	handlers.input(message(MOUSE.LButtonUp))
	assert(g.exact == false and #did.snaps == snaps + 1 and world.camX == g.px * 64 and #did.drags == 0)
	-- A drag moves the map (WorldInput.lua:520-526, :578); no move before the button.
	handlers.update(0.016)
	local held, heldY = world.camX, world.camY
	handlers.input(message(MOUSE.MouseMove))
	assert(#did.drags == 0)
	world.mouseX, world.mouseY = 0.4, 0.6
	handlers.input(message(MOUSE.LButtonDown))
	world.mouseX = 0.3
	handlers.input(message(MOUSE.MouseMove))
	local d = did.drags[1]
	assert(#did.drags == 1 and d[1] == 0.3 and d[2] == 0.6 and d[3] == 400 and d[4] == 600
		and d[5] == held and d[6] == heldY, "x, y, the world point grabbed, the focus it began at")
	assert(g.exact == true)
	world.camX = held + 100
	snaps = #did.snaps
	local focus = did.focus
	handlers.update(0.016)
	assert(world.camX == held + 100 and g.wx == held + 100 and g.exact == true
		and #did.snaps == snaps and did.focus == focus, "where the drag put it: the game's own call, not fought")
	-- A turn event mid-drag (the game moves the camera): the drag is made again
	-- from where it began, not settled on a plot under their hand.
	world.observer = 1
	handlers.LocalPlayerTurnEnd()
	assert(#did.drags == 2 and world.observer == 0 and #did.snaps == snaps and g.exact == true)
	handlers.input(message(MOUSE.LButtonUp))
	handlers.input(message(MOUSE.MouseMove))
	assert(#did.drags == 2, "the button is up")
	world.mouseX, world.mouseY = 0.5, 0.5
	-- The pointer on a screen edge moves it, by the game's own option.
	handlers.update(0.016)
	local y = world.camY
	world.mouseY = 0
	handlers.update(0.12)
	assert(math.abs(world.camY - (y + 100)) < 0.01 and world.camX == held + 100, "the top edge: up")
	world.mouseX, world.mouseY = 1, 0.5
	handlers.update(0.12)
	assert(math.abs(world.camX - (held + 200)) < 0.01, "the right edge: right")
	world.edgePan, world.mouseX, world.mouseY = false, 0, 1
	handlers.update(0.12)
	assert(math.abs(world.camX - (held + 200)) < 0.01 and math.abs(world.camY - (y + 100)) < 0.01,
		"edge panning off in the game's options: the edges do nothing")
	world.edgePan, world.mouseX, world.mouseY = true, 0.5, 0.5
	-- Esc opens the game menu, on its release, as ever; over it their hands are off.
	handlers.input(message(KEY.KeyDown, { GetKey = KEYS.VK_ESCAPE }))
	assert(did.menus == 0)
	handlers.input(message(KEY.KeyDown, { GetKey = KEYS.VK_LEFT }))
	handlers.input(message(KEY.KeyUp, { GetKey = KEYS.VK_ESCAPE }))
	assert(did.menus == 1)
	world.menuQueued = true
	local x0 = world.camX
	handlers.update(0.1)
	assert(next(g.keys) == nil and world.camX == x0, "a key held as the menu opened is let go")
	assert(world.cycle == true and did.cycles[#did.cycles] == "1", "over the menu the option is their own")
	world.menuQueued = false
	handlers.update(0.6)
	assert(world.cycle == false, "and off again as it closes")

	-- A screen that is no popup cannot be drawn elsewhere: opaque while one is
	-- up. The leader screens, the leader's own scene, and the two that show
	-- themselves with no queue (an artifact to choose, a caught spy's escape).
	for _, path in ipairs(SCREENS) do
		world.screens[path] = true
		handlers.update(0.016)
		assert(did.shown.Shade == true and did.shown.Backdrop == true and did.shown.Glass == true, path)
		local zooms = #did.zooms
		handlers.input(message(MOUSE.MouseWheel, { GetWheel = 120 }))
		assert(#did.zooms == zooms, "nothing moves under it")
		world.screens[path] = nil
		handlers.update(0.016)
		assert(did.shown.Shade == false and did.shown.Backdrop == false, path)
	end

	-- The seat ends its turn: the fog stays theirs.
	local sets = #did.sets
	world.observer = 0
	world.active[2] = false
	handlers.LocalPlayerTurnEnd()
	assert(#did.sets == sets and cover.glass == g, "the last seat: the engine's next observer is the person")

	-- Their turn begins: still their map while the hand-over is pressed, then
	-- everything back as the cover lifts, the camera on the plot it was held on.
	local px, py = g.px, g.py
	world.pid, world.turn, world.active, world.paused = 0, 2, { [0] = true }, { [0] = true }
	handlers.LocalPlayerChanged(0, 2)
	handlers.LocalPlayerTurnBegin()
	assert(cover.up and cover.glass == g, "see-through until the cover lifts")
	assert(world.cycle == true, "their own option is back before their turn begins: their unit is selected for them")
	world.camX, world.camY = 64, 64
	handlers.update(0.016)
	assert(world.camX == px * 64 and world.camY == py * 64, "the game's look at their unit is put back too")
	world.paused[0] = false
	local hides, glassEvents = #did.hides, #did.glassEvents
	did.plots, did.looks = {}, {}
	-- (What the gameplay side says of its own hold, for the record.)
	did.kept, did.keptAt = 9, "PlayerTurnStarted"
	handlers.PlayerChange_Close(0)
	assert(not cover.up and cover.glass == nil and did.dequeued == 2)
	assert(world.held == 0 and table.concat(did.holds, " ") == "0",
		"their own turn: the fog stays held for them, for their next end of turn")
	for _, path in ipairs(STAGED) do assert(world.offset[path] == 0, path .. " is on the window again") end
	assert(did.plots[1] == px .. "," .. py and #did.looks == 0, "their view: the plot it was held on")
	assert(last(did, "hotseat_view"):find('"camera":"saved"', 1, true))
	assert(math.abs(world.zoom - g.zoom) < 1e-9, "at the zoom they chose")
	assert(#did.hides - hides == #GROUPS, "every group it hid is shown again")
	for _, path in ipairs(GROUPS) do assert(world.hidden[path] == false, path) end
	assert(did.shown.Shade == true and did.shown.Backdrop == true and did.shown.Lines == true
		and did.shown.Hint == true and did.shown.Glass == false, "the opaque cover's own again")
	assert(#did.glassEvents == glassEvents + 1 and did.glassEvents[#did.glassEvents] == "false",
		"the screens drawn out of sight are told")
	local record = last(did, "hotseat_see_through")
	assert(record:find('"on":false', 1, true) and record:find('"reason":"person_start"', 1, true)
		and record:find('"moved":true', 1, true) and record:find('"zoomed":true', 1, true)
		and record:find('"wheel":40', 1, true) and record:find('"drags":1', 1, true)
		and record:find('"pans":4', 1, true) and record:find('"cycle_off":true', 1, true), record)
	assert(record:find('"observer_hold":true', 1, true) and record:find('"observer_kept":9', 1, true)
		and record:find('"observer_kept_at":"PlayerTurnStarted"', 1, true)
		and record:find('"observer_heard":7', 1, true) and record:find('"observer_frames":1', 1, true)
		and record:find('"unstaged":3', 1, true), record)
	-- (And the frames that began with the camera off the plot it was held on:
	-- the 30 of the hold's own check above, the one under the click that
	-- dragged nothing and the one before the hand-over. None while their own
	-- hands moved it.)
	assert(record:find('"camera_frames":32', 1, true), record)
	assert(world.cycle == true and #did.pans == 0)
end
-- Their hands were the last thing on it (no turn event since): the exact point.
do
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true }))
	start(handlers, world)
	personEnds(handlers, world)
	world.pid, world.turn, world.active, world.paused = 0, 2, { [0] = true }, { [0] = true }
	handlers.LocalPlayerChanged(0, 0)
	handlers.LocalPlayerTurnBegin()
	handlers.input(message(KEY.KeyDown, { GetKey = KEYS.VK_LEFT }))
	handlers.update(0.12)
	handlers.input(message(KEY.KeyUp, { GetKey = KEYS.VK_LEFT }))
	assert(cover.glass.exact == true and math.abs(cover.glass.wx - 220) < 0.01)
	world.paused[0] = false
	handlers.PlayerChange_Close(0)
	assert(did.looks[1] == cover.views[0].wx .. "," .. cover.views[0].wy and #did.plots == 0,
		"the exact point, not its plot")
	assert(last(did, "hotseat_view"):find('"camera":"held"', 1, true))
end

-- The frames the camera was off its plot are counted by plots, and across the
-- seam of a map that wraps (seen live 2026-12-05: a camera held on x 4 of a
-- wrapping map counted every frame by world units).
do
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true }), function(env)
		env.Map = { GetGridSize = function() return 44, 26 end }
	end)
	world.camX, world.camY = 0, 192
	start(handlers, world)
	personEnds(handlers, world)
	seatBegins(handlers, world, 1)
	handlers.update(0.016)
	assert(cover.glass.px == 0 and cover.glass.py == 3 and (cover.glass.astray or 0) == 0)
	world.camX = 43 * 64
	handlers.update(0.016)
	assert((cover.glass.astray or 0) == 0, "the far column is the plot beside it")
	world.camX = 40 * 64
	handlers.update(0.016)
	assert(cover.glass.astray == 1 and world.camX == 0, "four plots off: counted, and put back")
	world.camY = 5 * 64
	handlers.update(0.016)
	assert(cover.glass.astray == 2, "and by rows")
end

-- A leader screen turns the popup queue off (LeaderScene.lua:131-133), and the
-- cover is a queued popup: a CIVVIS seat's meeting stood on the person's
-- screen in the cover's place (seen live 2026-12-05). While the cover is up
-- the queue is on again at the scene's own signal, on a frame and at a turn
-- moment; over the person's own turn it is the game's.
do
	local queue = { off = false, on = 0 }
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true }), function(env)
		env.UIManager.IsPopupQueueDisabled = function() return queue.off end
		env.UIManager.DisablePopupQueue = function(self, off)
			queue.off = off
			if not off then queue.on = queue.on + 1 end
		end
	end)
	start(handlers, world)
	queue.off = true
	handlers.DiploScene_SceneOpened(1, false)
	handlers.GameCoreEventPublishComplete()
	assert(queue.off == true and queue.on == 0, "the person's own leader screen keeps its queue off")
	queue.off = false
	personEnds(handlers, world)
	seatBegins(handlers, world, 1)
	queue.off = true
	handlers.DiploScene_SceneOpened(2, false)
	assert(queue.off == false and queue.on == 1, "on again at the scene's own signal")
	handlers.DiploScene_SceneOpened(2, false)
	handlers.update(0.016)
	assert(queue.on == 1, "nothing asked of a queue that is on")
	queue.off = true
	handlers.update(0.016)
	assert(queue.off == false and queue.on == 2, "and on a frame")
	queue.off = true
	handlers.GameCoreEventPublishComplete()
	assert(queue.off == false and queue.on == 3, "and at a turn moment")
	cover.glassDown("test")
	assert(last(did, "hotseat_see_through"):find('"queue_on":3', 1, true), last(did, "hotseat_see_through"))
end
-- ...and the same under the cover that is not see-through.
do
	local queue = { off = false, on = 0 }
	local cover, world, did, handlers = load(config({}), function(env)
		env.UIManager.IsPopupQueueDisabled = function() return queue.off end
		env.UIManager.DisablePopupQueue = function(self, off)
			queue.off = off
			if not off then queue.on = queue.on + 1 end
		end
	end)
	start(handlers, world)
	personEnds(handlers, world)
	seatBegins(handlers, world, 1)
	assert(cover.up and cover.glass == nil)
	queue.off = true
	handlers.DiploScene_SceneOpened(2, false)
	assert(queue.off == false and queue.on == 1, "the opaque cover stays up over a CIVVIS seat's leader screen")
end
-- A build without the reading asks nothing.
do
	local asked = 0
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true }), function(env)
		env.UIManager.DisablePopupQueue = function() asked = asked + 1 end
	end)
	start(handlers, world)
	personEnds(handlers, world)
	seatBegins(handlers, world, 1)
	handlers.DiploScene_SceneOpened(2, false)
	handlers.update(0.016)
	assert(asked == 0)
end

-- 3. Never a trap: a stand-aside shows the seat's game as it is. -------------
do
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true, HotseatCoverQuietSeconds = 2 }))
	start(handlers, world)
	personEnds(handlers, world)
	seatBegins(handlers, world, 1)
	world.hidden["/InGame/Screens"] = true
	for _ = 1, 30 do handlers.update(0.1) end
	assert(not cover.up and cover.glass == nil, "the cover stood aside")
	assert(last(did, "hotseat_cover"):find('"reason":"yield_quiet"', 1, true))
	assert(world.observer == 1 and did.sets[#did.sets] == 1, "the fog is the seat's own again")
	assert(world.held == nil and cover.holding == nil and did.holds[#did.holds] == "nil",
		"and nothing holds it any more")
	for _, path in ipairs(GROUPS) do assert(world.hidden[path] == false, path) end
	for _, path in ipairs(STAGED) do assert(world.offset[path] == 0, path) end
	assert(did.shown.Glass == false and did.shown.Shade == true)
	-- The next seat's turn is covered again, opaque: nobody's view is known.
	world.active[1] = false
	handlers.LocalPlayerTurnEnd()
	seatBegins(handlers, world, 2)
	assert(cover.up and cover.glass == nil and did.shown.Shade == true)
	assert(world.held == nil and world.observer == 2, "nobody is held under an opaque cover")
	-- The person's next turn: held for them again.
	world.active[2] = false
	engineObserver(world, 0)
	handlers.LocalPlayerTurnEnd()
	world.pid, world.turn, world.active, world.paused = 0, 2, { [0] = true }, { [0] = true }
	handlers.LocalPlayerChanged(0, 2)
	handlers.LocalPlayerTurnBegin()
	assert(world.held == 0 and cover.holding == 0)
end
-- A wait joined part-way (a game loaded on a CIVVIS seat's turn) is opaque.
do
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true }))
	world.pid, world.active = 1, { [1] = true }
	handlers.LoadScreenClose()
	handlers.LocalPlayerTurnBegin()
	assert(cover.up and cover.glass == nil and did.shown.Shade == nil)
	assert(#did.holds == 0 and world.held == nil, "and nobody's fog is held")
end
-- The game is won while the person is held: let go (the end screen and "one
-- more turn" are the game's own).
do
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true }))
	start(handlers, world)
	assert(world.held == 0)
	handlers.TeamVictory()
	assert(world.held == nil and cover.holding == nil)
end
-- The harness is gone (`RequireHarness`, the person-facing install): nobody is
-- held, and a seat that was is let go at the next turn event, its fog its own.
do
	local live, now = true, 0
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true, RequireHarness = true,
		OrdersDb = "/tmp/o.sqlite", HarnessRun = "hs" }), function(env)
		env.GameConfiguration = { IsHotseat = function() return true end }
		env.DB = { Query = function(sql)
			if sql:find("ATTACH", 1, true) then return {} end
			return live and { { age = 1 } } or {}
		end }
		-- (Every reading is a fresh one: the harness check is at most every 3 s.)
		env.Automation.GetTime = function() now = now + 10; return now end
	end)
	start(handlers, world)
	assert(world.held == 0, "a live harness: held as ever")
	live = false
	world.pid, world.active = 1, { [1] = true }
	world.observer = 0
	handlers.LocalPlayerChanged(1, 0)
	assert(world.held == nil and cover.holding == nil and world.observer == 1 and not cover.up,
		"the next seat is a person's again, with its own fog")
end
-- The context goes away see-through: everything is put back.
do
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true }))
	start(handlers, world)
	personEnds(handlers, world)
	handlers.shutdown()
	assert(cover.glass == nil and did.shown.Glass == false and world.held == nil)
	for _, path in ipairs(GROUPS) do assert(world.hidden[path] == false, path) end
	for _, path in ipairs(STAGED) do assert(world.offset[path] == 0, path) end
end
-- A group that was hidden before the wait is not the cover's to show.
do
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true }))
	start(handlers, world)
	world.hidden["/InGame/Screens"] = true
	personEnds(handlers, world)
	assert(#did.hides == #GROUPS - 1)
	world.pid, world.turn, world.active, world.paused = 0, 2, { [0] = true }, { [0] = true }
	handlers.LocalPlayerTurnBegin()
	world.paused[0] = false
	handlers.PlayerChange_Close(0)
	assert(world.hidden["/InGame/Screens"] == true and world.hidden["/InGame/HUD"] == false)
end
-- No gameplay script (an install that lost it): still see-through, nothing breaks.
do
	local cover, world, did, handlers, env = load(config({ HotseatSeeThrough = true }))
	env.ExposedMembers.CivvisObserver = nil
	start(handlers, world)
	personEnds(handlers, world)
	seatBegins(handlers, world, 1)
	for _ = 1, 30 do handlers.update(0.016) end
	assert(cover.up and cover.glass ~= nil and cover.glass.set == 0)
	assert(cover.glass.hold == false and cover.glass.slips.frame == 0, "nothing to look at: no slip counted")
end
-- A gameplay script from before the hold (set and get only): this side alone
-- keeps the fog, on every frame and at every moment it hears.
do
	local cover, world, did, handlers, env = load(config({ HotseatSeeThrough = true }))
	env.ExposedMembers.CivvisObserver.hold, env.ExposedMembers.CivvisObserver.kept = nil, nil
	start(handlers, world)
	personEnds(handlers, world)
	assert(cover.glass.hold == false and #did.sets == 1 and world.observer == 0)
	seatBegins(handlers, world, 1)
	world.observer = 1
	handlers.update(0.016)
	assert(world.observer == 0 and cover.glass.slips.frame == 1)
	world.pid, world.turn, world.active, world.paused = 0, 2, { [0] = true }, { [0] = true }
	handlers.LocalPlayerChanged(0, 1)
	handlers.LocalPlayerTurnBegin()
	world.paused[0] = false
	handlers.PlayerChange_Close(0)
	local record = last(did, "hotseat_see_through")
	assert(record:find('"observer_hold":false', 1, true) and record:find('"observer_kept":0', 1, true), record)
end
-- `HotseatSeeThroughHold = false`: the gameplay side is not asked to hold.
do
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true, HotseatSeeThroughHold = false }))
	start(handlers, world)
	personEnds(handlers, world)
	assert(cover.glass.hold == false and world.held == nil and #did.sets == 1 and world.observer == 0)
	handlers.shutdown()
	assert(#did.holds == 0 and cover.holding == nil, "never asked")
end

-- 4. The gameplay script: one call, offered through ExposedMembers. ----------
do
	local set = {}
	local env = { pcall = pcall, tostring = tostring, print = function() end, ExposedMembers = {},
		PlayerManager = { SetLocalObserverTo = function(pid) set[#set + 1] = pid end },
		Game = { GetLocalObserver = function() return 7 end, GetLocalPlayer = function() return 1 end } }
	local chunk = assert(loadstring(read("CivvisHotseatObserver.lua")))
	setfenv(chunk, env)
	chunk()
	local ok, why = env.ExposedMembers.CivvisObserver.set(0)
	assert(ok == true and why == "" and #set == 1 and set[1] == 0)
	local seen, as = env.ExposedMembers.CivvisObserver.get()
	assert(seen == 7 and as == 1, "the observer and the local player as this side reads them")
	-- A game without the call says so and breaks nothing.
	env.PlayerManager = {}
	ok, why = env.ExposedMembers.CivvisObserver.set(0)
	assert(ok == false and why ~= "", "the reason is returned: " .. tostring(why))
end
-- Held: the gameplay side puts the seat back by itself, at every moment of a
-- turn it hears, before the UI is told anything.
do
	local observer, set, heard = 0, {}, {}
	local function source(prefix)
		return setmetatable({}, { __index = function(_, name)
			-- (This build does not raise one of the names: skipped, nothing breaks.)
			if name == "RemotePlayerTurnEnd" then return nil end
			return { Add = function(f) heard[prefix .. name] = f end }
		end })
	end
	local env = { pcall = pcall, tostring = tostring, type = type, ipairs = ipairs, print = function() end,
		ExposedMembers = {},
		PlayerManager = { SetLocalObserverTo = function(pid) set[#set + 1] = pid; observer = pid end },
		Game = { GetLocalObserver = function() return observer end, GetLocalPlayer = function() return 1 end },
		GameEvents = source("GameEvents."), Events = source("Events.") }
	local chunk = assert(loadstring(read("CivvisHotseatObserver.lua")))
	setfenv(chunk, env)
	chunk()
	local o = env.ExposedMembers.CivvisObserver
	local count, at, moments = o.kept()
	assert(count == 0 and at == "" and moments == 13, "every moment but the one this build lacks: " .. moments)
	for _, name in ipairs({ "GameEvents.PlayerTurnStarted", "GameEvents.PlayerTurnDeactivated",
			"Events.LocalPlayerChanged", "Events.PlayerTurnActivated", "Events.GameCoreEventPublishComplete" }) do
		assert(type(heard[name]) == "function", name)
	end
	-- Nothing held: a seat change is the engine's own business.
	observer = 1
	heard["GameEvents.PlayerTurnStarted"](1)
	assert(#set == 0 and observer == 1)
	-- The cover names the person: theirs at once...
	assert(o.hold(0) == true and observer == 0 and #set == 1)
	-- ...and again at each moment the engine has made it another seat's.
	observer = 2
	heard["GameEvents.PlayerTurnStarted"](2)
	assert(observer == 0 and #set == 2)
	observer = 3
	heard["Events.LocalPlayerChanged"](3, 2)
	assert(observer == 0 and #set == 3)
	count, at = o.kept()
	assert(count == 3 and at == "LocalPlayerChanged", count .. " " .. at)
	-- Theirs already: no call.
	heard["Events.GameCoreEventPublishComplete"]()
	assert(#set == 3)
	-- Let go: the next seat change stands.
	assert(o.hold(nil) == true)
	observer = 1
	heard["GameEvents.PlayerTurnStarted"](1)
	assert(observer == 1 and #set == 3)
	-- A game whose call fails holds nothing and breaks nothing.
	env.PlayerManager.SetLocalObserverTo = function() error("no") end
	assert(o.hold(0) == false and observer == 1)
	heard["Events.TurnBegin"]()
	assert(observer == 1 and select(1, o.kept()) == 3)
end
-- Which units: a unit the game begins to draw where the held seat sees nothing
-- (it came into the playing seat's view, or onto the map) is taken off the
-- screen again at this side's next publish, by making the observer the seat
-- that is playing and the held seat again in one step.
do
	local observer, player, set, heard = 0, 0, {}, {}
	local units = { [1] = { [11] = { 30, 30 }, [12] = { 5, 5 } }, [0] = { [1] = { 5, 6 } }, [63] = { [7] = { 31, 30 } } }
	local sees = { ["5,5"] = true, ["5,6"] = true }
	local function source(prefix)
		return setmetatable({}, { __index = function(_, name)
			return { Add = function(f) heard[prefix .. name] = f end }
		end })
	end
	local env = { pcall = pcall, tostring = tostring, type = type, ipairs = ipairs, print = function() end,
		ExposedMembers = {}, RevealedState = { HIDDEN = 0, REVEALED = 1, VISIBLE = 2 },
		PlayerManager = { SetLocalObserverTo = function(pid) set[#set + 1] = pid; observer = pid end },
		Game = { GetLocalObserver = function() return observer end, GetLocalPlayer = function() return player end },
		UnitManager = { GetUnit = function(owner, id)
			local at = units[owner] and units[owner][id]
			if at == nil then return nil end
			return { GetX = function() return at[1] end, GetY = function() return at[2] end }
		end },
		PlayersVisibility = { [0] = { IsVisible = function(self, x, y) return sees[x .. "," .. y] == true end } },
		GameEvents = source("GameEvents."), Events = source("Events.") }
	local chunk = assert(loadstring(read("CivvisHotseatObserver.lua")))
	setfenv(chunk, env)
	chunk()
	local o = env.ExposedMembers.CivvisObserver
	local publish = heard["Events.GameCoreEventPublishComplete"]
	local function told() return select(4, o.kept()), select(5, o.kept()) end
	-- Nothing held: nothing is anybody's to hide.
	player = 1
	heard["Events.UnitAddedToMap"](1, 11, 30, 30)
	publish()
	assert(#set == 0 and told() == 0)
	-- Held on the person; seat 1 plays.
	assert(o.hold(0) == true and #set == 0)
	publish()
	assert(#set == 0, "nothing stale: nothing asked")
	-- Its city finishes a unit where the person sees nothing: told afresh at
	-- the next publish, seat 1 and the person again in one step.
	heard["Events.UnitAddedToMap"](1, 11, 30, 30)
	assert(#set == 0, "not from inside the event")
	publish()
	assert(#set == 2 and set[1] == 1 and set[2] == 0 and observer == 0, "the playing seat, and the person again")
	local count, marks = told()
	assert(count == 1 and marks == 1)
	publish()
	assert(#set == 2, "once")
	-- A unit that comes into its view where the person sees it too, the
	-- person's own unit, and one that goes out of view: nothing to hide.
	heard["Events.UnitVisibilityChanged"](1, 12, 2)
	heard["Events.UnitVisibilityChanged"](0, 1, 2)
	heard["Events.UnitVisibilityChanged"](63, 7, 0)
	heard["Events.UnitAddedToMap"](1, 99, 0, 0)
	publish()
	assert(#set == 2 and select(2, told()) == 1)
	-- The round turns over: the last seat is still the local player while a
	-- barbarian rides into its view.
	player = 3
	publish()
	heard["Events.UnitVisibilityChanged"](63, 7, 2)
	publish()
	assert(#set == 4 and set[3] == 3 and set[4] == 0 and observer == 0)
	-- A seat change the engine has just made is put back first, and that is a
	-- fresh telling by itself.
	heard["Events.UnitVisibilityChanged"](63, 7, 2)
	observer = 2
	publish()
	assert(#set == 5 and set[5] == 0 and select(1, told()) == 2, "kept, not told twice")
	publish()
	assert(#set == 5)
	-- Stale as the person's own turn begins: told once more, by the seat that
	-- played last, at that turn's first publish...
	heard["Events.UnitVisibilityChanged"](63, 7, 2)
	player = 0
	publish()
	assert(#set == 7 and set[6] == 3 and set[7] == 0 and observer == 0)
	-- ...and nothing shown during their own turn asks again: it is shown to
	-- them, and nothing holds their camera then.
	local before = select(2, told())
	units[63][8] = { 40, 40 }
	heard["Events.UnitAddedToMap"](63, 8, 40, 40)
	heard["Events.UnitVisibilityChanged"](63, 8, 2)
	publish()
	publish()
	assert(#set == 7 and select(2, told()) == before, "their own turn: " .. #set .. " " .. select(2, told()))
	player = 1
	publish()
	assert(#set == 7, "and nothing is left over for the next seat")
	-- Let go: nothing more is asked.
	o.hold(nil)
	heard["Events.UnitVisibilityChanged"](63, 7, 2)
	publish()
	assert(#set == 7)
end
-- Its own echo is not news. Making the playing seat the observer, for the
-- refresh, makes the game tell the screen afresh of every unit that seat sees,
-- and those come back as units shown where the held seat sees nothing. Taken
-- as news, every publish refreshed again for as long as the seat played (seen
-- live 2026-12-05, st-bench-20261206j: ~8,500 refreshes a wait, the round held
-- until the cover stood aside, the camera off the person's plot every frame).
-- The game here tells the screen of the new observer's units at the next
-- publish (`sync` false) or inside the call itself (`sync` true).
do
	local function game(sync)
		local g = { observer = 0, player = 3, set = {}, heard = {}, queue = {} }
		g.units = { [3] = { [1] = { 40, 20 }, [2] = { 41, 21 } }, [0] = { [1] = { 5, 6 } } }
		g.sight = { [0] = { ["5,6"] = true, ["5,5"] = true },
			[3] = { ["40,20"] = true, ["41,21"] = true, ["42,21"] = true, ["43,21"] = true, ["5,5"] = true } }
		local function deliver(list)
			for _, e in ipairs(list) do g.heard[e[1]](e[2], e[3], e[4]) end
		end
		function g.tell(pid)
			local list = {}
			for owner, mine in pairs(g.units) do
				for id, at in pairs(mine) do
					if g.sight[pid] and g.sight[pid][at[1] .. "," .. at[2]] then
						list[#list + 1] = { "Events.UnitVisibilityChanged", owner, id, 2 }
					end
				end
			end
			if sync then deliver(list) else for _, e in ipairs(list) do g.queue[#g.queue + 1] = e end end
		end
		local function source(prefix)
			return setmetatable({}, { __index = function(_, name)
				return { Add = function(f) g.heard[prefix .. name] = f end }
			end })
		end
		local env = { pcall = pcall, tostring = tostring, type = type, ipairs = ipairs, print = function() end,
			ExposedMembers = {}, RevealedState = { HIDDEN = 0, REVEALED = 1, VISIBLE = 2 },
			PlayerManager = { SetLocalObserverTo = function(pid)
				g.set[#g.set + 1] = pid; g.observer = pid; g.tell(pid)
			end },
			Game = { GetLocalObserver = function() return g.observer end, GetLocalPlayer = function() return g.player end },
			UnitManager = { GetUnit = function(owner, id)
				local at = g.units[owner] and g.units[owner][id]
				if at == nil then return nil end
				return { GetX = function() return at[1] end, GetY = function() return at[2] end }
			end },
			PlayersVisibility = { [0] = {
				IsVisible = function(self, x, y) return g.sight[0][x .. "," .. y] == true end,
				IsUnitVisible = function() return g.detected ~= false end,
			} },
			GameEvents = source("GameEvents."), Events = source("Events.") }
		local chunk = assert(loadstring(read("CivvisHotseatObserver.lua")))
		setfenv(chunk, env)
		chunk()
		g.o = env.ExposedMembers.CivvisObserver
		function g.publish(n)
			for _ = 1, n or 1 do
				local list = g.queue
				g.queue = {}
				deliver(list)
				g.heard["Events.GameCoreEventPublishComplete"]()
			end
		end
		function g.refreshes() return select(4, g.o.kept()) end
		return g
	end
	for _, sync in ipairs({ false, true }) do
		local g = game(sync)
		local name = sync and "told inside the call" or "told at the next publish"
		-- Held on the person; the last CIVVIS seat (3) is still the local
		-- player while the round turns over.
		assert(g.o.hold(0) == true)
		g.publish(3)
		assert(g.refreshes() == 0, name)
		-- Its city finishes a unit where the person sees nothing.
		g.units[3][3] = { 42, 21 }
		g.heard["Events.UnitAddedToMap"](3, 3, 42, 21)
		g.publish(60)
		local after = g.refreshes()
		assert(after >= 1 and after <= 2, name .. ": refreshed " .. after .. " times in 60 publishes")
		if sync then assert(after == 1, "synchronous observer echo restarted the refresh") end
		g.publish(60)
		assert(g.refreshes() == after, name .. ": still refreshing: " .. g.refreshes())
		assert(g.observer == 0, name)
		-- A unit that moves on, still where the person sees nothing: once more.
		g.units[3][1] = { 43, 21 }
		g.heard["Events.UnitVisibilityChanged"](3, 1, 2)
		g.publish(60)
		assert(g.refreshes() == after + 1, name .. ": a move: " .. g.refreshes())
		-- One that walks into the person's sight is theirs to see; walking back
		-- out to where it stood before is news again.
		g.units[3][2] = { 5, 5 }
		g.heard["Events.UnitVisibilityChanged"](3, 2, 2)
		g.publish(10)
		assert(g.refreshes() == after + 1, name)
		g.units[3][2] = { 41, 21 }
		g.heard["Events.UnitVisibilityChanged"](3, 2, 2)
		g.publish(60)
		assert(g.refreshes() == after + 2, name .. ": back out: " .. g.refreshes())
		-- A seat change the engine makes is a fresh telling: what it shows
		-- next is news again, and it settles the same way.
		g.observer = 2
		g.tell(2)
		g.publish(60)
		local settled = g.refreshes()
		-- (The first refresh after it learns the seat's units from its echo:
		-- one more at most, then quiet.)
		g.heard["Events.UnitVisibilityChanged"](3, 1, 2)
		g.publish(60)
		local again = g.refreshes()
		assert(again >= settled + 1 and again <= settled + 2, name .. ": after a kept seat change: " .. again)
		g.publish(60)
		assert(g.refreshes() == again, name)
		assert(select(6, g.o.kept()) > 0, name .. ": the echoes are counted")
	end
	-- A snapshot can be sent twice in one publish, first for the playing
	-- seat and then corrected for the observer. A completed hide needs no
	-- further observer change. A fresh sighting on that plot still counts.
	do
		local g = game(false)
		assert(g.o.hold(0))
		local event = g.heard["Events.UnitVisibilityChanged"]
		event(3, 1, 2)
		event(3, 1, 0)
		g.publish(3)
		assert(g.refreshes() == 0, "a corrected unit triggered a redraw")
		event(3, 1, 2)
		event(3, 2, 2)
		event(3, 2, 1)
		g.publish()
		assert(g.refreshes() == 1 and g.observer == 0, "keep the other unit's correction")
		-- The deferred snapshot includes the unit the person cannot see
		-- and a correction for it, both in the same publish.
		g.queue[#g.queue + 1] = { "Events.UnitVisibilityChanged", 3, 2, 0 }
		g.publish(20)
		assert(g.refreshes() == 1, "a deferred show and hide restarted the refresh")
		event(3, 2, 2)
		g.publish()
		assert(g.refreshes() == 2, "hide must not consume a later sighting")
		g.queue = {}
		-- A real addition is stronger evidence than a transient visibility
		-- report. It still gets a refresh even with a hide in this batch.
		g.units[3][3] = { 42, 21 }
		event(3, 3, 2)
		g.heard["Events.UnitAddedToMap"](3, 3, 42, 21)
		event(3, 3, 0)
		g.publish()
		assert(g.refreshes() == 3 and g.observer == 0)
	end
	-- Units can be concealed even on visible terrain. Allow a refresh
	-- for the model, then stop once the observer has been restored.
	do
		local g = game(true)
		assert(g.o.hold(0))
		g.units[3][1] = { 5, 5 }
		g.detected = false
		local event = g.heard["Events.UnitVisibilityChanged"]
		event(3, 1, 2)
		g.publish(20)
		assert(g.refreshes() == 1 and g.observer == 0, "undetected unit on visible terrain")
		g.detected = true
		event(3, 1, 2)
		g.publish()
		assert(g.refreshes() == 1, "a detected unit needs no refresh")
		g.detected = false
		event(3, 1, 2)
		g.publish(20)
		assert(g.refreshes() == 2, "lost detection on the same plot")
	end
end
-- ...and whatever a game does that `told` does not know of, a refresh that
-- asks for the next ends: here every change of observer shows a unit on a
-- plot it never stood on. Twenty-four for one seat, and again for the next.
do
	local observer, player, set, heard, step = 0, 1, {}, {}, 0
	local units = { [1] = { [11] = { 30, 30 } } }
	local function source(prefix)
		return setmetatable({}, { __index = function(_, name)
			return { Add = function(f) heard[prefix .. name] = f end }
		end })
	end
	local env = { pcall = pcall, tostring = tostring, type = type, ipairs = ipairs, print = function() end,
		ExposedMembers = {}, RevealedState = { HIDDEN = 0, REVEALED = 1, VISIBLE = 2 },
		PlayerManager = { SetLocalObserverTo = function(pid)
			set[#set + 1] = pid
			observer = pid
			if pid ~= 0 then
				step = step + 1
				units[1][11] = { 30 + step, 30 }
				heard["Events.UnitVisibilityChanged"](1, 11, 2)
			end
		end },
		Game = { GetLocalObserver = function() return observer end, GetLocalPlayer = function() return player end },
		UnitManager = { GetUnit = function(owner, id)
			local at = units[owner] and units[owner][id]
			if at == nil then return nil end
			return { GetX = function() return at[1] end, GetY = function() return at[2] end }
		end },
		PlayersVisibility = { [0] = { IsVisible = function() return false end } },
		GameEvents = source("GameEvents."), Events = source("Events.") }
	local chunk = assert(loadstring(read("CivvisHotseatObserver.lua")))
	setfenv(chunk, env)
	chunk()
	local o = env.ExposedMembers.CivvisObserver
	local publish = heard["Events.GameCoreEventPublishComplete"]
	assert(o.hold(0) == true)
	heard["Events.UnitAddedToMap"](1, 11, 30, 30)
	for _ = 1, 500 do publish() end
	assert(select(4, o.kept()) == 24 and select(7, o.kept()) == 1 and observer == 0,
		"one seat's count: " .. select(4, o.kept()) .. " " .. select(7, o.kept()))
	-- The next seat's turn has its own.
	player = 2
	units[1][11] = { 99, 99 }
	heard["Events.UnitVisibilityChanged"](1, 11, 2)
	for _ = 1, 500 do publish() end
	assert(select(4, o.kept()) == 48 and select(7, o.kept()) == 2 and observer == 0)
end
-- A gameplay side given neither table still offers the calls.
do
	local env = { pcall = pcall, tostring = tostring, type = type, ipairs = ipairs, print = function() end,
		ExposedMembers = {}, PlayerManager = { SetLocalObserverTo = function() end },
		Game = { GetLocalObserver = function() return 0 end, GetLocalPlayer = function() return 0 end } }
	local chunk = assert(loadstring(read("CivvisHotseatObserver.lua")))
	setfenv(chunk, env)
	chunk()
	assert(select(3, env.ExposedMembers.CivvisObserver.kept()) == 0 and env.ExposedMembers.CivvisObserver.hold(0) == true)
end

-- 6. Their own map's layers stay (CivvisHotseatView.lua; owner 2026-12-07:
-- "ensure we can see our own map during hotseat playtesting"). ---------------
-- A game where the view contexts say they draw the held seat's layers, and the
-- HUD lists its panels: the minimap's among them.
local PANELS = { "PlotToolTip", "StatusMessagePanel", "NotificationPanel", "WorldTracker", "MinimapPanel",
	"CityPanel", "UnitPanel", "ActionPanel" }
local function viewGame(armed, extra, listable)
	local views, panels = {}, {}
	local cover, world, did, handlers, env = load(config(extra or { HotseatSeeThrough = true }), function(env)
		env.ExposedMembers.CivvisView = { armed = armed }
		env.LuaEvents.CivvisViewSeat = setmetatable({}, { __call = function(_, seat)
			views[#views + 1] = tostring(seat)
		end })
		local children = {}
		for _, id in ipairs(PANELS) do
			panels[id] = { hidden = false, y = 0 }
			local p = panels[id]
			children[#children + 1] = {
				GetID = function() return id end,
				IsHidden = function() return p.hidden end,
				SetHide = function(self, hide) p.hidden = hide end,
				SetOffsetVal = function(self, x, y) p.y = y end,
			}
		end
		local find = env.ContextPtr.LookUpControl
		env.ContextPtr.LookUpControl = function(self, path)
			local control = find(self, path)
			if path == "/InGame/HUD" and listable ~= false and control ~= nil then
				control.GetChildren = function() return children end
			end
			return control
		end
	end)
	return cover, world, did, handlers, env, views, panels
end
local ALL = { CityBannerManager = true, UnitFlagManager = true, WorldViewIconsManager = true, MapPinManager = true }
do
	local cover, world, did, handlers, env, views, panels = viewGame(ALL)
	start(handlers, world)
	-- The seat is named the moment it is held: their own turn, before any wait.
	assert(table.concat(views, " ") == "0" and env.ExposedMembers.CivvisView.seat == 0 and cover.viewSeat == 0,
		"named with the hold: " .. table.concat(views, " "))
	personEnds(handlers, world)
	assert(cover.viewHeld())
	-- Banners and flags, resource icons, map pins: on screen, theirs.
	for _, path in ipairs({ "/InGame/BannerAndFlags", "/InGame/WorldViewIconsManager", "/InGame/MapPinManager" }) do
		assert(world.hidden[path] ~= true, path .. " stays")
	end
	-- Everything else the map builds for the playing seat: hidden as before.
	for _, path in ipairs({ "/InGame/PlotInfo", "/InGame/DistrictPlotIconManager", "/InGame/TourismBannerManager",
			"/InGame/SelectedUnit", "/InGame/SelectedMapPinContainer", "/InGame/DiplomacyRibbon",
			"/InGame/TopLevelHUD", "/InGame/Screens" }) do
		assert(world.hidden[path] == true, path .. " hidden")
	end
	-- The minimap: the HUD's other panels hidden and below the window one by
	-- one; the group itself and the minimap's panel left alone.
	assert(world.hidden["/InGame/HUD"] ~= true and world.offset["/InGame/HUD"] == nil, "the group stays")
	for id, p in pairs(panels) do
		if id == "MinimapPanel" then
			assert(p.hidden == false and p.y == 0, "the minimap stays where it is")
		else
			assert(p.hidden == true and p.y == 30000, id .. " hidden and below the window")
		end
	end
	assert(world.offset["/InGame/TopLevelHUD"] == 30000 and world.offset["/InGame/Screens"] == 30000)
	-- A CIVVIS screen's bulk show brings the group back: the panels stay hidden
	-- (each its own), the frame after as well.
	panels.UnitPanel.hidden = false
	handlers.update(0.016)
	assert(panels.UnitPanel.hidden == true and panels.UnitPanel.y == 30000 and panels.MinimapPanel.hidden == false)
	-- The seat changes: the hold stays, so does the view seat (nothing to build again).
	seatBegins(handlers, world, 1)
	seatBegins(handlers, world, 2)
	for _ = 1, 10 do handlers.update(0.016) end
	assert(table.concat(views, " ") == "0", "named once: " .. table.concat(views, " "))
	assert(world.hidden["/InGame/BannerAndFlags"] ~= true)
	-- Their turn: everything back where it was, and still their seat named.
	world.pid, world.turn, world.active, world.paused = 0, 2, { [0] = true }, { [0] = true }
	handlers.LocalPlayerChanged(0, 2)
	handlers.LocalPlayerTurnBegin()
	world.paused[0] = false
	handlers.PlayerChange_Close(0)
	assert(cover.glass == nil)
	for id, p in pairs(panels) do assert(p.hidden == false and p.y == 0, id .. " back") end
	assert(world.hidden["/InGame/PlotInfo"] == false and world.offset["/InGame/TopLevelHUD"] == 0)
	local down = last(did, "hotseat_see_through")
	assert(down:find('"on":false', 1, true)
		and down:find('"view_drawn":"HUD+BannerAndFlags+WorldViewIconsManager+MapPinManager"', 1, true), down)
	assert(table.concat(views, " ") == "0" and env.ExposedMembers.CivvisView.seat == 0)
	-- The context going away lets the seat go.
	handlers.shutdown()
	assert(table.concat(views, " ") == "0 nil" and env.ExposedMembers.CivvisView.seat == nil)
end
-- A context that is not armed (another mod's replacement won, or the shipped
-- script did not load) stays hidden. If the children cannot be inspected,
-- a group with one of its two contexts armed stays hidden too.
do
	local cover, world, did, handlers = viewGame({ UnitFlagManager = true, WorldViewIconsManager = true })
	start(handlers, world)
	personEnds(handlers, world)
	assert(world.hidden["/InGame/BannerAndFlags"] == true, "the city banners would be the CIVVIS seat's")
	assert(world.hidden["/InGame/MapPinManager"] == true)
	assert(world.hidden["/InGame/WorldViewIconsManager"] ~= true)
end
-- The active install reported UnitFlagManager and WorldViewIconsManager
-- only. Keep the flags if the sibling banner layer can be isolated.
do
	local path = "/InGame/BannerAndFlags"
	local function layers(mode)
		local ready = { UnitFlagManager = true, WorldViewIconsManager = true }
		local cover, world, did, handlers, env = viewGame(ready)
		local banner = { hidden = mode == "hidden" }
		function banner:GetID() return "CityBannerManager" end
		function banner:IsHidden() return self.hidden end
		function banner:SetHide(hide) if mode ~= "refused" then self.hidden = hide end end
		local children = { banner, { GetID = function() return "UnitFlagManager" end } }
		if mode == "extra" then children[3] = { GetID = function() return "Unknown" end } end
		if mode == "missing" then children[1] = children[2] end
		local group = env.ContextPtr:LookUpControl(path)
		function group:GetChildren() return children end
		start(handlers, world)
		personEnds(handlers, world)
		return cover, world, did, handlers, banner, ready
	end
	local cover, world, did, handlers, banner, ready = layers()
	assert(world.hidden[path] ~= true and banner.hidden, "leave only the person's flags on the map")
	seatBegins(handlers, world, 1)
	seatBegins(handlers, world, 2)
	banner.hidden = false
	handlers.EndWonderReveal()
	assert(banner.hidden, "a wonder reveal showed the other seat's banners")
	handlers.update(0.016)
	assert(world.hidden[path] ~= true and banner.hidden)
	cover.glassDown("test")
	assert(not banner.hidden, "the person's city banners come back")
	assert(last(did, "hotseat_see_through"):find("HUD+UnitFlagManager+WorldViewIconsManager", 1, true))
	cover, world, did, handlers, banner = layers("hidden")
	cover.glassDown("test")
	assert(banner.hidden, "a banner that was hidden stays hidden")
	cover, world, did, handlers, banner, ready = layers()
	ready.UnitFlagManager = false
	handlers.update(0.016)
	assert(world.hidden[path] == true, "the flag context lost its hold")
	for _, mode in ipairs({ "refused", "extra", "missing" }) do
		cover, world = layers(mode)
		assert(world.hidden[path] == true, mode .. " must hide the whole group")
	end
end
-- Nothing armed, the HUD's panels not listable: exactly the wait it was.
do
	local cover, world, did, handlers, env, views, panels = viewGame({}, nil, false)
	start(handlers, world)
	personEnds(handlers, world)
	assert(#did.hides == #GROUPS and #did.offsets == #STAGED, "every group hidden, the three staged")
	assert(world.hidden["/InGame/HUD"] == true and world.offset["/InGame/HUD"] == 30000)
	assert(panels.MinimapPanel.hidden == false and panels.UnitPanel.hidden == false, "no panel touched")
	assert(last(did, "hotseat_see_through"):find('"on":true', 1, true))
	world.pid, world.turn, world.active, world.paused = 0, 2, { [0] = true }, { [0] = true }
	handlers.LocalPlayerTurnBegin()
	world.paused[0] = false
	handlers.PlayerChange_Close(0)
	assert(cover.glass == nil)
	assert(last(did, "hotseat_see_through"):find('"view_drawn":""', 1, true))
end
-- No hold (`HotseatSeeThroughHold = false`: this side alone keeps the fog):
-- nobody named, every layer hidden as before, armed or not.
do
	local cover, world, did, handlers, env, views, panels = viewGame(ALL,
		{ HotseatSeeThrough = true, HotseatSeeThroughHold = false })
	start(handlers, world)
	personEnds(handlers, world)
	assert(#views == 0 and env.ExposedMembers.CivvisView.seat == nil and not cover.viewHeld())
	assert(#did.hides == #GROUPS and world.hidden["/InGame/BannerAndFlags"] == true
		and world.hidden["/InGame/HUD"] == true and panels.MinimapPanel.hidden == false)
end
-- A stand-aside lets the hold go over a CIVVIS seat's turn: the view seat
-- goes with it (that seat's own layers, the game as it is), and comes back
-- with the hold at the person's next turn.
do
	local cover, world, did, handlers, env, views = viewGame(ALL)
	start(handlers, world)
	personEnds(handlers, world)
	seatBegins(handlers, world, 1)
	cover.lift("yield_quiet", true)
	assert(cover.glass == nil and cover.holding == nil and env.ExposedMembers.CivvisView.seat == nil,
		"let go: " .. tostring(cover.holding))
	assert(table.concat(views, " ") == "0 nil")
	world.pid, world.turn, world.active, world.paused = 0, 2, { [0] = true }, { [0] = true }
	handlers.LocalPlayerChanged(0, 1)
	assert(env.ExposedMembers.CivvisView.seat == 0 and table.concat(views, " ") == "0 nil 0")
end

-- Panels hidden when the person ended their turn that flash visible on a CIVVIS
-- turn are NOT force-shown by glassDown, and custom offsets are preserved.
do
	local cover, world, did, handlers, env = load(config({ HotseatSeeThrough = true }))
	start(handlers, world)
	world.hidden["/InGame/SelectedUnit"] = true
	local hud = env.ContextPtr:LookUpControl("/InGame/HUD")
	local savedOx, savedOy = 12, 34
	hud.GetOffsetX = function() return savedOx end
	hud.GetOffsetY = function() return savedOy end
	local lastOx, lastOy = nil, nil
	local origSetOffset = hud.SetOffsetVal
	hud.SetOffsetVal = function(self, x, y) lastOx, lastOy = x, y; return origSetOffset(self, x, y) end
	personEnds(handlers, world)
	-- Simulate SelectedUnit flashing visible mid-wait on a CIVVIS turn.
	world.hidden["/InGame/SelectedUnit"] = false
	cover.glassEnforce()
	assert(world.hidden["/InGame/SelectedUnit"] == true, "hidden again during CIVVIS turn")
	cover.glassDown("person_start")
	assert(world.hidden["/InGame/SelectedUnit"] == true,
		"panel hidden at wait start is not force-shown when person turn resumes")
	assert(lastOx == 12 and lastOy == 34, "original staged control offset is restored")
end

-- 7. glassUp syncs the hold BEFORE glassEnforce so armed map layers and the
-- minimap stay up even when a wait is entered with holding == nil (e.g. first
-- turn before harness/hold latched, or resumed session).
do
	local cover, world, did, handlers, env, views, panels = viewGame(ALL)
	-- Do NOT call start() (or clear holding before personEnds) so holding starts nil.
	world.pid, world.turn, world.active = 0, 1, { [0] = true }
	assert(cover.holding == nil and cover.viewSeat == nil)
	personEnds(handlers, world)
	assert(cover.viewHeld(), "hold synced before glassEnforce")
	for _, path in ipairs({ "/InGame/BannerAndFlags", "/InGame/WorldViewIconsManager", "/InGame/MapPinManager" }) do
		assert(world.hidden[path] ~= true, path .. " not latched hidden when entering wait with holding == nil")
	end
	assert(world.hidden["/InGame/HUD"] ~= true and panels.MinimapPanel.hidden == false,
		"minimap stayed up when entering wait with holding == nil")
	assert(cover.glassDrawn(cover.glass) == "HUD+BannerAndFlags+WorldViewIconsManager+MapPinManager",
		"got " .. tostring(cover.glassDrawn(cover.glass)))
end

-- 8. Cover notifies observer of waiting state and requests an end-of-wait
-- sweep when returning to the person's turn.
do
	local waitCalls, sweepCalls = {}, {}
	local cover, world, did, handlers = viewGame(ALL, nil)
	local obs = cover and world -- keep references
	local cover2, world2, did2, handlers2, env2 = load(config({ HotseatSeeThrough = true }), function(env)
		env.ExposedMembers.CivvisObserver.waiting = function(on)
			waitCalls[#waitCalls + 1] = on
		end
		env.ExposedMembers.CivvisObserver.sweep = function(force)
			sweepCalls[#sweepCalls + 1] = force
			return true
		end
	end)
	start(handlers2, world2)
	personEnds(handlers2, world2)
	assert(#waitCalls == 1 and waitCalls[1] == true, "glassUp notifies observer waiting(true)")
	-- Simulate a frame observer slip during the wait.
	cover2.glass.slips.frame = 1
	world2.pid, world2.turn, world2.active, world2.paused = 0, 2, { [0] = true }, { [0] = true }
	handlers2.LocalPlayerChanged(0, 2)
	handlers2.LocalPlayerTurnBegin()
	assert(#sweepCalls == 1 and sweepCalls[1] == true, "onTurnBegin sweeps with force=true after slip")
	world2.paused[0] = false
	handlers2.PlayerChange_Close(0)
	assert(#waitCalls == 2 and waitCalls[2] == false, "glassDown notifies observer waiting(false)")
end

-- 9. CivvisHotseatObserver fog-leak regression tests:
-- (a) waiting(true) enables refresh while player == held using Game.GetPlayers fallback
-- (b) seat & AI/Barbarian turn changes clear stale `told` and reset REFRESH_CAP per turn owner
-- (c) UnitMoved(stateChange+locallyVisible), UnitTeleported, UnitEmbarkedStateChanged,
--     UnitUpgraded, UnitFormCorps, UnitFormArmy, UnitCaptured, CombatVisBegin refresh fogged
--     units and are never suppressed by `told`
-- (d) fail-closed when PlayersVisibility throws & fallback to Players[owner]:GetUnits():FindID
-- (e) sweep() cleans up capped/pending/forced waits and is a no-op on clean waits
do
	local observer, player, set, heard = 0, 0, {}, {}
	local units = {
		[1] = { [11] = { 30, 30 }, [12] = { 32, 32 } },
		[2] = { [21] = { 40, 40 } },
		[63] = { [7] = { 31, 30 } },
	}
	local sees = {}
	local visThrow = false
	local useUnitManager = true
	local function source(prefix)
		return setmetatable({}, { __index = function(_, name)
			return { Add = function(f) heard[prefix .. name] = f end }
		end })
	end
	local function makeUnit(owner, id)
		local at = units[owner] and units[owner][id]
		if at == nil then return nil end
		return { GetX = function() return at[1] end, GetY = function() return at[2] end }
	end
	local env = {
		pcall = pcall, tostring = tostring, type = type, ipairs = ipairs, pairs = pairs,
		print = function() end,
		ExposedMembers = {},
		RevealedState = { HIDDEN = 0, REVEALED = 1, VISIBLE = 2 },
		ComponentType = { UNIT = 1, CITY = 2 },
		PlayerManager = { SetLocalObserverTo = function(pid)
			set[#set + 1] = pid
			observer = pid
		end },
		Game = {
			GetLocalObserver = function() return observer end,
			GetLocalPlayer = function() return player end,
			GetPlayers = function()
				return {
					{ GetID = function() return 0 end },
					{ GetID = function() return 1 end },
					{ GetID = function() return 2 end },
				}
			end,
		},
		UnitManager = { GetUnit = function(owner, id)
			if not useUnitManager then return nil end
			return makeUnit(owner, id)
		end },
		Players = setmetatable({}, { __index = function(_, owner)
			return { GetUnits = function()
				return { FindID = function(_, id) return makeUnit(owner, id) end }
			end }
		end }),
		PlayersVisibility = { [0] = {
			IsVisible = function(_, x, y)
				if visThrow then error("vis unavailable") end
				return sees[x .. "," .. y] == true
			end,
			IsUnitVisible = function(_, u)
				if visThrow then error("vis unavailable") end
				return sees[u:GetX() .. "," .. u:GetY()] == true
			end,
		} },
		GameEvents = source("GameEvents."),
		Events = source("Events."),
	}
	local chunk = assert(loadstring(read("CivvisHotseatObserver.lua")))
	setfenv(chunk, env)
	chunk()
	local o = env.ExposedMembers.CivvisObserver
	local publish = heard["Events.GameCoreEventPublishComplete"]
	local function refreshes() return select(4, o.kept()) end

	assert(o.hold(0) == true)
	-- (a) Post-LocalPlayerTurnEnd gap (player still 0, playing nil) with waiting(true):
	-- refreshes using Game.GetPlayers alive fallback seat 1.
	assert(o.waiting(true) == true)
	heard["Events.UnitVisibilityChanged"](1, 11, 2)
	publish()
	assert(refreshes() == 1 and set[1] == 1 and set[2] == 0 and observer == 0,
		"waiting(true) refreshes even while player == held and playing == nil")

	-- (b) Seat change (1 -> 2) with observer staying 0 clears stale `told`:
	-- Seat 1 marks 63:7 at (31,30), then Seat 2 sees 63:7 at (31,30) -> must refresh!
	player = 1
	heard["Events.LocalPlayerChanged"](1, 0)
	heard["Events.UnitVisibilityChanged"](63, 7, 2)
	publish()
	assert(refreshes() == 2, "seat 1 sighting refreshes")
	player = 2
	heard["Events.LocalPlayerChanged"](2, 1)
	heard["Events.UnitVisibilityChanged"](63, 7, 2)
	publish()
	assert(refreshes() == 3, "seat 2 sighting of same unit/plot must not be dropped as stale told echo")

	-- AI/Barbarian turn start clears `told` AND gets a fresh REFRESH_CAP bucket.
	heard["GameEvents.PlayerTurnStarted"](63)
	heard["Events.UnitVisibilityChanged"](63, 7, 2)
	publish()
	assert(refreshes() == 4, "barbarian turn start clears told and refreshes")

	-- (c) Model-creation / replacement / combat events refresh even at same plot,
	-- never suppressed by `told`.
	local r = refreshes()
	heard["Events.UnitMoved"](1, 11, 30, 30, true, false) -- stateChange=false: clears told only
	publish()
	assert(refreshes() == r, "non-visibility-changing move does not bounce")
	heard["Events.UnitMoved"](1, 11, 30, 30, true, true)
	publish()
	assert(refreshes() == r + 1, "visibility-changing locallyVisible move refreshes")
	heard["Events.UnitTeleported"](1, 11, 30, 30)
	publish()
	assert(refreshes() == r + 2, "UnitTeleported refreshes")
	heard["Events.UnitEmbarkedStateChanged"](1, 11, true)
	publish()
	assert(refreshes() == r + 3, "UnitEmbarkedStateChanged refreshes")
	heard["Events.UnitUpgraded"](1, 11)
	publish()
	assert(refreshes() == r + 4, "UnitUpgraded refreshes")
	heard["Events.UnitFormCorps"](1, 11)
	publish()
	assert(refreshes() == r + 5, "UnitFormCorps refreshes")
	heard["Events.UnitFormArmy"](1, 11)
	publish()
	assert(refreshes() == r + 6, "UnitFormArmy refreshes")
	heard["Events.UnitCaptured"](2, 11, 2, 1)
	publish()
	assert(refreshes() == r + 7, "UnitCaptured refreshes")
	heard["Events.CombatVisBegin"]({
		[0] = { playerID = 1, componentID = 12, componentType = 1 },
		[1] = { playerID = 2, componentID = 99, componentType = 2 }, -- city ignored
	})
	publish()
	assert(refreshes() == r + 8, "CombatVisBegin refreshes fogged combatant unit")

	-- (d) Fail-closed when PlayersVisibility throws, and Players:GetUnits:FindID fallback.
	r = refreshes()
	visThrow = true
	useUnitManager = false
	heard["Events.UnitAddedToMap"](2, 21, 40, 40)
	publish()
	assert(refreshes() == r + 1, "fail-closed on vis error + Players FindID fallback")
	visThrow = false
	useUnitManager = true

	-- (e) sweep(): no-op on clean wait, bounces when pending or forced.
	r = refreshes()
	assert(o.sweep(false) == false and refreshes() == r, "clean wait sweep is no-op")
	heard["Events.UnitAddedToMap"](2, 21, 40, 40) -- pending without publish yet
	assert(o.sweep(false) == true and refreshes() == r + 1 and observer == 0, "pending unit swept")
	assert(o.sweep(true) == true and refreshes() == r + 2 and observer == 0, "forced sweep bounces once")

	-- Per-turn-owner cap reset: start a fresh turnOwner (seat 2), exhaust cap
	-- (24), then AI turn 4 still refreshes, and sweep(false) cleans up waitCapped.
	heard["GameEvents.PlayerTurnStarted"](2)
	r = refreshes()
	local capBefore = select(7, o.kept())
	for i = 1, 25 do
		units[2][21] = { 40 + i, 40 }
		heard["Events.UnitVisibilityChanged"](2, 21, 2)
		publish()
	end
	assert(refreshes() == r + 24 and select(7, o.kept()) == capBefore + 1, "cap 24 on current turnOwner")
	-- Rollover to AI turn 4 gets fresh cap!
	heard["GameEvents.PlayerTurnStarted"](4)
	units[2][21] = { 80, 40 }
	heard["Events.UnitVisibilityChanged"](2, 21, 2)
	publish()
	assert(refreshes() == r + 25, "AI rollover turn gets fresh refresh budget")
	-- Because waitCapped > 0 from seat 2, sweep(false) performs one final clean bounce.
	assert(o.sweep(false) == true and refreshes() == r + 26 and observer == 0, "capped wait triggers end-of-wait sweep")
	assert(o.sweep(false) == false and refreshes() == r + 26, "second sweep is no-op")
end

print("hotseat_see_through_test: ok")
