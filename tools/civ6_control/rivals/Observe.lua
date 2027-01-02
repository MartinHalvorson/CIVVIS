-- Used in both contexts. Some World Rankings methods (notably projects,
-- tourism and military strength) are available only in the UI on some builds.
-- Return plain values. Never share a player, city or map object across contexts.
local function read(object, method, fallback, ...)
    local fn = object and object[method]
    if fn then
        local ok, value = pcall(fn, object, ...)
        if ok and value ~= nil then return value end
    end
    return fallback
end

-- Some early orders help a rival that is behind and cost one that is not. Behind is a rival whose Science lies below this
-- border: in our 192 test games that was 89 to 98% of them on Prince from turn 14 on and 1 to 7% on Deity. The turns are
-- those of Online speed.
local function behind(player)
    local speed = GameInfo.GameSpeeds and GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()]
    local cost = speed and tonumber(speed.CostMultiplier)
    local turn = (Game.GetCurrentGameTurn() - GameConfiguration.GetStartTurn() + 1) * 50 / (cost and cost > 0 and cost or 100)
    return read(player:GetTechs(), "GetScienceYield", 0) < math.max(2.4 + turn / 7, turn * turn / 65)
end

local function isLocalGame()
    if not GameConfiguration.IsAnyMultiplayer() then return true end
    if GameConfiguration.IsHotseat then return GameConfiguration.IsHotseat() end
    -- Gameplay lacks the UI helper. GAME_MODE records the HOTSEAT hash in GameCoreAppConfig.log.
    return GameConfiguration.GetValue("GAME_MODE") == 208129763
end

local localGame = isLocalGame()
local lineup = GameConfiguration.GetValue("CIVVIS_LINEUP")
-- SetupParameters.xml, QueryId="Rulesets": Internet, LAN, cross-play
-- (also returned unsigned) and Play by Cloud. A pre-picker network save
-- has no lineup and keeps the game's own AI.
local function networkLineup()
    local mode = GameConfiguration.GetValue("GAME_MODE")
    return (mode == 1161765858 or mode == 20463770 or mode == -413661464
        or mode == 3881305832 or mode == 285185446)
        and (lineup == "mixed" or lineup == "split" or lineup == "strong" or lineup == "jack"
            or lineup == "forward" or lineup == "foundry" or lineup == "tally" or lineup == "site"
            or lineup == "holy" or lineup == "tourist" or lineup == "moonshot" or lineup == "siege" or lineup == "swing")
end
-- The tutorial, the scenarios and the rulesets of other mods have rules of their own and opponents made for them.
-- The setup screen offers nothing there (CivvisSetup.sql), but a save can still name a lineup.
local civvisGame = lineup ~= "firaxis" and (localGame or networkLineup())
    and string.find(" RULESET_STANDARD RULESET_EXPANSION_1 RULESET_EXPANSION_2 nil ",
        " " .. tostring((GameConfiguration.GetValue("RULESET"))) .. " ", 1, true) ~= nil

-- Assign the two AIs by original computer order. Never alternate by turn,
-- current rank or surviving opponents. The report uses the same assignment.
local function originalMajors()
    if PlayerManager.GetWasEverAliveMajors then return PlayerManager.GetWasEverAliveMajors() end
    local result = {}
    for id = 0, 62 do
        local player = Players and Players[id]
        if player and player:IsMajor() and (player:IsAlive() or read(player, "WasEverAlive", false)) then
            result[#result+1] = player
        end
    end
    return result
end

-- Autoplay and a disconnect can both turn a person into a computer.
-- Keep the original computer order in the save for all three contexts.
local rosterKey = "CivvisRivalsComputers1"
local assigned, computers
local function assignSeats()
    if not assigned then
        -- The Single Player app temporarily marks its computers as human.
        -- Count them in the original order. The eligibility check below
        -- still leaves their turns to the app.
        local single = not GameConfiguration.IsAnyMultiplayer()
        local solo = single and ExposedMembers and ExposedMembers.CivvisSoloSeats
        local order, people = {}, 0
        local saved = read(Game, "GetProperty", nil, rosterKey)
        if type(saved) == "string" then
            for seat in saved:gmatch("%d+") do order[#order+1] = tonumber(seat) end
        else
            for _, player in ipairs(originalMajors()) do
                local seat = player:GetID()
                if not player:IsHuman() or (type(solo) == "table" and solo[seat] == true) then
                    order[#order+1] = seat
                else
                    people = people + 1
                end
            end
        end
        -- A save can load with a mark still on. Wait for the interface
        -- to clear it before caching the split or dealing the openings.
        if (localGame and #order == 0) or (single and people > 1) then return end
        table.sort(order)
        computers = order
        assigned = {}
        -- False is an original Firaxis computer. Nil is a person.
        for i, seat in ipairs(order) do assigned[seat] = lineup ~= "split" or i%2 == 1 end
    end
end

-- Take the same roster as the opening grants. Autoplay can take the
-- human seat before the first strategy query and reverse a split.
-- Loaded saves and contexts without the new-game hook still assign
-- on demand, once any temporary human marks have cleared.
if civvisGame and not GameConfiguration.IsAnyMultiplayer() and LuaEvents and LuaEvents.NewGameInitialized then
    LuaEvents.NewGameInitialized.Add(assignSeats)
end

local function civvisSeat(id)
    if not assigned then assignSeats() end
    return assigned ~= nil and assigned[id] == true
end

-- Gameplay events only. A strategy poll or a report must never write.
local function saveComputers()
    assignSeats()
    if computers and Game.SetProperty and not Game:GetProperty(rosterKey) then
        Game:SetProperty(rosterKey, table.concat(computers, ","))
    end
end

-- Only the strength test (tools/civ6_ai_fix_bench.py) assigns a subset of
-- the seats to each build. It can arrive after the scripts have loaded.
local function inTest(id)
    if not localGame then return true end
    local only = ExposedMembers and ExposedMembers.CivvisAiFixOnly
    return type(only) ~= "string" or string.find(only, "," .. id .. ",", 1, true) ~= nil
end

-- Give each CIVVIS rival its place in the opening rotation, including
-- those the app plays. The mod may have to take over later.
local function inLineup(player, id)
    if not player or not player:IsAlive() or not player:IsMajor() then return false end
    id = id or player:GetID()
    return civvisSeat(id) and inTest(id)
end

-- CivvisAiFixRest lists the seats left to the mod this turn. It goes
-- away when the app stops. Never play a turn that is still marked.
local function eligible(player, id)
    if not inLineup(player, id) or player:IsHuman() then return false end
    if not localGame then return true end
    local rest = ExposedMembers and ExposedMembers.CivvisAiFixRest
    return type(rest) ~= "string" or string.find(rest, "," .. (id or player:GetID()) .. ",", 1, true) ~= nil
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
    local temple = GameInfo.Buildings.BUILDING_TEMPLE
    if temple then templeTypes[1] = temple.Index end
    for row in GameInfo.BuildingReplaces() do
        if row.ReplacesBuildingType == "BUILDING_TEMPLE" then
            local own = GameInfo.Buildings[row.CivUniqueBuildingType]
            if own then table.insert(templeTypes, own.Index) end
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

local function unitInfo(unit)
    local index = read(unit, "GetUnitType") or read(unit, "GetType")
    return index and GameInfo.Units[index]
end

local function forces(s, player)
    local traders = 0
    for _, unit in player:GetUnits():Members() do
        local info = unitInfo(unit)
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
                    -- A Catapult fights from afar too, by a number of its own.
                    if (info.Combat or 0) > 0 and (info.RangedCombat or 0) == 0 and (info.Bombard or 0) == 0 then s.melee = true end
                end
            end
        end
    end
    local trade = read(player, "GetTrade")
    s.tradeGap = read(trade, "GetOutgoingRouteCapacity", 0)
        - math.max(traders, read(trade, "GetNumOutgoingRoutes", 0))
    local diplo = player:GetDiplomacy()
    s.spyCapacity = read(diplo, "GetSpyCapacity")
    s.spies = s.spies + read(diplo, "GetNumSpiesOffMap", 0)
end

local function cities(s, player, teamFaiths)
    local converted = 0
    -- Isolationism bars Settlers. A missing policy or query leaves the
    -- population check in force (BlackDeathScenario.lua:320).
    local policy = GameInfo.Policies and GameInfo.Policies.POLICY_ISOLATIONISM
    local blocked = policy and policy.Index
        and read(player:GetCulture(), "IsPolicyActive", false, policy.Index) == true
    local settler, trader, spy = GameInfo.Units.UNIT_SETTLER, GameInfo.Units.UNIT_TRADER, GameInfo.Units.UNIT_SPY
    -- ProductionPanel.lua:2119-2125 checks listing and availability for
    -- the standard formation. Only inspect our own queues in a space race.
    local spyOrder
    if s.rivalSpace and spy and spy.Hash and s.spies < math.min(2, s.spyCapacity or 2)
        and Game.IsVictoryEnabled(victories.moonshot) and MilitaryFormationTypes then
        local formation = MilitaryFormationTypes.STANDARD_MILITARY_FORMATION or MilitaryFormationTypes.STANDARD_FORMATION
        if formation then spyOrder = {UnitType = spy.Hash, MilitaryFormationType = formation} end
    end
    local statue = GameInfo.Buildings.BUILDING_STATUE_LIBERTY
    local statueUnlocked = statue ~= nil and (
        (statue.PrereqCivic or statue.PrereqTech)
            and (not statue.PrereqCivic or enacted(player, statue.PrereqCivic))
            and (not statue.PrereqTech or trained(player, statue.PrereqTech))
        or not (statue.PrereqCivic or statue.PrereqTech) and s.civilEngineering)
    for _, city in player:GetCities():Members() do
        s.cities = s.cities + 1
        local plot = Map.GetPlot(city:GetX(), city:GetY())
        if read(plot, "IsCoastalLand", false) then s.coast = s.coast + 1 end
        local queue = read(city, "GetBuildQueue")
        if settler and not blocked and city:GetPopulation() >= 2 then
            s.canSettle = true
            local cost = read(queue, "GetUnitCost", 0, settler.Index)
            if cost > 0 then s.settlerCost = math.min(s.settlerCost or cost, cost) end
        end
        local current = read(queue, "GetCurrentProductionTypeHash")
        if current then
            if settler and current == settler.Hash then s.queuedSettlers = (s.queuedSettlers or 0) + 1
            elseif trader and current == trader.Hash then s.tradeGap = s.tradeGap - 1
            elseif spy and current == spy.Hash then s.queuedSpy = true end
        end
        if spyOrder and not s.queuedSpy then
            local can = read(queue, "CanProduce", nil, spyOrder, true)
            if can == true then can = read(queue, "CanProduce", nil, spyOrder, false, true) end
            -- Drop the priority only if every city explicitly rules it out.
            -- One willing city or an unavailable API keeps the usual fallback.
            s.spyBlocked = can == false
            if not s.spyBlocked then spyOrder = nil end
        end
        if statue and statue.Hash and not s.statueReady and (statueUnlocked or current == statue.Hash) then
            -- The actual city queue checks wonder placement and prerequisites.
            s.statueReady = current == statue.Hash or read(queue, "CanProduce", false, statue.Hash, false, true)
        end
        local buildings = read(city, "GetBuildings")
        for _, index in ipairs(templeTypes) do
            if read(buildings, "HasBuilding", false, index) and not read(buildings, "IsPillaged", false, index) then
                s.temples = s.temples + 1
                break
            end
        end
        if teamFaiths then
            local majority = read(read(city, "GetReligion"), "GetMajorityReligion", -1)
            if majority >= 0 and not teamFaiths[majority] then
                local info = GameInfo.Religions[majority]
                if not (info and info.Pantheon) then converted = converted + 1 end
            end
        end
    end
    -- One city in six. A third came too late: in a trial game a founder of six
    -- cities reached it 15 turns before the other religion won the game, and had
    -- lost its first city 34 turns before that.
    s.conversionRisk = converted > 0 and 6 * converted >= s.cities
    local districts = read(player, "GetDistricts")
    if districts and districts.Members then
        for _, district in districts:Members() do
            local info = GameInfo.Districts[district:GetType()]
            if info and read(district, "IsComplete", true) then
                local field = districtFields[info.DistrictType]
                if field and not read(district, "IsPillaged", false) then s[field] = s[field] + 1 end
                if field == "campuses" then s.campusStarted = false end
                if info.CityCenter and DefenseTypes then
                    if read(district, "GetDamage", 0, DefenseTypes.DISTRICT_GARRISON) > 0 then
                        s.attacked = true
                    end
                    if DefenseTypes.DISTRICT_OUTER and
                        read(district, "GetDamage", 0, DefenseTypes.DISTRICT_OUTER) > 0 then
                        s.wallDamage = true
                    end
                end
            elseif info and districtFields[info.DistrictType] == "campuses" and s.campusStarted == nil then
                s.campusStarted = true
            end
        end
    end
end

-- Look at two rings around each city. During a major war also look one
-- ring farther for the approach of that army. Do not extend barbarian alarms.
local rangedClasses = {
    PROMOTION_CLASS_RANGED = true, PROMOTION_CLASS_SIEGE = true,
    PROMOTION_CLASS_NAVAL_RANGED = true, PROMOTION_CLASS_NAVAL_RAIDER = true,
}

-- City sites do not move. Ask the map once for the coordinates in each
-- direction (including wraps and missing plots at the poles). Keep only
-- numbers, never a plot, a sight result or the units that were there.
local approaches = {}
local function adjacent(x, y, dir)
    local plot = Map.GetAdjacentPlot(x, y, dir)
    if plot then return plot:GetX(), plot:GetY() end
end

local function cityRings(x, y)
    local row = approaches[y]
    if not row then row = {} approaches[y] = row end
    if row[x] then return row[x] end
    local rings = {}
    for dir = 0, 5 do
        local sx, sy = adjacent(x, y, dir)
        local cx, cy, ax, ay
        if sx then
            cx, cy = adjacent(sx, sy, dir)
            ax, ay = adjacent(sx, sy, (dir+1)%6)
        else
            -- On flat-map borders where `dir` steps off-map, check the
            -- flanking ring-1 tile to keep ring-2 diagonal threat detection.
            local fx, fy = adjacent(x, y, (dir+1)%6)
            if fx then ax, ay = adjacent(fx, fy, dir) end
        end
        if sx or ax then
            rings[dir] = {sx, sy, cx, cy, ax, ay}
        end
    end
    row[x] = rings
    return rings
end

-- The visibility checks mirror WorldInput.lua:1041, including stealth.
-- Never ask for another player's unit list or query units on a fogged tile.
local function homeFront(s, player)
    local id = player:GetID()
    local sight = PlayersVisibility and PlayersVisibility[id]
    if not (sight and sight.IsVisible and sight.IsUnitVisible and Map.GetAdjacentPlot
        and Units and Units.GetUnitsInPlot) then return end
    local diplo = player:GetDiplomacy()
    local all, majors, approaching, ranged
    local function inspect(x, y, outer)
        if sight:IsVisible(x, y) ~= true then return end
        local units = Units.GetUnitsInPlot(Map.GetPlot(x, y))
        if not units or not units[1] then return end
        for _, unit in ipairs(units) do
            if sight:IsUnitVisible(unit) == true and not read(unit, "IsDead", false)
                and not read(unit, "IsDelayedDeath", false) and not read(unit, "IsEmbarked", false) then
                local owner = unit:GetOwner()
                local other = Players[owner]
                if other and owner ~= id and (read(other, "IsBarbarian", false)
                    or read(other, "IsFreeCities", false) or diplo:IsAtWarWith(owner)) then
                    local info = unitInfo(unit)
                    if info and (info.Domain == "DOMAIN_LAND" or info.Domain == "DOMAIN_SEA")
                        and info.PromotionClass ~= "PROMOTION_CLASS_RECON"
                        and ((info.Combat or 0) > 0 or (info.RangedCombat or 0) > 0) then
                        if outer then
                            if other:IsMajor() then approaching = true end
                        else
                            all = all + 1
                            if other:IsMajor() then majors = majors + 1 end
                            if rangedClasses[info.PromotionClass] then ranged = true end
                        end
                    end
                end
            end
        end
    end
    local near, enemy = 0, 0
    for _, city in player:GetCities():Members() do
        all, majors = 0, 0
        local rings = cityRings(city:GetX(), city:GetY())
        for dir = 0, 5 do
            local path = rings[dir]
            if path then
                -- On the edge of a flat map the nearer tile can be missing.
                if path[1] then inspect(path[1], path[2]) end
                local cx, cy = path[3], path[4]
                if cx then inspect(cx, cy) end
                if path[5] then inspect(path[5], path[6]) end
                if s.atWar and cx and not approaching and majors == 0 then
                    -- Leave the outer ring unbuilt until a war calls for it.
                    if not path.outer then
                        local outer = {}
                        for turn = -1, 1 do
                            local ox, oy = adjacent(cx, cy, (dir+turn)%6)
                            if ox then outer[#outer+1], outer[#outer+2] = ox, oy end
                        end
                        path.outer = outer
                    end
                    local outer = path.outer
                    for i = 1, #outer, 2 do inspect(outer[i], outer[i+1], true) end
                end
            end
        end
        -- A unit inside two overlapping city radii is still a single unit.
        near, enemy = math.max(near, all), math.max(enemy, majors)
        if near >= 3 or enemy >= 2 then break end
    end
    s.nearby, s.enemyNear, s.approaching = near, enemy, approaching
    s.rangedThreat = ranged
end

-- Beyond the opening, use only ground an actual land unit is standing on
-- and can see. A watered, unclaimed tile 4-6 hexes from the nearest city
-- is a reason to value expansion. The engine still checks legality, loyalty
-- and routes. Never scan unseen plots or the holdings of other players.
local function scoutReport(s, player)
    if not s.settlerCost or s.atWar or s.bankrupt or s.attacked or s.queuedSettlers
        or s.walkers > 0 or not PlayersVisibility or not Map.GetPlotDistance then return end
    local sight = PlayersVisibility[player:GetID()]
    if not sight then return end
    for _, unit in player:GetUnits():Members() do
        local info = unitInfo(unit)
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

-- EspionageChooser.lua treats -1 as unassigned. A missing team API must
-- likewise leave independent opponents on separate sides.
local function side(player)
    local team = read(player, "GetTeam", -1)
    if type(team) == "number" and team >= 0 then return team end
    return -1 - player:GetID()
end

local function rival(s, diplo, military, other)
    local id = other:GetID()
    local stats = read(other, "GetStats")
    local strength = read(stats, "GetMilitaryStrength", 0)
    local atWar = diplo:IsAtWarWith(id)
    s.rivals[id] = strength
    if atWar then
        s.atWar = true
        if strength > military * 1.2 then s.outmatched = true end
    end
    if military > strength * 1.25 and strength > 0
        and (atWar or read(diplo, "CanDeclareWarOn", false, id)) then s.advantage = true end
    local moon = GameInfo.Projects.PROJECT_LAUNCH_MOON_LANDING
    local expedition = GameInfo.Projects.PROJECT_LAUNCH_EXOPLANET_EXPEDITION
    if moon and read(stats, "GetNumProjectsAdvanced", 0, moon.Index) > 0 then s.rivalSpace = true end
    if expedition and read(stats, "GetNumProjectsAdvanced", 0, expedition.Index) > 0 then
        s.rivalLaunched, s.rivalSpace = true, true
        -- Several can be under way. The one that arrives first is the one to stop
        -- (light years as in WorldRankings_Expansion2.lua:587).
        local far = read(stats, "GetScienceVictoryPointsTotalNeeded", 0) - read(stats, "GetScienceVictoryPoints", 0)
        local left = far / math.max(1, read(stats, "GetScienceVictoryPointsPerTurn", 1))
        if not s.launchLeft or left < s.launchLeft then s.launchedId, s.launchLeft = id, left end
    end
    local points = read(stats, "GetDiplomaticVictoryPoints", 0)
    if points > (s.rivalDvp or -1) then s.rivalDvp, s.voteId = points, id end
end

-- A religion wins when it leads in every major civilization. The game's own
-- ranking writes for everybody how many it leads in, those not met included
-- (WorldRankings.lua:2048 and 2153). How many has the rival religion that is
-- furthest won over? Its founder must have been met, and counts like anybody
-- else: only while that religion leads in the founder's own cities.
local function faithRace(s, faithOf, player)
    if not Game.IsVictoryEnabled(victories.holy) then return end
    local ledBy, towns = {}, 0
    for _, city in player:GetCities():Members() do
        local majority = read(read(city, "GetReligion"), "GetMajorityReligion", -1)
        ledBy[majority], towns = (ledBy[majority] or 0) + 1, towns + 1
    end
    s.majors = #PlayerManager.GetAliveMajors()
    for _, row in ipairs(Game.GetReligion():GetReligions() or {}) do
        local info = GameInfo.Religions[row.Religion]
        if info and not info.Pantheon and s.rivals[row.Founder] then
            local won = 0
            for _, faith in pairs(faithOf) do
                if faith == row.Religion then won = won + 1 end
            end
            -- Of two players it has one from the start: it is a danger once it leads in a third of our own cities.
            local near = s.majors == 2 and 3 * (ledBy[row.Religion] or 0) >= math.max(1, towns)
            if won > (near and 0 or math.max(1, s.faithWon or 0)) then s.faithId, s.faithWon = row.Founder, won end
        end
    end
end

-- WorldRankings.lua compares a player's visitors with the highest domestic
-- count outside their team. The largest visitor total can be farther from
-- victory than a smaller total facing a lower target.
local function cultureRace(s, teams)
    local leader, second = 0, 0
    for _, team in ipairs(teams) do
        if team.home >= leader then second, leader = leader, team.home
        elseif team.home > second then second = team.home end
    end
    for i = 2, #teams do
        local team = teams[i]
        local target = (team.home == leader and second or leader) + 1
        if target >= 10 and team.visitors >= 0.70 * target and team.visitors / target > (s.rivalTour or 0) then
            s.rivalTour, s.tourId = team.visitors / target, team.id
        end
    end
end

-- The strongest of those who live near, as far as it has seen: a city within twelve tiles of one of this seat's. A friend or an ally
-- cannot attack. A network game does not tell the strength of anybody: nobody is known to be weak then.
local neighbours
do
local seenNeighbourCities, lastTurn = {}, nil
neighbours = function(s, player)
    if s.strength <= 0 then return end
    local turn = Game and Game.GetCurrentGameTurn and Game.GetCurrentGameTurn()
    if turn and lastTurn and turn < lastTurn then seenNeighbourCities = {} end
    if turn then lastTurn = turn end
    local viewer = player:GetID()
    local sight, council = PlayersVisibility and PlayersVisibility[viewer], read(player, "GetDiplomaticAI")
    local strict = (function()
        local setting = GameConfiguration and GameConfiguration.GetValue and GameConfiguration.GetValue("CIVVIS_LAST_SEEN")
        return setting ~= false and setting ~= 0 and setting ~= "0" and setting ~= "false"
            and sight and sight.IsVisible ~= nil
    end)()
    local memory = seenNeighbourCities[viewer]
    if not memory then
        memory = {}
        seenNeighbourCities[viewer] = memory
    end
    s.neighbour = 0
    for id, strength in pairs(s.rivals) do
        local state = GameInfo.DiplomaticStates[read(council, "GetDiplomaticStateIndex", -1, id)]
        local friend = state and (state.StateType == "DIPLO_STATE_DECLARED_FRIEND" or state.StateType == "DIPLO_STATE_ALLIED")
        local near = false
        if sight and not friend then
            local byRival = memory[id]
            if not byRival then
                byRival = {}
                memory[id] = byRival
            end
            local liveAt = {}
            for _, city in Players[id]:GetCities():Members() do
                local cx, cy = city:GetX(), city:GetY()
                local key = cx .. "," .. cy
                if not strict then
                    if sight:IsRevealed(cx, cy) then liveAt[key] = {x = cx, y = cy} end
                elseif sight:IsVisible(cx, cy) == true then
                    local entry = {x = cx, y = cy}
                    byRival[key], liveAt[key] = entry, entry
                end
            end
            if strict then
                for key, entry in pairs(byRival) do
                    if not liveAt[key] then
                        if sight:IsVisible(entry.x, entry.y) == true then
                            byRival[key] = nil
                        elseif not sight.IsRevealed or sight:IsRevealed(entry.x, entry.y) then
                            liveAt[key] = entry
                        end
                    end
                end
            end
            for _, entry in pairs(liveAt) do
                if not near then
                    for _, own in player:GetCities():Members() do
                        near = near or Map.GetPlotDistance(entry.x, entry.y, own:GetX(), own:GetY()) <= 12
                    end
                end
            end
        end
        if near then
            s.neighbour = math.max(s.neighbour, strength)
            if s.strength >= 2 * strength then s.prey = true end
        end
    end
end
end

-- Public standings: of everybody for religion, else of met civilizations only.
-- A teammate's domestic tourists defend our side and its religion counts
-- toward a shared win.
local function standings(s, player, teamFaiths)
    local diplo = player:GetDiplomacy()
    local military = read(read(player, "GetStats"), "GetMilitaryStrength", 0)
    local own = {home = read(player:GetCulture(), "GetStaycationers", 0)}
    local function faith(who) return read(read(who, "GetReligion"), "GetReligionInMajorityOfCities", -1) end
    local faithOf = {}
    s.strength, s.rivals = military, {}
    local teams, byID = {own}, {[side(player)] = own}
    for _, other in ipairs(PlayerManager.GetAliveMajors()) do
        local id = other:GetID()
        faithOf[id] = faith(other)
        if id ~= player:GetID() and diplo:HasMet(id) then
            local key = side(other)
            local team = byID[key]
            if not team then
                team = {home = 0, visitors = 0}
                teams[#teams+1], byID[key] = team, team
            end
            local culture = other:GetCulture()
            team.home = math.max(team.home, read(culture, "GetStaycationers", 0))
            if team ~= own then
                rival(s, diplo, military, other)
                local visitors = read(culture, "GetTouristsTo", 0)
                if not team.id or visitors > team.visitors then team.visitors, team.id = visitors, id end
            elseif teamFaiths then
                local faith = read(read(other, "GetReligion"), "GetReligionTypeCreated", -1)
                if faith >= 0 then teamFaiths[faith] = true end
            end
        end
    end
    neighbours(s, player)
    cultureRace(s, teams)
    faithRace(s, faithOf, player)
    -- How far it is itself: the civilizations that follow its religion, and
    -- its visitors against the most that stay at home anywhere else.
    for _, faith in pairs(faithOf) do
        if teamFaiths and teamFaiths[faith] then s.faithOwn = (s.faithOwn or 0) + 1 end
    end
    local home = 0
    for i = 2, #teams do home = math.max(home, teams[i].home) end
    s.tourOwn = read(player:GetCulture(), "GetTouristsTo", 0) / math.max(10, home + 1)
end

local function spaceRace(s, player, stats)
    local function completed(key)
        local row = GameInfo.Projects[key]
        return row and read(stats, "GetNumProjectsAdvanced", 0, row.Index) > 0
    end
    s.launched = completed("PROJECT_LAUNCH_EXOPLANET_EXPEDITION")
    if s.launched then
        s.needsTech = not trained(player, "TECH_OFFWORLD_MISSION")
    elseif completed("PROJECT_LAUNCH_MARS_BASE") then
        s.needsTech = not trained(player, "TECH_SMART_MATERIALS")
    elseif completed("PROJECT_LAUNCH_MOON_LANDING") then
        -- The earlier rulesets have three Mars modules with separate techs.
        s.needsTech = GameInfo.Projects.PROJECT_LAUNCH_MARS_BASE and not trained(player, "TECH_NANOTECHNOLOGY")
    elseif completed("PROJECT_LAUNCH_EARTH_SATELLITE") then
        s.needsTech = not trained(player, "TECH_SATELLITES")
    end
end

local function observe(id, religion)
    local player = Players[id]
    if not eligible(player, id) then return nil end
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
    local teamFaiths = religion and {[religion] = true}
    standings(s, player, teamFaiths)
    cities(s, player, teamFaiths)
    if s.rocketry or s.spaceports > 0 then spaceRace(s, player, stats) end
    -- Some builds offer unit detection in the UI context alone. Missing
    -- coverage retains the conservative war rule instead of assuming safety.
    if not s.attacked then pcall(homeFront, s, player) end
    scoutReport(s, player)
    return s
end
