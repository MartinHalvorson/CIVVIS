-- What the control agent does for a turn that was planned ahead of it (the seat's
-- side is in solo_ahead_test.lua): it reads no board of its own, looks again only
-- when something new or refused asks for it, and gives the draw back in the
-- middle of an early read. Its export must also send the game no order.
--
-- Run: lua5.1 tools/civ6_control/mod/planned_turn_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local checks, failures = 0, 0
local function check(name, got, want)
	checks = checks + 1
	if got ~= want then
		failures = failures + 1
		io.stderr:write("FAIL " .. name .. ": " .. tostring(got) .. " != " .. tostring(want) .. "\n")
	end
end
local file = assert(io.open(here .. "/CivvisControlAgent.lua")); local source = file:read("*a"); file:close()

-- The agent as it ships, in a world that answers everything with itself.
local host = {}
setmetatable(host, { __index = function() return host end, __call = function() return host end, __newindex = function() end })
setmetatable(_G, { __index = function() return host end })
ExposedMembers = {}
CivvisControlConfig = { Hotseat = true, HotseatSeat = 3, SoloSeat = true, SoloEmbedded = true, CivvisDecides = true, CombatFrames = 2, ReplanFrames = 2 }
GameConfiguration = { GetValue = function() end, GetRuleSet = function() return "RULESET_EXPANSION_2" end }
Game = { GetLocalPlayer = function() return 3 end, GetCurrentGameTurn = function() return 12 end, GetMaxGameTurns = function() return 250 end }
PlayerManager = { GetAliveMajorIDs = function() return { 0, 3 } end, GetAliveIDs = function() return { 0, 3 } end }
GameInfo = setmetatable({}, { __index = function()
	return setmetatable({}, { __call = function() return function() end end })
end })
CivvisSolo = { mine = function() return true end, open = function() return true end, channel = setmetatable({ costly = function() return false end }, { __index = function() return function() end end }) }
-- The seat's part of it, as it stands in CivvisSoloSeat.lua.
local part = assert(io.open(here .. "/CivvisSoloSeat.lua", "r"))
local helpers = assert(part:read("*a"):match("%-%- BEGIN only for the built%-in engine[^\n]*\n(.-)\n\t%-%- ★ THE FIRST LOOK"))
part:close()
assert(loadstring(helpers))()
local printed = print
print = function() end
assert(loadfile(here .. "/CivvisControlAgent.lua"))()
print = printed

local function upvalue(fn, key, new)
	for i = 1, 250 do
		local name, value = debug.getupvalue(fn, i)
		if name == nil then break end
		if name == key then
			if new ~= nil then debug.setupvalue(fn, i, new) end
			return value
		end
	end
	error("no upvalue " .. key)
end
local F = CivvisFrames
check("later looks are on", F.replanMax() > 0, true)

-- The turn opens: a plan that stands, and one that does not. These are the lines of
-- `beginTurn` as they stand there, in their order.
local opening = assert(source:match("\nlocal function beginTurn%(player, pid, turn%)\n(.-)\nend\n"))
local ask = assert(opening:match("\n(\tlocal foreseen = .-CivvisTiles%.publish%(player, pid, turn%); end\n)"))
local reset = assert(opening:match("\n(\tawaiting%.frame = 0;\n\tCivvisFrames%.reset%(%);\n[^\n]+\n)"))
check("the frames start after the board", opening:find(ask, 1, true) < opening:find(reset, 1, true), true)
local begin = assert(loadstring("local player, pid, turn, cfg, awaiting = ...\n" .. ask .. reset))
local said = {}
local publish = CivvisTiles.publish
CivvisTiles.publish = function(_, _, turn, read) said[#said + 1] = "board " .. turn .. (read and " early" or "") end
local function open(turn, stands, news)
	said = {}
	CivvisSolo.foresaw = function(_, pid, at)
		said[#said + 1] = "asked " .. pid .. "@" .. at
		CivvisSolo.news = news
		return stands
	end
	begin({}, 3, turn, CivvisControlConfig, {})
	return table.concat(said, ", ")
end
check("a plan that does not stand", open(12, false), "asked 3@12, board 12")
check("is an ordinary turn", F.why(), nil)
check("without a mark", F.foreseen, nil)
check("one that stands", open(13, true), "asked 3@13")
check("asks for nothing more", F.why(), nil)
check("and is marked", F.foreseen, true)
check("one with news", open(14, true, "research"), "asked 3@14")
check("asks for a later look", F.why(), "news")
F.current = 1
check("for one", F.why(), nil)
F.current = 0
check("the next turn starts afresh", open(15, true) and F.why(), nil)
CivvisSolo.foresaw, said = nil, {}
begin({}, 3, 16, CivvisControlConfig, {})
check("a seat that cannot plan ahead", table.concat(said), "board 16")
CivvisSolo.foresaw, said = function() error("a Hot Seat game") end, {}
begin({}, 3, 17, { Hotseat = true }, {})
check("a game without the built-in engine", table.concat(said), "board 17")
CivvisTiles.publish = publish

-- What the orders of a plan made ahead leave open. The part of `applyOrders` is run as it is.
local piece = assert(source:match("\n(\t%-%- An order planned ahead that no longer fits asks for another look%.\n.-\n\tend\n)"))
local function news(foreseen, frame, already)
	local env = { refused = 2, refusedByKind = "kinds", rows = { "rows" }, player = "player", turn = 9, awaiting = { frame = frame },
		CivvisFrames = { foreseen = foreseen, news = already },
		CivvisSolo = { leftOpen = function(player, rows, refused, turn, by) return table.concat({ player, rows[1], refused, turn, by }, " ") end } }
	setfenv(assert(loadstring(piece)), env)()
	return env.CivvisFrames.news
end
check("a planned turn asks what is open", news(true, 0), "player rows 2 9 kinds")
check("an ordinary turn has its own rules", news(nil, 0), nil)
check("so has a later look", news(true, 1), nil)
check("what was new stays", news(true, 0, "units"), "units")

-- The parts of CivvisSoloSeat.lua that these rules ask, as they stand there.
local seat = assert(io.open(here .. "/CivvisSoloSeat.lua", "r"))
local seatSource = seat:read("*a"); seat:close()
local function part(name)
	return assert(seatSource:match("\n(\t\tfunction CivvisSolo%." .. name .. "%(.-\n\t\tend\n)"), name)
end
-- A city that is still at the build which should have been done keeps on: the filter at
-- the top of `applyOrders`. The same for a technology that is still under study.
do
	assert(loadstring(part("premature")))()
	local rule = assert(source:match('\n\t\telseif (CivvisFrames ~= nil and CivvisFrames%.foreseen and .-) then\n'))
	local held = assert(loadstring("local row = ...; return " .. rule))
	local row = { kind = "produce", subject = "21", verb = "UNIT_BUILDER" }
	CivvisSolo.unfinished = { [21] = true }
	F.foreseen, F.current = true, 0
	check("its order is dropped", held(row) == true, true)
	check("another city's is not", held({ kind = "produce", subject = "22" }) == true, false)
	check("nor another order", held({ kind = "unit", subject = "21" }) == true, false)
	check("nor the next technology", held({ kind = "research" }) == true, false)
	F.current = 1
	check("nor one of a later look", held(row) == true, false)
	F.foreseen, F.current = nil, 0
	check("nor one of an ordinary turn", held(row) == true, false)
	CivvisSolo.unfinished = { research = true }
	F.foreseen = true
	check("the next technology is not asked for", held({ kind = "research", verb = "TECH_WRITING" }) == true, true)
	check("the next civic is", held({ kind = "civic", verb = "CIVIC_CRAFTSMANSHIP" }) == true, false)
	CivvisSolo.unfinished = {}
	check("one that is learned", held({ kind = "research" }) == true, false)
	CivvisSolo.unfinished, F.current = { research = true }, 1
	check("nor is one of a later look dropped", held({ kind = "research" }) == true, false)
	-- A blow at an enemy who has left the plot since. Civ VI would walk the unit there.
	local district
	CityManager = { GetDistrictAt = function(plot) return plot == "5/6" and district or nil end }
	Map = { GetPlot = function(x, y) return x .. "/" .. y end }
	CivvisSolo.unfinished, CivvisSolo.vacated, F.current = {}, { ["5,6"] = true }, 0
	local function blow(verb, x, y) return held({ kind = "unit", subject = "21", verb = verb, x = x, y = y }) == true end
	check("a blow at a plot that was left", blow("ATTACK", "5", "6"), true)
	check("a capture there", blow("CAPTURE", 5, 6), true)
	check("a walk there goes on", blow("MOVE_TO", 5, 6), false)
	check("the game judges a shot", blow("RANGE_ATTACK", 5, 6), false)
	check("a blow elsewhere", blow("ATTACK", 6, 5), false)
	check("an order without a plot", blow("ATTACK"), false)
	district = {}
	check("a city whose garrison left", blow("ATTACK", 5, 6), false)
	district, F.current = nil, 1
	check("a blow of a later look", blow("ATTACK", 5, 6), false)
	F.current, CivvisSolo.vacated = 0, {}
	check("an enemy who stayed", blow("ATTACK", 5, 6), false)
	-- A unit that the agent leads itself this turn: the board says it has no moves, and the
	-- plan was made before that. Else a working Hero got a walk of the plan's behind its own.
	local agent, game = CivvisK, Game
	CivvisK = { heroes = { led = { [786441] = { x = 11, y = 20 } } }, clans = { turn = 9, cleared = { [21] = true } } }
	Game = { GetCurrentGameTurn = function() return 9 end }
	local function walk(unit) return held({ kind = "unit", subject = unit, verb = "MOVE_TO", x = 12, y = 22 }) == true end
	check("a walk of a Hero who is led", walk("786441"), true)
	check("a walk of another Hero", walk("786442"), false)
	check("a soldier sent at a clan's camp", walk(21), true)
	check("an order without a unit", walk(nil), false)
	check("a city of the same number", held({ kind = "focus", subject = "786441" }) == true, false)
	CivvisK.clans.turn = 8
	check("one sent a turn ago", walk(21), false)
	F.current = 1
	check("a later look has seen it on the board", walk("786441"), false)
	F.current, CivvisK, Game = 0, agent, game
	-- What was chosen for the case that the technology or the civic is done by now.
	local studied, civic, points = 7, 9, 3
	Players = { [2] = "two" }
	ASKED = { research = function(player) return player == "two" and studied end, civic = function() return civic end,
		titles = function() return points end }
	CivvisSolo.seat = 2
	local function then_(kind, verb)
		local order = { kind = kind, verb = verb }
		return (held(order) == true and "dropped " or "sent ") .. order.kind
	end
	check("a technology under study", then_("then_research", "TECH_WRITING"), "dropped then_research")
	check("a civic under way", then_("then_civic", "CIVIC_GUILDS"), "dropped then_civic")
	check("its cards", then_("then_policy_deck", "POLICY_GOD_KING"), "dropped then_policy_deck")
	check("its title", then_("then_governor_promote"), "dropped then_governor_promote")
	studied = -1
	check("a technology that is done", then_("then_research", "TECH_WRITING"), "sent research")
	check("says nothing of the civic", then_("then_civic", "CIVIC_GUILDS"), "dropped then_civic")
	studied, civic = 7, -1
	check("a civic that is done", then_("then_civic", "CIVIC_GUILDS"), "sent civic")
	check("its government", then_("then_government", "GOVERNMENT_MONARCHY"), "sent government")
	check("and its cards", then_("then_policy_deck", "POLICY_GOD_KING"), "sent policy_deck")
	check("say nothing of the technology", then_("then_research", "TECH_WRITING"), "dropped then_research")
	local function titles(had, has, news, wide)
		F.titles, points, F.news, CivvisSolo.wide = had, has, news, wide
		return then_("then_governor_appoint", "GOVERNOR_THE_EDUCATOR") .. " " .. F.titles .. " " .. tostring(F.news)
	end
	check("its title needs no look", titles(2, 3, "titles"), "sent governor_appoint 3 nil")
	check("one more title does", titles(2, 4, "titles"), "sent governor_appoint 3 titles")
	check("so does what else is new", titles(2, 3, "beliefs", true), "sent governor_appoint 3 beliefs")
	check("or was new with it", titles(2, 3, "titles", true), "sent governor_appoint 3 titles")
	civic = nil
	check("a civic that cannot be read", then_("then_civic"), "dropped then_civic")
	F.titles, F.news, CivvisSolo.wide, ASKED, Players = nil, nil, nil, nil, nil
	F.foreseen, F.current, CivvisSolo.unfinished = nil, 0, nil
	check("nothing was foreseen", CivvisSolo.premature(row), false)
end

-- After an attack in a late turn: the branch of `settleTurn`, as it stands there.
do
	local branch = assert(source:match("\n(\t\t\tif CivvisFrames%.strikes > 0 and CivvisFrames%.why%(%) == \"strike\" then\n.-\n\t\t\tend\n)"))
	local function after(turn, set)
		local began = {}
		local env = { cfg = { SoloEmbedded = set.other == nil }, turn = turn, player = {}, pid = 3,
			CivvisSolo = { standsOpen = function() began[#began + 1] = "asked"; return set.open end },
			CivvisFrames = { strikes = 1, GROUND_LOOKS_TO = 75, pendingSpend = set.spend and {} or nil,
				why = function() return "strike" end, strikesSettled = function() return not set.flying end,
				spendingSettled = function() return false end, begin = function(_, _, _, reason) began[#began + 1] = reason end } }
		setfenv(assert(loadstring(assert(seatSource:match("\n(\t\tlocal function patient%b().-\n)")) .. part("afterStrike"))), env)()
		local result = setfenv(assert(loadstring(branch .. "\nreturn 'on'")), env)()
		return tostring(result) .. " " .. table.concat(began, ",") .. " " .. env.CivvisFrames.strikes
	end
	check("early, an attack opens a look", after(74, {}), "false strike 1")
	check("late, with a city it took and gave nothing to build", after(75, { open = true }), "false asked,strike 1")
	check("late, with nothing open", after(75, { open = false }), "on asked 0")
	check("not before it has landed", after(75, { flying = true }), "false  1")
	check("nor before the attacker has paid for it", after(75, { spend = true }), "false  1")
	check("another engine's turns are as they were", after(200, { other = true }), "false strike 1")
end

-- An early read gives the draw back between the sections of the board.
local paused = 0
CivvisTiles.reading = { pause = function() paused = paused + 1 end }
CivvisExportClock.marks = {}
CivvisExportClock.mark("start"); CivvisExportClock.mark("cities"); CivvisExportClock.mark("units")
check("between sections", paused, 2)
CivvisTiles.reading = {}
CivvisExportClock.mark("rivals")
check("only when it is an early one", paused, 2)

-- Its cities and units: in their order, and one lost between two draws is left out.
do
	local export = upvalue(publish, "exportState")
	local list = { 11, 12, 13, 14, 15, 16 }
	local function things() return {
		Members = function() local i = 0; return function() i = i + 1; if list[i] then return i, { GetID = function() return list[i] end } end end end,
		FindID = function(_, id) for _, own in ipairs(list) do if own == id then return { GetID = function() return id end } end end end,
	} end
	local owner = { GetCities = things, GetUnits = things }
	local function walk(name, rest, lose)
		local got = {}
		upvalue(export, name)(owner, function(thing)
			local id = thing:GetID()
			got[#got + 1] = id
			if id == lose then table.remove(list, 4) end
			if id == 12 then error("one bad row") end
		end, rest)
		return table.concat(got, " ")
	end
	local whole = walk("eachCity", 1)
	check("in its own turn", whole, "11 12 13 14 15 16")
	paused = 0
	CivvisTiles.reading = { pause = function() paused = paused + 1 end }
	check("the same cities ahead of it", walk("eachCity", 1), whole)
	check("a stop after each", paused, 6)
	check("the same units", walk("eachUnit", 4), whole)
	check("a stop after four", paused, 7)
	check("one is lost on the way", walk("eachCity", 1, 12), "11 12 13 15 16")
	CivvisTiles.reading = nil
end
CivvisTiles.reading = nil

-- Nothing the export asks for a second time is on its way.
CivvisSolo = CivvisSolo or {}
assert(loadstring(part("lettingGo")))()
check("all settled", CivvisTiles.settledOrders(), true)
CivvisCitizenGrowth.managed["3:1"] = "growing"
check("a focus that stands", CivvisTiles.settledOrders(), true)
CivvisCitizenGrowth.managed["3:1"] = "releasing"
check("one that is let go", CivvisTiles.settledOrders(), false)
CivvisCitizenGrowth.managed["3:1"] = nil
upvalue(CivvisTiles.settledOrders, "pendingReligionChoice", { religion = 1 })
check("a religion asked for", CivvisTiles.settledOrders(), false)
upvalue(CivvisTiles.settledOrders, "pendingReligionChoice", { mode = "found", confirm_requested = true })
check("and its beliefs", CivvisTiles.settledOrders(), true)
upvalue(CivvisTiles.settledOrders, "pendingReligionChoice", { mode = "evangelize", add_requested = false })
check("an Apostle's belief to ask for", CivvisTiles.settledOrders(), false)
upvalue(CivvisTiles.settledOrders, "pendingReligionChoice", { mode = "evangelize", add_requested = true })
check("one that is asked for", CivvisTiles.settledOrders(), true)
CivvisCitizenGrowth.managed["3:1"] = "recovering"
check("with a focus on its way back", CivvisTiles.settledOrders(), false)
CivvisCitizenGrowth.managed["3:1"] = nil

-- A board read ahead of the turn orders nothing: the two calls that `settledOrders`
-- answers for are the only ones in all that the export can reach.
do
	local clean, starts, ends = {}, {}, {}
	for line in (source .. "\n"):gmatch("(.-)\n") do clean[#clean + 1] = line:gsub("%-%-.*$", "") end
	for i, line in ipairs(clean) do
		local name = line:match("^local function ([%w_]+)") or line:match("^function ([%w_.:]+)")
			or line:match("^([%w_.]+) = function") or line:match("^local ([%w_]+) = function")
		if name then
			name = name:gsub(":", ".")
			local last = i
			if not line:find("%f[%w]end;?%s*$") then
				repeat last = last + 1 until last >= #clean or clean[last]:find("^end%f[%W]")
			end
			starts[name], ends[name] = i, last
		end
	end
	local seen, todo, found = {}, { "CivvisTiles.publish" }, {}
	while #todo > 0 do
		local name = table.remove(todo)
		if starts[name] and not seen[name] then
			seen[name] = true
			for i = starts[name], ends[name] do
				for word in clean[i]:gmatch("[%a_][%w_.:]*") do todo[#todo + 1] = (word:gsub(":", ".")) end
				if clean[i]:find("Request%w*%s*%(") or clean[i]:find("SendWorkingDeal") or clean[i]:find("SendAction")
						or clean[i]:find("RequestSession") or clean[i]:find("AddResponse") then found[name] = true end
			end
		end
	end
	local reached, names = 0, {}
	for _ in pairs(seen) do reached = reached + 1 end
	for name in pairs(found) do names[#names + 1] = name end
	table.sort(names)
	check("the walk finds the export", reached > 150 and seen.exportState and seen.exportTiles and seen["CivvisK.readAhead"], true)
	check("what it can order", table.concat(names, ", "), "CivvisCitizenGrowth.command, CivvisReligionFounding.confirm")
end

print(string.format("planned_turn_test: %d checks, %d failures", checks, failures))
os.exit(failures == 0 and 0 or 1)
