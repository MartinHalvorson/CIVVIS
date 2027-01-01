-- Exercise the shipped formation dispatch and next-frame export boundary.
-- The fake host independently controls the accepted request and live board.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local cfg = { ReplanFrames = 2, CivvisDecides = true, OrderQueueGraceTicks = 3 }
local turn, owner = 89, 0
local units, events, exports, clock, newly_revealed, sweeps
local allow, throwing, sync, foreign, unreadable
local marks
local function complete(actor, partner, tier)
    units[actor].tier, units[actor].moves, units[partner] = tier, 0, nil
end
local env = setmetatable({
    cfg = cfg,
    CivvisSolo = { newcomers = function() return 0 end, afterStrike = function() end, channel = { costly = function() return false end } },
    CivvisK = {
        guard = function(fn) fn() end,
        attempt = function(fn) return (pcall(fn)) end,
        readAhead = function() end,
    },
    try = function(fn, fallback)
        local ok, result = pcall(fn); if ok then return result end; return fallback
    end,
    emit = function(kind, row) events[#events + 1] = { kind = kind, row = row } end,
    exportState = function(_, _, _, frame)
        local board = { frame = frame }
        for id, unit in pairs(units) do board[id] = unit.tier end
        exports[#exports + 1] = board
    end,
    UI = { GetElapsedTime = function() return clock end },
    CMD = { UNITCOMMAND_FORM_CORPS = 1, UNITCOMMAND_FORM_ARMY = 2 },
    UnitCommandTypes = { PARAM_UNIT_PLAYER = "pid", PARAM_UNIT_ID = "partner" },
    MilitaryFormationTypes = { STANDARD_FORMATION = 0, CORPS_FORMATION = 1, ARMY_FORMATION = 2 },
    UnitManager = {
        GetUnit = function(pid, id)
            if unreadable == id then error("host lookup unavailable") end
            if pid == owner or pid == foreign then return units[id] end
        end,
        CanStartCommand = function() return allow end,
        RequestCommand = function(actor, tier, params)
            if throwing then error("host request raised") end
            if sync then complete(actor.id, params.partner, tier) end
        end,
    },
    CivvisQueue = { pendingCount = function() return 0 end },
    CivvisLedger = { expectChange = function(id, cause) marks[id] = cause end },
    CivvisTiles = { sweep = function(_, _, _, frame)
        sweeps[#sweeps + 1] = frame
        local found = newly_revealed; newly_revealed = 0; return found
    end, openBoard = function(start, ...) start(...); return true end },
    eachUnit = function(_, visit) for _, unit in pairs(units) do visit(unit) end end,
    eachCity = function(_, visit)
        visit({ GetBuildQueue = function()
            return { GetCurrentProductionTypeHash = function() return 0 end }
        end })
    end,
}, { __index = _G })
local function load(text)
    local chunk = assert(loadstring(text)); setfenv(chunk, env); chunk()
end
load(assert(source:match("(CivvisClock = {.-)\nCivvisExportClock = ")))
load(assert(source:match("(CivvisMilitaryFormation = function.-\nend;)")))
load("liveUnit = function" .. assert(source:match("local function liveUnit(.-\nend)")))
load(assert(source:match("(CivvisFrames = {.-)\nlocal function applyOrders")))
local branch = assert(source:match('(\t\tif verb == "FORM_CORPS" or verb == "FORM_ARMY" then.-)\n\t\t%-%- FOUND_CITY'))
load("apply = function(pid, subject, verb, x, y, turn)\nlocal unit = liveUnit(pid, subject)\n" .. branch .. "\nend")
load(assert(source:match("(local function settleTurn.-CivvisSettleTurn = settleTurn;)")))
local frames = env.CivvisFrames
local function unit(id, tier)
    local u = { id = id, tier = tier, moves = 1 }
    u.GetID = function() return u.id end
    u.GetMilitaryFormation = function() return u.tier end
    u.GetMovesRemaining = function() return u.moves end
    return u
end
local function reset()
    frames.reset()
    env.awaiting = { turn = turn, done = true }
    cfg.Hotseat, cfg.ReplanFrames, cfg.CivvisDecides = false, 2, true
    units = { [11] = unit(11, 0), [12] = unit(12, 0), [21] = unit(21, 1), [22] = unit(22, 0) }
    events, exports, clock, newly_revealed, sweeps, marks = {}, {}, 10, 0, {}, {}
    allow, throwing, sync, foreign, unreadable = true, false, false, nil, nil
end
local function issue(actor, partner, verb, pid)
    return env.apply(owner, actor or 11, verb or "FORM_CORPS", pid or owner, partner or 12, turn)
end
local function settle()
    -- Simulate the brain answering any erroneously opened frame too, so the
    -- regression reports every failed boundary rather than polling for orders.
    env.awaiting.done = true
    return env.CivvisSettleTurn({}, owner, turn, function() error("unexpected fallback") end)
end
local function event(kind)
    local n, last = 0, {}
    for _, e in ipairs(events) do if e.kind == kind then n, last = n + 1, e.row end end
    return last, n
end
local failures, checks = 0, 0
local function check(name, got, want)
    checks = checks + 1
    if got ~= want then
        failures = failures + 1
        print("FAIL " .. name .. ": " .. tostring(got) .. " != " .. tostring(want))
    else print("ok " .. name) end
end

reset(); newly_revealed = 4
check("async Corps dispatch retains existing result", issue(), true)
check("async Army dispatch retains existing result", issue(21, 22, "FORM_ARMY"), true)
check("the partner is expected to leave the map", marks[12], "joined_formation")
check("the unit that takes it in is not", marks[11], nil)
check("a revealed frame keeps the turn open", settle(), false)
check("acceptance does not export the stale board", #exports, 0)
check("blocked frame is not charged", frames.current, 0)
check("blocked frame leaves handshake done", env.awaiting.done, true)
check("the trigger already sent the initial delta", #sweeps, 1)
complete(11, 12, 1); clock = 10.026; newly_revealed = 2; settle()
check("all accepted formations must settle", #exports, 0)
check("blocked frames do not repeat the whole map sweep", #sweeps, 1)
units[21].tier, units[21].moves = 2, 0; clock = 10.045; settle()
check("raised tier without consumed partner does not release", #exports, 0)
units[22] = nil; unreadable = 22; clock = 10.065; settle()
check("failed partner lookup does not prove consumption", #exports, 0)
unreadable = nil; clock = 10.082; settle()
check("settlement opens the original frame only once", #exports, 1)
check("snapshot has Corps and Army", (exports[1] or {})[11], 1)
check("snapshot has Army", (exports[1] or {})[21], 2)
check("snapshot no longer has either consumed partner", ((exports[1] or {})[12] or (exports[1] or {})[22]), nil)
check("final sweep is for the same frame as the first", sweeps[2], 1)
check("open preserves the revealed trigger", event("replan_frame").reason, "revealed")
check("open preserves both revelation deltas", event("replan_frame").revealed, 6)
check("movers are sampled from the settled board", event("replan_frame").movers, 0)
check("wait emits only one marker", select(2, event("formation_frame_wait")), 1)
check("clean opening creates no timeout", select(2, event("formation_frame_timeout")), 0)

reset(); sync = true; issue(); newly_revealed = 4; settle()
check("synchronous formation does not wait", select(2, event("formation_frame_wait")), 0)
reset(); allow = false; check("illegal command stays refused", issue(), false); newly_revealed = 2; settle()
check("refusal opens immediately", #exports, 1)
reset(); throwing = true; check("throwing command stays refused", issue(), false); check("a refused partner is not expected to leave", marks[12], nil); newly_revealed = 2; settle()
check("throw adds no hold", #exports, 1)
reset(); cfg.Hotseat = true; issue(); newly_revealed = 2; settle()
check("Hotseat does not wait for the native fence", #exports, 1)
for _, embedded in ipairs({true, false}) do
    reset()
    cfg.Hotseat, cfg.SoloSeat, cfg.SoloNamed, cfg.SoloEmbedded = true, true, true, embedded
    env.ExposedMembers = { CivvisSoloApp = not embedded and {} or nil }
    issue(); frames.noteStrike(); settle()
    check("Solo strike replan waits for the Corps", #exports, 0)
    complete(11, 12, 1); settle()
    check("Solo sees the raised formation", (exports[1] or {})[11], 1)
    check("Solo does not plan for a consumed unit", (exports[1] or {})[12], nil)

    -- The roster names the new occupant, but the old lookup can return it too.
    reset(); cfg.Hotseat = true
    issue(); frames.noteStrike(); complete(11, 12, 1)
    local fresh = 65536 + 12
    units[fresh] = unit(fresh, 0)
    local lookup = env.UnitManager.GetUnit
    env.UnitManager.GetUnit = function(pid, id)
        return lookup(pid, id == 12 and fresh or id)
    end
    units[fresh].GetID = function() return nil end
    settle()
    check("unreadable partner ID cannot release the frame", #exports, 0)
    units[fresh].GetID = function() return fresh end
    settle()
    check("the new occupant does not delay the Corps", (exports[1] or {})[11], 1)
    check("the new occupant keeps its own ID", (exports[1] or {})[fresh], 0)
    env.UnitManager.GetUnit = lookup
    cfg.SoloSeat, cfg.SoloNamed, cfg.SoloEmbedded, env.ExposedMembers = nil, nil, nil, nil
end
reset(); foreign = 7; issue(11, 12, "FORM_CORPS", foreign); newly_revealed = 2; settle()
check("no local settlement claim for non-local partner", #exports, 1)
reset(); issue(); check("with no requested frame turn settlement is unchanged", settle(), true)
check("no frame means no command wait", select(2, event("formation_frame_wait")), 0)
reset(); cfg.ReplanFrames = 0; cfg.CivvisDecides = false; issue()
check("disabled frames do not hold the turn", settle(), true)
check("disabled frames export nothing", #exports, 0)

reset(); issue(); frames.requested = true; settle()
check("air-assault frame also holds", #exports, 0)
complete(11, 12, 1); settle()
check("air-assault reason survives the wait", event("replan_frame").reason, "air_assault")

reset(); issue(); frames.noteStrike(); settle()
check("known strike frame still holds while formation settles", #exports, 0)
check("strike path still defers sweeping until ready", #sweeps, 0)
complete(11, 12, 1); newly_revealed = 5; settle()
check("strike path ships one fresh sweep", #sweeps, 1)
check("strike path preserves reason and revelation", event("combat_frame").revealed, 5)

reset(); cfg.ReplanFrames = 0; issue()
check("production-only frame holds the turn", frames.repairProduction({}, owner, turn), true)
check("held production exports nothing", #exports, 0)
check("held production spends no lease", frames.productionRepairs, 0)
complete(11, 12, 1); frames.repairProduction({}, owner, turn)
check("settled repair opens despite ordinary frame cap zero", #exports, 1)
check("only the export spends a production lease", frames.productionRepairs, 1)
check("repair frame retains its own reason", event("replan_frame").reason, "production")

reset(); issue(); newly_revealed = 2; settle(); clock = 10.205; settle()
check("no-op host releases at the short clock budget", #exports, 1)
check("expired wait explicitly names unknown settlement", select(2, event("formation_frame_timeout")), 1)
check("expired wait does not manufacture verification", select(2, event("order_verified")), 0)
reset(); clock = nil; issue(); newly_revealed = 2; settle()
check("absent clock first waits", #exports, 0)
for _ = 1, 32 do if env.awaiting.done then settle() end end
check("absent clock still releases within bounded ticks", #exports, 1)
check("absent-clock expiration is recorded once", select(2, event("formation_frame_timeout")), 1)
reset(); issue(); newly_revealed = 2; settle(); frames.reset(); newly_revealed = 3; settle()
check("reset discards old pending commands", #exports, 1)
check("reset discards old held revelations", event("replan_frame").revealed, 3)

assert(failures == 0, tostring(failures) .. " failures in " .. tostring(checks) .. " checks")
print("native formation frame settlement: " .. tostring(checks) .. " checks passed")
