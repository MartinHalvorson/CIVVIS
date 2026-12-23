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
		-- `try` writes every error to the game's log, so a value that was never saved
		-- must not raise one. (This player has no cities: those readings may.)
		try = function(fn, fallback)
			local ok, v = pcall(fn); if ok then return v end
			assert(not tostring(v):find("attempt to index", 1, true), v)
			return fallback
		end,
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
assert(one.fix_fault == nil)
one = row(true, { CivvisTrialRivalsFault1 = "9: could not go to war", CivvisRivalsFault1 = "x" })
assert(one.fix_fault == "9: could not go to war", "the last order that failed, of the build under test")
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

-- Research. Every seat dealt a hand follows the mod's own orders: the University
-- and the Research Lab, then the launches, off any technology from a cost of 120.
-- The rule itself is tested on the subscriber's files (workshop_research_test.lua).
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
env, saved = screen(";1=a;2=b;3=;5=c;6=;7=c;9=;", info, seats, nodes)
env.GameConfiguration = { GetValue = function() return nil end }
local function turn(id) env.GameEvents.PlayerTurnStartComplete.call(id); return (saved[id] or {}).CivvisTrialOrders end
assert(turn(1) == "set 1 kept 0 lost 0" and seats[1].now == WRITING, "off Castles, to the University's first step")
assert(saved[1].CivvisTrialPath == 1, "Iron Working is not on the way to Mars, Mining is")
assert(turn(2) == "set 1 kept 0 lost 0" and seats[2].now == WRITING, "whatever levers it holds")
assert(turn(1) == "set 1 kept 1 lost 0", "an order that stands is not given twice")
seats[1].now = CASTLES
assert(turn(1) == "set 2 kept 1 lost 1" and seats[1].now == WRITING, "one the AI drops is counted and given again")
seats[1].has[WRITING], seats[1].now = true, CASTLES
assert(turn(1) == "set 3 kept 2 lost 1" and seats[1].now == EDUCATION, "a finished order was kept")
seats[1].has[EDUCATION], seats[1].now = true, CASTLES
turn(1); assert(seats[1].now == CHEMISTRY, "then the Research Lab")
seats[1].has[CHEMISTRY], seats[1].now = true, CASTLES
turn(1); assert(seats[1].now == ROCKETRY, "then the launches")
turn(3); assert(seats[3].now == EDUCATION, "schools before Rocketry")
assert(turn(4) == nil and seats[4].now == LASERS, "a seat outside the deal is left alone")
turn(5); assert(seats[5].now == WRITING, "from a cost of 120 on")
turn(6); assert(seats[6].now == MINING, "and leaves the first technologies alone")
turn(7); assert(seats[7].now == SEASTEADS, "past Mars every seat follows this game's own tree")
assert(turn(8) == nil and seats[8].now == LASERS, "a seat that was dealt nothing is left alone")
turn(9); assert(seats[9].now == EDUCATION, "an idle seat is put on the path")
env.ExposedMembers.CivvisTech, seats[7].now = nil, CYBER
assert(turn(7):find("^error") and seats[7].now == CYBER, "no answer from the game: said, and no order")

-- Lever n: direct civic progression (`Civics.lua`). Seats holding `n` follow the
-- mod's civic orders; seats without `n` keep the AI's own choices.
local cNames = { "CODE_OF_LAWS", "CRAFTSMANSHIP", "FOREIGN_TRADE", "EARLY_EMPIRE", "STATE_WORKFORCE",
	"MYSTICISM", "DRAMA_POETRY", "THEOLOGY", "POLITICAL_PHILOSOPHY", "GAMES_RECREATION",
	"DEFENSIVE_TACTICS", "FEUDALISM", "NAVAL_TRADITION" }
local cCosts = { 20, 40, 40, 70, 70, 50, 110, 120, 110, 110, 175, 300, 220 }
local C_LAW, C_CRAFT, C_TRADE, C_EMPIRE, C_STATE, C_MYST, C_DRAMA, C_THEO, C_PP, C_GAMES, C_DEF, C_FEUD, C_NAVAL =
	1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13
local cBefore = {
	[C_CRAFT] = { C_LAW }, [C_TRADE] = { C_LAW }, [C_EMPIRE] = { C_TRADE }, [C_STATE] = { C_CRAFT },
	[C_MYST] = { C_TRADE }, [C_DRAMA] = { C_EMPIRE }, [C_THEO] = { C_DRAMA, C_MYST },
	[C_PP] = { C_EMPIRE, C_STATE }, [C_GAMES] = { C_STATE }, [C_DEF] = { C_GAMES, C_PP },
	[C_FEUD] = { C_DEF }, [C_NAVAL] = { C_DEF },
}
local cRows, cPrereqs = {}, {}
for i, name in ipairs(cNames) do
	local row = { Index = i, CivicType = "CIVIC_" .. name, Cost = cCosts[i] }
	cRows[i], cRows[row.CivicType] = row, row
	for _, pre in ipairs(cBefore[i] or {}) do
		cPrereqs[#cPrereqs + 1] = { Civic = row.CivicType, PrereqCivic = "CIVIC_" .. cNames[pre] }
	end
end
local cInfo = {
	Technologies = info.Technologies, TechnologyPrereqs = info.TechnologyPrereqs,
	Civics = setmetatable({}, { __index = cRows, __call = each(cRows) }), CivicPrereqs = each(cPrereqs),
}
local function civicPlayer(now, has)
	local own = {}
	for _, i in ipairs(has) do own[i] = true end
	return { now = now, has = own,
		HasCivic = function(p, i) return p.has[i] == true end,
		GetProgressingCivic = function(p) return p.now end,
		CanProgress = function(p, i)
			if p.has[i] then return false end
			for _, pre in ipairs(cBefore[i] or {}) do if not p.has[pre] then return false end end
			return true
		end,
		SetProgressingCivic = function(p, i)
			assert(p:CanProgress(i), "illegal civic order in lever screen: " .. cNames[i])
			p.now = i
		end }
end
local cSaved, cExposed = {}, {}
local cEvents = { CivvisTrialLever = event(), PlayerTurnStartComplete = event() }
local cBase = { C_LAW, C_CRAFT, C_TRADE, C_EMPIRE, C_STATE, C_MYST, C_DRAMA }
local cSeats = {
	[1] = civicPlayer(C_THEO, cBase),
	[2] = civicPlayer(C_THEO, cBase),
	[3] = civicPlayer(C_MYST, { C_LAW, C_TRADE }),
}
-- In the game only the UI knows which civics a rival can progress.
-- Only gameplay can give the order. Both contexts see the same progress.
local ui = { shown = false }
local function gameCulture(id)
	local p = cSeats[id]
	if id ~= 1 then return p end
	return {
		HasCivic = function(_, i) return p:HasCivic(i) end,
		GetProgressingCivic = function() return p.now end,
		SetProgressingCivic = function(_, i) p:SetProgressingCivic(i) end,
	}
end
local cEnv = setmetatable({
	cfg = { AiFixSeats = "", AiFixLevers = ";1=n;2=a;3=n;" },
	ExposedMembers = cExposed,
	GameEvents = cEvents,
	GameInfo = cInfo,
	GameConfiguration = { GetValue = function() return nil end },
	Players = setmetatable({}, { __index = function(_, id) return {
		IsMajor = function() return id < 20 end,
		GetID = function() return id end,
		GetTechs = function() return nil end,
		GetCulture = function() return gameCulture(id) end,
		GetProperty = function(_, key) return (cSaved[id] or {})[key] end,
		SetProperty = function(_, key, value) cSaved[id] = cSaved[id] or {}; cSaved[id][key] = value end,
	} end }),
}, { __index = _G })
do
	local view = setmetatable({ Players = { [1] = {
		IsHuman = function() return false end,
		GetCulture = function() return {
			HasCivic = function(_, i) return cSeats[1]:HasCivic(i) end,
			GetProgressingCivic = function() return ui.now or cSeats[1].now end,
			CanProgress = function(_, i) return cSeats[1]:CanProgress(i) end,
			IsCivicRevealed = function(_, i) return ui.shown or i ~= C_PP end,
		} end,
	} } }, { __index = cEnv })
	local pub = assert(loadstring(publish)); setfenv(pub, view); pub()
	local run = assert(loadstring(script)); setfenv(run, cEnv); run()
end
cEvents.PlayerTurnStartComplete.call(1)
assert(cSeats[1].now == C_THEO and cSaved[1].CivvisTrialCivicOrders == "set 0 kept 0 lost 0",
	"the screen cannot pick a hidden civic")
ui.shown, ui.now = true, C_MYST
cEvents.PlayerTurnStartComplete.call(1)
assert(cSeats[1].now == C_THEO, "ignore a stale view of the current civic")
ui.now = nil
local choices = cExposed.CivvisTrialCivicChoices
cExposed.CivvisTrialCivicChoices = nil
cEvents.PlayerTurnStartComplete.call(1)
assert(cSeats[1].now == C_THEO and cSaved[1].CivvisTrialCivicOrders:match("^error:"),
	"report a missing UI query separately from zero orders")
cExposed.CivvisTrialCivicChoices = choices
cEvents.PlayerTurnStartComplete.call(1)
assert(cSeats[1].now == C_PP and cSaved[1].CivvisTrialCivicOrders == "set 1 kept 0 lost 0",
	"lever n steers off Theology onto Political Philosophy")
cEvents.PlayerTurnStartComplete.call(1)
assert(cSaved[1].CivvisTrialCivicOrders == "set 1 kept 1 lost 0", "standing civic order is kept")
cSeats[1].now = C_THEO
cEvents.PlayerTurnStartComplete.call(1)
assert(cSeats[1].now == C_PP and cSaved[1].CivvisTrialCivicOrders == "set 2 kept 1 lost 1",
	"a dropped civic order is counted and re-issued")
cSeats[1].has[C_PP], cSeats[1].now = true, C_THEO
cEvents.PlayerTurnStartComplete.call(1)
assert(cSeats[1].now == C_GAMES and cSaved[1].CivvisTrialCivicOrders == "set 3 kept 2 lost 1",
	"a finished civic order counts as kept and advances toward Feudalism")
cEvents.PlayerTurnStartComplete.call(2)
assert(cSeats[2].now == C_THEO and (cSaved[2] or {}).CivvisTrialCivicOrders == nil,
	"without lever n civics stay the AI's own choice")
cEvents.PlayerTurnStartComplete.call(3)
assert(cSeats[3].now == C_MYST and cSaved[3].CivvisTrialCivicOrders == "set 0 kept 0 lost 0",
	"lever n leaves cheap Ancient Era civics alone")

-- Lever o: a city of four citizens favours production; smaller ones go on growing.
local fSaved, fEvents = {}, { CivvisTrialLever = event(), PlayerTurnStartComplete = event() }
local function town(size) return { size = size, orders = 0,
	GetPopulation = function(c) return c.size end,
	GetCitizens = function(c) return {
		IsYieldFavored = function(_, yield) assert(yield == 1); return c.favoured == true end,
		SetFavoredYield = function(_, yield, on) assert(yield == 1 and on == true); c.favoured, c.orders = true, c.orders + 1 end } end } end
local towns = { [1] = { town(4), town(3) }, [2] = { town(9) } }
local fEnv = setmetatable({ cfg = { AiFixSeats = "", AiFixLevers = ";1=o;2=a;" }, ExposedMembers = {}, GameEvents = fEvents,
	GameInfo = cInfo, GameConfiguration = { GetValue = function() return nil end }, YieldTypes = { PRODUCTION = 1 },
	Players = setmetatable({}, { __index = function(_, id) return {
		IsMajor = function() return true end, GetID = function() return id end,
		GetTechs = function() return nil end,
		GetCities = function() return { Members = function() return ipairs(towns[id]) end } end,
		GetProperty = function(_, key) return (fSaved[id] or {})[key] end,
		SetProperty = function(_, key, value) fSaved[id] = fSaved[id] or {}; fSaved[id][key] = value end } end }),
}, { __index = _G })
do
	local pub = assert(loadstring(publish)); setfenv(pub, fEnv); pub()
	local run = assert(loadstring(script)); setfenv(run, fEnv); run()
end
fEvents.PlayerTurnStartComplete.call(1)
assert(towns[1][1].favoured and not towns[1][2].favoured, "from four citizens on")
assert(fSaved[1].CivvisTrialOrders:match("; focus (.*)") == "cities 1 set 1 kept 0", "the first order is counted")
towns[1][2].size = 4
fEvents.PlayerTurnStartComplete.call(1)
assert(fSaved[1].CivvisTrialOrders:match("; focus (.*)") == "cities 2 set 1 kept 1" and towns[1][1].orders == 1,
	"a focus that stands is not set twice, and is said once")
fEvents.PlayerTurnStartComplete.call(2)
assert(not towns[2][1].favoured and not fSaved[2].CivvisTrialOrders:find("focus"), "without lever o a city is left alone")

-- Read the actual turn reporter against the properties written by the lever script.
do
	local code = assert(agent:match("(function CivvisSelfPlay%.measure%(row, player%).-\nend\n)"))
	local context = setmetatable({
		try = function(fn, fallback) local ok, v = pcall(fn); if ok then return v end; return fallback end,
		cfg = {}, CivvisSelfPlay = {},
	}, { __index = _G })
	local chunk = assert(loadstring(code)); setfenv(chunk, context); chunk()
	local function measure(holding, properties)
		context.cfg.AiFixLevers = holding
		local result = {}
		context.CivvisSelfPlay.measure(result, { GetProperty = function(_, key) return properties[key] end })
		return result
	end
	assert(measure(true, cSaved[1]).civic_orders == "set 3 kept 2 lost 1", "the seat's last civic counters")
	assert(measure(true, cSaved[2] or {}).civic_orders == nil, "no invented reading for the other seats")
	assert(measure(true, cSaved[3]).civic_orders == "set 0 kept 0 lost 0", "a reported zero is still a reading")
	assert(measure(false, cSaved[1]).civic_orders == nil, "no lever readings outside the screen")
	local both = measure(true, { CivvisTrialCivicOrders = "error: civic", CivvisTrialOrders = "set 1 kept 5 lost 0" })
	assert(both.civic_orders == "error: civic" and both.orders == "set 1 kept 5 lost 0", "keep errors apart")
end

print("AI fix seat checks passed")
