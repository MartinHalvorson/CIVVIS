-- Use the native unit flag only with a cleared authoritative ready queue.
local here = arg[0]:match("(.*)/[^/]*$") or ".";
local file = assert(io.open(here .. "/CivvisControlAgent.lua"));
local source = file:read("*a"); file:close();
local first = assert(source:find("local function parkReadyUnits(player)", 1, true));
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
    return function() return chunk()(player); end, calls, events, reads, env;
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

-- A broken ready query fails open. Unavailable, non-Boolean and erroring
-- unit flags likewise preserve the old roster pass.
local unknown = {id = 7, ready = nil, parkable = true};
local odd = {id = 8, ready = 0, parkable = true};
local broken = {id = 9, ready = "error", parkable = true};
park, calls, events = fixture({off, unknown, odd, broken}, {[2] = "error"});
unknown.IsReadyToMove = nil;
assert(park() == 4 and calls[4] == 1 and calls[7] == 1 and calls[8] == 1 and calls[9] == 1);
assert(#events == 1 and events[1].row.fallback);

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
print("native parking skips settled units only after the ready queue drains");
