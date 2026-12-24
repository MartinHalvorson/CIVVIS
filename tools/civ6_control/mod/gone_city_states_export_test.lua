-- CivvisGoneCityStates counts met city-states that have since been destroyed,
-- never an unmet one, never the Free Cities, and keeps working when the host
-- forgets contact with the dead.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local f = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = f:read("*a"); f:close()
local block = assert(source:match("%-%- BEGIN CivvisGoneCityStates\n(.-)%-%- END CivvisGoneCityStates"),
	"the CivvisGoneCityStates block is present")
assert(source:find("city_states_gone = CivvisGoneCityStates.count(diplomacy),", 1, true),
	"the state export carries the count")

-- A world of minors: civ name, alive, met. `forgetsDead` makes HasMet false
-- for a dead minor, as a host that drops contact on death would.
local world, seed, everFails, forgetsDead = {}, 7, false, false
local function load()
	local env = setmetatable({
		PlayerConfigurations = setmetatable({}, { __index = function(_, mid)
			return { GetCivilizationTypeName = function() return world[mid].civ; end };
		end }),
		Players = setmetatable({}, { __index = function(_, mid)
			return { IsAlive = function() return world[mid].alive; end };
		end }),
		PlayerManager = {
			GetAliveMinors = function()
				local out = {}
				for mid, minor in pairs(world) do
					if minor.alive then out[#out + 1] = { GetID = function() return mid; end }; end
				end
				return out
			end,
			GetWasEverAliveMinorIDs = function()
				if everFails then error("not in this build"); end
				local out = {}
				for mid in pairs(world) do out[#out + 1] = mid; end
				return out
			end,
		},
		GameConfiguration = { GetValue = function() return seed; end },
	}, { __index = _G })
	local chunk = assert(loadstring(block)); setfenv(chunk, env); chunk()
	return env
end
local diplomacy = { HasMet = function(_, mid)
	local minor = world[mid]
	if forgetsDead and not minor.alive then return false; end
	return minor.met
end }

world = {
	[2] = { civ = "CIVILIZATION_KANDY", alive = true, met = true },
	[3] = { civ = "CIVILIZATION_LISBON", alive = false, met = true },
	[4] = { civ = "CIVILIZATION_BOLOGNA", alive = false, met = false },
	[5] = { civ = "CIVILIZATION_FREE_CITIES", alive = false, met = true },
	[6] = { civ = "CIVILIZATION_ANTANANARIVO", alive = true, met = false },
}
local env = load()
assert(env.CivvisGoneCityStates.count(nil) == nil, "no diplomacy, no count")
assert(env.CivvisGoneCityStates.count(diplomacy) == 1,
	"only Lisbon: met and gone; Bologna was never met, Free Cities is not a city-state")

-- The host forgets contact with the dead: this session's memory still counts.
env = load()
world[3].alive = true
assert(env.CivvisGoneCityStates.count(diplomacy) == 0, "everyone met is alive")
world[3].alive = false
forgetsDead = true
assert(env.CivvisGoneCityStates.count(diplomacy) == 1, "remembered as met, now gone")
everFails = true
assert(env.CivvisGoneCityStates.count(diplomacy) == 1, "no ever-alive roster: memory alone")

-- A new game in the same script forgets the old game's contacts.
seed = 8
assert(env.CivvisGoneCityStates.count(diplomacy) == 0, "a restart clears the memory")
everFails, forgetsDead = false, false
assert(env.CivvisGoneCityStates.count(diplomacy) == 1, "the roster still counts the met dead")

print("gone city-states export checks passed")
