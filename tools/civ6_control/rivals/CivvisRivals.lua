-- Civ VI calls the registered strategy condition once per candidate. Share
-- one immutable decision across all queries for this seat and turn.
local memoryKey = "CivvisRivalsMemory1"
local historyKey = "CivvisRivalsHistory1"
local statueKey = "CivvisRivalsLiberty1"
local faultKey = "CivvisRivalsFault1"
local governorKey = "CivvisRivalsGovernor1"
local warnedKey = "CivvisRivalsWarned1"
local cache, exclusions = {}, {}
local settings
-- Session only. A saved decision predating a reload cannot prove that the
-- engine is asking this copy of the mod for priorities.
local answered, failed

local function excluded(id)
    if exclusions[id] ~= nil then return exclusions[id] end
    local config = PlayerConfigurations[id]
    local traits = {}
    local leader, civ = config:GetLeaderTypeName(), config:GetCivilizationTypeName()
    for row in GameInfo.LeaderTraits() do
        if row.LeaderType == leader then traits[row.TraitType] = true end
    end
    for row in GameInfo.CivilizationTraits() do
        if row.CivilizationType == civ then traits[row.TraitType] = true end
    end
    exclusions[id] = false
    for row in GameInfo.ExcludedGreatPersonClasses() do
        if row.GreatPersonClassType == "GREAT_PERSON_CLASS_PROPHET" and traits[row.TraitType] then
            exclusions[id] = true
        end
    end
    return exclusions[id]
end

-- A direct local start can skip the setup screen and have no setting
-- at all. Only start a new deal on the opening turn. A later save with
-- no choice and no deal keeps its original Mixed policy.
local function siteLineup()
    if lineup then return lineup == "site" end
    return localGame and (read(Game, "GetProperty", nil, siteKey) ~= nil
        or Game.GetCurrentGameTurn() <= GameConfiguration.GetStartTurn())
end

local function getSettings()
    if settings then return settings end
    local enabled = enabledVictories()
    enabled.tally = GameInfo.Victories.VICTORY_SCORE ~= nil and Game.IsVictoryEnabled("VICTORY_SCORE")
    local mode = siteLineup() and "site" or lineup
    -- ForwardSettle and JackOfAllTrades have the same deployment plan.
    if mode == "forward" or (mode == "tally" and not enabled.tally) then mode = "jack" end
    if not victories[mode] and mode ~= "jack" and mode ~= "strong" and mode ~= "split"
        and mode ~= "foundry" and mode ~= "tally" and mode ~= "site" then mode = "mixed" end
    local speed = GameInfo.GameSpeeds and GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()]
    local speedMult = speed and tonumber(speed.CostMultiplier)
    local size = GameInfo.Maps[Map.GetMapSize()]
    local limit
    for row in GameInfo.Map_GreatPersonClasses() do
        if size and row.MapSizeType == size.MapSizeType and row.GreatPersonClassType == "GREAT_PERSON_CLASS_PROPHET" then
            limit = row.MaxWorldInstances
        end
    end
    local seats, order, duel = 0, {}
    if not localGame or mode == "site" or (mode == "strong" and (enabled.moonshot or enabled.tourist)) then
        -- The app can hand back a game after a rival has fallen. Count
        -- its place in the Science and Culture rotation, as the app did.
        local roster = originalMajors()
        duel = #roster == 2
        for _, p in ipairs(roster) do
            local id = p:GetID()
            if civvisSeat(id) and inTest(id) then order[#order+1] = id end
        end
    else
        duel = duelTable()
        for _, p in ipairs(PlayerManager.GetAliveMajors()) do
            if inLineup(p) then order[#order+1] = p:GetID() end
        end
    end
    table.sort(order)
    local seat = {}
    for _, id in ipairs(order) do seat[id], seats = seats, seats + 1 end
    -- Simulator difficulty order is zero-based. Use the game setting,
    -- not a per-rival bonus or an observation of another civilization.
    local hash = GameConfiguration.GetValue("GAME_HANDICAP")
    local row = hash and GameInfo.Difficulties and GameInfo.Difficulties[hash]
    local high = {DIFFICULTY_EMPEROR=5, DIFFICULTY_IMMORTAL=6, DIFFICULTY_DEITY=7}
    local idx = row and tonumber(row.Index)
    local config = {
        originalMajors = #originalMajors(),
        difficulty = row and (high[row.DifficultyType] or (idx and idx >= 5 and math.min(7, math.floor(idx)) or 0)) or 0,
        scoreEnabled = enabled.tally,
        enabled = enabled, mode = mode, limit = limit, seat = seat, seats = math.max(1, seats),
        duel = duel, seed = tonumber((GameConfiguration.GetValue("GAME_SYNC_RANDOM_SEED"))) or 0,
        speed = speedMult and speedMult > 0 and speedMult or 100,
        goal = tonumber(GlobalParameters.DIPLOMATIC_VICTORY_POINTS_REQUIRED) or 20,
    }
    config.openings = mixedOpenings(config, order, excluded)
    if mode == "site" then
        config.agents, config.deal = siteTable(config, order, excluded, read(Game, "GetProperty", nil, siteKey))
    end
    -- A save can load with temporary human marks still on. Wait until
    -- the interface has cleared them before caching the original seats.
    if seats > 0 or mode ~= "site" then settings = config end
    return config
end

-- A Prophet can be taken turns before the religion is founded. The
-- ability to recruit now only matters when an offer has a real claimant.
local function prophetAvailable(id)
    local people = Game.GetGreatPeople and Game.GetGreatPeople()
    local timeline = read(people, "GetTimeline")
    if not timeline or not GameInfo.GreatPersonIndividuals then return true end
    local known, reserved = false, false
    for _, entry in ipairs(timeline) do
        local person = entry.Individual and GameInfo.GreatPersonIndividuals[entry.Individual]
        if person then
            known = true
            if person.GreatPersonClassType == "GREAT_PERSON_CLASS_PROPHET" then
                if entry.Claimant == nil or entry.Claimant == -1
                    or read(people, "CanRecruitPerson", true, id, entry.Individual) then return true end
                reserved = true
            end
        end
    end
    -- A partial list during setup can already show other classes. Don't
    -- permanently drop the opening on that evidence alone. On subsequent
    -- turns a populated list with no Prophet closes the race as usual.
    return not known or (not reserved and Game.GetCurrentGameTurn() == GameConfiguration.GetStartTurn())
end

local function founding(id, config)
    local count = 0
    for _, row in ipairs(Game.GetReligion():GetReligions() or {}) do
        local info = GameInfo.Religions[row.Religion]
        if info and not info.Pantheon then
            if row.Founder == id then return row.Religion, false end
            count = count + 1
        end
    end
    local open = (not config.limit or count < config.limit) and prophetAvailable(id)
    return nil, open and not excluded(id), open
end

local function remember(player, turn, choice)
    local memory = table.concat({choice.opening, choice.lane, choice.since, choice.guardUntil}, "|")
    -- A round played for a planner that takes the rival back leaves its goal
    -- alone. A game loaded in that round went on with the other one for good.
    local shared = localGame and ExposedMembers or {}
    local lent = shared.CivvisAiFixRest and shared.CivvisSoloPlans and shared.CivvisSoloPlans[player:GetID()]
    if not lent and player:GetProperty(memoryKey) ~= memory then player:SetProperty(memoryKey, memory) end
    local history = player:GetProperty(historyKey) or ""
    local stage = choice.job .. "/" .. (choice.support or "-")
    if history:match("^%d+:([^,]+)") == stage then return end
    local entries = {tostring(turn) .. ":" .. stage}
    for entry in history:gmatch("[^,]+") do
        if #entries == 6 then break end
        entries[#entries+1] = entry
    end
    player:SetProperty(historyKey, table.concat(entries, ","))
end

-- Not every computer writes what a gameplay script prints to Lua.log, so the seat
-- keeps the reason too, where a test game reads it (`CivvisSelfPlay.measure`).
local function fault(player, turn, what, reason)
    -- The first line: the game adds a list of the calls under way.
    player:SetProperty(faultKey, turn .. ": could not " .. what .. ": " .. tostring(reason):match("^[^\n]*"))
    print("CIVVIS AI fix could not " .. what, player:GetID(), tostring(reason))
end

-- One order that fails must not cost the seat the next one.
local function order(player, turn, what, give, ...)
    local ok, result = pcall(give, ...)
    if ok then return result end
    fault(player, turn, what, result)
end

-- `entry.fault` is what went wrong while planning. A plan may be asked for by a
-- condition, which must not write to the game, so the start of the turn records it.
local function assess(player, turn, entry)
    local id = player:GetID()
    local config = getSettings()
    local opening, lane, since, guardUntil = string.match(player:GetProperty(memoryKey) or "",
        "^(%a+)|(%a+)|(%d+)|(%d+)$")
    local old = {opening = opening, lane = lane, since = tonumber(since), guardUntil = tonumber(guardUntil)}
    local religion, canFound, raceOpen
    if config.enabled.holy then religion, canFound, raceOpen = founding(id, config) end
    local s
    if localGame and ExposedMembers and ExposedMembers.CivvisRivalsObserve then
        local ok, result = pcall(ExposedMembers.CivvisRivalsObserve, id, religion)
        if ok then s = result else entry.fault = {"observe from the interface", result} end
    end
    s = s or observe(id, religion)
    s.age = math.floor(100 * math.max(0, turn - GameConfiguration.GetStartTurn()) / config.speed)
    -- Base/Assets/Configuration/Data/SetupParameters.xml:39-40,110,172-174:
    -- GAME_MAX_TURNS stays 500 at every speed unless GAME_TURN_LIMIT is TURNLIMIT_CUSTOM.
    -- GAME_TURN_LIMIT is hashed (Hash="1"); match string, signed, and unsigned Civ VI MakeHash values
    -- (DB.MakeHash exists only in the interface context, not in the gameplay engine).
    local limitMode = GameConfiguration.GetValue and GameConfiguration.GetValue("GAME_TURN_LIMIT")
    local cap
    if limitMode == "TURNLIMIT_NONE" or limitMode == -2137446946 or limitMode == 2157520350 then
        cap = 0
    elseif limitMode == "TURNLIMIT_GAMESPEED" or limitMode == -554045265 or limitMode == 3740922031 then
        local speedRow = GameInfo.GameSpeeds and GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()]
        if speedRow and GameInfo.GameSpeed_Turns then
            local total = 0
            for row in GameInfo.GameSpeed_Turns() do
                if row.GameSpeedType == speedRow.GameSpeedType then
                    total = total + (tonumber(row.TurnsPerIncrement) or 0)
                end
            end
            if total > 0 then cap = total end
        end
        cap = cap or math.floor(500 * config.speed / 100 + 0.5)
    else
        cap = GameConfiguration.GetMaxTurns and GameConfiguration.GetMaxTurns() or 0
    end
    s.turnLimit = cap > 0 and 100 * cap / config.speed or 500
    s.founded, s.canFound = religion ~= nil, canFound
    s.statueOpen = GameInfo.Buildings.BUILDING_STATUE_LIBERTY ~= nil and not Game:GetProperty(statueKey)
    s.mode, s.enabled, s.goal = config.mode, config.enabled, config.goal
    if config.agents then s.mode = config.agents[id] or "jack" end
    s.dealt = raceOpen and config.openings[id]
    s.duel, s.seats, s.seat, s.seed = config.duel, config.seats, config.seat[id] or 0, config.seed
    s.originalMajors, s.difficulty, s.scoreEnabled = config.originalMajors, config.difficulty, config.scoreEnabled
    local choice = plan(s, old)
    choice.mode = s.mode
    -- A Temple lets a founder buy Apostles. World Rankings counts every
    -- converted civilization, but the rival must have met the founder.
    choice.needsTheology = s.enabled.holy and s.founded and s.sites > 0 and s.temples == 0
        and s.faithId ~= nil and 3 * s.faithWon >= s.majors
        and (s.mode == "holy" or not victories[s.mode]) and not s.rocketry and not s.launched
        and choice.support ~= "GUARD" and not choice.lastPoint
    return choice
end

local function current(id)
    local player = Players[id]
    if not eligible(player, id) then return nil end
    local turn = Game.GetCurrentGameTurn()
    local entry = cache[id]
    if not entry or entry.turn ~= turn then
        entry = {turn = turn}
        cache[id] = entry
        local ok, choice = pcall(assess, player, turn, entry)
        if not ok then
            failed, entry.fault = turn, {"plan", choice}
        else
            entry.choice = choice
        end
    end
    return entry.choice
end

-- Same contract as the shipped PolandScenario HasFourCities condition.
-- No game writes from a condition. Only PlayerTurnStartComplete persists a choice.
local function active(id, threshold)
    local key = conditions[threshold]
    if not key then return false end
    -- Most conditions cannot match this turn's plan. Changing hands can
    -- veto a match, but it cannot turn a nonmatch into an active strategy.
    local entry = cache[id]
    local cached = entry and entry.turn == Game.GetCurrentGameTurn()
    local choice
    if cached then choice = entry.choice else choice = current(id) end
    if not choice then return false end
    local yes = key == choice.support or (choice.support ~= "GUARD" and key == choice.job)
        or (key == "SETTLE" and choice.settling) or key == "WORKS"
        or (key == "STAGES" and choice.lane == "tourist")
        or (key == "FULL" and choice.full)
        or (key == "WARY" and choice.fears ~= nil) or (key == "CALM" and choice.calm)
    if yes then
        if cached and not eligible(Players[id], id) then return false end
        answered = cache[id].turn
    end
    return yes
end

-- Mirror the full engine's Single Player roster (civ6_solo.Table).
-- Use the game's own saved plan first. A fresh mixed table uses the
-- Workshop's deterministic draw, without consuming a Civ VI random roll.
local function engineGoals(config, seats)
    local order, goals = {}, {}
    for i, seat in ipairs(seats) do order[i] = seat end
    table.sort(order)
    local n, enabled = #order, config.enabled
    if n == 1 then return {[order[1]] = "jack"} end
    if config.mode == "strong" and (enabled.moonshot or enabled.tourist) then
        -- With every race open, rotate Culture through the whole table
        -- if another rival can found. Keep the old deal otherwise.
        local period, founder = 5
        if (n == 3 or n == 5 or n == 7 or n == 9) and enabled.moonshot and enabled.tourist
                and enabled.swing and enabled.siege and enabled.holy then
            for offset = 1, n - 1 do
                local id = order[1 + (offset - config.seed) % n]
                if not excluded(id) then period, founder = n, id break end
            end
        end
        for i, id in ipairs(order) do
            local culture = enabled.tourist and (not enabled.moonshot or (i - 1 + config.seed) % period == 0)
            goals[id] = id == founder and "holy" or culture and "tourist" or "moonshot"
        end
        return goals
    end
    local draw = tableDraw(config.seed)
    for i = n, 2, -1 do
        local j = draw(i)
        order[i], order[j] = order[j], order[i]
    end
    local religion = enabled.holy and config.mode ~= "split"
    if religion and enabled.tourist and n >= 2 and not excluded(order[1]) then
        local another
        for i = 2, n do
            if not excluded(order[i]) then another = true break end
        end
        -- Leave the only eligible founder available for the second race.
        if not another then order[1], order[2] = order[2], order[1] end
    end
    -- Alternate the last specialty with Score when the table is short.
    local races = {"tourist", "holy", "moonshot", "swing", "siege"}
    if enabled.tally then
        local split = config.mode == "split"
        local slot = math.min(#races + 1, n + (split and 1 or 0))
        table.insert(races, config.seed % 2 == 1 and slot or #races + 1, "tally")
    end
    for _, key in ipairs(races) do
        if enabled[key] and (key ~= "holy" or religion) then
            for i, id in ipairs(order) do
                if key ~= "holy" or not excluded(id) then
                    goals[id] = key
                    table.remove(order, i)
                    break
                end
            end
        end
    end
    local rest = enabled.moonshot and "moonshot" or enabled.tourist and "tourist" or "jack"
    for _, id in ipairs(order) do goals[id] = rest end
    return goals
end

-- Only a name leaves this context. The second return says whether a new
-- assignment should also be saved for the app and the strategy scripts.
local fresh
local function workshopAgent(id, seats)
    if not civvisSeat(id) or not inTest(id) then return nil end
    local config = getSettings()
    local key = config.agents and config.agents[id] or config.mode
    if key == "mixed" or key == "split" or key == "strong" then
        local opening, saved = read(Players[id], "GetProperty", "", memoryKey):match("^(%a+)|(%a+)|%d+|%d+$")
        if opening == "tally" and config.enabled.tally then return "tally", true end
        if saved and config.enabled[saved] and (saved ~= "holy" or not excluded(id)) then
            return saved, true
        end
        if not seats then return nil, true end
        fresh = fresh or engineGoals(config, seats)
        return fresh[id], true
    end
    if key == "jack" and lineup == "forward" then return "forward" end
    if key == "foundry" or key == "forward" then return key end
    if not config.enabled[key] or (key == "holy" and excluded(id)) then return "jack" end
    return key
end

if ExposedMembers then
    ExposedMembers.CivvisRivalsAgent = civvisGame and not GameConfiguration.IsAnyMultiplayer() and workshopAgent or nil
end
if civvisGame then
    if LuaEvents and LuaEvents.NewGameInitialized then
        LuaEvents.NewGameInitialized.Add(saveComputers)
    end
    if ExposedMembers then
        -- Never expose a seat ID, the number of opponents or their decisions.
        ExposedMembers.CivvisRivalsStatus = function()
            return settings and settings.mode, answered, failed
        end
        ExposedMembers.CivvisAiFixBuild = build
        -- Only the local companion reads the deal. Never share a mutable
        -- plan table or any information about the board.
        ExposedMembers.CivvisRivalsSite = localGame and (not lineup or lineup == "site") and function()
            return getSettings().deal
        end or nil
        ExposedMembers.CivvisRivalsComing = coming
    end
    GameEvents.CivvisRivalsActive.Add(active)
    -- What a person is told when somebody else comes close to winning (Warn.lua). Each notice comes once in a game.
    local function warn(player)
        local ask, told = ExposedMembers and ExposedMembers.CivvisRivalsWarnings, player:GetProperty(warnedKey) or ","
        for _, notice in ipairs(ask and ask(player:GetID(), told) or {}) do
            local info = GameInfo.Notifications and GameInfo.Notifications[notice.kind]
            if info and info.Hash then
                NotificationManager.SendNotification(player:GetID(), info.Hash, notice.title, notice.text, notice.x, notice.y)
                told = told .. notice.key .. ","
                player:SetProperty(warnedKey, told)
            end
        end
    end
    GameEvents.PlayerTurnStartComplete.Add(function(id)
        if siteLineup() and Game.SetProperty and not read(Game, "GetProperty", nil, siteKey) then
            local deal = getSettings().deal
            if deal and deal ~= "" then Game:SetProperty(siteKey, deal) end
        end
        if not localGame then
            -- Strategy polls can arrive at different times on different
            -- peers. Only this gameplay event can write a network plan.
            -- Each client uses the game state here, never UI observations,
            -- local orders, warnings or a companion's seat assignments.
            saveComputers()
            cache[id] = nil
            local choice = current(id)
            if choice then remember(Players[id], Game.GetCurrentGameTurn(), choice) end
            return
        end
        local choice, player, turn = current(id), Players[id], Game.GetCurrentGameTurn()
        if not choice and player and player:IsHuman() and player:IsMajor() and player:IsAlive() and not civvisSeat(id) then
            order(player, turn, "warn", warn, player)
        end
        local entry = cache[id]
        if entry and entry.fault then
            fault(player, turn, entry.fault[1], entry.fault[2])
            entry.fault = nil
        end
        if not choice then return end
        remember(player, turn, choice)
        local enabled = getSettings().enabled
        order(player, turn, "direct research", directResearch, player, choice, enabled, choice.mode)
        order(player, turn, "direct civics", directCivics, player, choice)
        order(player, turn, "fear a winner", fear, player, choice, turn)
        order(player, turn, "go to war", joinWar, player, choice)
        -- Only the interface can change governments, cards or give a city an order, and only during that rival's turn.
        -- RequestChangeGovernment is asynchronous: if a switch is pending, skip
        -- card swaps on this tick so Cards.lua does not write against stale slot types.
        local ui = ExposedMembers or {}
        local govPending = order(player, turn, "choose government", ui.CivvisRivalsGovernments or function() end, id, choice.lane)
        local govAct = order(player, turn, "manage governors", ui.CivvisRivalsGovernors or function() end, id, choice.lane, choice.support)
        if type(govAct) == "string" and govAct ~= "" then
            player:SetProperty(governorKey, tostring(turn) .. ":" .. govAct)
        end
        if not govPending then
            order(player, turn, "choose cards", ui.CivvisRivalsCards or function() end, id, choice.job, turn)
        end
        order(player, turn, "direct cities", ui.CivvisRivalsCities or function() end, id, choice.lane, choice.job, choice.support,
            choice.mode == choice.lane or choice.mode == "foundry" or choice.mode == "tally", choice.settlerLimit)
        order(player, turn, "found a pantheon", foundPantheon, player, choice.lane)
        order(player, turn, "lead Settlers", leadSettlers, player)
        order(player, turn, "put Builders to work", putToWork, player)
        order(player, turn, "swap luxuries", (ExposedMembers or {}).CivvisRivalsSwaps or function() end, id)
        order(player, turn, "favor yields", favorYields, player,
            100 * (turn - GameConfiguration.GetStartTurn()) / getSettings().speed, choice)
    end)
    -- The completion of a world wonder is public. Its location and builder
    -- are irrelevant to this decision.
    GameEvents.BuildingConstructed.Add(function(_, _, index)
        local statue = GameInfo.Buildings.BUILDING_STATUE_LIBERTY
        if statue and index == statue.Index then Game:SetProperty(statueKey, true) end
    end)
else
    if ExposedMembers then
        ExposedMembers.CivvisRivalsStatus = nil
        ExposedMembers.CivvisRivalsSite = nil
        ExposedMembers.CivvisAiFixBuild = nil
        ExposedMembers.CivvisRivalsComing = nil
    end
    GameEvents.CivvisRivalsActive.Add(function() return false end)
end
