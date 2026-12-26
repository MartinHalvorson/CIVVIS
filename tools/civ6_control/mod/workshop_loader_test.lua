-- The Workshop build's settings loader (tools/civ6_control/workshop_loader.lua):
-- it reads a script's rows from the first settings file that has any and
-- rebuilds the table `install.py` would have baked in. The rows here are the
-- ones `workshop.rows_for` writes for `FIXTURE` in tools/test_civ6_workshop.py
-- (that test holds the Python side to the same list).
--
-- Run: lua5.1 tools/civ6_control/mod/workshop_loader_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local path = here .. "/../workshop_loader.lua"
local file = assert(io.open(path, "r"))
local source = file:read("*a")
file:close()

local failures = 0
local function check(ok, what)
	if not ok then
		failures = failures + 1
		print("FAIL: " .. what)
	end
end

-- seat, key, ord, sub, subkind, kind, value
local ROWS = {
	{ -1, "Hotseat", 0, "", "", "b", "true" },
	{ -1, "HotseatNames", 0, "", "", "t", "" },
	{ -1, "HotseatNames", 1, "1", "s", "s", "CIVVIS Holy" },
	{ -1, "HotseatSeats", 0, "", "", "t", "" },
	{ -1, "HotseatSeats", 1, "1", "i", "n", "1" },
	{ -1, "HotseatSeats", 2, "2", "i", "n", "3" },
	{ -1, "OrdersDb", 0, "", "", "s", "/runs/x/orders.sqlite" },
	{ -1, "RunTag", 0, "", "", "s", "hotseat-x" },
	{ -1, "VictoriesOff", 0, "", "", "t", "" },
	{ 3, "HotseatSeat", 0, "", "", "n", "3" },
	{ 3, "HarnessFreshSeconds", 0, "", "", "n", "20" },
	{ 3, "RunTag", 0, "", "", "s", "hotseat-x-p3" },
	{ 3, "Speed", 0, "", "", "n", "1.5" },
	{ 3, "Hotseat", 0, "", "", "b", "false" },
}

-- One script's load, against these settings files: `files[path]` is the rows
-- that file holds, `false` a file that cannot be attached.
local function load(seat, files, paths, ui)
	ui = ui or {}
	local env = { attached = ui.occupied, attaches = {}, detaches = 0, reads = 0 }
	local DB = {}
	function DB.Query(sql)
		if sql == "PRAGMA database_list" then
			if ui.noList then return {} end
			local rows = {{name = "main", file = ""}}
			if env.attached then rows[2] = {name = "civvisboot", file = ui.file or env.attached} end
			return rows
		end
		local attach = sql:match("^ATTACH DATABASE '(.-)' AS civvisboot$")
		if attach then
			env.attaches[#env.attaches + 1] = attach
			-- DB.Query on the game can return {} on failure as well as success.
			if env.attached or (ui.quiet and not files[attach]) then return {} end
			if files[attach] == false or files[attach] == nil then error("unable to open " .. attach) end
			env.attached = attach
			return {}
		end
		if sql:find("FROM civvisboot.sqlite_master", 1, true) then
			return ui.noConfig and {} or {{name = "config"}}
		end
		if sql == "DETACH DATABASE civvisboot" then
			env.detaches = env.detaches + 1
			env.attached = nil
			return {}
		end
		env.reads = env.reads + 1
		if ui.readError then error("busy") end
		local want = tonumber(sql:match("WHERE seat = (%-?%d+) ORDER BY key, ord$"))
		assert(sql:find("FROM civvisboot.config", 1, true), "reads the attached file: " .. sql)
		assert(env.attached, "reads only an attached file")
		local out = {}
		for _, r in ipairs(files[env.attached]) do
			if r[1] == want then
				out[#out + 1] = { key = r[2], sub = r[4], subkind = r[5], kind = r[6], value = r[7] }
			end
		end
		return out
	end
	local globals = { DB = DB, CivvisStatic = { seat = seat, paths = paths },
		ExposedMembers = ui.shared, Automation = { GetTime = function() return ui.time end },
		Events = {LoadScreenClose = {Add = function(fn) ui.close = fn end}},
		UI = {GetSaveLocationPath = function() return ui.save end},
		SaveLocations = {}, SaveTypes = {}, SaveLocationOptions = {},
		pairs = pairs, ipairs = ipairs, pcall = pcall, type = type, tostring = tostring,
		tonumber = tonumber, string = string }
	local chunk = assert(loadstring(source, "workshop_loader.lua"))
	setfenv(chunk, globals)
	chunk()
	return globals.CivvisControlConfig, globals.CivvisStatic, env
end

-- A seat's copy: its own rows, from the first file that has any.
do
	local cfg, static, env = load(3, { ["/mac/c.sqlite"] = false, ["/win/c.sqlite"] = ROWS },
		{ "/mac/c.sqlite", "/win/c.sqlite" })
	check(cfg.RunTag == "hotseat-x-p3", "reads its seat's run tag")
	check(cfg.Speed == 1.5 and cfg.HarnessFreshSeconds == 20, "numbers come back as numbers")
	check(cfg.Hotseat == false, "a false stays false, not nil")
	check(cfg.OrdersDb == nil, "reads only its own seat's rows")
	check(cfg.HotseatSeat == 3 and cfg.RequireHarness == true, "seat and harness gate set")
	check(static.from == "/win/c.sqlite", "says which file it read")
	check(#env.attaches == 2 and env.detaches == 1, "a file that would not attach is skipped")
	check(env.attached == nil, "leaves nothing attached")
end

-- A script that is not a seat's: the base rows, tables included.
do
	local cfg = load(nil, { ["/c"] = ROWS }, { "/c" })
	check(cfg.Hotseat == true and cfg.RunTag == "hotseat-x", "reads the base rows")
	check(type(cfg.HotseatSeats) == "table" and #cfg.HotseatSeats == 2
		and cfg.HotseatSeats[1] == 1 and cfg.HotseatSeats[2] == 3, "a list keeps its order")
	check(cfg.HotseatNames["1"] == "CIVVIS Holy" and cfg.HotseatNames[1] == nil,
		"a dict keeps string keys, as the baked table has them")
	check(type(cfg.VictoriesOff) == "table" and next(cfg.VictoriesOff) == nil, "an empty list exists")
	check(cfg.HotseatSeat == nil and cfg.RequireHarness == true, "no seat, harness gate set")
end

-- A file attached but holding nothing for this script: try the next one.
do
	local cfg, static, env = load(5, { ["/a"] = {}, ["/b"] = ROWS }, { "/a", "/b" })
	check(static.from == nil and env.detaches == 2, "both files read and detached")
	check(cfg.RunTag == nil and cfg.HarnessRun == nil, "seat 5 has no rows: no run")
	check(cfg.RequireHarness == true and cfg.HotseatSeat == 5,
		"and still the gate: quiet, never the seat of every turn")
end

-- Nothing to read anywhere, or a path that would break the SQL: quiet.
do
	local cfg = load(1, {}, { "/nowhere" })
	local keys = 0
	for _ in pairs(cfg) do keys = keys + 1 end
	check(keys == 2 and cfg.RequireHarness == true and cfg.HotseatSeat == 1,
		"no file: only the gate and the seat")
	local _, _, env = load(1, { ["/it'sbad"] = ROWS }, { "/it's" .. "bad" })
	check(env.attaches[1] == "/itsbad", "a quote is stripped before it reaches the SQL")
end

-- A failed ATTACH must never read or detach an alias another script owns.
do
	for _, occupied in ipairs({"/other", "/wanted"}) do
		local cfg, _, env = load(3, {[occupied] = ROWS}, {"/wanted"}, {occupied = occupied})
		check(not cfg.RunTag and cfg.RequireHarness and cfg.HotseatSeat == 3,
			"no run inherited from an occupied alias")
		check(#env.attaches == 0 and env.reads == 0 and env.detaches == 0 and env.attached == occupied,
			"leave an existing connection alone")
	end
	for _, ui in ipairs({{noList = true}, {file = "/other"}}) do
		local cfg, _, env = load(3, {["/wanted"] = ROWS}, {"/wanted"}, ui)
		check(not cfg.RunTag and env.reads == 0 and env.detaches == 0, "cannot prove ownership")
	end
	for _, ui in ipairs({{readError = true}, {noConfig = true}}) do
		local cfg, _, env = load(3, {["/wanted"] = ROWS}, {"/wanted"}, ui)
		check(not cfg.RunTag and env.detaches == 1 and not env.attached, "release after a failed read")
		if ui.noConfig then check(env.reads == 0, "an empty database has no config table") end
	end
end

-- One missing file, the mark and eleven seat contexts in the same load.
do
	local ui = {shared = {}, quiet = true, time = 34, save = "/private/tmp/Saves"}
	local paths = {"/Users/Shared/test.sqlite", "C:/Users/Public/test.sqlite"}
	local attempts = 0
	for i = 0, 11 do
		local cfg, _, env = load(i > 0 and i or nil, {}, paths, ui)
		attempts = attempts + #env.attaches
		check(cfg.RequireHarness and not cfg.HarnessRun and env.reads == 0 and env.detaches == 0,
			"a silent miss never tries a read or detach")
	end
	check(attempts == 1, "only one native missing-file attempt in this load")
	local files = {[paths[1]] = ROWS, [paths[2]] = ROWS}
	check(load(3, {["/other"] = ROWS}, {"/other"}, ui).RunTag, "a different settings file still works")
	if ui.close then ui.close() end
	check(load(5, files, paths, ui).RunTag == nil, "no rows for this seat")
	check(load(3, files, paths, ui).RunTag == "hotseat-x-p3", "new load and other seat get fresh rows")
	load(3, {}, paths, ui)
	ui.time = ui.time + 10
	check(load(3, files, paths, ui).RunTag, "miss expires even after a cancelled load")
	ui.save, ui.file = "D:\\Saves", "c:\\Users\\Public\\test.sqlite"
	local cfg, static, env = load(3, files, paths, ui)
	check(cfg.RunTag and static.from == paths[2] and #env.attaches == 1 and env.detaches == 1,
		"native Windows path separators and drive case")
	ui.save = "//host/Saves"
	local fallback, _, both = load(3, {[paths[2]] = ROWS}, paths, ui)
	check(fallback.RunTag and #both.attaches == 2, "a network path cannot tell the platforms apart")
end

-- In front of the agent: no top-level local (Civ VI's 200-register cap).
for line in source:gmatch("[^\n]+") do
	check(not line:match("^local%s"), "no top-level local: " .. line)
	check(not line:match("%f[%w_]_G%f[^%w_]") or line:match("^%s*%-%-"), "no _G: " .. line)
end

if failures > 0 then
	print(failures .. " workshop loader check(s) failed")
	os.exit(1)
end
print("workshop loader: all checks passed")
