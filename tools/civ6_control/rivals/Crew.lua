-- What a rival's idle Builders do. Civ VI's own AI has one improvement made at a time in a
-- city. Its other Builders stand around, four or five of them at turn 100 of our Deity test
-- games, while its citizens work bare land. A Builder that has rested for a turn goes to such
-- land and improves it. It does what a person could order at that moment: one step along the
-- game's own route, on the rival's own land and with no enemy in sight, and only what the unit
-- panel offers for the tile. Work.lua carries it out.
local refused = {}

local function enemyNear(player, plot)
    local id, sight, diplo = player:GetID(), PlayersVisibility[player:GetID()], player:GetDiplomacy()
    for dx = -3, 3 do
        for dy = -3, 3 do
            local at = Map.GetPlotXYWithRangeCheck(plot:GetX(), plot:GetY(), dx, dy, 3)
            if at and sight and sight:IsVisible(at:GetX(), at:GetY()) then
                for _, unit in ipairs(Units.GetUnitsInPlotLayerID(at:GetX(), at:GetY(), MapLayers.ANY) or {}) do
                    local owner, kind = unit:GetOwner(), GameInfo.Units[unit:GetType()]
                    if owner ~= id and sight:IsUnitVisible(unit) and kind and (kind.Combat > 0 or kind.RangedCombat > 0)
                        and (Players[owner]:IsBarbarian() or diplo:IsAtWarWith(owner)) then return true end
                end
            end
        end
    end
    return false
end

-- Another civilian, or anyone else's unit, keeps a Builder off a tile.
local function occupied(id, plot)
    for _, unit in ipairs(Units.GetUnitsInPlotLayerID(plot:GetX(), plot:GetY(), MapLayers.ANY) or {}) do
        local kind = GameInfo.Units[unit:GetType()]
        if unit:GetOwner() ~= id or not kind or kind.FormationClass == "FORMATION_CLASS_CIVILIAN" then return true end
    end
    return false
end

-- The first tile of the way there, if the unit can and may enter it now.
local function stepTo(player, unit, goal)
    if unit:HasMovedIntoZOC() then return nil end
    local route = UnitManager.GetMoveToPathEx(unit, goal)
    local index, reached = route and route.plots and route.plots[2], false
    for _, reach in ipairs(index and UnitManager.GetReachableMovement(unit) or {}) do reached = reached or reach == index end
    if not reached then return nil end
    local plot, id = Map.GetPlotByIndex(index), player:GetID()
    if plot:GetOwner() ~= id and plot:GetOwner() ~= -1 or plot:IsWater() then return nil end
    return not occupied(id, plot) and not enemyNear(player, plot) and index or nil
end

-- What the unit panel offers a Builder where it stands (UnitPanel.lua:1006-1077), and the best of
-- it: what the resource needs, or else a Mine, a Lumber Mill, the game's own advice or a Farm.
local function offered(unit)
    local ask = {[UnitOperationTypes.PARAM_X] = unit:GetX(), [UnitOperationTypes.PARAM_Y] = unit:GetY()}
    local can, found = UnitManager.CanStartOperation(unit, UnitOperationTypes.BUILD_IMPROVEMENT, nil, ask, true)
    local names, first = {}, nil
    for _, kind in ipairs(can and found and found[UnitOperationResults.IMPROVEMENTS] or {}) do
        local row = GameInfo.Improvements[kind]
        if row then names[row.ImprovementType], first = row, first or row end
    end
    -- For "none" the game gives a number that is no improvement.
    local best = first and GameInfo.Improvements[found[UnitOperationResults.BEST_IMPROVEMENT] or -1]
    if Map.GetPlot(unit:GetX(), unit:GetY()):GetResourceType() < 0 then
        best = names.IMPROVEMENT_MINE or names.IMPROVEMENT_LUMBER_MILL or best or names.IMPROVEMENT_FARM
    end
    best = best or first
    if not best then return nil end
    ask[UnitOperationTypes.PARAM_IMPROVEMENT_TYPE] = best.Hash
    return UnitManager.CanStartOperation(unit, UnitOperationTypes.BUILD_IMPROVEMENT, nil, ask) and best.Index or nil
end

-- A resource the rival knows asks for an improvement of its own: 3 for a luxury or a strategic
-- one, 1 for a bonus, 0 while it cannot be improved. nil: no such resource here.
local wants
local function resourceWorth(player, plot)
    local kind = plot:GetResourceType() >= 0 and GameInfo.Resources[plot:GetResourceType()]
    if not kind or not player:GetResources():IsResourceVisible(kind.Index) then return nil end
    if not wants then
        wants = {}
        for row in GameInfo.Improvement_ValidResources() do
            local made = GameInfo.Improvements[row.ImprovementType]
            if made and made.Buildable and not made.TraitType then
                wants[row.ResourceType] = wants[row.ResourceType] or {}
                table.insert(wants[row.ResourceType], {made = made, clear = row.MustRemoveFeature})
            end
        end
    end
    local feature = GameInfo.Features[plot:GetFeatureType()]
    for _, want in ipairs(wants[kind.ResourceType] or {}) do
        local tech, civic = want.made.PrereqTech, want.made.PrereqCivic
        -- Trees in the way would have to be felled first.
        if not (want.clear and feature and feature.Removable)
            and (not tech or player:GetTechs():HasTech(GameInfo.Technologies[tech].Index))
            and (not civic or player:GetCulture():HasCivic(GameInfo.Civics[civic].Index)) then
            return kind.ResourceClassType == "RESOURCECLASS_BONUS" and 1 or 3
        end
    end
    return 0
end

-- What improving a tile is worth: 2 for land that citizens work, more with a resource, 0 for none.
local function siteWorth(player, plot)
    if plot:GetOwner() ~= player:GetID() or plot:IsWater() then return 0 end
    if plot:GetDistrictType() >= 0 or plot:GetImprovementType() >= 0 then return 0 end
    local rare, worked = resourceWorth(player, plot), plot:GetWorkerCount() > 0
    if rare then return rare > 0 and worked and rare + 2 or rare end
    return worked and improvable(player, plot) and 2 or 0
end

-- `idle` are the Builders that did nothing since the last turn. Returns what each is to do:
-- improve the tile it stands on (`build`), or take a step to the best one that is near.
local function crewOrders(id, idle)
    local player, turn, orders, crew, sites, ways = Players[id], Game.GetCurrentGameTurn(), {}, {}, {}, {}
    if not eligible(player) then return orders end
    local closed = refused[id] or {}
    refused[id] = closed
    local function open(index) return turn >= (closed[index] or 0) end
    for _, unit in player:GetUnits():Members() do
        if idle[unit:GetID()] then
            local plot = Map.GetPlot(unit:GetX(), unit:GetY())
            local index, made = plot:GetIndex(), nil
            if open(index) and siteWorth(player, plot) > 0 then
                made = offered(unit)
                if not made then closed[index] = turn + 10 end
            end
            if made then orders[#orders+1] = {unit = unit:GetID(), plot = index, build = made} else crew[#crew+1] = unit end
        end
    end
    if #crew == 0 then return orders end
    for _, city in player:GetCities():Members() do
        for _, index in pairs(Map.GetCityPlots():GetPurchasedPlots(city) or {}) do
            local plot = Map.GetPlotByIndex(index)
            local worth = plot and open(index) and siteWorth(player, plot) or 0
            if worth > 0 and not occupied(id, plot) then sites[#sites+1] = {index = index, plot = plot, worth = worth} end
        end
    end
    for _, unit in ipairs(crew) do
        for _, site in ipairs(sites) do
            local far = Map.GetPlotDistance(unit:GetX(), unit:GetY(), site.plot:GetX(), site.plot:GetY())
            if far > 0 and far <= 8 then ways[#ways+1] = {unit = unit, site = site, rate = site.worth / (far + 2)} end
        end
    end
    table.sort(ways, function(a, b)
        if a.rate ~= b.rate then return a.rate > b.rate end
        if a.site.index ~= b.site.index then return a.site.index < b.site.index end
        return a.unit:GetID() < b.unit:GetID()
    end)
    local tried = {}
    for _, way in ipairs(ways) do
        local uid = way.unit:GetID()
        if not way.site.taken and (tried[uid] or 0) < 3 then
            local step = stepTo(player, way.unit, way.site.index)
            tried[uid] = step and 3 or (tried[uid] or 0) + 1
            if step then
                way.site.taken = true
                orders[#orders+1] = {unit = uid, plot = step}
            end
        end
    end
    return orders
end
