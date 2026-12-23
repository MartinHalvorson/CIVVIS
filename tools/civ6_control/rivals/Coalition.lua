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

-- The mod's third and last order, after what to research and which civic to take:
-- a declaration of war on whoever is about to win (`leader`, `attacks` in
-- Plan.lua). It is one this rival could make on the diplomacy screen: the game's
-- own check (`wars` in CivvisReport.lua, which runs where that check exists)
-- names the war, so a friend, an ally or a peace treaty is left in peace. Civ VI
-- decides everything after that: where its armies go and when to talk peace.
local function warOrder(id, target)
    local ask = ExposedMembers and ExposedMembers.CivvisRivalsWars
    if type(ask) ~= "function" then return nil end
    local ok, kind = pcall(ask, id, target)
    return ok and kind and WarTypes and WarTypes[kind]
end

local function joinWar(player, choice)
    local target, diplo = choice.attacks, player:GetDiplomacy()
    if not target or diplo:IsAtWarWith(target) then return end
    local war = warOrder(player:GetID(), target)
    if war then diplo:DeclareWarOn(target, war, true) end
end
