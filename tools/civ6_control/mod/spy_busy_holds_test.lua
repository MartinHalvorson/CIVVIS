-- A native Spy on an active mission keeps it through both holding passes.
local here = arg[0]:match("(.*)/[^/]*$") or ".";
local file = assert(io.open(here .. "/CivvisControlAgent.lua"));
local source = file:read("*a"); file:close();

local function excerpt(open, close, tail, env)
    local first = assert(source:find(open, 1, true));
    local last = assert(source:find(close, first, true));
    local chunk = assert(loadstring(source:sub(first, last - 1) .. tail));
    setfenv(chunk, env);
    return chunk();
end

local function fixture(roster, queue, turn)
    local calls, pop = {}, 0;
    local function idle(unit)
        calls[unit.id] = (calls[unit.id] or 0) + 1;
        return "UNITOPERATION_SKIP_TURN";
    end
    local player = {GetUnits = function()
        return {GetFirstReadyUnit = function()
            pop = pop + 1;
            return queue[pop];
        end};
    end};
    local env = setmetatable({
        cfg = {CivvisDecides = true}, CivvisQueue = {}, player = player, turn = turn,
        awaiting = {frame = 0}, gpHandled = {}, CivvisBoard = {escortHolds = {}}, rows = {},
        Game = {GetCurrentGameTurn = function() return turn; end},
        GameInfo = {Units = {UNIT_SPY = {Index = 10}}}, OP = {},
        CivvisK = {turnHere = function(named) return named; end},
        UnitManager = {GetActivityType = function(unit) return unit.activity; end},
        ActivityTypes = {ACTIVITY_OPERATION = 5},
        try = function(fn, fallback)
            local ok, value = pcall(fn);
            if ok and value ~= nil then return value; end
            return fallback;
        end,
        eachUnit = function(assertPlayer, fn)
            assert(assertPlayer == player);
            for _, unit in ipairs(roster) do fn(unit); end
        end,
        eachCity = function() error("this fixture has no Trader"); end,
        orderIdle = idle, firstOperation = idle,
        unitTypeName = function(unit) return unit.kind; end,
        emit = function() end,
    }, {__index = _G});
    for _, unit in ipairs(roster) do
        unit.GetID = function() return unit.id; end;
        unit.GetUnitType = function() return unit.kind == "UNIT_SPY" and 10 or 11; end;
        unit.GetGreatPerson = function() return nil; end;
        unit.IsReadyToMove = function() return unit.ready; end;
        unit.GetSpyOperation = function()
            if unit.operation == "error" then error("no operation read"); end
            return unit.operation;
        end;
        unit.GetSpyOperationEndTurn = function() return unit.ends; end;
    end
    excerpt("CivvisBusySpy = function(", "-- --------------------------------------------------------------------- war", "", env);
    local park = excerpt("local function parkReadyUnits(player,",
        "-- --------------------------------------------------------- city production", "\nreturn parkReadyUnits", env);
    local function opening()
        return excerpt("local unmentionedHeld, unmentionedHeldApplied, busySpies =",
            "-- `--watch`: ...and after:", "\nreturn busySpies, unmentionedHeld, unmentionedHeldApplied", env);
    end
    return env, function() return park(player, true); end, opening, calls;
end

-- The exported native t128 spy showed activity=operation, full movement,
-- a running mission ending on t129, and idle-operation refusals from both
-- passes. The paired non-Spy must still get parking. Busy is not an applied
-- order and is counted separately.
local busy = {id = 5177371, kind = "UNIT_SPY", activity = 5, operation = 1, ends = 129};
local soldier = {id = 131073, kind = "UNIT_WARRIOR", activity = 5, operation = 1, ends = 129};
local env, park, opening, calls = fixture({busy, soldier}, {}, 128);
local left, held, applied = opening();
assert(left == 1 and held == 1 and applied == 1);
assert(calls[busy.id] == nil and calls[soldier.id] == 1);
assert(park() == 1 and calls[busy.id] == nil and calls[soldier.id] == 2);

-- Positive native readiness wins even over a future mission read. Keep
-- both existing attempts if the engine explicitly presents this Spy.
env, park, opening, calls = fixture({busy}, {busy}, 128);
assert(park() == 2 and calls[busy.id] == 2);

-- At the completion point the same positive operation ID is not enough.
env, park, opening, calls = fixture({busy}, {}, 129);
assert(opening() == 0 and park() == 1 and calls[busy.id] == 2);

for _, control in ipairs({"awake", "no operation", "unknown end", "bad read", "unreadable activity"}) do
    local spy = {id = 5177371, kind = "UNIT_SPY", activity = 5, operation = 1, ends = 129};
    if control == "awake" then spy.activity = 4;
    elseif control == "no operation" then spy.operation = -1;
    elseif control == "unknown end" then spy.ends = nil;
    elseif control == "bad read" then spy.operation = "error";
    end
    env, park, opening, calls = fixture({spy}, {}, 128);
    if control == "unreadable activity" then env.UnitManager.GetActivityType = nil; end
    assert(opening() == 0 and park() == 1 and calls[spy.id] == 2, control);
end

env, park, opening, calls = fixture({busy}, {}, 128);
env.rows = {{kind = "unit", subject = busy.id, verb = "SPY_FOMENT_UNREST"}};
assert(opening() == 0 and next(calls) == nil, "explicit orders stay outside the holding pass");
env.rows, env.awaiting.frame = {}, 1;
assert(opening() == 0 and next(calls) == nil, "combat-frame behavior is unchanged");
print("native active Spy missions bypass idle probes without muting ready units");
