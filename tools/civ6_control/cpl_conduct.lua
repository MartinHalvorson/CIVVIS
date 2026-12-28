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

local function suzerain(id)
    local minor = Players[id]
    if not minor:IsAlive() then return "gone" end
    local owner = minor:GetInfluence():GetSuzerain()
    if owner == -1 then return "none" end
    return PlayerConfigurations[owner]:GetCivilizationTypeName() .. ":" .. tostring(owner)
end

-- The UI identifies a religion by its actual atlas tile. Its displayed
-- name may be customized and is not proof that its icon is distinct.
local function faith(turn, count)
    local religion, icons = Game.GetReligion(), {}
    for _, founded in ipairs(religion:GetReligions()) do
        local index = founded.Religion
        local row = GameInfo.Religions[index]
        if not row.Pantheon and religion:HasBeenFounded(index) then
            -- Base/Assets/UI/ReligionScreen.lua SIZE_RELIGION_ICON_SMALL.
            -- Icons_Religions.xml ships 22, 50 and 100. Size 32 has no atlas.
            local x, y, sheet = IconManager:FindIconAtlas("ICON_" .. row.ReligionType, 22)
            assert(type(sheet) == "string" and #sheet > 0 and x and y)
            local key = sheet:lower():gsub(".", function(ch) return string.format("%02x", string.byte(ch)) end)
            icons[#icons + 1] = founded.Founder .. "=" .. row.ReligionType .. "@" .. x .. ":" .. y .. ":" .. key
        end
    end
    table.sort(icons)
    local states = {}
    for seat = 0, count - 1 do
        local ok, state = pcall(function()
            local player = Players[seat]
            if not player:IsAlive() then return "g" end
            return player:GetReligion():CanCreatePantheon() and "y" or "."
        end)
        states[seat + 1] = ok and state or "x"
    end
    return "CPLFAITH " .. turn .. " " .. table.concat(states) .. " "
        .. (#icons > 0 and table.concat(icons, ",") or "-")
end

function CplConduct.watch(starts, count, emit)
    emit("CIVVISCPL religion_icons=1")
    local capitals = {}
    for id, plot in pairs(starts) do
        capitals[#capitals + 1] = {id=id, name=PlayerConfigurations[id]:GetCivilizationTypeName(),
                                  x=plot:GetX(), y=plot:GetY()}
    end
    -- Firaxis names the transfer event CityTransfered in its tutorial loader.
    -- A removal can also be a transfer. Count signals, never infer distinct
    -- cities or conquests from the number of callbacks.
    local observers, changes = 0, 0
    local function watch(event, kind)
        if not event or not event.Add then return end
        event.Add(function(owner, id)
            changes = changes + 1
            local line = "CPLCITY " .. Game.GetCurrentGameTurn() .. " " .. kind .. " " ..
                         tostring(owner) .. " " .. tostring(id)
            -- A minor can destroy a major's city without transferring a
            -- city-state or causing Firaxis to open Cultural_Identity.csv.
            -- Check all original plots in the callback, between turn samples.
            if kind == "removed" and type(owner) == "number" and owner >= 0 and owner < count then
                local intact = {}
                for _, minor in ipairs(capitals) do
                    local ok, current = pcall(holding, minor)
                    if ok and current == tostring(minor.id) then
                        intact[#intact + 1] = minor.name .. "=" .. current
                    end
                end
                if #intact == #capitals and #capitals > 0 then
                    table.sort(intact)
                    line = line .. " " .. table.concat(intact, ",")
                end
            end
            emit(line)
        end)
        observers = observers + 1
    end
    watch(Events.CityTransfered, "transfer")
    watch(Events.CityRemovedFromMap, "removed")
    watch(Events.CityLiberated, "liberated")
    -- These events are also used by the stock city-state and governor panels.
    -- Save transitions within a turn as well as the next turn's reading.
    local influence, hooks = {}, 0
    local function survey(snapshot)
        local turn = Game.GetCurrentGameTurn()
        if turn < 2 then return end
        for _, minor in ipairs(capitals) do
            local ok, name = pcall(suzerain, minor.id)
            local current = ok and name or "unknown"
            local old = influence[minor.id]
            if old and old ~= current then
                emit("CPLSHIFT " .. turn .. " " .. minor.name .. " " .. old .. " " .. current)
            end
            influence[minor.id] = current
            if snapshot then snapshot[#snapshot + 1] = minor.name .. "=" .. current end
        end
    end
    -- The stock governor panel uses (city owner, city ID, player, governor
    -- index). Governors.csv supplies only a civilization for the player.
    -- A draft can give the same civilization to two different leaders.
    local governorHooks, assignments = 0, 0
    local function assignment(kind, cityOwner, cityID, owner, index)
        local info = GameInfo.Governors[index]
        local city = CityManager.GetCity(cityOwner, cityID)
        local actor = PlayerConfigurations[owner]:GetCivilizationTypeName() .. ":" .. tostring(owner)
        local target = city and city:GetName():gsub("%s", "_") or "unknown"
        return table.concat({"CPLGOV", Game.GetCurrentGameTurn(), kind, actor, info.Name,
            cityOwner, cityID, target}, " ")
    end
    local function observeGovernor(event, kind)
        if not event or not event.Add then return end
        event.Add(function(...)
            assignments = assignments + 1
            local ok, line = pcall(assignment, kind, ...)
            emit(ok and line or "CPLGOV " .. Game.GetCurrentGameTurn() .. " unknown")
            survey(nil)
        end)
        governorHooks = governorHooks + 1
    end
    observeGovernor(Events.GovernorAssigned, "assigned")
    observeGovernor(Events.GovernorEjected, "ejected")
    -- Amani's destination, establishment and influence at the turn boundary
    -- are independent of callback order within the preceding turn.
    local function amani(slot)
        local player = Players[slot]
        if not player:IsAlive() then return "gone" end
        local info = GameInfo.Governors["GOVERNOR_THE_AMBASSADOR"]
        local governor = player:GetGovernors():GetGovernor(info.Hash)
        if not governor then return "none" end
        local city = governor:GetAssignedCity()
        if not city then return "unassigned" end
        local owner = city:GetOwner()
        local tokens = owner >= count and Players[owner]:GetInfluence():GetTokensReceived(slot) or 0
        return table.concat({owner, city:GetID(), governor:IsEstablished() and 1 or 0, tokens}, ":")
    end
    local function track(event)
        if not event or not event.Add then return end
        event.Add(function() survey(nil) end)
        hooks = hooks + 1
    end
    track(Events.InfluenceChanged)
    track(Events.InfluenceGiven)
    if Events.GovernorAssigned and Events.GovernorAssigned.Add then hooks = hooks + 1 end
    track(Events.GovernorChanged)
    local function review()
        local turn = Game.GetCurrentGameTurn()
        if turn < 2 then return end
        -- A capped run can stop on the first log write at TurnBegin.
        -- Keep all readings from this turn in the same write.
        local batch = {"CPLWATCH " .. turn .. " " .. observers .. " " .. changes}
        local function note(line) batch[#batch + 1] = line end
        local okFaith, devotion = pcall(faith, turn, count)
        note(okFaith and devotion or "CPLFAITH " .. turn .. " unknown")
        if not okFaith then
            note("CPLFAITHERROR " .. turn .. " " .. tostring(devotion):gsub("[\r\n]", " "))
        end
        local seats = {}
        for slot = 0, count - 1 do
            local ok, state = pcall(amani, slot)
            seats[#seats + 1] = PlayerConfigurations[slot]:GetCivilizationTypeName()
                .. ":" .. slot .. "=" .. (ok and state or "unknown")
        end
        note("CPLCOURT " .. turn .. " " .. governorHooks .. " " .. assignments .. " " .. table.concat(seats, ","))
        local envoys = {}
        survey(envoys)
        table.sort(envoys)
        note("CPLLEAD " .. turn .. " " .. hooks .. " " .. table.concat(envoys, ","))
        local holds = {}
        for _, minor in ipairs(capitals) do
            local ok, owner = pcall(holding, minor)
            holds[#holds + 1] = minor.name .. "=" .. (ok and owner or "unknown")
        end
        table.sort(holds)
        note("CPLHOLD " .. turn .. " " .. table.concat(holds, ","))
        local checked = 0
        local alive = PlayerManager.GetAliveMajors()
        for _, player in ipairs(alive) do
            if turn <= 3 then
                local ok, line = pcall(housing, player, turn)
                if ok and line then note(line) end
            end
            local ok, why = pcall(checkGold, player, count, turn)
            if ok then checked = checked + 1 end
            if not ok or why then
                note("CPLNET " .. turn .. " " .. player:GetID() .. " " .. (ok and why or "unknown"))
            end
        end
        note("CPLFUNDS " .. turn .. " " .. checked .. " " .. #alive)
        emit(table.concat(batch, "\n"))
    end
    Events.TurnBegin.Add(review)
end
