-- The built subscriber report, with the city orders fixture and the power panel.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_cities_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal function gets%("))
file:close()
local direct, info, rows, constant = assert(loadstring(setup .. "\n" .. [[
local town = city
city = function(id, spec)
    local result = town(id, spec)
    if spec.power then result.GetPower = constant(spec.power) end
    return result
end
return direct, info, rows, constant
]]))()
local ZONE, GROUND, ORBIT = "PROJECT_ENHANCE_DISTRICT_INDUSTRIAL_ZONE", "PROJECT_TERRESTRIAL_LASER", "PROJECT_ORBITAL_LASER"
local LAB, FACTORY, LIBRARY = "BUILDING_RESEARCH_LAB", "BUILDING_FACTORY", "BUILDING_LIBRARY"
info.Buildings_XP2 = rows("BuildingType", {{BuildingType = LAB, RequiredPower = 3},
    {BuildingType = FACTORY, RequiredPower = 2}})
local function power(need, free, temporary, powered, active)
    return {GetRequiredPower = constant(need), GetFreePower = constant(free), GetTemporaryPower = constant(temporary),
        IsFullyPowered = constant(powered), IsFullyPoweredByActiveProject = constant(active)}
end
local dark = power(10, 2, 3, false, false)
local function launch(change)
    local spec = {built = {LAB, FACTORY}, has = {"DISTRICT_SPACEPORT", "DISTRICT_INDUSTRIAL_ZONE"},
        can = {GROUND, ZONE, LIBRARY}, power = dark}
    for k, v in pairs(change or {}) do spec[k] = v end
    return spec
end
local function want(spec, expected)
    local got = direct({launch(spec)}, {job = "LASER", count = 4})[1]
    assert(got == expected, tostring(got) .. " instead of " .. tostring(expected))
end
want({}, ZONE)
want({now = GROUND}, ZONE)
want({now = ZONE}, nil)
want({now = ZONE, power = power(10, 2, 3, true, true)}, nil)
want({power = power(10, 5, 5, true, false)}, GROUND)
want({power = power(10, 3, 2, true, false)}, GROUND)
want({power = power(5, 0, 0, false, false)}, GROUND) -- buildings alone
want({power = power(9, 0, 0, false, false)}, GROUND) -- less than a station
want({power = power(10, 1, nil, false, false)}, GROUND)
want({power = power(10, 1, 0, nil, nil)}, GROUND)
want({power = false}, GROUND)
want({can = {GROUND, LIBRARY}, ever = {ZONE}}, GROUND)
want({can = {ORBIT, GROUND, ZONE}}, ORBIT)
want({now = ORBIT}, nil)
want({can = {ZONE, LIBRARY}}, LIBRARY)
local orders = direct({launch(), launch({power = power(15, 1, 0, true, false)}), launch({now = ORBIT})},
    {job = "LASER", count = 4, support = "GUARD"})
assert(orders[1] == ZONE and orders[2] == GROUND and not orders[3], "only power this city's stations")
assert(not direct({launch({now = GROUND})}, {job = "LAUNCH", count = 4})[1], "only during the flight")
info.Buildings_XP2 = nil
want({}, GROUND)
print("ok: power for laser stations")
