-- Heroes & Legends: the agent claims Heroes, leads those that work, and calls
-- them back. The host below keeps the mode's rules on a small square map: a claim
-- wants a Monument, a command its place, and a Hero has charges and movement.
-- Run with lua5.1.
local here = arg[0]:match("(.*)/[^/]*$") or "."
local file = assert(io.open(here .. "/CivvisControlAgent.lua"))
local source = file:read("*a"); file:close()

local checks, failures = 0, 0
local function check(name, got, want)
    checks = checks + 1
    if got == want then print("ok " .. name) else
        failures = failures + 1
        print("FAIL " .. name .. ": " .. tostring(got) .. " != " .. tostring(want))
    end
end

local ME, RIVAL, TOWN, OTHER_TOWN, CLAN = 2, 3, 7, 8, 63
local WIDTH, HEIGHT = 40, 24
local LIST = { "ANANSI", "ARTHUR", "BEOWULF", "HERCULES", "HIMIKO", "HIPPOLYTA", "HUNAHPU", "MAUI", "OYA", "SINBAD" }
local COMMANDS = { "RESOURCE_INSPIRE", "COMPLETE_DISTRICT", "DESTROY_DEVELOPMENT", "GRANT_ENVOY",
    "FORCE_LEVY_MILITARY", "CREATE_RANDOM_RESOURCE", "NAVAL_GOLD_RAID", "KILL_WEAKER_UNIT",
    "AREA_DAMAGE_HEAL", "TRANSFORM_UNIT", "RESTORE_UNIT_MOVES" }

-- Rows are found by name, by Hash and by Index, as in the game's database.
local function rows_of(list)
    local found = {}
    for _, row in ipairs(list) do
        for _, key in ipairs({ row.name, row.Hash, row.Index }) do found[key] = row end
    end
    return setmetatable(found, { __call = function()
        local i = 0
        return function() i = i + 1; return list[i] end
    end })
end
local heroes, units, projects, commands = {}, {}, {}, {}
for i, name in ipairs(LIST) do
    local class, kind = "HEROCLASS_" .. name, string.format("UNIT_HERO_%s", name)
    local project = string.format("PROJECT_CREATE_HERO_%s", name)
    heroes[i] = { name = class, HeroClassType = class, Index = i - 1, Hash = 700 + i,
        UnitType = kind, CreationProjectType = project }
    units[i] = { name = kind, UnitType = kind, Index = 40 + i, Hash = 4000 + i,
        Combat = name == "HERCULES" and 36 or name == "HIMIKO" and 0 or 30, RangedCombat = name == "ANANSI" and 30 or 0 }
    projects[i] = { name = project, ProjectType = project, Index = 60 + i, Hash = 6000 + i }
end
projects[#projects + 1] = { name = "PROJECT_DISCOVER_NEXT_HERO", ProjectType = "PROJECT_DISCOVER_NEXT_HERO",
    Index = 90, Hash = 6090 }
projects[#projects + 1] = { name = "PROJECT_CONVERT_ZOMBIES_SCIENCE", ProjectType = "PROJECT_CONVERT_ZOMBIES_SCIENCE",
    Index = 95, Hash = 6095 }
projects[#projects + 1] = { name = "PROJECT_LAUNCH_EARTH_SATELLITE", ProjectType = "PROJECT_LAUNCH_EARTH_SATELLITE",
    Index = 91, Hash = 6091 }
for i, name in ipairs({ "UNIT_WARRIOR", "UNIT_KNIGHT", "UNIT_SETTLER", "UNIT_SWORDSMAN", "UNIT_CATAPULT", "UNIT_SCOUT", "UNIT_QUESTING_KNIGHT" }) do
    units[#units + 1] = { name = name, UnitType = name, Index = i, Hash = 4100 + i,
        Combat = ({ 20, 50, 0, 35, 23, 10, 34 })[i],
        RangedCombat = ({ 0, 0, 0, 0, 35, 0, 0 })[i],
        PromotionClass = ({ "PROMOTION_CLASS_MELEE", "PROMOTION_CLASS_HEAVY_CAVALRY", "", "PROMOTION_CLASS_MELEE",
            "PROMOTION_CLASS_SIEGE", "PROMOTION_CLASS_RECON", "PROMOTION_CLASS_HEAVY_CAVALRY" })[i] }
end
for i, name in ipairs(COMMANDS) do commands[i] = { name = "UNITCOMMAND_" .. name, Index = i, Hash = 9000 + i } end
local progressions = {
    { HeroClassType = "HEROCLASS_HERCULES", EraType = "ERA_CLASSICAL", CombatStrength = 48 },
    { HeroClassType = "HEROCLASS_HERCULES", EraType = "ERA_MEDIEVAL", CombatStrength = 62 },
    { HeroClassType = "HEROCLASS_ANANSI", EraType = "ERA_CLASSICAL", CombatStrength = 28, RangedCombatStrength = 40 },
}

local world, events, env
local function far(x1, y1, x2, y2) return math.max(math.abs(x1 - x2), math.abs(y1 - y2)) end
local function at(x, y) return world.plots[y * WIDTH + x] end
local function plot(x, y, fields)
    for key, value in pairs(fields or {}) do at(x, y)[key] = value end
    return at(x, y)
end
local Plot = { GetX = function(p) return p.x end, GetY = function(p) return p.y end, GetIndex = function(p) return p.index end,
    GetOwner = function(p) return p.owner end, IsWater = function(p) return p.water == true end,
    IsImpassable = function(p) return p.peak == true end, GetImprovementType = function(p) return p.improvement or -1 end,
    GetDistrictType = function(p) return p.district or -1 end }
Plot.__index = Plot
local Unit = { GetID = function(u) return u.id end, GetX = function(u) return u.x end, GetY = function(u) return u.y end,
    GetMovesRemaining = function(u) return u.moves end, GetActionCharges = function(u) return u.charges end,
    GetDamage = function(u) return u.damage or 0 end,
    GetAttacksRemaining = function(u) return u.attacks == nil and 1 or u.attacks end,
    GetMilitaryFormation = function(u) return u.formation or 0 end }
Unit.__index = Unit
local function unit(owner, kind, x, y, fields)
    world.last = world.last + 1
    local made = setmetatable({ id = world.last, owner = owner, kind = kind, x = x, y = y, moves = 3, full = 3, charges = 0 }, Unit)
    for key, value in pairs(fields or {}) do made[key] = value end
    table.insert(world.units, made)
    return made
end
local function members(owner, list)
    local i = 0
    return function()
        repeat i = i + 1 until list[i] == nil or list[i].owner == owner
        if list[i] ~= nil then return i, list[i] end
    end
end
local City = { GetID = function(c) return c.id end, GetX = function(c) return c.x end, GetY = function(c) return c.y end,
    GetDistricts = function(c) return { Members = function() return members(ME, c.districts) end } end,
    GetGold = function() return { GetPurchaseCost = function(_, currency, hash, formation)
        assert(currency == 5 and formation == "standard", "the price is asked as the Hero panel asks it")
        return world.price
    end } end }
City.__index = City
local function city_queue(c)
    return {
        GetCurrentProductionTypeHash = function() return c.now end,
        GetTurnsLeft = function(_, kind)
            if kind == nil then return c.left end
            return math.ceil(world.cost / c.production)
        end,
        GetProjectCost = function() return world.cost end,
        CanProduce = function(_, hash, _, now)
            local row = env.GameInfo.Projects[hash]
            if row == nil then return c.built ~= hash end
            local name = row.ProjectType:match("HERO_(.+)$")
            if not c.monument or c.devoted then return false end
            return name == nil or row.ProjectType == "PROJECT_DISCOVER_NEXT_HERO" or world.known[name] == true
        end,
        GetDistrictCost = function(_, index) return world.district_cost[index] end,
        GetDistrictProgress = function() return 0 end,
    }
end
City.GetBuildQueue = city_queue
local function city(owner, x, y, fields)
    world.last = world.last + 1
    local made = setmetatable({ id = world.last, owner = owner, x = x, y = y, now = 0, left = -1, production = 10,
        monument = true, districts = {} }, City)
    for key, value in pairs(fields or {}) do made[key] = value end
    table.insert(world.cities, made)
    return made
end
local function district(home, x, y, index, complete)
    table.insert(home.districts, { owner = ME, GetX = function() return x end, GetY = function() return y end,
        GetType = function() return index end, IsComplete = function(d) return d.complete end, complete = complete })
    plot(x, y, { district = index, owner = ME })
    return home.districts[#home.districts]
end
local function reset()
    world = { plots = {}, units = {}, cities = {}, last = 100, era = 0, known = {}, claimed = {}, cost = 10, price = 100,
        faith = 0, wars = {}, met = { [TOWN] = true, [OTHER_TOWN] = true }, minors = {}, suzerain = {}, levied = {},
        asked = {}, moves = {}, built = {}, bought = {}, visited = {}, looks = 0,
        district_cost = { [11] = 60, [12] = 300, [13] = 900 }, blocked = {}, enemy_districts = {} }
    for index = 0, WIDTH * HEIGHT - 1 do
        world.plots[index] = setmetatable({ index = index, x = index % WIDTH, y = math.floor(index / WIDTH), owner = -1 }, Plot)
    end
    events = {}
    if env then env.cfg.VictoryLane = "science"; env.K.heroes = env.K.fresh() end
end
local function someone(id)
    return {
        GetID = function() return id end, GetEra = function() return world.era end,
        IsFreeCities = world ~= nil and id == world.free and function() return true end or nil,
        GetUnits = function() return { Members = function() return members(id, world.units) end } end,
        GetCities = function() return {
            Members = function() return members(id, world.cities) end,
            FindID = function(_, wanted)
                for _, c in ipairs(world.cities) do if c.id == wanted and c.owner == id then return c end end
            end,
            GetCapitalCity = function() return world.minors[id] end,
        } end,
        GetInfluence = function() return { GetSuzerain = function() return world.suzerain[id] or -1 end } end,
        GetDiplomacy = function() return { IsAtWarWith = function(_, other) return world.wars[other] == true end,
            HasMet = function(_, other) return world.met[other] == true end } end,
        GetReligion = function() return { GetFaithBalance = function() return world.faith end } end,
    }
end
local function row_of(u) return env.GameInfo.Units[u.kind] end
local function name_of(hash)
    for _, row in ipairs(commands) do if row.Hash == hash then return row.name:sub(13) end end
end
-- The mode's own rules for a command, where the unit stands.
local function allowed(u, hash, params)
    local name, ground = name_of(hash), at(u.x, u.y)
    if u.moves <= 0 then return false end
    if name ~= "RESTORE_UNIT_MOVES" and u.charges < 1 then return false end
    if name == "RESOURCE_INSPIRE" then return ground.resource ~= nil
    elseif name == "COMPLETE_DISTRICT" then
        for _, c in ipairs(world.cities) do for _, d in ipairs(c.districts) do
            if d:GetX() == u.x and d:GetY() == u.y then return not d.complete and u.charges >= 2 end
        end end
    elseif name == "DESTROY_DEVELOPMENT" then
        local ed = world.enemy_districts[u.x .. "," .. u.y]
        return ed ~= nil and ed.complete and not ed.pillaged and world.wars[ed.owner] == true
    elseif name == "GRANT_ENVOY" then
        for id, town in pairs(world.minors) do
            if far(u.x, u.y, town.x, town.y) == 1 then return not world.visited[id] and not (world.refuses == id), id end
        end
    elseif name == "FORCE_LEVY_MILITARY" then
        for id, town in pairs(world.minors) do
            if far(u.x, u.y, town.x, town.y) == 1 then
                return world.suzerain[id] == ME and not world.levied[id], id
            end
        end
    elseif name == "CREATE_RANDOM_RESOURCE" then return ground.owner == -1 and ground.resource == nil and not ground.barren
    elseif name == "AREA_DAMAGE_HEAL" then return true
    elseif name == "TRANSFORM_UNIT" and params ~= nil then
        for _, other in ipairs(world.units) do
            if other.owner == ME and other.id ~= u.id and other.x == params.X and other.y == params.Y
                    and far(u.x, u.y, other.x, other.y) == 1 and row_of(other).Combat > 0 then
                return true, other
            end
        end
    elseif name == "RESTORE_UNIT_MOVES" and params ~= nil then
        if u.restored_turn then return false end
        for _, other in ipairs(world.units) do
            if other.owner == ME and other.id ~= u.id and other.x == params.X and other.y == params.Y
                    and far(u.x, u.y, other.x, other.y) == 1 then
                return true, other
            end
        end
    elseif params ~= nil then
        for _, other in ipairs(world.units) do
            if other.owner ~= ME and other.x == params.X and other.y == params.Y and far(u.x, u.y, other.x, other.y) == 1 then
                return name == "NAVAL_GOLD_RAID" or row_of(other).Combat < 40, other
            end
        end
        local camp = name == "NAVAL_GOLD_RAID" and at(params.X, params.Y).improvement == 77 and far(u.x, u.y, params.X, params.Y) == 1
        return camp, at(params.X, params.Y)
    end
    return false
end
local function carry_out(u, hash, params)
    local can, what = allowed(u, hash, params)
    assert(can, "the game was asked for what it refuses")
    local name, ground = name_of(hash), at(u.x, u.y)
    table.insert(world.asked, name .. (params and (" " .. params.X .. "," .. params.Y) or (" " .. u.x .. "," .. u.y)))
    if name == "RESOURCE_INSPIRE" then ground.resource = nil
    elseif name == "COMPLETE_DISTRICT" then
        for _, c in ipairs(world.cities) do for _, d in ipairs(c.districts) do
            if d:GetX() == u.x and d:GetY() == u.y then d.complete = true end
        end end
        u.charges = u.charges - 1
    elseif name == "DESTROY_DEVELOPMENT" then
        world.enemy_districts[u.x .. "," .. u.y].pillaged = true
    elseif name == "GRANT_ENVOY" then world.visited[what] = true
    elseif name == "FORCE_LEVY_MILITARY" then world.levied[what] = true
    elseif name == "CREATE_RANDOM_RESOURCE" then ground.resource = "RESOURCE_STONE"
    elseif name == "TRANSFORM_UNIT" then what.kind = "UNIT_QUESTING_KNIGHT"
    elseif name == "RESTORE_UNIT_MOVES" then
        what.moves, what.attacks = what.full, 1
        u.restored_turn = true
    end
    if name ~= "RESTORE_UNIT_MOVES" then u.charges = u.charges - 1 end
    u.moves = (name == "KILL_WEAKER_UNIT" or name == "TRANSFORM_UNIT" or name == "RESTORE_UNIT_MOVES") and u.moves - 1 or 0
end

env = setmetatable({
    cfg = { VictoryLane = "science" }, CivvisK = {},
    OP = { UNITOPERATION_MOVE_TO = "move" },
    try = function(fn, fallback) local ok, got = pcall(fn); if ok then return got end; return fallback end,
    emit = function(kind, row) events[#events + 1] = row; row.kind = kind end,
    cmdHash = function(name) for _, row in ipairs(commands) do if row.name == name then return row.Hash end end end,
    unitTypeName = function(u) return u.kind end,
    visibleResourceName = function(_, p) return p.resource end,
    CivvisUnitVisible = function(_, u) return not u.hidden end,
    eachUnit = function(player, fn) for _, u in player:GetUnits():Members() do fn(u) end end,
    eachCity = function(player, fn) for _, c in player:GetCities():Members() do fn(c) end end,
    commandUnit = function(u, hash)
        if not allowed(u, hash) then return false end
        carry_out(u, hash)
        return true
    end,
    operate = function(u, what, params)
        assert(what == "move", "a Hero is only walked")
        table.insert(world.moves, params.X .. "," .. params.Y)
        world.walk = { unit = u, x = params.X, y = params.Y }
        return true
    end,
    buildParams = function(row) return { project = row.Type } end,
    Players = setmetatable({}, { __index = function(_, id) return someone(id) end }),
    PlayersVisibility = { [ME] = { IsRevealed = function(_, x, y) return at(x, y).dark ~= true end } },
    PlayerManager = { GetAliveBarbarianIDs = function() return { CLAN } end, GetAliveMajorIDs = function() return { ME, RIVAL } end,
        GetAliveMinors = function() return { someone(TOWN), someone(OTHER_TOWN) } end },
    Game = {
        GetEras = function() return { GetCurrentEra = function() return world.era end } end,
        GetLocalPlayer = function() return ME end, GetCurrentGameTurn = function() return 50 end,
        GetHeroesManager = function() return {
            GetHeroClaimPlayer = function(_, index) return world.claimed[LIST[index + 1]] or -1 end,
            IsHeroDiscovered = function(_, id, index) return id == ME and world.known[LIST[index + 1]] == true end,
            GetHeroOriginCityID = function(_, index) return { owner = ME, id = world.origin } end,
        } end,
    },
    GameConfiguration = { GetGameSpeedType = function() return 1 end },
    GameInfo = {
        HeroClasses = rows_of(heroes), Units = rows_of(units), Projects = rows_of(projects),
        HeroClassProgressions = rows_of({}), Eras = { [0] = { EraType = "ERA_ANCIENT" }, { EraType = "ERA_CLASSICAL" },
            { EraType = "ERA_MEDIEVAL" }, { EraType = "ERA_RENAISSANCE" }, { EraType = "ERA_INDUSTRIAL" } },
        GameSpeeds = { { CostMultiplier = 50 } }, Yields = { YIELD_FAITH = { Index = 5 } },
        Types = setmetatable({}, { __index = function(_, name) return { Type = name } end }),
        Districts = { [11] = { Index = 11, DistrictType = "DISTRICT_CAMPUS" }, [12] = { Index = 12, DistrictType = "DISTRICT_WONDER" },
            [13] = { Index = 13, DistrictType = "DISTRICT_SPACEPORT" } },
        Improvements = { [77] = { ImprovementType = "IMPROVEMENT_BARBARIAN_CAMP" }, [70] = { ImprovementType = "IMPROVEMENT_FARM" } },
        Resources = { RESOURCE_STONE = { ResourceClassType = "RESOURCECLASS_BONUS" },
            RESOURCE_SILK = { ResourceClassType = "RESOURCECLASS_LUXURY" }, RESOURCE_IRON = { ResourceClassType = "RESOURCECLASS_STRATEGIC" } },
    },
    Map = {
        GetPlotDistance = far, GetPlotIndex = function(x, y) return y * WIDTH + x end,
        GetPlotByIndex = function(index) return world.plots[index] end,
        GetPlotXYWithRangeCheck = function(x, y, dx, dy, range)
            local px, py = x + dx, y + dy
            if px < 0 or py < 0 or px >= WIDTH or py >= HEIGHT or far(x, y, px, py) > range then return nil end
            return at(px, py)
        end,
    },
    UnitOperationTypes = { PARAM_X = "X", PARAM_Y = "Y" }, UnitCommandTypes = { PARAM_X = "X", PARAM_Y = "Y" },
    CityCommandResults = { PLOTS = "plots" }, MilitaryFormationTypes = { STANDARD_MILITARY_FORMATION = "standard" },
    CityOperationTypes = { BUILD = "build" },
    CityCommandTypes = { PURCHASE = "purchase", PARAM_UNIT_TYPE = "unit", PARAM_YIELD_TYPE = "yield", PARAM_MILITARY_FORMATION_TYPE = "formation" },
    CityManager = {
        RequestOperation = function(c, what, params) world.built[#world.built + 1] = { city = c, project = params.project } end,
        CanStartCommand = function(c, what, showing, params, reasons)
            assert(showing == false and reasons == true and params.yield == 5, "asked as the Hero panel asks")
            return not world.alive
        end,
        RequestCommand = function(c, what, params) world.bought[#world.bought + 1] = { city = c, params = params } end,
        GetDistrictAt = function(x, y)
            local ed = world.enemy_districts[x .. "," .. y]
            if ed == nil then return nil end
            return { IsComplete = function() return ed.complete end, IsPillaged = function() return ed.pillaged end }
        end,
    },
    UnitManager = {
        GetUnit = function(_, id) for _, u in ipairs(world.units) do if u.id == id then return u end end end,
        GetMoveToPathEx = function(u, goal)
            local p = world.plots[goal]
            local steps = far(u.x, u.y, p.x, p.y)
            if p.peak or steps == 0 then return { plots = { goal }, turns = { 0 } } end
            local path = { plots = {}, turns = {} }
            for i = 0, steps do path.plots[i + 1], path.turns[i + 1] = i == steps and goal or -1, math.ceil(i / u.full) end
            return path
        end,
        GetCommandTargets = function(u, hash)
            local found = {}
            world.looks = world.looks + 1
            for dx = -1, 1 do for dy = -1, 1 do
                if allowed(u, hash, { X = u.x + dx, Y = u.y + dy }) then found[#found + 1] = (u.y + dy) * WIDTH + u.x + dx end
            end end
            return { plots = found }
        end,
        CanStartCommand = function(u, hash, params) return (allowed(u, hash, params)) and true or false end,
        RequestCommand = function(u, hash, params) carry_out(u, hash, params) end,
    },
}, { __index = _G })
env.CivvisK.attempt = function(fn) return (pcall(fn)) end
env.CivvisK.guard = function(fn) fn() end
local function load_piece(text)
    local chunk = assert(loadstring(text)); setfenv(chunk, env); return chunk()
end
load_piece(assert(source:match("(function CivvisK%.readEra.-\nend)\n")))
load_piece(assert(source:match("(function CivvisK%.zombieProject.-\nend)\n")))
load_piece(assert(source:match("(CivvisK%.heroes = { led.-\nfunction CivvisK%.openHeroes.-\nend)\n")))
local K = env.CivvisK
env.K = K
K.fresh = function()
    return { led = {}, fighters = {}, commanders = {}, tried = {}, last = {}, next = {}, era = -1, strength = {} }
end
local me = someone(ME)

-- One turn: every unit rests, the agent opens, and the walk it asked for is made.
local function turn(number)
    for _, u in ipairs(world.units) do u.moves = u.full; u.attacks = 1; u.restored_turn = nil end
    world.walk = nil
    K.openHeroes(me, ME, number)
    local walk = world.walk
    if walk == nil then return end
    local u, steps = walk.unit, math.min(walk.unit.moves, far(walk.unit.x, walk.unit.y, walk.x, walk.y))
    if world.blocked[walk.x .. "," .. walk.y] then return end
    for _ = 1, steps do
        u.x = u.x + (walk.x > u.x and 1 or walk.x < u.x and -1 or 0)
        u.y = u.y + (walk.y > u.y and 1 or walk.y < u.y and -1 or 0)
    end
    u.moves = u.moves - steps
    K.heroArrived(ME, u.id)
end
local function turns(first, last) for number = first, last do turn(number) end end
local function said(list) return table.concat(list, " | ") end

-- Without the mode the table has no rows (it is in Civ VI's own schema,
-- 01_GameplaySchema.sql), and in an older game there may be none. Nothing is
-- asked, and nobody looks over the map for a Hero's work.
local mode, looks = env.GameInfo.HeroClasses, 0
local look = K.heroView
K.heroView = function(...) looks = looks + 1; return look(...) end
for _, table_ in ipairs({ rows_of({}), false }) do
    reset()
    env.GameInfo.HeroClasses = table_ or nil
    city(ME, 10, 10)
    turns(1, 5)
    check("an ordinary game claims nothing", #world.built + #world.moves + #events, 0)
    check("and spends no look over the map on it", looks, 0)
end
check("and knows no Hero project", K.heroProject(6001), nil)
env.GameInfo.HeroClasses = mode
reset()
turn(1)
check("the mode does look", looks, 1)
K.heroView = look

-- Strength by era. The row keeps the first one's.
reset()
env.GameInfo.HeroClassProgressions = rows_of(progressions)
check("Hercules begins with his row's strength", K.heroStrength("UNIT_HERO_HERCULES", "Combat", 36), 36)
world.era = 1
check("he grows with the era", K.heroStrength("UNIT_HERO_HERCULES", "Combat", 36), 48)
check("Anansi's shot too", K.heroStrength("UNIT_HERO_ANANSI", "RangedCombat", 30), 40)
check("a Hero that shoots with nothing still does", K.heroStrength("UNIT_HERO_HERCULES", "RangedCombat", 0), 0)
world.era = 2
check("and with the next", K.heroStrength("UNIT_HERO_HERCULES", "Combat", 36), 62)
check("nobody else does", K.heroStrength("UNIT_KNIGHT", "Combat", 50), 50)
local eras = env.Game.GetEras
env.Game.GetEras = nil
world.era = 1
check("Standard Rules go by the player's own era", K.heroStrength("UNIT_HERO_HERCULES", "Combat", 36), 48)
env.Game.GetEras = eras

-- The claim: whom it knows and has most use for, where it is done soonest.
reset()
local slow, quick, bare = city(ME, 10, 10, { production = 4 }), city(ME, 20, 10, { production = 9, now = 4103, left = 5 }),
    city(ME, 30, 10, { production = 50, monument = false })
world.known = { HUNAHPU = true, HERCULES = true }
turn(20)
check("one claim", #world.built, 1)
check("for the more useful Hero", world.built[1].project, "PROJECT_CREATE_HERO_HERCULES")
check("in the city that is done soonest", world.built[1].city, quick)
check("on record", events[1].kind .. " " .. events[1].action .. " " .. events[1].cost .. " " .. events[1].turns, "hero claim 10 2")
quick.now = 6004
check("the board says what it was at before", K.heroNext(quick), 4103)
turn(21)
check("no second claim beside it", #world.built, 1)
quick.built = 4103
check("nor what it has already", K.heroNext(quick), 0)
check("a project of the engine's own is none of a Hero", K.heroProject(6091), nil)
check("but looking for one is", K.heroProject(6090), "PROJECT_DISCOVER_NEXT_HERO")
quick.now, quick.left, quick.built = 4103, 1, nil
turn(22)
check("a build in its last turn is let finish", world.built[2].city, slow)
unit(CLAN, "UNIT_WARRIOR", 12, 10)
turn(23)
check("a city with an enemy before it is left alone", #world.built, 2)

-- Nobody known: the Monument tells of one, but only for the first.
reset()
city(ME, 10, 10)
world.cost = 15
turn(15)
check("a seat that knows none asks around", world.built[1].project, "PROJECT_DISCOVER_NEXT_HERO")
world.claimed = { ARTHUR = ME }
turn(16)
check("not once it has had one", #world.built, 1)
world.claimed = { ARTHUR = RIVAL }
world.known = { ARTHUR = true }
turn(17)
check("a Hero another player has is gone", world.built[2].project, "PROJECT_DISCOVER_NEXT_HERO")
world.cost = 80
turn(18)
check("and not at any price", #world.built, 2)

-- What a Hero is worth against the price of the next claim.
reset()
city(ME, 10, 10, { production = 40 })
world.known, world.claimed, world.cost = { HUNAHPU = true }, { ARTHUR = ME }, 70
turn(40)
check("a soldier is not worth the second claim in peace", #world.built, 0)
world.wars = { [RIVAL] = true }
turn(41)
check("in a war he is", #world.built, 1)
world.wars, env.cfg.VictoryLane = {}, "domination"
turn(42)
check("and always to a conqueror", #world.built, 2)
env.cfg.VictoryLane, world.known, world.cost = "science", { HIMIKO = true }, 60
world.minors = { [TOWN] = { x = 25, y = 10, GetX = function() return 25 end, GetY = function() return 10 end } }
turn(43)
check("Himiko wants more than one city-state", #world.built, 2)
world.minors[OTHER_TOWN] = { x = 30, y = 15, GetX = function() return 30 end, GetY = function() return 15 end }
turn(44)
check("with two she is worth it", #world.built, 3)
world.known, world.cost, world.cities[1].production = { HERCULES = true }, 70, 10
turn(45)
check("no city gives up more than six turns at Online speed", #world.built, 3)

-- Anansi: resources nobody owns, or ours that no Builder has worked. Never a Luxury of ours.
reset()
city(ME, 10, 10, { monument = false })
local anansi = unit(ME, "UNIT_HERO_ANANSI", 10, 10, { charges = 6 })
plot(10, 10, { resource = "RESOURCE_SILK", owner = ME })
plot(12, 10, { resource = "RESOURCE_STONE", owner = ME, improvement = 70 })
plot(13, 10, { resource = "RESOURCE_SILK" })
plot(10, 12, { resource = "RESOURCE_IRON" })
plot(11, 13, { resource = "RESOURCE_STONE", owner = RIVAL })
plot(9, 13, { resource = "RESOURCE_STONE", dark = true })
plot(14, 13, { resource = "RESOURCE_STONE", owner = ME })
plot(17, 13, { resource = "RESOURCE_SILK" })
turn(30)
check("he leaves the silk under him alone", #world.asked, 0)
check("and walks to the nearest that is free", world.moves[1], "14,13")
check("he is out of moves on the board", K.heroes.led[anansi.id] ~= nil, true)
turn(31)
check("he works as he arrives", said(world.asked), "RESOURCE_INSPIRE 14,13")
turns(32, 34)
check("then far silk", said(world.asked), "RESOURCE_INSPIRE 14,13 | RESOURCE_INSPIRE 17,13")
turn(35)
check("with nothing left he is the engine's archer", K.heroes.led[anansi.id], nil)
check("no walk without a goal", #world.moves, 3)
plot(20, 13, { resource = "RESOURCE_STONE" })
local thug = unit(CLAN, "UNIT_WARRIOR", 22, 13)
turn(36)
check("he does not walk up to an enemy", #world.moves, 3)
thug.hidden = true
turn(37)
check("whom he does not see he does not fear", world.moves[4], "20,13")
anansi.x, anansi.y, anansi.moves = 10, 10, 1
K.heroArrived(ME, anansi.id)
check("stopped on the way, on our silk, he does not touch it", #world.asked, 2)
anansi.charges = 0
plot(24, 13, { resource = "RESOURCE_STONE" })
turns(38, 39)
check("nor walks with no charge left", #world.moves, 4)

-- Hercules: the district with most still to build, and two charges for each.
reset()
local home = city(ME, 10, 10, { monument = false })
local hercules = unit(ME, "UNIT_HERO_HERCULES", 10, 10, { charges = 6 })
district(home, 11, 10, 11, false)
district(home, 9, 10, 12, false)
district(home, 14, 10, 13, false)
district(home, 10, 11, 13, true)
turn(60)
check("he goes to the dearest, not to a wonder or a finished one", world.moves[1], "14,10")
turn(61)
check("and finishes it", said(world.asked), "COMPLETE_DISTRICT 14,10")
turns(62, 63)
check("then the small one", world.asked[2], "COMPLETE_DISTRICT 11,10")
check("two charges each", hercules.charges, 2)
local walks = #world.moves
hercules.charges = 1
district(home, 12, 12, 13, false)
turns(64, 66)
check("one charge is not enough to walk for", #world.moves, walks)
hercules.charges = 6
world.district_cost[13] = 19
turn(67)
check("nor is a district that is nearly there", #world.moves, walks)
world.district_cost[13] = 900
district(home, 30, 10, 13, false)
home.districts[5].complete = true
turn(68)
check("nor one six turns away", #world.moves, walks)

reset()
home = city(ME, 10, 10, { monument = false })
unit(ME, "UNIT_HERO_HERCULES", 10, 10, { charges = 6 })
world.district_cost = { [11] = 300, [13] = 400 }
district(home, 13, 10, 11, false)
district(home, 21, 10, 13, false)
turn(69)
check("what is near comes before what is a little dearer", world.moves[1], "13,10")

-- Himiko: every city-state once.
reset()
city(ME, 10, 10, { monument = false })
world.minors = { [TOWN] = { x = 15, y = 10, GetX = function() return 15 end, GetY = function() return 10 end },
    [OTHER_TOWN] = { x = 22, y = 12, GetX = function() return 22 end, GetY = function() return 12 end } }
local himiko = unit(ME, "UNIT_HERO_HIMIKO", 10, 10, { charges = 8, moves = 4, full = 4 })
turns(70, 71)
check("she visits the nearest", said(world.asked):match("^GRANT_ENVOY 14,"), "GRANT_ENVOY 14,")
turns(72, 76)
check("and then the other", #world.asked, 2)
local walked = #world.moves
turns(77, 80)
check("nobody twice", #world.asked .. " " .. #world.moves - walked, "2 0")
himiko.id, himiko.x, himiko.y = 999, 10, 10
world.visited, world.refuses = {}, TOWN
turns(81, 90)
check("one that refuses her is passed over", said(world.asked):match("| GRANT_ENVOY 2%d,%d+$") ~= nil and #world.asked, 3)
world.visited, world.refuses, world.wars = {}, nil, { [TOWN] = true, [OTHER_TOWN] = true }
himiko.id = 998
turns(91, 93)
check("and an enemy is no goal", #world.asked, 3)
world.wars, world.blocked["14,9"] = {}, true
himiko.id, himiko.x, himiko.y = 997, 10, 10
turn(94)
check("she heads for the nearest again", world.moves[#world.moves], "14,9")
turns(95, 96)
check("a plot that is shut does not end the visit", world.asked[4], "GRANT_ENVOY 14,10")
world.visited, world.free, himiko.id, himiko.x, himiko.y = {}, TOWN, 996, 10, 10
turn(97)
check("Free Cities take no Envoy", world.moves[#world.moves]:match("^2%d,") ~= nil, true)

-- Maui: free ground a city of ours can still take in. A plot that takes nothing is not tried twice.
reset()
city(ME, 10, 10, { monument = false })
for x = 7, 13 do for y = 7, 13 do plot(x, y, { owner = ME }) end end
plot(13, 10, { owner = -1, barren = true })
plot(13, 13, { owner = -1 })
plot(7, 10, { owner = -1, water = true })
for x = 8, 12 do for y = 7, 12 do
    if x < 11 or y < 9 then plot(x, y, { owner = -1, peak = true }) end
end end
plot(11, 11, { owner = -1, resource = "RESOURCE_SILK" })
unit(ME, "UNIT_HERO_MAUI", 11, 10, { charges = 4 })
turns(100, 102)
check("he makes one where the ground takes it", said(world.asked), "CREATE_RANDOM_RESOURCE 13,13")
check("after one look at the other", said(world.moves), "13,10 | 13,13")
turns(103, 104)
check("and then fights for the engine", #world.moves, 2)

-- A walker whose way is shut takes the next goal.
reset()
city(ME, 10, 10, { monument = false })
unit(ME, "UNIT_HERO_ANANSI", 10, 10, { charges = 6 })
plot(12, 12, { resource = "RESOURCE_STONE" })
plot(6, 10, { resource = "RESOURCE_STONE" })
world.blocked["12,12"] = true
turns(110, 111)
check("a plot that is shut is given up", said(world.moves), "12,12 | 6,10")

-- Beowulf slays those beside him, the strongest first, and goes on as a soldier.
reset()
world.wars = { [RIVAL] = true }
local beowulf = unit(ME, "UNIT_HERO_BEOWULF", 10, 10, { charges = 6 })
unit(RIVAL, "UNIT_KNIGHT", 9, 10)
unit(RIVAL, "UNIT_WARRIOR", 11, 10)
turn(120)
check("he slays the weaker one beside him", said(world.asked), "KILL_WEAKER_UNIT 11,10")
check("and still has moves on the board", K.heroes.led[beowulf.id], nil)
world.units[3].x = 20
beowulf.moves = 2
K.heroArrived(ME, beowulf.id)
check("nobody beside him, no command", #world.asked, 1)
world.units[3].x = 10; world.units[3].y = 11
K.heroArrived(ME, beowulf.id)
check("after a walk he strikes at once", world.asked[2], "KILL_WEAKER_UNIT 10,11")
beowulf.moves = 0
local looks = world.looks
K.heroArrived(ME, beowulf.id)
check("not without movement", world.looks, looks)

reset()
world.wars = { [RIVAL] = true }
beowulf = unit(ME, "UNIT_HERO_BEOWULF", 10, 10, { charges = 6, full = 5 })
unit(RIVAL, "UNIT_WARRIOR", 9, 9)
unit(RIVAL, "UNIT_WARRIOR", 10, 9)
unit(RIVAL, "UNIT_WARRIOR", 11, 9)
unit(RIVAL, "UNIT_SWORDSMAN", 11, 11)
turn(121)
check("three a turn, the strongest first", said(world.asked),
    "KILL_WEAKER_UNIT 11,11 | KILL_WEAKER_UNIT 9,9 | KILL_WEAKER_UNIT 10,9")

-- Oya's storm: two of them, or one and a friend who bleeds.
reset()
world.wars = { [RIVAL] = true }
local oya = unit(ME, "UNIT_HERO_OYA", 10, 10, { charges = 6 })
unit(RIVAL, "UNIT_KNIGHT", 9, 10)
turn(130)
check("not for one enemy", #world.asked, 0)
unit(ME, "UNIT_WARRIOR", 9, 11)
turn(130)
check("nor for one and a friend who is well", #world.asked, 0)
local friend = unit(ME, "UNIT_WARRIOR", 10, 11, { damage = 40 })
turn(131)
check("for one and a wounded friend", #world.asked, 1)
check("who ends her turn", K.heroes.led[oya.id] ~= nil, true)
world.units[2].x = 20
unit(ME, "UNIT_WARRIOR", 11, 11, { damage = 40 })
turn(132)
check("not to heal alone", #world.asked, 1)

-- Sinbad raids what lies beside him, and sails to a camp on the shore.
reset()
for x = 0, 30 do plot(x, 5, { water = true }) end
plot(10, 4, { improvement = 77 })
plot(6, 4, { improvement = 70 })
unit(ME, "UNIT_HERO_SINBAD", 4, 5, { charges = 8, moves = 7, full = 7 })
turn(140)
check("he sails to the shore of a camp", world.moves[1], "9,5")
check("and raids it as he arrives", said(world.asked), "NAVAL_GOLD_RAID 10,4")
turn(141)
check("while the camp stands he does it again", #world.asked, 2)
world.units[1].charges = 0
turn(142)
check("and leaves with nothing left to do it with", #world.moves + #world.asked, 3)

-- Arthur transforms weak adjacent friendly units into Questing Knights in war,
-- picking the weakest eligible soldier and sparing Corps, Siege, Knights and Heroes.
reset()
local arthur = unit(ME, "UNIT_HERO_ARTHUR", 10, 10, { charges = 4, full = 5 })
local scout = unit(ME, "UNIT_SCOUT", 11, 10)
local warrior = unit(ME, "UNIT_WARRIOR", 9, 10)
local knight = unit(ME, "UNIT_KNIGHT", 10, 11)
local catapult = unit(ME, "UNIT_CATAPULT", 10, 9)
local corps = unit(ME, "UNIT_WARRIOR", 11, 11, { formation = 1 })
turn(143)
check("Arthur spares permanent units in peace with no nearby foes", #world.asked, 0)
-- A Questing Knight is gone after twelve turns, so a war far away or a lane of
-- conquest is no reason to spend a soldier.
world.wars = { [RIVAL] = true }
turn(143)
check("nor in a war whose front is far away", #world.asked, 0)
env.cfg.VictoryLane = "domination"
turn(143)
check("nor on the lane of conquest without a foe near", #world.asked, 0)
env.cfg.VictoryLane = "science"
local foe = unit(RIVAL, "UNIT_SWORDSMAN", 17, 10)
turn(143)
check("nor with the foe seven tiles off", #world.asked, 0)
foe.x = 16
turn(144)
check("near a foe he transforms the weakest eligible unit first (Scout)", said(world.asked), "TRANSFORM_UNIT 11,10")
check("the Scout is now a Questing Knight", scout.kind, "UNIT_QUESTING_KNIGHT")
check("Arthur keeps his remaining moves for combat", K.heroes.led[arthur.id], nil)
turn(145)
check("next turn he transforms the Warrior, never the Questing Knight/Knight/Catapult/Corps", world.asked[2], "TRANSFORM_UNIT 9,10")
turn(146)
check("with only Knight, Catapult, Questing Knights and Corps left he holds his charges", #world.asked, 2)

-- Hippolyta (0 charges!) restores an adjacent spent friendly unit's moves & attack,
-- choosing the highest-value spent unit and skipping units that have not acted yet.
reset()
local hippo = unit(ME, "UNIT_HERO_HIPPOLYTA", 10, 10, { charges = 0, full = 3 })
local cat = unit(ME, "UNIT_CATAPULT", 11, 10, { moves = 2, full = 2, attacks = 1 })
local w = unit(ME, "UNIT_WARRIOR", 9, 10, { moves = 2, full = 2, attacks = 1 })
turn(147)
check("Hippolyta waits while adjacent allies still have moves and attacks", #world.asked, 0)
check("Hippolyta is registered as a commander despite 0 charges", K.heroes.commanders[hippo.id], true)
-- Warrior spends its moves, Catapult fires (attacks == 0, still has moves).
w.moves = 0
cat.attacks = 0
K.heroArrived(ME, w.id)
check("Hippolyta refreshes the Siege unit ahead of the Warrior", said(world.asked), "RESTORE_UNIT_MOVES 11,10")
check("Catapult's attack and moves are restored", cat.attacks .. " " .. cat.moves, "1 2")
check("Hippolyta's once-per-turn command is consumed for this turn", K.heroes.commanders[hippo.id], nil)
-- Second trigger same turn does not fire again.
cat.attacks = 0
K.heroAssist(ME, 147)
check("no second restore in the same turn", #world.asked, 1)

-- Hercules' Rage: smashes enemy completed specialty districts in war, even on his last 1 charge!
reset()
home = city(ME, 10, 10, { monument = false })
local herc = unit(ME, "UNIT_HERO_HERCULES", 10, 10, { charges = 1, full = 3 })
plot(12, 10, { owner = RIVAL, district = 11 })
world.enemy_districts["12,10"] = { owner = RIVAL, complete = true, pillaged = false }
plot(11, 10, { owner = RIVAL, district = 12 })
world.enemy_districts["11,10"] = { owner = RIVAL, complete = true, pillaged = false }
world.wars = { [RIVAL] = true }
turn(148)
check("with 1 charge in war Hercules marches to the enemy Campus (not a Wonder)", world.moves[1], "12,10")
check("and destroys it on arrival with Hercules' Rage", said(world.asked), "DESTROY_DEVELOPMENT 12,10")
check("enemy district is now pillaged", world.enemy_districts["12,10"].pillaged, true)
-- Even while at war, Hercules with >=2 charges still finishes a friendly Spaceport on arrival.
herc.charges, herc.x, herc.y = 4, 10, 10
district(home, 10, 12, 13, false)
turn(149)
check("in war Hercules still finishes a high-value friendly Spaceport on arrival",
    world.asked[2] .. " " .. tostring(home.districts[1].complete), "COMPLETE_DISTRICT 10,12 true")

-- Himiko's Levy: levies Suzerain city-states for free in war (never in peace).
reset()
city(ME, 10, 10, { monument = false })
world.minors = { [TOWN] = { x = 14, y = 10, GetX = function() return 14 end, GetY = function() return 10 end } }
world.suzerain[TOWN] = ME
world.visited[TOWN] = true
local himi = unit(ME, "UNIT_HERO_HIMIKO", 10, 10, { charges = 4, moves = 4, full = 4 })
K.heroes.tried[himi.id] = { ["city " .. TOWN] = true }
turn(150)
check("Himiko does not levy a city-state in peacetime", #world.moves + #world.asked, 0)
world.wars = { [RIVAL] = true }
turn(150)
check("in war Himiko walks to our Suzerain city-state and levies it for free",
    said(world.asked):match("^FORCE_LEVY_MILITARY 13,") ~= nil and world.levied[TOWN], true)

-- Faith brings a Hero back, where the seat has better use for them than for it.
reset()
home = city(ME, 10, 10, { monument = false })
world.claimed, world.origin, world.faith, world.era = { ARTHUR = ME, ANANSI = RIVAL }, home.id, 99, 2
turn(150)
check("not without the price", #world.bought, 0)
world.faith = 100
turn(151)
check("with it he is back", #world.bought, 1)
check("in the city that claimed him", world.bought[1].city, home)
check("as the Hero panel buys", world.bought[1].params.unit .. " " .. world.bought[1].params.yield .. " "
    .. world.bought[1].params.formation, "4002 5 standard")
env.cfg.VictoryLane = "religious"
turn(152)
check("the religious lane keeps its Faith", #world.bought, 1)
env.cfg.VictoryLane = "culture"
turn(153)
check("the cultural one spends it early", #world.bought, 2)
world.era = 4
turn(154)
check("and keeps it from the Industrial Era on", #world.bought, 2)
env.cfg.VictoryLane, world.alive = "science", true
turn(155)
check("nobody is bought twice", #world.bought, 2)
world.alive, world.claimed, world.era = false, { HERCULES = ME }, 4
turn(156)
check("Hercules is not called for nothing", #world.bought, 2)
district(home, 11, 10, 13, false)
turn(157)
check("but for a Spaceport under way", #world.bought, 3)
world.price, world.faith = 950, 2000
turn(158)
check("not for more than it would cost", #world.bought, 3)

-- An order for a city at its devotion waits for the Hero.
reset()
local order = assert(source:match("\n(\t\tif not immediateThreat and CivvisK%.heldProject%(current%) ~= nil then.-\n\t\tend\n)"))
env.civvisBuild = { ["7:next"] = "UNIT_SCOUT" }
env.cityId, env.resolved, env.row2 = 7, "UNIT_WARRIOR", { Hash = 4101 }
env.immediateThreat, env.current = false, 6004
check("it is taken", select(2, load_piece(order)), "after_the_hero")
check("and remembered", K.heroes.next[7] .. " " .. env.civvisBuild[7] .. " " .. tostring(env.civvisBuild["7:next"]), "4101 UNIT_WARRIOR nil")
env.immediateThreat = true
check("an enemy at a city without walls comes first", load_piece(order), nil)
env.immediateThreat, env.current = false, 6095
check("a conversion of zombies is waited for as well", select(2, load_piece(order)), "after_the_hero")
env.current = 4103
check("and an ordinary build is replaced as ever", load_piece(order), nil)

-- The soldier that stands for a Hero in the engine's rules has a successor. A Hero has
-- none, nor has a zombie or a vampire.
local verdict = assert(source:match("\n(\t\tif upgradeTo == nil then upgradeBlocked = CivvisK%.endOfLine%(name%)[^\n]+)\n"))
local looks = 0
env.GameInfo.Units = setmetatable({ UNIT_WARRIOR = { Combat = 20 }, UNIT_MODE_ZOMBIE = { Combat = 20 },
    UNIT_VAMPIRE = { Combat = 20 }, UNIT_BUILDER = { Combat = 0 } }, { __index = env.GameInfo.Units })
env.GameInfo.UnitUpgrades = function()
    looks = looks + 1
    local rows, i = { { Unit = "UNIT_SCOUT", UpgradeUnit = "UNIT_SKIRMISHER" }, { Unit = "UNIT_WARRIOR", UpgradeUnit = "UNIT_SWORDSMAN" } }, 0
    return function() i = i + 1; return rows[i] end
end
local function blocked(name, target)
    env.name, env.upgradeTo, env.upgradeBlocked = name, target, nil
    load_piece(verdict)
    return env.upgradeBlocked
end
check("a Hero is not to be upgraded", blocked("UNIT_HERO_ARTHUR"), "a Hero")
check("nor is a zombie", blocked("UNIT_MODE_ZOMBIE"), "no successor")
check("nor is a vampire", blocked("UNIT_VAMPIRE"), "no successor")
check("which is said of nobody else", blocked("UNIT_WARRIOR"), nil)
check("least of all of one who does not fight", blocked("UNIT_BUILDER"), nil)
looks = 0
check("and Civ VI is asked once for each kind", blocked("UNIT_MODE_ZOMBIE"), "no successor")
check("not on every board", looks, 0)
env.upgradeBlocked = nil
check("a successor that is named leaves the verdict alone", blocked("UNIT_MODE_ZOMBIE", "UNIT_SWORDSMAN"), nil)

-- The board itself.
check("a Hero who is led has no moves there", source:find("moves = CivvisK.heroes.led[unitId] ~= nil and 0 or unitMoves,", 1, true) ~= nil, true)
check("the turn opens with them before the board goes out",
    source:find("CivvisK.openHeroes(player, pid, turn)", 1, true) < source:find("\n\texportTiles(player, pid, turn);\n\tCivvisK.readAhead(player);\n\texportState(player, pid, turn);", 1, true), true)

print(string.format("%d checks, %d failures", checks, failures))
os.exit(failures == 0 and 0 or 1)
