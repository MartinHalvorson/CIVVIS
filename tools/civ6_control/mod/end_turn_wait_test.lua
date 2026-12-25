-- Why the host refuses our end turn: `CivvisQueue.noteEndTurnRequest` samples
-- the shipped predicates on every request that passes the rate guard, and
-- `LocalPlayerTurnEnd` emits one `end_turn_wait` per turn with the counts, the
-- first-request -> turn-end time, and the live Quick Movement/Combat.
--
-- Loads the SHIPPED `CivvisControlAgent.lua` on the `order_queue_test` host.
--
-- Run: lua5.1 tools/civ6_control/mod/end_turn_wait_test.lua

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
CivvisControlConfig = { CivvisDecides = true, RunTag = "local-control" }
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y" }
ActivityTypes = { ACTIVITY_OPERATION = "operation" }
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
		GetUnitType = function() return u.kind end,
		GetType = function() return u.kind end,
		GetDamage = function() return 0 end,
		GetGreatPerson = function() return nil end,
		GetFortifyTurns = function() return 0 end,
		GetFormationUnitCount = function() return 1 end,
		GetAttacksRemaining = function() return u.attacks or 1 end,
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
	CanStartCommand = function(_, hash)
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

local handlers = {}
Events = setmetatable({}, { __index = function(_, name)
	return { Add = function(handler) handlers[name] = handlers[name] or handler end }
end })
local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtime_err = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtime_err))
local queue = rawget(_G, "CivvisQueue")
assert(type(queue) == "table", "CivvisQueue is not exported")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function events(kind)
	local out = {}
	for _, l in ipairs(LOG) do
		if l:find('"kind":"' .. kind .. '"', 1, true) then out[#out + 1] = l end
	end
	return out
end
local function has(l, needle) return l ~= nil and l:find(needle, 1, true) ~= nil end

-- The host this probe reads: a controllable UI clock and the four shipped
-- predicates, plus the live Quick Movement/Combat answers.
local now = 10.0
local host_state = { busy = true, can = false, processing = false, blocker = 0 }
local requested = 0
ActionTypes = { ACTION_ENDTURN = "end_turn" }
UI.GetElapsedTime = function() return now end
UI.HasSentTurnComplete = function() return false end
UI.RequestAction = function() requested = requested + 1 end
UI.IsGameCoreBusy = function() return host_state.busy end
UI.CanEndTurn = function() return host_state.can end
UI.IsProcessingMessages = function() return host_state.processing end
EndTurnBlockingTypes = { NO_ENDTURN_BLOCKING = 0 }
NotificationManager = { GetFirstEndTurnBlocking = function() return host_state.blocker end }
UserConfiguration = { IsQuickMovement = function() return false end,
                      IsQuickCombat = function() return true end }

check("LocalPlayerTurnEnd is registered", type(handlers.LocalPlayerTurnEnd), "function")
-- The load view finishing is recorded (then the start runs as before).
check("LoadGameViewStateDone is registered", type(handlers.LoadGameViewStateDone), "function")
pcall(handlers.LoadGameViewStateDone)  -- ensureStarted needs a host this test does not fake
check("…and records when the load view finished", has(events("load_view_done")[1], '"ui_now":10'), true)

-- 1. Turn 7: two refused requests while the core is busy, one inside the
-- 0.25 s rate guard (not sent, not sampled), one with a blocker, one forced.
queue.requestEndTurn(7)                       -- t=10.0 busy, cannot
now = 10.1; queue.requestEndTurn(7)           -- deferred by the rate guard
now = 10.4; queue.requestEndTurn(7)           -- busy, cannot
host_state.busy, host_state.blocker = false, 5
now = 10.7; queue.requestEndTurn(7)           -- cannot, blocker 5
host_state.can, host_state.blocker, host_state.processing = true, 0, true
now = 11.0; queue.requestEndTurn(7, { REASON = "UserForced" })
check("three requests and the forced one reached the host", requested, 4)

now = 11.25
handlers.LocalPlayerTurnEnd()
local waits = events("end_turn_wait")
check("one end_turn_wait for the turn", #waits, 1)
local w = waits[1]
check("…counts the sent requests", has(w, '"requests":4'), true)
check("…and the forced one", has(w, '"forced":1'), true)
check("…first request to turn end", has(w, '"wait":1.25'), true)
check("…last request to turn end", has(w, '"after_last":0.25'), true)
check("…busy samples", has(w, '"busy":2'), true)
check("…cannot-end samples", has(w, '"cannot":3'), true)
check("…processing samples", has(w, '"processing":1'), true)
check("…the blocker by type", has(w, '"blockers":{"5":1}'), true)
check("…the live Quick Movement", has(w, '"quick_movement":false'), true)
check("…the live Quick Combat", has(w, '"quick_combat":true'), true)
check("…and the UI clock at turn end", has(w, '"ui_now":11.25'), true)
check("…and the timescale the turn ran at", has(w, '"scale":1'), true)

-- 2. Once per turn: a second turn-end callback for the same turn is silent.
handlers.LocalPlayerTurnEnd()
check("no second event for the same turn", #events("end_turn_wait"), 1)

-- 3. A turn whose end was never requested by us reports nothing.
Game.GetCurrentGameTurn = function() return 8 end
handlers.LocalPlayerTurnEnd()
check("no event for a turn we never asked to end", #events("end_turn_wait"), 1)

-- 4. A host without the predicates (older build) still ends the turn.
UI.IsGameCoreBusy, UI.CanEndTurn, UI.IsProcessingMessages = nil, nil, nil
NotificationManager, UserConfiguration = nil, nil
now = 20.0
local before = requested
local ok = pcall(function() queue.requestEndTurn(8) end)
check("missing predicates do not stop the request", ok and requested == before + 1, true)
now = 20.5
handlers.LocalPlayerTurnEnd()
check("…and the turn still reports", #events("end_turn_wait"), 2)
check("…with nothing counted", has(events("end_turn_wait")[2], '"busy":0'), true)

-- 5. An AI phase that never hands the turn back (G84 t117): 30 s after our
-- turn ended with the turn number unchanged, one `ai_phase_stall` with what
-- the UI shows. A turn that advances, or a second pulse, says nothing more.
check("the HUD pulse asks for the stall check first",
	has(io.open(here .. "/CivvisControlAgent.lua"):read("*a"),
		"if rejected then CivvisQueue.noteUiPulse(source, rejected); return; end\n\tpcall(CivvisQueue.checkAiPhaseStall);"), true)
local turnNow = 8
Game.GetCurrentGameTurn = function() return turnNow end
UI.IsGameCoreBusy = function() return false end
local liveContext = rawget(_G, "ContextPtr")
ContextPtr = { LookUpControl = function(_, path)
	return { IsHidden = function() return path ~= "/InGame/DiplomacyActionView" end }
end }
ExposedMembers = { CivvisEventLocks = { held = { [7] = { ctx = "WonderBuiltPopup", turn = 8, at = 20.4 } },
                                         count = 1, overflow = 0 } }
now = 40.0
check("not before AiPhaseStallSeconds", queue.checkAiPhaseStall(), false)
now = 50.6
check("a stalled AI phase is named", queue.checkAiPhaseStall(), true)
local stall = events("ai_phase_stall")[1]
check("…for our turn", has(stall, '"turn":8'), true)
check("…with how long since our turn ended", has(stall, '"waited":30.1'), true)
check("…and which views were up", has(stall, '"visible":["DiplomacyActionView"]'), true)
check("…and the core's own busy flag", has(stall, '"core_busy":false'), true)
check("…and every UI event lock still held, by context", has(stall, '"ctx":"WonderBuiltPopup","id":7'), true)
check("…with a record behind it, or the game never writes it to the log", #events("ai_phase_stall_flush"), 1)
now = 70.0
check("once per stall", queue.checkAiPhaseStall(), false)
check("…one event", #events("ai_phase_stall"), 1)
check("…one record behind it", #events("ai_phase_stall_flush"), 1)
turnNow = 9
now = 90.0
check("a turn that advanced is never a stall", queue.checkAiPhaseStall(), false)

-- parity-wcclean-20261225T171602Z, net_message_debug.log:6469–6556.
-- Seat 3 was still visible to the UI 30.3 s in. The last seat finished
-- 90 s after End Turn and turn 104 opened at 94 s.
do
	local oldPlayers, oldManager, oldSegment, oldDB = Players, PlayerManager, Game.GetCurrentTurnSegment, rawget(_G, "DB")
	local active, scans = {}, 0
	PlayerManager = {GetAliveIDs = function()
		scans = scans + 1
		return {0,1,2,3,4,5,7,8,9,10,12,13,14,62,63}
	end, GetAliveMajorIDs = function() return {0} end}
	Players = setmetatable({}, {__index = function(_, pid)
		return {IsTurnActive = function() return active[pid] end}
	end})
	local function start(turn)
		turnNow, now = turn, 100
		queue.endTurnWait = {turn=turn, emitted=true, ended_at=now}
		queue.parkingClosedTurn, queue.congressHandoffTurn = turn, nil
	end
	local function pulse(sec, ...)
		active, now = {}, 100 + sec
		for _, p in ipairs({...}) do active[p] = true end
		return queue.checkAiPhaseStall()
	end
	start(103)
	for i = 1,4 do assert(not pulse(i, 1)) end
	check("short rival turns never scan the roster", scans, 0)
	for _, row in ipairs({{5,2},{10,3},{15,3},{20,3},{25,3},{30.3,3},{35,4},{40,4},{45,5},
	                     {50,7},{55,8},{58,9},{62,10},{65,12},{70,13},{76,14},{81,62},{87,63},{90}}) do
		assert(not pulse(unpack(row)), "healthy t103 was stopped at +" .. row[1])
	end
	check("at most one scan per five seconds on a slow phase", scans <= 18, true)
	turnNow = 104
	check("the next game turn discards the sequence", pulse(94, 0), false)

	-- parity-wcrecord-20261225T162147Z:677–684. The first two seats
	-- finished in the same second. Seat 3 remained active through shutdown.
	start(82)
	assert(not pulse(5,3) and not pulse(15) and not pulse(25,3,4))
	check("one stuck rival is still reported after 30 s", pulse(30,3), true)
	local report = events("ai_phase_stall")[2]
	check("the stuck rival is named", has(report, '"active_players":[3]'), true)
	assert(not pulse(31,3) and not pulse(32,2) and not pulse(33,0) and not pulse(34,3,5))
	check("same, earlier, local and ambiguous seats cannot clear a report", #events("ai_phase_advanced"), 0)
	assert(not pulse(34.5,4))
	check("a later rival resolves the earlier report", #events("ai_phase_advanced"), 1)
	local signal = events("ai_phase_advanced")[1]
	check("the resolution names that report", has(signal, '"stall_id":1'), true)
	check("a second rival can hang on the same turn", pulse(64.5,4), true)
	check("the second report has its own identity", has(events("ai_phase_stall")[3], '"stall_id":2'), true)
	assert(not pulse(90,3) and not pulse(95,4))
	check("no new activity from an old seat", #events("ai_phase_advanced"), 1)

	-- T81 reopened seat zero in TURNSEG_WORLDCONGRESS_2. The next
	-- end on the same numbered turn starts an independent rival phase.
	Game.GetCurrentTurnSegment, DB = function() return 22 end, {MakeHash = function() return 22 end}
	queue.closedNativeSegment = 11
	active = {[0]=true}
	queue.observeCongressHandback(82, Players[0])
	check("a proved Congress handback resolves the old phase", #events("ai_phase_advanced"), 2)
	check("our own voting segment cannot be a rival stall", pulse(140,0), false)
	handlers.LocalPlayerTurnEnd()
	assert(not pulse(145,1) and not pulse(150,2))
	check("the next phase can advance from seat one", pulse(171,2), false)
	check("the new rival can still stall", pulse(180,2), true)
	pcall(handlers.LocalPlayerTurnBegin) -- the rest of the turn needs a full host
	check("a genuine turn begin also ends the outstanding wait", pulse(215,0), false)
	check("the handback names its warning", has(events("ai_phase_advanced")[3], '"stall_id":3'), true)
	handlers.LocalPlayerTurnEnd()
	assert(not pulse(220,1))
	now = 340
	handlers.LocalPlayerTurnEnd()
	check("a duplicate end cannot delay another hang", pulse(245,1), true)
	check("one timing receipt per game turn", #events("end_turn_wait"), 2)
	CivvisControlConfig.Hotseat = true -- the companion seats also set this
	start(83)
	local beforeScans = scans
	assert(not pulse(10,1) and not pulse(20,2))
	check("no extra roster scan in Hot Seat or companion seats", scans, beforeScans)
	check("the original timeout remains in those seats", pulse(30,3), true)
	assert(not pulse(35,4))
	check("their warnings never follow the next rival", scans, beforeScans+1)
	CivvisControlConfig.Hotseat = nil
	Players, PlayerManager, Game.GetCurrentTurnSegment, DB = oldPlayers, oldManager, oldSegment, oldDB
end
ContextPtr = liveContext

-- 6. The debug timescale arm (default off) and the real-seconds clock under
-- it. `timescale N` speeds the UI clock up (G95: 1.94x), so every mod timer
-- runs on CivvisClock (the UI clock divided by the commanded scale, rebased
-- when the scale changes); every turn end checks that over >= 30 s windows
-- and reverts on any disagreement; game end reverts too.
local agentSource = io.open(here .. "/CivvisControlAgent.lua"):read("*a")
check("Initialize only marks the timescale pending", has(agentSource, "CivvisQueue.timescalePending = true;"), true)
check("…turn begin starts it, after the load", has(agentSource,
	"\tensureStarted();\n\tpcall(CivvisQueue.startPendingTimescale);"), true)
queue.timescalePending = nil
check("nothing pending, nothing starts", queue.startPendingTimescale(), false)
queue.timescalePending = true
pcall(queue.startPendingTimescale)
check("a pending start runs once", queue.timescalePending, false)
check("turn end checks the clock", has(agentSource, "\tpcall(CivvisQueue.checkTimescaleClock);\nend;"), true)
check("victory reverts it", has(agentSource, 'pcall(CivvisQueue.resetTimescale, "game_over");'), true)
check("our defeat reverts it", has(agentSource, 'pcall(CivvisQueue.resetTimescale, "defeated");'), true)
-- No duration reads the raw UI clock: only CivvisClock itself and emit's
-- last-resort timestamp do.
local rawReads = 0
for line in agentSource:gmatch("[^\n]+") do
	if line:find("UI.GetElapsedTime(", 1, true) and not line:match("^%s*%-%-") then
		rawReads = rawReads + 1
	end
end
check("only CivvisClock and emit's fallback read the raw UI clock", rawReads, 2)

local clock = rawget(_G, "CivvisClock")
local commands = {}
local revertThrows = false
AutoProfiler = { RunCommand = function(cmd)
	if revertThrows and cmd == "timescale 1" then error("console gone") end
	commands[#commands + 1] = cmd
end }
local wallNow = 1000
Automation.GetTime = function() return wallNow end
local function fresh()
	queue.timescale = nil
	clock.scale, clock.offset = 1, 0
	ExposedMembers = {}
	commands = {}
end
local function ack(name, scale)
	ExposedMembers.CivvisClockAck.scale[name] = scale
	ExposedMembers.CivvisClockAck.at[name] = now
end
local function lastTimescale() local e = events("timescale"); return e[#e] end

-- The clock: the UI clock itself at scale 1, continuous across a rescale.
fresh()
now = 100.25
check("at scale 1 the clock IS the UI clock", clock.now(), 100.25)
check("rescaling shares the scale", clock.setScale(2), true)
check("…with every context", ExposedMembers.CivvisTimeScale, 2)
check("…without a jump", clock.now(), 100.25)
now = 120.25
check("20 UI seconds at 2x are 10 real ones", clock.now(), 110.25)
clock.setScale(1)
check("back at 1, still no jump", clock.now(), 110.25)
now = 130.25
check("…and real time again", clock.now(), 120.25)

-- Off unless asked; refused without a shared table.
fresh()
check("off unless asked", queue.startTimescale(nil), false)
check("…or asked for 1", queue.startTimescale(1), false)
check("…or for nonsense", queue.startTimescale(100), false)
check("nothing ran", #commands, 0)
ExposedMembers = setmetatable({}, { __newindex = function() error("read-only") end })
check("no shared table, no timescale", queue.startTimescale(2), false)
check("…the console untouched", #commands, 0)
check("…and the clock unscaled", clock.scale, 1)

-- Applied: the command, the shared scale and a fresh acknowledgement table.
fresh()
now, wallNow = 200.0, 2000
check("asked for 2, it runs", queue.startTimescale(2), true)
check("…the console command", commands[1], "timescale 2")
check("…journaled", has(lastTimescale(), '"phase":"applied"'), true)
check("…the clock divides by 2", clock.scale, 2)
check("…every context is told", ExposedMembers.CivvisTimeScale, 2)
check("…acknowledgements start empty", next(ExposedMembers.CivvisClockAck.at), nil)
check("a second start is refused", queue.startTimescale(2), false)

-- At 2x the AI-phase stall still waits 30 REAL seconds (60 UI seconds).
local stallTurn = 30
Game.GetCurrentGameTurn = function() return stallTurn end
local liveContext2 = rawget(_G, "ContextPtr")
ContextPtr = { LookUpControl = function() return { IsHidden = function() return true end } end }
queue.endTurnWait = { turn = stallTurn, emitted = true, ended_at = clock.now() }
now = 240.0
check("40 UI seconds at 2x are not a stall", queue.checkAiPhaseStall(), false)
-- AutoClose can be absent on the first handoff.
ExposedMembers.CivvisEventLocks = nil
local errorsBeforeStall = #events("agent_error")
now = 261.0
check("30.5 real seconds are", queue.checkAiPhaseStall(), true)
check("…a missing event-lock ledger is not an agent error", #events("agent_error"), errorsBeforeStall)
check("…reported in real seconds", has(events("ai_phase_stall")[#events("ai_phase_stall")], '"waited":30.5'), true)
ContextPtr = liveContext2

-- A correct conversion is kept: 60 UI seconds in 30 wall seconds read as 30.
fresh()
now, wallNow = 300.0, 3000
queue.startTimescale(2)
now, wallNow = 330.0, 3015
ack("Heartbeat", 2)
queue.checkTimescaleClock()
check("no verdict before 30 s of wall time", #events("timescale_clock"), 0)
now, wallNow = 360.0, 3030
ack("Heartbeat", 2); ack("DiplomacyActionView", 2)
ExposedMembers.CivvisFrameClock = { scale = 2, ratio = 1.0, at = now }
queue.checkTimescaleClock()
local clk = events("timescale_clock")[#events("timescale_clock")]
check("the UI clock ran 2x", has(clk, '"ratio":2'), true)
check("…the real clock kept wall time", has(clk, '"real_ratio":1'), true)
check("…the Heartbeat saw the scale", has(clk, '"heartbeat":true'), true)
check("…its frames kept pace", has(clk, '"frame_ratio":1'), true)
check("…so the timescale stays", #commands, 1)
-- The next window starts where this one ended.
now, wallNow = 380.0, 3040
queue.checkTimescaleClock()
check("windows do not overlap", #events("timescale_clock"), 1)

-- A Heartbeat that never saw the scale (no ack since the timescale): revert.
fresh()
now, wallNow = 400.0, 4000
queue.startTimescale(2)
now, wallNow = 460.0, 4030
queue.checkTimescaleClock()
check("no Heartbeat acknowledgement reverts", commands[2], "timescale 1")
check("…saying why", has(lastTimescale(), '"why":"heartbeat_unscaled"'), true)
check("…and the clock is real time again", clock.scale, 1)
check("…for every context", ExposedMembers.CivvisTimeScale, 1)

-- A context that read a different scale since the timescale: revert.
fresh()
now, wallNow = 500.0, 5000
queue.startTimescale(2)
now, wallNow = 560.0, 5030
ack("Heartbeat", 2); ack("WonderBuiltPopup", 1)
queue.checkTimescaleClock()
check("an unscaled context reverts", has(lastTimescale(), '"why":"context_unscaled"'), true)
check("…naming it", has(events("timescale_clock")[#events("timescale_clock")], '"unscaled":["WonderBuiltPopup"]'), true)

-- Frame deltas that do not scale with the UI clock read low in EVERY window:
-- the second low window in a row reverts. One low window (a hitch) does not,
-- and a normal window in between starts the count again.
fresh()
now, wallNow = 600.0, 6000
queue.startTimescale(2)
local function window(ratio)
	now, wallNow = now + 60.0, wallNow + 30
	ack("Heartbeat", 2)
	ExposedMembers.CivvisFrameClock = { scale = 2, ratio = ratio, at = now }
	queue.checkTimescaleClock()
end
window(0.5)
check("one low frame window is a hitch, not a verdict", #commands, 1)
window(0.95)
window(0.5)
check("…and a normal window in between starts the count again", #commands, 1)
window(0.5)
check("unscaled frame deltas revert on the second low window in a row", has(lastTimescale(), '"why":"frame_clock_off"'), true)

-- Frame deltas a little behind the UI clock (G96: 0.91, capped long frames)
-- only slow the pulses: kept. Ahead of it would hurry them: revert.
fresh()
now, wallNow = 1000.0, 10000
queue.startTimescale(2)
now, wallNow = 1060.0, 10030
ack("Heartbeat", 2)
ExposedMembers.CivvisFrameClock = { scale = 2, ratio = 0.91, at = now }
queue.checkTimescaleClock()
check("frame deltas at 0.91 keep the timescale", #commands, 1)
fresh()
now, wallNow = 1100.0, 11000
queue.startTimescale(2)
now, wallNow = 1160.0, 11030
ack("Heartbeat", 2)
ExposedMembers.CivvisFrameClock = { scale = 2, ratio = 1.2, at = now }
queue.checkTimescaleClock()
check("frame deltas ahead of the UI clock revert", has(lastTimescale(), '"why":"frame_clock_off"'), true)

-- An engine that runs faster than commanded: the real clock is off; revert.
fresh()
now, wallNow = 700.0, 7000
queue.startTimescale(2)
now, wallNow = 790.0, 7030
ack("Heartbeat", 2)
queue.checkTimescaleClock()
check("a 3x UI clock under scale 2 reverts", has(lastTimescale(), '"why":"real_clock_off"'), true)
check("…its real ratio", has(events("timescale_clock")[#events("timescale_clock")], '"real_ratio":1.5'), true)

-- A revert the console refuses leaves the engine scaled, so the clock keeps
-- dividing; game end reverts a kept timescale.
fresh()
now, wallNow = 800.0, 8000
queue.startTimescale(2)
revertThrows = true
check("a failed revert reports false", queue.resetTimescale("game_over"), false)
check("…and the clock still divides", clock.scale, 2)
revertThrows = false
fresh()
now, wallNow = 900.0, 9000
queue.startTimescale(2)
check("game end reverts", queue.resetTimescale("game_over"), true)
check("…with the reason", has(lastTimescale(), '"why":"game_over"'), true)
check("…once", queue.resetTimescale("game_over"), false)

-- The in-game A/B: two scales alternate in blocks of turns, each switch a
-- console command plus a clock rebase that restarts the check's window.
fresh()
check("source: the pending start prefers the A/B", has(agentSource,
	"return CivvisQueue.startTimescaleAB(cfg.DebugTimeScaleAB, cfg.DebugTimeScaleABTurns);"), true)
check("source: every turn begin picks the block's scale", has(agentSource,
	"pcall(CivvisQueue.timescaleBlock, try(function() return Game.GetCurrentGameTurn(); end, nil));"), true)
check("a nonsense A/B is refused", queue.startTimescaleAB("3", 10), false)
check("…so is a scale out of range", queue.startTimescaleAB("3,9", 10), false)
check("…and nothing ran", #commands, 0)
now, wallNow = 1000.0, 20000
check("an A/B starts at its first scale", queue.startTimescaleAB("3,4", 10), true)
check("…the console command", commands[1], "timescale 3")
queue.timescaleBlock(1)
check("turns 1-9 stay at the first scale", #commands, 1)
now = 1030.0  -- 10 real seconds at 3x
local before = clock.now()
queue.timescaleBlock(10)
check("turn 10 switches to the second scale", commands[2], "timescale 4")
check("…the clock divides by it", clock.scale, 4)
check("…without a jump", clock.now(), before)
check("…every context is told", ExposedMembers.CivvisTimeScale, 4)
check("…journaled with its turn", has(lastTimescale(), '"phase":"ab_switch"'), true)
now, wallNow = 1070.0, 20010
check("40 UI seconds at 4x are 10 real", clock.now(), before + 10)
-- The check's window restarted at the switch (wall 20000): 120 UI-s in 30
-- wall-s at 4x reads real_ratio 1, not a mix of the two scales.
now, wallNow = 1150.0, 20030
ack("Heartbeat", 4)
queue.checkTimescaleClock()
check("the window after a switch reads one scale", has(events("timescale_clock")[#events("timescale_clock")], '"real_ratio":1,'), true)
queue.timescaleBlock(15)
check("the same block does not switch again", #commands, 2)
-- G114 t190: a popup's AutoClose ticked in the switch's own frame, BEFORE the
-- switch, so it acked the old scale at the switch's UI time, then closed and
-- never ticked again. That stale ack is not an unscaled context (one strictly
-- after a switch still is: "an unscaled context reverts" above).
ack("NaturalDisasterPopup", 4)
queue.timescaleBlock(20)
check("turn 20 switches back", commands[3], "timescale 3")
now, wallNow = now + 90, wallNow + 30
ack("Heartbeat", 3)
queue.checkTimescaleClock()
check("an ack from the switch's own frame does not revert", #commands, 3)
check("…the scale holds", clock.scale, 3)
check("…and nothing is named unscaled", has(events("timescale_clock")[#events("timescale_clock")], "NaturalDisasterPopup"), false)
revertThrows = false
AutoProfiler.RunCommand = function(cmd) if cmd == "timescale 4" then error("refused") end; commands[#commands + 1] = cmd end
queue.timescaleBlock(30)
check("a refused switch reverts the timescale", has(lastTimescale(), '"why":"ab_switch_failed"'), true)
check("…to real time", clock.scale, 1)
queue.timescaleBlock(40)
check("…and the A/B stops", commands[#commands], "timescale 1")
queue.timescaleAB = nil
AutoProfiler = { RunCommand = function(cmd) commands[#commands + 1] = cmd end }

-- A raising RunCommand: journaled, never applied, nothing to revert.
fresh()
AutoProfiler = { RunCommand = function() error("console unavailable") end }
check("a raising RunCommand reports not applied", queue.startTimescale(2), false)
check("…with the error journaled", has(lastTimescale(), "console unavailable"), true)
check("…the clock unscaled", clock.scale, 1)
check("…and nothing to revert", queue.resetTimescale("game_over"), false)
fresh()
AutoProfiler = nil
Automation.GetTime = nil

if failures > 0 then
	print(string.format("\n%d check(s) failed", failures))
	os.exit(1)
end
print("\nall end-turn-wait checks passed")
