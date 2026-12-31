-- Exercise the shipped request, combat callback and settleTurn boundary.
-- No Firaxis damage/legality emulation: the fake host controls those facts.
CivvisK = CivvisK or { guard = function(fn) pcall(fn) end, attempt = function(fn) return (pcall(fn)) end }
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()
local cfg = { ReplanFrames = 2, StrikePreview = false, OrderQueueGraceTicks = 3 }
local events, exports, turn, accepted, synchronous, throwing = {}, 0, 20, true, false, false
local sweeps, newly_revealed, observed_frame = 0, 0, nil
local attacker = { player = 0, id = 524291, type = "unit", x = 41, y = 11, hp = 100 }
local defender = { player = 63, id = 2555938, type = "unit", x = 42, y = 9, hp = 69 }
local attacks, activity = 1, "operation"
local env = setmetatable({ cfg = cfg, awaiting = { turn = turn, done = true },
    emit = function(kind, row) events[#events + 1] = { kind = kind, row = row } end,
    try = function(f, fallback) local ok, value = pcall(f); if ok then return value end; return fallback end,
    exportState = function() exports = exports + 1 end,
    CivvisQueue = { pendingCount = function() return 0 end, tickStep = function() return 1 end },
    Game = { GetCurrentGameTurn = function() return turn end, GetLocalPlayer = function() return 0 end },
    CombatVisType = { ATTACKER = 1, DEFENDER = 2 },
    UnitOperationTypes = { PARAM_X = "x", PARAM_Y = "y" },
    OP = { UNITOPERATION_RANGE_ATTACK = "ranged" },
    GameInfo = { Units = { UNIT_ARCHER = { UnitType = "UNIT_ARCHER" } } },
    unitTypeName = function() return "UNIT_ARCHER" end,
    refusalReason = function() return "can_start=false,no_reasons [p4r]" end,
    UnitManager = { GetActivityType = function() return activity end },
    eachCity = function(_, visit)
        visit({ GetBuildQueue = function()
            return { GetCurrentProductionTypeHash = function() return 0 end }
        end })
    end,
}, { __index = _G })
env.CivvisLedger = {
    pending = {}, open = {}, damage = {},
    componentKey = function(component) return component.player .. ":" .. component.id end,
    describe = function(component)
        local desc = {}; for k, v in pairs(component) do desc[k] = v end; return desc
    end,
    refuseWarStarter = function() return nil end,
    refuseLethalPreview = function() return nil end,
}
local function load(text)
    local chunk = assert(loadstring(text)); setfenv(chunk, env); chunk()
end
-- The real-seconds clock the combat ledger times visualizations on.
load(assert(source:match("(CivvisClock = {.-)\nCivvisExportClock = ")))
load(assert(source:match("(CivvisFrames = {.-)\nlocal function applyOrders")))
load(assert(source:match("(CivvisLedger.strike = function.-)\n%-%- One of OUR units left")))
-- This is the actual RANGE_ATTACK branch, not a copy of its logic.
local branch = assert(source:match('(\t\tif verb == "RANGE_ATTACK" then.-)\n\t\t%-%- %★'))
load("apply = function(player, pid, row, turn)\nlocal verb, subject, x, y = row.verb, row.subject, row.x, row.y\nlocal unit = row.actor\n" .. branch .. "\nend")
load(assert(source:match("(local function settleTurn.-CivvisSettleTurn = settleTurn;)")))
local unit = {
    GetUnitType = function() return "UNIT_ARCHER" end, GetDamage = function() return 0 end,
    GetMovesRemaining = function() return 1 end, GetAttacksRemaining = function() return attacks end,
    GetX = function() return 41 end, GetY = function() return 11 end,
}
local row = { kind = "unit", subject = attacker.id, verb = "RANGE_ATTACK", x = 42, y = 9, actor = unit }
local combat = { attacker, defender }
env.operate = function()
    if synchronous then
        env.CivvisLedger.onCombatVisBegin(combat)
        env.CivvisLedger.onCombatVisEnd(combat)
    end
    if throwing then error("host request raised") end
    return accepted
end
local frames = env.CivvisFrames
-- Keep the shipped observe/begin/settle path. Count host sweeps and the frame
-- they are read for rather than emulating the native map or combat rules.
env.CivvisTiles = { sweep = function(_, _, _, frame)
    sweeps, observed_frame = sweeps + 1, frame
    local found = newly_revealed; newly_revealed = 0
    return found
end }
env.eachUnit = function(_, visit) visit(unit) end
local failures, checks = 0, 0
local function check(name, got, want)
    checks = checks + 1
    if got ~= want then failures = failures + 1; print("FAIL " .. name .. ": " .. tostring(got) .. " != " .. tostring(want))
    else print("ok " .. name) end
end
local function reset()
    frames.reset(); events = {}; exports = 0; accepted = true; synchronous = false; throwing = false
    sweeps, newly_revealed, observed_frame = 0, 0, nil
    activity = "operation"; attacks = 1
    env.awaiting = { turn = turn, done = true }
    env.CivvisLedger.pending = {}; env.CivvisLedger.open = {}; env.CivvisLedger.damage = {}
end
local function issue() return env.apply({}, 0, row, turn) end
local function settle()
    -- In a regressed implementation an early frame already opened. Model its
    -- answered handshake too, so every subsequent guard can report its result.
    env.awaiting.done = true
    return env.CivvisSettleTurn({}, 0, turn, function() error("fallback") end)
end
local function finish(a, d)
    env.CivvisLedger.onCombatVisBegin({ a or attacker, d or defender })
    env.CivvisLedger.onCombatVisEnd({ a or attacker, d or defender })
end
local function count(kind)
    local n = 0; for _, e in ipairs(events) do if e.kind == kind then n = n + 1 end end; return n
end
local function last(kind)
    for i = #events, 1, -1 do if events[i].kind == kind then return events[i].row end end
    return {}
end

reset(); check("accepted shot", issue(), true)
newly_revealed = 4
check("accepted shot holds settlement", settle(), false)
check("no premature native frame", frames.current, 0)
check("no premature snapshot", exports, 0)
check("an in-flight strike does not sweep the map", sweeps, 0)
activity = "awake" -- G66 also exported awake with the attack still available.
check("awake is not combat completion", settle(), false)
check("awake still exports no snapshot", exports, 0)
check("a second in-flight tick still does not sweep", sweeps, 0)
finish()
check("combat completion permits replan", settle(), false)
check("completed board opens exactly one frame", frames.current, 1)
check("completed board exported", exports, 1)
check("completed board sweeps exactly once", sweeps, 1)
check("the board delta is for the frame being opened", observed_frame, 1)
check("newly seen ground survives the wait into the frame", last("combat_frame").revealed, 4)
check("current movers are sampled at frame open", last("combat_frame").movers, 1)
check("wait was recorded once", count("strike_frame_wait"), 1)
check("completion does not claim timeout", count("strike_frame_timeout"), 0)

reset(); issue(); finish({ player = 9, id = attacker.id, type = "unit" }, defender)
settle(); check("foreign same-ID attacker cannot release our shot", exports, 0)
reset(); issue(); finish(attacker, { player = 63, id = 17, type = "unit", x = 41, y = 9, hp = 20 })
settle(); check("different target combat cannot release our shot", exports, 0)
reset(); issue(); turn = 21; finish(); turn = 20
settle(); check("different turn combat cannot release our shot", exports, 0)

reset(); accepted = false; check("refused shot stays refused", issue(), false)
settle(); check("refusal adds no settlement latency", exports, 1)
reset(); synchronous = true; issue(); settle()
check("synchronous combat is not lost after RequestOperation returns", exports, 1)

reset(); issue(); accepted = false; issue(); settle()
check("a second refused request does not erase the earlier accepted shot", exports, 0)
finish(); settle(); check("earlier accepted shot still resolves", exports, 1)

reset(); issue(); issue(); finish(); settle()
check("one combat cannot release two accepted tickets", exports, 0)
finish(); settle(); check("two completed combats release two tickets", exports, 1)
reset(); issue()
row.subject = 1114114; issue(); row.subject = attacker.id
finish(); settle(); check("one actor cannot release another actor's shot", exports, 0)
finish({ player = 0, id = 1114114, type = "unit", hp = 100 }, defender)
settle(); check("all actors settled before the one replan export", exports, 1)

-- G115 t20: a warrior's melee killed the horse archer a slinger's shot was
-- aimed at; the host dropped the shot with no combat and the frame waited out
-- the grace. A kill on the shot's plot releases it; a kill elsewhere does not.
local warrior = { player = 0, id = 131073, type = "unit", x = 41, y = 9, hp = 100 }
reset(); issue()
finish(warrior, { player = 63, id = 2555938, type = "unit", x = 42, y = 9, hp = 0, gone = true })
settle(); check("a kill on the shot's plot releases it", exports, 1)
check("the release is named", count("strike_target_killed"), 1)
check("a released shot is not a timeout", count("strike_frame_timeout"), 0)
reset(); issue()
finish(warrior, { player = 63, id = 77, type = "unit", x = 40, y = 9, hp = 0, gone = true })
settle(); check("a kill on another plot does not release the shot", exports, 0)
reset(); issue()
finish(warrior, { player = 63, id = 2555938, type = "unit", x = 42, y = 9, hp = 40 })
settle(); check("a survivor on the shot's plot keeps it pending", exports, 0)

reset(); issue(); settle(); settle()
check("unanswered shot waits within existing grace", exports, 0)
check("two grace ticks do not sweep", sweeps, 0)
settle(); check("unanswered shot releases at existing grace", exports, 1)
check("grace release is named, not execution proof", count("strike_frame_timeout"), 1)
check("grace still spends exactly three ticks", last("strike_frame_timeout").waited, 3)
check("only the released timeout frame sweeps", sweeps, 1)

reset(); issue(); frames.reset(); frames.noteStrike(); settle()
check("new turn reset clears old pending shot", exports, 1)
reset(); cfg.ReplanFrames = 0; issue()
check("frames disabled leaves turn completion unchanged", settle(), true)
check("frames disabled exports nothing", exports, 0)
cfg.ReplanFrames = 2
reset(); frames.noteStrike(); settle()
check("a legacy strike trigger without a tracked request is unchanged", exports, 1)

reset(); newly_revealed = 3; settle()
check("normal revealed-ground decisions still observe immediately", sweeps, 1)
check("normal revelation still opens a frame", last("replan_frame").reason, "revealed")
check("normal revelation still reports its delta", last("replan_frame").revealed, 3)
reset(); issue(); frames.current = frames.max(); newly_revealed = 3
check("at the frame cap the normal turn settlement is unchanged", settle(), true)
check("at the cap the final delta is still published", sweeps, 1)
check("at the cap no extra combat wait is consumed", count("strike_frame_wait"), 0)

reset(); issue()
check("direct production export holds accepted strike", frames.begin({}, 0, turn, "production"), false)
check("blocked direct frame does not export", exports, 0)
check("blocked direct frame leaves handshake answered", env.awaiting.done, true)
finish()
check("resolved direct production export opens", frames.begin({}, 0, turn, "production"), true)
check("resolved direct frame exports once", exports, 1)

reset(); cfg.CivvisDecides = true; issue(); frames.current = frames.max()
check("production repair owns the wait even after combat-frame cap", frames.repairProduction({}, 0, turn), true)
check("pending repair does not spend a repair lease", frames.productionRepairs, 0)
check("pending repair does not bypass combat completion", exports, 0)
finish(); frames.repairProduction({}, 0, turn)
check("completed repair spends one lease", frames.productionRepairs, 1)
check("completed repair opens past normal combat cap", frames.current, 3)
check("completed repair exports once", exports, 1)
frames.repairProduction({}, 0, turn)
check("second permitted repair spends second lease", frames.productionRepairs, 2)
check("third repair remains capped", frames.repairProduction({}, 0, turn), false)

reset(); cfg.ReplanFrames = 0; issue(); frames.repairProduction({}, 0, turn)
check("production-only frame mode also tracks accepted shots", exports, 0)
frames.repairProduction({}, 0, turn)
check("production-only wait does not consume repair attempts", frames.productionRepairs, 0)
frames.repairProduction({}, 0, turn)
check("production-only missing callback remains bounded", exports, 1)
check("production-only timeout is explicitly unknown", count("strike_frame_timeout"), 1)
check("production-only timeout consumes only successful export lease", frames.productionRepairs, 1)
cfg.ReplanFrames = 2; cfg.CivvisDecides = nil

-- Pause a genuine observation midway, then resume it as tick does. No
-- duplicate scan, lost reveal, early frame or extra turn-ending order.
do
    load(assert(source:match("(function CivvisTiles.openBoard.-)local function exportTiles")))
    cfg.SoloEmbedded = true
    env.liveUnit = function() return unit end
    env.ExposedMembers = {CivvisSoloOpen={seat=0, turn=turn}}
    env.CivvisSolo = {newcomers=function() return 0 end, afterStrike=function() end, channel={costly=function() return false end}}
    env.CivvisK.readAhead = function() end
    local tiles = env.CivvisTiles
    local sweep = tiles.sweep
    tiles.sweep = function(...)
        local n = sweep(...)
        coroutine.yield()
        return n
    end
    for _, reason in ipairs({"revealed", "strike", "held", "empty"}) do
        reset()
        if reason == "strike" then issue(); finish(); attacks = 0 end
        if reason == "held" then frames.heldFrameReason, frames.revealed = "revealed", 2 end
        local empty = reason == "empty"
        newly_revealed = empty and 0 or 3
        check(reason .. " waits", settle(), false)
        assert(tiles.reading and not frames.settled and exports == 0 and env.awaiting.done)
        assert(not tiles.pollBoard() and tiles.pollBoard())
        assert(tiles.openBoard(nil, {}, 0, turn))
        check(reason .. " resumes", settle(), empty)
        check(reason .. " observed once", sweeps, 1)
        check(reason .. " exports", exports, empty and 0 or 1)
        if not empty then
            local row = last(reason == "strike" and "combat_frame" or "replan_frame")
            check(reason .. " count", row.revealed, reason == "held" and 5 or 3)
        end
    end
end

assert(failures == 0, tostring(failures) .. " failures in " .. tostring(checks) .. " checks")
print("native strike frame settlement: " .. tostring(checks) .. " checks passed")
