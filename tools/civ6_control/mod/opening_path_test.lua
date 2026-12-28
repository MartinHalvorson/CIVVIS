-- A game's very first path read can precede the unit blocker. Settle the
-- real ready batch twice, first before and then after the engine is ready.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local src = file:read("*a")
file:close()

local blocker, path, reads, applied, rows, held
local unit = { GetMovesRemaining = function() return 2 end }
local env = setmetatable({
	cfg = { OrdersPollTicks = 1, OrderQueue = true },
	CivvisBoard = {}, CivvisQueue = { pendingCount = function() return 0 end },
	CivvisClock = { stamp = function() end },
	CivvisFrames = { settled = true },
	EndTurnBlockingTypes = { NO_ENDTURN_BLOCKING = 0 },
	currentBlocker = function() return blocker end,
	liveUnit = function(pid, id)
		assert(pid == 0)
		if id == 65536 then return unit end
	end,
	UnitManager = { GetMoveToPathEx = function(actor, index)
		assert(actor == unit and index == 32 * 74 + 13)
		reads = reads + 1
		return path
	end },
	Map = { GetPlotIndex = function(x, y) return y * 74 + x end },
	try = function(f, fallback) local ok, v = pcall(f); if ok then return v end; return fallback end,
	emit = function(k) if k == "opening_path_wait" then held = held + 1 end end,
	ordersReady = function() return #rows end,
	fetchOrders = function() return rows end,
	applyOrders = function(_, _, _, batch) assert(batch == rows); applied = applied + 1 end,
}, { __index = _G })
local function run(code)
	local chunk
	if setfenv then
		chunk = assert(loadstring(code))
		setfenv(chunk, env)
	else
		chunk = assert(load(code, "agent", "t", env))
	end
	chunk()
end
run(assert(src:match("(CivvisBoard.MOVES_RESTORED_PATIENCE = %d+;)")))
run(assert(src:match("(CivvisBoard.capToTurn = function.-\nend;)")))
run(assert(src:match("(CivvisBoard.openingPathPending = function.-\nend;)")))
run(assert(src:match("(local function settleTurn.-CivvisSettleTurn = settleTurn;)")))
local function reset(turn, frame)
	env.awaiting = { turn = turn or 1, frame = frame or 0, ticks = 0, polls = 0, done = false }
	env.cfg.Hotseat, env.cfg.CapMovesToReach = false, true
	path = { plots = { 1 }, turns = { 1 } }
	blocker, reads, applied, held = 0, 0, 0, 0
	rows = { { kind = "research", verb = "TECH_ASTROLOGY" },
	         { kind = "unit", subject = 65536, verb = "MOVE_TO", x = 13, y = 32 } }
end
local function poll()
	assert(not env.CivvisSettleTurn({}, 0, env.awaiting.turn, function() error("fallback") end))
end
reset()
poll()
assert(applied == 0 and not env.awaiting.done and held == 1, "the opening batch arrived before pathfinding")
blocker = 7
poll()
assert(applied == 1 and env.awaiting.done and env.awaiting.source == "civvis")
assert(reads == 1, "the normal order guard owns the final path check")
assert(env.CivvisSettleTurn({}, 0, 1) and applied == 1, "no second send")

reset()
poll()
path = { plots = { 1, 2 }, turns = { 1, 1 } }
poll()
assert(applied == 1 and held == 1, "a working path also releases the batch")

reset()
for _ = 1, env.CivvisBoard.MOVES_RESTORED_PATIENCE + 1 do
	poll()
	if applied > 0 then break end
end
assert(applied == 1 and held == 1, "a real obstruction must reach the existing refusal path")

reset(); blocker = 7; poll(); assert(applied == 1 and reads == 0)
reset(); blocker = nil; poll(); assert(applied == 1 and reads == 0)
reset(); path = nil; poll(); assert(applied == 1)
reset(); path = { plots = { 1, 2 }, turns = { 1, 2 } }; poll(); assert(applied == 1)
reset(); rows[2].subject = 999; poll(); assert(applied == 1 and reads == 0)
reset(); unit.GetMovesRemaining = function() return 0 end; poll(); assert(applied == 1 and reads == 0)
unit.GetMovesRemaining = function() return 2 end
reset(); rows = {}; poll(); assert(applied == 1 and reads == 0)
reset(); rows[2].verb = "FOUND_CITY"; poll(); assert(applied == 1 and reads == 0)
reset(); env.cfg.Hotseat = true; poll(); assert(applied == 1 and reads == 0)
reset(); env.cfg.CapMovesToReach = false; poll(); assert(applied == 1 and reads == 0)
reset(2); poll(); assert(applied == 1 and reads == 0)
reset(1, 1); poll(); assert(applied == 1 and reads == 0)
print("opening paths OK")
