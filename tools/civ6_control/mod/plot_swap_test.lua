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
local mode, fail = nil, nil
UI = { GetInterfaceModeParameter = function(key)
    assert(key == "swap")
    return mode
end }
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
    assert(actor == cities[9] and command == 31 and params.swap == mode)
    assert(params.x == 11 and params.y == 7)
end
CityManager = {
    GetCommandTargets = function(actor, command, params)
        assert(actor == cities[9] and command == 31 and params.swap == mode)
        assert(params.x == nil and params.y == nil)
        if fail == "targets" then error("no targets") end
        if fail == "absent" then return nil end
        return { plots = targets }
    end,
    CanStartCommand = function(...)
        check(...)
        if fail == "can" then error("no check") end
        return allowed
    end,
    RequestCommand = function(...)
        check(...)
        if throws then error("host refused") end
        requests = requests + 1
    end,
}
assert(pcall(assert(loadfile(here .. "/CivvisControlAgent.lua"))))
local apply = assert(rawget(_G, "CivvisApplyOrder"))
local offered = assert(CivvisTiles.offeredSwaps)
Map.GetPlotByIndex = function(index)
    if index == 2 then return nil end
    return {
        GetX = function() return index % 8 end,
        GetY = function() return math.floor(index / 8) end,
    }
end
local list = offered(cities[9], 0, 6)
assert(#list == 2 and list[1][1] == 1 and list[1][2] == 5)
assert(list[2][1] == 3 and list[2][2] == 8)
assert(offered(cities[9], 1, 6) == nil and offered(cities[9], 0, 7) == nil)
for _, failure in ipairs({ "absent", "targets" }) do
    fail = failure
    assert(#offered(cities[9], nil, 1) == 0)
end
fail = nil
assert(requests == 0)
local function swap(verb)
    return apply(player, 0, { kind = "swap_plot", subject = "9", verb = verb or "FROM=5",
        x = "11", y = "7" }, 33)
end
local sent, why = swap()
assert(sent and why == "plot_swap_requested" and requests == 1, tostring(why))
for _, parameter in ipairs({ false, true, 5 }) do
    mode = parameter
    assert(swap())
end
mode = nil
UI = {}
assert(swap() and requests == 5)
assert(not swap("FROM=9") and not swap("FROM=8") and not swap("5"))
owner = 1; assert(not swap()); owner = 0
current = 9; assert(not swap()); current = 5
worked = true; assert(not swap()); worked = nil; assert(not swap()); worked = false
workers = 1; assert(not swap()); workers = 0
district = 2; assert(not swap()); district = -1
local function expectRefusal(reason)
    local accepted, detail = swap()
    assert(not accepted and detail == reason, tostring(detail))
end
targets = { 41 }; expectRefusal("plot_swap_not_offered")
targets = nil; expectRefusal("plot_swap_not_offered")
assert(#offered(cities[9], 0, 1) == 0)
targets = { 67 }
fail = "absent"; expectRefusal("plot_swap_not_offered")
fail = "targets"; expectRefusal("plot_swap_targets_unavailable")
fail = "can"; expectRefusal("plot_swap_check_unavailable")
fail = nil
allowed = false; assert(not swap()); allowed = true
throws = true; expectRefusal("plot_swap_request_unavailable")
assert(requests == 5)
print("The native swap command requires a still idle, owned and offered tile.")
