-- Private host observer only. Read the twelve original city-state plots and
-- check active gold agreements for players with negative income. The agent
-- receives none of these records. No gameplay action is issued.
local CplConduct = {}

-- Base/Assets/UI/Screens/ReportScreen.lua:363-423 counts the remaining turns
-- from enactment. Lump sums and expired payments are irrelevant here.
local function ongoing(deal, source, turn)
    local items = deal:FindItemsByType(DealItemTypes.GOLD, DealItemSubTypes.NONE, source)
    for _, item in ipairs(items or {}) do
        local term = item:GetDuration()
        if term > 0 and turn - item:GetEnactedTurn() < term and item:GetAmount() > 0 then
            return true
        end
    end
    return false
end

local function checkGold(player, count, turn)
    -- Expansion2/UI/Replacements/TopPanel.lua:140
    local treasury = player:GetTreasury()
    local net = treasury:GetGoldYield() - treasury:GetTotalMaintenance()
    if net >= 0 then return end
    local slot = player:GetID()
    for other = 0, count - 1 do
        if other ~= slot and Players[other]:IsAlive() then
            local deals = DealManager.GetPlayerDeals(slot, other)
            for _, deal in ipairs(deals or {}) do
                if ongoing(deal, other, turn) then return "incoming" end
                if player:GetTeam() == Players[other]:GetTeam() and ongoing(deal, slot, turn) then
                    return "outgoing"
                end
            end
        end
    end
end

local function holding(minor)
    local city = Cities.GetCityInPlot(minor.x, minor.y)
    if not city then return "empty" end
    if city:GetOriginalOwner() ~= minor.id then return "replaced" end
    return tostring(city:GetOwner())
end

-- The capital has a palace. A coast start may also have civilization
-- housing, so fresh water alone is insufficient evidence.
local function housing(player, turn)
    local city = player:GetCities():GetCapitalCity()
    if not city then return end
    local growth = city:GetGrowth()
    return table.concat({"CPLHOME", turn, player:GetID(), city:GetX() .. "," .. city:GetY(),
                         growth:GetHousingFromWater(), growth:GetHousing()}, " ")
end

function CplConduct.watch(starts, count, emit)
    local capitals = {}
    for id, plot in pairs(starts) do
        capitals[#capitals + 1] = {id=id, name=PlayerConfigurations[id]:GetCivilizationTypeName(),
                                  x=plot:GetX(), y=plot:GetY()}
    end
    local function review()
        local turn = Game.GetCurrentGameTurn()
        if turn < 2 then return end
        local holds = {}
        for _, minor in ipairs(capitals) do
            local ok, owner = pcall(holding, minor)
            holds[#holds + 1] = minor.name .. "=" .. (ok and owner or "unknown")
        end
        table.sort(holds)
        emit("CPLHOLD " .. turn .. " " .. table.concat(holds, ","))
        local checked = 0
        local alive = PlayerManager.GetAliveMajors()
        for _, player in ipairs(alive) do
            if turn <= 3 then
                local ok, line = pcall(housing, player, turn)
                if ok and line then emit(line) end
            end
            local ok, why = pcall(checkGold, player, count, turn)
            if ok then checked = checked + 1 end
            if not ok or why then
                emit("CPLNET " .. turn .. " " .. player:GetID() .. " " .. (ok and why or "unknown"))
            end
        end
        emit("CPLFUNDS " .. turn .. " " .. checked .. " " .. #alive)
    end
    Events.TurnBegin.Add(review)
end
