-- Hot seat: a CIVVIS seat whose decider does not answer waits the launcher's
-- budgets (tools/civ6_hotseat.py `HOTSEAT_ANSWER_POLLS`), not the ladder's
-- 300 / 600 / 1800 polls (~2.5, 5 and 15 minutes), and its turn then goes on
-- exactly as it does at those: a replan frame given up by name, the earlier
-- answer played, or the mod's own fallback.
--
-- In the hot seat games of 2026-11-27/28 every one of 3,546 boards was
-- answered within 10 polls (median 1, p99 2); a decider that is restarting or
-- given up is the only thing these budgets ever wait for.
--
-- Loads the SHIPPED `CivvisControlAgent.lua` on the `hotseat_pulse_tick_test`
-- host (game-core publish batches drive the controller's ticks), with an
-- orders channel that answers by turn, and checks:
--   1. a replan frame with no answer is given up at poll 40
--      (`combat_frame_timeout`) and the end of the turn asked on that tick;
--   2. an opening board with no answer plays the newest earlier answer at
--      poll 40 (`orders_stale`), then the turn ends;
--   3. with no earlier answer near enough, the mod's fallback plays at poll 80
--      (`orders` `source: fallback`) and the end of the turn is asked.
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_answer_budget_test.lua

-- The host state the test moves: the game turn, the hand-over's pause, and
-- whether this seat's turn is active.
world = { turn = 3, paused = true, active = true }
local here = arg[0]:match("(.*)/[^/]*$") or "."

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
                  CivvisSurvey = true }
local LOG = {}
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
-- `ExportState` OFF: the full board export walks the whole host API and
-- this stub does not model it. The TILE exporter — the frame trigger — is
-- the one export the test needs, so `CivvisTiles.sweep` is wrapped below to
-- switch the flag on around itself.
-- A hotseat seat's context (`HotseatSeat`), so the agent claims its seat
-- rather than re-hosting the game after its third tick.
-- The launcher's hot seat values (tools/civ6_hotseat.py `HOTSEAT_ANSWER_POLLS`,
-- `HOTSEAT_ORDER_QUEUE_MAX_TICKS`).
CivvisControlConfig = { Hotseat = true, HotseatSeat = 0, Rehost = false,
                        ReplanFrames = 2, ExportState = false, TileExportEvery = 25,
                        OrdersPollTicks = 2, CombatFramePolls = 40, OrdersWaitPolls = 40,
                        OrdersFallbackPolls = 80, OrdersMaxStale = 4,
                        OrderQueueGraceTicks = 30, OrderQueueMaxTicks = 45,
                        CivvisDecides = true, OrdersDb = "/tmp/fake.sqlite", RunTag = "test-run" }
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y", FOUND_CITY = "UNITOPERATION_FOUND_CITY" }
UnitCommandTypes = {}
OperationResultsTypes = { ALL = 1 }
UnitOperationResults = { FAILURE_REASONS = "reasons" }

-- An 8x4 map. `revealed[key]` is what the host answers; a unit that lands
-- on a hex reveals the ring around it.
local W, H = 8, 4
local revealed, owner = {}, {}
local function key(x, y) return y * W + x end
local function plotObject(x, y)
	return {
		GetX = function() return x end, GetY = function() return y end,
		GetOwner = function() return owner[key(x, y)] or -1 end,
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
local function reveal(x, y)
	for dy = -1, 1 do for dx = -1, 1 do
		local px, py = x + dx, y + dy
		if px >= 0 and px < W and py >= 0 and py < H then revealed[key(px, py)] = true end
	end end
end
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
			if name == "UNIT_ARCHER" then return { UnitType = name, Combat = 15, RangedCombat = 25 } end
			return { UnitType = name, Combat = 20, RangedCombat = 0 }
		end })
	end
	return emptyTable()
end })
-- The orders channel: the test writes what the brain would have answered.
local channel = { ready = {}, orders = {} }
local readyQueries = 0
DB = { Query = function(sql)
	if sql == "SELECT count(*) AS n FROM civvis.ready" then return { { n = #channel.ready } } end
	if sql:find("civvis.ready", 1, true) then readyQueries = readyQueries + 1; return channel.ready end
	-- No retire row: the real tick polls for one (`retireAsked`).
	if sql:find("kind = 'retire'", 1, true) then return {} end
	if sql:find("civvis.orders", 1, true) then return channel.orders end
	return {}
end }
setmetatable(_G, { __index = function(_, k)
	if EXPORTS[k] then return rawget(_G, k) end
	return stub()
end })

-- ---------------------------------------------------------------- fake host
-- MOVE_TO walks the unit as far as its movement allows along a straight
-- line (one hex per movement point), spends it, and reveals the ring where
-- it lands. `GetMoveToPathEx` prices the same line: hexes within the unit's
-- movement land this turn, the rest next turn, so `CivvisBoard.capToTurn`
-- caps exactly as on the real host.
local host = { units = {}, ops = {}, founded = {} }
local PID = 0
local function unitObject(u)
	return {
		GetID = function() return u.id end, GetX = function() return u.x end, GetY = function() return u.y end,
		GetMovesRemaining = function() return u.moves end, GetUnitType = function() return u.kind end,
		GetType = function() return u.kind end, GetDamage = function() return 0 end,
		GetGreatPerson = function() return nil end, GetFortifyTurns = function() return 0 end,
		GetFormationUnitCount = function() return 1 end,
		GetAttacksRemaining = function() return u.attacks or 1 end,
		GetComponentID = function() return { player = 0, id = u.id } end,
	}
end
local function line(u, x, y)
	local plots, turns = { key(u.x, u.y) }, { 0 }
	local cx, cy, steps = u.x, u.y, 0
	while cx ~= x or cy ~= y do
		if cx < x then cx = cx + 1 elseif cx > x then cx = cx - 1 end
		if cy < y then cy = cy + 1 elseif cy > y then cy = cy - 1 end
		steps = steps + 1
		plots[#plots + 1] = key(cx, cy)
		turns[#turns + 1] = (steps <= (u.moves or 0)) and 1 or 2
	end
	return plots, turns
end
function host.walk(u, x, y)
	local plots, turns = line(u, x, y)
	for i = 2, #plots do
		if turns[i] <= 1 then
			u.x, u.y = plots[i] % W, math.floor(plots[i] / W)
			u.moves = u.moves - 1
			reveal(u.x, u.y)
		end
	end
end
function host.land(id)
	local u = host.units[id]
	if u.pendingX ~= nil then
		local x, y = u.pendingX, u.pendingY
		u.pendingX, u.pendingY = nil, nil
		host.walk(u, x, y)
	end
end
UnitManager = {
	GetUnit = function(pid, id)
		local u = host.units[id]
		if u == nil or u.gone then return nil end
		return unitObject(u)
	end,
	CanStartOperation = function(unit, hash, _, params)
		local u = host.units[unit.GetID()]
		if hash == "UNITOPERATION_FOUND_CITY" and (u.moves or 0) <= 0 then return false end
		return true
	end,
	RequestOperation = function(unit, hash, params)
		local u = host.units[unit.GetID()]
		host.ops[#host.ops + 1] = { id = u.id, op = hash,
			x = params and params.x or nil, y = params and params.y or nil }
		if hash == "UNITOPERATION_MOVE_TO" then
			if host.slow then
				-- Asynchronous, like the host: the walk lands when the test
				-- says so (`host.land`).
				u.pendingX, u.pendingY = params.x, params.y
				return
			end
			host.walk(u, params.x, params.y)
		elseif hash == "UNITOPERATION_RANGE_ATTACK" then
			u.moves = 0; u.attacks = 0
		elseif hash == "UNITOPERATION_FOUND_CITY" then
			host.founded[#host.founded + 1] = { id = u.id, x = u.x, y = u.y }
			u.gone = true
		end
	end,
	GetMoveToPathEx = function(unit, plotIndex)
		local u = host.units[unit.GetID()]
		local plots, turns = line(u, plotIndex % W, math.floor(plotIndex / W))
		return { plots = plots, turns = turns }
	end,
	CanStartCommand = function() return false end, RequestCommand = function() end,
}
local function members(list)
	return function()
		local i = 0
		return function() i = i + 1; if list[i] == nil then return nil end; return i, list[i] end
	end
end
local player = setmetatable({
	GetUnits = function()
		local objs = {}
		for _, u in pairs(host.units) do if not u.gone then objs[#objs + 1] = unitObject(u) end end
		table.sort(objs, function(a, b) return a.GetID() < b.GetID() end)
		return { Members = members(objs) }
	end,
	GetCities = function() return { Members = members({}) } end,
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
		GetCities = function() return { Members = members({}) } end }, { __index = function() return stub() end })
end })
PlayerManager = { GetAliveIDs = function() return { PID, 63 } end, GetAliveMajorIDs = function() return { PID } end }
PlayersVisibility = setmetatable({}, { __index = function()
	return { IsVisible = function() return true end,
	         IsRevealed = function(_, x, y) return revealed[key(x, y)] == true end }
end })
Game = { GetLocalPlayer = function() return PID end, GetCurrentGameTurn = function() return world.turn end }
GameConfiguration = { IsPaused = function() return world.paused end }
-- Nothing blocks the end of a turn here, so the tick that settles asks for it.
EndTurnBlockingTypes = { NO_ENDTURN_BLOCKING = 0 }
NotificationManager = { GetFirstEndTurnBlocking = function() return 0 end }
CombatManager = { SimulateAttackInto = function() return nil end }
Locale = { Lookup = function(s) return tostring(s) end }

local clock = 100.0
UI = setmetatable({ GetElapsedTime = function() return clock end },
	{ __index = function() return stub() end })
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
local tiles = rawget(_G, "CivvisTiles")
local queue = rawget(_G, "CivvisQueue")
local applyOrders = rawget(_G, "CivvisApplyOrders")
local beginTurn = rawget(_G, "CivvisBeginTurn")
local settleTurn = rawget(_G, "CivvisSettleTurn")
rawget(_G, "CivvisResolveActions")()
assert(type(frames) == "table", "CivvisFrames is not exported")
assert(type(beginTurn) == "function", "CivvisBeginTurn is not exported")
assert(type(settleTurn) == "function", "CivvisSettleTurn is not exported")
-- The delta sweep runs with the export flag on; everything else sees it off.
local sweep = tiles.sweep
tiles.sweep = function(...)
	CivvisControlConfig.ExportState = true
	local ok, fresh = pcall(sweep, ...)
	CivvisControlConfig.ExportState = false
	assert(ok, tostring(fresh))
	return fresh
end


local queue = rawget(_G, "CivvisQueue")
local frames = rawget(_G, "CivvisFrames")
rawget(_G, "CivvisResolveActions")()
local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function count(kind, needle)
	local n = 0
	for _, l in ipairs(LOG) do
		if l:find('"kind":"' .. kind .. '"', 1, true) and (needle == nil or l:find(needle, 1, true)) then
			n = n + 1
		end
	end
	return n
end
local function lastEvent(kind)
	for i = #LOG, 1, -1 do if LOG[i]:find('"kind":"' .. kind .. '"', 1, true) then return LOG[i] end end
	return nil
end
local function row(seq, subject, verb, x, y, frame)
	return { seq = seq, kind = "unit", subject = subject, verb = verb, x = x, y = y, frame = frame }
end
local function answer(turn, frame, rows)
	channel.ready = { { run = "test-run", turn = turn, count = #rows, frame = frame } }
	channel.orders = rows
end
local uiPeek = luaHandlers.CivvisControlPeek
local publish = handlers.GameCoreEventPublishComplete
check("CivvisControlPeek is registered", type(uiPeek), "function")
check("CivvisQueue.pulseTickDue is defined", type(queue.pulseTickDue), "function")
local function ticks() return queue.controllerTicks or 0 end
local function pulses(why) return count("pulse_tick", '"why":"' .. why .. '"') end
local function pulse(seconds) clock = clock + (seconds or 0.02); uiPeek() end


-- The orders channel by turn: what the decider has answered, and nothing else.
local answered = {}
DB = { Query = function(sql)
	if sql == "SELECT count(*) AS n FROM civvis.ready" then
		local total = 0
		for _ in pairs(answered) do total = total + 1 end
		return { { n = total } }
	end
	if sql:find("kind = 'retire'", 1, true) then return {} end
	local upto = sql:match("civvis%.ready WHERE run = '[^']*' AND turn <= (%d+)")
	if upto then
		local best = nil
		for t in pairs(answered) do if t <= tonumber(upto) and (best == nil or t > best) then best = t end end
		return best and { { t = best } } or {}
	end
	local turn = tonumber(sql:match("AND turn = (%d+)"))
	local a = turn and answered[turn]
	if sql:find("civvis.ready", 1, true) then
		return a and { { run = "test-run", turn = turn, count = #a.rows, frame = a.frame } } or {}
	end
	if sql:find("civvis.orders", 1, true) then return a and a.rows or {} end
	return {}
end }

local function since(kind, needle)
	return count(kind, needle)
end
-- Tick until `done()` or `limit` controller ticks; returns the ticks taken.
local function tickUntil(done, limit)
	local t0 = ticks()
	for _ = 1, 16 * limit do
		clock = clock + 0.02
		publish()
		if done() then return ticks() - t0 end
	end
	return nil
end
local function pollsOf(kind)
	local line = lastEvent(kind)
	return line and tonumber(line:match('"polls":(%d+)')) or nil
end
local function fresh(turn)
	host.units = { [5] = { id = 5, kind = "UNIT_SCOUT", x = 1, y = 1, moves = 3 } }
	host.ops = {}
	world.turn, world.paused, world.active = turn, false, true
	for i = #LOG, 1, -1 do LOG[i] = nil end
end

for _ = 1, 3 do clock = clock + 0.02; publish() end

-- 1. A replan frame nobody answers: the opening walk reveals ground with a
-- move left, frame 1 opens, and its answer never comes.
fresh(3)
answered[3] = { frame = 0, rows = { row(0, 5, "MOVE_TO", 3, 1, 0) } }
check("1. frame 1 opens on the revealed ground",
	tickUntil(function() return count("replan_frame") > 0 end, 40) ~= nil, true)
check("1. given up", tickUntil(function() return count("combat_frame_timeout") > 0 end, 200) ~= nil, true)
check("…at poll 40", pollsOf("combat_frame_timeout"), 40)
check("…and the end of the turn asked on that tick", queue.endTurnSubmittedTurn, 3)

-- 2. An opening board nobody answers, with turn 3's answer one turn back.
fresh(4)
check("2. the earlier answer plays", tickUntil(function() return count("orders_stale") > 0 end, 400) ~= nil, true)
check("…at poll 40", pollsOf("orders_stale"), 40)
check("…turn 3's", (lastEvent("orders_stale") or ""):find('"used":3', 1, true) ~= nil, true)
check("…and the turn ends", tickUntil(function() return queue.endTurnSubmittedTurn == 4 end, 200) ~= nil, true)

-- 3. No earlier answer to play: the mod's fallback. (Turn 5: past it a
-- cityless seat with no founder is defeated, and this host has neither.) The
-- built-in ladder needs a whole host this one does not model, so the turn is
-- settled through `settleTurn` itself, one call a tick, with a fallback that
-- only says it ran, as `air_strike_frame_test` drives it.
for t in pairs(answered) do answered[t] = nil end
fresh(5)
check("3. the board goes out", tickUntil(function() return count("await") > 0 end, 40) ~= nil, true)
local settleTurn = rawget(_G, "CivvisSettleTurn")
local fellBack, settled, calls = nil, false, 0
for _ = 1, 400 do
	calls = calls + 1
	if settleTurn(player, PID, 5, function() fellBack = pollsOf("await") end) then settled = true; break end
end
check("3. the fallback plays", fellBack ~= nil, true)
check("…at poll 80", fellBack, 80)
check("…named as the fallback", (lastEvent("orders") or ""):find('"source":"fallback"', 1, true) ~= nil, true)
check("…with no earlier answer used", count("orders_stale"), 0)
check("…and the turn is settled on that call", settled, true)

if failures > 0 then
	print(string.format("\n%d check(s) failed", failures))
	os.exit(1)
end
print("\nall answer-budget checks passed")
