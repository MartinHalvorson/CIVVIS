-- CivvisFrontLobby.lua is appended to a copy of the shipped MainMenu.lua in the
-- person-facing install (tools/civ6_control/install.py `front_menu`). It must:
--   1. on a launch that follows the install, open the Hot Seat setup page at
--      the first show of the main menu, once, after the shipped OnShow ran;
--   2. when the staging room is raised, turn the game's AI rows among `Seats`
--      into hot seat Humans named CIVVIS, and touch no other row;
--   3. do nothing at all on a later launch (a mod left behind), with no clock,
--      with no settings, or in a game that is not hot seat;
--   4. never raise: not at load, not from the show handler it installs beyond
--      what the shipped OnShow raises, and not from the staging room listener;
--   5. in a quick game (`Quick`), appended to the setup page's and the staging
--      room's scripts too (`Role`), press Confirm Settings and Start Game for
--      the player: each once, only when the button could be pressed by hand,
--      only in the chain this launch's menu began, and say what it left.
-- Run: lua5.1 tools/civ6_control/mod/front_lobby_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local handle = assert(io.open(here .. "/CivvisFrontLobby.lua", "r"))
local source = handle:read("*a")
handle:close()

local failures = 0
local function check(ok, what)
	if not ok then
		failures = failures + 1
		print("FAIL: " .. what)
	end
end

local AI, HUMAN, CLOSED, OPEN = 3, 2, 1, 0

-- One front end: the globals the shipped menu script and the engine give.
local function world(opts)
	local w = { calls = {}, lines = {}, rows = {}, raised = {}, records = {}, bus = {}, hidden = true }
	local function note(name) w.calls[#w.calls + 1] = name end
	for id, status in pairs(opts.rows or {}) do
		local row = { status = status, name = "", values = {} }
		w.rows[id] = row
		row.config = {
			SetValue = function(_, key, value) row.values[key] = value end,
			GetSlotStatus = function() return row.status end,
			SetSlotStatus = function(_, s) row.status = s end,
			SetMajorCiv = function() row.major = true end,
			SetHotseatName = function(_, n) row.name = n end,
		}
	end
	local configs = setmetatable({}, { __index = function(_, id)
		return w.rows[id] and w.rows[id].config or nil
	end })
	local maxState = opts.map_state or { max_majors = 6, hidden_players = 0, participating = nil }
	local env = {
		tostring = tostring, tonumber = tonumber, type = type, pcall = pcall, error = error,
		ipairs = ipairs, pairs = pairs, table = table, string = string,
		print = function(text) w.lines[#w.lines + 1] = tostring(text) end,
		CivvisFrontLobbyConfig = opts.config,
		SlotStatus = { SS_OPEN = OPEN, SS_COMPUTER = AI, SS_TAKEN = HUMAN, SS_CLOSED = CLOSED },
		PlayerConfigurations = configs,
		MapConfiguration = {
			GetMaxMajorPlayers = function() return maxState.max_majors end,
			SetMaxMajorPlayers = function(n)
				maxState.max_majors = n
				note("SetMaxMajorPlayers:" .. tostring(n))
			end,
		},
		GameConfiguration = {
			IsHotseat = function() return opts.hotseat ~= false end,
			GetValue = function(key) return (opts.values or {})[key] end,
			SetValue = function(key, value)
				note("config:" .. key .. "=" .. tostring(value))
				if opts.values then opts.values[key] = value end
			end,
			GetHiddenPlayerCount = function() return maxState.hidden_players or 0 end,
			SetParticipatingPlayerCount = function(n)
				maxState.participating = n
				note("SetParticipatingPlayerCount:" .. tostring(n))
			end,
			GetParticipatingPlayerIDs = function()
				local ids = {}
				for id in pairs(w.rows) do ids[#ids + 1] = id end
				table.sort(ids)
				return ids
			end,
		},
		Network = {
			BroadcastPlayerInfo = function(id) w.raised[#w.raised + 1] = id end,
			BroadcastGameConfig = function() note("BroadcastGameConfig") end,
		},
		DB = { MakeHash = function(text) return "#" .. text end },
		g_GameParameters = opts.parameters,
		GameSetup_RefreshParameters = function() note("GameSetup_RefreshParameters") end,
		ContextPtr = {
			SetShowHandler = function(_, fn) w.show = fn end,
			SetUpdate = function(_, fn)
				if opts.no_update then error("no update") end
				w.update = fn
			end,
			ClearUpdate = function() w.update = nil end,
			SetInputHandler = function(_, fn, all) w.input, w.input_all = fn, all end,
			IsHidden = function() return w.hidden end,
		},
		-- One front end's events: every script's copy of the hook hears them
		-- (`opts.bus`, shared by the worlds of one launch).
		LuaEvents = setmetatable({}, { __index = function(_, name)
			local bus = opts.bus or w.bus
			bus[name] = bus[name] or {}
			local listeners = bus[name]
			return setmetatable({ Add = function(fn)
				listeners[#listeners + 1] = fn
				if name == "JoiningRoom_ShowStagingRoom" then w.staging = fn end
			end }, { __call = function(_, ...)
				for _, fn in ipairs(listeners) do fn(...) end
			end })
		end }),
		Controls = opts.controls or {},
		KeyEvents = { KeyDown = 256, KeyUp = 257 },
		MouseEvents = { MouseMove = 512, LButtonDown = 513, LButtonUp = 514, RButtonDown = 516 },
		-- The one channel that reaches a file on this build: each record is held
		-- until the next is logged, so `written` is what a reader could see.
		Automation = { Log = function(text)
			if opts.automation_raises then error("no automation") end
			w.records[#w.records + 1] = text
		end },
		OnShow = function() note("OnShow") end,
		OnHotSeat = function()
			note("OnHotSeat")
			if opts.hotseat_raises then error("no host game page") end
		end,
	}
	if opts.clock ~= false then
		env.os = { time = function() return opts.now end }
	end
	if opts.no_hotseat_function then env.OnHotSeat = nil end
	local role = type(opts.config) == "table" and opts.config.Role or nil
	if role ~= nil then env.OnHotSeat = nil end
	if role == "setup" and not opts.no_handler then
		env.OnConfirmClick = function()
			note("OnConfirmClick")
			if opts.parameters then
				-- What the press reads: the page's settings at that moment.
				local p = opts.parameters.Parameters
				w.confirmed_with = {}
				for pid, parameter in pairs(p) do
					local value = parameter.Value
					w.confirmed_with[pid] = type(value) == "table" and value.Value or value
				end
			end
			if opts.press_raises then error("no session") end
		end
	end
	if role == "room" and not opts.no_handler then
		env.OnReadyButton = function()
			note("OnReadyButton")
			if opts.player_parameters then
				local p = opts.player_parameters.Parameters
				w.launched_with = {}
				for pid, parameter in pairs(p) do
					local value = parameter.Value
					w.launched_with[pid] = type(value) == "table" and value.Value or value
				end
			end
		end
	end
	if role == "room" and opts.player_parameters then
		if opts.create_player_parameters then
			env.GetPlayerParameters = function() return nil end
			env.CreatePlayerParameters = function(id)
				note("CreatePlayerParameters:" .. tostring(id))
				return id == 0 and opts.player_parameters or nil
			end
		else
			env.GetPlayerParameters = function(id)
				return id == 0 and opts.player_parameters or nil
			end
		end
	end
	-- The shipped input handlers, each in its own script's shape.
	if role == "setup" then
		env.OnInputHandler = function(message, a, b)
			note("input:" .. tostring(message) .. ":" .. tostring(a) .. ":" .. tostring(b))
			return true
		end
	elseif role == "room" then
		env.OnInputHandler = function(input)
			note("input:" .. tostring(input:GetMessageType()))
			return false
		end
	end
	if opts.no_input_handler then env.OnInputHandler = nil end
	if opts.no_automation then env.Automation = nil end
	w.env = env
	local chunk = assert(loadstring((opts.above or "") .. source, "CivvisFrontLobby.lua"))
	setfenv(chunk, env)
	w.loaded, w.load_error = pcall(chunk)
	return w
end

local function said(w, text)
	for _, line in ipairs(w.lines) do
		if line:find(text, 1, true) then return true end
	end
	return false
end
local function count(w, name)
	local n = 0
	for _, call in ipairs(w.calls) do if call == name then n = n + 1 end end
	return n
end

-- What has reached the file: every Automation record but the last, which the
-- game still holds.
local function written(w, text)
	for i = 1, #w.records - 1 do
		if w.records[i]:find(text, 1, true) then return true end
	end
	return false
end

local CONFIG = { ArmedAt = 1000, WindowSeconds = 1200, Seats = { 1, 2, 3, 4, 5 } }

-- 1 and 2: a launch that follows the install.
do
	local w = world({ config = CONFIG, now = 1090,
		rows = { [0] = HUMAN, [1] = AI, [2] = AI, [3] = CLOSED, [4] = HUMAN, [6] = AI } })
	check(w.loaded, "loads without raising: " .. tostring(w.load_error))
	check(said(w, "loaded ok=true fresh=true armed=1000 "), "says it loaded on a fresh install, and which")
	check(written(w, "CIVVIS_FRONT_LOBBY loaded ok=true fresh=true armed=1000 "),
		"and that line is in the file at once, not held for the next one")
	check(type(w.show) == "function" and type(w.staging) == "function", "installs both handlers")
	check(#w.calls == 0, "does nothing before the menu shows")
	w.show()
	check(w.calls[1] == "OnShow" and w.calls[2] == "OnHotSeat" and #w.calls == 2,
		"first show: the shipped OnShow, then Hot Seat")
	check(said(w, "page ok=true"), "says the page was opened")
	check(written(w, "CIVVIS_FRONT_LOBBY page ok=true"), "in the file the window reads, at once")
	w.show()
	w.show()
	check(count(w, "OnShow") == 3 and count(w, "OnHotSeat") == 1,
		"later shows are the shipped OnShow alone (backing out stays out)")
	w.staging()
	check(w.rows[1].status == HUMAN and w.rows[2].status == HUMAN, "AI rows among Seats become Human")
	check(w.rows[1].name == "CIVVIS 1" and w.rows[2].name == "CIVVIS 2", "and are named CIVVIS n")
	check(w.rows[1].major and w.rows[2].major, "and are major civs")
	check(#w.raised == 2 and w.raised[1] == 1 and w.raised[2] == 2, "each change is broadcast once")
	check(w.rows[0].status == HUMAN and w.rows[0].name == "", "the player's own row is not touched")
	check(w.rows[3].status == CLOSED and w.rows[3].name == "", "a closed row stays closed")
	check(w.rows[4].name == "", "a row that is already Human keeps its name")
	check(w.rows[6].status == AI, "a row outside Seats stays the game's AI")
	check(said(w, "seats ok=true seated=2"), "says how many it seated")
	check(written(w, "CIVVIS_FRONT_LOBBY seats ok=true seated=2"), "in the file, at once")
	for _, record in ipairs(w.records) do
		check(record:sub(-1) == "\n", "every record ends its line: " .. record)
	end
	-- A row the player switched back to AI is taken again only if the room is
	-- raised again (a new Confirm Settings), never behind their back.
	w.rows[2].status = AI
	check(#w.raised == 2, "nothing more happens until the room is raised again")
end

-- As installed: below the shipped script's last statement and the settings
-- line install.py writes (tools/test_civ6_hotseat_manual_lobby.py holds that
-- line to this shape). The join must parse and the settings must be read.
do
	local w = world({ now = 1000, rows = { [0] = HUMAN, [1] = AI, [2] = AI, [3] = AI },
		above = "Initialize();\r\n\n\nCivvisFrontLobbyConfig = { ArmedAt = 1000, "
			.. "WindowSeconds = 1200, Seats = { 1, 2 } };\n" })
	check(not w.loaded and tostring(w.load_error):find("Initialize"),
		"the test's own menu has no Initialize: the chunk above the hook really ran")
end
do
	local above = "Initialize();\r\n\n\nCivvisFrontLobbyConfig = { ArmedAt = 1000, "
		.. "WindowSeconds = 1200, Seats = { 1, 2 } };\n"
	local w = world({ now = 1000, rows = { [0] = HUMAN, [1] = AI, [2] = AI, [3] = AI },
		above = "local function Initialize() end\n" .. above })
	check(w.loaded, "the installed join parses and loads: " .. tostring(w.load_error))
	w.show()
	w.staging()
	check(count(w, "OnHotSeat") == 1, "and opens Hot Seat from the settings line")
	check(w.rows[1].status == HUMAN and w.rows[2].status == HUMAN and w.rows[3].status == AI,
		"and seats exactly the rows the settings line names")
end

-- One opponent is just "CIVVIS".
do
	local w = world({ config = CONFIG, now = 1000, rows = { [0] = HUMAN, [1] = AI } })
	w.show()
	w.staging()
	check(w.rows[1].name == "CIVVIS", "a single opponent is named CIVVIS")
end

-- 3: a mod left behind, launched later.
do
	local w = world({ config = CONFIG, now = 1000 + 1201, rows = { [0] = HUMAN, [1] = AI } })
	check(w.loaded and said(w, "fresh=false"), "loads, and says it is not fresh")
	w.show()
	w.show()
	check(count(w, "OnShow") == 2 and count(w, "OnHotSeat") == 0, "a stale install never opens Hot Seat")
	w.staging()
	check(w.rows[1].status == AI and #w.raised == 0, "and seats nobody")
end
-- A clock far behind the install (a restored backup) is stale too.
do
	local w = world({ config = CONFIG, now = 1000 - 121, rows = { [1] = AI } })
	w.show()
	w.staging()
	check(count(w, "OnHotSeat") == 0 and w.rows[1].status == AI, "an install from the future is left alone")
end
-- No clock, no settings.
for _, opts in ipairs({
	{ config = CONFIG, now = 1000, clock = false, rows = { [1] = AI } },
	{ config = nil, now = 1000, rows = { [1] = AI } },
	{ config = { Seats = { 1 } }, now = 1000, rows = { [1] = AI } },
	{ config = "nonsense", now = 1000, rows = { [1] = AI } },
}) do
	local w = world(opts)
	check(w.loaded, "loads with no clock or settings: " .. tostring(w.load_error))
	if w.show then w.show() end
	if w.staging then w.staging() end
	check(count(w, "OnHotSeat") == 0 and w.rows[1].status == AI, "with no clock or settings nothing is done")
end
-- A hot seat page the player did not get from us but a fresh install: a game
-- that is not hot seat is never touched.
do
	local w = world({ config = CONFIG, now = 1000, hotseat = false, rows = { [1] = AI } })
	w.show()
	w.staging()
	check(w.rows[1].status == AI and #w.raised == 0, "a game that is not hot seat keeps its rows")
	check(said(w, "not a hot seat game"), "and says why")
end

-- 4: nothing raises.
do
	local w = world({ config = CONFIG, now = 1000, hotseat_raises = true, rows = { [1] = AI } })
	local ok = pcall(w.show)
	check(ok and said(w, "page ok=false"), "a failing Hot Seat press is reported, not raised")
	check(pcall(w.show) and count(w, "OnHotSeat") == 1, "and is not tried again")
end
do
	local w = world({ config = CONFIG, now = 1000, no_hotseat_function = true, rows = { [1] = AI } })
	check(w.loaded and said(w, "loaded ok=false"), "a menu script without OnHotSeat loads and says so")
	check(w.show == nil and w.staging == nil, "and installs nothing")
end
do
	-- A row whose config raises: the listener reports it and the menu lives on.
	local w = world({ config = CONFIG, now = 1000, rows = { [1] = AI } })
	w.rows[1].config.SetSlotStatus = function() error("engine said no") end
	w.show()
	check(pcall(w.staging) and said(w, "seats ok=false"), "a failing seat change is reported, not raised")
end

-- No Automation, or one that raises: everything still happens, silently.
for _, opts in ipairs({
	{ config = CONFIG, now = 1000, no_automation = true, rows = { [0] = HUMAN, [1] = AI } },
	{ config = CONFIG, now = 1000, automation_raises = true, rows = { [0] = HUMAN, [1] = AI } },
}) do
	local w = world(opts)
	check(w.loaded, "loads with no way to report: " .. tostring(w.load_error))
	check(pcall(w.show) and count(w, "OnHotSeat") == 1, "still opens the page")
	check(pcall(w.staging) and w.rows[1].name == "CIVVIS", "still seats the row")
end

-- The seat picker's rows (`Seats`) named for their agents (`Names`); a row it
-- left to Civ VI's AI stays the game's, and a row with no name gets the hook's.
do
	local w = world({ config = { ArmedAt = 1000, WindowSeconds = 1200, Seats = { 1, 2, 4 },
			Names = { [1] = "CIVVIS LeapOfFaith 1", [4] = "CIVVIS LeapOfFaith 2" } },
		now = 1000, rows = { [0] = HUMAN, [1] = AI, [2] = AI, [3] = AI, [4] = AI } })
	w.show()
	w.staging()
	check(w.rows[1].name == "CIVVIS LeapOfFaith 1" and w.rows[4].name == "CIVVIS LeapOfFaith 2",
		"each picked row is named for its agent")
	check(w.rows[2].status ~= AI and w.rows[2].name == "CIVVIS 2", "a picked row with no name: the hook's own")
	check(w.rows[3].status == AI and w.rows[3].name == "", "a row left to Civ VI stays its AI")
end

-- 5: the quick game. One launch: the three scripts' copies on one event bus.
local function button(state)
	return { IsHidden = function() return state.hidden == true end,
		IsDisabled = function() return state.disabled == true end }
end
local function launch(over)
	over = over or {}
	local l = { bus = {}, confirm = {}, ready = {} }
	local function config(role)
		local c = { ArmedAt = over.armed or 1000, WindowSeconds = 1200, Seats = { 1, 2 },
			Quick = over.quick ~= false or nil, Role = role, Table = over.table, Modes = over.modes }
		return c
	end
	local rows = over.rows or { [0] = HUMAN, [1] = AI, [2] = AI, [3] = AI }
	local now = over.now or 1010
	l.menu = world({ config = config(nil), now = now, bus = l.bus, rows = rows,
		hotseat_raises = over.hotseat_raises, values = over.values })
	l.setup = world({ config = config("setup"), now = now, bus = l.bus, rows = rows,
		controls = { ConfirmButton = button(l.confirm) }, press_raises = over.press_raises,
		no_update = over.no_update, parameters = over.parameters, values = over.values })
	l.room = world({ config = config("room"), now = now, bus = l.bus, rows = rows,
		controls = { ReadyButton = button(l.ready) },
		player_parameters = over.player_parameters,
		create_player_parameters = over.create_player_parameters })
	return l
end
local function raise(w)
	w.hidden = false
	w.show()
end
local function ticks(w, seconds)
	local left = seconds
	while left > 0 and w.update do
		w.update(0.25)
		left = left - 0.25
	end
end

do
	local l = launch()
	check(l.menu.loaded and l.setup.loaded and l.room.loaded, "all three copies load")
	check(said(l.setup, "role=setup quick") and said(l.room, "role=room quick")
		and said(l.menu, " quick") and not said(l.menu, "role="),
		"each says which script it is in, and that the game is quick")
	check(l.setup.update == nil and l.room.update == nil, "nothing waits before the menu shows")
	raise(l.menu)
	check(count(l.menu, "OnHotSeat") == 1, "the menu opens the page")
	check(l.setup.update == nil, "the setup page is not up yet: nothing is counted")
	raise(l.setup)
	check(count(l.setup, "OnShow") == 1 and l.setup.update ~= nil, "its shipped OnShow ran, and the wait began")
	ticks(l.setup, 0.75)
	check(count(l.setup, "OnConfirmClick") == 0, "not pressed in the page's first second")
	ticks(l.setup, 2.5)
	check(count(l.setup, "OnConfirmClick") == 0 and l.setup.update ~= nil,
		"nor before the page has been up, as it will be confirmed, long enough to read")
	ticks(l.setup, 0.5)
	check(count(l.setup, "OnConfirmClick") == 1 and l.setup.update == nil,
		"then Confirm Settings is pressed, once, and the wait ends")
	check(written(l.setup, "CIVVIS_FRONT_LOBBY confirm ok=true"), "and said, in the file")
	l.menu.staging()
	check(l.menu.rows[1].status == HUMAN and l.menu.rows[2].status == HUMAN, "the rows are seated")
	check(l.room.update == nil, "the staging room is not up yet")
	l.ready.disabled = true
	raise(l.room)
	ticks(l.room, 3)
	check(count(l.room, "OnReadyButton") == 0 and l.room.update ~= nil,
		"Start Game is not pressed while a person could not press it")
	l.ready.disabled = false
	ticks(l.room, 2.5)
	check(count(l.room, "OnReadyButton") == 0 and l.room.update ~= nil,
		"nor before the rows have been up long enough to read")
	ticks(l.room, 0.25)
	check(count(l.room, "OnReadyButton") == 1 and l.room.update == nil, "then it is, once")
	check(written(l.room, "CIVVIS_FRONT_LOBBY start ok=true"), "and said")
	-- The same screens again, by the player's hand: theirs.
	raise(l.setup)
	ticks(l.setup, 6)
	l.menu.staging()
	raise(l.room)
	ticks(l.room, 6)
	check(count(l.setup, "OnConfirmClick") == 1 and count(l.room, "OnReadyButton") == 1,
		"a page the player opens again is not pressed for them")
end
-- Frames that take seconds (a slow computer, still loading) draw the page once
-- each: they do not use up the time a person has to read it.
do
	local l = launch()
	raise(l.menu)
	raise(l.setup)
	for _ = 1, 5 do l.setup.update(6) end
	check(count(l.setup, "OnConfirmClick") == 0, "five long frames are not yet a page that could be read")
	l.setup.update(6)
	check(count(l.setup, "OnConfirmClick") == 1, "the sixth is")
end
-- The room already up when the word comes: the wait starts at the word.
do
	local l = launch()
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 6)
	l.room.hidden = false
	l.menu.staging()
	check(l.room.update ~= nil, "a staging room that is already up starts counting at once")
	ticks(l.room, 6)
	check(count(l.room, "OnReadyButton") == 1, "and Start Game is pressed")
end
-- Not a quick game: the two extra copies do nothing, the menu says no word.
do
	local l = launch({ quick = false })
	check(l.setup.loaded and l.setup.show == nil and l.room.show == nil,
		"without Quick the setup and room copies install nothing")
	raise(l.menu)
	l.menu.staging()
	check(count(l.menu, "OnHotSeat") == 1 and l.menu.rows[1].status == HUMAN,
		"and the menu does what it always did")
	check(next(l.bus.CivvisFrontLobby_Quick or {}) == nil, "nobody listens for a quick game")
end
-- The player confirmed by hand (the hook did not): Start Game is theirs.
do
	local l = launch()
	raise(l.menu)
	l.menu.staging()
	raise(l.room)
	ticks(l.room, 6)
	check(count(l.room, "OnReadyButton") == 0, "settings the player confirmed are started by the player")
end
-- A row that could not be seated: the room is left to the player, and said.
do
	local l = launch({ rows = { [0] = HUMAN, [1] = AI, [2] = CLOSED } })
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 6)
	l.menu.staging()
	raise(l.room)
	ticks(l.room, 6)
	check(count(l.room, "OnReadyButton") == 0 and said(l.menu, "start declined"),
		"with a CIVVIS row missing, Start Game is left and that is said")
end
-- Confirm Settings never becomes available: said, and the rest is the player's.
do
	local l = launch()
	l.confirm.disabled = true
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 9)
	check(count(l.setup, "OnConfirmClick") == 0 and l.setup.update == nil
		and said(l.setup, "confirm declined"), "a Confirm that cannot be pressed is given up, and said")
	l.confirm.disabled = false
	l.menu.staging()
	raise(l.room)
	ticks(l.room, 6)
	check(count(l.room, "OnReadyButton") == 0, "and Start Game is then the player's too")
end
-- A press that raises, a page that did not open, no update handler: said, never raised.
do
	local l = launch({ press_raises = true })
	raise(l.menu)
	raise(l.setup)
	check(pcall(ticks, l.setup, 6) and said(l.setup, "confirm ok=false"), "a failing Confirm is reported")
	l.menu.staging()
	raise(l.room)
	ticks(l.room, 6)
	check(count(l.room, "OnReadyButton") == 0, "and nothing is started after it")
end
do
	local l = launch({ hotseat_raises = true })
	check(pcall(raise, l.menu), "a failing Hot Seat press does not raise")
	raise(l.setup)
	ticks(l.setup, 6)
	check(count(l.setup, "OnConfirmClick") == 0, "a page the hook could not open is not confirmed")
end
do
	local l = launch({ no_update = true })
	raise(l.menu)
	check(pcall(raise, l.setup) and said(l.setup, "confirm declined"), "no update handler: declined, not raised")
end
-- A player at the screen is not raced: a key or a mouse button while a press
-- is waiting ends the chain, and the shipped handler still gets the message.
local function struct(kind) return { GetMessageType = function() return kind end } end
do
	local l = launch()
	check(l.setup.input_all == nil and l.room.input_all == true,
		"each input handler is registered the way its own script registers it")
	raise(l.menu)
	check(l.setup.input(257, 27, 0) == true and count(l.setup, "input:257:27:0") == 1
		and not said(l.setup, "declined"), "a key before the wait: the shipped handler's, and nothing ends")
	raise(l.setup)
	ticks(l.setup, 6)
	l.menu.staging()
	raise(l.room)
	ticks(l.room, 0.5)
	check(l.room.input(struct(512)) == false and l.room.update ~= nil,
		"the mouse moving over the room ends nothing")
	check(l.room.input(struct(513)) == false and count(l.room, "input:513") == 1,
		"a mouse button reaches the shipped handler, and its answer is returned")
	check(l.room.update == nil and said(l.room, "start declined: the player is at the screen"),
		"and the wait ends: Start Game is the player's")
	ticks(l.room, 5)
	check(count(l.room, "OnReadyButton") == 0, "it is not pressed afterwards")
	l.room.input(struct(513))
	check(count(l.room, "input:513") == 2, "later input is the shipped handler's alone")
end
do
	local l = launch()
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 0.5)
	l.setup.input(256, 13, 0)
	check(l.setup.update == nil and said(l.setup, "confirm declined: the player is at the screen"),
		"a key on the setup page during the wait: Confirm Settings is the player's")
	ticks(l.setup, 6)
	l.menu.staging()
	raise(l.room)
	ticks(l.room, 6)
	check(count(l.setup, "OnConfirmClick") == 0 and count(l.room, "OnReadyButton") == 0,
		"and nothing is pressed after it")
end
-- A script with no input handler of that name: the chain still runs.
do
	local w = world({ config = { ArmedAt = 1000, WindowSeconds = 1200, Seats = { 1 }, Quick = true,
		Role = "setup" }, now = 1000, no_input_handler = true })
	check(w.loaded and said(w, "loaded ok=true") and w.input == nil and w.show ~= nil,
		"without a shipped input handler nothing is registered, and the page is still hooked")
end

-- A mod left behind: nothing is pressed, whatever word is on the bus.
do
	local l = launch({ now = 1000 + 1201 })
	raise(l.menu)
	check(count(l.menu, "OnHotSeat") == 0, "a stale quick install opens nothing")
	for _, fn in ipairs(l.bus.CivvisFrontLobby_Quick) do fn("confirm", 1000) end
	raise(l.setup)
	ticks(l.setup, 6)
	check(count(l.setup, "OnConfirmClick") == 0, "and confirms nothing, even told to")
end
-- Another install's word is not this one's.
do
	local l = launch()
	raise(l.setup)
	for _, fn in ipairs(l.bus.CivvisFrontLobby_Quick) do fn("confirm", 999) end
	ticks(l.setup, 6)
	check(count(l.setup, "OnConfirmClick") == 0, "a word from another install is ignored")
end
-- A script that is not the one these lines were written against.
do
	local w = world({ config = { ArmedAt = 1000, WindowSeconds = 1200, Seats = { 1 }, Quick = true,
		Role = "setup" }, now = 1000, no_handler = true })
	check(w.loaded and said(w, "loaded ok=false") and said(w, "role=setup") and w.show == nil,
		"a setup script without its handler loads, says so, and installs nothing")
end

-- 6: the quick game's table (`Table`): our single-player game, not Civ VI's
-- own Hot Seat defaults. The setup page's parameters as the shipped
-- SetupParameters holds them: a single value is a {Value} entry, a game mode a
-- boolean.
local function page(over)
	over = over or {}
	local P = { Parameters = {}, order = {} }
	local function entry(value) return { Value = value } end
	local function single(pid, id, now, offered)
		local values = {}
		for _, value in ipairs(offered) do values[#values + 1] = entry(value) end
		P.Parameters[pid] = { ParameterId = pid, ConfigurationId = id, Value = entry(now), Values = values }
	end
	single("Map", "MAP_SCRIPT", "Pangaea.lua", { "Pangaea.lua", "Continents.lua", "Fractal.lua" })
	single("MapSize", "MAP_SIZE", "MAPSIZE_SMALL", over.sizes or { "MAPSIZE_TINY", "MAPSIZE_SMALL" })
	-- Hot Seat's own start position default is Balanced (1); single player's
	-- is Standard (2). `over.starts` gives the values as the text a typeless
	-- column may hand back.
	local starts = over.starts or { 1, 2, 3 }
	single("StartPosition", "start", starts[1], starts)
	single("GameSpeeds", "GAME_SPEED_TYPE", "GAMESPEED_ONLINE", { "GAMESPEED_ONLINE", "GAMESPEED_QUICK" })
	P.Parameters.GameMode_Heroes = { ParameterId = "GameMode_Heroes", ConfigurationId = "GAMEMODE_HEROES", Value = true }
	P.Parameters.GameMode_Random = { ParameterId = "GameMode_Random", ConfigurationId = "GAMEMODE_RANDOM", Value = 1 }
	P.Parameters.GameMode_Monopolies = { ParameterId = "GameMode_Monopolies", ConfigurationId = "GAMEMODE_MONOPOLIES", Value = false }
	function P:SetParameterValue(parameter, value)
		self.order[#self.order + 1] = parameter.ParameterId
		if over.refuse == parameter.ParameterId then return end
		parameter.Value = value
	end
	return P
end
local TABLE = { Map = "Continents.lua", MapSize = "MAPSIZE_SMALL", StartPosition = 2,
	GameSpeed = "GAMESPEED_ONLINE", Difficulty = "DIFFICULTY_DEITY", ModesOff = true }
local MODES = { "GAMEMODE_APOCALYPSE", "GAMEMODE_HEROES", "GAMEMODE_RANDOM" }
do
	local P = page()
	local values = { GAMEMODE_APOCALYPSE = 1, GAMEMODE_HEROES = true, GAMEMODE_RANDOM = 1 }
	local l = launch({ table = TABLE, modes = MODES, parameters = P, values = values,
		rows = { [0] = HUMAN, [1] = AI, [2] = AI, [3] = AI, [4] = CLOSED } })
	check(said(l.setup, "role=setup quick table"), "the setup copy says it carries the table")
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 0.75)
	check(#P.order == 0, "nothing is set in the page's first second")
	ticks(l.setup, 0.5)
	check(#P.order == 4 and count(l.setup, "OnConfirmClick") == 0,
		"then the table is set, and the page stays up with it before it is confirmed")
	ticks(l.setup, 2.5)
	check(count(l.setup, "OnConfirmClick") == 1, "Confirm Settings is still pressed")
	local with = l.setup.confirmed_with or {}
	check(with.Map == "Continents.lua" and with.MapSize == "MAPSIZE_SMALL"
		and with.StartPosition == 2 and with.GameSpeeds == "GAMESPEED_ONLINE",
		"the press confirms our table: Continents, Small, Standard starts, Online")
	check(with.GameMode_Heroes == false and with.GameMode_Random == false
		and with.GameMode_Monopolies == false, "with every game mode on the page off")
	check(P.order[1] == "Map" and P.order[2] == "StartPosition" and P.order[3] == "GameMode_Random"
		and P.order[4] == "GameMode_Heroes" and #P.order == 4,
		"only what differs is set, the start position after the map, Random before the modes it hides: "
		.. table.concat(P.order, ","))
	check(values.GAMEMODE_APOCALYPSE == false and values.GAMEMODE_HEROES == true,
		"a mode the page does not list is switched off in the configuration")
	check(count(l.setup, "GameSetup_RefreshParameters") == 1, "and the page refreshed for it")
	check(said(l.setup, "table ok=true Map=set MapSize=kept StartPosition=set GameSpeeds=kept modes=off(2+1)"),
		"what was set is said")
	check(written(l.setup, "CIVVIS_FRONT_LOBBY table ok=true"), "in the file")
	l.menu.staging()
	local rows = l.menu.rows
	check(rows[0].values.HANDICAP_TYPE_ID == "#DIFFICULTY_DEITY"
		and rows[1].values.HANDICAP_TYPE_ID == "#DIFFICULTY_DEITY"
		and rows[3].values.HANDICAP_TYPE_ID == "#DIFFICULTY_DEITY"
		and rows[4].values.HANDICAP_TYPE_ID == nil,
		"every row that plays is at Deity, the person's and Civ VI's AI's too; a closed row is not touched")
	check(said(l.menu, "difficulty ok=true DIFFICULTY_DEITY rows 0,1,2,3"), "and said")
	check(values.CIVVIS_QUICK_TABLE == "DIFFICULTY_DEITY",
		"and the game is stamped as the quick game's table (the AI bonuses read it)")
	l.menu.staging()
	check(count(l.menu, "OnHotSeat") == 1, "the menu still opened the page once")
end
-- A value the page does not offer, or will not take: left, said, and the game
-- still goes on.
do
	local P = page({ sizes = { "MAPSIZE_TINY" }, refuse = "Map" })
	P.Parameters.MapSize.Value = { Value = "MAPSIZE_TINY" }
	local l = launch({ table = TABLE, parameters = P, values = {} })
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 6)
	check(count(l.setup, "OnConfirmClick") == 1, "Confirm Settings is pressed anyway")
	check(said(l.setup, "Map=refused:Pangaea.lua") and said(l.setup, "MapSize=not-offered:MAPSIZE_TINY"),
		"and what could not be set is said")
end
-- The start position's values read back as text: Standard is still found.
do
	local P = page({ starts = { "1", "2", "3" } })
	local l = launch({ table = TABLE, parameters = P, values = {} })
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 6)
	check(said(l.setup, "StartPosition=set") and (l.setup.confirmed_with or {}).StartPosition == "2",
		"a start position held as the text \"2\" is chosen as our 2")
	P.Parameters.StartPosition.Value = { Value = "2" }
	local again = launch({ table = TABLE, parameters = P, values = {} })
	raise(again.menu)
	raise(again.setup)
	ticks(again.setup, 6)
	check(said(again.setup, "StartPosition=kept"), "and one already at \"2\" is kept")
end
-- A page with no setup parameters: said, and still confirmed.
do
	local l = launch({ table = TABLE })
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 6)
	check(count(l.setup, "OnConfirmClick") == 1 and said(l.setup, "table ok=true no setup parameters"),
		"no parameters: said, and Confirm Settings still pressed")
end
-- The player at the setup page before the press: their settings, their difficulty.
do
	local P = page()
	local l = launch({ table = TABLE, parameters = P, values = {} })
	raise(l.menu)
	raise(l.setup)
	l.setup.input(256, 0, 0)
	ticks(l.setup, 6)
	check(#P.order == 0 and count(l.setup, "OnConfirmClick") == 0, "nothing of the table is set")
	l.menu.staging()
	check(l.menu.rows[0].values.HANDICAP_TYPE_ID == nil, "and no row's difficulty is changed")
	check(count(l.menu, "config:CIVVIS_QUICK_TABLE=DIFFICULTY_DEITY") == 0,
		"nor the game stamped as the quick game's")
end
-- Without `Table` (an install from before it, or not a quick game): nothing set.
do
	local P = page()
	local l = launch({ parameters = P, values = {} })
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 6)
	l.menu.staging()
	check(#P.order == 0 and l.menu.rows[0].values.HANDICAP_TYPE_ID == nil
		and count(l.setup, "OnConfirmClick") == 1, "no table: the game's own defaults, as before")
end

-- 7: row 0's leader in the staging room (`Table.Leader`), before Start Game.
local function room_params(over)
	over = over or {}
	local P = { Parameters = {}, order = {} }
	local values = {}
	for _, value in ipairs(over.offered or { "RANDOM", "LEADER_TRAJAN", "LEADER_GANDHI" }) do
		values[#values + 1] = { Value = value }
	end
	P.Parameters.PlayerLeader = { ParameterId = "PlayerLeader",
		Value = { Value = over.now or "RANDOM" }, Values = values }
	P.Parameters.PlayerColorAlternate = { ParameterId = "PlayerColorAlternate", Value = 2 }
	function P:SetParameterValue(parameter, value)
		self.order[#self.order + 1] = parameter.ParameterId
		parameter.Value = value
	end
	return P
end
do
	local RP = room_params()
	local tbl = { Map = "Continents.lua", MapSize = "MAPSIZE_SMALL", StartPosition = 2,
		GameSpeed = "GAMESPEED_ONLINE", Difficulty = "DIFFICULTY_DEITY",
		Leader = "LEADER_TRAJAN", ModesOff = true }
	local l = launch({ table = tbl, parameters = page(), player_parameters = RP, values = {} })
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 6)
	l.menu.staging()
	raise(l.room)
	ticks(l.room, 1.0)
	check(#RP.order == 0, "leader is not set while the room wait is still running")
	ticks(l.room, 1.0)
	check(#RP.order == 2 and count(l.room, "OnReadyButton") == 0,
		"the leader is set, and the rows stay up with it before the game is started")
	ticks(l.room, 2.5)
	check(count(l.room, "OnReadyButton") == 1, "Start Game is pressed after setting leader")
	check((l.room.launched_with or {}).PlayerLeader == "LEADER_TRAJAN",
		"row 0 launches with the chosen leader")
	check((l.room.launched_with or {}).PlayerColorAlternate == 0,
		"jersey color alternate is reset alongside PlayerLeader")
	check(RP.order[1] == "PlayerLeader" and RP.order[2] == "PlayerColorAlternate",
		"leader set before color reset")
	check(said(l.room, "leader ok=true PlayerLeader=set"), "leader choice is logged")
end
-- CreatePlayerParameters(0) fallback when GetPlayerParameters(0) returns nil.
do
	local RP = room_params()
	local tbl = { Map = "Continents.lua", MapSize = "MAPSIZE_SMALL", StartPosition = 2,
		GameSpeed = "GAMESPEED_ONLINE", Difficulty = "DIFFICULTY_DEITY",
		Leader = "LEADER_GANDHI", ModesOff = true }
	local l = launch({ table = tbl, parameters = page(), player_parameters = RP,
		create_player_parameters = true, values = {} })
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 6)
	l.menu.staging()
	raise(l.room)
	ticks(l.room, 6)
	check(count(l.room, "CreatePlayerParameters:0") == 1, "falls back to CreatePlayerParameters(0)")
	check((l.room.launched_with or {}).PlayerLeader == "LEADER_GANDHI",
		"and sets the chosen leader")
end
-- Unoffered leader: logged cleanly, Start Game still proceeds.
do
	local RP = room_params({ offered = { "RANDOM", "LEADER_TRAJAN" } })
	local tbl = { Leader = "LEADER_UNKNOWN" }
	local l = launch({ table = tbl, parameters = page(), player_parameters = RP, values = {} })
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 6)
	l.menu.staging()
	raise(l.room)
	ticks(l.room, 6)
	check(count(l.room, "OnReadyButton") == 1 and said(l.room, "PlayerLeader=not-offered:RANDOM"),
		"an unoffered leader is logged and does not block Start Game")
end
-- Player touches the staging room before the press: leader is left to the player.
do
	local RP = room_params()
	local tbl = { Leader = "LEADER_TRAJAN" }
	local l = launch({ table = tbl, parameters = page(), player_parameters = RP, values = {} })
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 6)
	l.menu.staging()
	raise(l.room)
	ticks(l.room, 0.5)
	l.room.input(struct(513))
	ticks(l.room, 6)
	check(#RP.order == 0 and count(l.room, "OnReadyButton") == 0,
		"player input in the room leaves both leader and Start Game to the player")
end

-- 8: Saved Hot Seat games keep their original seat assignments (never turning
-- Firaxis AI rows into CIVVIS humans), and hiding HostGame cancels any pending press.
do
	local w = world({ config = CONFIG, now = 1090,
		rows = { [0] = HUMAN, [1] = AI, [2] = AI } })
	w.env.GameConfiguration.IsSavedGame = function() return true end
	w.show()
	w.staging()
	check(w.rows[1].status == AI and w.rows[2].status == AI and #w.raised == 0,
		"saved game (IsSavedGame): Firaxis AI rows are untouched")
	check(said(w, "saved game, left alone"), "logs that saved game was left alone")
end
do
	local w = world({ config = CONFIG, now = 1090,
		rows = { [0] = HUMAN, [1] = AI } })
	w.env.GameStateTypes = { GAMESTATE_PREGAME = 1, GAMESTATE_LAUNCHED = 2 }
	w.env.GameConfiguration.GetGameState = function() return 2 end
	w.show()
	w.staging()
	check(w.rows[1].status == AI and #w.raised == 0,
		"saved game (GAMESTATE_LAUNCHED): Firaxis AI rows are untouched")
end
do
	local hideFn, stockHid = nil, 0
	local l = launch()
	-- Re-load setup with SetHideHandler and shipped OnHide exposed.
	local bus = {}
	local menu = world({ config = { ArmedAt = 1000, WindowSeconds = 1200, Seats = { 1 }, Quick = true },
		now = 1000, rows = { [0] = HUMAN, [1] = AI }, bus = bus })
	local setup = world({ config = { ArmedAt = 1000, WindowSeconds = 1200, Seats = { 1 }, Quick = true,
		Role = "setup" }, now = 1000, bus = bus,
		controls = { ConfirmButton = { IsHidden = function() return false end, IsDisabled = function() return false end } } })
	-- Attach SetHideHandler directly to verify hiding HostGame cancels the timer.
	local setup2 = world({ config = { ArmedAt = 1000, WindowSeconds = 1200, Seats = { 1 }, Quick = true,
		Role = "setup" }, now = 1000, bus = bus,
		above = "function OnHide(isHide, isInit) _G_hid = (_G_hid or 0) + 1 end\n"
			.. "ContextPtr.SetHideHandler = function(_, fn) _G_hide_cb = fn end\n",
		controls = { ConfirmButton = { IsHidden = function() return false end, IsDisabled = function() return false end } } })
	raise(menu)
	raise(setup2)
	ticks(setup2, 0.4)
	check(setup2.update ~= nil and type(setup2.env._G_hide_cb) == "function",
		"setup registers SetHideHandler while timer is active")
	setup2.env._G_hide_cb(true, false)
	check(setup2.update == nil and setup2.env._G_hid == 1,
		"hiding setup cancels active quick press and preserves shipped OnHide")
	ticks(setup2, 6)
	check(count(setup2, "OnConfirmClick") == 0, "returning after hide never auto-confirms")
end

-- 9: Low-difficulty quick tables (Settler, Chieftain, Warlord) keep CIVVIS
-- Human rows (SS_TAKEN, id ~= 0) at DIFFICULTY_PRINCE so Civ VI's
-- PLAYER_IS_LOW_DIFFICULTY_HUMAN modifiers never give CIVVIS combat or XP
-- bonuses, while row 0 (the person) and Firaxis AI rows (SS_COMPUTER) get
-- the requested low Difficulty.
for _, low in ipairs({ "DIFFICULTY_SETTLER", "DIFFICULTY_CHIEFTAIN", "DIFFICULTY_WARLORD" }) do
	local values = {}
	local tbl = { Map = "Continents.lua", MapSize = "MAPSIZE_SMALL", StartPosition = 2,
		GameSpeed = "GAMESPEED_ONLINE", Difficulty = low, ModesOff = true }
	-- Row 0 = person (SS_TAKEN), rows 1-2 = CIVVIS (seated to SS_TAKEN),
	-- row 3 = Firaxis AI (left SS_COMPUTER), row 4 = closed.
	local l = launch({ table = tbl, rows = { [0] = HUMAN, [1] = AI, [2] = AI, [3] = AI, [4] = CLOSED },
		parameters = page(), values = values })
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 6)
	l.menu.staging()
	local rows = l.menu.rows
	check(rows[0].values.HANDICAP_TYPE_ID == "#" .. low,
		low .. ": row 0 (person) gets chosen difficulty")
	check(rows[1].values.HANDICAP_TYPE_ID == "#DIFFICULTY_PRINCE"
		and rows[2].values.HANDICAP_TYPE_ID == "#DIFFICULTY_PRINCE",
		low .. ": CIVVIS human rows clamped to DIFFICULTY_PRINCE (no low-difficulty human cheats)")
	check(rows[3].values.HANDICAP_TYPE_ID == "#" .. low,
		low .. ": Firaxis AI row gets chosen difficulty")
	check(rows[4].values.HANDICAP_TYPE_ID == nil,
		low .. ": closed row untouched")
end

-- 10: Crowded 7/4P Pangaea: 7 players on MAPSIZE_TINY (default 4, stock MaxPlayers 6),
-- 3 CIVVIS agents (seats 1..3, Prince/fair), 2 Firaxis Deity AIs (seats 4..5),
-- and 1 no-cheat Prince AI (seat 6). Verifies MaxMajorPlayers raise, participating
-- count with hidden players, opening closed slots 4..6, MapSize_ValueNeedsChanging
-- guard in StagingRoom, OnMapMaxMajorPlayersChanged sync, and SeatDifficulties.
do
	local bus, values = {}, {}
	local mapState = { max_majors = 6, hidden_players = 6, participating = 10 }
	local crowdedTable = {
		Map = "Pangaea.lua", MapSize = "MAPSIZE_TINY", Players = 7, StartPosition = 2,
		GameSpeed = "GAMESPEED_ONLINE", Difficulty = "DIFFICULTY_PRINCE",
		SeatDifficulties = { ["4"] = "DIFFICULTY_DEITY", ["5"] = "DIFFICULTY_DEITY",
			["6"] = "DIFFICULTY_PRINCE" },
		ModesOff = true,
	}
	local names = { [1] = "CIVVIS LeapOfFaith", [2] = "CIVVIS CultureShock", [3] = "CIVVIS JackOfAllTrades" }
	local rows = { [0] = HUMAN, [1] = AI, [2] = AI, [3] = AI, [4] = CLOSED, [5] = CLOSED, [6] = CLOSED }
	local P = page()
	local readyBtn = { IsHidden = function() return false end, IsDisabled = function() return false end }
	local menu = world({
		config = { ArmedAt = 1000, WindowSeconds = 1200, Seats = { 1, 2, 3 }, Names = names,
			Quick = true, Table = crowdedTable },
		now = 1000, bus = bus, values = values, map_state = mapState, rows = rows,
	})
	local setup = world({
		config = { ArmedAt = 1000, WindowSeconds = 1200, Seats = { 1, 2, 3 }, Names = names,
			Quick = true, Table = crowdedTable, Modes = MODES, Role = "setup" },
		now = 1000, bus = bus, values = values, map_state = mapState, rows = rows,
		parameters = P, controls = { ConfirmButton = readyBtn },
		above = "function MapSize_ValueNeedsChanging(p) return true end\n",
	})
	local room = world({
		config = { ArmedAt = 1000, WindowSeconds = 1200, Seats = { 1, 2, 3 }, Names = names,
			Quick = true, Table = crowdedTable, Role = "room" },
		now = 1000, bus = bus, values = values, map_state = mapState, rows = rows,
		controls = { ReadyButton = readyBtn },
		above = "stock_needs_calls = 0\n"
			.. "function MapSize_ValueNeedsChanging(p) stock_needs_calls = stock_needs_calls + 1; return true end\n"
			.. "synced_max = nil\n"
			.. "function OnMapMaxMajorPlayersChanged(n) synced_max = n end\n",
	})
	raise(menu)
	raise(setup)
	ticks(setup, 6)
	check(count(setup, "OnConfirmClick") == 1, "crowded: Confirm Settings pressed")
	check(mapState.max_majors == 7, "crowded: MaxMajorPlayers raised from 6 to 7")
	check(mapState.participating == 13, "crowded: participating count is 7 majors + 6 hidden = 13")
	check(values.CIVVIS_QUICK_PLAYERS == 7, "crowded: CIVVIS_QUICK_PLAYERS stamped")
	check(said(setup, "Players=7"), "crowded: setup logs Players=7")
	-- StagingRoom's RealizeGameSetup -> FullRefresh -> MapSize_ValueNeedsChanging must NOT
	-- reset Tiny's MaxMajorPlayers back to 6 while our crowded table is active.
	check(room.env.MapSize_ValueNeedsChanging({ Value = { Value = "MAPSIZE_TINY" } }) == false,
		"crowded: MapSize_ValueNeedsChanging preserves raised MaxMajorPlayers on Tiny")
	check(room.env.stock_needs_calls == 0, "crowded: stock MapSize_ValueNeedsChanging bypassed on crowded Tiny")
	-- Another map size still delegates to stock MapSize_ValueNeedsChanging.
	check(room.env.MapSize_ValueNeedsChanging({ Value = { Value = "MAPSIZE_SMALL" } }) == true
		and room.env.stock_needs_calls == 1,
		"crowded: other map sizes still delegate to stock MapSize_ValueNeedsChanging")
	-- Staging room seating + per-seat difficulties.
	menu.staging()
	local r = menu.rows
	check(r[0].status == HUMAN and r[1].status == HUMAN and r[2].status == HUMAN and r[3].status == HUMAN,
		"crowded: row 0 (human) and rows 1..3 (CIVVIS) are SS_TAKEN")
	check(r[1].name == "CIVVIS LeapOfFaith" and r[2].name == "CIVVIS CultureShock"
		and r[3].name == "CIVVIS JackOfAllTrades",
		"crowded: top 3 CIVVIS agents named cleanly")
	check(r[4].status == AI and r[5].status == AI and r[6].status == AI
		and r[4].major and r[5].major and r[6].major,
		"crowded: rows 4..6 opened as major Firaxis AI slots")
	check(r[0].values.HANDICAP_TYPE_ID == "#DIFFICULTY_PRINCE"
		and r[1].values.HANDICAP_TYPE_ID == "#DIFFICULTY_PRINCE"
		and r[2].values.HANDICAP_TYPE_ID == "#DIFFICULTY_PRINCE"
		and r[3].values.HANDICAP_TYPE_ID == "#DIFFICULTY_PRINCE",
		"crowded: human and 3 CIVVIS seats set to DIFFICULTY_PRINCE (fair, no cheats)")
	check(r[4].values.HANDICAP_TYPE_ID == "#DIFFICULTY_DEITY"
		and r[5].values.HANDICAP_TYPE_ID == "#DIFFICULTY_DEITY",
		"crowded: 2 Firaxis AI seats set to DIFFICULTY_DEITY")
	check(r[6].values.HANDICAP_TYPE_ID == "#DIFFICULTY_PRINCE",
		"crowded: 1 Firaxis AI seat set to no-cheat DIFFICULTY_PRINCE")
	raise(room)
	ticks(room, 6)
	check(room.env.synced_max == 7, "crowded: StagingRoom syncs OnMapMaxMajorPlayersChanged(7)")
	check(count(room, "OnReadyButton") == 1, "crowded: Start Game pressed")
	-- Once CIVVIS_QUICK_PLAYERS is cleared (a later non-crowded game), stock check runs again.
	values.CIVVIS_QUICK_PLAYERS = nil
	check(room.env.MapSize_ValueNeedsChanging({ Value = { Value = "MAPSIZE_TINY" } }) == true,
		"crowded: guard releases once CIVVIS_QUICK_PLAYERS is cleared")
end
-- Low-difficulty per-seat override on a CIVVIS Human row is still clamped to Prince.
do
	local values = {}
	local tbl = { Map = "Pangaea.lua", MapSize = "MAPSIZE_TINY", Players = 7, StartPosition = 2,
		GameSpeed = "GAMESPEED_ONLINE", Difficulty = "DIFFICULTY_PRINCE",
		SeatDifficulties = { ["1"] = "DIFFICULTY_SETTLER", ["4"] = "DIFFICULTY_SETTLER" },
		ModesOff = true }
	local l = launch({ table = tbl, seats = { 1, 2, 3 },
		rows = { [0] = HUMAN, [1] = AI, [2] = AI, [3] = AI, [4] = AI, [5] = AI, [6] = AI },
		parameters = page(), values = values })
	raise(l.menu)
	raise(l.setup)
	ticks(l.setup, 6)
	l.menu.staging()
	check(l.menu.rows[1].values.HANDICAP_TYPE_ID == "#DIFFICULTY_PRINCE",
		"crowded: CIVVIS human seat clamps Settler override to DIFFICULTY_PRINCE")
	check(l.menu.rows[4].values.HANDICAP_TYPE_ID == "#DIFFICULTY_SETTLER",
		"crowded: Firaxis AI seat keeps low-difficulty override")
end

if failures > 0 then
	print(failures .. " front lobby check(s) failed")
	os.exit(1)
end
print("front_lobby_test: ok")
