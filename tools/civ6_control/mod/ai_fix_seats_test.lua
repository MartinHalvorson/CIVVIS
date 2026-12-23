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

-- A trial build plays the seats dealt, under a key of its own, and the published
-- copy plays the rest or nothing.
local function trial(rest)
	local env = setmetatable({ cfg = { AiFixSeats = "2,5", AiFixTrial = true, AiFixRest = rest },
		ExposedMembers = {} }, { __index = _G })
	local set = assert(loadstring(publish)); setfenv(set, env); set()
	return env.ExposedMembers.CivvisAiFixTrialOnly, env.ExposedMembers.CivvisAiFixOnly
end
local mine, theirs = trial(nil)
assert(mine == ",2,5," and theirs == ",,", "the published copy sits out")
mine, theirs = trial("1,3,4")
assert(mine == ",2,5," and theirs == ",1,3,4,", "the published copy plays the rest")

-- The seat event: our mod counts as active only when it plays.
local expr = assert(agent:match("rival_mods = (%(function%(%).-end%)%(%)),"))
local OWN = "68ba6efa-9e24-4568-8a44-08180ed9d7e2"
local function active(seats, build, trial, rest)
	local env = setmetatable({
		try = function(fn, fallback) local ok, v = pcall(fn); if ok then return v end; return fallback end,
		cfg = { RivalModIds = { OWN, "other" }, AiFixId = OWN, AiFixSeats = seats,
			AiFixTrial = trial, AiFixRest = rest },
		Modding = { IsModActive = function() return true end },
		ExposedMembers = { CivvisAiFixBuild = build },
	}, { __index = _G })
	local ask = assert(loadstring("return " .. expr)); setfenv(ask, env)
	return table.concat(ask(), ",")
end
assert(active("", "abc") == "other", "a build that sits out is not an opponent")
assert(active("", nil) == OWN .. ",other", "an older build plays whatever the list says, and is reported")
assert(active("1,3", "abc") == OWN .. ",other", "a test game reports it")

assert(active("1,3", "abc", true) == "other", "it sits out a trial against the stock AI")
assert(active("1,3", "abc", true, "2,4,5") == OWN .. ",other", "and is reported when it plays the rest")

-- What a turn row says of a seat: the plan of the build under test, the plan of
-- the published copy beside it, and the job, read where each build saves them.
local reading = assert(agent:match("(function CivvisSelfPlay%.measure%(row, player%).-\nend\n)"))
local function row(trial, saved, rest)
	local env = setmetatable({
		try = function(fn, fallback) local ok, v = pcall(fn); if ok then return v end; return fallback end,
		cfg = { AiFixTrial = trial, AiFixRest = rest }, CivvisSelfPlay = {},
	}, { __index = _G })
	local set = assert(loadstring(reading)); setfenv(set, env); set()
	local out = {}
	env.CivvisSelfPlay.measure(out, { GetProperty = function(_, key) return saved[key] end })
	return out
end
local both = {
	CivvisRivalsMemory1 = "holy|holy|0|0", CivvisRivalsHistory1 = "9:FOUND/-,2:SCORE/-",
	CivvisTrialRivalsMemory1 = "moonshot|moonshot|0|0", CivvisTrialRivalsHistory1 = "40:CAMPUS/EXPAND,2:CAMPUS/-",
}
local one = row(nil, both)
assert(one.fix == "holy|holy|0|0" and one.fix_rest == nil and one.fix_job == "FOUND/-")
one = row(true, both)
assert(one.fix == "moonshot|moonshot|0|0" and one.fix_rest == "holy|holy|0|0" and one.fix_job == "CAMPUS/EXPAND")
assert(one.fix_rest_job == nil, "the published copy has no seat in this game")
one = row(true, both, "1,3")
assert(one.fix_job == "CAMPUS/EXPAND" and one.fix_rest_job == "FOUND/-", "each copy's own job")
one = row(true, {})
assert(one.fix == nil and one.fix_rest == nil and one.fix_job == nil, "a stock seat has no plan and no job")

-- A lever screen (rivals/levers.py): the levers dealt reach the script that
-- answers the game, seat by seat, and what was asked for is written down.
local script = built and built["CivvisTrialLevers.lua"] -- Python's embedded Lua has no popen
if not script then
	local file = assert(io.popen("PYTHONPATH=tools python3 -B -c 'from civ6_control.rivals import levers; " ..
		"print(levers.files(\"test\")[\"CivvisTrialLevers.lua\"])'"))
	script = file:read("*a"); file:close()
end
local letters = assert(script:match('local letters = "(%a+)"'), "the lever screen's script")
local stamp = assert(script:match('CivvisAiFixLeversBuild = "(%x+)"'), "and its build")
local function event() local fns = {}
	return { Add = function(f) fns[#fns + 1] = f end, call = function(...) return fns[1](...) end } end
local function screen(dealt, info, techs, nodes)
	local saved, exposed = {}, {}
	local events = { CivvisTrialLever = event(), PlayerTurnStartComplete = event() }
	local function context(text, calls, extra)
		local env = { cfg = { AiFixSeats = "", AiFixLevers = dealt }, ExposedMembers = exposed, GameEvents = events,
			GameInfo = info, Players = setmetatable({}, { __index = function(_, id) return {
				IsMajor = function() return id < 20 end,
				GetID = function() return id end,
				-- Each context has only its own calls, as in the game.
				GetTechs = function() local out = {}
					for _, name in ipairs(calls) do
						out[name] = function(_, ...) return techs[id][name](techs[id], ...) end
					end
					return techs and techs[id] and out end,
				GetProperty = function(_, key) return (saved[id] or {})[key] end,
				SetProperty = function(_, key, value) saved[id] = saved[id] or {}; saved[id][key] = value end } end }) }
		for key, value in pairs(extra or {}) do env[key] = value end
		local run = assert(loadstring(text)); setfenv(run, setmetatable(env, { __index = _G })); run()
		return env
	end
	context(publish, { "IsTechRevealed", "CanResearch" },
		{ Game = { GetTechs = function() return { GetActiveTechNodes = function() return nodes end } end } })
	return context(script, { "HasTech", "CanResearch", "GetResearchingTech", "SetResearchingTech" }), saved
end
local env, saved = screen(";1=ac;2=;11=b;")
assert(env.ExposedMembers.CivvisAiFixOnly == ",,", "the published copy sits out a lever screen")
assert(env.ExposedMembers.CivvisAiFixLeversBuild == stamp, "the build says its name")
local ask = env.GameEvents.CivvisTrialLever.call
for id, held in pairs({ [0] = "", [1] = "ac", [2] = "", [3] = "", [11] = "b" }) do
	for number = 1, #letters + 1 do
		local letter = letters:sub(number, number)
		assert(ask(id, number) == (letter ~= "" and held:find(letter, 1, true) ~= nil), id .. " " .. number)
	end
	env.GameEvents.PlayerTurnStartComplete.call(id)
	assert((saved[id] or {}).CivvisTrialLevers == (held ~= "" and held or nil), "seat " .. id .. " is read back")
end
env = screen(nil)
assert(env.GameEvents.CivvisTrialLever.call(1, 1) == false, "no lever outside a screen")

-- Research. Every seat dealt a hand follows the mod's own orders, Rocketry first
-- and only off a technology that costs 1000; a seat with lever m goes for the
-- University and the Research Lab first and starts at 120. The rule itself is
-- tested on the subscriber's files (workshop_research_test.lua).
local names = { "MINING", "WRITING", "IRON_WORKING", "EDUCATION", "CASTLES", "CHEMISTRY", "ROCKETRY", "LASERS",
	"SATELLITES", "NANOTECHNOLOGY", "SEASTEADS", "SMART_MATERIALS", "CYBERNETICS" }
local costs = { 50, 50, 120, 390, 390, 1370, 1480, 1850, 1850, 2155, 2200, 2300, 2200 }
local MINING, WRITING, IRON, EDUCATION, CASTLES, CHEMISTRY, ROCKETRY, LASERS = 1, 2, 3, 4, 5, 6, 7, 8
local SATELLITES, NANO, SEASTEADS, SMART, CYBER = 9, 10, 11, 12, 13
local before = { [IRON] = MINING, [EDUCATION] = WRITING, [CASTLES] = IRON, [CHEMISTRY] = EDUCATION,
	[ROCKETRY] = MINING, [LASERS] = MINING, [SATELLITES] = ROCKETRY, [NANO] = SATELLITES,
	[SEASTEADS] = NANO, [SMART] = SEASTEADS, [CYBER] = NANO }
-- Smart Materials needs Lasers too, and shows once Lasers is done.
local also = { [SMART] = LASERS }
-- The live tree names a technology by its hash, the calls take its index.
local rows, prereqs, nodes = {}, {}, {}
for index, name in ipairs(names) do
	local row = { Index = index, TechnologyType = "TECH_" .. name, Cost = costs[index],
		EraType = index >= SEASTEADS and "ERA_FUTURE" or index >= LASERS and "ERA_INFORMATION" or "ERA_ATOMIC" }
	rows[index], rows[row.TechnologyType], rows[-1000 - index] = row, row, row
	nodes[index] = { TechType = -1000 - index,
		PrereqTechTypes = { before[index] and -1000 - before[index], also[index] and -1000 - also[index] } }
	if before[index] and index < SEASTEADS then
		prereqs[#prereqs + 1] = { Technology = row.TechnologyType, PrereqTech = "TECH_" .. names[before[index]] }
	end
end
local function each(list) return function() local i = 0; return function() i = i + 1; return list[i] end end end
local info = { Technologies = setmetatable({}, { __index = rows, __call = each(rows) }), TechnologyPrereqs = each(prereqs) }
local function player(now, has)
	local own = {}
	for _, i in ipairs(has) do own[i] = true end
	return { now = now, has = own, HasTech = function(p, i) return p.has[i] == true end,
		GetResearchingTech = function(p) return p.now end,
		IsTechRevealed = function(p, i) return i < SMART or i == CYBER or p.has[before[i]] == true or p.has[also[i]] == true end,
		CanResearch = function(p, i) return not p.has[i] and (not before[i] or p.has[before[i]] == true)
			and (not also[i] or p.has[also[i]] == true) end,
		SetResearchingTech = function(p, i)
			assert(p:CanResearch(i) and p:IsTechRevealed(i), "an order the game would not allow: " .. names[i])
			p.now = i
		end }
end
local toMars = { MINING, WRITING, EDUCATION, CHEMISTRY, ROCKETRY, SATELLITES, NANO, LASERS }
local seats = { player(CASTLES, { MINING, IRON }), player(CASTLES, { MINING, IRON }), player(LASERS, { MINING, WRITING }),
	player(LASERS, { MINING, WRITING }), player(IRON, { MINING }), player(MINING, {}), player(CYBER, toMars),
	player(LASERS, { MINING }), player(-1, { MINING, WRITING }) }
env, saved = screen(";1=am;2=b;3=m;4=;5=m;6=m;7=c;9=m;", info, seats, nodes)
env.GameConfiguration = { GetValue = function() return nil end }
local function turn(id) env.GameEvents.PlayerTurnStartComplete.call(id); return (saved[id] or {}).CivvisTrialOrders end
assert(turn(1) == "set 1 kept 0 lost 0" and seats[1].now == WRITING, "m: off Castles, to the University's first step")
assert(saved[1].CivvisTrialPath == 1, "Iron Working is not on the way to Mars, Mining is")
assert(turn(2) == "set 0 kept 0 lost 0" and seats[2].now == CASTLES, "without m the early ones stay the AI's own")
assert(turn(1) == "set 1 kept 1 lost 0", "an order that stands is not given twice")
seats[1].now = CASTLES
assert(turn(1) == "set 2 kept 1 lost 1" and seats[1].now == WRITING, "one the AI drops is counted and given again")
seats[1].has[WRITING], seats[1].now = true, CASTLES
assert(turn(1) == "set 3 kept 2 lost 1" and seats[1].now == EDUCATION, "a finished order was kept")
seats[1].has[EDUCATION], seats[1].now = true, CASTLES
turn(1); assert(seats[1].now == CHEMISTRY, "then the Research Lab")
seats[1].has[CHEMISTRY], seats[1].now = true, CASTLES
turn(1); assert(seats[1].now == ROCKETRY, "then the launches")
turn(3); assert(seats[3].now == EDUCATION, "m: schools before Rocketry")
turn(4); assert(seats[4].now == ROCKETRY, "without m: Rocketry, as in the mod")
turn(5); assert(seats[5].now == WRITING, "m starts at 120")
turn(6); assert(seats[6].now == MINING, "and leaves the first technologies alone")
turn(7); assert(seats[7].now == SEASTEADS, "past Mars every seat follows this game's own tree")
assert(turn(8) == nil and seats[8].now == LASERS, "a seat that was dealt nothing is left alone")
turn(9); assert(seats[9].now == EDUCATION, "an idle seat is put on the path")
env.ExposedMembers.CivvisTech, seats[7].now = nil, CYBER
assert(turn(7):find("^error") and seats[7].now == CYBER, "no answer from the game: said, and no order")

print("AI fix seat checks passed")
