-- A game that starts in a later era does not begin at turn 1: at Online speed one of
-- the Information era opens on turn 208, and its 250 turns count from there. A rival's
-- copy of the agent counts from the start, so the engine takes no opening for a late game.
-- Run: lua5.1 tools/civ6_control/mod/late_start_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local checks, failures = 0, 0
local function check(name, got, want)
	checks = checks + 1
	if got == want then print("ok " .. name) else
		failures = failures + 1
		print("FAIL " .. name .. ": " .. tostring(got) .. " != " .. tostring(want))
	end
end

-- The planner's end of it: all of that test again, 207 turns later for the game.
LATE_START, arg = 207, { [0] = here .. "/solo_embedded_test.lua" }
dofile(arg[0])
LATE_START = nil

-- A rival's own context, with the seat's script and the agent as they ship. `start` is
-- the turn the game says it began on, nil for a host that has no such call.
local handle = {}
setmetatable(handle, { __index = function() return handle end, __call = function() return handle end,
	__newindex = function() end })
local host = { turn = 215 }
local function rival(start)
	local told = {}
	local env = {
		ExposedMembers = {}, print = function() end,
		CivvisControlConfig = { SoloSeat = true, SoloEmbedded = true, Hotseat = true, HotseatSeat = 3, Survey = true },
		Game = { GetLocalPlayer = function() return 0 end, GetCurrentGameTurn = function() return host.turn end,
			GetMaxGameTurns = function() return 250 end },
		GameConfiguration = { GetValue = function() end, GetStartTurn = start and function() return start end,
			GetStartEra = function() return "the era's hash" end },
		GameInfo = setmetatable({ Eras = { ["the era's hash"] = { EraType = "ERA_INFORMATION" } } }, { __index = function()
			return setmetatable({}, { __call = function() return function() end end })
		end }),
	}
	env._G = env
	setmetatable(env, { __index = function(_, key)
		local own = rawget(_G, key)
		if own ~= nil then return own end
		return handle
	end })
	setfenv(assert(loadfile(here .. "/CivvisSoloSeat.lua")), env)()
	env.CivvisSolo.channel = { emit = function(kind, payload) told[#told + 1] = { kind = kind, payload = payload } end,
		live = function() return true end }
	setfenv(assert(loadfile(here .. "/CivvisControlAgent.lua")), env)()
	function env.heard(kind)
		for i = #told, 1, -1 do if told[i].kind == kind then return told[i].payload end end
	end
	return env
end

local late = rival(208)
check("the seat counts from the start", late.Game.GetCurrentGameTurn(), 8)
check("the other scripts keep the game's turn", late.CivvisSolo.shipped.Game.GetCurrentGameTurn(), 215)
for _, case in ipairs({ { 208, 1 }, { 457, 250 }, { -1, -1 }, { 0, 0 }, { 120, 0 } }) do
	check("the game's turn " .. case[1], late.CivvisK.turnHere(case[1]), case[2])
end
check("no turn is none", late.CivvisK.turnHere(nil), nil)
late.CivvisSurvey()
check("the engine hears the era", late.heard("seat").start_era, "ERA_INFORMATION")
check("and the turns there are from the start", late.heard("seat").max_turns, 250)

-- Another mod's speed goes by the shipped one that costs nearest to it.
for _, case in ipairs({ { "GAMESPEED_ONLINE", 50, "ONLINE" }, { "GAMESPEED_QUICK", 67, "QUICK" }, { "GAMESPEED_STANDARD", 100, "STANDARD" },
		{ "GAMESPEED_EPIC", 150, "EPIC" }, { "GAMESPEED_MARATHON", 300, "MARATHON" }, { "GAMESPEED_LASTERAMED", 50, "ONLINE" },
		{ "GAMESPEED_HISTORIC", 1000, "MARATHON" }, { "GAMESPEED_BLITZ", 20, "ONLINE" }, { "GAMESPEED_LONG", 200, "EPIC" } }) do
	late.GameInfo.GameSpeeds = { [77] = { GameSpeedType = case[1] }, [case[1]] = { GameSpeedType = case[1], CostMultiplier = case[2] } }
	late.GameConfiguration.GetGameSpeedType = function() return 77 end
	late.CivvisSurvey()
	check(case[1] .. " at " .. case[2], late.heard("seat").speed, "GAMESPEED_" .. case[3])
end
late.GameInfo.GameSpeeds = { [77] = { GameSpeedType = "GAMESPEED_NO_COST" } }
late.CivvisSurvey()
check("a speed without a cost keeps its name", late.heard("seat").speed, "GAMESPEED_NO_COST")

-- What the game dates itself.
late.ExposedMembers.CivvisSoloOpen = { seat = 3, turn = 215, surprises = { [2] = true } }
late.CivvisK.surpriseWars(3, 8, { { player = 2, at_war = true } })
check("this turn's surprise war is told", (late.heard("solo_declaration") or {}).turn, 8)
local function hired(started)
	return late.CivvisK.unitLevy({ GetOwner = function() return 3 end, GetOriginalOwner = function() return 9 end,
		GetProperty = function(_, name) return name == "LEVY_TURN" and started or 20 end }, 8)
end
check("soldiers hired five turns ago have fifteen left", (hired(210) or {}).turns_left, 15)
late.ActivityTypes = { ACTIVITY_OPERATION = 5 }
late.UnitManager = { GetActivityType = function() return 5 end }
local function spy(ends)
	return late.CivvisBusySpy({ GetSpyOperation = function() return 1 end, GetSpyOperationEndTurn = function() return ends end }, 8)
end
check("a mission that ends in two turns runs", spy(217), true)
check("one that ended three turns ago does not", spy(212), false)

-- The gameplay side dates a blow against a city, and the agent waits for that turn's.
local settled = {}
late.CivvisFrames.finishStrike = function(ticket) settled[#settled + 1] = ticket end
late.CivvisFrames.pendingStrikes = { [1] = { player = 3, unit = 5, turn = 8, city_blow_at = 1, city_owner = 2, city_district = 77 } }
late.CivvisSolo.fought({ player = 3, unit = 5, turn = 214, victim = 2, district = 77 })
check("the last turn's blow settles nothing", #settled, 0)
late.CivvisSolo.fought({ player = 3, unit = 5, turn = 215, victim = 2, district = 77 })
check("this turn's does", settled[1], 1)

-- A delayed fight by the same unit must not spend this turn's reserve.
late.CivvisFrames.pendingStrikes = { [2] = { player = 3, unit = 5, turn = 8, group = { owner = 2, id = 19 } } }
late.UnitManager.GetUnit = function() return {} end
late.CivvisSolo.fought({ player = 3, unit = 5, turn = 214, victim = 2, target = 19 })
late.CivvisSolo.fought({ player = 3, unit = 5, turn = 215, victim = 4, target = 19 })
late.CivvisSolo.fought({ player = 3, unit = 5, turn = 215, victim = 2, target = 20 })
check("only the current volley can settle the field attack", #settled, 1)
late.CivvisSolo.fought({ player = 3, unit = 5, turn = 215, victim = 2, target = 19 })
check("confirmed attack against the intended defender", settled[2], 2)

-- Every turn the game names goes through the same place.
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local read, bare = 0, {}
for line in file:lines() do
	local code = line:gsub("%-%-.*$", "")
	local call = code:match("[:.](Get%a+Turn)%(") or code:match("[:.](GetTurn%u%a*)%(")
		or code:match("%.(CompletionTurn)")
	if call and not call:find("PerTurn") and call ~= "GetCurrentGameTurn" then
		read = read + 1
		if not code:find("turnHere(", 1, true) then bare[#bare + 1] = code end
	end
end
file:close()
check("the readings of a turn are found", read >= 11, true)
check("none is taken as it stands", table.concat(bare, "\n"), "")

-- From the Ancient era nothing changes, nor on a host that cannot say.
for name, start in pairs({ ["an ordinary game"] = 1, ["a host without the call"] = false }) do
	local own = rival(start or nil)
	check(name .. " keeps its turn", own.Game.GetCurrentGameTurn(), 215)
	check(name .. " keeps the turns it names", own.CivvisK.turnHere(120), 120)
end

print(checks .. " checks, " .. failures .. " failures")
os.exit(failures == 0 and 0 or 1)
