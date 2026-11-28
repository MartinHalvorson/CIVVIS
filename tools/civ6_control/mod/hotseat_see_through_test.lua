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
	"/InGame/WorldViewPlotMessages", "/InGame/HotSeatBackground/HotseatBackground" }

-- A game: whose turn, who the engine draws the fog for, where the camera is.
local function load(config)
	local world = { pid = 0, turn = 1, active = { [0] = true }, paused = {}, observer = 0,
		camX = 300, camY = 200, zoom = 0.5, mouseX = 0.5, mouseY = 0.5, edgePan = true,
		hidden = {}, menuQueued = false, noObserver = false }
	local did = { queued = 0, dequeued = 0, logs = {}, menus = 0, hides = {}, sets = {}, gets = 0,
		looks = {}, plots = {}, pans = {}, zooms = {}, drags = {}, glassEvents = {}, text = nil,
		shown = {} }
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
		}
	end
	local gameMenu, endGameMenu = {}, {}
	local leaderScreen = { IsHidden = function() return world.leaderUp ~= true end }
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
		Options = { GetAudioOption = function() return 50 end, SetAudioOption = function() end },
		UserConfiguration = { IsEdgePanEnabled = function() return world.edgePan end },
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
			GetPlotCoordFromWorld = function(wx, wy) return math.floor(wx / 64), math.floor(wy / 64) end,
			GetMapZoom = function() return world.zoom end,
			SetMapZoom = function(zoom, x, y)
				did.zooms[#did.zooms + 1] = { zoom, x, y }
				world.zoom = zoom
			end,
			LookAtPlot = function(x, y) did.plots[#did.plots + 1] = x .. "," .. y end,
			LookAtPosition = function(wx, wy)
				did.looks[#did.looks + 1] = wx .. "," .. wy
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
		}
	end
	for _, name in ipairs({ "LocalPlayerTurnEnd", "LocalPlayerTurnBegin", "LoadScreenClose", "TeamVictory",
			"UserRequestClose", "PlayerDefeat", "LocalPlayerChanged", "UnitSelectionChanged" }) do
		env.Events[name] = event(name)
	end
	for _, name in ipairs({ "PlayerChange_Close", "EndGameMenu_Shown", "EndGameMenu_OneMoreTurn",
			"EndGameMenu_Closed", "PlayerChange_OpenInGameOptionsMenu", "CivvisHotseatStartTurn",
			"CivvisCoverGlass", "CivvisFastAnimations" }) do
		env.LuaEvents[name] = event(name)
	end
	env.ContextPtr = {
		LookUpControl = function(self, path)
			if path == "/InGame/TopOptionsMenu" then return gameMenu end
			if path == "/InGame/EndGameMenu" then return endGameMenu end
			if path == "/InGame/DiplomacyActionView" then return leaderScreen end
			return groups[path]
		end,
		SetShutdown = function(self, f) handlers.shutdown = f end,
		SetHide = function() end,
		SetInputHandler = function(self, f, struct) handlers.input, did.struct = f, struct end,
		SetUpdate = function(self, f) handlers.update = f end,
	}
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
-- The person ends their turn: the engine makes the next seat the observer
-- before the event is raised.
local function personEnds(handlers, world)
	world.observer = 1
	handlers.LocalPlayerTurnEnd()
	world.active[0] = false
end
-- A CIVVIS seat's turn begins: the seat changes (the engine makes it the
-- observer), its hand-over is pressed, its turn begins.
local function seatBegins(handlers, world, pid)
	world.pid, world.active = pid, { [pid] = true }
	world.observer = pid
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
	assert(handlers.LocalPlayerChanged == nil and handlers.UnitSelectionChanged == nil, "no new listener")
	assert(not last(did, "hotseat_cover_armed"):find("see_through", 1, true), "the armed record as it was")
	start(handlers, world)
	personEnds(handlers, world)
	seatBegins(handlers, world, 1)
	for _ = 1, 20 do handlers.update(0.05) end
	assert(cover.up and cover.glass == nil)
	assert(did.gets == 0 and #did.sets == 0, "the observer is never asked for or set")
	assert(#did.hides == 0 and #did.looks == 0 and #did.pans == 0, "nothing hidden, no camera call")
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

	-- They end their turn.
	personEnds(handlers, world)
	local g = cover.glass
	assert(cover.up and g ~= nil and g.seat == 0, "see-through from their end of turn")
	assert(did.shown.Shade == false and did.shown.Backdrop == false, "nothing drawn over the map")
	assert(did.shown.Lines == false and did.shown.Hint == false and did.shown.Glass == true,
		"the bar instead of the middle lines")
	assert(#did.hides == #GROUPS, "every group that was showing is hidden: " .. #did.hides)
	assert(#did.sets == 1 and did.sets[1] == 0 and world.observer == 0, "the fog is theirs again at once")
	assert(last(did, "hotseat_see_through"):find('"on":true', 1, true))
	assert(g.wx == 300 and g.wy == 200, "their camera, where they left it")

	-- The seat changes: the engine makes it the observer, the cover the person.
	seatBegins(handlers, world, 1)
	assert(world.observer == 0 and #did.sets == 2, "set again at the seat change, once")
	handlers.update(0.016)
	assert(did.text:find("CIVVIS is taking its turn: CIVVIS jack 1, turn 1", 1, true)
		and did.text:find("Esc opens the game menu", 1, true), did.text)

	-- The engine moves the camera to the seat's unit: put back on the frame.
	world.camX, world.camY = 1800, 900
	handlers.update(0.016)
	assert(world.camX == 300 and world.camY == 200 and did.looks[#did.looks] == "300,200", "held")
	local looks = #did.looks
	for _ = 1, 30 do handlers.update(0.016) end
	assert(#did.looks == looks, "nothing asked while it is where they left it")
	-- A screen CIVVIS raises shows the HUD again (InGame.lua:161): hidden again.
	world.hidden["/InGame/HUD"] = false
	handlers.update(0.016)
	assert(world.hidden["/InGame/HUD"] == true)
	-- The gameplay side is asked a few times a second, not every frame.
	local gets = did.gets
	for _ = 1, 100 do handlers.update(0.01) end
	assert(did.gets - gets >= 3 and did.gets - gets <= 6, "about four a second: " .. (did.gets - gets))
	world.observer = 1
	for _ = 1, 30 do handlers.update(0.01) end
	assert(world.observer == 0, "and an observer that slipped is put back")

	-- Their hands. An arrow key pans (WorldInput.lua:309), and the point it
	-- reaches is theirs.
	for _ = 1, 20 do handlers.update(0.016) end
	assert(handlers.input(message(KEY.KeyDown, { GetKey = KEYS.VK_RIGHT })) == true)
	assert(did.pans[#did.pans] == "1,0")
	for _ = 1, 10 do
		world.camX = world.camX + 20
		handlers.update(0.016)
	end
	assert(world.camX == 500 and g.wx == 500, "the camera follows their pan")
	handlers.input(message(KEY.KeyDown, { GetKey = KEYS.VK_UP }))
	assert(did.pans[#did.pans] == "1,1", "held keys add up")
	handlers.input(message(KEY.KeyUp, { GetKey = KEYS.VK_UP }))
	handlers.input(message(KEY.KeyUp, { GetKey = KEYS.VK_RIGHT }))
	assert(did.pans[#did.pans] == "0,0", "released: the pan stops")
	world.camX = 2000
	handlers.update(0.016)
	assert(world.camX == 500, "and the point is held again")
	-- Any other key is consumed and moves nothing.
	local pans = #did.pans
	assert(handlers.input(message(KEY.KeyDown, { GetKey = KEYS.D })) == true and #did.pans == pans)
	-- While they pan, a selection by the seat pulls the camera away: their pan
	-- goes on from where it was, at the speed it had.
	handlers.input(message(KEY.KeyDown, { GetKey = KEYS.VK_RIGHT }))
	for _ = 1, 5 do
		world.camX = world.camX + 16
		handlers.update(0.016)
	end
	assert(world.camX == 580 and math.abs(g.vx - 1000) < 1, "speed measured: " .. g.vx)
	handlers.UnitSelectionChanged(1, 65536, 0, 0, 0, true, true)
	world.camX, world.camY = 1800, 900
	handlers.update(0.016)
	assert(math.abs(world.camX - 596) < 0.01 and world.camY == 200, "not the seat's unit: " .. world.camX)
	handlers.UnitSelectionChanged(0, 1, 0, 0, 0, true, true)
	handlers.input(message(KEY.KeyUp, { GetKey = KEYS.VK_RIGHT }))
	for _ = 1, 20 do handlers.update(0.016) end
	-- The wheel zooms (WorldInput.lua:1454-1465).
	handlers.input(message(MOUSE.MouseWheel, { GetWheel = 120 }))
	local z = did.zooms[#did.zooms]
	assert(math.abs(z[1] - (0.5 - 120 / 12000 * 6)) < 1e-9 and z[2] == 0 and z[3] == 0)
	-- A drag moves the map (WorldInput.lua:520-526, :578); no move before the button.
	local held = world.camX
	handlers.input(message(MOUSE.MouseMove))
	assert(#did.drags == 0)
	world.mouseX, world.mouseY = 0.4, 0.6
	handlers.input(message(MOUSE.LButtonDown))
	world.mouseX = 0.3
	handlers.input(message(MOUSE.MouseMove))
	local d = did.drags[1]
	assert(#did.drags == 1 and d[1] == 0.3 and d[2] == 0.6 and d[3] == 400 and d[4] == 600
		and d[5] == held and d[6] == 200, "x, y, the world point grabbed, the focus it began at")
	world.camX = held + 100
	handlers.update(0.016)
	assert(world.camX == held + 100 and g.wx == held + 100, "where the drag put it")
	handlers.input(message(MOUSE.LButtonUp))
	handlers.input(message(MOUSE.MouseMove))
	assert(#did.drags == 1, "the button is up")
	world.mouseX, world.mouseY = 0.5, 0.5
	-- The pointer on the top edge pans up, by the game's own option.
	for _ = 1, 20 do handlers.update(0.016) end
	world.mouseY = 0
	handlers.update(0.016)
	assert(did.pans[#did.pans] == "0,1")
	world.mouseY = 0.5
	handlers.update(0.016)
	assert(did.pans[#did.pans] == "0,0")
	world.edgePan, world.mouseY = false, 0
	pans = #did.pans
	handlers.update(0.016)
	assert(#did.pans == pans, "edge panning off: the top edge does nothing")
	world.edgePan, world.mouseY = true, 0.5
	-- Esc opens the game menu, on its release, as ever; over it their hands are off.
	handlers.input(message(KEY.KeyDown, { GetKey = KEYS.VK_ESCAPE }))
	assert(did.menus == 0)
	handlers.input(message(KEY.KeyDown, { GetKey = KEYS.VK_LEFT }))
	handlers.input(message(KEY.KeyUp, { GetKey = KEYS.VK_ESCAPE }))
	assert(did.menus == 1)
	world.menuQueued = true
	handlers.update(0.016)
	assert(did.pans[#did.pans] == "0,0" and next(g.keys) == nil, "a key held as the menu opened is let go")
	world.menuQueued = false
	handlers.update(0.6)

	-- A leader screen is no popup and cannot be drawn elsewhere: opaque while it is up.
	world.leaderUp = true
	handlers.update(0.016)
	assert(did.shown.Shade == true and did.shown.Backdrop == true and did.shown.Glass == true)
	local zooms = #did.zooms
	handlers.input(message(MOUSE.MouseWheel, { GetWheel = 120 }))
	assert(#did.zooms == zooms, "nothing moves under it")
	world.leaderUp = false
	handlers.update(0.016)
	assert(did.shown.Shade == false and did.shown.Backdrop == false)

	-- The seat ends its turn, the next begins: the fog stays theirs.
	local sets = #did.sets
	world.observer = 2
	handlers.LocalPlayerTurnEnd()
	assert(world.observer == 0 and #did.sets == sets + 1, "set back as the turn ends")
	seatBegins(handlers, world, 2)
	assert(world.observer == 0 and #did.sets == sets + 2 and cover.glass == g, "and at the seat change")
	world.active[2] = false
	handlers.LocalPlayerTurnEnd()

	-- Their turn begins: still their map while the hand-over is pressed, then
	-- everything back as the cover lifts, the camera where their hands left it.
	local view = { g.wx, g.wy }
	world.pid, world.turn, world.active, world.paused = 0, 2, { [0] = true }, { [0] = true }
	world.observer = 0
	handlers.LocalPlayerChanged()
	handlers.LocalPlayerTurnBegin()
	assert(cover.up and cover.glass == g, "see-through until the cover lifts")
	world.camX, world.camY = 64, 64
	handlers.update(0.016)
	assert(world.camX == view[1], "the engine's look at their unit is put back too")
	world.paused[0] = false
	local hides, glassEvents = #did.hides, #did.glassEvents
	did.looks = {}
	handlers.PlayerChange_Close(0)
	assert(not cover.up and cover.glass == nil and did.dequeued == 2)
	assert(did.looks[1] == view[1] .. "," .. view[2] and #did.plots == 0, "the exact point, not its plot")
	assert(last(did, "hotseat_view"):find('"camera":"held"', 1, true))
	assert(#did.hides - hides == #GROUPS, "every group it hid is shown again")
	for _, path in ipairs(GROUPS) do assert(world.hidden[path] == false, path) end
	assert(did.shown.Shade == true and did.shown.Backdrop == true and did.shown.Lines == true
		and did.shown.Hint == true and did.shown.Glass == false, "the opaque cover's own again")
	assert(#did.glassEvents == glassEvents + 1 and did.glassEvents[#did.glassEvents] == "false",
		"the screens drawn out of sight are told")
	assert(did.pans[#did.pans] == "0,0")
	local record = last(did, "hotseat_see_through")
	assert(record:find('"on":false', 1, true) and record:find('"reason":"person_start"', 1, true)
		and record:find('"moved":true', 1, true) and record:find('"wheel":1', 1, true)
		and record:find('"drags":1', 1, true) and record:find('"pans":4', 1, true), record)
	assert(#did.sets == sets + 2, "their own turn: the engine's observer is theirs already")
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
	for _, path in ipairs(GROUPS) do assert(world.hidden[path] == false, path) end
	assert(did.shown.Glass == false and did.shown.Shade == true)
	-- The next seat's turn is covered again, opaque: nobody's view is known.
	world.active[1] = false
	handlers.LocalPlayerTurnEnd()
	seatBegins(handlers, world, 2)
	assert(cover.up and cover.glass == nil and did.shown.Shade == true)
end
-- A wait joined part-way (a game loaded on a CIVVIS seat's turn) is opaque.
do
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true }))
	world.pid, world.active = 1, { [1] = true }
	handlers.LoadScreenClose()
	handlers.LocalPlayerTurnBegin()
	assert(cover.up and cover.glass == nil and did.shown.Shade == nil)
end
-- The context goes away see-through: everything is put back.
do
	local cover, world, did, handlers = load(config({ HotseatSeeThrough = true }))
	start(handlers, world)
	personEnds(handlers, world)
	handlers.shutdown()
	assert(cover.glass == nil and did.shown.Glass == false)
	for _, path in ipairs(GROUPS) do assert(world.hidden[path] == false, path) end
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

print("hotseat_see_through_test: ok")
