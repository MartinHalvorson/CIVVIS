-- Private match observer, loaded only by the lab, after the game has started.
-- The local player can disappear under autoplay. Read the players themselves.
-- UI players do not expose the map generator's GetStartingPlot. Record
-- the initial settler before autoplay moves it. Some city-states have
-- already founded their city at this point.
local function start(player)
    if not player then return nil end
    for _, unit in player:GetUnits():Members() do
        if GameInfo.Units[unit:GetType()].UnitType == "UNIT_SETTLER" then
            return Map.GetPlot(unit:GetX(), unit:GetY())
        end
    end
    for _, city in player:GetCities():Members() do
        return Map.GetPlot(city:GetX(), city:GetY())
    end
end

local function fullRings(plot)
    for direction = 0, 5 do
        local first = Map.GetAdjacentPlot(plot:GetX(), plot:GetY(), direction)
        if not first then return false end
        for nextDirection = 0, 5 do
            if not Map.GetAdjacentPlot(first:GetX(), first:GetY(), nextDirection) then return false end
        end
    end
    return true
end

local function minorStarts()
    local starts = {}
    for _, minor in ipairs(PlayerManager.GetAliveMinors()) do
        -- Free Cities are grouped with minors but cannot receive envoys.
        local influence = minor:GetInfluence()
        if influence and influence:CanReceiveInfluence() then
            local id = minor:GetID()
            local plot = start(minor)
            if plot then starts[id] = plot end
        end
    end
    return starts
end

watchCplIncome(config.count, minorStarts, function(line) Automation.Log(line .. "\n") end)

local function snapshot()
    local function note(key, read)
        local ok, value = pcall(read)
        if not ok or value == nil then value = "missing" end
        if type(value) == "table" then
            local names = {}
            for _, item in pairs(value) do names[#names+1] = tostring(item) end
            table.sort(names)
            value = table.concat(names, ",")
        end
        Automation.Log("CIVVISCPL " .. key .. "=" .. tostring(value) .. "\n")
    end
    note("runner", function() return config.runner end)
    note("income_sample", function() return "v1" end)
    for _, key in ipairs(config.game) do
        note("game." .. key, function() return GameConfiguration.GetValue(key) end)
    end
    for _, key in ipairs(config.map) do
        note("map." .. key, function() return MapConfiguration.GetValue(key) end)
    end
    for _, id in ipairs(config.mods) do
        note("active." .. id, function() return Modding.IsModActive(id) end)
    end
    -- A supported BBM map can still fall back to stock placement after
    -- failed attempts. BBM_AssignStartingPlots.lua marks both paths.
    note("bbm", function() return Game:GetProperty("BBM_SUPPORTEDMAP") end)
    note("placement", function() return Game:GetProperty("BBM_RESPAWN") end)
    note("spacing", function() return Game:GetProperty("BBM_ACTUALMINDIST") end)
    note("limit", function() return GameConfiguration.GetValue("GAME_TURN_LIMIT") end)
    note("speed_limit", function() return DB.MakeHash("TURNLIMIT_GAMESPEED") end)
    note("ruleset", function() return GameConfiguration.GetRuleSet() end)
    note("speed", function() return GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()].GameSpeedType end)
    note("era", function() return GameInfo.Eras[GameConfiguration.GetStartEra()].EraType end)
    note("map_script", function() return MapConfiguration.GetScript() end)
    note("map_size", function() return GameInfo.Maps[Map.GetMapSize()].MapSizeType end)
    local placed = {}
    note("board", function()
        local width, height = Map.GetGridSize()
        local checksum = 0
        local function mix(value) checksum = (checksum * 65599 + value + 1) % 2147483647 end
        for i = 0, width * height - 1 do
            local plot = Map.GetPlotByIndex(i)
            mix(plot:GetTerrainType())
            local feature = plot:GetFeatureType()
            mix(feature)
            local row = GameInfo.Features[feature]
            if row and (row.NaturalWonder == true or row.NaturalWonder == 1) then
                placed[row.FeatureType] = row.FeatureType
            end
            mix(plot:GetResourceType())
            mix(plot:GetResourceCount())
            mix(plot:IsRiver() and 1 or 0)
        end
        return width .. "x" .. height .. "/" .. checksum
    end)
    note("wonders", function() return placed end)
    note("grid", function()
        recordCplGrid(function(line) Automation.Log(line .. "\n") end)
        return "v1"
    end)
    note("unassisted", function() return GameInfo.GlobalParameters.CIVVIS_CPL_UNASSISTED.Value end)
    if config.shared then
        note("rhai_balance", function() return GameInfo.GlobalParameters.CIVVIS_CPL_SHARED_RULES.Value end)
        note("min_war_turns", function() return GameInfo.GlobalParameters.DIPLOMACY_WAR_MIN_TURNS.Value end)
        note("fuel_penalty", function()
            return GameInfo.GlobalParameters.COMBAT_STRENGTH_REDUCTION_INSUFFICIENT_FUEL.Value
        end)
    end
    note("amani_city_states", function()
        local flag = GameInfo.Governors.GOVERNOR_THE_AMBASSADOR.AssignCityState
        if flag == true or flag == 1 then return 1 end
        if flag == false or flag == 0 then return 0 end
        return "missing"
    end)
    note("stock_modifiers", function()
        local count = 0
        for row in GameInfo.TraitModifiers() do
            if row.TraitType == "TRAIT_LEADER_MAJOR_CIV" then
                for _, id in ipairs(config.stock) do
                    if row.ModifierId == id then count = count + 1 end
                end
            end
        end
        return count
    end)
    note("rhai_fair", function()
        local mark = GameInfo.GlobalParameters[config.marker]
        if mark == nil then return 0 end
        return mark.Value
    end)
    note("territorial", function() return Game.IsVictoryEnabled("VICTORY_TRADITIONAL_DOMINATION") end)
    note("phase", function() return GameConfiguration.GetValue("TURN_PHASE_TYPE") end)
    note("simultaneous", function() return DB.MakeHash("TURNPHASE_SIMULTANEOUS") end)
    note("timer", function() return GameConfiguration.GetValue("TURN_TIMER_TYPE") end)
    note("seed", function() return MapConfiguration.GetValue("RANDOM_SEED") end)
    note("sync_seed", function() return GameConfiguration.GetValue("GAME_SYNC_RANDOM_SEED") end)
    note("opening_turn", function() return Game.GetCurrentGameTurn() end)
    note("minors", function()
        local starts = {}
        for id, plot in pairs(minorStarts()) do
            local civ = PlayerConfigurations[id]:GetCivilizationTypeName()
            starts[#starts + 1] = civ .. "@" .. plot:GetX() .. ":" .. plot:GetY()
        end
        return starts
    end)
    note("minor_seats", function()
        local entries = {}
        for id in pairs(minorStarts()) do
            entries[#entries + 1] = id .. ":" .. PlayerConfigurations[id]:GetCivilizationTypeName()
        end
        return entries
    end)
    local function army(id)
        note("army." .. id, function() return recordCplArmy(Players[id]) end)
    end
    for id = 0, config.count - 1 do army(id) end
    for id in pairs(minorStarts()) do army(id) end
    CplConduct.watch(minorStarts(), config.count, function(line) Automation.Log(line .. "\n") end)
    local occupied = {}
    for _, plot in pairs(minorStarts()) do occupied[#occupied + 1] = plot end
    for id = 0, config.count - 1 do occupied[#occupied + 1] = start(Players[id]) end
    for id = 0, config.count - 1 do
        local player, seat = Players[id], PlayerConfigurations[id]
        note("start." .. id, function()
            local plot = start(player)
            return plot:GetX() .. "," .. plot:GetY()
        end)
        note("expansion." .. id, function()
            return CplRemap.expansion(start(player), occupied, config.cities)
        end)
        note("rings." .. id, function() return fullRings(start(player)) end)
        note("continent." .. id, function() return start(player):GetContinentType() end)
        note("water." .. id, function() return start(player):IsFreshWater() end)
        note("minor." .. id, function()
            local plot = start(player)
            local nearest = 1000
            for _, minor in pairs(minorStarts()) do
                nearest = math.min(nearest, Map.GetPlotDistance(plot:GetX(), plot:GetY(), minor:GetX(), minor:GetY()))
            end
            return nearest
        end)
        note("team." .. id, function() return player:GetTeam() end)
        note("leader." .. id, function() return seat:GetLeaderTypeName() end)
        note("difficulty." .. id, function()
            return GameInfo.Difficulties[seat:GetHandicapTypeID()].DifficultyType
        end)
        note("cheat." .. id, function() return player:GetProperty("CivvisHandicapLevel") or 0 end)
    end
    Automation.Log("CIVVISCPL complete=yes\n")
end

CplRemap.watch(config.count, function(line) Automation.Log(line .. "\n") end)

local sent = false
local function report()
    if sent or Game.GetCurrentGameTurn() < 1 then return end
    sent = true
    snapshot()
end
Events.TurnBegin.Add(report)
Events.LoadScreenClose.Add(report)

-- The phase value alone does not prove that the host ever activated two
-- opponents together. Check a full turn after the autoplay handover.
if Events.PlayerTurnActivated then
    Events.PlayerTurnActivated.Add(function(id)
        local turn = Game.GetCurrentGameTurn()
        if turn > 5 or id >= config.count then return end
        local active = {}
        for slot = 0, config.count - 1 do
            if Players[slot]:IsTurnActive() then active[#active + 1] = slot end
        end
        Automation.Log("CPLACTIVE " .. turn .. " " .. id .. " " .. table.concat(active, ",") .. "\n")
    end)
end
