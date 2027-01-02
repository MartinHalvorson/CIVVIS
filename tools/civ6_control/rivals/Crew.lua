-- What a rival's Builders do. Civ VI's own AI has one improvement made at a time in a city. Its other Builders stand around,
-- four or five of them at turn 100 of our Deity test games, while its citizens work bare land. Here every Builder goes to
-- such land and improves it. It does what a person could order at that moment: the tiles it can enter this turn on the
-- game's own route, on land that is its own or nobody's and away from enemies, and only what the rules allow on the tile.
-- Work.lua carries it out.
local improvements
local function improvable(player, plot, only)
    if not improvements then
        improvements = {}
        for _, name in ipairs({"IMPROVEMENT_FARM", "IMPROVEMENT_MINE", "IMPROVEMENT_LUMBER_MILL"}) do
            local kind = {name = name, needs = GameInfo.Improvements[name], terrains = {}, features = {}}
            for row in GameInfo.Improvement_ValidTerrains() do
                if row.ImprovementType == name then kind.terrains[row.TerrainType] = row end
            end
            for row in GameInfo.Improvement_ValidFeatures() do
                if row.ImprovementType == name then kind.features[row.FeatureType] = row end
            end
            improvements[#improvements+1] = kind
        end
    end
    local function allowed(row)
        if not row then return false end
        local tech = row.PrereqTech and GameInfo.Technologies[row.PrereqTech]
        local civic = row.PrereqCivic and GameInfo.Civics[row.PrereqCivic]
        return (not row.PrereqTech or (tech ~= nil and player:GetTechs():HasTech(tech.Index)))
            and (not row.PrereqCivic or (civic ~= nil and player:GetCulture():HasCivic(civic.Index)))
    end
    -- What grows on a tile decides alone: a Farm fits plains, not the woods on them.
    local feature, terrain = GameInfo.Features[plot:GetFeatureType()], GameInfo.Terrains[plot:GetTerrainType()]
    for _, kind in ipairs(improvements) do
        local place = feature and kind.features[feature.FeatureType] or not feature and terrain and kind.terrains[terrain.TerrainType]
        if (not only or kind.name == only) and allowed(kind.needs) and place and allowed(place) then return true end
    end
    return false
end

-- A resource the rival knows asks for an improvement of its own: 3 for a luxury or a strategic
-- one, 1 for a bonus, 0 while it cannot be improved. nil: no such resource here.
local function resourceKnown(player, plot)
    if not plot or not player then return nil end
    local kind = plot:GetResourceType() >= 0 and GameInfo.Resources[plot:GetResourceType()]
    if not kind or not player:GetResources():IsResourceVisible(kind.Hash) then return nil end
    local tech = kind.PrereqTech and GameInfo.Technologies and GameInfo.Technologies[kind.PrereqTech]
    if tech and not player:GetTechs():HasTech(tech.Index) then return nil end
    local civic = kind.PrereqCivic and GameInfo.Civics and GameInfo.Civics[kind.PrereqCivic]
    local culture = civic and player.GetCulture and player:GetCulture()
    if civic and culture and culture.HasCivic and not culture:HasCivic(civic.Index) then return nil end
    return kind
end

local wants
local function resourceWorth(player, plot)
    local kind = resourceKnown(player, plot)
    if not kind then return nil end
    if not wants then
        local found, byBuilder, modeSkip = {}, {}, {}
        -- What a Builder makes. The game's own mark "Buildable" is off for an Oil Well.
        for row in GameInfo.Improvement_ValidBuildUnits() do
            if row.UnitType == "UNIT_BUILDER" then byBuilder[row.ImprovementType] = true end
        end
        -- DLC/KublaiKhan_Vietnam/Data/KublaiKhan_Vietnam_Monopolies_MODE.xml:818-853:
        -- Industries/Corporations need monopoly prerequisites beyond ordinary resource improvements.
        if GameInfo.Improvements_MODE then
            for row in GameInfo.Improvements_MODE() do
                if row.Industry or row.Corporation then modeSkip[row.ImprovementType] = true end
            end
        end
        for row in GameInfo.Improvement_ValidResources() do
            local made = GameInfo.Improvements[row.ImprovementType]
            -- Crew operates on land tiles only (siteWorth rejects water); skip DOMAIN_SEA
            -- improvements so land Amber/Oil/Penguins do not pick Fishing Boats or Offshore Rigs.
            if made and byBuilder[row.ImprovementType] and not made.TraitType
                and made.Domain ~= "DOMAIN_SEA" and not modeSkip[row.ImprovementType] then
                found[row.ResourceType] = found[row.ResourceType] or {}
                table.insert(found[row.ResourceType], {made = made, clear = row.MustRemoveFeature})
            end
        end
        wants = found
    end
    local feature = GameInfo.Features[plot:GetFeatureType()]
    for _, want in ipairs(wants[kind.ResourceType] or {}) do
        local tech = want.made.PrereqTech and GameInfo.Technologies[want.made.PrereqTech]
        local civic = want.made.PrereqCivic and GameInfo.Civics[want.made.PrereqCivic]
        -- Trees in the way would have to be felled first.
        if not (want.clear and feature and feature.Removable)
            and (not want.made.PrereqTech or (tech ~= nil and player:GetTechs():HasTech(tech.Index)))
            and (not want.made.PrereqCivic or (civic ~= nil and player:GetCulture():HasCivic(civic.Index))) then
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

local function enemyNear(player, plot)
    local id, sight, diplo = player:GetID(), PlayersVisibility[player:GetID()], player:GetDiplomacy()
    for dx = -3, 3 do
        for dy = -3, 3 do
            local at = Map.GetPlotXYWithRangeCheck(plot:GetX(), plot:GetY(), dx, dy, 3)
            if at and sight and sight:IsVisible(at:GetX(), at:GetY()) then
                for _, unit in ipairs(Units.GetUnitsInPlotLayerID(at:GetX(), at:GetY(), MapLayers.ANY) or {}) do
                    local owner, kind = unit:GetOwner(), GameInfo.Units[unit:GetType()]
                    local fc = kind and kind.FormationClass
                    local combat = kind and ((kind.Combat or 0) > 0 or (kind.RangedCombat or 0) > 0
                        or fc == "FORMATION_CLASS_LAND_COMBAT" or fc == "FORMATION_CLASS_NAVAL")
                    if owner ~= id and sight:IsUnitVisible(unit) and combat
                        and (Players[owner]:IsBarbarian() or diplo:IsAtWarWith(owner)) then return true end
                end
            end
        end
    end
    return false
end

-- Another civilian, or a visible foreign non-Spy unit, keeps a Builder off a tile.
local function occupied(id, plot)
    local x, y = plot:GetX(), plot:GetY()
    local sight = PlayersVisibility and PlayersVisibility[id]
    local visible = not (sight and sight.IsVisible) or sight:IsVisible(x, y) == true
    for _, unit in ipairs(Units.GetUnitsInPlotLayerID(x, y, MapLayers.ANY) or {}) do
        local kind = GameInfo.Units[unit:GetType()]
        local spy = kind and kind.UnitType == "UNIT_SPY"
        if unit:GetOwner() == id then
            if not kind or (kind.FormationClass == "FORMATION_CLASS_CIVILIAN" and not spy) then return true end
        elseif visible and not spy and (not (sight and sight.IsUnitVisible) or sight:IsUnitVisible(unit) == true) then
            return true
        end
    end
    return false
end

-- The chance that someone takes one of our people on that tile before the rival's next turn. In our Prince test games a Settler
-- alone was gone within a turn in 52 of 100 cases with a barbarian beside it, in 14 with one two tiles away and in 2 with one
-- farther off; with a soldier on its tile it was 15 and 1. So known enemies count within two tiles: those in sight, and where
-- they stood a turn ago those that have gone out of sight. Barbarian Scouts take nobody, and nobody takes them in our city.
local peril, holds, refuge, nearbyPlots
do
-- Both searches visit the same neighborhoods many times. Keep only
-- the map's ordered plot indices, never its objects or an observation.
-- Limit each radius to 1,024 centers even on the largest maps. A slot
-- reused by another center is rebuilt from the game's own range check.
local neighborhoods = {[3] = {}, [4] = {}}
function nearbyPlots(plot, radius)
    local index, cache = plot:GetIndex(), neighborhoods[radius]
    local slot = index % 1024
    local plots = cache[slot]
    if plots and plots.center == index then return plots end
    local x, y = plot:GetX(), plot:GetY()
    plots = {center = index}
    for dx = -radius, radius do
        for dy = -radius, radius do
            local at = Map.GetPlotXYWithRangeCheck(x, y, dx, dy, radius)
            if at then plots[#plots+1] = at:GetIndex() end
        end
    end
    cache[slot] = plots
    return plots
end

-- Any major neighbor capable of declaring war can capture an unescorted Settler
-- in one turn, so human and computer neighbors are treated symmetrically.
local function mayStrike(diplo, owner)
    local other = Players[owner]
    return other ~= nil and other:IsMajor() and diplo:CanDeclareWarOn(owner)
end

local function meleeCombat(kind)
    if not kind then return false end
    if (kind.Combat or 0) > 0 then return true end
    return kind.FormationClass == "FORMATION_CLASS_LAND_COMBAT" or kind.FormationClass == "FORMATION_CLASS_NAVAL"
end

local function anyCombat(kind)
    return meleeCombat(kind) or kind ~= nil and (kind.RangedCombat or 0) > 0
end

local watch = {}
local function look(id, own, at, sight, diplo)
    local x, y = at:GetX(), at:GetY()
    if not sight:IsVisible(x, y) then return end
    local units = Units.GetUnitsInPlotLayerID(x, y, MapLayers.ANY)
    if not units or not units[1] then return end
    for _, unit in ipairs(units) do
        local owner, kind = unit:GetOwner(), GameInfo.Units[unit:GetType()]
        if owner ~= id and anyCombat(kind) and sight:IsUnitVisible(unit) then
            local foe = Players[owner]:IsBarbarian() and kind.PromotionClass ~= "PROMOTION_CLASS_RECON" or diplo:IsAtWarWith(owner)
            local calm = not foe and mayStrike(diplo, owner)
            if foe or calm then own.last[owner .. "," .. unit:GetID()] = {x = x, y = y, field = kind.Domain, turn = own.turn, calm = calm} end
        end
    end
end

-- One of our soldiers stands there and is fit to hold the tile.
function holds(player, plot)
    for _, unit in ipairs(Units.GetUnitsInPlotLayerID(plot:GetX(), plot:GetY(), MapLayers.ANY) or {}) do
        local kind = GameInfo.Units[unit:GetType()]
        if unit:GetOwner() == player:GetID() and meleeCombat(kind) and unit:GetDamage() < 50 then return true end
    end
    return false
end

-- `guarded`: a fit soldier goes there too. `wary`: soldiers of a person at peace count as well. The second answer is whether
-- one of those is within four tiles.
function peril(player, plot, guarded, wary)
    local id, x, y, turn = player:GetID(), plot:GetX(), plot:GetY(), Game.GetCurrentGameTurn()
    local own = watch[id] or {last = {}}
    if own.turn ~= turn then
        if own.turn and turn < own.turn then
            own.last = {}
        else
            for key, foe in pairs(own.last) do if turn - foe.turn > 1 then own.last[key] = nil end end
        end
        own.turn, own.tiles, own.checked, watch[id] = turn, {}, {}, own
    end
    -- Each tile is already examined at most once this turn. A second
    -- route through the same center cannot add a tile, but it can have a
    -- different escort or new sightings from a search elsewhere.
    local center = plot:GetIndex()
    if not own.checked[center] then
        local sight, diplo = PlayersVisibility[id], player:GetDiplomacy()
        for _, index in ipairs(nearbyPlots(plot, 4)) do
            if not own.tiles[index] then
                own.tiles[index] = true
                look(id, own, Map.GetPlotByIndex(index), sight, diplo)
            end
        end
        own.checked[center] = true
    end
    if not next(own.last) then return 0, false end
    local field, chance, watched = plot:IsWater() and "DOMAIN_SEA" or "DOMAIN_LAND", 0, false
    local home = plot:IsCity() and plot:GetOwner() == id
    guarded = guarded or not home and holds(player, plot)
    -- Sum whole percentage points. In a different hash order 0.01 + 0.01
    -- + 0.12 can fall just below the Settler's strict 0.14 cutoff.
    for _, foe in pairs(own.last) do
        local far = foe.field == field and Map.GetPlotDistance(x, y, foe.x, foe.y) or 9
        watched = watched or foe.calm and far <= 4
        if far <= 2 and not home and (wary or not foe.calm) then
            chance = chance + (far == 2 and (guarded and 1 or 14) or guarded and 12 or 50)
        end
    end
    return math.min(chance, 90) / 100, watched
end

-- Where one of our people in danger goes this turn: the safest tile it reaches, of several the one nearest to `goal`. nil: it is
-- no safer anywhere. Only one that is at sea looks for a tile there too.
function refuge(player, unit, busy, goal, wary)
    local here, to = Map.GetPlot(unit:GetX(), unit:GetY()), goal and Map.GetPlotByIndex(goal)
    local best, least, near = nil, peril(player, here, false, wary) - 0.05, 99
    for _, index in ipairs(UnitManager.GetReachableMovement(unit) or {}) do
        local plot = Map.GetPlotByIndex(index)
        if not busy[index] and (here:IsWater() or not plot:IsWater()) and not occupied(player:GetID(), plot) then
            local chance, far = (peril(player, plot, false, wary)), Map.GetPlotDistance(plot:GetX(), plot:GetY(), (to or here):GetX(), (to or here):GetY())
            if chance < least or chance == least and (far < near or best and far == near and index < best) then best, least, near = index, chance, far end
        end
    end
    local route, steps = best and UnitManager.GetMoveToPathEx(unit, best), {}
    for i = 2, #(route and route.plots or {}) do steps[i - 1] = route.plots[i] end
    return steps[1] and steps or nil
end
end

-- Only the entry point is needed by the rest of the report. Let the
-- builder's private helpers and tables leave the main chunk's registers.
local crewOrders
do
-- The tiles of the way there that the unit enters this turn, up to the last one where it may stop. It passes our own
-- people, but does not stop where another civilian stands or will stand, and goes no farther than the first tile where
-- it should not be. nil: there is no such tile, or one of our people keeps it from `shut`, where it could not go a turn ago.
local function stepsTo(player, unit, goal, busy, shut)
    local id, route, reach, steps, last = player:GetID(), UnitManager.GetMoveToPathEx(unit, goal), {}, {}, 0
    if shut and route and route.plots and route.plots[2] == shut and occupied(id, Map.GetPlotByIndex(shut)) then return nil end
    for _, index in ipairs(route and route.plots and UnitManager.GetReachableMovement(unit) or {}) do reach[index] = true end
    for i = 2, #(route and route.plots or {}) do
        local index = route.plots[i]
        local plot = Map.GetPlotByIndex(index)
        if plot:IsWater() or plot:GetOwner() ~= id and plot:GetOwner() ~= -1 then break end
        steps[#steps+1] = index
        if reach[index] and not busy[index] and not occupied(id, plot) and peril(player, plot) < 0.12 then last = #steps end
        -- No unit of a rival goes farther in a turn.
        if #steps == 8 then break end
    end
    for i = #steps, last + 1, -1 do steps[i] = nil end
    return steps[1] and steps or nil
end

-- What the unit panel offers a Builder where it stands (UnitPanel.lua:548-570), and the best of
-- it: what the resource needs, or else a Mine, a Lumber Mill, the game's own advice or a Farm.
-- Skip Monopolies Industries/Corporations (KublaiKhan_Vietnam_Monopolies_MODE.xml:818-853),
-- Zombie Defense traps and towers, which yield nothing (Portugal_Improvements_MODE.xml),
-- Vampire Castles, and engineer forts/silos so Builders never waste charges on non-yield tiles.
local offeredSkip
local function skipOfferedImprovement(row)
    if not row then return true end
    if not offeredSkip then
        offeredSkip = {
            IMPROVEMENT_INDUSTRY = true,
            IMPROVEMENT_CORPORATION = true,
            IMPROVEMENT_ANCIENT_TRAP_DEFENSE = true,
            IMPROVEMENT_ANCIENT_TOWER_DEFENSE = true,
            IMPROVEMENT_MODERN_TRAP_DEFENSE = true,
            IMPROVEMENT_MODERN_TOWER_DEFENSE = true,
            IMPROVEMENT_VAMPIRE_CASTLE = true,
            IMPROVEMENT_FORT = true,
            IMPROVEMENT_AIRSTRIP = true,
            IMPROVEMENT_MISSILE_SILO = true,
            IMPROVEMENT_MOUNTAIN_TUNNEL = true,
        }
        if GameInfo.Improvements_MODE then
            for modeRow in GameInfo.Improvements_MODE() do
                if modeRow.Industry or modeRow.Corporation then
                    offeredSkip[modeRow.ImprovementType] = true
                end
            end
        end
    end
    return offeredSkip[row.ImprovementType] == true
end

local function offered(unit)
    local ask = {[UnitOperationTypes.PARAM_X] = unit:GetX(), [UnitOperationTypes.PARAM_Y] = unit:GetY()}
    local can, found = UnitManager.CanStartOperation(unit, UnitOperationTypes.BUILD_IMPROVEMENT, nil, ask, true)
    local names, first = {}, nil
    for _, kind in ipairs(can and found and found[UnitOperationResults.IMPROVEMENTS] or {}) do
        local row = GameInfo.Improvements[kind]
        if row and not skipOfferedImprovement(row) then names[row.ImprovementType], first = row, first or row end
    end
    -- For "none" the game gives a number that is no improvement.
    local advised = first and GameInfo.Improvements[found[UnitOperationResults.BEST_IMPROVEMENT] or -1]
    local best = advised and not skipOfferedImprovement(advised) and advised or nil
    if not resourceKnown(Players[unit:GetOwner()], Map.GetPlot(unit:GetX(), unit:GetY())) then
        best = names.IMPROVEMENT_MINE or names.IMPROVEMENT_LUMBER_MILL or best or names.IMPROVEMENT_FARM
    end
    best = best or first
    if not best then return nil end
    ask[UnitOperationTypes.PARAM_IMPROVEMENT_TYPE] = best.Hash
    return UnitManager.CanStartOperation(unit, UnitOperationTypes.BUILD_IMPROVEMENT, nil, ask) and best.Index or nil
end

-- What a Builder would make of a tile it has yet to reach, by the rules of the unit panel: what the resource needs, or else a
-- Mine, a Lumber Mill or a Farm. The game script asks the engine again before it builds.
local function madeOf(player, plot)
    local feature = GameInfo.Features[plot:GetFeatureType()]
    if (resourceWorth(player, plot) or 0) > 0 then
        local resource = GameInfo.Resources[plot:GetResourceType()]
        for _, want in ipairs(resource and wants[resource.ResourceType] or {}) do
            local tech = want.made.PrereqTech and GameInfo.Technologies[want.made.PrereqTech]
            local civic = want.made.PrereqCivic and GameInfo.Civics[want.made.PrereqCivic]
            if not (want.clear and feature and feature.Removable)
                and (not want.made.PrereqTech or (tech ~= nil and player:GetTechs():HasTech(tech.Index)))
                and (not want.made.PrereqCivic or (civic ~= nil and player:GetCulture():HasCivic(civic.Index))) then return want.made.Index end
        end
    end
    for _, name in ipairs({"IMPROVEMENT_MINE", "IMPROVEMENT_LUMBER_MILL", "IMPROVEMENT_FARM"}) do
        local row = GameInfo.Improvements[name]
        if row and improvable(player, plot, name) then return row.Index end
    end
end

-- `ready` are the Builders that still have moves this turn. Returns what each is to do: leave for a safer tile or walk toward
-- the best one that is near (`steps`), improve a tile (`plot`, `build`), or both. `denied` are the tiles that the game did not
-- let them improve a turn ago (Work.lua): nobody goes there for ten turns.
local refused, aims, sent, crewTurn = {}, {}, {}, nil
function crewOrders(id, ready, denied)
    local player, turn, orders, crew, sites, ways = Players[id], Game.GetCurrentGameTurn(), {}, {}, {}, {}
    if crewTurn and turn < crewTurn then refused, aims, sent = {}, {}, {} end
    crewTurn = turn
    if not eligible(player) then return orders end
    local closed, aimed, aim = refused[id] or {}, aims[id] or {}, {}
    local fled, flee = {}, behind(player)
    -- Where each stood when it was sent, and the first tile of its way. One that still stands there was held up.
    local before, marks = sent[id] or {}, {}
    refused[id], aims[id], sent[id] = closed, aim, marks
    for _, index in ipairs(denied or {}) do closed[index] = turn + 10 end
    local function open(index) return turn >= (closed[index] or 0) end
    local builder = GameInfo.Units.UNIT_BUILDER
    if not builder then return orders end
    for _, unit in player:GetUnits():Members() do
        local uid = unit:GetID()
        -- A unit can be on no tile at all: seen with one in a test game.
        local plot = unit:GetType() == builder.Index and Map.GetPlot(unit:GetX(), unit:GetY())
        local away = flee and plot and peril(player, plot) >= 0.12 and refuge(player, unit, fled)
        if away then
            fled[away[#away]] = true
            orders[#orders+1] = {unit = uid, steps = away}
        elseif plot and ready[uid] then
            local index = plot:GetIndex()
            local build = open(index) and siteWorth(player, plot) > 0 and (offered(unit) or madeOf(player, plot))
            if build then orders[#orders+1] = {unit = uid, plot = index, build = build}
            else
                crew[#crew+1], marks[uid] = unit, before[uid] and before[uid].from == index and before[uid] or {from = index}
            end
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
            if far > 0 and far <= 8 then ways[#ways+1] = {unit = unit, site = site, rate = site.worth / (far + 2) * (aimed[unit:GetID()] == site.index and 1.6 or 1)} end
        end
    end
    table.sort(ways, function(a, b)
        if a.rate ~= b.rate then return a.rate > b.rate end
        if a.site.index ~= b.site.index then return a.site.index < b.site.index end
        return a.unit:GetID() < b.unit:GetID()
    end)
    local tried, busy = {}, fled
    for _, way in ipairs(ways) do
        local uid = way.unit:GetID()
        if not way.site.taken and (tried[uid] or 0) < 3 and peril(player, way.site.plot) < 0.12 then
            local steps = stepsTo(player, way.unit, way.site.index, busy, marks[uid].first)
            tried[uid] = steps and 3 or (tried[uid] or 0) + 1
            if steps then
                way.site.taken, busy[steps[#steps]], aim[uid], marks[uid].first = true, true, way.site.index, steps[1]
                local there = steps[#steps] == way.site.index
                orders[#orders+1] = {unit = uid, steps = steps, plot = way.site.index, build = there and madeOf(player, way.site.plot) or nil}
            end
        end
    end
    return orders
end
end
