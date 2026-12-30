-- The policy cards of the built subscriber Lua, for one rival at a time.
-- Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"),
    "expected the Workshop game fixture before its first match")
file:close()
local report = assert(loadstring(setup .. "\nreturn report"))()
local text = assert(report:match("(local cardDistricts, cardBuildings.-local function chooseCards%b().-\nend\n)"))
assert(report:find("ExposedMembers.CivvisRivalsCards = chooseCards", 1, true))

local function constant(value) return function() return value end end
local function list(rows)
    return setmetatable(rows, {__call = function(t) local i = 0 return function() i = i + 1 return t[i] end end})
end
local function named(key, names)
    local out = {}
    for i, row in ipairs(names) do row.Index, row.Hash = i, -7 * i; out[i], out[row[key]] = row, row end
    return out
end
local ECO, MIL, DIP, WILD = 1, 2, 3, 4
local action = {TRAIN = 0, CONSTRUCT = 1, ZONE = 2, PROJECT = 3}
local slotNames = {"SLOT_ECONOMIC", "SLOT_MILITARY", "SLOT_DIPLOMATIC", "SLOT_WILDCARD"}
local policies = {}
for _, name in ipairs({"NATURAL_PHILOSOPHY", "FIVE_YEAR_PLAN", "RATIONALISM", "AESTHETICS", "GRAND_OPERA", "URBAN_PLANNING",
    "CIVIL_PRESTIGE", "LIBERALISM", "ISOLATIONISM", "LIMES", "DIPLOMATIC_LEAGUE", "COLONIZATION"}) do
    policies[#policies+1] = {PolicyType = "POLICY_" .. name, GovernmentSlotType =
        name == "LIMES" and "SLOT_MILITARY" or name == "DIPLOMATIC_LEAGUE" and "SLOT_DIPLOMATIC"
        or name == "ISOLATIONISM" and "SLOT_WILDCARD" or "SLOT_ECONOMIC"}
end
for _, name in ipairs({"RAJ", "COLLECTIVE_ACTIVISM", "INTERNATIONAL_SPACE_AGENCY", "WISSELBANKEN"}) do
    policies[#policies+1] = {PolicyType = "POLICY_" .. name, GovernmentSlotType = "SLOT_DIPLOMATIC"}
end
for _, name in ipairs({"CONSCRIPTION", "LEVEE_EN_MASSE", "AGOGE", "INTEGRATED_SPACE_CELL", "BASTIONS"}) do
    policies[#policies+1] = {PolicyType = "POLICY_" .. name, GovernmentSlotType = "SLOT_MILITARY"}
end
for _, name in ipairs({"HERITAGE_TOURISM", "SATELLITE_BROADCASTS", "SKYSCRAPERS"}) do
    policies[#policies+1] = {PolicyType = "POLICY_" .. name, GovernmentSlotType = "SLOT_ECONOMIC"}
end
policies[#policies+1] = {PolicyType = "POLICY_FUTURE_VICTORY_SCIENCE", GovernmentSlotType = "SLOT_WILDCARD"}
local info = {
    Units = {UNIT_SETTLER = {Hash = -502}},
    Technologies = named("TechnologyType", {{TechnologyType = "TECH_MASONRY"}, {TechnologyType = "TECH_WRITING"}}),
    Projects = {PROJECT_LAUNCH_MARS_BASE = {Index = 44}},
    Policies = named("PolicyType", policies),
    GovernmentSlots = {},
    Districts = named("DistrictType", {{DistrictType = "DISTRICT_CAMPUS"}, {DistrictType = "DISTRICT_SEOWON"},
        {DistrictType = "DISTRICT_THEATER"}, {DistrictType = "DISTRICT_INDUSTRIAL_ZONE"}, {DistrictType = "DISTRICT_HARBOR"}}),
    DistrictReplaces = list({{CivUniqueDistrictType = "DISTRICT_SEOWON", ReplacesDistrictType = "DISTRICT_CAMPUS"}}),
    Buildings = list(named("BuildingType", {{BuildingType = "LIBRARY", PrereqDistrict = "DISTRICT_CAMPUS"},
        {BuildingType = "UNIVERSITY", PrereqDistrict = "DISTRICT_CAMPUS"}, {BuildingType = "AMPHITHEATER", PrereqDistrict = "DISTRICT_THEATER"},
        {BuildingType = "ORACLE", PrereqDistrict = "DISTRICT_CAMPUS", IsWonder = true}})),
    Building_YieldChanges = list({{BuildingType = "LIBRARY", YieldType = "YIELD_SCIENCE", YieldChange = 2},
        {BuildingType = "UNIVERSITY", YieldType = "YIELD_SCIENCE", YieldChange = 4}, {BuildingType = "UNIVERSITY", YieldType = "YIELD_GOLD", YieldChange = 90},
        {BuildingType = "AMPHITHEATER", YieldType = "YIELD_CULTURE", YieldChange = 2}, {BuildingType = "ORACLE", YieldType = "YIELD_SCIENCE", YieldChange = 90}}),
    Yields = {YIELD_SCIENCE = {Index = 11}, YIELD_CULTURE = {Index = 12}, YIELD_PRODUCTION = {Index = 13}},
}
for i, name in ipairs(slotNames) do info.GovernmentSlots[i] = {GovernmentSlotType = name} end
info.Buildings[-200] = {BuildingType = "BUILDING_TSIKHE", OuterDefenseHitPoints = 200}
info.Buildings[350] = {BuildingType = "BUILDING_WALLS", OuterDefenseHitPoints = 100, PrereqTech = "TECH_MASONRY"}
info.Buildings.BUILDING_WALLS = info.Buildings[350]
info.Units[10] = info.Units.UNIT_SETTLER
local YIELD = {DISTRICT_CAMPUS = 11, DISTRICT_SEOWON = 11, DISTRICT_THEATER = 12, DISTRICT_INDUSTRIAL_ZONE = 13, DISTRICT_HARBOR = 11}

-- A city: {pop=, CAMPUS=neighbors' yield, ..., has={"LIBRARY"}, open=true for a district under construction}.
local function city(spec)
    local districts, built = {}, {}
    for name, amount in pairs(spec) do
        local row = info.Districts["DISTRICT_" .. name]
        if row then
            districts[#districts+1] = {GetType = constant(row.Index), IsComplete = constant(not spec.open), IsPillaged = constant(spec.ruined or false),
                GetAdjacencyYield = function(_, index) return index == YIELD["DISTRICT_" .. name] and amount or 77 end}
        end
    end
    for _, name in ipairs(spec.has or {}) do built[info.Buildings[name].Index] = true end
    local inventory = {HasBuilding = function(_, index) return built[index] == true end}
    if spec.works then
        local hall = info.Buildings.AMPHITHEATER.Index
        built[hall] = true
        function inventory:GetNumGreatWorkSlots(index) assert(index == hall) return #spec.works end
        function inventory:GetGreatWorkInSlot(index, slot)
            assert(index == hall and slot >= 0 and slot < #spec.works)
            return spec.works[slot+1] == "EMPTY" and -1 or slot
        end
        function inventory:GetGreatWorkTypeFromIndex(work)
            assert(work >= 0)
            return spec.works[work+1]
        end
    end
    return {GetPopulation = constant(spec.pop or 5), GetDistricts = constant({Members = function() return ipairs(districts) end}),
        GetBuildings = constant(inventory)}
end

-- `slots` holds {kind, card} pairs. Returns the cards asked for, by slot, or nil.
local function choose(slots, cities, options)
    options = options or {}
    local known, asked, clears, asks = {}, nil, nil, 0
    for _, name in ipairs(options.known or {"NATURAL_PHILOSOPHY", "AESTHETICS", "URBAN_PLANNING"}) do known[info.Policies["POLICY_" .. name].Hash] = true end
    local function is(key) return function(_, hash) return options[key] ~= nil and hash == info.Policies["POLICY_" .. options[key]].Hash end end
    local open = 0
    for _, slot in ipairs(slots) do if not slot[2] then open = open + 1 end end
    local culture = {GetCostToUnlockPolicies = constant(options.cost or 0), GetNumPolicySlots = constant(#slots),
        CivicCompletedThisTurn = constant(options.civic ~= false),
        GetNumPolicySlotsOpen = constant(options.open or open),
        PolicyChangeMade = constant(options.changed == true),
        GovernmentChangeMade = constant(options.government == true),
        GetCurrentGovernment = options.under and constant(options.under),
        GetSlotType = function(_, i) return slots[i+1][1] end,
        GetSlotPolicy = function(_, i) return slots[i+1][2] and info.Policies["POLICY_" .. slots[i+1][2]].Index or -1 end,
        IsPolicyUnlocked = function(_, hash) return known[hash] == true end, IsPolicyObsolete = is("obsolete"), IsPolicyBanned = is("banned"),
        CanPolicyBeSlotted = function(_, hash) return not is("unfit")(nil, hash) end,
        RequestPolicyChanges = function(_, clear, add) clears, asked, asks = clear, add, asks + 1 end}
    local cityList = {}
    for i, spec in ipairs(cities) do cityList[i] = city(spec) end
    local player = {GetCulture = constant(culture), GetCities = constant({Members = function() return ipairs(cityList) end})}
    if options.research then
        player.GetTechs = constant({GetResearchingTech = constant(options.research), HasTech = function(_, index)
            assert(index == info.Technologies.TECH_MASONRY.Index)
            return options.masonry
        end})
    end
    if options.mars then
        player.GetStats = constant({GetNumProjectsAdvanced = function(_, index)
            assert(index == 44, "use the index of the Mars Colony project")
            return options.mars
        end})
    end
    if options.treasury then
        local t = options.treasury
        player.GetTreasury = constant({GetGoldBalance = constant(t.gold), GetGoldYield = constant(t.income),
            GetTotalMaintenance = constant(t.cost), GetUnitMaintenance = constant(t.upkeep)})
        local centers = {}
        for i, spec in ipairs(cities) do
            local id = 100 + i
            cityList[i].GetDistrictID = constant(id)
            if not spec.missing then
                centers[id] = {IsUnderSiege = constant(spec.siege or false),
                    GetDamage = constant(0)}
            end
            cityList[i].GetBuildQueue = constant({GetSize = constant(spec.size or 1),
                GetAt = spec.entry and function(_, i)
                    assert(i == 0 and spec.current == 0, "only consult the head when its hash is zero")
                    return spec.entry
                end,
                GetCurrentProductionTypeHash = constant(spec.current)})
        end
        player.GetDistricts = constant({FindID = function(_, id) return centers[id] end})
        player.GetUnits = constant({Members = function() return ipairs(t.units or {}) end})
    end
    local manager = {}
    if options.rival then
        player.GetID = constant(1)
        player.GetDiplomacy = constant({IsAtWarWith = constant(false)})
        manager.GetAliveMajors = constant({player, {GetID = constant(2)}})
    end
    if options.holders then
        local minors = {}
        for i, owner in ipairs(options.holders) do
            local id = 10 + i
            minors[i] = {GetID = constant(id), GetInfluence = function()
                assert(id ~= options.unmet, "no contact")
                if owner ~= false then return {GetSuzerain = constant(owner)} end
            end}
        end
        manager.GetAliveMinors = function()
            assert(options.eligible ~= false and (options.cost or 0) == 0, "not a free rival turn")
            if options.noList then return nil end
            return minors
        end
        player.GetID = constant(1)
        player.GetDiplomacy = constant({HasMet = function(_, id) return id ~= options.unmet end})
        player.GetInfluence = constant({GetTokensToGive = constant(options.envoys)})
        player.GetTechs = constant({GetScienceYield = constant(options.science)})
        culture.GetCultureYield = constant(options.culture)
    end
    local game = {GetCurrentGameTurn = constant(40), IsAllowStrategicCommands = function(id)
        assert(id == 1)
        if options.badPermission then error("no strategic command status") end
        return options.permission ~= false
    end}
    if options.missing then game[options.missing], culture[options.missing] = nil, nil end
    -- Only Gathering Storm has these (civ6_ai_fix_names.json): its World Congress can ban a card.
    if options.ruleset and options.ruleset ~= "RULESET_EXPANSION_2" then culture.IsPolicyBanned, culture.CanPolicyBeSlotted = nil, nil end
    if options.unknown then culture[options.unknown] = constant(nil) end
    if options.unreadable then culture.GetSlotPolicy = constant(10000) end
    local env = setmetatable({GameInfo = info, PlayerManager = manager, Players = {[1] = player}, Game = game,
        CityProductionDirectives = action,
        DefenseTypes = {DISTRICT_GARRISON = 1, DISTRICT_OUTER = 2},
        GameConfiguration = {GetRuleSet = options.ruleset and constant(options.ruleset)},
        eligible = constant(options.eligible ~= false), unitInfo = function(unit) return unit end,
        read = function(object, method, fallback, ...)
            if object and object[method] then
                local result = object[method](object, ...)
                if result ~= nil then return result end
            end
            return fallback
        end}, {__index = _G})
    local activate
    if options.drive then
        env.civvisGame = options.enabled ~= false
        env.GameConfiguration.IsAnyMultiplayer = constant(options.multiplayer == true)
        player.IsTurnActive = constant(true)
        if not options.noEvent then
            env.Events = {PlayerTurnActivated = {Add = function(f) assert(not activate) activate = f end}}
        end
    end
    local run = assert(loadstring(text .. "return chooseCards"))
    setfenv(run, env)
    local pick = run()
    if options.drive then
        options.drive(pick, activate, player, culture, env, function() return asks end)
    else
        pick(1, options.job)
    end
    assert(asks <= (options.most or 1), "one request covers every slot")
    if not asked then assert(asks == 0) return nil end
    -- The government screen clears every slot and names what goes in each.
    assert(#clears == #slots)
    for i = 1, #slots do assert(clears[i] == i - 1) end
    for i = 0, #slots - 1 do assert(asked[i], "cannot confirm an incomplete set of cards") end
    local out = {}
    for i = 0, #slots - 1 do out[i+1] = false end
    for i, hash in pairs(asked) do
        out[i+1] = string.sub(info.Policies[-hash / 7].PolicyType, 8)
    end
    return out
end
local function same(got, want)
    assert(got, "expected an order")
    for i, name in ipairs(want) do assert(got[i] == name, i .. ": " .. tostring(got[i]) .. " instead of " .. tostring(name)) end
end
local usual = {{MIL, "LIMES"}, {ECO, "CIVIL_PRESTIGE"}, {WILD, "DIPLOMATIC_LEAGUE"}}
local scholar = {{CAMPUS = 3}, {CAMPUS = 3}, {pop = 4}}

-- The gameplay callback saw the old deck. The rival selected a different
-- military card before PlayerTurnActivated, and it still wants the Campus bonus.
do
    local function visit(change, options)
        local deck = {{MIL, "LIMES"}, {ECO, "CIVIL_PRESTIGE"}, {WILD, "DIPLOMATIC_LEAGUE"}}
        options = options or {}
        options.drive = function(pick, activate, player, culture, env, asks)
            assert(activate, "a single player game listens for the rival's turn")
            pick(1, nil, 40)
            assert(asks() == 0, "do not send the previous deck")
            activate(2)
            assert(asks() == 0)
            change(deck, player, culture, env)
            activate(1)
            activate(1)
        end
        return choose(deck, scholar, options)
    end
    same(visit(function(deck) deck[1][2] = "CONSCRIPTION" end),
        {"CONSCRIPTION", "NATURAL_PHILOSOPHY", "DIPLOMATIC_LEAGUE"})
    assert(not visit(function(deck) deck[2][2] = "NATURAL_PHILOSOPHY" end),
        "no second request if the game has already taken the card")
    assert(not visit(function(_, player) player.IsTurnActive = constant(false) end))
    assert(not visit(function(_, _, _, env) env.eligible = constant(false) end))
    assert(not visit(function(_, _, c) c.GetCostToUnlockPolicies = constant(20) end))
    assert(not visit(function(_, _, c) c.GovernmentChangeMade = constant(true) end))
    assert(not visit(function(_, _, c) c.CivicCompletedThisTurn = constant(false) end))
    assert(not visit(function(_, _, _, env) env.Game.IsAllowStrategicCommands = constant(false) end))
    assert(not visit(function(_, _, _, env) env.Game.GetCurrentGameTurn = constant(41) end))
    -- The old cards can already be ideal when gameplay calls us. The rival
    -- can then give up Natural Philosophy as well as changing another slot.
    local old = {{MIL, "LIMES"}, {ECO, "NATURAL_PHILOSOPHY"}, {WILD, "DIPLOMATIC_LEAGUE"}}
    same(choose(old, scholar, {drive = function(pick, activate, _, _, _, asks)
        pick(1, nil, 40)
        assert(asks() == 0)
        old[1][2], old[2][2] = "CONSCRIPTION", "CIVIL_PRESTIGE"
        activate(1)
    end}), {"CONSCRIPTION", "NATURAL_PHILOSOPHY", "DIPLOMATIC_LEAGUE"})
    -- At seat one the gameplay clock can already say 41 while the UI still says 40.
    same(choose(usual, scholar, {drive = function(pick, activate, _, _, env, asks)
        pick(1, nil, 41)
        assert(asks() == 0)
        env.Game.GetCurrentGameTurn = constant(41)
        activate(1)
    end}), {"LIMES", "NATURAL_PHILOSOPHY", "DIPLOMATIC_LEAGUE"})
    for _, options in ipairs({{multiplayer = true}, {noEvent = true}, {open = 1}, {alreadyActivated = true}}) do
        options.drive = function(pick, activate, _, _, _, asks)
            if options.alreadyActivated then activate(1) end
            pick(1, nil, 40)
            assert(asks() == 1, "use the existing immediate window")
            if activate then activate(1) end
        end
        same(choose(usual, scholar, options), {"LIMES", "NATURAL_PHILOSOPHY", "DIPLOMATIC_LEAGUE"})
    end
    -- What the rival is building goes along.
    same(choose({{WILD, "HERITAGE_TOURISM"}}, {}, {mars = 1, known = {"FUTURE_VICTORY_SCIENCE"}, drive = function(pick, activate)
        pick(1, "LASER", 40)
        activate(1)
    end}), {"FUTURE_VICTORY_SCIENCE"})
    choose(usual, scholar, {enabled = false, drive = function(_, activate)
        assert(not activate, "a game without these rivals adds no listener")
    end})
end

-- Two Campuses with three from their neighbors are worth more than Civil Prestige.
-- The military slot is never touched and the other card stays where it was.
same(choose(usual, scholar), {"LIMES", "NATURAL_PHILOSOPHY", "DIPLOMATIC_LEAGUE"})
same(choose(usual, {{SEOWON = 5}, {}, {}}), {"LIMES", "NATURAL_PHILOSOPHY", "DIPLOMATIC_LEAGUE"})
-- Too little to gain, or not a working district: the rival's own choice stands.
assert(not choose(usual, {{CAMPUS = 1}, {CAMPUS = 1}, {}}))
assert(not choose(usual, {{CAMPUS = 9, open = true}, {}, {}}))
assert(not choose(usual, {{CAMPUS = 9, ruined = true}, {}, {}}))
assert(not choose(usual, {{HARBOR = 9}, {}, {}}))
-- Only while a change is free, only for a rival this mod plays, only what the
-- game lets that rival slot.
assert(not choose(usual, scholar, {cost = 15}))
-- The game's own AI often chooses first. A better card still takes its place, but a
-- change that is not free, or would leave a slot empty, stays out all the same.
same(choose(usual, scholar, {changed = true}), {"LIMES", "NATURAL_PHILOSOPHY", "DIPLOMATIC_LEAGUE"})
assert(not choose(usual, scholar, {changed = true, cost = 15}))
assert(not choose(usual, scholar, {changed = true, permission = false}))
-- The cards of a new government are for slots that do not show yet.
assert(not choose(usual, scholar, {government = true}))
assert(not choose(usual, scholar, {changed = true, government = true}))
assert(not choose({{ECO, "CIVIL_PRESTIGE"}, {MIL}}, {{CAMPUS = 3, THEATER = 9}, {CAMPUS = 3}}, {changed = true}))
assert(not choose(usual, scholar, {permission = false}))
assert(not choose(usual, scholar, {badPermission = true}))
assert(not choose(usual, scholar, {civic = false}))
for _, method in ipairs({"IsAllowStrategicCommands", "GetCostToUnlockPolicies", "GovernmentChangeMade",
    "GetSlotType", "GetSlotPolicy", "GetNumPolicySlots", "CivicCompletedThisTurn"}) do
    assert(not choose(usual, scholar, {missing = method}), method)
end
for _, method in ipairs({"GetCostToUnlockPolicies", "GovernmentChangeMade", "GetSlotType", "GetSlotPolicy", "GetNumPolicySlots"}) do
    assert(not choose(usual, scholar, {unknown = method}), method)
end
assert(not choose(usual, scholar, {unreadable = true}))
local limes = info.Policies.POLICY_LIMES
local hash = limes.Hash
limes.Hash = nil
assert(not choose(usual, scholar))
limes.Hash = hash
assert(not choose(usual, scholar, {eligible = false}))
assert(not choose(usual, scholar, {known = {"AESTHETICS"}}))
for _, rule in ipairs({"obsolete", "banned", "unfit"}) do assert(not choose(usual, scholar, {[rule] = "NATURAL_PHILOSOPHY"}), rule) end
-- A district shows the doubled yield while the card is in: six shown are three.
local filled = {{ECO, "NATURAL_PHILOSOPHY"}, {MIL, "LIMES"}}
same(choose(filled, {{CAMPUS = 6, THEATER = 4}}), {"AESTHETICS", "LIMES"})
assert(not choose(filled, {{CAMPUS = 8, THEATER = 4}}))
-- What is already in stays in, and nothing is asked again.
assert(not choose({{MIL, "LIMES"}, {ECO, "NATURAL_PHILOSOPHY"}, {WILD, "DIPLOMATIC_LEAGUE"}}, scholar))
-- An empty slot is filled first, and the best card gets the first pick.
same(choose({{ECO, "CIVIL_PRESTIGE"}, {ECO}}, scholar), {"CIVIL_PRESTIGE", "NATURAL_PHILOSOPHY"})
-- An open slot permits editing even between civics. Confirm requires a full set.
local vacancy = {{MIL, "LIMES"}, {ECO}}
same(choose(vacancy, scholar, {civic = false}), {"LIMES", "NATURAL_PHILOSOPHY"})
assert(not choose(vacancy, scholar, {civic = false, open = 0}))
assert(not choose(vacancy, scholar, {civic = false, missing = "GetNumPolicySlotsOpen"}))
same(choose(vacancy, scholar, {civic = false, changed = true}), {"LIMES", "NATURAL_PHILOSOPHY"})
assert(not choose(vacancy, scholar, {civic = false, cost = 1}))
assert(not choose({{ECO, "CIVIL_PRESTIGE"}, {MIL}}, {{CAMPUS = 3, THEATER = 9}, {CAMPUS = 3}}))
assert(not choose({{ECO, "NATURAL_PHILOSOPHY"}, {MIL}}, {{CAMPUS = 6, THEATER = 4}}))
assert(not choose({{MIL}, {ECO}, {WILD}}, scholar))
same(choose({{ECO, "CIVIL_PRESTIGE"}, {MIL, "LIMES"}}, {{CAMPUS = 3, THEATER = 9}, {CAMPUS = 3}}),
    {"AESTHETICS", "LIMES"})
-- With two worth having, the wildcard slot takes the second. Isolationism, which
-- forbids Settlers, goes before anything else.
same(choose(usual, {{CAMPUS = 5, THEATER = 9}, {CAMPUS = 3}}), {"LIMES", "NATURAL_PHILOSOPHY", "AESTHETICS"})
same(choose({{ECO, "LIBERALISM"}, {WILD, "ISOLATIONISM"}}, scholar), {"LIBERALISM", "NATURAL_PHILOSOPHY"})
-- One Production in every city is worth it for eight of them.
same(choose({{ECO, "CIVIL_PRESTIGE"}}, {{}, {}, {}, {}, {}, {}, {}, {}}), {"URBAN_PLANNING"})
-- Rationalism wants a crowded city or good neighbors, and the buildings.
local late = {known = {"RATIONALISM"}}
local shelf = {"LIBRARY", "UNIVERSITY", "ORACLE"}
assert(not choose({{ECO, "CIVIL_PRESTIGE"}}, {{CAMPUS = 3, pop = 14, has = shelf}, {CAMPUS = 3, pop = 14, has = shelf}}, late))
assert(not choose({{ECO, "CIVIL_PRESTIGE"}}, {{CAMPUS = 4, pop = 15}, {CAMPUS = 4, pop = 15, has = {"ORACLE"}}}, late))
same(choose({{ECO, "CIVIL_PRESTIGE"}}, {{CAMPUS = 4, pop = 15, has = shelf}}, late), {"RATIONALISM"})
-- A Library and University give six Science, as three Amphitheaters give six
-- Culture. A full bonus beats Civil Prestige. One half alone falls short.
local function policies(ruleset, pop, adjacent, full)
    local slot = {{ECO, "CIVIL_PRESTIGE"}}
    local campus = {CAMPUS = adjacent, pop = pop, has = shelf}
    local theater = {THEATER = adjacent, pop = pop, has = {"AMPHITHEATER"}}
    local function check(card, cities)
        local result = choose(slot, cities, {ruleset = ruleset, known = {card}})
        if full then same(result, {card}) else assert(not result, card) end
    end
    check("RATIONALISM", {campus})
    check("GRAND_OPERA", {theater, theater, theater})
end
policies("RULESET_STANDARD", 4, 0, true)
policies("RULESET_EXPANSION_1", 10, 3, true)
policies("RULESET_EXPANSION_1", 9, 3, false)
policies("RULESET_EXPANSION_1", 10, 2, false)
policies("RULESET_EXPANSION_2", 10, 3, false)
policies("RULESET_EXPANSION_2", 15, 4, true)
-- Each half counts on its own when more than one city qualifies.
local rise = {ruleset = "RULESET_EXPANSION_1", known = {"RATIONALISM"}}
same(choose({{ECO, "CIVIL_PRESTIGE"}}, {{CAMPUS = 0, pop = 10, has = shelf},
    {SEOWON = 3, pop = 9, has = shelf}}, rise), {"RATIONALISM"})
-- The Five-Year Plan counts the factories too.
same(choose({{ECO, "CIVIL_PRESTIGE"}}, {{CAMPUS = 1, INDUSTRIAL_ZONE = 5}}, {known = {"FIVE_YEAR_PLAN"}}), {"FIVE_YEAR_PLAN"})

-- Two city-states pay four Science and four Culture from Raj. Diplomatic League
-- can double the first Envoy, so leave the decision alone with one in hand.
local league = {{DIP, "DIPLOMATIC_LEAGUE"}}
local function council(changes)
    local options = {known = {"RAJ"}, envoys = 0, holders = {1, 1}}
    for k, v in pairs(changes or {}) do options[k] = v end
    return options
end
same(choose(league, {}, council()), {"RAJ"})
same(choose({{WILD, "DIPLOMATIC_LEAGUE"}}, {}, council()), {"RAJ"})
same(choose({{DIP}, {MIL, "LIMES"}}, {}, council({envoys = 1})), {"RAJ", "LIMES"})
assert(not choose({{DIP}, {MIL}}, {}, council()))
same(choose(league, {}, council({changed = true})), {"RAJ"})
assert(not choose(league, {}, council({permission = false})))
assert(not choose(league, {}, {known = {"RAJ"}, holders = {1, 1}}))
for _, block in ipairs({{eligible = false}, {cost = 1}, {known = {}}, {envoys = 1}, {unmet = 12}, {noList = true},
    {holders = {1, -1, 2, 0, false}}, {obsolete = "RAJ"}, {banned = "RAJ"}, {unfit = "RAJ"}}) do
    assert(not choose(league, {}, council(block)))
end
assert(not choose({{DIP, "WISSELBANKEN"}}, {}, council()))
assert(not choose({{ECO}, {MIL}}, {}, council()))
assert(not choose({{DIP, "RAJ"}}, {}, council()))

-- Compare the two late cards on this rival's own yields. Preserve valuable
-- cards already in wildcards and request the whole change only once.
local agency, activism = "INTERNATIONAL_SPACE_AGENCY", "COLLECTIVE_ACTIVISM"
local lateCards = council({known = {agency, activism, "RAJ"}, science = 320, culture = 200})
same(choose(league, {}, lateCards), {agency})
same(choose({{DIP, "WISSELBANKEN"}, {DIP, "DIPLOMATIC_LEAGUE"}}, {}, lateCards), {"WISSELBANKEN", agency})
same(choose({{DIP}, {WILD}, {DIP, "WISSELBANKEN"}}, {}, lateCards), {agency, activism, "WISSELBANKEN"})
same(choose({{DIP, agency}, {DIP, "DIPLOMATIC_LEAGUE"}}, {}, lateCards), {agency, activism})
same(choose({{WILD}, {DIP}}, scholar, council({known = {agency, "NATURAL_PHILOSOPHY"}, science = 320})),
    {"NATURAL_PHILOSOPHY", agency})
for _, rule in ipairs({"obsolete", "banned", "unfit"}) do
    lateCards[rule] = agency
    same(choose(league, {}, lateCards), {activism})
    lateCards[rule] = nil
end
lateCards.culture = 410
same(choose(league, {}, lateCards), {activism})
lateCards.culture, lateCards.science = nil, nil
same(choose(league, {}, lateCards), {"RAJ"})
-- One city-state and a 5% boost. Science carries the same weight as a Campus.
local one = council({known = {agency, activism}, holders = {1, 2}, science = 80, culture = 100})
assert(not choose(league, {}, one))
one.culture = 101
same(choose(league, {}, one), {activism})
one.science = 81
same(choose(league, {}, one), {agency})
assert(not choose({{WILD, agency}}, scholar, council({known = {"NATURAL_PHILOSOPHY"}, science = 300})))
assert(not choose({{WILD, activism}}, scholar, council({known = {"NATURAL_PHILOSOPHY"}, culture = 300})))
-- A total of 80 with two city-states includes about 7.3 Culture from the
-- card in play. Compare against 7.5 from the two Campuses.
same(choose({{WILD, activism}}, scholar, council({known = {"NATURAL_PHILOSOPHY"}, culture = 80})),
    {"NATURAL_PHILOSOPHY"})
assert(not choose({{WILD, activism}}, {{THEATER = 4}}, council({known = {"AESTHETICS"}})))

-- A treasury losing five Gold a turn has eight turns left. A vacant slot
-- needs no sacrifice. Otherwise, give up only an idle wall bonus.
local early, lateUpkeep = "CONSCRIPTION", "LEVEE_EN_MASSE"
local walls = {{MIL, "LIMES"}}
local quiet = {{current = 0, size = 0}, {current = -710}}
local function deficit(changes)
    local options = {known = {early}, treasury = {gold = 40, income = 15, cost = 20, upkeep = 7}}
    for k, v in pairs(changes or {}) do options[k] = v end
    return options
end
same(choose(walls, quiet, deficit()), {early})
same(choose(walls, quiet, deficit({known = {early, lateUpkeep}, obsolete = early})), {lateUpkeep})
same(choose(walls, quiet, deficit({known = {early, lateUpkeep}})), {lateUpkeep})
same(choose({{WILD, "LIMES"}}, quiet, deficit()), {early})
same(choose({{MIL, "LIMES"}, {MIL}}, quiet, deficit()), {"LIMES", early})
same(choose({{MIL, "LIMES"}, {WILD}}, quiet, deficit()), {"LIMES", early})
same(choose({{MIL, "LIMES"}, {MIL}}, {{current = 350}}, deficit({civic = false})), {"LIMES", early})
same(choose({{MIL, "AGOGE"}, {WILD}}, quiet, deficit()), {"AGOGE", early})
assert(not choose({{MIL, "AGOGE"}}, quiet, deficit()))
assert(not choose({{ECO}}, quiet, deficit()))
assert(not choose({{MIL}, {ECO}}, quiet, deficit()))
assert(not choose({{MIL, early}, {MIL, "LIMES"}}, quiet, deficit({known = {lateUpkeep}})))
-- With money to spare a science card can take an idle wildcard Limes.
-- While any city needs walls, look for another slot instead.
local campus = {{CAMPUS = 8, current = -710}}
local wildLimes = {{WILD, "LIMES"}}
local surplus = {known = {"NATURAL_PHILOSOPHY"}, treasury = {gold = 103, income = 74, cost = 23}}
-- At the start of a rival turn a one-item queue can still have no
-- current hash. Its entry may be a wall, even with no production yet.
do
    for _, entry in ipairs({{Directive = action.TRAIN, UnitType = 10}, {Directive = action.PROJECT},
        {Directive = action.ZONE}, {Directive = action.CONSTRUCT, BuildingType = 1}}) do
        local queue = {current = 0, entry = entry}
        same(choose(walls, {queue}, deficit()), {early})
        same(choose(wildLimes, {queue, campus[1]}, surplus), {"NATURAL_PHILOSOPHY"})
    end
    for _, entry in ipairs({{Directive = action.CONSTRUCT, BuildingType = 350},
        {Directive = action.CONSTRUCT, BuildingType = -200}, {Directive = action.CONSTRUCT, BuildingType = 9999},
        {Directive = action.CONSTRUCT}, {Directive = 99}, {}, "?"}) do
        local queue = {current = 0, entry = entry}
        assert(not choose(walls, {queue}, deficit()))
        assert(not choose(wildLimes, {queue, campus[1]}, surplus))
    end
end
same(choose(wildLimes, campus, surplus), {"NATURAL_PHILOSOPHY"})
-- Even when a large army would qualify for a discount at peace,
-- a healthy treasury does not call for a military policy change.
do
    local units = {}
    for i = 1, 9 do units[i] = {Maintenance = 3} end
    local paid = deficit({rival = true, known = {early}, treasury = {
        gold = 200, cost = 25, income = 30, upkeep = 20, units = units}})
    assert(not choose(walls, quiet, paid))
    paid.known = {early, lateUpkeep}
    assert(not choose(wildLimes, {{current = 0, entry = {Directive = action.ZONE}}}, paid))
    paid.known = {early, "NATURAL_PHILOSOPHY"}
    same(choose(wildLimes, campus, paid), {"NATURAL_PHILOSOPHY"})
    paid.treasury.gold, paid.treasury.income = 8, 20
    same(choose(walls, quiet, paid), {early})
    assert(not choose(walls, {{current = 0, entry = {Directive = action.CONSTRUCT, BuildingType = 350}}}, paid))
end
same(choose({{WILD, "LIMES"}, {ECO, "LIBERALISM"}}, {{CAMPUS = 8, current = 350}}, surplus),
    {"LIMES", "NATURAL_PHILOSOPHY"})
for _, active in ipairs({{current = 350}, {current = -200}, {current = -710, siege = true},
    {current = -710, size = 2}, {current = -710, missing = true}, {current = 0}, {}}) do
    assert(not choose(walls, {quiet[1], active}, deficit()))
    assert(not choose(wildLimes, {campus[1], active}, surplus))
end
-- Classical Republic has no military slot. Limes can occupy its wildcard
-- before the rival even knows Masonry. Only that slot can help a Settler.
do
    local republic = {{ECO, "URBAN_PLANNING"}, {ECO, "NATURAL_PHILOSOPHY"}, {DIP, "DIPLOMATIC_LEAGUE"}, {WILD, "LIMES"}}
    local train = {current = info.Units.UNIT_SETTLER.Hash}
    local function expansion(changes)
        local o = {known = {"COLONIZATION"}, research = info.Technologies.TECH_WRITING.Index,
            masonry = false, treasury = surplus.treasury}
        for k, v in pairs(changes or {}) do o[k] = v end
        return o
    end
    same(choose(republic, {quiet[1], train}, expansion({changed = true})),
        {"URBAN_PLANNING", "NATURAL_PHILOSOPHY", "DIPLOMATIC_LEAGUE", "COLONIZATION"})
    same(choose(wildLimes, {train, train}, expansion()), {"COLONIZATION"})
    local queued = {current = 0, entry = {Directive = action.TRAIN, UnitType = 10}}
    same(choose(wildLimes, {queued}, expansion()), {"COLONIZATION"})
    assert(not choose(wildLimes, {queued, {current = 350}}, expansion()))
    assert(not choose(walls, {train}, expansion()))
    assert(not choose({{ECO, "COLONIZATION"}, {WILD, "LIMES"}}, {train}, expansion()))
    assert(not choose(wildLimes, quiet, expansion()))
    assert(not choose(wildLimes, {{size = 0, current = train.current}}, expansion()))
    for _, city in ipairs({{current = 350}, {current = -200}, {current = -710, siege = true},
        {current = train.current, size = 2}, {current = 0, size = 1}, {missing = true}, {}}) do
        assert(not choose(wildLimes, {train, city}, expansion()))
    end
    for _, block in ipairs({{masonry = true}, {research = info.Technologies.TECH_MASONRY.Index}, {research = -1},
        {research = 99999}, {research = false}, {eligible = false}, {government = true}, {permission = false}, {cost = 1}, {civic = false},
        {known = {}}, {banned = "COLONIZATION"}, {obsolete = "COLONIZATION"}, {unfit = "COLONIZATION"},
        {treasury = deficit().treasury}}) do
        assert(not choose(wildLimes, {train}, expansion(block)))
    end
    local unknown = expansion()
    unknown.masonry = nil
    assert(not choose(wildLimes, {train}, unknown))
    info.Buildings.BUILDING_WALLS.PrereqTech = "TECH_WRITING"
    assert(not choose(wildLimes, {train}, expansion()))
    info.Buildings.BUILDING_WALLS.PrereqTech = "TECH_MASONRY"
    -- An existing card upgrade or an urgent cut to upkeep still comes first.
    same(choose(wildLimes, {train, campus[1]}, expansion({known = {"NATURAL_PHILOSOPHY", "COLONIZATION"}})),
        {"NATURAL_PHILOSOPHY"})
    same(choose({{ECO, "CIVIL_PRESTIGE"}, {WILD, "LIMES"}}, {train, campus[1]},
        expansion({known = {"NATURAL_PHILOSOPHY", "COLONIZATION"}})), {"NATURAL_PHILOSOPHY", "LIMES"})
    same(choose(wildLimes, {train}, expansion({known = {early, "COLONIZATION"}, treasury = deficit().treasury})), {early})
end
for _, block in ipairs({{eligible = false}, {government = true}, {permission = false}, {cost = 1}, {civic = false},
    {known = {}}, {banned = early}, {obsolete = early}, {unfit = early}}) do
    assert(not choose(walls, quiet, deficit(block)))
end
for _, method in ipairs({"IsPolicyUnlocked", "IsPolicyObsolete", "IsPolicyBanned", "CanPolicyBeSlotted"}) do
    assert(not choose(walls, quiet, deficit({unknown = method})), method)
end
for name, value in pairs({gold = 40.01, income = 20, cost = 14, upkeep = 0}) do
    local options = deficit()
    options.treasury[name] = value
    assert(not choose(walls, quiet, options), name)
    options.treasury[name] = nil
    assert(not choose(walls, quiet, options), name)
end
-- A single complete request can both cut upkeep and increase Science.
-- A wildcard cutting upkeep cannot be spent a second time.
local broke = deficit({known = {early, "NATURAL_PHILOSOPHY"}})
broke.treasury.gold = 0
-- A yield card placed in this pass can use a different seat. It must
-- not consume the last vacancy needed to keep the army paid.
same(choose({{WILD}}, campus, broke), {early})
same(choose({{MIL, "AGOGE"}, {WILD}}, campus, broke), {"AGOGE", early})
same(choose({{WILD}, {WILD}}, campus, broke), {"NATURAL_PHILOSOPHY", early})
same(choose({{WILD}, {ECO}}, campus, broke), {early, "NATURAL_PHILOSOPHY"})
same(choose({{WILD}}, campus, deficit({known = {early, "NATURAL_PHILOSOPHY"}, banned = early})), {"NATURAL_PHILOSOPHY"})
same(choose({{WILD}}, campus, surplus), {"NATURAL_PHILOSOPHY"})
assert(not choose({{WILD, "NATURAL_PHILOSOPHY"}}, campus, broke))
same(choose({{MIL, "LIMES"}, {ECO}}, campus, broke), {early, "NATURAL_PHILOSOPHY"})
same(choose({{MIL, "LIMES"}, {WILD}}, campus, broke), {early, "NATURAL_PHILOSOPHY"})
same(choose({{MIL, "LIMES"}, {ECO}}, {{CAMPUS = 8, current = 350}}, broke), {"LIMES", "NATURAL_PHILOSOPHY"})
assert(not choose({{WILD, early}}, campus, broke))
assert(not choose({{WILD, lateUpkeep}}, campus, broke))
assert(not choose({{WILD, "LIMES"}}, {{CAMPUS = 8, current = 350}}, broke))
do
    local attack = {quiet[1], {CAMPUS = 8, siege = true, current = -710}}
    local defend = {known = {"BASTIONS", "NATURAL_PHILOSOPHY", early}, treasury = surplus.treasury}
    local held = {{WILD, "BASTIONS"}}
    assert(not choose(held, attack, defend))
    same(choose(held, campus, defend), {"NATURAL_PHILOSOPHY"})
    same(choose({{MIL}, {WILD}}, attack, defend), {"BASTIONS", "NATURAL_PHILOSOPHY"})
    same(choose({{WILD}}, attack, defend), {"BASTIONS"})
    same(choose({{WILD, "BASTIONS"}, {ECO}}, attack, defend), {"BASTIONS", "NATURAL_PHILOSOPHY"})
    local urgent = deficit({known = defend.known})
    same(choose({{WILD}}, attack, urgent), {early})
    same(choose({{MIL}, {WILD}}, attack, urgent), {early, "BASTIONS"})
    same(choose({{MIL, "LIMES"}, {WILD}}, attack, urgent), {"LIMES", early})
    assert(not choose({{MIL, "AGOGE"}}, attack, defend))
    assert(not choose({{MIL}}, {{missing = true}}, defend))
    for _, why in ipairs({"banned", "obsolete", "unfit"}) do
        assert(not choose({{MIL}}, attack, {known = defend.known, treasury = defend.treasury, [why] = "BASTIONS"}))
    end
    for _, blocked in ipairs({{eligible = false}, {government = true}, {permission = false}, {cost = 1}, {known = {}}}) do
        assert(not choose({{MIL}}, attack, setmetatable(blocked, {__index = defend})))
    end
end
broke.treasury.income = broke.treasury.cost
-- Current income already includes the discount. Dropping the card would
-- run this rival out of gold again. Ignore units with free upkeep.
broke.treasury.units = {{Maintenance = 2}, {Maintenance = 0}}
assert(not choose({{WILD, early}}, campus, broke))
broke.treasury.gold = 16
assert(not choose({{WILD, lateUpkeep}}, campus, broke))
same(choose({{WILD, early}}, campus, broke), {"NATURAL_PHILOSOPHY"})
broke.treasury.gold = 17
same(choose({{WILD, lateUpkeep}}, campus, broke), {"NATURAL_PHILOSOPHY"})
-- A new government puts the cards to sleep. Send the whole set once more, also
-- where every card stays, and then leave it alone until the next one.
do
    local kept = {"LIMES", "CIVIL_PRESTIGE", "DIPLOMATIC_LEAGUE"}
    same(choose(usual, {}, {known = {}, under = 3}), kept)
    same(choose(usual, scholar, {under = 3}), {"LIMES", "NATURAL_PHILOSOPHY", "DIPLOMATIC_LEAGUE"})
    for _, closed in ipairs({{government = true}, {cost = 1}, {civic = false}, {permission = false}, {eligible = false}}) do
        assert(not choose(usual, {}, setmetatable(closed, {__index = {known = {}, under = 3}})))
    end
    local slots = {{MIL, "LIMES"}, {ECO, "CIVIL_PRESTIGE"}, {WILD, "DIPLOMATIC_LEAGUE"}}
    same(choose(slots, {}, {known = {}, most = 2, drive = function(pick, _, _, culture, _, asks)
        local function under(government, want)
            culture.GetCurrentGovernment = constant(government)
            for _ = 1, 3 do pick(1) end
            assert(asks() == want, government .. ": " .. asks() .. " requests, not " .. want)
        end
        under(3, 1)
        -- Never send a partial set, and one that was not sent does not count.
        slots[2][2] = nil
        under(4, 1)
        slots[2][2] = "CIVIL_PRESTIGE"
        under(4, 2)
    end}), kept)
end
-- The game can replace an obsolete card without changing government.
-- The visible slot then already contains the card the rival wants.
do
    local function replace(multiplayer)
        local slots = {{MIL, "CONSCRIPTION"}, {ECO, "CIVIL_PRESTIGE"}, {WILD, "DIPLOMATIC_LEAGUE"}}
        local opts = {under = 3, multiplayer = multiplayer, most = 2,
            known = {"CONSCRIPTION", "LEVEE_EN_MASSE", "CIVIL_PRESTIGE", "DIPLOMATIC_LEAGUE"}}
        opts.drive = function(pick, activate, _, culture, env, asks)
            pick(1)
            assert(asks() == 1)
            env.Game.GetCurrentGameTurn = constant(41)
            slots[1][2] = "LEVEE_EN_MASSE"
            pick(1)
            assert(asks() == 1, "a normal change alone does not call for a refresh")
            opts.obsolete = "CONSCRIPTION"
            culture.GetCostToUnlockPolicies = constant(100)
            pick(1)
            assert(asks() == 1, "do not buy a refresh")
            culture.GetCostToUnlockPolicies = constant(0)
            slots[2][2] = nil
            pick(1)
            assert(asks() == 1, "do not clear a partial deck")
            slots[2][2] = "CIVIL_PRESTIGE"
            opts.banned = "LEVEE_EN_MASSE"
            pick(1)
            assert(asks() == 1, "do not resubmit a banned card")
            opts.banned = nil
            opts.unfit = "DIPLOMATIC_LEAGUE"
            pick(1)
            assert(asks() == 1, "check every retained card")
            opts.unfit = nil
            if not multiplayer then
                local request = culture.RequestPolicyChanges
                local refused = false
                culture.RequestPolicyChanges = function() refused = true return false end
                pick(1, nil, 41)
                assert(not refused)
                activate(1)
                assert(refused, "wait for actual activation before refreshing")
                culture.RequestPolicyChanges = request
                env.Game.GetCurrentGameTurn = constant(42)
            end
            pick(1)
            assert(asks() == (multiplayer and 1 or 2), "a local replacement needs a full refresh")
            pick(1)
            assert(asks() == (multiplayer and 1 or 2), "no repeat on the same deck")
        end
        return choose(slots, {}, opts)
    end
    same(replace(false), {"LEVEE_EN_MASSE", "CIVIL_PRESTIGE", "DIPLOMATIC_LEAGUE"})
    same(replace(true), {"CONSCRIPTION", "CIVIL_PRESTIGE", "DIPLOMATIC_LEAGUE"})
end
-- A slot gained or lost without a government change can also stop
-- the retained cards working. Never leave a hole or pay to confirm.
do
    local function resize(multiplayer)
        local slots = {{MIL, "CONSCRIPTION"}, {ECO, "CIVIL_PRESTIGE"}}
        local opts = {under = 3, multiplayer = multiplayer, most = 3,
            known = {"CONSCRIPTION", "CIVIL_PRESTIGE", "DIPLOMATIC_LEAGUE"}}
        opts.drive = function(pick, _, _, culture, _, asks)
            culture.GetNumPolicySlots = function() return #slots end
            pick(1)
            slots[3] = {WILD}
            pick(1)
            assert(asks() == 1, "no partial deck for a new slot")
            slots[3][2] = "DIPLOMATIC_LEAGUE"
            culture.GetCostToUnlockPolicies = constant(20)
            pick(1)
            assert(asks() == 1, "wait for a free window")
            culture.GetCostToUnlockPolicies = constant(0)
            opts.banned = "DIPLOMATIC_LEAGUE"
            pick(1)
            assert(asks() == 1, "do not refresh a banned card")
            opts.banned = nil
            pick(1)
            pick(1)
            assert(asks() == (multiplayer and 1 or 2), "one complete local request after a slot is added")
            slots[3] = nil
            pick(1)
            pick(1)
            assert(asks() == (multiplayer and 1 or 3), "one complete local request after a slot is lost")
        end
        same(choose(slots, {}, opts), {"CONSCRIPTION", "CIVIL_PRESTIGE"})
    end
    resize(false)
    resize(true)
end
do
    local held = {{ECO, "LIBERALISM"}}
    same(choose(held, {}, {job = "STATUE", known = {"SKYSCRAPERS"}}), {"SKYSCRAPERS"})
    assert(not choose(held, {}, {job = "CONGRESS", known = {"SKYSCRAPERS"}}))
    assert(not choose(held, {}, {job = "STATUE", known = {"SKYSCRAPERS"}, banned = "SKYSCRAPERS"}))
end
-- Aerospace Contractors is a wildcard. Tourism only gives way in the space race.
do
    local supply, art, music = "FUTURE_VICTORY_SCIENCE", "HERITAGE_TOURISM", "SATELLITE_BROADCASTS"
    local wild = {{WILD, art}}
    local racing = {job = "LASER", mars = 1, known = {supply}}
    -- Firaxis may already have filled the same slots in this free window.
    same(choose(wild, {}, {job = "LASER", mars = 1, known = {supply}, changed = true}), {supply})
    for _, job in ipairs({"RESEARCH", "LAUNCH", "LASER"}) do
        same(choose(wild, {}, {job = job, mars = 1, known = {supply}}), {supply})
    end
    same(choose({{WILD, music}, {WILD}}, {}, racing), {music, supply})
    same(choose({{ECO, art}, {WILD, "LIBERALISM"}}, {}, racing), {"LIBERALISM", supply})
    same(choose({{WILD, "CIVIL_PRESTIGE"}, {ECO, music}}, {}, racing), {supply, "CIVIL_PRESTIGE"})
    assert(not choose({{ECO, art}}, {}, racing))
    assert(not choose({{ECO, art}, {WILD, "INTEGRATED_SPACE_CELL"}}, {}, racing))
    assert(not choose({{WILD, "LIBERALISM"}, {WILD, "LEVEE_EN_MASSE"}}, {}, racing))
    assert(not choose({{WILD, supply}, {WILD, music}}, {}, racing))
    assert(not choose({{WILD, art}, {MIL}}, {}, racing), "never send a partial change")
    for _, change in ipairs({{job = "TOUR"}, {job = "PORT"}, {mars = 0}, {mars = false}, {known = {}},
            {eligible = false}, {government = true}, {changed = true, government = true}, {permission = false},
            {cost = 8}, {banned = supply}, {unfit = supply}, {obsolete = supply}}) do
        assert(not choose(wild, {}, setmetatable(change, {__index = racing})))
    end
    local mars = info.Projects.PROJECT_LAUNCH_MARS_BASE
    info.Projects.PROJECT_LAUNCH_MARS_BASE = nil
    assert(not choose(wild, {}, racing))
    info.Projects.PROJECT_LAUNCH_MARS_BASE = mars
    -- Keep the aluminum even while a high-value science card competes for a wildcard.
    local science = {job = "LASER", mars = 1, known = {supply, "NATURAL_PHILOSOPHY"}}
    -- Real free changes had both Tourism cards. We used to spend both
    -- on yields before checking whether the expedition needed Aluminum.
    same(choose(wild, campus, science), {supply})
    same(choose({{ECO, art}, {WILD, music}}, campus, science), {"NATURAL_PHILOSOPHY", supply})
    same(choose({{ECO}, {WILD, art}}, {}, racing), {art, supply})
    assert(not choose({{WILD, supply}}, campus, science))
    same(choose({{WILD, supply}, {ECO, music}}, campus, science), {supply, "NATURAL_PHILOSOPHY"})
    local saving = deficit({job = "LAUNCH", mars = 1, known = {supply, early}})
    same(choose({{WILD}}, quiet, saving), {early})
    same(choose({{WILD}, {WILD, music}}, quiet, saving), {early, supply})
    same(choose({{MIL, "LIMES"}, {WILD, art}}, quiet, saving), {early, supply})
end
do
    info.GreatWorks = {}
    for i, name in ipairs({"SCULPTURE", "RELIGIOUS", "ARTIFACT", "LANDSCAPE", "PORTRAIT", "WRITING", "RELIC", "MUSIC"}) do
        info.GreatWorks[i] = {GreatWorkObjectType = "GREATWORKOBJECT_" .. name}
    end
    local card, slot = "HERITAGE_TOURISM", {{ECO, "LIBERALISM"}}
    local tour = {job = "TOUR", known = {card}}
    local eight = {{works = {1, "EMPTY", 3}}, {works = {3}}}
    same(choose(slot, eight, tour), {card})
    same(choose(slot, {{works = {1, 2, 4, 5}}}, {job = "STAGE", known = {card}}), {card})
    same(choose(slot, {{works = {3, 3, 3}}}, tour), {card})
    assert(not choose(slot, {{works = {1, 2, 3, 6, 7, 8, "EMPTY", 90}}}, tour))
    assert(not choose(slot, eight, {job = "TOUR", known = {card}, banned = card}))
    assert(not choose(slot, eight, {job = "LAUNCH", known = {card}}))
    assert(not choose(slot, {{}}, tour))
    assert(not choose({{ECO, card}}, {{CAMPUS = 25, works = {1, 2, 4, 5}}}, {job = "TOUR"}))
    info.GreatWorks = nil
    assert(not choose(slot, eight, tour))
end
print("ok: policy cards")
