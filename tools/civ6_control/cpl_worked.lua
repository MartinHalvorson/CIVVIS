-- Read a single private sample. A front-line Settler can move on turn
-- one, so record where the capital actually went and which tile it works.
local function recordCplIncome(count, minorStarts, emit)
    local function record(slot)
        local cities = Players[slot]:GetCities()
        local row = {"CPLINCOME", 2, slot}
        if cities:GetCount() == 0 then
            row[#row + 1] = "unsettled"
        else
            assert(cities:GetCount() == 1, "multiple opening cities")
            for _, city in cities:Members() do
                local x, y = city:GetX(), city:GetY()
                assert(city:GetPopulation() == 1, "unexpected opening population")
                local worked = nil
                for _, index in pairs(Map.GetCityPlots():GetPurchasedPlots(city)) do
                    local tile = Map.GetPlotByIndex(index)
                    if (tile:GetX() ~= x or tile:GetY() ~= y) and tile:GetWorkerCount() > 0 then
                        assert(not worked and tile:GetWorkerCount() == 1, "multiple worked plots")
                        worked = tile
                    end
                end
                row[4], row[5] = x, y
                -- A new city can leave its only citizen idle for a turn.
                row[6], row[7] = -1, -1
                if worked then row[6], row[7] = worked:GetX(), worked:GetY() end
                -- Integer ten-thousandths keep the log independent of locale.
                for _, k in ipairs({YieldTypes.FOOD, YieldTypes.PRODUCTION, YieldTypes.GOLD,
                                    YieldTypes.SCIENCE, YieldTypes.CULTURE, YieldTypes.FAITH}) do
                    row[#row + 1] = math.floor(city:GetYield(k) * 10000 + 0.5)
                end
            end
        end
        emit(table.concat(row, " "))
    end
    for slot = 0, count - 1 do record(slot) end
    for slot in pairs(minorStarts()) do record(slot) end
end

local function watchCplIncome(count, minorStarts, emit)
    local taken = false
    local function sample()
        if taken or Game.GetCurrentGameTurn() ~= 2 then return end
        taken = true
        if pcall(recordCplIncome, count, minorStarts, emit) then
            emit("CPLINCOME complete")
        else
            emit("CPLINCOME incomplete")
        end
    end
    Events.TurnBegin.Add(sample)
    Events.PlayerTurnActivated.Add(sample)
end
