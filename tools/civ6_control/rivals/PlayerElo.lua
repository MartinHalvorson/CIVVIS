-- How strongly the local player is playing this game, as an Elo that follows
-- its outcome. Calculated on demand without storing a history. See
-- docs/CIV6_WORKSHOP.md for the recorded games it was fitted to.
if not localGame then return end

-- Closed off, as one script has room for so many names: `elo.page` and who sits
-- where are all that the rest of it needs. Long tables are made in functions of
-- their own for the same reason.
local appSeat, opponentLevel, person
do
-- Few rivals have met the recorder before turn 20.
local resultAge = 20
local ladder = {[4]=1000, [5]=1386, [6]=1662, [7]=1866, [8]=1944}

local rounded, figures, playsLike, reading, games
do
-- BEGIN fitted by tools/game_elo/civ6.py
local model = (function() return {
    games = "1,512",
    -- score, military, cities, techs, production, gold, science, culture, diplomacy; then the way to a Culture and to a Science win
    floors = {25, 40, 0.75, 5, 8, 10, 5, 5, 1}, halfWay = 80,
    winGain = 220, placeGain = 160, placeScale = 0.4, ramp = 10, newcomer = 350,
    -- An expedition under way: how sure one arriving now is of the win, by how many turns that wanes, and the margin between two.
    arrival = {0.99, 10, 1},
    -- The rating, those figures without production, playing to win, and that by the number of rivals.
    -- In the opening, then at the end.
    win = {{0.063, 2.289, 1.115, 1.351, 0.378, 0.298, 0.665, 0.625, 0, 0, 0.621, 1.053, 2.385},
        {0, 1.615, 0, 0, 1.135, 0, 0.293, 0.102, 0.837, 0.335, 2.807, 0, 1.318}},
    order = {{0.629, 0.637, 1.051, 1.21, 0.591, 0.565, 0, 0.332, 0, 0, 0, 1.159, 2.161},
        {0, 2.122, 0, 0, 1.005, 0, 0.384, 0.317, 1.079, 0.214, 1.536, 0, 0.004}},
    knots = {5, 15, 30, 50, 75, 100, 130, 170, 220},
    unsure = {263, 179, 181, 209, 252, 289, 328, 352, 490},
    play = {{-6326.6, 0, 1495.1, 342.4, 0, 0, 0, 0, 0, 0},
        {-3618.7, 0, 350.2, 367.8, 147.9, 337.7, 0, 157.4, 150.3, 0},
        {-3801.4, 224, 156.7, 0, 0, 373.6, 99, 126.2, 157.3, 0},
        {-3524.4, 181.4, 152.2, 0, 25.2, 209.2, 46.1, 148.1, 193.4, 65.7},
        {-4208.2, 0, 66.7, 0, 584.2, 240.7, 58, 84, 193.7, 11.7},
        {-5282.4, 0, 41.4, 0, 981.5, 183.3, 72.9, 0, 191.9, 26.1},
        {-6146.3, 0, 0, 0, 1281.2, 214.7, 78.5, 0, 65.9, 7.7},
        {-8254.2, 0, 53.3, 0, 1905, 0, 53.3, 0, 94.8, 0},
        {-7951.2, 0, 407.2, 0, 1164.2, 0, 0, 0, 0, 206}},
} end)()
-- END fitted

local perLogit = 400 / math.log(10)

-- To the nearest ten. An empire that comes to nothing says no more than 400.
function rounded(rating)
    return 10 * math.floor(math.max(rating, 400) / 10 + 0.5)
end

-- What the World Rankings show of a player. Production is private, so it is
-- read of the player's own cities only.
local launches = {"PROJECT_LAUNCH_EARTH_SATELLITE", "PROJECT_LAUNCH_MOON_LANDING", "PROJECT_LAUNCH_MARS_REACTOR",
    "PROJECT_LAUNCH_MARS_HABITATION", "PROJECT_LAUNCH_MARS_HYDROPONICS", "PROJECT_LAUNCH_MARS_BASE",
    "PROJECT_LAUNCH_EXOPLANET_EXPEDITION"}
function figures(player, own)
    local stats, treasury = read(player, "GetStats"), read(player, "GetTreasury")
    local cities, production = 0, 0
    for _, city in player:GetCities():Members() do
        cities = cities + 1
        if own then production = production + read(city, "GetYield", 0, YieldTypes.PRODUCTION) end
    end
    local told = {read(player, "GetScore", 0), read(stats, "GetMilitaryStrength", 0), cities,
        read(stats, "GetNumTechsResearched", 0), production,
        read(treasury, "GetGoldYield", 0) - read(treasury, "GetTotalMaintenance", 0),
        read(read(player, "GetTechs"), "GetScienceYield", 0), read(read(player, "GetCulture"), "GetCultureYield", 0),
        read(stats, "GetDiplomaticVictoryPoints", 0)}
    local seat = {}
    for i, floor in ipairs(model.floors) do seat[i] = math.log(math.max(told[i], 0) + floor) end
    -- As far as the visitors and the launches have come: 1 is all of the way.
    local home, team = 0, side(player)
    for _, other in ipairs(PlayerManager.GetAliveMajors()) do
        if side(other) ~= team then home = math.max(home, read(read(other, "GetCulture"), "GetStaycationers", 0)) end
    end
    local launched, points = 0, math.max(read(stats, "GetScienceVictoryPoints", 0), 0)
    for _, name in ipairs(launches) do
        local row = GameInfo.Projects and GameInfo.Projects[name]
        if row and read(stats, "GetNumProjectsAdvanced", 0, row.Index) > 0 then launched = launched + 1 end
    end
    seat[#seat+1] = math.min(2, math.max(read(read(player, "GetCulture"), "GetTouristsTo", 0), 0) / (home + 1))
    local needed, speed = read(stats, "GetScienceVictoryPointsTotalNeeded", 0), read(stats, "GetScienceVictoryPointsPerTurn", 0)
    seat[#seat+1] = math.min(2, launched / 4 + points / math.max(needed, 1))
    -- Turns until its expedition arrives, if one is under way.
    if needed > 0 and speed > 0 then seat.arrives = math.ceil(math.max(needed - points, 0) / speed) end
    return seat
end

-- The value of a list of rows at this turn, on straight lines between the knots.
local function atTurn(rows, turn)
    local knots = model.knots
    turn = math.max(knots[1], math.min(knots[#knots], turn))
    local i = 1
    while i < #knots - 1 and turn >= knots[i+1] do i = i + 1 end
    local part = (turn - knots[i]) / (knots[i+1] - knots[i])
    if type(rows[i]) == "number" then return rows[i] + part * (rows[i+1] - rows[i]) end
    local row = {}
    for n, value in ipairs(rows[i]) do row[n] = value + part * (rows[i+1][n] - value) end
    return row
end

-- The rating of those who hold such an empire by this turn.
function playsLike(seat, turn)
    local row = atTurn(model.play, turn)
    local rating = ladder[4] + row[1]
    for i = 1, #model.floors do rating = rating + row[i+1] * seat[i] end
    return rating
end

-- What each living player's rating and figures are worth against the others'.
-- `bare` leaves out the ratings and who plays to win: the board alone.
local function worth(seats, weights, turn, bare)
    local phase, count, rows, mean = turn / (turn + model.halfWay), 0, {}, {}
    for n, seat in ipairs(seats) do
        if seat.alive then
            local row = {bare and 0 or seat.elo / perLogit}
            for i, value in ipairs(seat.told) do
                if i ~= 5 then row[#row+1] = value end
            end
            rows[n], count = row, count + 1
            for i, value in ipairs(row) do mean[i] = (mean[i] or 0) + value end
        end
    end
    local out = {}
    for n, seat in ipairs(seats) do
        local row, sum = rows[n], 0
        if row then
            for i, value in ipairs(row) do
                sum = sum + (value - mean[i] / count) * ((1 - phase) * weights[1][i] + phase * weights[2][i])
            end
            if seat.plays and not bare then
                for i, value in ipairs({1, math.log(#seats - 1)}) do
                    sum = sum + value * ((1 - phase) * weights[1][#row+i] + phase * weights[2][#row+i])
                end
            end
        end
        out[n] = row and sum or -1e6
    end
    return out
end

-- `due` is how sure each is to win by an expedition, and what is left over
-- goes by the board.
local function chances(worths, due)
    local top, sum, out = math.max(unpack(worths)), 0, {}
    for i, value in ipairs(worths) do
        out[i] = math.exp(math.max(value - top, -700))
        sum = sum + out[i]
    end
    local open = 1
    for _, sure in ipairs(due or {}) do open = open - sure end
    return (due and due[1] or 0) + open * out[1] / sum
end

-- The share of the others the first player is ahead of.
local function ahead(worths, due)
    local sum = 0
    for i = 2, #worths do
        local mine, theirs = due and due[1] or 0, due and due[i] or 0
        sum = sum + mine + (1 - mine - theirs) / (1 + math.exp(math.max(-60, math.min(60, worths[i] - worths[1]))))
    end
    return sum / (#worths - 1)
end

-- Nothing short of another victory stops an expedition under way, so the first
-- due wins nearly always. The figures say how far it is, not how fast.
local function arriving(seats, factor)
    local first, sum, due = math.huge, 0, {}
    local function turns(seat) return seat.alive and seat.told and seat.told.arrives and seat.told.arrives / factor end
    for _, seat in ipairs(seats) do first = math.min(first, turns(seat) or first) end
    if first == math.huge then return end
    for i, seat in ipairs(seats) do
        due[i] = turns(seat) and math.exp((first - turns(seat)) / model.arrival[3]) or 0
        sum = sum + due[i]
    end
    for i in ipairs(due) do due[i] = model.arrival[1] * math.exp(-first / model.arrival[2]) * due[i] / sum end
    return due
end

-- What this game says of a rating. The table before it opens says how much
-- each result was expected: beating a stronger one counts for more. Whoever
-- wins has beaten everybody, so has played at least as well as the best of
-- them, who is this far `above`. Nobody gains from a game they lost.
local function moved(above, chance0, stands0, chance, stands)
    stands0, stands = math.max(stands0, chance0), math.max(stands, chance)
    local left = math.max(0, math.min(1, (stands - chance) / math.max(1 - chance, 1e-9)))
    local win = math.max(above, model.winGain * (1 - chance0) + model.placeGain * (1 - stands0))
    local loss = math.max(0, model.winGain * chance0 + model.placeGain * (stands0 - left))
    return chance * win - (1 - chance) * loss, win, -loss
end

-- `seats` has the player first. `result` is nil while the game goes on, else
-- true for a win. A board nobody can be compared on leaves the rating the
-- player's own empire suggests. `factor` is how much longer than an Online
-- game this one is.
function reading(seats, turn, result, factor)
    local me, level, faced, best = seats[1], 0, 0, 0
    for i = 2, #seats do
        best = math.max(best, seats[i].elo)
        level = level + seats[i].elo / (#seats - 1)
        if seats[i].alive and seats[i].met then faced = faced + 1 end
    end
    local own, trust, error = level, 0, 0
    if me.told then
        error = atTurn(model.unsure, turn)
        trust = model.newcomer ^ 2 / (model.newcomer ^ 2 + error ^ 2)
        own = trust * playsLike(me.told, turn) + (1 - trust) * level
    end
    local ramp = me.told and faced > 0 and math.max(0, math.min(1, (turn - 1) / model.ramp)) or 0
    local sum, due = {0, 0, 0, 0}, arriving(seats, factor or 1)
    -- The rating could as well be some way above or below: three points of a normal spread.
    for _, at in ipairs({{-1, 1/6}, {0, 2/3}, {1, 1/6}}) do
        me.elo = own + at[1] * math.sqrt(3 * trust) * error
        local flat, scaled = {}, {}
        for i, seat in ipairs(seats) do flat[i], scaled[i] = seat.elo / perLogit, model.placeScale * seat.elo / perLogit end
        local chance0, stands0 = chances(flat), ahead(scaled)
        local chance, stands = chance0, stands0
        if ramp > 0 then
            chance = chance + ramp * (chances(worth(seats, model.win, turn), due) - chance)
            stands = stands + ramp * (ahead(worth(seats, model.order, turn), due) - stands)
        end
        for i, value in ipairs({chance0, stands0, chance, stands}) do sum[i] = sum[i] + at[2] * value end
    end
    me.elo = own
    if result ~= nil then
        sum[3], sum[4] = result and 1 or 0, result and 1 or 0
        if not result and me.told and faced > 0 then
            -- The losers finish in the order of how close to winning each was.
            local final = worth(seats, model.win, turn, true)
            -- A place is a place, however close it was.
            for i, seat in ipairs(seats) do final[i] = (seat.won and 1e6 or final[i]) * 1e6 end
            sum[4] = ahead(final)
        end
    end
    local change, win, loss = moved(best - own, unpack(sum))
    return own + change, own + win, own + loss, own
end

games = model.games
end

-- For the table on the page: Online turn, median Firaxis score / Science /
-- Culture at Prince, then Deity.
local benchmarks = (function() return {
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
} end)()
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

local function comparison(rating)
    if rating < ladder[4] - 100 then return "Below Prince." end
    if rating > ladder[8] + 100 then return "Beyond Deity." end
    local closest = 4
    for i = 5, 8 do
        if math.abs(rating - ladder[i]) < math.abs(rating - ladder[closest]) then closest = i end
    end
    return "Closest to " .. bonusNames[closest] .. "."
end

-- Compare each measure against its own Prince-to-Deity range. Add one to
-- accommodate zero yields.
local function strongest(page)
    local best, leaders
    for i, name in ipairs({"Score", "Science", "Culture"}) do
        local base = math.log(1 + page.prince[i])
        local single = math.floor(10 * (math.log(1 + page.you[i]) - base) / (math.log(1 + page.deity[i]) - base) + 0.5)
        if not best or single > best then best, leaders = single, {} end
        if single == best then leaders[#leaders+1] = name end
    end
    if #leaders == 1 then return leaders[1] .. " is your strongest measure." end
    if #leaders == 2 then return table.concat(leaders, " and ") .. " are your strongest measures." end
    return "All three measures are in line."
end

local nativeLevels = {DIFFICULTY_SETTLER=1, DIFFICULTY_CHIEFTAIN=2, DIFFICULTY_WARLORD=3,
    DIFFICULTY_PRINCE=4, DIFFICULTY_KING=5, DIFFICULTY_EMPEROR=6, DIFFICULTY_IMMORTAL=7, DIFFICULTY_DEITY=8}
function opponentLevel(player)
    -- Applied bonuses survive reloads and supersede the original lobby row.
    -- Also report whether Lv 4 uses the no-bonuses override (`fair4`, where
    -- CivvisHandicapDifficulty is 4 and CivvisHandicapLevel is nil).
    local n = tonumber((read(player, "GetProperty", nil, "CivvisHandicapDifficulty")))
    if n then
        return n, n == 4 and tonumber((read(player, "GetProperty", nil, "CivvisHandicapLevel"))) == nil
    end
    for _, key in ipairs({"CivvisHandicapLevel", "CivvisHandicapStockLevel"}) do
        local steps = tonumber((read(player, "GetProperty", nil, key)))
        if steps then return steps + 4, false end
    end
    local picked = GameConfiguration.GetValue("CIVVIS_BONUSES")
    if type(picked) == "string" and (picked:match("^ai%d+$") or picked:match("^lv%d+$") or picked == "fair4")
        and civvisSeat(player:GetID()) then return end
    local hash = read(PlayerConfigurations[player:GetID()], "GetHandicapTypeID")
    local row = hash and GameInfo.Difficulties and GameInfo.Difficulties[hash]
    return row and nativeLevels[row.DifficultyType], false
end

-- The companion can temporarily mark a computer as human and make it
-- local to finish its turn. The open turn remembers the person.
function appSeat(id)
    local seats = not GameConfiguration.IsAnyMultiplayer() and ExposedMembers and ExposedMembers.CivvisSoloSeats
    return type(seats) == "table" and seats[id] == true
end

function person()
    local open = not GameConfiguration.IsAnyMultiplayer() and ExposedMembers and ExposedMembers.CivvisSoloOpen
    return type(open) == "table" and open.person or Game.GetLocalPlayer()
end

-- The table as the player knows it: them first, then each original rival.
-- A rival not met yet counts as the mean of the met ones. Nothing for a
-- team game, for other people or for a difficulty nobody confirmed.
local function seated(player, winner, told)
    local mine, diplo = side(player), read(player, "GetDiplomacy")
    local seats = {{alive=player:IsAlive(), plays=true, told=told, won=winner == mine}}
    local teams, met, low, high = {[mine]=true}, 0, 8, 4
    for _, other in ipairs(originalMajors()) do
        local id, team = other:GetID(), side(other)
        if id ~= player:GetID() then
            if teams[team] or (other:IsHuman() and not appSeat(id)) then return end
            teams[team] = true
            local level = opponentLevel(other)
            if not bonusNames[level] then return end
            level = math.max(4, math.min(8, level))
            low, high = math.min(low, level), math.max(high, level)
            -- CIVVIS plays to win as a person does. Civ VI's own AI does not.
            local seat = {alive=other:IsAlive(), elo=ladder[level], won=winner == team, plays=civvisSeat(id) or appSeat(id)}
            seat.met = seat.alive and read(diplo, "HasMet", false, id) == true
            if told and seat.met then
                seat.told = figures(other)
                met = met + 1
            end
            seats[#seats+1] = seat
        end
    end
    if #seats == 1 then return end
    for i = 1, told and #told or 0 do
        local mean = 0
        for n = 2, #seats do if seats[n].met then mean = mean + seats[n].told[i] / met end end
        for n = 2, #seats do
            if not seats[n].met then
                seats[n].told = seats[n].told or {}
                seats[n].told[i] = mean
            end
        end
    end
    return seats, low == high and bonusNames[low] or bonusNames[low] .. " to " .. bonusNames[high], met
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
    if winner and winner < 0 then winner = nil end
    local finished = defeated or winner or not player:IsAlive()
    local era = GameConfiguration.GetStartEra and GameInfo.Eras[GameConfiguration.GetStartEra()]
    local score = read(player, "GetScore")
    local science = read(read(player, "GetTechs"), "GetScienceYield")
    local culture = read(read(player, "GetCulture"), "GetCultureYield")
    local page = {"Your Elo", "Turn " .. turn .. "    /    Provisional    /    This game only", elo=true}
    local first = benchmarks[1][1]
    local told
    if (not era or era.EraType == "ERA_ANCIENT") and score and score >= 0 and science and culture then
        page.you = {score, math.max(0, science), math.max(0, culture)}
        page.prince, page.deity = referenceAt(math.max(age, first))
        if age >= first or finished then told = figures(player, true) end
        page.tip = "How strongly you are playing this game. It starts from the empire you built, then moves with your chance of winning and how many opponents you are ahead of."
            .. "[NEWLINE]A win ends above where you started and a loss does not. Beating stronger opponents is worth more."
            .. "[NEWLINE]Fitted to recorded games of CIVVIS against Firaxis AI. Early readings can be hundreds of points off. Stays offline and is never uploaded."
        page.caption = games .. " recorded games    /    Prince 1000    /    Deity 1944"
    end
    if not page.you and not finished then return end
    local seats, scale, met = seated(player, winner, told)
    if finished then
        local won = winner ~= nil and winner == side(player)
        page.tip = "Opponent difficulty uses the Firaxis scale. Levels outside Prince to Deity use the nearest benchmark.[NEWLINE]Stays offline and is never uploaded."
        if seats then
            local count = #seats - 1
            page.final = rounded((reading(seats, age, won, factor)))
            page[1] = "Your Elo    " .. page.final
            page[2] = (won and "Victory" or "Defeat") .. "    /    Turn " .. turn .. "    /    This game only"
            page[3] = comparison(page.final) .. (told and " " or " Result only. ") .. count .. (count == 1 and " AI opponent" or " AI opponents")
                .. " rated at " .. scale .. "."
        elseif told then
            page.final = rounded(playsLike(told, age))
            page[1] = "Your Elo    " .. page.final
            page[2] = "Turn " .. turn .. "    /    Your empire only    /    This game only"
            page[3] = comparison(page.final) .. " Only solo games against AI opponents with known difficulties take the result into account."
        end
        if not page.final then return end
        if not told then page.you, page.prince, page.deity, page.caption = nil, nil, nil, nil end
        finals[id] = page
        return page
    end
    if not told then
        local opens = start + math.ceil(first * factor) - 1
        page[2] = "First estimate on turn " .. opens
        page[3] = "The benchmarks below are for turn " .. opens .. ". Check here or pause on that turn to see your Elo."
        return page
    end
    local now, win, loss
    if seats then now, win, loss = reading(seats, age, nil, factor) else now = playsLike(told, age) end
    page.rating, page.early = rounded(now), age < resultAge
    page[1] = "Your Elo    " .. page.rating
    if page.early then page[2] = "Turn " .. turn .. "    /    Early estimate    /    Small sample" end
    local stakes = not seats and "Your empire only, without the result."
        or met == 0 and "You have met nobody to compare with yet."
        or "A win makes it " .. rounded(win) .. ", a loss from here " .. rounded(loss) .. "."
    page[3] = comparison(page.rating) .. " " .. stakes .. " " .. strongest(page)
    return page
end
end

-- InGameTopOptionsMenu.lua raises this when the player pauses, including
-- before saving or quitting. The space between the game icons and version
-- is present in all three rulesets. Re-read the position on every opening.
do
    local function hidePauseElo()
        Controls.PauseElo:SetHide(true)
    end
    local pauseAttached = false
    hear(LuaEvents.InGameTopOptionsMenu_Show, function()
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
                .. "[NEWLINE]Stopping here counts as neither a win nor a loss."
        end
        label:SetText(text)
        label:SetToolTipString(tip .. "[NEWLINE]Stays offline. Full breakdown: Reports (top-right) / Global / CIVVIS / Your Elo")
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
        Controls.History:SetText("No reading of your empire was available. You are taken to be as strong as the AI opponents you faced, and your result moves that.")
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
hear(LuaEvents.EndGameMenu_Shown, function() endMenu() end)
