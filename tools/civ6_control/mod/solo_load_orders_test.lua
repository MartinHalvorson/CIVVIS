-- A reload can reuse the same run, seat, turn and frame. Keep the old
-- answer in the database until the companion acknowledges the new load.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local path = here .. "/CivvisControlAgent.lua"
local first, second = string.rep("A1", 16), string.rep("B2", 16)
local function host(solo, check, seat)
    local cfg = {
        SoloSeat = solo, SoloLoadCheck = check, HarnessRun = "audit", RunTag = "audit-p1",
        Hotseat = seat ~= nil, HotseatSeat = seat, OrdersDb = "mock.sqlite",
        OrdersPollTicks = 1, OrdersWaitPolls = 1, OrdersFallbackPolls = 2,
    }
    local db = { checks = 0, reads = 0, answer = "old" }
    function db.Query(sql)
        if sql == "PRAGMA database_list" then return {{name = "civvis", file = cfg.OrdersDb}} end
        if sql == "SELECT count(*) AS n FROM civvis.ready" then return {{n = 1}} end
        if sql:find("SELECT load_id FROM civvis.solo_load WHERE run = 'audit'", 1, true) then
            db.checks = db.checks + 1
            if db.busy then error("database is busy") end
            return db.receipt and {{load_id = db.receipt}} or {}
        end
        db.reads = db.reads + 1
        if sql:find("max(turn)", 1, true) then return {{t = 11}} end
        if sql:find("FROM civvis.ready", 1, true) then return {{count = 1}} end
        if sql:find("FROM civvis.orders", 1, true) then return {{verb = db.answer}} end
        return {}
    end
    local env = { CivvisControlConfig = cfg, ExposedMembers = {}, DB = db,
        Automation = { Log = function() end }, print = function() end }
    env._G = env
    setmetatable(env, {__index = _G})
    if setfenv then setfenv(assert(loadfile(path)), env)()
    else assert(loadfile(path, "t", env))() end
    return env
end

local function answered(agent, expected)
    assert(agent.CivvisOrdersReady(12) == 1)
    assert(agent.CivvisFetchOrders(12)[1].verb == expected)
end
-- Version 9, ordinary Hot Seat, and the original controller do not handshake.
for _, agent in ipairs({host(true, nil, 1), host(false, true, 1), host(false, true)}) do
    answered(agent, "old")
    assert(agent.DB.checks == 0)
end

local agent = host(true, true, 1)
local db = agent.DB
local function blocked()
    local before = db.reads
    assert(agent.CivvisOrdersReady(12) == nil, "accepted a ready row from the previous load")
    assert(#agent.CivvisFetchOrders(12) == 0)
    assert(db.reads == before, "read orders before confirming this load")
end
blocked()
assert(db.checks == 0)
agent.ExposedMembers.CivvisSoloLoad = first
blocked() -- no receipt
assert(db.checks > 0, "check the shared run, not the seat run")
db.receipt, db.busy = first, true
local before = db.checks
blocked() -- SQL failure must be retryable
assert(db.checks > before)
db.busy = false
before = db.checks
answered(agent, "old")
answered(agent, "old")
assert(db.checks == before + 1, "cache a match for the same load")

agent.ExposedMembers.CivvisSoloLoad = second
blocked() -- a cached match for the old load is no longer valid
-- Make the previous turn eligible for fallback. Neither it nor the exact
-- answer can be read, but the built-in fallback still has a finite wait.
local function waiting()
    for i = 1, 100 do
        local name, value = debug.getupvalue(agent.CivvisSettleTurn, i)
        if name == "awaiting" then return value end
    end
    error("missing turn state")
end
local state = waiting()
state.turn, state.ticks, state.polls, state.done = 12, 0, 0, false
before = db.reads
local fallback = false
local function play() fallback = true end
assert(not agent.CivvisSettleTurn({}, 1, 12, play) and not fallback)
assert(agent.CivvisSettleTurn({}, 1, 12, play) and fallback)
assert(db.reads == before, "read stale fallback before confirming this load")

db.receipt, db.answer = second, "new"
answered(agent, "new")
agent.ExposedMembers.CivvisSoloLoad = nil
before = db.checks
blocked()
assert(db.checks == before)
print("solo_load_orders_test: ok")
