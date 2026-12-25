-- Exercise the orders in the subscriber files, including the call from
-- gameplay into the interface. Run from the repository root with lua5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local fixture = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(fixture:read("*a"):match("^(.-)\nlocal h = world%(%)"))
fixture:close()
local report, game = assert(loadstring(setup .. "\nreturn report, script"))()
assert(game:find('ui.CivvisRivalsSpaceCrew or function() end, id, choice.job, choice.support', 1, true))
assert(report:find("ExposedMembers.CivvisRivalsSpaceCrew = spaceCrew", 1, true))
assert(report:find("ExposedMembers.CivvisRivalsSpaceCrew = nil", 1, true))
local text = report:match("(local function read%(.-\nend\n)") ..
    report:match("(local function unitInfo%(.-\nend\n)") ..
    report:match("(local function padRoute%(.-local function spaceCrew%(.-\nend\n)")
local function fixed(v) return function() return v end end
local function group(list) return {Members = function() return ipairs(list) end} end

local function trial(options)
    local info = {
        Buildings = {BUILDING_GOV_SCIENCE = {Index = 17}}, Districts = {DISTRICT_SPACEPORT = {Index = 8}},
        Units = {[1] = {UnitType = "UNIT_BUILDER"}, [2] = {UnitType = "UNIT_MILITARY_ENGINEER"}},
        UnitCommands = {UNITCOMMAND_PROJECT_PRODUCTION = {Hash = -251}},
        Projects = {[-16] = {SpaceRace = true}, [-19] = {SpaceRace = false}}}
    if options.base then info.UnitCommands, info.Buildings = nil, {} end
    local taken, orders = {}, {}
    local function plot(x)
        return {GetX = fixed(x), GetY = fixed(21), GetIndex = fixed(100+x),
            GetOwner = fixed(options.foreign == x and 5 or 3), IsWater = fixed(options.sea == x)}
    end
    local function city(x, society)
        local ports = group(society and {} or {{GetType = fixed(8), IsComplete = fixed(not options.unfinished),
            GetX = fixed(x), GetY = fixed(21)}})
        ports.IsPillaged = function(_, index) assert(index == 8) return options.ruined end
        return {GetBuildings = fixed({
            HasBuilding = function(_, index) assert(index == 17) return society and not options.absent end,
            IsPillaged = fixed(options.pillaged)}), GetDistricts = fixed(ports), GetBuildQueue = fixed({
            GetCurrentProductionTypeHash = fixed(options.other and -19 or -16),
            GetTurnsLeft = fixed(options.left or 4)})}
    end
    local cities = {city(9, true), city(4, false)}
    if options.second then cities[3] = city(5, false) end
    local units = {}
    for i, spec in ipairs(options.builders or {{4, 3}}) do
        units[i] = {id = i, GetType = fixed(spec[3] or 1), GetBuildCharges = fixed(spec[2]), GetMovesRemaining = fixed(spec[4] or 2),
            GetX = fixed(spec[1]), GetY = fixed(21), IsDead = fixed(options.dead), IsEmbarked = fixed(options.afloat)}
    end
    local player = {GetCities = fixed(group(cities)), GetUnits = fixed(group(units))}
    local function took(unit, order)
        assert(not taken[unit], "a second use of a Builder")
        taken[unit] = true
        orders[#orders+1] = order .. unit.id
    end
    local manager = {
        CanStartCommand = function(unit, hash, show, reasons)
            assert(unit:GetType() == 1 and hash == -251 and show == false and reasons == true)
            return not options.refused
        end,
        RequestCommand = function(unit, hash, ...)
            assert(hash == -251 and select("#", ...) == 0)
            took(unit, "boost")
            for key, value in pairs(unit) do
                if type(value) == "function" then unit[key] = function() error("a consumed unit") end end
            end
        end,
        GetReachableMovement = fixed(options.far and {101, 102} or {102, 103, 104, 105}),
        GetMoveToPathEx = function(unit, goal)
            if options.noPath then return end
            return {plots = {unit:GetX()+100, 103, options.short and 103 or goal}}
        end,
        CanStartOperation = function(unit, move, origin, params)
            assert(move == 67 and origin == nil and params.y == 21 and params.x >= 4)
            return not options.blocked
        end,
        RequestOperation = function(unit, move, params)
            assert(move == 67 and params.y == 21)
            took(unit, "to" .. params.x .. "#")
        end}
    local env = {Players = {[3] = player}, GameInfo = info, UnitManager = manager,
        eligible = function(who) return who == player and not options.uncontrolled end,
        PlayersVisibility = {[3] = {IsVisible = function(_, x) return x ~= options.fog end}},
        UnitOperationTypes = {MOVE_TO = 67, PARAM_X = "x", PARAM_Y = "y"},
        Map = {GetPlot = plot, GetPlotByIndex = function(index) return plot(index-100) end}}
    local call = assert(loadstring(text .. "return spaceCrew"))
    setfenv(call, setmetatable(env, {__index = _G}))
    call()(3, options.job or "LAUNCH", options.support)
    return table.concat(orders, ",")
end
assert(trial({}) == "boost1")
assert(trial({job = "LASER", second = true, builders = {{4, 1}, {5, 3}}}) == "boost1,boost2")
assert(trial({job = "RESEARCH", builders = {{2, 2}, {2, 5}}}) == "to4#2")
assert(trial({second = true, builders = {{2, 2}, {4, 5}}}) == "boost2,to5#1")
assert(trial({second = true, builders = {{2, 1}}}) == "to4#1")
for _, options in ipairs({{job = "PORT"}, {base = true}, {absent = true}, {pillaged = true}, {ruined = true},
    {unfinished = true}, {other = true}, {left = 1}, {left = -1}, {dead = true}, {afloat = true},
    {builders = {{4, 0}}}, {builders = {{4, 4, 2}}}, {uncontrolled = true}, {refused = true}}) do
    assert(trial(options) == "")
end
for _, options in ipairs({{noPath = true}, {short = true}, {far = true}, {blocked = true}, {foreign = 3},
    {fog = 3}, {sea = 3}, {support = "GUARD"}, {support = "SCREEN"}, {left = 2}}) do
    options.builders = {{2, 3}}
    assert(trial(options) == "")
end
assert(trial({builders = {{2, 3, 1, 0}}}) == "")
print("ok: Builders help launch projects")
