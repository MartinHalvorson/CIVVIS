-- What one tile of a way costs, at the game's own prices: the ground and what grows on it, less between two tiles with
-- a road, two more over a river without a bridge.
local function stepCost(from, to)
    local cost, one, two = math.max(1, to:GetMovementCost()), GameInfo.Routes[from:GetRouteType()], GameInfo.Routes[to:GetRouteType()]
    local road = one and two and not from:IsRoutePillaged() and not to:IsRoutePillaged()
    if road then cost = math.min(cost, math.max(one.MovementCost, two.MovementCost)) end
    if from:IsRiverCrossingToPlot(to) and not (road and one.SupportsBridges and two.SupportsBridges) then
        cost = cost + GlobalParameters.MOVEMENT_RIVER_COST
    end
    return cost
end

-- Whether somebody stands there, and all of them are the unit's own people.
local function ours(unit, plot)
    local there = Units.GetUnitsInPlot(plot) or {}
    for _, other in ipairs(there) do
        if other:GetOwner() ~= unit:GetOwner() then return false end
    end
    return there[1] ~= nil
end

-- Walks a unit along the game's own route for as long as its moves last. MoveUnit goes a single tile and takes all the
-- moves the unit has left, so what the tile does not cost comes back. Going on board or ashore takes all of them.
-- Where its own people stand a unit may pass but not stop: it goes on to the next free tile if its moves reach that far.
local function walk(unit, steps)
    local at = 1
    while steps[at] do
        local from, to, had = Map.GetPlot(unit:GetX(), unit:GetY()), Map.GetPlotByIndex(steps[at]), unit:GetMovesRemaining()
        local cost, afloat = stepCost(from, to), from:IsWater()
        -- A unit that has not moved yet may always go one tile.
        if had <= 0 or cost > had and had < unit:GetMaxMoves() then return false end
        UnitManager.MoveUnit(unit, to:GetX(), to:GetY())
        if unit:GetX() == from:GetX() and unit:GetY() == from:GetY() then
            local free
            while steps[at + 1] and not free and ours(unit, to) do
                local before = to
                at = at + 1
                to = Map.GetPlotByIndex(steps[at])
                cost = cost + stepCost(before, to)
                free = #(Units.GetUnitsInPlot(to) or {}) == 0
                if cost > had or to:IsWater() ~= afloat or before:IsWater() ~= afloat then break end
            end
            if free and cost <= had and to:IsWater() == afloat then UnitManager.PlaceUnit(unit, to:GetX(), to:GetY()) end
            if unit:GetX() == from:GetX() and unit:GetY() == from:GetY() then cost = 0 end
        end
        local due = math.max(0, had - cost) - unit:GetMovesRemaining()
        if due ~= 0 and to:IsWater() == afloat and not unit:HasMovedIntoZOC() then unit:ChangeMovesRemaining(due) end
        if unit:GetX() ~= to:GetX() or unit:GetY() ~= to:GetY() then return false end
        at = at + 1
    end
    return true
end

-- Builders that rested since the last turn. Crew.lua says what each could do now and this
-- does it, because Civ VI ignores a player's own orders to a rival's Builder. An improvement
-- costs the Builder one of its charges and the rest of its turn. The game has no call that
-- takes a charge, so the unit keeps count of them and leaves with the last one.
local workKey = "CivvisRivalsWork1"
local rested = {}
local function putToWork(player)
    local ask, builder = ExposedMembers and ExposedMembers.CivvisRivalsCrew, GameInfo.Units.UNIT_BUILDER
    if not ask or not builder then return end
    local id, last, now, idle, spent, any = player:GetID(), rested[player:GetID()] or {}, {}, {}, {}, false
    local function place(unit) return table.concat({unit:GetX(), unit:GetY(), unit:GetBuildCharges()}, ",") end
    for _, unit in player:GetUnits():Members() do
        if unit:GetType() == builder.Index then
            local uid = unit:GetID()
            now[uid] = place(unit)
            if unit:GetBuildCharges() <= (unit:GetProperty(workKey) or 0) then spent[#spent+1] = unit
            elseif last[uid] == now[uid] and unit:GetMovesRemaining() > 0 then idle[uid], any = true, true end
        end
    end
    for _, unit in ipairs(spent) do UnitManager.Kill(unit) end
    rested[id] = now
    for _, job in ipairs(any and ask(id, idle) or {}) do
        local unit = player:GetUnits():FindID(job.unit)
        if job.steps then
            walk(unit, job.steps)
            now[job.unit] = place(unit)
            -- What is left of its moves must not take it elsewhere.
            if unit:GetMovesRemaining() > 0 and not job.help then UnitManager.FinishMoves(unit) end
        end
        local plot = job.build and Map.GetPlotByIndex(job.plot)
        if plot then
            ImprovementBuilder.SetImprovementType(plot, job.build, id)
            if plot:GetImprovementType() == job.build then
                local used = (unit:GetProperty(workKey) or 0) + 1
                unit:SetProperty(workKey, used)
                if unit:GetBuildCharges() > used then UnitManager.FinishMoves(unit)
                else
                    now[job.unit] = nil
                    UnitManager.Kill(unit)
                end
            end
        end
    end
end
