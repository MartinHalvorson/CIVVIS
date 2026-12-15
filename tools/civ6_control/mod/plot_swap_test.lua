-- Exercise the shipped order dispatcher, including refusals after planning.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local function stub()
    return setmetatable({}, { __index = function() return stub() end,
        __call = function() return stub() end, __newindex = function() end })
end
setmetatable(_G, { __index = function() return stub() end })
Automation = { Log = function() end }
Game = { GetLocalPlayer = function() return 0 end, GetCurrentGameTurn = function() return 33 end }
CityCommandTypes = { SWAP_TILE_OWNER = 31, PARAM_SWAP_TILE_OWNER = "swap", PARAM_X = "x", PARAM_Y = "y" }
CityCommandResults = { PLOTS = "plots" }
local current, worked, workers, district, owner = 5, false, 0, -1, 0
local cities = {}
for _, id in ipairs({ 5, 9 }) do
    cities[id] = {
        GetOwner = function() return 0 end, GetID = function() return id end,
        GetCitizens = function() return { IsPlotWorked = function(_, x, y)
            assert(id == 5 and x == 11 and y == 7)
            return worked
        end } end,
    }
end
local player = { GetCities = function() return { FindID = function(_, id) return cities[id] end } end }
local plot = { GetIndex = function() return 67 end, GetOwner = function() return owner end,
    GetDistrictType = function() return district end, GetWorkerCount = function() return workers end }
Map = { GetPlot = function(x, y) if x == 11 and y == 7 then return plot end end }
Cities = { GetPlotPurchaseCity = function(p) assert(p == plot); return cities[current] end }
local requests, targets, allowed, throws = 0, { 2, 67, 41 }, true, false
local function check(actor, command, params)
    assert(actor == cities[9] and command == 31 and params.swap == true)
    assert(params.x == 11 and params.y == 7)
end
CityManager = {
    GetCommandTargets = function(actor, command, params)
        assert(actor == cities[9] and command == 31 and params.swap == true)
        assert(params.x == nil and params.y == nil)
        return { plots = targets }
    end,
    CanStartCommand = function(...) check(...); return allowed end,
    RequestCommand = function(...)
        check(...)
        if throws then error("host refused") end
        requests = requests + 1
    end,
}
assert(pcall(assert(loadfile(here .. "/CivvisControlAgent.lua"))))
local apply = assert(rawget(_G, "CivvisApplyOrder"))
local function swap(verb)
    return apply(player, 0, { kind = "swap_plot", subject = "9", verb = verb or "FROM=5",
        x = "11", y = "7" }, 33)
end
local sent, why = swap()
assert(sent and why == "plot_swap_requested" and requests == 1, tostring(why))
assert(not swap("FROM=9") and not swap("FROM=8") and not swap("5"))
owner = 1; assert(not swap()); owner = 0
current = 9; assert(not swap()); current = 5
worked = true; assert(not swap()); worked = nil; assert(not swap()); worked = false
workers = 1; assert(not swap()); workers = 0
district = 2; assert(not swap()); district = -1
targets = { 41 }; assert(not swap()); targets = nil; assert(not swap()); targets = { 67 }
allowed = false; assert(not swap()); allowed = true
throws = true; assert(not swap())
assert(requests == 1)
print("The native swap command requires a still idle, owned and offered tile.")
