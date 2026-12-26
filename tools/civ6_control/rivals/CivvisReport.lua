-- A new Reports button, no replacement of a stock UI script. This context
-- also exposes the current seat's own measurements to its gameplay callback.
if not civvisGame then
    if ExposedMembers then
        ExposedMembers.CivvisRivalsObserve = nil
        ExposedMembers.CivvisRivalsBeyond = nil
        ExposedMembers.CivvisRivalsCivicOpen, ExposedMembers.CivvisRivalsModern = nil, nil
        ExposedMembers.CivvisRivalsShortGovernment = nil
        ExposedMembers.CivvisRivalsWars = nil
        ExposedMembers.CivvisRivalsCards = nil
        ExposedMembers.CivvisRivalsCities = nil
        ExposedMembers.CivvisRivalsWarnings = nil
    end
    return
end

-- The technologies a rival still needs past Mars, as far as the tree shows them
-- to that rival (TechTree.lua:1248, :1423). If the path is hidden, also
-- return the visible, unfinished Future Era choices separately from the
-- Information Era branches. Only plain indexes cross into gameplay.
local function beyond(id)
    local techs, needs, list, seen, hidden = Players[id]:GetTechs(), {}, {}, {}, false
    -- The live tree names a technology by its hash, the player's calls by its index.
    for _, node in ipairs(Game.GetTechs():GetActiveTechNodes()) do
        needs[GameInfo.Technologies[node.TechType].Index] = node.PrereqTechTypes
    end
    local function need(index)
        if seen[index] or techs:HasTech(index) then return end
        seen[index] = true
        if not techs:IsTechRevealed(index) then hidden = true return end
        list[#list+1] = index
        for _, prereq in ipairs(needs[index] or {}) do need(GameInfo.Technologies[prereq].Index) end
    end
    for _, name in ipairs({"TECH_SMART_MATERIALS", "TECH_OFFWORLD_MISSION"}) do
        local info = GameInfo.Technologies[name]
        if info and not techs:HasTech(info.Index) then need(info.Index) break end
    end
    if hidden then
        local visible = {}
        for row in GameInfo.Technologies() do
            if row.EraType == "ERA_INFORMATION" then
                need(row.Index)
            elseif row.EraType == "ERA_FUTURE" and not row.Repeatable
                and techs:IsTechRevealed(row.Index) and not techs:HasTech(row.Index) then
                visible[#visible+1] = row.Index
            end
        end
        return list, visible
    end
    return list
end
-- Whether the civic chooser offers a civic to this rival now (CivicsChooser.lua:68).
local function civicOpen(id, index)
    return Players[id]:GetCulture():CanProgress(index)
end
-- Whether its present government is one of the last two tiers.
local function modern(id)
    local row = GameInfo.Governments[Players[id]:GetCulture():GetCurrentGovernment()]
    return row ~= nil and (row.Tier == "Tier3" or row.Tier == "Tier4")
end
-- Price only choices on the rival's own screen (Base/Assets/UI/Choosers/
-- CivicsChooser.lua:68 and Base/Assets/UI/Screens/CivicsTree.lua:1276-1289).
-- Wait out free changes between early governments. A rival with Oligarchy
-- still to try can take it even on the turn Monarchy becomes available,
-- then going back would mean Anarchy (GovernmentScreen.lua:859-930).
local function shortGovernment(id, now)
    local culture = Players[id]:GetCulture()
    local current = culture:GetCurrentGovernment()
    if governmentTier(GameInfo.Governments[current]) ~= 1 then return end
    local ideology = GameInfo.Civics.CIVIC_IDEOLOGY
    if now == ideology.Index or civicOpen(id, ideology.Index) then return end
    local best, turns
    for row in GameInfo.Governments() do
        local tier = governmentTier(row)
        if tier == 1 and row.Index ~= current and read(culture, "GetAnarchyTurns", 0, row.Index) == 0 then
            return
        elseif tier == 2 and row.PrereqCivic then
            local info = GameInfo.Civics[row.PrereqCivic]
            if info then
                local i = info.Index
                if now == i or culture:HasCivic(i) then return end
                if civicOpen(id, i) then
                    local cost = read(culture, "GetTurnsToProgressCivic", nil, i)
                    if type(cost) == "number" and cost >= 1 and cost <= 3
                        and (not best or cost < turns or cost == turns and i < best) then
                        best, turns = i, cost
                    end
                end
            end
        end
    end
    return best
end
-- The war one rival may declare on another player now, by the check behind the
-- buttons of the diplomacy screen (DiplomacyStatementSupport.lua:167). The ones
-- that cost least in the eyes of the world come first.
local function wars(id, target)
    local diplo = Players[id]:GetDiplomacy()
    for _, kind in ipairs({"GOLDEN_AGE_WAR", "HOLY_WAR", "WAR_OF_RETRIBUTION", "IDEOLOGICAL_WAR", "TERRITORIAL_WAR",
        "FORMAL_WAR", "SURPRISE_WAR"}) do
        local ok, can = pcall(diplo.IsDiplomaticActionValid, diplo, "DIPLOACTION_DECLARE_" .. kind, target, true)
        if ok and can == true then return kind end
    end
end
if ExposedMembers then
    ExposedMembers.CivvisRivalsWars = wars
    ExposedMembers.CivvisRivalsObserve = observe
    ExposedMembers.CivvisRivalsBeyond = beyond
    ExposedMembers.CivvisRivalsCivicOpen, ExposedMembers.CivvisRivalsModern = civicOpen, modern
    ExposedMembers.CivvisRivalsShortGovernment = shortGovernment
    ExposedMembers.CivvisRivalsCards = chooseCards
    ExposedMembers.CivvisRivalsCities = directCities
    ExposedMembers.CivvisRivalsWarnings = warnings
end

local books = {
    {"HolyRoller", "Religion", "Rush a Prophet, establish a second Holy Site, then send Apostles.",
        "Protect your Holy Sites. Keep Faith in reserve so you can defend your majority when the next wave arrives."},
    {"TouristTrap", "Culture", "Develop a four-city core, fill theaters, then race to Flight and Computers.",
        "Build up domestic tourists with Culture. Compete for Great Writers early and watch your open borders."},
    {"MoonshotMaven", "Science", "Prioritize the first Campus and fund a manufacturing base for space projects.",
        "Train spies before Rocketry. Watch the science rankings for a launch and disrupt the leading Spaceport."},
    {"SwingVote", "Diplomacy", "Court city-states, bank Favor and build a Harbor for the Statue of Liberty.",
        "Check the diplomatic standings before voting. The Statue of Liberty is worth four points in Gathering Storm."},
    {"SiegeTheDay", "Domination", "Gather a field army before pressing for capitals. Bring air power into late wars.",
        "Scout the approaches to your capital. Protect ranged units behind walls and deny the attacker a safe base for aircraft."},
}
local names = {
    FOUND = "Race for a Prophet", TEMPLE = "Establish Holy Sites", SPREAD = "Send Apostles",
    STAGE = "Build theaters", TOUR = "Convert culture to tourism", CAMPUS = "Develop Campuses",
    INDUSTRY = "Build industry", LAUNCH = "Launch space projects", ENVOYS = "Court city-states",
    PORT = "Build a Spaceport", RESEARCH = "Research the next launch", LASER = "Accelerate the expedition",
    CONGRESS = "Compete in Congress", STATUE = "Pursue the Statue of Liberty",
    MUSTER = "Assemble an army", SIEGE = "Press for capitals", AIR = "Build an air force",
    SCORE = "Build for score", EXPAND = "Settle", GUARD = "Defend cities", TRADE = "Fill trade routes",
    SCREEN = "Reinforce defenses",
    CREDIT = "Restore income", FLEET = "Protect the coast", DENY_SPACE = "Train spies",
    DENY_FAITH = "Resist conversion", DENY_TOUR = "Defend culture", DENY_VOTE = "Contest the vote",
}

-- The report explains the latest priority using the same conditions that
-- activated it. No fresh inspection of rival cities or hidden map tiles.
local reasons = {
    FOUND = "A religion is still within reach. Prophet points come first.",
    TEMPLE = "Develop Holy Sites to establish a religion and train Apostles.",
    SPREAD = "The faith network is ready to send religious units abroad.",
    STAGE = "Build a cultural core before investing in tourism.",
    TOUR = "Theaters are in place. Museums and tourism technologies take priority.",
    CAMPUS = "Invest in Campuses and libraries before funding industry.",
    INDUSTRY = "A research base is ready. Production is the next bottleneck.",
    PORT = "Rocketry is ready. Build or restore a working Spaceport.",
    RESEARCH = "The next step in the space race needs a technology. Increase science output.",
    LAUNCH = "A Spaceport is ready. Prioritize launch projects over new wonders.",
    LASER = "The expedition is in flight. Laser projects can speed its arrival.",
    ENVOYS = "Build influence with city-states before the first votes.",
    CONGRESS = "Diplomatic Favor and victory points are now the priority.",
    STATUE = "A coastal city could claim four points from the Statue of Liberty.",
    MUSTER = "Prepare a field army before committing to a siege.",
    SIEGE = "The army has a capture unit and a reason to press the attack.",
    AIR = "Air power can break the defenses of a distant capital.",
    SCORE = "No specialist path is available. Build a balanced empire.",
    EXPAND = "The opening needs more cities or a scout has found land that could pay for a settler.",
    GUARD = "The main plan is on hold while the empire responds to a military threat.",
    SCREEN = "Support the main plan with ranged defenders and city walls.",
    CREDIT = "At this rate the treasury could run dry within five turns.",
    TRADE = "An unused trade route can fund the main plan.",
    FLEET = "The empire is at war and at least half its cities are on the coast.",
    DENY_SPACE = "A rival has reached the Moon or gone farther. Spies can slow the space race.",
    DENY_FAITH = "At least one in six cities follows a rival religion.",
    DENY_VOTE = "A rival this empire has met is within eight points of diplomatic victory.",
    DENY_TOUR = "A rival is drawing visitors close to the known tourism target. Culture raises the bar.",
}

local pages, index = {}, 1
local clockRows = {}
local labels = {holy="Religion", tourist="Culture", moonshot="Science", swing="Diplomacy", siege="Domination"}

-- Loading a report or restoring old history does not prove that the active
-- player AI is evaluating our lists. Only a true strategy callback counts.
local lineups = {mixed="Mixed AI Strategies", split="CIVVIS + Firaxis", strong="Strongest", jack="JackOfAllTrades"}
for i, key in ipairs(lanes) do lineups[key] = books[i][1] end
-- Only the opponents CIVVIS plays count here. A person can also be
-- playing with AI bonuses, and a split opponent can be on another level.
local bonusNames = {"Settler", "Chieftain", "Warlord", "Prince", "King",
    "Emperor", "Immortal", "Deity", "Deity+1", "Deity+2"}
local function bonusTip(n)
    local who = lineup == "split" and "CIVVIS opponents only. Firaxis opponents keep their own difficulty."
        or "CIVVIS opponents. Choose a level in Advanced Setup under CIVVIS bonuses."
    if n < 4 then return who .. "[NEWLINE]No extra yields, unit XP, Combat Strength or starting units." end
    local steps = n - 4
    local tip = who .. "[NEWLINE]+" .. (8 * (steps + 1)) .. "% Science, Culture and Faith"
        .. "[NEWLINE]+" .. (20 * (steps + 1)) .. "% Production and Gold"
        .. "[NEWLINE]+" .. (10 * (steps + 1)) .. "% unit XP"
    if GameConfiguration.GetValue("RULESET") == "RULESET_STANDARD" then
        tip = tip .. "[NEWLINE]Technology boosts  " .. (steps + 1) .. "    Civic boosts  " .. (steps + 1)
    end
    if steps == 0 then return tip .. "[NEWLINE]No extra units or Combat Strength." end
    return tip .. "[NEWLINE]+" .. steps .. " Combat Strength"
        .. "[NEWLINE]Extra Warriors  " .. steps .. "    Builders  " .. math.floor((steps + 1) / 2)
        .. "    Settlers  " .. math.floor(steps / 2)
        .. "[NEWLINE]Builders and Settlers arrive as cities are founded."
end

local function showBonuses()
    local picked = GameConfiguration.GetValue("CIVVIS_BONUSES")
    local requested = type(picked) == "string" and tonumber((picked:match("^ai(%d+)$") or picked:match("^lv(%d+)$")))
    local seen, missing, mixed, waiting
    for _, player in ipairs(PlayerManager.GetAliveMajors()) do
        local id = player:GetID()
        if id ~= Game.GetLocalPlayer() and civvisSeat(id) then
            local n = tonumber((read(player, "GetProperty", nil, "CivvisHandicapDifficulty")))
            if not n then
                local steps = tonumber((read(player, "GetProperty", nil, "CivvisHandicapLevel")))
                if steps then n = steps + 4 end
            end
            if n and bonusNames[n] then
                if seen and n ~= seen then mixed = true end
                seen = n
                if (tonumber(read(player, "GetProperty", 0, "CivvisHandicapOpeningWarriors")) or 0) > 0
                    or read(player, "GetProperty", nil, "CivvisHandicapWaitingCities") then
                    waiting = true
                end
            else
                missing = true
            end
        end
    end
    local label, tip = "", ""
    if mixed or (requested and seen and missing) then
        label = "Mixed AI bonuses"
        tip = "The CIVVIS opponents in this save do not all have the same bonuses."
    elseif seen then
        label, tip = "AI   /   Lv " .. seen .. " (" .. bonusNames[seen] .. ")", bonusTip(seen)
    elseif requested and missing then
        label = "AI level unconfirmed"
        tip = "No override was confirmed. Start a new Ancient Era game with CIVVIS AI fix as the only AI overhaul."
    end
    if waiting then
        label = (mixed or (requested and missing)) and "AI units pending" or ("Lv " .. seen .. " / Units pending")
        tip = "An opponent needs room for a bonus unit. Placement will retry each turn.[NEWLINE]" .. tip
    end
    Controls.Bonuses:SetText(label)
    Controls.Bonuses:SetToolTipString(tip)
    Controls.Title:SetTruncateWidth(label == "" and 475 or 292)
end

local function connection()
    local badge = Controls.Connection
    local status = ExposedMembers and ExposedMembers.CivvisRivalsStatus
    local ok, mode, answered, failed
    if status then ok, mode, answered, failed = pcall(status) end
    mode = mode or lineup
    local label = lineups[mode] or lineups.mixed
    local prefix = label .. "   /   "
    -- An app-controlled seat can be marked human during its turn. Its roster
    -- survives closing the app, but the list left to AI fix does not.
    local seats = ExposedMembers and ExposedMembers.CivvisSoloSeats
    local rest = ExposedMembers and ExposedMembers.CivvisAiFixRest
    local solo = type(seats) == "table" and type(rest) == "string" and not GameConfiguration.IsAnyMultiplayer()
    local computer, app = false, false
    for _, player in ipairs(PlayerManager.GetAliveMajors()) do
        if eligible(player) then computer = true break end
        local id = player:GetID()
        if solo and seats[id] == true and id ~= Game.GetLocalPlayer() and inLineup(player)
            and not string.find(rest, "," .. id .. ",", 1, true) then app = true end
    end
    if not computer and app then
        badge:SetText(label .. " / CIVVIS app")
        badge:SetToolTipString("The app plays your CIVVIS rivals. If you close it, AI fix chooses their strategies and Civ VI makes their moves.")
        return
    elseif not computer and mode == "split" then
        badge:SetText("No CIVVIS opponents")
        badge:SetToolTipString("No remaining computer opponent is using CIVVIS strategies.")
        return
    elseif not computer then
        badge:SetText("No computer opponents")
        badge:SetToolTipString("In a new game, set each rival slot to Computer. AI fix leaves every Human slot alone.")
        return
    end
    if not ok then
        badge:SetText(prefix .. "Unconfirmed")
        badge:SetToolTipString("AI fix cannot check the game script. Check Additional Content and start a new game with a computer opponent.")
    elseif failed and (not answered or failed >= answered) then
        badge:SetText(prefix .. "Check setup")
        badge:SetToolTipString("The planner had an error. Try a new game with AI fix as the only AI overhaul.")
    elseif answered then
        badge:SetText(prefix .. "Connected")
        local tip = "Civ VI requested a strategy and AI fix answered on turn " .. answered .. ". Civ VI chooses the moves."
        if victories[mode] and not enabledVictories()[mode] then
            tip = tip .. " " .. labels[mode] .. " victory is disabled, so rivals will adapt."
        end
        badge:SetToolTipString(tip)
    else
        badge:SetText(prefix .. "Waiting")
        badge:SetToolTipString("Play a turn with a computer opponent, then reopen this report. If it still says Waiting, check for conflicting AI mods.")
    end
end

-- The bar spans the middle half of simulator wins of this type. Each tick
-- marks the current game turn. Never put a two-game sample on a chart.
local function drawClock()
    local enabled = enabledVictories()
    local duel = duelTable()
    local sample, only = reference(duel, enabled)
    local bands = windows[sample]
    local speed = GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()]
    local factor = (speed and speed.CostMultiplier or 100) / 50
    local turn = Game.GetCurrentGameTurn() - GameConfiguration.GetStartTurn() + 1
    local function x(t) return math.floor(240 * math.min(1, math.max(0, t / 250))) end
    for i, key in ipairs(lanes) do
        if not clockRows[i] then
            clockRows[i] = {}
            ContextPtr:BuildInstanceForControl("RivalClockRow", clockRows[i], Controls.ClockRows)
        end
        local row = clockRows[i]
        local band = enabled[key] and bands[key]
        row.Victory:SetText(labels[key])
        row.Band:SetHide(not band)
        row.Now:SetOffsetX(103 + x(turn / factor))
        if band then
            row.Band:SetOffsetX(103 + x(band.early))
            row.Band:SetSizeX(math.max(2, x(band.late) - x(band.early)))
            row.Range:SetText("T" .. math.floor(band.early * factor + 0.5) .. " - " .. math.floor(band.late * factor + 0.5))
            row.Row:SetToolTipString(band.games .. " simulated wins. Shaded range covers the middle 50% at your game speed.")
        else
            row.Range:SetText(enabled[key] and "Too few wins" or "Disabled")
            row.Row:SetToolTipString("")
        end
    end
    Controls.ClockRows:CalculateSize()
    local setup = duel and "Pangaea duel" or "6-player Continents"
    if only then setup = setup .. "   /   " .. labels[only] .. " only" end
    Controls.Status:SetText(setup .. "   /   CIVVIS simulations")
    Controls.Caption:SetText("Middle 50% of wins    /    Gold marks turn " .. turn .. " at your speed")
end

local function collect()
    pages = {}
    local open = GameConfiguration.GetValue("CIVVIS_OPEN_BOOK")
    local id = Game.GetLocalPlayer()
    local player = Players[id]
    if player and player:IsHuman() and (open == true or open == 1) then
        local diplo = player:GetDiplomacy()
        for _, other in ipairs(PlayerManager.GetAliveMajors()) do
            local rival = other:GetID()
            if eligible(other) and diplo:HasMet(rival) then
                local history = other:GetProperty("CivvisRivalsHistory1") or ""
                local events, why = {}, nil
                for turn, job, support in history:gmatch("(%d+):([A-Z_]+)/([A-Z_%-]+)") do
                    local title = names[job]
                    if title and #events < 3 then
                        why = why or reasons[support] or reasons[job]
                        local line = "T" .. turn .. "    "
                        if support == "GUARD" then
                            line = line .. names.GUARD
                        else
                            line = line .. title
                            if names[support] then line = line .. "  /  " .. names[support] end
                        end
                        events[#events+1] = line
                    end
                end
                if #events > 0 then
                    local cfg = PlayerConfigurations[rival]
                    pages[#pages+1] = {Locale.Lookup(cfg:GetCivilizationDescription()),
                        Locale.Lookup(cfg:GetLeaderName()), why or events[1],
                        table.concat(events, "[NEWLINE]"), true}
                end
            end
        end
    end
    pages[#pages+1] = {"Victory pace", clock=true}
    for _, book in ipairs(books) do pages[#pages+1] = book end
end

local function display(direction)
    showBonuses()
    index = 1 + ((index - 1 + direction) % #pages)
    local page = pages[index]
    Controls.Title:SetText(page[1])
    Controls.Title:SetToolTipString(page[1])
    Controls.Page:SetText(index .. "  /  " .. #pages)
    Controls.Guide:SetHide(page.clock == true)
    Controls.Summary:SetHide(page.clock == true)
    Controls.ClockRows:SetHide(not page.clock)
    if page.clock then drawClock() return end
    Controls.Status:SetText(page[2])
    Controls.Summary:SetText(page[3])
    Controls.HistoryLabel:SetText(page[5] and "RECENT DECISIONS" or "COUNTERPLAY")
    Controls.History:SetText(page[4])
    Controls.Caption:SetText(page[5] and "Priorities can change before an order is carried out."
        or "Playbook guide   /   Create Game   /   Choose AI")
end

local function close()
    Controls.Report:SetHide(true)
    ContextPtr:SetHide(true)
    pages, index = {}, 1
end

local function open()
    LuaEvents.PartialScreenHooks_CloseReportsList()
    connection()
    collect()
    index = 1
    display(0)
    Controls.Report:SetHide(false)
    -- InGame.lua loads UI add-ins hidden. Only the button moved into Reports.
    ContextPtr:SetHide(false)
end

local function attach()
    if not Controls.RivalsButton:IsHidden() then return end
    local stack = ContextPtr:LookUpControl("/InGame/ReportsList/GlobalReportsStack")
    if stack then
        Controls.RivalsButton:ChangeParent(stack)
        Controls.RivalsButton:SetHide(false)
        stack:CalculateSize()
    end
end

Controls.RivalsButton:RegisterCallback(Mouse.eLClick, open)
Controls.Close:RegisterCallback(Mouse.eLClick, close)
Controls.Next:RegisterCallback(Mouse.eLClick, function() display(1) end)
Controls.Previous:RegisterCallback(Mouse.eLClick, function() display(-1) end)
ContextPtr:SetInputHandler(function(input)
    if not Controls.Report:IsHidden() and input:GetMessageType() == KeyEvents.KeyUp
        and input:GetKey() == Keys.VK_ESCAPE then
        close()
        return true
    end
    return false
end, true)
Events.LoadGameViewStateDone.Add(attach)
Events.LocalPlayerChanged.Add(close)
Events.LocalPlayerTurnEnd.Add(close)
LuaEvents.PartialScreenHooks_OpenReportsList.Add(attach)
LuaEvents.PartialScreenHooks_CloseAllExcept.Add(close)
attach()
