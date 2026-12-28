-- Policy cards for a rival. The game's own AI rates a card that builds walls
-- (Limes) at 500 to 1,800 points and one that doubles what every Campus gets from
-- its neighbors (Natural Philosophy) at 100 to 200, so in ten recorded seats that
-- card was in for 1% of turns 50 to 100 and Rationalism never.
--
-- Keep the rival's choices unless it can improve yields, pay for its army,
-- reinforce a besieged city or supply a Spaceport in the science race.
-- Follow GovernmentScreen.lua:1385-1422 and 1540-1570. Ask for unlocked,
-- legal cards only when changes are free. Ask at the start of the turn the
-- rival completes a civic, just after its own choice. The game refuses
-- a request that comes later.
local cardDistricts, cardBuildings
local function cardTypes()
    if cardDistricts then return end
    cardDistricts, cardBuildings = {}, {}
    local kinds = {DISTRICT_CAMPUS = "campus", DISTRICT_THEATER = "theater", DISTRICT_INDUSTRIAL_ZONE = "industry"}
    for name, kind in pairs(kinds) do
        if GameInfo.Districts[name] then cardDistricts[GameInfo.Districts[name].Index] = kind end
    end
    for row in GameInfo.DistrictReplaces() do
        local kind, own = kinds[row.ReplacesDistrictType], GameInfo.Districts[row.CivUniqueDistrictType]
        if kind and own then cardDistricts[own.Index] = kind end
    end
    local yields = {DISTRICT_CAMPUS = "YIELD_SCIENCE", DISTRICT_THEATER = "YIELD_CULTURE"}
    for row in GameInfo.Building_YieldChanges() do
        local info = GameInfo.Buildings[row.BuildingType]
        if info and not info.IsWonder and yields[info.PrereqDistrict or ""] == row.YieldType then
            cardBuildings[info.Index] = {kind = kinds[info.PrereqDistrict], amount = row.YieldChange}
        end
    end
end

-- What each card adds a turn, in yields. `held` are the cards that are in now: a
-- district already shows the yield a card doubles.
local function cardWorth(player, held)
    cardTypes()
    -- Rationalism and Grand Opera double building yields in the base game.
    -- Each expansion awards half for population and half for adjacency
    -- (Expansion1_Policies.xml in each expansion's Data folder).
    local ruleset = GameConfiguration and GameConfiguration.GetRuleSet and GameConfiguration.GetRuleSet()
    local population, adjacency = 15, 4
    if ruleset == "RULESET_EXPANSION_1" then population, adjacency = 10, 3 end
    local science, culture, production = GameInfo.Yields.YIELD_SCIENCE.Index, GameInfo.Yields.YIELD_CULTURE.Index,
        GameInfo.Yields.YIELD_PRODUCTION.Index
    local own = {campus = science, theater = culture, industry = production}
    local doubled = {campus = held.POLICY_NATURAL_PHILOSOPHY or held.POLICY_FIVE_YEAR_PLAN,
        theater = held.POLICY_AESTHETICS or held.POLICY_SPORTS_MEDIA,
        industry = held.POLICY_FIVE_YEAR_PLAN or held.POLICY_CRAFTSMEN}
    local near, more, count = {campus = 0, theater = 0, industry = 0}, {campus = 0, theater = 0}, 0
    for _, city in player:GetCities():Members() do
        count = count + 1
        local here = {}
        for _, district in city:GetDistricts():Members() do
            local kind = cardDistricts[district:GetType()]
            if kind and district:IsComplete() and not district:IsPillaged() then
                here[kind] = read(district, "GetAdjacencyYield", 0, own[kind]) / (doubled[kind] and 2 or 1)
                near[kind] = near[kind] + here[kind]
            end
        end
        local built = city:GetBuildings()
        for index, info in pairs(cardBuildings) do
            if here[info.kind] and built:HasBuilding(index) then
                local halves = ruleset == "RULESET_STANDARD" and 2
                    or ((city:GetPopulation() >= population and 1 or 0) + (here[info.kind] >= adjacency and 1 or 0))
                more[info.kind] = more[info.kind] + info.amount / 2 * halves
            end
        end
    end
    return {
        POLICY_NATURAL_PHILOSOPHY = 1.25 * near.campus,
        POLICY_FIVE_YEAR_PLAN = 1.25 * near.campus + near.industry,
        POLICY_RATIONALISM = 1.25 * more.campus,
        POLICY_AESTHETICS = near.theater,
        POLICY_SPORTS_MEDIA = near.theater,
        POLICY_GRAND_OPERA = more.theater,
        POLICY_URBAN_PLANNING = count,
    }
end

-- Count only this rival's city-states (ReportScreen.lua:463-467). Raj pays two
-- Science and two Culture per city-state, even before its Gold and Faith. The
-- later cards each add 5% per city-state. Estimate from the rival's own top bar
-- (TopPanel.lua:107,119) and factor out the card's boost if already active.
local function cityStateCards(player, culture, held, worth, idleLeague)
    if not (PlayerManager and PlayerManager.GetAliveMinors) then return end
    local id, diplo = player:GetID(), player:GetDiplomacy()
    local count, met, represented = 0, false, idleLeague
    for _, minor in ipairs(PlayerManager.GetAliveMinors() or {}) do
        local known = read(diplo, "HasMet", nil, minor:GetID())
        if known == true then
            met = true
            local influence = read(minor, "GetInfluence")
            if read(influence, "GetSuzerain", -1) == id then count = count + 1 end
            if represented then
                -- CityStates.lua:1452 displays this player's own Envoys.
                local sent = read(influence, "GetTokensReceived", nil, id)
                represented = type(sent) == "number" and sent >= 1
            end
        elseif known ~= false then
            represented = false
        end
    end
    if count == 0 then return met and represented end
    local function bonus(card, yield, weight)
        if type(yield) ~= "number" or yield <= 0 then return end
        local rate = 0.05 * count
        worth[card] = weight * yield * rate / (held[card] and 1 + rate or 1)
    end
    worth.POLICY_RAJ = (1.25 * 2 + 2) * count
    bonus("POLICY_INTERNATIONAL_SPACE_AGENCY", read(read(player, "GetTechs"), "GetScienceYield"), 1.25)
    bonus("POLICY_COLLECTIVE_ACTIVISM", read(culture, "GetCultureYield"), 1)
    return met and represented
end

-- The rest cannot be counted here. A Settler is not even allowed under Isolationism.
local plainCard = {POLICY_LIBERALISM = 8, POLICY_COLONIZATION = 6, POLICY_ISOLATIONISM = 1}

local function canSlot(culture, row)
    return row and row.Hash and read(culture, "IsPolicyUnlocked", nil, row.Hash) == true
        and read(culture, "IsPolicyObsolete", nil, row.Hash) == false
        -- Only Gathering Storm has these two (GovernmentScreen_Expansion2.lua:9-10): its World Congress can ban a card.
        and (not culture.IsPolicyBanned or read(culture, "IsPolicyBanned", nil, row.Hash) == false)
        and (not culture.CanPolicyBeSlotted or read(culture, "CanPolicyBeSlotted", nil, row.Hash) == true)
end

-- At turn start GetCurrentProductionTypeHash can be zero even though
-- item zero is already a wall. Read that entry the way ProductionHelper.lua
-- (98-155, 183-186) reads the items after it. Keep unknown orders protected.
local function queuedBeforeProduction(queue, settler)
    local entry, orders = read(queue, "GetAt", nil, 0), CityProductionDirectives
    if type(entry) ~= "table" or entry.Directive == nil or not orders then return false end
    if entry.Directive == orders.CONSTRUCT then
        local building = entry.BuildingType and GameInfo.Buildings[entry.BuildingType]
        return building and (building.OuterDefenseHitPoints or 0) <= 0
    elseif entry.Directive == orders.TRAIN then
        local unit = settler and entry.UnitType and GameInfo.Units[entry.UnitType]
        return true, unit and unit.Hash == settler.Hash
    end
    return entry.Directive == orders.ZONE or entry.Directive == orders.PROJECT
end

-- Limes doubles wall production, including the Tsikhe. Keep it when
-- besieged, building walls, or unable to rule out a wall in the queue.
-- Also report whether a Settler is already in production.
local function wallsIdle(player)
    local districts, found = read(player, "GetDistricts"), false
    local settler, training = GameInfo.Units and GameInfo.Units.UNIT_SETTLER, false
    for _, city in player:GetCities():Members() do
        local id = read(city, "GetDistrictID")
        local center = id and read(districts, "FindID", nil, id)
        if read(center, "IsUnderSiege") ~= false then return false end
        local queue = read(city, "GetBuildQueue")
        local size, hash = read(queue, "GetSize"), read(queue, "GetCurrentProductionTypeHash")
        if (size ~= 0 and size ~= 1) or type(hash) ~= "number" then return false end
        if size == 1 and hash == 0 then
            local idle, queuedSettler = queuedBeforeProduction(queue, settler)
            if not idle then return false end
            if queuedSettler then training = true end
        else
            local building = GameInfo.Buildings[hash]
            if building and (building.OuterDefenseHitPoints or 0) > 0 then return false end
            if size == 1 and settler and hash == settler.Hash then training = true end
        end
        found = true
    end
    return found, training
end

-- Limes can be available well before Ancient Walls. Keep it if Masonry
-- is already known or underway, or if the rules use a different prerequisite.
local function beforeWalls(player)
    local walls = GameInfo.Buildings.BUILDING_WALLS
    local masonry = GameInfo.Technologies and GameInfo.Technologies.TECH_MASONRY
    if not walls or walls.PrereqTech ~= "TECH_MASONRY" or not masonry or not masonry.Index then return false end
    local techs = read(player, "GetTechs")
    local current = read(techs, "GetResearchingTech")
    return type(current) == "number" and current >= 0 and current ~= masonry.Index
        and GameInfo.Technologies[current] ~= nil and read(techs, "HasTech", nil, masonry.Index) == false
end

local function unitDiscount(player, discount)
    local units, total = read(player, "GetUnits"), 0
    if units and units.Members then
        for _, unit in units:Members() do
            local info = unitInfo(unit)
            if info then total = total + math.min(discount, info.Maintenance or 0) end
        end
    end
    return total
end

-- Use the same net income as the top bar. Look ahead eight turns because
-- the rival may finish several turns in the red before its next free change.
local function shortOfGold(player, held)
    local treasury = read(player, "GetTreasury")
    local gold = read(treasury, "GetGoldBalance")
    local income, cost = read(treasury, "GetGoldYield"), read(treasury, "GetTotalMaintenance")
    if type(gold) ~= "number" or type(income) ~= "number" or type(cost) ~= "number" then return false end
    -- The top bar already includes an active discount. Estimate the cost
    -- of dropping it from each unit's base upkeep before spending a wildcard.
    local discount = held.POLICY_LEVEE_EN_MASSE and 2 or held.POLICY_CONSCRIPTION and 1
    if discount then cost = cost + unitDiscount(player, discount) end
    return cost > income and gold <= 8 * (cost - income)
end

-- CitySupport.lua:620 reads the city center's siege flag. If a center
-- cannot be read, keep a held Bastions but do not add one on that evidence.
local function underSiege(player)
    local districts, known = read(player, "GetDistricts"), true
    for _, city in player:GetCities():Members() do
        local id = read(city, "GetDistrictID")
        local center = id and read(districts, "FindID", nil, id)
        local siege = read(center, "IsUnderSiege")
        if siege == true then return true end
        if siege ~= false then known = false end
    end
    if known then return false end
end

-- Use a vacancy first. For upkeep we can also give up idle Limes.
-- If the yield pass filled the last wildcard, take back its smallest
-- gain. Never take an incumbent card or the other military choice for it.
local function militarySlot(player, slots, total, limes)
    local empty, wild, gain
    for i = 0, total - 1 do
        local slot = slots[i]
        if slot.kind == "SLOT_MILITARY" or slot.kind == "SLOT_WILDCARD" then
            if not slot.row then
                if slot.kind == "SLOT_MILITARY" then empty = slot else wild = slot end
            elseif slot.newYield and (not gain or slot.worth < gain.worth) then gain = slot end
        end
    end
    return empty or wild or (limes and wallsIdle(player) and limes) or gain
end

-- Cut up to two Gold per unit with Levée en Masse, one with Conscription.
local function cutUpkeep(player, culture, slots, total, held, limes)
    if held.POLICY_CONSCRIPTION or held.POLICY_LEVEE_EN_MASSE then return false end
    local paid = read(read(player, "GetTreasury"), "GetUnitMaintenance")
    if not (type(paid) == "number" and paid > 0) then return false end
    local target = militarySlot(player, slots, total, limes)
    if not target then return false end
    for _, name in ipairs({"POLICY_LEVEE_EN_MASSE", "POLICY_CONSCRIPTION"}) do
        local row = GameInfo.Policies[name]
        if canSlot(culture, row) and row.GovernmentSlotType == "SLOT_MILITARY" then
            target.row, target.newYield = row, nil
            return true
        end
    end
    return false
end

-- In Gathering Storm, Aerospace Contractors gives each Spaceport city
-- 3 Aluminum and 3 Power. Start stocking up after the Mars Colony so the
-- rival can build laser stations as soon as it gets Offworld Mission.
local function laserSupply(player, job)
    if job ~= "RESEARCH" and job ~= "LAUNCH" and job ~= "LASER" then return end
    local card = GameInfo.Policies.POLICY_FUTURE_VICTORY_SCIENCE
    local mars = GameInfo.Projects and GameInfo.Projects.PROJECT_LAUNCH_MARS_BASE
    if card and card.GovernmentSlotType == "SLOT_WILDCARD" and mars
        and read(read(player, "GetStats"), "GetNumProjectsAdvanced", 0, mars.Index) > 0 then return card end
end

-- Only give up Tourism. If the Tourism card is in an economic slot,
-- an economic policy in a wildcard can move there without losing its effect.
local function equipContractors(slots, total, card, short)
    local target, economic, spare, empty
    for i = 0, total - 1 do
        local slot = slots[i]
        local name = slot.row and slot.row.PolicyType
        local tourism = name == "POLICY_HERITAGE_TOURISM" or name == "POLICY_SATELLITE_BROADCASTS"
        if slot.kind == "SLOT_WILDCARD" then
            -- A rival in debt may need the vacancy for a discount on upkeep.
            if not slot.row and not short then slot.row = card return true end
            if tourism then target = i end
            if slot.row and slot.row.GovernmentSlotType == "SLOT_ECONOMIC" then spare = i end
        elseif slot.kind == "SLOT_ECONOMIC" then
            if not slot.row then empty = i elseif tourism then economic = i end
        end
    end
    local move = empty or (not target and economic)
    if move and spare then
        slots[move].row, slots[spare].row = slots[spare].row, card
    elseif target then
        slots[target].row = card
    else
        return false
    end
    return true
end

-- The slots of the government screen's request, or nil when the rival's own choice stands.
-- Heritage Tourism doubles the base Tourism of housed Art and Artifacts.
-- Use the same cutoff as heritage_tourism_takes_the_held_art.rs. Read the
-- rival's own occupied slots as GreatWorksOverview.lua:195-210 does.
local heritageYield = {
    GREATWORKOBJECT_SCULPTURE = 2, GREATWORKOBJECT_PORTRAIT = 2,
    GREATWORKOBJECT_LANDSCAPE = 2, GREATWORKOBJECT_RELIGIOUS = 2,
    GREATWORKOBJECT_ARTIFACT = 3,
}
local function holdsEnoughArt(player)
    if not GameInfo.GreatWorks then return false end
    local gain = 0
    for _, city in player:GetCities():Members() do
        local built = city:GetBuildings()
        if built and built.GetNumGreatWorkSlots then
            for row in GameInfo.Buildings() do
                if built:HasBuilding(row.Index) then
                    for slot = 0, read(built, "GetNumGreatWorkSlots", 0, row.Index) - 1 do
                        local work = read(built, "GetGreatWorkInSlot", -1, row.Index, slot)
                        if work >= 0 then
                            local kind = read(built, "GetGreatWorkTypeFromIndex", -1, work)
                            local info = kind >= 0 and GameInfo.GreatWorks[kind]
                            gain = gain + (info and heritageYield[info.GreatWorkObjectType] or 0)
                            if gain >= 8 then return true end
                        end
                    end
                end
            end
        end
    end
    return false
end

local function betterCards(player, culture, job, asleep)
    local slots, held, total = {}, {}, read(culture, "GetNumPolicySlots")
    if type(total) ~= "number" or total <= 0 then return nil end
    for i = 0, total - 1 do
        -- The screen uses -1 for an empty slot. Never clear an unreadable card.
        local index = read(culture, "GetSlotPolicy", nil, i)
        local row = type(index) == "number" and index >= 0 and GameInfo.Policies[index]
        local slotType = read(culture, "GetSlotType", nil, i)
        local kind = slotType and GameInfo.GovernmentSlots[slotType]
        if not kind or (index ~= -1 and not row) then return nil end
        slots[i] = {row = row, kind = kind.GovernmentSlotType}
        if row then held[row.PolicyType] = true end
    end
    local worth, short = cardWorth(player, held), shortOfGold(player, held)
    if (job == "TOUR" or job == "STAGE") and (held.POLICY_HERITAGE_TOURISM
        or canSlot(culture, GameInfo.Policies.POLICY_HERITAGE_TOURISM)) and holdsEnoughArt(player) then
        worth.POLICY_HERITAGE_TOURISM = math.huge
    end
    local bastions = GameInfo.Policies.POLICY_BASTIONS
    local defend = not held.POLICY_BASTIONS and canSlot(culture, bastions)
        and bastions.GovernmentSlotType == "SLOT_MILITARY"
    local siege
    if held.POLICY_BASTIONS or defend then siege = underSiege(player) end
    local supply = laserSupply(player, job)
    -- Claim a wildcard before the yield cards take the same opening.
    local changed = supply and not held[supply.PolicyType] and canSlot(culture, supply)
        and equipContractors(slots, total, supply, short)
    -- Skyscrapers unlocks with Civil Engineering. Use its wonder bonus
    -- while the city has a legal Statue bid, and keep it during the build.
    if job == "STATUE" then worth.POLICY_SKYSCRAPERS = 15 end
    -- Only consider switching from Diplomatic League to another diplomatic card
    -- if the rival is out of Envoys (CityStates.lua:635).
    local influence = held.POLICY_DIPLOMATIC_LEAGUE and read(player, "GetInfluence")
    local idleLeague = influence and read(influence, "GetTokensToGive") == 0
    local represented = cityStateCards(player, culture, held, worth, idleLeague)
    local settlerSlot, limes, league
    for _, slot in pairs(slots) do
        local name = slot.row and slot.row.PolicyType
        if represented and name == "POLICY_DIPLOMATIC_LEAGUE"
            and (slot.kind == "SLOT_DIPLOMATIC" or slot.kind == "SLOT_WILDCARD") then league = slot end
        if name == "POLICY_LIMES" and (slot.kind == "SLOT_MILITARY" or slot.kind == "SLOT_WILDCARD") then
            limes = slot
        end
        slot.worth = name and (worth[name] or plainCard[name] or 5) or 0
        -- When short of Gold, leave Limes to cutUpkeep. A yield card can
        -- otherwise take its wildcard only if no city needs the wall bonus.
        slot.reserved = supply and name == supply.PolicyType
            or name == "POLICY_BASTIONS" and siege ~= false
            or short and (name == "POLICY_LIMES" or name == "POLICY_CONSCRIPTION"
                or name == "POLICY_LEVEE_EN_MASSE")
        if not slot.reserved and name == "POLICY_LIMES" and slot.kind == "SLOT_WILDCARD" then
            local idle, training = wallsIdle(player)
            slot.reserved = not idle
            if idle and training then settlerSlot = slot end
        end
    end
    local wanted = {}
    for name, value in pairs(worth) do
        local row = GameInfo.Policies[name]
        if value >= 4 and not held[name] and canSlot(culture, row) then
            wanted[#wanted+1] = {row = row, worth = value}
        end
    end
    table.sort(wanted, function(a, b)
        if a.worth ~= b.worth then return a.worth > b.worth end
        return a.row.Index < b.row.Index
    end)
    for _, card in ipairs(wanted) do
        local best, kind = nil, card.row.GovernmentSlotType
        for i = 0, total - 1 do
            local slot = slots[i]
            -- New diplomatic choices only fill vacancies or replace an idle
            -- League. Leave other diplomatic, alliance and defense plans alone.
            local replace = kind ~= "SLOT_DIPLOMATIC" or not slot.row
                or (idleLeague and slot.row.PolicyType == "POLICY_DIPLOMATIC_LEAGUE")
            -- For equal gains, leave the wildcard free for another type.
            if replace and not slot.reserved and (slot.kind == kind or slot.kind == "SLOT_WILDCARD")
                and slot.worth < card.worth
                and (not best or slot.worth < slots[best].worth
                    or (slot.worth == slots[best].worth and slot.kind == kind and slots[best].kind ~= kind)) then
                best = i
            end
        end
        if best then
            if not slots[best].row then slots[best].newYield = true end
            slots[best].row, slots[best].worth, changed = card.row, card.worth, true
        end
    end
    if short and cutUpkeep(player, culture, slots, total, held, limes) then changed = true end
    if defend and siege then
        local target = militarySlot(player, slots, total)
        if target then target.row, changed = bastions, true end
    end
    -- Only spend the idle wildcard if all other cards would stay in place.
    if not changed and settlerSlot and not held.POLICY_COLONIZATION and beforeWalls(player) then
        local card = GameInfo.Policies.POLICY_COLONIZATION
        if canSlot(culture, card) then settlerSlot.row, changed = card, true end
    end
    -- The League doubles only the first Envoy. If every known city-state
    -- has one already, earn +4 or +2 Influence per turn instead, as in
    -- src/ai/policy_deck.rs. Give the yield and defense choices first pick.
    if league and league.row.PolicyType == "POLICY_DIPLOMATIC_LEAGUE"
        and not held.POLICY_GUNBOAT_DIPLOMACY and not held.POLICY_CHARISMATIC_LEADER then
        for _, name in ipairs({"POLICY_GUNBOAT_DIPLOMACY", "POLICY_CHARISMATIC_LEADER"}) do
            local card = GameInfo.Policies[name]
            if canSlot(culture, card) and card.GovernmentSlotType == "SLOT_DIPLOMATIC" then
                league.row, changed = card, true
                break
            end
        end
    end
    if not changed and not asleep then return nil end
    local clear, add = {}, {}
    for i = 0, total - 1 do
        -- Confirm is disabled until every slot is filled. Leave the whole
        -- choice to Civ VI when we cannot complete the set ourselves.
        if not (slots[i].row and slots[i].row.Hash) then return nil end
        clear[#clear+1] = i
        add[i] = slots[i].row.Hash
    end
    return clear, add
end

local function cardWindow(id)
    local player = Players[id]
    if not eligible(player) then return end
    local culture = player:GetCulture()
    if not (culture and culture.RequestPolicyChanges) then return end
    -- GovernmentScreen.lua:842-852,1383-1401. Check the acting player's
    -- edit window as well as the cost. An empty slot can open it between civics.
    -- One of the screen's checks is left out on purpose: `PolicyChangeMade`. The
    -- game's own AI has often changed its cards already when this is asked (472 of
    -- 743 windows in six recorded games). This takes the place of that choice in
    -- the same free window, once a turn, and the rival still ends it with one full set.
    -- Not in the turn of a new government: those cards are for its slots, which show
    -- only the turn after (28 of 31 requests that met other slots left a gap, 3 of 312 others).
    local ok, allowed = pcall(Game and Game.IsAllowStrategicCommands, id)
    if not ok or allowed ~= true or read(culture, "GovernmentChangeMade") ~= false
        or read(culture, "GetCostToUnlockPolicies") ~= 0 then return end
    if read(culture, "CivicCompletedThisTurn") ~= true then
        local open = read(culture, "GetNumPolicySlotsOpen")
        if type(open) ~= "number" or open <= 0 then return end
    end
    return player, culture
end

-- A new government leaves the cards in their slots and takes their effects away
-- until they are slotted again. The screen clears and fills every slot each time
-- (GovernmentScreen.lua:1559-1570), so a person never meets this. The game's own
-- AI changes one card and leaves the rest: in 384 recorded games a quarter of all
-- card turns were lost. So this is the government of each rival's last whole set,
-- and under another the set goes out again, also where it stays as it is.
local sentUnder = {}
local function sendCards(id, player, culture, job)
    local government = read(culture, "GetCurrentGovernment")
    local clear, add = betterCards(player, culture, job, sentUnder[id] ~= government)
    if not clear then return end
    culture:RequestPolicyChanges(clear, add)
    sentUnder[id] = government
end

-- The gameplay callback can see the previous turn's deck. In Single Player
-- the rival's own policy changes reach the UI before PlayerTurnActivated
-- (UnitFlagManager.lua:2044). By deactivation a request is already too late.
-- Carry only the seat's intent across that gap. A card can have changed
-- slots, so even a partial update of the old deck can leave an empty slot.
local pendingCards, activatedCards = {}, {}
local function onCardTurn(id)
    if type(id) ~= "number" then return end
    local turn = Game.GetCurrentGameTurn()
    local pending = pendingCards[id]
    pendingCards[id], activatedCards[id] = nil, turn
    if not pending or pending.turn ~= turn then return end
    local player, culture = cardWindow(id)
    if not player or read(player, "IsTurnActive") ~= true then return end
    sendCards(id, player, culture, pending.job)
end

local waitForCards = false
if civvisGame and not GameConfiguration.IsAnyMultiplayer() and Events and Events.PlayerTurnActivated then
    waitForCards = pcall(function()
        Events.PlayerTurnActivated.Add(function(id)
            local ok, why = pcall(onCardTurn, id)
            if not ok then print("CIVVIS AI fix could not choose cards", id, tostring(why)) end
        end)
    end)
end

local function chooseCards(id, job, turn)
    pendingCards[id] = nil
    local player, culture = cardWindow(id)
    if not player then return end
    -- Even a deck we would keep can change before activation. Score it
    -- just once, when we can act. At the first seat the UI turn can still
    -- be one behind, so use the turn passed by gameplay for the hand-off.
    if waitForCards and type(turn) == "number" and activatedCards[id] ~= turn
        and player.IsTurnActive and read(culture, "GetNumPolicySlotsOpen") == 0 then
        pendingCards[id] = {turn = turn, job = job}
        return
    end
    sendCards(id, player, culture, job)
end
