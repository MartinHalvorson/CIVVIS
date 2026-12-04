-- Exercise the same whole-civilization tally exported by the native bridge.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a"); f:close()
local helper = assert(source:match("%-%- BEGIN religious World Rankings totals(.-)%-%- END religious World Rankings totals"))
local env = setmetatable({
	CivvisReligionState = {},
	try = function(fn, fallback)
		local ok, value = pcall(fn)
		if ok then return value end
		return fallback
	end,
}, {__index = _G})
local chunk = assert(loadstring(helper))
setfenv(chunk, env)()
local function seat(majority, founded)
	return {GetReligion = function()
		return {
			GetReligionInMajorityOfCities = function() return majority end,
			GetReligionTypeCreated = function() return founded end,
		}
	end}
end
local players = {
	[0] = seat(7, -1), [3] = seat(7, 7), [6] = seat(7, 8),
	[10] = seat(7, -1), [12] = seat(7, -1), [17] = seat(-1, -1),
	[21] = seat(8, 8), -- no longer an alive major, or not a major to begin with
}
local tally = env.CivvisReligionState.victoryCounts({0, 3, 6, 10, 12, 17}, players)
assert(tally[3][1] == 5 and tally[3][2] == 6)
assert(tally[6][1] == 0 and tally[6][2] == 6)
assert(#tally[3] == 2 and tally[0] == nil and tally[21] == nil)
assert(env.CivvisReligionState.victoryCounts({0, 3, 99}, players) == nil)
assert(env.CivvisReligionState.victoryCounts({}, players) == nil)
players[17] = seat(nil, -1)
assert(env.CivvisReligionState.victoryCounts({0, 3, 6, 10, 12, 17}, players) == nil)

-- The exporter sends aggregates only for the local seat and already met rivals.
assert(source:find("publicStats.religious_conversion = religionVictory ~= nil and religionVictory[pid]", 1, true))
assert(source:find("otherPublicStats.religious_conversion = religionVictory ~= nil and religionVictory[otherId]", 1, true))
assert(source:find("if otherId ~= pid and diplomacy ~= nil", 1, true))
print("religious World Rankings export checks passed")
