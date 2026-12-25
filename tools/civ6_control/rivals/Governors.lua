-- The opening of culture_pingala_first.rs. Connoisseur brings the next
-- civic (and title) closer, then Researcher pays for the technology tree.
-- Only Gathering Storm pays these per citizen. In Rise and Fall the same
-- names speed up building construction instead (Expansion1_Governors.xml
-- in Expansion2/Data:434-439 and Expansion1/Data:398-403 respectively).
local function earlyTitle(id, support)
    local player = Players[id]
    if not eligible(player) or support == "GUARD" or support == "SCREEN" then return end
    if not (GameInfo.Modifiers and GameInfo.Modifiers.CONNOISSEUR_CULTURE_CITIZEN
        and GameInfo.Modifiers.RESEARCHER_SCIENCE_CITIZEN and PlayerOperations
        and PlayerOperations.PARAM_GOVERNOR_TYPE and UI and UI.RequestPlayerOperation) then return end
    local secret = GameConfiguration.GetValue("GAMEMODE_SECRETSOCIETIES")
    if secret and tonumber(secret) ~= 0 then return end
    local ok, allowed = pcall(Game.IsAllowStrategicCommands, id)
    if not ok or allowed ~= true then return end
    local governors = read(player, "GetGovernors")
    local spent = read(governors, "GetGovernorPointsSpent")
    local titles = read(governors, "GetGovernorPoints")
    if not spent or spent >= 3 or not titles or titles <= spent then return end
    local pingala = GameInfo.Governors and GameInfo.Governors.GOVERNOR_THE_EDUCATOR
    if not (pingala and pingala.Hash and pingala.Index) then return end
    -- The panel tests hashes and sends row indexes. Give at most one
    -- order, then read the actual roster again next turn. Civ VI posts
    -- its own Governors and can still move one to shore up Loyalty.
    -- Expansion2/UI/Additions/GovernorPanel.lua:54-100,553-581 and
    -- GovernorDetailsPanel.lua:186.
    local held = read(governors, "HasGovernor", nil, pingala.Hash)
    local params = {[PlayerOperations.PARAM_GOVERNOR_TYPE] = pingala.Index}
    if held == false and spent == 0 and PlayerOperations.APPOINT_GOVERNOR
        and read(governors, "CanAppoint") == true
        and read(governors, "CanEverAppointGovernor", false, pingala.Hash) == true then
        UI.RequestPlayerOperation(id, PlayerOperations.APPOINT_GOVERNOR, params)
    elseif held == true and PlayerOperations.PROMOTE_GOVERNOR and PlayerOperations.PARAM_GOVERNOR_PROMOTION_TYPE
        and GameInfo.GovernorPromotions then
        for _, name in ipairs({"GOVERNOR_PROMOTION_EDUCATOR_CONNOISSEUR", "GOVERNOR_PROMOTION_EDUCATOR_RESEARCHER"}) do
            local row = GameInfo.GovernorPromotions[name]
            if row and row.Hash and row.Index and read(governors, "CanEarnPromotion", false, pingala.Hash, row.Hash) == true then
                params[PlayerOperations.PARAM_GOVERNOR_PROMOTION_TYPE] = row.Index
                UI.RequestPlayerOperation(id, PlayerOperations.PROMOTE_GOVERNOR, params)
                return
            end
        end
    end
end

if ExposedMembers then
    ExposedMembers.CivvisRivalsTitle = civvisGame and earlyTitle or nil
end
