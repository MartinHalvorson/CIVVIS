-- "CIVVIS bonuses" on the setup screen (CivvisSetup.sql): every computer player CIVVIS plays
-- (Observe.lua, `civvisSeat`) is raised to the level picked there, past what its difficulty
-- gives it. The bonus script below this one does the giving; these are its settings. The
-- files are in a game only when a level was picked (`CivvisBonusesPicked` in the modinfo).
local CivvisControlConfig = (function()
    local picked = tostring(GameConfiguration.GetValue("CIVVIS_BONUSES"))
    local level = tonumber(string.match(picked, "^lv(%d+)$"))
    if not civvisGame or level == nil then return {} end
    local seats
    return {
        HandicapSinglePlayer = true,
        HotseatAgentCheatNewGame = true,
        HandicapSeats = function()
            if seats then return seats end
            local found = {}
            for _, player in ipairs(originalMajors()) do
                -- Level 4 on the setup screen is Prince, the bottom of the scale.
                if civvisSeat(player:GetID()) then found[tostring(player:GetID())] = level - 4 end
            end
            if next(found) ~= nil then seats = found end
            return found
        end,
    }
end)()
