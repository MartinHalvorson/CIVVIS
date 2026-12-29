-- One local player's performance in this game. Calculated on demand without
-- storing a history. See docs/CIV6_WORKSHOP.md for the reference games.
if not localGame then return end

-- Online turn, median Firaxis score / Science / Culture at Prince, then Deity.
local benchmarks = {
    {10, 16, 3.2, 2.4, 31, 5.5, 5.9},
    {15, 23, 3.8, 4.2, 50, 8.0, 9.8},
    {20, 32, 4.3, 4.5, 70, 10.1, 11.4},
    {30, 50, 5.4, 5.3, 138.5, 17.9, 20.1},
    {40, 86.5, 8.3, 6.7, 196, 46.8, 40},
    {50, 125, 12.5, 9.2, 260, 59.7, 54.7},
    {60, 161, 21, 16.9, 329.5, 78.3, 69.7},
    {70, 206.5, 31.7, 26.9, 386, 91.7, 90.6},
    {80, 249.5, 40.5, 34.8, 460.5, 103.2, 104.2},
    {90, 292, 52.5, 39.2, 528.5, 120.8, 129.5},
    {100, 338.5, 57.2, 47, 606, 144.6, 153.2},
    {110, 373.5, 64, 54.1, 677, 156.6, 176},
    {120, 419, 70.8, 61.5, 743, 173.4, 212.2},
    {130, 454, 77.5, 72.8, 815.5, 189.5, 249},
    {140, 496, 87.2, 80.4, 896.5, 219.6, 287.6},
    {150, 544, 96.9, 93.9, 972.5, 257.1, 347.7},
    {160, 597.5, 106.1, 104.1, 1009, 274.9, 383.3},
    {170, 639, 112.1, 114.4, 1101.5, 307.7, 460},
    {180, 691, 125.8, 136, 1172.5, 345.3, 520.6},
}
-- Few rivals have met the recorder before turn 20. Show their opening
-- pace while playing, but keep the original threshold for a final result.
local resultAge = 20
local ladder = {[4]=1000, [5]=1386, [6]=1662, [7]=1866, [8]=1944}
local function referenceAt(age)
    -- Beyond the sample, extend the last 30 turns' trend.
    local a, b = benchmarks[#benchmarks-3], benchmarks[#benchmarks]
    for i = 2, #benchmarks do
        if age <= benchmarks[i][1] then a, b = benchmarks[i-1], benchmarks[i] break end
    end
    local fraction = (age - a[1]) / (b[1] - a[1])
    local function column(first)
        local values = {}
        for i = first, first+2 do values[#values+1] = a[i] + fraction * (b[i] - a[i]) end
        return values
    end
    return column(2), column(5)
end

local function rounded(rating)
    return 10 * math.floor(rating / 10 + 0.5)
end

-- Equal proportional gains count equally. Add one to accommodate zero yields.
-- Compare individual measures against their own Prince-to-Deity ranges.
local function pace(page)
    local gain, span, best, leaders = 0, 0, nil, {}
    local gap = ladder[8] - ladder[4]
    for i, name in ipairs({"Score", "Science", "Culture"}) do
        local base = math.log(1 + page.prince[i])
        local delta = math.log(1 + page.you[i]) - base
        local range = math.log(1 + page.deity[i]) - base
        gain, span = gain + delta, span + range
        local single = rounded(gap * delta / range)
        if not best or single > best then best, leaders = single, {} end
        if single == best then leaders[#leaders+1] = name end
    end
    local summary = "All three measures are in line."
    if #leaders == 1 then summary = leaders[1] .. " is your strongest measure."
    elseif #leaders == 2 then summary = table.concat(leaders, " and ") .. " are your strongest measures." end
    return math.max(400, math.min(2600, ladder[4] + gap * gain / span)), summary
end

local function comparison(rating)
    if rating < ladder[4] then return "Below Prince pace." end
    if rating > ladder[8] then return "Ahead of Deity pace." end
    local closest = 4
    for i = 5, 8 do
        if math.abs(rating - ladder[i]) < math.abs(rating - ladder[closest]) then closest = i end
    end
    return "Closest to " .. bonusNames[closest] .. " pace."
end

local nativeLevels = {DIFFICULTY_SETTLER=1, DIFFICULTY_CHIEFTAIN=2, DIFFICULTY_WARLORD=3,
    DIFFICULTY_PRINCE=4, DIFFICULTY_KING=5, DIFFICULTY_EMPEROR=6, DIFFICULTY_IMMORTAL=7, DIFFICULTY_DEITY=8}
local function opponentLevel(player)
    -- Applied bonuses survive reloads and supersede the original lobby row.
    local n = tonumber((read(player, "GetProperty", nil, "CivvisHandicapDifficulty")))
    if n then return n end
    for _, key in ipairs({"CivvisHandicapLevel", "CivvisHandicapStockLevel"}) do
        local steps = tonumber((read(player, "GetProperty", nil, key)))
        if steps then return steps + 4 end
    end
    local picked = GameConfiguration.GetValue("CIVVIS_BONUSES")
    if type(picked) == "string" and (picked:match("^ai%d+$") or picked:match("^lv%d+$") or picked == "fair4")
        and civvisSeat(player:GetID()) then return end
    local hash = read(PlayerConfigurations[player:GetID()], "GetHandicapTypeID")
    local row = hash and GameInfo.Difficulties and GameInfo.Difficulties[hash]
    return row and nativeLevels[row.DifficultyType]
end

local function strength(rating)
    return 10 ^ ((rating - ladder[4]) / 400)
end

-- The companion can temporarily mark a computer as human and make it
-- local to finish its turn. The open turn remembers the person.
local function appSeat(id)
    local seats = not GameConfiguration.IsAnyMultiplayer() and ExposedMembers and ExposedMembers.CivvisSoloSeats
    return type(seats) == "table" and seats[id] == true
end

local function person()
    local open = not GameConfiguration.IsAnyMultiplayer() and ExposedMembers and ExposedMembers.CivvisSoloOpen
    return type(open) == "table" and open.person or Game.GetLocalPlayer()
end

local function finish(player, estimate, won)
    -- A table has one winner. Count each original opponent once, including
    -- eliminated ones. No rating for a human rival or a multi-player team.
    local teams, field, count = {[side(player)]=true}, 0, 0
    local low, high = 8, 4
    for _, other in ipairs(originalMajors()) do
        local id, team = other:GetID(), side(other)
        if id ~= player:GetID() then
            if teams[team] or (other:IsHuman() and not appSeat(id)) then return end
            teams[team] = true
            local level = opponentLevel(other)
            if not bonusNames[level] then return end
            level = math.max(4, math.min(8, level))
            low, high = math.min(low, level), math.max(high, level)
            field = field + strength(ladder[level])
            count = count + 1
        end
    end
    if count == 0 then return end
    -- One draw against the pace estimate keeps a lone result finite. Solve
    -- s/(s+pace) + s/(s+field) = 0.5 + win, on the site's Elo strength scale.
    local prior = strength(estimate or ladder[4])
    local sum = prior + field
    local win = (sum + math.sqrt(sum * sum + 12 * prior * field)) / 2
    local s = won and win or prior * field / win
    local scale = low == high and bonusNames[low] or bonusNames[low] .. " to " .. bonusNames[high]
    return rounded(ladder[4] + 400 * math.log(s) / math.log(10)), count, scale
end

local finals = {}
function elo.page(id, winner, defeated)
    local player = Players[id]
    if not player or not player:IsHuman() or not player:IsMajor() or appSeat(id) then return end
    if finals[id] then return finals[id] end
    local turn = Game.GetCurrentGameTurn()
    local speed = GameInfo.GameSpeeds and GameInfo.GameSpeeds[GameConfiguration.GetGameSpeedType()]
    local mult = speed and tonumber(speed.CostMultiplier)
    local factor = (mult and mult > 0 and mult or 100) / 50
    local start = GameConfiguration.GetStartTurn()
    local age = (turn - start + 1) / factor
    winner = winner or (Game.GetWinningTeam and Game.GetWinningTeam())
    local finished = defeated or (winner and winner >= 0) or not player:IsAlive()
    local era = GameConfiguration.GetStartEra and GameInfo.Eras[GameConfiguration.GetStartEra()]
    local score = read(player, "GetScore")
    local science = read(read(player, "GetTechs"), "GetScienceYield")
    local culture = read(read(player, "GetCulture"), "GetCultureYield")
    local page = {"Your Elo", "Turn " .. turn .. "    /    Provisional    /    This game only", elo=true}
    local estimate
    if (not finished or age >= resultAge) and (not era or era.EraType == "ERA_ANCIENT")
        and score and score >= 0 and science and culture then
        page.you = {score, math.max(0, science), math.max(0, culture)}
        page.prince, page.deity = referenceAt(math.max(age, benchmarks[1][1]))
        if age >= benchmarks[1][1] then
            local summary
            estimate, summary = pace(page)
            page.rating = rounded(estimate)
            page.early = age < resultAge
            page[1] = "Your Elo    " .. page.rating
            if page.early then
                page[2] = "Turn " .. turn .. "    /    Early estimate    /    Small sample"
            end
            page[3] = comparison(page.rating) .. " " .. summary
        else
            local first = start + math.ceil(benchmarks[1][1] * factor) - 1
            page[2] = "First estimate on turn " .. first
            page[3] = "The benchmarks below are for turn " .. first .. ". Check here or pause on that turn to see your Elo."
        end
        page.tip = "This estimates your empire's pace in one game. It compares Score, Science and Culture to Firaxis AI at your speed."
            .. "[NEWLINE]Early leads often reverse. This number does not predict who will win."
            .. "[NEWLINE]Finishing a solo game against AI opponents also factors in your win or loss."
            .. "[NEWLINE]Can swing by hundreds of points early or on specialized strategies. Stays offline and is never uploaded."
        page.caption = (age < resultAge and "Opening pace" or age > benchmarks[#benchmarks][1] and "Projected pace" or "60 Firaxis games")
            .. "    /    Prince 1000    /    Deity 1944"
    end
    if finished then
        local won = winner and winner >= 0 and winner == side(player)
        local rating, count, scale = finish(player, estimate, won)
        if rating then
            page[1] = "Your Elo    " .. rating
            page[2] = (won and "Victory" or "Defeat") .. "    /    Turn " .. turn .. "    /    This game only"
            page[3] = (estimate and "Pace estimate " .. rounded(estimate) .. ". " or "Result only. ")
                .. count .. (count == 1 and " AI opponent" or " AI opponents") .. " rated at " .. scale .. "."
            page.tip = "Opponent difficulty uses the Firaxis scale. Levels outside Prince to Deity use the nearest benchmark."
            if not estimate then page.you, page.prince, page.deity, page.caption = nil, nil, nil, nil end
            page.final = rating
        elseif estimate then
            page[2] = "Turn " .. turn .. "    /    Pace only    /    This game only"
            page[3] = "Only solo games against AI opponents with known difficulties get a result adjustment."
            page.final = rounded(estimate)
        end
        if page.final then finals[id] = page end
    end
    if page.you or page.final then return page end
end

-- InGameTopOptionsMenu.lua raises this when the player pauses, including
-- before saving or quitting. The space between the game icons and version
-- is present in all three rulesets. Re-read the position on every opening.
do
    local function hidePauseElo()
        Controls.PauseElo:SetHide(true)
    end
    local pauseAttached = false
    LuaEvents.InGameTopOptionsMenu_Show.Add(function()
        hidePauseElo()
        if GameConfiguration.IsAnyMultiplayer() then
            -- Hot Seat can open this same menu between players.
            local cover = ContextPtr:LookUpControl("/InGame/PlayerChange")
            if not cover or not cover:IsHidden() then return end
        end
        local page = elo.page(person())
        if not page or page.final then return end
        local label = Controls.PauseElo
        if not pauseAttached then
            local details = ContextPtr:LookUpControl("/InGame/TopOptionsMenu/GameDetails")
            if not details then return end
            label:ChangeParent(details)
            pauseAttached = true
        end
        local text, tip = page[2], page[3]
        if page.rating then
            text = (page.early and "Early Elo    " or "Est. Elo    ") .. page.rating
            tip = page[2] .. "[NEWLINE]" .. page[3]
                .. "[NEWLINE]Empire pace only. Early leads often reverse."
                .. "[NEWLINE]Stopping here counts as neither a win nor a loss."
        end
        label:SetText(text)
        label:SetToolTipString(tip .. "[NEWLINE]Reports / Global / CIVVIS / Your Elo")
        label:SetHide(false)
    end)
    Events.LocalPlayerChanged.Add(hidePauseElo)
    Events.LocalPlayerTurnEnd.Add(hidePauseElo)
end

function elo.draw(page)
    if not page.you then
        Controls.EloTable:SetHide(true)
        Controls.Guide:SetHide(false)
        Controls.HistoryLabel:SetText("HOW IT WORKS")
        Controls.History:SetText("No comparable pace was available. Your result adjusts a starting estimate of 1000 based on the AI opponents you faced.")
        Controls.Caption:SetText("Result only    /    Prince 1000    /    Deity 1944")
        return
    end
    local function column(values)
        return table.concat({math.floor(values[1] + 0.5), math.floor(values[2] + 0.5), math.floor(values[3] + 0.5)}, "[NEWLINE]")
    end
    Controls.EloYou:SetText(column(page.you))
    Controls.EloPrince:SetText(column(page.prince))
    Controls.EloDeity:SetText(column(page.deity))
    Controls.Caption:SetText(page.caption)
end

-- The stock end menu can cover Reports for the rest of the game. Use the
-- space to the right of its tabs. Change no stock label, callback or popup.
local attached = false
local function endMenu(winner, defeated)
    local label = Controls.FinalElo
    label:SetHide(true)
    local page = elo.page(person(), winner, defeated)
    if not page or not page.final then return end
    if not attached then
        local panel = ContextPtr:LookUpControl("/InGame/EndGameMenu/MainPanel")
        if not panel then return end
        label:ChangeParent(panel)
        attached = true
    end
    label:SetText("Est. Elo    " .. page.final)
    label:SetToolTipString(page[2] .. "[NEWLINE]" .. page[3] .. "[NEWLINE]" .. page.tip)
    label:SetHide(false)
end

Events.TeamVictory.Add(function(team) endMenu(team) end)
Events.PlayerDefeat.Add(function(id)
    if id == person() then endMenu(nil, true) end
end)
if GameConfiguration.IsAnyMultiplayer() then
    Events.LocalPlayerChanged.Add(function() Controls.FinalElo:SetHide(true) end)
end
LuaEvents.EndGameMenu_Shown.Add(function() endMenu() end)
