-- Native turn 238 opened another production frame as its forced end settled.
-- The late decision caused 124 wakes after LocalPlayerTurnEnd, but no ACK.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(arg[1] or here .. "/CivvisControlAgent.lua"));
local source = file:read("*a"); file:close();
local function extract(pattern)
    return assert(source:match(pattern), pattern)
end

local turn, now, sent, scanned, opened, reads, started, ticks
local segment, active, handbacks
local STAGE_1, STAGE_2 = -1255512453, 882149180
local player = {IsTurnActive = function() return active; end};
local closed, reports = {}, {}
local queue = {startPendingTimescale = function() end, timescaleBlock = function() end,
               checkTimescaleClock = function() end};
local frame = {productionRepairs = 0, PRODUCTION_HOLD_SECONDS = 1,
               begin = function(_, _, _, why)
                   assert(why == "production"); opened = opened + 1; return true;
               end};
local waiting = {turn = 238, frame = 3, done = false};
local env = setmetatable({
    cfg = {Play = true, CivvisDecides = true}, CivvisQueue = queue, CivvisFrames = frame, awaiting = waiting,
    UI = {HasSentTurnComplete = function()
        if sent == "unreadable" then error("missing native flag"); end
        return sent;
    end},
    try = function(fn, fallback) local ok, v = pcall(fn); if ok then return v; end return fallback; end,
    Game = {GetCurrentGameTurn = function() return turn; end,
            GetCurrentTurnSegment = function() return segment; end},
    DB = {MakeHash = function(name)
        if name == "TURNSEG_WORLDCONGRESS_1" then return STAGE_1; end
        if name == "TURNSEG_WORLDCONGRESS_2" then return STAGE_2; end
        error("unknown segment " .. name);
    end},
    UserConfiguration = {IsQuickMovement = function() return true; end, IsQuickCombat = function() return true; end},
    CivvisClock = {now = function() return now; end, raw = function() return now; end, scale = 3},
    ordersReady = function(t, f) assert(t == waiting.turn and f == waiting.frame); reads = reads + 1; return 8; end,
    eachCity = function(_, fn)
        scanned = scanned + 1;
        fn({GetBuildQueue = function() return {GetCurrentProductionTypeHash = function() return 0; end}; end});
    end,
    emit = function(kind, row)
        if kind == "orders_queue" then reports[#reports + 1] = row; end
        if kind == "end_turn_wait" then closed[#closed + 1] = row; end
        if kind == "congress_turn_handback" then handbacks = handbacks + 1; end
    end,
    ensureStarted = function() started = started + 1; end,
    tick = function() ticks = ticks + 1; end,
    CivvisTrade = {pollPeace = function() end},
}, {__index = _G});
local code = table.concat({
    extract("(CivvisQueue%.reset = function%(.-\nend;)"),
    extract("(CivvisQueue%.dropWatch = function%(.-\nend;)"),
    extract("(CivvisQueue%.refuseRest = function%(.-\nend;)"),
    extract("(CivvisQueue%.report = function%(.-\nend;)"),
    extract("(CivvisQueue%.retire = function%(.-\nend;)"),
    extract("(CivvisQueue%.giveUp = function%(.-\nend;)"),
    extract("(CivvisQueue%.pendingCount = function%(.-end;)"),
    extract("(CivvisFrames%.repairProduction = function%(.-\nend;)"),
    extract("(CivvisQueue%.onLocalTurnEnd = function%(.-\nend;)"),
    source:match("(CivvisQueue%.observeCongressHandback = function%(.-\nend;)")
        or "CivvisQueue.observeCongressHandback = function() end;",
    extract("(CivvisQueue%.peekSeconds = function%(.-\nend;)"),
    extract("(CivvisQueue%.ordersLanded = function%(.-\nend;)"),
    extract("(local function onLocalPlayerTurnBegin%(.-\nend)\n"),
    "return onLocalPlayerTurnBegin",
}, "\n");
local chunk = assert(loadstring(code, "closed native production and peeks"));
setfenv(chunk, env);
local onBegin = chunk();

local function reset()
    turn, now, sent = 238, 20, false;
    segment, active, handbacks = 13, true, 0;
    reads, scanned, opened, started, ticks = 0, 0, 0, 0, 0;
    queue.parkingClosedTurn, queue.ordersPeekAt = nil, nil;
    queue.closedNativeSegment, queue.congressHandoffTurn = nil, nil;
    queue.endTurnWait, queue.endTurnSubmittedTurn, queue.endTurnSubmittedAt = nil, nil, nil;
    frame.productionRepairs = 0;
end

reset();
assert(queue.ordersLanded() and reads == 1, "an active frame should still use its SQLite ready wake");
queue.endTurnWait = {turn = turn, first = 20, last = 20, requests = 1, forced = 1};
now = 20.622;
queue.onLocalTurnEnd();
assert(#closed == 1 and closed[1].turn == turn and closed[1].after_last == 0.622, "preserve the native turn-end receipt");
for _ = 1, 124 do
    now = now + 0.055;
    assert(not queue.ordersLanded(), "do not query a late ready row for a closed local turn");
end
assert(reads == 1, "all 124 would-be stale wakes skip the ready read");
assert(not frame.repairProduction({}, 0, turn) and scanned == 0 and opened == 0, "closed turns do not open production frames");
onBegin();
assert(started == 1 and ticks == 1 and queue.parkingClosedTurn == nil);
assert(queue.ordersLanded() and reads == 2, "a same-numbered hand-back is not still closed");
assert(frame.repairProduction({}, 0, turn) and opened == 1, "production can then be repaired");

reset();
queue.onLocalTurnEnd();
now = 23;
queue.observeCongressHandback(turn, player);
assert(not queue.ordersLanded(), "a still-active flag in the same segment is not a hand-back");
segment = STAGE_1; active = false;
queue.observeCongressHandback(turn, player);
assert(not queue.ordersLanded() and handbacks == 0, "our rival's Congress does not wake our queue");
active = true;
queue.observeCongressHandback(turn, player);
assert(queue.ordersLanded() and handbacks == 1, "a new active native Congress phase can wake a same-number queue");
assert(frame.repairProduction(player, 0, turn) and opened == 1, "Congress can accept a new production frame");
assert(queue.parkingClosedTurn == turn, "Congress does not re-enable generic unit parking");
queue.onLocalTurnEnd();
now = 24;
queue.observeCongressHandback(turn, player);
assert(not queue.ordersLanded() and handbacks == 1, "each native close revokes the hand-back");
segment = STAGE_2;
queue.observeCongressHandback(turn, player);
assert(queue.ordersLanded() and handbacks == 2, "an independently read stage two can reopen again");

reset();
segment = nil;
queue.onLocalTurnEnd();
segment = STAGE_1;
queue.observeCongressHandback(turn, player);
assert(not queue.ordersLanded() and handbacks == 0, "an unreadable previous segment is not a proved change");

reset();
queue.endTurnSubmittedTurn, queue.endTurnSubmittedAt = turn, now;
sent, now = true, 20.594;
assert(not frame.repairProduction({}, 0, turn) and scanned == 0 and opened == 0,
       "don't export a repair while the host reports a recent completion in flight");
sent = false;
assert(frame.repairProduction({}, 0, turn) and opened == 1, "a refused end-turn request cannot suppress a live repair");

reset();
queue.endTurnSubmittedTurn, queue.endTurnSubmittedAt = turn, now;
sent, now = true, 21.2;
assert(frame.repairProduction({}, 0, turn) and opened == 1, "a stuck sent flag is bounded, not a new stall");

reset();
sent = true; queue.endTurnSubmittedTurn, queue.endTurnSubmittedAt = turn - 1, now;
assert(frame.repairProduction({}, 0, turn) and opened == 1, "an earlier turn's request is irrelevant");

reset();
sent = "unreadable"; queue.endTurnSubmittedTurn, queue.endTurnSubmittedAt = turn, now;
assert(frame.repairProduction({}, 0, turn) and opened == 1, "unknown native evidence must not suppress production");

-- Series 5 Game 9, seat 3, turns 114 and 134. The host closed the
-- movement segment mid-queue. Congress opened again on the same turn.
-- A spent strike then asked for another combat frame on the ballot.
local function interrupted()
    reset()
    frame.settled, frame.strikes = false, 1
    queue.turn, queue.ticks, queue.count, queue.watching = turn, 45, 3, 1
    queue.stats = {applied = 8, refused = 1, refusals = {MOVE_TO = 1}, queued = 12}
    queue.pending = {
        [4] = {rows = {{}, {}, {}}, next = 2},
        [5] = {rows = {{}}, next = 1},
        [6] = {rows = {}, next = 1},
    }
    queue.order, queue.reciprocal = {4, 5, 6}, {}
    queue.onLocalTurnEnd()
end

env.cfg.Hotseat, env.cfg.HotseatFreeForAll = true, true
interrupted()
queue.observeCongressHandback(turn, player)
segment = 33
queue.observeCongressHandback(turn, player)
segment, active = STAGE_1, false
queue.observeCongressHandback(turn, player)
assert(#reports == 0 and queue.pendingCount() == 4 and not frame.settled)
active = true
queue.observeCongressHandback(turn, player)
assert(handbacks == 1 and #reports == 1 and reports[1].why == "turn_over",
       "Congress closes the interrupted queue once")
assert(reports[1].applied == 8 and reports[1].refused == 4 and reports[1].queued == 12
       and reports[1].refusals.queue_turn_over == 3 and reports[1].refusals.MOVE_TO == 1,
       "only unsent rows count, excluding the walk under observation")
assert(queue.pendingCount() == 0 and next(queue.pending) == nil and #queue.order == 0
       and queue.reciprocal == nil and frame.settled, "no old orders or strike frame at the ballot")
assert(queue.congressHandoffTurn == turn and frame.repairProduction(player, 0, turn) and opened == 1,
       "the ballot and fresh production are still available")
queue.observeCongressHandback(turn, player)
queue.reset(turn + 1)
assert(#reports == 1 and queue.stats.refused == 0 and queue.turn == turn + 1,
       "the next turn starts clean without double counting")

interrupted()
env.cfg.HotseatFreeForAll = false
segment = STAGE_2
queue.observeCongressHandback(turn, player)
assert(#reports == 1 and queue.pendingCount() == 4 and not frame.settled,
       "other seat modes are unchanged")
queue.reset(turn + 1)
assert(#reports == 2 and reports[2].turn == turn and reports[2].why == "turn_over"
       and reports[2].refusals.queue_turn_over == 3 and reports[2].refused == 4,
       "normal rollover still accounts for each unsent order once")

interrupted()
env.cfg.HotseatFreeForAll = true
queue.giveUp(turn)
assert(#reports == 3 and reports[3].why == "stalled" and reports[3].refusals.queue_stalled == 3)
segment = STAGE_2
queue.observeCongressHandback(turn, player)
assert(#reports == 3 and not frame.settled and handbacks == 1,
       "an empty queue needs no intervention")

-- Exercise the dispatch boundary, before a unit can be put on camera,
-- have an old path cancelled or receive an order from the new frame.
local batch = extract("(local function applyOrders%(player, pid, turn, rows%).-CivvisPace%.batch%(pid, turn, \"before\", rows%);)")
local dispatch = assert(loadstring(batch .. "\nreturn rows; end\nreturn applyOrders", "Congress dispatch"))
local pictures, held
queue.noteOrder = function() end
env.CivvisPace = {batch = function(_, _, _, rows) pictures = rows end}
env.CivvisVerify = {}
env.liveCity = function(_, id)
    if id == 999 then return nil end
    return {GetBuildQueue = function()
        return {GetCurrentProductionTypeHash = function()
            if id == 7 then error("unreadable queue") end
            if id == 8 then return 0 end
            return 123
        end}
    end}
end
env.emit = function(kind, data)
    if kind == "congress_orders_held" then held = data end
end
setfenv(dispatch, env)
local send = dispatch()
local verdict = assert(loadstring(extract("(CivvisVerify%.isVerdict = function%(.-\nend;)")))
setfenv(verdict, env)
verdict()
local policy = {kind = "combat_policy", verb = "CONGRESS_GUARDS_THE_LEADER"}
local check = {kind = "order_verified"}
local repair = {kind = "produce", subject = 8}
local rows = {
    {kind = "unit", verb = "RANGE_ATTACK"}, {kind = "city_strike"}, policy,
    {kind = "governor_assign", subject = 393221}, {kind = "city_focus"},
    {kind = "produce", subject = 393221}, {kind = "produce_next", subject = 8},
    {kind = "produce", subject = 999}, {kind = "produce", subject = 7},
    check, repair, {kind = "produce", subject = 8}, {kind = "unit", verb = "MOVE_TO"},
}
assert(queue.congressHandoffTurn == turn)
local kept = send(player, 0, turn, rows)
assert(kept == pictures and #kept == 3 and kept[1] == policy and kept[2] == check and kept[3] == repair,
       "the Congress production frame can fill an empty queue once, without another normal turn")
assert(held.turn == turn and held.count == 10 and held.by.unit == 2 and held.by.produce == 4)
assert(#rows == 13 and send(player, 0, turn + 1, rows) == rows, "a new turn is unaffected")
env.cfg.HotseatFreeForAll = false
assert(send(player, 0, turn, rows) == rows, "ordinary Hot Seat is unaffected")
env.cfg.Hotseat, env.cfg.HotseatFreeForAll = false, true
assert(send(player, 0, turn, rows) == rows, "other game modes are unaffected")

print("closed native production and ready peeks: all checks passed");
