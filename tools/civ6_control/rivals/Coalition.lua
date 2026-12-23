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
