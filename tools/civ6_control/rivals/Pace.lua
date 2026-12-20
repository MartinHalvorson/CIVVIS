-- Both the AI and the optional reference chart use the same comparison.
-- These are CIVVIS tournament results, never predictions about the player.
local lanes = {"holy", "tourist", "moonshot", "swing", "siege"}
local victories = {
    holy = "VICTORY_RELIGIOUS", tourist = "VICTORY_CULTURE",
    moonshot = "VICTORY_TECHNOLOGY", swing = "VICTORY_DIPLOMATIC",
    siege = "VICTORY_CONQUEST",
}
local function enabledVictories()
    local enabled = {}
    for _, lane in ipairs(lanes) do
        local key = victories[lane]
        enabled[lane] = GameInfo.Victories[key] ~= nil and Game.IsVictoryEnabled(key)
    end
    return enabled
end

local function duelTable()
    local majors = PlayerManager.GetWasEverAliveMajors or PlayerManager.GetAliveMajors
    return #majors() == 2
end

local function reference(duel, enabled)
    if duel then
        return enabled.holy and "pangaea2" or "pangaea2_no_religion"
    elseif not enabled.swing then
        return enabled.holy and "continents6_no_diplo" or "continents6_no_diplo_religion"
    end
    return "continents6"
end
