-- A rival plans its first look while the person still plays: the scheduler
-- (CivvisSoloEmbedded.lua, `ahead`) and the seat's own part (CivvisSoloSeat.lua,
-- `look` and `foresaw`), run together with an engine that only writes down what
-- it is asked. The agent's part is in planned_turn_test.lua.
--
-- Run: lua5.1 tools/civ6_control/mod/solo_ahead_test.lua
local here = arg[0]:match("(.*)/[^/]*$") or "."
local checks, failures = 0, 0
local function check(name, got, want)
	checks = checks + 1
	if got ~= want then
		failures = failures + 1
		print("FAIL " .. name .. ": " .. tostring(got) .. " != " .. tostring(want))
	end
end
local function run(name, env)
	env._G = env
	setmetatable(env, { __index = _G })
	setfenv(assert(loadfile(here .. "/" .. name)), env)()
end
local function members(list)
	return { Members = function()
		local i = 0
		return function() i = i + 1; if list[i] then return i, list[i] end end
	end, FindID = function(_, id)
		for _, one in ipairs(list) do if one.id == id then return one end end
	end }
end

-- Seat 0 is the person, 1 and 2 are the engine's, 3 is an enemy of 1 (with `set.ours` = 3 one of the engine's as well).
local function world(set)
	set = set or {}
	local g = { turn = set.turn or 10, active = 0, now = 0, busy = false, asked = {}, log = {}, told = {}, starts = {}, work = 0, wars = { ["1>3"] = true },
		units = { [0] = {}, {}, {}, {} }, cities = { [0] = {}, {}, {}, {} }, research = { 5, 5, 5 }, tidied = 0, draws = 0 }
	local function unit(owner, id, kind, x, y)
		local u = { id = id, kind = kind, x = x, y = y, hurt = 0, moves = 2 }
		function u.GetMovesRemaining() return u.moves end
		function u.GetID() return u.id end
		function u.GetUnitType() return u.kind end
		function u.GetX() return u.x end
		function u.GetY() return u.y end
		function u.GetDamage() return u.hurt end
		table.insert(g.units[owner], u)
		return u
	end
	g.unit = unit
	function g.city(owner, id, x, y)
		local c = { id = id, x = x, y = y, hurt = 0, builds = 7, left = 5, people = 3, grows = 6 }
		function c.GetPopulation() return c.people end
		function c.GetGrowth() return { GetTurnsUntilGrowth = function() return c.grows end } end
		function c.GetID() return c.id end
		function c.GetX() return c.x end
		function c.GetY() return c.y end
		function c.GetBuildQueue() return { GetCurrentProductionTypeHash = function() return c.builds end, GetTurnsLeft = function() return c.left end } end
		table.insert(g.cities[owner], c)
		return c
	end
	local X = { CivvisSoloClose = function(seat, why)
		local open = g.X.CivvisSoloOpen
		if open and open.seat == seat then open.close = open.close or why; g.closed = why end
	end, CivvisRivalsAgent = function(seat) return "jack", true end,
		CivvisSoloTidy = function(playing, made)
			if made then g.swept = #g.asked; return end
			g.tidied = g.tidied + 1; g.playing = playing
		end }
	g.X = X
	local Players = {}
	for id = 0, 3 do
		Players[id] = {
			GetID = function() return id end, IsAlive = function() return g.dead ~= id end, IsBarbarian = function() return false end,
			IsTurnActive = function() return g.active == id end,
			GetUnits = function() return members(g.units[id]) end, GetCities = function() return members(g.cities[id]) end,
			GetTechs = function() return { GetResearchingTech = function() return g.research[id] end, GetResearchCost = function() return 100 end,
				GetResearchProgress = function() return g.studied or 0 end, GetScienceYield = function() return 10 end,
				HasBoostBeenTriggered = function(_, index) return g.boosted == "tech" .. index end,
				GetTurnsLeft = g.turnsLeft and function() return g.turnsLeft.tech end } end,
			GetCulture = function() return { GetProgressingCivic = function() return g.civic or 4 end, GetCultureCost = function() return 80 end,
				GetCulturalProgress = function() return g.cultured or 0 end, GetCultureYield = function() return 5 end,
				HasBoostBeenTriggered = function(_, index) return g.boosted == "civic" .. index end,
				GetTurnsLeft = g.turnsLeft and function() return g.turnsLeft.civic end } end,
			GetInfluence = function() return { GetTokensToGive = function() return g.envoys or 0 end } end,
			GetGovernors = function() return { GetGovernorPoints = function() return g.titles or 0 end } end,
			GetDiplomacy = function() return {
				IsAtWarWith = function(_, to) return g.wars[id .. ">" .. to] == true end,
				HasMet = function(_, to) return true end } end,
		}
	end
	local shared = {
		ExposedMembers = X, Players = Players,
		Game = { GetEras = function() return { GetCurrentEra = function() return 2 end } end, GetLocalPlayer = function() return g.me or 0 end, GetCurrentGameTurn = function() return g.turn end,
			GetEmergencyManager = function() return { GetEmergencyInfoTable = function(_, id) return g.crises and g.crises[id] or {} end } end,
			GetWorldCongress = function() return { GetMeetingStatus = function() return { TurnsLeft = g.congress or 30 } end } end },
		GameConfiguration = { IsAnyMultiplayer = function() return false end, GetStartTurn = function() return (set.start or 0) + 1 end,
			GetValue = function() end },
		PlayersVisibility = setmetatable({}, { __index = function() return { IsRevealed = function(_, x) return x < 60 end } end }),
		GameInfo = { Units = { [1] = { UnitType = "UNIT_WARRIOR", Combat = 20 }, [2] = { UnitType = "UNIT_TRADER", MakeTradeRoute = true },
			[3] = { UnitType = "UNIT_SPY" } },
			Technologies = function() return pairs({ [{ Index = 1 }] = 1, [{ Index = 2 }] = 2 }) end,
			Civics = function() return pairs({ [{ Index = 1 }] = 1 }) end },
		Automation = { Log = function(s) g.log[#g.log + 1] = s end },
		UI = { GetElapsedTime = function() return 0 end, IsGameCoreBusy = function() return g.busy end, IsProcessingMessages = function() return false end },
		-- One reading of the wall clock is a tenth of a millisecond after the last.
		DB = { Query = function() g.now = g.now + 0.0001; return { { seconds = 1000 + g.now } } end },
		CityManager = { GetDistrictAt = function(plot) return { GetDamage = function(_, part)
			for _, list in pairs(g.cities) do for _, c in ipairs(list) do
				if c.x == plot.x and c.y == plot.y then return part == 1 and c.hurt or 0 end
			end end
		end } end },
		Map = { GetPlot = function(x, y) return { x = x, y = y } end,
			GetPlotDistance = function(ax, ay, bx, by) return math.max(math.abs(ax - bx), math.abs(ay - by)) end },
		DefenseTypes = { DISTRICT_GARRISON = 1, DISTRICT_OUTER = 2 },
		CivvisUnitVisible = function(_, u) if u.hidden then return false end return true, u.x, u.y end,
	}
	local function context(own) for k, v in pairs(shared) do if own[k] == nil then own[k] = v end end return own end
	local mark = context({ CivvisControlConfig = { SoloDeploymentLanes = { jack = "civvis" } },
		CivvisSoloLive = function() return false end, CivvisSoloLineup = function() return "mixed" end })
	function mark.include()
		mark.CivvisPlanner = { version = 1, module = "m", prepare = function(count, pages)
			g.prepared = count .. "x" .. pages
			return math.min(count, set.tables or count)
		end, release = function() g.prepared = nil end, new = function(seat)
			g.starts[seat] = (g.starts[seat] or 0) + 1
			return { decide = function(_, input, tick)
				local head = input:match("^[^\n]+")
				local ask = { seat = seat, head = head, input = input, ahead = head:find('"ahead":true', 1, true) ~= nil,
					undo = head:find('"undo":true', 1, true) ~= nil, turn = tonumber(head:match('"turn":(%d+)')), frame = tonumber(head:match('"frame":(%d+)')) }
				g.asked[#g.asked + 1] = ask
				local name = "NR_" .. #g.asked
				for _ = 1, g.work do g.now = g.now + 0.00005; tick(); if g.enough then break end end
				if g.grow == seat then tick("large"); g.grown = X.CivvisSoloOpen and X.CivvisSoloOpen.seat or "person" end
				if g.fail then error("engine") end
				ask.done = true
				local extra = g.wants and g.wants[seat] or {}
				local answer = ask.turn .. "\t" .. ask.frame .. "\t" .. 1 + #extra .. "\nresearch\t\t" .. name .. "\t\t\n"
				for _, verb in ipairs(extra) do answer = answer .. "dedication\t\t" .. verb .. "\t\t\n" end
				return answer
			end }
		end }
	end
	run("CivvisSoloEmbedded.lua", mark)
	local s = mark.CivvisEmbedded
	g.planner = s
	g.seats = {}
	local ours = set.ours == 3 and { 1, 2, 3 } or { 1, 2 }
	for _, id in ipairs(ours) do
		local hear = setmetatable({}, { __index = function() return { Add = function() end } end })
		local a = context({ CivvisControlConfig = { SoloSeat = true, HotseatSeat = id, HotseatSeats = ours }, Events = hear, LuaEvents = hear,
			DiplomacyManager = {}, DealManager = { HasPendingDeal = function() return g.offer == id end } })
		run("CivvisSoloSeat.lua", a)
		local seat = { env = a, id = id, reads = 0 }
		-- What stands in for the agent: ground in three draws, then the board.
		a.CivvisFrames = {}
		local function arrive()
			assert(a.Game.GetLocalPlayer() == id)
			if not seat.arrived then seat.arrived = a.CivvisSolo.looking and "early" or "in its turn"; a.CivvisSolo.channel.emit("seat", { local_player = id }, "who " .. id) end
		end
		a.CivvisK = { arrive = arrive, noteError = function(why) g.error = why end, wallSeconds = function()
			if g.noClock then return nil end
			g.now = g.now + (g.slow or 0.0001); return 1000 + g.now
		end,
			speedMultiplier = function() return g.speed or 5 end }
		a.CivvisTiles = { settledOrders = function() return not g.unsettled end }
		function a.CivvisTiles.publish(player, pid, turn, read)
			seat.reads = seat.reads + 1
			assert(a.CivvisTiles.reading == nil or a.CivvisTiles.reading == read)
			for part = 1, 3 do
				a.CivvisSolo.channel.emit("tiles", { turn = turn }, "ground " .. turn .. (read and " early " or " ") .. part)
				if read then
					assert(a.Game.GetLocalPlayer() == pid and a.Game.GetCurrentGameTurn() == turn)
					seat.part, g.now = turn .. "/" .. part, g.now + 0.02
					read.pause()
				end
			end
			if read then
				read.mapped, g.told[id] = true, { research = read.research, civic = read.civic }
				if read.late then return end
			end
			if g.badRead then error("board") end
			a.CivvisSolo.channel.emit("state", { turn = turn, government = "G" }, "board " .. turn .. (read and " early" or ""))
		end
		local port = X.CivvisSoloPlanner.connect(id, a.CivvisControlConfig, a.CivvisSolo.congress)
		a.CivvisSolo.channel = port
		port.loaded(not set.blind and a.CivvisSolo.look or nil, a.CivvisSolo.stale)
		g.seats[id] = seat
	end
	g.dead = set.defeated
	assert(s.start(ours))
	g.holds = s.holds
	-- One draw: the scheduler, then the open seat's agent as its poll runs it.
	function g.draw(dt)
		g.draws = g.draws + 1
		g.now = g.now + (dt or 1 / 60)
		s.advance(X.CivvisSoloOpen, dt or 1 / 60, g.moving)
		local open = X.CivvisSoloOpen
		local seat = open and g.seats[open.seat]
		if seat and seat.opening then
			local ok, why = coroutine.resume(seat.opening)
			assert(ok, why)
			if coroutine.status(seat.opening) == "dead" then seat.opening = nil end
		end
		s.finishFrame()
	end
	function g.draws_(n) for _ = 1, n do g.draw() end end
	-- A rival's whole turn, up to its first answer: the rows, and how it came to them.
	function g.play(id, frame)
		local seat, a = g.seats[id], g.seats[id].env
		g.active = id
		X.CivvisSoloOpen = { seat = id, turn = g.turn, person = 0 }
		a.CivvisSolo.played = true
		local turn = g.turn - (set.start or 0)
		seat.opening = coroutine.create(function()
			a.CivvisK.arrive()
			seat.foreseen = a.CivvisSolo.foresaw(Players[id], id, turn)
			if not seat.foreseen then a.CivvisTiles.publish(Players[id], id, turn) end
		end)
		for n = 1, 4000 do
			g.draw()
			if a.CivvisSolo.channel.ready(turn, 0) then
				seat.waited = n
				return a.CivvisSolo.channel.rows(turn, 0)
			end
			if X.CivvisSoloOpen.close then return nil end
		end
		error("no answer")
	end
	function g.close(id) X.CivvisSoloOpen = nil; g.seats[id].env.CivvisSolo.played = false; g.active = nil; g.draw() end
	function g.round() for _, id in ipairs(ours) do g.play(id); g.close(id) end; g.turn, g.active = g.turn + 1, 0 end
	return g
end
local function heads(g, from)
	local at = {}
	for i = from or 1, #g.asked do
		local ask = g.asked[i]
		at[#at + 1] = ask.seat .. "@" .. ask.turn .. (ask.frame > 0 and "." .. ask.frame or "") .. (ask.ahead and " ahead" or "") .. (ask.undo and " undo" or "")
	end
	return table.concat(at, ", ")
end

-- A game's first turn is only rehearsed: every rival answers on its true board, as ever, but
-- its engine knows the rules and the map by then.
local function people(g)
	g.unit(1, 11, 1, 5, 5); g.unit(1, 12, 2, 9, 9); g.unit(1, 13, 3, 9, 9); g.city(1, 21, 5, 5); g.unit(3, 31, 1, 30, 30); g.unit(2, 41, 1, 60, 60)
	return g
end
do
	local h = people(world())
	check("memory for both engines as the game begins", h.prepared, "2x195")
	h.draws_(200)
	check("both rehearse", heads(h), "1@10 ahead, 2@10 ahead")
	check("and say who they are", h.asked[1].input:find("who 1\nground 10 early 1", 1, true) ~= nil, true)
	h.now = h.now + 60; h.draws_(200)
	check("once, whatever the person does", #h.asked, 2)
	local rows = h.play(1)
	check("nothing of it is kept", heads(h, 3), "1@10 undo")
	check("the true board answers", rows and rows[1].verb, "NR_3")
	check("the map is known", h.asked[3].input:find("early", 1, true), nil)
	check("and who it is", h.asked[3].input:find("who 1", 1, true), nil)
	check("one engine", h.starts[1], 1)
	check("the log says why", table.concat(h.log):find("ahead seat=1 turn=10 undone rehearsal", 1, true) ~= nil, true)
	h.close(1); h.play(2); h.close(2)
	check("the other too", heads(h, 4), "2@10 undo")

	-- A turn ended while one rehearses: that one is finished, as its engine cannot stop half
	-- way, and the others begin none beside its orders.
	h = people(world())
	h.work = 400
	while #h.asked == 0 do h.draw() end
	check("under way", h.asked[1].done, nil)
	h.play(1); h.draws_(200); h.close(1)
	check("finished and taken back", heads(h), "1@10 ahead, 1@10 undo")
	h.play(2); h.close(2)
	check("none is begun outside the person's turn", heads(h, 3), "2@10")
	h.turn, h.active = 11, 0
	h.draws_(400)
	check("from then on they plan as ever", heads(h, 4), "1@11 ahead, 2@11 ahead")

	-- The person ends the turn at once.
	h = people(world())
	h.round()
	check("no rehearsal at all", heads(h), "1@10, 2@10")
	check("with all of the ground", select(2, h.asked[1].input:gsub("who 1", "")), 1)

	-- It fails: a new engine in the rival's own turn.
	h = people(world())
	h.fail = true; h.draws_(200); h.fail = nil
	h.play(1)
	check("a failed rehearsal costs nothing", heads(h, #h.asked), "1@10")
	check("but an engine", h.starts[1], 2)

end

-- A young rival keeps a plan made ahead only where nothing at all is new to it, and none is
-- made where something is sure to be. Otherwise it plans in its own turn.
do
	local function early(set)
		local h = people(world())
		h.speed = 50; h.draws_(200); h.round()
		check("it rehearses once", heads(h), "1@10 ahead, 2@10 ahead, 1@10 undo, 2@10 undo")
		if set then set(h) end
		h.draws_(400)
		return h
	end
	local function why(h, turn)
		return string.match(table.concat(h.log), "ahead seat=1 turn=" .. turn .. " ([^\n]*)")
	end
	local h = early()
	check("a quiet turn is planned ahead", heads(h, 5), "1@11 ahead, 2@11 ahead")
	local reads, rows = h.seats[1].reads, h.play(1)
	check("and kept", why(h, 11), "kept")
	check("as the answer", rows and rows[1].verb, "NR_5")
	check("with no other question", #h.asked, 6)
	check("or board", h.seats[1].reads, reads)

	for name, happens in pairs({
		citizen = function(h) h.cities[1][1].people = 4 end,
		["lost citizen"] = function(h) h.cities[1][1].people = 2 end,
		["boosted technology"] = function(h) h.boosted = "tech2" end,
		["boosted civic"] = function(h) h.boosted = "civic1" end,
		unit = function(h) h.unit(1, 14, 1, 5, 6) end,
		technology = function(h) h.research[1] = -1 end,
		civic = function(h) h.civic = -1 end,
		["finished build"] = function(h) h.cities[1][1].builds = 0 end,
		envoy = function(h) h.envoys = 1 end,
		title = function(h) h.titles = 1 end,
	}) do
		h = early()
		happens(h)
		h.play(1)
		check("a new " .. name .. " takes the plan back", why(h, 11), "undone new")
		check("and the true board answers: " .. name, heads(h, 7), "1@11 undo")
	end

	for name, due in pairs({
		citizen = function(h) h.cities[1][1].grows = 1 end,
		build = function(h) h.cities[1][1].left = 1 end,
		civic = function(h) h.cultured = 76 end,
	}) do
		h = early(due)
		check("no plan with a " .. name .. " due", heads(h, 5):find("1@11 ahead", 1, true), nil)
		h.play(1)
		check("but its own: " .. name, h.asked[#h.asked].seat .. "@" .. h.asked[#h.asked].turn .. tostring(h.asked[#h.asked].undo), "1@11false")
	end
	h = early(function(h) h.cities[1][1].grows = -1; h.cities[1][1].left = -1 end)
	check("a city that neither grows nor builds is quiet", heads(h, 5), "1@11 ahead, 2@11 ahead")

	-- A technology that is due is taken for finished, and the next one chosen.
	local function studied(h) h.studied = 95 end
	h = early(studied)
	check("a technology may be due", heads(h, 5), "1@11 ahead, 2@11 ahead")
	h.research[1], h.studied = -1, 0
	h.play(1)
	check("it was done", why(h, 11), "kept")
	check("with no other question", #h.asked, 6)
	check("as foreseen, so nothing asks for another look", h.seats[1].env.CivvisSolo.news, nil)
	h = early(studied)
	h.play(1)
	check("it was not", why(h, 11), "undone new")

	-- Beside the orders of another rival none is begun, nor made again.
	h = early(function(h) h.busy = true end)
	check("the core was at work all turn", #h.asked, 4)
	h.busy = false
	h.play(1); h.draws_(200); h.close(1)
	check("none beside another rival's orders", heads(h, 5), "1@11")
	h = early()
	h.units[2][1].x = 50
	h.play(1); h.draws_(200); h.close(1); h.play(2)
	check("nor another", heads(h, 5), "1@11 ahead, 2@11 ahead, 2@11 undo")
end
-- The Dedications a plan made ahead chose are known before its turn opens: Civ VI takes them
-- then (CivvisSolo.sql).
do
	local h = people(world())
	h.round()
	h.X.CivvisSoloWishes = { "1:,OLD,", "1:,OLD," }
	h.wants = { { "COMMEMORATION_RELIGIOUS", "COMMEMORATION_INFRASTRUCTURE" } }
	h.draws_(200)
	check("what the plan chose", h.X.CivvisSoloWishes[1], "2:,COMMEMORATION_RELIGIOUS,COMMEMORATION_INFRASTRUCTURE,")
	check("nothing chosen, nothing said", h.X.CivvisSoloWishes[2], "1:,OLD,")
	local rows = h.play(1)
	check("they stay orders too", rows and #rows == 3 and rows[2].kind .. " " .. rows[2].verb, "dedication COMMEMORATION_RELIGIOUS")
end
local g = people(world())
g.round()
check("the first round", heads(g), "1@10, 2@10")

-- In the person's next turn both are planned, one after the other, as they will play.
g.draws_(200)
check("both plan ahead", heads(g, 3), "1@11 ahead, 2@11 ahead")
check("once only", g.seats[1].reads, 2)
check("scraps are cleared on the way", g.tidied > 0, true)
check("which knows that the person plays", g.playing, true)
local rows = g.play(1)
check("the plan is the answer", rows and rows[1].verb, "NR_3")
check("without another board", g.seats[1].reads, 2)
check("or another question", #g.asked, 4)
check("in the turn's first draws", g.seats[1].waited <= 2, true)
check("nothing new", g.seats[1].env.CivvisSolo.news, nil)
g.close(1)
rows = g.play(2)
check("nor for the second", rows and rows[1].verb, "NR_4")
g.close(2)
check("the log says so", table.concat(g.log):find("ahead seat=1 turn=11 kept", 1, true) ~= nil, true)
g.turn, g.active = 12, 0

-- The next request goes on from a plan that was carried out: no word of undoing.
g.draws_(200)
check("the next plans go on", heads(g, 5), "1@12 ahead, 2@12 ahead")

-- With fewer than four cities a rival keeps no plan that anything new has come after, at
-- least until turn 60 of an Online game and turn 120 of a Standard one. With four it does,
-- and looks again.
do
	local h = world()
	h.speed, h.active = 50, 0
	h.unit(1, 11, 1, 5, 5)
	for id = 21, 23 do h.city(1, id, id, 5) end
	h.play(1); h.close(1); h.play(2); h.close(2)
	h.turn, h.active = 11, 0
	h.draws_(200)
	h.envoys = 1
	h.play(1)
	check("three cities on turn 11", heads(h, 3), "1@11 ahead, 2@11 ahead, 1@11 undo")
	h.close(1); h.play(2); h.close(2)
	h.city(1, 24, 24, 5)
	h.turn, h.active = 12, 0
	h.draws_(200)
	h.envoys = 2
	h.play(1)
	check("the fourth city", heads(h, 7), "1@12 ahead, 2@12 ahead")
	check("its plan stands", string.find(table.concat(h.log), "ahead seat=1 turn=12 kept", 1, true) ~= nil, true)
	h = world()
	h.speed, h.turn = 50, 59
	h.round()
	h.draws_(200)
	check("turn 60 with none", heads(h, 3), "1@60 ahead, 2@60 ahead")
end

-- What breaks a plan, and that it is then taken back and the true board asked.
local function broken(name, change, back)
	local before, reads = #g.asked, g.seats[1].reads
	change()
	local got = g.play(1)
	check(name .. ": asked again", heads(g, before + 1), "1@" .. g.turn .. " undo")
	check(name .. ": the answer is the new one", got and got[1].verb, "NR_" .. before + 1)
	check(name .. ": on a new board", g.seats[1].reads, reads + 1)
	check(name .. ": without what was early", g.asked[before + 1].input:find("early", 1, true), nil)
	g.close(1); g.play(2)
	if back then back() end
	g.close(2)
	g.turn, g.active = g.turn + 1, 0
	g.draws_(200)
end
local own, city, foe = g.units[1][1], g.cities[1][1], g.units[3][1]
broken("a unit that moved", function() own.x = 6 end)
broken("a unit that is gone", function() table.remove(g.units[1], 1) end, function() table.insert(g.units[1], 1, own) end)
broken("a badly hurt unit", function() own.hurt = own.hurt + 11 end)
broken("a war", function() g.wars["1>2"] = true end)
broken("a peace", function() g.wars["1>2"] = nil end)
broken("a city under fire", function() city.hurt = 40 end)
broken("a city lost", function() g.cities[1][1] = nil end, function() g.cities[1][1] = city end)
broken("a city won", function() g.city(1, 22, 40, 40) end)
broken("an enemy that came near", function() foe.x, foe.y = own.x + 4, own.y end)
broken("an enemy near that was hurt", function() foe.hurt = 20 end)
broken("an enemy near that left sight", function() foe.hidden = true end)

-- What does not. Some of it asks for another look once the orders are out.
local function stands(name, change, news)
	local before = #g.asked
	change()
	g.play(1)
	check(name .. ": stands", #g.asked, before)
	check(name .. ": news", g.seats[1].env.CivvisSolo.news, news)
	g.close(1); g.play(2); g.close(2)
	g.turn, g.active = g.turn + 1, 0
	g.draws_(200)
end
stands("a unit that rested", function() own.hurt = 0 end)
stands("a scratch", function() own.hurt = 10 end)
stands("a Trader and a Spy on their way", function() g.units[1][2].x, g.units[1][3].x = 20, 21 end)
stands("a far enemy", function() foe.hidden, foe.x, foe.y = nil, 90, 90 end)
stands("a finished tech", function() g.research[1] = -1 end, "research")
stands("a finished building", function() city.builds = 0 end, "production")
-- The plan already chose what comes after a build with a turn to go. If that one is still
-- under way, the city keeps on and the plan's order for it is dropped.
stands("a build begun", function() city.builds, city.left = 7, 1 end, "production")
stands("a build that ended in time", function() city.builds = 0 end, "production")
check("the order for its city goes out", next(g.seats[1].env.CivvisSolo.unfinished), nil)
stands("the next build", function() city.builds = 7 end, "production")
stands("a build that did not end", function() city.left = 5 end, "unfinished")
check("no order for its city", g.seats[1].env.CivvisSolo.unfinished[21], true)
stands("a build that takes longer", function() end)
check("nothing is held back", next(g.seats[1].env.CivvisSolo.unfinished), nil)
-- A city that makes no headway is no city about to finish: its orders go out.
stands("a build at a standstill", function() city.left = -1 end)
stands("and still there a turn later", function() end)
check("its city keeps its orders", next(g.seats[1].env.CivvisSolo.unfinished), nil)
stands("a build that goes on", function() city.left = 5 end)
stands("a new unit", function() g.unit(1, 14, 1, 5, 5) end, "units")
stands("an offer from the person", function() g.offer = 1 end, "offers")
stands("an offer from a rival", function() g.X.CivvisSoloMail = { ["2:1"] = { turn = g.turn } } end, "offers")
stands("nothing", function() end)

-- In a late turn only what cannot wait asks for another look.
do
	local seat = g.seats[1].env
	seat.CivvisFrames.GROUND_LOOKS_TO = g.turn - 20
	stands("late, a new unit", function() g.unit(1, 15, 1, 5, 5) end)
	-- No enemy near breaks a plan now, but for the person's.
	local at = { foe.x, foe.y, foe.hurt }
	check("late, nothing was left", next(seat.CivvisSolo.vacated), nil)
	stands("late, an enemy that came near", function() foe.x, foe.y = own.x + 2, own.y end)
	check("late, the plot it left", seat.CivvisSolo.vacated[at[1] .. "," .. at[2]], true)
	stands("late, an enemy near that was hurt", function() foe.hurt = 30 end)
	check("late, it is still there", next(seat.CivvisSolo.vacated), nil)
	stands("late, an enemy near that left sight", function() foe.hidden = true end)
	check("late, its plot is free", seat.CivvisSolo.vacated[own.x + 2 .. "," .. own.y], true)
	foe.hidden, foe.x, foe.y, foe.hurt = nil, at[1], at[2], at[3]
	stands("late, and back where it was", function() end)
	g.wars["1>0"] = true
	broken("late, a war with the person", function() end)
	local guest = g.unit(0, 51, 1, own.x + 5, own.y)
	stands("late, the person's unit far away", function() guest.x = own.x + 6 end)
	broken("late, the person's unit that came near", function() guest.x = own.x + 4 end)
	-- By another rival, for the person's turn is over.
	stands("late, the person's unit near that was hurt", function() guest.hurt = 20 end)
	stands("late, the person's unit near that stands", function() end)
	g.units[0], g.wars["1>0"] = nil, nil
	broken("late, a peace with the person", function() end)
	stands("late, an Envoy", function() g.envoys = 1 end)
	-- Unspent, a title would end the turn by the switch.
	stands("late, a Governor title", function() g.titles = 1 end, "titles")
	check("which the small look settles", seat.CivvisSolo.wide, nil)
	stands("late, a civic", function() g.civic = -1 end)
	stands("late, the civic after it", function() g.civic = 4 end)
	stands("late, a build begun", function() city.builds, city.left = 7, 1 end)
	stands("late, a build that ended in time", function() city.builds = 0 end)
	stands("late, the next build", function() city.builds, city.left = 7, 5 end)
	stands("late, a build that ended too soon", function() city.builds = 0 end, "production")
	check("which takes the whole look", seat.CivvisSolo.wide, true)
	stands("late, that city's next build", function() city.builds = 7 end)
	stands("late, a tech begun", function() g.research[1] = 5 end)
	stands("late, a tech too soon", function() g.research[1] = -1 end)
	stands("late, the tech after it", function() g.research[1], g.studied = 6, 90 end)
	stands("late, a tech in time", function() g.research[1] = -1 end)
	check("the order for the next one goes out", seat.CivvisSolo.unfinished.research, nil)
	stands("late, one more tech", function() g.research[1], g.studied = 7, 90 end)
	stands("late, a tech that is not done after all", function() g.studied = 80 end)
	check("no order for the next one", seat.CivvisSolo.unfinished.research, true)
	-- What is due goes out with the board. The game's own count of turns says it, which
	-- knows what the last technology or civic left over; without one the sum does.
	local function due(name, tech, civic)
		stands("late, " .. name, function() end)
		local read = g.told[1]
		check(name, tostring(read.research) .. " " .. tostring(read.civic), tostring(tech) .. " " .. tostring(civic))
	end
	g.studied, g.cultured = 90, 74
	stands("late, the sum speaks", function() end)
	due("a technology by the sum", true, false)
	g.studied, g.cultured = 80, 75
	stands("late, the sum speaks again", function() end)
	due("a civic by the sum", false, true)
	g.turnsLeft = { tech = 1, civic = 3 }
	stands("late, the game counts", function() end)
	due("a technology with something left over", true, false)
	g.turnsLeft = { tech = 2, civic = 1 }
	stands("late, the game counts on", function() end)
	due("a civic with something left over", false, true)
	g.studied, g.cultured, g.turnsLeft = 90, 75, { tech = -1, civic = -1 }
	stands("late, the game sees no end", function() end)
	due("then the sum counts", true, true)
	g.studied, g.cultured, g.turnsLeft = 80, nil, nil
	stands("late, the person's offer is gone", function() g.offer = 2 end)
	stands("late, an offer from the person", function() g.offer = 1 end, "offers")
	check("so does an offer", seat.CivvisSolo.wide, true)
	-- Another rival's stands for three turns. The next turn's plan answers it.
	stands("late, an offer from a rival", function() g.X.CivvisSoloMail["3:1"] = { turn = g.turn } end)
	stands("late, nothing", function() end)

	-- Orders that leave the seat without a technology or a civic.
	local refused, at = 0, g.turn
	local function left(name, want, ...) check(name, seat.CivvisSolo.leftOpen(seat.Players[1], { ... }, refused, at), want) end
	left("both are under way", nil)
	g.research[1] = -1
	left("no technology", "research", { kind = "produce" })
	left("one in the plan", nil, { kind = "produce" }, { kind = "research" })
	g.research[1], g.civic = 5, -1
	left("no civic", "civic", { kind = "research" })
	left("one in the plan too", nil, { kind = "civic" })
	check("the game refused it", seat.CivvisSolo.leftOpen(seat.Players[1], { { kind = "civic" } }, 1, at, { civic = { no = 1 } }), "civic")
	check("it refused another order", seat.CivvisSolo.leftOpen(seat.Players[1], { { kind = "civic" } }, 1, at, { unit = { no = 1 } }), nil)
	g.civic, refused = 4, 1
	left("late, an order that the game refused", nil)
	at = seat.CivvisFrames.GROUND_LOOKS_TO - 1
	left("early, it asks for a look", "refused")

	-- After an attack: whether anything of the seat's stands open.
	local me = seat.Players[1]
	local function open(name, want) check(name, seat.CivvisSolo.standsOpen(me), want) end
	open("an attack that leaves nothing open", false)
	-- A look that is due for nothing but what was learned leaves all else as it is.
	local late = g.turn
	local function only(name, reason, want) check("only what was learned: " .. name, seat.CivvisSolo.onlyLearned(me, late, reason), want) end
	only("a civic is done", "news", true)
	only("after an attack", "strike", true)
	only("a title of a village", "title", true)
	only("ground", "revealed", false)
	only("a rival met", "contact", false)
	only("an air raid to finish", "air_assault", false)
	only("an idle city's look", "production", false)
	seat.CivvisSolo.wide = true
	only("not with something else", "news", false)
	only("which holds for one look", "news", true)
	late = seat.CivvisFrames.GROUND_LOOKS_TO - 1
	only("not early in a game", "news", false)
	late = g.turn
	-- A title that the plan has spent is no news. One that is left is.
	local held, spent = 3, 3
	seat.CivvisK.society = { turn = -1 }
	local agent = assert(io.open(here .. "/CivvisControlAgent.lua", "r"))
	setfenv(assert(loadstring(assert(agent:read("*a"):match("\n(function CivvisK%.titlesSpent%(.-\nend)")))), seat)()
	agent:close()
	local governors = me.GetGovernors
	me.GetGovernors = function() return { GetGovernorPoints = function() return held end, GetGovernorPointsSpent = function() return spent end } end
	local function title(name, want, news, wide)
		local F = seat.CivvisFrames
		F.news, F.titled, seat.CivvisSolo.wide = news or "titles", true, wide
		seat.CivvisSolo.titlesSpent(me, late)
		check("a title: " .. name, tostring(F.news) .. " " .. tostring(F.titled), want)
		F.news, F.titled, seat.CivvisSolo.wide = nil, nil, nil
	end
	title("all are spent", "nil nil")
	title("with other news", "titles nil", "titles", true)
	title("beside an offer", "offers nil", "offers", true)
	spent = 2
	title("one is left", "titles true")
	seat.CivvisK.society = { turn = late, spent = 2 }
	title("which this turn's opening gave to a society", "nil nil")
	seat.CivvisK.society = { turn = late - 1, spent = 2 }
	title("one is left a turn later", "titles true")
	spent = nil
	title("it cannot be read", "titles true")
	spent, g.civic = 3, -1
	title("a civic is still to choose", "titles nil")
	g.civic = 4
	late = seat.CivvisFrames.GROUND_LOOKS_TO - 1
	title("early in a game", "titles true")
	late, me.GetGovernors = g.turn, governors
	title("rules without Governors", "titles true")
	city.builds = 0
	open("a city without a build", true)
	only("not with a city without a build", "news", false)
	city.builds, g.civic = 7, -1
	open("no civic", true)
	only("the next civic", "strike", true)
	g.civic, g.research[1] = 4, -1
	open("no research", true)
	g.research[1], me.GetTechs = 5, nil
	open("a seat that cannot be read", true)
	local cities = me.GetCities
	me.GetCities = nil
	only("not where the cities cannot be read", "news", false)
	me.GetCities = cities
	g.offer, g.studied = nil, nil
	seat.CivvisFrames.GROUND_LOOKS_TO = nil
end
stands("early again", function() end, "offers")
stands("early turns look again as ever", function() g.unit(1, 16, 1, 5, 5) end, "units")

-- The board of a look for only what was learned says so, and no other board does.
do
	local seat = g.seats[1].env
	local function asks(name, only, frame, want)
		local n = #g.asked
		seat.CivvisSolo.channel.learns(g.turn, 1, only)
		seat.CivvisSolo.channel.emit("state", { turn = g.turn, frame = frame, government = "G" }, "board " .. g.turn .. "." .. frame)
		g.draws_(50)
		local ask = g.asked[n + 1]
		check(name, ask.seat .. "@" .. ask.turn .. "." .. ask.frame .. " " .. tostring(ask.head:find(',"learned":true}', 1, true) ~= nil),
			"1@" .. g.turn .. "." .. frame .. " " .. tostring(want))
	end
	g.play(1)
	check("a turn's first board", g.asked[#g.asked].head:find("learned", 1, true), nil)
	asks("a look for what was learned", true, 1, true)
	asks("the look after it", nil, 2, false)
	g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0
	g.play(1)
	asks("a whole look", false, 1, false)
	g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0
	g.play(1)
	asks("the word of another look does not count", true, 2, false)
	g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0
end

-- The turn opens while the plan is being made. If it stands, the engine goes on.
g.play(1); g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0
g.work = 2000
local n = #g.asked
while #g.asked == n do g.draw() end
g.draws_(3)
check("it is at work", g.asked[n + 1].ahead and not g.asked[n + 1].done, true)
rows = g.play(1)
check("the same plan, finished in its turn", heads(g, n + 1):match("^[^,]+"), "1@" .. g.turn .. " ahead")
check("is the answer", rows and rows[1].verb, "NR_" .. n + 1)
check("and no board is read for it", g.seats[1].env.CivvisTiles.reading, nil)
g.close(1)

-- If not, it is finished first, because the engine cannot stop half way.
g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0
n = #g.asked
while #g.asked == n do g.draw() end
g.draws_(3)
own.x = own.x + 1
rows = g.play(1)
check("finished, then taken back", g.asked[n + 1].done and heads(g, n + 1):match("^[^,]+, 1[^,]+"), "1@" .. g.turn .. " ahead, 1@" .. g.turn .. " undo")
check("and answered anew", rows and rows[1].verb, "NR_" .. #g.asked)
g.work = 0
g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0

-- The turn opens after the early board went out and before the engine began it. The
-- board is dropped, the ground it came with is not.
local function until_(what) for _ = 1, 500 do if what() then return end; g.draw() end; error("never") end
local X, ahead = g.X, g.seats[1].env.CivvisSolo.channel
until_(function() return ahead.foreseen(g.turn) ~= nil end)
n = #g.asked
own.x = own.x + 1
g.play(1)
check("nothing to take back", heads(g, n + 1):match("^[^,]+"), "1@" .. g.turn)
local input = g.asked[n + 1].input
check("the early ground is there", input:find("ground " .. g.turn .. " early 3", 1, true) ~= nil, true)
check("before the later one", input:find("early 3", 1, true) < input:find("ground " .. g.turn .. " 1", 1, true), true)
check("and one board", select(2, input:gsub("board", "")), 1)
check("which is the last line", input:sub(-(#("board " .. g.turn) + 1)), "board " .. g.turn .. "\n")
g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0

-- The turn opens in the middle of the early read: the ground is noted as sent plot by
-- plot, so all of it goes out, and only the board is left.
until_(function() return g.seats[1].part == g.turn .. "/2" end)
n = #g.asked
g.play(1)
input = g.asked[n + 1].input
check("the read is no plan", heads(g, n + 1):match("^[^,]+"), "1@" .. g.turn)
check("all of its ground", input:find("ground " .. g.turn .. " early 3", 1, true) ~= nil, true)
check("not its board", input:find("board " .. g.turn .. " early", 1, true), nil)
g.close(1); g.play(2)

-- Not while the core works, or while the export still follows up an order of its own.
g.busy = true
n = g.seats[1].reads
g.close(2); g.turn, g.active = g.turn + 1, 0
g.draws_(100)
check("a busy core is left alone", g.seats[1].reads, n)
g.busy, g.unsettled = false, true
g.draws_(100)
check("an order under way is waited for", g.seats[1].reads, n)
g.unsettled = false
g.turn = g.turn + 1

-- An early read that fails costs the plan and nothing else.
g.badRead = true
g.draws_(100)
check("no plan", ahead.foreseen(g.turn), nil)
check("tried once", g.seats[1].reads, n + 1)
g.badRead = false
n = #g.asked
rows = g.play(1)
check("the turn is played", rows and heads(g, n + 1):match("^[^,]+"), "1@" .. g.turn)
g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0

-- A turn that never opened as ours: the plan is taken back with the next question.
g.draws_(200)
g.turn = g.turn + 1
n = #g.asked
g.draws_(200)
check("a plan nobody played", heads(g, n + 1), "1@" .. g.turn .. " ahead undo, 2@" .. g.turn .. " ahead undo")
g.play(1)
check("and the new one stands", #g.asked, n + 2)

-- While a seat's orders are carried out the next one gets on.
g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0
g.play(1)
n = #g.asked
g.draws_(100)
check("the next seat plans in the meantime", heads(g, n + 1), "2@" .. g.turn .. " ahead")
g.close(1)
g.play(2)
check("and is ready", #g.asked, n + 1)
g.draws_(100)
check("nobody who has played plans again", #g.asked, n + 1)

-- Between the last rival's turn and the person's the city-states play. The first rivals
-- of the next round use that time: as early, as good and as easily taken back.
local function minors(draws) g.active = nil; g.draws_(draws or 100) end
g.close(2)
minors()
check("the next round is begun", heads(g, n + 2), "1@" .. g.turn + 1 .. " ahead, 2@" .. g.turn + 1 .. " ahead")
g.turn = g.turn + 1
minors()
g.active = 0
g.draws_(100)
check("and not planned twice", #g.asked, n + 3)
rows = g.play(1)
check("it is the answer", rows and rows[1].verb == "NR_" .. n + 2 and g.seats[1].waited <= 2, true)
check("with nothing new", g.seats[1].env.CivvisSolo.news, nil)
minors()
check("not before the last has played", #g.asked, n + 3)
g.play(2); g.close(2)
minors()
g.turn, g.active = g.turn + 1, 0
n = #g.asked
own.x = own.x + 1
rows = g.play(1)
check("a turn that opens differently", heads(g, n + 1):match("^[^,]+"), "1@" .. g.turn .. " undo")
check("has a new answer", rows and rows[1].verb, "NR_" .. n + 1)
g.close(1)

-- A read that the person's turn interrupts goes on in it.
g.play(2)
local reads = g.seats[1].reads
X.CivvisSoloOpen, g.active = nil, nil
until_(function() return g.seats[1].part == g.turn + 1 .. "/2" end)
g.turn, g.active = g.turn + 1, 0
n = #g.asked
g.draws_(100)
check("one read over both", g.seats[1].reads, reads + 1)
check("for one plan", heads(g, n + 1), "1@" .. g.turn .. " ahead, 2@" .. g.turn .. " ahead")
g.play(1)
check("that stands", #g.asked, n + 2)
g.close(1); g.play(2)

-- What stands in the way then does not in the person's turn: an order still on its way,
-- or a World Congress that meets first.
n = #g.asked
g.unsettled = true
g.close(2)
minors()
check("an order on its way", #g.asked, n)
g.unsettled, g.turn, g.active = false, g.turn + 1, 0
g.draws_(100)
check("has come by then", heads(g, n + 1), "1@" .. g.turn .. " ahead, 2@" .. g.turn .. " ahead")
g.play(1); g.close(1); g.play(2)
-- Nor with an enemy in reach, who moves before this seat does. The others go on.
n = #g.asked
foe.x, foe.y = own.x, own.y - 8
g.close(2)
minors()
check("an enemy in reach", heads(g, n + 1), "2@" .. g.turn + 1 .. " ahead")
g.turn, g.active = g.turn + 1, 0
g.draws_(100)
check("is where it will be by then", heads(g, n + 2), "1@" .. g.turn .. " ahead")
g.play(1)
check("and that plan stands", #g.asked, n + 2)
g.close(1); g.play(2)
foe.y = own.y - 9
n = #g.asked
g.close(2)
minors()
check("one further away", heads(g, n + 1), "1@" .. g.turn + 1 .. " ahead, 2@" .. g.turn + 1 .. " ahead")
foe.x, foe.y = 90, 90
g.turn, g.active = g.turn + 1, 0
g.play(1); g.close(1); g.play(2)
n = #g.asked
g.congress = 1
g.close(2)
minors()
check("a World Congress in between", #g.asked, n)
g.congress, g.turn, g.active = 30, g.turn + 1, 0
g.draws_(100)
check("has met by then", heads(g, n + 1), "1@" .. g.turn .. " ahead, 2@" .. g.turn .. " ahead")
-- A special session starts an emergency between two turns: seat 1 has a new one, seat 2 the
-- one it had, and one that the Congress still has to vote on.
g.play(1); g.close(1); g.play(2)
g.crises = { [2] = { { EmergencyType = 3, TargetID = 5, TurnsLeft = 9, HasBegun = true } } }
n = #g.asked
g.close(2)
minors()
check("both have a plan", heads(g, n + 1), "1@" .. g.turn + 1 .. " ahead, 2@" .. g.turn + 1 .. " ahead")
g.crises = { [1] = { { EmergencyType = 3, TargetID = 5, TurnsLeft = 9, HasBegun = true } },
	[2] = { { EmergencyType = 3, TargetID = 5, TurnsLeft = 8, HasBegun = true }, { EmergencyType = 4, TargetID = 5, TurnsLeft = 9, HasBegun = false } } }
g.turn, g.active = g.turn + 1, 0
rows = g.play(1)
check("a new emergency breaks one", heads(g, n + 3), "1@" .. g.turn .. " undo")
check("and is answered", rows and rows[1].verb, "NR_" .. n + 3)
check("in the log as well", table.concat(g.log):find("emergency", 1, true) ~= nil, true)
g.close(1); g.play(2)
check("an old one does not", #g.asked, n + 3)
n = #g.asked
g.congress = 1
g.close(2)
g.congress, g.turn, g.active, g.crises = 30, g.turn + 1, 0, nil
g.draws_(100)
-- An engine that has to grow does so there: the person waits anyway.
g.play(1); g.close(1); g.play(2)
n = #g.asked
g.grow, g.grown = 1, nil
g.close(2)
minors()
check("a plan that grows", g.grown == "person" and g.asked[n + 1].done, true)
g.grow = nil
g.turn, g.active = g.turn + 1, 0
g.play(1); g.close(1); g.play(2)
g.congress = 1
g.close(2)
g.congress, g.turn, g.active = 30, g.turn + 1, 0

-- A plan that somebody has broken since it was made is made again while another rival's
-- orders are carried out, and is ready when its own turn opens.
g.draws_(200)
n = #g.asked
local second = g.units[2][1]
second.x = second.x + 1
g.play(1)
g.draws_(100)
check("a broken plan is made again", heads(g, n + 1), "2@" .. g.turn .. " ahead undo")
check("the log says so", table.concat(g.log):find("ahead seat=2 turn=" .. g.turn .. " renewed", 1, true) ~= nil, true)
g.draws_(100)
check("once", #g.asked, n + 1)
second.x = second.x + 1
g.draws_(100)
check("not over and over while those orders go out", #g.asked, n + 1)
X.CivvisSoloOpen.close = "agent"
g.draws_(100)
check("but when they are done", heads(g, n + 2), "2@" .. g.turn .. " ahead undo")
g.close(1)
rows = g.play(2)
check("the last one is the answer", rows and rows[1].verb == "NR_" .. n + 2 and g.seats[2].waited <= 2, true)
check("without another question", #g.asked, n + 2)
check("in the log", table.concat(g.log):find("ahead seat=2 turn=" .. g.turn .. " kept", 1, true) ~= nil, true)
g.close(2); g.turn, g.active = g.turn + 1, 0

-- Its turn opens while it is being made again: it goes on, or is taken back as ever.
for _, moves in ipairs({ 0, 1 }) do
	g.draws_(200)
	n = #g.asked
	second.x = second.x + 1
	g.play(1)
	g.work = 2000
	while #g.asked == n do g.draw() end
	g.draws_(2)
	check("at work on it", g.asked[n + 1].ahead and not g.asked[n + 1].done, true)
	g.close(1)
	second.x = second.x + moves
	rows = g.play(2)
	check("goes on in its turn", heads(g, n + 1), "2@" .. g.turn .. " ahead undo" .. (moves == 1 and ", 2@" .. g.turn .. " undo" or ""))
	check("and answers", rows and rows[1].verb, "NR_" .. n + 1 + moves)
	g.work = 0
	g.close(2); g.turn, g.active = g.turn + 1, 0
end

-- Civ VI can be at work for seconds before a turn begins (it weighs a rival's Great Works
-- against every place for them). A plan that is not finished goes on beside that, in the turn
-- that is opening and between two of them, and its own turn only has to take it.
for _, case in ipairs({ "opening", "between", "moved" }) do
	g.draws_(200)
	n = #g.asked
	second.x = second.x + 1
	g.play(1)
	g.work = 2000
	while #g.asked == n do g.draw() end
	g.draws_(2)
	check("half made", g.asked[n + 1].ahead and not g.asked[n + 1].done, true)
	g.close(1)
	g.busy, reads = true, g.seats[2].reads
	if case ~= "between" then X.CivvisSoloOpen, g.active = { seat = 2, turn = g.turn, person = 0 }, 2 end
	-- Not in a draw in which its agent reads the board itself.
	if case == "opening" then
		X.CivvisSoloOpen.reading = true
		g.draws_(100)
		check("not beside a board", g.asked[n + 1].done, nil)
		X.CivvisSoloOpen.reading = nil
	end
	g.draws_(20)
	check("finished while Civ VI works " .. case, g.asked[n + 1].done, true)
	g.draws_(200)
	check("nothing else is begun", #g.asked == n + 1 and g.seats[2].reads == reads, true)
	g.busy = false
	if case == "moved" then second.x = second.x + 1 end
	rows = g.play(2)
	check("its turn takes it " .. case, heads(g, n + 1), "2@" .. g.turn .. " ahead undo" .. (case == "moved" and ", 2@" .. g.turn .. " undo" or ""))
	check("as the answer", rows and rows[1].verb, "NR_" .. #g.asked)
	check("at once", case == "moved" or g.seats[2].waited <= 2, true)
	g.work = 0
	g.close(2); g.turn, g.active = g.turn + 1, 0
end
-- The rival that is next goes first, and a later one only while the core works.
do
	local h = people(world({ ours = 3 }))
	h.draws_(200)
	h.round(); h.draws_(200); h.round(); h.draws_(200)
	local from = #h.asked
	h.play(1)
	h.units[3][1].x = h.units[3][1].x + 1
	h.work = 2000
	while #h.asked == from do h.draw() end
	h.draws_(2)
	check("the third's is half made", heads(h, from + 1) == "3@" .. h.turn .. " ahead undo" and not h.asked[from + 1].done, true)
	h.close(1)
	h.X.CivvisSoloOpen, h.active = { seat = 2, turn = h.turn, person = 0 }, 2
	h.draws_(100)
	check("the core rests: the second's turn begins", h.asked[from + 1].done, nil)
	h.busy = true
	h.draws_(100)
	check("it works: the third's goes on", h.asked[from + 1].done, true)
	h.busy, h.work = false, 0
	h.play(2); h.close(2)
	local rows = h.play(3)
	check("and is ready", rows and rows[1].verb == "NR_" .. from + 1 and h.seats[3].waited <= 2, true)
	h.close(3)
end
-- A draw with that work in it is no quiet one: the turn then thinks in stretches as short as
-- ever, and the map still moves 30 times a second (60 ms a draw otherwise).
do
	local h = people(world())
	h.draws_(200)
	h.round(); h.draws_(200); h.round(); h.draws_(200)
	local from = #h.asked
	h.units[2][1].x = h.units[2][1].x + 1
	h.play(1)
	h.work = 10 ^ 7
	while #h.asked == from do h.draw() end
	h.close(1)
	local last, longest = 0, 0
	local function draws(n)
		for _ = 1, n do
			local dt = 1 / 60 + last
			local before = h.now
			h.draw(dt)
			last = h.now - before - dt
			longest = math.max(longest, last)
		end
	end
	h.X.CivvisSoloOpen, h.active, h.busy = { seat = 2, turn = h.turn, person = 0 }, 2, true
	draws(30)
	check("beside the core", longest > 0.015 and longest < 0.022, true)
	h.busy, last, longest = false, 0, 0
	check("the plan stands", h.seats[2].env.CivvisSolo.foresaw(h.seats[2].env.Players[2], 2, h.turn), true)
	draws(30)
	check("and goes on no longer a draw", longest > 0.015 and longest < 0.026, true)
end
-- An engine that fails there is a new one by the time its agent asks.
do
	local h = people(world())
	h.draws_(200)
	h.round(); h.draws_(200); h.round(); h.draws_(200)
	local from = #h.asked
	h.units[2][1].x = h.units[2][1].x + 1
	h.play(1)
	h.work = 2000
	while #h.asked == from do h.draw() end
	h.close(1)
	h.X.CivvisSoloOpen, h.active, h.busy, h.fail = { seat = 2, turn = h.turn, person = 0 }, 2, true, true
	h.draws_(100)
	check("the log says so", table.concat(h.log):find("plan ahead failed seat=2", 1, true) ~= nil, true)
	h.busy, h.fail, h.work = false, nil, 0
	local started = h.starts[2]
	local rows = h.play(2)
	check("and the turn is played", rows and rows[1].verb == "NR_" .. #h.asked and h.starts[2] == started + 1, true)
end

-- How much of a draw it takes: little while the core carries out orders, one a draw, and
-- more when it rests or has only the next rival's turn to open.
g.draws_(200)
n = #g.asked
second.x = second.x + 1
g.play(1)
g.work = 200000
while #g.asked == n do g.draw() end
local function took()
	local from = g.now
	g.draws_(5)
	return (g.now - from) / 5 - 1 / 60
end
local rests = took()
g.busy = true
local works = took()
X.CivvisSoloOpen.close = "agent"
local ends = took()
X.CivvisSoloOpen.quiet = "asked"
local asks = took()
X.CivvisSoloOpen.quiet = "closed"
local opens = took()
check("a core at rest leaves most of a draw", rests > 0.015 and rests < 0.022, true)
check("orders want short draws, but the next rival has no plan", works > 0.009 and works < 0.012, true)
check("the last ones too", ends > 0.009 and ends < 0.012 and asks > 0.009 and asks < 0.012, true)
check("the next turn opens beside a long one", opens > 0.015 and opens < 0.022, true)
g.busy, g.work = false, 0
g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0

-- The same by the computer's pace, and with a later rival's plan under way only.
do
	local function shares(dt, moved, moving, card, reading)
		local h = world({ ours = 3 })
		h.unit(1, 11, 1, 5, 5); h.unit(3, 31, 1, 30, 30)
		local two, three = h.unit(2, 41, 1, 60, 60), h.unit(3, 32, 1, 90, 90)
		h.round()
		h.draws_(300)
		h.play(1)
		h.moving = moving
		for _ = 1, 12 do h.draw(dt) end
		local late = moved == 3 and three or two
		h.work, late.x = 10 ^ 7, late.x + 1
		while #h.asked == 6 do h.draw(dt) end
		-- `took` of a draw, whose length is that of the one before with our work in it.
		local function took()
			local sum, last = 0, h.took or 0
			for n = 1, 12 do
				local from = h.now
				local draw = card and dt or dt + last
				h.draw(draw)
				last = h.now - from - draw
				if n > 2 then sum = sum + last end
			end
			h.took = last
			return sum / 10
		end
		local open, at = h.X.CivvisSoloOpen, {}
		if reading then
			open.reading = true
			for _ = 1, 12 do h.draw(reading) end
			open.reading = nil
			h.draw(reading)
		end
		took()
		at.rest = took(); h.busy = true
		at.orders = took(); open.close, open.quiet = "agent", "closed"
		at.opening = took()
		-- The city-states' turns: nobody of ours has one.
		return at
	end
	local function near(got, want) return math.abs(got - want) < 0.0025 end
	local fast = shares(1 / 120, 3)
	check("a fast computer, a later rival without a plan", near(fast.rest, 0.018) and near(fast.orders, 0.004) and near(fast.opening, 0.018), true)
	fast = shares(1 / 120, 3, nil, nil, 0.025)
	check("nor is it slow for the board that the open rival read", near(fast.rest, 0.018) and near(fast.orders, 0.004), true)
	fast = shares(1 / 60, 2)
	check("the next one", near(fast.rest, 0.018) and near(fast.orders, 0.010) and near(fast.opening, 0.018), true)
	local slow = shares(0.030, 3)
	check("a slow one works for most of a draw", near(slow.rest, 0.027) and near(slow.opening, 0.027), true)
	check("and no less beside orders than else", near(slow.orders, 0.018), true)
	slow = shares(0.030, 3, true)
	check("but less with the map in motion", near(slow.opening, 0.018), true)
	slow = shares(0.200, 2)
	check("never more than this", near(slow.orders, 0.018) and near(slow.opening, 0.036), true)
	-- It waits for the graphics side: a draw is no longer with our work in it.
	slow = shares(0.039, 3, nil, true)
	check("nor less where the draw waits for the graphics side", near(slow.rest, 0.035) and near(slow.opening, 0.035), true)
end

-- The turn opens after the plan was found broken and before its new board was read.
g.draws_(200)
n = #g.asked
second.x = second.x + 1
g.play(1)
g.busy = true
g.draws_(100)
check("no board from a busy core", #g.asked, n)
g.close(1)
g.busy = false
rows = g.play(2)
check("it is taken back", heads(g, n + 1), "2@" .. g.turn .. " undo")
check("and answered", rows and rows[1].verb, "NR_" .. n + 1)
g.close(2); g.turn, g.active = g.turn + 1, 0

-- The last orders of one rival break the plan of the next: its turn is not given back until
-- the other's board is read, and the new plan is under way or ready when that turn opens.
g.draws_(200)
n = #g.asked
check("nothing to wait for with no turn done", g.holds({ seat = 1, turn = g.turn }, 1 / 60), false)
g.play(1)
g.draws_(20)
second.x = second.x + 1
local function handOver(open)
	open.close = "agent"
	local held = 0
	for _ = 1, 400 do
		g.draw()
		if not g.holds(open, 1 / 60) then return held end
		held = held + 1
	end
end
local open = X.CivvisSoloOpen
local reads, held = g.seats[2].reads, handOver(open)
check("its turn is kept for a board", held > 1 and held < 30 and g.seats[2].reads == reads + 1, true)
check("which is with the engine", g.asked[#g.asked].head:find('"ahead":true', 1, true) ~= nil or g.seats[2].env.CivvisSolo.channel.foreseen(g.turn), true)
g.busy = true
g.draws_(20)
check("that plans beside the busy core", heads(g, n + 1), "2@" .. g.turn .. " ahead undo")
g.busy = false
g.close(1)
rows = g.play(2)
check("and has the answer", rows and rows[1].verb == "NR_" .. n + 1 and g.seats[2].waited <= 2, true)
check("the log says kept", table.concat(g.log):find("ahead seat=2 turn=" .. g.turn .. " kept", 1, true) ~= nil, true)
g.close(2); g.turn, g.active = g.turn + 1, 0
-- Not for a plan that stands, nor behind the last rival, and not long for a core that never rests.
g.draws_(200)
n = #g.asked
g.play(1)
check("a plan that stands", handOver(X.CivvisSoloOpen), 0)
g.close(1); g.play(2)
check("nobody follows", handOver(X.CivvisSoloOpen), 0)
g.close(2); g.turn, g.active = g.turn + 1, 0
g.draws_(200)
g.play(1)
second.x, g.busy = second.x + 1, true
held = handOver(X.CivvisSoloOpen)
check("a core that never rests", held > 10 and held < 30, true)
g.busy = false
check("nor asked again", handOver(X.CivvisSoloOpen), 0)
g.draws_(20)
n = #g.asked
g.close(1)
rows = g.play(2)
check("it is read in its own turn", heads(g, n + 1), "2@" .. g.turn .. " undo")
check("and answers", rows and rows[1].verb, "NR_" .. n + 1)
g.close(2); g.turn, g.active = g.turn + 1, 0
-- A rival that could not plan at all so far is read there as well.
g.draws_(200)
g.play(1); g.close(1); g.play(2)
g.crises = { [2] = {} }
g.close(2); g.turn, g.active = g.turn + 1, 0
n = #g.asked
while #g.asked == n do g.draw() end
check("only the first has a plan", heads(g, n + 1), "1@" .. g.turn .. " ahead")
g.busy = true
g.play(1)
g.busy = false
check("the second is read before its turn", handOver(X.CivvisSoloOpen) > 1, true)
g.close(1)
rows = g.play(2)
check("and planned once", heads(g, n + 1), "1@" .. g.turn .. " ahead, 2@" .. g.turn .. " ahead")
g.close(2); g.turn, g.active = g.turn + 1, 0
-- A slow computer with a still map reads for two quiet draws' time in each, the open rival
-- (`readFor`, which its agent goes by) as well as the next one whose board is waited for.
do
	local function kept(dt, moving)
		local h = world()
		h.unit(1, 11, 1, 5, 5)
		local two = h.unit(2, 41, 1, 60, 60)
		h.round(); h.draws_(300)
		h.play(1)
		h.moving = moving
		for _ = 1, 20 do h.draw(dt) end
		local open, most, held = h.X.CivvisSoloOpen, 0, 0
		two.x, open.close = two.x + 1, "agent"
		repeat
			local from = h.now
			h.draw(dt)
			most, held = math.max(most, h.now - from - dt), held + 1
		until not h.holds(open, dt) or held > 100
		return h.seats[2].reads, held, most, open.readFor
	end
	local function near(got, want) return math.abs(got - want) < 0.0045 end
	local reads, held, most, mine = kept(1 / 60)
	local all, usual = reads, held
	check("60 draws a second: the usual stretch", mine == nil and near(most, 0.020), true)
	reads, held, most, mine = kept(0.025)
	check("40: 50 ms", near(mine, 0.050) and near(most, 0.060) and reads == all and held < usual, true)
	reads, held, most, mine = kept(0.100)
	check("never more than 60", mine == 0.060 and near(most, 0.060) and reads == all and held < usual, true)
	reads, held, most, mine = kept(0.025, true)
	check("not with the map in motion", mine == nil and near(most, 0.020) and reads == all and held == usual, true)
end
do
	-- The plan of a later rival is under way: it waits for the next one's and goes on then.
	local h = world({ ours = 3 })
	h.unit(1, 11, 1, 5, 5); h.unit(3, 31, 1, 30, 30)
	local two, three = h.unit(2, 41, 1, 60, 60), h.unit(3, 32, 1, 90, 90)
	h.round()
	h.draws_(300)
	check("three plan ahead", heads(h, 4), "1@11 ahead, 2@11 ahead, 3@11 ahead")
	h.play(1)
	h.work, three.x = 3000, three.x + 1
	while #h.asked == 6 do h.draw() end
	check("the third again", heads(h, 7), "3@11 ahead undo")
	check("not done", h.asked[7].done, nil)
	two.x = two.x + 1
	local open = h.X.CivvisSoloOpen
	open.close = "agent"
	local held = 0
	h.draw()
	while h.holds(open, 1 / 60) do held = held + 1; h.draw() end
	check("the second's board first", held > 1 and h.asked[7].done, nil)
	h.draws_(2)
	check("and its plan", heads(h, 8), "2@11 ahead undo")
	h.draws_(40)
	check("then the third goes on", h.asked[7].done and h.asked[8].done and #h.asked, 8)
	h.close(1)
	local rows = h.play(2)
	check("the second answers", rows and rows[1].verb == "NR_8" and h.seats[2].waited <= 2, true)
	h.close(2)
	rows = h.play(3)
	check("so does the third", rows and rows[1].verb == "NR_7" and h.seats[3].waited <= 2, true)
	check("without another question", #h.asked, 8)
	h.close(3); h.turn, h.active = h.turn + 1, 0
	-- Nor does a wait that was given up keep the third from planning.
	h.work = 0
	h.draws_(300)
	check("three again", heads(h, 9), "1@12 ahead, 2@12 ahead, 3@12 ahead")
	h.play(1)
	h.work, three.x = 3000, three.x + 1
	while #h.asked == 11 do h.draw() end
	two.x, h.busy = two.x + 1, true
	open = h.X.CivvisSoloOpen
	open.close = "agent"
	h.draw()
	while h.holds(open, 1 / 60) do h.draw() end
	h.draws_(60)
	check("the third plans beside the busy core", heads(h, 12) == "3@12 ahead undo" and h.asked[12].done, true)
	h.busy, h.work = false, 0
	h.close(1)
	rows = h.play(2)
	check("the second in its turn", heads(h, 13) == "2@12 undo" and rows and rows[1].verb, "NR_13")
end

-- What the person's turn opens with, an emergency, breaks plans made while the city-states
-- moved. They are made again while the person plays, ahead of those that have none yet.
g.draws_(200)
g.play(1); g.close(1); g.play(2)
n = #g.asked
g.close(2)
for _ = 1, 200 do if not (g.asked[n + 1] and g.asked[n + 1].done) then g.draw() end end
g.turn, g.active, g.crises = g.turn + 1, 0, { [1] = { { EmergencyType = 7, TargetID = 5, TurnsLeft = 9, HasBegun = true } } }
check("made in between", heads(g, n + 1), "1@" .. g.turn .. " ahead")
g.draws_(100)
check("made again in time, before the second's first", heads(g, n + 1), "1@" .. g.turn .. " ahead, 1@" .. g.turn .. " ahead undo, 2@" .. g.turn .. " ahead")
g.draws_(200)
check("and no more", #g.asked, n + 3)
rows = g.play(1)
check("which stands", rows and rows[1].verb == "NR_" .. n + 2 and g.seats[1].waited <= 2, true)
g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0

-- What the person does breaks plans as well: looked at five seconds after it was made, and
-- after a new one ten seconds later, then twenty.
g.draws_(200)
n = #g.asked
local function untilAsked()
	own.hurt = own.hurt + 20
	local count, from = 0, #g.asked
	while #g.asked == from and count < 3000 do g.draw(); count = count + 1 end
	return count
end
local first, second_, third = untilAsked(), untilAsked(), untilAsked()
check("made again", heads(g, n + 1), ("1@" .. g.turn .. " ahead undo, "):rep(3):sub(1, -3))
check("five seconds after the turn's first plans", first > 60 and first <= 200, true)
check("then ten after that", second_ > 580 and second_ < 660, true)
check("then twenty", third > 1180 and third < 1260, true)
rows = g.play(1)
check("the last one stands", rows and rows[1].verb == "NR_" .. n + 3 and g.seats[1].waited <= 2, true)
g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0
-- The turn ends in the middle of such a look: nothing of it is left.
g.draws_(200)
n = #g.asked
g.slow = 0.004
g.draws_(330)
own.hurt = own.hurt + 20
g.draws_(3)
rows = g.play(1)
check("taken back or made again", rows and rows[1].verb, "NR_" .. #g.asked)
g.slow = nil
g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0

-- A look at a plan goes on over several draws. What has died by then is not touched any
-- more, no draw reads more than its share, and nothing is read while the game is busy.
do
	local h = world()
	local touched, most, before = 0, 0, 0
	local function crowd(owner, from, count, x, y)
		local all = {}
		for id = from, from + count - 1 do
			local u = h.unit(owner, id, 1, x, y)
			local kind = u.GetUnitType
			function u.GetUnitType() assert(not u.dead, "a unit that is gone was asked"); touched = touched + 1; return kind() end
			function u.GetDamage() assert(not u.dead, "a unit that is gone was asked"); return u.hurt end
			all[#all + 1] = u
		end
		return all
	end
	local mine, far = crowd(1, 100, 250, 5, 5), crowd(3, 500, 40, 50, 50)
	h.unit(2, 41, 1, 60, 60); h.city(1, 21, 5, 5)
	h.round()
	h.slow = 0.0005
	local function draws(count) for _ = 1, count do before = touched; h.draw(); most = math.max(most, touched - before) end end
	draws(600)
	h.units[1][9].x = 7
	draws(900)
	check("a crowd is planned for, and again", heads(h, 3), "1@11 ahead, 2@11 ahead, 1@11 ahead undo")
	check("its ground is read over several draws", most > 2 and most <= 32, true)
	local stale = h.seats[1].env.CivvisSolo.stale
	-- `meanwhile` gets how many of its units the first part has read.
	local function look(limit, meanwhile)
		local from = touched
		local parts, state = 1, stale(limit)
		while state == "more" and parts < 1000 do
			if parts == 2 and meanwhile then meanwhile(touched - from) end
			parts, state = parts + 1, stale(limit)
		end
		return state, parts
	end
	local state, parts = look(0.005)
	check("the plan stands", state, false)
	check("seen in parts", parts > 20 and parts < 60, true)
	state = look(0.005, function() local u = table.remove(h.units[3]); u.dead = true end)
	check("a far enemy that died meanwhile changes nothing", state, false)
	check("and nobody asked it", h.error, nil)
	h.noClock = true
	state, parts = look(0.005)
	check("without a clock as well", state, false)
	check("in few parts", parts > 4 and parts < 12, true)
	h.noClock = nil
	-- The core is at work on what the person asked for.
	h.busy = true
	local all = touched
	h.draws_(1500)
	check("nothing is read beside it", touched, all)
	h.busy = false
	h.draws_(600)
	check("but after it", touched > all, true)
	local asked = #h.asked
	look(0.005) -- the scheduler's own can be half done
	state = look(0.005, function(read) local u = table.remove(h.units[1], read + 1); u.dead = true end)
	check("one of its own that died breaks the plan", state, true)
	check("nobody asked that one either", h.error, nil)
	h.draws_(3000)
	check("and it is made again", heads(h, asked + 1), "1@11 ahead undo")
end

-- The engine's memory has to grow, which takes longer than a draw: not while the person
-- plays. The plan waits for the turn of another, or for its own, and the next seat goes on.
n = #g.asked
g.grow, g.grown = 1, nil
g.draws_(300)
check("a plan that waits, and the next", heads(g, n + 1), "1@" .. g.turn .. " ahead, 2@" .. g.turn .. " ahead")
check("it has not grown", g.grown == nil and not g.asked[n + 1].done and g.asked[n + 2].done, true)
rows = g.play(1)
check("it does in its own turn", g.grown, 1)
check("the plan is the same", rows and rows[1].verb, "NR_" .. n + 1)
g.close(1); g.play(2); g.close(2)
check("nobody was asked twice", #g.asked, n + 2)
g.turn, g.active = g.turn + 1, 0
n = #g.asked
g.grow, g.grown = 2, nil
g.draws_(300)
check("the second waits", g.asked[n + 2].ahead and g.grown, nil)
g.play(1)
g.draws_(20)
check("only until the first plays", g.grown, 1)
g.close(1)
rows = g.play(2)
check("and is ready then", rows and rows[1].verb == "NR_" .. n + 2 and g.seats[2].waited <= 2, true)
g.close(2)
g.turn, g.active = g.turn + 1, 0
n = #g.asked
g.grow, g.grown = 1, nil
g.draws_(300)
own.x = own.x + 1
rows = g.play(1)
check("one that waits can be taken back", heads(g, n + 1):match("1@" .. g.turn .. " undo") ~= nil and g.grown, 1)
check("with an answer", rows and rows[1].verb, "NR_" .. #g.asked)
g.grow = nil
g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0

-- One that waits, and its turn opens as a computer's: Civ VI did not hand it to us. The
-- engine is at work on that plan still, so nothing more is asked of it until a turn of
-- this seat's own ends the plan. The other seat goes on.
n = #g.asked
g.grow = 1
g.draws_(300)
check("half made", heads(g, n + 1) .. " " .. tostring(g.asked[n + 1].done), "1@" .. g.turn .. " ahead, 2@" .. g.turn .. " ahead nil")
g.active = 1; g.draws_(5); g.active = nil
g.turn, g.active = g.turn + 1, 0
local half, engines = n + 1, g.starts[1]
n = #g.asked
g.draws_(300)
check("only the other plans", heads(g, n + 1):find("1@", 1, true), nil)
check("and does", heads(g, n + 1):find("2@" .. g.turn .. " ahead", 1, true) ~= nil, true)
rows = g.play(1)
check("its own turn ends that plan", g.asked[half].done, true)
check("and takes it back", heads(g, n + 1):find("1@" .. g.turn .. " undo", 1, true) ~= nil and rows ~= nil, true)
check("with the same engine", g.starts[1], engines)
g.grow = nil
g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0
n = #g.asked
g.draws_(300)
check("a round later both plan ahead", heads(g, n + 1), "1@" .. g.turn .. " ahead, 2@" .. g.turn .. " ahead")
g.play(1); g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0

-- The same for the rival whose turn comes next. Beside the orders of the one before it the
-- old plan can be ended, and then it plans anew, all before its turn.
n = #g.asked
g.grow = 2
g.draws_(300)
check("half made, the second", heads(g, n + 1) .. " " .. tostring(g.asked[n + 2].done), "1@" .. g.turn .. " ahead, 2@" .. g.turn .. " ahead nil")
g.active = 1; g.draws_(5); g.active = 2; g.draws_(5); g.active = nil
g.turn, g.active = g.turn + 1, 0
half, engines = n + 2, g.starts[2]
g.draws_(300)
n = #g.asked
check("not while the person plays", g.asked[half].done, nil)
g.play(1)
g.draws_(20)
check("beside the first one's orders", g.asked[half].done, true)
check("and planned anew", heads(g, n + 1):find("2@" .. g.turn .. " ahead undo", 1, true) ~= nil, true)
g.grow = nil
g.close(1)
rows = g.play(2)
check("ready for its turn", rows ~= nil and g.seats[2].waited <= 2, true)
check("with the engine it had", g.starts[2], engines)
g.close(2); g.turn, g.active = g.turn + 1, 0
-- One that takes too long for that: its board is not read at the last moment.
n = #g.asked
while #g.asked == n do g.draw() end
g.work = 400000
while #g.asked == n + 1 do g.draw() end
check("under way, the second", heads(g, n + 1) .. " " .. tostring(g.asked[n + 2].done), "1@" .. g.turn .. " ahead, 2@" .. g.turn .. " ahead nil")
g.active = 1; g.draws_(5); g.active = 2; g.draws_(5); g.active = nil
g.turn, g.active, g.work = g.turn + 1, 0, 0
half = n + 2
g.draws_(60)
n = #g.asked
g.play(1)
reads = g.seats[2].reads
check("its turn is not kept for it", handOver(X.CivvisSoloOpen), 0)
g.draws_(40)
check("nor is its board read", g.seats[2].reads, reads)
check("or its engine asked", heads(g, n + 1):find("2@", 1, true), nil)
g.close(1)
rows = g.play(2)
check("its own turn ends that plan too", g.asked[half].done, true)
check("and answers", heads(g, n + 1):find("2@" .. g.turn .. " undo", 1, true) ~= nil and rows ~= nil, true)
check("with its engine again", g.starts[2], engines)
g.close(2); g.turn, g.active = g.turn + 1, 0
do
	-- The old plan of a later rival is under way as the next one's board is read. It waits,
	-- and then it goes on and is ended before that rival's turn.
	local h = world({ ours = 3 })
	h.unit(1, 11, 1, 5, 5); h.unit(2, 41, 1, 60, 60); h.unit(3, 31, 1, 30, 30)
	h.round()
	while #h.asked < 5 do h.draw() end
	h.work = 60000
	while #h.asked < 6 do h.draw() end
	check("the third is under way", heads(h, 4) .. " " .. tostring(h.asked[6].done), "1@11 ahead, 2@11 ahead, 3@11 ahead nil")
	for id = 1, 3 do h.active = id; h.draws_(5) end
	h.active = nil
	h.turn, h.active, h.work = h.turn + 1, 0, 0
	h.draws_(60)
	check("still", h.asked[6].done, nil)
	h.play(1)
	local open = h.X.CivvisSoloOpen
	open.close = "agent"
	h.draw()
	while h.holds(open, 1 / 60) do h.draw() end
	check("the second's board first", h.asked[6].done, nil)
	h.close(1)
	h.play(2)
	h.draws_(400)
	check("then the old plan is ended", h.asked[6].done, true)
	check("and the third plans anew", heads(h, 7):find("3@12 ahead undo", 1, true) ~= nil, true)
	h.close(2)
	local rows = h.play(3)
	check("before its turn", rows ~= nil and h.seats[3].waited <= 2 and h.starts[3], 1)
end

-- The engine fails over a plan. No turn is lost: it is a new one by its own turn, which
-- hears everything from the start. After the third time it plans no more ahead.
for time = 1, 3 do
	g.fail = true
	g.draws_(100)
	g.fail = false
	check("failed " .. time, ahead.foreseen(g.turn), nil)
	check("the map goes out whole", ahead.whole(), true)
	local engines = g.starts[1]
	rows = g.play(1)
	check("its turn is played", rows ~= nil and g.closed, nil)
	check("by a new engine", g.starts[1], engines + 1)
	g.close(1); g.play(2); g.close(2); g.turn, g.active = g.turn + 1, 0
end
n = g.seats[1].reads
g.draws_(200)
check("enough", g.seats[1].reads, n)
check("no order went out of an early read", g.error == nil or not tostring(g.error):find("an order while"), true)

-- How long a draw is held: a few milliseconds, and never the two in sixty that measure
-- the display.
do
	local h = world()
	h.unit(1, 11, 1, 5, 5); h.unit(2, 12, 1, 9, 9)
	h.round()
	h.work = 10 ^ 9
	for _ = 1, 500 do if not h.asked[3] then h.draw() end end
	-- `took` turns a draw's work into how long the display then takes for it.
	local function held(count, took)
		local most, still, late, sum = 0, 0, 0, 0
		for _ = 1, count do
			local at = h.now
			local work = 0
			h.draw(h.next or 1 / 60)
			work = h.now - at - (h.next or 1 / 60)
			h.next = took and took(work) or 1 / 60
			most, sum = math.max(most, work), sum + work
			if work < 1e-9 then still = still + 1 end
			if h.next > 0.02 then late = late + 1 end
		end
		return most, still, late, sum / count
	end
	local most, still = held(100)
	check("a few milliseconds a draw", most > 0.0025 and most < 0.006, true)
	held(2400)
	most, still = held(313)
	check("more where the display does not mind", most > 0.009 and most < 0.0112, true)
	check("a stretch of every seven is left alone", still, 25)
	-- A display that shows a draw a beat late once its work passes four milliseconds.
	local late
	most, still, late = held(3600, function(work) return work > 0.0045 and 1 / 30 or 1 / 60 end)
	check("a late display is given way to", late < 40, true)
	most, still, late = held(3600, function(work) return work > 0.0045 and 1 / 30 or 1 / 60 end)
	check("and less and less is asked of it", late < 8, true)
	-- What was learned holds when the person's next turn opens.
	local seat = h.active
	h.active = 1; h.draws_(3); h.active = seat
	most, still, late = held(1200, function(work) return work > 0.0045 and 1 / 30 or 1 / 60 end)
	check("in the next turn as well", late < 5, true)
	check("and work goes on", most > 0.0025, true)
	-- One whose draws come late now and then without us is no reason to stop.
	local beat = 0
	h.turn, h.next = h.turn, nil
	local _, _, _, mean = held(6000, function(work) beat = beat + 1; return beat % 9 == 0 and 1 / 30 or 1 / 60 end)
	check("a rough one is no reason to stop", mean > 0.004, true)
	-- A slow computer, whose draws take as much longer as we work.
	_, _, _, mean = held(6000, function(work) return 1 / 25 + work end)
	check("a slow one still gets on", mean > 0.005, true)
	-- One that waits for its graphics card: half of its draw is free.
	held(6000, function(work) return math.max(1 / 30, 0.012 + work) end)
	most = held(400, function(work) return math.max(1 / 30, 0.012 + work) end)
	check("a slow graphics card leaves room", most > 0.018 and most < 0.0215, true)
end

-- A slow computer in the first turn after loading. Most wait for the graphics side: a draw
-- takes as long with work in it as without. There nearly two thirds of it are used soon. Where
-- the work does make a draw longer, it is a quarter at most, and that is found in a second.
do
	local function slow(...)
		local h = world()
		h.unit(1, 11, 1, 5, 5); h.unit(2, 12, 1, 9, 9)
		h.round()
		local parts, last = {}, nil
		for _, part in ipairs({ ... }) do
			local seconds_, took = part[1], part[2]
			if part[3] then -- the person's next turn
				if part[3] == "new" then h.turn = h.turn + 1 end
				local seat = h.active
				h.active = 1; h.draws_(3); h.active = seat
			end
			h.work, h.enough = 10 ^ 9, part[4]
			local draws, work, time, worst, long, much, since = 0, 0, 0, 0, 0, 0, h.now
			while h.now - since < seconds_ do
				local at, dt = h.now, last or took(0)
				h.draw(dt)
				local w = h.now - at - dt
				last = took(w)
				draws, work, time, worst = draws + 1, work + w, time + last, math.max(worst, last)
				if last > took(0) * 1.3 then long = long + 1 end
				if last > took(0) * 1.35 then much = much + 1 end
			end
			parts[#parts + 1] = { share = work / time, mean = time / draws, worst = worst, long = long, much = much }
		end
		return parts
	end
	local function card(draw) return function(work) return math.max(draw, 0.005 + work) end end
	local function chip(draw) return function(work) return draw + work end end
	local p = slow({ 12, card(0.039) }, { 30, card(0.039) })
	check("the graphics side: a good part at once", p[1].share > 0.25, true)
	check("then more than half of the time", p[2].share > 0.5 and p[2].share < 0.62, true)
	check("no draw is longer for it", p[1].worst < 0.0391 and p[2].worst < 0.0391, true)
	p = slow({ 12, chip(0.039) }, { 120, chip(0.039) })
	check("the processor: a quarter longer", p[1].mean < 0.039 * 1.26 and p[2].mean < 0.039 * 1.26, true)
	-- Two parts of the first board fall into it, and the agent here takes 20 ms for each.
	check("and but two draws more, where a board is read", p[1].long <= 2 and p[2].long == 0, true)
	check("there as well it gets on", p[2].share > 0.1, true)
	p = slow({ 120, chip(0.039) }, { 12, chip(0.039), true }, { 12, card(0.039), true })
	check("what was learned holds in the next turn", p[2].mean < 0.039 * 1.26 and p[2].long <= 1, true)
	-- Nothing is learned while there is nothing to plan: a share that was never tried is not
	-- there when the work comes back.
	p = slow({ 40, chip(0.039) }, { 90, chip(0.039), false, true }, { 30, chip(0.039), "new" })
	check("a long turn without work", p[2].share < 0.02, true)
	check("and but three after that, the parts of a board", p[3].much, 3)
	-- The same computer with a fan that keeps up again, and then a hot one.
	p = slow({ 40, card(0.039) }, { 6, card(0.012) }, { 20, card(0.012) }, { 20, card(0.039) })
	check("a quicker one is not held back for long", p[2].mean < 0.018, true)
	check("nor later", p[3].mean < 0.012 * 1.2 and p[3].share > 0.3, true)
	check("and a slower one is used again", p[4].share > 0.35, true)
	-- A processor that clocks up once it has work.
	p = slow({ 10, function(work) return work > 0.001 and math.max(0.011, 0.004 + work) or 0.023 end },
		{ 30, function(work) return work > 0.001 and math.max(0.011, 0.004 + work) or 0.023 end })
	check("one that wakes up with the work is kept at it", p[1].share > 0.35 and p[2].share > 0.45, true)
	check("and its picture is quicker for it", p[2].mean < 0.0155, true)
	-- One that goes from 12 to 22 ms a draw and back by itself, as recorded. It is not our
	-- work that makes its draws longer, and it loses no share for it.
	local function restless(draw)
		local clock = 0
		return function(work)
			local pace = math.floor(clock / 5) % 2 == 0 and 0.012 or 0.022
			local took = draw(pace, work)
			clock = clock + took
			return took
		end
	end
	local function waits(pace, work) return math.max(pace, 0.004 + work) end
	p = slow({ 20, restless(waits) }, { 120, restless(waits) })
	check("a restless one keeps its share", p[1].share > 0.3 and p[2].share > 0.4, true)
	check("and its pace", p[2].mean < 0.0155 * 1.15, true)
	p = slow({ 20, restless(function(pace, work) return pace + work end) }, { 120, restless(function(pace, work) return pace + work end) })
	check("one that our work does slow is given way to", p[2].mean < 0.0155 * 1.25, true)
	check("and yet it gets on", p[2].share > 0.08, true)
	-- And at odd moments, now and then within a second, with a long draw in between.
	local function fitful(draw)
		local clock, till, pace, seed = 0, 0, 0.012, 7
		local function dice() seed = (seed * 16807) % 2147483647; return seed / 2147483647 end
		return function(work)
			if clock >= till then
				pace, till = ({ 0.012, 0.0155, 0.022 })[math.floor(dice() * 3) + 1], clock + 0.3 + 4 * dice()
			end
			local took = draw(pace, work) * (dice() < 0.02 and 2 or 1)
			clock = clock + took
			return took
		end
	end
	p = slow({ 20, fitful(waits) }, { 300, fitful(waits) })
	check("a fitful one keeps most of its share", p[2].share > 0.4, true)
	p = slow({ 20, fitful(function(pace, work) return pace + work end) }, { 300, fitful(function(pace, work) return pace + work end) })
	check("and gives way where our work does slow it", p[2].share > 0.08 and p[2].share < 0.2, true)
end

-- A game that opened in a later era counts its turns from there.
do
	local h = world({ start = 207 })
	h.turn = 217
	h.unit(1, 11, 1, 5, 5); h.unit(2, 12, 1, 9, 9)
	h.round(); h.draws_(200)
	check("a late start", heads(h), "1@10, 2@10, 1@11 ahead, 2@11 ahead")
	h.round()
	check("and it stands there too", #h.asked, 4)
end

-- A loaded game: the engines' memory is made at once, and all plan ahead from the
-- person's first turn on. The first plan tells its engine who it is and the whole map.
do
	local function loaded(set)
		set = set or {}
		set.turn = set.turn or 60
		local h = world(set)
		h.unit(1, 11, 1, 5, 5); h.unit(2, 12, 1, 9, 9)
		return h
	end
	local h = loaded()
	check("memory for both", h.prepared, "2x270")
	check("none of it is swept later", h.swept, 0)
	h.draws_(200)
	check("both plan ahead after a load", heads(h), "1@60 ahead, 2@60 ahead")
	check("they say who they are first", h.seats[1].arrived, "early")
	check("with the first plan", h.asked[1].input:find("who 1\nground 60 early 1", 1, true) ~= nil, true)
	check("on one engine each", h.starts[1] + h.starts[2], 2)
	local rows = h.play(1)
	check("the first round has its answers", rows and rows[1].verb, "NR_1")
	h.close(1); h.play(2); h.close(2)
	check("and nothing else was asked", #h.asked, 2)
	h.turn, h.active = 61, 0
	h.draws_(200)
	check("the next round goes on", heads(h, 3), "1@61 ahead, 2@61 ahead")

	-- Civ VI plays the person's seat (AutoPlay): the local player is an observer then.
	h = loaded()
	h.me = 1000; h.draws_(50)
	check("an observer has no turn to plan in", #h.asked, 0)
	h.me = nil; h.draws_(200)
	check("and the planner is still there afterwards", heads(h), "1@60 ahead, 2@60 ahead")
	-- A planner that stops gives the memory back that no engine has taken yet.
	h = loaded()
	check("set aside", h.prepared, "2x270")
	h.planner.shutdown()
	check("given back", h.prepared, nil)

	-- Broken before its turn: the engine takes it back and keeps the map.
	h = loaded()
	h.draws_(200)
	h.units[1][1].x = 6
	h.play(1)
	check("a broken first plan", heads(h, 3), "1@60 undo")
	check("has told the map", h.asked[3].input:find("early", 1, true), nil)
	check("to the same engine", h.starts[1], 1)

	-- The person ends the turn at once: one is half read, the other is planned meanwhile.
	h = loaded()
	h.draws_(2)
	h.play(1); h.draws_(20); h.close(1); h.play(2); h.close(2)
	check("a turn ended at once", heads(h), "1@60, 2@60 ahead")
	check("has the whole ground", select(2, h.asked[1].input:gsub("ground 60", "")), 3)
	check("and says who it is once", select(2, h.asked[1].input:gsub("who 1", "")), 1)

	-- Its first plan fails: a new engine in its own turn.
	h = loaded()
	h.fail = true; h.draws_(200); h.fail = nil
	h.play(1)
	check("a failed first plan", heads(h, #h.asked), "1@60")
	check("starts again", h.starts[1], 2)

	h = loaded({ tables = 1 })
	h.draws_(200)
	check("without memory no early plan", heads(h), "1@60 ahead")
	h.play(1); h.close(1); h.play(2); h.close(2)
	check("but one in its turn", heads(h), "1@60 ahead, 2@60")
	-- Seat 1 keeps its plan in the lineup, but must not take seat 2's
	-- place in the loading screen's memory budget.
	h = loaded({ defeated = 1, tables = 1 })
	check("only the surviving rival needs memory", h.prepared, "1x270")
	h.draws_(200)
	check("the survivor can plan ahead", heads(h), "2@60 ahead")
	check("no idle engine for a defeated rival", h.starts[1], nil)
	h.play(2); h.close(2)
	h.dead, h.turn, h.active = nil, 61, 0
	h.draws_(200)
	h.play(1)
	check("a liberated rival starts on its turn", heads(h), "2@60 ahead, 2@61 ahead, 1@61")
	check("liberation starts one engine", h.starts[1], 1)
	h.close(1)
	h = loaded({ defeated = 2, turn = 150 })
	check("no unused late-game reserve", h.prepared, "1x400")
	h.draws_(200)
	check("first rival still plans ahead", heads(h), "1@150 ahead")
	h = loaded({ turn = 19 })
	check("less in a young game", h.prepared, "2x208")
	h = loaded({ start = 207, turn = 217 })
	check("and in one that began late", h.prepared, "2x195")
	h.draws_(200); h.play(1)
	check("where the first plan is a rehearsal", heads(h), "1@10 ahead, 2@10 ahead, 1@10 undo")
	-- Loaded on turn 40 with one city: too young to plan ahead, but its engine is new.
	h = loaded({ turn = 40 })
	h.speed = 50; h.draws_(200); h.play(1)
	check("a young rival of a loaded game rehearses", heads(h), "1@40 ahead, 2@40 ahead, 1@40 undo")
	h = loaded({ turn = 300 })
	check("no more than it takes", h.prepared, "2x400")
end

-- An agent that cannot look ahead plays as before.
do
	local h = world({ blind = true })
	h.round(); h.draws_(200); h.round()
	check("no look, no plan", heads(h), "1@10, 2@10, 1@11, 2@11")
end

-- What a plan leaves behind is cleared in the rivals' turns, bite by bite. A clearing in
-- the person's turn would be seen, so there it waits for 192 MB.
do
	local file = assert(io.open((arg[0]:match("(.*)/[^/]*$") or ".") .. "/CivvisSolo.lua")); local text = file:read("*a"); file:close()
	local from = assert(text:find("local initialCount = ", 1, true))
	local held, steps, size = 0, 0, nil
	local env = setmetatable({ X = {}, collectgarbage = function(what, kb)
		if what == "count" then return held end
		steps, size = steps + 1, kb
	end }, { __index = _G })
	setfenv(assert(loadstring(text:sub(from, assert(text:find("\nlocal function clear(seat)", from, true))))), env)()
	local function bites(mb, playing) held, steps = mb * 1024, 0; env.X.CivvisSoloTidy(playing); return steps end
	check("a little stays", bites(15, false), 0)
	check("a rival's turn clears", bites(17, false), 1)
	check("the person's does not", bites(17, true), 0)
	check("nor what nine rivals leave", bites(190, true), 0)
	check("a flood is cleared at once", bites(193, true), 1)
	check("in bites nobody sees", size, 1024)
	-- 100 draws of 64 MB are a whole clearing. A round on a slow computer has 700 draws.
	bites(17, false); check("a small bite", size, 8 * 1024)
	bites(64, false); check("larger with more to clear", size, 16 * 1024)
	bites(400, false); check("as long as it grows", size, 56 * 1024)
	bites(900, false); check("but never long", size, 64 * 1024)
end

print(string.format("solo_ahead_test: %d checks, %d failures", checks, failures))
os.exit(failures == 0 and 0 or 1)
