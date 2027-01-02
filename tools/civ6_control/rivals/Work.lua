-- What one tile of a way costs, at the game's own prices: the ground and what grows on it, less between two tiles with
-- a road, two more over a river without a bridge. A city costs one whatever it stands on, and at a city no river counts.
local function stepCost(from, to)
    local cost, one, two = math.max(1, to:GetMovementCost()), GameInfo.Routes[from:GetRouteType()], GameInfo.Routes[to:GetRouteType()]
    local road = one and two and not from:IsRoutePillaged() and not to:IsRoutePillaged()
    if to:IsCity() then cost = tonumber(GlobalParameters and GlobalParameters.CITY_MOVEMENT_COST) or 1 end
    if road then cost = math.min(cost, math.max(one.MovementCost, two.MovementCost)) end
    if from:IsRiverCrossingToPlot(to) and not from:IsCity() and not to:IsCity() and not (road and one.SupportsBridges and two.SupportsBridges) then
        cost = cost + (tonumber(GlobalParameters and GlobalParameters.MOVEMENT_RIVER_COST) or 2)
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
-- `sure`: they do, by the game's own word, for the interface script has asked it (GetReachableMovement) for the last of these tiles.
local function walk(unit, steps, sure)
    local at = 1
    while steps[at] do
        local from, to, had = Map.GetPlot(unit:GetX(), unit:GetY()), Map.GetPlotByIndex(steps[at]), unit:GetMovesRemaining()
        -- The game keeps units that stand nowhere: one that found no room, or one that is gone at the end of the turn.
        if not from or not to then return false end
        local cost, afloat = stepCost(from, to), from:IsWater()
        -- A unit that has not moved yet may always go one tile.
        if had <= 0 or cost > had and had < unit:GetMaxMoves() then return false end
        UnitManager.MoveUnit(unit, to:GetX(), to:GetY())
        if unit:GetX() == from:GetX() and unit:GetY() == from:GetY() then
            local free, crossed = nil, to:IsWater() ~= afloat
            while steps[at + 1] and not free and not crossed and ours(unit, to) do
                local before = to
                at = at + 1
                to = Map.GetPlotByIndex(steps[at])
                if not to then break end
                cost = cost + stepCost(before, to)
                free = #(Units.GetUnitsInPlot(to) or {}) == 0
                crossed = before:IsWater() ~= afloat or to:IsWater() ~= afloat
                if cost > had and not sure or crossed then break end
            end
            if free and not crossed and (sure or cost <= had) and to and to:IsWater() == afloat then UnitManager.PlaceUnit(unit, to:GetX(), to:GetY()) end
            if unit:GetX() == from:GetX() and unit:GetY() == from:GetY() then cost = 0 end
        end
        local due = math.max(0, had - cost) - unit:GetMovesRemaining()
        if due ~= 0 and to and to:IsWater() == afloat and not unit:HasMovedIntoZOC() then unit:ChangeMovesRemaining(due) end
        if not to or unit:GetX() ~= to:GetX() or unit:GetY() ~= to:GetY() then return false end
        at = at + 1
    end
    return true
end

-- Builders. Crew.lua says what each one is to do this turn and this does it, because Civ VI ignores a player's own orders
-- to a rival's Builder. An improvement costs the Builder one of its charges and the rest of its turn. The game has no call
-- that takes a charge, so the unit keeps count of them and leaves with the last one. What the game refuses is told to Crew.lua
-- the next turn, wherever Civ VI's AI has taken the Builder by then.
local workKey, denied = "CivvisRivalsWork1", {}
local function putToWork(player)
    local turn = Game and Game.GetCurrentGameTurn and Game.GetCurrentGameTurn()
    if turn and denied._turn and turn < denied._turn then denied = {} end
    if turn then denied._turn = turn end
    local ask, builder = ExposedMembers and ExposedMembers.CivvisRivalsCrew, GameInfo.Units.UNIT_BUILDER
    if not ask or not builder then return end
    local id, ready, spent, any = player:GetID(), {}, {}, false
    for _, unit in player:GetUnits():Members() do
        if unit:GetType() == builder.Index then
            any = true
            if unit:GetBuildCharges() <= (unit:GetProperty(workKey) or 0) then spent[#spent+1] = unit
            elseif unit:GetMovesRemaining() > 0 then ready[unit:GetID()] = true end
        end
    end
    for _, unit in ipairs(spent) do UnitManager.Kill(unit) end
    local before, now = denied[id], {}
    denied[id] = now
    for _, job in ipairs(any and ask(id, ready, before) or {}) do
        local unit = player:GetUnits():FindID(job.unit)
        -- One that has just left stays in the lists until the end of the turn, on no tile.
        if unit and not Map.GetPlot(unit:GetX(), unit:GetY()) then unit = nil end
        local plot = unit and job.build and Map.GetPlotByIndex(job.plot)
        if unit and job.steps then
            walk(unit, job.steps, true)
            -- It builds with what is left of its moves. Otherwise they must not take it elsewhere.
            if plot and (unit:GetX() ~= plot:GetX() or unit:GetY() ~= plot:GetY() or unit:GetMovesRemaining() <= 0) then plot = nil end
            if not plot and unit:GetMovesRemaining() > 0 then UnitManager.FinishMoves(unit) end
        end
        if plot then
            if ImprovementBuilder.CanHaveImprovement(plot, job.build, player:GetTeam()) then ImprovementBuilder.SetImprovementType(plot, job.build, id) end
            if plot:GetImprovementType() == job.build then
                local used = (unit:GetProperty(workKey) or 0) + 1
                unit:SetProperty(workKey, used)
                if unit:GetBuildCharges() > used then UnitManager.FinishMoves(unit) else UnitManager.Kill(unit) end
            else now[#now+1] = job.plot end
        end
    end
end

-- A pantheon that suits the rival's land, for the usual price. In our Deity test games Civ VI's AI took God of the Forge,
-- cheaper soldiers, as the second one founded in every other game, and those rivals had a quarter less Science times
-- Production at turn 100 than the same seat with another one.
local function foundPantheon(player, lane)
    local own, id = player:GetReligion(), player:GetID()
    if own:GetPantheon() >= 0 or not own:CanCreatePantheon() then return end
    local beliefs = Game.GetReligion()
    -- The game says yes to a rival without any Faith and lets it run into debt: it waits until it has the price.
    local minRow = GameInfo.GlobalParameters and GameInfo.GlobalParameters.RELIGION_PANTHEON_MIN_FAITH
    local minFaith = (minRow and tonumber(minRow.Value))
        or tonumber(GlobalParameters and GlobalParameters.RELIGION_PANTHEON_MIN_FAITH) or 25
    local speed = GameInfo.GameSpeeds and GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()]
    local mult = speed and tonumber(speed.CostMultiplier)
    local price = minFaith * (mult and mult > 0 and mult or 100) / 100
    if own:GetFaithBalance() < price then return end
    local works, count, seen, adjacent = {}, {}, {}, {sand = 0, jungle = 0, cold = 0}
    for row in GameInfo.Improvement_ValidResources() do
        works[row.ResourceType] = works[row.ResourceType] or {}
        works[row.ResourceType][row.ImprovementType] = true
    end
    local function add(what) count[what] = (count[what] or 0) + 1 end
    local sight = PlayersVisibility and PlayersVisibility[id]
    local resources = player.GetResources and player:GetResources()
    local range = math.max(3, tonumber(GlobalParameters and GlobalParameters.CITY_MAX_BUY_PLOT_RANGE) or 3)
    for _, city in player:GetCities():Members() do
        for dx = -range, range do
            for dy = -range, range do
                local plot = Map.GetPlotXYWithRangeCheck(city:GetX(), city:GetY(), dx, dy, range)
                local px, py = plot and plot:GetX(), plot and plot:GetY()
                local ownPlot = plot and plot:GetOwner() == id
                local hasSight = sight and sight.IsRevealed ~= nil
                local revealedPlot = plot and (
                    (hasSight and sight:IsRevealed(px, py)
                        and (not (sight.IsVisible and sight:IsVisible(px, py)) or plot:GetOwner() == -1))
                    or (not hasSight and plot:GetOwner() == -1))
                if plot and not seen[plot:GetIndex()] and (ownPlot or revealedPlot) then
                    seen[plot:GetIndex()] = true
                    local feature, terrain = GameInfo.Features[plot:GetFeatureType()], GameInfo.Terrains[plot:GetTerrainType()]
                    local grows, ground = feature and feature.FeatureType, terrain and terrain.TerrainType or ""
                    if grows == "FEATURE_MARSH" or grows == "FEATURE_OASIS" or grows == "FEATURE_FLOODPLAINS" then add("wet") end
                    if grows == "FEATURE_JUNGLE" then add("jungle") end
                    if ground == "TERRAIN_DESERT" or ground == "TERRAIN_DESERT_HILLS" then add("sand") end
                    if ground == "TERRAIN_TUNDRA" or ground == "TERRAIN_TUNDRA_HILLS" then add("cold") end
                    local kind = GameInfo.Resources[plot:GetResourceType()]
                    -- Another mod can leave the technology or civic blank, or delete it.
                    local reveal = kind and kind.PrereqTech and GameInfo.Technologies and GameInfo.Technologies[kind.PrereqTech]
                    local civic = kind and kind.PrereqCivic and GameInfo.Civics and GameInfo.Civics[kind.PrereqCivic]
                    local culture = civic and player.GetCulture and player:GetCulture()
                    local visibleRes = not (resources and resources.IsResourceVisible) or (kind and resources:IsResourceVisible(kind.Hash) == true)
                    if kind and visibleRes and (not reveal or player:GetTechs():HasTech(reveal.Index))
                            and (not civic or not (culture and culture.HasCivic) or culture:HasCivic(civic.Index)) then
                        for improvement in pairs(works[kind.ResourceType] or {}) do add(improvement) end
                        if kind.ResourceClassType == "RESOURCECLASS_STRATEGIC" then add("strategic") end
                    end
                end
            end
        end
    end
    local cities, holy = player:GetCities():GetCount(), lane == "holy" and 1 or 0.3
    local function of(what, each, most) return each * math.min(count[what] or 0, most * cities) end
    local worth = {
        RELIGIOUS_SETTLEMENTS = 20, FERTILITY_RITES = 5, CITY_PATRON_GODDESS = 5, DIVINE_SPARK = 4,
        LADY_OF_THE_REEDS_AND_MARSHES = of("wet", 2, 3), GODDESS_OF_THE_HUNT = of("IMPROVEMENT_CAMP", 1.8, 3),
        GOD_OF_THE_SEA = of("IMPROVEMENT_FISHING_BOATS", 1, 3), GOD_OF_THE_OPEN_SKY = of("IMPROVEMENT_PASTURE", 1, 3),
        GODDESS_OF_FESTIVALS = of("IMPROVEMENT_PLANTATION", 1, 3), GOD_OF_CRAFTSMEN = of("strategic", 1.2, 2),
        DESERT_FOLKLORE = holy * of("sand", 0.4, 9), SACRED_PATH = holy * of("jungle", 0.4, 9), DANCE_OF_THE_AURORA = holy * of("cold", 0.4, 9),
    }
    local best, choice = 0, nil
    for name, value in pairs(worth) do
        local row = GameInfo.Beliefs["BELIEF_" .. name]
        -- Another mod may have taken a stock belief out of the pantheons without deleting it.
        if row and row.BeliefClassType == "BELIEF_CLASS_PANTHEON" and value > 0
                and (value > best or value == best and choice and row.Index < choice.Index)
                and not beliefs:IsInSomePantheon(row.Index) then best, choice = value, row end
    end
    if not choice then return end
    -- The call takes the Faith itself.
    beliefs:FoundPantheon(id, choice.Index)
end

-- Leads the rival's Settlers where Settle.lua says, at the start of its turn, and founds the city: the game keeps
-- that order, too, for a unit's own player. It takes the Settler and a move it still has, as the button does. A place that the
-- game refuses is told to Settle.lua the next turn.
local barred = {}
local function leadSettlers(player)
    local turn = Game and Game.GetCurrentGameTurn and Game.GetCurrentGameTurn()
    if turn and barred._turn and turn < barred._turn then barred = {} end
    if turn then barred._turn = turn end
    local id, ask = player:GetID(), ExposedMembers and ExposedMembers.CivvisRivalsSettle
    local before, now = barred[id], {}
    barred[id] = now
    for _, job in ipairs(ask and ask(id, before) or {}) do
        local unit = player:GetUnits():FindID(job.unit)
        if unit then walk(unit, job.steps, true) end
        local guard = unit and job.guard and player:GetUnits():FindID(job.guard)
        if guard then
            local way, at = {}, Map.GetPlot(unit:GetX(), unit:GetY())
            for i, index in ipairs(job.way ~= job.steps and job.way or {}) do way[i] = index end
            if job.way == job.steps then
                for i, index in ipairs(job.steps) do if at and at:GetIndex() == index then way = {unpack(job.steps, 1, i)} end end
            end
            walk(guard, way)
            if guard:GetMovesRemaining() > 0 then UnitManager.FinishMoves(guard) end
        end
        local goal, cities, founded = Map.GetPlotByIndex(job.goal), player:GetCities(), false
        local policy = GameInfo.Policies and GameInfo.Policies.POLICY_ISOLATIONISM
        local culture = policy and policy.Index and player.GetCulture and player:GetCulture()
        local isolationism = culture and culture.IsPolicyActive and culture:IsPolicyActive(policy.Index) == true
        if unit and goal and not job.lost and not isolationism and unit:GetX() == goal:GetX() and unit:GetY() == goal:GetY() and unit:GetMovesRemaining() > 0 then
            if cities:IsValidFoundLocation(goal:GetX(), goal:GetY()) then
                local before = cities:GetCount()
                cities:Create(goal:GetX(), goal:GetY())
                founded = cities:GetCount() > before
                if founded then UnitManager.Kill(unit) end
            end
            if not founded then now[#now+1] = job.goal end
        end
        -- What is left of its moves must not take it back again: Civ VI's AI has its turn after this one.
        if unit and not founded and (job.steps[1] or job.wait) and unit:GetMovesRemaining() > 0 then UnitManager.FinishMoves(unit) end
    end
end
