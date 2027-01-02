-- Where a rival's Settler goes. Civ VI's AI keeps it waiting for a soldier to go with it, turns it back at the sight of a
-- stranger and changes its mind on the way: in our Deity test games a city stood ten turns after its Settler did. Here the
-- Settler picks a place the rival has seen, within nine tiles or else fifteen: good land that is still free, fresh water, a
-- luxury it lacks, near home and not in the shadow of someone else's cities, and few turns away. It keeps that goal, waits
-- up to three turns for a way that is closed, or goes around. Work.lua leads it and founds the city.
local settleOrders, openPlaces
do
local goals, stuck, spoiled, tired, shunned, homeless, guards, trails = {}, {}, {}, {}, {}, {}, {}, {}
local seenCities, seenPlots = {}, {}
local atSea = GameInfo.Technologies.TECH_SHIPBUILDING

local function lastSeenActive()
    local setting = GameConfiguration and GameConfiguration.GetValue and GameConfiguration.GetValue("CIVVIS_LAST_SEEN")
    return setting ~= false and setting ~= 0 and setting ~= "0" and setting ~= "false"
end

-- Freeze plot ownership, districts, improvements, and yields on tiles outside
-- active unit sight (`IsVisible == false`) to their last active sighting.
local function plotMemory(id, plot)
    local x, y, index = plot:GetX(), plot:GetY(), plot:GetIndex()
    local sight = PlayersVisibility and PlayersVisibility[id]
    if not sight or not sight:IsRevealed(x, y) then return nil end
    local own = plot:GetOwner() == id
    local visible = own or not lastSeenActive() or not sight.IsVisible or sight:IsVisible(x, y) == true
    local bySeat = seenPlots[id]
    if not bySeat then
        bySeat = {}
        seenPlots[id] = bySeat
    end
    if visible then
        local snap = {
            owner = plot:GetOwner(),
            district = plot:GetDistrictType(),
            imp = plot:GetImprovementType(),
            feature = plot:GetFeatureType(),
            yields = nil,
            live = true,
        }
        bySeat[index] = snap
        return snap
    end
    if bySeat[index] then
        return bySeat[index]
    end
    return {
        owner = -1,
        district = -1,
        imp = -1,
        feature = plot:GetFeatureType(),
        yields = nil,
        live = false,
    }
end

local function meleeCombatant(kind)
    if not kind then return false end
    if (kind.Combat or 0) > 0 then return true end
    return kind.FormationClass == "FORMATION_CLASS_LAND_COMBAT" or kind.FormationClass == "FORMATION_CLASS_NAVAL"
end

local function isCombatUnit(kind)
    return meleeCombatant(kind) or kind ~= nil and (kind.RangedCombat or 0) > 0
end

local function knownCities(player)
    local id, sight, list = player:GetID(), PlayersVisibility[player:GetID()], {}
    local strict = lastSeenActive() and sight and sight.IsVisible ~= nil
    local memory = seenCities[id]
    if not memory then
        memory = {}
        seenCities[id] = memory
    end
    local visibleNow = {}
    for _, owner in ipairs(PlayerManager.GetAlive()) do
        local oid = owner:GetID()
        for _, city in owner:GetCities():Members() do
            local cx, cy = city:GetX(), city:GetY()
            if oid == id then
                list[#list+1] = {x = cx, y = cy, own = true, major = owner:IsMajor(), people = city:GetPopulation()}
            elseif not strict then
                if sight:IsRevealed(cx, cy) then
                    list[#list+1] = {x = cx, y = cy, own = false, major = owner:IsMajor(), people = city:GetPopulation()}
                end
            elseif sight:IsVisible(cx, cy) == true then
                local cplot = Map.GetPlot(cx, cy)
                local key = cplot and cplot:GetIndex() or (cx .. "," .. cy)
                local entry = {x = cx, y = cy, own = false, major = owner:IsMajor(), people = city:GetPopulation()}
                memory[key], visibleNow[key] = entry, true
                list[#list+1] = entry
            end
        end
    end
    if strict then
        for key, entry in pairs(memory) do
            if not visibleNow[key] then
                if sight:IsVisible(entry.x, entry.y) == true then
                    memory[key] = nil
                elseif sight:IsRevealed(entry.x, entry.y) then
                    list[#list+1] = entry
                end
            end
        end
    end
    return list
end

local function canSettle(player, plot, cities, taken)
    local id = player:GetID()
    if ((spoiled[id] and spoiled[id][plot:GetIndex()] or 0) > Game.GetCurrentGameTurn()) or plot:IsWater() or plot:IsImpassable() then return false end
    local snap = plotMemory(id, plot)
    if not snap then return false end
    local owner = snap.owner
    if owner ~= -1 and owner ~= id or snap.district >= 0 then return false end
    local x, y = plot:GetX(), plot:GetY()
    for _, city in ipairs(cities) do
        if Map.GetPlotDistance(x, y, city.x, city.y) <= 3 then return false end
    end
    for _, index in pairs(taken) do
        local other = Map.GetPlotByIndex(index)
        if Map.GetPlotDistance(x, y, other:GetX(), other:GetY()) <= 3 then return false end
    end
    -- No city stands on a Barbarian Clan outpost (BarbarianClansMode.xml) or non-removable mode improvement
    -- (Corporation, Vampire Castle), nor in an oasis, on most natural wonders or where a forest has just burned.
    local imp = snap.imp
    if imp and imp >= 0 then
        local impRow = GameInfo.Improvements and GameInfo.Improvements[imp]
        if impRow and (impRow.ImprovementType == "IMPROVEMENT_BARBARIAN_CAMP" or impRow.Removable == false) then
            return false
        end
    end
    local feature = GameInfo.Features[snap.feature]
    return not feature or feature.Settlement ~= false
end

-- Keep weighted sums in a fixed order so equal sites reach the plot-index tie break.
local tileYields = {
    {"YIELD_FOOD", 1}, {"YIELD_PRODUCTION", 1.2}, {"YIELD_GOLD", 0.4},
    {"YIELD_SCIENCE", 1}, {"YIELD_CULTURE", 1},
}
-- Neighboring sites share much of their land. Within this one search,
-- only the distance from the proposed city changes. A new search checks
-- ownership, discovery, yields and the rival's stock of luxuries again.
local function landValue(player, id, at)
    local x, y = at:GetX(), at:GetY()
    local snap = plotMemory and plotMemory(id, at)
    if plotMemory then
        if not snap then return false end
    elseif not PlayersVisibility[id]:IsRevealed(x, y) then
        return false
    end
    local owner = snap and snap.owner or at:GetOwner()
    if owner ~= -1 and owner ~= id then return false end
    local value = 0
    if at:IsImpassable() then value = -1
    elseif snap and snap.yields ~= nil then
        value = snap.yields
    else
        for _, yield in ipairs(tileYields) do
            value = value + yield[2] * at:GetYield(GameInfo.Yields[yield[1]].Index)
        end
        value = math.max(0, value - 1)
        if snap and snap.live then snap.yields = value end
    end
    local tile = {x = x, y = y, value = value, share = owner == id and 0.3 or 1}
    if owner == -1 then
        local resource = at:GetResourceType()
        local kind = resource >= 0 and GameInfo.Resources[resource]
        local tech = kind and kind.PrereqTech and GameInfo.Technologies and GameInfo.Technologies[kind.PrereqTech]
        local civic = kind and kind.PrereqCivic and GameInfo.Civics and GameInfo.Civics[kind.PrereqCivic]
        if kind and player:GetResources():IsResourceVisible(kind.Hash)
                and (not tech or player:GetTechs():HasTech(tech.Index))
                and (not civic or read(read(player, "GetCulture"), "HasCivic", true, civic.Index)) then
            if kind.ResourceClassType == "RESOURCECLASS_LUXURY" then
                if read(player:GetResources(), "GetResourceAmount", 1, kind.Index) == 0 then tile.gain = 5 end
            elseif kind.ResourceClassType == "RESOURCECLASS_STRATEGIC" then tile.gain = 1.5 end
            if tile.gain then tile.resource = kind.Index end
        end
    end
    return tile
end

local function placeWorth(player, plot, cities, seen, any)
    local id, x, y = player:GetID(), plot:GetX(), plot:GetY()
    local own, foreign, home, stranger = 1, 0, 99, 99
    for _, city in ipairs(cities) do
        local far = Map.GetPlotDistance(x, y, city.x, city.y)
        if city.own then home = math.min(home, far) elseif city.major then stranger = math.min(stranger, far) end
        if far < 10 and city.own then own = own + city.people * (10 - far) / 10
        elseif far < 10 and city.major then foreign = foreign + city.people * (10 - far) / 10 end
    end
    if home == 99 then home = 0 end
    -- Loyalty: more of our people than of theirs within nine tiles, with something to spare.
    if foreign * (any and 1 or 1.25) > own and GameConfiguration.GetRuleSet() ~= "RULESET_STANDARD" then return nil end
    -- A new city beside a stranger's is the first one to fall.
    if stranger < (any and 5 or 6) or not any and home > 7 and stranger < home then return nil end
    local tiles, fresh, peaks, worth = {}, {}, 0, 0
    for _, index in ipairs(nearbyPlots(plot, 3)) do
        local tile = seen[index]
        if tile == nil then
            tile = landValue(player, id, Map.GetPlotByIndex(index))
            seen[index] = tile
        end
        if tile then
            local ring = Map.GetPlotDistance(x, y, tile.x, tile.y)
            if tile.value < 0 then peaks = peaks + (ring < 3 and 0.5 or 0)
            elseif ring > 0 then
                tiles[#tiles+1] = tile.value * (ring == 1 and 1.2 or ring == 2 and 1 or 0.6) * tile.share
            end
            if tile.gain then fresh[tile.resource] = tile.gain end
        end
    end
    table.sort(tiles)
    for i = #tiles, math.max(1, #tiles - 9), -1 do worth = worth + tiles[i] end
    -- Resource gains are whole or half points. Add their exact sum once.
    local bonus = 0
    for _, gain in pairs(fresh) do bonus = bonus + gain end
    worth = worth + bonus
    local terrain = GameInfo.Terrains[plot:GetTerrainType()]
    return worth + math.min(2, peaks) + (plot:IsFreshWater() and 8 or plot:IsCoastalLand() and 3 or 0)
        + (terrain and terrain.Hills and 1.5 or 0) - 1.5 * math.max(0, home - 6) - 1.5 * math.max(0, 9 - stranger)
end

-- An enemy that could take the Settler: two tiles away, unless one of our soldiers stands there too. A barbarian Scout does not,
-- and ships threaten only who is at sea.
local function dangerous(player, plot)
    local id, sight, diplo = player:GetID(), PlayersVisibility[player:GetID()], player:GetDiplomacy()
    local threat, field = false, plot:IsWater() and "DOMAIN_SEA" or "DOMAIN_LAND"
    for dx = -2, 2 do
        for dy = -2, 2 do
            local at = Map.GetPlotXYWithRangeCheck(plot:GetX(), plot:GetY(), dx, dy, 2)
            for _, unit in ipairs(at and sight:IsVisible(at:GetX(), at:GetY()) and Units.GetUnitsInPlotLayerID(at:GetX(), at:GetY(), MapLayers.ANY) or {}) do
                local owner, kind = unit:GetOwner(), GameInfo.Units[unit:GetType()]
                if kind and isCombatUnit(kind) and kind.Domain == field then
                    if owner == id then
                        if at:GetIndex() == plot:GetIndex() then return false end
                    elseif sight:IsUnitVisible(unit) and (diplo:IsAtWarWith(owner)
                        or Players[owner]:IsBarbarian() and kind.PromotionClass ~= "PROMOTION_CLASS_RECON") then threat = true end
                end
            end
        end
    end
    return threat
end

-- The Settlers of a rival that is behind go by the measured chances (`peril` in Crew.lua): they walk beside a soldier, and in
-- danger they go to safety. In 96 test games on Prince that brought half a city more to each rival by turn 100. In 96 on
-- Deity it brought none and cost half a technology, so there a Settler only keeps away from every enemy in sight, until
-- a person's soldiers come within four tiles of one.
local led = {}
local function risk(player, plot, guarded)
    if led[player:GetID()] then return (peril(player, plot, guarded, true)) end
    return dangerous(player, plot) and 0.5 or 0
end

-- `any`: a Settler that has found no good place for some turns takes a poor one, for a small city is worth more than none.
local function bestPlace(player, unit, cities, taken, reach, any, guarded)
    local uid, turn = unit:GetID(), Game.GetCurrentGameTurn()
    local x, y = unit:GetX(), unit:GetY()
    local seen, list, tried, ways, best = {}, {}, {}, 0, nil
    local shun = shunned[player:GetID()] and shunned[player:GetID()][uid] or {}
    -- From land it gets to other land by sea only, once its people go there.
    local here = Map.GetPlot(x, y)
    local shore = not here:IsWater() and not (atSea and player:GetTechs():HasTech(atSea.Index)) and here:GetAreaID() or nil
    for dx = -reach, reach do
        for dy = -reach, reach do
            local plot = Map.GetPlotXYWithRangeCheck(x, y, dx, dy, reach)
            if plot and (not shore or plot:GetAreaID() == shore) and (shun[plot:GetIndex()] or 0) <= turn and canSettle(player, plot, cities, taken) then
                local worth = placeWorth(player, plot, cities, seen, any)
                if worth and worth >= (any and 3 or 10) then
                    local far = Map.GetPlotDistance(x, y, plot:GetX(), plot:GetY())
                    list[#list+1] = {plot = plot, index = plot:GetIndex(), worth = worth, far = far}
                end
            end
        end
    end
    table.sort(list, function(a, b)
        local x, y = a.worth - 0.8 * a.far, b.worth - 0.8 * b.far
        if x ~= y then return x > y end
        return a.index < b.index
    end)
    -- The best eight it can get to, weighed again by the turns of the way there. Going to sea takes a turn on each shore. A place
    -- without a way, behind mountains or a closed border, does not count, up to a point.
    for _, place in ipairs(list) do
        local beside = false
        for _, other in ipairs(tried) do beside = beside or Map.GetPlotDistance(place.plot:GetX(), place.plot:GetY(), other:GetX(), other:GetY()) < 2 end
        if not beside then
            tried[#tried+1] = place.plot
            local route = place.far > 0 and UnitManager.GetMoveToPathEx(unit, place.index)
            local plots, turns = route and route.plots or {}, 0
            if place.far == 0 or plots[#plots] == place.index then
                ways = ways + 1
                if place.far > 0 then
                    turns = route.turns and tonumber(route.turns[#route.turns]) or place.far
                    for i = 2, #plots do
                        if Map.GetPlotByIndex(plots[i]):IsWater() ~= Map.GetPlotByIndex(plots[i - 1]):IsWater() then turns = turns + 1 end
                    end
                end
                local value = place.worth - turns
                if (not best or value > best.value or value == best.value and place.index < best.index)
                    and risk(player, place.plot, guarded) < 0.13 then best = {index = place.index, value = value} end
            end
            if ways == 8 or #tried == 20 then break end
        end
    end
    return best and best.index
end

-- How many more places a Settler could reach from home, beyond those that others are on the way to and less the Settlers that
-- have none yet, counted up to `most`, every four turns: within twelve steps over land that is known and nobody else's, and over
-- water once our people can go to sea. A rival with no place left trains no more Settlers: on full continents two or three
-- of each stood about until the end.
local counted, settleTurn = {}, nil
local function syncSettleTurn(turn)
    if settleTurn and turn < settleTurn then
        goals, stuck, spoiled, tired, shunned, homeless, guards, trails = {}, {}, {}, {}, {}, {}, {}, {}
        counted, led, seenCities, seenPlots = {}, {}, {}, {}
    end
    settleTurn = turn
end
function openPlaces(player, most)
    local id, turn = player:GetID(), Game.GetCurrentGameTurn()
    syncSettleTurn(turn)
    if counted[id] and counted[id].turn <= turn and turn - counted[id].turn < 4 then return counted[id].count end
    local cities, seen, list, taken, waiting = knownCities(player), {}, {}, {}, 0
    local sight, techs, held = PlayersVisibility[id], player:GetTechs(), goals[id] or {}
    for _, goal in pairs(held) do taken[#taken+1] = goal end
    for _, unit in player:GetUnits():Members() do
        local kind = GameInfo.Units[unit:GetType()]
        if kind and kind.FoundCity and not held[unit:GetID()] then waiting = waiting + 1 end
    end
    local sea = atSea and techs:HasTech(atSea.Index)
    local ocean = sea and GameInfo.Technologies.TECH_CARTOGRAPHY and techs:HasTech(GameInfo.Technologies.TECH_CARTOGRAPHY.Index)
    local far, queue, first = {}, {}, 1
    for _, city in player:GetCities():Members() do
        local index = Map.GetPlot(city:GetX(), city:GetY()):GetIndex()
        far[index], queue[#queue+1] = 0, index
    end
    while queue[first] do
        local index = queue[first]
        local plot = Map.GetPlotByIndex(index)
        first = first + 1
        local worth = canSettle(player, plot, cities, taken) and placeWorth(player, plot, cities, seen)
        if worth and worth >= 14 then list[#list+1] = {index = index, worth = worth} end
        local x, y = plot:GetX(), plot:GetY()
        for dir = 0, far[index] < 12 and 5 or -1 do
            local step = Map.GetAdjacentPlot(x, y, dir)
            local at = step and step:GetIndex()
            local terrain = step and GameInfo.Terrains[step:GetTerrainType()]
            local stepSnap = step and not far[at] and plotMemory(id, step)
            if at and stepSnap and not step:IsImpassable() and (stepSnap.owner == -1 or stepSnap.owner == id)
                and (not step:IsWater() or sea and (ocean or not terrain or terrain.TerrainType ~= "TERRAIN_OCEAN")) then
                far[at], queue[#queue+1] = far[index] + 1, at
            end
        end
    end
    table.sort(list, function(a, b)
        if a.worth ~= b.worth then return a.worth > b.worth end
        return a.index < b.index
    end)
    local count = 0
    for _, place in ipairs(list) do
        if count >= most + waiting then break end
        if canSettle(player, Map.GetPlotByIndex(place.index), cities, taken) then
            count, taken[#taken+1] = count + 1, place.index
        end
    end
    counted[id] = {turn = turn, count = math.max(0, count - waiting)}
    return counted[id].count
end

-- The rival's soldiers that can go with a Settler. None leaves a city with an enemy near. The moves they have are left to
-- Work.lua, for at that moment this script still sees those of the turn before.
local function freeSoldiers(player)
    local list = {}
    for _, unit in player:GetUnits():Members() do
        local kind, plot = GameInfo.Units[unit:GetType()], Map.GetPlot(unit:GetX(), unit:GetY())
        if plot and kind and meleeCombatant(kind) and kind.FormationClass == "FORMATION_CLASS_LAND_COMBAT" and kind.PromotionClass ~= "PROMOTION_CLASS_RECON"
            and not (plot:IsCity() and enemyNear(player, plot)) then
            list[#list+1] = {unit = unit, id = unit:GetID(), index = plot:GetIndex(), plot = plot, fit = unit:GetDamage() < 50}
        end
    end
    return list
end

-- The way of a soldier to that tile if it is there within `turns`.
local function joins(soldier, index, turns)
    local route = UnitManager.GetMoveToPathEx(soldier.unit, index)
    local plots, steps = route and route.plots or {}, {}
    if plots[#plots] ~= index or (tonumber(route.turns and route.turns[#route.turns]) or 99) > turns then return nil end
    for i = 2, math.min(#plots, 6) do steps[i - 1] = plots[i] end
    return steps
end

-- The tiles the Settler enters now, and the turns of its whole way: along that way to the last tile where it may stand, else to a
-- free tile nearer to its goal. Alone it stands only where no known enemy is within two tiles, beside a fit soldier also where
-- one is next to it. `shut`: the tile that it was to enter a turn ago and did not. If one of its own people still stands there,
-- it steps aside.
local function stepsNow(player, unit, goal, busy, guard, shut)
    local id, reach, with, route = player:GetID(), {}, {}, UnitManager.GetMoveToPathEx(unit, goal)
    local afloat = Map.GetPlot(unit:GetX(), unit:GetY()):IsWater()
    for _, index in ipairs(UnitManager.GetReachableMovement(unit) or {}) do reach[index] = true end
    for _, index in ipairs(guard and guard.fit and UnitManager.GetReachableMovement(guard.unit) or {}) do with[index] = true end
    local function open(index)
        local plot = reach[index] and not busy[index] and Map.GetPlotByIndex(index)
        return plot and not occupied(id, plot) and risk(player, plot, with[index]) < 0.14
    end
    local plots, turns, steps, last = route and route.plots or {}, route and route.turns or {}, {}, 0
    turns = tonumber(turns[#turns])
    local aside = shut and plots[2] == shut and occupied(id, Map.GetPlotByIndex(shut))
    for i = 2, aside and 0 or math.min(#plots, 6) do
        steps[i - 1] = plots[i]
        if open(plots[i]) then last = i - 1 end
    end
    for i = #steps, last + 1, -1 do steps[i] = nil end
    if last > 0 then return steps, turns end
    local to, x, y = Map.GetPlotByIndex(goal), unit:GetX(), unit:GetY()
    local far, best = Map.GetPlotDistance(x, y, to:GetX(), to:GetY()) + (aside and 1 or 0), nil
    for index in pairs(reach) do
        local plot = Map.GetPlotByIndex(index)
        local rest = Map.GetPlotDistance(plot:GetX(), plot:GetY(), to:GetX(), to:GetY())
        if (rest < far or best and rest == far and index < best) and (afloat or not plot:IsWater())
            and (not aside or Map.GetPlotDistance(x, y, plot:GetX(), plot:GetY()) == 1) and open(index) then far, best = rest, index end
    end
    if aside then return best and {best} or nil, turns end
    route = best and UnitManager.GetMoveToPathEx(unit, best)
    for i = 2, #(route and route.plots or {}) do steps[i - 1] = route.plots[i] end
    return steps[1] and steps or nil, turns
end

-- Whether somebody else's unit that the rival sees stands within two tiles.
local function company(player, plot)
    local id, sight = player:GetID(), PlayersVisibility[player:GetID()]
    for dx = -2, 2 do
        for dy = -2, 2 do
            local at = Map.GetPlotXYWithRangeCheck(plot:GetX(), plot:GetY(), dx, dy, 2)
            for _, unit in ipairs(at and sight:IsVisible(at:GetX(), at:GetY()) and Units.GetUnitsInPlotLayerID(at:GetX(), at:GetY(), MapLayers.ANY) or {}) do
                if unit:GetOwner() ~= id and sight:IsUnitVisible(unit) then return true end
            end
        end
    end
    return false
end

-- `denied`: the places where the game refused a city last turn, say beside one that the rival has not seen.
function settleOrders(id, denied)
    local player, orders, busy, turn = Players[id], {}, {}, Game.GetCurrentGameTurn()
    syncSettleTurn(turn)
    if not eligible(player) then return orders end
    spoiled[id] = spoiled[id] or {}
    for _, index in ipairs(denied or {}) do spoiled[id][index] = turn + 12 end
    -- The first city is Civ VI's own affair, unless it does not come: the Maori start at sea, and on two of twenty maps their
    -- Settler stayed there until the game took them out of it.
    if player:GetCities():GetCount() == 0 and turn - GameConfiguration.GetStartTurn() < 4 then return orders end
    local held, now, cities, free = goals[id] or {}, {}, nil, {}
    goals[id], stuck[id], tired[id], shunned[id] = now, stuck[id] or {}, tired[id] or {}, shunned[id] or {}
    homeless[id], trails[id] = homeless[id] or {}, trails[id] or {}
    local before, side = guards[id] or {}, {}
    guards[id], led[id] = side, behind(player)
    for _, unit in player:GetUnits():Members() do
        local kind = GameInfo.Units[unit:GetType()]
        if kind and kind.FoundCity and Map.GetPlot(unit:GetX(), unit:GetY()) then free[#free+1] = unit end
    end
    if #free == 0 then return orders end
    for _, unit in ipairs(free) do led[id] = led[id] or select(2, peril(player, Map.GetPlot(unit:GetX(), unit:GetY()))) end
    cities = knownCities(player)
    local soldiers = led[id] and freeSoldiers(player) or {}
    table.sort(free, function(a, b)
        local x, y = held[a:GetID()] and 0 or 1, held[b:GetID()] and 0 or 1
        if x ~= y then return x < y end
        return a:GetID() < b:GetID()
    end)
    -- Whoever is on the way to a place that is still free keeps it, and one that needs another looks past all of those.
    local settled = {}
    for _, unit in ipairs(free) do
        local goal = held[unit:GetID()]
        if goal and canSettle(player, Map.GetPlotByIndex(goal), cities, now) then now[unit:GetID()] = goal end
    end
    for _, unit in ipairs(free) do
        local uid, here = unit:GetID(), Map.GetPlot(unit:GetX(), unit:GetY()):GetIndex()
        local goal, guard = now[uid], nil
        now[uid] = nil
        if goal and not canSettle(player, Map.GetPlotByIndex(goal), cities, settled) then goal = nil end
        for _, one in ipairs(soldiers) do
            if one.index == here and not one.taken and (not guard or one.fit and not guard.fit or one.id == before[uid] and one.fit == guard.fit) then guard = one end
        end
        local fit = guard and guard.fit
        -- The way has been closed for three turns: another place, and neither this one nor those beside it again for a while.
        if goal and (stuck[id][uid] or 0) >= 3 then
            local shun, old = shunned[id][uid] or {}, Map.GetPlotByIndex(goal)
            for dx = -3, 3 do
                for dy = -3, 3 do
                    local at = Map.GetPlotXYWithRangeCheck(old:GetX(), old:GetY(), dx, dy, 3)
                    if at then shun[at:GetIndex()] = turn + 8 end
                end
            end
            shunned[id][uid], goal = shun, nil
        end
        if not goal and turn >= (tired[id][uid] or 0) then
            goal, stuck[id][uid] = bestPlace(player, unit, cities, now, 9, false, fit) or bestPlace(player, unit, cities, now, 15, false, fit)
                or (homeless[id][uid] or 0) >= 2 and bestPlace(player, unit, cities, now, 15, true, fit) or nil, 0
            if not goal then tired[id][uid], homeless[id][uid] = turn + 3, (homeless[id][uid] or 0) + 1 end
        end
        local place = Map.GetPlotByIndex(here)
        local danger = risk(player, place) >= 0.13
        -- What it knows of the way to this goal: the tiles where it stood, the turns that were left, and the step it was to take.
        -- `shut`: it still stands where it stood then, for somebody was in its way.
        local trail, steps, left = trails[id][uid], nil, nil
        if not trail or trail.goal ~= goal then trail = {goal = goal} end
        local shut = trail.from == here and trail.first
        if goal and here ~= goal then steps, left = stepsNow(player, unit, goal, busy, guard, shut) end
        steps = steps or {}
        -- The way has become longer and somebody else is close by: he stands on it, and mostly he moves on. So the Settler waits a turn
        -- for him before it goes around.
        local pause = steps[1] and not danger and trail.left and left and left > trail.left and trail.waited ~= turn - 1
            and company(player, place)
        if pause then steps, trail.waited = {}, turn else trail.left = left or trail.left end
        -- With the way closed, or an enemy near, a good place right here is better than the one it was sent to.
        if led[id] and (danger or not steps[1]) and not pause and here ~= goal and canSettle(player, place, cities, settled) then
            local worth = placeWorth(player, place, cities, {})
            if worth and worth >= 10 and (not goal or worth >= 0.6 * (placeWorth(player, Map.GetPlotByIndex(goal), cities, {}) or 0)) then goal, steps = here, {} end
        end
        if goal or led[id] and danger then
            now[uid], settled[uid] = goal, goal
            local moves = goal and (steps[1] or here == goal)
            -- The tiles where it has stood on its way there. Back on one of them it is no nearer: around an enemy that stays beside
            -- the way it would go to and fro for good.
            if trail.goal ~= goal then trail = {goal = goal} end
            trail[here], trails[id][uid] = true, trail
            -- With the way closed it waits where it is, or gets out of the enemy's reach, and its soldier with it.
            if moves then stuck[id][uid] = steps[1] and (shut or trail[steps[#steps]]) and (stuck[id][uid] or 0) + 1 or 0
            else
                stuck[id][uid] = goal and (stuck[id][uid] or 0) + 1 or 0
                steps = led[id] and danger and refuge(player, unit, busy, goal, true) or {}
            end
            if steps[1] then busy[steps[#steps]] = true end
            if steps[1] or trail.from ~= here then trail.from, trail.first = here, steps[1] end
            local job, to = {unit = uid, steps = steps, goal = goal or here, wait = not moves, lost = not goal}, steps[#steps] or here
            if guard then job.guard, job.way = guard.id, steps
            elseif to ~= goal then
                -- A soldier that gets there in the same turn joins it. If it has to wait, one comes from farther away.
                local near, way
                for _, one in ipairs(soldiers) do
                    local far = Map.GetPlotDistance(one.plot:GetX(), one.plot:GetY(), Map.GetPlotByIndex(to):GetX(), Map.GetPlotByIndex(to):GetY())
                    if one.fit and not one.taken and far <= (moves and 3 or 8) and (not near or far < near.far) then
                        local path = joins(one, to, moves and 1 or 5)
                        if path then one.far, near, way = far, one, path end
                    end
                end
                if near then guard, job.guard, job.way = near, near.id, way end
            end
            if guard then guard.taken, side[uid] = true, guard.id end
            -- One that is not behind leaves a Settler with an enemy near and its way closed to Civ VI's AI.
            if led[id] or moves or not danger then orders[#orders+1] = job end
        end
    end
    return orders
end
end
