-- A map that ends in the east and in the west is told to the planner, which otherwise
-- takes the last column for the neighbour of the first. The agent's own survey says it.
--   lua5.1 tools/civ6_control/mod/walled_map_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
	return setmetatable({}, { __index = function() return stub() end, __call = function() return stub() end })
end
setmetatable(_G, { __index = function() return stub() end })
local none = setmetatable({}, { __index = function() return function() return nil end end })
local lines, say = {}, print
print = function() end
Automation = { Log = function(line) lines[#lines + 1] = line end }
GameInfo = setmetatable({ Victories = function() return function() return nil end end }, { __index = function() return {} end })
Game = { GetLocalPlayer = function() return -1 end, GetCurrentGameTurn = function() return 1 end,
	GetMaxGameTurns = function() return 250 end, IsVictoryEnabled = function() return true end }
GameConfiguration, MapConfiguration = none, none
PlayerManager = { GetAliveIDs = function() return {} end, GetAliveMajorIDs = function() return {} end }
Players = {}

local checks, failures = 0, 0
local function check(what, got, want)
	checks = checks + 1
	if got ~= want then
		failures = failures + 1
		say("FAILED " .. what .. ": " .. tostring(got) .. ", not " .. tostring(want))
	end
end
local function seat(map)
	Map = setmetatable(map, { __index = function(_, name) if name ~= "IsWrapX" then return stub() end end })
	CivvisControlConfig = { Survey = true, SurveyEnums = false }
	assert(pcall(assert(loadfile(here .. "/CivvisControlAgent.lua"))))
	lines = {}
	rawget(_G, "CivvisSurvey")()
	local row, faults
	for _, line in ipairs(lines) do
		if line:find('"kind":"seat"', 1, true) then row = line end
		if line:find('"kind":"agent_error"', 1, true) then faults = line end
	end
	return assert(row, "the survey sent no seat"), faults
end
local function walled(line) return line:match('"walled":([%w"]+)') end

local ends = seat({ IsWrapX = function() return false end })
check("a map that ends in the east and west", walled(ends), "true")
local joins, fault = seat({ IsWrapX = function() return true end })
check("an ordinary map says nothing", walled(joins), nil)
check("and that is no error", fault, nil)
local old, missing = seat({})
check("a game without the question says nothing", walled(old), nil)
check("and that is no error either", missing, nil)
local odd = seat({ IsWrapX = function() error("IsWrapX: no map yet") end })
check("a question that fails leaves the map joined", walled(odd), nil)
check("and the rest of the seat is told", odd:match('"max_turns":(%d+)'), "250")
say(checks .. " checks, " .. failures .. " failures")
if failures > 0 then os.exit(1) end
