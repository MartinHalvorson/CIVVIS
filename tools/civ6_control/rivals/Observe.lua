-- Used in both contexts. Some World Rankings methods (notably projects,
-- tourism and military strength) are available only in the UI on some builds.
-- Return plain values. Never share a player, city or map object across contexts.
local function read(object, method, fallback, ...)
    if object and object[method] then
        local ok, value = pcall(object[method], object, ...)
        if ok and value ~= nil then return value end
    end
    return fallback
end

local function localGame()
    return not GameConfiguration.IsAnyMultiplayer() or GameConfiguration.IsHotseat()
end

local function eligible(player)
    return player and player:IsAlive() and player:IsMajor() and not player:IsHuman()
end

local districtFields = {
    DISTRICT_HOLY_SITE = "sites", DISTRICT_CAMPUS = "campuses",
    DISTRICT_THEATER = "theaters", DISTRICT_SPACEPORT = "spaceports",
}
local templeTypes, prepared = {}, false
local function replacements()
    if prepared then return end
    for row in GameInfo.DistrictReplaces() do
        districtFields[row.CivUniqueDistrictType] = districtFields[row.ReplacesDistrictType]
    end
    templeTypes[1] = GameInfo.Buildings.BUILDING_TEMPLE.Index
    for row in GameInfo.BuildingReplaces() do
        if row.ReplacesBuildingType == "BUILDING_TEMPLE" then
            table.insert(templeTypes, GameInfo.Buildings[row.CivUniqueBuildingType].Index)
        end
    end
    prepared = true
end

local function trained(player, key)
    local info = GameInfo.Technologies[key]
    return info and read(player:GetTechs(), "HasTech", false, info.Index)
end

local function enacted(player, key)
    local info = GameInfo.Civics[key]
    return info and read(player:GetCulture(), "HasCivic", false, info.Index)
end

local function forces(s, player)
    local traders = 0
    for _, unit in player:GetUnits():Members() do
        local info = GameInfo.Units[unit:GetType()]
        if info then
            local kind = info.UnitType
            if kind == "UNIT_SETTLER" then s.walkers = s.walkers + 1
            elseif kind == "UNIT_TRADER" then traders = traders + 1
            elseif kind == "UNIT_SPY" then s.spies = s.spies + 1
            elseif kind == "UNIT_GREAT_PROPHET" then s.prophet = true
            elseif (info.Combat or 0) > 0 or (info.RangedCombat or 0) > 0 then
                if info.Domain == "DOMAIN_SEA" then
                    s.navy = s.navy + 1
                elseif info.Domain == "DOMAIN_LAND" and info.PromotionClass ~= "PROMOTION_CLASS_RECON" then
                    s.troops = s.troops + 1
                    if (info.Combat or 0) > 0 and (info.RangedCombat or 0) == 0 then s.melee = true end
                end
            end
        end
    end
    local trade = read(player, "GetTrade")
    s.tradeGap = read(trade, "GetOutgoingRouteCapacity", 0)
        - math.max(traders, read(trade, "CountOutgoingRoutes", 0))
end

local function cities(s, player, religion)
    local converted = 0
    for _, city in player:GetCities():Members() do
        s.cities = s.cities + 1
        if city:GetPopulation() >= 2 then s.canSettle = true end
        local plot = Map.GetPlot(city:GetX(), city:GetY())
        if read(plot, "IsCoastalLand", false) then s.coast = s.coast + 1 end
        local queue = read(city, "GetBuildQueue")
        if city:GetPopulation() >= 2 then
            local cost = read(queue, "GetUnitCost", 0, GameInfo.Units.UNIT_SETTLER.Index)
            if cost > 0 then s.settlerCost = math.min(s.settlerCost or cost, cost) end
        end
        if read(queue, "GetCurrentProductionTypeHash") == GameInfo.Units.UNIT_SETTLER.Hash then
            s.queuedSettler = true
        end
        local buildings = read(city, "GetBuildings")
        for _, index in ipairs(templeTypes) do
            if read(buildings, "HasBuilding", false, index) then
                s.temples = s.temples + 1
                break
            end
        end
        if religion then
            local majority = read(read(city, "GetReligion"), "GetMajorityReligion", -1)
            if majority >= 0 and majority ~= religion then converted = converted + 1 end
        end
    end
    s.conversionRisk = converted > 0 and 3 * converted >= s.cities
    local districts = read(player, "GetDistricts")
    if districts and districts.Members then
        for _, district in districts:Members() do
            local info = GameInfo.Districts[district:GetType()]
            if info and read(district, "IsComplete", true) then
                local field = districtFields[info.DistrictType]
                if field then s[field] = s[field] + 1 end
                if info.CityCenter and DefenseTypes and
                    read(district, "GetDamage", 0, DefenseTypes.DISTRICT_GARRISON) > 0 then
                    s.attacked = true
                end
            end
        end
    end
end

-- Beyond the opening, use only ground an actual land unit is standing on
-- and can see. A watered, unclaimed tile 4-6 hexes from the nearest city
-- is a reason to value expansion. The engine still checks legality, loyalty
-- and routes. Never scan unseen plots or the holdings of other players.
local function scoutReport(s, player)
    if not s.settlerCost or s.atWar or s.bankrupt or s.attacked or s.queuedSettler
        or s.walkers > 0 or not PlayersVisibility or not Map.GetPlotDistance then return end
    local sight = PlayersVisibility[player:GetID()]
    if not sight then return end
    for _, unit in player:GetUnits():Members() do
        local info = GameInfo.Units[unit:GetType()]
        if info and info.Domain == "DOMAIN_LAND" and (info.Combat or 0) > 0 then
            local x, y = unit:GetX(), unit:GetY()
            if read(sight, "IsVisible", false, x, y) then
                local plot = Map.GetPlot(x, y)
                if read(plot, "GetOwner") == -1 and not read(plot, "IsWater", true)
                    and not read(plot, "IsImpassable", true) and read(plot, "IsFreshWater", false) then
                    local nearest = math.huge
                    for _, city in player:GetCities():Members() do
                        nearest = math.min(nearest, Map.GetPlotDistance(x, y, city:GetX(), city:GetY()))
                        if nearest < 4 then break end
                    end
                    if nearest >= 4 and nearest <= 6 then
                        s.frontier = true
                        return
                    end
                end
            end
        end
    end
end

-- Like the diplomacy ribbon and World Rankings, only publicly comparable
-- statistics of civilizations this seat has met. No rival assets or tiles.
local function standings(s, player)
    local diplo = player:GetDiplomacy()
    local military = read(read(player, "GetStats"), "GetMilitaryStrength", 0)
    local domestic = read(player:GetCulture(), "GetStaycationers", 0)
    local moon = GameInfo.Projects.PROJECT_LAUNCH_MOON_LANDING
    local expedition = GameInfo.Projects.PROJECT_LAUNCH_EXOPLANET_EXPEDITION
    local tourists, leader, second = 0, domestic, 0
    local leadingDefense = 0
    for _, other in ipairs(PlayerManager.GetAliveMajors()) do
        local id = other:GetID()
        if id ~= player:GetID() and diplo:HasMet(id) then
            local stats = read(other, "GetStats")
            local strength = read(stats, "GetMilitaryStrength", 0)
            if diplo:IsAtWarWith(id) then
                s.atWar = true
                if strength > military * 1.2 then s.outmatched = true end
            end
            if military > strength * 1.25 and strength > 0 then s.advantage = true end
            if moon and read(stats, "GetNumProjectsAdvanced", 0, moon.Index) > 0 then
                s.rivalSpace = true
            end
            if expedition and read(stats, "GetNumProjectsAdvanced", 0, expedition.Index) > 0 then
                s.rivalLaunched, s.rivalSpace = true, true
            end
            s.rivalDvp = math.max(s.rivalDvp or 0, read(stats, "GetDiplomaticVictoryPoints", 0))
            local defense = read(other:GetCulture(), "GetStaycationers", 0)
            if defense >= leader then second, leader = leader, defense
            elseif defense > second then second = defense end
            local visiting = read(other:GetCulture(), "GetTouristsTo", 0)
            if visiting > tourists then tourists, leadingDefense = visiting, defense end
        end
    end
    -- Winning needs more visitors than the strongest *other* domestic
    -- audience. A small home audience alone does not mean the world is lost.
    local target = (leadingDefense == leader and second or leader) + 1
    if target >= 10 and tourists >= 0.70 * target then s.rivalTour = tourists / target end
end

local function observe(id, religion)
    local player = Players[id]
    if not eligible(player) then return nil end
    replacements()
    local stats = read(player, "GetStats")
    local treasury = read(player, "GetTreasury")
    local net = read(treasury, "GetGoldYield", 0) - read(treasury, "GetTotalMaintenance", 0)
    local s = {
        troops = 0, spies = 0, walkers = 0, navy = 0, coast = 0, cities = 0, temples = 0,
        sites = 0, theaters = 0, campuses = 0, spaceports = 0,
        science = read(player:GetTechs(), "GetScienceYield", 0),
        culture = read(player:GetCulture(), "GetCultureYield", 0),
        tourism = read(stats, "GetTourism", 0), dvp = read(stats, "GetDiplomaticVictoryPoints", 0),
        favor = read(player, "GetFavor", 0), era = read(player, "GetEra", 0),
        bankrupt = net < 0 and read(treasury, "GetGoldBalance", 0) + net * 5 < 0,
        rocketry = trained(player, "TECH_ROCKETRY"), flight = trained(player, "TECH_ADVANCED_FLIGHT"),
        civilEngineering = enacted(player, "CIVIC_CIVIL_ENGINEERING"), humanism = enacted(player, "CIVIC_HUMANISM"),
    }
    forces(s, player)
    cities(s, player, religion)
    standings(s, player)
    scoutReport(s, player)
    return s
end
