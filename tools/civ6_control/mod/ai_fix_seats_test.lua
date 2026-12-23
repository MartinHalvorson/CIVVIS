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

-- A lever screen (rivals/levers.py): the levers dealt reach the script that
-- answers the game, seat by seat, and what was asked for is written down.
local template = assert(read(here .. "/../rivals/levers.py"):match('SCRIPT = """(.-)"""'))
local script = template:gsub("{letters}", "abc"):gsub("{stamp}", "abc123"):gsub("{{", "{"):gsub("}}", "}")
local function event() local fns = {}
	return { Add = function(f) fns[#fns + 1] = f end, call = function(...) return fns[1](...) end } end
local function screen(dealt, info, techs, nodes)
	local saved, exposed = {}, {}
	local events = { CivvisTrialLever = event(), PlayerTurnStartComplete = event() }
	local function context(text, calls, extra)
		local env = { cfg = { AiFixSeats = "", AiFixLevers = dealt }, ExposedMembers = exposed, GameEvents = events,
			GameInfo = info, Players = setmetatable({}, { __index = function(_, id) return {
				IsMajor = function() return id < 20 end,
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
	return context(script, { "HasTech", "GetResearchingTech", "SetResearchingTech" }), saved
end
local env, saved = screen(";1=ac;2=;11=b;")
assert(env.ExposedMembers.CivvisAiFixOnly == ",,", "the published copy sits out a lever screen")
assert(env.ExposedMembers.CivvisAiFixLeversBuild == "abc123", "the build says its name")
local ask = env.GameEvents.CivvisTrialLever.call
for id, held in pairs({ [0] = "", [1] = "ac", [2] = "", [3] = "", [11] = "b" }) do
	for number = 1, 4 do
		local letter = ("abc"):sub(number, number)
		assert(ask(id, number) == (letter ~= "" and held:find(letter, 1, true) ~= nil), id .. " " .. number)
	end
	env.GameEvents.PlayerTurnStartComplete.call(id)
	assert((saved[id] or {}).CivvisTrialLevers == (held ~= "" and held or nil), "seat " .. id .. " is read back")
end
env = screen(nil)
assert(env.GameEvents.CivvisTrialLever.call(1, 1) == false, "no lever outside a screen")

-- Lever m orders research. Mining, Flight, Rocketry and Nanotechnology lead to
-- Mars; Astrology and Lasers do not. Of the Future Era the static tree says
-- nothing: Seasteads leads to Smart Materials in this game only.
script = script:gsub('letters = "abc"', 'letters = "m"')
local names = { "MINING", "ASTROLOGY", "FLIGHT", "ROCKETRY", "LASERS", "NANOTECHNOLOGY", "SEASTEADS", "SMART_MATERIALS",
	"CYBERNETICS" }
local costs = { 50, 50, 1200, 1480, 1850, 1900, 2200, 2200, 2200 }
local MINING, ASTROLOGY, FLIGHT, ROCKETRY, LASERS, NANO, SEASTEADS, SMART, CYBER = 1, 2, 3, 4, 5, 6, 7, 8, 9
local before = { [FLIGHT] = MINING, [ROCKETRY] = FLIGHT, [LASERS] = MINING, [NANO] = ROCKETRY,
	[SEASTEADS] = NANO, [SMART] = SEASTEADS, [CYBER] = NANO }
local rows, prereqs, nodes = {}, {}, {}
for index, name in ipairs(names) do
	local row = { Index = index, Hash = -index, TechnologyType = "TECH_" .. name, Cost = costs[index] }
	rows[index], rows[row.TechnologyType] = row, row
	nodes[index] = { TechType = index, PrereqTechTypes = { before[index] } }
	if before[index] and index < SEASTEADS then
		prereqs[#prereqs + 1] = { Technology = row.TechnologyType, PrereqTech = "TECH_" .. names[before[index]] }
	end
end
local info = { Technologies = rows, TechnologyPrereqs = function() local i = 0
	return function() i = i + 1; return prereqs[i] end end }
local function player(now, has, options)
	options = options or {}
	return { now = now, has = has, HasTech = function(p, i) return p.has[i] == true end,
		GetResearchingTech = function(p) return p.now end,
		IsTechRevealed = function(p, i) return i < SEASTEADS or not options.hidden end,
		CanResearch = function(p, i) return not p.has[i] and (not before[i] or p.has[before[i]] == true) end,
		SetResearchingTech = function(p, i)
			if options.hash then i = -i end
			if rows[i] then
				assert(p:CanResearch(i) and p:IsTechRevealed(i), "an order the game would not allow: " .. names[i])
				p.now = i
			end end }
end
local function upTo(last) local has = {}; for i = 1, last do has[i] = i ~= LASERS end; return has end
local seats = { player(LASERS, { true }), player(LASERS, { true }), player(ASTROLOGY, { true }),
	player(LASERS, { true }, { hash = true }), player(-1, upTo(FLIGHT)), player(CYBER, upTo(NANO)), player(-1, {}),
	player(CYBER, upTo(NANO), { hidden = true }), player(LASERS, upTo(SMART)) }
env, saved = screen(";1=m;2=;3=m;4=m;5=m;6=m;7=m;8=m;9=m;10=m;", info, seats, nodes)
local function turn(id) env.GameEvents.PlayerTurnStartComplete.call(id); return saved[id].CivvisTrialOrders end
assert(turn(1) == "set 1 kept 0 lost 0 hash 0 refused 0" and seats[1].now == FLIGHT, "off Lasers, onto what is open")
assert(saved[1].CivvisTrialPath == 1, "one of the four on the way to Mars")
assert(turn(1) == "set 1 kept 1 lost 0 hash 0 refused 0", "an order that stands is not given twice")
seats[1].now = LASERS
assert(turn(1) == "set 2 kept 1 lost 1 hash 0 refused 0" and seats[1].now == FLIGHT, "one the AI drops is counted and given again")
seats[1].has[FLIGHT], seats[1].now = true, -1
assert(turn(1) == "set 3 kept 2 lost 1 hash 0 refused 0" and seats[1].now == ROCKETRY, "a finished order was kept")
assert(turn(2) == nil and seats[2].now == LASERS and saved[2].CivvisTrialPath == 1, "a seat without it is only counted")
turn(3); assert(seats[3].now == ASTROLOGY, "a cheap technology stays the AI's own choice")
assert(turn(4) == "set 1 kept 0 lost 0 hash 1 refused 0" and seats[4].now == FLIGHT, "a hash where an index is refused")
turn(5); assert(seats[5].now == ROCKETRY, "an idle seat is put on the path")
turn(6); assert(seats[6].now == SEASTEADS, "past Mars it follows this game's own tree, one it can research")
turn(7); assert(seats[7].now == -1, "a cheap next step is the AI's own")
turn(8); assert(seats[8].now == CYBER, "what the game hides from the seat is not used")
turn(9); assert(seats[9].now == LASERS, "past the last launch it is left alone")
assert(turn(10):find("^error"), "a call the game does not have is said, not thrown")
env.ExposedMembers.CivvisTech = nil
assert(turn(4):find("^error") and seats[4].now == FLIGHT, "no answer from the game, no order")

print("AI fix seat checks passed")
