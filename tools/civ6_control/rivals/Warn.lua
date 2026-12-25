-- What a person is told when somebody else comes close to winning. Civ VI warns only of a Culture Victory: a religion
-- takes over a person's cities without a word, and a rival can be one launch from the end unnoticed. Everything said
-- here is on the World Rankings screen too (WorldRankings.lua:2153 and :2048, WorldRankings_Expansion2.lua:303 and :67),
-- and a civilization that has not been met is not named. CivvisRivals.lua sends each notice once.
local warnings
do
local launches = {{"PROJECT_LAUNCH_EARTH_SATELLITE", "PROJECT_LAUNCH_MOON_LANDING", "PROJECT_LAUNCH_MARS_BASE", "PROJECT_LAUNCH_EXOPLANET_EXPEDITION"},
    {"PROJECT_LAUNCH_EARTH_SATELLITE", "PROJECT_LAUNCH_MOON_LANDING", "PROJECT_LAUNCH_MARS_REACTOR", "PROJECT_LAUNCH_MARS_HABITATION", "PROJECT_LAUNCH_MARS_HYDROPONICS"}}
function warnings(id)
    local player, list, near = Players[id], {}, {}
    local diplo, team, majors = player:GetDiplomacy(), side(player), PlayerManager.GetAliveMajors()
    local function add(kind, key, title, text) list[#list+1] = {kind = "CIVVIS_NOTICE_" .. kind, key = key, title = title, text = text} end
    local function known(who) return who == id or diplo:HasMet(who) end
    local function nation(who) return Locale.Lookup(PlayerConfigurations[who]:GetCivilizationShortDescription()) end
    -- A religion wins when it leads in more than half of the cities of every civilization.
    if Game.IsVictoryEnabled("VICTORY_RELIGIOUS") then
        local mine, cities = {}, 0
        for _, city in player:GetCities():Members() do
            local faith = read(read(city, "GetReligion"), "GetMajorityReligion", -1)
            mine[faith], cities = (mine[faith] or 0) + 1, cities + 1
        end
        for _, row in ipairs(Game.GetReligion():GetReligions() or {}) do
            local info, founder = GameInfo.Religions[row.Religion], Players[row.Founder]
            if info and not info.Pantheon and founder and founder:IsMajor() and founder:IsAlive() and side(founder) ~= team then
                local won, last = 0, nil
                for _, other in ipairs(majors) do
                    if read(read(other, "GetReligion"), "GetReligionInMajorityOfCities", -1) == row.Religion then won = won + 1 else last = other:GetID() end
                end
                local faith, own = Game.GetReligion():GetName(row.Religion), mine[row.Religion] or 0
                local winner = known(row.Founder) and nation(row.Founder) or "its founder"
                local oneMore = own > 0 and 2 * own <= cities and 2 * (own + 1) > cities
                local back = " Missionaries of another religion can win your cities back."
                local key = "faith" .. row.Religion
                if won == #majors - 1 and last ~= id then
                    add("RELIGION", key .. "other", "Foreign Religious Victory Imminent", faith .. " leads in every civilization but "
                        .. (known(last) and nation(last) or "one you have not met") .. ". If that one falls too, " .. winner .. " wins the game.")
                elseif won == #majors - 1 and oneMore then
                    add("RELIGION", key .. "end", "Foreign Religious Victory Imminent", faith .. " leads in every other civilization and in " .. own .. " of your " .. cities
                        .. " cities. One more, and " .. winner .. " wins the game." .. back)
                elseif won == #majors - 1 then
                    add("RELIGION", key .. "last", "Foreign Religion Dominant", faith .. " leads in every civilization but yours. When it leads in more than half of your cities, "
                        .. winner .. " wins the game.")
                elseif 2 * own > cities then
                    add("RELIGION", key .. "led", "Foreign Religion Dominant", faith .. " leads in your cities and in " .. won .. " of " .. #majors
                        .. " civilizations. When it leads in all of them, " .. winner .. " wins the game." .. back)
                elseif oneMore then
                    add("RELIGION", key .. "near", "Foreign Religion Spreads", faith .. " leads in " .. own .. " of your " .. cities
                        .. " cities. One more, and your civilization counts toward a Religious Victory of " .. winner .. ".")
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
                    add("SPACE", "space" .. who .. "gone", "Foreign Science Victory Imminent", nation(who) .. " has sent its expedition to another star, and wins the game when it arrives. At today's speed that takes "
                        .. turns .. (turns == 1 and " turn." or " turns, and fewer with every laser station."))
                elseif left <= 2 then
                    add("SPACE", "space" .. who .. "left" .. left, "Foreign Space Race", nation(who) .. (left == 1 and " needs only one more launch" or " needs two more launches")
                        .. " for a Science Victory. Spies can disrupt its Spaceport, and an army can pillage it.")
                end
            end
            local goal, points = tonumber(GlobalParameters.DIPLOMATIC_VICTORY_POINTS_REQUIRED), read(stats, "GetDiplomaticVictoryPoints", 0)
            if goal and points >= goal - 4 and Game.IsVictoryEnabled("VICTORY_DIPLOMATIC") then
                add("VOTES", "votes" .. who, "Foreign Diplomatic Victory Imminent", nation(who) .. " has " .. points .. " of the " .. goal
                    .. " points for a Diplomatic Victory. The World Congress can take points away.")
            end
        end
    end
    return list
end
end

