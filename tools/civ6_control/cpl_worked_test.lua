-- One reading survives both callbacks. Malformed plots leave an explicit gap.
local root = assert(arg[0]:match("^(.*[/\\])"))
local f = assert(io.open(root .. "cpl_worked.lua", "r"))
local watch = assert((loadstring or load)(f:read("*a") .. "\nreturn watchCplIncome"))()
f:close()
local turn, before, activated, log = 1, nil, nil, {}
Game = {GetCurrentGameTurn = function() return turn end}
Events = {TurnBegin = {Add = function(cb) before = cb end},
          PlayerTurnActivated = {Add = function(cb) activated = cb end}}
local function fixed(value) return function() return value end end
local function tile(x, n)
    return {GetX = fixed(x), GetY = fixed(1), GetWorkerCount = fixed(n)}
end
local city = tile(8, 1)
local plots = {tile(7, 0), city, tile(9, 1)}
Map = {GetCityPlots = fixed({GetPurchasedPlots = fixed({1,2,3})}),
       GetPlotByIndex = function(i) return plots[i] end}
YieldTypes = {FOOD = 0, PRODUCTION = 2, GOLD = 1, SCIENCE = 3, CULTURE = 4, FAITH = 5}
city.GetYield = function(_, k) return ({3, 7, 2.5, 2.5, 1.296875, 0})[k+1] end
city.GetPopulation = fixed(1)
local function player(list)
    return {GetCities = fixed({GetCount = fixed(#list), Members = function() return ipairs(list) end})}
end
Players = {[0] = player({}), [12] = player({city})}
local function setup()
    watch(1, fixed({[12]=true}), function(line) log[#log+1] = line end)
end
setup()
before()
assert(#log == 0)
turn = 2
activated(0)
before()
assert(#log == 3)
assert(log[1] == "CPLINCOME 2 0 unsettled")
assert(log[2] == "CPLINCOME 2 12 8 1 9 1 30000 25000 70000 25000 12969 0")
assert(log[3] == "CPLINCOME complete")
plots[1] = tile(7, 1)
setup()
before()
activated(1)
assert(#log == 5 and log[5] == "CPLINCOME incomplete")
-- One idle citizen is recorded and keeps the rest of the sample.
plots[1], plots[3] = tile(7, 0), tile(9, 0)
setup()
before()
assert(#log == 8)
assert(log[7] == "CPLINCOME 2 12 8 1 -1 -1 30000 25000 70000 25000 12969 0")
assert(log[8] == "CPLINCOME complete")
print("CPL income observer passed")
