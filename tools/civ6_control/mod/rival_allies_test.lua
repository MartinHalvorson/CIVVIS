-- Offline regression for `CivvisRivalAllies`: each met rival's export names the
-- other majors it is allied with, among those our seat has met, and never our
-- own seat (its alliance with us crosses as `alliance_type`).
--
-- Run: lua5.1 tools/civ6_control/mod/rival_allies_test.lua
--
-- An Alliance is a Defensive Pact, so an ally answers a war on the rival. The
-- diplomacy screen shows the standing read here
-- (`AddOverviewOtherRelationships`, DiplomacyActionView.lua:1524-1577). Before
-- this export a seat weighed the target's army alone.

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
local REAL = { CivvisRivalAllies = true, Players = true, PlayerManager = true, GameInfo = true }
local loading = true
setmetatable(_G, { __index = function(_, key)
	if REAL[key] and not (loading and key == "GameInfo") then return rawget(_G, key); end
	return stub()
end })

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
loading = false

local rivalAllies = rawget(_G, "CivvisRivalAllies")
assert(type(rivalAllies) == "function", "CivvisControlAgent.lua did not export CivvisRivalAllies")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end

-- Seat 0 is ours. We have met 1, 2 and 3 but not 4. Player 1 is allied with us,
-- with 2 and with 4, and is the declared friend of 3.
GameInfo = { DiplomaticStates = {
	[0] = { StateType = "DIPLO_STATE_ALLIED" },
	[1] = { StateType = "DIPLO_STATE_DECLARED_FRIEND" },
	[3] = { StateType = "DIPLO_STATE_NEUTRAL" },
} }
local met = { [1] = true, [2] = true, [3] = true }
local standing = { ["0+1"] = 0, ["1+2"] = 0, ["1+4"] = 0, ["1+3"] = 1 }
local asked = {}
local told = true
Players = setmetatable({}, { __index = function(_, id)
	return {
		GetDiplomacy = function() return { HasMet = function(_, other) return id ~= 0 or met[other] == true end } end,
		GetDiplomaticAI = function() return { GetDiplomaticStateIndex = function(_, other)
			asked[#asked + 1] = id
			if not told then return nil end
			return standing[math.min(id, other) .. "+" .. math.max(id, other)] or 3
		end } end,
	}
end })
PlayerManager = { GetAliveMajorIDs = function() return { 0, 1, 2, 3, 4 } end }

check("player 1's allies among those we have met", table.concat(rivalAllies(0, 1), ","), "2")
check("the alliance reads from player 2's side too", table.concat(rivalAllies(0, 2), ","), "1")
check("a declared friend is no ally: an empty list, not nil", #rivalAllies(0, 3), 0)
for _, id in ipairs(asked) do
	if id == 0 or id == 4 then check("only met majors are asked", id, "1, 2 or 3") end
end

-- A standing the host does not tell is unknown, not "no allies".
told = false
check("no standing told exports nil", rivalAllies(0, 1), nil)
told = true
-- Two rivals that have not met each other are not asked about.
local meets = Players
Players = setmetatable({}, { __index = function(_, id)
	local player = meets[id]
	if id == 1 then player.GetDiplomacy = function() return { HasMet = function() return false end } end end
	return player
end })
asked = {}
check("a rival that has met nobody else: an empty list", #rivalAllies(0, 1), 0)
check("and nobody is asked", #asked, 0)
Players = meets
-- With nobody else met there is nothing to ask.
met = { [1] = true }
check("nobody else met: an empty list", #rivalAllies(0, 1), 0)
Players = setmetatable({}, { __index = function() return { GetDiplomacy = function() return nil end } end })
check("unreadable diplomacy exports nil", rivalAllies(0, 1), nil)

if failures > 0 then
	print(string.format("%d failure(s)", failures))
	os.exit(1)
end
print("all rival-allies checks passed")
