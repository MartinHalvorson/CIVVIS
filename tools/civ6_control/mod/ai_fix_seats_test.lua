-- Which seats play with CIVVIS AI fix (`AiFixSeats`), as the control mod says
-- it and as the mod's own script reads it.
--
-- The two are separate files in separate contexts, joined by one string in
-- `ExposedMembers`. Each side is lifted from its shipped source and run here,
-- so a change to either end that breaks the join fails.
--
-- Run: lua5.1 tools/civ6_control/mod/ai_fix_seats_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function read(path)
	local f = assert(io.open(path)); local text = f:read("*a"); f:close(); return text
end
local agent = read(here .. "/CivvisControlAgent.lua")
local observe = read(here .. "/../rivals/Observe.lua")

local publish = assert(agent:match("(if type%(cfg%.AiFixSeats%) == \"string\" and ExposedMembers ~= nil then.-\nend\n)"),
	"the control mod must publish the seats")
local reader = assert(observe:match("(local function inTest%(id%).-\nend\n)"), "the mod must read them")

local function plays(seats, id)
	local env = setmetatable({ cfg = { AiFixSeats = seats }, ExposedMembers = {} }, { __index = _G })
	local set = assert(loadstring(publish)); setfenv(set, env); set()
	local ask = assert(loadstring(reader .. "return inTest")); setfenv(ask, env)
	return ask()(id)
end

for id = 0, 11 do
	assert(plays(nil, id) == true, "a player's own game has every computer seat in")
	assert(plays("", id) == false, "an unattended game filed against another AI has none")
	assert(plays("1,3", id) == (id == 1 or id == 3), "only the seats dealt, seat " .. id)
	assert(plays("11", id) == (id == 11), "seat 1 is not seat 11")
end

-- The seat event: our mod counts as active only when it plays.
local expr = assert(agent:match("rival_mods = (%(function%(%).-end%)%(%)),"))
local OWN = "68ba6efa-9e24-4568-8a44-08180ed9d7e2"
local function active(seats, build)
	local env = setmetatable({
		try = function(fn, fallback) local ok, v = pcall(fn); if ok then return v end; return fallback end,
		cfg = { RivalModIds = { OWN, "other" }, AiFixId = OWN, AiFixSeats = seats },
		Modding = { IsModActive = function() return true end },
		ExposedMembers = { CivvisAiFixBuild = build },
	}, { __index = _G })
	local ask = assert(loadstring("return " .. expr)); setfenv(ask, env)
	return table.concat(ask(), ",")
end
assert(active("", "abc") == "other", "a build that sits out is not an opponent")
assert(active("", nil) == OWN .. ",other", "an older build plays whatever the list says, and is reported")
assert(active("1,3", "abc") == OWN .. ",other", "a test game reports it")

print("AI fix seat checks passed")
