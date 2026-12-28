-- Uncast private observer only. Keep the grid off the order channel and
-- away from all players. Archive it once, before autoplay moves a Settler.
local function recordCplGrid(emit)
    local width, height = Map.GetGridSize()
    local wrap = Map.GetAdjacentPlot(0, math.floor(height / 2), DirectionTypes.DIRECTION_WEST) ~= nil
    emit("CPLGRID 1 " .. width .. " " .. height .. " " .. (wrap and 1 or 0))
    local seen = {}
    local function kind(id, field, entries, key)
        if id < 0 then return -1 end
        local code = field .. " " .. id
        if not seen[code] then
            local row = entries[id]
            if not row or not row[key] then error("unknown grid type " .. code) end
            emit("CPLTYPE " .. code .. " " .. row[key])
            seen[code] = true
        end
        return id
    end
    local function bit(yes, mask)
        return yes and mask or 0
    end
    -- Each shared edge has one holder. East, southeast and southwest
    -- are the first three edge directions in the simulator.
    local function edges(plot, edge)
        return bit(plot["IsWOf" .. edge](plot), 1)
            + bit(plot["IsNWOf" .. edge](plot), 2)
            + bit(plot["IsNEOf" .. edge](plot), 4)
    end
    for first = 0, width * height - 1, 12 do
        local pack = {"CPLTILES", first}
        for i = first, math.min(first + 11, width * height - 1) do
            local plot = Map.GetPlotByIndex(i)
            if plot:GetY() * width + plot:GetX() ~= i then error("unexpected grid order") end
            local flags = bit(plot:IsRiver(), 1) + bit(plot:IsLake(), 2) + bit(plot:IsFreshWater(), 4)
                + bit(plot:IsWater(), 8) + bit(plot:IsImpassable(), 16)
            local fields = {
                kind(plot:GetTerrainType(), "t", GameInfo.Terrains, "TerrainType"),
                kind(plot:GetFeatureType(), "f", GameInfo.Features, "FeatureType"),
                kind(plot:GetResourceType(), "r", GameInfo.Resources, "ResourceType"),
                plot:GetResourceCount(), plot:GetContinentType(),
                edges(plot, "River"), edges(plot, "Cliff"), flags,
                TerrainManager.GetCoastalLowlandType(plot),
                kind(plot:GetImprovementType(), "i", GameInfo.Improvements, "ImprovementType")
            }
            pack[#pack + 1] = table.concat(fields, ",")
        end
        emit(table.concat(pack, " "))
    end
    emit("CPLGRIDEND " .. width * height)
end

-- One ordered record per native seat. A minor whose Settler has already
-- founded its city reports that city center in place of a second Settler.
local function recordCplArmy(player)
    local pieces = {}
    local function place(kind, piece)
        pieces[#pieces + 1] = kind .. "@" .. piece:GetX() .. ":" .. piece:GetY()
    end
    for _, unit in player:GetUnits():Members() do
        place(GameInfo.Units[unit:GetType()].UnitType, unit)
    end
    for _, city in player:GetCities():Members() do
        place("CITY", city)
    end
    table.sort(pieces)
    return table.concat(pieces, ",")
end
