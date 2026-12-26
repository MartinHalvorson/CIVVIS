-- One rival under attack, through the city orders of the built subscriber Lua.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"))
file:close()
local report, constant, rows, group = assert(loadstring(setup .. "\nreturn report, constant, rows, group"))()
local read = assert(report:match("(local function read%(object, method, fallback, %.%.%.%).-\nend\n)"))
local text = assert(report:match("(local [%w, ]*train, [%w, ]*directCities\ndo\n.-\nfunction directCities%(id, lane, job, support[, %w]*%).-\nend\nend\n)"))
local function unit(hash, strength, class, domain)
    return {Hash = hash, RangedCombat = strength, Domain = domain or "DOMAIN_LAND", PromotionClass = class or "PROMOTION_CLASS_RANGED"}
end
local units = rows({unit(101, 25), unit(102, 40), unit(103, 50), unit(104, 60),
    unit(105, 90, "PROMOTION_CLASS_NAVAL_RANGED", "DOMAIN_SEA"), unit(106, 85, "PROMOTION_CLASS_RECON"),
    {Hash = 107, UnitType = "UNIT_SETTLER"}, unit(108, 100, "PROMOTION_CLASS_AIR_FIGHTER", "DOMAIN_AIR")})
for i = 1, #units do units[units[i].Hash] = units[i] end
local info = {Units = units, Districts = rows({{Index = 1, DistrictType = "DISTRICT_CITY_CENTER", CityCenter = true}}),
    Buildings = rows({{BuildingType = "BUILDING_WALLS", OuterDefenseHitPoints = 100},
        {BuildingType = "BUILDING_STATUE_LIBERTY", IsWonder = true}, {BuildingType = "BUILDING_LIGHTHOUSE"}}),
    Projects = {[11] = {SpaceRace = true}, [12] = {SpaceRace = false}, [13] = {OuterDefenseRepair = true}},
    BuildingReplaces = rows(), DistrictReplaces = rows(),
    GameSpeeds = {{}}, Technologies = {}}
local function order(sites, opts)
    opts = opts or {}
    local list, orders = {}, {}
    local cities = group(list)
    cities.GetCount = constant(#sites)
    for i, spec in ipairs(sites) do
        local queue = {GetCurrentProductionTypeHash = constant(spec.now or 0)}
        function queue:CanProduce(what, ever, now)
            assert(what.MilitaryFormationType == 9 and units[what.UnitType])
            if ever then return not spec.hidden end
            assert(ever == false and now == true)
            return not spec.blocked and (spec.allow or 102) == what.UnitType
        end
        function queue:GetTurnsLeft(hash)
            assert(hash == (spec.allow or 102))
            return spec.turns or 3
        end
        list[i] = {GetID = constant(spec.id or i), GetOwner = constant(1), GetBuildQueue = constant(queue), GetDistricts = constant(group({}))}
    end
    local function center(strength)
        return {GetType = constant(1), GetAttackStrength = constant(strength),
            GetMaxDamage = function(_, which) assert(which == 7) return opts.wall or 100 end}
    end
    local centers = {center(opts.strength)}
    if opts.other then centers[2] = center(opts.other) end
    local player = {GetID = constant(1), GetDistricts = constant(group(centers)), GetCities = constant(cities), GetUnits = constant(group({})),
        GetDiplomacy = constant({}), GetTechs = constant({})}
    info.GameSpeeds[1].CostMultiplier = opts.speed or 50
    local f = assert(loadstring(read .. text .. "return directCities"))
    setfenv(f, setmetatable({Players = {[1] = player}, GameInfo = info, DefenseTypes = {DISTRICT_OUTER = 7},
        MilitaryFormationTypes = {STANDARD_MILITARY_FORMATION = 9}, eligible = constant(true),
        PlayerManager = {GetAliveMajors = constant({player})}, GameConfiguration = {GetGameSpeedType = constant(1), GetStartTurn = constant(1)},
        Game = {GetCurrentGameTurn = constant(10), IsVictoryEnabled = constant(false)},
        CityOperationTypes = {BUILD = 8, PARAM_UNIT_TYPE = "unit", PARAM_INSERT_MODE = "mode",
            VALUE_REPLACE_AT = "replace", PARAM_QUEUE_DESTINATION_LOCATION = "place"},
        CityManager = {RequestOperation = function(city, kind, params)
            assert(kind == 8 and params.mode == "replace" and params.place == 0 and params.unit)
            assert(not orders.city, "only one city raises the mark for the whole empire")
            orders.city, orders.unit = city:GetID(), params.unit
        end}}, {__index = _G}))
    f()(1, "holy", opts.job, opts.support or "GUARD")
    return orders.city, orders.unit
end
local alarm = {strength = 25}
local city, kind = order({{turns = 4}, {turns = 2}, {turns = 3}}, alarm)
assert(city == 2 and kind == 102, "take the first Crossbowman the empire can finish")
assert(order({{id = 7}, {id = 4}}, alarm) == 4)
city, kind = order({{turns = 1}, {allow = 103}, {allow = 104, blocked = true}, {allow = 105}, {allow = 106}}, alarm)
assert(city == 2 and kind == 103, "include a civilization's replacement, require a legal land ranged unit")
assert(not order({{now = 102}, {}}, alarm), "already training one")
assert(order({{now = 108}, {}}, alarm) == 2, "a fighter does not raise city fire")
assert(not order({{}}, {strength = 40}), "a past unit already set the mark")
assert(not order({{}, {}}, {strength = 0, other = 40}), "a breach in the first city hides its strength")
assert(not order({{}, {}}, {strength = 40, other = 0}), "a breach in the second city cannot lower the mark")
assert(order({{}, {}}, {strength = 0, other = 25}) == 1, "another city can still fire")
assert(not order({{}}, {strength = 0}), "no usable strike")
assert(not order({{}}, {strength = 35}), "only five points stronger")
assert(not order({{}}, {strength = 25, wall = 0}), "no walls")
assert(not order({{}}, {}), "unknown strength")
assert(not order({{}}, {strength = 25, support = "SCREEN"}), "no emergency")
assert(not order({{}}, {strength = 25, job = "LASER"}), "leave laser orders alone")
assert(not order({{blocked = true}, {hidden = true}, {turns = 0}, {turns = 7}}, alarm))
assert(order({{turns = 7}}, {strength = 25, speed = 100}) == 1)
for _, now in ipairs({1, 2, 3, 11, 13, 101, 107}) do assert(not order({{now = now}}, alarm), "interrupted " .. now) end
assert(order({{now = 12}}, alarm) == 1, "a repeatable project can wait")
print("Workshop rival city strikes passed")
