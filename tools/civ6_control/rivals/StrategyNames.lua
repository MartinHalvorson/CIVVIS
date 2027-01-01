-- Appended to the local report, after PlayerElo.lua. Leave the ribbon
-- completely alone for existing saves and games with the box unchecked.
local showStrategies = GameConfiguration.GetValue("CIVVIS_SHOW_STRATEGIES")
if showStrategies ~= true and showStrategies ~= 1 then return end

local function strategy(player)
    local id = player:GetID()
    local rest = ExposedMembers and ExposedMembers.CivvisAiFixRest
    if appSeat(id) and type(rest) == "string" and not rest:find("," .. id .. ",", 1, true) then
        -- The embedded planner and the app both receive the Workshop deal.
        -- In Mixed, Split and Strongest only specialists have a saved plan.
        if lineup == "mixed" or lineup == "split" or lineup == "strong" then
            local plans = ExposedMembers.CivvisSoloPlans
            if plans then return plans[id] or "jack" end
        elseif ExposedMembers.CivvisRivalsAgent then
            local ok, key = pcall(ExposedMembers.CivvisRivalsAgent, id)
            if ok and key then return key end
        end
    end
    -- Hot Seat and fallback play remember the opening separately from
    -- the current victory target. ForwardSettle shares Jack's opening.
    if lineup == "forward" then return "forward" end
    if lineup == "site" or not lineup then
        local deal = read(Game, "GetProperty", "", "CivvisRivalsSite1")
        local dealt = ("," .. deal .. ","):match("," .. id .. "=(%a+),")
        if dealt then return dealt end
    end
    local memory = read(player, "GetProperty", "", "CivvisRivalsMemory1")
    return memory:match("^(%a+)|") or lineup
end

-- LeaderIcon.lua:184-213. Check the localized title (either alone or as the
-- leading line when a UI mod such as CQUI or Better Leader Icon appends extra
-- intel below it), so unrelated custom tooltips always take precedence.
local function strategyLabel(id, title)
    if type(title) ~= "string" then return end
    local player = Players[id]
    if not player or player:IsHuman() or not inLineup(player) then return end
    local cfg = PlayerConfigurations[id]
    local expected = Locale.Lookup("LOC_DIPLOMACY_DEAL_PLAYER_PANEL_TITLE",
        cfg:GetLeaderName(), cfg:GetCivilizationDescription())
    if title ~= expected and title:sub(1, #expected + 9) ~= expected .. "[NEWLINE]" then return end
    local key = strategy(player)
    if not victories[key] and key ~= "jack" and key ~= "forward" and key ~= "foundry" and key ~= "tally" then return end
    local label = "CIVVIS " .. lineups[key]
    local level, fair = opponentLevel(player)
    if bonusNames[level] then
        local tier = fair and (bonusNames[level] .. ", no bonuses") or bonusNames[level]
        label = "Lv " .. level .. " (" .. tier .. ") " .. label
    end
    if strategyVersion ~= "" then label = label .. " " .. strategyVersion end
    local tail = "[NEWLINE]" .. label
    if title:sub(-#tail) == tail then return end
    return label
end

local function portrait(control)
    if control:GetID() == "Portrait" then return control end
    for _, child in ipairs(control:GetChildren()) do
        local found = portrait(child)
        if found then return found end
    end
end

-- DiplomacyRibbon.lua:208-256 puts the local player first, then majors
-- in contact order. This distinguishes even two copies of the same leader.
-- Leave a blank for each human, including masked players in Hot Seat.
local function ribbonOrder()
    local me = Game.GetLocalPlayer()
    local viewer = Players[me]
    local order = {false}
    if not viewer or not viewer:IsHuman() or appSeat(me) then return order end
    local diplo = viewer:GetDiplomacy()
    local ids = {}
    for i, other in ipairs(PlayerManager.GetAliveMajors()) do ids[i] = other:GetID() end
    table.sort(ids, function(a, b) return diplo:GetMetTurn(a) < diplo:GetMetTurn(b) end)
    for _, id in ipairs(ids) do
        if id ~= me then
            if diplo:HasMet(id) then
                order[#order+1] = id
            elseif GameConfiguration.IsAnyMultiplayer() and Players[id]:IsHuman() then
                order[#order+1] = false
            end
        end
    end
    return order
end

-- Instances are reused. Keep only the strings we appended last time,
-- so changing viewers or rebuilding the ribbon cannot stack labels.
local previous = {}
local function updateStrategies()
    local stack = ContextPtr:LookUpControl("/InGame/DiplomacyRibbon/LeaderStack")
    if not stack then return end
    local order, shown, index = ribbonOrder(), {}, 0
    for _, row in ipairs(stack:GetChildren()) do
        if row:GetID() == "LeaderContainer" and not row:IsHidden() then
            index = index + 1
            local icon, id = portrait(row), order[index]
            if icon then
                local tip = icon:GetToolTipString()
                local title = previous[tip] or tip
                local label = id and strategyLabel(id, title)
                local text = label and (title .. "[NEWLINE]" .. label) or title
                if label then shown[text] = title end
                if text ~= tip then icon:SetToolTipString(text) end
            end
        end
    end
    previous = shown
end

-- Subscribe after the stock ribbon has installed its rebuild callbacks.
Events.LoadGameViewStateDone.Add(function()
    for _, event in ipairs({Events.DiplomacyMeet, Events.DiplomacyDeclareWar, Events.DiplomacyMakePeace,
        Events.DiplomacyRelationshipChanged, Events.DiplomacySessionClosed, Events.LocalPlayerChanged,
        Events.LocalPlayerTurnBegin, Events.RemotePlayerTurnBegin, Events.PlayerInfoChanged, Events.PlayerDefeat,
        Events.PlayerRestored, Events.PlayerIntroduced, Events.UserOptionChanged}) do
        event.Add(updateStrategies)
    end
    updateStrategies()
end)
