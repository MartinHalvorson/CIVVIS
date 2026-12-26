-- The setup screen keeps the ordinary game difficulty separate. A saved
-- lv5 to lv8 game still has the game's own starts and the old raises.
-- ai1 to ai8 games hand out one complete package per computer player.
local CivvisControlConfig = (function()
    -- In brackets: Civ VI has no value at all, not nil, for a setting a save lacks.
    local picked = tostring((GameConfiguration.GetValue("CIVVIS_BONUSES")))
    local exact = picked == "fair4" and 4 or tonumber(string.match(picked, "^ai([1-8])$"))
    local level = exact or tonumber(string.match(picked, "^lv(%d+)$"))
    if level == nil or (not exact and not civvisGame) then return {} end
    local seats
    return {
        HandicapSinglePlayer = true,
        HotseatAgentCheatNewGame = true,
        HandicapExact = exact ~= nil,
        HandicapFairPrince = picked == "fair4",
        HandicapNetwork = not localGame,
        HandicapSeats = function()
            if seats then return seats end
            local found = {}
            for _, player in ipairs(originalMajors()) do
                local id = player:GetID()
                local selected = civvisGame and civvisSeat(id)
                -- A saved turn can briefly mark a computer seat as human.
                -- Wait for the same assignment that our AI will use.
                if civvisGame and not assigned then return {} end
                if selected then
                    found[tostring(id)] = level - 4
                elseif exact and not player:IsHuman() and (not civvisGame or assigned[id] == false) then
                    -- In a split lineup the original opponents keep the
                    -- actual effects and difficulty of their own rows.
                    found[tostring(id)] = "stock"
                end
            end
            if next(found) ~= nil then seats = found end
            return found
        end,
    }
end)()
