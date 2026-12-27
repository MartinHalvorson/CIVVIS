-- Hotseat: a turn that founds a city waits for the city before it ends
-- (`CivvisFrames.noteFounding` / `CivvisFrames.awaitFounding`).
--
-- The bug, from the owner's hot-seat records of 2026-11-28 (`open3-fortify`
-- seat p2 turn 5): frame 0 sent FOUND_CITY and a FORTIFY; in the same tick
-- the units-blocker answer parked the units, ran `driveProduction` with no
-- city yet (`production_retry:0`) and asked for the end of the turn
-- (`dismissed forced:true same_pass:true`). The next tick's
-- `repairProduction` opened a production frame; its answer was never applied
-- and the new capital built nothing that turn.
--
-- Loads the SHIPPED `CivvisControlAgent.lua` on the `hotseat_pulse_tick_test`
-- host (a controllable UI clock, turn and turn-active flag; FOUND_CITY
-- consumes the settler, and the CITY appears only when the test adds it, as
-- the engine adds it on a later tick), with an `ENDTURN_BLOCKING_UNITS`
-- blocker standing, and drives the real turn loop through the game-core
-- publish callback and the HUD's peek pulse. Checked:
--   1. found applied, no city yet: the turn is held, no blocker is answered
--      and no end is asked; the peek pulse ticks the held seat;
--   2. the city appears: `founding_hold` (not timed out), the production
--      frame opens on that tick, and the end is asked only after that frame's
--      answer is applied;
--   3. the city never appears: the hold gives up after
--      `FOUNDING_HOLD_SECONDS`, says so (`timed_out`), and the turn ends;
--   4. a refused found owes no city: no hold;
--   5. outside hotseat (the ladder): no stamp, no hold, the end in the same
--      pass as before.
--   6. a replan can see the new city and the same Settler still in the
--      founding operation. Only that confirmed founder leaves the board:
--      on the ladder, at a Hot Seat table and for a Single Player rival.
--
-- Run: lua5.1 tools/civ6_control/mod/founding_hold_test.lua

world = { turn = 5, paused = false, active = true, blocker = 0, sent = false }
local here = arg[0]:match("(.*)/[^/]*$") or "."
local say = print
-- The agent prints every record; only this test's lines are wanted.
print = function() end

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

local EXPORTS = { CivvisApplyOrders = true, CivvisQueue = true, CivvisResolveActions = true,
                  CivvisFrames = true, CivvisTiles = true, CivvisLedger = true, CivvisBoard = true,
                  CivvisExportTiles = true, CivvisOrdersReady = true, CivvisFetchOrders = true,
                  CivvisApplyOrder = true, CivvisBeginTurn = true, CivvisSettleTurn = true,
                  CivvisSurvey = true, CivvisClock = true }
local LOG = {}
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
-- `TickEvery = 1`: every publish batch is a controller tick, so the test
-- counts ticks rather than batches. Not `--fast-turns`: the pulse's own
-- ticks (`pulseTickDue`) stay out of the count.
CivvisControlConfig = { Hotseat = true, HotseatFastTurns = false, HotseatSeat = 0, Rehost = false,
                        ReplanFrames = 2, ExportState = false, TileExportEvery = 25,
                        TickEvery = 1, OrdersPollTicks = 1, CombatFramePolls = 20,
                        OrdersWaitPolls = 40, OrderQueueGraceTicks = 30, OrderQueueMaxTicks = 240,
                        CivvisDecides = true, OrdersDb = "/tmp/fake.sqlite", RunTag = "test-run" }
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y", FOUND_CITY = "UNITOPERATION_FOUND_CITY" }
UnitCommandTypes = {}
OperationResultsTypes = { ALL = 1 }
UnitOperationResults = { FAILURE_REASONS = "reasons" }

local W, H = 8, 4
local function key(x, y) return y * W + x end
local function plotObject(x, y)
	return {
		GetX = function() return x end, GetY = function() return y end,
		GetOwner = function() return -1 end,
		GetTerrainType = function() return -1 end, GetFeatureType = function() return -1 end,
		GetResourceType = function() return -1 end, GetImprovementType = function() return -1 end,
		GetDistrictType = function() return -1 end, GetWonderType = function() return -1 end,
		GetRouteType = function() return -1 end, GetContinentType = function() return -1 end,
		IsWater = function() return false end, IsImpassable = function() return false end,
		IsFreshWater = function() return false end, IsRiver = function() return false end,
		IsWOfRiver = function() return false end, IsNWOfRiver = function() return false end,
		IsNEOfRiver = function() return false end, IsRoutePillaged = function() return false end,
		IsImprovementPillaged = function() return false end,
	}
end
local function dist(x1, y1, x2, y2) return math.max(math.abs(x1 - x2), math.abs(y1 - y2)) end
Map = { GetPlotDistance = function(x1, y1, x2, y2) return dist(x1, y1, x2, y2) end,
        GetGridSize = function() return W, H end,
        GetPlot = function(x, y) return plotObject(x, y) end,
        GetPlotIndex = function(x, y) return key(x, y) end,
        GetPlotByIndex = function(index) return plotObject(index % W, math.floor(index / W)) end,
        GetAdjacentPlot = function() return nil end }
TerrainManager = { GetCoastalLowlandType = function() return -1 end }
local function emptyTable()
	return setmetatable({}, {
		__index = function() return nil end,
		__call = function() return function() return nil end end,
	})
end
GameInfo = setmetatable({}, { __index = function(_, k)
	if k == "UnitOperations" or k == "UnitCommands" then
		return setmetatable({}, { __index = function(_, name) return { Hash = name } end })
	end
	if k == "Units" then
		return setmetatable({}, { __index = function(_, name)
			if name == "UNIT_SETTLER" then return { UnitType = name, Combat = 0, RangedCombat = 0 } end
			return { UnitType = name, Combat = 20, RangedCombat = 0 }
		end })
	end
	return emptyTable()
end })
local channel = { ready = {}, orders = {} }
DB = { Query = function(sql)
	if sql == "SELECT count(*) AS n FROM civvis.ready" then return { { n = #channel.ready } } end
	if sql:find("civvis.ready", 1, true) then return channel.ready end
	if sql:find("kind = 'retire'", 1, true) then return {} end
	if sql:find("civvis.orders", 1, true) then return channel.orders end
	return {}
end }
setmetatable(_G, { __index = function(_, k)
	if EXPORTS[k] then return rawget(_G, k) end
	return stub()
end })

-- ---------------------------------------------------------------- fake host
-- FOUND_CITY consumes the settler; the city is NOT added here: the engine
-- adds it on a later tick, and the test says when (`addCity`).
local host = { units = {}, ops = {}, founded = {}, cities = {}, endRequests = {} }
local PID = 0
local function unitObject(u)
	return {
		GetID = function() return u.id end, GetX = function() return u.x end, GetY = function() return u.y end,
		GetMovesRemaining = function() return u.moves end, GetUnitType = function() return u.kind end,
		GetType = function() return u.kind end, GetDamage = function() return 0 end,
		GetGreatPerson = function() return nil end, GetFortifyTurns = function() return 0 end,
		GetFormationUnitCount = function() return 1 end,
		GetAttacksRemaining = function() return 1 end,
		GetComponentID = function() return { player = 0, id = u.id } end,
	}
end
UnitManager = {
	GetUnit = function(pid, id)
		local u = host.units[id]
		if u == nil or u.gone then return nil end
		return unitObject(u)
	end,
	CanStartOperation = function(unit, hash)
		local u = host.units[unit.GetID()]
		if hash == "UNITOPERATION_FOUND_CITY" and (u.moves or 0) <= 0 then return false end
		return true
	end,
	RequestOperation = function(unit, hash, params)
		local u = host.units[unit.GetID()]
		host.ops[#host.ops + 1] = { id = u.id, op = hash }
		if hash == "UNITOPERATION_FOUND_CITY" then
			host.founded[#host.founded + 1] = { id = u.id, x = u.x, y = u.y }
			u.gone = true
		elseif hash == "UNITOPERATION_FORTIFY" then
			u.moves = 0
		end
	end,
	GetMoveToPathEx = function() return { plots = {}, turns = {} } end,
	CanStartCommand = function() return false end, RequestCommand = function() end,
}
local function members(list)
	return function()
		local i = 0
		return function() i = i + 1; if list[i] == nil then return nil end; return i, list[i] end
	end
end
-- A city's queue reads `producing` (0: nothing). Leave absent city and
-- player services nil so the board export can skip them. An infinitely
-- indexable stub also has an infinitely long list of districts.
local function cityObject(c)
	local queue = {
		GetCurrentProductionTypeHash = function() return c.producing end,
	}
	return {
		GetID = function() return c.id end, GetX = function() return c.x end, GetY = function() return c.y end,
		GetOwner = function() return PID end,
		GetBuildQueue = function() return queue end,
	}
end
local function addCity(id, x, y)
	local c = { id = id, x = x, y = y, producing = 0 }
	host.cities[#host.cities + 1] = c
	return c
end
local player = {
	GetUnits = function()
		local objs = {}
		for _, u in pairs(host.units) do if not u.gone then objs[#objs + 1] = unitObject(u) end end
		table.sort(objs, function(a, b) return a.GetID() < b.GetID() end)
		return { Members = members(objs) }
	end,
	GetCities = function()
		local objs = {}
		for _, c in ipairs(host.cities) do objs[#objs + 1] = cityObject(c) end
		return { Members = members(objs) }
	end,
	GetDiplomacy = function() return { IsAtWarWith = function() return false end } end,
	GetResources = function() return { IsResourceVisible = function() return false end } end,
	GetScore = function() return 0 end,
	GetTreasury = function() return { GetGoldBalance = function() return 0 end } end,
	IsTurnActive = function() return world.active end,
}
Players = setmetatable({}, { __index = function(_, pid)
	if pid == PID then return player end
	return setmetatable({ IsBarbarian = function() return true end,
		GetUnits = function() return { Members = members({}) } end,
		GetCities = function() return { Members = members({}) } end }, { __index = function() return stub() end })
end })
PlayerManager = { GetAliveIDs = function() return { PID, 63 } end, GetAliveMajorIDs = function() return { PID } end }
PlayersVisibility = setmetatable({}, { __index = function()
	return { IsVisible = function() return true end, IsRevealed = function() return true end }
end })
Game = { GetLocalPlayer = function() return PID end, GetCurrentGameTurn = function() return world.turn end }
GameConfiguration = { IsPaused = function() return world.paused end }
-- The engine's blocker as the agent reads it: `world.blocker`.
local UNITS = 101
EndTurnBlockingTypes = { NO_ENDTURN_BLOCKING = 0, ENDTURN_BLOCKING_UNITS = UNITS }
NotificationManager = {
	GetFirstEndTurnBlocking = function() return world.blocker end,
	FindEndTurnBlocking = function() return nil end,
}
CombatManager = { SimulateAttackInto = function() return nil end }
Locale = { Lookup = function(s) return tostring(s) end }
ActionTypes = { ACTION_ENDTURN = "ACTION_ENDTURN" }

local clock = 100.0
UI = setmetatable({
	GetElapsedTime = function() return clock end,
	HasSentTurnComplete = function() return world.sent end,
	RequestAction = function(action, params)
		if action == "ACTION_ENDTURN" then
			local q = rawget(_G, "CivvisQueue")
			host.endRequests[#host.endRequests + 1] = { turn = world.turn, at = #LOG, params = params,
				tick = q and q.controllerTicks or nil }
		end
	end,
}, { __index = function() return stub() end })
local handlers = {}
Events = setmetatable({}, { __index = function(_, name)
	return { Add = function(handler) handlers[name] = handler end }
end })
local luaHandlers = {}
LuaEvents = setmetatable({}, { __index = function(_, name)
	return { Add = function(handler) luaHandlers[name] = handler end }
end })
local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtime_err = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtime_err))

local frames = rawget(_G, "CivvisFrames")
local queue = rawget(_G, "CivvisQueue")
rawget(_G, "CivvisResolveActions")()
assert(type(frames) == "table", "CivvisFrames is not exported")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		say(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		say(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function events(kind, needle)
	local out = {}
	for i, l in ipairs(LOG) do
		if l:find('"kind":"' .. kind .. '"', 1, true) and (needle == nil or l:find(needle)) then
			out[#out + 1] = i
		end
	end
	return out
end
local function count(kind, needle) return #events(kind, needle) end
-- A needle for `"name":value` wherever the field sits (keys are sorted, so it
-- can end the record).
local function is(name, value) return '"' .. name .. '":' .. value .. '[,}]' end
local function field(line, name)
	return line and line:match('"' .. name .. '":([^,}]+)') or nil
end
local function lastLine(kind)
	local found = events(kind)
	return found[#found] and LOG[found[#found]] or nil
end
local function row(seq, subject, verb, x, y, frame)
	return { seq = seq, kind = "unit", subject = subject, verb = verb, x = x, y = y, frame = frame }
end
local function answer(turn, frame, rows)
	channel.ready = { { run = "test-run", turn = turn, count = #rows, frame = frame } }
	channel.orders = rows
end
local publish = handlers.GameCoreEventPublishComplete
local uiPeek = luaHandlers.CivvisControlPeek
check("the game-core tick is registered", type(publish), "function")
check("the peek pulse is registered", type(uiPeek), "function")
local function ticks() return queue.controllerTicks or 0 end
-- One game-core tick, `dt` seconds of UI clock after the last.
local function step(dt) clock = clock + (dt or 0.05); publish() end
-- The LOG index of the `orders` record of (turn, frame), or nil.
local function ordersFor(turn, frame)
	for _, i in ipairs(events("orders")) do
		if LOG[i]:find(is("turn", turn)) and LOG[i]:find(is("frame", frame)) then
			return i
		end
	end
	return nil
end
-- Tick until `done()` or `limit` ticks; the number of ticks taken.
local function until_(done, limit, dt)
	for n = 1, limit do
		step(dt)
		if done() then return n end
	end
	return nil
end
local function firstEnd(turn)
	for _, r in ipairs(host.endRequests) do if r.turn == turn then return r end end
	return nil
end
local function endsAsked(turn)
	local n = 0
	for _, r in ipairs(host.endRequests) do if r.turn == turn then n = n + 1 end end
	return n
end
-- A fresh turn with a settler and a warrior; the units blocker stands, as on
-- the recorded turn (the warrior's FORTIFY does not clear it).
local function newTurn(turn, settlerMoves)
	world.turn, world.sent, world.blocker = turn, false, UNITS
	host.units = {
		[10 + turn] = { id = 10 + turn, kind = "UNIT_SETTLER", x = 2, y = 1, moves = settlerMoves or 2 },
		[50 + turn] = { id = 50 + turn, kind = "UNIT_WARRIOR", x = 3, y = 1, moves = 2 },
	}
	host.ops = {}
	channel.ready, channel.orders = {}, {}
	-- The turn opens and its board goes out; nothing is answered yet.
	for _ = 1, 3 do step(0.05) end
end
local function foundAndFortify(turn)
	answer(turn, 0, { row(0, 10 + turn, "FOUND_CITY", 2, 1, 0), row(1, 50 + turn, "FORTIFY", nil, nil, 0) })
	return until_(function() return ordersFor(turn, 0) ~= nil end, 20)
end

-- Start the controller (seat claimed, actions resolved).
host.units = {}
for _ = 1, 3 do publish() end

-- ------------------------------------------------------------------ 1 + 2
-- Turn 5, the capital: found applied, no city yet.
newTurn(5)
check("1. frame 0's answer is applied", foundAndFortify(5) ~= nil, true)
check("…the settler founded", #host.founded, 1)
check("…the turn's count before the found is stamped", frames.founding ~= nil and frames.founding.cities, 0)
check("…one city owed", frames.founding ~= nil and frames.founding.placed, 1)
for _ = 1, 6 do step(0.05) end
check("1. no city yet: no end asked", endsAsked(5), 0)
check("…no end submitted", queue.endTurnSubmittedTurn == 5, false)
check("…the units blocker not answered", count("dismissed", is("turn", 5)), 0)
check("…no production frame yet", count("replan_frame", '"reason":"production"'), 0)
check("…no founding_hold yet", count("founding_hold"), 0)
check("…the hold asks the peek pulse for a tick", frames.wakeHeld, true)
local before = ticks()
clock = clock + 0.02; uiPeek()
check("1. the peek pulse ticks the held seat", ticks() - before, 1)
check("…still held (no end asked)", endsAsked(5), 0)

-- The engine adds the city.
local capital = addCity(65536, 2, 1)
step(0.05)
check("2. the city stands: founding_hold once", count("founding_hold"), 1)
local hold = lastLine("founding_hold")
check("…not timed out", field(hold, "timed_out"), "false")
check("…held some ticks", tonumber(field(hold, "held_ticks") or "0") >= 6, true)
check("…held under the bound", tonumber(field(hold, "held_ms") or "-1") < frames.FOUNDING_HOLD_SECONDS * 1000, true)
check("…counted the city", field(hold, "cities"), "1")
check("2. the production frame opens on that tick", count("replan_frame", '"reason":"production"'), 1)
check("…and no end is asked with it", endsAsked(5), 0)
check("…the peek wake is off", frames.wakeHeld, false)
-- The decider answers frame 1 (the produce row is modelled as the host
-- queue taking the item once the answer is applied).
answer(5, 1, { row(0, 50 + 5, "FORTIFY", nil, nil, 1) })
check("2. frame 1's answer is applied", until_(function() return ordersFor(5, 1) ~= nil end, 20) ~= nil, true)
check("…no end before it", endsAsked(5), 0)
capital.producing = 7
check("2. then the turn ends", until_(function() return endsAsked(5) > 0 end, 40) ~= nil, true)
local forced = events("dismissed", is("turn", 5))
check("…through the units blocker's forced answer", #forced >= 1, true)
check("…after frame 1's orders", forced[1] ~= nil and forced[1] > ordersFor(5, 1), true)
check("…still one founding_hold", count("founding_hold"), 1)

-- ---------------------------------------------------------------------- 3
-- Turn 6: a second city is founded and never appears.
capital.producing = 7
newTurn(6)
check("3. frame 0's answer is applied", foundAndFortify(6) ~= nil, true)
check("…stamped from one city", frames.founding.cities, 1)
local heldFrom = clock
local took = until_(function() return endsAsked(6) > 0 end, 80, 0.05)
check("3. the turn ends anyway", took ~= nil, true)
check("…not before the bound", clock - heldFrom >= frames.FOUNDING_HOLD_SECONDS, true)
check("…nor long after it", clock - heldFrom < frames.FOUNDING_HOLD_SECONDS + 0.75, true)
check("3. founding_hold says it ran out", count("founding_hold", is("turn", 6)), 1)
local ran_out = lastLine("founding_hold")
check("…timed_out", field(ran_out, "timed_out"), "true")
check("…held about the bound", tonumber(field(ran_out, "held_ms") or "0") >= frames.FOUNDING_HOLD_SECONDS * 1000, true)
check("…the count did not rise", field(ran_out, "cities"), "1")

-- ---------------------------------------------------------------------- 4
-- Turn 7: the settler has no movement; the found is refused: no hold.
newTurn(7, 0)
check("4. frame 0's answer is applied", foundAndFortify(7) ~= nil, true)
check("…the found refused", count("found_refused", is("turn", 7)), 1)
check("…nothing owed", frames.founding.turn == 7 and frames.founding.placed, 0)
check("4. the turn ends with no hold", until_(function() return endsAsked(7) > 0 end, 10) ~= nil, true)
check("…no founding_hold", count("founding_hold", is("turn", 7)), 0)

-- ---------------------------------------------------------------------- 5
-- Turn 8, outside hotseat (the ladder): the found is not stamped and the
-- units blocker forces the end in the same pass, exactly as before.
CivvisControlConfig.Hotseat = false
capital.x = 5  -- leave the new founding site free
newTurn(8)
check("5. ladder: frame 0's answer is applied", foundAndFortify(8) ~= nil, true)
check("…the settler founded", #host.founded, 3)
check("…no stamp for this turn", frames.founding.turn == 8, false)
-- `settleTurn` takes one more tick after an applied answer; the units
-- blocker's answer forces the end on that tick (the recorded bug's pass).
local appliedAt = ticks()
until_(function() return endsAsked(8) > 0 end, 5)
check("5. ladder: the end is asked on the next tick, with no wait for the city",
	firstEnd(8) ~= nil and firstEnd(8).tick - appliedAt, 1)
check("…through the units blocker's same-pass forced answer",
	count("dismissed", is("turn", 8)) == 1 and #events("dismissed", '"same_pass":true') == 4, true)
check("…no founding_hold", count("founding_hold", is("turn", 8)), 0)

-- civvis-t11-20261206T060847Z, t1 frame 1. Members() still returns the
-- founder until the removal event, even though the new city already stands.
local export = rawget(_G, "CivvisExportState")
CivvisControlConfig.ExportState = true
local function board(turn)
	local before = count("state")
	export(player, PID, turn, 1)
	assert(count("state") == before + 1)
	return lastLine("state")
end
local function present(line, id, collection)
	local rows = assert(line:match('"' .. (collection or "units") .. '":(%b[])'))
	return rows:find(is("id", id)) ~= nil
end
ActivityTypes = { ACTIVITY_OPERATION = 80, ACTIVITY_AWAKE = 81 }
UnitManager.GetActivityType = function(unit)
	return host.units[unit.GetID()].activity
end
local founder = host.units[18]
founder.gone, founder.activity = false, ActivityTypes.ACTIVITY_OPERATION
check("6. a request alone leaves its Settler visible", present(board(8), 18), true)
-- The first city and its Settler often share the same numerical ID.
local town = addCity(18, 2, 1)
host.units[19] = { id = 19, kind = "UNIT_SETTLER", x = 2, y = 1, moves = 2,
	activity = ActivityTypes.ACTIVITY_OPERATION }
local confirmed = board(8)
check("the new city stands", present(confirmed, town.id, "cities"), true)
check("the same operation's founder has been consumed", present(confirmed, 18), false)
check("the escort remains", present(confirmed, 58), true)
check("a different Settler on the same city remains", present(confirmed, 19), true)
host.units[19].moves = 0
local refused = CivvisApplyOrder(player, PID, row(0, 19, "FOUND_CITY", 2, 1, 1), 8)
check("a second request was refused", refused, false)
check("a refusal does not consume a Settler", present(board(8), 19), true)
check("the first request still applies", present(board(8), 18), false)
founder.activity = ActivityTypes.ACTIVITY_AWAKE
check("an awake Settler remains", present(board(8), 18), true)
founder.activity, founder.x = ActivityTypes.ACTIVITY_OPERATION, capital.x
check("another city does not confirm this site's request", present(board(8), 18), true)
founder.x = town.x
founder.activity = nil
check("an unknown activity leaves the Settler visible", present(board(8), 18), true)
founder.activity = ActivityTypes.ACTIVITY_OPERATION
check("the next turn does not inherit the request", present(board(9), 18), true)

-- The opening of vw-quick-20261208T091155Z, seat 3: the second look sent the
-- Settler of the capital, and with it the Warrior, one tile north.
CivvisControlConfig.Hotseat = true
for turn = 10, 11 do
	local solo = turn == 11
	local name = solo and "Single Player rival: " or "Hot Seat: "
	CivvisControlConfig.SoloSeat, CivvisControlConfig.ExportState = solo, false
	host.cities = { capital }
	newTurn(turn)
	check(name .. "the found is applied", foundAndFortify(turn) ~= nil, true)
	CivvisControlConfig.ExportState = true
	local id = 10 + turn
	host.units[id].gone, host.units[id].activity = false, ActivityTypes.ACTIVITY_OPERATION
	check(name .. "a request alone leaves its Settler visible", present(board(turn), id), true)
	addCity(id, 2, 1)
	check(name .. "its founder has been consumed", present(board(turn), id), false)
	check(name .. "the escort remains", present(board(turn), 50 + turn), true)
end

if failures > 0 then
	say(string.format("\n%d check(s) failed", failures))
	os.exit(1)
end
say("\nall founding-hold checks passed")
