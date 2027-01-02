-- Hotseat: a talk opens only once the core has done what we last asked
-- (`CivvisTrade.request`, `CivvisTrade.openOwed`).
--
-- Series 6 lost Civ VI on 2026-12-31 about 0.1 s after a talk was opened in the
-- same tick as a frame's orders. Pinned here: beside a frame's orders, or while the
-- core is at work, the talk is owed and the turn held for it; a later tick that
-- finds the core idle opens it, one a tick, and its session's clock starts there;
-- the wait ends on the clock, and by count when the clock stands still; a talk
-- nobody owns any more is dropped; one that throws leaves no session behind; and
-- the ladder and a Single Player rival open theirs at once, as before.
--
-- Run: lua5.1 tools/civ6_control/mod/hotseat_talk_at_rest_test.lua

local here = arg[0]:match("(.*)/[^/]*$") or "."

local function stub()
	return setmetatable({}, {
		__index = function() return stub() end,
		__call = function() return stub() end,
		__newindex = function() end,
	})
end
local OWN = { CivvisTrade = true, CivvisQueue = true }
setmetatable(_G, { __index = function(_, key)
	if OWN[key] then return rawget(_G, key) end
	return stub()
end })

CivvisControlConfig = { Hotseat = true, HotseatSeat = 3, HotseatSeats = { 2, 3, 5 }, CivvisDecides = true }

local events = {}
local realPrint = print
print = function(line)
	if type(line) == "string" and line:find('"kind":"talk_', 1, true) then events[#events + 1] = line end
end

local turn, busy, processing, opened, throws = 70, false, false, {}, false
Game = { GetLocalPlayer = function() return 3 end, GetCurrentGameTurn = function() return turn end }
UI = setmetatable({ IsGameCoreBusy = function() return busy end,
	IsProcessingMessages = function() return processing end }, { __index = function() return stub() end })
DiplomacyManager = setmetatable({ RequestSession = function(pid, other, statement)
	if throws then error("no session") end
	opened[#opened + 1] = pid .. ">" .. other .. " " .. statement
end }, { __index = function() return function() return nil end end })

local chunk, err = loadfile(here .. "/CivvisControlAgent.lua")
assert(chunk, "could not load agent: " .. tostring(err))
local ran, runtimeErr = pcall(chunk)
assert(ran, "CivvisControlAgent.lua raised at chunk load: " .. tostring(runtimeErr))
local trade, queue, cfg = rawget(_G, "CivvisTrade"), rawget(_G, "CivvisQueue"), CivvisControlConfig
local clock = 100
CivvisClock.now = function() return clock end

local failures = 0
local function check(name, got, want)
	if got ~= want then
		failures = failures + 1
		realPrint(string.format("FAIL %s: got %s want %s", name, tostring(got), tostring(want)))
	else
		realPrint(string.format("ok   %s = %s", name, tostring(got)))
	end
end
local function fresh()
	turn, clock = turn + 1, clock + 100
	busy, processing, throws, opened, events = false, false, false, {}, {}
	trade.sessions, trade.unopened, trade.frameAsked, queue.unitOrderAt = {}, {}, nil, nil
end
local function ask(other)
	local session = { kind = "hotseat", turn = turn, opened_at = clock }
	trade.sessions[other] = session
	trade.request(3, other, "MAKE_DEAL", session, turn)
	return session
end
local function tick(seconds) clock = clock + (seconds or 0.1); trade.openOwed(true) end

-- Nothing under way: at once.
fresh(); ask(2)
check("an idle core: opened at once", opened[1], "3>2 MAKE_DEAL")
check("and nothing is owed", #trade.unopened, 0)

-- The core at work, as either question of the shipped End Turn button says it.
for _, why in ipairs({ "busy", "processing" }) do
	fresh()
	if why == "busy" then busy = true else processing = true end
	local session = ask(2)
	check(why .. ": not opened", #opened, 0)
	check(why .. ": the turn is held for it", trade.holdsEndTurn(turn), true)
	tick(1)
	check(why .. ": still not", #opened, 0)
	busy, processing = false, false
	tick()
	check(why .. ": opened once the core rests", opened[1], "3>2 MAKE_DEAL")
	check(why .. ": its clock starts there", session.opened_at, clock)
	check(why .. ": said", (events[1] or ""):find('"kind":"talk_opened"', 1, true) ~= nil, true)
	check(why .. ": in time", (events[1] or ""):find('"late"', 1, true), nil)
end

-- Series 6 Game 2: beside a frame's orders an idle core says nothing yet.
fresh(); trade.frameAsked = true; ask(2); ask(5)
check("beside a frame's orders: not in that tick", #opened, 0)
trade.openOwed()
check("nor in the same draw", #opened, 0)
tick()
check("the next tick opens the first", table.concat(opened, ","), "3>2 MAKE_DEAL")
trade.openOwed()
check("and only the first", #opened, 1)
tick()
check("the one after it the second", opened[2], "3>5 MAKE_DEAL")
check("then none is owed", #trade.unopened, 0)
check("and the mark of the frame is gone", trade.frameAsked, nil)

-- Two asked in one tick with no frame: the second waits for the first.
fresh(); ask(2); ask(5)
check("two in one tick: one opens", #opened, 1)
tick()
check("the other a tick later", opened[2], "3>5 MAKE_DEAL")

-- A walk just sent: the core has not taken it up yet.
fresh(); queue.unitOrderAt = clock; ask(2)
check("behind a walk: not opened", #opened, 0)
tick(0.1); check("0.1 s behind it: not yet", #opened, 0)
tick(0.1); check("0.2 s behind it: opened", #opened, 1)

-- The wait ends.
fresh(); busy = true; ask(2)
tick(trade.OPEN_WAIT_SECONDS + 0.01)
check("a core that never rests: opened all the same", #opened, 1)
check("and said so", (events[1] or ""):find('"late":true', 1, true) ~= nil, true)
fresh(); busy = true; ask(2)
for _ = 1, trade.OPEN_ASKS do trade.openOwed() end
check("a clock that stands still: not yet", #opened, 0)
trade.openOwed()
check("a clock that stands still: opened by count", #opened, 1)
check("the wait is shorter than an opening's hold", trade.OPEN_WAIT_SECONDS < trade.OPENING_HOLD_SECONDS, true)

-- Nobody's any more.
fresh(); busy = true; ask(2); trade.sessions[2] = nil; busy = false; tick()
check("its session was closed: dropped", #opened, 0)
fresh(); busy = true; ask(2); turn = turn + 1; busy = false; tick()
check("its turn is over: dropped", #opened, 0)
check("and the next turn is not held", #trade.unopened, 0)

-- It throws.
fresh(); busy = true; ask(2); busy, throws = false, true; tick()
check("a talk that throws leaves no session", trade.sessions[2], nil)

-- A visit (friendship, a delegation of ours) goes the same way.
fresh(); busy = true
check("a visit asked for is owed", trade.visit(3, 2, "DECLARE_FRIEND", turn), true)
check("not opened", #opened, 0)
busy = false; tick()
check("then opened", opened[1], "3>2 DECLARE_FRIEND")

-- The ladder and a Single Player rival.
for _, who in ipairs({ "ladder", "solo" }) do
	fresh(); busy = true
	if who == "ladder" then cfg.Hotseat = false else cfg.SoloSeat = true end
	ask(2)
	check(who .. ": at once, as before", #opened, 1)
	cfg.Hotseat, cfg.SoloSeat = true, nil
end

if failures > 0 then realPrint(failures .. " check(s) failed"); os.exit(1) end
realPrint("all talk checks passed")
