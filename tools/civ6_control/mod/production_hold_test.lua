-- Hotseat: a production blocker waits for its production frame before the
-- turn ends (`CivvisFrames.awaitProduction`).
--
-- The bug, from check game playcopy-68e7-0419Z (main 68e7d0e3), seat p3
-- turn 9: the opening board showed the capital on UNIT_SLINGER with 1 turn
-- left; the Slinger finished after that board went out and the engine raised
-- `ENDTURN_BLOCKING_PRODUCTION`, but on the tick that settled the turn the
-- queue still read the Slinger, so `repairProduction` opened nothing, the
-- blocker was answered `civvis_complete` and the plain end went out. On the
-- next tick the queue read empty and `replan_frame frame 1 reason
-- production` opened; the decider's `produce UNIT_SETTLER` was never applied
-- and the capital built nothing that turn.
--
-- Loads the SHIPPED `CivvisControlAgent.lua` on the `founding_hold_test` host
-- (itself the `hotseat_pulse_tick_test` host): the test says what the first
-- end-turn blocker is and what each city's queue reads, and drives the real
-- turn loop through the game-core publish callback and the HUD peek pulse.
-- Checked:
--   1. the production blocker stands while the queue still reads the old
--      build: held, no blocker answered, no end asked; the peek pulse ticks
--      the held seat;
--   2. the queue reads empty: the production frame opens on that tick; its
--      answer is applied; once the blocker clears, one `production_hold`
--      (`outcome: cleared`, one frame inside it) and only then the end;
--   3. the queue never reads empty: the hold gives up after
--      `PRODUCTION_HOLD_SECONDS`, says so (`timed_out`), and the turn goes on
--      as before (`blocked civvis_complete`, the end asked);
--   4. two production frames whose answers leave the queue empty spend the
--      repair budget: no hold past it, the end asked;
--   5. outside hotseat (the ladder): no generic production-blocker hold;
--   6. after the final native T9 frame, an adjacent city blow waits for
--      settlement and the new city's production answer before End Turn.
--
-- Run: lua5.1 tools/civ6_control/mod/production_hold_test.lua

world = { turn = 9, paused = false, active = true, blocker = 0, sent = false }
ComponentType = { UNIT = "UNIT", DISTRICT = "DISTRICT" }
CombatVisType = { ATTACKER = 1, DEFENDER = 2 }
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
		GetOwner = function() return world.cityTarget and x == 4 and y == 1 and world.cityTarget or -1 end,
		IsCity = function() return world.cityTarget ~= nil and x == 4 and y == 1 end,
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
	if k == "Types" then
		return { UNIT_ROCKET_ARTILLERY = { Hash = 9, Kind = "KIND_UNIT", Type = "UNIT_ROCKET_ARTILLERY" } }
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
		if hash == "UNITOPERATION_MOVE_TO" and world.refuseAttack then return false end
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
-- A city's queue reads `producing` (0: nothing).
local function cityObject(c)
	local queue = setmetatable({
		GetCurrentProductionTypeHash = function() return c.producing end,
		CanProduce = function(_, hash) return hash == 9 end,
	}, { __index = function() return stub() end })
	return setmetatable({
		GetID = function() return c.id end, GetX = function() return c.x end, GetY = function() return c.y end,
		GetOwner = function() return PID end,
		GetBuildQueue = function() return queue end,
	}, { __index = function() return stub() end })
end
local function addCity(id, x, y)
	local c = { id = id, x = x, y = y, producing = 0 }
	host.cities[#host.cities + 1] = c
	return c
end
local player = setmetatable({
	GetUnits = function()
		local objs = {}
		for _, u in pairs(host.units) do if not u.gone then objs[#objs + 1] = unitObject(u) end end
		table.sort(objs, function(a, b) return a.GetID() < b.GetID() end)
		return { Members = members(objs) }
	end,
	GetCities = function()
		local objs = {}
		for _, c in ipairs(host.cities) do objs[#objs + 1] = cityObject(c) end
		return { Members = members(objs), FindID = function(_, id)
			for _, c in ipairs(host.cities) do if c.id == id then return cityObject(c) end end
		end }
	end,
	GetDiplomacy = function() return { IsAtWarWith = function() return false end } end,
	GetResources = function() return { IsResourceVisible = function() return false end } end,
	GetScore = function() return 0 end,
	GetTreasury = function() return { GetGoldBalance = function() return 0 end } end,
	IsTurnActive = function() return world.active end,
}, { __index = function() return stub() end })
Players = setmetatable({}, { __index = function(_, pid)
	if pid == PID then return player end
	return setmetatable({ IsBarbarian = function() return true end,
		GetUnits = function() return { Members = members({}) } end,
		GetCities = function() return { Members = members({}) } end,
		GetDistricts = function() return { FindID = function(_, id)
			if pid == 62 and id == 327682 and world.cityTarget == 62 then
				return { GetX = function() return 4 end, GetY = function() return 1 end,
					GetMaxDamage = function() return 200 end, GetDamage = function() return 160 end }
			end
		end } end }, { __index = function() return stub() end })
end })
PlayerManager = { GetAliveIDs = function() return { PID, 63 } end,
                  GetAliveMajorIDs = function() return world.nativeDuel and { PID, 1 } or { PID } end }
PlayersVisibility = setmetatable({}, { __index = function()
	return { IsVisible = function() return true end, IsRevealed = function() return true end }
end })
Game = { GetLocalPlayer = function() return PID end, GetCurrentGameTurn = function() return world.turn end,
         IsVictoryEnabled = function(name)
	         return name == "VICTORY_CONQUEST" or name == "VICTORY_SCORE"
         end }
GameConfiguration = { IsPaused = function() return world.paused end }
-- The engine's blocker as the agent reads it: `world.blocker`.
local UNITS, PRODUCTION, NONE = 101, 102, 0
EndTurnBlockingTypes = { NO_ENDTURN_BLOCKING = NONE, ENDTURN_BLOCKING_UNITS = UNITS,
                         ENDTURN_BLOCKING_PRODUCTION = PRODUCTION }
NotificationManager = {
	GetFirstEndTurnBlocking = function() return world.blocker end,
	FindEndTurnBlocking = function() return nil end,
}
CombatManager = { SimulateAttackInto = function() return nil end }
Locale = { Lookup = function(s) return tostring(s) end }
ActionTypes = { ACTION_ENDTURN = "ACTION_ENDTURN" }

CityOperationTypes = { BUILD = "BUILD", PARAM_QUEUE_DESTINATION_LOCATION = "place",
	PARAM_INSERT_MODE = "insert", VALUE_REPLACE_AT = "REPLACE_AT", PARAM_UNIT_TYPE = "unit" }
CityManager = { RequestOperation = function(city, op, params)
	for _, c in ipairs(host.cities) do
		if c.id == city:GetID() and op == "BUILD" and params.insert == "REPLACE_AT" then
			c.producing, c.producedAt = params.unit, #LOG;
			world.blocker = NONE;
		end
	end
end }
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
-- A fresh turn: one city and one warrior; no blocker yet.
local capital = addCity(65536, 2, 1)
local function newTurn(turn, producing)
	world.turn, world.sent, world.blocker = turn, false, NONE
	host.units = { [50 + turn] = { id = 50 + turn, kind = "UNIT_WARRIOR", x = 3, y = 1, moves = 2 } }
	host.ops = {}
	capital.producing = producing
	channel.ready, channel.orders = {}, {}
	-- The turn opens and its board goes out; nothing is answered yet.
	for _ = 1, 3 do step(0.05) end
end
-- Frame `frame`'s answer: the warrior fortifies. Ticks until its `orders`
-- record; the LOG index of that record, or nil.
local function fortify(turn, frame)
	answer(turn, frame, { row(0, 50 + turn, "FORTIFY", nil, nil, frame) })
	until_(function() return ordersFor(turn, frame) ~= nil end, 20)
	return ordersFor(turn, frame)
end

-- Start the controller (seat claimed, actions resolved).
host.units = {}
for _ = 1, 3 do publish() end

-- ------------------------------------------------------------------ 1 + 2
-- Turn 9: the opening board has the capital on its Slinger (1 turn left).
newTurn(9, 7)
check("ordinary turns keep their forecasts", frames.productionRecheck(0), nil)
check("1. frame 0's answer is applied", fortify(9, 0) ~= nil, true)
-- The Slinger finishes: the engine raises the production blocker before
-- this context reads the emptied queue.
world.blocker = PRODUCTION
for _ = 1, 6 do step(0.05) end
check("1. blocker up, queue still reads the old build: no end asked", endsAsked(9), 0)
check("…the blocker not answered", count("blocked", is("turn", 9)), 0)
check("…no production frame yet", count("replan_frame", '"reason":"production"'), 0)
check("…no production_hold yet", count("production_hold"), 0)
check("…the hold asks the peek pulse for a tick", frames.wakeHeld, true)
local before = ticks()
clock = clock + 0.02; uiPeek()
check("1. the peek pulse ticks the held seat", ticks() - before, 1)
check("…still held (no end asked)", endsAsked(9), 0)

-- The queue now reads empty: the production frame opens on that tick.
capital.producing = 0
step(0.05)
check("2. the queue reads empty: the production frame opens", count("replan_frame", '"reason":"production"'), 1)
check("…and no end is asked with it", endsAsked(9), 0)
local applied = fortify(9, 1)
check("2. frame 1's answer is applied", applied ~= nil, true)
check("…no end before it", endsAsked(9), 0)
-- The decider's produce row is modelled as the host queue taking the item;
-- the engine then drops the blocker.
capital.producing = 9
for _ = 1, 3 do step(0.05) end
check("2. blocker still up after the answer: still no end", endsAsked(9), 0)
world.blocker = NONE
check("2. the blocker clears: the turn ends", until_(function() return endsAsked(9) > 0 end, 20) ~= nil, true)
check("…after frame 1's orders", firstEnd(9) ~= nil and firstEnd(9).at > applied, true)
check("…one production_hold", count("production_hold", is("turn", 9)), 1)
local hold = lastLine("production_hold")
check("…outcome cleared", field(hold, "outcome"), '"cleared"')
check("…not timed out", field(hold, "timed_out"), "false")
check("…one production frame inside it", field(hold, "frames"), "1")
check("…no empty queue left", field(hold, "empty"), "0")
check("…held some ticks", tonumber(field(hold, "held_ticks") or "0") >= 7, true)
check("…the blocker never answered civvis_complete", count("blocked", is("turn", 9)), 0)

-- ---------------------------------------------------------------------- 3
-- Turn 10: the blocker stands and the queue never reads empty.
newTurn(10, 7)
check("3. frame 0's answer is applied", fortify(10, 0) ~= nil, true)
world.blocker = PRODUCTION
local heldFrom = clock
check("3. the turn goes on anyway", until_(function() return endsAsked(10) > 0 end, 80, 0.05) ~= nil, true)
check("…not before the bound", clock - heldFrom >= frames.PRODUCTION_HOLD_SECONDS, true)
check("…nor long after it", clock - heldFrom < frames.PRODUCTION_HOLD_SECONDS + 0.5, true)
check("3. production_hold says it ran out", count("production_hold", is("turn", 10)), 1)
local ran_out = lastLine("production_hold")
check("…outcome timed_out", field(ran_out, "outcome"), '"timed_out"')
check("…timed_out", field(ran_out, "timed_out"), "true")
check("…held about the bound", tonumber(field(ran_out, "held_ms") or "0") >= frames.PRODUCTION_HOLD_SECONDS * 1000, true)
check("3. then the blocker is answered as before",
	count("blocked", '"answered":"civvis_complete"') >= 1 and count("blocked", is("turn", 10)), 1)
for _ = 1, 10 do step(0.05) end
check("3. no second hold in that frame", count("production_hold", is("turn", 10)), 1)

-- ---------------------------------------------------------------------- 4
-- Turn 11: the queue reads empty from the start and no answer fills it.
newTurn(11, 0)
world.blocker = PRODUCTION
check("4. frame 0's answer is applied", fortify(11, 0) ~= nil, true)
check("4. frame 1 opens and is answered", fortify(11, 1) ~= nil, true)
check("4. frame 2 opens and is answered", fortify(11, 2) ~= nil, true)
check("4. the repair budget spent: the turn goes on", until_(function() return endsAsked(11) > 0 end, 20) ~= nil, true)
check("…no third production frame", count("replan_frame", '"frame":3'), 0)
check("…and no production_hold (a frame was always opening)", count("production_hold", is("turn", 11)), 0)

-- ---------------------------------------------------------------------- 5
-- Turn 12, outside hotseat (the ladder): turn 9's race, as before.
CivvisControlConfig.Hotseat = false
newTurn(12, 7)
local appliedAt
check("5. ladder: frame 0's answer is applied", (function()
	local i = fortify(12, 0); appliedAt = ticks(); return i ~= nil
end)(), true)
world.blocker = PRODUCTION
until_(function() return endsAsked(12) > 0 end, 5)
check("5. ladder: the end is asked on the settle tick", firstEnd(12) ~= nil and firstEnd(12).tick - appliedAt, 1)
check("…the blocker answered civvis_complete", count("blocked", is("turn", 12)), 1)
check("…no production_hold", count("production_hold", is("turn", 12)), 0)
-- ---------------------------------------------------------------------- 6
-- Native T9 195257Z t238.2 issued the adjacent melee city attack after the
-- normal frame budget was exhausted. Before it settled the seat dismissed
-- blockers and sent a forced End Turn. The acquired city eventually opened
-- a production frame whose already-written answer the host never applied.
world.nativeDuel = true
CivvisControlConfig.Hotseat = false
CivvisControlConfig.RunTag = "civvis-t9-test"
CivvisControlConfig.Difficulty = "DIFFICULTY_DEITY"
CivvisControlConfig.MapSize = "MAPSIZE_DUEL"
CivvisControlConfig.MapScript = "Pangaea.lua"
CivvisControlConfig.GameSpeed = "GAMESPEED_ONLINE"
-- Match the recorded two normal replan frames before the production lease.
CivvisControlConfig.ReplanFrames = 2
CivvisControlConfig.CombatFrames = 0
UnitOperationMoveModifiers = { MOVE_ATTACK = 1 }
local function attack(turn, frame)
	frame = frame or 0
	answer(turn, frame, { row(0, 50 + turn, "ATTACK", 4, 1, frame) })
	return until_(function() return ordersFor(turn, frame) ~= nil end, 20) ~= nil
end
local function moveRequests(turn)
	local n = 0
	for _, op in ipairs(host.ops) do
		if op.id == 50 + turn and op.op == "UNITOPERATION_MOVE_TO" then n = n + 1 end
	end
	return n
end
-- Use the run tag checked by the loaded controller to answer the native rows.
local oldAnswer = answer
answer = function(turn, frame, rows)
	oldAnswer(turn, frame, rows)
	channel.ready[1].run = CivvisControlConfig.RunTag
end

world.cityTarget = nil
newTurn(13, 7)
check("6. native opening answer is applied", attack(13, 0), true)
check("6. an earlier ordinary replan is applied", attack(13, 1), true)
world.cityTarget = 62
check("6. native final-frame answer is applied", attack(13, 2), true)
check("6. the host accepted the third attack, an adjacent city blow", moveRequests(13), 3)
world.blocker = UNITS
step(0.05)
local cityWaitTick = ticks()
clock = clock + 0.05; uiPeek()
check("6. HUD wakes an otherwise quiet city-blow wait", ticks() - cityWaitTick, 1)
check("6. a different attacker and a unit killed on the city do not settle the blow",
	(function()
		frames.finishStrikeCombat(1, 63, 13, 4, 1)
		return frames.releaseKilledTarget(13, 4, 1)
	end)(), 0)
-- The archived attack took 799 ms to reach CombatVisEnd.
for _ = 1, 14 do step(0.05) end
check("6. the city blow still in flight bars even a units-forced end", endsAsked(13), 0)
check("6. the blocker has not been dismissed", count("dismissed", is("turn", 13)), 0)
-- Drive the shipped callbacks on the matching attacker and city district.
-- The host exposes the new owner's queue during combat, as in the archive.
local hit = {
	{ playerID = PID, componentID = 63, componentType = ComponentType.UNIT },
	{ playerID = 62, componentID = 327682, componentType = ComponentType.DISTRICT },
}
handlers.CombatVisBegin(hit)
world.cityTarget = PID
handlers.CombatVisEnd(hit)
local taken = addCity(851969, 4, 1)
world.blocker = PRODUCTION
for _ = 1, 3 do step(0.05) end
local repairs = 0
for _, index in ipairs(events("replan_frame", '"reason":"production"')) do
	if LOG[index]:find(is("turn", 13)) then repairs = repairs + 1 end
end
check("6. capture opens one production frame while the turn is still ours", repairs, 1)
check("6. the native repair is the next frame, beyond the normal cap", frames.current, 3)
check("6. no end yet", endsAsked(13), 0)
answer(13, 3, { { seq = 0, kind = "produce", subject = 851969, verb = "UNIT_ROCKET_ARTILLERY", frame = 3 } })
check("6. the production frame reaches the host", until_(function() return ordersFor(13, 3) ~= nil end, 20) ~= nil, true)
check("6. the captured city starts the chosen item", taken.producing, 9)
check("6. the turn advances only after that frame", until_(function() return endsAsked(13) > 0 end, 20) ~= nil, true)
check("6. repaired frame precedes end",
	taken.producedAt ~= nil and firstEnd(13) ~= nil and firstEnd(13).at > taken.producedAt, true)

-- A refused operation is not a pending blow. An accepted blow which never
-- reports combat likewise cannot wedge the seat. Here both ordinary caps
-- are zero, which still leaves the independent production repair lease.
CivvisControlConfig.ReplanFrames = 0
world.cityTarget, world.refuseAttack = 62, true
newTurn(14, 7)
check("7. refused city's decision still acknowledges", attack(14), true)
check("7. refused city blow was not sent", moveRequests(14), 0)
check("7. refusal does not hold End Turn", until_(function() return endsAsked(14) > 0 end, 3) ~= nil, true)

world.refuseAttack = false
newTurn(15, 7)
check("8. no-visualization city blow still accepted", attack(15), true)
local blowAt = clock
for _ = 1, 8 do step(0.05) end
check("8. wait does not vanish before the real grace", endsAsked(15), 0)
check("8. bounded out without a matching visualization", until_(function() return endsAsked(15) > 0 end, 40, 0.05) ~= nil, true)
check("8. timeout is reported once", count("city_blow_wait_timeout", is("turn", 15)), 1)
check("8. the timeout is near the bounded interval", math.abs(clock - blowAt - 1.25) < 0.11, true)

world.cityTarget = nil
newTurn(16, 7)
check("9. non-city attack still uses original timing", attack(16), true)
check("9. a non-city target was still sent", moveRequests(16), 1)
check("9. no gate for a non-city target", until_(function() return endsAsked(16) > 0 end, 3) ~= nil, true)

world.cityTarget = 62
CivvisControlConfig.MapScript = "Continents.lua"
newTurn(17, 7)
check("10. another map still applies its city attack", attack(17), true)
check("10. no gate for a city blow outside the benchmark",
	until_(function() return endsAsked(17) > 0 end, 3) ~= nil, true)

-- Solo has no second chance after the first End Turn. The embedded channel
-- stops returning orders once that request closes the seat. Play the same
-- delayed attack on a normal map, this time with the Workshop settings.
world.nativeDuel, world.cityTarget = false, nil
host.cities = { capital }
CivvisControlConfig.Difficulty, CivvisControlConfig.MapSize = "DIFFICULTY_PRINCE", "MAPSIZE_STANDARD"
CivvisControlConfig.GameSpeed, CivvisControlConfig.RunTag = "GAMESPEED_STANDARD", "embedded-p1"
CivvisControlConfig.Hotseat, CivvisControlConfig.HotseatFastTurns = true, true
CivvisControlConfig.SoloEmbedded, CivvisControlConfig.SoloSeat = true, true
CivvisControlConfig.ReplanFrames = 2
CivvisSolo = { seat = PID, open = function() return world.active end, newcomers = function() return 0 end,
	afterStrike = function() end, person = function() return 1 end, channel = {
		closing = function(turn) return endsAsked(turn) > 0 end,
		costly = function() return world.quick end,
		emit = function(_, _, line) LOG[#LOG + 1] = line end,
		ready = function(turn, frame)
			local a = channel.ready[1]
			if a and a.turn == turn and a.frame == frame and endsAsked(turn) == 0 then return a.count end
		end,
		rows = function() return channel.orders end,
	} }
player.GetDiplomacy = function()
	return { IsAtWarWith = function(_, owner) return owner == 62 and not world.peace end }
end
CityManager.GetDistrictAt = function(x, y)
	if x == 4 and y == 1 then return { GetID = function() return 327682 end } end
end
newTurn(18, 7)
check("Solo opens with two production repairs", frames.productionRecheck(0), true)
assert(attack(18, 0) and attack(18, 1))
check("ordinary replans keep both repairs", frames.productionRecheck(2), true)
world.cityTarget, world.blocker = 62, UNITS
assert(attack(18, 2))
for _ = 1, 14 do step(0.05) end
check("Solo waits before handing back the seat", endsAsked(18), 0)
check("Solo keeps its blocker", count("dismissed", is("turn", 18)), 0)
-- The person may not see combat. The new city in our own list is enough.
world.cityTarget = PID
local acquired = addCity(851970, 4, 1)
step()
check("the acquired city opens a production decision", frames.current, 3)
check("the repair spends a look", frames.productionRecheck(3), nil)
-- At export, begin has set the reason, but repairProduction has not yet
-- advanced its counter. The repair itself must already keep the fallback.
frames.productionRepairs = 0
check("the repair board keeps its forecasts", frames.productionRecheck(3), nil)
frames.productionRepairs = 1
check("the next opening precedes the reset", frames.productionRecheck(0), true)
answer(18, 3, { { seq = 0, kind = "produce", subject = acquired.id, verb = "UNIT_ROCKET_ARTILLERY", frame = 3 } })
until_(function() return endsAsked(18) > 0 end, 12)
check("the answer reaches the captured city before handoff",
	acquired.producedAt ~= nil and firstEnd(18) ~= nil and acquired.producedAt < firstEnd(18).at, true)

-- Quick turns, a queued strike after movement, and a fight which ends
-- without a capture. The next ordinary move must never inherit a ticket.
host.cities = { capital }
world.quick, world.cityTarget = true, 62
CivvisControlConfig.CapMovesToReach = false
newTurn(19, 7)
check("the opening board renews both looks", frames.productionRecheck(0), true)
assert(attack(19, 0) and attack(19, 1))
host.units[69].x = 2
answer(19, 2, { row(0, 69, "MOVE_TO", 3, 1, 2), row(1, 69, "ATTACK", 4, 1, 2) })
assert(until_(function() return ordersFor(19, 2) end, 10))
check("the walk precedes the queued attack", moveRequests(19), 3)
host.units[69].x = 3
until_(function() return moveRequests(19) == 4 end, 8)
check("the queued attack reaches the host", moveRequests(19), 4)
frames.finishStrikeCombat(PID, 69, 19, 4, 1, { type = "unit", player = 62, id = 327682 })
frames.finishAnonymousCombat(PID, 19)
frames.releaseKilledTarget(19, 4, 1)
for _ = 1, 5 do step() end
check("Quick turns still wait for the queued strike", endsAsked(19), 0)
hit[1].componentID = 69
handlers.CombatVisBegin(hit)
handlers.CombatVisEnd(hit)
check("a matching visualization releases a surviving city", until_(function() return endsAsked(19) > 0 end, 4) ~= nil, true)

CivvisControlConfig.ReplanFrames = 0
world.refuseAttack = true
newTurn(20, 7)
assert(attack(20))
check("a refusal never delays Solo", until_(function() return endsAsked(20) > 0 end, 3) ~= nil, true)
world.refuseAttack = false
newTurn(21, 7)
assert(attack(21))
check("no combat callback cannot trap a Solo turn", until_(function() return endsAsked(21) > 0 end, 35) ~= nil, true)
check("the missing Solo callback times out once", count("city_blow_wait_timeout", is("turn", 21)), 1)
newTurn(22, 7)
answer(22, 0, { row(0, 72, "MOVE_TO", 3, 2, 0) })
assert(until_(function() return ordersFor(22, 0) end, 10))
host.units[72].y = 2
check("ordinary movement has no city wait", until_(function() return endsAsked(22) > 0 end, 5) ~= nil, true)
local function pending()
	return frames.startCityBlow(PID, 72, 22, 3, 1, 4, 1)
end
check("no wait for a distant city", frames.startCityBlow(PID, 72, 22, 2, 1, 4, 1), nil)
world.cityTarget = nil
check("no wait for a field attack", pending(), nil)
world.cityTarget = 62
world.active = false
check("no wait outside the seat's active turn", pending(), nil)
world.active = true
world.peace = true
check("no wait for a city at peace", pending(), nil)
world.peace = false
PlayersVisibility[PID] = { IsVisible = function() return false end }
check("no wait for a city in the fog", pending(), nil)
PlayersVisibility[PID] = nil
CivvisSolo.person = function() return PID end
check("no wait on the person's own seat", pending(), nil)
CivvisSolo.person = function() return 1 end
CityManager.GetDistrictAt = nil
check("a missing district id leaves a bounded chance to observe capture", pending() ~= nil, true)
check("no immediate release on a stopped clock", frames.awaitCityBlow(22), true)
for _ = 1, 240 do frames.awaitCityBlow(22) end
check("a stopped clock still releases the seat", frames.awaitCityBlow(22), false)
check("one timeout on a stopped clock", count("city_blow_wait_timeout", is("turn", 22)), 1)

if failures > 0 then
	say(string.format("\n%d check(s) failed", failures))
	os.exit(1)
end
say("\nall production-hold checks passed")
