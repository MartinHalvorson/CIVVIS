-- Drive the shipped local phase markers and the unit completion callback.
-- Host callbacks can still name our own units while the other seat plays.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local turn, pid, pulses, queue_reads, starts, pending, broken_clock, events
local queue = {
    startPendingTimescale = function() end,
    timescaleBlock = function() end,
    checkTimescaleClock = function() end,
    noteUnitEvent = function()
        queue_reads = queue_reads + 1
        return pending
    end,
}
local env = setmetatable({
    cfg = {}, CivvisQueue = queue,
    try = function(fn, fallback)
        local ok, got = pcall(fn)
        if ok then return got end
        return fallback
    end,
    Game = {
        GetLocalPlayer = function() return pid end,
        GetCurrentGameTurn = function()
            if broken_clock then error("turn temporarily unreadable") end
            return turn
        end,
    },
    CivvisClock = { now = function() return 8 end, raw = function() return 24 end, scale = 3 },
    CivvisTrade = { pollPeace = function() end },
    ensureStarted = function() starts = starts + 1 end,
    tick = function() pulses = pulses + 1 end,
    emit = function(kind, row) events[#events + 1] = { kind = kind, row = row } end,
}, { __index = _G })
local function load(text)
    local chunk = assert(loadstring(text)); setfenv(chunk, env); chunk()
end
load(assert(source:match("(CivvisQueue.onLocalTurnEnd = function.-\nend;)")))
load(assert(source:match("(local function onLocalPlayerTurnBegin%(%)%s.-\nend)"))
    .. "\nstartLocalTurn = onLocalPlayerTurnBegin")
load(assert(source:match("(CivvisQueue.onUnitSettled = function.-\nend;)")))

local function reset(n)
    turn, pid, pulses, queue_reads, starts = n, 0, 0, 0, 0
    pending, broken_clock, events = false, false, {}
    queue.parkingClosedTurn, queue.endTurnRetryTurn = nil, n
    queue.endTurnWait = { turn = n, first = 7.97, last = 7.97, requests = 1, forced = 0,
                          busy = 0, cannot = 0, processing = 0, blockers = {} }
end
local function count(kind)
    local n = 0
    for _, e in ipairs(events) do if e.kind == kind then n = n + 1 end end
    return n
end
local checks, failures = 0, 0
local function check(name, got, want)
    checks = checks + 1
    if got == want then print("ok " .. name) else
        failures = failures + 1
        print("FAIL " .. name .. ": " .. tostring(got) .. " != " .. tostring(want))
    end
end

-- Ordinary local turn and late unit event.
reset(190)
queue.onUnitSettled(0, 12779531)
check("active turn retry wakes without a queued row", pulses, 1)
check("active retry keeps its marker", count("turn_retry_settled"), 1)
queue.onUnitSettled(1, 2359309)
check("rival unit does not touch local waits", queue_reads, 1)
queue.onLocalTurnEnd()
check("the real close is recorded at the same numbered turn", count("end_turn_wait"), 1)
check("the existing local phase marker closes this turn", queue.parkingClosedTurn, 190)
queue.onUnitSettled(0, 2883603)
check("late local unit does not wake the closed turn", pulses, 1)
check("late local unit does not re-read the queue", queue_reads, 1)
check("late local unit does not restart the controller", starts, 1)
check("late local unit adds no stale retry marker", count("turn_retry_settled"), 1)

pending = true
queue.onUnitSettled(0, 2621464)
check("closed turn cannot wake even if an old queue row remains", pulses, 1)
check("closed turn cannot mark that old queue row ready", queue_reads, 1)

-- A true unready/hand-back gets a fresh LocalPlayerTurnBegin, even t190.
env.startLocalTurn()
check("same numbered hand-back reopens the phase", queue.parkingClosedTurn, nil)
check("turn begin retains its existing controller tick", pulses, 2)
queue.onUnitSettled(0, 12386337)
check("real queued follow-up wakes the reopened turn", pulses, 3)
check("queue readiness still takes precedence over an end-turn retry", count("turn_retry_settled"), 1)
pending = false
queue.onUnitSettled(0, 6160420)
check("a legitimate retry can also wake the reopened turn", pulses, 4)
check("reopened retry is still observable", count("turn_retry_settled"), 2)
queue.onLocalTurnEnd()
queue.onUnitSettled(0, 12189739)
check("closing the returned same turn restores the boundary", pulses, 4)

turn = 191
env.startLocalTurn()
queue.onUnitSettled(0, 13041708)
check("retry from an earlier numbered turn cannot wake this one", pulses, 5)
pending = true
queue.onUnitSettled(0, 10682413)
check("genuine next-turn queue work still wakes", pulses, 6)
broken_clock = true
queue.onUnitSettled(0, 11010099)
check("an unreadable turn does not swallow genuine queue readiness", pulses, 7)

assert(failures == 0, tostring(failures) .. " failures in " .. tostring(checks) .. " checks")
print("closed-turn unit wake: " .. tostring(checks) .. " checks passed")
