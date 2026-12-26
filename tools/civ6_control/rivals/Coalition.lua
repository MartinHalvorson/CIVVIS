-- What a rival thinks of whoever is about to win (`leader` in Plan.lua). Civ VI's
-- opinions decide whom a rival befriends, denounces and attacks. This is one of
-- them, 30 points and one fewer each turn, with a reason the leader can read on the
-- diplomacy screen: "We are winning. They fear us." (FEARS in priorities.py). It
-- comes back every twenty turns of the threat, or ten once a win is near.
local fearKey = "CivvisRivalsFears1_"
local function fear(player, choice, turn)
    local target = choice.fears
    if not target then return end
    -- Nothing at all comes back, not nil, before the first one: tonumber() of that fails.
    local last = player:GetProperty(fearKey .. target)
    if last and turn - last < (choice.urgent and 10 or 20) then return end
    local leader = PlayerConfigurations[target]:GetLeaderTypeName()
    -- The opinion names a leader, not a seat. With the setup option that lets two
    -- seats share a leader on, it would hold against both, so it is left out.
    for _, other in ipairs(PlayerManager.GetAliveMajors()) do
        local id = other:GetID()
        if id ~= target and PlayerConfigurations[id]:GetLeaderTypeName() == leader then return end
    end
    local opinion = "CIVVIS_FEARS_" .. tostring(leader)
    -- A leader added by a mod that loads after this one has no such row.
    if not GameInfo.Modifiers[opinion] then return end
    player:SetProperty(fearKey .. target, turn)
    player:AttachModifierByID(opinion)
end

-- A declaration against a runaway or an exposed capital must be one
-- this rival could make on the diplomacy screen. The game's
-- own check (`wars` in CivvisReport.lua, which runs where that check exists)
-- names the war, so a friend, an ally or a peace treaty is left in peace. Civ VI
-- decides everything after that: where its armies go and when to talk peace.
local function warOrder(id, target)
    local ask = ExposedMembers and ExposedMembers.CivvisRivalsWars
    if type(ask) ~= "function" then return nil end
    local ok, kind = pcall(ask, id, target)
    return ok and kind and WarTypes and WarTypes[kind]
end

-- The game script's cities cannot say whether they are an original capital. The interface's can (Expansion2 CityBannerManager.lua:1765).
local function originalCapital(city)
    local ask = ExposedMembers and ExposedMembers.CivvisRivalsOriginal
    return ask ~= nil and ask(city:GetOwner(), city:GetID()) == true
end

-- SiegeTheDay can open its own campaign. As in war_opening.rs, wait
-- for a first strike on an unwalled objective. Civ VI chooses movement,
-- so require a capture unit and a second attacker already in the field.
local function inReach(player, city, sight)
    if not city then return false end
    local x, y = city:GetX(), city:GetY()
    if not read(sight, "IsVisible", false, x, y) or not originalCapital(city) then return false end
    local plot = Map.GetPlot(x, y)
    -- Its number: GetArea gives an object, and nothing says that two calls give the same one.
    local area = read(plot, "GetAreaID")
    if not area or not CityManager or not CityManager.GetDistrictAt or not DefenseTypes then return false end
    local center = CityManager.GetDistrictAt(plot)
    if read(center, "GetMaxDamage", -1, DefenseTypes.DISTRICT_OUTER) ~= 0 then return false end
    local defence = read(center, "GetDefenseStrength")
    if not defence then return false end
    local force, capture = 0, false
    for _, unit in player:GetUnits():Members() do
        local info = unitInfo(unit)
        if info and info.Domain == "DOMAIN_LAND" and info.PromotionClass ~= "PROMOTION_CLASS_RECON"
            and not read(unit, "IsEmbarked", true) and not read(unit, "IsDelayedDeath", false)
            and read(unit, "GetDamage", 100) <= 25 then
            local ux, uy = unit:GetX(), unit:GetY()
            local distance = Map.GetPlotDistance(x, y, ux, uy)
            local melee, ranged = info.Combat or 0, info.RangedCombat or 0
            if distance <= 2 and math.max(melee, ranged) > 0 and math.max(melee, ranged) + 5 >= defence
                and read(Map.GetPlot(ux, uy), "GetAreaID") == area then
                force = force + 1
                if melee > 0 and ranged == 0 and (info.Bombard or 0) == 0 then capture = true end
                if capture and force >= 2 then return true end
            end
        end
    end
    return false
end

local function campaignTarget(player, campaign)
    local id = player:GetID()
    local sight = PlayersVisibility and PlayersVisibility[id]
    if not sight or not Map.GetPlotDistance then return nil end
    local best, weakest
    -- Only met majors on opposing teams are in the observed strength table.
    for target, strength in pairs(campaign.rivals) do
        if strength > 0 and campaign.strength > strength * 1.25
            and (not best or strength < weakest or (strength == weakest and target < best)) then
            local cities = Players[target]:GetCities()
            if inReach(player, read(cities, "GetCapitalCity"), sight) and warOrder(id, target) then
                best, weakest = target, strength
            end
        end
    end
    return best
end

local function joinWar(player, choice)
    local target, diplo = choice.attacks, player:GetDiplomacy()
    if not target and choice.campaign then target = campaignTarget(player, choice.campaign) end
    if not target or diplo:IsAtWarWith(target) then return end
    local war = warOrder(player:GetID(), target)
    if war then diplo:DeclareWarOn(target, war, true) end
end
