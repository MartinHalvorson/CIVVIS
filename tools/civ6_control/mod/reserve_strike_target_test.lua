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

-- Series 5 Game 10, Rome t77. The camera sent two Crossbows after one
-- Catapult. Its death was reported two seconds after the second refusal.
do
    local pace, oldNow = CivvisPace, CivvisClock.now
    local first, second = actors[1], actors[2]
    local clock
    CivvisClock.now = function() return clock end
    local oldPlot, oldDistricts = Map.GetPlot, rawget(GameInfo, "Districts")
    local plotOwner
    Map.GetPlot = function(x, y)
        if x ~= targetX or y ~= targetY then return oldPlot(x, y) end
        return { GetDistrictType = function() return districtType end, GetOwner = function() return plotOwner end }
    end
    GameInfo.Districts = {
        {DistrictType = "DISTRICT_BATH", HitPoints = 0},
        {DistrictType = "DISTRICT_ENCAMPMENT", HitPoints = 100},
    }
    local function pair()
        local plan = scenario()
        clock, LOG, plotOwner = 100, {}, nil
        pace.on = true
        pace.reset(-1)
        cfg.Hotseat = true
        rawset(cfg, "HotseatFreeForAll", true)
        rawset(cfg, "HotseatHumanSeats", {})
        host.units[second].kind = "UNIT_ARCHER"
        plan[2].verb = "RANGE_ATTACK"
        return {plan[1], plan[2]}
    end
    local function tick(n)
        for _ = 1, n or 1 do
            queue.drain(player, PID, 7)
            clock = clock + 5
            pace.spare()
        end
    end
    local function launch(reverse)
        applyOrders(player, PID, 7, pair())
        if reverse then queue.order = {second, first} end
        tick(2)
    end
    local function receipt(id, killed, owner)
        CivvisFrames.finishStrikeCombat(PID, id, 7, targetX, targetY,
            {type = "unit", player = owner or 63, id = targetId}, killed)
    end
    local shot = "UNITOPERATION_RANGE_ATTACK"
    for _, reverse in ipairs({false, true}) do
        local lead, other = reverse and second or first, reverse and first or second
        launch(reverse)
        check("the first dispatched shooter fires", ops(lead), shot)
        defender = {}
        tick(2)
        check("an empty tile alone cannot settle the first shot", ops(other), "")
        check("the camera has not announced a redundant shot", pace.aimed, nil)
        receipt(lead, true)
        tick(2)
        check("confirmed kill saves the other shooter", ops(other), "")
        check("no refusal or dangling order", queue.stats.refused + queue.pendingCount(), 0)
        check("release names the actual queued shooter", field(lastEvent("strike_reserve_released"), "unit"), other)
        check("watch announces just the lead", pace.issued, 1)
        check("watch plans just the lead", pace.planned, 1)
        check("the usual strike replan remains open", CivvisFrames.why(), "strike")
    end
    launch()
    receipt(first, false)
    tick(2)
    check("a surviving defender takes the second shot", ops(second), shot)

    for _, case in ipairs({"missing", "anonymous", "other owner", "survived", "fog", "still present"}) do
        launch()
        if case ~= "still present" then defender = {} end
        if case == "fog" then visible = false end
        if case == "anonymous" then
            CivvisFrames.finishAnonymousCombat(PID, 7)
        elseif case ~= "missing" then
            receipt(first, case ~= "survived", case == "other owner" and 62 or 63)
        end
        tick(6)
        check(case .. " preserves the native operation gate", ops(second), shot)
        check(case .. " cannot report a release", lastEvent("strike_reserve_released"), nil)
    end
    launch()
    defender, visible = {}, false
    receipt(first, true)
    tick()
    check("uncertain data lets the camera announce the shot", pace.aimed, second)
    visible = true
    tick()
    check("do not withdraw an announced shot on a later read", ops(second), shot)
    launch()
    queue.ticks = (tonumber(cfg.OrderQueueMaxTicks) or 240) - 1
    tick(2)
    check("waiting cannot take the final dispatch tick", ops(second), shot)
    local oldDescribe, oldType = CivvisLedger.describe, rawget(_G, "CombatVisType")
    CombatVisType = {ATTACKER = 1, DEFENDER = 2}
    local function nativeReceipt()
        local vis = {{playerID = PID, componentID = first}, {playerID = 63, componentID = targetId}}
        CivvisLedger.describe = function(id)
            if id == vis[1] then return {type = "unit", player = PID, id = first} end
            if #defender == 0 then return {gone = true} end
            return {type = "unit", player = 63, id = targetId, x = targetX, y = targetY, hp = 5}
        end
        CivvisLedger.onCombatVisBegin(vis)
        defender = {}
        CivvisLedger.onCombatVisEnd(vis)
    end
    for _, case in ipairs({"home Bath", "Galley"}) do
        rows = pair()
        if case == "home Bath" then
            districtType, plotOwner = 1, PID
        else
            GameInfo.Units.UNIT_GALLEY = {UnitType = "UNIT_GALLEY", Domain = "DOMAIN_SEA", Combat = 30}
            defender[1].GetUnitType = function() return "UNIT_GALLEY" end
        end
        applyOrders(player, PID, 7, rows)
        queue.pending[second].wait = 30
        tick(2)
        tick(2)
        check(case .. " gets its own combat grace", ops(second), "")
        nativeReceipt()
        tick(2)
        check(case .. " uses the named combat end", field(lastEvent("strike_reserve_released"), "unit"), second)
    end
    local request = UnitManager.RequestOperation
    UnitManager.RequestOperation = function(unit, hash, params)
        request(unit, hash, params)
        if unit:GetID() == first and hash == shot then nativeReceipt() end
    end
    launch()
    tick(2)
    check("synchronous kill also frees the other shooter", ops(second), "")
    check("the synchronous receipt emptied the queue", queue.pendingCount(), 0)
    UnitManager.RequestOperation = request
    CombatVisType, CivvisLedger.describe = oldType, oldDescribe
    rows = pair()
    host.refuse[first] = {[shot] = true}
    applyOrders(player, PID, 7, rows)
    tick(4)
    check("a refused lead causes no wait", ops(second), shot)
    for _, case in ipairs({"human", "ordinary", "last board", "tail", "mixed", "stack", "foreign", "defended", "unwatched"}) do
        rows = pair()
        if case == "human" then cfg.HotseatHumanSeats = {1}
        elseif case == "ordinary" then cfg.HotseatFreeForAll = false
        elseif case == "last board" then CivvisFrames.current = CivvisFrames.replanMax()
        elseif case == "tail" then rows[3] = row(second, "SKIP_TURN")
        elseif case == "mixed" then rows[1].verb = "ATTACK"
        elseif case == "stack" then defender[2] = nativeDefender(targetId+1)
        elseif case == "foreign" then districtType, plotOwner = 1, 63
        elseif case == "defended" then districtType, plotOwner = 2, PID
        else pace.on = false end
        applyOrders(player, PID, 7, rows)
        check(case .. " does not pair the shooters", rows[2]._civvis_strike_group, nil)
    end
    -- Rome t83. The plan was written at war. The treaty took effect
    -- after the shots were queued and before either was announced.
    do
        local send, diplomacy = CivvisTrade.aiAcceptSend, player.GetDiplomacy
        local war, sent = true, true
        local rival = rawget(Players, 63)
        Players[63] = { IsBarbarian = function() return false end }
        player.GetDiplomacy = function()
            return { IsAtWarWith = function(_, owner)
                if owner == 63 then return war end
                return owner == 62
            end }
        end
        CivvisTrade.aiAcceptSend = function() return sent end
        applyOrders(player, PID, 7, pair())
        CivvisTrade.aiPeaceAccept(PID, 63, 7, false, {})
        war = false
        tick(1)
        check("both stale shots released", queue.pendingCount(), 0)
        check("neither shooter fires", ops(first) .. ops(second), "")
        check("no camera orders spent", pace.issued + pace.planned, 0)
        check("no refusal or combat invented", queue.stats.refused + CivvisFrames.strikes, 0)
        check("the treaty earns one fresh board", CivvisFrames.why(), "peace")
        check("the release names the rival", field(lastEvent("peace_strike_released"), "target_owner"), 63)
        CivvisFrames.reset()
        check("the next turn owes no replan", CivvisFrames.why(), nil)

        war = true
        local late = pair()
        applyOrders(player, PID, 7, {late[1]})
        CivvisTrade.aiPeaceAccept(PID, 63, 7, false, {})
        pace.nextAt = clock + 3
        tick(1)
        check("no announcement during the previous dwell", pace.aimed, nil)
        war = false
        tick(3)
        check("a peace landing during the dwell still counts", pace.issued, 0)
        check("the fresh board is due after the dwell", CivvisFrames.why(), "peace")

        for _, case in ipairs({"failed", "at war", "unknown", "another rival", "stack", "fog",
                "hidden", "replacement", "human", "last board", "tail", "aimed", "foreign"}) do
            local plan = pair()
            war, sent = true, case ~= "failed"
            if case == "stack" then defender[2] = nativeDefender(targetId+1)
            elseif case == "fog" then visible = false
            elseif case == "hidden" then detected = false
            elseif case == "human" then cfg.HotseatHumanSeats = {1}
            elseif case == "last board" then CivvisFrames.current = CivvisFrames.replanMax()
            elseif case == "foreign" then districtType, plotOwner = 1, 63 end
            local single = {plan[1]}
            if case == "tail" then single[2] = row(first, "SKIP_TURN") end
            applyOrders(player, PID, 7, single)
            if case == "aimed" then tick(1) end
            CivvisTrade.aiPeaceAccept(PID, case == "another rival" and 62 or 63, 7, false, {})
            war = case == "at war" or case == "another rival"
            if case == "unknown" then war = nil end
            if case == "replacement" then defender[1].GetOwner = function() return 62 end end
            tick(4)
            check(case .. " leaves the shot to the native gate", ops(first):sub(1, #shot), shot)
        end
        CivvisTrade.aiAcceptSend, player.GetDiplomacy = send, diplomacy
        CivvisTrade.aiPeaceAccepted, Players[63] = nil, rival
    end
    Map.GetPlot, GameInfo.Districts = oldPlot, oldDistricts
    pace.on, CivvisClock.now = false, oldNow
    pace.reset(-1)
    rawset(cfg, "HotseatFreeForAll", nil)
    rawset(cfg, "HotseatHumanSeats", nil)
end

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
