-- What a person is told when somebody else comes close to winning. Civ VI warns only of a Culture Victory: a religion
-- takes over a person's cities without a word, and a rival can be one launch from the end unnoticed. Everything said
-- here is on the World Rankings screen too (WorldRankings.lua:2153 and :2048, WorldRankings_Expansion2.lua:303 and :67),
-- and a civilization that has not been met is not named. CivvisRivals.lua sends each notice once.
-- A click on a notice shows its place: the person's own city that decides, or the rival's capital if the person has seen it.
local warnings
do
local launches = {{"PROJECT_LAUNCH_EARTH_SATELLITE", "PROJECT_LAUNCH_MOON_LANDING", "PROJECT_LAUNCH_MARS_BASE", "PROJECT_LAUNCH_EXOPLANET_EXPEDITION"},
    {"PROJECT_LAUNCH_EARTH_SATELLITE", "PROJECT_LAUNCH_MOON_LANDING", "PROJECT_LAUNCH_MARS_REACTOR", "PROJECT_LAUNCH_MARS_HABITATION", "PROJECT_LAUNCH_MARS_HYDROPONICS"}}
-- `told`: the keys of the notices this person has had, ",key,key,".
function warnings(id, told)
    local player, list = Players[id], {}
    local diplo, team, majors = player:GetDiplomacy(), side(player), PlayerManager.GetAliveMajors()
    local function add(kind, key, about, title, text, x, y)
        if string.find(told, "," .. key .. ",", 1, true) then return end
        local notice = {kind = "CIVVIS_NOTICE_" .. kind, key = key, about = about .. " ", title = about .. " " .. title, text = text, x = x, y = y}
        -- The game keeps one notice of a kind at a place and drops the next without a word: a second one waits a turn.
        for _, other in ipairs(list) do if other.kind == notice.kind and other.x == x and other.y == y then return end end
        list[#list+1] = notice
    end
    local function known(who) return who == id or diplo:HasMet(who) end
    local function nation(who) return Locale.Lookup(PlayerConfigurations[who]:GetCivilizationShortDescription()) end
    local function capital(who)
        local city, sight = read(read(Players[who], "GetCities"), "GetCapitalCity"), PlayersVisibility[id]
        if city and known(who) and sight:IsRevealed(city:GetX(), city:GetY()) then return city:GetX(), city:GetY() end
    end
    -- A religion wins when it leads in more than half of the cities of every civilization.
    if Game.IsVictoryEnabled("VICTORY_RELIGIOUS") then
        for _, row in ipairs(Game.GetReligion():GetReligions() or {}) do
            local info, founder = GameInfo.Religions[row.Religion], Players[row.Founder]
            if info and not info.Pantheon and founder and founder:IsMajor() and founder:IsAlive() and side(founder) ~= team then
                local won, last = 0, nil
                for _, other in ipairs(majors) do
                    if read(read(other, "GetReligion"), "GetReligionInMajorityOfCities", -1) == row.Religion then won = won + 1 else last = other:GetID() end
                end
                -- The cities it leads, and those where it is nearest to leading and nearest to losing the lead.
                local own, cities, nextOne, weakest, most, least = 0, 0, nil, nil, -1, 2
                for _, city in player:GetCities():Members() do
                    local belief, share = read(city, "GetReligion"), 0
                    for _, faith in ipairs(read(belief, "GetReligionsInCity") or {}) do
                        if faith.Religion == row.Religion then share = (faith.Followers or 0) / math.max(1, city:GetPopulation()) end
                    end
                    cities = cities + 1
                    if read(belief, "GetMajorityReligion", -1) == row.Religion then
                        own = own + 1
                        if share < least then weakest, least = city, share end
                    elseif share > most then nextOne, most = city, share end
                end
                local faith, key = Game.GetReligion():GetName(row.Religion), "faith" .. row.Religion
                local winner = known(row.Founder) and nation(row.Founder) or "its founder"
                local oneMore = own > 0 and 2 * own <= cities and 2 * (own + 1) > cities
                local back = " Missionaries of another religion can win your cities back."
                local at = 2 * own > cities and weakest or nextOne
                local x, y = at and at:GetX(), at and at:GetY()
                if won == #majors - 1 and last ~= id then
                    add("RELIGION", key .. "other", faith, "Nears a Religious Victory", faith .. " leads in every civilization but "
                        .. (known(last) and nation(last) or "one you have not met") .. ". If that one falls too, " .. winner .. " wins the game.", capital(last))
                elseif won == #majors - 1 and oneMore then
                    add("RELIGION", key .. "end", faith, "Needs One More of Your Cities", faith .. " leads in every other civilization and in " .. own .. " of your " .. cities
                        .. " cities. One more, and " .. winner .. " wins the game." .. back, x, y)
                elseif won == #majors - 1 then
                    add("RELIGION", key .. "last", faith, "Leads Everywhere but in Your Cities", "When it leads in more than half of your cities too, " .. winner .. " wins the game.", x, y)
                elseif 2 * own > cities then
                    add("RELIGION", key .. "led", faith, "Leads in Your Civilization", "It leads in " .. won .. " of " .. #majors
                        .. " civilizations. When it leads in all of them, " .. winner .. " wins the game." .. back, x, y)
                elseif oneMore then
                    add("RELIGION", key .. "near", faith, "Spreads in Your Cities", "It leads in " .. own .. " of your " .. cities
                        .. ". One more, and your civilization counts toward a Religious Victory of " .. winner .. ".", x, y)
                end
            end
        end
    end
    for _, other in ipairs(majors) do
        local who, stats = other:GetID(), read(other, "GetStats")
        if who ~= id and diplo:HasMet(who) and side(other) ~= team then
            if Game.IsVictoryEnabled("VICTORY_TECHNOLOGY") then
                local plan = GameInfo.Projects.PROJECT_LAUNCH_EXOPLANET_EXPEDITION and launches[1] or launches[2]
                local left = 0
                for _, name in ipairs(plan) do
                    local row = GameInfo.Projects[name]
                    if row and read(stats, "GetNumProjectsAdvanced", 0, row.Index) == 0 then left = left + 1 end
                end
                if left == 0 then
                    local far = read(stats, "GetScienceVictoryPointsTotalNeeded", 0) - read(stats, "GetScienceVictoryPoints", 0)
                    local turns = math.ceil(far / math.max(1, read(stats, "GetScienceVictoryPointsPerTurn", 1)))
                    add("SPACE", "space" .. who .. "gone", nation(who), "Has Sent Its Expedition", nation(who) .. " has sent its expedition to another star, and wins the game when it arrives. At today's speed that takes "
                        .. turns .. (turns == 1 and " turn." or " turns, and fewer with every laser station."), capital(who))
                elseif left <= 2 then
                    add("SPACE", "space" .. who .. "left" .. left, nation(who), left == 1 and "Needs One More Launch" or "Nears a Science Victory", nation(who) .. (left == 1 and " needs only one more launch" or " needs two more launches")
                        .. " for a Science Victory. Spies can disrupt its Spaceport, and an army can pillage it.", capital(who))
                end
            end
            local goal, points = tonumber(GlobalParameters.DIPLOMATIC_VICTORY_POINTS_REQUIRED), read(stats, "GetDiplomaticVictoryPoints", 0)
            if goal and points >= goal - 4 and Game.IsVictoryEnabled("VICTORY_DIPLOMATIC") then
                add("VOTES", "votes" .. who, nation(who), "Nears a Diplomatic Victory", nation(who) .. " has " .. points .. " of the " .. goal
                    .. " points for a Diplomatic Victory. The World Congress can take points away.", capital(who))
            end
        end
    end
    -- An older notice at the same place, or about the same civilization or religion, makes room for the new one.
    for _, number in ipairs(#list > 0 and NotificationManager.GetList(id) or {}) do
        local old, x, y = NotificationManager.Find(id, number), nil, nil
        if old and old:IsLocationValid() then x, y = old:GetLocation() end
        for _, new in ipairs(list) do
            if old and old:GetTypeName() == new.kind and (x == new.x and y == new.y or string.sub(old:GetMessage(), 1, #new.about) == new.about) then
                NotificationManager.Dismiss(id, number)
                break
            end
        end
    end
    return list
end
end
