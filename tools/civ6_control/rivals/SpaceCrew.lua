-- The Royal Society lets a Builder contribute charges to a district
-- project. The unit panel requests PROJECT_PRODUCTION without a target.
-- Civ VI checks the district, charges and one contribution per city per turn.
local function padRoute(id, unit, pad)
    local sight = PlayersVisibility and PlayersVisibility[id]
    if not (sight and sight.IsVisible and UnitManager.GetMoveToPathEx and UnitManager.GetReachableMovement) then return end
    local goal = pad:GetIndex()
    local reachable = false
    for _, index in ipairs(UnitManager.GetReachableMovement(unit) or {}) do
        if index == goal then reachable = true break end
    end
    if not reachable then return end
    local path = UnitManager.GetMoveToPathEx(unit, goal)
    local plots = path and path.plots
    if not plots or #plots < 2 or plots[#plots] ~= goal then return end
    for _, index in ipairs(plots) do
        local plot = Map.GetPlotByIndex(index)
        if not plot or not sight:IsVisible(plot:GetX(), plot:GetY()) or plot:GetOwner() ~= id or plot:IsWater() then return end
    end
    local op = UnitOperationTypes
    local params = {[op.PARAM_X] = pad:GetX(), [op.PARAM_Y] = pad:GetY()}
    if UnitManager.CanStartOperation(unit, op.MOVE_TO, nil, params) then return params end
end

local function spaceCrew(id, job, support)
    if job ~= "LAUNCH" and job ~= "RESEARCH" and job ~= "LASER" then return end
    local player = Players[id]
    local society = GameInfo.Buildings.BUILDING_GOV_SCIENCE
    local command = GameInfo.UnitCommands and GameInfo.UnitCommands.UNITCOMMAND_PROJECT_PRODUCTION
    local port = GameInfo.Districts.DISTRICT_SPACEPORT
    if not (eligible(player) and society and command and port and UnitManager and UnitManager.CanStartCommand
        and UnitManager.RequestCommand) then return end
    local ready, pads = false, {}
    for _, city in player:GetCities():Members() do
        local buildings = city:GetBuildings()
        if buildings:HasBuilding(society.Index) and not read(buildings, "IsPillaged", false, society.Index) then ready = true end
        local queue = city:GetBuildQueue()
        local project = GameInfo.Projects[queue:GetCurrentProductionTypeHash() or 0]
        if project and project.SpaceRace then
            local left = read(queue, "GetTurnsLeft", 0)
            local districts = city:GetDistricts()
            for _, d in districts:Members() do
                if d:GetType() == port.Index and d:IsComplete() and not read(districts, "IsPillaged", false, port.Index) then
                    pads[#pads+1] = {plot = Map.GetPlot(d:GetX(), d:GetY()), left = left}
                end
            end
        end
    end
    if not ready or #pads == 0 then return end
    local builders = {}
    for _, unit in player:GetUnits():Members() do
        local info = unitInfo(unit)
        if info and info.UnitType == "UNIT_BUILDER" and not read(unit, "IsDead", false)
            and not read(unit, "IsDelayedDeath", false) and not read(unit, "IsEmbarked", false)
            and read(unit, "GetBuildCharges", 0) > 0 then
            builders[#builders+1] = unit
        end
    end
    local reserved = {}
    for _, pad in ipairs(pads) do
        local plot = pad.plot
        for _, unit in ipairs(builders) do
            if not reserved[unit] and plot and unit:GetX() == plot:GetX() and unit:GetY() == plot:GetY() then
                pad.taken, reserved[unit] = true, true
                if pad.left > 1 and UnitManager.CanStartCommand(unit, command.Hash, false, true) then
                    UnitManager.RequestCommand(unit, command.Hash)
                end
                break
            end
        end
    end
    -- Only send a Builder if the game can get it there this turn over
    -- visible ground of its own, with a turn to work once it arrives.
    if support == "GUARD" or support == "SCREEN" or not (UnitOperationTypes and UnitManager.CanStartOperation
        and UnitManager.RequestOperation) then return end
    for _, pad in ipairs(pads) do
        if pad.plot and not pad.taken and pad.left > 2 then
            local best, params, most
            for _, unit in ipairs(builders) do
                if not reserved[unit] and read(unit, "GetMovesRemaining", 0) > 0 and (not best or unit:GetBuildCharges() > most) then
                    local route = padRoute(id, unit, pad.plot)
                    if route then best, params, most = unit, route, unit:GetBuildCharges() end
                end
            end
            if best then
                reserved[best] = true
                UnitManager.RequestOperation(best, UnitOperationTypes.MOVE_TO, params)
            end
        end
    end
end
