-- A just-submitted parking request is not a failed readiness check.
local here = arg[0]:match("(.*)/[^/]*$") or ".";
local file = assert(io.open(here .. "/CivvisControlAgent.lua"));
local source = file:read("*a"); file:close();
local first = assert(source:find("local function parkReadyUnits(player,", 1, true));
local last = assert(source:find("-- --------------------------------------------------------- city production", first, true));

local function fixture(roster, queue)
    local reads, calls, events, attempts = {}, {}, {}, 0;
    local player = {};
    local units = {GetFirstReadyUnit = function()
        attempts = attempts + 1;
        local head = queue[attempts];
        if head == "error" then error("ready selection unavailable"); end
        return head;
    end};
    player.GetUnits = function() return units; end;
    local env = {
        cfg = {CivvisDecides = true}, GameInfo = {Units = {}},
        CivvisQueue = {}, active = true,
        Game = {GetCurrentGameTurn = function() return 153; end},
        try = function(fn, fallback)
            local ok, v = pcall(fn);
            if ok and v ~= nil then return v; end
            return fallback;
        end,
        eachUnit = function(p, fn)
            assert(p == player);
            for _, u in ipairs(roster) do fn(u); end
        end,
        eachCity = function() error("no native Trader in this fixture"); end,
        orderIdle = function(u)
            calls[u.id] = (calls[u.id] or 0) + 1;
            if u.parkable then return "UNITOPERATION_SKIP_TURN"; end
        end,
        emit = function(k, v) events[#events + 1] = {kind = k, row = v}; end,
        ipairs = ipairs, type = type, pcall = pcall,
    };
    player.IsTurnActive = function() return env.active; end;
    for _, u in ipairs(roster) do
        u.GetID = function() return u.id; end;
        u.IsReadyToMove = function()
            reads[u.id] = (reads[u.id] or 0) + 1;
            if u.ready == "error" then error("read unavailable"); end
            return u.ready;
        end;
    end
    local chunk = assert(loadstring(source:sub(first, last-1) .. "\nreturn parkReadyUnits"));
    setfenv(chunk, env);
    return function(mayDefer) return chunk()(player, mayDefer); end, calls, events, reads, env;
end

-- Match a busy live late-game roster. A real ready unit can be parked while
-- 48 already-settled units avoid the four impossible idle checks each.
local hot = {id = 90, ready = true, parkable = true};
local roster = {hot};
for i = 1, 48 do roster[#roster + 1] = {id = i, ready = false}; end
local park, calls, events, reads = fixture(roster, {hot});
assert(park() == 2, "the host-ready unit still goes through both old passes");
assert(calls[90] == 2 and reads[90] == nil);
for i = 1, 48 do assert(calls[i] == nil and reads[i] == 1); end
assert(#events == 1 and events[1].kind == "parking_readiness");
local row = events[1].row;
assert(row.turn == 153 and row.deferred == 48 and row.skipped == 48 and not row.fallback);

-- A false-looking unit detected by the ready queue is never muted. If the
-- ask after the roster still has a head, even the deferred units are tried.
local off = {id = 4, ready = false, parkable = true};
local stuck = {id = 5, ready = false};
park, calls, events, reads = fixture({off, stuck}, {stuck, stuck, stuck, stuck});
assert(park() == 1 and calls[4] == 1 and calls[5] == 3);
assert(reads[5] == nil, "the official ready head wins over the unit flag");
assert(#events == 1 and events[1].row.skipped == 0 and events[1].row.fallback);

-- A submitted host head need not clear synchronously. Keep the first
-- forced request, but don't make the 48 already-settled units pay for it.
local pending = {hot, hot, hot, hot};
local parked, pendingHead;
park, calls, events = fixture(roster, pending);
parked, pendingHead = park(true);
assert(parked == 3 and pendingHead and calls[90] == 3);
for i = 1, 48 do assert(calls[i] == nil); end
row = events[1].row;
assert(row.head == 90 and row.head_state == "submitted" and row.skipped == 48 and not row.fallback);

-- If it still blocks the same turn, old recovery is available immediately.
-- The caller no longer permits the one deferral. Identical native replies
-- must then send each deferred unit through the existing fallback.
park, calls, events = fixture(roster, pending);
parked, pendingHead = park(false);
assert(parked == 3 and not pendingHead and calls[90] == 3);
for i = 1, 48 do assert(calls[i] == 1); end
assert(events[1].row.head_state == "fallback_pending" and events[1].row.fallback);

-- A stalled head whose own parking was refused cannot use the fast path.
park, calls, events = fixture({off, stuck}, {stuck, stuck, stuck, stuck});
parked, pendingHead = park(true);
assert(parked == 1 and not pendingHead and calls[4] == 1 and calls[5] == 3);
assert(events[1].row.head == 5 and events[1].row.fallback);

-- A new native head that wasn't on the original ready pass also gets full
-- recovery, even when a different unit did report a submitted park request.
park, calls, events = fixture({off, hot}, {hot, [3] = off});
parked, pendingHead = park(true);
assert(parked == 3 and not pendingHead and calls[4] == 1 and calls[90] == 2);
assert(events[1].row.head == 4 and events[1].row.fallback);

-- A broken ready query fails open. Unavailable, non-Boolean and erroring
-- unit flags likewise preserve the old roster pass.
local unknown = {id = 7, ready = nil, parkable = true};
local odd = {id = 8, ready = 0, parkable = true};
local broken = {id = 9, ready = "error", parkable = true};
park, calls, events = fixture({off, unknown, odd, broken}, {[2] = "error"});
unknown.IsReadyToMove = nil;
assert(park() == 4 and calls[4] == 1 and calls[7] == 1 and calls[8] == 1 and calls[9] == 1);
assert(#events == 1 and events[1].row.fallback and events[1].row.head_state == "unavailable");

-- A unit missed by GetFirstReadyUnit can still be positively ready and get
-- the second pass; this is the reason the code never drops the roster scan.
park, calls, events = fixture({off, hot}, {});
assert(park() == 1 and calls[90] == 1 and calls[4] == nil);
assert(events[1].row.skipped == 1);

local env;
park, calls, events, reads, env = fixture({off, hot}, {});
env.cfg.CivvisDecides = false;
assert(park() == 2 and calls[4] == 1 and calls[90] == 1);
assert(next(reads) == nil and #events == 0, "legacy parking is unchanged");

-- The host says our turn ended, even if the current game turn number
-- and the supposedly ready head are still the pre-end values.
park, calls, events, reads, env = fixture({off, hot}, {hot});
env.CivvisQueue.parkingClosedTurn = 153;
assert(park(true) == 0 and next(calls) == nil and #events == 0);

-- A rival's turn is handed over: the game core ends the moves that are left. The
-- turn before it does not count.
park, calls, events, reads, env = fixture({off, hot}, {hot});
env.CivvisQueue.handedOverTurn = 153;
assert(park(true) == 0 and next(calls) == nil and #events == 0, "parked after the handover");
env.CivvisQueue.handedOverTurn = 152;
assert(park(true) > 0 and calls[90] > 0, "last turn's handover stopped this turn's parking");

-- Exercise the actual begin/end event methods. End must close parking
-- even with no request-timing record. Begin can release the same turn.
local endFirst = assert(source:find("CivvisQueue.onLocalTurnEnd = function()", 1, true));
local endLast = assert(source:find("-- ★★ THE APP CAN STOP", endFirst, true));
local closed = assert(loadstring(source:sub(endFirst, endLast-1)));
setfenv(closed, env); closed();
env.CivvisQueue.parkingClosedTurn = nil;
env.CivvisQueue.onLocalTurnEnd();
assert(env.CivvisQueue.parkingClosedTurn == 153);
env.ensureStarted, env.tick = function() end, function() end;
env.CivvisQueue.startPendingTimescale, env.CivvisQueue.timescaleBlock = function() end, function() end;
env.CivvisTrade = {pollPeace = function() end};
local beginFirst = assert(source:find("local function onLocalPlayerTurnBegin()", 1, true));
local beginLast = assert(source:find("-- A blocker-state change", beginFirst, true));
local reopened = assert(loadstring(source:sub(beginFirst, beginLast-1) .. "\nreturn onLocalPlayerTurnBegin"));
setfenv(reopened, env); reopened()();
assert(env.CivvisQueue.parkingClosedTurn == nil and park(true) > 0);

-- A known inactive player also fails closed before any end notification.
-- If the capability is absent, the old fallback remains available.
park, calls, events, reads, env = fixture({off, hot}, {hot});
env.active = false;
assert(park(true) == 0 and next(calls) == nil);
env.active = nil;
assert(park(true) > 0);

-- In the observed race, a parking operation itself ends the player turn.
-- Keep the first operation, but neither the next ready-head read nor the
-- fallback walk may try to act on any other unit.
park, calls, events, reads, env = fixture({off, hot}, {hot, off});
local idle = env.orderIdle;
env.orderIdle = function(u)
    local result = idle(u);
    env.CivvisQueue.parkingClosedTurn = 153;
    return result;
end;
assert(park(true) == 1 and calls[90] == 1 and calls[4] == nil and #events == 0);
print("native parking distinguishes drained, submitted, unhandled and unavailable ready heads");
