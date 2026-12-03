-- CivvisFrontLobby.lua is appended to a copy of the shipped MainMenu.lua in the
-- person-facing install (tools/civ6_control/install.py `front_menu`). It must:
--   1. on a launch that follows the install, open the Hot Seat setup page at
--      the first show of the main menu, once, after the shipped OnShow ran;
--   2. when the staging room is raised, turn the game's AI rows among `Seats`
--      into hot seat Humans named CIVVIS, and touch no other row;
--   3. do nothing at all on a later launch (a mod left behind), with no clock,
--      with no settings, or in a game that is not hot seat;
--   4. never raise: not at load, not from the show handler it installs beyond
--      what the shipped OnShow raises, and not from the staging room listener.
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

local AI, HUMAN, CLOSED = 3, 2, 1

-- One front end: the globals the shipped menu script and the engine give.
local function world(opts)
	local w = { calls = {}, lines = {}, rows = {}, raised = {}, records = {} }
	local function note(name) w.calls[#w.calls + 1] = name end
	for id, status in pairs(opts.rows or {}) do
		local row = { status = status, name = "" }
		w.rows[id] = row
		row.config = {
			GetSlotStatus = function() return row.status end,
			SetSlotStatus = function(_, s) row.status = s end,
			SetMajorCiv = function() row.major = true end,
			SetHotseatName = function(_, n) row.name = n end,
		}
	end
	local configs = setmetatable({}, { __index = function(_, id)
		return w.rows[id] and w.rows[id].config or nil
	end })
	local env = {
		tostring = tostring, tonumber = tonumber, type = type, pcall = pcall, error = error,
		ipairs = ipairs, pairs = pairs, table = table, string = string,
		print = function(text) w.lines[#w.lines + 1] = tostring(text) end,
		CivvisFrontLobbyConfig = opts.config,
		SlotStatus = { SS_COMPUTER = AI, SS_TAKEN = HUMAN, SS_CLOSED = CLOSED },
		PlayerConfigurations = configs,
		GameConfiguration = { IsHotseat = function() return opts.hotseat ~= false end },
		Network = { BroadcastPlayerInfo = function(id) w.raised[#w.raised + 1] = id end },
		ContextPtr = { SetShowHandler = function(_, fn) w.show = fn end },
		LuaEvents = { JoiningRoom_ShowStagingRoom = { Add = function(fn) w.staging = fn end } },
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
			Names = { [1] = "CIVVIS HolyRoller 1", [4] = "CIVVIS HolyRoller 2" } },
		now = 1000, rows = { [0] = HUMAN, [1] = AI, [2] = AI, [3] = AI, [4] = AI } })
	w.show()
	w.staging()
	check(w.rows[1].name == "CIVVIS HolyRoller 1" and w.rows[4].name == "CIVVIS HolyRoller 2",
		"each picked row is named for its agent")
	check(w.rows[2].status ~= AI and w.rows[2].name == "CIVVIS 2", "a picked row with no name: the hook's own")
	check(w.rows[3].status == AI and w.rows[3].name == "", "a row left to Civ VI stays its AI")
end

if failures > 0 then
	print(failures .. " front lobby check(s) failed")
	os.exit(1)
end
print("front_lobby_test: ok")
