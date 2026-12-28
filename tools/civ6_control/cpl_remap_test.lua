-- Exercise the actual observer helper on small deterministic map graphs.
local root = assert(arg[0]:match("^(.*[/\\])"))
local file = assert(io.open(root .. "cpl_remap.lua", "r"))
local remap = assert((loadstring or load)(file:read("*a") .. "\nreturn CplRemap"))()
file:close()
GameInfo = {
    Terrains={[0]={MovementCost=1}, [1]={MovementCost=2}},
    Features={[0]={MovementChange=1, Settlement=true}, [1]={MovementChange=0, Settlement=false}},
}
local plots = {}
local function line(left, right)
    plots = {}
    for x = left, right do
        plots[x] = {
            GetIndex=function() return x end, GetX=function() return x end, GetY=function() return 0 end,
            GetOwner=function(p) return p.owner or -1 end, IsWater=function(p) return p.wet end,
            IsImpassable=function(p) return p.wall end, IsRiverCrossingToPlot=function(p) return p.river end,
            GetTerrainType=function(p) return p.terrain or 0 end, GetFeatureType=function(p) return p.feature or -1 end,
        }
    end
end
Map = {
    GetAdjacentPlot=function(x, _, dir)
        if dir == 0 then return plots[x + 1] elseif dir == 3 then return plots[x - 1] end
    end,
    GetPlotDistance=function(ax, _, bx) return math.abs(ax - bx) end,
}
local function check(n, second)
    return remap.expansion(plots[0], {plots[0], second}, n)
end
line(0, 12)
assert(check(4) == "4:0:3,8:0:5,12:0:7")
assert(check(4, plots[12]) == "review" and check(3, plots[12]) ~= "review")
plots[4].wet = true
assert(check(3) == "review")
plots[4].wet = false
plots[5].wall = true
assert(check(3) == "review")
plots[5].wall = false
plots[2].owner = 0
assert(check(3) == "review")
line(0, 13)
plots[4].feature = 1
assert(check(4) == "5:0:3,9:0:5,13:0:7")
plots[2].terrain = 1
assert(check(4) == "review")
line(0, 12)
plots[0].river = true
assert(check(4) == "4:0:3,8:0:5,12:0:7")
plots[1].terrain, plots[1].feature = 1, 0
assert(check(4) ~= "review") -- a full unit can enter a three-point tile
plots[1].river = true
assert(check(4) == "review")
line(0, 7)
assert(check(3) == "review") -- four individual sites, no compatible pair
line(0, 8)
plots[8].feature = 1
assert(check(3) == "review")
plots[8].feature = nil
assert(check(3) ~= "review")
local turn, events, changed, tick = 1, {}
Game = {GetCurrentGameTurn=function() return turn end}
Events = {
    CityPopulationChanged={Add=function(fn) changed=fn end},
    TurnBegin={Add=function(fn) tick=fn end},
}
local capital = {GetID=function() return 14 end, GetPopulation=function() return 2 end}
Players = {[0]={GetCities=function() return {GetCapitalCity=function() return capital end} end}}
remap.watch(1, function(value) events[#events + 1] = value end)
tick()
changed(0, 15, 1)
changed(8, 14, 1)
assert(#events == 0)
turn = 10
changed(0, 14, 1)
changed(0, 14, 1)
assert(#events == 1 and events[1] == "CPLLOSS 10 0")
turn = 11
tick()
changed(0, 14, 2)
changed(0, 14, 1)
assert(#events == 2 and events[2] == "CPLREVIEW complete")
print("CPL expansion and population checks passed")
