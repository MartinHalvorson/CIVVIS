-- Hot seat and verification ladder: stale operations cannot hold the frame
-- to the 240-tick floor.
--
-- confirm-deals-1210Z seat 1 turn 14 held a person behind the cover 64.4 s.
-- Frame 0 moved a Warrior onto (7,33) and queued its FORTIFY; frame 1 sent it
-- onto (8,33), where the Scout stood with its own move out, so the Warrior
-- waited for the plot (`queue_move_departure_wait`). The Scout left within the
-- second, but the Warrior's FORTIFY now read as an active host operation, and
-- the drain's active-operation guard (written for a follow-up of the queue's
-- own previous row) held that expectation-less row unready on every tick: its
-- departure bounds and the grace are only read for a ready row, so only the
-- 240-tick floor ended it (`orders_queue waited 241`, `queue_stalled`).
--
-- Loads the SHIPPED `CivvisControlAgent.lua` on the `order_queue_test` host and
-- checks, in hotseat and non-hotseat CIVVIS modes:
--   1. the incident: the Warrior's wait is released as soon as the Scout has
--      left, its leftover operation cancelled first, and it walks; well inside
--      the grace;
--   2. the same with a Scout that never leaves: given up by name at the
--      departure wait's own six counted ticks;
--   3. a follow-up whose unit arrived but whose operation never ends (cancel
--      refused): held through the grace, refused at it by name
--      (`queue_operation_unsettled`), never issued;
--   4. a strike's next row (no expectation) behind an operation that never
--      ends: the same;
--   5. a plain column with no leftover operation: unchanged (no cancel asked);
--   6. an operation that settles within the grace still lets its follow-up
--      run;
--   7. without either controller flag, preserve the legacy wait.
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_queue_stall_test.lua

-- ⚠ lupa's Lua 5.1.5 (the local runner) barriers the CLOSURE in
-- lua_setupvalue, not the shared UpVal, so a value written into an upvalue the
-- collector has already marked can be freed while still referenced: the merge
-- 7bd809bdb crashed order_queue_test 6/6 (SIGSEGV/BUS/ABRT/TRAP, varying) right
-- after its agent reload, and heap layout decided which tree crashed (-4f
-- root-caused it, 2026-10-05). A full collection first leaves nothing marked.
-- Harmless under the real lua5.1 CI runs.
do
	local setupvalue = debug.setupvalue
	debug.setupvalue = function(...)
		collectgarbage("collect")
		return setupvalue(...)
	end
end

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

local EXPORTS = {
	CivvisApplyOrders = true, CivvisQueue = true, CivvisResolveActions = true,
	CivvisApplyOrder = true,
}
-- Real tables the agent indexes with real keys.
local LOG = {}
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y" }
ActivityTypes = { ACTIVITY_OPERATION = "operation", ACTIVITY_SENTRY = "sentry", ACTIVITY_AWAKE = "awake" }
UnitCommandTypes = {}
Map = {
	GetPlotDistance = function(x1, y1, x2, y2)
		-- Manhattan-ish is enough for a radius test on an offset grid.
		return math.max(math.abs(x1 - x2), math.abs(y1 - y2))
	end,
	GetPlot = function() return nil end,
}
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
	return stub()
end })
setmetatable(_G, { __index = function(_, k)
	if EXPORTS[k] then return rawget(_G, k) end
	return stub()
end })

-- ---------------------------------------------------------------- fake host
local host = { units = {}, ops = {}, commands = {}, allow_cancel = false,
	defer_cancel = false,
	refuse = {}, contacts = {}, governor_requests = {}, cities = {} }
local PID = 0
local function unitObject(u)
	return {
		GetID = function() return u.id end,
		GetX = function() return u.x end,
		GetY = function() return u.y end,
		GetMovesRemaining = function() return u.moves end,
		GetMaxMoves = function() return u.max_moves or 2 end,
		GetUnitType = function() return u.kind end,
		GetType = function() return u.kind end,
		GetDamage = function() return 0 end,
		GetGreatPerson = function() return nil end,
		GetFortifyTurns = function() return u.fortify_turns or 0 end,
		GetFormationUnitCount = function() return 1 end,
		GetAttacksRemaining = function() return u.attacks or 1 end,
		IsEmbarked = function() return u.embarked == true end,
		GetActivityType = function() return u.activity end,
	}
end
UnitManager = {
	GetUnit = function(pid, id)
		local u = host.units[id]
		if u == nil or u.gone then return nil end
		return unitObject(u)
	end,
	GetActivityType = function(unit)
		return host.units[unit.GetID()].activity
	end,
	CanStartOperation = function(unit, hash, _, params)
		local id = unit.GetID()
		if host.refuse[id] and host.refuse[id][hash] then return false end
		if hash == "UNITOPERATION_FORTIFY" and host.units[id].sentinel
				and host.units[id].activity ~= "awake" then return false end
		return true
	end,
	RequestOperation = function(unit, hash, params)
		local u = host.units[unit.GetID()]
		host.ops[#host.ops + 1] = { id = u.id, op = hash,
			x = params and params.x or nil, y = params and params.y or nil }
		if hash == "UNITOPERATION_MOVE_TO" then
			-- Asynchronous, like the host: the unit arrives only when the
			-- test says so (`host.arrive`), unless the walk was priced dead.
			u.pendingX, u.pendingY = params.x, params.y
			if u.active_operation then u.activity = "operation" end
		end
	end,
	CanStartCommand = function(unit, hash)
		if hash == "UNITCOMMAND_WAKE" then
			return host.allow_wake == true and host.units[unit.GetID()].activity == "sentry"
		end
		return hash == "UNITCOMMAND_CANCEL" and host.allow_cancel
	end,
	RequestCommand = function(unit, hash)
		host.commands[#host.commands + 1] = { id = unit.GetID(), command = hash }
		if hash == "UNITCOMMAND_CANCEL" and not host.defer_cancel then
			host.units[unit.GetID()].activity = nil
		end
	end,
}
PlayerOperations = {
	PARAM_GOVERNOR_TYPE = "governor_type",
	PARAM_PLAYER_ONE = "player_one",
	PARAM_CITY_DEST = "city_dest",
	ASSIGN_GOVERNOR = "assign_governor",
}
GameInfo.Governors = {
	GOVERNOR_THE_MERCHANT = {
		Hash = "GOVERNOR_THE_MERCHANT", Index = 17,
	},
}
CityManager = {
	GetCity = function(owner, id)
		return host.cities[id] and { owner = owner, id = id } or nil
	end,
}
UI = {
	RequestPlayerOperation = function(pid, operation, params)
		host.governor_requests[#host.governor_requests + 1] = {
			pid = pid, operation = operation, params = params,
		}
	end,
}
function host.arrive(id)
	local u = host.units[id]
	if u.pendingX ~= nil then
		u.x, u.y = u.pendingX, u.pendingY
		u.pendingX, u.pendingY = nil, nil
		u.moves = math.max(0, (u.moves or 0) - 1)
	end
end
function host.deactivate(id)
	host.units[id].activity = nil
end
local function members(list)
	return function()
		local i = 0
		return function()
			i = i + 1
			if list[i] == nil then return nil end
			return i, list[i]
		end
	end
end
local player = setmetatable({
	GetGovernors = function()
		return {
			HasGovernor = function(_, hash) return hash == "GOVERNOR_THE_MERCHANT" end,
			GetGovernor = function() return nil end,
		}
	end,
	GetUnits = function()
		local objs = {}
		for _, u in pairs(host.units) do
			if not u.gone then objs[#objs + 1] = unitObject(u) end
		end
		table.sort(objs, function(a, b) return a.GetID() < b.GetID() end)
		return { Members = members(objs) }
	end,
	GetCities = function() return { Members = members({}) } end,
	GetDiplomacy = function() return { IsAtWarWith = function() return false end } end,
	GetScore = function() return 0 end,
	GetTreasury = function() return { GetGoldBalance = function() return 0 end } end,
	IsTurnActive = function() return true end,
}, { __index = function() return stub() end })
Players = setmetatable({}, { __index = function(_, pid)
	if pid == PID then return player end
	-- One barbarian seat with the hostile units the test plants.
	return setmetatable({
		IsBarbarian = function() return true end,
		GetUnits = function()
			local objs = {}
			for _, u in ipairs(host.contacts) do objs[#objs + 1] = unitObject(u) end
			return { Members = members(objs) }
		end,
		GetCities = function() return { Members = members({}) } end,
	}, { __index = function() return stub() end })
end })
PlayerManager = { GetAliveIDs = function() return { PID, 63 } end,
                  GetAliveMajorIDs = function() return { PID } end }
PlayersVisibility = setmetatable({}, { __index = function()
	return { IsVisible = function() return true end, IsRevealed = function() return true end }
end })
Game = { GetLocalPlayer = function() return PID end, GetCurrentGameTurn = function() return 7 end }

-- A real settings table (the `order_queue_test` host leaves it to the stub
-- global, which swallows writes): the switches this test turns, and the
-- grace as a hot seat table runs it.
CivvisControlConfig = { OrderQueueGraceTicks = 30, MoveFallback = true }
local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtime_err = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtime_err))

local applyOrders = rawget(_G, "CivvisApplyOrders")
local queue = rawget(_G, "CivvisQueue")
local resolveActions = rawget(_G, "CivvisResolveActions")
assert(type(applyOrders) == "function", "CivvisApplyOrders is not exported")
assert(type(queue) == "table", "CivvisQueue is not exported")
assert(type(resolveActions) == "function", "CivvisResolveActions is not exported")
resolveActions()

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function ops(id)
	local out = {}
	for _, o in ipairs(host.ops) do
		if id == nil or o.id == id then out[#out + 1] = o.op end
	end
	return table.concat(out, ",")
end
local function lastEvent(kind)
	for i = #LOG, 1, -1 do
		if LOG[i]:find('"kind":"' .. kind .. '"', 1, true) then return LOG[i] end
	end
	return nil
end
local function field(line, name)
	if line == nil then return nil end
	local v = line:match('"' .. name .. '":(%-?%d+)')
	return v and tonumber(v) or line:match('"' .. name .. '":"([^"]*)"')
end
local function row(subject, verb, x, y)
	return { kind = "unit", subject = subject, verb = verb, x = x, y = y }
end
local function reset()
	host.units, host.ops, host.commands, host.refuse, host.contacts = {}, {}, {}, {}, {}
	host.governor_requests, host.cities = {}, {}
	host.allow_cancel, host.defer_cancel = false, false
	host.allow_wake = false
	queue.sentry_wake_turn = nil
	queue.reset(7)
end

local cfg
for i = 1, 80 do
	local name, value = debug.getupvalue(applyOrders, i)
	if name == nil then break end
	if name == "cfg" then cfg = value; break end
end
assert(type(cfg) == "table", "the agent's cfg is not an upvalue of applyOrders")
local function count(kind)
	local n = 0
	for _, l in ipairs(LOG) do if l:find('"kind":"' .. kind .. '"', 1, true) then n = n + 1 end end
	return n
end
local function commands(id)
	local out = {}
	for _, c in ipairs(host.commands) do
		if id == nil or c.id == id then out[#out + 1] = c.command end
	end
	return table.concat(out, ",")
end
local function drain(n) for _ = 1, n or 1 do queue.drain(player, PID, 7) end end

-- The fake host's units are of one formation class, and its path answers the
-- way the live one does: one plot when a unit of ours of the same class stands
-- on the destination, else a path that lands this turn.
GameInfo.Units = {
	UNIT_SCOUT = { UnitType = "UNIT_SCOUT", Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 10, RangedCombat = 0 },
	UNIT_WARRIOR = { UnitType = "UNIT_WARRIOR", Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 20, RangedCombat = 0 },
	UNIT_ARCHER = { UnitType = "UNIT_ARCHER", Domain = "DOMAIN_LAND", FormationClass = "FORMATION_CLASS_LAND_COMBAT", Combat = 15, RangedCombat = 25 },
}
Map.GetPlotIndex = function(x, y) return y * 100 + x end
UnitManager.GetMoveToPathEx = function(unit, destination)
	local mine = GameInfo.Units[unit.GetUnitType()]
	for _, other in pairs(host.units) do
		if not other.gone and other.id ~= unit.GetID() and other.y * 100 + other.x == destination
				and GameInfo.Units[other.kind].FormationClass == mine.FormationClass then
			return { plots = { 1 }, turns = { 0 } }
		end
	end
	return { plots = { 1, destination }, turns = { 0, 1 } }
end

local SCOUT, WARRIOR = 196608, 131073
-- Frame 1 of turn 14, as it was: the Scout on (8,33) with one move, ordered
-- onto (8,34); the Warrior on (7,33) with one move, ordered onto (8,33). The
-- Warrior's frame-0 FORTIFY shows as an active operation only after the
-- batch's own stale-operation scan (no `queued_paths` record that frame; turn
-- 15's start found it, `active_operations 1`, and cancelled it).
local function incident()
	reset(); LOG = {}
	host.allow_cancel = true
	host.units[SCOUT] = { id = SCOUT, kind = "UNIT_SCOUT", x = 8, y = 33, moves = 1 }
	host.units[WARRIOR] = { id = WARRIOR, kind = "UNIT_WARRIOR", x = 7, y = 33, moves = 1 }
	applyOrders(player, PID, 7, { row(SCOUT, "MOVE_TO", 8, 34), row(WARRIOR, "MOVE_TO", 8, 33) })
	host.units[WARRIOR].activity = "operation"
end

local function scenarios(label)
	-- 1. The incident.
	incident()
	check(label .. "1. the Warrior waits for the plot", count("queue_move_departure_wait"), 1)
	check(label .. "…nothing asked of the host for it yet", ops(WARRIOR), "")
	drain()
	host.arrive(SCOUT)   -- the Scout left within the second
	local released
	for tick = 2, 30 do
		drain()
		if ops(WARRIOR) ~= "" then released = tick; break end
	end
	check(label .. "1. released inside the grace", released ~= nil and released <= 30, true)
	check(label .. "…by the departure wait's own release", count("queue_move_departure_released"), 1)
	check(label .. "…its leftover operation cancelled first", commands(WARRIOR), "UNITCOMMAND_CANCEL")
	check(label .. "…and its move asked of the host", ops(WARRIOR), "UNITOPERATION_MOVE_TO")
	host.arrive(WARRIOR)
	drain()
	check(label .. "1. the Warrior stands on (8,33)", host.units[WARRIOR].x .. "," .. host.units[WARRIOR].y, "8,33")
	check(label .. "…and the queue has drained", queue.pendingCount(), 0)
	check(label .. "…with nothing stalled or refused", (lastEvent("orders_queue") or ""):find('"refused":0', 1, true) ~= nil, true)

	-- 2. The Scout's move is accepted and never walked.
	incident()
	drain(5)
	check(label .. "2. a Scout that never leaves: still waiting at five ticks", queue.pending[WARRIOR] ~= nil, true)
	drain()
	check(label .. "2. given up at six", queue.pending[WARRIOR], nil)
	check(label .. "…by name, the unit ahead leaving",
		(lastEvent("queue_move_departure_abandoned") or ""):find('"ahead":"leaving"', 1, true) ~= nil, true)
	check(label .. "…nothing asked of the host for it", ops(WARRIOR), "")
	host.arrive(SCOUT); drain()
	check(label .. "…and the refusal is the wait's own",
		(lastEvent("orders_queue") or ""):find("queue_move_departure_not_clear", 1, true) ~= nil, true)

	-- 3. A follow-up whose walk arrived and whose operation never ends.
	reset(); LOG = {}
	host.units[50] = { id = 50, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2, active_operation = true }
	applyOrders(player, PID, 7, { row(50, "MOVE_TO", 2, 1), row(50, "FORTIFY") })
	host.arrive(50)
	drain(29)
	check(label .. "3. an arrived walk's operation still holds its FORTIFY at tick 29", queue.pending[50] ~= nil, true)
	drain()
	check(label .. "3. refused at the grace", queue.pending[50], nil)
	check(label .. "…by name", (lastEvent("orders_queue") or ""):find('"queue_operation_unsettled":1', 1, true) ~= nil, true)
	check(label .. "…with its own record", field(lastEvent("queue_operation_unsettled"), "unit"), 50)
	check(label .. "…the FORTIFY never sent", ops(50), "UNITOPERATION_MOVE_TO")

	-- 4. A strike's next row behind an operation that never ends.
	reset(); LOG = {}
	host.units[60] = { id = 60, kind = "UNIT_ARCHER", x = 1, y = 1, moves = 2 }
	applyOrders(player, PID, 7, { row(60, "RANGE_ATTACK", 3, 1), row(60, "MOVE_TO", 1, 2) })
	host.units[60].activity = "operation"
	drain(29)
	check(label .. "4. a strike's operation holds the next row at tick 29", queue.pending[60] ~= nil, true)
	drain()
	check(label .. "4. refused at the grace", queue.pending[60], nil)
	check(label .. "…by name", (lastEvent("orders_queue") or ""):find('"queue_operation_unsettled":1', 1, true) ~= nil, true)
	check(label .. "…the move never sent", ops(60), "UNITOPERATION_RANGE_ATTACK")

	-- 5. A plain column: no leftover operation, nothing new.
	incident()
	host.units[WARRIOR].activity = nil
	drain(); host.arrive(SCOUT); drain()
	check(label .. "5. a column with no operation: released", ops(WARRIOR), "UNITOPERATION_MOVE_TO")
	check(label .. "…with no cancel asked", commands(WARRIOR), "")

	-- 6. Genuine follow-ups keep the grace when the host settles late,
	-- even when a strike carries no plot expectation.
	reset(); LOG = {}
	host.units[60] = { id = 60, kind = "UNIT_ARCHER", x = 1, y = 1, moves = 2 }
	applyOrders(player, PID, 7, { row(60, "RANGE_ATTACK", 3, 1), row(60, "MOVE_TO", 1, 2) })
	host.units[60].activity = "operation"
	drain(29)
	check(label .. "6. no early attempt during the grace", ops(60), "UNITOPERATION_RANGE_ATTACK")
	host.units[60].activity = nil
	drain()
	check(label .. "…the next move still goes out", ops(60),
		"UNITOPERATION_RANGE_ATTACK,UNITOPERATION_MOVE_TO")
	check(label .. "…no unsettled refusal", count("queue_operation_unsettled"), 0)
end

cfg.Hotseat = true
scenarios("hotseat ")

cfg.Hotseat = nil
cfg.CivvisDecides = true
scenarios("ladder ")

-- 7. The legacy path: each shape is held as it was, by the floor.
cfg.CivvisDecides = nil
incident()
drain(); host.arrive(SCOUT); drain(59)
check("legacy 7. the incident's Warrior is still waiting at tick 60", queue.pending[WARRIOR] ~= nil, true)
check("legacy …with nothing asked of the host for it", ops(WARRIOR), "")
check("legacy …and no cancel", commands(WARRIOR), "")
reset(); LOG = {}
host.units[50] = { id = 50, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2, active_operation = true }
applyOrders(player, PID, 7, { row(50, "MOVE_TO", 2, 1), row(50, "FORTIFY") })
host.arrive(50)
drain(60)
check("legacy 7. an arrived walk's operation still holds its FORTIFY at tick 60", queue.pending[50] ~= nil, true)
check("legacy …and no unsettled record", count("queue_operation_unsettled"), 0)

-- Native T9 Suleiman t156-158: an explicit FORTIFY of a sentry with zero
-- defensive turns. RequestCommand remains asynchronous in this fake host.
cfg.CivvisDecides = true
local function sentry()
	reset(); LOG = {}
	host.allow_wake = true
	host.units[50] = { id = 50, kind = "UNIT_ARCHER", x = 25, y = 9, moves = 2,
		activity = "sentry", sentinel = true }
	return host.units[50]
end
local function explicitFortify()
	applyOrders(player, PID, 7, { row(50, "FORTIFY") })
end

local u = sentry()
explicitFortify()
check("sentry: one stock Wake was requested", commands(50), "UNITCOMMAND_WAKE")
check("sentry: no attempt before a native acknowledgement", ops(50), "")
drain(2)
check("sentry: lag retains the original row", queue.pendingCount(), 1)
u.activity = "awake"
drain()
check("sentry: after acknowledgement the original operation goes out", ops(50), "UNITOPERATION_FORTIFY")
check("sentry: the queue clears", queue.pendingCount(), 0)
check("sentry: only one Wake and a named release", commands(50), "UNITCOMMAND_WAKE")
check("sentry: wait duration recorded", field(lastEvent("fortify_wake_released"), "waited"), 3)

u = sentry()
explicitFortify()
drain(3)
check("sentry: a missing Wake acknowledgement holds for at most four passes", queue.pendingCount(), 1)
drain()
check("sentry: timed-out Wake releases the queue", queue.pendingCount(), 0)
check("sentry: timeout identified", field(lastEvent("order_refused"), "why"), "fortify_wake_not_ready")
check("sentry: no repeated command or blind Fortify", commands(50) .. ";" .. ops(50), "UNITCOMMAND_WAKE;")
explicitFortify()
check("sentry: a replan cannot request a second Wake in the same turn", commands(50), "UNITCOMMAND_WAKE")
check("sentry: a repeated refusal does not restart the hold", queue.pendingCount(), 0)

u = sentry()
explicitFortify()
u.x, u.activity = 26, "awake"
drain()
check("sentry: a late relocation invalidates the order", field(lastEvent("order_refused"), "why"), "fortify_wake_unit_changed")
check("sentry: no Fortify on the changed plot", ops(50), "")
check("sentry: relocated row drains immediately", queue.pendingCount(), 0)

u = sentry()
explicitFortify()
u.activity = "operation"
drain()
check("sentry: another operation takes precedence even before grace", queue.pendingCount(), 0)
check("sentry: unrelated native operation is not cancelled", commands(50), "UNITCOMMAND_WAKE")
check("sentry: another operation gets the named refusal", field(lastEvent("order_refused"), "why"), "fortify_wake_activity_changed")

u = sentry()
u.fortify_turns = 2
explicitFortify()
check("sentry: don't wake a unit that has its defensive bonus", commands(50), "")
check("sentry: fortified stays outside the Wake queue", queue.pendingCount(), 0)
u = sentry()
u.embarked = true
explicitFortify()
check("sentry: don't wake an embarked unit", commands(50), "")
u = sentry()
u.moves = 0
explicitFortify()
check("sentry: don't wake a spent unit", commands(50), "")
u = sentry()
u.moves = 1
explicitFortify()
check("sentry: leave a unit that already spent part of its movement", commands(50), "")
u = sentry()
u.activity = "heal"
explicitFortify()
check("sentry: don't disturb healing", commands(50), "")
u = sentry()
u.sentinel = false
explicitFortify()
check("sentry: a legal Fortify needs no Wake", commands(50), "")
check("sentry: native acceptance retains the immediate path", ops(50), "UNITOPERATION_FORTIFY")
u = sentry()
host.allow_wake = false
explicitFortify()
check("sentry: native command refusal does not create a queued wait", queue.pendingCount(), 0)
check("sentry: original refusal remains visible", field(lastEvent("order_refused"), "why"), "cannot_FORTIFY")
u = sentry()
cfg.OrderQueue = false
explicitFortify()
check("sentry: no asynchronous Wake when the order queue is disabled", commands(50), "")
cfg.OrderQueue = nil
u = sentry()
cfg.Hotseat = true
explicitFortify()
check("sentry: no Wake recovery in hot seat", commands(50), "")
check("sentry: hot seat keeps its old path", queue.pendingCount(), 0)

cfg.SoloSeat, cfg.SoloNamed = true, true
for _, embedded in ipairs({true, false}) do
    cfg.SoloEmbedded = embedded
    ExposedMembers = { CivvisSoloApp = not embedded and {} or nil }
    u = sentry()
    explicitFortify()
    check("Solo wakes an unfortified sentry", commands(50), "UNITCOMMAND_WAKE")
    drain()
    check("Solo waits until the sentry wakes", ops(50), "")
    u.activity = "awake"
    drain()
    check("Solo retries the ordered fortification", ops(50), "UNITOPERATION_FORTIFY")
    check("Solo fortification drains", queue.pendingCount(), 0)
end

-- Single Player with the built-in engine: a tick between the counted ones
-- (`CivvisSolo.between`) goes on with what has landed and shortens no limit, and a unit
-- that is still short of its plot once everything is done (`CivvisSolo.allDone`) is given
-- up at once.
do
	cfg.SoloEmbedded, cfg.CivvisDecides = true, true
	local done = false
	CivvisSolo = { allDone = function() return done end,
		channel = { discards = function(kind, payload)
			-- What the planner is told also goes to this test's log.
			LOG[#LOG + 1] = '"kind":"' .. kind .. '"' .. table.concat((function()
				local out = {}
				for reason, n in pairs(payload.refusals or {}) do out[#out + 1] = '"' .. reason .. '":' .. n end
				return out
			end)())
			return true
		end } }
	local function between(n) CivvisSolo.between = true; drain(n); CivvisSolo.between = nil end
	local function follow()
		reset(); LOG = {}
		host.units[50] = { id = 50, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
		applyOrders(player, PID, 7, { row(50, "MOVE_TO", 2, 1), row(50, "PILLAGE") })
	end
	follow()
	host.arrive(50); between()
	check("between: what has landed goes on at once", ops(50), "UNITOPERATION_MOVE_TO,UNITOPERATION_PILLAGE")
	follow()
	between(100)
	check("between: a walk on its way is waited for", queue.pending[50] ~= nil and queue.pending[50].wait, 0)
	check("between: …and asked nothing", ops(50), "UNITOPERATION_MOVE_TO")
	incident()
	drain(5); between(50)
	check("between: no wait is any shorter", queue.pending[WARRIOR] ~= nil and queue.pending[WARRIOR].departure_ticks, 5)
	drain()
	check("between: …nor any longer", queue.pending[WARRIOR], nil)
	-- A shot says nothing about where its unit stands: the next row waits for a counted tick.
	reset(); LOG = {}
	host.units[60] = { id = 60, kind = "UNIT_ARCHER", x = 1, y = 1, moves = 2 }
	applyOrders(player, PID, 7, { row(60, "RANGE_ATTACK", 3, 1), row(60, "MOVE_TO", 1, 2) })
	between(3)
	check("between: an order just sent is not taken for done", ops(60), "UNITOPERATION_RANGE_ATTACK")
	drain()
	check("between: …on the next counted tick as ever", ops(60), "UNITOPERATION_RANGE_ATTACK,UNITOPERATION_MOVE_TO")

	follow()
	drain(2)
	check("all done: not yet, so the walk is waited for", queue.pending[50] ~= nil, true)
	done = true; drain()
	check("all done: it will not come", queue.pending[50], nil)
	check("all done: …by the name the grace gives",
		(lastEvent("orders_queue") or ""):find("queue_prior_not_arrived", 1, true) ~= nil, true)
	check("all done: …and nothing runs on the wrong plot", ops(50), "UNITOPERATION_MOVE_TO")
	follow()
	host.arrive(50); drain()
	check("all done: a walk that has landed goes on", ops(50), "UNITOPERATION_MOVE_TO,UNITOPERATION_PILLAGE")
	done = false; incident(); drain(); done = true; drain()
	check("all done: the unit ahead stays, so the one behind it does", queue.pending[WARRIOR], nil)
	check("all done: …refused by the wait's own name",
		(lastEvent("orders_queue") or ""):find("queue_move_departure_not_clear", 1, true) ~= nil, true)
	done = false; incident(); drain(); host.arrive(SCOUT); done = true; drain()
	check("all done: a plot that is free is taken", ops(WARRIOR), "UNITOPERATION_MOVE_TO")
	-- A walk with nothing behind it holds only the next board.
	done = false; reset(); LOG = {}
	host.units[50] = { id = 50, kind = "UNIT_WARRIOR", x = 1, y = 1, moves = 2 }
	applyOrders(player, PID, 7, { row(50, "MOVE_TO", 2, 1) })
	drain(2)
	check("all done: a walk alone is waited for too", queue.pendingCount(), 1)
	done = true; drain(2)
	check("all done: …and let go", queue.pendingCount(), 0)
	cfg.SoloEmbedded = nil
	done = false; follow(); done = true; drain(3)
	check("the desktop app's rivals never ask", queue.pending[50] ~= nil, true)
	CivvisSolo = nil
end

if failures > 0 then
	print(string.format("\n%d check(s) failed", failures))
	os.exit(1)
end
print("\nall queue-stall checks passed")
