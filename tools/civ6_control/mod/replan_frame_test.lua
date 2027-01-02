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

-- Mid-turn replan frames and the tiles delta: after the opening orders
-- settle, a board with newly revealed ground and movement left to spend on
-- it is exported again and the same turn answered again — and the revealed
-- ground crosses with it instead of waiting for the periodic sweep.
--
-- ⚠ Loads the SHIPPED `CivvisControlAgent.lua` with `ReplanFrames = 2` and
-- drives `CivvisFrames`, `CivvisTiles` and the tile exporter against a fake
-- host with a 4x3 map whose revealed set the test controls.
--
-- What is checked:
--   1. a fresh turn wants no frame: nothing revealed, nobody to move;
--   2. the delta sweep sends only plots revealed since the last board went
--      out (stamped `delta`), sends nothing when nothing changed, and
--      re-sends a plot that changed hands; the full sweep re-primes it;
--   3. revealed ground + a unit with movement opens a `replan_frame` with
--      reason `revealed`, re-arms the queue's tick budget and restarts the
--      counters; the cap holds after `ReplanFrames` frames;
--   4. revealed ground with NO movement left opens nothing, nor does it a
--      third time in a turn the planner inside the game thought about long;
--   5. a strike still opens a `combat_frame` under `ReplanFrames` alone;
--   6. with `ReplanFrames` unset, `observe` is inert and a reveal opens nothing;
--   7. a mission to a Neutral rival opens one more frame, past the cap too,
--      after the mission's own scene has closed (bounded wait).
--
-- Run: lua5.1 tools/civ6_control/mod/replan_frame_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end

local EXPORTS = { CivvisApplyOrders = true, CivvisQueue = true, CivvisResolveActions = true,
                  CivvisFrames = true, CivvisTiles = true, CivvisLedger = true,
                  CivvisExportTiles = true, CivvisOrdersReady = true, CivvisFetchOrders = true }
local LOG = {}
Automation = { Log = function(line) LOG[#LOG + 1] = line end }
-- `ExportState` is ON so the tile exporter runs; the full board export is
-- never invoked here (CivvisFrames.begin pcalls it and we switch the flag
-- off around `begin`, because that export walks the whole host API).
CivvisControlConfig = { ReplanFrames = 2, ExportState = true, TileExportEvery = 25,
                        OrdersDb = "/tmp/fake.sqlite", RunTag = "test-run" }
UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y" }
UnitCommandTypes = {}

-- A 4x3 map. `revealed[key]` and `owner[key]` are what the host would answer.
local W, H = 4, 3
local revealed, owner, visible = {}, {}, {}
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
Map = { GetPlotDistance = function(x1, y1, x2, y2) return math.max(math.abs(x1 - x2), math.abs(y1 - y2)) end,
        GetGridSize = function() return W, H end,
        GetPlot = function(x, y) return plotObject(x, y) end,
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
		return setmetatable({}, { __index = function(_, name) return { UnitType = name, Combat = 20, RangedCombat = 0 } end })
	end
	return emptyTable()
end })
local channel = { ready = {}, orders = {} }
DB = { Query = function(sql)
	if sql == "SELECT count(*) AS n FROM civvis.ready" then return { { n = #channel.ready } } end
	if sql:find("civvis.ready", 1, true) then return channel.ready end
	if sql:find("civvis.orders", 1, true) then return channel.orders end
	return {}
end }
setmetatable(_G, { __index = function(_, k)
	if EXPORTS[k] then return rawget(_G, k) end
	return stub()
end })

local host = { units = {}, ops = {} }
local PID = 0
local function unitObject(u)
	return {
		GetID = function() return u.id end, GetX = function() return u.x end, GetY = function() return u.y end,
		GetMovesRemaining = function() return u.moves end, GetUnitType = function() return u.kind end,
		GetAttacksRemaining = function() return u.attacks end,
		GetType = function() return u.kind end, GetDamage = function() return 0 end,
		GetGreatPerson = function() return nil end, GetFortifyTurns = function() return 0 end,
		GetFormationUnitCount = function() return 1 end,
		GetComponentID = function() return { player = 0, id = u.id } end,
	}
end
UnitManager = {
	GetUnit = function(pid, id) local u = host.units[id]; return u and unitObject(u) or nil end,
	CanStartOperation = function() return true end,
	RequestOperation = function(unit, hash, params) host.ops[#host.ops + 1] = { id = unit.GetID(), op = hash } end,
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
		for _, u in pairs(host.units) do objs[#objs + 1] = unitObject(u) end
		table.sort(objs, function(a, b) return a.GetID() < b.GetID() end)
		return { Members = members(objs) }
	end,
	GetCities = function() return { Members = members({}) } end,
	GetDiplomacy = function() return { IsAtWarWith = function() return false end } end,
	GetResources = function() return { IsResourceVisible = function() return false end } end,
	GetScore = function() return 0 end,
	GetTreasury = function() return { GetGoldBalance = function() return 0 end } end,
	IsTurnActive = function() return true end,
}, { __index = function() return stub() end })
Players = setmetatable({}, { __index = function(_, pid)
	if pid == PID then return player end
	return setmetatable({ IsBarbarian = function() return true end,
		GetUnits = function() return { Members = members({}) } end,
		GetCities = function() return { Members = members({}) } end }, { __index = function() return stub() end })
end })
PlayerManager = { GetAliveIDs = function() return { PID, 63 } end, GetAliveMajorIDs = function() return { PID } end }
PlayersVisibility = setmetatable({}, { __index = function()
	return { IsVisible = function(_, x, y) return visible[key(x, y)] ~= false end,
	         IsRevealed = function(_, x, y) return revealed[key(x, y)] == true end }
end })
Game = { GetLocalPlayer = function() return PID end, GetCurrentGameTurn = function() return 12 end }

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtime_err = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtime_err))

local frames = rawget(_G, "CivvisFrames")
local tiles = rawget(_G, "CivvisTiles")
local queue = rawget(_G, "CivvisQueue")
local ledger = rawget(_G, "CivvisLedger")
local exportTiles = rawget(_G, "CivvisExportTiles")
rawget(_G, "CivvisResolveActions")()
assert(type(frames) == "table", "CivvisFrames is not exported")
assert(type(tiles) == "table", "CivvisTiles is not exported")
assert(type(exportTiles) == "function", "CivvisExportTiles is not exported")

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		print(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		print(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function count(kind)
	local n = 0
	for _, line in ipairs(LOG) do if line:find('"kind":"' .. kind .. '"', 1, true) then n = n + 1 end end
	return n
end
local function lastEvent(kind)
	for i = #LOG, 1, -1 do if LOG[i]:find('"kind":"' .. kind .. '"', 1, true) then return LOG[i] end end
	return nil
end
local function has(line, needle) return line ~= nil and line:find(needle, 1, true) ~= nil end
-- `begin` pcalls the full board export; keep it off around the call.
local function beginFrame(turn)
	CivvisControlConfig.ExportState = false
	frames.begin(player, PID, turn)
	CivvisControlConfig.ExportState = true
end

-- 1. A fresh turn wants nothing.
frames.reset()
frames.observe(player, PID, 12)
check("fresh turn: nothing revealed", frames.revealed, 0)
check("fresh turn: no frame wanted", frames.wanted(), false)

-- 2. The delta sweep.
revealed[key(0, 0)] = true; revealed[key(1, 0)] = true; revealed[key(1, 1)] = true
local before = count("tiles")
check("first delta sends every revealed plot", tiles.sweep(player, PID, 12, 1), 3)
check("…as one tiles chunk", count("tiles"), before + 1)
check("…stamped delta", has(lastEvent("tiles"), '"delta":true'), true)
check("…with the frame", has(lastEvent("tiles"), '"frame":1'), true)
check("…and a tiles_delta summary", has(lastEvent("tiles_delta"), '"plots":3'), true)
before = count("tiles")
check("nothing new: nothing sent", tiles.sweep(player, PID, 12, 1), 0)
check("…no tiles chunk", count("tiles"), before)
revealed[key(2, 2)] = true
check("one new plot: one plot sent", tiles.sweep(player, PID, 12, 2), 1)
check("…and it is that plot", has(lastEvent("tiles"), '"x":2,"y":2'), true)
owner[key(0, 0)] = 3
check("a plot that changed hands is re-sent", tiles.sweep(player, PID, 13, 0), 1)
check("…with its new owner", has(lastEvent("tiles"), '"o":3'), true)
-- The full sweep (turn 25 on the cadence) re-primes `known`: the next delta
-- is empty, and the full chunks carry no delta stamp.
before = count("tiles_done")
exportTiles(player, PID, 25)
check("the full sweep still runs on its cadence", count("tiles_done"), before + 1)
check("…unstamped", has(lastEvent("tiles"), '"delta"'), false)
check("…and re-primes the delta", tiles.sweep(player, PID, 25, 1), 0)
-- Between sweeps, the ordinary turn-start call is a delta.
revealed[key(3, 2)] = true
before = count("tiles")
check("turn 26's exporter call is the delta", exportTiles(player, PID, 26), 1)
check("…one chunk", count("tiles"), before + 1)
check("…stamped delta, frame 0", has(lastEvent("tiles"), '"delta":true,"frame":0'), true)
CivvisControlConfig.TileDelta = false
revealed[key(0, 2)] = true
check("TileDelta=false withholds the delta", exportTiles(player, PID, 27), 0)
CivvisControlConfig.TileDelta = nil

-- 3. Revealed ground plus movement opens a replan frame; the cap holds.
frames.reset()
host.units[5] = { id = 5, kind = "UNIT_SCOUT", x = 1, y = 1, moves = 2 }
revealed[key(3, 0)] = true
queue.ticks = 99
frames.observe(player, PID, 12)
-- Two: the plot revealed while the delta was withheld was deferred, not lost.
check("observe counts the revealed plots (a withheld one included)", frames.revealed, 2)
check("observe counts the mover", frames.movers, 1)
check("revealed ground with a mover: reason", frames.why(), "revealed")
beginFrame(12)
check("frame 1 opened", frames.current, 1)
check("replan_frame emitted", has(lastEvent("replan_frame"), '"reason":"revealed"'), true)
check("…naming what it saw", has(lastEvent("replan_frame"), '"revealed":2'), true)
check("the queue's tick budget is re-armed", queue.ticks, 0)
check("the revealed counter starts again", frames.revealed, 0)
frames.observe(player, PID, 12)
check("nothing new after the frame: nothing wanted", frames.wanted(), false)
revealed[key(3, 1)] = true
frames.observe(player, PID, 12)
check("a second reveal wants frame 2", frames.wanted(), true)
beginFrame(12)
check("frame 2 opened", frames.current, 2)
revealed[key(2, 0)] = true
frames.observe(player, PID, 12)
check("the cap holds at ReplanFrames", frames.wanted(), false)

-- 3b. Once the turn declined its next frame it is settled: a later tick
-- does not sweep again (the latch), and a new frame or turn clears it.
frames.reset()
check("a fresh turn is not settled", frames.settled, false)
frames.settled = true
beginFrame(12)
check("begin clears the latch", frames.settled, false)

-- 4. Revealed ground with nobody to move on it opens nothing.
frames.reset()
host.units[5].moves = 0
revealed[key(2, 1)] = true
frames.observe(player, PID, 12)
check("no movement left: revealed but not wanted", frames.revealed > 0 and not frames.wanted(), true)
host.units[5].moves = 2

-- 4b. The planner inside the game answers while the player waits. Once a
-- turn's looks took long, revealed ground opens no third one; the second look
-- and every other reason stay, and so does the app's planner.
do
	local cfg, long, asked = CivvisControlConfig, true, {}
	CivvisSolo = { newcomers = function() return 1 end, channel = {
		emit = function(_, _, line) LOG[#LOG + 1] = line end,
		costly = function(turn) asked[#asked + 1] = turn; return long end,
	} }
	local function look(current, embedded)
		cfg.SoloEmbedded = embedded
		frames.reset()
		frames.current = current
		owner[key(0, 0)] = owner[key(0, 0)] + 1 -- a plot that changed hands is news
		frames.observe(player, PID, 12)
		return frames.revealed > 0 and frames.why()
	end
	check("a second look comes whatever the first took", look(0, true), "revealed")
	check("...and asks no price", #asked, 0)
	check("no third look at a long turn", look(1, true), nil)
	check("...of this very turn", asked[1], 12)
	frames.noteStrike()
	check("...but for a strike", frames.why(), "strike")
	frames.strikes, frames.requested = 0, true
	check("...or an air assault", frames.why(), "air_assault")
	long = false
	check("a third look while thinking is short", look(1, true), "revealed")
	long = true
	check("the app's planner keeps its third look", look(1, nil), "revealed")
	check("...without asking", #asked, 2)
	frames.costly = true
	frames.reset()
	check("a new turn starts afresh", frames.costly, false)
	cfg.SoloEmbedded, CivvisSolo = nil, nil
end
-- Below, a seat of the built-in engine has nothing new and reads its own ground.
CivvisSolo = setmetatable({ newcomers = function() return 0 end, sharedGround = function() end }, { __index = CivvisSolo })

-- 5. A strike still opens a combat frame under ReplanFrames alone.
frames.reset()
ledger.strike(UnitManager.GetUnit(0, 5), 5, "RANGE_ATTACK", 2, 1, 12)
check("a strike under ReplanFrames: reason", frames.why(), "strike")
beginFrame(12)
check("…opens a combat_frame", has(lastEvent("combat_frame"), '"reason":"strike"'), true)

-- 6. With ReplanFrames unset, observe is inert and a reveal opens nothing.
CivvisControlConfig.ReplanFrames = nil
frames.reset()
revealed[key(0, 1)] = true
frames.observe(player, PID, 12)
check("default off: observe counts nothing", frames.revealed, 0)
check("default off: no frame wanted", frames.wanted(), false)

-- 7. `friendship-asks-the-neutral`: a mission to a Neutral rival opens one
-- more frame, past the cap too, once the mission's own scene has closed.
CivvisControlConfig.ReplanFrames = 2
frames.reset()
check("no mission: no contact frame", frames.wanted(), false)
frames.current = 2
frames.contact = { subject = 4, polls = 0 }
check("a contact wants a frame past the cap", frames.why(), "contact")
local openScene, clock = 77, 100
DiplomacyManager = { FindOpenSessionID = function(_, other) return other == 4 and openScene or nil end }
local realNow = rawget(_G, "CivvisClock").now
rawget(_G, "CivvisClock").now = function() return clock end
check("an open scene is waited for", frames.contactWaits(PID), true)
clock = 101.9
check("...while it stays open", frames.contactWaits(PID), true)
clock = 102
check("...for two seconds at most", frames.contactWaits(PID), false)
frames.contact = { subject = 4, polls = 0 }
rawget(_G, "CivvisClock").now = function() return nil end
local polls = 0
while frames.contactWaits(PID) do polls = polls + 1; assert(polls < 1000, "unbounded wait") end
check("a stalled clock is bounded by polls", polls, 239)
-- Between two rivals of Single Player nobody closes the scene.
do
	local cfg, oldUI, oldSolo = CivvisControlConfig, rawget(_G, "UI"), rawget(_G, "CivvisSolo")
	local busy, person = false, 0
	rawget(_G, "CivvisClock").now = function() return clock end
	CivvisSolo = { beats = 5, draws = 5, time = 5, person = function() return person end }
	UI = { IsGameCoreBusy = function() return busy end, IsProcessingMessages = function() return false end }
	local function from(contact)
		clock, busy, cfg.SoloSeat = 200, false, true
		frames.contact = contact
		check("a mission to a rival waits at first", frames.contactWaits(PID), true)
		clock = 200.4
	end
	from({ subject = 4, polls = 0 })
	busy = true
	check("...while the core is busy", frames.contactWaits(PID), true)
	busy = false
	check("...and no longer once it has taken it up", frames.contactWaits(PID), false)
	from({ subject = 4, polls = 0 })
	busy, clock = true, 202
	check("a core that stays busy keeps the two seconds", frames.contactWaits(PID), false)
	from({ subject = 4, polls = 0 })
	person = 4
	check("a mission to the person waits as ever", frames.contactWaits(PID), true)
	person = 0
	from({ subject = 4, polls = 0, gift = true })
	check("so does a gift", frames.contactWaits(PID), true)
	from({ subject = 4, polls = 0 })
	cfg.SoloSeat = nil
	check("and a seat of any other mode", frames.contactWaits(PID), true)
	UI, CivvisSolo = oldUI, oldSolo
end
rawget(_G, "CivvisClock").now = realNow
openScene = nil
frames.contact = { subject = 4, polls = 0 }
check("a closed scene is not waited for", frames.contactWaits(PID), false)
beginFrame(12)
check("the contact frame opened", frames.current, 3)
check("...as a replan_frame naming it", has(lastEvent("replan_frame"), '"reason":"contact"'), true)
check("...and is spent", frames.contact, nil)
frames.contact = { subject = 5, polls = 0 }
check("a second contact opens no fourth frame", frames.wanted(), false)
check("...and holds nothing", frames.contactWaits(PID), false)
frames.reset()
check("a new turn drops the contact", frames.contact, nil)
frames.contact = { subject = 4, polls = 0 }
CivvisControlConfig.ReplanFrames = nil
check("without replan frames a contact opens nothing", frames.wanted(), false)
frames.reset()

-- 8. A tribal village hands a rival a Governor Title after its last look. Unspent it
-- ends the turn by the switch, so it opens one more frame, past the cap too.
do
	local cfg, points = CivvisControlConfig, 1
	local rival = setmetatable({ GetGovernors = function()
		return { GetGovernorPoints = function() return points end, GetGovernorPointsSpent = function() return 1 end,
			GetGovernorList = function() return false, {} end }
	end }, { __index = player })
	-- The whole board needs a whole host, so take the lines of `exportState` that keep the count.
	local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
	local source = file:read("*a"):gsub("\r", ""); file:close()
	local piece = assert(source:match("(if eventKind == nil and cfg%.SoloSeat == true then\n\t\tCivvisFrames.-\n\tend)\n"))
	local export = assert(loadstring("local cfg, governor_points, CivvisK = ...; local eventKind; " .. piece))
	local function board() export(cfg, points, { surpriseWars = function() end }) end
	local function look(current)
		frames.reset()
		frames.current = current
		frames.observe(rival, PID, 12)
		return frames.why()
	end
	cfg.ReplanFrames, cfg.SoloSeat = 2, true
	frames.titles = nil
	board()
	check("the board keeps its count of titles", frames.titles, 1)
	look(0) -- the plots the earlier cases revealed are news once
	check("no new title: no frame", look(0), nil)
	points = 2
	check("a title after the board opens a frame", look(0), "title")
	check("...one past the cap", look(2), "title")
	check("...and not two", look(3), nil)
	look(2)
	beginFrame(12)
	check("the title frame opened", has(lastEvent("replan_frame"), '"reason":"title"'), true)
	check("...and is spent", frames.titled, nil)
	board()
	check("a title the planner has seen opens nothing", look(1), nil)
	points, cfg.SoloSeat = 3, nil
	check("other modes keep their frames", look(0), nil)
	cfg.ReplanFrames, frames.titles = nil, nil
	frames.reset()
end

-- Production repair uses the same stamped handshake even after combat frames
-- have reached their cap, and never spends unbounded time on an empty queue.
local function upvalue(fn, wanted)
	for i = 1, 100 do
		local name, value = debug.getupvalue(fn, i)
		if name == nil then break end
		if name == wanted then return value end
	end
	error("missing upvalue " .. wanted)
end
local awaiting = upvalue(frames.begin, "awaiting")
local exported
for i = 1, 100 do
	local name = debug.getupvalue(frames.begin, i)
	if name == nil then break end
	if name == "exportState" then
		debug.setupvalue(frames.begin, i, function(p, pid, turn, frame)
			exported = { player = p, pid = pid, turn = turn, frame = frame }
		end)
		break
	end
end
local currentProduction = 123
local city = { GetID = function() return 7 end,
	GetBuildQueue = function() return {
		GetCurrentProductionTypeHash = function() return currentProduction end,
		CanProduce = function(_, hash) return hash == 123 end,
	} end }
player.GetCities = function() return { Members = members({city}) } end
CivvisControlConfig.ExportState = false
CivvisControlConfig.CivvisDecides = true
CivvisControlConfig.ReplanFrames = 2
frames.reset()
frames.current = 2
check("active build needs no repair", frames.repairProduction(player, PID, 12), false)
currentProduction = 0
awaiting.done = true; awaiting.polls = 8; awaiting.ticks = 16
check("empty queue opens repair beyond combat cap", frames.repairProduction(player, PID, 12), true)
check("repair frame is monotonically stamped", frames.current, 3)
check("repair names production", frames.reason, "production")
check("repair exports the current player", exported.player, player)
check("repair exports the current turn", exported.turn, 12)
check("repair exports its own frame", exported.frame, 3)
check("repair awaits its own answer", awaiting.frame, 3)
check("repair does not use completed opening answer", awaiting.done, false)
check("repair resets polls", awaiting.polls, 0)
check("repair resets ticks", awaiting.ticks, 0)
check("persistent empty queue gets one more repair", frames.repairProduction(player, PID, 12), true)
check("persistent refusal cannot open a third repair", frames.repairProduction(player, PID, 12), false)
frames.reset()
check("new turn restores repair budget", frames.repairProduction(player, PID, 13), true)
CivvisControlConfig.CivvisDecides = false
check("standalone harness does not request CivVis", frames.repairProduction(player, PID, 13), false)
-- No answer uses the existing bounded frame timeout, and prevents another
-- production request. Frame IDs must never go backwards into an old answer.
CivvisControlConfig.OrdersPollTicks = 1
CivvisControlConfig.CombatFramePolls = 1
awaiting.turn = 13; awaiting.frame = 4; awaiting.done = false; awaiting.polls = 0
frames.current = 4
check("missing brain answer releases the bounded wait",
	rawget(_G, "CivvisSettleTurn")(player, PID, 13, function() error("heuristic fallback") end), true)
check("timeout preserves monotonic frame IDs", frames.current, 4)
CivvisControlConfig.CivvisDecides = true
check("timeout does not reopen production wait", frames.repairProduction(player, PID, 13), false)
frames.reset()
currentProduction = 123
check("settled build ends production repairs", frames.repairProduction(player, PID, 14), false)
currentProduction = nil
check("unreadable queue does not spend repair budget", frames.repairProduction(player, PID, 14), false)
CivvisControlConfig.CivvisDecides = true

-- Exercise the actual production selector shared by every blocker path.
local drive = upvalue(rawget(_G, "CivvisAnswerBlockerLadder"), "driveProduction")
local choose = upvalue(drive, "chooseProduction")
local builds = upvalue(choose, "civvisBuild")
GameInfo.Types = { UNIT_WARRIOR = { Hash = 123 }, UNIT_SWORDSMAN = { Hash = 456 } }
check("missing CivVis choice cannot invoke the ladder", choose(city, {}, 1, 13, {}), nil)
builds[7] = "UNIT_SWORDSMAN"
check("illegal CivVis choice cannot invoke the ladder", choose(city, {}, 1, 13, {}), nil)
builds[7] = "UNIT_WARRIOR"
check("legal CivVis choice remains playable", choose(city, {}, 1, 13, {}), "UNIT_WARRIOR")
check("refused request cannot invoke the ladder", choose(city, {}, 1, 13, { UNIT_WARRIOR = true }), nil)
builds[7] = nil; builds["7:next"] = "UNIT_WARRIOR"
check("deferred CivVis lease remains playable", choose(city, {}, 1, 13, {}), "UNIT_WARRIOR")

-- A cavalry spot often restores sight of an already explored city. It must
-- open the first observation, and the bomber volley the second, within the
-- exact budget advertised by the real seat survey.
CivvisControlConfig.ExportState = true
CivvisControlConfig.ReplanFrames = 2
host.units = { [7] = { id = 7, x = 0, y = 0, moves = 2, kind = "UNIT_CAVALRY" } }
revealed[key(0, 0)] = true
visible[key(0, 0)] = false
tiles.sweep(player, PID, 12, 0)
frames.reset()
visible[key(0, 0)] = true
frames.observe(player, PID, 12)
check("known city regains sight and opens a frame", frames.why(), "revealed")
beginFrame(12)
frames.noteStrike()
check("the observed volley opens the final frame", frames.why(), "strike")
beginFrame(12)
check("capture/retreat is the last ordinary frame", frames.current, 2)
check("no extra speculative frame remains", frames.wanted(), false)
local survey = rawget(_G, "CivvisSurvey")
pcall(survey)
check("seat advertises the exact two-frame cap", has(lastEvent("seat"), '"replan_frame_limit":2'), true)
CivvisControlConfig.ReplanFrames = nil
pcall(survey)
check("disabled replans advertise zero", has(lastEvent("seat"), '"replan_frame_limit":0'), true)
frames.reset()
CivvisControlConfig.ReplanFrames = 2
local apply = rawget(_G, "CivvisApplyOrders")
apply(player, PID, 12, {{ kind = "observe", verb = "AIR_ASSAULT" }})
check("refused sortie still requests an observation", frames.why(), "air_assault")
beginFrame(12)
check("observation request is consumed once", frames.wanted(), false)
frames.current = 2
apply(player, PID, 12, {{ kind = "observe", verb = "AIR_ASSAULT" }})
check("explicit request cannot exceed the advertised cap", frames.wanted(), false)

-- A final queued coastal raid does not open a frame. When a strike or
-- discovery already requested one, the ship can still show its old moves.
do
	local raider = { id = 23, kind = "UNIT_SUBMARINE", x = 1, y = 1, moves = 3 }
	host.units[23] = raider
	local checks = 0
	UnitManager.CanStartOperation = function(unit, hash, _, params)
		checks = checks + 1
		assert(unit:GetID() == 23 and hash == "UNITOPERATION_COASTAL_RAID")
		assert(params.x == 2 and params.y == 1)
		return true
	end
	local function raid()
		return CivvisWmd.coastalRaid(UnitManager.GetUnit(PID, 23), 23, 2, 1, 12)
	end
	frames.reset()
	check("raid request sent", raid(), true)
	check("one gate on the requested plot", checks, 1)
	check("no frame just for a raid", frames.wanted(), false)
	frames.noteStrike()
	beginFrame(12)
	check("old movement does not reach the planner", frames.current, 0)
	check("waiting preserves the strike", frames.why(), "strike")
	raider.moves = 0
	beginFrame(12)
	check("spent movement releases the next board", frames.current, 1)
	check("no stale watch left over", frames.pendingSpend, nil)

	frames.reset()
	raider.moves = 3
	assert(raid())
	frames.revealed, frames.movers = 2, 1
	beginFrame(12)
	check("first observation remembered", frames.heldFrameReason, "revealed")
	beginFrame(12)
	check("an unresolved ship still has a short bound", frames.current, 0)
	beginFrame(12)
	check("an unconfirmed raid cannot stall the frame", frames.current, 1)
	check("the deferred reveal remains visible", has(lastEvent("replan_frame"), '"revealed":2'), true)
	check("old observation released", frames.heldFrameReason, nil)

	frames.reset()
	assert(raid())
	raider.moves = 1
	frames.noteStrike()
	beginFrame(12)
	check("a synchronous raid incurs no delay", frames.current, 1)
	assert(raid())
	frames.reset()
	check("a new turn forgets any outstanding raids", frames.pendingSpend, nil)
	UnitManager.CanStartOperation = function() return false end
	check("host can refuse the raid", raid(), false)
	check("refusals never hold a board", frames.pendingSpend, nil)
end

-- A religious action can still show the moves it is about to spend.
-- Two spreads in the same callback exposed that stale board on turn 141.
do
	local missionary = { id = 31, kind = "UNIT_MISSIONARY", x = 56, y = 12, moves = 3 }
	local apostle = { id = 32, kind = "UNIT_APOSTLE", x = 55, y = 8, moves = 2 }
	local guru = { id = 33, kind = "UNIT_GURU", x = 71, y = 19, moves = 2 }
	host.units[31], host.units[32], host.units[33] = missionary, apostle, guru
	local previous = UnitManager.CanStartOperation
	local function act(id, verb)
		return CivvisApplyOrder(player, PID, { kind = "unit", subject = id, verb = verb }, 12)
	end
	frames.reset()
	UnitManager.CanStartOperation = function() return false end
	check("refused spread", act(31, "SPREAD_RELIGION"), false)
	check("refused spread never holds the board", frames.pendingSpend, nil)
	UnitManager.CanStartOperation = function() return true end
	assert(act(31, "SPREAD_RELIGION"))
	assert(act(32, "SPREAD_RELIGION"))
	check("spending a charge opens no frame", frames.wanted(), false)
	frames.revealed, frames.movers = 2, 1
	missionary.moves = 0
	beginFrame(12)
	check("only one spread visible so far", frames.current, 0)
	check("the discovery still belongs to this frame", frames.heldFrameReason, "revealed")
	apostle.moves = 0
	beginFrame(12)
	check("both spreads visible", frames.current, 1)
	check("both movement watches cleared", frames.pendingSpend, nil)

	CivvisControlConfig.Hotseat = true
	frames.reset()
	assert(act(33, "RELIGIOUS_HEAL"))
	check("ordinary hot seat keeps its timing", frames.pendingSpend, nil)
	CivvisControlConfig.SoloEmbedded = true
	assert(act(33, "RELIGIOUS_HEAL"))
	frames.noteStrike()
	beginFrame(12)
	check("Single Player waits for the heal", frames.current, 0)
	host.units[33] = nil
	beginFrame(12)
	check("a last charge can consume the Guru", frames.current, 1)

	frames.reset()
	missionary.moves = 3
	assert(act(31, "SPREAD_RELIGION"))
	frames.noteStrike()
	for _ = 1, 2 do beginFrame(12) end
	check("the ordinary movement budget covers a spread", frames.current, 0)
	beginFrame(12)
	check("stuck spread expires on the ordinary budget", frames.current, 1)
	frames.reset()
	assert(act(31, "SPREAD_RELIGION"))
	missionary.moves = 0
	frames.noteStrike()
	beginFrame(12)
	check("an already spent charge costs no poll", frames.current, 1)
	frames.reset()
	apostle.moves = 2
	frames.watchSpend(32, 1, true)
	assert(act(32, "SPREAD_RELIGION"))
	check("a spread cannot shorten an earlier combat watch", frames.pendingSpend[32].shot, true)
	frames.reset()
	local request = UnitManager.RequestOperation
	UnitManager.RequestOperation = function() error("request declined") end
	check("a raised spread request fails", act(32, "SPREAD_RELIGION"), false)
	check("a failed request leaves no wait", frames.pendingSpend, nil)
	UnitManager.RequestOperation = request
	host.units[31], host.units[32] = nil, nil
	CivvisControlConfig.Hotseat, CivvisControlConfig.SoloEmbedded = nil, nil
	UnitManager.CanStartOperation = previous
end

-- The combat callback can precede the UI's attack count. Keep the second
-- shot of a double attack available as soon as the first one is visible.
do
	local sub = { id = 25, kind = "UNIT_SUBMARINE", x = 1, y = 1, moves = 3, attacks = 2 }
	host.units[25] = sub
	local function shoot()
		frames.reset()
		return CivvisApplyOrder(player, PID,
			{ kind = "unit", subject = 25, verb = "RANGE_ATTACK", x = 2, y = 1 }, 12)
	end
	CivvisControlConfig.SoloEmbedded = true
	check("host refuses a shot", shoot(), false)
	check("no wait for a refused shot", frames.pendingSpend, nil)
	UnitManager.CanStartOperation = function(unit, op)
		return op == "UNITOPERATION_RANGE_ATTACK"
	end
	assert(shoot())
	frames.finishAnonymousCombat(PID, 12)
	beginFrame(12)
	check("the old count cannot release the next board", frames.current, 0)
	sub.attacks = 1
	beginFrame(12)
	check("the second attack can still be planned", frames.current, 1)
	check("the poll budget resets", frames.spendPolls, nil)

	local request = UnitManager.RequestOperation
	UnitManager.RequestOperation = function()
		-- CivvisSolo.fought resolves a gameplay receipt by ticket.
		local ticket = next(CivvisFrames.pendingStrikes)
		CivvisFrames.finishStrike(ticket)
	end
	assert(shoot())
	beginFrame(12)
	check("a synchronous gameplay receipt still waits for the UI", frames.current, 0)
	sub.attacks = 0
	beginFrame(12)
	check("the UI caught up to the receipt", frames.current, 1)
	sub.attacks = 1
	UnitManager.RequestOperation = request

	assert(shoot())
	check("a dead target cancels the shot", frames.releaseKilledTarget(12, 2, 1), 1)
	check("cancelled requests need no attack update", frames.pendingSpend, nil)
	assert(shoot())
	CivvisControlConfig.OrderQueueGraceTicks = 1
	beginFrame(12)
	check("an expired combat gets no extra wait", frames.current, 1)
	CivvisControlConfig.OrderQueueGraceTicks = nil

	local now = 100
	CivvisClock.now = function() return now end
	assert(shoot())
	frames.finishStrikeCombat(PID, 25, 12, 2, 1)
	frames.watchSpend(23, 1, false)
	for _ = 1, 16 do beginFrame(12) end
	check("a stalled clock has a finite shared budget", frames.current, 0)
	beginFrame(12)
	check("both waits expire together", frames.current, 1)
	assert(shoot())
	frames.finishAnonymousCombat(PID, 12)
	beginFrame(12)
	now = 100.81
	beginFrame(12)
	check("a slow UI reaches the time limit first", frames.current, 1)
	CivvisClock.now = realNow
	assert(shoot())
	frames.finishAnonymousCombat(PID, 12)
	host.units[25] = nil
	beginFrame(12)
	check("a missing attacker cannot hold a frame", frames.current, 1)
	host.units[25] = sub
	CivvisControlConfig.SoloEmbedded = nil
	assert(shoot())
	frames.finishAnonymousCombat(PID, 12)
	check("ordinary companion combat keeps its timing", frames.pendingSpend, nil)

	-- A current Single Player app has the same delay between combat
	-- and the UI as the embedded planner. Keep other controllers separate.
	local original = ExposedMembers
	ExposedMembers = { CivvisSoloApp = { others = ",", rest = "," } }
	assert(shoot())
	frames.finishAnonymousCombat(PID, 12)
	check("a non-Solo controller ignores app state", frames.pendingSpend, nil)
	CivvisControlConfig.SoloSeat = true
	assert(shoot())
	frames.finishAnonymousCombat(PID, 12)
	check("an unnamed controller ignores app state", frames.pendingSpend, nil)
	CivvisControlConfig.SoloNamed = true
	assert(shoot())
	check("a dead target cancels the app shot", frames.releaseKilledTarget(12, 2, 1), 1)
	check("no wait for a cancelled app shot", frames.pendingSpend, nil)
	assert(shoot())
	frames.finishAnonymousCombat(PID, 12)
	beginFrame(12)
	check("a named app waits for the shot to be spent", frames.current, 0)
	sub.attacks = 0
	beginFrame(12)
	check("the next app board sees the spent shot", frames.current, 1)
	sub.attacks = 1
	assert(shoot())
	frames.finishStrikeCombat(PID, 25, 12, 2, 1)
	for _ = 1, 16 do beginFrame(12) end
	check("app wait shares the same poll bound", frames.current, 0)
	beginFrame(12)
	check("a stalled app count is released", frames.current, 1)
	ExposedMembers.CivvisSoloApp = nil
	assert(shoot())
	frames.finishAnonymousCombat(PID, 12)
	check("a legacy Solo app keeps its timing", frames.pendingSpend, nil)
	CivvisControlConfig.SoloSeat, CivvisControlConfig.SoloNamed = nil, nil
	ExposedMembers = original
end

-- Turn 73. The step and found both went through, but the first replan
-- still saw a Settler with one move and ordered it away from the new city.
do
	local app, cities, clock = ExposedMembers, player.GetCities, 100
	local canStart, permitted = UnitManager.CanStartOperation, true
	UnitManager.CanStartOperation = function(_, op) return permitted and op == "UNITOPERATION_FOUND_CITY" end
	local roster = { city }
	player.GetCities = function() return { Members = members(roster) } end
	CivvisClock.now = function() return clock end
	CivvisControlConfig.Hotseat = true
	host.units[27] = { id = 27, kind = "UNIT_SETTLER", x = 2, y = 1, moves = 1 }
	local function found(turn, x, subject)
		return CivvisApplyOrder(player, PID,
			{ kind = "unit", subject = subject or 27, verb = "FOUND_CITY", x = x or 2, y = 1 }, turn)
	end
	frames.reset()
	assert(found(72))
	beginFrame(72)
	check("ordinary Hot Seat keeps its replan timing", frames.current, 1)
	frames.reset()
	CivvisControlConfig.SoloEmbedded = true
	check("an off-site request is refused", found(73, 1), false)
	permitted = false
	check("a refused request leaves the roster alone", found(73), false)
	permitted = true
	beginFrame(73)
	check("a refused found owes no city", frames.current, 1)
	frames.reset()
	assert(found(73))
	check("founding alone requests no frame", frames.wanted(), false)
	frames.begin(player, PID, 73, "revealed")
	check("a moved Settler waits for its city", frames.current, 0)
	check("the reveal is remembered", frames.heldFrameReason, "revealed")
	roster[2] = { GetID = function() return 8 end }
	frames.begin(player, PID, 73, frames.heldFrameReason)
	check("the city releases the same replan", frames.current, 1)
	check("the replan reason is consumed once", frames.heldFrameReason, nil)
	check("the settled city needs no second handoff wait", frames.awaitFounding(player, 73), false)
	frames.reset()
	assert(found(74))
	frames.noteStrike()
	for _ = 1, 16 do beginFrame(74) end
	check("a clock stalled on the founding tick holds briefly", frames.current, 0)
	beginFrame(74)
	check("a missing city cannot wedge a replan", frames.current, 1)
	check("a replan poll limit preserves the end-of-turn hold", frames.awaitFounding(player, 74), true)
	frames.reset()
	CivvisControlConfig.SoloEmbedded = nil
	CivvisControlConfig.SoloSeat, CivvisControlConfig.SoloNamed = true, true
	ExposedMembers = { CivvisSoloApp = {} }
	assert(found(75))
	beginFrame(75)
	check("the current app waits for the city too", frames.current, 0)
	clock = 102
	beginFrame(75)
	check("the normal founding deadline releases the wait", frames.current, 1)
	check("a timeout is shared with the handoff", frames.awaitFounding(player, 75), false)
	frames.reset()
	ExposedMembers.CivvisSoloApp = nil
	assert(found(76))
	beginFrame(76)
	check("the old app keeps its replan timing", frames.current, 1)
	-- In a live game the replan for the capital still showed the Settler
	-- on its site, with one move left. The city came one frame later.
	local cfg = CivvisControlConfig
	cfg.Hotseat, cfg.SoloSeat, cfg.SoloNamed = nil, nil, nil
	roster = {}
	frames.reset()
	check("an off-site order owes no live city", found(77, 1), false)
	permitted = false
	check("a refused request owes no live city", found(77), false)
	permitted = true
	beginFrame(77)
	check("no live wait after either refusal", frames.current, 1)
	frames.reset()
	assert(found(77))
	check("a live found requests no extra frame", frames.wanted(), false)
	check("a live found never holds the handoff", frames.awaitFounding(player, 77), false)
	frames.begin(player, PID, 77, "revealed")
	check("the live replan waits for the capital", frames.current, 0)
	check("the live reveal survives", frames.heldFrameReason, "revealed")
	roster[1] = plotObject(1, 1)
	beginFrame(77)
	check("a different city cannot satisfy the order", frames.current, 0)
	roster[2] = plotObject(2, 1)
	beginFrame(77)
	check("the exact site releases the live replan", frames.current, 1)
	check("the live reveal is spent once", frames.heldFrameReason, nil)
	frames.reset()
	assert(found(78))
	beginFrame(78)
	check("a synchronous founding costs no poll", frames.current, 1)
	roster = {}
	frames.reset()
	assert(found(79))
	for _ = 1, 16 do beginFrame(79) end
	check("a stalled clock holds the live replan briefly", frames.current, 0)
	beginFrame(79)
	check("a stalled clock releases the live replan", frames.current, 1)
	frames.reset()
	assert(found(80))
	beginFrame(80)
	clock = clock + 1
	beginFrame(80)
	check("an unconfirmed city has a wall time bound", frames.current, 1)
	frames.reset()
	assert(found(81))
	frames.reset()
	beginFrame(82)
	check("an earlier turn cannot hold the opening", frames.current, 1)
	frames.reset()
	cfg.Play = false
	assert(found(83))
	beginFrame(83)
	check("a passive observer keeps its timing", frames.current, 1)
	cfg.Play = nil
	frames.reset()
	host.units[28] = { id = 28, kind = "UNIT_SETTLER", x = 0, y = 1, moves = 1 }
	assert(found(84))
	assert(found(84, 0, 28))
	roster[1] = plotObject(0, 1)
	beginFrame(84)
	check("one of two accepted sites is still missing", frames.current, 0)
	roster[2] = plotObject(2, 1)
	beginFrame(84)
	check("both new cities share one replan", frames.current, 1)
	check("the founder site survives for the unit export", frames.founders.sites[28].x, 0)
	host.units[28] = nil
	frames.reset()
	roster = {}
	assert(found(85))
	beginFrame(86)
	check("a different turn never waits for the old sites", frames.current, 1)
	frames.reset()
	ExposedMembers, player.GetCities = app, cities
	UnitManager.CanStartOperation = canStart
	CivvisControlConfig.SoloSeat, CivvisControlConfig.SoloNamed = nil, nil
	CivvisControlConfig.Hotseat, host.units[27] = nil, nil
	CivvisClock.now = realNow
end

-- On turn 96 the Horseman received the attack and was immediately
-- offered a second look with its old health, movement and attack count.
-- A normal melee move has no ranged or city combat ticket to wait for.
do
	local rider = { id = 26, kind = "UNIT_HORSEMAN", x = 1, y = 1, moves = 1, attacks = 1 }
	host.units[26] = rider
	local preview, canStart, request = ledger.preview, UnitManager.CanStartOperation, UnitManager.RequestOperation
	local app = ExposedMembers
	local accepted, forecast = true, { damage_to_defender = 54 }
	ledger.preview = function() return forecast end
	UnitManager.CanStartOperation = function(unit, op)
		return accepted and op == "UNITOPERATION_MOVE_TO"
	end
	local function attack(x)
		frames.reset()
		return CivvisApplyOrder(player, PID,
			{ kind = "unit", subject = 26, verb = "ATTACK", x = x or 2, y = 1 }, 12)
	end
	CivvisControlConfig.SoloEmbedded = true
	assert(attack())
	beginFrame(12)
	check("a melee replan waits while the old attack count is visible", frames.current, 0)
	rider.attacks = 0
	beginFrame(12)
	check("the spent attack releases the waiting replan", frames.current, 1)
	rider.attacks = 2
	UnitManager.RequestOperation = function(...) rider.attacks = 1; request(...) end
	assert(attack())
	beginFrame(12)
	check("a synchronously spent first attack leaves the second available", frames.current, 1)
	UnitManager.RequestOperation = request
	accepted = false
	check("host refuses the adjacent move", attack(), false)
	check("no wait on a refused melee request", frames.pendingSpend, nil)
	accepted = true
	assert(attack(3))
	check("no wait on a distant approach", frames.pendingSpend, nil)
	forecast = nil
	assert(attack())
	check("no wait without a combat forecast", frames.pendingSpend, nil)
	forecast = { damage_to_defender = 54 }
	-- Turn 97 has a valid melee preview at range one but the route
	-- puts the first step on turn two. Still request the operation.
	local annotate, matches = ledger.annotateMeleePath, true
	ledger.annotateMeleePath = function(unit, x, y, modifiers, payload)
		annotate(unit, x, y, modifiers, payload)
		payload.native_move_path_destination_matches_order = matches
		payload.native_move_path_first_step = { x = x, y = y, turn = 2 }
		payload.native_move_path_this_turn_end = { x = rider.x, y = rider.y, turn = 1 }
	end
	local count = #host.ops
	assert(attack())
	check("still request a legal adjacent blow", #host.ops, count + 1)
	check("no wait for a move quoted next turn", frames.pendingSpend, nil)
	matches = false
	assert(attack())
	beginFrame(12)
	check("a mismatched quote does not skip the wait", frames.current, 0)
	ledger.annotateMeleePath = annotate
	CivvisControlConfig.SoloEmbedded = nil
	assert(attack())
	check("a live melee without a path keeps its timing", frames.pendingSpend, nil)
	-- Moscow, turn 131. The Cuirassier still reported four moves and an
	-- attack on the next board. Its move was refused after the combat.
	local cfg = CivvisControlConfig
	local index, plot, path = Map.GetPlotIndex, Map.GetPlotByIndex, UnitManager.GetMoveToPathEx
	Map.GetPlotIndex = key
	Map.GetPlotByIndex = function(id) return plotObject(id % W, math.floor(id / W)) end
	local from, dest, arrival = key(1, 1), nil, 1
	UnitManager.GetMoveToPathEx = function(_, to)
		return { plots = { from, dest or to }, turns = { 1, arrival } }
	end
	rider.moves = 4
	assert(attack())
	beginFrame(12)
	check("the live replan waits on a direct melee", frames.current, 0)
	rider.moves = 0
	beginFrame(12)
	check("movement alone is not the attack receipt", frames.current, 0)
	rider.attacks = 0
	beginFrame(12)
	check("the resolved melee releases the replan", frames.current, 1)
	rider.attacks, rider.moves = 1, 4
	assert(attack())
	host.units[26] = nil
	beginFrame(12)
	check("a fallen attacker releases the replan", frames.current, 1)
	host.units[26] = rider
	accepted = false
	check("the live host refused the operation", attack(), false)
	check("no live wait on a refused attack", frames.pendingSpend, nil)
	accepted = true
	local function immediate(label, x)
		assert(attack(x))
		check(label, frames.pendingSpend, nil)
	end
	immediate("a longer approach keeps its timing", 3)
	arrival = 2
	immediate("a future live step keeps its timing")
	arrival, from = 1, key(1, 0)
	immediate("a stale starting plot keeps its timing")
	from, dest = key(1, 1), key(2, 0)
	immediate("a different destination keeps its timing")
	dest, forecast = nil, nil
	immediate("a live move without a forecast keeps its timing")
	forecast, rider.attacks = { damage_to_defender = 54 }, 2
	immediate("a live attack with another strike left keeps its timing")
	rider.attacks, cfg.Hotseat = 1, true
	immediate("ordinary Hot Seat keeps its timing")
	cfg.Hotseat, cfg.SoloSeat = nil, true
	immediate("a legacy Solo app keeps its timing")
	cfg.SoloSeat, cfg.CivvisDecides = nil, false
	immediate("an external controller keeps its timing")
	cfg.CivvisDecides, cfg.Play = true, false
	immediate("a passive observer keeps its timing")
	cfg.Play = nil
	Map.GetPlotIndex, Map.GetPlotByIndex, UnitManager.GetMoveToPathEx = index, plot, path
	CivvisControlConfig.SoloSeat, CivvisControlConfig.SoloNamed = true, true
	ExposedMembers = { CivvisSoloApp = { others = ",", rest = "," } }
	assert(attack())
	for _ = 1, 16 do beginFrame(12) end
	check("the named app waits too", frames.current, 0)
	beginFrame(12)
	check("a stale melee counter uses the existing bounded wait", frames.current, 1)
	CivvisControlConfig.SoloSeat, CivvisControlConfig.SoloNamed = nil, nil
	ExposedMembers = app
	ledger.preview, UnitManager.CanStartOperation = preview, canStart
	host.units[26] = nil
end

-- A raze can clear the occupation flag while the old city is still
-- present. Use the roster that feeds the board, even if lookup disagrees.
do
	local other = { GetID = function() return 8 end }
	local roster = { city, other }
	local accepted, throws = true, false
	CityManager = {
		GetCity = function(_, id) return id == 7 and city or other end,
		CanStartCommand = function() return accepted end,
		RequestCommand = function() if throws then error("refused") end end,
	}
	CityDestroyDirectives = { KEEP = 1, RAZE = 2, LIBERATE_FOUNDER = 3, LIBERATE_PREVIOUS_OWNER = 4 }
	CityCommandTypes = { DESTROY = 10 }
	UnitOperationTypes.PARAM_FLAGS = "flags"
	player.GetCities = function() return { Members = members(roster) } end
	local function decide(verb, id)
		return CivvisApplyOrder(player, PID, { kind = "city", subject = id or 7, verb = verb }, 12)
	end
	frames.reset()
	assert(decide("RAZE"))
	check("standard controller keeps its timing", frames.departures, nil)
	CivvisControlConfig.SoloEmbedded = true
	assert(decide("KEEP"))
	check("kept cities can be managed immediately", frames.departures, nil)
	accepted = false
	check("the host vetoes a raze", decide("RAZE"), false)
	check("a veto never delays a board", frames.departures, nil)
	accepted, throws = true, true
	check("a thrown request fails", decide("RAZE"), false)
	check("a thrown request never delays a board", frames.departures, nil)
	throws = false
	assert(decide("RAZE"))
	check("a raze alone requests no frame", frames.wanted(), false)
	frames.noteStrike()
	beginFrame(12)
	check("a departing city holds a strike frame", frames.current, 0)
	check("the strike is retained", frames.why(), "strike")
	roster = { other }
	beginFrame(12)
	check("remaining cities do not hold the frame", frames.current, 1)
	check("settled departures are forgotten", frames.departures, nil)
	frames.reset()
	roster = { city, other }
	assert(decide("LIBERATE"))
	assert(decide("RESTORE", 8))
	roster = { city }
	beginFrame(12)
	check("both transfers have to settle", frames.current, 0)
	roster = {}
	beginFrame(12)
	check("last transfer settled", frames.current, 1)
	frames.reset()
	roster = { city }
	assert(decide("RAZE"))
	clock = 10
	CivvisClock.now = function() return clock end
	frames.requested = true
	beginFrame(12)
	check("an observation keeps its reason", frames.heldFrameReason, "air_assault")
	clock = 10.81
	beginFrame(12)
	check("the wall clock can release a lost request first", frames.current, 1)
	check("a timed-out observation resumes once", frames.heldFrameReason, nil)
	CivvisClock.now = realNow
	frames.reset()
	roster = { city }
	CivvisControlConfig.SoloEmbedded = nil
	CivvisControlConfig.SoloSeat, CivvisControlConfig.SoloNamed = true, true
	ExposedMembers = { CivvisSoloApp = {} }
	assert(decide("RAZE"))
	for _ = 1, 16 do beginFrame(12) end
	check("the named app observes the same wait", frames.current, 0)
	beginFrame(12)
	check("dropped commands cannot block the turn", frames.current, 1)
	assert(decide("RAZE"))
	frames.reset()
	check("a new turn clears a pending departure", frames.departures, nil)
end

-- The engine inside the game looks again for new ground and for something new of
-- our own, as the simulator does, and not for a plot that only came into sight.
do
	frames.reset()
	host.units = { [1] = { id = 1, x = 0, y = 0, moves = 2, attacks = 1, kind = "UNIT_WARRIOR" } }
	CivvisControlConfig.SoloEmbedded, CivvisControlConfig.SoloSeat = true, true
	ExposedMembers = {}
	local told = {}
	CivvisSolo = { channel = { costly = function() return false end, whole = function() return false end,
			emit = function(kind, payload) told[kind] = payload.plots end },
		shipped = { Game = { GetCurrentGameTurn = function() return 12 end } } }
	-- The seat's part of it, as it stands in CivvisSoloSeat.lua.
	local part = assert(io.open(here .. "/CivvisSoloSeat.lua", "r"))
	assert(loadstring(assert(part:read("*a"):match("%-%- BEGIN only for the built%-in engine[^\n]*\n(.-)\n\t%-%- ★ THE FIRST LOOK"))))()
	part:close()
	for k in pairs(revealed) do revealed[k] = nil end
	tiles.known[PID] = nil
	revealed[key(0, 0)], revealed[key(1, 0)] = true, true
	visible[key(1, 0)] = false
	CivvisSolo.newcomers(player, true)
	frames.observe(player, PID, 12)
	check("embedded: new ground counts", frames.revealed, 2)
	check("embedded: new ground opens a look", frames.why(), "revealed")
	visible[key(1, 0)], visible[key(0, 0)] = true, false
	frames.observe(player, PID, 12)
	check("embedded: a change of sight alone does not count", frames.revealed, 0)
	check("embedded: nor does it open a look", frames.why(), nil)
	check("embedded: the board still hears of it", told.tiles_delta, 2)
	revealed[key(2, 0)] = true
	frames.observe(player, PID, 12)
	check("embedded: one new plot opens a look", frames.why(), "revealed")
	host.units[2] = { id = 2, x = 1, y = 0, moves = 2, attacks = 1, kind = "UNIT_WARRIOR" }
	frames.observe(player, PID, 12)
	check("embedded: a unit the last board did not have", frames.revealed, 1)
	CivvisSolo.newcomers(player, true)
	frames.observe(player, PID, 12)
	check("embedded: the next board has it", frames.revealed, 0)
	host.units[1].moves, host.units[2].moves = 0, 0
	revealed[key(3, 0)] = true
	frames.observe(player, PID, 12)
	check("embedded: nobody left to use the ground", frames.why(), nil)
	-- Late in a game new ground alone opens none, and no sweep is made for it.
	local late = frames.GROUND_LOOKS_TO
	CivvisSolo.shipped.Game.GetCurrentGameTurn = function() return late end
	host.units[1].moves = 2
	told.tiles_delta = nil
	revealed[key(0, 1)] = true
	frames.observe(player, PID, late, true)
	check("embedded: late, new ground opens nothing", frames.why(), nil)
	check("embedded: late, nothing is read for it", told.tiles_delta, nil)
	host.units[3] = { id = 3, x = 0, y = 0, moves = 2, attacks = 1, kind = "UNIT_WARRIOR" }
	frames.observe(player, PID, late, true)
	check("embedded: late, nor does a new unit", frames.why(), nil)
	-- A Governor title from a tribal village would end the turn by the switch.
	local governors, points = player.GetGovernors, 1
	player.GetGovernors = function() return { GetGovernorPoints = function() return points end } end
	frames.titles = 1
	frames.observe(player, PID, late, true)
	check("embedded: late, a title that its last board had waits", frames.why(), nil)
	points = 2
	frames.observe(player, PID, late, true)
	check("embedded: late, one more opens a look", frames.why(), "title")
	-- Unless the plan made ahead has spent it (`titlesSpent`, tried in solo_ahead_test.lua).
	frames.news, frames.current = "titles", 0
	CivvisSolo.titlesSpent = function(whose, turn)
		check("embedded: whose titles are asked", whose == player and turn, late)
		frames.news, frames.titled = nil, nil
	end
	frames.observe(player, PID, late, true)
	check("embedded: late, a title that is spent opens nothing", frames.why(), nil)
	CivvisSolo.titlesSpent = nil
	player.GetGovernors, frames.titles, frames.titled = governors, nil, nil
	told.tiles_delta = nil
	frames.revealed, frames.strikes = 0, 1
	revealed[key(1, 1)] = true
	frames.observe(player, PID, late, true)
	check("embedded: late, a strike still opens a look", frames.why(), "strike")
	check("embedded: late, and its board has the ground", told.tiles_delta ~= nil, true)
	-- What the look is for goes to the engine with the number of its board, and with
	-- anything else that waits for that board it is a whole one.
	local only, said = true, nil
	local learned, learns = CivvisSolo.onlyLearned, CivvisSolo.channel.learns
	CivvisSolo.onlyLearned = function(_, turn, reason) said = turn .. " " .. reason; return only end
	local word
	CivvisSolo.channel.learns = function(turn, frame, yes) word = turn .. "." .. frame .. " " .. tostring(yes) end
	local function begins(name, want, set)
		frames.current, frames.revealed, frames.requested, frames.contact, frames.peaceShot = 0, 0, false, nil, nil
		if set then set() end
		word = nil
		check("embedded: it begins, " .. name, frames.begin(player, PID, late, "news"), true)
		check("embedded: " .. name, word, late .. ".1 " .. tostring(want))
	end
	begins("only what was learned", true)
	check("embedded: asked for its reason", said, late .. " news")
	begins("a rival met as well", false, function() frames.contact = { subject = 3, turn = late, polls = 0 } end)
	begins("a peace as well", false, function() frames.peaceShot = true end)
	begins("an air raid as well", false, function() frames.requested = true end)
	begins("ground as well", false, function() frames.revealed = 1 end)
	only = false
	begins("more than that", false)
	CivvisSolo.onlyLearned, CivvisSolo.channel.learns = learned, learns
	frames.current = 0
	frames.strikes = 0
	revealed[key(2, 1)] = true
	frames.observe(player, PID, late - 1, true)
	check("embedded: the turn before, ground opens a look", frames.why(), "revealed")
	CivvisControlConfig.SoloEmbedded, CivvisControlConfig.SoloSeat = nil, nil
end

if failures > 0 then
	print(string.format("\n%d check(s) failed", failures))
	os.exit(1)
end
print("\nall replan-frame checks passed")
