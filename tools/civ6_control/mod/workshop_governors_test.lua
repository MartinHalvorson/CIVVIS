-- Legal, zero-cheat Governor steering tests against the built subscriber Lua.
-- Run from the repository root under Lua 5.1.
local here = arg and arg[0]:match("(.*)/[^/]*$") or "tools/civ6_control/mod"
local file = assert(io.open(here .. "/workshop_rivals_test.lua"))
local setup = assert(file:read("*a"):match("^(.-)\nlocal h = world%(%)"),
    "expected the Workshop game fixture before its first match")
file:close()
local world, constant, report = assert(loadstring(setup .. "\nreturn world, constant, report"))()
local text = assert(report:match("(local governorLaneAliases =.-local function chooseGovernors%(id, lane, support%).-\nend\n)"),
    "expected Governors.lua block inside built CivvisReport.lua")
assert(report:find("ExposedMembers.CivvisRivalsGovernors = civvisGame and chooseGovernors or nil", 1, true))
assert(not text:find("ChangeGovernorPoints", 1, true), "zero-cheat rule: Governors.lua must never touch ChangeGovernorPoints")

-- Exact Gathering Storm DebugGameplay.sqlite rows:
--   Governors: {Index, GovernorType, AssignCityState, TraitType, Types.Hash}
local gsGovernors = {
    {0, "GOVERNOR_THE_DEFENDER",         0, nil, 1628120902},
    {1, "GOVERNOR_THE_AMBASSADOR",       1, nil, 639110662},
    {2, "GOVERNOR_THE_CARDINAL",         0, nil, 881141369},
    {3, "GOVERNOR_THE_RESOURCE_MANAGER", 0, nil, 1828256809},
    {4, "GOVERNOR_THE_BUILDER",          0, nil, 1759071014},
    {5, "GOVERNOR_THE_EDUCATOR",         0, nil, -1082199467},
    {6, "GOVERNOR_THE_MERCHANT",         0, nil, 1081370761},
    {7, "GOVERNOR_IBRAHIM",              1, "TRAIT_LEADER_SULEIMAN_GOVERNOR", 1871818684},
}

-- Exact Gathering Storm DebugGameplay.sqlite GovernorPromotions + Sets + Prereqs:
--   {GovernorType, Index, PromotionType, Level, Column, BaseAbility, Types.Hash, {PrereqTypes...}}
local gsPromotions = {
    {"GOVERNOR_THE_DEFENDER", 0, "GOVERNOR_PROMOTION_REDOUBT", 0, 1, 1, -666530767, {}},
    {"GOVERNOR_THE_DEFENDER", 1, "GOVERNOR_PROMOTION_GARRISON_COMMANDER", 1, 0, 0, -1798401920, {"GOVERNOR_PROMOTION_REDOUBT"}},
    {"GOVERNOR_THE_DEFENDER", 2, "GOVERNOR_PROMOTION_DEFENSE_LOGISTICS", 1, 2, 0, -612362363, {"GOVERNOR_PROMOTION_REDOUBT"}},
    {"GOVERNOR_THE_DEFENDER", 3, "GOVERNOR_PROMOTION_EMBRASURE", 2, 1, 0, 397664712, {"GOVERNOR_PROMOTION_GARRISON_COMMANDER", "GOVERNOR_PROMOTION_DEFENSE_LOGISTICS"}},
    {"GOVERNOR_THE_DEFENDER", 4, "GOVERNOR_PROMOTION_AIR_DEFENSE_INITIATIVE", 3, 0, 0, -73961048, {"GOVERNOR_PROMOTION_EMBRASURE"}},
    {"GOVERNOR_THE_DEFENDER", 5, "GOVERNOR_PROMOTION_EDUCATOR_ARMS_RACE_PROPONENT", 3, 2, 0, 273628191, {"GOVERNOR_PROMOTION_EMBRASURE"}},

    {"GOVERNOR_THE_AMBASSADOR", 6, "GOVERNOR_PROMOTION_AMBASSADOR_MESSENGER", 0, 1, 1, 110858044, {}},
    {"GOVERNOR_THE_AMBASSADOR", 7, "GOVERNOR_PROMOTION_AMBASSADOR_EMISSARY", 1, 0, 0, 854041117, {"GOVERNOR_PROMOTION_AMBASSADOR_MESSENGER"}},
    {"GOVERNOR_THE_AMBASSADOR", 8, "GOVERNOR_PROMOTION_AMBASSADOR_AFFLUENCE", 1, 2, 0, -989892191, {"GOVERNOR_PROMOTION_AMBASSADOR_MESSENGER"}},
    {"GOVERNOR_THE_AMBASSADOR", 9, "GOVERNOR_PROMOTION_LOCAL_INFORMANTS", 2, 0, 0, 308274133, {"GOVERNOR_PROMOTION_AMBASSADOR_EMISSARY"}},
    {"GOVERNOR_THE_AMBASSADOR", 10, "GOVERNOR_PROMOTION_AMBASSADOR_FOREIGN_INVESTOR", 2, 2, 0, 867509429, {"GOVERNOR_PROMOTION_AMBASSADOR_AFFLUENCE"}},
    {"GOVERNOR_THE_AMBASSADOR", 11, "GOVERNOR_PROMOTION_AMBASSADOR_PUPPETEER", 3, 1, 0, -1393356649, {"GOVERNOR_PROMOTION_LOCAL_INFORMANTS", "GOVERNOR_PROMOTION_AMBASSADOR_FOREIGN_INVESTOR"}},

    {"GOVERNOR_THE_CARDINAL", 12, "GOVERNOR_PROMOTION_CARDINAL_BISHOP", 0, 1, 1, 1046772354, {}},
    {"GOVERNOR_THE_CARDINAL", 13, "GOVERNOR_PROMOTION_CARDINAL_GRAND_INQUISITOR", 1, 0, 0, -1169445237, {"GOVERNOR_PROMOTION_CARDINAL_BISHOP"}},
    {"GOVERNOR_THE_CARDINAL", 14, "GOVERNOR_PROMOTION_CARDINAL_LAYING_ON_OF_HANDS", 1, 2, 0, 329352432, {"GOVERNOR_PROMOTION_CARDINAL_BISHOP"}},
    {"GOVERNOR_THE_CARDINAL", 15, "GOVERNOR_PROMOTION_CARDINAL_CITADEL_OF_GOD", 2, 1, 0, 988185986, {"GOVERNOR_PROMOTION_CARDINAL_GRAND_INQUISITOR", "GOVERNOR_PROMOTION_CARDINAL_LAYING_ON_OF_HANDS"}},
    {"GOVERNOR_THE_CARDINAL", 16, "GOVERNOR_PROMOTION_CARDINAL_PATRON_SAINT", 3, 0, 0, 283914776, {"GOVERNOR_PROMOTION_CARDINAL_CITADEL_OF_GOD"}},
    {"GOVERNOR_THE_CARDINAL", 17, "GOVERNOR_PROMOTION_CARDINAL_DIVINE_ARCHITECT", 3, 2, 0, -1246582847, {"GOVERNOR_PROMOTION_CARDINAL_CITADEL_OF_GOD"}},

    {"GOVERNOR_THE_RESOURCE_MANAGER", 18, "GOVERNOR_PROMOTION_RESOURCE_MANAGER_GROUNDBREAKER", 0, 1, 1, 1522989637, {}},
    {"GOVERNOR_THE_RESOURCE_MANAGER", 19, "GOVERNOR_PROMOTION_RESOURCE_MANAGER_SURPLUS_LOGISTICS", 1, 0, 0, -323567035, {"GOVERNOR_PROMOTION_RESOURCE_MANAGER_GROUNDBREAKER"}},
    {"GOVERNOR_THE_RESOURCE_MANAGER", 20, "GOVERNOR_PROMOTION_RESOURCE_MANAGER_EXPEDITION", 1, 2, 0, 201364422, {"GOVERNOR_PROMOTION_RESOURCE_MANAGER_GROUNDBREAKER"}},
    {"GOVERNOR_THE_RESOURCE_MANAGER", 21, "GOVERNOR_PROMOTION_RESOURCE_MANAGER_INDUSTRIALIST", 2, 0, 0, 1417515462, {"GOVERNOR_PROMOTION_RESOURCE_MANAGER_SURPLUS_LOGISTICS"}},
    {"GOVERNOR_THE_RESOURCE_MANAGER", 22, "GOVERNOR_PROMOTION_RESOURCE_MANAGER_BLACK_MARKETEER", 2, 2, 0, -1846904869, {"GOVERNOR_PROMOTION_RESOURCE_MANAGER_EXPEDITION"}},
    {"GOVERNOR_THE_RESOURCE_MANAGER", 23, "GOVERNOR_PROMOTION_RESOURCE_MANAGER_VERTICAL_INTEGRATION", 3, 1, 0, -1123266087, {"GOVERNOR_PROMOTION_RESOURCE_MANAGER_INDUSTRIALIST", "GOVERNOR_PROMOTION_RESOURCE_MANAGER_BLACK_MARKETEER"}},

    {"GOVERNOR_THE_BUILDER", 24, "GOVERNOR_PROMOTION_BUILDER_GUILDMASTER", 0, 1, 1, 633913796, {}},
    {"GOVERNOR_THE_BUILDER", 25, "GOVERNOR_PROMOTION_ZONING_COMMISSIONER", 1, 0, 0, -1434149405, {"GOVERNOR_PROMOTION_BUILDER_GUILDMASTER"}},
    {"GOVERNOR_THE_BUILDER", 26, "GOVERNOR_PROMOTION_AQUACULTURE", 1, 2, 0, -122625491, {"GOVERNOR_PROMOTION_BUILDER_GUILDMASTER"}},
    {"GOVERNOR_THE_BUILDER", 27, "GOVERNOR_PROMOTION_REINFORCED_INFRASTRUCTURE", 2, 0, 0, 1298004032, {"GOVERNOR_PROMOTION_ZONING_COMMISSIONER"}},
    {"GOVERNOR_THE_BUILDER", 28, "GOVERNOR_PROMOTION_WATER_WORKS", 2, 2, 0, -1863467223, {"GOVERNOR_PROMOTION_AQUACULTURE"}},
    {"GOVERNOR_THE_BUILDER", 29, "GOVERNOR_PROMOTION_PARKS_RECREATION", 3, 1, 0, 1630405030, {"GOVERNOR_PROMOTION_REINFORCED_INFRASTRUCTURE", "GOVERNOR_PROMOTION_WATER_WORKS"}},

    {"GOVERNOR_THE_EDUCATOR", 30, "GOVERNOR_PROMOTION_EDUCATOR_LIBRARIAN", 0, 1, 1, -260701711, {}},
    {"GOVERNOR_THE_EDUCATOR", 31, "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR", 1, 0, 0, -1896567561, {"GOVERNOR_PROMOTION_EDUCATOR_LIBRARIAN"}},
    {"GOVERNOR_THE_EDUCATOR", 32, "GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER", 1, 2, 0, 25974729, {"GOVERNOR_PROMOTION_EDUCATOR_LIBRARIAN"}},
    {"GOVERNOR_THE_EDUCATOR", 33, "GOVERNOR_PROMOTION_EDUCATOR_GRANTS", 2, 1, 0, 859138435, {"GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR", "GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER"}},
    {"GOVERNOR_THE_EDUCATOR", 34, "GOVERNOR_PROMOTION_MERCHANT_CURATOR", 3, 0, 0, -267596526, {"GOVERNOR_PROMOTION_EDUCATOR_GRANTS"}},
    {"GOVERNOR_THE_EDUCATOR", 35, "GOVERNOR_PROMOTION_EDUCATOR_SPACE_INITIATIVE", 3, 2, 0, -531669954, {"GOVERNOR_PROMOTION_EDUCATOR_GRANTS"}},

    {"GOVERNOR_THE_MERCHANT", 36, "GOVERNOR_PROMOTION_MERCHANT_LAND_ACQUISITION", 0, 1, 1, -526949283, {}},
    {"GOVERNOR_THE_MERCHANT", 37, "GOVERNOR_PROMOTION_MERCHANT_HARBORMASTER", 1, 0, 0, -549684962, {"GOVERNOR_PROMOTION_MERCHANT_LAND_ACQUISITION"}},
    {"GOVERNOR_THE_MERCHANT", 38, "GOVERNOR_PROMOTION_MERCHANT_FORESTRY_MANAGEMENT", 1, 2, 0, -888289208, {"GOVERNOR_PROMOTION_MERCHANT_LAND_ACQUISITION"}},
    {"GOVERNOR_THE_MERCHANT", 39, "GOVERNOR_PROMOTION_MERCHANT_TAX_COLLECTOR", 2, 1, 0, -1166926876, {"GOVERNOR_PROMOTION_MERCHANT_HARBORMASTER", "GOVERNOR_PROMOTION_MERCHANT_FORESTRY_MANAGEMENT"}},
    {"GOVERNOR_THE_MERCHANT", 40, "GOVERNOR_PROMOTION_MERCHANT_CONTRACTOR", 3, 0, 0, 1470186972, {"GOVERNOR_PROMOTION_MERCHANT_TAX_COLLECTOR"}},
    {"GOVERNOR_THE_MERCHANT", 41, "GOVERNOR_PROMOTION_MERCHANT_RENEWABLE_ENERGY", 3, 2, 0, 1767865989, {"GOVERNOR_PROMOTION_MERCHANT_TAX_COLLECTOR"}},
}

local function makeTable(list, keys)
    local t = {}
    for _, row in ipairs(list) do
        for _, k in ipairs(keys) do
            if row[k] ~= nil then t[row[k]] = row end
        end
    end
    return setmetatable(t, {__call = function()
        local i = 0
        return function() i = i + 1 return list[i] end
    end})
end

local function buildGameInfo(opts)
    opts = opts or {}
    if opts.baseGame then
        return {
            Districts = makeTable({}, {"Index", "DistrictType"}),
            DistrictReplaces = makeTable({}, {}),
            Buildings = makeTable({}, {"Index", "BuildingType"}),
        }
    end
    local govList, promoList, setList, prereqList = {}, {}, {}, {}
    for _, g in ipairs(gsGovernors) do
        govList[#govList + 1] = {
            Index = g[1], GovernorType = g[2], AssignCityState = g[3], TraitType = g[4], Hash = g[5],
        }
    end
    for _, p in ipairs(gsPromotions) do
        local govType = p[1]
        local prereqs = p[8]
        -- Simulate Rise and Fall where Curator belongs to Reyna (Merchant), not Pingala.
        if opts.xp1 and p[3] == "GOVERNOR_PROMOTION_MERCHANT_CURATOR" then
            govType = "GOVERNOR_THE_MERCHANT"
            prereqs = {"GOVERNOR_PROMOTION_MERCHANT_TAX_COLLECTOR"}
        end
        promoList[#promoList + 1] = {
            Index = p[2], GovernorPromotionType = p[3], Level = p[4], Column = p[5], BaseAbility = p[6], Hash = p[7],
        }
        setList[#setList + 1] = {GovernorType = govType, GovernorPromotion = p[3]}
        for _, req in ipairs(prereqs) do
            prereqList[#prereqList + 1] = {GovernorPromotionType = p[3], PrereqGovernorPromotion = req}
        end
    end
    if opts.rules then
        govList, promoList = opts.rules.governors, opts.rules.promotions
        setList, prereqList = opts.rules.sets, opts.rules.prereqs
    end
    local districts = {
        {Index = 0, DistrictType = "DISTRICT_CITY_CENTER"},
        {Index = 1, DistrictType = "DISTRICT_CAMPUS"},
        {Index = 2, DistrictType = "DISTRICT_THEATER"},
        {Index = 3, DistrictType = "DISTRICT_HOLY_SITE"},
        {Index = 4, DistrictType = "DISTRICT_INDUSTRIAL_ZONE"},
        {Index = 5, DistrictType = "DISTRICT_SPACEPORT"},
    }
    local buildings = {
        {Index = 0, BuildingType = "BUILDING_PALACE"},
    }
    return {
        Governors = makeTable(govList, {"Index", "GovernorType", "Hash"}),
        GovernorPromotions = makeTable(promoList, {"Index", "GovernorPromotionType", "Hash"}),
        GovernorPromotionSets = makeTable(setList, {}),
        GovernorPromotionPrereqs = makeTable(prereqList, {}),
        Districts = makeTable(districts, {"Index", "DistrictType"}),
        DistrictReplaces = makeTable({}, {}),
        Buildings = makeTable(buildings, {"Index", "BuildingType"}),
    }
end

local function makeCity(spec)
    local dists = {}
    -- Civ VI knows a siege by the district of the city center. The city itself has no such function.
    if spec.centerDamage or spec.siege ~= nil then
        dists[#dists + 1] = {
            GetType = constant(0), GetDamage = function() return spec.centerDamage or 0 end, IsUnderSiege = function() return spec.siege == true end,
            IsComplete = constant(true), IsPillaged = constant(false),
        }
    end
    local dmap = {campus = 1, theater = 2, holy = 3, industry = 4, spaceport = 5}
    for name, idx in pairs(dmap) do
        if spec[name] then
            dists[#dists + 1] = {
                GetType = constant(idx), GetDamage = constant(0),
                IsComplete = constant(true), IsPillaged = constant(false),
            }
        end
    end
    return {
        id = spec.id,
        owner = spec.owner or 1,
        GetID = constant(spec.id),
        GetOwner = constant(spec.owner or 1),
        GetPopulation = constant(spec.pop or 4),
        GetBuildings = constant({HasBuilding = function(_, idx) return spec.capital == true and idx == 0 end}),
        GetDistricts = constant({Members = function() return ipairs(dists) end}),
    }
end

-- Build a stateful, strictly contract-enforcing Governor simulation environment.
local function harness(opts)
    opts = opts or {}
    local info = buildGameInfo(opts)
    local points = opts.points or 0
    local spent = opts.spent or 0
    local appointed = {} -- govType -> {city = city|nil, promos = {promoType=true}, neutralized = 0}
    local ops = {}
    local cities = {}
    for _, c in ipairs(opts.cities or {
        {id = 65536, pop = 10, capital = true, campus = true},
        {id = 131072, pop = 6, holy = true, industry = true},
        {id = 196608, pop = 5, theater = true},
    }) do
        cities[#cities + 1] = makeCity(c)
    end
    local minors = {}
    for _, m in ipairs(opts.minors or {
        {id = 10, met = true, suzerain = -1, cityId = 50001, pop = 4},
        {id = 11, met = true, suzerain = 1, cityId = 50002, pop = 6},
    }) do
        local csCity = makeCity({id = m.cityId, owner = m.id, pop = m.pop})
        minors[#minors + 1] = {
            id = m.id, met = m.met, atWar = m.atWar == true, city = csCity,
            GetID = constant(m.id),
            GetInfluence = constant({GetSuzerain = constant(m.suzerain)}),
            GetCities = constant({Members = function() return ipairs({csCity}) end}),
        }
    end

    local function basePromoOf(govType)
        for row in info.GovernorPromotionSets() do
            if row.GovernorType == govType then
                local p = info.GovernorPromotions[row.GovernorPromotion]
                if p and p.BaseAbility == 1 then return p.GovernorPromotionType end
            end
        end
    end

    local function seedGovernor(govType, state)
        local promos = {}
        local base = basePromoOf(govType)
        if base then promos[base] = true end
        for _, p in ipairs(state.promos or {}) do promos[p] = true end
        appointed[govType] = {
            city = state.city,
            promos = promos,
            neutralized = state.neutralized or 0,
        }
    end
    for govType, state in pairs(opts.appointed or {}) do
        seedGovernor(govType, state)
    end

    local function assertHash(val, what)
        assert(type(val) == "number" and math.abs(val) > 1000, what .. " requires .Hash, got " .. tostring(val))
    end
    local function assertIndex(val, what)
        assert(type(val) == "number" and val >= 0 and val < 100, what .. " requires .Index, got " .. tostring(val))
    end

    local function engineCanEarn(govRow, promoRow)
        if opts.blockPromo and opts.blockPromo[promoRow.GovernorPromotionType] then return false end
        if points - spent <= 0 then return false end
        local st = appointed[govRow.GovernorType]
        if not st or st.promos[promoRow.GovernorPromotionType] then return false end
        local inSet = false
        for row in info.GovernorPromotionSets() do
            if row.GovernorType == govRow.GovernorType and row.GovernorPromotion == promoRow.GovernorPromotionType then
                inSet = true break
            end
        end
        if not inSet then return false end
        local hasPrereqRow, met = false, false
        for row in info.GovernorPromotionPrereqs() do
            if row.GovernorPromotionType == promoRow.GovernorPromotionType then
                hasPrereqRow = true
                if st.promos[row.PrereqGovernorPromotion] then met = true end
            end
        end
        return (not hasPrereqRow) or met
    end

    local govMgr
    if not opts.baseGame and not opts.noGovMgr then
        govMgr = {
            GetGovernorPoints = function() return points end,
            GetGovernorPointsSpent = function() return spent end,
            CanAppoint = function() return (points - spent) > 0 and opts.canAppoint ~= false end,
            CanEverAppointGovernor = function(_, hash)
                assertHash(hash, "CanEverAppointGovernor")
                local row = info.Governors[hash]
                if not row then return false end
                if row.TraitType ~= nil then return false end
                if opts.blockEver and opts.blockEver[row.GovernorType] then return false end
                return true
            end,
            CanAppointGovernor = not opts.noCanAppointGov and function(_, hash)
                assertHash(hash, "CanAppointGovernor")
                local row = info.Governors[hash]
                return row ~= nil and (points - spent) > 0 and not appointed[row.GovernorType] and row.TraitType == nil
            end or nil,
            HasGovernor = function(_, hash)
                assertHash(hash, "HasGovernor")
                local row = info.Governors[hash]
                return row ~= nil and appointed[row.GovernorType] ~= nil
            end,
            GetGovernor = function(_, hash)
                assertHash(hash, "GetGovernor")
                local row = info.Governors[hash]
                local st = row and appointed[row.GovernorType]
                if not st then return nil end
                return {
                    GetType = constant(row.Index),
                    GetAssignedCity = function() return st.city end,
                    GetNeutralizedTurns = function() return st.neutralized end,
                    HasPromotion = function(_, pHash)
                        assertHash(pHash, "HasPromotion")
                        local pRow = info.GovernorPromotions[pHash]
                        return pRow ~= nil and st.promos[pRow.GovernorPromotionType] == true
                    end,
                }
            end,
            CanEarnPromotion = function(_, gHash, pHash)
                assertHash(gHash, "CanEarnPromotion gov")
                assertHash(pHash, "CanEarnPromotion promo")
                local gRow, pRow = info.Governors[gHash], info.GovernorPromotions[pHash]
                if not (gRow and pRow) then return false end
                return engineCanEarn(gRow, pRow)
            end,
            CanAssignGovernor = function(_, gHash, city)
                assertHash(gHash, "CanAssignGovernor")
                local gRow = info.Governors[gHash]
                if not (gRow and city) then return false end
                if opts.forbidAssign and opts.forbidAssign[city:GetID()] then return false end
                if city:GetOwner() ~= 1 and gRow.AssignCityState ~= 1 then return false end
                return true
            end,
            GetAssignedGovernor = function(_, city)
                for govType, st in pairs(appointed) do
                    if st.city == city then return {GetType = constant(info.Governors[govType].Index)} end
                end
                return nil
            end,
        }
    end

    local OP = {
        APPOINT_GOVERNOR = 101,
        PROMOTE_GOVERNOR = 102,
        ASSIGN_GOVERNOR = 103,
        PARAM_GOVERNOR_TYPE = "GOV_TYPE",
        PARAM_GOVERNOR_PROMOTION_TYPE = "PROMO_TYPE",
        PARAM_PLAYER_ONE = "PLAYER_ONE",
        PARAM_CITY_DEST = "CITY_DEST",
    }

    local function findCity(ownerId, cityId)
        if ownerId == 1 then
            for _, c in ipairs(cities) do if c:GetID() == cityId then return c end end
        else
            for _, m in ipairs(minors) do
                if m.id == ownerId and m.city:GetID() == cityId then return m.city end
            end
        end
    end

    local ui = {
        RequestPlayerOperation = function(pid, op, params)
            assert(pid == 1, "operation must target rival seat 1, got " .. tostring(pid))
            local govIdx = params[OP.PARAM_GOVERNOR_TYPE]
            assertIndex(govIdx, "PARAM_GOVERNOR_TYPE")
            local govRow = assert(info.Governors[govIdx], "unknown governor index " .. tostring(govIdx))
            if op == OP.APPOINT_GOVERNOR then
                assert(points - spent > 0, "zero-cheat: cannot appoint with 0 titles")
                assert(not appointed[govRow.GovernorType], "cannot double-appoint " .. govRow.GovernorType)
                spent = spent + 1
                seedGovernor(govRow.GovernorType, {city = nil, promos = {}})
                ops[#ops + 1] = {op = "appoint", gov = govRow.GovernorType, idx = govIdx}
            elseif op == OP.PROMOTE_GOVERNOR then
                local promoIdx = params[OP.PARAM_GOVERNOR_PROMOTION_TYPE]
                assertIndex(promoIdx, "PARAM_GOVERNOR_PROMOTION_TYPE")
                local promoRow = assert(info.GovernorPromotions[promoIdx], "unknown promo index " .. tostring(promoIdx))
                assert(engineCanEarn(govRow, promoRow),
                    "illegal promotion requested: " .. govRow.GovernorType .. " -> " .. promoRow.GovernorPromotionType)
                spent = spent + 1
                appointed[govRow.GovernorType].promos[promoRow.GovernorPromotionType] = true
                ops[#ops + 1] = {op = "promote", gov = govRow.GovernorType, promo = promoRow.GovernorPromotionType}
            elseif op == OP.ASSIGN_GOVERNOR then
                local ownerId = params[OP.PARAM_PLAYER_ONE]
                local cityId = params[OP.PARAM_CITY_DEST]
                assert(type(ownerId) == "number" and type(cityId) == "number", "assign requires PARAM_PLAYER_ONE and PARAM_CITY_DEST")
                local city = assert(findCity(ownerId, cityId), "unknown city " .. tostring(ownerId) .. ":" .. tostring(cityId))
                assert(appointed[govRow.GovernorType] and appointed[govRow.GovernorType].neutralized == 0)
                appointed[govRow.GovernorType].city = city
                ops[#ops + 1] = {op = "assign", gov = govRow.GovernorType, owner = ownerId, city = cityId}
            else
                error("unexpected PlayerOperation " .. tostring(op))
            end
        end,
    }

    local player = {
        GetID = constant(1),
        GetCities = constant({Members = function() return ipairs(cities) end}),
        GetGovernors = not opts.baseGame and function() return govMgr end or nil,
        GetDiplomacy = constant({
            HasMet = function(_, other)
                for _, m in ipairs(minors) do if m.id == other then return m.met end end
                return other == 2
            end,
            IsAtWarWith = function(_, other)
                if opts.atWarWith and opts.atWarWith[other] then return true end
                for _, m in ipairs(minors) do if m.id == other then return m.atWar end end
                return false
            end,
        }),
    }
    local rival2 = {GetID = constant(2)}
    local env = setmetatable({
        Game = {IsAllowStrategicCommands = function(id)
            assert(id == 1)
            return opts.allowed ~= false
        end},
        GameInfo = info,
        Players = {[1] = player, [2] = rival2},
        PlayerManager = {
            GetAliveMajors = constant({player, rival2}),
            GetAliveMinors = constant(minors),
        },
        PlayerOperations = OP,
        UI = not opts.noUI and ui or nil,
        eligible = constant(opts.eligible ~= false),
        civvisGame = true,
        read = function(object, method, fallback, ...)
            if object and object[method] then
                local ok, value = pcall(object[method], object, ...)
                if ok and value ~= nil then return value end
            end
            return fallback
        end,
    }, {__index = _G})

    local choose = assert(loadstring(text .. "return chooseGovernors"))
    setfenv(choose, env)
    local fn = choose()
    return {
        step = function(lane, support) return fn(1, lane, support) end,
        addPoints = function(n) points = points + n end,
        points = function() return points end,
        spent = function() return spent end,
        ops = ops,
        appointed = appointed,
        cities = cities,
    }
end

-- 1. All 6 lanes (+ friendly aliases): appoint, assign, and legally climb prereq chains!
local expectedChains = {
    moonshot = {
        {op = "appoint", gov = "GOVERNOR_THE_EDUCATOR"},
        {op = "assign",  gov = "GOVERNOR_THE_EDUCATOR", city = 65536}, -- Pop 10 + Campus capital
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER"},
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR"},
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_GRANTS"},
        {op = "appoint", gov = "GOVERNOR_THE_RESOURCE_MANAGER"},
        {op = "assign",  gov = "GOVERNOR_THE_RESOURCE_MANAGER", city = 131072}, -- Unoccupied Pop 6 + IZ
        {op = "promote", gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_EXPEDITION"},
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_SPACE_INITIATIVE"},
    },
    tourist = {
        {op = "appoint", gov = "GOVERNOR_THE_EDUCATOR"},
        {op = "assign",  gov = "GOVERNOR_THE_EDUCATOR", city = 65536},
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR"},
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_GRANTS"},
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_MERCHANT_CURATOR"},
        {op = "appoint", gov = "GOVERNOR_THE_BUILDER"},
        {op = "assign",  gov = "GOVERNOR_THE_BUILDER", city = 131072},
    },
    siege = {
        {op = "appoint", gov = "GOVERNOR_THE_DEFENDER"},
        {op = "assign",  gov = "GOVERNOR_THE_DEFENDER", city = 131072}, -- Border non-capital city (pop 6)
        {op = "promote", gov = "GOVERNOR_THE_DEFENDER", promo = "GOVERNOR_PROMOTION_GARRISON_COMMANDER"},
        {op = "promote", gov = "GOVERNOR_THE_DEFENDER", promo = "GOVERNOR_PROMOTION_EMBRASURE"},
        {op = "appoint", gov = "GOVERNOR_THE_RESOURCE_MANAGER"},
        {op = "assign",  gov = "GOVERNOR_THE_RESOURCE_MANAGER", city = 65536},
        {op = "promote", gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_EXPEDITION"},
        {op = "promote", gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_BLACK_MARKETEER"},
    },
    holy = {
        {op = "appoint", gov = "GOVERNOR_THE_CARDINAL"},
        {op = "assign",  gov = "GOVERNOR_THE_CARDINAL", city = 131072}, -- Holy Site city!
        {op = "promote", gov = "GOVERNOR_THE_CARDINAL", promo = "GOVERNOR_PROMOTION_CARDINAL_LAYING_ON_OF_HANDS"},
        {op = "promote", gov = "GOVERNOR_THE_CARDINAL", promo = "GOVERNOR_PROMOTION_CARDINAL_CITADEL_OF_GOD"},
        {op = "promote", gov = "GOVERNOR_THE_CARDINAL", promo = "GOVERNOR_PROMOTION_CARDINAL_PATRON_SAINT"},
        {op = "appoint", gov = "GOVERNOR_THE_EDUCATOR"},
        {op = "assign",  gov = "GOVERNOR_THE_EDUCATOR", city = 65536},
    },
    swing = {
        {op = "appoint", gov = "GOVERNOR_THE_AMBASSADOR"},
        {op = "assign",  gov = "GOVERNOR_THE_AMBASSADOR", owner = 10, city = 50001}, -- Unsuzerained met City-State!
        {op = "appoint", gov = "GOVERNOR_THE_EDUCATOR"},
        {op = "assign",  gov = "GOVERNOR_THE_EDUCATOR", city = 65536},
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR"},
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER"},
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_GRANTS"},
        {op = "promote", gov = "GOVERNOR_THE_AMBASSADOR", promo = "GOVERNOR_PROMOTION_AMBASSADOR_EMISSARY"},
    },
    score = {
        {op = "appoint", gov = "GOVERNOR_THE_EDUCATOR"},
        {op = "assign",  gov = "GOVERNOR_THE_EDUCATOR", city = 65536},
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER"},
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR"},
        {op = "promote", gov = "GOVERNOR_THE_EDUCATOR", promo = "GOVERNOR_PROMOTION_EDUCATOR_GRANTS"},
        {op = "appoint", gov = "GOVERNOR_THE_RESOURCE_MANAGER"},
        {op = "assign",  gov = "GOVERNOR_THE_RESOURCE_MANAGER", city = 131072},
        {op = "promote", gov = "GOVERNOR_THE_RESOURCE_MANAGER", promo = "GOVERNOR_PROMOTION_RESOURCE_MANAGER_EXPEDITION"},
    },
}

for lane, want in pairs(expectedChains) do
    local h = harness({points = 10})
    for i, expected in ipairs(want) do
        local res = h.step(lane)
        assert(res ~= nil, lane .. " step " .. i .. " returned nil")
        local got = h.ops[i]
        assert(got.op == expected.op and got.gov == expected.gov,
            string.format("lane=%s step=%d: got %s:%s want %s:%s", lane, i, tostring(got.op), tostring(got.gov), expected.op, expected.gov))
        if expected.promo then
            assert(got.promo == expected.promo, string.format("lane=%s step=%d: got promo %s want %s", lane, i, tostring(got.promo), expected.promo))
        end
        if expected.city then
            assert(got.city == expected.city, string.format("lane=%s step=%d: got city %s want %s", lane, i, tostring(got.city), tostring(expected.city)))
        end
        if expected.owner then
            assert(got.owner == expected.owner, string.format("lane=%s step=%d: got owner %s want %s", lane, i, tostring(got.owner), tostring(expected.owner)))
        end
    end
end

-- Friendly lane aliases map cleanly to their specialty plans.
for alias, expectedGov in pairs({
    science = "GOVERNOR_THE_EDUCATOR",
    culture = "GOVERNOR_THE_EDUCATOR",
    domination = "GOVERNOR_THE_DEFENDER",
    religion = "GOVERNOR_THE_CARDINAL",
    diplo = "GOVERNOR_THE_AMBASSADOR",
}) do
    local h = harness({points = 1})
    assert(h.step(alias) == "appoint:" .. expectedGov, "alias " .. alias)
end

-- 2. Safety / Defense override: under active GUARD / siege threat, prioritize Victor
--    on the threatened border city even in a peaceful Science lane!
do
    local h = harness({
        points = 2,
        cities = {
            {id = 65536, pop = 10, capital = true, campus = true},
            {id = 131072, pop = 5, siege = true},
        },
        atWarWith = {[2] = true},
    })
    assert(h.step("moonshot", "GUARD") == "appoint:GOVERNOR_THE_DEFENDER", "defense override appoints Victor first")
    assert(h.step("moonshot", "GUARD") == "assign:GOVERNOR_THE_DEFENDER:1:131072", "assigns Victor to besieged city")
    assert(h.step("moonshot", "GUARD") == "promote:GOVERNOR_THE_DEFENDER:GOVERNOR_PROMOTION_GARRISON_COMMANDER",
        "promotes Victor under siege")
    assert(h.spent() == 2)
    -- No more titles left -> no further spending!
    assert(h.step("moonshot", "GUARD") == nil)
    assert(h.spent() == 2)
end

-- Reassign already-appointed Victor to a newly besieged city (costs 0 titles!).
do
    local cities = {
        {id = 65536, pop = 10, capital = true},
        {id = 131072, pop = 4, siege = true},
    }
    local h = harness({points = 1, spent = 1, cities = cities})
    h.appointed["GOVERNOR_THE_DEFENDER"] = {
        city = h.cities[1],
        promos = {GOVERNOR_PROMOTION_REDOUBT = true},
        neutralized = 0,
    }
    assert(h.step("moonshot", "GUARD") == "assign:GOVERNOR_THE_DEFENDER:1:131072")
    assert(h.spent() == 1, "reassignment must cost 0 titles")
end

-- He goes to the besieged city although its walls hold and a larger one lies elsewhere. There he stays while its garrison
-- recovers between two attacks, and goes on only when the fighting has moved. He used to leave and come back every other turn.
do
    local front, rear = {id = 131072, pop = 4, siege = true, centerDamage = 0}, {id = 196608, pop = 7, siege = false, centerDamage = 0}
    local h = harness({points = 1, cities = {{id = 65536, pop = 10, capital = true, campus = true}, front, rear}, atWarWith = {[2] = true}})
    assert(h.step("moonshot", "GUARD") == "appoint:GOVERNOR_THE_DEFENDER")
    assert(h.step("moonshot", "GUARD") == "assign:GOVERNOR_THE_DEFENDER:1:131072", "the besieged one")
    for _, damage in ipairs({25, 5, 0, 30, 0}) do
        front.centerDamage, front.siege = damage, damage > 0
        assert(h.step("moonshot", "GUARD") == nil, "he stays")
    end
    front.centerDamage, rear.centerDamage = 10, 90
    assert(h.step("moonshot", "GUARD") == nil, "also while both are attacked")
    front.centerDamage = 0
    assert(h.step("moonshot", "GUARD") == "assign:GOVERNOR_THE_DEFENDER:1:196608", "the fighting has moved")
end

-- 3. Strict 0-cheat & legal guards:
--    a) available == 0 -> 0 titles spent, 0 appoint/promote ops.
do
    local h = harness({points = 2, spent = 2})
    assert(h.step("moonshot") == nil)
    assert(#h.ops == 0 and h.spent() == 2)
end

--    b) Prereq violation blocked: if Researcher & Connoisseur are both blocked by engine,
--       Grants MUST NOT be requested because neither prereq is owned!
do
    local h = harness({
        points = 5,
        spent = 1,
        blockPromo = {
            GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER = true,
            GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR = true,
        },
    })
    h.appointed["GOVERNOR_THE_EDUCATOR"] = {
        city = h.cities[1],
        promos = {GOVERNOR_PROMOTION_EDUCATOR_LIBRARIAN = true},
        neutralized = 0,
    }
    -- Next legal step skips Grants (prereq unmet!) and appoints Magnus instead.
    assert(h.step("moonshot") == "appoint:GOVERNOR_THE_RESOURCE_MANAGER")
    assert(h.ops[1].op == "appoint" and h.ops[1].gov == "GOVERNOR_THE_RESOURCE_MANAGER")
end

--    c) Neutralized governor is never reassigned.
do
    local h = harness({points = 1, spent = 1})
    h.appointed["GOVERNOR_THE_EDUCATOR"] = {
        city = nil,
        promos = {GOVERNOR_PROMOTION_EDUCATOR_LIBRARIAN = true},
        neutralized = 4,
    }
    assert(h.step("moonshot") == nil)
    assert(#h.ops == 0)
end

--    d) Permission / eligibility guards block all operations.
assert(harness({points = 3, allowed = false}).step("moonshot") == nil)
assert(harness({points = 3, eligible = false}).step("moonshot") == nil)
assert(harness({points = 3, noUI = true}).step("moonshot") == nil)
assert(harness({points = 3, canAppoint = false}).step("moonshot") == nil)

-- 4. Rise & Fall (XP1) compatibility: Curator belongs to Reyna, NOT Pingala,
--    so Culture lane legally skips Curator on Pingala and moves on to Liang!
do
    local h = harness({points = 6, xp1 = true, noCanAppointGov = true})
    assert(h.step("tourist") == "appoint:GOVERNOR_THE_EDUCATOR")
    assert(h.step("tourist") == "assign:GOVERNOR_THE_EDUCATOR:1:65536")
    assert(h.step("tourist") == "promote:GOVERNOR_THE_EDUCATOR:GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR")
    assert(h.step("tourist") == "promote:GOVERNOR_THE_EDUCATOR:GOVERNOR_PROMOTION_EDUCATOR_GRANTS")
    assert(h.step("tourist") == "appoint:GOVERNOR_THE_BUILDER",
        "XP1 ruleset must skip GS-only Pingala Curator via GovernorPromotionSets and appoint Liang")
end

-- 5. Base Game (RULESET_STANDARD): GameInfo.Governors == nil & player.GetGovernors == nil -> 0-error no-op!
do
    local h = harness({points = 5, baseGame = true})
    assert(h.step("moonshot") == nil)
    assert(h.step("siege", "GUARD") == nil)
    assert(#h.ops == 0)
end
do
    local h = harness({points = 5, noGovMgr = true})
    assert(h.step("moonshot") == nil)
    assert(#h.ops == 0)
end

-- 6. Full CivvisRivals.lua integration: runs on rival turn, records CivvisRivalsGovernor1,
--    isolates faults, never touches human seat, and clears ExposedMembers in Firaxis mode.
do
    local row = world("moonshot")
    local called = {}
    row.env.ExposedMembers.CivvisRivalsGovernors = function(id, lane, support)
        called[#called + 1] = {id = id, lane = lane, support = support}
        return "appoint:GOVERNOR_THE_EDUCATOR"
    end
    row:start(0)
    assert(#called == 0, "never touches human seat 0")
    row:start(1)
    assert(#called == 1 and called[1].id == 1 and called[1].lane == "moonshot")
    assert(row.players[1].properties.CivvisRivalsGovernor1 == "1:appoint:GOVERNOR_THE_EDUCATOR")

    -- Fault isolation: Governor error records fault and never blocks cards or cities.
    local after = {}
    local said = {}
    row.env.print = function(...) said[#said + 1] = table.concat({...}, " ") end
    row.env.ExposedMembers.CivvisRivalsGovernors = function() error("governor api unavailable") end
    row.env.ExposedMembers.CivvisRivalsCards = function() after[#after + 1] = "cards" end
    row.env.ExposedMembers.CivvisRivalsCities = function() after[#after + 1] = "cities" end
    row:next()
    assert(#said == 1 and said[1]:find("could not manage governors 1", 1, true))
    assert(row.players[1].properties.CivvisRivalsFault1:find("could not manage governors", 1, true))
    assert(#after == 2 and after[1] == "cards" and after[2] == "cities")
end

do
    local row = world("firaxis")
    row.env.ExposedMembers.CivvisRivalsGovernors = function() end
    setfenv(assert(loadstring(report, "CivvisReport.lua")), row.env)()
    assert(row.env.ExposedMembers.CivvisRivalsGovernors == nil, "firaxis mode must clear CivvisRivalsGovernors")
    assert(next(row.env.ExposedMembers) == nil)
end

-- The Python test also calls this with the last game's promotion tree.
-- The same simulated host checks each requested operation against that tree.
local function checkGovernorTree(rules)
    local lanes = 0
    for lane in pairs(expectedChains) do
        local h = harness({points = 10, rules = rules})
        local promoted = false
        for _ = 1, 20 do
            local before = #h.ops
            if not h.step(lane) then break end
            assert(#h.ops == before + 1, lane .. " must send one operation at a time")
            if h.ops[#h.ops].op == "promote" then promoted = true end
        end
        assert(promoted, lane .. " never promoted a governor")
        lanes = lanes + 1
    end
    return lanes
end

assert(checkGovernorTree(nil) == 6)

-- 7. Zero-City-State boards skip Amani via GetAliveMinors, and zero-title turns
--    relocate stranded domestic Amani and Space-Initiative Pingala to active payoffs.
do
    local h0 = harness({points = 1, minors = {}})
    assert(h0.step("swing") == "appoint:GOVERNOR_THE_EDUCATOR",
        "zero-city-state swing board must skip Amani and appoint Pingala")

    -- Stranded domestic Amani moves to a newly met peaceful City-State when titles == 0.
    local ha = harness({points = 1, spent = 1})
    ha.appointed["GOVERNOR_THE_AMBASSADOR"] = {
        city = ha.cities[1],
        promos = {GOVERNOR_PROMOTION_AMBASSADOR_MESSENGER = true},
        neutralized = 0,
    }
    assert(ha.step("swing") == "assign:GOVERNOR_THE_AMBASSADOR:10:50001")

    -- Space-Initiative Pingala moves to an unoccupied city with an active Spaceport when titles == 0.
    local hs = harness({
        points = 5,
        spent = 5,
        cities = {
            {id = 65536, pop = 10, capital = true, campus = true},
            {id = 131072, pop = 8, industry = true, spaceport = true},
        },
    })
    hs.appointed["GOVERNOR_THE_EDUCATOR"] = {
        city = hs.cities[1],
        promos = {
            GOVERNOR_PROMOTION_EDUCATOR_LIBRARIAN = true,
            GOVERNOR_PROMOTION_EDUCATOR_SPACE_INITIATIVE = true,
        },
        neutralized = 0,
    }
    assert(hs.step("moonshot") == "assign:GOVERNOR_THE_EDUCATOR:1:131072",
        "Space-Initiative Pingala relocates to active Spaceport city when titles == 0")
    assert(hs.step("moonshot") == nil, "stays once assigned to Spaceport city")
end

print("ok: legal zero-cheat Governor steering (all 6 lanes, defense override, prereq & title guards, XP1/XP2/Base Game)")
return checkGovernorTree
