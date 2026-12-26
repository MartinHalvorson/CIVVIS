-- The in-process decision path, with the actual agent's emitter, polling
-- loop and order reads. Run under lua5.1 from the checkout.
local here = arg[0]:match("(.*)/[^/]*$") or "."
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

local function game(mode, quick)
    local h = {loaded=0, starts={}, inputs={}, log={}, now=0}
    local X = {CivvisSoloPlanner="old"}
    function X.CivvisSoloClose(seat, why)
        assert(X.CivvisSoloOpen.seat == seat)
        X.CivvisSoloOpen.close = why
    end
    function X.CivvisRivalsAgent(seat)
        if mode == "unknown" then return "unknown" end
        return seat == 1 and "moonshot" or "forward", seat == 1
    end
    local env = {
        ExposedMembers=X, CivvisControlConfig={RequireHarness=true, SoloDeploymentLanes={moonshot="science",forward="civvis"}},
        GameConfiguration={
            IsAnyMultiplayer=function() return mode == "multiplayer" end,
            GetValue=function(key)
                if key == "CIVVIS_QUICK_TURNS" then return quick end
                return mode
            end,
        },
        UI={GetElapsedTime=function() return h.now end},
        Automation={Log=function(s) table.insert(h.log, s) end},
        CivvisSoloLive=function() return mode == "app" end,
    }
    if mode == "no_threads" then env.coroutine = false end
    function env.include(name)
        assert(name == "CivvisPlanner")
        if mode == "missing" then error("missing") end
        h.loaded = h.loaded + 1
        env.CivvisPlanner = {version=mode == "old" and 0 or 1, module=string.rep("a",64)}
        function env.CivvisPlanner.new(seat)
            assert(not h.starts[seat])
            h.starts[seat] = true
            local n = 0
            return {decide=function(_, input, tick)
                n = n + 1
                table.insert(h.inputs, {seat=seat, n=n, input=input})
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
        X.CivvisSoloOpen = {seat=seat, turn=turn}
        return X.CivvisSoloOpen
    end
    function h.frame(dt)
        h.scheduler.advance(X.CivvisSoloOpen, dt or 0.03)
    end
    return h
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
for _, mode in ipairs({"app", "multiplayer", "firaxis", "missing", "old", "no_threads"}) do
    local g = game(mode)
    assert(not g.scheduler and not g.X.CivvisSoloPlanner and g.live() == (mode == "app"), mode)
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
assert(input:match('^{"seat":1,"turn":10,"frame":0,"plan":"workshop:moonshot","format":"tsv"}\n'))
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
assert(not g.live() and not a.CivvisOrdersReady(11) and not g.X.CivvisSoloPlanner and not g.X.CivvisRivalsEngine)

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

-- In game the clock may advance only between callbacks. Replay the
-- checkpoint counts of a late Culture turn and its two replans. Model
-- both render time added to the script and a refresh cap hiding its cost.
local function pace(fps, perTick, scale, capped)
    local h = game()
    local agent = h.agent(1)
    h.X.CivvisTimeScale = scale
    assert(h.scheduler.start({1}))
    local draw = 1 / fps
    for i=1,4 do h.frame(draw*scale) end
    h.open(1,118)
    local dt, elapsed, longest, total = draw, 0, 0, 0
    for index, work in ipairs({93993, 160026, 82175}) do
        local frame = index-1
        h.response, h.work = "118\t"..frame.."\t0\n", work
        agent.send("state", {turn=118,frame=frame})
        repeat
            local before = h.ticks or 0
            h.frame(dt*scale)
            assert(h.live(), "slow rendering starved the planner at "..fps.." Hz")
            local ticks = h.ticks-before
            assert(ticks <= 1536)
            local spent = ticks*perTick
            longest = math.max(longest,spent)
            dt = capped and math.max(draw,spent) or draw+spent
            elapsed = elapsed+dt
            h.now = elapsed*scale
        until agent.CivvisOrdersReady(118,frame) == 0
        total = total+work
        assert(h.ticks == total and #h.inputs == index)
    end
    return elapsed,longest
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
-- covers every look at one turn and starts again with the next.
do
    local h = game(nil, true)
    local one, two = h.agent(1), h.agent(2)
    assert(h.scheduler.start({1,2}))
    local port = one.CivvisSolo.channel
    local function look(turn, frame, work)
        if frame == 0 then h.open(1,turn) end
        h.response, h.work = turn.."\t"..frame.."\t0\n", work
        one.send("state", {turn=turn,frame=frame})
        repeat h.frame() until one.CivvisOrdersReady(turn,frame)
        return port.costly(turn)
    end
    assert(not look(4,0,30000) and not look(4,1,7500) and look(4,2,1))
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
end

-- Refuse malformed, stale, failed and timed-out decisions as a whole.
-- The original human-slot handoff still gets to complete this turn.
for _, failure in ipairs({"error", "timeout", "wrong seat", "duplicate", "stale", "bad row", "truncated", "late"}) do
    local h = game()
    local agent = h.agent(1)
    assert(h.scheduler.start({1}, ",2,") and h.X.CivvisAiFixRest == ",2,")
    local open = h.open(1,2)
    agent.send("seat", {local_player=failure == "wrong seat" and 4 or 1, secret="Dido"})
    agent.send("state", {turn=2})
    h.response = "2\t0\t0\n"
    if failure == "error" then h.fail = true end
    if failure == "timeout" then h.work = 10000 end
    if failure == "stale" then h.response = "1\t0\t0\n" end
    if failure == "bad row" then h.response = "2\t0\t1\nunit\t1\tMOVE_TO\t2.5\t4\n" end
    if failure == "truncated" then h.response = "2\t0\t1\n" end
    if failure == "late" then open.turn = 3 end
    h.frame()
    if failure == "duplicate" then agent.send("state", {turn=2}) end
    h.frame(121)
    h.X.CivvisSoloPlanner.turn(1, 3) -- the next unmarked turn must not revive a stopped engine
    assert(not h.live() and open.close == "planner" and not h.X.CivvisAiFixRest, failure)
    assert(not agent.CivvisOrdersReady(2) and not table.concat(h.log):match("Dido"))
    assert(h.X.CivvisRivalsEngine and h.X.CivvisRivalsEngine ~= "ready" and h.X.CivvisRivalsEngine ~= "active")
    h.scheduler.shutdown()
    assert(not h.X.CivvisSoloPlanner and not h.X.CivvisRivalsEngine)
end
print("solo_embedded_test: ok")
