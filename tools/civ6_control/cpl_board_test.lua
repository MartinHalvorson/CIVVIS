-- Exercise the standalone private recorder in a Lua 5.1 UI.
local root = assert(arg[0]:match("^(.*[/\\])"))
local file = assert(io.open(root .. "cpl_board.lua", "r"))
local record, army = assert((loadstring or load)(file:read("*a") .. "\nreturn recordCplGrid, recordCplArmy"))()
file:close()
local function fixed(value) return function() return value end end
GameInfo = {
    Terrains = {[0] = { TerrainType = "TERRAIN_GRASS" }},
    Resources = {[3] = { ResourceType = "RESOURCE_IRON" }},
    Features = {[9] = { FeatureType = "FEATURE_FOREST" }},
    Improvements = {[6] = { ImprovementType = "IMPROVEMENT_GOODY_HUT" }}
}
DirectionTypes = { DIRECTION_WEST = 4 }
TerrainManager = { GetCoastalLowlandType = fixed(-1) }
local function plot(i)
    return {
        GetX = fixed(i % 5), GetY = fixed(math.floor(i / 5)),
        IsRiver = fixed(i == 0), IsLake = fixed(false), IsFreshWater = fixed(i == 0),
        IsWater = fixed(false), IsImpassable = fixed(false),
        GetTerrainType = fixed(0), GetFeatureType = fixed(i == 0 and 9 or -1),
        GetResourceType = fixed(i == 14 and 3 or -1), GetResourceCount = fixed(i == 14 and 2 or 0),
        GetContinentType = fixed(1), GetImprovementType = fixed(i == 7 and 6 or -1),
        IsWOfRiver = fixed(i == 0), IsNWOfRiver = fixed(false), IsNEOfRiver = fixed(true),
        IsWOfCliff = fixed(false), IsNWOfCliff = fixed(true), IsNEOfCliff = fixed(false)
    }
end
Map = {
    GetGridSize = function() return 5, 3 end,
    GetAdjacentPlot = function(x, _, edge)
        assert(x == 0 and edge == DirectionTypes.DIRECTION_WEST)
        return plot(4)
    end,
    GetPlotByIndex = plot
}
local lines = {}
record(function(line) lines[#lines + 1] = line end)
assert(#lines == 8)
assert(lines[1] == "CPLGRID 1 5 3 1" and lines[8] == "CPLGRIDEND 15")
assert(lines[2] == "CPLTYPE t 0 TERRAIN_GRASS" and lines[3] == "CPLTYPE f 9 FEATURE_FOREST")
assert(lines[4] == "CPLTYPE i 6 IMPROVEMENT_GOODY_HUT")
assert(lines[5]:find("CPLTILES 0 0,9,-1,0,1,5,2,5,-1,-1", 1, true))
assert(lines[6] == "CPLTYPE r 3 RESOURCE_IRON")
assert(lines[7]:find("CPLTILES 12 ", 1, true) and lines[7]:find("0,-1,3,2,1,4,2,0,-1,-1", 1, true))
GameInfo.Resources[3] = nil
assert(not pcall(record, function() end))
print("CPL grid recorder passed")


local function pieces(rows)
    return { Members = function() return ipairs(rows) end }
end
local function piece(id, x, y)
    return { GetType = fixed(id), GetX = fixed(x), GetY = fixed(y) }
end
GameInfo.Units = { [2] = {UnitType = "UNIT_SETTLER"}, [3] = {UnitType = "UNIT_WARRIOR"} }
local major = {GetUnits = fixed(pieces({piece(3, 5, 6), piece(2, 6, 6)})), GetCities = fixed(pieces({}))}
assert(army(major) == "UNIT_SETTLER@6:6,UNIT_WARRIOR@5:6")
local minor = {GetUnits = fixed(pieces({piece(3, 8, 9), piece(3, 7, 9)})),
               GetCities = fixed(pieces({piece(0, 8, 9)}))}
assert(army(minor) == "CITY@8:9,UNIT_WARRIOR@7:9,UNIT_WARRIOR@8:9")
