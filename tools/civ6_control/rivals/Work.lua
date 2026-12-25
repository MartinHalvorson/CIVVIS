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
        for _, index in ipairs(job.steps or {}) do
            local plot = Map.GetPlotByIndex(index)
            if unit:GetMovesRemaining() <= 0 then break end
            UnitManager.MoveUnit(unit, plot:GetX(), plot:GetY())
            now[job.unit] = place(unit)
            if unit:GetX() ~= plot:GetX() or unit:GetY() ~= plot:GetY() then break end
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
