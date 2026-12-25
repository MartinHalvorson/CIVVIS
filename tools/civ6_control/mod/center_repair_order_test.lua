-- ⚠ lupa's Lua 5.1.5 (the local runner) barriers the CLOSURE in
-- lua_setupvalue, not the shared UpVal; a full collection first leaves
-- nothing marked (see congress_claim_denial_test.lua). Harmless under the
-- real lua5.1 CI runs.
do
	local setupvalue = debug.setupvalue
	debug.setupvalue = function(...)
		collectgarbage("collect")
		return setupvalue(...)
	end
end

-- Offline regression for the repair of a ruined City Center. The host orders
-- it by district type alone (`RequiresPlacement` is 0 on its row, and
-- `ZoneDistrict` in ProductionPanel.lua asks for a plot only where it is 1).
-- `buildParams` probed every district for ground, and the City Center has none.
-- A ruined Wonder is ordered the same way, by the city that already has it.
--
-- Run: lua5.1 tools/civ6_control/mod/center_repair_order_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

setmetatable(_G, { __index = function(_, key)
	return stub()
end })
local logs = {}
Automation = { Log = function(line) logs[#logs + 1] = line end }
UI = { DataError = function() end }
CivvisControlConfig = { Play = true }

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))

local failures = 0
local function check(label, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", label, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", label, tostring(got)))
	end
end
-- `buildParams` is a local of the chunk; find it among the
-- upvalues the agent's own functions hold.
local function findUpvalue(name)
	local seen, queue = {}, {}
	for _, value in pairs(_G) do
		if type(value) == "function" then queue[#queue + 1] = value end
		if type(value) == "table" then
			for _, inner in pairs(value) do
				if type(inner) == "function" then queue[#queue + 1] = inner end
			end
		end
	end
	local head = 1
	while head <= #queue do
		local fn = queue[head]
		head = head + 1
		if not seen[fn] then
			seen[fn] = true
			for i = 1, 250 do
				local key, value = debug.getupvalue(fn, i)
				if key == nil then break end
				if key == name and type(value) == "function" then return value end
				if type(value) == "function" and not seen[value] then queue[#queue + 1] = value end
			end
		end
	end
	return nil
end
local buildParams = findUpvalue("buildParams")
assert(type(buildParams) == "function", "buildParams is not reachable from the agent's globals")

CityOperationTypes = {
	PARAM_INSERT_MODE = "insert", VALUE_REPLACE_AT = "replace_at",
	PARAM_QUEUE_DESTINATION_LOCATION = "destination",
	PARAM_UNIT_TYPE = "unit", PARAM_BUILDING_TYPE = "building", PARAM_DISTRICT_TYPE = "district",
	PARAM_X = "x", PARAM_Y = "y", BUILD = "build",
}
CityOperationResults = { PLOTS = "plots" }
local probes = 0
Map = { GetPlotByIndex = function() return nil end }
-- The host answers a City Center with no ground: it is never placed.
CityManager = { GetOperationTargets = function()
	probes = probes + 1
	return { plots = {} }
end }
GameInfo = { Buildings = {}, Districts = {
	DISTRICT_CITY_CENTER = { RequiresPlacement = false },
	DISTRICT_CAMPUS = { RequiresPlacement = true },
} }
Game = { GetCurrentGameTurn = function() return 190 end }
local city = {
	GetID = function() return 196610 end,
	GetBuildQueue = function() return {
		HasBeenPlaced = function() return false end,
		CanProduce = function() return true, {} end,
	} end,
}
local center = { Kind = "KIND_DISTRICT", Type = "DISTRICT_CITY_CENTER", Hash = 27 }
local campus = { Kind = "KIND_DISTRICT", Type = "DISTRICT_CAMPUS", Hash = 77 }
local function refused()
	for _, line in ipairs(logs) do
		if line:find('"kind":"build_no_plot"', 1, true) then return true end
	end
	return false
end

-- The database hands the flag over as a boolean, or as 0 where a column has no
-- declared type.
for _, flag in ipairs({ false, 0 }) do
	logs, probes = {}, 0
	GameInfo.Districts.DISTRICT_CITY_CENTER.RequiresPlacement = flag
	local params = buildParams(center, city, nil, nil)
	check("the City Center is ordered", type(params), "table")
	check("by its type", params and params.district, 27)
	check("with no plot", params and params.x, nil)
	check("without asking for ground", probes, 0)
	check("and is not refused", refused(), false)
end

-- A district that does need ground is still refused without any.
do
	logs, probes = {}, 0
	check("a Campus with no ground is refused", buildParams(campus, city, 60, 38), nil)
	check("after asking for some", probes, 1)
	check("and says so", refused(), true)
end

-- A district the database does not list is treated as needing ground.
do
	logs, probes = {}, 0
	GameInfo.Districts.DISTRICT_CAMPUS = nil
	check("an unlisted district is refused", buildParams(campus, city, 60, 38), nil)
	check("after asking for some", probes, 1)
end

-- A Wonder the city has needs no ground to be repaired on. One it has not does.
do
	local bath = { Kind = "KIND_BUILDING", Type = "BUILDING_GREAT_BATH", Hash = 91 }
	GameInfo.Buildings.BUILDING_GREAT_BATH = { IsWonder = true }
	local has = true
	city.GetBuildings = function() return {
		HasBuilding = function(_, hash) return has and hash == 91 end,
	} end
	logs, probes = {}, 0
	local params = buildParams(bath, city, nil, nil)
	check("a ruined Wonder is ordered", type(params), "table")
	check("by its type", params and params.building, 91)
	check("with no plot", params and params.x, nil)
	check("without asking for ground", probes, 0)
	has = false
	check("a new Wonder with no ground is refused", buildParams(bath, city, 60, 38), nil)
	check("after asking for some", probes > 0, true)
end

if failures > 0 then
	print(string.format("%d FAILED", failures))
	os.exit(1)
end
print("all City Center repair checks passed")
