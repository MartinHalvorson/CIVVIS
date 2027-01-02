-- A new Reports button, no replacement of a stock UI script. This context
-- also exposes the current seat's own measurements to its gameplay callback.
if not civvisGame or not localGame then
    if ExposedMembers then
        ExposedMembers.CivvisRivalsObserve = nil
        ExposedMembers.CivvisRivalsSwaps = nil
        ExposedMembers.CivvisRivalsBeyond = nil
        ExposedMembers.CivvisRivalsCivicOpen, ExposedMembers.CivvisRivalsModern = nil, nil
        ExposedMembers.CivvisRivalsWars, ExposedMembers.CivvisRivalsOriginal = nil, nil
        ExposedMembers.CivvisRivalsGovernments, ExposedMembers.CivvisRivalsGovernors = nil, nil
        ExposedMembers.CivvisRivalsCards = nil
        ExposedMembers.CivvisRivalsCities = nil
        ExposedMembers.CivvisRivalsEarning = nil
        ExposedMembers.CivvisRivalsCrew = nil
        ExposedMembers.CivvisRivalsSettle = nil
        ExposedMembers.CivvisRivalsWarnings = nil
        ExposedMembers.CivvisRivalsDeal = nil
        ExposedMembers.CivvisRivalsQuickDeal = nil
    end
    if not civvisGame then return end
end

-- A save can be loaded from inside a game. Should LuaEvents outlast that, one listener there holds this whole context.
-- So they go at shutdown, those of PlayerElo.lua too, which is the end of this script.
local leaving = {}
local function hear(event, f)
    event.Add(f)
    leaving[#leaving + 1] = function() event.Remove(f) end
end
if ContextPtr.SetShutdown then
    ContextPtr:SetShutdown(function()
        for _, leave in ipairs(leaving) do pcall(leave) end
    end)
end

-- The technologies a rival still needs past Mars, as far as the tree shows them
-- to that rival (TechTree.lua:1248, :1423). If the path is hidden, also
-- return the visible, unfinished Future Era choices separately from the
-- Information Era branches. Only plain indexes cross into gameplay.
-- Where to look for what is still hidden. A technology of the Future Era shows itself once one of its prerequisites is
-- known. On all 47 maps we looked at, the game had drawn it alike: six technologies in two columns, the first behind
-- Nanotechnology, Robotics and Nuclear Fusion, the second behind the first, and Offworld Mission behind the second.
-- Stealth Technology and Telecommunications led nowhere. What is shown on the way comes first, then the shortest
-- of the places that can uncover the rest: the answer is a list of groups in that order. `needs` gives a technology's
-- prerequisites, and only a shown one is asked for them.
local function search(has, needs, sure, visible, ship)
    local first, second = {}, {}
    for _, index in ipairs(visible) do
        local column = first
        for _, prereq in ipairs(needs[index] or {}) do
            local row = GameInfo.Technologies[prereq]
            if row and row.EraType == "ERA_FUTURE" then column = second end
        end
        column[#column+1] = index
    end
    local function branch(name)
        local found, seen = {}, {}
        local function need(index)
            if seen[index] or has(index) then return end
            seen[index], found[#found+1] = true, index
            for _, prereq in ipairs(needs[index] or {}) do
                local row = GameInfo.Technologies[prereq]
                if row then need(row.Index) end
            end
        end
        local root = GameInfo.Technologies[name]
        if root then need(root.Index) end
        return found
    end
    local fusion, robotics = branch("TECH_NUCLEAR_FUSION"), branch("TECH_ROBOTICS")
    return ship and {sure, first, fusion, robotics, second} or {sure, second, first, fusion, robotics}
end

-- The interface hears of a technology finished this turn only on the next one. `known` is what the game script sees
-- already: without it a turn's Science went to whatever Civ VI's AI had picked meanwhile.
local function beyond(id, known)
    local techs, needs, list, seen, hidden = Players[id]:GetTechs(), {}, {}, {}, false
    -- The live tree names a technology by its hash, the player's calls by its index.
    for _, node in ipairs(Game.GetTechs():GetActiveTechNodes()) do
        local row = GameInfo.Technologies[node.TechType]
        if row then needs[row.Index] = node.PrereqTechTypes end
    end
    local function has(index) return known and known[index] or techs:HasTech(index) end
    local function shown(index)
        if techs:IsTechRevealed(index) then return true end
        for _, prereq in ipairs(needs[index] or {}) do
            local row = GameInfo.Technologies[prereq]
            if row and known and known[row.Index] then return true end
        end
        return false
    end
    local function need(index)
        if seen[index] or has(index) then return end
        seen[index] = true
        if not shown(index) then hidden = true return end
        list[#list+1] = index
        for _, prereq in ipairs(needs[index] or {}) do
            local row = GameInfo.Technologies[prereq]
            if row then need(row.Index) end
        end
    end
    for _, name in ipairs({"TECH_SMART_MATERIALS", "TECH_OFFWORLD_MISSION"}) do
        local info = GameInfo.Technologies[name]
        if info and not has(info.Index) then need(info.Index) break end
    end
    if hidden then
        local visible, sure = {}, {}
        for place, index in ipairs(list) do sure[place] = index end
        for row in GameInfo.Technologies() do
            if row.EraType == "ERA_INFORMATION" then
                need(row.Index)
            elseif row.EraType == "ERA_FUTURE" and not row.Repeatable
                and shown(row.Index) and not has(row.Index) then
                visible[#visible+1] = row.Index
            end
        end
        local smart = GameInfo.Technologies.TECH_SMART_MATERIALS
        return list, visible, search(has, needs, sure, visible, smart ~= nil and not has(smart.Index))
    end
    return list
end
-- Whether the civic chooser offers a civic to this rival now (CivicsChooser.lua:68).
local function civicOpen(id, index)
    return Players[id]:GetCulture():CanProgress(index)
end
-- Whether its present government is Tier 3 or higher (including modded tiers above Tier 4).
local function modern(id)
    local row = GameInfo.Governments[Players[id]:GetCulture():GetCurrentGovernment()]
    local tier = row and row.Tier and tonumber(tostring(row.Tier):match("(%d+)$"))
    return tier ~= nil and tier >= 3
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
if localGame and ExposedMembers then
    ExposedMembers.CivvisRivalsWars = wars
    ExposedMembers.CivvisRivalsOriginal = function(owner, city)
        city = CityManager.GetCity(owner, city)
        return city ~= nil and city:IsOriginalCapital()
    end
    ExposedMembers.CivvisRivalsObserve = function(id, religion)
        local s = observe(id, religion)
        if not s then return nil end
        s.places = openPlaces(Players[id], 3)
        return s
    end
    ExposedMembers.CivvisRivalsSwaps = swapLuxuries
    ExposedMembers.CivvisRivalsBeyond = beyond
    ExposedMembers.CivvisRivalsCivicOpen, ExposedMembers.CivvisRivalsModern = civicOpen, modern
    ExposedMembers.CivvisRivalsCards = chooseCards
    ExposedMembers.CivvisRivalsCities = directCities
    ExposedMembers.CivvisRivalsEarning = boostsUnderWay
    ExposedMembers.CivvisRivalsCrew = crewOrders
    ExposedMembers.CivvisRivalsSettle = settleOrders
    ExposedMembers.CivvisRivalsWarnings = warnings
    ExposedMembers.CivvisRivalsDeal = answerDeal
    ExposedMembers.CivvisRivalsQuickDeal = quickDeal
    -- Civ VI keeps ExposedMembers from one game to the next, and a second game of the same session runs its game script
    -- before its interface. What this context lends goes when the context does: until the new one has loaded, a rival
    -- looks at the board from the game script and never through the interface of a game that is over.
    do
        local lent = {}
        for _, name in ipairs({"Wars", "Original", "Observe", "Swaps", "Beyond", "CivicOpen", "Modern", "Cards", "Cities",
            "Earning", "Crew", "Settle", "Warnings", "Deal", "QuickDeal", "Governments", "Governors"}) do
            lent["CivvisRivals" .. name] = ExposedMembers["CivvisRivals" .. name]
        end
        leaving[#leaving + 1] = function()
            for name, mine in pairs(lent) do
                if ExposedMembers[name] == mine then ExposedMembers[name] = nil end
            end
        end
    end
end

local books = {
    {"LeapOfFaith", "Religion", "Rush a Prophet, establish a second Holy Site, then send Apostles.",
        "Protect your Holy Sites. Keep Faith in reserve so you can defend your majority when the next wave arrives.",
        tip="LeapOfFaith (formerly HolyRoller) - Religion specialist playbook.[NEWLINE]Pick this strategy in Create Game under Choose AI."},
    {"CultureShock", "Culture", "Develop a four-city core, fill theaters, then race to Flight and Computers.",
        "Build up domestic tourists with Culture. Compete for Great Writers early and watch your open borders.",
        tip="CultureShock (formerly TouristTrap) - Culture and Tourism specialist playbook.[NEWLINE]Pick this strategy in Create Game under Choose AI."},
    {"MoonshotFactory", "Science", "Prioritize the first Campus and fund a manufacturing base for space projects.",
        "Train spies before Rocketry. Watch the science rankings for a launch and disrupt the leading Spaceport.",
        tip="MoonshotFactory (formerly MoonshotMaven) - Science and Space Race specialist playbook.[NEWLINE]Pick this strategy in Create Game under Choose AI."},
    {"SwingVote", "Diplomacy", "Court city-states, bank Favor and build a Harbor for the Statue of Liberty.",
        "Check the diplomatic standings before voting. The Statue of Liberty is worth four points in Gathering Storm.",
        tip="SwingVote - Diplomacy and World Congress specialist playbook.[NEWLINE]Pick this strategy in Create Game under Choose AI."},
    {"SiegeTheDay", "Domination", "Gather a field army before pressing for capitals. Bring air power into late wars.",
        "Scout the approaches to your capital. Protect ranged units behind walls and deny the attacker a safe base for aircraft.",
        tip="SiegeTheDay - Domination and late-game air power playbook.[NEWLINE]Pick this strategy in Create Game under Choose AI."},
    {"JackOfAllTrades", "Balanced", "Expand steadily, play to the map and civ strengths, then pivot to the most open victory.",
        "Watch which districts it stacks first to spot its pivot early. Keep pace in cities and Science.",
        tip="JackOfAllTrades - Balanced adaptive playbook that pivots to the most open victory.[NEWLINE]Pick this strategy in Create Game under Choose AI."},
    {"ForwardSettle", "Expansion", "Same adaptive planner as JackOfAllTrades; founds new cities wherever another city pays back its cost.",
        "Match its city count early, watch which districts it stacks to spot its pivot, and keep pace in Science.",
        tip="ForwardSettle - Adaptive expansion playbook that founds new cities wherever they pay back their cost.[NEWLINE]Pick this strategy in Create Game under Choose AI."},
    {"RunUpTheScore", "Score", "Earn points from wonders and districts, then turn to Science or another open victory.",
        "Contest early wonders and watch for Spaceports. When only Score can win, protect your border cities.",
        tip="RunUpTheScore - Score specialist playbook.[NEWLINE]Pick this strategy in Create Game under Choose AI."},
    {"HammerTime", "Industry", "Build an Industrial Zone core first, then use high Production to rush an open victory.",
        "Contest Great Engineers and keep your Production up. Pillage Industrial Zones if war breaks out.",
        tip="HammerTime (formerly ProdMaxxer) - Industry-first playbook that builds Production early to rush an open victory.[NEWLINE]Pick this strategy in Create Game under Choose AI."},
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
    INDUSTRY = "Build Industrial Zones, Workshops and Factories to raise production.",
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
    DENY_SPACE = "Another leader has reached the Moon or gone farther. Spies can slow the space race.",
    DENY_FAITH = "At least one in six cities follows an opposing religion.",
    DENY_VOTE = "A leader this empire has met is within eight points of diplomatic victory.",
    DENY_TOUR = "Another leader is drawing visitors close to the known tourism target. Culture raises the bar.",
}

local pages, index = {}, 1
local clockRows = {}
local labels = {holy="Religion", tourist="Culture", moonshot="Science", swing="Diplomacy", siege="Domination"}

-- Loading a report or restoring old history does not prove that the active
-- player AI is evaluating our lists. Only a true strategy callback counts.
local lineups = {site="civvis.ai lineup", mixed="Mixed AI Strategies", split="CIVVIS + Firaxis", strong="Strongest",
    jack="JackOfAllTrades", forward="ForwardSettle", foundry="HammerTime", tally="RunUpTheScore"}
for i, key in ipairs(lanes) do lineups[key] = books[i][1] end
-- Only the opponents CIVVIS plays count here. A person can also be
-- playing with AI bonuses, and a split opponent can be on another level.
local bonusNames = {"Settler", "Chieftain", "Warlord", "Prince", "King",
    "Emperor", "Immortal", "Deity", "Deity+1", "Deity+2"}
local function bonusTip(n, fair)
    local who = lineup == "split" and "CIVVIS opponents only (Firaxis opponents keep their own difficulty)."
        or "CIVVIS opponents. Change AI handicaps independently in Advanced Setup under CIVVIS bonuses."
    if n < 4 or fair then return who .. "[NEWLINE]No extra yields, unit XP, Combat Strength or starting units. No free technology or civic progress." end
    local steps = n - 4
    local tip = who .. "[NEWLINE]+" .. (8 * (steps + 1)) .. "% Science, Culture and Faith"
        .. "[NEWLINE]+" .. (20 * (steps + 1)) .. "% Production and Gold"
        .. "[NEWLINE]+" .. (10 * (steps + 1)) .. "% unit XP"
    if GameConfiguration.GetValue("RULESET") == "RULESET_STANDARD" then
        tip = tip .. "[NEWLINE]Technology boosts  " .. (steps + 1) .. "    Civic boosts  " .. (steps + 1)
    end
    if steps == 0 then return tip .. "[NEWLINE]No extra units or Combat Strength." end
    local era = GameConfiguration.GetStartEra and GameInfo.Eras[GameConfiguration.GetStartEra()]
    local units = era and era.EraType ~= "ERA_ANCIENT" and "military units" or "Warriors"
    return tip .. "[NEWLINE]+" .. steps .. " Combat Strength"
        .. "[NEWLINE]Extra " .. units .. "  " .. steps .. "    Builders  " .. math.floor((steps + 1) / 2)
        .. "    Settlers  " .. math.floor(steps / 2)
        .. "[NEWLINE]Builders and Settlers arrive as cities are founded."
end

local function showBonuses()
    local picked = GameConfiguration.GetValue("CIVVIS_BONUSES")
    local requested = picked == "fair4" and 4 or type(picked) == "string" and tonumber((picked:match("^ai(%d+)$") or picked:match("^lv(%d+)$")))
    local seen, fair, missing, mixed, waiting
    for _, player in ipairs(PlayerManager.GetAliveMajors()) do
        local id = player:GetID()
        if id ~= Game.GetLocalPlayer() and civvisSeat(id) then
            local n = tonumber((read(player, "GetProperty", nil, "CivvisHandicapDifficulty")))
            local steps = tonumber((read(player, "GetProperty", nil, "CivvisHandicapLevel")))
            if not n and steps then n = steps + 4 end
            if n and bonusNames[n] then
                local unpaid = n == 4 and steps == nil
                if seen and (n ~= seen or fair ~= unpaid) then mixed = true end
                seen, fair = n, unpaid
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
        if fair then label = "Lv 4 / No bonuses"
        elseif seen == 4 then label = "Prince / Firaxis bonuses"
        else label = "AI   /   Lv " .. seen .. " (" .. bonusNames[seen] .. ")" end
        tip = bonusTip(seen, fair)
    elseif requested and missing then
        label = "AI level unconfirmed"
        tip = "No override was confirmed. Start a new game with CIVVIS AI fix as the only AI overhaul."
    end
    if waiting then
        label = (mixed or (requested and missing)) and "AI units pending" or ("Lv " .. seen .. " / Units pending")
        tip = "An opponent needs room for a bonus unit. Placement will retry each turn.[NEWLINE]" .. tip
    end
    Controls.Bonuses:SetText(label)
    Controls.Bonuses:SetToolTipString(tip)
    Controls.Title:SetTruncateWidth(label == "" and 475 or 292)
end

-- Report the controller's own acknowledgements. A loaded script alone
-- cannot confirm the game has received orders. Show only the operating
-- mode and a safe failure message, never a seat, plan, map or order.
local function tacticsTip()
    local mode = ExposedMembers.CivvisRivalsTactics
    if type(mode) ~= "table" or type(mode.competition) ~= "boolean" then return "" end
    local rules = mode.competition
        and "CIVVIS competition tactics are on (competitive economic and military rules; opponents keep their victory goals)."
        or "CIVVIS competition tactics are off. Opponents use their named strategies from civvis.ai."
    return "[NEWLINE]" .. rules .. (mode.quick and " Faster CIVVIS turns is on for quicker AI turns." or "")
end

local function engineStatus()
    local state = ExposedMembers and ExposedMembers.CivvisRivalsEngine
    if not state or GameConfiguration.IsAnyMultiplayer() then return end
    if state == "ready" or state == "active" or state == "missed turn" then
        if type(ExposedMembers.CivvisAiFixRest) ~= "string" then return end
        if state == "missed turn" then
            return "CIVVIS partial", "One CIVVIS opponent turn ran without the built-in engine, so Civ VI used CIVVIS priorities as a fallback."
                .. " It will retry automatically on a later turn; other CIVVIS opponents keep the full engine." .. tacticsTip()
        end
        if state == "ready" then
            return "CIVVIS ready", "The built-in CIVVIS engine is loaded and ready for the first CIVVIS opponent turn. Reopen after turn 1 to confirm CIVVIS active. Normal Civ VI rules; zero hidden cheats." .. tacticsTip()
        end
        return "CIVVIS active", "The built-in CIVVIS engine is actively playing CIVVIS opponents (cities, units, research, and fair deals) under full fog of war. Normal Civ VI rules; zero hidden cheats." .. tacticsTip()
    end
    local reasons = {
        unavailable = "The built-in engine could not load.",
        ["missing seat"] = "An opponent's controller could not load.",
        ["missing plan"] = "An opponent's strategy could not be read.",
        ["time limit"] = "The engine reached the time limit for this turn.",
        ["board limit"] = "The game state exceeded the engine's memory limit.",
        ["invalid decision"] = "The engine could not finish a valid decision."
    }
    local reason = reasons[state] or "The engine could not confirm the current turn."
    return "CIVVIS stopped", reason .. " AI fix still sets priorities and Civ VI chooses moves."
        .. " Reload your save to retry. If this continues, let Steam finish updating and restart Civ VI."
end

local appTip = "The desktop app plays your CIVVIS opponents. It updates separately and can use different tactics."
    .. " Closing it during play leaves moves to Civ VI."
    .. "[NEWLINE]To use the built-in engine, save your game, close the app and reload with CIVVIS AI fix enabled."

local function controlledSeats()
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
    return computer, app
end

local function connection()
    local badge = Controls.Connection
    local status = ExposedMembers and ExposedMembers.CivvisRivalsStatus
    local ok, mode, answered, failed
    if status then ok, mode, answered, failed = pcall(status) end
    mode = mode or lineup
    local label = lineups[mode] or lineups.mixed
    local prefix = label .. "   /   "
    local computer, app = controlledSeats()
    local engine, tip = engineStatus()
    if engine and (computer or app) then
        badge:SetText(engine)
        badge:SetToolTipString(label .. "[NEWLINE]" .. tip)
        return
    end
    if not computer and app then
        badge:SetText(label .. " / CIVVIS app")
        badge:SetToolTipString(appTip)
        return
    elseif not computer and mode == "split" then
        badge:SetText("No CIVVIS opponents")
        badge:SetToolTipString("No remaining computer opponent is using CIVVIS strategies.")
        return
    elseif not computer then
        badge:SetText("No computer opponents")
        badge:SetToolTipString("In a new game, set each opponent slot to Computer. AI fix leaves every Human slot alone.")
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
        local tip = "CIVVIS priority scripts answered on turn " .. answered .. " while Civ VI moves units (full built-in engine runs in Single Player)."
        if victories[mode] and not enabledVictories()[mode] then
            tip = tip .. " " .. labels[mode] .. " victory is disabled, so opponents will adapt."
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
    local speed = GameInfo.GameSpeeds and GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()]
    local mult = speed and tonumber(speed.CostMultiplier)
    local factor = (mult and mult > 0 and mult or 100) / 50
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
            row.Row:SetToolTipString(enabled[key]
                and "Not enough simulated wins of this victory type in this match setup to plot a pace band."
                or (labels[key] .. " victory is disabled in this game."))
        end
    end
    Controls.ClockRows:CalculateSize()
    local setup = duel and "Pangaea duel" or "6-player Continents"
    if only then setup = setup .. "   /   " .. labels[only] .. " only" end
    Controls.Status:SetText(setup .. "   /   CIVVIS simulations")
    Controls.Caption:SetText("Middle 50% of wins    /    Gold marks turn " .. turn .. " at your speed")
end

local elo = {} -- PlayerElo.lua, in the interface only

local function collect()
    pages = {}
    local open = localGame and GameConfiguration.GetValue("CIVVIS_OPEN_BOOK")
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
                        table.concat(events, "[NEWLINE]"), true,
                        tip="Live priority log for this met opponent (enabled by CIVVIS open playbooks in Advanced Setup).[NEWLINE]Shows only priorities that actually fired; never peeks through fog of war."}
                end
            end
        end
    end
    if elo.page then
        local page = elo.page(id)
        if page then pages[#pages+1] = page end
    end
    pages[#pages+1] = {"Victory pace", clock=true,
        tip="Typical finish turns for CIVVIS AI across all five victory paths, scaled to your game speed.[NEWLINE]Each teal bar spans the middle 50% of simulated wins; the gold line marks your current turn."}
    for _, book in ipairs(books) do pages[#pages+1] = book end
end

local function display(direction)
    showBonuses()
    index = 1 + ((index - 1 + direction) % #pages)
    local page = pages[index]
    local function navLabel(p)
        if p.elo then return "Your Elo" end
        if p.clock then return "Victory pace" end
        return p[2] and (p[1] .. " (" .. p[2] .. ")") or p[1]
    end
    Controls.Title:SetText(page[1])
    Controls.Title:SetToolTipString(page.tip or page[1])
    Controls.Page:SetText(index .. "  /  " .. #pages)
    Controls.Previous:SetToolTipString("Previous: " .. navLabel(pages[1 + ((index - 2) % #pages)]))
    Controls.Next:SetToolTipString("Next: " .. navLabel(pages[1 + (index % #pages)]))
    Controls.Guide:SetHide(page.clock == true or page.elo == true)
    Controls.EloTable:SetHide(not page.elo)
    Controls.Summary:SetHide(page.clock == true)
    Controls.ClockRows:SetHide(not page.clock)
    if page.clock then drawClock() return end
    Controls.Status:SetText(page[2])
    Controls.Summary:SetText(page[3])
    if page.elo then elo.draw(page) return end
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
    if LuaEvents.TopPanel_CloseReportsScreen then pcall(LuaEvents.TopPanel_CloseReportsScreen) end
    connection()
    collect()
    index = 1
    display(0)
    Controls.Report:SetHide(false)
    -- InGame.lua loads UI add-ins hidden. Only the button moved into Reports.
    ContextPtr:SetHide(false)
end

local function attach()
    -- Refresh every time the Reports list opens, including after a
    -- previously healthy engine handed the game back to Civ VI.
    local engine, tip = engineStatus()
    if not engine and ExposedMembers and type(ExposedMembers.CivvisAiFixRest) == "string" then
        local computer, app = controlledSeats()
        if app and not computer then engine, tip = "CIVVIS app", appTip end
    end
    Controls.RivalsButton:SetText(engine or "CIVVIS AI fix")
    Controls.RivalsButton:SetToolTipString(tip or "Open CIVVIS AI fix status, offline Your Elo, Victory pace, and all 9 strategy playbooks.")
    if not Controls.RivalsButton:IsHidden() then return end
    local stack = ContextPtr:LookUpControl("/InGame/ReportsList/GlobalReportsStack")
    if stack then
        Controls.RivalsButton:ChangeParent(stack)
        Controls.RivalsButton:SetHide(false)
        stack:CalculateSize()
    end
end

Controls.RivalsButton:RegisterCallback(Mouse.eLClick, open)
Controls.Close:SetToolTipString("Close this report (Esc)")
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
if Events.InputActionTriggered then
    local toggleReports = Input and Input.GetActionId and Input.GetActionId("ToggleReports")
    if toggleReports ~= nil then
        Events.InputActionTriggered.Add(function(actionId)
            if actionId == toggleReports and not Controls.Report:IsHidden() then close() end
        end)
    end
end
hear(LuaEvents.PartialScreenHooks_OpenReportsList, attach)
hear(LuaEvents.PartialScreenHooks_CloseAllExcept, close)
for _, evName in ipairs({
    "TopPanel_OpenReportsScreen",
    "GlobalReportsList_OpenResources",
    "ReportsList_OpenYields",
    "ReportsList_OpenResources",
    "ReportsList_OpenCityStatus",
    "ReportsList_OpenGossip",
    "ReportsList_OpenDeals",
    "ReportsList_OpenUnits",
    "ReportsList_OpenPolicies",
    "ReportsList_OpenMinors",
    "ReportsList_OpenCities2",
}) do
    if LuaEvents[evName] then hear(LuaEvents[evName], close) end
end
attach()
