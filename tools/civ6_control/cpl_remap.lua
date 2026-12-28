-- Read-only private host check. Nothing here passes a route or a coordinate to a player.
-- Use the full, two-point settler and no embarkation, roads, bridges or leader bonuses.
-- GameplayDB Units.UNIT_SETTLER, Terrains.MovementCost, Features.MovementChange,
-- Features.Settlement and GlobalParameters MOVEMENT_RIVER_COST / CITY_MIN_RANGE.
local CplRemap = {}

local function apart(a, b)
    return Map.GetPlotDistance(a:GetX(), a:GetY(), b:GetX(), b:GetY()) > 3
end

local function space(plot, occupied)
    for _, other in ipairs(occupied) do
        if not apart(plot, other) then return false end
    end
    return true
end

-- Count the movement already spent from turn one. A step costing more
-- than what remains waits for a fresh turn. A full unit can take a single
-- costly step. Founding needs movement left, so the cutoff is 13, not 14.
local function arrive(spent, cost)
    if cost <= 1 then return spent + 1 end
    return spent + spent % 2 + 2
end

local function routeSites(origin, occupied)
    local queue, best, sites = {}, {}, {}
    -- Even before the first city is founded, route around the other starts.
    for _, plot in ipairs(occupied) do best[plot:GetIndex()] = 0 end
    for i = 0, 13 do queue[i] = {} end
    queue[0][1] = {plot=origin}
    best[origin:GetIndex()] = 0
    for spent = 0, 13 do
        for _, entry in ipairs(queue[spent]) do
            local plot = entry.plot
            if best[plot:GetIndex()] == spent then
                if entry.settle and space(plot, occupied) then
                    sites[#sites + 1] = {plot=plot, turn=math.floor(spent / 2) + 1}
                end
                if spent < 13 then
                    for dir = 0, 5 do
                        local to = Map.GetAdjacentPlot(plot:GetX(), plot:GetY(), dir)
                        if to and not to:IsWater() and not to:IsImpassable() and to:GetOwner() < 0 then
                            local index = to:GetIndex()
                            if not best[index] or best[index] > spent + 1 then
                                local ground = GameInfo.Terrains[to:GetTerrainType()]
                                local feature = GameInfo.Features[to:GetFeatureType()]
                                local cost = ground.MovementCost + (feature and feature.MovementChange or 0)
                                if plot:IsRiverCrossingToPlot(to) then cost = cost + 2 end
                                local nextSpent = arrive(spent, cost)
                                if nextSpent <= 13 and (not best[index] or nextSpent < best[index]) then
                                    best[index] = nextSpent
                                    local nextQueue = queue[nextSpent]
                                    local settle = not feature or ((feature.Settlement == true or feature.Settlement == 1)
                                        and not (feature.NaturalWonder == true or feature.NaturalWonder == 1))
                                    nextQueue[#nextQueue + 1] = {plot=to, settle=settle}
                                end
                            end
                        end
                    end
                end
            end
        end
    end
    return sites
end

-- The closest individually legal locations can crowd one another.
-- Find a compatible set, including non-greedy choices.
local function choose(sites, remaining, offset, taken)
    if remaining == 0 then
        local proof = {}
        for _, site in ipairs(taken) do
            proof[#proof + 1] = site.plot:GetX() .. ":" .. site.plot:GetY() .. ":" .. site.turn
        end
        return table.concat(proof, ",")
    end
    for i = offset, #sites - remaining + 1 do
        local ok = true
        for _, other in ipairs(taken) do
            if not apart(sites[i].plot, other.plot) then ok = false; break end
        end
        if ok then
            taken[#taken + 1] = sites[i]
            local answer = choose(sites, remaining - 1, i + 1, taken)
            if answer then return answer end
            taken[#taken] = nil
        end
    end
end

function CplRemap.expansion(origin, occupied, cities)
    if not origin or origin:IsWater() then return "review" end
    return choose(routeSites(origin, occupied), cities - 1, 1, {}) or "review"
end

-- Record losses for review. Population change alone cannot identify the
-- cause. Base/Assets/UI/TutorialUIRoot.lua:1984 gives the event signature.
function CplRemap.watch(count, emit)
    local population = {}
    local function changed(slot, city, value)
        local turn = Game.GetCurrentGameTurn()
        if turn > 10 or slot < 0 or slot >= count then return end
        local capital = Players[slot]:GetCities():GetCapitalCity()
        if not capital or capital:GetID() ~= city then return end
        local previous = population[slot]
        if value == 1 and previous and previous.city == city and previous.value > 1 then
            emit("CPLLOSS " .. turn .. " " .. slot)
        end
        population[slot] = {city=city, value=value}
    end
    Events.CityPopulationChanged.Add(changed)
    Events.TurnBegin.Add(function()
        local turn = Game.GetCurrentGameTurn()
        if turn > 11 then return end
        if turn == 11 then emit("CPLREVIEW complete"); return end
        for slot = 0, count - 1 do
            local capital = Players[slot]:GetCities():GetCapitalCity()
            if capital then changed(slot, capital:GetID(), capital:GetPopulation()) end
        end
    end)
end
