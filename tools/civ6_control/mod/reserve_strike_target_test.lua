-- Drive the shipped applyOrders, operation requests, strike receipts and
-- queue on the existing fake native host. Only the native damage/target
-- readback is supplied by the fixture.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/order_queue_test.lua"))
local harness = file:read("*a"); file:close()
local firstCase = assert(harness:find("\n-- 1 + 2. Walk then strike", 1, true))
local cases = [==[
local cfg
for k = 1, 100 do
    local name, value = debug.getupvalue(applyOrders, k)
    if name == "cfg" then cfg = value; break end
    if name == nil then break end
end
assert(cfg)
rawset(cfg, "StrikePreview", false)
rawset(cfg, "CivvisDecides", true)
rawset(cfg, "ReplanFrames", 2)
rawset(cfg, "OrderQueueGraceTicks", 4)
local defender, districtType, visible, detected
local targetX, targetY, targetId = 20, 18, 786433
local originalPlot = Map.GetPlot
Map.GetPlot = function(x, y)
    if x == targetX and y == targetY then
        return { GetDistrictType = function() return districtType end }
    end
    return originalPlot(x, y)
end
MapLayers = { ANY = 0 }
PlayersVisibility[PID] = { IsVisible = function() return visible end, IsRevealed = function() return true end,
    IsUnitVisible = function() return detected end }
Units = { GetUnitsInPlotLayerID = function(x, y, layer)
    if x ~= targetX or y ~= targetY or layer ~= MapLayers.ANY then return {} end
    return defender
end }
GameInfo.Units = GameInfo.Units
GameInfo.Units.UNIT_SWORDSMAN = { UnitType = "UNIT_SWORDSMAN", Combat = 35, Domain = "DOMAIN_LAND" }
local function nativeDefender(id)
    return {
        GetX = function() return targetX end, GetY = function() return targetY end,
        GetOwner = function() return 63 end,
        GetUnitType = function() return "UNIT_SWORDSMAN" end,
        GetID = function() return id end,
    }
end

-- Real request order and target from the first Russian control's t46
-- opening frame. The fourth combat killed the target, not the last Warrior.
local actors = {655364, 1048576, 1114118, 1179655, 1245192}
local reserve = actors[#actors]
local function scenario()
    reset(); CivvisFrames.reset()
    rawset(cfg, "Hotseat", false); rawset(cfg, "OrderQueue", true)
    defender, districtType, visible, detected = { nativeDefender(targetId) }, -1, true, true
    local rows = {}
    for i, id in ipairs(actors) do
        host.units[id] = { id = id, kind = i == 1 and "UNIT_ARCHER" or "UNIT_WARRIOR",
            x = 20, y = 17, moves = 3 }
        rows[#rows + 1] = row(id, i == 1 and "RANGE_ATTACK" or "ATTACK", targetX, targetY)
    end
    return rows
end
local function finish(n)
    for i = 1, n do CivvisFrames.finishStrikeCombat(PID, actors[i], 7, targetX, targetY) end
end
local rows = scenario()
applyOrders(player, PID, 7, rows)
check("the first four native requests are immediate", #host.ops, 4)
check("final attacker is queued", queue.pendingCount(), 1)
queue.drain(player, PID, 7)
check("a pending receipt still owns the reserve", ops(reserve), "")
finish(4); defender = {}
queue.drain(player, PID, 7)
check("dead target spends no reserve operation", ops(reserve), "")
check("the untouched Warrior keeps its moves", host.units[reserve].moves, 3)
check("dead target releases the frame", queue.pendingCount(), 0)
check("released row is not reported as native refusal", queue.stats.refused, 0)
local released = lastEvent("strike_reserve_released")
check("release is attributed to the exact reserve", field(released, "unit"), reserve)
check("and to the original target", field(released, "target"), targetId)
check("opportunity counted once before release", field(lastEvent("strike_reserve_queued"), "unit"), reserve)

rows = scenario()
applyOrders(player, PID, 7, rows)
finish(3); queue.drain(player, PID, 7)
check("three callbacks do not release the last lead", ops(reserve), "")
finish(4); queue.drain(player, PID, 7)
check("surviving defender still takes the reserve attack", ops(reserve), "UNITOPERATION_MOVE_TO")
check("the surviving attack drains", queue.pendingCount(), 0)

rows = scenario()
applyOrders(player, PID, 7, rows)
finish(4); defender = { nativeDefender(targetId + 1) }
queue.drain(player, PID, 7)
check("different hostile gets evaluated on a fresh board", ops(reserve), "")
check("replacement is recorded without pretending it was killed",
    field(lastEvent("strike_reserve_released"), "replacement"), targetId + 1)

rows = scenario()
applyOrders(player, PID, 7, rows)
for _ = 1, cfg.OrderQueueGraceTicks - 1 do queue.drain(player, PID, 7) end
check("missing callbacks are held within grace", ops(reserve), "")
queue.drain(player, PID, 7)
check("a live target still receives native legality check at ordinary grace",
    ops(reserve), "UNITOPERATION_MOVE_TO")
check("missing callbacks cannot hold the queue to the floor", queue.pendingCount(), 0)
local receipts, extraMelee = 0, 0
for _, shot in pairs(CivvisFrames.pendingStrikes) do
    receipts = receipts + 1
    if shot.reserve_melee then extraMelee = extraMelee + 1 end
end
check("expired receipts fall back to the existing ranged wait only", receipts, 1)
check("no second grace for the added melee receipts", extraMelee, 0)

rows = scenario(); districtType = 0
applyOrders(player, PID, 7, rows)
check("city/district assault is unchanged", #host.ops, 5)
rows = scenario(); defender = { nativeDefender(targetId), nativeDefender(targetId + 1) }
applyOrders(player, PID, 7, rows)
check("ambiguous stack does not reserve", #host.ops, 5)
rows = scenario(); visible = false
applyOrders(player, PID, 7, rows)
check("fogged plot is not read as a resolved target", #host.ops, 5)
rows = scenario(); detected = false
applyOrders(player, PID, 7, rows)
check("undetected defender does not trigger a reserve", #host.ops, 5)
rows = scenario(); cfg.Hotseat = true
applyOrders(player, PID, 7, rows)
check("hotseat packet is unchanged", #host.ops, 5)
rows = scenario(); CivvisFrames.current = CivvisFrames.max()
applyOrders(player, PID, 7, rows)
check("last frame still sends the full volley", #host.ops, 5)
rows = scenario()
applyOrders(player, PID, 7, { rows[1], rows[5] })
check("the two-strike packet still fires both", ops(actors[1]) .. "," .. ops(reserve),
    "UNITOPERATION_RANGE_ATTACK,UNITOPERATION_MOVE_TO")
check("a two-strike packet queues no reserve", queue.pendingCount(), 0)

-- The Workshop borrows the Hot Seat dispatcher. In Single Player the
-- current app and the built-in worker both see the settled board again.
rawset(cfg, "SoloSeat", true)
rawset(cfg, "SoloNamed", true)
for _, embedded in ipairs({true, false}) do
    local label = embedded and "built-in" or "app"
    rawset(cfg, "SoloEmbedded", embedded)
    ExposedMembers = { CivvisSoloApp = not embedded and {} or nil }
    rows = scenario(); cfg.Hotseat = true
    applyOrders(player, PID, 7, rows)
    check(label .. " keeps the last Warrior in reserve", #host.ops, 4)
    queue.drain(player, PID, 7)
    check(label .. " waits for the lead shots", ops(reserve), "")
    finish(4); defender = {}
    queue.drain(player, PID, 7)
    check(label .. " leaves the reserve free to replan", ops(reserve), "")
    check(label .. " clears the reserve without a refusal", queue.pendingCount() + queue.stats.refused, 0)
    rows = scenario(); cfg.Hotseat = true
    applyOrders(player, PID, 7, rows)
    finish(4); queue.drain(player, PID, 7)
    check(label .. " still attacks a survivor", ops(reserve), "UNITOPERATION_MOVE_TO")
end
ExposedMembers = {}
rows = scenario(); cfg.Hotseat = true
applyOrders(player, PID, 7, rows)
check("older app keeps its original timing", #host.ops, 5)

assert(failures == 0, failures .. " reserve-strike checks failed")
]==]
assert(loadstring(harness:sub(1, firstCase - 1) .. "\n" .. cases,
    "@reserve_strike_target_scenarios"))()
