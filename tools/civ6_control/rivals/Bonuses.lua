-- The setup screen keeps the ordinary game difficulty separate. A saved
-- lv5 to lv8 game still has the game's own starts and the old raises.
-- ai1 to ai8 and difficulty games hand out one complete package per computer
-- player, with zero AI bonuses for CIVVIS seats up through Lv 4 (Prince).
local CivvisControlConfig = (function()
    local DIFFICULTY_NUMBERS = {
        DIFFICULTY_SETTLER = 1, DIFFICULTY_CHIEFTAIN = 2, DIFFICULTY_WARLORD = 3,
        DIFFICULTY_PRINCE = 4, DIFFICULTY_KING = 5, DIFFICULTY_EMPEROR = 6,
        DIFFICULTY_IMMORTAL = 7, DIFFICULTY_DEITY = 8,
    }
    local function rowDifficultyNumber(pid)
        local config = PlayerConfigurations ~= nil and PlayerConfigurations[pid] or nil
        if config == nil or not config.GetHandicapTypeID then return nil end
        local ok, id = pcall(function() return config:GetHandicapTypeID() end)
        if not ok or id == nil then return nil end
        local direct = nil
        pcall(function() direct = GameInfo.Difficulties[id] end)
        if type(direct) == "table" and type(direct.DifficultyType) == "string" then
            return DIFFICULTY_NUMBERS[direct.DifficultyType]
        end
        if GameInfo.Difficulties then
            for row in GameInfo.Difficulties() do
                if row.Hash == id or (DB and DB.MakeHash and DB.MakeHash(row.DifficultyType) == id) then
                    return DIFFICULTY_NUMBERS[row.DifficultyType]
                end
            end
        end
        return nil
    end
    -- In brackets: Civ VI has no value at all, not nil, for a setting a save lacks.
    local picked = tostring((GameConfiguration.GetValue("CIVVIS_BONUSES")))
    local matchDifficulty = picked == "difficulty"
    local exact = (picked == "fair4" and 4) or (matchDifficulty and 0) or tonumber(string.match(picked, "^ai([1-8])$"))
    local level = exact or tonumber(string.match(picked, "^lv(%d+)$"))
    if level == nil or (not exact and not civvisGame) then return {} end
    local seats
    return {
        HandicapSinglePlayer = true,
        HotseatAgentCheatNewGame = true,
        HandicapExact = exact ~= nil,
        HandicapFairPrince = picked == "fair4" or matchDifficulty,
        HandicapMatchDifficulty = matchDifficulty,
        HandicapNetwork = not localGame,
        HandicapSeats = function()
            if seats then return seats end
            local found = {}
            for _, player in ipairs(originalMajors()) do
                local id = player:GetID()
                local selected = civvisGame and civvisSeat(id)
                -- A saved turn can briefly mark a computer seat as human.
                -- Wait for the same assignment that the AI will use.
                if civvisGame and not assigned then return {} end
                if selected then
                    if matchDifficulty then
                        local rowNumber = rowDifficultyNumber(id)
                        found[tostring(id)] = rowNumber ~= nil and (rowNumber - 4) or "stock"
                    else
                        found[tostring(id)] = level - 4
                    end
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
