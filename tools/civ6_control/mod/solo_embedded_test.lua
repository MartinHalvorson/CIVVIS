-- The in-process decision path, with the actual agent's emitter, polling
-- loop and order reads. Run under lua5.1 from the checkout.
local here = arg[0]:match("(.*)/[^/]*$") or "."
-- late_start_test.lua runs all of this again in a game that opened on a later turn.
-- What is open and what the log says is that much more than the seats' own count.
local late = LATE_START or 0
local function run(name, env)
    env._G = env
    setmetatable(env, {__index = _G})
    if setfenv then setfenv(assert(loadfile(here.."/"..name)), env)()
    else assert(loadfile(here.."/"..name, "t", env))() end
end
local function upvalue(fn, key)
    for i=1,100 do
        local name, value = debug.getupvalue(fn, i)
        if name == key then return value end
    end
    error("missing "..key)
end

local function game(mode, quick, rules, query)
    local h = {loaded=0, starts={}, inputs={}, log={}, now=0}
    local X = {CivvisSoloPlanner="old", CivvisRivalsTactics={competition=true, quick=true}}
    function X.CivvisSoloClose(seat, why) -- as CivvisSolo.lua has it
        local open = X.CivvisSoloOpen
        if type(open) ~= "table" or open.seat ~= seat then return false end
        open.close = open.close or why
        return true
    end
    function X.CivvisRivalsAgent(seat)
        if mode == "unknown" then return "unknown" end
        return seat == 1 and "moonshot" or "forward", seat == 1
    end
    local env = {
        ExposedMembers=X, CivvisControlConfig={RequireHarness=true, SoloDeploymentLanes={moonshot="science",forward="civvis"}},
        GameConfiguration={
            IsAnyMultiplayer=function() return mode == "multiplayer" end,
            GetStartTurn=function() return late + 1 end,
            GetValue=function(key)
                if key == "CIVVIS_QUICK_TURNS" then return quick end
                if key == "CIVVIS_LIVE_RULES" then return rules end
                return mode
            end,
        },
        UI={GetElapsedTime=function() return h.now end},
        Players=setmetatable({}, {__index=function(_, id)
            return {IsAlive=function() return id ~= h.dead end}
        end}),
        Automation={Log=function(s)
            table.insert(h.log, (s:gsub("(%a+=)(%d+)", function(name, turn)
                if name == "turn=" or name == "again=" then return name..(turn - late) end
            end)))
        end},
        CivvisSoloLive=function() return mode == "app" end,
        CivvisSoloLineup=function() return mode == "scenario" and "firaxis" or mode end,
    }
    if query then env.DB = {Query=function(sql) return query(h, sql) end} end
    if mode == "no_threads" then env.coroutine = false end
    function env.include(name)
        assert(name == "CivvisPlanner")
        if mode == "missing" then error("missing") end
        h.loaded = h.loaded + 1
        env.CivvisPlanner = {version=mode == "old" and 0 or 1, module=string.rep("a",64)}
        function env.CivvisPlanner.new(seat, tick)
            assert(not h.starts[seat] or h.again)
            h.starts[seat] = (h.starts[seat] or 0) + 1
            for i=1,h.setup or 0 do
                h.initialized = i
                tick()
            end
            local n = 0
            return {decide=function(_, input, tick)
                n = n + 1
                table.insert(h.inputs, {seat=seat, n=n, input=input})
                if h.copy then h.copy(tick) end
                for i=1,h.work or 0 do
                    h.now = h.now + (h.delay or 0)
                    h.ticks = (h.ticks or 0) + 1
                    tick()
                end
                if h.fail then error("private data "..input) end
                return h.response
            end}
        end
    end
    run("CivvisSoloEmbedded.lua", env)
    h.X, h.scheduler, h.live = X, env.CivvisEmbedded, env.CivvisSoloLive
    function h.agent(id)
        local cfg = {RunTag="embedded-p"..id, SoloEmbedded=true, SoloSeat=true, Hotseat=true,
            HotseatSeat=id, OrdersPollTicks=1, OrdersWaitPolls=1, CombatFramePolls=1, OrdersFallbackPolls=2}
        local port = X.CivvisSoloPlanner.connect(id, cfg)
        local a = {CivvisSolo={channel=port}, CivvisControlConfig=cfg, ExposedMembers=X,
            Automation={GetTime=function() return 2 end, Log=function() error("logged board") end},
            print=function() end, DB={Query=function() error("queried orders") end}}
        run("CivvisControlAgent.lua", a)
        a.send = upvalue(a.CivvisSettleTurn, "emit")
        a.await = upvalue(a.CivvisSettleTurn, "awaiting")
        port.loaded()
        return a
    end
    function h.open(seat, turn)
        X.CivvisSoloOpen = {seat=seat, turn=turn + late}
        return X.CivvisSoloOpen
    end
    function h.turn(unmarked, turn) X.CivvisSoloPlanner.turn(unmarked, turn + late) end
    function h.frame(dt, moving)
        -- The calls to send above a frame stand in for the poll
        -- at the end of the last update, unless a test advances first.
        h.scheduler.finishFrame()
        h.scheduler.advance(X.CivvisSoloOpen, dt or 0.03, moving)
    end
    return h
end

-- A discarded event must skip the agent's encoder too. Retain the receipts
-- for barter, unknown orders and failures as well as the dispatch counters.
do
    local h = game()
    local agent = h.agent(1)
    assert(h.scheduler.start({1}))
    h.open(1, 7)
    h.response = "7\t0\t0\n"
    agent.send("seat", {local_player=1})
    local clock = 0
    agent.Automation.GetTime = function() clock = clock + 1 return 3 end
    for _, kind in ipairs({"builder_naval_land_clear", "actions", "deal_probe", "tiles_delta"}) do
        agent.send(kind, {turn=7, reason="diagnostic"})
    end
    agent.send("order_verified", {turn=6, order_kind="unit", verb="MOVE_TO"})
    assert(clock == 0, "an unread event reached the wire encoder")
    agent.send("order_verified", {turn=6, order_kind="buy", verb="LUXURY_ANY;GOLD=3"})
    agent.send("order_verified", {turn=6, verb="unknown"})
    agent.send("order_failed", {turn=6, order_kind="unit", reason="did_not_move"})
    agent.send("state", {turn=7})
    h.frame()
    local input = h.inputs[1].input
    for _, word in ipairs({"LUXURY_ANY", "unknown", "did_not_move"}) do
        assert(input:find(word, 1, true), word)
    end
    assert(not input:find("diagnostic") and not input:find("MOVE_TO"))
end

-- A strike reserve explicitly released for a fresh plan is neither
-- an accepted host request nor a refusal. Its count resets next turn.
do
    local h = game()
    local agent = h.agent(1)
    assert(h.scheduler.start({1}))
    h.open(1, 7)
    agent.send("strike_reserve_released", {turn=7, rows=2})
    agent.send("orders_queue", {turn=7, queued=3, applied=1, refused=0})
    h.open(1, 8)
    agent.send("orders_queue", {turn=8, queued=1, applied=0, refused=1})
    local result = table.concat(h.log)
    assert(result:find("queue seat=1 turn=7 queued=3 applied=1 refused=0 released=2",1,true))
    assert(result:find("queue seat=1 turn=8 queued=1 applied=0 refused=1 released=0",1,true))
    assert(h.X.CivvisRivalsEngine == "ready")
end

-- Skip the include altogether while the desktop app is in charge.
for _, mode in ipairs({"app", "multiplayer", "firaxis", "scenario", "missing", "old", "no_threads"}) do
    local g = game(mode)
    assert(not g.scheduler and not g.X.CivvisSoloPlanner and g.live() == (mode == "app"), mode)
    assert(g.X.CivvisRivalsTactics == nil, "previous game tactics in "..mode)
    if mode ~= "old" then assert(g.loaded == 0, mode) end
    if mode == "missing" or mode == "old" or mode == "no_threads" then
        assert(g.X.CivvisRivalsEngine == "unavailable")
    else
        assert(not g.X.CivvisRivalsEngine)
    end
end
for _, mode in ipairs({"partial", "unknown"}) do
    local g = game(mode)
    g.agent(1)
    assert(not g.scheduler.start({1,2}) and not g.live() and not next(g.starts))
end

-- Draw, saved name and goal survive a worker change. Only an explicit
-- checked game option selects the lane-based experimental profiles.
for _, value in ipairs({true, 1, false, 0, "1"}) do
    local h = game(nil, false, value)
    assert(h.X.CivvisRivalsTactics == nil, "wait for the worker profiles")
    local players = {h.agent(1), h.agent(2)}
    assert(h.scheduler.start({1,2}))
    assert(h.X.CivvisSoloPlans[1] == "moonshot" and not h.X.CivvisSoloPlans[2])
    for seat, lane in ipairs({"science", "civvis"}) do
        local a = players[seat]
        assert(a.CivvisControlConfig.VictoryLane == lane)
        h.open(seat,10)
        h.response, h.work = "10\t0\t0\n", 0
        a.send("seat", {local_player=seat})
        a.send("state", {turn=10})
        h.frame()
        local named = seat == 1 and "workshop:moonshot" or "workshop:forward"
        local plan = (value == true or value == 1) and lane or named
        assert(h.X.CivvisRivalsTactics.competition == (plan == lane))
        assert(a.CivvisOrdersReady(10) == 0 and h.inputs[seat].input:find('"plan":"'..plan..'"',1,true))
    end
end

-- Every board says who else of ours plays, in the order of the seats, which of
-- them this one is and who can found no religion. One seat may be a computer
-- player of Civ VI's own. A new engine can take over on any turn.
for _, rules in ipairs({false, true}) do
    local h = game(nil, false, rules)
    local players = {[1]=h.agent(1), [2]=h.agent(2), [4]=h.agent(4)}
    assert(h.scheduler.start({1,2,4}, ",3,", {2,3}))
    for seat, told in pairs({[1]="moonshot:me,forward:no-prophet,forward",
            [2]="moonshot,forward:no-prophet:me,forward", [4]="moonshot,forward:no-prophet,forward:me"}) do
        for turn = 10, 11 do
            h.open(seat, turn)
            h.response, h.work = turn.."\t0\t0\n", 0
            if turn == 10 then players[seat].send("seat", {local_player=seat}) end
            players[seat].send("state", {turn=turn})
            h.frame()
            assert(players[seat].CivvisOrdersReady(turn) == 0)
            assert(h.inputs[#h.inputs].input:match('^[^\n]+,"table":"([^"]+)"}\n') == told, told)
        end
    end
end

local g = game()
local a, b = g.agent(1), g.agent(2)
assert(g.scheduler.start({1,2}) and g.live() and g.loaded == 1 and not next(g.starts))
assert(a.CivvisControlConfig.VictoryLane == "science" and b.CivvisControlConfig.VictoryLane == "civvis")
assert(g.X.CivvisRivalsEngine == "ready" and g.X.CivvisSoloPlans[1] == "moonshot" and not g.X.CivvisSoloPlans[2])
local first = g.open(1, 10)
a.send("seat", {local_player=1, leader="Dido"})
a.send("tiles", {visible="首都"})
a.send("state", {turn=10, government="A"})
assert(not a.CivvisOrdersReady(10) and #a.CivvisFetchOrders(10) == 0)
a.await.turn, a.await.ticks, a.await.done = 10, 0, false
for i=1,10 do
    assert(not a.CivvisSettleTurn({}, 1, 10, function() error("stale fallback") end))
end
g.work = 517
g.response = "10\t0\t2\nunit\t131073\tMOVE_TO\t61\t19\nresearch\t\tTECH_ASTROLOGY\t\t\n"
g.frame()
assert(not a.CivvisOrdersReady(10))
g.frame()
assert(a.CivvisOrdersReady(10) == 2 and not b.CivvisOrdersReady(10))
local input = g.inputs[1].input
assert(input:match('^{"seat":1,"turn":10,"frame":0,"plan":"workshop:moonshot","format":"tsv","table":"moonshot:me,forward"}\n'))
assert(input:match('"kind":"seat".-"kind":"tiles".-"kind":"state".-\n$') and input:find("首都",1,true))
local rows = a.CivvisFetchOrders(10)
assert(rows[1].kind == "unit" and rows[1].subject == 131073 and rows[1].verb == "MOVE_TO")
assert(rows[1].seq == 0 and rows[1].x == 61 and rows[1].y == 19)
assert(rows[2].seq == 1 and rows[2].subject == nil and rows[2].run == "embedded-p1")

-- Yield by elapsed time. The same seat's next request contains only the
-- new receipt, map delta and combat frame, with its own sequence range.
assert(g.X.CivvisRivalsEngine == "ready", "computing alone does not confirm dispatch")
-- A watch does not itself issue a request. Only one of these two
-- pending entries has a follow-up, settled after the immediate receipt.
a.CivvisQueue.reset(10)
a.CivvisQueue.push(131073, {kind="unit", verb="ATTACK"})
a.CivvisQueue.watch(196608)
assert(a.CivvisQueue.pendingCount() == 2)
a.send("orders", {turn=10, frame=0, source="civvis", seen=2, applied=1, queued=2})
a.CivvisQueue.stats.applied = 1
a.CivvisQueue.report(10, "drained")
a.CivvisQueue.pending, a.CivvisQueue.order = {}, {}
a.CivvisQueue.count, a.CivvisQueue.watching = 0, 0
assert(g.X.CivvisRivalsEngine == "active")
local recorded = table.concat(g.log)
assert(recorded:find("CIVVIS_SOLO module "..string.rep("a",64).."\n",1,true))
assert(recorded:find("CIVVIS_SOLO decided seat=1 turn=10 frame=0 seen=2 applied=1 refused=0 queued=1\n",1,true))
assert(recorded:find("CIVVIS_SOLO queue seat=1 turn=10 queued=1 applied=1 refused=0 released=0\n",1,true))
assert(not recorded:find("moonshot") and not recorded:find("Dido") and not recorded:find("MOVE_TO"))
a.send("order", {turn=10, applied=true})
a.send("tiles_delta", {turn=10, frame=1})
a.send("state", {turn=10, frame=1, government="B"})
a.await.frame = 1
assert(not a.CivvisSettleTurn({}, 1, 10) and not a.await.done)
g.work, g.delay = 5, 0.007
g.response = "10\t1\t3\ngovernment\t\tA\t\t\ngovernment\t\tC\t\t\norder_verified\t65536\tunit:MOVE_TO\t1\t-1\n"
g.frame()
assert(not a.CivvisOrdersReady(10,1))
g.frame()
assert(not a.CivvisOrdersReady(10) and a.CivvisOrdersReady(10,1)==2)
rows = a.CivvisFetchOrders(10,1)
assert(rows[1].seq == 10000 and rows[1].verb == "C" and rows[2].y == -1)
assert(g.inputs[2].n == 2 and g.inputs[2].input:match('"kind":"order".-"kind":"state"'))
assert(not g.inputs[2].input:match("Dido"))
-- The dispatcher's own counts and the size of a tile update stay outside:
-- the planner never reads them and would keep them all game.
assert(not g.inputs[2].input:match('"kind":"orders') and not g.inputs[2].input:match('"kind":"tiles_delta"'))
first.close = "agent"
assert(not a.CivvisOrdersReady(10,1))
-- An empty production prompt can arrive after this very seat
-- already asked Mark to press the end-turn button.
local channel = a.CivvisSolo.channel
assert(channel.closing(10) and not channel.closing(11))
assert(not a.CivvisFrames.repairProduction({}, 1, 10))
a.send("state", {turn=10, frame=2})
g.frame()
assert(g.live() and #g.inputs == 2 and not a.CivvisOrdersReady(10,2))
a.send("order", {turn=10, receipt="delayed"})
g.open(2,10)
g.response, g.work = "10\t0\t0\n", 0
b.send("seat", {local_player=2})
b.send("state", {turn=10})
g.frame()
assert(b.CivvisOrdersReady(10) == 0 and not a.CivvisOrdersReady(10,1))
assert(g.inputs[3].n == 1 and g.inputs[3].input:match('workshop:forward') and not g.inputs[3].input:match("delayed"))
g.open(1,11)
g.response = "11\t0\t1\ngovernment\t\tC\t\t\n"
a.send("state", {turn=11})
g.frame()
assert(a.CivvisOrdersReady(11) == 0 and g.inputs[4].input:match("delayed") and g.inputs[4].n == 3)
a.send("state", {turn=11, terminal_snapshot=true})
g.frame()
assert(#g.inputs == 4 and g.live())
g.scheduler.shutdown()
assert(g.X.CivvisRivalsTactics == nil)
assert(not g.live() and not a.CivvisOrdersReady(11) and not g.X.CivvisSoloPlanner and not g.X.CivvisRivalsEngine)

-- Board exports from a core event can share a draw with advance().
-- An export from a controller poll after advance() already gets a
-- draw. Keep that distinction on a replan and under a scaled clock.
for _, scale in ipairs({1, 3}) do
    for _, poll in ipairs({false, true}) do
        local h = game()
        local agent = h.agent(1)
        h.X.CivvisTimeScale = scale
        assert(h.scheduler.start({1}))
        local open = h.open(1,4)
        for frame=0,1 do
            h.response, h.work = "4\t"..frame.."\t0\n", 2000
            local prior = h.ticks
            agent.send("state", {turn=4,frame=frame})
            if not poll then
                assert(h.scheduler.advance(open, scale/60))
                assert(h.ticks == prior and #h.inputs == frame, "planner ran on the board export frame")
                assert(not agent.CivvisOrdersReady(4,frame))
            end
            h.frame(scale/60)
            assert(h.ticks ~= prior and #h.inputs == frame + 1, "waited an extra draw")
            while not agent.CivvisOrdersReady(4,frame) do
                prior = h.ticks
                h.frame(scale/60)
                assert(h.live() and h.ticks > prior, "a later slice stopped")
            end
            assert(h.ticks == 2000*(frame+1))
        end
    end
end

-- A scaled UI clock should give the engine the same real-time allowance.
-- At 120 Hz and 3x speed the frame alone can exceed the slice target.
do
    local h = game()
    local agent = h.agent(1)
    h.X.CivvisTimeScale = 3
    assert(h.scheduler.start({1}))
    h.frame(0.025)
    h.open(1, 1)
    h.response, h.work = "1\t0\t0\n", 5000
    agent.send("state", {turn=1})
    for i = 1, 7 do h.frame(0.025) end
    assert(agent.CivvisOrdersReady(1) == 0 and h.live())
end

-- On macOS the UI clock stood still inside every planner callback. Even
-- the first batch can contain 120 ms of work before the next frame.
for _, scale in ipairs({1,3}) do
    local function time(h, sql)
        assert(sql:find("julianday('now')",1,true))
        return {{seconds=1700000000 + ((h.initialized or 0) + (h.ticks or 0))*0.00024}}
    end
    local h = game(nil, true, nil, time)
    h.X.CivvisTimeScale, h.setup = scale, 1771
    local one, two = h.agent(1), h.agent(2)
    assert(h.scheduler.start({1,2}))
    for i=1,6 do h.frame(scale/60) end
    h.open(1,4)
    for frame=0,1 do
        h.response, h.work = "4\t"..frame.."\t0\n", frame == 0 and 37500 or 1
        one.send("state", {turn=4,frame=frame})
        repeat
            local before = (h.initialized or 0) + (h.ticks or 0)
            h.frame(scale/60)
            assert(h.live() and h.initialized + (h.ticks or 0) - before <= 96, "long planner callback")
        until one.CivvisOrdersReady(4,frame)
        assert(one.CivvisSolo.channel.costly(4) == (frame == 1))
    end
    assert(h.initialized == 1771 and h.ticks == 37501 and #h.inputs == 2)
end

-- Missing, broken, frozen and backwards clocks leave the original caps
-- and must never turn a valid decision into a failed turn.
for _, query in ipairs({
    function() error("clock unavailable") end,
    function() return {} end,
    function() return {{seconds="no time"}} end,
    function() return {{seconds=42}} end,
    function(h) return {{seconds=1700000000 - (h.ticks or 0)}} end,
    function(h) if h.ticks then error("lost clock") end; return {{seconds=42}} end,
}) do
    local h = game(nil, nil, nil, query)
    local one = h.agent(1)
    assert(h.scheduler.start({1}))
    h.open(1,4)
    h.response, h.work = "4\t0\t0\n", 1600
    one.send("state", {turn=4})
    h.frame()
    assert(h.live() and h.ticks == 512)
    repeat h.frame(); assert(h.live()) until one.CivvisOrdersReady(4)
    assert(h.ticks == 1600 and #h.inputs == 1)
end

-- In game the clock may advance only between callbacks. Replay the
-- checkpoint counts of a late Culture turn and its two replans. Model
-- both render time added to the script and a refresh cap hiding its cost.
local function pace(fps, perTick, scale, capped, warm, report, loads, shift, pattern, wall, moving)
    local h = game(nil, nil, nil, wall and function(mock)
        return {{seconds=1700000000 + (mock.ticks or 0)*perTick}}
    end)
    local agent = h.agent(1)
    h.X.CivvisTimeScale = scale
    assert(h.scheduler.start({1}))
    local draw = 1 / fps
    if type(warm) == "table" then
        for _,dt in ipairs(warm) do h.frame(scale*dt) end
    else
        for i=1,4 do h.frame(scale/(warm or fps)) end
    end
    h.open(1,118)
    local dt, elapsed, longest, total = draw, 0, 0, 0
    local previous, carried, quiet, after = draw, 0, 0, 0
    local draws = 0
    if report=="fine" then h.delay = perTick*scale end
    for index, work in ipairs(loads or {93993, 160026, 82175}) do
        local frame = index-1
        h.response, h.work = "118\t"..frame.."\t0\n", work
        agent.send("state", {turn=118,frame=frame})
        if frame == 0 and type(warm) == "table" and warm.delivery then
            assert(h.scheduler.advance(h.X.CivvisSoloOpen, warm.delivery*scale))
            assert(not h.ticks and #h.inputs == 0)
            elapsed = elapsed + warm.delivery
            h.now = elapsed*scale
        end
        repeat
            local before = h.ticks or 0
            local shown = dt
            if report=="late" then
                shown, previous = previous, dt
            elseif report=="uneven" then
                -- The same two draws, reported as a long and a short frame.
                if carried==0 then
                    carried=math.min(0.029, dt*0.66)
                    shown=dt-carried
                else
                    shown, carried=dt+carried, 0
                end
            end
            h.frame(shown*scale, moving)
            assert(h.live(), "slow rendering starved the planner at "..fps.." Hz")
            local ticks = h.ticks-before
            assert(ticks <= 1536)
            if ticks==0 then quiet=quiet+1 end
            local spent = ticks*perTick
            longest = math.max(longest,spent)
            if shift and before >= shift.at then
                draw = 1/shift.fps
                if shift.again and before >= shift.again then draw = 1/shift.final end
                after = math.max(after,spent)
            elseif pattern then
                draw = pattern[1 + draws % #pattern]/fps
                draws = draws+1
            end
            dt = capped and math.max(draw,spent) or draw+spent
            elapsed = elapsed+dt
            h.now = elapsed*scale
        until agent.CivvisOrdersReady(118,frame) == 0
        total = total+work
        assert(h.ticks == total and #h.inputs == index)
    end
    return elapsed,longest,quiet,after
end
-- Scrolling an already responsive map leaves time for input on each
-- draw. Returning to rest immediately restores the planner's allowance.
for _, scale in ipairs({1, 3}) do
    for _, clock in ipairs({"wall", "ui", "slow", "frozen"}) do
        local h = game(nil, nil, nil, (clock=="wall" or clock=="slow") and function(mock)
            return {{seconds=100 + (mock.ticks or 0)*0.000125}}
        end)
        local a = h.agent(1)
        h.X.CivvisTimeScale = scale
        h.delay = clock=="ui" and scale*0.000125 or 0
        assert(h.scheduler.start({1}))
        local dt = scale*(clock=="slow" and 0.04 or 0.01)
        for i=1,6 do h.frame(dt) end
        local open = h.open(1,118)
        h.response, h.work = "118\t0\t0\n", 5000
        a.send("state", {turn=118,frame=0})
        local function take(moving)
            local start = h.ticks or 0
            h.scheduler.advance(open,dt,moving)
            return (h.ticks or 0) - start
        end
        local first = take(true)
        if first == 0 then first = take(true) end
        local still = take(false)
        if clock=="slow" then
            assert(first >= 192 and still >= 192, "a slow display lost its budget")
        elseif clock=="frozen" then
            assert(first==512, "a missing clock lost the checkpoint cap")
        else
            assert(first >= 60 and first <= 96, "camera movement: "..clock.." "..first)
            assert(still >= 128, "map at rest: "..clock.." "..still)
            assert(take(true) <= 96, "scroll again")
        end
        while not a.CivvisOrdersReady(118,0) do
            take(true)
            assert(h.live() and not open.close)
        end
        assert(h.ticks == h.work and #h.inputs == 1)
    end
end

for _, scale in ipairs({1,3}) do
    local elapsed, slice = pace(30,0.00004,scale,false)
    assert(elapsed < 36 and slice < 0.026)
    elapsed, slice = pace(24,0.00008,scale,false)
    assert(elapsed < 80 and slice < 0.043)
    elapsed, slice = pace(24,0.00008,scale,true)
    assert(elapsed < 30 and slice < 0.072)
    elapsed, slice = pace(15,0.00008,scale,false)
    assert(elapsed < 110 and slice < 0.043)
end

-- A live wall clock also needs to leave enough of each slow frame
-- for a large decision, even if rendering slows after the idle frames.
for _, scale in ipairs({1,3}) do
    local elapsed, slice = pace(60,0.00024,scale,true,60,nil,{24000},nil,nil,true)
    assert(elapsed < 8 and slice < 0.024)
    elapsed, slice = pace(15,0.00008,scale,false,60,"late",nil,nil,nil,true)
    assert(elapsed < 110 and slice < 0.04)
    elapsed, slice = pace(3,0.00008,scale,false,60,"uneven",{12000,8000,4000},nil,nil,true)
    assert(elapsed < 35 and slice < 0.04)
    -- A large attack on a display drawing only 3.5 times a second used
    -- to run out of the two minutes before the first orders arrived.
    elapsed, slice = pace(3.5,0.00008,scale,false,60,"late",{180000},nil,nil,true)
    assert(elapsed < 118 and slice < 0.047)
    -- At 200 ms per draw, the attack and two replans used to time
    -- out on the last one, even with a working wall clock.
    elapsed, slice = pace(5,0.00008,scale,false,60,"late",{108100,70500,56400},nil,nil,true)
    assert(elapsed < 118 and slice < 0.042)
    -- Leave a moving map alone, and ignore isolated pairs of slow frames.
    elapsed, slice = pace(5,0.00008,scale,false,60,"late",{180000},nil,nil,true,true)
    assert(slice < 0.04)
    elapsed, slice = pace(3.5,0.00008,scale,false,60,"late",{90000},nil,nil,true,true)
    assert(slice < 0.04)
    elapsed, slice = pace(6,0.00008,scale,false,60,"late",{90000},nil,{0.7,1.4,1.4,0.5},true)
    assert(slice < 0.04)
    -- On a PC with 4 GB a draw takes about 30 ms. A still map lets the
    -- planner work for two of them, at most 60 ms. A moving one does not.
    local panned, short = pace(33,0.00015,scale,false,33,nil,{24000},nil,nil,true,true)
    local rested, long = pace(33,0.00015,scale,false,33,nil,{24000},nil,nil,true)
    assert(short < 0.041 and long > 0.055 and long < 0.066, short.." "..long)
    assert(rested < panned*0.85, rested.." "..panned)
    elapsed, slice = pace(12,0.00015,scale,false,12,nil,{24000},nil,nil,true)
    assert(elapsed < 10 and slice > 0.055 and slice < 0.066, elapsed.." "..slice)
    -- A display that keeps up is left alone.
    elapsed, slice = pace(60,0.00015,scale,false,60,nil,{24000},nil,nil,true)
    assert(slice < 0.024, slice)
    -- On Huge, seat 4 took 1.3 s of planner time over 39 s, with
    -- 132 batches at the minimum. Replay the first uneven draws.
    local draws = {1.75,0.69,0.46,0.48,0.41,0.42,0.50,0.42,0.69,0.36,1.75,1.44}
    elapsed, slice = pace(10,0.00004,scale,false,60,nil,{34198},nil,draws,true)
    assert(elapsed < 7 and slice < 0.039, "charged a slow draw to the planner")
    elapsed, slice = pace(12,0.00008,scale,false,60,"late",nil,nil,nil,true)
    assert(elapsed < 100 and slice < 0.04)
end

-- Keep scrolling across a large board, including the replans. A
-- sustained drag must not spend the whole turn on short batches.
for _, scale in ipairs({1,3}) do
    local elapsed = pace(60,0.00012,scale,false,60,"late",nil,nil,nil,true,true)
    assert(elapsed < 90, "continuous drag starved a big seat")
    elapsed = pace(30,0.00008,scale,false,60,"late",nil,nil,nil,true,true)
    assert(elapsed < 65, "slow frames while dragging")
end

-- The camera was drawing at 60 Hz before the seat opened. A change
-- during a decision must not spend the two-minute limit on tiny batches.
for _, scale in ipairs({1,3}) do
    local elapsed, slice, quiet = pace(24,0.00006,scale,false,60)
    assert(elapsed < 65 and slice < 0.04 and quiet==5)
    elapsed, slice, quiet = pace(12,0.00008,scale,false,60,"late")
    assert(elapsed < 110 and slice < 0.05 and quiet==5)
    elapsed, slice, quiet = pace(30,0.00004,scale,false,60,"uneven")
    assert(elapsed < 45 and slice < 0.04 and quiet==5)
    -- A clock that advances inside each callback needs no quiet frames.
    elapsed, slice, quiet = pace(24,0.00008,scale,false,60,"fine")
    assert(elapsed < 80 and slice < 0.025 and quiet==0)
end

-- At six frames per second the drawing alone takes 167 ms. With a
-- 100 ms ceiling on a measured draw the planner charges itself 67 ms
-- even for a tiny batch, so 24,000 checkpoints take over a minute.
for _, scale in ipairs({1,3}) do
    local loads = {12000, 8000, 4000}
    local elapsed, slice = pace(6,0.00008,scale,false,60,"late",loads)
    assert(elapsed < 20 and slice < 0.05)
    elapsed, slice = pace(3,0.00008,scale,false,60,"uneven",loads)
    assert(elapsed < 35 and slice < 0.05)
    -- The refresh cap hides the cost of the script. The batch must
    -- not keep growing to 1,536 checkpoints on this timing alone.
    elapsed, slice = pace(2,0.00008,scale,true,60,nil,loads)
    assert(elapsed < 55 and slice <= 512*0.00008)
end

-- Redraw time can change again in the middle of the same decision.
-- At the minimum batch size the remaining work used to time out.
-- When rendering recovers, a stale allowance instead hides long scripts.
for _, scale in ipairs({1,3}) do
    local elapsed, slice, quiet = pace(12,0.00008,scale,false,60,"late",{36000},{at=4500,fps=4})
    assert(elapsed < 40 and slice < 0.05 and quiet == 10)
    local recovered, _, samples, after = pace(5,0.00024,scale,false,60,"late",{16000},{at=4500,fps=30})
    assert(recovered < 17 and after < 0.055 and samples == 10)
    -- Individual frames can alternate above and below the old draw
    -- even when the pair is faster. Check both kinds of frame report.
    recovered, _, samples, after = pace(12,0.00024,scale,false,60,"uneven",{18000},{at=4500,fps=30})
    assert(recovered < 14 and after < 0.055 and samples == 10)
    -- A stable but expensive script can already be at the minimum
    -- batch. A small budget overrun alone should not cost five more frames.
    elapsed, slice, quiet = pace(6,0.0006,scale,false,60,"late",{12000})
    assert(quiet == 5)
end

-- The board itself can take several frames to arrive. At 6 Hz a
-- 9,000-checkpoint decision took 7.22 s, including five more quiet
-- frames to measure a draw we had just seen.
for _, scale in ipairs({1,3}) do
    local d = 1/6
    local warm = {0.5, 0.5, d, d, d, d}
    local elapsed, slice, quiet = pace(6,0.00008,scale,false,warm,"late",{9000})
    assert(elapsed < 5 and slice < 0.043 and quiet == 0)
    -- Regular uneven reports count. Two pairs with the same average
    -- but very different frames can just be a couple of stalls.
    local long, short = d+0.029, d-0.029
    elapsed, slice, quiet = pace(6,0.00008,scale,false,{d,d,long,short,long,short},"uneven",{9000})
    assert(elapsed < 5 and slice < 0.043 and quiet == 0)
    for _,frames in ipairs({{d,d,d,d,d}, {d,d,d,d,d,0.5}, {d,d,long,short,short,long}}) do
        elapsed, slice, quiet = pace(6,0.00008,scale,false,frames,"late",{9000})
        assert(elapsed < 8 and slice < 0.043 and quiet == 5)
    end
    -- A fresh pair faster than that history must discard it. An
    -- advancing clock must still stop at its in-frame deadline.
    elapsed, slice, quiet = pace(30,0.00008,scale,false,warm,"late",{9000})
    assert(elapsed < 1.3 and quiet == 0)
    elapsed, slice, quiet = pace(6,0.00008,scale,false,warm,"fine",{9000})
    assert(elapsed < 6 and slice < 0.025 and quiet == 0)
    -- The idle estimate costs neither of the checks inside a decision.
    -- Otherwise a second slowdown still hits the two-minute timeout.
    for _,report in ipairs({"late","uneven"}) do
        elapsed, slice, quiet = pace(6,0.00008,scale,false,warm,report,{36000},
            {at=4200,fps=25,again=13000,final=3})
        assert(elapsed < 36 and slice < 0.05 and quiet == 10)
    end
end

-- The last four quiet draws can all be quicker than the next one.
-- A 222 ms estimate at 4 Hz left only 8 ms for work each frame.
-- The same 50,000 checkpoints timed out with both frame reports.
for _, scale in ipairs({1,3}) do
    local warm = {0.25,0.25,0.230,0.230,0.214,0.214}
    for _, report in ipairs({"late","uneven"}) do
        local elapsed, slice, quiet = pace(4,0.00008,scale,false,warm,report,{50000})
        assert(elapsed < 80 and slice < 0.043 and quiet == 0)
    end
    -- A board delivered before advance gets one extra draw. Delivery
    -- confirms the rebound, even though planning starts a draw later.
    warm.delivery = 0.25
    for _, report in ipairs({"late","uneven"}) do
        local elapsed, slice, quiet = pace(4,0.00008,scale,false,warm,report,{50000})
        assert(elapsed < 80 and slice < 0.043 and quiet == 0, "lost the draw measured before delivery")
    end
    -- A small uptick has not reached the slower pair. Take a fresh sample.
    warm.delivery = 0.222
    local _, _, checks = pace(4,0.00008,scale,false,warm,"late",{9000})
    assert(checks == 5)
    warm.delivery = nil
    local _, slice, quiet = pace(4,0.00008,scale,false,warm,"fine",{50000})
    assert(slice < 0.025 and quiet == 0)
    -- Here the mean was right. Raising it on a late report of an
    -- expensive first script stretches later slices past 43 ms.
    local _, _, _, after = pace(4.5,0.00025,scale,false,warm,"late",{8500},{at=4500,fps=4.5})
    assert(after > 0 and after <= 0.036)
end

-- At 4 Hz the faster of two quiet pairs can be 50 ms too quick.
-- Both reports used to run out of time on the same 36,000 checkpoints.
for _, scale in ipairs({1,3}) do
    local patterns = {late={0.8,1.2,1,1.2,1,0.8}, uneven={0.8,0.8,1,1.2,1.2,1}}
    for _, report in ipairs({"late","uneven"}) do
        local pattern = patterns[report]
        local elapsed, slice, quiet = pace(4,0.00008,scale,false,60,report,{36000},nil,pattern)
        assert(elapsed < 65 and slice < 0.043 and quiet == 10)
        -- With no checks left, the smaller cap protects a sudden recovery.
        local _, _, samples, after = pace(4,0.00008,scale,false,60,report,{12000},
            {at=4500,fps=30},pattern)
        assert(samples == 10 and after > 0 and after < 0.026)
    end
    local _, slice, quiet = pace(4,0.00008,scale,false,60,"fine",{9000},nil,patterns.late)
    assert(slice < 0.025 and quiet == 0)
end

-- Gradually varying redraws can give two consistently fast pairs even
-- when most frames in the cycle take much longer. This used to time out.
for _, scale in ipairs({1,3}) do
    local cycle = {}
    for _, factor in ipairs({1.2,1.1,1,0.9,0.8,0.8,0.9,1,1.1,1.2}) do
        for i=1,4 do cycle[#cycle+1] = factor end
    end
    local warm = {0.4,0.4,0.4,0.4,0.4,0.4}
    local elapsed, slice, quiet = pace(3,0.00008,scale,false,warm,"late",{36000},nil,cycle)
    assert(elapsed < 110 and slice < 0.043 and quiet == 10)
    -- A real speedup with expensive work has no cheap pair. Applying
    -- the correction here would raise the post-change peak past 68 ms.
    local d = 1/3
    local _, _, samples, after = pace(3,0.0003,scale,false,{d,d,d,d,d,d},"late",{13000},
        {at=3000,fps=4})
    assert(samples == 5 and after > 0 and after < 0.058)
end

-- One delayed frame before the handoff cannot hide a slow slice.
do
    local h = game()
    local agent = h.agent(1)
    assert(h.scheduler.start({1}))
    h.frame(1/60); h.frame(1/60); h.frame(0.5)
    h.open(1,1)
    h.work = 5000
    agent.send("state", {turn=1})
    h.frame(0.05)
    local first = h.ticks
    h.frame(0.05)
    assert(h.ticks-first < first and h.live())
end

-- A round is a long wait when all seats together think for long. The count
-- covers every look at one turn and starts again with the next. Loading
-- may yield exactly at a slice boundary or finish partway through one.
for _, setup in ipairs({0,512,1771}) do
    local h = game(nil, true)
    h.setup = setup
    local one, two = h.agent(1), h.agent(2)
    assert(h.scheduler.start({1,2}))
    local port = one.CivvisSolo.channel
    local function look(turn, frame, work)
        if frame == 0 then h.open(1,turn) end
        h.response, h.work = turn.."\t"..frame.."\t0\n", work
        one.send("state", {turn=turn,frame=frame})
        if setup > 0 and turn == 4 and frame == 0 then
            h.frame()
            assert(h.initialized == 512 and not h.ticks and h.live())
        end
        repeat h.frame() until one.CivvisOrdersReady(turn,frame)
        return port.costly(turn)
    end
    assert(not look(4,0,30000) and not look(4,1,7500) and look(4,2,1))
    assert((h.initialized or 0) == setup and h.ticks == 37501)
    assert(not two.CivvisSolo.channel.costly(4) and not port.costly(5))
    assert(look(5,0,37501) and not port.costly(4))
    assert(not look(6,0,37500) and h.live())
end
do
    local h = game(nil, 1)
    local only = h.agent(1)
    assert(h.scheduler.start({1}))
    h.open(1,4)
    h.response, h.work = "4\t0\t0\n", 75000
    only.send("state", {turn=4})
    repeat h.frame() until only.CivvisOrdersReady(4)
    assert(not only.CivvisSolo.channel.costly(4) and h.live())
end

-- A long copy can span draws without using up the last Quick Turns look.
for _, source in ipairs({"UI", "DB", "frozen"}) do
    local wall = 100
    local h = game(nil, true, nil, function() return {{seconds=wall}} end)
    local one = h.agent(1)
    assert(h.scheduler.start({1}))
    h.open(1,4)
    local copies = 0
    h.copy = function(tick)
        for i=1,37 do
            copies = i
            if source == "DB" then wall = wall + 0.05 end
            if source == "UI" then h.now = h.now + 0.05 end
            tick(true)
        end
    end
    h.response, h.work = "4\t0\t0\n", 75000
    one.send("state", {turn=4})
    h.frame()
    if source == "frozen" then
        assert(copies == 37 and h.ticks == 512)
    else
        assert(copies == 1 and not h.ticks)
    end
    repeat h.frame() until one.CivvisOrdersReady(4)
    assert(copies == 37 and h.ticks == 75000 and h.live())
    assert(not one.CivvisSolo.channel.costly(4))
    h.copy, h.response, h.work = nil, "4\t1\t0\n", 1
    one.send("state", {turn=4,frame=1})
    repeat h.frame() until one.CivvisOrdersReady(4,1)
    assert(one.CivvisSolo.channel.costly(4))
end

-- One line a turn says where its seconds went, by the wall clock however fast
-- the UI's runs. A slice is paid for in the frame after it, so that frame counts
-- as thinking. The next seat's first frame still belongs to the turn before.
do
    local h = game()
    local one, two = h.agent(1), h.agent(2)
    assert(h.scheduler.start({1,2}))
    h.X.CivvisTimeScale = 2
    local function frames(...)
        for _, dt in ipairs({...}) do h.frame(dt*2) end
    end
    local function lines()
        local list = {}
        for line in table.concat(h.log):gmatch("CIVVIS_SOLO time ([^\n]+)") do list[#list+1] = line end
        return list
    end
    frames(8)
    local open = h.open(1,9)
    frames(4, 0.25, 0.5)
    h.response, h.work = "9\t0\t0\n", 300
    one.send("state", {turn=9})
    frames(1, 0.0625, 0.125)
    h.response, h.work = "9\t1\t0\n", 0
    one.send("state", {turn=9,frame=1})
    frames(0.25, 0.03125, 0.5, 0.75)
    open.close = "agent"
    frames(2, 1, 1)
    assert(#lines() == 0)
    h.open(2,9)
    frames(3)
    assert(lines()[1] == "seat=1 turn=9 looks=2 board=1.750 thinking=0.094 orders=0.375 last=3.250 closing=5.000 frames=13 work=300",
        lines()[1])
    -- A turn with no board has no engine work, and leaves its own line too.
    frames(0.5)
    h.X.CivvisSoloOpen = nil
    frames(0.25, 1, 1)
    assert(#lines() == 2 and h.live())
    assert(lines()[2] == "seat=2 turn=9 looks=0 board=0.750 thinking=0.000 orders=0.000 last=0.000 closing=0.000 frames=2 work=0",
        lines()[2])
    assert(two.CivvisSolo.channel.live())
end

-- The same amount of work above the limit preserves every look on
-- default settings and on saves from before the checkbox existed.
for _, case in ipairs({{}, {false}, {0}, {true, true}, {1, true}}) do
    local h = game(nil, case[1])
    local only = h.agent(1)
    assert(h.scheduler.start({1}))
    h.open(1,4)
    h.response, h.work = "4\t0\t0\n", 75001
    only.send("state", {turn=4})
    repeat h.frame() until only.CivvisOrdersReady(4)
    assert(only.CivvisSolo.channel.costly(4) == (case[2] == true) and h.live())
    local tactics = h.X.CivvisRivalsTactics
    assert(tactics.competition == false and tactics.quick == only.CivvisSolo.channel.costly(4))
    for field in pairs(tactics) do assert(field == "competition" or field == "quick") end
end

-- Two things end the engine for everybody immediately: a controller that
-- answers for another seat, and two minutes without a first decision.
-- The original human-slot handoff still gets to complete this turn.
for _, failure in ipairs({"time limit", "wrong seat"}) do
    local h = game()
    local agent = h.agent(1)
    assert(h.scheduler.start({1}, ",2,") and h.X.CivvisAiFixRest == ",2,")
    local open = h.open(1,2)
    h.response, h.work = "2\t0\t0\n", 1e6
    agent.send("seat", {local_player=failure == "wrong seat" and 4 or 1, secret="Dido"})
    if failure == "time limit" then
        agent.send("state", {turn=2})
        for i = 1, 60 do
            -- The first frame after a night asleep is one frame.
            h.frame(i == 20 and 30000 or 2.5)
            assert(h.live() and not open.close, i)
        end
        h.frame(2.5)
    end
    h.turn(1, 3) -- the next unmarked turn must not revive a stopped engine
    assert(not h.live() and not agent.CivvisSolo.channel.live())
    assert(open.close == "planner" and not h.X.CivvisAiFixRest, failure)
    assert(not agent.CivvisOrdersReady(2) and not table.concat(h.log):match("Dido"))
    assert(h.X.CivvisRivalsEngine == failure, h.X.CivvisRivalsEngine)
    assert(h.X.CivvisRivalsTactics == nil)
    h.scheduler.shutdown()
    assert(not h.X.CivvisSoloPlanner and not h.X.CivvisRivalsEngine)
end

-- Everything else that goes wrong in a rival's turn is that rival's alone:
-- malformed, stale, failed and late decisions, refused as a whole. The others
-- play on, and it comes back on its next turn with a new engine and the board
-- of a loaded game: who it is, the whole map and what stands on it.
for _, failure in ipairs({"error", "duplicate", "stale", "bad row", "truncated", "late", "idle", "watchdog", "replan", "slow", "flood", "gone"}) do
    local h = game()
    local X = h.X
    h.again = true
    local agent, other = h.agent(1), h.agent(2)
    local port = agent.CivvisSolo.channel
    assert(h.scheduler.start({1,2}, ",3,") and X.CivvisAiFixRest == ",3,")
    local function rests() return X.CivvisAiFixRest:find(",1,",1,true) ~= nil end
    -- What the seat hears in turn `turn`, up to the board.
    local function board(turn)
        agent.send("tiles", {turn=turn, of="Dido"})
        agent.send("state", {turn=turn})
        h.response, h.work = turn.."\t0\t1\nunit\t1\tMOVE_TO\t2\t4\n", 1
    end
    local function trouble(turn)
        h.turn(nil, turn)
        local open = h.open(1,turn)
        if failure == "idle" then
            for i = 1, 20 do h.frame(2.5); assert(not open.close) end
            h.frame(2.5)
            return open
        elseif failure == "watchdog" then
            h.frame()
            open.close = "timeout" -- CivvisSoloMark.lua, then:
            h.scheduler.timeout()
            return open
        elseif failure == "flood" then
            local line = string.rep("x", 2^20)
            for i = 1, 24 do agent.send("order", {turn=turn, text=line}) end
            return open
        end
        board(turn)
        if failure == "replan" or failure == "slow" then
            -- Windows v13, t91: the opening and first follow-up were
            -- dispatched before the next look ran out of thinking time.
            -- On t100 the first look ran long after six good rounds.
            local decisions = failure == "slow" and 0 or 2
            for frame = 0, decisions - 1 do
                h.response = turn.."\t"..frame.."\t0\n"
                h.frame(0)
                assert(agent.CivvisOrdersReady(turn, frame) == 0)
                agent.send("orders", {turn=turn, frame=frame, source="civvis"})
                agent.send("state", {turn=turn, frame=frame+1})
            end
            h.work = 1e6
            for i = 1, 60 do h.frame(2); assert(not open.close) end
            h.frame(2)
            return open
        end
        if failure == "error" then h.fail = true end
        if failure == "stale" then h.response = (turn-1).."\t0\t0\n" end
        if failure == "bad row" then h.response = turn.."\t0\t1\nunit\t1\tMOVE_TO\t2.5\t4\n" end
        if failure == "truncated" then h.response = turn.."\t0\t1\n" end
        if failure == "duplicate" then agent.send("state", {turn=turn}) end
        if failure == "late" then
            local decide = h.response
            h.work = 1e6
            h.frame()
            open.close = "agent"
        elseif failure == "gone" then
            h.work = 1e6
            h.frame()
            X.CivvisSoloOpen = nil
        end
        h.frame()
        h.fail = nil
        return open
    end
    agent.send("seat", {local_player=1, leader="Dido"})
    h.turn(nil, 1)
    h.open(1,1)
    board(1)
    h.frame()
    assert(agent.CivvisOrdersReady(1) == 1 and h.starts[1] == 1 and not port.whole())
    agent.send("orders", {turn=1, frame=0, source="civvis"})
    assert(X.CivvisRivalsEngine == "active" and not rests() and not h.scheduler.rests(1))

    local open = trouble(2)
    assert(h.live() and X.CivvisRivalsEngine == "missed turn", failure)
    assert(open.close == (failure == "watchdog" and "timeout" or failure == "late" and "agent" or "planner") or failure == "gone")
    assert(rests() and X.CivvisAiFixRest:find(",3,",1,true) and h.scheduler.rests(1))
    -- Its script does nothing more in this turn, and what it still says is no
    -- second failure.
    assert(not port.live() and not agent.CivvisSolo.channel.live() and not agent.CivvisOrdersReady(2))
    agent.send("state", {turn=2, frame=1})
    assert(table.concat(h.log):match("CIVVIS_SOLO embedded [%a ]+ seat=1 turn=2 again=3\n"))

    -- The other rival's turn is none of its business.
    h.turn(nil, 2)
    h.open(2,2)
    other.send("seat", {local_player=2})
    other.send("state", {turn=2})
    h.response, h.work = "2\t0\t0\n", 0
    h.frame()
    assert(other.CivvisOrdersReady(2) == 0 and other.CivvisSolo.channel.live() and h.starts[2] == 1 and rests())
    other.send("orders", {turn=2, frame=0, source="civvis"})
    assert(X.CivvisRivalsEngine == "missed turn", "another seat's receipt is not its own")

    h.turn(nil, 3)
    assert(not rests() and not h.scheduler.rests(1) and X.CivvisAiFixRest == ",3,")
    h.open(1,3)
    assert(port.live() and port.whole(), "it asks for the whole map")
    local asked = #h.inputs
    board(3)
    assert(not port.whole())
    h.frame()
    assert(agent.CivvisOrdersReady(3) == 1 and h.starts[1] == 2 and #h.inputs == asked + 1)
    local input = h.inputs[#h.inputs]
    assert(input.n == 1 and input.input:match('^{[^\n]+"plan":"workshop:moonshot"[^\n]+}\n[^\n]*"kind":"seat"[^\n]*\n'
        ..'[^\n]*"kind":"tiles"[^\n]*\n[^\n]*"kind":"state"[^\n]*\n$'), "nothing of the turn that failed")
    agent.send("orders", {turn=3, frame=0, source="civvis"})
    assert(X.CivvisRivalsEngine == "active")

    -- Again: this time the game has it for longer, but no more than it.
    trouble(4)
    local said = #h.log
    for turn = 5, 11 do
        h.turn(nil, turn)
        assert(h.scheduler.rests(1) and rests() and not port.live() and not h.scheduler.rests(2), turn)
        h.turn(1, turn) -- it opens as the computer it is
        assert(rests() and X.CivvisAiFixRest == ",3,1,", X.CivvisAiFixRest)
    end
    assert(#h.log == said, "a rest is said once")
    h.turn(nil, 12)
    assert(not h.scheduler.rests(1) and not rests() and h.live())
    local waited = failure == "idle" or failure == "watchdog" or failure == "replan" or failure == "slow"
    trouble(12)
    if waited then
        -- Three waits of most of a minute, one soon after the other.
        assert(not h.live() and not X.CivvisAiFixRest and X.CivvisRivalsEngine == "time limit")
    else
        h.turn(nil, 38)
        assert(h.live() and h.scheduler.rests(1))
        h.turn(nil, 39)
        assert(not h.scheduler.rests(1))
        local function play(first, last)
            for turn = first, last do
                h.turn(nil, turn)
                h.open(1, turn)
                board(turn)
                h.frame()
                assert(agent.CivvisOrdersReady(turn) == 1)
                agent.send("orders", {turn=turn, frame=0, source="civvis"})
            end
        end
        -- Turn 39 itself is the first good turn. Ten reset the delay.
        play(39, 48)
        trouble(49)
        h.turn(nil, 50)
        assert(h.live() and not h.scheduler.rests(1), "ten good turns")
        -- Nine good turns still count the next failure as the second.
        play(50, 58)
        trouble(59)
        h.turn(nil, 66)
        assert(h.scheduler.rests(1), "only nine good turns")
        h.turn(nil, 67)
        assert(h.live() and not h.scheduler.rests(1))
    end
    assert(not table.concat(h.log):match("Dido") and not table.concat(h.log):match("private"))
    h.scheduler.shutdown()
    assert(not X.CivvisSoloPlanner and not X.CivvisRivalsEngine)
end

-- Waits far apart are no slow computer.
do
    local h = game()
    h.again = true
    local agent = h.agent(1)
    assert(h.scheduler.start({1}, ","))
    for _, turn in ipairs({50, 80, 110, 140}) do
        -- Loaded in the middle of a game: this turn began before the engine did.
        if turn > 50 then h.turn(nil, turn) end
        local open = h.open(1, turn)
        for _ = 1, 22 do h.frame(2) end
        assert(open.close == "planner" and h.live() and h.scheduler.rests(1))
        assert(table.concat(h.log):match("time limit seat=1 turn="..turn.." again="..(turn + 1).."\n"))
        h.turn(nil, turn + 1)
        assert(not h.scheduler.rests(1))
    end
    h.scheduler.shutdown()
end

-- A rival that speaks out of its turn fails alone. The one whose turn it is
-- still gets its answer, and its turn stays open.
do
    local h = game()
    local one, two = h.agent(1), h.agent(2)
    assert(h.scheduler.start({1,2}, ","))
    h.turn(nil, 2)
    local open = h.open(2,2)
    two.send("state", {turn=2})
    h.response, h.work = "2\t0\t0\n", 3000
    h.frame()
    assert(not two.CivvisOrdersReady(2))
    one.send("state", {turn=2})
    assert(h.scheduler.rests(1) and not h.scheduler.rests(2) and h.live())
    for _ = 1, 100 do h.frame() end
    assert(two.CivvisOrdersReady(2) == 0 and not open.close and not one.CivvisOrdersReady(2))
    h.scheduler.shutdown()
end

-- Before the engine has started there is nobody to fail alone.
do
    local h = game()
    local agent = h.agent(1)
    agent.send("state", {turn=1})
    assert(not h.live() and h.X.CivvisRivalsEngine == "unexpected board")
    assert(not h.scheduler.start({1}, ","))
    h.scheduler.shutdown()
end

-- Long wartime unit movement, combat playback and multi-frame board exports
-- keep the seat alive past 40 s of non-thinking wall time, whereas periodic
-- heartbeats or a frozen mid-combat pause still hit the 40 s idle cutoff and
-- continuous non-closing events still hit the 300 s execution ceiling.
do
    local h = game()
    local agent = h.agent(1)
    assert(h.scheduler.start({1}, ","))
    local open = h.open(1, 15)
    agent.send("seat", {local_player=1})
    -- 30 s of multi-frame map reading before the first state arrives.
    for _ = 1, 6 do
        h.scheduler.noteActivity(open)
        for _ = 1, 3 do h.frame(2.0) end
        assert(h.live() and not open.close)
    end
    agent.send("tiles", {turn=15})
    agent.send("state", {turn=15, frame=0})
    h.response, h.work = "15\t0\t1\nunit\t1\tATTACK\t3\t4\n", 10
    h.frame(0.02)
    assert(agent.CivvisOrdersReady(15, 0) == 1)
    agent.send("orders", {turn=15, frame=0, source="civvis", seen=1, applied=1, queued=1})
    -- 96 s of sequential order queue / combat animation playback (well past 40 s),
    -- interspersed with unread heartbeat probes that must not reset idle on their own.
    for step = 1, 16 do
        if step % 2 == 0 then
            agent.send("orders_queue", {turn=15, queued=16 - step, applied=step, refused=0})
        else
            h.scheduler.noteActivity(open)
        end
        for _ = 1, 3 do
            agent.send("pulse_tick", {turn=15})
            agent.send("stall_probe", {turn=15})
            h.frame(2.0)
        end
        assert(h.live() and not open.close and not h.scheduler.rests(1), "wartime playback timed out at step "..step)
    end
    -- Replan frame 1 lands cleanly after >120 s of playback + reading.
    agent.send("state", {turn=15, frame=1})
    h.response, h.work = "15\t1\t0\n", 5
    h.frame(0.02)
    assert(agent.CivvisOrdersReady(15, 1) == 0 and h.live() and h.X.CivvisRivalsEngine == "active")
    open.close = "agent"
    h.frame(0.02)

    -- A turn where combat starts once and then freezes silent (while heartbeats continue)
    -- must still fail after 40 s of silence.
    h.turn(nil, 16)
    local frozen = h.open(1, 16)
    h.scheduler.noteActivity(frozen)
    h.frame(2.0)
    for _ = 1, 20 do
        agent.send("pulse_tick", {turn=16})
        agent.send("stall_probe", {turn=16})
        h.frame(2.0)
        assert(not frozen.close)
    end
    h.frame(2.0)
    assert(frozen.close == "planner" and h.scheduler.rests(1))

    -- Even continuous progress events cannot hold a single turn past 300 s of execution.
    h.turn(nil, 17)
    local endless = h.open(1, 17)
    for i = 1, 151 do
        h.scheduler.noteActivity(endless)
        h.frame(2.0)
        if i <= 150 then assert(not endless.close, "stopped early at "..i) end
    end
    assert(endless.close == "planner" and h.scheduler.rests(1))
    h.scheduler.shutdown()
end
print("solo_embedded_test: ok")
