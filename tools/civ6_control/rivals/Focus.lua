-- What a rival's cities put their citizens to first: the yield buttons of the city
-- panel. The game's own AI leaves them alone.
--
-- Production, in a city of five citizens or more that makes little: on below 20, off
-- again from 25. At Prince three in four such cities make less than 20 around turn 125, each citizen
-- about two all game long, and the race for space waits for it. At Deity few do after
-- turn 50, and there the button stays off.
--
-- Production as well in a city at work on a Spaceport, a launch or a laser, however much
-- it makes, while its people are fed. One city builds the whole program, and its food
-- raises citizens the race ends before they pay. In 87 recorded games a city of 40
-- Production or more made 5% more three turns after the button went on and 7% more after
-- eight to ten, against cities where it stayed off.
--
-- Gold, before the treasury runs out. An empire that cannot pay its upkeep loses units
-- and the amenities of every city: in our test games about one rival in five stood at
-- nothing for three turns or more, and at Prince one that did so late lost nearly half
-- its Science. A war is enough, since it ends the trade routes between the two. On when
-- the money in hand would not last eight turns, off once there is income again and 150
-- in hand.
--
-- Nothing is given, a citizen only works another tile or in another district. The call
-- needs the game script: ordered from the interface, the game says yes for a rival and
-- does nothing.
--
-- Shipped Civ VI API lines:
--   Base/Assets/UI/Panels/CityPanel.lua:445-477 (`SET_FOCUS`, `IsFavoredYield`)
--   Base/Assets/UI/TopPanel.lua:146 (`GetGoldYield` less `GetTotalMaintenance`)
local savingKey = "CivvisRivalsSaving1"

local function savesGold(player)
    local treasury = player:GetTreasury()
    local balance, net = treasury:GetGoldBalance(), treasury:GetGoldYield() - treasury:GetTotalMaintenance()
    local was = player:GetProperty(savingKey) == 1
    local now = net < 0 and balance + 8 * net < 0 or was and (net <= 0 or balance < 150)
    if now ~= was then player:SetProperty(savingKey, now and 1 or 0) end
    return now
end

-- `age` counts turns as the Standard speed does. `space` lists the cities at work on the
-- space race (`Cities.lua`, `spaceCities`).
local function favorYields(player, age, space)
    if age < 60 then return end
    local saving = savesGold(player)
    for _, city in player:GetCities():Members() do
        local citizens, size = city:GetCitizens(), city:GetPopulation()
        local launches = space ~= nil and space:find("," .. city:GetID() .. ",", 1, true) ~= nil
        local gold = saving and size >= 4 and not launches
        local busy = citizens:IsYieldFavored(YieldTypes.PRODUCTION)
        local work = launches or not gold and age >= 90 and size >= 5
            and city:GetYield(YieldTypes.PRODUCTION) < (busy and 25 or 20)
        if citizens:IsYieldFavored(YieldTypes.GOLD) ~= gold then citizens:SetFavoredYield(YieldTypes.GOLD, gold) end
        if busy ~= work then citizens:SetFavoredYield(YieldTypes.PRODUCTION, work) end
    end
end
